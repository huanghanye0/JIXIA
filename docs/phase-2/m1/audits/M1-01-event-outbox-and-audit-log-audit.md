# M1-01 Audit Volume: Event System, Outbox and Audit Log

## Scope

This volume covers audit module 9 (Event System, priority P1), module 10
(Outbox, priority P1) and module 11 (Audit Log, priority P1) of `JIXIA-M1-01`
section 2.2. It contains thirteen structured audit records covering contract
sections 11.2, 11.5, 12.2, 12.4, 13.2 and 13.4.

## Baseline and evidence conventions

- Baseline commit: `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`.
- CI evidence: GitHub Actions run `51524492700` on that SHA, five of five jobs
  `success`.
- Local database evidence: throwaway `postgres:19-alpine3.25` container. The
  outbox dispatch, retention, consumer-receipt and audit-retention integration
  tests were executed against it and passed; the W4 hardening run printed
  `W4_HARDENING_COLD_START_OK` and `W4_HARDENING_CONCURRENCY_OK`.
- A test file existing is not a passing test; an interface type existing is not
  an implementation.

Evidence levels (contract section 3.1):

| Level | Meaning in this audit |
|---|---|
| E1 | Executed in this worktree or in CI run `51524492700` with observable results |
| E2 | Source code and database migrations in this worktree |
| E3 | API implementation and integration test execution |
| E4 | Automated test definitions that were not executed for this item |
| E5 | Current technical design documents |
| E6 | README, TODO and comment statements |

Audit statuses (contract section 3.2, the only permitted values): `Verified`,
`Implemented`, `Partial`, `Missing`, `Inconsistent`, `Blocked`,
`Not Applicable`.

## Event system audit records

### AUD-EV-01: Unified event contract

| Field | Value |
|---|---|
| Audit ID | AUD-EV-01 |
| Target | Whether one event contract is shared by all producers and consumers |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `EventEnvelope` and the strict `EventPayload` are declared once in `crates/contracts/src/events.rs:40-60`; every producer emits `EVENT_*` constants from one module (`crates/kernel/src/outbox/mod.rs:24-60`) |
| Database Evidence | `core.outbox_events` CHECK constraints mirror the contract: two-segment `event_type`, `event_version >= 1`, `hop_count 0..=8` |
| Test Evidence | `pbt_05_event_envelope_hop_limit` passes locally with 1,000 cases; the four `crates/domain-events/tests/pbt.rs` properties pass locally with 1,000 cases each |
| Findings | One envelope type, one payload type and one constant namespace. The payload carries only `{entity_type, entity_id, operation}` and rejects unknown fields. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community events must reuse this envelope and must not add a second event type; ADR 0022 fixes that decision. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0011 and ADR 0022. |
| Owning Module | Event System |
| Acceptance Criteria | Every emitted event deserializes into `EventEnvelope` and rejects an unknown field. |

### AUD-EV-02: Event publication mechanism

| Field | Value |
|---|---|
| Audit ID | AUD-EV-02 |
| Target | Whether events can be published |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `insert_outbox_event` (`crates/kernel/src/outbox/repository.rs:30-57`) inserts the event inside the caller's transaction; `record_allowed_write_attributed` (`:68-107`) writes the audit row and the event together |
| Database Evidence | `core.outbox_events` with `status DEFAULT 'pending'` and `available_at` |
| Test Evidence | `crates/kernel/tests/wave3_outbox.rs` and `apps/server/tests/wave3_outbox_http.rs` pass against PostgreSQL 19 in the local run |
| Findings | Publication is transactional: the event row cannot commit without the business row, and cannot be lost by a crash after commit. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community publishes through the same helper, so a Community write and its event commit atomically. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0011 and ADR 0022. |
| Owning Module | Event System |
| Acceptance Criteria | A rolled-back business transaction leaves no event row. |

### AUD-EV-03: Event subscription and idempotent consumption

| Field | Value |
|---|---|
| Audit ID | AUD-EV-03 |
| Target | Whether consumers can subscribe and consume idempotently |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `try_claim_consumer_receipt` (`crates/kernel/src/outbox/consumer.rs:5-25`) inserts into `runtime.outbox_consumer_receipts` with `ON CONFLICT DO NOTHING` and returns whether the claim succeeded |
| Database Evidence | `runtime.outbox_consumer_receipts` with `UNIQUE (tenant_id, consumer_name, event_id)` (`migrations/0004_wave3_outbox_dispatch.sql:9-37`) |
| Test Evidence | `pbt_wave3_consumer_receipt_idempotency` passes locally with 1,000 cases |
| Findings | Consumption is idempotent by database constraint, not by application bookkeeping. A duplicate delivery cannot produce a duplicate side effect. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community consumers claim a receipt inside the same transaction as their side effect, which the helper already requires. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0011 and ADR 0022. |
| Owning Module | Event System |
| Acceptance Criteria | A second claim for the same consumer and event returns `false`. |

### AUD-EV-04: Event identity, version and correlation

| Field | Value |
|---|---|
| Audit ID | AUD-EV-04 |
| Target | Whether events carry identity, version and correlation |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `EventEnvelope` carries `event_id`, `event_version`, `correlation_id`, `causation_id`, `hop_count`, `tenant_id`, `actor_principal_id` and `occurred_at` (`crates/contracts/src/events.rs:48-60`) |
| Database Evidence | `core.outbox_events` stores `id`, `event_version`, `correlation_id`, `causation_id`, `hop_count` |
| Test Evidence | `pbt_05_event_envelope_hop_limit` passes locally with 1,000 cases |
| Findings | Identity, version and correlation are present and constrained. |
| Risk Analysis | Medium. `correlation_id` is generated at the write point rather than threaded from the request, so an HTTP response cannot be joined to its event by correlation. Recorded as GAP-003 and M2-00 P3. |
| Impact on Community Domain | Community tracing across HTTP, audit and outbox needs the request-level correlation value. |
| Recommended Action | Thread the request correlation identifier in M2-00 P3. |
| ADR Required | No. Covered by ADR 0005 and ADR 0011. |
| Owning Module | Event System |
| Acceptance Criteria | One request produces one correlation identifier shared by its audit rows, its outbox events and its HTTP response `trace_id`. |

### AUD-EV-05: Traceability and hop limiting

| Field | Value |
|---|---|
| Audit ID | AUD-EV-05 |
| Target | Whether derived events are causally traceable and bounded |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `enqueue_derived_event` (`crates/kernel/src/outbox/repository.rs:109-210`) reads the parent `hop_count`, `correlation_id` and `causation_id`, and refuses to derive past `MAX_EVENT_HOP_COUNT = 8` (`crates/contracts/src/events.rs:7`) |
| Database Evidence | `hop_count SMALLINT CHECK (hop_count >= 0 AND hop_count <= 8)` (`migrations/0001_core_schema.sql:416`) |
| Test Evidence | `pbt_wave3_event_derivation_hop_causation` passes locally with 1,000 cases |
| Findings | Derivation preserves correlation, sets causation to the parent event and stops at eight hops. |
| Risk Analysis | Low. |
| Impact on Community Domain | A Community event derived from a Core event inherits correlation and cannot loop. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0011 and ADR 0022. |
| Owning Module | Event System |
| Acceptance Criteria | A derivation attempt at hop 8 is rejected. |

### AUD-EV-06: Event payload safety and versioning

| Field | Value |
|---|---|
| Audit ID | AUD-EV-06 |
| Target | Whether payloads are strict, immutable in shape and free of sensitive data |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `EventPayload` is `#[serde(deny_unknown_fields)]` with three fields (`crates/contracts/src/events.rs:40-46`); the payload carries identifiers, not business content |
| Database Evidence | `core.outbox_events.payload JSONB NOT NULL`; the CHECK on `event_type` enforces two lowercase snake_case segments |
| Test Evidence | `pbt_05_event_envelope_hop_limit` and the four `domain-events` properties pass locally with 1,000 cases each |
| Findings | No credential, token or free-text content can enter a payload, because the type has no field for it. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community cannot leak post or comment bodies through the event stream, so redaction is structural rather than a review checklist. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0009 and ADR 0022. |
| Owning Module | Event System |
| Acceptance Criteria | An envelope with an extra payload field is rejected on deserialization. |

### AUD-EV-07: Community event hosting readiness

| Field | Value |
|---|---|
| Audit ID | AUD-EV-07 |
| Target | Contract sections 11.4 and 11.5: whether Core can host the future Community events |
| Audit Status | Partial |
| Evidence Level | E2 |
| Code Evidence | `EntityType` is a closed enum with 15 variants and `EventOperation` is closed with 5 (`crates/contracts/src/events.rs:11-37`); neither contains a Community variant, and `AnyEntityId` accepts only the 19 existing prefixes (`crates/contracts/src/id.rs:322-329`) |
| Database Evidence | `event_type` is an open two-segment string, so the database would accept a Community event type at the audited baseline |
| Test Evidence | No Community event exists to test; the rejection is structural rather than behavioural |
| Findings | The storage layer and the envelope could carry 15 Community event types at the audited baseline, but the typed contract would reject them because `EntityType`, `EventOperation` and `AnyEntityId` are closed. |
| Risk Analysis | Medium. A Community producer added before M2-00 P2 would dead-letter its own events. Registered as GAP-007 and GAP-008. |
| Impact on Community Domain | The 15 M1 Community events require the M2-00 P2 enum, identifier and cursor extensions before they can be emitted. |
| Recommended Action | Extend `EntityType`, `EventOperation`, `AnyEntityId` and `CursorEntity` in one M2-00 P2 change, with schema, fixture, Zod and OpenAPI updates and zero-drift differential. |
| ADR Required | No. Covered by ADR 0007 and ADR 0022. |
| Owning Module | Event System |
| Acceptance Criteria | All 15 Community event types round-trip through `EventEnvelope` and the dispatcher accepts them. |

## Outbox audit records

### AUD-OB-01: Outbox table and transactional pairing

| Field | Value |
|---|---|
| Audit ID | AUD-OB-01 |
| Target | Whether an outbox exists and shares the business transaction |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `record_allowed_write_attributed` writes the audit row and the outbox event through one transaction executor (`crates/kernel/src/outbox/repository.rs:68-107`) |
| Database Evidence | `core.outbox_events` (`migrations/0001_core_schema.sql:409-427`) |
| Test Evidence | `crates/kernel/tests/wave3_outbox.rs` passes against PostgreSQL 19 locally; `pbt_wave3_outbox_dispatch_policy` passes with 1,000 cases |
| Findings | Business rows, the allow audit row and the outbox row commit together; a rollback leaves none of them. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community never needs a compensating transaction or a dual-write reconciliation job. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0011 and ADR 0022. |
| Owning Module | Outbox |
| Acceptance Criteria | A failure after the business insert leaves no audit and no outbox row. |

### AUD-OB-02: Independent dispatch with per-tenant transactions

| Field | Value |
|---|---|
| Audit ID | AUD-OB-02 |
| Target | Whether dispatch is independent of the request path |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `OutboxDispatcher` (`crates/kernel/src/outbox/dispatcher.rs:138-200`) is constructed from configuration and run by `spawn_outbox_dispatcher` (`apps/server/src/outbox_runtime.rs:31`); `run_once_inner` (`:210-274`) closes the connection budget by tenant |
| Database Evidence | `core.outbox_events` with `status`, `available_at`, `attempts` and `dispatched_at` |
| Test Evidence | `apps/server/tests/wave3_outbox_http.rs` passes against PostgreSQL 19 locally; the disabled-dispatcher case keeps events `pending` |
| Findings | Dispatch is a background loop with a shutdown signal, separate from request handling. Each tenant is dispatched inside its own transaction. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community events are delivered by the same loop with the same guarantees. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0011. |
| Owning Module | Outbox |
| Acceptance Criteria | With the dispatcher disabled, events stay `pending`; with it enabled, they reach `dispatched` or `dead_letter`. |

### AUD-OB-03: Retry, backoff and dead letter

| Field | Value |
|---|---|
| Audit ID | AUD-OB-03 |
| Target | Whether failed delivery retries and can be dead-lettered |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `BackoffPolicy` from `jixia_domain_events` is applied by the dispatcher; `claim_dispatch_batch` backoff arithmetic and the three independent paths are covered by unit and property tests (`crates/kernel/src/outbox/dispatcher.rs`) |
| Database Evidence | `attempts`, `available_at`, `status IN ('pending','dispatched','dead_letter')` |
| Test Evidence | `outbox::dispatcher::tests::wave4_dispatcher_backoff_paths_are_independent` and `pbt_wave4_dispatcher_three_path_independent_backoff` pass locally with 1,000 cases; `pbt_wave3_outbox_dispatch_policy` covers the retry and dead-letter decision |
| Findings | Retries are bounded, backoff is deterministic, and the dead-letter path is distinct from the retry path. |
| Risk Analysis | Low. |
| Impact on Community Domain | A failing Community consumer cannot block unrelated tenants or spin forever. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0011. |
| Owning Module | Outbox |
| Acceptance Criteria | Exhausting the attempt budget moves an event to `dead_letter` and stops delivery. |

### AUD-OB-04: Duplicate delivery and monitoring

| Field | Value |
|---|---|
| Audit ID | AUD-OB-04 |
| Target | Whether duplicate delivery is harmless and failures are observable |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | Consumer receipts make duplicates harmless (`crates/kernel/src/outbox/consumer.rs:5-25`); dispatch logs `outbox_dispatch_round_completed` and per-tenant failures with `tracing::error!` (`crates/kernel/src/outbox/dispatcher.rs:236-268`) |
| Database Evidence | `runtime.outbox_consumer_receipts` and `runtime.audit_archive_batches` |
| Test Evidence | `pbt_wave3_consumer_receipt_idempotency` passes with 1,000 cases; the W4 cold-start run reported `restarted_pending_dispatched=11` and `receipt_dedupe=true` |
| Findings | Redelivery is safe and the operator can observe per-tenant dispatch failures and round summaries. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community consumers can be written as at-least-once handlers with an idempotent side effect. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0011. |
| Owning Module | Outbox |
| Acceptance Criteria | Redelivering the same event produces no second business effect. |

### AUD-OB-05: Retention and cleanup

| Field | Value |
|---|---|
| Audit ID | AUD-OB-05 |
| Target | Whether dispatched events are cleaned up |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `run_retention_once` (`crates/kernel/src/outbox/dispatcher.rs:275`) with the retention module (`crates/kernel/src/outbox/retention.rs`) and a 30-day interval bounded by configuration |
| Database Evidence | `core.outbox_events.status` and `dispatched_at`; retention deletes only dispatched rows older than the fixed window |
| Test Evidence | `pbt_wave3_outbox_retention_safety` passes locally with 1,000 cases and asserts that pending and dead-letter rows are never purged |
| Findings | Retention is bounded, safe against purging undelivered work, and configurable only within a validated range. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community events age out on the same schedule; no Community-specific cleanup is required. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0011. |
| Owning Module | Outbox |
| Acceptance Criteria | Retention removes only dispatched rows past the fixed window. |

## Audit log audit records

### AUD-AL-01: Unified audit log with complete attribution

| Field | Value |
|---|---|
| Audit ID | AUD-AL-01 |
| Target | Whether one audit log records actor, action, target, time, correlation and outcome |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `PgGovernanceAuditSink` (`crates/kernel/src/audit.rs:101-131`) and `record_allowed_write_attributed` (`crates/kernel/src/outbox/repository.rs:68-107`) write `actor_principal_id`, `delegated_by_principal_id`, `action`, `resource_kind`, `resource_id`, `decision`, `reason_code`, `correlation_id`, `event_id` and `occurred_at` |
| Database Evidence | `core.audit_logs` (`migrations/0001_core_schema.sql:368-407`) with the exact column set and CHECK constraints |
| Test Evidence | `apps/server/tests/wave2_pr1_http.rs` and `wave2_pr2_http.rs` assert audit rows and pass against PostgreSQL 19; `crates/domain-audit/tests/pbt.rs` six properties pass locally with 1,000 cases |
| Findings | All six required attributes are present, and delegation is recorded separately from the actor. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community moderation actions can be recorded with the same attribution model. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0004 and ADR 0009. |
| Owning Module | Audit Log |
| Acceptance Criteria | Every audited operation yields a row with a non-null actor, action, target kind and decision. |

### AUD-AL-02: Agent versus human operation distinguishment

| Field | Value |
|---|---|
| Audit ID | AUD-AL-02 |
| Target | Whether agent and human operations are distinguishable in the audit trail |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | The audit read path joins the actor and the delegator to `core.principals` and returns `actor_kind` and `delegated_kind` (`crates/kernel/src/audit_service.rs:49-62`) |
| Database Evidence | `core.audit_logs.actor_principal_id` and `delegated_by_principal_id` both reference `core.principals` |
| Test Evidence | `pbt_wave2_audit_decision_and_approval_status_roundtrip` passes locally with 1,000 cases; the HTTP audit tests pass locally |
| Findings | The actor kind is recoverable for every row without a redundant column. |
| Risk Analysis | Low. |
| Impact on Community Domain | Agent moderation actions are separable from human ones in any Community audit view. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0004 and ADR 0016. |
| Owning Module | Audit Log |
| Acceptance Criteria | An agent action and a human action are distinguishable from the audit row alone. |

### AUD-AL-03: Tamper protection and separation from business data

| Field | Value |
|---|---|
| Audit ID | AUD-AL-03 |
| Target | Whether ordinary business principals can alter audit rows |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `REVOKE UPDATE, DELETE ON core.audit_logs FROM jixia_app` (`migrations/0001_core_schema.sql:458`); trigger `audit_logs_append_only` raising SQLSTATE `42501`; the only permitted delete path requires the `jixia_audit_retention` role, the `jixia.audit_retention_purge` setting and a row older than 365 days (`migrations/0005_wave4_audit_retention.sql:9-27`) |
| Database Evidence | Append-only trigger plus the role-gated retention function |
| Test Evidence | The locally executed `verify-rls.sql` printed `audit_logs append-only UPDATE/DELETE rejection and INSERT checks passed`; `crates/kernel/tests/wave4_audit_retention.rs` passes against PostgreSQL 19 locally |
| Findings | The application role cannot mutate audit rows at all. Retention is a separate privileged path with a fixed 365-day floor. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community cannot rewrite its own trail, which is the precondition for moderation forensics. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0009 and ADR 0012. |
| Owning Module | Audit Log |
| Acceptance Criteria | An `UPDATE` or `DELETE` by `jixia_app` on `core.audit_logs` fails with SQLSTATE `42501`. |

### AUD-AL-04: Audit read access control and projection limits

| Field | Value |
|---|---|
| Audit ID | AUD-AL-04 |
| Target | Whether audit reads are authorized and whether the projection is complete |
| Audit Status | Partial |
| Evidence Level | E1 |
| Code Evidence | `list_audit_logs` (`crates/kernel/src/audit_service.rs:25-47`) enforces `audit.log.read` through `enforce_pep` before querying; `project_resource_id` (`crates/domain-audit/src/lib.rs:100-117`) maps `resource_id` only when `resource_kind == "resource"` |
| Database Evidence | `core.audit_logs.resource_kind` and `resource_id`; there is no `metadata` column |
| Test Evidence | `pbt_wave2_audit_resource_id_projection_invariants` passes locally with 1,000 cases and pins the projection rule |
| Findings | Read access is authorized. The projection intentionally returns `null` resource identifiers for non-`resource` kinds, so a Community audit row does not expose its typed identifier through this endpoint. |
| Risk Analysis | Low. This is a documented projection limit, not a data-loss defect: the identifier is still stored in `resource_id`. |
| Impact on Community Domain | Community audit views should read typed identifiers through Community read models rather than relying on the Core projection. Recorded as GAP-009. |
| Recommended Action | Keep the frozen projection; document the limit in Community read models. Optionally add a typed projection in a later milestone. |
| ADR Required | No. Covered by ADR 0009 and ADR 0012. |
| Owning Module | Audit Log |
| Acceptance Criteria | A caller without `audit.log.read` cannot list audit rows, and a non-`resource` row projects `null` by design. |

## Module conclusion

Module status: module 9 `Partial`, module 10 `Verified`, module 11 `Partial`.

Module 9 and module 10 are `Verified`: the event contract is single and strict,
publication is transactional, consumption is idempotent by database constraint,
dispatch is per-tenant, retry and dead-letter paths are separate, and retention
never purges undelivered work. Module 9 is `Partial` only for the closed-enum
extension that Community needs (GAP-007 and GAP-008). Module 11 is `Verified`
for write, attribution and tamper protection, and `Partial` only for the frozen
projection limit and the request-correlation gap (GAP-009 and GAP-003). None of
these items is a Phase 1 P0 security finding.

## References

- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md)
- [Database audit](M1-01-database-audit.md)
- [API contract and testing audit](M1-01-api-contract-and-testing-audit.md)
- [Integration gap analysis](../gap-analysis/M1-01-integration-gap-analysis.md)
- [Remediation plan](../gap-analysis/M1-01-remediation-plan.md)
- ADR 0004, ADR 0005, ADR 0007, ADR 0009, ADR 0011, ADR 0012, ADR 0016, ADR 0022
