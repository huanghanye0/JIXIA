# ADR 0023: Community Modular Monolith Boundary

- Status: Accepted
- Date: 2026-12-23
- Deciders: JIXIA Architecture Group
- Supersedes: none
- M1 Reference: ADR-M1-011

## Status

Accepted as owner-approved decision M1-D2 Option A. Related ADRs:
[ADR 0013](0013-community-bounded-context.md),
[ADR 0017](0017-core-authorization-single-enforcement-point.md) and
[ADR 0022](0022-community-events-via-core-outbox.md).

## Context

Community writes must be atomic with Core side effects: creating a Community
inserts the Community row, its Core Space, Space membership, space role
assignments, `core.resources` registration, `core.audit_logs` allow row and
`core.outbox_events` row in one transaction. Phase 1 enforces `sqlx` only in
`jixia-kernel` (`deny.toml:1-28`), keeps `PgTenantTx::executor()` `pub(crate)`
(`crates/kernel/src/tenant_tx.rs:140`), and keeps `enforce_pep`,
`BatchPdpEvaluator`, idempotency and lock helpers `pub(crate)`. In addition,
`space_service::create_space` (`crates/kernel/src/space_service.rs:360`) and
`resource_service::create_resource`
(`crates/kernel/src/resource_service.rs:279`) each begin their own
`PgTenantTx`, so they cannot currently join a caller's transaction.

Two options were evaluated: keep pure domain logic in a new IO-free crate and
put SQLx adapters plus transaction orchestration in `crates/kernel/src/community/`,
or add a separate `community-infra` crate and widen `deny.toml` wrappers.

## Decision

- Community follows the modular monolith layering established by `ADR 0001`
  and `ADR 0006`:
  - `crates/domain-community`: pure domain entities, value objects, state
    machines, invariants and eight Core Integration Gateway port traits.
    Dependencies are exactly `{jixia-contracts, jixia-kernel-boundary,
    thiserror}` with no `sqlx`, `axum`, `tokio`, `serde_json` or `chrono`.
  - `crates/kernel/src/community/`: SQLx repositories, gateway implementations,
    PEP/PDP integration, idempotency and transaction orchestration. This module
    is the only Community code allowed to hold `&mut PgTenantTx`.
  - `apps/server/src/routes/community/`: Axum handlers for `/api/v1/communities`,
    `/api/v1/categories`, `/api/v1/topics`, `/api/v1/posts`, `/api/v1/comments`,
    `/api/v1/notifications` and nested endpoints; no raw SQL.
- All Core side effects inside a Community transaction are invoked through the
  eight gateways (`PrincipalContextGateway`, `OrganizationGateway`,
  `SpaceGateway`, `MembershipGateway`, `AuthorizationGateway`,
  `ResourceGateway`, `AuditGateway`, `OutboxGateway`) in
  `docs/phase-2/m1/M1-05-core-integration-contracts.md`.
- `deny.toml` wrappers remain unchanged; `crates/domain-community` never
  depends on `sqlx`, and `apps/server` continues to be forbidden from
  referencing `jixia_kernel::sqlx` as enforced by
  `scripts/verify_contracts.py:2607-2612`.
- Four M2-00 Core prerequisite groups are required before M2 implementation:
  1. Extract `*_in_tx(&mut PgTenantTx, ...)` variants from
     `space_service`, `resource_service`, `membership_service` and
     `rbac_service` so Community use cases can create/update Spaces, register
     Resources, manage membership and bind roles atomically.
  2. Extend `crates/contracts` with the 11 Community ID prefixes, `EntityType`,
     `EventOperation`, `AnyEntityId` variants and `CursorEntity` tags while
     preserving the two-segment `event_type` rule.
  3. Thread a per-request `correlation_id` through `AuthenticatedSession` to
     `Problem.trace_id`, `core.audit_logs.correlation_id` and
     `core.outbox_events.correlation_id`.
  4. Grant `DELETE` on `core.principal_role_assignments` to `jixia_app`,
     harden the PDP so Space-scope assignments require active membership, and
     register the 25 Community capabilities (plus public-Space and notification
     read scoping) in `crates/domain-authz`.
- Community use cases never begin nested independent transactions and never
  implement distributed compensation.

## Consequences

- Atomic consistency requires no saga or compensation table; a failure at any
  step rolls back business rows, Space, Resource, audit and outbox together.
- `crates/domain-community` stays testable without PostgreSQL or HTTP and can
  run 1,000-case PBT in the workspace CI.
- `verify_contracts.py` must be extended in M2-00 to whitelist workspace member
  `crates/domain-community` and its dependency set; M1 does not change that
  frozen list.
- PEP `Deny` and `RequireApproval` remain the only operations that roll back
  the main transaction and persist governance audit via `audit_pool`;
  Community does not write denial audit.
- `apps/server` continues to have zero direct `sqlx` imports, preserving
  Phase 1 guardrails.

## Evidence

- `deny.toml:1-28` restricts `sqlx`, `jiff-sqlx`, `axum` and `tokio` wrappers.
- `crates/kernel/src/tenant_tx.rs:102-153` shows `PgTenantTx` and the
  `pub(crate) fn executor`.
- `crates/kernel/src/pdp.rs:534-636` shows `pub(crate) enforce_pep` and
  `resolve_pep_evaluation`.
- `crates/kernel/src/space_service.rs:360` and
  `crates/kernel/src/resource_service.rs:279` show the current public
  functions that open their own transactions.
- `scripts/verify_contracts.py:2607-2612` enforces the `apps/server` no-`sqlx`
  guard and `scripts/verify_contracts.py:2635-2730` locks workspace members
  and dependency allowlists.
- `docs/plan/phase-1-evidence.md` records that the ten-member workspace passes
  `cargo clippy --workspace --all-targets -- -D warnings` and `cargo deny
  check bans licenses`.

## Alternatives

- **A separate `crates/community-infra` crate (Option B):** rejected because
  it would widen `deny.toml` wrappers and make `PgTenantTx`, PDP, locks and
  idempotency public, weakening the single SQLx entry point.
- **Microservice with distributed transactions:** rejected because it breaks
  `ADR 0001` and atomic audit/outbox guarantees.
- **Community-only repositories writing Core tables directly:** rejected
  because it bypasses Core validation, PEP, resource registration and audit
  attribution.
- **Writing denial audit inside Community handlers:** rejected because PEP
  already persists it through the dedicated `audit_pool`.
