# M1-01 Audit Volume: API Contracts and Testing

## Scope

This volume covers audit module 13 (API Contracts, priority P0) and audit module
14 (Testing, priority P0) of `JIXIA-M1-01` section 2.2. It contains sixteen
structured audit records, the mandatory ten-row logical gateway table of
contract section 15.2, the seven test-category table of section 16.2, and the
mandatory eight-row security scenario table of section 16.3.

## Baseline and evidence conventions

- Baseline commit: `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`.
- CI evidence: GitHub Actions run `51524492700` on that SHA, five of five jobs
  `success`, including `OpenAPI 3.1, TypeScript/Zod Codegen and Three-Way
  Differential Gate` and `Phase 1 Runtime Integration, Concurrency RLS and Live
  Contract Differential`.
- Local execution evidence: the workspace suite ran against a throwaway
  `postgres:19-alpine3.25` container with real database credentials, producing
  52 test targets, 211 passing tests, 0 failures and 49 property tests at 1,000
  cases each with seed `0x004a_4958_4941`. No test skipped for missing
  configuration in that run.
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

## API contract audit records

### AUD-AP-01: OpenAPI contract-first parity

| Field | Value |
|---|---|
| Audit ID | AUD-AP-01 |
| Target | Whether the OpenAPI document, Rust DTOs and generated client agree |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `contracts/openapi/v1/core-api.yaml` declares 43 paths, 62 operations and 36 mutating operations; Rust DTOs live in `crates/contracts/src/http_dto.rs`; the generated client is `packages/api-client/src/generated` |
| Database Evidence | Not applicable to this item |
| Test Evidence | `crates/contracts/tests/openapi_conformance.rs` (five tests), `fixtures_parity.rs` (two) and `http_requests.rs` (five) pass locally; the CI three-way differential job passed on this SHA |
| Findings | The contract, the Rust types and the generated TypeScript/Zod projection agree, and the counts are locked by the guardrail. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community must extend the same single document and regenerate, not hand-write a second client. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0005. |
| Owning Module | API Contracts |
| Acceptance Criteria | Regenerating the client produces no diff, and the path, operation and mutating counts stay at 43, 62 and 36. |

### AUD-AP-02: Strict JSON Schema and generated Zod

| Field | Value |
|---|---|
| Audit ID | AUD-AP-02 |
| Target | Whether every object schema and DTO rejects unknown fields |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | 48 `*.schema.json` documents under `contracts/schemas/v1` with `additionalProperties: false`; Rust DTOs use `#[serde(deny_unknown_fields)]`; generated Zod wraps every schema with `.strict()` |
| Database Evidence | Not applicable to this item |
| Test Evidence | `scripts/verify_contracts.py` asserts the 48-schema set, strictness and the `.strict()` projection; `crates/contracts/tests/http_requests.rs` asserts strict rejection with 1,000-case properties `pbt_wave1_request_strict_unknown_field_and_null_rejection` and `pbt_wave1_pr2_request_strict_unknown_field_and_null_rejection` |
| Findings | Strictness is enforced at three independent layers and covered by generated negative cases. |
| Risk Analysis | Low. |
| Impact on Community Domain | Every Community schema must be strict; the M1-08 design already states this. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0005. |
| Owning Module | API Contracts |
| Acceptance Criteria | Adding 49 schemas or a non-strict object makes the guardrail fail. |

### AUD-AP-03: Error envelope

| Field | Value |
|---|---|
| Audit ID | AUD-AP-03 |
| Target | Whether errors use one envelope with frozen codes |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | RFC 9457 `Problem` with `type`, `title`, `status`, `code`, optional `detail`, `instance` and `trace_id` (`crates/contracts/src/http_dto.rs:38-54`); exactly 10 `ErrorCode` variants (`:16-27`) |
| Database Evidence | `core.audit_logs.reason_code` pattern, which mirrors the error taxonomy |
| Test Evidence | `apps/server/src/problem.rs` unit tests assert exhaustive mapping for contract, identity, kernel and space errors and pass locally; the W4 concurrency run observed `{200: 60, 201: 30, 400: 30, 403: 60, 404: 60}` with zero unexpected 5xx |
| Findings | One envelope, one frozen code set, exhaustive mapping tests. |
| Risk Analysis | Medium. `Problem.trace_id` is currently hardcoded `None` (`apps/server/src/problem.rs:171`), so a client cannot correlate an error response with the audit trail. Recorded as GAP-008 and M2-00 P3. |
| Impact on Community Domain | Community error responses will use the same envelope and will need the populated `trace_id`. |
| Recommended Action | Populate `trace_id` from the request correlation identifier in M2-00 P3. |
| ADR Required | No. Covered by ADR 0005. |
| Owning Module | API Contracts |
| Acceptance Criteria | Every error response validates against `Problem` and carries one of the 10 codes. |

### AUD-AP-04: Pagination

| Field | Value |
|---|---|
| Audit ID | AUD-AP-04 |
| Target | Whether list endpoints paginate with a stable cursor |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `KeysetCursor` (`crates/contracts/src/pagination.rs:172`) and `ListResponse { items, next_cursor }` (`:257-261`); list services order by descending identifier and slice with a fetch limit of `limit + 1` |
| Database Evidence | Primary keys are time-ordered UUIDv7, so descending identifier order is stable |
| Test Evidence | `pbt_keyset_cursor_roundtrip_and_tamper_rejection`, `pbt_pr2_keyset_cursor_entity_isolation` and `pbt_wave2_chunked_stage_pagination_equivalence_and_zero_cursor_leakage` pass locally with 1,000 cases each |
| Findings | Pagination is keyset-based, tamper-evident and entity-tagged; no offset pagination exists. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community lists must use the same cursor format and must tag their own cursor entity. |
| Recommended Action | Extend `CursorEntity` with Community tags in M2-00 P2 (GAP-007). |
| ADR Required | No. Covered by ADR 0007. |
| Owning Module | API Contracts |
| Acceptance Criteria | A cursor minted for one entity kind is rejected for another. |

### AUD-AP-05: Idempotency

| Field | Value |
|---|---|
| Audit ID | AUD-AP-05 |
| Target | Whether mutating requests support idempotency keys |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `Idempotency-Key` is extracted in `apps/server/src/handlers/auth.rs:2,41` and honoured by mutation services through `replay` and `persist` around `runtime.idempotency_keys` |
| Database Evidence | `runtime.idempotency_keys` (`migrations/0002_wave0_runtime_support.sql:93-130`) with digest conflict handling |
| Test Evidence | `apps/server/tests/wave0_http.rs` and the wave 1 and wave 2 HTTP suites pass against PostgreSQL 19 locally, including replay and conflict cases |
| Findings | Idempotency is persisted server-side with a request digest, so a changed body under the same key conflicts. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community mutations reuse the same mechanism and must not invent a second key header. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0005. |
| Owning Module | API Contracts |
| Acceptance Criteria | Replaying a request with the same key returns the recorded response; a different body under the same key returns a conflict. |

### AUD-AP-06: Request context

| Field | Value |
|---|---|
| Audit ID | AUD-AP-06 |
| Target | Whether the request context carries trusted identity and tenant values |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `AuthenticatedSession` (`crates/kernel/src/auth/mod.rs:36-41`) carries `TenantContext`, `session_id` and `Principal`; it is inserted by the middleware and read from request extensions, never from a global mutable |
| Database Evidence | `runtime.auth_sessions` binds the session to a tenant |
| Test Evidence | `apps/server/tests/wave0_http.rs` and `wave1_pr2_http.rs` pass locally; the security negatives assert that a forged header cannot change the context |
| Findings | The context is per-request, typed and not client-overridable. |
| Risk Analysis | Medium. The context has no request-scoped `correlation_id`, so trace, audit and outbox values are not joined. Recorded as GAP-008 and M2-00 P3. |
| Impact on Community Domain | Community handlers need the same context plus a correlation value for end-to-end tracing. |
| Recommended Action | Add `correlation_id` to the session and generate it once per request in middleware. |
| ADR Required | No. Covered by ADR 0005 and ADR 0017. |
| Owning Module | API Contracts |
| Acceptance Criteria | Two concurrent requests never share a correlation identifier. |

### AUD-AP-07: Core access without internal table dependencies

| Field | Value |
|---|---|
| Audit ID | AUD-AP-07 |
| Target | Contract sections 15.4 and 15.5: whether another domain can use Core without reading its tables |
| Audit Status | Partial |
| Evidence Level | E2 |
| Code Evidence | Core exposes public service functions with typed DTOs, and the SQLx wrapper is confined to `jixia-kernel`; there is no published trait surface for nine of the ten logical gateways |
| Database Evidence | Not applicable to this item |
| Test Evidence | Existing tests target concrete functions; no trait contract test exists because no trait is published |
| Findings | At the audited baseline a consuming domain must call concrete kernel functions, which exposes more than a port trait would. |
| Risk Analysis | Medium. Binding to concrete functions makes the integration surface wider than necessary and harder to freeze. |
| Impact on Community Domain | Community should compile against the M1-05 traits, not against kernel internals. |
| Recommended Action | Publish the eight M1-05 port traits with the M2-00 P1 helpers and add one contract test per trait (GAP-011 and GAP-004). |
| ADR Required | No. Covered by ADR 0006, ADR 0017 and ADR 0023. |
| Owning Module | API Contracts |
| Acceptance Criteria | Each gateway trait has a kernel implementation and a contract test. |

### AUD-AP-08: The ten required logical gateways

| Field | Value |
|---|---|
| Audit ID | AUD-AP-08 |
| Target | Contract section 15.2: the ten logical gateways |
| Audit Status | Partial |
| Evidence Level | E1 |
| Code Evidence | See the gateway table below; behaviour exists for all ten, and one is a reusable type at the audited baseline |
| Database Evidence | Not applicable to this item |
| Test Evidence | Behavioural coverage exists per gateway through HTTP and property tests; interface coverage does not exist for nine of the ten |
| Findings | Nine of the ten gateways are implemented as concrete functions with no port trait, and one is a fully reusable type at the audited baseline. |
| Risk Analysis | Medium. This is an interface-shape gap, not a behaviour gap, and it is the same root cause as AUD-AP-07. |
| Impact on Community Domain | Community integration must wait for the trait surface or accept a concrete-function dependency. |
| Recommended Action | Publish the traits in M2-00 P1 (GAP-011). |
| ADR Required | No. Covered by ADR 0017 and ADR 0023. |
| Owning Module | API Contracts |
| Acceptance Criteria | Ten gateway traits exist and each is implemented by `jixia-kernel`. |

## Section 15.2 logical gateway table

| # | Gateway | Responsibility | Phase 1 status | Evidence |
|---|---|---|---|---|
| 1 | `PrincipalGateway` | Resolve and query principals | Implemented as functions, no trait | `crates/kernel/src/identity_service.rs`; `pbt_01_prefixed_ids_roundtrip` (E1) |
| 2 | `TenantContextProvider` | Provide trusted tenant context | Implemented as a reusable type | `crates/kernel-boundary/src/lib.rs:80-100`; four doctests, three `compile_fail` (E1) |
| 3 | `OrganizationGateway` | Query organizations and relations | Implemented as functions, no trait | `crates/kernel/src/identity_service.rs`; `wave1_http.rs` (E1) |
| 4 | `SpaceGateway` | Query Space and its resource boundary | Implemented as functions, no trait | `crates/kernel/src/space_service.rs:360,472,508,621`; `wave1_http.rs`, `wave1_space_transition_race.rs` (E1) |
| 5 | `MembershipGateway` | Query and manage membership | Implemented as functions, no trait | `crates/kernel/src/membership_service.rs:279,341,479,609,889,956,1104`; `wave2_pr2_http.rs` (E1) |
| 6 | `AuthorizationGateway` | Execute authorization | Implemented as a function, no trait | `crates/kernel/src/pdp.rs:534-580`; `wave2_pr2_http_pep_trimming_approval_matrix` (E1) |
| 7 | `ResourceGateway` | Query and verify resources | Implemented as functions, no trait | `crates/kernel/src/resource_service.rs:195,279,416,463`; `domain-resources` properties (E1) |
| 8 | `AuditGateway` | Write audit records | Implemented as functions, no trait | `crates/kernel/src/audit.rs:101-131`; `wave2_pr1_http.rs` (E1) |
| 9 | `EventPublisher` | Publish domain events | Implemented as functions, no trait | `crates/kernel/src/outbox/repository.rs:30-57,109-210`; `wave3_outbox.rs` (E1) |
| 10 | `OutboxGateway` | Write reliable event records | Implemented as a function, no trait | `crates/kernel/src/outbox/repository.rs:68-107`; `wave3_outbox_http.rs` (E1) |

Row count: ten, matching contract section 15.2 exactly. None of the ten is
`Missing`; the gap is interface shape, recorded as GAP-011. The nine
gateways that are concrete functions are covered by the eight `M1-05` port
traits, because `EventPublisher` and `OutboxGateway` share one trait.

## Testing audit records

### AUD-TS-01: Unit tests

| Field | Value |
|---|---|
| Audit ID | AUD-TS-01 |
| Target | Domain rule coverage at unit level |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `jixia-kernel` four unit tests and `jixia-server` five unit tests, plus per-crate unit modules |
| Database Evidence | Not applicable to this item |
| Test Evidence | The local suite reports these targets as `ok`; the `jixia-kernel` unit target includes `pdp::tests` and `outbox::dispatcher::tests` |
| Findings | Unit tests exist for the decision mapping, the dispatcher backoff and the error mapping. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community domain rules must ship with unit tests in the pure crate. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0023. |
| Owning Module | Testing |
| Acceptance Criteria | Unit targets remain green and new domain crates add their own unit targets. |

### AUD-TS-02: Integration tests

| Field | Value |
|---|---|
| Audit ID | AUD-TS-02 |
| Target | Module integration coverage |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/kernel/tests/{auth_and_bootstrap,migrations,tenant_tx,wave2_runtime,wave3_outbox,wave4_audit_retention}.rs` and `apps/server/tests/wave0_http.rs` through `wave4_hardening_e2e.rs` |
| Database Evidence | All integration targets provision their own data inside the configured databases |
| Test Evidence | Executed locally against PostgreSQL 19 with `MIGRATOR_DATABASE_URL`, `DATABASE_URL` and `BASELINE_DATABASE_URL` set; the target with 13 tests finished in 67.90 s and passed |
| Findings | Integration coverage spans bootstrap, tenancy, space lifecycle, membership, authorization, outbox, audit retention and hardening. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community integration tests must run against a real database in the same way; mocks are not acceptable. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0023. |
| Owning Module | Testing |
| Acceptance Criteria | Every integration target runs green with real database credentials. |

### AUD-TS-03: Contract tests

| Field | Value |
|---|---|
| Audit ID | AUD-TS-03 |
| Target | Coverage of the external contract |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `fixtures_parity.rs`, `http_requests.rs`, `openapi_conformance.rs` and the Python guardrail |
| Database Evidence | Not applicable to this item |
| Test Evidence | All three Rust contract targets pass locally; `scripts/verify_contracts.py` exits 0; the CI three-way differential job passed on this SHA |
| Findings | The contract is verified from Rust, from JSON Schema fixtures and from the generated client. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community contract changes must extend all three layers in one change. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0005. |
| Owning Module | Testing |
| Acceptance Criteria | Zero-drift differential for every contract change. |

### AUD-TS-04: Database tests

| Field | Value |
|---|---|
| Audit ID | AUD-TS-04 |
| Target | Schema, constraint and RLS verification |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `contracts/database/v1/verify-rls.sql`, `verify-rls-mutation.sql`, `crates/kernel/tests/migrations.rs`, `tenant_tx.rs`, `wave2_pr2_explain.rs` |
| Database Evidence | Applied to a throwaway PostgreSQL 19.0 instance |
| Test Evidence | `ALL RLS CHECKS PASSED`, `ALL RLS MUTATION GATE CHECKS PASSED`, `MIGRATION_BASELINE_DIFF_ZERO entries=574`, all executed locally |
| Findings | Database guarantees are verified against a real server, including the negative mutation gate. |
| Risk Analysis | Low. |
| Impact on Community Domain | The Community schema requires the same three-part gate: RLS checks, mutation gate and baseline differential. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0002 and ADR 0021. |
| Owning Module | Testing |
| Acceptance Criteria | The mutation gate fails when a policy or grant is weakened. |

### AUD-TS-05: Security tests

| Field | Value |
|---|---|
| Audit ID | AUD-TS-05 |
| Target | Authorization and tenant isolation scenarios |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `wave1_pr2_http_security_negatives_and_deleted_space`, `wave2_pr2_http_pep_trimming_approval_matrix`, `wave2_pr2_http_membership_transition_regressions`, `wave1_pr2_concurrency_principal_revocation_interleavings`, `secret_logging.rs` |
| Database Evidence | Security tests run against the same real database as integration tests |
| Test Evidence | All security targets pass locally; the W4 concurrency run reported `leaks=0`, `unexpected_5xx=0`, `audit_conservation=true`, `deadlock_delta=0` over 240 concurrent requests |
| Findings | Security tests are real HTTP calls with real credentials, not mocked decisions. |
| Risk Analysis | Low. |
| Impact on Community Domain | The same harness extends to Community security scenarios. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0002 and ADR 0017. |
| Owning Module | Testing |
| Acceptance Criteria | Each new Community capability adds a negative test proving denial without it. |

### AUD-TS-06: Architecture tests

| Field | Value |
|---|---|
| Audit ID | AUD-TS-06 |
| Target | Dependency and boundary enforcement |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `cargo deny check bans licenses`; `scripts/verify_contracts.py` dependency and server-SQLx checks; four `jixia-kernel-boundary` doctests, three `compile_fail` |
| Database Evidence | Not applicable to this item |
| Test Evidence | All three commands exit 0 locally; the doctests run as part of the workspace suite |
| Findings | Boundaries are enforced by compilable and non-compilable code, not by convention documents. |
| Risk Analysis | Low. |
| Impact on Community Domain | The same checks extend to `crates/domain-community`. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0001, ADR 0006 and ADR 0023. |
| Owning Module | Testing |
| Acceptance Criteria | A forbidden dependency edge fails the guardrail or the build. |

### AUD-TS-07: Migration tests

| Field | Value |
|---|---|
| Audit ID | AUD-TS-07 |
| Target | Initialisation and upgrade verification |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/kernel/tests/migrations.rs` cold-start, idempotent restart and baseline differential |
| Database Evidence | Two fresh databases, one migrated and one reference baseline |
| Test Evidence | `MIGRATION_BASELINE_DIFF_ZERO entries=574` printed locally; `W4_HARDENING_COLD_START_OK migrations=5 bootstrap_idempotent=true sigterm_code=0` printed locally |
| Findings | A cold start, an idempotent restart and a schema differential are all verified against PostgreSQL 19. |
| Risk Analysis | Low. |
| Impact on Community Domain | The Community migration must extend the differential to the `community` schema. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0005 and ADR 0018. |
| Owning Module | Testing |
| Acceptance Criteria | A new migration changes the differential by exactly its intended entries. |

### AUD-TS-08: Guardrail suite performance

| Field | Value |
|---|---|
| Audit ID | AUD-TS-08 |
| Target | Whether the negative guardrail suite is practical to run |
| Audit Status | Partial |
| Evidence Level | E1 |
| Code Evidence | `scripts/test_verify_contracts.py:50-57` copies the entire repository with `shutil.copytree` for every negative case |
| Database Evidence | Not applicable to this item |
| Test Evidence | The suite completes with zero failures but its wall time grows linearly with the case count; the measured time is recorded in the [verification matrix](../M1-01-core-implementation-audit.md#verification-matrix) |
| Findings | The suite is correct and fully executed, but the per-case full-repository copy makes it slow. |
| Risk Analysis | Low. Correctness is unaffected; developer and CI time is affected. |
| Impact on Community Domain | None functionally. Slower feedback reduces the frequency of guardrail runs during M2. |
| Recommended Action | Optimise the snapshot strategy in a dedicated P2 task; do not reduce coverage. Recorded as GAP-012. |
| ADR Required | No. |
| Owning Module | Testing |
| Acceptance Criteria | Runtime improves without removing or merging any negative case. |

## Section 16.2 test category coverage

| # | Category | Verification target | Phase 1 result | Evidence |
|---|---|---|---|---|
| 1 | Unit | Domain rules | Passing | `jixia-kernel` four tests, `jixia-server` five tests (E1) |
| 2 | Integration | Module integration | Passing | Twelve kernel and server integration targets against PostgreSQL 19 (E1) |
| 3 | Contract | External interface | Passing | `fixtures_parity`, `http_requests`, `openapi_conformance`, guardrail (E1) |
| 4 | Database | Schema and constraints | Passing | RLS checks, mutation gate, baseline differential (E1) |
| 5 | Security | Permission and isolation | Passing | Five security targets plus the W4 concurrency run (E1) |
| 6 | Architecture | Module dependencies | Passing | Cargo Deny, guardrail checks, three `compile_fail` doctests (E1) |
| 7 | Migration | Initialisation and upgrade | Passing | Cold start, idempotent restart, differential (E1) |

## Section 16.3 mandatory security scenarios

| # | Scenario | Result | Evidence |
|---|---|---|---|
| 1 | Tenant A cannot read Tenant B data | Covered | `verify-rls.sql` printed `tenant B visibility checks passed for all 17 tables` (E1); `wave1_pr2_http_security_negatives_and_deleted_space` passes (E1) |
| 2 | A principal cannot access a resource it is not authorized for | Covered | `enforce_pep` denial paths plus `wave2_pr2_http_pep_trimming_approval_matrix` (E1); `pbt_03_pdp_explicit_deny_and_status_priority` at 1,000 cases (E1) |
| 3 | An agent cannot bypass capability limits | Covered | Single-hop attenuation and high-risk synthesis; `pbt_04_delegation_attenuation` and `pbt_wave2_should_synthesize_high_risk_agent_rule_law` at 1,000 cases each (E1) |
| 4 | A suspended principal cannot continue restricted operations | Covered | `Deny(PrincipalNotActive)` first; `wave1_pr2_concurrency_principal_revocation_interleavings` passes against PostgreSQL 19 (E1) |
| 5 | A cross-Community resource reference is rejected | Covered for Space scope; Community scope arrives with M2 | Space-scope RBAC requires `space_id` equality (`crates/kernel/src/pdp.rs:250-290`); composite Space foreign keys; Community tables do not exist yet (E1 for Space, `Not Applicable` for Community in Phase 1) |
| 6 | A forged tenant identifier cannot change the server context | Covered | The middleware reads only the bearer session (`apps/server/src/middleware.rs:26-46`); `wave1_pr2_http.rs` security negatives (E1) |
| 7 | A background task cannot execute restricted operations without an authorization context | Covered | `PgTenantTx` requires a `TenantContext` and the typestate escape is a `compile_fail` doctest; the dispatcher enumerates tenants explicitly (E1) |
| 8 | Inconsistent resource ownership is blocked by a database constraint | Covered | Composite `(tenant_id, id)` foreign keys plus the scope CHECK; `verify-rls-mutation.sql` rejected a cross-tenant insert with SQLSTATE `42501` (E1) |

Scenario count: eight rows, matching contract section 16.3 exactly.

## Module conclusion

Module status: module 13 `Partial`, module 14 `Partial`.

Module 13 is `Verified` for contract strictness, parity, error shape, pagination
and idempotency, and `Partial` only for the port-trait surface that Community
needs, which is the same root cause as the M2-00 P1 helper extraction
(GAP-011). Module 14 is `Verified` for all seven test categories with real
PostgreSQL 19 execution, and `Partial` only for guardrail suite runtime
(GAP-012). Testing is not a blocker: every P0 security scenario has executable
evidence, and the two remaining module-level items are scheduling and interface
tasks, not defects.

## References

- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md)
- [Authorization audit](M1-01-authorization-audit.md)
- [Database audit](M1-01-database-audit.md)
- [Integration gap analysis](../gap-analysis/M1-01-integration-gap-analysis.md)
- [Remediation plan](../gap-analysis/M1-01-remediation-plan.md)
- [M1-05 Core Integration Contracts](../M1-05-core-integration-contracts.md#gateway-overview)
- [M1-08 API Contracts](../M1-08-api-contracts.md#endpoint-catalog)
- ADR 0001, ADR 0002, ADR 0005, ADR 0006, ADR 0007, ADR 0017, ADR 0018, ADR 0021, ADR 0023
