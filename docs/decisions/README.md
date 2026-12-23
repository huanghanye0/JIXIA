# Architecture Decision Records

Every significant architecture decision in JIXIA OS is recorded as an ADR using
the template in [0000-template.md](0000-template.md). Each accepted ADR
contains Status, Context, Decision, Consequences, Evidence and Alternatives.
Evidence references the architecture experiments and measured observations; no
numbers are invented.

| ADR | Title | Status |
|---|---|---|
| [0001](0001-modular-monolith-and-tech-stack.md) | Modular Monolith and Tech Stack | Accepted |
| [0002](0002-multi-tenant-quad-defense-isolation.md) | Multi-Tenant Quad Defense Isolation | Accepted |
| [0003](0003-hybrid-authorization-and-two-stage-security-trimming.md) | Hybrid Authorization and Two-Stage Security Trimming | Accepted |
| [0004](0004-bidirectional-audit-channels-and-dedicated-audit-pool.md) | Bidirectional Audit Channels and Dedicated Audit Pool | Accepted |
| [0005](0005-openapi-contract-first-and-cross-engine-parity.md) | OpenAPI Contract-First and Cross-Engine Parity | Accepted |
| [0006](0006-bounded-context-enforcement.md) | Bounded Context Enforcement | Accepted |
| [0007](0007-typed-prefixed-uuidv7-and-resource-ref.md) | Typed Prefixed UUIDv7 and ResourceRef | Accepted |
| [0008](0008-personal-organization-and-public-space-boundaries.md) | Personal Organization and Public Space Boundaries | Accepted |
| [0009](0009-archival-retention-and-audit-redaction.md) | Archival, Retention and Audit Redaction | Accepted |
| [0010](0010-self-hosted-bootstrap-and-pre-auth-boundary.md) | Self-Hosted Bootstrap and Pre-Auth Boundary | Accepted |
| [0011](0011-outbox-dispatch-and-retention.md) | Transactional Outbox Dispatch and Retention | Accepted |
| [0012](0012-audit-retention-and-phase1-hardening.md) | Privileged Audit Retention and Phase 1 Hardening | Accepted |
| [0013](0013-community-bounded-context.md) | Community Bounded Context | Accepted |
| [0014](0014-community-space-one-to-one-mapping.md) | Community to Space One-to-One Mapping | Accepted |
| [0015](0015-community-delegates-membership-to-core.md) | Community Delegates Membership to Core | Accepted |
| [0016](0016-principal-as-unified-community-actor.md) | Principal as the Unified Community Actor | Accepted |
| [0017](0017-core-authorization-single-enforcement-point.md) | Core Authorization as the Single Enforcement Point | Accepted |
| [0018](0018-community-owned-business-data-schema.md) | Community-Owned Business Data Schema | Accepted |
| [0019](0019-separate-topic-post-comment-aggregates.md) | Separate Topic, Post and Comment Aggregates | Accepted |
| [0020](0020-bounded-community-settings-model.md) | Bounded Community Settings Model | Accepted |
| [0021](0021-postgresql-composite-ownership-constraints.md) | PostgreSQL Composite Ownership Constraints | Accepted |
| [0022](0022-community-events-via-core-outbox.md) | Community Events via Core Outbox | Accepted |
| [0023](0023-community-modular-monolith-boundary.md) | Community Modular Monolith Boundary | Accepted |
| [0024](0024-defer-plugin-runtime-in-community-m1.md) | Defer Plugin Runtime in Community M1 | Accepted |

## Decision summary

- ADR 0001 locks the Rust, Axum, Tokio, SQLx, PostgreSQL 19, `jiff` and
  TanStack Start stack inside a modular monolith.
- ADR 0002 requires the four-layer tenant defense: `TenantTx` typestate,
  `SET LOCAL`, PostgreSQL 19 `FORCE ROW LEVEL SECURITY` and composite foreign
  keys.
- ADR 0003 selects hybrid structured authorization with two-stage security
  trimming and three-state decisions.
- ADR 0004 splits allowed audit (same transaction) from denied and
  require_approval audit (dedicated `audit_pool`).
- ADR 0005 makes OpenAPI 3.1 contract-first with strict JSON Schema and Zod
  parity.
- ADR 0006 enforces bounded contexts with schemas, port traits and
  `cargo-deny`.
- ADR 0007 freezes typed prefixed UUIDv7 identifiers and `ResourceRef`.
- ADR 0008 freezes the personal organization and tenant-scoped public space
  rules.
- ADR 0009 freezes archival, retention and redaction rules.
- ADR 0010 freezes self-hosted bootstrap and the pre-auth boundary.
- ADR 0011 freezes embedded outbox dispatch, consumer receipt idempotency,
  retry and dead-letter policy, hop-limit derivation semantics and 30-day
  dispatched retention.
- ADR 0012 freezes privileged 365-day audit hot retention, deterministic
  archive export and verification, the zero-update advisory-lock purge
  boundary, and the Wave 3 dispatcher and test-slug hardening fixes.
- ADR 0013 freezes Community as an independent bounded context with its own
  `community` schema, `crates/domain-community` pure crate and gateway
  boundary.
- ADR 0014 freezes the v1 one-to-one Community-to-Space mapping through
  `community.communities.space_id`, `UNIQUE (tenant_id, space_id)` and a
  composite `ON DELETE RESTRICT` foreign key to `core.spaces`.
- ADR 0015 delegates membership to `core.space_memberships` and maps Community
  roles to Space-scoped `core.roles` plus `core.principal_role_assignments`.
- ADR 0016 uses `PrincipalId` as the only Community actor and forbids `UserId`.
- ADR 0017 keeps Core PEP/PDP as the single authorization point with 25
  three-segment capabilities, PEP-owned `audit_pool` denial audit and two-stage
  security trimming.
- ADR 0018 places all Community business data in the dedicated `community`
  schema with four-layer tenant isolation and append-only moderation actions.
- ADR 0019 models Topic, Post and Comment as separate aggregates with an atomic
  three-step initial Post creation and one-level comment nesting.
- ADR 0020 bounds `CommunitySettings` to a strict versioned JSON object with
  hard attachment caps.
- ADR 0021 enforces composite ownership foreign keys and continues the global
  L0 to L2 lock order with `FOR NO KEY UPDATE`.
- ADR 0022 routes Community events through the Core transactional outbox with
  two-segment snake_case event types and M2-00 enum extensions.
- ADR 0023 keeps the Community context inside the modular monolith with an
  IO-free domain crate and SQLx orchestration in `crates/kernel/src/community/`.
- ADR 0024 defers any plugin runtime in Community M1 and reserves extension
  points through events, capabilities and resources only.

The specification entry point is
[../foundation-spec-v1.md](../foundation-spec-v1.md). Phase 2 M1 documentation
starts at [../phase-2/m1/README.md](../phase-2/m1/README.md).
