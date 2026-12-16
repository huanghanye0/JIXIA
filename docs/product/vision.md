# Product Vision

JIXIA OS is an authorization-first collaboration kernel for organizations that
operate humans, AI agents and services in the same workspace. Every action is
tenant isolated, capability checked, auditable and safe to delegate under
explicit, bounded rules.

## Problem statement

Collaboration systems typically bolt authorization onto a CRUD application.
That approach breaks down when autonomous agents act on behalf of people and
when several tenants share one deployment. The failures are predictable:
cross-tenant leakage, inconsistent policy checks between list and object
endpoints, audit blind spots under database saturation, prompt-injection driven
token misuse and unmaintainable cross-module coupling.

JIXIA addresses these failures at the architecture baseline rather than through
application-level conventions.

## Product principles

1. **Tenant isolation is structural.** Every core row carries a tenant key,
   every table enforces fail-closed PostgreSQL 19 `FORCE ROW LEVEL SECURITY`,
   and cross-tenant references are blocked by composite foreign keys.
2. **Authorization is explainable and three-state.** The policy decision point
   answers `allow`, `deny` (with explicit-deny precedence) or
   `require_approval`. Every decision has a stable reason code.
3. **Delegation is single-hop and attenuating.** A grant can only narrow the
   delegator's effective capabilities and is bounded by `max_depth = 1`.
4. **Humans own a personal organization from day one.** Every human is created
   atomically with a non-deletable personal organization, so ownership and
   authorization have a single path with no optional-organization branches.
5. **Public means tenant-scoped public.** In Phase 1 a public space is readable
   by authenticated active principals of the same tenant only. Anonymous access
   is not supported.
6. **Audit is append-only and never blocks the business path.** Allowed
   decisions commit atomically with the transaction. Denied and approval-gated
   decisions use a dedicated audit pool so saturation of the primary pool cannot
   deadlock the audit path.
7. **Contracts are executable.** OpenAPI 3.1, strict JSON Schema, Rust DTOs and
   Zod schemas agree on every fixture without drift.
8. **Bounded contexts are enforced by the database and the dependency graph.**
   Schema-per-bounded-context, port traits and `cargo-deny` replace informal
   module rules.

## Locked decisions D1-D6

| Decision | Summary | Reference |
|---|---|---|
| D1 | Implicit single-person personal organization, always created with a human | [ADR 0008](../decisions/0008-personal-organization-and-public-space-boundaries.md) |
| D2 | Tenant-scoped public visibility, authenticated only in Phase 1 | [ADR 0008](../decisions/0008-personal-organization-and-public-space-boundaries.md) |
| D3 | PostgreSQL UUIDv7 storage plus typed prefixed external identifiers | [ADR 0007](../decisions/0007-typed-prefixed-uuidv7-and-resource-ref.md) |
| D4 | Logical archival, retention windows, audit immutability and redaction | [ADR 0009](../decisions/0009-archival-retention-and-audit-redaction.md) |
| D5 | Self-hosted default bootstrap with system-authenticated provisioning | [ADR 0010](../decisions/0010-self-hosted-bootstrap-and-pre-auth-boundary.md) |
| D6 | Pre-provisioned main baseline and frozen CI job names | [Foundation Specification](../foundation-spec-v1.md) |

## Phase 1 outcomes

Phase 1 delivers a runnable modular monolith that proves the foundation:

- Real PostgreSQL 19 persistence under `core` schema with RLS verified by
  negative tests and a mutation gate.
- Authentication, tenant bootstrap, organizations, principals, spaces,
  memberships, roles, permissions, delegation grants, resource registry, audit
  logs and outbox events.
- A three-state PDP, explicit-deny precedence, single-hop delegation and
  two-stage security trimming.
- OpenAPI 3.1 HTTP endpoints behind bearer authentication.
- Contract-driven tests across Rust, JSON Schema and TypeScript/Zod.

Detailed scope is in [mvp-scope.md](mvp-scope.md). The delivery plan is in
[phase-1-task-breakdown.md](../plan/phase-1-task-breakdown.md).
