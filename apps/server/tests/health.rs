use axum::body::Body;
use http::Request;
use http_body_util::BodyExt;
use jixia_kernel::{run_migrations, DbPools};
use jixia_server::{router, serve_with_shutdown, AppConfig, AppState};
use std::error::Error;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower::ServiceExt;

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

#[tokio::test(flavor = "multi_thread")]
async fn health_and_ready_probes_and_graceful_shutdown() {
    let migrator_url = match std::env::var("MIGRATOR_DATABASE_URL") {
        Ok(value) if !value.is_empty() => value,
        _ => {
            let app = std::env::var("DATABASE_URL").ok();
            if app.is_none() {
                println!(
                    "SERVER_RUNTIME_TEST_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL to run the live HTTP probe"
                );
                return;
            }
            panic!("MIGRATOR_DATABASE_URL is required when DATABASE_URL is set");
        }
    };
    let app_url = match std::env::var("DATABASE_URL") {
        Ok(value) if !value.is_empty() => value,
        _ => panic!("DATABASE_URL is required when MIGRATOR_DATABASE_URL is set"),
    };
    ensure_app_password(&app_url);

    let result = run_live_probe(migrator_url, app_url).await;
    if let Err(error) = result {
        panic!("server health probe failed: {error}");
    }
}

fn ensure_app_password(app_url: &str) {
    if std::env::var("JIXIA_APP_PASSWORD").is_ok() {
        return;
    }
    if let Some(password) = password_from_url(app_url) {
        std::env::set_var("JIXIA_APP_PASSWORD", password);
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

async fn run_live_probe(migrator_url: String, app_url: String) -> TestResult {
    run_migrations(&migrator_url).await?;
    let config = AppConfig::from_env()?;
    let password = password_from_url(&app_url).unwrap_or_default();
    if !password.is_empty() {
        assert!(!format!("{config:?}").contains(&password));
    }
    assert!(format!("{config:?}").contains("REDACTED"));
    assert_eq!(config.main_database_url(), app_url);

    let pools =
        Arc::new(DbPools::connect(config.main_database_url(), config.audit_database_url()).await?);

    let state = AppState::new(Arc::clone(&pools), config.auth_service().await?);
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let server_state = state.clone();
    let server = tokio::spawn(async move {
        serve_with_shutdown(listener, server_state, async move {
            let _ = shutdown_rx.await;
        })
        .await
    });

    let (health_status, _health_body) = raw_get(addr, "/healthz").await?;
    assert_eq!(health_status, 200);
    let (ready_status, ready_body) = raw_get(addr, "/readyz").await?;
    assert_eq!(ready_status, 200);
    assert!(ready_body.contains("ready"));

    let router_response = router(state)
        .oneshot(Request::builder().uri("/healthz").body(Body::empty())?)
        .await?;
    assert_eq!(router_response.status(), http::StatusCode::OK);
    let body = router_response.into_body().collect().await?.to_bytes();
    assert!(std::str::from_utf8(&body)?.contains("ok"));

    pools.close().await;
    let (closed_ready_status, _) = raw_get(addr, "/readyz").await?;
    assert_eq!(closed_ready_status, 503);
    let (closed_health_status, _) = raw_get(addr, "/healthz").await?;
    assert_eq!(closed_health_status, 200);

    let _ = shutdown_tx.send(());
    match server.await {
        Ok(result) => result?,
        Err(error) => return Err(format!("server task join error: {error}").into()),
    }
    Ok(())
}

async fn raw_get(
    addr: SocketAddr,
    path: &'static str,
) -> Result<(u16, String), Box<dyn Error + Send + Sync>> {
    tokio::task::spawn_blocking(move || {
        let mut stream = std::net::TcpStream::connect(addr)?;
        let request = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes())?;
        let mut response = String::new();
        stream.read_to_string(&mut response)?;
        let status = response
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(0);
        Ok::<(u16, String), Box<dyn Error + Send + Sync>>((status, response))
    })
    .await?
}
