use crate::{
    extract::{canonical_idempotency, PageQueryExtractor, StrictJson},
    problem::HttpError,
    server::AppState,
};
use axum::{
    extract::{Path, State},
    Extension, Json,
};
use http::{HeaderMap, StatusCode};
use jixia_contracts::{
    CursorEntity, ListResponse, Principal, PrincipalCreateRequest, PrincipalId,
    PrincipalUpdateRequest, StateTransitionRequest,
};
use jixia_domain_identity::IdempotencyMethod;
use jixia_kernel::{identity_service, AuthenticatedSession};

pub async fn list_principals(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<Principal>>, HttpError> {
    let cursor = page.decode_cursor(CursorEntity::Principal)?;
    Ok(Json(
        identity_service::list_principals(&state.pools, &session, cursor, page.limit()).await?,
    ))
}

pub async fn create_principal(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    body: StrictJson<PrincipalCreateRequest>,
) -> Result<(StatusCode, Json<Principal>), HttpError> {
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/principals",
        &[],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(
            identity_service::create_principal(
                &state.pools,
                &state.auth,
                &session,
                body.value,
                key,
            )
            .await?,
        ),
    ))
}

pub async fn get_principal(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
) -> Result<Json<Principal>, HttpError> {
    let principal_id = PrincipalId::parse(&raw).map_err(|_| HttpError::validation())?;
    Ok(Json(
        identity_service::get_principal(&state.pools, &session, principal_id).await?,
    ))
}

pub async fn update_principal(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<PrincipalUpdateRequest>,
) -> Result<Json<Principal>, HttpError> {
    let principal_id = PrincipalId::parse(&raw).map_err(|_| HttpError::validation())?;
    let principal_external = principal_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Patch,
        "/api/v1/principals/{principal_id}",
        &[("principal_id", principal_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        identity_service::update_principal(
            &state.pools,
            &state.auth,
            &session,
            principal_id,
            body.value,
            key,
        )
        .await?,
    ))
}

pub async fn transition_principal(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<StateTransitionRequest>,
) -> Result<Json<Principal>, HttpError> {
    let principal_id = PrincipalId::parse(&raw).map_err(|_| HttpError::validation())?;
    let principal_external = principal_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/principals/{principal_id}/transitions",
        &[("principal_id", principal_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        identity_service::transition_principal(
            &state.pools,
            &state.auth,
            &session,
            principal_id,
            body.value,
            key,
        )
        .await?,
    ))
}
