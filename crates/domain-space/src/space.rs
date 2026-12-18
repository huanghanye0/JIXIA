use crate::SpaceError;
use jixia_contracts::{PolicyEffect, SpaceStatus, Visibility};

pub fn parse_space_status(raw: &str) -> Result<SpaceStatus, SpaceError> {
    match raw {
        "active" => Ok(SpaceStatus::Active),
        "archived" => Ok(SpaceStatus::Archived),
        "deleted" => Ok(SpaceStatus::Deleted),
        _ => Err(SpaceError::ValidationFailed {
            reason: "unknown space status",
        }),
    }
}

pub fn parse_visibility(raw: &str) -> Result<Visibility, SpaceError> {
    match raw {
        "private" => Ok(Visibility::Private),
        "organization" => Ok(Visibility::Organization),
        "public" => Ok(Visibility::Public),
        _ => Err(SpaceError::ValidationFailed {
            reason: "unknown space visibility",
        }),
    }
}

pub fn parse_policy_effect(raw: &str) -> Result<PolicyEffect, SpaceError> {
    match raw {
        "allow" => Ok(PolicyEffect::Allow),
        "deny" => Ok(PolicyEffect::Deny),
        "require_approval" => Ok(PolicyEffect::RequireApproval),
        _ => Err(SpaceError::ValidationFailed {
            reason: "unknown policy effect",
        }),
    }
}

pub const fn visibility_as_str(visibility: Visibility) -> &'static str {
    match visibility {
        Visibility::Private => "private",
        Visibility::Organization => "organization",
        Visibility::Public => "public",
    }
}

pub const fn policy_effect_as_str(effect: PolicyEffect) -> &'static str {
    match effect {
        PolicyEffect::Allow => "allow",
        PolicyEffect::Deny => "deny",
        PolicyEffect::RequireApproval => "require_approval",
    }
}

pub const fn can_read_space_pure(
    is_tenant_admin: bool,
    visibility: Visibility,
    status: SpaceStatus,
    is_org_active_member: bool,
    is_space_active_member: bool,
    is_org_owner_or_admin: bool,
) -> bool {
    if matches!(status, SpaceStatus::Deleted) {
        return false;
    }
    if is_tenant_admin {
        return true;
    }
    match visibility {
        Visibility::Public => true,
        Visibility::Organization => is_org_active_member,
        Visibility::Private => is_space_active_member || is_org_owner_or_admin,
    }
}

pub const fn space_status_as_str(status: SpaceStatus) -> &'static str {
    match status {
        SpaceStatus::Active => "active",
        SpaceStatus::Archived => "archived",
        SpaceStatus::Deleted => "deleted",
    }
}
