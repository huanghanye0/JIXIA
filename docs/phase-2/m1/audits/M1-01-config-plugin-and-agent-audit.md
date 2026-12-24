# M1-01 Audit Volume: Configuration, Plugin Foundation and Agent Foundation

## Scope

This volume covers the three modules added to the `JIXIA-M1-01` audit scope on
top of the nine Phase 1 subsystems: module 15 (Configuration, priority P1),
module 16 (Plugin Foundation, priority P2) and module 17 (Agent Foundation,
priority P2). It contains eleven structured audit records.

## Baseline and evidence conventions

- Baseline commit: `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`.
- CI evidence: GitHub Actions run `51524492700` on that SHA, five of five jobs
  `success`.
- Local execution evidence: `apps/server/tests/bootstrap_env.rs` ran six tests
  against a real server binary and a real PostgreSQL 19 instance with the
  complete CI environment and passed; `apps/server/tests/secret_logging.rs`
  passed in the full workspace run.
- A test file existing is not a passing test; an interface type existing is not
  an implementation.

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

## Configuration audit records

### AUD-CF-01: Typed environment configuration with bounded values

| Field | Value |
|---|---|
| Audit ID | AUD-CF-01 |
| Target | Whether environment configuration is typed, validated and bounded |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `AppConfig` and `OutboxConfig` in `apps/server/src/config.rs:17-156`; `parse_bounded_u32` and `parse_bounded_u64` reject out-of-range values (`:46-60,298-344`) |
| Database Evidence | Not applicable to this item |
| Test Evidence | `apps/server/tests/bootstrap_env.rs` six tests pass locally, including `invalid_and_partial_environment_configuration_fails_fast` |
| Findings | Every numeric setting has an explicit range, every string setting has a required or optional rule, and an invalid value fails startup rather than degrading silently. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community configuration must follow the same typed, bounded pattern instead of reading raw environment variables in business code. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0010. |
| Owning Module | Configuration |
| Acceptance Criteria | An out-of-range value prevents the server from starting, with the offending variable named. |

### AUD-CF-02: Secret handling and redaction

| Field | Value |
|---|---|
| Audit ID | AUD-CF-02 |
| Target | Whether secrets are separated from ordinary configuration and never logged |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `SecretString` from `secrecy` wraps every credential (`apps/server/src/config.rs:3,17-30,215-238`); tokens and peppers are `SecretString` or fixed-secret types |
| Database Evidence | Not applicable to this item |
| Test Evidence | `apps/server/tests/secret_logging.rs`, `wave1_pr2_debug_logs_secret_canary` and `wave2_pr2_debug_logs_secret_canary` pass in the local run; the W3 outbox HTTP canary reported `secrets_leaked=0` |
| Findings | Secrets are typed, expose only through an explicit call and never appear in debug output or logs. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community must not introduce a second configuration channel for secrets. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0010. |
| Owning Module | Configuration |
| Acceptance Criteria | A debug log of the full configuration contains no secret value. |

### AUD-CF-03: Self-hosted bootstrap configuration

| Field | Value |
|---|---|
| Audit ID | AUD-CF-03 |
| Target | Whether first-start bootstrap is configured explicitly and atomically |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `BootstrapEnvConfig` (`apps/server/src/bootstrap_env.rs:8-87`) is either `Disabled` or `Enabled` with all five values present; a partial set is rejected with the missing variable named |
| Database Evidence | The bootstrap inserts a tenant, a personal organization and an admin principal in one transaction |
| Test Evidence | `self_hosted_bootstrap_creates_admin_on_first_start_and_is_idempotent_on_restart` passes locally; the W4 run reported `bootstrap_idempotent=true` |
| Findings | Bootstrap is all-or-nothing, idempotent across restarts and disabled by default. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community inherits a deterministic first-start path and needs no bootstrap logic of its own. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0010. |
| Owning Module | Configuration |
| Acceptance Criteria | A partial bootstrap configuration fails startup; a repeated restart does not duplicate the admin. |

### AUD-CF-04: Database-backed runtime configuration

| Field | Value |
|---|---|
| Audit ID | AUD-CF-04 |
| Target | Whether runtime configuration is stored per tenant and per Space |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `core.tenants.allow_self_registration` (`migrations/0001_core_schema.sql:21`) and `core.space_configurations` (`:196-210`) with a `version` column and tenant-scoped uniqueness |
| Database Evidence | Both tables carry `version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1)` and RLS policies |
| Test Evidence | `apps/server/tests/wave1_http.rs` space configuration paths pass against PostgreSQL 19 locally |
| Findings | Runtime configuration has a narrow, versioned database home. There is no generic key-value configuration table, which prevents an unaudited configuration surface. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community settings live in `community.communities.settings` per ADR 0020, not in a new Core configuration table. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0020. |
| Owning Module | Configuration |
| Acceptance Criteria | A Space configuration write increments `version` and is tenant-scoped. |

## Plugin foundation audit records

### AUD-PL-01: Plugin manifest, registry and hook surface

| Field | Value |
|---|---|
| Audit ID | AUD-PL-01 |
| Target | Whether any plugin mechanism exists |
| Audit Status | Not Applicable |
| Evidence Level | E2 |
| Code Evidence | A repository-wide search for `plugin` returns zero matches in `crates/` and `apps/`; the only `manifest` matches are the audit archive manifest (`crates/domain-audit/src/lib.rs:232-330`) and its tests |
| Database Evidence | No plugin table, column or schema exists in the five migrations |
| Test Evidence | Not applicable; no plugin code exists to test |
| Findings | The plugin foundation is intentionally absent. There is no manifest format, no registry, no hook and no capability extension point. |
| Risk Analysis | Low. Deferral is a recorded decision, not an omission. |
| Impact on Community Domain | Community M1 must not build a plugin surface; ADR 0024 defers the plugin runtime beyond Community M1. |
| Recommended Action | None. Revisit only with a new ADR that supersedes ADR 0024. |
| ADR Required | No. Explicitly decided by ADR 0024. |
| Owning Module | Plugin Foundation |
| Acceptance Criteria | No plugin manifest, registry or hook appears before an ADR supersedes ADR 0024. |

### AUD-PL-02: Extension points reserved for the future

| Field | Value |
|---|---|
| Audit ID | AUD-PL-02 |
| Target | Whether the current design leaves a stable place for a future plugin runtime |
| Audit Status | Not Applicable |
| Evidence Level | E5 |
| Code Evidence | The bounded context, gateway and event designs keep business rules in domain crates and side effects in the outbox, so a future runtime can attach at those seams |
| Database Evidence | Not applicable to this item |
| Test Evidence | Not applicable to this item |
| Findings | No extension point is implemented; the layering leaves room without reserving code. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community events and capabilities are the natural future extension surface; no placeholder code should be added now. |
| Recommended Action | Do not add placeholder abstractions for plugins. |
| ADR Required | No. Covered by ADR 0024. |
| Owning Module | Plugin Foundation |
| Acceptance Criteria | No dead plugin abstraction exists in the codebase. |

## Agent foundation audit records

### AUD-AG-01: Agent principal identity

| Field | Value |
|---|---|
| Audit ID | AUD-AG-01 |
| Target | Whether an agent is a first-class principal |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `agt_` prefix mapping (`crates/contracts/src/id.rs:66,108,240`) and `PrincipalKind::Agent`; `core.principals.kind` accepts `agent` |
| Database Evidence | `migrations/0001_core_schema.sql:28-45` |
| Test Evidence | `pbt_01_prefixed_ids_roundtrip` passes locally with 1,000 cases and asserts the agent prefix maps to the agent kind |
| Findings | An agent is a normal principal with a distinct kind and prefix; it is not a separate identity system. |
| Risk Analysis | Low. |
| Impact on Community Domain | Agent-authored Community content needs no new actor type. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0007 and ADR 0016. |
| Owning Module | Agent Foundation |
| Acceptance Criteria | An agent principal can be created, authenticated and authorized like any other principal. |

### AUD-AG-02: Agent run contract and state machine

| Field | Value |
|---|---|
| Audit ID | AUD-AG-02 |
| Target | Whether an agent run has a contract and a lifecycle |
| Audit Status | Implemented |
| Evidence Level | E1 |
| Code Evidence | `AgentRunId` with the `run_` prefix (`crates/contracts/src/id.rs:220`); `AgentRun` DTO (`crates/contracts/src/dto.rs:815-825`); `AgentRunStatus` with ten states and a closed transition matrix (`crates/contracts/src/state.rs:114-140`) |
| Database Evidence | No `agent_runs` table exists in `core` or `runtime` |
| Test Evidence | `pbt_02_agent_run_state_machine` passes locally with 1,000 cases |
| Findings | The contract and the state machine are complete and property-tested, but nothing persists a run. |
| Risk Analysis | Medium for the future, none for Phase 1. A contract without persistence cannot be used by a runtime. |
| Impact on Community Domain | Community agent participation (M6) requires the persistence and runtime boundary; recorded as GAP-015. |
| Recommended Action | Add the `agent_runs` table and the runtime boundary in a later milestone with an ADR if the boundary changes. |
| ADR Required | No for Phase 1. A future Agent Runtime boundary change requires an ADR. |
| Owning Module | Agent Foundation |
| Acceptance Criteria | A run can be created, transitioned and queried through persistence. |

### AUD-AG-03: Agent capability and approval enforcement

| Field | Value |
|---|---|
| Audit ID | AUD-AG-03 |
| Target | Whether an agent's actions are bounded by capabilities and approval |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `should_synthesize_high_risk_agent_rule` (`crates/domain-authz/src/pdp.rs:64-76`) and kernel synthesis (`crates/kernel/src/pdp.rs:481-497`); single-hop delegation attenuation (`crates/contracts/src/authz.rs:69-113`) |
| Database Evidence | `core.space_policies.require_approval_for_high_risk`, `core.delegation_grants`, `runtime.approval_requests` (`migrations/0003_wave2_approval_requests.sql`) |
| Test Evidence | `pbt_wave2_should_synthesize_high_risk_agent_rule_law`, `pbt_04_delegation_attenuation` and the wave 2 approval matrix pass locally with 1,000 cases and against PostgreSQL 19 |
| Findings | An agent never gains capability from being an agent; it gains approval requirements. Tool use is subject to the same PEP. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community agent moderation can rely on `RequireApproval` instead of a Community-specific gate. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0003 and ADR 0017. |
| Owning Module | Agent Foundation |
| Acceptance Criteria | A high-risk agent request returns `RequireApproval` and creates an approval request row. |

### AUD-AG-04: Agent run persistence and runtime

| Field | Value |
|---|---|
| Audit ID | AUD-AG-04 |
| Target | Whether an agent run can be persisted and executed |
| Audit Status | Missing |
| Evidence Level | E2 |
| Code Evidence | No `agent_runs` table, no run service and no executor exist; `AgentRun` is a DTO only |
| Database Evidence | Absence confirmed across all five migrations |
| Test Evidence | Not applicable; only the pure state machine is tested |
| Findings | The Agent Runtime is entirely absent, which matches the documented deferral. |
| Risk Analysis | Low for Phase 1 and M2. Community does not require an agent runtime to start. |
| Impact on Community Domain | Agent participation is milestone M6; it is recorded as GAP-015 and deferred to P2. |
| Recommended Action | Schedule with M6; do not build it in M2. |
| ADR Required | Yes for the runtime boundary itself; the trigger is a new external execution protocol or a change to the moderation boundary. |
| Owning Module | Agent Foundation |
| Acceptance Criteria | A run survives a restart and its transitions are audited. |

### AUD-AG-05: Agent audit trail

| Field | Value |
|---|---|
| Audit ID | AUD-AG-05 |
| Target | Whether agent actions are distinguishable in the audit trail |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | Audit rows carry `actor_principal_id` and the read path returns `actor_kind` (`crates/kernel/src/audit_service.rs:49-62`); approval paths write `RequireApprovalAudit` (`crates/kernel/src/audit.rs:20`) |
| Database Evidence | `core.audit_logs` plus `runtime.approval_requests` |
| Test Evidence | `apps/server/tests/wave2_pr2_http.rs` approval matrix passes against PostgreSQL 19 locally; the W4 run reported `audit_conservation=true` |
| Findings | Agent actions are auditable at the audited baseline even without a runtime, because the principal kind is part of the audit projection. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community moderation forensics can separate agent from human actions without new columns. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0004 and ADR 0016. |
| Owning Module | Agent Foundation |
| Acceptance Criteria | An agent action is distinguishable from a human action in the audit projection. |

## Module conclusion

Module status: module 15 `Verified`, module 16 `Not Applicable`, module 17 `Partial`.

Module 15 is `Verified`: configuration is typed, bounded, secret-safe,
all-or-nothing at bootstrap and versioned in the database. Module 16 is
`Not Applicable` by explicit decision (ADR 0024) with zero plugin code, which is
the correct state. Module 17 is `Partial`: implemented for identity, contract,
state machine and approval enforcement, and `Missing` only for the deferred
runtime and its persistence table (GAP-015). None of the three modules produces a Phase
1 P0 finding, and none blocks Community M2.

## References

- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md)
- [Identity and principal audit](M1-01-identity-and-principal-audit.md)
- [Authorization audit](M1-01-authorization-audit.md)
- [Integration gap analysis](../gap-analysis/M1-01-integration-gap-analysis.md)
- [Remediation plan](../gap-analysis/M1-01-remediation-plan.md)
- ADR 0003, ADR 0004, ADR 0007, ADR 0010, ADR 0016, ADR 0017, ADR 0020, ADR 0024
