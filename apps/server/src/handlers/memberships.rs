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
    CursorEntity, ListResponse, MembershipId, OrganizationId, OrganizationMembership,
    OrganizationMembershipCreateRequest, OrganizationMembershipUpdateRequest, SpaceId,
    SpaceMembership, SpaceMembershipCreateRequest, StateTransitionRequest,
};
use jixia_domain_identity::IdempotencyMethod;
use jixia_kernel::{membership_service, AuthenticatedSession};

pub async fn list_organization_memberships(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<OrganizationMembership>>, HttpError> {
    let organization_id = OrganizationId::parse(&raw).map_err(|_| HttpError::validation())?;
    let cursor = page.decode_cursor(CursorEntity::OrganizationMembership)?;
    Ok(Json(
        membership_service::list_organization_memberships(
            &state.pools,
            &session,
            organization_id,
            cursor,
            page.limit(),
        )
        .await?,
    ))
}

pub async fn create_organization_membership(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<OrganizationMembershipCreateRequest>,
) -> Result<(StatusCode, Json<OrganizationMembership>), HttpError> {
    let organization_id = OrganizationId::parse(&raw).map_err(|_| HttpError::validation())?;
    let organization_external = organization_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/organizations/{organization_id}/memberships",
        &[("organization_id", organization_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(
            membership_service::create_organization_membership(
                &state.pools,
                &state.auth,
                &session,
                organization_id,
                body.value,
                key,
            )
            .await?,
        ),
    ))
}

pub async fn update_organization_membership(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path((organization_raw, membership_raw)): Path<(String, String)>,
    headers: HeaderMap,
    body: StrictJson<OrganizationMembershipUpdateRequest>,
) -> Result<Json<OrganizationMembership>, HttpError> {
    let organization_id =
        OrganizationId::parse(&organization_raw).map_err(|_| HttpError::validation())?;
    let membership_id =
        MembershipId::parse(&membership_raw).map_err(|_| HttpError::validation())?;
    let organization_external = organization_id.to_external();
    let membership_external = membership_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Patch,
        "/api/v1/organizations/{organization_id}/memberships/{membership_id}",
        &[
            ("organization_id", organization_external.as_str()),
            ("membership_id", membership_external.as_str()),
        ],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        membership_service::update_organization_membership(
            &state.pools,
            &state.auth,
            &session,
            organization_id,
            membership_id,
            body.value,
            key,
        )
        .await?,
    ))
}

pub async fn transition_organization_membership(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path((organization_raw, membership_raw)): Path<(String, String)>,
    headers: HeaderMap,
    body: StrictJson<StateTransitionRequest>,
) -> Result<Json<OrganizationMembership>, HttpError> {
    let organization_id =
        OrganizationId::parse(&organization_raw).map_err(|_| HttpError::validation())?;
    let membership_id =
        MembershipId::parse(&membership_raw).map_err(|_| HttpError::validation())?;
    let organization_external = organization_id.to_external();
    let membership_external = membership_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/organizations/{organization_id}/memberships/{membership_id}/transitions",
        &[
            ("organization_id", organization_external.as_str()),
            ("membership_id", membership_external.as_str()),
        ],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        membership_service::transition_organization_membership(
            &state.pools,
            &state.auth,
            &session,
            organization_id,
            membership_id,
            body.value,
            key,
        )
        .await?,
    ))
}

pub async fn list_space_memberships(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<SpaceMembership>>, HttpError> {
    let space_id = SpaceId::parse(&raw).map_err(|_| HttpError::validation())?;
    let cursor = page.decode_cursor(CursorEntity::SpaceMembership)?;
    Ok(Json(
        membership_service::list_space_memberships(
            &state.pools,
            &session,
            space_id,
            cursor,
            page.limit(),
        )
        .await?,
    ))
}

pub async fn create_space_membership(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<SpaceMembershipCreateRequest>,
) -> Result<(StatusCode, Json<SpaceMembership>), HttpError> {
    let space_id = SpaceId::parse(&raw).map_err(|_| HttpError::validation())?;
    let space_external = space_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/spaces/{space_id}/memberships",
        &[("space_id", space_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(
            membership_service::create_space_membership(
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

pub async fn transition_space_membership(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path((space_raw, membership_raw)): Path<(String, String)>,
    headers: HeaderMap,
    body: StrictJson<StateTransitionRequest>,
) -> Result<Json<SpaceMembership>, HttpError> {
    let space_id = SpaceId::parse(&space_raw).map_err(|_| HttpError::validation())?;
    let membership_id =
        MembershipId::parse(&membership_raw).map_err(|_| HttpError::validation())?;
    let space_external = space_id.to_external();
    let membership_external = membership_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/spaces/{space_id}/memberships/{membership_id}/transitions",
        &[
            ("space_id", space_external.as_str()),
            ("membership_id", membership_external.as_str()),
        ],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        membership_service::transition_space_membership(
            &state.pools,
            &state.auth,
            &session,
            space_id,
            membership_id,
            body.value,
            key,
        )
        .await?,
    ))
}
