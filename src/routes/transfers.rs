use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use uuid::Uuid;

use super::{ListParams, clamp_page};
use crate::error::{ApiError, ApiResult};
use crate::models::{
    CreateTransfer, PatchTransfer, TransferRow, TransferStatus, normalize_currency,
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
) -> ApiResult<Json<Vec<TransferRow>>> {
    let (limit, offset) = clamp_page(params.limit, params.offset);
    let rows = sqlx::query_as::<_, TransferRow>(
        r#"SELECT id, transaction_id, from_account_id, to_account_id, amount_minor, currency, status, created_at, updated_at
           FROM transfers ORDER BY created_at DESC LIMIT $1 OFFSET $2"#,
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
) -> ApiResult<Json<TransferRow>> {
    let row = sqlx::query_as::<_, TransferRow>(
        r#"SELECT id, transaction_id, from_account_id, to_account_id, amount_minor, currency, status, created_at, updated_at
           FROM transfers WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?
    .ok_or_else(|| ApiError::not_found("transfer"))?;
    Ok(Json(row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<CreateTransfer>,
) -> ApiResult<(axum::http::StatusCode, Json<TransferRow>)> {
    if body.from_account_id == body.to_account_id {
        return Err(ApiError::bad_request(
            "from_account_id and to_account_id must differ",
        ));
    }
    if body.amount_minor <= 0 {
        return Err(ApiError::bad_request("amount_minor must be positive"));
    }
    let currency = normalize_currency(&body.currency).map_err(ApiError::bad_request)?;
    let status = body.status.unwrap_or(TransferStatus::Pending);
    let row = sqlx::query_as::<_, TransferRow>(
        r#"INSERT INTO transfers (transaction_id, from_account_id, to_account_id, amount_minor, currency, status)
           VALUES ($1, $2, $3, $4, $5, $6)
           RETURNING id, transaction_id, from_account_id, to_account_id, amount_minor, currency, status, created_at, updated_at"#,
    )
    .bind(body.transaction_id)
    .bind(body.from_account_id)
    .bind(body.to_account_id)
    .bind(body.amount_minor)
    .bind(&currency)
    .bind(status)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?;
    Ok((axum::http::StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(patch): Json<PatchTransfer>,
) -> ApiResult<Json<TransferRow>> {
    let mut row = sqlx::query_as::<_, TransferRow>(
        r#"SELECT id, transaction_id, from_account_id, to_account_id, amount_minor, currency, status, created_at, updated_at
           FROM transfers WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?
    .ok_or_else(|| ApiError::not_found("transfer"))?;

    if let Some(tid) = patch.transaction_id {
        row.transaction_id = tid;
    }
    if let Some(from) = patch.from_account_id {
        row.from_account_id = from;
    }
    if let Some(to) = patch.to_account_id {
        row.to_account_id = to;
    }
    if let Some(amount) = patch.amount_minor {
        row.amount_minor = amount;
    }
    if let Some(currency) = patch.currency {
        row.currency = normalize_currency(&currency).map_err(ApiError::bad_request)?;
    }
    if let Some(status) = patch.status {
        row.status = status;
    }

    if row.from_account_id == row.to_account_id {
        return Err(ApiError::bad_request(
            "from_account_id and to_account_id must differ",
        ));
    }
    if row.amount_minor <= 0 {
        return Err(ApiError::bad_request("amount_minor must be positive"));
    }

    row.updated_at = chrono::Utc::now();

    let out = sqlx::query_as::<_, TransferRow>(
        r#"UPDATE transfers SET
             transaction_id = $2, from_account_id = $3, to_account_id = $4,
             amount_minor = $5, currency = $6, status = $7, updated_at = $8
           WHERE id = $1
           RETURNING id, transaction_id, from_account_id, to_account_id, amount_minor, currency, status, created_at, updated_at"#,
    )
    .bind(id)
    .bind(row.transaction_id)
    .bind(row.from_account_id)
    .bind(row.to_account_id)
    .bind(row.amount_minor)
    .bind(&row.currency)
    .bind(row.status)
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
    let res = sqlx::query("DELETE FROM transfers WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(ApiError::from_sqlx)?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found("transfer"));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}
