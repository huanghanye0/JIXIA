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

The specification entry point is
[../foundation-spec-v1.md](../foundation-spec-v1.md).
