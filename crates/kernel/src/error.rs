use jixia_contracts::{ApprovalRequestId, ContractError};
use jixia_domain_identity::IdentityError;
use jixia_domain_space::SpaceError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum KernelError {
    #[error("cryptographic operation failed")]
    Crypto,
    #[error("request rejected: {detail}")]
    Request {
        code: jixia_contracts::ErrorCode,
        detail: &'static str,
    },
    #[error("database operation failed")]
    Database(#[from] sqlx::Error),
    #[error("migration error: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("PostgreSQL 19 or newer is required, found server_version_num={found}")]
    UnsupportedPostgresVersion { found: i32 },
    #[error("database role policy violation: {detail}")]
    RolePolicyViolation { detail: String },
    #[error("readiness probe timed out")]
    ReadinessTimeout,
    #[error("tenant binding mismatch: expected {expected}, found {found:?}")]
    TenantBindingMismatch {
        expected: String,
        found: Option<String>,
    },
    #[error("missing required environment variable: {0}")]
    MissingEnvironment(&'static str),
    #[error("invalid configuration: {0}")]
    InvalidConfiguration(String),
    #[error("identity error: {0}")]
    Identity(#[from] IdentityError),
    #[error("contract error: {0}")]
    Contract(#[from] ContractError),
    #[error("space error: {0}")]
    Space(#[from] SpaceError),
    #[error("approval required: {approval_request_id}")]
    ApprovalRequired {
        approval_request_id: ApprovalRequestId,
    },
    #[error("audit archive error: {0}")]
    AuditArchive(String),
}

impl KernelError {
    pub fn sqlstate(&self) -> Option<String> {
        match self {
            Self::Database(sqlx::Error::Database(database_error)) => {
                database_error.code().map(|code| code.into_owned())
            }
            _ => None,
        }
    }

    pub fn is_insufficient_privilege(&self) -> bool {
        self.sqlstate().as_deref() == Some("42501")
    }
}
