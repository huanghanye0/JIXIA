# JIXIA Foundation Specification v1.0

This document is the single entry point for JIXIA OS architecture. It connects
the ten foundation modules, twelve evidence-driven ADRs, executable contracts,
guardrails and the Phase 1 delivery plan. Read
[AGENTS.md](../AGENTS.md) first for mandatory engineering rules.

## 1. Product and scope

JIXIA OS is an authorization-first collaboration kernel for humans, AI agents
and services. Phase 0 freezes executable architecture contracts; Phase 1
delivers the runnable modular monolith.

- [Product vision](product/vision.md)
- [MVP scope](product/mvp-scope.md)

## 2. Locked business decisions D1-D6

| ID | Decision | Primary reference |
|---|---|---|
| D1 | Every human is created atomically with one non-deletable personal organization; `spaces.organization_id` is always `NOT NULL` | [ADR 0008](decisions/0008-personal-organization-and-public-space-boundaries.md) |
| D2 | `spaces.visibility` is `private`, `organization` or `public`; `public` is tenant-scoped, authenticated-only in Phase 1 | [ADR 0008](decisions/0008-personal-organization-and-public-space-boundaries.md) |
| D3 | PostgreSQL UUIDv7 storage plus typed prefixed external identifiers | [ADR 0007](decisions/0007-typed-prefixed-uuidv7-and-resource-ref.md) |
| D4 | Logical archival, retention windows, append-only audit and redaction | [ADR 0009](decisions/0009-archival-retention-and-audit-redaction.md) |
| D5 | Self-hosted idempotent bootstrap with `systemBearerAuth` provisioning boundary | [ADR 0010](decisions/0010-self-hosted-bootstrap-and-pre-auth-boundary.md) |
| D6 | Pre-provisioned main baseline and frozen four CI job names | This specification and CI |

Global baselines: every repository artifact is English-only; PostgreSQL 19
(`postgres:19-alpine3.25`) is the only database; `jiff` plus `jiff-sqlx` is the
only Rust time stack and `chrono` is permanently banned; there are zero lint or
type escape hatches.

## 3. The ten foundation modules

### Module 1: Product

- [MVP scope](product/mvp-scope.md)
- [Product vision](product/vision.md)

### Module 2: Domain entities and state machines

- [Tenant and Organization](domain/tenant-and-organization.md)
- [Principal and Credential](domain/principal.md)
- [Space, SpacePolicy and SpaceConfiguration](domain/space.md)
- [Membership, Roles and Role Assignments](domain/membership.md)
- [Resource references, identifiers, DelegationGrant and AgentRun](domain/resource-reference.md)

### Module 3: Domain overview

- [ER diagram, ownership chain, cardinalities and cross-table invariants](domain/overview.md)

### Module 4: Authorization and capability

- [PEP/PDP, three-state evaluation, delegation, trimming and seven traces](domain/authorization-and-capability.md)

### Module 5: Core architecture

- [Layering, workspace DAG, dependency bans, schema-per-context and ports](architecture/core-architecture.md)

### Module 6: Database contract

- [Database contract v1](architecture/database-v1.md)
- [Authoritative PostgreSQL 19 DDL](../contracts/database/v1/core-schema.sql)
- [Fail-closed FORCE RLS verification](../contracts/database/v1/verify-rls.sql)
- [RLS mutation gate](../contracts/database/v1/verify-rls-mutation.sql)

### Module 7: API and schemas

- [API contract v1](architecture/api-v1.md)
- [OpenAPI 3.1.0 contract](../contracts/openapi/v1/core-api.yaml)
- [Strict JSON Schema directory](../contracts/schemas/v1)
- [Boundary fixture corpus](../contracts/fixtures/boundary/cases.jsonl)

### Module 8: Cross-context contracts and RFC

- [Event contract](architecture/contracts/event-contract.md)
- [Agent contract](architecture/contracts/agent-contract.md)
- [Plugin contract (reserved)](architecture/contracts/plugin-contract.md)
- [RFC 0001: Phase 0 Core Boundaries and Contracts](rfc/0001-phase-0-core-boundaries-and-contracts.md)

### Module 9: Phase 1 plan and acceptance

- [Phase 1 task breakdown (Waves 0-4, P1-T01 to P1-T14)](plan/phase-1-task-breakdown.md)
- [Acceptance criteria (Layer A and Layer B)](plan/acceptance-criteria.md)

### Module 10: Engineering guardrails

- [Root AGENTS.md](../AGENTS.md)
- [AI agent guidelines](engineering/ai-agent-guidelines.md)
- [Repository README](../README.md)
- [Cargo workspace manifest](../Cargo.toml)
- [deny.toml](../deny.toml)
- [rust-toolchain.toml](../rust-toolchain.toml)
- [CI workflow](../.github/workflows/ci.yml)
- [Static guardrail script](../scripts/verify_contracts.py)

## 4. Executable artifacts

### Rust contract and boundary crates

- [crates/contracts manifest](../crates/contracts/Cargo.toml): zero runtime IO,
  production dependencies only `serde`, `jiff` and `uuid`; 17 identifier
  classes, eight state machines, PDP, event envelope and strict DTOs.
- [crates/kernel-boundary manifest](../crates/kernel-boundary/Cargo.toml):
  depends only on `jixia-contracts`; defines `TenantContext`, `SystemContext`,
  `TenantTxGuard`, `AuditChannel`, `DeniedAuditSink`, `Authorizer` and
  `OutboxWriter` with three `compile_fail` doctests.
- [crates/domain-events manifest](../crates/domain-events/Cargo.toml): pure
  outbox delivery policy, derived-event hop and causation rules, retention
  eligibility, consumer receipt grammar and error mapping; production
  dependencies are only `jixia-contracts`, `jixia-kernel-boundary` and
  `thiserror`.

### Client generation and three-way differential

- [packages/api-client manifest](../packages/api-client/package.json):
  dev-only TypeScript, Zod, Ajv and OpenAPI tooling; no UI framework.
- [Generated strict Zod schemas](../packages/api-client/src/generated/schemas.ts)
- [Generated OpenAPI TypeScript types](../packages/api-client/src/generated/openapi.d.ts)
- [Three-way differential runner](../packages/api-client/scripts/differential.ts)

### Fixtures and schemas

- [Strict JSON Schema directory](../contracts/schemas/v1): 48 Draft 2020-12
  documents, every object with `additionalProperties: false`.
- [Boundary corpus](../contracts/fixtures/boundary/cases.jsonl): 1,862
  deterministic cases across 48 schemas covering timestamps, whitespace,
  unknown fields, omitted optional fields, cross-field invariants, tagged
  unions, enums, hop count, max depth and UUID variants.
- Valid and invalid sample directories live under
  `contracts/fixtures/valid` and `contracts/fixtures/invalid`.

## 5. Identifier and timestamp summary

Seventeen identifier classes use prefixed RFC 9562 UUIDv7 values:
`tnt_` (TenantId), `org_` (OrganizationId), `usr_`/`agt_`/`svc_`
(PrincipalId), `crd_` (CredentialId), `spc_` (SpaceId), `mbr_`
(MembershipId), `pol_` (SpacePolicyId), `cfg_` (SpaceConfigId), `rol_`
(RoleId), `prm_` (PermissionId), `asn_` (RoleAssignmentId), `del_`
(DelegationGrantId), `res_` (ResourceId), `aud_` (AuditLogId), `evt_`
(EventId), `apr_` (ApprovalRequestId) and `run_` (AgentRunId). Full mapping is
in [resource-reference.md](domain/resource-reference.md).

Timestamps are canonical RFC 3339 UTC `Z`, year range 0001 to 9999, bounded by
the `jiff::Timestamp` representable UTC ceiling
`9999-12-30T22:00:00.999999999Z`. Offsets, lowercase `z`, leap seconds,
invalid calendar dates and whitespace are rejected identically by Rust, JSON
Schema and Zod.

## 6. ADR index

| ADR | Decision | Evidence anchor |
|---|---|---|
| [0001](decisions/0001-modular-monolith-and-tech-stack.md) | Modular monolith, Rust/Axum/Tokio/SQLx/PG19/`jiff`/TanStack Start | 1,000 concurrent probes, 0.209ms/0.500ms authorization, `PoolTimedOut` audit reproduction |
| [0002](decisions/0002-multi-tenant-quad-defense-isolation.md) | `TenantTx` typestate + `SET LOCAL` + PG19 FORCE RLS + composite FKs | 1,000 concurrent zero-leak probes and mutation gate |
| [0003](decisions/0003-hybrid-authorization-and-two-stage-security-trimming.md) | Hybrid structured authorization and two-stage security trimming | `EXPLAIN ANALYZE` 0.209ms and 0.500ms; pure ReBAC rejected |
| [0004](decisions/0004-bidirectional-audit-channels-and-dedicated-audit-pool.md) | Allowed same-transaction audit; Denied/RequireApproval dedicated `audit_pool` | Saturated primary pool `PoolTimedOut` deadlock reproduction |
| [0005](decisions/0005-openapi-contract-first-and-cross-engine-parity.md) | OpenAPI 3.1 contract-first and strict cross-engine parity | `utoipa` five measured hard flaws; experiment D Zod/UTC drift |
| [0006](decisions/0006-bounded-context-enforcement.md) | Schema-per-bounded-context, Port Traits, `cargo-deny` wrappers | Experiment E boundary evidence |
| [0007](decisions/0007-typed-prefixed-uuidv7-and-resource-ref.md) | Typed prefixed UUIDv7 and `ResourceRef` | Experiment D cross-engine drift and strict corpus |
| [0008](decisions/0008-personal-organization-and-public-space-boundaries.md) | Personal organization (D1) and tenant-scoped public spaces (D2) | 1,000 concurrent tenant probes; SQL constraints |
| [0009](decisions/0009-archival-retention-and-audit-redaction.md) | Archival, retention and redaction (D4) | `PoolTimedOut` audit evidence and SQLSTATE 42501 checks |
| [0010](decisions/0010-self-hosted-bootstrap-and-pre-auth-boundary.md) | Self-hosted bootstrap (D5) and pre-auth boundary | 1,000 concurrent probes; experiment E; four-operation whitelist |
| [0011](decisions/0011-outbox-dispatch-and-retention.md) | Embedded outbox dispatch, consumer receipts, retry/dead-letter and 30-day retention | 1,000-case pure PBT; PostgreSQL 19 SKIP LOCKED and zero deadlock deltas; EXPLAIN index evidence |
| [0012](decisions/0012-audit-retention-and-phase1-hardening.md) | Privileged 365-day audit hot retention, deterministic archives and Phase 1 hardening | PostgreSQL 19 trigger `42501`, FORCE RLS mutation gate, `EXPLAIN (ANALYZE, BUFFERS)` index evidence, zero deadlock delta and 1,000-case PBT |

Full ADR index: [docs/decisions/README.md](decisions/README.md) and
[template](decisions/0000-template.md).

## 7. Phase 1 kickoff navigation

| Wave | Tasks | Start with |
|---|---|---|
| Wave 0: runtime foundation | P1-T01 workspace and migrations, P1-T02 `TenantTx` and RLS binding, P1-T03 auth, P1-T04 system bootstrap | [P1-T01](plan/phase-1-task-breakdown.md#p1-t01-workspace-runtime-bootstrap-and-migration-pipeline) |
| Wave 1: identity and spaces | P1-T05 organizations and principals, P1-T06 memberships and roles, P1-T07 spaces and policies | [P1-T05](plan/phase-1-task-breakdown.md#p1-t05-organizations-and-principals-lifecycle) |
| Wave 2: authorization and audit | P1-T08 PDP and delegation, P1-T09 PEP and trimming, P1-T10 audit channels, P1-T11 resource registry | [P1-T08](plan/phase-1-task-breakdown.md#p1-t08-pdp-kernel-and-delegation-evaluation) |
| Wave 3: interface and delivery | P1-T12 full HTTP contract, P1-T13 outbox dispatcher | [P1-T12](plan/phase-1-task-breakdown.md#p1-t12-full-http-contract-implementation) |
| Wave 4: hardening | P1-T14 E2E, property, differential, security and load acceptance | [P1-T14](plan/phase-1-task-breakdown.md#p1-t14-end-to-end-hardening-and-acceptance-evidence) |

Acceptance is defined in [acceptance-criteria.md](plan/acceptance-criteria.md):
Layer A Phase 0 completeness and Layer B Phase 1 runnable behavior.

## 8. Mandatory commands

```bash
# 1. Rust formatting, Clippy, bans and licenses
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check bans licenses

# 2. Workspace tests: compile_fail doctests, PBT (1,000 cases/property), OpenAPI conformance, fixture parity
PROPTEST_CASES=1000 cargo test --workspace -- --nocapture

# 3. PostgreSQL 19 schema, fail-closed RLS and mutation gate
docker run -d --name jixia-verify-pg19 -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=jixia_verify postgres:19-alpine3.25
docker exec -i jixia-verify-pg19 psql -U postgres -d jixia_verify -v ON_ERROR_STOP=1 < contracts/database/v1/core-schema.sql
docker exec -i jixia-verify-pg19 psql -U postgres -d jixia_verify -v ON_ERROR_STOP=1 < contracts/database/v1/verify-rls.sql
docker exec -i jixia-verify-pg19 psql -U postgres -d jixia_verify -v ON_ERROR_STOP=1 < contracts/database/v1/verify-rls-mutation.sql
docker rm -f jixia-verify-pg19

# 4. OpenAPI, TypeScript/Zod generation, zero drift, strict typecheck and three-way differential
pnpm install --no-frozen-lockfile
pnpm --filter @jixia/api-client run gen
git diff --exit-code packages/api-client/src/generated
pnpm --filter @jixia/api-client run typecheck
pnpm --filter @jixia/api-client run test:differential

# 5. Repository guardrails
python scripts/verify_contracts.py
```

## 9. Glossary

| Term | Meaning |
|---|---|
| Tenant | Outermost isolation boundary; all core rows belong to one tenant |
| Personal organization | Non-deletable one-to-one organization created with each human principal |
| Principal | Human (`usr_`), agent (`agt_`) or service (`svc_`) actor |
| Space | Collaboration container inside an organization |
| Tenant-scoped public | `public` visibility readable only by authenticated active principals of the same tenant |
| Capability | Three-segment permission identifier validated by regex |
| PDP | Policy Decision Point; pure three-state evaluator |
| PEP | Policy Enforcement Point; binds tenant transaction, calls PDP and enforces |
| Explicit deny | `deny` policy that overrides allow and require_approval |
| RequireApproval | Decision state that blocks high-risk or agent actions until approved |
| Two-stage security trimming | Stage 1 SQL/RLS list filtering plus stage 2 per-object PDP check |
| Delegation attenuation | `Effective(Grant) subseteq Effective(Delegator) intersect Grant.capabilities` with `max_depth = 1` |
| Allowed audit | Audit record committed atomically inside the business transaction |
| Dedicated audit pool | Independent pool (`audit_pool`) for denied and approval-gated audit records |
| Outbox | Transactional event table with correlation, causation and `hop_count <= 8` |
| Fail-closed | Unset or empty `app.current_tenant_id` yields zero rows and rejects writes |
| Mutation gate | Test proving a weakened RLS policy is detected and restored |
