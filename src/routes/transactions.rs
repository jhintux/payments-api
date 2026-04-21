use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use sqlx::types::Json as SqlxJson;
use uuid::Uuid;

use super::{ListParams, clamp_page};
use crate::error::{ApiError, ApiResult};
use crate::models::{
    CreateTransaction, PatchTransaction, TransactionKind, TransactionListBodyV2,
    TransactionOneBodyV2, TransactionRow, TransactionStatus,
};
use crate::state::AppState;

pub fn router_v1() -> Router<AppState> {
    Router::new()
        .route("/", get(list_v1).post(create_v1))
        .route("/{id}", get(get_one_v1).patch(update_v1).delete(remove_v1))
}

pub fn router_v2() -> Router<AppState> {
    Router::new()
        .route("/", get(list_v2).post(create_v2))
        .route("/{id}", get(get_one_v2).patch(update_v2).delete(remove_v2))
}

async fn list_v1(
    State(state): State<AppState>,
    Query(params): Query<ListParams>,
) -> ApiResult<Json<Vec<TransactionRow>>> {
    let rows = list_rows(&state, params).await?;
    Ok(Json(rows))
}

async fn list_v2(
    State(state): State<AppState>,
    Query(params): Query<ListParams>,
) -> ApiResult<Json<TransactionListBodyV2>> {
    let rows = list_rows(&state, params).await?;
    Ok(Json(TransactionListBodyV2 {
        data: rows.into_iter().map(Into::into).collect(),
    }))
}

async fn list_rows(state: &AppState, params: ListParams) -> Result<Vec<TransactionRow>, ApiError> {
    let (limit, offset) = clamp_page(params.limit, params.offset);
    sqlx::query_as::<_, TransactionRow>(
        r#"SELECT id, idempotency_key, kind, status, description, metadata, created_at, updated_at
           FROM transactions ORDER BY created_at DESC LIMIT $1 OFFSET $2"#,
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)
}

async fn get_one_v1(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<TransactionRow>> {
    let row = fetch_one(&state, id).await?;
    Ok(Json(row))
}

async fn get_one_v2(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<TransactionOneBodyV2>> {
    let row = fetch_one(&state, id).await?;
    Ok(Json(TransactionOneBodyV2 { data: row.into() }))
}

async fn fetch_one(state: &AppState, id: Uuid) -> Result<TransactionRow, ApiError> {
    sqlx::query_as::<_, TransactionRow>(
        r#"SELECT id, idempotency_key, kind, status, description, metadata, created_at, updated_at
           FROM transactions WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?
    .ok_or_else(|| ApiError::not_found("transaction"))
}

async fn create_v1(
    State(state): State<AppState>,
    Json(body): Json<CreateTransaction>,
) -> ApiResult<(axum::http::StatusCode, Json<TransactionRow>)> {
    let row = insert_row(&state, body).await?;
    Ok((axum::http::StatusCode::CREATED, Json(row)))
}

async fn create_v2(
    State(state): State<AppState>,
    Json(body): Json<CreateTransaction>,
) -> ApiResult<(axum::http::StatusCode, Json<TransactionOneBodyV2>)> {
    let row = insert_row(&state, body).await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Json(TransactionOneBodyV2 { data: row.into() }),
    ))
}

async fn insert_row(state: &AppState, body: CreateTransaction) -> Result<TransactionRow, ApiError> {
    let kind = body.kind.unwrap_or(TransactionKind::Payment);
    let status = body.status.unwrap_or(TransactionStatus::Pending);
    let metadata = SqlxJson(body.metadata.unwrap_or_else(|| serde_json::json!({})));
    sqlx::query_as::<_, TransactionRow>(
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
    .map_err(ApiError::from_sqlx)
}

async fn update_v1(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(patch): Json<PatchTransaction>,
) -> ApiResult<Json<TransactionRow>> {
    let out = apply_patch(&state, id, patch).await?;
    Ok(Json(out))
}

async fn update_v2(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(patch): Json<PatchTransaction>,
) -> ApiResult<Json<TransactionOneBodyV2>> {
    let out = apply_patch(&state, id, patch).await?;
    Ok(Json(TransactionOneBodyV2 { data: out.into() }))
}

async fn apply_patch(
    state: &AppState,
    id: Uuid,
    patch: PatchTransaction,
) -> Result<TransactionRow, ApiError> {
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

    sqlx::query_as::<_, TransactionRow>(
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
    .map_err(ApiError::from_sqlx)
}

async fn remove_v1(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<axum::http::StatusCode> {
    remove_row(&state, id).await
}

async fn remove_v2(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<axum::http::StatusCode> {
    remove_row(&state, id).await
}

async fn remove_row(state: &AppState, id: Uuid) -> ApiResult<axum::http::StatusCode> {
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
