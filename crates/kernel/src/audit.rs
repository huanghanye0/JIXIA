use crate::outbox::{insert_outbox_event, NewOutboxEvent, EVENT_APPROVAL_REQUEST_CREATED};
use crate::{tenant_config_value, KernelError};
use jixia_contracts::{
    ApprovalRequestId, AuditLogId, EntityType, EventOperation, PrincipalId, SpaceId, TenantId,
    UuidString,
};
use jixia_kernel_boundary::{AuditChannel, DeniedAudit};
use sqlx::{PgConnection, Postgres, Transaction};

const DENIED_AUDIT_RESOURCE_KIND: &str = "authorization";

pub struct DeniedActionAudit<'a> {
    pub action: &'a str,
    pub resource_kind: &'a str,
    pub resource_id: Option<uuid::Uuid>,
    pub reason_code: &'a str,
}

pub struct GovernanceDenyAudit<'a> {
    pub action: &'a str,
    pub resource_kind: &'a str,
    pub resource_id: Option<uuid::Uuid>,
    pub reason_code: &'a str,
    pub delegated_by_principal_id: Option<PrincipalId>,
}

pub struct RequireApprovalAudit<'a> {
    pub action: &'a str,
    pub resource_kind: &'a str,
    pub resource_id: Option<uuid::Uuid>,
    pub capability_id: &'a str,
    pub reason_code: &'a str,
    pub requester_principal_id: PrincipalId,
    pub delegated_by_principal_id: Option<PrincipalId>,
    pub space_id: Option<SpaceId>,
    pub correlation_id: UuidString,
}

struct DeniedRecord<'a> {
    tenant_id: TenantId,
    actor_principal_id: Option<PrincipalId>,
    audit: GovernanceDenyAudit<'a>,
    correlation_id: UuidString,
}

async fn bind_audit_tenant(
    tx: &mut Transaction<'_, Postgres>,
    tenant_id: TenantId,
) -> Result<(), KernelError> {
    let tenant_value = tenant_config_value(tenant_id);
    sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
        .bind(&tenant_value)
        .execute(&mut **tx)
        .await?;
    let observed: Option<String> =
        sqlx::query_scalar("SELECT NULLIF(current_setting('app.current_tenant_id', true), '')")
            .fetch_one(&mut **tx)
            .await?;
    if observed.as_deref() != Some(tenant_value.as_str()) {
        return Err(KernelError::TenantBindingMismatch {
            expected: tenant_value,
            found: observed,
        });
    }
    Ok(())
}

struct AuditRowInput<'a> {
    tenant_id: TenantId,
    actor_principal_id: Option<PrincipalId>,
    delegated_by_principal_id: Option<PrincipalId>,
    action: &'a str,
    resource_kind: &'a str,
    resource_id: Option<uuid::Uuid>,
    decision: &'static str,
    reason_code: &'a str,
    correlation_id: UuidString,
    event_id: Option<uuid::Uuid>,
}

async fn write_audit_row(
    conn: &mut PgConnection,
    row: AuditRowInput<'_>,
) -> Result<AuditLogId, KernelError> {
    let audit_log_id = AuditLogId::new_v7();
    sqlx::query(
        "INSERT INTO core.audit_logs \
         (id, tenant_id, actor_principal_id, delegated_by_principal_id, action, resource_kind, resource_id, decision, reason_code, correlation_id, event_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(audit_log_id.as_uuid())
    .bind(row.tenant_id.as_uuid())
    .bind(row.actor_principal_id.map(|id| id.as_uuid()))
    .bind(row.delegated_by_principal_id.map(|id| id.as_uuid()))
    .bind(row.action)
    .bind(row.resource_kind)
    .bind(row.resource_id)
    .bind(row.decision)
    .bind(row.reason_code)
    .bind(row.correlation_id.as_uuid())
    .bind(row.event_id)
    .execute(&mut *conn)
    .await?;
    Ok(audit_log_id)
}

/// Governance audit sink backed only by the dedicated audit pool.
pub struct PgGovernanceAuditSink {
    audit_pool: sqlx::PgPool,
}

impl PgGovernanceAuditSink {
    pub(crate) fn new(audit_pool: sqlx::PgPool) -> Self {
        Self { audit_pool }
    }

    pub async fn persist_governance_deny(
        &self,
        tenant_id: TenantId,
        actor_principal_id: Option<PrincipalId>,
        audit: GovernanceDenyAudit<'_>,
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

    pub async fn persist_require_approval(
        &self,
        tenant_id: TenantId,
        audit: RequireApprovalAudit<'_>,
    ) -> Result<ApprovalRequestId, KernelError> {
        let approval_request_id = ApprovalRequestId::new_v7();
        let mut tx = self.audit_pool.begin().await?;
        bind_audit_tenant(&mut tx, tenant_id).await?;

        let space_id = match audit.space_id {
            Some(space_id) => {
                let exists: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM core.spaces WHERE tenant_id=$1 AND id=$2)",
                )
                .bind(tenant_id.as_uuid())
                .bind(space_id.as_uuid())
                .fetch_one(&mut *tx)
                .await?;
                if exists {
                    Some(space_id.as_uuid())
                } else {
                    None
                }
            }
            None => None,
        };
        let resource_id = if audit.resource_kind == jixia_domain_audit::RESOURCE_KIND_RESOURCE {
            match audit.resource_id {
                Some(resource_id) => {
                    let exists: bool = sqlx::query_scalar(
                        "SELECT EXISTS (SELECT 1 FROM core.resources WHERE tenant_id=$1 AND id=$2)",
                    )
                    .bind(tenant_id.as_uuid())
                    .bind(resource_id)
                    .fetch_one(&mut *tx)
                    .await?;
                    if exists {
                        Some(resource_id)
                    } else {
                        None
                    }
                }
                None => None,
            }
        } else {
            None
        };
        sqlx::query(
            "INSERT INTO runtime.approval_requests \
             (id, tenant_id, requester_principal_id, capability_id, space_id, resource_id, status, reason_code, correlation_id) \
             VALUES ($1, $2, $3, $4, $5, $6, 'pending', $7, $8)",
        )
        .bind(approval_request_id.as_uuid())
        .bind(tenant_id.as_uuid())
        .bind(audit.requester_principal_id.as_uuid())
        .bind(audit.capability_id)
        .bind(space_id)
        .bind(resource_id)
        .bind(audit.reason_code)
        .bind(audit.correlation_id.as_uuid())
        .execute(&mut *tx)
        .await?;

        let event_id = insert_outbox_event(
            &mut tx,
            NewOutboxEvent {
                tenant_id,
                event_type: EVENT_APPROVAL_REQUEST_CREATED,
                entity_type: EntityType::ApprovalRequest,
                entity_id: &approval_request_id.to_string(),
                operation: EventOperation::Created,
                actor_principal_id: Some(audit.requester_principal_id),
                correlation_id: audit.correlation_id,
            },
        )
        .await?;

        write_audit_row(
            &mut tx,
            AuditRowInput {
                tenant_id,
                actor_principal_id: Some(audit.requester_principal_id),
                delegated_by_principal_id: audit.delegated_by_principal_id,
                action: audit.action,
                resource_kind: audit.resource_kind,
                resource_id: audit.resource_id,
                decision: "require_approval",
                reason_code: audit.reason_code,
                correlation_id: audit.correlation_id,
                event_id: Some(event_id.as_uuid()),
            },
        )
        .await?;
        tx.commit().await?;
        Ok(approval_request_id)
    }

    async fn write(&self, record: DeniedRecord<'_>) -> Result<AuditLogId, KernelError> {
        let mut tx = self.audit_pool.begin().await?;
        bind_audit_tenant(&mut tx, record.tenant_id).await?;
        let audit_log_id = write_audit_row(
            &mut tx,
            AuditRowInput {
                tenant_id: record.tenant_id,
                actor_principal_id: record.actor_principal_id,
                delegated_by_principal_id: record.audit.delegated_by_principal_id,
                action: record.audit.action,
                resource_kind: record.audit.resource_kind,
                resource_id: record.audit.resource_id,
                decision: "deny",
                reason_code: record.audit.reason_code,
                correlation_id: record.correlation_id,
                event_id: None,
            },
        )
        .await?;
        tx.commit().await?;
        Ok(audit_log_id)
    }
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
            audit: GovernanceDenyAudit {
                action: record.action.as_str(),
                resource_kind: DENIED_AUDIT_RESOURCE_KIND,
                resource_id: None,
                reason_code: record.reason_code.as_str(),
                delegated_by_principal_id: None,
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
            audit: GovernanceDenyAudit {
                action: audit.action,
                resource_kind: audit.resource_kind,
                resource_id: audit.resource_id,
                reason_code: audit.reason_code,
                delegated_by_principal_id: None,
            },
            correlation_id,
        })
        .await
    }

    async fn write(&self, record: DeniedRecord<'_>) -> Result<AuditLogId, KernelError> {
        PgGovernanceAuditSink::new(self.audit_pool.clone())
            .write(record)
            .await
    }
}
