pub mod support;

use jixia_contracts::{
    AuthSessionResponse, ErrorCode, ListResponse, Organization, OrganizationId,
    OrganizationMembership, Permission, Principal, PrincipalRoleAssignment, Problem, Role, Space,
    SpaceMembership, SystemTenantCreateResponse,
};
use jixia_kernel::{run_migrations, DbPools};
use jixia_server::{serve_with_shutdown, AppConfig, AppState};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

type TestResult<T> = Result<T, Box<dyn Error + Send + Sync>>;
const ADMIN_PASSWORD: &str = "Wave1-Pr2-Adm1n-P@ssword";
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
    println!("SERVER_WAVE1_PR2_TEST_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL");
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

fn email(prefix: &str) -> String {
    support::email(prefix)
}

fn ascii_key(prefix: &str) -> String {
    unique(prefix).chars().take(128).collect()
}

fn capability_id(tag: &str, index: usize) -> String {
    let clean: String = tag
        .chars()
        .filter(|character| character.is_ascii_lowercase() || character.is_ascii_digit())
        .collect();
    let start = clean.len().saturating_sub(12);
    format!("wave1.pr2.cap{index}{}", &clean[start..])
}

fn swapped_prefix(external: &str, prefix: &str) -> String {
    format!("{prefix}{}", &external[4..])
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

fn fixture_audit_count(tenant: &str, actor: &str, action: &str, decision: &str) -> TestResult<i64> {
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
            "audit-decision-count",
            tenant,
            actor,
            action,
            decision,
        ])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "audit-decision-count fixture failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value = stdout
        .lines()
        .find_map(|line| line.strip_prefix("AUDIT_DECISION_COUNT="))
        .ok_or("missing AUDIT_DECISION_COUNT output")?;
    Ok(value.parse::<i64>()?)
}

fn system_auth() -> String {
    format!(
        "Bearer {}",
        std::env::var("JIXIA_SYSTEM_TOKEN").expect("JIXIA_SYSTEM_TOKEN is configured")
    )
}

struct TenantSession {
    slug: String,
    tenant_id: OrganizationMembershipTenant,
    token: String,
    admin_email: String,
}

type OrganizationMembershipTenant = jixia_contracts::TenantId;

async fn create_tenant_session(
    addr: SocketAddr,
    tag: &str,
) -> TestResult<(TenantSession, SystemTenantCreateResponse)> {
    let slug = support::unique_slug(&format!("pr2-{tag}"));
    let admin_email = email(&format!("pr2-{tag}-admin"));
    let auth = system_auth();
    let body = json!({
        "slug": slug,
        "name": format!("PR2 {tag} Tenant"),
        "initial_admin": {
            "email": admin_email,
            "display_name": format!("PR2 {tag} Admin"),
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
    let created: SystemTenantCreateResponse = response.parse();
    let login_response = request(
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
    login_response.assert_status(200);
    let session: AuthSessionResponse = login_response.parse();
    Ok((
        TenantSession {
            slug,
            tenant_id: created.tenant.id,
            token: session.access_token,
            admin_email,
        },
        created,
    ))
}

async fn enable_registration(addr: SocketAddr, admin_token: &str) -> TestResult<()> {
    let response = request(
        addr,
        "PATCH",
        "/api/v1/tenant",
        Some(admin_token),
        Some(&ascii_key("pr2-reg")),
        Some(&json!({"allow_self_registration": true})),
    )
    .await?;
    response.assert_status(200);
    Ok(())
}

async fn register_user(addr: SocketAddr, slug: &str, tag: &str) -> TestResult<AuthSessionResponse> {
    let user_email = email(&format!("pr2-{tag}"));
    let response = request(
        addr,
        "POST",
        "/api/v1/auth/register",
        None,
        Some(&ascii_key("pr2-register")),
        Some(&json!({
            "tenant_slug": slug,
            "email": user_email,
            "password": ADMIN_PASSWORD,
            "display_name": format!("PR2 {tag} User"),
        })),
    )
    .await?;
    response.assert_status(201);
    Ok(response.parse())
}

async fn create_org(addr: SocketAddr, token: &str, tag: &str) -> TestResult<Organization> {
    let response = request(
        addr,
        "POST",
        "/api/v1/organizations",
        Some(token),
        Some(&ascii_key("pr2-org")),
        Some(&json!({
            "slug": support::unique_slug(&format!("pr2-org-{tag}")),
            "name": format!("PR2 Org {tag}"),
        })),
    )
    .await?;
    response.assert_status(201);
    Ok(response.parse())
}

async fn create_space(
    addr: SocketAddr,
    token: &str,
    organization_id: OrganizationId,
    tag: &str,
    visibility: &str,
) -> TestResult<Space> {
    let response = request(
        addr,
        "POST",
        "/api/v1/spaces",
        Some(token),
        Some(&ascii_key("pr2-space")),
        Some(&json!({
            "organization_id": organization_id.to_external(),
            "slug": support::unique_slug(&format!("pr2-space-{tag}")),
            "name": format!("PR2 Space {tag}"),
            "visibility": visibility,
        })),
    )
    .await?;
    response.assert_status(201);
    Ok(response.parse())
}

async fn create_principal(
    addr: SocketAddr,
    token: &str,
    kind: &str,
    display_name: &str,
) -> TestResult<Principal> {
    let response = request(
        addr,
        "POST",
        "/api/v1/principals",
        Some(token),
        Some(&ascii_key("pr2-principal")),
        Some(&json!({"kind": kind, "display_name": display_name})),
    )
    .await?;
    response.assert_status(201);
    Ok(response.parse())
}

async fn invite_org_member(
    addr: SocketAddr,
    token: &str,
    organization_external: &str,
    principal_external: &str,
    role: &str,
    key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "POST",
        &format!("/api/v1/organizations/{organization_external}/memberships"),
        Some(token),
        key,
        Some(&json!({"principal_id": principal_external, "member_role": role})),
    )
    .await
}

async fn invite_space_member(
    addr: SocketAddr,
    token: &str,
    space_external: &str,
    principal_external: &str,
    key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_external}/memberships"),
        Some(token),
        key,
        Some(&json!({"principal_id": principal_external})),
    )
    .await
}

async fn transition_membership(
    addr: SocketAddr,
    token: &str,
    path: &str,
    to_status: &str,
    key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "POST",
        path,
        Some(token),
        key,
        Some(&json!({"to_status": to_status})),
    )
    .await
}

async fn create_role(
    addr: SocketAddr,
    token: &str,
    body: &Value,
    key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(addr, "POST", "/api/v1/roles", Some(token), key, Some(body)).await
}

async fn create_permission(
    addr: SocketAddr,
    token: &str,
    body: &Value,
    key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "POST",
        "/api/v1/permissions",
        Some(token),
        key,
        Some(body),
    )
    .await
}

async fn bind_permission(
    addr: SocketAddr,
    token: &str,
    role_external: &str,
    permission_external: &str,
    key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "POST",
        &format!("/api/v1/roles/{role_external}/permissions"),
        Some(token),
        key,
        Some(&json!({"permission_id": permission_external})),
    )
    .await
}

async fn create_assignment(
    addr: SocketAddr,
    token: &str,
    body: &Value,
    key: Option<&str>,
) -> TestResult<HttpResponse> {
    request(
        addr,
        "POST",
        "/api/v1/role-assignments",
        Some(token),
        key,
        Some(body),
    )
    .await
}

async fn paginate_all(
    addr: SocketAddr,
    token: &str,
    path: &str,
    limit: u32,
) -> TestResult<Vec<String>> {
    let mut ids = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..200 {
        let target = match &cursor {
            Some(value) => format!("{path}?limit={limit}&cursor={value}"),
            None => format!("{path}?limit={limit}"),
        };
        let response = request(addr, "GET", &target, Some(token), None, None).await?;
        response.assert_status(200);
        let value = response.json();
        let items = value["items"].as_array().ok_or("missing items")?;
        assert!(
            !items.is_empty(),
            "page must not be empty before cursor end"
        );
        assert!(items.len() <= limit as usize, "page exceeds limit");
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
    let unique_ids: HashSet<&str> = ids.iter().map(String::as_str).collect();
    assert_eq!(
        unique_ids.len(),
        ids.len(),
        "pagination returned duplicates"
    );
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

async fn first_cursor(addr: SocketAddr, token: &str, path: &str) -> TestResult<String> {
    let response = request(
        addr,
        "GET",
        &format!("{path}?limit=1"),
        Some(token),
        None,
        None,
    )
    .await?;
    response.assert_status(200);
    let value = response.json();
    let next = value
        .get("next_cursor")
        .and_then(Value::as_str)
        .ok_or("missing next_cursor for multi-row list")?;
    Ok(next.to_owned())
}

async fn assert_list_query_validation(
    addr: SocketAddr,
    token: &str,
    path: &str,
    cross_cursor: &str,
) -> TestResult<()> {
    for target in [
        format!("{path}?limit=0"),
        format!("{path}?limit=101"),
        format!("{path}?bogus=1"),
        format!("{path}?cursor=not-a-cursor"),
        format!("{path}?limit=2&cursor={cross_cursor}"),
    ] {
        let response = request(addr, "GET", &target, Some(token), None, None).await?;
        response.assert_problem(400, ErrorCode::ValidationFailed);
    }
    let valid_cursor = first_cursor(addr, token, path).await?;
    let tampered = format!("{valid_cursor}=");
    let response = request(
        addr,
        "GET",
        &format!("{path}?cursor={tampered}"),
        Some(token),
        None,
        None,
    )
    .await?;
    response.assert_problem(400, ErrorCode::ValidationFailed);
    Ok(())
}

fn find_role_by_name<'a>(roles: &'a [Role], name: &str) -> Option<&'a Role> {
    roles.iter().find(|role| role.name == name)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave1_pr2_http_end_to_end_matrix() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_pr2_matrix(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave1 PR2 HTTP matrix failed: {error}");
    }
}

async fn run_pr2_matrix(addr: SocketAddr) -> TestResult<()> {
    let tag = unique("matrix");
    let (tenant, _) = create_tenant_session(addr, &tag).await?;
    let tenant_external = tenant.tenant_id.to_external();
    let admin = tenant.token.clone();
    enable_registration(addr, &admin).await?;
    let user1 = register_user(addr, &tenant.slug, "matrix-u1").await?;
    let user2 = register_user(addr, &tenant.slug, "matrix-u2").await?;
    let user1_token = user1.access_token.clone();
    let user2_token = user2.access_token.clone();
    let user1_id = user1.principal.id;
    let user2_id = user2.principal.id;
    let user1_external = user1_id.to_external();
    let user2_external = user2_id.to_external();
    let personal_org = user1
        .personal_organization
        .as_ref()
        .ok_or("missing personal organization")?
        .id;
    let org_a = create_org(addr, &admin, "matrix-a").await?;
    let org_b = create_org(addr, &admin, "matrix-b").await?;
    let org_a_external = org_a.id.to_external();
    let org_b_external = org_b.id.to_external();
    let space_a1 = create_space(addr, &admin, org_a.id, "matrix-a1", "private").await?;
    let space_a2 = create_space(addr, &admin, org_a.id, "matrix-a2", "private").await?;
    let space_a3 = create_space(addr, &admin, org_a.id, "matrix-a3", "private").await?;
    let space_b1 = create_space(addr, &admin, org_b.id, "matrix-b1", "private").await?;
    let space_a1_external = space_a1.id.to_external();
    let space_a2_external = space_a2.id.to_external();
    let space_a3_external = space_a3.id.to_external();
    let agent1 = create_principal(addr, &admin, "agent", "PR2 Matrix Agent 1").await?;
    let agent2 = create_principal(addr, &admin, "agent", "PR2 Matrix Agent 2").await?;
    let agent3 = create_principal(addr, &admin, "agent", "PR2 Matrix Agent 3").await?;
    let agent4 = create_principal(addr, &admin, "agent", "PR2 Matrix Agent 4").await?;
    let agent1_external = agent1.id.to_external();
    let agent2_external = agent2.id.to_external();
    let agent3_external = agent3.id.to_external();
    let agent4_external = agent4.id.to_external();

    let initial_org_list = request(
        addr,
        "GET",
        &format!("/api/v1/organizations/{org_a_external}/memberships"),
        Some(&admin),
        None,
        None,
    )
    .await?;
    initial_org_list.assert_status(200);
    let initial_org_memberships: ListResponse<OrganizationMembership> = initial_org_list.parse();
    assert_eq!(initial_org_memberships.items.len(), 1);
    assert_eq!(
        initial_org_memberships.items[0].member_role,
        jixia_contracts::MemberRole::Owner
    );

    let create_org_key = ascii_key("pr2-om-create");
    let invite_response = invite_org_member(
        addr,
        &admin,
        &org_a_external,
        &user1_external,
        "member",
        Some(&create_org_key),
    )
    .await?;
    invite_response.assert_status(201);
    let user1_membership: OrganizationMembership = invite_response.parse();
    assert_eq!(
        user1_membership.status,
        jixia_contracts::MembershipStatus::Invited
    );
    assert_eq!(user1_membership.principal_id, user1_id);
    let replay_response = invite_org_member(
        addr,
        &admin,
        &org_a_external,
        &user1_external,
        "member",
        Some(&create_org_key),
    )
    .await?;
    replay_response.assert_status(201);
    let replayed: OrganizationMembership = replay_response.parse();
    assert_eq!(replayed.id, user1_membership.id);
    let conflict_key_response = invite_org_member(
        addr,
        &admin,
        &org_a_external,
        &user1_external,
        "admin",
        Some(&create_org_key),
    )
    .await?;
    conflict_key_response.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    let duplicate_response = invite_org_member(
        addr,
        &admin,
        &org_a_external,
        &user1_external,
        "member",
        Some(&ascii_key("pr2-om-dup")),
    )
    .await?;
    duplicate_response.assert_problem(409, ErrorCode::Conflict);

    let before_accept_list = request(
        addr,
        "GET",
        &format!("/api/v1/organizations/{org_a_external}/memberships"),
        Some(&user1_token),
        None,
        None,
    )
    .await?;
    before_accept_list.assert_problem(403, ErrorCode::Forbidden);

    let accept_key = ascii_key("pr2-om-accept");
    let accept_response = transition_membership(
        addr,
        &user1_token,
        &format!(
            "/api/v1/organizations/{org_a_external}/memberships/{}/transitions",
            user1_membership.id.to_external()
        ),
        "active",
        Some(&accept_key),
    )
    .await?;
    accept_response.assert_status(200);
    let accepted: OrganizationMembership = accept_response.parse();
    assert_eq!(accepted.status, jixia_contracts::MembershipStatus::Active);
    let accept_replay = transition_membership(
        addr,
        &user1_token,
        &format!(
            "/api/v1/organizations/{org_a_external}/memberships/{}/transitions",
            user1_membership.id.to_external()
        ),
        "active",
        Some(&accept_key),
    )
    .await?;
    accept_replay.assert_status(200);
    let accept_replayed: OrganizationMembership = accept_replay.parse();
    assert_eq!(accept_replayed.id, accepted.id);
    assert_eq!(accept_replayed.status, accepted.status);

    let noop_transition = transition_membership(
        addr,
        &admin,
        &format!(
            "/api/v1/organizations/{org_a_external}/memberships/{}/transitions",
            user1_membership.id.to_external()
        ),
        "active",
        Some(&ascii_key("pr2-om-noop")),
    )
    .await?;
    noop_transition.assert_problem(409, ErrorCode::InvalidStateTransition);

    let self_suspend = transition_membership(
        addr,
        &user1_token,
        &format!(
            "/api/v1/organizations/{org_a_external}/memberships/{}/transitions",
            user1_membership.id.to_external()
        ),
        "suspended",
        Some(&ascii_key("pr2-om-self-suspend")),
    )
    .await?;
    self_suspend.assert_problem(403, ErrorCode::Forbidden);

    let unknown_status = transition_membership(
        addr,
        &admin,
        &format!(
            "/api/v1/organizations/{org_a_external}/memberships/{}/transitions",
            user1_membership.id.to_external()
        ),
        "bogus",
        Some(&ascii_key("pr2-om-unknown")),
    )
    .await?;
    unknown_status.assert_problem(400, ErrorCode::ValidationFailed);

    let self_leave = transition_membership(
        addr,
        &user1_token,
        &format!(
            "/api/v1/organizations/{org_a_external}/memberships/{}/transitions",
            user1_membership.id.to_external()
        ),
        "left",
        Some(&ascii_key("pr2-om-leave")),
    )
    .await?;
    self_leave.assert_status(200);
    assert_eq!(
        self_leave.parse::<OrganizationMembership>().status,
        jixia_contracts::MembershipStatus::Left
    );
    let reinvite = invite_org_member(
        addr,
        &admin,
        &org_a_external,
        &user1_external,
        "member",
        Some(&ascii_key("pr2-om-reinvite")),
    )
    .await?;
    reinvite.assert_status(201);
    let user1_active_membership: OrganizationMembership = reinvite.parse();
    assert_ne!(user1_active_membership.id, user1_membership.id);
    let accept_again = transition_membership(
        addr,
        &user1_token,
        &format!(
            "/api/v1/organizations/{org_a_external}/memberships/{}/transitions",
            user1_active_membership.id.to_external()
        ),
        "active",
        Some(&ascii_key("pr2-om-accept2")),
    )
    .await?;
    accept_again.assert_status(200);

    let agent_membership_response = invite_org_member(
        addr,
        &admin,
        &org_a_external,
        &agent1_external,
        "member",
        Some(&ascii_key("pr2-om-agent")),
    )
    .await?;
    agent_membership_response.assert_status(201);
    let agent_membership: OrganizationMembership = agent_membership_response.parse();
    let agent_membership_external = agent_membership.id.to_external();
    let patch_role = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_a_external}/memberships/{agent_membership_external}"),
        Some(&admin),
        Some(&ascii_key("pr2-om-role")),
        Some(&json!({"member_role": "admin"})),
    )
    .await?;
    patch_role.assert_status(200);
    assert_eq!(
        patch_role.parse::<OrganizationMembership>().member_role,
        jixia_contracts::MemberRole::Admin
    );
    let patch_owner = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_a_external}/memberships/{agent_membership_external}"),
        Some(&admin),
        Some(&ascii_key("pr2-om-role")),
        Some(&json!({"member_role": "owner"})),
    )
    .await?;
    patch_owner.assert_status(200);
    let agent_transition_path = format!(
        "/api/v1/organizations/{org_a_external}/memberships/{agent_membership_external}/transitions"
    );
    transition_membership(addr, &admin, &agent_transition_path, "active", None)
        .await?
        .assert_status(200);
    transition_membership(addr, &admin, &agent_transition_path, "suspended", None)
        .await?
        .assert_status(200);
    transition_membership(addr, &admin, &agent_transition_path, "active", None)
        .await?
        .assert_status(200);
    let revoked_agent = transition_membership(
        addr,
        &admin,
        &agent_transition_path,
        "revoked",
        Some(&ascii_key("pr2-om-revoke")),
    )
    .await?;
    revoked_agent.assert_status(200);
    let revoked_from_terminal = transition_membership(
        addr,
        &admin,
        &agent_transition_path,
        "active",
        Some(&ascii_key("pr2-om-revive")),
    )
    .await?;
    revoked_from_terminal.assert_problem(409, ErrorCode::InvalidStateTransition);
    let terminal_role_patch = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_a_external}/memberships/{agent_membership_external}"),
        Some(&admin),
        Some(&ascii_key("pr2-om-terminal")),
        Some(&json!({"member_role": "member"})),
    )
    .await?;
    terminal_role_patch.assert_problem(409, ErrorCode::Conflict);
    for (principal_external, role_tag) in [
        (&agent2_external, "agent2"),
        (&agent3_external, "agent3"),
        (&agent4_external, "agent4"),
    ] {
        invite_org_member(
            addr,
            &admin,
            &org_a_external,
            principal_external,
            "member",
            Some(&ascii_key(&format!("pr2-om-{role_tag}"))),
        )
        .await?
        .assert_status(201);
    }

    let non_manager_create = invite_org_member(
        addr,
        &user1_token,
        &org_a_external,
        &agent2_external,
        "member",
        Some(&ascii_key("pr2-om-forbidden-create")),
    )
    .await?;
    non_manager_create.assert_problem(403, ErrorCode::Forbidden);
    let non_manager_update = request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_a_external}/memberships/{agent_membership_external}"),
        Some(&user1_token),
        Some(&ascii_key("pr2-om-forbidden-update")),
        Some(&json!({"member_role": "member"})),
    )
    .await?;
    non_manager_update.assert_problem(403, ErrorCode::Forbidden);

    let personal_list = request(
        addr,
        "GET",
        &format!(
            "/api/v1/organizations/{}/memberships",
            personal_org.to_external()
        ),
        Some(&admin),
        None,
        None,
    )
    .await?;
    personal_list.assert_status(200);
    let personal_memberships: ListResponse<OrganizationMembership> = personal_list.parse();
    let owner_membership = personal_memberships
        .items
        .iter()
        .find(|membership| membership.principal_id == user1_id)
        .ok_or("missing personal owner membership")?;
    let owner_membership_external = owner_membership.id.to_external();
    let demote_personal_owner = request(
        addr,
        "PATCH",
        &format!(
            "/api/v1/organizations/{}/memberships/{owner_membership_external}",
            personal_org.to_external()
        ),
        Some(&admin),
        Some(&ascii_key("pr2-om-personal-demote")),
        Some(&json!({"member_role": "member"})),
    )
    .await?;
    demote_personal_owner.assert_problem(409, ErrorCode::Conflict);
    let suspend_personal_owner = transition_membership(
        addr,
        &admin,
        &format!(
            "/api/v1/organizations/{}/memberships/{owner_membership_external}/transitions",
            personal_org.to_external()
        ),
        "suspended",
        Some(&ascii_key("pr2-om-personal-suspend")),
    )
    .await?;
    suspend_personal_owner.assert_problem(409, ErrorCode::InvalidStateTransition);
    let self_leave_personal_owner = transition_membership(
        addr,
        &user1_token,
        &format!(
            "/api/v1/organizations/{}/memberships/{owner_membership_external}/transitions",
            personal_org.to_external()
        ),
        "left",
        Some(&ascii_key("pr2-om-personal-leave")),
    )
    .await?;
    self_leave_personal_owner.assert_problem(409, ErrorCode::InvalidStateTransition);

    let space_membership_response = invite_space_member(
        addr,
        &admin,
        &space_a1_external,
        &user2_external,
        Some(&ascii_key("pr2-sm-create")),
    )
    .await?;
    space_membership_response.assert_status(201);
    let user2_space_membership: SpaceMembership = space_membership_response.parse();
    assert_eq!(user2_space_membership.organization_id, org_a.id);
    assert_eq!(
        user2_space_membership.status,
        jixia_contracts::MembershipStatus::Invited
    );
    let duplicate_space = invite_space_member(
        addr,
        &admin,
        &space_a1_external,
        &user2_external,
        Some(&ascii_key("pr2-sm-dup")),
    )
    .await?;
    duplicate_space.assert_problem(409, ErrorCode::Conflict);
    let user2_space_path = format!(
        "/api/v1/spaces/{space_a1_external}/memberships/{}/transitions",
        user2_space_membership.id.to_external()
    );
    transition_membership(addr, &user2_token, &user2_space_path, "active", None)
        .await?
        .assert_status(200);
    let self_space_suspend = transition_membership(
        addr,
        &user2_token,
        &user2_space_path,
        "suspended",
        Some(&ascii_key("pr2-sm-self-suspend")),
    )
    .await?;
    self_space_suspend.assert_problem(403, ErrorCode::Forbidden);
    transition_membership(addr, &admin, &user2_space_path, "suspended", None)
        .await?
        .assert_status(200);
    transition_membership(addr, &admin, &user2_space_path, "active", None)
        .await?
        .assert_status(200);
    transition_membership(addr, &user2_token, &user2_space_path, "left", None)
        .await?
        .assert_status(200);
    let space_reinvite = invite_space_member(
        addr,
        &admin,
        &space_a1_external,
        &user2_external,
        Some(&ascii_key("pr2-sm-reinvite")),
    )
    .await?;
    space_reinvite.assert_status(201);
    let user2_active_space: SpaceMembership = space_reinvite.parse();
    transition_membership(
        addr,
        &user2_token,
        &format!(
            "/api/v1/spaces/{space_a1_external}/memberships/{}/transitions",
            user2_active_space.id.to_external()
        ),
        "active",
        None,
    )
    .await?
    .assert_status(200);
    for (principal_external, tag_part) in [
        (&agent1_external, "s1"),
        (&agent2_external, "s2"),
        (&agent3_external, "s3"),
        (&agent4_external, "s4"),
    ] {
        invite_space_member(
            addr,
            &admin,
            &space_a1_external,
            principal_external,
            Some(&ascii_key(&format!("pr2-sm-{tag_part}"))),
        )
        .await?
        .assert_status(201);
    }
    let user1_space_list = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_a1_external}/memberships"),
        Some(&user1_token),
        None,
        None,
    )
    .await?;
    user1_space_list.assert_problem(403, ErrorCode::Forbidden);
    let user2_space_list = request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_a1_external}/memberships"),
        Some(&user2_token),
        None,
        None,
    )
    .await?;
    user2_space_list.assert_status(200);
    let non_manager_space_create = invite_space_member(
        addr,
        &user1_token,
        &space_a1_external,
        &agent4_external,
        Some(&ascii_key("pr2-sm-forbidden")),
    )
    .await?;
    non_manager_space_create.assert_problem(403, ErrorCode::Forbidden);

    let archived_space = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_a2_external}/transitions"),
        Some(&admin),
        Some(&ascii_key("pr2-space-archive")),
        Some(&json!({"to_status": "archived"})),
    )
    .await?;
    archived_space.assert_status(200);
    let archived_membership_create = invite_space_member(
        addr,
        &admin,
        &space_a2_external,
        &agent1_external,
        Some(&ascii_key("pr2-sm-archived")),
    )
    .await?;
    archived_membership_create.assert_problem(409, ErrorCode::Conflict);
    request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_a2_external}/transitions"),
        Some(&admin),
        Some(&ascii_key("pr2-space-active")),
        Some(&json!({"to_status": "active"})),
    )
    .await?
    .assert_status(200);
    let wrong_space_membership = transition_membership(
        addr,
        &admin,
        &format!(
            "/api/v1/spaces/{space_a3_external}/memberships/{}/transitions",
            user2_active_space.id.to_external()
        ),
        "active",
        None,
    )
    .await?;
    wrong_space_membership.assert_problem(404, ErrorCode::NotFound);

    let roles_list = request(addr, "GET", "/api/v1/roles", Some(&admin), None, None).await?;
    roles_list.assert_status(200);
    let initial_roles: ListResponse<Role> = roles_list.parse();
    let tenant_admin_role = find_role_by_name(&initial_roles.items, "tenant_admin")
        .ok_or("missing built-in tenant_admin role")?
        .clone();
    let tenant_admin_external = tenant_admin_role.id.to_external();
    let user1_initial_roles =
        request(addr, "GET", "/api/v1/roles", Some(&user1_token), None, None).await?;
    user1_initial_roles.assert_status(200);
    assert!(!user1_initial_roles.json()["items"]
        .as_array()
        .ok_or("missing role items")?
        .iter()
        .any(|item| item["id"] == tenant_admin_external));

    request(
        addr,
        "GET",
        &format!("/api/v1/roles/{tenant_admin_external}"),
        Some(&admin),
        None,
        None,
    )
    .await?
    .assert_status(200);
    request(
        addr,
        "GET",
        &format!("/api/v1/roles/{tenant_admin_external}"),
        Some(&user1_token),
        None,
        None,
    )
    .await?
    .assert_problem(403, ErrorCode::Forbidden);

    let tenant_role_response = create_role(
        addr,
        &admin,
        &json!({"scope_kind": "tenant", "name": "tenant_role_general"}),
        Some(&ascii_key("pr2-role-tenant")),
    )
    .await?;
    tenant_role_response.assert_status(201);
    let tenant_role: Role = tenant_role_response.parse();
    let tenant_role_external = tenant_role.id.to_external();
    let reserved_tenant_admin = create_role(
        addr,
        &admin,
        &json!({"scope_kind": "tenant", "name": "tenant_admin"}),
        Some(&ascii_key("pr2-role-reserved")),
    )
    .await?;
    reserved_tenant_admin.assert_problem(409, ErrorCode::Conflict);
    create_role(
        addr,
        &user1_token,
        &json!({"scope_kind": "tenant", "name": "forbidden_role"}),
        Some(&ascii_key("pr2-role-forbidden")),
    )
    .await?
    .assert_problem(403, ErrorCode::Forbidden);

    let org_role_a_response = create_role(
        addr,
        &admin,
        &json!({
            "scope_kind": "organization",
            "organization_id": org_a_external,
            "name": "org_role_a",
            "description": "Org A role"
        }),
        Some(&ascii_key("pr2-role-org-a")),
    )
    .await?;
    org_role_a_response.assert_status(201);
    let org_role_a: Role = org_role_a_response.parse();
    let org_role_a_external = org_role_a.id.to_external();
    let org_role_b_response = create_role(
        addr,
        &admin,
        &json!({
            "scope_kind": "organization",
            "organization_id": org_b_external,
            "name": "org_role_b"
        }),
        Some(&ascii_key("pr2-role-org-b")),
    )
    .await?;
    org_role_b_response.assert_status(201);
    let org_role_b: Role = org_role_b_response.parse();
    let org_role_b_external = org_role_b.id.to_external();
    let extra_org_role_response = create_role(
        addr,
        &admin,
        &json!({
            "scope_kind": "organization",
            "organization_id": org_a_external,
            "name": "org_role_extra"
        }),
        Some(&ascii_key("pr2-role-org-extra")),
    )
    .await?;
    extra_org_role_response.assert_status(201);
    let space_role_response = create_role(
        addr,
        &admin,
        &json!({
            "scope_kind": "space",
            "organization_id": org_a_external,
            "space_id": space_a1_external,
            "name": "space_role_a1"
        }),
        Some(&ascii_key("pr2-role-space-a1")),
    )
    .await?;
    space_role_response.assert_status(201);
    let space_role: Role = space_role_response.parse();
    let space_role_external = space_role.id.to_external();

    for (body, label) in [
        (
            json!({"scope_kind": "tenant", "organization_id": org_a_external, "name": "bad"}),
            "tenant-org",
        ),
        (
            json!({"scope_kind": "organization", "name": "bad"}),
            "org-missing",
        ),
        (
            json!({"scope_kind": "organization", "organization_id": org_a_external, "space_id": space_a1_external, "name": "bad"}),
            "org-space",
        ),
        (
            json!({"scope_kind": "space", "organization_id": org_a_external, "name": "bad"}),
            "space-missing",
        ),
        (
            json!({"scope_kind": "space", "organization_id": org_b_external, "space_id": space_a1_external, "name": "bad"}),
            "space-org-mismatch",
        ),
        (json!({"scope_kind": "tenant", "name": "   "}), "blank-name"),
    ] {
        create_role(
            addr,
            &admin,
            &body,
            Some(&ascii_key(&format!("pr2-role-bad-{label}"))),
        )
        .await?
        .assert_problem(400, ErrorCode::ValidationFailed);
    }

    let get_org_role_user1 = request(
        addr,
        "GET",
        &format!("/api/v1/roles/{org_role_a_external}"),
        Some(&user1_token),
        None,
        None,
    )
    .await?;
    get_org_role_user1.assert_status(200);
    request(
        addr,
        "GET",
        &format!("/api/v1/roles/{org_role_a_external}"),
        Some(&user2_token),
        None,
        None,
    )
    .await?
    .assert_problem(403, ErrorCode::Forbidden);
    let update_org_role = request(
        addr,
        "PATCH",
        &format!("/api/v1/roles/{org_role_a_external}"),
        Some(&admin),
        Some(&ascii_key("pr2-role-update")),
        Some(&json!({"description": null})),
    )
    .await?;
    update_org_role.assert_status(200);
    assert!(update_org_role.parse::<Role>().description.is_none());
    let update_org_role_name = request(
        addr,
        "PATCH",
        &format!("/api/v1/roles/{org_role_a_external}"),
        Some(&admin),
        Some(&ascii_key("pr2-role-update-name")),
        Some(&json!({"name": "org_role_a_renamed", "description": "Updated"})),
    )
    .await?;
    update_org_role_name.assert_status(200);
    let renamed_role: Role = update_org_role_name.parse();
    assert_eq!(renamed_role.name, "org_role_a_renamed");
    assert_eq!(renamed_role.description.as_deref(), Some("Updated"));
    request(
        addr,
        "PATCH",
        &format!("/api/v1/roles/{org_role_a_external}"),
        Some(&user1_token),
        Some(&ascii_key("pr2-role-update-forbidden")),
        Some(&json!({"name": "forbidden"})),
    )
    .await?
    .assert_problem(403, ErrorCode::Forbidden);
    request(
        addr,
        "PATCH",
        &format!("/api/v1/roles/{tenant_admin_external}"),
        Some(&admin),
        Some(&ascii_key("pr2-role-rename-builtin")),
        Some(&json!({"name": "renamed_builtin"})),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    request(
        addr,
        "PATCH",
        &format!("/api/v1/roles/{tenant_role_external}"),
        Some(&admin),
        Some(&ascii_key("pr2-role-rename-reserved")),
        Some(&json!({"name": "tenant_admin"})),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    request(
        addr,
        "PATCH",
        &format!("/api/v1/roles/{tenant_admin_external}"),
        Some(&admin),
        Some(&ascii_key("pr2-role-desc-builtin")),
        Some(&json!({"description": "Built-in description"})),
    )
    .await?
    .assert_status(200);
    request(
        addr,
        "PATCH",
        &format!("/api/v1/roles/{tenant_role_external}"),
        Some(&admin),
        Some(&ascii_key("pr2-role-renamed-general")),
        Some(&json!({"name": "tenant_role_general_v2"})),
    )
    .await?
    .assert_status(200);
    request(
        addr,
        "PATCH",
        &format!("/api/v1/roles/{org_role_a_external}"),
        Some(&admin),
        Some(&ascii_key("pr2-role-null-name")),
        Some(&json!({"name": null})),
    )
    .await?
    .assert_problem(400, ErrorCode::ValidationFailed);
    request(
        addr,
        "GET",
        &format!("/api/v1/roles/{space_role_external}"),
        Some(&user2_token),
        None,
        None,
    )
    .await?
    .assert_status(200);
    let user2_roles = request(addr, "GET", "/api/v1/roles", Some(&user2_token), None, None).await?;
    user2_roles.assert_status(200);
    let user2_roles_parsed: ListResponse<Role> = user2_roles.parse();
    assert!(user2_roles_parsed
        .items
        .iter()
        .any(|role| role.id == space_role.id));
    assert!(!user2_roles_parsed
        .items
        .iter()
        .any(|role| role.id == org_role_a.id));

    let list_permissions_user1 = request(
        addr,
        "GET",
        "/api/v1/permissions",
        Some(&user1_token),
        None,
        None,
    )
    .await?;
    list_permissions_user1.assert_status(200);
    create_permission(
        addr,
        &user1_token,
        &json!({
            "capability_id": capability_id(&tag, 99),
            "risk_level": "low",
            "description": "Forbidden permission"
        }),
        Some(&ascii_key("pr2-perm-forbidden")),
    )
    .await?
    .assert_problem(403, ErrorCode::Forbidden);
    for (body, label) in [
        (
            json!({"capability_id": "bad", "risk_level": "low", "description": "ok"}),
            "bad-cap",
        ),
        (
            json!({"capability_id": capability_id(&tag, 98), "risk_level": "low", "description": "   "}),
            "blank-desc",
        ),
        (
            json!({"capability_id": capability_id(&tag, 97), "risk_level": "low", "description": ""}),
            "empty-desc",
        ),
        (
            json!({
                "capability_id": capability_id(&tag, 96),
                "risk_level": "low",
                "description": "x".repeat(1001)
            }),
            "too-long-desc",
        ),
    ] {
        create_permission(
            addr,
            &admin,
            &body,
            Some(&ascii_key(&format!("pr2-perm-bad-{label}"))),
        )
        .await?
        .assert_problem(400, ErrorCode::ValidationFailed);
    }
    let mut permissions = Vec::new();
    for index in 1..=8usize {
        let permission_response = create_permission(
            addr,
            &admin,
            &json!({
                "capability_id": capability_id(&tag, index),
                "risk_level": "medium",
                "description": format!("Permission {index}")
            }),
            Some(&ascii_key(&format!("pr2-perm-{index}"))),
        )
        .await?;
        permission_response.assert_status(201);
        permissions.push(permission_response.parse::<Permission>());
    }
    let permission_replay = create_permission(
        addr,
        &admin,
        &json!({
            "capability_id": capability_id(&tag, 1),
            "risk_level": "medium",
            "description": "Permission 1"
        }),
        None,
    )
    .await?;
    permission_replay.assert_problem(409, ErrorCode::Conflict);

    let permission1_external = permissions[0].id.to_external();
    let permission2_external = permissions[1].id.to_external();
    let permission3_external = permissions[2].id.to_external();
    let permission4_external = permissions[3].id.to_external();
    let permission5_external = permissions[4].id.to_external();
    let bind_key = ascii_key("pr2-bind");
    let bind_response = bind_permission(
        addr,
        &admin,
        &org_role_a_external,
        &permission1_external,
        Some(&bind_key),
    )
    .await?;
    bind_response.assert_status(200);
    let bound: Permission = bind_response.parse();
    assert_eq!(bound.id, permissions[0].id);
    let bind_replay = bind_permission(
        addr,
        &admin,
        &org_role_a_external,
        &permission1_external,
        Some(&bind_key),
    )
    .await?;
    bind_replay.assert_status(200);
    assert_eq!(bind_replay.parse::<Permission>().id, permissions[0].id);
    bind_permission(
        addr,
        &admin,
        &org_role_a_external,
        &permission1_external,
        Some(&ascii_key("pr2-bind-dup")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    bind_permission(
        addr,
        &admin,
        &org_role_a_external,
        &permission2_external,
        None,
    )
    .await?
    .assert_status(200);
    bind_permission(
        addr,
        &admin,
        &org_role_a_external,
        &permission3_external,
        None,
    )
    .await?
    .assert_status(200);
    bind_permission(
        addr,
        &admin,
        &org_role_a_external,
        "prm_01900000-0000-7000-8000-000000009999",
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    bind_permission(
        addr,
        &user1_token,
        &org_role_a_external,
        &permission4_external,
        Some(&ascii_key("pr2-bind-forbidden")),
    )
    .await?
    .assert_problem(403, ErrorCode::Forbidden);
    let role_permissions = request(
        addr,
        "GET",
        &format!("/api/v1/roles/{org_role_a_external}/permissions"),
        Some(&admin),
        None,
        None,
    )
    .await?;
    role_permissions.assert_status(200);
    let role_permissions_value = role_permissions.json();
    assert!(
        role_permissions_value.get("next_cursor").is_none(),
        "role permission list must not return next_cursor"
    );
    let bound_permissions: ListResponse<Permission> = role_permissions.parse();
    assert_eq!(bound_permissions.items.len(), 3);
    let bound_permission_ids: Vec<String> = bound_permissions
        .items
        .iter()
        .map(|permission| permission.id.to_external())
        .collect();
    assert_strict_descending(&bound_permission_ids);
    let mut expected_bound = vec![
        permission3_external.clone(),
        permission2_external.clone(),
        permission1_external.clone(),
    ];
    expected_bound.sort_by(|left, right| right[4..].cmp(&left[4..]));
    assert_eq!(bound_permission_ids, expected_bound);
    request(
        addr,
        "GET",
        &format!("/api/v1/roles/{org_role_a_external}/permissions"),
        Some(&user2_token),
        None,
        None,
    )
    .await?
    .assert_problem(403, ErrorCode::Forbidden);
    for target in [
        format!("/api/v1/roles/{org_role_a_external}/permissions?limit=5"),
        format!("/api/v1/roles/{org_role_a_external}/permissions?cursor=abc"),
        format!("/api/v1/roles/{org_role_a_external}/permissions?bogus=1"),
    ] {
        request(addr, "GET", &target, Some(&admin), None, None)
            .await?
            .assert_problem(400, ErrorCode::ValidationFailed);
    }
    bind_permission(
        addr,
        &admin,
        &space_role_external,
        &permission4_external,
        None,
    )
    .await?
    .assert_status(200);
    request(
        addr,
        "GET",
        &format!("/api/v1/roles/{space_role_external}/permissions"),
        Some(&user2_token),
        None,
        None,
    )
    .await?
    .assert_status(200);
    bind_permission(
        addr,
        &user2_token,
        &space_role_external,
        &permission5_external,
        Some(&ascii_key("pr2-space-bind-forbidden")),
    )
    .await?
    .assert_problem(403, ErrorCode::Forbidden);
    request(
        addr,
        "DELETE",
        &format!("/api/v1/roles/{space_role_external}/permissions/{permission4_external}"),
        Some(&user2_token),
        Some(&ascii_key("pr2-space-unbind-forbidden")),
        None,
    )
    .await?
    .assert_problem(403, ErrorCode::Forbidden);
    let unbind_key = ascii_key("pr2-unbind");
    let unbind = request(
        addr,
        "DELETE",
        &format!("/api/v1/roles/{org_role_a_external}/permissions/{permission3_external}"),
        Some(&admin),
        Some(&unbind_key),
        None,
    )
    .await?;
    unbind.assert_status(204);
    assert!(unbind.body.is_empty(), "204 response must have empty body");
    let unbind_replay = request(
        addr,
        "DELETE",
        &format!("/api/v1/roles/{org_role_a_external}/permissions/{permission3_external}"),
        Some(&admin),
        Some(&unbind_key),
        None,
    )
    .await?;
    unbind_replay.assert_status(204);
    let unbind_key_conflict = request(
        addr,
        "DELETE",
        &format!("/api/v1/roles/{org_role_a_external}/permissions/{permission1_external}"),
        Some(&admin),
        Some(&unbind_key),
        None,
    )
    .await?;
    unbind_key_conflict.assert_problem(409, ErrorCode::IdempotencyKeyConflict);
    let unauthorized_replay = request(
        addr,
        "DELETE",
        &format!("/api/v1/roles/{org_role_a_external}/permissions/{permission1_external}"),
        Some(&user1_token),
        Some(&unbind_key),
        None,
    )
    .await?;
    unauthorized_replay.assert_problem(403, ErrorCode::Forbidden);
    fixture(&[
        "verify-role-permission-row-count",
        &tenant_external,
        &org_role_a_external,
        &permission1_external,
        "1",
    ])?;
    request(
        addr,
        "DELETE",
        &format!("/api/v1/roles/{org_role_a_external}/permissions/{permission5_external}"),
        Some(&admin),
        Some(&ascii_key("pr2-unbind-missing")),
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);

    let create_assignment_forbidden = create_assignment(
        addr,
        &user1_token,
        &json!({
            "principal_id": user2_external,
            "role_id": org_role_a_external,
            "scope_kind": "organization",
            "organization_id": org_a_external
        }),
        Some(&ascii_key("pr2-assign-forbidden")),
    )
    .await?;
    create_assignment_forbidden.assert_problem(403, ErrorCode::Forbidden);
    let assignment_key = ascii_key("pr2-assign-org");
    let assignment_response = create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": user1_external,
            "role_id": org_role_a_external,
            "scope_kind": "organization",
            "organization_id": org_a_external
        }),
        Some(&assignment_key),
    )
    .await?;
    assignment_response.assert_status(201);
    let user1_org_assignment: PrincipalRoleAssignment = assignment_response.parse();
    let assignment_replay = create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": user1_external,
            "role_id": org_role_a_external,
            "scope_kind": "organization",
            "organization_id": org_a_external
        }),
        Some(&assignment_key),
    )
    .await?;
    assignment_replay.assert_status(201);
    assert_eq!(
        assignment_replay.parse::<PrincipalRoleAssignment>().id,
        user1_org_assignment.id
    );
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": user1_external,
            "role_id": org_role_a_external,
            "scope_kind": "organization",
            "organization_id": org_a_external
        }),
        Some(&ascii_key("pr2-assign-dup")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": user2_external,
            "role_id": tenant_role_external,
            "scope_kind": "tenant"
        }),
        None,
    )
    .await?
    .assert_status(201);
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": user1_external,
            "role_id": space_role_external,
            "scope_kind": "space",
            "organization_id": org_a_external,
            "space_id": space_a1_external
        }),
        None,
    )
    .await?
    .assert_status(201);
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": agent1_external,
            "role_id": org_role_a_external,
            "scope_kind": "organization",
            "organization_id": org_a_external
        }),
        None,
    )
    .await?
    .assert_status(201);
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": agent1_external,
            "role_id": tenant_role_external,
            "scope_kind": "tenant"
        }),
        None,
    )
    .await?
    .assert_status(201);
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": user2_external,
            "role_id": space_role_external,
            "scope_kind": "space",
            "organization_id": org_a_external,
            "space_id": space_a1_external
        }),
        None,
    )
    .await?
    .assert_status(201);

    for (body, label) in [
        (
            json!({
                "principal_id": user1_external,
                "role_id": org_role_a_external,
                "scope_kind": "space",
                "organization_id": org_a_external,
                "space_id": space_a1_external
            }),
            "org-role-space-assignment",
        ),
        (
            json!({
                "principal_id": user1_external,
                "role_id": space_role_external,
                "scope_kind": "space",
                "organization_id": org_a_external,
                "space_id": space_a3_external
            }),
            "space-role-different-space",
        ),
        (
            json!({
                "principal_id": user1_external,
                "role_id": org_role_a_external,
                "scope_kind": "organization",
                "organization_id": org_b_external
            }),
            "org-role-different-org",
        ),
        (
            json!({
                "principal_id": user1_external,
                "role_id": space_role_external,
                "scope_kind": "space",
                "organization_id": org_b_external,
                "space_id": space_a1_external
            }),
            "space-org-mismatch",
        ),
        (
            json!({
                "principal_id": user1_external,
                "role_id": org_role_a_external,
                "scope_kind": "organization"
            }),
            "missing-org",
        ),
        (
            json!({
                "principal_id": user1_external,
                "role_id": tenant_role_external,
                "scope_kind": "tenant",
                "organization_id": org_a_external
            }),
            "tenant-with-org",
        ),
    ] {
        create_assignment(
            addr,
            &admin,
            &body,
            Some(&ascii_key(&format!("pr2-assign-bad-{label}"))),
        )
        .await?
        .assert_problem(400, ErrorCode::ValidationFailed);
    }
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": "usr_01900000-0000-7000-8000-000000009999",
            "role_id": org_role_a_external,
            "scope_kind": "organization",
            "organization_id": org_a_external
        }),
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": swapped_prefix(&user1_external, "agt_"),
            "role_id": org_role_a_external,
            "scope_kind": "organization",
            "organization_id": org_a_external
        }),
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": user1_external,
            "role_id": "rol_01900000-0000-7000-8000-000000009999",
            "scope_kind": "tenant"
        }),
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": user1_external,
            "role_id": org_role_b_external,
            "scope_kind": "organization",
            "organization_id": "org_01900000-0000-7000-8000-000000009999"
        }),
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    let revoked_principal = create_principal(addr, &admin, "agent", "Revoked Agent").await?;
    request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{}/transitions",
            revoked_principal.id.to_external()
        ),
        Some(&admin),
        Some(&ascii_key("pr2-revoke-agent")),
        Some(&json!({"to_status": "revoked"})),
    )
    .await?
    .assert_status(200);
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": revoked_principal.id.to_external(),
            "role_id": org_role_a_external,
            "scope_kind": "organization",
            "organization_id": org_a_external
        }),
        None,
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);

    let user2_assignments_response = request(
        addr,
        "GET",
        "/api/v1/role-assignments",
        Some(&user2_token),
        None,
        None,
    )
    .await?;
    user2_assignments_response.assert_status(200);
    let user2_assignments: ListResponse<PrincipalRoleAssignment> =
        user2_assignments_response.parse();
    assert!(user2_assignments
        .items
        .iter()
        .all(|assignment| assignment.principal_id == user2_id));
    assert_eq!(user2_assignments.items.len(), 2);

    let user2_org_membership_response = invite_org_member(
        addr,
        &admin,
        &org_a_external,
        &user2_external,
        "member",
        Some(&ascii_key("pr2-om-user2")),
    )
    .await?;
    user2_org_membership_response.assert_status(201);
    let user2_org_membership: OrganizationMembership = user2_org_membership_response.parse();
    transition_membership(
        addr,
        &user2_token,
        &format!(
            "/api/v1/organizations/{org_a_external}/memberships/{}/transitions",
            user2_org_membership.id.to_external()
        ),
        "active",
        None,
    )
    .await?
    .assert_status(200);
    request(
        addr,
        "PATCH",
        &format!(
            "/api/v1/organizations/{org_a_external}/memberships/{}",
            user2_org_membership.id.to_external()
        ),
        Some(&admin),
        Some(&ascii_key("pr2-user2-manager")),
        Some(&json!({"member_role": "admin"})),
    )
    .await?
    .assert_status(200);
    let manager_assignments_response = request(
        addr,
        "GET",
        "/api/v1/role-assignments",
        Some(&user2_token),
        None,
        None,
    )
    .await?;
    manager_assignments_response.assert_status(200);
    let manager_assignments: ListResponse<PrincipalRoleAssignment> =
        manager_assignments_response.parse();
    assert!(manager_assignments
        .items
        .iter()
        .any(|assignment| assignment.id == user1_org_assignment.id));
    assert!(manager_assignments
        .items
        .iter()
        .any(|assignment| assignment.scope_kind == jixia_contracts::ScopeKind::Space));
    assert!(manager_assignments
        .items
        .iter()
        .all(
            |assignment| !(assignment.scope_kind == jixia_contracts::ScopeKind::Tenant
                && assignment.principal_id != user2_id)
        ));

    let org_cursor_source = first_cursor(
        addr,
        &admin,
        &format!("/api/v1/organizations/{org_a_external}/memberships"),
    )
    .await?;
    let role_cursor_source = first_cursor(addr, &admin, "/api/v1/roles").await?;
    for (path, limit, cross_cursor) in [
        (
            format!("/api/v1/organizations/{org_a_external}/memberships"),
            2u32,
            role_cursor_source.as_str(),
        ),
        (
            format!("/api/v1/spaces/{space_a1_external}/memberships"),
            2,
            org_cursor_source.as_str(),
        ),
        ("/api/v1/roles".to_owned(), 2, org_cursor_source.as_str()),
        (
            "/api/v1/permissions".to_owned(),
            3,
            org_cursor_source.as_str(),
        ),
        (
            "/api/v1/role-assignments".to_owned(),
            2,
            org_cursor_source.as_str(),
        ),
    ] {
        let ids = paginate_all(addr, &admin, &path, limit).await?;
        assert_strict_descending(&ids);
        assert_list_query_validation(addr, &admin, &path, cross_cursor).await?;
    }

    fixture(&[
        "verify-allowed-write",
        &tenant_external,
        "organization_membership.created",
        "membership",
        &user1_membership.id.to_external(),
        "created",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_external,
        "organization_membership.updated",
        "membership",
        &agent_membership.id.to_external(),
        "updated",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_external,
        "organization_membership.transitioned",
        "membership",
        &agent_membership.id.to_external(),
        "transitioned",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_external,
        "space_membership.created",
        "membership",
        &user2_space_membership.id.to_external(),
        "created",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_external,
        "space_membership.transitioned",
        "membership",
        &user2_space_membership.id.to_external(),
        "transitioned",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_external,
        "role.created",
        "role",
        &tenant_role.id.to_external(),
        "created",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_external,
        "role.updated",
        "role",
        &org_role_a.id.to_external(),
        "updated",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_external,
        "permission.created",
        "permission",
        &permissions[0].id.to_external(),
        "created",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_external,
        "role_permission.created",
        "role",
        &org_role_a.id.to_external(),
        "created",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_external,
        "role_permission.deleted",
        "role",
        &org_role_a.id.to_external(),
        "deleted",
    ])?;
    fixture(&[
        "verify-allowed-write",
        &tenant_external,
        "role_assignment.created",
        "role_assignment",
        &user1_org_assignment.id.to_external(),
        "created",
    ])?;

    let user1_external_owned = user1_id.to_external();
    for action in [
        "organization_membership.list",
        "organization_membership.transition",
        "organization_membership.create",
        "organization_membership.update",
        "space_membership.list",
        "space_membership.create",
        "role.read",
        "role.create",
        "role.update",
        "permission.create",
        "role_permission.bind",
        "role_permission.unbind",
        "role_assignment.create",
    ] {
        fixture(&[
            "verify-audit-deny",
            &tenant_external,
            &user1_external_owned,
            action,
            "1",
        ])?;
    }
    fixture(&[
        "verify-audit-deny",
        &tenant_external,
        &user2_external,
        "role_permission.list",
        "1",
    ])?;
    fixture(&[
        "verify-audit-deny",
        &tenant_external,
        &user2_external,
        "role_permission.bind",
        "1",
    ])?;
    let _ = (
        space_b1.id,
        org_role_b.id,
        permission4_external,
        permission5_external,
        tenant.admin_email,
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave1_pr2_http_security_negatives_and_deleted_space() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_pr2_security(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave1 PR2 security matrix failed: {error}");
    }
}

async fn run_pr2_security(addr: SocketAddr) -> TestResult<()> {
    let tag = support::unique_slug("security");
    let (tenant_a, _) = create_tenant_session(addr, &tag).await?;
    let tenant_a_external = tenant_a.tenant_id.to_external();
    let admin_a = tenant_a.token.clone();
    let other_tag = support::unique_slug(&format!("other-{tag}"));
    let (tenant_b, _) = create_tenant_session(addr, &other_tag).await?;
    let tenant_b_external = tenant_b.tenant_id.to_external();
    let admin_b = tenant_b.token.clone();
    let org_a = create_org(addr, &admin_a, "sec-a").await?;
    let org_a_external = org_a.id.to_external();
    let space_a = create_space(addr, &admin_a, org_a.id, "sec-a", "private").await?;
    let space_a_external = space_a.id.to_external();
    let space_a2 = create_space(addr, &admin_a, org_a.id, "sec-a2", "private").await?;
    let space_a2_external = space_a2.id.to_external();
    let principal_a = create_principal(addr, &admin_a, "agent", "Security Agent A").await?;
    let principal_a_external = principal_a.id.to_external();
    let permission_a_response = create_permission(
        addr,
        &admin_a,
        &json!({
            "capability_id": capability_id(&tag, 1),
            "risk_level": "low",
            "description": "Security permission"
        }),
        Some(&ascii_key("pr2-sec-perm")),
    )
    .await?;
    permission_a_response.assert_status(201);
    let permission_a: Permission = permission_a_response.parse();
    let permission_a_external = permission_a.id.to_external();
    let role_a_response = create_role(
        addr,
        &admin_a,
        &json!({
            "scope_kind": "space",
            "organization_id": org_a_external,
            "space_id": space_a_external,
            "name": "security_space_role"
        }),
        Some(&ascii_key("pr2-sec-role")),
    )
    .await?;
    role_a_response.assert_status(201);
    let role_a: Role = role_a_response.parse();
    let role_a_external = role_a.id.to_external();
    bind_permission(
        addr,
        &admin_a,
        &role_a_external,
        &permission_a_external,
        None,
    )
    .await?
    .assert_status(200);
    let space_membership_a_response = invite_space_member(
        addr,
        &admin_a,
        &space_a_external,
        &principal_a_external,
        Some(&ascii_key("pr2-sec-sm")),
    )
    .await?;
    space_membership_a_response.assert_status(201);
    let space_membership_a: SpaceMembership = space_membership_a_response.parse();
    let space_membership_a_external = space_membership_a.id.to_external();
    let assignment_a_response = create_assignment(
        addr,
        &admin_a,
        &json!({
            "principal_id": principal_a_external,
            "role_id": role_a_external,
            "scope_kind": "space",
            "organization_id": org_a_external,
            "space_id": space_a_external
        }),
        Some(&ascii_key("pr2-sec-assign")),
    )
    .await?;
    assignment_a_response.assert_status(201);
    let assignment_a: PrincipalRoleAssignment = assignment_a_response.parse();
    let org_membership_a_response = invite_org_member(
        addr,
        &admin_a,
        &org_a_external,
        &principal_a_external,
        "member",
        Some(&ascii_key("pr2-sec-om")),
    )
    .await?;
    org_membership_a_response.assert_status(201);
    let org_membership_a: OrganizationMembership = org_membership_a_response.parse();
    let org_membership_a_external = org_membership_a.id.to_external();

    let b = admin_b.as_str();
    request(
        addr,
        "GET",
        &format!("/api/v1/organizations/{org_a_external}/memberships"),
        Some(b),
        None,
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    invite_org_member(
        addr,
        b,
        &org_a_external,
        &principal_a_external,
        "member",
        Some(&ascii_key("pr2-cross-om-create")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    request(
        addr,
        "PATCH",
        &format!("/api/v1/organizations/{org_a_external}/memberships/{org_membership_a_external}"),
        Some(b),
        Some(&ascii_key("pr2-cross-om-update")),
        Some(&json!({"member_role": "admin"})),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    transition_membership(
        addr,
        b,
        &format!("/api/v1/organizations/{org_a_external}/memberships/{org_membership_a_external}/transitions"),
        "active",
        Some(&ascii_key("pr2-cross-om-trans")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_a_external}/memberships"),
        Some(b),
        None,
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    invite_space_member(
        addr,
        b,
        &space_a_external,
        &principal_a_external,
        Some(&ascii_key("pr2-cross-sm-create")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    transition_membership(
        addr,
        b,
        &format!("/api/v1/spaces/{space_a_external}/memberships/{space_membership_a_external}/transitions"),
        "active",
        Some(&ascii_key("pr2-cross-sm-trans")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    request(
        addr,
        "GET",
        &format!("/api/v1/roles/{role_a_external}"),
        Some(b),
        None,
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    request(
        addr,
        "PATCH",
        &format!("/api/v1/roles/{role_a_external}"),
        Some(b),
        Some(&ascii_key("pr2-cross-role-update")),
        Some(&json!({"name": "cross"})),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    request(
        addr,
        "GET",
        &format!("/api/v1/roles/{role_a_external}/permissions"),
        Some(b),
        None,
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    bind_permission(
        addr,
        b,
        &role_a_external,
        &permission_a_external,
        Some(&ascii_key("pr2-cross-bind")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    request(
        addr,
        "DELETE",
        &format!("/api/v1/roles/{role_a_external}/permissions/{permission_a_external}"),
        Some(b),
        Some(&ascii_key("pr2-cross-unbind")),
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    create_role(
        addr,
        b,
        &json!({"scope_kind": "organization", "organization_id": org_a_external, "name": "cross"}),
        Some(&ascii_key("pr2-cross-role-org")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    create_role(
        addr,
        b,
        &json!({
            "scope_kind": "space",
            "organization_id": org_a_external,
            "space_id": space_a_external,
            "name": "cross"
        }),
        Some(&ascii_key("pr2-cross-role-space")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    create_assignment(
        addr,
        b,
        &json!({
            "principal_id": principal_a_external,
            "role_id": role_a_external,
            "scope_kind": "space",
            "organization_id": org_a_external,
            "space_id": space_a_external
        }),
        Some(&ascii_key("pr2-cross-assign")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    for path in [
        "/api/v1/roles",
        "/api/v1/permissions",
        "/api/v1/role-assignments",
    ] {
        let response = request(addr, "GET", path, Some(b), None, None).await?;
        response.assert_status(200);
        let items = response.json()["items"]
            .as_array()
            .ok_or("missing list items")?
            .clone();
        assert!(!items.iter().any(|item| item["id"] == role_a_external));
        assert!(!items
            .iter()
            .any(|item| item["id"] == assignment_a.id.to_external()));
        if path == "/api/v1/permissions" {
            assert!(
                items.is_empty(),
                "tenant B permissions list leaked tenant A rows"
            );
        }
    }
    let cross_permission = create_permission(
        addr,
        b,
        &json!({
            "capability_id": capability_id(&tag, 1),
            "risk_level": "low",
            "description": "Tenant B same capability"
        }),
        Some(&ascii_key("pr2-cross-perm")),
    )
    .await?;
    cross_permission.assert_status(201);
    assert_ne!(cross_permission.parse::<Permission>().id, permission_a.id);
    let list_b = request(addr, "GET", "/api/v1/permissions", Some(b), None, None).await?;
    let list_b_items = list_b.json()["items"]
        .as_array()
        .ok_or("missing permissions")?
        .clone();
    assert!(list_b_items
        .iter()
        .all(|item| item["id"] != permission_a_external));

    let deleted_transition = request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_a_external}/transitions"),
        Some(&admin_a),
        Some(&ascii_key("pr2-sec-space-delete")),
        Some(&json!({"to_status": "deleted"})),
    )
    .await?;
    deleted_transition.assert_status(200);
    request(
        addr,
        "GET",
        &format!("/api/v1/spaces/{space_a_external}/memberships"),
        Some(&admin_a),
        None,
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    invite_space_member(
        addr,
        &admin_a,
        &space_a_external,
        &principal_a_external,
        Some(&ascii_key("pr2-sec-sm-deleted")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    transition_membership(
        addr,
        &admin_a,
        &format!("/api/v1/spaces/{space_a_external}/memberships/{space_membership_a_external}/transitions"),
        "active",
        Some(&ascii_key("pr2-sec-sm-deleted-trans")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    request(
        addr,
        "GET",
        &format!("/api/v1/roles/{role_a_external}"),
        Some(&admin_a),
        None,
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    request(
        addr,
        "PATCH",
        &format!("/api/v1/roles/{role_a_external}"),
        Some(&admin_a),
        Some(&ascii_key("pr2-sec-role-deleted")),
        Some(&json!({"name": "deleted_space_role"})),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    request(
        addr,
        "GET",
        &format!("/api/v1/roles/{role_a_external}/permissions"),
        Some(&admin_a),
        None,
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    bind_permission(
        addr,
        &admin_a,
        &role_a_external,
        &permission_a_external,
        Some(&ascii_key("pr2-sec-bind-deleted")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    request(
        addr,
        "DELETE",
        &format!("/api/v1/roles/{role_a_external}/permissions/{permission_a_external}"),
        Some(&admin_a),
        Some(&ascii_key("pr2-sec-unbind-deleted")),
        None,
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    create_role(
        addr,
        &admin_a,
        &json!({
            "scope_kind": "space",
            "organization_id": org_a_external,
            "space_id": space_a_external,
            "name": "deleted"
        }),
        Some(&ascii_key("pr2-sec-create-role-deleted")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    create_assignment(
        addr,
        &admin_a,
        &json!({
            "principal_id": principal_a_external,
            "role_id": role_a_external,
            "scope_kind": "space",
            "organization_id": org_a_external,
            "space_id": space_a_external
        }),
        Some(&ascii_key("pr2-sec-assign-deleted")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    let roles_after_delete =
        request(addr, "GET", "/api/v1/roles", Some(&admin_a), None, None).await?;
    roles_after_delete.assert_status(200);
    assert!(!roles_after_delete.json()["items"]
        .as_array()
        .ok_or("missing roles")?
        .iter()
        .any(|item| item["id"] == role_a_external));
    let assignments_after_delete = request(
        addr,
        "GET",
        "/api/v1/role-assignments",
        Some(&admin_a),
        None,
        None,
    )
    .await?;
    assignments_after_delete.assert_status(200);
    assert!(!assignments_after_delete.json()["items"]
        .as_array()
        .ok_or("missing assignments")?
        .iter()
        .any(|item| item["id"] == assignment_a.id.to_external()));
    let _ = tenant_b_external;

    let org_status = create_org(addr, &admin_a, "sec-archived").await?;
    let org_status_external = org_status.id.to_external();
    let space_status =
        create_space(addr, &admin_a, org_status.id, "sec-archived", "private").await?;
    let space_status_external = space_status.id.to_external();
    let suspended = request(
        addr,
        "POST",
        &format!("/api/v1/organizations/{org_status_external}/transitions"),
        Some(&admin_a),
        Some(&ascii_key("pr2-org-suspend")),
        Some(&json!({"to_status": "suspended"})),
    )
    .await?;
    suspended.assert_status(200);
    invite_org_member(
        addr,
        &admin_a,
        &org_status_external,
        &principal_a_external,
        "member",
        Some(&ascii_key("pr2-org-suspended-invite")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    invite_space_member(
        addr,
        &admin_a,
        &space_status_external,
        &principal_a_external,
        Some(&ascii_key("pr2-space-suspended-invite")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    request(
        addr,
        "POST",
        &format!("/api/v1/organizations/{org_status_external}/transitions"),
        Some(&admin_a),
        Some(&ascii_key("pr2-org-react-active")),
        Some(&json!({"to_status": "active"})),
    )
    .await?
    .assert_status(200);
    let org_role_status = create_role(
        addr,
        &admin_a,
        &json!({
            "scope_kind": "organization",
            "organization_id": org_status_external,
            "name": "status_org_role"
        }),
        Some(&ascii_key("pr2-status-org-role")),
    )
    .await?;
    org_role_status.assert_status(201);
    let org_role_status: Role = org_role_status.parse();
    let space_role_status = create_role(
        addr,
        &admin_a,
        &json!({
            "scope_kind": "space",
            "organization_id": org_status_external,
            "space_id": space_status_external,
            "name": "status_space_role"
        }),
        Some(&ascii_key("pr2-status-space-role")),
    )
    .await?;
    space_role_status.assert_status(201);
    let space_role_status: Role = space_role_status.parse();
    request(
        addr,
        "POST",
        &format!("/api/v1/organizations/{org_status_external}/transitions"),
        Some(&admin_a),
        Some(&ascii_key("pr2-org-archive")),
        Some(&json!({"to_status": "archived"})),
    )
    .await?
    .assert_status(200);
    invite_org_member(
        addr,
        &admin_a,
        &org_status_external,
        &principal_a_external,
        "member",
        Some(&ascii_key("pr2-org-archived-invite")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    invite_space_member(
        addr,
        &admin_a,
        &space_status_external,
        &principal_a_external,
        Some(&ascii_key("pr2-space-org-archived-invite")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    create_role(
        addr,
        &admin_a,
        &json!({
            "scope_kind": "organization",
            "organization_id": org_status_external,
            "name": "archived_org_role"
        }),
        Some(&ascii_key("pr2-org-archived-role")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    create_role(
        addr,
        &admin_a,
        &json!({
            "scope_kind": "space",
            "organization_id": org_status_external,
            "space_id": space_status_external,
            "name": "archived_org_space_role"
        }),
        Some(&ascii_key("pr2-org-archived-space-role")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    create_assignment(
        addr,
        &admin_a,
        &json!({
            "principal_id": principal_a_external,
            "role_id": org_role_status.id.to_external(),
            "scope_kind": "organization",
            "organization_id": org_status_external
        }),
        Some(&ascii_key("pr2-org-archived-assign-org")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    create_assignment(
        addr,
        &admin_a,
        &json!({
            "principal_id": principal_a_external,
            "role_id": space_role_status.id.to_external(),
            "scope_kind": "space",
            "organization_id": org_status_external,
            "space_id": space_status_external
        }),
        Some(&ascii_key("pr2-org-archived-assign-space")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    let _ = (org_a.id, tenant_a_external, space_a2_external);
    Ok(())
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

async fn race_requests(
    addr: SocketAddr,
    method: &str,
    path: &str,
    token: &str,
    key_prefix: &str,
    body: Option<Value>,
    count: usize,
) -> TestResult<Vec<HttpResponse>> {
    let barrier = Arc::new(tokio::sync::Barrier::new(count));
    let mut tasks = Vec::with_capacity(count);
    for index in 0..count {
        let method = method.to_owned();
        let path = path.to_owned();
        let token = token.to_owned();
        let key = ascii_key(&format!("{key_prefix}-{index}"));
        let body = body.clone();
        let barrier = Arc::clone(&barrier);
        tasks.push(tokio::spawn(async move {
            barrier.wait().await;
            request(
                addr,
                &method,
                &path,
                Some(token.as_str()),
                Some(key.as_str()),
                body.as_ref(),
            )
            .await
        }));
    }
    let mut responses = Vec::with_capacity(count);
    for task in tasks {
        responses.push(task.await??);
    }
    Ok(responses)
}

fn count_status(responses: &[HttpResponse], status: u16) -> usize {
    responses
        .iter()
        .filter(|response| response.status == status)
        .count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave1_pr2_concurrency_races_and_deadlocks() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_pr2_concurrency(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave1 PR2 concurrency suite failed: {error}");
    }
}

async fn run_pr2_concurrency(addr: SocketAddr) -> TestResult<()> {
    let tag = unique("race");
    let (tenant, _) = create_tenant_session(addr, &tag).await?;
    let tenant_external = tenant.tenant_id.to_external();
    let admin = tenant.token.clone();
    let org = create_org(addr, &admin, "race").await?;
    let org_external = org.id.to_external();
    let space = create_space(addr, &admin, org.id, "race", "private").await?;
    let space_external = space.id.to_external();
    let role_response = create_role(
        addr,
        &admin,
        &json!({
            "scope_kind": "organization",
            "organization_id": org_external,
            "name": "race_org_role"
        }),
        Some(&ascii_key("pr2-race-role")),
    )
    .await?;
    role_response.assert_status(201);
    let role: Role = role_response.parse();
    let role_external = role.id.to_external();
    let permission_response = create_permission(
        addr,
        &admin,
        &json!({
            "capability_id": capability_id(&tag, 1),
            "risk_level": "high",
            "description": "Race permission"
        }),
        Some(&ascii_key("pr2-race-perm")),
    )
    .await?;
    permission_response.assert_status(201);
    let permission: Permission = permission_response.parse();
    let permission_external = permission.id.to_external();
    let principal_org = create_principal(addr, &admin, "agent", "Race Org Target").await?;
    let principal_space = create_principal(addr, &admin, "agent", "Race Space Target").await?;
    let principal_org_transition =
        create_principal(addr, &admin, "agent", "Race Org Trans").await?;
    let principal_space_transition =
        create_principal(addr, &admin, "agent", "Race Space Trans").await?;
    let principal_assignment =
        create_principal(addr, &admin, "agent", "Race Assign Target").await?;
    let org_transition_invite = invite_org_member(
        addr,
        &admin,
        &org_external,
        &principal_org_transition.id.to_external(),
        "member",
        Some(&ascii_key("pr2-race-om-invite")),
    )
    .await?;
    org_transition_invite.assert_status(201);
    let org_transition_membership: OrganizationMembership = org_transition_invite.parse();
    let space_transition_invite = invite_space_member(
        addr,
        &admin,
        &space_external,
        &principal_space_transition.id.to_external(),
        Some(&ascii_key("pr2-race-sm-invite")),
    )
    .await?;
    space_transition_invite.assert_status(201);
    let space_transition_membership: SpaceMembership = space_transition_invite.parse();

    let baseline_deadlocks = fixture_deadlock_count()?;
    let baseline_log_markers = container_log_deadlock_markers();

    let org_invites = race_requests(
        addr,
        "POST",
        &format!("/api/v1/organizations/{org_external}/memberships"),
        &admin,
        "pr2-race-org-invite",
        Some(json!({
            "principal_id": principal_org.id.to_external(),
            "member_role": "member"
        })),
        16,
    )
    .await?;
    assert_eq!(count_status(&org_invites, 201), 1, "org invite 201 count");
    assert_eq!(count_status(&org_invites, 409), 15, "org invite 409 count");
    for response in &org_invites {
        if response.status == 409 {
            response.assert_problem(409, ErrorCode::Conflict);
        }
    }
    let winner_org_membership = org_invites
        .iter()
        .find(|response| response.status == 201)
        .ok_or("missing org invite winner")?
        .parse::<OrganizationMembership>();
    fixture(&[
        "verify-organization-membership-row-count",
        &tenant_external,
        &org_external,
        &principal_org.id.to_external(),
        "1",
    ])?;
    fixture(&[
        "verify-event-count",
        &tenant_external,
        "organization_membership.created",
        &winner_org_membership.id.to_external(),
        "1",
    ])?;

    let space_invites = race_requests(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_external}/memberships"),
        &admin,
        "pr2-race-space-invite",
        Some(json!({"principal_id": principal_space.id.to_external()})),
        16,
    )
    .await?;
    assert_eq!(
        count_status(&space_invites, 201),
        1,
        "space invite 201 count"
    );
    assert_eq!(
        count_status(&space_invites, 409),
        15,
        "space invite 409 count"
    );
    for response in &space_invites {
        if response.status == 409 {
            response.assert_problem(409, ErrorCode::Conflict);
        }
    }
    let winner_space_membership = space_invites
        .iter()
        .find(|response| response.status == 201)
        .ok_or("missing space invite winner")?
        .parse::<SpaceMembership>();
    fixture(&[
        "verify-space-membership-row-count",
        &tenant_external,
        &space_external,
        &principal_space.id.to_external(),
        "1",
    ])?;
    fixture(&[
        "verify-event-count",
        &tenant_external,
        "space_membership.created",
        &winner_space_membership.id.to_external(),
        "1",
    ])?;

    let org_transition_responses = race_requests(
        addr,
        "POST",
        &format!(
            "/api/v1/organizations/{org_external}/memberships/{}/transitions",
            org_transition_membership.id.to_external()
        ),
        &admin,
        "pr2-race-org-terminal",
        Some(json!({"to_status": "revoked"})),
        16,
    )
    .await?;
    assert_eq!(count_status(&org_transition_responses, 200), 1);
    assert_eq!(count_status(&org_transition_responses, 409), 15);
    for response in &org_transition_responses {
        if response.status == 409 {
            response.assert_problem(409, ErrorCode::InvalidStateTransition);
        }
    }
    fixture(&[
        "verify-event-count",
        &tenant_external,
        "organization_membership.transitioned",
        &org_transition_membership.id.to_external(),
        "1",
    ])?;

    let space_transition_responses = race_requests(
        addr,
        "POST",
        &format!(
            "/api/v1/spaces/{space_external}/memberships/{}/transitions",
            space_transition_membership.id.to_external()
        ),
        &admin,
        "pr2-race-space-terminal",
        Some(json!({"to_status": "revoked"})),
        16,
    )
    .await?;
    assert_eq!(count_status(&space_transition_responses, 200), 1);
    assert_eq!(count_status(&space_transition_responses, 409), 15);
    for response in &space_transition_responses {
        if response.status == 409 {
            response.assert_problem(409, ErrorCode::InvalidStateTransition);
        }
    }
    fixture(&[
        "verify-event-count",
        &tenant_external,
        "space_membership.transitioned",
        &space_transition_membership.id.to_external(),
        "1",
    ])?;

    let bind_responses = race_requests(
        addr,
        "POST",
        &format!("/api/v1/roles/{role_external}/permissions"),
        &admin,
        "pr2-race-bind",
        Some(json!({"permission_id": permission_external})),
        16,
    )
    .await?;
    assert_eq!(count_status(&bind_responses, 200), 1, "bind 200 count");
    assert_eq!(count_status(&bind_responses, 409), 15, "bind 409 count");
    for response in &bind_responses {
        if response.status == 409 {
            response.assert_problem(409, ErrorCode::Conflict);
        }
    }
    fixture(&[
        "verify-role-permission-row-count",
        &tenant_external,
        &role_external,
        &permission_external,
        "1",
    ])?;
    fixture(&[
        "verify-event-count",
        &tenant_external,
        "role_permission.created",
        &role_external,
        "1",
    ])?;
    let unbind_responses = race_requests(
        addr,
        "DELETE",
        &format!("/api/v1/roles/{role_external}/permissions/{permission_external}"),
        &admin,
        "pr2-race-unbind",
        None,
        16,
    )
    .await?;
    assert_eq!(count_status(&unbind_responses, 204), 1, "unbind 204 count");
    assert_eq!(count_status(&unbind_responses, 404), 15, "unbind 404 count");
    for response in &unbind_responses {
        if response.status == 404 {
            response.assert_problem(404, ErrorCode::NotFound);
        }
    }
    fixture(&[
        "verify-role-permission-row-count",
        &tenant_external,
        &role_external,
        &permission_external,
        "0",
    ])?;
    fixture(&[
        "verify-event-count",
        &tenant_external,
        "role_permission.deleted",
        &role_external,
        "1",
    ])?;

    let assignment_responses = race_requests(
        addr,
        "POST",
        "/api/v1/role-assignments",
        &admin,
        "pr2-race-assignment",
        Some(json!({
            "principal_id": principal_assignment.id.to_external(),
            "role_id": role_external,
            "scope_kind": "organization",
            "organization_id": org_external
        })),
        16,
    )
    .await?;
    assert_eq!(count_status(&assignment_responses, 201), 1);
    assert_eq!(count_status(&assignment_responses, 409), 15);
    for response in &assignment_responses {
        if response.status == 409 {
            response.assert_problem(409, ErrorCode::Conflict);
        }
    }
    let winner_assignment = assignment_responses
        .iter()
        .find(|response| response.status == 201)
        .ok_or("missing role assignment winner")?
        .parse::<PrincipalRoleAssignment>();
    fixture(&[
        "verify-role-assignment-row-count",
        &tenant_external,
        &principal_assignment.id.to_external(),
        &role_external,
        "organization",
        &org_external,
        "-",
        "1",
    ])?;
    fixture(&[
        "verify-event-count",
        &tenant_external,
        "role_assignment.created",
        &winner_assignment.id.to_external(),
        "1",
    ])?;

    let after_deadlocks = fixture_deadlock_count()?;
    let deadlock_delta = after_deadlocks - baseline_deadlocks;
    println!("DEADLOCK_SOURCE pg_stat_database delta={deadlock_delta} baseline={baseline_deadlocks} after={after_deadlocks}");
    assert_eq!(deadlock_delta, 0, "postgres deadlock counter increased");
    let after_log_markers = container_log_deadlock_markers();
    if let (Some(before), Some(after)) = (baseline_log_markers, after_log_markers) {
        println!("DEADLOCK_SOURCE container_logs baseline={before} after={after}");
        assert_eq!(after, before, "container logs gained 40P01 markers");
    } else {
        println!("DEADLOCK_SOURCE container_logs unavailable");
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave1_pr2_concurrency_principal_revocation_interleavings() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_pr2_revocation_interleavings(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave1 PR2 revocation interleaving suite failed: {error}");
    }
}

async fn run_pr2_revocation_interleavings(addr: SocketAddr) -> TestResult<()> {
    let tag = unique("revoke-race");
    let (tenant, _) = create_tenant_session(addr, &tag).await?;
    let tenant_external = tenant.tenant_id.to_external();
    let admin = tenant.token.clone();
    let org = create_org(addr, &admin, "revoke-race").await?;
    let org_external = org.id.to_external();
    let space = create_space(addr, &admin, org.id, "revoke-race", "private").await?;
    let space_external = space.id.to_external();
    let role_response = create_role(
        addr,
        &admin,
        &json!({
            "scope_kind": "organization",
            "organization_id": org_external,
            "name": "revoke_race_role"
        }),
        Some(&ascii_key("pr2-revoke-race-role")),
    )
    .await?;
    role_response.assert_status(201);
    let role: Role = role_response.parse();
    let role_external = role.id.to_external();
    let baseline_deadlocks = fixture_deadlock_count()?;
    let baseline_log_markers = container_log_deadlock_markers();
    for round in 0..4usize {
        let principal = create_principal(
            addr,
            &admin,
            "agent",
            &format!("Revoke Race Target {round}"),
        )
        .await?;
        let principal_external = principal.id.to_external();
        let barrier = Arc::new(tokio::sync::Barrier::new(4));
        let revoke_token = admin.clone();
        let revoke_barrier = Arc::clone(&barrier);
        let revoke_path = format!("/api/v1/principals/{principal_external}/transitions");
        let revoke_task = tokio::spawn(async move {
            revoke_barrier.wait().await;
            request(
                addr,
                "POST",
                &revoke_path,
                Some(revoke_token.as_str()),
                Some(ascii_key("pr2-revoke-race-revoke").as_str()),
                Some(&json!({"to_status": "revoked"})),
            )
            .await
        });
        let org_token = admin.clone();
        let org_barrier = Arc::clone(&barrier);
        let org_path = format!("/api/v1/organizations/{org_external}/memberships");
        let org_principal = principal_external.clone();
        let org_task = tokio::spawn(async move {
            org_barrier.wait().await;
            request(
                addr,
                "POST",
                &org_path,
                Some(org_token.as_str()),
                Some(ascii_key("pr2-revoke-race-org").as_str()),
                Some(&json!({"principal_id": org_principal, "member_role": "member"})),
            )
            .await
        });
        let space_token = admin.clone();
        let space_barrier = Arc::clone(&barrier);
        let space_path = format!("/api/v1/spaces/{space_external}/memberships");
        let space_principal = principal_external.clone();
        let space_task = tokio::spawn(async move {
            space_barrier.wait().await;
            request(
                addr,
                "POST",
                &space_path,
                Some(space_token.as_str()),
                Some(ascii_key("pr2-revoke-race-space").as_str()),
                Some(&json!({"principal_id": space_principal})),
            )
            .await
        });
        let assign_token = admin.clone();
        let assign_barrier = Arc::clone(&barrier);
        let assign_principal = principal_external.clone();
        let assign_role = role_external.clone();
        let assign_org = org_external.clone();
        let assign_task = tokio::spawn(async move {
            assign_barrier.wait().await;
            request(
                addr,
                "POST",
                "/api/v1/role-assignments",
                Some(assign_token.as_str()),
                Some(ascii_key("pr2-revoke-race-assign").as_str()),
                Some(&json!({
                    "principal_id": assign_principal,
                    "role_id": assign_role,
                    "scope_kind": "organization",
                    "organization_id": assign_org
                })),
            )
            .await
        });
        let revoke_response = revoke_task.await??;
        let org_response = org_task.await??;
        let space_response = space_task.await??;
        let assign_response = assign_task.await??;
        revoke_response.assert_status(200);
        for response in [&org_response, &space_response, &assign_response] {
            match response.status {
                201 => {}
                409 => {
                    response.assert_problem(409, ErrorCode::Conflict);
                }
                other => {
                    return Err(format!(
                        "round {round} unexpected principal race status {other}: {}",
                        response.text()
                    )
                    .into())
                }
            }
        }
        fixture(&[
            "verify-organization-membership-row-count",
            &tenant_external,
            &org_external,
            &principal_external,
            if org_response.status == 201 { "1" } else { "0" },
        ])?;
        fixture(&[
            "verify-space-membership-row-count",
            &tenant_external,
            &space_external,
            &principal_external,
            if space_response.status == 201 {
                "1"
            } else {
                "0"
            },
        ])?;
        fixture(&[
            "verify-role-assignment-row-count",
            &tenant_external,
            &principal_external,
            &role_external,
            "organization",
            &org_external,
            "-",
            if assign_response.status == 201 {
                "1"
            } else {
                "0"
            },
        ])?;
    }
    let revoked_principal = create_principal(addr, &admin, "agent", "Already Revoked").await?;
    request(
        addr,
        "POST",
        &format!(
            "/api/v1/principals/{}/transitions",
            revoked_principal.id.to_external()
        ),
        Some(&admin),
        Some(&ascii_key("pr2-revoke-first")),
        Some(&json!({"to_status": "revoked"})),
    )
    .await?
    .assert_status(200);
    invite_org_member(
        addr,
        &admin,
        &org_external,
        &revoked_principal.id.to_external(),
        "member",
        Some(&ascii_key("pr2-revoked-org")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    invite_space_member(
        addr,
        &admin,
        &space_external,
        &revoked_principal.id.to_external(),
        Some(&ascii_key("pr2-revoked-space")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": revoked_principal.id.to_external(),
            "role_id": role_external,
            "scope_kind": "organization",
            "organization_id": org_external
        }),
        Some(&ascii_key("pr2-revoked-assign")),
    )
    .await?
    .assert_problem(409, ErrorCode::Conflict);
    fixture(&[
        "verify-organization-membership-row-count",
        &tenant_external,
        &org_external,
        &revoked_principal.id.to_external(),
        "0",
    ])?;
    fixture(&[
        "verify-space-membership-row-count",
        &tenant_external,
        &space_external,
        &revoked_principal.id.to_external(),
        "0",
    ])?;
    fixture(&[
        "verify-role-assignment-row-count",
        &tenant_external,
        &revoked_principal.id.to_external(),
        &role_external,
        "organization",
        &org_external,
        "-",
        "0",
    ])?;
    let after_deadlocks = fixture_deadlock_count()?;
    let deadlock_delta = after_deadlocks - baseline_deadlocks;
    println!("DEADLOCK_SOURCE revocation_pg_stat_database delta={deadlock_delta}");
    assert_eq!(deadlock_delta, 0, "postgres deadlock counter increased");
    let after_log_markers = container_log_deadlock_markers();
    if let (Some(before), Some(after)) = (baseline_log_markers, after_log_markers) {
        println!("DEADLOCK_SOURCE revocation_container_logs baseline={before} after={after}");
        assert_eq!(after, before, "container logs gained 40P01 markers");
    }
    Ok(())
}

#[test]
fn wave1_pr2_debug_logs_secret_canary() {
    if !configured() {
        return;
    }
    let outcome = run_pr2_debug_canary();
    if let Err(error) = outcome {
        panic!("wave1 PR2 debug secret canary failed: {error}");
    }
}

fn run_pr2_debug_canary() -> TestResult<()> {
    let nonce = support::unique("pr2-canary");
    let slug = format!("pr2-canary-{nonce}");
    let admin_email = format!("pr2-canary-admin-{nonce}@example.com");
    let admin_password = format!("Canary-Pr2-Admin-{nonce}!");
    let system_token = std::env::var("JIXIA_SYSTEM_TOKEN")?;
    let token_pepper = std::env::var("JIXIA_TOKEN_PEPPER")?;
    let app_password = std::env::var("JIXIA_APP_PASSWORD")?;
    let server = support::spawn_server(&[("JIXIA_LOG", "debug")], true)?;
    let addr = server.addr;
    let mut tokens: Vec<String> = Vec::new();
    let outcome = (|| -> TestResult<()> {
        let system_auth_value = format!("Bearer {system_token}");
        let created = support::post_json(
            addr,
            "/api/v1/system/tenants",
            &[("Authorization", system_auth_value.as_str())],
            &json!({
                "slug": slug,
                "name": "PR2 Canary Tenant",
                "initial_admin": {
                    "email": admin_email,
                    "display_name": "PR2 Canary Admin",
                    "password": admin_password
                }
            }),
        )?;
        assert_eq!(created.status, 201);
        let login = support::post_json(
            addr,
            "/api/v1/auth/login",
            &[],
            &json!({"tenant_slug": slug, "email": admin_email, "password": admin_password}),
        )?;
        assert_eq!(login.status, 200);
        let session: AuthSessionResponse = serde_json::from_slice(&login.body)?;
        let admin_token = session.access_token;
        tokens.push(admin_token.clone());
        let admin_auth = format!("Bearer {admin_token}");
        let org_key = format!("canary-org-{nonce}");
        let org_response = support::post_json(
            addr,
            "/api/v1/organizations",
            &[
                ("Authorization", admin_auth.as_str()),
                ("Idempotency-Key", org_key.as_str()),
            ],
            &json!({"slug": format!("canary-org-{nonce}"), "name": "Canary Org"}),
        )?;
        assert_eq!(org_response.status, 201);
        let org: Organization = serde_json::from_slice(&org_response.body)?;
        let org_external = org.id.to_external();
        let space_key = format!("canary-space-{nonce}");
        let space_response = support::post_json(
            addr,
            "/api/v1/spaces",
            &[
                ("Authorization", admin_auth.as_str()),
                ("Idempotency-Key", space_key.as_str()),
            ],
            &json!({
                "organization_id": org_external,
                "slug": format!("canary-space-{nonce}"),
                "name": "Canary Space",
                "visibility": "private"
            }),
        )?;
        assert_eq!(space_response.status, 201);
        let space: Space = serde_json::from_slice(&space_response.body)?;
        let space_external = space.id.to_external();
        let principal_response = support::post_json(
            addr,
            "/api/v1/principals",
            &[("Authorization", admin_auth.as_str())],
            &json!({"kind": "agent", "display_name": "Canary Agent"}),
        )?;
        assert_eq!(principal_response.status, 201);
        let principal: Principal = serde_json::from_slice(&principal_response.body)?;
        let principal_external = principal.id.to_external();
        let membership_key = format!("canary-om-{nonce}");
        let membership_response = support::post_json(
            addr,
            &format!("/api/v1/organizations/{org_external}/memberships"),
            &[
                ("Authorization", admin_auth.as_str()),
                ("Idempotency-Key", membership_key.as_str()),
            ],
            &json!({"principal_id": principal_external, "member_role": "member"}),
        )?;
        assert_eq!(membership_response.status, 201);
        let membership: OrganizationMembership = serde_json::from_slice(&membership_response.body)?;
        let role_key = format!("canary-role-{nonce}");
        let role_response = support::post_json(
            addr,
            "/api/v1/roles",
            &[
                ("Authorization", admin_auth.as_str()),
                ("Idempotency-Key", role_key.as_str()),
            ],
            &json!({
                "scope_kind": "organization",
                "organization_id": org_external,
                "name": "Canary Role"
            }),
        )?;
        assert_eq!(role_response.status, 201);
        let role: Role = serde_json::from_slice(&role_response.body)?;
        let role_external = role.id.to_external();
        let permission_key = format!("canary-perm-{nonce}");
        let permission_response = support::post_json(
            addr,
            "/api/v1/permissions",
            &[
                ("Authorization", admin_auth.as_str()),
                ("Idempotency-Key", permission_key.as_str()),
            ],
            &json!({
                "capability_id": capability_id(&nonce, 1),
                "risk_level": "low",
                "description": "Canary permission"
            }),
        )?;
        assert_eq!(permission_response.status, 201);
        let permission: Permission = serde_json::from_slice(&permission_response.body)?;
        let permission_external = permission.id.to_external();
        let bind_key = format!("canary-bind-{nonce}");
        let bind_response = support::post_json(
            addr,
            &format!("/api/v1/roles/{role_external}/permissions"),
            &[
                ("Authorization", admin_auth.as_str()),
                ("Idempotency-Key", bind_key.as_str()),
            ],
            &json!({"permission_id": permission_external}),
        )?;
        assert_eq!(bind_response.status, 200);
        let assignment_key = format!("canary-assign-{nonce}");
        let assignment_response = support::post_json(
            addr,
            "/api/v1/role-assignments",
            &[
                ("Authorization", admin_auth.as_str()),
                ("Idempotency-Key", assignment_key.as_str()),
            ],
            &json!({
                "principal_id": principal_external,
                "role_id": role_external,
                "scope_kind": "organization",
                "organization_id": org_external
            }),
        )?;
        assert_eq!(assignment_response.status, 201);
        let list_response = support::send(
            addr,
            "GET",
            &format!("/api/v1/organizations/{org_external}/memberships?limit=1"),
            &[("Authorization", admin_auth.as_str())],
            None,
        )?;
        assert_eq!(list_response.status, 200);
        let unbind_key = format!("canary-unbind-{nonce}");
        let unbind_response = support::send(
            addr,
            "DELETE",
            &format!("/api/v1/roles/{role_external}/permissions/{permission_external}"),
            &[
                ("Authorization", admin_auth.as_str()),
                ("Idempotency-Key", unbind_key.as_str()),
            ],
            None,
        )?;
        assert_eq!(unbind_response.status, 204);
        let _ = (space_external, membership.id);
        Ok(())
    })();
    let logs = server.stop()?;
    outcome?;
    for needle in [
        admin_password.as_str(),
        system_token.as_str(),
        token_pepper.as_str(),
        app_password.as_str(),
    ] {
        assert!(
            !logs.contains(needle),
            "debug server logs leaked secret material"
        );
    }
    for token in &tokens {
        assert!(
            !logs.contains(token.as_str()),
            "debug server logs leaked an access token"
        );
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave1_pr2_b1_self_transition_idempotency_guard_regression() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_b1_self_transition_regression(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave1 PR2 B1 self transition regression failed: {error}");
    }
}

async fn run_b1_self_transition_regression(addr: SocketAddr) -> TestResult<()> {
    let tag = unique("b1");
    let (tenant, _) = create_tenant_session(addr, &tag).await?;
    let tenant_external = tenant.tenant_id.to_external();
    let admin = tenant.token.clone();
    enable_registration(addr, &admin).await?;
    let self_user = register_user(addr, &tenant.slug, "b1-self").await?;
    let positive_user = register_user(addr, &tenant.slug, "b1-positive").await?;
    let outsider_user = register_user(addr, &tenant.slug, "b1-outsider").await?;
    let self_token = self_user.access_token.clone();
    let positive_token = positive_user.access_token.clone();
    let outsider_token = outsider_user.access_token.clone();
    let self_external = self_user.principal.id.to_external();
    let positive_external = positive_user.principal.id.to_external();
    let outsider_external = outsider_user.principal.id.to_external();
    let org = create_org(addr, &admin, "b1-org").await?;
    let org_external = org.id.to_external();
    let space = create_space(addr, &admin, org.id, "b1-space", "private").await?;
    let space_external = space.id.to_external();

    let org_warmup_principal = create_principal(addr, &admin, "agent", "B1 Org Warmup").await?;
    let org_warmup_invite = invite_org_member(
        addr,
        &admin,
        &org_external,
        &org_warmup_principal.id.to_external(),
        "member",
        Some(&ascii_key("pr2-b1-org-warmup-invite")),
    )
    .await?;
    org_warmup_invite.assert_status(201);
    let org_warmup_membership: OrganizationMembership = org_warmup_invite.parse();
    let admin_org_key = ascii_key("pr2-b1-admin-org-key");
    transition_membership(
        addr,
        &admin,
        &format!(
            "/api/v1/organizations/{org_external}/memberships/{}/transitions",
            org_warmup_membership.id.to_external()
        ),
        "active",
        Some(&admin_org_key),
    )
    .await?
    .assert_status(200);

    let self_org_invite = invite_org_member(
        addr,
        &admin,
        &org_external,
        &self_external,
        "member",
        Some(&ascii_key("pr2-b1-self-org-invite")),
    )
    .await?;
    self_org_invite.assert_status(201);
    let self_org_membership: OrganizationMembership = self_org_invite.parse();
    let self_org_path = format!(
        "/api/v1/organizations/{org_external}/memberships/{}/transitions",
        self_org_membership.id.to_external()
    );
    let org_action = "organization_membership.transition";

    let before = fixture_audit_count(&tenant_external, &self_external, org_action, "deny")?;
    let org_revoked_attack = transition_membership(
        addr,
        &self_token,
        &self_org_path,
        "revoked",
        Some(&admin_org_key),
    )
    .await?;
    org_revoked_attack.assert_problem(403, ErrorCode::Forbidden);
    let after = fixture_audit_count(&tenant_external, &self_external, org_action, "deny")?;
    assert_eq!(after - before, 1, "org self revoked deny audit delta");

    let before = fixture_audit_count(&tenant_external, &self_external, org_action, "deny")?;
    let org_suspended_attack = transition_membership(
        addr,
        &self_token,
        &self_org_path,
        "suspended",
        Some(&admin_org_key),
    )
    .await?;
    org_suspended_attack.assert_problem(403, ErrorCode::Forbidden);
    let after = fixture_audit_count(&tenant_external, &self_external, org_action, "deny")?;
    assert_eq!(after - before, 1, "org self suspended deny audit delta");

    let before = fixture_audit_count(&tenant_external, &self_external, org_action, "deny")?;
    let org_outsider_attack = transition_membership(
        addr,
        &outsider_token,
        &self_org_path,
        "revoked",
        Some(&admin_org_key),
    )
    .await?;
    org_outsider_attack.assert_problem(403, ErrorCode::Forbidden);
    let after = fixture_audit_count(&tenant_external, &self_external, org_action, "deny")?;
    assert_eq!(
        after - before,
        0,
        "org outsider deny audit must use outsider actor"
    );
    let outsider_deny =
        fixture_audit_count(&tenant_external, &outsider_external, org_action, "deny")?;
    assert_eq!(outsider_deny, 1, "org outsider deny audit delta");

    transition_membership(addr, &admin, &self_org_path, "active", None)
        .await?
        .assert_status(200);
    transition_membership(addr, &admin, &self_org_path, "suspended", None)
        .await?
        .assert_status(200);
    let before = fixture_audit_count(&tenant_external, &self_external, org_action, "deny")?;
    let org_suspended_active_attack = transition_membership(
        addr,
        &self_token,
        &self_org_path,
        "active",
        Some(&admin_org_key),
    )
    .await?;
    org_suspended_active_attack.assert_problem(403, ErrorCode::Forbidden);
    let after = fixture_audit_count(&tenant_external, &self_external, org_action, "deny")?;
    assert_eq!(
        after - before,
        1,
        "org self suspended-active deny audit delta"
    );

    let positive_org_invite = invite_org_member(
        addr,
        &admin,
        &org_external,
        &positive_external,
        "member",
        Some(&ascii_key("pr2-b1-positive-org-invite")),
    )
    .await?;
    positive_org_invite.assert_status(201);
    let positive_org_membership: OrganizationMembership = positive_org_invite.parse();
    let positive_org_path = format!(
        "/api/v1/organizations/{org_external}/memberships/{}/transitions",
        positive_org_membership.id.to_external()
    );
    let positive_accept_key = ascii_key("pr2-b1-positive-org-accept");
    transition_membership(
        addr,
        &positive_token,
        &positive_org_path,
        "active",
        Some(&positive_accept_key),
    )
    .await?
    .assert_status(200);
    let positive_accept_replay = transition_membership(
        addr,
        &positive_token,
        &positive_org_path,
        "active",
        Some(&positive_accept_key),
    )
    .await?;
    positive_accept_replay.assert_status(200);
    assert_eq!(
        positive_accept_replay
            .parse::<OrganizationMembership>()
            .status,
        jixia_contracts::MembershipStatus::Active
    );
    let positive_leave_key = ascii_key("pr2-b1-positive-org-leave");
    transition_membership(
        addr,
        &positive_token,
        &positive_org_path,
        "left",
        Some(&positive_leave_key),
    )
    .await?
    .assert_status(200);
    let positive_leave_replay = transition_membership(
        addr,
        &positive_token,
        &positive_org_path,
        "left",
        Some(&positive_leave_key),
    )
    .await?;
    positive_leave_replay.assert_status(200);
    assert_eq!(
        positive_leave_replay
            .parse::<OrganizationMembership>()
            .status,
        jixia_contracts::MembershipStatus::Left
    );

    let space_warmup_principal = create_principal(addr, &admin, "agent", "B1 Space Warmup").await?;
    let space_warmup_invite = invite_space_member(
        addr,
        &admin,
        &space_external,
        &space_warmup_principal.id.to_external(),
        Some(&ascii_key("pr2-b1-space-warmup-invite")),
    )
    .await?;
    space_warmup_invite.assert_status(201);
    let space_warmup_membership: SpaceMembership = space_warmup_invite.parse();
    let admin_space_key = ascii_key("pr2-b1-admin-space-key");
    transition_membership(
        addr,
        &admin,
        &format!(
            "/api/v1/spaces/{space_external}/memberships/{}/transitions",
            space_warmup_membership.id.to_external()
        ),
        "active",
        Some(&admin_space_key),
    )
    .await?
    .assert_status(200);

    let self_space_invite = invite_space_member(
        addr,
        &admin,
        &space_external,
        &self_external,
        Some(&ascii_key("pr2-b1-self-space-invite")),
    )
    .await?;
    self_space_invite.assert_status(201);
    let self_space_membership: SpaceMembership = self_space_invite.parse();
    let self_space_path = format!(
        "/api/v1/spaces/{space_external}/memberships/{}/transitions",
        self_space_membership.id.to_external()
    );
    let space_action = "space_membership.transition";

    let before = fixture_audit_count(&tenant_external, &self_external, space_action, "deny")?;
    let space_revoked_attack = transition_membership(
        addr,
        &self_token,
        &self_space_path,
        "revoked",
        Some(&admin_space_key),
    )
    .await?;
    space_revoked_attack.assert_problem(403, ErrorCode::Forbidden);
    let after = fixture_audit_count(&tenant_external, &self_external, space_action, "deny")?;
    assert_eq!(after - before, 1, "space self revoked deny audit delta");

    let before = fixture_audit_count(&tenant_external, &self_external, space_action, "deny")?;
    let space_suspended_attack = transition_membership(
        addr,
        &self_token,
        &self_space_path,
        "suspended",
        Some(&admin_space_key),
    )
    .await?;
    space_suspended_attack.assert_problem(403, ErrorCode::Forbidden);
    let after = fixture_audit_count(&tenant_external, &self_external, space_action, "deny")?;
    assert_eq!(after - before, 1, "space self suspended deny audit delta");

    transition_membership(addr, &admin, &self_space_path, "active", None)
        .await?
        .assert_status(200);
    transition_membership(addr, &admin, &self_space_path, "suspended", None)
        .await?
        .assert_status(200);
    let before = fixture_audit_count(&tenant_external, &self_external, space_action, "deny")?;
    let space_suspended_active_attack = transition_membership(
        addr,
        &self_token,
        &self_space_path,
        "active",
        Some(&admin_space_key),
    )
    .await?;
    space_suspended_active_attack.assert_problem(403, ErrorCode::Forbidden);
    let after = fixture_audit_count(&tenant_external, &self_external, space_action, "deny")?;
    assert_eq!(
        after - before,
        1,
        "space self suspended-active deny audit delta"
    );

    let positive_space_invite = invite_space_member(
        addr,
        &admin,
        &space_external,
        &positive_external,
        Some(&ascii_key("pr2-b1-positive-space-invite")),
    )
    .await?;
    positive_space_invite.assert_status(201);
    let positive_space_membership: SpaceMembership = positive_space_invite.parse();
    let positive_space_path = format!(
        "/api/v1/spaces/{space_external}/memberships/{}/transitions",
        positive_space_membership.id.to_external()
    );
    let positive_space_accept_key = ascii_key("pr2-b1-positive-space-accept");
    transition_membership(
        addr,
        &positive_token,
        &positive_space_path,
        "active",
        Some(&positive_space_accept_key),
    )
    .await?
    .assert_status(200);
    let positive_space_accept_replay = transition_membership(
        addr,
        &positive_token,
        &positive_space_path,
        "active",
        Some(&positive_space_accept_key),
    )
    .await?;
    positive_space_accept_replay.assert_status(200);
    assert_eq!(
        positive_space_accept_replay
            .parse::<SpaceMembership>()
            .status,
        jixia_contracts::MembershipStatus::Active
    );
    let positive_space_leave_key = ascii_key("pr2-b1-positive-space-leave");
    transition_membership(
        addr,
        &positive_token,
        &positive_space_path,
        "left",
        Some(&positive_space_leave_key),
    )
    .await?
    .assert_status(200);
    let positive_space_leave_replay = transition_membership(
        addr,
        &positive_token,
        &positive_space_path,
        "left",
        Some(&positive_space_leave_key),
    )
    .await?;
    positive_space_leave_replay.assert_status(200);
    assert_eq!(
        positive_space_leave_replay
            .parse::<SpaceMembership>()
            .status,
        jixia_contracts::MembershipStatus::Left
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wave1_pr2_deleted_space_role_assignment_returns_not_found() {
    if !configured() {
        return;
    }
    let server = start_server().await.expect("start live HTTP server");
    let addr = server.addr;
    let outcome = run_deleted_space_role_assignment_regression(addr).await;
    server.stop().await;
    if let Err(error) = outcome {
        panic!("wave1 PR2 deleted space role assignment regression failed: {error}");
    }
}

async fn run_deleted_space_role_assignment_regression(addr: SocketAddr) -> TestResult<()> {
    let tag = unique("dra");
    let (tenant, _) = create_tenant_session(addr, &tag).await?;
    let admin = tenant.token.clone();
    let org = create_org(addr, &admin, "dra").await?;
    let org_external = org.id.to_external();
    let space = create_space(addr, &admin, org.id, "dra", "private").await?;
    let space_external = space.id.to_external();
    let principal = create_principal(addr, &admin, "agent", "Deleted Space Role Target").await?;
    let principal_external = principal.id.to_external();
    let role_response = create_role(
        addr,
        &admin,
        &json!({
            "scope_kind": "space",
            "organization_id": org_external,
            "space_id": space_external,
            "name": "deleted_space_role"
        }),
        Some(&ascii_key("pr2-deleted-role-create")),
    )
    .await?;
    role_response.assert_status(201);
    let role: Role = role_response.parse();
    let role_external = role.id.to_external();
    request(
        addr,
        "POST",
        &format!("/api/v1/spaces/{space_external}/transitions"),
        Some(&admin),
        Some(&ascii_key("pr2-deleted-space-delete")),
        Some(&json!({"to_status": "deleted"})),
    )
    .await?
    .assert_status(200);
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": principal_external,
            "role_id": role_external,
            "scope_kind": "organization",
            "organization_id": org_external
        }),
        Some(&ascii_key("pr2-deleted-role-assign-org")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    create_assignment(
        addr,
        &admin,
        &json!({
            "principal_id": principal_external,
            "role_id": role_external,
            "scope_kind": "tenant"
        }),
        Some(&ascii_key("pr2-deleted-role-assign-tenant")),
    )
    .await?
    .assert_problem(404, ErrorCode::NotFound);
    Ok(())
}
