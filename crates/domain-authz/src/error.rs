use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AuthzError {
    #[error("unknown built-in capability or model input: {reason}")]
    ValidationFailed { reason: &'static str },
    #[error("kernel boundary error: {0}")]
    Boundary(#[from] jixia_kernel_boundary::BoundaryError),
}

impl AuthzError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::ValidationFailed { .. } => "VALIDATION_FAILED",
            Self::Boundary(_) => "INTERNAL_ERROR",
        }
    }

    pub const fn reason(&self) -> &'static str {
        match self {
            Self::ValidationFailed { reason } => reason,
            Self::Boundary(_) => "kernel boundary violation",
        }
    }
}
