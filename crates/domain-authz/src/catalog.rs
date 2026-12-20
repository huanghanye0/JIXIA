use jixia_contracts::RiskLevel;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapabilitySpec {
    pub id: &'static str,
    pub default_risk: RiskLevel,
    pub denied_audit_action: &'static str,
}

pub const SPACE_CONTENT_READ: &str = "space.content.read";
pub const SPACE_CONTENT_WRITE: &str = "space.content.write";
pub const SPACE_CONTENT_PUBLISH: &str = "space.content.publish";
pub const SPACE_LIFECYCLE_MANAGE: &str = "space.lifecycle.manage";
pub const SPACE_POLICY_READ: &str = "space.policy.read";
pub const SPACE_POLICY_MANAGE: &str = "space.policy.manage";
pub const SPACE_CONFIGURATION_READ: &str = "space.configuration.read";
pub const SPACE_CONFIGURATION_MANAGE: &str = "space.configuration.manage";
pub const SPACE_MEMBER_MANAGE: &str = "space.member.manage";
pub const SPACE_MEMBER_READ: &str = "space.member.read";
pub const ROLE_ASSIGNMENT_READ: &str = "role.assignment.read";
pub const ROLE_ASSIGNMENT_MANAGE: &str = "role.assignment.manage";
pub const DELEGATION_GRANT_MANAGE: &str = "delegation.grant.manage";
pub const DELEGATION_GRANT_READ: &str = "delegation.grant.read";
pub const RESOURCE_REGISTRY_MANAGE: &str = "resource.registry.manage";
pub const RESOURCE_REGISTRY_READ: &str = "resource.registry.read";
pub const AUDIT_LOG_READ: &str = "audit.log.read";
pub const PLATFORM_TENANT_BOOTSTRAP: &str = "platform.tenant.bootstrap";
pub const ORGANIZATION_READ: &str = "organization.profile.read";
pub const ORGANIZATION_CREATE: &str = "organization.lifecycle.create";
pub const ORGANIZATION_LIFECYCLE_MANAGE: &str = "organization.lifecycle.manage";
pub const PRINCIPAL_IDENTITY_READ: &str = "principal.identity.read";
pub const PRINCIPAL_IDENTITY_MANAGE: &str = "principal.identity.manage";
pub const CREDENTIAL_IDENTITY_READ: &str = "credential.identity.read";
pub const CREDENTIAL_IDENTITY_MANAGE: &str = "credential.identity.manage";
pub const TENANT_SETTINGS_MANAGE: &str = "tenant.settings.manage";
pub const TENANT_SETTINGS_READ: &str = "tenant.settings.read";
pub const MEMBERSHIP_ORGANIZATION_READ: &str = "membership.organization.read";
pub const MEMBERSHIP_ORGANIZATION_MANAGE: &str = "membership.organization.manage";
pub const MEMBERSHIP_SPACE_READ: &str = "membership.space.read";
pub const MEMBERSHIP_SPACE_MANAGE: &str = "membership.space.manage";
pub const ROLE_READ: &str = "role.definition.read";
pub const ROLE_MANAGE: &str = "role.definition.manage";
pub const PERMISSION_READ: &str = "permission.definition.read";
pub const PERMISSION_MANAGE: &str = "permission.definition.manage";
pub const ROLE_PERMISSION_READ: &str = "role.permission.read";
pub const ROLE_PERMISSION_MANAGE: &str = "role.permission.manage";
pub const AUTHZ_DECISION_CHECK: &str = "authz.decision.check";
pub const PRINCIPAL_SELF_READ: &str = "principal.self.read";
pub const PRINCIPAL_SELF_MANAGE: &str = "principal.self.manage";
pub const DELEGATION_SELF_READ: &str = "delegation.self.read";
pub const DELEGATION_SELF_MANAGE: &str = "delegation.self.manage";
pub const AUTHZ_SELF_CHECK: &str = "authz.self.check";
pub const SYSTEM_TENANT_READ: &str = "system.tenant.read";
pub const SYSTEM_TENANT_MANAGE: &str = "system.tenant.manage";

pub const CAPABILITY_CATALOG: &[CapabilitySpec] = &[
    CapabilitySpec {
        id: SPACE_CONTENT_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "space.read",
    },
    CapabilitySpec {
        id: SPACE_CONTENT_WRITE,
        default_risk: RiskLevel::Medium,
        denied_audit_action: "space.content.write",
    },
    CapabilitySpec {
        id: SPACE_CONTENT_PUBLISH,
        default_risk: RiskLevel::High,
        denied_audit_action: "space.content.publish",
    },
    CapabilitySpec {
        id: SPACE_LIFECYCLE_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "space.create",
    },
    CapabilitySpec {
        id: SPACE_POLICY_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "space_policy.list",
    },
    CapabilitySpec {
        id: SPACE_POLICY_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "space_policy.create",
    },
    CapabilitySpec {
        id: SPACE_CONFIGURATION_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "space_configuration.read",
    },
    CapabilitySpec {
        id: SPACE_CONFIGURATION_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "space_configuration.update",
    },
    CapabilitySpec {
        id: SPACE_MEMBER_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "space_membership.create",
    },
    CapabilitySpec {
        id: SPACE_MEMBER_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "space_membership.list",
    },
    CapabilitySpec {
        id: ROLE_ASSIGNMENT_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "role_assignment.list",
    },
    CapabilitySpec {
        id: ROLE_ASSIGNMENT_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "role_assignment.create",
    },
    CapabilitySpec {
        id: DELEGATION_GRANT_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "delegation_grant.create",
    },
    CapabilitySpec {
        id: DELEGATION_GRANT_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "delegation_grant.read",
    },
    CapabilitySpec {
        id: RESOURCE_REGISTRY_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "resource.create",
    },
    CapabilitySpec {
        id: RESOURCE_REGISTRY_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "resource.read",
    },
    CapabilitySpec {
        id: AUDIT_LOG_READ,
        default_risk: RiskLevel::Medium,
        denied_audit_action: "audit_log.list",
    },
    CapabilitySpec {
        id: PLATFORM_TENANT_BOOTSTRAP,
        default_risk: RiskLevel::Critical,
        denied_audit_action: "tenant.create",
    },
    CapabilitySpec {
        id: ORGANIZATION_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "organization.profile.read",
    },
    CapabilitySpec {
        id: ORGANIZATION_CREATE,
        default_risk: RiskLevel::Medium,
        denied_audit_action: "organization.create",
    },
    CapabilitySpec {
        id: ORGANIZATION_LIFECYCLE_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "organization.create",
    },
    CapabilitySpec {
        id: PRINCIPAL_IDENTITY_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "principal.read",
    },
    CapabilitySpec {
        id: PRINCIPAL_IDENTITY_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "principal.create",
    },
    CapabilitySpec {
        id: CREDENTIAL_IDENTITY_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "credential.list",
    },
    CapabilitySpec {
        id: CREDENTIAL_IDENTITY_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "credential.create",
    },
    CapabilitySpec {
        id: TENANT_SETTINGS_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "tenant.read",
    },
    CapabilitySpec {
        id: TENANT_SETTINGS_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "tenant.update",
    },
    CapabilitySpec {
        id: MEMBERSHIP_ORGANIZATION_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "organization_membership.list",
    },
    CapabilitySpec {
        id: MEMBERSHIP_ORGANIZATION_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "organization_membership.create",
    },
    CapabilitySpec {
        id: MEMBERSHIP_SPACE_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "space_membership.list",
    },
    CapabilitySpec {
        id: MEMBERSHIP_SPACE_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "space_membership.create",
    },
    CapabilitySpec {
        id: ROLE_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "role.definition.read",
    },
    CapabilitySpec {
        id: ROLE_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "role.create",
    },
    CapabilitySpec {
        id: PERMISSION_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "permission.list",
    },
    CapabilitySpec {
        id: PERMISSION_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "permission.create",
    },
    CapabilitySpec {
        id: ROLE_PERMISSION_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "role_permission.list",
    },
    CapabilitySpec {
        id: ROLE_PERMISSION_MANAGE,
        default_risk: RiskLevel::High,
        denied_audit_action: "role_permission.bind",
    },
    CapabilitySpec {
        id: AUTHZ_DECISION_CHECK,
        default_risk: RiskLevel::Low,
        denied_audit_action: "authz.check",
    },
    CapabilitySpec {
        id: PRINCIPAL_SELF_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "auth.me",
    },
    CapabilitySpec {
        id: PRINCIPAL_SELF_MANAGE,
        default_risk: RiskLevel::Medium,
        denied_audit_action: "auth.logout",
    },
    CapabilitySpec {
        id: DELEGATION_SELF_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "delegation_grant.read",
    },
    CapabilitySpec {
        id: DELEGATION_SELF_MANAGE,
        default_risk: RiskLevel::Medium,
        denied_audit_action: "delegation_grant.create",
    },
    CapabilitySpec {
        id: AUTHZ_SELF_CHECK,
        default_risk: RiskLevel::Low,
        denied_audit_action: "authz.check",
    },
    CapabilitySpec {
        id: SYSTEM_TENANT_READ,
        default_risk: RiskLevel::Low,
        denied_audit_action: "system.tenant.read",
    },
    CapabilitySpec {
        id: SYSTEM_TENANT_MANAGE,
        default_risk: RiskLevel::Critical,
        denied_audit_action: "system.tenant_created",
    },
];

pub fn builtin_capability(raw: &str) -> Option<&'static CapabilitySpec> {
    CAPABILITY_CATALOG.iter().find(|spec| spec.id == raw)
}

pub fn default_risk_level(raw: &str) -> Option<RiskLevel> {
    builtin_capability(raw).map(|spec| spec.default_risk)
}

pub fn denied_audit_action(raw: &str) -> Option<&'static str> {
    builtin_capability(raw).map(|spec| spec.denied_audit_action)
}

pub fn all_builtin_capabilities() -> impl Iterator<Item = &'static CapabilitySpec> {
    CAPABILITY_CATALOG.iter()
}

pub fn is_builtin_capability(raw: &str) -> bool {
    builtin_capability(raw).is_some()
}
