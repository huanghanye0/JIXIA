# M1-09: Community Test Strategy

## Deliverables and scope

This document delivers M1-11 (Test Strategy) for Task M1-09. It defines the
five-layer test system, the ten required security scenarios, the six
architecture dependency boundaries, the four risk-triggered property-based
testing scenarios with recorded seed, and the differential testing strategy
including the Community authorization reference model against the Core PDP.

Related records: [ADR-M1-004](../../decisions/0016-principal-as-unified-community-actor.md),
[ADR-M1-005](../../decisions/0017-core-authorization-single-enforcement-point.md),
[ADR-M1-006](../../decisions/0018-community-owned-business-data-schema.md),
[ADR-M1-011](../../decisions/0023-community-modular-monolith-boundary.md) and
[ADR 0005](../../decisions/0005-openapi-contract-first-and-cross-engine-parity.md).

## Five-layer test system

| Layer | Question answered | Runs where | Determinism rule |
|---|---|---|---|
| Domain Tests | Are pure entities, invariants and state machines correct? | `crates/domain-community` unit and property tests, no database or HTTP | Fixed seed PBT where risk-triggered |
| Contract Tests | Do SQL, OpenAPI, JSON Schema, Rust DTOs, outbox envelopes and generated Zod agree? | `crates/contracts` tests plus `packages/api-client` differential | Same fixture corpus across engines, zero drift |
| Database Tests | Do PostgreSQL 19 constraints, RLS, triggers and locks enforce the model? | Real `postgres:19-alpine3.25` with fresh databases | Isolated temp database per test, no sleeps |
| Security Tests | Can cross-tenant, private, unauthorized or forged requests leak or write? | Real compiled server plus PostgreSQL 19 and real PEP/PDP | Assert exact status, code and zero row deltas |
| Architecture Tests | Do dependency, visibility and schema boundaries hold mechanically? | Cargo, `verify_contracts.py`, `compile_fail` doctests, source scans | Static checks fail closed on violation |

No layer uses mocks for Core PDP, RLS or PostgreSQL constraints. Test fixtures
may seed deterministic rows, but authorization decisions run through the real
Core PEP/PDP and database policies.

## Domain tests

Location: `crates/domain-community` (future M2), pure functions and property
tests with no IO.

Required coverage:

- Every entity invariant in [M1-03](M1-03-domain-model.md#aggregates-and-invariants):
  slug format and length, name/title/content bounds, principal kind and
  active status, settings hard caps, attachment hash format, report reason
  codes, notification read consistency.
- All six state machines (`CommunityStatus`, `CategoryStatus`, `TopicStatus`,
  `PostStatus`, `CommentStatus`, `ReportStatus`): legal transitions return the
  new state; every illegal pair returns `INVALID_STATE_TRANSITION`.
- Topic creation three-step rule in pure model terms: `initial_post_id` may be
  `None` only during construction and must be populated before returning the
  aggregate.
- Comment depth limit: a reply to a reply returns `COMMENT_REPLY_DEPTH_EXCEEDED`
  at domain validation.
- `CommunitySettings` `schema_version = 1` only, unknown fields rejected,
  limits within hard caps.
- Owner transfer rules: new owner must be active Space member; transfer cannot
  demote last owner; `created_by_principal_id` is immutable.
- Pagination cursor encoding/decoding round trip and rejection of wrong tag,
  wrong version, uppercase hex, non-v7 UUID, padding, and non-canonical
  trailing bits.

## Contract tests

Required contracts:

- **Core Gateway Port tests:** compile-time signature checks and contract
  tests against a real PostgreSQL transaction for all eight gateways defined
  in [M1-05](M1-05-core-integration-contracts.md#gateway-overview). Each
  gateway implementation is tested inside one `PgTenantTx` and with rollback
  assertions.
- **OpenAPI conformance:** every Community path, operation, parameter, request
  body, response body and error response matches the DTOs; all object schemas
  set `additionalProperties: false`; strictness matches Rust
  `#[serde(deny_unknown_fields)]` and generated Zod `.strict()`.
- **Outbox envelope contract:** each of the 15 events in
  [M1-07](M1-07-domain-events.md#event-catalog) validates against
  `EventEnvelope`, uses `event_version = 1`, `hop_count` in `0..=8`, strict
  `EventPayload` with only `entity_type`/`entity_id`/`operation`, and is
  accepted by the dispatcher decoder without dead-lettering.
- **RFC 9457 Problem contract:** all 19 business error mappings in
  [M1-08](M1-08-api-contracts.md#error-code-mapping) use one of the 10 frozen
  `ErrorCode` values, the correct HTTP status and a stable
  `urn:jixia:problem:<slug>` `type`; unknown JSON fields in `Problem` are
  rejected.
- **Contract codegen parity:** generated `@jixia/api-client` files match
  deterministic regeneration and strict Zod wrappers.

## Database tests

Location: `crates/kernel/tests` and PostgreSQL 19 integration scripts
`verify-community-rls.sql` / `verify-community-rls-mutation.sql` (future M2).

Required cases:

- Apply `core-schema.sql` and `migrations/0006_community_schema.sql` on
  `postgres:19-alpine3.25` with `ON_ERROR_STOP=1`.
- Verify 11 Community tables, zero `public` tables, `core.jixia_uuidv7`,
  `DEFAULT uuidv7()`, `TIMESTAMPTZ NOT NULL DEFAULT now()`, `UNIQUE (tenant_id,
  id)` on every table and the five named unique indexes:
  `uq_topic_initial_post`, `uq_community_slug`, `uq_category_slug`,
  `uq_reaction_unique`, `uq_follow_unique`.
- Composite FK rejection matrix: cross-tenant organization/space/principal,
  Topic with a Category from another Community, Post with a Topic from another
  Community, Comment with a Post from another Topic, Comment parent from
  another Post, moderation action report from another Community.
- Topic three-step creation: step 1 + step 3 with missing Post fails at commit
  with `23514` or `23503`; a second `is_initial_post = TRUE` Post for the same
  Topic fails unique index violation.
- Comment depth trigger rejects reply-to-reply with SQLSTATE `23514`.
- Soft delete CHECK rejects `status = 'deleted'` with null delete fields and
  rejects delete fields on non-deleted rows.
- `CommunitySettings` JSONB CHECK rejects non-object, missing
  `schema_version`, non-`1` schema version and invalid JSON shape; Rust parser
  rejects unknown keys and out-of-cap values.
- `ENABLE` and `FORCE ROW LEVEL SECURITY` plus one fail-closed
  `tenant_isolation` policy on all 11 tables; unset/empty tenant setting
  returns zero rows; cross-tenant INSERT/UPDATE fails with SQLSTATE `42501`.
- `REVOKE ALL FROM PUBLIC`, least-privilege grants for `jixia_app`,
  `moderation_actions` rejects UPDATE and DELETE with `42501` for `postgres`,
  `jixia_app` and table owner; role attributes remain `NOSUPERUSER` and
  `NOBYPASSRLS`.
- RLS mutation gate: weakening one Community policy to `WITH CHECK (true)`
  makes a cross-tenant INSERT succeed and the gate reports
  `mutation_detected = true`, then restore rejects again.
- Concurrency tests: 1,000 concurrent probes across tenants produce zero
  leakage; concurrent updates following L0 -> L1 -> L2 order compare
  `pg_stat_database.deadlocks` delta and SQLSTATE `40P01` markers, requiring
  zero delta; concurrent owner transfer with one winner leaves exactly one
  owner and consistent role assignments.
- `EXPLAIN (ANALYZE, BUFFERS)` on list queries uses tenant-prefixed indexes
  and shows no sequential scan on tenant tables.

## Security tests

Every scenario uses the real compiled server and PostgreSQL 19 with real
tokens, PEP/PDP and RLS. Cross-tenant and non-member responses are checked for
identical 404 body shape and zero existence leakage. The ten required
scenarios:

| # | Scenario | Expected result |
|---|---|---|
| S-01 | Cross-tenant read and write using a valid identifier from tenant B while authenticated in tenant A | Reads return `404 NOT_FOUND`; writes return `404 NOT_FOUND` or `403 FORBIDDEN` without creating rows; database RLS blocks any direct statement; zero rows modified |
| S-02 | Private Space Community accessed by a same-tenant non-member | Direct read and child resource reads return `404 NOT_FOUND` with generic detail; list responses omit the Community; no count leaks |
| S-03 | Unauthenticated request to every Community endpoint | `401 UNAUTHENTICATED` RFC 9457 Problem with `WWW-Authenticate`-compatible semantics; no data and no row writes |
| S-04 | Role privilege escalation by a `community_member` attempting profile update, category create/archive, member manage, report review or owner transfer | `403 FORBIDDEN` or `404 NOT_FOUND` where visibility hiding applies; no state change; PEP denial audit recorded once through `audit_pool` when resource is visible |
| S-05 | New comment, post or edit on a locked Topic by a non-moderator | `409 INVALID_STATE_TRANSITION` with `TOPIC_LOCKED` type; no rows inserted or updated; moderator action path remains allowed with proper capability |
| S-06 | Any write to an archived Community (topic, post, comment, reaction, follow, report, member or category) | `409 INVALID_STATE_TRANSITION` with `COMMUNITY_ARCHIVED` type or documented read-only rejection; zero writes; reads remain available per visibility |
| S-07 | Client sends forged `principal_id` or `tenant_id` in body, query, header or JWT-like claim | Values are ignored or rejected as `400 VALIDATION_FAILED`; authorization uses only authenticated session tenant and actor; cross-tenant rows untouched |
| S-08 | Hidden content accessed by a non-moderator versus a moderator with `community.moderation.execute` | Non-moderator direct read returns `404 NOT_FOUND`; list omits it; moderator moderation path can view and act; public endpoints stay hidden |
| S-09 | Cross-community ownership forgery: Topic with another Community's Category, Post with another Community's Topic, Comment with another Post, moderation action referencing another Community's report | Database composite FK or service validation rejects with `404 NOT_FOUND` or `409 CONFLICT`; zero rows written and no cross-community data modified |
| S-10 | Owner transfer closure and no-owner protection: valid transfer, non-member target, concurrent transfer, leave/suspend of last owner | Valid transfer commits atomically and demotes old owner to admin; invalid target rejected; concurrent loser receives `412 PRECONDITION_FAILED` or `409 CONFLICT`; any path that would remove the last active owner is rejected with `409 CONFLICT`; owner invariant holds after every request |

Additional security assertions:

- PEP `Deny` and `RequireApproval` roll back the main transaction and persist
  governance audit through `audit_pool`; Community handlers write zero
  duplicate denial audit rows.
- Agent high-risk capability requests return the approval-required flow and
  cannot commit business changes before approval.
- Forged `X-Tenant-Id` headers are ignored (Phase 1 rule).
- Response bodies, logs and audit rows never contain passwords, tokens, raw
  prompts, report detail or hidden content.
- **Cursor tampering:** replay a cursor with the wrong entity tag, a forged
  cross-tenant UUIDv7, uppercase hex, non-canonical base64url trailing bits, or
  a cursor pointing at a hidden row; each returns `400 VALIDATION_FAILED` or an
  empty page without leaking row existence or crossing tenants.
- **Idempotency concurrency:** two concurrent requests with the same key and
  body execute the side effect once (one replayed response), while the same key
  with a different body returns `409 IDEMPOTENCY_KEY_CONFLICT`; the digest
  conflict is asserted end to end through HTTP, not only at the store layer.

## Architecture tests

The six dependency boundary checks:

| # | Boundary | Enforcement |
|---|---|---|
| A-01 | `deny.toml` wrapper bans: `chrono` everywhere, `sqlx`/`jiff-sqlx` only in `jixia-kernel`, `axum` only in `jixia-server`, `tokio` only in allowed wrappers | `cargo deny check bans licenses` and `scripts/verify_contracts.py` checks |
| A-02 | Workspace member list and crate dependency allowlists: `crates/domain-community` only `{jixia-contracts, jixia-kernel-boundary, thiserror}` with no `sqlx`, `axum`, `tokio`, `serde_json`, `chrono` | `scripts/verify_contracts.py` extended in M2-00 when the crate is added; `cargo metadata` inspection test |
| A-03 | `compile_fail` doctests forbid raw connection repository calls and forged `TenantContext`/`TenantTxGuard` struct literals | `cargo test --doc --workspace`; Phase 1 has these in `crates/kernel-boundary/src/lib.rs:62-77,150-193` and `crates/kernel/src/tenant_tx.rs:90-101` |
| A-04 | `compile_fail` doctest forbids passing `DeniedAudit` into the allowed transaction path | `crates/kernel-boundary/src/lib.rs:204-228`; `cargo test --doc --workspace` |
| A-05 | `apps/server/src` must not reference `jixia_kernel::sqlx`; no raw SQL in handlers or Community routes | `scripts/verify_contracts.py` `check_server_sqlx_guard` (lines 2607-2612) and architecture scan test |
| A-06 | Cross-submodule isolation: no submodule imports another submodule's repository or table; Community code never reads another context's schema directly; no cross-schema views | Domain crate module boundary compile checks and a source scan in M2 CI; `crates/domain-community` cannot depend on `jixia-kernel` |

Additional boundary rules verified by architecture tests:

- `crates/domain-community` has `publish = false`, `#![forbid(unsafe_code)]`
  and inherits workspace lints.
- Community migrations are explicitly registered in
  `crates/kernel/src/migrations.rs`; no directory auto-discovery.
- `verify_contracts.py` Phase 1 locks remain unchanged in M1 and are extended
  intentionally in M2, not weakened.

## Property-based tests

Risk-triggered PBT uses `proptest` with fixed seed `0x004a_4958_4941` and
`cases = 1000` per property, matching the Phase 1 test baseline in
`docs/plan/phase-1-evidence.md`. Failing seeds are persisted in CI logs and
the randomly generated case is minimized; no sleep or time-based waits are
used. Four hit scenarios:

1. **State machine sequences:** for each of the six Community state machines,
   generate arbitrary action sequences over valid and invalid transition pairs;
   assert legal transitions return the next state, illegal pairs return
   `INVALID_STATE_TRANSITION`, terminal states never leave, and soft-delete
   status consistency holds after every step.
2. **Identifiers, settings and cursors:** generate 11 Community typed
   identifiers, `CommunitySettings` values and keyset cursors; assert parsing
   and serialization round-trip for valid values, strict rejection of unknown
   fields, wrong prefixes, UUIDv4/v6, uppercase hex, out-of-range bounds and
   non-canonical cursors, and stable re-encoding.
3. **Authorization, delegation and owner invariants:** generate role
   assignments, membership states, explicit allow/deny/require_approval
   policies and single-hop delegations; assert explicit deny priority,
   non-active principal denial, delegation attenuation
   `Effective(Grant) subseteq Effective(Delegator) intersect Grant.capabilities`,
   owner transfer never leaves an active Community with zero active owners,
   and `created_by_principal_id` never changes.
4. **Idempotency and dual-write safety:** generate request methods, route
   templates, path parameters and raw bodies; assert canonical digest
   determinism, same digest for equivalent inputs, different digest for
   changed body, `409 IDEMPOTENCY_KEY_CONFLICT` on mismatch, and atomic rollback
   leaves neither business rows, audit rows nor outbox rows behind.

All PBT properties run in `cargo test --workspace -- --nocapture` with
`PROPTEST_CASES=1000`. The workspace has 49 PBT properties: 40 print
`seed=0x004a_4958_4941 (319058102593)` and 9 in
`crates/kernel/tests/pbt_runtime.rs` print the equivalent decimal
`seed=319058102593`. Output must include those seed lines and `cases=1000`
evidence.

## Differential tests

Two differential axes are mandatory:

1. **Three-way contract differential:** Ajv 2020-12 JSON Schema, Rust serde
   and generated Zod v4 `.strict()` evaluate the same Community schema corpus
   of valid, invalid and boundary cases. The Community schemas and fixtures
   must follow the Phase 1 pattern (`packages/api-client/scripts/differential.ts`
   with 1,862 cases across 48 schemas at baseline). Acceptance is zero
   accept/reject mismatch across all three engines and matching rejection of
   unknown fields. `live_differential.ts` must cover every Community OpenAPI
   operation 1:1 once M2 adds endpoints.
2. **Authorization reference model differential:** a pure simplified
   Community authorization reference model (matrix and invariants from M1-06)
   is compared against the real Core PDP and PEP over generated
   `(principal_kind, principal_status, space_status, role, capability,
   resource_scope, policies, delegations, approval_config)` scenarios. The
   reference model is an oracle only in tests; production authorization uses
   Core PDP exclusively. Acceptance is identical three-state decisions
   (`Allow`, `Deny(reason)`, `RequireApproval`) and identical mapped HTTP
   status (`403` vs `404` for `SpaceDeleted`).

Differential runs must be deterministic, record case counts and fail on the
first mismatch with a minimized scenario; no tolerance for "known drift" is
allowed.

## Verification commands and gates

The Community implementation phase (M2-00 and M2) must keep these commands
green and add Community-specific cases to the existing suites:

```bash
python3 scripts/verify_contracts.py
python3 scripts/test_verify_contracts.py
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check bans licenses
PROPTEST_CASES=1000 cargo test --workspace -- --nocapture
pnpm --filter @jixia/api-client run gen
git diff --exit-code packages/api-client/src/generated
pnpm --filter @jixia/api-client run typecheck
pnpm --filter @jixia/api-client run test:differential
```

M1 itself runs the same commands without changing production code; the
documentation guardrails prove the 12 M1 docs, 12 ADRs, zero CJK, zero broken
links and anchors, and unchanged Phase 1 locks.

## Related documents

- [M1-03 Domain Model](M1-03-domain-model.md#state-machines)
- [M1-04 Database Design](M1-04-database-design.md#tenant-isolation-and-privileges)
- [M1-05 Core Integration Contracts](M1-05-core-integration-contracts.md#gateway-overview)
- [M1-06 Authorization Design](M1-06-authorization-design.md#role-permission-matrix)
- [M1-07 Domain Events](M1-07-domain-events.md#idempotent-consumption)
- [M1-08 API Contracts](M1-08-api-contracts.md#runtime-schema-validation)
- [M1-10 Architecture Review](M1-10-architecture-review.md#gap-closure-ledger)
