use crate::auth::AuthenticatedSession;
use crate::pdp::{
    authorize_authz_check_caller, evaluate_pdp, load_principal, load_space_context, now_from_db,
    scope_audit_target, write_governance_deny, write_require_approval, GovernanceDenyRequest,
    NewApprovalAudit, PrincipalSnapshot,
};
use crate::{DbPools, KernelError};
use jixia_contracts::{
    AuditDecision, AuthzCheckRequest, AuthzDecisionResponse, Decision, ErrorCode, ReasonCode,
    ResourceScope, SpaceStatus,
};

fn forbidden(detail: &'static str) -> KernelError {
    KernelError::Request {
        code: ErrorCode::Forbidden,
        detail,
    }
}

fn not_found(detail: &'static str) -> KernelError {
    KernelError::Request {
        code: ErrorCode::NotFound,
        detail,
    }
}

pub async fn check_authorization(
    pools: &DbPools,
    session: &AuthenticatedSession,
    request: AuthzCheckRequest,
) -> Result<AuthzDecisionResponse, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    if request.scope.tenant_id() != tenant_id {
        tx.rollback().await?;
        return Err(not_found("scope not found"));
    }
    let mut target_space_deleted = false;
    match &request.scope {
        ResourceScope::Tenant { .. } => {}
        ResourceScope::Organization {
            organization_id, ..
        } => {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM core.organizations WHERE tenant_id=$1 AND id=$2)",
            )
            .bind(tenant_id.as_uuid())
            .bind(organization_id.as_uuid())
            .fetch_one(tx.executor())
            .await?;
            if !exists {
                tx.rollback().await?;
                return Err(not_found("organization not found"));
            }
        }
        ResourceScope::Space {
            organization_id,
            space_id,
            ..
        } => {
            let Some(space) = load_space_context(tx.executor(), tenant_id, *space_id).await? else {
                tx.rollback().await?;
                return Err(not_found("space not found"));
            };
            if space.organization_id != *organization_id {
                tx.rollback().await?;
                return Err(not_found("space not found"));
            }
            target_space_deleted = space.status == SpaceStatus::Deleted;
        }
    }
    let Some(target) = load_principal(tx.executor(), tenant_id, request.principal_id).await? else {
        tx.rollback().await?;
        return Err(not_found("principal not found"));
    };
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    if target.id != actor {
        let decision = authorize_authz_check_caller(
            tx.executor(),
            tenant_id,
            &actor_snapshot,
            &request.scope,
            target_space_deleted,
            now,
        )
        .await?;
        if !decision.allowed {
            tx.rollback().await?;
            write_governance_deny(
                pools,
                GovernanceDenyRequest {
                    tenant_id,
                    actor_principal_id: Some(actor),
                    action: "authz.check",
                    resource_kind: "authorization",
                    resource_id: None,
                    reason_code: decision.reason_code,
                    delegated_by_principal_id: decision.delegated_by_principal_id,
                },
            )
            .await?;
            return Err(forbidden("forbidden"));
        }
    }
    let evaluation = evaluate_pdp(
        tx.executor(),
        tenant_id,
        &target,
        &request.capability_id,
        &request.scope,
        now,
    )
    .await?;
    let (scope_kind, scope_resource_id) = scope_audit_target(&request.scope);
    let reason_code = ReasonCode::parse(evaluation.reason_code)?;
    match evaluation.decision {
        Decision::Allow => {
            tx.commit().await?;
            Ok(AuthzDecisionResponse {
                decision: AuditDecision::Allow,
                reason_code,
            })
        }
        Decision::Deny(_) => {
            tx.rollback().await?;
            write_governance_deny(
                pools,
                GovernanceDenyRequest {
                    tenant_id,
                    actor_principal_id: Some(target.id),
                    action: request.capability_id.as_str(),
                    resource_kind: scope_kind,
                    resource_id: scope_resource_id,
                    reason_code: evaluation.reason_code,
                    delegated_by_principal_id: evaluation.delegated_by_principal_id,
                },
            )
            .await?;
            Ok(AuthzDecisionResponse {
                decision: AuditDecision::Deny,
                reason_code,
            })
        }
        Decision::RequireApproval => {
            tx.rollback().await?;
            write_require_approval(
                pools,
                tenant_id,
                NewApprovalAudit {
                    action: request.capability_id.as_str(),
                    resource_kind: scope_kind,
                    resource_id: scope_resource_id,
                    capability_id: request.capability_id.as_str(),
                    requester_principal_id: target.id,
                    delegated_by_principal_id: evaluation.delegated_by_principal_id,
                    space_id: request.scope.space_id(),
                },
            )
            .await?;
            Ok(AuthzDecisionResponse {
                decision: AuditDecision::RequireApproval,
                reason_code,
            })
        }
    }
}
