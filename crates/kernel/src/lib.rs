#![forbid(unsafe_code)]

//! Phase 1 Wave 0 runtime kernel: dual pools, SQLx migrations and the
//! `PgTenantTx` typestate.

pub mod audit;
pub mod audit_retention;
pub mod audit_service;
pub mod auth;
pub mod authz_service;
pub mod bootstrap;
pub mod delegation_service;
pub mod error;
pub mod idempotency;
pub mod identity_service;
pub(crate) mod locks;
pub mod membership_service;
pub mod migrations;
pub mod outbox;
pub mod pdp;
pub mod pool;
pub mod rbac_service;
pub(crate) mod records;
pub mod repositories;
pub mod resource_service;
pub mod space_service;
pub mod tenant_tx;
pub use auth::{AuthService, AuthenticatedSession};
pub use bootstrap::get_system_tenant;

pub use audit::{
    GovernanceDenyAudit, PgDeniedAuditSink, PgGovernanceAuditSink, RequireApprovalAudit,
};
pub use error::KernelError;
pub use migrations::run_migrations;
pub use pool::{
    DbPools, MainTx, RuntimeHealth, AUDIT_POOL_MAX_CONNECTIONS, MAIN_POOL_MAX_CONNECTIONS,
    MIN_POSTGRES_VERSION_NUM, READINESS_PROBE_TIMEOUT, REQUIRED_APP_ROLE,
};
pub use repositories::{
    insert_space, lookup_tenant_by_id, lookup_tenant_by_slug, visible_row_counts, NewSpace,
    VisibleRowCounts, CORE_TABLES, RUNTIME_TABLES,
};
/// Re-exported so server-boundary tests and benchmark examples can execute
/// PostgreSQL diagnostics while production server sources remain SQLx-free.
pub use sqlx;
pub use tenant_tx::{tenant_config_value, PgSystemTenantTx, PgTenantTx};
