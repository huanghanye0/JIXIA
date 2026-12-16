# ADR 0008: Personal Organization and Public Space Boundaries

- Status: Accepted
- Date: 2026-12-16
- Deciders: JIXIA Architecture Group
- Supersedes: none

## Status

Accepted as decisions D1 and D2.

## Context

Two ownership questions otherwise create optional branches that spread through
authorization code. First, whether a human can exist without an organization.
Second, whether a `public` space is visible anonymously or only inside a
tenant. Optional organization identifiers and anonymous public reads both
increase the attack surface and weaken tenant isolation.

## Decision

### D1: implicit personal organization

- Every human principal is created atomically with exactly one non-deletable
  `personal` organization.
- `core.organizations.organization_kind` is `personal` or `standard`.
- A personal organization requires `owner_principal_id IS NOT NULL`; the
  partial unique index on `(tenant_id, owner_principal_id) WHERE
  organization_kind = 'personal'` enforces one personal organization per human.
- The owner foreign key is deferrable initially deferred so the human and
  personal organization can be inserted in one transaction.
- `core.spaces.organization_id` is always `NOT NULL`; authorization has one
  ownership path with no `Option<OrganizationId>` branch.
- A personal organization is archived only together with its owning human's
  revocation and is never independently deleted.

### D2: tenant-scoped public visibility

- `core.spaces.visibility` is `private`, `organization` or `public`.
- In Phase 1, `public` means readable by any authenticated active principal of
  the same tenant. Anonymous read access is not supported.
- RLS and tenant-prefixed indexes still apply to `public` spaces; visibility
  never crosses a tenant boundary.
- Space deletion is logical (`status = 'deleted'`); the slug is retained and
  never released, preventing link hijacking.

## Consequences

- Registration and bootstrap must create the human, personal organization and
  owner membership atomically.
- Authorization never needs a branch for missing organization context.
- Public space reads still require `bearerAuth` and tenant binding.
- Archived personal organizations remain in place and cannot be dropped.

## Evidence

- The four-layer tenant isolation held under 1,000 concurrent cross-tenant
  probes with zero leakage, confirming that tenant-scoped public visibility
  remains isolated under RLS (see
  [ADR 0002](0002-multi-tenant-quad-defense-isolation.md)).
- `contracts/database/v1/core-schema.sql` encodes the partial unique personal
  owner index, the personal owner check, the deferrable owner foreign key and
  the non-null `spaces.organization_id`.
- `contracts/database/v1/verify-rls.sql` proves cross-tenant reads and writes
  fail closed across `core.organizations` and `core.spaces`.

## Alternatives

- **Optional personal organization:** rejected; every ownership and permission
  query would need an optional branch and a fallback behavior.
- **Anonymous public spaces:** rejected for Phase 1; anonymous traffic bypasses
  principal status checks and expands the unauthenticated surface beyond four
  health and auth operations.
- **Deleting spaces physically:** rejected; slug reuse enables link hijacking
  and breaks resource references.
- **Separate personal workspace table:** rejected; duplicate ownership models.
