# ADR 0021: PostgreSQL Composite Ownership Constraints

- Status: Accepted
- Date: 2026-12-23
- Deciders: JIXIA Architecture Group
- Supersedes: none
- M1 Reference: ADR-M1-009

## Status

Accepted as owner-approved M1 data design. Related ADRs:
[ADR 0014](0014-community-space-one-to-one-mapping.md),
[ADR 0018](0018-community-owned-business-data-schema.md) and
[ADR 0019](0019-separate-topic-post-comment-aggregates.md).

## Context

The Community schema contains nested ownership: a Category belongs to a
Community, a Topic belongs to a Community and Category, a Post belongs to a
Community and Topic, and a Comment belongs to a Community, Topic and Post.
Simple single-column foreign keys allow a Post to point at a Topic from
another Community or a Comment to point at a Post from another Topic even when
each individual identifier is valid. The same risk exists for the Space
binding on `community.communities` and for actor principals.

Phase 1 solves this with composite foreign keys against `UNIQUE (tenant_id, id)`
constraints and tenant-qualified columns, for example
`core.space_memberships` (`contracts/database/v1/core-schema.sql:158-165`) and
`core.resources` (`contracts/database/v1/core-schema.sql:347-356`). The schema
also uses a global lock order in `crates/kernel/src/locks.rs:25-93` and
`crates/kernel/src/space_service.rs:123-150`: L0 business advisory locks, L1
parent row `FOR SHARE` or `FOR NO KEY UPDATE`. Community writes that touch both
Core and Community rows must continue that order and must never use `FOR
UPDATE` on rows referenced by child foreign keys.

## Decision

- Every Community table has `UNIQUE (tenant_id, id)` and every table with a
  parent includes `tenant_id` plus the parent's full ownership key in its
  foreign key:
  - `community.communities (tenant_id, space_id) -> core.spaces (tenant_id, id) ON DELETE RESTRICT`
  - `community.communities (tenant_id, organization_id) -> core.organizations (tenant_id, id) ON DELETE RESTRICT`
  - `community.categories (tenant_id, community_id) -> community.communities (tenant_id, id) ON DELETE RESTRICT`
  - `community.topics (tenant_id, community_id, category_id) -> community.categories (tenant_id, community_id, id) ON DELETE RESTRICT`
  - `community.posts (tenant_id, community_id, topic_id) -> community.topics (tenant_id, community_id, id) ON DELETE RESTRICT`
  - `community.comments (tenant_id, community_id, topic_id, post_id) -> community.posts (tenant_id, community_id, topic_id, id) ON DELETE RESTRICT`
  - `community.comments (tenant_id, community_id, post_id, parent_comment_id) -> community.comments (tenant_id, community_id, post_id, id) ON DELETE RESTRICT`
  - `community.reactions`, `community.follows`, `community.attachments`,
    `community.reports`, `community.moderation_actions` and
    `community.notifications` reference `community.communities (tenant_id, id)`
    and every actor column references `core.principals (tenant_id, id) ON
    DELETE RESTRICT`.
- `community.communities` declares `UNIQUE (tenant_id, space_id)` and
  `FOREIGN KEY (tenant_id, space_id) REFERENCES core.spaces (tenant_id, id) ON
  DELETE RESTRICT`.
- `community.topics` references `community.posts` for `initial_post_id` with a
  deferrable composite FK `(tenant_id, community_id, id, initial_post_id) ->
  community.posts (tenant_id, community_id, topic_id, id)`; the partial unique
  index `uq_topic_initial_post` guarantees one initial post per Topic.
- Global lock order is extended from Core as follows:
  - `L0`: `pg_advisory_xact_lock` business key locks (idempotency, resource,
    community mutation scopes) via the existing
    `crates/kernel/src/locks.rs:25-61` pattern.
  - `L1`: `FOR SHARE` on `core.organizations`, `core.spaces` and
    `core.principals` rows (in ascending UUID order for pairs); `FOR NO KEY
    UPDATE` when mutating a Space or principal-bound row.
  - `L2`: `FOR NO KEY UPDATE` on Community rows in fixed order:
    `community.communities -> community.categories -> community.topics ->
    community.posts -> community.comments -> community.reports`.
- No path may acquire L2 before L1, may lock Community rows in reverse order,
  or may use `FOR UPDATE` on Community parent rows with child foreign keys.
- Community rows are never physically deleted; soft delete uses
  `deleted_at`, `deleted_by` and `deletion_reason` with a status CHECK that
  requires `status = 'deleted'` if and only if `deleted_at IS NOT NULL`.
  Foreign keys therefore use `ON DELETE RESTRICT` by default.

## Consequences

- Cross-community and cross-tenant reference forgery is impossible at the
  database layer, even when an application query omits a predicate.
- Deadlocks from inconsistent lock order are avoided; M2 tests must compare
  `pg_stat_database.deadlocks` delta and SQLSTATE `40P01` counts under
  concurrent writes as Phase 1 does in `docs/plan/phase-1-evidence.md`.
- `FOR NO KEY UPDATE` allows concurrent inserts that reference the locked row
  while still serializing updates to the row's own columns, matching Phase 1
  space transition behavior.
- Soft delete preserves rows for audit, moderation and references; slugs are
  never released.
- Every foreign key needs a supporting index on its leading columns; the M1-04
  index plan lists them.

## Evidence

- `contracts/database/v1/core-schema.sql:158-165` shows composite space
  membership foreign keys.
- `contracts/database/v1/core-schema.sql:347-356` shows `core.resources`
  tenant-qualified composite foreign keys.
- `contracts/database/v1/core-schema.sql:67-69` shows a deferrable FK pattern.
- `crates/kernel/src/locks.rs:25-93` implements the L0 advisory locks and
  ascending-principal ordering.
- `crates/kernel/src/space_service.rs:123-150` uses `FOR NO KEY UPDATE` for
  space rows.
- `docs/plan/phase-1-evidence.md` records zero deadlock deltas and zero
  `40P01` markers under Phase 1 concurrency tests.

## Alternatives

- **Single-column foreign keys only:** rejected because they allow
  cross-community and cross-tenant references with valid identifiers.
- **`FOR UPDATE` row locks:** rejected because locking a parent row for update
  blocks concurrent child inserts and increases deadlock risk; `FOR NO KEY
  UPDATE` is the Phase 1 standard.
- **Physical `ON DELETE CASCADE`:** rejected because Community content is
  retained for moderation, audit and references; soft delete is mandatory.
- **Application-only ownership checks:** rejected because RLS and composite FKs
  must enforce correctness without relying on every query.
