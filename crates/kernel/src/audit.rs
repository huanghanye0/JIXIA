use crate::{tenant_config_value, KernelError};
use jixia_contracts::{AuditLogId, TenantId};
use jixia_kernel_boundary::{AuditChannel, DeniedAudit};

const DENIED_AUDIT_RESOURCE_KIND: &str = "authorization";

/// Denied audit sink backed only by the dedicated audit pool.
pub struct PgDeniedAuditSink {
    audit_pool: sqlx::PgPool,
}

impl PgDeniedAuditSink {
    pub(crate) fn new(audit_pool: sqlx::PgPool) -> Self {
        Self { audit_pool }
    }

    pub async fn persist_denied(
        &self,
        tenant_id: TenantId,
        channel: AuditChannel<DeniedAudit>,
    ) -> Result<AuditLogId, KernelError> {
        let record = channel.record().clone();
        let audit_log_id = AuditLogId::new_v7();
        let tenant_value = tenant_config_value(tenant_id);
        let mut tx = self.audit_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(&tenant_value)
            .execute(&mut *tx)
            .await?;
        let observed: Option<String> =
            sqlx::query_scalar("SELECT NULLIF(current_setting('app.current_tenant_id', true), '')")
                .fetch_one(&mut *tx)
                .await?;
        if observed.as_deref() != Some(tenant_value.as_str()) {
            return Err(KernelError::TenantBindingMismatch {
                expected: tenant_value,
                found: observed,
            });
        }
        sqlx::query(
            "INSERT INTO core.audit_logs \
             (id, tenant_id, action, resource_kind, decision, reason_code, correlation_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(audit_log_id.as_uuid())
        .bind(tenant_id.as_uuid())
        .bind(record.action.as_str())
        .bind(DENIED_AUDIT_RESOURCE_KIND)
        .bind("deny")
        .bind(record.reason_code.as_str())
        .bind(record.correlation_id.as_uuid())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(audit_log_id)
    }
}
