# AI Agent Guidelines

This document defines how AI agents must work in the JIXIA repository. It extends
[AGENTS.md](../../AGENTS.md) and is enforced by
[scripts/verify_contracts.py](../../scripts/verify_contracts.py) and the four CI
jobs in [.github/workflows/ci.yml](../../.github/workflows/ci.yml).

## Cold start reading order

1. [README.md](../../README.md)
2. [AGENTS.md](../../AGENTS.md)
3. [docs/foundation-spec-v1.md](../foundation-spec-v1.md)
4. The module relevant to the task, its contracts and its ADRs.

Never start editing from guesses. Verify repository facts and frozen names
first.

## Behavioral rules

- Answer in the user's requested language for conversation, but keep every
  repository artifact English-only.
- If a contract is genuinely ambiguous, stop and ask the coordinator or user.
  Do not guess frozen names, prefixes, table names, paths, error codes or CI
  job names.
- Do not use subagents unless the task explicitly permits it.
- Keep changes inside the requested scope. Delete obsolete code immediately;
  never leave dead code or temporary compatibility shims.
- Do not add dependencies casually. Phase 0 production Rust crates allow only
  the dependencies listed in the architecture contract. The frontend package
  allows dev tooling only and no UI framework.
- Never re-enable a banned dependency. The `chrono` crate is permanently banned
  in favor of `jiff` and `jiff-sqlx`.
- Never introduce a database image other than PostgreSQL 19. The CI image is
  `postgres:19-alpine3.25`.

## Testing and verification protocol

- Write a failing test first for every defect or new invariant.
- Prefer real execution over mocks. PostgreSQL checks run against a real
  PostgreSQL 19 container. Differential checks run real Rust, Ajv and Zod
  validators over the committed corpus.
- Run all mandatory commands from
  [AGENTS.md](../../AGENTS.md#8-mandatory-commands) before declaring completion.
- Record command exits, PBT seed and case counts, corpus counts and mutation
  gate notices in delivery reports.
- If a gate fails, fix the root cause. Sleep loops, retries, skipped assertions
  and raised tolerances are prohibited.

## Contract change checklist

When changing a contract:

- [ ] Update the JSON Schema in `contracts/schemas/v1/`.
- [ ] Update the Rust DTO or validator in `crates/contracts`.
- [ ] Regenerate OpenAPI or TypeScript/Zod outputs and commit the generated
      files under `packages/api-client/src/generated`.
- [ ] Add or update valid, invalid and boundary fixtures, keeping the boundary
      corpus at 500 or more cases.
- [ ] Run the Rust/JSON Schema parity test and the three-way differential test.
- [ ] Update the matching documentation and ADR if a decision changes.

## Forbidden actions

- Force pushing shared branches, pushing to `main`, merging your own pull
  request, deleting repository data or modifying secrets.
- Weakening `FORCE ROW LEVEL SECURITY`, `jixia_app` grants, audit append-only
  controls or hop count limits.
- Adding `unsafe`, lint escape attributes, production `unwrap()`/`expect()`,
  `@ts-ignore`, `@ts-expect-error` or `any`.
- Writing CJK text or non-English identifiers into the repository.
- Reporting completion without real command evidence.
