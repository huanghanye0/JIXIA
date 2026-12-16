# Membership, Roles and Role Assignments

Membership connects a principal to an organization or a space. Roles and
permissions are tenant-scoped and assigned through explicit role assignments.

## Membership entities

### Organization membership

- Table: `core.organization_memberships`
- Identifier type: `MembershipId` with prefix `mbr_`.
- Fields: `id`, `tenant_id`, `organization_id`, `principal_id`, `member_role`,
  `status`, `created_at`, `updated_at`, `version`.
- `member_role` values: `owner`, `admin`, `member`.
- Composite foreign keys bind `(tenant_id, organization_id)` and
  `(tenant_id, principal_id)` so both ends must exist in the same tenant.

### Space membership

- Table: `core.space_memberships`
- Identifier type: `MembershipId` with prefix `mbr_`.
- Fields: `id`, `tenant_id`, `space_id`, `organization_id`, `principal_id`,
  `status`, `created_at`, `updated_at`, `version`.
- Composite foreign keys bind `(tenant_id, space_id)`,
  `(tenant_id, organization_id)` and `(tenant_id, principal_id)`.
- A space membership is always organization-qualified because spaces always
  belong to organizations.

### Membership state machine

Applies to both organization and space memberships.

| Current | Allowed next | Terminal |
|---|---|---|
| `invited` | `active`, `revoked` | no |
| `active` | `suspended`, `left`, `revoked` | no |
| `suspended` | `active`, `left`, `revoked` | no |
| `left` | none | yes |
| `revoked` | none | yes |

Every forbidden transition returns `INVALID_STATE_TRANSITION`.

## Roles and permissions

### Roles

- Table: `core.roles`
- Identifier type: `RoleId` with prefix `rol_`.
- `scope_kind` is one of `tenant`, `organization`, `space` and must match the
  scope columns exactly:

| `scope_kind` | `organization_id` | `space_id` |
|---|---|---|
| `tenant` | `NULL` | `NULL` |
| `organization` | required | `NULL` |
| `space` | required | required |

- The same three-way rule is a SQL check constraint, a JSON Schema conditional
  rule and a Rust DTO validation.

### Permissions

- Table: `core.permissions`
- Identifier type: `PermissionId` with prefix `prm_`.
- `capability_id` must match
  `^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$`.
- `risk_level` is `low`, `medium`, `high` or `critical`.
- `UNIQUE (tenant_id, capability_id)` freezes one permission per capability in
  a tenant.

### Role permissions

`core.role_permissions` is a tenant-qualified join table with primary key
`(tenant_id, role_id, permission_id)` and composite foreign keys to roles and
permissions. It has no independent identifier.

### Principal role assignments

- Table: `core.principal_role_assignments`
- Identifier type: `RoleAssignmentId` with prefix `asn_`.
- Fields: `id`, `tenant_id`, `principal_id`, `role_id`, `scope_kind`,
  `organization_id`, `space_id`, `created_at`, `updated_at`, `version`.
- The same `scope_kind` three-branch check and composite foreign keys to
  principals, roles, organizations and spaces apply.

## Invariants

- Every membership and assignment is tenant scoped; composite foreign keys make
  cross-tenant references structurally impossible.
- Removing access is represented by `left` or `revoked`, never by physical
  deletion.
- Roles narrow capabilities through assignments; space policies can further
  deny or require approval as defined in
  [authorization-and-capability.md](authorization-and-capability.md).
- Effective capabilities from role assignments are intersected with delegation
  attenuation in the PDP.

## Related contracts and tests

- Schemas: `contracts/schemas/v1/organization-membership.schema.json`,
  `space-membership.schema.json`, `role.schema.json`,
  `permission.schema.json`, `principal-role-assignment.schema.json`.
- PBT: membership state machine property in `crates/contracts/tests/pbt.rs`.
- RLS: `contracts/database/v1/verify-rls.sql` seeds one membership per tenant
  and verifies isolation on all membership, role, permission and assignment
  tables.
