-- UUID generation (PostgreSQL < 13 may require this; harmless if already present)
CREATE EXTENSION IF NOT EXISTS pgcrypto;

CREATE TYPE transaction_status AS ENUM ('pending', 'posted', 'failed', 'reversed');
CREATE TYPE transaction_kind AS ENUM ('transfer', 'payment', 'adjustment', 'refund');
CREATE TYPE transfer_status AS ENUM ('pending', 'completed', 'failed');
CREATE TYPE webhook_delivery_status AS ENUM ('pending', 'delivered', 'failed');

-- Account: one row per owner currency; balance is a cached aggregate (source of truth is ledger_entries)
CREATE TABLE account (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_id UUID NOT NULL,
    currency CHAR(3) NOT NULL,
    balance BIGINT NOT NULL DEFAULT 0,
    version BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT account_currency_upper CHECK (currency = upper(currency)),
    CONSTRAINT account_owner_currency UNIQUE (owner_id, currency)
);

-- Transaction: idempotent business unit (payment, transfer legs, etc.)
CREATE TABLE transactions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    idempotency_key TEXT,
    kind transaction_kind NOT NULL DEFAULT 'payment',
    status transaction_status NOT NULL DEFAULT 'pending',
    description TEXT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT transactions_idempotency_key_len CHECK (
        idempotency_key IS NULL OR char_length(idempotency_key) <= 256
    )
);

CREATE UNIQUE INDEX transactions_idempotency_key_unique ON transactions (idempotency_key)
    WHERE idempotency_key IS NOT NULL;

CREATE INDEX transactions_status_created_at ON transactions (status, created_at DESC);

-- Transfer: money movement between two accounts (posted under one transaction)
CREATE TABLE transfers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transaction_id UUID NOT NULL REFERENCES transactions (id) ON DELETE RESTRICT,
    from_account_id UUID NOT NULL REFERENCES account (id) ON DELETE RESTRICT,
    to_account_id UUID NOT NULL REFERENCES account (id) ON DELETE RESTRICT,
    amount_minor BIGINT NOT NULL,
    currency CHAR(3) NOT NULL,
    status transfer_status NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT transfers_positive_amount CHECK (amount_minor > 0),
    CONSTRAINT transfers_distinct_accounts CHECK (from_account_id <> to_account_id),
    CONSTRAINT transfers_currency_upper CHECK (currency = upper(currency))
);

CREATE UNIQUE INDEX transfers_one_per_transaction ON transfers (transaction_id);
CREATE INDEX transfers_from_account ON transfers (from_account_id, created_at DESC);
CREATE INDEX transfers_to_account ON transfers (to_account_id, created_at DESC);

-- Ledger entry: double-entry line (debit OR credit on one account per row)
CREATE TABLE ledger_entries (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transaction_id UUID NOT NULL REFERENCES transactions (id) ON DELETE RESTRICT,
    account_id UUID NOT NULL REFERENCES account (id) ON DELETE RESTRICT,
    debit_minor BIGINT NOT NULL DEFAULT 0,
    credit_minor BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ledger_entries_one_side_positive CHECK (
        (debit_minor > 0 AND credit_minor = 0)
        OR (credit_minor > 0 AND debit_minor = 0)
    ),
    CONSTRAINT ledger_entries_non_negative CHECK (debit_minor >= 0 AND credit_minor >= 0)
);

CREATE INDEX ledger_entries_account_created ON ledger_entries (account_id, created_at DESC);
CREATE INDEX ledger_entries_transaction ON ledger_entries (transaction_id);

-- Webhook event: outbound or inbound notification / delivery tracking
CREATE TABLE webhook_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    event_type TEXT NOT NULL,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    status webhook_delivery_status NOT NULL DEFAULT 'pending',
    transaction_id UUID REFERENCES transactions (id) ON DELETE SET NULL,
    idempotency_key TEXT,
    attempts SMALLINT NOT NULL DEFAULT 0,
    last_error TEXT,
    delivered_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT webhook_events_idempotency_key_len CHECK (
        idempotency_key IS NULL OR char_length(idempotency_key) <= 256
    )
);

CREATE INDEX webhook_events_status_created ON webhook_events (status, created_at DESC);
CREATE INDEX webhook_events_transaction ON webhook_events (transaction_id)
    WHERE transaction_id IS NOT NULL;
