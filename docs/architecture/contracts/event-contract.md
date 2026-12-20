# Event Contract

Events are the durable integration format between bounded contexts and between
JIXIA and external consumers. The Rust contract lives in
`crates/contracts/src/events.rs`; the JSON Schema is
`contracts/schemas/v1/event-envelope.schema.json`; the outbox table is
`core.outbox_events`.

## Envelope fields

| Field | Type | Rules |
|---|---|---|
| `event_id` | `EventId` (`evt_`) | UUIDv7 prefixed identifier, unique per event |
| `event_type` | `EventType` | matches `^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$` |
| `event_version` | integer | at least 1; bumped on incompatible payload changes |
| `tenant_id` | `TenantId` (`tnt_`) | owning tenant; enforced by RLS and FK |
| `correlation_id` | UUID string | groups all events and audit rows of one request or workflow |
| `causation_id` | UUID string or null | `event_id`-derived UUID of the event or command that caused this event |
| `hop_count` | integer | `0..=8`; `MAX_EVENT_HOP_COUNT = 8` |
| `actor_principal_id` | `PrincipalId` or null | principal that caused the event; null only for platform bootstrap |
| `payload` | strict object | `entity_type`, `entity_id`, `operation` |
| `occurred_at` | RFC 3339 UTC `Z` | canonical timestamp |

### Hop count rule

`MAX_EVENT_HOP_COUNT = 8`. `hop_count > 8` is rejected by:

- PostgreSQL check `hop_count >= 0 AND hop_count <= 8` on `core.outbox_events`.
- JSON Schema `minimum: 0, maximum: 8` on `outbox-event` and `event-envelope`.
- Rust `EventEnvelope` and `OutboxEvent` deserialization and
  `next_hop_count()`, returning `INVALID_EVENT`.
- PBT invariant `pbt_05_event_envelope_hop_limit`.

A consumer producing a derived event increments `hop_count` by one and sets
`causation_id` to the consumed event's identifier. `enqueue_derived_event`
locks the parent row with `FOR NO KEY UPDATE`, inherits `correlation_id` and
rejects derivation at `hop_count = 8` with `INVALID_EVENT` without inserting a
child row. If the locked parent is still `pending`, it is atomically moved to
`dead_letter`; already terminal `dispatched` or `dead_letter` parents keep
their state. Direct inserts with `hop_count = 9` are still rejected by the
database check with SQLSTATE `23514`.

## Payload

`EventPayload` is a strict object:

```json
{
  "entity_type": "space",
  "entity_id": "spc_01900000-0000-7000-8000-000000000107",
  "operation": "updated"
}
```

`entity_type` is one of `tenant`, `organization`, `principal`, `credential`,
`space`, `membership`, `space_policy`, `space_configuration`, `role`,
`permission`, `role_assignment`, `delegation_grant`, `resource`,
`approval_request`, `agent_run`.

`entity_id` is any valid prefixed UUIDv7 entity identifier.

`operation` is one of `created`, `updated`, `deleted`, `transitioned`,
`revoked`.

## Envelope example

```json
{
  "event_id": "evt_01900000-0000-7000-8000-000000000111",
  "event_type": "space.updated",
  "event_version": 1,
  "tenant_id": "tnt_01900000-0000-7000-8000-000000000101",
  "correlation_id": "01900000-0000-7000-8000-0000000001ff",
  "causation_id": null,
  "hop_count": 0,
  "actor_principal_id": "usr_01900000-0000-7000-8000-000000000103",
  "payload": {
    "entity_type": "space",
    "entity_id": "spc_01900000-0000-7000-8000-000000000107",
    "operation": "updated"
  },
  "occurred_at": "2026-01-01T00:00:00Z"
}
```

## Transactional outbox semantics

1. The event row is inserted into `core.outbox_events` in the same tenant
   transaction as the business write and the allow audit record.
2. `status` starts as `pending`; `available_at` controls retry scheduling;
   `attempts` counts delivery attempts.
3. A dispatcher claims pending rows with `tenant_id` scoped queries using
   `FOR UPDATE SKIP LOCKED`, publishes them through the configured transport
   and updates `status` to `dispatched` with `dispatched_at`.
4. Failures retry with exponential backoff until the retry budget is
   exhausted; the row moves to `dead_letter` and is retained permanently for
   operations. Defaults are `max_attempts = 5`, base delay `1000 ms`, maximum
   delay `3600 s`, and delay is `min(base * 2^(attempts-1), max)`.
5. Consumers must be idempotent on `event_id` and reject unknown envelope fields
   and unsupported `event_version` values. `try_claim_consumer_receipt` inserts
   `(tenant_id, consumer_name, event_id)` into
   `runtime.outbox_consumer_receipts` with `ON CONFLICT DO NOTHING` inside the
   consumer transaction; rollback also removes the receipt.
6. The embedded `apps/server` dispatcher uses the `EventTransport` port. The
   Phase 1 default `TracingTransport` emits structured envelope metadata only
   and never logs payload contents, credentials or secrets. External webhooks
   are deferred to Phase 4.

### Wave 3 delivery state machine and write boundaries

`pending` transitions only to `dispatched` or `dead_letter`; both terminal
states are irreversible. Both successful and failed delivery attempts
increment `attempts`. Permanent transport errors, invalid envelopes and
`event_version != 1` move directly to `dead_letter`; retry-budget exhaustion
does the same on the final failure. `hop_count` values `0..=8` are deliverable.

All PEP-allowed writes keep their Wave 0 through Wave 2 atomic behavior:
business row, `authz.allow` audit row and outbox row commit or roll back
together. Login, logout, registration and system bootstrap remain audit-only
writes without outbox events. See
[ADR 0011](../../decisions/0011-outbox-dispatch-and-retention.md).

## Retention

- Dispatched events are retained for 30 days (`dispatched_at` strictly before
  `now() - interval '30 days'`), and their consumer receipts are deleted in the
  same cleanup transaction.
- Dead-letter events are retained permanently.
- Pending events remain until dispatched or dead-lettered and are never removed
  by age.
- Retention rules follow decision D4,
  [ADR 0009](../../decisions/0009-archival-retention-and-audit-redaction.md)
  and [ADR 0011](../../decisions/0011-outbox-dispatch-and-retention.md).
  Audit log 365-day physical cleanup remains a Wave 4 privileged maintenance
  procedure; Wave 3 does not mutate append-only audit rows.

## Versioning

`event_version` is per `event_type`. Additive optional fields keep the same
version. Breaking payload changes increment `event_version` and publish a new
typed payload contract. `event_type` values never change meaning.

## Security and redaction

Payloads must never contain plaintext passwords, tokens, API keys or raw prompt
text. Sensitive values are referenced by identifier or redacted before the
event is written.
