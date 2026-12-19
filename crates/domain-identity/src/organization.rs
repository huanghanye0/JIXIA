use crate::IdentityError;
use jixia_contracts::{OrganizationKind, OrganizationStatus};

pub fn parse_organization_kind(raw: &str) -> Result<OrganizationKind, IdentityError> {
    match raw {
        "personal" => Ok(OrganizationKind::Personal),
        "standard" => Ok(OrganizationKind::Standard),
        _ => Err(IdentityError::ValidationFailed {
            reason: "unknown organization kind",
        }),
    }
}

pub fn parse_organization_status(raw: &str) -> Result<OrganizationStatus, IdentityError> {
    match raw {
        "active" => Ok(OrganizationStatus::Active),
        "suspended" => Ok(OrganizationStatus::Suspended),
        "archived" => Ok(OrganizationStatus::Archived),
        _ => Err(IdentityError::ValidationFailed {
            reason: "unknown organization status",
        }),
    }
}

pub const fn organization_status_as_str(status: OrganizationStatus) -> &'static str {
    match status {
        OrganizationStatus::Active => "active",
        OrganizationStatus::Suspended => "suspended",
        OrganizationStatus::Archived => "archived",
    }
}
