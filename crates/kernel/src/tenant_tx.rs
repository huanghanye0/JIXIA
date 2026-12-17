use crate::MainTx;
use crate::{DbPools, KernelError};
use jixia_contracts::{PrincipalId, TenantId};
use jixia_kernel_boundary::{SystemContext, TenantContext};

/// System-authorized tenant transaction without a fabricated principal.
///
/// ```compile_fail
/// use jixia_kernel::PgSystemTenantTx;
/// use jixia_kernel_boundary::SystemContext;
/// use jixia_contracts::TenantId;
/// use sqlx::{Transaction, Postgres};
/// fn forge(tx: Transaction<'static, Postgres>, system: SystemContext, tenant_id: TenantId) {
///     let _ = PgSystemTenantTx { tx, system, tenant_id };
/// }
/// ```
pub struct PgSystemTenantTx<'pool> {
    tx: sqlx::Transaction<'pool, sqlx::Postgres>,
    system: SystemContext,
    tenant_id: TenantId,
}

impl<'pool> PgSystemTenantTx<'pool> {
    pub async fn begin(
        pools: &'pool DbPools,
        system: SystemContext,
        tenant_id: TenantId,
    ) -> Result<Self, KernelError> {
        Self::bind(pools.begin_main_tx().await?, system, tenant_id).await
    }
    pub(crate) async fn bind(
        main: MainTx<'pool>,
        system: SystemContext,
        tenant_id: TenantId,
    ) -> Result<Self, KernelError> {
        let mut tx = main.tx;
        set_tenant(&mut tx, &tenant_config_value(tenant_id)).await?;
        Ok(Self {
            tx,
            system,
            tenant_id,
        })
    }
    pub const fn tenant_id(&self) -> TenantId {
        self.tenant_id
    }
    pub const fn system(&self) -> &SystemContext {
        &self.system
    }
    pub(crate) fn executor(&mut self) -> &mut sqlx::PgConnection {
        &mut self.tx
    }
    pub async fn commit(self) -> Result<(), KernelError> {
        self.tx.commit().await?;
        Ok(())
    }
    pub async fn rollback(self) -> Result<(), KernelError> {
        self.tx.rollback().await?;
        Ok(())
    }
    pub(crate) async fn into_unbound(mut self) -> Result<MainTx<'pool>, KernelError> {
        set_tenant(&mut self.tx, "").await?;
        Ok(MainTx { tx: self.tx })
    }
}

async fn set_tenant(conn: &mut sqlx::PgConnection, expected: &str) -> Result<(), KernelError> {
    sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
        .bind(expected)
        .execute(&mut *conn)
        .await?;
    let observed: String =
        sqlx::query_scalar("SELECT coalesce(current_setting('app.current_tenant_id', true), '')")
            .fetch_one(conn)
            .await?;
    if observed != expected {
        return Err(KernelError::TenantBindingMismatch {
            expected: expected.to_owned(),
            found: Some(observed),
        });
    }
    Ok(())
}

/// Canonical UUIDv7 text value bound to `app.current_tenant_id`.
pub fn tenant_config_value(tenant_id: TenantId) -> String {
    tenant_id.as_uuid().to_string()
}

/// Tenant-scoped transaction typestate. Fields are private and the only
/// constructor binds and verifies the transaction-local tenant setting.
///
/// ```compile_fail
/// use jixia_contracts::{PrincipalId, PrincipalKind, TenantId};
/// use jixia_kernel::PgTenantTx;
/// use jixia_kernel_boundary::TenantContext;
/// use sqlx::{Postgres, Transaction};
///
/// fn forge(tx: Transaction<'static, Postgres>, context: TenantContext) {
///     let _ = PgTenantTx { tx, context };
/// }
/// ```
pub struct PgTenantTx<'pool> {
    tx: sqlx::Transaction<'pool, sqlx::Postgres>,
    context: TenantContext,
}

impl<'pool> PgTenantTx<'pool> {
    pub async fn begin(pools: &'pool DbPools, context: TenantContext) -> Result<Self, KernelError> {
        let mut tx = pools.main_pool.begin().await?;
        let expected = tenant_config_value(context.tenant_id());
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(&expected)
            .execute(&mut *tx)
            .await?;
        let observed: Option<String> =
            sqlx::query_scalar("SELECT NULLIF(current_setting('app.current_tenant_id', true), '')")
                .fetch_one(&mut *tx)
                .await?;
        if observed.as_deref() != Some(expected.as_str()) {
            return Err(KernelError::TenantBindingMismatch {
                expected,
                found: observed,
            });
        }
        Ok(Self { tx, context })
    }

    pub const fn context(&self) -> &TenantContext {
        &self.context
    }

    pub const fn tenant_id(&self) -> TenantId {
        self.context.tenant_id()
    }

    pub const fn actor_principal_id(&self) -> PrincipalId {
        self.context.actor_principal_id()
    }

    pub(crate) fn executor(&mut self) -> &mut sqlx::PgConnection {
        &mut self.tx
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
