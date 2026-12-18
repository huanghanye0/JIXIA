use crate::{
    extract::{canonical_idempotency, StrictJson},
    problem::HttpError,
    server::AppState,
};
use axum::{extract::State, Extension, Json};
use http::HeaderMap;
use jixia_contracts::{Tenant, TenantUpdateRequest};
use jixia_domain_identity::IdempotencyMethod;
use jixia_kernel::{identity_service, AuthenticatedSession};

pub async fn get_self_tenant(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
) -> Result<Json<Tenant>, HttpError> {
    Ok(Json(
        identity_service::get_self_tenant(&state.pools, &session).await?,
    ))
}

pub async fn update_self_tenant(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    body: StrictJson<TenantUpdateRequest>,
) -> Result<Json<Tenant>, HttpError> {
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Patch,
        "/api/v1/tenant",
        &[],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        identity_service::update_self_tenant(&state.pools, &state.auth, &session, body.value, key)
            .await?,
    ))
}
