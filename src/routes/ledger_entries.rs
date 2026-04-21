use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use uuid::Uuid;

use super::{ListParams, clamp_page};
use crate::error::{ApiError, ApiResult};
use crate::models::{CreateLedgerEntry, LedgerEntryRow, PatchLedgerEntry, ledger_amounts_ok};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(get_one).patch(update).delete(remove))
}

async fn list(
    State(state): State<AppState>,
    Query(params): Query<ListParams>,
) -> ApiResult<Json<Vec<LedgerEntryRow>>> {
    let (limit, offset) = clamp_page(params.limit, params.offset);
    let rows = sqlx::query_as::<_, LedgerEntryRow>(
        r#"SELECT id, transaction_id, account_id, debit_minor, credit_minor, created_at
           FROM ledger_entries ORDER BY created_at DESC LIMIT $1 OFFSET $2"#,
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
) -> ApiResult<Json<LedgerEntryRow>> {
    let row = sqlx::query_as::<_, LedgerEntryRow>(
        r#"SELECT id, transaction_id, account_id, debit_minor, credit_minor, created_at
           FROM ledger_entries WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?
    .ok_or_else(|| ApiError::not_found("ledger_entry"))?;
    Ok(Json(row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<CreateLedgerEntry>,
) -> ApiResult<(axum::http::StatusCode, Json<LedgerEntryRow>)> {
    if !ledger_amounts_ok(body.debit_minor, body.credit_minor) {
        return Err(ApiError::bad_request(
            "exactly one of debit_minor or credit_minor must be positive; the other must be zero",
        ));
    }
    let row = sqlx::query_as::<_, LedgerEntryRow>(
        r#"INSERT INTO ledger_entries (transaction_id, account_id, debit_minor, credit_minor)
           VALUES ($1, $2, $3, $4)
           RETURNING id, transaction_id, account_id, debit_minor, credit_minor, created_at"#,
    )
    .bind(body.transaction_id)
    .bind(body.account_id)
    .bind(body.debit_minor)
    .bind(body.credit_minor)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?;
    Ok((axum::http::StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(patch): Json<PatchLedgerEntry>,
) -> ApiResult<Json<LedgerEntryRow>> {
    let mut row = sqlx::query_as::<_, LedgerEntryRow>(
        r#"SELECT id, transaction_id, account_id, debit_minor, credit_minor, created_at
           FROM ledger_entries WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?
    .ok_or_else(|| ApiError::not_found("ledger_entry"))?;

    if let Some(tid) = patch.transaction_id {
        row.transaction_id = tid;
    }
    if let Some(aid) = patch.account_id {
        row.account_id = aid;
    }
    if let Some(d) = patch.debit_minor {
        row.debit_minor = d;
        if d > 0 {
            row.credit_minor = 0;
        }
    }
    if let Some(c) = patch.credit_minor {
        row.credit_minor = c;
        if c > 0 {
            row.debit_minor = 0;
        }
    }

    if !ledger_amounts_ok(row.debit_minor, row.credit_minor) {
        return Err(ApiError::bad_request(
            "exactly one of debit_minor or credit_minor must be positive; the other must be zero",
        ));
    }

    let out = sqlx::query_as::<_, LedgerEntryRow>(
        r#"UPDATE ledger_entries SET
             transaction_id = $2, account_id = $3, debit_minor = $4, credit_minor = $5
           WHERE id = $1
           RETURNING id, transaction_id, account_id, debit_minor, credit_minor, created_at"#,
    )
    .bind(id)
    .bind(row.transaction_id)
    .bind(row.account_id)
    .bind(row.debit_minor)
    .bind(row.credit_minor)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::from_sqlx)?;
    Ok(Json(out))
}

async fn remove(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<axum::http::StatusCode> {
    let res = sqlx::query("DELETE FROM ledger_entries WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(ApiError::from_sqlx)?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found("ledger_entry"));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}
