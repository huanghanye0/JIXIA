use jixia_kernel::run_migrations;
use std::env;
use std::error::Error;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;
type LogEvent = (u8, Option<String>);

struct TestUrls {
    migrator_url: String,
    app_url: String,
    original_password: String,
}

fn non_empty_env(name: &str) -> Option<String> {
    match env::var(name) {
        Ok(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}

fn load_urls() -> Option<TestUrls> {
    let migrator_url = non_empty_env("MIGRATOR_DATABASE_URL");
    let app_url = non_empty_env("DATABASE_URL");
    match (migrator_url, app_url) {
        (None, None) => {
            println!(
                "SERVER_MIGRATION_LOG_TEST_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL to run the migration logging regression test"
            );
            None
        }
        (Some(migrator_url), Some(app_url)) => {
            let original_password = non_empty_env("JIXIA_APP_PASSWORD")
                .or_else(|| password_from_url(&app_url))
                .unwrap_or_else(|| {
                    panic!("JIXIA_APP_PASSWORD or a password in DATABASE_URL is required")
                });
            env::set_var("JIXIA_APP_PASSWORD", &original_password);
            Some(TestUrls {
                migrator_url,
                app_url,
                original_password,
            })
        }
        _ => panic!("MIGRATOR_DATABASE_URL and DATABASE_URL must be set together"),
    }
}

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

fn with_password(url: &str, password: &str) -> String {
    let scheme_end = match url.find("://") {
        Some(index) => index + 3,
        None => return url.to_owned(),
    };
    let rest = &url[scheme_end..];
    let host_start = match rest.rfind('@') {
        Some(index) => index + 1,
        None => return url.to_owned(),
    };
    let authority = &rest[..host_start - 1];
    let username = authority.split(':').next().unwrap_or(authority);
    format!(
        "{}{}:{}@{}",
        &url[..scheme_end],
        username,
        password,
        &rest[host_start..]
    )
}

fn spawn_reader<R: Read + Send + 'static>(
    reader: R,
    stream_id: u8,
    tx: Sender<LogEvent>,
) -> JoinHandle<String> {
    thread::spawn(move || {
        let mut collected = String::new();
        for line in BufReader::new(reader).lines() {
            match line {
                Ok(line) => {
                    collected.push_str(&line);
                    collected.push('\n');
                    let _ = tx.send((stream_id, Some(line)));
                }
                Err(_) => break,
            }
        }
        let _ = tx.send((stream_id, None));
        collected
    })
}

fn run_server_log_capture(
    urls: &TestUrls,
    canary_password: &str,
    log_filter: &str,
) -> Result<String, String> {
    let canary_app_url = with_password(&urls.app_url, canary_password);
    let canary_system_token = format!("sys_{canary_password}_token_0123456789");
    let canary_pepper = format!("pepper_{canary_password}_0123456789abcdef0123456789");
    let mut command = Command::new(env!("CARGO_BIN_EXE_jixia-server"));
    command
        .env("MIGRATOR_DATABASE_URL", &urls.migrator_url)
        .env("DATABASE_URL", &canary_app_url)
        .env("JIXIA_AUDIT_DATABASE_URL", &canary_app_url)
        .env("JIXIA_APP_PASSWORD", canary_password)
        .env("JIXIA_SYSTEM_TOKEN", &canary_system_token)
        .env("JIXIA_TOKEN_PEPPER", &canary_pepper)
        .env("JIXIA_LOG", log_filter)
        .env("JIXIA_SERVER_ADDR", "127.0.0.1:0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child: Child = command
        .spawn()
        .map_err(|error| format!("failed to spawn server binary: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "server stdout pipe missing".to_owned())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "server stderr pipe missing".to_owned())?;
    let (tx, rx): (Sender<LogEvent>, Receiver<LogEvent>) = mpsc::channel();
    let stdout_handle = spawn_reader(stdout, 0, tx.clone());
    let stderr_handle = spawn_reader(stderr, 1, tx);

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut eof = [false, false];
    let mut listening = false;
    let mut wait_error = None;
    while !listening && !(eof[0] && eof[1]) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            wait_error = Some("timed out waiting for the server listening log".to_owned());
            break;
        }
        match rx.recv_timeout(remaining) {
            Ok((_stream_id, Some(line))) => {
                if line.contains("jixia server listening") {
                    listening = true;
                }
            }
            Ok((stream_id, None)) => {
                eof[usize::from(stream_id)] = true;
            }
            Err(RecvTimeoutError::Timeout) => {
                wait_error = Some("timed out waiting for the server listening log".to_owned());
                break;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    if listening {
        let _ = child.kill();
    }
    let _ = child.wait();
    let stdout_text = stdout_handle
        .join()
        .map_err(|_| "stdout reader thread panicked".to_owned())?;
    let stderr_text = stderr_handle
        .join()
        .map_err(|_| "stderr reader thread panicked".to_owned())?;
    if let Some(error) = wait_error {
        return Err(error);
    }
    if !listening {
        return Err("server did not emit its listening log line".to_owned());
    }
    Ok(format!("{stdout_text}{stderr_text}"))
}

async fn restore_app_password(urls: &TestUrls) -> TestResult {
    env::set_var("JIXIA_APP_PASSWORD", &urls.original_password);
    run_migrations(&urls.migrator_url).await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn migration_password_never_logged_in_debug_mode() {
    let Some(urls) = load_urls() else {
        return;
    };
    let canary_password = format!(
        "jixia_canary_{}_{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default()
    );
    let migrator_url = urls.migrator_url.clone();
    let app_url = urls.app_url.clone();
    let canary_for_task = canary_password.clone();
    let capture_result = tokio::task::spawn_blocking(move || {
        let task_urls = TestUrls {
            migrator_url,
            app_url,
            original_password: String::new(),
        };
        run_server_log_capture(&task_urls, &canary_for_task, "debug")
    })
    .await;

    let restore_result = restore_app_password(&urls).await;
    if let Err(error) = restore_result {
        panic!("failed to restore the jixia_app password after the logging test: {error}");
    }

    let captured = match capture_result {
        Ok(Ok(captured)) => captured,
        Ok(Err(error)) => panic!("server logging regression test did not complete: {error}"),
        Err(error) => panic!("server logging regression task failed: {error}"),
    };
    assert!(
        !captured.contains(&canary_password),
        "migration logging leaked the canary password through stdout/stderr/tracing output"
    );
    assert!(!captured.contains(&format!("sys_{canary_password}_token_0123456789")));
    assert!(!captured.contains(&format!(
        "pepper_{canary_password}_0123456789abcdef0123456789"
    )));
    assert!(
        captured.contains("\"level\":\"INFO\"") || captured.contains("\"level\":\"info\""),
        "expected JSON structured logs from the server"
    );
}
