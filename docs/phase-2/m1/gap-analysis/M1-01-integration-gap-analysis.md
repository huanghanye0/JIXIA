# M1-01 Integration Gap Analysis

## Scope

This document converts the `JIXIA-M1-01` audit findings into traceable gap
records. It covers the twelve module areas of contract section 17.5
(`GAP-001` through `GAP-012`) and five additional areas required by the audit
(`GAP-013` through `GAP-017`: Configuration, Plugin Foundation, Agent
Foundation, Attachments, and documentation plus guardrail maintenance).

Baseline: `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`.

Every gap uses the thirteen-field card of contract section 17.4. Status values
are limited to `Pending`, `In Progress` and `Resolved`. Priority values are
`P0`, `P1` and `P2` as defined by contract section 17.3.

**Priority statement.** Phase 1 Core has zero P0 security or tenant-isolation
vulnerabilities; the audit found none, and the local PostgreSQL 19 RLS and
mutation gates plus the HTTP security negatives all pass. The three gaps marked
`P0 (M2 entry gate)` are not Phase 1 defects. They are prerequisites that must
land before Community coding starts, because Community code cannot be written
correctly without them. This distinction is deliberate and must not be
collapsed into a claim of Phase 1 P0 vulnerabilities.

## Gap summary

| Gap ID | Module | Problem | Priority | Status | Mapped G | Mapped M2-00 |
|---|---|---|---|---|---|---|
| GAP-001 | Identity | No gap found; the principal model already satisfies Community requirements | None | Resolved | - | - |
| GAP-002 | Tenant | No Phase 1 gap; the cache and attachment tenant dimensions are future-milestone constraints | None | Resolved | - | - |
| GAP-003 | Organization | No gap found; organization configuration is deliberately absent | None | Resolved | - | - |
| GAP-004 | Space / Resource | Core services own their transactions and expose no shared-transaction helpers; no cross-organization Space binding proof exists | P0 (M2 entry gate) | Pending | G-04, G-07 | P1 |
| GAP-005 | Membership | `jixia_app` cannot delete `core.principal_role_assignments`, and the Space-scope RBAC lookup does not require an active membership | P0 (M2 entry gate) | Pending | G-03 | P4 |
| GAP-006 | Authorization | The 25 Community capabilities are not registered in the capability catalog | P1 | Pending | G-01 | P4 |
| GAP-007 | Event System | Closed `EntityType`, `EventOperation`, `AnyEntityId` and `CursorEntity` reject Community entities and events | P0 (M2 entry gate) | Pending | G-02 | P2 |
| GAP-008 | Outbox | `correlation_id` is generated at write points instead of being request-scoped | P1 | Pending | G-09 | P3 |
| GAP-009 | Audit Log | The audit projection returns `null` `resource_id` for non-`resource` kinds | P2 | Pending | G-08 | - |
| GAP-010 | Database | The explicit migration registry requires manual registration of the future `0006_community_schema.sql` | P2 | Pending | - | - |
| GAP-011 | API Contracts | Nine of the ten logical gateways exist as concrete functions rather than published port traits; the response envelope contract is resolved | P1 | Pending | G-05 | P1 |
| GAP-012 | Testing | The negative guardrail suite copies the full repository once per case and is slow | P2 | Pending | - | - |
| GAP-013 | Configuration | No gap found; configuration is typed, bounded and secret-safe | None | Resolved | - | - |
| GAP-014 | Plugin Foundation | Intentionally deferred by ADR 0024; zero plugin code | P2 | Resolved | - | - |
| GAP-015 | Agent Foundation | `AgentRun` contract exists but there is no persistence table and no runtime | P2 | Pending | - | - |
| GAP-016 | Attachments | No attachment storage, permission integration or tenant-prefixed key policy exists | P2 | Pending | - | - |
| GAP-017 | Documentation and guardrails | Repository language and documentation guardrails must be extended for each new milestone | P2 | Resolved | G-06, G-10 | - |

Counts: 17 gap records, 10 mapped `G` identifiers, 4 mapped `M2-00` groups.
Priority distribution: 3 P0 entry gates, 3 P1, 7 P2, and 4 with no priority
because those areas were resolved with no action. Status distribution: 11
`Pending` and 6 `Resolved`.

## Gap records

### GAP-001: Identity and principal model

| Field | Value |
|---|---|
| Gap ID | GAP-001 |
| Title | No identity gap found for Community integration |
| Related Module | Identity / Principal |
| Related Requirement | `JIXIA-M1-01` section 5.6 acceptance criteria |
| Current Status | Implemented and verified; no change required |
| Evidence | Source: `crates/contracts/src/id.rs:98-112,220-262`, `crates/domain-identity/src/session.rs:31-90`, `crates/kernel/src/auth/mod.rs:36-41`. Database: `core.principals`, `core.principal_credentials`, `runtime.auth_sessions`. Tests: `pbt_01_prefixed_ids_roundtrip`, `pbt_02_principal_state_machine`, `pbt_02_credential_state_machine`, `crates/kernel/tests/auth_and_bootstrap.rs` |
| Expected Behavior | One typed principal model covers human, agent and service actors, separates credentials from identity and exposes a stable identifier |
| Actual Behavior | Exactly that behaviour; no `User` or `UserId` type exists |
| Impact | Community can use `PrincipalId` as the only actor type |
| Risk | None identified |
| Priority | None |
| Recommended Solution | No change. Keep the model frozen during M2 |
| Required ADR | No. ADR 0007 and ADR 0016 already decide it |
| Acceptance Criteria | The audited properties remain green and `PrincipalKind` keeps exactly three variants |
| Status | Resolved |

### GAP-002: Tenant isolation and future tenant-scoped surfaces

| Field | Value |
|---|---|
| Gap ID | GAP-002 |
| Title | No Phase 1 tenant gap; cache and attachment isolation are future constraints |
| Related Module | Tenant |
| Related Requirement | `JIXIA-M1-01` section 6.5 acceptance criteria |
| Current Status | Verified for every executed scenario; two scenarios are `Not Applicable` because the feature does not exist |
| Evidence | Source: `crates/kernel-boundary/src/lib.rs:80-100`, `crates/kernel/src/tenant_tx.rs:108-127`, `apps/server/src/middleware.rs:26-46`, `crates/kernel/src/outbox/dispatcher.rs:210-274`. Database: `FORCE ROW LEVEL SECURITY` and `tenant_isolation` on all 17 `core` tables and 5 `runtime` tables. Tests: `verify-rls.sql` (`ALL RLS CHECKS PASSED`), `verify-rls-mutation.sql` (`ALL RLS MUTATION GATE CHECKS PASSED`), `wave1_pr2_http.rs` security negatives |
| Expected Behavior | Tenant identity comes from the session, every query is tenant-scoped and cross-tenant access is impossible |
| Actual Behavior | Achieved with three independent layers; the sixth section 6.3 scenario (cache) and the fourth (attachments) have no implementation to isolate yet |
| Impact | Community can rely on the same three layers |
| Risk | Low. A future cache or attachment store that omits the tenant would introduce a real leak; that risk is owned by GAP-016 and by the M5 milestone |
| Priority | None for Phase 1 |
| Recommended Solution | No Core change. When a cache is introduced, key it by tenant; when attachments land, prefix storage keys with the tenant (GAP-016) |
| Required ADR | No. ADR 0002 and ADR 0021 own the isolation decision |
| Acceptance Criteria | The RLS checks and mutation gate stay green, and any new tenant-scoped store has a negative cross-tenant test |
| Status | Resolved |

### GAP-003: Organization model

| Field | Value |
|---|---|
| Gap ID | GAP-003 |
| Title | No organization gap found; organization configuration is deliberately absent |
| Related Module | Organization |
| Related Requirement | `JIXIA-M1-01` section 7.4 acceptance criteria |
| Current Status | Verified for every required relationship |
| Evidence | Source: `crates/contracts/src/state.rs:52-56`, `crates/kernel/src/pdp.rs:220-227`, `crates/domain-authz/src/structural.rs:154-164`. Database: `core.organizations`, `core.organization_memberships`, `core.spaces`. Tests: `pbt_02_org_state_machine`, `wave1_http.rs` |
| Expected Behavior | Organization belongs to one tenant, a tenant may hold several, an organization may own several Spaces, and organization permissions are enforceable |
| Actual Behavior | All four hold; organization-level configuration does not exist and has no consumer |
| Impact | Community binds to a Space, so its organizational owner is always provable |
| Risk | Low. Adding an organization configuration surface without a consumer would duplicate the Community settings model |
| Priority | None |
| Recommended Solution | Do not add organization configuration in M2 |
| Required ADR | No. ADR 0008 and ADR 0020 own this area |
| Acceptance Criteria | The organization state machine and organization-scope capability rules stay green |
| Status | Resolved |

### GAP-004: Shared-transaction Core services and Space binding proof

| Field | Value |
|---|---|
| Gap ID | GAP-004 |
| Title | Core services cannot participate in a caller-owned transaction and the cross-organization Space binding has no foreign-key proof |
| Related Module | Space / Resource |
| Related Requirement | `JIXIA-M1-01` section 8.5 and section 15.4; `M1-05` P1 helper contracts |
| Current Status | Missing capability, design already recorded in `M1-05` |
| Evidence | Source: `crates/kernel/src/tenant_tx.rs:140` (`pub(crate) fn executor`), `crates/kernel/src/space_service.rs:360-400`, `crates/kernel/src/resource_service.rs:279-330`, `crates/kernel/src/membership_service.rs:956,1104`. Database: `core.spaces` has `UNIQUE (tenant_id, id)` and `UNIQUE (tenant_id, organization_id, slug)` but no `UNIQUE (tenant_id, organization_id, id)`. Tests: Phase 1 Space and Resource tests pass, but no test can compose a Core write with a foreign write |
| Expected Behavior | A Community orchestrator can call `space_service`, `resource_service`, `membership_service` and `rbac_service` helpers that accept `&mut PgTenantTx<'_>`, so Community rows, Space rows, Resource rows, audit rows and outbox events commit or roll back together |
| Actual Behavior | Each public Core function opens its own transaction; `executor` is crate-private; cross-organization Space binding relies on a future trigger rather than a key |
| Impact | Community creation, archiving and owner transfer cannot be atomic without duplicating Core logic or accepting partial writes |
| Risk | Medium. A partial commit would leave a Space without its Community row or an orphaned role assignment. The risk is contained in M2 because no Community writer exists yet |
| Priority | P0 (M2 entry gate) |
| Recommended Solution | Extract the `*_in_tx` helpers exactly as `M1-05` P1 specifies: each helper validates, writes its own rows and writes exactly one allow audit/outbox pair using `WriteAttribution`; helpers never write idempotency records, because idempotent persistence belongs to the public Core service or the Community orchestrator. Public functions delegate to the helpers so Phase 1 behaviour is unchanged. Keep `executor` crate-private and keep `deny.toml` wrappers unchanged. Add the `community.communities` binding trigger for the cross-organization case |
| Required ADR | No. ADR 0014, ADR 0021 and ADR 0023 already decide the boundary and the transaction model |
| Acceptance Criteria | Existing Phase 1 tests stay green; each helper has a test that proves one transaction commits or rolls back both the Core rows and the paired audit and outbox rows; `PgTenantTx::executor` is still crate-private |
| Status | Pending |

### GAP-005: Role assignment revocation and active-membership RBAC

| Field | Value |
|---|---|
| Gap ID | GAP-005 |
| Title | The application role cannot delete role assignments and Space-scope RBAC does not require an active membership |
| Related Module | Membership |
| Related Requirement | `JIXIA-M1-01` section 9.4 and section 9.5; `M1-05` P4 |
| Current Status | Missing capability in the grant list and in the PDP query |
| Evidence | Source: `migrations/0001_core_schema.sql:437-458` (grant list grants `DELETE` only on `core.role_permissions`), `crates/kernel/src/pdp.rs:250-290` (RBAC join without `core.space_memberships`). Database: `core.principal_role_assignments` has `UPDATE` but no `DELETE` grant for `jixia_app`. Tests: no Phase 1 test exercises role revocation because no such path exists |
| Expected Behavior | Removing a member or demoting an owner deletes the assignment, and a Space-scope assignment grants nothing unless the membership row is `active` |
| Actual Behavior | The assignment delete would fail with SQLSTATE `42501`, and a `left` or `revoked` member would keep role-derived capabilities once role management exists |
| Impact | Community member removal and owner-transfer demotion cannot be implemented correctly |
| Risk | Medium for Phase 2. In Phase 1 the risk is latent because no revocation path exists; it must be fixed before one is added |
| Priority | P0 (M2 entry gate) |
| Recommended Solution | Add the additive migration grant `GRANT DELETE ON core.principal_role_assignments TO jixia_app;`, assert it in `verify-rls.sql`, and add the active-membership join to the Space-scope explicit RBAC query. Cover both with negative tests |
| Required ADR | No. ADR 0003, ADR 0015 and ADR 0017 own this area |
| Acceptance Criteria | Deleting an assignment as `jixia_app` succeeds; a principal whose membership is `left` or `revoked` resolves zero Space-scope role capabilities; the RLS grant assertions include the new grant |
| Status | Pending |

### GAP-006: Community capability registration

| Field | Value |
|---|---|
| Gap ID | GAP-006 |
| Title | The 25 Community capabilities are not registered in the Core capability catalog |
| Related Module | Authorization |
| Related Requirement | `JIXIA-M1-01` section 10.4 and section 10.7; `M1-06` capability catalog |
| Current Status | Missing registration; the capability form itself is already valid |
| Evidence | Source: `crates/domain-authz/src/catalog.rs:56-280` holds exactly 45 built-in capabilities and zero `community.*` entries; `crates/contracts/src/primitives.rs:73-82` accepts three-segment identifiers, so registration is a data change rather than a format change. Database: `core.permissions.capability_id` CHECK accepts three segments. Tests: `pbt_wave2_capability_catalog_and_structural_baseline` pins the current catalog |
| Expected Behavior | The 25 three-segment Community capabilities exist in `CAPABILITY_CATALOG` with risk levels and denied audit actions, are bound to the four Community roles, and `community.profile.read` participates in the public-Space structural read set |
| Actual Behavior | Every Community authorization would return `Deny(CapabilityNotGranted)` because the capability is unknown |
| Impact | No Community capability can be authorized until registration lands |
| Risk | Low for security, high for delivery: the first Community endpoint cannot ship without it |
| Priority | P1 |
| Recommended Solution | Register the 25 specifications, add `community.profile.read` to the structural public read set, scope `community.notification.read` to the recipient, and bind the capabilities to the four roles in the same transaction that creates them |
| Required ADR | No. ADR 0017 and the M1-06 catalog decide it |
| Acceptance Criteria | `builtin_capability` resolves all 25; a role-permission matrix test proves each capability is reachable through its role; `POST /authz/check` returns `Allow` for an authorized member and `Deny` for a non-member |
| Status | Pending |

### GAP-007: Community event, identifier and cursor extensions

| Field | Value |
|---|---|
| Gap ID | GAP-007 |
| Title | Closed event, identifier and cursor enums reject Community values |
| Related Module | Event System |
| Related Requirement | `JIXIA-M1-01` section 11.5; `M1-05` P2; `M1-07` event catalog |
| Current Status | Missing extension |
| Evidence | Source: `crates/contracts/src/events.rs:11-37` (15 `EntityType` variants, 5 `EventOperation` variants), `crates/contracts/src/id.rs:322-329` (`AnyEntityId` accepts the 19 existing prefixes). Database: `core.outbox_events.event_type` accepts any two-segment snake_case string. Tests: `pbt_05_event_envelope_hop_limit` and the four domain-events properties |
| Expected Behavior | 11 Community identifiers, 11 `EntityType` variants, 4 additional `EventOperation` variants and 11 `CursorEntity` tags are accepted, with two-segment snake_case event types preserved |
| Actual Behavior | A Community envelope would fail deserialization, so the dispatcher would dead-letter it |
| Impact | No Community event can be emitted or consumed; Community list pagination cannot mint a cursor |
| Risk | Medium. Shipping a Community producer before this change would create dead letters in production |
| Priority | P0 (M2 entry gate) |
| Recommended Solution | Extend `id.rs`, `EntityType`, `EventOperation`, `AnyEntityId` and `CursorEntity` in one change and update JSON Schema, fixtures, generated Zod and OpenAPI counts in the same change; require zero-drift differential |
| Required ADR | No. ADR 0007 and ADR 0022 own this area |
| Acceptance Criteria | All 15 Community event types round-trip through `EventEnvelope`; all 11 identifiers parse; the three-way differential stays at zero drift |
| Status | Pending |

### GAP-008: Request-scoped correlation identifier

| Field | Value |
|---|---|
| Gap ID | GAP-008 |
| Title | One request does not share one correlation identifier across the response, audit and outbox |
| Related Module | Outbox |
| Related Requirement | `JIXIA-M1-01` section 11.2 (trace identifier), section 12.4 (reliability); `M1-05` P3 |
| Current Status | Missing propagation |
| Evidence | Source: `crates/kernel/src/outbox/repository.rs:76` generates the correlation value at the write point; `apps/server/src/problem.rs:171` sets `trace_id: None`; `crates/kernel/src/auth/mod.rs:36-41` has no correlation field. Database: `core.audit_logs.correlation_id` and `core.outbox_events.correlation_id` exist but are per-write. Tests: no test joins a response to its audit and outbox rows |
| Expected Behavior | One UUIDv7 correlation identifier is generated per request in middleware, stored on the session, returned in `Problem.trace_id`, and written to the audit and outbox rows of allow, deny and approval paths |
| Actual Behavior | Each write point mints its own correlation value and the HTTP response carries none |
| Impact | Incident forensics cannot join a failed request to its audit and event rows |
| Risk | Medium. This is an observability defect, not an isolation defect; it does not create a cross-tenant path |
| Priority | P1 |
| Recommended Solution | Add `correlation_id` to `AuthenticatedSession`, populate `Problem.trace_id`, thread the value through `record_allowed_write_attributed_with_correlation` and the governance audit sinks, and assert one identifier per request across success, deny and approval paths |
| Required ADR | No. ADR 0005 and ADR 0011 own this area |
| Acceptance Criteria | A single request yields one correlation identifier in the response, the audit rows and the outbox events; two concurrent requests never share one |
| Status | Pending |

### GAP-009: Audit projection for non-resource kinds

| Field | Value |
|---|---|
| Gap ID | GAP-009 |
| Title | The audit projection returns `null` resource identifiers for non-`resource` kinds |
| Related Module | Audit Log |
| Related Requirement | `JIXIA-M1-01` section 13.4; `M1-01` G-08 |
| Current Status | Documented limitation |
| Evidence | Source: `crates/domain-audit/src/lib.rs:100-117` (`project_resource_id` returns `None` unless `resource_kind == "resource"`); `crates/kernel/src/audit_service.rs:25-62` selects the raw identifier. Database: `core.audit_logs` has no `metadata` column. Tests: `pbt_wave2_audit_resource_id_projection_invariants` pins the behaviour |
| Expected Behavior | A caller reading `GET /api/v1/audit-logs` can recover the identifier of the audited entity for every kind |
| Actual Behavior | The identifier is stored but not projected for kinds other than `resource` |
| Impact | Community audit views must read typed identifiers from Community read models instead of the Core projection |
| Risk | Low. No data is lost and no isolation boundary is affected |
| Priority | P2 |
| Recommended Solution | Keep the frozen Core projection; document the limit and read typed identifiers from Community read models. A typed projection may be added in a later milestone with a contract change |
| Required ADR | No. ADR 0009 and ADR 0012 own this area |
| Acceptance Criteria | A Community audit read resolves the typed identifier without changing the frozen `core.audit_logs` shape |
| Status | Pending |

### GAP-010: Migration registration for the Community schema

| Field | Value |
|---|---|
| Gap ID | GAP-010 |
| Title | The explicit migration registry requires manual registration of `0006_community_schema.sql` |
| Related Module | Database |
| Related Requirement | `JIXIA-M1-01` section 14.2 (versioned migration) |
| Current Status | Known mechanism, no change yet |
| Evidence | Source: `crates/kernel/src/migrations.rs:11-16` lists five `include_str!` constants and `:19-56` builds the ordered vector. Database: five migrations applied, `MIGRATION_BASELINE_DIFF_ZERO entries=574`. Tests: `crates/kernel/tests/migrations.rs` cold start, restart and differential |
| Expected Behavior | A new migration is applied on cold start and on upgrade, and the baseline differential reflects exactly its entries |
| Actual Behavior | There is no directory auto-discovery, so a new file would be silently ignored unless registered |
| Impact | A Community schema could ship without ever being applied in production |
| Risk | Medium if forgotten. The failure is loud in tests only if the differential is extended in the same change |
| Priority | P2 |
| Recommended Solution | Register the migration in the same pull request, extend the RLS and mutation scripts to the `community` schema, and extend the baseline differential |
| Required ADR | No. ADR 0005 and ADR 0018 own this area |
| Acceptance Criteria | A fresh database reaches migration six and the differential reports the Community entries |
| Status | Pending |

### GAP-011: Published Core gateways as port traits

| Field | Value |
|---|---|
| Gap ID | GAP-011 |
| Title | Core exposes behaviour through concrete functions rather than published port traits |
| Related Module | API Contracts |
| Related Requirement | `JIXIA-M1-01` section 15.2, section 15.4 and section 15.5 |
| Current Status | Open for the interface shape; the envelope contract question is resolved in `M1-08`; the trait implementation is part of the M2 entry gate |
| Evidence | Source: ten logical gateways, one available as a reusable type (`crates/kernel-boundary/src/lib.rs:80-100`) and nine as concrete functions (`crates/kernel/src/{identity_service,space_service,resource_service,membership_service,pdp,audit}.rs` and `crates/kernel/src/outbox/`). Database: not applicable. Tests: behavioural coverage exists; no trait contract test exists |
| Expected Behavior | A consuming bounded context compiles against eight port traits plus the tenant context provider, with error types and transaction rules fixed by the trait |
| Actual Behavior | A consumer binds to concrete kernel functions |
| Impact | The integration surface is wider than necessary and cannot be frozen independently of kernel internals |
| Risk | Low for correctness, medium for maintainability |
| Priority | P1 |
| Recommended Solution | Publish the eight `M1-05` port traits together with the GAP-004 helpers and add one contract test per trait; those eight traits cover the nine gateways that are still concrete functions, because `EventPublisher` and `OutboxGateway` share one trait. The response envelope, error codes, pagination and idempotency shape are already resolved by `M1-08`; only the trait surface remains |
| Required ADR | No. ADR 0006, ADR 0017 and ADR 0023 own this area |
| Acceptance Criteria | Every trait has a kernel implementation and a contract test; no consuming crate references a concrete service function directly |
| Status | Pending |

This record is pending for the interface shape; the contract question that `G-05` raised is resolved: the
error envelope, code set, pagination and idempotency shape. The remaining
implementation work is owned by GAP-004 so that a single record owns the
transaction helper change.

### GAP-012: Guardrail suite runtime

| Field | Value |
|---|---|
| Gap ID | GAP-012 |
| Title | The negative guardrail suite copies the full repository once per case |
| Related Module | Testing |
| Related Requirement | `JIXIA-M1-01` section 16.4 (repeatable results) |
| Current Status | Correct but slow |
| Evidence | Source: `scripts/test_verify_contracts.py:50-57` (`copy_snapshot` uses `shutil.copytree` with an ignore list). Database: not applicable. Tests: the suite exits 0; the measured wall time is 362 s to 386 s per full run (`cases=193`), recorded in the [verification matrix](../M1-01-core-implementation-audit.md#verification-matrix) |
| Expected Behavior | The same negative coverage completes quickly enough to run on every edit |
| Actual Behavior | Each case pays a full repository copy, so wall time grows linearly with the case count |
| Impact | Slower feedback during M2; no coverage loss |
| Risk | Low. The suite is not skipped and no assertion is weakened |
| Priority | P2 |
| Recommended Solution | Replace the per-case full copy with a cheaper isolation strategy, such as a single template copy plus per-case overlay or hard links, without removing or merging a single case. This audit does not implement it |
| Required ADR | No |
| Acceptance Criteria | Case count is unchanged or higher, every case still fails for its own reason, and wall time drops measurably |
| Status | Pending |

### GAP-013: Configuration surface

| Field | Value |
|---|---|
| Gap ID | GAP-013 |
| Title | No configuration gap found |
| Related Module | Configuration |
| Related Requirement | `JIXIA-M1-01` audit scope module 15 |
| Current Status | Verified |
| Evidence | Source: `apps/server/src/config.rs:17-156,215-238`, `apps/server/src/bootstrap_env.rs:8-87`. Database: `core.tenants.allow_self_registration`, `core.space_configurations`. Tests: `apps/server/tests/bootstrap_env.rs` six tests, `secret_logging.rs`, canary tests |
| Expected Behavior | Configuration is typed, bounded, secret-safe and fail-fast |
| Actual Behavior | Exactly that behaviour |
| Impact | Community inherits a safe configuration mechanism |
| Risk | None identified |
| Priority | None |
| Recommended Solution | No change |
| Required ADR | No. ADR 0010 owns this area |
| Acceptance Criteria | The bootstrap and secret tests stay green |
| Status | Resolved |

### GAP-014: Plugin foundation deferral

| Field | Value |
|---|---|
| Gap ID | GAP-014 |
| Title | Plugin foundation is intentionally deferred |
| Related Module | Plugin Foundation |
| Related Requirement | `JIXIA-M1-01` audit scope module 16 |
| Current Status | Deferred by decision |
| Evidence | Source: zero `plugin` matches in `crates/` and `apps/`; the only `manifest` matches are the audit archive manifest. Database: no plugin object. Tests: not applicable |
| Expected Behavior | No plugin surface exists during Community M1 |
| Actual Behavior | Exactly that |
| Impact | Community must not build plugin logic |
| Risk | Low. A future plugin runtime will need a new ADR that supersedes ADR 0024 |
| Priority | P2 |
| Recommended Solution | Do nothing until a plugin milestone is approved |
| Required ADR | No. ADR 0024 decides the deferral |
| Acceptance Criteria | No plugin code, table or route is added before the superseding ADR |
| Status | Resolved |

### GAP-015: Agent run persistence and runtime

| Field | Value |
|---|---|
| Gap ID | GAP-015 |
| Title | The agent run contract exists but no persistence table or runtime does |
| Related Module | Agent Foundation |
| Related Requirement | `JIXIA-M1-01` audit scope module 17 |
| Current Status | Contract complete, runtime missing |
| Evidence | Source: `crates/contracts/src/dto.rs:815-825`, `crates/contracts/src/state.rs:114-140`, `crates/contracts/src/id.rs:220`, `crates/domain-authz/src/pdp.rs:64-76`. Database: no `agent_runs` table in any migration. Tests: `pbt_02_agent_run_state_machine` at 1,000 cases |
| Expected Behavior | A run is persisted, transitioned under authorization and audited |
| Actual Behavior | Only the pure contract and state machine exist |
| Impact | Agent participation in Community cannot persist a run |
| Risk | Low for M2. The risk is a premature runtime build without a moderation boundary |
| Priority | P2 |
| Recommended Solution | Schedule with milestone M6; add the table and the runtime boundary together with an ADR if the boundary changes |
| Required ADR | Yes when the runtime boundary is decided |
| Acceptance Criteria | A run survives a restart and every transition is audited |
| Status | Pending |

### GAP-016: Attachment storage and permission integration

| Field | Value |
|---|---|
| Gap ID | GAP-016 |
| Title | No attachment storage, permission integration or tenant-prefixed key policy exists |
| Related Module | Space / Resource and Tenant |
| Related Requirement | `JIXIA-M1-01` section 6.3 scenario 4; milestone M5 |
| Current Status | Missing capability, scheduled |
| Evidence | Source: no storage adapter, no upload route and no attachment table. Database: no attachment table in the frozen 17-table schema. Tests: none; the fourth section 6.3 scenario is `Not Applicable` |
| Expected Behavior | Attachment bytes are stored under a tenant-and-owner-scoped key, metadata is tenant-scoped, and access is authorized before a signed URL is issued |
| Actual Behavior | No attachment surface exists |
| Impact | Community attachment features cannot start before M5 |
| Risk | Medium at M5. An unscoped storage key would be a real cross-tenant leak |
| Priority | P2 |
| Recommended Solution | Design the storage adapter and the key policy with an ADR, add a tenant-prefixed key rule, and cover it with a cross-tenant negative test |
| Required ADR | Yes, for the storage adapter and key policy |
| Acceptance Criteria | A tenant-A principal cannot obtain a tenant-B object, proven by a negative test |
| Status | Pending |

### GAP-017: Documentation and guardrail maintenance

| Field | Value |
|---|---|
| Gap ID | GAP-017 |
| Title | Documentation and guardrails must be extended for each milestone |
| Related Module | Documentation and cross-cutting tooling |
| Related Requirement | `JIXIA-M1-01` section 20 and section 21 |
| Current Status | Extended in this change set |
| Evidence | Source: `scripts/verify_contracts.py` and `scripts/test_verify_contracts.py` now cover the 12 new M1-01 documents and the final-report reachability rule. Database: not applicable. Tests: the guardrail suite exits 0 and the negative suite rejects every removed link |
| Expected Behavior | Every new Phase 2 document is reachable from the M1 index, linked from the final report and protected by a negative case |
| Actual Behavior | Achieved for the 24 M1 documents in scope |
| Impact | Documentation drift becomes a build failure instead of a review finding |
| Risk | Low. The guardrails are additive; no Phase 1 lock was removed |
| Priority | P2 |
| Recommended Solution | Extend the same pattern in each milestone: add the document paths, the index links and one negative case per document |
| Required ADR | No. ADR 0005 and ADR 0012 own contract and audit retention tooling |
| Acceptance Criteria | Removing any covered document or its link fails the guardrail suite |
| Status | Resolved |

## Traceability

### Existing `G-01` to `G-10` mapping

| G ID | Phase 1 conflict | Gap record | Effect |
|---|---|---|---|
| G-01 | Three-segment capability form versus two-segment draft actions | GAP-006 | The form is already valid; registration remains |
| G-02 | Two-segment snake_case event type and strict payload versus PascalCase rich events | GAP-007 | The enum extensions remain |
| G-03 | No role column on membership and no assignment delete grant | GAP-005 | Grant and PDP join remain |
| G-04 | SQLx wrapper lock and crate-private transaction executor | GAP-004 | Helper extraction remains |
| G-05 | Error envelope, code set, pagination and idempotency shape | GAP-011 | Resolved by the M1-08 contract |
| G-06 | Language, ADR numbering and template | GAP-017 | Closed and now guardrail-enforced |
| G-07 | No Space discriminator column | GAP-004 | Binding through `space_id` and a trigger |
| G-08 | No audit metadata and a narrow resource projection | GAP-009 | Documented limitation, deferred |
| G-09 | Correlation generated at write points and a null `trace_id` | GAP-008 | Propagation remains |
| G-10 | Future M2 changes to frozen counts | GAP-017 | Guardrail update discipline |

Every `G` identifier maps to exactly one gap record: G-04 and G-07 both map to
GAP-004, G-06 and G-10 both map to GAP-017, and the remaining six map one to one.

### `M2-00` prerequisite mapping

| M2-00 group | Scope | Gap records | Entry condition |
|---|---|---|---|
| P1 | Shared-transaction Core helpers and the published gateway traits | GAP-004, GAP-011 | Merged and green before any Community writer |
| P2 | Identifier, event, cursor and operation extensions | GAP-007 | Merged before any Community event is emitted |
| P3 | Request-scoped correlation identifier | GAP-008 | Merged before Community endpoints are exposed |
| P4 | Role assignment delete grant, active-membership RBAC, capability registration | GAP-005, GAP-006 | Merged before Community membership management and capability checks |

### Reverse mapping from gap records

| Gap record | Mapped G | Mapped M2-00 | Blocks M2 coding |
|---|---|---|---|
| GAP-001 | - | - | No |
| GAP-002 | - | - | No |
| GAP-003 | - | - | No |
| GAP-004 | G-04, G-07 | P1 | Yes |
| GAP-005 | G-03 | P4 | Yes |
| GAP-006 | G-01 | P4 | Yes, for capability checks |
| GAP-007 | G-02 | P2 | Yes |
| GAP-008 | G-09 | P3 | Yes, for endpoint tracing |
| GAP-009 | G-08 | - | No |
| GAP-010 | - | - | No, until the schema milestone |
| GAP-011 | G-05 | P1 | Yes, shared with GAP-004 |
| GAP-012 | - | - | No |
| GAP-013 | - | - | No |
| GAP-014 | - | - | No |
| GAP-015 | - | - | No, milestone M6 |
| GAP-016 | - | - | No, milestone M5 |
| GAP-017 | G-06, G-10 | - | No |

## Conclusion

The audit found no P0 security or tenant-isolation defect in Phase 1. Three
records gate the start of Community coding (GAP-004, GAP-005, GAP-007). Three
are P1 required improvements (GAP-006, GAP-008, GAP-011); GAP-011 rides in the
same pull request as GAP-004 under M2-00 P1, so it does not add a gate of its
own. Five P2 records remain pending (GAP-009, GAP-010, GAP-012, GAP-015,
GAP-016) and two P2 records are resolved by decision (GAP-014, GAP-017). Four
records are resolved with no action (GAP-001, GAP-002, GAP-003, GAP-013). The
remediation order is specified in the
[remediation plan](M1-01-remediation-plan.md).

## References

- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md)
- [Remediation plan](M1-01-remediation-plan.md)
- [Project structure and domain audit](../audits/M1-01-project-structure-and-domain-audit.md)
- [Identity and principal audit](../audits/M1-01-identity-and-principal-audit.md)
- [Tenant and organization audit](../audits/M1-01-tenant-and-organization-audit.md)
- [Space and resource audit](../audits/M1-01-resource-and-space-audit.md)
- [Membership audit](../audits/M1-01-membership-audit.md)
- [Authorization audit](../audits/M1-01-authorization-audit.md)
- [Event, outbox and audit log audit](../audits/M1-01-event-outbox-and-audit-log-audit.md)
- [Database audit](../audits/M1-01-database-audit.md)
- [API contract and testing audit](../audits/M1-01-api-contract-and-testing-audit.md)
- [Configuration, plugin and agent audit](../audits/M1-01-config-plugin-and-agent-audit.md)
- [M1-05 Core Integration Contracts](../M1-05-core-integration-contracts.md#m2-00-core-prerequisites-interfaces)
- [M1-10 Architecture Review](../M1-10-architecture-review.md#gap-closure-ledger)
