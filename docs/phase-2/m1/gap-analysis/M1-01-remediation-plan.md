# M1-01 Remediation Plan

## Scope

This document converts the [integration gap analysis](M1-01-integration-gap-analysis.md)
into an ordered engineering plan for the transition from M1-01 to Community M2.
It follows the security-first sequencing of `JIXIA-M1-01` section 19.2 and the
prohibition list of section 19.3.

Baseline: `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`.

The plan has three stages and one explicit entry gate. Each item names its
owning module, its gap record, its dependencies, its acceptance criteria, its
verification command and the red lines that must not be crossed while
implementing it.

## M2-00 entry gate

No Community production code may merge until all four `M2-00` prerequisite
groups are merged and green:

| Group | Content | Gap records | Gate condition |
|---|---|---|---|
| P1 | `*_in_tx` helpers for `space_service`, `resource_service`, `membership_service` and `rbac_service`, plus the published gateway traits | GAP-004, GAP-011 | Existing Phase 1 tests green; `PgTenantTx::executor` still `pub(crate)`; `deny.toml` wrappers unchanged |
| P2 | `EntityType`, `EventOperation`, `AnyEntityId` and `CursorEntity` extensions with 11 Community identifiers | GAP-007 | Zero-drift three-way differential; all 15 Community event types round-trip |
| P3 | Request-scoped `correlation_id` through the session, the problem response, audit and outbox | GAP-008 | One identifier per request across allow, deny and approval paths |
| P4 | `DELETE` grant on `core.principal_role_assignments`, active-membership RBAC join, 25 capability registrations and role bindings | GAP-005, GAP-006 | Grant assertions pass; revoked member resolves no Space-scope capability; all 25 capabilities authorize through their roles |

The gate is a conjunction, not a sequence of optional improvements. P2 must land
before any Community event is emitted, P3 before any Community endpoint is
exposed, and P1 and P4 before any Community writer is enabled.

**Transaction rule, restated exactly as recorded in `M1-05`.** Each `*_in_tx`
helper validates its inputs, writes its own rows, and writes exactly one allow
audit/outbox pair for the Core entity it touches, using `WriteAttribution`.
Helpers never write idempotency records: idempotent persistence belongs to the
public Core service or the Community orchestrator. The public Phase 1 functions
delegate to the helpers so that HTTP behaviour and the audit/outbox pair remain
identical.

## Stage 1: Security and tenant isolation prerequisites

Stage 1 covers the three `P0 (M2 entry gate)` records; Stage 1.1 also carries
the `P1` port-trait publication, because it lands in the same pull request as the
helpers. They are not Phase 1 security defects; Phase 1 has zero P0 security or
tenant-isolation vulnerabilities. They are the security-relevant prerequisites that cannot be
deferred past the first Community line of code.

### 1.1 P1 shared-transaction helpers and gateway traits (GAP-004, GAP-011)

| Field | Value |
|---|---|
| Gap record | GAP-004, GAP-011 |
| Owning module | Core Space, Resource, Membership and RBAC services inside `jixia-kernel`, plus the published port traits on the same pull request |
| Depends on | Nothing |
| Must precede | Every Community writer, including Community creation and owner transfer |
| Acceptance criteria | Each helper commits or rolls back its Core rows together with exactly one audit and one outbox row; public Phase 1 functions delegate to the helpers; `PgTenantTx::executor` remains `pub(crate)`; each of the eight M1-05 port traits is published with a kernel implementation and a contract test |
| Verification | `PROPTEST_CASES=1000 cargo test --workspace -- --nocapture` with real PostgreSQL credentials; one integration test per helper that forces a later failure and asserts zero partial rows; `python3 scripts/verify_contracts.py` for the wrapper and member locks |
| Red lines | Do not widen `executor` to `pub`; do not allow Community to open a second transaction; do not relax any `deny.toml` wrapper; do not change the Phase 1 audit or outbox pair count per operation |

### 1.2 P2 contract extension (GAP-007)

| Field | Value |
|---|---|
| Gap record | GAP-007 |
| Owning module | `jixia-contracts` with schema, fixture and generated client updates |
| Depends on | Nothing, but must merge with the DTO and OpenAPI changes that use the new values |
| Must precede | Any Community event emission or Community cursor |
| Acceptance criteria | 11 Community identifiers parse; 11 `EntityType` variants and 4 additional `EventOperation` variants exist; 11 `CursorEntity` tags exist; event types remain two-segment snake_case |
| Verification | `cargo test -p jixia-contracts` with 1,000 cases; `pnpm --filter @jixia/api-client run gen` followed by `git diff --exit-code packages/api-client/src/generated`; `pnpm --filter @jixia/api-client run test:differential` |
| Red lines | Do not widen `event_type` beyond two segments; do not make `EventPayload` non-strict; do not change the existing 19 prefixes or 48 schemas |

### 1.3 P4 authorization plumbing (GAP-005, GAP-006)

| Field | Value |
|---|---|
| Gap records | GAP-005 and GAP-006 |
| Owning module | Membership, authorization and migrations |
| Depends on | Nothing, but P4 must merge before Community member management |
| Must precede | Community membership creation, removal, owner transfer and every Community capability check |
| Acceptance criteria | `jixia_app` can delete `core.principal_role_assignments`; a `left` or `revoked` member resolves no Space-scope role capability; all 25 capabilities resolve through `builtin_capability`; each is bound to its Community role; `community.profile.read` participates in the public-Space read set; `community.notification.read` is recipient-scoped |
| Verification | `psql -v ON_ERROR_STOP=1` on a fresh PostgreSQL 19 container for `core-schema.sql`, `verify-rls.sql` and `verify-rls-mutation.sql` with the new grant assertion; a negative integration test that revokes a membership and asserts zero role capabilities; a `POST /authz/check` matrix covering all 25 capabilities |
| Red lines | Do not add a role column to `core.space_memberships`; do not create a second membership table in Community; do not weaken or drop an RLS policy; do not widen the grant beyond `DELETE` on that one table |

## Stage 2: P1 required improvements

Stage 2 completes the two P1 improvements that Stage 1.1 does not carry; the
third, `GAP-011`, lands with the helpers. All three are the acceptance proof for
a part of the `M2-00` gate, so they land immediately after Stage 1 and before
the first Community endpoint is exposed.

### 2.1 End-to-end correlation identifier (GAP-008)

| Field | Value |
|---|---|
| Gap record | GAP-008 |
| Owning module | Presentation middleware, kernel session, audit and outbox |
| Depends on | Stage 1.1 for the helper signatures that accept the correlation value |
| Acceptance criteria | One UUIDv7 correlation identifier is generated per request in middleware from a server-side source, never from a client header; it appears in `Problem.trace_id`, in every audit row and in every outbox event for allow, deny and approval paths |
| Verification | Integration tests that issue one request per outcome and assert the same identifier in the response, `core.audit_logs` and `core.outbox_events`; a concurrency test asserting two simultaneous requests never share one |
| Red lines | Do not accept a correlation value from a request header; do not generate a second identifier inside a write helper; do not make the identifier optional in audit rows |

### 2.2 Community capability registration completion (GAP-006)

| Field | Value |
|---|---|
| Gap record | GAP-006 |
| Owning module | `jixia-domain-authz` catalog, Community role provisioning and authorization tests |
| Depends on | Stage 1.3 |
| Acceptance criteria | The catalog holds the 45 Phase 1 capabilities plus exactly the 25 Community capabilities; each Community role binds its documented subset; the `POST /authz/check` matrix returns `Allow` for an authorized member and `Deny` for a non-member on every capability |
| Verification | `cargo test -p jixia-domain-authz` with 1,000 cases; the HTTP authorization matrix target; `python3 scripts/verify_contracts.py` for the capability form |
| Red lines | Do not add two-segment capability names; do not special-case an actor kind outside the catalog; do not grant a Community capability structurally without documenting why |

## Stage 3: P2 deferred improvements

Stage 3 items are scheduled, not required for M2 to start. Each has a named
milestone or a dedicated tooling task.

| Item | Gap record | Owning module | Milestone | Acceptance criteria | Verification |
|---|---|---|---|---|---|
| Audit projection for non-`resource` kinds | GAP-009 | Audit and Community read models | M2 read models or later | A Community audit view resolves its typed identifier without altering `core.audit_logs` | Contract and projection tests; no change to the frozen projection |
| `AgentRun` persistence and runtime | GAP-015 | Agent Foundation | M6 | A run survives a restart and every transition is audited | State machine PBT plus a restart integration test |
| Guardrail suite runtime | GAP-012 | Tooling | Dedicated P2 task | Same or higher case count, every case still fails for its own reason, measurably faster | `python3 scripts/test_verify_contracts.py` wall time before and after |
| Attachment storage and permission integration | GAP-016 | Space, Resource and Tenant | M5 | A tenant-A principal cannot obtain a tenant-B object | Cross-tenant negative test plus a tenant-prefixed key assertion |
| `0006_community_schema.sql` registration | GAP-010 | Database | M2 schema change | A fresh database reaches migration six and the differential reports the Community entries | Cold start plus `MIGRATION_BASELINE_DIFF_ZERO` extended to the `community` schema |

### 3.1 Ordering inside Stage 3

1. GAP-010 first, because it is a precondition for any Community table.
2. GAP-009 next, because it is a read-model decision that Community audit views
   depend on.
3. GAP-012 in parallel, because it is tooling and has no schema dependency.
4. GAP-016 at M5 and GAP-015 at M6, each with its own ADR where the boundary is
   new.

## Dependency graph

```text
Stage 1.1 GAP-004 + GAP-011 (P1 helpers and port traits)
        |
        +--> Stage 2.1 GAP-008 (correlation end to end)

Stage 1.3 GAP-005 + GAP-006 (P4 plumbing)
        |
        +--> Stage 2.2 GAP-006 completion (catalog and role bindings)

Stage 1.2 GAP-007 (P2 contract extension)
        |
        +--> any Community event or cursor

Stage 3 GAP-010 --> Stage 3 GAP-009
Stage 3 GAP-012 (independent)
Stage 3 GAP-016 (M5) and Stage 3 GAP-015 (M6)
```

## Non-refactor red lines

These constraints apply to every item in this plan and to every later
milestone. They restate `JIXIA-M1-01` section 19.3 in repository terms.

1. **Frozen Phase 1 counts stay frozen.** 17 `core` tables, 10 workspace
   members, 19 identifier prefixes, 43 paths, 62 operations, 36 mutating
   operations, 48 strict JSON Schemas, 10 `ErrorCode` values, 24 ADRs and 5 CI
   jobs must all remain asserted. New values are added to the guardrails in the
   same pull request that adds the feature; existing assertions are never
   relaxed or removed.
2. **No wrapper relaxation in `deny.toml`.** `sqlx` and `jiff-sqlx` stay
   confined to `jixia-kernel`; `axum` stays confined to `jixia-server`;
   `chrono` stays banned. Community does not become a second SQLx consumer.
3. **No RLS downgrade.** No policy is dropped, widened or disabled; no table
   loses `FORCE ROW LEVEL SECURITY`; no role gains `BYPASSRLS`; the mutation
   gate must reject a weakened policy.
4. **No duplicated Core concepts.** Community does not create its own principal,
   membership, role or authorization engine; it delegates to Core.
5. **No second transaction.** Community never opens a sibling transaction to
   Core work; composition happens through the `*_in_tx` helpers.
6. **No schema change to `core`.** The 17-table `core` schema stays as frozen;
   Community lives in its own schema.
7. **No unresolved escape hatch.** No `unsafe`, no `#[allow]` or `#[expect]`, no
   `unwrap()` or `expect()` in library code, no `@ts-ignore`, no `any`, no
   weakened or skipped assertion.
8. **No silent migration.** Every migration is registered explicitly and
   verified on a fresh PostgreSQL 19 instance before merge.

## Verification baseline for every stage

Each stage must reproduce the full mandatory command set before it is considered
complete:

```bash
python3 scripts/verify_contracts.py
python3 scripts/test_verify_contracts.py
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check bans licenses
PROPTEST_CASES=1000 cargo test --workspace -- --nocapture
```

The database commands require a real PostgreSQL 19 instance:

```bash
psql -h localhost -U postgres -d jixia_verify -v ON_ERROR_STOP=1 < contracts/database/v1/core-schema.sql
psql -h localhost -U postgres -d jixia_verify -v ON_ERROR_STOP=1 < contracts/database/v1/verify-rls.sql
psql -h localhost -U postgres -d jixia_verify -v ON_ERROR_STOP=1 < contracts/database/v1/verify-rls-mutation.sql
```

A stage is not complete when the code compiles. It is complete when these
commands have run and their output is attached to the pull request.

## References

- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md)
- [Integration gap analysis](M1-01-integration-gap-analysis.md)
- [M1-05 Core Integration Contracts](../M1-05-core-integration-contracts.md#m2-00-core-prerequisites-interfaces)
- [M1-10 Architecture Review](../M1-10-architecture-review.md#m2-00-prerequisite-risk-list)
- [M1-12 Acceptance Report](../M1-12-acceptance-report.md#definition-of-done-summary)
- ADR 0002, ADR 0003, ADR 0005, ADR 0007, ADR 0011, ADR 0014, ADR 0015, ADR 0017, ADR 0021, ADR 0023, ADR 0024
