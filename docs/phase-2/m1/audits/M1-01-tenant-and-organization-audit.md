# M1-01 Audit Volume: Tenant and Organization

## Scope

This volume covers audit module 4 (Tenant, priority P0) and audit module 5
(Organization, priority P0) of `JIXIA-M1-01` section 2.2. It contains seventeen
structured audit records, including the mandatory six-scenario security table of
contract section 6.3 and the acceptance criteria of sections 6.5 and 7.4.

## Baseline and evidence conventions

- Baseline commit: `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`.
- CI evidence: GitHub Actions run `51524492700` on that SHA, five of five jobs
  `success`.
- Local database evidence: a throwaway `postgres:19-alpine3.25` container
  received `contracts/database/v1/core-schema.sql`, then
  `verify-rls.sql` and `verify-rls-mutation.sql` with `ON_ERROR_STOP=1`.
  `verify-rls.sql` printed `ALL RLS CHECKS PASSED`; `verify-rls-mutation.sql`
  printed `ALL RLS MUTATION GATE CHECKS PASSED`.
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

## Tenant audit records

### AUD-TEN-01: Tenant model and tenant context

| Field | Value |
|---|---|
| Audit ID | AUD-TEN-01 |
| Target | Existence of a tenant model and a server-side tenant context |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `crates/kernel-boundary/src/lib.rs:80-100` declares `TenantContext` with private fields and read-only accessors `tenant_id()` and `actor_principal_id()`; `crates/kernel/src/tenant_tx.rs:108-127` declares `PgTenantTx::begin` |
| Database Evidence | `core.tenants` (`migrations/0001_core_schema.sql:16-26`) with UUIDv7 primary key, unique slug, `status IN ('active','suspended','archived')`, `version >= 1` |
| Test Evidence | Four `jixia-kernel-boundary` doctests pass locally, three of them `compile_fail`, proving that `TenantContext` cannot be constructed by field literal |
| Findings | A tenant is a first-class record and a request carries a non-forgeable context type. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community will accept `TenantContext` only, never a raw tenant identifier, matching ADR 0002. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0002 and ADR 0007. |
| Owning Module | Tenant |
| Acceptance Criteria | A caller outside the crate cannot construct `TenantContext` by struct literal. |

### AUD-TEN-02: Tenant identifier provenance

| Field | Value |
|---|---|
| Audit ID | AUD-TEN-02 |
| Target | Whether the tenant identifier comes from a trusted server-side source |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `apps/server/src/middleware.rs:26-46` authenticates the bearer token, resolves the session, and inserts the resolved `AuthenticatedSession`; no request header or body field supplies a tenant |
| Database Evidence | `runtime.auth_sessions` (`migrations/0002_wave0_runtime_support.sql:59-91`) binds a session to one tenant |
| Test Evidence | `apps/server/tests/wave1_pr2_http.rs` security-negative test passes in the local PostgreSQL 19 run and asserts that a forged tenant header does not change the resolved tenant |
| Findings | The tenant is derived only from the authenticated session token `jxk_<32-hex-tenant>.<43-b64url>` (`crates/domain-identity/src/session.rs:31-90`). The repository contains no `X-Tenant-Id` handling. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community handlers inherit a trusted tenant without parsing client input. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0002 and ADR 0010. |
| Owning Module | Tenant |
| Acceptance Criteria | A request that sets an arbitrary tenant header resolves to the session tenant. |

### AUD-TEN-03: Current request tenant resolution

| Field | Value |
|---|---|
| Audit ID | AUD-TEN-03 |
| Target | Whether the current request tenant is identifiable inside the service layer |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `PgTenantTx::tenant_id()` returns the bound tenant; `AuthenticatedSession` (`crates/kernel/src/auth/mod.rs:36-41`) carries `TenantContext` and the resolved `Principal` |
| Database Evidence | `PgTenantTx::begin` executes `SELECT set_config('app.current_tenant_id', $1, true)` and then verifies the value (`crates/kernel/src/tenant_tx.rs:108-127`) |
| Test Evidence | `crates/kernel/tests/tenant_tx.rs` passes against real PostgreSQL 19 locally; it asserts the setting is transaction-local and reverts afterwards |
| Findings | The tenant is available as a typed value and as a transaction-local database setting. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community repositories receive the tenant through the transaction, so every statement is scoped without a manual predicate. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0002 and ADR 0021. |
| Owning Module | Tenant |
| Acceptance Criteria | After commit, `current_setting('app.current_tenant_id')` is empty on the pooled connection. |

### AUD-TEN-04: Database tenant isolation mechanism

| Field | Value |
|---|---|
| Audit ID | AUD-TEN-04 |
| Target | Whether the database enforces tenant isolation |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `migrations/0001_core_schema.sql:460-579` enables and forces row level security and creates policy `tenant_isolation` on all 17 `core` tables; `runtime` tables are covered in `0002`-`0005` |
| Database Evidence | `contracts/database/v1/verify-rls.sql` asserts catalog state and cross-tenant visibility for every table |
| Test Evidence | Locally executed `verify-rls.sql` printed `tenant B visibility checks passed for all 17 tables` and `ALL RLS CHECKS PASSED`; `verify-rls-mutation.sql` printed `ALL RLS MUTATION GATE CHECKS PASSED` |
| Findings | Isolation is fail-closed and enforced by PostgreSQL itself: `FORCE ROW LEVEL SECURITY` applies even to the table owner, and the policy compares against the transaction setting. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community tables must reproduce the same pattern; the M1-04 design already specifies `ENABLE` plus `FORCE` plus a `tenant_isolation` policy per table. |
| Recommended Action | None for Core. Apply the identical pattern to `community.*` in M2. |
| ADR Required | No. Covered by ADR 0002 and ADR 0021. |
| Owning Module | Tenant |
| Acceptance Criteria | Removing `FORCE ROW LEVEL SECURITY` from any table makes the mutation gate fail. |

### AUD-TEN-05: Automatic tenant scoping of queries

| Field | Value |
|---|---|
| Audit ID | AUD-TEN-05 |
| Target | Whether queries are automatically tenant-limited |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | Services issue statements without a tenant predicate and rely on the policy; the application role `jixia_app` is `NOBYPASSRLS` (`migrations/0001_core_schema.sql:13`) |
| Database Evidence | Policies compare `tenant_id` (or `id` for `core.tenants`) to `current_setting('app.current_tenant_id', true)` |
| Test Evidence | `verify-rls.sql` proves zero rows are visible for another tenant; the HTTP security-negative test confirms the same through the API |
| Findings | Scoping is structural rather than per-query discipline, so a forgotten predicate cannot leak rows. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community queries inherit the same guarantee as long as Community tables use the same policy shape. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0002 and ADR 0021. |
| Owning Module | Tenant |
| Acceptance Criteria | A SELECT without a tenant predicate returns only the current tenant rows. |

### AUD-TEN-06: Cross-tenant access vulnerabilities

| Field | Value |
|---|---|
| Audit ID | AUD-TEN-06 |
| Target | Whether cross-tenant read or write is possible through any surface |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | Three independent layers: the typed context, the transaction-local setting and the fail-closed policy; composite `(tenant_id, id)` foreign keys prevent cross-tenant linkage (`core-schema.sql` per table) |
| Database Evidence | Every composite foreign key includes `tenant_id`; `verify-rls-mutation.sql` proves that a cross-tenant INSERT is rejected with SQLSTATE `42501` |
| Test Evidence | `apps/server/tests/wave1_pr2_http.rs` security-negative test and `crates/kernel/tests/wave1_space_transition_race.rs` pass locally against PostgreSQL 19 |
| Findings | No cross-tenant path was found. Phase 1 therefore has zero P0 tenant-isolation vulnerabilities. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community can rely on the same three layers and must add composite foreign keys for its eleven tables. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0002, ADR 0018 and ADR 0021. |
| Owning Module | Tenant |
| Acceptance Criteria | The RLS mutation gate and the HTTP security-negative suite stay green. |

### AUD-TEN-07: Background task tenant context

| Field | Value |
|---|---|
| Audit ID | AUD-TEN-07 |
| Target | Whether asynchronous work carries a tenant context |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `OutboxDispatcher::run_once_inner` (`crates/kernel/src/outbox/dispatcher.rs:210-274`) enumerates tenant identifiers through `dispatch_tenant_ids` and dispatches each tenant separately, so every delivery runs inside its own `PgTenantTx` |
| Database Evidence | `core.outbox_events` is tenant-scoped and policy-protected |
| Test Evidence | `crates/kernel/tests/wave3_outbox.rs` and `apps/server/tests/wave3_outbox_http.rs` pass in the local PostgreSQL 19 run; the dispatcher unit tests and the wave 3 properties also pass |
| Findings | There is no global task without a tenant. A task that cannot state a tenant cannot obtain a transaction, because `PgTenantTx::begin` requires a `TenantContext`. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community event consumers must claim receipts inside a tenant transaction, which the `try_claim_consumer_receipt` helper already requires. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0004 and ADR 0011. |
| Owning Module | Tenant |
| Acceptance Criteria | Every dispatch path begins a `PgTenantTx` before touching tenant data. |

### AUD-TEN-08: Cache tenant dimension

| Field | Value |
|---|---|
| Audit ID | AUD-TEN-08 |
| Target | Whether cache keys carry a tenant dimension |
| Audit Status | Not Applicable |
| Evidence Level | E2 |
| Code Evidence | The workspace contains no cache client and no Redis dependency; the only stateful stores are PostgreSQL and process memory |
| Database Evidence | Not applicable to this item |
| Test Evidence | Not applicable to this item |
| Findings | No cache layer exists in Phase 1, so there is no cache key to leak across tenants. |
| Risk Analysis | Medium for the future. When a cache is introduced it must include the tenant in the key and must not cache authorization decisions across tenants. |
| Impact on Community Domain | Community must not introduce a cross-tenant cache. Any cache added later requires the tenant in the key, recorded as GAP-002. |
| Recommended Action | Record the constraint in the future cache design; no Phase 1 action. |
| ADR Required | No. Covered by ADR 0002 for isolation semantics. |
| Owning Module | Tenant |
| Acceptance Criteria | Any future cache key contains the tenant identifier and a negative test proves isolation. |

### AUD-TEN-09: File, search and event cross-tenant leakage

| Field | Value |
|---|---|
| Audit ID | AUD-TEN-09 |
| Target | Whether files, search or events can cross a tenant boundary |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | Events carry `tenant_id` in the envelope (`crates/contracts/src/events.rs:48-60`) and are stored in a tenant-scoped table; there is no search index and no file storage in Phase 1 |
| Database Evidence | `core.outbox_events.tenant_id NOT NULL` plus the tenant policy |
| Test Evidence | `crates/domain-events/tests/pbt.rs` four properties pass locally with 1,000 cases each, including envelope validation |
| Findings | Event envelopes are tenant-typed; file and search surfaces do not exist yet. |
| Risk Analysis | Low. Attachment storage is a Phase 2 M5 item and is recorded as GAP-016. |
| Impact on Community Domain | Community events inherit the tenant-typed envelope; Community attachments must be tenant-scoped in storage keys. |
| Recommended Action | Enforce tenant-prefixed storage keys in M5 (GAP-016). |
| ADR Required | No. Covered by ADR 0011 and ADR 0022. |
| Owning Module | Tenant |
| Acceptance Criteria | A delivered envelope always carries the producer tenant, and no consumer can read another tenant's rows. |

## Section 6.3 mandatory security scenarios

| # | Scenario | Result | Evidence |
|---|---|---|---|
| 1 | Tenant A queries Tenant B data | Rejected | `verify-rls.sql` printed `tenant B visibility checks passed for all 17 tables` and `ALL RLS CHECKS PASSED` (E1); HTTP negative test in `apps/server/tests/wave1_pr2_http.rs` (E1) |
| 2 | Modifying `tenant_id` in a request does not change trusted context | Rejected | `apps/server/src/middleware.rs:26-46` resolves the tenant only from the bearer session; no tenant header exists (E2); `wave1_pr2_http.rs` security negatives (E1) |
| 3 | Tenant A uses a Tenant B resource identifier | Rejected | Composite `(tenant_id, id)` foreign keys plus RLS plus the policy `WITH CHECK` clause; cross-tenant INSERT rejected with SQLSTATE `42501` by `verify-rls-mutation.sql` (E1) |
| 4 | Cross-tenant attachment access | Not Applicable | Phase 1 has no attachment table, storage adapter or upload route; the M5 storage pipeline and its tenant-prefixed keys are recorded as GAP-016 (E2) |
| 5 | Background task without tenant context | Rejected | `PgTenantTx::begin` requires a `TenantContext` and the dispatcher enumerates tenants explicitly (`crates/kernel/src/outbox/dispatcher.rs:210-274`); `compile_fail` doctests in `jixia-kernel-boundary` prove the typestate escape does not compile (E1) |
| 6 | Cache hit returns another tenant's data | Not Applicable | No cache client or Redis dependency exists in the workspace; the future constraint is recorded as GAP-002 (E2) |

Scenario count: six rows, matching contract section 6.3 exactly.

## Organization audit records

### AUD-ORG-01: Existence of the organization model

| Field | Value |
|---|---|
| Audit ID | AUD-ORG-01 |
| Target | Whether an organization entity exists |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `Organization` DTO in `crates/contracts/src/dto.rs`; `OrganizationStatus` state machine in `crates/contracts/src/state.rs:52-56` |
| Database Evidence | `core.organizations` (`migrations/0001_core_schema.sql:49-75`) with `organization_kind IN ('personal','standard')`, `owner_principal_id`, slug, status and `version` |
| Test Evidence | `crates/contracts/tests/pbt.rs` property `pbt_02_org_state_machine` passes locally with 1,000 cases; `apps/server/tests/wave1_http.rs` passes against PostgreSQL 19 in the local run |
| Findings | Organization is a real entity with a closed state machine and explicit kind discriminator. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community binds to a Space, and a Space belongs to an Organization, so the organizational owner of a Community is always provable. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0008. |
| Owning Module | Organization |
| Acceptance Criteria | An organization row cannot be persisted with an unknown kind or status. |

### AUD-ORG-02: Organization-to-tenant relationship

| Field | Value |
|---|---|
| Audit ID | AUD-ORG-02 |
| Target | Whether the organization belongs to exactly one tenant |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | Every organization reference is paired with `tenant_id`; no cross-tenant constructor exists |
| Database Evidence | `organization_id NOT NULL` with `FOREIGN KEY (tenant_id, organization_id) REFERENCES core.organizations (tenant_id, id)` in dependent tables; `UNIQUE (tenant_id, slug)` scopes slugs per tenant |
| Test Evidence | `verify-rls.sql` exercises the organization tables among the 17 tables and passes locally |
| Findings | An organization belongs to one tenant and slugs are tenant-scoped, so two tenants may reuse the same slug. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community slug uniqueness can be scoped per tenant, matching the M1-04 `UNIQUE (tenant_id, slug)` design. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0008 and ADR 0021. |
| Owning Module | Organization |
| Acceptance Criteria | No organization row exists without a matching tenant row. |

### AUD-ORG-03: Multiple organizations per tenant

| Field | Value |
|---|---|
| Audit ID | AUD-ORG-03 |
| Target | Whether a tenant may host several organizations |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | No uniqueness constraint limits organizations per tenant; only `(tenant_id, slug)` is unique, and the personal-organization index is partial on `organization_kind = 'personal'` |
| Database Evidence | Partial unique index `organizations_tenant_personal_owner_unique` (`migrations/0001_core_schema.sql:70-73`) allows at most one personal organization per principal while permitting unlimited standard organizations |
| Test Evidence | `apps/server/tests/wave1_http.rs` creates several organizations in one tenant and passes locally |
| Findings | The tenant-to-organization relation is one-to-many, with a deliberate one-personal-organization invariant. |
| Risk Analysis | Low. |
| Impact on Community Domain | A tenant can own several Communities across organizations, matching the milestone roadmap. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0008. |
| Owning Module | Organization |
| Acceptance Criteria | A second standard organization in the same tenant succeeds; a second personal organization for the same principal fails. |

### AUD-ORG-04: Organization ownership of multiple spaces and future Communities

| Field | Value |
|---|---|
| Audit ID | AUD-ORG-04 |
| Target | Whether one organization can own multiple collaboration containers |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `core.spaces.organization_id NOT NULL` with `UNIQUE (tenant_id, organization_id, slug)`, so an organization owns a set of spaces |
| Database Evidence | `core.spaces` (`migrations/0001_core_schema.sql:123-140`) |
| Test Evidence | `apps/server/tests/wave1_http.rs` creates multiple spaces per organization and passes locally |
| Findings | The Core relation already supports one organization to many spaces. Community maps one-to-one onto a space (ADR 0014), so one organization can own many Communities. |
| Risk Analysis | Low. |
| Impact on Community Domain | The target structure `Tenant -> Organization -> Community -> Space` of contract section 7.3 is realisable without a Core schema change. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0008 and ADR 0014. |
| Owning Module | Organization |
| Acceptance Criteria | Creating a second space under the same organization succeeds with a distinct slug. |

### AUD-ORG-05: Organization administrators

| Field | Value |
|---|---|
| Audit ID | AUD-ORG-05 |
| Target | Whether an organization has administrators |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `crates/kernel/src/pdp.rs:220-227` loads the organization role; `crates/domain-authz/src/structural.rs:154-164` maps organization managers to an explicit capability set |
| Database Evidence | `core.organization_memberships.member_role IN ('owner','admin','member')` (`migrations/0001_core_schema.sql:100-116`) |
| Test Evidence | `crates/domain-authz/tests/pbt.rs` property `pbt_wave2_structural_capability_scope_laws` passes locally with 1,000 cases |
| Findings | Organization administrator is a first-class role and contributes capabilities structurally rather than through a separate policy table. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community does not need its own organization administrator concept; it can rely on the Core role. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0003 and ADR 0008. |
| Owning Module | Organization |
| Acceptance Criteria | An organization `admin` membership yields the organization manager capability set for that organization scope. |

### AUD-ORG-06: Organization-level configuration

| Field | Value |
|---|---|
| Audit ID | AUD-ORG-06 |
| Target | Whether organizations carry configuration |
| Audit Status | Missing |
| Evidence Level | E2 |
| Code Evidence | No organization configuration table or column exists; the only configuration surfaces are tenant flags (`core.tenants.allow_self_registration`) and space configuration (`core.space_configurations` at `migrations/0001_core_schema.sql:196-210`) |
| Database Evidence | Absence confirmed by the frozen 17-table `core` schema |
| Test Evidence | Not applicable; no code path reads organization configuration |
| Findings | Organization-level settings are not implemented. Phase 1 needs no such surface and the M1 Community design places settings on Community, not on Organization. |
| Risk Analysis | Low. An organization settings store would duplicate the Community settings model for no current consumer. |
| Impact on Community Domain | None: Community settings live in `community.communities.settings` per ADR 0020. |
| Recommended Action | Do not add organization configuration in M2 unless a concrete consumer appears; record any future need as a new gap with an ADR. |
| ADR Required | No. ADR 0020 keeps settings bounded at Community level. |
| Owning Module | Organization |
| Acceptance Criteria | No Community capability depends on organization-level configuration. |

### AUD-ORG-07: Organization-level permissions

| Field | Value |
|---|---|
| Audit ID | AUD-ORG-07 |
| Target | Whether organization-scoped permissions are enforceable |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `ResourceScope::Organization` exists in the PDP request; explicit RBAC matches `scope_kind='organization'` rows (`crates/kernel/src/pdp.rs:250-290`); the 45-entry catalog includes `organization.profile.read` and `organization.lifecycle.manage` |
| Database Evidence | `core.roles` with `scope_kind = 'organization'`, `core.principal_role_assignments.organization_id`, and the scope CHECK constraint (`migrations/0001_core_schema.sql:283-287`) |
| Test Evidence | `crates/domain-authz/tests/pbt.rs` seven properties pass locally with 1,000 cases; `apps/server/tests/wave2_pr2_http.rs` passes against PostgreSQL 19 |
| Findings | Organization scope is a first-class authorization scope with role, permission and policy support. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community can base organization-wide moderation rights on Core organization scope rather than duplicating them. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0003 and ADR 0017. |
| Owning Module | Organization |
| Acceptance Criteria | An organization-scope assignment grants its capability only within that organization. |

### AUD-ORG-08: Organization lifecycle

| Field | Value |
|---|---|
| Audit ID | AUD-ORG-08 |
| Target | Whether organizations have an explicit lifecycle |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `OrganizationStatus` (`crates/contracts/src/state.rs:52-56`) with transitions `active -> suspended`, `suspended -> active`, `active -> archived`, `suspended -> archived` and terminal `archived` |
| Database Evidence | `core.organizations.status` CHECK plus `updated_at` and `version` |
| Test Evidence | `pbt_02_org_state_machine` passes locally with 1,000 cases; the HTTP integration test in `apps/server/tests/wave1_http.rs` passes locally |
| Findings | The lifecycle is closed, versioned and optimistic-lock protected. |
| Risk Analysis | Low. |
| Impact on Community Domain | A Community whose organization is archived can be denied through the existing organization status check without new Community state. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0008. |
| Owning Module | Organization |
| Acceptance Criteria | An illegal transition returns `409 INVALID_STATE_TRANSITION` and does not modify `version`. |

## Module conclusion

Module status: module 4 `Verified`, module 5 `Implemented`.

Module 4 is `Verified`: all four executable section 6.3 scenarios are rejected
with real evidence and the two remaining scenarios are honestly `Not Applicable`
because attachments and caching do not exist in Phase 1. Module 5 is
`Implemented`: every capability Community needs is verified, and the only
`Missing` item is organization-level configuration (AUD-ORG-06), which has no
consumer and no Phase 2 dependency. Neither module contributes a P0 finding.

## References

- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md)
- [Identity and principal audit](M1-01-identity-and-principal-audit.md)
- [Resource and space audit](M1-01-resource-and-space-audit.md)
- [Integration gap analysis](../gap-analysis/M1-01-integration-gap-analysis.md)
- [Remediation plan](../gap-analysis/M1-01-remediation-plan.md)
- ADR 0002, ADR 0003, ADR 0007, ADR 0008, ADR 0010, ADR 0014, ADR 0017, ADR 0020, ADR 0021
