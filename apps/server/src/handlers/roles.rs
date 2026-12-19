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
    CursorEntity, ListResponse, Role, RoleCreateRequest, RoleId, RoleUpdateRequest,
};
use jixia_domain_identity::IdempotencyMethod;
use jixia_kernel::{rbac_service, AuthenticatedSession};

pub async fn list_roles(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<Role>>, HttpError> {
    let cursor = page.decode_cursor(CursorEntity::Role)?;
    Ok(Json(
        rbac_service::list_roles(&state.pools, &session, cursor, page.limit()).await?,
    ))
}

pub async fn create_role(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    body: StrictJson<RoleCreateRequest>,
) -> Result<(StatusCode, Json<Role>), HttpError> {
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/roles",
        &[],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(
            rbac_service::create_role(&state.pools, &state.auth, &session, body.value, key).await?,
        ),
    ))
}

pub async fn get_role(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
) -> Result<Json<Role>, HttpError> {
    let role_id = RoleId::parse(&raw).map_err(|_| HttpError::validation())?;
    Ok(Json(
        rbac_service::get_role(&state.pools, &session, role_id).await?,
    ))
}

pub async fn update_role(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<RoleUpdateRequest>,
) -> Result<Json<Role>, HttpError> {
    let role_id = RoleId::parse(&raw).map_err(|_| HttpError::validation())?;
    let role_external = role_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Patch,
        "/api/v1/roles/{role_id}",
        &[("role_id", role_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        rbac_service::update_role(
            &state.pools,
            &state.auth,
            &session,
            role_id,
            body.value,
            key,
        )
        .await?,
    ))
}
