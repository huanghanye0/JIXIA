use crate::error::ContractError;
use crate::events::EventPayload;
use crate::id::{
    AgentRunId, ApprovalRequestId, AuditLogId, CredentialId, DelegationGrantId, EventId,
    MembershipId, OrganizationId, PermissionId, PrincipalId, PrincipalKind, ResourceId,
    RoleAssignmentId, RoleId, SpaceConfigId, SpaceId, SpacePolicyId, TenantId, UuidString,
};
use crate::primitives::{CapabilityId, EventType, ReasonCode, ResourceKind, Slug};
use crate::state::{
    AgentRunStatus, ApprovalStatus, AuditDecision, CredentialKind, CredentialStatus,
    DelegationGrantStatus, MemberRole, MembershipStatus, OrganizationKind, OrganizationStatus,
    OutboxStatus, PolicyEffect, PrincipalStatus, ResourceStatus, RiskLevel, ScopeKind, SpaceStatus,
    TenantStatus, Visibility,
};
use crate::timestamp::UtcTimestamp;
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tenant {
    pub id: TenantId,
    pub slug: Slug,
    pub name: String,
    pub status: TenantStatus,
    pub allow_self_registration: bool,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Organization {
    pub id: OrganizationId,
    pub tenant_id: TenantId,
    pub organization_kind: OrganizationKind,
    pub owner_principal_id: Option<PrincipalId>,
    pub slug: Slug,
    pub name: String,
    pub status: OrganizationStatus,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOrganization {
    id: OrganizationId,
    tenant_id: TenantId,
    organization_kind: OrganizationKind,
    owner_principal_id: Option<PrincipalId>,
    slug: Slug,
    name: String,
    status: OrganizationStatus,
    created_at: UtcTimestamp,
    updated_at: UtcTimestamp,
}

impl TryFrom<RawOrganization> for Organization {
    type Error = ContractError;

    fn try_from(raw: RawOrganization) -> Result<Self, Self::Error> {
        if raw.organization_kind == OrganizationKind::Personal && raw.owner_principal_id.is_none() {
            return Err(ContractError::ValidationFailed {
                reason: "personal organization requires an owner principal",
            });
        }
        Ok(Self {
            id: raw.id,
            tenant_id: raw.tenant_id,
            organization_kind: raw.organization_kind,
            owner_principal_id: raw.owner_principal_id,
            slug: raw.slug,
            name: raw.name,
            status: raw.status,
            created_at: raw.created_at,
            updated_at: raw.updated_at,
        })
    }
}

impl<'de> Deserialize<'de> for Organization {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawOrganization::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Principal {
    pub id: PrincipalId,
    pub tenant_id: TenantId,
    pub kind: PrincipalKind,
    pub email: Option<String>,
    pub display_name: String,
    pub status: PrincipalStatus,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPrincipal {
    id: PrincipalId,
    tenant_id: TenantId,
    kind: PrincipalKind,
    email: Option<String>,
    display_name: String,
    status: PrincipalStatus,
    created_at: UtcTimestamp,
    updated_at: UtcTimestamp,
}

impl TryFrom<RawPrincipal> for Principal {
    type Error = ContractError;

    fn try_from(raw: RawPrincipal) -> Result<Self, Self::Error> {
        if raw.id.kind() != raw.kind {
            return Err(ContractError::ValidationFailed {
                reason: "principal identifier prefix must match principal kind",
            });
        }
        Ok(Self {
            id: raw.id,
            tenant_id: raw.tenant_id,
            kind: raw.kind,
            email: raw.email,
            display_name: raw.display_name,
            status: raw.status,
            created_at: raw.created_at,
            updated_at: raw.updated_at,
        })
    }
}

impl<'de> Deserialize<'de> for Principal {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawPrincipal::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

struct OptionalField<T>(Option<T>);

impl<T> Default for OptionalField<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for OptionalField<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        T::deserialize(deserializer).map(|value| Self(Some(value)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TokenType {
    #[serde(rename = "Bearer")]
    Bearer,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct AuthSessionResponse {
    pub access_token: String,
    pub token_type: TokenType,
    pub expires_at: UtcTimestamp,
    pub principal: Principal,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub personal_organization: Option<Organization>,
}

impl std::fmt::Debug for AuthSessionResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthSessionResponse")
            .field("access_token", &"[REDACTED]")
            .field("token_type", &self.token_type)
            .field("expires_at", &self.expires_at)
            .field("principal", &self.principal)
            .field("personal_organization", &self.personal_organization)
            .finish()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAuthSessionResponse {
    access_token: String,
    token_type: TokenType,
    expires_at: UtcTimestamp,
    principal: Principal,
    #[serde(default)]
    personal_organization: OptionalField<Organization>,
}

impl TryFrom<RawAuthSessionResponse> for AuthSessionResponse {
    type Error = ContractError;

    fn try_from(raw: RawAuthSessionResponse) -> Result<Self, Self::Error> {
        if raw.access_token.is_empty() {
            return Err(ContractError::ValidationFailed {
                reason: "access_token must not be empty",
            });
        }
        Ok(Self {
            access_token: raw.access_token,
            token_type: raw.token_type,
            expires_at: raw.expires_at,
            principal: raw.principal,
            personal_organization: raw.personal_organization.0,
        })
    }
}

impl<'de> Deserialize<'de> for AuthSessionResponse {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawAuthSessionResponse::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SystemTenantCreateResponse {
    pub tenant: Tenant,
    pub personal_organization: Option<Organization>,
    pub initial_admin_principal: Option<Principal>,
}

impl<'de> Deserialize<'de> for SystemTenantCreateResponse {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct SystemTenantCreateResponseVisitor;

        impl<'de> Visitor<'de> for SystemTenantCreateResponseVisitor {
            type Value = SystemTenantCreateResponse;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("strict SystemTenantCreateResponse object")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut tenant: Option<Tenant> = None;
                let mut personal_organization: Option<Option<Organization>> = None;
                let mut initial_admin_principal: Option<Option<Principal>> = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "tenant" => {
                            if tenant.is_some() {
                                return Err(de::Error::duplicate_field("tenant"));
                            }
                            tenant = Some(map.next_value()?);
                        }
                        "personal_organization" => {
                            if personal_organization.is_some() {
                                return Err(de::Error::duplicate_field("personal_organization"));
                            }
                            personal_organization = Some(map.next_value()?);
                        }
                        "initial_admin_principal" => {
                            if initial_admin_principal.is_some() {
                                return Err(de::Error::duplicate_field("initial_admin_principal"));
                            }
                            initial_admin_principal = Some(map.next_value()?);
                        }
                        other => {
                            return Err(de::Error::unknown_field(
                                other,
                                &["tenant", "personal_organization", "initial_admin_principal"],
                            ));
                        }
                    }
                }
                let tenant = tenant.ok_or_else(|| de::Error::missing_field("tenant"))?;
                let personal_organization = personal_organization
                    .ok_or_else(|| de::Error::missing_field("personal_organization"))?;
                Ok(SystemTenantCreateResponse {
                    tenant,
                    personal_organization,
                    initial_admin_principal: initial_admin_principal.flatten(),
                })
            }
        }

        deserializer.deserialize_map(SystemTenantCreateResponseVisitor)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credential {
    pub id: CredentialId,
    pub tenant_id: TenantId,
    pub principal_id: PrincipalId,
    pub credential_kind: CredentialKind,
    pub status: CredentialStatus,
    pub expires_at: Option<UtcTimestamp>,
    pub revoked_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationMembership {
    pub id: MembershipId,
    pub tenant_id: TenantId,
    pub organization_id: OrganizationId,
    pub principal_id: PrincipalId,
    pub member_role: MemberRole,
    pub status: MembershipStatus,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Space {
    pub id: SpaceId,
    pub tenant_id: TenantId,
    pub organization_id: OrganizationId,
    pub slug: Slug,
    pub name: String,
    pub visibility: Visibility,
    pub status: SpaceStatus,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
    pub deleted_at: Option<UtcTimestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpaceMembership {
    pub id: MembershipId,
    pub tenant_id: TenantId,
    pub space_id: SpaceId,
    pub organization_id: OrganizationId,
    pub principal_id: PrincipalId,
    pub status: MembershipStatus,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpacePolicy {
    pub id: SpacePolicyId,
    pub tenant_id: TenantId,
    pub space_id: SpaceId,
    pub effect: PolicyEffect,
    pub principal_id: Option<PrincipalId>,
    pub principal_kind: Option<PrincipalKind>,
    pub capability_id: CapabilityId,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpaceConfiguration {
    pub id: SpaceConfigId,
    pub tenant_id: TenantId,
    pub space_id: SpaceId,
    pub version: u32,
    pub require_approval_for_high_risk: bool,
    pub allow_agent_autonomy: bool,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSpaceConfiguration {
    id: SpaceConfigId,
    tenant_id: TenantId,
    space_id: SpaceId,
    version: u32,
    require_approval_for_high_risk: bool,
    allow_agent_autonomy: bool,
    created_at: UtcTimestamp,
    updated_at: UtcTimestamp,
}

impl TryFrom<RawSpaceConfiguration> for SpaceConfiguration {
    type Error = ContractError;

    fn try_from(raw: RawSpaceConfiguration) -> Result<Self, Self::Error> {
        if raw.version == 0 {
            return Err(ContractError::ValidationFailed {
                reason: "space configuration version must be at least 1",
            });
        }
        Ok(Self {
            id: raw.id,
            tenant_id: raw.tenant_id,
            space_id: raw.space_id,
            version: raw.version,
            require_approval_for_high_risk: raw.require_approval_for_high_risk,
            allow_agent_autonomy: raw.allow_agent_autonomy,
            created_at: raw.created_at,
            updated_at: raw.updated_at,
        })
    }
}

impl<'de> Deserialize<'de> for SpaceConfiguration {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawSpaceConfiguration::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

pub fn validate_scope_fields(
    scope_kind: ScopeKind,
    organization_id: Option<OrganizationId>,
    space_id: Option<SpaceId>,
) -> Result<(), ContractError> {
    let valid = match scope_kind {
        ScopeKind::Tenant => organization_id.is_none() && space_id.is_none(),
        ScopeKind::Organization => organization_id.is_some() && space_id.is_none(),
        ScopeKind::Space => organization_id.is_some() && space_id.is_some(),
    };
    if valid {
        Ok(())
    } else {
        Err(ContractError::ValidationFailed {
            reason: "scope_kind does not match organization_id and space_id presence",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Role {
    pub id: RoleId,
    pub tenant_id: TenantId,
    pub scope_kind: ScopeKind,
    pub organization_id: Option<OrganizationId>,
    pub space_id: Option<SpaceId>,
    pub name: String,
    pub description: Option<String>,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRole {
    id: RoleId,
    tenant_id: TenantId,
    scope_kind: ScopeKind,
    organization_id: Option<OrganizationId>,
    space_id: Option<SpaceId>,
    name: String,
    description: Option<String>,
    created_at: UtcTimestamp,
    updated_at: UtcTimestamp,
}

impl TryFrom<RawRole> for Role {
    type Error = ContractError;

    fn try_from(raw: RawRole) -> Result<Self, Self::Error> {
        validate_scope_fields(raw.scope_kind, raw.organization_id, raw.space_id)?;
        Ok(Self {
            id: raw.id,
            tenant_id: raw.tenant_id,
            scope_kind: raw.scope_kind,
            organization_id: raw.organization_id,
            space_id: raw.space_id,
            name: raw.name,
            description: raw.description,
            created_at: raw.created_at,
            updated_at: raw.updated_at,
        })
    }
}

impl<'de> Deserialize<'de> for Role {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawRole::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permission {
    pub id: PermissionId,
    pub tenant_id: TenantId,
    pub capability_id: CapabilityId,
    pub risk_level: RiskLevel,
    pub description: String,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrincipalRoleAssignment {
    pub id: RoleAssignmentId,
    pub tenant_id: TenantId,
    pub principal_id: PrincipalId,
    pub role_id: RoleId,
    pub scope_kind: ScopeKind,
    pub organization_id: Option<OrganizationId>,
    pub space_id: Option<SpaceId>,
    pub created_at: UtcTimestamp,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPrincipalRoleAssignment {
    id: RoleAssignmentId,
    tenant_id: TenantId,
    principal_id: PrincipalId,
    role_id: RoleId,
    scope_kind: ScopeKind,
    organization_id: Option<OrganizationId>,
    space_id: Option<SpaceId>,
    created_at: UtcTimestamp,
}

impl TryFrom<RawPrincipalRoleAssignment> for PrincipalRoleAssignment {
    type Error = ContractError;

    fn try_from(raw: RawPrincipalRoleAssignment) -> Result<Self, Self::Error> {
        validate_scope_fields(raw.scope_kind, raw.organization_id, raw.space_id)?;
        Ok(Self {
            id: raw.id,
            tenant_id: raw.tenant_id,
            principal_id: raw.principal_id,
            role_id: raw.role_id,
            scope_kind: raw.scope_kind,
            organization_id: raw.organization_id,
            space_id: raw.space_id,
            created_at: raw.created_at,
        })
    }
}

impl<'de> Deserialize<'de> for PrincipalRoleAssignment {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawPrincipalRoleAssignment::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DelegationGrant {
    pub id: DelegationGrantId,
    pub tenant_id: TenantId,
    pub delegator_principal_id: PrincipalId,
    pub delegate_principal_id: PrincipalId,
    pub capabilities: Vec<CapabilityId>,
    pub max_depth: u8,
    pub status: DelegationGrantStatus,
    pub expires_at: UtcTimestamp,
    pub created_at: UtcTimestamp,
    pub revoked_at: Option<UtcTimestamp>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDelegationGrant {
    id: DelegationGrantId,
    tenant_id: TenantId,
    delegator_principal_id: PrincipalId,
    delegate_principal_id: PrincipalId,
    capabilities: Vec<CapabilityId>,
    max_depth: u8,
    status: DelegationGrantStatus,
    expires_at: UtcTimestamp,
    created_at: UtcTimestamp,
    revoked_at: Option<UtcTimestamp>,
}

impl TryFrom<RawDelegationGrant> for DelegationGrant {
    type Error = ContractError;

    fn try_from(raw: RawDelegationGrant) -> Result<Self, Self::Error> {
        if raw.max_depth != 1 {
            return Err(ContractError::ValidationFailed {
                reason: "delegation max_depth must equal 1",
            });
        }
        if raw.capabilities.is_empty() {
            return Err(ContractError::ValidationFailed {
                reason: "delegation grant requires at least one capability",
            });
        }
        Ok(Self {
            id: raw.id,
            tenant_id: raw.tenant_id,
            delegator_principal_id: raw.delegator_principal_id,
            delegate_principal_id: raw.delegate_principal_id,
            capabilities: raw.capabilities,
            max_depth: raw.max_depth,
            status: raw.status,
            expires_at: raw.expires_at,
            created_at: raw.created_at,
            revoked_at: raw.revoked_at,
        })
    }
}

impl<'de> Deserialize<'de> for DelegationGrant {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawDelegationGrant::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resource {
    pub id: ResourceId,
    pub tenant_id: TenantId,
    pub resource_kind: ResourceKind,
    pub resource_scope: ScopeKind,
    pub organization_id: Option<OrganizationId>,
    pub space_id: Option<SpaceId>,
    pub display_name: String,
    pub status: ResourceStatus,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawResource {
    id: ResourceId,
    tenant_id: TenantId,
    resource_kind: ResourceKind,
    resource_scope: ScopeKind,
    organization_id: Option<OrganizationId>,
    space_id: Option<SpaceId>,
    display_name: String,
    status: ResourceStatus,
    created_at: UtcTimestamp,
    updated_at: UtcTimestamp,
}

impl TryFrom<RawResource> for Resource {
    type Error = ContractError;

    fn try_from(raw: RawResource) -> Result<Self, Self::Error> {
        validate_scope_fields(raw.resource_scope, raw.organization_id, raw.space_id)?;
        Ok(Self {
            id: raw.id,
            tenant_id: raw.tenant_id,
            resource_kind: raw.resource_kind,
            resource_scope: raw.resource_scope,
            organization_id: raw.organization_id,
            space_id: raw.space_id,
            display_name: raw.display_name,
            status: raw.status,
            created_at: raw.created_at,
            updated_at: raw.updated_at,
        })
    }
}

impl<'de> Deserialize<'de> for Resource {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawResource::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuditLog {
    pub id: AuditLogId,
    pub tenant_id: TenantId,
    pub occurred_at: UtcTimestamp,
    pub actor_principal_id: Option<PrincipalId>,
    pub delegated_by_principal_id: Option<PrincipalId>,
    pub action: String,
    pub resource_kind: ResourceKind,
    pub resource_id: Option<ResourceId>,
    pub decision: AuditDecision,
    pub reason_code: ReasonCode,
    pub correlation_id: UuidString,
    pub event_id: Option<EventId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutboxEvent {
    pub id: EventId,
    pub tenant_id: TenantId,
    pub event_type: EventType,
    pub event_version: u32,
    pub correlation_id: UuidString,
    pub causation_id: Option<UuidString>,
    pub hop_count: u8,
    pub actor_principal_id: Option<PrincipalId>,
    pub payload: EventPayload,
    pub status: OutboxStatus,
    pub attempts: u32,
    pub available_at: UtcTimestamp,
    pub dispatched_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOutboxEvent {
    id: EventId,
    tenant_id: TenantId,
    event_type: EventType,
    event_version: u32,
    correlation_id: UuidString,
    causation_id: Option<UuidString>,
    hop_count: u32,
    actor_principal_id: Option<PrincipalId>,
    payload: EventPayload,
    status: OutboxStatus,
    attempts: u32,
    available_at: UtcTimestamp,
    dispatched_at: Option<UtcTimestamp>,
    created_at: UtcTimestamp,
}

impl TryFrom<RawOutboxEvent> for OutboxEvent {
    type Error = ContractError;

    fn try_from(raw: RawOutboxEvent) -> Result<Self, Self::Error> {
        if raw.event_version == 0 {
            return Err(ContractError::InvalidEvent {
                reason: "event_version must be at least 1",
            });
        }
        let hop_count = u8::try_from(raw.hop_count).map_err(|_| ContractError::InvalidEvent {
            reason: "hop_count out of range",
        })?;
        if hop_count > crate::events::MAX_EVENT_HOP_COUNT {
            return Err(ContractError::InvalidEvent {
                reason: "hop_count must not exceed MAX_EVENT_HOP_COUNT",
            });
        }
        Ok(Self {
            id: raw.id,
            tenant_id: raw.tenant_id,
            event_type: raw.event_type,
            event_version: raw.event_version,
            correlation_id: raw.correlation_id,
            causation_id: raw.causation_id,
            hop_count,
            actor_principal_id: raw.actor_principal_id,
            payload: raw.payload,
            status: raw.status,
            attempts: raw.attempts,
            available_at: raw.available_at,
            dispatched_at: raw.dispatched_at,
            created_at: raw.created_at,
        })
    }
}

impl<'de> Deserialize<'de> for OutboxEvent {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawOutboxEvent::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalRequest {
    pub id: ApprovalRequestId,
    pub tenant_id: TenantId,
    pub space_id: Option<SpaceId>,
    pub requester_principal_id: PrincipalId,
    pub capability_id: CapabilityId,
    pub resource_id: Option<ResourceId>,
    pub status: ApprovalStatus,
    pub reason_code: ReasonCode,
    pub correlation_id: UuidString,
    pub created_at: UtcTimestamp,
    pub decided_at: Option<UtcTimestamp>,
    pub decided_by_principal_id: Option<PrincipalId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentRun {
    pub id: AgentRunId,
    pub tenant_id: TenantId,
    pub space_id: SpaceId,
    pub agent_principal_id: PrincipalId,
    pub status: AgentRunStatus,
    pub correlation_id: UuidString,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
    pub completed_at: Option<UtcTimestamp>,
}
