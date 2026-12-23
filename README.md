# JIXIA

JIXIA OS is an authorization-first collaboration kernel for humans, agents and
services. Start here: read [AGENTS.md](AGENTS.md) for mandatory engineering
rules, then read the single architecture entry point,
[docs/foundation-spec-v1.md](docs/foundation-spec-v1.md), which links all ten
foundation modules, the ten evidence-driven ADRs, the executable contracts and
the Phase 1 delivery plan.

## Repository baseline

Phase 0 establishes the executable architecture baseline:

- Foundation Specification v1.0 across product, domain, architecture, RFC,
  delivery plan, acceptance criteria and ADR modules.
- PostgreSQL 19 authoritative DDL for 17 `core.*` tables with fail-closed
  `FORCE ROW LEVEL SECURITY`, least-privilege `jixia_app` grants, append-only
  audit logs and an RLS mutation gate.
- OpenAPI 3.1.0 contract, 48 strict JSON Schema documents and a deterministic
  boundary corpus with 1,862 cases.
- Zero-runtime-IO Rust contract crates (`crates/contracts` and
  `crates/kernel-boundary`) with typestate `compile_fail` doctests and
  property-based invariants.
- TypeScript/Zod generation and a three-way Rust, JSON Schema and Zod
  differential gate in `packages/api-client`.
- Static repository guardrails in `scripts/verify_contracts.py` and five
  frozen CI jobs in `.github/workflows/ci.yml`.

Phase 0 intentionally contained no production runtime server, no database
migration runtime and no frontend pages. Phase 1 Waves 0 through 2 deliver the
runtime server in `apps/server`, SQLx PostgreSQL 19 migrations `0001` through
`0003`, the domain crates under `crates/`, dual main/audit pools with the
`PgTenantTx` typestate, and the authentication, identity, spaces, RBAC,
governance, authorization and resource APIs covering all 62 OpenAPI
operations. Phase 1 Wave 3 closes out full 62/62 live differential contract
coverage and prepares the transactional outbox dispatcher. Phase 1 execution
starts from
[docs/plan/phase-1-task-breakdown.md](docs/plan/phase-1-task-breakdown.md).

## Quick verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check bans licenses
PROPTEST_CASES=1000 cargo test --workspace -- --nocapture
pnpm install --no-frozen-lockfile
pnpm --filter @jixia/api-client run gen
git diff --exit-code packages/api-client/src/generated
pnpm --filter @jixia/api-client run typecheck
pnpm --filter @jixia/api-client run test:differential
python scripts/verify_contracts.py
```

## Navigation

| Area | Entry point |
|---|---|
| Engineering rules | [AGENTS.md](AGENTS.md) |
| Foundation Specification | [docs/foundation-spec-v1.md](docs/foundation-spec-v1.md) |
| Product scope | [docs/product/mvp-scope.md](docs/product/mvp-scope.md) |
| Domain model | [docs/domain/overview.md](docs/domain/overview.md) |
| Authorization | [docs/domain/authorization-and-capability.md](docs/domain/authorization-and-capability.md) |
| Architecture | [docs/architecture/core-architecture.md](docs/architecture/core-architecture.md) |
| Database contract | [contracts/database/v1/core-schema.sql](contracts/database/v1/core-schema.sql) |
| HTTP contract | [contracts/openapi/v1/core-api.yaml](contracts/openapi/v1/core-api.yaml) |
| ADR index | [docs/decisions/README.md](docs/decisions/README.md) |
| Phase 1 plan | [docs/plan/phase-1-task-breakdown.md](docs/plan/phase-1-task-breakdown.md) |
| Acceptance criteria | [docs/plan/acceptance-criteria.md](docs/plan/acceptance-criteria.md) |
| AI agent guidelines | [docs/engineering/ai-agent-guidelines.md](docs/engineering/ai-agent-guidelines.md) |
