use crate::auth::storage::{
    find_organization, lock_organization_status_for_share, lock_principal_for_share,
};
use crate::auth::{decode, encode, AuthService, AuthenticatedSession};
use crate::idempotency::{persist, replay, IdempotencyRequest, StoredResponse};
use crate::locks::acquire_business_lock;
use crate::outbox::{
    record_allowed_write_attributed, AllowedWrite, EVENT_PERMISSION_CREATED,
    EVENT_ROLE_ASSIGNMENT_CREATED, EVENT_ROLE_CREATED, EVENT_ROLE_PERMISSION_CREATED,
    EVENT_ROLE_PERMISSION_DELETED, EVENT_ROLE_UPDATED,
};
use crate::pdp::{enforce_pep, now_from_db, BatchPdpEvaluator, PepRequest, PrincipalSnapshot};
use crate::space_service::{find_space, lock_space_status_for_share};
use crate::{DbPools, KernelError};
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{
    validate_scope_fields, CursorEntity, Decision, EntityType, ErrorCode, EventOperation,
    KeysetCursor, ListResponse, OrganizationId, OrganizationStatus, PageLimit, PatchField,
    Permission, PermissionCreateRequest, PermissionId, PrincipalId, PrincipalRoleAssignment,
    PrincipalStatus, ResourceScope, Role, RoleAssignmentCreateRequest, RoleAssignmentId,
    RoleCreateRequest, RoleId, RolePermissionBindRequest, RoleUpdateRequest, ScopeKind, Space,
    SpaceId, SpaceStatus, TenantId, UtcTimestamp,
};
use jixia_domain_authz::catalog::{
    PERMISSION_MANAGE, PERMISSION_READ, ROLE_ASSIGNMENT_MANAGE, ROLE_ASSIGNMENT_READ, ROLE_MANAGE,
    ROLE_PERMISSION_MANAGE, ROLE_PERMISSION_READ, ROLE_READ,
};
use jixia_domain_authz::ChunkedVisiblePage;
use jixia_domain_identity::{
    is_reserved_tenant_admin_role, parse_risk_level, parse_scope_kind, risk_level_as_str,
    scope_kind_as_str, validate_assignment_against_role, validate_name,
    validate_permission_description, validate_role_scope, IdempotencyMethod, IdempotencyScope,
};
use sqlx::{postgres::PgRow, Row};

const ROUTE_ROLES: &str = "/api/v1/roles";
const ROUTE_ROLE: &str = "/api/v1/roles/{role_id}";
const ROUTE_ROLE_PERMISSIONS: &str = "/api/v1/roles/{role_id}/permissions";
const ROUTE_ROLE_PERMISSION: &str = "/api/v1/roles/{role_id}/permissions/{permission_id}";
const ROUTE_PERMISSIONS: &str = "/api/v1/permissions";
const ROUTE_ROLE_ASSIGNMENTS: &str = "/api/v1/role-assignments";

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

fn unique_violation(error: sqlx::Error, detail: &'static str) -> KernelError {
    let wrapped = KernelError::from(error);
    if wrapped.sqlstate().as_deref() == Some("23505") {
        conflict(detail)
    } else {
        wrapped
    }
}

fn role_from_row(row: &PgRow) -> Result<Role, KernelError> {
    let organization_text: Option<String> = row.try_get("organization_text")?;
    let space_text: Option<String> = row.try_get("space_text")?;
    let organization_id = match organization_text {
        Some(text) => Some(OrganizationId::parse(&format!("org_{text}"))?),
        None => None,
    };
    let space_id = match space_text {
        Some(text) => Some(SpaceId::parse(&format!("spc_{text}"))?),
        None => None,
    };
    let scope_kind = parse_scope_kind(&row.try_get::<String, _>("scope_kind")?)?;
    validate_scope_fields(scope_kind, organization_id, space_id)?;
    Ok(Role {
        id: RoleId::parse(&format!("rol_{}", row.try_get::<String, _>("id_text")?))?,
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))?,
        scope_kind,
        organization_id,
        space_id,
        name: row.try_get("name")?,
        description: row.try_get("description")?,
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
        updated_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("updated_at")?.to_jiff(),
        ),
    })
}

fn permission_from_row(row: &PgRow) -> Result<Permission, KernelError> {
    let capability_text: String = row.try_get("capability_id")?;
    Ok(Permission {
        id: PermissionId::parse(&format!("prm_{}", row.try_get::<String, _>("id_text")?))?,
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))?,
        capability_id: jixia_contracts::CapabilityId::parse(&capability_text)?,
        risk_level: parse_risk_level(&row.try_get::<String, _>("risk_level")?)?,
        description: row.try_get("description")?,
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
        updated_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("updated_at")?.to_jiff(),
        ),
    })
}

fn assignment_from_row(row: &PgRow) -> Result<PrincipalRoleAssignment, KernelError> {
    let principal_id: PrincipalId = {
        let id_text: String = row.try_get("principal_text")?;
        let kind_text: String = row.try_get("principal_kind")?;
        let kind = jixia_domain_identity::parse_principal_kind(&kind_text)?;
        PrincipalId::parse(&format!("{}{id_text}", kind.prefix()))?
    };
    let organization_text: Option<String> = row.try_get("organization_text")?;
    let space_text: Option<String> = row.try_get("space_text")?;
    let organization_id = match organization_text {
        Some(text) => Some(OrganizationId::parse(&format!("org_{text}"))?),
        None => None,
    };
    let space_id = match space_text {
        Some(text) => Some(SpaceId::parse(&format!("spc_{text}"))?),
        None => None,
    };
    let scope_kind = parse_scope_kind(&row.try_get::<String, _>("scope_kind")?)?;
    validate_scope_fields(scope_kind, organization_id, space_id)?;
    Ok(PrincipalRoleAssignment {
        id: RoleAssignmentId::parse(&format!("asn_{}", row.try_get::<String, _>("id_text")?))?,
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))?,
        principal_id,
        role_id: RoleId::parse(&format!("rol_{}", row.try_get::<String, _>("role_text")?))?,
        scope_kind,
        organization_id,
        space_id,
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
    })
}

async fn find_role(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    role_id: RoleId,
) -> Result<Option<Role>, KernelError> {
    let row = sqlx::query(
        "SELECT id::text AS id_text, tenant_id::text AS tenant_text, scope_kind, \
         organization_id::text AS organization_text, space_id::text AS space_text, name, \
         description, created_at, updated_at \
         FROM core.roles WHERE tenant_id=$1 AND id=$2",
    )
    .bind(tenant_id.as_uuid())
    .bind(role_id.as_uuid())
    .fetch_optional(conn)
    .await?;
    row.as_ref().map(role_from_row).transpose()
}

async fn lock_role_for_share(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    role_id: RoleId,
) -> Result<Option<Role>, KernelError> {
    let locked: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT id FROM core.roles WHERE tenant_id=$1 AND id=$2 FOR SHARE")
            .bind(tenant_id.as_uuid())
            .bind(role_id.as_uuid())
            .fetch_optional(&mut *conn)
            .await?;
    if locked.is_none() {
        return Ok(None);
    }
    find_role(conn, tenant_id, role_id).await
}

async fn lock_role_for_no_key_update(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    role_id: RoleId,
) -> Result<Option<Role>, KernelError> {
    let locked: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT id FROM core.roles WHERE tenant_id=$1 AND id=$2 FOR NO KEY UPDATE",
    )
    .bind(tenant_id.as_uuid())
    .bind(role_id.as_uuid())
    .fetch_optional(&mut *conn)
    .await?;
    if locked.is_none() {
        return Ok(None);
    }
    find_role(conn, tenant_id, role_id).await
}

async fn find_permission(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    permission_id: PermissionId,
) -> Result<Option<Permission>, KernelError> {
    let row = sqlx::query(
        "SELECT id::text AS id_text, tenant_id::text AS tenant_text, capability_id, \
         risk_level, description, created_at, updated_at \
         FROM core.permissions WHERE tenant_id=$1 AND id=$2",
    )
    .bind(tenant_id.as_uuid())
    .bind(permission_id.as_uuid())
    .fetch_optional(conn)
    .await?;
    row.as_ref().map(permission_from_row).transpose()
}

async fn lock_permission_for_share(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    permission_id: PermissionId,
) -> Result<Option<Permission>, KernelError> {
    let locked: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT id FROM core.permissions WHERE tenant_id=$1 AND id=$2 FOR SHARE",
    )
    .bind(tenant_id.as_uuid())
    .bind(permission_id.as_uuid())
    .fetch_optional(&mut *conn)
    .await?;
    if locked.is_none() {
        return Ok(None);
    }
    find_permission(conn, tenant_id, permission_id).await
}

async fn find_assignment(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    assignment_id: RoleAssignmentId,
) -> Result<Option<PrincipalRoleAssignment>, KernelError> {
    let row = sqlx::query(
        "SELECT a.id::text AS id_text, a.tenant_id::text AS tenant_text, \
         a.principal_id::text AS principal_text, p.kind AS principal_kind, \
         a.role_id::text AS role_text, a.scope_kind, \
         a.organization_id::text AS organization_text, a.space_id::text AS space_text, \
         a.created_at \
         FROM core.principal_role_assignments a \
         LEFT JOIN core.principals p ON p.tenant_id=a.tenant_id AND p.id=a.principal_id \
         WHERE a.tenant_id=$1 AND a.id=$2",
    )
    .bind(tenant_id.as_uuid())
    .bind(assignment_id.as_uuid())
    .fetch_optional(conn)
    .await?;
    row.as_ref().map(assignment_from_row).transpose()
}

async fn lock_space_for_share(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
) -> Result<Option<Space>, KernelError> {
    let status = lock_space_status_for_share(conn, tenant_id, space_id).await?;
    if status.is_none() {
        return Ok(None);
    }
    find_space(conn, tenant_id, space_id).await
}

async fn lock_role_parents_for_share(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    role: &Role,
) -> Result<(), KernelError> {
    if let Some(organization_id) = role.organization_id {
        lock_organization_status_for_share(conn, tenant_id, organization_id)
            .await?
            .ok_or_else(|| not_found("role not found"))?;
    }
    if role.scope_kind == ScopeKind::Space {
        let space_id = role.space_id.ok_or(KernelError::Crypto)?;
        let status = lock_space_status_for_share(conn, tenant_id, space_id)
            .await?
            .ok_or_else(|| not_found("role not found"))?;
        if status == SpaceStatus::Deleted {
            return Err(not_found("role not found"));
        }
    }
    Ok(())
}

async fn resolve_role_space_for_read(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    role: &Role,
) -> Result<Option<Space>, KernelError> {
    if role.scope_kind != ScopeKind::Space {
        return Ok(None);
    }
    let space_id = role.space_id.ok_or(KernelError::Crypto)?;
    let space = find_space(conn, tenant_id, space_id)
        .await?
        .ok_or_else(|| not_found("role not found"))?;
    if space.status == SpaceStatus::Deleted {
        return Err(not_found("role not found"));
    }
    Ok(Some(space))
}

fn role_scope(tenant_id: TenantId, role: &Role) -> Result<ResourceScope, KernelError> {
    match role.scope_kind {
        ScopeKind::Tenant => Ok(ResourceScope::Tenant { tenant_id }),
        ScopeKind::Organization => Ok(ResourceScope::Organization {
            tenant_id,
            organization_id: role.organization_id.ok_or(KernelError::Crypto)?,
        }),
        ScopeKind::Space => Ok(ResourceScope::Space {
            tenant_id,
            organization_id: role.organization_id.ok_or(KernelError::Crypto)?,
            space_id: role.space_id.ok_or(KernelError::Crypto)?,
        }),
    }
}

pub async fn list_roles(
    pools: &DbPools,
    session: &AuthenticatedSession,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<Role>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let mut evaluator =
        BatchPdpEvaluator::new(tx.executor(), tenant_id, &actor_snapshot, ROLE_READ, now).await?;
    let limit_usize = limit.value() as usize;
    let chunk = i64::from(limit.value()) + 20;
    let mut last_id = cursor.map(|value| value.id());
    let mut page = ChunkedVisiblePage::new(limit_usize);
    loop {
        let rows = sqlx::query(
            "SELECT r.id::text AS id_text, r.tenant_id::text AS tenant_text, r.scope_kind, \
             r.organization_id::text AS organization_text, r.space_id::text AS space_text, \
             r.name, r.description, r.created_at, r.updated_at \
             FROM core.roles r \
             WHERE r.tenant_id=$1::core.jixia_uuidv7 \
               AND ($2::uuid IS NULL OR r.id < $2::uuid) \
               AND NOT (r.scope_kind='space' AND EXISTS ( \
                    SELECT 1 FROM core.spaces sd \
                    WHERE sd.tenant_id=r.tenant_id AND sd.id=r.space_id AND sd.status='deleted')) \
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
        let mut roles = Vec::with_capacity(fetched);
        let mut space_ids = Vec::new();
        for row in &rows {
            let role = role_from_row(row)?;
            last_id = Some(role.id.as_uuid());
            if let Some(space_id) = role.space_id {
                space_ids.push(space_id);
            }
            roles.push(role);
        }
        evaluator
            .load_chunk(tx.executor(), &space_ids, None)
            .await?;
        for role in roles {
            let scope = role_scope(tenant_id, &role)?;
            let evaluation = evaluator.evaluate_scope(&scope)?;
            if matches!(evaluation.decision, Decision::Allow) && !page.push(role) {
                break;
            }
        }
        if page.has_more_visible() {
            break;
        }
        if fetched < usize::try_from(chunk).unwrap_or(usize::MAX) {
            break;
        }
    }
    let (visible, has_more_visible) = page.into_parts();
    let next_cursor = if has_more_visible {
        let last = visible.last().ok_or(KernelError::Crypto)?;
        Some(KeysetCursor::new(CursorEntity::Role, last.id.as_uuid())?.encode())
    } else {
        None
    };
    tx.commit().await?;
    Ok(ListResponse::new(visible, next_cursor))
}

pub async fn create_role(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    request: RoleCreateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Role, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    validate_name(&request.name)?;
    validate_role_scope(
        request.scope_kind,
        request.organization_id,
        request.space_id,
    )?;
    let mut tx = pools.begin_tenant_tx(context).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let mut organization_id: Option<OrganizationId> = None;
    let mut resolved_space: Option<Space> = None;
    let authz = match request.scope_kind {
        ScopeKind::Tenant => {
            let (returned_tx, granted) = enforce_pep(
                pools,
                tx,
                PepRequest {
                    actor: &actor_snapshot,
                    capability_raw: ROLE_MANAGE,
                    action: "role.create",
                    resource_kind: "role",
                    resource_id: None,
                    scope: ResourceScope::Tenant { tenant_id },
                },
            )
            .await?;
            tx = returned_tx;
            granted
        }
        ScopeKind::Organization => {
            let requested_org = request.organization_id.ok_or(KernelError::Crypto)?;
            let organization = find_organization(tx.executor(), requested_org)
                .await?
                .ok_or_else(|| not_found("organization not found"))?;
            let (returned_tx, granted) = enforce_pep(
                pools,
                tx,
                PepRequest {
                    actor: &actor_snapshot,
                    capability_raw: ROLE_MANAGE,
                    action: "role.create",
                    resource_kind: "organization",
                    resource_id: Some(organization.id.as_uuid()),
                    scope: ResourceScope::Organization {
                        tenant_id,
                        organization_id: organization.id,
                    },
                },
            )
            .await?;
            tx = returned_tx;
            organization_id = Some(organization.id);
            granted
        }
        ScopeKind::Space => {
            let requested_org = request.organization_id.ok_or(KernelError::Crypto)?;
            let requested_space = request.space_id.ok_or(KernelError::Crypto)?;
            let space = find_space(tx.executor(), tenant_id, requested_space)
                .await?
                .ok_or_else(|| not_found("space not found"))?;
            if space.status == SpaceStatus::Deleted {
                return Err(not_found("space not found"));
            }
            if space.organization_id != requested_org {
                return Err(validation_failed("space does not belong to organization"));
            }
            let (returned_tx, granted) = enforce_pep(
                pools,
                tx,
                PepRequest {
                    actor: &actor_snapshot,
                    capability_raw: ROLE_MANAGE,
                    action: "role.create",
                    resource_kind: "space",
                    resource_id: Some(space.id.as_uuid()),
                    scope: ResourceScope::Space {
                        tenant_id,
                        organization_id: space.organization_id,
                        space_id: space.id,
                    },
                },
            )
            .await?;
            tx = returned_tx;
            organization_id = Some(space.organization_id);
            resolved_space = Some(space);
            granted
        }
    };
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_ROLES,
        idempotency.as_ref(),
    )
    .await?
    {
        let role: Role = decode(body)?;
        tx.commit().await?;
        return Ok(role);
    }
    if is_reserved_tenant_admin_role(request.scope_kind, &request.name) {
        acquire_business_lock(
            tx.executor(),
            "tenant_admin_role",
            &[tenant_id.to_external()],
        )
        .await?;
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM core.roles \
             WHERE tenant_id=$1 AND scope_kind='tenant' \
               AND organization_id IS NULL AND space_id IS NULL \
               AND name='tenant_admin')",
        )
        .bind(tenant_id.as_uuid())
        .fetch_one(tx.executor())
        .await?;
        if exists {
            return Err(conflict("reserved tenant_admin role already exists"));
        }
    }
    if let Some(org_id) = organization_id {
        let status = lock_organization_status_for_share(tx.executor(), tenant_id, org_id)
            .await?
            .ok_or_else(|| not_found("organization not found"))?;
        if status == OrganizationStatus::Archived {
            return Err(conflict("archived organization cannot receive new roles"));
        }
    }
    if let Some(space) = &resolved_space {
        let status = lock_space_status_for_share(tx.executor(), tenant_id, space.id)
            .await?
            .ok_or_else(|| not_found("space not found"))?;
        if status == SpaceStatus::Deleted {
            return Err(not_found("space not found"));
        }
    }
    let role_id = RoleId::new_v7();
    sqlx::query(
        "INSERT INTO core.roles \
         (id,tenant_id,scope_kind,organization_id,space_id,name,description) \
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(role_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(scope_kind_as_str(request.scope_kind))
    .bind(organization_id.map(|id| id.as_uuid()))
    .bind(resolved_space.as_ref().map(|space| space.id.as_uuid()))
    .bind(&request.name)
    .bind(request.description.as_deref())
    .execute(tx.executor())
    .await?;
    let role = find_role(tx.executor(), tenant_id, role_id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_ROLE_CREATED,
            entity_type: EntityType::Role,
            entity_id: role.id,
            operation: EventOperation::Created,
            resource_kind: "role",
            resource_id: role.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_ROLES,
        idempotency.as_ref(),
        StoredResponse {
            status: 201,
            body: encode(&role)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(role)
}

pub async fn get_role(
    pools: &DbPools,
    session: &AuthenticatedSession,
    role_id: RoleId,
) -> Result<Role, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let role = find_role(tx.executor(), tenant_id, role_id)
        .await?
        .ok_or_else(|| not_found("role not found"))?;
    let _space = resolve_role_space_for_read(tx.executor(), tenant_id, &role).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let scope = role_scope(tenant_id, &role)?;
    let (tx, _authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: ROLE_READ,
            action: "role.read",
            resource_kind: "role",
            resource_id: Some(role.id.as_uuid()),
            scope,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(role)
}

pub async fn update_role(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    role_id: RoleId,
    request: RoleUpdateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Role, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let role = find_role(tx.executor(), tenant_id, role_id)
        .await?
        .ok_or_else(|| not_found("role not found"))?;
    let _resolved_space = resolve_role_space_for_read(tx.executor(), tenant_id, &role).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let role_resource_scope = role_scope(tenant_id, &role)?;
    let (mut tx, authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: ROLE_MANAGE,
            action: "role.update",
            resource_kind: "role",
            resource_id: Some(role.id.as_uuid()),
            scope: role_resource_scope,
        },
    )
    .await?;
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_ROLE,
        idempotency.as_ref(),
    )
    .await?
    {
        let role: Role = decode(body)?;
        tx.commit().await?;
        return Ok(role);
    }
    if let Some(name) = &request.name {
        validate_name(name)?;
    }
    lock_role_parents_for_share(tx.executor(), tenant_id, &role).await?;
    let locked = lock_role_for_no_key_update(tx.executor(), tenant_id, role.id)
        .await?
        .ok_or_else(|| not_found("role not found"))?;
    if locked.scope_kind == ScopeKind::Tenant {
        if let Some(new_name) = &request.name {
            if locked.name == "tenant_admin" && new_name != "tenant_admin" {
                return Err(conflict("built-in tenant_admin role cannot be renamed"));
            }
            if locked.name != "tenant_admin" && new_name == "tenant_admin" {
                return Err(conflict("tenant_admin role name is reserved"));
            }
        }
    }
    let new_name = request.name.as_deref().unwrap_or(locked.name.as_str());
    let new_description = match &request.description {
        PatchField::Missing => locked.description.clone(),
        PatchField::Null => None,
        PatchField::Value(description) => Some(description.clone()),
    };
    let updated_rows = sqlx::query(
        "UPDATE core.roles SET name=$1, description=$2, updated_at=now(), version=version+1 \
         WHERE tenant_id=$3 AND id=$4",
    )
    .bind(new_name)
    .bind(new_description.as_deref())
    .bind(tenant_id.as_uuid())
    .bind(locked.id.as_uuid())
    .execute(tx.executor())
    .await?
    .rows_affected();
    if updated_rows != 1 {
        return Err(KernelError::Crypto);
    }
    let updated = find_role(tx.executor(), tenant_id, locked.id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_ROLE_UPDATED,
            entity_type: EntityType::Role,
            entity_id: updated.id,
            operation: EventOperation::Updated,
            resource_kind: "role",
            resource_id: updated.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_ROLE,
        idempotency.as_ref(),
        StoredResponse {
            status: 200,
            body: encode(&updated)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(updated)
}

pub async fn list_permissions(
    pools: &DbPools,
    session: &AuthenticatedSession,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<Permission>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let tx = pools.begin_tenant_tx(context).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let (mut tx, _authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: PERMISSION_READ,
            action: "permission.list",
            resource_kind: "permission",
            resource_id: None,
            scope: ResourceScope::Tenant { tenant_id },
        },
    )
    .await?;
    let fetch_limit = i64::from(limit.value()) + 1;
    let rows = sqlx::query(
        "SELECT id::text AS id_text, tenant_id::text AS tenant_text, capability_id, \
         risk_level, description, created_at, updated_at \
         FROM core.permissions \
         WHERE tenant_id=$1 AND ($2::uuid IS NULL OR id < $2::uuid) \
         ORDER BY id DESC LIMIT $3",
    )
    .bind(tenant_id.as_uuid())
    .bind(cursor.map(|value| value.id()))
    .bind(fetch_limit)
    .fetch_all(tx.executor())
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(permission_from_row(row)?);
    }
    let next_cursor = if rows.len() > limit.value() as usize {
        items.truncate(limit.value() as usize);
        let last = items.last().ok_or(KernelError::Crypto)?;
        Some(KeysetCursor::new(CursorEntity::Permission, last.id.as_uuid())?.encode())
    } else {
        None
    };
    tx.commit().await?;
    Ok(ListResponse::new(items, next_cursor))
}

pub async fn create_permission(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    request: PermissionCreateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Permission, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let tx = pools.begin_tenant_tx(context).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let (mut tx, authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: PERMISSION_MANAGE,
            action: "permission.create",
            resource_kind: "permission",
            resource_id: None,
            scope: ResourceScope::Tenant { tenant_id },
        },
    )
    .await?;
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_PERMISSIONS,
        idempotency.as_ref(),
    )
    .await?
    {
        let permission: Permission = decode(body)?;
        tx.commit().await?;
        return Ok(permission);
    }
    validate_permission_description(&request.description)?;
    let permission_id = PermissionId::new_v7();
    let row = sqlx::query(
        "INSERT INTO core.permissions \
         (id,tenant_id,capability_id,risk_level,description) \
         VALUES ($1,$2,$3,$4,$5) \
         RETURNING id::text AS id_text, tenant_id::text AS tenant_text, capability_id, \
         risk_level, description, created_at, updated_at",
    )
    .bind(permission_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(request.capability_id.as_str())
    .bind(risk_level_as_str(request.risk_level))
    .bind(&request.description)
    .fetch_one(tx.executor())
    .await
    .map_err(|error| unique_violation(error, "permission capability_id already exists"))?;
    let permission = permission_from_row(&row)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_PERMISSION_CREATED,
            entity_type: EntityType::Permission,
            entity_id: permission.id,
            operation: EventOperation::Created,
            resource_kind: "permission",
            resource_id: permission.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_PERMISSIONS,
        idempotency.as_ref(),
        StoredResponse {
            status: 201,
            body: encode(&permission)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(permission)
}

pub async fn list_role_permissions(
    pools: &DbPools,
    session: &AuthenticatedSession,
    role_id: RoleId,
) -> Result<ListResponse<Permission>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let role = find_role(tx.executor(), tenant_id, role_id)
        .await?
        .ok_or_else(|| not_found("role not found"))?;
    let _space = resolve_role_space_for_read(tx.executor(), tenant_id, &role).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let role_resource_scope = role_scope(tenant_id, &role)?;
    let (mut tx, _authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: ROLE_PERMISSION_READ,
            action: "role_permission.list",
            resource_kind: "role",
            resource_id: Some(role.id.as_uuid()),
            scope: role_resource_scope,
        },
    )
    .await?;
    let rows = sqlx::query(
        "SELECT p.id::text AS id_text, p.tenant_id::text AS tenant_text, p.capability_id, \
         p.risk_level, p.description, p.created_at, p.updated_at \
         FROM core.role_permissions rp \
         JOIN core.permissions p ON p.tenant_id=rp.tenant_id AND p.id=rp.permission_id \
         WHERE rp.tenant_id=$1 AND rp.role_id=$2 \
         ORDER BY p.id DESC",
    )
    .bind(tenant_id.as_uuid())
    .bind(role.id.as_uuid())
    .fetch_all(tx.executor())
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(permission_from_row(row)?);
    }
    tx.commit().await?;
    Ok(ListResponse::new(items, None))
}

pub async fn bind_role_permission(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    role_id: RoleId,
    request: RolePermissionBindRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Permission, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let role = find_role(tx.executor(), tenant_id, role_id)
        .await?
        .ok_or_else(|| not_found("role not found"))?;
    let _resolved_space = resolve_role_space_for_read(tx.executor(), tenant_id, &role).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let role_resource_scope = role_scope(tenant_id, &role)?;
    let (mut tx, authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: ROLE_PERMISSION_MANAGE,
            action: "role_permission.bind",
            resource_kind: "role",
            resource_id: Some(role.id.as_uuid()),
            scope: role_resource_scope,
        },
    )
    .await?;
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_ROLE_PERMISSIONS,
        idempotency.as_ref(),
    )
    .await?
    {
        let permission: Permission = decode(body)?;
        tx.commit().await?;
        return Ok(permission);
    }
    lock_role_parents_for_share(tx.executor(), tenant_id, &role).await?;
    let locked_role = lock_role_for_share(tx.executor(), tenant_id, role.id)
        .await?
        .ok_or_else(|| not_found("role not found"))?;
    let permission = lock_permission_for_share(tx.executor(), tenant_id, request.permission_id)
        .await?
        .ok_or_else(|| not_found("permission not found"))?;
    sqlx::query(
        "INSERT INTO core.role_permissions (tenant_id,role_id,permission_id) \
         VALUES ($1,$2,$3)",
    )
    .bind(tenant_id.as_uuid())
    .bind(locked_role.id.as_uuid())
    .bind(permission.id.as_uuid())
    .execute(tx.executor())
    .await
    .map_err(|error| unique_violation(error, "permission already bound to role"))?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_ROLE_PERMISSION_CREATED,
            entity_type: EntityType::Role,
            entity_id: locked_role.id,
            operation: EventOperation::Created,
            resource_kind: "role_permission",
            resource_id: locked_role.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_ROLE_PERMISSIONS,
        idempotency.as_ref(),
        StoredResponse {
            status: 200,
            body: encode(&permission)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(permission)
}

pub async fn unbind_role_permission(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    role_id: RoleId,
    permission_id: PermissionId,
    idempotency: Option<IdempotencyRequest>,
) -> Result<(), KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let role = find_role(tx.executor(), tenant_id, role_id)
        .await?
        .ok_or_else(|| not_found("role not found"))?;
    let _resolved_space = resolve_role_space_for_read(tx.executor(), tenant_id, &role).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let role_resource_scope = role_scope(tenant_id, &role)?;
    let (mut tx, authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: ROLE_PERMISSION_MANAGE,
            action: "role_permission.unbind",
            resource_kind: "role",
            resource_id: Some(role.id.as_uuid()),
            scope: role_resource_scope,
        },
    )
    .await?;
    let scope = IdempotencyScope::Tenant(tenant_id);
    if replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Delete,
        ROUTE_ROLE_PERMISSION,
        idempotency.as_ref(),
    )
    .await?
    .is_some()
    {
        tx.commit().await?;
        return Ok(());
    }
    lock_role_parents_for_share(tx.executor(), tenant_id, &role).await?;
    let locked_role = lock_role_for_share(tx.executor(), tenant_id, role.id)
        .await?
        .ok_or_else(|| not_found("role not found"))?;
    let _permission_lock: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT id FROM core.permissions WHERE tenant_id=$1 AND id=$2 FOR SHARE",
    )
    .bind(tenant_id.as_uuid())
    .bind(permission_id.as_uuid())
    .fetch_optional(tx.executor())
    .await?;
    let deleted: Option<uuid::Uuid> = sqlx::query_scalar(
        "DELETE FROM core.role_permissions \
         WHERE tenant_id=$1 AND role_id=$2 AND permission_id=$3 \
         RETURNING permission_id",
    )
    .bind(tenant_id.as_uuid())
    .bind(locked_role.id.as_uuid())
    .bind(permission_id.as_uuid())
    .fetch_optional(tx.executor())
    .await?;
    if deleted.is_none() {
        return Err(not_found("role permission binding not found"));
    }
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_ROLE_PERMISSION_DELETED,
            entity_type: EntityType::Role,
            entity_id: locked_role.id,
            operation: EventOperation::Deleted,
            resource_kind: "role_permission",
            resource_id: locked_role.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Delete,
        ROUTE_ROLE_PERMISSION,
        idempotency.as_ref(),
        StoredResponse {
            status: 204,
            body: serde_json::json!(null),
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn list_role_assignments(
    pools: &DbPools,
    session: &AuthenticatedSession,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<PrincipalRoleAssignment>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let mut evaluator = BatchPdpEvaluator::new(
        tx.executor(),
        tenant_id,
        &actor_snapshot,
        ROLE_ASSIGNMENT_READ,
        now,
    )
    .await?;
    let limit_usize = limit.value() as usize;
    let chunk = i64::from(limit.value()) + 20;
    let mut last_id = cursor.map(|value| value.id());
    let mut page = ChunkedVisiblePage::new(limit_usize);
    loop {
        let rows = sqlx::query(
            "SELECT a.id::text AS id_text, a.tenant_id::text AS tenant_text, \
             a.principal_id::text AS principal_text, p.kind AS principal_kind, \
             a.role_id::text AS role_text, a.scope_kind, \
             a.organization_id::text AS organization_text, a.space_id::text AS space_text, \
             a.created_at \
             FROM core.principal_role_assignments a \
             LEFT JOIN core.principals p ON p.tenant_id=a.tenant_id AND p.id=a.principal_id \
             WHERE a.tenant_id=$1::core.jixia_uuidv7 \
               AND ($2::uuid IS NULL OR a.id < $2::uuid) \
               AND NOT (a.space_id IS NOT NULL AND EXISTS ( \
                    SELECT 1 FROM core.spaces sd \
                    WHERE sd.tenant_id=a.tenant_id AND sd.id=a.space_id AND sd.status='deleted')) \
             ORDER BY a.id DESC LIMIT $3",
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
        let mut assignments = Vec::with_capacity(fetched);
        let mut space_ids = Vec::new();
        for row in &rows {
            let assignment = assignment_from_row(row)?;
            last_id = Some(assignment.id.as_uuid());
            if let Some(space_id) = assignment.space_id {
                space_ids.push(space_id);
            }
            assignments.push(assignment);
        }
        evaluator
            .load_chunk(tx.executor(), &space_ids, None)
            .await?;
        for assignment in assignments {
            let scope = match assignment.scope_kind {
                ScopeKind::Tenant => ResourceScope::Tenant { tenant_id },
                ScopeKind::Organization => ResourceScope::Organization {
                    tenant_id,
                    organization_id: assignment.organization_id.ok_or(KernelError::Crypto)?,
                },
                ScopeKind::Space => ResourceScope::Space {
                    tenant_id,
                    organization_id: assignment.organization_id.ok_or(KernelError::Crypto)?,
                    space_id: assignment.space_id.ok_or(KernelError::Crypto)?,
                },
            };
            let visible = if assignment.principal_id == actor {
                !evaluator.has_explicit_deny(&scope)?
            } else {
                matches!(evaluator.evaluate_scope(&scope)?.decision, Decision::Allow)
            };
            if visible && !page.push(assignment) {
                break;
            }
        }
        if page.has_more_visible() {
            break;
        }
        if fetched < usize::try_from(chunk).unwrap_or(usize::MAX) {
            break;
        }
    }
    let (visible, has_more_visible) = page.into_parts();
    let next_cursor = if has_more_visible {
        let last = visible.last().ok_or(KernelError::Crypto)?;
        Some(KeysetCursor::new(CursorEntity::RoleAssignment, last.id.as_uuid())?.encode())
    } else {
        None
    };
    tx.commit().await?;
    Ok(ListResponse::new(visible, next_cursor))
}

pub async fn create_role_assignment(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    request: RoleAssignmentCreateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<PrincipalRoleAssignment, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    validate_role_scope(
        request.scope_kind,
        request.organization_id,
        request.space_id,
    )?;
    let mut tx = pools.begin_tenant_tx(context).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let grant_scope = match request.scope_kind {
        ScopeKind::Tenant => ResourceScope::Tenant { tenant_id },
        ScopeKind::Organization => {
            let organization_id = request.organization_id.ok_or(KernelError::Crypto)?;
            let organization = find_organization(tx.executor(), organization_id)
                .await?
                .ok_or_else(|| not_found("organization not found"))?;
            ResourceScope::Organization {
                tenant_id,
                organization_id: organization.id,
            }
        }
        ScopeKind::Space => {
            let organization_id = request.organization_id.ok_or(KernelError::Crypto)?;
            let space_id = request.space_id.ok_or(KernelError::Crypto)?;
            let space = find_space(tx.executor(), tenant_id, space_id)
                .await?
                .ok_or_else(|| not_found("space not found"))?;
            if space.status == SpaceStatus::Deleted {
                return Err(not_found("space not found"));
            }
            if space.organization_id != organization_id {
                return Err(validation_failed("space does not belong to organization"));
            }
            ResourceScope::Space {
                tenant_id,
                organization_id,
                space_id,
            }
        }
    };
    let (mut tx, authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: ROLE_ASSIGNMENT_MANAGE,
            action: "role_assignment.create",
            resource_kind: "role_assignment",
            resource_id: None,
            scope: grant_scope,
        },
    )
    .await?;
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_ROLE_ASSIGNMENTS,
        idempotency.as_ref(),
    )
    .await?
    {
        let assignment: PrincipalRoleAssignment = decode(body)?;
        tx.commit().await?;
        return Ok(assignment);
    }
    let organization_key = request
        .organization_id
        .map(|id| id.to_external())
        .unwrap_or_default();
    let space_key = request
        .space_id
        .map(|id| id.to_external())
        .unwrap_or_default();
    acquire_business_lock(
        tx.executor(),
        "role_assign",
        &[
            tenant_id.to_external(),
            request.principal_id.to_external(),
            request.role_id.to_external(),
            scope_kind_as_str(request.scope_kind).to_owned(),
            organization_key,
            space_key,
        ],
    )
    .await?;
    let locked_principal =
        lock_principal_for_share(tx.executor(), tenant_id, request.principal_id).await?;
    let Some((kind, principal_status)) = locked_principal else {
        return Err(not_found("principal not found"));
    };
    if kind != request.principal_id.kind() {
        return Err(not_found("principal not found"));
    }
    if principal_status == PrincipalStatus::Revoked {
        return Err(conflict(
            "revoked principal cannot receive role assignments",
        ));
    }
    if let Some(organization_id) = request.organization_id {
        let organization_status =
            lock_organization_status_for_share(tx.executor(), tenant_id, organization_id)
                .await?
                .ok_or_else(|| not_found("organization not found"))?;
        if organization_status == OrganizationStatus::Archived {
            return Err(conflict(
                "archived organization cannot receive role assignments",
            ));
        }
    }
    if let Some(space_id) = request.space_id {
        let space = lock_space_for_share(tx.executor(), tenant_id, space_id)
            .await?
            .ok_or_else(|| not_found("space not found"))?;
        if space.status == SpaceStatus::Deleted {
            return Err(not_found("space not found"));
        }
        let organization_id = request.organization_id.ok_or(KernelError::Crypto)?;
        if space.organization_id != organization_id {
            return Err(validation_failed("space does not belong to organization"));
        }
    }
    let probed_role = find_role(tx.executor(), tenant_id, request.role_id).await?;
    if let Some(probed_role) = &probed_role {
        if probed_role.scope_kind == ScopeKind::Space {
            let role_space_id = probed_role.space_id.ok_or(KernelError::Crypto)?;
            if Some(role_space_id) != request.space_id {
                let role_space = lock_space_for_share(tx.executor(), tenant_id, role_space_id)
                    .await?
                    .ok_or_else(|| not_found("role not found"))?;
                if role_space.status == SpaceStatus::Deleted {
                    return Err(not_found("role not found"));
                }
            }
        }
    }
    let locked_role = lock_role_for_share(tx.executor(), tenant_id, request.role_id)
        .await?
        .ok_or_else(|| not_found("role not found"))?;
    validate_assignment_against_role(
        locked_role.scope_kind,
        locked_role.organization_id,
        locked_role.space_id,
        request.scope_kind,
        request.organization_id,
        request.space_id,
    )?;
    let duplicate: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM core.principal_role_assignments \
         WHERE tenant_id=$1 AND principal_id=$2 AND role_id=$3 AND scope_kind=$4 \
           AND organization_id IS NOT DISTINCT FROM $5::uuid \
           AND space_id IS NOT DISTINCT FROM $6::uuid)",
    )
    .bind(tenant_id.as_uuid())
    .bind(request.principal_id.as_uuid())
    .bind(request.role_id.as_uuid())
    .bind(scope_kind_as_str(request.scope_kind))
    .bind(request.organization_id.map(|id| id.as_uuid()))
    .bind(request.space_id.map(|id| id.as_uuid()))
    .fetch_one(tx.executor())
    .await?;
    if duplicate {
        return Err(conflict("role assignment already exists"));
    }
    let assignment_id = RoleAssignmentId::new_v7();
    sqlx::query(
        "INSERT INTO core.principal_role_assignments \
         (id,tenant_id,principal_id,role_id,scope_kind,organization_id,space_id) \
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(assignment_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(request.principal_id.as_uuid())
    .bind(request.role_id.as_uuid())
    .bind(scope_kind_as_str(request.scope_kind))
    .bind(request.organization_id.map(|id| id.as_uuid()))
    .bind(request.space_id.map(|id| id.as_uuid()))
    .execute(tx.executor())
    .await?;
    let assignment = find_assignment(tx.executor(), tenant_id, assignment_id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_ROLE_ASSIGNMENT_CREATED,
            entity_type: EntityType::RoleAssignment,
            entity_id: assignment.id,
            operation: EventOperation::Created,
            resource_kind: "role_assignment",
            resource_id: assignment.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_ROLE_ASSIGNMENTS,
        idempotency.as_ref(),
        StoredResponse {
            status: 201,
            body: encode(&assignment)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(assignment)
}
