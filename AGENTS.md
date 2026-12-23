# AGENTS.md

Cold-start chain: [README.md](README.md) -> AGENTS.md -> [docs/foundation-spec-v1.md](docs/foundation-spec-v1.md).

This file is mandatory for every human and AI contributor. When a rule here
conflicts with a convenience or a local habit, this file wins.

## 1. Language and documentation

- Every code, comment, document, schema, SQL, script, fixture and commit
  message in this repository is 100 percent English. No CJK characters are
  allowed anywhere in the repository.
- Documentation lives in `docs/`. The single specification entry point is
  [docs/foundation-spec-v1.md](docs/foundation-spec-v1.md).
- Architecture decisions are recorded as ADRs under
  [docs/decisions/README.md](docs/decisions/README.md) using the required
  Status, Context, Decision, Consequences, Evidence and Alternatives sections.
- Never write a comment that explains a temporary compromise. Comments are only
  allowed for non-obvious algorithms or external protocol quirks.

## 2. Locked platform baselines

- Database: PostgreSQL 19 only. Local and CI containers use
  `postgres:19-alpine3.25`. All 17 core tables live in the `core` schema.
- Rust time handling: `jiff` and `jiff-sqlx` only. `chrono` is permanently
  forbidden as a direct dependency, transitive dependency or feature.
- Rust workspace crates set `publish = false`, `#![forbid(unsafe_code)]` and
  workspace lints. Phase 0 contract crates have no runtime IO dependencies.
- Frontend runtime stack for future phases is TanStack Start, but Phase 0
  contains no frontend page, no React dependency and no UI component.
- D1-D6 decisions in the Foundation Specification are final. Do not reopen them
  inside implementation work.

## 3. Zero escape hatches

- Never use `unsafe` in Rust.
- Never use `#[allow(...)]` or `#[expect(...)]` to suppress diagnostics.
- Never call `unwrap()` or `expect()` in production library code.
- Never use `@ts-ignore`, `@ts-expect-error` or `any` in TypeScript.
- Never weaken, skip or delete assertions to make a gate pass.
- Never weaken RLS policies, downgrade the database image or bypass CI jobs.
- The only intentional failing code is inside `compile_fail` doctest blocks.

## 4. Determinism and verification

- Prefer strict types, static checks, shared tools and automated tests over
  prose reminders.
- A task is not complete without real execution evidence: format, Clippy,
  cargo-deny, PBT, OpenAPI conformance, Rust/JSON Schema parity, three-way
  differential, PostgreSQL 19 RLS verification, the RLS mutation gate and
  `scripts/verify_contracts.py`.
- Fix root causes. Sleep loops, blind retries, hard-coded delays and reduced
  assertions are forbidden.
- Red-green TDD: first add a reproducing failing test, then implement the root
  fix and prove the test passes.
- Property-based tests run at least 1,000 cases per property with a recorded
  seed. Cross-engine fixtures require zero accept/reject drift.
- Do not fabricate verification output. Paste real command summaries and
  evidence into delivery reports.

## 5. Contract discipline

- The OpenAPI 3.1.0 contract, strict JSON Schema Draft 2020-12 documents,
  fixtures and Rust DTOs evolve together. Changing one side without the other
  breaks the differential gate.
- Every DTO rejects unknown fields. Every object schema sets
  `additionalProperties: false`. Generated Zod schemas are wrapped with
  `.strict()`.
- Identifier prefixes, state machine transitions, error codes and job names are
  frozen by the Foundation Specification. Do not rename them.
- All 17 identifier prefixes, 17 core tables and 10 frozen error codes must
  remain present in code, contracts and documentation.

## 6. Git and pull request discipline

- Work on a feature branch created from `origin/main`. Never push directly to
  `main`. Never merge your own pull request.
- Keep commits small, English-only and scoped to the task. Never commit
  `target/`, `node_modules/` or temporary container files.
- Do not skip hooks, force-push shared branches or rewrite protected history.
- A pull request must include: scope, evidence commands with real output,
  changed-contract checklist, risks and rollback notes.

## 7. Phase 0 boundaries

Phase 0 delivers specifications, executable contracts, boundary crates,
fixtures, guardrails and CI only. It must not create `apps/server`, SQLx
runtime implementations, HTTP handlers, database migrations runtime or UI
pages. Phase 1 work must start from
[docs/plan/phase-1-task-breakdown.md](docs/plan/phase-1-task-breakdown.md)
and satisfy [docs/plan/acceptance-criteria.md](docs/plan/acceptance-criteria.md).

## 8. Mandatory commands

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

PostgreSQL 19 verification runs `contracts/database/v1/core-schema.sql`,
`contracts/database/v1/verify-rls.sql` and
`contracts/database/v1/verify-rls-mutation.sql` with `ON_ERROR_STOP=1` against
a fresh `postgres:19-alpine3.25` container.
