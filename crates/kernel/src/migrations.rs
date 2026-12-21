use crate::error::KernelError;
use sqlx::migrate::{Migration, MigrationType, Migrator};
use sqlx::postgres::PgConnectOptions;
use sqlx::{AssertSqlSafe, ConnectOptions, Connection, PgConnection, SqlSafeStr};
use std::borrow::Cow;
use std::str::FromStr;

const MIGRATOR_TABLE: &str = "jixia_meta._sqlx_migrations";
const APP_ROLE_PASSWORD_ENV: &str = "JIXIA_APP_PASSWORD";
const MIGRATION_LOCK_KEY: i64 = 0x4a49_5849_4100_0001;
const MIGRATION_0001_SQL: &str = include_str!("../../../migrations/0001_core_schema.sql");
const MIGRATION_0002_SQL: &str = include_str!("../../../migrations/0002_wave0_runtime_support.sql");
const MIGRATION_0003_SQL: &str =
    include_str!("../../../migrations/0003_wave2_approval_requests.sql");
const MIGRATION_0004_SQL: &str = include_str!("../../../migrations/0004_wave3_outbox_dispatch.sql");
const MIGRATION_0005_SQL: &str = include_str!("../../../migrations/0005_wave4_audit_retention.sql");

fn migrator() -> Migrator {
    let migrations = vec![
        Migration::new(
            1,
            Cow::Borrowed("core_schema"),
            MigrationType::Simple,
            MIGRATION_0001_SQL.into_sql_str(),
            false,
        ),
        Migration::new(
            2,
            Cow::Borrowed("wave0_runtime_support"),
            MigrationType::Simple,
            MIGRATION_0002_SQL.into_sql_str(),
            false,
        ),
        Migration::new(
            3,
            Cow::Borrowed("wave2_approval_requests"),
            MigrationType::Simple,
            MIGRATION_0003_SQL.into_sql_str(),
            false,
        ),
        Migration::new(
            4,
            Cow::Borrowed("wave3_outbox_dispatch"),
            MigrationType::Simple,
            MIGRATION_0004_SQL.into_sql_str(),
            false,
        ),
        Migration::new(
            5,
            Cow::Borrowed("wave4_audit_retention"),
            MigrationType::Simple,
            MIGRATION_0005_SQL.into_sql_str(),
            false,
        ),
    ];
    let mut migrator = Migrator::with_migrations(migrations);
    migrator.create_schema("jixia_meta");
    migrator.dangerous_set_table_name(MIGRATOR_TABLE);
    migrator
}

/// Apply all SQLx migrations through a privileged connection. The migrator
/// connection is dropped before any application pool is created.
pub async fn run_migrations(migrator_url: &str) -> Result<(), KernelError> {
    let options = PgConnectOptions::from_str(migrator_url)
        .map_err(|error| {
            KernelError::InvalidConfiguration(format!("invalid migrator URL: {error}"))
        })?
        .options([("search_path", "jixia_meta, core")])
        .disable_statement_logging();
    let mut connection = options.connect().await.map_err(|error| {
        KernelError::InvalidConfiguration(format!("migrator connection failed: {error}"))
    })?;
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(MIGRATION_LOCK_KEY)
        .execute(&mut connection)
        .await?;
    let migration_outcome = run_migrations_locked(&mut connection).await;
    let unlock_outcome = sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(MIGRATION_LOCK_KEY)
        .execute(&mut connection)
        .await;
    let close_outcome = connection.close().await;
    migration_outcome?;
    unlock_outcome?;
    close_outcome?;
    Ok(())
}

async fn run_migrations_locked(connection: &mut PgConnection) -> Result<(), KernelError> {
    sqlx::query("CREATE SCHEMA IF NOT EXISTS jixia_meta")
        .execute(&mut *connection)
        .await?;
    migrator().run(&mut *connection).await?;
    configure_app_password(connection).await?;
    Ok(())
}

async fn configure_app_password(connection: &mut PgConnection) -> Result<(), KernelError> {
    let password = std::env::var(APP_ROLE_PASSWORD_ENV)
        .map_err(|_| KernelError::MissingEnvironment(APP_ROLE_PASSWORD_ENV))?;
    if password.is_empty() {
        return Err(KernelError::InvalidConfiguration(
            "JIXIA_APP_PASSWORD must not be empty".to_owned(),
        ));
    }
    if password.contains('\0') {
        return Err(KernelError::InvalidConfiguration(
            "JIXIA_APP_PASSWORD must not contain NUL".to_owned(),
        ));
    }
    let escaped = password.replace('\'', "''");
    let statement = format!("ALTER ROLE jixia_app WITH LOGIN PASSWORD '{escaped}'");
    sqlx::query(AssertSqlSafe(statement))
        .execute(&mut *connection)
        .await?;
    Ok(())
}
