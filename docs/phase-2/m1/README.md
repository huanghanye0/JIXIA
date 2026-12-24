# Phase 2 M1: Community Domain Foundation

This directory is the Phase 2 M1 design baseline for the Community bounded
context of JIXIA OS. M1 is a Tier L documentation and ADR change: it adds zero
production code, zero migrations and zero changes to Phase 1 contracts, CI
jobs or frozen Core tables.

Baseline: `origin/main` at
`254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`.
The earlier M1 design baseline was `cfb903b9ac94d21778f4743cccb5a87be314b052ec8292ddc9899be36eea1052`;
the M1-01 audit re-verified every claim against `254435c1`.

M1-01 acceptance decision: `PASS WITH CONDITIONS`. Phase 1 Core has zero P0
security or tenant-isolation vulnerabilities; the Core prerequisites for
Community coding are registered as `M2-00` integration preconditions. See the
[M1-01 Final Audit Report](M1-01-core-implementation-audit.md#17-m1-01-acceptance-decision).
Owner-approved decisions: all six M1 decisions locked to Option A (see
[M1-10](M1-10-architecture-review.md#owner-decision-traceability)).

## Document map

All 31 files in `docs/phase-2/m1/`: the 12 original M1 documents below, the 7
M1-02 domain-boundary focused documents in `domains/`, the 10 audit volumes in
`audits/` and the 2 gap-analysis documents in `gap-analysis/`.

1. [README.md](README.md) — this index, traceability matrix, roadmap and engineering principles.
2. [M1-01 Final Audit Report](M1-01-core-implementation-audit.md) — `JIXIA-M1-01` section 22 audit report, 17-module summary, gap register, M2-00 prerequisites and the acceptance decision.
3. [M1-02 Domain Boundary](M1-02-domain-boundary.md) — deliverable M1-01: bounded context, submodules, communication matrix and index for the seven [M1-02 focused documents](M1-02-domain-boundary.md#deliverable-navigation).
4. [M1-03 Domain Model](M1-03-domain-model.md) — deliverables M1-02, M1-03 and M1-04: aggregates, state machines and ERD.
5. [M1-04 Database Design](M1-04-database-design.md) — deliverable M1-05: `community` schema DDL, constraints, RLS and lock order.
6. [M1-05 Core Integration Contracts](M1-05-core-integration-contracts.md) — deliverable M1-06: eight port traits, transaction boundary and M2-00 interfaces.
7. [M1-06 Authorization Design](M1-06-authorization-design.md) — deliverable M1-07: 25 capabilities, roles, owner transfer and non-leak rules.
8. [M1-07 Domain Events](M1-07-domain-events.md) — deliverable M1-08: 15 events, envelope, redaction and consumption.
9. [M1-08 API Contracts](M1-08-api-contracts.md) — deliverable M1-09: endpoints, DTOs, pagination, idempotency and error mapping.
10. [M1-09 Test Strategy](M1-09-test-strategy.md) — deliverable M1-11: five test layers, security scenarios, PBT and differential strategy.
11. [M1-10 Architecture Review](M1-10-architecture-review.md) — Task M1-10 gap closure, decision traceability, risks and review sign-off area.
12. [M1-12 Acceptance Report](M1-12-acceptance-report.md) — deliverable M1-12: 30 Definition of Done items with evidence links.

## M1-02 domain-boundary focused suite

The seven focused documents under `domains/` elaborate the M1-02 boundary
suite and are linked from the [M1-02 Domain Boundary](M1-02-domain-boundary.md)
index:

| Deliverable | Focused document | Content |
|---|---|---|
| A | [Domain Overview](domains/M1-02-domain-overview.md) | Purpose, 7 principles, five-layer architecture, validation rubric and anti-patterns |
| B | [Core Boundary](domains/M1-02-core-boundary.md) | 9 Core responsibilities, 15 non-responsibilities and Request Context security boundary |
| C | [Community Boundary](domains/M1-02-community-boundary.md) | Community positioning, 6 capabilities, Options A/B/C, internal contexts and M1-03 handoff |
| D | [Domain Ownership](domains/M1-02-domain-ownership.md) | Complete data ownership matrix, 6 access principles and PostgreSQL 19 boundary |
| E | [Context Map](domains/M1-02-context-map.md) | Gateway reconciliation, future domains and cross-domain interaction sequences |
| F | [Module Dependency Rules](domains/M1-02-module-dependency-rules.md) | Five-layer workspace mapping, dependency rules and enforcement |
| G | [Architecture Decisions](domains/M1-02-architecture-decisions.md) | `D-01`–`D-14` decision cards, 24-ADR index and M2-00 exit criteria |

## Audit volume index

Ten M1-01 audit volumes under `audits/` cover all 17 audit modules:

| # | Volume | Modules |
|---|---|---|
| 1 | [Project structure and domain audit](audits/M1-01-project-structure-and-domain-audit.md) | 1, 2 |
| 2 | [Identity and principal audit](audits/M1-01-identity-and-principal-audit.md) | 3 |
| 3 | [Tenant and organization audit](audits/M1-01-tenant-and-organization-audit.md) | 4, 5 |
| 4 | [Resource and space audit](audits/M1-01-resource-and-space-audit.md) | 6 |
| 5 | [Membership audit](audits/M1-01-membership-audit.md) | 7 |
| 6 | [Authorization audit](audits/M1-01-authorization-audit.md) | 8 |
| 7 | [Event, outbox and audit log audit](audits/M1-01-event-outbox-and-audit-log-audit.md) | 9, 10, 11 |
| 8 | [Database audit](audits/M1-01-database-audit.md) | 12 |
| 9 | [API contract and testing audit](audits/M1-01-api-contract-and-testing-audit.md) | 13, 14 |
| 10 | [Configuration, plugin and agent audit](audits/M1-01-config-plugin-and-agent-audit.md) | 15, 16, 17 |

## Gap analysis index

Two M1-01 gap documents under `gap-analysis/`:

| Document | Content |
|---|---|
| [Integration gap analysis](gap-analysis/M1-01-integration-gap-analysis.md) | 17 gap cards `GAP-001` to `GAP-017`, `G-01` to `G-10` traceability and `M2-00` P1 to P4 mapping |
| [Remediation plan](gap-analysis/M1-01-remediation-plan.md) | Three ordered remediation stages, the `M2-00` entry gate, acceptance criteria, verification commands and non-refactor red lines |

Architecture decision records live in
[docs/decisions/README.md](../../decisions/README.md): ADRs `0013` through
`0024` correspond to `ADR-M1-001` through `ADR-M1-012` (deliverable M1-10).

## Deliverable traceability matrix

This matrix covers all 12 deliverables `M1-01` through `M1-12`, all 10 Tasks
`M1-01` through `M1-10`, and all 12 ADRs `0013` through `0024`
(`ADR-M1-001` through `ADR-M1-012`). Deliverable M1-10 is the ADR set itself.

| Deliverable | Task(s) | Primary document | M1 ADRs (repo ADR) |
|---|---|---|---|
| M1-01 Domain Boundary Specification | M1-02 | [M1-02](M1-02-domain-boundary.md#bounded-context-definition), [Domain Overview](domains/M1-02-domain-overview.md#jixia-os-five-layer-domain-architecture), [Core Boundary](domains/M1-02-core-boundary.md#nine-core-responsibilities) | ADR-M1-001 ([0013](../../decisions/0013-community-bounded-context.md)), ADR-M1-011 ([0023](../../decisions/0023-community-modular-monolith-boundary.md)), ADR-M1-012 ([0024](../../decisions/0024-defer-plugin-runtime-in-community-m1.md)) |
| M1-02 Domain Model Spec | M1-03 | [M1-03](M1-03-domain-model.md#aggregates-and-invariants) | ADR-M1-002 ([0014](../../decisions/0014-community-space-one-to-one-mapping.md)), ADR-M1-004 ([0016](../../decisions/0016-principal-as-unified-community-actor.md)) |
| M1-03 Aggregate Design | M1-03 | [M1-03](M1-03-domain-model.md#aggregates-and-invariants) | ADR-M1-007 ([0019](../../decisions/0019-separate-topic-post-comment-aggregates.md)), ADR-M1-009 ([0021](../../decisions/0021-postgresql-composite-ownership-constraints.md)) |
| M1-04 Entity Relationship Diagram | M1-03 | [M1-03](M1-03-domain-model.md#entity-relationship-diagram) | ADR-M1-002 ([0014](../../decisions/0014-community-space-one-to-one-mapping.md)), ADR-M1-006 ([0018](../../decisions/0018-community-owned-business-data-schema.md)), ADR-M1-009 ([0021](../../decisions/0021-postgresql-composite-ownership-constraints.md)) |
| M1-05 Database Design | M1-04 | [M1-04](M1-04-database-design.md#schema-and-logical-mapping) | ADR-M1-006 ([0018](../../decisions/0018-community-owned-business-data-schema.md)), ADR-M1-008 ([0020](../../decisions/0020-bounded-community-settings-model.md)), ADR-M1-009 ([0021](../../decisions/0021-postgresql-composite-ownership-constraints.md)) |
| M1-06 Core Integration Contracts | M1-05 | [M1-05](M1-05-core-integration-contracts.md#gateway-overview) | ADR-M1-003 ([0015](../../decisions/0015-community-delegates-membership-to-core.md)), ADR-M1-005 ([0017](../../decisions/0017-core-authorization-single-enforcement-point.md)), ADR-M1-011 ([0023](../../decisions/0023-community-modular-monolith-boundary.md)) |
| M1-07 Authorization Matrix | M1-06 | [M1-06](M1-06-authorization-design.md#role-permission-matrix) | ADR-M1-003 ([0015](../../decisions/0015-community-delegates-membership-to-core.md)), ADR-M1-004 ([0016](../../decisions/0016-principal-as-unified-community-actor.md)), ADR-M1-005 ([0017](../../decisions/0017-core-authorization-single-enforcement-point.md)) |
| M1-08 Domain Event Catalog | M1-07 | [M1-07](M1-07-domain-events.md#event-catalog) | ADR-M1-010 ([0022](../../decisions/0022-community-events-via-core-outbox.md)) |
| M1-09 API Contract Draft | M1-08 | [M1-08](M1-08-api-contracts.md#endpoint-catalog) | ADR-M1-002 ([0014](../../decisions/0014-community-space-one-to-one-mapping.md)), ADR-M1-005 ([0017](../../decisions/0017-core-authorization-single-enforcement-point.md)), ADR-M1-009 ([0021](../../decisions/0021-postgresql-composite-ownership-constraints.md)) |
| M1-10 Architecture Decision Records | M1-01 through M1-10 | [ADR index](../../decisions/README.md) | ADR-M1-001 through ADR-M1-012 ([0013](../../decisions/0013-community-bounded-context.md) through [0024](../../decisions/0024-defer-plugin-runtime-in-community-m1.md)) |
| M1-11 Test Strategy | M1-09 | [M1-09](M1-09-test-strategy.md#five-layer-test-system) | ADR-M1-005 ([0017](../../decisions/0017-core-authorization-single-enforcement-point.md)), ADR-M1-006 ([0018](../../decisions/0018-community-owned-business-data-schema.md)), ADR-M1-011 ([0023](../../decisions/0023-community-modular-monolith-boundary.md)) |
| M1-12 Acceptance Report | Acceptance summary | [M1-12](M1-12-acceptance-report.md#definition-of-done-summary) | All 12: ADR-M1-001 through ADR-M1-012 ([0013](../../decisions/0013-community-bounded-context.md) through [0024](../../decisions/0024-defer-plugin-runtime-in-community-m1.md)) |

## Task coverage matrix

| Task | Output in M1 | Deliverables covered | ADRs referenced |
|---|---|---|---|
| M1-01 | [M1-01 Final Audit Report](M1-01-core-implementation-audit.md#core-subsystem-audit), [audit volumes](#audit-volume-index), [gap analysis](#gap-analysis-index) | M1-10 evidence input | [0013](../../decisions/0013-community-bounded-context.md), [0023](../../decisions/0023-community-modular-monolith-boundary.md) |
| M1-02 | [M1-02 Domain Boundary](M1-02-domain-boundary.md#bounded-context-definition), [Domain Overview](domains/M1-02-domain-overview.md#seven-architectural-principles), [Core Boundary](domains/M1-02-core-boundary.md#core-positioning), [Community Boundary](domains/M1-02-community-boundary.md#community-positioning), [Domain Ownership](domains/M1-02-domain-ownership.md#complete-data-ownership-matrix), [Context Map](domains/M1-02-context-map.md#three-way-gateway-reconciliation), [Module Dependency Rules](domains/M1-02-module-dependency-rules.md#dependency-rules), [Architecture Decisions](domains/M1-02-architecture-decisions.md#decision-overview) | M1-01 | [0013](../../decisions/0013-community-bounded-context.md), [0023](../../decisions/0023-community-modular-monolith-boundary.md), [0024](../../decisions/0024-defer-plugin-runtime-in-community-m1.md) |
| M1-03 | [M1-03 Domain Model](M1-03-domain-model.md#aggregates-and-invariants) | M1-02, M1-03, M1-04 | [0014](../../decisions/0014-community-space-one-to-one-mapping.md), [0016](../../decisions/0016-principal-as-unified-community-actor.md), [0019](../../decisions/0019-separate-topic-post-comment-aggregates.md), [0021](../../decisions/0021-postgresql-composite-ownership-constraints.md) |
| M1-04 | [M1-04 Database Design](M1-04-database-design.md#physical-ddl-draft) | M1-05 | [0014](../../decisions/0014-community-space-one-to-one-mapping.md), [0018](../../decisions/0018-community-owned-business-data-schema.md), [0020](../../decisions/0020-bounded-community-settings-model.md), [0021](../../decisions/0021-postgresql-composite-ownership-constraints.md) |
| M1-05 | [M1-05 Core Integration Contracts](M1-05-core-integration-contracts.md#gateway-overview) | M1-06 | [0015](../../decisions/0015-community-delegates-membership-to-core.md), [0017](../../decisions/0017-core-authorization-single-enforcement-point.md), [0023](../../decisions/0023-community-modular-monolith-boundary.md) |
| M1-06 | [M1-06 Authorization Design](M1-06-authorization-design.md#capability-catalog) | M1-07 | [0015](../../decisions/0015-community-delegates-membership-to-core.md), [0016](../../decisions/0016-principal-as-unified-community-actor.md), [0017](../../decisions/0017-core-authorization-single-enforcement-point.md) |
| M1-07 | [M1-07 Domain Events](M1-07-domain-events.md#event-catalog) | M1-08 | [0022](../../decisions/0022-community-events-via-core-outbox.md) |
| M1-08 | [M1-08 API Contracts](M1-08-api-contracts.md#endpoint-catalog) | M1-09 | [0014](../../decisions/0014-community-space-one-to-one-mapping.md), [0017](../../decisions/0017-core-authorization-single-enforcement-point.md), [0021](../../decisions/0021-postgresql-composite-ownership-constraints.md) |
| M1-09 | [M1-09 Test Strategy](M1-09-test-strategy.md#five-layer-test-system) | M1-11 | [0017](../../decisions/0017-core-authorization-single-enforcement-point.md), [0018](../../decisions/0018-community-owned-business-data-schema.md), [0023](../../decisions/0023-community-modular-monolith-boundary.md) |
| M1-10 | [M1-10 Architecture Review](M1-10-architecture-review.md#gap-closure-ledger) | M1-10, M1-12 | [0013](../../decisions/0013-community-bounded-context.md) through [0024](../../decisions/0024-defer-plugin-runtime-in-community-m1.md) |

## ADR index

| ADR | M1 Reference | Title | Primary M1 evidence |
|---|---|---|---|
| [0013](../../decisions/0013-community-bounded-context.md) | ADR-M1-001 | Community Bounded Context | [M1-02](M1-02-domain-boundary.md#bounded-context-definition), [Domain Overview](domains/M1-02-domain-overview.md#seven-architectural-principles), [M1-04](M1-04-database-design.md#schema-and-logical-mapping) |
| [0014](../../decisions/0014-community-space-one-to-one-mapping.md) | ADR-M1-002 | Community to Space One-to-One Mapping | [M1-03](M1-03-domain-model.md#aggregates-and-invariants), [M1-04](M1-04-database-design.md#schema-and-logical-mapping), [Community Boundary](domains/M1-02-community-boundary.md#organization-community-and-space-boundary) |
| [0015](../../decisions/0015-community-delegates-membership-to-core.md) | ADR-M1-003 | Community Delegates Membership to Core | [M1-05](M1-05-core-integration-contracts.md#membershipgateway), [M1-06](M1-06-authorization-design.md#role-permission-matrix), [Architecture Decisions](domains/M1-02-architecture-decisions.md#d-05-membership-ownership) |
| [0016](../../decisions/0016-principal-as-unified-community-actor.md) | ADR-M1-004 | Principal as the Unified Community Actor | [M1-03](M1-03-domain-model.md#principalid-replaces-userid) |
| [0017](../../decisions/0017-core-authorization-single-enforcement-point.md) | ADR-M1-005 | Core Authorization as the Single Enforcement Point | [M1-06](M1-06-authorization-design.md#capability-catalog), [M1-05](M1-05-core-integration-contracts.md#authorizationgateway) |
| [0018](../../decisions/0018-community-owned-business-data-schema.md) | ADR-M1-006 | Community-Owned Business Data Schema | [M1-04](M1-04-database-design.md#tenant-isolation-and-privileges), [Domain Ownership](domains/M1-02-domain-ownership.md#community-schema-tables) |
| [0019](../../decisions/0019-separate-topic-post-comment-aggregates.md) | ADR-M1-007 | Separate Topic, Post and Comment Aggregates | [M1-03](M1-03-domain-model.md#topic-and-initial-post-creation) |
| [0020](../../decisions/0020-bounded-community-settings-model.md) | ADR-M1-008 | Bounded Community Settings Model | [M1-04](M1-04-database-design.md#communitysettings-jsonb-constraints-and-evolution) |
| [0021](../../decisions/0021-postgresql-composite-ownership-constraints.md) | ADR-M1-009 | PostgreSQL Composite Ownership Constraints | [M1-04](M1-04-database-design.md#constraints-and-indexes), [M1-04](M1-04-database-design.md#lock-ordering-and-concurrency) |
| [0022](../../decisions/0022-community-events-via-core-outbox.md) | ADR-M1-010 | Community Events via Core Outbox | [M1-07](M1-07-domain-events.md#event-catalog), [Context Map](domains/M1-02-context-map.md#synchronous-and-asynchronous-boundary) |
| [0023](../../decisions/0023-community-modular-monolith-boundary.md) | ADR-M1-011 | Community Modular Monolith Boundary | [M1-02](M1-02-domain-boundary.md#future-rust-crate-mapping), [Module Dependency Rules](domains/M1-02-module-dependency-rules.md#workspace-layer-mapping), [M1-05](M1-05-core-integration-contracts.md#transaction-boundary) |
| [0024](../../decisions/0024-defer-plugin-runtime-in-community-m1.md) | ADR-M1-012 | Defer Plugin Runtime in Community M1 | [M1-02](M1-02-domain-boundary.md#future-rust-crate-mapping), [Architecture Decisions](domains/M1-02-architecture-decisions.md#d-11-plugin-boundary), [M1-10](M1-10-architecture-review.md#owner-decision-traceability) |

## Phase 2 milestone roadmap

| Milestone | Name | Scope and exit condition |
|---|---|---|
| M1 | Community Domain Foundation | This baseline: 12 original M1 design documents, 7 M1-02 domain-boundary focused documents under `domains/`, 10 M1-01 audit volumes, 2 gap-analysis documents, 12 ADRs and guardrail sync; zero code. M1-01 acceptance decision `PASS WITH CONDITIONS`. Exit: independent review `APPROVE_READY` on frozen commit |
| M2 | Community Core Implementation | Implement M2-00 Core prerequisites, `crates/domain-community`, `crates/kernel/src/community/`, `migrations/0006_community_schema.sql` and RLS verification; exit: PostgreSQL 19 RLS/mutation gate and domain/security tests green |
| M3 | Community HTTP Contracts and Client Projection | Add Community OpenAPI paths, JSON Schema, fixtures, Rust DTOs and regenerated `@jixia/api-client`; exit: three-way differential and live differential green |
| M4 | Interaction, Moderation and Notification Runtime | Implement reactions, follows, reports, moderation actions and in-community notifications through existing gateways and outbox consumers; exit: moderation and notification security scenarios green |
| M5 | Attachment Storage Pipeline | Add object storage adapter and attachment lifecycle behind `attachment` metadata contracts; exit: upload limits, hash verification and deletion rules verified |
| M6 | Agent Participation and Approval Workflows | Enable agent actors through existing PDP/`RequireApproval` gates for Community capabilities; exit: approval and delegation integration tests green |
| M7 | Community Frontend Experience | Build TanStack Start/Router/Query/Form and `@ui-sdk/*` surfaces in `packages/ui` over generated clients; exit: strict Zod client and UI accessibility tests green |
| M8 | Phase 2 Hardening and Acceptance | Scale, concurrency, load, redaction, retention and end-to-end Phase 2 acceptance; exit: Phase 2 acceptance report with real evidence |

Milestones M2 through M8 are future planned work, not delivered by M1. Each
milestone must update the relevant contracts, guardrails and tests together;
none may weaken a Phase 1 locked assertion.

## Engineering principles

1. **English-only repository:** all docs, code, ADRs and commits are English
   with zero CJK, enforced by `scripts/verify_contracts.py`.
2. **Backend authority:** Rust, Axum, SQLx, PostgreSQL 19, `jiff` and OpenAPI
   3.1 with JSON Schema Draft 2020-12 are authoritative; TypeScript and Zod are
   generated projections only.
3. **Core owns identity, membership and authorization:** Community references
   `PrincipalId`, delegates membership to Core and uses Core PEP/PDP as the
   single authorization point.
4. **Single atomic transaction:** Community writes and linked Core Space,
   Resource, Audit and Outbox rows commit or roll back together in one
   `PgTenantTx`; no distributed compensation.
5. **Four-layer tenant isolation:** `PgTenantTx`, `SET LOCAL`, fail-closed
   `FORCE ROW LEVEL SECURITY` and composite foreign keys apply to every
   Community table.
6. **Strict contracts everywhere:** `additionalProperties: false`, Rust
   `#[serde(deny_unknown_fields)]`, Zod `.strict()`, strict enums and validated
   identifiers; no wrapper envelopes or unknown fields.
7. **Deterministic verification:** fixed PBT seed `0x004a_4958_4941` with 1,000
   cases, three-way differential, real PostgreSQL 19 RLS checks and negative
   guardrail cases; no sleeps, blind retries or mocked security checks.
8. **Zero escape hatches:** no `unsafe`, no `#[allow]`/`#[expect]`, no
   `unwrap()`/`expect()` in library code, no `@ts-ignore`/`any`, no weakened
   assertions or RLS policies.
9. **Events are integration facts only:** outbox events use two-segment
   snake_case types, strict payloads and idempotent consumer receipts; events
   never authorize requests.
10. **Evidence over assertion:** every design claim cites baseline `file:line`
    evidence or a delivered artifact; no invented measurements, no speculative
    plugin runtime and no hidden scope expansion.

## Verification entry points

- [M1-12 Acceptance Report](M1-12-acceptance-report.md#verification-record) —
  30 Definition of Done items and verification record.
- [M1-09 Test Strategy](M1-09-test-strategy.md#verification-commands-and-gates)
  — future Community test gates and commands.
- [M1-10 Architecture Review](M1-10-architecture-review.md#independent-review-sign-off)
  — independent cross-model review sign-off area.
- [M1-01 Final Audit Report](M1-01-core-implementation-audit.md) — 17-section
  audit report, 17-module table and the 29-item DoD checklist.
- [ADR index](../../decisions/README.md) — all 24 ADRs with links.
