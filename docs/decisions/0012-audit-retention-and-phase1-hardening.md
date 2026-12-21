# ADR 0012: Privileged Audit Retention and Phase 1 Hardening

- Status: Accepted
- Date: 2026-12-21
- Deciders: JIXIA Architecture Group
- Supersedes: none

## Status

Accepted as Wave 4 PR-1 decisions W4-D1 through W4-D4. This ADR complements
[ADR 0009](0009-archival-retention-and-audit-redaction.md) and
[ADR 0011](0011-outbox-dispatch-and-retention.md) with privileged 365-day
audit hot retention, deterministic archive export and the two Wave 3 leftover
hardening fixes.

## Context

`core.audit_logs` is append-only for `jixia_app`, and its append-only trigger
rejects every `UPDATE` and `DELETE` with SQLSTATE `42501`. D4 requires audit
rows to be retained hot for 365 days and then physically cleaned by a
privileged maintenance procedure that preserves append-only guarantees for all
retained rows. The 17 core table definitions and the Phase 0 schema baseline
must remain untouched.

Two constraints shape the implementation. First, `jixia_audit_retention` must
have no table-level or column-level `UPDATE` privilege on `core.audit_logs`,
while PostgreSQL 19 requires an `UPDATE` privilege for
`SELECT ... FOR UPDATE SKIP LOCKED`; the contract resolves this with a
transaction-level tenant advisory lock and a delete CTE that does not use
`FOR UPDATE`. Second, archive files are named
`<tenant_external_id>-<batch_id>.jsonl` and `.manifest.json` before the
database registration, so the batch identifier is generated with
`Uuid::now_v7()` before export and passed explicitly to the registration
function rather than relying on a placeholder URI or a later `archive_uri`
update.

Wave 3 also left two test and runtime hardening gaps: test slugs could exceed
the 64-character slug limit when a seven-digit process identifier was nested
twice, and the outbox dispatcher shared a single error streak across dispatch,
database clock and retention failures.

## Decision

- **W4-D1 Privileged retention migration:** `migrations/0005_wave4_audit_retention.sql`
  creates the NOLOGIN/BYPASSRLS `jixia_audit_retention` role, grants only
  schema usage, `SELECT`/`INSERT`/`DELETE` on `core.audit_logs` and `SELECT` on
  `core.tenants`, and replaces `core.prevent_audit_log_mutation()` while
  keeping it `SECURITY INVOKER` with `SET search_path = pg_catalog`. The
  trigger permits a `DELETE` only when `current_user` is
  `jixia_audit_retention`, the transaction-local setting
  `jixia.audit_retention_purge` equals `on`, and `OLD.occurred_at` is strictly
  older than 365 days; every other `UPDATE` or `DELETE` raises SQLSTATE
  `42501`.
- **W4-D2 Archive metadata and privileged functions:** `runtime.audit_archive_batches`
  stores immutable export metadata with `PRIMARY KEY DEFAULT uuidv7()`,
  fail-closed `ENABLE`/`FORCE ROW LEVEL SECURITY` tenant isolation, strict
  range/cutoff/lifecycle/conservation `CHECK` constraints and an index on
  `(tenant_id, status, exported_at DESC)`. `jixia_app` receives no table or
  function privileges. Four `SECURITY DEFINER` functions owned by
  `jixia_audit_retention` with `search_path = pg_catalog` expose tenant
  discovery, deterministic cursor export, explicit-id batch registration and
  chunked idempotent purge. `runtime.purge_archived_audit_chunk` first takes
  `pg_advisory_xact_lock(hashtextextended('jixia.audit_retention:' ||
  p_tenant_id::text, 0))`, then locks the batch row, then deletes only rows in
  the strict archived `(occurred_at, id)` interval below the cutoff, enforces
  `purged_rows + deleted_rows <= row_count`, and in the same transaction marks
  the batch `purged` and inserts the `audit.retention.purged` summary row. The
  delete CTE deliberately avoids `FOR UPDATE SKIP LOCKED`.
- **W4-D3 Pure domain rules, kernel maintenance and CLI:** `crates/domain-audit`
  owns the pure 365-day cutoff validation, archive batch bounds, cursor
  monotonicity, purge conservation, deterministic JSONL line formatting and
  manifest serialization rules with 1,000-case property tests.
  `crates/kernel/src/audit_retention.rs` connects only to a privileged
  maintenance URL with `disable_statement_logging()` (which disables both
  regular and slow statement logging) and rejects `jixia_app`, exports
  deterministic JSONL rows mirroring the `core.audit_logs` columns with
  canonical UTC timestamps to a synced temporary file, hashes
  it with SHA-256, writes the manifest atomically, registers the batch through
  `runtime.register_audit_archive_batch(p_batch_id, ...)`, re-reads and
  verifies both files against the database row before any deletion, and loops
  independent short transactions over `runtime.purge_archived_audit_chunk`
  for recovery and cleanup. `apps/server/src/main.rs` dispatches
  `maintenance audit-retention --export-dir <path> [--batch-size <1..5000>]
  [--cutoff <RFC3339-UTC>] [--dry-run]` using `std::env::args()` without
  `clap`; connection resolution prefers `AUDIT_MAINTENANCE_DATABASE_URL`,
  falls back only to `MIGRATOR_DATABASE_URL`, and never reads
  `DATABASE_URL`. `--dry-run` performs read-only counts and creates no files.
- **W4-D4 Leftover hardening:** `apps/server/tests/support/mod.rs` provides a
  structurally bounded, lowercase, hyphen-separated `unique_slug(prefix)`
  whose compact hexadecimal suffix leaves room for the 64-character limit,
  and the affected Wave 1/Wave 3 tests use it. `OutboxDispatcher` separates
  `DispatchRoundOutcome` and maintains independent
  `dispatch_error_streak`, `clock_error_streak` and `retention_error_streak`
  states: full dispatch success resets only the dispatch streak, partial
  dispatch progress uses a short idle-wait-capped delay without incrementing
  the dispatch streak, and clock or retention failures back off independently
  without blocking the main dispatch loop.

## Consequences

- `core.audit_logs` keeps its frozen privileges and append-only contract;
  cleanup is restricted to expired archived ranges and the maintenance role
  has no update path on audit rows.
- Same-tenant purge runs are serialized by the tenant advisory lock, while
  different tenants and concurrent `audit_pool` inserts remain lock-free with
  respect to each other. A crash after export registration is recoverable
  because the `exported` batch row points at the verified archive files.
- Audit archive files are deterministic for a given batch and retained on
  disk after purge; any missing, malformed, truncated or hash-mismatched file
  fails verification with zero database deletions.
- The 17 core tables, migrations `0001` to `0004`, OpenAPI, JSON Schemas,
  fixtures, generated clients, dependency lists, `deny.toml` and
  `docker-compose.yml` remain unchanged. Runtime table count becomes five and
  runtime function count becomes eight.
- A failing tenant can no longer starve healthy tenants through a shared
  exponential backoff, and retention failures are retried independently
  without being reset by successful dispatch rounds.

## Evidence

- `crates/domain-audit/tests/pbt.rs` runs 1,000 cases per property with fixed
  seed `0x004a_4958_4941` for the Wave 4 cutoff floor, archive cursor/bounds,
  purge conservation and deterministic JSONL/manifest properties.
- `crates/kernel/tests/migrations.rs` verifies migration 0005 idempotency,
  five runtime tables, eight runtime functions, role privileges including
  false table-level and column-level `UPDATE` on `core.audit_logs`, the
  ten-parameter registration signature, trigger hardening and
  `MIGRATION_BASELINE_DIFF_ZERO` for the 17 core tables.
- `crates/kernel/tests/wave4_audit_retention.rs` exercises SQLSTATE `42501`
  trigger rejections for `postgres`, `jixia_app` and `jixia_audit_retention`
  with the purge GUC enabled, `jixia_app` zero privileges, the
  `runtime.audit_archive_batches` FORCE RLS mutation gate, register
  validation (non-UUIDv7, duplicate primary key, recent cutoff and invalid
  SHA-256), chunked purge conservation and summary insertion, disk tamper and
  missing-manifest zero-deletion rejection, restart recovery, idempotent
  rerun, `EXPLAIN (ANALYZE, BUFFERS)` plans using
  `audit_logs_tenant_occurred_idx`, and concurrent purge with `audit_pool`
  writes showing `pg_stat_database` deadlock delta zero and no `40P01`
  markers.
- `apps/server/tests/wave4_audit_retention_cli.rs` runs the compiled server
  binary for dry-run, cutoff rejection, explicit-export recovery, JSONL and
  manifest tamper rejection, normal chunked purge, idempotent rerun, live
  `GET /api/v1/audit-logs` decoding of the maintenance summary row against
  the strict audit-log schema, DEBUG canary password non-leakage, and a
  1,000-case `unique_slug` property test.
- `crates/kernel/src/outbox/dispatcher.rs` contains deterministic state tests
  and a 1,000-case property test for independent dispatch, clock and retention
  backoff streaks; `crates/kernel/tests/wave3_outbox.rs` adds the real
  PostgreSQL partial-tenant-failure non-starvation test and independent
  retention backoff regression.
- `scripts/verify_contracts.py` and `scripts/test_verify_contracts.py` enforce
  the 0005 statement whitelist, zero-`UPDATE` grant rule, advisory lock and
  ten-parameter registration signature, plus negative mutation cases.

## Alternatives

- **Granting `UPDATE` on `core.audit_logs` to satisfy `FOR UPDATE`:** rejected
  because it weakens the frozen least-privilege audit baseline even though the
  trigger would still reject updates; the tenant advisory lock plus plain
  delete CTE preserves strict zero-`UPDATE` privileges.
- **Dropping the batch id from filenames or using a placeholder archive URI:**
  rejected because the contract fixes the filename shape, and a placeholder
  would require a later database update and leave crash-window ambiguity.
- **Deleting archive files after purge or skipping disk re-read:** rejected
  because verifiable archival and tamper detection require durable files and
  a disk-to-database SHA-256/row-count comparison before any deletion.
- **Keeping one shared dispatcher error streak:** rejected because a single
  bad tenant or retention failure would force healthy tenants into long
  exponential backoff and could starve repeated work.
