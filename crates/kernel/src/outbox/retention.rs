use super::ShutdownSignal;
use crate::{DbPools, KernelError};
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::TenantId;
use jixia_domain_events::OUTBOX_DISPATCHED_RETENTION_DAYS;
use jixia_kernel_boundary::{SystemContext, SystemPurpose};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RetentionReport {
    pub tenants_scanned: u32,
    pub deleted: u64,
}

pub(crate) async fn run_retention_pass(
    pools: &DbPools,
    mut shutdown: Option<&mut ShutdownSignal>,
) -> Result<RetentionReport, KernelError> {
    let retention_days = i32::try_from(OUTBOX_DISPATCHED_RETENTION_DAYS).map_err(|_| {
        KernelError::InvalidConfiguration("outbox retention days out of range".to_owned())
    })?;
    let cutoff: SqlTimestamp = sqlx::query_scalar("SELECT now() - make_interval(days => $1)")
        .bind(retention_days)
        .fetch_one(pools.main_pool_internal())
        .await?;
    let tenant_rows: Vec<(String,)> =
        sqlx::query_as("SELECT tenant_id::text FROM runtime.outbox_retention_tenants($1)")
            .bind(cutoff)
            .fetch_all(pools.main_pool_internal())
            .await?;
    let mut report = RetentionReport::default();
    let mut first_error: Option<KernelError> = None;
    for (tenant_text,) in tenant_rows {
        if shutdown
            .as_deref_mut()
            .is_some_and(ShutdownSignal::is_complete)
        {
            break;
        }
        let tenant_id = TenantId::parse(&format!("tnt_{tenant_text}"))?;
        report.tenants_scanned = report.tenants_scanned.saturating_add(1);
        match prune_tenant(pools, tenant_id, cutoff).await {
            Ok(deleted) => {
                report.deleted = report.deleted.saturating_add(deleted);
            }
            Err(error) => {
                tracing::error!(
                    tenant_id = %tenant_id,
                    error = %error,
                    "outbox_retention_tenant_failed"
                );
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
    }
    if let Some(error) = first_error {
        return Err(error);
    }
    Ok(report)
}

async fn prune_tenant(
    pools: &DbPools,
    tenant_id: TenantId,
    cutoff: SqlTimestamp,
) -> Result<u64, KernelError> {
    let mut tx = pools
        .begin_system_tenant_tx(SystemContext::new(SystemPurpose::OutboxDispatch), tenant_id)
        .await?;
    let query_result: Result<i64, KernelError> =
        sqlx::query_scalar("SELECT runtime.prune_dispatched_outbox($1::core.jixia_uuidv7, $2)")
            .bind(tenant_id.as_uuid())
            .bind(cutoff)
            .fetch_one(tx.executor())
            .await
            .map_err(KernelError::from);
    match query_result {
        Ok(deleted) if deleted >= 0 => {
            let converted = u64::try_from(deleted).map_err(|_| KernelError::Crypto)?;
            tx.commit().await?;
            Ok(converted)
        }
        Ok(_) => {
            tx.rollback().await?;
            Err(KernelError::Crypto)
        }
        Err(error) => {
            tx.rollback().await?;
            Err(error)
        }
    }
}
