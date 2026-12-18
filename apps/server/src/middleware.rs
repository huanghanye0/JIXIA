use crate::{problem::HttpError, server::AppState};
use axum::{
    extract::{Request, State},
    middleware::Next,
    response::{IntoResponse, Response},
};
use http::{header, HeaderMap};
use jixia_kernel_boundary::{SystemContext, SystemPurpose};

fn bearer(headers: &HeaderMap) -> Result<&str, HttpError> {
    let mut headers = headers.get_all(header::AUTHORIZATION).iter();
    let value = headers.next().ok_or_else(HttpError::unauthenticated)?;
    if headers.next().is_some() {
        return Err(HttpError::unauthenticated());
    }
    let value = value.to_str().map_err(|_| HttpError::unauthenticated())?;
    let token = value
        .strip_prefix("Bearer ")
        .ok_or_else(HttpError::unauthenticated)?;
    if token.is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(HttpError::unauthenticated());
    }
    Ok(token)
}

pub async fn tenant_auth(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let authenticated = match bearer(request.headers()) {
        Ok(token) => state
            .auth
            .authenticate(&state.pools, token)
            .await
            .map_err(HttpError::from),
        Err(error) => Err(error),
    };
    match authenticated {
        Ok(session) => {
            request.extensions_mut().insert(session);
            next.run(request).await
        }
        Err(error) => error.into_response(),
    }
}

pub async fn system_auth(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    match bearer(request.headers()) {
        Ok(token) if state.auth.authenticates_system(token) => {
            request
                .extensions_mut()
                .insert(SystemContext::new(SystemPurpose::TenantProvisioning));
            next.run(request).await
        }
        _ => HttpError::unauthenticated().into_response(),
    }
}
