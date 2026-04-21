---
phase: requirements
title: Core entity HTTP CRUD
description: REST CRUD for schema tables from init migration
---

# Requirements: Core entity HTTP CRUD

## Problem Statement

Operators and internal services need programmatic create/read/update/delete access to the core payment ledger tables defined in `migrations/20260420220624_init.up.sql`, without bypassing the API server.

## Goals & Objectives

- Expose JSON HTTP CRUD for: `account`, `transactions`, `transfers`, `ledger_entries`, `webhook_events`.
- Map PostgreSQL enums (`transaction_status`, `transaction_kind`, `transfer_status`, `webhook_delivery_status`) to typed API payloads.
- Run SQL migrations on application startup against `DATABASE_URL`.
- Return clear HTTP errors when rows are missing or database constraints reject an operation.

## Non-goals

- Business workflows (posting transfers, balancing accounts, idempotent payment orchestration).
- Authentication/authorization layers.
- Pagination beyond simple `limit`/`offset` query parameters.

## User Stories

- As an operator, I can list and inspect accounts and related ledger rows.
- As an integrator, I can create and update `transactions` and `webhook_events` for testing and backfills.
- As an operator, I understand when a delete fails because of foreign-key restrictions.

## Success Criteria

- `cargo build` succeeds.
- Each resource supports list (with optional limit/offset), get by id, create, update (PATCH-style partial), and delete where the schema allows.
- Enum values in JSON match database enum labels (lowercase strings).

## Constraints

- Stack: Axum + sqlx + PostgreSQL (existing project).
- Schema is authoritative; API must not invent columns outside the migration.

## Questions & Open Items

- Production hardening (auth, rate limits) deferred to follow-up work.
