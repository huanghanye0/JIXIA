# ADR 0017: Core Authorization as the Single Enforcement Point

- Status: Accepted
- Date: 2026-12-23
- Deciders: JIXIA Architecture Group
- Supersedes: none
- M1 Reference: ADR-M1-005

## Status

Accepted as owner-approved decision M1-D3 Option A combined with the frozen
Phase 1 authorization baseline in
[ADR 0003](0003-hybrid-authorization-and-two-stage-security-trimming.md) and
[ADR 0004](0004-bidirectional-audit-channels-and-dedicated-audit-pool.md).
Related ADRs: [ADR 0015](0015-community-delegates-membership-to-core.md),
[ADR 0016](0016-principal-as-unified-community-actor.md) and
[ADR 0018](0018-community-owned-business-data-schema.md).

## Context

Phase 1 implements the pure PDP in `crates/contracts/src/authz.rs:11-200` and
the PEP in `crates/kernel/src/pdp.rs:525-650`. `Decision` is three-state
(`Allow`, `Deny(DenyReason)`, `RequireApproval`) with explicit-deny precedence.
`CapabilityId` is validated as **three lowercase dot-separated segments** by
`crates/contracts/src/primitives.rs:73-82` and by database checks on
`core.space_policies`, `core.permissions` and `runtime.approval_requests`
(`contracts/database/v1/core-schema.sql:180,243`). The original M1 notes used
two-segment actions such as `community.read`; those strings are valid only for
`core.audit_logs.action`, never for `capability_id`.

The PEP on `Deny` or `RequireApproval` rolls back the main `PgTenantTx` and
writes denial or approval audit rows through the dedicated `audit_pool` using
`PgGovernanceAuditSink` (`crates/kernel/src/audit.rs:101-131`,
`crates/kernel/src/pdp.rs:584-636`). `ADR 0004` requires this split so a
saturated primary pool cannot deadlock denied audit writes. List endpoints use
two-stage security trimming implemented by `BatchPdpEvaluator` and
`ChunkedVisiblePage` (`crates/kernel/src/pdp.rs:789-1290`,
`crates/domain-authz/src/pdp.rs:78-113`).

## Decision

- Every Community endpoint and use case enforces authorization through Core PEP
  and PDP. Community contains no independent permission evaluator and does not
  read `core.space_policies`, `core.roles`, `core.role_permissions` or
  `core.principal_role_assignments` for decision-making outside the
  `AuthorizationGateway`.
- All Community capabilities use **three lowercase segments** of the form
  `community.<resource>.<verb>`. The M1-06 catalog contains exactly 25
  capability IDs: `community.profile.read`, `community.profile.update`,
  `community.lifecycle.archive`, `community.member.manage`,
  `community.owner.transfer`, `community.category.create`,
  `community.category.update`, `community.category.archive`,
  `community.topic.create`, `community.topic.update`,
  `community.topic.delete`, `community.topic.pin`, `community.topic.lock`,
  `community.post.create`, `community.post.update`, `community.post.delete`,
  `community.comment.create`, `community.comment.delete`,
  `community.reaction.create`, `community.reaction.delete`,
  `community.follow.manage`, `community.report.create`,
  `community.report.review`, `community.moderation.execute` and
  `community.notification.read`.
- Each capability registers a risk level and `denied_audit_action` consistent
  with `CapabilitySpec` in `crates/domain-authz/src/catalog.rs:4-8,56-282`.
  M2-00 prerequisite P4 registers the 25 Community specs, adds
  `community.profile.read` to `SPACE_READ_CAPABILITIES`, and scopes
  `community.notification.read` to the recipient; role revocation also needs
  the P4 `DELETE` grant on `core.principal_role_assignments`.
- The PEP writes denial and `require_approval` audit rows through the dedicated
  `audit_pool` **before** returning the error. Community use cases must not
  write a second denial audit row. A `compile_fail` doctest in the future
  Community adapter crate must reject passing `DeniedAudit` into an allowed
  transaction path.
- `Deny` maps to `403 FORBIDDEN`, except `Deny(SpaceDeleted)` which maps to
  `404 NOT_FOUND` (`crates/kernel/src/pdp.rs:571-582`).
- Every list endpoint uses two-stage security trimming: SQL tenant isolation
  and enumerable predicates at stage 1, then PDP allow filtering per candidate
  at stage 2. `next_cursor` is anchored to the last visible item only; hidden
  or denied rows never leak into cursor values.
- Private Space non-members, deleted Spaces, hidden or soft-deleted content
  visible only to moderators, and cross-tenant identifiers return `404
  NOT_FOUND` on direct reads as defined in M1-06.
- No asynchronous event may be used as an authorization decision. Events are
  notifications of already-committed allowed writes.

## Consequences

- Community authorization has one implementation path and inherits Phase 1
  guarantees: explicit deny priority, non-active principal denial, single-hop
  delegation attenuation and the Agent `RequireApproval` gate.
- `POST /api/v1/authz/check` reports Community capabilities accurately once the
  25 capabilities are registered in `core.permissions` and role bindings.
- Denied and approval-gated requests survive main pool saturation; allowed
  audit stays in the same transaction as the business row.
- Two-stage trimming requires list endpoints to batch PDP checks in chunks;
  naive per-item queries are rejected by the architecture review.
- Future `crates/domain-community` must not depend on `sqlx` or implement a
  second PDP; architecture tests enforce this.
- `AuthorizationGateway` must call the existing `pub(crate)` PEP helpers
  through `crates/kernel/src/community/` because those helpers are not public
  in Phase 1 (gap G-04).

## Evidence

- `crates/contracts/src/authz.rs:11-24,115-161` defines three-state `Decision`,
  `DenyReason` and explicit-deny evaluation order.
- `crates/contracts/src/primitives.rs:73-82` enforces three-segment capability
  identifiers; `contracts/database/v1/core-schema.sql:180,243` enforces the
  same regex in PostgreSQL.
- `crates/kernel/src/pdp.rs:534-637` implements PEP rollback and independent
  audit writes on `Deny` and `RequireApproval`.
- `crates/domain-authz/src/pdp.rs:64-76` synthesizes the high-risk Agent
  `RequireApproval` rule.
- `crates/domain-authz/src/pdp.rs:78-113` implements `ChunkedVisiblePage`,
  stopping before any overflow identifier enters a cursor.
- `docs/plan/phase-1-evidence.md` records the authorization behavior and
  three-way differential baseline for the frozen 62 operations.

## Alternatives

- **Two-segment Community actions used directly as capabilities:** rejected by
  both Rust parsing and PostgreSQL checks; valid only as audit/event names.
- **Community-owned role checks inside `crates/domain-community`:** rejected
  because it creates a second policy engine and can bypass Core space policies,
  explicit deny and delegation attenuation.
- **Writing a second denial audit in the Community handler:** rejected because
  PEP already writes the denial row through `audit_pool`; duplicate audits
  distort counts and audit retention archives.
- **Filtering hidden lists in application memory after fetching a full page:**
  rejected because it leaks row counts and breaks keyset cursors; two-stage
  trimming with visible-item cursor anchoring is mandatory.
