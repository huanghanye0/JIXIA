use crate::{
    extract::{canonical_idempotency, EmptyQueryExtractor, PageQueryExtractor, StrictJson},
    problem::HttpError,
    server::AppState,
};
use axum::{
    extract::{Path, State},
    Extension, Json,
};
use http::{HeaderMap, StatusCode};
use jixia_contracts::{
    CursorEntity, ListResponse, Permission, PermissionCreateRequest, PermissionId, RoleId,
    RolePermissionBindRequest,
};
use jixia_domain_identity::IdempotencyMethod;
use jixia_kernel::{rbac_service, AuthenticatedSession};

pub async fn list_permissions(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<Permission>>, HttpError> {
    let cursor = page.decode_cursor(CursorEntity::Permission)?;
    Ok(Json(
        rbac_service::list_permissions(&state.pools, &session, cursor, page.limit()).await?,
    ))
}

pub async fn create_permission(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    body: StrictJson<PermissionCreateRequest>,
) -> Result<(StatusCode, Json<Permission>), HttpError> {
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/permissions",
        &[],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(
            rbac_service::create_permission(&state.pools, &state.auth, &session, body.value, key)
                .await?,
        ),
    ))
}

pub async fn list_role_permissions(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    _empty: EmptyQueryExtractor,
) -> Result<Json<ListResponse<Permission>>, HttpError> {
    let role_id = RoleId::parse(&raw).map_err(|_| HttpError::validation())?;
    Ok(Json(
        rbac_service::list_role_permissions(&state.pools, &session, role_id).await?,
    ))
}

pub async fn bind_role_permission(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<RolePermissionBindRequest>,
) -> Result<Json<Permission>, HttpError> {
    let role_id = RoleId::parse(&raw).map_err(|_| HttpError::validation())?;
    let role_external = role_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/roles/{role_id}/permissions",
        &[("role_id", role_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok(Json(
        rbac_service::bind_role_permission(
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

pub async fn unbind_role_permission(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path((role_raw, permission_raw)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<StatusCode, HttpError> {
    let role_id = RoleId::parse(&role_raw).map_err(|_| HttpError::validation())?;
    let permission_id =
        PermissionId::parse(&permission_raw).map_err(|_| HttpError::validation())?;
    let role_external = role_id.to_external();
    let permission_external = permission_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Delete,
        "/api/v1/roles/{role_id}/permissions/{permission_id}",
        &[
            ("role_id", role_external.as_str()),
            ("permission_id", permission_external.as_str()),
        ],
        Some(&actor),
        &[],
    )?;
    rbac_service::unbind_role_permission(
        &state.pools,
        &state.auth,
        &session,
        role_id,
        permission_id,
        key,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
