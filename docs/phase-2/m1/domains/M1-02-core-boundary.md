# M1-02-B: Core Domain Boundary

## Scope and traceability

This document covers `JIXIA-M1-02` section 3 (Core Domain Boundary) and
section 11 (Request Context and Security Boundary). It is Deliverable B of the
`JIXIA-M1-02` focused suite and is indexed by the
[M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md).

Baseline: `main @ e24f5f85e16c3c1e9aa1237fb0224a4883ae123207c558c92d6838b7341c12ee`.
M1-01 verdict: `PASS WITH CONDITIONS`; Phase 1 Core has zero P0 security or
tenant-isolation vulnerabilities (`M1-01-core-implementation-audit.md:225-242`).
The Core surface is empirically audited in
[M1-01 sections 3-6](../M1-01-core-implementation-audit.md#4-existing-core-capabilities).

## Core positioning

Core is the shared authorization-first kernel of JIXIA OS. It provides only
the cross-domain invariants that every business domain requires: identity,
tenancy, organization, resource indexing, membership, authorization, event
infrastructure, audit and configuration. The authoritative physical surface is
the 17 frozen `core.*` tables in
`contracts/database/v1/core-schema.sql:17-435` plus the 5 `runtime.*` tables in
`migrations/0002_wave0_runtime_support.sql` through
`migrations/0005_wave4_audit_retention.sql`. Every one of those 22 tables has
`ENABLE` and `FORCE ROW LEVEL SECURITY` with a fail-closed `tenant_isolation`
policy (`contracts/database/v1/core-schema.sql:462-579`; audit evidence in
`M1-01-core-implementation-audit.md:169,233-242`).

Core does not own Community business data, experience logic, future agent,
plugin, workflow or Knowledge runtimes, or binary attachment storage. The
17-module audit found 8 `Verified`, 1 `Implemented`, 7 `Partial`, 1
`Not Applicable`, zero `Missing`, zero `Inconsistent` and zero `Blocked`
(`M1-01-core-implementation-audit.md:156-179`). No module requires a duplicate
core infrastructure implementation (`M1-01-core-implementation-audit.md:142-144`).

## Nine core responsibilities

| # | Responsibility | Real tables and mechanisms | Empirical evidence |
|---|---|---|---|
| 1 | Identity | `core.principals`, `core.principal_credentials`, `runtime.auth_sessions`; `PrincipalKind = human, agent, service` | `contracts/database/v1/core-schema.sql:29-48,80-98`; `migrations/0002_wave0_runtime_support.sql:59-91`; `crates/contracts/src/id.rs:96-112,222-262`; `M1-01-core-implementation-audit.md:160,190` |
| 2 | Tenancy | `core.tenants`; `PgTenantTx`; `SET LOCAL app.current_tenant_id`; fail-closed `FORCE RLS` | `contracts/database/v1/core-schema.sql:17-27,462-579`; `crates/kernel/src/tenant_tx.rs:108-127`; `crates/kernel-boundary/src/lib.rs:79-100`; `M1-01-core-implementation-audit.md:161,192,233-242` |
| 3 | Organization | `core.organizations` with `organization_kind IN ('personal','standard')`; organization-level configuration is deliberately omitted (`GAP-003`) | `contracts/database/v1/core-schema.sql:50-78`; `docs/decisions/0008-personal-organization-and-public-space-boundaries.md`; `docs/phase-2/m1/gap-analysis/M1-01-integration-gap-analysis.md:94-112`; `M1-01-core-implementation-audit.md:162` |
| 4 | Resource | `core.resources` generic registry; open `resource_kind` + `resource_scope IN ('tenant','organization','space')` consistency CHECK | `contracts/database/v1/core-schema.sql:335-367`; `docs/phase-2/m1/M1-06-authorization-design.md:78-111`; `M1-01-core-implementation-audit.md:163,193` |
| 5 | Membership | `core.organization_memberships` with `member_role`; role-less `core.space_memberships`; Space-scoped `core.roles` + `core.principal_role_assignments`; M2-00 P4 precondition | `contracts/database/v1/core-schema.sql:101-122,148-170,213-302`; `crates/kernel/src/pdp.rs:250-284`; `docs/phase-2/m1/M1-05-core-integration-contracts.md:871-951`; `docs/phase-2/m1/gap-analysis/M1-01-integration-gap-analysis.md:134-152` |
| 6 | Authorization | `core.space_policies`, `core.roles`, `core.permissions`, `core.role_permissions`, `core.delegation_grants`; single PEP `enforce_pep` with three-state `Allow`/`Deny`/`RequireApproval`; separate `audit_pool` | `contracts/database/v1/core-schema.sql:173-189,213-325`; `crates/kernel/src/pdp.rs:534-560,584-614`; `crates/contracts/src/authz.rs:115-161`; `crates/kernel/src/audit.rs:100-140`; `M1-01-core-implementation-audit.md:165,193-196` |
| 7 | Event Infrastructure | `core.outbox_events`; `runtime.outbox_consumer_receipts`; embedded Tokio Dispatcher; at-least-once receipts, retry, dead letter and retention | `contracts/database/v1/core-schema.sql:410-435`; `migrations/0004_wave3_outbox_dispatch.sql:9-38`; `crates/kernel/src/outbox/repository.rs:68-107`; `crates/kernel/src/outbox/consumer.rs:5-25`; `docs/phase-2/m1/M1-07-domain-events.md:57-89`; `M1-01-core-implementation-audit.md:166-167,197-198` |
| 8 | Audit | `core.audit_logs` append-only with 365-day hot retention; `runtime.audit_archive_batches`; allowed audit in transaction, denied and approval audit through dedicated `audit_pool` | `contracts/database/v1/core-schema.sql:369-407,459`; `migrations/0005_wave4_audit_retention.sql:27-67`; `crates/kernel/src/audit.rs:100-140`; `crates/kernel/src/outbox/repository.rs:68-107`; `M1-01-core-implementation-audit.md:168,199` |
| 9 | Configuration | `core.space_configurations`; typed bounded environment configuration with `SecretString` redaction; `GAP-013` is `Resolved` | `contracts/database/v1/core-schema.sql:197-210`; `apps/server/src/config.rs:17-156,215-238`; `docs/decisions/0010-self-hosted-bootstrap-and-pre-auth-boundary.md`; `docs/phase-2/m1/gap-analysis/M1-01-integration-gap-analysis.md:299-317`; `M1-01-core-implementation-audit.md:172,202` |

Boundary details for the nine responsibilities:

- **Identity** uses one typed principal model with exactly three kinds
  (`human | agent | service`) and separates credentials from the principal row.
  There is no `User` or `UserId` type in the codebase
  (`M1-01-core-implementation-audit.md:160`).
- **Tenancy** combines a typestate transaction wrapper, transaction-local
  setting readback, fail-closed row-level security and composite foreign keys
  (`contracts/database/v1/core-schema.sql:462-579`). Unset or empty
  `app.current_tenant_id` yields `NULL` in the RLS predicate and denies.
- **Organization** is a first-class tenant-scoped entity with a closed
  `active|suspended|archived` lifecycle. Only organization-level configuration
  is missing, and it is deliberately absent because it has no consumer
  (`GAP-003`, `Resolved`).
- **Resource** is a generic index with an open lowercase `resource_kind` (up to
  64 characters) and scope-consistent columns. It has no domain-specific or
  external-reference column, so Community registers its eight resource kinds
  without altering `core.resources` (`M1-01-core-implementation-audit.md:163`).
- **Membership** is split by design: organization membership carries a fixed
  `member_role`, while `core.space_memberships` deliberately has no role
  column. Space roles are Space-scoped `core.roles` plus
  `core.principal_role_assignments`. M2-00 P4 must add the assignment `DELETE`
  grant and make the Space-scope RBAC query require
  `core.space_memberships.status = 'active'` (`GAP-005`, `GAP-006`).
- **Authorization** is a single server-side PEP/PDP. Phase 1 evidence shows
  explicit-deny precedence, single-hop non-amplifying delegation and agent
  high-risk approval (`crates/contracts/src/authz.rs:115-161`,
  `crates/domain-authz/src/pdp.rs:64-76`, `M1-01-core-implementation-audit.md:165,194-196`).
  The 25 Community capabilities are not yet registered; registration is M2-00
  P4 (`GAP-006`).
- **Event Infrastructure** writes the allowed audit row and outbox row in the
  same transaction and dispatches through an embedded Tokio loop in
  `apps/server`; `jixia-kernel` itself has no Tokio dependency (ADR 0011).
  Consumers deduplicate through `runtime.outbox_consumer_receipts`
  (`crates/kernel/src/outbox/consumer.rs:5-25`).
- **Audit** is append-only: `jixia_app` has update and delete revoked on
  `core.audit_logs` (`contracts/database/v1/core-schema.sql:459`) and a trigger
  rejects mutation (`:397-407`). Hot retention is 365 days and archive batches
  are controlled by the privileged `jixia_audit_retention` role
  (`migrations/0005_wave4_audit_retention.sql:67`, `:100-169`).
- **Configuration** separates bounded Space configuration
  (`core.space_configurations`) from typed environment configuration loaded once
  at startup and validated fail-fast (`apps/server/src/config.rs:17-156,215-238`).
  Secrets use `SecretString`; there is no untyped settings bucket in Core.

## Core non-responsibilities

Decision criterion: a capability belongs to Core only if it is (a) a shared
invariant needed across domains or the platform, (b) part of the frozen
identity, tenancy, membership, authorization, resource, audit, outbox or
configuration substrate, and (c) safer when enforced in one central point.
Everything else belongs to a business domain or a future runtime domain.

The following 15 business capabilities are explicitly not owned by Core:

| # | Capability not owned by Core | Rightful owner | Decision criterion |
|---|---|---|---|
| 1 | Organization-level configuration | Deliberately omitted (`GAP-003`) | No consumer; adding it would duplicate Community settings |
| 2 | Community profile, slug, lifecycle and visibility synchronization | Community (`community` submodule) | Community-specific business behavior and state |
| 3 | `CommunitySettings` value object and settings evolution | Community (`community` submodule) | Domain-specific controlled value object, not a generic Core setting |
| 4 | Categories and forum structure | Community (`forum` submodule) | Domain-owned content organization |
| 5 | Topics, posts and comments | Community (`forum` submodule) | Domain aggregates and state machines |
| 6 | Reactions and follows | Community (`interaction` submodule) | Domain interaction semantics |
| 7 | Attachment metadata and binary storage pipeline | Community metadata; M5 for binary storage | Metadata is domain data; object storage is a deferred infrastructure concern |
| 8 | Reports and moderation action history | Community (`moderation` submodule) | Domain governance records and append-only history |
| 9 | In-app notification projection and read state | Community (`notification` submodule) | v1 recipient-scoped projection; standalone multi-channel Notification Domain is future |
| 10 | Knowledge assets, indexing, retrieval and graph state | Future Knowledge Domain | Separate bounded context, designated read-only/event consumer |
| 11 | Agent runs, tool execution, prompts and LLM orchestration | Future Agent Runtime (M6, `GAP-015`) | Runtime domain requiring its own persistence and ADR |
| 12 | Plugin manifests, hooks, sandboxing and plugin runtime | Future Plugin Runtime (deferred, ADR 0024) | Explicitly deferred; extension points only in M1 |
| 13 | Workflow definitions, triggers and execution | Future Workflow Runtime | Separate runtime domain consuming committed events |
| 14 | UI layouts, navigation, forms and presentation state | Experience Layer (M7) | Presentation concern; no business logic or authorization |
| 15 | Domain-specific search, ranking and analytics projections | Owning domain or future read model | Derived domain logic; Core keeps only resource index and audit truth |

## Request context and security boundary

### Unforgeable trust chain

Every request follows this trust chain:

```text
Authentication
  -> Principal Resolution
  -> Trusted Tenant Resolution
  -> Request Context
  -> Authorization (Core PEP/PDP)
  -> Application Service
```

- Authentication verifies the bearer token or session through
  `AuthService::authenticate`; the authenticated session is inserted into Axum
  request extensions by `tenant_auth` (`apps/server/src/middleware.rs:26-46`).
- Principal resolution loads the typed principal by `PrincipalId`; the client
  never supplies the authoritative principal or tenant identifier.
- Trusted tenant resolution comes from the authenticated session or the
  `systemBearerAuth` bootstrap boundary, never from a request body, query
  parameter or client header.
- Request context is a typed view over the authenticated session; its fields
  are private or immutable for callers, and a forged struct literal must fail to
  compile.
- Authorization executes synchronously through Core PEP/PDP with current
  membership, role, policy and delegation state.
- The application service executes inside one `PgTenantTx`, using gateway
  ports for Core reads and writes.

### Logical fields

| Logical field | Type | Source of truth | Current status |
|---|---|---|---|
| `tenant_id` | `TenantId` | Authenticated session or system tenant resolution | Verified in `TenantContext` (`crates/kernel-boundary/src/lib.rs:79-100`) |
| `actor_principal_id` | `PrincipalId` | Authenticated principal | Verified in `TenantContext` |
| `session_id` | `UuidString` | `runtime.auth_sessions` | Verified in `AuthenticatedSession` (`crates/kernel/src/auth/mod.rs:36-41`) |
| `principal` | `Principal` | `core.principals` | Verified in `AuthenticatedSession` |
| `purpose` | `SystemPurpose` | System bearer bootstrap path | Verified in `SystemContext` (`crates/kernel-boundary/src/lib.rs:109-131`) |
| `correlation_id` | `UuidString` | Server-generated per request | Pending M2-00 P3 (`GAP-008`); absent from `AuthenticatedSession` and `SystemContext::new` returns `None` |

### Verified Phase 1 state

The following facts are the current codebase state and must not be described as
already unified:

- `TenantContext` is implemented with private fields `tenant_id` and
  `actor_principal_id` and a `compile_fail` doctest rejects struct-literal
  forging (`crates/kernel-boundary/src/lib.rs:62-77,79-100`).
- `SystemContext` exists for `systemBearerAuth` operations with `purpose` and
  optional `correlation_id`; `SystemContext::new` sets `correlation_id: None`
  (`crates/kernel-boundary/src/lib.rs:109-131`, and system middleware uses
  `SystemContext::new(SystemPurpose::TenantProvisioning)` at
  `apps/server/src/middleware.rs:48-60`).
- `AuthenticatedSession` contains `context: TenantContext`, `session_id` and
  `principal`; it has no correlation field
  (`crates/kernel/src/auth/mod.rs:36-41`).
- There is no production `RequestContext` struct in `crates/` or `apps/`.
  `M1-03` defines a planned borrowing view over `AuthenticatedSession`
  (`docs/phase-2/m1/M1-03-domain-model.md:20-70`); that is a design draft, not
  current code.
- `Problem.trace_id` is hardcoded to `None` in the HTTP error mapper
  (`apps/server/src/problem.rs:164-172`, specifically `:171`).
- Correlation identifiers are generated locally at write points, not shared
  per request: `crates/kernel/src/outbox/repository.rs:75-76`,
  `crates/kernel/src/pdp.rs:742`, and `crates/kernel/src/auth/mod.rs:121`.
- The known gap is recorded as `GAP-008`, owned by `M2-00 P3`
  (`docs/phase-2/m1/gap-analysis/M1-01-integration-gap-analysis.md:194-212`,
  `docs/phase-2/m1/M1-10-architecture-review.md:87`).

### Planned M2-00 P3 state

The target state is a contract, not current behavior:

- `apps/server` middleware generates exactly one server-side UUIDv7
  `correlation_id` per request and stores it on `AuthenticatedSession`; it never
  accepts a client-supplied correlation header (`M1-05:832-869`).
- `AuthenticatedSession` gains `correlation_id: UuidString`; `Problem.trace_id`
  is populated as `Some(correlation_id.to_string())`.
- The same value is written to every allowed, denied and approval audit row and
  to every outbox event produced for that request, including all three
  Create-Community audit/outbox pairs (`M1-01-core-implementation-audit.md:533-542`).
- `RequestContext` remains a borrowing view over the session and principal
  until implementation evidence exists (`M1-03:20-70`). No unlanded field is
  described as a verified Phase 1 capability.

### Security red lines

1. **Never accept client-supplied Principal or Tenant identifiers.** Tenant and
   actor identity come from the authenticated session or trusted system
   resolution; request JSON, query parameters and client headers are untrusted
   (`apps/server/src/middleware.rs:26-46`, `M1-05:834-869`).
2. **Always verify resource ownership and scope.** A caller may act only on a
   resource whose tenant, Space, ownership and visibility check passes; composite
   foreign keys and RLS are backstops, not substitutes for application checks
   (`M1-06:310-332`; `contracts/database/v1/core-schema.sql:462-579`).
3. **Never rely on UI-only authorization.** Every operation, including list
   trimming, executes through the single Core PEP/PDP with three-state decisions
   and explicit-deny precedence (`crates/kernel/src/pdp.rs:534-560,584-614`;
   `M1-06:334-373`).
4. **Require explicit principal identity for async jobs, System Tasks, Agents
   and Plugins.** No implicit or anonymous service actor may perform business
   writes. `SystemContext` is restricted to `systemBearerAuth` bootstrap and
   provisioning paths (`crates/kernel-boundary/src/lib.rs:109-131`); agents are
   `PrincipalKind::Agent` with the high-risk approval gate; future plugin
   actions must carry an explicit principal and capability.
5. **Events never replace authorization.** A consumer re-evaluates current
   membership, role, policy and data scope before acting; an event is only an
   integration fact (`M1-07:196-211`, `M1-05:628-715`).
6. **Keep governance audit isolated.** `Deny` and `RequireApproval` roll back
   the main transaction and write governance audit through the dedicated
   `audit_pool`; Community never duplicates denial audit
   (`crates/kernel/src/pdp.rs:597-618`, `crates/kernel/src/audit.rs:100-140`).
7. **Generate correlation identifiers server-side.** A correlation identifier
   must never be trusted from a client header; the target design generates one
   UUIDv7 per request and propagates it to response, audit and outbox
   (`M1-05:832-869`).
8. **Forbid context forgery and escape hatches.** Private context fields, the
   `TenantTxGuard` typestate and `compile_fail` doctests prevent forged
   contexts; `unsafe`, lint allows, production `unwrap()`/`expect()` and direct
   `sqlx` in `apps/server` are statically rejected (`Cargo.toml:50-52`,
   `scripts/verify_contracts.py:2710-2915`, `deny.toml:5-11`).

## Related documents

- [M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md)
- [M1-02-A: Domain Overview](M1-02-domain-overview.md#jixia-os-five-layer-domain-architecture)
- [M1-02-C: Community Domain Boundary](M1-02-community-boundary.md#community-positioning)
- [M1-02-D: Domain Ownership and Data Boundary](M1-02-domain-ownership.md#postgresql-19-database-boundary)
- [M1-02-E: Context Map and Cross-Domain Interaction](M1-02-context-map.md#three-way-gateway-reconciliation)
- [M1-02-G: Architecture Decisions](M1-02-architecture-decisions.md#decision-overview)
- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md#17-m1-01-acceptance-decision)
- [M1-05 Core Integration Contracts](../M1-05-core-integration-contracts.md#m2-00-core-prerequisites-interfaces)
