use axum::Json;
use axum::body::Body;
use axum::http::header::HeaderName;
use axum::http::{HeaderValue, Request, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::ErrorBody;

static HEADER_X_API_VERSION: HeaderName = HeaderName::from_static("x-api-version");

/// API paths whose first segment after `/api/` is this value are rejected with [`StatusCode::GONE`].
const DEPRECATED_VERSION_SEGMENT: &str = "v0";

pub async fn api_lifecycle_middleware(request: Request<Body>, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    if is_deprecated_api_path(&path) {
        return gone_response();
    }

    let mut response = next.run(request).await;
    let header_value = match api_version_header_value(&path) {
        Some("1") => HeaderValue::from_static("1"),
        Some("2") => HeaderValue::from_static("2"),
        _ => HeaderValue::from_static("unversioned"),
    };
    response
        .headers_mut()
        .insert(HEADER_X_API_VERSION.clone(), header_value);
    response
}

fn is_deprecated_api_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/api/") else {
        return false;
    };
    let segment = rest.split('/').next().unwrap_or("");
    segment == DEPRECATED_VERSION_SEGMENT
}

/// Returns `Some("1")` / `Some("2")` for supported versioned API traffic; `None` otherwise.
fn api_version_header_value(path: &str) -> Option<&'static str> {
    let rest = path.strip_prefix("/api/")?;
    let segment = rest.split('/').next()?;
    match segment {
        "v1" => Some("1"),
        "v2" => Some("2"),
        _ => None,
    }
}

fn gone_response() -> Response {
    let body = ErrorBody {
        error: "this API version is no longer available".to_string(),
    };
    let mut response = (StatusCode::GONE, Json(body)).into_response();
    response
        .headers_mut()
        .insert(HEADER_X_API_VERSION.clone(), HeaderValue::from_static("0"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deprecated_only_matches_v0_segment() {
        assert!(is_deprecated_api_path("/api/v0"));
        assert!(is_deprecated_api_path("/api/v0/"));
        assert!(is_deprecated_api_path("/api/v0/transactions"));
        assert!(!is_deprecated_api_path("/api/v1/transactions"));
        assert!(!is_deprecated_api_path("/api/v2/transactions"));
        assert!(!is_deprecated_api_path("/health"));
    }

    #[test]
    fn version_header_mapping() {
        assert_eq!(api_version_header_value("/api/v1/transactions"), Some("1"));
        assert_eq!(api_version_header_value("/api/v1"), Some("1"));
        assert_eq!(api_version_header_value("/api/v2/transactions"), Some("2"));
        assert_eq!(api_version_header_value("/api/v9/x"), None);
        assert_eq!(api_version_header_value("/health"), None);
    }
}
