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
    CursorEntity, ListResponse, Organization, OrganizationCreateRequest, OrganizationId,
    OrganizationUpdateRequest, StateTransitionRequest,
};
use jixia_domain_identity::IdempotencyMethod;
use jixia_kernel::{identity_service, AuthenticatedSession};

pub async fn list_organizations(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<Organization>>, HttpError> {
    let cursor = page.decode_cursor(CursorEntity::Organization)?;
    Ok(Json(
        identity_service::list_organizations(&state.pools, &session, cursor, page.limit()).await?,
    ))
}

pub async fn create_organization(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    body: StrictJson<OrganizationCreateRequest>,
) -> Result<(StatusCode, Json<Organization>), HttpError> {
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/organizations",
        &[],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(
            identity_service::create_organization(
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

pub async fn get_organization(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
) -> Result<Json<Organization>, HttpError> {
    let organization_id = OrganizationId::parse(&raw).map_err(|_| HttpError::validation())?;
    Ok(Json(
        identity_service::get_organization(&state.pools, &session, organization_id).await?,
    ))
}

pub async fn update_organization(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<OrganizationUpdateRequest>,
) -> Result<Json<Organization>, HttpError> {
    let organization_id = OrganizationId::parse(&raw).map_err(|_| HttpError::validation())?;
    let organization_external = organization_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Patch,
        "/api/v1/organizations/{organization_id}",
        &[("organization_id", organization_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        identity_service::update_organization(
            &state.pools,
            &state.auth,
            &session,
            organization_id,
            body.value,
            key,
        )
        .await?,
    ))
}

pub async fn transition_organization(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<StateTransitionRequest>,
) -> Result<Json<Organization>, HttpError> {
    let organization_id = OrganizationId::parse(&raw).map_err(|_| HttpError::validation())?;
    let organization_external = organization_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/organizations/{organization_id}/transitions",
        &[("organization_id", organization_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        identity_service::transition_organization(
            &state.pools,
            &state.auth,
            &session,
            organization_id,
            body.value,
            key,
        )
        .await?,
    ))
}
