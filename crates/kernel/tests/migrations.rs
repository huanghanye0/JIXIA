mod support;

use jixia_kernel::run_migrations;
use sqlx::postgres::PgPoolOptions;
use sqlx::{AssertSqlSafe, Connection, PgConnection, PgPool};
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

#[test]
fn migrations_are_idempotent_and_install_runtime_schema() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome =
        sqlx::test_block_on(
            async move { run_migration_test(&env.migrator_url, &env.app_url).await },
        );
    if let Err(error) = outcome {
        panic!("migration verification failed: {error}");
    }
}

async fn run_migration_test(migrator_url: &str, app_url: &str) -> TestResult {
    run_migrations(migrator_url).await?;
    run_migrations(migrator_url).await?;

    let app_pool: PgPool = PgPoolOptions::new()
        .max_connections(1)
        .connect(app_url)
        .await?;
    let app_current_user: String = sqlx::query_scalar("SELECT current_user::text")
        .fetch_one(&app_pool)
        .await?;
    assert_eq!(app_current_user, "jixia_app");
    app_pool.close().await;

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(migrator_url)
        .await?;

    let core_tables: i64 =
        sqlx::query_scalar("SELECT count(*) FROM pg_tables WHERE schemaname = 'core'")
            .fetch_one(&pool)
            .await?;
    assert_eq!(core_tables, 17, "core table count");
    let runtime_tables: i64 =
        sqlx::query_scalar("SELECT count(*) FROM pg_tables WHERE schemaname = 'runtime'")
            .fetch_one(&pool)
            .await?;
    assert_eq!(runtime_tables, 5, "runtime table count");
    let public_tables: i64 =
        sqlx::query_scalar("SELECT count(*) FROM pg_tables WHERE schemaname = 'public'")
            .fetch_one(&pool)
            .await?;
    assert_eq!(public_tables, 0, "public schema must remain empty");

    let migrator_table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('jixia_meta._sqlx_migrations')::text")
            .fetch_one(&pool)
            .await?;
    assert_eq!(
        migrator_table.as_deref(),
        Some("jixia_meta._sqlx_migrations")
    );
    let applied_migrations: i64 =
        sqlx::query_scalar("SELECT count(*) FROM jixia_meta._sqlx_migrations")
            .fetch_one(&pool)
            .await?;
    assert_eq!(applied_migrations, 5, "all migrations recorded once");

    let tables_without_force_rls: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_class c \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname IN ('core', 'runtime') \
           AND c.relkind = 'r' \
           AND (NOT c.relrowsecurity OR NOT c.relforcerowsecurity)",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        tables_without_force_rls, 0,
        "every core and runtime table needs ENABLE and FORCE RLS"
    );

    let runtime_policy_ok: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_policies \
         WHERE schemaname = 'runtime' \
           AND tablename = 'auth_sessions' \
           AND policyname = 'tenant_isolation' \
           AND position('app.current_tenant_id' IN coalesce(qual, '')) > 0 \
           AND position('app.current_tenant_id' IN coalesce(with_check, '')) > 0",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(runtime_policy_ok, 1, "auth_sessions tenant policy");

    let idempotency_policy_ok: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_policies \
         WHERE schemaname = 'runtime' \
           AND tablename = 'idempotency_keys' \
           AND policyname = 'idempotency_scope_isolation' \
           AND position('app.current_tenant_id' IN coalesce(qual, '')) > 0 \
           AND position('app.current_tenant_id' IN coalesce(with_check, '')) > 0",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(idempotency_policy_ok, 1, "idempotency scope policy");

    let approval_policy_ok: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_policies \
         WHERE schemaname = 'runtime' \
           AND tablename = 'approval_requests' \
           AND policyname = 'approval_requests_tenant_isolation' \
           AND position('app.current_tenant_id' IN coalesce(qual, '')) > 0 \
           AND position('app.current_tenant_id' IN coalesce(with_check, '')) > 0",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(approval_policy_ok, 1, "approval requests tenant policy");

    let approval_constraint_names: String = sqlx::query_scalar(
        "SELECT string_agg(conname, ',' ORDER BY conname) \
         FROM pg_constraint \
         WHERE conrelid = 'runtime.approval_requests'::regclass AND contype <> 'n'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        approval_constraint_names,
        "approval_requests_capability_id_check,approval_requests_decided_by_fkey,approval_requests_decision_consistency_check,approval_requests_pkey,approval_requests_reason_code_check,approval_requests_requester_fkey,approval_requests_resource_fkey,approval_requests_space_fkey,approval_requests_status_check,approval_requests_tenant_fkey,approval_requests_tenant_id_key",
        "approval_requests constraints must match migration 0003"
    );

    let role_flags: (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT rolsuper, rolbypassrls, rolcreatedb, rolcreaterole, rolcanlogin \
         FROM pg_roles WHERE rolname = 'jixia_auth_lookup'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        role_flags,
        (false, true, false, false, false),
        "jixia_auth_lookup role flags"
    );

    let auth_lookup_tenants_select: bool = sqlx::query_scalar(
        "SELECT has_table_privilege('jixia_auth_lookup', 'core.tenants', 'SELECT')",
    )
    .fetch_one(&pool)
    .await?;
    assert!(auth_lookup_tenants_select);
    let auth_lookup_tenants_write: bool = sqlx::query_scalar(
        "SELECT has_table_privilege('jixia_auth_lookup', 'core.tenants', 'INSERT') \
             OR has_table_privilege('jixia_auth_lookup', 'core.tenants', 'UPDATE') \
             OR has_table_privilege('jixia_auth_lookup', 'core.tenants', 'DELETE')",
    )
    .fetch_one(&pool)
    .await?;
    assert!(!auth_lookup_tenants_write);

    let auth_lookup_other_privileges: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint \
         FROM information_schema.tables t \
         WHERE ((t.table_schema = 'core' AND t.table_name <> 'tenants') OR t.table_schema = 'runtime') \
           AND ( \
             has_table_privilege('jixia_auth_lookup', format('%I.%I', t.table_schema, t.table_name), 'SELECT') \
             OR has_table_privilege('jixia_auth_lookup', format('%I.%I', t.table_schema, t.table_name), 'INSERT') \
             OR has_table_privilege('jixia_auth_lookup', format('%I.%I', t.table_schema, t.table_name), 'UPDATE') \
             OR has_table_privilege('jixia_auth_lookup', format('%I.%I', t.table_schema, t.table_name), 'DELETE') \
             OR has_table_privilege('jixia_auth_lookup', format('%I.%I', t.table_schema, t.table_name), 'TRUNCATE') \
             OR has_table_privilege('jixia_auth_lookup', format('%I.%I', t.table_schema, t.table_name), 'REFERENCES') \
             OR has_table_privilege('jixia_auth_lookup', format('%I.%I', t.table_schema, t.table_name), 'TRIGGER') \
           )",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        auth_lookup_other_privileges, 0,
        "jixia_auth_lookup may only select core.tenants"
    );

    let auth_lookup_runtime_usage: bool =
        sqlx::query_scalar("SELECT has_schema_privilege('jixia_auth_lookup', 'runtime', 'USAGE')")
            .fetch_one(&pool)
            .await?;
    assert!(!auth_lookup_runtime_usage);

    let lookup_functions: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'core' \
           AND p.prosecdef \
           AND p.proname IN ('lookup_tenant_by_slug', 'lookup_tenant_by_id') \
           AND pg_get_userbyid(p.proowner) = 'jixia_auth_lookup' \
           AND 'search_path=pg_catalog' = ANY(p.proconfig)",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(lookup_functions, 2, "two SECURITY DEFINER lookup functions");

    let security_definer_total: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'core' AND p.prosecdef",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        security_definer_total, 2,
        "no unexpected SECURITY DEFINER functions in core"
    );
    let core_function_names: String = sqlx::query_scalar(
        "SELECT string_agg(p.proname, ',' ORDER BY p.proname) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'core'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        core_function_names, "lookup_tenant_by_id,lookup_tenant_by_slug,prevent_audit_log_mutation",
        "core schema must expose only read-only lookup functions and the audit trigger"
    );
    let runtime_function_count: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'runtime'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(runtime_function_count, 8, "runtime function count");

    let runtime_function_names: String = sqlx::query_scalar(
        "SELECT string_agg(p.proname, ',' ORDER BY p.proname) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'runtime'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        runtime_function_names,
        "audit_retention_tenants,export_expired_audit_batch,outbox_dispatch_tenants,outbox_next_due_at,outbox_retention_tenants,prune_dispatched_outbox,purge_archived_audit_chunk,register_audit_archive_batch",
        "runtime outbox and audit retention function set"
    );

    let outbox_functions_hardened: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'runtime' \
           AND p.prosecdef \
           AND pg_get_userbyid(p.proowner) = 'jixia_outbox_worker' \
           AND 'search_path=pg_catalog' = ANY(p.proconfig)",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        outbox_functions_hardened, 4,
        "runtime functions must be SECURITY DEFINER owned by jixia_outbox_worker with pg_catalog search_path"
    );

    let audit_retention_functions_hardened: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'runtime' \
           AND p.prosecdef \
           AND pg_get_userbyid(p.proowner) = 'jixia_audit_retention' \
           AND 'search_path=pg_catalog' = ANY(p.proconfig)",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        audit_retention_functions_hardened, 4,
        "runtime audit retention functions must be SECURITY DEFINER owned by jixia_audit_retention with pg_catalog search_path"
    );

    let malformed_audit_retention_functions: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'runtime' \
           AND p.proname IN ( \
             'audit_retention_tenants', \
             'export_expired_audit_batch', \
             'register_audit_archive_batch', \
             'purge_archived_audit_chunk' \
           ) \
           AND (NOT p.prosecdef \
                OR pg_get_userbyid(p.proowner) <> 'jixia_audit_retention' \
                OR NOT ('search_path=pg_catalog' = ANY(coalesce(p.proconfig, ARRAY[]::text[]))))",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        malformed_audit_retention_functions, 0,
        "every audit retention function must be hardened"
    );

    let register_signature: Option<String> = sqlx::query_scalar(
        "SELECT pg_get_function_identity_arguments(p.oid) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'runtime' AND p.proname = 'register_audit_archive_batch'",
    )
    .fetch_optional(&pool)
    .await?;
    assert_eq!(
        register_signature.as_deref(),
        Some(
            "p_batch_id core.jixia_uuidv7, p_tenant_id core.jixia_uuidv7, p_cutoff timestamp with time zone, p_row_count bigint, p_min_occurred_at timestamp with time zone, p_min_audit_id core.jixia_uuidv7, p_max_occurred_at timestamp with time zone, p_max_audit_id core.jixia_uuidv7, p_sha256_hex text, p_archive_uri text"
        ),
        "register_audit_archive_batch must accept ten parameters with batch id first"
    );

    let purge_def: String = sqlx::query_scalar(
        "SELECT pg_get_functiondef(p.oid) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'runtime' AND p.proname = 'purge_archived_audit_chunk'",
    )
    .fetch_one(&pool)
    .await?;
    assert!(
        purge_def.contains("pg_advisory_xact_lock"),
        "purge function must take the transaction tenant advisory lock"
    );
    assert!(
        !purge_def.contains("FOR UPDATE SKIP LOCKED"),
        "purge function must not require UPDATE privilege with FOR UPDATE"
    );

    let runtime_public_function_grants: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         CROSS JOIN LATERAL aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) acl \
         WHERE n.nspname = 'runtime' AND acl.grantee = 0",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        runtime_public_function_grants, 0,
        "PUBLIC must not execute runtime functions"
    );

    let app_executable_runtime_functions: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'runtime' \
           AND has_function_privilege('jixia_app', p.oid, 'EXECUTE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        app_executable_runtime_functions, 4,
        "jixia_app must execute all four outbox runtime functions"
    );

    let public_function_grants: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         CROSS JOIN LATERAL aclexplode(p.proacl) acl \
         WHERE n.nspname = 'core' \
           AND p.proname IN ('lookup_tenant_by_slug', 'lookup_tenant_by_id') \
           AND acl.grantee = 0",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(public_function_grants, 0, "PUBLIC must not execute lookups");

    let app_lookup_slug: bool = sqlx::query_scalar(
        "SELECT has_function_privilege('jixia_app', 'core.lookup_tenant_by_slug(text)', 'EXECUTE')",
    )
    .fetch_one(&pool)
    .await?;
    assert!(app_lookup_slug);
    let app_lookup_id: bool = sqlx::query_scalar(
        "SELECT has_function_privilege('jixia_app', 'core.lookup_tenant_by_id(core.jixia_uuidv7)', 'EXECUTE')",
    )
    .fetch_one(&pool)
    .await?;
    assert!(app_lookup_id);

    let audit_privileges: (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege('jixia_app', 'core.audit_logs', 'SELECT'), \
                has_table_privilege('jixia_app', 'core.audit_logs', 'INSERT'), \
                has_table_privilege('jixia_app', 'core.audit_logs', 'UPDATE'), \
                has_table_privilege('jixia_app', 'core.audit_logs', 'DELETE'), \
                has_table_privilege('jixia_app', 'core.audit_logs', 'TRUNCATE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(audit_privileges, (true, true, false, false, false));

    let session_privileges: (bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege('jixia_app', 'runtime.auth_sessions', 'SELECT'), \
                has_table_privilege('jixia_app', 'runtime.auth_sessions', 'INSERT'), \
                has_table_privilege('jixia_app', 'runtime.auth_sessions', 'UPDATE'), \
                has_table_privilege('jixia_app', 'runtime.auth_sessions', 'DELETE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(session_privileges, (true, true, true, false));

    let idempotency_privileges: (bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege('jixia_app', 'runtime.idempotency_keys', 'SELECT'), \
                has_table_privilege('jixia_app', 'runtime.idempotency_keys', 'INSERT'), \
                has_table_privilege('jixia_app', 'runtime.idempotency_keys', 'DELETE'), \
                has_table_privilege('jixia_app', 'runtime.idempotency_keys', 'UPDATE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(idempotency_privileges, (true, true, true, false));

    let approval_privileges: (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege('jixia_app', 'runtime.approval_requests', 'SELECT'), \
                has_table_privilege('jixia_app', 'runtime.approval_requests', 'INSERT'), \
                has_table_privilege('jixia_app', 'runtime.approval_requests', 'UPDATE'), \
                has_table_privilege('jixia_app', 'runtime.approval_requests', 'DELETE'), \
                has_table_privilege('jixia_app', 'runtime.approval_requests', 'TRUNCATE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(approval_privileges, (true, true, true, false, false));

    let receipt_policy_ok: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_policies \
         WHERE schemaname = 'runtime' \
           AND tablename = 'outbox_consumer_receipts' \
           AND policyname = 'outbox_consumer_receipts_tenant_isolation' \
           AND position('app.current_tenant_id' IN coalesce(qual, '')) > 0 \
           AND position('app.current_tenant_id' IN coalesce(with_check, '')) > 0",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        receipt_policy_ok, 1,
        "outbox consumer receipts tenant policy"
    );

    let receipt_constraint_names: String = sqlx::query_scalar(
        "SELECT string_agg(conname, ',' ORDER BY conname) \
         FROM pg_constraint \
         WHERE conrelid = 'runtime.outbox_consumer_receipts'::regclass AND contype <> 'n'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        receipt_constraint_names,
        "outbox_consumer_receipts_consumer_name_check,outbox_consumer_receipts_event_fkey,outbox_consumer_receipts_pkey,outbox_consumer_receipts_tenant_fkey",
        "outbox_consumer_receipts constraints must match migration 0004"
    );

    let archive_policy_ok: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_policies \
         WHERE schemaname = 'runtime' \
           AND tablename = 'audit_archive_batches' \
           AND policyname = 'audit_archive_batches_tenant_isolation' \
           AND position('app.current_tenant_id' IN coalesce(qual, '')) > 0 \
           AND position('app.current_tenant_id' IN coalesce(with_check, '')) > 0",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(archive_policy_ok, 1, "audit archive batch tenant policy");

    let archive_constraint_names: String = sqlx::query_scalar(
        "SELECT string_agg(conname, ',' ORDER BY conname) \
         FROM pg_constraint \
         WHERE conrelid = 'runtime.audit_archive_batches'::regclass AND contype <> 'n'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        archive_constraint_names,
        "audit_archive_batches_archive_uri_check,audit_archive_batches_cutoff_check,audit_archive_batches_lifecycle_check,audit_archive_batches_pkey,audit_archive_batches_purged_bound_check,audit_archive_batches_purged_rows_check,audit_archive_batches_range_check,audit_archive_batches_row_count_check,audit_archive_batches_sha256_hex_check,audit_archive_batches_status_check,audit_archive_batches_tenant_id_fkey",
        "audit_archive_batches constraints must match migration 0005"
    );

    let archive_role_flags: (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT rolsuper, rolbypassrls, rolcreatedb, rolcreaterole, rolcanlogin \
         FROM pg_roles WHERE rolname = 'jixia_audit_retention'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        archive_role_flags,
        (false, true, false, false, false),
        "jixia_audit_retention role flags"
    );

    let archive_schema_usage: (bool, bool) = sqlx::query_as(
        "SELECT has_schema_privilege('jixia_audit_retention', 'core', 'USAGE'), \
                has_schema_privilege('jixia_audit_retention', 'runtime', 'USAGE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(archive_schema_usage, (true, true));

    let archive_audit_privileges: (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege('jixia_audit_retention', 'core.audit_logs', 'SELECT'), \
                has_table_privilege('jixia_audit_retention', 'core.audit_logs', 'INSERT'), \
                has_table_privilege('jixia_audit_retention', 'core.audit_logs', 'DELETE'), \
                has_table_privilege('jixia_audit_retention', 'core.audit_logs', 'UPDATE') \
                  OR has_any_column_privilege('jixia_audit_retention', 'core.audit_logs', 'UPDATE'), \
                has_table_privilege('jixia_audit_retention', 'core.audit_logs', 'TRUNCATE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        archive_audit_privileges,
        (true, true, true, false, false),
        "jixia_audit_retention audit_logs privileges must exclude any UPDATE privilege"
    );

    let archive_tenant_privileges: (bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege('jixia_audit_retention', 'core.tenants', 'SELECT'), \
                has_table_privilege('jixia_audit_retention', 'core.tenants', 'UPDATE'), \
                has_table_privilege('jixia_audit_retention', 'core.tenants', 'DELETE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(archive_tenant_privileges, (true, false, false));

    let archive_batch_privileges: (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege('jixia_audit_retention', 'runtime.audit_archive_batches', 'SELECT'), \
                has_table_privilege('jixia_audit_retention', 'runtime.audit_archive_batches', 'INSERT'), \
                has_table_privilege('jixia_audit_retention', 'runtime.audit_archive_batches', 'UPDATE'), \
                has_table_privilege('jixia_audit_retention', 'runtime.audit_archive_batches', 'DELETE'), \
                has_table_privilege('jixia_audit_retention', 'runtime.audit_archive_batches', 'TRUNCATE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        archive_batch_privileges,
        (true, true, true, false, false),
        "jixia_audit_retention audit_archive_batches privileges"
    );

    let archive_other_privileges: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint \
         FROM information_schema.tables t \
         WHERE ((t.table_schema = 'core' AND t.table_name NOT IN ('audit_logs', 'tenants')) \
                OR (t.table_schema = 'runtime' AND t.table_name <> 'audit_archive_batches')) \
           AND ( \
             has_table_privilege('jixia_audit_retention', format('%I.%I', t.table_schema, t.table_name), 'SELECT') \
             OR has_table_privilege('jixia_audit_retention', format('%I.%I', t.table_schema, t.table_name), 'INSERT') \
             OR has_table_privilege('jixia_audit_retention', format('%I.%I', t.table_schema, t.table_name), 'UPDATE') \
             OR has_table_privilege('jixia_audit_retention', format('%I.%I', t.table_schema, t.table_name), 'DELETE') \
             OR has_table_privilege('jixia_audit_retention', format('%I.%I', t.table_schema, t.table_name), 'TRUNCATE') \
             OR has_table_privilege('jixia_audit_retention', format('%I.%I', t.table_schema, t.table_name), 'REFERENCES') \
             OR has_table_privilege('jixia_audit_retention', format('%I.%I', t.table_schema, t.table_name), 'TRIGGER') \
           )",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        archive_other_privileges, 0,
        "jixia_audit_retention may only access its explicit 0005 objects"
    );

    let archive_app_table_privileges: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint \
         FROM pg_class c \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         CROSS JOIN unnest(ARRAY['SELECT', 'INSERT', 'UPDATE', 'DELETE', 'TRUNCATE', 'REFERENCES', 'TRIGGER']) AS priv \
         WHERE n.nspname = 'runtime' AND c.relname = 'audit_archive_batches' \
           AND has_table_privilege('jixia_app', c.oid, priv)",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        archive_app_table_privileges, 0,
        "jixia_app must have zero privileges on runtime.audit_archive_batches"
    );

    let archive_app_function_privileges: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'runtime' \
           AND p.proname IN ( \
             'audit_retention_tenants', \
             'export_expired_audit_batch', \
             'register_audit_archive_batch', \
             'purge_archived_audit_chunk' \
           ) \
           AND has_function_privilege('jixia_app', p.oid, 'EXECUTE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        archive_app_function_privileges, 0,
        "jixia_app must have zero EXECUTE privileges on audit retention functions"
    );

    let audit_trigger_function: (bool, bool, bool) = sqlx::query_as(
        "SELECT p.prosecdef, \
                'search_path=pg_catalog' = ANY(coalesce(p.proconfig, ARRAY[]::text[])), \
                pg_get_functiondef(p.oid) LIKE '%jixia.audit_retention_purge%' \
                   AND pg_get_functiondef(p.oid) LIKE '%365 days%' \
                   AND pg_get_functiondef(p.oid) LIKE '%current_user%' \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'core' AND p.proname = 'prevent_audit_log_mutation'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        audit_trigger_function,
        (false, true, true),
        "audit append-only trigger function must remain SECURITY INVOKER with hardened 365-day purge gate"
    );

    let worker_role_flags: (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT rolsuper, rolbypassrls, rolcreatedb, rolcreaterole, rolcanlogin \
         FROM pg_roles WHERE rolname = 'jixia_outbox_worker'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        worker_role_flags,
        (false, true, false, false, false),
        "jixia_outbox_worker role flags"
    );

    let worker_schema_usage: (bool, bool) = sqlx::query_as(
        "SELECT has_schema_privilege('jixia_outbox_worker', 'core', 'USAGE'), \
                has_schema_privilege('jixia_outbox_worker', 'runtime', 'USAGE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(worker_schema_usage, (true, true));

    let worker_outbox_privileges: (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege('jixia_outbox_worker', 'core.outbox_events', 'SELECT'), \
                has_table_privilege('jixia_outbox_worker', 'core.outbox_events', 'DELETE'), \
                has_table_privilege('jixia_outbox_worker', 'core.outbox_events', 'INSERT'), \
                has_table_privilege('jixia_outbox_worker', 'core.outbox_events', 'UPDATE'), \
                has_table_privilege('jixia_outbox_worker', 'core.outbox_events', 'TRUNCATE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        worker_outbox_privileges,
        (true, true, false, false, false),
        "jixia_outbox_worker outbox privileges must be select and delete only"
    );

    let worker_receipt_privileges: (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege('jixia_outbox_worker', 'runtime.outbox_consumer_receipts', 'SELECT'), \
                has_table_privilege('jixia_outbox_worker', 'runtime.outbox_consumer_receipts', 'DELETE'), \
                has_table_privilege('jixia_outbox_worker', 'runtime.outbox_consumer_receipts', 'INSERT'), \
                has_table_privilege('jixia_outbox_worker', 'runtime.outbox_consumer_receipts', 'UPDATE'), \
                has_table_privilege('jixia_outbox_worker', 'runtime.outbox_consumer_receipts', 'TRUNCATE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        worker_receipt_privileges,
        (true, true, false, false, false),
        "jixia_outbox_worker receipt privileges must be select and delete only"
    );

    let worker_other_privileges: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint \
         FROM information_schema.tables t \
         WHERE ((t.table_schema = 'core' AND t.table_name <> 'outbox_events') OR (t.table_schema = 'runtime' AND t.table_name <> 'outbox_consumer_receipts')) \
           AND ( \
             has_table_privilege('jixia_outbox_worker', format('%I.%I', t.table_schema, t.table_name), 'SELECT') \
             OR has_table_privilege('jixia_outbox_worker', format('%I.%I', t.table_schema, t.table_name), 'INSERT') \
             OR has_table_privilege('jixia_outbox_worker', format('%I.%I', t.table_schema, t.table_name), 'UPDATE') \
             OR has_table_privilege('jixia_outbox_worker', format('%I.%I', t.table_schema, t.table_name), 'DELETE') \
             OR has_table_privilege('jixia_outbox_worker', format('%I.%I', t.table_schema, t.table_name), 'TRUNCATE') \
             OR has_table_privilege('jixia_outbox_worker', format('%I.%I', t.table_schema, t.table_name), 'REFERENCES') \
             OR has_table_privilege('jixia_outbox_worker', format('%I.%I', t.table_schema, t.table_name), 'TRIGGER') \
           )",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        worker_other_privileges, 0,
        "jixia_outbox_worker may only access outbox_events and outbox_consumer_receipts"
    );

    let worker_core_lookup_execute: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_proc p \
         JOIN pg_namespace n ON n.oid = p.pronamespace \
         WHERE n.nspname = 'core' \
           AND p.proname IN ('lookup_tenant_by_slug', 'lookup_tenant_by_id') \
           AND has_function_privilege('jixia_outbox_worker', p.oid, 'EXECUTE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        worker_core_lookup_execute, 0,
        "jixia_outbox_worker must not execute core lookup functions"
    );

    let receipt_app_privileges: (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT has_table_privilege('jixia_app', 'runtime.outbox_consumer_receipts', 'SELECT'), \
                has_table_privilege('jixia_app', 'runtime.outbox_consumer_receipts', 'INSERT'), \
                has_table_privilege('jixia_app', 'runtime.outbox_consumer_receipts', 'UPDATE'), \
                has_table_privilege('jixia_app', 'runtime.outbox_consumer_receipts', 'DELETE'), \
                has_table_privilege('jixia_app', 'runtime.outbox_consumer_receipts', 'TRUNCATE')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        receipt_app_privileges,
        (true, true, false, false, false),
        "jixia_app receipt privileges must be select and insert only"
    );

    let public_receipt_privileges: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_class c \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         CROSS JOIN LATERAL aclexplode(coalesce(c.relacl, acldefault('r', c.relowner))) acl \
         WHERE n.nspname = 'runtime' AND c.relname = 'outbox_consumer_receipts' AND acl.grantee = 0",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        public_receipt_privileges, 0,
        "PUBLIC must not access outbox_consumer_receipts"
    );

    let app_outbox_delete: bool = sqlx::query_scalar(
        "SELECT has_table_privilege('jixia_app', 'core.outbox_events', 'DELETE')",
    )
    .fetch_one(&pool)
    .await?;
    assert!(
        !app_outbox_delete,
        "jixia_app must not delete core.outbox_events directly"
    );

    let public_approval_privileges: i64 = sqlx::query_scalar(
        "SELECT count(*) \
         FROM pg_class c \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         CROSS JOIN LATERAL aclexplode(coalesce(c.relacl, acldefault('r', c.relowner))) acl \
         WHERE n.nspname = 'runtime' AND c.relname = 'approval_requests' AND acl.grantee = 0",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        public_approval_privileges, 0,
        "PUBLIC must not access approval_requests"
    );

    pool.close().await;
    Ok(())
}

#[test]
fn migration_baseline_catalog_zero_drift() {
    let Some(env) = support::load() else {
        return;
    };
    let baseline_url = match std::env::var("BASELINE_DATABASE_URL") {
        Ok(value) if !value.is_empty() => value,
        _ => {
            println!(
                "MIGRATION_BASELINE_DIFFERENTIAL_SKIPPED: set BASELINE_DATABASE_URL to a fresh PostgreSQL 19 database"
            );
            return;
        }
    };
    let outcome = sqlx::test_block_on(async move {
        run_baseline_differential(&baseline_url, &env.migrator_url).await
    });
    if let Err(error) = outcome {
        panic!("migration baseline differential failed: {error}");
    }
}

async fn run_baseline_differential(baseline_url: &str, migrator_url: &str) -> TestResult {
    run_migrations(migrator_url).await?;
    let mut baseline = PgConnection::connect(baseline_url).await?;
    let preexisting_core: i64 =
        sqlx::query_scalar("SELECT count(*) FROM pg_namespace WHERE nspname = 'core'")
            .fetch_one(&mut baseline)
            .await?;
    if preexisting_core != 0 {
        return Err("baseline database must be fresh; core schema already exists".into());
    }
    let raw_baseline_sql = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../contracts/database/v1/core-schema.sql"
    ))?;
    let create_role =
        "CREATE ROLE jixia_app NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS LOGIN;";
    if raw_baseline_sql.matches(create_role).count() != 1 {
        return Err("frozen baseline DDL must contain exactly one canonical CREATE ROLE jixia_app statement".into());
    }
    let baseline_sql = match role_attributes(&mut baseline).await? {
        Some(attributes) => {
            assert_jixia_app_attributes(attributes)?;
            raw_baseline_sql.replace(create_role, "")
        }
        None => raw_baseline_sql,
    };
    sqlx::raw_sql(AssertSqlSafe(baseline_sql))
        .execute(&mut baseline)
        .await?;
    let baseline_snapshot = catalog_snapshot(&mut baseline).await?;
    baseline.close().await?;

    let mut migrated = PgConnection::connect(migrator_url).await?;
    let migrated_snapshot = catalog_snapshot(&mut migrated).await?;
    migrated.close().await?;

    if baseline_snapshot != migrated_snapshot {
        let mut detail = String::from("core schema catalog drift detected:\n");
        for (left, right) in baseline_snapshot.iter().zip(migrated_snapshot.iter()) {
            if left != right {
                detail.push_str(&format!("direct={left} migrated={right}\n"));
            }
        }
        detail.push_str(&format!(
            "line counts direct={} migrated={}\n",
            baseline_snapshot.len(),
            migrated_snapshot.len()
        ));
        return Err(detail.into());
    }
    println!(
        "MIGRATION_BASELINE_DIFF_ZERO entries={}",
        baseline_snapshot.len()
    );
    Ok(())
}

type RoleAttributes = (String, bool, bool, bool, bool, bool, bool, bool, i32);

fn assert_jixia_app_attributes(attributes: RoleAttributes) -> Result<(), Box<dyn Error>> {
    let (
        name,
        superuser,
        inherit,
        create_role,
        create_db,
        login,
        replication,
        bypass_rls,
        connection_limit,
    ) = attributes;
    if name != "jixia_app"
        || superuser
        || !inherit
        || create_role
        || create_db
        || !login
        || replication
        || bypass_rls
        || connection_limit != -1
    {
        return Err(format!("existing role {name} does not match the least-privilege baseline attributes: superuser={superuser} inherit={inherit} create_role={create_role} create_db={create_db} login={login} replication={replication} bypass_rls={bypass_rls} connection_limit={connection_limit}").into());
    }
    Ok(())
}

async fn role_attributes(
    connection: &mut PgConnection,
) -> Result<Option<RoleAttributes>, sqlx::Error> {
    sqlx::query_as("SELECT rolname::text, rolsuper, rolinherit, rolcreaterole, rolcreatedb, rolcanlogin, rolreplication, rolbypassrls, rolconnlimit FROM pg_roles WHERE rolname='jixia_app'")
        .fetch_optional(connection)
        .await
}

async fn catalog_snapshot(connection: &mut PgConnection) -> Result<Vec<String>, sqlx::Error> {
    let mut snapshot = Vec::new();

    let tables: Vec<(String, String, bool, bool)> = sqlx::query_as(
        "SELECT c.relname, pg_get_userbyid(c.relowner), c.relrowsecurity, c.relforcerowsecurity \
         FROM pg_class c \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'core' AND c.relkind = 'r' \
         ORDER BY c.relname",
    )
    .fetch_all(&mut *connection)
    .await?;
    for (name, owner, rls, force_rls) in tables {
        snapshot.push(format!("TABLE|{name}|{owner}|{rls}|{force_rls}"));
    }

    let columns: Vec<(String, i16, String, String, bool, String)> = sqlx::query_as(
        "SELECT c.relname, a.attnum, a.attname, format_type(a.atttypid, a.atttypmod), \
                a.attnotnull, coalesce(pg_get_expr(d.adbin, d.adrelid), '') \
         FROM pg_attribute a \
         JOIN pg_class c ON c.oid = a.attrelid \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         LEFT JOIN pg_attrdef d ON d.adrelid = c.oid AND d.adnum = a.attnum \
         WHERE n.nspname = 'core' AND c.relkind = 'r' AND a.attnum > 0 AND NOT a.attisdropped \
         ORDER BY c.relname, a.attnum",
    )
    .fetch_all(&mut *connection)
    .await?;
    for (table, position, name, data_type, not_null, default_expr) in columns {
        snapshot.push(format!(
            "COLUMN|{table}|{position}|{name}|{data_type}|{not_null}|{default_expr}"
        ));
    }

    let constraints: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT c.relname, con.conname, con.contype::text, pg_get_constraintdef(con.oid, true) \
         FROM pg_constraint con \
         JOIN pg_class c ON c.oid = con.conrelid \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'core' AND c.relkind = 'r' \
         ORDER BY c.relname, con.conname",
    )
    .fetch_all(&mut *connection)
    .await?;
    for (table, name, kind, definition) in constraints {
        snapshot.push(format!("CONSTRAINT|{table}|{name}|{kind}|{definition}"));
    }

    let indexes: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT c.relname, i.relname, pg_get_indexdef(i.oid) \
         FROM pg_index x \
         JOIN pg_class c ON c.oid = x.indrelid \
         JOIN pg_class i ON i.oid = x.indexrelid \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'core' AND c.relkind = 'r' \
         ORDER BY c.relname, i.relname",
    )
    .fetch_all(&mut *connection)
    .await?;
    for (table, name, definition) in indexes {
        snapshot.push(format!("INDEX|{table}|{name}|{definition}"));
    }

    let policies: Vec<(String, String, String, String, String, String, String)> = sqlx::query_as(
        "SELECT tablename, policyname, permissive, roles::text, cmd, \
                coalesce(qual, ''), coalesce(with_check, '') \
         FROM pg_policies \
         WHERE schemaname = 'core' \
         ORDER BY tablename, policyname",
    )
    .fetch_all(&mut *connection)
    .await?;
    for (table, name, permissive, roles, command, qual, with_check) in policies {
        snapshot.push(format!(
            "POLICY|{table}|{name}|{permissive}|{roles}|{command}|{qual}|{with_check}"
        ));
    }

    let triggers: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT c.relname, t.tgname, pg_get_triggerdef(t.oid, true) \
         FROM pg_trigger t \
         JOIN pg_class c ON c.oid = t.tgrelid \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'core' AND NOT t.tgisinternal \
         ORDER BY c.relname, t.tgname",
    )
    .fetch_all(&mut *connection)
    .await?;
    for (table, name, definition) in triggers {
        snapshot.push(format!("TRIGGER|{table}|{name}|{definition}"));
    }

    let privileges: Vec<(String, String)> = sqlx::query_as(
        "SELECT c.relname, string_agg(priv, ',' ORDER BY priv) \
         FROM pg_class c \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         CROSS JOIN unnest(ARRAY['SELECT', 'INSERT', 'UPDATE', 'DELETE', 'TRUNCATE', 'REFERENCES', 'TRIGGER']) AS priv \
         WHERE n.nspname = 'core' AND c.relkind = 'r' \
           AND has_table_privilege('jixia_app', c.oid, priv) \
         GROUP BY c.relname \
         ORDER BY c.relname",
    )
    .fetch_all(&mut *connection)
    .await?;
    for (table, granted) in privileges {
        snapshot.push(format!("PRIVILEGE|{table}|{granted}"));
    }

    Ok(snapshot)
}
