# M1-12: Acceptance Report

## Definition of Done summary

This report records the Phase 2 M1 acceptance baseline for deliverable M1-12.
The 30 Definition of Done items are grouped into five contract categories with
exact counts: domain design **7**, Core integration **7**, data design **6**,
API and events **5**, and engineering quality **5**:

| Category | Item count |
|---|---|
| Domain design | 7 |
| Core integration | 7 |
| Data design | 6 |
| API and events | 5 |
| Engineering quality | 5 |
| **Total** | **30** |

Each item below links to the concrete evidence document and section anchor.
M1 delivers design and documentation only; implementation evidence for future
runtime behavior is explicitly scoped to M2-00 and later milestones.

This report is complementary to, not a replacement for, the
[M1-01 Final Audit Report](M1-01-core-implementation-audit.md#17-m1-01-acceptance-decision).
The 30 items below are the M1 design Definition of Done; the 29 items of
`JIXIA-M1-01` section 21 are recorded separately in the
[M1-01 DoD checklist](M1-01-core-implementation-audit.md#section-21-definition-of-done-checklist).
Remediation sequencing for the M1-01 findings is in the
[remediation plan](gap-analysis/M1-01-remediation-plan.md).

## Domain design items

| ID | Definition of Done | Evidence |
|---|---|---|
| D-01 | Community bounded context is defined with explicit Core versus Community responsibilities, and it is separate from Core schemas, actors, membership and authorization | [M1-02 Bounded context definition](M1-02-domain-boundary.md#bounded-context-definition), [M1-02 Core Boundary](domains/M1-02-core-boundary.md#core-positioning), [M1-02 Community Boundary](domains/M1-02-community-boundary.md#community-positioning) |
| D-02 | Six internal submodules (`community`, `forum`, `interaction`, `attachment`, `moderation`, `notification`) have owned aggregates, responsibilities and an allow/forbid communication matrix where events never replace authorization | [M1-02 Inter-module communication matrix](M1-02-domain-boundary.md#inter-module-communication-matrix), [M1-02 Community Boundary](domains/M1-02-community-boundary.md#internal-community-bounded-contexts), [M1-02 Module Dependency Rules](domains/M1-02-module-dependency-rules.md#inter-module-communication-matrix) |
| D-03 | Unified `TenantContext`/`RequestContext` and `PrincipalId` are used with no `UserId`, and 11 planned typed Community identifiers of 40-character `xxx_<uuidv7>` form are distinct from the existing 19 prefixes | [M1-03 Context and type conventions](M1-03-domain-model.md#context-and-type-conventions), [M1-03 Community typed identifiers](M1-03-domain-model.md#community-typed-identifiers) |
| D-04 | 12 entities and value objects have authoritative Rust structures, aggregate boundaries and business invariants, including `CommunitySettings` `schema_version = 1` hard caps, one-level comments, v1 `Like` reactions and append-only `ModerationAction` | [M1-03 Aggregates and invariants](M1-03-domain-model.md#aggregates-and-invariants) |
| D-05 | Six state machines are defined with Mermaid `stateDiagram-v2` and legal/illegal transition tables, and illegal transitions map to `409 INVALID_STATE_TRANSITION` | [M1-03 State machines](M1-03-domain-model.md#state-machines) |
| D-06 | Topic plus initial Post creation is specified as a three-step rule inside one `PgTenantTx` with deferred constraints and `uq_topic_initial_post`, preventing orphan Topics | [M1-03 Topic and initial post creation](M1-03-domain-model.md#topic-and-initial-post-creation) |
| D-07 | Complete ERD covers related `core.*` tables and all 11 `community.*` tables with their ownership cardinalities | [M1-03 Entity relationship diagram](M1-03-domain-model.md#entity-relationship-diagram) |

## Core integration items

| ID | Definition of Done | Evidence |
|---|---|---|
| C-01 | Eight Core Integration Gateway port traits (`PrincipalContextGateway`, `OrganizationGateway`, `SpaceGateway`, `MembershipGateway`, `AuthorizationGateway`, `ResourceGateway`, `AuditGateway`, `OutboxGateway`) have precise Rust definitions and contract rules | [M1-05 Gateway overview](M1-05-core-integration-contracts.md#gateway-overview) |
| C-02 | The atomic transaction boundary is documented with a sequence diagram: business rows plus Core Space/Resource, allowed write audit and outbox commit or roll back in one `PgTenantTx`, with no compensation | [M1-05 Transaction boundary](M1-05-core-integration-contracts.md#transaction-boundary) |
| C-03 | PEP `Deny` and `RequireApproval` roll back the main transaction and persist governance audit through the independent `audit_pool`; Community does not write duplicate denial audits | [M1-05 AuthorizationGateway](M1-05-core-integration-contracts.md#authorizationgateway) |
| C-04 | Membership is delegated to `core.space_memberships`, and the four Community roles use Space-scoped `core.roles` plus `core.principal_role_assignments` because `space_memberships` has no role column | [M1-05 MembershipGateway](M1-05-core-integration-contracts.md#membershipgateway) |
| C-05 | Core PEP/PDP is the single authorization point and all 25 Community capabilities use the three-segment lowercase `community.<resource>.<verb>` form with risk, denied audit action and resource kind | [M1-06 Capability catalog](M1-06-authorization-design.md#capability-catalog) |
| C-06 | The Active Community Owner invariant and seven-step atomic owner transfer loop are specified, including role reassignment order, `FOR NO KEY UPDATE`, `version` check and prohibition of `created_by` rewrite | [M1-06 Active Community Owner invariant](M1-06-authorization-design.md#active-community-owner-invariant), [M1-06 Atomic owner transfer loop](M1-06-authorization-design.md#atomic-owner-transfer-loop) |
| C-07 | Four M2-00 Core prerequisite groups have interface contract drafts: shared-transaction Core helpers, contract enum/identifier/cursor extensions, correlation identifier propagation, and authorization/role plumbing | [M1-05 M2-00 Core prerequisites interfaces](M1-05-core-integration-contracts.md#m2-00-core-prerequisites-interfaces) |

## Data design items

| ID | Definition of Done | Evidence |
|---|---|---|
| DT-01 | PostgreSQL 19 standalone `community` schema is defined with 11 tables, a one-to-one mapping to logical `community_*` names, full physical DDL draft, `core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7()`, `TIMESTAMPTZ NOT NULL DEFAULT now()` and `UNIQUE (tenant_id, id)` | [M1-04 Schema and logical mapping](M1-04-database-design.md#schema-and-logical-mapping), [M1-04 Physical DDL draft](M1-04-database-design.md#physical-ddl-draft) |
| DT-02 | Composite foreign keys enforce tenant, Community, Category, Topic and Post ownership, including the Space binding with `ON DELETE RESTRICT`, same-post Comment self-reference and named unique indexes `uq_topic_initial_post`, `uq_community_slug`, `uq_category_slug`, `uq_reaction_unique` and `uq_follow_unique` | [M1-04 Constraints and indexes](M1-04-database-design.md#constraints-and-indexes) |
| DT-03 | `CommunitySettings` uses controlled JSONB constraints with `schema_version = 1`, strict field validation and a documented additive/breaking evolution strategy | [M1-04 CommunitySettings JSONB constraints and evolution](M1-04-database-design.md#communitysettings-jsonb-constraints-and-evolution) |
| DT-04 | Soft delete uses `deleted_at`, `deleted_by_principal_id` and `deletion_reason` with status-consistency CHECK constraints on content tables | [M1-04 Soft delete model](M1-04-database-design.md#soft-delete-model) |
| DT-05 | Quadruple tenant isolation is defined for all 11 tables: `ENABLE` plus `FORCE ROW LEVEL SECURITY`, fail-closed `tenant_isolation`, `REVOKE ALL FROM PUBLIC`, least-privilege `jixia_app` grants and append-only `moderation_actions` trigger | [M1-04 Tenant isolation and privileges](M1-04-database-design.md#tenant-isolation-and-privileges) |
| DT-06 | Global lock ordering extends Core with L0 advisory lock, L1 Core parent rows, and L2 `community.communities -> categories -> topics -> posts -> comments -> reports` using `FOR NO KEY UPDATE`, with a tenant-prefixed indexing strategy | [M1-04 Lock ordering and concurrency](M1-04-database-design.md#lock-ordering-and-concurrency), [M1-04 Indexing strategy](M1-04-database-design.md#indexing-strategy) |

## API and events items

| ID | Definition of Done | Evidence |
|---|---|---|
| A-01 | Complete REST endpoint catalog uses top-level plural resources, `/transitions` routes and `snake_case` parameters, covering all 21 paths and 34 operations from the approved routing set | [M1-08 Endpoint catalog](M1-08-api-contracts.md#endpoint-catalog) |
| A-02 | Request/response DTO drafts and runtime validation rules enforce `additionalProperties: false`, `#[serde(deny_unknown_fields)]` and Zod v4 `.strict()` with no wrapper envelopes | [M1-08 Request and response DTO drafts](M1-08-api-contracts.md#request-and-response-dto-drafts), [M1-08 Runtime schema validation](M1-08-api-contracts.md#runtime-schema-validation) |
| A-03 | Keyset pagination (`next_cursor` with `v1:<tag>:<32-hex-uuidv7>`) and `Idempotency-Key` semantics are fully specified with strict header/query rejection and digest conflict behavior | [M1-08 Pagination and idempotency](M1-08-api-contracts.md#pagination-and-idempotency) |
| A-04 | All 19 suggested business error codes map to RFC 9457 `{status, code (one of 10 frozen ErrorCodes), type: "urn:jixia:problem:<slug>"}`, and cross-tenant/private/hidden resources follow the non-leak policy | [M1-08 Error code mapping](M1-08-api-contracts.md#error-code-mapping), [M1-08 Cross-tenant non-leak policy](M1-08-api-contracts.md#cross-tenant-non-leak-policy) |
| A-05 | All 15 core domain events map to two-segment lowercase snake_case event types with envelope alignment, `event_version = 1`, `hop_count` 0..=8, M2-00 enum extension plan, idempotent consumer receipts, redaction constraints and the no-authz-decision rule | [M1-07 Event catalog](M1-07-domain-events.md#event-catalog), [M1-07 Envelope alignment](M1-07-domain-events.md#envelope-alignment), [M1-07 Idempotent consumption](M1-07-domain-events.md#idempotent-consumption), [M1-07 Redaction constraints](M1-07-domain-events.md#redaction-constraints) |

## Engineering quality items

| ID | Definition of Done | Evidence |
|---|---|---|
| Q-01 | All 12 M1 documents and 12 ADRs (`0013` to `0024`, `ADR-M1-001` to `012`) are present, indexed, linked from the M1 README and listed in `docs/decisions/README.md` with traceability | [README Traceability matrix](README.md#deliverable-traceability-matrix), [ADR decision summary](../../decisions/README.md#decision-summary) |
| Q-02 | The test strategy defines the five-layer test system, all 10 required security scenarios and all 6 architecture dependency boundary checks | [M1-09 Five-layer test system](M1-09-test-strategy.md#five-layer-test-system), [M1-09 Security tests](M1-09-test-strategy.md#security-tests), [M1-09 Architecture tests](M1-09-test-strategy.md#architecture-tests) |
| Q-03 | Risk-triggered PBT uses `proptest` seed `0x004a_4958_4941` with 1,000 cases for four hit scenarios, and differential testing covers Ajv/Rust/Zod three-way parity plus Community authorization reference model versus Core PDP | [M1-09 Property-based tests](M1-09-test-strategy.md#property-based-tests), [M1-09 Differential tests](M1-09-test-strategy.md#differential-tests) |
| Q-04 | Architecture review closes all 10 gaps `G-01` to `G-10`, traces the six owner-approved Option A decisions and records the M2-00 prerequisite risk list with an independent cross-model review sign-off area | [M1-10 Gap closure ledger](M1-10-architecture-review.md#gap-closure-ledger), [M1-10 Owner decision traceability](M1-10-architecture-review.md#owner-decision-traceability), [M1-10 M2-00 prerequisite risk list](M1-10-architecture-review.md#m2-00-prerequisite-risk-list) |
| Q-05 | Static guardrails cover 12 new ADRs and 12 M1 docs (existence, README link, ADR index and six-section checks), negative regression cases cover missing ADR/doc, unlinked doc, CJK, broken link/anchor, a missing ADR index link and a missing ADR section, baseline remains valid, and all required verification commands pass with raw evidence in the final run | [M1-12 Verification record](M1-12-acceptance-report.md#verification-record), [verify_contracts.py](../../../scripts/verify_contracts.py), [test_verify_contracts.py](../../../scripts/test_verify_contracts.py) |

## Verification record

All commands below were executed for real on this branch after the last
content edit, on the frozen baseline plus the M1 change set. PostgreSQL 19
integration tests ran against fresh `postgres:19-alpine3.25` containers (main
database plus a separate fresh baseline database for the catalog differential).

| Command | Observed result |
|---|---|
| `python3 scripts/verify_contracts.py` | Exit 0; `ALL CONTRACT GUARDRAILS PASSED: 17 core tables with FORCE RLS, 48 JSON Schemas strict, OpenAPI 3.1 security whitelist exact, zero CJK, zero broken links, zero chrono, zero forbidden database tags, CI jobs exact, api-client free of UI frameworks.` |
| `python3 scripts/test_verify_contracts.py` | Exit 0; `NEGATIVE_GUARDRAIL_SUITE_OK cases=157 baseline=valid`; 40 M1 negative cases rejected under `NEGATIVE_M1_REJECTED` |
| `cargo fmt --all -- --check` | Exit 0, no output |
| `cargo clippy --workspace --all-targets -- -D warnings` | Exit 0; `Finished dev profile` reported successfully |
| `cargo deny check bans licenses` | Exit 0; `bans ok, licenses ok` |
| `MIGRATOR_DATABASE_URL=... DATABASE_URL=... BASELINE_DATABASE_URL=... PROPTEST_CASES=1000 cargo test --workspace -- --nocapture` | Exit 0; environment used fresh PostgreSQL 19 (`postgres:19-alpine3.25`) containers for the migrator/application database and a separate fresh baseline database; 52 test targets passed, 211 tests passed, 0 failed; 49 properties ran `cases=1000 iterations=1000` (40 reported `seed=0x004a_4958_4941 (319058102593)`, 9 in `crates/kernel/tests/pbt_runtime.rs:126` reported the equivalent decimal `seed=319058102593`); `MIGRATION_BASELINE_DIFF_ZERO entries=574`; `W4_HARDENING_COLD_START_OK` and `W4_HARDENING_CONCURRENCY_OK` |
| `git status --short` | Clean worktree after commit |
| `git diff --name-only origin/main...HEAD` | Exactly 27 files: 12 M1 docs, 12 ADRs, modified `docs/decisions/README.md`, `scripts/verify_contracts.py` and `scripts/test_verify_contracts.py` |
| `git diff --stat origin/main...HEAD` | 27 files changed, adding the 12 M1 documents, 12 ADRs, the ADR index update and the two guardrail script updates; no file outside the in-scope set appears |

Content checks recorded with the same run:

- 12 files under `docs/phase-2/m1/`; 12 new ADRs `0013` to `0024`.
- M1-12 DoD rows: 7 domain design + 7 Core integration + 6 data design +
  5 API and events + 5 engineering quality = 30.
- M1-06 capability table: 25 distinct three-segment `community.*` rows and a
  stated count of 25.
- M1-07 event catalog: 15 two-segment snake_case event types.
- M1-08 error mapping: 19 business codes to the 10 frozen `ErrorCode` values.
- M1-01 and M1-10 gap registers: `G-01` to `G-10`, 10 rows each.
- Zero CJK characters and zero broken Markdown links or anchors repository
  wide, proven by `scripts/verify_contracts.py`.

## M1-01 acceptance cross reference

| Record | Result |
|---|---|
| [M1-01 acceptance decision](M1-01-core-implementation-audit.md#17-m1-01-acceptance-decision) | `PASS WITH CONDITIONS`; zero Phase 1 P0 security or tenant-isolation findings |
| [M1-01 audit volumes](README.md#audit-volume-index) | 10 volumes covering all 17 audit modules |
| [M1-01 gap analysis](gap-analysis/M1-01-integration-gap-analysis.md) | 17 gap records, `G-01` to `G-10` and `M2-00` P1 to P4 traceability |
| [M1-01 remediation plan](gap-analysis/M1-01-remediation-plan.md) | Three ordered stages and the `M2-00` entry gate |
| [M1-02 domain-boundary focused suite](M1-02-domain-boundary.md#deliverable-navigation) | 7 focused documents under `domains/`; the Phase 2 M1 document suite now holds 31 documents (12 original design documents, 7 M1-02 focused documents, 10 M1-01 audit volumes and 2 gap-analysis documents) |

The M1 design items above are unaffected: the M1-02 focused domain suite
expands the M1 document set from 24 to 31 documents and adds no Definition of
Done item or removes none.

## Residual risks

- Community runtime implementation, migrations `0006_*`, OpenAPI paths and
  crate additions are out of scope for M1 and remain scheduled for M2-00 and
  later milestones.
- The four M2-00 Core prerequisite groups must land before Community writers,
  contract extensions and event dispatch can be enabled; see
  [M1-10 M2-00 prerequisite risk list](M1-10-architecture-review.md#m2-00-prerequisite-risk-list).
- Independent cross-model review has not yet been recorded; the sign-off area
  is reserved in
  [M1-10 Independent review sign-off](M1-10-architecture-review.md#independent-review-sign-off).
- The M1-01 `M2-00` prerequisites and P1 improvements must land before the
  Community implementation starts; see the
  [remediation plan](gap-analysis/M1-01-remediation-plan.md#m2-00-entry-gate).
