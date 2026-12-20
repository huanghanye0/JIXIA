use super::{AllowedWrite, NewOutboxEvent};
use crate::{DbPools, KernelError, PgSystemTenantTx, PgTenantTx};
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{
    AnyEntityId, AuditLogId, ContractError, EntityType, ErrorCode, EventId, EventOperation,
    EventPayload, EventType, PrincipalId, TenantId, UuidString,
};
use jixia_domain_events::{plan_derived_event, EventsError, HostEventRef};
use sqlx::Row;
use std::collections::HashMap;
use std::fmt;

pub(crate) struct ClaimedOutboxRow {
    pub(crate) id_text: String,
    pub(crate) tenant_text: String,
    pub(crate) event_type: String,
    pub(crate) event_version: i32,
    pub(crate) correlation_text: String,
    pub(crate) causation_text: Option<String>,
    pub(crate) hop_count: i16,
    pub(crate) actor_text: Option<String>,
    pub(crate) payload: serde_json::Value,
    pub(crate) status: String,
    pub(crate) attempts: i32,
    pub(crate) available_at: SqlTimestamp,
    pub(crate) dispatched_at: Option<SqlTimestamp>,
    pub(crate) created_at: SqlTimestamp,
}

pub async fn insert_outbox_event(
    conn: &mut sqlx::PgConnection,
    event: NewOutboxEvent<'_>,
) -> Result<EventId, KernelError> {
    let parsed_event_type = EventType::parse(event.event_type)?;
    let parsed_entity_id = AnyEntityId::parse(event.entity_id)?;
    let payload = serde_json::to_value(EventPayload {
        entity_type: event.entity_type,
        entity_id: parsed_entity_id,
        operation: event.operation,
    })
    .map_err(|_| KernelError::Crypto)?;
    let event_id = EventId::new_v7();
    sqlx::query(
        "INSERT INTO core.outbox_events \
         (id, tenant_id, event_type, event_version, correlation_id, hop_count, actor_principal_id, payload) \
         VALUES ($1, $2, $3, 1, $4, 0, $5, $6)",
    )
    .bind(event_id.as_uuid())
    .bind(event.tenant_id.as_uuid())
    .bind(parsed_event_type.as_str())
    .bind(event.correlation_id.as_uuid())
    .bind(event.actor_principal_id.map(|id| id.as_uuid()))
    .bind(payload)
    .execute(&mut *conn)
    .await?;
    Ok(event_id)
}

pub async fn record_allowed_write<D: fmt::Display>(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    actor: PrincipalId,
    write: AllowedWrite<D>,
) -> Result<EventId, KernelError> {
    record_allowed_write_attributed(conn, tenant_id, actor, None, write).await
}

pub async fn record_allowed_write_attributed<D: fmt::Display>(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    actor: PrincipalId,
    delegated_by_principal_id: Option<PrincipalId>,
    write: AllowedWrite<D>,
) -> Result<EventId, KernelError> {
    let event_type = EventType::parse(write.event_type)?;
    let correlation_id = UuidString::new_v7();
    let event_id = insert_outbox_event(
        conn,
        NewOutboxEvent {
            tenant_id,
            event_type: write.event_type,
            entity_type: write.entity_type,
            entity_id: &write.entity_id.to_string(),
            operation: write.operation,
            actor_principal_id: Some(actor),
            correlation_id,
        },
    )
    .await?;
    sqlx::query(
        "INSERT INTO core.audit_logs \
         (id, tenant_id, actor_principal_id, delegated_by_principal_id, action, resource_kind, resource_id, decision, reason_code, correlation_id, event_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'allow', 'authz.allow', $8, $9)",
    )
    .bind(AuditLogId::new_v7().as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(actor.as_uuid())
    .bind(delegated_by_principal_id.map(|id| id.as_uuid()))
    .bind(event_type.as_str())
    .bind(write.resource_kind)
    .bind(write.resource_id)
    .bind(correlation_id.as_uuid())
    .bind(event_id.as_uuid())
    .execute(&mut *conn)
    .await?;
    Ok(event_id)
}

pub async fn enqueue_derived_event(
    tx: &mut PgTenantTx<'_>,
    parent_event_id: EventId,
    event_type: &'static str,
    entity_type: EntityType,
    entity_id: AnyEntityId,
    operation: EventOperation,
    actor_principal_id: Option<PrincipalId>,
) -> Result<EventId, KernelError> {
    let parsed_event_type = EventType::parse(event_type)?;
    let tenant_id = tx.tenant_id();
    let parent: Option<(i16, String, String)> = sqlx::query_as(
        "SELECT hop_count, correlation_id::text, status \
         FROM core.outbox_events \
         WHERE tenant_id = $1::core.jixia_uuidv7 AND id = $2::core.jixia_uuidv7 \
         FOR NO KEY UPDATE",
    )
    .bind(tenant_id.as_uuid())
    .bind(parent_event_id.as_uuid())
    .fetch_optional(tx.executor())
    .await?;
    let (hop_count_raw, correlation_text, parent_status) = match parent {
        Some(row) => row,
        None => {
            return Err(KernelError::Request {
                code: ErrorCode::NotFound,
                detail: "parent outbox event not found",
            })
        }
    };
    let hop_count = u8::try_from(hop_count_raw).map_err(|_| {
        KernelError::Contract(ContractError::InvalidEvent {
            reason: "hop_count out of range",
        })
    })?;
    let correlation_id = UuidString::parse(&correlation_text)?;
    let host = HostEventRef {
        event_id: parent_event_id,
        correlation_id,
        hop_count,
    };
    let plan = match plan_derived_event(&host) {
        Ok(plan) => plan,
        Err(error) => {
            if error.code() == jixia_contracts::error::CODE_INVALID_EVENT {
                sqlx::query(
                    "UPDATE core.outbox_events \
                     SET status = 'dead_letter', dispatched_at = NULL \
                     WHERE tenant_id = $1::core.jixia_uuidv7 \
                       AND id = $2::core.jixia_uuidv7 \
                       AND status = 'pending'",
                )
                .bind(tenant_id.as_uuid())
                .bind(parent_event_id.as_uuid())
                .execute(tx.executor())
                .await?;
                tracing::warn!(
                    event_id = %parent_event_id,
                    tenant_id = %tenant_id,
                    event_type,
                    hop_count,
                    parent_status = %parent_status,
                    reason = "hop_limit_exceeded",
                    "outbox_derived_event_rejected"
                );
                return Err(KernelError::Request {
                    code: ErrorCode::ValidationFailed,
                    detail: "INVALID_EVENT: event hop limit exceeded",
                });
            }
            return match error {
                EventsError::Contract(contract) => Err(KernelError::Contract(contract)),
                other => Err(KernelError::InvalidConfiguration(format!(
                    "derived event plan rejected: {other}"
                ))),
            };
        }
    };
    let payload = serde_json::to_value(EventPayload {
        entity_type,
        entity_id,
        operation,
    })
    .map_err(|_| KernelError::Crypto)?;
    let event_id = EventId::new_v7();
    sqlx::query(
        "INSERT INTO core.outbox_events \
         (id, tenant_id, event_type, event_version, correlation_id, causation_id, hop_count, actor_principal_id, payload) \
         VALUES ($1, $2, $3, 1, $4, $5, $6, $7, $8)",
    )
    .bind(event_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(parsed_event_type.as_str())
    .bind(plan.correlation_id.as_uuid())
    .bind(plan.causation_id.as_uuid())
    .bind(i16::from(plan.hop_count))
    .bind(actor_principal_id.map(|id| id.as_uuid()))
    .bind(payload)
    .execute(tx.executor())
    .await?;
    Ok(event_id)
}

pub(crate) async fn dispatch_tenant_ids(pools: &DbPools) -> Result<Vec<TenantId>, KernelError> {
    let rows: Vec<(String,)> =
        sqlx::query_as("SELECT tenant_id::text FROM runtime.outbox_dispatch_tenants()")
            .fetch_all(pools.main_pool_internal())
            .await?;
    let mut tenants = Vec::with_capacity(rows.len());
    for (tenant_text,) in rows {
        tenants.push(TenantId::parse(&format!("tnt_{tenant_text}"))?);
    }
    Ok(tenants)
}

pub(crate) async fn claim_pending_events(
    tx: &mut PgSystemTenantTx<'_>,
    tenant_id: TenantId,
    limit: u32,
) -> Result<Vec<ClaimedOutboxRow>, KernelError> {
    let limit_value = i64::from(limit);
    let rows = sqlx::query(
        "SELECT id::text AS id_text, tenant_id::text AS tenant_text, event_type, event_version, \
                correlation_id::text AS correlation_text, causation_id::text AS causation_text, \
                hop_count, actor_principal_id::text AS actor_text, payload, status, attempts, \
                available_at, dispatched_at, created_at \
         FROM core.outbox_events \
         WHERE tenant_id = $1::core.jixia_uuidv7 \
           AND status = 'pending' \
           AND available_at <= now() \
         ORDER BY available_at ASC, id ASC \
         LIMIT $2 \
         FOR UPDATE SKIP LOCKED",
    )
    .bind(tenant_id.as_uuid())
    .bind(limit_value)
    .fetch_all(tx.executor())
    .await?;
    let mut claimed = Vec::with_capacity(rows.len());
    for row in rows {
        claimed.push(ClaimedOutboxRow {
            id_text: row.try_get("id_text")?,
            tenant_text: row.try_get("tenant_text")?,
            event_type: row.try_get("event_type")?,
            event_version: row.try_get("event_version")?,
            correlation_text: row.try_get("correlation_text")?,
            causation_text: row.try_get("causation_text")?,
            hop_count: row.try_get("hop_count")?,
            actor_text: row.try_get("actor_text")?,
            payload: row.try_get("payload")?,
            status: row.try_get("status")?,
            attempts: row.try_get("attempts")?,
            available_at: row.try_get("available_at")?,
            dispatched_at: row.try_get("dispatched_at")?,
            created_at: row.try_get("created_at")?,
        });
    }
    Ok(claimed)
}

pub(crate) async fn lookup_actor_kinds(
    tx: &mut PgSystemTenantTx<'_>,
    tenant_id: TenantId,
    actor_texts: &[String],
) -> Result<HashMap<String, String>, KernelError> {
    if actor_texts.is_empty() {
        return Ok(HashMap::new());
    }
    let mut actor_uuids = Vec::with_capacity(actor_texts.len());
    for text in actor_texts {
        let parsed = uuid::Uuid::parse_str(text).map_err(|_| KernelError::Crypto)?;
        if !actor_uuids.contains(&parsed) {
            actor_uuids.push(parsed);
        }
    }
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT id::text, kind FROM core.principals \
         WHERE tenant_id = $1::core.jixia_uuidv7 AND id = ANY($2::uuid[])",
    )
    .bind(tenant_id.as_uuid())
    .bind(actor_uuids)
    .fetch_all(tx.executor())
    .await?;
    Ok(rows.into_iter().collect())
}

pub(crate) async fn mark_event_dispatched(
    tx: &mut PgSystemTenantTx<'_>,
    tenant_id: TenantId,
    event_id: EventId,
    attempts: u32,
) -> Result<u64, KernelError> {
    let attempts_value = i32::try_from(attempts).map_err(|_| KernelError::Crypto)?;
    let result = sqlx::query(
        "UPDATE core.outbox_events \
         SET status = 'dispatched', attempts = $2, dispatched_at = now() \
         WHERE tenant_id = $1::core.jixia_uuidv7 \
           AND id = $3::core.jixia_uuidv7 \
           AND status = 'pending'",
    )
    .bind(tenant_id.as_uuid())
    .bind(attempts_value)
    .bind(event_id.as_uuid())
    .execute(tx.executor())
    .await?;
    Ok(result.rows_affected())
}

pub(crate) async fn mark_event_retry(
    tx: &mut PgSystemTenantTx<'_>,
    tenant_id: TenantId,
    event_id: EventId,
    attempts: u32,
    delay_ms: u64,
) -> Result<u64, KernelError> {
    let attempts_value = i32::try_from(attempts).map_err(|_| KernelError::Crypto)?;
    let delay_value = delay_ms as f64;
    let result = sqlx::query(
        "UPDATE core.outbox_events \
         SET status = 'pending', attempts = $2, \
             available_at = now() + ($3::double precision * interval '1 millisecond'), \
             dispatched_at = NULL \
         WHERE tenant_id = $1::core.jixia_uuidv7 \
           AND id = $4::core.jixia_uuidv7 \
           AND status = 'pending'",
    )
    .bind(tenant_id.as_uuid())
    .bind(attempts_value)
    .bind(delay_value)
    .bind(event_id.as_uuid())
    .execute(tx.executor())
    .await?;
    Ok(result.rows_affected())
}

pub(crate) async fn mark_event_dead_letter(
    tx: &mut PgSystemTenantTx<'_>,
    tenant_id: TenantId,
    event_id: EventId,
    attempts: u32,
) -> Result<u64, KernelError> {
    let attempts_value = i32::try_from(attempts).map_err(|_| KernelError::Crypto)?;
    let result = sqlx::query(
        "UPDATE core.outbox_events \
         SET status = 'dead_letter', attempts = $2, dispatched_at = NULL \
         WHERE tenant_id = $1::core.jixia_uuidv7 \
           AND id = $3::core.jixia_uuidv7 \
           AND status = 'pending'",
    )
    .bind(tenant_id.as_uuid())
    .bind(attempts_value)
    .bind(event_id.as_uuid())
    .execute(tx.executor())
    .await?;
    Ok(result.rows_affected())
}
