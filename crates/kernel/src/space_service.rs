use crate::auth::storage::{find_organization, find_principal, lock_organization_status_for_share};
use crate::auth::{decode, encode, AuthService, AuthenticatedSession};
use crate::guard::{
    deny_request, DeniedContext, GuardDecision, Wave1Guard, REASON_SPACE_NOT_VISIBLE,
};
use crate::idempotency::{persist, replay, IdempotencyRequest, StoredResponse};
use crate::outbox::{
    record_allowed_write, AllowedWrite, EVENT_SPACE_CONFIGURATION_UPDATED, EVENT_SPACE_CREATED,
    EVENT_SPACE_POLICY_CREATED, EVENT_SPACE_POLICY_UPDATED, EVENT_SPACE_TRANSITIONED,
    EVENT_SPACE_UPDATED,
};
use crate::{DbPools, KernelError};
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{
    transition_space as apply_space_transition, CapabilityId, CursorEntity, EntityType, ErrorCode,
    EventOperation, KeysetCursor, ListResponse, OrganizationStatus, PageLimit, PatchField,
    PrincipalId, Space, SpaceConfigId, SpaceConfiguration, SpaceConfigurationPutRequest,
    SpaceCreateRequest, SpaceId, SpacePolicy, SpacePolicyCreateRequest, SpacePolicyId,
    SpacePolicyUpdateRequest, SpaceStatus, SpaceUpdateRequest, StateTransitionRequest, TenantId,
    UtcTimestamp,
};
use jixia_domain_identity::{
    parse_principal_kind, validate_name, IdempotencyMethod, IdempotencyScope,
};
use jixia_domain_space::{
    next_configuration_version, parse_policy_effect, parse_space_status, parse_visibility,
    policy_effect_as_str, space_status_as_str, validate_policy_target, visibility_as_str,
};
use sqlx::{postgres::PgRow, Row};

const ROUTE_SPACES: &str = "/api/v1/spaces";
const ROUTE_SPACE: &str = "/api/v1/spaces/{space_id}";
const ROUTE_SPACE_TRANSITIONS: &str = "/api/v1/spaces/{space_id}/transitions";
const ROUTE_SPACE_POLICIES: &str = "/api/v1/spaces/{space_id}/policies";
const ROUTE_SPACE_POLICY: &str = "/api/v1/spaces/{space_id}/policies/{policy_id}";
const ROUTE_SPACE_CONFIGURATION: &str = "/api/v1/spaces/{space_id}/configuration";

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

fn invalid_transition(detail: &'static str) -> KernelError {
    KernelError::Request {
        code: ErrorCode::InvalidStateTransition,
        detail,
    }
}

fn space_from_row(row: &PgRow) -> Result<Space, KernelError> {
    let visibility = parse_visibility(&row.try_get::<String, _>("visibility")?)?;
    let status = parse_space_status(&row.try_get::<String, _>("status")?)?;
    let deleted_at: Option<SqlTimestamp> = row.try_get("deleted_at")?;
    Ok(Space {
        id: SpaceId::parse(&format!("spc_{}", row.try_get::<String, _>("id_text")?))?,
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))?,
        organization_id: jixia_contracts::OrganizationId::parse(&format!(
            "org_{}",
            row.try_get::<String, _>("organization_text")?
        ))?,
        slug: jixia_contracts::Slug::parse(&row.try_get::<String, _>("slug")?)?,
        name: row.try_get("name")?,
        visibility,
        status,
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
        updated_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("updated_at")?.to_jiff(),
        ),
        deleted_at: deleted_at.map(|value| UtcTimestamp::from_jiff(value.to_jiff())),
    })
}

pub(crate) async fn find_space(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
) -> Result<Option<Space>, KernelError> {
    let row = sqlx::query(
        "SELECT id::text AS id_text, tenant_id::text AS tenant_text, \
         organization_id::text AS organization_text, slug, name, visibility, status, \
         created_at, updated_at, deleted_at \
         FROM core.spaces WHERE tenant_id=$1 AND id=$2",
    )
    .bind(tenant_id.as_uuid())
    .bind(space_id.as_uuid())
    .fetch_optional(conn)
    .await?;
    row.as_ref().map(space_from_row).transpose()
}

async fn lock_space_status_for_update(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
) -> Result<Option<SpaceStatus>, KernelError> {
    let raw: Option<String> = sqlx::query_scalar(
        "SELECT status FROM core.spaces WHERE tenant_id=$1 AND id=$2 FOR NO KEY UPDATE",
    )
    .bind(tenant_id.as_uuid())
    .bind(space_id.as_uuid())
    .fetch_optional(conn)
    .await?;
    match raw {
        Some(value) => Ok(Some(parse_space_status(&value)?)),
        None => Ok(None),
    }
}

pub(crate) async fn lock_space_status_for_share(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
) -> Result<Option<SpaceStatus>, KernelError> {
    let raw: Option<String> =
        sqlx::query_scalar("SELECT status FROM core.spaces WHERE tenant_id=$1 AND id=$2 FOR SHARE")
            .bind(tenant_id.as_uuid())
            .bind(space_id.as_uuid())
            .fetch_optional(&mut *conn)
            .await?;
    match raw {
        Some(value) => Ok(Some(parse_space_status(&value)?)),
        None => Ok(None),
    }
}

async fn lock_space_policy_for_update(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
    policy_id: SpacePolicyId,
) -> Result<Option<SpacePolicy>, KernelError> {
    let locked: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT id FROM core.space_policies WHERE tenant_id=$1 AND space_id=$2 AND id=$3 FOR NO KEY UPDATE",
    )
    .bind(tenant_id.as_uuid())
    .bind(space_id.as_uuid())
    .bind(policy_id.as_uuid())
    .fetch_optional(&mut *conn)
    .await?;
    if locked.is_none() {
        return Ok(None);
    }
    find_space_policy(conn, tenant_id, space_id, policy_id).await
}

fn space_policy_from_row(row: &PgRow) -> Result<SpacePolicy, KernelError> {
    let principal_text: Option<String> = row.try_get("principal_text")?;
    let owner_kind: Option<String> = row.try_get("owner_kind")?;
    let principal_id = match (principal_text, owner_kind) {
        (Some(text), Some(kind)) => {
            let kind = parse_principal_kind(&kind)?;
            Some(PrincipalId::parse(&format!("{}{}", kind.prefix(), text))?)
        }
        (None, _) => None,
        (Some(_), None) => return Err(KernelError::Crypto),
    };
    let principal_kind = match row.try_get::<Option<String>, _>("principal_kind")? {
        Some(raw) => Some(parse_principal_kind(&raw)?),
        None => None,
    };
    let capability_text = row.try_get::<String, _>("capability_id")?;
    let capability_id = CapabilityId::parse(&capability_text).map_err(|_| KernelError::Crypto)?;
    Ok(SpacePolicy {
        id: SpacePolicyId::parse(&format!("pol_{}", row.try_get::<String, _>("id_text")?))?,
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))?,
        space_id: SpaceId::parse(&format!("spc_{}", row.try_get::<String, _>("space_text")?))?,
        effect: parse_policy_effect(&row.try_get::<String, _>("effect")?)?,
        principal_id,
        principal_kind,
        capability_id,
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
        updated_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("updated_at")?.to_jiff(),
        ),
    })
}

async fn find_space_policy(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
    policy_id: SpacePolicyId,
) -> Result<Option<SpacePolicy>, KernelError> {
    let row = sqlx::query(
        "SELECT p.id::text AS id_text, p.tenant_id::text AS tenant_text, \
         p.space_id::text AS space_text, p.effect, p.principal_id::text AS principal_text, \
         p.principal_kind, owner.kind AS owner_kind, p.capability_id, p.created_at, p.updated_at \
         FROM core.space_policies p \
         LEFT JOIN core.principals owner ON owner.tenant_id=p.tenant_id AND owner.id=p.principal_id \
         WHERE p.tenant_id=$1 AND p.space_id=$2 AND p.id=$3",
    )
    .bind(tenant_id.as_uuid())
    .bind(space_id.as_uuid())
    .bind(policy_id.as_uuid())
    .fetch_optional(conn)
    .await?;
    row.as_ref().map(space_policy_from_row).transpose()
}

fn space_configuration_from_row(row: &PgRow) -> Result<SpaceConfiguration, KernelError> {
    let version =
        u32::try_from(row.try_get::<i32, _>("version")?).map_err(|_| KernelError::Crypto)?;
    Ok(SpaceConfiguration {
        id: SpaceConfigId::parse(&format!("cfg_{}", row.try_get::<String, _>("id_text")?))?,
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))?,
        space_id: SpaceId::parse(&format!("spc_{}", row.try_get::<String, _>("space_text")?))?,
        version,
        require_approval_for_high_risk: row.try_get("require_approval_for_high_risk")?,
        allow_agent_autonomy: row.try_get("allow_agent_autonomy")?,
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
        updated_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("updated_at")?.to_jiff(),
        ),
    })
}

pub async fn list_spaces(
    pools: &DbPools,
    session: &AuthenticatedSession,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<Space>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let is_admin = Wave1Guard::is_tenant_admin(tx.executor(), tenant_id, actor).await?;
    let fetch_limit = i64::from(limit.value()) + 1;
    let rows = sqlx::query(
        "SELECT s.id::text AS id_text, s.tenant_id::text AS tenant_text, \
         s.organization_id::text AS organization_text, s.slug, s.name, s.visibility, s.status, \
         s.created_at, s.updated_at, s.deleted_at \
         FROM core.spaces s \
         WHERE s.tenant_id=$1 AND s.status <> 'deleted' \
           AND ($2::uuid IS NULL OR s.id < $2::uuid) \
           AND ($3::boolean OR s.visibility='public' \
             OR (s.visibility='organization' AND EXISTS (SELECT 1 FROM core.organization_memberships m \
                  WHERE m.tenant_id=s.tenant_id AND m.organization_id=s.organization_id \
                    AND m.principal_id=$4 AND m.status='active')) \
             OR (s.visibility='private' AND ( \
                  EXISTS (SELECT 1 FROM core.space_memberships sm \
                          WHERE sm.tenant_id=s.tenant_id AND sm.space_id=s.id \
                            AND sm.principal_id=$4 AND sm.status='active') \
                  OR EXISTS (SELECT 1 FROM core.organization_memberships m \
                             WHERE m.tenant_id=s.tenant_id AND m.organization_id=s.organization_id \
                               AND m.principal_id=$4 AND m.status='active' \
                               AND m.member_role IN ('owner','admin'))))) \
         ORDER BY s.id DESC LIMIT $5",
    )
    .bind(tenant_id.as_uuid())
    .bind(cursor.map(|value| value.id()))
    .bind(is_admin)
    .bind(actor.as_uuid())
    .bind(fetch_limit)
    .fetch_all(tx.executor())
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(space_from_row(row)?);
    }
    let next_cursor = if rows.len() > limit.value() as usize {
        items.truncate(limit.value() as usize);
        let last = items.last().ok_or(KernelError::Crypto)?;
        Some(KeysetCursor::new(CursorEntity::Space, last.id.as_uuid())?.encode())
    } else {
        None
    };
    tx.commit().await?;
    Ok(ListResponse::new(items, next_cursor))
}

pub async fn create_space(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    request: SpaceCreateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Space, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let organization = find_organization(tx.executor(), request.organization_id)
        .await?
        .ok_or_else(|| not_found("organization not found"))?;
    let decision =
        Wave1Guard::require_org_manager(tx.executor(), tenant_id, organization.id, actor).await?;
    if let GuardDecision::Denied { reason_code } = decision {
        return Err(deny_request(
            pools,
            tx,
            actor,
            DeniedContext {
                action: "space.create",
                resource_kind: "organization",
                resource_id: Some(organization.id.as_uuid()),
                reason_code,
            },
        )
        .await?);
    }
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_SPACES,
        idempotency.as_ref(),
    )
    .await?
    {
        let space: Space = decode(body)?;
        tx.commit().await?;
        return Ok(space);
    }
    let locked_status =
        lock_organization_status_for_share(tx.executor(), tenant_id, organization.id)
            .await?
            .ok_or_else(|| not_found("organization not found"))?;
    if locked_status != OrganizationStatus::Active {
        return Err(conflict("organization is not active"));
    }
    validate_name(&request.name)?;
    let space_id = SpaceId::new_v7();
    let row = sqlx::query(
        "INSERT INTO core.spaces (id,tenant_id,organization_id,slug,name,visibility,status) \
         VALUES ($1,$2,$3,$4,$5,$6,'active') \
         RETURNING id::text AS id_text, tenant_id::text AS tenant_text, \
         organization_id::text AS organization_text, slug, name, visibility, status, \
         created_at, updated_at, deleted_at",
    )
    .bind(space_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(organization.id.as_uuid())
    .bind(request.slug.as_str())
    .bind(&request.name)
    .bind(visibility_as_str(request.visibility))
    .fetch_one(tx.executor())
    .await?;
    let space = space_from_row(&row)?;
    sqlx::query(
        "INSERT INTO core.space_configurations \
         (id,tenant_id,space_id,version,require_approval_for_high_risk,allow_agent_autonomy) \
         VALUES ($1,$2,$3,1,TRUE,FALSE)",
    )
    .bind(SpaceConfigId::new_v7().as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(space.id.as_uuid())
    .execute(tx.executor())
    .await?;
    record_allowed_write(
        tx.executor(),
        tenant_id,
        actor,
        AllowedWrite {
            event_type: EVENT_SPACE_CREATED,
            entity_type: EntityType::Space,
            entity_id: space.id,
            operation: EventOperation::Created,
            resource_kind: "space",
            resource_id: space.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_SPACES,
        idempotency.as_ref(),
        StoredResponse {
            status: 201,
            body: encode(&space)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(space)
}

pub async fn get_space(
    pools: &DbPools,
    session: &AuthenticatedSession,
    space_id: SpaceId,
) -> Result<Space, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let space = find_space(tx.executor(), tenant_id, space_id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if space.status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    let allowed = Wave1Guard::can_read_space(tx.executor(), tenant_id, actor, &space).await?;
    if !allowed {
        return Err(deny_request(
            pools,
            tx,
            actor,
            DeniedContext {
                action: "space.read",
                resource_kind: "space",
                resource_id: Some(space.id.as_uuid()),
                reason_code: REASON_SPACE_NOT_VISIBLE,
            },
        )
        .await?);
    }
    tx.commit().await?;
    Ok(space)
}

pub async fn update_space(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    space_id: SpaceId,
    request: SpaceUpdateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Space, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let space = find_space(tx.executor(), tenant_id, space_id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if space.status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    let decision =
        Wave1Guard::require_org_manager(tx.executor(), tenant_id, space.organization_id, actor)
            .await?;
    if let GuardDecision::Denied { reason_code } = decision {
        return Err(deny_request(
            pools,
            tx,
            actor,
            DeniedContext {
                action: "space.update",
                resource_kind: "space",
                resource_id: Some(space.id.as_uuid()),
                reason_code,
            },
        )
        .await?);
    }
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_SPACE,
        idempotency.as_ref(),
    )
    .await?
    {
        let space: Space = decode(body)?;
        tx.commit().await?;
        return Ok(space);
    }
    let locked_status = lock_space_status_for_update(tx.executor(), tenant_id, space.id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if locked_status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    if locked_status == SpaceStatus::Archived {
        return Err(conflict("archived space cannot be modified"));
    }
    if let Some(name) = &request.name {
        validate_name(name)?;
    }
    let updated_rows = sqlx::query(
        "UPDATE core.spaces SET slug=COALESCE($1::text,slug), name=COALESCE($2::text,name), \
         visibility=COALESCE($3::text,visibility), updated_at=now(), version=version+1 \
         WHERE id=$4 AND tenant_id=$5 AND status='active'",
    )
    .bind(request.slug.as_ref().map(jixia_contracts::Slug::as_str))
    .bind(request.name.as_deref())
    .bind(request.visibility.map(visibility_as_str))
    .bind(space.id.as_uuid())
    .bind(tenant_id.as_uuid())
    .execute(tx.executor())
    .await?
    .rows_affected();
    if updated_rows != 1 {
        return Err(conflict("archived space cannot be modified"));
    }
    let updated = find_space(tx.executor(), tenant_id, space.id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write(
        tx.executor(),
        tenant_id,
        actor,
        AllowedWrite {
            event_type: EVENT_SPACE_UPDATED,
            entity_type: EntityType::Space,
            entity_id: updated.id,
            operation: EventOperation::Updated,
            resource_kind: "space",
            resource_id: updated.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_SPACE,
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

pub async fn transition_space(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    space_id: SpaceId,
    request: StateTransitionRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Space, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let space = find_space(tx.executor(), tenant_id, space_id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    let decision =
        Wave1Guard::require_org_manager(tx.executor(), tenant_id, space.organization_id, actor)
            .await?;
    if let GuardDecision::Denied { reason_code } = decision {
        return Err(deny_request(
            pools,
            tx,
            actor,
            DeniedContext {
                action: "space.transition",
                resource_kind: "space",
                resource_id: Some(space.id.as_uuid()),
                reason_code,
            },
        )
        .await?);
    }
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_SPACE_TRANSITIONS,
        idempotency.as_ref(),
    )
    .await?
    {
        let space: Space = decode(body)?;
        tx.commit().await?;
        return Ok(space);
    }
    let locked_status = lock_space_status_for_update(tx.executor(), tenant_id, space.id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    let expected_status = space_status_as_str(locked_status);
    let next_status = match request.to_status.as_str() {
        "active" => SpaceStatus::Active,
        "archived" => SpaceStatus::Archived,
        "deleted" => SpaceStatus::Deleted,
        _ => return Err(validation_failed("invalid space status")),
    };
    let next_status = apply_space_transition(locked_status, next_status)
        .map_err(|_| invalid_transition("invalid state transition"))?;
    let updated_rows = if next_status == SpaceStatus::Deleted {
        sqlx::query(
            "UPDATE core.spaces SET status='deleted', deleted_at=now(), updated_at=now(), \
             version=version+1 WHERE id=$1 AND tenant_id=$2 AND status=$3",
        )
        .bind(space.id.as_uuid())
        .bind(tenant_id.as_uuid())
        .bind(expected_status)
        .execute(tx.executor())
        .await?
        .rows_affected()
    } else {
        sqlx::query(
            "UPDATE core.spaces SET status=$1, updated_at=now(), version=version+1 \
             WHERE id=$2 AND tenant_id=$3 AND status=$4",
        )
        .bind(space_status_as_str(next_status))
        .bind(space.id.as_uuid())
        .bind(tenant_id.as_uuid())
        .bind(expected_status)
        .execute(tx.executor())
        .await?
        .rows_affected()
    };
    if updated_rows != 1 {
        return Err(invalid_transition("invalid state transition"));
    }
    let updated = find_space(tx.executor(), tenant_id, space.id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write(
        tx.executor(),
        tenant_id,
        actor,
        AllowedWrite {
            event_type: EVENT_SPACE_TRANSITIONED,
            entity_type: EntityType::Space,
            entity_id: updated.id,
            operation: EventOperation::Transitioned,
            resource_kind: "space",
            resource_id: updated.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_SPACE_TRANSITIONS,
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

pub async fn list_space_policies(
    pools: &DbPools,
    session: &AuthenticatedSession,
    space_id: SpaceId,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<SpacePolicy>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let space = find_space(tx.executor(), tenant_id, space_id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if space.status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    let decision =
        Wave1Guard::require_org_manager(tx.executor(), tenant_id, space.organization_id, actor)
            .await?;
    if let GuardDecision::Denied { reason_code } = decision {
        return Err(deny_request(
            pools,
            tx,
            actor,
            DeniedContext {
                action: "space_policy.list",
                resource_kind: "space",
                resource_id: Some(space.id.as_uuid()),
                reason_code,
            },
        )
        .await?);
    }
    let fetch_limit = i64::from(limit.value()) + 1;
    let rows = sqlx::query(
        "SELECT p.id::text AS id_text, p.tenant_id::text AS tenant_text, \
         p.space_id::text AS space_text, p.effect, p.principal_id::text AS principal_text, \
         p.principal_kind, owner.kind AS owner_kind, p.capability_id, p.created_at, p.updated_at \
         FROM core.space_policies p \
         LEFT JOIN core.principals owner ON owner.tenant_id=p.tenant_id AND owner.id=p.principal_id \
         WHERE p.tenant_id=$1 AND p.space_id=$2 AND ($3::uuid IS NULL OR p.id < $3::uuid) \
         ORDER BY p.id DESC LIMIT $4",
    )
    .bind(tenant_id.as_uuid())
    .bind(space.id.as_uuid())
    .bind(cursor.map(|value| value.id()))
    .bind(fetch_limit)
    .fetch_all(tx.executor())
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(space_policy_from_row(row)?);
    }
    let next_cursor = if rows.len() > limit.value() as usize {
        items.truncate(limit.value() as usize);
        let last = items.last().ok_or(KernelError::Crypto)?;
        Some(KeysetCursor::new(CursorEntity::SpacePolicy, last.id.as_uuid())?.encode())
    } else {
        None
    };
    tx.commit().await?;
    Ok(ListResponse::new(items, next_cursor))
}

pub async fn create_space_policy(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    space_id: SpaceId,
    request: SpacePolicyCreateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<SpacePolicy, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let space = find_space(tx.executor(), tenant_id, space_id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if space.status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    let decision =
        Wave1Guard::require_org_manager(tx.executor(), tenant_id, space.organization_id, actor)
            .await?;
    if let GuardDecision::Denied { reason_code } = decision {
        return Err(deny_request(
            pools,
            tx,
            actor,
            DeniedContext {
                action: "space_policy.create",
                resource_kind: "space",
                resource_id: Some(space.id.as_uuid()),
                reason_code,
            },
        )
        .await?);
    }
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_SPACE_POLICIES,
        idempotency.as_ref(),
    )
    .await?
    {
        let policy: SpacePolicy = decode(body)?;
        tx.commit().await?;
        return Ok(policy);
    }
    let locked_status = lock_space_status_for_share(tx.executor(), tenant_id, space.id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if locked_status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    let principal_id = match request.principal_id {
        PatchField::Value(id) => Some(id),
        PatchField::Missing | PatchField::Null => None,
    };
    let principal_kind = match request.principal_kind {
        PatchField::Value(kind) => Some(kind),
        PatchField::Missing | PatchField::Null => None,
    };
    validate_policy_target(principal_id, principal_kind)?;
    if let Some(id) = principal_id {
        let existing = find_principal(tx.executor(), id)
            .await?
            .ok_or_else(|| not_found("principal not found"))?;
        if existing.id != id {
            return Err(not_found("principal not found"));
        }
    }
    let policy_id = SpacePolicyId::new_v7();
    sqlx::query(
        "INSERT INTO core.space_policies \
         (id,tenant_id,space_id,effect,principal_id,principal_kind,capability_id) \
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(policy_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(space.id.as_uuid())
    .bind(policy_effect_as_str(request.effect))
    .bind(principal_id.map(|id| id.as_uuid()))
    .bind(principal_kind.map(|kind| kind.as_str()))
    .bind(request.capability_id.as_str())
    .execute(tx.executor())
    .await?;
    let policy = find_space_policy(tx.executor(), tenant_id, space.id, policy_id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write(
        tx.executor(),
        tenant_id,
        actor,
        AllowedWrite {
            event_type: EVENT_SPACE_POLICY_CREATED,
            entity_type: EntityType::SpacePolicy,
            entity_id: policy.id,
            operation: EventOperation::Created,
            resource_kind: "space_policy",
            resource_id: policy.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_SPACE_POLICIES,
        idempotency.as_ref(),
        StoredResponse {
            status: 201,
            body: encode(&policy)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(policy)
}

pub async fn update_space_policy(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    space_id: SpaceId,
    policy_id: SpacePolicyId,
    request: SpacePolicyUpdateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<SpacePolicy, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let space = find_space(tx.executor(), tenant_id, space_id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if space.status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    let decision =
        Wave1Guard::require_org_manager(tx.executor(), tenant_id, space.organization_id, actor)
            .await?;
    if let GuardDecision::Denied { reason_code } = decision {
        return Err(deny_request(
            pools,
            tx,
            actor,
            DeniedContext {
                action: "space_policy.update",
                resource_kind: "space_policy",
                resource_id: Some(policy_id.as_uuid()),
                reason_code,
            },
        )
        .await?);
    }
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_SPACE_POLICY,
        idempotency.as_ref(),
    )
    .await?
    {
        let policy: SpacePolicy = decode(body)?;
        tx.commit().await?;
        return Ok(policy);
    }
    let locked_status = lock_space_status_for_share(tx.executor(), tenant_id, space.id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if locked_status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    let policy = lock_space_policy_for_update(tx.executor(), tenant_id, space.id, policy_id)
        .await?
        .ok_or_else(|| not_found("space policy not found"))?;
    let effect = request.effect.unwrap_or(policy.effect);
    let capability_id = request
        .capability_id
        .unwrap_or_else(|| policy.capability_id.clone());
    let principal_id = match request.principal_id {
        PatchField::Missing => policy.principal_id,
        PatchField::Null => None,
        PatchField::Value(id) => Some(id),
    };
    let principal_kind = match request.principal_kind {
        PatchField::Missing => policy.principal_kind,
        PatchField::Null => None,
        PatchField::Value(kind) => Some(kind),
    };
    validate_policy_target(principal_id, principal_kind)?;
    if let Some(id) = principal_id {
        let existing = find_principal(tx.executor(), id)
            .await?
            .ok_or_else(|| not_found("principal not found"))?;
        if existing.id != id {
            return Err(not_found("principal not found"));
        }
    }
    let updated_rows = sqlx::query(
        "UPDATE core.space_policies SET effect=$1, principal_id=$2, principal_kind=$3, \
         capability_id=$4, updated_at=now(), version=version+1 \
         WHERE id=$5 AND space_id=$6 AND tenant_id=$7",
    )
    .bind(policy_effect_as_str(effect))
    .bind(principal_id.map(|id| id.as_uuid()))
    .bind(principal_kind.map(|kind| kind.as_str()))
    .bind(capability_id.as_str())
    .bind(policy.id.as_uuid())
    .bind(space.id.as_uuid())
    .bind(tenant_id.as_uuid())
    .execute(tx.executor())
    .await?
    .rows_affected();
    if updated_rows != 1 {
        return Err(KernelError::Crypto);
    }
    let updated = find_space_policy(tx.executor(), tenant_id, space.id, policy.id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write(
        tx.executor(),
        tenant_id,
        actor,
        AllowedWrite {
            event_type: EVENT_SPACE_POLICY_UPDATED,
            entity_type: EntityType::SpacePolicy,
            entity_id: updated.id,
            operation: EventOperation::Updated,
            resource_kind: "space_policy",
            resource_id: updated.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_SPACE_POLICY,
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

pub async fn get_space_configuration(
    pools: &DbPools,
    session: &AuthenticatedSession,
    space_id: SpaceId,
) -> Result<SpaceConfiguration, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let space = find_space(tx.executor(), tenant_id, space_id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if space.status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    let decision =
        Wave1Guard::require_org_manager(tx.executor(), tenant_id, space.organization_id, actor)
            .await?;
    if let GuardDecision::Denied { reason_code } = decision {
        return Err(deny_request(
            pools,
            tx,
            actor,
            DeniedContext {
                action: "space_configuration.read",
                resource_kind: "space",
                resource_id: Some(space.id.as_uuid()),
                reason_code,
            },
        )
        .await?);
    }
    let row = sqlx::query(
        "SELECT id::text AS id_text, tenant_id::text AS tenant_text, \
         space_id::text AS space_text, version, require_approval_for_high_risk, \
         allow_agent_autonomy, created_at, updated_at \
         FROM core.space_configurations WHERE tenant_id=$1 AND space_id=$2",
    )
    .bind(tenant_id.as_uuid())
    .bind(space.id.as_uuid())
    .fetch_optional(tx.executor())
    .await?
    .ok_or_else(|| not_found("space configuration not found"))?;
    let configuration = space_configuration_from_row(&row)?;
    tx.commit().await?;
    Ok(configuration)
}

pub async fn put_space_configuration(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    space_id: SpaceId,
    request: SpaceConfigurationPutRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<SpaceConfiguration, KernelError> {
    if request.version == 0 {
        return Err(validation_failed("version must be at least 1"));
    }
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let space = find_space(tx.executor(), tenant_id, space_id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if space.status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    let decision =
        Wave1Guard::require_org_manager(tx.executor(), tenant_id, space.organization_id, actor)
            .await?;
    if let GuardDecision::Denied { reason_code } = decision {
        return Err(deny_request(
            pools,
            tx,
            actor,
            DeniedContext {
                action: "space_configuration.update",
                resource_kind: "space",
                resource_id: Some(space.id.as_uuid()),
                reason_code,
            },
        )
        .await?);
    }
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Put,
        ROUTE_SPACE_CONFIGURATION,
        idempotency.as_ref(),
    )
    .await?
    {
        let configuration: SpaceConfiguration = decode(body)?;
        tx.commit().await?;
        return Ok(configuration);
    }
    let locked_status = lock_space_status_for_share(tx.executor(), tenant_id, space.id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if locked_status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    let row = sqlx::query(
        "SELECT id::text AS id_text, tenant_id::text AS tenant_text, \
         space_id::text AS space_text, version, require_approval_for_high_risk, \
         allow_agent_autonomy, created_at, updated_at \
         FROM core.space_configurations WHERE tenant_id=$1 AND space_id=$2 FOR NO KEY UPDATE",
    )
    .bind(tenant_id.as_uuid())
    .bind(space.id.as_uuid())
    .fetch_optional(tx.executor())
    .await?
    .ok_or_else(|| not_found("space configuration not found"))?;
    let current = space_configuration_from_row(&row)?;
    let next_version = match next_configuration_version(current.version, request.version) {
        Ok(version) => version,
        Err(error) => return Err(KernelError::from(error)),
    };
    let next_version = i32::try_from(next_version).map_err(|_| KernelError::Crypto)?;
    let expected_version = i32::try_from(current.version).map_err(|_| KernelError::Crypto)?;
    let row = sqlx::query(
        "UPDATE core.space_configurations \
         SET version=$1, require_approval_for_high_risk=$2, allow_agent_autonomy=$3, updated_at=now() \
         WHERE tenant_id=$4 AND space_id=$5 AND version=$6 \
         RETURNING id::text AS id_text, tenant_id::text AS tenant_text, \
         space_id::text AS space_text, version, require_approval_for_high_risk, \
         allow_agent_autonomy, created_at, updated_at",
    )
    .bind(next_version)
    .bind(request.require_approval_for_high_risk)
    .bind(request.allow_agent_autonomy)
    .bind(tenant_id.as_uuid())
    .bind(space.id.as_uuid())
    .bind(expected_version)
    .fetch_optional(tx.executor())
    .await?
    .ok_or(KernelError::Request {
        code: ErrorCode::PreconditionFailed,
        detail: "space configuration version mismatch",
    })?;
    let updated = space_configuration_from_row(&row)?;
    record_allowed_write(
        tx.executor(),
        tenant_id,
        actor,
        AllowedWrite {
            event_type: EVENT_SPACE_CONFIGURATION_UPDATED,
            entity_type: EntityType::SpaceConfiguration,
            entity_id: updated.id,
            operation: EventOperation::Updated,
            resource_kind: "space_configuration",
            resource_id: updated.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Put,
        ROUTE_SPACE_CONFIGURATION,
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
