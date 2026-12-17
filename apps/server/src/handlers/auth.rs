use crate::{
    extract::{idempotency, StrictJson},
    problem::HttpError,
    server::AppState,
};
use axum::{extract::State, Extension, Json};
use http::{HeaderMap, StatusCode};
use jixia_contracts::{AuthSessionResponse, LoginRequest, Principal, RegisterRequest};
use jixia_kernel::{idempotency::request_digest, AuthenticatedSession};

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: StrictJson<LoginRequest>,
) -> Result<Json<AuthSessionResponse>, HttpError> {
    idempotency(&headers, body.digest)?;
    Ok(Json(state.auth.login(&state.pools, body.value).await?))
}

pub async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: StrictJson<RegisterRequest>,
) -> Result<(StatusCode, Json<AuthSessionResponse>), HttpError> {
    let key = idempotency(&headers, body.digest)?;
    Ok((
        StatusCode::CREATED,
        Json(state.auth.register(&state.pools, body.value, key).await?),
    ))
}

pub async fn me(Extension(session): Extension<AuthenticatedSession>) -> Json<Principal> {
    Json(session.principal)
}

pub async fn logout(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
) -> Result<StatusCode, HttpError> {
    let key = idempotency(&headers, request_digest(&[]))?;
    state.auth.logout(&state.pools, session, key).await?;
    Ok(StatusCode::NO_CONTENT)
}
