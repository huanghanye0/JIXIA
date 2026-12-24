# M1-02-G: Architecture Decisions

## Scope and traceability

This document covers `JIXIA-M1-02` section 14 (Architecture Decision
Checklist). It is Deliverable G of the `JIXIA-M1-02` focused suite and is
indexed by the [M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md).

Baseline: `main @ e24f5f85e16c3c1e9aa1237fb0224a4883ae123207c558c92d6838b7341c12ee`.
M1-01 verdict: `PASS WITH CONDITIONS`
([M1-01 Final Audit Report](../M1-01-core-implementation-audit.md#17-m1-01-acceptance-decision)).
All decisions below use the accepted ADRs `0001` through `0024`; zero new
standalone ADR files are created by M1-02.

## Decision overview

| ID | Decision topic | Status | Related ADRs |
|---|---|---|---|
| `D-01` | Core Responsibilities Boundary | `Accepted` | `0001`, `0002`, `0006`, `0013` |
| `D-02` | Community Domain Positioning | `Accepted` | `0006`, `0013`, `0023` |
| `D-03` | Community Data Ownership | `Accepted (binary storage GAP-016 Deferred to M5)` | `0002`, `0018`, `0020`, `0021` |
| `D-04` | Principal Usage | `Accepted` | `0007`, `0016` |
| `D-05` | Membership Ownership | `Accepted (with M2-00 P4 precondition)` | `0015` |
| `D-06` | Authorization Ownership | `Accepted (with M2-00 P4 precondition)` | `0003`, `0004`, `0017` |
| `D-07` | Community and Space Relationship | `Accepted (closed from Pending via M1-01 + ADR-0014; with M2-00 P1 cross-org trigger precondition)` | `0008`, `0014` |
| `D-08` | Content Boundary | `Accepted (Forum v1 model) / Deferred (generic Content unification)` | `0018`, `0019` |
| `D-09` | Knowledge Boundary | `Provisional / Deferred` | `0006`, `0022` |
| `D-10` | Notification Boundary | `Provisional (v1 In-App Integration Accepted; Standalone Notification Domain Deferred)` | `0018`, `0022` |
| `D-11` | Plugin Boundary | `Deferred (M1 deferral & isolation Accepted via ADR-0024; Runtime Deferred)` | `0024` |
| `D-12` | Agent Boundary | `Provisional / Deferred (Agent-as-Principal Accepted; Agent Runtime Deferred to M6)` | `0016` |
| `D-13` | Module Communication | `Accepted (with M2-00 P1/P2 preconditions; RequestContext/correlation_id Provisional pending M2-00 P3)` | `0006`, `0011`, `0022`, `0023` |
| `D-14` | Data Access Rules | `Accepted` | `0002`, `0006`, `0018`, `0021`, `0023` |

## Decision cards

### D-01: Core Responsibilities Boundary

- **Decision:** Core owns exactly nine shared responsibilities: identity,
  tenancy, organization, resource registry, membership, authorization, event
  infrastructure, audit and configuration. All business capabilities,
  including Community, stay outside Core; the 17 `core.*` tables remain frozen.
- **Context:** Phase 1 implements a shared authorization-first kernel with 17
  core tables and 5 runtime tables. M1-01 audited 17 modules and found zero P0
  security or tenant-isolation findings, while identifying three M2 entry
  gates and approved prerequisites (`M1-01-core-implementation-audit.md:146-203,225-242,325-351`).
- **Rationale:** A minimal Core prevents duplication of identity, membership,
  authorization, audit and event infrastructure across domains and keeps the
  frozen Phase 1 baseline stable while Community adds business data.
- **Alternatives:** (a) fold Community into Core; (b) split Core into separate
  services immediately; (c) keep a minimal shared kernel and modular-monolith
  boundaries. Option (c) is selected.
- **Consequences:** Any new Core table, capability or responsibility requires
  an ADR, coordinated contract and guardrail change; Community must use Core
  gateways and may not write `core.*` directly.
- **Status:** `Accepted`
- **Empirical Evidence (M1-01):** `M1-01-core-implementation-audit.md:148-179`
  (17-module status: 8 Verified, 1 Implemented, 7 Partial, 1 Not Applicable,
  0 Missing/Inconsistent/Blocked), `:181-203` (verified Core capabilities),
  `:225-242` (zero P0 findings), `contracts/database/v1/core-schema.sql:17-435`
  (17 table definitions) and `:462-579` (all 17 force RLS).
- **Related ADRs:** [ADR 0001](../../../decisions/0001-modular-monolith-and-tech-stack.md),
  [ADR 0002](../../../decisions/0002-multi-tenant-quad-defense-isolation.md),
  [ADR 0006](../../../decisions/0006-bounded-context-enforcement.md),
  [ADR 0013](../../../decisions/0013-community-bounded-context.md).

### D-02: Community Domain Positioning

- **Decision:** Community is an independent business bounded context with its
  own `community` PostgreSQL 19 schema (11 planned tables), pure domain crate
  `crates/domain-community`, kernel adapter module `crates/kernel/src/community/`
  and route module `apps/server/src/routes/community/`. It is not a Core
  extension and not a separate deployable service in M1.
- **Context:** ADR 0013 and ADR 0023 already define Community as an independent
  context inside the modular monolith; M1-04 and M1-05 lock its schema and
  gateway boundary (`M1-04-database-design.md:18-42`,
  `M1-05-core-integration-contracts.md:16-83`).
- **Rationale:** A dedicated schema and pure domain crate prevent accidental
  coupling to Core internals, preserve tenant isolation and make the boundary
  statically enforceable through Cargo and SQLx restrictions.
- **Alternatives:** (a) extend Core tables and services with Community columns;
  (b) deploy Community as a separate service in M1; (c) create a dedicated
  bounded context inside the monolith. Option (c) is selected.
- **Consequences:** Community owns its application services and data; Core
  exposes only gateways and shared types; future extraction, if ever needed,
  starts from this explicit boundary but requires a new ADR.
- **Status:** `Accepted`
- **Empirical Evidence (M1-01):** `M1-10-architecture-review.md:67-80`
  (owner decisions M1-D1 through M1-D6 locked), `M1-04-database-design.md:24-36`
  (logical-to-physical mapping and submodules),
  `M1-05-core-integration-contracts.md:16-83` (eight port traits),
  `M1-01-core-implementation-audit.md:112-144` (five-layer workspace).
- **Related ADRs:** [ADR 0006](../../../decisions/0006-bounded-context-enforcement.md),
  [ADR 0013](../../../decisions/0013-community-bounded-context.md),
  [ADR 0023](../../../decisions/0023-community-modular-monolith-boundary.md).

### D-03: Community Data Ownership

- **Decision:** Community owns the 11 planned tables in the `community`
  schema, including composite tenant keys, fail-closed `FORCE ROW LEVEL
  SECURITY`, `CommunitySettings` constraints, content soft delete and
  append-only moderation actions. Attachment metadata is owned; binary
  attachment storage and tenant-prefixed storage keys are deferred to M5
  (`GAP-016`).
- **Context:** The 17 frozen `core` tables cannot hold Community business rows
  without violating the bounded-context rule. M1-04 provides the complete DDL
  draft and M1-01 confirms the Core schema is already secure and hash-locked.
- **Rationale:** A dedicated schema preserves the frozen Core contract, keeps
  tenant isolation auditable in one place and permits independent Community
  evolution while retaining shared composite-key rules.
- **Alternatives:** (a) store Community rows in `core`; (b) store them in
  `public` or a shared schema; (c) create a dedicated `community` schema with
  the same four-layer isolation. Option (c) is selected.
- **Consequences:** M2 must create migration `0006_community_schema.sql`, add
  RLS verification for all 11 tables and update the migration registry; M5 must
  add the storage adapter and key policy under a new ADR (`GAP-016`).
- **Status:** `Accepted (binary storage GAP-016 Deferred to M5)`
- **Empirical Evidence (M1-01):** `M1-04-database-design.md:18-42,55-671`
  (schema and 11 tables), `:674-701` (constraints and indexes), `:733-758`
  (`CommunitySettings` constraints and evolution), `:782-842` (four-layer
  isolation and grants); `M1-01-core-implementation-audit.md:168-169,216`
  (audit/database status and attachment gap); `gap-analysis/M1-01-integration-gap-analysis.md:359-377`
  (`GAP-016`).
- **Related ADRs:** [ADR 0002](../../../decisions/0002-multi-tenant-quad-defense-isolation.md),
  [ADR 0018](../../../decisions/0018-community-owned-business-data-schema.md),
  [ADR 0020](../../../decisions/0020-bounded-community-settings-model.md),
  [ADR 0021](../../../decisions/0021-postgresql-composite-ownership-constraints.md).

### D-04: Principal Usage

- **Decision:** `PrincipalId` with `PrincipalKind` (`human`, `agent`, `service`)
  is the only actor identity across Core and Community. `UserId` is forbidden in
  types, SQL, DTOs, events and documentation; actor columns use composite
  `(tenant_id, principal_id)` keys.
- **Context:** Phase 1 already implements a unified typed principal model with
  three kinds and separate credentials; M1-01 verified that no `User` or
  `UserId` exists in the audited code.
- **Rationale:** One actor identity avoids parallel identity tables, lets
  agents and services participate through the same authorization path and
  prevents a human-only assumption from leaking into Community schemas.
- **Alternatives:** (a) keep a legacy `UserId` alongside `PrincipalId`;
  (b) introduce separate User, Agent and Service identity tables; (c) use
  `PrincipalId` everywhere. Option (c) is selected.
- **Consequences:** Every Community actor column and event references
  `PrincipalId`; adding a new principal kind or actor model requires an ADR and
  contract extension.
- **Status:** `Accepted`
- **Empirical Evidence (M1-01):** `crates/contracts/src/id.rs:96-112,222-262`
  (`PrincipalKind` and `PrincipalId`), `contracts/database/v1/core-schema.sql:29-48`
  (`core.principals`), `M1-01-core-implementation-audit.md:160` (identity
  module verified), `gap-analysis/M1-01-integration-gap-analysis.md:54-72`
  (`GAP-001` Resolved).
- **Related ADRs:** [ADR 0007](../../../decisions/0007-typed-prefixed-uuidv7-and-resource-ref.md),
  [ADR 0016](../../../decisions/0016-principal-as-unified-community-actor.md).

### D-05: Membership Ownership

- **Decision:** Membership truth is delegated to Core. Organization membership
  stays in `core.organization_memberships`; Space membership stays in
  `core.space_memberships`; Community's four roles are Space-scoped
  `core.roles` plus `core.principal_role_assignments`. Community creates no
  member or role table. The assignment `DELETE` grant and active-membership
  RBAC join are M2-00 P4 preconditions.
- **Context:** `core.space_memberships` deliberately has no role column, while
  Community needs owner/admin/moderator/member roles. M1-01 found that
  `jixia_app` cannot delete `core.principal_role_assignments` and the PDP
  Space-scope RBAC query does not require an active membership row (`GAP-005`).
- **Rationale:** Keeping membership in Core preserves one membership truth and
  one revocation model; Space-scoped roles reuse the existing RBAC tables and
  avoid a second authorization state.
- **Alternatives:** (a) add a role column to frozen `core.space_memberships`;
  (b) create Community-owned membership and role tables; (c) delegate to Core
  membership plus Space-scoped roles. Option (c) is selected.
- **Consequences:** Before Community member management lands, M2-00 P4 must
  grant `DELETE` on `core.principal_role_assignments` to `jixia_app` and make
  Space-scope RBAC require `core.space_memberships.status = 'active'`.
- **Status:** `Accepted (with M2-00 P4 precondition)`
- **Empirical Evidence (M1-01):** `contracts/database/v1/core-schema.sql:101-122,148-170,213-302`
  (membership and role tables), `crates/kernel/src/pdp.rs:250-284` (explicit
  Space RBAC query), `gap-analysis/M1-01-integration-gap-analysis.md:134-152`
  (`GAP-005`), `M1-05-core-integration-contracts.md:871-951` (P4 draft),
  `M1-10-architecture-review.md:87,91` (risk R-07).
- **Related ADRs:** [ADR 0015](../../../decisions/0015-community-delegates-membership-to-core.md).

### D-06: Authorization Ownership

- **Decision:** Core PEP/PDP is the only authorization enforcement point.
  Community defines 25 three-segment `community.<resource>.<verb>` capabilities
  registered in the Core capability catalog, uses three-state
  `Allow`/`Deny`/`RequireApproval` decisions with explicit-deny precedence, and
  sends denied/approval governance audit through the dedicated `audit_pool`.
  Capability registration and role bindings are M2-00 P4 preconditions.
- **Context:** Phase 1 has one PEP/PDP, delegation and agent approval rules,
  and a frozen `core.permissions`/`core.role_permissions` model. M1-01 found
  zero Phase 1 P0 authorization defects but no Community capabilities are
  registered (`GAP-006`); nine of ten gateways are concrete functions.
- **Rationale:** One authorization point prevents policy fragmentation, keeps
  denial audit consistent and ensures UI or domain code cannot grant access.
- **Alternatives:** (a) authorize inside Community submodules; (b) rely on
  UI-side checks; (c) use Core PEP/PDP with registered Community capabilities
  and two-stage trimming. Option (c) is selected.
- **Consequences:** M2-00 P4 must register all 25 capabilities, bind them to
  the four `community_*` roles, add `community.profile.read` to the public
  Space read set and scope `community.notification.read` to the recipient.
- **Status:** `Accepted (with M2-00 P4 precondition)`
- **Empirical Evidence (M1-01):** `crates/kernel/src/pdp.rs:534-560,584-614`
  (single PEP and decision handling), `crates/contracts/src/authz.rs:115-161`
  (three-state evaluation), `crates/kernel/src/audit.rs:100-140` (`audit_pool`
  governance sink), `M1-06-authorization-design.md:16-76` (25 capabilities),
  `gap-analysis/M1-01-integration-gap-analysis.md:154-172` (`GAP-006`).
- **Related ADRs:** [ADR 0003](../../../decisions/0003-hybrid-authorization-and-two-stage-security-trimming.md),
  [ADR 0004](../../../decisions/0004-bidirectional-audit-channels-and-dedicated-audit-pool.md),
  [ADR 0017](../../../decisions/0017-core-authorization-single-enforcement-point.md).

### D-07: Community and Space Relationship

- **Decision:** v1 locks a strict 1:1 Community-to-Space binding through
  `community.communities.space_id`, `UNIQUE (tenant_id, space_id)` and a
  composite `ON DELETE RESTRICT` foreign key to `core.spaces`. There is no
  mapping table and `core.spaces` is not modified. Cross-organization binding
  is enforced by the `communities_space_organization_check` trigger under
  `GAP-004` / `M2-00 P1`.
- **Context:** The owner decision M1-D1 Option A and ADR 0014 already chose the
  one-to-one mapping. `core.spaces` has no `kind` column and no
  `UNIQUE (tenant_id, organization_id, id)`; M1-01 confirms frozen Core tables
  must not change to prove the cross-organization case with a pure foreign key.
- **Rationale:** One Community per Space gives one membership truth, one
  visibility source and atomic creation while keeping Space and Community
  lifecycles separate and `core.spaces` unchanged.
- **Alternatives:** Option A strict 1:1; Option B mapping table or many
  Communities per Space; Option C Community as a Space subtype in `core.spaces`.
  Option A is selected; full comparison is in
  [M1-02-C](M1-02-community-boundary.md#organization-community-and-space-boundary).
- **Consequences:** Multi-Community Spaces are rejected in v1 and require a new
  ADR and mapping model; the cross-org trigger must merge with M2-00 P1 before
  Community creation is enabled.
- **Status:** `Accepted (closed from Pending via M1-01 + ADR-0014; with M2-00 P1 cross-org trigger precondition)`
- **Empirical Evidence (M1-01):** `contracts/database/v1/core-schema.sql:50-78,124-140,136-139`
  (organization, Space and missing unique key), `M1-04-database-design.md:678-682,696`
  (binding constraints and trigger), `M1-10-architecture-review.md:74`
  (M1-D1 Option A locked), `M1-01-core-implementation-audit.md:447-451`
  (integration baseline), `gap-analysis/M1-01-integration-gap-analysis.md:114-132`
  (`GAP-004`).
- **Related ADRs:** [ADR 0008](../../../decisions/0008-personal-organization-and-public-space-boundaries.md),
  [ADR 0014](../../../decisions/0014-community-space-one-to-one-mapping.md).

### D-08: Content Boundary

- **Decision:** v1 adopts the Forum model: `Category`, `Topic`, `Post` and
  `Comment` are separate aggregates in the `community` schema owned by `forum`,
  with separate tables and state machines. Topic plus initial Post uses the
  authoritative three-step same-transaction deferred-constraint protocol.
  Generic Content unification is deferred.
- **Context:** M1-03 and M1-04 lock independent Topic, Post and Comment
  aggregates with a three-step Topic creation protocol and one-level comments.
  M1-01 found no existing generic Content abstraction; the Forum is the first
  Community Experience.
- **Rationale:** Separate aggregates match distinct ownership, moderation,
  event and state-machine rules and avoid a premature polymorphic content
  table that would blur boundaries and complicate authorization.
- **Alternatives:** (a) generic polymorphic Content aggregate and table;
  (b) Topic-only model where Topic is all content; (c) separate Forum
  aggregates. Option (c) is selected; generic unification remains deferred.
- **Consequences:** Future content types require their own aggregate, table,
  capability and event or a new unification ADR; M1-02 must not rewrite
  M1-03's entity, state-machine or deferred-constraint details.
- **Status:** `Accepted (Forum v1 model) / Deferred (generic Content unification)`
- **Empirical Evidence (M1-01):** `M1-03-domain-model.md:112-635` (12 entities
  and value objects), `:636-766` (six state machines), `:767-803` (Topic and
  initial Post protocol), `:804-859` (ERD); `M1-04-database-design.md:163-465`
  (four Forum tables), `:674-701` (constraints); `M1-01-core-implementation-audit.md:156-174`
  (no generic Content module).
- **Related ADRs:** [ADR 0018](../../../decisions/0018-community-owned-business-data-schema.md),
  [ADR 0019](../../../decisions/0019-separate-topic-post-comment-aggregates.md).

### D-09: Knowledge Boundary

- **Decision:** A future Knowledge Domain is a downstream read-only or
  event-driven consumer of Community with zero bidirectional dependency.
  Community never reads Knowledge tables or waits on Knowledge indexing. No
  Knowledge table, code or runtime exists in Phase 1 or M1; detailed
  retrieval, embedding, storage and redaction rules require a future ADR.
- **Context:** The Phase 1 17-module audit covers no Knowledge module; the
  frozen `core` schema and planned `community` schema contain no Knowledge
  table. Community already emits committed outbox events that a future
  Knowledge consumer could read after authorization.
- **Rationale:** Boundary isolation prevents an unverified future domain from
  becoming a dependency of Community and preserves the rule that events and
  cross-domain reads never replace authorization.
- **Alternatives:** (a) add Knowledge tables or a synchronous Knowledge
  dependency now; (b) keep Knowledge as a deferred downstream consumer with
  its own authorization and future ADR. Option (b) is selected.
- **Consequences:** `D-09` remains `Provisional / Deferred`; Knowledge must
  re-authorize data access and redact content on consumption; any schema or
  retrieval contract requires an ADR and its own evidence.
- **Status:** `Provisional / Deferred`
- **Empirical Evidence (M1-01):** `M1-01-core-implementation-audit.md:156-174`
  (17 audited modules, no Knowledge module), `M1-04-database-design.md:18-42`
  (11 Community tables, no Knowledge table), `M1-07-domain-events.md:17-55,196-211`
  (committed events and authorization prohibition), `M1-01-core-implementation-audit.md:142-144`
  (no additional runtime in Phase 1).
- **Related ADRs:** [ADR 0006](../../../decisions/0006-bounded-context-enforcement.md),
  [ADR 0022](../../../decisions/0022-community-events-via-core-outbox.md).

### D-10: Notification Boundary

- **Decision:** v1 provides only `community.notifications`, an in-app,
  recipient-scoped event projection owned by the Community `notification`
  submodule. No multi-channel delivery base, push/webhook transport or
  cross-domain notification service exists in v1. A standalone Notification
  Domain is deferred until multi-domain or multi-channel delivery is needed.
- **Context:** M1-04 defines `community.notifications` with recipient read
  state, and M1-07 defines `notification.created` as one of 15 strict events.
  The Phase 1 audit found no notification runtime or multi-channel subsystem.
- **Rationale:** A lightweight in-app projection satisfies v1 Community needs
  without building a delivery platform; the boundary remains evolvable because
  Community events are already the integration contract.
- **Alternatives:** (a) build a multi-channel Notification Domain in v1;
  (b) omit notifications entirely; (c) keep a Community-owned in-app projection
  and defer the standalone domain. Option (c) is selected.
- **Consequences:** Recipient scoping is mandatory
  (`community.notification.read`); future multi-channel delivery requires a
  separate Notification Domain, schema, delivery workers, preferences and ADR.
- **Status:** `Provisional (v1 In-App Integration Accepted; Standalone Notification Domain Deferred)`
- **Empirical Evidence (M1-01):** `M1-04-database-design.md:645-671`
  (`community.notifications` DDL), `M1-07-domain-events.md:41,125-161`
  (`notification.created` and idempotent consumption),
  `M1-01-core-implementation-audit.md:156-174` (no notification module in the
  Phase 1 audit).
- **Related ADRs:** [ADR 0018](../../../decisions/0018-community-owned-business-data-schema.md),
  [ADR 0022](../../../decisions/0022-community-events-via-core-outbox.md).

### D-11: Plugin Boundary

- **Decision:** Plugin runtime is deferred for Community M1 by ADR 0024. No
  plugin manifest, hook dispatcher, Wasmtime or dynamic-library runtime and no
  plugin table exist. The only stable extension points are Events, Capabilities
  and the Resource Registry. Any future plugin runtime requires a superseding
  ADR and may never write tables directly.
- **Context:** M1-01 found zero plugin code in `crates/` and `apps/`, no
  database object and no runtime dependency; `GAP-014` records the deliberate
  deferral.
- **Rationale:** Deferring plugin execution avoids an unverified security
  boundary and keeps the v1 attack surface to Core and Community code while
  preserving the extension vocabulary needed by later milestones.
- **Alternatives:** (a) add plugin manifests, hooks and sandbox now;
  (b) embed a plugin runtime inside `jixia-server`; (c) defer all plugin
  runtime and reserve stable extension points. Option (c) is selected.
- **Consequences:** No plugin code or table may be added before a superseding
  ADR; future plugins must act through explicit principals, capabilities and
  gateways, and untrusted plugin output cannot mutate policies or ownership.
- **Status:** `Deferred (M1 deferral & isolation Accepted via ADR-0024; Runtime Deferred)`
- **Empirical Evidence (M1-01):** `M1-01-core-implementation-audit.md:142-144,173`
  (no plugin runtime and Plugin Foundation `Not Applicable`),
  `gap-analysis/M1-01-integration-gap-analysis.md:319-337` (`GAP-014`),
  `M1-01-core-implementation-audit.md:156-174` (17-module status).
- **Related ADRs:** [ADR 0024](../../../decisions/0024-defer-plugin-runtime-in-community-m1.md).

### D-12: Agent Boundary

- **Decision:** Agents are first-class principals: `PrincipalKind::Agent` with
  `PrincipalId`, authenticated and authorized through the same Core PEP/PDP and
  subject to high-risk `RequireApproval`. The Agent Runtime (run persistence,
  scheduling, tool execution, prompts and LLM clients) is deferred to M6 and
  requires a new ADR; `GAP-015` records the missing persistence and runtime.
- **Context:** Phase 1 implements the principal kind, pure `AgentRun` contract
  and state machine, agent high-risk approval synthesis and the approval
  workflow, but no `agent_runs` table and no runtime (`M1-01-core-implementation-audit.md:174,215`).
- **Rationale:** Treating agents as principals avoids a second identity and
  authorization stack; deferring the runtime avoids an unproven execution and
  persistence boundary inside M1/M2.
- **Alternatives:** (a) model agents as human users; (b) create a separate
  agent identity and authorization path; (c) use `PrincipalId` with
  `PrincipalKind::Agent` and defer the runtime. Option (c) is selected.
- **Consequences:** Community and Core must never special-case a plain user
  path for agents; high-risk agent actions require approval; M6 must add run
  persistence, runtime boundaries and a new ADR with negative tests.
- **Status:** `Provisional / Deferred (Agent-as-Principal Accepted; Agent Runtime Deferred to M6)`
- **Empirical Evidence (M1-01):** `crates/contracts/src/id.rs:96-112,222-262`
  (principal kinds and id), `crates/domain-authz/src/pdp.rs:64-76` (agent
  high-risk approval rule), `crates/kernel/src/pdp.rs:481-497` (policy
  synthesis), `M1-01-core-implementation-audit.md:174,215` (Agent Foundation
  partial and missing persistence), `gap-analysis/M1-01-integration-gap-analysis.md:339-357`
  (`GAP-015`).
- **Related ADRs:** [ADR 0016](../../../decisions/0016-principal-as-unified-community-actor.md).

### D-13: Module Communication

- **Decision:** Community–Core and Community–future-domain communication uses
  eight published port traits in the same `PgTenantTx` for synchronous needs,
  and `core.outbox_events` with strict two-segment events and idempotent
  consumer receipts for asynchronous needs. No cross-schema view, direct table
  write or bidirectional dependency is allowed. The unified `RequestContext`
  and request-scoped `correlation_id` remain provisional pending M2-00 P3.
- **Context:** The workspace already uses a strict layered Cargo DAG, port
  traits are drafted in M1-05, outbox dispatch and receipts exist in Phase 1,
  but nine of ten logical gateways are still concrete functions and
  `Problem.trace_id` is hardcoded `None` (`apps/server/src/problem.rs:171`).
- **Rationale:** In-process gateway calls preserve atomicity and current-state
  authorization; outbox events isolate non-blocking side effects without
  turning them into authorization. A single correlation identifier is required
  for traceability but is not yet implemented.
- **Alternatives:** (a) separate services with RPC; (b) cross-schema views or
  direct table reads; (c) event-driven authorization; (d) modular monolith with
  port traits, shared transaction and outbox. Option (d) is selected.
- **Consequences:** M2-00 P1 publishes traits and helpers; M2-00 P2 extends
  closed contract enums before any Community event is emitted; M2-00 P3 adds
  the request-scoped correlation identifier and `RequestContext` boundary
  evidence before endpoints are exposed.
- **Status:** `Accepted (with M2-00 P1/P2 preconditions; RequestContext/correlation_id Provisional pending M2-00 P3)`
- **Empirical Evidence (M1-01):** `M1-01-core-implementation-audit.md:139-140,197-198`
  (outbox capability), `M1-05-core-integration-contracts.md:16-83,628-715,716-951`
  (traits, transaction boundary and prerequisites),
  `crates/kernel/src/tenant_tx.rs:108-150`, `crates/kernel/src/outbox/repository.rs:68-107`,
  `crates/kernel/src/outbox/consumer.rs:5-25`, `apps/server/src/problem.rs:171`,
  `gap-analysis/M1-01-integration-gap-analysis.md:174-212,254-277`
  (`GAP-007`, `GAP-008`, `GAP-011`).
- **Related ADRs:** [ADR 0006](../../../decisions/0006-bounded-context-enforcement.md),
  [ADR 0011](../../../decisions/0011-outbox-dispatch-and-retention.md),
  [ADR 0022](../../../decisions/0022-community-events-via-core-outbox.md),
  [ADR 0023](../../../decisions/0023-community-modular-monolith-boundary.md).

### D-14: Data Access Rules

- **Decision:** Every domain writes only its owned tables; cross-domain reads
  and writes pass gateways, public query APIs or event projections. PostgreSQL
  19 enforces three-schema separation, four-layer tenant isolation, composite
  foreign keys, global L0 -> L1 -> L2 lock order with `FOR NO KEY UPDATE`, and
  least-privilege `jixia_app` grants. Foreign keys never replace domain
  boundaries.
- **Context:** M1-01 verified the database schema, RLS and lock behavior with
  zero Phase 1 P0 findings; M1-04 designs the Community schema and grants;
  M1-02-D records the ownership matrix.
- **Rationale:** Owner-only writes and explicit interfaces keep authorization
  and invariants inside the owning module while composite keys and RLS protect
  against accidental cross-tenant access.
- **Alternatives:** (a) shared tables or shared repository; (b) cross-schema
  views for integration; (c) owner-only tables with gateway/query/event
  interfaces. Option (c) is selected.
- **Consequences:** Cross-domain mutations require gateway helpers; schema
  changes require migrations, RLS verification and guard updates;
  `jixia_app` grants stay minimal, with the M2-00 P4 assignment `DELETE` grant
  tracked as an explicit exit criterion.
- **Status:** `Accepted`
- **Empirical Evidence (M1-01):** `contracts/database/v1/core-schema.sql:462-579`
  (all Core tables force RLS; grants at `:437-459`),
  `M1-04-database-design.md:18-42,674-701,782-920` (Community schema,
  constraints, isolation, locks and verification plan),
  `Cargo.toml:50-52` and `deny.toml:5-11` (crate and dependency boundaries),
  `scripts/verify_contracts.py:2710-2915` (static Rust boundary checks),
  `crates/kernel/src/locks.rs:25-93` (L0/L1 lock primitives),
  `M1-01-core-implementation-audit.md:169` (database module verified).
- **Related ADRs:** [ADR 0002](../../../decisions/0002-multi-tenant-quad-defense-isolation.md),
  [ADR 0006](../../../decisions/0006-bounded-context-enforcement.md),
  [ADR 0018](../../../decisions/0018-community-owned-business-data-schema.md),
  [ADR 0021](../../../decisions/0021-postgresql-composite-ownership-constraints.md),
  [ADR 0023](../../../decisions/0023-community-modular-monolith-boundary.md).

## ADR strategy statement

M1-02 adds **zero new standalone ADR files**. All 14 boundary decisions are
covered by the 24 accepted ADRs `0001` through `0024` already present under
`docs/decisions/` and indexed in
[docs/decisions/README.md](../../../decisions/README.md). Reusing the existing
ADR set avoids duplicate or conflicting decisions, preserves the Phase 0/1/2
decision history and keeps `scripts/verify_contracts.py`'s `ADR_FILES` lock at
24 entries unchanged. A new ADR is required only when a future change alters a
locked boundary: binary attachment storage and key policy (`GAP-016`, M5),
Agent Runtime persistence and execution (`GAP-015`, M6), standalone
multi-channel Notification Domain, Plugin Runtime superseding ADR 0024,
Knowledge Domain, Workflow Runtime, generic Content unification, or any change
to Core table ownership or the Community–Space relationship.

### ADR-0001 to ADR-0024 mapping index

| ADR | Title | Status | M1-02 decisions supported |
|---|---|---|---|
| [0001](../../../decisions/0001-modular-monolith-and-tech-stack.md) | Modular Monolith and Tech Stack | Accepted | `D-01` |
| [0002](../../../decisions/0002-multi-tenant-quad-defense-isolation.md) | Multi-Tenant Quad Defense Isolation | Accepted | `D-01`, `D-03`, `D-14` |
| [0003](../../../decisions/0003-hybrid-authorization-and-two-stage-security-trimming.md) | Hybrid Authorization and Two-Stage Security Trimming | Accepted | `D-06` |
| [0004](../../../decisions/0004-bidirectional-audit-channels-and-dedicated-audit-pool.md) | Bidirectional Audit Channels and Dedicated Audit Pool | Accepted | `D-06` |
| [0005](../../../decisions/0005-openapi-contract-first-and-cross-engine-parity.md) | OpenAPI Contract-First and Cross-Engine Parity | Accepted | Contract and schema baseline for M1-02 |
| [0006](../../../decisions/0006-bounded-context-enforcement.md) | Bounded Context Enforcement | Accepted | `D-01`, `D-02`, `D-09`, `D-13`, `D-14` |
| [0007](../../../decisions/0007-typed-prefixed-uuidv7-and-resource-ref.md) | Typed Prefixed UUIDv7 and ResourceRef | Accepted | `D-04` |
| [0008](../../../decisions/0008-personal-organization-and-public-space-boundaries.md) | Personal Organization and Public Space Boundaries | Accepted | `D-07` |
| [0009](../../../decisions/0009-archival-retention-and-audit-redaction.md) | Archival, Retention and Audit Redaction | Accepted | Audit and redaction baseline for M1-02 |
| [0010](../../../decisions/0010-self-hosted-bootstrap-and-pre-auth-boundary.md) | Self-Hosted Bootstrap and Pre-Auth Boundary | Accepted | Configuration and bootstrap baseline |
| [0011](../../../decisions/0011-outbox-dispatch-and-retention.md) | Transactional Outbox Dispatch and Retention | Accepted | `D-13` |
| [0012](../../../decisions/0012-audit-retention-and-phase1-hardening.md) | Privileged Audit Retention and Phase 1 Hardening | Accepted | Audit retention baseline |
| [0013](../../../decisions/0013-community-bounded-context.md) | Community Bounded Context | Accepted | `D-01`, `D-02` |
| [0014](../../../decisions/0014-community-space-one-to-one-mapping.md) | Community to Space One-to-One Mapping | Accepted | `D-07` |
| [0015](../../../decisions/0015-community-delegates-membership-to-core.md) | Community Delegates Membership to Core | Accepted | `D-05` |
| [0016](../../../decisions/0016-principal-as-unified-community-actor.md) | Principal as the Unified Community Actor | Accepted | `D-04`, `D-12` |
| [0017](../../../decisions/0017-core-authorization-single-enforcement-point.md) | Core Authorization as the Single Enforcement Point | Accepted | `D-06` |
| [0018](../../../decisions/0018-community-owned-business-data-schema.md) | Community-Owned Business Data Schema | Accepted | `D-03`, `D-08`, `D-10`, `D-14` |
| [0019](../../../decisions/0019-separate-topic-post-comment-aggregates.md) | Separate Topic, Post and Comment Aggregates | Accepted | `D-08` |
| [0020](../../../decisions/0020-bounded-community-settings-model.md) | Bounded Community Settings Model | Accepted | `D-03` |
| [0021](../../../decisions/0021-postgresql-composite-ownership-constraints.md) | PostgreSQL Composite Ownership Constraints | Accepted | `D-03`, `D-14` |
| [0022](../../../decisions/0022-community-events-via-core-outbox.md) | Community Events via Core Outbox | Accepted | `D-09`, `D-10`, `D-13` |
| [0023](../../../decisions/0023-community-modular-monolith-boundary.md) | Community Modular Monolith Boundary | Accepted | `D-02`, `D-13`, `D-14` |
| [0024](../../../decisions/0024-defer-plugin-runtime-in-community-m1.md) | Defer Plugin Runtime in Community M1 | Accepted | `D-11` |

## Open items and M2-00 exit criteria registry

| Item | Gap and owner | Exit criteria | Blocking scope |
|---|---|---|---|
| `M2-00 P1` | `GAP-004`, `GAP-011` | Extract `space_service`, `resource_service`, `membership_service` and `rbac_service` `*_in_tx` helpers accepting `&mut PgTenantTx<'_>`; publish all eight port traits with one contract test each; add the `community.communities` cross-organization Space binding trigger; keep `PgTenantTx::executor` `pub(crate)` and `deny.toml` wrappers unchanged | Blocks every Community writer, including Create Community and owner transfer |
| `M2-00 P2` | `GAP-007` | Extend closed `EntityType` (+11), `EventOperation` (+4), `AnyEntityId` (+11 prefixes) and `CursorEntity` (+11 tags); keep `event_type` two-segment snake_case; regenerate JSON Schema/Zod/OpenAPI with zero-drift differential | Blocks any Community event emission or Community list cursor |
| `M2-00 P3` | `GAP-008` | Generate one server-side UUIDv7 `correlation_id` per request in middleware; add it to `AuthenticatedSession`, populate `Problem.trace_id`, and propagate to `core.audit_logs` and `core.outbox_events` for allow, deny and approval paths; never accept a client header | Blocks Community endpoint exposure and closes the provisional part of `D-13`; `RequestContext` evidence must be recorded |
| `M2-00 P4` | `GAP-005`, `GAP-006` | Grant `DELETE` on `core.principal_role_assignments` to `jixia_app` and assert it in `verify-rls.sql`; make Space-scope RBAC require active membership; register all 25 Community capabilities and bind the four `community_*` roles; add `community.profile.read` to the public Space read set and recipient-scope `community.notification.read` | Blocks Community membership management, capability checks and owner transfer |
| `GAP-009` | Audit projection for non-`resource` kinds; P2 deferred | Document the frozen projection limitation and read typed identifiers from Community read models; no `core.audit_logs` schema change in M1/M2 | Non-blocking; M2 read model or later |
| `GAP-010` | Migration registration for `0006_community_schema.sql`; P2 | Register the Community migration in the explicit migrator and extend RLS/mutation verification and baseline differential in the M2 schema PR | Non-blocking for design; required with the Community schema implementation |
| `GAP-012` | Guardrail suite runtime; P2 | Preserve or increase negative coverage and reduce suite wall time in a dedicated tooling change; never skip or merge negative cases | Non-blocking; tooling follow-up |
| `GAP-015` | Agent Runtime persistence and runtime; P2 deferred | Add `agent_runs` persistence, runtime boundary, scheduling/tool execution and a new ADR; verify run survives restart and every transition is audited | Non-blocking; M6 |
| `GAP-016` | Attachment storage and permission integration; P2 deferred | Add storage adapter, tenant-prefixed key policy, permission integration and a new ADR; prove a tenant-A principal cannot obtain a tenant-B object | Non-blocking; M5 |
| Resolved | `GAP-001`, `GAP-002`, `GAP-003`, `GAP-013`, `GAP-014`, `GAP-017` | No action required for M2; retain frozen decisions (identity, tenant isolation, omitted organization configuration, typed configuration, ADR 0024 plugin deferral and guardrail maintenance) | Closed |
| Independent review | `M1-10` review sign-off area | Cross-model reviewer records verdict and revision items against the frozen commit SHA; owner sign-off follows | Remains `Pending independent review`; M1-02 does not claim approval |

All M2-00 groups are a conjunction, not an optional list: P1 and P4 precede any
Community writer, P2 precedes any Community event, and P3 precedes Community
endpoint exposure (`M1-01-remediation-plan.md:17-39`,
`M1-05-core-integration-contracts.md:716-951`). The `M1-10` independent review
status remains `Pending independent review`
(`M1-10-architecture-review.md:119-144`).

## Related documents

- [M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md)
- [M1-02-A: Domain Overview](M1-02-domain-overview.md#seven-architectural-principles)
- [M1-02-B: Core Domain Boundary](M1-02-core-boundary.md#nine-core-responsibilities)
- [M1-02-C: Community Domain Boundary](M1-02-community-boundary.md#community-positioning)
- [M1-02-D: Domain Ownership and Data Boundary](M1-02-domain-ownership.md#complete-data-ownership-matrix)
- [M1-02-E: Context Map and Cross-Domain Interaction](M1-02-context-map.md#three-way-gateway-reconciliation)
- [M1-02-F: Module Dependency Rules and Enforcement](M1-02-module-dependency-rules.md#enforcement-and-test-requirements)
- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md#m2-00-core-prerequisites)
- [M1-10 Architecture Review](../M1-10-architecture-review.md#independent-review-sign-off)
- [ADR index](../../../decisions/README.md)
