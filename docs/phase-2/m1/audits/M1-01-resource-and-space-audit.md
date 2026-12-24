# M1-01 Audit Volume: Space and Resource

## Scope

This volume covers audit module 6 (Space / Resource, priority P0) of
`JIXIA-M1-01` section 2.2. It contains eleven structured audit records covering
the ten checks of contract section 8.2 and the Community-to-Space decision
requirement of sections 8.3 and 8.4.

## Baseline and evidence conventions

- Baseline commit: `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`.
- CI evidence: GitHub Actions run `51524492700` on that SHA, five of five jobs
  `success`.
- Local database evidence: a throwaway `postgres:19-alpine3.25` container with
  `core-schema.sql`, `verify-rls.sql` and `verify-rls-mutation.sql` applied with
  `ON_ERROR_STOP=1`; `ALL RLS CHECKS PASSED` and
  `ALL RLS MUTATION GATE CHECKS PASSED`.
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

### AUD-SR-01: Existence of a collaboration container

| Field | Value |
|---|---|
| Audit ID | AUD-SR-01 |
| Target | Whether a Space or equivalent resource container exists |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `crates/kernel/src/space_service.rs` exposes `create_space` at line 360, `get_space` at 472, `update_space` at 508 and `transition_space` at 621 |
| Database Evidence | `core.spaces` (`migrations/0001_core_schema.sql:123-140`) |
| Test Evidence | `apps/server/tests/wave1_http.rs` and `crates/kernel/tests/wave1_space_transition_race.rs` pass against real PostgreSQL 19 in the local run recorded in the [verification matrix](../M1-01-core-implementation-audit.md#verification-matrix) |
| Findings | Space is a real aggregate with create, read, update and transition operations. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community binds one-to-one onto an existing Space, so no second container abstraction is required (ADR 0014). |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0014 and ADR 0018. |
| Owning Module | Space / Resource |
| Acceptance Criteria | A Space can be created, read, updated and transitioned through the public service surface. |

### AUD-SR-02: Independent Space identifier

| Field | Value |
|---|---|
| Audit ID | AUD-SR-02 |
| Target | Whether Space has its own stable identifier |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `SpaceId` uses the `spc_` prefix and is part of the 19-prefix set parsed by `crates/contracts/src/id.rs` |
| Database Evidence | `core.spaces.id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7()` with `UNIQUE (tenant_id, id)` |
| Test Evidence | `pbt_01_prefixed_ids_roundtrip` covers all 19 prefixes with 1,000 cases and passes locally |
| Findings | Space identifiers are typed, prefixed and unique per tenant. |
| Risk Analysis | Low. |
| Impact on Community Domain | `community.communities.space_id` can reference the Space with a composite tenant foreign key. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0007 and ADR 0014. |
| Owning Module | Space / Resource |
| Acceptance Criteria | `SpaceId` round-trips through serde and rejects another prefix. |

### AUD-SR-03: Space membership in tenant and organization

| Field | Value |
|---|---|
| Audit ID | AUD-SR-03 |
| Target | Whether a Space belongs to a tenant and an organization |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `core.spaces.organization_id NOT NULL` and `FOREIGN KEY (tenant_id, organization_id) REFERENCES core.organizations (tenant_id, id) ON DELETE RESTRICT` |
| Database Evidence | `migrations/0001_core_schema.sql:123-140`, plus `UNIQUE (tenant_id, organization_id, slug)` |
| Test Evidence | `verify-rls.sql` and `verify-rls-mutation.sql` pass locally; `apps/server/tests/wave1_http.rs` passes locally |
| Findings | A Space cannot exist without an organization, and the organization must belong to the same tenant. |
| Risk Analysis | Low. |
| Impact on Community Domain | The organizational owner of a Community is always derivable through its Space, satisfying the section 7.4 requirement that Community organizational ownership is verifiable. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0014 and ADR 0021. |
| Owning Module | Space / Resource |
| Acceptance Criteria | A Space insert with a foreign organization fails the composite foreign key. |

### AUD-SR-04: Space state and lifecycle

| Field | Value |
|---|---|
| Audit ID | AUD-SR-04 |
| Target | Whether Space has states and legal transitions |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `SpaceStatus` (`crates/contracts/src/state.rs:78-85`) with `active -> archived`, `archived -> active`, `active -> deleted`, `archived -> deleted` and terminal `deleted`; `transition_space` at `crates/kernel/src/space_service.rs:621` |
| Database Evidence | `core.spaces.status CHECK`, `deleted_at`, `version` |
| Test Evidence | `pbt_02_space_state_machine` passes locally with 1,000 cases; `crates/kernel/tests/wave1_space_transition_race.rs` passes against PostgreSQL 19 locally |
| Findings | The lifecycle is closed, soft-delete aware and optimistic-lock protected. A deleted Space is treated as not found by the PDP mapping. |
| Risk Analysis | Low. |
| Impact on Community Domain | Archiving or deleting a Space can gate Community operations without a duplicate Community state column. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0014. |
| Owning Module | Space / Resource |
| Acceptance Criteria | An illegal Space transition returns `409 INVALID_STATE_TRANSITION`. |

### AUD-SR-05: Space membership association

| Field | Value |
|---|---|
| Audit ID | AUD-SR-05 |
| Target | Whether a Space can be associated with memberships |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `core.space_memberships` rows reference `(tenant_id, space_id)` and `(tenant_id, organization_id)` by composite key; kernel membership operations update them |
| Database Evidence | `migrations/0001_core_schema.sql:147-170`; the table deliberately has no `role` column |
| Test Evidence | `apps/server/tests/wave2_pr2_http.rs` membership regression test passes against PostgreSQL 19 in the local run |
| Findings | Membership is a separate relation keyed by Space and principal. Roles are not stored on the membership row. |
| Risk Analysis | Low for Phase 1. The missing role column is a design decision, not a defect; the Phase 2 consequences are recorded in the membership volume and GAP-005. |
| Impact on Community Domain | Community delegates membership to Core and models roles as Space-scoped roles plus assignments (ADR 0015). |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0003 and ADR 0015. |
| Owning Module | Space / Resource |
| Acceptance Criteria | A membership row exists only for an existing Space and principal in the same tenant. |

### AUD-SR-06: Space permission association

| Field | Value |
|---|---|
| Audit ID | AUD-SR-06 |
| Target | Whether permissions can be attached to a Space |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `core.space_policies` and Space-scoped `core.roles`; `crates/kernel/src/space_service.rs` policy create and update paths; PDP space scope in `crates/kernel/src/pdp.rs:250-290` |
| Database Evidence | `core.space_policies` (`migrations/0001_core_schema.sql:172-193`), `core.roles` (`:212-237`), `core.principal_role_assignments` (`:271-302`) |
| Test Evidence | `crates/domain-authz/tests/pbt.rs` and `apps/server/tests/wave2_pr2_http.rs` pass locally; policies are covered by HTTP tests |
| Findings | Space-scope roles, permissions and policies exist and are evaluated by the PDP. |
| Risk Analysis | Low. |
| Impact on Community Domain | The four Community roles map onto Space-scoped Core roles without a parallel permission system. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0003, ADR 0015 and ADR 0017. |
| Owning Module | Space / Resource |
| Acceptance Criteria | A Space-scope policy changes the decision returned for a Space-scope request. |

### AUD-SR-07: Private, public and restricted visibility

| Field | Value |
|---|---|
| Audit ID | AUD-SR-07 |
| Target | Whether access modes are supported |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `core.spaces.visibility IN ('private','organization','public')`; the structural PDP grants read capabilities only for public spaces or active members (`crates/domain-authz/src/structural.rs:160-165`) |
| Database Evidence | `core.spaces.visibility` CHECK and index `spaces_tenant_visibility_idx` |
| Test Evidence | `pbt_wave2_structural_capability_scope_laws` runs 1,000 cases and passes locally; it asserts the public-versus-member read law |
| Findings | Three visibility modes exist and the read capability set depends on them. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community visibility can reuse the Space visibility decision instead of adding a second visibility rule. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0008 and ADR 0017. |
| Owning Module | Space / Resource |
| Acceptance Criteria | A non-member receives read capabilities for a public Space and none for a private Space. |

### AUD-SR-08: Unified resource registry

| Field | Value |
|---|---|
| Audit ID | AUD-SR-08 |
| Target | Whether a unified resource registry exists |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `core.resources` plus `crates/kernel/src/resource_service.rs`: `list_resources` at 195, `create_resource` at 279, `get_resource` at 416, `resolve_resource` at 463 |
| Database Evidence | `core.resources` (`migrations/0001_core_schema.sql:334-367`) with `resource_kind`, `resource_scope`, nullable `organization_id` and `space_id`, and a scope consistency CHECK |
| Test Evidence | `crates/domain-resources/tests/pbt.rs` two properties pass locally with 1,000 cases; `apps/server/tests/wave1_http.rs` resource paths pass locally |
| Findings | One registry covers tenant, organization and space scopes with a validated kind string. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community registers its eleven entity types as `core.resources` rows with eight `resource_kind` values, so audit rows always carry a resolvable resource. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0007 and ADR 0018. |
| Owning Module | Space / Resource |
| Acceptance Criteria | A resource cannot be persisted with a scope inconsistent with its nullable columns. |

### AUD-SR-09: Resource type identification

| Field | Value |
|---|---|
| Audit ID | AUD-SR-09 |
| Target | Whether resource types are identifiable and extensible |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `ResourceKind` is a validated string newtype (`crates/contracts/src/primitives.rs:87-90,108`) constrained by `is_valid_resource_kind` to `^[a-z][a-z0-9_]*$` with at most 64 characters |
| Database Evidence | `core.resources.resource_kind` CHECK (`migrations/0001_core_schema.sql:337`) |
| Test Evidence | `pbt_wave2_resource_scope_union_and_hidden_rules` runs 1,000 cases and passes locally |
| Findings | Resource kind is an open validated string rather than a closed enum, so new kinds need no Core migration. |
| Risk Analysis | Low. |
| Impact on Community Domain | The eight Community kinds (`community`, `category`, `topic`, `post`, `comment`, `reaction`, `report`, `attachment`) require no Core schema change. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0007. |
| Owning Module | Space / Resource |
| Acceptance Criteria | Registering a resource with a new well-formed kind succeeds without a migration. |

### AUD-SR-10: Resource-level authorization

| Field | Value |
|---|---|
| Audit ID | AUD-SR-10 |
| Target | Whether authorization can be decided per resource |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `resolve_resource` (`crates/kernel/src/resource_service.rs:463-520`) binds the resource to its declared scope, rejects a tenant mismatch as not found, and then calls `enforce_pep` for the resolved scope |
| Database Evidence | `core.resources.resource_scope` plus the composite foreign keys that pin organization and space |
| Test Evidence | `apps/server/tests/wave1_http.rs` resource resolution paths pass locally; `apps/server/tests/wave1_pr2_http.rs` security negatives pass locally |
| Findings | Resource authorization is scope-aware: the same identifier resolves only inside its declared scope, and a mismatch is a not-found rather than a permission error, which prevents existence leaks. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community can authorize against a Topic or Post by registering it as a resource and resolving it inside the Space scope. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0017 and ADR 0021. |
| Owning Module | Space / Resource |
| Acceptance Criteria | A resource resolved with the wrong scope returns `404`, not `403`. |

### AUD-SR-11: Community binding readiness

| Field | Value |
|---|---|
| Audit ID | AUD-SR-11 |
| Target | Contract sections 8.3 and 8.4: Community-to-Space relationship readiness |
| Audit Status | Partial |
| Evidence Level | E2 |
| Code Evidence | Space is the collaboration boundary and `core.spaces` has no `kind` column (ADR 0014); `PgTenantTx::executor` is `pub(crate)` (`crates/kernel/src/tenant_tx.rs:140`), and `create_space` opens its own transaction (`crates/kernel/src/space_service.rs:360-400`) |
| Database Evidence | `core.spaces` has `UNIQUE (tenant_id, id)` and `UNIQUE (tenant_id, organization_id, slug)` but no `UNIQUE (tenant_id, organization_id, id)`, so a cross-organization binding cannot be proved by a pure foreign key |
| Test Evidence | Phase 1 Space tests pass locally; no Community binding test exists because the Community schema does not exist yet |
| Findings | The Space model is the right boundary and requires no discriminator column, but two prerequisites remain: shared-transaction helpers so a Community row and its Space row commit together, and a cross-organization binding guard implemented as a `community.communities` trigger. |
| Risk Analysis | Medium. Without the helpers, Community creation could partially commit a Space without its Community row. That is an M2 entry condition, recorded as GAP-004, and not a Phase 1 defect. |
| Impact on Community Domain | Community must not duplicate Space management and must not alter `core.spaces`; it binds through `space_id` with `UNIQUE (tenant_id, space_id)` and a composite `ON DELETE RESTRICT` foreign key. |
| Recommended Action | Implement M2-00 P1 helpers and the binding trigger before Community writers are enabled. |
| ADR Required | No. Covered by ADR 0014, ADR 0018, ADR 0021 and ADR 0023. |
| Owning Module | Space / Resource |
| Acceptance Criteria | Creating a Community and its Space commits or rolls back as one transaction, and a cross-organization Space binding is rejected by the trigger. |

## Module conclusion

Module status: module 6 `Partial`.

Module 6 is `Verified` for the ten capability checks and `Partial` only for the
Community binding readiness item, which depends on the M2-00 P1 transaction
helpers rather than on any missing Core capability. Space already represents the
collaboration boundary, Resource already supports an open kind space and
resource-level authorization, and no duplicate container abstraction exists.

## References

- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md)
- [Membership audit](M1-01-membership-audit.md)
- [Database audit](M1-01-database-audit.md)
- [Integration gap analysis](../gap-analysis/M1-01-integration-gap-analysis.md)
- [Remediation plan](../gap-analysis/M1-01-remediation-plan.md)
- ADR 0003, ADR 0007, ADR 0008, ADR 0014, ADR 0015, ADR 0017, ADR 0018, ADR 0021, ADR 0023
