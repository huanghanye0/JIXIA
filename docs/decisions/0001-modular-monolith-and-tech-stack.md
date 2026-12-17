# ADR 0001: Modular Monolith and Tech Stack

- Status: Accepted
- Date: 2026-12-16
- Deciders: JIXIA Architecture Group
- Supersedes: none

## Status

Accepted and frozen for Phase 0 and Phase 1.

## Context

JIXIA OS must deliver a secure multi-tenant authorization kernel quickly while
keeping transactional audit and outbox guarantees. Phase 0 requires executable
contracts with zero runtime IO; Phase 1 requires a real HTTP service on
PostgreSQL 19. The stack must support strict cross-engine validation and durable
time handling without leaking banned time crates.

## Decision

- **Architecture:** modular monolith deployed as one service. Modules own
  bounded contexts and communicate through port traits.
- **Language and runtime:** Rust with Axum and Tokio in `apps/server`.
- **Persistence:** SQLx on PostgreSQL 19; local and CI images use
  `postgres:19-alpine3.25`.
- **Time:** `jiff` in Phase 0 contracts and `jiff` plus `jiff-sqlx` in Phase 1.
  `chrono` is permanently banned as a direct dependency, transitive dependency
  or SQLx feature.
- **Frontend direction:** TanStack Start is the future frontend stack; Phase 0
  contains no frontend runtime, no React dependency and no UI pages.
- **API contract:** OpenAPI 3.1.0 with strict JSON Schema and Zod parity.
- **Workspace discipline:** internal crates set `publish = false`, use
  `#![forbid(unsafe_code)]` and workspace lints, and are checked by
  `cargo-deny`.

## Consequences

- Phase 0 crates (`crates/contracts`, `crates/kernel-boundary`) have zero
  runtime IO dependencies and compile fast.
- `sqlx`, `axum` and `tokio` are banned in Phase 0 and permitted only through
  Phase 1 wrapper rules in `deny.toml`.
- All time values use `jiff` with canonical RFC 3339 UTC `Z` serialization.
- The modular monolith keeps allowed-audit and outbox writes in one
  transaction, avoiding distributed transactions in Phase 1.

## Evidence

- Tenant isolation under this stack held across 1,000 concurrent cross-tenant
  probes with zero leakage (see
  [ADR 0002](0002-multi-tenant-quad-defense-isolation.md)).
- PostgreSQL 19 `EXPLAIN ANALYZE` measured `0.209ms` for list-stage trimming and
  `0.500ms` for object-stage authorization queries (see
  [ADR 0003](0003-hybrid-authorization-and-two-stage-security-trimming.md)).
- Saturated primary pool reproduction produced `PoolTimedOut` and justified the
  dedicated audit pool (see
  [ADR 0004](0004-bidirectional-audit-channels-and-dedicated-audit-pool.md)).
- Cross-engine contract drift was observed in experiment D (see
  [ADR 0005](0005-openapi-contract-first-and-cross-engine-parity.md)).

## Alternatives

- **Microservices per bounded context:** rejected for Phase 1 because
  transactional audit and outbox writes would need distributed coordination and
  the authorization path would add network hops.
- **Node.js or Python backend:** rejected because compile-time identifier
  typestates and Rust workspace dependency bans provide stronger structural
  guarantees for the boundary contract.
- **`chrono` for timestamps:** rejected. The ban prevents duplicate time models
  and feature leakage through SQLx; `jiff` is the single time stack.
- **Serving React SPA inside Phase 0:** rejected because Phase 0 scope is
  contracts, guardrails and specifications only.
