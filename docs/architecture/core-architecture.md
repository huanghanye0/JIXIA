# Core Architecture

JIXIA OS is a modular monolith. A single deployable process owns the HTTP
boundary and domain modules, while database schemas, Rust crate boundaries and
port traits enforce module isolation. Phase 0 implements only the executable
contracts and boundary typestates; Phase 1 adds the runtime crates.

Decision record:
[ADR 0001](../decisions/0001-modular-monolith-and-tech-stack.md),
[ADR 0002](../decisions/0002-multi-tenant-quad-defense-isolation.md),
[ADR 0006](../decisions/0006-bounded-context-enforcement.md).

## Layering

```text
+---------------------------------------------------------------+
| Interface layer       Axum HTTP handlers, RFC 9457 mapping     |
|                       OpenAPI 3.1 request/response validation |
+---------------------------------------------------------------+
| Application layer     Use cases, PEP, idempotency, pagination, |
|                       audit channel selection, outbox writer   |
+---------------------------------------------------------------+
| Domain layer          Pure entities, state machines, PDP,      |
|                       delegation attenuation, trimming logic   |
+---------------------------------------------------------------+
| Port layer            Repository traits, Authorizer,           |
|                       OutboxWriter, DeniedAuditSink, TenantConnection |
+---------------------------------------------------------------+
| Infrastructure layer  SQLx PostgreSQL 19 adapters, RLS session |
|                       binding, dedicated audit_pool (Phase 1)  |
+---------------------------------------------------------------+
```

Rules:

- Domain and port layers never depend on Axum, Tokio, SQLx or HTTP types.
- Interface handlers never execute raw SQL; they call application use cases.
- Application use cases never construct SQL strings directly; they call ports.
- Infrastructure adapters receive a `TenantTxGuard`, never a bare connection.

## Phase 1 Rust workspace DAG

Phase 0 workspace members are `crates/contracts` and `crates/kernel-boundary`.
Phase 1 extends the same workspace with the following dependency direction:

```mermaid
graph TD
    contracts["crates/contracts (pure DTOs, IDs, state machines, PDP)"]
    boundary["crates/kernel-boundary (TenantTxGuard, Authorizer, OutboxWriter, DeniedAuditSink)"]
    domain["crates/domain-* (organizations, spaces, authz, audit, resources)"]
    kernel["crates/kernel (SQLx PostgreSQL 19 adapters, tenant session binding)"]
    server["apps/server (Axum HTTP interface, OpenAPI handlers)"]

    boundary --> contracts
    domain --> boundary
    domain --> contracts
    kernel --> domain
    kernel --> boundary
    kernel --> contracts
    server --> kernel
    server --> domain
    server --> boundary
    server --> contracts
```

Phase 0 enforces only the bottom two layers:

```text
crates/kernel-boundary -> jixia-contracts
```

Both crates are zero runtime IO. `crates/contracts` production dependencies are
only `serde`, `jiff` and `uuid`; `crates/kernel-boundary` depends only on
`jixia-contracts`.

## Compile-time and dependency ban matrix

| Crate or layer | Allowed dependencies | Forbidden dependencies |
|---|---|---|
| `crates/contracts` | `serde`, `jiff`, `uuid` | `sqlx`, `axum`, `tokio`, `chrono`, any IO crate |
| `crates/kernel-boundary` | `jixia-contracts` | HTTP, database, async runtimes, `chrono` |
| `crates/domain-*` (Phase 1) | `jixia-contracts`, `jixia-kernel-boundary` | `sqlx`, `axum`, `chrono` |
| `crates/kernel` (Phase 1) | domain crates, boundary, contracts, `sqlx`, `jiff`, `jiff-sqlx` | `axum`, `chrono` |
| `apps/server` (Phase 1) | `jixia-kernel`, domain crates, boundary, contracts, `axum`, `tokio` | `chrono` |
| `packages/api-client` | TypeScript, Zod, Ajv, OpenAPI tooling (dev) | React, TanStack, any UI framework |

The repository `deny.toml` bans `chrono`, `sqlx`, `axum` and `tokio` across the
Phase 0 dependency graph, denies wildcard version requirements while allowing
workspace paths, and enforces a permissive license allowlist. `scripts/verify_contracts.py`
re-checks the crate manifests, Cargo.lock and TypeScript package manifests.

### Phase 1 wrappers upgrade rule

Once Phase 1 runtime crates exist, update `[bans]` in `deny.toml` with the
`wrappers` field so `sqlx`, `axum` and `tokio` are permitted only inside their
designated top-level crates:

```toml
[bans]
wildcards = "deny"
allow-wildcard-paths = true
deny = [
  { crate = "chrono", reason = "chrono is permanently banned; use jiff and jiff-sqlx." },
  { crate = "sqlx", wrappers = ["jixia-kernel"], reason = "SQLx is allowed only inside jixia-kernel." },
  { crate = "axum", wrappers = ["jixia-server"], reason = "Axum is allowed only inside jixia-server." },
  { crate = "tokio", wrappers = ["jixia-server"], reason = "Tokio is allowed only inside jixia-server." },
]
```

`sqlx` remains banned outside `jixia-kernel`; `axum` and `tokio` remain banned
outside `jixia-server` (and `jixia-kernel` may use runtime-agnostic SQLx only).
`chrono` remains globally banned everywhere.

## Schema-per-bounded-context

- Phase 0 and Phase 1 shared kernel tables use the `core` schema. All 17 core
  tables are defined in `contracts/database/v1/core-schema.sql`.
- Every bounded context owns its own schema in later phases; a context reads
  another context only through a port trait, never through a cross-schema view
  or ad-hoc join.
- Cross-schema views are forbidden because they bypass ownership and RLS
  review. Experiment E in
  [ADR 0006](../decisions/0006-bounded-context-enforcement.md) shows that
  database schema boundaries plus crate dependency rules are the only durable
  enforcement; informal module conventions drift.
- Migrations are owned by the context that owns the schema; `core` migrations
  are owned by the kernel.

## Port trait contract

Ports live in `crates/kernel-boundary` or in domain crates and follow these
rules:

1. Every tenant-scoped port method accepts `&TenantTxGuard<'_>` as its first
   data argument. A bare connection cannot be passed because `TenantTxGuard`
   has private fields and its only constructor is `TenantTxGuard::begin`.
2. Ports return domain types or DTOs from `jixia-contracts`; they never expose
   SQLx rows or HTTP types.
3. Contexts cannot forge tenant context: `TenantContext` fields are private and
   constructed only from authenticated data. Platform operations use the
   separate `SystemContext`.
4. Audit ports are decision-channel typed: `AuditChannel<AllowedAudit>` commits
   inside the business transaction through `commit_in_tx`, while
   `AuditChannel<DeniedAudit>` has no transaction method and can only be sent to
   `DeniedAuditSink` (the dedicated `audit_pool`).
5. `Authorizer` accepts an `AuthorizationRequest` and returns a three-state
   `Decision`; `OutboxWriter` writes `EventEnvelope` rows inside the tenant
   transaction.

The crate includes three `compile_fail` doctests proving the boundaries:
raw connection repository calls fail to compile, forged `TenantContext` or
`TenantTxGuard` literals fail because fields are private, and a `Denied` audit
record cannot enter the `Allowed` transaction path.

## Evidence

- PostgreSQL 19 four-layer tenant isolation (`TenantTx` typestate, `SET LOCAL`,
  `FORCE ROW LEVEL SECURITY`, composite foreign keys) survived 1,000
  concurrent cross-tenant probes with zero leakage. See
  [ADR 0002](../decisions/0002-multi-tenant-quad-defense-isolation.md).
- Authorization path trimming measured `0.209ms` for list-stage queries and
  `0.500ms` for object-stage checks with `EXPLAIN ANALYZE`. See
  [ADR 0003](../decisions/0003-hybrid-authorization-and-two-stage-security-trimming.md).
- Bounded context enforcement evidence is recorded in
  [ADR 0006](../decisions/0006-bounded-context-enforcement.md) (Experiment E).

## Related contracts

- Workspace manifest: `Cargo.toml`.
- Boundary typestates: `crates/kernel-boundary/src/lib.rs`.
- Pure contracts: `crates/contracts/src/lib.rs`.
- Static guardrails: `scripts/verify_contracts.py`.
