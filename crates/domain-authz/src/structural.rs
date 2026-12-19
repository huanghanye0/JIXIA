use crate::catalog::{
    AUTHZ_DECISION_CHECK, AUTHZ_SELF_CHECK, CAPABILITY_CATALOG, DELEGATION_GRANT_MANAGE,
    DELEGATION_GRANT_READ, DELEGATION_SELF_MANAGE, DELEGATION_SELF_READ,
    MEMBERSHIP_ORGANIZATION_MANAGE, MEMBERSHIP_ORGANIZATION_READ, MEMBERSHIP_SPACE_MANAGE,
    MEMBERSHIP_SPACE_READ, ORGANIZATION_CREATE, ORGANIZATION_LIFECYCLE_MANAGE, ORGANIZATION_READ,
    PERMISSION_MANAGE, PERMISSION_READ, PLATFORM_TENANT_BOOTSTRAP, PRINCIPAL_SELF_MANAGE,
    PRINCIPAL_SELF_READ, RESOURCE_REGISTRY_MANAGE, RESOURCE_REGISTRY_READ, ROLE_ASSIGNMENT_MANAGE,
    ROLE_ASSIGNMENT_READ, ROLE_MANAGE, ROLE_PERMISSION_MANAGE, ROLE_PERMISSION_READ, ROLE_READ,
    SPACE_CONFIGURATION_MANAGE, SPACE_CONFIGURATION_READ, SPACE_CONTENT_PUBLISH,
    SPACE_CONTENT_READ, SPACE_CONTENT_WRITE, SPACE_LIFECYCLE_MANAGE, SPACE_MEMBER_MANAGE,
    SPACE_MEMBER_READ, SPACE_POLICY_MANAGE, SPACE_POLICY_READ, SYSTEM_TENANT_MANAGE,
    SYSTEM_TENANT_READ, TENANT_SETTINGS_READ,
};
use jixia_contracts::{CapabilityId, MemberRole, Visibility};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructuralScope {
    Tenant,
    Organization,
    Space { visibility: Visibility },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StructuralContext {
    pub scope: StructuralScope,
    pub tenant_admin: bool,
    pub organization_role: Option<MemberRole>,
    pub space_member: bool,
}

const SELF_CAPABILITIES: &[&str] = &[
    PRINCIPAL_SELF_READ,
    PRINCIPAL_SELF_MANAGE,
    DELEGATION_SELF_READ,
    DELEGATION_SELF_MANAGE,
    AUTHZ_SELF_CHECK,
    TENANT_SETTINGS_READ,
    ORGANIZATION_CREATE,
    PERMISSION_READ,
];

const SPACE_READ_CAPABILITIES: &[&str] = &[
    SPACE_CONTENT_READ,
    RESOURCE_REGISTRY_READ,
    SPACE_MEMBER_READ,
    MEMBERSHIP_SPACE_READ,
    ROLE_READ,
    ROLE_PERMISSION_READ,
];

const ORG_MEMBER_CAPABILITIES: &[&str] = &[
    ORGANIZATION_READ,
    MEMBERSHIP_ORGANIZATION_READ,
    ROLE_READ,
    PERMISSION_READ,
    ROLE_PERMISSION_READ,
    RESOURCE_REGISTRY_READ,
];

const ORG_MANAGER_CAPABILITIES: &[&str] = &[
    ORGANIZATION_READ,
    ORGANIZATION_LIFECYCLE_MANAGE,
    MEMBERSHIP_ORGANIZATION_READ,
    MEMBERSHIP_ORGANIZATION_MANAGE,
    MEMBERSHIP_SPACE_READ,
    MEMBERSHIP_SPACE_MANAGE,
    SPACE_CONTENT_READ,
    SPACE_CONTENT_WRITE,
    SPACE_CONTENT_PUBLISH,
    SPACE_LIFECYCLE_MANAGE,
    SPACE_POLICY_MANAGE,
    SPACE_CONFIGURATION_MANAGE,
    SPACE_MEMBER_MANAGE,
    SPACE_MEMBER_READ,
    RESOURCE_REGISTRY_READ,
    RESOURCE_REGISTRY_MANAGE,
    ROLE_READ,
    ROLE_MANAGE,
    PERMISSION_READ,
    PERMISSION_MANAGE,
    ROLE_PERMISSION_READ,
    ROLE_PERMISSION_MANAGE,
    ROLE_ASSIGNMENT_READ,
    ROLE_ASSIGNMENT_MANAGE,
    SPACE_POLICY_READ,
    SPACE_CONFIGURATION_READ,
    DELEGATION_GRANT_MANAGE,
    DELEGATION_GRANT_READ,
    AUTHZ_DECISION_CHECK,
];

fn insert_ids(set: &mut BTreeSet<CapabilityId>, ids: &[&'static str]) {
    for raw in ids {
        if let Ok(id) = CapabilityId::parse(raw) {
            set.insert(id);
        }
    }
}

/// Pure structural capability derivation. Built-ins are never persisted to
/// `core.permissions` or `core.principal_role_assignments`.
pub fn structural_capabilities(context: &StructuralContext) -> BTreeSet<CapabilityId> {
    let mut capabilities = BTreeSet::new();
    insert_ids(&mut capabilities, SELF_CAPABILITIES);
    if context.tenant_admin {
        for spec in CAPABILITY_CATALOG {
            if matches!(
                spec.id,
                PLATFORM_TENANT_BOOTSTRAP | SYSTEM_TENANT_READ | SYSTEM_TENANT_MANAGE
            ) {
                continue;
            }
            if let Ok(id) = CapabilityId::parse(spec.id) {
                capabilities.insert(id);
            }
        }
        return capabilities;
    }
    match context.scope {
        StructuralScope::Tenant => {}
        StructuralScope::Organization => match context.organization_role {
            Some(MemberRole::Owner | MemberRole::Admin) => {
                insert_ids(&mut capabilities, ORG_MANAGER_CAPABILITIES);
            }
            Some(MemberRole::Member) => {
                insert_ids(&mut capabilities, ORG_MEMBER_CAPABILITIES);
            }
            None => {}
        },
        StructuralScope::Space { visibility } => {
            match context.organization_role {
                Some(MemberRole::Owner | MemberRole::Admin) => {
                    insert_ids(&mut capabilities, ORG_MANAGER_CAPABILITIES);
                }
                Some(MemberRole::Member) if visibility == Visibility::Organization => {
                    insert_ids(&mut capabilities, ORG_MEMBER_CAPABILITIES);
                    insert_ids(&mut capabilities, SPACE_READ_CAPABILITIES);
                }
                _ => {}
            }
            if visibility == Visibility::Public || context.space_member {
                insert_ids(&mut capabilities, SPACE_READ_CAPABILITIES);
            }
        }
    }
    capabilities
}

pub fn is_tenant_admin_capability_scope(context: &StructuralContext) -> bool {
    context.tenant_admin && context.scope == StructuralScope::Tenant
}

pub fn org_manager_capability_ids() -> BTreeSet<CapabilityId> {
    let mut ids = BTreeSet::new();
    insert_ids(&mut ids, ORG_MANAGER_CAPABILITIES);
    ids
}

pub fn space_read_capability_ids() -> BTreeSet<CapabilityId> {
    let mut ids = BTreeSet::new();
    insert_ids(&mut ids, SPACE_READ_CAPABILITIES);
    ids
}

pub fn self_capability_ids() -> BTreeSet<CapabilityId> {
    let mut ids = BTreeSet::new();
    insert_ids(&mut ids, SELF_CAPABILITIES);
    ids
}
