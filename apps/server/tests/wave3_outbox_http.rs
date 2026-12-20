pub mod support;

use jixia_contracts::{
    AuthSessionResponse, Organization, Principal, Space, SystemTenantCreateResponse,
};
use serde_json::{json, Value};
use std::error::Error;
use std::net::SocketAddr;
use std::process::Command;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

type TestResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

static SERVER_WAVE3_LOCK: Mutex<()> = Mutex::new(());
static FIXTURE_LOCK: Mutex<()> = Mutex::new(());

fn serial_guard() -> Result<std::sync::MutexGuard<'static, ()>, Box<dyn Error + Send + Sync>> {
    SERVER_WAVE3_LOCK
        .lock()
        .map_err(|poisoned| format!("test lock poisoned: {poisoned}").into())
}

fn configured() -> bool {
    if std::env::var("MIGRATOR_DATABASE_URL").is_ok() && std::env::var("DATABASE_URL").is_ok() {
        return true;
    }
    println!("SERVER_WAVE3_OUTBOX_TEST_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL");
    false
}

fn fixture_output(arguments: &[&str]) -> TestResult<String> {
    let _guard = FIXTURE_LOCK
        .lock()
        .map_err(|poisoned| format!("fixture lock poisoned: {poisoned}"))?;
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
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn fixture_value(output: &str, prefix: &str) -> TestResult<String> {
    output
        .lines()
        .find_map(|line| line.strip_prefix(prefix))
        .map(str::to_owned)
        .ok_or_else(|| format!("missing fixture output {prefix}: {output}").into())
}

fn json_request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    token: Option<&str>,
    idempotency_key: Option<&str>,
    body: Option<&Value>,
) -> TestResult<support::HttpResponse> {
    let authorization = token.map(|value| format!("Bearer {value}"));
    let payload = body.map(serde_json::to_vec).transpose()?;
    let mut headers: Vec<(&str, &str)> = Vec::new();
    if let Some(value) = authorization.as_deref() {
        headers.push(("Authorization", value));
    }
    if let Some(key) = idempotency_key {
        headers.push(("Idempotency-Key", key));
    }
    support::send(addr, method, path, &headers, payload.as_deref())
}

fn post_json(
    addr: SocketAddr,
    path: &str,
    token: Option<&str>,
    idempotency_key: Option<&str>,
    body: &Value,
) -> TestResult<support::HttpResponse> {
    json_request(addr, "POST", path, token, idempotency_key, Some(body))
}

struct TenantSession {
    tenant_external: String,
    token: String,
}

fn create_tenant_session(
    addr: SocketAddr,
    tag: &str,
    admin_password: &str,
) -> TestResult<TenantSession> {
    let system_token =
        std::env::var("JIXIA_SYSTEM_TOKEN").map_err(|_| "JIXIA_SYSTEM_TOKEN is required")?;
    let slug = support::unique(&format!("w3http-{tag}"));
    let admin_email = support::email(&format!("w3http-{tag}-admin"));
    let created = post_json(
        addr,
        "/api/v1/system/tenants",
        Some(&system_token),
        Some(&support::unique("w3http-tenant-idem")),
        &json!({
            "slug": slug,
            "name": format!("Wave3 HTTP {tag} Tenant"),
            "initial_admin": {
                "email": admin_email,
                "display_name": format!("Wave3 HTTP {tag} Admin"),
                "password": admin_password,
            }
        }),
    )?;
    assert_eq!(
        created.status,
        201,
        "tenant create failed: {}",
        String::from_utf8_lossy(&created.body)
    );
    let created_dto: SystemTenantCreateResponse = serde_json::from_slice(&created.body)?;
    if created_dto.initial_admin_principal.is_none() {
        return Err("missing initial admin principal".into());
    }
    let login = post_json(
        addr,
        "/api/v1/auth/login",
        None,
        None,
        &json!({
            "tenant_slug": slug,
            "email": admin_email,
            "password": admin_password,
        }),
    )?;
    assert_eq!(
        login.status,
        200,
        "admin login failed: {}",
        String::from_utf8_lossy(&login.body)
    );
    let session: AuthSessionResponse = serde_json::from_slice(&login.body)?;
    Ok(TenantSession {
        tenant_external: created_dto.tenant.id.to_external(),
        token: session.access_token,
    })
}

fn create_org_and_space(addr: SocketAddr, token: &str, tag: &str) -> TestResult<(String, String)> {
    let organization_response = post_json(
        addr,
        "/api/v1/organizations",
        Some(token),
        Some(&support::unique("w3http-org-idem")),
        &json!({
            "slug": support::unique(&format!("w3http-org-{tag}")),
            "name": format!("Wave3 HTTP {tag} Org"),
        }),
    )?;
    assert_eq!(
        organization_response.status,
        201,
        "organization create failed: {}",
        String::from_utf8_lossy(&organization_response.body)
    );
    let organization: Organization = serde_json::from_slice(&organization_response.body)?;
    let space_response = post_json(
        addr,
        "/api/v1/spaces",
        Some(token),
        Some(&support::unique("w3http-space-idem")),
        &json!({
            "organization_id": organization.id.to_external(),
            "slug": support::unique(&format!("w3http-space-{tag}")),
            "name": format!("Wave3 HTTP {tag} Space"),
            "visibility": "organization",
        }),
    )?;
    assert_eq!(
        space_response.status,
        201,
        "space create failed: {}",
        String::from_utf8_lossy(&space_response.body)
    );
    let space: Space = serde_json::from_slice(&space_response.body)?;
    Ok((organization.id.to_external(), space.id.to_external()))
}

fn wait_for_outbox_status(
    tenant_external: &str,
    event_type: &str,
    entity_id: &str,
    expected_status: &str,
) -> TestResult<String> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let output = fixture_output(&[
            "outbox-status-by-entity",
            tenant_external,
            event_type,
            entity_id,
        ])?;
        let status = fixture_value(&output, "OUTBOX_EVENT_STATUS=")?;
        if status == expected_status {
            return Ok(output);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for outbox event {event_type} {entity_id} to become {expected_status}; last output:\n{output}"
            )
            .into());
        }
        thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn enabled_dispatcher_auto_dispatches_http_write_and_exits_zero_on_sigterm() -> TestResult<()> {
    if !configured() {
        return Ok(());
    }
    let _guard = serial_guard()?;
    let admin_password = "Wave3-Http-Adm1n-P@ssword";
    let server = support::spawn_server(
        &[
            ("JIXIA_OUTBOX_DISPATCHER_ENABLED", "true"),
            ("JIXIA_OUTBOX_IDLE_WAIT_MS", "50"),
            ("JIXIA_OUTBOX_RETENTION_INTERVAL_SECS", "3600"),
            ("JIXIA_LOG", "info"),
        ],
        true,
    )?;
    let addr = server.addr;
    let tenant = create_tenant_session(addr, "enabled", admin_password)?;
    let (_org, space) = create_org_and_space(addr, &tenant.token, "enabled")?;
    let status = wait_for_outbox_status(
        &tenant.tenant_external,
        "space.created",
        &space,
        "dispatched",
    )?;
    assert_eq!(fixture_value(&status, "OUTBOX_EVENT_ATTEMPTS=")?, "1");
    assert_eq!(
        fixture_value(&status, "OUTBOX_EVENT_DISPATCHED_AT_SET=")?,
        "1"
    );
    let stop = server.stop_graceful()?;
    assert!(
        stop.success,
        "server did not exit cleanly on SIGTERM, code={:?}, logs:\n{}",
        stop.code, stop.logs
    );
    assert_eq!(stop.code, Some(0));
    assert!(
        stop.logs.contains("outbox_event_dispatched"),
        "missing dispatch log: {}",
        stop.logs
    );
    assert!(
        stop.logs.contains("outbox_dispatcher_stopped"),
        "missing graceful dispatcher stop log: {}",
        stop.logs
    );
    assert!(
        !stop.logs.contains("\"level\":\"error\""),
        "unexpected error logs: {}",
        stop.logs
    );
    println!(
        "WAVE3_OUTBOX_HTTP_ENABLED_OK tenant={} space={} attempts=1 dispatcher_stopped=true exit_code=0",
        tenant.tenant_external, space
    );
    Ok(())
}

#[test]
fn disabled_dispatcher_keeps_http_outbox_events_pending() -> TestResult<()> {
    if !configured() {
        return Ok(());
    }
    let _guard = serial_guard()?;
    let admin_password = "Wave3-Http-D1sabled-P@ssword";
    let server = support::spawn_server(
        &[
            ("JIXIA_OUTBOX_DISPATCHER_ENABLED", "false"),
            ("JIXIA_OUTBOX_IDLE_WAIT_MS", "50"),
            ("JIXIA_LOG", "info"),
        ],
        true,
    )?;
    let addr = server.addr;
    let tenant = create_tenant_session(addr, "disabled", admin_password)?;
    let (_org, space) = create_org_and_space(addr, &tenant.token, "disabled")?;
    let output = fixture_output(&[
        "outbox-status-by-entity",
        &tenant.tenant_external,
        "space.created",
        &space,
    ])?;
    assert_eq!(fixture_value(&output, "OUTBOX_EVENT_STATUS=")?, "pending");
    assert_eq!(fixture_value(&output, "OUTBOX_EVENT_ATTEMPTS=")?, "0");
    assert_eq!(
        fixture_value(&output, "OUTBOX_EVENT_DISPATCHED_AT_SET=")?,
        "0"
    );
    let stop = server.stop_graceful()?;
    assert!(
        stop.success,
        "disabled server did not exit cleanly: {:?}",
        stop.code
    );
    assert!(
        !stop.logs.contains("outbox_event_dispatched"),
        "disabled dispatcher must not dispatch: {}",
        stop.logs
    );
    println!(
        "WAVE3_OUTBOX_HTTP_DISABLED_OK tenant={} space={} status=pending",
        tenant.tenant_external, space
    );
    Ok(())
}

#[test]
fn debug_logs_never_leak_sensitive_canaries_during_outbox_dispatch_and_dead_letter(
) -> TestResult<()> {
    if !configured() {
        return Ok(());
    }
    let _guard = serial_guard()?;
    let migrator_url = std::env::var("MIGRATOR_DATABASE_URL")?;
    let app_url = std::env::var("DATABASE_URL")?;
    let _ = migrator_url;
    let app_password = std::env::var("JIXIA_APP_PASSWORD")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| {
            let scheme_end = app_url.find("://")? + 3;
            let rest = &app_url[scheme_end..];
            let authority_end = rest.find('@')?;
            let authority = &rest[..authority_end];
            let password_start = authority.find(':')? + 1;
            let password = &authority[password_start..];
            (!password.is_empty()).then(|| password.to_owned())
        })
        .ok_or("JIXIA_APP_PASSWORD or password in DATABASE_URL is required")?;
    let nonce = support::unique("w3canary");
    let system_token = format!("jixia_sys_canary_{nonce}_0123456789abcdef");
    let pepper = format!("jixia_pepper_canary_{nonce}_0123456789abcdef0123456789");
    let bootstrap_password = format!("Bootstrap-Canary-{nonce}!Aa1");
    let register_password = format!("Register-Canary-{nonce}!Aa1");
    let system_admin_password = format!("SystemAdmin-Canary-{nonce}!Aa1");
    let credential_secret = format!("Credential-Canary-{nonce}!Aa1");
    let slug = format!("w3log-{}", support::unique("tenant"));
    let admin_email = support::email("w3log-admin");
    let register_email = support::email("w3log-register");
    let credential_email = support::email("w3log-credential");
    let system_tenant_slug = format!("w3log-sys-{}", support::unique("tenant"));
    let system_admin_email = support::email("w3log-sysadmin");
    let server = support::spawn_server(
        &[
            ("JIXIA_LOG", "debug"),
            ("JIXIA_OUTBOX_DISPATCHER_ENABLED", "true"),
            ("JIXIA_OUTBOX_IDLE_WAIT_MS", "50"),
            ("JIXIA_SYSTEM_TOKEN", system_token.as_str()),
            ("JIXIA_TOKEN_PEPPER", pepper.as_str()),
            ("JIXIA_APP_PASSWORD", app_password.as_str()),
            ("JIXIA_BOOTSTRAP_TENANT_SLUG", slug.as_str()),
            ("JIXIA_BOOTSTRAP_ADMIN_EMAIL", admin_email.as_str()),
            (
                "JIXIA_BOOTSTRAP_ADMIN_PASSWORD",
                bootstrap_password.as_str(),
            ),
            ("JIXIA_BOOTSTRAP_TENANT_NAME", "Wave3 Canary Tenant"),
            ("JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME", "Wave3 Canary Admin"),
        ],
        true,
    )?;
    let addr = server.addr;
    let login = post_json(
        addr,
        "/api/v1/auth/login",
        None,
        None,
        &json!({
            "tenant_slug": slug,
            "email": admin_email,
            "password": bootstrap_password,
        }),
    )?;
    assert_eq!(
        login.status,
        200,
        "{}",
        String::from_utf8_lossy(&login.body)
    );
    let bootstrap_session: AuthSessionResponse = serde_json::from_slice(&login.body)?;
    let bootstrap_token = bootstrap_session.access_token;
    let tenant_external = bootstrap_session.principal.tenant_id.to_external();

    let _ = fixture_output(&["enable-registration", &slug])?;
    let register = post_json(
        addr,
        "/api/v1/auth/register",
        None,
        Some(&support::unique("w3log-register-idem")),
        &json!({
            "tenant_slug": slug,
            "email": register_email,
            "password": register_password,
            "display_name": "Canary Registered User",
        }),
    )?;
    assert_eq!(
        register.status,
        201,
        "{}",
        String::from_utf8_lossy(&register.body)
    );
    let register_session: AuthSessionResponse = serde_json::from_slice(&register.body)?;
    let register_token = register_session.access_token;

    let principal_response = post_json(
        addr,
        "/api/v1/principals",
        Some(&bootstrap_token),
        Some(&support::unique("w3log-principal-idem")),
        &json!({
            "kind": "human",
            "email": credential_email,
            "display_name": "Canary Credential User",
        }),
    )?;
    assert_eq!(
        principal_response.status,
        201,
        "principal create failed: {}",
        String::from_utf8_lossy(&principal_response.body)
    );
    let principal: Principal = serde_json::from_slice(&principal_response.body)?;
    let credential = post_json(
        addr,
        &format!(
            "/api/v1/principals/{}/credentials",
            principal.id.to_external()
        ),
        Some(&bootstrap_token),
        Some(&support::unique("w3log-credential-idem")),
        &json!({
            "credential_kind": "password",
            "secret": credential_secret,
        }),
    )?;
    assert_eq!(
        credential.status,
        201,
        "credential create failed: {}",
        String::from_utf8_lossy(&credential.body)
    );

    let (organization_external, space_external) =
        create_org_and_space(addr, &bootstrap_token, "canary")?;
    assert!(!organization_external.is_empty());
    let dispatch_output = wait_for_outbox_status(
        &tenant_external,
        "space.created",
        &space_external,
        "dispatched",
    )?;
    assert_eq!(
        fixture_value(&dispatch_output, "OUTBOX_EVENT_DISPATCHED_AT_SET=")?,
        "1"
    );

    let seeded = fixture_output(&[
        "seed-outbox-event",
        &tenant_external,
        "resource.created",
        "2",
        "pending",
        "0",
        "-1000",
        "0",
    ])?;
    let seeded_event = fixture_value(&seeded, "SEEDED_EVENT_ID=")?;
    let seeded_entity = fixture_value(&seeded, "SEEDED_ENTITY_ID=")?;
    let dead_output = wait_for_outbox_status(
        &tenant_external,
        "resource.created",
        &seeded_entity,
        "dead_letter",
    )?;
    assert_eq!(
        fixture_value(&dead_output, "OUTBOX_EVENT_ID=")?,
        seeded_event
    );

    let created = post_json(
        addr,
        "/api/v1/system/tenants",
        Some(&system_token),
        Some(&support::unique("w3log-sys-tenant-idem")),
        &json!({
            "slug": system_tenant_slug,
            "name": "Canary System Tenant",
            "initial_admin": {
                "email": system_admin_email,
                "display_name": "Canary System Admin",
                "password": system_admin_password,
            }
        }),
    )?;
    assert_eq!(
        created.status,
        201,
        "{}",
        String::from_utf8_lossy(&created.body)
    );
    let sys_login = post_json(
        addr,
        "/api/v1/auth/login",
        None,
        None,
        &json!({
            "tenant_slug": system_tenant_slug,
            "email": system_admin_email,
            "password": system_admin_password,
        }),
    )?;
    assert_eq!(
        sys_login.status,
        200,
        "{}",
        String::from_utf8_lossy(&sys_login.body)
    );
    let sys_session: AuthSessionResponse = serde_json::from_slice(&sys_login.body)?;
    let system_admin_token = sys_session.access_token;

    let stop = server.stop_graceful()?;
    assert!(
        stop.success,
        "canary server exited non-zero: {:?}",
        stop.code
    );
    assert_eq!(stop.code, Some(0));
    let logs = stop.logs;
    let lower = logs.to_ascii_lowercase();
    assert!(
        lower.contains("\"level\":\"debug\""),
        "expected DEBUG logs: {logs}"
    );
    assert!(
        logs.contains("outbox_event_dispatched"),
        "missing dispatch log: {logs}"
    );
    assert!(
        logs.contains("outbox_event_dead_lettered"),
        "missing dead-letter log: {logs}"
    );
    assert!(
        logs.contains("outbox_dispatcher_stopped"),
        "missing dispatcher stop log: {logs}"
    );
    let secrets = [
        ("bootstrap_password", bootstrap_password.as_str()),
        ("register_password", register_password.as_str()),
        ("system_admin_password", system_admin_password.as_str()),
        ("credential_secret", credential_secret.as_str()),
        ("bootstrap_token", bootstrap_token.as_str()),
        ("register_token", register_token.as_str()),
        ("system_admin_token", system_admin_token.as_str()),
        ("system_token", system_token.as_str()),
        ("pepper", pepper.as_str()),
        ("app_password", app_password.as_str()),
    ];
    for (label, secret) in secrets {
        assert!(
            !logs.contains(secret),
            "DEBUG log output leaked secret {label}"
        );
    }
    assert!(
        !logs.contains("jxk_"),
        "DEBUG log output leaked a session token"
    );
    println!(
        "WAVE3_OUTBOX_HTTP_DEBUG_CANARY_OK tenant={} dispatched_space={} dead_letter_event={} exit_code=0 secrets_leaked=0",
        tenant_external, space_external, seeded_event
    );
    Ok(())
}
