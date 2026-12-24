# ADR 0016: Principal as the Unified Community Actor

- Status: Accepted
- Date: 2026-12-23
- Deciders: JIXIA Architecture Group
- Supersedes: none
- M1 Reference: ADR-M1-004

## Status

Accepted as owner-approved decision M1-D3/M1-D6. Related ADRs:
[ADR 0015](0015-community-delegates-membership-to-core.md),
[ADR 0017](0017-core-authorization-single-enforcement-point.md) and
[ADR 0022](0022-community-events-via-core-outbox.md).

## Context

Phase 1 defines a single `PrincipalId` type
(`crates/contracts/src/id.rs:222-262`) with prefixes `usr_` for humans, `agt_`
for agents and `svc_` for services. `PrincipalId::parse` rejects prefix and
kind mismatches, and every Core table references principals through
`(tenant_id, principal_id)` composite foreign keys, including
`core.space_memberships` (`contracts/database/v1/core-schema.sql:163-164`),
`core.principal_role_assignments`
(`contracts/database/v1/core-schema.sql:284-285`) and `core.outbox_events`
(`contracts/database/v1/core-schema.sql:418,426-427`). `core.audit_logs`
stores `actor_principal_id` and `delegated_by_principal_id` as typed
`core.jixia_uuidv7` values but deliberately has **no** foreign key to
`core.principals` (`contracts/database/v1/core-schema.sql:369-384`); audit
retention must not be blocked by principal lifecycle.
The authentication boundary produces `AuthenticatedSession` with
`TenantContext { tenant_id, actor_principal_id }`
(`crates/kernel-boundary/src/lib.rs:80-100`,
`crates/kernel/src/auth/mod.rs:36-41`).

The M1 draft must not introduce a separate `UserId` abstraction, a user table
or an external account identifier. Agents and services are first-class actors
that must be able to author content, moderate and subscribe under the same
authorization and audit rules.

## Decision

- Every Community actor field uses `PrincipalId` or `core.jixia_uuidv7` paired
  with a composite `(tenant_id, principal_id)` foreign key to `core.principals`.
- The term `UserId` is forbidden in Community types, DTOs, events, database
  columns and documentation. The only principal type is `PrincipalId`.
- Community tables that reference an actor name the column by role, for example
  `owner_principal_id`, `created_by_principal_id`, `author_principal_id`,
  `reporter_principal_id`, `reviewed_by_principal_id`,
  `follower_principal_id`, `recipient_principal_id`, `actor_principal_id` and
  `uploader_principal_id`, always typed `core.jixia_uuidv7 NOT NULL` (or
  nullable where the lifecycle requires it) with a composite FK to
  `core.principals (tenant_id, id) ON DELETE RESTRICT`.
- Agents and services participate in Community authorization only through the
  Core PDP. High-risk capabilities for `PrincipalKind::Agent` are subject to
  the existing space configuration `require_approval_for_high_risk` rule
  (`crates/domain-authz/src/pdp.rs:64-76`,
  `crates/kernel/src/pdp.rs:481-497`).
- `delegated_by_principal_id` is never accepted from a client request. It is
  derived by the PDP from active single-hop `core.delegation_grants`, matching
  Phase 1 behavior in `crates/kernel/src/pdp.rs:498-504`.
- Community domain types use `jixia_contracts::PrincipalId` and
  `jixia_kernel_boundary::TenantContext`; no parallel identity types are
  introduced.

## Consequences

- Community content can be authored, moderated and audited for humans, agents
  and services without schema forks.
- Composite FKs reject cross-tenant principal references structurally even if
  application validation is bypassed.
- Audit and event rows carry the same `actor_principal_id` and optional
  `delegated_by_principal_id` semantics as Phase 1.
- Any future UI that says "user" maps to a `Principal` DTO and must display
  `kind`; the API never exposes a `user_id` field.
- Removing a principal is not possible while Community rows reference it;
  retention follows Core principal lifecycle (`revoked`) rather than deletion.

## Evidence

- `crates/contracts/src/id.rs:62-84` and `crates/contracts/src/id.rs:222-262`
  define the 19 prefixes and `PrincipalId` with `usr_`, `agt_`, `svc_` kinds.
- `contracts/database/v1/core-schema.sql:29-45` defines `core.principals` with
  `kind IN ('human','agent','service')` and `status`.
- `contracts/database/v1/core-schema.sql:369-384` shows audit actors are
  stored as `core.jixia_uuidv7` columns without principal foreign keys;
  `core.principal_role_assignments` and `core.outbox_events` are the principal
  composite-FK examples (`contracts/database/v1/core-schema.sql:284-285,426-427`).
- `crates/kernel/src/auth/mod.rs:36-41` shows `AuthenticatedSession` carrying
  `TenantContext` and `Principal`.
- `docs/plan/phase-1-evidence.md` records that all 17 identifier classes and 19
  prefixes parse and serialize strictly with UUIDv7 validation.

## Alternatives

- **Introduce a `UserId` table for human community members:** rejected because
  it would fragment identity, bypass principal-status gates and force parallel
  audit columns.
- **Separate agent author columns:** rejected because agents are principals
  with the same audit and authorization path; a separate column would weaken
  the uniform actor invariant.
- **Accept `delegated_by_principal_id` from requests:** rejected because it can
  be spoofed; Phase 1 derives it from active delegation grants only.
