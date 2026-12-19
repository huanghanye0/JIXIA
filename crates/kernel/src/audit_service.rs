use crate::auth::AuthenticatedSession;
use crate::pdp::{
    builtin_capability, evaluate_pdp, now_from_db, scope_audit_target, write_governance_deny,
    write_require_approval, GovernanceDenyRequest, NewApprovalAudit, PrincipalSnapshot,
};
use crate::records::principal_id_from_parts;
use crate::{DbPools, KernelError};
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{
    AuditLog, AuditLogId, CursorEntity, Decision, ErrorCode, EventId, KeysetCursor, ListResponse,
    PageLimit, ReasonCode, ResourceKind, ResourceScope, TenantId, UtcTimestamp, UuidString,
};
use jixia_domain_audit::{parse_audit_decision, project_resource_id};
use jixia_domain_authz::catalog::AUDIT_LOG_READ;
use sqlx::Row;

fn forbidden(detail: &'static str) -> KernelError {
    KernelError::Request {
        code: ErrorCode::Forbidden,
        detail,
    }
}

fn decode_optional_principal(
    text: Option<String>,
    kind: Option<String>,
) -> Result<Option<jixia_contracts::PrincipalId>, KernelError> {
    match (text, kind) {
        (Some(text), Some(kind)) => Ok(Some(principal_id_from_parts(&kind, &text)?)),
        (None, None) => Ok(None),
        _ => Err(KernelError::Crypto),
    }
}

pub async fn list_audit_logs(
    pools: &DbPools,
    session: &AuthenticatedSession,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<AuditLog>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let read_capability = builtin_capability(AUDIT_LOG_READ)?;
    let tenant_scope = ResourceScope::Tenant { tenant_id };
    let evaluation = evaluate_pdp(
        tx.executor(),
        tenant_id,
        &actor_snapshot,
        &read_capability,
        &tenant_scope,
        now,
    )
    .await?;
    match evaluation.decision {
        Decision::Allow => {}
        Decision::Deny(_) => {
            tx.rollback().await?;
            let (scope_kind, scope_id) = scope_audit_target(&tenant_scope);
            write_governance_deny(
                pools,
                GovernanceDenyRequest {
                    tenant_id,
                    actor_principal_id: Some(actor),
                    action: "audit_log.list",
                    resource_kind: scope_kind,
                    resource_id: scope_id,
                    reason_code: evaluation.reason_code,
                    delegated_by_principal_id: evaluation.delegated_by_principal_id,
                },
            )
            .await?;
            return Err(forbidden("forbidden"));
        }
        Decision::RequireApproval => {
            tx.rollback().await?;
            let approval_request_id = write_require_approval(
                pools,
                tenant_id,
                NewApprovalAudit {
                    action: "audit_log.list",
                    resource_kind: "tenant",
                    resource_id: Some(tenant_id.as_uuid()),
                    capability_id: AUDIT_LOG_READ,
                    requester_principal_id: actor,
                    delegated_by_principal_id: evaluation.delegated_by_principal_id,
                    space_id: None,
                },
            )
            .await?;
            return Err(KernelError::ApprovalRequired {
                approval_request_id,
            });
        }
    }
    let fetch_limit = i64::from(limit.value()) + 1;
    let rows = sqlx::query(
        "SELECT a.id::text AS id_text, a.tenant_id::text AS tenant_text, a.occurred_at, \
                a.actor_principal_id::text AS actor_text, actor.kind AS actor_kind, \
                a.delegated_by_principal_id::text AS delegated_text, \
                delegated.kind AS delegated_kind, \
                a.action, a.resource_kind, a.resource_id::text AS resource_id_text, \
                a.decision, a.reason_code, a.correlation_id::text AS correlation_text, \
                a.event_id::text AS event_id_text \
         FROM core.audit_logs a \
         LEFT JOIN core.principals actor \
           ON actor.tenant_id=a.tenant_id AND actor.id=a.actor_principal_id \
         LEFT JOIN core.principals delegated \
           ON delegated.tenant_id=a.tenant_id AND delegated.id=a.delegated_by_principal_id \
         WHERE a.tenant_id=$1::core.jixia_uuidv7 AND ($2::uuid IS NULL OR a.id < $2::uuid) \
         ORDER BY a.id DESC LIMIT $3",
    )
    .bind(tenant_id.as_uuid())
    .bind(cursor.map(|value| value.id()))
    .bind(fetch_limit)
    .fetch_all(tx.executor())
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        let occurred_at =
            UtcTimestamp::from_jiff(row.try_get::<SqlTimestamp, _>("occurred_at")?.to_jiff());
        let actor_principal_id = decode_optional_principal(
            row.try_get::<Option<String>, _>("actor_text")?,
            row.try_get::<Option<String>, _>("actor_kind")?,
        )?;
        let delegated_by_principal_id = decode_optional_principal(
            row.try_get::<Option<String>, _>("delegated_text")?,
            row.try_get::<Option<String>, _>("delegated_kind")?,
        )?;
        let resource_kind = ResourceKind::parse(&row.try_get::<String, _>("resource_kind")?)
            .map_err(|_| KernelError::Crypto)?;
        let resource_id_text: Option<String> = row.try_get("resource_id_text")?;
        let resource_id = project_resource_id(resource_kind.as_str(), resource_id_text.as_deref())
            .map_err(|_| KernelError::Crypto)?;
        let decision = parse_audit_decision(&row.try_get::<String, _>("decision")?)
            .map_err(|_| KernelError::Crypto)?;
        let reason_code = ReasonCode::parse(&row.try_get::<String, _>("reason_code")?)
            .map_err(|_| KernelError::Crypto)?;
        let correlation_id = UuidString::parse(&row.try_get::<String, _>("correlation_text")?)
            .map_err(|_| KernelError::Crypto)?;
        let event_id_text: Option<String> = row.try_get("event_id_text")?;
        let event_id = match event_id_text {
            Some(text) => {
                Some(EventId::parse(&format!("evt_{text}")).map_err(|_| KernelError::Crypto)?)
            }
            None => None,
        };
        items.push(AuditLog {
            id: AuditLogId::parse(&format!("aud_{}", row.try_get::<String, _>("id_text")?))
                .map_err(|_| KernelError::Crypto)?,
            tenant_id: TenantId::parse(&format!(
                "tnt_{}",
                row.try_get::<String, _>("tenant_text")?
            ))
            .map_err(|_| KernelError::Crypto)?,
            occurred_at,
            actor_principal_id,
            delegated_by_principal_id,
            action: row.try_get("action")?,
            resource_kind,
            resource_id,
            decision,
            reason_code,
            correlation_id,
            event_id,
        });
    }
    let next_cursor = if rows.len() > limit.value() as usize {
        items.truncate(limit.value() as usize);
        let last = items.last().ok_or(KernelError::Crypto)?;
        Some(KeysetCursor::new(CursorEntity::AuditLog, last.id.as_uuid())?.encode())
    } else {
        None
    };
    tx.commit().await?;
    Ok(ListResponse::new(items, next_cursor))
}
