use crate::id::{
    OrganizationId, PermissionId, PrincipalId, PrincipalKind, ResourceId, RoleId, SpaceId,
};
use crate::primitives::{CapabilityId, ReasonCode, ResourceKind, Slug};
use crate::resource::ResourceScope;
use crate::state::{
    AuditDecision, CredentialKind, MemberRole, PolicyEffect, RiskLevel, ScopeKind, Visibility,
};
use crate::timestamp::UtcTimestamp;
use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    Unauthenticated,
    Forbidden,
    NotFound,
    ValidationFailed,
    Conflict,
    IdempotencyKeyConflict,
    InvalidStateTransition,
    RateLimited,
    PreconditionFailed,
    InternalError,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ErrorDetail {
    pub field: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<ErrorCode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Problem {
    #[serde(rename = "type")]
    pub problem_type: String,
    pub title: String,
    pub status: u16,
    pub code: ErrorCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<ErrorDetail>>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    pub tenant_slug: Slug,
    pub email: String,
    pub password: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterRequest {
    pub tenant_slug: Slug,
    pub email: String,
    pub password: String,
    pub display_name: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialAdmin {
    pub email: String,
    pub display_name: String,
    pub password: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SystemBootstrapAdminRequest {
    pub email: String,
    pub display_name: String,
    pub password: String,
}

macro_rules! redacted_debug {
    ($ty:ty, $($field:ident),+ $(,)?) => {
        impl fmt::Debug for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($ty))
                    $(.field(stringify!($field), &self.$field))+
                    .field("password", &"[REDACTED]")
                    .finish()
            }
        }
    };
}
redacted_debug!(LoginRequest, tenant_slug, email);
redacted_debug!(RegisterRequest, tenant_slug, email, display_name);
redacted_debug!(InitialAdmin, email, display_name);
redacted_debug!(SystemBootstrapAdminRequest, email, display_name);

#[derive(Debug, Clone, Serialize)]
pub struct SystemTenantCreateRequest {
    pub slug: Slug,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial_admin: Option<InitialAdmin>,
}

struct OptionalField<T>(Option<T>);
impl<T> Default for OptionalField<T> {
    fn default() -> Self {
        Self(None)
    }
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for OptionalField<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(|value| Self(Some(value)))
    }
}

impl<'de> Deserialize<'de> for SystemTenantCreateRequest {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            slug: Slug,
            name: String,
            #[serde(default)]
            initial_admin: OptionalField<InitialAdmin>,
        }
        let raw = Raw::deserialize(deserializer)?;
        Ok(Self {
            slug: raw.slug,
            name: raw.name,
            initial_admin: raw.initial_admin.0,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PatchField<T> {
    #[default]
    Missing,
    Null,
    Value(T),
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for PatchField<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Option::<T>::deserialize(deserializer).map(|value| match value {
            Some(inner) => Self::Value(inner),
            None => Self::Null,
        })
    }
}

impl<T: Serialize> Serialize for PatchField<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Value(value) => serializer.serialize_some(value),
            Self::Missing | Self::Null => serializer.serialize_none(),
        }
    }
}

fn deserialize_optional_non_null<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

fn deserialize_non_empty_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    if value.is_empty() {
        return Err(de::Error::invalid_length(0, &"non-empty string"));
    }
    Ok(value)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TenantUpdateRequest {
    #[serde(default, deserialize_with = "deserialize_optional_non_null")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_non_null")]
    pub allow_self_registration: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationCreateRequest {
    pub slug: Slug,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationUpdateRequest {
    #[serde(default, deserialize_with = "deserialize_optional_non_null")]
    pub slug: Option<Slug>,
    #[serde(default, deserialize_with = "deserialize_optional_non_null")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateTransitionRequest {
    #[serde(deserialize_with = "deserialize_non_empty_string")]
    pub to_status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrincipalCreateRequest {
    pub kind: PrincipalKind,
    #[serde(default)]
    pub email: PatchField<String>,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrincipalUpdateRequest {
    #[serde(default)]
    pub email: PatchField<String>,
    #[serde(default, deserialize_with = "deserialize_optional_non_null")]
    pub display_name: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CredentialCreateRequest {
    pub credential_kind: CredentialKind,
    #[serde(deserialize_with = "deserialize_non_empty_string")]
    pub secret: String,
    #[serde(default)]
    pub expires_at: PatchField<UtcTimestamp>,
}

impl fmt::Debug for CredentialCreateRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CredentialCreateRequest")
            .field("credential_kind", &self.credential_kind)
            .field("secret", &"[REDACTED]")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpaceCreateRequest {
    pub organization_id: OrganizationId,
    pub slug: Slug,
    pub name: String,
    pub visibility: Visibility,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpaceUpdateRequest {
    #[serde(default, deserialize_with = "deserialize_optional_non_null")]
    pub slug: Option<Slug>,
    #[serde(default, deserialize_with = "deserialize_optional_non_null")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_non_null")]
    pub visibility: Option<Visibility>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpacePolicyCreateRequest {
    pub effect: PolicyEffect,
    #[serde(default)]
    pub principal_id: PatchField<PrincipalId>,
    #[serde(default)]
    pub principal_kind: PatchField<PrincipalKind>,
    pub capability_id: CapabilityId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpacePolicyUpdateRequest {
    #[serde(default, deserialize_with = "deserialize_optional_non_null")]
    pub effect: Option<PolicyEffect>,
    #[serde(default)]
    pub principal_id: PatchField<PrincipalId>,
    #[serde(default)]
    pub principal_kind: PatchField<PrincipalKind>,
    #[serde(default, deserialize_with = "deserialize_optional_non_null")]
    pub capability_id: Option<CapabilityId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationMembershipCreateRequest {
    pub principal_id: PrincipalId,
    pub member_role: MemberRole,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationMembershipUpdateRequest {
    pub member_role: MemberRole,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpaceMembershipCreateRequest {
    pub principal_id: PrincipalId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleCreateRequest {
    pub scope_kind: ScopeKind,
    #[serde(default)]
    pub organization_id: Option<OrganizationId>,
    #[serde(default)]
    pub space_id: Option<SpaceId>,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleUpdateRequest {
    #[serde(default, deserialize_with = "deserialize_optional_non_null")]
    pub name: Option<String>,
    #[serde(default)]
    pub description: PatchField<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PermissionCreateRequest {
    pub capability_id: CapabilityId,
    pub risk_level: RiskLevel,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RolePermissionBindRequest {
    pub permission_id: PermissionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleAssignmentCreateRequest {
    pub principal_id: PrincipalId,
    pub role_id: RoleId,
    pub scope_kind: ScopeKind,
    #[serde(default)]
    pub organization_id: Option<OrganizationId>,
    #[serde(default)]
    pub space_id: Option<SpaceId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpaceConfigurationPutRequest {
    pub version: u32,
    pub require_approval_for_high_risk: bool,
    pub allow_agent_autonomy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DelegationGrantCreateRequest {
    pub delegator_principal_id: PrincipalId,
    pub delegate_principal_id: PrincipalId,
    pub capabilities: Vec<CapabilityId>,
    pub max_depth: u8,
    pub expires_at: UtcTimestamp,
}

impl<'de> Deserialize<'de> for DelegationGrantCreateRequest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            delegator_principal_id: PrincipalId,
            delegate_principal_id: PrincipalId,
            capabilities: Vec<String>,
            max_depth: u8,
            expires_at: UtcTimestamp,
        }
        let raw = Raw::deserialize(deserializer)?;
        if raw.max_depth != 1 {
            return Err(de::Error::custom(
                "INVALID_DELEGATION: max_depth must equal 1",
            ));
        }
        if raw.delegator_principal_id == raw.delegate_principal_id {
            return Err(de::Error::custom(
                "INVALID_DELEGATION: self delegation is forbidden",
            ));
        }
        if raw.capabilities.is_empty() {
            return Err(de::Error::custom(
                "INVALID_DELEGATION: delegation grant has no capabilities",
            ));
        }
        let mut capabilities = Vec::with_capacity(raw.capabilities.len());
        for capability in raw.capabilities {
            let parsed = CapabilityId::parse(&capability).map_err(|_| {
                de::Error::custom(
                    "INVALID_DELEGATION: capability_id must be three lowercase segments",
                )
            })?;
            capabilities.push(parsed);
        }
        Ok(Self {
            delegator_principal_id: raw.delegator_principal_id,
            delegate_principal_id: raw.delegate_principal_id,
            capabilities,
            max_depth: raw.max_depth,
            expires_at: raw.expires_at,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthzCheckRequest {
    pub principal_id: PrincipalId,
    pub capability_id: CapabilityId,
    pub scope: ResourceScope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthzDecisionResponse {
    pub decision: AuditDecision,
    pub reason_code: ReasonCode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceCreateRequest {
    pub resource_kind: ResourceKind,
    pub resource_scope: ScopeKind,
    #[serde(default)]
    pub organization_id: Option<OrganizationId>,
    #[serde(default)]
    pub space_id: Option<SpaceId>,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceResolveRequest {
    pub resource_id: ResourceId,
    pub scope: ResourceScope,
}

impl<'de> Deserialize<'de> for SpaceConfigurationPutRequest {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            version: u32,
            require_approval_for_high_risk: bool,
            allow_agent_autonomy: bool,
        }
        let raw = Raw::deserialize(deserializer)?;
        if raw.version == 0 {
            return Err(de::Error::custom("version must be at least 1"));
        }
        Ok(Self {
            version: raw.version,
            require_approval_for_high_risk: raw.require_approval_for_high_risk,
            allow_agent_autonomy: raw.allow_agent_autonomy,
        })
    }
}
