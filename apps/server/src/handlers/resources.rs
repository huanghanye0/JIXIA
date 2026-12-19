use crate::{
    extract::{canonical_idempotency, idempotency, PageQueryExtractor, StrictJson},
    problem::HttpError,
    server::AppState,
};
use axum::{
    extract::{Path, State},
    Extension, Json,
};
use http::{HeaderMap, StatusCode};
use jixia_contracts::{
    CursorEntity, ListResponse, Resource, ResourceCreateRequest, ResourceId, ResourceResolveRequest,
};
use jixia_domain_identity::IdempotencyMethod;
use jixia_kernel::{resource_service, AuthenticatedSession};

pub async fn list_resources(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<Resource>>, HttpError> {
    let cursor = page.decode_cursor(CursorEntity::Resource)?;
    Ok(Json(
        resource_service::list_resources(&state.pools, &session, cursor, page.limit()).await?,
    ))
}

pub async fn create_resource(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    body: StrictJson<ResourceCreateRequest>,
) -> Result<(StatusCode, Json<Resource>), HttpError> {
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/resources",
        &[],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(
            resource_service::create_resource(&state.pools, &state.auth, &session, body.value, key)
                .await?,
        ),
    ))
}

pub async fn get_resource(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
) -> Result<Json<Resource>, HttpError> {
    let resource_id = ResourceId::parse(&raw).map_err(|_| HttpError::validation())?;
    Ok(Json(
        resource_service::get_resource(&state.pools, &session, resource_id).await?,
    ))
}

pub async fn resolve_resource(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    body: StrictJson<ResourceResolveRequest>,
) -> Result<Json<Resource>, HttpError> {
    idempotency(&headers, body.digest)?;
    Ok(Json(
        resource_service::resolve_resource(&state.pools, &session, body.value).await?,
    ))
}
