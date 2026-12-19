use crate::{
    extract::{canonical_idempotency, PageQueryExtractor, StrictJson},
    problem::HttpError,
    server::AppState,
};
use axum::{extract::State, Extension, Json};
use http::{HeaderMap, StatusCode};
use jixia_contracts::{
    CursorEntity, ListResponse, PrincipalRoleAssignment, RoleAssignmentCreateRequest,
};
use jixia_domain_identity::IdempotencyMethod;
use jixia_kernel::{rbac_service, AuthenticatedSession};

pub async fn list_role_assignments(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<PrincipalRoleAssignment>>, HttpError> {
    let cursor = page.decode_cursor(CursorEntity::RoleAssignment)?;
    Ok(Json(
        rbac_service::list_role_assignments(&state.pools, &session, cursor, page.limit()).await?,
    ))
}

pub async fn create_role_assignment(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    body: StrictJson<RoleAssignmentCreateRequest>,
) -> Result<(StatusCode, Json<PrincipalRoleAssignment>), HttpError> {
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/role-assignments",
        &[],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(
            rbac_service::create_role_assignment(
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
