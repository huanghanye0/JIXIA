# M1-02-E: Context Map and Cross-Domain Interaction

## Scope and traceability

This document covers `JIXIA-M1-02` section 5 (Community and Core integration
relationship), section 8 (Community and future domain boundaries) and section
10 (cross-domain interaction design). It is Deliverable E of the
`JIXIA-M1-02` focused suite and is indexed by the
[M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md).

Baseline: `main @ e24f5f85e16c3c1e9aa1237fb0224a4883ae123207c558c92d6838b7341c12ee`.
The authoritative trait signatures remain in
[M1-05](../M1-05-core-integration-contracts.md#gateway-overview); the event
catalog remains in [M1-07](../M1-07-domain-events.md#event-catalog). This
document reconciles their domain-level boundaries and does not duplicate SQL
or Rust signatures.

## Community to Core relationship

### Dependency diagram

```mermaid
flowchart TD
    HTTP["Axum routes: apps/server/src/routes/community"]
    APP["Community application services: crates/kernel/src/community"]
    DOMAIN["Pure domain: crates/domain-community"]
    BOUNDARY["Typestates: crates/kernel-boundary"]
    CONTRACTS["Types and DTOs: crates/contracts"]
    PORTS["Eight Core port traits"]
    CORE["Core kernel services and PEP/PDP"]
    PG["PostgreSQL 19: core, runtime, community"]
    OUTBOX["core.outbox_events + dispatcher"]

    HTTP --> APP
    APP --> DOMAIN
    APP --> PORTS
    DOMAIN --> BOUNDARY
    DOMAIN --> CONTRACTS
    BOUNDARY --> CONTRACTS
    PORTS --> CORE
    CORE --> PG
    APP --> PG
    CORE --> OUTBOX
    OUTBOX -. "committed integration events" .-> CONSUMERS["Authorized consumers: notification, future Knowledge, Agent, Workflow"]
```

The dependency direction is strictly downward for compile-time crates:
`apps/server -> jixia-kernel -> jixia-domain-* -> jixia-kernel-boundary ->
jixia-contracts` (`Cargo.toml:3-14`, `M1-01-core-implementation-audit.md:112-140`).
Core never depends on or imports Community types; Community reaches Core only
through the eight port traits implemented in `crates/kernel/src/community/`
(`M1-05:16-83`, `M1-05:71-73`).

### Allow and avoid integration list

Allowed integration mechanisms:

- Synchronous calls through the eight Core port traits inside one shared
  `PgTenantTx`; the trait implementation owns SQLx and transaction lifetimes.
- Typed DTOs and identifiers from `jixia-contracts` crossing the boundary;
  no SQLx types, row structs or database connections in port signatures.
- Core PEP/PDP authorization through `AuthorizationGateway` and allowed audit
  through `AuditGateway` in the same transaction.
- Transactional outbox events written through `OutboxGateway` in the same
  transaction as the business row, delivered after commit and consumed
  idempotently.
- Read-only query contracts between Community submodules and public authorized
  Community APIs for other domains.

Avoided integration mechanisms:

- Direct SQL or repository access to `core.*` outside the gateway
  implementations, and direct SQL to another domain's tables.
- Cross-schema views, ad-hoc `community.*`/`core.*` joins or shared
  repositories.
- Treating an outbox event, projection, cache or receipt as an authorization
  decision or as a data-access API.
- Exposing `sqlx` or `jiff-sqlx` types outside `crates/kernel`, using `axum`
  outside `apps/server`, or referencing `jixia_kernel::sqlx` from
  `apps/server` production code (`deny.toml:5-11`,
  `scripts/verify_contracts.py:2710-2714`).
- Reverse dependencies from Core, future domains or the Experience Layer into
  Community internals.
- Plugin or frontend code writing `core.*` or `community.*` directly.

### Three-way gateway reconciliation

The counts reconcile as follows: [M1-01](../M1-01-core-implementation-audit.md#4-existing-core-capabilities)
inventories 10 logical gateways (`M1-01-api-contract-and-testing-audit.md:195-213`);
this specification records 9 logical contracts after acknowledging that
`TenantContextProvider` is carried by the `TenantContext` type-state rather
than a separate trait; [M1-05](../M1-05-core-integration-contracts.md#gateway-overview)
defines 8 Rust port traits because `EventPublisher` and `OutboxGateway` merge
into one `OutboxGateway` trait (`M1-05:16-83`, `M1-05:58-73`).

| M1-01 logical gateway (10) | M1-02 section 5 logical contract (9) | M1-05 Rust port trait (8) | Reconciliation note |
|---|---|---|---|
| `PrincipalGateway` | `PrincipalContext` | `PrincipalContextGateway` | Resolves the authenticated actor and validates principals for write attribution |
| `TenantContextProvider` | Carried by `TenantContext` type-state; no separate port contract | No trait | Private fields and `TenantTxGuard` already provide unforgeable tenant binding (`crates/kernel-boundary/src/lib.rs:79-100,133-197`) |
| `OrganizationGateway` | `Organization` | `OrganizationGateway` | Reads organizations and validates organization-scope ownership |
| `SpaceGateway` | `Space` | `SpaceGateway` | Reads and creates/updates Spaces in the shared transaction |
| `MembershipGateway` | `Membership` | `MembershipGateway` | Reads and manages `core.space_memberships`, roles, permissions and assignments |
| `AuthorizationGateway` | `Authorization` | `AuthorizationGateway` | Executes Core PEP/PDP decisions and governance deny/approval audit |
| `ResourceGateway` | `Resource` | `ResourceGateway` | Registers and reads `core.resources` in the same transaction |
| `AuditGateway` | `Audit` | `AuditGateway` | Records allowed Community write attribution and paired outbox rows |
| `EventPublisher` | `EventPublisher` (publication slice of the Outbox contract) | `OutboxGateway` (merged) | Event publication and outbox persistence share one trait |
| `OutboxGateway` | `Outbox` (write and publication slice) | `OutboxGateway` (merged) | One trait covers reliable event records and publication |

Contract rules:

- The eight traits are the only integration interface. Until M2-00 P1
  publishes them, nine of the ten logical gateways exist only as concrete Core
  functions (`M1-01` `GAP-011`,
  `gap-analysis/M1-01-integration-gap-analysis.md:254-277`).
- `TenantContextProvider` needs no trait; `TenantContext` is a private-field
  value created by identity/session resolution and enforced by
  `TenantTxGuard` (`crates/kernel-boundary/src/lib.rs:79-100,133-197`).
- `EventPublisher` and `OutboxGateway` are one port in code; splitting them
  would duplicate the same outbox write and correlation contract.
- `M1-05` signatures are written with `async fn` only for readability. Because
  the workspace denies all warnings and `#[allow]` is forbidden, M2 must
  implement public port methods with RPITIT
  (`fn method(...) -> impl Future<Output = Result<...>> + Send`) or keep the
  trait crate-private to avoid `async_fn_in_trait` (`M1-05:75-83`).
- All eight traits consume the same `PgTenantTx`; singleton gateway calls do
  not open nested transactions. M2-00 P1 supplies the `*_in_tx` helpers that
  make this possible without widening `PgTenantTx::executor` beyond
  `pub(crate)` (`M1-05:725-797`, `M1-01-core-implementation-audit.md:493-516`).

## Future domains and experience layer boundaries

| Domain or layer | Current status | Allowed relationship to Community | Forbidden relationship | Decision and evidence |
|---|---|---|---|---|
| Knowledge Domain | `Provisional / Deferred` (`D-09`) | Downstream read-only or event consumer; consumes committed Community events or authorized Community APIs with its own authorization and redaction | Bidirectional dependency, Community writing Knowledge tables, direct database reads, or requiring Knowledge for Community writes | `D-09`; no Knowledge module or table exists in the 17-module audit (`M1-01-core-implementation-audit.md:156-179`) |
| Agent Runtime | `Provisional / Deferred` to M6 (`D-12`) | Agents act as `PrincipalId` with `PrincipalKind::Agent` through Core gateways and PEP/PDP; runtime may consume events after commit | Separate agent identity path, LLM/tool/prompt execution inside Community or Core, raw Community table access, or bypassing `RequireApproval` | `D-12`; `GAP-015`, `gap-analysis/M1-01-integration-gap-analysis.md:339-357`; new ADR required in M6 (`M1-01-core-implementation-audit.md:215`) |
| Plugin Runtime | `Deferred`; M1 deferral and isolation accepted via ADR 0024 (`D-11`) | Events, Capabilities and Resource Registry are the only extension points a future plugin runtime may observe or use | Any plugin code, table, Wasmtime/dynamic-library runtime, hook direct table write, or database connection in v1 | ADR 0024; `GAP-014`, `gap-analysis/M1-01-integration-gap-analysis.md:319-337`; `M1-01-core-implementation-audit.md:173` |
| Workflow Runtime | Future runtime domain; no code or table in Phase 1 | Event-driven consumer of committed Community events; calls authorized Community APIs with an explicit principal | Community embedding a workflow engine, synchronous reverse dependency into Community internals, or workflow writes to Community tables | Future ADR and own persistence; `D-13`; event rules in `M1-07:196-211` |
| Experience Layer | Future M7 (`TanStack Start` + `@ui-sdk/*`) | Consumes generated OpenAPI client and displays authorized projections for Forum, Knowledge, AI Collaboration and Developer Community | Business logic, authorization decisions, direct database or event access, or UI-only security checks | `M1-08:506-535`; `M1-01-core-implementation-audit.md:142-144`; `scripts/verify_contracts.py:2944-2981` |

### Knowledge Domain

Knowledge is a downstream read-only/event consumer with zero bidirectional
dependency on Community. It may react to committed events such as
`community.created`, `category.created`, `topic.created`, `post.created`,
`comment.created`, `content.moderated` and `community.archived` after its own
authorization and redaction checks; it must never require Community to read
Knowledge tables or wait on Knowledge indexing for a Community write. The
exact retrieval schema, embedding model and retention policy are future
decisions requiring an ADR; therefore `D-09` remains `Provisional / Deferred`.

### Agent Runtime

Principal participation is accepted now: `PrincipalId` with
`PrincipalKind::Agent` uses the same authentication, membership and PEP/PDP
path, and high-risk capabilities on agents require Core `RequireApproval`
(`crates/domain-authz/src/pdp.rs:64-76`, `crates/kernel/src/pdp.rs:481-497`).
The runtime itself (agent run persistence, scheduling, tool execution, LLM
clients and prompt handling) is decoupled and deferred to M6. `GAP-015`
records that only the pure `AgentRun` contract and state machine exist; the
runtime boundary requires a new ADR before implementation
(`M1-01-core-implementation-audit.md:215`).

### Plugin Runtime

ADR 0024 defers all plugin runtime capability in Community M1. The only stable
extension points kept in v1 are Events, Capabilities and the Resource
Registry. There is no plugin manifest table, hook dispatcher, sandbox or
dynamic loading in Phase 1 or M1. A future plugin runtime must be approved by a
superseding ADR and must integrate through declared ports, never direct
database writes. Plugin output is untrusted data and cannot change
capabilities, policies, roles or ownership.

### Workflow Runtime

Community embeds no workflow engine. A future Workflow Runtime is an
event-driven consumer that reacts to committed Community events and invokes
authorized Community APIs with an explicit principal. Workflow definitions,
triggers and execution state belong to the Workflow Runtime, not to Community.

### Experience Layer

Forum, Knowledge, AI Collaboration and Developer Community are Experience
Layer compositions built on TanStack Start and `@ui-sdk/*` in M7. They consume
generated API clients and strict Zod projections, never business rules,
authorization logic, database access or raw events. No frontend code exists in
Phase 0 or M1, and the existing `packages/api-client` guard forbids UI
frameworks, `any`, `@ts-ignore` and un-strict generated schemas
(`scripts/verify_contracts.py:2944-2981`).

## Cross-domain interaction design

### Synchronous and asynchronous boundary

| Concern | Synchronous gateway call in `PgTenantTx` | Asynchronous outbox event after commit |
|---|---|---|
| Authorization and membership | Mandatory; Core PEP/PDP evaluates current membership, roles, policies, delegation and risk | Never an authorization mechanism; consumers re-check current state |
| Data ownership and validity | Mandatory for writes that depend on current Space, Community, ownership, visibility or state | Never a data query; the event carries only identifiers and operation metadata |
| Atomic multi-entity writes | Mandatory for Create Community, Topic plus initial Post, owner transfer and moderation state changes | Never used to compensate for a non-atomic synchronous command |
| Side effects | Only when the caller needs an immediate decision or committed result | Notifications, projections, future Knowledge index, future Agent/Workflow reactions, analytics |
| Delivery semantics | In-process result or error within the transaction | At-least-once delivery, idempotent consumer receipts, bounded retry and dead-letter (`M1-07:57-161`) |

The outbox contract is exact: 15 Community event types are defined in M1-07
(`M1-07:17-55`); every `event_type` is two-segment lowercase snake_case
(`contracts/database/v1/core-schema.sql:413`); `hop_count` is bounded by
`MAX_EVENT_HOP_COUNT = 8` (`crates/contracts/src/events.rs:7`,
`contracts/database/v1/core-schema.sql:417`); payload is the strict three-field
`{entity_type, entity_id, operation}` object with `deny_unknown_fields`
(`crates/contracts/src/events.rs:39-45`); and every consumer deduplicates on
`event_id` inside its own tenant transaction using
`runtime.outbox_consumer_receipts` (`migrations/0004_wave3_outbox_dispatch.sql:9-38`,
`crates/kernel/src/outbox/consumer.rs:5-25`). Closed Phase 1 enums cannot
accept Community values until `M2-00 P2` extends `EntityType`,
`EventOperation`, `AnyEntityId` and `CursorEntity` (`GAP-007`,
`M1-05:798-830`, `M1-07:91-123`). M2 must not emit a Community event before
that extension lands and the three-way differential remains zero-drift.

### Create Community sequence

Domain-boundary sequence (M2 target state after `M2-00 P1` and `P3`; the
authoritative transaction detail is `M1-05:677-715`):

```mermaid
sequenceDiagram
    autonumber
    participant C as Client
    participant H as Axum Handler
    participant O as Community Orchestrator
    participant T as PgTenantTx
    participant A as Core PEP and PDP
    participant G as Core Gateways
    participant DB as PostgreSQL 19
    C->>H: POST /api/v1/communities with Idempotency-Key
    H->>O: Execute Create Community use case
    O->>T: Begin PgTenantTx with trusted TenantContext
    T->>DB: SET LOCAL app.current_tenant_id and verify
    O->>G: PrincipalContextGateway load actor
    O->>A: AuthorizationGateway authorize space.lifecycle.manage on organization scope
    alt Decision is Deny or RequireApproval
        A->>T: Roll back main transaction
        A->>DB: Persist governance deny or approval audit through audit_pool
        A-->>H: Return 403, 404 or 412 Problem
    else Decision is Allow
        O->>G: OrganizationGateway load active organization
        O->>G: SpaceGateway create_space_in_tx
        G->>DB: Insert core.spaces + default space_configurations + space.created audit and outbox pair
        O->>G: MembershipGateway ensure active member, create roles, bind capabilities, assign owner
        O->>DB: Insert community.communities with owner anchor
        O->>G: ResourceGateway register_in_tx
        G->>DB: Insert core.resources + resource.created audit and outbox pair
        O->>G: AuditGateway record_allowed_write_attributed
        G->>DB: Insert core.audit_logs + core.outbox_events community.created pair
        O->>T: Commit
        T->>DB: COMMIT all rows together
        H-->>C: Community response
    end
```

Preconditions and invariants:

- `SpaceGateway::create_space_in_tx`, `ResourceGateway::register_in_tx` and
  `MembershipGateway` helpers are M2-00 P1 prerequisites and require published
  traits (`GAP-004`, `GAP-011`; `M1-05:725-797`). The four `community_*` role
  bindings and 25 capability registrations require M2-00 P4 (`GAP-005`,
  `GAP-006`; `M1-05:871-951`).
- One Create-Community command produces exactly three allow audit/outbox pairs
  in the same transaction and sharing one `correlation_id`: `space.created`,
  `resource.created` and `community.created`. The P1 helpers each write one
  pair for their own Core entity; the Community orchestrator writes the
  Community pair and never duplicates a Core pair (`M1-05:677-703,778-796`).
- Request-level sharing of that `correlation_id` is the target state after
  M2-00 P3 (`GAP-008`, `M1-05:832-869`). Until P3 lands, correlation values are
  generated at write points (`crates/kernel/src/outbox/repository.rs:76`,
  `crates/kernel/src/pdp.rs:742`, `crates/kernel/src/auth/mod.rs:121`) and
  `Problem.trace_id` is `None` (`apps/server/src/problem.rs:171`).
- Any failure rolls back the entire transaction; no partial Community, orphan
  Space, orphan Resource, audit or outbox row commits.

### Publish Content sequence

Domain-boundary sequence for a Topic, Post or Comment command (M2 target
state after M2-00 P1, P2 and P3):

```mermaid
sequenceDiagram
    autonumber
    participant C as Client
    participant H as Axum Handler
    participant O as Community Orchestrator
    participant T as PgTenantTx
    participant A as Core PEP and PDP
    participant F as Forum Submodule
    participant DB as PostgreSQL 19
    participant X as Async Consumers
    C->>H: Create or update Topic, Post or Comment
    H->>O: Execute content command inside trusted session
    O->>T: Begin PgTenantTx and verify tenant binding
    O->>A: Resolve Principal and authorize content capability
    alt Decision is Deny or RequireApproval
        A->>T: Roll back main transaction
        A->>DB: Persist governance audit through audit_pool
        A-->>H: Return Problem
    else Decision is Allow
        O->>A: Validate Tenant, Membership active status and Space or Community policy
        O->>F: Validate content rules and state transition
        F->>DB: Persist community.categories, topics, posts or comments rows
        O->>DB: Same transaction audit and outbox pair: topic.created, post.created or comment.created
        O->>T: Commit
        T->>DB: COMMIT content, audit and outbox rows together
        DB-->>X: Dispatcher delivers event at least once after commit
        X->>DB: Claim runtime.outbox_consumer_receipts in consumer tenant transaction
        X->>X: Perform own authorization and data-scope check before side effect
        H-->>C: Content response
    end
```

Preconditions and invariants:

- The sequence covers `topic.created`, `post.created` and `comment.created`
  from the 15-event catalog (`M1-07:17-55`). Each content write uses the
  applicable three-segment capability (`community.topic.create`,
  `community.post.create` or `community.comment.create`; see
  `M1-06:16-76`) and Core PEP/PDP evaluates current membership, role, policy,
  visibility and risk; explicit `Deny` and `RequireApproval` never commit
  business rows (`M1-06:149-227`, `M1-05:628-715`).
- Content rule validation and persistence belong to the `forum` submodule.
  Topic creation with its initial Post remains the authoritative three-step
  same-transaction protocol with deferred foreign key and constraint trigger
  (`M1-03-domain-model.md:767-803`, `M1-04:674-701`); this document does not
  reproduce its SQL. Comments remain one level deep, and author
  self-operation is checked after PDP `Allow` (`M1-06:184-204`).
- The same transaction writes exactly one allow audit/outbox pair for the
  changed content entity with the request `correlation_id`, a strict
  two-segment event type and a strict payload containing only identifiers and
  operation metadata (`M1-07:57-89,163-211`). No free-text content, moderation
  detail, secrets or private data enters the event.
- **Event subscription never equals data-access authorization.** Async
  consumers such as the v1 `notification` submodule, a future Knowledge
  Domain, Agent Runtime or Workflow Runtime must deduplicate with
  `runtime.outbox_consumer_receipts`, re-read current state through an
  authorized application contract and perform their own data-scope check. A
  topic may have been hidden, locked or deleted, or a member revoked, before
  the event is handled; the event is not a capability, an access grant or a
  snapshot of readable content (`M1-07:196-211`).

### Transaction and consistency boundary

- Prefer one same-database `PgTenantTx` for every multi-entity command:
  business rows, Core Space/Resource rows, allowed audit rows and outbox rows
  commit or roll back together. There is no distributed transaction and no
  compensation step inside the database (`M1-05:628-715`).
- Never assume independent calls to multiple gateways are naturally atomic.
  Callers must begin one transaction and pass it to gateway helpers; a helper
  never opens its own transaction and never duplicates an audit/outbox pair.
- Across asynchronous boundaries, consistency is eventual: the producer
  commits the business row, audit row and outbox row atomically; the consumer
  claims an idempotent receipt, applies its own side effect and records any
  derived event in its own transaction. Failures are retried or dead-lettered
  under ADR 0011; an explicit compensating command is required for any
  corrective business action, never a silent partial update.
- Denied and approval-gated decisions intentionally roll back the main
  transaction and persist governance audit through the dedicated `audit_pool`
  (`crates/kernel/src/pdp.rs:597-618`, `crates/kernel/src/audit.rs:100-140`).
  That separate audit transaction is not a partial Community write and must
  carry the request `correlation_id` once M2-00 P3 lands.

## Related documents

- [M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md)
- [M1-02-B: Core Domain Boundary](M1-02-core-boundary.md#request-context-and-security-boundary)
- [M1-02-C: Community Domain Boundary](M1-02-community-boundary.md#internal-community-bounded-contexts)
- [M1-02-D: Domain Ownership and Data Boundary](M1-02-domain-ownership.md#complete-data-ownership-matrix)
- [M1-02-F: Module Dependency Rules and Enforcement](M1-02-module-dependency-rules.md#inter-module-communication-matrix)
- [M1-02-G: Architecture Decisions](M1-02-architecture-decisions.md#d-13-module-communication)
- [M1-05 Core Integration Contracts](../M1-05-core-integration-contracts.md#gateway-overview)
- [M1-06 Authorization Design](../M1-06-authorization-design.md#capability-catalog)
- [M1-07 Domain Events](../M1-07-domain-events.md#event-catalog)
- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md#4-existing-core-capabilities)
