# RFC 0001: Phase 0 Core Boundaries and Contracts

- RFC: 0001
- Title: Phase 0 Core Boundaries and Contracts
- Status: Accepted
- Date: 2026-12-16
- Authors: JIXIA Architecture Group
- Related ADRs:
  [ADR 0001](../decisions/0001-modular-monolith-and-tech-stack.md),
  [ADR 0002](../decisions/0002-multi-tenant-quad-defense-isolation.md),
  [ADR 0003](../decisions/0003-hybrid-authorization-and-two-stage-security-trimming.md),
  [ADR 0004](../decisions/0004-bidirectional-audit-channels-and-dedicated-audit-pool.md),
  [ADR 0005](../decisions/0005-openapi-contract-first-and-cross-engine-parity.md),
  [ADR 0006](../decisions/0006-bounded-context-enforcement.md)

## Summary

This RFC freezes the executable architecture baseline for JIXIA OS: a modular
monolith on Rust, Axum, Tokio, SQLx, PostgreSQL 19, `jiff` and a TanStack Start
frontend in later phases. It defines tenant isolation, hybrid authorization,
audit channels, contract-first APIs, bounded context enforcement, typed
prefixed UUIDv7 identifiers and the frozen Phase 0 deliverables.

## Motivation

Without executable contracts, architecture rules live in prose and drift
between the database, the Rust code, the OpenAPI document and the frontend.
Phase 1 needs a zero-ambiguity starting point where illegal states are
unrepresentable and every boundary has an automated gate.

## Guide-level explanation

- Tenant data is always accessed inside a typed transaction guard bound to one
  tenant. PostgreSQL 19 enforces row level security even for the table owner
  because policies are `FORCE`d.
- Authorization combines structured assignments with space policies and returns
  `allow`, `deny` (explicit deny first) or `require_approval`.
- Delegation is single-hop and attenuating (`max_depth = 1`).
- Allowed audit records commit atomically with the business transaction while
  denied and approval-gated decisions go to a dedicated audit pool.
- APIs are contract-first OpenAPI 3.1 with strict JSON Schema and Zod parity.
- Identifiers are typed prefixed UUIDv7 values at the boundary and UUIDv7 in
  PostgreSQL.

## Reference-level specification

### Scope

Phase 0 delivers Foundation Specification v1.0, ten ADRs, the PostgreSQL 19
DDL and RLS verification scripts, OpenAPI 3.1 and JSON Schema contracts, 1,862
boundary fixtures, zero-runtime-IO Rust crates, TypeScript/Zod generation and
three-way differential testing, static guardrails and four CI jobs.

### Frozen invariants

1. English only in the repository.
2. PostgreSQL 19 only; all 17 tables in `core`; `ENABLE` and `FORCE` RLS with a
   fail-closed `tenant_isolation` policy on every table.
3. `jiff` and `jiff-sqlx` are the Rust time stack; `chrono` is forbidden in all
   dependency positions.
4. Zero escape hatches: no `unsafe`, no lint suppression attributes, no
   production `unwrap()`/`expect()`, no TypeScript `any` or suppression comments.
5. Decisions D1-D6 are implemented without optional branches or compatibility
   shims.
6. Exactly four unauthenticated HTTP operations: `/healthz`, `/readyz`,
   `/api/v1/auth/login`, `/api/v1/auth/register`.
7. RLS mutation gate proves that weakening a policy is detected.

### Interfaces

- Rust contracts: `crates/contracts`.
- Boundary typestates: `crates/kernel-boundary` with at least three
  `compile_fail` doctests.
- Database: `contracts/database/v1/core-schema.sql`,
  `verify-rls.sql`, `verify-rls-mutation.sql`.
- HTTP: `contracts/openapi/v1/core-api.yaml`.
- Schemas and fixtures: `contracts/schemas/v1` and `contracts/fixtures`.
- Client tooling: `packages/api-client` with generation, strict typecheck and
  three-way differential tests.
- Guardrails: `scripts/verify_contracts.py` and `.github/workflows/ci.yml`.

### CI jobs

The four job identifiers and display names are frozen in the Foundation
Specification and verified by static checks.

## Drawbacks

- Contract duplication across JSON Schema, OpenAPI components, Rust DTOs and
  Zod schemas requires generator scripts and differential fixtures.
- `FORCE ROW LEVEL SECURITY` adds policy evaluation overhead to every query;
  tenant-prefixed indexes keep the measured authorization paths under a
  millisecond.
- Single-hop delegation is less flexible than transitive delegation but avoids
  unbounded authority chains and makes attenuation provable.

## Rationale and alternatives

- **Rejected: pure ReBAC.** Object-graph traversal was slower and harder to
  explain than structured policy plus capability checks; see
  [ADR 0003](../decisions/0003-hybrid-authorization-and-two-stage-security-trimming.md).
- **Rejected: utoipa-first API generation.** Five measured hard flaws in
  utoipa and cross-engine timestamp/unknown-field drift led to contract-first
  OpenAPI with explicit strict schemas; see
  [ADR 0005](../decisions/0005-openapi-contract-first-and-cross-engine-parity.md).
- **Rejected: microservices for Phase 1.** A modular monolith with schema and
  dependency enforcement keeps transactional audit/outbox guarantees simple.
- **Rejected: single audit channel.** A saturated primary pool caused
  `PoolTimedOut` deadlock behavior when denied decisions shared the main pool;
  see [ADR 0004](../decisions/0004-bidirectional-audit-channels-and-dedicated-audit-pool.md).

## Evidence

- Tenant isolation: 1,000 concurrent cross-tenant probes with zero leakage;
  see [ADR 0002](../decisions/0002-multi-tenant-quad-defense-isolation.md).
- Authorization queries: PostgreSQL 19 `EXPLAIN ANALYZE` measured `0.209ms` for
  list-stage trimming and `0.500ms` for object-level checks; see
  [ADR 0003](../decisions/0003-hybrid-authorization-and-two-stage-security-trimming.md).
- Audit channel deadlock reproduction: saturated primary pool produced
  `PoolTimedOut`; dedicated `audit_pool` removed the dependency; see
  [ADR 0004](../decisions/0004-bidirectional-audit-channels-and-dedicated-audit-pool.md).
- Contract drift: experiment D demonstrated Zod `.strip()` and UTC `Z` drift;
  see [ADR 0005](../decisions/0005-openapi-contract-first-and-cross-engine-parity.md).
- Boundary enforcement: experiment E demonstrated schema-per-context and crate
  wrapper enforcement; see
  [ADR 0006](../decisions/0006-bounded-context-enforcement.md).

## Compatibility

Phase 0 is the compatibility baseline. Identifier prefixes, table names,
endpoint security boundaries, error codes and CI job names may not change
without a new accepted ADR and a synchronized update of all contracts and
fixtures.

## Test plan

- Rust: format, Clippy with warnings denied, `cargo-deny`, 1,000-case PBT,
  `compile_fail` doctests, OpenAPI conformance, Rust/JSON Schema differential.
- PostgreSQL 19: schema DDL, fail-closed RLS verification and mutation gate on
  a real `postgres:19-alpine3.25` container.
- TypeScript/Zod: deterministic generation, zero drift, strict typecheck and
  three-way differential over the boundary corpus.
- Static guardrails: language, links, forbidden dependencies, table and RLS
  presence, CI jobs, OpenAPI whitelist and schema strictness.

## Unresolved questions

- Phase 1 transport for outbox dispatch is deferred to task `P1-T13` and does
  not affect the envelope contract.
- Plugin runtime sandbox selection is explicitly out of scope until after
  Phase 1.

## Future possibilities

- Bounded-context schemas beyond `core` with port-only cross-context access.
- Wasmtime-backed plugin host implementing the reserved plugin contract.
- Additional external event payload version schemas.
