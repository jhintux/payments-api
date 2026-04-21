use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use sqlx::types::Json as SqlxJson;
use uuid::Uuid;

use super::{ListParams, clamp_page};
use crate::error::{ApiError, ApiResult};
use crate::models::{
    CreateTransaction, PatchTransaction, TransactionKind, TransactionRow, TransactionStatus,
};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(get_one).patch(update).delete(remove))
}

async fn list(
    State(state): State<AppState>,
    Query(params): Query<ListParams>,
) -> ApiResult<Json<Vec<TransactionRow>>> {
    let (limit, offset) = clamp_page(params.limit, params.offset);
    let rows = sqlx::query_as::<_, TransactionRow>(
        r#"SELECT id, idempotency_key, kind, status, description, metadata, created_at, updated_at
           FROM transactions ORDER BY created_at DESC LIMIT $1 OFFSET $2"#,
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?;
    Ok(Json(rows))
}

async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<TransactionRow>> {
    let row = sqlx::query_as::<_, TransactionRow>(
        r#"SELECT id, idempotency_key, kind, status, description, metadata, created_at, updated_at
           FROM transactions WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?
    .ok_or_else(|| ApiError::not_found("transaction"))?;
    Ok(Json(row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<CreateTransaction>,
) -> ApiResult<(axum::http::StatusCode, Json<TransactionRow>)> {
    let kind = body.kind.unwrap_or(TransactionKind::Payment);
    let status = body.status.unwrap_or(TransactionStatus::Pending);
    let metadata = SqlxJson(body.metadata.unwrap_or_else(|| serde_json::json!({})));
    let row = sqlx::query_as::<_, TransactionRow>(
        r#"INSERT INTO transactions (idempotency_key, kind, status, description, metadata)
           VALUES ($1, $2, $3, $4, $5)
           RETURNING id, idempotency_key, kind, status, description, metadata, created_at, updated_at"#,
    )
    .bind(body.idempotency_key.as_ref())
    .bind(kind)
    .bind(status)
    .bind(body.description.as_ref())
    .bind(metadata)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?;
    Ok((axum::http::StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(patch): Json<PatchTransaction>,
) -> ApiResult<Json<TransactionRow>> {
    let mut row = sqlx::query_as::<_, TransactionRow>(
        r#"SELECT id, idempotency_key, kind, status, description, metadata, created_at, updated_at
           FROM transactions WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?
    .ok_or_else(|| ApiError::not_found("transaction"))?;

    if let Some(k) = patch.idempotency_key {
        row.idempotency_key = Some(k).filter(|s| !s.is_empty());
    }
    if let Some(kind) = patch.kind {
        row.kind = kind;
    }
    if let Some(status) = patch.status {
        row.status = status;
    }
    if let Some(description) = patch.description {
        row.description = if description.is_empty() {
            None
        } else {
            Some(description)
        };
    }
    if let Some(metadata) = patch.metadata {
        row.metadata = SqlxJson(metadata);
    }
    row.updated_at = chrono::Utc::now();

    let out = sqlx::query_as::<_, TransactionRow>(
        r#"UPDATE transactions SET
             idempotency_key = $2, kind = $3, status = $4, description = $5, metadata = $6, updated_at = $7
           WHERE id = $1
           RETURNING id, idempotency_key, kind, status, description, metadata, created_at, updated_at"#,
    )
    .bind(id)
    .bind(row.idempotency_key.as_ref())
    .bind(row.kind)
    .bind(row.status)
    .bind(row.description.as_ref())
    .bind(&row.metadata)
    .bind(row.updated_at)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?;
    Ok(Json(out))
}

async fn remove(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<axum::http::StatusCode> {
    let res = sqlx::query("DELETE FROM transactions WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(ApiError::from_sqlx)?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found("transaction"));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}
