use axum::{
    response::{IntoResponse, Response},
    Json,
};
use http::{header, StatusCode};
use jixia_contracts::{ErrorCode, Problem};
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

fn error_code_from_str(raw: &str) -> ErrorCode {
    match raw {
        "UNAUTHENTICATED" => ErrorCode::Unauthenticated,
        "FORBIDDEN" => ErrorCode::Forbidden,
        "NOT_FOUND" => ErrorCode::NotFound,
        "VALIDATION_FAILED" => ErrorCode::ValidationFailed,
        "CONFLICT" => ErrorCode::Conflict,
        "IDEMPOTENCY_KEY_CONFLICT" => ErrorCode::IdempotencyKeyConflict,
        "INVALID_STATE_TRANSITION" => ErrorCode::InvalidStateTransition,
        "RATE_LIMITED" => ErrorCode::RateLimited,
        "PRECONDITION_FAILED" => ErrorCode::PreconditionFailed,
        _ => ErrorCode::InternalError,
    }
}

impl From<KernelError> for HttpError {
    fn from(error: KernelError) -> Self {
        match error {
            KernelError::Request { code, detail } => Self {
                code,
                detail: detail.to_owned(),
            },
            KernelError::Identity(identity) => Self {
                code: error_code_from_str(identity.code()),
                detail: identity.detail().to_owned(),
            },
            KernelError::Contract(contract) => Self {
                code: if contract.code() == jixia_contracts::CODE_INVALID_STATE_TRANSITION {
                    ErrorCode::InvalidStateTransition
                } else {
                    ErrorCode::ValidationFailed
                },
                detail: "invalid contract value".to_owned(),
            },
            KernelError::Space(space) => Self {
                code: error_code_from_str(space.code()),
                detail: space.reason().to_owned(),
            },
            KernelError::ApprovalRequired {
                approval_request_id,
            } => Self {
                code: ErrorCode::Forbidden,
                detail: format!("approval required: {approval_request_id}"),
            },
            other if other.sqlstate().as_deref() == Some("23505") => Self {
                code: ErrorCode::Conflict,
                detail: "resource already exists".to_owned(),
            },
            _ => Self {
                code: ErrorCode::InternalError,
                detail: "request could not be completed".to_owned(),
            },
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
