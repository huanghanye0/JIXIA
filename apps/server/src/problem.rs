use axum::{
    response::{IntoResponse, Response},
    Json,
};
use http::{header, StatusCode};
use jixia_contracts::{ContractError, ErrorCode, Problem};
use jixia_domain_identity::IdentityError;
use jixia_domain_space::SpaceError;
use jixia_kernel::KernelError;

pub struct HttpError {
    code: ErrorCode,
    detail: String,
}

impl HttpError {
    pub fn validation() -> Self {
        Self {
            code: ErrorCode::ValidationFailed,
            detail: "invalid request".to_owned(),
        }
    }
    pub fn unauthenticated() -> Self {
        Self {
            code: ErrorCode::Unauthenticated,
            detail: "invalid credentials".to_owned(),
        }
    }
    pub fn new(code: ErrorCode, detail: &'static str) -> Self {
        Self {
            code,
            detail: detail.to_owned(),
        }
    }
    pub fn validation_detail(detail: &'static str) -> Self {
        Self {
            code: ErrorCode::ValidationFailed,
            detail: detail.to_owned(),
        }
    }
    fn internal_error() -> Self {
        Self {
            code: ErrorCode::InternalError,
            detail: "request could not be completed".to_owned(),
        }
    }
}

pub fn status_and_title(code: ErrorCode) -> (StatusCode, &'static str) {
    match code {
        ErrorCode::Unauthenticated => (StatusCode::UNAUTHORIZED, "Unauthenticated"),
        ErrorCode::Forbidden => (StatusCode::FORBIDDEN, "Forbidden"),
        ErrorCode::NotFound => (StatusCode::NOT_FOUND, "Not Found"),
        ErrorCode::ValidationFailed => (StatusCode::BAD_REQUEST, "Validation Failed"),
        ErrorCode::Conflict => (StatusCode::CONFLICT, "Conflict"),
        ErrorCode::IdempotencyKeyConflict => (StatusCode::CONFLICT, "Idempotency Key Conflict"),
        ErrorCode::InvalidStateTransition => (StatusCode::CONFLICT, "Invalid State Transition"),
        ErrorCode::RateLimited => (StatusCode::TOO_MANY_REQUESTS, "Rate Limited"),
        ErrorCode::PreconditionFailed => (StatusCode::PRECONDITION_FAILED, "Precondition Failed"),
        ErrorCode::InternalError => (StatusCode::INTERNAL_SERVER_ERROR, "Internal Error"),
    }
}

fn identity_error_code(error: &IdentityError) -> ErrorCode {
    match error {
        IdentityError::InvalidCredentials
        | IdentityError::TenantNotFound
        | IdentityError::SessionInactive
        | IdentityError::MalformedSessionToken => ErrorCode::Unauthenticated,
        IdentityError::SelfRegistrationDisabled | IdentityError::Forbidden { .. } => {
            ErrorCode::Forbidden
        }
        IdentityError::BootstrapAdminConflict | IdentityError::Conflict { .. } => {
            ErrorCode::Conflict
        }
        IdentityError::NotFound { .. } => ErrorCode::NotFound,
        IdentityError::InvalidIdempotencyKey
        | IdentityError::InvalidIdempotencyScope
        | IdentityError::InvalidIdempotencyRecord { .. }
        | IdentityError::ValidationFailed { .. } => ErrorCode::ValidationFailed,
        IdentityError::RepositoryFailure { .. } => ErrorCode::InternalError,
    }
}

fn space_error_code(error: &SpaceError) -> ErrorCode {
    match error {
        SpaceError::InvalidState { .. } => ErrorCode::InvalidStateTransition,
        SpaceError::InvalidPolicy { .. } | SpaceError::ValidationFailed { .. } => {
            ErrorCode::ValidationFailed
        }
        SpaceError::PreconditionFailed { .. } => ErrorCode::PreconditionFailed,
        SpaceError::Boundary(_) => ErrorCode::InternalError,
    }
}

fn contract_error_code(error: &ContractError) -> ErrorCode {
    match error {
        ContractError::InvalidStateTransition { .. } => ErrorCode::InvalidStateTransition,
        ContractError::InvalidIdentifier { .. }
        | ContractError::InvalidTimestamp
        | ContractError::InvalidEvent { .. }
        | ContractError::InvalidDelegation { .. }
        | ContractError::ValidationFailed { .. } => ErrorCode::ValidationFailed,
    }
}

fn database_error_mapping(sqlstate: Option<&str>) -> (ErrorCode, &'static str) {
    if sqlstate == Some("23505") {
        (ErrorCode::Conflict, "resource already exists")
    } else {
        (ErrorCode::InternalError, "request could not be completed")
    }
}

impl From<KernelError> for HttpError {
    fn from(error: KernelError) -> Self {
        let sqlstate = error.sqlstate();
        match error {
            KernelError::Request { code, detail } => Self {
                code,
                detail: detail.to_owned(),
            },
            KernelError::Identity(identity) => Self {
                code: identity_error_code(&identity),
                detail: identity.detail().to_owned(),
            },
            KernelError::Contract(contract) => Self {
                code: contract_error_code(&contract),
                detail: "invalid contract value".to_owned(),
            },
            KernelError::Space(space) => Self {
                code: space_error_code(&space),
                detail: space.reason().to_owned(),
            },
            KernelError::ApprovalRequired {
                approval_request_id,
            } => Self {
                code: ErrorCode::Forbidden,
                detail: format!("approval required: {approval_request_id}"),
            },
            KernelError::Database(_) => {
                let (code, detail) = database_error_mapping(sqlstate.as_deref());
                Self {
                    code,
                    detail: detail.to_owned(),
                }
            }
            KernelError::Crypto
            | KernelError::Migration(_)
            | KernelError::UnsupportedPostgresVersion { .. }
            | KernelError::RolePolicyViolation { .. }
            | KernelError::ReadinessTimeout
            | KernelError::TenantBindingMismatch { .. }
            | KernelError::MissingEnvironment(_)
            | KernelError::InvalidConfiguration(_)
            | KernelError::AuditArchive(_) => Self::internal_error(),
        }
    }
}

impl IntoResponse for HttpError {
    fn into_response(self) -> Response {
        let (status, title) = status_and_title(self.code);
        let problem = Problem {
            problem_type: "about:blank".to_owned(),
            title: title.to_owned(),
            status: status.as_u16(),
            code: self.code,
            detail: Some(self.detail),
            instance: None,
            trace_id: None,
            errors: None,
        };
        (
            status,
            [(header::CONTENT_TYPE, "application/problem+json")],
            Json(problem),
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jixia_contracts::ApprovalRequestId;
    use jixia_kernel_boundary::BoundaryError;

    fn assert_mapping(error: KernelError, expected_code: ErrorCode, expected_detail: &str) {
        let mapped = HttpError::from(error);
        assert_eq!(mapped.code, expected_code);
        assert_eq!(mapped.detail, expected_detail);
    }

    #[test]
    fn identity_errors_map_exhaustively() {
        let cases = [
            (
                IdentityError::InvalidCredentials,
                ErrorCode::Unauthenticated,
                "invalid credentials",
            ),
            (
                IdentityError::TenantNotFound,
                ErrorCode::Unauthenticated,
                "tenant not found",
            ),
            (
                IdentityError::SelfRegistrationDisabled,
                ErrorCode::Forbidden,
                "self registration is not allowed",
            ),
            (
                IdentityError::SessionInactive,
                ErrorCode::Unauthenticated,
                "session is not active",
            ),
            (
                IdentityError::MalformedSessionToken,
                ErrorCode::Unauthenticated,
                "malformed session token",
            ),
            (
                IdentityError::BootstrapAdminConflict,
                ErrorCode::Conflict,
                "tenant already has an administrator",
            ),
            (
                IdentityError::InvalidIdempotencyKey,
                ErrorCode::ValidationFailed,
                "invalid idempotency key",
            ),
            (
                IdentityError::InvalidIdempotencyScope,
                ErrorCode::ValidationFailed,
                "invalid idempotency scope",
            ),
            (
                IdentityError::InvalidIdempotencyRecord { reason: "replay" },
                ErrorCode::ValidationFailed,
                "invalid idempotency record",
            ),
            (
                IdentityError::ValidationFailed {
                    reason: "identity validation",
                },
                ErrorCode::ValidationFailed,
                "identity validation",
            ),
            (
                IdentityError::Conflict {
                    reason: "identity conflict",
                },
                ErrorCode::Conflict,
                "identity conflict",
            ),
            (
                IdentityError::Forbidden {
                    reason: "identity forbidden",
                },
                ErrorCode::Forbidden,
                "identity forbidden",
            ),
            (
                IdentityError::NotFound {
                    reason: "identity missing",
                },
                ErrorCode::NotFound,
                "identity missing",
            ),
            (
                IdentityError::RepositoryFailure {
                    message: "database offline".to_owned(),
                },
                ErrorCode::InternalError,
                "identity repository failure",
            ),
        ];
        let expected_cases = 14;
        assert_eq!(cases.len(), expected_cases);
        for (error, expected_code, expected_detail) in cases {
            assert_mapping(KernelError::Identity(error), expected_code, expected_detail);
        }
    }

    #[test]
    fn space_errors_map_exhaustively() {
        let cases = [
            (
                SpaceError::InvalidState {
                    reason: "bad state",
                },
                ErrorCode::InvalidStateTransition,
                "bad state",
            ),
            (
                SpaceError::InvalidPolicy {
                    reason: "bad policy",
                },
                ErrorCode::ValidationFailed,
                "bad policy",
            ),
            (
                SpaceError::ValidationFailed {
                    reason: "space validation",
                },
                ErrorCode::ValidationFailed,
                "space validation",
            ),
            (
                SpaceError::PreconditionFailed {
                    reason: "stale version",
                },
                ErrorCode::PreconditionFailed,
                "stale version",
            ),
            (
                SpaceError::Boundary(BoundaryError::TenantMismatch),
                ErrorCode::InternalError,
                "kernel boundary violation",
            ),
        ];
        let expected_cases = 5;
        assert_eq!(cases.len(), expected_cases);
        for (error, expected_code, expected_detail) in cases {
            assert_mapping(KernelError::Space(error), expected_code, expected_detail);
        }
    }

    #[test]
    fn contract_errors_map_exhaustively() {
        let cases = [
            (
                ContractError::InvalidStateTransition {
                    entity: "space",
                    from: "active",
                    to: "deleted",
                },
                ErrorCode::InvalidStateTransition,
                "invalid contract value",
            ),
            (
                ContractError::InvalidIdentifier { reason: "bad id" },
                ErrorCode::ValidationFailed,
                "invalid contract value",
            ),
            (
                ContractError::InvalidTimestamp,
                ErrorCode::ValidationFailed,
                "invalid contract value",
            ),
            (
                ContractError::InvalidEvent {
                    reason: "bad event",
                },
                ErrorCode::ValidationFailed,
                "invalid contract value",
            ),
            (
                ContractError::InvalidDelegation {
                    reason: "bad delegation",
                },
                ErrorCode::ValidationFailed,
                "invalid contract value",
            ),
            (
                ContractError::ValidationFailed {
                    reason: "bad contract",
                },
                ErrorCode::ValidationFailed,
                "invalid contract value",
            ),
        ];
        let expected_cases = 6;
        assert_eq!(cases.len(), expected_cases);
        for (error, expected_code, expected_detail) in cases {
            assert_mapping(KernelError::Contract(error), expected_code, expected_detail);
        }
    }

    #[test]
    fn kernel_errors_map_exhaustively() {
        let approval_request_id =
            match ApprovalRequestId::parse("apr_01900000-0000-7000-8000-000000000001") {
                Ok(id) => id,
                Err(_) => panic!("approval request id fixture must parse"),
            };
        assert_mapping(
            KernelError::Request {
                code: ErrorCode::RateLimited,
                detail: "slow down",
            },
            ErrorCode::RateLimited,
            "slow down",
        );
        assert_mapping(
            KernelError::ApprovalRequired {
                approval_request_id,
            },
            ErrorCode::Forbidden,
            "approval required: apr_01900000-0000-7000-8000-000000000001",
        );
        let internal_cases = [
            KernelError::Crypto,
            KernelError::UnsupportedPostgresVersion { found: 180000 },
            KernelError::RolePolicyViolation {
                detail: "role violation".to_owned(),
            },
            KernelError::ReadinessTimeout,
            KernelError::TenantBindingMismatch {
                expected: "tnt_01900000-0000-7000-8000-000000000001".to_owned(),
                found: None,
            },
            KernelError::MissingEnvironment("JIXIA_SYSTEM_TOKEN"),
            KernelError::InvalidConfiguration("invalid config".to_owned()),
        ];
        let expected_internal_cases = 7;
        assert_eq!(internal_cases.len(), expected_internal_cases);
        for error in internal_cases {
            assert_mapping(
                error,
                ErrorCode::InternalError,
                "request could not be completed",
            );
        }
    }

    #[test]
    fn database_error_mapping_preserves_unique_violation_and_fallback() {
        assert_eq!(
            database_error_mapping(Some("23505")),
            (ErrorCode::Conflict, "resource already exists")
        );
        assert_eq!(
            database_error_mapping(Some("42501")),
            (ErrorCode::InternalError, "request could not be completed")
        );
        assert_eq!(
            database_error_mapping(None),
            (ErrorCode::InternalError, "request could not be completed")
        );
    }
}
