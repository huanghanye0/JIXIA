# ADR 0003: Hybrid Authorization and Two-Stage Security Trimming

- Status: Accepted
- Date: 2026-12-16
- Deciders: JIXIA Architecture Group
- Supersedes: none

## Status

Accepted and implemented as a pure PDP in `crates/contracts/src/authz.rs`.

## Context

Authorization must answer three questions consistently: what a principal is
assigned, what space policy allows or denies, and what approvals are required
for risky agent actions. Pure object-graph ReBAC traversal was evaluated and
rejected because list filtering and policy explanation became expensive and
hard to audit. A three-state decision model with explicit deny precedence also
fits the requirement to gate indirect prompt injection.

## Decision

- **Hybrid model:** capability assignments and roles are combined with
  structured space policies whose effects are `allow`, `deny` or
  `require_approval`.
- **Three-state PDP:** `evaluate` returns `Allow`, `Deny(DenyReason)` or
  `RequireApproval`. Evaluation order is:
  1. non-active principal denies with `PrincipalNotActive`;
  2. deleted space denies with `SpaceDeleted`;
  3. any matching explicit deny returns `ExplicitDeny` and wins over allow and
     require_approval;
  4. any matching require_approval returns `RequireApproval`;
  5. a matching allow policy or an effective capability returns `Allow`;
  6. otherwise `Deny(CapabilityNotGranted)`.
- **Single-hop delegation:** delegation grants use `max_depth = 1`; effective
  capabilities satisfy
  `Effective(Grant) subseteq Effective(Delegator) intersect Grant.capabilities`.
  Self, expired, revoked and multi-hop grants are rejected with
  `INVALID_DELEGATION`.
- **Two-stage security trimming:** stage 1 filters lists in SQL under tenant
  RLS using tenant-prefixed indexes; stage 2 checks each candidate object with
  the PDP.
- **Approval gate:** `RequireApproval` blocks high-risk agent actions and
  records the decision for human or authorized approval.

## Consequences

- Policy evaluation is deterministic, order-independent for explicit deny and
  explainable through stable reason codes.
- Every list endpoint must implement both stages; losing stage 2 leaks objects
  that passed coarse visibility filters.
- Roles and policies compose without hidden graph traversal.
- Delegation cannot chain, which simplifies revocation and limits blast radius.

## Evidence

- PostgreSQL 19 `EXPLAIN ANALYZE` measured `0.209ms` for list-stage trimming
  queries and `0.500ms` for object-stage authorization queries using the
  tenant-prefixed indexes.
- Pure ReBAC was rejected based on those measurements and on the need for
  explainable three-state decisions; traversal added latency without supporting
  `require_approval` naturally.
- Property-based tests `pbt_03_pdp_explicit_deny_and_status_priority` and
  `pbt_04_delegation_attenuation` run 1,000 cases each with recorded seed and
  prove deny priority, status gates and attenuation.
- `contracts/database/v1/verify-rls.sql` and `verify-rls-mutation.sql` prove
  stage-1 tenant isolation is enforced by the database even without application
  predicates.

## Alternatives

- **Pure ReBAC:** rejected for list-stage cost and explanation gaps.
- **Deny-overrides but no approval state:** rejected because agent tool calls
  require an explicit approval gate against indirect prompt injection.
- **Allow-first short-circuit:** rejected because policy row order would change
  decisions and hide explicit deny.
- **Multi-hop delegation:** rejected; transitive authority chains complicate
  revocation and make attenuation proofs fragile.
