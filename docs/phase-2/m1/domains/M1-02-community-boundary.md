# M1-02-C: Community Domain Boundary

## Scope and traceability

This document covers `JIXIA-M1-02` section 4 (Community Domain Boundary),
section 6 (Organization, Community and Space Boundary), section 7 (Internal
Community Bounded Contexts) and section 17 (Handoff Boundary to M1-03). It is
Deliverable C of the `JIXIA-M1-02` focused suite and is indexed by the
[M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md).

Baseline: `main @ e24f5f85e16c3c1e9aa1237fb0224a4883ae123207c558c92d6838b7341c12ee`.
The Community bounded context is defined by ADR 0013, ADR 0018 and ADR 0023,
and its nested rules by ADR 0014, ADR 0015, ADR 0019, ADR 0020, ADR 0021,
ADR 0022 and ADR 0024. M1-03 (domain model, aggregates and ERD) is an existing
merged baseline and is not rewritten by this document.

## Community positioning

Community is an independent business bounded context inside the JIXIA modular
monolith. It occupies the Business Domains layer of the five-layer topology in
[M1-02-A](M1-02-domain-overview.md#jixia-os-five-layer-domain-architecture).
Its physical and code ownership is:

- PostgreSQL 19 schema `community` with 11 planned tables, designed in
  `docs/phase-2/m1/M1-04-database-design.md:18-42` and `:55-671`; the schema is
  created by the future `migrations/0006_community_schema.sql` in M2, not by M1.
- Pure domain crate `crates/domain-community`, planned to depend only on
  `jixia-contracts`, `jixia-kernel-boundary` and `thiserror`
  (`docs/phase-2/m1/M1-05-core-integration-contracts.md:16-83`,
  `docs/decisions/0023-community-modular-monolith-boundary.md`).
- SQLx adapter and orchestration module `crates/kernel/src/community/`; the
  only crate allowed to depend on `sqlx` and `jiff-sqlx` remains `crates/kernel`
  (`deny.toml:5-11`).
- Axum route module `apps/server/src/routes/community/`; `apps/server` must not
  reference `jixia_kernel::sqlx` (`scripts/verify_contracts.py:2710-2714`).

Community is not a Core subsystem, not a Space subtype and not a separate
deployable service in M1. It has 25 three-segment capabilities
(`docs/phase-2/m1/M1-06-authorization-design.md:16-76`), 15 two-segment
outbox events (`docs/phase-2/m1/M1-07-domain-events.md:17-55`) and 8 resource
kinds (`docs/phase-2/m1/M1-06-authorization-design.md:78-111`). Every
Community write is authorized by Core PEP/PDP, executes inside one
`PgTenantTx`, and registers its resource and audit/outbox pair through Core
gateways.

## Six core capabilities

| # | Capability | Owned state and submodule | Boundary notes | Evidence |
|---|---|---|---|---|
| 1 | Community management and lifecycle | `community.communities`; `community` submodule | Create, update, archive lifecycle; slug and bounded profile; owner anchor; visibility synchronization through `SpaceGateway` | `M1-04-database-design.md:55-161`; `M1-03-domain-model.md:182-226,642-662`; `M1-05-core-integration-contracts.md:162-255`; `M1-06-authorization-design.md:29-55` |
| 2 | Community profile and bounded settings | `community.communities.settings`; `community` submodule | `CommunitySettings` is a controlled versioned value object; owner and profile fields are authorized; no arbitrary JSON bag | `M1-04-database-design.md:733-758`; `M1-03-domain-model.md:227-258`; ADR 0020 |
| 3 | Structure and content | `community.categories`, `community.topics`, `community.posts`, `community.comments`; `forum` submodule | Categories, independent Topic/Post/Comment aggregates, three-step Topic with initial Post, one-level comments, soft delete | `M1-04-database-design.md:163-465,674-701`; `M1-03-domain-model.md:259-412,767-803`; ADR 0019 |
| 4 | Attachment metadata | `community.attachments`; `attachment` submodule | Metadata, storage key reference, size and hash validation; no binary storage implementation in M1/M2 | `M1-04-database-design.md:512-560`; `M1-03-domain-model.md:476-523`; `GAP-016` in `gap-analysis/M1-01-integration-gap-analysis.md:359-377` |
| 5 | Interaction | `community.reactions`, `community.follows`; `interaction` submodule | Like reactions and topic/community follows with uniqueness constraints; target visibility verified through the owning submodule contract | `M1-04-database-design.md:466-510,693-695`; `M1-03-domain-model.md:413-475` |
| 6 | Governance and in-app notification integration | `community.reports`, `community.moderation_actions`, `community.notifications`; `moderation` and `notification` submodules | Reports and append-only moderation actions; v1 in-app recipient-scoped notification projection; no multi-channel delivery base | `M1-04-database-design.md:562-671,697-698,838-841`; `M1-07-domain-events.md:41,163-211`; ADR 0018, ADR 0022 |

## Community non-responsibilities

Community explicitly does not own:

- Tenants, organizations, principals, credentials, sessions or authentication
  (`core.tenants`, `core.organizations`, `core.principals`,
  `core.principal_credentials`, `runtime.auth_sessions`).
- Space creation, Space lifecycle, visibility truth or Space membership; these
  remain Core and are accessed through `SpaceGateway` and `MembershipGateway`.
- Membership truth or role definitions; membership is delegated to
  `core.space_memberships`, and the four `community_*` roles are Space-scoped
  `core.roles` plus `core.principal_role_assignments` (ADR 0015).
- Authorization decisions, policy evaluation, capability registration or
  delegation; Core PEP/PDP is the only decision point.
- Resource indexing, audit storage, denial/approval audit, outbox storage or
  event dispatch; these are Core `ResourceGateway`, `AuditGateway`,
  `OutboxGateway` and `core.outbox_events`.
- Binary attachment storage, storage adapters or signed URL issuance; deferred
  to M5 (`GAP-016`).
- Knowledge assets, agent runs or LLM/tool execution, plugin runtime, workflow
  execution, standalone multi-channel notification delivery, or UI business
  logic.

## Community business ownership

The 11 planned `community.*` tables map one-to-one from logical names in
`docs/phase-2/m1/M1-04-database-design.md:18-42`: `community.communities`,
`community.categories`, `community.topics`, `community.posts`,
`community.comments`, `community.reactions`, `community.follows`,
`community.attachments`, `community.reports`,
`community.moderation_actions` and `community.notifications`. Every table has
a `UNIQUE (tenant_id, id)` key, composite parent foreign keys, `ENABLE` and
`FORCE ROW LEVEL SECURITY` with a fail-closed `tenant_isolation` policy, and
least-privilege `jixia_app` grants (`M1-04-database-design.md:38-42,674-701,782-842`).
Content rows use soft delete with `deleted_at`, `deleted_by_principal_id` and
`deletion_reason`; `moderation_actions` is append-only with a trigger rejecting
update and delete (`M1-04-database-design.md:760-780,838-841`).

### CommunitySettings boundary

`CommunitySettings` is a controlled, versioned, strictly typed value object
stored in `community.communities.settings`:

- Current version is `schema_version = 1`; the database CHECK validates the
  object shape, version and hard numeric caps when present, and requires
  `allow_public_read = true` only for `public` visibility
  (`M1-04-database-design.md:733-745`).
- Unknown keys and wrong boolean types are rejected by Rust
  `#[serde(deny_unknown_fields)]`, strict JSON Schema and generated Zod;
  PostgreSQL is not used as a general JSON validator (`M1-04-database-design.md:739-745`,
  `M1-03-domain-model.md:227-258`).
- Additive optional fields keep `schema_version = 1`; required fields,
  removed fields or higher caps require a version increment and coordinated
  migration, with readers selecting the parser by `schema_version`
  (`M1-04-database-design.md:747-758`).
- Unconstrained JSON bags, arbitrary keys, unbounded attachment sizes and
  unversioned settings writes are forbidden by ADR 0020.

### Attachment metadata ownership

The `attachment` submodule owns `community.attachments` metadata: identity,
Community and owner references, storage key reference, content type, size,
checksum, lifecycle status and soft-delete fields (`M1-04-database-design.md:512-560`,
`M1-03-domain-model.md:476-523`). The `attachment` submodule validates metadata
and storage references and enforces visibility through the owning content
query contract; it does not implement binary uploads, object storage adapters
or key-policy enforcement in M1/M2. Binary attachment storage, permission
integration and tenant-prefixed storage key policy are deferred to milestone M5
and require a new ADR (`GAP-016`,
`gap-analysis/M1-01-integration-gap-analysis.md:359-377`;
`M1-01-core-implementation-audit.md:216`).

## Organization community and space boundary

### Three-way boundary responsibilities

| Layer | Identity and ownership | Core mechanism | Community relationship |
|---|---|---|---|
| Tenant | `core.tenants` is the physical isolation root | `TenantId`, `PgTenantTx`, `SET LOCAL app.current_tenant_id`, `FORCE RLS` | Every Community row is tenant-scoped; no cross-tenant identifier or query |
| Organization | `core.organizations` with `organization_kind IN ('personal','standard')`, owner and closed lifecycle | `OrganizationGateway`, organization-scoped roles, unique slug per tenant | Community records `organization_id`; cross-organization binding is rejected |
| Space | `core.spaces` is the collaboration boundary with `visibility` and `status` | `SpaceGateway`, Space membership, policies and configuration | One Community binds exactly one Space through `space_id`; Space stays authoritative for visibility and lifecycle |
| Community | `community.communities` owns profile, settings, structure, content, interactions, attachments metadata, moderation and notifications | `community` schema, pure domain crate, SQLx adapters, 25 capabilities | Business layer over the bound Space; never mutates `core.spaces` directly |

The hierarchy is `Tenant -> Organization -> Space <-> Community`, where
`<->` is an enforced 1:1 binding without a mapping table. Organization-level
configuration is deliberately omitted (`GAP-003`,
`gap-analysis/M1-01-integration-gap-analysis.md:94-112`).

### Options A, B and C comparison

| Option | Model | Pros | Cons |
|---|---|---|---|
| A | Strict 1 Community to 1 Space: `community.communities.space_id`, `UNIQUE (tenant_id, space_id)`, composite `ON DELETE RESTRICT` FK to `core.spaces`; no mapping table; `core.spaces` unchanged | One membership truth and one visibility source in Core; atomic Community creation; single unique key; no Core schema mutation; cross-org binding can be enforced by a trigger; matches the v1 forum/product scope | Cannot model multiple Communities on one Space or a Community without a Space in v1; such evolution requires a new mapping model and ADR |
| B | Community independent of Space, or many Communities per Space through a `community.space_communities` mapping table and separate visibility or membership rules | Flexible many-to-many grouping; independent lifecycle for multiple Communities; easier future multi-community Spaces | Duplicates membership and visibility truth; requires mapping table, extra joins and synchronization; weakens single-source authorization and increases drift and deadlock risk; conflicts with Core delegation |
| C | Community is a Space subtype: add `kind` or `space_type` and Community columns to `core.spaces` | Fewer tables and one lifecycle; natural reuse of Space membership | Mutates the frozen 17-table `core` schema; mixes Community business behavior and `CommunitySettings` into Core; violates minimal Core and the frozen baseline guard; requires coordinated changes to all `core.spaces` consumers |

### Formal resolution option A

**Option A is locked for v1** by owner decision `M1-D1 Option A`
(`docs/phase-2/m1/M1-10-architecture-review.md:74`) and ADR 0014
(`docs/decisions/0014-community-space-one-to-one-mapping.md`), based on
M1-01 evidence (`M1-01-core-implementation-audit.md:438-460` and
`gap-analysis/M1-01-integration-gap-analysis.md:114-132`). Consequences:

- No mapping table exists; `community.communities.space_id` is the only binding
  column, with `UNIQUE (tenant_id, space_id)`, `UNIQUE (tenant_id, id)` and a
  composite `FOREIGN KEY (tenant_id, space_id) REFERENCES core.spaces
  (tenant_id, id) ON DELETE RESTRICT` (`M1-04-database-design.md:678-682`).
- `core.spaces` is not altered and gains no `kind` or Community column; its
  `visibility` and `status` remain the single source of truth. Community
  synchronizes visibility changes through `SpaceGateway` and never writes
  `core.spaces` outside that port (`M1-04-database-design.md:18-42`;
  `M1-05-core-integration-contracts.md:162-255`).
- Cross-organization Space binding cannot be proven by a pure foreign key
  because `core.spaces` has `UNIQUE (tenant_id, id)` and
  `UNIQUE (tenant_id, organization_id, slug)` but no
  `UNIQUE (tenant_id, organization_id, id)`
  (`contracts/database/v1/core-schema.sql:136-139`). It is therefore enforced by
  the `communities_space_organization_check` trigger on `community.communities`
  requiring the bound `core.spaces.organization_id` to match the Community
  `organization_id` (`M1-04-database-design.md:696`). The trigger lands under
  `GAP-004` / `M2-00 P1`
  (`docs/phase-2/m1/M1-05-core-integration-contracts.md:725-797`).
- A deleted or archived Space is never physically deleted while a Community row
  references it (`ON DELETE RESTRICT`); Core PEP maps `DenyReason::SpaceDeleted`
  to `404 NOT_FOUND` for hidden/deleted resources (`M1-06:310-332`).

## Internal community bounded contexts

### Conceptual to Rust submodule mapping

The conceptual contexts from `JIXIA-M1-02` section 7 map explicitly onto the
six Rust submodules already locked by the merged baseline
(`M1-04-database-design.md:24-36`, `M1-12-acceptance-report.md:36`). No
submodule is renamed, split or merged by this document.

| Conceptual bounded context | Locked Rust submodule(s) | Owned tables and aggregates | Notes |
|---|---|---|---|
| Community Management | `community` | `community.communities`; `Community`, `CommunitySettings`, `CommunityLifecycle` | Profile, slug, visibility synchronization, lifecycle, bounded settings and owner anchor |
| Community Structure and Content | `forum`; `attachment` for metadata | `community.categories`, `community.topics`, `community.posts`, `community.comments`; `community.attachments` | `Forum` is one Community Experience; `attachment` owns metadata while binary storage is deferred to M5 |
| Interaction | `interaction` | `community.reactions`, `community.follows`; `Reaction`, `Follow` | Target visibility is checked through the owning submodule contract before insert |
| Governance Integration | `moderation` | `community.reports`, `community.moderation_actions`; `Report`, `ModerationAction` | Review lifecycle and append-only moderation history; content state changes go through `forum` application commands |
| Notification Integration | `notification` | `community.notifications`; `Notification` | v1 in-app per-recipient event projection; standalone multi-domain, multi-channel Notification Domain is deferred to future evolution |
| (No separate conceptual module) | All six submodules | 11 planned `community.*` tables | The six Rust submodules are the authoritative code and data layout; conceptual grouping never imports cross-submodule repositories |

Submodule ownership rules:

- Each `community.*` table has exactly one owning submodule; no submodule reads
  or writes another submodule's table directly.
- Cross-submodule reads use declared read-only query contracts; cross-submodule
  writes use the owning submodule's application command.
- `forum` may read `Community` through a read-only application contract and
  gateway calls, never by writing `community.communities` directly.
- `moderation` changes content state only through `forum` commands and records
  `ModerationAction` rows plus `content.moderated`.
- `notification` creates rows only in response to committed events and never
  authorizes access to source content; events never replace authorization.
- `attachment` validates metadata and storage references; binary object storage
  is out of scope for M1/M2 (`GAP-016`).
- `interaction` verifies target visibility through the owning submodule before
  creating a reaction or follow.

### Forum and content boundary

`Forum` is one Community Experience, not the definition of all content.
`JIXIA-M1-02` does not force a generic Content abstraction in v1: Topic, Post
and Comment remain independent aggregates with separate tables and state
machines, and the three-step Topic-with-initial-Post protocol stays inside one
transaction (`M1-03-domain-model.md:767-803`,
`M1-04-database-design.md:674-701`; ADR 0019). Generic content unification is
explicitly deferred in [M1-02-G](M1-02-architecture-decisions.md#decision-overview)
(`D-08`); any future generic content model requires an ADR and schema change.

### Notification evolution boundary

The v1 `notification` submodule owns only `community.notifications`, an in-app,
recipient-scoped projection populated from committed Community events and read
through `community.notification.read` (recipient-scoped). It does not provide
push, email, SMS, webhook or cross-domain delivery infrastructure
(`M1-04-database-design.md:645-671`; `M1-07-domain-events.md:41,163-211`).
When multi-domain or multi-channel delivery is required, the capability evolves
into a separate Notification Domain with its own schema, event contract,
delivery workers, preferences and ADR; Community would then publish events to
that domain and retain no delivery state. Until that boundary is approved,
the standalone Notification Domain is `Deferred` and the v1 in-app integration
is `Provisional` (`D-10`).

## Handoff boundary to M1-03

`docs/phase-2/m1/M1-03-domain-model.md` is already merged and authoritative for
the entity-level domain model. M1-02 and M1-03 have complementary scopes:

| Dimension | M1-02 locked outputs | M1-03 authoritative scope | Red line |
|---|---|---|---|
| Context and topology | Five-layer domain topology, Core vs Community responsibilities, six submodule mapping, future-domain isolation | Domain-level context and type conventions, `PrincipalId` replacement of `UserId`, 11 Community typed identifiers | M1-02 defines boundaries and contexts; M1-03 defines value/entity shapes and identifier classes |
| Aggregates and entities | Ownership of the 11 `community.*` tables and aggregate-to-submodule mapping | Authoritative Rust structures for 12 entities and value objects, validations, optimistic `version` and invariants (`M1-03-domain-model.md:112-635`) | M1-02 must not rewrite or duplicate field-level entity definitions or `CommunitySettings` internals |
| State machines and creation protocol | Cross-domain interaction flows and transaction boundary summary | Six `stateDiagram-v2` state machines and legal/illegal transition tables (`M1-03:636-766`); three-step Topic plus initial Post deferred-constraint protocol (`M1-03:767-803`) | M1-02 must not duplicate transition matrices or SQL deferred constraints |
| Data and ERD | Schema ownership, cross-schema access rules, lock ordering and consistency boundary | Complete Community and Core ERD (`M1-03:804-859`); physical DDL belongs to M1-04 (`M1-04:44-671`) | M1-02 stays at ownership/boundary level; it must not edit DDL or ERD |
| Integration and events | Gateway reconciliation, synchronization vs asynchrony rules, event-never-authorizes rule | Trait signatures belong to M1-05 (`M1-05:16-83`); 25 capabilities belong to M1-06 (`M1-06:16-76`); 15 events belong to M1-07 (`M1-07:17-55`) | M1-02 references those contracts and must not copy signatures or create a second capability/event catalog |
| Request context | Boundary between verified `TenantContext`/`AuthenticatedSession` and planned `RequestContext`/request-level `correlation_id` | Planned borrowing view sketch and identifier conventions (`M1-03:20-111`) | M1-02 must not claim unlanded `RequestContext` or `correlation_id` propagation as current behavior |

Cross-boundary red lines for follow-up work:

1. Do not modify `M1-03-domain-model.md` to absorb M1-02 topology or decisions;
   update M1-02 focused documents instead and keep links valid.
2. Do not add a second mapping from conceptual contexts to Rust modules or a
   seventh submodule without an ADR and updates to M1-04/M1-12.
3. Do not let M1-02 copy state-machine tables, deferred constraint SQL or
   entity structs from M1-03/M1-04; reference the authoritative section.
4. Do not claim M1-03 or M1-04 validate the M2 implementation; they are design
   baselines and M2 evidence is still required.
5. Do not close the pending `M1-10` independent review from this document; its
   sign-off remains owned by the independent reviewer.

## Related documents

- [M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md)
- [M1-02-A: Domain Overview](M1-02-domain-overview.md#jixia-os-five-layer-domain-architecture)
- [M1-02-B: Core Domain Boundary](M1-02-core-boundary.md#core-positioning)
- [M1-02-D: Domain Ownership and Data Boundary](M1-02-domain-ownership.md#community-schema-tables)
- [M1-02-E: Context Map and Cross-Domain Interaction](M1-02-context-map.md#community-to-core-relationship)
- [M1-02-F: Module Dependency Rules and Enforcement](M1-02-module-dependency-rules.md#inter-module-communication-matrix)
- [M1-02-G: Architecture Decisions](M1-02-architecture-decisions.md#decision-overview)
- [M1-03 Domain Model](../M1-03-domain-model.md#aggregates-and-invariants)
- [M1-04 Database Design](../M1-04-database-design.md#schema-and-logical-mapping)
- [M1-05 Core Integration Contracts](../M1-05-core-integration-contracts.md#gateway-overview)
- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md#17-m1-01-acceptance-decision)
