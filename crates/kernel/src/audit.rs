use crate::{tenant_config_value, KernelError};
use jixia_contracts::{AuditLogId, PrincipalId, TenantId, UuidString};
use jixia_kernel_boundary::{AuditChannel, DeniedAudit};

const DENIED_AUDIT_RESOURCE_KIND: &str = "authorization";

pub struct DeniedActionAudit<'a> {
    pub action: &'a str,
    pub resource_kind: &'a str,
    pub resource_id: Option<uuid::Uuid>,
    pub reason_code: &'a str,
}

struct DeniedRecord<'a> {
    tenant_id: TenantId,
    actor_principal_id: Option<PrincipalId>,
    audit: DeniedActionAudit<'a>,
    correlation_id: UuidString,
}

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
        self.write(DeniedRecord {
            tenant_id,
            actor_principal_id: None,
            audit: DeniedActionAudit {
                action: record.action.as_str(),
                resource_kind: DENIED_AUDIT_RESOURCE_KIND,
                resource_id: None,
                reason_code: record.reason_code.as_str(),
            },
            correlation_id: record.correlation_id,
        })
        .await
    }

    pub async fn persist_denied_action(
        &self,
        tenant_id: TenantId,
        actor_principal_id: Option<PrincipalId>,
        audit: DeniedActionAudit<'_>,
        correlation_id: UuidString,
    ) -> Result<AuditLogId, KernelError> {
        self.write(DeniedRecord {
            tenant_id,
            actor_principal_id,
            audit,
            correlation_id,
        })
        .await
    }

    async fn write(&self, record: DeniedRecord<'_>) -> Result<AuditLogId, KernelError> {
        let audit_log_id = AuditLogId::new_v7();
        let tenant_value = tenant_config_value(record.tenant_id);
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
             (id, tenant_id, actor_principal_id, action, resource_kind, resource_id, decision, reason_code, correlation_id) \
             VALUES ($1, $2, $3, $4, $5, $6, 'deny', $7, $8)",
        )
        .bind(audit_log_id.as_uuid())
        .bind(record.tenant_id.as_uuid())
        .bind(record.actor_principal_id.map(|id| id.as_uuid()))
        .bind(record.audit.action)
        .bind(record.audit.resource_kind)
        .bind(record.audit.resource_id)
        .bind(record.audit.reason_code)
        .bind(record.correlation_id.as_uuid())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(audit_log_id)
    }
}
