use thiserror::Error;

/// Domain errors for identity, session, bootstrap and idempotency ports.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum IdentityError {
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("tenant not found")]
    TenantNotFound,
    #[error("self-registration is disabled for this tenant")]
    SelfRegistrationDisabled,
    #[error("session is not active")]
    SessionInactive,
    #[error("session token is malformed")]
    MalformedSessionToken,
    #[error("bootstrap administrator already exists")]
    BootstrapAdminConflict,
    #[error("invalid idempotency key")]
    InvalidIdempotencyKey,
    #[error("invalid idempotency scope")]
    InvalidIdempotencyScope,
    #[error("invalid idempotency record: {reason}")]
    InvalidIdempotencyRecord { reason: &'static str },
    #[error("invalid identity input: {reason}")]
    ValidationFailed { reason: &'static str },
    #[error("identity conflict: {reason}")]
    Conflict { reason: &'static str },
    #[error("identity forbidden: {reason}")]
    Forbidden { reason: &'static str },
    #[error("identity resource not found: {reason}")]
    NotFound { reason: &'static str },
    #[error("identity repository failure: {message}")]
    RepositoryFailure { message: String },
}

impl IdentityError {
    /// Frozen HTTP error code associated with this domain failure.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidCredentials
            | Self::TenantNotFound
            | Self::SessionInactive
            | Self::MalformedSessionToken => "UNAUTHENTICATED",
            Self::SelfRegistrationDisabled | Self::Forbidden { .. } => "FORBIDDEN",
            Self::BootstrapAdminConflict | Self::Conflict { .. } => "CONFLICT",
            Self::NotFound { .. } => "NOT_FOUND",
            Self::InvalidIdempotencyKey
            | Self::InvalidIdempotencyScope
            | Self::InvalidIdempotencyRecord { .. }
            | Self::ValidationFailed { .. } => "VALIDATION_FAILED",
            Self::RepositoryFailure { .. } => "INTERNAL_ERROR",
        }
    }

    pub const fn detail(&self) -> &'static str {
        match self {
            Self::InvalidCredentials => "invalid credentials",
            Self::TenantNotFound => "tenant not found",
            Self::SelfRegistrationDisabled => "self registration is not allowed",
            Self::SessionInactive => "session is not active",
            Self::MalformedSessionToken => "malformed session token",
            Self::BootstrapAdminConflict => "tenant already has an administrator",
            Self::InvalidIdempotencyKey => "invalid idempotency key",
            Self::InvalidIdempotencyScope => "invalid idempotency scope",
            Self::InvalidIdempotencyRecord { .. } => "invalid idempotency record",
            Self::ValidationFailed { reason }
            | Self::Conflict { reason }
            | Self::Forbidden { reason }
            | Self::NotFound { reason } => reason,
            Self::RepositoryFailure { .. } => "identity repository failure",
        }
    }
}
