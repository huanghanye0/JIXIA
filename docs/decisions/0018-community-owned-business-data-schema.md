# ADR 0018: Community-Owned Business Data Schema

- Status: Accepted
- Date: 2026-12-23
- Deciders: JIXIA Architecture Group
- Supersedes: none
- M1 Reference: ADR-M1-006

## Status

Accepted as owner-approved decision M1-D1 Option A and M1-D6. Related ADRs:
[ADR 0013](0013-community-bounded-context.md),
[ADR 0014](0014-community-space-one-to-one-mapping.md),
[ADR 0021](0021-postgresql-composite-ownership-constraints.md) and
[ADR 0023](0023-community-modular-monolith-boundary.md).

## Context

`ADR 0002` defines four-layer tenant isolation: the `TenantTx` typestate,
transaction-local `SET LOCAL app.current_tenant_id`, PostgreSQL 19
`FORCE ROW LEVEL SECURITY` with fail-closed `tenant_isolation`, and composite
foreign keys. `contracts/database/v1/core-schema.sql:462-579` applies those
rules to all 17 core tables, and `contracts/database/v1/verify-rls.sql` plus
`contracts/database/v1/verify-rls-mutation.sql` prove them on
`postgres:19-alpine3.25`. `ADR 0006` requires later bounded contexts to own
dedicated schemas (`docs/decisions/0006-bounded-context-enforcement.md:23-26`).

Community business data (communities, categories, topics, posts, comments,
reactions, follows, attachments, reports, moderation actions and
notifications) must not be placed in the frozen `core` schema and must inherit
the same isolation guarantees. `migrations/0004_wave3_outbox_dispatch.sql:27-38`
and `migrations/0005_wave4_audit_retention.sql:57-67` show the established
runtime pattern: `ENABLE` plus `FORCE ROW LEVEL SECURITY`, fail-closed tenant
policy, `REVOKE ALL FROM PUBLIC`, and explicit least-privilege grants to
`jixia_app`.

## Decision

- All Community-owned business tables live in a dedicated PostgreSQL 19 schema
  named `community`.
- The schema contains exactly 11 tables in v1:
  `community.communities`, `community.categories`, `community.topics`,
  `community.posts`, `community.comments`, `community.reactions`,
  `community.follows`, `community.attachments`, `community.reports`,
  `community.moderation_actions` and `community.notifications`.
- Every table uses `id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7()`,
  `TIMESTAMPTZ NOT NULL DEFAULT now()` for timestamps, and
  `UNIQUE (tenant_id, id)` to support composite foreign keys.
- Every table enables and forces row level security and declares one
  fail-closed `tenant_isolation` policy matching the `core` policy shape:
  `USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)`
  and the identical `WITH CHECK`.
- `REVOKE ALL ON ALL TABLES IN SCHEMA community FROM PUBLIC` and
  `REVOKE ALL ON SCHEMA community FROM PUBLIC` are executed before grants.
- `jixia_app` receives `USAGE` on schema `community`, `SELECT` and `INSERT` on
  all 11 tables, `UPDATE` only on mutable tables (`communities`, `categories`,
  `topics`, `posts`, `comments`, `attachments`, `reports`,
  `notifications`), `DELETE` only on `reactions` and `follows` if needed for
  unfollow and reaction removal in v1, and no `UPDATE` or `DELETE` on
  `moderation_actions`.
- `moderation_actions` receives an append-only trigger that raises SQLSTATE
  `42501` on `UPDATE` or `DELETE`, mirroring
  `core.prevent_audit_log_mutation()` in
  `contracts/database/v1/core-schema.sql:397-407`.
- No `public` schema table is created by Community migrations.
- Migrations are additive only and will be registered explicitly in
  `crates/kernel/src/migrations.rs` during M2; M1 documents the DDL draft and
  does not create `migrations/0006_*.sql`.

## Consequences

- Community data inherits four-layer tenant isolation without touching the 17
  core tables.
- Cross-tenant reads return zero rows and cross-tenant writes fail with
  SQLSTATE `42501` even if application predicates are omitted.
- A separate schema means a dedicated RLS verification script,
  `verify-community-rls.sql`, must run on PostgreSQL 19 in the future M2 CI
  jobs alongside the frozen Phase 1 scripts.
- The `jixia_app` role gains no superuser or bypass RLS attributes; least
  privilege remains testable through `pg_roles` and `has_table_privilege`.
- Append-only moderation actions support audit reconstruction while keeping
  moderation records immutable.

## Evidence

- `contracts/database/v1/core-schema.sql:437-459` shows least-privilege grants
  and `REVOKE UPDATE, DELETE ON core.audit_logs FROM jixia_app`.
- `contracts/database/v1/core-schema.sql:462-579` shows `ENABLE`/`FORCE ROW
  LEVEL SECURITY` and fail-closed policies on all 17 core tables.
- `migrations/0004_wave3_outbox_dispatch.sql:27-38` shows the runtime table
  isolation pattern with `REVOKE ALL ... FROM PUBLIC`.
- `docs/plan/phase-1-evidence.md` records `ALL RLS CHECKS PASSED` and
  `ALL RLS MUTATION GATE CHECKS PASSED` on PostgreSQL 19.
- `docs/phase-2/m1/M1-04-database-design.md` contains the complete DDL draft
  for the `community` schema.

## Alternatives

- **Putting Community tables in `public`:** rejected because `verify-rls.sql`
  and `verify_contracts.py` forbid `public` tables and `ADR 0006` requires
  schema ownership.
- **Reusing `core` for Community tables:** rejected because the 17 core tables
  are frozen and Core must not depend on Community.
- **Granting `jixia_app` full DML on all Community tables:** rejected because
  append-only moderation and soft-delete semantics need least-privilege
  defense in depth.
- **Creating shared views over `core` and `community`:** rejected by
  `ADR 0006`; cross-schema views hide ownership and bypass RLS review.
