use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use sqlx::types::Json as SqlxJson;
use uuid::Uuid;

use super::{ListParams, clamp_page};
use crate::error::{ApiError, ApiResult};
use crate::models::{
    CreateWebhookEvent, PatchWebhookEvent, WebhookDeliveryStatus, WebhookEventRow,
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
) -> ApiResult<Json<Vec<WebhookEventRow>>> {
    let (limit, offset) = clamp_page(params.limit, params.offset);
    let rows = sqlx::query_as::<_, WebhookEventRow>(
        r#"SELECT id, event_type, payload, status, transaction_id, idempotency_key, attempts, last_error, delivered_at, created_at, updated_at
           FROM webhook_events ORDER BY created_at DESC LIMIT $1 OFFSET $2"#,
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
) -> ApiResult<Json<WebhookEventRow>> {
    let row = sqlx::query_as::<_, WebhookEventRow>(
        r#"SELECT id, event_type, payload, status, transaction_id, idempotency_key, attempts, last_error, delivered_at, created_at, updated_at
           FROM webhook_events WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?
    .ok_or_else(|| ApiError::not_found("webhook_event"))?;
    Ok(Json(row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<CreateWebhookEvent>,
) -> ApiResult<(axum::http::StatusCode, Json<WebhookEventRow>)> {
    let payload = SqlxJson(body.payload.unwrap_or_else(|| serde_json::json!({})));
    let status = body.status.unwrap_or(WebhookDeliveryStatus::Pending);
    let attempts = body.attempts.unwrap_or(0);
    let row = sqlx::query_as::<_, WebhookEventRow>(
        r#"INSERT INTO webhook_events (event_type, payload, status, transaction_id, idempotency_key, attempts, last_error, delivered_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
           RETURNING id, event_type, payload, status, transaction_id, idempotency_key, attempts, last_error, delivered_at, created_at, updated_at"#,
    )
    .bind(&body.event_type)
    .bind(payload)
    .bind(status)
    .bind(body.transaction_id)
    .bind(body.idempotency_key.as_ref())
    .bind(attempts)
    .bind(body.last_error.as_ref())
    .bind(body.delivered_at)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?;
    Ok((axum::http::StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(patch): Json<PatchWebhookEvent>,
) -> ApiResult<Json<WebhookEventRow>> {
    let mut row = sqlx::query_as::<_, WebhookEventRow>(
        r#"SELECT id, event_type, payload, status, transaction_id, idempotency_key, attempts, last_error, delivered_at, created_at, updated_at
           FROM webhook_events WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?
    .ok_or_else(|| ApiError::not_found("webhook_event"))?;

    if let Some(event_type) = patch.event_type {
        row.event_type = event_type;
    }
    if let Some(payload) = patch.payload {
        row.payload = SqlxJson(payload);
    }
    if let Some(status) = patch.status {
        row.status = status;
    }
    if let Some(tid) = patch.transaction_id {
        row.transaction_id = Some(tid);
    }
    if let Some(key) = patch.idempotency_key {
        row.idempotency_key = Some(key).filter(|s| !s.is_empty());
    }
    if let Some(attempts) = patch.attempts {
        row.attempts = attempts;
    }
    if let Some(err) = patch.last_error {
        row.last_error = if err.is_empty() { None } else { Some(err) };
    }
    if let Some(at) = patch.delivered_at {
        row.delivered_at = Some(at);
    }
    row.updated_at = chrono::Utc::now();

    let out = sqlx::query_as::<_, WebhookEventRow>(
        r#"UPDATE webhook_events SET
             event_type = $2, payload = $3, status = $4, transaction_id = $5,
             idempotency_key = $6, attempts = $7, last_error = $8, delivered_at = $9, updated_at = $10
           WHERE id = $1
           RETURNING id, event_type, payload, status, transaction_id, idempotency_key, attempts, last_error, delivered_at, created_at, updated_at"#,
    )
    .bind(id)
    .bind(&row.event_type)
    .bind(&row.payload)
    .bind(row.status)
    .bind(row.transaction_id)
    .bind(row.idempotency_key.as_ref())
    .bind(row.attempts)
    .bind(row.last_error.as_ref())
    .bind(row.delivered_at)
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
    let res = sqlx::query("DELETE FROM webhook_events WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(ApiError::from_sqlx)?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found("webhook_event"));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}
