# 🦀 The API That Survives Real Clients

> A progressive backend engineering challenge built in Rust with Axum.  
> Not a tutorial. Not a toy. A gauntlet.

You will build a production-grade API from scratch, break it deliberately, and fix it at every layer of the stack. By the end, you won't just know how to return JSON — you'll know why things fail, when they fail, and how to make them not matter.

---

## The Loop (internalize this)

```
Model the data
  → Design the API
    → Handle failures
      → Scale the bottleneck
        → Observe the system
          → Simplify the architecture
            → repeat
```

Every phase of this challenge follows that loop. You'll revisit decisions you made in week 1 in week 6, and they will look wrong. That's the point.

---

## The Domain

You're building a **Payments & Ledger API** — a simplified fintech backend.

Why payments? Because it forces you to care about:
- Correctness over convenience
- Idempotency as a first-class concern
- Money that must never vanish or duplicate
- Auditability at every layer
- Failures that must not be silently swallowed

Entities: `Account`, `Transaction`, `Ledger Entry`, `Transfer`, `Webhook Event`

---

## Phase 0 — Foundations

**Goal:** Get a working skeleton. Make it boring. Make it solid.

### Setup

```bash
cargo new payments-api
cd payments-api
```

Start with these dependencies in `Cargo.toml`:

```toml
[dependencies]
axum = "0.7"
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
sqlx = { version = "0.7", features = ["postgres", "runtime-tokio", "uuid", "chrono", "migrate"] }
uuid = { version = "1", features = ["v4", "serde"] }
chrono = { version = "0.4", features = ["serde"] }
tower = "0.4"
tower-http = { version = "0.5", features = ["trace", "cors", "request-id"] }
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "json"] }
anyhow = "1"
thiserror = "1"
```

### Challenges

- [ ] Boot an Axum app with structured JSON logging from day one
- [ ] Define your error type using `thiserror`. Never use `.unwrap()` in handlers
- [ ] Write a `/health` endpoint that checks DB connectivity, not just process liveness
- [ ] Add `tower-http` request ID middleware — every request gets a UUID in headers
- [ ] Set up `sqlx` migrations. Never touch the schema by hand again

### Questions to answer before moving on

- What's the difference between `liveness` and `readiness` in health checks?
- Why should your error type implement both `Display` and the Axum `IntoResponse` trait?
- What does a request ID give you that a timestamp doesn't?

---

## Phase 1 — API Design Under Pressure

**Goal:** Design endpoints that won't embarrass you in six months.

### Versioning

Version from day one. You will regret it if you don't.

```
/api/v1/accounts
/api/v1/accounts/{id}/transactions
```

**Challenges:**

- [ ] Implement path-based versioning with Axum routers
- [ ] Create a `v2` router that changes the transaction response shape — without breaking `v1`
- [ ] Add an `X-API-Version` response header to every response
- [ ] Write a middleware that rejects requests to deprecated versions with `410 Gone`

**The hard question:** If a client sends `v1` requests and you need to change your DB schema, how do you maintain backward compatibility at the serialization layer without duplicating your entire model?

Hint: look at `serde`'s `#[serde(rename)]`, `#[serde(alias)]`, and newtype patterns.

---

### Pagination

Broken pagination is a silent killer. Offset pagination lies to you.

**Challenges:**

- [ ] Implement **offset pagination** first: `?page=1&per_page=20`
- [ ] Benchmark it on 1M rows. Watch it die.
- [ ] Implement **cursor-based pagination**: `?after=<opaque_cursor>&limit=20`
- [ ] The cursor must be opaque (base64-encoded), stable under inserts, and not expose internal IDs
- [ ] Return a `pagination` envelope in every list response:

```json
{
  "data": [...],
  "pagination": {
    "next_cursor": "eyJ...",
    "has_more": true,
    "limit": 20
  }
}
```

**The hard question:** What happens to your cursor when a row that would have appeared in the result set gets deleted between page 1 and page 2?

---

### Idempotency

This is the whole game for payments.

**Challenges:**

- [ ] Add `Idempotency-Key` header support to all mutating endpoints (`POST`, `PATCH`)
- [ ] On the first request with a key: execute and store `(key, status_code, response_body, expires_at)` in PostgreSQL
- [ ] On a repeat request with the same key: return the stored response without re-executing
- [ ] Reject requests that reuse a key with a different request body (return `422`)
- [ ] Keys expire after 24 hours — enforce this at the DB level with a background worker
- [ ] Protect the idempotency check with a DB-level lock (hint: `SELECT ... FOR UPDATE`)

**The race to break it:** Simulate 10 concurrent requests with the same idempotency key hitting your API simultaneously. Only one should execute. The other 9 should get the cached result or a `409 Conflict` if the first hasn't finished yet.

```bash
# Use this to test
for i in {1..10}; do
  curl -X POST http://localhost:3000/api/v1/transfers \
    -H "Idempotency-Key: test-key-001" \
    -H "Content-Type: application/json" \
    -d '{"from": "acc_1", "to": "acc_2", "amount": 100}' &
done
wait
```

---

## Phase 2 — PostgreSQL That Fights Back

**Goal:** Learn that your database is not your friend by default.

### Schema Design

```sql
-- Accounts
CREATE TABLE accounts (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_id    UUID NOT NULL,
    currency    CHAR(3) NOT NULL,
    balance     BIGINT NOT NULL DEFAULT 0,  -- always store money in cents
    version     BIGINT NOT NULL DEFAULT 0,  -- optimistic locking
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Transactions (immutable ledger)
CREATE TABLE transactions (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id      UUID NOT NULL REFERENCES accounts(id),
    amount          BIGINT NOT NULL,        -- positive = credit, negative = debit
    balance_after   BIGINT NOT NULL,
    idempotency_key TEXT,
    type            TEXT NOT NULL,
    metadata        JSONB,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Transfers (links two transaction entries)
CREATE TABLE transfers (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    debit_txn_id    UUID NOT NULL REFERENCES transactions(id),
    credit_txn_id   UUID NOT NULL REFERENCES transactions(id),
    status          TEXT NOT NULL DEFAULT 'pending',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
```

### Challenges

**Transactions & Consistency**

- [ ] Implement a `transfer` operation that debits one account and credits another atomically
- [ ] Use a single DB transaction. Verify with `BEGIN` / `COMMIT` in your `sqlx` code
- [ ] Enforce that `balance >= 0` at the DB level — never only in application code
- [ ] Implement **optimistic locking** on `accounts.version`. Detect mid-flight conflicts and return `409`
- [ ] Test your transfer under concurrent load. Use `pgbench` or write a small Tokio stress test

**The deadlock challenge:** Two concurrent transfers — A→B and B→A simultaneously. Do they deadlock? Why? Fix it. Hint: always acquire locks in a consistent order by account ID.

---

**Indexing**

- [ ] Run `EXPLAIN ANALYZE` on every query you write. Put it in a habit.
- [ ] Add indexes for your most common access patterns. Predict before you measure.
- [ ] Create a partial index for `transactions WHERE type = 'transfer'`
- [ ] Experiment with a covering index (include non-key columns to avoid heap fetches)
- [ ] Find one query where adding an index makes it slower. Understand why.

---

**Partitioning**

- [ ] Partition `transactions` by `created_at` using range partitioning (monthly)
- [ ] Write a Rust scheduled task that creates next month's partition in advance
- [ ] Verify that queries with a date filter use partition pruning (`EXPLAIN` will show you)
- [ ] Drop a 6-month-old partition. Feel nothing. That's the point.

---

**Read Replicas & Consistency Tradeoffs**

- [ ] Set up a streaming replica with Docker Compose (primary + replica)
- [ ] Route read queries (`GET /transactions`) to the replica
- [ ] Route write queries to the primary
- [ ] Deliberately introduce replication lag. Show that a write followed immediately by a read can return stale data.
- [ ] Implement **read-your-writes consistency**: after a write, read from primary for 1 second before falling back to replica

```rust
// Pseudocode for your connection pool strategy
enum DbTarget {
    Primary,
    Replica,
    PrimaryIfRecentWrite { account_id: Uuid },
}
```

---

## Phase 3 — Caching: The Art of Controlled Staleness

**Goal:** Make reads fast. Accept that caches lie. Know when it matters.

### Setup

Add Redis to your stack:

```toml
redis = { version = "0.24", features = ["tokio-comp"] }
```

### Cache Strategies — implement all three, compare them

**Read-Through**
```
client → app → [cache miss] → DB → populate cache → return
client → app → [cache hit]  → return from cache
```

**Write-Through**
```
client → app → write to DB → immediately update cache → return
```

**Write-Behind (async)**
```
client → app → write to cache → return → async worker → write to DB
```

---

### Challenges

- [ ] Cache account balances with a 5-second TTL. Is 5 seconds acceptable for a payments API?
- [ ] Cache paginated transaction lists. What's your cache key? How does it change per cursor?
- [ ] Implement cache invalidation on account update — invalidate the exact keys that reference that account
- [ ] Find your **hot key problem**: simulate 10,000 concurrent reads for a single popular account. Watch Redis CPU spike. Fix it with local in-process caching (a `DashMap` in Rust)
- [ ] Implement **cache stampede protection** with a distributed lock: when the cache is cold, only one request populates it, others wait

**The consistency trap:** A user transfers $100. Their balance in the cache shows the old value for up to 5 seconds. Write a test that catches this and explain when it's acceptable versus when it's a bug.

---

### TTL Strategy

Build a tiered TTL system:

| Data | TTL | Rationale |
|---|---|---|
| Account balance | 3s | Frequently written, short staleness window |
| Transaction list | 30s | Append-only, cursor invalidates naturally |
| Account metadata | 5m | Rarely changes |
| Exchange rates | 1m | External dependency, moderate freshness |
| Idempotency results | 24h | Must survive for full key lifetime |

---

## Phase 4 — Async Systems: When the Request Ends Before the Work Does

**Goal:** Learn that synchronous APIs are a lie over long timescales.

### The problem

When you process a payment, you need to:
1. Debit the sender
2. Credit the receiver
3. Send a webhook to both parties
4. Update fraud scoring
5. Emit an event for analytics
6. Notify the mobile app

You cannot do all of this in one HTTP request without lying to the client about latency.

---

### Queues First — Start Simple

Use PostgreSQL as a queue before reaching for Kafka:

```sql
CREATE TABLE job_queue (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    job_type    TEXT NOT NULL,
    payload     JSONB NOT NULL,
    status      TEXT NOT NULL DEFAULT 'pending',
    attempts    INT NOT NULL DEFAULT 0,
    max_attempts INT NOT NULL DEFAULT 3,
    run_after   TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_error  TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
```

**Challenges:**

- [ ] Write a Tokio worker that polls `job_queue` with `SELECT ... FOR UPDATE SKIP LOCKED`
- [ ] Implement exponential backoff: `run_after = now() + interval '2^attempts seconds'`
- [ ] After `max_attempts` failures, move the job to a `dead_letter_queue` table
- [ ] Add a `/admin/dead-letters` endpoint to inspect and re-queue failed jobs
- [ ] Make your job consumer **idempotent** — processing the same job twice must produce the same result

---

### Kafka — Scale the Async

- [ ] Add Kafka to your Docker Compose setup
- [ ] Use the `rdkafka` crate to produce `transaction.created` events
- [ ] Write a separate consumer binary that reads these events and updates read models
- [ ] Implement **at-least-once delivery**: your consumer must handle duplicate messages
- [ ] Add a `processed_event_ids` table to deduplicate
- [ ] Simulate a consumer crash mid-batch. Verify no events are lost or double-applied
- [ ] Implement a **dead letter topic** for messages that fail after N retries

**The ordering problem:** Kafka guarantees order within a partition. If two transfers for the same account land in different partitions, your read model may apply them out of order. Fix it by partitioning on `account_id`.

---

### Retries & Backoff

Implement this in your HTTP client for outbound webhook delivery:

```rust
// Exponential backoff with jitter
fn next_retry_delay(attempt: u32) -> Duration {
    let base = Duration::from_secs(2u64.pow(attempt));
    let jitter = Duration::from_millis(rand::random::<u64>() % 1000);
    base + jitter
}
```

Retries without jitter cause **thundering herd** — all failed clients retry at exactly the same moment. Add jitter. Always.

---

## Phase 5 — Distributed Systems Basics

**Goal:** Understand what you're buying and what you're giving up.

### Load Balancing

- [ ] Run 3 instances of your API behind nginx
- [ ] Verify that your idempotency implementation still works — keys must be shared state (DB/Redis), not in-process memory
- [ ] Add sticky sessions for WebSocket connections (future feature) — understand why they conflict with horizontal scaling
- [ ] Simulate one instance dying mid-request. Verify the client sees a clean error, not a hang

---

### Leader-Follower Replication Deep Dive

- [ ] Measure replication lag under write load: `SELECT now() - pg_last_xact_replay_timestamp()`
- [ ] Set up a **failover test**: kill the primary, promote the replica, verify your app reconnects
- [ ] Understand the difference between **synchronous** and **asynchronous** replication — change your PostgreSQL config and measure the latency cost of `synchronous_commit = on`

---

### Sharding (Application-Level)

- [ ] Add a `shard_id` to your account table
- [ ] Implement consistent hashing to route accounts to shards by `account_id`
- [ ] Write a cross-shard transfer — two accounts on different shards. Use a **two-phase commit** pattern (or a saga)
- [ ] Explain why cross-shard transactions are painful and what it costs to avoid them

---

### CAP Tradeoffs — Make Explicit Decisions

For each of these scenarios, write a `DECISIONS.md` entry with your choice and rationale:

| Scenario | Choose |
|---|---|
| Network partition during a transfer | Consistency or Availability? |
| Balance read during replica lag | Stale read or wait for primary? |
| Idempotency store unreachable | Reject request or proceed without dedup? |
| Kafka consumer falls behind by 10k messages | Pause ingestion or serve stale read model? |

There are no correct answers. There are only tradeoffs you've thought through and tradeoffs you haven't.

---

### Service Discovery

- [ ] Add a second service (e.g., a `fraud-check` service in any language)
- [ ] Register it in Consul or use Docker's DNS
- [ ] Call it from your Rust API with a timeout and circuit breaker
- [ ] Implement the **circuit breaker pattern** manually:

```rust
enum CircuitState {
    Closed,       // Normal operation
    Open,         // Failing fast, not calling downstream
    HalfOpen,     // Tentatively retrying
}
```

When the fraud service is down, your API should fail fast (not hang) and decide: reject the payment, or allow it with a flag?

---

## Phase 6 — Reliability & Observability

**Goal:** Know what's happening in production before your users do.

### Structured Logging

Every log line must be JSON. Every log line must have:

```json
{
  "timestamp": "2024-01-15T10:30:00Z",
  "level": "info",
  "request_id": "550e8400-e29b-41d4-a716-446655440000",
  "account_id": "acc_xyz",
  "action": "transfer.completed",
  "duration_ms": 42,
  "message": "Transfer processed successfully"
}
```

**Challenges:**

- [ ] Use `tracing` with `tracing-subscriber` in JSON mode
- [ ] Propagate `request_id` through every log line in a request's span using `tracing::Span`
- [ ] Never log PII: no raw account numbers, no full card numbers, no emails in payloads
- [ ] Add a log sampling rule: debug logs sampled at 1%, info at 100%

---

### Metrics

- [ ] Expose a `/metrics` endpoint in Prometheus format (use `metrics` + `metrics-exporter-prometheus` crates)
- [ ] Instrument these:
  - `http_requests_total` — labeled by method, path, status code
  - `http_request_duration_seconds` — histogram, labeled by path
  - `db_query_duration_seconds` — per query type
  - `transfer_amount_total` — counter of money moved (in cents)
  - `idempotency_cache_hits_total` vs `misses_total`
  - `queue_depth` — jobs waiting in job_queue

---

### Distributed Tracing

- [ ] Add OpenTelemetry with `opentelemetry` + `opentelemetry-otlp` crates
- [ ] Send traces to a local Jaeger instance
- [ ] Ensure a single transfer creates a trace that spans: HTTP handler → DB write → cache invalidation → queue enqueue
- [ ] Propagate the trace context to your Kafka consumer so async jobs appear in the same trace

---

### SLOs & Alerts

Define these SLOs for your API:

```yaml
slos:
  - name: transfer_success_rate
    target: 99.9%
    window: 30d
    metric: successful_transfers / total_transfers

  - name: p99_latency
    target: 500ms
    window: 1h
    metric: http_request_duration_seconds{path="/api/v1/transfers", quantile="0.99"}

  - name: idempotency_correctness
    target: 100%
    window: 7d
    description: "No duplicate charges must ever occur"
```

- [ ] Write Prometheus alerting rules for each SLO
- [ ] Define an **error budget**: if your 99.9% SLO has a 30-day window, how many minutes of downtime are allowed?
- [ ] Simulate an incident: turn off your DB, watch alerts fire, write a postmortem template

---

### Debugging Production Issues — The Runbook

For each failure mode below, write a runbook entry in `docs/runbooks/`:

| Incident | Symptoms | Diagnostic Steps | Mitigation |
|---|---|---|---|
| Balance went negative | Customer complaint, negative value in DB | Check transaction log for race condition | Rollback via compensating transaction |
| Duplicate charge | Two transactions, same idempotency key | Check `idempotency_keys` table for key collision | Refund duplicate, fix lock logic |
| API latency spike | p99 > 2s, DB CPU high | `EXPLAIN ANALYZE` slow query log | Kill long-running queries, add index |
| Dead letter queue growing | Worker not processing failures | Check worker logs, DB connectivity | Manual re-queue after fix |
| Kafka consumer lag | Events delayed by minutes | Check consumer group offset lag | Scale consumers, check for poison pill |

---

## The Final Boss

When you've completed all phases, you will:

1. **Load test** with 1,000 concurrent users running transfers for 10 minutes (`k6`, `wrk`, or write your own Tokio harness)
2. **Chaos test**: randomly kill DB connections, introduce network latency, drop Kafka messages
3. **Correctness audit**: at the end of the load test, verify the ledger is balanced — sum of all credits must equal sum of all debits
4. **Write a 1-page architecture decision record (ADR)** for the three hardest design decisions you made

If the ledger balances and no money vanished: you built an API that survives real clients.

---

## Project Structure (suggested)

```
payments-api/
├── src/
│   ├── main.rs
│   ├── config.rs
│   ├── errors.rs                  # Your unified error type
│   ├── db/
│   │   ├── mod.rs
│   │   ├── pool.rs                # Primary + replica pool setup
│   │   └── migrations/
│   ├── api/
│   │   ├── mod.rs
│   │   ├── v1/
│   │   │   ├── accounts.rs
│   │   │   ├── transactions.rs
│   │   │   └── transfers.rs
│   │   └── v2/
│   ├── middleware/
│   │   ├── idempotency.rs
│   │   ├── request_id.rs
│   │   └── versioning.rs
│   ├── cache/
│   │   ├── mod.rs
│   │   └── strategies.rs
│   ├── queue/
│   │   ├── worker.rs
│   │   └── jobs.rs
│   ├── kafka/
│   │   ├── producer.rs
│   │   └── consumer.rs
│   └── observability/
│       ├── metrics.rs
│       └── tracing.rs
├── workers/                       # Separate binaries
│   ├── job-worker/
│   └── kafka-consumer/
├── migrations/
├── docs/
│   ├── decisions/                 # ADRs
│   └── runbooks/
├── tests/
│   ├── integration/
│   └── load/
├── docker-compose.yml             # postgres primary+replica, redis, kafka, jaeger
└── Cargo.toml
```

---

## Docker Compose (starter)

```yaml
version: "3.9"
services:
  postgres-primary:
    image: postgres:16
    environment:
      POSTGRES_DB: ledger
      POSTGRES_USER: ledger
      POSTGRES_PASSWORD: ledger
    ports: ["5432:5432"]

  postgres-replica:
    image: postgres:16
    environment:
      POSTGRES_DB: ledger
      POSTGRES_USER: ledger
      POSTGRES_PASSWORD: ledger
    ports: ["5433:5432"]

  redis:
    image: redis:7-alpine
    ports: ["6379:6379"]

  kafka:
    image: confluentinc/cp-kafka:7.5.0
    environment:
      KAFKA_BROKER_ID: 1
      KAFKA_ZOOKEEPER_CONNECT: zookeeper:2181
      KAFKA_ADVERTISED_LISTENERS: PLAINTEXT://kafka:9092
    ports: ["9092:9092"]
    depends_on: [zookeeper]

  zookeeper:
    image: confluentinc/cp-zookeeper:7.5.0
    environment:
      ZOOKEEPER_CLIENT_PORT: 2181

  jaeger:
    image: jaegertracing/all-in-one:1.54
    ports:
      - "16686:16686"  # UI
      - "4317:4317"    # OTLP gRPC
```

---

## Rules

1. No `unwrap()` in handler code. Ever.
2. Every DB schema change goes through a migration file. No exceptions.
3. Every design decision gets a one-line comment explaining *why*, not *what*.
4. If you copy a snippet from the internet, you must be able to delete it and rewrite it from memory within a week.
5. The ledger must always balance. This is non-negotiable.

---

## Resources

- [Axum docs](https://docs.rs/axum)
- [SQLx docs](https://docs.rs/sqlx)
- [The Little Book of Rust Macros](https://danielkeep.github.io/tlborm/book/)
- [Designing Data-Intensive Applications — Kleppmann](https://dataintensive.net/) ← read this
- [PostgreSQL: The Idempotency Problem](https://brandur.org/idempotency-keys) — Brandur Leach
- [You Don't Need Kafka](https://www.warpstream.com/blog/you-dont-need-kafka) — then decide if you do
- [The SRE Book](https://sre.google/sre-book/table-of-contents/) — error budgets and SLOs

---

*Built to break. Designed to survive.*
