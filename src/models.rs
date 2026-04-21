use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use sqlx::types::Json;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "transaction_status", rename_all = "lowercase")]
pub enum TransactionStatus {
    Pending,
    Posted,
    Failed,
    Reversed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "transaction_kind", rename_all = "lowercase")]
pub enum TransactionKind {
    Transfer,
    Payment,
    Adjustment,
    Refund,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "transfer_status", rename_all = "lowercase")]
pub enum TransferStatus {
    Pending,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "webhook_delivery_status", rename_all = "lowercase")]
pub enum WebhookDeliveryStatus {
    Pending,
    Delivered,
    Failed,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Account {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub currency: String,
    pub balance: i64,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateAccount {
    pub owner_id: Uuid,
    pub currency: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct PatchAccount {
    pub owner_id: Option<Uuid>,
    pub currency: Option<String>,
    pub balance: Option<i64>,
    pub version: Option<i64>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct TransactionRow {
    pub id: Uuid,
    pub idempotency_key: Option<String>,
    pub kind: TransactionKind,
    pub status: TransactionStatus,
    pub description: Option<String>,
    pub metadata: Json<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTransaction {
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub kind: Option<TransactionKind>,
    #[serde(default)]
    pub status: Option<TransactionStatus>,
    pub description: Option<String>,
    #[serde(default)]
    pub metadata: Option<serde_json::Value>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PatchTransaction {
    pub idempotency_key: Option<String>,
    pub kind: Option<TransactionKind>,
    pub status: Option<TransactionStatus>,
    pub description: Option<String>,
    pub metadata: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct TransferRow {
    pub id: Uuid,
    pub transaction_id: Uuid,
    pub from_account_id: Uuid,
    pub to_account_id: Uuid,
    pub amount_minor: i64,
    pub currency: String,
    pub status: TransferStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTransfer {
    pub transaction_id: Uuid,
    pub from_account_id: Uuid,
    pub to_account_id: Uuid,
    pub amount_minor: i64,
    pub currency: String,
    #[serde(default)]
    pub status: Option<TransferStatus>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PatchTransfer {
    pub transaction_id: Option<Uuid>,
    pub from_account_id: Option<Uuid>,
    pub to_account_id: Option<Uuid>,
    pub amount_minor: Option<i64>,
    pub currency: Option<String>,
    pub status: Option<TransferStatus>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct LedgerEntryRow {
    pub id: Uuid,
    pub transaction_id: Uuid,
    pub account_id: Uuid,
    pub debit_minor: i64,
    pub credit_minor: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateLedgerEntry {
    pub transaction_id: Uuid,
    pub account_id: Uuid,
    pub debit_minor: i64,
    pub credit_minor: i64,
}

#[derive(Debug, Default, Deserialize)]
pub struct PatchLedgerEntry {
    pub transaction_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
    pub debit_minor: Option<i64>,
    pub credit_minor: Option<i64>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct WebhookEventRow {
    pub id: Uuid,
    pub event_type: String,
    pub payload: Json<serde_json::Value>,
    pub status: WebhookDeliveryStatus,
    pub transaction_id: Option<Uuid>,
    pub idempotency_key: Option<String>,
    pub attempts: i16,
    pub last_error: Option<String>,
    pub delivered_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateWebhookEvent {
    pub event_type: String,
    #[serde(default)]
    pub payload: Option<serde_json::Value>,
    #[serde(default)]
    pub status: Option<WebhookDeliveryStatus>,
    pub transaction_id: Option<Uuid>,
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub attempts: Option<i16>,
    pub last_error: Option<String>,
    pub delivered_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PatchWebhookEvent {
    pub event_type: Option<String>,
    pub payload: Option<serde_json::Value>,
    pub status: Option<WebhookDeliveryStatus>,
    pub transaction_id: Option<Uuid>,
    pub idempotency_key: Option<String>,
    pub attempts: Option<i16>,
    pub last_error: Option<String>,
    pub delivered_at: Option<DateTime<Utc>>,
}

pub fn normalize_currency(raw: &str) -> Result<String, &'static str> {
    let upper: String = raw
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    if upper.len() != 3 || !upper.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err("currency must be three alphabetic characters (ISO-style)");
    }
    Ok(upper)
}

pub fn ledger_amounts_ok(debit: i64, credit: i64) -> bool {
    (debit > 0 && credit == 0) || (credit > 0 && debit == 0)
}
