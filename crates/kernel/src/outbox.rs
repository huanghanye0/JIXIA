use crate::KernelError;
use jixia_contracts::{
    AnyEntityId, AuditLogId, EntityType, EventId, EventOperation, EventPayload, EventType,
    PrincipalId, TenantId, UuidString,
};
use std::fmt;

pub const EVENT_TENANT_UPDATED: &str = "tenant.updated";
pub const EVENT_ORGANIZATION_CREATED: &str = "organization.created";
pub const EVENT_ORGANIZATION_UPDATED: &str = "organization.updated";
pub const EVENT_ORGANIZATION_TRANSITIONED: &str = "organization.transitioned";
pub const EVENT_PRINCIPAL_CREATED: &str = "principal.created";
pub const EVENT_PRINCIPAL_UPDATED: &str = "principal.updated";
pub const EVENT_PRINCIPAL_TRANSITIONED: &str = "principal.transitioned";
pub const EVENT_CREDENTIAL_CREATED: &str = "credential.created";
pub const EVENT_CREDENTIAL_REVOKED: &str = "credential.revoked";
pub const EVENT_SPACE_CREATED: &str = "space.created";
pub const EVENT_SPACE_UPDATED: &str = "space.updated";
pub const EVENT_SPACE_TRANSITIONED: &str = "space.transitioned";
pub const EVENT_SPACE_POLICY_CREATED: &str = "space_policy.created";
pub const EVENT_SPACE_POLICY_UPDATED: &str = "space_policy.updated";
pub const EVENT_SPACE_CONFIGURATION_UPDATED: &str = "space_configuration.updated";
pub const EVENT_ORGANIZATION_MEMBERSHIP_CREATED: &str = "organization_membership.created";
pub const EVENT_ORGANIZATION_MEMBERSHIP_UPDATED: &str = "organization_membership.updated";
pub const EVENT_ORGANIZATION_MEMBERSHIP_TRANSITIONED: &str = "organization_membership.transitioned";
pub const EVENT_SPACE_MEMBERSHIP_CREATED: &str = "space_membership.created";
pub const EVENT_SPACE_MEMBERSHIP_TRANSITIONED: &str = "space_membership.transitioned";
pub const EVENT_ROLE_CREATED: &str = "role.created";
pub const EVENT_ROLE_UPDATED: &str = "role.updated";
pub const EVENT_PERMISSION_CREATED: &str = "permission.created";
pub const EVENT_ROLE_PERMISSION_CREATED: &str = "role_permission.created";
pub const EVENT_ROLE_PERMISSION_DELETED: &str = "role_permission.deleted";
pub const EVENT_ROLE_ASSIGNMENT_CREATED: &str = "role_assignment.created";
pub const EVENT_DELEGATION_GRANT_CREATED: &str = "delegation_grant.created";
pub const EVENT_DELEGATION_GRANT_REVOKED: &str = "delegation_grant.revoked";
pub const EVENT_RESOURCE_CREATED: &str = "resource.created";
pub const EVENT_APPROVAL_REQUEST_CREATED: &str = "approval_request.created";

pub struct AllowedWrite<D: fmt::Display> {
    pub event_type: &'static str,
    pub entity_type: EntityType,
    pub entity_id: D,
    pub operation: EventOperation,
    pub resource_kind: &'static str,
    pub resource_id: uuid::Uuid,
}

pub struct NewOutboxEvent<'a> {
    pub tenant_id: TenantId,
    pub event_type: &'static str,
    pub entity_type: EntityType,
    pub entity_id: &'a str,
    pub operation: EventOperation,
    pub actor_principal_id: Option<PrincipalId>,
    pub correlation_id: UuidString,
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
