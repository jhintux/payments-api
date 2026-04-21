---
phase: testing
title: Core entity HTTP CRUD — testing
description: How this feature is verified
---

# Testing: Core entity HTTP CRUD

## Coverage goals

- Compilation gate: `cargo build --workspace` (or default package build) on every change.
- Runtime verification: manual `curl` against a local Postgres with migrations applied by the app.

## Manual scenarios

1. **Accounts** — `POST /api/v1/accounts` with `owner_id` + `currency`, `GET` list and by `id`, `PATCH` balance, `DELETE` when no dependents (or expect conflict when referenced).
2. **Transactions** — create with optional `idempotency_key`; duplicate key returns conflict.
3. **Transfers / ledger_entries** — create only when referenced UUIDs exist; invalid FK returns conflict.
4. **Webhook events** — create and patch `status` + `delivered_at`.

## Automated tests

- Deferred: `#[sqlx::test]` integration tests once CI provides `DATABASE_URL`; current verification is `cargo build`.
