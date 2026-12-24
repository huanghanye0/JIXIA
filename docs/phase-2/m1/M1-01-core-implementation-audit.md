# M1-01: Core Implementation Audit

## Deliverables and scope

This document records Task M1-01 evidence verification for the Phase 2 M1
Community Domain Foundation baseline. It audits the workspace, CI and static
guardrail baseline, the nine Phase 1 Core subsystems with real `file:line`
references, the ten gaps or constraints `G-01` through `G-10`, and the
explicit M2-00 Core Prerequisites list. No production code is changed.

Baseline: `origin/main` at
`cfb903b9ac94d21778f4743cccb5a87be314b052ec8292ddc9899be36eea1052`.

## Baseline verification

Verified before M1 edits against the frozen baseline working tree:

- `git rev-parse HEAD` equals
  `cfb903b9ac94d21778f4743cccb5a87be314b052ec8292ddc9899be36eea1052`.
- `Cargo.toml:3-14` lists ten workspace members: `crates/contracts`,
  `crates/kernel-boundary`, `crates/domain-identity`, `crates/domain-space`,
  `crates/domain-authz`, `crates/domain-audit`, `crates/domain-resources`,
  `crates/domain-events`, `crates/kernel`, `apps/server`.
- `Cargo.toml:50-55` sets workspace lints `unsafe_code = "forbid"` and
  `unused_must_use = "deny"`; `rust-toolchain.toml:1-3` pins `stable` with
  `rustfmt` and `clippy`.
- `deny.toml:1-28` bans `chrono` globally and restricts `sqlx` to
  `jixia-kernel` with the `jiff-sqlx` adapter exception (`deny.toml:7`),
  `jiff-sqlx` to `jixia-kernel` (`deny.toml:8`), `axum` to `jixia-server`, and
  `tokio` to an explicit wrapper allowlist (`deny.toml:5-11`).
- `package.json:1-6` and `pnpm-workspace.yaml:1-4` define the single pnpm
  package scope `packages/*`, currently `packages/api-client` with generated
  OpenAPI types and strict Zod v4 schemas.
- `MIGRATION_0001_SQL` through `MIGRATION_0005_SQL` are embedded in
  `crates/kernel/src/migrations.rs:11-56`; migrations are an explicit list,
  not directory auto-discovery.
- The M1 baseline documentation contains the 17-table frozen core schema and
  the Phase 1 evidence record; new M1 docs and ADRs are additive only.

## Workspace and CI baseline

- **Workspace:** ten members; contract crates depend only on `serde`, `jiff`,
  `uuid` (`crates/contracts`) and `jixia-contracts`
  (`crates/kernel-boundary`). The six `crates/domain-*` crates are IO-free
  with allowed dependencies `{jixia-contracts, jixia-kernel-boundary,
  thiserror}`. `jixia-kernel` is the only SQLx consumer; `jixia-server` is the
  only Axum consumer.
- **CI jobs:** `.github/workflows/ci.yml` defines exactly five jobs:
  `rust-contracts-and-deny` (lines 13-38), `postgres19-rls-verify` (lines
  40-86), `openapi-ts-zod-parity` (lines 88-116), `spec-static-guardrails`
  (lines 118-134) and `wave0-runtime-integration` (lines 136-211). All use
  PostgreSQL `postgres:19-alpine3.25` where applicable and manual SHA-256
  checkout.
- **Static guardrails:** `scripts/verify_contracts.py` locks the following
  symbols. Line numbers in this audit refer to the **post-M1 guardrail sync**
  tree (the tree produced by this PR); on the frozen baseline
  `cfb903b9` the symbols after the ADR list are 27 lines lower.
  - 17 exact `core` tables (`EXPECTED_TABLES`, line 19) and zero `public`
    tables;
  - 19 ID prefixes (`EXPECTED_PREFIXES`, line 39);
  - ten workspace members (`EXPECTED_WORKSPACE_MEMBERS`, line 177);
  - five CI job names (`EXPECTED_CI_JOBS`, line 200);
  - ten frozen `ErrorCode`s (`EXPECTED_ERROR_CODES`, line 208);
  - OpenAPI counts 43 paths, 62 operations, 36 mutating operations
    (`EXPECTED_OPENAPI_PATHS` at line 223 and following).
- **Language and link gates:** `check_language_and_db_tag`
  (`scripts/verify_contracts.py:537-555`) scans every text file for CJK
  characters and forbidden database tags; `check_markdown_links`
  (`scripts/verify_contracts.py:612-635`) checks every Markdown relative link
  and `#anchor` against `slugify_heading` (`scripts/verify_contracts.py:568-577`).
- **Testing baseline:** fixed-seed `proptest` runs with seed
  `0x004a_4958_4941` and 1,000 cases; three-way Ajv/Rust/Zod differential and
  live differential; PostgreSQL 19 RLS and mutation gates. Phase 1 results in
  `docs/plan/phase-1-evidence.md` record `ALL RLS CHECKS PASSED`,
  `ALL RLS MUTATION GATE CHECKS PASSED`, `THREE_WAY_DIFFERENTIAL_OK` and
  `NEGATIVE_GUARDRAIL_SUITE_OK`.

## Core subsystem audit

### Tenant

- `core.tenants` (`contracts/database/v1/core-schema.sql:17-26`): UUIDv7 PK,
  unique slug, name, `status IN ('active','suspended','archived')`,
  `allow_self_registration`, timestamps, `version >= 1`.
- Tenant binding uses `TenantContext` with private fields
  (`crates/kernel-boundary/src/lib.rs:78-100`) and `PgTenantTx::begin`, which
  sets `app.current_tenant_id` transaction-locally and verifies it
  (`crates/kernel/src/tenant_tx.rs:108-127`).
- Authentication derives tenant and actor from the session token, never from
  `X-Tenant-Id` (`apps/server/src/middleware.rs:26-46`).

### Organization

- `core.organizations` (`contracts/database/v1/core-schema.sql:50-75`) has
  `organization_kind IN ('personal','standard')`, nullable
  `owner_principal_id` with a personal-organization CHECK, composite tenant FKs
  and a partial unique index on `(tenant_id, owner_principal_id)` for personal
  organizations (`contracts/database/v1/core-schema.sql:72-74`).
- Organization role membership is in `core.organization_memberships`
  (`contracts/database/v1/core-schema.sql:101-116`) with
  `member_role IN ('owner','admin','member')`.

### Principal

- `core.principals` (`contracts/database/v1/core-schema.sql:29-45`) stores
  `kind IN ('human','agent','service')`, optional email with a partial unique
  index (`contracts/database/v1/core-schema.sql:42-44`), and
  `status IN ('active','suspended','revoked')`.
- Typed identifier prefixes `usr_`, `agt_`, `svc_` parse into one
  `PrincipalId` carrying `PrincipalKind`
  (`crates/contracts/src/id.rs:62-84,222-262`); `UserId` does not exist.
- `crates/domain-identity/src/session.rs:30-90` parses the opaque
  `jxk_<32-hex-tenant>.<43-b64url>` session token; authenticated sessions are
  represented by `AuthenticatedSession` (`crates/kernel/src/auth/mod.rs:36-41`).

### Space

- `core.spaces` (`contracts/database/v1/core-schema.sql:124-140`) requires
  `organization_id NOT NULL`, has
  `visibility IN ('private','organization','public')`,
  `status IN ('active','archived','deleted')`, `deleted_at`,
  `UNIQUE (tenant_id, id)` and `UNIQUE (tenant_id, organization_id, slug)`.
- Space service functions are in `crates/kernel/src/space_service.rs`
  (`create_space` at line 360, `get_space` at 472, `update_space` at 508,
  `transition_space` at 621). Row locks use `FOR NO KEY UPDATE`
  (`crates/kernel/src/space_service.rs:123,138`) or `FOR SHARE`
  (`crates/kernel/src/space_service.rs:156`).
- The frozen `SpaceStatus` state machine is defined in
  `crates/contracts/src/state.rs:78-85`.

### Membership

- `core.space_memberships` (`contracts/database/v1/core-schema.sql:148-170`)
  has only `status` (`invited|active|suspended|left|revoked`) and **no role
  column**.
- Space roles are `core.roles` rows with `scope_kind = 'space'`
  (`contracts/database/v1/core-schema.sql:213-237`), assigned through
  `core.principal_role_assignments`
  (`contracts/database/v1/core-schema.sql:272-302`).
- Structural capability derivation reads tenant-admin, organization role and
  active Space membership in `crates/domain-authz/src/structural.rs:103-149`;
  the PDP loads those values in `crates/kernel/src/pdp.rs:208-245`.

### Authorization

- Pure contracts: `Decision::{Allow,Deny,RequireApproval}` and
  `DenyReason::{PrincipalNotActive,SpaceDeleted,ExplicitDeny,CapabilityNotGranted}`
  in `crates/contracts/src/authz.rs:11-24`; evaluation order and explicit-deny
  precedence are in `crates/contracts/src/authz.rs:115-161`.
- Three-segment capability validation is in
  `crates/contracts/src/primitives.rs:73-82`; the 45-entry static catalog is
  in `crates/domain-authz/src/catalog.rs:10-281`.
- Core PEP `enforce_pep` (`crates/kernel/src/pdp.rs:534-560`) rolls back the
  main transaction on `Deny` or `RequireApproval` and persists governance
  audit through the dedicated `audit_pool` via `PgGovernanceAuditSink`
  (`crates/kernel/src/audit.rs:101-131`, `crates/kernel/src/pdp.rs:584-636`).
- Agent high-risk `RequireApproval` synthesis is in
  `crates/domain-authz/src/pdp.rs:64-76` and `crates/kernel/src/pdp.rs:481-497`.
- Single-hop delegation attenuation is in
  `crates/contracts/src/authz.rs:68-113` and
  `crates/domain-authz/src/pdp.rs:18-29`.
- List pagination uses `BatchPdpEvaluator` (`crates/kernel/src/pdp.rs:789-1290`)
  plus `ChunkedVisiblePage` (`crates/domain-authz/src/pdp.rs:78-113`).

### Resource

- `core.resources` (`contracts/database/v1/core-schema.sql:335-367`) stores
  `resource_kind` checked against `^[a-z][a-z0-9_]*$` with length at most 64
  (`contracts/database/v1/core-schema.sql:338`), `resource_scope`, nullable
  `organization_id`/`space_id`, `display_name`, `status`, `version` and
  composite FKs.
- `ResourceKind` is a validated string newtype, not a closed enum
  (`crates/contracts/src/primitives.rs:95-97,109`); the eight Community kinds
  need no Core schema change.
- Resource service functions are in `crates/kernel/src/resource_service.rs`
  (`create_resource` at line 279, `get_resource` at 416, `resolve_resource` at
  463, `list_resources` at 195). `create_resource` currently begins its own
  transaction.

### AuditLog

- `core.audit_logs` (`contracts/database/v1/core-schema.sql:369-407`) stores
  `occurred_at`, actor and optional `delegated_by_principal_id`, action,
  `resource_kind`, nullable `resource_id`, `decision`, `reason_code`,
  `correlation_id` and optional `event_id`; it has **no metadata JSONB
  column**.
- Append-only protection: privileges revoke `UPDATE`/`DELETE` from `jixia_app`
  (`contracts/database/v1/core-schema.sql:459`), trigger
  `audit_logs_append_only` rejects mutation with SQLSTATE `42501`
  (`contracts/database/v1/core-schema.sql:397-407`), and
  `migrations/0005_wave4_audit_retention.sql:9-25` permits only privileged
  retention deletes older than 365 days.
- `record_allowed_write_attributed`
  (`crates/kernel/src/outbox/repository.rs:68-107`) writes the allow audit row
  and the paired outbox row atomically.
- `GET /api/v1/audit-logs` projects `resource_id` only when
  `resource_kind == "resource"` (`crates/domain-audit/src/lib.rs:100-117`).

### OutboxEvent

- `core.outbox_events` (`contracts/database/v1/core-schema.sql:410-435`)
  enforces two-segment lowercase snake_case `event_type` (line 413),
  `event_version >= 1`, `hop_count` in `0..=8`, `status IN
  ('pending','dispatched','dead_letter')`, `attempts >= 0` and an actor FK.
- `crates/contracts/src/events.rs:7-74` defines `MAX_EVENT_HOP_COUNT = 8`,
  closed `EntityType` (15 variants), closed `EventOperation` (5 variants),
  strict `EventPayload` with `#[serde(deny_unknown_fields)]` and the strict
  `EventEnvelope`.
- Repository insertion is `insert_outbox_event`
  (`crates/kernel/src/outbox/repository.rs:30-57`), derived events use
  `enqueue_derived_event` (`crates/kernel/src/outbox/repository.rs:109-210`),
  dispatcher logic is in `crates/kernel/src/outbox/dispatcher.rs`, and
  consumer idempotency is `try_claim_consumer_receipt`
  (`crates/kernel/src/outbox/consumer.rs:5-25`) over
  `runtime.outbox_consumer_receipts`
  (`migrations/0004_wave3_outbox_dispatch.sql:9-37`).

## Gap and constraint register

| ID | Area | M1 draft proposal | Phase 1 baseline evidence | Severity | M1 resolution |
|---|---|---|---|---|---|
| G-01 | Capability naming | Two-segment actions such as `community.read` | `CapabilityId` and DB CHECK require three lowercase segments (`crates/contracts/src/primitives.rs:73-82`, `contracts/database/v1/core-schema.sql:180,243`) | Blocker | 25 capabilities use `community.<resource>.<verb>`; two-segment names appear only in a mapping column in M1-06 |
| G-02 | Outbox event naming and payload | PascalCase events such as `CommunityCreated` with rich payload | `core.outbox_events.event_type` requires two-segment snake_case (`contracts/database/v1/core-schema.sql:413`); `EventPayload` is strict with only `{entity_type, entity_id, operation}` and closed enums (`crates/contracts/src/events.rs:9-45`) | Blocker | 15 events use two-segment snake_case; M2-00 extends `EntityType`, `EventOperation`, `AnyEntityId`; payload stays strict |
| G-03 | Membership roles | Community roles on `core.space_memberships` | That table has no role column (`contracts/database/v1/core-schema.sql:148-170`); roles live in `core.roles` + `core.principal_role_assignments` (`contracts/database/v1/core-schema.sql:213-302`) | Blocker | Membership stays in Core; four Community roles become Space-scoped `core.roles` plus assignments; `jixia_app` gains a M2-00 `DELETE` grant on `core.principal_role_assignments`, and the PDP counts Space assignments only for active memberships |
| G-04 | Shared transaction and SQLx wrappers | Domain and infrastructure share one transaction directly | `sqlx` wrapper locked to `jixia-kernel` (`deny.toml:5-11`); `PgTenantTx::executor` is `pub(crate)` (`crates/kernel/src/tenant_tx.rs:140`); `create_space` and `create_resource` open their own transactions (`crates/kernel/src/space_service.rs:360`, `crates/kernel/src/resource_service.rs:279`) | Blocker | IO-free `crates/domain-community`; SQLx adapters in `crates/kernel/src/community/`; M2-00 extracts `space_service`, `resource_service`, `membership_service` and `rbac_service` `*_in_tx` helpers |
| G-05 | Error envelope, codes and pagination | `{data, meta}`, `has_more`, custom error envelopes and domain error codes | Phase 1 uses RFC 9457 `Problem` (`crates/contracts/src/http_dto.rs:38-54`), 10 frozen `ErrorCode`s (lines 14-27), `ListResponse { items, next_cursor? }` (`crates/contracts/src/pagination.rs:255-261`) and `Idempotency-Key` | Blocker | M1-08 maps 19 business errors to `{status, code, type}` over the 10 frozen codes and defines keyset `next_cursor` |
| G-06 | Language, ADR numbering and template | Chinese docs and standalone `ADR-M1-*` sequence | Zero CJK enforced by `scripts/verify_contracts.py:537-555`; ADRs are sequential under `docs/decisions/` with six mandatory sections | High | 100 percent English docs; ADRs `0013` to `0024` with `M1 Reference` and `Related ADRs`; `docs/decisions/README.md` updated |
| G-07 | Space discriminator | `kind` or `space_type` on `core.spaces` | `core.spaces` has no such column and `core` is frozen at 17 tables (`contracts/database/v1/core-schema.sql:124-140`) | Medium | `community.communities.space_id` with `UNIQUE (tenant_id, space_id)` and composite FK; Space is not altered |
| G-08 | Audit metadata and resource projection | Rich audit metadata and typed resource projection | `core.audit_logs` has no metadata column; audit projection returns `resource_id` only for `resource_kind = 'resource'` (`crates/domain-audit/src/lib.rs:100-117`) | Medium | No metadata dependency; normalized audit columns; Community registers `core.resources` with eight kinds and documents projection limits |
| G-09 | Correlation and trace propagation | Request identifier propagated through response, audit and outbox | `Problem.trace_id` is hardcoded `None` (`apps/server/src/problem.rs:171`); correlation ids are generated at write points (`crates/kernel/src/outbox/repository.rs:76`) | Low | Registered as M2-00 Prerequisites P3 (request correlation id through session, trace, audit, outbox) |
| G-10 | Frozen Phase 1 counts | Future M2 adds crates, prefixes, tables, migrations and endpoints | `scripts/verify_contracts.py` locks 17 core tables, ten workspace members, 19 prefixes, OpenAPI 43/62/36 counts and five CI jobs | Info | M1 changes no code, migration, contract, Cargo/deny file or CI job; all Phase 1 locks remain untouched |

## M2-00 Core prerequisites

The following Core changes are explicitly required before M2 implementation.
M1 only documents them and makes no code change.

1. **Shared-transaction Core service helpers:**
   - Extract
     `space_service::{create_space_in_tx, update_space_visibility_in_tx,
     transition_space_in_tx}`,
     `resource_service::{register_resource_in_tx, update_resource_status_in_tx}`,
     `membership_service::{ensure_active_membership_in_tx, leave_space_in_tx}`
     and `rbac_service::{ensure_space_role_in_tx, bind_role_permissions_in_tx,
     assign_space_role_in_tx, revoke_role_assignment_in_tx}` accepting
     `&mut PgTenantTx<'_>` inside `jixia-kernel` while keeping
     `PgTenantTx::executor` `pub(crate)` and keeping `deny.toml` wrappers
     unchanged. `create_space_in_tx` also inserts the default
     `core.space_configurations` row; helpers are pure persistence and do not
     write audit or outbox rows.
   - Existing public service functions must delegate to the helpers so Phase 1
     HTTP behavior, audit and outbox rows remain identical.
   - Contract drafts: [M1-05 P1](M1-05-core-integration-contracts.md#p1-shared-transaction-core-services).

2. **Contract identifier, event and cursor extensions:**
   - Add 11 typed Community identifiers to `crates/contracts/src/id.rs` with
     prefixes `com_`, `cat_`, `top_`, `pst_`, `cmt_`, `rct_`, `flw_`, `att_`,
     `rpt_`, `mod_`, `ntf_` (40-character `xxx_<uuidv7>`), extending
     `AnyEntityId` from 19 to 30 allowed prefixes.
   - Extend `EntityType` with 11 Community variants and `EventOperation` with
     `Published`, `Edited`, `Locked`, `Added` while keeping `event_type`
     strictly two-segment snake_case.
   - Extend `CursorEntity` with 11 Community tags `com`, `cat`, `top`, `pst`,
     `cmt`, `rct`, `flw`, `att`, `rpt`, `mod`, `ntf`.
   - Update JSON Schema, fixtures, generated Zod and OpenAPI counts in the
     same M2-00 contract change; maintain zero-drift differential.
   - Contract drafts: [M1-05 P2](M1-05-core-integration-contracts.md#p2-contract-enum-identifier-and-cursor-extensions).

3. **Request correlation propagation:**
   - Add `correlation_id: UuidString` to `AuthenticatedSession`
     (`crates/kernel/src/auth/mod.rs:36-41`), generated once per request in
     middleware from a UUIDv7 (never from an untrusted client header).
   - Populate `Problem.trace_id` (`apps/server/src/problem.rs:171`), thread
     the value into `core.audit_logs.correlation_id` and
     `core.outbox_events.correlation_id` for allowed, denied and approval
     paths.
   - Contract drafts: [M1-05 P3](M1-05-core-integration-contracts.md#p3-correlation-identifier-propagation).

4. **Authorization and role plumbing:**
   - Add the M2-00 migration grant
     `GRANT DELETE ON core.principal_role_assignments TO jixia_app;` and
     assert it in `verify-rls.sql`. Without it `revoke_space_role`, member
     removal and the owner-transfer demotion fail with SQLSTATE `42501`.
   - Harden the PDP space-scope explicit RBAC lookup so
     `core.principal_role_assignments` counts only while the matching
     `core.space_memberships.status = 'active'`; otherwise a removed member
     keeps the role capabilities.
   - Register the 25 three-segment Community capabilities in
     `crates/domain-authz/src/catalog.rs` and add `community.profile.read` to
     the public-Space/active-member structural read set; scope
     `community.notification.read` to the recipient.
   - Bind the registered capabilities to the four `community_*` roles through
     `core.permissions` and `core.role_permissions` in the same transaction
     that creates the roles.
   - Contract drafts:
     [M1-05 P4](M1-05-core-integration-contracts.md#p4-authorization-and-role-plumbing).

Acceptance for all four prerequisite groups is recorded in
[M1-10 Architecture Review](M1-10-architecture-review.md#m2-00-prerequisite-risk-list):
existing Phase 1 tests remain green, no Phase 1 lock is weakened, and each
prerequisite arrives with its own integration and negative tests.

## Related documents

- [README](README.md)
- [M1-02 Domain Boundary](M1-02-domain-boundary.md#bounded-context-definition)
- [M1-04 Database Design](M1-04-database-design.md#schema-and-logical-mapping)
- [M1-05 Core Integration Contracts](M1-05-core-integration-contracts.md#m2-00-core-prerequisites-interfaces)
- [M1-10 Architecture Review](M1-10-architecture-review.md#gap-closure-ledger)
- [M1-12 Acceptance Report](M1-12-acceptance-report.md#definition-of-done-summary)
