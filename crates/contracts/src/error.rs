use core::fmt;

/// Error codes frozen by the Foundation Specification v1.0.
pub const CODE_INVALID_STATE_TRANSITION: &str = "INVALID_STATE_TRANSITION";
pub const CODE_INVALID_IDENTIFIER: &str = "INVALID_IDENTIFIER";
pub const CODE_INVALID_TIMESTAMP: &str = "INVALID_TIMESTAMP";
pub const CODE_INVALID_EVENT: &str = "INVALID_EVENT";
pub const CODE_INVALID_DELEGATION: &str = "INVALID_DELEGATION";
pub const CODE_VALIDATION_FAILED: &str = "VALIDATION_FAILED";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContractError {
    InvalidStateTransition {
        entity: &'static str,
        from: &'static str,
        to: &'static str,
    },
    InvalidIdentifier {
        reason: &'static str,
    },
    InvalidTimestamp,
    InvalidEvent {
        reason: &'static str,
    },
    InvalidDelegation {
        reason: &'static str,
    },
    ValidationFailed {
        reason: &'static str,
    },
}

impl ContractError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidStateTransition { .. } => CODE_INVALID_STATE_TRANSITION,
            Self::InvalidIdentifier { .. } => CODE_INVALID_IDENTIFIER,
            Self::InvalidTimestamp => CODE_INVALID_TIMESTAMP,
            Self::InvalidEvent { .. } => CODE_INVALID_EVENT,
            Self::InvalidDelegation { .. } => CODE_INVALID_DELEGATION,
            Self::ValidationFailed { .. } => CODE_VALIDATION_FAILED,
        }
    }
}

impl fmt::Display for ContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidStateTransition { entity, from, to } => {
                write!(f, "invalid transition for {entity}: {from} -> {to}")
            }
            Self::InvalidIdentifier { reason } => write!(f, "invalid identifier: {reason}"),
            Self::InvalidTimestamp => write!(f, "invalid RFC 3339 UTC timestamp"),
            Self::InvalidEvent { reason } => write!(f, "invalid event: {reason}"),
            Self::InvalidDelegation { reason } => write!(f, "invalid delegation: {reason}"),
            Self::ValidationFailed { reason } => write!(f, "validation failed: {reason}"),
        }
    }
}

impl std::error::Error for ContractError {}
