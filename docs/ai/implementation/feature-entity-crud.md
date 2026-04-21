---
phase: implementation
title: Core entity HTTP CRUD — implementation
description: Modules and entrypoints added for this feature
---

# Implementation: Core entity HTTP CRUD

## Development setup

- Set `DATABASE_URL` to a PostgreSQL connection string (see project README).
- Run the binary; migrations apply automatically via `sqlx::migrate!`.

## Code structure

- `src/state.rs` — `AppState` holding `PgPool`.
- `src/error.rs` — `ApiError`, constraint/row mapping to HTTP status.
- `src/models.rs` — PostgreSQL enum `Type` derives and `FromRow` models + JSON DTOs for create/update.
- `src/routes/mod.rs` — mounts `/accounts`, `/transactions`, `/transfers`, `/ledger-entries`, `/webhook-events` under `/api/v1`.
- `src/routes/*.rs` — list/get/create/patch/delete per table.
- `src/main.rs` — runs migrations, builds router with `Tower` tracing layers unchanged.

## Patterns

- Runtime `query_as` / `query` with explicit SQL (no offline `query!` macros).
- PATCH: `SELECT` existing row, merge `Option` fields from JSON, `UPDATE … RETURNING *`.

## Open follow-ups

- Authentication, validation beyond DB constraints, and domain services for real money movement.
