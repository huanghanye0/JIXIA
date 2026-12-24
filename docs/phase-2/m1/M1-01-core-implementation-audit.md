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

Conditions. Three integration prerequisites must land before Community coding
starts: shared-transaction Core helpers with published gateway traits
(`GAP-004`), the identifier, event and cursor extensions (`GAP-007`), and the
`DELETE` grant plus active-membership RBAC join (`GAP-005`). Three P1
improvements are required within M2: request-scoped `correlation_id` (`GAP-008`),
the 25 Community capability registrations (`GAP-006`) and the published gateway
port traits (`GAP-011`). P2 records are either deferred
with a milestone or resolved by decision, and four areas are `Resolved` because
the audit found no gap there.

The decision is `PASS WITH CONDITIONS` because no unresolved P0 issue blocks
Community, while a recorded and approved set of follow-up items remains: five
P2 records are deferred, and six gap records are already resolved.

Module status summary across the 17 modules: 8 `Verified`, 7 `Partial`, 1
`Implemented` and 1 `Not Applicable`. No module is `Missing`, `Inconsistent` or
`Blocked` at module level. The per-module table with evidence is
[section 4](#4-existing-core-capabilities), and each status originates in the
conclusion of its audit volume.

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
| 2 | `python3 scripts/test_verify_contracts.py` | Exit 0, `NEGATIVE_GUARDRAIL_SUITE_OK cases=193 baseline=valid`; measured wall time 362 s to 386 s per full run, which is the runtime `GAP-012` records |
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

Status vocabulary is exactly the seven values of contract section 3.2. Each
module status is the one stated in its audit volume conclusion. The evidence
level is the highest executed level for the module's headline finding: E1 where
the headline was executed locally or in CI, E2 where it rests on schema or
source inspection. Volume links are relative to this report.

| # | Module | Audit Status | Evidence Level | Key Finding | Owning Module |
|---|---|---|---|---|---|
| 1 | [Project Structure](audits/M1-01-project-structure-and-domain-audit.md#aud-ps-01-workspace-membership-and-package-scope) | Verified | E1 | Ten-member acyclic workspace, single package scope, no duplicate infrastructure | Project Structure |
| 2 | [Domain Architecture](audits/M1-01-project-structure-and-domain-audit.md#aud-da-02-community-to-core-integration-surface) | Verified | E1 | Clean contract, domain, kernel and server layers; nine gateways exist as functions, not traits | Domain Architecture |
| 3 | [Identity / Principal](audits/M1-01-identity-and-principal-audit.md#aud-id-01-existence-of-a-unified-principal-model) | Verified | E1 | Typed principal model with three kinds, credentials separated, no `UserId` | Identity / Principal |
| 4 | [Tenant](audits/M1-01-tenant-and-organization-audit.md#aud-ten-06-cross-tenant-access-vulnerabilities) | Verified | E1 | Four-layer isolation; four executable section 6.3 scenarios rejected, two `Not Applicable` | Tenant |
| 5 | [Organization](audits/M1-01-tenant-and-organization-audit.md#aud-org-01-existence-of-the-organization-model) | Implemented | E1 | Closed lifecycle, two organization kinds, organization-scope RBAC; no organization configuration | Organization |
| 6 | [Space / Resource](audits/M1-01-resource-and-space-audit.md#aud-sr-11-community-binding-readiness) | Partial | E1 | Space is the collaboration boundary and Resource has open kinds; shared-transaction binding still pending | Space / Resource |
| 7 | [Membership](audits/M1-01-membership-audit.md#aud-mb-09-community-membership-delegation-prerequisites) | Partial | E1 | Independent, state-machine enforced membership; assignment delete grant and active-membership RBAC pending | Membership |
| 8 | [Authorization](audits/M1-01-authorization-audit.md#section-106-mandatory-security-scenarios) | Verified | E1 | Single PEP, explicit-deny precedence, non-amplifying delegation, agent approval gate, all seven scenarios covered | Authorization |
| 9 | [Event System](audits/M1-01-event-outbox-and-audit-log-audit.md#aud-ev-07-community-event-hosting-readiness) | Partial | E1 | Strict single envelope, transactional publication, idempotent receipts; closed enums reject Community values | Event System |
| 10 | [Outbox](audits/M1-01-event-outbox-and-audit-log-audit.md#aud-ob-03-retry-backoff-and-dead-letter) | Verified | E1 | Per-tenant dispatch, bounded retry, separate dead-letter path, safe retention | Outbox |
| 11 | [Audit Log](audits/M1-01-event-outbox-and-audit-log-audit.md#aud-al-04-audit-read-access-control-and-projection-limits) | Partial | E1 | Append-only with role-gated 365-day retention; `resource_id` projection null for non-`resource` kinds | Audit Log |
| 12 | [Database](audits/M1-01-database-audit.md#aud-db-07-contract-and-migration-parity) | Verified | E1 | 17 plus 5 tables, composite ownership keys, hash-locked contract parity, clean cold start | Database |
| 13 | [API Contracts](audits/M1-01-api-contract-and-testing-audit.md#section-152-logical-gateway-table) | Partial | E1 | Strict OpenAPI, JSON Schema and Zod parity, RFC 9457, keyset cursors, idempotency; nine of ten gateways lack traits | API Contracts |
| 14 | [Testing](audits/M1-01-api-contract-and-testing-audit.md#aud-ts-08-guardrail-suite-performance) | Partial | E1 | Seven categories executed against real PostgreSQL 19; guardrail suite is slow | Testing |
| 15 | [Configuration](audits/M1-01-config-plugin-and-agent-audit.md#aud-cf-01-typed-environment-configuration-with-bounded-values) | Verified | E1 | Typed bounded configuration, secret redaction, all-or-nothing idempotent bootstrap | Configuration |
| 16 | [Plugin Foundation](audits/M1-01-config-plugin-and-agent-audit.md#aud-pl-01-plugin-manifest-registry-and-hook-surface) | Not Applicable | E2 | Zero plugin code; deferral decided by ADR 0024 | Plugin Foundation |
| 17 | [Agent Foundation](audits/M1-01-config-plugin-and-agent-audit.md#aud-ag-04-agent-run-persistence-and-runtime) | Partial | E1 | Agent principal, run contract, state machine and approval gate exist; no run persistence or runtime | Agent Foundation |

Counts: 17 modules, 8 `Verified`, 1 `Implemented`, 7 `Partial`, 1
`Not Applicable`, and zero `Missing`, `Inconsistent` or `Blocked` at module
level. Module statuses are the ones recorded in each volume's conclusion and
are not re-derived here.

### Core subsystem audit

The Phase 1 Core subsystem inventory below is the verified capability set that
the detailed volumes expand. Each row is backed by executed evidence or by
source-level evidence recorded in the owning volume.

| Capability | Evidence |
|---|---|
| Unified principal identity with three kinds | `crates/contracts/src/id.rs:98-112,220-262`; `pbt_01_prefixed_ids_roundtrip` |
| Principal, credential and session separation | `core.principals`, `core.principal_credentials`, `runtime.auth_sessions` |
| Closed state machines for eight entities | `crates/contracts/src/state.rs:42-158` |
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

## 6. Security Findings

### Phase 1 P0 findings

**Zero.** No P0 security vulnerability and no P0 tenant-isolation vulnerability
was found in Phase 1. This is the owner-locked conclusion and it is supported by
executed evidence rather than by inspection alone.

Supporting executed evidence (local E1 and CI E1):

- `verify-rls.sql` printed `tenant B visibility checks passed for all 17 tables`
  and `ALL RLS CHECKS PASSED`.
- `verify-rls-mutation.sql` printed
  `restored policy confirmed: cross-tenant INSERT rejected again (SQLSTATE 42501)`
  and `ALL RLS MUTATION GATE CHECKS PASSED`.
- `wave1_pr2_http_security_negatives_and_deleted_space` and
  `wave2_pr2_http_pep_trimming_approval_matrix` pass against a real PostgreSQL 19
  instance.
- The W4 concurrency run over 240 concurrent requests reported `leaks=0`,
  `unexpected_5xx=0`, `audit_conservation=true`, `deadlock_delta=0`.

### Scenario coverage

| Contract section | Scenario rows required | Rows present | Result |
|---|---|---|---|
| 6.3 tenant security | 6 | 6 | 4 rejected with evidence, 2 `Not Applicable` |
| 10.6 authorization security | 7 | 7 | 7 rejected with evidence |
| 16.3 testing security | 8 | 8 | 8 covered (one scoped to Space until Community exists) |

### Security-relevant conditions (not Phase 1 defects)

| Condition | Severity | Consequences if ignored | Gap record |
|---|---|---|---|
| Space-scope RBAC does not require an active membership row | M2 entry condition | A removed member could keep role capabilities once revocation exists | GAP-005 |
| `jixia_app` cannot delete role assignments | M2 entry condition | Revocation fails with SQLSTATE `42501` | GAP-005 |
| Closed enums reject Community values | M2 entry condition | Community events would dead-letter | GAP-007 |
| Correlation identifier is not request-scoped | P1 improvement | Denied requests cannot be joined to their audit trail | GAP-008 |
| Attachment storage does not exist | Deferred | An unscoped key would be a real leak at M5 | GAP-016 |

### Escape-hatch audit

No `unsafe`, no `#[allow]` or `#[expect]`, no `unwrap()` or `expect()` in library
code, no `@ts-ignore`, no `any` and no weakened assertion exists in the audited
tree. `unsafe_code = "forbid"` and `unused_must_use = "deny"` are workspace
lints, and the forbidden database image tags are rejected by the guardrail.

## 7. Database Findings

| Area | Finding | Evidence |
|---|---|---|
| Schema placement | 17 tables in `core`, 5 in `runtime`, zero in `public` | `check_core_schema` exits 0 |
| Primary keys | Every table uses `core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7()` | `contracts/database/v1/core-schema.sql:9-12` |
| Tenant keys | Every tenant-owned table carries `UNIQUE (tenant_id, id)` and composite ownership foreign keys | `core-schema.sql` per table |
| RLS | `ENABLE` plus `FORCE ROW LEVEL SECURITY` and policy `tenant_isolation` on every tenant-owned table | `ALL RLS CHECKS PASSED` |
| Delete policy | All parent foreign keys `ON DELETE RESTRICT`; soft delete on Space; append-only audit | `core-schema.sql`; `verify-rls.sql` |
| Time types | `TIMESTAMPTZ NOT NULL DEFAULT now()` everywhere; `jiff` only; `chrono` banned | `cargo deny check bans licenses` |
| JSON | One JSONB column (`outbox_events.payload`) written only from strict `EventPayload` | `crates/contracts/src/events.rs:40-46` |
| Migration parity | Contract DDL and migration 0001 differ only by `BEGIN;`/`COMMIT;`, enforced by SHA-256 comparison | `check_migrations` exits 0 |
| Cold start | Fresh database reaches five migrations and zero differential entries | `MIGRATION_BASELINE_DIFF_ZERO entries=574` |
| Destructive changes | None; no `DROP TABLE`, `DROP COLUMN` or data rewrite | migration review, E2 |

Deferred: the explicit migration registry requires manual registration of
`0006_community_schema.sql` (GAP-010). This is a known mechanism, not a defect.

## 8. API & Integration Findings

| Area | Finding | Evidence |
|---|---|---|
| OpenAPI parity | 43 paths, 62 operations, 36 mutating operations locked by the guardrail | `check_openapi` exits 0; CI three-way differential passed |
| Strict schemas | 48 JSON Schemas with `additionalProperties: false`; Rust `deny_unknown_fields`; Zod `.strict()` | `check_schemas_and_fixtures` exits 0 |
| Error envelope | RFC 9457 `Problem` with exactly 10 `ErrorCode` values | `crates/contracts/src/http_dto.rs:16-54` |
| Trace identifier | `Problem.trace_id` is hardcoded `None` | `apps/server/src/problem.rs:171` |
| Pagination | Keyset cursor with entity tag and tamper rejection | `crates/contracts/src/pagination.rs:172`; cursor properties |
| Idempotency | `Idempotency-Key` persisted with digest conflict handling | `runtime.idempotency_keys` |
| Request context | Per-request `AuthenticatedSession`, no global mutable state | `apps/server/src/middleware.rs:26-46` |
| Gateway traits | Ten logical gateways: one reusable type, nine concrete functions covered by eight planned `M1-05` port traits | see the volume gateway table |
| Cross-tenant leak policy | Resource scope mismatch returns not found, not forbidden | `crates/kernel/src/resource_service.rs:463-500` |

The ten-row gateway table is in the
[API contract and testing audit](audits/M1-01-api-contract-and-testing-audit.md#section-152-logical-gateway-table).

## 9. Architecture Boundary Findings

1. **Dependency direction is correct.** Presentation depends on application,
   application on domain, and infrastructure implements the abstractions; the
   reverse edges do not exist (E1 via `cargo metadata` and the guardrail).
2. **No duplicated infrastructure.** One pool set, one router builder, one
   migration registry.
3. **Internal transaction handles are crate-private.** `PgTenantTx::executor` is
   `pub(crate)` (`crates/kernel/src/tenant_tx.rs:140`), proven by `compile_fail`
   doctests. This is correct design, and it is why GAP-004 exists.
4. **Data ownership is single-writer per table group.** Identity, space,
   membership, authorization, event and audit tables each have one owning
   module.
5. **Business logic is not in handlers.** Handlers authenticate, translate and
   map errors; decisions live in contracts and the PDP.
6. **No circular dependency.** Cargo would reject one; the workspace builds.

The architectural boundary is sound. The only boundary work needed for Community
is the shared-transaction surface and the published traits, both of which are
M2 entry conditions rather than boundary violations.

## 10. Integration Gap Summary

Seventeen gap records, full cards in the
[integration gap analysis](gap-analysis/M1-01-integration-gap-analysis.md).

| Gap ID | Module | Problem | Priority | Status | Mapped G | Mapped M2-00 |
|---|---|---|---|---|---|---|
| GAP-001 | Identity | No gap found | None | Resolved | - | - |
| GAP-002 | Tenant | No Phase 1 gap; future cache and attachment dimensions | None | Resolved | - | - |
| GAP-003 | Organization | No gap found; organization configuration deliberately absent | None | Resolved | - | - |
| GAP-004 | Space / Resource | No shared-transaction helpers; no cross-organization Space binding proof | P0 (M2 entry gate) | Pending | G-04, G-07 | P1 |
| GAP-005 | Membership | No assignment `DELETE` grant; Space-scope RBAC ignores membership state | P0 (M2 entry gate) | Pending | G-03 | P4 |
| GAP-006 | Authorization | 25 Community capabilities unregistered | P1 | Pending | G-01 | P4 |
| GAP-007 | Event System | Closed enums reject Community values | P0 (M2 entry gate) | Pending | G-02 | P2 |
| GAP-008 | Outbox | `correlation_id` not request-scoped | P1 | Pending | G-09 | P3 |
| GAP-009 | Audit Log | `resource_id` null for non-`resource` kinds | P2 | Pending | G-08 | - |
| GAP-010 | Database | Manual registration of the future Community migration | P2 | Pending | - | - |
| GAP-011 | API Contracts | Gateways are functions, not traits | P1 | Pending | G-05 | P1 |
| GAP-012 | Testing | Guardrail suite copies the repository per case | P2 | Pending | - | - |
| GAP-013 | Configuration | No gap found | None | Resolved | - | - |
| GAP-014 | Plugin Foundation | Deferred by ADR 0024 | P2 | Resolved | - | - |
| GAP-015 | Agent Foundation | No run persistence or runtime | P2 | Pending | - | - |
| GAP-016 | Attachments | No storage, permission integration or key policy | P2 | Pending | - | - |
| GAP-017 | Documentation and guardrails | Milestone documentation and guardrail growth | P2 | Resolved | G-06, G-10 | - |

Counts: 17 gap records, 3 `P0 (M2 entry gate)`, 3 `P1`, 7 `P2`, 4 with no
priority, 6 `Resolved` and 11 `Pending`.

## 11. P0 Blockers

There is no Phase 1 P0 blocker. The following three items are P0 **entry gates
for M2**, not defects:

| Entry gate | Why it must precede Community code | Gap record | Failure if skipped |
|---|---|---|---|
| Shared-transaction Core helpers plus published traits | Community work must commit with Core rows atomically | GAP-004 | Partial commits, orphaned Space rows, an unfreezable integration surface |
| Identifier, event and cursor extensions | Community events and cursors must deserialize | GAP-007 | Dead-lettered Community events, rejected cursors |
| Assignment `DELETE` grant and active-membership RBAC | Member removal and owner transfer must work and must revoke capabilities | GAP-005 | `42501` on revocation, stale capabilities for removed members |

No other item is a blocker. In particular the audit found no missing principal,
no tenant-isolation hole, no authorization bypass, no resource-ownership
bypass and no composite-key gap in the frozen schema.

## 12. P1 Required Improvements

| Improvement | Owning module | Gap record | Acceptance criteria |
|---|---|---|---|
| Request-scoped `correlation_id` through session, problem response, audit and outbox | Presentation, kernel session, audit, outbox | GAP-008 | One identifier per request across allow, deny and approval paths; two concurrent requests never share one |
| Register the 25 Community capabilities and bind them to the four Community roles | `jixia-domain-authz`, Community provisioning | GAP-006 | `builtin_capability` resolves all 25; role-permission matrix proves each is reachable; `POST /authz/check` returns `Allow` for a member and `Deny` for a non-member |
| Publish the eight gateway port traits together with the P1 helpers | API Contracts | GAP-011, GAP-004 | Each trait has a kernel implementation and a contract test |

The `M1-05` transaction rule is unchanged and restated here: each `*_in_tx`
helper writes its entity's allowed audit and outbox pair, and idempotent
persistence belongs to the public service or the Community orchestrator.

## 13. P2 Deferred Improvements

| Item | Gap record | Milestone | Why it can wait |
|---|---|---|---|
| Audit projection for non-`resource` kinds | GAP-009 | Community read models or later | The identifier is stored; only the projection is narrow, and Community read models can resolve it |
| `AgentRun` persistence and runtime | GAP-015 | M6 | Community M2 needs no agent runtime |
| Guardrail suite runtime | GAP-012 | Dedicated tooling task | Correctness is unaffected; coverage must not be reduced |
| Attachment storage and permission integration | GAP-016 | M5 | No attachment consumer exists before M5 |
| `0006_community_schema.sql` registration | GAP-010 | M2 schema change | The mechanism is known and being registered with the migration itself |

Deferral is explicit, tracked and owned. No P2 item weakens a Phase 1 lock or
leaves an assertion unproven.

## 14. ADR Decisions

Zero ADRs are created by this audit. The owner locked the decision to reuse the
existing `docs/decisions/0001` to `0024` set and to add no new record.

All twelve `JIXIA-M1-01` section 18 triggers are covered:

| # | Section 18 trigger | Existing ADRs | Coverage |
|---|---|---|---|
| 1 | Core Domain Boundaries | `0001`, `0006`, `0013`, `0023` | Covered |
| 2 | Principal Model | `0007`, `0016` | Covered |
| 3 | Tenant Isolation | `0002`, `0018`, `0021` | Covered |
| 4 | Organization Model | `0008` | Covered |
| 5 | Community and Space | `0014`, `0018`, `0019`, `0020` | Covered |
| 6 | Membership Ownership | `0015` | Covered |
| 7 | Authorization Architecture | `0003`, `0017` | Covered |
| 8 | Resource Registry | `0007`, `0014`, `0018` | Covered |
| 9 | Event Architecture | `0022` | Covered |
| 10 | Outbox Reliability | `0011`, `0022` | Covered |
| 11 | Audit Architecture | `0004`, `0009`, `0012` | Covered |
| 12 | Module Integration | `0005`, `0010`, `0023`, `0024` | Covered |

Twelve of twelve triggers covered; zero uncovered trigger. Two future items
carry an ADR requirement of their own: the agent runtime boundary (GAP-015) and
the attachment storage and key policy (GAP-016).

## 15. Remediation Plan

The ordered plan is in the [remediation plan](gap-analysis/M1-01-remediation-plan.md).
Its shape:

1. **Stage 1, security and isolation prerequisites.** GAP-004 (P1 helpers and
   traits), GAP-007 (contract extensions), GAP-005 and GAP-006 (authorization
   plumbing). This stage is the M2 entry gate.
2. **Stage 2, P1 improvements.** GAP-008 (correlation end to end) and the
   completion of GAP-006 (catalog and role bindings).
3. **Stage 3, P2 deferred items.** GAP-010, then GAP-009, GAP-012 in parallel,
   GAP-016 at M5 and GAP-015 at M6.

Every stage carries its own acceptance criteria, verification command and red
lines. The red lines are: no weakening of any Phase 1 frozen count, no wrapper
relaxation in `deny.toml`, no RLS downgrade, no duplicated Core concept, no
second transaction, no `core` schema change, no escape hatch and no silent
migration.

## 16. Community Domain Integration Baseline

Community may rely on the following frozen Core surface from the baseline commit
`254435c1`:

| Baseline element | Contract for Community |
|---|---|
| Actor | `PrincipalId` only, three kinds, no `UserId` |
| Tenant | `TenantContext` from the authenticated session; never a client field |
| Organization | `core.organizations` with `personal`/`standard` kinds and a closed lifecycle |
| Space | One Community binds one Space through `space_id`, `UNIQUE (tenant_id, space_id)` and a composite `ON DELETE RESTRICT` foreign key |
| Resource | `core.resources` with open `resource_kind` and scope-consistent columns |
| Membership | Delegated to `core.space_memberships`; roles are Space-scoped `core.roles` plus `core.principal_role_assignments` |
| Authorization | Core PEP/PDP is the single enforcement point; `community.<resource>.<verb>` capabilities are three segments |
| Events | One strict envelope, two-segment snake_case type, `hop_count <= 8`, no authorization meaning |
| Outbox | Transactional write with the Core audit pair; idempotent consumer receipts |
| Audit | Append-only with role-gated 365-day retention; read requires `audit.log.read` |
| Errors | RFC 9457 `Problem` with one of the 10 frozen `ErrorCode` values |
| Pagination | Keyset cursor with an entity tag |
| Idempotency | `Idempotency-Key` with digest conflict handling |

Entry conditions before the first Community line of code: GAP-004, GAP-007 and
GAP-005 merged and green. Required within M2: GAP-008 and GAP-006.

### Legacy registers preserved

The Phase 1 gap register is unchanged in content and is now mapped to gap
records. Full rows: [Gap and constraint register](#gap-and-constraint-register).

### Gap and constraint register

The ten Phase 1 gaps `G-01` to `G-10` are kept verbatim in substance below. Each
row now also names its M1-01 gap record; the full card is in the
[integration gap analysis](gap-analysis/M1-01-integration-gap-analysis.md).

| ID | Area | M1 draft proposal | Phase 1 baseline evidence | Severity | M1 resolution | Gap record |
|---|---|---|---|---|---|---|
| G-01 | Capability naming | Two-segment actions such as `community.read` | `CapabilityId` and DB CHECK require three lowercase segments (`crates/contracts/src/primitives.rs:73-82`, `contracts/database/v1/core-schema.sql:180,243`) | Blocker | 25 capabilities use `community.<resource>.<verb>`; two-segment names appear only in a mapping column in M1-06 | [GAP-006](gap-analysis/M1-01-integration-gap-analysis.md#gap-006-community-capability-registration) |
| G-02 | Outbox event naming and payload | PascalCase events such as `CommunityCreated` with rich payload | `core.outbox_events.event_type` requires two-segment snake_case (`contracts/database/v1/core-schema.sql:413`); `EventPayload` is strict with only `{entity_type, entity_id, operation}` and closed enums (`crates/contracts/src/events.rs:9-45`) | Blocker | 15 events use two-segment snake_case; M2-00 extends `EntityType`, `EventOperation`, `AnyEntityId`; payload stays strict | [GAP-007](gap-analysis/M1-01-integration-gap-analysis.md#gap-007-community-event-identifier-and-cursor-extensions) |
| G-03 | Membership roles | Community roles on `core.space_memberships` | That table has no role column (`contracts/database/v1/core-schema.sql:148-170`); roles live in `core.roles` + `core.principal_role_assignments` (`contracts/database/v1/core-schema.sql:213-302`) | Blocker | Membership stays in Core; four Community roles become Space-scoped `core.roles` plus assignments; `jixia_app` gains a M2-00 `DELETE` grant on `core.principal_role_assignments`, and the PDP counts Space assignments only for active memberships | [GAP-005](gap-analysis/M1-01-integration-gap-analysis.md#gap-005-role-assignment-revocation-and-active-membership-rbac) |
| G-04 | Shared transaction and SQLx wrappers | Domain and infrastructure share one transaction directly | `sqlx` wrapper locked to `jixia-kernel` (`deny.toml:5-11`); `PgTenantTx::executor` is `pub(crate)` (`crates/kernel/src/tenant_tx.rs:140`); `create_space` and `create_resource` open their own transactions (`crates/kernel/src/space_service.rs:360`, `crates/kernel/src/resource_service.rs:279`) | Blocker | IO-free `crates/domain-community`; SQLx adapters in `crates/kernel/src/community/`; M2-00 extracts `space_service`, `resource_service`, `membership_service` and `rbac_service` `*_in_tx` helpers | [GAP-004](gap-analysis/M1-01-integration-gap-analysis.md#gap-004-shared-transaction-core-services-and-space-binding-proof) |
| G-05 | Error envelope, codes and pagination | `{data, meta}`, `has_more`, custom error envelopes and domain error codes | Phase 1 uses RFC 9457 `Problem` (`crates/contracts/src/http_dto.rs:38-54`), 10 frozen `ErrorCode`s (lines 14-27), `ListResponse { items, next_cursor? }` (`crates/contracts/src/pagination.rs:255-261`) and `Idempotency-Key` | Blocker | M1-08 maps 19 business errors to `{status, code, type}` over the 10 frozen codes and defines keyset `next_cursor` | [GAP-011](gap-analysis/M1-01-integration-gap-analysis.md#gap-011-published-core-gateways-as-port-traits) |
| G-06 | Language, ADR numbering and template | Chinese docs and standalone `ADR-M1-*` sequence | Zero CJK enforced by `scripts/verify_contracts.py`; ADRs are sequential under `docs/decisions/` with six mandatory sections | High | 100 percent English docs; ADRs `0013` to `0024` with `M1 Reference` and `Related ADRs`; `docs/decisions/README.md` updated | [GAP-017](gap-analysis/M1-01-integration-gap-analysis.md#gap-017-documentation-and-guardrail-maintenance) |
| G-07 | Space discriminator | `kind` or `space_type` on `core.spaces` | `core.spaces` has no such column and `core` is frozen at 17 tables (`contracts/database/v1/core-schema.sql:124-140`) | Medium | `community.communities.space_id` with `UNIQUE (tenant_id, space_id)` and composite FK; Space is not altered | [GAP-004](gap-analysis/M1-01-integration-gap-analysis.md#gap-004-shared-transaction-core-services-and-space-binding-proof) |
| G-08 | Audit metadata and resource projection | Rich audit metadata and typed resource projection | `core.audit_logs` has no metadata column; audit projection returns `resource_id` only for `resource_kind = 'resource'` (`crates/domain-audit/src/lib.rs:100-117`) | Medium | No metadata dependency; normalized audit columns; Community registers `core.resources` with eight kinds and documents projection limits | [GAP-009](gap-analysis/M1-01-integration-gap-analysis.md#gap-009-audit-projection-for-non-resource-kinds) |
| G-09 | Correlation and trace propagation | Request identifier propagated through response, audit and outbox | `Problem.trace_id` is hardcoded `None` (`apps/server/src/problem.rs:171`); correlation ids are generated at write points (`crates/kernel/src/outbox/repository.rs:76`) | Low | Registered as M2-00 Prerequisites P3 (request correlation id through session, trace, audit, outbox) | [GAP-008](gap-analysis/M1-01-integration-gap-analysis.md#gap-008-request-scoped-correlation-identifier) |
| G-10 | Frozen Phase 1 counts | Future M2 adds crates, prefixes, tables, migrations and endpoints | `scripts/verify_contracts.py` locks 17 core tables, ten workspace members, 19 prefixes, OpenAPI 43/62/36 counts and five CI jobs | Info | M1 changes no code, migration, contract, Cargo/deny file or CI job; all Phase 1 locks remain untouched | [GAP-017](gap-analysis/M1-01-integration-gap-analysis.md#gap-017-documentation-and-guardrail-maintenance) |

### M2-00 Core prerequisites

The following Core changes are explicitly required before M2 implementation.
M1-01 only documents them and makes no production code change. Each group maps
to one or more gap records; the ordered plan is in the
[remediation plan](gap-analysis/M1-01-remediation-plan.md#m2-00-entry-gate).

1. **Shared-transaction Core service helpers and published traits**
   ([GAP-004](gap-analysis/M1-01-integration-gap-analysis.md#gap-004-shared-transaction-core-services-and-space-binding-proof),
   [GAP-011](gap-analysis/M1-01-integration-gap-analysis.md#gap-011-published-core-gateways-as-port-traits)):
   - Extract
     `space_service::{create_space_in_tx, update_space_visibility_in_tx,
     transition_space_in_tx}`,
     `resource_service::{register_resource_in_tx, update_resource_status_in_tx}`,
     `membership_service::{ensure_active_membership_in_tx, leave_space_in_tx}`
     and `rbac_service::{ensure_space_role_in_tx, bind_role_permissions_in_tx,
     assign_space_role_in_tx, revoke_role_assignment_in_tx}` accepting
     `&mut PgTenantTx<'_>` inside `jixia-kernel` while keeping
     `PgTenantTx::executor` `pub(crate)` and keeping `deny.toml` wrappers
     unchanged. `create_space_in_tx` also inserts the default
     `core.space_configurations` row.
   - Each `*_in_tx` helper writes exactly one allow audit/outbox pair for its
     Core entity, using `WriteAttribution`. Helpers never write idempotency
     records: idempotent persistence belongs to the public Core service or the
     Community orchestrator. This is the rule recorded in M1-05 and it is not
     changed by this report.
   - Existing public service functions must delegate to the helpers so Phase 1
     HTTP behavior, audit and outbox rows remain identical.
   - Publish the eight gateway traits together with the helpers and add one
     contract test per trait.
   - Contract drafts: [M1-05 P1](M1-05-core-integration-contracts.md#p1-shared-transaction-core-services).

2. **Contract identifier, event and cursor extensions**
   ([GAP-007](gap-analysis/M1-01-integration-gap-analysis.md#gap-007-community-event-identifier-and-cursor-extensions)):
   - Add 11 typed Community identifiers to `crates/contracts/src/id.rs` with
     prefixes `com_`, `cat_`, `top_`, `pst_`, `cmt_`, `rct_`, `flw_`, `att_`,
     `rpt_`, `mod_`, `ntf_` (40-character `xxx_<uuidv7>`), extending
     `AnyEntityId` from 19 to 30 allowed prefixes.
   - Extend `EntityType` with 11 Community variants and `EventOperation` with
     `Published`, `Edited`, `Locked`, `Added` while keeping `event_type`
     strictly two-segment snake_case.
   - Extend `CursorEntity` with 11 Community tags `com`, `cat`, `top`, `pst`,
     `cmt`, `rct`, `flw`, `att`, `rpt`, `mod`, `ntf`.
   - Update JSON Schema, fixtures, generated Zod and OpenAPI counts in the
     same M2-00 contract change; maintain zero-drift differential.
   - Contract drafts: [M1-05 P2](M1-05-core-integration-contracts.md#p2-contract-enum-identifier-and-cursor-extensions).

3. **Request correlation propagation**
   ([GAP-008](gap-analysis/M1-01-integration-gap-analysis.md#gap-008-request-scoped-correlation-identifier)):
   - Add `correlation_id: UuidString` to `AuthenticatedSession`
     (`crates/kernel/src/auth/mod.rs:36-41`), generated once per request in
     middleware from a UUIDv7 (never from an untrusted client header).
   - Populate `Problem.trace_id` (`apps/server/src/problem.rs:171`), thread
     the value into `core.audit_logs.correlation_id` and
     `core.outbox_events.correlation_id` for allowed, denied and approval
     paths.
   - Contract drafts: [M1-05 P3](M1-05-core-integration-contracts.md#p3-correlation-identifier-propagation).

4. **Authorization and role plumbing**
   ([GAP-005](gap-analysis/M1-01-integration-gap-analysis.md#gap-005-role-assignment-revocation-and-active-membership-rbac),
   [GAP-006](gap-analysis/M1-01-integration-gap-analysis.md#gap-006-community-capability-registration)):
   - Add the M2-00 migration grant
     `GRANT DELETE ON core.principal_role_assignments TO jixia_app;` and
     assert it in `verify-rls.sql`. Without it `revoke_space_role`, member
     removal and the owner-transfer demotion fail with SQLSTATE `42501`.
   - Harden the PDP space-scope explicit RBAC lookup so
     `core.principal_role_assignments` counts only while the matching
     `core.space_memberships.status = 'active'`; otherwise a removed member
     keeps the role capabilities.
   - Register the 25 three-segment Community capabilities in
     `crates/domain-authz/src/catalog.rs` and add `community.profile.read` to
     the public-Space/active-member structural read set; scope
     `community.notification.read` to the recipient.
   - Bind the registered capabilities to the four `community_*` roles through
     `core.permissions` and `core.role_permissions` in the same transaction
     that creates the roles.
   - Contract drafts:
     [M1-05 P4](M1-05-core-integration-contracts.md#p4-authorization-and-role-plumbing).

Acceptance for all four prerequisite groups is recorded in
[M1-10 Architecture Review](M1-10-architecture-review.md#m2-00-prerequisite-risk-list):
existing Phase 1 tests remain green, no Phase 1 lock is weakened, and each
prerequisite arrives with its own integration and negative tests.

## 17. M1-01 Acceptance Decision

**`PASS WITH CONDITIONS`**

Definition applied, from `JIXIA-M1-01` section 22: no risk blocks the Community
core implementation, and remaining items are recorded and approved as follow-up
work.

Reasoning:

1. Phase 1 Core has zero P0 security and zero P0 tenant-isolation
   vulnerabilities, with executed evidence for every scenario that can run.
2. The three M2 entry gates are prerequisites for new Community code, not
   defects in existing code. They are scoped, specified in `M1-05` and owned by
   named gap records.
3. The three P1 improvements have concrete acceptance criteria and a place in
   the M2 plan.
4. All P2 items are explicitly deferred with a milestone and an owner.
5. All twelve section 18 ADR triggers are covered by existing accepted ADRs;
   zero new ADR is required.
6. All 29 Definition of Done checkboxes of section 21 are satisfied or tracked,
   with evidence links below.

### Section 21 Definition of Done checklist

The contract contains exactly 29 checkboxes in five groups: 4 engineering
structure, 9 Core capability, 5 data and interface, 5 test and security, and 6
integration conclusion. All 29 are listed here in the contract's order.

#### 21.1 Engineering structure (4 items)

| # | Item | Status | Evidence |
|---|---|---|---|
| 1 | Project module structure is reviewed | Met | [AUD-PS-01](audits/M1-01-project-structure-and-domain-audit.md#aud-ps-01-workspace-membership-and-package-scope) |
| 2 | Key dependency relationships are reviewed | Met | [AUD-PS-08](audits/M1-01-project-structure-and-domain-audit.md#aud-ps-08-dependency-direction-prohibitions) |
| 3 | Domain boundaries are identified | Met | [AUD-DA-01](audits/M1-01-project-structure-and-domain-audit.md#aud-da-01-layer-responsibilities-and-transaction-ownership) |
| 4 | Circular dependencies and boundary issues are recorded | Met | [AUD-PS-06](audits/M1-01-project-structure-and-domain-audit.md#aud-ps-06-circular-dependencies) |

#### 21.2 Core capabilities (9 items)

| # | Item | Status | Evidence |
|---|---|---|---|
| 5 | Identity / Principal is reviewed | Met | [AUD-ID-01](audits/M1-01-identity-and-principal-audit.md#aud-id-01-existence-of-a-unified-principal-model) |
| 6 | Tenant is reviewed | Met | [AUD-TEN-06](audits/M1-01-tenant-and-organization-audit.md#aud-ten-06-cross-tenant-access-vulnerabilities) |
| 7 | Organization is reviewed | Met | [AUD-ORG-01](audits/M1-01-tenant-and-organization-audit.md#aud-org-01-existence-of-the-organization-model) |
| 8 | Space / Resource is reviewed | Met | [AUD-SR-11](audits/M1-01-resource-and-space-audit.md#aud-sr-11-community-binding-readiness) |
| 9 | Membership is reviewed | Met | [AUD-MB-09](audits/M1-01-membership-audit.md#aud-mb-09-community-membership-delegation-prerequisites) |
| 10 | Authorization is reviewed | Met | [AUD-AZ-09](audits/M1-01-authorization-audit.md#aud-az-09-server-side-single-enforcement-point) |
| 11 | Event System is reviewed | Met | [AUD-EV-07](audits/M1-01-event-outbox-and-audit-log-audit.md#aud-ev-07-community-event-hosting-readiness) |
| 12 | Outbox is reviewed | Met | [AUD-OB-03](audits/M1-01-event-outbox-and-audit-log-audit.md#aud-ob-03-retry-backoff-and-dead-letter) |
| 13 | Audit Log is reviewed | Met | [AUD-AL-04](audits/M1-01-event-outbox-and-audit-log-audit.md#aud-al-04-audit-read-access-control-and-projection-limits) |

#### 21.3 Data and interfaces (5 items)

| # | Item | Status | Evidence |
|---|---|---|---|
| 14 | Database Schema is reviewed | Met | [AUD-DB-01](audits/M1-01-database-audit.md#aud-db-01-schema-naming-and-primary-key-consistency) |
| 15 | Migration is verified | Met | [AUD-DB-06](audits/M1-01-database-audit.md#aud-db-06-versioned-migrations), `MIGRATION_BASELINE_DIFF_ZERO entries=574` |
| 16 | Core API Contracts are reviewed | Met | [AUD-AP-01](audits/M1-01-api-contract-and-testing-audit.md#aud-ap-01-openapi-contract-first-parity) |
| 17 | Request Context is reviewed | Met | [AUD-AP-06](audits/M1-01-api-contract-and-testing-audit.md#aud-ap-06-request-context) |
| 18 | Inter-module data access boundaries are confirmed | Met | [AUD-AP-07](audits/M1-01-api-contract-and-testing-audit.md#aud-ap-07-core-access-without-internal-table-dependencies) |

#### 21.4 Tests and security (5 items)

| # | Item | Status | Evidence |
|---|---|---|---|
| 19 | Core tests are executed | Met | [AUD-TS-02](audits/M1-01-api-contract-and-testing-audit.md#aud-ts-02-integration-tests): 52 targets, 211 tests, 0 failures |
| 20 | Cross-tenant tests are verified | Met | [AUD-TEN-06](audits/M1-01-tenant-and-organization-audit.md#aud-ten-06-cross-tenant-access-vulnerabilities) and section 6.3 table |
| 21 | Cross-resource authorization tests are verified | Met | [AUD-AZ-10](audits/M1-01-authorization-audit.md#aud-az-10-authorization-failure-logging) and section 10.6 table |
| 22 | Agent permission paths are evaluated | Met | [AUD-AG-03](audits/M1-01-config-plugin-and-agent-audit.md#aud-ag-03-agent-capability-and-approval-enforcement) |
| 23 | Key missing tests are recorded | Met | [AUD-TS-08](audits/M1-01-api-contract-and-testing-audit.md#aud-ts-08-guardrail-suite-performance) and GAP records |

#### 21.5 Integration conclusion (6 items)

| # | Item | Status | Evidence |
|---|---|---|---|
| 24 | All P0 gaps are resolved or have a reviewed blocking plan | Met | Zero Phase 1 P0 findings; three M2 entry gates in [section 11](#11-p0-blockers); independent review still pending in `M1-10` |
| 25 | P1 gaps have an implementation plan | Met | [GAP-008](gap-analysis/M1-01-integration-gap-analysis.md#gap-008-request-scoped-correlation-identifier), [GAP-006](gap-analysis/M1-01-integration-gap-analysis.md#gap-006-community-capability-registration), [GAP-011](gap-analysis/M1-01-integration-gap-analysis.md#gap-011-published-core-gateways-as-port-traits); Stage 1.1 and Stage 2 of the [remediation plan](gap-analysis/M1-01-remediation-plan.md#stage-2-p1-required-improvements) |
| 26 | P2 gaps are explicitly deferred | Met | [section 13](#13-p2-deferred-improvements) and Stage 3 of the [remediation plan](gap-analysis/M1-01-remediation-plan.md#stage-3-p2-deferred-improvements) |
| 27 | Required ADRs are complete | Met | [section 14](#14-adr-decisions): 12 of 12 triggers covered, zero new ADR |
| 28 | Core dependency interfaces for the Community Domain are determined | Met | [section 16](#16-community-domain-integration-baseline) and [M1-05](M1-05-core-integration-contracts.md#gateway-overview) |
| 29 | The M1-01 Final Audit Report is complete | Met | This document plus the [audit volume index](#audit-volume-index) |

Checklist counts: 4 + 9 + 5 + 5 + 6 = **29 items**, matching the contract
exactly. No item is unchecked.

### Conditions attached to this decision

1. `M2-00` P1, P2 and P4 must merge and pass before the first Community
   production code.
2. `M2-00` P3 and the 25-capability registration must merge within M2 before
   Community endpoints are exposed.
3. The five P2 items remain owned and scheduled as recorded in the
   [remediation plan](gap-analysis/M1-01-remediation-plan.md).
4. Independent cross-model review remains `Pending independent review` in
   [M1-10](M1-10-architecture-review.md#independent-review-sign-off). This report
   does not claim reviewer approval.

## Audit volume index

Ten audit volumes cover all 17 modules:

| # | Volume | Modules |
|---|---|---|
| 1 | [Project structure and domain audit](audits/M1-01-project-structure-and-domain-audit.md#scope) | 1, 2 |
| 2 | [Identity and principal audit](audits/M1-01-identity-and-principal-audit.md#scope) | 3 |
| 3 | [Tenant and organization audit](audits/M1-01-tenant-and-organization-audit.md#scope) | 4, 5 |
| 4 | [Resource and space audit](audits/M1-01-resource-and-space-audit.md#scope) | 6 |
| 5 | [Membership audit](audits/M1-01-membership-audit.md#scope) | 7 |
| 6 | [Authorization audit](audits/M1-01-authorization-audit.md#scope) | 8 |
| 7 | [Event, outbox and audit log audit](audits/M1-01-event-outbox-and-audit-log-audit.md#scope) | 9, 10, 11 |
| 8 | [Database audit](audits/M1-01-database-audit.md#scope) | 12 |
| 9 | [API contract and testing audit](audits/M1-01-api-contract-and-testing-audit.md#scope) | 13, 14 |
| 10 | [Configuration, plugin and agent audit](audits/M1-01-config-plugin-and-agent-audit.md#scope) | 15, 16, 17 |

## Gap analysis documents

| Document | Content |
|---|---|
| [Integration gap analysis](gap-analysis/M1-01-integration-gap-analysis.md#scope) | 17 gap cards, `G-01` to `G-10` traceability, `M2-00` P1 to P4 mapping |
| [Remediation plan](gap-analysis/M1-01-remediation-plan.md#scope) | Three ordered stages, the M2-00 entry gate, acceptance criteria, verification commands and non-refactor red lines |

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
