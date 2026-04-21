use axum::Router;
use serde::Deserialize;

use crate::state::AppState;

mod accounts;
mod ledger_entries;
mod transactions;
mod transfers;
mod webhook_events;

#[derive(Debug, Deserialize)]
pub struct ListParams {
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}

fn default_limit() -> i64 {
    50
}

pub(crate) fn clamp_page(limit: i64, offset: i64) -> (i64, i64) {
    (limit.clamp(1, 200), offset.max(0))
}

pub fn api_router() -> Router<AppState> {
    Router::new()
        .nest("/accounts", accounts::router())
        .nest("/transactions", transactions::router())
        .nest("/transfers", transfers::router())
        .nest("/ledger-entries", ledger_entries::router())
        .nest("/webhook-events", webhook_events::router())
}
