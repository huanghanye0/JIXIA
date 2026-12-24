# M1-02-F: Module Dependency Rules and Enforcement

## Scope and traceability

This document covers `JIXIA-M1-02` section 12 (Modular Monolith Implementation
Structure, Dependency Rules and Enforcement). It is Deliverable F of the
`JIXIA-M1-02` focused suite and is indexed by the
[M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md).

Baseline: `main @ e24f5f85e16c3c1e9aa1237fb0224a4883ae123207c558c92d6838b7341c12ee`.
The authoritative Cargo workspace currently has 10 members (`Cargo.toml:3-14`).
M1 adds no production code and creates no new crate; the planned
`crates/domain-community` member is documented here for M2 and enforced by
guardrails when it lands.

## Modular monolith implementation structure

### Workspace layer mapping

The source draft's `src/` layout is a logical reference only. It maps onto the
real five-layer Cargo workspace without flattening, renaming or migrating the
mature Phase 1 crates:

| Source draft logical reference | Actual workspace path | Package | Contents and dependency contract |
|---|---|---|---|
| `src/contracts/` | `crates/contracts` | `jixia-contracts` | Pure identifiers, DTOs, state machines, authorization types, event envelopes and pagination; production dependencies `{serde, jiff, uuid}`, dev dependencies `{serde_json, proptest, jsonschema, serde_yaml}` (`scripts/verify_contracts.py:2781-2793`) |
| `src/boundary/` | `crates/kernel-boundary` | `jixia-kernel-boundary` | `TenantContext`, `SystemContext`, `TenantTxGuard`, `AuditChannel` and compile-time anti-forgery doctests; production dependency exactly `{jixia-contracts}` (`scripts/verify_contracts.py:2794-2803`) |
| `src/domains/<domain>/` | `crates/domain-identity`, `crates/domain-space`, `crates/domain-authz`, `crates/domain-audit`, `crates/domain-resources`, `crates/domain-events` | `jixia-domain-*` (six existing crates) | Pure IO-free domain logic; production dependencies exactly `{jixia-contracts, jixia-kernel-boundary, thiserror}`; dev dependency at most `proptest`; no `sqlx`, `axum`, `tokio`, `serde_json` or `chrono` (`scripts/verify_contracts.py:2805-2836`) |
| `src/domains/community/` | Planned `crates/domain-community` | `jixia-domain-community` (planned M2) | Pure Community entities, value objects, invariants, state machines and eight port traits; production dependencies exactly `{jixia-contracts, jixia-kernel-boundary, thiserror}`; no IO, no other `domain-*`, no `sqlx`, `axum` or `tokio` (ADR 0023, `M1-05:16-83`) |
| `src/kernel/` | `crates/kernel` with future `crates/kernel/src/community/` | `jixia-kernel` | The only crate allowed to depend on `sqlx` and `jiff-sqlx`; owns SQLx repositories, gateway implementations, transaction orchestration, PEP/PDP and migrations; no `axum` or direct `tokio` dependency (`deny.toml:5-11`, `scripts/verify_contracts.py:2837-2853`) |
| `src/server/` | `apps/server` with future `apps/server/src/routes/community/` | `jixia-server` | The only crate allowed to depend on `axum` and `tokio`; owns HTTP extraction, middleware, response and RFC 9457 error mapping; forbidden `sqlx`, `jiff-sqlx` and production references to `jixia_kernel::sqlx` (`scripts/verify_contracts.py:2710-2714,2854-2868`) |

The five layers are therefore:

```text
Layer 1  crates/contracts                       jixia-contracts
Layer 2  crates/kernel-boundary                 jixia-kernel-boundary
Layer 3  6 existing crates/domain-* + planned   jixia-domain-* (IO-free)
         crates/domain-community
Layer 4  crates/kernel (+ src/community/)       jixia-kernel (only SQLx)
Layer 5  apps/server (+ src/routes/community/)  jixia-server (only Axum)
```

The workspace DAG is acyclic and directed downward: every layer may depend only
on lower layers, and no lower layer may depend on a higher layer or a sibling
domain crate. `crates/domain-community` uses the same path as the existing six
domain crates; no Phase 1 directory is moved or reorganized.

### Community crate layout

The planned layout matches `M1-05` and the M1-04 submodule mapping; it is
created in M2, not M1:

```text
crates/domain-community/src/
  lib.rs
  error.rs
  ids.rs
  ports/
    principal_context.rs
    organization.rs
    space.rs
    membership.rs
    authorization.rs
    resource.rs
    audit.rs
    outbox.rs
  community/
  forum/
  interaction/
  attachment/
  moderation/
  notification/
```

`crates/kernel/src/community/` will host the only SQLx adapters,
gateway implementations and application orchestration for the context. The
Axum route module `apps/server/src/routes/community/` performs extraction,
validation and response mapping only. None of these files exists in M1.

## Dependency rules

### Allow rules

- `apps/server` may depend on `jixia-contracts`, `jixia-kernel-boundary`,
  `jixia-kernel`, `axum`, `tokio`, `secrecy`, `tracing`, `thiserror` and the
  vetted HTTP/runtime stack listed in the manifest guard.
- `crates/kernel` may depend on `jixia-contracts`, `jixia-kernel-boundary`, the
  six existing `jixia-domain-*` crates (and `jixia-domain-community` once added
  in M2), `sqlx`, `jiff`, `jiff-sqlx` and the focused runtime/data crates
  allowed by `scripts/verify_contracts.py:2837-2853`.
- Every pure domain crate, including planned `crates/domain-community`, may
  depend only on `jixia-contracts`, `jixia-kernel-boundary` and `thiserror`,
  with `proptest` as the only allowed dev dependency.
- `crates/kernel-boundary` may depend only on `jixia-contracts`.
- `crates/contracts` may depend only on `serde`, `jiff` and `uuid`, with the
  fixed contract-test dev dependencies.
- Domain code may call Core only through the eight port traits and may call
  sibling submodules only through declared read contracts or owning
  application services.
- Cross-domain asynchronous integration uses `core.outbox_events` through
  `OutboxGateway` and idempotent receipts in `runtime.outbox_consumer_receipts`.

### Forbid rules

- Forbid `crates/domain-community` from depending on `sqlx`, `jiff-sqlx`,
  `axum`, `tokio`, `serde_json`, `chrono`, any other `domain-*` crate, or any
  IO/runtime dependency; its allowed production dependency set is exactly
  `{jixia-contracts, jixia-kernel-boundary, thiserror}`.
- Forbid `apps/server` from depending on `sqlx` or `jiff-sqlx` and from
  touching `jixia_kernel::sqlx` in production sources; HTTP handlers must not
  execute SQL or open database connections.
- Forbid `crates/kernel` from depending on `axum` or `tokio`; the outbox
  dispatcher remains embedded in `apps/server` (ADR 0011).
- Forbid cross-domain direct Repository calls, cross-schema views, ad-hoc
  joins between `community.*` and `core.*`, and shared repositories across
  contexts or submodules.
- Forbid bidirectional crate dependencies, sibling domain dependencies and
  module cycles; the layer order is strictly acyclic.
- Forbid widening `deny.toml` wrappers to admit `sqlx` outside `jixia-kernel`,
  `jiff-sqlx` outside `jixia-kernel`, `axum` outside `jixia-server`, `tokio`
  outside its wrapper list, or `chrono` anywhere (`deny.toml:5-11`).
- Forbid `unsafe`, `#[allow(...)]` and `#[expect(...)]`, production
  `unwrap()`/`expect()` in Rust library code, and `@ts-ignore`/`any` in
  TypeScript; these are zero-escape-hatch repository rules
  (`AGENTS.md` section 3, `Cargo.toml:50-52`).

### Inter-module communication matrix

`Y` means allowed, `N` means forbidden, `C` means allowed only through the
listed contract. Rows are callers; columns are targets. The same matrix is
maintained in the [M1-02 index](../M1-02-domain-boundary.md#inter-module-communication-matrix).

| Caller to target | `community` | `forum` | `interaction` | `attachment` | `moderation` | `notification` | Core Kernel |
|---|---|---|---|---|---|---|---|
| `community` | own | N | N | N | N | C event | C gateways |
| `forum` | C read contract | own | N | C metadata query | C moderation command | C event | C gateways |
| `interaction` | C read contract | C visibility query | own | N | N | C event | C gateways |
| `attachment` | C read contract | C owner existence query | N | own | N | N | C gateways |
| `moderation` | C read contract | C content state command | N | N | own | C event | C gateways |
| `notification` | C read contract | C read redacted DTO | N | N | N | own | C gateways |
| Core Kernel to Community | N | N | N | N | N | N | N |

No cell grants direct SQL, direct repository access or authorization bypass;
`C` means the listed application contract or read-only query contract only.

## Enforcement and test requirements

### Static and compile-time gates

| Boundary rule | Enforcement mechanism | Exact current location | Required negative or contract test |
|---|---|---|---|
| Workspace has exactly the 10 approved members and no nested workspace | `EXPECTED_WORKSPACE_MEMBERS` check and workspace manifest assertion | `Cargo.toml:3-14`; `scripts/verify_contracts.py:231-242,2738-2776` | M2 must update `EXPECTED_WORKSPACE_MEMBERS` and add negative cases when `crates/domain-community` lands |
| No `unsafe`, no lint escapes, no production `unwrap()`/`expect()` | Workspace lints and source scan | `Cargo.toml:50-52`; `scripts/verify_contracts.py:2870-2915` | Existing scans remain unconditional; M2 must not add `#[allow]` or `unsafe` |
| Dependency wrapper isolation and `chrono` permanent ban | `cargo-deny` bans plus manifest guard | `deny.toml:5-11`; `scripts/verify_contracts.py:2759-2766,2781-2868` | `cargo deny check bans licenses`; negative cases `server_sqlx`, `server_jiff_sqlx`, `kernel_tokio` at `scripts/test_verify_contracts.py:850-866` |
| Pure domain crates have exact production dependencies | Exact dependency set check for `domain-identity`, `domain-space`, wave 2 `domain-authz`/`domain-audit`/`domain-resources` and wave 3 `domain-events` | `scripts/verify_contracts.py:244-253,2805-2836` | Existing negative cases at `scripts/test_verify_contracts.py:869-1008`; M2 adds `domain-community` to `DOMAIN_CRATE_EXACT_DEPS` with negative regressions |
| `apps/server` never references test-only `jixia_kernel::sqlx` | Source import scan | `scripts/verify_contracts.py:2700-2714`; `apps/server/Cargo.toml` forbidden dependency check `scripts/verify_contracts.py:2854-2868` | `server_sqlx` and `server_jiff_sqlx` negatives at `scripts/test_verify_contracts.py:850-855`; M2 keeps both |
| Gateway port surface is the only integration interface | Port traits and RPITIT signature rule | `docs/phase-2/m1/M1-05-core-integration-contracts.md:16-83` | M2 adds one contract test per published trait and negative tests forbidding concrete service references from the domain crate |
| At least 5 `compile_fail` doctests protect context and typestate forgery | Workspace and per-crate `compile_fail` count guard | `scripts/verify_contracts.py:2905-2914`; current 7 in `crates/kernel-boundary/src/lib.rs:64,152,206`, `crates/kernel/src/repositories.rs:52,96`, `crates/kernel/src/tenant_tx.rs:8,93` | Guard requires workspace `>= 5`, `kernel-boundary >= 3`, `kernel >= 2`; M2 must not reduce these counts and adds Community isolation tests where appropriate |
| No cross-domain direct Repository or SQL access | Exact dependency allowlists plus database schema boundary and code review gates | `scripts/verify_contracts.py:2805-2836`; `deny.toml:5-11`; `M1-02-D` ownership rules | M2 adds negative regression rejecting a `domain-community` dependency on another `domain-*` crate and rejecting `sqlx` in its manifest |

### Negative regression requirements

The negative regression suite is authoritative, not optional. It must keep
every existing case green and add coverage when a rule is extended:

- Existing dependency-boundary negatives live at
  `scripts/test_verify_contracts.py:850-1008`, covering `server_sqlx`,
  `server_jiff_sqlx`, `kernel_tokio`, `domain-space` SQLx/cross-domain/removed
  `thiserror`, wave 2 domain crates, and `domain-events` SQLx/cross-domain/
  removed `thiserror`/dev dependency cases.
- The M1 documentation negative suite covers the 31 M1 documents, missing
  files, unlinked README entries, removed focused-document links, removed
  required anchors and malformed decision cards
  (`scripts/test_verify_contracts.py:1011-1270` after this change).
- No rule may be satisfied by weakening `deny.toml`, deleting a test, skipping
  a case or adding an `#[allow]` attribute. A changed boundary requires an
  ADR and a matching guard update in the same change.

### M2 domain-community enforcement extension

M2 must extend the guardrails in the same pull request that adds
`crates/domain-community`, `crates/kernel/src/community/` and
`apps/server/src/routes/community/`:

1. Add `crates/domain-community` to `EXPECTED_WORKSPACE_MEMBERS` and update
   `Cargo.toml:3-14`; keep the 10 existing members unchanged.
2. Add `domain-community` to `DOMAIN_CRATE_EXACT_DEPS` (the exact dependency
   allowlist currently represented by `expected_domain_deps` in
   `scripts/verify_contracts.py:2805-2836`) with exact production dependencies
   `{jixia-contracts, jixia-kernel-boundary, thiserror}` and dev dependency at
   most `proptest`.
3. Add `jixia-domain-community` to the allowed dependencies of
   `crates/kernel` in its manifest guard (`scripts/verify_contracts.py:2837-2853`)
   and keep `sqlx`/`jiff-sqlx` confined to `jixia-kernel`.
4. Add negative regressions for `domain-community`: `sqlx` dependency,
   cross-domain `jixia-domain-identity` dependency, `axum` or `tokio`
   dependency, removed `thiserror`, and an `apps/server` reference to
   `jixia_kernel::sqlx`. Each must fail with a controlled guardrail message.
5. Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo deny check bans licenses`, the workspace tests with `PROPTEST_CASES=1000`,
   `python3 scripts/verify_contracts.py` and
   `python3 -m unittest scripts/test_verify_contracts.py`; never lower the
   compile-fail doctest guard or skip a negative case.

## Related documents

- [M1-02 Domain Boundary Specification](../M1-02-domain-boundary.md#future-rust-crate-mapping)
- [M1-02-A: Domain Overview](M1-02-domain-overview.md#architecture-anti-pattern-prevention)
- [M1-02-D: Domain Ownership and Data Boundary](M1-02-domain-ownership.md#postgresql-19-database-boundary)
- [M1-02-E: Context Map and Cross-Domain Interaction](M1-02-context-map.md#three-way-gateway-reconciliation)
- [M1-02-G: Architecture Decisions](M1-02-architecture-decisions.md#d-13-module-communication)
- [M1-05 Core Integration Contracts](../M1-05-core-integration-contracts.md#gateway-overview)
- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md#4-existing-core-capabilities)
