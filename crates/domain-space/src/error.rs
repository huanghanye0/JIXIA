use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SpaceError {
    #[error("invalid space state: {reason}")]
    InvalidState { reason: &'static str },
    #[error("invalid space policy: {reason}")]
    InvalidPolicy { reason: &'static str },
    #[error("validation failed: {reason}")]
    ValidationFailed { reason: &'static str },
    #[error("precondition failed: {reason}")]
    PreconditionFailed { reason: &'static str },
    #[error("kernel boundary error: {0}")]
    Boundary(#[from] jixia_kernel_boundary::BoundaryError),
}

impl SpaceError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidState { .. } => "INVALID_STATE_TRANSITION",
            Self::InvalidPolicy { .. } | Self::ValidationFailed { .. } => "VALIDATION_FAILED",
            Self::PreconditionFailed { .. } => "PRECONDITION_FAILED",
            Self::Boundary(_) => "INTERNAL_ERROR",
        }
    }

    pub const fn reason(&self) -> &'static str {
        match self {
            Self::InvalidState { reason }
            | Self::InvalidPolicy { reason }
            | Self::ValidationFailed { reason }
            | Self::PreconditionFailed { reason } => reason,
            Self::Boundary(_) => "kernel boundary violation",
        }
    }
}
