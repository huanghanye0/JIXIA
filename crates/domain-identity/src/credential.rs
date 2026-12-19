use crate::IdentityError;
use jixia_contracts::{CredentialKind, CredentialStatus};

pub fn parse_credential_kind(raw: &str) -> Result<CredentialKind, IdentityError> {
    match raw {
        "password" => Ok(CredentialKind::Password),
        "api_token" => Ok(CredentialKind::ApiToken),
        "service_key" => Ok(CredentialKind::ServiceKey),
        _ => Err(IdentityError::ValidationFailed {
            reason: "unknown credential kind",
        }),
    }
}

pub fn parse_credential_status(raw: &str) -> Result<CredentialStatus, IdentityError> {
    match raw {
        "active" => Ok(CredentialStatus::Active),
        "revoked" => Ok(CredentialStatus::Revoked),
        _ => Err(IdentityError::ValidationFailed {
            reason: "unknown credential status",
        }),
    }
}

pub const fn credential_kind_as_str(kind: CredentialKind) -> &'static str {
    match kind {
        CredentialKind::Password => "password",
        CredentialKind::ApiToken => "api_token",
        CredentialKind::ServiceKey => "service_key",
    }
}

pub const fn credential_status_as_str(status: CredentialStatus) -> &'static str {
    match status {
        CredentialStatus::Active => "active",
        CredentialStatus::Revoked => "revoked",
    }
}
