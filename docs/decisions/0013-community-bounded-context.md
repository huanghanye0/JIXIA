# ADR 0013: Community Bounded Context

- Status: Accepted
- Date: 2026-12-23
- Deciders: JIXIA Architecture Group
- Supersedes: none
- M1 Reference: ADR-M1-001

## Status

Accepted as the Phase 2 M1 baseline decision M1-D1/M1-D5 combined with
[ADR 0006](0006-bounded-context-enforcement.md). Related ADRs:
[ADR 0014](0014-community-space-one-to-one-mapping.md),
[ADR 0018](0018-community-owned-business-data-schema.md) and
[ADR 0023](0023-community-modular-monolith-boundary.md).

## Context

JIXIA OS must host community, forum, interaction, attachment, moderation and
notification capabilities without weakening the frozen Phase 1 Core baseline.
`AGENTS.md` requires every bounded context to own a dedicated PostgreSQL 19
schema, and `docs/decisions/0006-bounded-context-enforcement.md:23-26` states
that later contexts own dedicated schemas and never read another context
through cross-schema views. The `core` schema is frozen at 17 tables by
`scripts/verify_contracts.py:19-37` and the Phase 1 DDL
`contracts/database/v1/core-schema.sql:1-581`; the `public` schema must contain
zero tables.

The Phase 1 domain crates (`crates/domain-identity`, `crates/domain-space`,
`crates/domain-authz`, `crates/domain-audit`, `crates/domain-resources`,
`crates/domain-events`) are IO-free and allow only
`{jixia-contracts, jixia-kernel-boundary, thiserror}`. `deny.toml:1-28` limits
`sqlx` to `jixia-kernel`/`jiff-sqlx` and `axum` to `jixia-server`. `jixia-kernel`
holds `crates/kernel/src/migrations.rs:11-56` as an explicit `include_str!`
migration list, so a new context schema must be registered deliberately and
cannot be introduced by undocumented code.

## Decision

- Community is an independent bounded context with its own PostgreSQL 19
  schema `community`, its own pure domain crate `crates/domain-community`, its
  own SQLx adapter and transaction orchestration module
  `crates/kernel/src/community/`, and its own Axum route module
  `apps/server/src/routes/community/`.
- The context owns 11 tables in the `community` schema and exposes behavior to
  the rest of the system only through the eight Core Integration Gateways
  defined in `docs/phase-2/m1/M1-05-core-integration-contracts.md` plus Core
  events written through the transactional outbox.
- Core owns tenancy, organizations, principals, spaces, membership, roles,
  authorization, resource registration, audit and outbox. Community never
  writes Core private tables outside declared gateway ports.
- Cross-context database views and cross-schema ad-hoc joins are forbidden.
- This decision adds zero production code, zero migrations and zero changes to
  `crates/`, `apps/`, `packages/`, `contracts/`, `Cargo.toml`, `deny.toml` or
  `.github/workflows/ci.yml` in the M1 preliminary PR; implementation starts in
  M2-00 after the Core prerequisites listed in M1-10 are accepted.

## Consequences

- Phase 1's 17 core tables, 62 OpenAPI operations, 10 workspace members, 19 ID
  prefixes and 5 CI jobs stay untouched during M1 documentation.
- Community schema migrations will be owned by the Community context and added
  as a future `migrations/0006_*.sql` during M2 after M1 acceptance.
- The eight gateway traits become the only compile-time path across the context
  boundary; `scripts/verify_contracts.py` will enforce the future
  `crates/domain-community` dependency allowlist when the crate is added.
- Future list endpoints must run two-stage security trimming under the same
  rules as Core endpoints.
- A new schema means new RLS policies, grants and append-only triggers must be
  verified on PostgreSQL 19 before any Community endpoint is enabled.

## Evidence

- `docs/decisions/0006-bounded-context-enforcement.md:23-26` requires a
  dedicated schema per bounded context.
- `scripts/verify_contracts.py:19-37` freezes the 17 `core` tables and
  `contracts/database/v1/core-schema.sql:1-581` is byte-parity locked with
  `migrations/0001_core_schema.sql`.
- `deny.toml:1-28` restricts `sqlx`, `jiff-sqlx` and `axum` wrappers to their
  designated crates.
- `crates/kernel/src/migrations.rs:11-56` registers migrations as an explicit
  embedded list, so no migration is auto-discovered.
- `docs/plan/phase-1-evidence.md` records that the Phase 1 workspace has ten
  members and `python scripts/verify_contracts.py` reports
  `ALL CONTRACT GUARDRAILS PASSED`.

## Alternatives

- **Reusing the `core` schema for Community tables:** rejected because the 17
  core tables are frozen and `ADR 0006` requires schema isolation; this would
  also force changes to `verify_contracts.py` Phase 1 locks.
- **Splitting Community into a separate deployable microservice:** rejected
  because `ADR 0001` and `ADR 0006` lock a modular monolith; transaction
  atomicity with Core audit, outbox and space/resource writes would require
  distributed compensation.
- **One shared schema across future contexts:** rejected because it recreates
  implicit coupling, cross-context joins and RLS review gaps.
