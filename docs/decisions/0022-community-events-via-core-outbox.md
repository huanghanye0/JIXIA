# ADR 0022: Community Events via Core Outbox

- Status: Accepted
- Date: 2026-12-23
- Deciders: JIXIA Architecture Group
- Supersedes: none
- M1 Reference: ADR-M1-010

## Status

Accepted as owner-approved M1 event design, complementing
[ADR 0011](0011-outbox-dispatch-and-retention.md). Related ADRs:
[ADR 0017](0017-core-authorization-single-enforcement-point.md),
[ADR 0018](0018-community-owned-business-data-schema.md) and
[ADR 0023](0023-community-modular-monolith-boundary.md).

## Context

Phase 1 provides a transactional outbox in `core.outbox_events`
(`contracts/database/v1/core-schema.sql:410-435`) dispatched by
`crates/kernel/src/outbox/dispatcher.rs`. The table enforces
`event_type` matching the two-segment lowercase snake_case pattern
`^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$`
(`contracts/database/v1/core-schema.sql:413`) and `hop_count` in `0..=8`.
`crates/contracts/src/events.rs:7-74` defines `EventEnvelope`, a strict
`EventPayload` with `#[serde(deny_unknown_fields)]` containing only
`{entity_type, entity_id, operation}`, and closed `EntityType` and
`EventOperation` enums. `AnyEntityId` accepts only the 19 frozen prefixes in
`crates/contracts/src/id.rs:62-84`. Any row the dispatcher cannot deserialize
into `EventEnvelope` with `event_version = 1` is moved to `dead_letter`.

The original M1 notes proposed PascalCase event names such as
`CommunityCreated` and rich payloads. That conflicts with the database check,
the Rust `EventType::parse` two-segment rule
(`crates/contracts/src/primitives.rs:84-93`) and the strict `EventPayload`
shape. Community events must use the same reliable outbox without weakening
Phase 1 strictness.

## Decision

- Community publishes exactly 15 core events through the Core transactional
  outbox. Each event's `event_type` is two-segment lowercase snake_case:
  `community.created`, `community.updated`, `community.archived`,
  `category.created`, `topic.created`, `topic.published`, `topic.locked`,
  `post.published`, `post.edited`, `comment.created`, `reaction.added`,
  `follow.created`, `report.created`, `content.moderated` and
  `notification.created`.
- Events use `event_version = 1`, `hop_count` in `0..=8`, and the
  `core.outbox_events` envelope columns
  (`id`, `tenant_id`, `event_type`, `event_version`, `correlation_id`,
  `causation_id`, `hop_count`, `actor_principal_id`, `payload`, `status`,
  `attempts`, `available_at`, `dispatched_at`, `created_at`).
- Event rows are inserted in the same `PgTenantTx` as the business write and
  the allowed audit row through `OutboxGateway` and
  `record_allowed_write_attributed`
  (`crates/kernel/src/outbox/repository.rs:68-107`).
- Because `EntityType`, `EventOperation` and `AnyEntityId` are closed in
  Phase 1, M2-00 must extend them before any Community event is written:
  `EntityType` gains `Community`, `Category`, `Topic`, `Post`, `Comment`,
  `Reaction`, `Follow`, `Attachment`, `Report`, `ModerationAction` and
  `Notification`; `EventOperation` gains `Published`, `Edited`, `Locked`,
  `Hidden`, `Pinned` or equivalent mapped variants; `AnyEntityId` gains the 11
  Community prefixes. `EventPayload` remains strict and additive payload
  fields, if any, require a versioned envelope extension rather than unknown
  keys.
- Consumers deduplicate on `event_id` by calling
  `try_claim_consumer_receipt` against `runtime.outbox_consumer_receipts`
  inside the consumer transaction, as defined in `ADR 0011` and
  `docs/architecture/contracts/event-contract.md`.
- Events never carry message content, report detail, moderation free text,
  credentials, tokens or raw prompts. Payloads contain identifiers and
  operation metadata only; redaction follows `ADR 0009` and the Phase 1 event
  contract.
- Events are never used for authorization decisions; authorization is always a
  synchronous PEP/PDP call as defined in `ADR 0017`.

## Consequences

- Community events pass the existing `core.outbox_events` CHECK constraints
  without schema changes to the 17 core tables once M2-00 extends the closed
  Rust enums.
- The dispatcher will no longer dead-letter Community events after M2-00
  extension; before that extension no Community event is written.
- The outbox keeps at-least-once delivery with consumer receipt idempotency
  and 30-day dispatched retention per `ADR 0011`.
- Rich notification details must be fetched by consumers through authorized
  read APIs rather than embedded in event payloads.
- Adding `event_type` values is a Rust contract change plus OpenAPI/JSON Schema
  fixture updates in M2-00; the M1 documentation does not modify contracts.

## Evidence

- `contracts/database/v1/core-schema.sql:410-435` defines `core.outbox_events`
  with the two-segment `event_type` regex, `event_version >= 1` and
  `hop_count` `0..=8`.
- `crates/contracts/src/primitives.rs:84-93` implements the two-segment
  `is_valid_event_type` rule.
- `crates/contracts/src/events.rs:7-74` defines the closed `EntityType`,
  `EventOperation` and strict `EventPayload`.
- `crates/kernel/src/outbox/repository.rs:30-107` writes outbox and allowed
  audit rows in one connection.
- `migrations/0004_wave3_outbox_dispatch.sql:9-36` defines
  `runtime.outbox_consumer_receipts` with composite primary key
  `(tenant_id, consumer_name, event_id)`.
- `docs/plan/phase-1-evidence.md` records Wave 3 dispatch and zero deadlock
  delta evidence.

## Alternatives

- **PascalCase event types:** rejected by the PostgreSQL CHECK, `EventType`
  parser and dispatcher dead-letter behavior.
- **A separate Community event table:** rejected because it duplicates
  dispatch, retry, dead-letter and retention logic and breaks the single
  transactional outbox contract.
- **Rich free-form JSON payloads:** rejected because `EventPayload` is strict
  and redaction requirements forbid content and sensitive detail in events.
- **Using events to grant or check permissions:** rejected because events are
  asynchronous and eventually consistent; authorization must be synchronous.
