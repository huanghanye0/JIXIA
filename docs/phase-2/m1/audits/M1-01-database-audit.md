# M1-01 Audit Volume: Database

## Scope

This volume covers audit module 12 (Database, priority P0) of `JIXIA-M1-01`
section 2.2. It contains ten structured audit records covering the schema,
migration and type/time groups of contract section 14.2 and the multi-tenant
constraint requirement of section 14.3.

## Baseline and evidence conventions

- Baseline commit: `254435c1bbad14e1a7941eed41cf09a0943de107f6dcf121c6daf05e1b0ac1b9`.
- CI evidence: GitHub Actions run `51524492700` on that SHA, five of five jobs
  `success`, including `PostgreSQL 19 Core Schema DDL, Fail-Closed FORCE RLS and
  Mutation Gate`.
- Local database evidence: a throwaway `postgres:19-alpine3.25` container
  (`PostgreSQL 19.0`) received `contracts/database/v1/core-schema.sql`,
  `verify-rls.sql` and `verify-rls-mutation.sql` with `ON_ERROR_STOP=1`.
  Observed: `ALL RLS CHECKS PASSED` and `ALL RLS MUTATION GATE CHECKS PASSED`.
  A separate throwaway container ran the workspace suite; the migration
  baseline differential printed `MIGRATION_BASELINE_DIFF_ZERO entries=574`.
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

## Audit records

### AUD-DB-01: Schema naming and primary key consistency

| Field | Value |
|---|---|
| Audit ID | AUD-DB-01 |
| Target | Table naming, primary key type and schema placement |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | All 17 Core tables live in the `core` schema; every primary key is `core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7()` |
| Database Evidence | `contracts/database/v1/core-schema.sql:9-12` defines the `core.jixia_uuidv7` domain with a UUIDv7 regex CHECK; the DDL applied cleanly to PostgreSQL 19.0 locally |
| Test Evidence | `scripts/verify_contracts.py` `check_core_schema` asserts exactly 17 tables, the domain, the least-privilege role and the audit revoke; it exits 0. `verify-rls.sql` confirms the 17-table set at the catalog level |
| Findings | Naming, schema placement and key type are uniform across all 17 tables. |
| Risk Analysis | Low. |
| Impact on Community Domain | The `community` schema must mirror the same `core.jixia_uuidv7` domain usage so `UNIQUE (tenant_id, id)` works across schemas. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0007, ADR 0018 and ADR 0021. |
| Owning Module | Database |
| Acceptance Criteria | Every table in the audit scope has a UUIDv7 primary key and no `public` schema table exists. |

### AUD-DB-02: Tenant ownership columns and composite keys

| Field | Value |
|---|---|
| Audit ID | AUD-DB-02 |
| Target | Whether tenant ownership is modelled consistently |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | Every table except the tenant root carries `tenant_id NOT NULL` with `UNIQUE (tenant_id, id)`; dependent tables use composite `(tenant_id, X_id)` foreign keys |
| Database Evidence | `contracts/database/v1/core-schema.sql` per table; `verify-rls-mutation.sql` proves a cross-tenant insert is rejected |
| Test Evidence | The local `verify-rls-mutation.sql` run printed `ALL RLS MUTATION GATE CHECKS PASSED`, including `restored policy confirmed: cross-tenant INSERT rejected again (SQLSTATE 42501)` |
| Findings | Composite keys make cross-tenant linkage structurally unrepresentable rather than merely discouraged. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community tables must add `UNIQUE (tenant_id, id)` and composite ownership foreign keys for the same guarantee, as M1-04 specifies. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0021. |
| Owning Module | Database |
| Acceptance Criteria | A dependent row referencing another tenant's parent fails at the foreign key. |

### AUD-DB-03: Foreign key completeness

| Field | Value |
|---|---|
| Audit ID | AUD-DB-03 |
| Target | Whether relationships are enforced by foreign keys |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | Every relationship column is covered by a named composite foreign key with an explicit delete rule; `organizations_owner_fk` is `DEFERRABLE INITIALLY DEFERRED` to permit the two-step bootstrap |
| Database Evidence | `contracts/database/v1/core-schema.sql`; the DDL applied cleanly to PostgreSQL 19.0 |
| Test Evidence | Integration tests that bootstrap a tenant, personal organization and admin insert these rows in order and pass against PostgreSQL 19 locally |
| Findings | No relationship relies on an unenforced string pair. The one deferrable constraint is deliberate and documented by its name and placement. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community cross-schema references (for example `space_id` to `core.spaces`) must use the same composite form with `ON DELETE RESTRICT`. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0021. |
| Owning Module | Database |
| Acceptance Criteria | No relationship column lacks a foreign key. |

### AUD-DB-04: Unique constraints and indexes

| Field | Value |
|---|---|
| Audit ID | AUD-DB-04 |
| Target | Whether uniqueness rules and query indexes are correct |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | Partial unique index `organizations_tenant_personal_owner_unique`; `principals_tenant_email_unique` on `lower(email)`; per-table tenant and status indexes; `audit_logs` and `outbox_events` correlation indexes |
| Database Evidence | `contracts/database/v1/core-schema.sql` |
| Test Evidence | `crates/kernel/tests/wave2_pr2_explain.rs` asserts query plans against PostgreSQL 19 and passes in the local run |
| Findings | Uniqueness is scoped per tenant and partial where a null column or an organization kind must be excluded. Indexes cover the tenant, status, correlation and lookup paths actually used. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community slugs must be unique per tenant, not globally, which the M1-04 design already states. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0021. |
| Owning Module | Database |
| Acceptance Criteria | Two tenants may hold the same slug; one tenant may not hold it twice. |

### AUD-DB-05: Delete policy

| Field | Value |
|---|---|
| Audit ID | AUD-DB-05 |
| Target | Whether deletion is explicit and safe |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | All parent foreign keys are `ON DELETE RESTRICT`; spaces use soft delete through `status = 'deleted'` and `deleted_at`; `audit_logs` is append-only |
| Database Evidence | `contracts/database/v1/core-schema.sql` |
| Test Evidence | `apps/server/tests/wave1_pr2_http.rs` exercises a deleted space and passes locally; `verify-rls.sql` confirms the audit append-only behaviour |
| Findings | Hard deletion of referenced rows is impossible; soft deletion is explicit and visible to authorization. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community content must use the same soft-delete shape (`deleted_at`, `deleted_by_principal_id`, `deletion_reason`), which M1-04 specifies. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0009 and ADR 0021. |
| Owning Module | Database |
| Acceptance Criteria | Deleting a referenced parent row fails; a soft-deleted row remains readable by the owning tenant. |

### AUD-DB-06: Versioned migrations

| Field | Value |
|---|---|
| Audit ID | AUD-DB-06 |
| Target | Whether migrations are versioned and reproducible |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `crates/kernel/src/migrations.rs:11-16` embeds `MIGRATION_0001_SQL` through `MIGRATION_0005_SQL` with `include_str!`; `run_migrations` takes an advisory lock (`crates/kernel/src/migrations.rs:61-95`) |
| Database Evidence | Five migrations create 17 `core` tables and 5 `runtime` tables; SQLx records applied versions in `jixia_meta._sqlx_migrations` |
| Test Evidence | The local suite applied all five migrations to an empty database and printed `MIGRATION_BASELINE_DIFF_ZERO entries=574`; `crates/kernel/tests/migrations.rs` passes locally |
| Findings | Migrations are an explicit ordered list, applied under an advisory lock, and an empty database initialises completely. |
| Risk Analysis | Low. |
| Impact on Community Domain | `0006_community_schema.sql` must be added to the explicit list; that is GAP-010 and a documented P2 item. |
| Recommended Action | Register the new migration in the same pull request that adds it, and extend the baseline differential. |
| ADR Required | No. Covered by ADR 0005 and ADR 0018. |
| Owning Module | Database |
| Acceptance Criteria | A fresh database reaches the same migration count and the same schema hash as the contract file. |

### AUD-DB-07: Contract and migration parity

| Field | Value |
|---|---|
| Audit ID | AUD-DB-07 |
| Target | Whether the reference DDL and the executable migration are the same schema |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | `contracts/database/v1/core-schema.sql` and `migrations/0001_core_schema.sql` differ only by the `BEGIN;`/`COMMIT;` wrapper |
| Database Evidence | Not applicable to this item |
| Test Evidence | `scripts/verify_contracts.py` `check_migrations` hashes the contract body with the transaction wrapper removed and compares it to the migration body; the run exits 0. A direct `diff` shows only the two transaction lines. |
| Findings | Parity is enforced by a hash comparison, so the two files cannot drift silently. |
| Risk Analysis | Low. |
| Impact on Community Domain | The Community DDL must ship in the same paired form or the guardrail will reject it. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0005. |
| Owning Module | Database |
| Acceptance Criteria | Editing one file without the other makes the guardrail fail. |

### AUD-DB-08: Destructive and irreversible changes

| Field | Value |
|---|---|
| Audit ID | AUD-DB-08 |
| Target | Whether any migration performs a destructive or unrecoverable change |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | The five migrations only create schemas, roles, tables, functions, triggers, policies, indexes and grants; none drops a table, column or schema, and none rewrites data |
| Database Evidence | `migrations/0001_core_schema.sql` through `0005_wave4_audit_retention.sql` |
| Test Evidence | The full migration chain applied to two fresh containers in the local run without error; the baseline differential reported zero entries of difference |
| Findings | No destructive change exists in the chain. |
| Risk Analysis | Low. |
| Impact on Community Domain | The M2 migration must remain additive; the frozen 17-table `core` schema may not be altered. |
| Recommended Action | Keep the M2 migration additive and never edit an applied migration in place. |
| ADR Required | No. Covered by ADR 0005 and ADR 0018. |
| Owning Module | Database |
| Acceptance Criteria | No applied migration contains `DROP TABLE`, `DROP COLUMN` or a data rewrite. |

### AUD-DB-09: Time types and timezone discipline

| Field | Value |
|---|---|
| Audit ID | AUD-DB-09 |
| Target | Whether time is stored with one explicit, timezone-aware type |
| Audit Status | Verified |
| Evidence Level | E1 |
| Code Evidence | Every timestamp column is `TIMESTAMPTZ NOT NULL DEFAULT now()`; Rust time handling is `jiff` and `jiff-sqlx` only, with `chrono` banned (`deny.toml:6`) |
| Database Evidence | `contracts/database/v1/core-schema.sql` per table |
| Test Evidence | `cargo deny check bans licenses` exits 0 with `bans ok, licenses ok`; `scripts/verify_contracts.py` rejects any `chrono` reference; `pbt_06_utc_timestamp_roundtrip_and_order` passes locally with 1,000 cases |
| Findings | One timezone-aware type, one Rust time library, no naive timestamps and no `chrono`. |
| Risk Analysis | Low. |
| Impact on Community Domain | Community timestamps must be `TIMESTAMPTZ` and `jiff`-based; no exception is permitted. |
| Recommended Action | None. |
| ADR Required | No. Covered by ADR 0001. |
| Owning Module | Database |
| Acceptance Criteria | No timestamp column is `TIMESTAMP` without time zone, and no crate depends on `chrono`. |

### AUD-DB-10: Structured JSON fields

| Field | Value |
|---|---|
| Audit ID | AUD-DB-10 |
| Target | Whether JSON columns are constrained |
| Audit Status | Verified |
| Evidence Level | E2 |
| Code Evidence | `core.outbox_events.payload` is the only JSONB column in the frozen Core schema, and it is written only from the strict `EventPayload` type (`crates/contracts/src/events.rs:40-46`); no audit `metadata` column exists |
| Database Evidence | `contracts/database/v1/core-schema.sql:419` |
| Test Evidence | `pbt_05_event_envelope_hop_limit` passes locally with 1,000 cases and rejects a payload with an unknown field before it reaches the database |
| Findings | The single JSON column is structurally constrained by the Rust type that produces it; the database stores it but does not need a schema check because no other writer exists. |
| Risk Analysis | Low. |
| Impact on Community Domain | `community.communities.settings` will be the second JSONB column and must carry explicit CHECK constraints, which M1-04 specifies with `schema_version = 1` and field caps. |
| Recommended Action | Apply the same discipline to Community settings: one writer type plus database CHECK constraints. |
| ADR Required | No. Covered by ADR 0020. |
| Owning Module | Database |
| Acceptance Criteria | A Community settings write that violates a documented cap is rejected by the database. |

## Module conclusion

Module status: module 12 `Verified`.

Module 12 is `Verified`. The schema is uniform, tenant-owned, composite-key
enforced, append-only where required, timezone-consistent, and reproduced from
versioned migrations that a fresh PostgreSQL 19 instance applies cleanly. Parity
between the reference DDL and the executable migration is enforced by hash. The
only forward-looking item is that the explicit migration registry requires
manual registration of the future `0006_community_schema.sql`, recorded as
GAP-010 and deferred to P2 by the M2 plan.

## References

- [M1-01 Final Audit Report](../M1-01-core-implementation-audit.md)
- [Event, outbox and audit log audit](M1-01-event-outbox-and-audit-log-audit.md)
- [API contract and testing audit](M1-01-api-contract-and-testing-audit.md)
- [Integration gap analysis](../gap-analysis/M1-01-integration-gap-analysis.md)
- [Remediation plan](../gap-analysis/M1-01-remediation-plan.md)
- ADR 0001, ADR 0005, ADR 0007, ADR 0009, ADR 0018, ADR 0020, ADR 0021
