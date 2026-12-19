use crate::audit::RequireApprovalAudit;
use crate::records::{
    delegation_grant_from_row, parse_policy_effect, parse_principal_status_kernel,
    parse_risk_level, parse_space_status_kernel, principal_id_from_parts, principal_kind,
};
use crate::{DbPools, KernelError};
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{
    ApprovalRequestId, CapabilityId, Decision, DelegationEvaluation, DelegationGrant,
    OrganizationId, PolicyRule, Principal, PrincipalId, PrincipalKind, PrincipalStatus,
    ResourceScope, RiskLevel, SpaceId, SpaceStatus, TenantId, UtcTimestamp, UuidString, Visibility,
};
use jixia_domain_authz::{
    default_risk_level, direct_effective_capabilities, first_delegator_providing,
    should_synthesize_high_risk_agent_rule, structural_capabilities,
    synthesized_high_risk_agent_rule, StructuralContext, StructuralScope,
};
use jixia_domain_space::parse_visibility;
use sqlx::{PgConnection, Row};
use std::collections::BTreeSet;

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

pub(crate) fn builtin_capability(raw: &str) -> Result<CapabilityId, KernelError> {
    CapabilityId::parse(raw).map_err(KernelError::from)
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

async fn load_organization_role(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    organization_id: OrganizationId,
    principal_id: PrincipalId,
) -> Result<Option<jixia_contracts::MemberRole>, KernelError> {
    let raw_roles: Vec<String> = sqlx::query_scalar(
        "SELECT member_role FROM core.organization_memberships \
         WHERE tenant_id=$1 AND organization_id=$2 AND principal_id=$3 AND status='active'",
    )
    .bind(tenant_id.as_uuid())
    .bind(organization_id.as_uuid())
    .bind(principal_id.as_uuid())
    .fetch_all(&mut *conn)
    .await?;
    let mut best: Option<jixia_contracts::MemberRole> = None;
    for raw in raw_roles {
        let role = match raw.as_str() {
            "owner" => jixia_contracts::MemberRole::Owner,
            "admin" => jixia_contracts::MemberRole::Admin,
            "member" => jixia_contracts::MemberRole::Member,
            _ => return Err(KernelError::Crypto),
        };
        best = Some(match (best, role) {
            (Some(jixia_contracts::MemberRole::Owner), _)
            | (_, jixia_contracts::MemberRole::Owner) => jixia_contracts::MemberRole::Owner,
            (Some(jixia_contracts::MemberRole::Admin), _)
            | (_, jixia_contracts::MemberRole::Admin) => jixia_contracts::MemberRole::Admin,
            _ => jixia_contracts::MemberRole::Member,
        });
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
        let rule_capability =
            CapabilityId::parse(&capability_raw).map_err(|_| KernelError::Crypto)?;
        rules.push(PolicyRule {
            effect,
            principal_id: rule_principal_id,
            principal_kind: rule_principal_kind,
            capability_id: rule_capability,
        });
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
    if let Some(space) = space_context.as_ref() {
        if matches!(scope, ResourceScope::Space { .. })
            && should_synthesize_high_risk_agent_rule(
                principal.kind,
                true,
                space.require_approval_for_high_risk,
                effective_risk_level(&mut *conn, tenant_id, capability_id).await?,
            )
        {
            policies.push(synthesized_high_risk_agent_rule(
                principal.id,
                principal.kind,
                capability_id.clone(),
            ));
        }
    }
    let delegations = load_delegation_evaluations(
        &mut *conn,
        tenant_id,
        principal.id,
        scope,
        space_context.as_ref(),
    )
    .await?;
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

pub(crate) struct ScopeManagerDecision {
    pub allowed: bool,
    pub reason_code: &'static str,
    pub delegated_by_principal_id: Option<PrincipalId>,
}

async fn evaluate_capability_decision(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    actor: &PrincipalSnapshot,
    capability_id: &CapabilityId,
    scope: &ResourceScope,
    now: UtcTimestamp,
) -> Result<ScopeManagerDecision, KernelError> {
    let evaluation = evaluate_pdp(&mut *conn, tenant_id, actor, capability_id, scope, now).await?;
    Ok(ScopeManagerDecision {
        allowed: matches!(evaluation.decision, Decision::Allow),
        reason_code: evaluation.reason_code,
        delegated_by_principal_id: evaluation.delegated_by_principal_id,
    })
}

pub(crate) async fn is_tenant_delegation_manager(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    actor: &PrincipalSnapshot,
    now: UtcTimestamp,
) -> Result<ScopeManagerDecision, KernelError> {
    let capability = builtin_capability(jixia_domain_authz::catalog::DELEGATION_GRANT_MANAGE)?;
    let scope = ResourceScope::Tenant { tenant_id };
    evaluate_capability_decision(&mut *conn, tenant_id, actor, &capability, &scope, now).await
}

pub(crate) async fn authorize_authz_check_caller(
    conn: &mut PgConnection,
    tenant_id: TenantId,
    actor: &PrincipalSnapshot,
    target_scope: &ResourceScope,
    target_space_deleted: bool,
    now: UtcTimestamp,
) -> Result<ScopeManagerDecision, KernelError> {
    let capability = builtin_capability(jixia_domain_authz::catalog::AUTHZ_DECISION_CHECK)?;
    let caller_scope = if target_space_deleted {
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
    };
    evaluate_capability_decision(
        &mut *conn,
        tenant_id,
        actor,
        &capability,
        &caller_scope,
        now,
    )
    .await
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
