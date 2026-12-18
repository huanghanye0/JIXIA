use crate::IdentityError;
use jixia_contracts::{PrincipalKind, PrincipalStatus};

pub fn parse_principal_kind(raw: &str) -> Result<PrincipalKind, IdentityError> {
    match raw {
        "human" => Ok(PrincipalKind::Human),
        "agent" => Ok(PrincipalKind::Agent),
        "service" => Ok(PrincipalKind::Service),
        _ => Err(IdentityError::ValidationFailed {
            reason: "unknown principal kind",
        }),
    }
}

pub fn parse_principal_status(raw: &str) -> Result<PrincipalStatus, IdentityError> {
    match raw {
        "active" => Ok(PrincipalStatus::Active),
        "suspended" => Ok(PrincipalStatus::Suspended),
        "revoked" => Ok(PrincipalStatus::Revoked),
        _ => Err(IdentityError::ValidationFailed {
            reason: "unknown principal status",
        }),
    }
}

pub const fn principal_status_as_str(status: PrincipalStatus) -> &'static str {
    match status {
        PrincipalStatus::Active => "active",
        PrincipalStatus::Suspended => "suspended",
        PrincipalStatus::Revoked => "revoked",
    }
}
