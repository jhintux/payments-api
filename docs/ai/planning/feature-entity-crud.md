---
phase: planning
title: Core entity HTTP CRUD — planning
description: Task breakdown and order
---

# Planning: Core entity HTTP CRUD

## Milestones

- [x] M1: Requirements and design captured in `docs/ai/`.
- [x] M2: Shared layer (AppState, errors, models, enums).
- [x] M3: Per-resource routers and `main` wiring + migrations.
- [x] M4: Verify with `cargo build` (and tests if present).

## Tasks

1. [x] Extend `Cargo.toml` (`sqlx` `json` feature).
2. [x] Add `AppState`, `ApiError`, domain models matching migration.
3. [x] Implement handlers for five resources.
4. [x] Nest routers under `/api/v1`, run `sqlx::migrate!` on startup.
5. [x] Run `cargo build` to verify compilation.

## Risks

- Foreign-key deletes can fail; map to HTTP errors.
- Empty git history prevented a populated feature worktree; work proceeded in the main tree.

## Dependencies

- `DATABASE_URL` and reachable PostgreSQL for runtime (migrations + API).
