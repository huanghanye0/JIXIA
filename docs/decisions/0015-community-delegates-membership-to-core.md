# ADR 0015: Community Delegates Membership to Core

- Status: Accepted
- Date: 2026-12-23
- Deciders: JIXIA Architecture Group
- Supersedes: none
- M1 Reference: ADR-M1-003

## Status

Accepted as owner-approved decision M1-D3 Option A. Related ADRs:
[ADR 0014](0014-community-space-one-to-one-mapping.md),
[ADR 0016](0016-principal-as-unified-community-actor.md),
[ADR 0017](0017-core-authorization-single-enforcement-point.md) and
[ADR 0021](0021-postgresql-composite-ownership-constraints.md).

## Context

Community roles are `Owner`, `Admin`, `Moderator` and `Member`. Phase 1
implements space membership in `core.space_memberships`
(`contracts/database/v1/core-schema.sql:148-170`) with columns `id`, `tenant_id`,
`space_id`, `organization_id`, `principal_id`, `status`, `created_at`,
`updated_at`, `version`. That table has **no `role` or `member_role` column**;
it records boolean presence through `status` values
`invited|active|suspended|left|revoked`. `core.organization_memberships` only
allows `member_role IN ('owner','admin','member')`
(`contracts/database/v1/core-schema.sql:106`) and is not space scoped.

Space-scoped roles are modeled in `core.roles` with `scope_kind = 'space'`
(`contracts/database/v1/core-schema.sql:213-237`) and assigned through
`core.principal_role_assignments` (`contracts/database/v1/core-schema.sql:272-302`).
`crates/domain-authz/src/structural.rs:22-45` holds structural capability sets,
while `crates/kernel/src/pdp.rs:265-305` unions structural and explicit DB RBAC
capabilities across tenant, organization and space scopes.

## Decision

- Community membership authority stays in Core. Community does not create a
  `community.community_memberships` table and does not duplicate membership
  rows.
- A principal is a Community member when it has an `active` row in
  `core.space_memberships` for the Community's bound `space_id` and belongs to
  the same tenant.
- The four Community roles are provisioned as Space-scoped rows in
  `core.roles` with `scope_kind = 'space'`, `organization_id NOT NULL`,
  `space_id NOT NULL` and names exactly `community_owner`, `community_admin`,
  `community_moderator`, `community_member`. They are assigned to principals
  through `core.principal_role_assignments` with the matching space scope.
- Role-to-capability bindings use `core.permissions` and
  `core.role_permissions` with the 25 three-segment Community capability IDs in
  `docs/phase-2/m1/M1-06-authorization-design.md`. M2-00 prerequisite P4
  explicitly registers those 25 `CapabilitySpec` entries and adds
  `community.profile.read` to the public-Space structural read set; no
  structural built-in capability list is silently extended in Phase 1 code,
  and the change is tested rather than implicit.
- `community.communities.owner_principal_id` remains the domain ownership
  anchor. It must always equal the principal holding the active
  `community_owner` role. Owner transfer is a seven-step atomic transaction
  defined in M1-06 and never merely rewrites `created_by`.
- Removing a member transitions `core.space_memberships.status` to `left` or
  `revoked` and deletes the matching Space-scoped rows in
  `core.principal_role_assignments` in the same `PgTenantTx`; no hard deletion
  of membership rows occurs. Deletion requires the M2-00 P4 grant
  `GRANT DELETE ON core.principal_role_assignments TO jixia_app`, because the
  frozen Phase 1 grants give `jixia_app` only `SELECT, INSERT, UPDATE`
  (`contracts/database/v1/core-schema.sql:438-459`). M2-00 also hardens the
  PDP so Space-scope explicit assignments count only while an `active`
  `core.space_memberships` row exists.
- Re-adding a principal whose membership is terminal (`left` or `revoked`)
  inserts a new `core.space_memberships` row and transitions it
  `invited -> active`; it never resurrects a terminal row.
- Creating a Community provisions the Space, the owner's active Space
  membership, the four `core.roles` rows (idempotently reusable per Space) and
  the owner role assignment in the same `PgTenantTx` as the Community row.

## Consequences

- Core PDP evaluates Community authorization with the same machinery as Core
  Space authorization, including explicit deny, single-hop delegation
  attenuation and the Agent high-risk `RequireApproval` gate.
- `POST /api/v1/authz/check` and
  `GET /api/v1/spaces/{space_id}/memberships` remain authoritative observable
  interfaces for Community membership state.
- A Community role cannot exist without a Core role, role assignment and active
  membership; drift is prevented by transaction boundaries and verification
  tests rather than synchronization jobs.
- Space member CRUD endpoints in Phase 1
  (`GET/POST /api/v1/spaces/{space_id}/memberships` and the membership
  transitions route) accept role assignment through the generic role
  assignment API; v1 Community member administration delegates to these Core
  routes through `MembershipGateway`, and dedicated Community member endpoints
  are a later milestone.
- Because `core.space_memberships` has no role column, queries for a
  Community role must join `core.principal_role_assignments` and `core.roles`;
  the schema design includes covering indexes for this join.

## Evidence

- `contracts/database/v1/core-schema.sql:148-170` shows `core.space_memberships`
  has no role column.
- `contracts/database/v1/core-schema.sql:213-237` defines space-scoped
  `core.roles` with `scope_kind = 'space'`.
- `contracts/database/v1/core-schema.sql:272-302` defines
  `core.principal_role_assignments` with space-scope columns and composite FKs.
- `crates/domain-authz/src/structural.rs:22-170` shows the existing structural
  capability sets and how space member and visibility affect reads.
- `crates/kernel/src/pdp.rs:208-245` shows `load_structural_capabilities`
  derives `space_member` from active membership and `tenant_admin` from the
  tenant role.
- `docs/plan/phase-1-evidence.md` records the frozen membership state machine
  and full 62-operation live differential coverage.

## Alternatives

- **A `community.community_memberships (role)` table owned by Community
  (Option B):** rejected because it violates `ADR-M1-003`, duplicates
  membership truth, bypasses Core PDP role derivation and creates dual-write
  drift with `core.space_memberships`.
- **Adding a `role` column to `core.space_memberships`:** rejected because the
  17 core tables are frozen and role semantics already belong to
  `core.roles` + `core.principal_role_assignments`.
- **Encoding Community roles in `core.organization_memberships.member_role`:**
  rejected because organization membership is organization scoped, not Space
  or Community scoped, and only allows `owner|admin|member`.
