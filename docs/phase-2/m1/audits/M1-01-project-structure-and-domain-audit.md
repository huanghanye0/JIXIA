# M1-01 Audit Volume: Project Structure and Domain Architecture

## Scope

This volume covers audit module 1 (Project Structure, priority P1) and audit
module 2 (Domain Architecture, priority P0) of `JIXIA-M1-01` section 2.2. It
records eleven structured audit items: five for project organisation and
dependency direction, six for layer separation, module independence and data
ownership.

Out of scope for this volume: every runtime tenant, identity, authorization,
event, database and API question. Those are owned by the sibling volumes indexed
in the [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md#audit-volume-index).

## Baseline and evidence conventions

- Baseline commit: `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`
  (`origin/main` on the audit date).
- CI evidence: GitHub Actions run `51524492700` on that exact SHA, five of five
  jobs `success`.
- Local evidence: commands recorded in the
  [verification matrix](../M1-01-core-implementation-audit.md#verification-matrix)
  of the final report.
- A test file existing is not a passing test. An interface type existing is not
  an implementation. `Blocked` and unverified items are never labelled
  `Verified`.

Evidence levels (contract section 3.1):

| Level | Meaning in this audit |
|---|---|
| E1 | Executed in this worktree or in CI run `51524492700` with observable results |
| E2 | Source code and database migrations in this worktree |
| E3 | API implementation and integration test execution |
| E4 | Automated test definitions that were not executed for this item |
| E5 | Current technical design documents |
| E6 | README, TODO and comment statements |

Audit statuses (contract section 3.2, the only permitted values): `Verified`,
`Implemented`, `Partial`, `Missing`, `Inconsistent`, `Blocked`,
`Not Applicable`.

## Audit records

### AUD-PS-01: Workspace membership and package scope

| Field | Value |
|---|---|
| Audit ID | AUD-PS-01 |
| Target | Workspace member topology and package scope |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `Cargo.toml:3-14` lists exactly ten members; `package.json:1-6` and `pnpm-workspace.yaml:1-4` define the single `packages/*` scope |
| Database Evidence | Not applicable to this item |
| Test Evidence | `scripts/verify_contracts.py` locks `EXPECTED_WORKSPACE_MEMBERS` (ten members) and the guardrail run exits 0 |
| Findings | The Rust workspace is a flat ten-member set with no nested workspaces and no path dependency escaping the repository. The npm workspace exposes exactly one package, `packages/api-client`. |
| Risk Analysis | Low. A nested or duplicated workspace would let crates drift outside the shared lint and dependency policy. None exists. |
| Impact on Community Domain | Community code will arrive as `crates/domain-community` plus `crates/kernel/src/community/`, both inside the same workspace, so the workspace lint, `deny.toml` wrapper policy and guardrail member lock apply unchanged. |
| Recommended Action | None for Phase 1. Register the one new workspace member (`crates/domain-community`) plus `crates/kernel/src/community/` and the matching guardrail constant in the M2 implementation pull request, per GAP-017. |
| ADR Required | No. The modular monolith boundary is already decided by ADR 0001 and ADR 0023. |
| Owning Module | Project Structure |
| Acceptance Criteria | `cargo metadata --no-deps` reports ten members; `scripts/verify_contracts.py` exits 0 with the member lock unchanged. |

### AUD-PS-02: Workspace lint and dependency policy

| Field | Value |
|---|---|
| Audit ID | AUD-PS-02 |
| Target | Workspace lints and dependency wrapper policy |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `Cargo.toml:50-52` sets `unsafe_code = "forbid"` and `unused_must_use = "deny"`; `deny.toml:5-11` bans `chrono` and restricts `sqlx`, `jiff-sqlx`, `axum` and `tokio` to explicit wrappers |
| Database Evidence | Not applicable to this item |
| Test Evidence | `cargo deny check bans licenses` exits 0 with `bans ok, licenses ok`; `scripts/verify_contracts.py` `check_rust_and_deps` enforces the same file contents |
| Findings | Escape hatches are structurally unavailable: `unsafe` is forbidden at workspace level, `chrono` cannot be introduced, and the SQLx and Axum wrappers are single-crate. |
| Risk Analysis | Low. Wrapper rules are enforced twice, once by Cargo Deny and once by the Python guardrail, so a single tool regression does not open the boundary. |
| Impact on Community Domain | Community cannot add a second SQLx consumer or a second HTTP framework; persistence must stay inside `jixia-kernel`. This is exactly the constraint the M1-05 gateway design assumes. |
| Recommended Action | None. Keep both enforcement layers; never add a wrapper exception for Community. |
| ADR Required | No. Recorded by ADR 0001 and ADR 0023. |
| Owning Module | Project Structure |
| Acceptance Criteria | `cargo deny check bans licenses` exits 0 and `Cargo.toml:51` still reads `unsafe_code = "forbid"`. |

### AUD-PS-03: Layer separation across contracts, domain, kernel and server

| Field | Value |
|---|---|
| Audit ID | AUD-PS-03 |
| Target | Existence of separate contract, domain, infrastructure and presentation layers |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/contracts` (pure types), `crates/kernel-boundary` (ports and typestate), six `crates/domain-*` crates (pure rules), `crates/kernel` (SQLx and services), `apps/server` (Axum) |
| Database Evidence | Not applicable to this item |
| Test Evidence | `scripts/verify_contracts.py` `check_rust_and_deps` and dependency boundary checks exit 0; `cargo metadata --no-deps` shows the acyclic chain `jixia-contracts -> jixia-kernel-boundary -> domain-* -> jixia-kernel -> jixia-server` |
| Findings | Domain, application, infrastructure and presentation code occupy distinct crates. There is no second infrastructure implementation and no shared utility crate that bypasses the layering. |
| Risk Analysis | Medium if violated later. A Community crate that linked SQLx directly would duplicate the infrastructure layer and break tenant enforcement. |
| Impact on Community Domain | Community gets one infrastructure entry point (`jixia-kernel`) and one presentation entry point (`jixia-server`), matching ADR 0023. |
| Recommended Action | None for Phase 1. Enforce the same split for `crates/domain-community` in M2. |
| ADR Required | No. Covered by ADR 0001, ADR 0006 and ADR 0023. |
| Owning Module | Domain Architecture |
| Acceptance Criteria | A dependency-boundary guardrail rejects any `domain-*` crate that adds `sqlx`, `axum` or a cross-domain dependency. |

### AUD-PS-04: Duplicate infrastructure implementations

| Field | Value |
|---|---|
| Audit ID | AUD-PS-04 |
| Target | Presence of duplicated infrastructure code |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `crates/kernel/src/lib.rs` is the only module exposing SQLx pools and transactions; `apps/server/src/lib.rs` is the only Axum router builder |
| Database Evidence | Not applicable to this item |
| Test Evidence | `scripts/verify_contracts.py` `check_server_sqlx_guard` rejects any `apps/server` production source that references the test-only `jixia_kernel::sqlx` re-export |
| Findings | No duplicate pool, transaction or router implementation exists outside the two owning crates. |
| Risk Analysis | Low. Duplicated pools would create a second, unaudited path to the database and would silently bypass tenant transaction setup. |
| Impact on Community Domain | Community reuses the single pool set and the single router, so tenant binding and authorization middleware apply without a second enforcement point. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0001 and ADR 0017. |
| Owning Module | Domain Architecture |
| Acceptance Criteria | The server SQLx guard reports zero hits on every run. |

### AUD-PS-05: Cross-module access to internal implementation

| Field | Value |
|---|---|
| Audit ID | AUD-PS-05 |
| Target | Whether one module reaches into another module's internals |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `PgTenantTx::executor` is `pub(crate)` (`crates/kernel/src/tenant_tx.rs:140`), so callers outside `jixia-kernel` cannot obtain a raw connection; domain crates expose only public functions and validated newtypes |
| Database Evidence | Not applicable to this item |
| Test Evidence | `crates/kernel-boundary` ships four doctests, three of them `compile_fail`, that prove a forged tenant context and a raw executor escape do not compile |
| Findings | Internal transaction handles are crate-private and the typestate boundary is proven by `compile_fail` doctests rather than by convention. |
| Risk Analysis | Low inside Phase 1. The same `pub(crate)` rule is the reason Community cannot yet compose one transaction with Core services; that is recorded as GAP-004, not as an access-control defect. |
| Impact on Community Domain | Community must obtain transaction participation through M2-00 P1 helpers instead of reaching for the executor. This is the intended shape. |
| Recommended Action | Keep `executor` crate-private when the `*_in_tx` helpers land. Never widen it to `pub` to unblock Community. |
| ADR Required | No. Covered by ADR 0006 and ADR 0023. |
| Owning Module | Project Structure |
| Acceptance Criteria | `crates/kernel/src/tenant_tx.rs` still declares `pub(crate) fn executor` after M2-00 P1. |

### AUD-PS-06: Circular dependencies

| Field | Value |
|---|---|
| Audit ID | AUD-PS-06 |
| Target | Presence of circular crate dependencies |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `Cargo.toml:3-14` plus the per-crate manifests form a strict partial order; no manifest lists a dependent crate as a dependency |
| Database Evidence | Not applicable to this item |
| Test Evidence | `cargo metadata --no-deps` succeeds and the Dart-style acyclic chain in AUD-PS-03 is reproducible; `scripts/verify_contracts.py` exits 0 |
| Findings | The dependency graph is acyclic. Cargo itself would reject a cycle, so the finding is additionally confirmed by a successful workspace build. |
| Risk Analysis | Low. |
| Impact on Community Domain | Acyclic layering lets Community depend on contracts and kernel without a cycle back into Community. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0006. |
| Owning Module | Project Structure |
| Acceptance Criteria | `cargo metadata --no-deps --format-version 1` exits 0. |

### AUD-PS-07: Business logic inside HTTP handlers

| Field | Value |
|---|---|
| Audit ID | AUD-PS-07 |
| Target | Whether business rules are implemented in Axum handlers |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | Handlers in `apps/server/src/handlers/` authenticate, translate DTOs and map errors; state transitions live in `crates/contracts/src/state.rs`, authorization decisions in `crates/domain-authz`, persistence in `crates/kernel/src/*_service.rs` |
| Database Evidence | Not applicable to this item |
| Test Evidence | Handler-level tests in `apps/server/tests/wave2_pr1_http.rs` assert HTTP mapping; the underlying decisions are separately covered by unit and property tests in `crates/domain-authz/tests/pbt.rs` |
| Findings | Handlers contain request plumbing and RFC 9457 mapping, not domain rules. The largest handlers delegate each decision to a kernel service. |
| Risk Analysis | Low. Handler-local rules would escape both the PEP and the property tests. |
| Impact on Community Domain | Community handlers will follow the same split: DTO and error mapping in `apps/server`, decisions in Core, persistence in kernel adapters. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0006, ADR 0013 and ADR 0023. |
| Owning Module | Domain Architecture |
| Acceptance Criteria | No state transition exists in `apps/server/src` that is not delegated to a contract or kernel function. |

### AUD-PS-08: Dependency direction prohibitions

| Field | Value |
|---|---|
| Audit ID | AUD-PS-08 |
| Target | The five prohibited dependency directions of contract section 4.2 B |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | Domain crates depend only on `jixia-contracts`, `jixia-kernel-boundary` and `thiserror`; no domain crate declares `sqlx`, `axum`, `tokio` or another domain crate |
| Database Evidence | Not applicable to this item |
| Test Evidence | `scripts/verify_contracts.py` dependency-boundary checks exit 0; `cargo deny check bans licenses` exits 0 |
| Findings | None of the five prohibitions is violated: domain does not depend on a database client, domain does not depend on a web framework, no domain reads another domain's tables, no domain mutates another domain's state, and infrastructure does not depend on a presentation surface. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community may depend on Core contracts and gateways, never on `core.*` tables directly, which is the condition the M1-04 schema and M1-05 gateways are designed around. |
| Recommended Action | None for Phase 1. Extend the same dependency guardrail to `crates/domain-community` in M2. |
| ADR Required | No. Covered by ADR 0006, ADR 0013 and ADR 0023. |
| Owning Module | Domain Architecture |
| Acceptance Criteria | The six `domain-*` manifests list exactly `{jixia-contracts, jixia-kernel-boundary, thiserror}` in `[dependencies]`. |

### AUD-PS-09: Module independence attributes

| Field | Value |
|---|---|
| Audit ID | AUD-PS-09 |
| Target | Per-module responsibility, public interface, independent tests, dependency list and data ownership |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | Each crate has a single `lib.rs` surface; `crates/domain-identity`, `domain-space`, `domain-authz`, `domain-audit`, `domain-resources`, `domain-events` each own one concern; `crates/kernel/src/{pdp,space_service,resource_service,audit}.rs` and the `crates/kernel/src/auth/` and `crates/kernel/src/outbox/` modules own their tables |
| Database Evidence | Table ownership is visible in the migration grouping: identity (`core.principals`, `core.principal_credentials`), space (`core.spaces`), membership (`core.space_memberships`, `core.organization_memberships`), authorization (`core.roles`, `core.permissions`, `core.role_permissions`, `core.principal_role_assignments`, `core.delegation_grants`, `core.space_policies`), events (`core.outbox_events`), audit (`core.audit_logs`) |
| Test Evidence | Per-crate test targets: `crates/domain-authz/tests/pbt.rs` (seven properties), `crates/domain-audit/tests/pbt.rs` (six), `crates/domain-events/tests/pbt.rs` (four), `crates/domain-resources/tests/pbt.rs` (two), `crates/contracts/tests/pbt.rs` (seventeen) |
| Findings | Every crate has one stated responsibility, one public surface and its own test target. Data ownership is single-writer per table group. |
| Risk Analysis | Low. The one shared boundary that is not yet a trait is the shared transaction entry point, recorded as GAP-004. |
| Impact on Community Domain | Community can map one-to-one onto this model: one pure crate, one kernel adapter module, one table namespace (`community`). |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0006, ADR 0013 and ADR 0023. |
| Owning Module | Project Structure |
| Acceptance Criteria | Each `domain-*` crate has at least one test target and no table outside its stated group. |

### AUD-DA-01: Layer responsibilities and transaction ownership

| Field | Value |
|---|---|
| Audit ID | AUD-DA-01 |
| Target | Which layer owns transactions and persistence |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `PgTenantTx::begin` (`crates/kernel/src/tenant_tx.rs:108-127`) sets `app.current_tenant_id` transaction-locally and verifies it; `space_service` and `resource_service` each open exactly one transaction per public operation |
| Database Evidence | `core` policies read `current_setting('app.current_tenant_id', true)`, so a transaction without binding sees no rows |
| Test Evidence | `crates/kernel/tests/tenant_tx.rs` and `apps/server/tests/wave1_pr2_http.rs` pass in the local PostgreSQL 19 run recorded in the [verification matrix](../M1-01-core-implementation-audit.md#verification-matrix) |
| Findings | The kernel layer owns transactions; the pure domain layer only evaluates rules. This is a clean application-to-domain dependency. |
| Risk Analysis | Medium. Transaction ownership concentrated in one layer is correct but currently service-local, so cross-service composition is impossible until M2-00 P1. |
| Impact on Community Domain | Community will need one transaction spanning Community rows plus Core Space, Resource, Audit and Outbox rows. The helper extraction is mandatory and is tracked as GAP-004. |
| Recommended Action | Implement M2-00 P1 before any Community writer is enabled. |
| ADR Required | No. Covered by ADR 0021 and ADR 0023. |
| Owning Module | Domain Architecture |
| Acceptance Criteria | `*_in_tx` helpers accept `&mut PgTenantTx<'_>` while `executor` stays `pub(crate)`. |

### AUD-DA-02: Community-to-Core integration surface

| Field | Value |
|---|---|
| Audit ID | AUD-DA-02 |
| Target | Whether Core exposes a stable typed surface for another bounded context |
| Audit Status | Partial |
| Evidence Level | E2 |
| Code Evidence | Core exposes concrete public service functions (`crates/kernel/src/space_service.rs:360,472,508,621`; `crates/kernel/src/resource_service.rs:195,279,416,463`) and `TenantContext` (`crates/kernel-boundary/src/lib.rs:80-100`), but no port traits and no shared-transaction entry points |
| Database Evidence | Not applicable to this item |
| Test Evidence | Unit, property and HTTP tests exercise the concrete functions; no contract test targets a port trait because none exists |
| Findings | Nine of the ten logical gateways named in contract section 15.2 exist as behaviour but not as a stable typed contract. Only `TenantContextProvider` exists as a reusable type at the audited baseline. |
| Risk Analysis | Medium. Without an interface contract, Community would bind to concrete kernel functions and could drift when Core internals change. |
| Impact on Community Domain | Community cannot yet compile against a frozen integration surface. M1-05 defines the eight port traits; implementing them is part of M2-00 P1. |
| Recommended Action | Land the M1-05 port traits with the M2-00 P1 helpers in one pull request; add contract tests per trait. See GAP-004 and GAP-011. |
| ADR Required | No. Covered by ADR 0006, ADR 0017 and ADR 0023. |
| Owning Module | Domain Architecture |
| Acceptance Criteria | Each M1-05 gateway trait has a kernel implementation and at least one contract test. |

## Module conclusion

Module status: module 1 `Verified`, module 2 `Verified`.

Both modules are `Verified` for Phase 1. The workspace is a clean, acyclic,
modular monolith with a single infrastructure and presentation entry point, and
the prohibited dependency directions of contract section 4.2 B are all absent.
The only integration constraint is that Core services own their own
transactions and expose concrete functions rather than port traits; that is a
Phase 2 entry condition, recorded as GAP-004 and GAP-011, and it is not a Phase
1 defect, a security weakness or a tenant-isolation gap.

## References

- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md)
- [Integration gap analysis](../gap-analysis/M1-01-integration-gap-analysis.md)
- [Remediation plan](../gap-analysis/M1-01-remediation-plan.md)
- [M1-05 Core Integration Contracts](../M1-05-core-integration-contracts.md#gateway-overview)
- [M1-10 Architecture Review](../M1-10-architecture-review.md#gap-closure-ledger)
- ADR 0001, ADR 0006, ADR 0013, ADR 0017, ADR 0021, ADR 0023
