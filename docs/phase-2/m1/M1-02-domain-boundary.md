# M1-02: Community Domain Boundary Specification

- **Spec:** `JIXIA-M1-02 (v1.0)`
- **Task and deliverable mapping:** Task `M1-02` maps to baseline Deliverable
  `M1-01` (Domain Boundary Specification). The historical deliverable table in
  [README](README.md#deliverable-traceability-matrix) keeps that numbering; it
  is not silently renamed.
- **Status:** `M1-01-Aligned (main @ e24f5f85)`
- **Baseline:** `main @ e24f5f85e16c3c1e9aa1237fb0224a4883ae123207c558c92d6838b7341c12ee`
- **M1-01 verdict:** `PASS WITH CONDITIONS`
  ([M1-01 Final Audit Report](M1-01-core-implementation-audit.md#17-m1-01-acceptance-decision))
- **ADR baseline:** [ADR 0013](../../decisions/0013-community-bounded-context.md)
  through [ADR 0024](../../decisions/0024-defer-plugin-runtime-in-community-m1.md);
  zero new standalone ADR is added.
- **Scope:** documentation and documentation guardrails only; no production
  code, migration, frozen contract, ADR file or CI job is changed by M1-02.

## Deliverables and scope

This document is the executive index, core decision summary, 27-item
Definition of Done checklist and review entry point for `JIXIA-M1-02`. It
defines the Community bounded context, its responsibilities versus Core, its
six internal submodules, the inter-module communication matrix, the five-layer
Cargo workspace mapping and the handoff boundary to M1-03. It adds design only
and changes no production code.

The dual numbering exists because the Phase 2 baseline numbered deliverables
and tasks separately: Task `M1-02` produced the deliverable labelled `M1-01`
in the baseline table. Where `JIXIA-M1-02` section numbers are cited, they
refer to the owner specification; where `M1-01` is cited, it refers to the
audit report and its verdict.

Related records:
[Decisions README](../../decisions/README.md) (all 24 ADRs) and the
[M1-01 integration gap analysis](gap-analysis/M1-01-integration-gap-analysis.md).

## Deliverable navigation

| Deliverable | Focused document | Scope and decision content |
|---|---|---|
| A | [M1-02-A: Domain Overview](domains/M1-02-domain-overview.md) | Purpose, 10 boundary questions, 7 architectural principles, five-layer domain architecture, boundary validation rubric and anti-pattern prevention |
| B | [M1-02-B: Core Domain Boundary](domains/M1-02-core-boundary.md) | Core positioning, 9 Core responsibilities, 15 explicit non-responsibilities and the Request Context / Security Boundary |
| C | [M1-02-C: Community Domain Boundary](domains/M1-02-community-boundary.md) | Community positioning, 6 core capabilities, non-responsibilities, business ownership, Options A/B/C resolution, internal bounded contexts and M1-03 handoff |
| D | [M1-02-D: Domain Ownership and Data Boundary](domains/M1-02-domain-ownership.md) | Complete 37-row ownership matrix, 6 data access principles and the PostgreSQL 19 database boundary |
| E | [M1-02-E: Context Map and Cross-Domain Interaction](domains/M1-02-context-map.md) | Community–Core dependency diagram, 10/9/8 gateway reconciliation, future domain boundaries, synchronous/asynchronous rules and two end-to-end sequences |
| F | [M1-02-F: Module Dependency Rules and Enforcement](domains/M1-02-module-dependency-rules.md) | Modular monolith workspace mapping, allow/forbid rules, 7×7 matrix and executable static/compile-time enforcement requirements |
| G | [M1-02-G: Architecture Decisions](domains/M1-02-architecture-decisions.md) | `D-01`–`D-14` decision overview and 14 structured cards with 6 required fields, ADR strategy, 24-ADR mapping index and M2-00 exit criteria registry |

## M1-01 evidence intake and M2-00 gates

M1-01 re-verified the Phase 1 baseline at `254435c1` and closed with
`PASS WITH CONDITIONS`: zero Phase 1 P0 security vulnerabilities and zero P0
tenant-isolation vulnerabilities
([M1-01 section 6](M1-01-core-implementation-audit.md#phase-1-p0-findings)).
The 17-module audit status is `8 Verified, 1 Implemented, 7 Partial, 1 Not
Applicable`, with zero `Missing`, `Inconsistent` or `Blocked`
([M1-01 module summary](M1-01-core-implementation-audit.md#17-module-audit-summary)).
The remaining gaps are entry conditions for Community code or scheduled
milestone work, not Phase 1 defects. The 17 gap records are:

| Gap | Module | Priority | Status | M2-00 group | Disposition |
|---|---|---|---|---|---|
| `GAP-001` | Identity | None | Resolved | - | Principal model already satisfies Community; no action |
| `GAP-002` | Tenant | None | Resolved | - | No Phase 1 tenant gap; cache and attachment dimensions are future constraints |
| `GAP-003` | Organization | None | Resolved | - | Organization configuration deliberately omitted; no consumer |
| `GAP-004` | Space / Resource | P0 (M2 entry gate) | Pending | P1 | Shared-transaction helpers, published traits and cross-organization Space binding trigger |
| `GAP-005` | Membership | P0 (M2 entry gate) | Pending | P4 | Assignment `DELETE` grant and Space-scope RBAC active-membership join |
| `GAP-006` | Authorization | P1 | Pending | P4 | Register 25 three-segment Community capabilities and bind four roles |
| `GAP-007` | Event System | P0 (M2 entry gate) | Pending | P2 | Extend closed enums, identifier prefixes and cursor tags |
| `GAP-008` | Outbox | P1 | Pending | P3 | Request-scoped server-side `correlation_id` and `RequestContext` boundary |
| `GAP-009` | Audit Log | P2 | Pending | - | Non-blocking deferred; non-`resource` projection returns null |
| `GAP-010` | Database | P2 | Pending | - | Non-blocking deferred; manual registration of `0006_community_schema.sql` |
| `GAP-011` | API Contracts | P1 | Pending | P1 | Publish nine concrete gateways as eight port traits (combined with GAP-004) |
| `GAP-012` | Testing | P2 | Pending | - | Non-blocking deferred; guardrail suite wall-time optimization |
| `GAP-013` | Configuration | None | Resolved | - | Typed bounded configuration verified; no gap |
| `GAP-014` | Plugin Foundation | P2 | Resolved | - | Deferred by ADR 0024; zero plugin code |
| `GAP-015` | Agent Foundation | P2 | Pending | - | Non-blocking deferred to M6; run persistence/runtime and new ADR |
| `GAP-016` | Attachments | P2 | Pending | - | Non-blocking deferred to M5; storage, key policy and permission integration |
| `GAP-017` | Documentation and guardrails | P2 | Resolved | - | Documentation and guardrails extended for each milestone |

**Non-blocking deferred items:** `GAP-009`, `GAP-010`, `GAP-012`, `GAP-015`
and `GAP-016` are not M2 entry blockers. They remain owned and scheduled as
recorded in the
[remediation plan](gap-analysis/M1-01-remediation-plan.md#stage-3-p2-deferred-improvements):
M2 read model/schema registration, dedicated guardrail tooling, M5 attachment
storage (new ADR) and M6 agent runtime (new ADR).

**M2-00 entry gates** (all four groups are a conjunction; see
[M1-01 M2-00 prerequisites](M1-01-core-implementation-audit.md#m2-00-core-prerequisites)
and [M1-05 prerequisites](M1-05-core-integration-contracts.md#m2-00-core-prerequisites-interfaces)):

| Group | Gaps | Required landing | Exit condition |
|---|---|---|---|
| P1 | `GAP-004`, `GAP-011` | `*_in_tx` helpers for Space, Resource, Membership and RBAC services; publish eight port traits; add `community.communities` cross-organization Space binding trigger | Existing Phase 1 tests green; `PgTenantTx::executor` remains `pub(crate)`; `deny.toml` wrappers unchanged; one contract test per trait; trigger rejects mismatched organization |
| P2 | `GAP-007` | Extend `EntityType` (+11), `EventOperation` (+4), `AnyEntityId` (+11 prefixes) and `CursorEntity` (+11 tags); update schemas, fixtures, Zod and OpenAPI | Zero-drift three-way differential; all 15 Community event types round-trip; `event_type` stays two-segment snake_case |
| P3 | `GAP-008` | Middleware-generated server-side UUIDv7 `correlation_id`; add to `AuthenticatedSession`; populate `Problem.trace_id`; propagate to audit and outbox | One identifier per request across allow, deny and approval paths; no client header accepted; `RequestContext` evidence recorded |
| P4 | `GAP-005`, `GAP-006` | `GRANT DELETE ON core.principal_role_assignments TO jixia_app`; active-membership RBAC join; register 25 capabilities and four Community role bindings | Grant asserted in `verify-rls.sql`; revoked member resolves zero Space-scope role capability; all 25 capabilities authorize through roles |

**Independent review status:** `M1-10` sign-off remains
`Pending independent review` in
[M1-10 Independent review sign-off](M1-10-architecture-review.md#independent-review-sign-off).
This document and the focused suite do not claim reviewer approval or owner
sign-off.

## Bounded context definition

Community is an independent business bounded context in the JIXIA modular
monolith. It owns the future `community` PostgreSQL 19 schema with 11 planned
tables (`community.communities`, `categories`, `topics`, `posts`, `comments`,
`reactions`, `follows`, `attachments`, `reports`, `moderation_actions` and
`notifications`), the planned pure domain crate `crates/domain-community`, the
SQLx adapter module `crates/kernel/src/community/` and the Axum route module
`apps/server/src/routes/community/` (ADR 0013, ADR 0023).

The boundary is exact:

- Core owns the **17 frozen `core.*` tables** and **5 `runtime.*` tables**;
  M1-04 plans **11 `community.*` tables** in a separate PostgreSQL 19 schema.
  No `core.*` table is altered or extended, no table is created in `public`, and
  no `community.*` table is accessible through a cross-schema view.
- Every Community table uses `core.jixia_uuidv7` identifiers, a
  `UNIQUE (tenant_id, id)` key, composite `(tenant_id, ...)` parent foreign keys
  where Core is referenced, and `ENABLE` plus `FORCE ROW LEVEL SECURITY`.
- Core owns identity, tenancy, organizations, Spaces, resource registry,
  membership and roles, authorization, events, audit and configuration.
  Community owns business data and behavior: profiles and settings, categories,
  content, interactions, attachment metadata, governance and in-app
  notifications. Membership, authorization, resources, audit and outbox cross
  the boundary only through declared gateways.
- The full conceptual mapping is in
  [M1-02-A](domains/M1-02-domain-overview.md#jixia-os-five-layer-domain-architecture);
  the detailed Core boundary is in
  [M1-02-B](domains/M1-02-core-boundary.md#core-positioning); the Community
  detail is in
  [M1-02-C](domains/M1-02-community-boundary.md#community-positioning); and the
  complete data ownership matrix is in
  [M1-02-D](domains/M1-02-domain-ownership.md#complete-data-ownership-matrix).

## Core versus Community responsibilities

| Concern | Core owner | Community responsibility |
|---|---|---|
| Tenant isolation | `PgTenantTx`, `SET LOCAL`, `FORCE ROW LEVEL SECURITY`, composite foreign keys | Uses the same four-layer isolation in the `community` schema; never opens an independent transaction |
| Actors | `core.principals`, `PrincipalId`, `AuthenticatedSession`, `PrincipalKind` | References `PrincipalId` only; never stores a `UserId` or a second actor identity |
| Organizations and Spaces | `core.organizations`, `core.spaces`, visibility and lifecycle | Binds one Community to one Space through `space_id` and synchronizes visibility through `SpaceGateway` |
| Membership and roles | `core.space_memberships`, `core.roles`, `core.principal_role_assignments` | Calls `MembershipGateway`; owns no member or role table; M2-00 P4 precondition |
| Authorization | Core PEP/PDP with three-state decisions and 25 capabilities registered in M2-00 P4 | Calls `AuthorizationGateway`; never evaluates policy, ownership or capability itself |
| Resource index | `core.resources` with eight Community kinds | Calls `ResourceGateway`; never writes `core.resources` directly |
| Audit | `core.audit_logs`, allowed audit in transaction, denied/approval audit via `audit_pool` | Calls `AuditGateway` for allowed writes; never writes denial audit |
| Outbox and events | `core.outbox_events`, dispatcher and consumer receipts | Calls `OutboxGateway` in the same transaction; events never replace authorization |
| Community business data | Not owned by Core | Owns the 11 planned `community.*` tables and their invariants |
| Future runtimes | Not present in Phase 1 | Plugin runtime deferred by ADR 0024; Agent Runtime deferred to M6; Knowledge and Workflow are future domains |

## Boundary diagram

```mermaid
graph TD
    HTTP["apps/server/src/routes/community<br/>Axum routes /api/v1/communities/*"]
    APP["crates/kernel/src/community<br/>Application orchestration and SQLx adapters"]
    DOMAIN["crates/domain-community<br/>Pure entities, invariants, state machines, port traits"]
    CORE["Core Kernel<br/>17 core tables + 5 runtime tables"]
    PORTS["Eight Core Integration Port Traits"]
    OUTBOX["core.outbox_events + embedded dispatcher"]
    DB["PostgreSQL 19<br/>community schema with 11 planned tables"]

    HTTP --> APP
    APP --> DOMAIN
    APP --> PORTS
    PORTS --> CORE
    APP --> DB
    CORE --> OUTBOX
    OUTBOX -. "committed integration events" .-> CONSUMERS["Future authorized consumers<br/>notification, moderation projections, Knowledge, Agent, Workflow"]
```

Boundary enforcement rests on three executable layers: Cargo dependency
allowlists and `deny.toml` wrappers (`deny.toml:5-11`), schema and ownership
rules with `FORCE RLS` and composite keys, and static checks in
`scripts/verify_contracts.py` (workspace/dependency checks at `:2634-2839`).
The planned `crates/domain-community` is added in M2 with matching guardrail
extensions; M1 documents the target and creates no source file.

## Inter-module communication matrix

`Y` means allowed, `N` means forbidden, `C` means allowed only through the
listed contract. Rows are callers; columns are targets. The same matrix is
detailed with its enforcement table in
[M1-02-F](domains/M1-02-module-dependency-rules.md#inter-module-communication-matrix)
and its domain flows in
[M1-02-E](domains/M1-02-context-map.md#cross-domain-interaction-design).

| Caller to target | `community` | `forum` | `interaction` | `attachment` | `moderation` | `notification` | Core Kernel |
|---|---|---|---|---|---|---|---|
| `community` | own | N | N | N | N | C event | C gateways |
| `forum` | C read contract | own | N | C metadata query | C moderation command | C event | C gateways |
| `interaction` | C read contract | C visibility query | own | N | N | C event | C gateways |
| `attachment` | C read contract | C owner existence query | N | own | N | N | C gateways |
| `moderation` | C read contract | C content state command | N | N | own | C event | C gateways |
| `notification` | C read contract | C read redacted DTO | N | N | N | own | C gateways |
| Core Kernel to Community | N | N | N | N | N | N | N |

Allowed communication forms:

- Public application services and read-only query contracts in
  `crates/domain-community`.
- Core Integration Gateway port traits for any Core read or write; the eight
  traits are `PrincipalContextGateway`, `OrganizationGateway`, `SpaceGateway`,
  `MembershipGateway`, `AuthorizationGateway`, `ResourceGateway`,
  `AuditGateway` and `OutboxGateway` (`M1-05:16-83`).
- Transactional outbox events for asynchronous side effects after commit.

Forbidden communication forms:

- Direct cross-submodule repository or SQL access to another submodule's table.
- Community writing Core tables directly outside a gateway port.
- Core depending on or importing Community types in reverse.
- Cross-schema views or ad-hoc joins between `community.*` and `core.*`.
- Using asynchronous events to replace synchronous authorization checks.
- Reading another submodule's rows to make an authorization decision; only Core
  PEP/PDP decides.

**Red line:** asynchronous events never replace authorization. A consumer
receiving `topic.created` or `content.moderated` must not treat the event as an
access grant; it re-authorizes and re-reads current state through an authorized
contract. The full rule is in
[Asynchronous event rule](#asynchronous-event-rule) and
[M1-02-E](domains/M1-02-context-map.md#publish-content-sequence).

## Asynchronous event rule

Events are integration notifications of already-committed transactions. They
never grant, deny or evaluate authorization. A consumer receiving
`topic.created` or `content.moderated` must not assume the event is an access
grant; it calls the same authorized read API or Core PDP when handling a user
request. Delivery is at-least-once, so consumers deduplicate with
`runtime.outbox_consumer_receipts` and re-read current state through the owning
application contract (`M1-07:125-161,196-211`).

Synchronous calls are mandatory for:

- any write that depends on current membership, role or policy state;
- any read that returns content to a principal;
- owner transfer, moderation action and visibility changes.

`hop_count <= 8`, two-segment snake_case event types and strict event payloads
are frozen by ADR 0022 and verified in `M1-07:57-123` and
`contracts/database/v1/core-schema.sql:413-417`.

## Future Rust crate mapping

The source draft's logical layout maps to the real five-layer Cargo workspace;
the mature Phase 1 crate layout is not flattened or migrated. Full details,
allow/forbid lists and negative enforcement requirements are in
[M1-02-F](domains/M1-02-module-dependency-rules.md#workspace-layer-mapping).

| Layer | Workspace path | Contents | Dependency rule |
|---|---|---|---|
| 1 | `crates/contracts` (`jixia-contracts`) | Typed identifiers, DTOs, state machines, authorization types, event envelopes and pagination | Production dependencies `{serde, jiff, uuid}` (`scripts/verify_contracts.py:2781-2793`) |
| 2 | `crates/kernel-boundary` (`jixia-kernel-boundary`) | `TenantContext`, `SystemContext`, `TenantTxGuard`, audit channel typestates and `compile_fail` doctests | Production dependency exactly `{jixia-contracts}` (`scripts/verify_contracts.py:2794-2803`) |
| 3 | Six existing `crates/domain-*` plus planned `crates/domain-community` | Pure domain entities, invariants, state machines and port traits; IO-free | Production dependencies exactly `{jixia-contracts, jixia-kernel-boundary, thiserror}`; no `sqlx`, `axum`, `tokio`, `serde_json` or `chrono` (`scripts/verify_contracts.py:2805-2836`) |
| 4 | `crates/kernel` (`jixia-kernel`), future `crates/kernel/src/community/` | SQLx repositories, gateway implementations, application orchestration, PEP/PDP and migrations | The only crate allowed to depend on `sqlx` and `jiff-sqlx` (`deny.toml:5-11`); no `axum` or `tokio` |
| 5 | `apps/server` (`jixia-server`), future `apps/server/src/routes/community/` | Axum middleware, route extraction, validation and RFC 9457 responses | The only crate allowed to depend on `axum`; forbidden `sqlx`, `jiff-sqlx` and `jixia_kernel::sqlx` in source (`scripts/verify_contracts.py:2710-2714,2854-2868`) |

The M1 baseline creates none of these source files; it records the target
layout and dependency constraints for M2-00 and M2. The planned
`crates/domain-community/src/ports/` has eight trait modules and six submodule
directories (`community`, `forum`, `interaction`, `attachment`, `moderation`,
`notification`). M2 must add `domain-community` to the exact dependency guard
(`DOMAIN_CRATE_EXACT_DEPS` or the current `expected_domain_deps` set in
`scripts/verify_contracts.py:2805-2836`) with negative regressions, and the
`>= 5` `compile_fail` doctest workspace guard
(`scripts/verify_contracts.py:2905-2914`) must remain green.

## M1-02 definition of done checklist

The M1-02 Definition of Done contains exactly **27 verifiable items** in five
groups: **5 + 7 + 5 + 6 + 4 = 27**. Each item links to the focused document and
anchor where its evidence lives.

### 16.1 Domain Boundary (5 items)

| # | Definition of Done item | Evidence |
|---|---|---|
| 16.1-1 | Core responsibilities are bounded to the nine shared capabilities and the 17 frozen `core.*` tables | [M1-02-B: Nine core responsibilities](domains/M1-02-core-boundary.md#nine-core-responsibilities) |
| 16.1-2 | Community responsibilities cover the six capability groups and the 11 planned `community.*` tables | [M1-02-C: Six core capabilities](domains/M1-02-community-boundary.md#six-core-capabilities) |
| 16.1-3 | The Core–Community boundary defines the shared port traits and forbids direct cross-domain access | [M1-02-E: Three-way gateway reconciliation](domains/M1-02-context-map.md#three-way-gateway-reconciliation) |
| 16.1-4 | Future domain boundaries for Knowledge, Agent Runtime, Plugin Runtime, Workflow Runtime and the Experience Layer are recorded | [M1-02-E: Future domains and experience layer boundaries](domains/M1-02-context-map.md#future-domains-and-experience-layer-boundaries) |
| 16.1-5 | No business capability or table has duplicate ownership; one complete matrix assigns owners | [M1-02-D: Complete data ownership matrix](domains/M1-02-domain-ownership.md#complete-data-ownership-matrix) |

### 16.2 Data Ownership (7 items)

| # | Definition of Done item | Evidence |
|---|---|---|
| 16.2-1 | Principal identity ownership is assigned to Core and Community uses `PrincipalId` only | [M1-02-D: Core schema tables](domains/M1-02-domain-ownership.md#core-schema-tables), [M1-02-G: D-04 Principal Usage](domains/M1-02-architecture-decisions.md#d-04-principal-usage) |
| 16.2-2 | Tenant data and isolation ownership are assigned to Core | [M1-02-D: Core schema tables](domains/M1-02-domain-ownership.md#core-schema-tables), [M1-02-D: Runtime schema tables](domains/M1-02-domain-ownership.md#runtime-schema-tables) |
| 16.2-3 | Organization data ownership is assigned to Core and organization configuration is explicitly omitted | [M1-02-D: Core schema tables](domains/M1-02-domain-ownership.md#core-schema-tables), [M1-02-B: Core non-responsibilities](domains/M1-02-core-boundary.md#core-non-responsibilities) |
| 16.2-4 | Membership and role ownership are assigned to Core with M2-00 P4 precondition | [M1-02-D: Core schema tables](domains/M1-02-domain-ownership.md#core-schema-tables), [M1-02-G: D-05 Membership Ownership](domains/M1-02-architecture-decisions.md#d-05-membership-ownership) |
| 16.2-5 | Community ownership covers the 11 planned `community.*` tables and submodules | [M1-02-D: Community schema tables](domains/M1-02-domain-ownership.md#community-schema-tables) |
| 16.2-6 | Knowledge assets and runtime ownership are recorded as deferred future-domain boundaries | [M1-02-D: Future-domain assets](domains/M1-02-domain-ownership.md#future-domain-assets), [M1-02-G: D-09 Knowledge Boundary](domains/M1-02-architecture-decisions.md#d-09-knowledge-boundary) |
| 16.2-7 | Cross-domain access rules cover owner-only writes, read projections, events, business-rule guards and foreign-key limits | [M1-02-D: Six data access principles](domains/M1-02-domain-ownership.md#six-data-access-principles) |

### 16.3 Context Map (5 items)

| # | Definition of Done item | Evidence |
|---|---|---|
| 16.3-1 | The Core–Community context map reconciles the 10 logical gateways, 9 logical contracts and 8 Rust port traits | [M1-02-E: Three-way gateway reconciliation](domains/M1-02-context-map.md#three-way-gateway-reconciliation) |
| 16.3-2 | The Community–Knowledge boundary is a read-only/event-consumer relationship with no bidirectional dependency | [M1-02-E: Knowledge Domain](domains/M1-02-context-map.md#knowledge-domain) |
| 16.3-3 | The Community–Agent Runtime boundary records `PrincipalId` participation and the M6 runtime deferral | [M1-02-E: Agent Runtime](domains/M1-02-context-map.md#agent-runtime) |
| 16.3-4 | The Community–Plugin Runtime boundary records ADR 0024 deferral, extension points and no direct DB writes | [M1-02-E: Plugin Runtime](domains/M1-02-context-map.md#plugin-runtime) |
| 16.3-5 | Event collaboration defines the synchronous/asynchronous boundary, outbox contract and consumer re-authorization rule | [M1-02-E: Synchronous and asynchronous boundary](domains/M1-02-context-map.md#synchronous-and-asynchronous-boundary) |

### 16.4 Architecture (6 items)

| # | Definition of Done item | Evidence |
|---|---|---|
| 16.4-1 | The modular monolith boundary maps the logical layout to the real five-layer Cargo workspace | [M1-02-F: Workspace layer mapping](domains/M1-02-module-dependency-rules.md#workspace-layer-mapping) |
| 16.4-2 | Public interface rules require the eight port traits and forbid concrete kernel service calls from domain code | [M1-02-F: Allow rules](domains/M1-02-module-dependency-rules.md#allow-rules) |
| 16.4-3 | Cross-module Repository access rules forbid shared repositories, cross-schema views and direct table writes | [M1-02-F: Forbid rules](domains/M1-02-module-dependency-rules.md#forbid-rules) |
| 16.4-4 | Request Context rules separate verified Phase 1 contexts from planned M2-00 P3 `RequestContext` and `correlation_id` | [M1-02-B: Request context and security boundary](domains/M1-02-core-boundary.md#request-context-and-security-boundary) |
| 16.4-5 | The data access boundary covers three-schema isolation, four-layer tenant isolation, lock order and grants | [M1-02-D: PostgreSQL 19 database boundary](domains/M1-02-domain-ownership.md#postgresql-19-database-boundary) |
| 16.4-6 | All required ADRs are completed by reuse of the 24 accepted ADRs; zero new ADR is required | [M1-02-G: ADR strategy statement](domains/M1-02-architecture-decisions.md#adr-strategy-statement) |

### 16.5 Review (4 items)

| # | Definition of Done item | Status | Evidence |
|---|---|---|---|
| 16.5-1 | The M1-01 verdict `PASS WITH CONDITIONS` and its 17 gap findings are incorporated | Met | [M1-02-G: Decision overview](domains/M1-02-architecture-decisions.md#decision-overview), [M1-01 acceptance decision](M1-01-core-implementation-audit.md#17-m1-01-acceptance-decision) |
| 16.5-2 | All open items and M2-00 exit criteria are recorded with owners and dispositions | Met | [M1-02-G: Open items and M2-00 exit criteria registry](domains/M1-02-architecture-decisions.md#open-items-and-m2-00-exit-criteria-registry) |
| 16.5-3 | Zero unresolved P0 architecture conflicts remain; Phase 1 P0 findings are zero and entry gates are scheduled | Met | [M1-02-B: Core positioning](domains/M1-02-core-boundary.md#core-positioning), [M1-01 P0 findings](M1-01-core-implementation-audit.md#phase-1-p0-findings) |
| 16.5-4 | Architecture review is approved by the independent reviewer and owner | **Pending independent review & owner sign-off** | [M1-10 Independent review sign-off](M1-10-architecture-review.md#independent-review-sign-off), [M1-02-G registry](domains/M1-02-architecture-decisions.md#open-items-and-m2-00-exit-criteria-registry) |

Item 16.5-4 is intentionally not marked `Met`. The independent cross-model
review has not been recorded and `M1-10` remains `Pending independent review`.

## M1-03 handoff boundary

`M1-02` locks the domain boundary, five-layer topology, Core versus Community
responsibilities, six internal submodules, gateway reconciliation, data
ownership, database boundary, cross-domain interactions and `D-01`–`D-14`.
`M1-03-domain-model.md` is already merged and owns the authoritative Rust
structures for 12 entities and value objects, six `stateDiagram-v2` state
machines, the three-step Topic plus initial Post deferred-constraint protocol
and the complete ERD. M1-02 must not rewrite M1-03's entity fields, transition
matrices, SQL constraints or ERD, and M1-03 work must respect M1-02's ownership
and submodule mapping. The detailed boundary table and red lines are in
[M1-02-C: Handoff boundary to M1-03](domains/M1-02-community-boundary.md#handoff-boundary-to-m1-03).

## Final architectural principle

Core protects shared invariants; domains own their business truth; integrations
are explicit, authorized and observable. Evolution must preserve the frozen
Core schema, schema ownership, four-layer tenant isolation, single authorization
point, explicit principal model, deferred-boundary honesty and executable
guardrails. The panoramic diagram, red lines and anti-pattern table are in
[M1-02-A: Final architectural principle](domains/M1-02-domain-overview.md#final-architectural-principle).

## Related documents

- [M1-02-A: Domain Overview](domains/M1-02-domain-overview.md)
- [M1-02-B: Core Domain Boundary](domains/M1-02-core-boundary.md)
- [M1-02-C: Community Domain Boundary](domains/M1-02-community-boundary.md)
- [M1-02-D: Domain Ownership and Data Boundary](domains/M1-02-domain-ownership.md)
- [M1-02-E: Context Map and Cross-Domain Interaction](domains/M1-02-context-map.md)
- [M1-02-F: Module Dependency Rules and Enforcement](domains/M1-02-module-dependency-rules.md)
- [M1-02-G: Architecture Decisions](domains/M1-02-architecture-decisions.md)
- [M1-01 Final Audit Report](M1-01-core-implementation-audit.md#17-m1-01-acceptance-decision)
- [M1-03 Domain Model](M1-03-domain-model.md#aggregates-and-invariants)
- [M1-04 Database Design](M1-04-database-design.md#schema-and-logical-mapping)
- [M1-05 Core Integration Contracts](M1-05-core-integration-contracts.md#gateway-overview)
- [M1-06 Authorization Design](M1-06-authorization-design.md#role-permission-matrix)
- [M1-07 Domain Events](M1-07-domain-events.md#event-catalog)
- [M1-10 Architecture Review](M1-10-architecture-review.md#independent-review-sign-off)
- [M1-12 Acceptance Report](M1-12-acceptance-report.md#definition-of-done-summary)
