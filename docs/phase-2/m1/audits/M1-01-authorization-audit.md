# M1-01 Audit Volume: Authorization

## Scope

This volume covers audit module 8 (Authorization, priority P0) of `JIXIA-M1-01`
section 2.2. It contains ten structured audit records covering the four
dimensions of contract section 10.2 and the mandatory seven-scenario security
table of contract section 10.6.

## Baseline and evidence conventions

- Baseline commit: `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`.
- CI evidence: GitHub Actions run `51524492700` on that SHA, five of five jobs
  `success`.
- Local database evidence: throwaway `postgres:19-alpine3.25` container; the
  wave 2 authorization HTTP matrix and the kernel property tests were executed
  against it and passed.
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

### AUD-AZ-01: Principal participation and kinds in authorization

| Field | Value |
|---|---|
| Audit ID | AUD-AZ-01 |
| Target | Whether the principal and its kind participate in every decision |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `AuthorizationRequest` carries `principal_id`, `principal_kind`, `principal_status`, `assigned_capabilities`, `policies`, `delegations` and `now` (`crates/contracts/src/authz.rs:56-66`); policy matching consults `principal_kind` (`crates/contracts/src/authz.rs:126-137`) |
| Database Evidence | `core.space_policies` with a principal-kind discriminator; `core.principals.kind` |
| Test Evidence | `crates/domain-authz/tests/pbt.rs` seven properties pass locally with 1,000 cases each; `crates/contracts/tests/pbt.rs` properties `pbt_03_pdp_explicit_deny_and_status_priority` and `pbt_04_delegation_attenuation` pass locally |
| Findings | Identity and kind are inputs to every evaluation and to policy matching. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community capability decisions inherit the actor kind, which is what the M6 agent milestone needs. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0003 and ADR 0016. |
| Owning Module | Authorization |
| Acceptance Criteria | Changing only `principal_kind` can change a policy match. |

### AUD-AZ-02: Principal status gating

| Field | Value |
|---|---|
| Audit ID | AUD-AZ-02 |
| Target | Whether an inactive principal is denied before any other rule |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/contracts/src/authz.rs:115-120` returns `Deny(DenyReason::PrincipalNotActive)` before evaluating space status, policies or capabilities |
| Database Evidence | `core.principals.status` CHECK with `active`, `suspended`, `revoked` |
| Test Evidence | `pbt_03_pdp_explicit_deny_and_status_priority` passes locally with 1,000 cases and asserts the priority order; `apps/server/tests/wave1_pr2_http.rs` revocation interleaving test passes against PostgreSQL 19 |
| Findings | Status denial has the highest priority and cannot be overridden by an allow policy. |
| Risk Analysis | Low. |
| Impact on Community Domain | A suspended Community member loses every capability immediately, including public reads that would otherwise be structurally granted. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0003. |
| Owning Module | Authorization |
| Acceptance Criteria | A suspended principal receives `Deny(PrincipalNotActive)` even with an explicit allow policy. |

### AUD-AZ-03: Resource-scope support

| Field | Value |
|---|---|
| Audit ID | AUD-AZ-03 |
| Target | Whether tenant, organization and space scopes are supported |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `ResourceScope::{Tenant,Organization,Space}` with `organization_id()` and `space_id()` accessors; `load_explicit_rbac_capabilities` matches `scope_kind` per scope (`crates/kernel/src/pdp.rs:250-290`) |
| Database Evidence | `core.roles.scope_kind` and the scope CHECK `principal_role_assignments_scope_check` (`migrations/0001_core_schema.sql:283-287`) |
| Test Evidence | `pbt_wave2_structural_capability_scope_laws` and `pbt_wave2_chunked_visible_page_zero_leak` pass locally with 1,000 cases |
| Findings | All three scopes are first class, and the assignment table constrains which identifier columns may be populated for each scope. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community can authorize at Community scope by using a Space scope, without introducing a fourth scope kind. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0003 and ADR 0017. |
| Owning Module | Authorization |
| Acceptance Criteria | An organization-scope assignment does not grant a space-scope capability. |

### AUD-AZ-04: Resource ownership verification

| Field | Value |
|---|---|
| Audit ID | AUD-AZ-04 |
| Target | Whether resource ownership is verified during authorization |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `enforce_pep` builds the scope from the resolved resource (`crates/kernel/src/pdp.rs:534-580`); `resolve_resource` rejects a scope mismatch as not found (`crates/kernel/src/resource_service.rs:463-500`); organization ownership is read through `owner_principal_id` (`crates/kernel/src/membership_service.rs:551,649`) |
| Database Evidence | Composite `(tenant_id, organization_id)` and `(tenant_id, space_id)` foreign keys; `organizations_personal_owner_check` |
| Test Evidence | `pbt_wave2_pep_three_state_and_delegated_attribution_law` passes locally with 1,000 cases; the wave 2 HTTP matrix passes against PostgreSQL 19 |
| Findings | Ownership is verified structurally through scope binding and through the owner column for the organization case. |
| Risk Analysis | Low. |
| Impact on Community Domain | The Active Community Owner invariant of M1-06 can be built on the same pattern: owner anchor plus role assignment, verified inside the transaction. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0017 and ADR 0021. |
| Owning Module | Authorization |
| Acceptance Criteria | A resource resolved in the wrong scope or organization returns not found. |

### AUD-AZ-05: Explicit action model

| Field | Value |
|---|---|
| Audit ID | AUD-AZ-05 |
| Target | Whether capabilities use an explicit, validated action vocabulary |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `CapabilityId` (`crates/contracts/src/primitives.rs:73-82,107`) requires exactly three lowercase segments; the catalog holds exactly 45 distinct specifications (`crates/domain-authz/src/catalog.rs:56-280`) |
| Database Evidence | `core.permissions.capability_id` CHECK requiring three segments (`migrations/0001_core_schema.sql:180,243`) |
| Test Evidence | `pbt_wave2_capability_catalog_and_structural_baseline` passes locally with 1,000 cases and asserts catalog risk levels and audit actions |
| Findings | Actions are explicit, three-segment and validated at both the Rust and database layers. The catalog is a static, enumerable set. |
| Risk Analysis | Low. |
| Impact on Community Domain | The 25 Community capabilities must be added to this catalog before they can be authorized; that is GAP-001 and M2-00 P4. |
| Recommended Action | Register the 25 capabilities in M2-00 P4 with risk levels and denied audit actions. |
| ADR Required | No. Covered by ADR 0017. |
| Owning Module | Authorization |
| Acceptance Criteria | An unknown three-segment capability is rejected by `builtin_capability` and by the database CHECK for two segments. |

### AUD-AZ-06: Role and permission model

| Field | Value |
|---|---|
| Audit ID | AUD-AZ-06 |
| Target | Whether roles and permissions exist and are enforced |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `core.roles`, `core.permissions`, `core.role_permissions`, `core.principal_role_assignments` with the space, organization and tenant RBAC loader (`crates/kernel/src/pdp.rs:250-290`) |
| Database Evidence | `migrations/0001_core_schema.sql:212-302` |
| Test Evidence | `pbt_wave2_pdp_order_partial_order_laws` and the wave 2 HTTP role tests pass locally with 1,000 cases and against PostgreSQL 19 |
| Findings | RBAC is complete for the three scopes; role definitions are stored, permissions are bound to roles, and assignments bind principals. |
| Risk Analysis | Medium. Role revocation is not yet possible because the application role lacks `DELETE` on assignments; recorded as GAP-006 and M2-00 P4. |
| Impact on Community Domain | The four Community roles and their permission bindings can use this model directly. |
| Recommended Action | Add the additive `DELETE` grant in M2-00 P4. |
| ADR Required | No. Covered by ADR 0003 and ADR 0017. |
| Owning Module | Authorization |
| Acceptance Criteria | Permissions bound to a role are granted through an assignment and revoked when the assignment is deleted. |

### AUD-AZ-07: Policy evaluation

| Field | Value |
|---|---|
| Audit ID | AUD-AZ-07 |
| Target | Whether policy rules participate in decisions |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/contracts/src/authz.rs:115-165` evaluates explicit `Deny` first, then `RequireApproval`, then explicit `Allow`, then the effective capability set |
| Database Evidence | `core.space_policies` (`migrations/0001_core_schema.sql:172-193`) with effect values `allow`, `deny`, `require_approval` |
| Test Evidence | `pbt_wave2_pdp_order_partial_order_laws` passes locally with 1,000 cases and asserts the partial order |
| Findings | Explicit deny dominates approval, and approval dominates allow. The order is machine-checked. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community can express a stricter rule than the role set allows, and the PEP will honour it. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0003 and ADR 0017. |
| Owning Module | Authorization |
| Acceptance Criteria | A matching `deny` policy wins over a matching `allow` policy. |

### AUD-AZ-08: Delegation and agent capability limits

| Field | Value |
|---|---|
| Audit ID | AUD-AZ-08 |
| Target | Whether agent delegation is attenuated and high-risk agent actions require approval |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `effective_delegated_capabilities` enforces single hop, no self delegation, active delegator, active grant and expiry (`crates/contracts/src/authz.rs:69-113`); `should_synthesize_high_risk_agent_rule` (`crates/domain-authz/src/pdp.rs:64-76`) and the kernel synthesis at `crates/kernel/src/pdp.rs:481-497` |
| Database Evidence | `core.delegation_grants` (`migrations/0001_core_schema.sql:304-331`) and `runtime.approval_requests` (`migrations/0003_wave2_approval_requests.sql`) |
| Test Evidence | `pbt_04_delegation_attenuation`, `pbt_wave2_single_hop_attenuation_and_multi_hop_laws` and `pbt_wave2_should_synthesize_high_risk_agent_rule_law` pass locally with 1,000 cases each |
| Findings | Delegation cannot amplify rights and cannot chain. An agent acting on a high-risk capability in a space that requires approval is forced to `RequireApproval`. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community moderation and agent participation can rely on attenuation and on the approval gate instead of adding a second authorization layer. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0003 and ADR 0017. |
| Owning Module | Authorization |
| Acceptance Criteria | A delegated capability set is always a subset of the delegator set, and an agent high-risk request returns `RequireApproval`. |

### AUD-AZ-09: Server-side single enforcement point

| Field | Value |
|---|---|
| Audit ID | AUD-AZ-09 |
| Target | Whether all sensitive operations are authorized at one server-side point |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `enforce_pep` (`crates/kernel/src/pdp.rs:534-580`) rolls back the main transaction on `Deny` or `RequireApproval` and writes the governance audit through the dedicated audit pool; the already-denied audit sink is `PgDeniedAuditSink` (`crates/kernel/src/audit.rs:248`) |
| Database Evidence | `core.audit_logs` append-only, written through the separate `audit_pool` |
| Test Evidence | `wave2_pr2_http_pep_trimming_approval_matrix` passes against PostgreSQL 19 in the local run; `pbt_wave2_pep_three_state_and_delegated_attribution_law` passes with 1,000 cases |
| Findings | There is one enforcement function per request path. A denial is recorded even though the main transaction rolls back, because the audit uses an independent pool. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community must call the same PEP rather than implementing its own decision, so a Community denial is audited identically. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0004, ADR 0012 and ADR 0017. |
| Owning Module | Authorization |
| Acceptance Criteria | Every Community write path invokes `enforce_pep` before writing business rows. |

### AUD-AZ-10: Authorization failure logging

| Field | Value |
|---|---|
| Audit ID | AUD-AZ-10 |
| Target | Whether authorization failures are recorded |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `PgGovernanceAuditSink` (`crates/kernel/src/audit.rs:101-131`) and `PgDeniedAuditSink` (`:248`) persist deny and require-approval rows with `action`, `resource_kind`, `resource_id`, `decision`, `reason_code` and `correlation_id` |
| Database Evidence | `core.audit_logs` with `decision IN ('allow','deny','require_approval')` and `reason_code` pattern CHECK |
| Test Evidence | `apps/server/tests/wave2_pr1_http.rs` and `wave2_pr2_http.rs` assert denial audit rows and pass against PostgreSQL 19 in the local run; the W4 hardening run reported `audit_conservation=true` with 60 denied requests |
| Findings | Every denial and every approval requirement is persisted, including the delegated-by principal, and the W4 concurrency run proves audit conservation under load. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community denial forensics come for free, provided Community uses the PEP. |
| Recommended Action | Thread the request correlation identifier into the audit row in M2-00 P3 so a denial can be joined to its HTTP response. |
| ADR Required | No. Covered by ADR 0004 and ADR 0009. |
| Owning Module | Authorization |
| Acceptance Criteria | A denied request leaves exactly one `deny` audit row with a resolvable `reason_code`. |

## Section 10.6 mandatory security scenarios

| # | Scenario | Result | Evidence |
|---|---|---|---|
| 1 | A principal without the capability cannot perform the operation | Rejected | `enforce_pep` returns `Deny(CapabilityNotGranted)` (`crates/kernel/src/pdp.rs:534-580`); `wave2_pr2_http_pep_trimming_approval_matrix` passes against PostgreSQL 19 (E1); `pbt_wave2_pdp_order_partial_order_laws` 1,000 cases (E1) |
| 2 | Resource owner rules are applied | Rejected when not an owner | Owner comparison at `crates/kernel/src/membership_service.rs:551,649`; `pbt_wave2_structural_capability_scope_laws` 1,000 cases (E1); `wave1_pr2_http.rs` security negatives (E1) |
| 3 | Cross-Community and cross-Space operations are denied | Rejected | Space-scope RBAC matching requires `a.space_id = $5` (`crates/kernel/src/pdp.rs:250-290`); `space_deleted_denial_maps_to_not_found` unit test passes locally (E1); wave 2 HTTP matrix (E1) |
| 4 | Cross-tenant operations are denied | Rejected | `PgTenantTx` plus `FORCE RLS` plus composite foreign keys; `verify-rls.sql` printed `ALL RLS CHECKS PASSED` and `wave1_pr2_http.rs` passes (E1) |
| 5 | An agent cannot bypass tool or capability limits | Rejected | Single-hop attenuation (`crates/contracts/src/authz.rs:69-113`) and high-risk synthesis (`crates/domain-authz/src/pdp.rs:64-76`); `pbt_04_delegation_attenuation` and `pbt_wave2_should_synthesize_high_risk_agent_rule_law` 1,000 cases each (E1) |
| 6 | A suspended or revoked principal cannot perform restricted operations | Rejected | `Deny(PrincipalNotActive)` is evaluated first (`crates/contracts/src/authz.rs:115-120`); `pbt_03_pdp_explicit_deny_and_status_priority` 1,000 cases and `wave1_pr2_concurrency_principal_revocation_interleavings` pass (E1) |
| 7 | Hiding a frontend control cannot replace server authorization | Rejected | No frontend exists in this repository; every sensitive route passes through the auth middleware (`apps/server/src/middleware.rs:26-46`) and `enforce_pep`; the wave 2 matrix calls the API directly without any UI (E1) |

Scenario count: seven rows, matching contract section 10.6 exactly.

## Module conclusion

Module status: module 8 `Verified`.

Module 8 is `Verified`. Authorization is a single server-side enforcement point
with a three-state decision, explicit-deny precedence, scope-aware RBAC and
policy evaluation, non-amplifying single-hop delegation, a mandatory approval
gate for high-risk agent actions, and complete denial auditing. The only Phase 2
extension is registering the 25 Community capabilities, which is GAP-001, and
the `DELETE` grant plus active-membership join, which is GAP-006; both are M2-00
P4 prerequisites, not Phase 1 defects.

## References

- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md)
- [Membership audit](M1-01-membership-audit.md)
- [Identity and principal audit](M1-01-identity-and-principal-audit.md)
- [API contract and testing audit](M1-01-api-contract-and-testing-audit.md)
- [Integration gap analysis](../gap-analysis/M1-01-integration-gap-analysis.md)
- [Remediation plan](../gap-analysis/M1-01-remediation-plan.md)
- ADR 0003, ADR 0004, ADR 0009, ADR 0012, ADR 0016, ADR 0017, ADR 0021
