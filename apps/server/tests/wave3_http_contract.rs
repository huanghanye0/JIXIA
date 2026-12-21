pub mod support;

use jixia_contracts::{
    AuthSessionResponse, DelegationGrant, ErrorCode, Organization, Problem, Resource, Space,
    SystemTenantCreateResponse,
};
use jixia_kernel::{run_migrations, DbPools};
use jixia_server::{serve_with_shutdown, AppConfig, AppState};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::error::Error;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

type TestResult<T> = Result<T, Box<dyn Error + Send + Sync>>;
static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);
const ADMIN_PASSWORD: &str = "Wave3-Contract-Adm1n-P@ssword";

#[derive(Debug)]
struct HttpResponse {
    status: u16,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl HttpResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).expect("valid JSON response")
    }

    fn parse<T: serde::de::DeserializeOwned>(&self) -> T {
        serde_json::from_slice(&self.body).expect("valid DTO response")
    }

    fn assert_status(&self, expected: u16) {
        assert_eq!(
            self.status,
            expected,
            "unexpected status, body={}",
            self.text()
        );
    }

    fn assert_problem(&self, expected_status: u16, expected_code: ErrorCode) -> Problem {
        assert_eq!(
            self.status,
            expected_status,
            "unexpected problem status, body={}",
            self.text()
        );
        assert_eq!(
            self.header("content-type"),
            Some("application/problem+json")
        );
        let problem: Problem = self.parse();
        assert_eq!(problem.status, expected_status);
        assert_eq!(problem.code, expected_code);
        problem
    }
}

struct ServerHandle {
    addr: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<Result<(), jixia_server::ServerError>>,
}

impl ServerHandle {
    async fn stop(mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        match self.task.await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => panic!("server failed: {error}"),
            Err(error) => panic!("server join failed: {error}"),
        }
    }
}

fn configured() -> bool {
    if std::env::var("MIGRATOR_DATABASE_URL").is_ok() && std::env::var("DATABASE_URL").is_ok() {
        return true;
    }
    println!(
        "SERVER_WAVE3_HTTP_CONTRACT_TEST_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL"
    );
    false
}

async fn start_server() -> TestResult<ServerHandle> {
    let migrator_url = std::env::var("MIGRATOR_DATABASE_URL")?;
    run_migrations(&migrator_url).await?;
    let config = AppConfig::from_env()?;
    let pools =
        Arc::new(DbPools::connect(config.main_database_url(), config.audit_database_url()).await?);
    let auth = config.auth_service().await?;
    let state = AppState::new(pools, auth);
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let task = tokio::spawn(async move {
        serve_with_shutdown(listener, state, async move {
            let _ = shutdown_rx.await;
        })
        .await
    });
    Ok(ServerHandle {
        addr,
        shutdown: Some(shutdown_tx),
        task,
    })
}

fn unique(prefix: &str) -> String {
    let counter = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    format!(
        "{prefix}-{}-{}-{counter}",
        std::process::id(),
        nanos % 1_000_000_000_000
    )
}

fn email(prefix: &str) -> String {
    format!("{prefix}-{}@example.com", unique("account"))
}

fn ascii_key(prefix: &str) -> String {
    unique(prefix).chars().take(128).collect()
}

fn send_sync(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> TestResult<HttpResponse> {
    let mut stream = std::net::TcpStream::connect(addr)?;
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    let mut has_content_type = false;
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("content-type") {
            has_content_type = true;
        }
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(payload) = body {
        if !has_content_type {
            request.push_str("Content-Type: application/json\r\n");
        }
        request.push_str(&format!("Content-Length: {}\r\n", payload.len()));
    }
    request.push_str("\r\n");
    let mut bytes = request.into_bytes();
    if let Some(payload) = body {
        bytes.extend_from_slice(payload);
    }
    stream.write_all(&bytes)?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or("malformed HTTP response")?;
    let head = std::str::from_utf8(&raw[..split])?;
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or("missing HTTP status")?;
    let mut response_headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            response_headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    Ok(HttpResponse {
        status,
        headers: response_headers,
        body: raw[split + 4..].to_vec(),
    })
}

async fn send_async(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
) -> TestResult<HttpResponse> {
    let method = method.to_owned();
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        let borrowed: Vec<(&str, &str)> = headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        send_sync(addr, &method, &path, &borrowed, body.as_deref())
    })
    .await?
}

async fn request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    token: Option<&str>,
    idempotency_key: Option<&str>,
    body: Option<&Value>,
) -> TestResult<HttpResponse> {
    let mut headers: Vec<(String, String)> = Vec::new();
    if let Some(token) = token {
        headers.push(("Authorization".to_owned(), format!("Bearer {token}")));
    }
    if let Some(key) = idempotency_key {
        headers.push(("Idempotency-Key".to_owned(), key.to_owned()));
    }
    let payload = body.map(serde_json::to_vec).transpose()?;
    send_async(addr, method, path, headers, payload).await
}

fn system_token() -> String {
    std::env::var("JIXIA_SYSTEM_TOKEN").expect("JIXIA_SYSTEM_TOKEN is configured")
}

struct TenantSession {
    slug: String,
    admin_email: String,
    admin_id: String,
    tenant_external: String,
    token: String,
}

async fn create_tenant_session(addr: SocketAddr, tag: &str) -> TestResult<TenantSession> {
    let slug = support::unique_slug(&format!("w3-contract-{tag}"));
    let admin_email = email(&format!("w3-contract-{tag}-admin"));
    let body = json!({
        "slug": slug,
        "name": format!("Wave3 Contract {tag} Tenant"),
        "initial_admin": {
            "email": admin_email,
            "display_name": format!("Wave3 Contract {tag} Admin"),
            "password": ADMIN_PASSWORD,
        }
    });
    let created = request(
        addr,
        "POST",
        "/api/v1/system/tenants",
        Some(&system_token()),
        Some(&ascii_key("w3-system-tenant")),
        Some(&body),
    )
    .await?;
    created.assert_status(201);
    let created_dto: SystemTenantCreateResponse = created.parse();
    let admin_id = created_dto
        .initial_admin_principal
        .as_ref()
        .ok_or("missing initial admin")?
        .id
        .to_external();
    let tenant_external = created_dto.tenant.id.to_external();
    let login = request(
        addr,
        "POST",
        "/api/v1/auth/login",
        None,
        None,
        Some(&json!({
            "tenant_slug": slug,
            "email": admin_email,
            "password": ADMIN_PASSWORD,
        })),
    )
    .await?;
    login.assert_status(200);
    let session: AuthSessionResponse = login.parse();
    Ok(TenantSession {
        slug,
        admin_email,
        admin_id,
        tenant_external,
        token: session.access_token,
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave3_http_contract_end_to_end() -> TestResult<()> {
    if !configured() {
        return Ok(());
    }
    let server = start_server().await?;
    let addr = server.addr;
    let outcome = run_contract_checks(addr).await;
    server.stop().await;
    outcome
}

async fn run_contract_checks(addr: SocketAddr) -> TestResult<()> {
    let health = request(addr, "GET", "/healthz", None, None, None).await?;
    health.assert_status(200);
    assert_eq!(health.header("content-type"), Some("application/json"));
    let health_body = health.json();
    assert_eq!(health_body, json!({"status": "ok"}));

    let ready = request(addr, "GET", "/readyz", None, None, None).await?;
    ready.assert_status(200);
    assert_eq!(ready.header("content-type"), Some("application/json"));
    let ready_body = ready.json();
    assert_eq!(ready_body["status"], "ready");
    let server_version_num = ready_body["server_version_num"]
        .as_i64()
        .ok_or("readyz server_version_num must be an integer")?;
    assert!(
        server_version_num >= 190000,
        "readyz must report PostgreSQL 19 or newer, found {server_version_num}"
    );

    let tag = support::unique_slug("tenant");
    let tenant = create_tenant_session(addr, &tag).await?;
    let admin_token = tenant.token.clone();
    let admin_id = tenant.admin_id.clone();
    let admin_email = tenant.admin_email.clone();
    let tenant_external = tenant.tenant_external.clone();

    let login_key = ascii_key("w3-login");
    let login_body = json!({
        "tenant_slug": tenant.slug,
        "email": admin_email,
        "password": ADMIN_PASSWORD,
    });
    let login_invalid_key = request(
        addr,
        "POST",
        "/api/v1/auth/login",
        None,
        Some("bad key"),
        Some(&login_body),
    )
    .await?;
    login_invalid_key.assert_problem(400, ErrorCode::ValidationFailed);

    let blocked_email = email("w3-login-admin");
    let registration = request(
        addr,
        "POST",
        "/api/v1/auth/register",
        None,
        None,
        Some(&json!({
            "tenant_slug": tenant.slug,
            "email": blocked_email,
            "password": ADMIN_PASSWORD,
            "display_name": "Disabled Registration",
        })),
    )
    .await?;
    registration.assert_problem(403, ErrorCode::Forbidden);

    let mut unknown_login = login_body.clone();
    unknown_login["unknown"] = json!(true);
    let unknown_field = request(
        addr,
        "POST",
        "/api/v1/auth/login",
        None,
        None,
        Some(&unknown_login),
    )
    .await?;
    let unknown_problem = unknown_field.assert_problem(400, ErrorCode::ValidationFailed);
    assert_eq!(unknown_problem.detail.as_deref(), Some("invalid request"));

    let unauth = request(addr, "GET", "/api/v1/auth/me", None, None, None).await?;
    let unauth_problem = unauth.assert_problem(401, ErrorCode::Unauthenticated);
    assert_eq!(
        unauth_problem.detail.as_deref(),
        Some("invalid credentials")
    );

    let mut wrong_password_body = login_body.clone();
    wrong_password_body["password"] = json!("Wrong-Password-123!");
    let wrong_password = request(
        addr,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(&login_key),
        Some(&wrong_password_body),
    )
    .await?;
    wrong_password.assert_problem(401, ErrorCode::Unauthenticated);

    let login_first = request(
        addr,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(&login_key),
        Some(&login_body),
    )
    .await?;
    login_first.assert_status(200);
    assert_eq!(login_first.header("content-type"), Some("application/json"));
    let first_session: AuthSessionResponse = login_first.parse();
    let login_second = request(
        addr,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(&login_key),
        Some(&login_body),
    )
    .await?;
    login_second.assert_status(200);
    let second_session: AuthSessionResponse = login_second.parse();
    assert_ne!(
        first_session.access_token, second_session.access_token,
        "login must issue a fresh session token instead of replaying a cached response"
    );

    let persisted_key = ascii_key("w3-persisted-org");
    let persisted_body = json!({
        "slug": unique("w3-persisted-org"),
        "name": "Wave3 Persisted Organization",
    });
    let created_org = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(&admin_token),
        Some(&persisted_key),
        Some(&persisted_body),
    )
    .await?;
    created_org.assert_status(201);
    let created_org_dto: Organization = created_org.parse();
    let replay_org = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(&admin_token),
        Some(&persisted_key),
        Some(&persisted_body),
    )
    .await?;
    replay_org.assert_status(201);
    assert_eq!(replay_org.parse::<Organization>().id, created_org_dto.id);
    let mut conflicting_org = persisted_body.clone();
    conflicting_org["name"] = json!("Wave3 Conflicting Organization");
    let org_conflict = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(&admin_token),
        Some(&persisted_key),
        Some(&conflicting_org),
    )
    .await?;
    org_conflict.assert_problem(409, ErrorCode::IdempotencyKeyConflict);

    let duplicate_org = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(&admin_token),
        Some(&ascii_key("w3-duplicate-org")),
        Some(&persisted_body),
    )
    .await?;
    let duplicate_problem = duplicate_org.assert_problem(409, ErrorCode::Conflict);
    assert_eq!(
        duplicate_problem.detail.as_deref(),
        Some("resource already exists")
    );

    let missing_resource = request(
        addr,
        "GET",
        "/api/v1/resources/res_01900000-0000-7000-8000-000000000999",
        Some(&admin_token),
        None,
        None,
    )
    .await?;
    missing_resource.assert_problem(404, ErrorCode::NotFound);

    let org_create_key = ascii_key("w3-org");
    let org = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(&admin_token),
        Some(&org_create_key),
        Some(&json!({
            "slug": unique("w3-contract-org"),
            "name": "Wave3 Contract Organization",
        })),
    )
    .await?;
    org.assert_status(201);
    let org_dto: Organization = org.parse();
    let org_external = org_dto.id.to_external();

    let target_email = email("w3-target");
    let target = request(
        addr,
        "POST",
        "/api/v1/principals",
        Some(&admin_token),
        Some(&ascii_key("w3-target")),
        Some(&json!({
            "kind": "human",
            "email": target_email,
            "display_name": "Wave3 Target Principal",
        })),
    )
    .await?;
    target.assert_status(201);
    let target_id = target.json()["id"]
        .as_str()
        .ok_or("missing target principal id")?
        .to_owned();

    let authz_body = json!({
        "principal_id": target_id,
        "capability_id": "resource.registry.read",
        "scope": {
            "kind": "organization",
            "tenant_id": tenant_external,
            "organization_id": org_external,
        },
    });
    let authz_invalid_key = request(
        addr,
        "POST",
        "/api/v1/authz/check",
        Some(&admin_token),
        Some("bad key"),
        Some(&authz_body),
    )
    .await?;
    authz_invalid_key.assert_problem(400, ErrorCode::ValidationFailed);

    let mut authz_unknown = authz_body.clone();
    authz_unknown["unknown"] = json!(true);
    let authz_unknown_response = request(
        addr,
        "POST",
        "/api/v1/authz/check",
        Some(&admin_token),
        None,
        Some(&authz_unknown),
    )
    .await?;
    authz_unknown_response.assert_problem(400, ErrorCode::ValidationFailed);

    let grant = request(
        addr,
        "POST",
        "/api/v1/delegation-grants",
        Some(&admin_token),
        Some(&ascii_key("w3-grant")),
        Some(&json!({
            "delegator_principal_id": admin_id,
            "delegate_principal_id": target_id,
            "capabilities": ["resource.registry.read"],
            "max_depth": 1,
            "expires_at": "2035-01-01T00:00:00Z",
        })),
    )
    .await?;
    grant.assert_status(201);
    let grant_dto: DelegationGrant = grant.parse();
    let grant_external = grant_dto.id.to_external();

    let authz_key = ascii_key("w3-authz");
    let authz_allow = request(
        addr,
        "POST",
        "/api/v1/authz/check",
        Some(&admin_token),
        Some(&authz_key),
        Some(&authz_body),
    )
    .await?;
    authz_allow.assert_status(200);
    assert_eq!(authz_allow.header("content-type"), Some("application/json"));
    assert_eq!(authz_allow.json()["decision"], "allow");

    let revoke = request(
        addr,
        "POST",
        &format!("/api/v1/delegation-grants/{grant_external}/revoke"),
        Some(&admin_token),
        Some(&ascii_key("w3-revoke")),
        None,
    )
    .await?;
    revoke.assert_status(200);

    let authz_deny = request(
        addr,
        "POST",
        "/api/v1/authz/check",
        Some(&admin_token),
        Some(&authz_key),
        Some(&authz_body),
    )
    .await?;
    authz_deny.assert_status(200);
    assert_eq!(authz_deny.json()["decision"], "deny");

    let space = request(
        addr,
        "POST",
        "/api/v1/spaces",
        Some(&admin_token),
        Some(&ascii_key("w3-space")),
        Some(&json!({
            "organization_id": org_external,
            "slug": unique("w3-contract-space"),
            "name": "Wave3 Contract Space",
            "visibility": "private",
        })),
    )
    .await?;
    space.assert_status(201);
    let space_dto: Space = space.parse();
    let space_external = space_dto.id.to_external();

    let config_update = request(
        addr,
        "PUT",
        &format!("/api/v1/spaces/{space_external}/configuration"),
        Some(&admin_token),
        Some(&ascii_key("w3-config")),
        Some(&json!({
            "version": 1,
            "require_approval_for_high_risk": false,
            "allow_agent_autonomy": true,
        })),
    )
    .await?;
    config_update.assert_status(200);
    let stale_config = request(
        addr,
        "PUT",
        &format!("/api/v1/spaces/{space_external}/configuration"),
        Some(&admin_token),
        Some(&ascii_key("w3-config-stale")),
        Some(&json!({
            "version": 1,
            "require_approval_for_high_risk": true,
            "allow_agent_autonomy": false,
        })),
    )
    .await?;
    stale_config.assert_problem(412, ErrorCode::PreconditionFailed);

    let resource = request(
        addr,
        "POST",
        "/api/v1/resources",
        Some(&admin_token),
        Some(&ascii_key("w3-resource")),
        Some(&json!({
            "resource_kind": "document",
            "resource_scope": "space",
            "organization_id": org_external,
            "space_id": space_external,
            "display_name": "Wave3 Contract Resource",
        })),
    )
    .await?;
    resource.assert_status(201);
    let resource_dto: Resource = resource.parse();
    let resource_external = resource_dto.id.to_external();

    let resolve_body = json!({
        "resource_id": resource_external,
        "scope": {
            "kind": "space",
            "tenant_id": tenant_external,
            "organization_id": org_external,
            "space_id": space_external,
        },
    });
    let resolve_invalid_key = request(
        addr,
        "POST",
        "/api/v1/resources/resolve",
        Some(&admin_token),
        Some("bad key"),
        Some(&resolve_body),
    )
    .await?;
    resolve_invalid_key.assert_problem(400, ErrorCode::ValidationFailed);

    let resolve_key = ascii_key("w3-resolve");
    let resolved = request(
        addr,
        "POST",
        "/api/v1/resources/resolve",
        Some(&admin_token),
        Some(&resolve_key),
        Some(&resolve_body),
    )
    .await?;
    resolved.assert_status(200);
    assert_eq!(resolved.parse::<Resource>().id, resource_dto.id);

    let delete_space = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_external}/transitions"),
        Some(&admin_token),
        Some(&ascii_key("w3-space-delete")),
        Some(&json!({"to_status": "deleted"})),
    )
    .await?;
    delete_space.assert_status(200);

    let resolve_after_delete = request(
        addr,
        "POST",
        "/api/v1/resources/resolve",
        Some(&admin_token),
        Some(&resolve_key),
        Some(&resolve_body),
    )
    .await?;
    resolve_after_delete.assert_problem(404, ErrorCode::NotFound);

    let revive_deleted_space = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_external}/transitions"),
        Some(&admin_token),
        Some(&ascii_key("w3-space-revive")),
        Some(&json!({"to_status": "active"})),
    )
    .await?;
    revive_deleted_space.assert_problem(409, ErrorCode::InvalidStateTransition);

    Ok(())
}
