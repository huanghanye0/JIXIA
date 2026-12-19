use crate::auth::storage::lock_organization_status_for_share;
use crate::auth::{decode, encode, AuthService, AuthenticatedSession};
use crate::idempotency::{persist, replay, IdempotencyRequest, StoredResponse};
use crate::locks::acquire_resource_lock;
use crate::outbox::{record_allowed_write_attributed, AllowedWrite, EVENT_RESOURCE_CREATED};
use crate::pdp::{
    builtin_capability, evaluate_pdp, now_from_db, write_governance_deny, write_require_approval,
    GovernanceDenyRequest, NewApprovalAudit, PrincipalSnapshot,
};
use crate::records::{parse_space_status_kernel, resource_from_row};
use crate::{DbPools, KernelError};
use jixia_contracts::{
    CursorEntity, Decision, EntityType, ErrorCode, EventOperation, KeysetCursor, ListResponse,
    OrganizationId, OrganizationStatus, PageLimit, Resource, ResourceCreateRequest, ResourceId,
    ResourceResolveRequest, ResourceScope, ResourceStatus, ScopeKind, SpaceId, SpaceStatus,
    TenantId,
};
use jixia_domain_authz::catalog::{RESOURCE_REGISTRY_MANAGE, RESOURCE_REGISTRY_READ};
use jixia_domain_identity::{parse_organization_status, IdempotencyMethod, IdempotencyScope};
use jixia_domain_resources::{
    scope_kind_as_str, validate_display_name, validate_resource_scope_fields,
};

const ROUTE_RESOURCES: &str = "/api/v1/resources";

fn validation_failed(detail: &'static str) -> KernelError {
    KernelError::Request {
        code: ErrorCode::ValidationFailed,
        detail,
    }
}

fn not_found(detail: &'static str) -> KernelError {
    KernelError::Request {
        code: ErrorCode::NotFound,
        detail,
    }
}

fn conflict(detail: &'static str) -> KernelError {
    KernelError::Request {
        code: ErrorCode::Conflict,
        detail,
    }
}

fn forbidden(detail: &'static str) -> KernelError {
    KernelError::Request {
        code: ErrorCode::Forbidden,
        detail,
    }
}

fn resource_scope_of(resource: &Resource) -> Result<ResourceScope, KernelError> {
    jixia_domain_resources::resource_scope_from_parts(
        resource.tenant_id,
        resource.resource_scope,
        resource.organization_id,
        resource.space_id,
    )
    .map_err(|_| KernelError::Crypto)
}

async fn find_resource(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    resource_id: ResourceId,
) -> Result<Option<Resource>, KernelError> {
    let row = sqlx::query(
        "SELECT r.id::text AS id_text, r.tenant_id::text AS tenant_text, r.resource_kind, \
                r.resource_scope, r.organization_id::text AS organization_text, \
                r.space_id::text AS space_text, r.display_name, r.status, \
                r.created_at, r.updated_at \
         FROM core.resources r WHERE r.tenant_id=$1 AND r.id=$2",
    )
    .bind(tenant_id.as_uuid())
    .bind(resource_id.as_uuid())
    .fetch_optional(&mut *conn)
    .await?;
    row.as_ref().map(resource_from_row).transpose()
}

async fn find_space_status(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
) -> Result<Option<SpaceStatus>, KernelError> {
    let raw: Option<String> =
        sqlx::query_scalar("SELECT status FROM core.spaces WHERE tenant_id=$1 AND id=$2")
            .bind(tenant_id.as_uuid())
            .bind(space_id.as_uuid())
            .fetch_optional(&mut *conn)
            .await?;
    match raw {
        Some(value) => Ok(Some(parse_space_status_kernel(&value)?)),
        None => Ok(None),
    }
}

async fn lock_space_scope_for_share(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
) -> Result<Option<(OrganizationId, SpaceStatus)>, KernelError> {
    let row = sqlx::query(
        "SELECT organization_id::text AS organization_text, status \
         FROM core.spaces WHERE tenant_id=$1 AND id=$2 FOR SHARE",
    )
    .bind(tenant_id.as_uuid())
    .bind(space_id.as_uuid())
    .fetch_optional(&mut *conn)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    use sqlx::Row;
    let organization_text: String = row.try_get("organization_text")?;
    let organization_id = OrganizationId::parse(&format!("org_{organization_text}"))
        .map_err(|_| KernelError::Crypto)?;
    let status = parse_space_status_kernel(&row.try_get::<String, _>("status")?)?;
    Ok(Some((organization_id, status)))
}

async fn organization_status(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    organization_id: OrganizationId,
) -> Result<Option<OrganizationStatus>, KernelError> {
    let raw: Option<String> =
        sqlx::query_scalar("SELECT status FROM core.organizations WHERE tenant_id=$1 AND id=$2")
            .bind(tenant_id.as_uuid())
            .bind(organization_id.as_uuid())
            .fetch_optional(&mut *conn)
            .await?;
    match raw {
        Some(value) => Ok(Some(
            parse_organization_status(&value).map_err(|_| KernelError::Crypto)?,
        )),
        None => Ok(None),
    }
}

async fn resolve_create_scope(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    request: &ResourceCreateRequest,
) -> Result<ResourceScope, KernelError> {
    match request.resource_scope {
        ScopeKind::Tenant => Ok(ResourceScope::Tenant { tenant_id }),
        ScopeKind::Organization => {
            let organization_id = request
                .organization_id
                .ok_or_else(|| validation_failed("organization_id is required"))?;
            let status = organization_status(&mut *conn, tenant_id, organization_id)
                .await?
                .ok_or_else(|| not_found("organization not found"))?;
            if status == OrganizationStatus::Archived {
                return Err(conflict(
                    "archived organization cannot receive new resources",
                ));
            }
            Ok(ResourceScope::Organization {
                tenant_id,
                organization_id,
            })
        }
        ScopeKind::Space => {
            let organization_id = request
                .organization_id
                .ok_or_else(|| validation_failed("organization_id is required"))?;
            let space_id = request
                .space_id
                .ok_or_else(|| validation_failed("space_id is required"))?;
            let status = organization_status(&mut *conn, tenant_id, organization_id)
                .await?
                .ok_or_else(|| not_found("organization not found"))?;
            if status == OrganizationStatus::Archived {
                return Err(conflict(
                    "archived organization cannot receive new resources",
                ));
            }
            let row = sqlx::query(
                "SELECT organization_id::text AS organization_text, status \
                 FROM core.spaces WHERE tenant_id=$1 AND id=$2",
            )
            .bind(tenant_id.as_uuid())
            .bind(space_id.as_uuid())
            .fetch_optional(&mut *conn)
            .await?;
            let Some(row) = row else {
                return Err(not_found("space not found"));
            };
            use sqlx::Row;
            let space_status = parse_space_status_kernel(&row.try_get::<String, _>("status")?)?;
            if space_status == SpaceStatus::Deleted {
                return Err(not_found("space not found"));
            }
            let space_organization_text: String = row.try_get("organization_text")?;
            let space_organization_id =
                OrganizationId::parse(&format!("org_{space_organization_text}"))
                    .map_err(|_| KernelError::Crypto)?;
            if space_organization_id != organization_id {
                return Err(not_found("space not found"));
            }
            Ok(ResourceScope::Space {
                tenant_id,
                organization_id,
                space_id,
            })
        }
    }
}

pub async fn list_resources(
    pools: &DbPools,
    session: &AuthenticatedSession,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<Resource>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let read_capability = builtin_capability(RESOURCE_REGISTRY_READ)?;
    let limit_usize = limit.value() as usize;
    let chunk = i64::from(limit.value()) + 20;
    let mut last_id = cursor.map(|value| value.id());
    let mut visible: Vec<Resource> = Vec::new();
    let mut has_more_visible = false;
    loop {
        let rows = sqlx::query(
            "SELECT r.id::text AS id_text, r.tenant_id::text AS tenant_text, r.resource_kind, \
                    r.resource_scope, r.organization_id::text AS organization_text, \
                    r.space_id::text AS space_text, r.display_name, r.status, \
                    r.created_at, r.updated_at \
             FROM core.resources r \
             WHERE r.tenant_id=$1::core.jixia_uuidv7 AND r.status <> 'deleted' \
               AND ($2::uuid IS NULL OR r.id < $2::uuid) \
               AND NOT EXISTS ( \
                 SELECT 1 FROM core.spaces s \
                 WHERE s.tenant_id=r.tenant_id AND s.id=r.space_id AND s.status='deleted') \
             ORDER BY r.id DESC LIMIT $3",
        )
        .bind(tenant_id.as_uuid())
        .bind(last_id)
        .bind(chunk)
        .fetch_all(tx.executor())
        .await?;
        if rows.is_empty() {
            break;
        }
        let fetched = rows.len();
        for row in &rows {
            let resource = resource_from_row(row)?;
            last_id = Some(resource.id.as_uuid());
            let scope = resource_scope_of(&resource)?;
            let evaluation = evaluate_pdp(
                tx.executor(),
                tenant_id,
                &actor_snapshot,
                &read_capability,
                &scope,
                now,
            )
            .await?;
            if matches!(evaluation.decision, Decision::Allow) {
                if visible.len() == limit_usize {
                    has_more_visible = true;
                    break;
                }
                visible.push(resource);
            }
        }
        if has_more_visible {
            break;
        }
        if fetched < usize::try_from(chunk).unwrap_or(usize::MAX) {
            break;
        }
    }
    let next_cursor = if has_more_visible {
        let last = visible.last().ok_or(KernelError::Crypto)?;
        Some(KeysetCursor::new(CursorEntity::Resource, last.id.as_uuid())?.encode())
    } else {
        None
    };
    tx.commit().await?;
    Ok(ListResponse::new(visible, next_cursor))
}

pub async fn create_resource(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    request: ResourceCreateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Resource, KernelError> {
    if validate_display_name(&request.display_name).is_err() {
        return Err(validation_failed(
            "display_name must be non-blank and between 1 and 200 characters",
        ));
    }
    if validate_resource_scope_fields(
        request.resource_scope,
        request.organization_id,
        request.space_id,
    )
    .is_err()
    {
        return Err(validation_failed(
            "resource_scope does not match organization_id and space_id",
        ));
    }
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let scope = resolve_create_scope(tx.executor(), tenant_id, &request).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let manage_capability = builtin_capability(RESOURCE_REGISTRY_MANAGE)?;
    let evaluation = evaluate_pdp(
        tx.executor(),
        tenant_id,
        &actor_snapshot,
        &manage_capability,
        &scope,
        now,
    )
    .await?;
    match evaluation.decision {
        Decision::Allow => {}
        Decision::Deny(_) => {
            tx.rollback().await?;
            write_governance_deny(
                pools,
                GovernanceDenyRequest {
                    tenant_id,
                    actor_principal_id: Some(actor),
                    action: "resource.create",
                    resource_kind: "resource",
                    resource_id: None,
                    reason_code: evaluation.reason_code,
                    delegated_by_principal_id: evaluation.delegated_by_principal_id,
                },
            )
            .await?;
            return Err(forbidden("forbidden"));
        }
        Decision::RequireApproval => {
            tx.rollback().await?;
            let approval_request_id = write_require_approval(
                pools,
                tenant_id,
                NewApprovalAudit {
                    action: "resource.create",
                    resource_kind: "resource",
                    resource_id: None,
                    capability_id: RESOURCE_REGISTRY_MANAGE,
                    requester_principal_id: actor,
                    delegated_by_principal_id: evaluation.delegated_by_principal_id,
                    space_id: scope.space_id(),
                },
            )
            .await?;
            return Err(KernelError::ApprovalRequired {
                approval_request_id,
            });
        }
    }
    let scope_key = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope_key,
        IdempotencyMethod::Post,
        ROUTE_RESOURCES,
        idempotency.as_ref(),
    )
    .await?
    {
        let resource: Resource = decode(body)?;
        tx.commit().await?;
        return Ok(resource);
    }
    acquire_resource_lock(
        tx.executor(),
        tenant_id,
        scope_kind_as_str(request.resource_scope),
        request.organization_id,
        request.space_id,
    )
    .await?;
    if let Some(organization_id) = request.organization_id {
        let locked_status =
            lock_organization_status_for_share(tx.executor(), tenant_id, organization_id)
                .await?
                .ok_or_else(|| not_found("organization not found"))?;
        if locked_status == OrganizationStatus::Archived {
            return Err(conflict(
                "archived organization cannot receive new resources",
            ));
        }
    }
    if let Some(space_id) = request.space_id {
        let (space_organization_id, space_status) =
            lock_space_scope_for_share(tx.executor(), tenant_id, space_id)
                .await?
                .ok_or_else(|| not_found("space not found"))?;
        if space_status == SpaceStatus::Deleted {
            return Err(not_found("space not found"));
        }
        if Some(space_organization_id) != request.organization_id {
            return Err(not_found("space not found"));
        }
    }
    let resource_id = ResourceId::new_v7();
    sqlx::query(
        "INSERT INTO core.resources \
         (id, tenant_id, resource_kind, resource_scope, organization_id, space_id, display_name, status) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'active')",
    )
    .bind(resource_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(request.resource_kind.as_str())
    .bind(scope_kind_as_str(request.resource_scope))
    .bind(request.organization_id.map(|id| id.as_uuid()))
    .bind(request.space_id.map(|id| id.as_uuid()))
    .bind(&request.display_name)
    .execute(tx.executor())
    .await?;
    let resource = find_resource(tx.executor(), tenant_id, resource_id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        evaluation.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_RESOURCE_CREATED,
            entity_type: EntityType::Resource,
            entity_id: resource.id,
            operation: EventOperation::Created,
            resource_kind: "resource",
            resource_id: resource.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope_key,
        IdempotencyMethod::Post,
        ROUTE_RESOURCES,
        idempotency.as_ref(),
        StoredResponse {
            status: 201,
            body: encode(&resource)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(resource)
}

pub async fn get_resource(
    pools: &DbPools,
    session: &AuthenticatedSession,
    resource_id: ResourceId,
) -> Result<Resource, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let resource = find_resource(tx.executor(), tenant_id, resource_id)
        .await?
        .ok_or_else(|| not_found("resource not found"))?;
    if resource.status == ResourceStatus::Deleted {
        tx.rollback().await?;
        return Err(not_found("resource not found"));
    }
    if let Some(space_id) = resource.space_id {
        match find_space_status(tx.executor(), tenant_id, space_id).await? {
            None => {
                tx.rollback().await?;
                return Err(not_found("resource not found"));
            }
            Some(SpaceStatus::Deleted) => {
                tx.rollback().await?;
                return Err(not_found("resource not found"));
            }
            Some(_) => {}
        }
    }
    let scope = resource_scope_of(&resource)?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let read_capability = builtin_capability(RESOURCE_REGISTRY_READ)?;
    let evaluation = evaluate_pdp(
        tx.executor(),
        tenant_id,
        &actor_snapshot,
        &read_capability,
        &scope,
        now,
    )
    .await?;
    match evaluation.decision {
        Decision::Allow => {}
        Decision::Deny(_) => {
            tx.rollback().await?;
            write_governance_deny(
                pools,
                GovernanceDenyRequest {
                    tenant_id,
                    actor_principal_id: Some(actor),
                    action: "resource.read",
                    resource_kind: "resource",
                    resource_id: Some(resource.id.as_uuid()),
                    reason_code: evaluation.reason_code,
                    delegated_by_principal_id: evaluation.delegated_by_principal_id,
                },
            )
            .await?;
            return Err(forbidden("forbidden"));
        }
        Decision::RequireApproval => {
            tx.rollback().await?;
            let approval_request_id = write_require_approval(
                pools,
                tenant_id,
                NewApprovalAudit {
                    action: "resource.read",
                    resource_kind: "resource",
                    resource_id: Some(resource.id.as_uuid()),
                    capability_id: RESOURCE_REGISTRY_READ,
                    requester_principal_id: actor,
                    delegated_by_principal_id: evaluation.delegated_by_principal_id,
                    space_id: scope.space_id(),
                },
            )
            .await?;
            return Err(KernelError::ApprovalRequired {
                approval_request_id,
            });
        }
    }
    tx.commit().await?;
    Ok(resource)
}

pub async fn resolve_resource(
    pools: &DbPools,
    session: &AuthenticatedSession,
    request: ResourceResolveRequest,
) -> Result<Resource, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    if request.scope.tenant_id() != tenant_id {
        tx.rollback().await?;
        return Err(not_found("resource not found"));
    }
    let scope_kind = match &request.scope {
        ResourceScope::Tenant { .. } => ScopeKind::Tenant,
        ResourceScope::Organization { .. } => ScopeKind::Organization,
        ResourceScope::Space { .. } => ScopeKind::Space,
    };
    let organization_id = request.scope.organization_id();
    let space_id = request.scope.space_id();
    let row = sqlx::query(
        "SELECT r.id::text AS id_text, r.tenant_id::text AS tenant_text, r.resource_kind, \
                r.resource_scope, r.organization_id::text AS organization_text, \
                r.space_id::text AS space_text, r.display_name, r.status, \
                r.created_at, r.updated_at \
         FROM core.resources r \
         WHERE r.tenant_id=$1::core.jixia_uuidv7 AND r.id=$2 AND r.resource_scope=$3 \
           AND r.organization_id IS NOT DISTINCT FROM $4::uuid \
           AND r.space_id IS NOT DISTINCT FROM $5::uuid \
           AND r.status <> 'deleted' \
           AND NOT EXISTS ( \
             SELECT 1 FROM core.spaces s \
             WHERE s.tenant_id=r.tenant_id AND s.id=r.space_id AND s.status='deleted')",
    )
    .bind(tenant_id.as_uuid())
    .bind(request.resource_id.as_uuid())
    .bind(scope_kind_as_str(scope_kind))
    .bind(organization_id.map(|id| id.as_uuid()))
    .bind(space_id.map(|id| id.as_uuid()))
    .fetch_optional(tx.executor())
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(not_found("resource not found"));
    };
    let resource = resource_from_row(&row)?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let read_capability = builtin_capability(RESOURCE_REGISTRY_READ)?;
    let evaluation = evaluate_pdp(
        tx.executor(),
        tenant_id,
        &actor_snapshot,
        &read_capability,
        &request.scope,
        now,
    )
    .await?;
    match evaluation.decision {
        Decision::Allow => {}
        Decision::Deny(_) => {
            tx.rollback().await?;
            write_governance_deny(
                pools,
                GovernanceDenyRequest {
                    tenant_id,
                    actor_principal_id: Some(actor),
                    action: "resource.resolve",
                    resource_kind: "resource",
                    resource_id: Some(resource.id.as_uuid()),
                    reason_code: evaluation.reason_code,
                    delegated_by_principal_id: evaluation.delegated_by_principal_id,
                },
            )
            .await?;
            return Err(forbidden("forbidden"));
        }
        Decision::RequireApproval => {
            tx.rollback().await?;
            let approval_request_id = write_require_approval(
                pools,
                tenant_id,
                NewApprovalAudit {
                    action: "resource.resolve",
                    resource_kind: "resource",
                    resource_id: Some(resource.id.as_uuid()),
                    capability_id: RESOURCE_REGISTRY_READ,
                    requester_principal_id: actor,
                    delegated_by_principal_id: evaluation.delegated_by_principal_id,
                    space_id: request.scope.space_id(),
                },
            )
            .await?;
            return Err(KernelError::ApprovalRequired {
                approval_request_id,
            });
        }
    }
    tx.commit().await?;
    Ok(resource)
}
