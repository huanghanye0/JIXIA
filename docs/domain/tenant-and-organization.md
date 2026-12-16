# Tenant and Organization

## Tenant

A tenant is the outermost isolation boundary. Every core row belongs to exactly
one tenant and every SQL session binds `app.current_tenant_id` before touching
tenant data. PostgreSQL 19 row level security is both enabled and forced on
`core.tenants` and the other sixteen core tables; a missing or empty setting
returns zero rows and rejects writes.

- Table: `core.tenants`
- Identifier type: `TenantId` with prefix `tnt_` (UUIDv7 in PostgreSQL domain
  `core.jixia_uuidv7`).
- Fields: `id`, `slug`, `name`, `status`, `allow_self_registration`,
  `created_at`, `updated_at`, `version`.
- `allow_self_registration` defaults to `false`. `POST /api/v1/auth/register`
  returns `403 FORBIDDEN` when the tenant has disabled self registration.
- Tenants are never physically deleted. Archival is logical.

### Tenant state machine

| Current | Allowed next | Terminal |
|---|---|---|
| `active` | `suspended`, `archived` | no |
| `suspended` | `active`, `archived` | no |
| `archived` | none | yes |

Every other pair returns `ContractError::InvalidStateTransition` with code
`INVALID_STATE_TRANSITION` in Rust and `409 CONFLICT` with error code
`INVALID_STATE_TRANSITION` over HTTP.

## Organization

An organization groups spaces and memberships inside a tenant. Decision D1
defines two kinds:

- `personal`: one-to-one with a human principal, created atomically during
  human registration or bootstrap, never independently deleted.
- `standard`: created explicitly inside a tenant.

- Table: `core.organizations`
- Identifier type: `OrganizationId` with prefix `org_`.
- `owner_principal_id` is required for `personal` organizations and enforced by
  `organizations_personal_owner_check`.
- A partial unique index
  `organizations_tenant_personal_owner_unique (tenant_id, owner_principal_id)
  WHERE organization_kind = 'personal'` guarantees at most one personal
  organization per human principal inside a tenant.
- The owner foreign key
  `FOREIGN KEY (tenant_id, owner_principal_id) REFERENCES core.principals
  (tenant_id, id) DEFERRABLE INITIALLY DEFERRED` allows atomic creation of a
  human and personal organization in one transaction while still guaranteeing
  same-tenant integrity.
- `UNIQUE (tenant_id, slug)` keeps slugs unique inside a tenant.

### Organization state machine

| Current | Allowed next | Terminal |
|---|---|---|
| `active` | `suspended`, `archived` | no |
| `suspended` | `active`, `archived` | no |
| `archived` | none | yes |

Personal organizations follow the same states but may only archive when their
owning human is revoked; they cannot be deleted separately. Standard
organizations may be suspended or archived through the lifecycle transition
endpoint.

## Ownership and authorization chain

```text
Tenant (1)
  |-- Organization (N, always tenant scoped)
        |-- Space (N, organization_id NOT NULL)
        |-- OrganizationMembership (N)
  |-- Principal (N, includes human, agent and service)
        |-- Personal Organization (0..1, exactly 1 for each human)
        |-- Credential (N)
        |-- Membership (N, organization and space scopes)
        |-- RoleAssignment (N)
```

There is no `Option<OrganizationId>` authorization branch. A space always has
an organization, and a human always has a personal organization, so ownership
resolution has one deterministic path.

## Deletion, archival and retention

- Tenant archival is the only terminal state; no physical delete endpoint
  exists.
- Organization archival is the only terminal state; personal organizations
  remain archived with their human principal record.
- Archived tenants and organizations retain their rows for audit and referential
  integrity. See
  [ADR 0009](../decisions/0009-archival-retention-and-audit-redaction.md).

## Database enforcement and evidence

- Table DDL: `contracts/database/v1/core-schema.sql` sections
  `core.tenants` and `core.organizations`.
- RLS policy `tenant_isolation` binds both `USING` and `WITH CHECK` to
  `NULLIF(current_setting('app.current_tenant_id', true), '')::uuid`.
- The verification script `contracts/database/v1/verify-rls.sql` seeds two
  tenants and proves tenant A cannot read or write tenant B rows.
- Related contracts: `contracts/schemas/v1/tenant.schema.json` and
  `contracts/schemas/v1/organization.schema.json`.
- Related ADRs:
  [ADR 0002](../decisions/0002-multi-tenant-quad-defense-isolation.md),
  [ADR 0008](../decisions/0008-personal-organization-and-public-space-boundaries.md),
  [ADR 0009](../decisions/0009-archival-retention-and-audit-redaction.md).
