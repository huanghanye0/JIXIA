# ADR 0002: Multi-Tenant Quad Defense Isolation

- Status: Accepted
- Date: 2026-12-16
- Deciders: JIXIA Architecture Group
- Supersedes: none

## Status

Accepted. All four defense layers are mandatory for every tenant-scoped table
and port.

## Context

A single missed tenant predicate in a repository query must not leak another
tenant's data. Multi-tenant isolation therefore cannot rely on developer
discipline or application-level filters alone. The architecture must fail
closed even when a query forgets a tenant predicate or a connection is reused.

## Decision

Tenant isolation uses four independent layers:

1. **`TenantTx` typestate:** every tenant-scoped port method requires
   `&TenantTxGuard<'_>` from `crates/kernel-boundary`. The guard has private
   fields and its only constructor `TenantTxGuard::begin` binds a connection to
   a `TenantContext`. A raw connection cannot be passed to a repository; this
   is proven by a `compile_fail` doctest.
2. **Session binding with `SET LOCAL`:** beginning a tenant transaction executes
   `SELECT set_config('app.current_tenant_id', $1, true)` so the tenant value
   is transaction-local and cannot leak across pooled connections.
3. **PostgreSQL 19 `FORCE ROW LEVEL SECURITY`:** every one of the 17 `core`
   tables has `ENABLE ROW LEVEL SECURITY` and `FORCE ROW LEVEL SECURITY` and one
   `tenant_isolation` policy whose `USING` and `WITH CHECK` expressions compare
   against `NULLIF(current_setting('app.current_tenant_id', true), '')::uuid`.
   An unset or empty setting yields zero rows and rejects writes.
4. **Composite tenant-qualified foreign keys:** every parent reference uses
   `(tenant_id, parent_id)` against a unique `(tenant_id, id)` key, making
   cross-tenant references structurally impossible even when RLS is bypassed.

Least-privilege `jixia_app` (`NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS`,
non-owner) receives only required grants.

## Consequences

- Application queries must always run inside a tenant transaction guard.
- Every new tenant-scoped table must add `tenant_id`, a composite unique key, a
  fail-closed `tenant_isolation` policy and `ENABLE` plus `FORCE` RLS.
- Superuser migrations and verification scripts explicitly manage RLS state.
- Composite foreign keys add index storage but eliminate cross-tenant reference
  bugs.

## Evidence

- The four-layer defense held under 1,000 concurrent cross-tenant probes with
  zero leakage.
- `contracts/database/v1/verify-rls.sql` proves tenant A sees only its rows
  across all 17 tables, cross-tenant INSERT and UPDATE fail with SQLSTATE
  `42501`, unset and empty context fail closed, and audit logs reject mutation.
- `contracts/database/v1/verify-rls-mutation.sql` weakens
  `core.spaces WITH CHECK` to `(true)`, detects the resulting cross-tenant
  insert (`mutation_detected = true`), restores the policy and proves rejection
  returns.
- `crates/kernel-boundary` contains a `compile_fail` doctest proving a raw
  connection cannot reach `SpaceRepository::count_spaces`.

## Alternatives

- **Application-only tenant filters:** rejected; one forgotten predicate leaks
  data.
- **Schema or database per tenant:** rejected for Phase 1 because it multiplies
  migrations and connection pools while database shared-instance tenancy was
  required to scale with zero-migration expansion.
- **RLS without `FORCE`:** rejected because table owners would bypass policies
  accidentally during maintenance and migration work.
- **Advisory `tenant_id` checks in DTOs only:** rejected because DTOs do not
  protect direct SQL or cross-tenant foreign keys.
