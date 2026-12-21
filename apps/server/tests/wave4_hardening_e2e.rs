pub mod support;

use jixia_contracts::{
    AnyEntityId, AuditDecision, AuditLog, AuthSessionResponse, EntityType, ErrorCode, EventId,
    EventOperation, EventPayload, ListResponse, Organization, Principal, Problem, Resource,
    ResourceId, Space, SystemTenantCreateResponse, TokenType, UuidString,
};
use jixia_kernel::audit_retention::{AuditRetentionMaintenance, AuditRetentionOptions};
use jixia_kernel::outbox::try_claim_consumer_receipt;
use jixia_kernel::sqlx::{self, postgres::PgPoolOptions, AssertSqlSafe, PgPool, Row};
use jixia_kernel::{AuthService, DbPools, MAIN_POOL_MAX_CONNECTIONS};
use jixia_kernel_boundary::TenantContext;
use jixia_server::{serve_with_shutdown, AppState};
use secrecy::SecretString;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

type TestResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);
const CANONICAL_ROLES: [&str; 4] = [
    "jixia_app",
    "jixia_auth_lookup",
    "jixia_outbox_worker",
    "jixia_audit_retention",
];

macro_rules! require {
    ($condition:expr, $($argument:tt)*) => {
        if !($condition) {
            return Err(format!($($argument)*).into());
        }
    };
}

struct BaseEnvironment {
    migrator_url: String,
    app_url: String,
    app_password: String,
}

fn configured_environment() -> TestResult<Option<BaseEnvironment>> {
    let migrator = std::env::var("MIGRATOR_DATABASE_URL").ok();
    let app = std::env::var("DATABASE_URL").ok();
    match (migrator, app) {
        (Some(migrator_url), Some(app_url)) if !migrator_url.is_empty() && !app_url.is_empty() => {
            let app_password = std::env::var("JIXIA_APP_PASSWORD")
                .ok()
                .filter(|value| !value.is_empty())
                .or_else(|| password_from_url(&app_url))
                .ok_or("JIXIA_APP_PASSWORD or a password in DATABASE_URL is required")?;
            Ok(Some(BaseEnvironment {
                migrator_url,
                app_url,
                app_password,
            }))
        }
        _ => {
            println!(
                "WAVE4_HARDENING_E2E_TEST_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL"
            );
            Ok(None)
        }
    }
}

fn password_from_url(url: &str) -> Option<String> {
    let scheme_end = url.find("://")? + 3;
    let rest = &url[scheme_end..];
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let userinfo_end = authority.rfind('@')?;
    let userinfo = &authority[..userinfo_end];
    let password_start = userinfo.find(':')? + 1;
    let password = &userinfo[password_start..];
    (!password.is_empty()).then(|| password.to_owned())
}

fn ensure_app_password_env(password: &str) -> TestResult<()> {
    match std::env::var("JIXIA_APP_PASSWORD") {
        Ok(value) if !value.is_empty() => Ok(()),
        _ => {
            std::env::set_var("JIXIA_APP_PASSWORD", password);
            Ok(())
        }
    }
}

struct UrlParts<'a> {
    scheme: &'a str,
    userinfo: Option<&'a str>,
    hostport: &'a str,
    query: &'a str,
}

fn split_database_url(url: &str) -> TestResult<UrlParts<'_>> {
    let scheme_end = url
        .find("://")
        .ok_or("database URL must contain a scheme")?
        + 3;
    let scheme = &url[..scheme_end];
    let rest = &url[scheme_end..];
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let suffix = &rest[authority_end..];
    let (userinfo, hostport) = match authority.rfind('@') {
        Some(index) => (Some(&authority[..index]), &authority[index + 1..]),
        None => (None, authority),
    };
    let query = match suffix.find('?') {
        Some(index) => &suffix[index..],
        None => "",
    };
    Ok(UrlParts {
        scheme,
        userinfo,
        hostport,
        query,
    })
}

fn with_database(url: &str, database: &str) -> TestResult<String> {
    let parts = split_database_url(url)?;
    let userinfo = parts
        .userinfo
        .map(|value| format!("{value}@"))
        .unwrap_or_default();
    Ok(format!(
        "{}{userinfo}{}/{database}{}",
        parts.scheme, parts.hostport, parts.query
    ))
}

fn percent_encode_userinfo(raw: &str) -> String {
    let mut encoded = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn app_database_url(base_app_url: &str, database: &str, password: &str) -> TestResult<String> {
    let parts = split_database_url(base_app_url)?;
    let encoded = percent_encode_userinfo(password);
    Ok(format!(
        "{}jixia_app:{encoded}@{}/{database}{}",
        parts.scheme, parts.hostport, parts.query
    ))
}

fn unique_suffix() -> String {
    let counter = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    format!(
        "{:x}{:x}{:x}",
        std::process::id(),
        nanos % 1_000_000_000,
        counter
    )
}

fn validate_identifier(raw: &str) -> TestResult<()> {
    require!(
        !raw.is_empty()
            && raw.len() <= 63
            && raw
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'),
        "invalid SQL identifier {raw}"
    );
    Ok(())
}

struct IsolatedDatabase {
    manager_pool: PgPool,
    admin_pool: PgPool,
    database_name: String,
    migrator_url: String,
    app_url: String,
    parked_roles: Vec<(String, String)>,
}

impl IsolatedDatabase {
    async fn cleanup(&self) -> TestResult<()> {
        let drop_database = format!(
            "DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)",
            self.database_name
        );
        sqlx::query(AssertSqlSafe(drop_database))
            .execute(&self.manager_pool)
            .await?;
        for role in CANONICAL_ROLES {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)")
                    .bind(role)
                    .fetch_one(&self.manager_pool)
                    .await?;
            if exists {
                let statement = format!("DROP ROLE \"{role}\"");
                sqlx::query(AssertSqlSafe(statement))
                    .execute(&self.manager_pool)
                    .await?;
            }
        }
        for (canonical, parked) in &self.parked_roles {
            let statement = format!("ALTER ROLE \"{parked}\" RENAME TO \"{canonical}\"");
            sqlx::query(AssertSqlSafe(statement))
                .execute(&self.manager_pool)
                .await?;
        }
        Ok(())
    }
}

async fn park_roles(manager_pool: &PgPool, suffix: &str) -> TestResult<Vec<(String, String)>> {
    let mut parked = Vec::new();
    for role in CANONICAL_ROLES {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)")
                .bind(role)
                .fetch_one(manager_pool)
                .await?;
        if !exists {
            continue;
        }
        let parked_name = format!("{role}_park_{suffix}");
        validate_identifier(&parked_name)?;
        let statement = format!("ALTER ROLE \"{role}\" RENAME TO \"{parked_name}\"");
        if let Err(error) = sqlx::query(AssertSqlSafe(statement))
            .execute(manager_pool)
            .await
        {
            for (canonical, parked_role) in parked.iter().rev() {
                let restore = format!("ALTER ROLE \"{parked_role}\" RENAME TO \"{canonical}\"");
                let _ = sqlx::query(AssertSqlSafe(restore))
                    .execute(manager_pool)
                    .await;
            }
            return Err(format!("failed to park role {role}: {error}").into());
        }
        parked.push((role.to_owned(), parked_name));
    }
    Ok(parked)
}

async fn create_isolated_database(
    base: &BaseEnvironment,
    tag: &str,
) -> TestResult<IsolatedDatabase> {
    let manager_url = with_database(&base.migrator_url, "postgres")?;
    let manager_pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&manager_url)
        .await?;
    let suffix = unique_suffix();
    let parked_roles = match park_roles(&manager_pool, &suffix).await {
        Ok(parked) => parked,
        Err(error) => {
            manager_pool.close().await;
            return Err(error);
        }
    };
    let database_name = format!("jixia_w4_{tag}_{}", &suffix[..12.min(suffix.len())]);
    if let Err(error) = validate_identifier(&database_name) {
        for (canonical, parked) in parked_roles.iter().rev() {
            let restore = format!("ALTER ROLE \"{parked}\" RENAME TO \"{canonical}\"");
            let _ = sqlx::query(AssertSqlSafe(restore))
                .execute(&manager_pool)
                .await;
        }
        manager_pool.close().await;
        return Err(error);
    }
    let create = format!("CREATE DATABASE \"{database_name}\"");
    if let Err(error) = sqlx::query(AssertSqlSafe(create))
        .execute(&manager_pool)
        .await
    {
        for (canonical, parked) in parked_roles.iter().rev() {
            let restore = format!("ALTER ROLE \"{parked}\" RENAME TO \"{canonical}\"");
            let _ = sqlx::query(AssertSqlSafe(restore))
                .execute(&manager_pool)
                .await;
        }
        manager_pool.close().await;
        return Err(format!("failed to create isolated database: {error}").into());
    }
    let migrator_url = with_database(&base.migrator_url, &database_name)?;
    let app_url = app_database_url(&base.app_url, &database_name, &base.app_password)?;
    let admin_pool = match PgPoolOptions::new()
        .max_connections(4)
        .connect(&migrator_url)
        .await
    {
        Ok(pool) => pool,
        Err(error) => {
            let drop = format!("DROP DATABASE IF EXISTS \"{database_name}\" WITH (FORCE)");
            let _ = sqlx::query(AssertSqlSafe(drop))
                .execute(&manager_pool)
                .await;
            for (canonical, parked) in parked_roles.iter().rev() {
                let restore = format!("ALTER ROLE \"{parked}\" RENAME TO \"{canonical}\"");
                let _ = sqlx::query(AssertSqlSafe(restore))
                    .execute(&manager_pool)
                    .await;
            }
            manager_pool.close().await;
            return Err(format!("failed to connect to isolated database: {error}").into());
        }
    };
    Ok(IsolatedDatabase {
        manager_pool,
        admin_pool,
        database_name,
        migrator_url,
        app_url,
        parked_roles,
    })
}

#[derive(Debug)]
struct Reply {
    status: u16,
    body: Vec<u8>,
}

impl Reply {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn json(&self) -> TestResult<Value> {
        Ok(serde_json::from_slice(&self.body)?)
    }

    fn parse<T: serde::de::DeserializeOwned>(&self) -> TestResult<T> {
        Ok(serde_json::from_slice(&self.body)?)
    }

    fn problem(&self) -> TestResult<Problem> {
        self.parse()
    }
}

fn send_owned(
    addr: SocketAddr,
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
) -> TestResult<Reply> {
    let borrowed: Vec<(&str, &str)> = headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let response = support::send(addr, &method, &path, &borrowed, body.as_deref())?;
    Ok(Reply {
        status: response.status,
        body: response.body,
    })
}

async fn request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    token: Option<&str>,
    idempotency_key: Option<&str>,
    body: Option<&Value>,
) -> TestResult<Reply> {
    let method = method.to_owned();
    let path = path.to_owned();
    let mut headers = Vec::new();
    if let Some(token) = token {
        headers.push(("Authorization".to_owned(), format!("Bearer {token}")));
    }
    if let Some(key) = idempotency_key {
        headers.push(("Idempotency-Key".to_owned(), key.to_owned()));
    }
    let payload = body.map(serde_json::to_vec).transpose()?;
    tokio::task::spawn_blocking(move || send_owned(addr, method, path, headers, payload)).await?
}

async fn get_json(addr: SocketAddr, path: &str, token: Option<&str>) -> TestResult<Reply> {
    request(addr, "GET", path, token, None, None).await
}

async fn login(
    addr: SocketAddr,
    slug: &str,
    email: &str,
    password: &str,
) -> TestResult<AuthSessionResponse> {
    let reply = request(
        addr,
        "POST",
        "/api/v1/auth/login",
        None,
        None,
        Some(&json!({
            "tenant_slug": slug,
            "email": email,
            "password": password,
        })),
    )
    .await?;
    require!(
        reply.status == 200,
        "login failed with status {} body={}",
        reply.status,
        reply.text()
    );
    let session: AuthSessionResponse = reply.parse()?;
    require!(
        session.token_type == TokenType::Bearer,
        "login token_type must be Bearer"
    );
    Ok(session)
}

async fn create_system_tenant(
    addr: SocketAddr,
    system_token: &str,
    slug: &str,
    name: &str,
    admin_email: &str,
    admin_password: &str,
    key: &str,
) -> TestResult<SystemTenantCreateResponse> {
    let reply = request(
        addr,
        "POST",
        "/api/v1/system/tenants",
        Some(system_token),
        Some(key),
        Some(&json!({
            "slug": slug,
            "name": name,
            "initial_admin": {
                "email": admin_email,
                "display_name": "Wave4 Hardening Admin",
                "password": admin_password,
            }
        })),
    )
    .await?;
    require!(
        reply.status == 201,
        "tenant creation failed with status {} body={}",
        reply.status,
        reply.text()
    );
    let created: SystemTenantCreateResponse = reply.parse()?;
    require!(
        created.personal_organization.is_some(),
        "tenant creation must return personal_organization"
    );
    require!(
        created.initial_admin_principal.is_some(),
        "tenant creation with initial_admin must return initial_admin_principal"
    );
    Ok(created)
}

async fn create_org_and_space(
    addr: SocketAddr,
    token: &str,
    suffix: &str,
    tag: &str,
) -> TestResult<(Organization, Space)> {
    let org_reply = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(token),
        Some(&format!("w4h-org-{tag}-{suffix}")),
        Some(&json!({
            "slug": format!("w4h-org-{tag}-{suffix}"),
            "name": format!("Wave4 Hardening {tag} Org"),
        })),
    )
    .await?;
    require!(
        org_reply.status == 201,
        "organization creation failed with status {} body={}",
        org_reply.status,
        org_reply.text()
    );
    let organization: Organization = org_reply.parse()?;
    let space_reply = request(
        addr,
        "POST",
        "/api/v1/spaces",
        Some(token),
        Some(&format!("w4h-space-{tag}-{suffix}")),
        Some(&json!({
            "organization_id": organization.id.to_external(),
            "slug": format!("w4h-space-{tag}-{suffix}"),
            "name": format!("Wave4 Hardening {tag} Space"),
            "visibility": "private",
        })),
    )
    .await?;
    require!(
        space_reply.status == 201,
        "space creation failed with status {} body={}",
        space_reply.status,
        space_reply.text()
    );
    let space: Space = space_reply.parse()?;
    Ok((organization, space))
}

async fn create_principal_with_password(
    addr: SocketAddr,
    admin_token: &str,
    kind: &str,
    suffix: &str,
    tag: &str,
    password: &str,
) -> TestResult<(Principal, String)> {
    let email = format!("w4h-{tag}-{suffix}@example.com");
    let principal_reply = request(
        addr,
        "POST",
        "/api/v1/principals",
        Some(admin_token),
        Some(&format!("w4h-principal-{tag}-{suffix}")),
        Some(&json!({
            "kind": kind,
            "email": email,
            "display_name": format!("Wave4 Hardening {tag}"),
        })),
    )
    .await?;
    require!(
        principal_reply.status == 201,
        "principal creation failed with status {} body={}",
        principal_reply.status,
        principal_reply.text()
    );
    let principal: Principal = principal_reply.parse()?;
    let credential_reply = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{}/credentials",
            principal.id.to_external()
        ),
        Some(admin_token),
        Some(&format!("w4h-credential-{tag}-{suffix}")),
        Some(&json!({
            "credential_kind": "password",
            "secret": password,
        })),
    )
    .await?;
    require!(
        credential_reply.status == 201,
        "credential creation failed with status {} body={}",
        credential_reply.status,
        credential_reply.text()
    );
    Ok((principal, email))
}

async fn create_delegation_grant(
    addr: SocketAddr,
    admin_token: &str,
    delegator: &str,
    delegate: &str,
    capability: &str,
    suffix: &str,
) -> TestResult<()> {
    let reply = request(
        addr,
        "POST",
        "/api/v1/delegation-grants",
        Some(admin_token),
        Some(&format!("w4h-grant-{suffix}")),
        Some(&json!({
            "delegator_principal_id": delegator,
            "delegate_principal_id": delegate,
            "capabilities": [capability],
            "max_depth": 1,
            "expires_at": "2035-01-01T00:00:00Z",
        })),
    )
    .await?;
    require!(
        reply.status == 201,
        "delegation grant creation failed with status {} body={}",
        reply.status,
        reply.text()
    );
    Ok(())
}

fn find_tenant_files(export_dir: &Path, tenant_external: &str) -> TestResult<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(export_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(&format!("{tenant_external}-")) {
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok(paths)
}

fn run_retention_cli(
    export_dir: &Path,
    migrator_url: &str,
    batch_size: &str,
) -> TestResult<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_jixia-server"))
        .args([
            "maintenance",
            "audit-retention",
            "--export-dir",
            &export_dir.to_string_lossy(),
            "--batch-size",
            batch_size,
        ])
        .env("AUDIT_MAINTENANCE_DATABASE_URL", migrator_url)
        .env_remove("MIGRATOR_DATABASE_URL")
        .env_remove("DATABASE_URL")
        .output()?)
}

fn parse_retention_report(output: &Output) -> TestResult<Value> {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .find_map(|line| line.strip_prefix("AUDIT_RETENTION_REPORT "))
        .ok_or_else(|| {
            format!(
                "missing AUDIT_RETENTION_REPORT line; stdout={} stderr={}",
                stdout,
                String::from_utf8_lossy(&output.stderr)
            )
        })?;
    Ok(serde_json::from_str(line)?)
}

async fn audit_decision_counts(
    pool: &PgPool,
    tenant_id: jixia_contracts::TenantId,
) -> TestResult<(i64, i64, i64, i64)> {
    let row = sqlx::query(
        "SELECT count(*) FILTER (WHERE decision = 'allow')::bigint AS allow_count, \
                count(*) FILTER (WHERE decision = 'deny')::bigint AS deny_count, \
                count(*) FILTER (WHERE decision = 'require_approval')::bigint AS approval_count, \
                count(*)::bigint AS total_count \
         FROM core.audit_logs WHERE tenant_id = $1",
    )
    .bind(tenant_id.as_uuid())
    .fetch_one(pool)
    .await?;
    Ok((
        row.try_get("allow_count")?,
        row.try_get("deny_count")?,
        row.try_get("approval_count")?,
        row.try_get("total_count")?,
    ))
}

async fn run_cold_start_restart_recovery(
    base: &BaseEnvironment,
    db: &IsolatedDatabase,
) -> TestResult<()> {
    let suffix = unique_suffix();
    let system_token = format!("jixia_w4h_sys_{suffix}_0123456789abcdef");
    let token_pepper = format!("jixia_w4h_pepper_{suffix}_0123456789abcdef0123456789");
    let bootstrap_slug = format!("w4h-boot-{suffix}");
    let bootstrap_email = format!("w4h-boot-{suffix}@example.com");
    let bootstrap_password = "Wave4-Hardening-Bootstrap-P@ss1";
    let tenant_b_slug = format!("w4h-tb-{suffix}");
    let tenant_b_email = format!("w4h-tb-{suffix}@example.com");
    let tenant_b_password = "Wave4-Hardening-TenantB-P@ss1";
    let denied_password = "Wave4-Hardening-Denied-P@ss1";
    let agent_password = "Wave4-Hardening-Agent-P@ss1";
    let export_dir = std::env::temp_dir().join(format!("jixia-w4h-export-{suffix}"));

    let base_overrides = [
        ("MIGRATOR_DATABASE_URL", db.migrator_url.as_str()),
        ("DATABASE_URL", db.app_url.as_str()),
        ("JIXIA_AUDIT_DATABASE_URL", db.app_url.as_str()),
        ("JIXIA_APP_PASSWORD", base.app_password.as_str()),
        ("JIXIA_SYSTEM_TOKEN", system_token.as_str()),
        ("JIXIA_TOKEN_PEPPER", token_pepper.as_str()),
        ("JIXIA_LOG", "info"),
        ("JIXIA_BOOTSTRAP_TENANT_SLUG", bootstrap_slug.as_str()),
        ("JIXIA_BOOTSTRAP_ADMIN_EMAIL", bootstrap_email.as_str()),
        ("JIXIA_BOOTSTRAP_ADMIN_PASSWORD", bootstrap_password),
        (
            "JIXIA_BOOTSTRAP_TENANT_NAME",
            "Wave4 Hardening Bootstrap Tenant",
        ),
        (
            "JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME",
            "Wave4 Hardening Bootstrap Admin",
        ),
    ];
    let mut first_overrides = base_overrides.to_vec();
    first_overrides.push(("JIXIA_OUTBOX_DISPATCHER_ENABLED", "false"));

    let server_one = support::spawn_server(&first_overrides, true)?;
    let addr_one = server_one.addr;
    server_one.wait_for_log_line(
        |line| line.contains("\"status\":\"bootstrapped\""),
        Duration::from_secs(15),
    )?;

    let health = get_json(addr_one, "/healthz", None).await?;
    require!(
        health.status == 200 && health.json()?["status"] == "ok",
        "healthz probe failed: status={} body={}",
        health.status,
        health.text()
    );
    let ready = get_json(addr_one, "/readyz", None).await?;
    let ready_value = ready.json()?;
    require!(
        ready.status == 200
            && ready_value["status"] == "ready"
            && ready_value["server_version_num"]
                .as_i64()
                .is_some_and(|version| version >= 190_000),
        "readyz probe failed: status={} body={}",
        ready.status,
        ready.text()
    );

    let migration_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM jixia_meta._sqlx_migrations")
            .fetch_one(&db.admin_pool)
            .await?;
    require!(
        migration_count == 5,
        "expected five applied migrations, found {migration_count}"
    );
    let core_tables: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'core' AND c.relkind = 'r'",
    )
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        core_tables == 17,
        "expected seventeen core tables, found {core_tables}"
    );
    let forced_rls: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'core' AND c.relkind = 'r' AND c.relforcerowsecurity",
    )
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        forced_rls == 17,
        "expected FORCE RLS on seventeen core tables, found {forced_rls}"
    );

    let session_a = login(
        addr_one,
        &bootstrap_slug,
        &bootstrap_email,
        bootstrap_password,
    )
    .await?;
    let tenant_a_id = session_a.principal.tenant_id;
    let tenant_a_external = tenant_a_id.to_external();
    let admin_a_id = session_a.principal.id;
    let admin_a_id_external = admin_a_id.to_external();
    let admin_a_token = session_a.access_token.clone();

    let created_b = create_system_tenant(
        addr_one,
        &system_token,
        &tenant_b_slug,
        "Wave4 Hardening Tenant B",
        &tenant_b_email,
        tenant_b_password,
        &format!("w4h-tenant-b-{suffix}"),
    )
    .await?;
    let tenant_b_id = created_b.tenant.id;
    let tenant_b_external = tenant_b_id.to_external();
    let session_b = login(addr_one, &tenant_b_slug, &tenant_b_email, tenant_b_password).await?;
    let admin_b_token = session_b.access_token;

    let (org_a, space_a) = create_org_and_space(addr_one, &admin_a_token, &suffix, "a").await?;
    let (org_b, space_b) = create_org_and_space(addr_one, &admin_b_token, &suffix, "b").await?;

    let own_space = get_json(
        addr_one,
        &format!("/api/v1/spaces/{}", space_a.id.to_external()),
        Some(&admin_a_token),
    )
    .await?;
    require!(
        own_space.status == 200 && own_space.parse::<Space>()?.id == space_a.id,
        "own space read failed: status={} body={}",
        own_space.status,
        own_space.text()
    );
    let cross_space = get_json(
        addr_one,
        &format!("/api/v1/spaces/{}", space_a.id.to_external()),
        Some(&admin_b_token),
    )
    .await?;
    require!(
        cross_space.status == 404 && cross_space.problem()?.code == ErrorCode::NotFound,
        "cross-tenant space read must return 404 NOT_FOUND, got status={} body={}",
        cross_space.status,
        cross_space.text()
    );
    let list_a = get_json(addr_one, "/api/v1/spaces?limit=100", Some(&admin_a_token)).await?;
    require!(list_a.status == 200, "list spaces A failed");
    let list_a_page: ListResponse<Space> = list_a.parse()?;
    require!(
        list_a_page
            .items
            .iter()
            .all(|item| item.tenant_id == tenant_a_id)
            && list_a_page.items.iter().any(|item| item.id == space_a.id)
            && list_a_page.items.iter().all(|item| item.id != space_b.id),
        "tenant A space list must contain only tenant A objects"
    );

    let (denied_principal, denied_email) = create_principal_with_password(
        addr_one,
        &admin_a_token,
        "human",
        &suffix,
        "denied",
        denied_password,
    )
    .await?;
    let denied_session = login(addr_one, &bootstrap_slug, &denied_email, denied_password).await?;
    let denied_token = denied_session.access_token;
    let denied_reply = request(
        addr_one,
        "PATCH",
        &format!("/api/v1/spaces/{}", space_a.id.to_external()),
        Some(&denied_token),
        Some(&format!("w4h-denied-patch-{suffix}")),
        Some(&json!({"name": "Denied Space Attempt"})),
    )
    .await?;
    require!(
        denied_reply.status == 403 && denied_reply.problem()?.code == ErrorCode::Forbidden,
        "denied space update must return 403 FORBIDDEN, got status={} body={}",
        denied_reply.status,
        denied_reply.text()
    );
    let deny_audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs \
         WHERE tenant_id=$1 AND actor_principal_id=$2 AND action='space.update' AND decision='deny'",
    )
    .bind(tenant_a_id.as_uuid())
    .bind(denied_principal.id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        deny_audit_count == 1,
        "expected one deny audit row, found {deny_audit_count}"
    );

    let (agent_principal, agent_email) = create_principal_with_password(
        addr_one,
        &admin_a_token,
        "agent",
        &suffix,
        "agent",
        agent_password,
    )
    .await?;
    let agent_session = login(addr_one, &bootstrap_slug, &agent_email, agent_password).await?;
    let agent_token = agent_session.access_token;
    create_delegation_grant(
        addr_one,
        &admin_a_token,
        &admin_a_id_external,
        &agent_principal.id.to_external(),
        "space.lifecycle.manage",
        &suffix,
    )
    .await?;
    let approval_reply = request(
        addr_one,
        "PATCH",
        &format!("/api/v1/spaces/{}", space_a.id.to_external()),
        Some(&agent_token),
        Some(&format!("w4h-agent-patch-{suffix}")),
        Some(&json!({"name": "Agent Space Attempt"})),
    )
    .await?;
    require!(
        approval_reply.status == 403 && approval_reply.problem()?.code == ErrorCode::Forbidden,
        "agent high-risk write must be blocked, got status={} body={}",
        approval_reply.status,
        approval_reply.text()
    );
    let approval_problem = approval_reply.problem()?;
    require!(
        approval_problem
            .detail
            .as_deref()
            .is_some_and(|detail| detail.starts_with("approval required: apr_")),
        "approval detail mismatch: {:?}",
        approval_problem.detail
    );
    let pending_approvals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM runtime.approval_requests \
         WHERE tenant_id=$1 AND requester_principal_id=$2 AND status='pending'",
    )
    .bind(tenant_a_id.as_uuid())
    .bind(agent_principal.id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        pending_approvals == 1,
        "expected one pending approval request, found {pending_approvals}"
    );
    let approval_audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs \
         WHERE tenant_id=$1 AND actor_principal_id=$2 AND action='space.update' AND decision='require_approval'",
    )
    .bind(tenant_a_id.as_uuid())
    .bind(agent_principal.id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        approval_audit_count == 1,
        "expected one require_approval audit row, found {approval_audit_count}"
    );
    let space_after_approval = get_json(
        addr_one,
        &format!("/api/v1/spaces/{}", space_a.id.to_external()),
        Some(&admin_a_token),
    )
    .await?;
    require!(
        space_after_approval.parse::<Space>()?.name == "Wave4 Hardening a Space",
        "approval-blocked write must not mutate the space"
    );

    let audit_page = get_json(
        addr_one,
        "/api/v1/audit-logs?limit=100",
        Some(&admin_a_token),
    )
    .await?;
    require!(
        audit_page.status == 200,
        "audit log list failed: {}",
        audit_page.text()
    );
    let audit_items: ListResponse<AuditLog> = audit_page.parse()?;
    require!(
        audit_items.items.iter().any(|entry| {
            entry.action == "space.update"
                && entry.decision == AuditDecision::Deny
                && entry.actor_principal_id == Some(denied_principal.id)
        }),
        "audit log list must expose the deny decision"
    );
    require!(
        audit_items.items.iter().any(|entry| {
            entry.action == "space.update"
                && entry.decision == AuditDecision::RequireApproval
                && entry.actor_principal_id == Some(agent_principal.id)
        }),
        "audit log list must expose the require_approval decision"
    );

    let resource_reply = request(
        addr_one,
        "POST",
        "/api/v1/resources",
        Some(&admin_a_token),
        Some(&format!("w4h-resource-{suffix}")),
        Some(&json!({
            "resource_kind": "document",
            "resource_scope": "space",
            "organization_id": org_a.id.to_external(),
            "space_id": space_a.id.to_external(),
            "display_name": "Wave4 Hardening Resource A",
        })),
    )
    .await?;
    require!(
        resource_reply.status == 201,
        "resource creation failed with status {} body={}",
        resource_reply.status,
        resource_reply.text()
    );
    let resource_a: Resource = resource_reply.parse()?;
    let resolve_a_reply = request(
        addr_one,
        "POST",
        "/api/v1/resources/resolve",
        Some(&admin_a_token),
        None,
        Some(&json!({
            "resource_id": resource_a.id.to_external(),
            "scope": {
                "kind": "space",
                "tenant_id": tenant_a_external,
                "organization_id": org_a.id.to_external(),
                "space_id": space_a.id.to_external(),
            }
        })),
    )
    .await?;
    require!(
        resolve_a_reply.status == 200 && resolve_a_reply.parse::<Resource>()?.id == resource_a.id,
        "own resource resolve failed: status={} body={}",
        resolve_a_reply.status,
        resolve_a_reply.text()
    );
    let resolve_cross_reply = request(
        addr_one,
        "POST",
        "/api/v1/resources/resolve",
        Some(&admin_b_token),
        None,
        Some(&json!({
            "resource_id": resource_a.id.to_external(),
            "scope": {
                "kind": "space",
                "tenant_id": tenant_b_external,
                "organization_id": org_b.id.to_external(),
                "space_id": space_b.id.to_external(),
            }
        })),
    )
    .await?;
    require!(
        resolve_cross_reply.status == 404
            && resolve_cross_reply.problem()?.code == ErrorCode::NotFound,
        "cross-tenant resource resolve must return 404 NOT_FOUND"
    );
    let resource_event_text: String = sqlx::query_scalar(
        "SELECT id::text FROM core.outbox_events \
         WHERE tenant_id=$1 AND event_type='resource.created' AND payload->>'entity_id'=$2",
    )
    .bind(tenant_a_id.as_uuid())
    .bind(resource_a.id.to_external())
    .fetch_one(&db.admin_pool)
    .await?;
    let resource_event_id = EventId::parse(&format!("evt_{resource_event_text}"))?;
    let space_event_text: String = sqlx::query_scalar(
        "SELECT id::text FROM core.outbox_events \
         WHERE tenant_id=$1 AND event_type='space.created' AND payload->>'entity_id'=$2",
    )
    .bind(tenant_a_id.as_uuid())
    .bind(space_a.id.to_external())
    .fetch_one(&db.admin_pool)
    .await?;
    let space_event_id = EventId::parse(&format!("evt_{space_event_text}"))?;
    sqlx::query(
        "UPDATE core.resources SET status='deleted', updated_at=now(), version=version+1 \
         WHERE tenant_id=$1 AND id=$2",
    )
    .bind(tenant_a_id.as_uuid())
    .bind(resource_a.id.as_uuid())
    .execute(&db.admin_pool)
    .await?;
    let resolve_deleted_reply = request(
        addr_one,
        "POST",
        "/api/v1/resources/resolve",
        Some(&admin_a_token),
        None,
        Some(&json!({
            "resource_id": resource_a.id.to_external(),
            "scope": {
                "kind": "space",
                "tenant_id": tenant_a_external,
                "organization_id": org_a.id.to_external(),
                "space_id": space_a.id.to_external(),
            }
        })),
    )
    .await?;
    require!(
        resolve_deleted_reply.status == 404
            && resolve_deleted_reply.problem()?.code == ErrorCode::NotFound,
        "deleted resource resolve must return 404 NOT_FOUND"
    );

    let pending_before_stop: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.outbox_events \
         WHERE status='pending' AND tenant_id IN ($1, $2)",
    )
    .bind(tenant_a_id.as_uuid())
    .bind(tenant_b_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        pending_before_stop >= 6,
        "expected multiple pending outbox events before SIGTERM, found {pending_before_stop}"
    );

    let stop_one = server_one.stop_graceful()?;
    require!(
        stop_one.success && stop_one.code == Some(0),
        "first server did not exit cleanly on SIGTERM: code={:?} logs={}",
        stop_one.code,
        stop_one.logs
    );
    require!(
        stop_one.logs.contains("shutdown signal received"),
        "first server missing graceful shutdown log"
    );
    require!(
        !stop_one.logs.contains("\"level\":\"error\""),
        "first server emitted error logs: {}",
        stop_one.logs
    );

    let unsupported_event_id = EventId::new_v7();
    let unsupported_resource_id = ResourceId::new_v7();
    let unsupported_payload = serde_json::to_value(EventPayload {
        entity_type: EntityType::Resource,
        entity_id: AnyEntityId::parse(&unsupported_resource_id.to_external())?,
        operation: EventOperation::Created,
    })?;
    sqlx::query(
        "INSERT INTO core.outbox_events \
         (id, tenant_id, event_type, event_version, correlation_id, hop_count, payload, status, attempts, available_at) \
         VALUES ($1, $2, 'resource.created', 2, $3, 0, $4, 'pending', 0, now() - interval '1 second')",
    )
    .bind(unsupported_event_id.as_uuid())
    .bind(tenant_a_id.as_uuid())
    .bind(UuidString::new_v7().as_uuid())
    .bind(&unsupported_payload)
    .execute(&db.admin_pool)
    .await?;
    let exhausted_event_id = EventId::new_v7();
    let exhausted_resource_id = ResourceId::new_v7();
    let exhausted_payload = serde_json::to_value(EventPayload {
        entity_type: EntityType::Resource,
        entity_id: AnyEntityId::parse(&exhausted_resource_id.to_external())?,
        operation: EventOperation::Created,
    })?;
    sqlx::query(
        "INSERT INTO core.outbox_events \
         (id, tenant_id, event_type, event_version, correlation_id, hop_count, payload, status, attempts, available_at) \
         VALUES ($1, $2, 'resource.created', 1, $3, 0, $4, 'pending', 3, now() - interval '1 second')",
    )
    .bind(exhausted_event_id.as_uuid())
    .bind(tenant_a_id.as_uuid())
    .bind(UuidString::new_v7().as_uuid())
    .bind(&exhausted_payload)
    .execute(&db.admin_pool)
    .await?;

    let seeded_audit = sqlx::query(
        "INSERT INTO core.audit_logs \
         (id, tenant_id, occurred_at, action, resource_kind, resource_id, decision, reason_code, correlation_id) \
         SELECT uuidv7(), $1, now() - interval '400 days' + (g * interval '1 microsecond'), \
                'wave4.hardening.audit.fixture', 'resource', uuidv7(), 'allow', 'authz.allow', uuidv7() \
         FROM generate_series(1, 5) AS g",
    )
    .bind(tenant_a_id.as_uuid())
    .execute(&db.admin_pool)
    .await?;
    require!(
        seeded_audit.rows_affected() == 5,
        "expected five seeded expired audit rows"
    );
    let expired_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs \
         WHERE tenant_id=$1 AND occurred_at < now() - interval '365 days'",
    )
    .bind(tenant_a_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        expired_before == 5,
        "expected five expired audit rows before retention, found {expired_before}"
    );

    let mut maintenance = AuditRetentionMaintenance::connect(&db.migrator_url)
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let mut options = AuditRetentionOptions::new(export_dir.clone());
    options.batch_size = 2;
    let export_report = maintenance
        .export_only(&options)
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    maintenance
        .close()
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    require!(
        export_report.exported_batches >= 1 && export_report.exported_rows >= 5,
        "archive export-only must export the expired rows: exported_batches={} exported_rows={}",
        export_report.exported_batches,
        export_report.exported_rows
    );
    let tenant_files = find_tenant_files(&export_dir, &tenant_a_external)?;
    let jsonl_path = tenant_files
        .iter()
        .find(|path| path.extension().and_then(|value| value.to_str()) == Some("jsonl"))
        .ok_or("archive export did not produce a JSONL file")?
        .clone();
    let manifest_path = tenant_files
        .iter()
        .find(|path| {
            path.file_name()
                .and_then(|value| value.to_str())
                .is_some_and(|name| name.ends_with(".manifest.json"))
        })
        .ok_or("archive export did not produce a manifest file")?
        .clone();
    let original_jsonl = fs::read(&jsonl_path)?;
    let manifest_value: Value = serde_json::from_str(&fs::read_to_string(&manifest_path)?)?;
    require!(
        manifest_value["row_count"].as_u64() == Some(5),
        "archive manifest row_count mismatch: {manifest_value}"
    );
    fs::write(&jsonl_path, b"{tampered-jsonl\n")?;
    let tampered_output = run_retention_cli(&export_dir, &db.migrator_url, "2")?;
    require!(
        !tampered_output.status.success(),
        "tampered archive must fail retention"
    );
    let expired_after_tamper: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs \
         WHERE tenant_id=$1 AND occurred_at < now() - interval '365 days'",
    )
    .bind(tenant_a_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        expired_after_tamper == 5,
        "tampered archive must not delete expired rows, found {expired_after_tamper}"
    );
    fs::write(&jsonl_path, &original_jsonl)?;
    let recovered_output = run_retention_cli(&export_dir, &db.migrator_url, "2")?;
    require!(
        recovered_output.status.success(),
        "recovered retention run failed: {}",
        String::from_utf8_lossy(&recovered_output.stderr)
    );
    let recovered_report = parse_retention_report(&recovered_output)?;
    require!(
        recovered_report["recovered_batches"].as_u64().unwrap_or(0) >= 1
            && recovered_report["purged_batches"].as_u64().unwrap_or(0) >= 1
            && recovered_report["purged_rows"].as_u64().unwrap_or(0) >= 5,
        "unexpected recovery report: {recovered_report:?}"
    );
    let expired_after_recovery: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs \
         WHERE tenant_id=$1 AND occurred_at < now() - interval '365 days'",
    )
    .bind(tenant_a_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        expired_after_recovery == 0,
        "retention must purge all expired audit rows, found {expired_after_recovery}"
    );
    let summary_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs \
         WHERE tenant_id=$1 AND action='audit.retention.purged' \
           AND reason_code='maintenance.audit_retention_purged' AND decision='allow'",
    )
    .bind(tenant_a_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        summary_rows == 1,
        "expected one retention summary row, found {summary_rows}"
    );
    let archive_purged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM runtime.audit_archive_batches \
         WHERE tenant_id=$1 AND status='purged' AND purged_rows >= 5",
    )
    .bind(tenant_a_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        archive_purged >= 1,
        "expected a purged archive batch for tenant A"
    );
    let rerun_output = run_retention_cli(&export_dir, &db.migrator_url, "2")?;
    require!(
        rerun_output.status.success(),
        "idempotent retention rerun failed"
    );
    let rerun_report = parse_retention_report(&rerun_output)?;
    require!(
        rerun_report["exported_batches"].as_u64() == Some(0)
            && rerun_report["purged_batches"].as_u64() == Some(0)
            && rerun_report["recovered_batches"].as_u64() == Some(0),
        "retention rerun must be idempotent: {rerun_report:?}"
    );

    let mut second_overrides = base_overrides.to_vec();
    second_overrides.push(("JIXIA_OUTBOX_DISPATCHER_ENABLED", "true"));
    second_overrides.push(("JIXIA_OUTBOX_IDLE_WAIT_MS", "50"));
    second_overrides.push(("JIXIA_OUTBOX_BATCH_SIZE", "50"));
    second_overrides.push(("JIXIA_OUTBOX_MAX_ATTEMPTS", "3"));
    second_overrides.push(("JIXIA_OUTBOX_BASE_BACKOFF_MS", "100"));
    second_overrides.push(("JIXIA_OUTBOX_MAX_BACKOFF_SECS", "60"));
    second_overrides.push(("JIXIA_OUTBOX_RETENTION_INTERVAL_SECS", "3600"));
    let server_two = support::spawn_server(&second_overrides, true)?;
    let addr_two = server_two.addr;
    server_two.wait_for_log_line(
        |line| line.contains("\"status\":\"already_bootstrapped\""),
        Duration::from_secs(15),
    )?;
    server_two.wait_for_log_line(
        |line| line.contains("outbox_dispatch_round_completed"),
        Duration::from_secs(15),
    )?;
    server_two.wait_for_log_line(
        |line| line.contains("outbox_event_dead_lettered"),
        Duration::from_secs(15),
    )?;

    let pending_after_restart: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.outbox_events \
         WHERE status='pending' AND tenant_id IN ($1, $2)",
    )
    .bind(tenant_a_id.as_uuid())
    .bind(tenant_b_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        pending_after_restart == 0,
        "pending outbox events must be dispatched after restart, remaining={pending_after_restart}"
    );
    let dispatched_event = sqlx::query(
        "SELECT status, attempts, dispatched_at IS NOT NULL AS dispatched \
         FROM core.outbox_events WHERE id=$1",
    )
    .bind(resource_event_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        dispatched_event.try_get::<String, _>("status")? == "dispatched"
            && dispatched_event.try_get::<i32, _>("attempts")? == 1
            && dispatched_event.try_get::<bool, _>("dispatched")?,
        "previously pending resource outbox event must be dispatched after restart"
    );
    let unsupported_state =
        sqlx::query("SELECT status, attempts FROM core.outbox_events WHERE id=$1")
            .bind(unsupported_event_id.as_uuid())
            .fetch_one(&db.admin_pool)
            .await?;
    require!(
        unsupported_state.try_get::<String, _>("status")? == "dead_letter",
        "unsupported event version must move to dead_letter"
    );
    let exhausted_state =
        sqlx::query("SELECT status, attempts FROM core.outbox_events WHERE id=$1")
            .bind(exhausted_event_id.as_uuid())
            .fetch_one(&db.admin_pool)
            .await?;
    require!(
        exhausted_state.try_get::<String, _>("status")? == "dead_letter"
            && exhausted_state.try_get::<i32, _>("attempts")? == 3,
        "exhausted retry budget event must move to dead_letter"
    );

    let app_pools = DbPools::connect(&db.app_url, &db.app_url)
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let tenant_context = TenantContext::new(tenant_a_id, admin_a_id);
    let mut first_tx = app_pools
        .begin_tenant_tx(tenant_context.clone())
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let first_claim =
        try_claim_consumer_receipt(&mut first_tx, "wave4.hardening.consumer", resource_event_id)
            .await
            .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let duplicate_claim =
        try_claim_consumer_receipt(&mut first_tx, "wave4.hardening.consumer", resource_event_id)
            .await
            .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    require!(
        first_claim && !duplicate_claim,
        "consumer receipt must deduplicate the first event"
    );
    first_tx
        .commit()
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let mut committed_tx = app_pools
        .begin_tenant_tx(tenant_context.clone())
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let persisted_duplicate = try_claim_consumer_receipt(
        &mut committed_tx,
        "wave4.hardening.consumer",
        resource_event_id,
    )
    .await
    .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    require!(
        !persisted_duplicate,
        "consumer receipt must remain deduplicated across transactions"
    );
    committed_tx
        .rollback()
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let mut rollback_tx = app_pools
        .begin_tenant_tx(tenant_context.clone())
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let rollback_claim =
        try_claim_consumer_receipt(&mut rollback_tx, "wave4.hardening.consumer", space_event_id)
            .await
            .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    require!(rollback_claim, "first rollback-path claim must succeed");
    rollback_tx
        .rollback()
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let mut redelivered_tx = app_pools
        .begin_tenant_tx(tenant_context)
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let redelivered_claim = try_claim_consumer_receipt(
        &mut redelivered_tx,
        "wave4.hardening.consumer",
        space_event_id,
    )
    .await
    .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    require!(
        redelivered_claim,
        "rolled back consumer receipt must allow redelivery"
    );
    redelivered_tx
        .commit()
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let receipt_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM runtime.outbox_consumer_receipts \
         WHERE tenant_id=$1 AND consumer_name='wave4.hardening.consumer'",
    )
    .bind(tenant_a_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        receipt_count == 2,
        "expected two deduplicated consumer receipts, found {receipt_count}"
    );
    app_pools.close().await;

    let tenant_slug_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM core.tenants WHERE slug=$1")
            .bind(&bootstrap_slug)
            .fetch_one(&db.admin_pool)
            .await?;
    require!(
        tenant_slug_count == 1,
        "restart must not duplicate the bootstrapped tenant"
    );
    let bootstrap_admin_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM core.principals WHERE email=$1")
            .bind(&bootstrap_email)
            .fetch_one(&db.admin_pool)
            .await?;
    require!(
        bootstrap_admin_count == 1,
        "restart must not duplicate the bootstrap administrator"
    );
    let session_a_after = login(
        addr_two,
        &bootstrap_slug,
        &bootstrap_email,
        bootstrap_password,
    )
    .await?;
    require!(
        session_a_after.principal.id == admin_a_id
            && session_a_after.principal.tenant_id == tenant_a_id,
        "restart must preserve bootstrap administrator identity"
    );
    let admin_a_token_after = session_a_after.access_token;
    let session_b_after =
        login(addr_two, &tenant_b_slug, &tenant_b_email, tenant_b_password).await?;
    require!(
        session_b_after.principal.tenant_id == tenant_b_id,
        "restart must preserve tenant B identity"
    );

    let audit_page_after = get_json(
        addr_two,
        "/api/v1/audit-logs?limit=100",
        Some(&admin_a_token_after),
    )
    .await?;
    require!(
        audit_page_after.status == 200,
        "audit log list after restart failed: {}",
        audit_page_after.text()
    );
    let audit_items_after: ListResponse<AuditLog> = audit_page_after.parse()?;
    require!(
        audit_items_after.items.iter().any(|entry| {
            entry.action == "audit.retention.purged"
                && entry.decision == AuditDecision::Allow
                && entry.reason_code.as_str() == "maintenance.audit_retention_purged"
                && entry.resource_id.is_none()
                && entry.actor_principal_id.is_none()
        }),
        "retention summary row must be visible through live HTTP audit logs"
    );

    let stop_two = server_two.stop_graceful()?;
    require!(
        stop_two.success && stop_two.code == Some(0),
        "second server did not exit cleanly on SIGTERM: code={:?} logs={}",
        stop_two.code,
        stop_two.logs
    );
    require!(
        stop_two.logs.contains("shutdown signal received")
            && stop_two.logs.contains("outbox_dispatcher_stopped"),
        "second server missing graceful shutdown logs"
    );
    require!(
        stop_two.logs.contains("outbox_event_dispatched")
            && stop_two.logs.contains("outbox_event_dead_lettered"),
        "dispatcher logs missing dispatch or dead-letter events"
    );
    require!(
        !stop_two.logs.contains("\"level\":\"error\""),
        "second server emitted error logs: {}",
        stop_two.logs
    );
    let _ = fs::remove_dir_all(&export_dir);
    println!(
        "W4_HARDENING_COLD_START_OK migrations=5 bootstrap_idempotent=true sigterm_code=0 restarted_pending_dispatched={pending_before_stop} dead_letter_semantics=true receipt_dedupe=true retention_purged={}",
        recovered_report["purged_rows"].as_u64().unwrap_or(0)
    );
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MixedKind {
    OwnRead,
    CrossRead,
    OwnList,
    OwnWrite,
    DeniedWrite,
    ApprovalWrite,
    CrossResolve,
    UnknownField,
}

struct MixedTenant {
    slug: String,
    admin_token: String,
    denied_token: String,
    agent_token: String,
    tenant_id: jixia_contracts::TenantId,
    admin_id: jixia_contracts::PrincipalId,
    denied_id: jixia_contracts::PrincipalId,
    agent_id: jixia_contracts::PrincipalId,
    organization_id: jixia_contracts::OrganizationId,
    space_id: jixia_contracts::SpaceId,
    resource_id: jixia_contracts::ResourceId,
}

fn planned_mixed_kind(index: usize) -> MixedKind {
    match index % 8 {
        0 => MixedKind::OwnRead,
        1 => MixedKind::CrossRead,
        2 => MixedKind::OwnList,
        3 => MixedKind::OwnWrite,
        4 => MixedKind::DeniedWrite,
        5 => MixedKind::ApprovalWrite,
        6 => MixedKind::CrossResolve,
        _ => MixedKind::UnknownField,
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

async fn build_mixed_fixture(
    addr: SocketAddr,
    system_token: &str,
    suffix: &str,
    index: usize,
) -> TestResult<MixedTenant> {
    let slug = format!("w4h-mix-{suffix}-{index}");
    let admin_email = format!("w4h-mix-{suffix}-{index}-admin@example.com");
    let admin_password = "Wave4-Hardening-MixAdmin-P@ss1";
    let created = create_system_tenant(
        addr,
        system_token,
        &slug,
        &format!("Wave4 Hardening Mix Tenant {index}"),
        &admin_email,
        admin_password,
        &format!("w4h-mix-tenant-{suffix}-{index}"),
    )
    .await?;
    let tenant_id = created.tenant.id;
    let admin_id = created
        .initial_admin_principal
        .as_ref()
        .ok_or("missing initial_admin_principal")?
        .id;
    let admin_session = login(addr, &slug, &admin_email, admin_password).await?;
    let admin_token = admin_session.access_token;
    let (organization, space) = create_org_and_space(
        addr,
        &admin_token,
        &format!("{suffix}-{index}"),
        &format!("mix{index}"),
    )
    .await?;
    let denied_password = "Wave4-Hardening-MixDenied-P@ss1";
    let (denied_principal, denied_email) = create_principal_with_password(
        addr,
        &admin_token,
        "human",
        &format!("{suffix}-{index}"),
        &format!("mixdenied{index}"),
        denied_password,
    )
    .await?;
    let denied_session = login(addr, &slug, &denied_email, denied_password).await?;
    let denied_token = denied_session.access_token;
    let agent_password = "Wave4-Hardening-MixAgent-P@ss1";
    let (agent_principal, agent_email) = create_principal_with_password(
        addr,
        &admin_token,
        "agent",
        &format!("{suffix}-{index}"),
        &format!("mixagent{index}"),
        agent_password,
    )
    .await?;
    let agent_session = login(addr, &slug, &agent_email, agent_password).await?;
    let agent_token = agent_session.access_token;
    create_delegation_grant(
        addr,
        &admin_token,
        &admin_id.to_external(),
        &agent_principal.id.to_external(),
        "space.lifecycle.manage",
        &format!("mix{index}-{suffix}"),
    )
    .await?;
    let resource_reply = request(
        addr,
        "POST",
        "/api/v1/resources",
        Some(&admin_token),
        Some(&format!("w4h-mix-setup-res-{suffix}-{index}")),
        Some(&json!({
            "resource_kind": "document",
            "resource_scope": "space",
            "organization_id": organization.id.to_external(),
            "space_id": space.id.to_external(),
            "display_name": format!("Mix Setup Resource {index}"),
        })),
    )
    .await?;
    require!(
        resource_reply.status == 201,
        "setup resource creation failed: status={} body={}",
        resource_reply.status,
        resource_reply.text()
    );
    let resource: Resource = resource_reply.parse()?;
    Ok(MixedTenant {
        slug,
        admin_token,
        denied_token,
        agent_token,
        tenant_id,
        admin_id,
        denied_id: denied_principal.id,
        agent_id: agent_principal.id,
        organization_id: organization.id,
        space_id: space.id,
        resource_id: resource.id,
    })
}

async fn run_mixed_concurrency(base: &BaseEnvironment, db: &IsolatedDatabase) -> TestResult<()> {
    ensure_app_password_env(&base.app_password)?;
    jixia_kernel::run_migrations(&db.migrator_url)
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let suffix = unique_suffix();
    let system_token = format!("jixia_w4h_mix_sys_{suffix}_0123456789abcdef");
    let token_pepper = format!("jixia_w4h_mix_pepper_{suffix}_0123456789abcdef0123456789");
    ensure_app_password_env(&base.app_password)?;
    let pools = Arc::new(
        DbPools::connect(&db.app_url, &db.app_url)
            .await
            .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?,
    );
    let auth = AuthService::new(
        SecretString::from(system_token.clone()),
        SecretString::from(token_pepper),
        86_400,
        604_800,
    )
    .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let state = AppState::new(Arc::clone(&pools), auth);
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let server_task = tokio::spawn(async move {
        serve_with_shutdown(listener, state, async move {
            let _ = shutdown_rx.await;
        })
        .await
    });

    let tenant_count = 3usize;
    let mut tenants = Vec::with_capacity(tenant_count);
    for index in 0..tenant_count {
        tenants.push(build_mixed_fixture(addr, &system_token, &suffix, index).await?);
    }
    let tenant_ids: Vec<_> = tenants
        .iter()
        .map(|value| value.tenant_id.as_uuid())
        .collect();
    let mut audit_before = Vec::with_capacity(tenant_count);
    let mut approvals_before = Vec::with_capacity(tenant_count);
    let mut outbox_before = Vec::with_capacity(tenant_count);
    for tenant in &tenants {
        audit_before.push(audit_decision_counts(&db.admin_pool, tenant.tenant_id).await?);
        let approvals: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM runtime.approval_requests WHERE tenant_id=$1 AND status='pending'",
        )
        .bind(tenant.tenant_id.as_uuid())
        .fetch_one(&db.admin_pool)
        .await?;
        approvals_before.push(approvals);
        let outbox: i64 =
            sqlx::query_scalar("SELECT count(*) FROM core.outbox_events WHERE tenant_id=$1")
                .bind(tenant.tenant_id.as_uuid())
                .fetch_one(&db.admin_pool)
                .await?;
        outbox_before.push(outbox);
    }

    let deadlock_before: i64 = sqlx::query_scalar(
        "SELECT deadlocks FROM pg_stat_database WHERE datname = current_database()",
    )
    .fetch_one(&db.admin_pool)
    .await?;
    let log_markers_before = container_log_deadlock_markers();

    let plan_len = 240usize;
    let barrier = Arc::new(tokio::sync::Barrier::new(plan_len + 1));
    let mut handles = Vec::with_capacity(plan_len);
    for index in 0..plan_len {
        let kind = planned_mixed_kind(index);
        let tenant_index = (index / 8) % tenant_count;
        let tenant = MixedTenant {
            slug: tenants[tenant_index].slug.clone(),
            admin_token: tenants[tenant_index].admin_token.clone(),
            denied_token: tenants[tenant_index].denied_token.clone(),
            agent_token: tenants[tenant_index].agent_token.clone(),
            tenant_id: tenants[tenant_index].tenant_id,
            admin_id: tenants[tenant_index].admin_id,
            denied_id: tenants[tenant_index].denied_id,
            agent_id: tenants[tenant_index].agent_id,
            organization_id: tenants[tenant_index].organization_id,
            space_id: tenants[tenant_index].space_id,
            resource_id: tenants[tenant_index].resource_id,
        };
        let other = MixedTenant {
            slug: tenants[(tenant_index + 1) % tenant_count].slug.clone(),
            admin_token: tenants[(tenant_index + 1) % tenant_count]
                .admin_token
                .clone(),
            denied_token: tenants[(tenant_index + 1) % tenant_count]
                .denied_token
                .clone(),
            agent_token: tenants[(tenant_index + 1) % tenant_count]
                .agent_token
                .clone(),
            tenant_id: tenants[(tenant_index + 1) % tenant_count].tenant_id,
            admin_id: tenants[(tenant_index + 1) % tenant_count].admin_id,
            denied_id: tenants[(tenant_index + 1) % tenant_count].denied_id,
            agent_id: tenants[(tenant_index + 1) % tenant_count].agent_id,
            organization_id: tenants[(tenant_index + 1) % tenant_count].organization_id,
            space_id: tenants[(tenant_index + 1) % tenant_count].space_id,
            resource_id: tenants[(tenant_index + 1) % tenant_count].resource_id,
        };
        let barrier = Arc::clone(&barrier);
        let suffix = suffix.clone();
        handles.push(tokio::spawn(async move {
            barrier.wait().await;
            let started = Instant::now();
            let (method, path, token, key, body, expected): (_, _, _, _, Option<Value>, u16) =
                match kind {
                    MixedKind::OwnRead => (
                        "GET",
                        format!("/api/v1/spaces/{}", tenant.space_id.to_external()),
                        Some(tenant.admin_token.clone()),
                        None,
                        None,
                        200,
                    ),
                    MixedKind::CrossRead => (
                        "GET",
                        format!("/api/v1/spaces/{}", other.space_id.to_external()),
                        Some(tenant.admin_token.clone()),
                        None,
                        None,
                        404,
                    ),
                    MixedKind::OwnList => (
                        "GET",
                        "/api/v1/spaces?limit=100".to_owned(),
                        Some(tenant.admin_token.clone()),
                        None,
                        None,
                        200,
                    ),
                    MixedKind::OwnWrite => (
                        "POST",
                        "/api/v1/resources".to_owned(),
                        Some(tenant.admin_token.clone()),
                        Some(format!("w4h-mix-write-{suffix}-{index}")),
                        Some(json!({
                            "resource_kind": "document",
                            "resource_scope": "space",
                            "organization_id": tenant.organization_id.to_external(),
                            "space_id": tenant.space_id.to_external(),
                            "display_name": format!("Mixed Write Resource {index}"),
                        })),
                        201,
                    ),
                    MixedKind::DeniedWrite => (
                        "PATCH",
                        format!("/api/v1/spaces/{}", tenant.space_id.to_external()),
                        Some(tenant.denied_token.clone()),
                        Some(format!("w4h-mix-denied-{suffix}-{index}")),
                        Some(json!({"name": format!("Mixed Denied Name {index}")})),
                        403,
                    ),
                    MixedKind::ApprovalWrite => (
                        "PATCH",
                        format!("/api/v1/spaces/{}", tenant.space_id.to_external()),
                        Some(tenant.agent_token.clone()),
                        Some(format!("w4h-mix-approval-{suffix}-{index}")),
                        Some(json!({"name": format!("Mixed Approval Name {index}")})),
                        403,
                    ),
                    MixedKind::CrossResolve => (
                        "POST",
                        "/api/v1/resources/resolve".to_owned(),
                        Some(tenant.admin_token.clone()),
                        Some(format!("w4h-mix-resolve-{suffix}-{index}")),
                        Some(json!({
                            "resource_id": other.resource_id.to_external(),
                            "scope": {
                                "kind": "space",
                                "tenant_id": tenant.tenant_id.to_external(),
                                "organization_id": tenant.organization_id.to_external(),
                                "space_id": tenant.space_id.to_external(),
                            }
                        })),
                        404,
                    ),
                    MixedKind::UnknownField => (
                        "POST",
                        "/api/v1/resources".to_owned(),
                        Some(tenant.admin_token.clone()),
                        Some(format!("w4h-mix-unknown-{suffix}-{index}")),
                        Some(json!({
                            "resource_kind": "document",
                            "resource_scope": "space",
                            "organization_id": tenant.organization_id.to_external(),
                            "space_id": tenant.space_id.to_external(),
                            "display_name": format!("Mixed Unknown Field {index}"),
                            "unknown_field": true,
                        })),
                        400,
                    ),
                };
            let payload = body.map(|value| serde_json::to_vec(&value)).transpose()?;
            let mut headers = Vec::new();
            if let Some(token) = token {
                headers.push(("Authorization".to_owned(), format!("Bearer {token}")));
            }
            if let Some(key) = key {
                headers.push(("Idempotency-Key".to_owned(), key));
            }
            let reply = tokio::task::spawn_blocking({
                let method = method.to_owned();
                let path = path.clone();
                move || send_owned(addr, method, path, headers, payload)
            })
            .await??;
            let elapsed_ms = started.elapsed().as_millis();
            Ok::<
                (
                    usize,
                    MixedKind,
                    usize,
                    u16,
                    MixedTenant,
                    MixedTenant,
                    Reply,
                    u128,
                ),
                Box<dyn Error + Send + Sync>,
            >((
                index,
                kind,
                tenant_index,
                expected,
                tenant,
                other,
                reply,
                elapsed_ms,
            ))
        }));
    }
    barrier.wait().await;
    let batch_start = Instant::now();
    let mut replies = Vec::with_capacity(plan_len);
    for handle in handles {
        replies.push(handle.await??);
    }
    let elapsed = batch_start.elapsed();

    let mut status_counts: BTreeMap<u16, usize> = BTreeMap::new();
    for (index, kind, tenant_index, expected_status, tenant, other, reply, _elapsed_ms) in &replies
    {
        *status_counts.entry(reply.status).or_default() += 1;
        require!(
            reply.status == *expected_status,
            "request {index} ({kind:?}, tenant {tenant_index}) expected {expected_status}, got {} body={}",
            reply.status,
            reply.text()
        );
        require!(
            reply.status < 500,
            "request {index} returned unexpected 5xx status {} body={}",
            reply.status,
            reply.text()
        );
        let body_text = reply.text();
        let foreign_ids = [
            other.tenant_id.to_external(),
            other.admin_id.to_external(),
            other.denied_id.to_external(),
            other.agent_id.to_external(),
            other.organization_id.to_external(),
            other.space_id.to_external(),
            other.resource_id.to_external(),
        ];
        for foreign in &foreign_ids {
            require!(
                !body_text.contains(foreign),
                "request {index} ({kind:?}) leaked foreign identifier {foreign}: {body_text}"
            );
        }
        match kind {
            MixedKind::OwnRead => {
                let space: Space = reply.parse()?;
                require!(
                    space.tenant_id == tenant.tenant_id && space.id == tenant.space_id,
                    "own read returned the wrong object"
                );
            }
            MixedKind::OwnList => {
                let page: ListResponse<Space> = reply.parse()?;
                require!(
                    page.items
                        .iter()
                        .all(|item| item.tenant_id == tenant.tenant_id)
                        && page.items.iter().any(|item| item.id == tenant.space_id),
                    "own list leaked a foreign tenant space or omitted its own space"
                );
            }
            MixedKind::OwnWrite => {
                let resource: Resource = reply.parse()?;
                require!(
                    resource.tenant_id == tenant.tenant_id
                        && resource.space_id == Some(tenant.space_id),
                    "own write returned a foreign tenant object"
                );
            }
            MixedKind::DeniedWrite | MixedKind::ApprovalWrite => {
                let problem: Problem = reply.problem()?;
                require!(
                    problem.status == 403 && problem.code == ErrorCode::Forbidden,
                    "negative decision must be a 403 FORBIDDEN problem"
                );
                if *kind == MixedKind::ApprovalWrite {
                    require!(
                        problem
                            .detail
                            .as_deref()
                            .is_some_and(|detail| detail.starts_with("approval required: apr_")),
                        "approval write problem detail mismatch: {:?}",
                        problem.detail
                    );
                }
            }
            MixedKind::CrossRead | MixedKind::CrossResolve => {
                let problem: Problem = reply.problem()?;
                require!(
                    problem.status == 404 && problem.code == ErrorCode::NotFound,
                    "cross-tenant negative request must return 404 NOT_FOUND"
                );
            }
            MixedKind::UnknownField => {
                let problem: Problem = reply.problem()?;
                require!(
                    problem.status == 400 && problem.code == ErrorCode::ValidationFailed,
                    "unknown field must return 400 VALIDATION_FAILED"
                );
            }
        }
    }
    require!(
        elapsed < Duration::from_secs(10),
        "fixed mixed batch exceeded 10s: elapsed_ms={}",
        elapsed.as_millis()
    );
    require!(
        status_counts.get(&200).copied().unwrap_or(0) == 60
            && status_counts.get(&201).copied().unwrap_or(0) == 30
            && status_counts.get(&400).copied().unwrap_or(0) == 30
            && status_counts.get(&403).copied().unwrap_or(0) == 60
            && status_counts.get(&404).copied().unwrap_or(0) == 60,
        "unexpected status distribution for mixed batch: {status_counts:?}"
    );

    for (tenant_index, tenant) in tenants.iter().enumerate() {
        let after = audit_decision_counts(&db.admin_pool, tenant.tenant_id).await?;
        let before = audit_before[tenant_index];
        require!(
            after.0 - before.0 == 10,
            "tenant {tenant_index} allow audit conservation mismatch: delta={} expected=10",
            after.0 - before.0
        );
        require!(
            after.1 - before.1 == 10,
            "tenant {tenant_index} deny audit conservation mismatch: delta={} expected=10",
            after.1 - before.1
        );
        require!(
            after.2 - before.2 == 10,
            "tenant {tenant_index} require_approval conservation mismatch: delta={} expected=10",
            after.2 - before.2
        );
        require!(
            after.3 - before.3 == 30,
            "tenant {tenant_index} total audit conservation mismatch: delta={} expected=30",
            after.3 - before.3
        );
        let approvals_after: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM runtime.approval_requests WHERE tenant_id=$1 AND status='pending'",
        )
        .bind(tenant.tenant_id.as_uuid())
        .fetch_one(&db.admin_pool)
        .await?;
        require!(
            approvals_after - approvals_before[tenant_index] == 10,
            "tenant {tenant_index} approval request conservation mismatch"
        );
        let outbox_after: i64 =
            sqlx::query_scalar("SELECT count(*) FROM core.outbox_events WHERE tenant_id=$1")
                .bind(tenant.tenant_id.as_uuid())
                .fetch_one(&db.admin_pool)
                .await?;
        require!(
            outbox_after - outbox_before[tenant_index] == 20,
            "tenant {tenant_index} outbox conservation mismatch: delta={} expected=20",
            outbox_after - outbox_before[tenant_index]
        );
    }
    let allow_actions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs \
         WHERE tenant_id = ANY($1::uuid[]) AND action='resource.created' AND decision='allow'",
    )
    .bind(&tenant_ids)
    .fetch_one(&db.admin_pool)
    .await?;
    require!(
        allow_actions >= 30,
        "expected at least thirty atomic allow audit rows, found {allow_actions}"
    );

    let deny_before_probe: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs \
         WHERE tenant_id=$1 AND action='space.update' AND decision='deny'",
    )
    .bind(tenants[0].tenant_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    let approval_before_probe: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs \
         WHERE tenant_id=$1 AND action='space.update' AND decision='require_approval'",
    )
    .bind(tenants[0].tenant_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    let outbox_before_probe: i64 =
        sqlx::query_scalar("SELECT count(*) FROM core.outbox_events WHERE tenant_id=$1")
            .bind(tenants[0].tenant_id.as_uuid())
            .fetch_one(&db.admin_pool)
            .await?;
    let mut guards = Vec::with_capacity(MAIN_POOL_MAX_CONNECTIONS as usize);
    for _ in 0..(MAIN_POOL_MAX_CONNECTIONS - 1) {
        guards.push(
            pools
                .begin_main_tx()
                .await
                .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?,
        );
    }
    let saturated_deny_started = Instant::now();
    let saturated_deny = tokio::time::timeout(
        Duration::from_secs(2),
        request(
            addr,
            "PATCH",
            &format!("/api/v1/spaces/{}", tenants[0].space_id.to_external()),
            Some(&tenants[0].denied_token),
            Some(&format!("w4h-saturated-deny-{suffix}")),
            Some(&json!({"name": "Saturated Denied Attempt"})),
        ),
    )
    .await
    .map_err(|_| "denied audit write blocked under main pool saturation")??;
    let saturated_deny_ms = saturated_deny_started.elapsed().as_millis();
    require!(
        saturated_deny.status == 403 && saturated_deny.problem()?.code == ErrorCode::Forbidden,
        "saturated denied request must return 403"
    );
    let saturated_approval_started = Instant::now();
    let saturated_approval = tokio::time::timeout(
        Duration::from_secs(2),
        request(
            addr,
            "PATCH",
            &format!("/api/v1/spaces/{}", tenants[0].space_id.to_external()),
            Some(&tenants[0].agent_token),
            Some(&format!("w4h-saturated-approval-{suffix}")),
            Some(&json!({"name": "Saturated Approval Attempt"})),
        ),
    )
    .await
    .map_err(|_| "approval audit write blocked under main pool saturation")??;
    let saturated_approval_ms = saturated_approval_started.elapsed().as_millis();
    require!(
        saturated_approval.status == 403
            && saturated_approval.problem()?.code == ErrorCode::Forbidden,
        "saturated approval request must return 403"
    );
    let saturated_problem = saturated_approval.problem()?;
    require!(
        saturated_problem
            .detail
            .as_deref()
            .is_some_and(|detail| detail.starts_with("approval required: apr_")),
        "saturated approval detail mismatch"
    );
    for guard in guards {
        guard
            .rollback()
            .await
            .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    }
    let deny_after_probe: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs \
         WHERE tenant_id=$1 AND action='space.update' AND decision='deny'",
    )
    .bind(tenants[0].tenant_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    let approval_after_probe: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs \
         WHERE tenant_id=$1 AND action='space.update' AND decision='require_approval'",
    )
    .bind(tenants[0].tenant_id.as_uuid())
    .fetch_one(&db.admin_pool)
    .await?;
    let outbox_after_probe: i64 =
        sqlx::query_scalar("SELECT count(*) FROM core.outbox_events WHERE tenant_id=$1")
            .bind(tenants[0].tenant_id.as_uuid())
            .fetch_one(&db.admin_pool)
            .await?;
    require!(
        deny_after_probe - deny_before_probe == 1
            && approval_after_probe - approval_before_probe == 1
            && outbox_after_probe - outbox_before_probe == 1,
        "saturated audit_pool writes must be persisted exactly once"
    );
    let deadlock_after: i64 = sqlx::query_scalar(
        "SELECT deadlocks FROM pg_stat_database WHERE datname = current_database()",
    )
    .fetch_one(&db.admin_pool)
    .await?;
    let deadlock_delta = deadlock_after - deadlock_before;
    require!(
        deadlock_delta == 0,
        "pg_stat_database.deadlocks increased by {deadlock_delta}"
    );
    let log_markers_after = container_log_deadlock_markers();
    let log_marker_delta = match (log_markers_before, log_markers_after) {
        (Some(before), Some(after)) => {
            require!(
                after == before,
                "container logs gained 40P01 markers: before={before} after={after}"
            );
            Some(after.saturating_sub(before) as i64)
        }
        _ => None,
    };

    let _ = shutdown_tx.send(());
    match server_task.await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return Err(format!("in-process server failed: {error}").into()),
        Err(error) => return Err(format!("in-process server join failed: {error}").into()),
    }
    println!(
        "W4_HARDENING_CONCURRENCY_OK requests={plan_len} concurrent=true elapsed_ms={} leaks=0 unexpected_5xx=0 status_counts={status_counts:?} audit_conservation=true deadlock_delta={deadlock_delta} container_40p01_delta={log_marker_delta:?} saturated_deny_ms={saturated_deny_ms} saturated_approval_ms={saturated_approval_ms}",
        elapsed.as_millis()
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn wave4_hardening_cold_start_restart_recovery_retention_and_concurrency() -> TestResult<()> {
    let Some(base) = configured_environment()? else {
        return Ok(());
    };
    ensure_app_password_env(&base.app_password)?;

    let cold_db = create_isolated_database(&base, "cold").await?;
    let cold_outcome = run_cold_start_restart_recovery(&base, &cold_db).await;
    let cold_cleanup = cold_db.cleanup().await;
    cold_db.admin_pool.close().await;
    cold_db.manager_pool.close().await;
    match (cold_outcome, cold_cleanup) {
        (Ok(()), Ok(())) => {}
        (Err(error), Ok(())) => return Err(error),
        (Ok(()), Err(error)) => return Err(format!("cold cleanup failed: {error}").into()),
        (Err(error), Err(cleanup_error)) => {
            return Err(
                format!("cold body failed: {error}; cleanup failed: {cleanup_error}").into(),
            )
        }
    }

    let mixed_db = create_isolated_database(&base, "mix").await?;
    let mixed_outcome = run_mixed_concurrency(&base, &mixed_db).await;
    let mixed_cleanup = mixed_db.cleanup().await;
    mixed_db.admin_pool.close().await;
    mixed_db.manager_pool.close().await;
    match (mixed_outcome, mixed_cleanup) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) => Err(error),
        (Ok(()), Err(error)) => Err(format!("mixed cleanup failed: {error}").into()),
        (Err(error), Err(cleanup_error)) => {
            Err(format!("mixed body failed: {error}; cleanup failed: {cleanup_error}").into())
        }
    }
}
