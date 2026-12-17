use axum::{
    response::{IntoResponse, Response},
    Json,
};
use http::{header, StatusCode};
use jixia_contracts::{ErrorCode, Problem};
use jixia_kernel::KernelError;

pub struct HttpError {
    code: ErrorCode,
    detail: &'static str,
}

impl HttpError {
    pub const fn validation() -> Self {
        Self {
            code: ErrorCode::ValidationFailed,
            detail: "invalid request",
        }
    }
    pub const fn unauthenticated() -> Self {
        Self {
            code: ErrorCode::Unauthenticated,
            detail: "invalid credentials",
        }
    }
    pub const fn new(code: ErrorCode, detail: &'static str) -> Self {
        Self { code, detail }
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

impl From<KernelError> for HttpError {
    fn from(error: KernelError) -> Self {
        match error {
            KernelError::Request { code, detail } => Self { code, detail },
            KernelError::Identity(_) | KernelError::Contract(_) => Self::validation(),
            other if other.sqlstate().as_deref() == Some("23505") => Self {
                code: ErrorCode::Conflict,
                detail: "resource already exists",
            },
            _ => Self {
                code: ErrorCode::InternalError,
                detail: "request could not be completed",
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
            detail: Some(self.detail.to_owned()),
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
