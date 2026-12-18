use crate::config::ConfigError;
use crate::{
    handlers::{auth, system},
    middleware,
};
use axum::extract::State;
use axum::http::StatusCode;
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use http::header;
use jixia_kernel::{AuthService, DbPools, KernelError};
use serde_json::json;
use std::future::Future;
use std::sync::Arc;
use thiserror::Error;
use tokio::net::TcpListener;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::sensitive_headers::{
    SetSensitiveRequestHeadersLayer, SetSensitiveResponseHeadersLayer,
};
use tower_http::trace::TraceLayer;

#[derive(Clone)]
pub struct AppState {
    pub pools: Arc<DbPools>,
    pub auth: Arc<AuthService>,
}

impl AppState {
    pub fn new(pools: Arc<DbPools>, auth: AuthService) -> Self {
        Self {
            pools,
            auth: Arc::new(auth),
        }
    }
}

#[derive(Debug, Error)]
pub enum ServerError {
    #[error("configuration error: {0}")]
    Config(#[from] ConfigError),
    #[error("kernel error: {0}")]
    Kernel(#[from] KernelError),
    #[error("server I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub fn init_tracing(log_filter: &str) {
    let filter = match tracing_subscriber::EnvFilter::try_new(log_filter) {
        Ok(filter) => filter,
        Err(_) => tracing_subscriber::EnvFilter::new("info"),
    };
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_target(true)
        .with_env_filter(filter);
    let _ = subscriber.try_init();
}

pub fn router(state: AppState) -> Router {
    let tenant = Router::new()
        .route("/api/v1/auth/me", get(auth::me))
        .route("/api/v1/auth/logout", post(auth::logout))
        .route_layer(from_fn_with_state(state.clone(), middleware::tenant_auth));
    let system = Router::new()
        .route("/api/v1/system/tenants", post(system::create_tenant))
        .route(
            "/api/v1/system/tenants/{tenant_id}",
            get(system::get_tenant),
        )
        .route(
            "/api/v1/system/tenants/{tenant_id}/bootstrap-admin",
            post(system::bootstrap_admin),
        )
        .route_layer(from_fn_with_state(state.clone(), middleware::system_auth));
    Router::new()
        .merge(tenant)
        .merge(system)
        .route("/api/v1/auth/login", post(auth::login))
        .route("/api/v1/auth/register", post(auth::register))
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .layer(TraceLayer::new_for_http())
        .layer(SetSensitiveRequestHeadersLayer::new([
            header::AUTHORIZATION,
        ]))
        .layer(SetSensitiveResponseHeadersLayer::new([
            header::AUTHORIZATION,
            header::SET_COOKIE,
        ]))
        .layer(CatchPanicLayer::new())
        .with_state(state)
}

async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, Json(json!({ "status": "ok" })))
}

async fn readyz(State(state): State<AppState>) -> Response {
    match state.pools.check_ready().await {
        Ok(health) => (
            StatusCode::OK,
            Json(json!({
                "status": "ready",
                "server_version_num": health.server_version_num,
            })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "status": "not_ready" })),
        )
            .into_response(),
    }
}

pub async fn serve(listener: TcpListener, state: AppState) -> Result<(), ServerError> {
    serve_with_shutdown(listener, state, shutdown_signal()).await
}

pub async fn serve_with_shutdown<F>(
    listener: TcpListener,
    state: AppState,
    shutdown: F,
) -> Result<(), ServerError>
where
    F: Future<Output = ()> + Send + 'static,
{
    let app = router(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
        .map_err(ServerError::Io)?;
    Ok(())
}

pub async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::warn!(%error, "failed to listen for Ctrl+C");
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                let _ = signal.recv().await;
            }
            Err(error) => {
                tracing::warn!(%error, "failed to listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutdown signal received");
}
