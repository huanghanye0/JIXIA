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
    Credential, CredentialCreateRequest, CredentialId, CursorEntity, ListResponse, PrincipalId,
};
use jixia_domain_identity::IdempotencyMethod;
use jixia_kernel::{identity_service, AuthenticatedSession};

pub async fn list_credentials(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<Credential>>, HttpError> {
    let principal_id = PrincipalId::parse(&raw).map_err(|_| HttpError::validation())?;
    let cursor = page.decode_cursor(CursorEntity::Credential)?;
    Ok(Json(
        identity_service::list_credentials(
            &state.pools,
            &session,
            principal_id,
            cursor,
            page.limit(),
        )
        .await?,
    ))
}

pub async fn create_credential(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(raw): Path<String>,
    headers: HeaderMap,
    body: StrictJson<CredentialCreateRequest>,
) -> Result<(StatusCode, Json<Credential>), HttpError> {
    let principal_id = PrincipalId::parse(&raw).map_err(|_| HttpError::validation())?;
    let principal_external = principal_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/principals/{principal_id}/credentials",
        &[("principal_id", principal_external.as_str())],
        Some(&actor),
        &body.raw_body,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(
            identity_service::create_credential(
                &state.pools,
                &state.auth,
                &session,
                principal_id,
                body.value,
                key,
            )
            .await?,
        ),
    ))
}

pub async fn revoke_credential(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path((principal_raw, credential_raw)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Json<Credential>, HttpError> {
    let principal_id = PrincipalId::parse(&principal_raw).map_err(|_| HttpError::validation())?;
    let credential_id =
        CredentialId::parse(&credential_raw).map_err(|_| HttpError::validation())?;
    let principal_external = principal_id.to_external();
    let credential_external = credential_id.to_external();
    let actor = session.principal.id.to_external();
    let key = canonical_idempotency(
        &headers,
        IdempotencyMethod::Post,
        "/api/v1/principals/{principal_id}/credentials/{credential_id}/revoke",
        &[
            ("principal_id", principal_external.as_str()),
            ("credential_id", credential_external.as_str()),
        ],
        Some(&actor),
        &[],
    )?;
    Ok(Json(
        identity_service::revoke_credential(
            &state.pools,
            &state.auth,
            &session,
            principal_id,
            credential_id,
            key,
        )
        .await?,
    ))
}
