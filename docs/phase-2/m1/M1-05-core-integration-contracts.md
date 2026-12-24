# M1-05: Core Integration Contracts

## Deliverables and scope

This document delivers M1-06 (Core Integration Contracts) for Task M1-05. It
defines the eight Rust port traits that connect the Community bounded context
to Core, the atomic `PgTenantTx` transaction boundary, PEP denial and approval
handling through the independent `audit_pool`, and the concrete M2-00 Core
prerequisite interface drafts. It introduces no production code.

Related records: [ADR-M1-003](../../decisions/0015-community-delegates-membership-to-core.md),
[ADR-M1-005](../../decisions/0017-core-authorization-single-enforcement-point.md),
[ADR-M1-011](../../decisions/0023-community-modular-monolith-boundary.md) and
[ADR-M1-010](../../decisions/0022-community-events-via-core-outbox.md).

## Gateway overview

The port traits live in `crates/domain-community/src/ports/` and are
implemented by `crates/kernel/src/community/gateways.rs`. Domain code depends
only on the traits and `jixia_contracts`/`jixia_kernel_boundary` types; it
never receives a `sqlx` connection. `jixia-kernel` provides the only SQLx
implementations and owns the `PgTenantTx` lifetime.

Shared port vocabulary:

```rust
use jixia_contracts::{
    AnyEntityId, ApprovalRequestId, AuditLogId, CapabilityId, Decision, EntityType,
    ErrorCode, EventId, EventOperation, OrganizationId, PrincipalId, PrincipalKind,
    PrincipalStatus, ResourceId, ResourceKind, ResourceRef, ResourceScope, ResourceStatus,
    RoleId, SpaceId, SpaceStatus, TenantId, UuidString, Visibility,
};

/// Implemented by the kernel's PgTenantTx wrapper so domain ports stay IO-free.
pub trait TenantScopedTx {
    fn tenant_id(&self) -> TenantId;
    fn actor_principal_id(&self) -> PrincipalId;
}

/// Per-write attribution passed to every mutating gateway/helper.
pub struct WriteAttribution<'a> {
    pub delegated_by_principal_id: Option<PrincipalId>,
    pub correlation_id: &'a UuidString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommunityError {
    Denied { code: ErrorCode, detail: &'static str },
    ApprovalRequired { approval_request_id: ApprovalRequestId },
    NotFound { detail: &'static str },
    Validation { field: &'static str, detail: &'static str },
    Conflict { detail: &'static str },
    PreconditionFailed { detail: &'static str },
    Internal,
}
```

Gateway matrix:

| Gateway | Direction | Core tables touched | Transaction requirement |
|---|---|---|---|
| `PrincipalContextGateway` | read | `core.principals` | Same `PgTenantTx` for write attribution |
| `OrganizationGateway` | read | `core.organizations` | Same `PgTenantTx` |
| `SpaceGateway` | read/write | `core.spaces` | Same `PgTenantTx`; `*_in_tx` prerequisite |
| `MembershipGateway` | read/write | `core.space_memberships`, `core.roles`, `core.permissions`, `core.role_permissions`, `core.principal_role_assignments` | Same `PgTenantTx`; M2-00 P4 helpers and assignment `DELETE` grant |
| `AuthorizationGateway` | decision | PEP/PDP tables read; denial audit via `audit_pool` | Consumes `PgTenantTx` |
| `ResourceGateway` | write/read | `core.resources` | Same `PgTenantTx`; `*_in_tx` prerequisites for register and status update |
| `AuditGateway` | write | `core.audit_logs`, `core.outbox_events` | Same `PgTenantTx` |
| `OutboxGateway` | write | `core.outbox_events` | Same `PgTenantTx` |

The Community layer must never call SQL against `core.*` outside these eight
gateway implementations and must never write `core.*` tables directly from
submodule repositories.

Port signature convention: the drafts below use `async fn` for readability,
but the workspace denies all warnings, and `async fn` in an effectively public
trait triggers the `async_fn_in_trait` lint. The implementation in
`crates/domain-community` must therefore declare these as
`fn method(...) -> impl Future<Output = Result<...>> + Send` (RPITIT), or keep
the port trait crate-private. No `#[allow(...)]` is permitted. Port value
types come only from `jixia-contracts` and `jixia-kernel-boundary`; the
domain crate has no direct `uuid` dependency, so identifiers use
`UuidString`/`AnyEntityId` and never `uuid::Uuid`.

## PrincipalContextGateway

Resolves the authenticated actor and validates referenced principals. It
never trusts client-supplied tenant or principal identifiers other than the
resource identifiers validated by the request DTO.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrincipalSnapshot {
    pub principal_id: PrincipalId,
    pub kind: PrincipalKind,
    pub status: PrincipalStatus,
    pub display_name: String,
}

pub trait PrincipalContextGateway {
    async fn load_actor<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        actor: PrincipalId,
    ) -> Result<PrincipalSnapshot, CommunityError>;

    async fn ensure_principals_active<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        principals: &[PrincipalId],
    ) -> Result<(), CommunityError>;

    async fn load_principals<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        principals: &[PrincipalId],
    ) -> Result<Vec<PrincipalSnapshot>, CommunityError>;
}
```

Contract rules:

- `load_actor` runs under tenant RLS in the current `PgTenantTx`; a missing
  cross-tenant principal returns `CommunityError::NotFound` and never reveals
  existence.
- `ensure_principals_active` checks every referenced owner, member, author or
  recipient is `active`; suspended or revoked principals fail with
  `CommunityError::Validation`.
- `delegated_by_principal_id` is not accepted by these methods; it is derived
  by `AuthorizationGateway` from active single-hop `core.delegation_grants`
  exactly as `crates/kernel/src/pdp.rs:498-504` does.

## OrganizationGateway

Validates the owning organization of a new Community or Community Space.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrganizationRef {
    pub id: OrganizationId,
    pub status: jixia_contracts::OrganizationStatus,
}

pub trait OrganizationGateway {
    async fn load_active_organization<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        organization_id: OrganizationId,
    ) -> Result<OrganizationRef, CommunityError>;
}
```

Contract rules:

- The organization must exist in the current tenant and be `active`; archived
  or suspended organizations return `CommunityError::Conflict` on creation and
  `CommunityError::NotFound` on cross-tenant lookup.
- The gateway uses `FOR SHARE` on the organization row when creating a
  Community so the organization cannot be archived concurrently while a child
  Space is being created, matching the L1 lock rules in M1-04.

## SpaceGateway

Creates and mutates the Core Space bound one-to-one to a Community. The
underlying Core functions in `crates/kernel/src/space_service.rs` currently
own their transactions; the M2-00 `*_in_tx` prerequisite moves the shared
logic behind this gateway.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCommunitySpace {
    pub organization_id: OrganizationId,
    pub slug: jixia_contracts::Slug,
    pub name: String,
    pub visibility: Visibility,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceRef {
    pub id: SpaceId,
    pub organization_id: OrganizationId,
    pub visibility: Visibility,
    pub status: SpaceStatus,
}

pub trait SpaceGateway {
    async fn create_space_in_tx<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        detail: WriteAttribution<'_>,
        space_id: SpaceId,
        request: NewCommunitySpace,
    ) -> Result<SpaceRef, CommunityError>;

    async fn lock_space_for_share<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        space_id: SpaceId,
    ) -> Result<SpaceRef, CommunityError>;

    async fn lock_space_for_mutation<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        space_id: SpaceId,
    ) -> Result<SpaceRef, CommunityError>;

    async fn update_visibility_in_tx<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        detail: WriteAttribution<'_>,
        space_id: SpaceId,
        visibility: Visibility,
    ) -> Result<SpaceRef, CommunityError>;

    async fn transition_status_in_tx<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        detail: WriteAttribution<'_>,
        space_id: SpaceId,
        next: SpaceStatus,
    ) -> Result<SpaceRef, CommunityError>;
}
```

Contract rules:

- Every mutating `SpaceGateway`, `MembershipGateway`, `ResourceGateway`,
  `AuditGateway` and `OutboxGateway` call takes `WriteAttribution` (the latter
  two carry the correlation id on their own request structs), which carries
  the PDP-derived `delegated_by_principal_id` and the request
  `correlation_id`. Implementations must not accept either value from a
  client request.
- `create_space_in_tx` validates the organization through Core rules, inserts
  into `core.spaces`, inserts the default `core.space_configurations` row
  (`require_approval_for_high_risk = TRUE`, `allow_agent_autonomy = FALSE`)
  exactly as `crates/kernel/src/space_service.rs:429-443` does, and never
  modifies `core.spaces` from Community SQL. Omitting the configuration row
  would silently disable the Agent high-risk `RequireApproval` policy.
- Each `*_in_tx` helper writes exactly one allow audit/outbox pair for its
  Core entity: `create_space_in_tx` writes `space.created` and
  `register_resource_in_tx` writes `resource.created`, using
  `WriteAttribution` for the delegated-by and correlation values. Helpers
  never write idempotency records; the public Core service or the Community
  orchestrator owns the idempotency record. No helper writes duplicate
  audit/outbox entries.
- `lock_space_for_share` uses `FOR SHARE`; `lock_space_for_mutation` uses
  `FOR NO KEY UPDATE` matching `crates/kernel/src/space_service.rs:123-150`.
- `transition_status_in_tx` delegates to the frozen Core Space state machine
  (`crates/contracts/src/state.rs:78-85`): `active -> archived`, `archived ->
  active`, `active -> deleted`, `archived -> deleted`; illegal pairs fail with
  `CommunityError::Conflict`.
- A Space cannot be physically deleted while bound to a Community because
  `communities_space_fk` is `ON DELETE RESTRICT`; lifecycle uses status
  transitions only.

## MembershipGateway

Owns Community member and role operations while delegating membership truth
to Core. Because `core.space_memberships` has no role column
(`contracts/database/v1/core-schema.sql:148-170`), roles are Space-scoped
`core.roles` rows and assignments in `core.principal_role_assignments`.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommunityRoleName {
    Owner,
    Admin,
    Moderator,
    Member,
}

impl CommunityRoleName {
    pub const fn role_name(self) -> &'static str {
        match self {
            Self::Owner => "community_owner",
            Self::Admin => "community_admin",
            Self::Moderator => "community_moderator",
            Self::Member => "community_member",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceRoleAssignment {
    pub role_id: RoleId,
    pub principal_id: PrincipalId,
    pub role_name: CommunityRoleName,
}

pub trait MembershipGateway {
    async fn is_active_space_member<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        space_id: SpaceId,
        principal_id: PrincipalId,
    ) -> Result<bool, CommunityError>;

    async fn ensure_active_space_member<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        detail: WriteAttribution<'_>,
        space_id: SpaceId,
        organization_id: OrganizationId,
        principal_id: PrincipalId,
    ) -> Result<jixia_contracts::MembershipId, CommunityError>;

    async fn leave_space<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        detail: WriteAttribution<'_>,
        space_id: SpaceId,
        principal_id: PrincipalId,
    ) -> Result<(), CommunityError>;

    async fn ensure_space_role<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        detail: WriteAttribution<'_>,
        space_id: SpaceId,
        organization_id: OrganizationId,
        role_name: CommunityRoleName,
    ) -> Result<RoleId, CommunityError>;

    async fn assign_space_role<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        detail: WriteAttribution<'_>,
        space_id: SpaceId,
        organization_id: OrganizationId,
        principal_id: PrincipalId,
        role_name: CommunityRoleName,
    ) -> Result<SpaceRoleAssignment, CommunityError>;

    async fn revoke_space_role<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        detail: WriteAttribution<'_>,
        space_id: SpaceId,
        principal_id: PrincipalId,
        role_name: CommunityRoleName,
    ) -> Result<(), CommunityError>;

    async fn list_active_role_holders<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        space_id: SpaceId,
        role_name: CommunityRoleName,
    ) -> Result<Vec<PrincipalId>, CommunityError>;
}
```

Contract rules:

- `ensure_active_space_member` follows the frozen `MembershipStatus` state
  machine (`crates/contracts/src/state.rs:87-104`), where `left` and `revoked`
  are terminal: an existing `invited` or `suspended` row is transitioned to
  `active` (`invited -> active`, `suspended -> active`); if the principal has
  no non-terminal row, a new `core.space_memberships` row is inserted with
  `status = 'invited'` and immediately transitioned to `active` in the same
  transaction, using the two legal steps instead of resurrecting a terminal
  row. `organization_id` is copied from `core.spaces.organization_id`. The
  gateway never writes a duplicate membership table in `community` and never
  issues `UPDATE ... SET status = 'active'` against a `left` or `revoked` row.
- `ensure_space_role` finds or creates a `core.roles` row with
  `scope_kind = 'space'`, the Space `organization_id` and `space_id`, and the
  exact `community_*` name.
- `assign_space_role` and `revoke_space_role` manage
  `core.principal_role_assignments` with matching three-branch scope columns.
  `revoke_space_role` deletes the exact `(tenant_id, principal_id, role_id,
  scope_kind = 'space', organization_id, space_id)` row; this requires the
  M2-00 P4 `DELETE` grant on `core.principal_role_assignments`, because the
  frozen Phase 1 grants give `jixia_app` only `SELECT, INSERT, UPDATE`
  (`contracts/database/v1/core-schema.sql:438-459`).
- `ensure_space_role` also binds the 25 Community capabilities to the four
  `community_*` roles through `core.permissions` and `core.role_permissions`
  in the same transaction (`bind_role_permissions_in_tx`, M2-00 P4). Without
  that binding every Community capability check returns
  `Deny(CapabilityNotGranted)`.
- `leave_space` transitions membership to `left` or `revoked` and deletes the
  principal's Space-scoped role assignments in the same transaction; rows are
  never deleted from `core.space_memberships`. `list_active_role_holders`
  joins active memberships and Space-scoped assignments in ascending
  principal UUID order.
- The M2-00 P4 grant and the additional PDP hardening (space-scope explicit
  RBAC counts only when an active `core.space_memberships` row exists) are
  both required; either alone would leave a revocation bypass.
- Community never writes `core.roles` names outside the four frozen
  `community_*` names.

## AuthorizationGateway

The only authorization entry point for Community use cases. It wraps Core PEP
and PDP (`crates/kernel/src/pdp.rs:534-637`) and consumes the transaction so a
`Deny` or `RequireApproval` decision always rolls back the main transaction and
persists governance audit through the dedicated `audit_pool`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommunityAuthorizationRequest {
    pub capability_id: CapabilityId,
    pub action: &'static str,
    pub resource_kind: ResourceKind,
    pub resource_id: Option<UuidString>,
    pub scope: ResourceScope,
}

pub struct AuthorizedTx<Tx: TenantScopedTx> {
    pub tx: Tx,
    pub delegated_by_principal_id: Option<PrincipalId>,
}

pub trait AuthorizationGateway {
    type Tx: TenantScopedTx;

    async fn authorize(
        &self,
        tx: Self::Tx,
        request: CommunityAuthorizationRequest,
    ) -> Result<AuthorizedTx<Self::Tx>, CommunityError>;

    async fn authorize_batch(
        &self,
        tx: &mut Self::Tx,
        requests: &[CommunityAuthorizationRequest],
    ) -> Result<Vec<Decision>, CommunityError>;

    async fn trim_visible(
        &self,
        tx: &mut Self::Tx,
        requests: &[CommunityAuthorizationRequest],
    ) -> Result<Vec<bool>, CommunityError>;
}
```

Contract rules:

- `authorize` passes the current transaction to the PEP, which evaluates the
  PDP against the authenticated actor, current Space status, policies,
  structural and explicit capabilities and single-hop delegations.
- On `Decision::Deny`, the implementation rolls back the main transaction,
  writes the governance denial audit through `PgGovernanceAuditSink` on the
  independent `audit_pool`, and returns `CommunityError::Denied` with
  `ErrorCode::Forbidden` or `ErrorCode::NotFound` for `DenyReason::SpaceDeleted`
  (matching `crates/kernel/src/pdp.rs:571-582`).
- On `Decision::RequireApproval`, the implementation rolls back the main
  transaction, atomically creates `runtime.approval_requests`, emits
  `approval_request.created` and writes the `require_approval` audit row
  through `audit_pool`, then returns `CommunityError::ApprovalRequired`.
  Community code must not write a second denial or approval audit row.
- `authorize_batch` is the stage 2 check for already SQL-filtered candidates;
  it returns decisions without committing any content write.
- `trim_visible` is a convenience wrapper returning the allow bit per request
  in original order, preserving the `ChunkedVisiblePage` rule that hidden items
  never enter a cursor
  (`crates/domain-authz/src/pdp.rs:78-113`).
- No async event, cache or projection may replace this call.

## ResourceGateway

Registers Community entities in `core.resources` and resolves `ResourceRef`
values. `core.resources` has no `external_ref` or `domain` column, so the
gateway uses the existing columns and returns the new `ResourceId`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceRegistration {
    pub resource_kind: ResourceKind,
    pub organization_id: OrganizationId,
    pub space_id: SpaceId,
    pub display_name: String,
    pub status: ResourceStatus,
}

pub trait ResourceGateway {
    async fn register_in_tx<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        detail: WriteAttribution<'_>,
        registration: ResourceRegistration,
    ) -> Result<ResourceId, CommunityError>;

    async fn update_status_in_tx<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        detail: WriteAttribution<'_>,
        resource_id: ResourceId,
        status: ResourceStatus,
    ) -> Result<(), CommunityError>;

    async fn resolve_ref<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        resource_id: ResourceId,
    ) -> Result<ResourceRef, CommunityError>;
}
```

Contract rules:

- Community registers `resource_kind` values from the eight-kind set in M1-06
  (`community`, `category`, `topic`, `post`, `comment`, `attachment`, `report`,
  `notification`) with `resource_scope = 'space'`; the existing Core
  `resource_kind` CHECK and `is_valid_resource_kind`
  (`crates/contracts/src/primitives.rs:95-97`) already accept them.
- `register_in_tx` performs the same validations as
  `crates/kernel/src/resource_service.rs:279-415` but inside the caller's
  transaction through the M2-00 `*_in_tx` extraction.
- Lookup by resource name uses the existing `ResourceRef`/`ResourceScope`
  contract; Community does not add a column to `core.resources`.
- Cross-tenant resource identifiers resolve to `CommunityError::NotFound`.

## AuditGateway

Records a Community aggregate allowed write with its allow audit row and
outbox event in the caller's transaction. It wraps
`record_allowed_write_attributed` (`crates/kernel/src/outbox/repository.rs:68-107`)
so the business row, `decision = 'allow'` audit row, `event_id` linkage and
outbox row commit or roll back together.

```rust
pub struct AllowedCommunityWrite<'a> {
    pub event_type: &'static str,
    pub entity_type: EntityType,
    pub entity_id: AnyEntityId,
    pub operation: EventOperation,
    pub resource_kind: &'a str,
    pub resource_id: Option<UuidString>,
    pub correlation_id: UuidString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedWriteRecord {
    pub event_id: EventId,
    pub audit_log_id: AuditLogId,
    pub correlation_id: UuidString,
}

pub trait AuditGateway {
    async fn record_allowed_write_attributed<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        write: AllowedCommunityWrite<'_>,
        delegated_by_principal_id: Option<PrincipalId>,
    ) -> Result<AllowedWriteRecord, CommunityError>;
}
```

Contract rules:

- `record_allowed_write_attributed` is called only after `authorize` returned
  `Allow` and after all business rows are written; it writes both the allow
  audit row and the outbox event through one Core helper invocation. Core
  `*_in_tx` helpers write their own Core-entity pair; Community orchestration
  must not duplicate those pairs.
- Phase 1 `record_allowed_write_attributed`
  (`crates/kernel/src/outbox/repository.rs:68-107`) returns `EventId` and uses
  the request-independent correlation value it generates internally. The
  M2-00 P3 extended helper
  `record_allowed_write_attributed_with_correlation` accepts the request
  `correlation_id` and returns `AllowedWriteRecord { event_id, audit_log_id,
  correlation_id }`; `AuditLogId` is generated inside the helper and currently
  discarded. Until P3 lands, `AllowedWriteRecord.audit_log_id` is populated by
  that extended helper only.
- `action` is exactly the two-segment `event_type`; Phase 1 binds
  `core.audit_logs.action` to `event_type.as_str()`
  (`crates/kernel/src/outbox/repository.rs:75,99`). Use a valid two-segment
  event such as `community.updated` for the owner-transfer write. A distinct
  three-segment audit action would require an M2-00 overload with an
  independent `action` argument, which is not part of M1.
- `reason_code` is `authz.allow`, `decision` is `allow`; `resource_kind`
  identifies the Community entity kind and `resource_id` carries the Community
  entity identifier when the target resource row is already registered.
- `delegated_by_principal_id` comes only from `AuthorizedTx`.
- It never records `deny` or `require_approval`; those are PEP responsibilities.
- `core.audit_logs` has no metadata column; no extra JSON is attached to audit
  rows (`contracts/database/v1/core-schema.sql:369-384`).

## OutboxGateway

Validates and writes Community outbox events. It exists for secondary or
derived events that are not the single primary allowed write recorded by
`AuditGateway`, and to centralize strict event validation.

```rust
pub struct CommunityOutboxEvent<'a> {
    pub event_type: &'static str,
    pub entity_type: EntityType,
    pub entity_id: AnyEntityId,
    pub operation: EventOperation,
    pub actor_principal_id: Option<PrincipalId>,
    pub correlation_id: UuidString,
    pub hop_count: u8,
    pub causation_id: Option<UuidString>,
}

pub trait OutboxGateway {
    async fn write_event<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        event: CommunityOutboxEvent<'_>,
    ) -> Result<EventId, CommunityError>;

    async fn enqueue_derived_event<Tx: TenantScopedTx>(
        &self,
        tx: &mut Tx,
        parent_event_id: EventId,
        event_type: &'static str,
        entity_type: EntityType,
        entity_id: AnyEntityId,
        operation: EventOperation,
    ) -> Result<EventId, CommunityError>;
}
```

Contract rules:

- `event_type` must match the two-segment lowercase snake_case rule
  (`crates/contracts/src/primitives.rs:84-93`); PascalCase or three-segment
  names are rejected before SQL.
- `event_version` is always `1` and `hop_count` is in `0..=8`; `write_event`
  rejects out-of-range values with `CommunityError::Validation`.
- `enqueue_derived_event` locks the parent outbox row with `FOR NO KEY UPDATE`
  and delegates to `crates/kernel/src/outbox/repository.rs:109-210`, inheriting
  correlation and causation and rejecting derivation at `hop_count = 8`.
- Events are written only in the same `PgTenantTx` as an already authorized
  allowed write. They never encode authorization decisions.

## Transaction boundary

All writes for one Community command share a single `PgTenantTx`. There is no
distributed transaction and no compensation step.

```mermaid
sequenceDiagram
    autonumber
    participant C as Client
    participant H as Axum Handler
    participant O as Community Orchestrator (crates/kernel/src/community)
    participant T as PgTenantTx
    participant A as AuthorizationGateway / Core PEP
    participant P as Dedicated audit_pool
    participant D as PostgreSQL 19
    C->>H: HTTP request + Idempotency-Key
    H->>O: Execute Community use case
    O->>T: PgTenantTx::begin(pools, TenantContext)
    T->>D: begin + SET LOCAL app.current_tenant_id + verify
    O->>A: authorize(tx, capability, scope)
    A->>T: evaluate PDP on current tx connection
    alt Decision::Allow
        A-->>O: AuthorizedTx with delegated_by_principal_id
        O->>T: L0 pg_advisory_xact_lock business key
        O->>T: L1 core parents FOR SHARE / FOR NO KEY UPDATE
        O->>T: L2 community rows FOR NO KEY UPDATE in fixed order
        O->>T: write Community business rows
        O->>T: SpaceGateway / MembershipGateway / ResourceGateway in same tx
        O->>T: AuditGateway.record_allowed_write_attributed
        T->>D: INSERT business + core.audit_logs allow + core.outbox_events
        O->>T: OutboxGateway derived events if required
        O->>T: commit
        T->>D: COMMIT
        H-->>C: Success DTO or ListResponse
    else Decision::Deny
        A->>T: rollback main transaction
        A->>P: persist governance deny audit (independent tx)
        P->>D: INSERT core.audit_logs decision=deny COMMIT
        A-->>H: CommunityError::Denied (403 or 404)
        H-->>C: RFC 9457 Problem
    else Decision::RequireApproval
        A->>T: rollback main transaction
        A->>P: insert runtime.approval_requests + outbox + require_approval audit
        P->>D: COMMIT
        A-->>H: CommunityError::ApprovalRequired
        H-->>C: RFC 9457 Problem with approval detail
    end
```

Create-Community atomic sequence detail:

1. `PrincipalContextGateway::load_actor` validates the authenticated actor.
2. `AuthorizationGateway::authorize` checks the Core
   `space.lifecycle.manage` capability on the target organization scope and
   confirms tenant-admin or organization manager authority.
3. `OrganizationGateway::load_active_organization` locks the organization row
   with `FOR SHARE`.
4. `SpaceGateway::create_space_in_tx` inserts the bound Space and its default
   `core.space_configurations` row, then writes its own `space.created` allow
   audit/outbox pair with the request `correlation_id` (M2-00 P1).
5. `MembershipGateway` makes the caller an active Space member (via the frozen
   `MembershipStatus` transitions), creates the four `community_*` roles,
   binds the 25 Community capabilities through `core.permissions` and
   `core.role_permissions` (`bind_role_permissions_in_tx`), and assigns the
   owner role.
6. Community inserts `community.communities` with `owner_principal_id`.
7. `ResourceGateway::register_in_tx` registers `core.resources` with
   `resource_kind = 'community'` and `resource_scope = 'space'`, then writes
   its own `resource.created` allow audit/outbox pair with the same
   `correlation_id` (M2-00 P1).
8. `AuditGateway::record_allowed_write_attributed` writes the
   `community.created` allow audit/outbox pair. One Create-Community command
   therefore produces three pairs (`space.created`, `resource.created`,
   `community.created`) sharing one correlation id and one idempotency record;
   no pair is duplicated by a nested helper and its caller.
9. Commit. Any failure rolls back all rows and no partial Community exists.

Rules enforced at the boundary:

- Community must NOT write duplicate denial audit rows; PEP already does.
- `RequireApproval` creates the approval request and audit in `audit_pool`
  after rolling back the main transaction; no Community business row commits.
- Idempotency replay/persist occurs in the same transaction as the mutating
  command; a repeated key returns the stored response, and a different body
  returns `409 IDEMPOTENCY_KEY_CONFLICT` (`crates/kernel/src/idempotency.rs:9-144`).
- List reads use `authorize_batch`/`trim_visible` after stage 1 SQL filtering;
  they never open an independent transaction per candidate row.

## M2-00 Core prerequisites interfaces

Four prerequisite groups are required before Community implementation starts.
They are documented here as interface contracts; M1 changes no Core code.
P1 covers shared-transaction Core helpers, P2 contract identifier/event/cursor
extensions, P3 request correlation propagation, and P4 Core authorization and
role plumbing (role-assignment delete grant, membership-consistent RBAC
lookup, Community capability registration).

### P1: Shared-transaction Core services

Extract transaction-neutral helpers inside `jixia-kernel` while preserving
existing HTTP behavior and `pub(crate)` visibility:

```rust
// crates/kernel/src/space_service.rs (M2-00 draft)
// space_id is generated by the caller so the Topic/Community orchestration can
// reference it before insert; the helper inserts the default
// core.space_configurations row alongside core.spaces.
pub(crate) async fn create_space_in_tx(
    tx: &mut PgTenantTx<'_>,
    actor: &PrincipalSnapshot,
    detail: WriteAttribution<'_>,
    space_id: SpaceId,
    request: SpaceCreateRequest,
) -> Result<Space, KernelError>;

pub(crate) async fn update_space_visibility_in_tx(
    tx: &mut PgTenantTx<'_>,
    actor: &PrincipalSnapshot,
    detail: WriteAttribution<'_>,
    space_id: SpaceId,
    visibility: Visibility,
) -> Result<Space, KernelError>;

pub(crate) async fn transition_space_in_tx(
    tx: &mut PgTenantTx<'_>,
    actor: &PrincipalSnapshot,
    detail: WriteAttribution<'_>,
    space_id: SpaceId,
    next: SpaceStatus,
) -> Result<Space, KernelError>;

// crates/kernel/src/resource_service.rs (M2-00 draft)
pub(crate) async fn register_resource_in_tx(
    tx: &mut PgTenantTx<'_>,
    actor: &PrincipalSnapshot,
    detail: WriteAttribution<'_>,
    registration: ResourceRegistration,
) -> Result<Resource, KernelError>;

pub(crate) async fn update_resource_status_in_tx(
    tx: &mut PgTenantTx<'_>,
    actor: &PrincipalSnapshot,
    detail: WriteAttribution<'_>,
    resource_id: ResourceId,
    status: ResourceStatus,
) -> Result<Resource, KernelError>;

// WriteAttribution is the shared port-level struct defined in Gateway overview.
```

The helper split is deliberate: each `*_in_tx` function owns its row writes,
validation and exactly one allow audit/outbox pair for the Core entity it
touches, using `WriteAttribution` for the delegated-by and correlation values.
Helpers never write idempotency records; the public Core service or the
Community orchestrator owns idempotency persistence. This matches Phase 1
`space_service::create_space` and `resource_service::create_resource`, which
already write one audit row and one outbox event each. Community orchestration
therefore does not duplicate the `space.created` or `resource.created` pair;
`AuditGateway` is used only for Community aggregate writes.

Acceptance for P1: existing public `create_space`, `create_resource` and
update/transition functions delegate to these helpers by beginning one
`PgTenantTx` and calling the helper; the public functions and helpers still
write exactly one audit row and one outbox event per Core entity;
`create_space_in_tx` also inserts the default `core.space_configurations` row;
`update_resource_status_in_tx` exists because Phase 1 `resource_service.rs`
has no status-update path; existing kernel tests remain green;
`PgTenantTx::executor` stays `pub(crate)` and `deny.toml` wrappers stay
unchanged.

### P2: Contract enum, identifier and cursor extensions

```rust
// crates/contracts/src/id.rs (M2-00 draft, prefix list extended from 19 to 30)
// com_ CommunityId, cat_ CategoryId, top_ TopicId, pst_ PostId, cmt_ CommentId,
// rct_ ReactionId, flw_ FollowId, att_ AttachmentId, rpt_ ReportId,
// mod_ ModerationActionId, ntf_ NotificationId

// crates/contracts/src/events.rs (M2-00 draft)
pub enum EntityType {
    // existing 15 variants unchanged
    Community, Category, Topic, Post, Comment, Reaction, Follow,
    Attachment, Report, ModerationAction, Notification,
}

pub enum EventOperation {
    // existing variants unchanged
    Published, Edited, Locked, Added,
}

// crates/contracts/src/pagination.rs (M2-00 draft)
// CursorEntity gains:
//   Community("com"), Category("cat"), Topic("top"), Post("pst"),
//   Comment("cmt"), Reaction("rct"), Follow("flw"), Attachment("att"),
//   Report("rpt"), ModerationAction("mod"), Notification("ntf")
```

Acceptance for P2: identifier JSON Schemas and fixtures cover all 11 new
prefixes; `AnyEntityId` accepts all 30 prefixes and rejects unknown prefixes;
`EventType` remains strictly two segments; `OutboxDispatcher` accepts Community
event payloads once enums are extended; `CursorEntity` tag uniqueness is
checked; three-way differential remains zero drift; `live_differential.ts`
coverage is updated for new OpenAPI paths in the same implementation PR.

### P3: Correlation identifier propagation

```rust
// crates/kernel/src/auth/mod.rs (M2-00 draft)
pub struct AuthenticatedSession {
    pub context: TenantContext,
    pub session_id: UuidString,
    pub principal: Principal,
    pub correlation_id: UuidString,
}

// apps/server/src/middleware.rs (M2-00 draft)
// Generate correlation_id with UuidString::new_v7() once per request when no
// trusted internal correlation identifier is supplied; never trust a client
// header. Store it in AuthenticatedSession.

// apps/server/src/problem.rs (M2-00 draft)
// Problem.trace_id = Some(correlation_id.to_string())

// crates/kernel/src/outbox/repository.rs (M2-00 draft)
// pub(crate) async fn record_allowed_write_attributed_with_correlation(
//     executor: &mut PgConnection,
//     tenant_id: TenantId,
//     actor: &PrincipalSnapshot,
//     delegated_by_principal_id: Option<PrincipalId>,
//     correlation_id: &UuidString,
//     write: AllowedWrite,
// ) -> Result<(EventId, AuditLogId), KernelError>;
//
// The AuditLogId is generated inside the helper and returned instead of being
// discarded, which satisfies AuditGateway::AllowedWriteRecord.
```

Acceptance for P3: every HTTP Problem response carries a non-null `trace_id`;
every allowed audit row and outbox event from one request shares the same
`correlation_id`; denial and approval audit rows written through `audit_pool`
also use the request correlation identifier; no client-supplied tenant or
principal header is trusted.

### P4: Authorization and role plumbing

Community role revocation and Community capability evaluation need Core-side
changes that do not alter the 17 frozen tables:

```sql
-- M2-00 incremental migration applied before migrations/0006_community_schema.sql
GRANT DELETE ON core.principal_role_assignments TO jixia_app;
```

```rust
// crates/kernel/src/membership_service.rs (M2-00 draft)
pub(crate) async fn ensure_active_membership_in_tx(
    tx: &mut PgTenantTx<'_>,
    detail: WriteAttribution<'_>,
    space_id: SpaceId,
    principal_id: PrincipalId,
) -> Result<MembershipId, KernelError>;

pub(crate) async fn leave_space_in_tx(
    tx: &mut PgTenantTx<'_>,
    detail: WriteAttribution<'_>,
    space_id: SpaceId,
    principal_id: PrincipalId,
) -> Result<(), KernelError>;

// crates/kernel/src/rbac_service.rs (M2-00 draft)
pub(crate) async fn ensure_space_role_in_tx(
    tx: &mut PgTenantTx<'_>,
    detail: WriteAttribution<'_>,
    space_id: SpaceId,
    role_name: &str,
) -> Result<RoleId, KernelError>;

pub(crate) async fn bind_role_permissions_in_tx(
    tx: &mut PgTenantTx<'_>,
    detail: WriteAttribution<'_>,
    role_id: RoleId,
    capability_ids: &[CapabilityId],
) -> Result<(), KernelError>;

pub(crate) async fn assign_space_role_in_tx(
    tx: &mut PgTenantTx<'_>,
    detail: WriteAttribution<'_>,
    space_id: SpaceId,
    principal_id: PrincipalId,
    role_id: RoleId,
) -> Result<RoleId, KernelError>;

pub(crate) async fn revoke_role_assignment_in_tx(
    tx: &mut PgTenantTx<'_>,
    detail: WriteAttribution<'_>,
    space_id: SpaceId,
    principal_id: PrincipalId,
    role_id: RoleId,
) -> Result<(), KernelError>;
```

```rust
// crates/domain-authz/src/catalog.rs (M2-00 draft)
// CAPABILITY_CATALOG gains the 25 three-segment Community entries with their
// default_risk and denied_audit_action values.

// crates/domain-authz/src/structural.rs (M2-00 draft)
// SPACE_READ_CAPABILITIES gains community.profile.read so public-Space and
// active-member reads evaluate identically to Core space reads.
// Message notifications are recipient scoped: community.notification.read is
// granted only when the PDP request resource is the caller's own
// notifications scope, never as a Space-wide structural capability.
```

P4 acceptance: `jixia_app` can delete a Space-scoped
`core.principal_role_assignments` row and the grant is asserted by the RLS
verification script; the PDP space-scope RBAC lookup counts explicit
assignments only when `core.space_memberships.status = 'active'` for that
Space (so a revoked member cannot retain capabilities); the 25 Community
capabilities are registered with `CapabilitySpec` entries and
`community.profile.read` is in the public-Space read set; the
`docs/decisions/0015-community-delegates-membership-to-core.md` statement that
no structural built-in list is silently extended is satisfied by making this
an explicit, tested M2-00 change. Existing Phase 1 capability tests stay green.

## Related documents

- [M1-01 Core Implementation Audit](M1-01-core-implementation-audit.md#m2-00-core-prerequisites)
- [M1-02 Domain Boundary](M1-02-domain-boundary.md#inter-module-communication-matrix)
- [M1-04 Database Design](M1-04-database-design.md#lock-ordering-and-concurrency)
- [M1-06 Authorization Design](M1-06-authorization-design.md#role-permission-matrix)
- [M1-07 Domain Events](M1-07-domain-events.md#envelope-alignment)
- [M1-10 Architecture Review](M1-10-architecture-review.md#m2-00-prerequisite-risk-list)
