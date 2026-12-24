# JIXIA OS — M1-01 Final Audit Report

**Document:** `JIXIA-M1-01` compliant Final Audit Report (section 22 structure)
**Version:** 1.0
**Phase:** Phase 2 — Community Domain Foundation
**Baseline:** `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`
**Acceptance decision:** `PASS WITH CONDITIONS`

## 1. Executive Summary

This report records the Phase 2 M1-01 Core implementation audit and integration
gap analysis for JIXIA OS. It audits all 17 modules of the `JIXIA-M1-01` scope
across ten dedicated audit volumes, converts the findings into seventeen gap
records with full traceability to the existing `G-01` to `G-10` register and to
the four `M2-00` Core prerequisite groups, and states the acceptance decision.

Findings in one paragraph. Phase 1 Core is a coherent modular monolith with one
infrastructure entry point, one presentation entry point, a strictly acyclic
crate graph, fail-closed PostgreSQL row level security on every tenant-owned
table, composite `(tenant_id, id)` ownership keys, a single server-side
authorization enforcement point with explicit-deny precedence and non-amplifying
delegation, a transactional outbox with idempotent consumer receipts, and an
append-only audit trail. The audit found **zero P0 security or
tenant-isolation vulnerabilities** in Phase 1. All four executable scenarios of
contract section 6.3 are rejected with real evidence; the two remaining
scenarios are `Not Applicable` because attachments and caching do not exist yet.
All seven scenarios of section 10.6 and all eight scenarios of section 16.3 are
covered.

Verified before M1 edits against the frozen baseline working tree:

- `git rev-parse HEAD` equals
  `cfb903b9ac94d21778f4743cccb5a87be314b052ec8292ddc9899be36eea1052`.
- `Cargo.toml:3-14` lists ten workspace members: `crates/contracts`,
  `crates/kernel-boundary`, `crates/domain-identity`, `crates/domain-space`,
  `crates/domain-authz`, `crates/domain-audit`, `crates/domain-resources`,
  `crates/domain-events`, `crates/kernel`, `apps/server`.
- `Cargo.toml:50-55` sets workspace lints `unsafe_code = "forbid"` and
  `unused_must_use = "deny"`; `rust-toolchain.toml:1-3` pins `stable` with
  `rustfmt` and `clippy`.
- `deny.toml:1-28` bans `chrono` globally and restricts `sqlx` to
  `jixia-kernel` with the `jiff-sqlx` adapter exception (`deny.toml:7`),
  `jiff-sqlx` to `jixia-kernel` (`deny.toml:8`), `axum` to `jixia-server`, and
  `tokio` to an explicit wrapper allowlist (`deny.toml:5-11`).
- `package.json:1-6` and `pnpm-workspace.yaml:1-4` define the single pnpm
  package scope `packages/*`, currently `packages/api-client` with generated
  OpenAPI types and strict Zod v4 schemas.
- `MIGRATION_0001_SQL` through `MIGRATION_0005_SQL` are embedded in
  `crates/kernel/src/migrations.rs:11-56`; migrations are an explicit list,
  not directory auto-discovery.
- The M1 baseline documentation contains the 17-table frozen core schema and
  the Phase 1 evidence record; new M1 docs and ADRs are additive only.

## Workspace and CI baseline

## 2. Audited Repository Version

| Item | Value |
|---|---|
| Repository | `huanghanye0/JIXIA` |
| Git object format | `sha256` |
| Baseline commit | `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9` |
| Baseline ref | `origin/main` |
| Audit branch | `docs/phase2-m1-01-core-audit-gap-analysis` |
| CI evidence | GitHub Actions run `51524492700` on the baseline SHA, 5 of 5 jobs `success` |
| Rust toolchain | `stable` pinned by `rust-toolchain.toml:1-3` |
| Database | PostgreSQL `19.0` (`postgres:19-alpine3.25`) |

CI jobs observed as `success` on `51524492700`:

1. `Rust Contracts, Typestate compile_fail, PBT, Clippy and Cargo-Deny`
2. `PostgreSQL 19 Core Schema DDL, Fail-Closed FORCE RLS and Mutation Gate`
3. `OpenAPI 3.1, TypeScript/Zod Codegen and Three-Way Differential Gate`
4. `Phase 1 Runtime Integration, Concurrency RLS and Live Contract Differential`
5. `Foundation Spec Static Integrity, Link, Language and Guardrail Check`

### Evidence levels used in this report

| Level | Meaning |
|---|---|
| E1 | Executed and observed in this worktree, or observed as a passing CI job on the baseline SHA |
| E2 | Source code and database migrations read in this worktree, not executed for this item |
| E3 | API implementation plus executed integration tests |
| E4 | Test definitions read but not executed for this item |
| E5 | Current design documents |
| E6 | README, TODO or comment statements |

E1 claims in this report are split explicitly into **local E1** (commands run on
this machine against a throwaway PostgreSQL 19 container) and **CI E1**
(GitHub Actions run `51524492700`). A test file existing is not a passing test; an
interface type existing is not an implementation.

### Verification matrix

All commands below were executed after the last document edit in this change
set. Local database work used a throwaway `postgres:19-alpine3.25` container;
no shared development database was mutated.

| # | Command | Result |
|---|---|---|
| 1 | `python3 scripts/verify_contracts.py` | Exit 0, `ALL CONTRACT GUARDRAILS PASSED` |
| 2 | `python3 scripts/test_verify_contracts.py` | Exit 0, `NEGATIVE_GUARDRAIL_SUITE_OK`; measured wall time recorded in the pull request |
| 3 | `cargo fmt --all -- --check` | Exit 0, no output |
| 4 | `cargo clippy --workspace --all-targets -- -D warnings` | Exit 0 |
| 5 | `cargo deny check bans licenses` | Exit 0, `bans ok, licenses ok` |
| 6 | `PROPTEST_CASES=1000 cargo test --workspace -- --nocapture` with real `MIGRATOR_DATABASE_URL`, `DATABASE_URL`, `BASELINE_DATABASE_URL`, `JIXIA_APP_PASSWORD`, `JIXIA_SYSTEM_TOKEN` and `JIXIA_TOKEN_PEPPER` | 52 test targets, 211 tests passed, 0 failed, 0 ignored; 49 properties at `cases=1000 iterations=1000` with seed `0x004a_4958_4941`; `MIGRATION_BASELINE_DIFF_ZERO entries=574`; `W4_HARDENING_COLD_START_OK`; `W4_HARDENING_CONCURRENCY_OK` |
| 7 | `psql -v ON_ERROR_STOP=1 < contracts/database/v1/core-schema.sql` on a fresh container | Exit 0 |
| 8 | `psql -v ON_ERROR_STOP=1 < contracts/database/v1/verify-rls.sql` | Exit 0, `ALL RLS CHECKS PASSED` |
| 9 | `psql -v ON_ERROR_STOP=1 < contracts/database/v1/verify-rls-mutation.sql` | Exit 0, `ALL RLS MUTATION GATE CHECKS PASSED` |

The local workspace run reported no `RUNTIME_DB_TESTS_NOT_CONFIGURED` skip,
because every database-backed target was actually executed.

## 3. Actual Architecture Overview

The repository is a modular monolith with a strict partial-order dependency
graph:

```text
jixia-contracts      (pure types: identifiers, DTOs, state machines, authz, events)
      |
jixia-kernel-boundary (ports, TenantContext, typestate; compile_fail doctests)
      |
6 x jixia-domain-*    (identity, space, authz, audit, resources, events; IO free)
      |
jixia-kernel         (the only SQLx consumer: services, PDP, outbox, audit, migrations)
      |
jixia-server         (the only Axum consumer: middleware, handlers, error mapping)
```

Observed properties (E1 unless stated):

- `Cargo.toml:3-14` lists exactly ten workspace members and no nested workspace.
- `Cargo.toml:50-52` sets `unsafe_code = "forbid"` and `unused_must_use = "deny"`.
- `deny.toml:5-11` bans `chrono` and confines `sqlx`, `jiff-sqlx`, `axum` and
  `tokio` to explicit wrappers. `cargo deny check bans licenses` passes.
- Every `crates/domain-*` manifest depends only on `jixia-contracts`,
  `jixia-kernel-boundary` and `thiserror` (E2, and enforced by the guardrail).
- `apps/server` production sources do not reference the test-only
  `jixia_kernel::sqlx` re-export; `scripts/verify_contracts.py:2607-2610` enforces it.
- The database layer is `core` (17 tables) plus `runtime` (5 tables), all under
  PostgreSQL 19 with `ENABLE` and `FORCE ROW LEVEL SECURITY`.

There is no second infrastructure implementation, no user-centric actor model,
no cache tier, no plugin runtime and no agent runtime. Each absence is either a
deliberate decision (ADR 0024) or a scheduled milestone.

## 4. Existing Core Capabilities

### 17-module audit summary

- `core.outbox_events` (`contracts/database/v1/core-schema.sql:410-435`)
  enforces two-segment lowercase snake_case `event_type` (line 413),
  `event_version >= 1`, `hop_count` in `0..=8`, `status IN
  ('pending','dispatched','dead_letter')`, `attempts >= 0` and an actor FK.
- `crates/contracts/src/events.rs:7-74` defines `MAX_EVENT_HOP_COUNT = 8`,
  closed `EntityType` (15 variants), closed `EventOperation` (5 variants),
  strict `EventPayload` with `#[serde(deny_unknown_fields)]` and the strict
  `EventEnvelope`.
- Repository insertion is `insert_outbox_event`
  (`crates/kernel/src/outbox/repository.rs:30-57`), derived events use
  `enqueue_derived_event` (`crates/kernel/src/outbox/repository.rs:109-210`),
  dispatcher logic is in `crates/kernel/src/outbox/dispatcher.rs`, and
  consumer idempotency is `try_claim_consumer_receipt`
  (`crates/kernel/src/outbox/consumer.rs:5-25`) over
  `runtime.outbox_consumer_receipts`
  (`migrations/0004_wave3_outbox_dispatch.sql:9-37`).

| # | Module | Audit Status | Evidence Level | Key Finding | Owning Module |
|---|---|---|---|---|---|
| G-01 | Capability naming | Two-segment actions such as `community.read` | `CapabilityId` and DB CHECK require three lowercase segments (`crates/contracts/src/primitives.rs:73-82`, `contracts/database/v1/core-schema.sql:180,243`) | Blocker | 25 capabilities use `community.<resource>.<verb>`; two-segment names appear only in a mapping column in M1-06 |
| G-02 | Outbox event naming and payload | PascalCase events such as `CommunityCreated` with rich payload | `core.outbox_events.event_type` requires two-segment snake_case (`contracts/database/v1/core-schema.sql:413`); `EventPayload` is strict with only `{entity_type, entity_id, operation}` and closed enums (`crates/contracts/src/events.rs:9-45`) | Blocker | 15 events use two-segment snake_case; M2-00 extends `EntityType`, `EventOperation`, `AnyEntityId`; payload stays strict |
| G-03 | Membership roles | Community roles on `core.space_memberships` | That table has no role column (`contracts/database/v1/core-schema.sql:148-170`); roles live in `core.roles` + `core.principal_role_assignments` (`contracts/database/v1/core-schema.sql:213-302`) | Blocker | Membership stays in Core; four Community roles become Space-scoped `core.roles` plus assignments; `jixia_app` gains a M2-00 `DELETE` grant on `core.principal_role_assignments`, and the PDP counts Space assignments only for active memberships |
| G-04 | Shared transaction and SQLx wrappers | Domain and infrastructure share one transaction directly | `sqlx` wrapper locked to `jixia-kernel` (`deny.toml:5-11`); `PgTenantTx::executor` is `pub(crate)` (`crates/kernel/src/tenant_tx.rs:140`); `create_space` and `create_resource` open their own transactions (`crates/kernel/src/space_service.rs:360`, `crates/kernel/src/resource_service.rs:279`) | Blocker | IO-free `crates/domain-community`; SQLx adapters in `crates/kernel/src/community/`; M2-00 extracts `space_service`, `resource_service`, `membership_service` and `rbac_service` `*_in_tx` helpers |
| G-05 | Error envelope, codes and pagination | `{data, meta}`, `has_more`, custom error envelopes and domain error codes | Phase 1 uses RFC 9457 `Problem` (`crates/contracts/src/http_dto.rs:38-54`), 10 frozen `ErrorCode`s (lines 14-27), `ListResponse { items, next_cursor? }` (`crates/contracts/src/pagination.rs:255-261`) and `Idempotency-Key` | Blocker | M1-08 maps 19 business errors to `{status, code, type}` over the 10 frozen codes and defines keyset `next_cursor` |
| G-06 | Language, ADR numbering and template | Chinese docs and standalone `ADR-M1-*` sequence | Zero CJK enforced by `scripts/verify_contracts.py:537-555`; ADRs are sequential under `docs/decisions/` with six mandatory sections | High | 100 percent English docs; ADRs `0013` to `0024` with `M1 Reference` and `Related ADRs`; `docs/decisions/README.md` updated |
| G-07 | Space discriminator | `kind` or `space_type` on `core.spaces` | `core.spaces` has no such column and `core` is frozen at 17 tables (`contracts/database/v1/core-schema.sql:124-140`) | Medium | `community.communities.space_id` with `UNIQUE (tenant_id, space_id)` and composite FK; Space is not altered |
| G-08 | Audit metadata and resource projection | Rich audit metadata and typed resource projection | `core.audit_logs` has no metadata column; audit projection returns `resource_id` only for `resource_kind = 'resource'` (`crates/domain-audit/src/lib.rs:100-117`) | Medium | No metadata dependency; normalized audit columns; Community registers `core.resources` with eight kinds and documents projection limits |
| G-09 | Correlation and trace propagation | Request identifier propagated through response, audit and outbox | `Problem.trace_id` is hardcoded `None` (`apps/server/src/problem.rs:171`); correlation ids are generated at write points (`crates/kernel/src/outbox/repository.rs:76`) | Low | Registered as M2-00 Prerequisites P3 (request correlation id through session, trace, audit, outbox) |
| G-10 | Frozen Phase 1 counts | Future M2 adds crates, prefixes, tables, migrations and endpoints | `scripts/verify_contracts.py` locks 17 core tables, ten workspace members, 19 prefixes, OpenAPI 43/62/36 counts and five CI jobs | Info | M1 changes no code, migration, contract, Cargo/deny file or CI job; all Phase 1 locks remain untouched |

## M2-00 Core prerequisites

The following Core changes are explicitly required before M2 implementation.
M1 only documents them and makes no code change.

| Capability | Evidence |
|---|---|
| Unified principal identity with three kinds | `crates/contracts/src/id.rs:98-112,220-262`; `pbt_01_prefixed_ids_roundtrip` |
| Principal, credential and session separation | `core.principals`, `core.principal_credentials`, `runtime.auth_sessions` |
| Closed state machines for seven entities | `crates/contracts/src/state.rs:38-160` |
| Four-layer tenant isolation | `PgTenantTx`, `SET LOCAL`, `FORCE` RLS, composite foreign keys |
| Single server-side authorization point | `crates/kernel/src/pdp.rs:534-580` |
| Three-state decisions with explicit-deny precedence | `crates/contracts/src/authz.rs:115-165` |
| Single-hop, non-amplifying delegation | `crates/contracts/src/authz.rs:69-113` |
| Agent high-risk approval synthesis | `crates/domain-authz/src/pdp.rs:64-76`; `crates/kernel/src/pdp.rs:481-497` |
| Transactional outbox with paired audit | `crates/kernel/src/outbox/repository.rs:68-107` |
| Idempotent consumer receipts | `crates/kernel/src/outbox/consumer.rs:5-25` |
| Append-only audit with role-gated retention | `migrations/0005_wave4_audit_retention.sql:9-27` |
| Strict contracts at three layers | 48 schemas, `deny_unknown_fields`, Zod `.strict()` |
| Keyset pagination and idempotency keys | `crates/contracts/src/pagination.rs:172,257-261`; `runtime.idempotency_keys` |
| Typed, bounded, secret-safe configuration | `apps/server/src/config.rs:17-156,215-238` |

## 5. Missing Core Capabilities

| Missing capability | Module | Gap record | Blocking scope |
|---|---|---|---|
| Shared-transaction `*_in_tx` Core helpers | Space / Resource | GAP-004 | Blocks any atomic Community write |
| Published gateway port traits | API Contracts | GAP-004, GAP-011 | Blocks a frozen integration surface |
| Community enum, identifier and cursor extensions | Event System | GAP-007 | Blocks any Community event or cursor |
| Assignment `DELETE` grant for `jixia_app` | Membership | GAP-005 | Blocks role revocation and member removal |
| Active-membership requirement in Space-scope RBAC | Membership | GAP-005 | Blocks correct capability decay on removal |
| 25 Community capability registrations | Authorization | GAP-006 | Blocks every Community authorization |
| Request-scoped `correlation_id` | Outbox | GAP-008 | Blocks end-to-end tracing |
| `agent_runs` persistence and runtime | Agent Foundation | GAP-015 | Blocks M6 only |
| Attachment storage and key policy | Space / Resource | GAP-016 | Blocks M5 only |
| Organization-level configuration | Organization | GAP-003 | No consumer; deliberately absent |
| Cache tier | Tenant | GAP-002 | No requirement in Phase 1 or M2 |

Nothing in this table is a Phase 1 security defect. Each row is either a
scheduled milestone capability or an M2 entry condition.

Acceptance for all four prerequisite groups is recorded in
[M1-10 Architecture Review](M1-10-architecture-review.md#m2-00-prerequisite-risk-list):
existing Phase 1 tests remain green, no Phase 1 lock is weakened, and each
prerequisite arrives with its own integration and negative tests.

## Related documents

- [README](README.md)
- [M1-02 Domain Boundary](M1-02-domain-boundary.md#bounded-context-definition)
- [M1-04 Database Design](M1-04-database-design.md#schema-and-logical-mapping)
- [M1-05 Core Integration Contracts](M1-05-core-integration-contracts.md#m2-00-core-prerequisites-interfaces)
- [M1-06 Authorization Design](M1-06-authorization-design.md#capability-catalog)
- [M1-07 Domain Events](M1-07-domain-events.md#event-catalog)
- [M1-08 API Contracts](M1-08-api-contracts.md#endpoint-catalog)
- [M1-09 Test Strategy](M1-09-test-strategy.md#five-layer-test-system)
- [M1-10 Architecture Review](M1-10-architecture-review.md#gap-closure-ledger)
- [M1-12 Acceptance Report](M1-12-acceptance-report.md#definition-of-done-summary)
- [ADR index](../../decisions/README.md)
