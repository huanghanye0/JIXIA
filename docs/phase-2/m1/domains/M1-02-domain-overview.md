# M1-02-A: Domain Overview

## Scope and traceability

This document covers `JIXIA-M1-02` section 1 (purpose and principles), section
2 (JIXIA OS domain architecture), section 13 (domain boundary validation) and
section 18 (final architectural principle). It is Deliverable A of the
`JIXIA-M1-02` focused suite and is indexed by the
[M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md).

Baseline: `main @ e24f5f85e16c3c1e9aa1237fb0224a4883ae123207c558c92d6838b7341c12ee`.
M1-01 acceptance decision: `PASS WITH CONDITIONS`
([M1-01 Final Audit Report](../M1-01-core-implementation-audit.md#17-m1-01-acceptance-decision)).
Phase 1 Core has zero P0 security or tenant-isolation findings
(`M1-01-core-implementation-audit.md:225-242`). All architecture decisions in
this suite reuse the accepted ADRs `0001` through `0024`; no new standalone ADR
is added.

## Purpose

The purpose of `JIXIA-M1-02` is to fix the domain boundary of the Community
bounded context before implementation. It separates the shared Core kernel from
business domains, fixes the internal submodules and communication rules, and
records an honest status for every decision and deferred capability. It is a
design and documentation baseline only: it adds no Rust source, migration,
frozen contract, OpenAPI path, JSON Schema, CI job or frontend code.

## Ten boundary questions

This suite answers exactly these ten questions:

1. Which capabilities belong to Core and which belong to a business domain?
2. Where does Community sit in the five-layer JIXIA OS domain architecture?
3. What data, tables and invariants does Community own, and what does it
   delegate to Core?
4. How do Tenant, Organization, Space and Community relate, and how is the
   1:1 Community-to-Space rule enforced?
5. Which internal bounded contexts exist, and how do they map to the six locked
   Rust submodules?
6. Which Core integration gateways exist, how do they reconcile across M1
   documents, and what may cross the boundary?
7. How are authorization, request context, correlation tracing and audit
   enforced across the boundary?
8. Which future domains and experience layers may integrate with Community, and
   under what isolation rules?
9. Which architecture decisions are `Accepted`, `Provisional` or `Deferred`,
   and what empirical evidence supports each status?
10. What is the validation rubric for a new feature, and what is the handoff
    boundary to M1-03?

## Seven architectural principles

Each principle has a concrete implementation anchor in the current repository
or in a locked M1 design contract:

| # | Principle | Precise boundary rule | JIXIA implementation anchor |
|---|---|---|---|
| 1 | Explicit Ownership | Every table, aggregate and invariant has exactly one owning domain and one physical schema; no implicit shared ownership | Three-schema separation `core` / `runtime` / `community` (`contracts/database/v1/core-schema.sql:7`, `docs/phase-2/m1/M1-04-database-design.md:18-42`), ownership matrix in [M1-02-D](M1-02-domain-ownership.md#complete-data-ownership-matrix), ADR 0006, ADR 0018, ADR 0021 |
| 2 | Minimal Core | Core owns only shared identity, tenancy, organization, resource, membership, authorization, event infrastructure, audit and configuration capabilities | 17 frozen `core.*` tables (`contracts/database/v1/core-schema.sql:17-435`) and 5 `runtime.*` tables (`migrations/0002_wave0_runtime_support.sql` through `migrations/0005_wave4_audit_retention.sql`); 9 Core responsibilities in [M1-02-B](M1-02-core-boundary.md#nine-core-responsibilities) |
| 3 | First-Class Community | Community is an independent business bounded context, not a Core extension | `community` schema with 11 planned tables (`docs/phase-2/m1/M1-04-database-design.md:18-42`), `crates/domain-community`, `crates/kernel/src/community/`, `apps/server/src/routes/community/`; ADR 0013, ADR 0023 |
| 4 | Loose Coupling | Domains integrate through declared gateway ports and transactional outbox events; no cross-schema views, shared tables or direct SQL across contexts | Eight port traits declared in `docs/phase-2/m1/M1-05-core-integration-contracts.md:16-83`, outbox in `crates/kernel/src/outbox/repository.rs:68-107` and `crates/kernel/src/outbox/consumer.rs:5-25`, wrapper bans in `deny.toml:5-11`, static guard in `scripts/verify_contracts.py:2710-2915`; ADR 0006, ADR 0011, ADR 0022 |
| 5 | Agent-Native | Agents are first-class principals, never human user aliases and never a separate authorization path; high-risk agent actions require approval | `PrincipalKind` has `human`, `agent` and `service` (`crates/contracts/src/id.rs:96-112`); `PrincipalId` (`crates/contracts/src/id.rs:222-262`); agent approval policy in `crates/domain-authz/src/pdp.rs:64-76` and `crates/kernel/src/pdp.rs:481-497`; ADR 0007, ADR 0016, ADR 0017 |
| 6 | Plugin-Native through Stable Extension Points | v1 implements no plugin runtime; only Events, Capabilities and the Resource Registry are stable extension points, and plugin code may never write tables directly | ADR 0024, `docs/phase-2/m1/gap-analysis/M1-01-integration-gap-analysis.md:319-337`; future plugin runtime requires a superseding ADR |
| 7 | Evolutionary | Boundaries, contracts and deferred capabilities evolve additively with explicit preconditions, versions and owner decisions; unverified future domains are never marked `Accepted` | M2-00 prerequisites P1-P4 (`docs/phase-2/m1/M1-05-core-integration-contracts.md:716-951`), versioned `CommunitySettings` (`docs/phase-2/m1/M1-04-database-design.md:733-758`), decision status discipline in [M1-02-G](M1-02-architecture-decisions.md#decision-overview) |

## JIXIA OS five-layer domain architecture

The domain architecture is a logical topology of five layers. The Core layer
is the shared kernel; Business Domains own domain behavior and data; Runtime
Domains own future execution infrastructure; the Experience Layer composes
user-facing surfaces; Infrastructure owns database, event delivery and storage
substrates.

```mermaid
flowchart TB
    subgraph L5["Layer 5: Experience Layer"]
        EXP_FORUM["Forum experience"]
        EXP_KNOWLEDGE["Knowledge experience"]
        EXP_AI["AI Collaboration experience"]
        EXP_DEV["Developer Community experience"]
    end

    subgraph L4["Layer 4: Runtime Domains"]
        RT_AGENT["Agent Runtime (M6, Deferred)"]
        RT_PLUGIN["Plugin Runtime (Deferred, ADR-0024)"]
        RT_WORKFLOW["Workflow Runtime (Future)"]
        RT_NOTIFY["Standalone Notification Domain (Future)"]
    end

    subgraph L3["Layer 3: Business Domains"]
        DOM_COMMUNITY["Community Domain (M1-M4)"]
        DOM_KNOWLEDGE["Knowledge Domain (Future, Provisional)"]
    end

    subgraph L2["Layer 2: Core Domain"]
        CORE_ID["Identity and Principal"]
        CORE_TENANT["Tenancy"]
        CORE_ORG["Organization and Space"]
        CORE_MEMBER["Membership and Roles"]
        CORE_AUTHZ["Authorization PEP and PDP"]
        CORE_RESOURCE["Resource Registry"]
        CORE_EVENT["Event Infrastructure and Outbox"]
        CORE_AUDIT["Audit"]
        CORE_CONFIG["Configuration"]
    end

    subgraph L1["Layer 1: Infrastructure"]
        INFRA_PG["PostgreSQL 19 (core, runtime, community schemas)"]
        INFRA_OUTBOX["Embedded Tokio Outbox Dispatcher"]
        INFRA_STORAGE["Object Storage (M5, Deferred)"]
        INFRA_RUST["Rust, Axum, SQLx, jiff runtime stack"]
    end

    EXP_FORUM --> DOM_COMMUNITY
    EXP_KNOWLEDGE --> DOM_KNOWLEDGE
    EXP_AI --> RT_AGENT
    EXP_DEV --> DOM_COMMUNITY
    DOM_COMMUNITY --> CORE_AUTHZ
    DOM_COMMUNITY --> CORE_EVENT
    DOM_COMMUNITY --> CORE_RESOURCE
    DOM_COMMUNITY --> CORE_MEMBER
    DOM_KNOWLEDGE -. "read-only events or authorized APIs" .-> DOM_COMMUNITY
    RT_AGENT --> CORE_AUTHZ
    RT_AGENT --> CORE_ID
    RT_WORKFLOW -. "event-driven consumer" .-> CORE_EVENT
    RT_NOTIFY -. "future event-driven delivery" .-> CORE_EVENT
    CORE_AUTHZ --> INFRA_PG
    CORE_EVENT --> INFRA_OUTBOX
    CORE_EVENT --> INFRA_PG
    INFRA_OUTBOX --> INFRA_PG
    INFRA_RUST --> INFRA_PG
    INFRA_STORAGE -. "future attachment payloads" .-> DOM_COMMUNITY
```

### Domain classification

| Layer | Classification | Domains or components | Ownership stage | Boundary rule |
|---|---|---|---|---|
| Core Domain | Shared kernel | Identity and Principal, Tenancy, Organization and Space, Resource Registry, Membership and Roles, Authorization, Event Infrastructure, Audit, Configuration | Phase 1 implemented; frozen 17 `core.*` tables | Only shared cross-domain capabilities; no Community business rules or tables |
| Business Domains | Business bounded contexts | Community (6 internal submodules and 11 planned `community.*` tables); Knowledge (future) | Community designed in M1, implemented in M2-M4; Knowledge deferred | Each domain owns its schema, aggregates, application services and events; no cross-domain table writes |
| Runtime Domains | Execution substrates | Agent Runtime, Plugin Runtime, Workflow Runtime, standalone Notification Domain | Deferred or provisional; no runtime code or tables in Phase 1 or M1 | No runtime domain may bypass Core PEP/PDP, gateway contracts or outbox rules |
| Experience Layer | Presentation and composition | Forum, Knowledge, AI Collaboration and Developer Community experiences | Future M7 (`TanStack Start` + `@ui-sdk/*`) | Experience code calls generated OpenAPI clients only; no business logic, authorization or database access |
| Infrastructure | Platform substrate | PostgreSQL 19, embedded Tokio Outbox Dispatcher, future object storage, Rust/Axum/SQLx/`jiff` stack | Phase 1 implemented; object storage deferred to M5 | Infrastructure enforces RLS, locks, retention and transport; it does not own domain policy |

Logical classification is not deployment splitting. M1 is a single-process
modular monolith: all layers compile into the modular workspace defined by
`Cargo.toml:3-14` and run in one `jixia-server` process (ADR 0001, ADR 0023).
The layers are enforced by crate dependencies, port traits, schema ownership
and static guardrails, not by network boundaries. Runtime Domains and the
Experience Layer are future logical layers with no implementation in M1.

## New-feature ownership decision rubric

Use this six-step rubric before adding a capability, table, route or event:

1. **Classify the capability.** If it is a cross-domain invariant for tenant
   isolation, identity, membership, authorization, resources, audit, outbox or
   configuration, it belongs in Core; if it is business behavior specific to a
   product area, it belongs in a business domain; if it executes future agents,
   plugins or workflows, it belongs to a runtime domain with its own ADR.
2. **Name the single data owner.** Identify the owning domain and physical
   schema for every new state item. A new `core.*` or `community.*` table must
   have one owner in [M1-02-D](M1-02-domain-ownership.md#complete-data-ownership-matrix);
   an unowned or shared table is rejected.
3. **Check the actor model.** Express every actor as `PrincipalId` with
   `PrincipalKind` (`human`, `agent` or `service`). Never add `UserId`, a
   duplicate actor table or a separate agent identity path.
4. **Define authorization, audit and risk.** Register a three-segment
   capability `domain.resource.verb` or reuse an existing Core capability,
   declare resource kind, default risk and denied audit action, and route
   execution through Core PEP/PDP. Denied or approval-gated audit uses the
   dedicated `audit_pool`; allowed writes pair audit and outbox in the same
   transaction. Never rely on UI-side checks.
5. **Choose the interaction and transaction boundary.** Prefer a synchronous
   gateway call in the same `PgTenantTx` when current membership, policy,
   ownership or state is required. Use `core.outbox_events` only after commit
   with a two-segment snake_case `event_type`, `hop_count <= 8` and idempotent
   consumer receipts. Events never replace authorization or act as a data API.
6. **Add enforcement evidence.** Update the contracts, ADR mapping, ownership
   matrix and `scripts/verify_contracts.py` guardrails together; add negative
   regression cases in `scripts/test_verify_contracts.py`; request a new ADR
   only when the boundary, transaction model, schema ownership or deferral
   changes. Without executable evidence the feature is not ready.

## Architecture anti-pattern prevention

| Anti-pattern | Failure symptom | Boundary prevention | Concrete guard mechanism |
|---|---|---|---|
| Core bloat | Community-specific columns, tables or business rules enter `core.*` or Core services | Keep Core to the 9 shared responsibilities and 17 frozen tables; put domain state in the owning domain schema | ADR 0006, ADR 0013, ADR 0018; ownership matrix [M1-02-D](M1-02-domain-ownership.md#complete-data-ownership-matrix); `scripts/verify_contracts.py:19-37` locks 17 core table names and `:500-570` checks `core-schema.sql` |
| Duplicate membership | Community creates its own member or role table duplicating Core membership truth | Delegate membership to `core.space_memberships`; model Community roles as Space-scoped `core.roles` plus `core.principal_role_assignments` | ADR 0015; `docs/phase-2/m1/M1-05-core-integration-contracts.md:256-389`; [M1-02-C](M1-02-community-boundary.md#community-non-responsibilities); ownership matrix |
| Community equals Space | Community is treated as a Space subtype or `core.spaces` gains a `kind` column | Bind one Community to one Space through `community.communities.space_id`, `UNIQUE (tenant_id, space_id)` and a composite `ON DELETE RESTRICT` foreign key; `core.spaces` stays frozen | ADR 0014; `docs/phase-2/m1/M1-04-database-design.md:678-682`; frozen schema guard `scripts/verify_contracts.py:500-570`; cross-org trigger gate in [M1-02-D](M1-02-domain-ownership.md#cross-organization-space-binding) |
| Topic equals all Content | One polymorphic content table or Topic aggregate absorbs posts, comments, attachments and reports | Keep separate Topic, Post, Comment and other aggregates and tables in `community` schema; do not invent a generic content abstraction | ADR 0019, ADR 0020; `docs/phase-2/m1/M1-03-domain-model.md:767-803`; `docs/phase-2/m1/M1-04-database-design.md:674-701`; ownership matrix |
| Agent as plain User | An agent is modeled as a human user or gets a bypass around approval and risk rules | Use `PrincipalId` with `PrincipalKind::Agent`; no `UserId`; high-risk agent actions require Core `RequireApproval` | ADR 0007, ADR 0016, ADR 0017; `crates/contracts/src/id.rs:96-112,222-262`; `crates/domain-authz/src/pdp.rs:64-76`; `crates/kernel/src/pdp.rs:481-497` |
| Plugin direct DB write | Plugin or runtime code writes `core.*` or `community.*` tables directly | No plugin runtime in M1; extension points are Events, Capabilities and Resource Registry only; any future plugin runtime must use gateways and a superseding ADR | ADR 0024; `docs/phase-2/m1/gap-analysis/M1-01-integration-gap-analysis.md:319-337`; wrapper restrictions in `deny.toml:5-11` |
| Experience business logic leak | Frontend or UI computes authorization, owns business rules or accesses the database | Keep all decisions in Core PEP/PDP and business rules in the owning domain; Experience consumes generated OpenAPI clients only | ADR 0017; `docs/phase-2/m1/M1-08-api-contracts.md:19-95`; `scripts/verify_contracts.py:2944-2981` forbids UI frameworks, `any`, `@ts-ignore` and requires Zod `.strict()` |
| Shared Repository | Two contexts share one repository, cross-schema view or direct SQL join | One repository per owning context; cross-context calls use port traits, read contracts or events; no cross-schema view or ad-hoc join | ADR 0006, ADR 0023; `docs/phase-2/m1/M1-05-core-integration-contracts.md:16-83`; `scripts/verify_contracts.py:2710-2915`; `deny.toml:5-11`; negative cases in `scripts/test_verify_contracts.py:850-1008` |

## Final architectural principle

The final principle is: **Core protects shared invariants; domains own their
business truth; integrations are explicit, authorized and observable.**

```mermaid
flowchart LR
    ACTORS["Humans, Agents and Services"] --> HTTP["Axum HTTP API"]
    HTTP --> AUTH["Core Authentication and PEP/PDP"]
    AUTH --> COMMUNITY["Community Domain Application Services"]
    COMMUNITY --> PORTS["Eight Core Gateway Port Traits"]
    COMMUNITY --> DOMAIN["Pure Domain Crate: entities, invariants, state machines"]
    PORTS --> KERNEL["Core Kernel Services"]
    KERNEL --> PG["PostgreSQL 19: core, runtime, community schemas"]
    COMMUNITY --> PG
    KERNEL --> OUTBOX["core.outbox_events + dispatcher"]
    OUTBOX -. "at-least-once events" .-> CONSUMERS["Idempotent consumers: notification, moderation, future domains"]
    EXPERIENCE["Experience Layer (M7 TanStack Start)"] --> HTTP
```

Evolution red lines:

- Never move frozen `core.*` tables, weaken `FORCE ROW LEVEL SECURITY`, remove
  composite foreign keys or add Community business columns to `core`.
- Never add cross-schema views, ad-hoc joins or direct cross-domain table
  writes; all integration crosses declared gateway ports or the outbox.
- Never let an event, projection, cache or UI state authorize a request;
  authorization always executes through Core PEP/PDP with current state.
- Never model an actor as `UserId` or treat an Agent as a human bypass; agents
  and services use `PrincipalId` and the same risk/approval policy.
- Never add a plugin, agent, workflow or Knowledge runtime or table without
  its own approved ADR, migration, guardrails and negative tests.
- Never leak business rules or database access into the Experience Layer;
  frontend code consumes strict generated contracts only.
- Never mark an unverified future domain or the pending `RequestContext` /
  request-level `correlation_id` as implemented; pending items remain
  `Provisional` or `Deferred` until their `M2-00` or milestone evidence lands.
- Never weaken or skip a guardrail to make a boundary exception pass; the
  exception requires an ADR, a guard update and negative regression evidence.

## Related documents

- [M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md)
- [M1-02-B: Core Domain Boundary](M1-02-core-boundary.md#nine-core-responsibilities)
- [M1-02-C: Community Domain Boundary](M1-02-community-boundary.md#community-positioning)
- [M1-02-D: Domain Ownership and Data Boundary](M1-02-domain-ownership.md#complete-data-ownership-matrix)
- [M1-02-E: Context Map and Cross-Domain Interaction](M1-02-context-map.md#future-domains-and-experience-layer-boundaries)
- [M1-02-F: Module Dependency Rules and Enforcement](M1-02-module-dependency-rules.md#dependency-rules)
- [M1-02-G: Architecture Decisions](M1-02-architecture-decisions.md#decision-overview)
- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md#17-m1-01-acceptance-decision)
- [M1-04 Database Design](../M1-04-database-design.md#schema-and-logical-mapping)
- [M1-05 Core Integration Contracts](../M1-05-core-integration-contracts.md#gateway-overview)
