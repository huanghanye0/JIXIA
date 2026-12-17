use crate::{
    extract::{idempotency, StrictJson},
    problem::HttpError,
    server::AppState,
};
use axum::{
    extract::{Path, State},
    Extension, Json,
};
use http::{HeaderMap, StatusCode};
use jixia_contracts::{
    Principal, SystemBootstrapAdminRequest, SystemTenantCreateRequest, SystemTenantCreateResponse,
    Tenant, TenantId,
};
use jixia_kernel::get_system_tenant;
use jixia_kernel_boundary::SystemContext;

pub async fn create_tenant(
    State(state): State<AppState>,
    Extension(system): Extension<SystemContext>,
    headers: HeaderMap,
    body: StrictJson<SystemTenantCreateRequest>,
) -> Result<(StatusCode, Json<SystemTenantCreateResponse>), HttpError> {
    let key = idempotency(&headers, body.digest)?;
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .auth
                .create_tenant(&state.pools, system, body.value, key)
                .await?,
        ),
    ))
}

pub async fn get_tenant(
    State(state): State<AppState>,
    Path(raw): Path<String>,
) -> Result<Json<Tenant>, HttpError> {
    let id = TenantId::parse(&raw).map_err(|_| HttpError::validation())?;
    Ok(Json(get_system_tenant(&state.pools, id).await?))
}

pub async fn bootstrap_admin(
    State(state): State<AppState>,
    Extension(system): Extension<SystemContext>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<SystemBootstrapAdminRequest>,
) -> Result<(StatusCode, Json<Principal>), HttpError> {
    let id = TenantId::parse(&raw).map_err(|_| HttpError::validation())?;
    let key = idempotency(&headers, body.digest)?;
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .auth
                .bootstrap_admin(&state.pools, system, id, body.value, key)
                .await?,
        ),
    ))
}
