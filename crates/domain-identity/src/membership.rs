use crate::IdentityError;
use jixia_contracts::{transition_membership, MemberRole, MembershipStatus};

pub fn parse_member_role(raw: &str) -> Result<MemberRole, IdentityError> {
    match raw {
        "owner" => Ok(MemberRole::Owner),
        "admin" => Ok(MemberRole::Admin),
        "member" => Ok(MemberRole::Member),
        _ => Err(IdentityError::ValidationFailed {
            reason: "unknown member role",
        }),
    }
}

pub const fn member_role_as_str(role: MemberRole) -> &'static str {
    match role {
        MemberRole::Owner => "owner",
        MemberRole::Admin => "admin",
        MemberRole::Member => "member",
    }
}

pub fn parse_membership_status(raw: &str) -> Result<MembershipStatus, IdentityError> {
    match raw {
        "invited" => Ok(MembershipStatus::Invited),
        "active" => Ok(MembershipStatus::Active),
        "suspended" => Ok(MembershipStatus::Suspended),
        "left" => Ok(MembershipStatus::Left),
        "revoked" => Ok(MembershipStatus::Revoked),
        _ => Err(IdentityError::ValidationFailed {
            reason: "unknown membership status",
        }),
    }
}

pub const fn membership_status_as_str(status: MembershipStatus) -> &'static str {
    match status {
        MembershipStatus::Invited => "invited",
        MembershipStatus::Active => "active",
        MembershipStatus::Suspended => "suspended",
        MembershipStatus::Left => "left",
        MembershipStatus::Revoked => "revoked",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembershipTransitionError {
    Forbidden,
    PersonalOwnerProtected,
    InvalidStateTransition,
}

impl MembershipTransitionError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Forbidden => "FORBIDDEN",
            Self::PersonalOwnerProtected | Self::InvalidStateTransition => {
                "INVALID_STATE_TRANSITION"
            }
        }
    }
}

pub fn validate_membership_transition_actor(
    from_status: MembershipStatus,
    to_status: MembershipStatus,
    is_tenant_admin: bool,
    is_org_manager: bool,
    is_self: bool,
    is_personal_owner: bool,
) -> Result<(), MembershipTransitionError> {
    let self_allowed = matches!(
        (from_status, to_status),
        (MembershipStatus::Invited, MembershipStatus::Active)
            | (MembershipStatus::Active, MembershipStatus::Left)
            | (MembershipStatus::Suspended, MembershipStatus::Left)
    );
    if !(is_tenant_admin || is_org_manager || (is_self && self_allowed)) {
        return Err(MembershipTransitionError::Forbidden);
    }
    if is_personal_owner
        && from_status == MembershipStatus::Active
        && to_status != MembershipStatus::Active
    {
        return Err(MembershipTransitionError::PersonalOwnerProtected);
    }
    transition_membership(from_status, to_status)
        .map(|_| ())
        .map_err(|_| MembershipTransitionError::InvalidStateTransition)
}
