use crate::audit::{PgDeniedAuditSink, PgGovernanceAuditSink};
use crate::tenant_tx::{PgSystemTenantTx, PgTenantTx};
use crate::KernelError;
use jixia_contracts::{PrincipalId, TenantId};
use jixia_kernel_boundary::SystemContext;
use jixia_kernel_boundary::TenantContext;
use sqlx::postgres::PgConnectOptions;
use sqlx::postgres::PgPoolOptions;
use sqlx::ConnectOptions;
use sqlx::{PgPool, Postgres};
use std::str::FromStr;
use std::time::Duration;

pub const MAIN_POOL_MAX_CONNECTIONS: u32 = 10;
pub const AUDIT_POOL_MAX_CONNECTIONS: u32 = 4;
pub const MIN_POSTGRES_VERSION_NUM: i32 = 190_000;
pub const REQUIRED_APP_ROLE: &str = "jixia_app";
pub const READINESS_PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeHealth {
    pub server_version_num: i32,
}

pub struct DbPools {
    pub(crate) main_pool: PgPool,
    pub(crate) audit_pool: PgPool,
}

impl DbPools {
    pub async fn connect(
        main_database_url: &str,
        audit_database_url: &str,
    ) -> Result<Self, KernelError> {
        let main_pool = connect_pool(main_database_url, MAIN_POOL_MAX_CONNECTIONS).await?;
        let audit_pool = match connect_pool(audit_database_url, AUDIT_POOL_MAX_CONNECTIONS).await {
            Ok(pool) => pool,
            Err(error) => {
                main_pool.close().await;
                return Err(error);
            }
        };
        if let Err(error) = verify_role_and_version(&main_pool, "main").await {
            main_pool.close().await;
            audit_pool.close().await;
            return Err(error);
        }
        if let Err(error) = verify_role_and_version(&audit_pool, "audit").await {
            main_pool.close().await;
            audit_pool.close().await;
            return Err(error);
        }
        Ok(Self {
            main_pool,
            audit_pool,
        })
    }

    pub(crate) fn main_pool_internal(&self) -> &PgPool {
        &self.main_pool
    }

    pub const fn main_pool_capacity(&self) -> u32 {
        MAIN_POOL_MAX_CONNECTIONS
    }

    pub const fn audit_pool_capacity(&self) -> u32 {
        AUDIT_POOL_MAX_CONNECTIONS
    }

    pub async fn check_ready(&self) -> Result<RuntimeHealth, KernelError> {
        match sqlx::__rt::timeout(READINESS_PROBE_TIMEOUT, self.check_ready_inner()).await {
            Ok(result) => result,
            Err(_) => Err(KernelError::ReadinessTimeout),
        }
    }

    async fn check_ready_inner(&self) -> Result<RuntimeHealth, KernelError> {
        let main = verify_role_and_version(&self.main_pool, "main").await?;
        let audit = verify_role_and_version(&self.audit_pool, "audit").await?;
        if audit.server_version_num < MIN_POSTGRES_VERSION_NUM {
            return Err(KernelError::UnsupportedPostgresVersion {
                found: audit.server_version_num,
            });
        }
        Ok(main)
    }

    pub async fn close(&self) {
        self.main_pool.close().await;
        self.audit_pool.close().await;
    }

    pub async fn begin_main_tx(&self) -> Result<MainTx<'_>, KernelError> {
        let tx = self.main_pool.begin().await?;
        Ok(MainTx { tx })
    }

    pub async fn begin_tenant_tx(
        &self,
        context: TenantContext,
    ) -> Result<PgTenantTx<'_>, KernelError> {
        PgTenantTx::begin(self, context).await
    }

    pub async fn begin_system_tenant_creation_tx(
        &self,
        tenant_id: TenantId,
        initial_admin_principal_id: PrincipalId,
    ) -> Result<PgTenantTx<'_>, KernelError> {
        let context = TenantContext::new(tenant_id, initial_admin_principal_id);
        PgTenantTx::begin(self, context).await
    }

    pub async fn begin_system_tenant_tx(
        &self,
        system: SystemContext,
        tenant_id: TenantId,
    ) -> Result<PgSystemTenantTx<'_>, KernelError> {
        PgSystemTenantTx::begin(self, system, tenant_id).await
    }

    pub fn denied_audit_sink(&self) -> PgDeniedAuditSink {
        PgDeniedAuditSink::new(self.audit_pool.clone())
    }

    pub fn governance_audit_sink(&self) -> PgGovernanceAuditSink {
        PgGovernanceAuditSink::new(self.audit_pool.clone())
    }

    /// Acquires every connection in the main pool simultaneously and checks
    /// that no transaction-local tenant setting survived pooling.
    pub async fn main_pool_has_tenant_residue(&self) -> Result<bool, KernelError> {
        let mut guards = Vec::with_capacity(MAIN_POOL_MAX_CONNECTIONS as usize);
        for _ in 0..MAIN_POOL_MAX_CONNECTIONS {
            guards.push(self.begin_main_tx().await?);
        }
        for guard in &mut guards {
            if guard.session_tenant_setting().await?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

pub struct MainTx<'pool> {
    pub(crate) tx: sqlx::Transaction<'pool, Postgres>,
}

impl<'pool> MainTx<'pool> {
    pub async fn session_tenant_setting(&mut self) -> Result<Option<String>, KernelError> {
        let setting: Option<String> =
            sqlx::query_scalar("SELECT NULLIF(current_setting('app.current_tenant_id', true), '')")
                .fetch_one(&mut *self.tx)
                .await?;
        Ok(setting)
    }

    pub async fn commit(self) -> Result<(), KernelError> {
        self.tx.commit().await?;
        Ok(())
    }

    pub async fn rollback(self) -> Result<(), KernelError> {
        self.tx.rollback().await?;
        Ok(())
    }
}

async fn connect_pool(database_url: &str, max_connections: u32) -> Result<PgPool, KernelError> {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect_with(PgConnectOptions::from_str(database_url)?.disable_statement_logging())
        .await
        .map_err(KernelError::from)
}

async fn verify_role_and_version(
    pool: &PgPool,
    component: &'static str,
) -> Result<RuntimeHealth, KernelError> {
    let row: (String, i32, bool, bool) = sqlx::query_as(
        "SELECT current_user::text, \
                current_setting('server_version_num')::int, \
                r.rolsuper, \
                r.rolbypassrls \
         FROM pg_roles AS r \
         WHERE r.rolname = current_user",
    )
    .fetch_one(pool)
    .await?;
    let (role, server_version_num, rolsuper, rolbypassrls) = row;
    if server_version_num < MIN_POSTGRES_VERSION_NUM {
        return Err(KernelError::UnsupportedPostgresVersion {
            found: server_version_num,
        });
    }
    if role != REQUIRED_APP_ROLE {
        return Err(KernelError::RolePolicyViolation {
            detail: format!(
                "{component} pool connected as role {role}; required least-privilege role {REQUIRED_APP_ROLE}"
            ),
        });
    }
    if rolsuper || rolbypassrls {
        return Err(KernelError::RolePolicyViolation {
            detail: format!(
                "{component} pool role {REQUIRED_APP_ROLE} must be NOSUPERUSER and NOBYPASSRLS"
            ),
        });
    }
    Ok(RuntimeHealth { server_version_num })
}
