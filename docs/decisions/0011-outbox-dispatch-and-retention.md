# ADR 0011: Transactional Outbox Dispatch and Retention

- Status: Accepted
- Date: 2026-12-20
- Deciders: JIXIA Architecture Group
- Supersedes: none

## Status

Accepted as Wave 3 decisions W3-D3 through W3-D8. This ADR complements
[ADR 0009](0009-archival-retention-and-audit-redaction.md) with the dispatch,
dead-letter, consumer idempotency and retention mechanisms for
`core.outbox_events`.

## Context

Wave 0 through Wave 2 wrote outbox events atomically with allowed PEP
decisions, but no component claimed pending rows, published envelopes, tracked
delivery attempts, moved exhausted events to `dead_letter` or pruned dispatched
events after 30 days. The application pool uses the least-privilege
`jixia_app` role with `NOBYPASSRLS` and no `DELETE` privilege on
`core.outbox_events`, while all 17 core tables are frozen and protected by
FORCE RLS. Any new dispatcher therefore needs cross-tenant tenant discovery and
restricted cleanup without weakening core RLS, core grants or the Phase 0
schema baseline.

The frozen event contract requires correlation, causation, `hop_count <= 8`,
at-least-once delivery with consumer idempotency on `event_id`, exponential
retry with a bounded budget, permanent dead-letter retention and 30-day
dispatched retention.

## Decision

- **W3-D3 Embedded runtime:** `apps/server` starts the dispatcher as an embedded
  Tokio background task in `apps/server/src/outbox_runtime.rs` after bootstrap.
  `JIXIA_OUTBOX_DISPATCHER_ENABLED` defaults to `true`. Idle waiting is driven
  by the database clock through `runtime.outbox_next_due_at()` and
  `JIXIA_OUTBOX_IDLE_WAIT_MS`. HTTP shutdown and the dispatcher share a
  `tokio::sync::watch` signal; SIGINT/SIGTERM stops new claims, finishes the
  current tenant batch commit, joins the task and then closes both pools.
  `AppState` and `serve_with_shutdown` signatures are unchanged and no new HTTP
  or health endpoint was added. The kernel dispatcher accepts a shutdown future
  so `crates/kernel` does not depend on Tokio, preserving the locked crate
  dependency matrix and `deny.toml` wrappers.
- **W3-D4 Migration 0004:** `migrations/0004_wave3_outbox_dispatch.sql` adds only
  `runtime` objects plus the NOLOGIN/BYPASSRLS `jixia_outbox_worker` role:
  `runtime.outbox_consumer_receipts` with composite primary key
  `(tenant_id, consumer_name, event_id)`, composite tenant/event FK with
  `ON DELETE CASCADE`, `ENABLE` and `FORCE ROW LEVEL SECURITY` fail-closed
  tenant policy, `REVOKE ALL FROM PUBLIC`, `jixia_app` `SELECT`/`INSERT` only
  and four `SECURITY DEFINER` functions owned by `jixia_outbox_worker` with
  `search_path = pg_catalog`:
  `runtime.outbox_dispatch_tenants()`, `runtime.outbox_next_due_at()`,
  `runtime.outbox_retention_tenants(p_dispatched_before)` and
  `runtime.prune_dispatched_outbox(p_tenant_id, p_dispatched_before)`. The
  prune function is fail-closed on `app.current_tenant_id = p_tenant_id` and
  deletes only `status = 'dispatched'` rows strictly older than the cutoff plus
  their receipts.
- **W3-D5 Transport and consumer idempotency:** no third-party dependency was
  added. `EventTransport` is a boxed-future port in
  `crates/kernel/src/outbox/transport.rs`; the default `TracingTransport`
  publishes structured metadata fields only and never logs payload contents or
  secrets. Consumer idempotency uses
  `try_claim_consumer_receipt` against `runtime.outbox_consumer_receipts`
  inside the consumer's tenant transaction. External webhooks and message
  brokers remain Phase 4 work.
- **W3-D6 State machine and hop limit:** `pending -> dispatched` and
  `pending -> dead_letter` are the only transitions; both terminal states are
  irreversible. Successful and failed attempts increment `attempts`. Defaults
  are `max_attempts = 5` (`1..=20`), `base_backoff_ms = 1000`
  (`100..=60000`), `max_backoff_secs = 3600` (`1..=86400`, converted to
  milliseconds and at least `base`), batch size `50` (`1..=500`), idle wait
  `1000 ms` (`50..=60000`) and retention interval `3600 s` (`60..=86400`).
  Backoff is `min(base * 2^(attempts-1), max)` computed with saturating
  `u128` math. Permanent failures, invalid envelopes and unsupported
  `event_version != 1` dead-letter immediately. `hop_count` `0..=8` is
  deliverable. `enqueue_derived_event` locks the parent with
  `FOR NO KEY UPDATE`, derives `hop_count + 1`, `causation_id` from the parent
  event UUID and inherits `correlation_id` for `0..=7`. At `hop_count = 8` it
  returns `INVALID_EVENT`, inserts no child and atomically moves a still
  `pending` parent to `dead_letter` without reverting terminal parents; the
  database check still rejects `hop_count = 9` with SQLSTATE `23514`.
- **W3-D7 Write-path boundaries:** all PEP-allowed writes keep their atomic
  business row, `authz.allow` audit row and outbox row. Login, logout,
  registration and system bootstrap remain audit-only as frozen in Wave 0
  through Wave 2; no new event semantics were invented for those paths.
- **W3-D8 Retention scope:** Wave 3 implements only the 30-day outbox cleanup.
  `dispatched` events with `dispatched_at IS NOT NULL` strictly older than 30
  days are deleted together with their consumer receipts; `dead_letter` rows
  are kept permanently and `pending` rows are never removed by time. The
  365-day audit hot-retention cleanup remains a Wave 4 privileged maintenance
  procedure in P1-T14 and does not alter the append-only audit baseline.

## Consequences

- Self-hosted deployments publish outbox events by default without an extra
  worker process; operators can disable dispatch with
  `JIXIA_OUTBOX_DISPATCHER_ENABLED=false` for deterministic contract tests or
  rollback without schema changes.
- Dispatch is at-least-once. Consumers must call
  `try_claim_consumer_receipt` and execute side effects in the same tenant
  transaction; a rollback also rolls back the receipt so redelivery executes
  the side effect once.
- Delivery claims use `FOR UPDATE SKIP LOCKED` with the
  `outbox_events_tenant_status_available_idx` tenant prefix index. The
  dispatcher never holds business-table locks; derived-enqueue ordering stays
  in the existing L8 lock layer.
- The 17 core tables, `core` grants/indexes/triggers/RLS policies,
  `migrations/0001` to `0003`, `contracts/database/v1/*`, OpenAPI, JSON
  Schemas, fixtures, generated clients and `deny.toml` remain unchanged.
- `dead_letter` rows retain no new error column because `core.outbox_events`
  is frozen; failure reasons are emitted as structured tracing fields.
- Audit physical cleanup beyond 365 days still requires a Wave 4 privileged
  procedure that preserves append-only guarantees.

## Evidence

- `crates/domain-events/tests/pbt.rs` runs 1,000 cases per property with fixed
  seed `0x004a_4958_4941` and `failure_persistence: None` for
  `pbt_wave3_outbox_dispatch_policy`,
  `pbt_wave3_event_derivation_hop_causation`,
  `pbt_wave3_outbox_retention_safety` and
  `pbt_wave3_consumer_receipt_idempotency`.
- `crates/kernel/tests/wave3_outbox.rs` verifies migration 0004 role,
  function, grant and FORCE RLS attributes, PEP transaction commit and rollback
  atomicity, dispatch success/retry/backoff/dead-letter paths, derived
  causation and hop overflow `23514`, 30-day retention idempotency and receipt
  cascade, real database consumer receipt idempotency including rollback
  redelivery, multi-dispatcher `SKIP LOCKED` delivery-once behavior with
  `pg_stat_database.deadlocks` and container `40P01` zero deltas,
  `EXPLAIN (ANALYZE, BUFFERS)` index usage without sequential scans on
  `core.outbox_events`, and the `runtime.outbox_consumer_receipts` FORCE RLS
  mutation gate.
- `apps/server/tests/wave3_outbox_http.rs` exercises the compiled
  `jixia-server` binary against PostgreSQL 19 for enabled auto-dispatch,
  disabled pending retention, SIGTERM exit code 0 with dispatcher join, and
  debug-log canary scanning across HTTP writes, dispatch and dead-letter.
- `scripts/verify_contracts.py` plus `scripts/test_verify_contracts.py` enforce
  migration 0004 statement, role, function, privilege and RLS invariants,
  `domain-events` dependency boundaries and snapshot-mutation negative cases.
- `contracts/database/v1/verify-rls.sql` and
  `contracts/database/v1/verify-rls-mutation.sql` continue to pass untouched on
  PostgreSQL 19, and `crates/kernel/tests/migrations.rs` continues to report
  `MIGRATION_BASELINE_DIFF_ZERO` for the 17 core tables.

## Alternatives

- **Separate worker binary or CLI:** rejected for Phase 1 because the single
  server binary is the self-hosted deployment unit; the dispatcher module and
  port remain separable for later phases.
- **Third-party message broker or HTTP webhook transport:** rejected because no
  new dependency is allowed in Wave 3 and the subscription/routing model is
  Phase 4 scope.
- **Granting `jixia_app` DELETE on `core.outbox_events` or adding a third
  BYPASSRLS pool:** rejected because it weakens least privilege, breaks the
  frozen core grant baseline and the zero-drift migrations catalog differential.
- **In-memory consumer receipts only:** rejected because deduplication would be
  lost across restarts and across concurrent instances.
- **Fixed retry delays or immediate dead-lettering at `hop_count = 8`:** rejected
  because they contradict the event contract and operational backoff needs.
