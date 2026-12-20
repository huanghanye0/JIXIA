pub mod support;

use jixia_contracts::{
    AuthSessionResponse, Credential, ErrorCode, ListResponse, Organization, OrganizationId,
    Principal, PrincipalId, Problem, Space, SpaceConfiguration, SpacePolicy,
    SystemTenantCreateResponse, Tenant,
};
use jixia_kernel::{run_migrations, DbPools};
use jixia_server::{serve_with_shutdown, AppConfig, AppState};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::process::Command;
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

type TestResult<T> = Result<T, Box<dyn Error + Send + Sync>>;
const ADMIN_PASSWORD: &str = "Wave1-Admin-P@ssword";
static FIXTURE_LOCK: Mutex<()> = Mutex::new(());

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
    println!("SERVER_WAVE1_TEST_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL");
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
    support::unique(prefix)
}

fn ascii_key(prefix: &str) -> String {
    unique(prefix).chars().take(128).collect()
}

fn email(prefix: &str) -> String {
    support::email(prefix)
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

fn fixture(arguments: &[&str]) -> TestResult<()> {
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
            "wave0_fixture {:?} failed: {}",
            arguments,
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(())
}

fn fixture_deadlock_count() -> TestResult<i64> {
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
            "deadlock-count",
        ])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "deadlock-count fixture failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value = stdout
        .lines()
        .find_map(|line| line.strip_prefix("DEADLOCK_COUNT="))
        .ok_or("missing DEADLOCK_COUNT output")?;
    Ok(value.parse::<i64>()?)
}

fn system_auth() -> String {
    format!(
        "Bearer {}",
        std::env::var("JIXIA_SYSTEM_TOKEN").expect("JIXIA_SYSTEM_TOKEN is configured")
    )
}

fn swapped_prefix(external: &str, prefix: &str) -> String {
    format!("{prefix}{}", &external[4..])
}

async fn create_tenant_with_admin(
    addr: SocketAddr,
    slug: &str,
    name: &str,
    admin_email: &str,
) -> TestResult<SystemTenantCreateResponse> {
    let auth = system_auth();
    let body = json!({
        "slug": slug,
        "name": name,
        "initial_admin": {
            "email": admin_email,
            "display_name": "Wave1 Administrator",
            "password": ADMIN_PASSWORD,
        }
    });
    let response = send_async(
        addr,
        "POST",
        "/api/v1/system/tenants",
        vec![("Authorization".to_owned(), auth)],
        Some(serde_json::to_vec(&body)?),
    )
    .await?;
    response.assert_status(201);
    Ok(response.parse())
}

async fn login(
    addr: SocketAddr,
    tenant_slug: &str,
    user_email: &str,
    password: &str,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "POST",
        "/api/v1/auth/login",
        None,
        None,
        Some(&json!({
            "tenant_slug": tenant_slug,
            "email": user_email,
            "password": password,
        })),
    )
    .await
}

async fn register(
    addr: SocketAddr,
    tenant_slug: &str,
    user_email: &str,
    display_name: &str,
    idempotency_key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "POST",
        "/api/v1/auth/register",
        None,
        idempotency_key,
        Some(&json!({
            "tenant_slug": tenant_slug,
            "email": user_email,
            "password": ADMIN_PASSWORD,
            "display_name": display_name,
        })),
    )
    .await
}

async fn create_org(
    addr: SocketAddr,
    token: &str,
    slug: &str,
    name: &str,
    idempotency_key: Option<&str>,
) -> TestResult<Organization> {
    let response = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(token),
        idempotency_key,
        Some(&json!({"slug": slug, "name": name})),
    )
    .await?;
    response.assert_status(201);
    Ok(response.parse())
}

async fn create_space(
    addr: SocketAddr,
    token: &str,
    organization_id: OrganizationId,
    slug: &str,
    name: &str,
    visibility: &str,
    idempotency_key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "POST",
        "/api/v1/spaces",
        Some(token),
        idempotency_key,
        Some(&json!({
            "organization_id": organization_id.to_external(),
            "slug": slug,
            "name": name,
            "visibility": visibility,
        })),
    )
    .await
}

async fn create_principal(
    addr: SocketAddr,
    token: &str,
    body: &Value,
    idempotency_key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "POST",
        "/api/v1/principals",
        Some(token),
        idempotency_key,
        Some(body),
    )
    .await
}

async fn create_credential(
    addr: SocketAddr,
    token: &str,
    principal_external: &str,
    body: &Value,
    idempotency_key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "POST",
        &format!("/api/v1/principals/{principal_external}/credentials"),
        Some(token),
        idempotency_key,
        Some(body),
    )
    .await
}

async fn transition(
    addr: SocketAddr,
    token: &str,
    path: &str,
    to_status: &str,
    idempotency_key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "POST",
        path,
        Some(token),
        idempotency_key,
        Some(&json!({"to_status": to_status})),
    )
    .await
}

async fn put_config(
    addr: SocketAddr,
    token: &str,
    space_external: &str,
    version: u32,
    require_approval: bool,
    allow_autonomy: bool,
    idempotency_key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "PUT",
        &format!("/api/v1/spaces/{space_external}/configuration"),
        Some(token),
        idempotency_key,
        Some(&json!({
            "version": version,
            "require_approval_for_high_risk": require_approval,
            "allow_agent_autonomy": allow_autonomy,
        })),
    )
    .await
}

async fn paginate_all(addr: SocketAddr, token: &str, path: &str) -> TestResult<Vec<String>> {
    let mut ids = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..200 {
        let target = match &cursor {
            Some(value) => format!("{path}?limit=7&cursor={value}"),
            None => format!("{path}?limit=7"),
        };
        let response = request(addr, "GET", &target, Some(token), None, None).await?;
        response.assert_status(200);
        let value = response.json();
        let items = value["items"].as_array().ok_or("missing items")?;
        assert!(
            !items.is_empty(),
            "page must not be empty before cursor end"
        );
        assert!(items.len() <= 7, "page exceeds limit");
        for item in items {
            let id = item["id"].as_str().ok_or("missing item id")?;
            ids.push(id.to_owned());
        }
        match value.get("next_cursor") {
            None => return Ok(ids),
            Some(Value::Null) => return Ok(ids),
            Some(Value::String(next)) => cursor = Some(next.clone()),
            Some(_) => return Err("next_cursor has invalid type".into()),
        }
    }
    Err("pagination did not terminate".into())
}

fn assert_strict_descending(ids: &[String]) {
    for pair in ids.windows(2) {
        assert_eq!(pair[0].len(), 40, "unexpected identifier length");
        assert_eq!(pair[1].len(), 40, "unexpected identifier length");
        let left = &pair[0][4..];
        let right = &pair[1][4..];
        assert!(
            left > right,
            "ids are not strictly descending: {} then {}",
            pair[0],
            pair[1]
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave1_http_end_to_end_security_matrix() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_wave1_matrix(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave1 HTTP matrix failed: {error}");
    }
}

async fn run_wave1_matrix(addr: SocketAddr) -> TestResult<()> {
    let slug_a = unique("wave1-a");
    let slug_b = unique("wave1-b");
    let admin_a_email = email("wave1-admin-a");
    let admin_b_email = email("wave1-admin-b");
    let tenant_a =
        create_tenant_with_admin(addr, &slug_a, "Wave1 Tenant A", &admin_a_email).await?;
    let tenant_b =
        create_tenant_with_admin(addr, &slug_b, "Wave1 Tenant B", &admin_b_email).await?;
    let tenant_a_id = tenant_a.tenant.id;
    let tenant_b_id = tenant_b.tenant.id;
    let tenant_a_external = tenant_a_id.to_external();
    let tenant_b_external = tenant_b_id.to_external();
    let admin_a = tenant_a.initial_admin_principal.ok_or("missing admin A")?;
    let admin_a_external = admin_a.id.to_external();

    let admin_a_login = login(addr, &slug_a, &admin_a_email, ADMIN_PASSWORD).await?;
    admin_a_login.assert_status(200);
    let admin_a_session: AuthSessionResponse = admin_a_login.parse();
    let admin_a_token = admin_a_session.access_token.clone();
    let admin_b_login = login(addr, &slug_b, &admin_b_email, ADMIN_PASSWORD).await?;
    admin_b_login.assert_status(200);
    let admin_b_session: AuthSessionResponse = admin_b_login.parse();
    let admin_b_token = admin_b_session.access_token.clone();

    // Root cause check: initial admins are tenant_admin and can update the self tenant.
    let initial_tenant = request(
        addr,
        "GET",
        "/api/v1/tenant",
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    initial_tenant.assert_status(200);
    let fetched_tenant: Tenant = initial_tenant.parse();
    assert_eq!(fetched_tenant.id, tenant_a_id);
    assert_eq!(fetched_tenant.slug.as_str(), slug_a);
    assert!(!fetched_tenant.allow_self_registration);

    let tenant_update_key = ascii_key("tenant-update");
    let tenant_update_body =
        json!({"name": "Wave1 Tenant A Renamed", "allow_self_registration": true});
    let updated_tenant = request(
        addr,
        "PATCH",
        "/api/v1/tenant",
        Some(&admin_a_token),
        Some(&tenant_update_key),
        Some(&tenant_update_body),
    )
    .await?;
    updated_tenant.assert_status(200);
    let updated_tenant_dto: Tenant = updated_tenant.parse();
    assert_eq!(updated_tenant_dto.name, "Wave1 Tenant A Renamed");
    assert!(updated_tenant_dto.allow_self_registration);
    let replayed_tenant = request(
        addr,
        "PATCH",
        "/api/v1/tenant",
        Some(&admin_a_token),
        Some(&tenant_update_key),
        Some(&tenant_update_body),
    )
    .await?;
    replayed_tenant.assert_status(200);
    assert_eq!(replayed_tenant.json(), updated_tenant.json());
    let tenant_conflict = request(
        addr,
        "PATCH",
        "/api/v1/tenant",
        Some(&admin_a_token),
        Some(&tenant_update_key),
        Some(&json!({"name": "Different Tenant Name"})),
    )
    .await?;
    tenant_conflict.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    let tenant_null = request(
        addr,
        "PATCH",
        "/api/v1/tenant",
        Some(&admin_a_token),
        None,
        Some(&json!({"name": null})),
    )
    .await?;
    tenant_null.assert_problem(400, ErrorCode::ValidationFailed);
    let tenant_blank = request(
        addr,
        "PATCH",
        "/api/v1/tenant",
        Some(&admin_a_token),
        None,
        Some(&json!({"name": "   "})),
    )
    .await?;
    tenant_blank.assert_problem(400, ErrorCode::ValidationFailed);
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "tenant.updated",
        "tenant",
        &tenant_a_external,
        "updated",
    ])?;

    // Register a regular principal in Tenant A.
    let user_email = email("wave1-user");
    let registered = register(addr, &slug_a, &user_email, "Wave1 Regular User", None).await?;
    registered.assert_status(201);
    let user_session: AuthSessionResponse = registered.parse();
    let user_token = user_session.access_token.clone();
    let user_id = user_session.principal.id;
    let user_external = user_id.to_external();
    let user_personal_org = user_session
        .personal_organization
        .as_ref()
        .ok_or("missing personal organization")?
        .id;

    let user_tenant_patch = request(
        addr,
        "PATCH",
        "/api/v1/tenant",
        Some(&user_token),
        Some(&ascii_key("user-tenant-patch")),
        Some(&json!({"name": "Unauthorized Rename"})),
    )
    .await?;
    user_tenant_patch.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "tenant.update",
        "1",
    ])?;

    let user_principals = request(
        addr,
        "GET",
        "/api/v1/principals",
        Some(&user_token),
        None,
        None,
    )
    .await?;
    user_principals.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "principal.list",
        "1",
    ])?;

    let user_create_principal = create_principal(
        addr,
        &user_token,
        &json!({"kind": "agent", "display_name": "Forbidden Agent"}),
        None,
    )
    .await?;
    user_create_principal.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "principal.create",
        "1",
    ])?;

    // Cached admin response must never be exposed to an unauthorized caller with the same key.
    let cached_key = ascii_key("tenant-cached");
    let cached_body = json!({"name": "Wave1 Tenant A Cached"});
    let cached_response = request(
        addr,
        "PATCH",
        "/api/v1/tenant",
        Some(&admin_a_token),
        Some(&cached_key),
        Some(&cached_body),
    )
    .await?;
    cached_response.assert_status(200);
    let stolen = request(
        addr,
        "PATCH",
        "/api/v1/tenant",
        Some(&user_token),
        Some(&cached_key),
        Some(&cached_body),
    )
    .await?;
    stolen.assert_problem(403, ErrorCode::Forbidden);
    assert!(!stolen.text().contains("Wave1 Tenant A Cached"));
    let replay_admin = request(
        addr,
        "PATCH",
        "/api/v1/tenant",
        Some(&admin_a_token),
        Some(&cached_key),
        Some(&cached_body),
    )
    .await?;
    replay_admin.assert_status(200);
    assert_eq!(replay_admin.json(), cached_response.json());

    // Organizations lifecycle and authorization.
    let org_admin = create_org(
        addr,
        &admin_a_token,
        &unique("org-admin-a"),
        "Admin Org A",
        Some(&ascii_key("org-admin")),
    )
    .await?;
    let org_admin_external = org_admin.id.to_external();
    let org_admin_create_key = ascii_key("org-admin-replay");
    let org_admin_replay_body = json!({"slug": unique("org-replay"), "name": "Replay Org"});
    let first_org = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(&admin_a_token),
        Some(&org_admin_create_key),
        Some(&org_admin_replay_body),
    )
    .await?;
    first_org.assert_status(201);
    let replay_org = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(&admin_a_token),
        Some(&org_admin_create_key),
        Some(&org_admin_replay_body),
    )
    .await?;
    replay_org.assert_status(201);
    assert_eq!(replay_org.json(), first_org.json());
    let conflict_org = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(&admin_a_token),
        Some(&org_admin_create_key),
        Some(&json!({"slug": unique("org-conflict"), "name": "Conflict Org"})),
    )
    .await?;
    conflict_org.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    let duplicate_slug = create_org(
        addr,
        &admin_a_token,
        &unique("org-dup"),
        "Duplicate Slug Org",
        None,
    )
    .await?;
    let duplicate_slug_again = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(&admin_a_token),
        None,
        Some(&json!({"slug": duplicate_slug.slug.as_str(), "name": "Duplicate Slug Org 2"})),
    )
    .await?;
    duplicate_slug_again.assert_problem(409, ErrorCode::Conflict);
    let blank_org_name = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(&admin_a_token),
        None,
        Some(&json!({"slug": unique("org-blank"), "name": "   "})),
    )
    .await?;
    blank_org_name.assert_problem(400, ErrorCode::ValidationFailed);
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "organization.created",
        "organization",
        &org_admin_external,
        "created",
    ])?;

    let user_get_org = request(
        addr,
        "GET",
        &format!("/api/v1/organizations/{org_admin_external}"),
        Some(&user_token),
        None,
        None,
    )
    .await?;
    user_get_org.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "organization.read",
        "1",
    ])?;
    let admin_get_org = request(
        addr,
        "GET",
        &format!("/api/v1/organizations/{org_admin_external}"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    admin_get_org.assert_status(200);
    let fetched_org: Organization = admin_get_org.parse();
    assert_eq!(fetched_org.id, org_admin.id);
    assert_eq!(
        fetched_org.organization_kind,
        jixia_contracts::OrganizationKind::Standard
    );
    assert!(fetched_org.owner_principal_id.is_none());

    let user_patch_org = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_admin_external}"),
        Some(&user_token),
        None,
        Some(&json!({"name": "Hijacked Org"})),
    )
    .await?;
    user_patch_org.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "organization.update",
        "1",
    ])?;
    let org_update_key = ascii_key("org-update");
    let org_update_body = json!({"slug": unique("org-admin-renamed"), "name": "Admin Org Renamed"});
    let patched_org = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_admin_external}"),
        Some(&admin_a_token),
        Some(&org_update_key),
        Some(&org_update_body),
    )
    .await?;
    patched_org.assert_status(200);
    let patched_org_dto: Organization = patched_org.parse();
    assert_eq!(patched_org_dto.name, "Admin Org Renamed");
    let replay_patched_org = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_admin_external}"),
        Some(&admin_a_token),
        Some(&org_update_key),
        Some(&org_update_body),
    )
    .await?;
    replay_patched_org.assert_status(200);
    assert_eq!(replay_patched_org.json(), patched_org.json());
    let patched_org_conflict = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_admin_external}"),
        Some(&admin_a_token),
        Some(&org_update_key),
        Some(&json!({"name": "Different Admin Org"})),
    )
    .await?;
    patched_org_conflict.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "organization.updated",
        "organization",
        &org_admin_external,
        "updated",
    ])?;
    let slug_conflict_org = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_admin_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"slug": duplicate_slug.slug.as_str()})),
    )
    .await?;
    slug_conflict_org.assert_problem(409, ErrorCode::Conflict);

    let org_user = create_org(addr, &user_token, &unique("org-user-a"), "User Org A", None).await?;
    let org_user_external = org_user.id.to_external();
    let org_list_user = request(
        addr,
        "GET",
        "/api/v1/organizations",
        Some(&user_token),
        None,
        None,
    )
    .await?;
    org_list_user.assert_status(200);
    let org_list_user_value = org_list_user.json();
    let user_org_ids: Vec<&str> = org_list_user_value["items"]
        .as_array()
        .ok_or("missing items")?
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    assert!(user_org_ids.contains(&org_user_external.as_str()));
    assert!(user_org_ids.contains(&user_personal_org.to_external().as_str()));
    assert!(!user_org_ids.contains(&org_admin_external.as_str()));

    let user_transition_org = transition(
        addr,
        &user_token,
        &format!("/api/v1/organizations/{org_admin_external}/transitions"),
        "suspended",
        None,
    )
    .await?;
    user_transition_org.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "organization.transition",
        "1",
    ])?;
    let org_unknown_status = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/organizations/{org_admin_external}/transitions"),
        "unknown",
        None,
    )
    .await?;
    org_unknown_status.assert_problem(400, ErrorCode::ValidationFailed);
    let archived_org = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/organizations/{org_admin_external}/transitions"),
        "archived",
        None,
    )
    .await?;
    archived_org.assert_status(200);
    assert_eq!(archived_org.json()["status"], "archived");
    let patch_archived_org = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_admin_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"name": "Archived Org Update"})),
    )
    .await?;
    patch_archived_org.assert_problem(409, ErrorCode::Conflict);
    let restart_archived_org = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/organizations/{org_admin_external}/transitions"),
        "active",
        None,
    )
    .await?;
    restart_archived_org.assert_problem(409, ErrorCode::InvalidStateTransition);
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "organization.transitioned",
        "organization",
        &org_admin_external,
        "transitioned",
    ])?;

    // Personal organization protection with single-point counterfactual.
    let personal_org_archive = transition(
        addr,
        &user_token,
        &format!(
            "/api/v1/organizations/{}/transitions",
            user_personal_org.to_external()
        ),
        "archived",
        None,
    )
    .await?;
    let personal_problem =
        personal_org_archive.assert_problem(409, ErrorCode::InvalidStateTransition);
    assert!(personal_problem
        .detail
        .as_deref()
        .is_some_and(|detail| detail.contains("personal")));
    let standard_for_archive = create_org(
        addr,
        &user_token,
        &unique("org-user-archive"),
        "User Archive Org",
        None,
    )
    .await?;
    let standard_archive = transition(
        addr,
        &user_token,
        &format!(
            "/api/v1/organizations/{}/transitions",
            standard_for_archive.id.to_external()
        ),
        "archived",
        None,
    )
    .await?;
    standard_archive.assert_status(200);
    assert_eq!(standard_archive.json()["status"], "archived");

    // Principals lifecycle, prefix validation and credential flows.
    let human_email_input = format!("  {}  ", email("wave1-human").to_uppercase());
    let human_email_normalized = human_email_input.trim().to_lowercase();
    let human_new_response = create_principal(
        addr,
        &admin_a_token,
        &json!({
            "kind": "human",
            "email": human_email_input,
            "display_name": "Wave1 Human",
        }),
        None,
    )
    .await?;
    human_new_response.assert_status(201);
    let human_new: Principal = human_new_response.parse();
    assert_eq!(human_new.kind, jixia_contracts::PrincipalKind::Human);
    assert!(human_new.id.to_external().starts_with("usr_"));
    assert_eq!(
        human_new.email.as_deref(),
        Some(human_email_normalized.as_str())
    );
    let human_new_external = human_new.id.to_external();
    let duplicate_email = create_principal(
        addr,
        &admin_a_token,
        &json!({
            "kind": "human",
            "email": human_email_normalized.to_uppercase(),
            "display_name": "Duplicate Human",
        }),
        None,
    )
    .await?;
    duplicate_email.assert_problem(409, ErrorCode::Conflict);

    let agent_response = create_principal(
        addr,
        &admin_a_token,
        &json!({"kind": "agent", "email": null, "display_name": "Wave1 Agent"}),
        None,
    )
    .await?;
    agent_response.assert_status(201);
    let agent: Principal = agent_response.parse();
    assert_eq!(agent.kind, jixia_contracts::PrincipalKind::Agent);
    assert!(agent.id.to_external().starts_with("agt_"));
    assert!(agent.email.is_none());
    let agent_external = agent.id.to_external();
    let service_response = create_principal(
        addr,
        &admin_a_token,
        &json!({"kind": "service", "display_name": "Wave1 Service"}),
        None,
    )
    .await?;
    service_response.assert_status(201);
    let service: Principal = service_response.parse();
    assert_eq!(service.kind, jixia_contracts::PrincipalKind::Service);
    assert!(service.id.to_external().starts_with("svc_"));
    let service_external = service.id.to_external();
    let unknown_principal_field = create_principal(
        addr,
        &admin_a_token,
        &json!({"kind": "agent", "display_name": "Unknown Field", "unknown": true}),
        None,
    )
    .await?;
    unknown_principal_field.assert_problem(400, ErrorCode::ValidationFailed);
    let blank_display = create_principal(
        addr,
        &admin_a_token,
        &json!({"kind": "agent", "display_name": "   "}),
        None,
    )
    .await?;
    blank_display.assert_problem(400, ErrorCode::ValidationFailed);
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "principal.created",
        "principal",
        &human_new_external,
        "created",
    ])?;

    let human_personal_org = request(
        addr,
        "GET",
        &format!("/api/v1/organizations/{}", user_personal_org.to_external()),
        Some(&user_token),
        None,
        None,
    )
    .await?;
    human_personal_org.assert_status(200);

    // Verify human principal creation created a personal organization with an owner membership.
    let orgs_after_human = request(
        addr,
        "GET",
        "/api/v1/organizations",
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    orgs_after_human.assert_status(200);
    let orgs_after_human_value = orgs_after_human.json();
    let personal_org_value = orgs_after_human_value["items"]
        .as_array()
        .ok_or("missing items")?
        .iter()
        .find(|item| {
            item["owner_principal_id"].as_str() == Some(human_new_external.as_str())
                && item["organization_kind"].as_str() == Some("personal")
        })
        .ok_or("missing personal organization for new human principal")?;
    let human_personal_org_id = personal_org_value["id"]
        .as_str()
        .ok_or("missing personal org id")?
        .to_owned();
    let human_personal_org_model: Organization =
        serde_json::from_value(personal_org_value.clone())?;
    assert_eq!(
        human_personal_org_model.owner_principal_id,
        Some(human_new.id)
    );

    let password_secret = format!("Human-Password-{}!", unique("canary"));
    let password_credential_response = create_credential(
        addr,
        &admin_a_token,
        &human_new_external,
        &json!({
            "credential_kind": "password",
            "secret": password_secret,
            "expires_at": null,
        }),
        Some(&ascii_key("cred-password")),
    )
    .await?;
    password_credential_response.assert_status(201);
    assert!(!password_credential_response
        .text()
        .contains(&password_secret));
    assert!(!password_credential_response.text().contains("$argon2"));
    let password_credential: Credential = password_credential_response.parse();
    assert_eq!(
        password_credential.credential_kind,
        jixia_contracts::CredentialKind::Password
    );
    assert_eq!(
        password_credential.status,
        jixia_contracts::CredentialStatus::Active
    );
    let human_login = login(addr, &slug_a, &human_email_normalized, &password_secret).await?;
    human_login.assert_status(200);
    let human_login_session: AuthSessionResponse = human_login.parse();
    let human_token = human_login_session.access_token.clone();

    let admin_self_get = request(
        addr,
        "GET",
        &format!("/api/v1/principals/{admin_a_external}"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    admin_self_get.assert_status(200);
    let service_get = request(
        addr,
        "GET",
        &format!("/api/v1/principals/{service_external}"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    service_get.assert_status(200);
    let human_self = request(
        addr,
        "GET",
        &format!("/api/v1/principals/{human_new_external}"),
        Some(&human_token),
        None,
        None,
    )
    .await?;
    human_self.assert_status(200);
    let human_self_personal_org = request(
        addr,
        "GET",
        &format!("/api/v1/organizations/{human_personal_org_id}"),
        Some(&human_token),
        None,
        None,
    )
    .await?;
    human_self_personal_org.assert_status(200);

    let human_forbidden = request(
        addr,
        "GET",
        &format!("/api/v1/principals/{human_new_external}"),
        Some(&user_token),
        None,
        None,
    )
    .await?;
    human_forbidden.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "principal.read",
        "1",
    ])?;
    let prefix_mismatch = request(
        addr,
        "GET",
        &format!(
            "/api/v1/principals/{}",
            swapped_prefix(&human_new_external, "agt_")
        ),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    prefix_mismatch.assert_problem(404, ErrorCode::NotFound);
    let prefix_mismatch_agent = request(
        addr,
        "GET",
        &format!(
            "/api/v1/principals/{}",
            swapped_prefix(&agent_external, "usr_")
        ),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    prefix_mismatch_agent.assert_problem(404, ErrorCode::NotFound);
    let missing_principal = request(
        addr,
        "GET",
        &format!(
            "/api/v1/principals/{}",
            PrincipalId::new_v7(jixia_contracts::PrincipalKind::Human).to_external()
        ),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    missing_principal.assert_problem(404, ErrorCode::NotFound);

    let user_patch_other_principal = request(
        addr,
        "PATCH",
        &format!("/api/v1/principals/{human_new_external}"),
        Some(&user_token),
        None,
        Some(&json!({"display_name": "Hijacked"})),
    )
    .await?;
    user_patch_other_principal.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "principal.update",
        "1",
    ])?;
    let clear_email = request(
        addr,
        "PATCH",
        &format!("/api/v1/principals/{human_new_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"email": null})),
    )
    .await?;
    clear_email.assert_status(200);
    assert!(clear_email.json()["email"].is_null());
    let new_email = format!("wave1-human-updated-{}@example.com", unique("mail"));
    let set_email = request(
        addr,
        "PATCH",
        &format!("/api/v1/principals/{human_new_external}"),
        Some(&admin_a_token),
        Some(&ascii_key("principal-update")),
        Some(&json!({"email": new_email.to_uppercase(), "display_name": "Wave1 Human Updated"})),
    )
    .await?;
    set_email.assert_status(200);
    let updated_human: Principal = set_email.parse();
    assert_eq!(updated_human.email.as_deref(), Some(new_email.as_str()));
    assert_eq!(updated_human.display_name, "Wave1 Human Updated");
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "principal.updated",
        "principal",
        &human_new_external,
        "updated",
    ])?;
    let null_display = request(
        addr,
        "PATCH",
        &format!("/api/v1/principals/{human_new_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"display_name": null})),
    )
    .await?;
    null_display.assert_problem(400, ErrorCode::ValidationFailed);
    let bad_email = request(
        addr,
        "PATCH",
        &format!("/api/v1/principals/{agent_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"email": "not-an-email"})),
    )
    .await?;
    bad_email.assert_problem(400, ErrorCode::ValidationFailed);
    let self_patch = request(
        addr,
        "PATCH",
        &format!("/api/v1/principals/{human_new_external}"),
        Some(&human_token),
        None,
        Some(&json!({"display_name": "Wave1 Human Self Updated"})),
    )
    .await?;
    self_patch.assert_status(200);
    assert_eq!(
        self_patch.json()["display_name"],
        "Wave1 Human Self Updated"
    );

    let user_transition_principal = transition(
        addr,
        &user_token,
        &format!("/api/v1/principals/{agent_external}/transitions"),
        "suspended",
        None,
    )
    .await?;
    user_transition_principal.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "principal.transition",
        "1",
    ])?;
    let principal_unknown_status = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/principals/{agent_external}/transitions"),
        "unknown",
        None,
    )
    .await?;
    principal_unknown_status.assert_problem(400, ErrorCode::ValidationFailed);
    let agent_suspend = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/principals/{agent_external}/transitions"),
        "suspended",
        None,
    )
    .await?;
    agent_suspend.assert_status(200);
    let agent_activate = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/principals/{agent_external}/transitions"),
        "active",
        None,
    )
    .await?;
    agent_activate.assert_status(200);
    let agent_revoke = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/principals/{agent_external}/transitions"),
        "revoked",
        None,
    )
    .await?;
    agent_revoke.assert_status(200);
    let patch_revoked = request(
        addr,
        "PATCH",
        &format!("/api/v1/principals/{agent_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"display_name": "Revoked Update"})),
    )
    .await?;
    patch_revoked.assert_problem(409, ErrorCode::Conflict);
    let credential_revoked_principal = create_credential(
        addr,
        &admin_a_token,
        &agent_external,
        &json!({"credential_kind": "api_token", "secret": "never-used-canary"}),
        None,
    )
    .await?;
    credential_revoked_principal.assert_problem(409, ErrorCode::Conflict);
    let revive_revoked = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/principals/{agent_external}/transitions"),
        "active",
        None,
    )
    .await?;
    revive_revoked.assert_problem(409, ErrorCode::InvalidStateTransition);

    // Suspension keeps credentials; revocation cascades sessions, credentials and personal organization.
    let active_human_token = human_token;
    let suspend_human = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/principals/{human_new_external}/transitions"),
        "suspended",
        None,
    )
    .await?;
    suspend_human.assert_status(200);
    let me_after_suspend = request(
        addr,
        "GET",
        "/api/v1/auth/me",
        Some(&active_human_token),
        None,
        None,
    )
    .await?;
    me_after_suspend.assert_problem(401, ErrorCode::Unauthenticated);
    fixture(&[
        "verify-suspended-cascade",
        &tenant_a_external,
        &human_new_external,
    ])?;
    let suspended_login = login(addr, &slug_a, &new_email, &password_secret).await?;
    suspended_login.assert_problem(401, ErrorCode::Unauthenticated);
    let reactivate_human = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/principals/{human_new_external}/transitions"),
        "active",
        None,
    )
    .await?;
    reactivate_human.assert_status(200);
    let reactivated_login = login(addr, &slug_a, &new_email, &password_secret).await?;
    reactivated_login.assert_status(200);
    let reactivated_session: AuthSessionResponse = reactivated_login.parse();
    let reactivated_token = reactivated_session.access_token.clone();
    let second_credential = create_credential(
        addr,
        &reactivated_token,
        &human_new_external,
        &json!({
            "credential_kind": "api_token",
            "secret": format!("Human-Api-{}!", unique("canary")),
            "expires_at": "2030-01-01T00:00:00Z",
        }),
        Some(&ascii_key("cred-human-api")),
    )
    .await?;
    second_credential.assert_status(201);
    let second_credential_dto: Credential = second_credential.parse();
    assert_eq!(second_credential_dto.principal_id, human_new.id);
    let revoke_human = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/principals/{human_new_external}/transitions"),
        "revoked",
        None,
    )
    .await?;
    revoke_human.assert_status(200);
    assert_eq!(revoke_human.json()["status"], "revoked");
    let me_after_revoke = request(
        addr,
        "GET",
        "/api/v1/auth/me",
        Some(&reactivated_token),
        None,
        None,
    )
    .await?;
    me_after_revoke.assert_problem(401, ErrorCode::Unauthenticated);
    let login_after_revoke = login(addr, &slug_a, &new_email, &password_secret).await?;
    login_after_revoke.assert_problem(401, ErrorCode::Unauthenticated);
    fixture(&[
        "verify-human-revocation",
        &tenant_a_external,
        &human_new_external,
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "principal.transitioned",
        "principal",
        &human_new_external,
        "transitioned",
    ])?;
    let revoked_human_get = request(
        addr,
        "GET",
        &format!("/api/v1/principals/{human_new_external}"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    revoked_human_get.assert_status(200);
    assert_eq!(revoked_human_get.json()["status"], "revoked");
    let archived_personal_org_in_list = request(
        addr,
        "GET",
        "/api/v1/organizations",
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    archived_personal_org_in_list.assert_status(200);
    let personal_org_archived = archived_personal_org_in_list.json()["items"]
        .as_array()
        .ok_or("missing items")?
        .iter()
        .find(|item| item["id"].as_str() == Some(human_personal_org_id.as_str()))
        .ok_or("missing archived personal org")?
        .clone();
    assert_eq!(personal_org_archived["status"], "archived");

    // Credentials list/create/revoke behavior and negative paths.
    let user_credentials_list = request(
        addr,
        "GET",
        &format!("/api/v1/principals/{human_new_external}/credentials"),
        Some(&user_token),
        None,
        None,
    )
    .await?;
    user_credentials_list.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "credential.list",
        "1",
    ])?;
    let user_credentials_create = create_credential(
        addr,
        &user_token,
        &human_new_external,
        &json!({"credential_kind": "api_token", "secret": "forbidden-secret"}),
        None,
    )
    .await?;
    user_credentials_create.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "credential.create",
        "1",
    ])?;
    let user_credentials_revoke = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{human_new_external}/credentials/{}/revoke",
            password_credential.id.to_external()
        ),
        Some(&user_token),
        None,
        None,
    )
    .await?;
    user_credentials_revoke.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "credential.revoke",
        "1",
    ])?;

    let credentials_list = request(
        addr,
        "GET",
        &format!("/api/v1/principals/{human_new_external}/credentials"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    credentials_list.assert_status(200);
    let credentials_list_text = credentials_list.text();
    assert!(!credentials_list_text.contains("secret"));
    assert!(!credentials_list_text.contains("argon2"));
    let credentials_list_dto: ListResponse<Credential> = credentials_list.parse();
    assert_eq!(credentials_list_dto.items.len(), 2);
    assert!(credentials_list_dto.next_cursor.is_none());
    for credential in &credentials_list_dto.items {
        assert_eq!(
            credential.status,
            jixia_contracts::CredentialStatus::Revoked
        );
    }
    let credentials_prefix_mismatch = request(
        addr,
        "GET",
        &format!(
            "/api/v1/principals/{}/credentials",
            swapped_prefix(&human_new_external, "agt_")
        ),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    credentials_prefix_mismatch.assert_problem(404, ErrorCode::NotFound);
    let rc_prefix_mismatch = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{}/credentials/{}/revoke",
            swapped_prefix(&human_new_external, "agt_"),
            password_credential.id.to_external()
        ),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    rc_prefix_mismatch.assert_problem(404, ErrorCode::NotFound);

    let credential_owner_agent = create_principal(
        addr,
        &admin_a_token,
        &json!({"kind": "agent", "display_name": "Credential Agent"}),
        None,
    )
    .await?;
    credential_owner_agent.assert_status(201);
    let credential_agent: Principal = credential_owner_agent.parse();
    let credential_agent_external = credential_agent.id.to_external();
    let empty_secret = create_credential(
        addr,
        &admin_a_token,
        &credential_agent_external,
        &json!({"credential_kind": "api_token", "secret": ""}),
        None,
    )
    .await?;
    empty_secret.assert_problem(400, ErrorCode::ValidationFailed);
    let long_secret = create_credential(
        addr,
        &admin_a_token,
        &credential_agent_external,
        &json!({"credential_kind": "api_token", "secret": "s".repeat(1025)}),
        None,
    )
    .await?;
    long_secret.assert_problem(400, ErrorCode::ValidationFailed);
    let unknown_credential_kind = create_credential(
        addr,
        &admin_a_token,
        &credential_agent_external,
        &json!({"credential_kind": "unknown", "secret": "x"}),
        None,
    )
    .await?;
    unknown_credential_kind.assert_problem(400, ErrorCode::ValidationFailed);
    let credential_canary = format!("Credential-Canary-{}", unique("secret"));
    let created_credential = create_credential(
        addr,
        &admin_a_token,
        &credential_agent_external,
        &json!({"credential_kind": "service_key", "secret": credential_canary}),
        Some(&ascii_key("cred-create")),
    )
    .await?;
    created_credential.assert_status(201);
    assert!(!created_credential.text().contains(&credential_canary));
    let created_credential_dto: Credential = created_credential.parse();
    assert_eq!(
        created_credential_dto.status,
        jixia_contracts::CredentialStatus::Active
    );
    fixture(&[
        "verify-credential-argon2",
        &tenant_a_external,
        &created_credential_dto.id.to_external(),
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "credential.created",
        "credential",
        &created_credential_dto.id.to_external(),
        "created",
    ])?;
    let revoke_key = ascii_key("cred-revoke");
    let revoked_credential = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{credential_agent_external}/credentials/{}/revoke",
            created_credential_dto.id.to_external()
        ),
        Some(&admin_a_token),
        Some(&revoke_key),
        None,
    )
    .await?;
    revoked_credential.assert_status(200);
    let revoked_credential_dto: Credential = revoked_credential.parse();
    assert_eq!(
        revoked_credential_dto.status,
        jixia_contracts::CredentialStatus::Revoked
    );
    assert!(revoked_credential_dto.revoked_at.is_some());
    let replay_revoke = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{credential_agent_external}/credentials/{}/revoke",
            created_credential_dto.id.to_external()
        ),
        Some(&admin_a_token),
        Some(&revoke_key),
        None,
    )
    .await?;
    replay_revoke.assert_status(200);
    assert_eq!(replay_revoke.json(), revoked_credential.json());
    let revoke_again = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{credential_agent_external}/credentials/{}/revoke",
            created_credential_dto.id.to_external()
        ),
        Some(&admin_a_token),
        Some(&ascii_key("cred-revoke-second")),
        None,
    )
    .await?;
    revoke_again.assert_problem(409, ErrorCode::InvalidStateTransition);
    fixture(&[
        "verify-credential-status",
        &tenant_a_external,
        &created_credential_dto.id.to_external(),
        "revoked",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "credential.revoked",
        "credential",
        &created_credential_dto.id.to_external(),
        "revoked",
    ])?;
    let missing_credential_revoke = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{credential_agent_external}/credentials/{}/revoke",
            jixia_contracts::CredentialId::new_v7().to_external()
        ),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    missing_credential_revoke.assert_problem(404, ErrorCode::NotFound);

    // Spaces, policies and configuration endpoints.
    let org_spaces = create_org(
        addr,
        &admin_a_token,
        &unique("org-spaces"),
        "Spaces Org",
        None,
    )
    .await?;
    let org_spaces_external = org_spaces.id.to_external();
    let missing_org_space = create_space(
        addr,
        &admin_a_token,
        OrganizationId::new_v7(),
        &unique("space-missing-org"),
        "Missing Org Space",
        "private",
        None,
    )
    .await?;
    missing_org_space.assert_problem(404, ErrorCode::NotFound);
    let user_space_attempt = create_space(
        addr,
        &user_token,
        org_spaces.id,
        &unique("space-user-denied"),
        "User Denied Space",
        "private",
        None,
    )
    .await?;
    user_space_attempt.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "space.create",
        "1",
    ])?;

    let archived_org_for_space = create_org(
        addr,
        &admin_a_token,
        &unique("org-arch-space"),
        "Archived Org For Space",
        None,
    )
    .await?;
    let archive_org_response = transition(
        addr,
        &admin_a_token,
        &format!(
            "/api/v1/organizations/{}/transitions",
            archived_org_for_space.id.to_external()
        ),
        "archived",
        None,
    )
    .await?;
    archive_org_response.assert_status(200);
    let space_in_archived_org = create_space(
        addr,
        &admin_a_token,
        archived_org_for_space.id,
        &unique("space-arch-org"),
        "Space In Archived Org",
        "private",
        None,
    )
    .await?;
    space_in_archived_org.assert_problem(409, ErrorCode::Conflict);

    let space_private_response = create_space(
        addr,
        &admin_a_token,
        org_spaces.id,
        &unique("space-private"),
        "Private Space",
        "private",
        Some(&ascii_key("space-create")),
    )
    .await?;
    space_private_response.assert_status(201);
    let space_private: Space = space_private_response.parse();
    assert_eq!(space_private.status, jixia_contracts::SpaceStatus::Active);
    assert_eq!(
        space_private.visibility,
        jixia_contracts::Visibility::Private
    );
    assert!(space_private.deleted_at.is_none());
    let space_private_external = space_private.id.to_external();
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "space.created",
        "space",
        &space_private_external,
        "created",
    ])?;
    let duplicate_space_slug = create_space(
        addr,
        &admin_a_token,
        org_spaces.id,
        space_private.slug.as_str(),
        "Duplicate Space",
        "private",
        None,
    )
    .await?;
    duplicate_space_slug.assert_problem(409, ErrorCode::Conflict);
    let invalid_space_slug = create_space(
        addr,
        &admin_a_token,
        org_spaces.id,
        "INVALID SLUG",
        "Invalid Space",
        "private",
        None,
    )
    .await?;
    invalid_space_slug.assert_problem(400, ErrorCode::ValidationFailed);
    let space_public_response = create_space(
        addr,
        &admin_a_token,
        org_spaces.id,
        &unique("space-public"),
        "Public Space",
        "public",
        None,
    )
    .await?;
    space_public_response.assert_status(201);
    let space_public: Space = space_public_response.parse();
    let space_public_external = space_public.id.to_external();
    let space_org_response = create_space(
        addr,
        &admin_a_token,
        org_spaces.id,
        &unique("space-org-vis"),
        "Org Visible Space",
        "organization",
        None,
    )
    .await?;
    space_org_response.assert_status(201);
    let space_org: Space = space_org_response.parse();
    let space_org_external = space_org.id.to_external();

    let default_config = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_private_external}/configuration"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    default_config.assert_status(200);
    let default_config_dto: SpaceConfiguration = default_config.parse();
    assert_eq!(default_config_dto.version, 1);
    assert!(default_config_dto.require_approval_for_high_risk);
    assert!(!default_config_dto.allow_agent_autonomy);
    let user_get_config = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_private_external}/configuration"),
        Some(&user_token),
        None,
        None,
    )
    .await?;
    user_get_config.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "space_configuration.read",
        "1",
    ])?;
    let user_put_config = put_config(
        addr,
        &user_token,
        &space_private_external,
        1,
        false,
        false,
        None,
    )
    .await?;
    user_put_config.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "space_configuration.update",
        "1",
    ])?;
    let config_key = ascii_key("config-put");
    let config_body = json!({
        "version": 1,
        "require_approval_for_high_risk": false,
        "allow_agent_autonomy": true,
    });
    let put_config_response = request(
        addr,
        "PUT",
        &format!("/api/v1/spaces/{space_private_external}/configuration"),
        Some(&admin_a_token),
        Some(&config_key),
        Some(&config_body),
    )
    .await?;
    put_config_response.assert_status(200);
    let updated_config: SpaceConfiguration = put_config_response.parse();
    assert_eq!(updated_config.version, 2);
    assert!(!updated_config.require_approval_for_high_risk);
    assert!(updated_config.allow_agent_autonomy);
    let replay_config = request(
        addr,
        "PUT",
        &format!("/api/v1/spaces/{space_private_external}/configuration"),
        Some(&admin_a_token),
        Some(&config_key),
        Some(&config_body),
    )
    .await?;
    replay_config.assert_status(200);
    assert_eq!(replay_config.json(), put_config_response.json());
    let config_conflict = request(
        addr,
        "PUT",
        &format!("/api/v1/spaces/{space_private_external}/configuration"),
        Some(&admin_a_token),
        Some(&config_key),
        Some(&json!({
            "version": 1,
            "require_approval_for_high_risk": true,
            "allow_agent_autonomy": true,
        })),
    )
    .await?;
    config_conflict.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    let stale_config = put_config(
        addr,
        &admin_a_token,
        &space_private_external,
        1,
        true,
        false,
        None,
    )
    .await?;
    stale_config.assert_problem(412, ErrorCode::PreconditionFailed);
    let zero_version_config = put_config(
        addr,
        &admin_a_token,
        &space_private_external,
        0,
        true,
        false,
        None,
    )
    .await?;
    zero_version_config.assert_problem(400, ErrorCode::ValidationFailed);
    fixture(&[
        "verify-config-version",
        &tenant_a_external,
        &space_private_external,
        "2",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "space_configuration.updated",
        "space_configuration",
        &updated_config.id.to_external(),
        "updated",
    ])?;

    let space_update_key = ascii_key("space-update");
    let space_update_body = json!({"name": "Private Space Renamed"});
    let space_patch = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_private_external}"),
        Some(&admin_a_token),
        Some(&space_update_key),
        Some(&space_update_body),
    )
    .await?;
    space_patch.assert_status(200);
    assert_eq!(space_patch.json()["name"], "Private Space Renamed");
    let replay_space_patch = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_private_external}"),
        Some(&admin_a_token),
        Some(&space_update_key),
        Some(&space_update_body),
    )
    .await?;
    replay_space_patch.assert_status(200);
    assert_eq!(replay_space_patch.json(), space_patch.json());
    let space_patch_conflict = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_private_external}"),
        Some(&admin_a_token),
        Some(&space_update_key),
        Some(&json!({"name": "Different Space Name"})),
    )
    .await?;
    space_patch_conflict.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "space.updated",
        "space",
        &space_private_external,
        "updated",
    ])?;
    let user_patch_space = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_private_external}"),
        Some(&user_token),
        None,
        Some(&json!({"name": "Hijacked Space"})),
    )
    .await?;
    user_patch_space.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "space.update",
        "1",
    ])?;
    let space_slug_conflict = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_private_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"slug": space_public.slug.as_str()})),
    )
    .await?;
    space_slug_conflict.assert_problem(409, ErrorCode::Conflict);

    // Archived space metadata freeze with restore counterfactual.
    let space_archive_response = create_space(
        addr,
        &admin_a_token,
        org_spaces.id,
        &unique("space-archive"),
        "Archive Test Space",
        "private",
        None,
    )
    .await?;
    space_archive_response.assert_status(201);
    let space_archive: Space = space_archive_response.parse();
    let space_archive_external = space_archive.id.to_external();
    let archive_space = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/spaces/{space_archive_external}/transitions"),
        "archived",
        None,
    )
    .await?;
    archive_space.assert_status(200);
    let patch_archived_space = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_archive_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"name": "Archived Space Update"})),
    )
    .await?;
    patch_archived_space.assert_problem(409, ErrorCode::Conflict);
    let restore_space = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/spaces/{space_archive_external}/transitions"),
        "active",
        None,
    )
    .await?;
    restore_space.assert_status(200);
    let patch_restored_space = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_archive_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"name": "Restored Space Updated"})),
    )
    .await?;
    patch_restored_space.assert_status(200);

    // Visibility matrix (D2) and cross-principal space denial with counterfactuals.
    let user_get_private = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_private_external}"),
        Some(&user_token),
        None,
        None,
    )
    .await?;
    user_get_private.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "space.read",
        "1",
    ])?;
    let admin_get_private = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_private_external}"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    admin_get_private.assert_status(200);
    let user_get_public = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_public_external}"),
        Some(&user_token),
        None,
        None,
    )
    .await?;
    user_get_public.assert_status(200);
    let user_get_org_visibility = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_org_external}"),
        Some(&user_token),
        None,
        None,
    )
    .await?;
    user_get_org_visibility.assert_problem(403, ErrorCode::Forbidden);
    let admin_get_org_visibility = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_org_external}"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    admin_get_org_visibility.assert_status(200);
    let user_own_space_response = create_space(
        addr,
        &user_token,
        org_user.id,
        &unique("space-user-own"),
        "User Own Private Space",
        "private",
        None,
    )
    .await?;
    user_own_space_response.assert_status(201);
    let user_own_space: Space = user_own_space_response.parse();
    let user_own_space_external = user_own_space.id.to_external();
    let user_get_own_private = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{user_own_space_external}"),
        Some(&user_token),
        None,
        None,
    )
    .await?;
    user_get_own_private.assert_status(200);
    let admin_get_user_private = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{user_own_space_external}"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    admin_get_user_private.assert_status(200);

    let user_space_list =
        request(addr, "GET", "/api/v1/spaces", Some(&user_token), None, None).await?;
    user_space_list.assert_status(200);
    let user_space_ids: HashSet<String> = user_space_list.json()["items"]
        .as_array()
        .ok_or("missing items")?
        .iter()
        .filter_map(|item| item["id"].as_str().map(str::to_owned))
        .collect();
    assert!(user_space_ids.contains(&space_public_external));
    assert!(user_space_ids.contains(&user_own_space_external));
    assert!(!user_space_ids.contains(&space_private_external));
    assert!(!user_space_ids.contains(&space_org_external));

    // Policies CRUD and target/capability validation.
    let policy_response = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_private_external}/policies"),
        Some(&admin_a_token),
        Some(&ascii_key("policy-create")),
        Some(&json!({
            "effect": "allow",
            "principal_id": user_external,
            "principal_kind": "human",
            "capability_id": "space.content.read",
        })),
    )
    .await?;
    policy_response.assert_status(201);
    let policy: SpacePolicy = policy_response.parse();
    assert_eq!(policy.principal_id, Some(user_id));
    assert_eq!(
        policy.principal_kind,
        Some(jixia_contracts::PrincipalKind::Human)
    );
    assert_eq!(policy.capability_id.as_str(), "space.content.read");
    let policy_external = policy.id.to_external();
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "space_policy.created",
        "space_policy",
        &policy_external,
        "created",
    ])?;
    let policy_kind_mismatch = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_private_external}/policies"),
        Some(&admin_a_token),
        None,
        Some(&json!({
            "effect": "allow",
            "principal_id": user_external,
            "principal_kind": "agent",
            "capability_id": "space.content.read",
        })),
    )
    .await?;
    policy_kind_mismatch.assert_problem(400, ErrorCode::ValidationFailed);
    let policy_missing_principal = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_private_external}/policies"),
        Some(&admin_a_token),
        None,
        Some(&json!({
            "effect": "deny",
            "principal_id": PrincipalId::new_v7(jixia_contracts::PrincipalKind::Agent).to_external(),
            "principal_kind": "agent",
            "capability_id": "space.content.write",
        })),
    )
    .await?;
    policy_missing_principal.assert_problem(404, ErrorCode::NotFound);
    let policy_prefix_mismatch = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_private_external}/policies"),
        Some(&admin_a_token),
        None,
        Some(&json!({
            "effect": "deny",
            "principal_id": swapped_prefix(&user_external, "agt_"),
            "principal_kind": "agent",
            "capability_id": "space.content.write",
        })),
    )
    .await?;
    policy_prefix_mismatch.assert_problem(404, ErrorCode::NotFound);
    let policy_bad_capability = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_private_external}/policies"),
        Some(&admin_a_token),
        None,
        Some(&json!({
            "effect": "allow",
            "capability_id": "space.content",
        })),
    )
    .await?;
    policy_bad_capability.assert_problem(400, ErrorCode::ValidationFailed);
    let policy_kind_only_response = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_private_external}/policies"),
        Some(&admin_a_token),
        None,
        Some(&json!({
            "effect": "require_approval",
            "principal_kind": "agent",
            "capability_id": "space.content.write",
        })),
    )
    .await?;
    policy_kind_only_response.assert_status(201);
    let policy_kind_only: SpacePolicy = policy_kind_only_response.parse();
    assert!(policy_kind_only.principal_id.is_none());
    assert_eq!(
        policy_kind_only.principal_kind,
        Some(jixia_contracts::PrincipalKind::Agent)
    );
    let user_list_policies = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_private_external}/policies"),
        Some(&user_token),
        None,
        None,
    )
    .await?;
    user_list_policies.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "space_policy.list",
        "1",
    ])?;
    let user_create_policy = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_private_external}/policies"),
        Some(&user_token),
        None,
        Some(&json!({"effect": "deny", "capability_id": "space.content.read"})),
    )
    .await?;
    user_create_policy.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "space_policy.create",
        "1",
    ])?;
    let user_update_policy = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_private_external}/policies/{policy_external}"),
        Some(&user_token),
        None,
        Some(&json!({"effect": "deny"})),
    )
    .await?;
    user_update_policy.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "space_policy.update",
        "1",
    ])?;

    let policy_update_response = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_private_external}/policies/{policy_external}"),
        Some(&admin_a_token),
        Some(&ascii_key("policy-update")),
        Some(&json!({
            "effect": "deny",
            "principal_kind": null,
            "capability_id": "space.content.write",
        })),
    )
    .await?;
    policy_update_response.assert_status(200);
    let updated_policy: SpacePolicy = policy_update_response.parse();
    assert_eq!(updated_policy.effect, jixia_contracts::PolicyEffect::Deny);
    assert_eq!(updated_policy.principal_id, Some(user_id));
    assert!(updated_policy.principal_kind.is_none());
    assert_eq!(updated_policy.capability_id.as_str(), "space.content.write");
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "space_policy.updated",
        "space_policy",
        &policy_external,
        "updated",
    ])?;
    let policy_merged_mismatch = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_private_external}/policies/{policy_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"principal_kind": "agent"})),
    )
    .await?;
    policy_merged_mismatch.assert_problem(400, ErrorCode::ValidationFailed);
    let clear_policy_target = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_private_external}/policies/{policy_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"principal_id": null, "principal_kind": null})),
    )
    .await?;
    clear_policy_target.assert_status(200);
    assert!(clear_policy_target
        .json()
        .get("principal_id")
        .is_some_and(Value::is_null));
    let policy_new_missing_principal = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_private_external}/policies/{policy_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"principal_id": PrincipalId::new_v7(jixia_contracts::PrincipalKind::Human).to_external()})),
    )
    .await?;
    policy_new_missing_principal.assert_problem(404, ErrorCode::NotFound);
    let other_space = create_space(
        addr,
        &admin_a_token,
        org_spaces.id,
        &unique("space-policy-other"),
        "Policy Other Space",
        "private",
        None,
    )
    .await?;
    other_space.assert_status(201);
    let other_space_model: Space = other_space.parse();
    let other_policy_response = request(
        addr,
        "POST",
        &format!(
            "/api/v1/spaces/{}/policies",
            other_space_model.id.to_external()
        ),
        Some(&admin_a_token),
        None,
        Some(&json!({"effect": "allow", "capability_id": "space.content.read"})),
    )
    .await?;
    other_policy_response.assert_status(201);
    let other_policy: SpacePolicy = other_policy_response.parse();
    let wrong_space_policy = request(
        addr,
        "PATCH",
        &format!(
            "/api/v1/spaces/{space_private_external}/policies/{}",
            other_policy.id.to_external()
        ),
        Some(&admin_a_token),
        None,
        Some(&json!({"effect": "deny"})),
    )
    .await?;
    wrong_space_policy.assert_problem(404, ErrorCode::NotFound);
    let policies_list = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_private_external}/policies"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    policies_list.assert_status(200);
    let policies_list_dto: ListResponse<SpacePolicy> = policies_list.parse();
    assert_valid_space_policy_ids(&policies_list_dto, std::slice::from_ref(&policy_external));

    // Deleted space terminal state and slug retention.
    let space_delete_response = create_space(
        addr,
        &admin_a_token,
        org_spaces.id,
        &unique("space-delete-me"),
        "Delete Me Space",
        "private",
        None,
    )
    .await?;
    space_delete_response.assert_status(201);
    let space_delete: Space = space_delete_response.parse();
    let space_delete_external = space_delete.id.to_external();
    let deleted_policy_response = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_delete_external}/policies"),
        Some(&admin_a_token),
        None,
        Some(&json!({"effect": "allow", "capability_id": "space.content.read"})),
    )
    .await?;
    deleted_policy_response.assert_status(201);
    let deleted_policy: SpacePolicy = deleted_policy_response.parse();
    let delete_space = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/spaces/{space_delete_external}/transitions"),
        "deleted",
        None,
    )
    .await?;
    delete_space.assert_status(200);
    assert_eq!(delete_space.json()["status"], "deleted");
    assert!(delete_space.json()["deleted_at"].is_string());
    fixture(&[
        "verify-space-deleted",
        &tenant_a_external,
        &space_delete_external,
        space_delete.slug.as_str(),
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "space.transitioned",
        "space",
        &space_delete_external,
        "transitioned",
    ])?;
    let spaces_after_delete = request(
        addr,
        "GET",
        "/api/v1/spaces",
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    spaces_after_delete.assert_status(200);
    assert!(!spaces_after_delete.json()["items"]
        .as_array()
        .ok_or("missing items")?
        .iter()
        .any(|item| item["id"].as_str() == Some(space_delete_external.as_str())));
    let get_deleted_space = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_delete_external}"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    get_deleted_space.assert_problem(404, ErrorCode::NotFound);
    let patch_deleted_space = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_delete_external}"),
        Some(&admin_a_token),
        None,
        Some(&json!({"name": "Deleted Space Update"})),
    )
    .await?;
    patch_deleted_space.assert_problem(404, ErrorCode::NotFound);
    let list_deleted_policies = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_delete_external}/policies"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    list_deleted_policies.assert_problem(404, ErrorCode::NotFound);
    let create_deleted_policy = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_delete_external}/policies"),
        Some(&admin_a_token),
        None,
        Some(&json!({"effect": "allow", "capability_id": "space.content.read"})),
    )
    .await?;
    create_deleted_policy.assert_problem(404, ErrorCode::NotFound);
    let patch_deleted_policy = request(
        addr,
        "PATCH",
        &format!(
            "/api/v1/spaces/{space_delete_external}/policies/{}",
            deleted_policy.id.to_external()
        ),
        Some(&admin_a_token),
        None,
        Some(&json!({"effect": "deny"})),
    )
    .await?;
    patch_deleted_policy.assert_problem(404, ErrorCode::NotFound);
    let get_deleted_config = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_delete_external}/configuration"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    get_deleted_config.assert_problem(404, ErrorCode::NotFound);
    let put_deleted_config = put_config(
        addr,
        &admin_a_token,
        &space_delete_external,
        1,
        true,
        false,
        None,
    )
    .await?;
    put_deleted_config.assert_problem(404, ErrorCode::NotFound);
    let recreate_deleted_slug = create_space(
        addr,
        &admin_a_token,
        org_spaces.id,
        space_delete.slug.as_str(),
        "Recreated Space",
        "private",
        None,
    )
    .await?;
    recreate_deleted_slug.assert_problem(409, ErrorCode::Conflict);
    let revive_deleted_space = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/spaces/{space_delete_external}/transitions"),
        "active",
        None,
    )
    .await?;
    revive_deleted_space.assert_problem(409, ErrorCode::InvalidStateTransition);
    let non_manager_deleted_space = transition(
        addr,
        &user_token,
        &format!("/api/v1/spaces/{space_delete_external}/transitions"),
        "active",
        None,
    )
    .await?;
    non_manager_deleted_space.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-audit-deny",
        &tenant_a_external,
        &user_external,
        "space.transition",
        "1",
    ])?;
    let counterfactual_create_space = create_space(
        addr,
        &admin_a_token,
        org_spaces.id,
        &unique("space-after-delete"),
        "Space After Delete",
        "private",
        None,
    )
    .await?;
    counterfactual_create_space.assert_status(201);

    let unknown_space_transition = transition(
        addr,
        &admin_a_token,
        &format!("/api/v1/spaces/{space_archive_external}/transitions"),
        "unknown",
        None,
    )
    .await?;
    unknown_space_transition.assert_problem(400, ErrorCode::ValidationFailed);

    // Cross-tenant isolation (Tenant B admin cannot see or mutate Tenant A resources).
    let cross_tenant_cases: Vec<(&str, String, Option<Value>)> = vec![
        (
            "GET",
            format!("/api/v1/organizations/{org_spaces_external}"),
            None,
        ),
        (
            "PATCH",
            format!("/api/v1/organizations/{org_spaces_external}"),
            Some(json!({"name": "Cross Tenant"})),
        ),
        (
            "POST",
            format!("/api/v1/organizations/{org_spaces_external}/transitions"),
            Some(json!({"to_status": "suspended"})),
        ),
        ("GET", format!("/api/v1/principals/{user_external}"), None),
        (
            "PATCH",
            format!("/api/v1/principals/{user_external}"),
            Some(json!({"display_name": "Cross Tenant"})),
        ),
        (
            "POST",
            format!("/api/v1/principals/{user_external}/transitions"),
            Some(json!({"to_status": "suspended"})),
        ),
        (
            "GET",
            format!("/api/v1/principals/{user_external}/credentials"),
            None,
        ),
        (
            "POST",
            format!("/api/v1/principals/{user_external}/credentials"),
            Some(json!({"credential_kind": "api_token", "secret": "cross-tenant"})),
        ),
        (
            "POST",
            format!(
                "/api/v1/principals/{user_external}/credentials/{}/revoke",
                password_credential.id.to_external()
            ),
            None,
        ),
        (
            "GET",
            format!("/api/v1/spaces/{space_private_external}"),
            None,
        ),
        (
            "PATCH",
            format!("/api/v1/spaces/{space_private_external}"),
            Some(json!({"name": "Cross Tenant"})),
        ),
        (
            "POST",
            format!("/api/v1/spaces/{space_private_external}/transitions"),
            Some(json!({"to_status": "archived"})),
        ),
        (
            "GET",
            format!("/api/v1/spaces/{space_private_external}/policies"),
            None,
        ),
        (
            "POST",
            format!("/api/v1/spaces/{space_private_external}/policies"),
            Some(json!({"effect": "deny", "capability_id": "space.content.read"})),
        ),
        (
            "PATCH",
            format!("/api/v1/spaces/{space_private_external}/policies/{policy_external}"),
            Some(json!({"effect": "allow"})),
        ),
        (
            "GET",
            format!("/api/v1/spaces/{space_private_external}/configuration"),
            None,
        ),
        (
            "PUT",
            format!("/api/v1/spaces/{space_private_external}/configuration"),
            Some(json!({
                "version": 2,
                "require_approval_for_high_risk": true,
                "allow_agent_autonomy": false,
            })),
        ),
    ];
    for (method, path, body) in &cross_tenant_cases {
        let response = request(
            addr,
            method,
            path,
            Some(&admin_b_token),
            None,
            body.as_ref(),
        )
        .await?;
        response.assert_problem(404, ErrorCode::NotFound);
    }
    let tenant_b_self = request(
        addr,
        "GET",
        "/api/v1/tenant",
        Some(&admin_b_token),
        None,
        None,
    )
    .await?;
    tenant_b_self.assert_status(200);
    assert_eq!(tenant_b_self.json()["id"], tenant_b_external);
    for path in [
        "/api/v1/organizations",
        "/api/v1/principals",
        "/api/v1/spaces",
    ] {
        let response = request(addr, "GET", path, Some(&admin_b_token), None, None).await?;
        response.assert_status(200);
        let text = response.text();
        assert!(!text.contains(&tenant_a_external));
        assert!(!text.contains(&org_spaces_external));
        assert!(!text.contains(&user_external));
        assert!(!text.contains(&space_private_external));
    }

    // Tenant B counterfactual: same endpoints succeed against Tenant B resources.
    let org_b = create_org(addr, &admin_b_token, &unique("org-b"), "Tenant B Org", None).await?;
    let org_b_external = org_b.id.to_external();
    let get_org_b = request(
        addr,
        "GET",
        &format!("/api/v1/organizations/{org_b_external}"),
        Some(&admin_b_token),
        None,
        None,
    )
    .await?;
    get_org_b.assert_status(200);
    let patch_org_b = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_b_external}"),
        Some(&admin_b_token),
        None,
        Some(&json!({"name": "Tenant B Org Updated"})),
    )
    .await?;
    patch_org_b.assert_status(200);
    let principal_b_response = create_principal(
        addr,
        &admin_b_token,
        &json!({"kind": "service", "display_name": "Tenant B Service"}),
        None,
    )
    .await?;
    principal_b_response.assert_status(201);
    let principal_b: Principal = principal_b_response.parse();
    let principal_b_external = principal_b.id.to_external();
    let get_principal_b = request(
        addr,
        "GET",
        &format!("/api/v1/principals/{principal_b_external}"),
        Some(&admin_b_token),
        None,
        None,
    )
    .await?;
    get_principal_b.assert_status(200);
    let patch_principal_b = request(
        addr,
        "PATCH",
        &format!("/api/v1/principals/{principal_b_external}"),
        Some(&admin_b_token),
        None,
        Some(&json!({"display_name": "Tenant B Service Updated"})),
    )
    .await?;
    patch_principal_b.assert_status(200);
    let credential_b_response = create_credential(
        addr,
        &admin_b_token,
        &principal_b_external,
        &json!({"credential_kind": "api_token", "secret": "tenant-b-secret-canary"}),
        None,
    )
    .await?;
    credential_b_response.assert_status(201);
    let credential_b: Credential = credential_b_response.parse();
    let credentials_b = request(
        addr,
        "GET",
        &format!("/api/v1/principals/{principal_b_external}/credentials"),
        Some(&admin_b_token),
        None,
        None,
    )
    .await?;
    credentials_b.assert_status(200);
    let revoke_credential_b = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{principal_b_external}/credentials/{}/revoke",
            credential_b.id.to_external()
        ),
        Some(&admin_b_token),
        None,
        None,
    )
    .await?;
    revoke_credential_b.assert_status(200);
    let space_b_response = create_space(
        addr,
        &admin_b_token,
        org_b.id,
        &unique("space-b"),
        "Tenant B Space",
        "private",
        None,
    )
    .await?;
    space_b_response.assert_status(201);
    let space_b: Space = space_b_response.parse();
    let space_b_external = space_b.id.to_external();
    let get_space_b = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_b_external}"),
        Some(&admin_b_token),
        None,
        None,
    )
    .await?;
    get_space_b.assert_status(200);
    let patch_space_b = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_b_external}"),
        Some(&admin_b_token),
        None,
        Some(&json!({"name": "Tenant B Space Updated"})),
    )
    .await?;
    patch_space_b.assert_status(200);
    let transition_space_b = transition(
        addr,
        &admin_b_token,
        &format!("/api/v1/spaces/{space_b_external}/transitions"),
        "archived",
        None,
    )
    .await?;
    transition_space_b.assert_status(200);
    let policy_b_response = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_b_external}/policies"),
        Some(&admin_b_token),
        None,
        Some(&json!({"effect": "allow", "capability_id": "space.content.read"})),
    )
    .await?;
    policy_b_response.assert_status(201);
    let policy_b: SpacePolicy = policy_b_response.parse();
    let policies_b = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_b_external}/policies"),
        Some(&admin_b_token),
        None,
        None,
    )
    .await?;
    policies_b.assert_status(200);
    let patch_policy_b = request(
        addr,
        "PATCH",
        &format!(
            "/api/v1/spaces/{space_b_external}/policies/{}",
            policy_b.id.to_external()
        ),
        Some(&admin_b_token),
        None,
        Some(&json!({"effect": "deny"})),
    )
    .await?;
    patch_policy_b.assert_status(200);
    let get_config_b = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_b_external}/configuration"),
        Some(&admin_b_token),
        None,
        None,
    )
    .await?;
    get_config_b.assert_status(200);
    let put_config_b = put_config(
        addr,
        &admin_b_token,
        &space_b_external,
        1,
        false,
        true,
        None,
    )
    .await?;
    put_config_b.assert_status(200);

    // Pagination: create 25+ rows per list endpoint and traverse with limit=7.
    let mut org_ids: Vec<String> = Vec::new();
    for index in 0..25 {
        let org = create_org(
            addr,
            &admin_a_token,
            &unique(&format!("org-page-{index}")),
            &format!("Paged Org {index}"),
            None,
        )
        .await?;
        org_ids.push(org.id.to_external());
    }
    let mut principal_ids: Vec<String> = Vec::new();
    for index in 0..25 {
        let response = create_principal(
            addr,
            &admin_a_token,
            &json!({"kind": "agent", "display_name": format!("Paged Agent {index}")}),
            None,
        )
        .await?;
        response.assert_status(201);
        let principal: Principal = response.parse();
        principal_ids.push(principal.id.to_external());
    }
    let mut space_ids: Vec<String> = Vec::new();
    for index in 0..25 {
        let response = create_space(
            addr,
            &admin_a_token,
            org_spaces.id,
            &unique(&format!("space-page-{index}")),
            &format!("Paged Space {index}"),
            "private",
            None,
        )
        .await?;
        response.assert_status(201);
        let space: Space = response.parse();
        space_ids.push(space.id.to_external());
    }
    let pagination_space_response = create_space(
        addr,
        &admin_a_token,
        org_spaces.id,
        &unique("space-policy-page"),
        "Policy Paging Space",
        "private",
        None,
    )
    .await?;
    pagination_space_response.assert_status(201);
    let pagination_space: Space = pagination_space_response.parse();
    let pagination_space_external = pagination_space.id.to_external();
    let first_paged_policy = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{pagination_space_external}/policies"),
        Some(&admin_a_token),
        None,
        Some(&json!({
            "effect": "allow",
            "capability_id": "space.content.read",
        })),
    )
    .await?;
    first_paged_policy.assert_status(201);
    let first_paged_policy: SpacePolicy = first_paged_policy.parse();
    let mut policy_ids: Vec<String> = vec![first_paged_policy.id.to_external()];
    for index in 0..25 {
        let response = request(
            addr,
            "POST",
            &format!("/api/v1/spaces/{pagination_space_external}/policies"),
            Some(&admin_a_token),
            None,
            Some(&json!({
                "effect": "allow",
                "capability_id": if index % 2 == 0 { "space.content.read" } else { "space.content.write" },
            })),
        )
        .await?;
        response.assert_status(201);
        let policy: SpacePolicy = response.parse();
        policy_ids.push(policy.id.to_external());
    }
    let pagination_principal_response = create_principal(
        addr,
        &admin_a_token,
        &json!({"kind": "agent", "display_name": "Credential Paging Agent"}),
        None,
    )
    .await?;
    pagination_principal_response.assert_status(201);
    let pagination_principal: Principal = pagination_principal_response.parse();
    let pagination_principal_external = pagination_principal.id.to_external();
    let mut credential_ids: Vec<String> = Vec::new();
    for index in 0..25 {
        let response = create_credential(
            addr,
            &admin_a_token,
            &pagination_principal_external,
            &json!({"credential_kind": "api_token", "secret": format!("paging-secret-{index}")}),
            None,
        )
        .await?;
        response.assert_status(201);
        let credential: Credential = response.parse();
        credential_ids.push(credential.id.to_external());
    }

    let paged_orgs = paginate_all(addr, &admin_a_token, "/api/v1/organizations").await?;
    assert_page_invariants(&paged_orgs, &org_ids);
    let paged_principals = paginate_all(addr, &admin_a_token, "/api/v1/principals").await?;
    assert_page_invariants(&paged_principals, &principal_ids);
    let paged_spaces = paginate_all(addr, &admin_a_token, "/api/v1/spaces").await?;
    assert_page_invariants(&paged_spaces, &space_ids);
    let paged_policies = paginate_all(
        addr,
        &admin_a_token,
        &format!("/api/v1/spaces/{pagination_space_external}/policies"),
    )
    .await?;
    assert_page_invariants(&paged_policies, &policy_ids);
    let paged_credentials = paginate_all(
        addr,
        &admin_a_token,
        &format!("/api/v1/principals/{pagination_principal_external}/credentials"),
    )
    .await?;
    assert_page_invariants(&paged_credentials, &credential_ids);

    let default_page = request(
        addr,
        "GET",
        "/api/v1/organizations",
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    default_page.assert_status(200);
    let default_page_value = default_page.json();
    assert_eq!(
        default_page_value["items"]
            .as_array()
            .ok_or("missing items")?
            .len(),
        20
    );
    assert!(default_page_value["next_cursor"].is_string());

    let first_org_page = request(
        addr,
        "GET",
        "/api/v1/organizations?limit=7",
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    first_org_page.assert_status(200);
    let first_org_cursor = first_org_page.json()["next_cursor"]
        .as_str()
        .ok_or("missing first page cursor")?
        .to_owned();
    let tampered_cursor = format!("{}!", &first_org_cursor[..first_org_cursor.len() - 1]);
    let tampered = request(
        addr,
        "GET",
        &format!("/api/v1/organizations?limit=7&cursor={tampered_cursor}"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    tampered.assert_problem(400, ErrorCode::ValidationFailed);
    let padded = request(
        addr,
        "GET",
        &format!("/api/v1/organizations?limit=7&cursor={first_org_cursor}="),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    padded.assert_problem(400, ErrorCode::ValidationFailed);
    let cross_entity_cursor = request(
        addr,
        "GET",
        &format!("/api/v1/spaces?limit=7&cursor={first_org_cursor}"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    cross_entity_cursor.assert_problem(400, ErrorCode::ValidationFailed);
    let cross_entity_principal = request(
        addr,
        "GET",
        &format!("/api/v1/principals?limit=7&cursor={first_org_cursor}"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    cross_entity_principal.assert_problem(400, ErrorCode::ValidationFailed);
    let long_cursor = format!("cursor={}", "A".repeat(257));
    for query in [
        "limit=0".to_owned(),
        "limit=101".to_owned(),
        "limit=-1".to_owned(),
        "limit=abc".to_owned(),
        "limit=".to_owned(),
        "limit=7&limit=7".to_owned(),
        "unknown=value".to_owned(),
        "cursor=".to_owned(),
        long_cursor,
        "cursor=not-a-cursor".to_owned(),
    ] {
        let target = format!("/api/v1/organizations?{query}");
        let response = request(addr, "GET", &target, Some(&admin_a_token), None, None).await?;
        response.assert_problem(400, ErrorCode::ValidationFailed);
    }
    let invalid_policy_query =
        format!("/api/v1/spaces/{space_private_external}/policies?unknown=1");
    for path in [
        "/api/v1/principals?limit=0".to_owned(),
        "/api/v1/spaces?limit=101".to_owned(),
        invalid_policy_query,
    ] {
        let response = request(addr, "GET", &path, Some(&admin_a_token), None, None).await?;
        response.assert_problem(400, ErrorCode::ValidationFailed);
    }

    // Idempotency protections: cross-target path binding, empty-body revoke, actor binding.
    let org_one = create_org(
        addr,
        &admin_a_token,
        &unique("org-idem-one"),
        "Idem Org One",
        None,
    )
    .await?;
    let org_two = create_org(
        addr,
        &admin_a_token,
        &unique("org-idem-two"),
        "Idem Org Two",
        None,
    )
    .await?;
    let org_one_external = org_one.id.to_external();
    let org_two_external = org_two.id.to_external();
    let cross_target_key = ascii_key("cross-target");
    let first_target = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_one_external}"),
        Some(&admin_a_token),
        Some(&cross_target_key),
        Some(&json!({"name": "Cross Target Updated"})),
    )
    .await?;
    first_target.assert_status(200);
    let second_target = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_two_external}"),
        Some(&admin_a_token),
        Some(&cross_target_key),
        Some(&json!({"name": "Cross Target Updated"})),
    )
    .await?;
    second_target.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    let org_two_after = request(
        addr,
        "GET",
        &format!("/api/v1/organizations/{org_two_external}"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    org_two_after.assert_status(200);
    assert_eq!(org_two_after.json()["name"], "Idem Org Two");

    let revoke_principal = create_principal(
        addr,
        &admin_a_token,
        &json!({"kind": "agent", "display_name": "Revoke Paging Agent"}),
        None,
    )
    .await?;
    revoke_principal.assert_status(201);
    let revoke_principal: Principal = revoke_principal.parse();
    let revoke_principal_external = revoke_principal.id.to_external();
    let cred_one_response = create_credential(
        addr,
        &admin_a_token,
        &revoke_principal_external,
        &json!({"credential_kind": "api_token", "secret": "revoke-one-secret"}),
        None,
    )
    .await?;
    cred_one_response.assert_status(201);
    let cred_one: Credential = cred_one_response.parse();
    let cred_two_response = create_credential(
        addr,
        &admin_a_token,
        &revoke_principal_external,
        &json!({"credential_kind": "api_token", "secret": "revoke-two-secret"}),
        None,
    )
    .await?;
    cred_two_response.assert_status(201);
    let cred_two: Credential = cred_two_response.parse();
    let shared_revoke_key = ascii_key("shared-revoke");
    let revoke_first = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{revoke_principal_external}/credentials/{}/revoke",
            cred_one.id.to_external()
        ),
        Some(&admin_a_token),
        Some(&shared_revoke_key),
        None,
    )
    .await?;
    revoke_first.assert_status(200);
    let revoke_second_same_key = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{revoke_principal_external}/credentials/{}/revoke",
            cred_two.id.to_external()
        ),
        Some(&admin_a_token),
        Some(&shared_revoke_key),
        None,
    )
    .await?;
    revoke_second_same_key.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    fixture(&[
        "verify-credential-status",
        &tenant_a_external,
        &cred_two.id.to_external(),
        "active",
    ])?;
    let revoke_second_new_key = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{revoke_principal_external}/credentials/{}/revoke",
            cred_two.id.to_external()
        ),
        Some(&admin_a_token),
        Some(&ascii_key("revoke-two-new")),
        None,
    )
    .await?;
    revoke_second_new_key.assert_status(200);

    let self_credential_response = create_credential(
        addr,
        &user_token,
        &user_external,
        &json!({"credential_kind": "api_token", "secret": "self-revoke-secret"}),
        None,
    )
    .await?;
    self_credential_response.assert_status(201);
    let self_credential: Credential = self_credential_response.parse();
    let actor_revoke_key = ascii_key("actor-revoke");
    let admin_revokes_self_credential = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{user_external}/credentials/{}/revoke",
            self_credential.id.to_external()
        ),
        Some(&admin_a_token),
        Some(&actor_revoke_key),
        None,
    )
    .await?;
    admin_revokes_self_credential.assert_status(200);
    let self_revokes_same_key = request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{user_external}/credentials/{}/revoke",
            self_credential.id.to_external()
        ),
        Some(&user_token),
        Some(&actor_revoke_key),
        None,
    )
    .await?;
    self_revokes_same_key.assert_problem(409, ErrorCode::IdempotencyKeyConflict);

    // Concurrent optimistic lock: exactly one winner on version=1 among 16 contenders.
    let concurrent_space_response = create_space(
        addr,
        &admin_a_token,
        org_spaces.id,
        &unique("space-concurrent"),
        "Concurrent Config Space",
        "private",
        None,
    )
    .await?;
    concurrent_space_response.assert_status(201);
    let concurrent_space: Space = concurrent_space_response.parse();
    let concurrent_space_external = concurrent_space.id.to_external();
    let workers = 16usize;
    let barrier = Arc::new(Barrier::new(workers));
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let barrier = Arc::clone(&barrier);
        let token = admin_a_token.clone();
        let path = format!("/api/v1/spaces/{concurrent_space_external}/configuration");
        let payload = serde_json::to_vec(&json!({
            "version": 1,
            "require_approval_for_high_risk": true,
            "allow_agent_autonomy": true,
        }))?;
        handles.push(std::thread::spawn(move || -> TestResult<HttpResponse> {
            let authorization = format!("Bearer {token}");
            barrier.wait();
            send_sync(
                addr,
                "PUT",
                &path,
                &[
                    ("Authorization", authorization.as_str()),
                    ("Content-Type", "application/json"),
                ],
                Some(&payload),
            )
        }));
    }
    let mut successes = Vec::new();
    let mut preconditions = 0usize;
    for handle in handles {
        let response = handle.join().map_err(|_| "concurrent worker panicked")??;
        match response.status {
            200 => {
                let value: Value = response.parse();
                assert_eq!(value["version"], 2);
                successes.push(value);
            }
            412 => {
                response.assert_problem(412, ErrorCode::PreconditionFailed);
                preconditions += 1;
            }
            other => {
                return Err(format!(
                    "unexpected concurrent status {other}, body={}",
                    response.text()
                )
                .into())
            }
        }
    }
    assert_eq!(successes.len(), 1);
    assert_eq!(preconditions, workers - 1);
    fixture(&[
        "verify-config-version",
        &tenant_a_external,
        &concurrent_space_external,
        "2",
    ])?;

    // Outbox and allowed audit coverage for all PR-1 write event families.
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "organization.created",
        "organization",
        &org_one_external,
        "created",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "space.created",
        "space",
        &concurrent_space_external,
        "created",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_a_external,
        "space_policy.created",
        "space_policy",
        &policy_external,
        "created",
    ])?;

    // Authentication failures and strict path validation on new endpoints.
    let unauth_tenant = request(addr, "GET", "/api/v1/tenant", None, None, None).await?;
    unauth_tenant.assert_problem(401, ErrorCode::Unauthenticated);
    let invalid_org_path = request(
        addr,
        "GET",
        "/api/v1/organizations/not-an-org",
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    invalid_org_path.assert_problem(400, ErrorCode::ValidationFailed);
    let invalid_principal_path = request(
        addr,
        "GET",
        "/api/v1/principals/not-a-principal",
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    invalid_principal_path.assert_problem(400, ErrorCode::ValidationFailed);
    let invalid_space_path = request(
        addr,
        "GET",
        "/api/v1/spaces/not-a-space",
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    invalid_space_path.assert_problem(400, ErrorCode::ValidationFailed);
    let invalid_policy_path = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{space_private_external}/policies/not-a-policy"),
        Some(&admin_a_token),
        None,
        Some(&json!({"effect": "deny"})),
    )
    .await?;
    invalid_policy_path.assert_problem(400, ErrorCode::ValidationFailed);
    let invalid_credential_path = request(
        addr,
        "POST",
        &format!("/api/v1/principals/{user_external}/credentials/not-a-credential/revoke"),
        Some(&admin_a_token),
        None,
        None,
    )
    .await?;
    invalid_credential_path.assert_problem(400, ErrorCode::ValidationFailed);
    Ok(())
}

fn assert_valid_space_policy_ids(response: &ListResponse<SpacePolicy>, expected: &[String]) {
    let ids: HashSet<String> = response
        .items
        .iter()
        .map(|policy| policy.id.to_external())
        .collect();
    for id in expected {
        assert!(ids.contains(id), "missing policy {id}");
    }
}

fn assert_page_invariants(paged: &[String], expected: &[String]) {
    let unique: HashSet<&String> = paged.iter().collect();
    assert_eq!(unique.len(), paged.len(), "pagination returned duplicates");
    let paged_set: HashSet<&String> = paged.iter().collect();
    for id in expected {
        assert!(paged_set.contains(id), "pagination omitted {id}");
    }
    assert_strict_descending(paged);
}

#[test]
fn wave1_debug_logs_and_storage_never_leak_credential_secrets() {
    if !configured() {
        return;
    }
    let outcome = run_debug_secret_canary();
    if let Err(error) = outcome {
        panic!("wave1 debug secret canary failed: {error}");
    }
}

fn run_debug_secret_canary() -> TestResult<()> {
    let nonce = support::unique("wave1-debug-canary");
    let slug = format!("wave1-debug-{nonce}");
    let admin_email = format!("wave1-debug-admin-{nonce}@example.com");
    let admin_password = format!("Debug-Admin-{nonce}!");
    let api_canary = format!("ApiToken-Canary-{nonce}");
    let service_canary = format!("ServiceKey-Canary-{nonce}");
    let password_canary = format!("Password-Canary-{nonce}");
    let system_token = std::env::var("JIXIA_SYSTEM_TOKEN")?;
    let server = support::spawn_server(&[("JIXIA_LOG", "debug")], true)?;
    let addr = server.addr;
    let outcome = (|| -> TestResult<()> {
        let system_auth_value = format!("Bearer {system_token}");
        let created = support::post_json(
            addr,
            "/api/v1/system/tenants",
            &[("Authorization", system_auth_value.as_str())],
            &json!({
                "slug": slug,
                "name": "Debug Canary Tenant",
                "initial_admin": {
                    "email": admin_email,
                    "display_name": "Debug Admin",
                    "password": admin_password,
                }
            }),
        )?;
        assert_eq!(created.status, 201);
        let created_dto: SystemTenantCreateResponse = serde_json::from_slice(&created.body)?;
        let tenant_id = created_dto.tenant.id;
        let tenant_external = tenant_id.to_external();
        let login_response = support::post_json(
            addr,
            "/api/v1/auth/login",
            &[],
            &json!({"tenant_slug": slug, "email": admin_email, "password": admin_password}),
        )?;
        assert_eq!(login_response.status, 200);
        let session: AuthSessionResponse = serde_json::from_slice(&login_response.body)?;
        let admin_token = session.access_token;
        let admin_auth = format!("Bearer {admin_token}");
        let principal_response = support::post_json(
            addr,
            "/api/v1/principals",
            &[("Authorization", admin_auth.as_str())],
            &json!({"kind": "service", "display_name": "Canary Service"}),
        )?;
        assert_eq!(principal_response.status, 201);
        let principal: Principal = serde_json::from_slice(&principal_response.body)?;
        let principal_external = principal.id.to_external();
        let mut credential_ids = Vec::new();
        for (index, (kind, canary)) in [
            ("api_token", api_canary.as_str()),
            ("service_key", service_canary.as_str()),
            ("password", password_canary.as_str()),
        ]
        .into_iter()
        .enumerate()
        {
            let key = format!("debug-cred-key-{nonce}-{index}");
            let response = support::post_json(
                addr,
                &format!("/api/v1/principals/{principal_external}/credentials"),
                &[
                    ("Authorization", admin_auth.as_str()),
                    ("Idempotency-Key", key.as_str()),
                ],
                &json!({"credential_kind": kind, "secret": canary}),
            )?;
            assert_eq!(
                response.status,
                201,
                "credential create failed: {}",
                String::from_utf8_lossy(&response.body)
            );
            let text = String::from_utf8_lossy(&response.body);
            assert!(!text.contains(canary));
            assert!(!text.contains("argon2"));
            let credential: Credential = serde_json::from_slice(&response.body)?;
            credential_ids.push(credential.id.to_external());
        }
        let list_response = support::send(
            addr,
            "GET",
            &format!("/api/v1/principals/{principal_external}/credentials"),
            &[("Authorization", admin_auth.as_str())],
            None,
        )?;
        assert_eq!(list_response.status, 200);
        let list_text = String::from_utf8_lossy(&list_response.body);
        for canary in [&api_canary, &service_canary, &password_canary] {
            assert!(!list_text.contains(canary));
        }
        assert!(!list_text.contains("argon2"));
        for canary in [&api_canary, &service_canary, &password_canary] {
            fixture(&["verify-no-secret-material", &tenant_external, canary])?;
        }
        for credential_id in &credential_ids {
            fixture(&["verify-credential-argon2", &tenant_external, credential_id])?;
        }
        Ok(())
    })();
    let logs = server.stop()?;
    outcome?;
    for needle in [
        api_canary.as_str(),
        service_canary.as_str(),
        password_canary.as_str(),
        admin_password.as_str(),
        system_token.as_str(),
        "$argon2id$",
        "argon2",
    ] {
        assert!(
            !logs.contains(needle),
            "debug server logs leaked forbidden material"
        );
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave1_concurrency_credential_create_vs_revoke() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_credential_create_vs_revoke_race(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave1 credential create-vs-revoke race failed: {error}");
    }
}

async fn run_credential_create_vs_revoke_race(addr: SocketAddr) -> TestResult<()> {
    let slug = unique("wave1-race-cred");
    let admin_email = email("wave1-race-admin");
    let created =
        create_tenant_with_admin(addr, &slug, "Credential Race Tenant", &admin_email).await?;
    let tenant_external = created.tenant.id.to_external();
    let login_response = login(addr, &slug, &admin_email, ADMIN_PASSWORD).await?;
    login_response.assert_status(200);
    let session: AuthSessionResponse = login_response.parse();
    let token = session.access_token;
    let pairs = 4usize;
    let mut principals = Vec::with_capacity(pairs);
    for index in 0..pairs {
        let response = create_principal(
            addr,
            &token,
            &json!({"kind": "agent", "display_name": format!("Race Agent {index}")}),
            None,
        )
        .await?;
        response.assert_status(201);
        let principal: Principal = response.parse();
        principals.push(principal);
    }
    let barrier = Arc::new(tokio::sync::Barrier::new(pairs * 2));
    let mut tasks = Vec::with_capacity(pairs);
    for (index, principal) in principals.into_iter().enumerate() {
        let principal_external = principal.id.to_external();
        let create_token = token.clone();
        let create_barrier = Arc::clone(&barrier);
        let transition_token = token.clone();
        let transition_barrier = Arc::clone(&barrier);
        let create_path = format!("/api/v1/principals/{principal_external}/credentials");
        let transition_path = format!("/api/v1/principals/{principal_external}/transitions");
        let secret = format!("Race-Secret-{index}-{}", unique("secret"));
        let create_task = tokio::spawn(async move {
            create_barrier.wait().await;
            request(
                addr,
                "POST",
                &create_path,
                Some(create_token.as_str()),
                None,
                Some(&json!({"credential_kind": "api_token", "secret": secret})),
            )
            .await
        });
        let transition_task = tokio::spawn(async move {
            transition_barrier.wait().await;
            transition(addr, &transition_token, &transition_path, "revoked", None).await
        });
        tasks.push((principal.id, create_task, transition_task));
    }
    for (principal_id, create_task, transition_task) in tasks {
        let create_response = create_task.await??;
        let transition_response = transition_task.await??;
        transition_response.assert_status(200);
        assert_eq!(transition_response.json()["status"], "revoked");
        match create_response.status {
            201 => {}
            409 => {
                create_response.assert_problem(409, ErrorCode::Conflict);
            }
            other => {
                return Err(format!(
                    "unexpected credential race create status {other}: {}",
                    create_response.text()
                )
                .into())
            }
        }
        fixture(&[
            "verify-active-credential-count",
            &tenant_external,
            &principal_id.to_external(),
            "0",
        ])?;
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave1_concurrency_terminal_transitions() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_terminal_transition_races(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave1 terminal transition race failed: {error}");
    }
}

async fn race_post(
    addr: SocketAddr,
    token: &str,
    path: &str,
    body: Option<Value>,
    workers: usize,
) -> TestResult<Vec<HttpResponse>> {
    let barrier = Arc::new(Barrier::new(workers));
    let payload = body.as_ref().map(serde_json::to_vec).transpose()?;
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let barrier = Arc::clone(&barrier);
        let token = token.to_owned();
        let path = path.to_owned();
        let payload = payload.clone();
        handles.push(std::thread::spawn(move || -> TestResult<HttpResponse> {
            let authorization = format!("Bearer {token}");
            barrier.wait();
            send_sync(
                addr,
                "POST",
                &path,
                &[
                    ("Authorization", authorization.as_str()),
                    ("Content-Type", "application/json"),
                ],
                payload.as_deref(),
            )
        }));
    }
    let mut responses = Vec::with_capacity(workers);
    for handle in handles {
        responses.push(handle.join().map_err(|_| "race worker panicked")??);
    }
    Ok(responses)
}

fn assert_terminal_race(responses: &[HttpResponse], expected_status: &str) -> TestResult<()> {
    let mut successes = 0usize;
    let mut conflicts = 0usize;
    for response in responses {
        match response.status {
            200 => {
                assert_eq!(response.json()["status"], expected_status);
                successes += 1;
            }
            409 => {
                response.assert_problem(409, ErrorCode::InvalidStateTransition);
                conflicts += 1;
            }
            other => {
                return Err(format!(
                    "unexpected terminal race status {other}: {}",
                    response.text()
                )
                .into())
            }
        }
    }
    if successes != 1 || conflicts != responses.len() - 1 {
        return Err(format!(
            "terminal race must produce exactly 1x200 and {}x409, found {successes}x200 and {conflicts}x409",
            responses.len() - 1
        )
        .into());
    }
    Ok(())
}

async fn run_terminal_transition_races(addr: SocketAddr) -> TestResult<()> {
    let slug = unique("wave1-race-terminal");
    let admin_email = email("wave1-race-terminal-admin");
    let created =
        create_tenant_with_admin(addr, &slug, "Terminal Race Tenant", &admin_email).await?;
    let tenant_external = created.tenant.id.to_external();
    let login_response = login(addr, &slug, &admin_email, ADMIN_PASSWORD).await?;
    login_response.assert_status(200);
    let session: AuthSessionResponse = login_response.parse();
    let token = session.access_token;
    let workers = 16usize;

    let org = create_org(addr, &token, &unique("race-org"), "Race Org", None).await?;
    let org_external = org.id.to_external();
    let org_responses = race_post(
        addr,
        &token,
        &format!("/api/v1/organizations/{org_external}/transitions"),
        Some(json!({"to_status": "archived"})),
        workers,
    )
    .await?;
    assert_terminal_race(&org_responses, "archived")?;
    fixture(&[
        "verify-entity-version",
        &tenant_external,
        "organization",
        &org_external,
        "2",
    ])?;
    fixture(&[
        "verify-event-count",
        &tenant_external,
        "organization.transitioned",
        &org_external,
        "1",
    ])?;

    let principal_response = create_principal(
        addr,
        &token,
        &json!({"kind": "agent", "display_name": "Race Revoke Agent"}),
        None,
    )
    .await?;
    principal_response.assert_status(201);
    let principal: Principal = principal_response.parse();
    let principal_external = principal.id.to_external();
    let principal_responses = race_post(
        addr,
        &token,
        &format!("/api/v1/principals/{principal_external}/transitions"),
        Some(json!({"to_status": "revoked"})),
        workers,
    )
    .await?;
    assert_terminal_race(&principal_responses, "revoked")?;
    fixture(&[
        "verify-entity-version",
        &tenant_external,
        "principal",
        &principal_external,
        "2",
    ])?;
    fixture(&[
        "verify-event-count",
        &tenant_external,
        "principal.transitioned",
        &principal_external,
        "1",
    ])?;

    let space_org = create_org(
        addr,
        &token,
        &unique("race-space-org"),
        "Race Space Org",
        None,
    )
    .await?;
    let space_response = create_space(
        addr,
        &token,
        space_org.id,
        &unique("race-space-slug"),
        "Race Space",
        "private",
        None,
    )
    .await?;
    space_response.assert_status(201);
    let space: Space = space_response.parse();
    let space_external = space.id.to_external();
    let space_responses = race_post(
        addr,
        &token,
        &format!("/api/v1/spaces/{space_external}/transitions"),
        Some(json!({"to_status": "deleted"})),
        workers,
    )
    .await?;
    assert_terminal_race(&space_responses, "deleted")?;
    fixture(&[
        "verify-entity-version",
        &tenant_external,
        "space",
        &space_external,
        "2",
    ])?;
    fixture(&[
        "verify-event-count",
        &tenant_external,
        "space.transitioned",
        &space_external,
        "1",
    ])?;

    let credential_principal_response = create_principal(
        addr,
        &token,
        &json!({"kind": "agent", "display_name": "Race Credential Agent"}),
        None,
    )
    .await?;
    credential_principal_response.assert_status(201);
    let credential_principal: Principal = credential_principal_response.parse();
    let credential_principal_external = credential_principal.id.to_external();
    let credential_response = create_credential(
        addr,
        &token,
        &credential_principal_external,
        &json!({"credential_kind": "api_token", "secret": format!("race-cred-{}", unique("secret"))}),
        None,
    )
    .await?;
    credential_response.assert_status(201);
    let credential: Credential = credential_response.parse();
    let credential_external = credential.id.to_external();
    let credential_responses = race_post(
        addr,
        &token,
        &format!(
            "/api/v1/principals/{credential_principal_external}/credentials/{credential_external}/revoke"
        ),
        None,
        workers,
    )
    .await?;
    assert_terminal_race(&credential_responses, "revoked")?;
    fixture(&[
        "verify-entity-version",
        &tenant_external,
        "credential",
        &credential_external,
        "2",
    ])?;
    fixture(&[
        "verify-event-count",
        &tenant_external,
        "credential.revoked",
        &credential_external,
        "1",
    ])?;
    Ok(())
}

struct RaceRequest {
    method: &'static str,
    path: String,
    body: Option<Value>,
}

async fn race_mixed(
    addr: SocketAddr,
    token: &str,
    requests: Vec<RaceRequest>,
) -> TestResult<Vec<HttpResponse>> {
    let barrier = Arc::new(Barrier::new(requests.len()));
    let mut handles = Vec::with_capacity(requests.len());
    for request_spec in requests {
        let barrier = Arc::clone(&barrier);
        let token = token.to_owned();
        let method = request_spec.method;
        let path = request_spec.path;
        let payload = request_spec
            .body
            .as_ref()
            .map(serde_json::to_vec)
            .transpose()?;
        handles.push(std::thread::spawn(move || -> TestResult<HttpResponse> {
            let authorization = format!("Bearer {token}");
            barrier.wait();
            send_sync(
                addr,
                method,
                &path,
                &[
                    ("Authorization", authorization.as_str()),
                    ("Content-Type", "application/json"),
                ],
                payload.as_deref(),
            )
        }));
    }
    let mut responses = Vec::with_capacity(handles.len());
    for handle in handles {
        responses.push(handle.join().map_err(|_| "mixed race worker panicked")??);
    }
    Ok(responses)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave1_state_gate_guards_regression() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_state_gate_guards_regression(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave1 state gate guards regression failed: {error}");
    }
}

fn assert_update_race_response(response: &HttpResponse, expected_mutable: &str) -> TestResult<()> {
    match response.status {
        200 => {
            assert_eq!(
                response.json()["status"],
                expected_mutable,
                "concurrent metadata update returned 200 with terminal status: {}",
                response.text()
            );
        }
        409 => {
            response.assert_problem(409, ErrorCode::Conflict);
        }
        404 => {
            response.assert_problem(404, ErrorCode::NotFound);
        }
        other => {
            return Err(format!(
                "unexpected concurrent metadata update status {other}: {}",
                response.text()
            )
            .into())
        }
    }
    Ok(())
}

async fn run_state_gate_guards_regression(addr: SocketAddr) -> TestResult<()> {
    let slug = unique("wave1-guards");
    let admin_email = email("wave1-guards-admin");
    let created = create_tenant_with_admin(addr, &slug, "State Guard Tenant", &admin_email).await?;
    let login_response = login(addr, &slug, &admin_email, ADMIN_PASSWORD).await?;
    login_response.assert_status(200);
    let session: AuthSessionResponse = login_response.parse();
    let token = session.access_token;

    // Sequential parent/status guard paths.
    let archived_org = create_org(
        addr,
        &token,
        &unique("guard-arch-org"),
        "Guard Archived Org",
        None,
    )
    .await?;
    let archived_org_external = archived_org.id.to_external();
    let archive_response = transition(
        addr,
        &token,
        &format!("/api/v1/organizations/{archived_org_external}/transitions"),
        "archived",
        None,
    )
    .await?;
    archive_response.assert_status(200);
    let create_in_archived_org = create_space(
        addr,
        &token,
        archived_org.id,
        &unique("guard-arch-space"),
        "Guard Archived Org Space",
        "private",
        None,
    )
    .await?;
    create_in_archived_org.assert_problem(409, ErrorCode::Conflict);
    let patch_archived_org = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{archived_org_external}"),
        Some(&token),
        None,
        Some(&json!({"name": "Guard Archived Org Update"})),
    )
    .await?;
    patch_archived_org.assert_problem(409, ErrorCode::Conflict);

    let revoked_principal_response = create_principal(
        addr,
        &token,
        &json!({"kind": "agent", "display_name": "Guard Revoked Principal"}),
        None,
    )
    .await?;
    revoked_principal_response.assert_status(201);
    let revoked_principal: Principal = revoked_principal_response.parse();
    let revoked_principal_external = revoked_principal.id.to_external();
    let revoke_response = transition(
        addr,
        &token,
        &format!("/api/v1/principals/{revoked_principal_external}/transitions"),
        "revoked",
        None,
    )
    .await?;
    revoke_response.assert_status(200);
    let patch_revoked_principal = request(
        addr,
        "PATCH",
        &format!("/api/v1/principals/{revoked_principal_external}"),
        Some(&token),
        None,
        Some(&json!({"display_name": "Guard Revoked Principal Update"})),
    )
    .await?;
    patch_revoked_principal.assert_problem(409, ErrorCode::Conflict);

    let guard_org = create_org(
        addr,
        &token,
        &unique("guard-space-org"),
        "Guard Space Org",
        None,
    )
    .await?;
    let guard_space_response = create_space(
        addr,
        &token,
        guard_org.id,
        &unique("guard-space"),
        "Guard Space",
        "private",
        None,
    )
    .await?;
    guard_space_response.assert_status(201);
    let guard_space: Space = guard_space_response.parse();
    let guard_space_external = guard_space.id.to_external();
    let guard_policy_response = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{guard_space_external}/policies"),
        Some(&token),
        None,
        Some(&json!({"effect": "allow", "capability_id": "space.content.read"})),
    )
    .await?;
    guard_policy_response.assert_status(201);
    let guard_policy: SpacePolicy = guard_policy_response.parse();
    let guard_policy_external = guard_policy.id.to_external();
    let archive_space_response = transition(
        addr,
        &token,
        &format!("/api/v1/spaces/{guard_space_external}/transitions"),
        "archived",
        None,
    )
    .await?;
    archive_space_response.assert_status(200);
    let patch_archived_space = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{guard_space_external}"),
        Some(&token),
        None,
        Some(&json!({"name": "Guard Archived Space Update"})),
    )
    .await?;
    patch_archived_space.assert_problem(409, ErrorCode::Conflict);
    let restore_space_response = transition(
        addr,
        &token,
        &format!("/api/v1/spaces/{guard_space_external}/transitions"),
        "active",
        None,
    )
    .await?;
    restore_space_response.assert_status(200);
    let delete_space_response = transition(
        addr,
        &token,
        &format!("/api/v1/spaces/{guard_space_external}/transitions"),
        "deleted",
        None,
    )
    .await?;
    delete_space_response.assert_status(200);
    let patch_deleted_space = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{guard_space_external}"),
        Some(&token),
        None,
        Some(&json!({"name": "Guard Deleted Space Update"})),
    )
    .await?;
    patch_deleted_space.assert_problem(404, ErrorCode::NotFound);
    let create_policy_deleted_space = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{guard_space_external}/policies"),
        Some(&token),
        None,
        Some(&json!({"effect": "deny", "capability_id": "space.content.read"})),
    )
    .await?;
    create_policy_deleted_space.assert_problem(404, ErrorCode::NotFound);
    let update_policy_deleted_space = request(
        addr,
        "PATCH",
        &format!("/api/v1/spaces/{guard_space_external}/policies/{guard_policy_external}"),
        Some(&token),
        None,
        Some(&json!({"effect": "deny"})),
    )
    .await?;
    update_policy_deleted_space.assert_problem(404, ErrorCode::NotFound);
    let put_config_deleted_space =
        put_config(addr, &token, &guard_space_external, 1, false, true, None).await?;
    put_config_deleted_space.assert_problem(404, ErrorCode::NotFound);

    // Concurrent metadata update versus terminal transition must never return
    // 200 with a terminal status or mutate a terminal resource.
    let rounds = 4usize;
    let concurrent_updates = 8usize;
    for round in 0..rounds {
        let org = create_org(
            addr,
            &token,
            &unique(&format!("guard-race-org-{round}")),
            "Guard Race Org",
            None,
        )
        .await?;
        let org_external = org.id.to_external();
        let mut requests = Vec::new();
        for index in 0..concurrent_updates {
            requests.push(RaceRequest {
                method: "PATCH",
                path: format!("/api/v1/organizations/{org_external}"),
                body: Some(json!({"name": format!("Guard Race Org {round}-{index}")})),
            });
        }
        requests.push(RaceRequest {
            method: "POST",
            path: format!("/api/v1/organizations/{org_external}/transitions"),
            body: Some(json!({"to_status": "archived"})),
        });
        let responses = race_mixed(addr, &token, requests).await?;
        let (transition_response, patch_responses) =
            responses.split_last().ok_or("missing responses")?;
        transition_response.assert_status(200);
        assert_eq!(transition_response.json()["status"], "archived");
        for response in patch_responses {
            assert_update_race_response(response, "active")?;
        }
        fixture(&[
            "verify-entity-version",
            &created.tenant.id.to_external(),
            "organization",
            &org_external,
            &format!(
                "{}",
                2 + patch_responses
                    .iter()
                    .filter(|response| response.status == 200)
                    .count()
            ),
        ])?;

        let space_org = create_org(
            addr,
            &token,
            &unique(&format!("guard-race-space-org-{round}")),
            "Guard Race Space Org",
            None,
        )
        .await?;
        let space_response = create_space(
            addr,
            &token,
            space_org.id,
            &unique(&format!("guard-race-space-{round}")),
            "Guard Race Space",
            "private",
            None,
        )
        .await?;
        space_response.assert_status(201);
        let space: Space = space_response.parse();
        let space_external = space.id.to_external();
        let mut requests = Vec::new();
        for index in 0..concurrent_updates {
            requests.push(RaceRequest {
                method: "PATCH",
                path: format!("/api/v1/spaces/{space_external}"),
                body: Some(json!({"name": format!("Guard Race Space {round}-{index}")})),
            });
        }
        requests.push(RaceRequest {
            method: "POST",
            path: format!("/api/v1/spaces/{space_external}/transitions"),
            body: Some(json!({"to_status": "archived"})),
        });
        let responses = race_mixed(addr, &token, requests).await?;
        let (transition_response, patch_responses) =
            responses.split_last().ok_or("missing responses")?;
        transition_response.assert_status(200);
        assert_eq!(transition_response.json()["status"], "archived");
        for response in patch_responses {
            assert_update_race_response(response, "active")?;
        }

        let delete_space_response = create_space(
            addr,
            &token,
            space_org.id,
            &unique(&format!("guard-race-delete-space-{round}")),
            "Guard Race Delete Space",
            "private",
            None,
        )
        .await?;
        delete_space_response.assert_status(201);
        let delete_space: Space = delete_space_response.parse();
        let delete_space_external = delete_space.id.to_external();
        let mut requests = Vec::new();
        for index in 0..concurrent_updates {
            requests.push(RaceRequest {
                method: "PATCH",
                path: format!("/api/v1/spaces/{delete_space_external}"),
                body: Some(json!({"name": format!("Guard Race Delete {round}-{index}")})),
            });
        }
        requests.push(RaceRequest {
            method: "POST",
            path: format!("/api/v1/spaces/{delete_space_external}/transitions"),
            body: Some(json!({"to_status": "deleted"})),
        });
        let responses = race_mixed(addr, &token, requests).await?;
        let (transition_response, patch_responses) =
            responses.split_last().ok_or("missing responses")?;
        transition_response.assert_status(200);
        assert_eq!(transition_response.json()["status"], "deleted");
        for response in patch_responses {
            assert_update_race_response(response, "active")?;
        }

        let principal_response = create_principal(
            addr,
            &token,
            &json!({"kind": "agent", "display_name": format!("Guard Race Principal {round}")}),
            None,
        )
        .await?;
        principal_response.assert_status(201);
        let principal: Principal = principal_response.parse();
        let principal_external = principal.id.to_external();
        let mut requests = Vec::new();
        for index in 0..concurrent_updates {
            requests.push(RaceRequest {
                method: "PATCH",
                path: format!("/api/v1/principals/{principal_external}"),
                body: Some(
                    json!({"display_name": format!("Guard Race Principal {round}-{index}")}),
                ),
            });
        }
        requests.push(RaceRequest {
            method: "POST",
            path: format!("/api/v1/principals/{principal_external}/transitions"),
            body: Some(json!({"to_status": "revoked"})),
        });
        let responses = race_mixed(addr, &token, requests).await?;
        let (transition_response, patch_responses) =
            responses.split_last().ok_or("missing responses")?;
        transition_response.assert_status(200);
        assert_eq!(transition_response.json()["status"], "revoked");
        for response in patch_responses {
            assert_update_race_response(response, "active")?;
        }
    }

    // Concurrent policy PATCH requests must merge under FOR NO KEY UPDATE without lost updates.
    let policy_org = create_org(
        addr,
        &token,
        &unique("guard-policy-org"),
        "Guard Policy Org",
        None,
    )
    .await?;
    let policy_space_response = create_space(
        addr,
        &token,
        policy_org.id,
        &unique("guard-policy-space"),
        "Guard Policy Space",
        "private",
        None,
    )
    .await?;
    policy_space_response.assert_status(201);
    let policy_space: Space = policy_space_response.parse();
    let policy_space_external = policy_space.id.to_external();
    for round in 0..rounds {
        let policy_response = request(
            addr,
            "POST",
            &format!("/api/v1/spaces/{policy_space_external}/policies"),
            Some(&token),
            None,
            Some(&json!({"effect": "allow", "capability_id": "space.content.read"})),
        )
        .await?;
        policy_response.assert_status(201);
        let policy: SpacePolicy = policy_response.parse();
        let policy_external = policy.id.to_external();
        let requests = vec![
            RaceRequest {
                method: "PATCH",
                path: format!("/api/v1/spaces/{policy_space_external}/policies/{policy_external}"),
                body: Some(json!({"effect": "deny"})),
            },
            RaceRequest {
                method: "PATCH",
                path: format!("/api/v1/spaces/{policy_space_external}/policies/{policy_external}"),
                body: Some(json!({"capability_id": "space.content.write"})),
            },
        ];
        let responses = race_mixed(addr, &token, requests).await?;
        for response in &responses {
            response.assert_status(200);
        }
        let list_response = request(
            addr,
            "GET",
            &format!("/api/v1/spaces/{policy_space_external}/policies"),
            Some(&token),
            None,
            None,
        )
        .await?;
        list_response.assert_status(200);
        let list: ListResponse<SpacePolicy> = list_response.parse();
        let merged = list
            .items
            .iter()
            .find(|item| item.id == policy.id)
            .ok_or("missing merged policy")?;
        assert_eq!(
            merged.effect,
            jixia_contracts::PolicyEffect::Deny,
            "round {round}"
        );
        assert_eq!(
            merged.capability_id.as_str(),
            "space.content.write",
            "round {round}"
        );
    }
    Ok(())
}

async fn setup_registration_tenant(
    addr: SocketAddr,
    tag: &str,
) -> TestResult<(String, String, String)> {
    let slug = unique(&format!("wave1-{tag}"));
    let admin_email = email(&format!("wave1-{tag}-admin"));
    let created =
        create_tenant_with_admin(addr, &slug, "Deadlock Regression Tenant", &admin_email).await?;
    let tenant_external = created.tenant.id.to_external();
    let login_response = login(addr, &slug, &admin_email, ADMIN_PASSWORD).await?;
    login_response.assert_status(200);
    let session: AuthSessionResponse = login_response.parse();
    let admin_token = session.access_token;
    let patch_response = request(
        addr,
        "PATCH",
        "/api/v1/tenant",
        Some(&admin_token),
        Some(&ascii_key("deadlock-tenant-patch")),
        Some(&json!({"allow_self_registration": true})),
    )
    .await?;
    patch_response.assert_status(200);
    Ok((slug, tenant_external, admin_token))
}

async fn register_deadlock_human(
    addr: SocketAddr,
    slug: &str,
    tag: &str,
    round: usize,
) -> TestResult<AuthSessionResponse> {
    let user_email = email(&format!("wave1-{tag}-human-{round}"));
    let registered = register(
        addr,
        slug,
        &user_email,
        &format!("Deadlock Human {tag} {round}"),
        None,
    )
    .await?;
    registered.assert_status(201);
    Ok(registered.parse())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave1_concurrency_revoke_credential_vs_principal_revocation() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_revoke_credential_vs_principal_revocation(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave1 revoke credential vs principal revocation race failed: {error}");
    }
}

async fn run_revoke_credential_vs_principal_revocation(addr: SocketAddr) -> TestResult<()> {
    let (slug, tenant_external, admin_token) =
        setup_registration_tenant(addr, "deadlock-a").await?;
    let baseline_deadlocks = fixture_deadlock_count()?;
    let mut failures: Vec<String> = Vec::new();
    let mut five_xx = 0usize;
    for round in 0..3usize {
        let session = register_deadlock_human(addr, &slug, "deadlock-a", round).await?;
        let principal_external = session.principal.id.to_external();
        let user_token = session.access_token;
        let credentials_response = request(
            addr,
            "GET",
            &format!("/api/v1/principals/{principal_external}/credentials"),
            Some(&user_token),
            None,
            None,
        )
        .await?;
        credentials_response.assert_status(200);
        let credentials: ListResponse<Credential> = credentials_response.parse();
        let credential = credentials
            .items
            .iter()
            .find(|credential| credential.status == jixia_contracts::CredentialStatus::Active)
            .ok_or("missing active human credential")?;
        let credential_external = credential.id.to_external();
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let transition_token = admin_token.clone();
        let transition_path = format!("/api/v1/principals/{principal_external}/transitions");
        let transition_barrier = Arc::clone(&barrier);
        let transition_task = tokio::spawn(async move {
            transition_barrier.wait().await;
            transition(addr, &transition_token, &transition_path, "revoked", None).await
        });
        let revoke_token = user_token.clone();
        let revoke_path = format!(
            "/api/v1/principals/{principal_external}/credentials/{credential_external}/revoke"
        );
        let revoke_barrier = Arc::clone(&barrier);
        let revoke_task = tokio::spawn(async move {
            revoke_barrier.wait().await;
            request(
                addr,
                "POST",
                &revoke_path,
                Some(revoke_token.as_str()),
                None,
                None,
            )
            .await
        });
        let transition_response = transition_task.await??;
        let revoke_response = revoke_task.await??;
        if transition_response.status >= 500 || transition_response.status != 200 {
            if transition_response.status >= 500 {
                five_xx += 1;
            }
            failures.push(format!(
                "round {round} transition returned {}: {}",
                transition_response.status,
                transition_response.text()
            ));
        } else if transition_response.json()["status"] != "revoked" {
            failures.push(format!("round {round} transition did not revoke principal"));
        }
        match revoke_response.status {
            200 => {}
            401 => {
                revoke_response.assert_problem(401, ErrorCode::Unauthenticated);
            }
            409 => {
                revoke_response.assert_problem(409, ErrorCode::InvalidStateTransition);
            }
            other => {
                if other >= 500 {
                    five_xx += 1;
                }
                failures.push(format!(
                    "round {round} self revoke returned {other}: {}",
                    revoke_response.text()
                ));
            }
        }
        if let Err(error) = fixture(&[
            "verify-human-revocation",
            &tenant_external,
            &principal_external,
        ]) {
            failures.push(format!("round {round} human revocation fixture: {error}"));
        }
        if let Err(error) = fixture(&[
            "verify-active-credential-count",
            &tenant_external,
            &principal_external,
            "0",
        ]) {
            failures.push(format!("round {round} active credential fixture: {error}"));
        }
    }
    let after_deadlocks = fixture_deadlock_count()?;
    let deadlock_delta = after_deadlocks - baseline_deadlocks;
    if deadlock_delta != 0 {
        failures.push(format!(
            "postgres deadlock counter increased by {deadlock_delta}"
        ));
    }
    if !failures.is_empty() {
        return Err(format!(
            "http_5xx={five_xx} deadlock_delta={deadlock_delta} {}",
            failures.join("; ")
        )
        .into());
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave1_concurrency_personal_org_writes_vs_principal_revocation() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_personal_org_writes_vs_principal_revocation(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave1 personal org writes vs principal revocation race failed: {error}");
    }
}

async fn run_personal_org_writes_vs_principal_revocation(addr: SocketAddr) -> TestResult<()> {
    let (slug, tenant_external, admin_token) =
        setup_registration_tenant(addr, "deadlock-b").await?;
    let baseline_deadlocks = fixture_deadlock_count()?;
    let mut failures: Vec<String> = Vec::new();
    let mut five_xx = 0usize;
    for round in 0..3usize {
        let session = register_deadlock_human(addr, &slug, "deadlock-b", round).await?;
        let principal_external = session.principal.id.to_external();
        let personal_org = session
            .personal_organization
            .as_ref()
            .ok_or("missing personal organization")?
            .id;
        let personal_org_external = personal_org.to_external();
        let user_token = session.access_token;
        let barrier = Arc::new(tokio::sync::Barrier::new(3));
        let transition_token = admin_token.clone();
        let transition_path = format!("/api/v1/principals/{principal_external}/transitions");
        let transition_barrier = Arc::clone(&barrier);
        let transition_task = tokio::spawn(async move {
            transition_barrier.wait().await;
            transition(addr, &transition_token, &transition_path, "revoked", None).await
        });
        let patch_token = user_token.clone();
        let patch_path = format!("/api/v1/organizations/{personal_org_external}");
        let patch_barrier = Arc::clone(&barrier);
        let patch_name = format!("Race Updated Personal Org {round}");
        let patch_task = tokio::spawn(async move {
            patch_barrier.wait().await;
            request(
                addr,
                "PATCH",
                &patch_path,
                Some(patch_token.as_str()),
                None,
                Some(&json!({"name": patch_name})),
            )
            .await
        });
        let space_token = user_token.clone();
        let space_barrier = Arc::clone(&barrier);
        let space_slug = unique(&format!("deadlock-space-{round}"));
        let space_task = tokio::spawn(async move {
            space_barrier.wait().await;
            request(
                addr,
                "POST",
                "/api/v1/spaces",
                Some(space_token.as_str()),
                None,
                Some(&json!({
                    "organization_id": personal_org.to_external(),
                    "slug": space_slug,
                    "name": "Race Personal Space",
                    "visibility": "private",
                })),
            )
            .await
        });
        let transition_response = transition_task.await??;
        let patch_response = patch_task.await??;
        let space_response = space_task.await??;
        if transition_response.status != 200 || transition_response.status >= 500 {
            if transition_response.status >= 500 {
                five_xx += 1;
            }
            failures.push(format!(
                "round {round} transition returned {}: {}",
                transition_response.status,
                transition_response.text()
            ));
        } else if transition_response.json()["status"] != "revoked" {
            failures.push(format!("round {round} transition did not revoke principal"));
        }
        match patch_response.status {
            200 => {
                assert_eq!(
                    patch_response.json()["status"],
                    "active",
                    "round {round} personal org patch returned 200 with terminal status: {}",
                    patch_response.text()
                );
            }
            401 => {
                patch_response.assert_problem(401, ErrorCode::Unauthenticated);
            }
            409 => {
                patch_response.assert_problem(409, ErrorCode::Conflict);
            }
            other => {
                if other >= 500 {
                    five_xx += 1;
                }
                failures.push(format!(
                    "round {round} personal org patch returned {other}: {}",
                    patch_response.text()
                ));
            }
        }
        match space_response.status {
            201 => {
                assert_eq!(
                    space_response.json()["status"],
                    "active",
                    "round {round} space create returned terminal status: {}",
                    space_response.text()
                );
            }
            401 => {
                space_response.assert_problem(401, ErrorCode::Unauthenticated);
            }
            409 => {
                space_response.assert_problem(409, ErrorCode::Conflict);
            }
            other => {
                if other >= 500 {
                    five_xx += 1;
                }
                failures.push(format!(
                    "round {round} space create returned {other}: {}",
                    space_response.text()
                ));
            }
        }
        if let Err(error) = fixture(&[
            "verify-human-revocation",
            &tenant_external,
            &principal_external,
        ]) {
            failures.push(format!("round {round} human revocation fixture: {error}"));
        }
        if let Err(error) = fixture(&[
            "verify-active-credential-count",
            &tenant_external,
            &principal_external,
            "0",
        ]) {
            failures.push(format!("round {round} active credential fixture: {error}"));
        }
    }
    let after_deadlocks = fixture_deadlock_count()?;
    let deadlock_delta = after_deadlocks - baseline_deadlocks;
    if deadlock_delta != 0 {
        failures.push(format!(
            "postgres deadlock counter increased by {deadlock_delta}"
        ));
    }
    if !failures.is_empty() {
        return Err(format!(
            "http_5xx={five_xx} deadlock_delta={deadlock_delta} {}",
            failures.join("; ")
        )
        .into());
    }
    Ok(())
}
