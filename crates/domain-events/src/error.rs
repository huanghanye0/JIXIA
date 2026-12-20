use jixia_contracts::ContractError;
use jixia_kernel_boundary::BoundaryError;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum EventsError {
    #[error(
        "invalid attempt state: current_attempts={current_attempts} max_attempts={max_attempts}"
    )]
    InvalidAttemptState {
        current_attempts: u32,
        max_attempts: u32,
    },
    #[error("invalid backoff policy: {reason}")]
    InvalidBackoffPolicy { reason: &'static str },
    #[error("event hop limit exceeded")]
    HopLimitExceeded,
    #[error("invalid consumer name")]
    InvalidConsumerName,
    #[error("contract error: {0}")]
    Contract(#[from] ContractError),
    #[error("kernel boundary error: {0}")]
    Boundary(#[from] BoundaryError),
}

impl EventsError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidAttemptState { .. } => "INVALID_STATE_TRANSITION",
            Self::InvalidBackoffPolicy { .. } | Self::InvalidConsumerName => "VALIDATION_FAILED",
            Self::HopLimitExceeded => jixia_contracts::error::CODE_INVALID_EVENT,
            Self::Contract(error) => error.code(),
            Self::Boundary(_) => "INTERNAL_ERROR",
        }
    }
}
