# Phase 1 Task Breakdown

Phase 1 turns the Phase 0 executable baseline into a runnable modular monolith.
Fourteen atomic tasks are grouped into Waves 0 through 4. Every task names its
goal, dependencies, acceptance criteria and primary files. Work starts only
after every Layer A gate in
[acceptance-criteria.md](acceptance-criteria.md) passes.

## Wave 0: Foundation runtime

### P1-T01: Workspace runtime bootstrap and migration pipeline

- Goal: Extend the Cargo workspace with `apps/server`, `crates/kernel` and
  domain crates; add SQLx PostgreSQL 19 connection configuration and a
  migration runner that applies `contracts/database/v1/core-schema.sql` as the
  baseline migration.
- Dependencies: none.
- Acceptance: `cargo check --workspace` passes offline; migrations create the
  17 `core.*` tables on a fresh `postgres:19-alpine3.25` container; no `chrono`,
  no UI dependencies and `publish = false` on all internal crates; `deny.toml`
  updated with Phase 1 wrappers per the architecture upgrade rule.
- Files: `Cargo.toml`, `apps/server/Cargo.toml`, `crates/kernel/Cargo.toml`,
  `crates/domain-*/Cargo.toml`, `migrations/`, `deny.toml`, `.github/workflows/ci.yml`.

### P1-T02: Tenant transaction typestate and RLS session binding

- Goal: Implement `TenantConnection` with SQLx so `TenantTxGuard::begin` opens a
  transaction and executes `SELECT set_config('app.current_tenant_id', $1, true)`
  before any query; enforce fail-closed behavior after commit and rollback.
- Dependencies: P1-T01.
- Acceptance: Every repository method requires `&TenantTxGuard`; forged contexts
  are impossible outside `crates/kernel`; missing or empty tenant setting yields
  zero rows and rejects writes on all 17 tables; integration test under 1,000
  concurrent cross-tenant probes reports zero leakage.
- Files: `crates/kernel/src/tenant_tx.rs`, `crates/kernel/src/pool.rs`,
  `crates/kernel/tests/tenant_tx.rs`.

### P1-T03: Authentication, sessions and credential handling

- Goal: Implement password hashing, token issuance, `POST /api/v1/auth/login`,
  `POST /api/v1/auth/register`, `POST /api/v1/auth/logout` and
  `GET /api/v1/auth/me`, including uniform `401 UNAUTHENTICATED` responses and
  tenant `allow_self_registration` enforcement.
- Dependencies: P1-T01, P1-T02.
- Acceptance: Unknown tenant and wrong password return identical `401`
  problems; `X-Tenant-Id` is ignored; login and register return strict
  `AuthSessionResponse` with `access_token`, `token_type: "Bearer"`,
  `expires_at` and `principal`, and registration also returns the atomically
  created personal organization; disabled self-registration returns
  `403 FORBIDDEN`; secrets are never returned or logged.
- Files: `crates/kernel/src/auth/*`, `apps/server/src/handlers/auth.rs`,
  `crates/domain-identity/*`.

### P1-T04: System bootstrap and personal organization provisioning

- Goal: Implement `systemBearerAuth` middleware,
  `POST /api/v1/system/tenants`,
  `GET /api/v1/system/tenants/{tenant_id}` and
  `POST /api/v1/system/tenants/{tenant_id}/bootstrap-admin`, plus the
  idempotent self-hosted bootstrap using `JIXIA_BOOTSTRAP_TENANT_SLUG` and
  `JIXIA_BOOTSTRAP_ADMIN_EMAIL`.
- Dependencies: P1-T02, P1-T03.
- Acceptance: Atomic tenant plus `initial_admin` creation succeeds and yields a
  personal organization; `SystemTenantCreateResponse` returns nullable
  `personal_organization` and optional nullable `initial_admin_principal` only
  when `initial_admin` is supplied; repeated bootstrap with an existing admin
  returns `409 CONFLICT`; system endpoints reject tenant bearer tokens;
  idempotency keys are honored.
- Files: `apps/server/src/handlers/system.rs`, `crates/domain-identity/src/bootstrap.rs`,
  `apps/server/src/bootstrap_env.rs`.

## Wave 1: Identity, tenancy and spaces

### P1-T05: Organizations and principals lifecycle

- Goal: Implement organization and principal CRUD, lifecycle transitions,
  credentials listing and revocation, and personal organization archive on
  human revocation.
- Dependencies: P1-T02, P1-T03.
- Acceptance: All transitions follow the frozen state machine and return
  `INVALID_STATE_TRANSITION` on illegal pairs; principal identifier prefix
  matches kind; personal organization is archived atomically with human
  revocation; RLS and composite foreign keys prevent cross-tenant references.
- Files: `crates/domain-identity/src/{organization,principal,credential}.rs`,
  `apps/server/src/handlers/{organizations,principals,credentials}.rs`.

### P1-T06: Memberships, roles, permissions and role assignments

- Goal: Implement organization and space memberships, roles, permissions, role
  permission bindings and role assignments with the frozen scope checks.
- Dependencies: P1-T05.
- Acceptance: Membership transitions match the frozen matrix; roles and
  assignments reject scope mismatches in SQL, Rust and HTTP; duplicate
  capability permissions return `409 CONFLICT`; list endpoints paginate with
  UUIDv7 keyset cursors.
- Files: `crates/domain-identity/src/{membership,role,permission,assignment}.rs`,
  `apps/server/src/handlers/{memberships,roles,permissions,role_assignments}.rs`.

### P1-T07: Spaces, policies and configurations

- Goal: Implement space CRUD, lifecycle transitions, visibility enforcement,
  space policies and optimistic-locking space configurations.
- Dependencies: P1-T05.
- Acceptance: Spaces always require an organization; deleted spaces are
  terminal and keep their slug; public visibility requires same-tenant
  authenticated principal; stale configuration version returns
  `412 PRECONDITION_FAILED`; policy capability patterns are validated.
- Files: `crates/domain-space/src/*`, `apps/server/src/handlers/spaces.rs`.

## Wave 2: Authorization, audit and resources

### P1-T08: PDP kernel and delegation evaluation

- Goal: Wire the pure PDP from `crates/contracts` into the application layer,
  implement `POST /api/v1/authz/check`, policy matching and single-hop
  delegation evaluation.
- Dependencies: P1-T02, P1-T06, P1-T07.
- Acceptance: Explicit deny wins over allow and require_approval; non-active
  principals and deleted spaces always deny; delegation attenuation holds
  `Effective(Grant) subseteq Effective(Delegator) intersect Grant.capabilities`;
  `max_depth != 1`, self, expired and revoked grants return `INVALID_DELEGATION`.
- Files: `crates/domain-authz/src/*`, `apps/server/src/handlers/authz.rs`,
  `crates/kernel/src/repositories/policies.rs`.

### P1-T09: PEP, two-stage security trimming and approval gate

- Goal: Enforce PDP decisions in every handler, implement list-stage tenant
  filtering with tenant-prefixed indexes and object-stage checks, and implement
  the `RequireApproval` gate for agent and high-risk actions.
- Dependencies: P1-T08.
- Acceptance: Every mutating handler calls the PEP; list endpoints never return
  foreign-tenant or deleted objects; `RequireApproval` blocks side effects and
  records an approval request; prompt text cannot alter capability or policy
  selection; authorization paths stay near the measured `0.209ms` and
  `0.500ms` baselines.
- Files: `crates/domain-authz/src/{pep,trimming,approval}.rs`,
  `apps/server/src/middleware/pep.rs`.

### P1-T10: Bidirectional audit channels and dedicated audit pool

- Goal: Implement allow audit commits in the business transaction and denied /
  require_approval audit writes through a dedicated `audit_pool`, plus
  append-only guarantees.
- Dependencies: P1-T08, P1-T09.
- Acceptance: Primary pool saturation does not block denied audit writes; no
  `PoolTimedOut` deadlock reproduction remains; `update` and `delete` on audit
  logs fail with SQLSTATE `42501`; audit reason codes are stable.
- Files: `crates/kernel/src/audit/*`, `crates/domain-audit/src/*`,
  `apps/server/src/handlers/audit_logs.rs`.

### P1-T11: Resource registry and resolve

- Goal: Implement resource registry CRUD and `POST /api/v1/resources/resolve`
  using the exhaustive `ResourceScope` union and tenant-scoped visibility.
- Dependencies: P1-T07, P1-T08.
- Acceptance: Resources never store domain payload; scope consistency is
  enforced; resolving a foreign-tenant or deleted resource returns `404`; list
  queries use `(tenant_id, resource_kind, resource_scope)`.
- Files: `crates/domain-resources/src/*`, `apps/server/src/handlers/resources.rs`.

## Wave 3: Interfaces and delivery

### P1-T12: Full HTTP contract implementation

- Goal: Implement all 62 operations from
  `contracts/openapi/v1/core-api.yaml` with RFC 9457 problems, the ten error
  codes, pagination, optimistic locking, idempotency keys and strict unknown
  field rejection.
- Dependencies: P1-T03 through P1-T11.
- Acceptance: Every OpenAPI operation has a handler and integration test;
  unauthorized access is limited to the four whitelisted operations;
  `Idempotency-Key` conflicts return `409 IDEMPOTENCY_KEY_CONFLICT`; generated
  client types match runtime responses with zero drift.
- Files: `apps/server/src/{router,errors,idempotency,pagination}.rs`,
  `apps/server/tests/*`.

### P1-T13: Transactional outbox dispatcher

- Goal: Implement the outbox dispatcher with correlation, causation, hop count
  enforcement (`MAX_EVENT_HOP_COUNT = 8`), retry backoff, dead-lettering and
  retention cleanup.
- Dependencies: P1-T09, P1-T10.
- Acceptance: Events commit atomically with business writes; `hop_count > 8`
  is rejected; dispatched events are retained 30 days and dead letters
  permanently; consumer idempotency on `event_id` is tested.
- Files: `crates/kernel/src/outbox/*`, `crates/domain-events/src/*`.

### P1-T14: End-to-end hardening and acceptance evidence

- Goal: Execute Layer B acceptance coverage: real HTTP E2E flows, property
  tests, differential fixtures, database security tests, concurrency probes,
  load checks and audit/outbox recovery scenarios.
- Dependencies: P1-T01 through P1-T13.
- Acceptance: Every Layer B criterion in
  [acceptance-criteria.md](acceptance-criteria.md) has recorded evidence;
  zero known cross-tenant leaks; all gates green in CI; no skipped assertions.
- Files: `tests/e2e/*`, `tests/security/*`, `tests/load/*`,
  `docs/plan/phase-1-evidence.md`.

## Dependency DAG

```mermaid
graph TD
    T01[P1-T01 Workspace and migrations]
    T02[P1-T02 TenantTx typestate]
    T03[P1-T03 Auth and sessions]
    T04[P1-T04 System bootstrap]
    T05[P1-T05 Organizations and principals]
    T06[P1-T06 Memberships and roles]
    T07[P1-T07 Spaces and policies]
    T08[P1-T08 PDP and delegation]
    T09[P1-T09 PEP and trimming]
    T10[P1-T10 Audit channels and audit pool]
    T11[P1-T11 Resource registry]
    T12[P1-T12 Full HTTP contract]
    T13[P1-T13 Outbox dispatcher]
    T14[P1-T14 E2E hardening]

    T01 --> T02
    T02 --> T03
    T02 --> T04
    T03 --> T04
    T02 --> T05
    T03 --> T05
    T05 --> T06
    T05 --> T07
    T02 --> T08
    T06 --> T08
    T07 --> T08
    T08 --> T09
    T08 --> T10
    T09 --> T10
    T07 --> T11
    T08 --> T11
    T03 --> T12
    T04 --> T12
    T05 --> T12
    T06 --> T12
    T07 --> T12
    T08 --> T12
    T09 --> T12
    T10 --> T12
    T11 --> T12
    T09 --> T13
    T10 --> T13
    T12 --> T14
    T13 --> T14
```

## Parallelization notes

- Wave 1 tasks P1-T05 and P1-T07 share the tenant transaction and principal
  foundations; P1-T06 depends on P1-T05.
- Wave 2 P1-T11 can proceed after P1-T07 and P1-T08 while P1-T09 and P1-T10
  complete.
- P1-T12 is the integration point; it starts only when all Wave 2 tasks are
  merged.
