# Database Contract v1

This document describes the authoritative PostgreSQL 19 schema in
`contracts/database/v1/core-schema.sql`. All 17 core tables live in the
`core` schema. Local development and CI use the same image,
`postgres:19-alpine3.25`.

## Tables

| # | Table | Purpose | Identifier | Key constraints |
|---|---|---|---|---|
| 1 | `core.tenants` | Tenant root | `tnt_` | unique slug; status check; self-registration flag |
| 2 | `core.principals` | Human, agent and service actors | `usr_`/`agt_`/`svc_` | `UNIQUE (tenant_id, id)`; partial unique lower(email) |
| 3 | `core.organizations` | Personal and standard organizations | `org_` | personal owner check; partial unique personal owner; deferrable owner FK |
| 4 | `core.principal_credentials` | Credential hashes and lifecycle | `crd_` | composite principal FK; credential kind check |
| 5 | `core.organization_memberships` | Organization membership | `mbr_` | composite org and principal FKs |
| 6 | `core.spaces` | Collaboration spaces | `spc_` | `organization_id NOT NULL`; unique `(tenant_id, organization_id, slug)` |
| 7 | `core.space_memberships` | Space membership | `mbr_` | composite space, organization and principal FKs |
| 8 | `core.space_policies` | Allow, deny and require_approval policies | `pol_` | effect check; capability regex; optional principal filter |
| 9 | `core.space_configurations` | Per-space settings with optimistic lock | `cfg_` | unique `(tenant_id, space_id)`; `version >= 1` |
| 10 | `core.roles` | Tenant, organization or space roles | `rol_` | three-branch scope check; composite scope FKs |
| 11 | `core.permissions` | Capabilities with risk level | `prm_` | capability regex; unique `(tenant_id, capability_id)` |
| 12 | `core.role_permissions` | Role to permission binding | composite | PK `(tenant_id, role_id, permission_id)` |
| 13 | `core.principal_role_assignments` | Role assignments | `asn_` | three-branch scope check; composite FKs |
| 14 | `core.delegation_grants` | Single-hop delegated capabilities | `del_` | `max_depth = 1`; distinct principals; non-empty capabilities |
| 15 | `core.resources` | Cross-module resource index | `res_` | scope consistency check; no domain payload |
| 16 | `core.audit_logs` | Append-only audit trail | `aud_` | update/delete revoked and trigger blocked |
| 17 | `core.outbox_events` | Transactional outbox | `evt_` | `hop_count` 0..8; status check; attempts >= 0 |

## UUIDv7 domain and defaults

```sql
CREATE DOMAIN core.jixia_uuidv7 AS uuid
  CHECK (VALUE::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$');
```

All primary keys use `core.jixia_uuidv7`. PostgreSQL 19 provides native
`uuidv7()`, so all 16 identifier columns declare `DEFAULT uuidv7()`. The
domain constraint rejects legacy `gen_random_uuid()` UUIDv4 output as well as
any malformed explicit value, so omitted-id inserts always receive a valid RFC
9562 UUIDv7 identifier. `verify-rls.sql` asserts
`server_version_num >= 190000`, verifies all 16 `uuidv7()` defaults with zero
`gen_random_uuid()` defaults, and executes an omitted-id `INSERT` into
`core.tenants` to prove the default passes `core.jixia_uuidv7` domain
validation.

## Row level security

All 17 tables have both `ALTER TABLE ... ENABLE ROW LEVEL SECURITY` and
`ALTER TABLE ... FORCE ROW LEVEL SECURITY`. `FORCE` means even the table owner
is subject to policies unless it is a superuser or has `BYPASSRLS`.

Every table has exactly one policy named `tenant_isolation`:

```sql
CREATE POLICY tenant_isolation ON core.spaces
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);
```

`core.tenants` binds `id` instead of `tenant_id`. The policy is fail-closed:
when `app.current_tenant_id` is unset or empty, `NULLIF` yields `NULL`, the
comparison yields unknown, `SELECT` returns zero rows and `INSERT`/`UPDATE`
fail with SQLSTATE `42501`.

### Application role

`jixia_app` is a non-owner role created with
`NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS`. It receives:

- `USAGE` on schema `core`.
- `SELECT` and `INSERT` on all core tables.
- `UPDATE` on mutable tables, excluding `core.audit_logs` and
  `core.role_permissions`.
- `DELETE` only on `core.role_permissions`.
- Explicit `REVOKE UPDATE, DELETE ON core.audit_logs FROM jixia_app`.

The `core.audit_logs` trigger `audit_logs_append_only` rejects any `UPDATE` or
`DELETE` with SQLSTATE `42501`, providing defense in depth beyond privileges
and RLS.

## Indexes for sub-millisecond authorization

Every tenant-facing index is prefixed with `tenant_id`. Key indexes include:

- `(tenant_id, id)` unique constraints on tenant-owned tables.
- `organizations_tenant_slug_unique (tenant_id, slug)`.
- `spaces_tenant_org_slug_key (tenant_id, organization_id, slug)`.
- `space_memberships_tenant_space_principal_idx (tenant_id, space_id, principal_id)`.
- `organization_memberships_tenant_principal_idx (tenant_id, principal_id)`.
- `space_policies_tenant_space_capability_idx (tenant_id, space_id, capability_id)`.
- `permissions_tenant_capability_key (tenant_id, capability_id)`.
- `resources_tenant_kind_scope_idx (tenant_id, resource_kind, resource_scope)`.
- `audit_logs_tenant_occurred_idx (tenant_id, occurred_at DESC)`.
- `outbox_events_tenant_status_available_idx (tenant_id, status, available_at)`.
- `outbox_events_tenant_created_idx (tenant_id, created_at DESC)`.

These indexes support policy lookup, two-stage security trimming and keyset
pagination with `ORDER BY id DESC` or `created_at DESC`.

## Runtime support objects (Phase 1)

Migrations `0002` through `0005` add objects under the `runtime` schema
without modifying the 17 core tables or their catalog:

- `runtime.auth_sessions`: session tokens with tenant-prefixed indexes and
  fail-closed FORCE RLS.
- `runtime.idempotency_keys`: HTTP request idempotency records scoped to tenant
  or pre-auth/system scope.
- `runtime.approval_requests`: three-state approval workflow records.
- `runtime.outbox_consumer_receipts`: append-only consumer receipt table keyed
  by `(tenant_id, consumer_name, event_id)`, with composite tenant/event FK
  (`ON DELETE CASCADE`), `ENABLE` and `FORCE ROW LEVEL SECURITY`, fail-closed
  tenant policy, `REVOKE ALL FROM PUBLIC` and `SELECT`/`INSERT` only for
  `jixia_app`.
- `runtime.audit_archive_batches`: pre-archive metadata for privileged
  audit hot retention with `ENABLE` and `FORCE ROW LEVEL SECURITY`, fail-closed
  tenant policy, `REVOKE ALL FROM PUBLIC`, composite range/cutoff/lifecycle/
  conservation checks, an index on `(tenant_id, status, exported_at DESC)` and
  zero table or function privileges for `jixia_app`.
- Role `jixia_outbox_worker`: `NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS
  NOLOGIN`, used only as owner of four `SECURITY DEFINER` functions with
  `search_path = pg_catalog`:
  `runtime.outbox_dispatch_tenants()`, `runtime.outbox_next_due_at()`,
  `runtime.outbox_retention_tenants(p_dispatched_before)` and
  `runtime.prune_dispatched_outbox(p_tenant_id, p_dispatched_before)`.
  `PUBLIC` has no execute privilege; `jixia_app` may execute all four. The
  prune function re-checks `app.current_tenant_id = p_tenant_id` and deletes
  only dispatched events strictly older than the cutoff plus cascaded
  receipts.
- Role `jixia_audit_retention`: `NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS
  NOLOGIN`, granted only schema usage, `SELECT`/`INSERT`/`DELETE` on
  `core.audit_logs`, `SELECT` on `core.tenants`, and
  `SELECT`/`INSERT`/`UPDATE` on `runtime.audit_archive_batches`. It has no
  table-level or column-level `UPDATE` privilege on `core.audit_logs`. Four
  `SECURITY DEFINER` functions owned by this role with `search_path =
  pg_catalog` expose `runtime.audit_retention_tenants(p_cutoff)`,
  `runtime.export_expired_audit_batch(...)`,
  `runtime.register_audit_archive_batch(p_batch_id, ...)` and
  `runtime.purge_archived_audit_chunk(...)`; `PUBLIC` and `jixia_app` have no
  execute privilege. The purge function serializes same-tenant cleanup with
  `pg_advisory_xact_lock`, re-checks the 365-day cutoff, deletes only the
  exact archived range, enforces registered row-count conservation, marks the
  batch purged and inserts the `audit.retention.purged` summary row in the
  same transaction. `core.prevent_audit_log_mutation()` remains
  `SECURITY INVOKER` and allows only those expired deletes.

Runtime tables count as five tables after migration `0005`; the 17 core tables
and `jixia_app` core grants remain byte-for-byte frozen. See
[ADR 0011](../decisions/0011-outbox-dispatch-and-retention.md) and
[ADR 0012](../decisions/0012-audit-retention-and-phase1-hardening.md).

## Retention and archival (D4)

| Data | Policy |
|---|---|
| Tenants and organizations | Logical archive only; never physically deleted |
| Spaces | Logical `deleted` state; slug never released |
| Audit logs | Append-only; hot retention 365 days; never mutable |
| Outbox events | Pending until dispatched; dispatched retained 30 days with receipts cascade-deleted; dead letters retained permanently |
| Secrets and metadata | No plaintext password, token, API key or raw prompt in any `metadata` or payload |

Wave 3 implements the outbox 30-day cleanup through
`runtime.prune_dispatched_outbox`. Wave 4 adds the privileged 365-day audit
cleanup through migration `0005` and the `jixia-server maintenance
audit-retention` CLI, which exports deterministic JSONL plus a SHA-256
manifest before verifying the files and deleting archived chunks. See
[ADR 0009](../decisions/0009-archival-retention-and-audit-redaction.md),
[ADR 0011](../decisions/0011-outbox-dispatch-and-retention.md) and
[ADR 0012](../decisions/0012-audit-retention-and-phase1-hardening.md).

## Verification scripts

1. `contracts/database/v1/core-schema.sql` creates the role, domain, tables,
   indexes, grants, triggers, RLS policies and policies. It runs in one
   transaction.
2. `contracts/database/v1/verify-rls.sql` asserts:
   - PostgreSQL 19 or newer via `server_version_num >= 190000`.
   - 16 `DEFAULT uuidv7()` core id defaults, zero `gen_random_uuid()` defaults,
     and an omitted-id `INSERT` passing `core.jixia_uuidv7` domain validation.
   - 17 core tables, zero public tables.
   - ENABLE and FORCE RLS, one `tenant_isolation` policy per table with
     `app.current_tenant_id` in both `USING` and `WITH CHECK`.
   - `jixia_app` least privileges and audit append-only privilege revocation.
   - Tenant A sees only tenant A rows across all 17 tables, tenant B likewise.
   - Cross-tenant INSERT and UPDATE WITH CHECK are rejected with `42501`.
   - Unset and empty tenant settings return zero rows and reject writes.
   - `UPDATE` and `DELETE` on `core.audit_logs` as `jixia_app` are rejected.
3. `contracts/database/v1/verify-rls-mutation.sql` proves the gate itself:
   - Baseline cross-tenant INSERT is rejected.
   - `ALTER POLICY tenant_isolation ON core.spaces WITH CHECK (true)` is
     applied; the cross-tenant INSERT succeeds and the script reports
     `mutation_detected = true`.
   - The policy is restored with both `USING` and `WITH CHECK` binding
     `app.current_tenant_id`; the next cross-tenant INSERT is rejected again.

All three scripts run with `psql -v ON_ERROR_STOP=1` and exit 0 on a fresh
`postgres:19-alpine3.25` container.

## Migration strategy

Phase 0 ships the authoritative baseline DDL only. Phase 1 introduces a
versioned migration runner (`P1-T01`) that applies schema changes through SQLx
and keeps this file as the reviewed baseline. Any migration must preserve RLS
on all new tenant-scoped tables, add tenant-prefixed indexes and update the
verification scripts in the same change.
