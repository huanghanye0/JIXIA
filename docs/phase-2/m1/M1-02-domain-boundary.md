# M1-02: Community Domain Boundary Specification

## Deliverables and scope

This document delivers M1-01 (Domain Boundary Specification) for Task M1-02.
It defines the Community bounded context, its responsibilities versus Core,
its six internal submodules, the inter-module communication matrix and the
future Rust crate mapping. It adds design only and changes no production code.

Related records: [ADR-M1-001](../../decisions/0013-community-bounded-context.md),
[ADR-M1-011](../../decisions/0023-community-modular-monolith-boundary.md) and
[ADR-M1-012](../../decisions/0024-defer-plugin-runtime-in-community-m1.md).

## Bounded context definition

Community is an independent bounded context in the JIXIA modular monolith. It
owns the `community` PostgreSQL 19 schema, the future pure domain crate
`crates/domain-community`, its SQLx adapter module
`crates/kernel/src/community/` and its Axum route module
`apps/server/src/routes/community/`.

The context provides community profiles, categories, topics, posts, comments,
reactions, follows, attachment metadata, reports, moderation actions and
in-community notifications. It does not own tenants, organizations, principals,
spaces, membership truth, roles, authorization decisions, audit storage,
resource indexing or the outbox.

The authoritative schema boundary is defined in
[ADR 0006](../../decisions/0006-bounded-context-enforcement.md): a context owns
its schema and never reads another context through cross-schema views. Core's
17 tables are frozen by [M1-01](M1-01-core-implementation-audit.md) and
`scripts/verify_contracts.py:19-37`.

## Core versus Community responsibilities

| Concern | Core owner | Community responsibility |
|---|---|---|
| Tenant isolation | `PgTenantTx`, `SET LOCAL`, `FORCE ROW LEVEL SECURITY`, composite FKs | Declares the same four-layer isolation in `community` schema |
| Actors | `core.principals`, `PrincipalId`, `AuthenticatedSession` | References `PrincipalId` only; never stores a `UserId` |
| Organizations and Spaces | `core.organizations`, `core.spaces`, visibility and lifecycle | Binds one Community to one Space and synchronizes visibility through `SpaceGateway` |
| Membership and roles | `core.space_memberships`, `core.roles`, `core.principal_role_assignments` | Calls `MembershipGateway`; owns no membership table |
| Authorization | Core PDP and PEP with three-state `Decision` | Calls `AuthorizationGateway`; never evaluates permissions itself |
| Resource index | `core.resources` | Registers community entities through `ResourceGateway` |
| Audit | `core.audit_logs` and `audit_pool` | Calls `AuditGateway` for allowed writes; never writes denial audit |
| Outbox | `core.outbox_events` and dispatcher | Calls `OutboxGateway` for Community events in the same transaction |
| Community business data | Not owned by Core | Owns 11 tables in the `community` schema |
| Plugin runtime | Not present in Phase 1 | Explicitly deferred by ADR-M1-012 |

## Boundary diagram

```mermaid
graph TD
    HTTP["apps/server<br/>Axum routes /api/v1/communities/*"]
    APP["crates/kernel/src/community<br/>Application orchestration + SQLx adapters"]
    DOMAIN["crates/domain-community<br/>Pure entities, invariants, state machines, port traits"]
    CORE["Core Kernel<br/>core schema 17 tables + runtime schema"]
    PORTS["Eight Core Integration Gateways<br/>Principal, Organization, Space, Membership,<br/>Authorization, Resource, Audit, Outbox"]
    OUTBOX["Transactional outbox<br/>core.outbox_events + dispatcher"]
    DB["PostgreSQL 19<br/>community schema 11 tables"]

    HTTP --> APP
    APP --> DOMAIN
    APP --> PORTS
    PORTS --> CORE
    APP --> DB
    CORE --> OUTBOX
    OUTBOX -. "async integration events" .-> CONSUMERS["Future consumers<br/>notification, moderation projections"]
    DOMAIN -. "no IO dependencies" .-> HTTP
```

The boundary is enforced by three mechanisms:

1. Cargo dependency rules: `crates/domain-community` may depend only on
   `jixia-contracts`, `jixia-kernel-boundary` and `thiserror`; `sqlx` remains
   restricted to `jixia-kernel` and `axum` to `jixia-server` by
   `deny.toml:5-11`.
2. Schema ownership: `community.*` tables contain no foreign keys to other
   Community submodule-private tables except through declared aggregate keys;
   cross-schema access to `core.*` is only through Core gateway ports in
   `crates/kernel/src/community/`.
3. Static checks: future `scripts/verify_contracts.py` extensions will lock the
   workspace member and dependency allowlist when `crates/domain-community` is
   added in M2; M1 only documents the target state.

## Internal submodules

The Community bounded context contains six internal submodules. Each owns its
aggregates and exposes application services; no submodule reaches into another
submodule's repository or table directly.

| Submodule | Owned entities and value objects | Responsibilities |
|---|---|---|
| `community` | `Community`, `CommunitySettings`, `CommunityLifecycle` | Profile, slug, visibility synchronization, lifecycle transitions, bounded settings, owner anchor |
| `forum` | `Category`, `Topic`, `Post`, `Comment` | Categories, topic creation with initial post, posts and one-level comments, content state and soft delete |
| `interaction` | `Reaction`, `Follow` | Like reactions and topic/community follows with uniqueness constraints |
| `attachment` | `Attachment` | Attachment metadata, storage key references, size and hash validation; no binary storage implementation |
| `moderation` | `Report`, `ModerationAction` | Report intake, review lifecycle, append-only moderation actions |
| `notification` | `Notification` | In-community per-recipient notification model; excludes multi-channel push engines |

Submodule ownership rules:

- Each table in the `community` schema has exactly one owning submodule.
- `forum` may reference `Community` through a read-only application contract
  and gateway calls, never by writing `community.communities` directly.
- `moderation` changes content state only through `forum` application
  commands; it records `ModerationAction` rows and emits a
  `content.moderated` event.
- `notification` creates rows in response to committed events, but never
  authorizes access to the source content.
- `attachment` validates metadata and storage references; object storage
  implementation is out of scope for M1 and M2.
- `interaction` enforces target visibility through the owning submodule query
  contract before creating a reaction or follow.

## Inter-module communication matrix

`Y` means allowed, `N` means forbidden, `C` means allowed only through the
listed contract. Rows are callers; columns are targets.

| Caller to target | `community` | `forum` | `interaction` | `attachment` | `moderation` | `notification` | Core Kernel |
|---|---|---|---|---|---|---|---|
| `community` | own | N | N | N | N | C event | C gateways |
| `forum` | C read contract | own | N | C metadata query | C moderation command | C event | C gateways |
| `interaction` | C read contract | C visibility query | own | N | N | C event | C gateways |
| `attachment` | C read contract | C owner existence query | N | own | N | N | C gateways |
| `moderation` | C read contract | C content state command | N | N | own | C event | C gateways |
| `notification` | C read contract | C read redacted DTO | N | N | N | own | C gateways |
| `forum` writing `community.*` | N | N | N | N | N | N | N |
| Core Kernel to Community | N | N | N | N | N | N | N |

Allowed communication forms:

- Public application services and read-only query contracts in
  `crates/domain-community`.
- Core Integration Gateways for any Core read or write.
- Transactional outbox events for asynchronous side effects after commit.

Forbidden communication forms:

- Direct cross-submodule repository or SQL access to another submodule's table.
- Community writing Core private tables directly outside a gateway port.
- Core depending on or importing Community types in reverse.
- Cross-schema views or ad-hoc joins joining `community.*` and `core.*`.
- Using asynchronous events to replace synchronous authorization checks.
- Reading another submodule's rows to make an authorization decision; only
  Core PDP/PEP decides.

## Asynchronous event rule

Events are integration notifications of already-committed transactions. They
never grant, deny or evaluate authorization. A consumer receiving
`topic.created` or `content.moderated` must not assume the event is an access
grant; it must call the same authorized read API or Core PDP when handling a
user request. An event can arrive more than once (at-least-once outbox) and
may arrive after a subsequent state change. Consumers therefore deduplicate
with `runtime.outbox_consumer_receipts` and re-read current state through the
owning application contract.

Synchronous calls are mandatory for:

- any write that depends on current membership, role or policy state;
- any read that returns content to a principal;
- owner transfer, moderation action and visibility changes.

## Future Rust crate mapping

| Layer | Path | Contents | Dependency rule |
|---|---|---|---|
| Domain crate | `crates/domain-community` | Entities, value objects, state machines, invariants, eight gateway port traits | Exactly `{jixia-contracts, jixia-kernel-boundary, thiserror}`; no `sqlx`, `axum`, `tokio`, `serde_json`, `chrono` |
| Kernel adapter | `crates/kernel/src/community/` | Repositories, gateways, PEP/PDP calls, transaction orchestration, idempotency | `jixia-kernel` is the only crate allowed to depend on `sqlx` and `jiff-sqlx` |
| HTTP routes | `apps/server/src/routes/community/` | Axum extraction, validation, response mapping | `apps/server` must not reference `jixia_kernel::sqlx` |

Submodule layout inside `crates/domain-community`:

```text
crates/domain-community/src/
  lib.rs
  error.rs
  ids.rs
  ports/
    principal_context.rs
    organization.rs
    space.rs
    membership.rs
    authorization.rs
    resource.rs
    audit.rs
    outbox.rs
  community/
  forum/
  interaction/
  attachment/
  moderation/
  notification/
```

The M1 baseline creates none of these source files; it records the target
layout and dependency constraints for M2-00 and M2 implementation.

## Related documents

- [M1-01 Core Implementation Audit](M1-01-core-implementation-audit.md#core-subsystem-audit)
- [M1-03 Domain Model](M1-03-domain-model.md#aggregates-and-invariants)
- [M1-04 Database Design](M1-04-database-design.md#schema-and-logical-mapping)
- [M1-05 Core Integration Contracts](M1-05-core-integration-contracts.md#gateway-overview)
- [M1-06 Authorization Design](M1-06-authorization-design.md#role-permission-matrix)
- [M1-07 Domain Events](M1-07-domain-events.md#event-catalog)
- [M1-10 Architecture Review](M1-10-architecture-review.md#gap-closure-ledger)
