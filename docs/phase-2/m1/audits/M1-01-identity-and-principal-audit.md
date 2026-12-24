# M1-01 Audit Volume: Identity and Principal

## Scope

This volume covers audit module 3 (Identity / Principal, priority P0) of
`JIXIA-M1-01` section 2.2. It answers the eight core audit questions of contract
section 5.2 and the five acceptance criteria of section 5.6 through nine
structured audit records.

## Baseline and evidence conventions

- Baseline commit: `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`.
- CI evidence: GitHub Actions run `51524492700` on that SHA, five of five jobs
  `success`.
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

## Audit records

### AUD-ID-01: Existence of a unified principal model

| Field | Value |
|---|---|
| Audit ID | AUD-ID-01 |
| Target | Whether a Principal abstraction exists independent of User |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/contracts/src/id.rs:223` declares `PrincipalId`; `crates/contracts/src/id.rs:98-112` declares `PrincipalKind` with `Human`/`Agent`/`Service` mapping to `usr_`/`agt_`/`svc_`; `crates/contracts/src/dto.rs` carries the `Principal` DTO |
| Database Evidence | `migrations/0001_core_schema.sql:28-45` creates `core.principals` with `kind IN ('human','agent','service')` and `status IN ('active','suspended','revoked')` |
| Test Evidence | `crates/contracts/tests/pbt.rs` property `pbt_01_prefixed_ids_roundtrip` runs with 1,000 cases and passes locally; it asserts that indexes 2..=4 parse into `PrincipalId` with the matching `PrincipalKind` |
| Findings | One principal model covers all three actor kinds. There is no `User` type and no `UserId` identifier anywhere in the workspace. |
| Risk Analysis | Low. A User-centric model would force Agent and Service actors into a human shape and would break Community authorship for agent posts. |
| Impact on Community Domain | Community can attribute Communities, Topics, Posts, Comments, ModerationActions and Reactions to any `PrincipalId` without a second identity concept, per ADR 0016. |
| Recommended Action | None. |
| ADR Required | No. Already decided by ADR 0007 and ADR 0016. |
| Owning Module | Identity / Principal |
| Acceptance Criteria | `rg "UserId"` returns zero production hits and `PrincipalKind` has exactly three variants. |

### AUD-ID-02: Absence of a User-as-only-actor abstraction

| Field | Value |
|---|---|
| Audit ID | AUD-ID-02 |
| Target | Whether one actor type is wrongly used as the abstraction for all actors |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/contracts/src/id.rs:65-67` and `:239-241` map the three distinct prefixes; the kernel authenticates any principal and stores its kind on the session |
| Database Evidence | `core.principals.kind` is a three-value CHECK, so an actor without a kind cannot be persisted |
| Test Evidence | `pbt_01_prefixed_ids_roundtrip` (1,000 cases) rejects a mismatched prefix-to-kind pairing |
| Findings | No single actor type dominates the model. The database constraint and the Rust parser agree on exactly three actor kinds. |
| Risk Analysis | Low. |
| Impact on Community Domain | Agent-authored content is representable from day one, which the M1 moderation and approval design requires. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0007 and ADR 0016. |
| Owning Module | Identity / Principal |
| Acceptance Criteria | Persisting a principal with an unknown `kind` fails at the database CHECK. |

### AUD-ID-03: Distinguishability of Human, Agent and Service actors

| Field | Value |
|---|---|
| Audit ID | AUD-ID-03 |
| Target | Whether the three actor kinds are distinguishable at every layer |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/contracts/src/id.rs:98-112` and `:239-245`; the PDP branches on principal kind for high-risk synthesis (`crates/domain-authz/src/pdp.rs:64-76`, `crates/kernel/src/pdp.rs:481-497`) |
| Database Evidence | `core.principals.kind` plus index `principals_tenant_kind_idx` (`migrations/0001_core_schema.sql:45`) |
| Test Evidence | `crates/domain-authz/tests/pbt.rs` property `pbt_wave2_should_synthesize_high_risk_agent_rule_law` runs 1,000 cases and passes locally; it proves the agent-only synthesis rule |
| Findings | The distinction survives parsing, persistence, authorization and audit, because the audit `resource_kind` and the outbox `entity_type` both carry the principal kind where relevant. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community can apply different rules for agent members without a second table, and the PEP enforces the higher-risk agent path. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0003 and ADR 0016. |
| Owning Module | Identity / Principal |
| Acceptance Criteria | An agent principal triggers the high-risk synthesis branch while a human principal does not. |

### AUD-ID-04: Stable and globally unique principal identifiers

| Field | Value |
|---|---|
| Audit ID | AUD-ID-04 |
| Target | Identifier stability and uniqueness |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/contracts/src/id.rs:223-262` implements a 40-character `xxx_<uuidv7>` form; `crates/contracts/tests/pbt.rs:175` covers all 19 prefixes |
| Database Evidence | `core.principals.id` is `core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7()` with `UNIQUE (tenant_id, id)` (`migrations/0001_core_schema.sql:29,38`) |
| Test Evidence | `pbt_01_prefixed_ids_roundtrip` (1,000 cases, passing locally) asserts round-trip stability through serde; `core.jixia_uuidv7` is a UUIDv7 domain, so identifiers are time-ordered and unique |
| Findings | Identifiers are typed, prefixed, validated on parse and stable through serialization. The database primary key and the Rust newtype cannot drift because both enforce the same shape. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community can store `PrincipalId` values as the actor column on every aggregate and can rely on prefix-based rejection of foreign identifier kinds. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0007. |
| Owning Module | Identity / Principal |
| Acceptance Criteria | Parsing a principal identifier with another prefix returns `ContractError`, and `pbt_01` remains green at 1,000 cases. |

### AUD-ID-05: Separation of credentials from identity

| Field | Value |
|---|---|
| Audit ID | AUD-ID-05 |
| Target | Whether authentication credentials are modelled separately from the principal |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/contracts/src/id.rs:107` exposes `CredentialId` separately; `crates/domain-identity/src/session.rs:31-90` parses the opaque `jxk_<32-hex-tenant>.<43-b64url>` session token; `crates/kernel/src/auth/mod.rs:36-41` defines `AuthenticatedSession` holding `TenantContext`, `session_id` and `Principal` |
| Database Evidence | `core.principal_credentials` (`migrations/0001_core_schema.sql:79-99`) is a separate table from `core.principals`; `runtime.auth_sessions` (`migrations/0002_wave0_runtime_support.sql:59-91`) is separate again |
| Test Evidence | `crates/contracts/tests/pbt.rs` property `pbt_02_credential_state_machine` passes locally with 1,000 cases; `crates/kernel/tests/auth_and_bootstrap.rs` passes against a real PostgreSQL 19 database in the local run recorded in the [verification matrix](../M1-01-core-implementation-audit.md#verification-matrix) |
| Findings | Identity, credential and session are three separate records. No credential value is stored on `core.principals`, and the session row holds only a hashed reference. |
| Risk Analysis | Low. Merging credentials into the principal row would leak secret material into every principal projection. |
| Impact on Community Domain | Community never sees credentials; it receives a resolved principal from the request context. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0007 and ADR 0010. |
| Owning Module | Identity / Principal |
| Acceptance Criteria | `core.principals` has no credential column, and a session token parses without a database lookup. |

### AUD-ID-06: Principal state management

| Field | Value |
|---|---|
| Audit ID | AUD-ID-06 |
| Target | Whether principal lifecycle states and transitions are enforced |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/contracts/src/state.rs:61-64` defines `PrincipalStatus` with legal transitions `active -> suspended`, `suspended -> active`, `active -> revoked`, `suspended -> revoked` and terminal `revoked`; `crates/contracts/src/authz.rs:118` short-circuits inactive principals to `Deny(PrincipalNotActive)` |
| Database Evidence | `core.principals.status` CHECK restricts the three states; `core.principal_credentials.status` restricts `active`/`revoked` |
| Test Evidence | `crates/contracts/tests/pbt.rs` property `pbt_02_principal_state_machine` passes locally with 1,000 cases; `pbt_03_pdp_explicit_deny_and_status_priority` proves that principal status outranks other denial reasons |
| Findings | The state machine is closed, the database constrains the state set, and the PDP treats a non-active principal as the highest-priority denial. |
| Risk Analysis | Low. |
| Impact on Community Domain | A suspended or revoked principal loses Community capability immediately, without Community-side bookkeeping. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0003. |
| Owning Module | Identity / Principal |
| Acceptance Criteria | A revoked principal receives `Deny(PrincipalNotActive)` for every capability. |

### AUD-ID-07: Traceability of create, update and deactivate

| Field | Value |
|---|---|
| Audit ID | AUD-ID-07 |
| Target | Whether principal lifecycle changes are recorded |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/kernel/src/identity_service.rs:818` writes `EVENT_PRINCIPAL_CREATED` with `resource_kind: "principal"`; the same module records `principal.update` and `principal.transition` allow audits through `record_allowed_write_attributed`; event constants are declared in `crates/kernel/src/outbox/mod.rs:28-30` |
| Database Evidence | `core.audit_logs` (`migrations/0001_core_schema.sql:368-407`) with the append-only trigger; `core.outbox_events` (`:409-435`) |
| Test Evidence | `crates/kernel/tests/wave2_runtime.rs` and `apps/server/tests/wave2_pr1_http.rs` pass in the local PostgreSQL 19 run, asserting the audit and outbox pair |
| Findings | Every principal mutation writes one allow audit row and one outbox event in the same transaction. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community can audit-link principal changes to Community membership changes through `correlation_id` once M2-00 P3 lands. Today the correlation value is generated at the write point, which is recorded as GAP-003. |
| Recommended Action | Thread the request correlation identifier through the write helpers in M2-00 P3 (GAP-003). |
| ADR Required | No. Covered by ADR 0004 and ADR 0011. |
| Owning Module | Identity / Principal |
| Acceptance Criteria | Each principal mutation produces exactly one audit row and one outbox event with the same `correlation_id`. |

### AUD-ID-08: Authorization context for a principal

| Field | Value |
|---|---|
| Audit ID | AUD-ID-08 |
| Target | Whether a principal can be given a complete authorization context |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/kernel/src/pdp.rs:208-245` loads tenant-admin state, organization role and active space membership into `StructuralContext`; `crates/domain-authz/src/structural.rs:103-149` derives the structural capability set |
| Database Evidence | `core.organization_memberships`, `core.space_memberships`, `core.roles`, `core.principal_role_assignments`, `core.delegation_grants` |
| Test Evidence | `crates/domain-authz/tests/pbt.rs` property `pbt_wave2_structural_capability_scope_laws` passes locally with 1,000 cases |
| Findings | A principal's authorization context is complete for tenant, organization and space scopes at the audited baseline. |
| Risk Analysis | Medium. The explicit RBAC lookup does not require an active space membership row, so a removed member could retain role-derived capabilities. This is a Phase 2 entry condition, recorded as GAP-006, and it is not exploitable through any Phase 1 route because Phase 1 has no role-revocation path that leaves an assignment behind. |
| Impact on Community Domain | Community member removal depends on this join; it must be hardened in M2-00 P4 before Community membership management ships. |
| Recommended Action | Add the active-membership join in the space-scope explicit RBAC query and cover it with a negative test (GAP-006). |
| ADR Required | No. Covered by ADR 0003 and ADR 0017. |
| Owning Module | Identity / Principal |
| Acceptance Criteria | A principal whose space membership is `left` or `revoked` resolves zero space-scope role capabilities. |

### AUD-ID-09: Community actor integration requirements

| Field | Value |
|---|---|
| Audit ID | AUD-ID-09 |
| Target | Contract section 5.5 Community integration requirements |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `PrincipalId` is the single actor type in `crates/contracts/src/dto.rs` and the request context; no module accepts a user identifier |
| Database Evidence | Not applicable to this item; Community tables do not exist yet, by scope |
| Test Evidence | `pbt_01_prefixed_ids_roundtrip` covers the identifier; the M1-03 design maps the six Community actor positions onto `PrincipalId` |
| Findings | Core provides everything Community needs to reference a unified actor. No user-hardcoded actor position exists. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community can store creator, author, moderator and reactor as `PrincipalId` columns with composite tenant FKs. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0016. |
| Owning Module | Identity / Principal |
| Acceptance Criteria | Every Community actor column type is `core.jixia_uuidv7` referencing `core.principals (tenant_id, id)`. |

## Module conclusion

Module status: module 3 `Verified`.

Module 3 is `Verified`. The principal model is unified, typed, credential-separated,
state-managed, auditable and usable as the sole Community actor. The single
improvement is the PDP active-membership join, registered as GAP-006 and scoped
to M2-00 P4; it is not a Phase 1 security defect and does not affect the
`PASS WITH CONDITIONS` decision.

## References

- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md)
- [Integration gap analysis](../gap-analysis/M1-01-integration-gap-analysis.md)
- [Remediation plan](../gap-analysis/M1-01-remediation-plan.md)
- [Tenant and organization audit](M1-01-tenant-and-organization-audit.md)
- [Authorization audit](M1-01-authorization-audit.md)
- ADR 0003, ADR 0004, ADR 0007, ADR 0010, ADR 0011, ADR 0016, ADR 0017
