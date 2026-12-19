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
    CursorEntity, ListResponse, Space, SpaceConfiguration, SpaceConfigurationPutRequest,
    SpaceCreateRequest, SpaceId, SpacePolicy, SpacePolicyCreateRequest, SpacePolicyId,
    SpacePolicyUpdateRequest, SpaceUpdateRequest, StateTransitionRequest,
};
use jixia_domain_identity::IdempotencyMethod;
use jixia_kernel::{space_service, AuthenticatedSession};

pub async fn list_spaces(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<Space>>, HttpError> {
    let cursor = page.decode_cursor(CursorEntity::Space)?;
    Ok(Json(
        space_service::list_spaces(&state.pools, &session, cursor, page.limit()).await?,
    ))
}

pub async fn create_space(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    body: StrictJson<SpaceCreateRequest>,
) -> Result<(StatusCode, Json<Space>), HttpError> {
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/spaces",
        &[],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(
            space_service::create_space(&state.pools, &state.auth, &session, body.value, key)
                .await?,
        ),
    ))
}

pub async fn get_space(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
) -> Result<Json<Space>, HttpError> {
    let space_id = SpaceId::parse(&raw).map_err(|_| HttpError::validation())?;
    Ok(Json(
        space_service::get_space(&state.pools, &session, space_id).await?,
    ))
}

pub async fn update_space(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<SpaceUpdateRequest>,
) -> Result<Json<Space>, HttpError> {
    let space_id = SpaceId::parse(&raw).map_err(|_| HttpError::validation())?;
    let space_external = space_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Patch,
        "/api/v1/spaces/{space_id}",
        &[("space_id", space_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        space_service::update_space(
            &state.pools,
            &state.auth,
            &session,
            space_id,
            body.value,
            key,
        )
        .await?,
    ))
}

pub async fn transition_space(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<StateTransitionRequest>,
) -> Result<Json<Space>, HttpError> {
    let space_id = SpaceId::parse(&raw).map_err(|_| HttpError::validation())?;
    let space_external = space_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/spaces/{space_id}/transitions",
        &[("space_id", space_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        space_service::transition_space(
            &state.pools,
            &state.auth,
            &session,
            space_id,
            body.value,
            key,
        )
        .await?,
    ))
}

pub async fn list_space_policies(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<SpacePolicy>>, HttpError> {
    let space_id = SpaceId::parse(&raw).map_err(|_| HttpError::validation())?;
    let cursor = page.decode_cursor(CursorEntity::SpacePolicy)?;
    Ok(Json(
        space_service::list_space_policies(&state.pools, &session, space_id, cursor, page.limit())
            .await?,
    ))
}

pub async fn create_space_policy(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<SpacePolicyCreateRequest>,
) -> Result<(StatusCode, Json<SpacePolicy>), HttpError> {
    let space_id = SpaceId::parse(&raw).map_err(|_| HttpError::validation())?;
    let space_external = space_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/spaces/{space_id}/policies",
        &[("space_id", space_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(
            space_service::create_space_policy(
                &state.pools,
                &state.auth,
                &session,
                space_id,
                body.value,
                key,
            )
            .await?,
        ),
    ))
}

pub async fn update_space_policy(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path((space_raw, policy_raw)): Path<(String, String)>,
    headers: HeaderMap,
    body: StrictJson<SpacePolicyUpdateRequest>,
) -> Result<Json<SpacePolicy>, HttpError> {
    let space_id = SpaceId::parse(&space_raw).map_err(|_| HttpError::validation())?;
    let policy_id = SpacePolicyId::parse(&policy_raw).map_err(|_| HttpError::validation())?;
    let space_external = space_id.to_external();
    let policy_external = policy_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Patch,
        "/api/v1/spaces/{space_id}/policies/{policy_id}",
        &[
            ("space_id", space_external.as_str()),
            ("policy_id", policy_external.as_str()),
        ],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        space_service::update_space_policy(
            &state.pools,
            &state.auth,
            &session,
            space_id,
            policy_id,
            body.value,
            key,
        )
        .await?,
    ))
}

pub async fn get_space_configuration(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
) -> Result<Json<SpaceConfiguration>, HttpError> {
    let space_id = SpaceId::parse(&raw).map_err(|_| HttpError::validation())?;
    Ok(Json(
        space_service::get_space_configuration(&state.pools, &session, space_id).await?,
    ))
}

pub async fn put_space_configuration(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<SpaceConfigurationPutRequest>,
) -> Result<Json<SpaceConfiguration>, HttpError> {
    let space_id = SpaceId::parse(&raw).map_err(|_| HttpError::validation())?;
    let space_external = space_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Put,
        "/api/v1/spaces/{space_id}/configuration",
        &[("space_id", space_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        space_service::put_space_configuration(
            &state.pools,
            &state.auth,
            &session,
            space_id,
            body.value,
            key,
        )
        .await?,
    ))
}
