mod support;

use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{AuditLogId, PrincipalId, PrincipalKind, TenantId, UuidString};
use jixia_domain_audit::{
    archive_jsonl_file_name, archive_manifest_file_name, format_archive_jsonl_line,
    AuditArchiveRecord,
};
use jixia_kernel::audit_retention::{
    AuditRetentionMaintenance, AuditRetentionOptions, AuditRetentionReport,
};
use jixia_kernel::{run_migrations, DbPools, GovernanceDenyAudit, KernelError};
use sha2::{Digest, Sha256};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Row};
use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

static AUDIT_TEST_LOCK: Mutex<()> = Mutex::new(());

fn serial_guard() -> MutexGuard<'static, ()> {
    AUDIT_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Clone, Copy)]
struct TenantSeed {
    tenant_id: TenantId,
    actor_id: PrincipalId,
}

async fn connect_superuser(url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new().max_connections(6).connect(url).await
}

async fn connect_app(url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new().max_connections(4).connect(url).await
}

async fn seed_tenant(superuser: &PgPool) -> Result<TenantSeed, sqlx::Error> {
    let tenant_id = TenantId::new_v7();
    let actor_id = PrincipalId::new_v7(PrincipalKind::Human);
    let suffix = tenant_id.as_uuid().to_string();
    let mut tx = superuser.begin().await?;
    sqlx::query("INSERT INTO core.tenants (id, slug, name) VALUES ($1, $2, $3)")
        .bind(tenant_id.as_uuid())
        .bind(format!("w4audit-{suffix}"))
        .bind(format!("Wave4 Audit {suffix}"))
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO core.principals (id, tenant_id, kind, email, display_name) \
         VALUES ($1, $2, 'human', $3, 'Audit Actor')",
    )
    .bind(actor_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(format!("audit-{suffix}@example.test"))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(TenantSeed {
        tenant_id,
        actor_id,
    })
}

async fn seed_expired_rows(
    superuser: &PgPool,
    tenant_id: TenantId,
    count: i64,
    age_seconds: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO core.audit_logs \
         (id, tenant_id, occurred_at, actor_principal_id, action, resource_kind, resource_id, \
          decision, reason_code, correlation_id, event_id) \
         SELECT uuidv7(), $1, now() - make_interval(secs => $2::double precision) \
                + (g * interval '1 microsecond'), NULL, 'wave4.audit.fixture', 'resource', \
                uuidv7(), 'allow', 'authz.allow', uuidv7(), NULL \
         FROM generate_series(1, $3::bigint) AS g",
    )
    .bind(tenant_id.as_uuid())
    .bind(age_seconds as f64)
    .bind(count)
    .execute(superuser)
    .await?;
    Ok(())
}

async fn seed_single_row(
    superuser: &PgPool,
    tenant_id: TenantId,
    offset_seconds: f64,
    action: &str,
) -> Result<AuditLogId, sqlx::Error> {
    let audit_id = AuditLogId::new_v7();
    sqlx::query(
        "INSERT INTO core.audit_logs \
         (id, tenant_id, occurred_at, actor_principal_id, action, resource_kind, resource_id, \
          decision, reason_code, correlation_id, event_id) \
         VALUES ($1, $2, now() + ($3::double precision * interval '1 second'), NULL, $4, \
                 'resource', uuidv7(), 'allow', 'authz.allow', uuidv7(), NULL)",
    )
    .bind(audit_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(offset_seconds)
    .bind(action)
    .execute(superuser)
    .await?;
    Ok(audit_id)
}

async fn cleanup_tenant(superuser: &PgPool, tenant_id: TenantId) -> TestResult {
    sqlx::query("DELETE FROM runtime.audit_archive_batches WHERE tenant_id = $1")
        .bind(tenant_id.as_uuid())
        .execute(superuser)
        .await?;
    let mut tx = superuser.begin().await?;
    sqlx::query("SET LOCAL ROLE jixia_audit_retention")
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT set_config('jixia.audit_retention_purge', 'on', true)")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "DELETE FROM core.audit_logs \
         WHERE tenant_id = $1 AND occurred_at < now() - interval '365 days'",
    )
    .bind(tenant_id.as_uuid())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

fn sqlstate(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => {
            database_error.code().map(|code| code.into_owned())
        }
        _ => None,
    }
}

fn is_sqlstate(
    result: &Result<sqlx::postgres::PgQueryResult, sqlx::Error>,
    expected: &str,
) -> bool {
    match result {
        Err(error) => sqlstate(error).as_deref() == Some(expected),
        Ok(_) => false,
    }
}

struct RegisterBatchArgs<'a> {
    batch_id: uuid::Uuid,
    tenant_id: uuid::Uuid,
    cutoff: SqlTimestamp,
    row_count: i64,
    min_occurred_at: SqlTimestamp,
    min_audit_id: uuid::Uuid,
    max_occurred_at: SqlTimestamp,
    max_audit_id: uuid::Uuid,
    sha256_hex: &'a str,
    archive_uri: &'a str,
}

async fn register_batch(
    pool: &PgPool,
    args: RegisterBatchArgs<'_>,
) -> Result<uuid::Uuid, sqlx::Error> {
    let returned: String = sqlx::query_scalar(
        "SELECT runtime.register_audit_archive_batch( \
           $1::core.jixia_uuidv7, $2::core.jixia_uuidv7, $3::timestamptz, $4::bigint, \
           $5::timestamptz, $6::core.jixia_uuidv7, $7::timestamptz, $8::core.jixia_uuidv7, \
           $9::text, $10::text)::text",
    )
    .bind(args.batch_id)
    .bind(args.tenant_id)
    .bind(args.cutoff)
    .bind(args.row_count)
    .bind(args.min_occurred_at)
    .bind(args.min_audit_id)
    .bind(args.max_occurred_at)
    .bind(args.max_audit_id)
    .bind(args.sha256_hex)
    .bind(args.archive_uri)
    .fetch_one(pool)
    .await?;
    uuid::Uuid::parse_str(&returned).map_err(|_| sqlx::Error::RowNotFound)
}

async fn expired_bounds(
    superuser: &PgPool,
    tenant_id: TenantId,
) -> Result<(SqlTimestamp, uuid::Uuid, SqlTimestamp, uuid::Uuid), Box<dyn Error + Send + Sync>> {
    let first = sqlx::query(
        "SELECT occurred_at, id::text AS id_text FROM core.audit_logs \
         WHERE tenant_id = $1 AND occurred_at < now() - interval '365 days' \
         ORDER BY occurred_at ASC, id ASC LIMIT 1",
    )
    .bind(tenant_id.as_uuid())
    .fetch_one(superuser)
    .await?;
    let last = sqlx::query(
        "SELECT occurred_at, id::text AS id_text FROM core.audit_logs \
         WHERE tenant_id = $1 AND occurred_at < now() - interval '365 days' \
         ORDER BY occurred_at DESC, id DESC LIMIT 1",
    )
    .bind(tenant_id.as_uuid())
    .fetch_one(superuser)
    .await?;
    let first_ts: SqlTimestamp = first.try_get("occurred_at")?;
    let first_id = uuid::Uuid::parse_str(&first.try_get::<String, _>("id_text")?)?;
    let last_ts: SqlTimestamp = last.try_get("occurred_at")?;
    let last_id = uuid::Uuid::parse_str(&last.try_get::<String, _>("id_text")?)?;
    Ok((first_ts, first_id, last_ts, last_id))
}

async fn cutoff_timestamp(superuser: &PgPool) -> Result<SqlTimestamp, sqlx::Error> {
    sqlx::query_scalar("SELECT now() - interval '365 days'")
        .fetch_one(superuser)
        .await
}

async fn audit_count(
    superuser: &PgPool,
    tenant_id: TenantId,
    expired_only: bool,
) -> Result<i64, sqlx::Error> {
    if expired_only {
        sqlx::query_scalar(
            "SELECT count(*) FROM core.audit_logs \
             WHERE tenant_id = $1 AND occurred_at < now() - interval '365 days'",
        )
        .bind(tenant_id.as_uuid())
        .fetch_one(superuser)
        .await
    } else {
        sqlx::query_scalar("SELECT count(*) FROM core.audit_logs WHERE tenant_id = $1")
            .bind(tenant_id.as_uuid())
            .fetch_one(superuser)
            .await
    }
}

fn container_log_deadlock_markers() -> Option<usize> {
    let output = Command::new("docker")
        .args(["logs", "postgres"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Some(text.matches("40P01").count())
}

fn temp_export_dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "jixia-wave4-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default()
    ))
}

#[test]
fn wave4_audit_migration_permissions_trigger_42501_and_register_validation() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let app_pool = connect_app(&env.app_url).await?;
        let seed = seed_tenant(&superuser).await?;
        let old_one =
            seed_single_row(&superuser, seed.tenant_id, -400.0 * 86_400.0, "wave4.old").await?;
        let old_two =
            seed_single_row(&superuser, seed.tenant_id, -380.0 * 86_400.0, "wave4.old").await?;
        let recent = seed_single_row(&superuser, seed.tenant_id, -10.0, "wave4.recent").await?;

        let runtime_tables: i64 =
            sqlx::query_scalar("SELECT count(*) FROM pg_tables WHERE schemaname = 'runtime'")
                .fetch_one(&superuser)
                .await?;
        assert_eq!(runtime_tables, 5);
        let audit_privileges: (bool, bool, bool, bool, bool) = sqlx::query_as(
            "SELECT has_table_privilege('jixia_audit_retention', 'core.audit_logs', 'SELECT'), \
                    has_table_privilege('jixia_audit_retention', 'core.audit_logs', 'INSERT'), \
                    has_table_privilege('jixia_audit_retention', 'core.audit_logs', 'DELETE'), \
                    has_table_privilege('jixia_audit_retention', 'core.audit_logs', 'UPDATE') \
                      OR has_any_column_privilege('jixia_audit_retention', 'core.audit_logs', 'UPDATE'), \
                    has_table_privilege('jixia_audit_retention', 'core.audit_logs', 'TRUNCATE')",
        )
        .fetch_one(&superuser)
        .await?;
        assert_eq!(audit_privileges, (true, true, true, false, false));
        let app_archive_privileges: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_class c \
             JOIN pg_namespace n ON n.oid = c.relnamespace \
             CROSS JOIN unnest(ARRAY['SELECT', 'INSERT', 'UPDATE', 'DELETE', 'TRUNCATE']) AS privilege \
             WHERE n.nspname = 'runtime' AND c.relname = 'audit_archive_batches' \
               AND has_table_privilege('jixia_app', c.oid, privilege)",
        )
        .fetch_one(&superuser)
        .await?;
        assert_eq!(app_archive_privileges, 0);
        let app_retention_function_privileges: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_proc p \
             JOIN pg_namespace n ON n.oid = p.pronamespace \
             WHERE n.nspname = 'runtime' \
               AND p.proname IN ('audit_retention_tenants', 'export_expired_audit_batch', \
                                 'register_audit_archive_batch', 'purge_archived_audit_chunk') \
               AND has_function_privilege('jixia_app', p.oid, 'EXECUTE')",
        )
        .fetch_one(&superuser)
        .await?;
        assert_eq!(app_retention_function_privileges, 0);
        let app_archive_select: Result<Vec<sqlx::postgres::PgRow>, sqlx::Error> =
            sqlx::query("SELECT * FROM runtime.audit_archive_batches")
                .fetch_all(&app_pool)
                .await;
        assert!(
            matches!(&app_archive_select, Err(error) if sqlstate(error).as_deref() == Some("42501"))
        );

        let superuser_update =
            sqlx::query("UPDATE core.audit_logs SET action = 'mutated' WHERE id = $1")
                .bind(old_one.as_uuid())
                .execute(&superuser)
                .await;
        assert!(
            is_sqlstate(&superuser_update, "42501"),
            "superuser UPDATE must return 42501"
        );
        let superuser_delete = sqlx::query("DELETE FROM core.audit_logs WHERE id = $1")
            .bind(old_one.as_uuid())
            .execute(&superuser)
            .await;
        assert!(
            is_sqlstate(&superuser_delete, "42501"),
            "superuser DELETE must return 42501"
        );

        let app_update = sqlx::query("UPDATE core.audit_logs SET action = 'mutated' WHERE id = $1")
            .bind(old_one.as_uuid())
            .execute(&app_pool)
            .await;
        assert!(
            is_sqlstate(&app_update, "42501"),
            "jixia_app UPDATE must return 42501"
        );
        let app_delete = sqlx::query("DELETE FROM core.audit_logs WHERE id = $1")
            .bind(old_one.as_uuid())
            .execute(&app_pool)
            .await;
        assert!(
            is_sqlstate(&app_delete, "42501"),
            "jixia_app DELETE must return 42501"
        );

        let mut tx_update = superuser.begin().await?;
        sqlx::query("SET LOCAL ROLE jixia_audit_retention")
            .execute(&mut *tx_update)
            .await?;
        let retention_update =
            sqlx::query("UPDATE core.audit_logs SET action = 'mutated' WHERE id = $1")
                .bind(old_one.as_uuid())
                .execute(&mut *tx_update)
                .await;
        assert!(
            is_sqlstate(&retention_update, "42501"),
            "retention role UPDATE must return 42501"
        );
        tx_update.rollback().await?;

        let mut tx_no_guc = superuser.begin().await?;
        sqlx::query("SET LOCAL ROLE jixia_audit_retention")
            .execute(&mut *tx_no_guc)
            .await?;
        let retention_delete_without_guc = sqlx::query("DELETE FROM core.audit_logs WHERE id = $1")
            .bind(old_one.as_uuid())
            .execute(&mut *tx_no_guc)
            .await;
        assert!(
            is_sqlstate(&retention_delete_without_guc, "42501"),
            "retention role DELETE without purge GUC must return 42501"
        );
        tx_no_guc.rollback().await?;

        let mut tx_recent = superuser.begin().await?;
        sqlx::query("SET LOCAL ROLE jixia_audit_retention")
            .execute(&mut *tx_recent)
            .await?;
        sqlx::query("SELECT set_config('jixia.audit_retention_purge', 'on', true)")
            .execute(&mut *tx_recent)
            .await?;
        let retention_delete_recent = sqlx::query("DELETE FROM core.audit_logs WHERE id = $1")
            .bind(recent.as_uuid())
            .execute(&mut *tx_recent)
            .await;
        assert!(
            is_sqlstate(&retention_delete_recent, "42501"),
            "retention role DELETE of a row younger than 365 days must return 42501"
        );
        tx_recent.rollback().await?;

        let mut tx_guc = superuser.begin().await?;
        sqlx::query("SET LOCAL ROLE jixia_audit_retention")
            .execute(&mut *tx_guc)
            .await?;
        sqlx::query("SELECT set_config('jixia.audit_retention_purge', 'on', true)")
            .execute(&mut *tx_guc)
            .await?;
        let retention_update_with_guc =
            sqlx::query("UPDATE core.audit_logs SET action = 'mutated' WHERE id = $1")
                .bind(old_one.as_uuid())
                .execute(&mut *tx_guc)
                .await;
        assert!(
            is_sqlstate(&retention_update_with_guc, "42501"),
            "retention role UPDATE with purge GUC must return 42501"
        );
        tx_guc.rollback().await?;

        let mut tx_old = superuser.begin().await?;
        sqlx::query("SET LOCAL ROLE jixia_audit_retention")
            .execute(&mut *tx_old)
            .await?;
        sqlx::query("SELECT set_config('jixia.audit_retention_purge', 'on', true)")
            .execute(&mut *tx_old)
            .await?;
        let retention_delete_old = sqlx::query("DELETE FROM core.audit_logs WHERE id = $1")
            .bind(old_one.as_uuid())
            .execute(&mut *tx_old)
            .await;
        assert!(
            retention_delete_old.is_ok(),
            "retention role may delete expired rows only"
        );
        tx_old.commit().await?;

        let mut tx_super = superuser.begin().await?;
        sqlx::query("SELECT set_config('jixia.audit_retention_purge', 'on', true)")
            .execute(&mut *tx_super)
            .await?;
        let superuser_recent_delete = sqlx::query("DELETE FROM core.audit_logs WHERE id = $1")
            .bind(recent.as_uuid())
            .execute(&mut *tx_super)
            .await;
        assert!(
            is_sqlstate(&superuser_recent_delete, "42501"),
            "superuser DELETE of a row younger than 365 days must return 42501"
        );
        tx_super.rollback().await?;

        let cutoff = cutoff_timestamp(&superuser).await?;
        let sha = "a".repeat(64);
        let bounds = expired_bounds(&superuser, seed.tenant_id).await?;
        let valid_batch = uuid::Uuid::now_v7();
        let invalid_v4 = uuid::Uuid::parse_str("01900000-0000-4000-8000-000000000001")?;
        let invalid_result = register_batch(
            &superuser,
            RegisterBatchArgs {
                batch_id: invalid_v4,
                tenant_id: seed.tenant_id.as_uuid(),
                cutoff,
                row_count: 1,
                min_occurred_at: bounds.0,
                min_audit_id: bounds.1,
                max_occurred_at: bounds.2,
                max_audit_id: bounds.3,
                sha256_hex: &sha,
                archive_uri: "invalid.jsonl",
            },
        )
        .await;
        let invalid_error = match invalid_result {
            Err(error) => error,
            Ok(_) => return Err("non-UUIDv7 batch id must be rejected by the domain".into()),
        };
        assert_eq!(sqlstate(&invalid_error).as_deref(), Some("23514"));

        let first_registered = register_batch(
            &superuser,
            RegisterBatchArgs {
                batch_id: valid_batch,
                tenant_id: seed.tenant_id.as_uuid(),
                cutoff,
                row_count: 1,
                min_occurred_at: bounds.0,
                min_audit_id: bounds.1,
                max_occurred_at: bounds.2,
                max_audit_id: bounds.3,
                sha256_hex: &sha,
                archive_uri: "valid.jsonl",
            },
        )
        .await?;
        assert_eq!(first_registered, valid_batch);
        let duplicate = register_batch(
            &superuser,
            RegisterBatchArgs {
                batch_id: valid_batch,
                tenant_id: seed.tenant_id.as_uuid(),
                cutoff,
                row_count: 1,
                min_occurred_at: bounds.0,
                min_audit_id: bounds.1,
                max_occurred_at: bounds.2,
                max_audit_id: bounds.3,
                sha256_hex: &sha,
                archive_uri: "duplicate.jsonl",
            },
        )
        .await;
        let duplicate_error = match duplicate {
            Err(error) => error,
            Ok(_) => return Err("duplicate batch id must be rejected by the primary key".into()),
        };
        assert_eq!(sqlstate(&duplicate_error).as_deref(), Some("23505"));

        let recent_cutoff_query = sqlx::query_scalar::<_, uuid::Uuid>(
            "SELECT runtime.register_audit_archive_batch( \
               $1::core.jixia_uuidv7, $2::core.jixia_uuidv7, now() - interval '300 days', 1, \
               $3::timestamptz, $4::core.jixia_uuidv7, $5::timestamptz, $6::core.jixia_uuidv7, \
               $7::text, $8::text)",
        )
        .bind(uuid::Uuid::now_v7())
        .bind(seed.tenant_id.as_uuid())
        .bind(bounds.0)
        .bind(bounds.1)
        .bind(bounds.2)
        .bind(bounds.3)
        .bind(&sha)
        .bind("recent-cutoff.jsonl")
        .fetch_one(&superuser)
        .await;
        let recent_cutoff_error = match recent_cutoff_query {
            Err(error) => error,
            Ok(_) => {
                return Err("register with a cutoff newer than 365 days must be rejected".into())
            }
        };
        assert_eq!(sqlstate(&recent_cutoff_error).as_deref(), Some("22023"));

        let bad_sha_result = register_batch(
            &superuser,
            RegisterBatchArgs {
                batch_id: uuid::Uuid::now_v7(),
                tenant_id: seed.tenant_id.as_uuid(),
                cutoff,
                row_count: 1,
                min_occurred_at: bounds.0,
                min_audit_id: bounds.1,
                max_occurred_at: bounds.2,
                max_audit_id: bounds.3,
                sha256_hex: "short",
                archive_uri: "bad-sha.jsonl",
            },
        )
        .await;
        let bad_sha_error = match bad_sha_result {
            Err(error) => error,
            Ok(_) => return Err("invalid sha256 must be rejected".into()),
        };
        assert_eq!(sqlstate(&bad_sha_error).as_deref(), Some("22023"));

        let purge_correlation = uuid::Uuid::now_v7();
        let chunk: (i64, bool) = sqlx::query_as(
            "SELECT deleted_rows, batch_completed FROM runtime.purge_archived_audit_chunk( \
               $1::core.jixia_uuidv7, $2::core.jixia_uuidv7, 10, $3::uuid)",
        )
        .bind(valid_batch)
        .bind(seed.tenant_id.as_uuid())
        .bind(purge_correlation)
        .fetch_one(&superuser)
        .await?;
        assert_eq!(chunk, (1, true));
        let repeated: (i64, bool) = sqlx::query_as(
            "SELECT deleted_rows, batch_completed FROM runtime.purge_archived_audit_chunk( \
               $1::core.jixia_uuidv7, $2::core.jixia_uuidv7, 10, $3::uuid)",
        )
        .bind(valid_batch)
        .bind(seed.tenant_id.as_uuid())
        .bind(purge_correlation)
        .fetch_one(&superuser)
        .await?;
        assert_eq!(repeated, (0, true));

        let recent_cutoff_batch = uuid::Uuid::now_v7();
        sqlx::query(
            "INSERT INTO runtime.audit_archive_batches \
             (id, tenant_id, cutoff_occurred_at, row_count, min_occurred_at, min_audit_id, \
              max_occurred_at, max_audit_id, sha256_hex, archive_uri, status) \
             VALUES ($1, $2, now() - interval '300 days', 1, $3, $4, $5, $6, $7, 'recent-cutoff.jsonl', 'exported')",
        )
        .bind(recent_cutoff_batch)
        .bind(seed.tenant_id.as_uuid())
        .bind(bounds.0)
        .bind(bounds.1)
        .bind(bounds.2)
        .bind(bounds.3)
        .bind(&sha)
        .execute(&superuser)
        .await?;
        let purge_recent_cutoff = sqlx::query_scalar::<_, bool>(
            "SELECT batch_completed FROM runtime.purge_archived_audit_chunk( \
               $1::core.jixia_uuidv7, $2::core.jixia_uuidv7, 10, $3::uuid)",
        )
        .bind(recent_cutoff_batch)
        .bind(seed.tenant_id.as_uuid())
        .bind(uuid::Uuid::now_v7())
        .fetch_one(&superuser)
        .await;
        let purge_recent_error = match purge_recent_cutoff {
            Err(error) => error,
            Ok(_) => return Err("purge must re-check the 365-day cutoff floor".into()),
        };
        assert_eq!(sqlstate(&purge_recent_error).as_deref(), Some("22023"));
        sqlx::query("DELETE FROM runtime.audit_archive_batches WHERE id = $1")
            .bind(recent_cutoff_batch)
            .execute(&superuser)
            .await?;

        assert!(old_two.as_uuid() != recent.as_uuid());
        cleanup_tenant(&superuser, seed.tenant_id).await?;
        superuser.close().await;
        app_pool.close().await;
        println!(
            "W4_TRIGGER_42501 AND_REGISTER_VALIDATION old_update=true recent_delete=true app_zero_privileges=true"
        );
        Ok::<(), Box<dyn Error + Send + Sync>>(())
    });
    if let Err(error) = outcome {
        panic!("wave4 audit migration and trigger test failed: {error}");
    }
}

#[test]
fn wave4_audit_archive_batches_force_rls_mutation_gate() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let seed_a = seed_tenant(&superuser).await?;
        let seed_b = seed_tenant(&superuser).await?;
        let cutoff = cutoff_timestamp(&superuser).await?;
        let old_a =
            seed_single_row(&superuser, seed_a.tenant_id, -400.0 * 86_400.0, "wave4.rls").await?;
        let old_b =
            seed_single_row(&superuser, seed_b.tenant_id, -400.0 * 86_400.0, "wave4.rls").await?;
        let bounds_a = expired_bounds(&superuser, seed_a.tenant_id).await?;
        let bounds_b = expired_bounds(&superuser, seed_b.tenant_id).await?;
        let _ = (old_a, old_b, cutoff);

        sqlx::query("CREATE ROLE jixia_w4_rls_probe NOLOGIN")
            .execute(&superuser)
            .await?;
        sqlx::query("GRANT USAGE ON SCHEMA runtime, core TO jixia_w4_rls_probe")
            .execute(&superuser)
            .await?;
        sqlx::query("GRANT SELECT ON core.tenants TO jixia_w4_rls_probe")
            .execute(&superuser)
            .await?;
        sqlx::query(
            "GRANT SELECT, INSERT, UPDATE ON runtime.audit_archive_batches TO jixia_w4_rls_probe",
        )
        .execute(&superuser)
        .await?;

        async fn cross_insert(
            superuser: &PgPool,
            setting_tenant: TenantId,
            row_tenant: TenantId,
            bounds: (SqlTimestamp, uuid::Uuid, SqlTimestamp, uuid::Uuid),
            cutoff: SqlTimestamp,
        ) -> Result<(), sqlx::Error> {
            let mut tx = superuser.begin().await?;
            sqlx::query("SET LOCAL ROLE jixia_w4_rls_probe")
                .execute(&mut *tx)
                .await?;
            sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
                .bind(setting_tenant.as_uuid().to_string())
                .execute(&mut *tx)
                .await?;
            let result = sqlx::query(
                "INSERT INTO runtime.audit_archive_batches \
                 (id, tenant_id, cutoff_occurred_at, row_count, min_occurred_at, min_audit_id, \
                  max_occurred_at, max_audit_id, sha256_hex, archive_uri, status) \
                 VALUES ($1, $2, $3, 1, $4, $5, $6, $7, $8, 'probe.jsonl', 'exported')",
            )
            .bind(uuid::Uuid::now_v7())
            .bind(row_tenant.as_uuid())
            .bind(cutoff)
            .bind(bounds.0)
            .bind(bounds.1)
            .bind(bounds.2)
            .bind(bounds.3)
            .bind("a".repeat(64))
            .execute(&mut *tx)
            .await
            .map(|_| ());
            let _ = tx.rollback().await;
            result
        }

        let baseline = cross_insert(
            &superuser,
            seed_a.tenant_id,
            seed_b.tenant_id,
            bounds_b,
            cutoff,
        )
        .await;
        assert!(matches!(&baseline, Err(error) if sqlstate(error).as_deref() == Some("42501")));

        sqlx::query(
            "ALTER POLICY audit_archive_batches_tenant_isolation \
             ON runtime.audit_archive_batches WITH CHECK (true)",
        )
        .execute(&superuser)
        .await?;
        let mutated = cross_insert(
            &superuser,
            seed_a.tenant_id,
            seed_b.tenant_id,
            bounds_b,
            cutoff,
        )
        .await;
        sqlx::query(
            "ALTER POLICY audit_archive_batches_tenant_isolation \
             ON runtime.audit_archive_batches \
             USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid) \
             WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)",
        )
        .execute(&superuser)
        .await?;
        let restored = cross_insert(
            &superuser,
            seed_a.tenant_id,
            seed_b.tenant_id,
            bounds_b,
            cutoff,
        )
        .await;

        sqlx::query("REVOKE ALL ON runtime.audit_archive_batches FROM jixia_w4_rls_probe")
            .execute(&superuser)
            .await?;
        sqlx::query("REVOKE ALL ON SCHEMA runtime, core FROM jixia_w4_rls_probe")
            .execute(&superuser)
            .await?;
        sqlx::query("REVOKE SELECT ON core.tenants FROM jixia_w4_rls_probe")
            .execute(&superuser)
            .await?;
        sqlx::query("DROP ROLE jixia_w4_rls_probe")
            .execute(&superuser)
            .await?;
        let _ = bounds_a;

        assert!(
            mutated.is_ok(),
            "weakened policy must accept cross-tenant insert"
        );
        assert!(matches!(&restored, Err(error) if sqlstate(error).as_deref() == Some("42501")));
        println!("W4_ARCHIVE_RLS_MUTATION mutation_detected=true restored_fail_closed=true");
        cleanup_tenant(&superuser, seed_a.tenant_id).await?;
        cleanup_tenant(&superuser, seed_b.tenant_id).await?;
        superuser.close().await;
        Ok::<(), Box<dyn Error + Send + Sync>>(())
    });
    if let Err(error) = outcome {
        panic!("wave4 audit archive batch FORCE RLS mutation gate failed: {error}");
    }
}

#[test]
fn wave4_audit_chunk_purge_conservation_summary_and_idempotency() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let seed = seed_tenant(&superuser).await?;
        seed_expired_rows(&superuser, seed.tenant_id, 5, 400 * 86_400).await?;
        seed_single_row(&superuser, seed.tenant_id, -10.0, "wave4.recent").await?;
        let export_dir = temp_export_dir("chunk");
        let options = AuditRetentionOptions {
            export_dir: export_dir.clone(),
            batch_size: 2,
            cutoff: None,
            dry_run: false,
        };
        let mut maintenance = AuditRetentionMaintenance::connect(&env.migrator_url).await?;
        let export_report = maintenance.export_only(&options).await?;
        assert!(export_report.exported_batches >= 1);
        maintenance.close().await?;

        let batch_row = sqlx::query(
            "SELECT id::text AS id_text, row_count, purged_rows, status, archive_uri \
             FROM runtime.audit_archive_batches WHERE tenant_id = $1 ORDER BY exported_at DESC, id DESC LIMIT 1",
        )
        .bind(seed.tenant_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        let batch_id = uuid::Uuid::parse_str(&batch_row.try_get::<String, _>("id_text")?)?;
        assert_eq!(batch_row.try_get::<i64, _>("row_count")?, 5);
        assert_eq!(batch_row.try_get::<String, _>("status")?, "exported");
        let archive_uri: String = batch_row.try_get("archive_uri")?;
        let tenant_external = seed.tenant_id.to_external();
        assert_eq!(
            archive_uri,
            archive_jsonl_file_name(&tenant_external, &batch_id.to_string())
        );
        let jsonl_path = export_dir.join(&archive_uri);
        let manifest_path = export_dir.join(archive_manifest_file_name(
            &tenant_external,
            &batch_id.to_string(),
        ));
        let jsonl_bytes = fs::read(&jsonl_path)?;
        let computed_sha = digest_hex(&Sha256::digest(&jsonl_bytes));
        let manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&manifest_path)?)?;
        assert_eq!(manifest["sha256_hex"].as_str(), Some(computed_sha.as_str()));
        assert_eq!(manifest["row_count"].as_u64(), Some(5));
        let first_line = jsonl_bytes
            .split(|byte| *byte == b'\n')
            .next()
            .ok_or("missing first JSONL line")?;
        let parsed_line: serde_json::Value = serde_json::from_slice(first_line)?;
        assert_eq!(parsed_line["actor_principal_id"], serde_json::Value::Null);
        let ordered_record = AuditArchiveRecord {
            id: "01900000-0000-7000-8000-000000000001",
            tenant_id: "01900000-0000-7000-8000-000000000002",
            occurred_at: jixia_contracts::UtcTimestamp::parse("2025-01-01T00:00:00Z")?,
            actor_principal_id: None,
            delegated_by_principal_id: None,
            action: "wave4.audit.fixture",
            resource_kind: "resource",
            resource_id: None,
            decision: "allow",
            reason_code: "authz.allow",
            correlation_id: "01900000-0000-7000-8000-000000000003",
            event_id: None,
        };
        let rendered = format_archive_jsonl_line(&ordered_record);
        let reparsed: serde_json::Value = serde_json::from_str(&rendered)?;
        assert_eq!(reparsed["id"], "01900000-0000-7000-8000-000000000001");

        let correlation_id = uuid::Uuid::now_v7();
        let mut chunk_results = Vec::new();
        loop {
            let chunk: (i64, bool) = sqlx::query_as(
                "SELECT deleted_rows, batch_completed FROM runtime.purge_archived_audit_chunk( \
                   $1::core.jixia_uuidv7, $2::core.jixia_uuidv7, 2, $3::uuid)",
            )
            .bind(batch_id)
            .bind(seed.tenant_id.as_uuid())
            .bind(correlation_id)
            .fetch_one(&superuser)
            .await?;
            chunk_results.push(chunk);
            if chunk.1 {
                break;
            }
        }
        assert_eq!(chunk_results, vec![(2, false), (2, false), (1, true)]);
        let after_rows = sqlx::query(
            "SELECT status, purged_rows, purged_at IS NOT NULL AS purged_at_set \
             FROM runtime.audit_archive_batches WHERE id = $1",
        )
        .bind(batch_id)
        .fetch_one(&superuser)
        .await?;
        assert_eq!(after_rows.try_get::<String, _>("status")?, "purged");
        assert_eq!(after_rows.try_get::<i64, _>("purged_rows")?, 5);
        assert!(after_rows.try_get::<bool, _>("purged_at_set")?);
        let summary_rows = sqlx::query(
            "SELECT actor_principal_id IS NULL AS actor_null, \
                    delegated_by_principal_id IS NULL AS delegated_null, \
                    resource_kind, resource_id IS NULL AS resource_null, decision, \
                    reason_code, correlation_id, event_id IS NULL AS event_null \
             FROM core.audit_logs \
             WHERE tenant_id = $1 AND action = 'audit.retention.purged'",
        )
        .bind(seed.tenant_id.as_uuid())
        .fetch_all(&superuser)
        .await?;
        assert_eq!(summary_rows.len(), 1);
        let summary = &summary_rows[0];
        assert!(summary.try_get::<bool, _>("actor_null")?);
        assert!(summary.try_get::<bool, _>("delegated_null")?);
        assert_eq!(summary.try_get::<String, _>("resource_kind")?, "audit_log");
        assert!(summary.try_get::<bool, _>("resource_null")?);
        assert_eq!(summary.try_get::<String, _>("decision")?, "allow");
        assert_eq!(
            summary.try_get::<String, _>("reason_code")?,
            "maintenance.audit_retention_purged"
        );
        assert_eq!(
            summary
                .try_get::<uuid::Uuid, _>("correlation_id")?
                .to_string(),
            correlation_id.to_string()
        );
        assert!(summary.try_get::<bool, _>("event_null")?);
        let repeated: (i64, bool) = sqlx::query_as(
            "SELECT deleted_rows, batch_completed FROM runtime.purge_archived_audit_chunk( \
               $1::core.jixia_uuidv7, $2::core.jixia_uuidv7, 2, $3::uuid)",
        )
        .bind(batch_id)
        .bind(seed.tenant_id.as_uuid())
        .bind(correlation_id)
        .fetch_one(&superuser)
        .await?;
        assert_eq!(repeated, (0, true));
        assert_eq!(audit_count(&superuser, seed.tenant_id, true).await?, 0);
        assert_eq!(audit_count(&superuser, seed.tenant_id, false).await?, 2);

        let overflow_tenant = seed_tenant(&superuser).await?;
        seed_expired_rows(&superuser, overflow_tenant.tenant_id, 2, 400 * 86_400).await?;
        let overflow_bounds = expired_bounds(&superuser, overflow_tenant.tenant_id).await?;
        let overflow_batch_id = uuid::Uuid::now_v7();
        let overflow_cutoff = cutoff_timestamp(&superuser).await?;
        let overflow_sha = "b".repeat(64);
        register_batch(
            &superuser,
            RegisterBatchArgs {
                batch_id: overflow_batch_id,
                tenant_id: overflow_tenant.tenant_id.as_uuid(),
                cutoff: overflow_cutoff,
                row_count: 1,
                min_occurred_at: overflow_bounds.0,
                min_audit_id: overflow_bounds.1,
                max_occurred_at: overflow_bounds.2,
                max_audit_id: overflow_bounds.3,
                sha256_hex: &overflow_sha,
                archive_uri: "overflow.jsonl",
            },
        )
        .await?;
        let overflow_purge = sqlx::query_scalar::<_, bool>(
            "SELECT batch_completed FROM runtime.purge_archived_audit_chunk( \
               $1::core.jixia_uuidv7, $2::core.jixia_uuidv7, 10, $3::uuid)",
        )
        .bind(overflow_batch_id)
        .bind(overflow_tenant.tenant_id.as_uuid())
        .bind(uuid::Uuid::now_v7())
        .fetch_one(&superuser)
        .await;
        let overflow_error = match overflow_purge {
            Err(error) => error,
            Ok(_) => return Err("purge must reject exceeding registered row_count".into()),
        };
        assert_eq!(sqlstate(&overflow_error).as_deref(), Some("22023"));
        assert_eq!(
            audit_count(&superuser, overflow_tenant.tenant_id, true).await?,
            2
        );

        cleanup_tenant(&superuser, seed.tenant_id).await?;
        cleanup_tenant(&superuser, overflow_tenant.tenant_id).await?;
        superuser.close().await;
        let _ = fs::remove_dir_all(&export_dir);
        println!("W4_CHUNK_PURGE chunks=2,2,1 deleted=5 summary_rows=1 conservation_rejected=true");
        Ok::<(), Box<dyn Error + Send + Sync>>(())
    });
    if let Err(error) = outcome {
        panic!("wave4 audit chunk purge test failed: {error}");
    }
}

#[test]
fn wave4_audit_recovery_tamper_rejection_and_idempotent_rerun() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let seed = seed_tenant(&superuser).await?;
        seed_expired_rows(&superuser, seed.tenant_id, 4, 400 * 86_400).await?;
        seed_single_row(&superuser, seed.tenant_id, -10.0, "wave4.recent").await?;
        let export_dir = temp_export_dir("recovery");
        let options = AuditRetentionOptions {
            export_dir: export_dir.clone(),
            batch_size: 2,
            cutoff: None,
            dry_run: false,
        };
        let mut maintenance = AuditRetentionMaintenance::connect(&env.migrator_url).await?;
        let export_report = maintenance.export_only(&options).await?;
        assert!(export_report.exported_batches >= 1);
        maintenance.close().await?;

        let batch_row = sqlx::query(
            "SELECT id::text AS id_text, archive_uri FROM runtime.audit_archive_batches \
             WHERE tenant_id = $1 ORDER BY exported_at DESC, id DESC LIMIT 1",
        )
        .bind(seed.tenant_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        let batch_id = batch_row.try_get::<String, _>("id_text")?;
        let archive_uri: String = batch_row.try_get("archive_uri")?;
        let tenant_external = seed.tenant_id.to_external();
        let jsonl_path = export_dir.join(&archive_uri);
        let manifest_path =
            export_dir.join(archive_manifest_file_name(&tenant_external, &batch_id));
        let original_jsonl = fs::read(&jsonl_path)?;
        let original_manifest = fs::read(&manifest_path)?;

        fs::write(&jsonl_path, b"{not-valid-json\n")?;
        let mut maintenance = AuditRetentionMaintenance::connect(&env.migrator_url).await?;
        let tampered = maintenance.run(&options).await;
        maintenance.close().await?;
        assert!(
            matches!(&tampered, Err(KernelError::AuditArchive(_))),
            "tampered JSONL must be rejected with an explicit archive error"
        );
        assert_eq!(audit_count(&superuser, seed.tenant_id, true).await?, 4);
        let status_after_tamper: String = sqlx::query_scalar(
            "SELECT status FROM runtime.audit_archive_batches WHERE tenant_id = $1 ORDER BY exported_at DESC, id DESC LIMIT 1",
        )
        .bind(seed.tenant_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(status_after_tamper, "exported");

        fs::write(&jsonl_path, &original_jsonl)?;
        let mut maintenance = AuditRetentionMaintenance::connect(&env.migrator_url).await?;
        let recovered = maintenance.run(&options).await?;
        maintenance.close().await?;
        assert_eq!(recovered.recovered_batches, 1);
        assert_eq!(recovered.purged_rows, 4);
        assert_eq!(audit_count(&superuser, seed.tenant_id, true).await?, 0);
        let summary_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM core.audit_logs \
             WHERE tenant_id = $1 AND action = 'audit.retention.purged'",
        )
        .bind(seed.tenant_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(summary_count, 1);

        let mut maintenance = AuditRetentionMaintenance::connect(&env.migrator_url).await?;
        let rerun = maintenance.run(&options).await?;
        maintenance.close().await?;
        assert_eq!(rerun.recovered_batches, 0);
        assert_eq!(rerun.exported_batches, 0);
        assert_eq!(rerun.purged_batches, 0);
        let summary_after_rerun: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM core.audit_logs \
             WHERE tenant_id = $1 AND action = 'audit.retention.purged'",
        )
        .bind(seed.tenant_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(summary_after_rerun, 1);

        let second = seed_tenant(&superuser).await?;
        seed_expired_rows(&superuser, second.tenant_id, 2, 400 * 86_400).await?;
        let mut maintenance = AuditRetentionMaintenance::connect(&env.migrator_url).await?;
        let _ = maintenance.export_only(&options).await?;
        maintenance.close().await?;
        let second_batch = sqlx::query(
            "SELECT id::text AS id_text, archive_uri FROM runtime.audit_archive_batches \
             WHERE tenant_id = $1 ORDER BY exported_at DESC, id DESC LIMIT 1",
        )
        .bind(second.tenant_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        let second_batch_id = second_batch.try_get::<String, _>("id_text")?;
        let second_archive_uri: String = second_batch.try_get("archive_uri")?;
        let second_manifest_path = export_dir.join(archive_manifest_file_name(
            &second.tenant_id.to_external(),
            &second_batch_id,
        ));
        let second_jsonl_path = export_dir.join(&second_archive_uri);
        let second_manifest = fs::read(&second_manifest_path)?;
        fs::write(&second_manifest_path, b"{broken-manifest")?;
        let mut maintenance = AuditRetentionMaintenance::connect(&env.migrator_url).await?;
        let manifest_broken = maintenance.run(&options).await;
        maintenance.close().await?;
        assert!(matches!(
            &manifest_broken,
            Err(KernelError::AuditArchive(_))
        ));
        assert_eq!(audit_count(&superuser, second.tenant_id, true).await?, 2);
        fs::remove_file(&second_manifest_path)?;
        let mut maintenance = AuditRetentionMaintenance::connect(&env.migrator_url).await?;
        let manifest_missing = maintenance.run(&options).await;
        maintenance.close().await?;
        assert!(matches!(
            &manifest_missing,
            Err(KernelError::AuditArchive(_))
        ));
        assert_eq!(audit_count(&superuser, second.tenant_id, true).await?, 2);
        assert!(second_jsonl_path.exists());
        fs::write(&second_manifest_path, second_manifest)?;
        let mut maintenance = AuditRetentionMaintenance::connect(&env.migrator_url).await?;
        let second_recovered = maintenance.run(&options).await?;
        maintenance.close().await?;
        assert_eq!(second_recovered.recovered_batches, 1);
        assert_eq!(audit_count(&superuser, second.tenant_id, true).await?, 0);
        let _ = original_manifest;

        cleanup_tenant(&superuser, seed.tenant_id).await?;
        cleanup_tenant(&superuser, second.tenant_id).await?;
        superuser.close().await;
        let _ = fs::remove_dir_all(&export_dir);
        println!(
            "W4_RECOVERY_TAMPER_DETECTED tampered_zero_delete=true restored_recovered=true rerun_idempotent=true"
        );
        Ok::<(), Box<dyn Error + Send + Sync>>(())
    });
    if let Err(error) = outcome {
        panic!("wave4 audit recovery and tamper test failed: {error}");
    }
}

#[test]
fn wave4_audit_explain_plans_hit_occurred_index_without_audit_seq_scan() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let target = seed_tenant(&superuser).await?;
        let decoy = seed_tenant(&superuser).await?;
        seed_expired_rows(&superuser, target.tenant_id, 300, 400 * 86_400).await?;
        seed_expired_rows(&superuser, decoy.tenant_id, 12_000, 400 * 86_400).await?;
        sqlx::query("ANALYZE core.audit_logs")
            .execute(&superuser)
            .await?;
        sqlx::query("ANALYZE core.tenants")
            .execute(&superuser)
            .await?;
        sqlx::query("ANALYZE runtime.audit_archive_batches")
            .execute(&superuser)
            .await?;

        let tenants_plan: Vec<(String,)> = sqlx::query_as(AssertSqlSafe(
            "EXPLAIN (ANALYZE, BUFFERS, FORMAT TEXT) \
             SELECT t.id FROM core.tenants AS t \
             WHERE EXISTS ( \
               SELECT 1 FROM ( \
                 SELECT 1 FROM core.audit_logs AS a \
                 WHERE a.tenant_id = t.id AND a.occurred_at < now() - interval '365 days' \
                 ORDER BY a.occurred_at DESC LIMIT 1 \
               ) AS expired \
             ) ORDER BY t.id ASC"
                .to_owned(),
        ))
        .fetch_all(&superuser)
        .await?;
        let tenants_text = join_plan(&tenants_plan);
        println!("W4_EXPLAIN_TENANTS_PLAN\n{tenants_text}");
        assert!(tenants_text.contains("audit_logs_tenant_occurred_idx"));
        assert!(!tenants_text.contains("Seq Scan on audit_logs"));
        assert!(!tenants_text.contains("Seq Scan on core.audit_logs"));

        let export_plan: Vec<(String,)> = sqlx::query_as(AssertSqlSafe(format!(
            "EXPLAIN (ANALYZE, BUFFERS, FORMAT TEXT) \
             SELECT a.id, a.tenant_id, a.occurred_at, a.actor_principal_id, \
                    a.delegated_by_principal_id, a.action, a.resource_kind, a.resource_id, \
                    a.decision, a.reason_code, a.correlation_id, a.event_id \
             FROM core.audit_logs AS a \
             WHERE a.tenant_id = '{}'::core.jixia_uuidv7 \
               AND a.occurred_at < now() - interval '365 days' \
             ORDER BY a.occurred_at ASC, a.id ASC LIMIT 50",
            target.tenant_id.as_uuid()
        )))
        .fetch_all(&superuser)
        .await?;
        let export_text = join_plan(&export_plan);
        println!("W4_EXPLAIN_EXPORT_PLAN\n{export_text}");
        assert!(export_text.contains("audit_logs_tenant_occurred_idx"));
        assert!(!export_text.contains("Seq Scan on audit_logs"));
        assert!(!export_text.contains("Seq Scan on core.audit_logs"));

        let bounds = expired_bounds(&superuser, target.tenant_id).await?;
        let purge_plan: Vec<(String,)> = sqlx::query_as(AssertSqlSafe(format!(
            "EXPLAIN (ANALYZE, BUFFERS, FORMAT TEXT) \
             WITH target AS ( \
               SELECT a.id FROM core.audit_logs AS a \
               WHERE a.tenant_id = '{}'::core.jixia_uuidv7 \
                 AND a.occurred_at < now() - interval '365 days' \
                 AND (a.occurred_at, a.id) >= ('{}'::timestamptz, '{}'::core.jixia_uuidv7) \
                 AND (a.occurred_at, a.id) <= ('{}'::timestamptz, '{}'::core.jixia_uuidv7) \
               ORDER BY a.occurred_at ASC, a.id ASC LIMIT 50 \
             ) SELECT id FROM target",
            target.tenant_id.as_uuid(),
            bounds.0.to_jiff(),
            bounds.1,
            bounds.2.to_jiff(),
            bounds.3
        )))
        .fetch_all(&superuser)
        .await?;
        let purge_text = join_plan(&purge_plan);
        println!("W4_EXPLAIN_PURGE_PLAN\n{purge_text}");
        assert!(purge_text.contains("audit_logs_tenant_occurred_idx"));
        assert!(!purge_text.contains("Seq Scan on audit_logs"));
        assert!(!purge_text.contains("Seq Scan on core.audit_logs"));

        cleanup_tenant(&superuser, target.tenant_id).await?;
        cleanup_tenant(&superuser, decoy.tenant_id).await?;
        superuser.close().await;
        println!("W4_EXPLAIN_INDEX_OK tenants=true export=true purge=true seq_scan_audit_logs=0");
        Ok::<(), Box<dyn Error + Send + Sync>>(())
    });
    if let Err(error) = outcome {
        panic!("wave4 audit EXPLAIN plan test failed: {error}");
    }
}

use sqlx::AssertSqlSafe;

fn join_plan(rows: &[(String,)]) -> String {
    rows.iter()
        .map(|(line,)| line.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn digest_hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push_str(&format!("{byte:02x}"));
    }
    output
}

#[test]
fn wave4_audit_purge_and_audit_pool_concurrent_writes_zero_deadlock() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let seed = seed_tenant(&superuser).await?;
        seed_expired_rows(&superuser, seed.tenant_id, 400, 400 * 86_400).await?;
        let export_dir = temp_export_dir("deadlock");
        let options = AuditRetentionOptions {
            export_dir: export_dir.clone(),
            batch_size: 20,
            cutoff: None,
            dry_run: false,
        };
        let mut maintenance = AuditRetentionMaintenance::connect(&env.migrator_url).await?;
        let _ = maintenance.export_only(&options).await?;
        maintenance.close().await?;

        let baseline_deadlocks: i64 = sqlx::query_scalar(
            "SELECT deadlocks FROM pg_stat_database WHERE datname = current_database()",
        )
        .fetch_one(&superuser)
        .await?;
        let baseline_log_markers = container_log_deadlock_markers();

        let pools = Arc::new(DbPools::connect(&env.app_url, &env.app_url).await?);
        let purge_options = options.clone();
        let purge_url = env.migrator_url.clone();
        let purge_handle = sqlx::__rt::spawn(async move {
            let mut maintenance = AuditRetentionMaintenance::connect(&purge_url)
                .await
                .map_err(|error| format!("purge connect failed: {error}"))?;
            let report = maintenance
                .run(&purge_options)
                .await
                .map_err(|error| format!("purge maintenance failed: {error}"))?;
            maintenance
                .close()
                .await
                .map_err(|error| format!("purge close failed: {error}"))?;
            Ok::<AuditRetentionReport, String>(report)
        });
        let write_handle = {
            let pools = Arc::clone(&pools);
            let tenant_id = seed.tenant_id;
            let actor_id = seed.actor_id;
            sqlx::__rt::spawn(async move {
                let sink = pools.governance_audit_sink();
                for index in 0..300u32 {
                    sink.persist_governance_deny(
                        tenant_id,
                        Some(actor_id),
                        GovernanceDenyAudit {
                            action: "authz.deny",
                            resource_kind: "authorization",
                            resource_id: None,
                            reason_code: "authz.capability_not_granted",
                            delegated_by_principal_id: None,
                        },
                        UuidString::new_v7(),
                    )
                    .await
                    .map_err(|error| format!("audit_pool write {index} failed: {error}"))?;
                }
                Ok::<(), String>(())
            })
        };
        let purge_report = purge_handle
            .await
            .map_err(|error| -> Box<dyn Error + Send + Sync> { error.into() })?;
        write_handle
            .await
            .map_err(|error| -> Box<dyn Error + Send + Sync> { error.into() })?;
        assert!(purge_report.recovered_batches >= 1);
        assert!(purge_report.purged_rows >= 400);
        let own_batch: (String, i64) = sqlx::query_as(
            "SELECT status, purged_rows FROM runtime.audit_archive_batches \
             WHERE tenant_id = $1 ORDER BY exported_at DESC, id DESC LIMIT 1",
        )
        .bind(seed.tenant_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(own_batch.0, "purged");
        assert_eq!(own_batch.1, 400);

        let after_deadlocks: i64 = sqlx::query_scalar(
            "SELECT deadlocks FROM pg_stat_database WHERE datname = current_database()",
        )
        .fetch_one(&superuser)
        .await?;
        let deadlock_delta = after_deadlocks - baseline_deadlocks;
        let after_log_markers = container_log_deadlock_markers();
        println!("W4_DEADLOCK_SOURCE pg_stat_database delta={deadlock_delta}");
        println!("W4_DEADLOCK_DELTA={deadlock_delta}");
        assert_eq!(deadlock_delta, 0, "postgres deadlock counter increased");
        if let (Some(before), Some(after)) = (baseline_log_markers, after_log_markers) {
            println!("W4_DEADLOCK_SOURCE container_logs baseline={before} after={after}");
            assert_eq!(after, before, "container logs gained 40P01 markers");
        } else {
            println!("W4_DEADLOCK_SOURCE container_logs unavailable");
        }
        assert_eq!(audit_count(&superuser, seed.tenant_id, true).await?, 0);
        let denied_rows: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM core.audit_logs \
             WHERE tenant_id = $1 AND action = 'authz.deny' AND decision = 'deny'",
        )
        .bind(seed.tenant_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(denied_rows, 300);
        let summary_rows: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM core.audit_logs \
             WHERE tenant_id = $1 AND action = 'audit.retention.purged'",
        )
        .bind(seed.tenant_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(summary_rows, 1);

        cleanup_tenant(&superuser, seed.tenant_id).await?;
        pools.close().await;
        superuser.close().await;
        let _ = fs::remove_dir_all(&export_dir);
        println!(
            "W4_CONCURRENT_PURGE_AUDIT_POOL purged_rows=400 audit_pool_writes=300 deadlock_delta=0"
        );
        Ok::<(), Box<dyn Error + Send + Sync>>(())
    });
    if let Err(error) = outcome {
        panic!("wave4 audit purge and audit_pool concurrency test failed: {error}");
    }
}

#[test]
fn wave4_audit_maintenance_rejects_jixia_app_connection() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let result = AuditRetentionMaintenance::connect(&env.app_url).await;
        let error = match result {
            Err(error) => error,
            Ok(maintenance) => {
                maintenance.close().await?;
                return Err("jixia_app must not be accepted as audit maintenance role".into());
            }
        };
        assert!(matches!(error, KernelError::RolePolicyViolation { .. }));
        println!("W4_MAINTENANCE_ROLE_GUARD jixia_app_rejected=true");
        Ok::<(), Box<dyn Error + Send + Sync>>(())
    });
    if let Err(error) = outcome {
        panic!("wave4 audit maintenance role guard test failed: {error}");
    }
}

#[test]
fn wave4_audit_export_jsonl_matches_deterministic_formatter() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let seed = seed_tenant(&superuser).await?;
        seed_expired_rows(&superuser, seed.tenant_id, 2, 400 * 86_400).await?;
        let export_dir = temp_export_dir("determinism");
        let options = AuditRetentionOptions {
            export_dir: export_dir.clone(),
            batch_size: 10,
            cutoff: None,
            dry_run: true,
        };
        let mut maintenance = AuditRetentionMaintenance::connect(&env.migrator_url).await?;
        let dry = maintenance.run(&options).await?;
        assert!(dry.dry_run);
        assert!(dry.exported_batches == 0 && dry.purged_rows == 0);
        assert!(
            !export_dir.exists(),
            "dry-run must not create the export directory"
        );
        maintenance.close().await?;

        let real_options = AuditRetentionOptions {
            export_dir: export_dir.clone(),
            batch_size: 10,
            cutoff: None,
            dry_run: false,
        };
        let mut maintenance = AuditRetentionMaintenance::connect(&env.migrator_url).await?;
        let report = maintenance.run(&real_options).await?;
        maintenance.close().await?;
        assert_eq!(report.exported_batches, 1);
        assert_eq!(report.exported_rows, 2);
        assert_eq!(report.purged_rows, 2);
        let files: Vec<_> = fs::read_dir(&export_dir)?
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files.len(), 2);
        assert!(files.iter().all(|name| !name.starts_with('.')));
        let jsonl_name = files
            .iter()
            .find(|name| {
                name.starts_with(&format!("{}-", seed.tenant_id.to_external()))
                    && name.ends_with(".jsonl")
            })
            .ok_or("missing exported JSONL file")?;
        let manifest_name = files
            .iter()
            .find(|name| name.ends_with(".manifest.json"))
            .ok_or("missing exported manifest file")?;
        let jsonl = fs::read(export_dir.join(jsonl_name))?;
        let lines: Vec<&[u8]> = jsonl[..jsonl.len() - 1]
            .split(|byte| *byte == b'\n')
            .collect();
        assert_eq!(lines.len(), 2);
        for line in lines {
            let value: serde_json::Value = serde_json::from_slice(line)?;
            let id = value["id"].as_str().ok_or("missing id")?;
            let tenant = value["tenant_id"].as_str().ok_or("missing tenant")?;
            let occurred_at = jixia_contracts::UtcTimestamp::parse(
                value["occurred_at"].as_str().ok_or("missing occurred_at")?,
            )?;
            let record = AuditArchiveRecord {
                id,
                tenant_id: tenant,
                occurred_at,
                actor_principal_id: value["actor_principal_id"].as_str(),
                delegated_by_principal_id: value["delegated_by_principal_id"].as_str(),
                action: value["action"].as_str().ok_or("missing action")?,
                resource_kind: value["resource_kind"].as_str().ok_or("missing kind")?,
                resource_id: value["resource_id"].as_str(),
                decision: value["decision"].as_str().ok_or("missing decision")?,
                reason_code: value["reason_code"].as_str().ok_or("missing reason")?,
                correlation_id: value["correlation_id"]
                    .as_str()
                    .ok_or("missing correlation")?,
                event_id: value["event_id"].as_str(),
            };
            assert_eq!(
                &format_archive_jsonl_line(&record),
                &String::from_utf8_lossy(line)
            );
        }
        let manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(export_dir.join(manifest_name))?)?;
        let actual_sha = digest_hex(&Sha256::digest(&jsonl));
        assert_eq!(manifest["sha256_hex"].as_str(), Some(actual_sha.as_str()));
        assert_eq!(manifest["row_count"].as_u64(), Some(2));
        assert_eq!(manifest["archive_uri"].as_str(), Some(jsonl_name.as_str()));

        cleanup_tenant(&superuser, seed.tenant_id).await?;
        superuser.close().await;
        let _ = fs::remove_dir_all(&export_dir);
        println!("W4_DRY_RUN_AND_DETERMINISM dry_run_zero_disk=true formatter_exact=true");
        Ok::<(), Box<dyn Error + Send + Sync>>(())
    });
    if let Err(error) = outcome {
        panic!("wave4 audit export determinism test failed: {error}");
    }
}
