use jixia_contracts::{
    AuthSessionResponse, ListResponse, Organization, Principal, Resource, Space,
    SystemTenantCreateResponse,
};
use jixia_kernel::outbox::{BackoffPolicy, OutboxDispatcher, TracingTransport};
use jixia_kernel::sqlx::{self, postgres::PgPoolOptions, AssertSqlSafe, PgPool};
use jixia_kernel::{AuthService, DbPools, MAIN_POOL_MAX_CONNECTIONS};
use jixia_server::{serve_with_shutdown, AppState};
use secrecy::SecretString;
use serde::Serialize;
use serde_json::{json, Value};
use std::error::Error;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

type BenchResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

const LIST_STAGE_BASELINE_MS: f64 = 0.209;
const OBJECT_STAGE_BASELINE_MS: f64 = 0.500;
const EXPLAIN_CEILING_MS: f64 = 15.0;

struct Config {
    concurrency: usize,
    requests: usize,
    tenants: usize,
    explain_runs: usize,
    json_out: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            concurrency: 8,
            requests: 32,
            tenants: 2,
            explain_runs: 7,
            json_out: None,
        }
    }
}

#[derive(Debug, Clone)]
struct HttpRequest {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
}

struct HttpResponse {
    status: u16,
    body: Vec<u8>,
}

#[derive(Serialize)]
struct LatencySummary {
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
    max_ms: f64,
}

#[derive(Serialize)]
struct ScenarioReport {
    requests: usize,
    successes: usize,
    throughput_rps: f64,
    latency_ms: LatencySummary,
}

#[derive(Serialize)]
struct ExplainReport {
    query: String,
    runs: usize,
    baseline_ms: f64,
    median_ms: f64,
    delta_ms: f64,
    ratio_to_baseline: f64,
    min_ms: f64,
    max_ms: f64,
    samples_ms: Vec<f64>,
    expected_index_fragment: String,
    index_hit: bool,
    seq_scan: bool,
    ceiling_ms: f64,
    sample_plan: String,
}

struct TenantFixture {
    slug: String,
    admin_email: String,
    admin_password: String,
    admin_token: String,
    denied_token: String,
    tenant_id: jixia_contracts::TenantId,
    admin_id: jixia_contracts::PrincipalId,
    organization_id: jixia_contracts::OrganizationId,
    space_id: jixia_contracts::SpaceId,
}

fn parse_config() -> BenchResult<Config> {
    let mut config = Config::default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--concurrency" => {
                let value = next_arg(&args, index, "--concurrency")?;
                config.concurrency = parse_positive(value, "--concurrency")?;
                index += 2;
            }
            "--requests" => {
                let value = next_arg(&args, index, "--requests")?;
                config.requests = parse_positive(value, "--requests")?;
                index += 2;
            }
            "--tenants" => {
                let value = next_arg(&args, index, "--tenants")?;
                config.tenants = parse_positive(value, "--tenants")?;
                index += 2;
            }
            "--explain-runs" => {
                let value = next_arg(&args, index, "--explain-runs")?;
                config.explain_runs = parse_positive(value, "--explain-runs")?;
                index += 2;
            }
            "--json-out" => {
                let value = next_arg(&args, index, "--json-out")?;
                if value.is_empty() {
                    return Err("--json-out must not be empty".into());
                }
                config.json_out = Some(PathBuf::from(value));
                index += 2;
            }
            "--help" | "-h" => {
                println!(
                    "load_bench [--concurrency N] [--requests N] [--tenants N] [--explain-runs N] [--json-out PATH]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unsupported argument: {other}").into()),
        }
    }
    if config.tenants > config.concurrency && config.concurrency > 1 {
        // Tenant rotation still works with fewer concurrent slots; no adjustment is required.
    }
    Ok(config)
}

fn next_arg<'a>(args: &'a [String], index: usize, flag: &str) -> BenchResult<&'a str> {
    args.get(index + 1)
        .map(String::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{flag} requires a value").into())
}

fn parse_positive(value: &str, flag: &str) -> BenchResult<usize> {
    let parsed = value
        .parse::<usize>()
        .map_err(|_| format!("{flag} must be a positive integer"))?;
    if parsed == 0 {
        return Err(format!("{flag} must be a positive integer").into());
    }
    Ok(parsed)
}

fn required_env(name: &str) -> BenchResult<String> {
    match std::env::var(name) {
        Ok(value) if !value.is_empty() => Ok(value),
        _ => Err(format!("missing required environment variable {name}").into()),
    }
}

fn nonce() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    format!("{:x}{:x}", std::process::id(), nanos % 1_000_000_000_000)
}

fn send_sync(addr: SocketAddr, request: &HttpRequest) -> BenchResult<HttpResponse> {
    let mut stream = TcpStream::connect(addr)?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut head = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
        request.method, request.path, addr
    );
    let mut has_content_type = false;
    for (name, value) in &request.headers {
        if name.eq_ignore_ascii_case("content-type") {
            has_content_type = true;
        }
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(body) = &request.body {
        if !has_content_type {
            head.push_str("Content-Type: application/json\r\n");
        }
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    let mut bytes = head.into_bytes();
    if let Some(body) = &request.body {
        bytes.extend_from_slice(body);
    }
    stream.write_all(&bytes)?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or("malformed HTTP response")?;
    let status_line = std::str::from_utf8(&raw[..split])?
        .lines()
        .next()
        .ok_or("missing HTTP status line")?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or("missing HTTP status code")?;
    Ok(HttpResponse {
        status,
        body: raw[split + 4..].to_vec(),
    })
}

async fn send_async(addr: SocketAddr, request: HttpRequest) -> BenchResult<HttpResponse> {
    tokio::task::spawn_blocking(move || send_sync(addr, &request))
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?
}

fn bearer(token: &str) -> (String, String) {
    ("Authorization".to_owned(), format!("Bearer {token}"))
}

fn json_request(
    method: &str,
    path: &str,
    token: Option<&str>,
    key: Option<&str>,
    body: &Value,
) -> BenchResult<HttpRequest> {
    let mut headers = Vec::new();
    if let Some(token) = token {
        headers.push(bearer(token));
    }
    if let Some(key) = key {
        headers.push(("Idempotency-Key".to_owned(), key.to_owned()));
    }
    Ok(HttpRequest {
        method: method.to_owned(),
        path: path.to_owned(),
        headers,
        body: Some(serde_json::to_vec(body)?),
    })
}

fn get_request(path: &str, token: &str) -> HttpRequest {
    HttpRequest {
        method: "GET".to_owned(),
        path: path.to_owned(),
        headers: vec![bearer(token)],
        body: None,
    }
}

fn response_text(response: &HttpResponse) -> String {
    String::from_utf8_lossy(&response.body).into_owned()
}

async fn api(
    addr: SocketAddr,
    request: HttpRequest,
    expected_status: u16,
) -> BenchResult<HttpResponse> {
    let response = send_async(addr, request).await?;
    if response.status != expected_status {
        return Err(format!(
            "expected HTTP {expected_status}, received {} body={}",
            response.status,
            response_text(&response)
        )
        .into());
    }
    Ok(response)
}

async fn create_tenant_fixtures(
    addr: SocketAddr,
    config: &Config,
    system_token: &str,
    run_tag: &str,
) -> BenchResult<Vec<TenantFixture>> {
    let mut fixtures = Vec::with_capacity(config.tenants);
    for tenant_index in 0..config.tenants {
        let slug = format!("bench-{run_tag}-t{tenant_index}");
        let admin_email = format!("bench-{run_tag}-t{tenant_index}-admin@example.com");
        let admin_password = "Wave4-Load-Bench-P@ss1".to_owned();
        let tenant_response = api(
            addr,
            json_request(
                "POST",
                "/api/v1/system/tenants",
                Some(system_token),
                Some(&format!("bench-tenant-{run_tag}-{tenant_index}")),
                &json!({
                    "slug": slug,
                    "name": format!("Load Bench Tenant {tenant_index}"),
                    "initial_admin": {
                        "email": admin_email,
                        "display_name": format!("Load Bench Admin {tenant_index}"),
                        "password": admin_password,
                    }
                }),
            )?,
            201,
        )
        .await?;
        let created: SystemTenantCreateResponse = serde_json::from_slice(&tenant_response.body)?;
        let tenant_id = created.tenant.id;
        let admin_id = created
            .initial_admin_principal
            .as_ref()
            .ok_or("tenant creation omitted initial_admin_principal")?
            .id;

        let login_response = api(
            addr,
            json_request(
                "POST",
                "/api/v1/auth/login",
                None,
                None,
                &json!({
                    "tenant_slug": slug,
                    "email": admin_email,
                    "password": admin_password,
                }),
            )?,
            200,
        )
        .await?;
        let session: AuthSessionResponse = serde_json::from_slice(&login_response.body)?;
        let admin_token = session.access_token;

        let org_response = api(
            addr,
            json_request(
                "POST",
                "/api/v1/organizations",
                Some(&admin_token),
                Some(&format!("bench-org-{run_tag}-{tenant_index}")),
                &json!({
                    "slug": format!("bench-org-{run_tag}-{tenant_index}"),
                    "name": format!("Load Bench Org {tenant_index}"),
                }),
            )?,
            201,
        )
        .await?;
        let organization: Organization = serde_json::from_slice(&org_response.body)?;

        let space_response = api(
            addr,
            json_request(
                "POST",
                "/api/v1/spaces",
                Some(&admin_token),
                Some(&format!("bench-space-{run_tag}-{tenant_index}")),
                &json!({
                    "organization_id": organization.id.to_external(),
                    "slug": format!("bench-space-{run_tag}-{tenant_index}"),
                    "name": format!("Load Bench Space {tenant_index}"),
                    "visibility": "organization",
                }),
            )?,
            201,
        )
        .await?;
        let space: Space = serde_json::from_slice(&space_response.body)?;

        let denied_email = format!("bench-{run_tag}-t{tenant_index}-denied@example.com");
        let denied_password = "Wave4-Load-Bench-D3nied-P@ss1";
        let principal_response = api(
            addr,
            json_request(
                "POST",
                "/api/v1/principals",
                Some(&admin_token),
                Some(&format!("bench-principal-{run_tag}-{tenant_index}")),
                &json!({
                    "kind": "human",
                    "email": denied_email,
                    "display_name": format!("Load Bench Denied {tenant_index}"),
                }),
            )?,
            201,
        )
        .await?;
        let principal: Principal = serde_json::from_slice(&principal_response.body)?;
        api(
            addr,
            json_request(
                "POST",
                &format!(
                    "/api/v1/principals/{}/credentials",
                    principal.id.to_external()
                ),
                Some(&admin_token),
                Some(&format!("bench-credential-{run_tag}-{tenant_index}")),
                &json!({
                    "credential_kind": "password",
                    "secret": denied_password,
                }),
            )?,
            201,
        )
        .await?;
        let denied_login = api(
            addr,
            json_request(
                "POST",
                "/api/v1/auth/login",
                None,
                None,
                &json!({
                    "tenant_slug": slug,
                    "email": denied_email,
                    "password": denied_password,
                }),
            )?,
            200,
        )
        .await?;
        let denied_session: AuthSessionResponse = serde_json::from_slice(&denied_login.body)?;

        fixtures.push(TenantFixture {
            slug,
            admin_email,
            admin_password,
            admin_token,
            denied_token: denied_session.access_token,
            tenant_id,
            admin_id,
            organization_id: organization.id,
            space_id: space.id,
        });
    }
    Ok(fixtures)
}

struct BulkSeedArgs {
    tenant: jixia_kernel::sqlx::types::Uuid,
    organization: jixia_kernel::sqlx::types::Uuid,
    prefix: String,
    count: i32,
}

async fn insert_bulk_rows(admin_pool: &PgPool, args: BulkSeedArgs) -> BenchResult<()> {
    sqlx::query(
        "INSERT INTO core.organizations (id, tenant_id, organization_kind, slug, name) \
         SELECT uuidv7(), $1, 'standard', $2 || '-' || g, 'Bench Bulk Org ' || g \
         FROM generate_series(1, $3::int) AS g",
    )
    .bind(args.tenant)
    .bind(&args.prefix)
    .bind(args.count)
    .execute(admin_pool)
    .await?;
    sqlx::query(
        "INSERT INTO core.spaces (id, tenant_id, organization_id, slug, name, visibility, status) \
         SELECT uuidv7(), $1, $2, $3 || '-' || g, 'Bench Bulk Space ' || g, 'organization', 'active' \
         FROM generate_series(1, $4::int) AS g",
    )
    .bind(args.tenant)
    .bind(args.organization)
    .bind(&args.prefix)
    .bind(args.count)
    .execute(admin_pool)
    .await?;
    sqlx::query(
        "INSERT INTO core.space_configurations (id, tenant_id, space_id) \
         SELECT uuidv7(), s.tenant_id, s.id FROM core.spaces AS s \
         WHERE s.tenant_id = $1 \
           AND NOT EXISTS ( \
             SELECT 1 FROM core.space_configurations AS c \
             WHERE c.tenant_id = s.tenant_id AND c.space_id = s.id)",
    )
    .bind(args.tenant)
    .execute(admin_pool)
    .await?;
    Ok(())
}

async fn seed_explain_rows(
    admin_pool: &PgPool,
    fixtures: &[TenantFixture],
    run_tag: &str,
) -> BenchResult<()> {
    for (index, fixture) in fixtures.iter().enumerate() {
        let tenant = fixture.tenant_id.as_uuid();
        let suffix = tenant.simple().to_string();
        let organization_id = fixture.organization_id.as_uuid();
        let count = if index == 0 { 600 } else { 1_000 };
        insert_bulk_rows(
            admin_pool,
            BulkSeedArgs {
                tenant,
                organization: organization_id,
                prefix: format!("bench-bulk-{}", &suffix[..8]),
                count,
            },
        )
        .await?;
    }
    if fixtures.len() == 1 {
        let decoy_tenant: jixia_kernel::sqlx::types::Uuid = sqlx::query_scalar(
            "INSERT INTO core.tenants (id, slug, name) \
             VALUES (uuidv7(), $1, 'Load Bench Decoy Tenant') RETURNING id::uuid",
        )
        .bind(format!("bench-decoy-{run_tag}"))
        .fetch_one(admin_pool)
        .await?;
        let decoy_organization: jixia_kernel::sqlx::types::Uuid = sqlx::query_scalar(
            "INSERT INTO core.organizations (id, tenant_id, organization_kind, slug, name) \
             VALUES (uuidv7(), $1, 'standard', $2, 'Load Bench Decoy Org') RETURNING id::uuid",
        )
        .bind(decoy_tenant)
        .bind(format!("bench-decoy-org-{run_tag}"))
        .fetch_one(admin_pool)
        .await?;
        insert_bulk_rows(
            admin_pool,
            BulkSeedArgs {
                tenant: decoy_tenant,
                organization: decoy_organization,
                prefix: format!("bench-decoy-bulk-{run_tag}"),
                count: 1_000,
            },
        )
        .await?;
    }
    sqlx::query("ANALYZE core.organizations, core.spaces, core.space_configurations")
        .execute(admin_pool)
        .await?;
    Ok(())
}

fn parse_execution_ms(plan: &str) -> Option<f64> {
    plan.lines().find_map(|line| {
        let value = line.strip_prefix("Execution Time: ")?.strip_suffix(" ms")?;
        let parsed = value.trim().parse::<f64>().ok()?;
        parsed.is_finite().then_some(parsed)
    })
}

fn median(samples: &[f64]) -> f64 {
    let mut sorted = samples.to_vec();
    sorted.sort_by(|left, right| left.total_cmp(right));
    let length = sorted.len();
    if length == 0 {
        return 0.0;
    }
    if length % 2 == 1 {
        sorted[length / 2]
    } else {
        (sorted[length / 2 - 1] + sorted[length / 2]) / 2.0
    }
}

async fn measure_explain(
    app_url: &str,
    fixture: &TenantFixture,
    query_name: &str,
    query_sql: &str,
    expected_index_fragment: &str,
    baseline_ms: f64,
    runs: usize,
) -> BenchResult<ExplainReport> {
    let app_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(app_url)
        .await?;
    let mut tx = app_pool.begin().await?;
    sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
        .bind(fixture.tenant_id.as_uuid().to_string())
        .execute(&mut *tx)
        .await?;
    let explain_sql = format!("EXPLAIN (ANALYZE, BUFFERS) {query_sql}");
    let mut samples = Vec::with_capacity(runs);
    let mut index_hit = false;
    let mut seq_scan = false;
    let mut sample_plan = String::new();
    for run_index in 0..runs {
        let plan_rows: Vec<String> = if query_name == "list_stage" {
            let cursor = jixia_contracts::SpaceId::new_v7().as_uuid();
            sqlx::query_scalar(AssertSqlSafe(explain_sql.clone()))
                .bind(fixture.tenant_id.as_uuid())
                .bind(cursor)
                .fetch_all(&mut *tx)
                .await?
        } else {
            sqlx::query_scalar(AssertSqlSafe(explain_sql.clone()))
                .bind(fixture.tenant_id.as_uuid())
                .bind(fixture.space_id.as_uuid())
                .fetch_all(&mut *tx)
                .await?
        };
        let plan = plan_rows.join("\n");
        if run_index == 0 {
            sample_plan = plan.clone();
        }
        let execution_ms = parse_execution_ms(&plan)
            .ok_or_else(|| format!("{query_name} EXPLAIN plan lacks Execution Time: {plan}"))?;
        samples.push(execution_ms);
        index_hit = plan.contains(expected_index_fragment);
        seq_scan = plan.contains("Seq Scan on core.");
        if !index_hit {
            return Err(format!(
                "{query_name} EXPLAIN plan did not contain index fragment {expected_index_fragment}: {plan}"
            )
            .into());
        }
        if seq_scan {
            return Err(format!(
                "{query_name} EXPLAIN plan contains a full table sequential scan: {plan}"
            )
            .into());
        }
    }
    tx.rollback().await?;
    app_pool.close().await;
    let median_ms = median(&samples);
    let min_ms = samples.iter().copied().fold(f64::INFINITY, f64::min);
    let max_ms = samples.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !(median_ms.is_finite() && median_ms < EXPLAIN_CEILING_MS) {
        return Err(format!(
            "{query_name} median {median_ms:.3}ms exceeds anti-degradation ceiling {EXPLAIN_CEILING_MS:.3}ms"
        )
        .into());
    }
    Ok(ExplainReport {
        query: query_name.to_owned(),
        runs,
        baseline_ms,
        median_ms,
        delta_ms: median_ms - baseline_ms,
        ratio_to_baseline: median_ms / baseline_ms,
        min_ms,
        max_ms,
        samples_ms: samples,
        expected_index_fragment: expected_index_fragment.to_owned(),
        index_hit,
        seq_scan,
        ceiling_ms: EXPLAIN_CEILING_MS,
        sample_plan,
    })
}

fn latency_summary(mut samples_ns: Vec<u64>) -> LatencySummary {
    if samples_ns.is_empty() {
        return LatencySummary {
            p50_ms: 0.0,
            p95_ms: 0.0,
            p99_ms: 0.0,
            max_ms: 0.0,
        };
    }
    samples_ns.sort_unstable();
    let percentile = |fraction: f64| -> f64 {
        let length = samples_ns.len();
        let rank = ((fraction * length as f64).ceil() as usize).clamp(1, length);
        samples_ns[rank - 1] as f64 / 1_000_000.0
    };
    LatencySummary {
        p50_ms: percentile(0.50),
        p95_ms: percentile(0.95),
        p99_ms: percentile(0.99),
        max_ms: samples_ns[samples_ns.len() - 1] as f64 / 1_000_000.0,
    }
}

fn main() -> BenchResult<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async_main())
}

async fn async_main() -> BenchResult<()> {
    let config = parse_config()?;
    let migrator_url = required_env("MIGRATOR_DATABASE_URL")?;
    let app_url = required_env("DATABASE_URL")?;
    let audit_url = std::env::var("JIXIA_AUDIT_DATABASE_URL")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| app_url.clone());
    let _app_password = required_env("JIXIA_APP_PASSWORD")?;
    let system_token = required_env("JIXIA_SYSTEM_TOKEN")?;
    let token_pepper = required_env("JIXIA_TOKEN_PEPPER")?;

    jixia_kernel::run_migrations(&migrator_url)
        .await
        .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    let pools = Arc::new(
        DbPools::connect(&app_url, &audit_url)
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
        .map_err(|error| error.to_string())
    });

    let admin_pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&migrator_url)
        .await?;
    let run_tag = nonce();
    let fixtures = create_tenant_fixtures(addr, &config, &system_token, &run_tag).await?;
    seed_explain_rows(&admin_pool, &fixtures, &run_tag).await?;

    let deadlocks_before: i64 = sqlx::query_scalar(
        "SELECT deadlocks FROM pg_stat_database WHERE datname = current_database()",
    )
    .fetch_one(&admin_pool)
    .await?;

    let list_stage_query = "SELECT s.id::text, coalesce(c.require_approval_for_high_risk, FALSE) \
         FROM core.spaces s \
         LEFT JOIN core.space_configurations c ON c.tenant_id=s.tenant_id AND c.space_id=s.id \
         WHERE s.tenant_id=$1::core.jixia_uuidv7 AND s.status <> 'deleted' \
           AND ($2::uuid IS NULL OR s.id < $2::uuid) \
         ORDER BY s.id DESC LIMIT 23";
    let object_stage_query = "SELECT s.organization_id::text, s.visibility, s.status, \
                coalesce(c.require_approval_for_high_risk, FALSE) \
         FROM core.spaces s \
         LEFT JOIN core.space_configurations c \
           ON c.tenant_id=s.tenant_id AND c.space_id=s.id \
         WHERE s.tenant_id=$1 AND s.id=$2";
    let list_explain = measure_explain(
        &app_url,
        &fixtures[0],
        "list_stage",
        list_stage_query,
        "spaces_tenant_id_key",
        LIST_STAGE_BASELINE_MS,
        config.explain_runs,
    )
    .await?;
    let object_explain = measure_explain(
        &app_url,
        &fixtures[0],
        "object_stage",
        object_stage_query,
        "spaces_tenant_id_key",
        OBJECT_STAGE_BASELINE_MS,
        config.explain_runs,
    )
    .await?;

    let mut scenarios = serde_json::Map::new();

    // Auth Login
    let login_report = {
        let index_lookup = &fixtures;
        let total = config.requests;
        let concurrency = config.concurrency;
        let start = Instant::now();
        let mut latencies = Vec::with_capacity(total);
        let mut next_index = 0usize;
        while next_index < total {
            let batch_end = (next_index + concurrency).min(total);
            let mut tasks = Vec::with_capacity(batch_end - next_index);
            for index in next_index..batch_end {
                let fixture = &index_lookup[index % index_lookup.len()];
                let request = json_request(
                    "POST",
                    "/api/v1/auth/login",
                    None,
                    None,
                    &json!({
                        "tenant_slug": fixture.slug,
                        "email": fixture.admin_email,
                        "password": fixture.admin_password,
                    }),
                )?;
                tasks.push(tokio::spawn(async move {
                    let started = Instant::now();
                    let response = send_async(addr, request).await?;
                    let elapsed = started.elapsed().as_nanos() as u64;
                    if response.status != 200 {
                        return Err(format!(
                            "login expected 200, received {} body={}",
                            response.status,
                            response_text(&response)
                        )
                        .into());
                    }
                    Ok::<u64, Box<dyn Error + Send + Sync>>(elapsed)
                }));
            }
            for task in tasks {
                latencies.push(task.await??);
            }
            next_index = batch_end;
        }
        let elapsed = start.elapsed();
        let successes = latencies.len();
        ScenarioReport {
            requests: total,
            successes,
            throughput_rps: successes as f64 / elapsed.as_secs_f64(),
            latency_ms: latency_summary(latencies),
        }
    };
    println!("LOAD_BENCH_SCENARIO name=auth_login requests={} successes={} throughput_rps={:.2} p50_ms={:.3} p95_ms={:.3} p99_ms={:.3} max_ms={:.3}", login_report.requests, login_report.successes, login_report.throughput_rps, login_report.latency_ms.p50_ms, login_report.latency_ms.p95_ms, login_report.latency_ms.p99_ms, login_report.latency_ms.max_ms);
    scenarios.insert(
        "auth_login".to_owned(),
        serde_json::to_value(&login_report)?,
    );

    // Stage-1 List
    let list_report = {
        let fixtures_ref = &fixtures;
        let total = config.requests;
        let concurrency = config.concurrency;
        let start = Instant::now();
        let mut latencies = Vec::with_capacity(total);
        let mut next_index = 0usize;
        while next_index < total {
            let batch_end = (next_index + concurrency).min(total);
            let mut tasks = Vec::with_capacity(batch_end - next_index);
            for index in next_index..batch_end {
                let fixture = &fixtures_ref[index % fixtures_ref.len()];
                let request = get_request("/api/v1/spaces?limit=20", &fixture.admin_token);
                let expected_tenant = fixture.tenant_id.to_external();
                tasks.push(tokio::spawn(async move {
                    let started = Instant::now();
                    let response = send_async(addr, request).await?;
                    let elapsed = started.elapsed().as_nanos() as u64;
                    if response.status != 200 {
                        return Err(format!(
                            "stage1 list expected 200, received {} body={}",
                            response.status,
                            response_text(&response)
                        )
                        .into());
                    }
                    let page: ListResponse<Space> = serde_json::from_slice(&response.body)?;
                    for item in &page.items {
                        if item.tenant_id.to_external() != expected_tenant {
                            return Err("stage1 list leaked a foreign tenant item".into());
                        }
                    }
                    Ok::<u64, Box<dyn Error + Send + Sync>>(elapsed)
                }));
            }
            for task in tasks {
                latencies.push(task.await??);
            }
            next_index = batch_end;
        }
        let elapsed = start.elapsed();
        let successes = latencies.len();
        ScenarioReport {
            requests: total,
            successes,
            throughput_rps: successes as f64 / elapsed.as_secs_f64(),
            latency_ms: latency_summary(latencies),
        }
    };
    println!("LOAD_BENCH_SCENARIO name=stage1_list requests={} successes={} throughput_rps={:.2} p50_ms={:.3} p95_ms={:.3} p99_ms={:.3} max_ms={:.3}", list_report.requests, list_report.successes, list_report.throughput_rps, list_report.latency_ms.p50_ms, list_report.latency_ms.p95_ms, list_report.latency_ms.p99_ms, list_report.latency_ms.max_ms);
    scenarios.insert(
        "stage1_list".to_owned(),
        serde_json::to_value(&list_report)?,
    );

    // Object Check via /api/v1/authz/check
    let object_report = {
        let fixtures_ref = &fixtures;
        let total = config.requests;
        let concurrency = config.concurrency;
        let start = Instant::now();
        let mut latencies = Vec::with_capacity(total);
        let mut next_index = 0usize;
        while next_index < total {
            let batch_end = (next_index + concurrency).min(total);
            let mut tasks = Vec::with_capacity(batch_end - next_index);
            for index in next_index..batch_end {
                let fixture = &fixtures_ref[index % fixtures_ref.len()];
                let request = json_request(
                    "POST",
                    "/api/v1/authz/check",
                    Some(&fixture.admin_token),
                    None,
                    &json!({
                        "principal_id": fixture.admin_id.to_external(),
                        "capability_id": "space.content.read",
                        "scope": {
                            "kind": "space",
                            "tenant_id": fixture.tenant_id.to_external(),
                            "organization_id": fixture.organization_id.to_external(),
                            "space_id": fixture.space_id.to_external(),
                        }
                    }),
                )?;
                tasks.push(tokio::spawn(async move {
                    let started = Instant::now();
                    let response = send_async(addr, request).await?;
                    let elapsed = started.elapsed().as_nanos() as u64;
                    if response.status != 200 {
                        return Err(format!(
                            "object check expected 200, received {} body={}",
                            response.status,
                            response_text(&response)
                        )
                        .into());
                    }
                    Ok::<u64, Box<dyn Error + Send + Sync>>(elapsed)
                }));
            }
            for task in tasks {
                latencies.push(task.await??);
            }
            next_index = batch_end;
        }
        let elapsed = start.elapsed();
        let successes = latencies.len();
        ScenarioReport {
            requests: total,
            successes,
            throughput_rps: successes as f64 / elapsed.as_secs_f64(),
            latency_ms: latency_summary(latencies),
        }
    };
    println!("LOAD_BENCH_SCENARIO name=object_check requests={} successes={} throughput_rps={:.2} p50_ms={:.3} p95_ms={:.3} p99_ms={:.3} max_ms={:.3}", object_report.requests, object_report.successes, object_report.throughput_rps, object_report.latency_ms.p50_ms, object_report.latency_ms.p95_ms, object_report.latency_ms.p99_ms, object_report.latency_ms.max_ms);
    scenarios.insert(
        "object_check".to_owned(),
        serde_json::to_value(&object_report)?,
    );

    // PEP Mutating Write (POST /api/v1/organizations)
    let write_report = {
        let fixtures_ref = &fixtures;
        let total = config.requests;
        let concurrency = config.concurrency;
        let run_tag_ref = &run_tag;
        let start = Instant::now();
        let mut latencies = Vec::with_capacity(total);
        let mut next_index = 0usize;
        while next_index < total {
            let batch_end = (next_index + concurrency).min(total);
            let mut tasks = Vec::with_capacity(batch_end - next_index);
            for index in next_index..batch_end {
                let fixture = &fixtures_ref[index % fixtures_ref.len()];
                let request = json_request(
                    "POST",
                    "/api/v1/organizations",
                    Some(&fixture.admin_token),
                    Some(&format!("bench-write-{run_tag_ref}-{index}")),
                    &json!({
                        "slug": format!("bench-write-{run_tag_ref}-{index}"),
                        "name": format!("Load Bench Write Org {index}"),
                    }),
                )?;
                tasks.push(tokio::spawn(async move {
                    let started = Instant::now();
                    let response = send_async(addr, request).await?;
                    let elapsed = started.elapsed().as_nanos() as u64;
                    if response.status != 201 {
                        return Err(format!(
                            "PEP mutating write expected 201, received {} body={}",
                            response.status,
                            response_text(&response)
                        )
                        .into());
                    }
                    let _: Organization = serde_json::from_slice(&response.body)?;
                    Ok::<u64, Box<dyn Error + Send + Sync>>(elapsed)
                }));
            }
            for task in tasks {
                latencies.push(task.await??);
            }
            next_index = batch_end;
        }
        let elapsed = start.elapsed();
        let successes = latencies.len();
        ScenarioReport {
            requests: total,
            successes,
            throughput_rps: successes as f64 / elapsed.as_secs_f64(),
            latency_ms: latency_summary(latencies),
        }
    };
    println!("LOAD_BENCH_SCENARIO name=pep_mutating_write requests={} successes={} throughput_rps={:.2} p50_ms={:.3} p95_ms={:.3} p99_ms={:.3} max_ms={:.3}", write_report.requests, write_report.successes, write_report.throughput_rps, write_report.latency_ms.p50_ms, write_report.latency_ms.p95_ms, write_report.latency_ms.p99_ms, write_report.latency_ms.max_ms);
    scenarios.insert(
        "pep_mutating_write".to_owned(),
        serde_json::to_value(&write_report)?,
    );

    // Denied Audit Under Pool Saturation
    let denied_report =
        {
            let fixtures_ref = &fixtures;
            let total = config.requests;
            let run_tag_ref = &run_tag;
            let mut guards = Vec::with_capacity(MAIN_POOL_MAX_CONNECTIONS as usize);
            for _ in 0..(MAIN_POOL_MAX_CONNECTIONS - 1) {
                guards.push(pools.begin_main_tx().await.map_err(
                    |error| -> Box<dyn Error + Send + Sync> { error.to_string().into() },
                )?);
            }
            let baseline_denies: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.audit_logs \
             WHERE action = 'space.update' AND decision = 'deny' \
               AND tenant_id = ANY($1::uuid[])",
            )
            .bind(
                fixtures_ref
                    .iter()
                    .map(|fixture| fixture.tenant_id.as_uuid())
                    .collect::<Vec<_>>(),
            )
            .fetch_one(&admin_pool)
            .await?;
            let start = Instant::now();
            let mut latencies = Vec::with_capacity(total);
            for index in 0..total {
                let fixture = &fixtures_ref[index % fixtures_ref.len()];
                let request = json_request(
                    "PATCH",
                    &format!("/api/v1/spaces/{}", fixture.space_id.to_external()),
                    Some(&fixture.denied_token),
                    Some(&format!("bench-denied-{run_tag_ref}-{index}")),
                    &json!({"name": format!("Load Bench Denied {index}")}),
                )?;
                let started = Instant::now();
                let response = send_async(addr, request).await?;
                let elapsed = started.elapsed().as_nanos() as u64;
                if response.status != 403 {
                    for guard in guards {
                        let _ = guard.rollback().await;
                    }
                    return Err(format!(
                        "denied audit expected 403, received {} body={}",
                        response.status,
                        response_text(&response)
                    )
                    .into());
                }
                latencies.push(elapsed);
            }
            let elapsed = start.elapsed();
            for guard in guards {
                guard
                    .rollback()
                    .await
                    .map_err(|error| -> Box<dyn Error + Send + Sync> {
                        error.to_string().into()
                    })?;
            }
            let after_denies: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.audit_logs \
             WHERE action = 'space.update' AND decision = 'deny' \
               AND tenant_id = ANY($1::uuid[])",
            )
            .bind(
                fixtures_ref
                    .iter()
                    .map(|fixture| fixture.tenant_id.as_uuid())
                    .collect::<Vec<_>>(),
            )
            .fetch_one(&admin_pool)
            .await?;
            let delta = after_denies - baseline_denies;
            if delta != i64::try_from(total).unwrap_or(i64::MAX) {
                return Err(format!(
                    "denied audit writes mismatch: delta={delta} expected={total}"
                )
                .into());
            }
            let successes = latencies.len();
            ScenarioReport {
                requests: total,
                successes,
                throughput_rps: successes as f64 / elapsed.as_secs_f64(),
                latency_ms: latency_summary(latencies),
            }
        };
    println!("LOAD_BENCH_SCENARIO name=denied_audit_under_pool_saturation requests={} successes={} throughput_rps={:.2} p50_ms={:.3} p95_ms={:.3} p99_ms={:.3} max_ms={:.3}", denied_report.requests, denied_report.successes, denied_report.throughput_rps, denied_report.latency_ms.p50_ms, denied_report.latency_ms.p95_ms, denied_report.latency_ms.p99_ms, denied_report.latency_ms.max_ms);
    scenarios.insert(
        "denied_audit_under_pool_saturation".to_owned(),
        serde_json::to_value(&denied_report)?,
    );

    // Outbox End-to-End Dispatch
    let dispatcher = OutboxDispatcher::new(
        Arc::clone(&pools),
        Arc::new(TracingTransport::new()),
        BackoffPolicy::new(5, 100, 1_000)
            .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?,
        50,
        Duration::from_millis(50),
        Duration::from_secs(3_600),
    )
    .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
    loop {
        let report = dispatcher
            .run_once()
            .await
            .map_err(|error| -> Box<dyn Error + Send + Sync> { error.to_string().into() })?;
        if report.delivered == 0 && report.retried == 0 && report.dead_lettered == 0 {
            break;
        }
    }
    let dispatched_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.outbox_events \
         WHERE event_type = 'resource.created' AND status = 'dispatched' \
           AND tenant_id = ANY($1::uuid[])",
    )
    .bind(
        fixtures
            .iter()
            .map(|fixture| fixture.tenant_id.as_uuid())
            .collect::<Vec<_>>(),
    )
    .fetch_one(&admin_pool)
    .await?;
    let outbox_report = {
        let fixtures_ref = &fixtures;
        let total = config.requests;
        let concurrency = config.concurrency.min(50);
        let run_tag_ref = &run_tag;
        let start = Instant::now();
        let mut latencies = Vec::with_capacity(total);
        let mut next_index = 0usize;
        while next_index < total {
            let batch_end = (next_index + concurrency).min(total);
            let batch_size = batch_end - next_index;
            let mut tasks = Vec::with_capacity(batch_size);
            for index in next_index..batch_end {
                let fixture = &fixtures_ref[index % fixtures_ref.len()];
                let request = json_request(
                    "POST",
                    "/api/v1/resources",
                    Some(&fixture.admin_token),
                    Some(&format!("bench-outbox-{run_tag_ref}-{index}")),
                    &json!({
                        "resource_kind": "document",
                        "resource_scope": "space",
                        "organization_id": fixture.organization_id.to_external(),
                        "space_id": fixture.space_id.to_external(),
                        "display_name": format!("Load Bench Outbox Resource {index}"),
                    }),
                )?;
                tasks.push(tokio::spawn(async move {
                    let started = Instant::now();
                    let response = send_async(addr, request).await?;
                    if response.status != 201 {
                        return Err(format!(
                            "outbox write expected 201, received {} body={}",
                            response.status,
                            response_text(&response)
                        )
                        .into());
                    }
                    let resource: Resource = serde_json::from_slice(&response.body)?;
                    if resource.id.to_external().is_empty() {
                        return Err("outbox write returned an empty resource id".into());
                    }
                    Ok::<Instant, Box<dyn Error + Send + Sync>>(started)
                }));
            }
            let mut starts = Vec::with_capacity(batch_size);
            for task in tasks {
                starts.push(task.await??);
            }
            let mut delivered = 0usize;
            while delivered < batch_size {
                let report = dispatcher.run_once().await.map_err(
                    |error| -> Box<dyn Error + Send + Sync> { error.to_string().into() },
                )?;
                if report.delivered == 0 && report.retried == 0 && report.dead_lettered == 0 {
                    return Err(format!(
                        "outbox dispatcher made no progress with {delivered}/{batch_size} delivered"
                    )
                    .into());
                }
                if report.retried > 0 || report.dead_lettered > 0 {
                    return Err(format!(
                        "outbox dispatcher produced retry/dead-letter during benchmark: retried={} dead_lettered={}",
                        report.retried, report.dead_lettered
                    )
                    .into());
                }
                delivered += report.delivered as usize;
            }
            let dispatch_complete = Instant::now();
            for started in starts {
                latencies.push(dispatch_complete.duration_since(started).as_nanos() as u64);
            }
            next_index = batch_end;
        }
        let elapsed = start.elapsed();
        let successes = latencies.len();
        let dispatched_after: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM core.outbox_events \
             WHERE event_type = 'resource.created' AND status = 'dispatched' \
               AND tenant_id = ANY($1::uuid[])",
        )
        .bind(
            fixtures_ref
                .iter()
                .map(|fixture| fixture.tenant_id.as_uuid())
                .collect::<Vec<_>>(),
        )
        .fetch_one(&admin_pool)
        .await?;
        let delta = dispatched_after - dispatched_before;
        if delta != i64::try_from(total).unwrap_or(i64::MAX) {
            return Err(format!(
                "outbox dispatched delta mismatch: delta={delta} expected={total}"
            )
            .into());
        }
        ScenarioReport {
            requests: total,
            successes,
            throughput_rps: successes as f64 / elapsed.as_secs_f64(),
            latency_ms: latency_summary(latencies),
        }
    };
    println!("LOAD_BENCH_SCENARIO name=outbox_end_to_end_dispatch requests={} successes={} throughput_rps={:.2} p50_ms={:.3} p95_ms={:.3} p99_ms={:.3} max_ms={:.3}", outbox_report.requests, outbox_report.successes, outbox_report.throughput_rps, outbox_report.latency_ms.p50_ms, outbox_report.latency_ms.p95_ms, outbox_report.latency_ms.p99_ms, outbox_report.latency_ms.max_ms);
    scenarios.insert(
        "outbox_end_to_end_dispatch".to_owned(),
        serde_json::to_value(&outbox_report)?,
    );

    let deadlocks_after: i64 = sqlx::query_scalar(
        "SELECT deadlocks FROM pg_stat_database WHERE datname = current_database()",
    )
    .fetch_one(&admin_pool)
    .await?;
    let deadlock_delta = deadlocks_after - deadlocks_before;
    if deadlock_delta != 0 {
        return Err(format!("pg_stat_database.deadlocks increased by {deadlock_delta}").into());
    }

    println!("LOAD_BENCH_EXPLAIN name=list_stage baseline_ms={LIST_STAGE_BASELINE_MS:.3} median_ms={:.3} delta_ms={:.3} ratio={:.3} min_ms={:.3} max_ms={:.3} runs={} index_hit={} seq_scan={}", list_explain.median_ms, list_explain.delta_ms, list_explain.ratio_to_baseline, list_explain.min_ms, list_explain.max_ms, list_explain.runs, list_explain.index_hit, list_explain.seq_scan);
    println!("LOAD_BENCH_EXPLAIN name=object_stage baseline_ms={OBJECT_STAGE_BASELINE_MS:.3} median_ms={:.3} delta_ms={:.3} ratio={:.3} min_ms={:.3} max_ms={:.3} runs={} index_hit={} seq_scan={}", object_explain.median_ms, object_explain.delta_ms, object_explain.ratio_to_baseline, object_explain.min_ms, object_explain.max_ms, object_explain.runs, object_explain.index_hit, object_explain.seq_scan);

    let report = json!({
        "config": {
            "concurrency": config.concurrency,
            "requests": config.requests,
            "tenants": config.tenants,
            "explain_runs": config.explain_runs,
        },
        "scenarios": Value::Object(scenarios),
        "explain_analyze": {
            "list_stage": &list_explain,
            "object_stage": &object_explain,
        },
        "deadlocks": {
            "baseline": deadlocks_before,
            "after": deadlocks_after,
            "delta": deadlock_delta,
        },
    });
    if let Some(path) = &config.json_out {
        persist_report(path, &report)?;
        println!("LOAD_BENCH_JSON_OUT path={}", path.display());
    }
    println!(
        "LOAD_BENCH_OK scenarios=6 concurrency={} requests={} tenants={} deadlock_delta={}",
        config.concurrency, config.requests, config.tenants, deadlock_delta
    );

    let _ = shutdown_tx.send(());
    match server_task.await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return Err(format!("server task failed: {error}").into()),
        Err(error) => return Err(format!("server task join failed: {error}").into()),
    }
    pools.close().await;
    admin_pool.close().await;
    Ok(())
}

fn persist_report(path: &Path, report: &Value) -> BenchResult<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let serialized = serde_json::to_string_pretty(report)?;
    fs::write(path, format!("{serialized}\n"))?;
    Ok(())
}
