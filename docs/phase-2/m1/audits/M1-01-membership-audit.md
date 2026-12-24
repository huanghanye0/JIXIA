# M1-01 Audit Volume: Membership

## Scope

This volume covers audit module 7 (Membership, priority P0) of `JIXIA-M1-01`
section 2.2. It contains nine structured audit records covering the eight checks
of contract section 9.2 and the acceptance criteria of section 9.5, and it
records the one Phase 2 entry condition owned by this module.

## Baseline and evidence conventions

- Baseline commit: `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`.
- CI evidence: GitHub Actions run `51524492700` on that SHA, five of five jobs
  `success`.
- Local database evidence: throwaway `postgres:19-alpine3.25` with
  `core-schema.sql`, `verify-rls.sql` and `verify-rls-mutation.sql` applied;
  `ALL RLS CHECKS PASSED` and `ALL RLS MUTATION GATE CHECKS PASSED`.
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

### AUD-MB-01: Membership independence from the principal

| Field | Value |
|---|---|
| Audit ID | AUD-MB-01 |
| Target | Whether membership is a separate relation rather than a principal attribute |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `crates/kernel/src/membership_service.rs` owns both membership kinds; principals carry no membership column |
| Database Evidence | `core.organization_memberships` (`migrations/0001_core_schema.sql:100-116`) and `core.space_memberships` (`:147-170`), both keyed by `(tenant_id, principal_id)` with their own status |
| Test Evidence | `apps/server/tests/wave2_pr2_http.rs` membership regression test passes against PostgreSQL 19 in the local run |
| Findings | Membership is an independent relation with its own lifecycle, not a field on the principal. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community can hold multiple simultaneous memberships per principal and can remove one without touching the principal. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0015. |
| Owning Module | Membership |
| Acceptance Criteria | Revoking one membership leaves the principal and its other memberships unchanged. |

### AUD-MB-02: Principal-to-organization membership

| Field | Value |
|---|---|
| Audit ID | AUD-MB-02 |
| Target | Whether principal-to-organization membership is supported |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `list_organization_memberships` at `crates/kernel/src/membership_service.rs:279`, `create_organization_membership` at 341, `update_organization_membership` at 479, `transition_organization_membership` at 609 |
| Database Evidence | `core.organization_memberships.member_role IN ('owner','admin','member')` and `status IN ('invited','active','suspended','left','revoked')` |
| Test Evidence | `apps/server/tests/wave1_http.rs` and `apps/server/tests/wave2_pr2_http.rs` pass locally; `pbt_02_membership_state_machine` passes with 1,000 cases |
| Findings | Organization membership is complete: list, create, update and transition are all implemented with authorization. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community organization-level moderation can rely on the Core organization membership instead of a parallel list. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0015. |
| Owning Module | Membership |
| Acceptance Criteria | An organization membership can be created, listed, updated and transitioned through the service surface. |

### AUD-MB-03: Principal-to-space membership

| Field | Value |
|---|---|
| Audit ID | AUD-MB-03 |
| Target | Whether principal-to-space membership is supported |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `list_space_memberships` at `crates/kernel/src/membership_service.rs:889`, `create_space_membership` at 956, `transition_space_membership` at 1104 |
| Database Evidence | `core.space_memberships` with composite foreign keys to `core.spaces` and `core.organizations` |
| Test Evidence | `apps/server/tests/wave2_pr2_http.rs` passes locally; `crates/kernel/tests/pbt_pr2.rs` membership properties pass against PostgreSQL 19 in the local run |
| Findings | Space membership is implemented and authorized with `space.member.manage` or a self-service path. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community membership is delegated to this table; Community does not create a second membership system. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0015. |
| Owning Module | Membership |
| Acceptance Criteria | A Space membership can be created and transitioned, and the operation is audited. |

### AUD-MB-04: Member roles

| Field | Value |
|---|---|
| Audit ID | AUD-MB-04 |
| Target | Whether different member roles are supported |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | Organization roles are `member_role`; Space roles are `core.roles` rows with `scope_kind = 'space'` assigned through `core.principal_role_assignments`; the structural PDP loads the organization role (`crates/kernel/src/pdp.rs:220-227`) |
| Database Evidence | `core.organization_memberships.member_role CHECK`; `core.roles` (`migrations/0001_core_schema.sql:212-237`); `core.principal_role_assignments` (`:271-302`) |
| Test Evidence | `pbt_wave2_structural_capability_scope_laws` passes with 1,000 cases; the wave 2 HTTP matrix test passes locally |
| Findings | Two role models coexist deliberately: a fixed organization role on the membership row and an open Space role set through assignments. `core.space_memberships` has no role column by design. |
| Risk Analysis | Low for Phase 1. The role model is the correct one for Community, but it depends on two Phase 2 changes recorded in AUD-MB-09. |
| Impact on Community Domain | The four Community roles become Space-scoped Core roles, so Community needs no role column and no parallel role table. |
| Recommended Action | None for Phase 1. See AUD-MB-09 and GAP-005 for the Phase 2 prerequisites. |
| ADR Required | No. Covered by ADR 0003, ADR 0015 and ADR 0017. |
| Owning Module | Membership |
| Acceptance Criteria | A Space-scope role assignment grants its capabilities only inside the assigned Space. |

### AUD-MB-05: Member status

| Field | Value |
|---|---|
| Audit ID | AUD-MB-05 |
| Target | Whether member status is modelled and enforced |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `MembershipStatus` (`crates/contracts/src/state.rs:88-110`) with five states and the legal transition matrix; `transition_membership` rejects anything else |
| Database Evidence | `core.space_memberships.status` and `core.organization_memberships.status` CHECK constraints |
| Test Evidence | `pbt_02_membership_state_machine` passes locally with 1,000 cases; the HTTP membership transition regression test passes locally |
| Findings | The status set and the transition matrix are closed and shared by both membership kinds. |
| Risk Analysis | Low. A terminal state is final: `left` and `revoked` have no outgoing transition. |
| Impact on Community Domain | Removed or departed members cannot become active again through an existing row; re-joining requires a new row. |
| Recommended Action | Enforce the new-row rule in the Community membership orchestrator. |
| ADR Required | No. Covered by ADR 0003 and ADR 0015. |
| Owning Module | Membership |
| Acceptance Criteria | A transition from `left` or `revoked` to any state is rejected. |

### AUD-MB-06: Invite, join, leave and removal

| Field | Value |
|---|---|
| Audit ID | AUD-MB-06 |
| Target | Whether the four membership operations exist |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | Invite is `create_space_membership` (status `invited`); join, leave and removal are transitions through `transition_space_membership`; a non-manager self transition requires `principal.self.manage` and a self-transition-legal status pair (`crates/kernel/src/membership_service.rs:1140-1210`) |
| Database Evidence | `core.space_memberships.status` plus audit and outbox rows written in the same transaction |
| Test Evidence | `wave2_pr2_http_membership_transition_regressions` passes locally; `pbt_02_membership_state_machine` passes with 1,000 cases |
| Findings | All four operations exist. Manager transitions and self transitions are distinguished explicitly, and an illegal self transition is denied with an audit row. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community can implement join and leave by delegating to these transitions rather than adding a new endpoint shape. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0015 and ADR 0017. |
| Owning Module | Membership |
| Acceptance Criteria | A self join from `invited` succeeds, a self transition from `revoked` fails, and a manager removal succeeds. |

### AUD-MB-07: Agent versus human member policy

| Field | Value |
|---|---|
| Audit ID | AUD-MB-07 |
| Target | Whether agent and human membership policies are distinguishable |
| Audit Status | Partial |
| Evidence Level | E2 |
| Code Evidence | Membership rows do not record the principal kind, so a policy is derived from the principal at evaluation time; the PDP already treats agent principals differently for high-risk capabilities (`crates/domain-authz/src/pdp.rs:64-76`) |
| Database Evidence | `core.principals.kind` is available but not joined by membership queries |
| Test Evidence | `pbt_wave2_should_synthesize_high_risk_agent_rule_law` passes with 1,000 cases and proves the agent-only high-risk rule |
| Findings | A distinct agent membership policy does not exist. Agent risk differentiation happens in authorization, not in membership. |
| Risk Analysis | Low. Phase 1 has no requirement for a separate agent membership tier, and the current split keeps agent restrictions where they can be enforced, in the PDP. |
| Impact on Community Domain | Community agent participation (M6) uses the existing PDP approval path; no membership change is required for that milestone. |
| Recommended Action | Keep membership kind-agnostic; express any future agent-specific policy as a capability rule, not as a membership column. |
| ADR Required | No. Covered by ADR 0003 and ADR 0016. |
| Owning Module | Membership |
| Acceptance Criteria | An agent member is subject to the high-risk approval rule while a human member with the same role is not. |

### AUD-MB-08: Join time and operator recording

| Field | Value |
|---|---|
| Audit ID | AUD-MB-08 |
| Target | Whether the join time and the acting operator are recorded |
| Audit Status | Partial |
| Evidence Level | E2 |
| Code Evidence | Membership rows record `created_at` and `updated_at` and a `version`; the actor and the decision are recorded in `core.audit_logs` through `record_allowed_write_attributed` in the same transaction |
| Database Evidence | `core.space_memberships` and `core.organization_memberships` have `created_at`/`updated_at` but no dedicated `joined_at` column; `core.audit_logs` carries `actor_principal_id`, `action`, `resource_kind`, `resource_id` and `occurred_at` |
| Test Evidence | The wave 2 HTTP membership regression test asserts the audit row and passes locally |
| Findings | The operator is recorded exactly. The join time is derivable from `created_at` when the invitation and the acceptance happen together, but an acceptance on a later date is only observable through the audit trail, not as a column. |
| Risk Analysis | Low. Community does not need a separate join timestamp for authorization; it needs the audit trail, which exists. |
| Impact on Community Domain | Community member listings should derive the join date from the audit trail or add a Community-owned profile field rather than altering `core.space_memberships`. |
| Recommended Action | Do not add a Core column; if a display timestamp is required, store it in the Community-owned member profile. |
| ADR Required | No. ADR 0015 keeps membership in Core without Community columns. |
| Owning Module | Membership |
| Acceptance Criteria | The join operator is recoverable from `core.audit_logs` for every accepted membership. |

### AUD-MB-09: Community membership delegation prerequisites

| Field | Value |
|---|---|
| Audit ID | AUD-MB-09 |
| Target | Contract section 9.4 and 9.5: whether Community can delegate membership safely |
| Audit Status | Partial |
| Evidence Level | E2 |
| Code Evidence | `migrations/0001_core_schema.sql:456-457` grants `DELETE` only on `core.role_permissions`; `core.principal_role_assignments` receives `UPDATE` but no `DELETE`. `load_explicit_rbac_capabilities` (`crates/kernel/src/pdp.rs:250-290`) joins assignments and permissions without joining `core.space_memberships` |
| Database Evidence | Grant list at `migrations/0001_core_schema.sql:437-458`; the missing grant forces `revoke_space_role` and member removal to fail with SQLSTATE `42501` once a revocation path is added |
| Test Evidence | Phase 1 has no role-revocation path, so no Phase 1 test can exercise the missing grant; the PDP shape is asserted by the structural and explicit capability properties |
| Findings | Two prerequisites remain before Community may manage Space roles: the `DELETE` grant on `core.principal_role_assignments`, and an active-membership requirement in the Space-scope explicit RBAC lookup. |
| Risk Analysis | Medium for Phase 2, low for Phase 1. A removed member could keep role-derived capabilities once role management exists; in Phase 1 no such path exists. Registered as GAP-005 and M2-00 P4. |
| Impact on Community Domain | Community member removal and owner-transfer demotion depend on both fixes. |
| Recommended Action | Land the additive grant and the PDP join in M2-00 P4 with negative tests for a revoked member. |
| ADR Required | No. Covered by ADR 0003, ADR 0015 and ADR 0017. |
| Owning Module | Membership |
| Acceptance Criteria | A principal whose Space membership is `left` or `revoked` resolves no Space-scope role capabilities, and deleting a role assignment by `jixia_app` succeeds. |

## Module conclusion

Module status: module 7 `Partial`.

Module 7 is `Verified` for Phase 1 behaviour: membership is independent,
versioned, state-machine enforced, audited and complete for organization and
Space scopes. It is `Partial` only for three forward-looking items: a
kind-specific agent policy (deliberately absent), a dedicated `joined_at`
column (deliberately absent, with the audit trail as the source of truth), and
the two M2-00 P4 authorization prerequisites. None of the three is a Phase 1
security defect.

## References

- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md)
- [Authorization audit](M1-01-authorization-audit.md)
- [Tenant and organization audit](M1-01-tenant-and-organization-audit.md)
- [Integration gap analysis](../gap-analysis/M1-01-integration-gap-analysis.md)
- [Remediation plan](../gap-analysis/M1-01-remediation-plan.md)
- ADR 0003, ADR 0015, ADR 0016, ADR 0017
