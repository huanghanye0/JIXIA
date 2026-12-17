# Acceptance Criteria

Two gates define completion. Layer A proves Phase 0 is a complete, executable
foundation. Layer B proves Phase 1 is a runnable, secure product slice. No
criterion may be skipped, weakened or replaced by prose.

## Layer A: Phase 0 completeness gate

### A1. Specification and ADRs

- [ ] `docs/foundation-spec-v1.md` links all ten foundation modules, all ten
      ADRs, contracts, plans, `AGENTS.md`, CI and repository guardrails.
- [ ] All module documents exist and contain substantive, English-only content.
- [ ] Ten ADRs `0001` through `0010` plus template and index exist, each with
      Status, Context, Decision, Consequences, Evidence and Alternatives.
- [ ] Every state matrix (Tenant, Organization, Principal, Credential, Space,
      Membership, DelegationGrant, AgentRun) is documented and matches Rust.
- [ ] Authorization document includes three-state evaluation order, explicit
      deny precedence, single-hop delegation, two-stage security trimming,
      RequireApproval gate and seven HTTP/SQL end-to-end traces with negative
      counterexamples.
- [ ] Phase 1 plan contains Waves 0-4, fourteen atomic tasks `P1-T01` through
      `P1-T14` and a dependency DAG.

### A2. Database contract

- [ ] `contracts/database/v1/core-schema.sql` creates exactly 17 tables in
      `core` and zero business tables in `public`.
- [ ] Every table has `ENABLE` and `FORCE ROW LEVEL SECURITY`.
- [ ] Every table has one `tenant_isolation` policy with
      `app.current_tenant_id` in both `USING` and `WITH CHECK`.
- [ ] `jixia_app` is `NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS` with
      least-privilege grants and revoked `UPDATE`/`DELETE` on `audit_logs`.
- [ ] Append-only audit trigger exists and rejects mutation with SQLSTATE
      `42501`.
- [ ] `verify-rls.sql` exits 0 on `postgres:19-alpine3.25` and prints
      `ALL RLS CHECKS PASSED`.
- [ ] `verify-rls-mutation.sql` exits 0, reports
      `mutation_detected = true` for weakened `WITH CHECK (true)`, restores the
      policy and prints `ALL RLS MUTATION GATE CHECKS PASSED`.

### A3. Rust contracts and typestates

- [ ] Workspace members are `crates/contracts` and `crates/kernel-boundary`;
      both set `publish = false`.
- [ ] `crates/contracts` production dependencies are only `serde`, `jiff`,
      `uuid`; `crates/kernel-boundary` depends only on `jixia-contracts`.
- [ ] All 17 identifier classes and 19 concrete prefixes parse and serialize
      strictly with UUIDv7 validation.
- [ ] All eight state machine transition functions return
      `INVALID_STATE_TRANSITION` on illegal pairs.
- [ ] PDP explicit-deny priority, status gates, delegation attenuation,
      timestamp strictness and event hop limit are implemented.
- [ ] At least three `compile_fail` doctests exist and pass.
- [ ] `cargo fmt --all -- --check` exits 0.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` exits 0.
- [ ] `cargo deny check bans licenses` exits 0 with no `chrono`, `sqlx`,
      `axum` or `tokio`.
- [ ] `PROPTEST_CASES=1000 cargo test --workspace -- --nocapture` passes with
      printed seed and case counts for all six invariant groups, including all
      state machines.
- [ ] Rust and JSON Schema agree on every fixture (zero mismatches).

### A4. OpenAPI, schemas and three-way differential

- [ ] `contracts/openapi/v1/core-api.yaml` is valid OpenAPI 3.1.0 with exactly
      four `security: []` operations: `/healthz`, `/readyz`,
      `/api/v1/auth/login`, `/api/v1/auth/register`.
- [ ] Every other operation has explicit non-empty `security` referencing
      `bearerAuth` or `systemBearerAuth`.
- [ ] All object schemas in OpenAPI and `contracts/schemas/v1` use
      `additionalProperties: false`.
- [ ] Error code table contains the ten frozen codes.
- [ ] Boundary corpus contains at least 500 cases (currently 1,858 across 48
      schemas) covering timestamps, whitespace, unknown fields, omitted optional
      fields, cross-field organization owner invariants, tagged unions, enums,
      hop count, max depth and UUID version variants.
- [ ] `POST /api/v1/auth/login` and `POST /api/v1/auth/register` return strict
      `AuthSessionResponse` values (`access_token`, `token_type: "Bearer"`,
      `expires_at`, `principal`; registration includes `personal_organization`),
      and `SystemTenantCreateResponse` keeps `personal_organization` and
      `initial_admin_principal` nullable when `initial_admin` is omitted.
- [ ] `pnpm install --frozen-lockfile` succeeds.
- [ ] `pnpm --filter @jixia/api-client run gen` is deterministic and
      `git diff --exit-code packages/api-client/src/generated` is clean.
- [ ] `pnpm --filter @jixia/api-client run typecheck` exits 0 in strict mode.
- [ ] `pnpm --filter @jixia/api-client run test:differential` reports zero
      differences across Rust, Ajv JSON Schema and Zod.
- [ ] `packages/api-client` has no React, TanStack or UI dependency and no UI
      component file.

### A5. Guardrails, language and CI

- [ ] `python scripts/verify_contracts.py` exits 0 with zero failures.
- [ ] Repository contains zero CJK characters, zero broken Markdown links, zero
      `chrono` dependency entries and zero forbidden database image tags.
- [ ] CI has exactly four jobs with frozen identifiers and names:
      `rust-contracts-and-deny`, `postgres19-rls-verify`,
      `openapi-ts-zod-parity`, `spec-static-guardrails`.
- [ ] CI uses `postgres:19-alpine3.25`, a SHA-256 aware manual git checkout
      (`git init --object-format=sha256`), `actions/setup-node@v4`,
      `pnpm/action-setup@v4` and a Rust toolchain setup action.
- [ ] Branch is pushed from an isolated worktree and a pull request targets
      `main` without merging it.

## Layer B: Phase 1 runnable acceptance gate

### B1. Runtime and tenancy

- [ ] `apps/server` starts against PostgreSQL 19 in a fresh container.
- [ ] Migrations reproduce the 17 core tables and FORCE RLS on all of them.
- [ ] Self-hosted bootstrap creates the default tenant, first human admin and
      personal organization idempotently from environment variables.
- [ ] `POST /api/v1/system/tenants` supports atomic `initial_admin`, and
      `bootstrap-admin` returns `409 CONFLICT` when an admin exists.
- [ ] Login does not enumerate tenants; unknown tenant and wrong password both
      return `401 UNAUTHENTICATED`; `X-Tenant-Id` is never trusted.

### B2. Authorization behavior

- [ ] Every list endpoint enforces stage-1 RLS and tenant-prefixed index usage.
- [ ] Every mutating endpoint passes through the PEP and PDP.
- [ ] Explicit deny overrides allow and require_approval in live HTTP checks.
- [ ] Non-active principals and deleted spaces always deny.
- [ ] Delegation enforces `max_depth = 1` and attenuation at runtime; expired,
      revoked and self delegations fail with `INVALID_DELEGATION`.
- [ ] RequireApproval blocks high-risk agent actions and resists indirect
      prompt injection.
- [ ] Authorization path latency remains aligned with the recorded `0.209ms`
      list-stage and `0.500ms` object-stage `EXPLAIN ANALYZE` evidence.

### B3. Audit, outbox and resources

- [ ] Allowed decisions commit atomically with business rows and outbox events.
- [ ] Denied and require_approval decisions never block or deadlock when the
      primary pool is saturated; the dedicated `audit_pool` path is exercised.
- [ ] `jixia_app` updates and deletes on `core.audit_logs` fail with SQLSTATE
      `42501`.
- [ ] Outbox dispatcher enforces `hop_count <= 8`, tracks causation and moves
      exhausted retries to `dead_letter` permanently.
- [ ] Dispatched outbox events respect 30-day retention; audit logs respect
      365-day hot retention.
- [ ] Resource registry resolves valid `ResourceRef` values and rejects
      cross-tenant, deleted or malformed scopes.

### B4. API contract and client parity

- [ ] Every OpenAPI operation has a handler and live integration test.
- [ ] Unknown JSON fields are rejected by all handlers.
- [ ] Invalid state transitions return `409` with
      `INVALID_STATE_TRANSITION`.
- [ ] Idempotency key conflicts return `409 IDEMPOTENCY_KEY_CONFLICT`.
- [ ] Pagination uses UUIDv7 keyset cursors with default 20 and maximum 100.
- [ ] Optimistic configuration conflicts return `412 PRECONDITION_FAILED`.
- [ ] Generated TypeScript/Zod schemas validate live API responses without
      drift.

### B5. Evidence and CI

- [ ] All Layer A CI jobs remain green.
- [ ] Phase 1 E2E, property, differential, security and concurrency suites
      pass against real PostgreSQL 19 and real HTTP requests.
- [ ] No sleep, blind retry, skipped assertion, raised tolerance or lint
      suppression exists in the delivered tree.
- [ ] Release candidate evidence is recorded in the pull request with exact
      command output summaries.
