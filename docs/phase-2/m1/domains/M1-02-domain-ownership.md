# M1-02-D: Domain Ownership and Data Boundary

## Scope and traceability

This document covers `JIXIA-M1-02` section 9 (Data Ownership and Database
Boundary Rules). It is Deliverable D of the `JIXIA-M1-02` focused suite and is
indexed by the [M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md).

Baseline: `main @ e24f5f85e16c3c1e9aa1237fb0224a4883ae123207c558c92d6838b7341c12ee`.
The authoritative physical schemas are `core` (17 frozen tables in
`contracts/database/v1/core-schema.sql`), `runtime` (5 tables in migrations
`0002` through `0005`) and `community` (11 planned tables in
`docs/phase-2/m1/M1-04-database-design.md:18-42,55-671`; created by future
`migrations/0006_community_schema.sql` in M2). No `public` tables exist or are
planned (`M1-04-database-design.md:20-22`).

## Complete data ownership matrix

### Core schema tables

| Owner domain | Physical schema/table | Owning capability | Allowed cross-domain access pattern |
|---|---|---|---|
| Core | `core.tenants` | Tenancy | Other domains receive `TenantId` from `TenantContext`; no domain reads or writes the table; tenant provisioning is system-boundary only (`apps/server/src/middleware.rs:48-60`, `crates/kernel/src/identity_service.rs:137-253`) |
| Core | `core.principals` | Identity | Domains reference `PrincipalId` through `PrincipalContextGateway`; never store `UserId` or query this table directly (`M1-05`: `docs/phase-2/m1/M1-05-core-integration-contracts.md:85-132`) |
| Core | `core.organizations` | Organization | Read through `OrganizationGateway`; Community stores `organization_id` but delegates validation and lifecycle to Core (`M1-05:133-161`) |
| Core | `core.principal_credentials` | Identity | Authentication service only; never exposed to domains, DTOs or events |
| Core | `core.organization_memberships` | Membership | Core membership and authorization services only; Community uses `MembershipGateway` for Space membership and never duplicates organization membership |
| Core | `core.spaces` | Space | Read and mutate through `SpaceGateway`; Community stores `space_id` and synchronizes visibility through the gateway only (`M1-05:162-255`) |
| Core | `core.space_memberships` | Membership | Read and write through `MembershipGateway`; PDP reads active status; Community owns no member table (`M1-05:256-389`) |
| Core | `core.space_policies` | Authorization | Core authorization only; domains call `AuthorizationGateway`, never evaluate policies themselves (`M1-05:390-457`) |
| Core | `core.space_configurations` | Configuration | Core Space configuration service; domains request typed configuration through Core, never write the table directly |
| Core | `core.roles` | Authorization | `MembershipGateway` and Core RBAC only; Community role names map to Space-scoped rows created through the gateway |
| Core | `core.permissions` | Authorization | Capability catalog and Core RBAC; 25 Community capabilities are registered here by Core in M2-00 P4 |
| Core | `core.role_permissions` | Authorization | Role-to-permission bindings managed by Core RBAC; the only `core` table with a `DELETE` grant for `jixia_app` today (`core-schema.sql:458`) |
| Core | `core.principal_role_assignments` | Authorization and Membership | Read by PDP and written through `MembershipGateway`; `jixia_app` currently lacks `DELETE` (M2-00 P4 precondition, `GAP-005`) |
| Core | `core.delegation_grants` | Authorization | Core delegation management and PDP only; single-hop non-amplifying grants; Community never writes the table |
| Core | `core.resources` | Resource | `ResourceGateway` only; Community registers eight resource kinds and never queries or mutates the table directly (`M1-05:458-511`, `M1-06:78-111`) |
| Core | `core.audit_logs` | Audit | Allowed writes through `AuditGateway` and `record_allowed_write_attributed` in the caller transaction; denied/approval audit through PEP `audit_pool`; read requires `audit.log.read`; append-only (`M1-05:512-577`) |
| Core | `core.outbox_events` | Event Infrastructure | `OutboxGateway` writes in the owning transaction; embedded dispatcher reads pending rows; consumers receive envelopes and never query arbitrary rows directly (`M1-05:578-627`) |

### Runtime schema tables

| Owner domain | Physical schema/table | Owning capability | Allowed cross-domain access pattern |
|---|---|---|---|
| Core | `runtime.auth_sessions` | Identity and Authentication | `AuthService` only; produces `AuthenticatedSession` extensions; no domain queries the table (`migrations/0002_wave0_runtime_support.sql:59-91`) |
| Core | `runtime.idempotency_keys` | HTTP and Kernel Idempotency | Public Core service or Community orchestrator persists and replays inside the command transaction; domains never share idempotency rows (`crates/kernel/src/idempotency.rs:9-144`) |
| Core | `runtime.approval_requests` | Authorization and Governance | Created by Core PEP through the `audit_pool` for `RequireApproval`; read through the approval API; Community never writes approval rows (`migrations/0003_wave2_approval_requests.sql:1-55`) |
| Core | `runtime.outbox_consumer_receipts` | Event Infrastructure | Consumer protocol claims receipts inside its own tenant transaction through `try_claim_consumer_receipt`; no direct cross-domain receipt mutation (`migrations/0004_wave3_outbox_dispatch.sql:9-38`, `crates/kernel/src/outbox/consumer.rs:5-25`) |
| Core | `runtime.audit_archive_batches` | Audit Retention | Privileged `jixia_audit_retention` role only; `jixia_app` has no access; domains never read or write archive batches (`migrations/0005_wave4_audit_retention.sql:27-67`) |

### Community schema tables

| Owner domain | Physical schema/table | Owning submodule | Allowed cross-domain access pattern |
|---|---|---|---|
| Community | `community.communities` | `community` | Other Community submodules use the read-only Community query contract; Core dependencies go through `SpaceGateway`, `OrganizationGateway`, `ResourceGateway`, `AuditGateway` and `OutboxGateway`; external domains consume events or authorized Community APIs |
| Community | `community.categories` | `forum` | Read through `forum` query contracts; external reads only through authorized Community APIs; no cross-schema joins |
| Community | `community.topics` | `forum` | Read and write through `forum` application services; `moderation` changes state only through `forum`; other domains consume committed events or authorized read APIs |
| Community | `community.posts` | `forum` | Read and write through `forum` application services; no direct access from `interaction`, `moderation` or external domains |
| Community | `community.comments` | `forum` | Read and write through `forum` application services; one-level parent reference is owned by `forum` |
| Community | `community.reactions` | `interaction` | Read and write through `interaction`; target existence and visibility are verified through the owning submodule contract; no cross-domain access |
| Community | `community.follows` | `interaction` | Read and write through `interaction`; uniqueness and target checks belong to `interaction`; no cross-domain access |
| Community | `community.attachments` | `attachment` | Metadata access through `attachment`; content submodules query metadata through a declared contract; binary storage is M5 deferred (`GAP-016`) |
| Community | `community.reports` | `moderation` | Intake and review through `moderation`; external authorized reads only through Community APIs; no direct content-table mutation |
| Community | `community.moderation_actions` | `moderation` | Append-only through `moderation`; `jixia_app` has no update or delete; external consumers use events or authorized read APIs |
| Community | `community.notifications` | `notification` | Recipient-scoped in-app projection; read through `community.notification.read` for the authenticated recipient only; future standalone Notification Domain consumes events and never writes this table in v1 |

### Future-domain assets

These assets are planned or deferred and have no table or production code in
the M1 baseline. The physical schema names below are target owners, not current
migrations.

| Owner domain | Physical schema/table | Status | Allowed cross-domain access pattern |
|---|---|---|---|
| Knowledge Domain | Planned Knowledge Asset (`knowledge.*`); no table exists in M1 | `Provisional / Deferred` (`D-09`); no Knowledge module or table exists in M1-01 | Downstream read-only consumer of committed Community events and authorized Community query APIs; own authorization and redaction; zero bidirectional dependency; future ADR required before schema creation |
| Agent Runtime | Planned Agent Execution persistence (`agent_runs`); no table exists in M1 (`GAP-015`) | `Provisional / Deferred` to M6 | Agents act as `PrincipalId` with `PrincipalKind::Agent` through Core gateways/PDP; runtime execution state is owned by Agent Runtime; no direct Community table writes; future ADR required (`GAP-015`) |
| Plugin Runtime | Planned Plugin Manifest and hook registry; no table exists in M1 | `Deferred` by ADR 0024 | Extension points are Events, Capabilities and Resource Registry only; no direct database writes; any runtime requires a superseding ADR |
| Standalone Notification Domain | Planned Notification Delivery and preference tables; no table exists in M1 | `Provisional / Deferred` (`D-10`) | Consumes committed events after commit with idempotent receipts; owns delivery state and channels; must not read Community content without its own authorization; v1 `community.notifications` remains Community-owned |

## Six data access principles

1. **Owner writes only.** A domain or submodule writes only its owned tables
   through its own repositories and application services. No other module
   executes `INSERT`, `UPDATE` or `DELETE` against those tables.
2. **No cross-domain direct mutation.** Mutations that affect another domain
   use that domain's public command API or gateway port. Core state is mutated
   only through Core services; Community state is mutated only through
   Community application services.
3. **Public Query API or read-only projection.** Cross-domain reads use a
   declared query contract, a typed DTO, or a read-only projection built from
   committed events. Ad-hoc SQL, cross-schema views and shared repositories are
   forbidden.
4. **Asynchronous event synchronization.** Side effects that do not require a
   synchronous answer cross the boundary through `core.outbox_events` written
   in the same transaction as the business write. Consumers deduplicate with
   `runtime.outbox_consumer_receipts`, re-read current state and re-authorize.
5. **Business-rule guards stay with the owner.** State machines, ownership,
   visibility, membership status, settings caps, risk and approval rules are
   validated by the owning domain or Core PEP/PDP at execution time. Events and
   projections never become authorization or validation authority.
6. **Foreign keys do not replace domain boundaries.** Composite foreign keys
   and RLS protect referential and tenant integrity; they are not an interface
   and do not grant a domain permission to read or write another domain's
   table. Every cross-domain call still passes a gateway or public query
   contract.

## PostgreSQL 19 database boundary

### Three-schema isolation

| Schema | Table count | Ownership | Current status |
|---|---|---|---|
| `core` | 17 frozen tables | Core | Implemented and hash-locked to `contracts/database/v1/core-schema.sql` (`migrations/0001_core_schema.sql`) |
| `runtime` | 5 tables | Core runtime infrastructure | Implemented in `migrations/0002` through `0005` |
| `community` | 11 planned tables | Community | Designed in M1-04; migration `0006_community_schema.sql` is M2 work |

The source draft's `core_*` and `community_*` naming examples map to separate
PostgreSQL 19 schemas with logical table names: the logical
`community_communities` is physically `community.communities`, and so on
(`M1-04-database-design.md:18-42`). The mapping is one-to-one; no logical name
creates a second table, and no `public` schema table is permitted
(`M1-04-database-design.md:20-22`). `core` is frozen; M1-02 and M2 must not
alter its 17 tables.

### Four-layer tenant isolation

The tenancy defense has four independent layers (ADR 0002, ADR 0018,
ADR 0021):

1. **Typestate transaction binding:** all Community writes begin with
   `PgTenantTx` bound to a `TenantContext`
   (`crates/kernel/src/tenant_tx.rs:108-150`,
   `crates/kernel-boundary/src/lib.rs:133-197`). A raw connection cannot be
   passed to a tenant-scoped repository (`compile_fail` doctest at
   `crates/kernel-boundary/src/lib.rs:150-165`).
2. **Transaction-local tenant setting:** `PgTenantTx::begin` executes
   `SELECT set_config('app.current_tenant_id', $1, true)` and verifies the
   stored value before returning (`crates/kernel/src/tenant_tx.rs:108-127`).
3. **Fail-closed row-level security:** all 17 `core` tables and all 5 `runtime`
   tables enable and force RLS with a `tenant_isolation` policy
   (`contracts/database/v1/core-schema.sql:462-579`; migrations `0002` through
   `0005`). The 11 planned `community` tables must do the same; when the setting
   is unset or empty, `NULLIF` yields `NULL` and access fails closed
   (`M1-04-database-design.md:792-810`).
4. **Composite ownership foreign keys:** every parent reference includes
   `tenant_id`, for example `(tenant_id, space_id)`, `(tenant_id, community_id,
   topic_id, post_id)` and `(tenant_id, principal_id)`
   (`contracts/database/v1/core-schema.sql` per table;
   `M1-04-database-design.md:674-701,812-816`). A cross-tenant identifier fails
   the foreign key even if RLS is bypassed by a defect.

### Lock ordering and FOR NO KEY UPDATE

Community writes extend the Phase 1 global lock order:

| Level | Lock | Scope |
|---|---|---|
| L0 | `pg_advisory_xact_lock` on a SHA-256 business key | Idempotency key, resource registry key, Community mutation scope (`crates/kernel/src/locks.rs:25-36`) |
| L1 | `FOR SHARE` on `core.organizations`, `core.spaces`, `core.principals`; `FOR NO KEY UPDATE` only when mutating the parent row | Core parent validation and Space/Principal updates |
| L2 | `FOR NO KEY UPDATE` in fixed order `community.communities -> community.categories -> community.topics -> community.posts -> community.comments -> community.reports` | Community aggregates |

Never acquire an L2 lock before the required L1 parent locks; never use
`FOR UPDATE` on a Community row referenced by child foreign keys; lock two
principals only in ascending UUID order (`crates/kernel/src/locks.rs:83-93`).
Owner transfer follows strict L0 -> L1 -> L2 and re-verifies owner and version
under the L2 lock (`M1-04-database-design.md:843-872`; `M1-06:251-303`).

### Cross-schema and cross-module prohibitions

- No cross-schema views and no ad-hoc joins joining `community.*` and `core.*`
  (ADR 0006). Cross-domain data is obtained through gateway ports or authorized
  query APIs.
- No cross-module direct table writes: Community submodules may not write one
  another's tables, and no Community code may write `core.*` outside the eight
  gateway implementations (`M1-05:71-73`).
- No direct SQLx access from the pure domain crate; avoid `sqlx` in
  `crates/domain-community`, `axum` outside `apps/server`, and
  `jixia_kernel::sqlx` anywhere in `apps/server` production sources
  (`deny.toml:5-11`, `scripts/verify_contracts.py:2710-2915`).
- No shared repository across contexts. A repository belongs to one owning
  module and is reached only through its public application service or a
  declared read contract.

### Cross-organization Space binding

`core.spaces` has `UNIQUE (tenant_id, id)` and
`UNIQUE (tenant_id, organization_id, slug)` but no
`UNIQUE (tenant_id, organization_id, id)`
(`contracts/database/v1/core-schema.sql:136-139`). A pure foreign key therefore
cannot prove that the Community `organization_id` matches the bound Space's
`organization_id`. The invariant is enforced by the
`communities_space_organization_check` trigger on `community.communities`
(`M1-04-database-design.md:696`), which must be delivered with `GAP-004` under
`M2-00 P1` (`M1-05:725-797`; `M1-01-core-implementation-audit.md:493-516`).
`core.spaces` remains frozen and gains no new unique key in M1-02.

### jixia_app role constraints

- `jixia_app` is `NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS LOGIN`
  (`contracts/database/v1/core-schema.sql:14`).
- In `core`, `jixia_app` has `USAGE`, `SELECT` and `INSERT` on all tables,
  `UPDATE` on an explicit allowlist, `DELETE` only on `core.role_permissions`,
  and `REVOKE UPDATE, DELETE ON core.audit_logs FROM jixia_app`
  (`contracts/database/v1/core-schema.sql:437-459`).
- `jixia_app` currently lacks `DELETE` on `core.principal_role_assignments`;
  the additive grant `GRANT DELETE ON core.principal_role_assignments TO
  jixia_app` is a M2-00 P4 precondition and must be asserted in
  `contracts/database/v1/verify-rls.sql` when it lands (`GAP-005`,
  `M1-05:871-951`, `M1-01-core-implementation-audit.md:544-563`).
- `jixia_app` has no access to `runtime.audit_archive_batches`; only
  `jixia_audit_retention` holds `SELECT, INSERT, UPDATE` there
  (`migrations/0005_wave4_audit_retention.sql:66-67`).
- In the planned `community` schema, `jixia_app` receives `USAGE`,
  `SELECT, INSERT` on all tables and `UPDATE` only on the eight mutable tables
  (`communities`, `categories`, `topics`, `posts`, `comments`, `attachments`,
  `reports`, `notifications`), plus `DELETE` only on `reactions` and `follows`;
  `moderation_actions` remains append-only with no update or delete grant
  (`M1-04-database-design.md:818-841`).
- `jixia_outbox_worker` keeps only the grants defined in migration `0004`
  (`SELECT, DELETE` on `core.outbox_events` and
  `runtime.outbox_consumer_receipts`, with no direct table ownership).

## Related documents

- [M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md)
- [M1-02-B: Core Domain Boundary](M1-02-core-boundary.md#nine-core-responsibilities)
- [M1-02-C: Community Domain Boundary](M1-02-community-boundary.md#community-business-ownership)
- [M1-02-E: Context Map and Cross-Domain Interaction](M1-02-context-map.md#cross-domain-interaction-design)
- [M1-02-F: Module Dependency Rules and Enforcement](M1-02-module-dependency-rules.md#dependency-rules)
- [M1-02-G: Architecture Decisions](M1-02-architecture-decisions.md#d-14-data-access-rules)
- [M1-04 Database Design](../M1-04-database-design.md#tenant-isolation-and-privileges)
- [M1-05 Core Integration Contracts](../M1-05-core-integration-contracts.md#gateway-overview)
- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md#17-m1-01-acceptance-decision)
