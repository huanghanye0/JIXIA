pub mod support;

use jixia_contracts::{AuthSessionResponse, Tenant};
use serde_json::json;
use std::error::Error;
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

fn spawn_reader<R: Read + Send + 'static>(
    reader: R,
    logs: Arc<Mutex<Vec<String>>>,
    notify: mpsc::Sender<()>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        for line in BufReader::new(reader).lines() {
            let Ok(line) = line else { break };
            if let Ok(mut collected) = logs.lock() {
                collected.push(line);
            }
            let _ = notify.send(());
        }
    })
}

fn expect_startup_failure(overrides: &[(&str, &str)]) -> support::TestResult<String> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_jixia-server"));
    command
        .env("JIXIA_SERVER_ADDR", "127.0.0.1:0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for name in [
        "JIXIA_BOOTSTRAP_TENANT_SLUG",
        "JIXIA_BOOTSTRAP_ADMIN_EMAIL",
        "JIXIA_BOOTSTRAP_ADMIN_PASSWORD",
        "JIXIA_BOOTSTRAP_TENANT_NAME",
        "JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME",
    ] {
        command.env_remove(name);
    }
    for (name, value) in overrides {
        command.env(name, value);
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().ok_or("missing stdout pipe")?;
    let stderr = child.stderr.take().ok_or("missing stderr pipe")?;
    let logs = Arc::new(Mutex::new(Vec::new()));
    let (notify, receiver) = mpsc::channel();
    let readers = vec![
        spawn_reader(stdout, Arc::clone(&logs), notify.clone()),
        spawn_reader(stderr, Arc::clone(&logs), notify),
    ];
    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("server did not fail fast".into());
        }
        let _ = receiver.recv_timeout(remaining.min(Duration::from_millis(50)));
    };
    for reader in readers {
        let _ = reader.join();
    }
    let text = logs
        .lock()
        .map(|collected| collected.join("\n"))
        .unwrap_or_default();
    if status.success() {
        return Err(format!("server unexpectedly succeeded: {text}").into());
    }
    Ok(text)
}

#[test]
fn invalid_and_partial_environment_configuration_fails_fast() {
    if std::env::var("MIGRATOR_DATABASE_URL").is_err() || std::env::var("DATABASE_URL").is_err() {
        println!(
            "SERVER_BOOTSTRAP_TEST_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL"
        );
        return;
    }
    let slug = support::unique("partial-tenant");
    let admin_email = support::email("partial-admin");
    let valid_password = "Partial-Bootstrap-P@ss";
    let cases: Vec<(Vec<(&str, &str)>, &str)> = vec![
        (
            vec![("JIXIA_BOOTSTRAP_TENANT_SLUG", slug.as_str())],
            "JIXIA_BOOTSTRAP_TENANT_SLUG",
        ),
        (
            vec![
                ("JIXIA_BOOTSTRAP_TENANT_SLUG", slug.as_str()),
                ("JIXIA_BOOTSTRAP_ADMIN_EMAIL", admin_email.as_str()),
            ],
            "JIXIA_BOOTSTRAP_TENANT_SLUG",
        ),
        (
            vec![("JIXIA_BOOTSTRAP_ADMIN_PASSWORD", valid_password)],
            "JIXIA_BOOTSTRAP_TENANT_SLUG",
        ),
        (
            vec![("JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME", "Only Display")],
            "JIXIA_BOOTSTRAP_TENANT_SLUG",
        ),
        (
            vec![("JIXIA_BOOTSTRAP_TENANT_NAME", "Only Name")],
            "JIXIA_BOOTSTRAP_TENANT_SLUG",
        ),
        (
            vec![
                ("JIXIA_BOOTSTRAP_TENANT_SLUG", "Invalid_Slug"),
                ("JIXIA_BOOTSTRAP_ADMIN_EMAIL", admin_email.as_str()),
                ("JIXIA_BOOTSTRAP_ADMIN_PASSWORD", valid_password),
            ],
            "JIXIA_BOOTSTRAP_TENANT_SLUG",
        ),
        (
            vec![
                ("JIXIA_BOOTSTRAP_TENANT_SLUG", slug.as_str()),
                ("JIXIA_BOOTSTRAP_ADMIN_EMAIL", "invalid-email"),
                ("JIXIA_BOOTSTRAP_ADMIN_PASSWORD", valid_password),
            ],
            "JIXIA_BOOTSTRAP_ADMIN_EMAIL",
        ),
        (
            vec![
                ("JIXIA_BOOTSTRAP_TENANT_SLUG", slug.as_str()),
                ("JIXIA_BOOTSTRAP_ADMIN_EMAIL", admin_email.as_str()),
                ("JIXIA_BOOTSTRAP_ADMIN_PASSWORD", ""),
            ],
            "JIXIA_BOOTSTRAP_ADMIN_PASSWORD",
        ),
        (
            vec![
                ("JIXIA_BOOTSTRAP_TENANT_SLUG", slug.as_str()),
                ("JIXIA_BOOTSTRAP_ADMIN_EMAIL", admin_email.as_str()),
                ("JIXIA_BOOTSTRAP_ADMIN_PASSWORD", valid_password),
                ("JIXIA_BOOTSTRAP_TENANT_NAME", "   "),
            ],
            "JIXIA_BOOTSTRAP_TENANT_NAME",
        ),
        (
            vec![
                ("JIXIA_BOOTSTRAP_TENANT_SLUG", slug.as_str()),
                ("JIXIA_BOOTSTRAP_ADMIN_EMAIL", admin_email.as_str()),
                ("JIXIA_BOOTSTRAP_ADMIN_PASSWORD", valid_password),
                ("JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME", "   "),
            ],
            "JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME",
        ),
        (vec![("JIXIA_SYSTEM_TOKEN", "short")], "JIXIA_SYSTEM_TOKEN"),
        (
            vec![("JIXIA_SYSTEM_TOKEN", "jxk_0123456789abcdef0123456789abcdef")],
            "JIXIA_SYSTEM_TOKEN",
        ),
        (
            vec![("JIXIA_TOKEN_PEPPER", "short-pepper")],
            "JIXIA_TOKEN_PEPPER",
        ),
        (
            vec![("JIXIA_SESSION_TTL_SECS", "59")],
            "JIXIA_SESSION_TTL_SECS",
        ),
        (
            vec![("JIXIA_SESSION_TTL_SECS", "2592001")],
            "JIXIA_SESSION_TTL_SECS",
        ),
        (
            vec![("JIXIA_IDEMPOTENCY_TTL_SECS", "59")],
            "JIXIA_IDEMPOTENCY_TTL_SECS",
        ),
        (
            vec![("JIXIA_IDEMPOTENCY_TTL_SECS", "604801")],
            "JIXIA_IDEMPOTENCY_TTL_SECS",
        ),
        (
            vec![("JIXIA_OUTBOX_DISPATCHER_ENABLED", "maybe")],
            "JIXIA_OUTBOX_DISPATCHER_ENABLED",
        ),
        (
            vec![("JIXIA_OUTBOX_DISPATCHER_ENABLED", "")],
            "JIXIA_OUTBOX_DISPATCHER_ENABLED",
        ),
        (
            vec![("JIXIA_OUTBOX_BATCH_SIZE", "0")],
            "JIXIA_OUTBOX_BATCH_SIZE",
        ),
        (
            vec![("JIXIA_OUTBOX_BATCH_SIZE", "501")],
            "JIXIA_OUTBOX_BATCH_SIZE",
        ),
        (
            vec![("JIXIA_OUTBOX_BATCH_SIZE", "not-a-number")],
            "JIXIA_OUTBOX_BATCH_SIZE",
        ),
        (
            vec![("JIXIA_OUTBOX_MAX_ATTEMPTS", "0")],
            "JIXIA_OUTBOX_MAX_ATTEMPTS",
        ),
        (
            vec![("JIXIA_OUTBOX_MAX_ATTEMPTS", "21")],
            "JIXIA_OUTBOX_MAX_ATTEMPTS",
        ),
        (
            vec![("JIXIA_OUTBOX_BASE_BACKOFF_MS", "99")],
            "JIXIA_OUTBOX_BASE_BACKOFF_MS",
        ),
        (
            vec![("JIXIA_OUTBOX_BASE_BACKOFF_MS", "60001")],
            "JIXIA_OUTBOX_BASE_BACKOFF_MS",
        ),
        (
            vec![("JIXIA_OUTBOX_MAX_BACKOFF_SECS", "0")],
            "JIXIA_OUTBOX_MAX_BACKOFF_SECS",
        ),
        (
            vec![("JIXIA_OUTBOX_MAX_BACKOFF_SECS", "86401")],
            "JIXIA_OUTBOX_MAX_BACKOFF_SECS",
        ),
        (
            vec![
                ("JIXIA_OUTBOX_BASE_BACKOFF_MS", "60000"),
                ("JIXIA_OUTBOX_MAX_BACKOFF_SECS", "1"),
            ],
            "JIXIA_OUTBOX_MAX_BACKOFF_SECS",
        ),
        (
            vec![("JIXIA_OUTBOX_IDLE_WAIT_MS", "49")],
            "JIXIA_OUTBOX_IDLE_WAIT_MS",
        ),
        (
            vec![("JIXIA_OUTBOX_IDLE_WAIT_MS", "60001")],
            "JIXIA_OUTBOX_IDLE_WAIT_MS",
        ),
        (
            vec![("JIXIA_OUTBOX_RETENTION_INTERVAL_SECS", "59")],
            "JIXIA_OUTBOX_RETENTION_INTERVAL_SECS",
        ),
        (
            vec![("JIXIA_OUTBOX_RETENTION_INTERVAL_SECS", "86401")],
            "JIXIA_OUTBOX_RETENTION_INTERVAL_SECS",
        ),
    ];
    for (overrides, expected_name) in cases {
        let logs = expect_startup_failure(&overrides)
            .expect("startup must fail fast for invalid configuration");
        assert!(
            logs.contains(expected_name),
            "startup failure did not name {expected_name}: {logs}"
        );
    }
    // Missing entirely disabled bootstrap must leave configuration validation to the server,
    // which is covered by the other runtime tests using the same binary.
}

#[test]
fn self_hosted_bootstrap_creates_admin_on_first_start_and_is_idempotent_on_restart() -> TestResult {
    if std::env::var("MIGRATOR_DATABASE_URL").is_err() || std::env::var("DATABASE_URL").is_err() {
        println!(
            "SERVER_BOOTSTRAP_TEST_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL"
        );
        return Ok(());
    }
    let system_token = std::env::var("JIXIA_SYSTEM_TOKEN")?;
    let slug = support::unique("bootstrap-tenant");
    let admin_email = support::email("bootstrap-admin");
    let admin_password = "SelfHost-Bootstrap-P@ssword";
    let display_name = "Bootstrap Administrator";
    let tenant_name = "Bootstrap Environment Tenant";
    let overrides = [
        ("JIXIA_BOOTSTRAP_TENANT_SLUG", slug.as_str()),
        ("JIXIA_BOOTSTRAP_ADMIN_EMAIL", admin_email.as_str()),
        ("JIXIA_BOOTSTRAP_ADMIN_PASSWORD", admin_password),
        ("JIXIA_BOOTSTRAP_TENANT_NAME", tenant_name),
        ("JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME", display_name),
        ("JIXIA_LOG", "info"),
    ];
    let server = support::spawn_server(&overrides, true)?;
    let first_addr = server.addr;
    let first_response = support::post_json(
        first_addr,
        "/api/v1/auth/login",
        &[],
        &json!({
            "tenant_slug": slug,
            "email": admin_email,
            "password": admin_password,
        }),
    )?;
    assert_eq!(first_response.status, 200);
    let first_session: AuthSessionResponse = serde_json::from_slice(&first_response.body)?;
    assert_eq!(first_session.principal.display_name, display_name);
    assert_eq!(
        first_session.principal.email.as_deref(),
        Some(admin_email.as_str())
    );
    let tenant_id = first_session.principal.tenant_id;
    let auth = format!("Bearer {system_token}");
    let tenant_response = support::send(
        first_addr,
        "GET",
        &format!("/api/v1/system/tenants/{}", tenant_id.to_external()),
        &[("Authorization", auth.as_str())],
        None,
    )?;
    assert_eq!(tenant_response.status, 200);
    let tenant: Tenant = serde_json::from_slice(&tenant_response.body)?;
    assert_eq!(tenant.id, tenant_id);
    assert_eq!(tenant.slug.as_str(), slug);
    assert_eq!(tenant.name, tenant_name);
    let first_logs = server.stop()?;
    assert!(first_logs.contains("\"status\":\"bootstrapped\""));
    assert!(!first_logs.contains(admin_password));
    assert!(!first_logs.contains(&first_session.access_token));

    let restarted = support::spawn_server(&overrides, true)?;
    let second_addr = restarted.addr;
    let second_response = support::post_json(
        second_addr,
        "/api/v1/auth/login",
        &[],
        &json!({
            "tenant_slug": slug,
            "email": admin_email,
            "password": admin_password,
        }),
    )?;
    assert_eq!(second_response.status, 200);
    let second_session: AuthSessionResponse = serde_json::from_slice(&second_response.body)?;
    assert_eq!(second_session.principal.id, first_session.principal.id);
    assert_eq!(second_session.principal.tenant_id, tenant_id);
    assert_ne!(second_session.access_token, first_session.access_token);
    let second_logs = restarted.stop()?;
    assert!(second_logs.contains("\"status\":\"already_bootstrapped\""));
    assert!(!second_logs.contains(admin_password));
    assert!(!second_logs.contains(&second_session.access_token));
    Ok(())
}
