use crate::KernelError;
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{
    CapabilityId, DelegationGrant, DelegationGrantId, DelegationGrantStatus, OrganizationId,
    PolicyEffect, PrincipalId, PrincipalKind, Resource, ResourceId, ResourceKind, ResourceStatus,
    RiskLevel, ScopeKind, SpaceId, SpaceStatus, TenantId, UtcTimestamp,
};
use jixia_domain_identity::{parse_principal_kind, parse_principal_status};
use jixia_domain_space::parse_space_status;
use sqlx::{postgres::PgRow, Row};

pub(crate) fn principal_id_from_parts(
    kind_text: &str,
    uuid_text: &str,
) -> Result<PrincipalId, KernelError> {
    let kind = parse_principal_kind(kind_text).map_err(|_| KernelError::Crypto)?;
    PrincipalId::parse(&format!("{}{uuid_text}", kind.prefix())).map_err(|_| KernelError::Crypto)
}

pub(crate) fn parse_delegation_status(raw: &str) -> Result<DelegationGrantStatus, KernelError> {
    match raw {
        "active" => Ok(DelegationGrantStatus::Active),
        "expired" => Ok(DelegationGrantStatus::Expired),
        "revoked" => Ok(DelegationGrantStatus::Revoked),
        _ => Err(KernelError::Crypto),
    }
}

pub(crate) fn parse_resource_status(raw: &str) -> Result<ResourceStatus, KernelError> {
    match raw {
        "active" => Ok(ResourceStatus::Active),
        "archived" => Ok(ResourceStatus::Archived),
        "deleted" => Ok(ResourceStatus::Deleted),
        _ => Err(KernelError::Crypto),
    }
}

pub(crate) fn parse_scope_kind(raw: &str) -> Result<ScopeKind, KernelError> {
    match raw {
        "tenant" => Ok(ScopeKind::Tenant),
        "organization" => Ok(ScopeKind::Organization),
        "space" => Ok(ScopeKind::Space),
        _ => Err(KernelError::Crypto),
    }
}

pub(crate) fn parse_policy_effect(raw: &str) -> Result<PolicyEffect, KernelError> {
    match raw {
        "allow" => Ok(PolicyEffect::Allow),
        "deny" => Ok(PolicyEffect::Deny),
        "require_approval" => Ok(PolicyEffect::RequireApproval),
        _ => Err(KernelError::Crypto),
    }
}

pub(crate) fn parse_risk_level(raw: &str) -> Result<RiskLevel, KernelError> {
    match raw {
        "low" => Ok(RiskLevel::Low),
        "medium" => Ok(RiskLevel::Medium),
        "high" => Ok(RiskLevel::High),
        "critical" => Ok(RiskLevel::Critical),
        _ => Err(KernelError::Crypto),
    }
}

pub(crate) fn parse_principal_status_kernel(
    raw: &str,
) -> Result<jixia_contracts::PrincipalStatus, KernelError> {
    parse_principal_status(raw).map_err(|_| KernelError::Crypto)
}

pub(crate) fn parse_space_status_kernel(raw: &str) -> Result<SpaceStatus, KernelError> {
    parse_space_status(raw).map_err(|_| KernelError::Crypto)
}

pub(crate) fn delegation_grant_from_row(row: &PgRow) -> Result<DelegationGrant, KernelError> {
    let delegator_kind: String = row.try_get("delegator_kind")?;
    let delegate_kind: String = row.try_get("delegate_kind")?;
    delegation_grant_from_row_with_kinds(row, &delegator_kind, &delegate_kind)
}

pub(crate) fn delegation_grant_from_row_with_kinds(
    row: &PgRow,
    delegator_kind: &str,
    delegate_kind: &str,
) -> Result<DelegationGrant, KernelError> {
    let delegator_text: String = row.try_get("delegator_text")?;
    let delegate_text: String = row.try_get("delegate_text")?;
    let raw_capabilities: Vec<String> = row.try_get("capabilities")?;
    if raw_capabilities.is_empty() {
        return Err(KernelError::Crypto);
    }
    let mut capabilities = Vec::with_capacity(raw_capabilities.len());
    for raw in raw_capabilities {
        capabilities.push(CapabilityId::parse(&raw).map_err(|_| KernelError::Crypto)?);
    }
    let max_depth_raw: i16 = row.try_get("max_depth")?;
    let max_depth = u8::try_from(max_depth_raw).map_err(|_| KernelError::Crypto)?;
    if max_depth != 1 {
        return Err(KernelError::Crypto);
    }
    let status = parse_delegation_status(&row.try_get::<String, _>("status")?)?;
    let expires_at =
        UtcTimestamp::from_jiff(row.try_get::<SqlTimestamp, _>("expires_at")?.to_jiff());
    let created_at =
        UtcTimestamp::from_jiff(row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff());
    let revoked_at: Option<SqlTimestamp> = row.try_get("revoked_at")?;
    let revoked_at = revoked_at.map(|value| UtcTimestamp::from_jiff(value.to_jiff()));
    Ok(DelegationGrant {
        id: DelegationGrantId::parse(&format!("del_{}", row.try_get::<String, _>("id_text")?))
            .map_err(|_| KernelError::Crypto)?,
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))
            .map_err(|_| KernelError::Crypto)?,
        delegator_principal_id: principal_id_from_parts(delegator_kind, &delegator_text)?,
        delegate_principal_id: principal_id_from_parts(delegate_kind, &delegate_text)?,
        capabilities,
        max_depth,
        status,
        expires_at,
        created_at,
        revoked_at,
    })
}

pub(crate) fn resource_from_row(row: &PgRow) -> Result<Resource, KernelError> {
    let organization_text: Option<String> = row.try_get("organization_text")?;
    let space_text: Option<String> = row.try_get("space_text")?;
    let organization_id = match organization_text {
        Some(text) => {
            Some(OrganizationId::parse(&format!("org_{text}")).map_err(|_| KernelError::Crypto)?)
        }
        None => None,
    };
    let space_id = match space_text {
        Some(text) => {
            Some(SpaceId::parse(&format!("spc_{text}")).map_err(|_| KernelError::Crypto)?)
        }
        None => None,
    };
    let resource_scope = parse_scope_kind(&row.try_get::<String, _>("resource_scope")?)?;
    Ok(Resource {
        id: ResourceId::parse(&format!("res_{}", row.try_get::<String, _>("id_text")?))
            .map_err(|_| KernelError::Crypto)?,
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))
            .map_err(|_| KernelError::Crypto)?,
        resource_kind: ResourceKind::parse(&row.try_get::<String, _>("resource_kind")?)
            .map_err(|_| KernelError::Crypto)?,
        resource_scope,
        organization_id,
        space_id,
        display_name: row.try_get("display_name")?,
        status: parse_resource_status(&row.try_get::<String, _>("status")?)?,
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
        updated_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("updated_at")?.to_jiff(),
        ),
    })
}

pub(crate) fn principal_kind(raw: &str) -> Result<PrincipalKind, KernelError> {
    parse_principal_kind(raw).map_err(|_| KernelError::Crypto)
}
