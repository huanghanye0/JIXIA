pub mod support;

use jixia_contracts::{AuthSessionResponse, SystemTenantCreateResponse};
use serde_json::json;
use std::error::Error;
use std::process::Command;

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

fn password_from_url(url: &str) -> Option<String> {
    let scheme_end = url.find("://")? + 3;
    let rest = &url[scheme_end..];
    let authority_end = rest.find('@')?;
    let authority = &rest[..authority_end];
    let password_start = authority.find(':')? + 1;
    let password = &authority[password_start..];
    if password.is_empty() {
        None
    } else {
        Some(password.to_owned())
    }
}

fn fixture(arguments: &[&str]) -> support::TestResult<()> {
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

#[test]
fn debug_logs_never_contain_credentials_tokens_or_pepper_during_full_workflow() -> TestResult {
    let migrator_url = match std::env::var("MIGRATOR_DATABASE_URL") {
        Ok(value) if !value.is_empty() => value,
        _ => {
            println!(
                "SERVER_SECRET_LOG_TEST_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL"
            );
            return Ok(());
        }
    };
    let app_url = std::env::var("DATABASE_URL")?;
    let _ = migrator_url;
    let app_password = std::env::var("JIXIA_APP_PASSWORD")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| password_from_url(&app_url))
        .ok_or("JIXIA_APP_PASSWORD or a password in DATABASE_URL is required")?;
    let nonce = support::unique("log-canary");
    let system_token = format!("jixia_sys_canary_{nonce}_0123456789abcdef");
    let pepper = format!("jixia_pepper_canary_{nonce}_0123456789abcdef0123456789");
    let bootstrap_password = format!("Bootstrap-Canary-{nonce}!");
    let register_password = format!("Register-Canary-{nonce}!");
    let system_admin_password = format!("SystemAdmin-Canary-{nonce}!");
    let slug = format!("log-bootstrap-{}", support::unique("tenant"));
    let admin_email = support::email("log-bootstrap-admin");
    let register_email = support::email("log-register");
    let system_tenant_slug = format!("log-system-{}", support::unique("tenant"));
    let system_admin_email = support::email("log-system-admin");
    let overrides = [
        ("JIXIA_LOG", "debug"),
        ("JIXIA_SYSTEM_TOKEN", system_token.as_str()),
        ("JIXIA_TOKEN_PEPPER", pepper.as_str()),
        ("JIXIA_APP_PASSWORD", app_password.as_str()),
        ("JIXIA_BOOTSTRAP_TENANT_SLUG", slug.as_str()),
        ("JIXIA_BOOTSTRAP_ADMIN_EMAIL", admin_email.as_str()),
        (
            "JIXIA_BOOTSTRAP_ADMIN_PASSWORD",
            bootstrap_password.as_str(),
        ),
        ("JIXIA_BOOTSTRAP_TENANT_NAME", "Canary Bootstrap Tenant"),
        (
            "JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME",
            "Canary Bootstrap Admin",
        ),
    ];
    let server = support::spawn_server(&overrides, true)?;
    let addr = server.addr;

    let bootstrap_login = support::post_json(
        addr,
        "/api/v1/auth/login",
        &[],
        &json!({
            "tenant_slug": slug,
            "email": admin_email,
            "password": bootstrap_password,
        }),
    )?;
    assert_eq!(bootstrap_login.status, 200);
    let bootstrap_session: AuthSessionResponse = serde_json::from_slice(&bootstrap_login.body)?;
    let bootstrap_token = bootstrap_session.access_token;

    fixture(&["enable-registration", &slug])?;
    let register_key = support::unique("log-idem-register");
    let register_response = support::post_json(
        addr,
        "/api/v1/auth/register",
        &[("Idempotency-Key", register_key.as_str())],
        &json!({
            "tenant_slug": slug,
            "email": register_email,
            "password": register_password,
            "display_name": "Canary Registered User",
        }),
    )?;
    assert_eq!(register_response.status, 201);
    let registered_session: AuthSessionResponse = serde_json::from_slice(&register_response.body)?;
    let register_token = registered_session.access_token;
    let register_auth = format!("Bearer {register_token}");
    let me = support::send(
        addr,
        "GET",
        "/api/v1/auth/me",
        &[("Authorization", register_auth.as_str())],
        None,
    )?;
    assert_eq!(me.status, 200);
    let bootstrap_auth = format!("Bearer {bootstrap_token}");
    let bootstrap_me = support::send(
        addr,
        "GET",
        "/api/v1/auth/me",
        &[("Authorization", bootstrap_auth.as_str())],
        None,
    )?;
    assert_eq!(bootstrap_me.status, 200);

    let system_auth = format!("Bearer {system_token}");
    let create_key = support::unique("log-idem-tenant");
    let created = support::post_json(
        addr,
        "/api/v1/system/tenants",
        &[
            ("Authorization", system_auth.as_str()),
            ("Idempotency-Key", create_key.as_str()),
        ],
        &json!({
            "slug": system_tenant_slug,
            "name": "Canary System Tenant",
            "initial_admin": {
                "email": system_admin_email,
                "display_name": "Canary System Admin",
                "password": system_admin_password,
            },
        }),
    )?;
    assert_eq!(created.status, 201);
    let created_tenant: SystemTenantCreateResponse = serde_json::from_slice(&created.body)?;
    assert!(created_tenant.initial_admin_principal.is_some());

    let system_admin_login = support::post_json(
        addr,
        "/api/v1/auth/login",
        &[],
        &json!({
            "tenant_slug": system_tenant_slug,
            "email": system_admin_email,
            "password": system_admin_password,
        }),
    )?;
    assert_eq!(system_admin_login.status, 200);
    let system_admin_session: AuthSessionResponse =
        serde_json::from_slice(&system_admin_login.body)?;
    let system_admin_token = system_admin_session.access_token;

    let logout = support::send(
        addr,
        "POST",
        "/api/v1/auth/logout",
        &[("Authorization", register_auth.as_str())],
        None,
    )?;
    assert_eq!(logout.status, 204);

    let logs = server.stop()?;
    let lower = logs.to_ascii_lowercase();
    assert!(
        lower.contains("\"level\":\"debug\""),
        "expected DEBUG tracing logs"
    );
    let secrets = [
        ("bootstrap_password", bootstrap_password.as_str()),
        ("register_password", register_password.as_str()),
        ("system_admin_password", system_admin_password.as_str()),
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
    Ok(())
}
