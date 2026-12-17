# ADR 0009: Archival, Retention and Audit Redaction

- Status: Accepted
- Date: 2026-12-16
- Deciders: JIXIA Architecture Group
- Supersedes: none

## Status

Accepted as decision D4.

## Context

Compliance, referential integrity and security incident response require that
identity and audit records are not casually destructible. Physical deletes make
audit trails unverifiable and enable identifier reuse. Retention windows keep
storage bounded without weakening append-only audit guarantees. Sensitive
values must never leak into metadata or payloads.

## Decision

- **Logical archival first:** tenants and organizations are archived, never
  physically deleted. Spaces are soft-deleted with `status = 'deleted'` and
  retain their slug permanently.
- **Audit logs:** `core.audit_logs` is append-only. `jixia_app` has only
  `SELECT` and `INSERT`; `UPDATE` and `DELETE` are revoked and an append-only
  trigger rejects mutations with SQLSTATE `42501`. Hot retention is 365 days.
- **Outbox events:** pending events persist until dispatched; dispatched events
  are retained for 30 days; dead-letter events are retained permanently.
  Retained events preserve correlation, causation and hop count (`0..=8`).
- **Redaction:** metadata and event payloads must never contain plaintext
  passwords, tokens, API keys or raw prompt text. Credentials store only
  one-way hashes; audit and event contracts expose identifiers and reason codes
  rather than secrets.
- **Resource references:** archived or deleted resources remain addressable by
  identifier for historical audit, while authorization rejects deleted spaces.

## Consequences

- Storage growth requires retention jobs for expired audit rows beyond 365 days
  and dispatched outbox rows beyond 30 days, executed with privileged
  maintenance procedures that preserve append-only guarantees for retained rows.
- No API endpoint physically deletes tenants, organizations, principals or
  spaces.
- Slug uniqueness is permanent inside an organization and tenant.
- Redaction must be enforced during DTO and event construction, not by
  post-hoc cleanup.

## Evidence

- The saturated primary pool reproduction showed that denied and
  require_approval audit records must persist independently through the
  dedicated `audit_pool`; append-only storage is verified by SQLSTATE `42501`
  rejections in `contracts/database/v1/verify-rls.sql` (see
  [ADR 0004](0004-bidirectional-audit-channels-and-dedicated-audit-pool.md)).
- `contracts/database/v1/verify-rls-mutation.sql` proves policy weakening is
  detected and restored, keeping archival and tenant isolation controls
  auditable.
- The frozen schemas omit any secret field from `Credential`, `AuditLog` and
  `EventPayload` DTOs; boundary fixtures assert strict rejection of unexpected
  fields that could smuggle secrets.

## Alternatives

- **Hard delete APIs:** rejected; they destroy audit integrity and enable slug
  and identifier reuse.
- **Mutable audit rows for corrections:** rejected; corrections are new
  append-only records with their own reason codes.
- **Unbounded retention for all outbox rows:** rejected; dispatched events use
  a defined 30-day window while dead letters remain permanent.
- **Storing prompts or secret metadata for debugging:** rejected by D4
  redaction rules.
