use crate::config::ConfigError;
use crate::{
    handlers::{
        audit_logs, auth, authz, credentials, delegations, memberships, organizations, permissions,
        principals, resources, role_assignments, roles, spaces, system, tenant as tenant_handlers,
    },
    middleware,
};
use axum::extract::State;
use axum::http::StatusCode;
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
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
    #[error("maintenance error: {0}")]
    Maintenance(String),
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
        .route(
            "/api/v1/tenant",
            get(tenant_handlers::get_self_tenant).patch(tenant_handlers::update_self_tenant),
        )
        .route(
            "/api/v1/organizations",
            get(organizations::list_organizations).post(organizations::create_organization),
        )
        .route(
            "/api/v1/organizations/{organization_id}",
            get(organizations::get_organization).patch(organizations::update_organization),
        )
        .route(
            "/api/v1/organizations/{organization_id}/transitions",
            post(organizations::transition_organization),
        )
        .route(
            "/api/v1/principals",
            get(principals::list_principals).post(principals::create_principal),
        )
        .route(
            "/api/v1/principals/{principal_id}",
            get(principals::get_principal).patch(principals::update_principal),
        )
        .route(
            "/api/v1/principals/{principal_id}/transitions",
            post(principals::transition_principal),
        )
        .route(
            "/api/v1/principals/{principal_id}/credentials",
            get(credentials::list_credentials).post(credentials::create_credential),
        )
        .route(
            "/api/v1/principals/{principal_id}/credentials/{credential_id}/revoke",
            post(credentials::revoke_credential),
        )
        .route(
            "/api/v1/spaces",
            get(spaces::list_spaces).post(spaces::create_space),
        )
        .route(
            "/api/v1/spaces/{space_id}",
            get(spaces::get_space).patch(spaces::update_space),
        )
        .route(
            "/api/v1/spaces/{space_id}/transitions",
            post(spaces::transition_space),
        )
        .route(
            "/api/v1/spaces/{space_id}/policies",
            get(spaces::list_space_policies).post(spaces::create_space_policy),
        )
        .route(
            "/api/v1/spaces/{space_id}/policies/{policy_id}",
            patch(spaces::update_space_policy),
        )
        .route(
            "/api/v1/spaces/{space_id}/configuration",
            get(spaces::get_space_configuration).put(spaces::put_space_configuration),
        )
        .route(
            "/api/v1/organizations/{organization_id}/memberships",
            get(memberships::list_organization_memberships)
                .post(memberships::create_organization_membership),
        )
        .route(
            "/api/v1/organizations/{organization_id}/memberships/{membership_id}",
            patch(memberships::update_organization_membership),
        )
        .route(
            "/api/v1/organizations/{organization_id}/memberships/{membership_id}/transitions",
            post(memberships::transition_organization_membership),
        )
        .route(
            "/api/v1/spaces/{space_id}/memberships",
            get(memberships::list_space_memberships).post(memberships::create_space_membership),
        )
        .route(
            "/api/v1/spaces/{space_id}/memberships/{membership_id}/transitions",
            post(memberships::transition_space_membership),
        )
        .route(
            "/api/v1/roles",
            get(roles::list_roles).post(roles::create_role),
        )
        .route(
            "/api/v1/roles/{role_id}",
            get(roles::get_role).patch(roles::update_role),
        )
        .route(
            "/api/v1/permissions",
            get(permissions::list_permissions).post(permissions::create_permission),
        )
        .route(
            "/api/v1/roles/{role_id}/permissions",
            get(permissions::list_role_permissions).post(permissions::bind_role_permission),
        )
        .route(
            "/api/v1/roles/{role_id}/permissions/{permission_id}",
            delete(permissions::unbind_role_permission),
        )
        .route(
            "/api/v1/role-assignments",
            get(role_assignments::list_role_assignments)
                .post(role_assignments::create_role_assignment),
        )
        .route(
            "/api/v1/delegation-grants",
            get(delegations::list_delegation_grants).post(delegations::create_delegation_grant),
        )
        .route(
            "/api/v1/delegation-grants/{grant_id}",
            get(delegations::get_delegation_grant),
        )
        .route(
            "/api/v1/delegation-grants/{grant_id}/revoke",
            post(delegations::revoke_delegation_grant),
        )
        .route("/api/v1/authz/check", post(authz::check_authorization))
        .route(
            "/api/v1/resources",
            get(resources::list_resources).post(resources::create_resource),
        )
        .route(
            "/api/v1/resources/resolve",
            post(resources::resolve_resource),
        )
        .route(
            "/api/v1/resources/{resource_id}",
            get(resources::get_resource),
        )
        .route("/api/v1/audit-logs", get(audit_logs::list_audit_logs))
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
