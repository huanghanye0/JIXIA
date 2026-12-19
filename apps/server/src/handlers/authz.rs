use crate::extract::idempotency;
use crate::{extract::StrictJson, problem::HttpError, server::AppState};
use axum::{extract::State, Extension, Json};
use http::HeaderMap;
use jixia_contracts::{AuthzCheckRequest, AuthzDecisionResponse};
use jixia_kernel::{authz_service, AuthenticatedSession};

pub async fn check_authorization(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    body: StrictJson<AuthzCheckRequest>,
) -> Result<Json<AuthzDecisionResponse>, HttpError> {
    idempotency(&headers, body.digest)?;
    Ok(Json(
        authz_service::check_authorization(&state.pools, &session, body.value).await?,
    ))
}
