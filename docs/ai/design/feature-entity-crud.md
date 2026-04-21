---
phase: design
title: Core entity HTTP CRUD — design
description: Axum routes, models, errors, migrations
---

# Design: Core entity HTTP CRUD

## Architecture Overview

```mermaid
graph LR
  Client[HTTP client] --> Axum[Axum Router /api/v1]
  Axum --> Handlers[Resource handlers]
  Handlers --> Sqlx[sqlx PgPool]
  Sqlx --> PG[(PostgreSQL)]
  Main[main.rs] --> Migrate[sqlx migrate]
  Migrate --> PG
```

## Data models

Rust structs mirror table columns with `sqlx::FromRow`. PostgreSQL enums use `sqlx::Type` with `rename_all = "lowercase"`. JSONB columns use `sqlx::types::Json<serde_json::Value>` (or equivalent with `json` feature).

Tables under `/api/v1`:

| Path prefix | Table |
|-------------|--------|
| `/accounts` | `account` |
| `/transactions` | `transactions` |
| `/transfers` | `transfers` |
| `/ledger-entries` | `ledger_entries` |
| `/webhook-events` | `webhook_events` |

## APIs

Common patterns per resource:

- `GET /` — list; query `limit` (default 50, max 200), `offset` (default 0).
- `GET /{id}` — fetch by UUID; 404 if missing.
- `POST /` — insert; body omits server-generated fields where defaults exist (`id`, timestamps).
- `PATCH /{id}` — partial update; bumps `updated_at` where the table has it.
- `DELETE /{id}` — delete by id; 404 if missing; 409 or 500 mapped from FK violations.

## Security & performance

- No auth in this iteration; intended for trusted networks or future middleware.
- List endpoints bounded by max limit to avoid unbounded scans.

## Design decisions

- Runtime `query_as` (no `query!` macros) so `cargo build` does not require a live DB at compile time.
- PATCH implemented as read-merge-write for simplicity and correct partial updates.
