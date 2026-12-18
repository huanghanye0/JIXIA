use jixia_contracts::{
    AuthSessionResponse, ErrorCode, Principal, Problem, SystemTenantCreateResponse, Tenant,
    TenantId,
};
use jixia_kernel::{run_migrations, DbPools};
use jixia_server::{serve_with_shutdown, AppConfig, AppState};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::error::Error;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Barrier, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;
static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);
static FIXTURE_LOCK: Mutex<()> = Mutex::new(());
const ADMIN_PASSWORD: &str = "Wave0-Admin-P@ssword";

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

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).expect("valid JSON response")
    }

    fn problem(&self) -> Problem {
        serde_json::from_slice(&self.body).expect("valid Problem response")
    }

    fn assert_problem(&self, expected_status: u16, code: ErrorCode) -> Problem {
        assert_eq!(self.status, expected_status);
        assert_eq!(
            self.header("content-type"),
            Some("application/problem+json")
        );
        let problem = self.problem();
        assert_eq!(problem.status, expected_status);
        assert_eq!(problem.code, code);
        assert_eq!(problem.problem_type, "about:blank");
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
    println!("SERVER_WAVE0_TEST_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL");
    false
}

async fn start_server() -> TestResult2<ServerHandle> {
    let migrator_url = std::env::var("MIGRATOR_DATABASE_URL")?;
    run_migrations(&migrator_url).await?;
    let config = AppConfig::from_env()?;
    let pools = std::sync::Arc::new(
        DbPools::connect(config.main_database_url(), config.audit_database_url()).await?,
    );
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

type TestResult2<T> = Result<T, Box<dyn Error + Send + Sync>>;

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

fn ascii_key(prefix: &str) -> String {
    unique(prefix).chars().take(128).collect()
}

fn email(prefix: &str) -> String {
    format!("{prefix}-{}@example.com", unique("account"))
}

fn send(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> Result<HttpResponse, String> {
    let mut stream = std::net::TcpStream::connect(addr).map_err(|error| error.to_string())?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(30)))
        .map_err(|error| error.to_string())?;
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
    stream
        .write_all(&bytes)
        .map_err(|error| error.to_string())?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|error| error.to_string())?;
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response".to_owned())?;
    let head = std::str::from_utf8(&raw[..split]).map_err(|error| error.to_string())?;
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or_else(|| "missing HTTP status".to_owned())?;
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
) -> TestResult2<HttpResponse> {
    let method = method.to_owned();
    let path = path.to_owned();
    let response = tokio::task::spawn_blocking(move || {
        let borrowed: Vec<(&str, &str)> = headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        send(addr, &method, &path, &borrowed, body.as_deref())
            .map_err(|error| -> Box<dyn Error + Send + Sync> { error.into() })
    })
    .await??;
    Ok(response)
}

async fn request_json(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&Value>,
) -> TestResult2<HttpResponse> {
    let headers: Vec<(String, String)> = headers
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let body = body.map(serde_json::to_vec).transpose()?;
    send_async(addr, method, path, headers, body).await
}

fn fixture(arguments: &[&str]) -> TestResult2<()> {
    let _guard = match FIXTURE_LOCK.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let output = Command::new("cargo")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .args([
            "run",
            "--quiet",
            "-p",
            "jixia-kernel",
            "--example",
            "wave0_fixture",
            "--",
        ])
        .args(arguments)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "wave0_fixture failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(())
}

fn system_auth() -> String {
    format!(
        "Bearer {}",
        std::env::var("JIXIA_SYSTEM_TOKEN").expect("JIXIA_SYSTEM_TOKEN is configured")
    )
}

fn tenant_auth(token: &str) -> String {
    format!("Bearer {token}")
}

fn create_tenant_body(slug: &str, name: &str, admin: Option<(&str, &str)>) -> Value {
    let mut body = json!({"slug": slug, "name": name});
    if let Some((email, display_name)) = admin {
        body["initial_admin"] = json!({
            "email": email,
            "display_name": display_name,
            "password": ADMIN_PASSWORD,
        });
    }
    body
}

async fn create_tenant(
    addr: SocketAddr,
    slug: &str,
    name: &str,
    admin: Option<(&str, &str)>,
    idempotency: Option<&str>,
) -> TestResult2<HttpResponse> {
    let auth = system_auth();
    let mut headers = vec![("Authorization", auth.as_str())];
    if let Some(key) = idempotency {
        headers.push(("Idempotency-Key", key));
    }
    request_json(
        addr,
        "POST",
        "/api/v1/system/tenants",
        &headers,
        Some(&create_tenant_body(slug, name, admin)),
    )
    .await
}

async fn login(
    addr: SocketAddr,
    slug: &str,
    email: &str,
    password: &str,
    extra_headers: &[(&str, &str)],
) -> TestResult2<HttpResponse> {
    let body = json!({"tenant_slug": slug, "email": email, "password": password});
    request_json(
        addr,
        "POST",
        "/api/v1/auth/login",
        extra_headers,
        Some(&body),
    )
    .await
}

async fn register(
    addr: SocketAddr,
    slug: &str,
    email: &str,
    display_name: &str,
    extra_headers: &[(&str, &str)],
) -> TestResult2<HttpResponse> {
    let body = json!({
        "tenant_slug": slug,
        "email": email,
        "password": ADMIN_PASSWORD,
        "display_name": display_name,
    });
    request_json(
        addr,
        "POST",
        "/api/v1/auth/register",
        extra_headers,
        Some(&body),
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave0_http_end_to_end_security_matrix() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_http_matrix(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave0 HTTP matrix failed: {error}");
    }
}

async fn run_http_matrix(addr: SocketAddr) -> TestResult {
    let health = request_json(addr, "GET", "/healthz", &[], None).await?;
    assert_eq!(health.status, 200);
    assert_eq!(health.json()["status"], "ok");
    let ready = request_json(addr, "GET", "/readyz", &[], None).await?;
    assert_eq!(ready.status, 200);
    assert_eq!(ready.json()["status"], "ready");

    let tenant_slug = unique("tenant-a");
    let disabled_slug = unique("tenant-disabled");
    let admin_email = email("admin");
    let display_email = format!("  {}  ", admin_email.to_uppercase());
    let create_key = ascii_key("idem-create");
    let create_body = create_tenant_body(
        &tenant_slug,
        "Wave Zero Tenant A",
        Some((&admin_email, "Tenant Admin")),
    );
    let auth = system_auth();
    let headers = vec![
        ("Authorization", auth.as_str()),
        ("Idempotency-Key", create_key.as_str()),
    ];
    let created = request_json(
        addr,
        "POST",
        "/api/v1/system/tenants",
        &headers,
        Some(&create_body),
    )
    .await?;
    assert_eq!(created.status, 201);
    let created_dto: SystemTenantCreateResponse = serde_json::from_slice(&created.body)?;
    let tenant_id = created_dto.tenant.id;
    let admin_principal = created_dto
        .initial_admin_principal
        .as_ref()
        .expect("initial admin principal")
        .clone();
    assert!(created_dto.personal_organization.is_some());
    assert_eq!(admin_principal.email.as_deref(), Some(admin_email.as_str()));
    let created_value = created.json();
    assert!(created_value["personal_organization"].is_object());
    assert!(created_value["initial_admin_principal"].is_object());

    let replay = request_json(
        addr,
        "POST",
        "/api/v1/system/tenants",
        &headers,
        Some(&create_body),
    )
    .await?;
    assert_eq!(replay.status, 201);
    assert_eq!(replay.json(), created_value);
    let mut conflict_body = create_body.clone();
    conflict_body["name"] = json!("Different Name");
    let conflict = request_json(
        addr,
        "POST",
        "/api/v1/system/tenants",
        &headers,
        Some(&conflict_body),
    )
    .await?;
    conflict.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    let invalid_key = request_json(
        addr,
        "POST",
        "/api/v1/system/tenants",
        &[
            ("Authorization", auth.as_str()),
            ("Idempotency-Key", "invalid key"),
        ],
        Some(&create_tenant_body(
            &unique("tenant-invalid-key"),
            "Invalid Key Tenant",
            None,
        )),
    )
    .await?;
    invalid_key.assert_problem(400, ErrorCode::ValidationFailed);

    let disabled_key = ascii_key("idem-disabled");
    let disabled_created = create_tenant(
        addr,
        &disabled_slug,
        "Disabled Registration Tenant",
        None,
        Some(&disabled_key),
    )
    .await?;
    assert_eq!(disabled_created.status, 201);
    let disabled_dto: SystemTenantCreateResponse = serde_json::from_slice(&disabled_created.body)?;
    let disabled_value = disabled_created.json();
    assert!(disabled_value
        .get("personal_organization")
        .is_some_and(Value::is_null));
    assert!(disabled_value
        .get("initial_admin_principal")
        .is_some_and(Value::is_null));
    let disabled_tenant_id = disabled_dto.tenant.id;
    assert!(disabled_dto.personal_organization.is_none());
    assert!(disabled_dto.initial_admin_principal.is_none());

    let fetched = request_json(
        addr,
        "GET",
        &format!(
            "/api/v1/system/tenants/{}",
            disabled_tenant_id.to_external()
        ),
        &[("Authorization", &system_auth())],
        None,
    )
    .await?;
    assert_eq!(fetched.status, 200);
    let fetched_tenant: Tenant = serde_json::from_slice(&fetched.body)?;
    assert_eq!(fetched_tenant.id, disabled_tenant_id);
    assert_eq!(fetched_tenant.slug.as_str(), disabled_slug);

    let wrong_system_token = request_json(
        addr,
        "GET",
        &format!(
            "/api/v1/system/tenants/{}",
            disabled_tenant_id.to_external()
        ),
        &[("Authorization", "Bearer wrong_system_token_0123456789")],
        None,
    )
    .await?;
    wrong_system_token.assert_problem(401, ErrorCode::Unauthenticated);
    let invalid_path = request_json(
        addr,
        "GET",
        "/api/v1/system/tenants/not-a-tenant",
        &[("Authorization", &system_auth())],
        None,
    )
    .await?;
    invalid_path.assert_problem(400, ErrorCode::ValidationFailed);
    let missing_path = request_json(
        addr,
        "GET",
        &format!(
            "/api/v1/system/tenants/{}",
            TenantId::new_v7().to_external()
        ),
        &[("Authorization", &system_auth())],
        None,
    )
    .await?;
    missing_path.assert_problem(404, ErrorCode::NotFound);

    let disallowed_register =
        register(addr, &disabled_slug, &email("blocked"), "Blocked User", &[]).await?;
    let disallowed_problem = disallowed_register.assert_problem(403, ErrorCode::Forbidden);
    assert_eq!(
        disallowed_problem.detail.as_deref(),
        Some("self registration is not allowed")
    );
    let unknown_register = register(
        addr,
        &unique("unknown-tenant"),
        &email("blocked"),
        "Blocked User",
        &[],
    )
    .await?;
    assert_eq!(unknown_register.status, 403);
    assert_eq!(unknown_register.body, disallowed_register.body);

    fixture(&["enable-registration", &tenant_slug])?;

    let active_email = email("active");
    let register_key = ascii_key("idem-register");
    let disabled_external = disabled_tenant_id.to_external();
    let forged_headers = [("X-Tenant-Id", disabled_external.as_str())];
    let mut register_headers = forged_headers.to_vec();
    register_headers.push(("Idempotency-Key", register_key.as_str()));
    let registered = register(
        addr,
        &tenant_slug,
        &active_email,
        "Active Member",
        &register_headers,
    )
    .await?;
    assert_eq!(registered.status, 201);
    let registered_dto: AuthSessionResponse = serde_json::from_slice(&registered.body)?;
    assert_eq!(registered_dto.principal.tenant_id, tenant_id);
    let personal_org = registered_dto
        .personal_organization
        .as_ref()
        .expect("personal organization");
    assert_eq!(
        personal_org.owner_principal_id,
        Some(registered_dto.principal.id)
    );
    assert_eq!(registered_dto.access_token.len(), 80);
    assert!(registered_dto.access_token.starts_with("jxk_"));
    assert!(!format!("{registered_dto:?}").contains(&registered_dto.access_token));
    assert!(registered.json().get("personal_organization").is_some());

    let register_replay = register(
        addr,
        &tenant_slug,
        &active_email,
        "Active Member",
        &register_headers,
    )
    .await?;
    assert_eq!(register_replay.status, 201);
    let replay_dto: AuthSessionResponse = serde_json::from_slice(&register_replay.body)?;
    assert_eq!(replay_dto.principal.id, registered_dto.principal.id);
    assert_eq!(
        replay_dto.personal_organization.as_ref().map(|org| org.id),
        Some(personal_org.id)
    );
    assert_ne!(replay_dto.access_token, registered_dto.access_token);
    let changed_body = json!({
        "tenant_slug": tenant_slug,
        "email": active_email,
        "password": ADMIN_PASSWORD,
        "display_name": "Changed Name",
    });
    let register_conflict = request_json(
        addr,
        "POST",
        "/api/v1/auth/register",
        &[("Idempotency-Key", &register_key)],
        Some(&changed_body),
    )
    .await?;
    register_conflict.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    let register_invalid_key = request_json(
        addr,
        "POST",
        "/api/v1/auth/register",
        &[("Idempotency-Key", "invalid key")],
        Some(&json!({
            "tenant_slug": tenant_slug,
            "email": email("invalid-key"),
            "password": ADMIN_PASSWORD,
            "display_name": "Invalid Key",
        })),
    )
    .await?;
    register_invalid_key.assert_problem(400, ErrorCode::ValidationFailed);
    let duplicate = register(
        addr,
        &tenant_slug,
        &active_email,
        "Duplicate Member",
        &[("Idempotency-Key", &ascii_key("idem-duplicate"))],
    )
    .await?;
    duplicate.assert_problem(409, ErrorCode::Conflict);
    let suspended_email = email("suspended");
    let suspended_registered = register(
        addr,
        &tenant_slug,
        &suspended_email,
        "Suspended Member",
        &[],
    )
    .await?;
    assert_eq!(suspended_registered.status, 201);
    let suspended_dto: AuthSessionResponse = serde_json::from_slice(&suspended_registered.body)?;
    let suspended_token = suspended_dto.access_token;
    let revoked_email = email("revoked");
    let revoked_registered =
        register(addr, &tenant_slug, &revoked_email, "Revoked Member", &[]).await?;
    assert_eq!(revoked_registered.status, 201);
    let expired_email = email("expired");
    let expired_registered =
        register(addr, &tenant_slug, &expired_email, "Expired Member", &[]).await?;
    assert_eq!(expired_registered.status, 201);
    let tenant_external = tenant_id.to_external();
    fixture(&[
        "set-principal-status",
        &tenant_external,
        &suspended_email,
        "suspended",
    ])?;
    fixture(&[
        "set-principal-status",
        &tenant_external,
        &revoked_email,
        "revoked",
    ])?;
    fixture(&["expire-credential", &tenant_external, &expired_email])?;
    let suspended_me = request_json(
        addr,
        "GET",
        "/api/v1/auth/me",
        &[("Authorization", &tenant_auth(&suspended_token))],
        None,
    )
    .await?;
    suspended_me.assert_problem(401, ErrorCode::Unauthenticated);

    let mut login_headers = vec![("X-Tenant-Id", disabled_external.as_str())];
    let login_key = ascii_key("login-key");
    login_headers.push(("Idempotency-Key", &login_key));
    let logged_in = login(
        addr,
        &tenant_slug,
        &display_email,
        ADMIN_PASSWORD,
        &login_headers,
    )
    .await?;
    assert_eq!(logged_in.status, 200);
    assert_eq!(logged_in.header("content-type"), Some("application/json"));
    let logged_in_value = logged_in.json();
    assert!(logged_in_value.get("personal_organization").is_none());
    let login_dto: AuthSessionResponse = serde_json::from_slice(&logged_in.body)?;
    assert_eq!(login_dto.principal.id, admin_principal.id);
    assert_eq!(login_dto.principal.tenant_id, tenant_id);
    assert!(login_dto.personal_organization.is_none());
    let login_invalid_key = login(
        addr,
        &tenant_slug,
        &admin_email,
        ADMIN_PASSWORD,
        &[("Idempotency-Key", "bad key")],
    )
    .await?;
    login_invalid_key.assert_problem(400, ErrorCode::ValidationFailed);
    let unknown_email = email("unknown-login");
    let wrong_password = login(addr, &tenant_slug, &admin_email, "wrong-password", &[]).await?;
    let unknown_tenant = login(
        addr,
        &unique("unknown-login-tenant"),
        &admin_email,
        ADMIN_PASSWORD,
        &[],
    )
    .await?;
    let nonexistent_email = login(addr, &tenant_slug, &unknown_email, ADMIN_PASSWORD, &[]).await?;
    let suspended_login = login(addr, &tenant_slug, &suspended_email, ADMIN_PASSWORD, &[]).await?;
    let revoked_login = login(addr, &tenant_slug, &revoked_email, ADMIN_PASSWORD, &[]).await?;
    let expired_login = login(addr, &tenant_slug, &expired_email, ADMIN_PASSWORD, &[]).await?;
    let baseline = unknown_tenant.assert_problem(401, ErrorCode::Unauthenticated);
    assert_eq!(baseline.title, "Unauthenticated");
    assert_eq!(baseline.detail.as_deref(), Some("invalid credentials"));
    let baseline_body = unknown_tenant.body.clone();
    for response in [
        &wrong_password,
        &nonexistent_email,
        &suspended_login,
        &revoked_login,
        &expired_login,
    ] {
        response.assert_problem(401, ErrorCode::Unauthenticated);
        assert_eq!(response.body, baseline_body);
    }

    let other_tenant =
        create_tenant(addr, &unique("tenant-other"), "Other Tenant", None, None).await?;
    assert_eq!(other_tenant.status, 201);
    let other_dto: SystemTenantCreateResponse = serde_json::from_slice(&other_tenant.body)?;
    let other_id = other_dto.tenant.id.to_external();

    let me = request_json(
        addr,
        "GET",
        "/api/v1/auth/me",
        &[
            ("Authorization", &tenant_auth(&login_dto.access_token)),
            ("X-Tenant-Id", other_id.as_str()),
        ],
        None,
    )
    .await?;
    assert_eq!(me.status, 200);
    let me_principal: Principal = serde_json::from_slice(&me.body)?;
    assert_eq!(me_principal.id, admin_principal.id);
    assert_eq!(me_principal.tenant_id, tenant_id);

    let no_auth = request_json(addr, "GET", "/api/v1/auth/me", &[], None).await?;
    no_auth.assert_problem(401, ErrorCode::Unauthenticated);
    let system_as_tenant = request_json(
        addr,
        "GET",
        "/api/v1/auth/me",
        &[("Authorization", &system_auth())],
        None,
    )
    .await?;
    system_as_tenant.assert_problem(401, ErrorCode::Unauthenticated);
    let system_logout = request_json(
        addr,
        "POST",
        "/api/v1/auth/logout",
        &[("Authorization", &system_auth())],
        None,
    )
    .await?;
    system_logout.assert_problem(401, ErrorCode::Unauthenticated);
    let junk = request_json(
        addr,
        "GET",
        "/api/v1/auth/me",
        &[("Authorization", "Bearer not-a-token")],
        None,
    )
    .await?;
    junk.assert_problem(401, ErrorCode::Unauthenticated);

    let tenant_on_system_get = request_json(
        addr,
        "GET",
        &format!("/api/v1/system/tenants/{tenant_external}"),
        &[("Authorization", &tenant_auth(&login_dto.access_token))],
        None,
    )
    .await?;
    tenant_on_system_get.assert_problem(401, ErrorCode::Unauthenticated);
    let tenant_on_system_create = request_json(
        addr,
        "POST",
        "/api/v1/system/tenants",
        &[("Authorization", &tenant_auth(&login_dto.access_token))],
        Some(&create_tenant_body(
            &unique("tenant-tenant-token"),
            "Tenant Token Tenant",
            None,
        )),
    )
    .await?;
    tenant_on_system_create.assert_problem(401, ErrorCode::Unauthenticated);
    let tenant_on_system_bootstrap = request_json(
        addr,
        "POST",
        &format!("/api/v1/system/tenants/{other_id}/bootstrap-admin"),
        &[("Authorization", &tenant_auth(&login_dto.access_token))],
        Some(&json!({
            "email": email("blocked-bootstrap"),
            "display_name": "Blocked",
            "password": ADMIN_PASSWORD,
        })),
    )
    .await?;
    tenant_on_system_bootstrap.assert_problem(401, ErrorCode::Unauthenticated);

    let invalid_logout = request_json(
        addr,
        "POST",
        "/api/v1/auth/logout",
        &[
            ("Authorization", &tenant_auth(&login_dto.access_token)),
            ("Idempotency-Key", "bad key"),
        ],
        None,
    )
    .await?;
    invalid_logout.assert_problem(400, ErrorCode::ValidationFailed);
    let me_still_active = request_json(
        addr,
        "GET",
        "/api/v1/auth/me",
        &[("Authorization", &tenant_auth(&login_dto.access_token))],
        None,
    )
    .await?;
    assert_eq!(me_still_active.status, 200);
    let logout_key = ascii_key("idem-logout");
    let logged_out = request_json(
        addr,
        "POST",
        "/api/v1/auth/logout",
        &[
            ("Authorization", &tenant_auth(&login_dto.access_token)),
            ("Idempotency-Key", &logout_key),
            ("X-Tenant-Id", other_id.as_str()),
        ],
        None,
    )
    .await?;
    assert_eq!(logged_out.status, 204);
    assert!(logged_out.body.is_empty());
    let me_after_logout = request_json(
        addr,
        "GET",
        "/api/v1/auth/me",
        &[("Authorization", &tenant_auth(&login_dto.access_token))],
        None,
    )
    .await?;
    me_after_logout.assert_problem(401, ErrorCode::Unauthenticated);
    let logout_again = request_json(
        addr,
        "POST",
        "/api/v1/auth/logout",
        &[("Authorization", &tenant_auth(&login_dto.access_token))],
        None,
    )
    .await?;
    logout_again.assert_problem(401, ErrorCode::Unauthenticated);

    fixture(&["set-tenant-status", &tenant_external, "suspended"])?;
    let suspended_tenant_login =
        login(addr, &tenant_slug, &admin_email, ADMIN_PASSWORD, &[]).await?;
    suspended_tenant_login.assert_problem(401, ErrorCode::Unauthenticated);
    assert_eq!(suspended_tenant_login.body, baseline_body);
    let me_of_suspended_tenant = request_json(
        addr,
        "GET",
        "/api/v1/auth/me",
        &[("Authorization", &tenant_auth(&registered_dto.access_token))],
        None,
    )
    .await?;
    me_of_suspended_tenant.assert_problem(401, ErrorCode::Unauthenticated);

    let auth = system_auth();
    let other_external = other_id.clone();
    let unknown_field_cases: Vec<(String, Value)> = vec![
        (
            "/api/v1/auth/login".to_owned(),
            json!({"tenant_slug": tenant_slug, "email": admin_email, "password": ADMIN_PASSWORD, "unknown": true}),
        ),
        (
            "/api/v1/auth/register".to_owned(),
            json!({"tenant_slug": tenant_slug, "email": email("unknown-field"), "password": ADMIN_PASSWORD, "display_name": "Unknown Field", "unknown": true}),
        ),
        (
            "/api/v1/system/tenants".to_owned(),
            json!({"slug": unique("tenant-unknown-field"), "name": "Unknown Field", "unknown": true}),
        ),
        (
            "/api/v1/system/tenants".to_owned(),
            json!({"slug": unique("tenant-admin-unknown"), "name": "Unknown Field", "initial_admin": {"email": email("admin-unknown"), "display_name": "Admin", "password": ADMIN_PASSWORD, "unknown": true}}),
        ),
        (
            "/api/v1/system/tenants".to_owned(),
            json!({"slug": unique("tenant-null-admin"), "name": "Null Admin", "initial_admin": null}),
        ),
        (
            format!("/api/v1/system/tenants/{other_external}/bootstrap-admin"),
            json!({"email": email("bootstrap-unknown"), "display_name": "Admin", "password": ADMIN_PASSWORD, "unknown": true}),
        ),
    ];
    for (path, body) in &unknown_field_cases {
        let header_refs: &[(&str, &str)] = if path.starts_with("/api/v1/system/") {
            &[("Authorization", auth.as_str())]
        } else {
            &[]
        };
        let response = request_json(addr, "POST", path, header_refs, Some(body)).await?;
        response.assert_problem(400, ErrorCode::ValidationFailed);
    }

    let malformed = send_async(
        addr,
        "POST",
        "/api/v1/auth/login",
        vec![("Content-Type".to_owned(), "application/json".to_owned())],
        Some(b"{not-json".to_vec()),
    )
    .await?;
    malformed.assert_problem(400, ErrorCode::ValidationFailed);
    let bad_password = login(addr, &tenant_slug, &admin_email, &"p".repeat(1025), &[]).await?;
    bad_password.assert_problem(400, ErrorCode::ValidationFailed);
    let bad_email = login(addr, &tenant_slug, "not-an-email", ADMIN_PASSWORD, &[]).await?;
    bad_email.assert_problem(400, ErrorCode::ValidationFailed);
    let bad_name = register(addr, &disabled_slug, &email("bad-name"), "   ", &[]).await?;
    bad_name.assert_problem(400, ErrorCode::ValidationFailed);

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bootstrap_admin_concurrency_and_idempotency_http() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_bootstrap_concurrency(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave0 bootstrap concurrency failed: {error}");
    }
}

async fn run_bootstrap_concurrency(addr: SocketAddr) -> TestResult {
    let race_slug = unique("tenant-race");
    let race = create_tenant(addr, &race_slug, "Race Tenant", None, None).await?;
    assert_eq!(race.status, 201);
    let race_dto: SystemTenantCreateResponse = serde_json::from_slice(&race.body)?;
    let race_tenant_id = race_dto.tenant.id;
    let path = format!(
        "/api/v1/system/tenants/{}/bootstrap-admin",
        race_tenant_id.to_external()
    );
    let auth = system_auth();
    let workers = 12;
    let barrier = std::sync::Arc::new(Barrier::new(workers));
    let mut handles = Vec::new();
    for index in 0..workers {
        let barrier = std::sync::Arc::clone(&barrier);
        let path = path.clone();
        let auth = auth.clone();
        let body = serde_json::to_vec(&json!({
            "email": email(&format!("racer-{index}")),
            "display_name": format!("Racer {index}"),
            "password": ADMIN_PASSWORD,
        }))?;
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            send(
                addr,
                "POST",
                &path,
                &[("Authorization", &auth)],
                Some(&body),
            )
        }));
    }
    let mut successes = 0;
    let mut conflicts = 0;
    for handle in handles {
        let response = handle
            .join()
            .map_err(|_| "concurrent request thread panicked")??;
        match response.status {
            201 => {
                let principal: Principal = serde_json::from_slice(&response.body)?;
                assert_eq!(principal.kind, jixia_contracts::PrincipalKind::Human);
                assert_eq!(principal.tenant_id, race_tenant_id);
                successes += 1;
            }
            409 => {
                let problem = response.assert_problem(409, ErrorCode::Conflict);
                assert_eq!(
                    problem.detail.as_deref(),
                    Some("tenant already has an administrator")
                );
                conflicts += 1;
            }
            other => return Err(format!("unexpected concurrent status {other}").into()),
        }
    }
    assert_eq!(successes, 1);
    assert_eq!(conflicts, workers - 1);

    let already = request_json(
        addr,
        "POST",
        &path,
        &[("Authorization", auth.as_str())],
        Some(&json!({
            "email": email("extra-admin"),
            "display_name": "Extra Admin",
            "password": ADMIN_PASSWORD,
        })),
    )
    .await?;
    already.assert_problem(409, ErrorCode::Conflict);

    let idem_slug = unique("tenant-bootstrap-idem");
    let idem_created = create_tenant(addr, &idem_slug, "Bootstrap Idem", None, None).await?;
    assert_eq!(idem_created.status, 201);
    let idem_dto: SystemTenantCreateResponse = serde_json::from_slice(&idem_created.body)?;
    let idem_path = format!(
        "/api/v1/system/tenants/{}/bootstrap-admin",
        idem_dto.tenant.id.to_external()
    );
    let idem_key = ascii_key("idem-bootstrap-admin");
    let admin_email = email("idem-bootstrap");
    let admin_body = json!({
        "email": admin_email,
        "display_name": "Idempotent Bootstrap",
        "password": ADMIN_PASSWORD,
    });
    let headers = [
        ("Authorization", auth.as_str()),
        ("Idempotency-Key", idem_key.as_str()),
    ];
    let first = request_json(addr, "POST", &idem_path, &headers, Some(&admin_body)).await?;
    assert_eq!(first.status, 201);
    let first_principal: Principal = serde_json::from_slice(&first.body)?;
    let replay = request_json(addr, "POST", &idem_path, &headers, Some(&admin_body)).await?;
    assert_eq!(replay.status, 201);
    let replay_principal: Principal = serde_json::from_slice(&replay.body)?;
    assert_eq!(replay_principal.id, first_principal.id);
    let conflict_body = json!({
        "email": email("idem-bootstrap-other"),
        "display_name": "Changed Bootstrap",
        "password": ADMIN_PASSWORD,
    });
    let conflict = request_json(addr, "POST", &idem_path, &headers, Some(&conflict_body)).await?;
    conflict.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    let new_key = ascii_key("idem-bootstrap-new");
    let new_key_headers = [
        ("Authorization", auth.as_str()),
        ("Idempotency-Key", new_key.as_str()),
    ];
    let existing_conflict = request_json(
        addr,
        "POST",
        &idem_path,
        &new_key_headers,
        Some(&admin_body),
    )
    .await?;
    existing_conflict.assert_problem(409, ErrorCode::Conflict);
    let invalid_key = request_json(
        addr,
        "POST",
        &idem_path,
        &[
            ("Authorization", auth.as_str()),
            ("Idempotency-Key", "bad key"),
        ],
        Some(&admin_body),
    )
    .await?;
    invalid_key.assert_problem(400, ErrorCode::ValidationFailed);
    let missing_path = format!(
        "/api/v1/system/tenants/{}/bootstrap-admin",
        TenantId::new_v7().to_external()
    );
    let missing = request_json(
        addr,
        "POST",
        &missing_path,
        &[("Authorization", auth.as_str())],
        Some(&admin_body),
    )
    .await?;
    missing.assert_problem(404, ErrorCode::NotFound);
    let invalid_path = request_json(
        addr,
        "POST",
        "/api/v1/system/tenants/not-a-tenant/bootstrap-admin",
        &[("Authorization", auth.as_str())],
        Some(&admin_body),
    )
    .await?;
    invalid_path.assert_problem(400, ErrorCode::ValidationFailed);
    fixture(&["verify-idempotency-safe"])?;
    Ok(())
}

async fn regression_server<F, Fut>(test: F) -> TestResult
where
    F: FnOnce(SocketAddr) -> Fut,
    Fut: std::future::Future<Output = TestResult>,
{
    if !configured() {
        return Ok(());
    }
    let server = start_server().await?;
    let outcome = test(server.addr).await;
    server.stop().await;
    outcome
}

async fn regression_account(
    addr: SocketAddr,
) -> TestResult2<(String, String, AuthSessionResponse)> {
    let slug = unique("regression");
    let admin_email = email("regression");
    let created = create_tenant(
        addr,
        &slug,
        "Regression Tenant",
        Some((&admin_email, "Admin")),
        None,
    )
    .await?;
    assert_eq!(created.status, 201);
    let response = login(addr, &slug, &admin_email, ADMIN_PASSWORD, &[]).await?;
    assert_eq!(response.status, 200);
    Ok((slug, admin_email, serde_json::from_slice(&response.body)?))
}

async fn logout_request(addr: SocketAddr, token: &str, key: &str) -> TestResult2<HttpResponse> {
    request_json(
        addr,
        "POST",
        "/api/v1/auth/logout",
        &[
            ("Authorization", &tenant_auth(token)),
            ("Idempotency-Key", key),
        ],
        None,
    )
    .await
}

async fn assert_me_status(addr: SocketAddr, token: &str, status: u16) -> TestResult {
    let response = request_json(
        addr,
        "GET",
        "/api/v1/auth/me",
        &[("Authorization", &tenant_auth(token))],
        None,
    )
    .await?;
    if status == 401 {
        response.assert_problem(status, ErrorCode::Unauthenticated);
    } else {
        assert_eq!(response.status, status);
    }
    Ok(())
}

fn verify_logout(
    session: &AuthSessionResponse,
    active: &str,
    revoked: &str,
    audits: &str,
) -> TestResult {
    fixture(&[
        "verify-logout",
        &session.principal.tenant_id.to_external(),
        &session.principal.id.to_external(),
        active,
        revoked,
        audits,
    ])
}

async fn logout_identity_regression(addr: SocketAddr, cross_principal: bool) -> TestResult {
    let (slug, admin_email, first) = regression_account(addr).await?;
    let second_response = if cross_principal {
        fixture(&["enable-registration", &slug])?;
        register(
            addr,
            &slug,
            &email("second-principal"),
            "Second Principal",
            &[],
        )
        .await?
    } else {
        login(addr, &slug, &admin_email, ADMIN_PASSWORD, &[]).await?
    };
    assert_eq!(
        second_response.status,
        if cross_principal { 201 } else { 200 }
    );
    let second: AuthSessionResponse = serde_json::from_slice(&second_response.body)?;
    assert_ne!(first.access_token, second.access_token);
    assert_eq!(first.principal.id == second.principal.id, !cross_principal);
    let key = ascii_key("logout-shared");
    assert_eq!(
        logout_request(addr, &first.access_token, &key)
            .await?
            .status,
        204
    );
    let conflict = logout_request(addr, &second.access_token, &key).await?;
    conflict.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    assert_me_status(addr, &first.access_token, 401).await?;
    assert_me_status(addr, &second.access_token, 200).await?;
    verify_logout(&first, if cross_principal { "0" } else { "1" }, "1", "1")?;
    if cross_principal {
        verify_logout(&second, "1", "0", "0")?;
    }
    assert_eq!(
        logout_request(addr, &second.access_token, &ascii_key("logout-second"))
            .await?
            .status,
        204
    );
    assert_me_status(addr, &second.access_token, 401).await?;
    verify_logout(
        &second,
        "0",
        if cross_principal { "1" } else { "2" },
        if cross_principal { "1" } else { "2" },
    )?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn regression_logout_same_user_different_sessions_conflicts() -> TestResult {
    regression_server(|addr| logout_identity_regression(addr, false)).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn regression_logout_same_tenant_different_principals_conflicts() -> TestResult {
    regression_server(|addr| logout_identity_regression(addr, true)).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn regression_logout_single_session_revokes_and_audits() -> TestResult {
    regression_server(|addr| async move {
        let (_, _, session) = regression_account(addr).await?;
        let response =
            logout_request(addr, &session.access_token, &ascii_key("logout-single")).await?;
        assert_eq!(response.status, 204);
        assert!(response.body.is_empty());
        assert_me_status(addr, &session.access_token, 401).await?;
        verify_logout(&session, "0", "1", "1")?;
        Ok(())
    })
    .await
}

async fn concurrent_logouts(
    addr: SocketAddr,
    tokens: Vec<String>,
    key: String,
) -> TestResult2<Vec<HttpResponse>> {
    let barrier = std::sync::Arc::new(Barrier::new(tokens.len()));
    let handles: Vec<_> = tokens
        .into_iter()
        .map(|token| {
            let barrier = std::sync::Arc::clone(&barrier);
            let key = key.clone();
            std::thread::spawn(move || {
                barrier.wait();
                send(
                    addr,
                    "POST",
                    "/api/v1/auth/logout",
                    &[
                        ("Authorization", &tenant_auth(&token)),
                        ("Idempotency-Key", &key),
                    ],
                    None,
                )
            })
        })
        .collect();
    handles
        .into_iter()
        .map(|handle| {
            handle
                .join()
                .map_err(|_| "logout request thread panicked")?
                .map_err(Into::into)
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn regression_logout_concurrent_different_sessions_conflicts() -> TestResult {
    regression_server(|addr| async move {
        let (slug, admin_email, first) = regression_account(addr).await?;
        let second_response = login(addr, &slug, &admin_email, ADMIN_PASSWORD, &[]).await?;
        assert_eq!(second_response.status, 200);
        let second: AuthSessionResponse = serde_json::from_slice(&second_response.body)?;
        let tokens = vec![first.access_token.clone(), second.access_token.clone()];
        let responses = concurrent_logouts(addr, tokens.clone(), ascii_key("logout-race")).await?;
        assert_eq!(
            responses
                .iter()
                .filter(|response| response.status == 204)
                .count(),
            1
        );
        assert_eq!(
            responses
                .iter()
                .filter(|response| response.status == 409)
                .count(),
            1
        );
        for (token, response) in tokens.iter().zip(&responses) {
            if response.status == 409 {
                response.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
                assert_me_status(addr, token, 200).await?;
            } else {
                assert!(response.body.is_empty());
                assert_me_status(addr, token, 401).await?;
            }
        }
        verify_logout(&first, "1", "1", "1")?;
        Ok(())
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn regression_logout_concurrent_same_session_audits_once() -> TestResult {
    regression_server(|addr| async move {
        let (_, _, session) = regression_account(addr).await?;
        let responses = concurrent_logouts(
            addr,
            vec![session.access_token.clone(); 8],
            ascii_key("logout-same-race"),
        )
        .await?;
        assert!(responses.iter().any(|response| response.status == 204));
        for response in responses {
            match response.status {
                204 => assert!(response.body.is_empty()),
                401 => {
                    response.assert_problem(401, ErrorCode::Unauthenticated);
                }
                status => {
                    return Err(format!("unexpected concurrent logout status {status}").into())
                }
            }
        }
        assert_me_status(addr, &session.access_token, 401).await?;
        verify_logout(&session, "0", "1", "1")?;
        Ok(())
    })
    .await
}

async fn register_status_regression(addr: SocketAddr, status: &str) -> TestResult {
    let (slug, _, _) = regression_account(addr).await?;
    fixture(&["enable-registration", &slug])?;
    let member_email = email("organization-status");
    let key = ascii_key("register-status");
    let headers = [("Idempotency-Key", key.as_str())];
    let response = register(addr, &slug, &member_email, "Member", &headers).await?;
    assert_eq!(response.status, 201);
    let initial: AuthSessionResponse = serde_json::from_slice(&response.body)?;
    let organization = initial
        .personal_organization
        .as_ref()
        .ok_or("missing personal organization")?;
    fixture(&[
        "set-organization-status",
        &organization.id.to_external(),
        status,
    ])?;
    let replay = register(addr, &slug, &member_email, "Member", &headers).await?;
    assert_eq!(replay.status, 201);
    assert_eq!(replay.json()["personal_organization"]["status"], status);
    let replayed: AuthSessionResponse = serde_json::from_slice(&replay.body)?;
    assert_eq!(
        replayed.personal_organization.as_ref().map(|org| org.id),
        Some(organization.id)
    );
    assert_eq!(replayed.principal.id, initial.principal.id);
    assert_ne!(replayed.access_token, initial.access_token);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn regression_register_replay_preserves_suspended_organization() -> TestResult {
    regression_server(|addr| register_status_regression(addr, "suspended")).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn regression_register_replay_preserves_archived_organization() -> TestResult {
    regression_server(|addr| register_status_regression(addr, "archived")).await
}

async fn media_type_regression(addr: SocketAddr, media_types: &[&str]) -> TestResult {
    let (slug, admin_email, _) = regression_account(addr).await?;
    for content_type in media_types {
        let response = login(
            addr,
            &slug,
            &admin_email,
            ADMIN_PASSWORD,
            &[("Content-Type", content_type)],
        )
        .await?;
        assert_eq!(response.status, 200, "valid media type {content_type}");
        let session: AuthSessionResponse = serde_json::from_slice(&response.body)?;
        assert_me_status(addr, &session.access_token, 200).await?;
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn regression_json_media_type_mixed_case() -> TestResult {
    regression_server(|addr| media_type_regression(addr, &["Application/JSON", "APPLICATION/JSON"]))
        .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn regression_json_media_type_parameter_whitespace() -> TestResult {
    regression_server(|addr| {
        media_type_regression(
            addr,
            &[
                "application/json ; charset=utf-8",
                "application/json\t; charset=utf-8",
            ],
        )
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn regression_json_media_type_valid_suffix() -> TestResult {
    regression_server(|addr| {
        media_type_regression(
            addr,
            &[
                "application/vnd.jixia+json",
                "Application/Vnd.Jixia+JSON ; charset=utf-8",
            ],
        )
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn regression_json_media_type_invalid_tokens_and_bodies_rejected() -> TestResult {
    regression_server(|addr| async move {
        let (slug, admin_email, _) = regression_account(addr).await?;
        for content_type in ["text/json", "application/+json", "application/bad type+json", "application/bad/type+json", "application/bad@type+json", "application/jsonx", "application/", "application/json, application/json"] {
            let response = login(addr, &slug, &admin_email, ADMIN_PASSWORD, &[("Content-Type", content_type)]).await?;
            response.assert_problem(400, ErrorCode::ValidationFailed);
        }
        for content_type in ["Application/JSON", "application/json ; charset=utf-8", "application/vnd.jixia+json"] {
            let malformed = send_async(addr, "POST", "/api/v1/auth/login", vec![("Content-Type".to_owned(), content_type.to_owned())], Some(b"{not-json".to_vec())).await?;
            malformed.assert_problem(400, ErrorCode::ValidationFailed);
            let unknown = request_json(addr, "POST", "/api/v1/auth/login", &[("Content-Type", content_type)], Some(&json!({"tenant_slug": slug, "email": admin_email, "password": ADMIN_PASSWORD, "unknown": true}))).await?;
            unknown.assert_problem(400, ErrorCode::ValidationFailed);
            let overlong = login(addr, &slug, &admin_email, &"p".repeat(1025), &[("Content-Type", content_type)]).await?;
            overlong.assert_problem(400, ErrorCode::ValidationFailed);
            let null_admin = request_json(addr, "POST", "/api/v1/system/tenants", &[("Authorization", &system_auth()), ("Content-Type", content_type)], Some(&json!({"slug": unique("null-admin"), "name": "Null Admin", "initial_admin": null}))).await?;
            null_admin.assert_problem(400, ErrorCode::ValidationFailed);
            let invalid_credentials = login(addr, &slug, &admin_email, "invalid-password", &[("Content-Type", content_type)]).await?;
            invalid_credentials.assert_problem(401, ErrorCode::Unauthenticated);
        }
        Ok(())
    }).await
}
