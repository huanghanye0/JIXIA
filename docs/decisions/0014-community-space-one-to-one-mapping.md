# ADR 0014: Community to Space One-to-One Mapping

- Status: Accepted
- Date: 2026-12-23
- Deciders: JIXIA Architecture Group
- Supersedes: none
- M1 Reference: ADR-M1-002

## Status

Accepted as owner-approved decision M1-D1 Option A. Related ADRs:
[ADR 0013](0013-community-bounded-context.md),
[ADR 0015](0015-community-delegates-membership-to-core.md),
[ADR 0018](0018-community-owned-business-data-schema.md) and
[ADR 0021](0021-postgresql-composite-ownership-constraints.md).

## Context

A Community needs a security and membership boundary. Phase 1 `core.spaces` is
frozen (`contracts/database/v1/core-schema.sql:124-140`) and contains no
`kind` or `space_type` column, but it has `organization_id NOT NULL`,
`visibility` (`private|organization|public`), `status`
(`active|archived|deleted`), `UNIQUE (tenant_id, id)` and a composite FK to
`core.organizations`. The owner specification requires the relationship between
a Community and its Space to be explicit and auditable without modifying the 17
frozen core tables.

Two options were evaluated: storing `space_id` on `community.communities` with
a uniqueness constraint and composite FK, or adding a separate
`community_space_mapping` table. The owner locked Option A on 2026-12-23.

## Decision

- `community.communities` holds `space_id core.jixia_uuidv7 NOT NULL`.
- `community.communities` declares `UNIQUE (tenant_id, space_id)`.
- `community.communities` declares
  `FOREIGN KEY (tenant_id, space_id) REFERENCES core.spaces (tenant_id, id) ON DELETE RESTRICT`.
- No `community.community_space_mapping` table is created in v1.
- The mapping is immutable after creation: no Community endpoint changes
  `space_id`, and `core.spaces` stays owned by Core.
- A Community's `visibility` mirrors `core.spaces.visibility`; updating a
  Community visibility updates the bound Space through the `SpaceGateway` in
  the same `PgTenantTx` so there is one source of truth.
- Community lifecycle transitions synchronize to the bound Space through
  `SpaceGateway` (`archived` and `deleted` map to the frozen Space state
  machine in `docs/domain/space.md`) before the transaction commits.
- Archived and deleted Communities keep their Space binding and slug; rows are
  never physically deleted.

## Consequences

- Exactly one Community can bind a given Space per tenant, and composite FKs
  prevent a Community from pointing at another tenant's Space.
- Listing a Community never needs a mapping join; the Space is a direct FK
  column with a unique index.
- A Space cannot be physically deleted while a Community references it; the
  `ON DELETE RESTRICT` rule and `core.spaces.status = 'deleted'` preserve the
  historical relation.
- If a future version requires one Space to host multiple Communities, a
  migration must drop the unique constraint and add a mapping table; this is
  explicitly a non-goal for M1 and M2.
- Creating a Community will atomically create its Core Space and membership
  bindings in one `PgTenantTx` through the M2-00 `SpaceGateway` in-transaction
  primitive.

## Evidence

- `contracts/database/v1/core-schema.sql:124-140` defines `core.spaces` with
  `id`, `tenant_id`, `organization_id`, `visibility`, `status`, `deleted_at`,
  `UNIQUE (tenant_id, id)` and no `kind` column.
- `scripts/verify_contracts.py:19-37` locks the exact 17 core tables.
- `docs/decisions/0006-bounded-context-enforcement.md:23-26` forbids modifying
  `core` for later contexts and requires composite FKs referencing
  `core.*(tenant_id, id)`.
- `docs/plan/phase-1-evidence.md` records that `verify-rls.sql` and
  `verify-rls-mutation.sql` pass against `postgres:19-alpine3.25` with zero
  cross-tenant leakage.
- The M1 detailed DDL draft is in
  `docs/phase-2/m1/M1-04-database-design.md`.

## Alternatives

- **Separate `community.community_space_mapping` table (Option B):** rejected
  because it adds a table, RLS policy, composite FK and lock layer for a
  capability with no near-term requirement, and it allows orphan communities
  without a Space.
- **Add `core.spaces.kind` or `space_type`:** rejected because `core` is frozen
  at 17 tables and a `space_type` discriminator would leak Community semantics
  into Core.
- **Store `community_id` on `core.spaces`:** rejected for the same freeze
  reason and because Core must not depend on Community.
