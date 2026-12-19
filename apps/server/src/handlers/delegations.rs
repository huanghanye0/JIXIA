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
    CursorEntity, DelegationGrant, DelegationGrantCreateRequest, DelegationGrantId, ListResponse,
};
use jixia_domain_identity::IdempotencyMethod;
use jixia_kernel::{delegation_service, AuthenticatedSession};

pub async fn list_delegation_grants(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<DelegationGrant>>, HttpError> {
    let cursor = page.decode_cursor(CursorEntity::DelegationGrant)?;
    Ok(Json(
        delegation_service::list_delegation_grants(&state.pools, &session, cursor, page.limit())
            .await?,
    ))
}

pub async fn create_delegation_grant(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    body: StrictJson<DelegationGrantCreateRequest>,
) -> Result<(StatusCode, Json<DelegationGrant>), HttpError> {
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/delegation-grants",
        &[],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(
            delegation_service::create_delegation_grant(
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

pub async fn get_delegation_grant(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
) -> Result<Json<DelegationGrant>, HttpError> {
    let grant_id = DelegationGrantId::parse(&raw).map_err(|_| HttpError::validation())?;
    Ok(Json(
        delegation_service::get_delegation_grant(&state.pools, &session, grant_id).await?,
    ))
}

pub async fn revoke_delegation_grant(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
) -> Result<Json<DelegationGrant>, HttpError> {
    let grant_id = DelegationGrantId::parse(&raw).map_err(|_| HttpError::validation())?;
    let grant_external = grant_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/delegation-grants/{grant_id}/revoke",
        &[("grant_id", grant_external.as_str())],
        Some(&actor),
        &[],
    )?;
    Ok(Json(
        delegation_service::revoke_delegation_grant(
            &state.pools,
            &state.auth,
            &session,
            grant_id,
            key,
        )
        .await?,
    ))
}
