use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use uuid::Uuid;

use super::{ListParams, clamp_page};
use crate::error::{ApiError, ApiResult};
use crate::models::{Account, CreateAccount, PatchAccount, normalize_currency};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(get_one).patch(update).delete(remove))
}

async fn list(
    State(state): State<AppState>,
    Query(params): Query<ListParams>,
) -> ApiResult<Json<Vec<Account>>> {
    let (limit, offset) = clamp_page(params.limit, params.offset);
    let rows = sqlx::query_as::<_, Account>(
        r#"SELECT id, owner_id, currency, balance, version, created_at, updated_at
           FROM account ORDER BY created_at DESC LIMIT $1 OFFSET $2"#,
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?;
    Ok(Json(rows))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<Account>> {
    let row = sqlx::query_as::<_, Account>(
        r#"SELECT id, owner_id, currency, balance, version, created_at, updated_at
           FROM account WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?
    .ok_or_else(|| ApiError::not_found("account"))?;
    Ok(Json(row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<CreateAccount>,
) -> ApiResult<(axum::http::StatusCode, Json<Account>)> {
    let currency = normalize_currency(&body.currency).map_err(ApiError::bad_request)?;
    let row = sqlx::query_as::<_, Account>(
        r#"INSERT INTO account (owner_id, currency)
           VALUES ($1, $2)
           RETURNING id, owner_id, currency, balance, version, created_at, updated_at"#,
    )
    .bind(body.owner_id)
    .bind(&currency)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?;
    Ok((axum::http::StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(patch): Json<PatchAccount>,
) -> ApiResult<Json<Account>> {
    let mut row = sqlx::query_as::<_, Account>(
        r#"SELECT id, owner_id, currency, balance, version, created_at, updated_at
           FROM account WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?
    .ok_or_else(|| ApiError::not_found("account"))?;

    if let Some(owner_id) = patch.owner_id {
        row.owner_id = owner_id;
    }
    if let Some(currency) = patch.currency {
        row.currency = normalize_currency(&currency).map_err(ApiError::bad_request)?;
    }
    if let Some(balance) = patch.balance {
        row.balance = balance;
    }
    if let Some(version) = patch.version {
        row.version = version;
    }
    let now = chrono::Utc::now();
    row.updated_at = now;

    let out = sqlx::query_as::<_, Account>(
        r#"UPDATE account SET
             owner_id = $2, currency = $3, balance = $4, version = $5, updated_at = $6
           WHERE id = $1
           RETURNING id, owner_id, currency, balance, version, created_at, updated_at"#,
    )
    .bind(id)
    .bind(row.owner_id)
    .bind(&row.currency)
    .bind(row.balance)
    .bind(row.version)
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
    let res = sqlx::query("DELETE FROM account WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(ApiError::from_sqlx)?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found("account"));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}
