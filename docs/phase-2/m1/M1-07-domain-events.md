# M1-07: Community Domain Events

## Deliverables and scope

This document delivers M1-08 (Domain Event Catalog) for Task M1-07. It
defines the 15 core Community events mapped to Phase 1 two-segment lowercase
snake_case `event_type` values, envelope alignment with `core.outbox_events`,
`event_version = 1`, `hop_count` in `0..=8`, M2-00 contract enum extensions,
idempotent consumption through `runtime.outbox_consumer_receipts`, redaction
constraints and the rule that events are never authorization decisions.

Related records: [ADR-M1-010](../../decisions/0022-community-events-via-core-outbox.md),
[ADR-M1-005](../../decisions/0017-core-authorization-single-enforcement-point.md),
[ADR 0011](../../decisions/0011-outbox-dispatch-and-retention.md) and
[ADR 0009](../../decisions/0009-archival-retention-and-audit-redaction.md).

## Event catalog

Phase 1 requires `event_type` to match the two-segment lowercase snake_case
pattern `^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$` in both
`crates/contracts/src/primitives.rs:84-93` and
`contracts/database/v1/core-schema.sql:413`. The catalog contains exactly
**15 events**:

| # | M1 draft name | `event_type` | Aggregate | EntityType (M2-00) | EventOperation (M2-00) | Producer capability |
|---|---|---|---|---|---|---|
| 1 | CommunityCreated | `community.created` | `community.communities` | `entity_type = Community` | `operation = Created` | `space.lifecycle.manage` + profile bootstrap |
| 2 | CommunityUpdated | `community.updated` | `community.communities` | `entity_type = Community` | `operation = Updated` | `community.profile.update` / `community.owner.transfer` |
| 3 | CommunityArchived | `community.archived` | `community.communities` | `entity_type = Community` | `operation = Transitioned` | `community.lifecycle.archive` |
| 4 | CategoryCreated | `category.created` | `community.categories` | `entity_type = Category` | `operation = Created` | `community.category.create` |
| 5 | TopicCreated | `topic.created` | `community.topics` | `entity_type = Topic` | `operation = Created` | `community.topic.create` |
| 6 | TopicPublished | `topic.published` | `community.topics` | `entity_type = Topic` | `operation = Published` | `community.topic.update` or moderation approval |
| 7 | TopicLocked | `topic.locked` | `community.topics` | `entity_type = Topic` | `operation = Locked` | `community.topic.lock` / `community.moderation.execute` |
| 8 | PostPublished | `post.published` | `community.posts` | `entity_type = Post` | `operation = Published` | `community.post.create` |
| 9 | PostEdited | `post.edited` | `community.posts` | `entity_type = Post` | `operation = Edited` | `community.post.update` |
| 10 | CommentCreated | `comment.created` | `community.comments` | `entity_type = Comment` | `operation = Created` | `community.comment.create` |
| 11 | ReactionAdded | `reaction.added` | `community.reactions` | `entity_type = Reaction` | `operation = Added` | `community.reaction.create` |
| 12 | FollowCreated | `follow.created` | `community.follows` | `entity_type = Follow` | `operation = Created` | `community.follow.manage` |
| 13 | ReportCreated | `report.created` | `community.reports` | `entity_type = Report` | `operation = Created` | `community.report.create` |
| 14 | ContentModerated | `content.moderated` | `community.moderation_actions` | `entity_type = ModerationAction` | `operation = Created` | `community.moderation.execute` / `community.report.review` |
| 15 | NotificationCreated | `notification.created` | `community.notifications` | `entity_type = Notification` | `operation = Created` | `notification` consumer of committed events |

Event naming rules:

- Every `event_type` has exactly two lowercase snake_case segments separated
  by a dot; PascalCase names from the M1 draft are rejected by the database
  CHECK and `EventType::parse`.
- The left segment identifies the entity and the right segment identifies the
  action; an event type never changes meaning after release.
- Unlisted events such as `category.updated`, `reaction.removed` or
  `topic.pinned` are out of scope for v1. If added later they follow the same
  two-segment rule and require an ADR and contract version update.
- `community.archived` and other lifecycle events use the existing
  `Transitioned` operation; the concrete new state is read from current state
  by authorized consumers, not encoded as an extra event payload field.

## Envelope alignment

`crates/contracts/src/events.rs:7-74` defines the strict envelope. Community
events align with both `EventEnvelope` and `core.outbox_events`
(`contracts/database/v1/core-schema.sql:410-435`):

| `EventEnvelope` field | `core.outbox_events` column | Rule |
|---|---|---|
| `event_id` | `id` | `EventId` with `evt_` prefix, UUIDv7, primary key |
| `event_type` | `event_type` | Two-segment snake_case as listed above |
| `event_version` | `event_version` | Always `1` for v1 events; dispatcher dead-letters unsupported versions |
| `tenant_id` | `tenant_id` | Owning tenant; RLS and composite FK enforced |
| `correlation_id` | `correlation_id` | Shared by all rows of one request or workflow; UUID string |
| `causation_id` | `causation_id` | Null for direct user writes; parent event UUID for derived events |
| `hop_count` | `hop_count` | `0..=8`; direct events start at 0; derived events increment by 1 |
| `actor_principal_id` | `actor_principal_id` | Acting `PrincipalId`; null only for platform bootstrap |
| `payload` | `payload` | Strict `{ "entity_type", "entity_id", "operation" }` object |
| `occurred_at` | `created_at` (and `available_at`) | Canonical RFC 3339 UTC `Z` timestamp; `jiff` formatting |

`MAX_EVENT_HOP_COUNT = 8` is enforced in Rust (`crates/contracts/src/events.rs:7`),
PostgreSQL (`hop_count <= 8` at
`contracts/database/v1/core-schema.sql:417`) and JSON Schema. Derived events
at `hop_count = 8` are rejected with `INVALID_EVENT`; the parent is
dead-lettered when still pending as described in `ADR 0011`.

Each event row is written in the same `PgTenantTx` as the business write and
its `authz.allow` audit row through
`record_allowed_write_attributed` (`crates/kernel/src/outbox/repository.rs:68-107`).
The outbox dispatcher claims pending rows with `FOR UPDATE SKIP LOCKED`,
publishes envelope metadata through `EventTransport` (default
`TracingTransport` logs metadata only, never payload content) and moves
failures to `dead_letter` after retry budget exhaustion. Dispatched events are
retained 30 days; dead letters are retained permanently.

## M2-00 contract extensions

Phase 1 closed enums prevent Community events from being dispatched without
M2-00 contract updates:

1. **`EntityType`** (`crates/contracts/src/events.rs:9-27`) currently has 15
   variants. Add 11 variants using snake_case serde names from
   `serde(rename_all = "snake_case")`: `Community`, `Category`, `Topic`,
   `Post`, `Comment`, `Reaction`, `Follow`, `Attachment`, `Report`,
   `ModerationAction`, `Notification`.
2. **`EventOperation`** (`crates/contracts/src/events.rs:29-37`) currently has
   `Created`, `Updated`, `Deleted`, `Transitioned`, `Revoked`. Add
   `Published`, `Edited`, `Locked`, `Added`, giving 9 variants in total. The
   four new operations serialize as `published`, `edited`, `locked`, `added`.
3. **`AnyEntityId`** (`crates/contracts/src/id.rs:320-348`) accepts only the
   19 frozen prefixes through `parse_any_entity_id`
   (`crates/contracts/src/id.rs:62-93`). Extend it to accept the 11 planned
   Community prefixes `com_`, `cat_`, `top_`, `pst_`, `cmt_`, `rct_`, `flw_`,
   `att_`, `rpt_`, `mod_`, `ntf_` and add the corresponding typed identifier
   classes.
4. **`EventPayload`** remains strict with exactly three fields and
   `#[serde(deny_unknown_fields)]`. Rich domain data is not added to payload
   in v1. Consumers needing content resolve the entity through authorized
   read APIs. Any future payload extension must increment `event_version` and
   ship with an ADR, JSON Schema update and dispatcher support.
5. **JSON Schema and fixtures:** add the 11 `EntityType` and 4
   `EventOperation` enum values plus 11 identifier schemas/fixtures in the
   same merge that extends Rust; `packages/api-client` regeneration must be
   clean and the three-way differential must remain zero drift.

Until M2-00 lands, Community code must not write Community outbox rows because
the dispatcher would dead-letter unknown enum payloads
(`crates/kernel/src/outbox/dispatcher.rs:632-708`).

## Idempotent consumption

Delivery is at-least-once. Every consumer must deduplicate on `event_id`
inside its own tenant transaction:

```rust
pub async fn try_claim_consumer_receipt(
    tx: &mut PgTenantTx<'_>,
    consumer_name: &str,
    event_id: EventId,
) -> Result<bool, KernelError>;
```

This function in `crates/kernel/src/outbox/consumer.rs:5-25` inserts
`(tenant_id, consumer_name, event_id)` into
`runtime.outbox_consumer_receipts` with `ON CONFLICT DO NOTHING`. The table
has composite primary key `(tenant_id, consumer_name, event_id)`, a composite
FK to `core.outbox_events (tenant_id, id) ON DELETE CASCADE`, `REVOKE ALL FROM
PUBLIC` and `SELECT, INSERT` only for `jixia_app`
(`migrations/0004_wave3_outbox_dispatch.sql:9-37`).

Required consumer protocol:

1. Begin `PgTenantTx` bound to the event `tenant_id`.
2. Call `try_claim_consumer_receipt(tx, "<subsystem>.<consumer>", event_id)`.
3. If it returns `false`, the event was already processed by this consumer;
   commit or finish without repeating side effects.
4. If it returns `true`, perform side effects and insert any derived event in
   the same transaction.
5. Commit. A rollback also removes the receipt, allowing redelivery to
   execute the side effect exactly once.
6. Consumer names match `^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$`, for example
   `notification.community_events` and `moderation.report_queue`.

Consumer validation rejects unknown envelope fields, non-two-segment event
types, `event_version != 1` and `hop_count > 8`; invalid envelopes are
dead-lettered permanently.

## Redaction constraints

Events must never include:

- topic, post, comment or report free-text content;
- `reason_detail`, `resolution_note` or moderation free text;
- passwords, hashes, tokens, API keys, secrets, raw prompts or model messages;
- private user email addresses or credentials;
- hidden or deleted content bodies.

Every v1 Community event payload contains only identifiers and operation
metadata under the strict `EventPayload` shape:

```json
{
  "entity_type": "community",
  "entity_id": "com_01900000-0000-7000-8000-000000000201",
  "operation": "created"
}
```

Rules:

- `entity_id` is a valid typed prefixed UUIDv7 identifier for the aggregate.
- Notification events carry only `entity_type = "notification"` and the
  notification identifier; the recipient and target are resolved through the
  authorized notification read endpoint.
- Report and moderation events never carry report detail or action reason.
- `TracingTransport` emits only envelope metadata fields and never logs
  payload content; private data must not appear in logs or error fields.
- Redaction follows the Phase 1 event contract and
  [ADR 0009](../../decisions/0009-archival-retention-and-audit-redaction.md).

## Authorization prohibition

Events are asynchronous integration facts, not authorization decisions:

- No endpoint may authorize a request from an event, projection, cache or
  receipt. Authorization always calls Core PEP/PDP synchronously through
  `AuthorizationGateway` with current membership, roles and policies.
- An event may arrive after a role was revoked, a Community was archived or
  content was hidden. Consumers must re-read current state and re-check access
  at handling time.
- Publishing or consuming an event never creates or extends a capability,
  delegation or role assignment.
- Denied and `RequireApproval` decisions are recorded as audit rows on the
  dedicated `audit_pool`, not as Community integration events.
- `notification.created` and `content.moderated` consumers must not expose
  data for hidden, deleted or unauthorized objects.

## Related documents

- [M1-03 Domain Model](M1-03-domain-model.md#state-machines)
- [M1-04 Database Design](M1-04-database-design.md#physical-ddl-draft)
- [M1-05 Core Integration Contracts](M1-05-core-integration-contracts.md#outboxgateway)
- [M1-06 Authorization Design](M1-06-authorization-design.md#capability-catalog)
- [M1-10 Architecture Review](M1-10-architecture-review.md#gap-closure-ledger)
