# ADR 0004: Bidirectional Audit Channels and Dedicated Audit Pool

- Status: Accepted
- Date: 2026-12-16
- Deciders: JIXIA Architecture Group
- Supersedes: none

## Status

Accepted. Channel typing is implemented in `crates/kernel-boundary`; the
database append-only guarantees are implemented in
`contracts/database/v1/core-schema.sql`.

## Context

Audit records must satisfy two properties that conflict if they share one
database pool. Allowed decisions must commit atomically with the business write
so a rolled back business transaction cannot leave a false allow record.
Denied and require_approval decisions can occur precisely when the primary pool
is saturated, and they must still be persisted. A single pool caused a
reproducible deadlock where audit writes waited for a connection held by the
business transaction and failed with `PoolTimedOut`.

## Decision

Audit uses two channels with distinct transaction semantics:

1. **Allowed channel:** `AuditChannel<AllowedAudit>` commits inside the tenant
   business transaction via `commit_in_tx`. The audit row, business rows and
   outbox event commit or roll back together.
2. **Denied and RequireApproval channel:** `AuditChannel<DeniedAudit>` has no
   transaction method. It can only call `send_to_sink` on a
   `DeniedAuditSink` backed by a dedicated `audit_pool` in Phase 1. A
   `compile_fail` doctest rejects passing a denied audit record into the
   allowed transaction path.
3. **Append-only storage:** `core.audit_logs` grants `jixia_app` only `SELECT`
   and `INSERT`; `UPDATE` and `DELETE` are revoked and a trigger rejects them
   with SQLSTATE `42501`.
4. **Reason codes:** every decision records a stable `reason_code` such as
   `authz.allow`, `authz.explicit_deny`, `authz.require_approval`,
   `authz.capability_not_granted`, `authz.principal_not_active` and
   `authz.space_deleted`.

## Consequences

- Allowed audit durability is exactly the business transaction durability:
  atomic commit, atomic rollback.
- Denied and approval-gated records survive primary pool saturation because
  they use an independent pool.
- Two pool configurations must be provisioned and monitored in Phase 1.
- Audit rows are immutable by privilege and by trigger; retention cleanup
  requires a privileged maintenance path that respects append-only policy.

## Evidence

- Saturated primary pool reproduction reproduced `PoolTimedOut` and a deadlock
  when denied audit shared the primary pool; moving denied audit to the
  dedicated `audit_pool` removed the dependency.
- `contracts/database/v1/verify-rls.sql` proves `UPDATE` and `DELETE` on
  `core.audit_logs` as `jixia_app` fail with SQLSTATE `42501` while `INSERT`
  and `SELECT` work.
- `crates/kernel-boundary` contains a `compile_fail` doctest proving a
  `Denied` audit channel cannot enter a path that accepts only `Allowed`.
- The append-only trigger `audit_logs_append_only` is verified by catalog
  assertions in `verify-rls.sql`.

## Alternatives

- **Single audit channel in the main transaction:** rejected because denied
  decisions under saturation deadlock or time out.
- **Best-effort asynchronous audit for all decisions:** rejected because an
  allowed record could be lost while the business write commits.
- **Mutable audit table with application guards:** rejected; revoking
  `UPDATE`/`DELETE` and adding a trigger gives defense in depth.
- **External audit broker:** deferred beyond Phase 1; not needed for the
  transactional guarantees.
