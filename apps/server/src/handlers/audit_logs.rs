use crate::{extract::PageQueryExtractor, problem::HttpError, server::AppState};
use axum::{extract::State, Extension, Json};
use jixia_contracts::{AuditLog, CursorEntity, ListResponse};
use jixia_kernel::{audit_service, AuthenticatedSession};

pub async fn list_audit_logs(
    State(state): State<AppState>,
    Extension(session): Extension<AuthenticatedSession>,
    page: PageQueryExtractor,
) -> Result<Json<ListResponse<AuditLog>>, HttpError> {
    let cursor = page.decode_cursor(CursorEntity::AuditLog)?;
    Ok(Json(
        audit_service::list_audit_logs(&state.pools, &session, cursor, page.limit()).await?,
    ))
}
