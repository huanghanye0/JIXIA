use crate::audit::RequireApprovalAudit;
use crate::records::{
    delegation_grant_from_row, parse_policy_effect, parse_principal_status_kernel,
    parse_risk_level, parse_scope_kind, parse_space_status_kernel, principal_id_from_parts,
    principal_kind,
};
use crate::{DbPools, KernelError, PgTenantTx};
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{
    ApprovalRequestId, AuthorizationRequest, CapabilityId, Decision, DelegationEvaluation,
    DelegationGrant, DenyReason, ErrorCode, MemberRole, OrganizationId, PolicyEffect, PolicyRule,
    Principal, PrincipalId, PrincipalKind, PrincipalStatus, ResourceScope, RiskLevel, ScopeKind,
    SpaceId, SpaceStatus, TenantId, UtcTimestamp, UuidString, Visibility,
};
use jixia_domain_authz::{
    attenuated_capabilities, default_risk_level, direct_effective_capabilities,
    first_delegator_providing, should_synthesize_high_risk_agent_rule, structural_capabilities,
    synthesized_high_risk_agent_rule, StructuralContext, StructuralScope,
};
use jixia_domain_identity::parse_member_role;
use jixia_domain_space::parse_visibility;
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, Row};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug, Clone)]
pub(crate) struct PrincipalSnapshot {
    pub id: PrincipalId,
    pub kind: PrincipalKind,
    pub status: PrincipalStatus,
}

impl PrincipalSnapshot {
    pub(crate) fn from_principal(principal: &Principal) -> Self {
        Self {
            id: principal.id,
            kind: principal.kind,
            status: principal.status,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SpaceContext {
    pub organization_id: OrganizationId,
    pub visibility: Visibility,
    pub status: SpaceStatus,
    pub require_approval_for_high_risk: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct PdpEvaluation {
    pub decision: Decision,
    pub reason_code: &'static str,
    pub delegated_by_principal_id: Option<PrincipalId>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PdpAuthorization {
    pub delegated_by_principal_id: Option<PrincipalId>,
}

pub(crate) fn builtin_capability(raw: &str) -> Result<CapabilityId, KernelError> {
    CapabilityId::parse(raw).map_err(KernelError::from)
}

fn policy_matches_rule(
    rule: &PolicyRule,
    principal: &PrincipalSnapshot,
    capability_id: &CapabilityId,
) -> bool {
    rule.capability_id == *capability_id
        && rule.principal_id.is_none_or(|id| id == principal.id)
        && rule
            .principal_kind
            .is_none_or(|kind| kind == principal.kind)
}

pub(crate) async fn load_principal(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    id: PrincipalId,
) -> Result<Option<PrincipalSnapshot>, KernelError> {
    let row = sqlx::query(
        "SELECT id::text AS id_text, kind, status \
         FROM core.principals WHERE tenant_id=$1 AND id=$2",
    )
    .bind(tenant_id.as_uuid())
    .bind(id.as_uuid())
    .fetch_optional(&mut *conn)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let kind_text: String = row.try_get("kind")?;
    let kind = principal_kind(&kind_text)?;
    if kind != id.kind() {
        return Ok(None);
    }
    let status_text: String = row.try_get("status")?;
    let status = parse_principal_status_kernel(&status_text)?;
    Ok(Some(PrincipalSnapshot { id, kind, status }))
}

pub(crate) async fn load_space_context(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
) -> Result<Option<SpaceContext>, KernelError> {
    let row = sqlx::query(
        "SELECT s.organization_id::text AS organization_text, s.visibility, s.status, \
                coalesce(c.require_approval_for_high_risk, FALSE) AS require_approval_for_high_risk \
         FROM core.spaces s \
         LEFT JOIN core.space_configurations c \
           ON c.tenant_id=s.tenant_id AND c.space_id=s.id \
         WHERE s.tenant_id=$1 AND s.id=$2",
    )
    .bind(tenant_id.as_uuid())
    .bind(space_id.as_uuid())
    .fetch_optional(&mut *conn)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let organization_text: String = row.try_get("organization_text")?;
    let organization_id = OrganizationId::parse(&format!("org_{organization_text}"))
        .map_err(|_| KernelError::Crypto)?;
    let visibility = parse_visibility(&row.try_get::<String, _>("visibility")?)
        .map_err(|_| KernelError::Crypto)?;
    let status = parse_space_status_kernel(&row.try_get::<String, _>("status")?)?;
    Ok(Some(SpaceContext {
        organization_id,
        visibility,
        status,
        require_approval_for_high_risk: row.try_get("require_approval_for_high_risk")?,
    }))
}

pub(crate) async fn is_tenant_admin_active(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    principal_id: PrincipalId,
) -> Result<bool, KernelError> {
    let admin: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM core.principal_role_assignments a \
         JOIN core.roles r ON r.tenant_id=a.tenant_id AND r.id=a.role_id \
         WHERE a.tenant_id=$1 AND a.principal_id=$2 \
           AND a.scope_kind='tenant' AND a.organization_id IS NULL AND a.space_id IS NULL \
           AND r.scope_kind='tenant' AND r.organization_id IS NULL AND r.space_id IS NULL \
           AND r.name='tenant_admin')",
    )
    .bind(tenant_id.as_uuid())
    .bind(principal_id.as_uuid())
    .fetch_one(&mut *conn)
    .await?;
    Ok(admin)
}

fn stronger_member_role(current: Option<MemberRole>, next: MemberRole) -> MemberRole {
    match (current, next) {
        (Some(MemberRole::Owner), _) | (_, MemberRole::Owner) => MemberRole::Owner,
        (Some(MemberRole::Admin), _) | (_, MemberRole::Admin) => MemberRole::Admin,
        _ => MemberRole::Member,
    }
}

async fn load_organization_role(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    organization_id: OrganizationId,
    principal_id: PrincipalId,
) -> Result<Option<MemberRole>, KernelError> {
    let raw_roles: Vec<String> = sqlx::query_scalar(
        "SELECT member_role FROM core.organization_memberships \
         WHERE tenant_id=$1 AND organization_id=$2 AND principal_id=$3 AND status='active'",
    )
    .bind(tenant_id.as_uuid())
    .bind(organization_id.as_uuid())
    .bind(principal_id.as_uuid())
    .fetch_all(&mut *conn)
    .await?;
    let mut best: Option<MemberRole> = None;
    for raw in raw_roles {
        let role = parse_member_role(&raw).map_err(|_| KernelError::Crypto)?;
        best = Some(stronger_member_role(best, role));
    }
    Ok(best)
}

async fn is_space_active_member(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
    principal_id: PrincipalId,
) -> Result<bool, KernelError> {
    let member: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM core.space_memberships \
         WHERE tenant_id=$1 AND space_id=$2 AND principal_id=$3 AND status='active')",
    )
    .bind(tenant_id.as_uuid())
    .bind(space_id.as_uuid())
    .bind(principal_id.as_uuid())
    .fetch_one(&mut *conn)
    .await?;
    Ok(member)
}

async fn load_structural_capabilities(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    principal_id: PrincipalId,
    scope: &ResourceScope,
    space: Option<&SpaceContext>,
) -> Result<BTreeSet<CapabilityId>, KernelError> {
    let tenant_admin = is_tenant_admin_active(&mut *conn, tenant_id, principal_id).await?;
    let organization_role = match scope.organization_id() {
        Some(organization_id) => {
            load_organization_role(&mut *conn, tenant_id, organization_id, principal_id).await?
        }
        None => None,
    };
    let space_member = match scope.space_id() {
        Some(space_id) => {
            is_space_active_member(&mut *conn, tenant_id, space_id, principal_id).await?
        }
        None => false,
    };
    let scope_kind = match scope {
        ResourceScope::Tenant { .. } => StructuralScope::Tenant,
        ResourceScope::Organization { .. } => StructuralScope::Organization,
        ResourceScope::Space { .. } => {
            let space = space.ok_or(KernelError::Crypto)?;
            StructuralScope::Space {
                visibility: space.visibility,
            }
        }
    };
    let context = StructuralContext {
        scope: scope_kind,
        tenant_admin,
        organization_role,
        space_member,
    };
    Ok(structural_capabilities(&context))
}

async fn load_explicit_rbac_capabilities(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    principal_id: PrincipalId,
    scope: &ResourceScope,
) -> Result<BTreeSet<CapabilityId>, KernelError> {
    let scope_kind_text = match scope {
        ResourceScope::Tenant { .. } => "tenant",
        ResourceScope::Organization { .. } => "organization",
        ResourceScope::Space { .. } => "space",
    };
    let organization_id = scope.organization_id().map(|id| id.as_uuid());
    let space_id = scope.space_id().map(|id| id.as_uuid());
    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT p.capability_id \
         FROM core.principal_role_assignments a \
         JOIN core.roles r ON r.tenant_id=a.tenant_id AND r.id=a.role_id \
         JOIN core.role_permissions rp ON rp.tenant_id=a.tenant_id AND rp.role_id=a.role_id \
         JOIN core.permissions p ON p.tenant_id=rp.tenant_id AND p.id=rp.permission_id \
         WHERE a.tenant_id=$1 AND a.principal_id=$2 \
           AND ( \
             (a.scope_kind='tenant' AND a.organization_id IS NULL AND a.space_id IS NULL) \
             OR ($3::text <> 'tenant' AND a.scope_kind='organization' AND a.organization_id=$4::uuid) \
             OR ($3::text = 'space' AND a.scope_kind='space' AND a.organization_id=$4::uuid AND a.space_id=$5::uuid) \
           )",
    )
    .bind(tenant_id.as_uuid())
    .bind(principal_id.as_uuid())
    .bind(scope_kind_text)
    .bind(organization_id)
    .bind(space_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut capabilities = BTreeSet::new();
    for raw in rows {
        capabilities.insert(CapabilityId::parse(&raw).map_err(|_| KernelError::Crypto)?);
    }
    Ok(capabilities)
}

async fn direct_effective_capabilities_for(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    principal_id: PrincipalId,
    scope: &ResourceScope,
    space: Option<&SpaceContext>,
) -> Result<BTreeSet<CapabilityId>, KernelError> {
    let explicit =
        load_explicit_rbac_capabilities(&mut *conn, tenant_id, principal_id, scope).await?;
    let structural =
        load_structural_capabilities(&mut *conn, tenant_id, principal_id, scope, space).await?;
    Ok(direct_effective_capabilities(&explicit, &structural))
}

fn parse_policy_rule_row(row: &PgRow) -> Result<PolicyRule, KernelError> {
    let effect = parse_policy_effect(&row.try_get::<String, _>("effect")?)?;
    let principal_text: Option<String> = row.try_get("principal_text")?;
    let owner_kind: Option<String> = row.try_get("owner_kind")?;
    let rule_principal_id = match (principal_text, owner_kind) {
        (Some(text), Some(kind)) => Some(principal_id_from_parts(&kind, &text)?),
        (None, _) => None,
        (Some(_), None) => return Err(KernelError::Crypto),
    };
    let principal_kind_value: Option<String> = row.try_get("principal_kind")?;
    let rule_principal_kind = match principal_kind_value {
        Some(raw) => Some(principal_kind(&raw)?),
        None => None,
    };
    let capability_raw: String = row.try_get("capability_id")?;
    let rule_capability = CapabilityId::parse(&capability_raw).map_err(|_| KernelError::Crypto)?;
    Ok(PolicyRule {
        effect,
        principal_id: rule_principal_id,
        principal_kind: rule_principal_kind,
        capability_id: rule_capability,
    })
}

async fn load_space_policies(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
    capability_id: &CapabilityId,
    principal_id: PrincipalId,
    principal_kind_value: PrincipalKind,
) -> Result<Vec<PolicyRule>, KernelError> {
    let rows = sqlx::query(
        "SELECT p.effect, p.principal_id::text AS principal_text, p.principal_kind, \
                owner.kind AS owner_kind, p.capability_id \
         FROM core.space_policies p \
         LEFT JOIN core.principals owner \
           ON owner.tenant_id=p.tenant_id AND owner.id=p.principal_id \
         WHERE p.tenant_id=$1 AND p.space_id=$2 AND p.capability_id=$3 \
           AND (p.principal_id IS NULL OR p.principal_id=$4) \
           AND (p.principal_kind IS NULL OR p.principal_kind=$5)",
    )
    .bind(tenant_id.as_uuid())
    .bind(space_id.as_uuid())
    .bind(capability_id.as_str())
    .bind(principal_id.as_uuid())
    .bind(principal_kind_value.as_str())
    .fetch_all(&mut *conn)
    .await?;
    let mut rules = Vec::with_capacity(rows.len());
    for row in rows {
        rules.push(parse_policy_rule_row(&row)?);
    }
    Ok(rules)
}

async fn effective_risk_level(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    capability_id: &CapabilityId,
) -> Result<RiskLevel, KernelError> {
    let raw: Option<String> = sqlx::query_scalar(
        "SELECT risk_level FROM core.permissions WHERE tenant_id=$1 AND capability_id=$2",
    )
    .bind(tenant_id.as_uuid())
    .bind(capability_id.as_str())
    .fetch_optional(&mut *conn)
    .await?;
    match raw {
        Some(value) => parse_risk_level(&value),
        None => Ok(default_risk_level(capability_id.as_str()).unwrap_or(RiskLevel::Medium)),
    }
}

async fn load_delegation_evaluations(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    principal_id: PrincipalId,
    scope: &ResourceScope,
    space: Option<&SpaceContext>,
) -> Result<Vec<DelegationEvaluation>, KernelError> {
    let rows = sqlx::query(
        "SELECT g.id::text AS id_text, g.tenant_id::text AS tenant_text, \
                g.delegator_principal_id::text AS delegator_text, dp.kind AS delegator_kind, \
                g.delegate_principal_id::text AS delegate_text, cp.kind AS delegate_kind, \
                g.capabilities, g.max_depth, g.status, g.expires_at, g.created_at, g.revoked_at, \
                dp.status AS delegator_status \
         FROM core.delegation_grants g \
         JOIN core.principals dp ON dp.tenant_id=g.tenant_id AND dp.id=g.delegator_principal_id \
         JOIN core.principals cp ON cp.tenant_id=g.tenant_id AND cp.id=g.delegate_principal_id \
         WHERE g.tenant_id=$1 AND g.delegate_principal_id=$2 AND g.status='active' \
         ORDER BY g.id ASC",
    )
    .bind(tenant_id.as_uuid())
    .bind(principal_id.as_uuid())
    .fetch_all(&mut *conn)
    .await?;
    let mut evaluations = Vec::with_capacity(rows.len());
    for row in &rows {
        let grant: DelegationGrant = delegation_grant_from_row(row)?;
        let delegator_status_text: String = row.try_get("delegator_status")?;
        let delegator_status = parse_principal_status_kernel(&delegator_status_text)?;
        let delegator_capabilities = direct_effective_capabilities_for(
            &mut *conn,
            tenant_id,
            grant.delegator_principal_id,
            scope,
            space,
        )
        .await?;
        evaluations.push(DelegationEvaluation {
            delegator_status,
            delegator_capabilities,
            grant,
        });
    }
    Ok(evaluations)
}

pub(crate) async fn evaluate_pdp(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    principal: &PrincipalSnapshot,
    capability_id: &CapabilityId,
    scope: &ResourceScope,
    now: UtcTimestamp,
) -> Result<PdpEvaluation, KernelError> {
    let space_context = match scope {
        ResourceScope::Space { space_id, .. } => Some(
            load_space_context(&mut *conn, tenant_id, *space_id)
                .await?
                .ok_or(KernelError::Crypto)?,
        ),
        _ => None,
    };
    let direct_effective = direct_effective_capabilities_for(
        &mut *conn,
        tenant_id,
        principal.id,
        scope,
        space_context.as_ref(),
    )
    .await?;
    let mut policies = match scope.space_id() {
        Some(space_id) => {
            load_space_policies(
                &mut *conn,
                tenant_id,
                space_id,
                capability_id,
                principal.id,
                principal.kind,
            )
            .await?
        }
        None => Vec::new(),
    };
    let delegations = load_delegation_evaluations(
        &mut *conn,
        tenant_id,
        principal.id,
        scope,
        space_context.as_ref(),
    )
    .await?;
    let has_explicit_allow = policies.iter().any(|policy| {
        policy.effect == PolicyEffect::Allow
            && policy_matches_rule(policy, principal, capability_id)
    });
    let has_delegated = delegations.iter().any(|delegation| {
        attenuated_capabilities(
            &delegation.grant,
            &delegation.delegator_capabilities,
            delegation.delegator_status,
            now,
        )
        .contains(capability_id)
    });
    let otherwise_authorized =
        direct_effective.contains(capability_id) || has_delegated || has_explicit_allow;
    if let Some(space) = space_context.as_ref() {
        if matches!(scope, ResourceScope::Space { .. })
            && should_synthesize_high_risk_agent_rule(
                principal.kind,
                true,
                space.require_approval_for_high_risk,
                effective_risk_level(&mut *conn, tenant_id, capability_id).await?,
                otherwise_authorized,
            )
        {
            policies.push(synthesized_high_risk_agent_rule(
                principal.id,
                principal.kind,
                capability_id.clone(),
            ));
        }
    }
    let delegated_by_principal_id = first_delegator_providing(
        &delegations,
        &direct_effective,
        capability_id,
        principal.id,
        now,
    );
    let space_status = space_context.as_ref().map(|space| space.status);
    let request = jixia_contracts::AuthorizationRequest {
        principal_id: principal.id,
        principal_kind: principal.kind,
        principal_status: principal.status,
        space_status,
        capability_id,
        assigned_capabilities: &direct_effective,
        policies: &policies,
        delegations: &delegations,
        now,
    };
    let evaluated = jixia_contracts::enforce(&request);
    Ok(PdpEvaluation {
        decision: evaluated.decision,
        reason_code: evaluated.auditable_reason,
        delegated_by_principal_id,
    })
}

pub(crate) struct PepRequest<'a> {
    pub actor: &'a PrincipalSnapshot,
    pub capability_raw: &'static str,
    pub action: &'static str,
    pub resource_kind: &'static str,
    pub resource_id: Option<uuid::Uuid>,
    pub scope: ResourceScope,
}

pub(crate) async fn enforce_pep<'pool>(
    pools: &'pool DbPools,
    mut tx: PgTenantTx<'pool>,
    request: PepRequest<'_>,
) -> Result<(PgTenantTx<'pool>, PdpAuthorization), KernelError> {
    let tenant_id = tx.tenant_id();
    let now = now_from_db(tx.executor()).await?;
    let capability_id = builtin_capability(request.capability_raw)?;
    let evaluation = evaluate_pdp(
        tx.executor(),
        tenant_id,
        request.actor,
        &capability_id,
        &request.scope,
        now,
    )
    .await?;
    let context = PepEvaluationContext {
        actor_principal_id: request.actor.id,
        capability_id: &capability_id,
        action: request.action,
        resource_kind: request.resource_kind,
        resource_id: request.resource_id,
        scope: &request.scope,
    };
    resolve_pep_evaluation(pools, tx, &context, evaluation).await
}

pub(crate) struct PepEvaluationContext<'a> {
    pub actor_principal_id: PrincipalId,
    pub capability_id: &'a CapabilityId,
    pub action: &'static str,
    pub resource_kind: &'static str,
    pub resource_id: Option<uuid::Uuid>,
    pub scope: &'a ResourceScope,
}

fn denied_evaluation_error(evaluation: &PdpEvaluation) -> KernelError {
    match &evaluation.decision {
        Decision::Deny(DenyReason::SpaceDeleted) => KernelError::Request {
            code: ErrorCode::NotFound,
            detail: "resource not found",
        },
        _ => KernelError::Request {
            code: ErrorCode::Forbidden,
            detail: "forbidden",
        },
    }
}

pub(crate) async fn resolve_pep_evaluation<'pool>(
    pools: &'pool DbPools,
    tx: PgTenantTx<'pool>,
    context: &PepEvaluationContext<'_>,
    evaluation: PdpEvaluation,
) -> Result<(PgTenantTx<'pool>, PdpAuthorization), KernelError> {
    match &evaluation.decision {
        Decision::Allow => Ok((
            tx,
            PdpAuthorization {
                delegated_by_principal_id: evaluation.delegated_by_principal_id,
            },
        )),
        Decision::Deny(_) => {
            let tenant_id = tx.tenant_id();
            tx.rollback().await?;
            write_governance_deny(
                pools,
                GovernanceDenyRequest {
                    tenant_id,
                    actor_principal_id: Some(context.actor_principal_id),
                    action: context.action,
                    resource_kind: context.resource_kind,
                    resource_id: context.resource_id,
                    reason_code: evaluation.reason_code,
                    delegated_by_principal_id: evaluation.delegated_by_principal_id,
                },
            )
            .await?;
            Err(denied_evaluation_error(&evaluation))
        }
        Decision::RequireApproval => {
            let tenant_id = tx.tenant_id();
            tx.rollback().await?;
            let approval_request_id = write_require_approval(
                pools,
                tenant_id,
                NewApprovalAudit {
                    action: context.action,
                    resource_kind: context.resource_kind,
                    resource_id: context.resource_id,
                    capability_id: context.capability_id.as_str(),
                    requester_principal_id: context.actor_principal_id,
                    delegated_by_principal_id: evaluation.delegated_by_principal_id,
                    space_id: context.scope.space_id(),
                },
            )
            .await?;
            Err(KernelError::ApprovalRequired {
                approval_request_id,
            })
        }
    }
}

pub(crate) async fn evaluate_tenant_capability(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    actor: &PrincipalSnapshot,
    capability_raw: &'static str,
    now: UtcTimestamp,
) -> Result<PdpEvaluation, KernelError> {
    let capability = builtin_capability(capability_raw)?;
    let scope = ResourceScope::Tenant { tenant_id };
    evaluate_pdp(conn, tenant_id, actor, &capability, &scope, now).await
}

pub(crate) fn authz_check_caller_scope(
    target_scope: &ResourceScope,
    target_space_deleted: bool,
) -> ResourceScope {
    if target_space_deleted {
        match target_scope {
            ResourceScope::Space {
                tenant_id,
                organization_id,
                ..
            } => ResourceScope::Organization {
                tenant_id: *tenant_id,
                organization_id: *organization_id,
            },
            other => other.clone(),
        }
    } else {
        target_scope.clone()
    }
}

pub(crate) async fn authorize_authz_check_caller(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    actor: &PrincipalSnapshot,
    target_scope: &ResourceScope,
    target_space_deleted: bool,
    now: UtcTimestamp,
) -> Result<PdpEvaluation, KernelError> {
    let capability = builtin_capability(jixia_domain_authz::catalog::AUTHZ_DECISION_CHECK)?;
    let caller_scope = authz_check_caller_scope(target_scope, target_space_deleted);
    evaluate_pdp(conn, tenant_id, actor, &capability, &caller_scope, now).await
}

pub(crate) fn scope_audit_target(scope: &ResourceScope) -> (&'static str, Option<uuid::Uuid>) {
    match scope {
        ResourceScope::Tenant { tenant_id } => ("tenant", Some(tenant_id.as_uuid())),
        ResourceScope::Organization {
            organization_id, ..
        } => ("organization", Some(organization_id.as_uuid())),
        ResourceScope::Space { space_id, .. } => ("space", Some(space_id.as_uuid())),
    }
}

pub(crate) struct GovernanceDenyRequest<'a> {
    pub tenant_id: TenantId,
    pub actor_principal_id: Option<PrincipalId>,
    pub action: &'a str,
    pub resource_kind: &'a str,
    pub resource_id: Option<uuid::Uuid>,
    pub reason_code: &'a str,
    pub delegated_by_principal_id: Option<PrincipalId>,
}

pub(crate) async fn write_governance_deny(
    pools: &DbPools,
    request: GovernanceDenyRequest<'_>,
) -> Result<(), KernelError> {
    pools
        .governance_audit_sink()
        .persist_governance_deny(
            request.tenant_id,
            request.actor_principal_id,
            crate::audit::GovernanceDenyAudit {
                action: request.action,
                resource_kind: request.resource_kind,
                resource_id: request.resource_id,
                reason_code: request.reason_code,
                delegated_by_principal_id: request.delegated_by_principal_id,
            },
            UuidString::new_v7(),
        )
        .await?;
    Ok(())
}

pub(crate) struct NewApprovalAudit<'a> {
    pub action: &'a str,
    pub resource_kind: &'a str,
    pub resource_id: Option<uuid::Uuid>,
    pub capability_id: &'a str,
    pub requester_principal_id: PrincipalId,
    pub delegated_by_principal_id: Option<PrincipalId>,
    pub space_id: Option<SpaceId>,
}

pub(crate) async fn write_require_approval(
    pools: &DbPools,
    tenant_id: TenantId,
    audit: NewApprovalAudit<'_>,
) -> Result<ApprovalRequestId, KernelError> {
    let correlation_id = UuidString::new_v7();
    pools
        .governance_audit_sink()
        .persist_require_approval(
            tenant_id,
            RequireApprovalAudit {
                action: audit.action,
                resource_kind: audit.resource_kind,
                resource_id: audit.resource_id,
                capability_id: audit.capability_id,
                reason_code: jixia_domain_audit::REASON_REQUIRE_APPROVAL,
                requester_principal_id: audit.requester_principal_id,
                delegated_by_principal_id: audit.delegated_by_principal_id,
                space_id: audit.space_id,
                correlation_id,
            },
        )
        .await
}

pub(crate) async fn now_from_db(conn: &mut PgConnection) -> Result<UtcTimestamp, KernelError> {
    let now: SqlTimestamp = sqlx::query_scalar("SELECT now()")
        .fetch_one(&mut *conn)
        .await?;
    Ok(UtcTimestamp::from_jiff(now.to_jiff()))
}

struct BatchDelegation {
    grant: DelegationGrant,
    delegator_status: PrincipalStatus,
}

#[derive(Debug, Clone)]
struct ExplicitAssignment {
    scope_kind: ScopeKind,
    organization_id: Option<OrganizationId>,
    space_id: Option<SpaceId>,
    capability_id: CapabilityId,
}

#[derive(Debug, Default)]
struct SubjectPrefetch {
    tenant_admin: bool,
    organization_roles: BTreeMap<OrganizationId, MemberRole>,
    explicit_assignments: Vec<ExplicitAssignment>,
}

pub(crate) struct BatchPdpEvaluator {
    tenant_id: TenantId,
    actor: PrincipalSnapshot,
    capability_id: CapabilityId,
    capability_risk: RiskLevel,
    now: UtcTimestamp,
    grants: Vec<BatchDelegation>,
    subject_ids: Vec<uuid::Uuid>,
    subjects: BTreeMap<PrincipalId, SubjectPrefetch>,
    chunk_spaces: HashMap<SpaceId, SpaceContext>,
    chunk_policies: HashMap<SpaceId, Vec<PolicyRule>>,
    chunk_space_members: BTreeSet<(PrincipalId, SpaceId)>,
}

fn tenant_assignment_matches(assignment: &ExplicitAssignment) -> bool {
    assignment.scope_kind == ScopeKind::Tenant
        && assignment.organization_id.is_none()
        && assignment.space_id.is_none()
}

fn assignment_matches_scope(assignment: &ExplicitAssignment, scope: &ResourceScope) -> bool {
    match scope {
        ResourceScope::Tenant { .. } => tenant_assignment_matches(assignment),
        ResourceScope::Organization {
            organization_id, ..
        } => {
            tenant_assignment_matches(assignment)
                || (assignment.scope_kind == ScopeKind::Organization
                    && assignment.organization_id == Some(*organization_id))
        }
        ResourceScope::Space {
            organization_id,
            space_id,
            ..
        } => {
            tenant_assignment_matches(assignment)
                || (assignment.scope_kind == ScopeKind::Organization
                    && assignment.organization_id == Some(*organization_id))
                || (assignment.scope_kind == ScopeKind::Space
                    && assignment.organization_id == Some(*organization_id)
                    && assignment.space_id == Some(*space_id))
        }
    }
}

impl BatchPdpEvaluator {
    pub(crate) async fn new(
        conn: &mut PgConnection,
        tenant_id: TenantId,
        actor: &PrincipalSnapshot,
        capability_raw: &'static str,
        now: UtcTimestamp,
    ) -> Result<Self, KernelError> {
        let capability_id = builtin_capability(capability_raw)?;
        let capability_risk = effective_risk_level(&mut *conn, tenant_id, &capability_id).await?;
        let grant_rows = sqlx::query(
            "SELECT g.id::text AS id_text, g.tenant_id::text AS tenant_text, \
                    g.delegator_principal_id::text AS delegator_text, dp.kind AS delegator_kind, \
                    g.delegate_principal_id::text AS delegate_text, cp.kind AS delegate_kind, \
                    g.capabilities, g.max_depth, g.status, g.expires_at, g.created_at, g.revoked_at, \
                    dp.status AS delegator_status \
             FROM core.delegation_grants g \
             JOIN core.principals dp ON dp.tenant_id=g.tenant_id AND dp.id=g.delegator_principal_id \
             JOIN core.principals cp ON cp.tenant_id=g.tenant_id AND cp.id=g.delegate_principal_id \
             WHERE g.tenant_id=$1::core.jixia_uuidv7 AND g.delegate_principal_id=$2 \
               AND g.status='active' AND g.expires_at > $3 \
             ORDER BY g.id ASC",
        )
        .bind(tenant_id.as_uuid())
        .bind(actor.id.as_uuid())
        .bind(SqlTimestamp::from(now.as_jiff()))
        .fetch_all(&mut *conn)
        .await?;
        let mut grants = Vec::with_capacity(grant_rows.len());
        for row in &grant_rows {
            let grant = delegation_grant_from_row(row)?;
            let delegator_status_text: String = row.try_get("delegator_status")?;
            let delegator_status = parse_principal_status_kernel(&delegator_status_text)?;
            grants.push(BatchDelegation {
                grant,
                delegator_status,
            });
        }
        let mut subject_set: BTreeSet<PrincipalId> = BTreeSet::new();
        subject_set.insert(actor.id);
        for delegation in &grants {
            subject_set.insert(delegation.grant.delegator_principal_id);
        }
        let subject_principals: Vec<PrincipalId> = subject_set.into_iter().collect();
        let subject_ids: Vec<uuid::Uuid> = subject_principals
            .iter()
            .map(PrincipalId::as_uuid)
            .collect();
        let mut subjects: BTreeMap<PrincipalId, SubjectPrefetch> = BTreeMap::new();
        for principal_id in &subject_principals {
            subjects.insert(*principal_id, SubjectPrefetch::default());
        }

        let admin_rows = sqlx::query(
            "SELECT a.principal_id::text AS principal_text, p.kind AS principal_kind \
             FROM core.principal_role_assignments a \
             JOIN core.principals p ON p.tenant_id=a.tenant_id AND p.id=a.principal_id \
             JOIN core.roles r ON r.tenant_id=a.tenant_id AND r.id=a.role_id \
             WHERE a.tenant_id=$1::core.jixia_uuidv7 AND a.principal_id = ANY($2::uuid[]) \
               AND a.scope_kind='tenant' AND a.organization_id IS NULL AND a.space_id IS NULL \
               AND r.scope_kind='tenant' AND r.organization_id IS NULL AND r.space_id IS NULL \
               AND r.name='tenant_admin'",
        )
        .bind(tenant_id.as_uuid())
        .bind(&subject_ids)
        .fetch_all(&mut *conn)
        .await?;
        for row in &admin_rows {
            let principal_text: String = row.try_get("principal_text")?;
            let principal_kind_text: String = row.try_get("principal_kind")?;
            let principal_id = principal_id_from_parts(&principal_kind_text, &principal_text)?;
            if let Some(subject) = subjects.get_mut(&principal_id) {
                subject.tenant_admin = true;
            }
        }

        let membership_rows = sqlx::query(
            "SELECT m.principal_id::text AS principal_text, p.kind AS principal_kind, \
                    m.organization_id::text AS organization_text, m.member_role \
             FROM core.organization_memberships m \
             JOIN core.principals p ON p.tenant_id=m.tenant_id AND p.id=m.principal_id \
             WHERE m.tenant_id=$1::core.jixia_uuidv7 AND m.principal_id = ANY($2::uuid[]) \
               AND m.status='active'",
        )
        .bind(tenant_id.as_uuid())
        .bind(&subject_ids)
        .fetch_all(&mut *conn)
        .await?;
        for row in &membership_rows {
            let principal_text: String = row.try_get("principal_text")?;
            let principal_kind_text: String = row.try_get("principal_kind")?;
            let principal_id = principal_id_from_parts(&principal_kind_text, &principal_text)?;
            let organization_text: String = row.try_get("organization_text")?;
            let organization_id = OrganizationId::parse(&format!("org_{organization_text}"))
                .map_err(|_| KernelError::Crypto)?;
            let member_role_text: String = row.try_get("member_role")?;
            let member_role =
                parse_member_role(&member_role_text).map_err(|_| KernelError::Crypto)?;
            if let Some(subject) = subjects.get_mut(&principal_id) {
                let current = subject.organization_roles.get(&organization_id).copied();
                subject
                    .organization_roles
                    .insert(organization_id, stronger_member_role(current, member_role));
            }
        }

        let assignment_rows = sqlx::query(
            "SELECT a.principal_id::text AS principal_text, p.kind AS principal_kind, \
                    a.scope_kind, a.organization_id::text AS organization_text, \
                    a.space_id::text AS space_text, perm.capability_id \
             FROM core.principal_role_assignments a \
             JOIN core.principals p ON p.tenant_id=a.tenant_id AND p.id=a.principal_id \
             JOIN core.roles r ON r.tenant_id=a.tenant_id AND r.id=a.role_id \
             JOIN core.role_permissions rp ON rp.tenant_id=r.tenant_id AND rp.role_id=r.id \
             JOIN core.permissions perm ON perm.tenant_id=rp.tenant_id AND perm.id=rp.permission_id \
             WHERE a.tenant_id=$1::core.jixia_uuidv7 AND a.principal_id = ANY($2::uuid[])",
        )
        .bind(tenant_id.as_uuid())
        .bind(&subject_ids)
        .fetch_all(&mut *conn)
        .await?;
        for row in &assignment_rows {
            let principal_text: String = row.try_get("principal_text")?;
            let principal_kind_text: String = row.try_get("principal_kind")?;
            let principal_id = principal_id_from_parts(&principal_kind_text, &principal_text)?;
            let scope_kind_text: String = row.try_get("scope_kind")?;
            let scope_kind = parse_scope_kind(&scope_kind_text)?;
            let organization_text: Option<String> = row.try_get("organization_text")?;
            let organization_id = match organization_text {
                Some(text) => Some(
                    OrganizationId::parse(&format!("org_{text}"))
                        .map_err(|_| KernelError::Crypto)?,
                ),
                None => None,
            };
            let space_text: Option<String> = row.try_get("space_text")?;
            let space_id = match space_text {
                Some(text) => {
                    Some(SpaceId::parse(&format!("spc_{text}")).map_err(|_| KernelError::Crypto)?)
                }
                None => None,
            };
            let capability_text: String = row.try_get("capability_id")?;
            let capability_id =
                CapabilityId::parse(&capability_text).map_err(|_| KernelError::Crypto)?;
            if let Some(subject) = subjects.get_mut(&principal_id) {
                subject.explicit_assignments.push(ExplicitAssignment {
                    scope_kind,
                    organization_id,
                    space_id,
                    capability_id,
                });
            }
        }

        Ok(Self {
            tenant_id,
            actor: actor.clone(),
            capability_id,
            capability_risk,
            now,
            grants,
            subject_ids,
            subjects,
            chunk_spaces: HashMap::new(),
            chunk_policies: HashMap::new(),
            chunk_space_members: BTreeSet::new(),
        })
    }

    pub(crate) async fn load_chunk(
        &mut self,
        conn: &mut PgConnection,
        space_ids: &[SpaceId],
        preloaded_spaces: Option<&HashMap<SpaceId, SpaceContext>>,
    ) -> Result<(), KernelError> {
        self.chunk_spaces.clear();
        self.chunk_policies.clear();
        self.chunk_space_members.clear();
        let unique_spaces: BTreeSet<SpaceId> = space_ids.iter().copied().collect();
        if unique_spaces.is_empty() {
            return Ok(());
        }
        let unique_uuids: Vec<uuid::Uuid> = unique_spaces.iter().map(SpaceId::as_uuid).collect();
        let all_preloaded = preloaded_spaces
            .map(|preloaded| unique_spaces.iter().all(|id| preloaded.contains_key(id)))
            .unwrap_or(false);
        if all_preloaded {
            if let Some(preloaded) = preloaded_spaces {
                for space_id in &unique_spaces {
                    if let Some(context) = preloaded.get(space_id) {
                        self.chunk_spaces.insert(*space_id, context.clone());
                    }
                }
            }
        } else {
            let space_rows = sqlx::query(
                "SELECT s.id::text AS id_text, s.organization_id::text AS organization_text, \
                        s.visibility, s.status, \
                        coalesce(c.require_approval_for_high_risk, FALSE) AS require_approval_for_high_risk \
                 FROM core.spaces s \
                 LEFT JOIN core.space_configurations c \
                   ON c.tenant_id=s.tenant_id AND c.space_id=s.id \
                 WHERE s.tenant_id=$1::core.jixia_uuidv7 AND s.id = ANY($2::uuid[])",
            )
            .bind(self.tenant_id.as_uuid())
            .bind(&unique_uuids)
            .fetch_all(&mut *conn)
            .await?;
            for row in &space_rows {
                let id_text: String = row.try_get("id_text")?;
                let space_id =
                    SpaceId::parse(&format!("spc_{id_text}")).map_err(|_| KernelError::Crypto)?;
                let organization_text: String = row.try_get("organization_text")?;
                let organization_id = OrganizationId::parse(&format!("org_{organization_text}"))
                    .map_err(|_| KernelError::Crypto)?;
                let visibility = parse_visibility(&row.try_get::<String, _>("visibility")?)
                    .map_err(|_| KernelError::Crypto)?;
                let status = parse_space_status_kernel(&row.try_get::<String, _>("status")?)?;
                self.chunk_spaces.insert(
                    space_id,
                    SpaceContext {
                        organization_id,
                        visibility,
                        status,
                        require_approval_for_high_risk: row
                            .try_get("require_approval_for_high_risk")?,
                    },
                );
            }
        }

        let member_rows = sqlx::query(
            "SELECT sm.space_id::text AS space_text, sm.principal_id::text AS principal_text, \
                    p.kind AS principal_kind \
             FROM core.space_memberships sm \
             JOIN core.principals p ON p.tenant_id=sm.tenant_id AND p.id=sm.principal_id \
             WHERE sm.tenant_id=$1::core.jixia_uuidv7 AND sm.space_id = ANY($2::uuid[]) \
               AND sm.principal_id = ANY($3::uuid[]) AND sm.status='active'",
        )
        .bind(self.tenant_id.as_uuid())
        .bind(&unique_uuids)
        .bind(&self.subject_ids)
        .fetch_all(&mut *conn)
        .await?;
        for row in &member_rows {
            let space_text: String = row.try_get("space_text")?;
            let space_id =
                SpaceId::parse(&format!("spc_{space_text}")).map_err(|_| KernelError::Crypto)?;
            let principal_text: String = row.try_get("principal_text")?;
            let principal_kind_text: String = row.try_get("principal_kind")?;
            let principal_id = principal_id_from_parts(&principal_kind_text, &principal_text)?;
            self.chunk_space_members.insert((principal_id, space_id));
        }

        let policy_rows = sqlx::query(
            "SELECT p.space_id::text AS space_text, p.effect, \
                    p.principal_id::text AS principal_text, p.principal_kind, \
                    owner.kind AS owner_kind, p.capability_id \
             FROM core.space_policies p \
             LEFT JOIN core.principals owner \
               ON owner.tenant_id=p.tenant_id AND owner.id=p.principal_id \
             WHERE p.tenant_id=$1::core.jixia_uuidv7 AND p.space_id = ANY($2::uuid[]) \
               AND p.capability_id=$3 \
               AND (p.principal_id IS NULL OR p.principal_id=$4) \
               AND (p.principal_kind IS NULL OR p.principal_kind=$5)",
        )
        .bind(self.tenant_id.as_uuid())
        .bind(&unique_uuids)
        .bind(self.capability_id.as_str())
        .bind(self.actor.id.as_uuid())
        .bind(self.actor.kind.as_str())
        .fetch_all(&mut *conn)
        .await?;
        for row in &policy_rows {
            let space_text: String = row.try_get("space_text")?;
            let space_id =
                SpaceId::parse(&format!("spc_{space_text}")).map_err(|_| KernelError::Crypto)?;
            let rule = parse_policy_rule_row(row)?;
            self.chunk_policies.entry(space_id).or_default().push(rule);
        }
        Ok(())
    }

    fn explicit_capabilities(
        &self,
        subject: &SubjectPrefetch,
        scope: &ResourceScope,
    ) -> BTreeSet<CapabilityId> {
        let mut capabilities = BTreeSet::new();
        for assignment in &subject.explicit_assignments {
            if assignment_matches_scope(assignment, scope) {
                capabilities.insert(assignment.capability_id.clone());
            }
        }
        capabilities
    }

    fn subject_direct_capabilities(
        &self,
        subject_id: PrincipalId,
        scope: &ResourceScope,
        space_context: Option<&SpaceContext>,
    ) -> Result<BTreeSet<CapabilityId>, KernelError> {
        let subject = self.subjects.get(&subject_id).ok_or(KernelError::Crypto)?;
        let explicit = self.explicit_capabilities(subject, scope);
        let organization_role = match scope.organization_id() {
            Some(organization_id) => subject.organization_roles.get(&organization_id).copied(),
            None => None,
        };
        let space_member = match scope.space_id() {
            Some(space_id) => self.chunk_space_members.contains(&(subject_id, space_id)),
            None => false,
        };
        let structural_scope = match scope {
            ResourceScope::Tenant { .. } => StructuralScope::Tenant,
            ResourceScope::Organization { .. } => StructuralScope::Organization,
            ResourceScope::Space { .. } => StructuralScope::Space {
                visibility: space_context.ok_or(KernelError::Crypto)?.visibility,
            },
        };
        let structural = structural_capabilities(&StructuralContext {
            scope: structural_scope,
            tenant_admin: subject.tenant_admin,
            organization_role,
            space_member,
        });
        Ok(direct_effective_capabilities(&explicit, &structural))
    }

    pub(crate) fn evaluate_scope(
        &self,
        scope: &ResourceScope,
    ) -> Result<PdpEvaluation, KernelError> {
        let space_context = match scope {
            ResourceScope::Space {
                organization_id,
                space_id,
                ..
            } => {
                let context = self.chunk_spaces.get(space_id).ok_or(KernelError::Crypto)?;
                if context.organization_id != *organization_id {
                    return Err(KernelError::Crypto);
                }
                Some(context)
            }
            _ => None,
        };
        let actor_direct = self.subject_direct_capabilities(self.actor.id, scope, space_context)?;
        let mut policies = match scope.space_id() {
            Some(space_id) => self
                .chunk_policies
                .get(&space_id)
                .cloned()
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let mut delegations = Vec::with_capacity(self.grants.len());
        for delegation in &self.grants {
            let delegator_capabilities = self.subject_direct_capabilities(
                delegation.grant.delegator_principal_id,
                scope,
                space_context,
            )?;
            delegations.push(DelegationEvaluation {
                delegator_status: delegation.delegator_status,
                delegator_capabilities,
                grant: delegation.grant.clone(),
            });
        }
        let has_explicit_allow = policies.iter().any(|policy| {
            policy.effect == PolicyEffect::Allow
                && policy_matches_rule(policy, &self.actor, &self.capability_id)
        });
        let has_delegated = delegations.iter().any(|delegation| {
            attenuated_capabilities(
                &delegation.grant,
                &delegation.delegator_capabilities,
                delegation.delegator_status,
                self.now,
            )
            .contains(&self.capability_id)
        });
        let otherwise_authorized =
            actor_direct.contains(&self.capability_id) || has_delegated || has_explicit_allow;
        if let Some(space) = space_context {
            if matches!(scope, ResourceScope::Space { .. })
                && should_synthesize_high_risk_agent_rule(
                    self.actor.kind,
                    true,
                    space.require_approval_for_high_risk,
                    self.capability_risk,
                    otherwise_authorized,
                )
            {
                policies.push(synthesized_high_risk_agent_rule(
                    self.actor.id,
                    self.actor.kind,
                    self.capability_id.clone(),
                ));
            }
        }
        let delegated_by_principal_id = first_delegator_providing(
            &delegations,
            &actor_direct,
            &self.capability_id,
            self.actor.id,
            self.now,
        );
        let space_status = space_context.map(|space| space.status);
        let request = AuthorizationRequest {
            principal_id: self.actor.id,
            principal_kind: self.actor.kind,
            principal_status: self.actor.status,
            space_status,
            capability_id: &self.capability_id,
            assigned_capabilities: &actor_direct,
            policies: &policies,
            delegations: &delegations,
            now: self.now,
        };
        let evaluated = jixia_contracts::enforce(&request);
        Ok(PdpEvaluation {
            decision: evaluated.decision,
            reason_code: evaluated.auditable_reason,
            delegated_by_principal_id,
        })
    }

    pub(crate) fn has_explicit_deny(&self, scope: &ResourceScope) -> Result<bool, KernelError> {
        match scope {
            ResourceScope::Space {
                organization_id,
                space_id,
                ..
            } => {
                let context = self.chunk_spaces.get(space_id).ok_or(KernelError::Crypto)?;
                if context.organization_id != *organization_id {
                    return Err(KernelError::Crypto);
                }
                if context.status == SpaceStatus::Deleted {
                    return Ok(true);
                }
                let policies = self
                    .chunk_policies
                    .get(space_id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                Ok(policies.iter().any(|policy| {
                    policy.effect == PolicyEffect::Deny
                        && policy_matches_rule(policy, &self.actor, &self.capability_id)
                }))
            }
            _ => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn denied(reason: DenyReason) -> PdpEvaluation {
        PdpEvaluation {
            decision: Decision::Deny(reason),
            reason_code: "authz.deny",
            delegated_by_principal_id: None,
        }
    }

    #[test]
    fn space_deleted_denial_maps_to_not_found() {
        let error = denied_evaluation_error(&denied(DenyReason::SpaceDeleted));
        match error {
            KernelError::Request { code, detail } => {
                assert_eq!(code, ErrorCode::NotFound);
                assert_eq!(detail, "resource not found");
            }
            other => panic!("unexpected kernel error: {other:?}"),
        }
    }

    #[test]
    fn other_denials_map_to_forbidden() {
        for reason in [
            DenyReason::PrincipalNotActive,
            DenyReason::ExplicitDeny,
            DenyReason::CapabilityNotGranted,
        ] {
            let error = denied_evaluation_error(&denied(reason));
            match error {
                KernelError::Request { code, detail } => {
                    assert_eq!(code, ErrorCode::Forbidden);
                    assert_eq!(detail, "forbidden");
                }
                other => panic!("unexpected kernel error: {other:?}"),
            }
        }
    }
}
