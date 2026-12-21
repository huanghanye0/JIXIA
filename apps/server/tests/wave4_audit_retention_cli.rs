pub mod support;

use jixia_contracts::{
    AuditDecision, AuditLog, AuthSessionResponse, ListResponse, SystemTenantCreateResponse,
};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

type TestResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

static CLI_TEST_LOCK: Mutex<()> = Mutex::new(());

fn serial_guard() -> Result<std::sync::MutexGuard<'static, ()>, Box<dyn Error + Send + Sync>> {
    CLI_TEST_LOCK
        .lock()
        .map_err(|poisoned| format!("test lock poisoned: {poisoned}").into())
}

fn configured() -> Option<(String, String)> {
    match (
        std::env::var("MIGRATOR_DATABASE_URL"),
        std::env::var("DATABASE_URL"),
    ) {
        (Ok(migrator), Ok(app)) if !migrator.is_empty() && !app.is_empty() => Some((migrator, app)),
        _ => {
            println!(
                "WAVE4_AUDIT_CLI_TEST_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL"
            );
            None
        }
    }
}

fn password_from_url(url: &str) -> Option<String> {
    let scheme_end = url.find("://")? + 3;
    let rest = &url[scheme_end..];
    let authority_end = rest.find('@')?;
    let authority = &rest[..authority_end];
    let password_start = authority.find(':')? + 1;
    let password = &authority[password_start..];
    (!password.is_empty()).then(|| password.to_owned())
}

fn replace_url_credentials(url: &str, username: &str, password: &str) -> Option<String> {
    let scheme_end = url.find("://")? + 3;
    let rest = &url[scheme_end..];
    let authority_end = rest.rfind('@')?;
    Some(format!(
        "{}{username}:{password}@{}",
        &url[..scheme_end],
        &rest[authority_end + 1..]
    ))
}

fn fixture_output(arguments: &[&str]) -> TestResult<String> {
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

fn fixture_state(tenant_external: &str) -> TestResult<BTreeMap<String, String>> {
    let output = fixture_output(&["audit-retention-state", tenant_external])?;
    let mut values = BTreeMap::new();
    for line in output.lines() {
        if let Some((key, value)) = line.split_once('=') {
            values.insert(key.to_owned(), value.to_owned());
        }
    }
    Ok(values)
}

fn fixture_sha256(path: &Path) -> TestResult<String> {
    let path_text = path.to_string_lossy().into_owned();
    let output = fixture_output(&["sha256-file", &path_text])?;
    output
        .lines()
        .find_map(|line| line.strip_prefix("SHA256="))
        .map(str::to_owned)
        .ok_or_else(|| "missing SHA256 output".into())
}

fn temp_export_dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "jixia-w4cli-{tag}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default()
    ))
}

fn run_cli(arguments: &[&str], envs: &[(&str, &str)], removals: &[&str]) -> TestResult<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_jixia-server"));
    command.args(["maintenance", "audit-retention"]);
    command.args(arguments);
    command.env("JIXIA_LOG", "info");
    command.env_remove("AUDIT_MAINTENANCE_DATABASE_URL");
    for name in removals {
        command.env_remove(name);
    }
    for (name, value) in envs {
        command.env(name, value);
    }
    Ok(command.output()?)
}

fn combined_output(output: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn parse_report(output: &Output) -> TestResult<Value> {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .find_map(|line| line.strip_prefix("AUDIT_RETENTION_REPORT "))
        .ok_or_else(|| format!("missing AUDIT_RETENTION_REPORT line: {stdout}"))?;
    Ok(serde_json::from_str(line)?)
}

fn tenant_summary<'a>(report: &'a Value, tenant_external: &str) -> TestResult<&'a Value> {
    report["tenants"]
        .as_array()
        .ok_or("report tenants must be an array")?
        .iter()
        .find(|entry| entry["tenant_id"].as_str() == Some(tenant_external))
        .ok_or_else(|| format!("tenant {tenant_external} absent from report").into())
}

fn post_json(
    addr: std::net::SocketAddr,
    path: &str,
    headers: &[(&str, &str)],
    body: &Value,
) -> TestResult<support::HttpResponse> {
    support::post_json(addr, path, headers, body)
}

fn login(
    addr: std::net::SocketAddr,
    slug: &str,
    email: &str,
    password: &str,
) -> TestResult<AuthSessionResponse> {
    let response = post_json(
        addr,
        "/api/v1/auth/login",
        &[],
        &json!({"tenant_slug": slug, "email": email, "password": password}),
    )?;
    if response.status != 200 {
        return Err(format!("login failed: {}", String::from_utf8_lossy(&response.body)).into());
    }
    Ok(serde_json::from_slice(&response.body)?)
}

fn create_system_tenant(
    addr: std::net::SocketAddr,
    system_token: &str,
    tag: &str,
    password: &str,
) -> TestResult<(String, String, String)> {
    let slug = support::unique_slug(&format!("w4cli-sys-{tag}"));
    let email = support::email(&format!("w4cli-{tag}-admin"));
    let auth = format!("Bearer {system_token}");
    let response = post_json(
        addr,
        "/api/v1/system/tenants",
        &[
            ("Authorization", auth.as_str()),
            (
                "Idempotency-Key",
                &support::unique_slug("w4cli-tenant-idem"),
            ),
        ],
        &json!({
            "slug": slug,
            "name": format!("Wave4 CLI {tag} Tenant"),
            "initial_admin": {
                "email": email,
                "display_name": format!("Wave4 CLI {tag} Admin"),
                "password": password,
            }
        }),
    )?;
    if response.status != 201 {
        return Err(format!(
            "tenant create failed: {}",
            String::from_utf8_lossy(&response.body)
        )
        .into());
    }
    let created: SystemTenantCreateResponse = serde_json::from_slice(&response.body)?;
    let tenant_external = created.tenant.id.to_external();
    let session = login(addr, &slug, &email, password)?;
    Ok((tenant_external, session.access_token, slug))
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

fn validate_audit_log_value_against_schema(value: &Value, schema: &Value) -> TestResult<()> {
    let object = value.as_object().ok_or("audit log must be a JSON object")?;
    let properties = schema["properties"]
        .as_object()
        .ok_or("audit-log schema properties missing")?;
    for key in object.keys() {
        if !properties.contains_key(key) {
            return Err(format!("audit log field {key} is not allowed by schema").into());
        }
    }
    for required in schema["required"]
        .as_array()
        .ok_or("audit-log schema required missing")?
    {
        let name = required.as_str().ok_or("required field must be string")?;
        if !object.contains_key(name) {
            return Err(format!("audit log missing required field {name}").into());
        }
    }
    let decision = object["decision"]
        .as_str()
        .ok_or("decision must be string")?;
    let allowed = schema["properties"]["decision"]["enum"]
        .as_array()
        .ok_or("decision enum missing")?;
    if !allowed
        .iter()
        .any(|candidate| candidate.as_str() == Some(decision))
    {
        return Err("audit log decision outside schema enum".into());
    }
    for (field, entry) in object {
        match properties.get(field) {
            Some(property) if property.get("$ref").is_some() => {
                let string_value = entry.as_str().ok_or("referenced id must be string")?;
                let valid_prefix = match field.as_str() {
                    "id" => string_value.starts_with("aud_"),
                    "tenant_id" => string_value.starts_with("tnt_"),
                    "correlation_id" => !string_value.is_empty(),
                    _ => true,
                };
                if !valid_prefix {
                    return Err(format!("audit log field {field} has invalid value").into());
                }
            }
            Some(property) if property.get("anyOf").is_some() => {
                let any_of = property["anyOf"]
                    .as_array()
                    .ok_or("audit log nullable property missing anyOf")?;
                let allows_null = any_of
                    .iter()
                    .any(|branch| entry.is_null() && branch["type"] == "null");
                let allows_string = any_of.iter().any(|branch| branch.get("$ref").is_some());
                if !allows_null && !(allows_string && entry.is_string()) {
                    return Err(format!("audit log field {field} must be string or null").into());
                }
                if field == "resource_id" && !entry.is_null() {
                    return Err("maintenance summary resource_id must be null".into());
                }
            }
            Some(property) => {
                if property["type"].as_str() == Some("string") && !entry.is_string() {
                    return Err(format!("audit log field {field} must be a string").into());
                }
                if let Some(allowed_values) = property["enum"].as_array() {
                    if !allowed_values
                        .iter()
                        .any(|candidate| candidate.as_str() == entry.as_str())
                    {
                        return Err(format!("audit log field {field} outside schema enum").into());
                    }
                }
            }
            None => return Err(format!("audit log schema missing property {field}").into()),
        }
    }
    Ok(())
}

fn assert_summary_schema_entry(addr: std::net::SocketAddr, token: &str) -> TestResult<()> {
    let auth = format!("Bearer {token}");
    let response = support::send(
        addr,
        "GET",
        "/api/v1/audit-logs?limit=100",
        &[("Authorization", auth.as_str())],
        None,
    )?;
    if response.status != 200 {
        return Err(format!(
            "GET /api/v1/audit-logs failed: {}",
            String::from_utf8_lossy(&response.body)
        )
        .into());
    }
    let list: ListResponse<AuditLog> = serde_json::from_slice(&response.body)?;
    let summary = list
        .items
        .iter()
        .find(|entry| entry.action == "audit.retention.purged")
        .ok_or("audit log maintenance summary row is missing")?;
    if summary.decision != AuditDecision::Allow {
        return Err("maintenance summary row must be allow".into());
    }
    if summary.reason_code.as_str() != "maintenance.audit_retention_purged" {
        return Err("maintenance summary reason code mismatch".into());
    }
    if summary.actor_principal_id.is_some()
        || summary.delegated_by_principal_id.is_some()
        || summary.resource_id.is_some()
        || summary.event_id.is_some()
    {
        return Err("maintenance summary row optional identifiers must be null".into());
    }
    let schema_text = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../contracts/schemas/v1/audit-log.schema.json"
    ))?;
    let schema: Value = serde_json::from_str(&schema_text)?;
    let body: Value = serde_json::from_slice(&response.body)?;
    let items = body["items"]
        .as_array()
        .ok_or("audit log response items missing")?;
    let mut found = false;
    for item in items {
        if item["action"].as_str() == Some("audit.retention.purged") {
            validate_audit_log_value_against_schema(item, &schema)?;
            found = true;
        }
    }
    if !found {
        return Err("maintenance summary row missing from live response".into());
    }
    Ok(())
}

#[test]
fn wave4_audit_retention_cli_end_to_end_dry_run_export_purge_and_summary() -> TestResult<()> {
    let Some((migrator_url, app_url)) = configured() else {
        return Ok(());
    };
    let _guard = serial_guard()?;
    let system_token = format!("jixia_w4cli_sys_token_{}", std::process::id());
    let token_pepper = format!(
        "jixia_w4cli_pepper_{}_0123456789abcdef0123456789",
        std::process::id()
    );
    let bootstrap_password = "Wave4-Cli-Bootstrap-P@ss1";
    let bootstrap_slug = support::unique_slug("w4cli-bootstrap");
    let bootstrap_email = support::email("w4cli-bootstrap-admin");
    let app_password = std::env::var("JIXIA_APP_PASSWORD")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| password_from_url(&app_url))
        .unwrap_or_default();
    let server = support::spawn_server(
        &[
            ("JIXIA_LOG", "info"),
            ("JIXIA_OUTBOX_DISPATCHER_ENABLED", "false"),
            ("JIXIA_SYSTEM_TOKEN", system_token.as_str()),
            ("JIXIA_TOKEN_PEPPER", token_pepper.as_str()),
            ("JIXIA_APP_PASSWORD", app_password.as_str()),
            ("JIXIA_BOOTSTRAP_TENANT_SLUG", bootstrap_slug.as_str()),
            ("JIXIA_BOOTSTRAP_ADMIN_EMAIL", bootstrap_email.as_str()),
            ("JIXIA_BOOTSTRAP_ADMIN_PASSWORD", bootstrap_password),
            ("JIXIA_BOOTSTRAP_TENANT_NAME", "Wave4 CLI Bootstrap"),
            ("JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME", "Wave4 CLI Admin"),
        ],
        true,
    )?;
    let addr = server.addr;
    let session = login(addr, &bootstrap_slug, &bootstrap_email, bootstrap_password)?;
    let tenant_one = session.principal.tenant_id.to_external();
    let tenant_one_token = session.access_token;

    let seeded = fixture_output(&[
        "seed-audit-rows",
        &tenant_one,
        "5",
        &(400 * 86_400).to_string(),
    ])?;
    if !seeded.contains("SEEDED_AUDIT_ROWS=5") {
        return Err(format!("unexpected seed output: {seeded}").into());
    }
    let _ = fixture_output(&["seed-audit-rows", &tenant_one, "2", "10"])?;
    let initial_state = fixture_state(&tenant_one)?;
    let initial_total: i64 = initial_state
        .get("AUDIT_TOTAL")
        .ok_or("missing initial AUDIT_TOTAL")?
        .parse()?;
    if initial_state.get("AUDIT_EXPIRED").map(String::as_str) != Some("5") || initial_total < 7 {
        return Err(format!("unexpected initial audit state: {initial_state:?}").into());
    }
    let expected_total_after_purge = (initial_total - 4).to_string();

    let dry_dir = temp_export_dir("dry");
    let dry_args = [
        "--export-dir",
        &dry_dir.to_string_lossy(),
        "--batch-size",
        "2",
        "--dry-run",
    ];
    let dry_output = run_cli(&dry_args, &[], &[])?;
    if !dry_output.status.success() {
        return Err(format!("dry-run failed: {}", combined_output(&dry_output)).into());
    }
    let dry_report = parse_report(&dry_output)?;
    if dry_report["dry_run"] != Value::Bool(true) {
        return Err("dry-run report must set dry_run true".into());
    }
    let dry_summary = tenant_summary(&dry_report, &tenant_one)?;
    if dry_summary["expired_rows"].as_u64() != Some(5) {
        return Err(format!("dry-run expired_rows mismatch: {dry_summary}").into());
    }
    if dry_dir.exists() {
        return Err("dry-run must not create the export directory".into());
    }
    let after_dry = fixture_state(&tenant_one)?;
    if after_dry != initial_state {
        return Err("dry-run mutated audit state".into());
    }

    let cutoff_old_args = [
        "--export-dir",
        &dry_dir.to_string_lossy(),
        "--cutoff",
        "2020-01-01T00:00:00Z",
        "--dry-run",
    ];
    let cutoff_old_output = run_cli(&cutoff_old_args, &[], &[])?;
    if !cutoff_old_output.status.success() {
        return Err("old cutoff dry-run failed".into());
    }
    let cutoff_old_report = parse_report(&cutoff_old_output)?;
    let old_tenants = cutoff_old_report["tenants"]
        .as_array()
        .ok_or("old cutoff report tenants must be an array")?;
    if old_tenants.iter().any(|entry| {
        entry["tenant_id"].as_str() == Some(tenant_one.as_str())
            && entry["expired_rows"].as_u64() != Some(0)
    }) {
        return Err("old cutoff should report zero expired rows for the seeded tenant".into());
    }

    let cutoff_future_args = [
        "--export-dir",
        &dry_dir.to_string_lossy(),
        "--cutoff",
        "2999-01-01T00:00:00Z",
        "--dry-run",
    ];
    let cutoff_future_output = run_cli(&cutoff_future_args, &[], &[])?;
    if cutoff_future_output.status.success() {
        return Err("cutoff newer than the 365-day floor must be rejected".into());
    }
    if dry_dir.exists() {
        return Err("rejected cutoff must not create the export directory".into());
    }

    let missing_env_output = run_cli(
        &["--export-dir", &dry_dir.to_string_lossy(), "--dry-run"],
        &[("DATABASE_URL", app_url.as_str())],
        &["AUDIT_MAINTENANCE_DATABASE_URL", "MIGRATOR_DATABASE_URL"],
    )?;
    if missing_env_output.status.success() {
        return Err("missing maintenance and migrator URL must fail".into());
    }
    let missing_env_text = combined_output(&missing_env_output);
    if !missing_env_text.contains("AUDIT_MAINTENANCE_DATABASE_URL or MIGRATOR_DATABASE_URL")
        || missing_env_text.contains("privileged role")
    {
        return Err(format!(
            "DATABASE_URL fallback was used or error mismatch: {missing_env_text}"
        )
        .into());
    }

    let recovery_dir = temp_export_dir("recovery");
    let recovery_dir_text = recovery_dir.to_string_lossy().into_owned();
    let exported = fixture_output(&["export-audit-batches-only", &recovery_dir_text, "2"])?;
    if !exported.contains("EXPORTED_BATCHES=") {
        return Err(format!("export-only did not report batches: {exported}").into());
    }
    let recovery_files = find_tenant_files(&recovery_dir, &tenant_one)?;
    if recovery_files.len() != 2 {
        return Err(format!(
            "expected exactly two export files for tenant, found {:?}",
            recovery_files
        )
        .into());
    }
    let jsonl_path = recovery_files
        .iter()
        .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("jsonl"))
        .ok_or("missing recovery JSONL file")?
        .clone();
    let manifest_path = recovery_files
        .iter()
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".manifest.json"))
        })
        .ok_or("missing recovery manifest file")?
        .clone();
    let original_jsonl = fs::read(&jsonl_path)?;
    let original_manifest = fs::read(&manifest_path)?;
    fs::write(&jsonl_path, b"{tampered-jsonl\n")?;
    let tampered_args = ["--export-dir", &recovery_dir_text, "--batch-size", "2"];
    let tampered_output = run_cli(
        &tampered_args,
        &[("AUDIT_MAINTENANCE_DATABASE_URL", migrator_url.as_str())],
        &[],
    )?;
    if tampered_output.status.success() {
        return Err("tampered JSONL must be rejected".into());
    }
    let tampered_text = combined_output(&tampered_output);
    if !tampered_text.contains("audit archive") {
        return Err(format!("tamper error detail missing: {tampered_text}").into());
    }
    let state_after_tamper = fixture_state(&tenant_one)?;
    if state_after_tamper.get("AUDIT_EXPIRED").map(String::as_str) != Some("5")
        || state_after_tamper
            .get("ARCHIVE_EXPORTED")
            .map(String::as_str)
            != Some("1")
    {
        return Err(
            format!("tampered archive must not delete rows: {state_after_tamper:?}").into(),
        );
    }
    fs::write(&jsonl_path, &original_jsonl)?;
    fs::write(&manifest_path, b"{broken-manifest")?;
    let broken_manifest_output = run_cli(
        &tampered_args,
        &[("AUDIT_MAINTENANCE_DATABASE_URL", migrator_url.as_str())],
        &[],
    )?;
    if broken_manifest_output.status.success() {
        return Err("broken manifest must be rejected".into());
    }
    if fixture_state(&tenant_one)?
        .get("AUDIT_EXPIRED")
        .map(String::as_str)
        != Some("5")
    {
        return Err("broken manifest must not delete rows".into());
    }
    fs::write(&manifest_path, &original_manifest)?;
    let recovered_output = run_cli(
        &tampered_args,
        &[("AUDIT_MAINTENANCE_DATABASE_URL", migrator_url.as_str())],
        &[],
    )?;
    if !recovered_output.status.success() {
        return Err(format!(
            "recovery run failed: {}",
            combined_output(&recovered_output)
        )
        .into());
    }
    let recovered_report = parse_report(&recovered_output)?;
    if recovered_report["recovered_batches"].as_u64().unwrap_or(0) < 1 {
        return Err("recovery report must count recovered batches".into());
    }
    let state_after_recovery = fixture_state(&tenant_one)?;
    if state_after_recovery
        .get("AUDIT_EXPIRED")
        .map(String::as_str)
        != Some("0")
        || state_after_recovery.get("AUDIT_TOTAL").map(String::as_str)
            != Some(expected_total_after_purge.as_str())
        || state_after_recovery
            .get("ARCHIVE_PURGED")
            .map(String::as_str)
            != Some("1")
        || state_after_recovery
            .get("ARCHIVE_PURGED_ROWS")
            .map(String::as_str)
            != Some("5")
        || state_after_recovery
            .get("RETENTION_SUMMARY_ROWS")
            .map(String::as_str)
            != Some("1")
    {
        return Err(format!("unexpected state after recovery: {state_after_recovery:?}").into());
    }
    let rerun_output = run_cli(
        &tampered_args,
        &[("AUDIT_MAINTENANCE_DATABASE_URL", migrator_url.as_str())],
        &[],
    )?;
    if !rerun_output.status.success() {
        return Err("idempotent rerun failed".into());
    }
    let rerun_report = parse_report(&rerun_output)?;
    if rerun_report["exported_batches"].as_u64() != Some(0)
        || rerun_report["purged_batches"].as_u64() != Some(0)
        || rerun_report["recovered_batches"].as_u64() != Some(0)
    {
        return Err(format!("idempotent rerun performed work: {rerun_report}").into());
    }
    if fixture_state(&tenant_one)?
        .get("RETENTION_SUMMARY_ROWS")
        .map(String::as_str)
        != Some("1")
    {
        return Err("idempotent rerun duplicated summary row".into());
    }
    let _ = tenant_one_token;

    let tenant_two_password = "Wave4-Cli-TenantTwo-P@ss1";
    let (tenant_two, tenant_two_token, _slug) =
        create_system_tenant(addr, &system_token, "normal", tenant_two_password)?;
    let _ = fixture_output(&[
        "seed-audit-rows",
        &tenant_two,
        "5",
        &(400 * 86_400).to_string(),
    ])?;
    let _ = fixture_output(&["seed-audit-rows", &tenant_two, "2", "10"])?;
    let normal_initial_state = fixture_state(&tenant_two)?;
    let normal_initial_total: i64 = normal_initial_state
        .get("AUDIT_TOTAL")
        .ok_or("missing normal initial AUDIT_TOTAL")?
        .parse()?;
    let normal_expected_total = (normal_initial_total - 4).to_string();
    let normal_dir = temp_export_dir("normal");
    let normal_dir_text = normal_dir.to_string_lossy().into_owned();
    let normal_args = ["--export-dir", &normal_dir_text, "--batch-size", "2"];
    let normal_output = run_cli(
        &normal_args,
        &[("AUDIT_MAINTENANCE_DATABASE_URL", migrator_url.as_str())],
        &[],
    )?;
    if !normal_output.status.success() {
        return Err(format!("normal CLI run failed: {}", combined_output(&normal_output)).into());
    }
    let normal_report = parse_report(&normal_output)?;
    if normal_report["exported_batches"].as_u64().unwrap_or(0) < 1
        || normal_report["exported_rows"].as_u64().unwrap_or(0) < 5
        || normal_report["purged_rows"].as_u64().unwrap_or(0) < 5
    {
        return Err(format!("normal CLI report mismatch: {normal_report}").into());
    }
    let normal_state = fixture_state(&tenant_two)?;
    if normal_state.get("AUDIT_EXPIRED").map(String::as_str) != Some("0")
        || normal_state.get("AUDIT_TOTAL").map(String::as_str)
            != Some(normal_expected_total.as_str())
        || normal_state.get("ARCHIVE_PURGED").map(String::as_str) != Some("1")
        || normal_state.get("ARCHIVE_PURGED_ROWS").map(String::as_str) != Some("5")
        || normal_state
            .get("RETENTION_SUMMARY_ROWS")
            .map(String::as_str)
            != Some("1")
    {
        return Err(format!("unexpected normal run state: {normal_state:?}").into());
    }
    let normal_files = find_tenant_files(&normal_dir, &tenant_two)?;
    if normal_files.len() != 2 {
        return Err(format!("expected two normal export files, found {normal_files:?}").into());
    }
    let normal_jsonl = normal_files
        .iter()
        .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("jsonl"))
        .ok_or("missing normal JSONL file")?
        .clone();
    let normal_manifest = normal_files
        .iter()
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".manifest.json"))
        })
        .ok_or("missing normal manifest file")?
        .clone();
    let manifest_value: Value = serde_json::from_str(&fs::read_to_string(&normal_manifest)?)?;
    let jsonl_bytes = fs::read(&normal_jsonl)?;
    let computed_sha = fixture_sha256(&normal_jsonl)?;
    if manifest_value["sha256_hex"].as_str() != Some(computed_sha.as_str())
        || manifest_value["row_count"].as_u64() != Some(5)
        || manifest_value["archive_uri"].as_str()
            != normal_jsonl.file_name().and_then(|name| name.to_str())
    {
        return Err(format!("manifest verification mismatch: {manifest_value}").into());
    }
    if !jsonl_bytes.ends_with(b"\n") {
        return Err("JSONL archive must end with newline".into());
    }
    let lines: Vec<&[u8]> = jsonl_bytes[..jsonl_bytes.len() - 1]
        .split(|byte| *byte == b'\n')
        .collect();
    if lines.len() != 5 {
        return Err("normal JSONL line count mismatch".into());
    }
    for line in lines {
        let value: Value = serde_json::from_slice(line)?;
        if !value.is_object() {
            return Err("JSONL line must be a JSON object".into());
        }
    }
    assert_summary_schema_entry(addr, &tenant_two_token)?;

    let normal_rerun = run_cli(
        &normal_args,
        &[("AUDIT_MAINTENANCE_DATABASE_URL", migrator_url.as_str())],
        &[],
    )?;
    if !normal_rerun.status.success() {
        return Err("normal rerun failed".into());
    }
    let normal_rerun_report = parse_report(&normal_rerun)?;
    if normal_rerun_report["exported_batches"].as_u64() != Some(0) {
        return Err(format!("normal rerun must be idempotent: {normal_rerun_report}").into());
    }

    let _ = server.stop();
    let _ = fs::remove_dir_all(&dry_dir);
    let _ = fs::remove_dir_all(&recovery_dir);
    let _ = fs::remove_dir_all(&normal_dir);
    println!(
        "W4_CLI_END_TO_END_OK dry_run=true tamper_rejected=true recovery=true normal_run=true live_schema=true idempotent=true"
    );
    Ok(())
}

#[test]
fn wave4_audit_retention_cli_debug_logs_never_leak_canary_password() -> TestResult<()> {
    let Some((migrator_url, _app_url)) = configured() else {
        return Ok(());
    };
    let _guard = serial_guard()?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let _ = fixture_output(&["run-migrations"])?;
    let role = format!("jixia_w4_canary_{}", std::process::id());
    let canary_password = format!("jixia_canary_pw_{nonce}");
    let _ = fixture_output(&["create-superuser-role", &role, &canary_password])?;
    let canary_url = replace_url_credentials(&migrator_url, &role, &canary_password)
        .ok_or("migrator URL must contain an authority")?;
    let export_dir = temp_export_dir("canary");
    let export_dir_text = export_dir.to_string_lossy().into_owned();
    let debug_output = run_cli(
        &["--export-dir", &export_dir_text, "--dry-run"],
        &[
            ("AUDIT_MAINTENANCE_DATABASE_URL", canary_url.as_str()),
            ("JIXIA_LOG", "debug"),
        ],
        &[],
    )?;
    let debug_text = combined_output(&debug_output);
    let failure_url_base = replace_url_credentials(&migrator_url, &role, &canary_password)
        .ok_or("migrator URL must contain an authority")?;
    let scheme_end = failure_url_base
        .find("://")
        .map(|index| index + 3)
        .ok_or("migrator URL must contain a scheme")?;
    let path_index = failure_url_base[scheme_end..]
        .rfind('/')
        .map(|index| scheme_end + index)
        .ok_or("migrator URL must contain a database path")?;
    let failure_url = format!("{}/missing_w4_database", &failure_url_base[..path_index]);
    let failed_output = run_cli(
        &["--export-dir", &export_dir_text, "--dry-run"],
        &[
            ("AUDIT_MAINTENANCE_DATABASE_URL", failure_url.as_str()),
            ("JIXIA_LOG", "debug"),
        ],
        &[],
    )?;
    let failed_text = combined_output(&failed_output);
    let _ = fixture_output(&["drop-role", &role])?;

    if !debug_output.status.success() {
        return Err(format!("debug canary run failed: {debug_text}").into());
    }
    let lower = debug_text.to_ascii_lowercase();
    if !lower.contains("\"level\":\"debug\"")
        || !debug_text.contains("audit_retention_maintenance_started")
    {
        return Err(format!("expected DEBUG tracing output, got: {debug_text}").into());
    }
    if debug_text.contains(&canary_password)
        || debug_text.contains(&canary_url)
        || debug_text.contains("postgres://")
    {
        return Err("DEBUG logs leaked the maintenance connection string or password".into());
    }
    if failed_output.status.success() {
        return Err("unreachable canary database should fail".into());
    }
    if failed_text.contains(&canary_password)
        || failed_text.contains(&canary_url)
        || failed_text.contains("postgres://")
    {
        return Err("failure logs leaked the maintenance connection string or password".into());
    }
    if export_dir.exists() {
        return Err("dry-run canary must not create the export directory".into());
    }
    println!(
        "W4_DEBUG_CANARY_OK debug=true password_leak=false connection_string_leak=false failure_path_leak=false"
    );
    Ok(())
}

mod pbt_support {
    use super::*;

    static ANNOUNCED: Mutex<bool> = Mutex::new(false);

    fn announce() {
        let mut announced = match ANNOUNCED.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if !*announced {
            *announced = true;
            println!(
                "PBT property=pbt_wave4_unique_slug_boundaries seed=0x004a_4958_4941 (319058102593) cases=1000 iterations=1000"
            );
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 1000,
            rng_seed: RngSeed::Fixed(0x004a_4958_4941),
            failure_persistence: None,
            ..ProptestConfig::default()
        })]
        #[test]
        fn pbt_wave4_unique_slug_boundaries(
            prefix_chars in prop::collection::vec(any::<char>(), 0..120),
            pid in 0u32..=u32::MAX,
            counter in 0u64..=u64::MAX,
            nanos_low in 0u32..=u32::MAX,
        ) {
            announce();
            let prefix: String = prefix_chars.into_iter().collect();
            let slug = support::unique_slug_with(&prefix, pid, counter, nanos_low);
            prop_assert!(!slug.is_empty());
            prop_assert!(slug.len() <= 64);
            for segment in slug.split('-') {
                prop_assert!(!segment.is_empty());
                prop_assert!(segment
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()));
            }
        }
    }
}
