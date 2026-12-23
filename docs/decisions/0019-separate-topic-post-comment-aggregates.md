# ADR 0019: Separate Topic, Post and Comment Aggregates

- Status: Accepted
- Date: 2026-12-23
- Deciders: JIXIA Architecture Group
- Supersedes: none
- M1 Reference: ADR-M1-007

## Status

Accepted as part of the owner-approved M1 domain model. Related ADRs:
[ADR 0018](0018-community-owned-business-data-schema.md),
[ADR 0020](0020-bounded-community-settings-model.md) and
[ADR 0021](0021-postgresql-composite-ownership-constraints.md).

## Context

Forum content has three lifecycle units: a Topic thread, its Posts and
Comments on Posts. Modeling the first Post as embedded content inside Topic, or
modeling Comments as nested arbitrary-depth trees, creates overlapping
ownership, complex update rules and unbounded recursive queries. Phase 1 Core
models stateful entities as separate tables each with its own `version`
column for optimistic locking and its own state machine (for example
`core.spaces` in `contracts/database/v1/core-schema.sql:124-140` and
`core.organizations` in `contracts/database/v1/core-schema.sql:50-70`).

The draft must prevent two failure modes: topics without an initial post, and
reply trees whose depth makes listing and permission checks expensive.
PostgreSQL 19 supports deferrable constraints and partial unique indexes, which
allows a Topic and its initial Post to be created atomically in one transaction
without circular insert ordering problems.

## Decision

- `community.topics`, `community.posts` and `community.comments` are separate
  aggregate tables, each with its own primary key, `community_id`,
  `tenant_id`, state machine and `version`.
- A Topic stores `initial_post_id core.jixia_uuidv7` with a deferrable foreign
  key to `community.posts (tenant_id, community_id, topic_id, id)` and a
  `DEFERRABLE INITIALLY DEFERRED` check that `initial_post_id IS NOT NULL` at
  commit. During transaction step 1 the column is inserted as `NULL`.
- Topic creation uses three ordered steps inside one `PgTenantTx`:
  1. insert `community.topics` with `initial_post_id = NULL`;
  2. insert the initial `community.posts` row with `is_initial_post = TRUE`;
  3. update `community.topics.initial_post_id` to the new Post identifier.
- A partial unique index
  `uq_topic_initial_post ON community.posts (tenant_id, topic_id) WHERE is_initial_post = TRUE`
  guarantees at most one initial post per Topic. The deferrable FK plus the
  check guarantee at least one.
- A Comment may reference at most one parent Comment and nesting depth is
  limited to one level: if `parent_comment_id IS NOT NULL`, the parent row
  must have `parent_comment_id IS NULL` and the same `(tenant_id, community_id,
  topic_id, post_id)`. The database enforces the same-post self-reference
  foreign key `(tenant_id, community_id, post_id, parent_comment_id) REFERENCES
  community.comments (tenant_id, community_id, post_id, id) ON DELETE RESTRICT`;
  a service invariant and database trigger/check reject a nested reply beyond
  depth one.
- A Topic is created only when a Category in the same Community is `active` and
  the Community is `active`; archiving a Category forbids new Topics while
  existing Topics remain readable.
- Soft delete uses `deleted_at`, `deleted_by` and `deletion_reason` on
  `topics`, `posts` and `comments` with a status-consistency CHECK: a row is
  deleted if and only if `status = 'deleted'` and `deleted_at IS NOT NULL`.

## Consequences

- Topic, Post and Comment can each transition independently and report their
  own optimistic-lock `version`.
- The deferred constraint delays only the `initial_post_id` validation until
  commit; all other FK checks remain immediate.
- Listing comments is one indexed query per post ordered by UUIDv7, with
  depth bounded at one level and no recursive CTE.
- Deleting a Topic requires deciding the fate of Posts and Comments; v1
  soft-deletes the Topic and marks child rows hidden through explicit
  moderation actions rather than cascading physical deletes.
- The three-step creation is verified on PostgreSQL 19 in M2 by a migration
  test that proves a missing initial Post fails commit with SQLSTATE `23514`
  or `23503`.

## Evidence

- `contracts/database/v1/core-schema.sql:63-69` shows the existing deferrable
  FK pattern on `core.organizations.owner_principal_id`.
- `contracts/database/v1/core-schema.sql:124-140` shows the Core stateful
  aggregate pattern with `status`, `deleted_at` and `version`.
- `docs/plan/phase-1-evidence.md` records that the Phase 1 migration runner
  applies embedded migrations and that state machines are covered by PBT at
  `cases=1000` with seed `0x004a_4958_4941`.
- The M1 detailed aggregate definitions, state machines and DDL draft are in
  `docs/phase-2/m1/M1-03-domain-model.md` and
  `docs/phase-2/m1/M1-04-database-design.md`.

## Alternatives

- **Embed the initial post body in `community.topics`:** rejected because it
  duplicates post editing, moderation and soft-delete semantics and forces two
  update paths for the same content.
- **Arbitrary-depth comment trees with `parent_comment_id`:** rejected because
  unbounded depth complicates list trimming, moderation and deletion and has
  no M1 requirement.
- **Single `content` table with a discriminator:** rejected because Topics,
  Posts and Comments have different state machines, foreign keys and
  capabilities, and a discriminator table weakens constraint clarity.
- **Create Topic and then Post in separate transactions:** rejected because it
  can leave a Topic without an initial Post; one `PgTenantTx` with the
  three-step rule is atomic.
