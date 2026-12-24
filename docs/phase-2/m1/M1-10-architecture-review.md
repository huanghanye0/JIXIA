# M1-10: Architecture Review Record

## Deliverables and scope

This document records Task M1-10 (Architecture Review) for the Phase 2 M1
Community Domain Foundation baseline. It closes the ten Phase 1 audit gaps
`G-01` through `G-10`, traces the six owner-approved decisions, lists M2-00
Core prerequisite risks and reserves an independent cross-model review
sign-off area for the reviewer.

This is a design review record. It does not claim reviewer approval or invent
sign-off. The review status stays `Pending independent review` until the
assigned reviewer records a verdict against a frozen commit SHA.

Related records: [ADR-M1-001](../../decisions/0013-community-bounded-context.md)
through [ADR-M1-012](../../decisions/0024-defer-plugin-runtime-in-community-m1.md),
the [M1-01 Final Audit Report](M1-01-core-implementation-audit.md), the
[audit volumes](README.md#audit-volume-index), the
[integration gap analysis](gap-analysis/M1-01-integration-gap-analysis.md), the
[remediation plan](gap-analysis/M1-01-remediation-plan.md) and
[M1-12 Acceptance Report](M1-12-acceptance-report.md).

M1-01 acceptance decision: `PASS WITH CONDITIONS`. Phase 1 Core has zero P0
security or tenant-isolation vulnerabilities, and the `M2-00` prerequisite
groups are registered as integration preconditions rather than as Phase 1
defects. The independent review status in this document is unchanged.

## Gap closure ledger

All ten gaps from the Phase 1 audit in
[M1-01](M1-01-core-implementation-audit.md#gap-and-constraint-register) are
closed in the M1 design baseline:

| Gap | Conflict or gap | Closure decision in M1 | Primary evidence | Status |
|---|---|---|---|---|
| G-01 | Capability naming requires three segments, M1 draft used two | Adopt 25 three-segment `community.<resource>.<verb>` capabilities; keep two-segment names only as mapped draft actions | [M1-06 Capability catalog](M1-06-authorization-design.md#capability-catalog), [ADR-M1-005](../../decisions/0017-core-authorization-single-enforcement-point.md) | Closed |
| G-02 | Outbox requires two-segment snake_case `event_type` and strict `EventPayload`; M1 draft used PascalCase and rich payloads | Adopt 15 two-segment snake_case event types with strict `{entity_type, entity_id, operation}` payload and M2-00 enum extensions | [M1-07 Event catalog](M1-07-domain-events.md#event-catalog), [ADR-M1-010](../../decisions/0022-community-events-via-core-outbox.md) | Closed |
| G-03 | `core.space_memberships` has no role column, and `jixia_app` cannot delete `core.principal_role_assignments` | Delegate membership to `core.space_memberships`; model roles as Space-scoped `core.roles` plus `core.principal_role_assignments`; M2-00 P4 grants `DELETE` on assignments and the PDP requires active membership for Space-scope RBAC | [M1-05 MembershipGateway](M1-05-core-integration-contracts.md#membershipgateway), [M1-05 P4](M1-05-core-integration-contracts.md#p4-authorization-and-role-plumbing), [ADR-M1-003](../../decisions/0015-community-delegates-membership-to-core.md) | Closed with M2-00 prerequisite |
| G-04 | `sqlx` wrapper lock and `pub(crate)` helpers block shared transactions | Keep pure domain in `crates/domain-community`, SQLx adapters in `crates/kernel/src/community/`, and register M2-00 P1 helpers for space, resource, membership and RBAC services | [M1-05 Transaction boundary](M1-05-core-integration-contracts.md#transaction-boundary), [M1-05 P1](M1-05-core-integration-contracts.md#p1-shared-transaction-core-services), [ADR-M1-011](../../decisions/0023-community-modular-monolith-boundary.md) | Closed with M2-00 prerequisite |
| G-05 | M1 draft used `{data, meta}`, `has_more` and custom error envelopes | Use RFC 9457 `Problem`, 10 frozen `ErrorCode`s, `ListResponse { items, next_cursor? }`, 19 business types and `Idempotency-Key` | [M1-08 Error code mapping](M1-08-api-contracts.md#error-code-mapping), [M1-08 Pagination and idempotency](M1-08-api-contracts.md#pagination-and-idempotency) | Closed |
| G-06 | M1 draft was Chinese and ADR IDs were not sequential | Write all M1 docs and ADRs in English with zero CJK; place 12 ADRs as `docs/decisions/0013` to `0024` with `ADR-M1-001` to `012` cross-references; add guards | [README](README.md), [ADR index](../../decisions/README.md), `scripts/verify_contracts.py` | Closed |
| G-07 | `core.spaces` has no `kind` or `space_type` column | Bind one Community to one Space through `community.communities.space_id`, `UNIQUE (tenant_id, space_id)` and composite FK; do not alter `core.spaces` | [M1-04 Schema and logical mapping](M1-04-database-design.md#schema-and-logical-mapping), [ADR-M1-002](../../decisions/0014-community-space-one-to-one-mapping.md) | Closed |
| G-08 | `core.audit_logs` has no `metadata` and projects `resource_id` only for `resource_kind = 'resource'` | Do not depend on `metadata`; use normalized audit columns and documented projection; register Community entities in `core.resources` with eight `resource_kind` values | [M1-06 Resource kinds](M1-06-authorization-design.md#resource-kinds), [M1-01 Core subsystem audit](M1-01-core-implementation-audit.md#core-subsystem-audit) | Closed |
| G-09 | `correlation_id` is generated at write points and `Problem.trace_id` is null | Add M2-00 prerequisite to generate one correlation identifier per request and thread it through `AuthenticatedSession`, `Problem.trace_id`, audit and outbox | [M1-05 M2-00 prerequisites](M1-05-core-integration-contracts.md#m2-00-core-prerequisites-interfaces), [M1-01 M2-00 prerequisites](M1-01-core-implementation-audit.md#m2-00-core-prerequisites) | Closed with M2-00 prerequisite |
| G-10 | Phase 1 static counts and 5 CI jobs are frozen | M1 changes only docs, ADRs and documentation guardrail scripts; all Phase 1 counts, contracts, migrations and CI jobs remain untouched | [M1-12 Acceptance Report](M1-12-acceptance-report.md#engineering-quality-items), `scripts/verify_contracts.py` Phase 1 locks | Closed |

### M1-01 gap record mapping

The M1-01 audit re-verified every row above against baseline `254435c1` and
recorded each closure in a numbered gap record. The mapping is identical in the
[integration gap analysis](gap-analysis/M1-01-integration-gap-analysis.md) and in
section 10 of the [final audit report](M1-01-core-implementation-audit.md#10-integration-gap-summary).

| Gap | Gap record | M2-00 group | M1-01 status |
|---|---|---|---|
| G-01 | [GAP-006](gap-analysis/M1-01-integration-gap-analysis.md#gap-006-community-capability-registration) | P4 | Pending, capability registration |
| G-02 | [GAP-007](gap-analysis/M1-01-integration-gap-analysis.md#gap-007-community-event-identifier-and-cursor-extensions) | P2 | Pending, contract extension |
| G-03 | [GAP-005](gap-analysis/M1-01-integration-gap-analysis.md#gap-005-role-assignment-revocation-and-active-membership-rbac) | P4 | Pending, grant and PDP join |
| G-04 | [GAP-004](gap-analysis/M1-01-integration-gap-analysis.md#gap-004-shared-transaction-core-services-and-space-binding-proof) | P1 | Pending, helper extraction |
| G-05 | [GAP-011](gap-analysis/M1-01-integration-gap-analysis.md#gap-011-published-core-gateways-as-port-traits) | P1 | Pending, envelope contract resolved, trait surface outstanding |
| G-06 | [GAP-017](gap-analysis/M1-01-integration-gap-analysis.md#gap-017-documentation-and-guardrail-maintenance) | - | Resolved, guardrail-enforced |
| G-07 | [GAP-004](gap-analysis/M1-01-integration-gap-analysis.md#gap-004-shared-transaction-core-services-and-space-binding-proof) | P1 | Pending, binding trigger |
| G-08 | [GAP-009](gap-analysis/M1-01-integration-gap-analysis.md#gap-009-audit-projection-for-non-resource-kinds) | - | Pending, P2 deferred |
| G-09 | [GAP-008](gap-analysis/M1-01-integration-gap-analysis.md#gap-008-request-scoped-correlation-identifier) | P3 | Pending, propagation |
| G-10 | [GAP-017](gap-analysis/M1-01-integration-gap-analysis.md#gap-017-documentation-and-guardrail-maintenance) | - | Resolved, update discipline |

## Owner decision traceability

The owner locked all six decisions to Option A on 2026-12-23. Each decision
maps to explicit ADRs and M1 documents:

| Owner decision | Locked choice | ADRs | M1 documents | Trace |
|---|---|---|---|---|
| M1-D1 Community to Space mapping and schema ownership | Option A: dedicated `community` schema; `space_id` + `UNIQUE (tenant_id, space_id)` + composite `ON DELETE RESTRICT` FK; no mapping table | [ADR-M1-002](../../decisions/0014-community-space-one-to-one-mapping.md), [ADR-M1-006](../../decisions/0018-community-owned-business-data-schema.md), [ADR-M1-001](../../decisions/0013-community-bounded-context.md) | [M1-04](M1-04-database-design.md#physical-ddl-draft) | Locked |
| M1-D2 Transaction boundary and Core integration form | Option A: modular monolith; pure `crates/domain-community` + `crates/kernel/src/community/`; same `PgTenantTx`; four M2-00 Core prerequisite groups; no distributed compensation | [ADR-M1-011](../../decisions/0023-community-modular-monolith-boundary.md), [ADR-M1-009](../../decisions/0021-postgresql-composite-ownership-constraints.md) | [M1-05](M1-05-core-integration-contracts.md#transaction-boundary) | Locked |
| M1-D3 Role mapping and owner transfer loop | Option A: membership in `core.space_memberships`; roles in Space `core.roles` + `core.principal_role_assignments`; owner anchor in `community.communities.owner_principal_id`; seven-step atomic transfer | [ADR-M1-003](../../decisions/0015-community-delegates-membership-to-core.md), [ADR-M1-005](../../decisions/0017-core-authorization-single-enforcement-point.md), [ADR-M1-004](../../decisions/0016-principal-as-unified-community-actor.md) | [M1-06](M1-06-authorization-design.md#atomic-owner-transfer-loop) | Locked |
| M1-D4 API routing and contract projection | Option A: top-level plural resources, `/transitions`, `snake_case` parameters; RFC 9457 Problem; 10 frozen codes with 19 business mappings; `ListResponse`; keyset cursor; `Idempotency-Key` | [ADR-M1-005](../../decisions/0017-core-authorization-single-enforcement-point.md), [ADR 0005](../../decisions/0005-openapi-contract-first-and-cross-engine-parity.md) | [M1-08](M1-08-api-contracts.md#endpoint-catalog) | Locked |
| M1-D5 Deliverable paths, ADR numbering and language | Option A: 12 files under `docs/phase-2/m1/`; ADRs `0013` to `0024` following the six-section template; 100 percent English with zero CJK; guardrails updated | [ADR-M1-001](../../decisions/0013-community-bounded-context.md) through [ADR-M1-012](../../decisions/0024-defer-plugin-runtime-in-community-m1.md) | [README](README.md), [M1-12](M1-12-acceptance-report.md#definition-of-done-summary) | Locked |
| M1-D6 Authoritative stack and pure design baseline | Option A: Rust/Axum/SQLx/PostgreSQL 19/`jiff` and OpenAPI 3.1/JSON Schema authority; TypeScript/Zod generated projection; zero production code, migrations or frozen contract changes in M1 | [ADR-M1-011](../../decisions/0023-community-modular-monolith-boundary.md), [ADR-M1-012](../../decisions/0024-defer-plugin-runtime-in-community-m1.md), [ADR 0001](../../decisions/0001-modular-monolith-and-tech-stack.md) | [M1-05](M1-05-core-integration-contracts.md#m2-00-core-prerequisites-interfaces) | Locked |

## M2-00 prerequisite risk list

| Risk | Prerequisite | Trigger if not completed | Mitigation and verification |
|---|---|---|---|
| R-01 Shared-transaction helpers unavailable | P1: extract `space_service` and `resource_service` `*_in_tx` helpers inside `jixia-kernel` | Community create/update cannot be atomic with Core Space, Resource, Audit and Outbox; workarounds would risk partial writes | Implement P1 first in M2-00; prove existing public functions delegate to helpers and keep all Phase 1 tests green; no wrapper relaxation in `deny.toml` |
| R-02 Closed contract enums reject Community identifiers, events and cursors | P2: extend `id.rs`, `EntityType`, `EventOperation`, `AnyEntityId` and `CursorEntity`; keep two-segment `event_type` | Outbox dispatcher dead-letters Community events; JSON Schema/Zod differential drift; cursor decode rejects Community lists | Extend Rust, JSON Schema, fixtures, generated Zod and OpenAPI together; require zero-drift differential and `OutboxDispatcher` envelope acceptance tests before enabling Community writers |
| R-03 Correlation identifier not threaded through requests | P3: add request-level `correlation_id` to `AuthenticatedSession`, `Problem.trace_id`, audit and outbox | Traceability gap between HTTP response, audit rows and outbox events; harder incident forensics | Add middleware generation, audit/outbox propagation and integration assertions that one request shares one correlation identifier across success, deny and approval paths |
| R-04 Phase 1 guardrail locks may be updated incorrectly in M2 | Future M2 changes to `verify_contracts.py` counts, prefixes and workspace members | Weakening or accidentally freezing wrong counts; CI drift | Update guardrail constants in the same PR as implementation, add negative tests for each new lock, and never remove existing Phase 1 locks |
| R-05 Migration registration and RLS ordering | Future `migrations/0006_community_schema.sql` must be registered manually in `migrations.rs` and verified on PostgreSQL 19 | Auto-discovery does not happen; unverified schema could lack FORCE RLS or grants | Explicit `include_str!` entry, fresh PostgreSQL 19 RLS script and mutation gate, role/grant catalog assertions |
| R-06 Role provisioning drift | Four `community_*` roles and owner role assignments must be transactionally consistent | A Community could have an owner anchor without the `community_owner` role or an active owner could disappear | Owner invariant tests, concurrency tests and database/service checks; no duplicate Community membership table |
| R-07 Role revocation lacks `DELETE` grant | P4: `GRANT DELETE ON core.principal_role_assignments TO jixia_app` plus PDP active-membership join | `revoke_space_role`, member removal and owner-transfer demotion fail with SQLSTATE `42501`; removed members may retain capabilities | Additive M2-00 migration grant, RLS grant assertions, PDP negative tests for revoked members, owner-transfer integration test |
| R-08 Community capabilities unregistered | P4: register 25 `CapabilitySpec` entries in `catalog.rs`, add `community.profile.read` to structural public read, scope notification reads | Every Community authorization returns `Deny(CapabilityNotGranted)`; non-member public read and notification read have no authorization source | Register specs and structural read set in M2-00; role-permission binding tests and `POST /authz/check` matrix for all 25 capabilities |
| R-09 Deferred Topic initial-Post validation wrong | M2-00/M2 trigger re-queries the current Topic row at commit and verifies `is_initial_post = TRUE`; `is_initial_post` immutable | Three-step Topic creation fails at commit or a Topic can point at a non-initial Post | PostgreSQL 19 database test that commits step 1+2+3, rejects a missing initial Post, rejects a non-initial Post and rejects `is_initial_post` updates |
| R-10 Membership terminal-state resurrection | `ensure_active_space_member` must follow `MembershipStatus` transitions and insert a new row for `left`/`revoked` principals | A revoked or left member becomes active again, violating the frozen state machine | State-machine PBT plus membership gateway integration test covering invited/suspended/left/revoked principals |

## Residual risks and deviations

- The owner-approved contract summary counts 22 draft actions plus
  `owner.transfer` and `follow.manage`, while its enumerated action list
  contains 25 entries. This baseline resolves the discrepancy to exactly 25
  capabilities in M1-06 (table and stated count equal) and records the original
  two-segment action mapping. No extra capability is added for Community
  creation; Core `space.lifecycle.manage` authorizes it.
- `core.audit_logs.resource_id` legacy projection returns null for non-`resource`
  kinds (`crates/domain-audit/src/lib.rs:100-117`); Community audit rows retain
  `resource_kind` and use typed entity identifiers in Community read models
  rather than changing the frozen audit table.
- `core.spaces` has no `UNIQUE (tenant_id, organization_id, id)`, so the
  cross-organization binding guard is a `community.communities` trigger rather
  than a pure foreign-key proof. It is verified in M2-00 database tests.
- Owner transfer uses strict L0 -> L1 -> L2 locking; changing the order would
  create an AB-BA deadlock with Space/membership writes.
- M1 does not create `crates/domain-community`, migrations, OpenAPI paths or
  server routes by scope. All implementation and RLS verification happen in
  M2-00 and M2.
- The independent reviewer may add revision items; those must be closed in
  `M1-10` and re-verified before `APPROVE_READY`.

## Independent review sign-off

This section is reserved for the independent cross-model reviewer. It is not
filled by the implementation worker.

| Field | Value |
|---|---|
| Reviewer | Pending coordinator assignment |
| Model / review round | Pending (cross-model review, round 2) |
| Reviewed commit SHA | Pending frozen HEAD |
| Scope reviewed | All 31 M1 docs (12 design documents, 7 M1-02 domain-boundary focused documents under `domains/`, 10 M1-01 audit volumes, 2 gap-analysis documents), 12 ADRs, `docs/decisions/README.md`, `scripts/verify_contracts.py`, `scripts/test_verify_contracts.py` |
| Contract trace check | Pending |
| Verification evidence check | Pending |
| Revision items | Pending |
| Verdict | Pending independent review (target: `APPROVE_READY`) |

Reviewer instructions: verify every `file:line` claim against the frozen
baseline `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`;
statements that describe the earlier M1 design baseline
`cfb903b9ac94d21778f4743cccb5a87be314b052ec8292ddc9899be36eea1052` are labelled as
historical where they appear. Confirm the 30 M1-12 DoD rows in
[M1-12](M1-12-acceptance-report.md#definition-of-done-summary), confirm the
29 M1-01 DoD items in
[M1-01](M1-01-core-implementation-audit.md#section-21-definition-of-done-checklist),
confirm zero CJK, zero broken links or anchors and unchanged Phase 1 locks, then
record the verdict and any revision items above.

## Related documents

- [README](README.md)
- [M1-01 Final Audit Report](M1-01-core-implementation-audit.md)
- [Audit volume index](README.md#audit-volume-index)
- [Integration gap analysis](gap-analysis/M1-01-integration-gap-analysis.md)
- [Remediation plan](gap-analysis/M1-01-remediation-plan.md)
- [M1-05 Core Integration Contracts](M1-05-core-integration-contracts.md#m2-00-core-prerequisites-interfaces)
- [M1-06 Authorization Design](M1-06-authorization-design.md#active-community-owner-invariant)
- [M1-12 Acceptance Report](M1-12-acceptance-report.md#definition-of-done-summary)
- [M1-02 Domain Boundary](M1-02-domain-boundary.md#deliverable-navigation) and the focused domain suite: [Domain Overview](domains/M1-02-domain-overview.md), [Core Boundary](domains/M1-02-core-boundary.md), [Community Boundary](domains/M1-02-community-boundary.md), [Domain Ownership](domains/M1-02-domain-ownership.md), [Context Map](domains/M1-02-context-map.md), [Module Dependency Rules](domains/M1-02-module-dependency-rules.md), [Architecture Decisions](domains/M1-02-architecture-decisions.md)
