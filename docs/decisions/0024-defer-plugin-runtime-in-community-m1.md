# ADR 0024: Defer Plugin Runtime in Community M1

- Status: Accepted
- Date: 2026-12-23
- Deciders: JIXIA Architecture Group
- Supersedes: none
- M1 Reference: ADR-M1-012

## Status

Accepted as the M1 scope boundary. Related ADRs:
[ADR 0013](0013-community-bounded-context.md),
[ADR 0017](0017-core-authorization-single-enforcement-point.md) and
[ADR 0022](0022-community-events-via-core-outbox.md).

## Context

JIXIA reserves a plugin contract in
`docs/architecture/contracts/plugin-contract.md`: future plugins carry a strict
manifest, receive declared capabilities through the PDP, run on behalf of an
explicit principal with a `correlation_id`, cannot access `core` tables
directly and emit events through the outbox. Phase 1 explicitly does not host
a live plugin runtime and embeds no Wasmtime dependency.

The Phase 2 M1 baseline is a Tier L documentation and ADR change. The owner
locked six decisions and required zero production code, zero migrations and
zero changes to frozen Phase 1 contracts. Adding a plugin runtime, sandbox,
dynamic loading or plugin API in M1 would violate that boundary and introduce
new dependency, security and authorization review surface before Community
domain behavior exists.

## Decision

- M1 and the implementation of the Community domain foundation do not
  implement, enable or modify a plugin runtime.
- No Wasmtime dependency, dynamic library loading, plugin manifest store,
  plugin execution path or plugin HTTP route is added.
- Future extensions integrate only through three stable contracts already
  present or planned in M1: Core Event types (two-segment `event_type` through
  the outbox), three-segment `CapabilityId` authorization through Core PEP/PDP,
  and `core.resources` registration with Community `resource_kind` values.
- Plugin reservations remain documented in
  `docs/architecture/contracts/plugin-contract.md`; they are not expanded in M1.
- If a later phase introduces plugin execution, it must first pass a dedicated
  architecture decision covering sandbox isolation, capability grants,
  approval gates, event quotas and audit retention; it must reuse the existing
  PEP and outbox contracts rather than creating parallel mechanisms.

## Consequences

- M1 delivery remains a pure documentation baseline with zero business code,
  zero migration files and zero dependency changes.
- The Community model does not carry speculative plugin tables or columns that
  would constrain the future sandbox design.
- Extension points remain available through events, capabilities and resources;
  no lock-in to an unapproved runtime occurs.
- Future plugin work will need a new ADR and its own security review instead of
  piggybacking on M1 or M2.
- The repository keeps its current `Cargo.toml`, `Cargo.lock` and `deny.toml`
  unchanged in M1.

## Evidence

- `docs/architecture/contracts/plugin-contract.md` reserves the plugin
  manifest, capability boundary, host API boundary and lifecycle without a
  runtime implementation.
- `AGENTS.md` and `docs/foundation-spec-v1.md` lock Phase 0 boundaries and
  Phase 1 scope; neither includes plugin execution.
- `scripts/verify_contracts.py:177-188` freezes the ten workspace members, so
  no plugin crate exists.
- `docs/plan/phase-1-evidence.md` records that Phase 1 delivered 62 OpenAPI
  operations with no plugin endpoint.
- The M1 owner-approved decision M1-D6 locks the pure documentation baseline
  for this change.

## Alternatives

- **Embed a minimal plugin runtime in M1 or M2:** rejected because it expands
  scope beyond the Tier L documentation baseline, requires new dependencies
  and sandbox security review, and would delay the Community domain
  foundation.
- **Design plugin tables and columns speculatively in the `community` schema:**
  rejected because unvalidated future tables become schema debt and constrain
  the eventual sandbox model.
- **Expose Community internal services directly to plugins later:** rejected
  because all future extension must pass through Core PEP/PDP, outbox events
  and resource registration.
