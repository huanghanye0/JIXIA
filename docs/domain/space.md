# Space

A space is the collaboration container inside an organization. Spaces never
exist outside an organization: `core.spaces.organization_id` is `NOT NULL` by
decision D1.

## Space entity

- Table: `core.spaces`
- Identifier type: `SpaceId` with prefix `spc_`.
- Fields: `id`, `tenant_id`, `organization_id`, `slug`, `name`, `visibility`,
  `status`, `created_at`, `updated_at`, `deleted_at`, `version`.
- `UNIQUE (tenant_id, organization_id, slug)` keeps slugs stable inside an
  organization for the lifetime of the tenant.
- `FOREIGN KEY (tenant_id, organization_id) REFERENCES core.organizations
  (tenant_id, id)` prevents cross-tenant and orphan references.

## Visibility (D2)

| Value | Meaning in Phase 1 |
|---|---|
| `private` | Readable only through explicit policies or membership grants. |
| `organization` | Readable by active members of the owning organization. |
| `public` | Tenant-scoped public: readable by any active authenticated principal of the same tenant. |

Anonymous access is forbidden in Phase 1. A `public` space still requires
`bearerAuth`, still executes under `app.current_tenant_id`, and is still
trimmed by tenant row level security. A principal from another tenant receives
no rows at stage 1 and a not-found or forbidden result at the API boundary.

## Soft delete and slug retention

Deletion is logical: `status = 'deleted'` with `deleted_at` set. The row and
slug are never physically removed, so a deleted space URL cannot be hijacked by
a new space with the same slug. Deleted spaces are terminal and rejected by the
PDP with `Deny(SpaceDeleted)` even if policies would otherwise allow access.

## Space state machine

| Current | Allowed next | Terminal |
|---|---|---|
| `active` | `archived`, `deleted` | no |
| `archived` | `active`, `deleted` | no |
| `deleted` | none | yes |

Illegal transitions return `INVALID_STATE_TRANSITION`.

## Space policies

Policies attach to a space and have three effects:

| Effect | PDP behavior |
|---|---|
| `allow` | Grants the capability when no explicit deny matches. |
| `deny` | Explicit deny always wins over allow and require_approval. |
| `require_approval` | Returns `RequireApproval` until a human/authorized approver permits the action. |

Each policy optionally narrows its target with `principal_id` and/or
`principal_kind` and always names a three-segment `capability_id`. The DTO
schema is `contracts/schemas/v1/space-policy.schema.json`; the database check
enforces the capability pattern and effect enumeration.

## Space configuration

`core.space_configurations` stores space settings with optimistic locking:

- `version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1)`.
- `UNIQUE (tenant_id, space_id)` gives each space one configuration row.
- `require_approval_for_high_risk` defaults to `true`, so agent actions flagged
  as high risk pass through the approval gate by default.
- `allow_agent_autonomy` defaults to `false`.
- `PUT /api/v1/spaces/{space_id}/configuration` requires the current `version`;
  a mismatch returns `412 PRECONDITION_FAILED` with code
  `PRECONDITION_FAILED`.

## Deletion and retention

Spaces are archived or soft-deleted, never dropped. Archived and deleted rows
remain for audit, resource references and security trimming. See
[ADR 0009](../decisions/0009-archival-retention-and-audit-redaction.md).

## Related contracts

- Schemas: `contracts/schemas/v1/space.schema.json`,
  `space-policy.schema.json`, `space-configuration.schema.json`.
- Authorization model:
  [authorization-and-capability.md](authorization-and-capability.md).
- RLS checks: `contracts/database/v1/verify-rls.sql`.
- ADRs:
  [ADR 0002](../decisions/0002-multi-tenant-quad-defense-isolation.md),
  [ADR 0008](../decisions/0008-personal-organization-and-public-space-boundaries.md).
