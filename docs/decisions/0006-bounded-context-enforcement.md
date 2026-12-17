# ADR 0006: Bounded Context Enforcement

- Status: Accepted
- Date: 2026-12-16
- Deciders: JIXIA Architecture Group
- Supersedes: none

## Status

Accepted. Phase 0 implements the Rust crate boundary split and static checks;
Phase 1 adds SQLx adapters behind the same ports and wrapper rules.

## Context

Modular monolith modules rot when cross-module access relies on conventions.
A repository in one context starts joining another context's tables, or an HTTP
handler calls an internal module function directly. The architecture must
enforce context boundaries with compiler, dependency-graph and database checks
rather than documentation alone.

## Decision

- **PostgreSQL 19 schema-per-bounded-context:** the shared kernel lives in the
  `core` schema with the 17 Phase 0 tables. Later contexts own dedicated
  schemas and never read another context through cross-schema views.
- **Rust Port Trait boundary:** cross-context access goes through traits in
  `crates/kernel-boundary` or the owning domain crate. Every tenant-scoped
  method requires `&TenantTxGuard<'_>` and returns contract DTOs, not database
  rows.
- **Strict workspace dependency DAG:** `apps/server` depends on
  `crates/kernel` and domain crates; `crates/kernel` depends on domain crates,
  `kernel-boundary` and contracts; domain crates depend on boundary and
  contracts; boundary depends only on contracts. Cross-schema view expansion is
  forbidden.
- **`cargo-deny` wrapper enforcement:** Phase 0 bans `sqlx`, `axum`, `tokio`
  and `chrono` globally. Phase 1 upgrades `[bans]` by attaching `wrappers` to
  each denied crate entry (for example `{ crate = "sqlx", wrappers =
  ["jixia-kernel"] }` and `{ crate = "axum", wrappers = ["jixia-server"] }`)
  so database and HTTP runtime dependencies exist only in their designated
  wrapper crates.
- **Static checks:** `scripts/verify_contracts.py` verifies the Phase 0 crate
  manifest boundaries and dependency allowlists.

## Consequences

- Domain logic is testable without a database and without HTTP.
- A cross-context feature requires an explicit port and contract instead of
  reaching into another schema.
- `sqlx` queries are isolated in `crates/kernel`; replacing drivers or adding
  read models happens behind ports.
- Schema migrations must be owned by the context that owns the schema.

## Evidence

- Experiment E demonstrated that schema-per-bounded-context boundaries combined
  with crate dependency restrictions prevented cross-context schema access that
  informal module conventions had allowed.
- Phase 0 `cargo-deny` confirms the dependency graph contains no `sqlx`,
  `axum`, `tokio` or `chrono` packages in the contract crates.
- `scripts/verify_contracts.py` enforces allowed production dependencies:
  `crates/contracts` allows only `serde`, `jiff` and `uuid`;
  `crates/kernel-boundary` allows only `jixia-contracts`.

## Alternatives

- **Modular monolith with conventions only:** rejected; experiment E showed
  convention boundaries drift without mechanical enforcement.
- **Cross-schema database views:** rejected because views hide ownership,
  bypass RLS review and create implicit coupling.
- **Separate services per context in Phase 1:** rejected because transaction
  boundaries for audit and outbox would fragment too early.
- **One shared Rust crate for all modules:** rejected because it removes
  compile-time visibility control and allows circular dependencies.
