use crate::auth::storage::{
    find_organization, find_principal, find_principal_for_path,
    lock_organization_status_for_update, lock_principal_for_share,
    lock_principal_status_for_update, organization_from_row, principal_from_row,
};
use crate::auth::{decode, encode, AuthService, AuthenticatedSession};
use crate::idempotency::{persist, replay, IdempotencyRequest, StoredResponse};
use crate::outbox::{
    record_allowed_write_attributed, AllowedWrite, EVENT_CREDENTIAL_CREATED,
    EVENT_CREDENTIAL_REVOKED, EVENT_ORGANIZATION_CREATED, EVENT_ORGANIZATION_TRANSITIONED,
    EVENT_ORGANIZATION_UPDATED, EVENT_PRINCIPAL_CREATED, EVENT_PRINCIPAL_TRANSITIONED,
    EVENT_PRINCIPAL_UPDATED, EVENT_TENANT_UPDATED,
};
use crate::pdp::{enforce_pep, now_from_db, BatchPdpEvaluator, PepRequest, PrincipalSnapshot};
use crate::{DbPools, KernelError};
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{
    transition_credential as apply_credential_transition,
    transition_organization as apply_organization_transition,
    transition_principal as apply_principal_transition, Credential, CredentialCreateRequest,
    CredentialId, CredentialStatus, CursorEntity, EntityType, ErrorCode, EventOperation,
    KeysetCursor, ListResponse, MembershipId, Organization, OrganizationCreateRequest,
    OrganizationId, OrganizationKind, OrganizationStatus, OrganizationUpdateRequest, PageLimit,
    PatchField, Principal, PrincipalCreateRequest, PrincipalId, PrincipalKind, PrincipalStatus,
    PrincipalUpdateRequest, Slug, StateTransitionRequest, Tenant, TenantId, TenantUpdateRequest,
    UtcTimestamp,
};
use jixia_contracts::{Decision, ResourceScope};
use jixia_domain_authz::catalog::{
    CREDENTIAL_IDENTITY_MANAGE, CREDENTIAL_IDENTITY_READ, ORGANIZATION_CREATE,
    ORGANIZATION_LIFECYCLE_MANAGE, ORGANIZATION_READ, PRINCIPAL_IDENTITY_MANAGE,
    PRINCIPAL_IDENTITY_READ, PRINCIPAL_SELF_MANAGE, PRINCIPAL_SELF_READ, TENANT_SETTINGS_MANAGE,
    TENANT_SETTINGS_READ,
};
use jixia_domain_authz::ChunkedVisiblePage;
use jixia_domain_identity::{
    credential_kind_as_str, credential_status_as_str, normalize_email, organization_status_as_str,
    parse_credential_kind, parse_credential_status, parse_tenant_status, personal_org_name,
    principal_status_as_str, validate_credential_secret, validate_name, validate_tenant_update,
    IdempotencyMethod, IdempotencyScope,
};
use secrecy::SecretString;
use sqlx::{postgres::PgRow, Row};

const ROUTE_TENANT: &str = "/api/v1/tenant";
const ROUTE_ORGANIZATIONS: &str = "/api/v1/organizations";
const ROUTE_ORGANIZATION: &str = "/api/v1/organizations/{organization_id}";
const ROUTE_ORGANIZATION_TRANSITIONS: &str = "/api/v1/organizations/{organization_id}/transitions";
const ROUTE_PRINCIPALS: &str = "/api/v1/principals";
const ROUTE_PRINCIPAL: &str = "/api/v1/principals/{principal_id}";
const ROUTE_PRINCIPAL_TRANSITIONS: &str = "/api/v1/principals/{principal_id}/transitions";
const ROUTE_CREDENTIALS: &str = "/api/v1/principals/{principal_id}/credentials";
const ROUTE_CREDENTIAL_REVOKE: &str =
    "/api/v1/principals/{principal_id}/credentials/{credential_id}/revoke";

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

fn tenant_from_row(row: &PgRow) -> Result<Tenant, KernelError> {
    let status = parse_tenant_status(&row.try_get::<String, _>("status")?)?;
    Ok(Tenant {
        id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("id_text")?))?,
        slug: Slug::parse(&row.try_get::<String, _>("slug")?)?,
        name: row.try_get("name")?,
        status,
        allow_self_registration: row.try_get("allow_self_registration")?,
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
        updated_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("updated_at")?.to_jiff(),
        ),
    })
}

fn credential_from_row(row: &PgRow, principal_id: PrincipalId) -> Result<Credential, KernelError> {
    let credential_kind = parse_credential_kind(&row.try_get::<String, _>("credential_kind")?)?;
    let status = parse_credential_status(&row.try_get::<String, _>("status")?)?;
    let expires_at: Option<SqlTimestamp> = row.try_get("expires_at")?;
    let revoked_at: Option<SqlTimestamp> = row.try_get("revoked_at")?;
    Ok(Credential {
        id: CredentialId::parse(&format!("crd_{}", row.try_get::<String, _>("id_text")?))?,
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))?,
        principal_id,
        credential_kind,
        status,
        expires_at: expires_at.map(|value| UtcTimestamp::from_jiff(value.to_jiff())),
        revoked_at: revoked_at.map(|value| UtcTimestamp::from_jiff(value.to_jiff())),
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
    })
}

fn store_next_cursor<T>(
    items: &mut Vec<T>,
    rows_len: usize,
    limit: PageLimit,
    entity: CursorEntity,
    id_of: impl Fn(&T) -> uuid::Uuid,
) -> Result<Option<String>, KernelError> {
    if rows_len > limit.value() as usize {
        items.truncate(limit.value() as usize);
        let last = items.last().ok_or(KernelError::Crypto)?;
        let cursor = KeysetCursor::new(entity, id_of(last))?;
        Ok(Some(cursor.encode()))
    } else {
        Ok(None)
    }
}

pub async fn get_self_tenant(
    pools: &DbPools,
    session: &AuthenticatedSession,
) -> Result<Tenant, KernelError> {
    let tx = pools.begin_tenant_tx(session.context.clone()).await?;
    let tenant_id = tx.tenant_id();
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let (mut tx, _authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: TENANT_SETTINGS_READ,
            action: "tenant.read",
            resource_kind: "tenant",
            resource_id: Some(tenant_id.as_uuid()),
            scope: ResourceScope::Tenant { tenant_id },
        },
    )
    .await?;
    let row = sqlx::query(
        "SELECT id::text AS id_text, slug, name, status, allow_self_registration, created_at, updated_at \
         FROM core.tenants WHERE id=$1",
    )
    .bind(tenant_id.as_uuid())
    .fetch_optional(tx.executor())
    .await?
    .ok_or_else(|| not_found("tenant not found"))?;
    let tenant = tenant_from_row(&row)?;
    tx.commit().await?;
    Ok(tenant)
}

pub async fn update_self_tenant(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    request: TenantUpdateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Tenant, KernelError> {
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
            capability_raw: TENANT_SETTINGS_MANAGE,
            action: "tenant.update",
            resource_kind: "tenant",
            resource_id: Some(tenant_id.as_uuid()),
            scope: ResourceScope::Tenant { tenant_id },
        },
    )
    .await?;
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_TENANT,
        idempotency.as_ref(),
    )
    .await?
    {
        let tenant: Tenant = decode(body)?;
        tx.commit().await?;
        return Ok(tenant);
    }
    validate_tenant_update(request.name.as_deref())?;
    let row = sqlx::query(
        "UPDATE core.tenants SET name=COALESCE($1::text,name), \
         allow_self_registration=COALESCE($2::boolean,allow_self_registration), \
         updated_at=now(), version=version+1 WHERE id=$3 \
         RETURNING id::text AS id_text, slug, name, status, allow_self_registration, created_at, updated_at",
    )
    .bind(request.name.as_deref())
    .bind(request.allow_self_registration)
    .bind(tenant_id.as_uuid())
    .fetch_one(tx.executor())
    .await?;
    let tenant = tenant_from_row(&row)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_TENANT_UPDATED,
            entity_type: EntityType::Tenant,
            entity_id: tenant.id,
            operation: EventOperation::Updated,
            resource_kind: "tenant",
            resource_id: tenant.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_TENANT,
        idempotency.as_ref(),
        StoredResponse {
            status: 200,
            body: encode(&tenant)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(tenant)
}

pub async fn list_organizations(
    pools: &DbPools,
    session: &AuthenticatedSession,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<Organization>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let evaluator = BatchPdpEvaluator::new(
        tx.executor(),
        tenant_id,
        &actor_snapshot,
        ORGANIZATION_READ,
        now,
    )
    .await?;
    let limit_usize = limit.value() as usize;
    let chunk = i64::from(limit.value()) + 20;
    let mut last_id = cursor.map(|value| value.id());
    let mut page = ChunkedVisiblePage::new(limit_usize);
    loop {
        let rows = sqlx::query(
            "SELECT o.id::text AS id_text, o.tenant_id::text AS tenant_text, o.organization_kind, \
             o.owner_principal_id::text AS owner_text, owner.kind AS owner_kind, o.slug, o.name, o.status, \
             o.created_at, o.updated_at \
             FROM core.organizations o \
             LEFT JOIN core.principals owner ON owner.tenant_id=o.tenant_id AND owner.id=o.owner_principal_id \
             WHERE o.tenant_id=$1::core.jixia_uuidv7 \
               AND ($2::uuid IS NULL OR o.id < $2::uuid) \
             ORDER BY o.id DESC LIMIT $3",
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
        let mut organizations = Vec::with_capacity(fetched);
        for row in &rows {
            let organization = organization_from_row(row)?;
            last_id = Some(organization.id.as_uuid());
            organizations.push(organization);
        }
        for organization in organizations {
            let scope = ResourceScope::Organization {
                tenant_id,
                organization_id: organization.id,
            };
            let evaluation = evaluator.evaluate_scope(&scope)?;
            if matches!(evaluation.decision, Decision::Allow) && !page.push(organization) {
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
        Some(KeysetCursor::new(CursorEntity::Organization, last.id.as_uuid())?.encode())
    } else {
        None
    };
    tx.commit().await?;
    Ok(ListResponse::new(visible, next_cursor))
}

pub async fn create_organization(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    request: OrganizationCreateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Organization, KernelError> {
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
            capability_raw: ORGANIZATION_CREATE,
            action: "organization.create",
            resource_kind: "organization",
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
        ROUTE_ORGANIZATIONS,
        idempotency.as_ref(),
    )
    .await?
    {
        let organization: Organization = decode(body)?;
        tx.commit().await?;
        return Ok(organization);
    }
    validate_name(&request.name)?;
    let organization_id = OrganizationId::new_v7();
    let row = sqlx::query(
        "INSERT INTO core.organizations (id,tenant_id,organization_kind,slug,name,status) \
         VALUES ($1,$2,'standard',$3,$4,'active') \
         RETURNING id::text AS id_text, tenant_id::text AS tenant_text, organization_kind, \
         NULL::text AS owner_text, NULL::text AS owner_kind, slug, name, status, created_at, updated_at",
    )
    .bind(organization_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(request.slug.as_str())
    .bind(&request.name)
    .fetch_one(tx.executor())
    .await?;
    let organization = organization_from_row(&row)?;
    sqlx::query(
        "INSERT INTO core.organization_memberships (id,tenant_id,organization_id,principal_id,member_role,status) \
         VALUES ($1,$2,$3,$4,'owner','active')",
    )
    .bind(MembershipId::new_v7().as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(organization.id.as_uuid())
    .bind(actor.as_uuid())
    .execute(tx.executor())
    .await?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_ORGANIZATION_CREATED,
            entity_type: EntityType::Organization,
            entity_id: organization.id,
            operation: EventOperation::Created,
            resource_kind: "organization",
            resource_id: organization.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_ORGANIZATIONS,
        idempotency.as_ref(),
        StoredResponse {
            status: 201,
            body: encode(&organization)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(organization)
}

pub async fn get_organization(
    pools: &DbPools,
    session: &AuthenticatedSession,
    organization_id: OrganizationId,
) -> Result<Organization, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let organization = find_organization(tx.executor(), organization_id)
        .await?
        .ok_or_else(|| not_found("organization not found"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let (tx, _authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: ORGANIZATION_READ,
            action: "organization.read",
            resource_kind: "organization",
            resource_id: Some(organization.id.as_uuid()),
            scope: ResourceScope::Organization {
                tenant_id,
                organization_id: organization.id,
            },
        },
    )
    .await?;
    tx.commit().await?;
    Ok(organization)
}

pub async fn update_organization(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    organization_id: OrganizationId,
    request: OrganizationUpdateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Organization, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let organization = find_organization(tx.executor(), organization_id)
        .await?
        .ok_or_else(|| not_found("organization not found"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let (mut tx, authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: ORGANIZATION_LIFECYCLE_MANAGE,
            action: "organization.update",
            resource_kind: "organization",
            resource_id: Some(organization.id.as_uuid()),
            scope: ResourceScope::Organization {
                tenant_id,
                organization_id: organization.id,
            },
        },
    )
    .await?;
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_ORGANIZATION,
        idempotency.as_ref(),
    )
    .await?
    {
        let organization: Organization = decode(body)?;
        tx.commit().await?;
        return Ok(organization);
    }
    let locked_status =
        lock_organization_status_for_update(tx.executor(), tenant_id, organization.id)
            .await?
            .ok_or_else(|| not_found("organization not found"))?;
    if locked_status == OrganizationStatus::Archived {
        return Err(conflict("archived organization cannot be modified"));
    }
    if let Some(name) = &request.name {
        validate_name(name)?;
    }
    let updated_rows = sqlx::query(
        "UPDATE core.organizations SET slug=COALESCE($1::text,slug), name=COALESCE($2::text,name), \
         updated_at=now(), version=version+1 WHERE id=$3 AND tenant_id=$4 AND status <> 'archived'",
    )
    .bind(request.slug.as_ref().map(Slug::as_str))
    .bind(request.name.as_deref())
    .bind(organization.id.as_uuid())
    .bind(tenant_id.as_uuid())
    .execute(tx.executor())
    .await?
    .rows_affected();
    if updated_rows != 1 {
        return Err(conflict("archived organization cannot be modified"));
    }
    let updated = find_organization(tx.executor(), organization.id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_ORGANIZATION_UPDATED,
            entity_type: EntityType::Organization,
            entity_id: updated.id,
            operation: EventOperation::Updated,
            resource_kind: "organization",
            resource_id: updated.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_ORGANIZATION,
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

pub async fn transition_organization(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    organization_id: OrganizationId,
    request: StateTransitionRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Organization, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let organization = find_organization(tx.executor(), organization_id)
        .await?
        .ok_or_else(|| not_found("organization not found"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let (mut tx, authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: ORGANIZATION_LIFECYCLE_MANAGE,
            action: "organization.transition",
            resource_kind: "organization",
            resource_id: Some(organization.id.as_uuid()),
            scope: ResourceScope::Organization {
                tenant_id,
                organization_id: organization.id,
            },
        },
    )
    .await?;
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_ORGANIZATION_TRANSITIONS,
        idempotency.as_ref(),
    )
    .await?
    {
        let organization: Organization = decode(body)?;
        tx.commit().await?;
        return Ok(organization);
    }
    let locked_status =
        lock_organization_status_for_update(tx.executor(), tenant_id, organization.id)
            .await?
            .ok_or_else(|| not_found("organization not found"))?;
    let expected_status = organization_status_as_str(locked_status);
    let next_status = match request.to_status.as_str() {
        "active" => OrganizationStatus::Active,
        "suspended" => OrganizationStatus::Suspended,
        "archived" => OrganizationStatus::Archived,
        _ => return Err(validation_failed("invalid organization status")),
    };
    if organization.organization_kind == OrganizationKind::Personal
        && next_status == OrganizationStatus::Archived
    {
        return Err(invalid_transition(
            "personal organization cannot be archived manually",
        ));
    }
    let next_status = apply_organization_transition(locked_status, next_status)
        .map_err(|_| invalid_transition("invalid state transition"))?;
    let updated_rows = sqlx::query(
        "UPDATE core.organizations SET status=$1, updated_at=now(), version=version+1 \
         WHERE id=$2 AND tenant_id=$3 AND status=$4",
    )
    .bind(organization_status_as_str(next_status))
    .bind(organization.id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(expected_status)
    .execute(tx.executor())
    .await?
    .rows_affected();
    if updated_rows != 1 {
        return Err(invalid_transition("invalid state transition"));
    }
    let updated = find_organization(tx.executor(), organization.id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_ORGANIZATION_TRANSITIONED,
            entity_type: EntityType::Organization,
            entity_id: updated.id,
            operation: EventOperation::Transitioned,
            resource_kind: "organization",
            resource_id: updated.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_ORGANIZATION_TRANSITIONS,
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

pub async fn list_principals(
    pools: &DbPools,
    session: &AuthenticatedSession,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<Principal>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let tx = pools.begin_tenant_tx(context).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let (mut tx, _authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: PRINCIPAL_IDENTITY_READ,
            action: "principal.list",
            resource_kind: "principal",
            resource_id: None,
            scope: ResourceScope::Tenant { tenant_id },
        },
    )
    .await?;
    let fetch_limit = i64::from(limit.value()) + 1;
    let rows = sqlx::query(
        "SELECT id::text AS id_text, tenant_id::text AS tenant_text, kind, email, display_name, \
         status, created_at, updated_at FROM core.principals \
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
        items.push(principal_from_row(row)?);
    }
    let next_cursor = store_next_cursor(
        &mut items,
        rows.len(),
        limit,
        CursorEntity::Principal,
        |principal| principal.id.as_uuid(),
    )?;
    tx.commit().await?;
    Ok(ListResponse::new(items, next_cursor))
}

pub async fn create_principal(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    request: PrincipalCreateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Principal, KernelError> {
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
            capability_raw: PRINCIPAL_IDENTITY_MANAGE,
            action: "principal.create",
            resource_kind: "principal",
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
        ROUTE_PRINCIPALS,
        idempotency.as_ref(),
    )
    .await?
    {
        let principal: Principal = decode(body)?;
        tx.commit().await?;
        return Ok(principal);
    }
    validate_name(&request.display_name)?;
    let email = match &request.email {
        PatchField::Value(raw) => Some(normalize_email(raw)?),
        PatchField::Missing | PatchField::Null => None,
    };
    let principal_id = PrincipalId::new_v7(request.kind);
    let row = sqlx::query(
        "INSERT INTO core.principals (id,tenant_id,kind,email,display_name,status) \
         VALUES ($1,$2,$3,$4,$5,'active') \
         RETURNING id::text AS id_text, tenant_id::text AS tenant_text, kind, email, display_name, \
         status, created_at, updated_at",
    )
    .bind(principal_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(request.kind.as_str())
    .bind(email.as_deref())
    .bind(&request.display_name)
    .fetch_one(tx.executor())
    .await?;
    let principal = principal_from_row(&row)?;
    if request.kind == PrincipalKind::Human {
        let organization_id = OrganizationId::new_v7();
        sqlx::query(
            "INSERT INTO core.organizations (id,tenant_id,organization_kind,owner_principal_id,slug,name,status) \
             VALUES ($1,$2,'personal',$3,$4,$5,'active')",
        )
        .bind(organization_id.as_uuid())
        .bind(tenant_id.as_uuid())
        .bind(principal.id.as_uuid())
        .bind(format!("personal-{}", principal.id.as_uuid()))
        .bind(personal_org_name(&request.display_name))
        .execute(tx.executor())
        .await?;
        sqlx::query(
            "INSERT INTO core.organization_memberships (id,tenant_id,organization_id,principal_id,member_role,status) \
             VALUES ($1,$2,$3,$4,'owner','active')",
        )
        .bind(MembershipId::new_v7().as_uuid())
        .bind(tenant_id.as_uuid())
        .bind(organization_id.as_uuid())
        .bind(principal.id.as_uuid())
        .execute(tx.executor())
        .await?;
    }
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_PRINCIPAL_CREATED,
            entity_type: EntityType::Principal,
            entity_id: principal.id,
            operation: EventOperation::Created,
            resource_kind: "principal",
            resource_id: principal.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_PRINCIPALS,
        idempotency.as_ref(),
        StoredResponse {
            status: 201,
            body: encode(&principal)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(principal)
}

pub async fn get_principal(
    pools: &DbPools,
    session: &AuthenticatedSession,
    principal_id: PrincipalId,
) -> Result<Principal, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let principal = find_principal_for_path(tx.executor(), principal_id)
        .await?
        .ok_or_else(|| not_found("principal not found"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let capability_raw = if actor == principal.id {
        PRINCIPAL_SELF_READ
    } else {
        PRINCIPAL_IDENTITY_READ
    };
    let (tx, _authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw,
            action: "principal.read",
            resource_kind: "principal",
            resource_id: Some(principal.id.as_uuid()),
            scope: ResourceScope::Tenant { tenant_id },
        },
    )
    .await?;
    tx.commit().await?;
    Ok(principal)
}

pub async fn update_principal(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    principal_id: PrincipalId,
    request: PrincipalUpdateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Principal, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let target = find_principal_for_path(tx.executor(), principal_id)
        .await?
        .ok_or_else(|| not_found("principal not found"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let capability_raw = if actor == target.id {
        PRINCIPAL_SELF_MANAGE
    } else {
        PRINCIPAL_IDENTITY_MANAGE
    };
    let (mut tx, authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw,
            action: "principal.update",
            resource_kind: "principal",
            resource_id: Some(target.id.as_uuid()),
            scope: ResourceScope::Tenant { tenant_id },
        },
    )
    .await?;
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_PRINCIPAL,
        idempotency.as_ref(),
    )
    .await?
    {
        let principal: Principal = decode(body)?;
        tx.commit().await?;
        return Ok(principal);
    }
    let locked_status = lock_principal_status_for_update(tx.executor(), tenant_id, target.id)
        .await?
        .ok_or_else(|| not_found("principal not found"))?;
    if locked_status == PrincipalStatus::Revoked {
        return Err(conflict("revoked principal cannot be modified"));
    }
    if let Some(display_name) = &request.display_name {
        validate_name(display_name)?;
    }
    let (email_changed, email_value) = match &request.email {
        PatchField::Missing => (false, None),
        PatchField::Null => (true, None),
        PatchField::Value(raw) => (true, Some(normalize_email(raw)?)),
    };
    let updated_rows = sqlx::query(
        "UPDATE core.principals SET \
         email = CASE WHEN $1::boolean THEN $2::text ELSE email END, \
         display_name = COALESCE($3::text, display_name), \
         updated_at=now(), version=version+1 WHERE id=$4 AND tenant_id=$5 AND status <> 'revoked'",
    )
    .bind(email_changed)
    .bind(email_value.as_deref())
    .bind(request.display_name.as_deref())
    .bind(target.id.as_uuid())
    .bind(tenant_id.as_uuid())
    .execute(tx.executor())
    .await?
    .rows_affected();
    if updated_rows != 1 {
        return Err(conflict("revoked principal cannot be modified"));
    }
    let updated = find_principal(tx.executor(), target.id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_PRINCIPAL_UPDATED,
            entity_type: EntityType::Principal,
            entity_id: updated.id,
            operation: EventOperation::Updated,
            resource_kind: "principal",
            resource_id: updated.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_PRINCIPAL,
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

pub async fn transition_principal(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    principal_id: PrincipalId,
    request: StateTransitionRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Principal, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let target = find_principal_for_path(tx.executor(), principal_id)
        .await?
        .ok_or_else(|| not_found("principal not found"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let (mut tx, authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: PRINCIPAL_IDENTITY_MANAGE,
            action: "principal.transition",
            resource_kind: "principal",
            resource_id: Some(target.id.as_uuid()),
            scope: ResourceScope::Tenant { tenant_id },
        },
    )
    .await?;
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_PRINCIPAL_TRANSITIONS,
        idempotency.as_ref(),
    )
    .await?
    {
        let principal: Principal = decode(body)?;
        tx.commit().await?;
        return Ok(principal);
    }
    let locked_status = lock_principal_status_for_update(tx.executor(), tenant_id, target.id)
        .await?
        .ok_or_else(|| not_found("principal not found"))?;
    let expected_status = principal_status_as_str(locked_status);
    let next_status = match request.to_status.as_str() {
        "active" => PrincipalStatus::Active,
        "suspended" => PrincipalStatus::Suspended,
        "revoked" => PrincipalStatus::Revoked,
        _ => return Err(validation_failed("invalid principal status")),
    };
    let next_status = apply_principal_transition(locked_status, next_status)
        .map_err(|_| invalid_transition("invalid state transition"))?;
    let updated_rows = sqlx::query(
        "UPDATE core.principals SET status=$1, updated_at=now(), version=version+1 \
         WHERE id=$2 AND tenant_id=$3 AND status=$4",
    )
    .bind(principal_status_as_str(next_status))
    .bind(target.id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(expected_status)
    .execute(tx.executor())
    .await?
    .rows_affected();
    if updated_rows != 1 {
        return Err(invalid_transition("invalid state transition"));
    }
    if next_status == PrincipalStatus::Revoked {
        if target.kind == PrincipalKind::Human {
            sqlx::query(
                "UPDATE core.organizations SET status='archived', updated_at=now(), version=version+1 \
                 WHERE tenant_id=$1 AND owner_principal_id=$2 AND organization_kind='personal' \
                   AND status <> 'archived'",
            )
            .bind(tenant_id.as_uuid())
            .bind(target.id.as_uuid())
            .execute(tx.executor())
            .await?;
        }
        sqlx::query(
            "UPDATE runtime.auth_sessions SET status='revoked', revoked_at=now(), updated_at=now() \
             WHERE tenant_id=$1 AND principal_id=$2 AND status='active'",
        )
        .bind(tenant_id.as_uuid())
        .bind(target.id.as_uuid())
        .execute(tx.executor())
        .await?;
        sqlx::query(
            "UPDATE core.principal_credentials SET status='revoked', revoked_at=now(), updated_at=now(), version=version+1 \
             WHERE tenant_id=$1 AND principal_id=$2 AND status='active'",
        )
        .bind(tenant_id.as_uuid())
        .bind(target.id.as_uuid())
        .execute(tx.executor())
        .await?;
    } else if next_status == PrincipalStatus::Suspended {
        sqlx::query(
            "UPDATE runtime.auth_sessions SET status='revoked', revoked_at=now(), updated_at=now() \
             WHERE tenant_id=$1 AND principal_id=$2 AND status='active'",
        )
        .bind(tenant_id.as_uuid())
        .bind(target.id.as_uuid())
        .execute(tx.executor())
        .await?;
    }
    let updated = find_principal(tx.executor(), target.id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_PRINCIPAL_TRANSITIONED,
            entity_type: EntityType::Principal,
            entity_id: updated.id,
            operation: EventOperation::Transitioned,
            resource_kind: "principal",
            resource_id: updated.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_PRINCIPAL_TRANSITIONS,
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

pub async fn list_credentials(
    pools: &DbPools,
    session: &AuthenticatedSession,
    principal_id: PrincipalId,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<Credential>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let target = find_principal_for_path(tx.executor(), principal_id)
        .await?
        .ok_or_else(|| not_found("principal not found"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let capability_raw = if actor == target.id {
        PRINCIPAL_SELF_READ
    } else {
        CREDENTIAL_IDENTITY_READ
    };
    let (mut tx, _authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw,
            action: "credential.list",
            resource_kind: "principal",
            resource_id: Some(target.id.as_uuid()),
            scope: ResourceScope::Tenant { tenant_id },
        },
    )
    .await?;
    let fetch_limit = i64::from(limit.value()) + 1;
    let rows = sqlx::query(
        "SELECT id::text AS id_text, tenant_id::text AS tenant_text, credential_kind, status, \
         expires_at, revoked_at, created_at FROM core.principal_credentials \
         WHERE tenant_id=$1 AND principal_id=$2 AND ($3::uuid IS NULL OR id < $3::uuid) \
         ORDER BY id DESC LIMIT $4",
    )
    .bind(tenant_id.as_uuid())
    .bind(target.id.as_uuid())
    .bind(cursor.map(|value| value.id()))
    .bind(fetch_limit)
    .fetch_all(tx.executor())
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(credential_from_row(row, target.id)?);
    }
    let next_cursor = store_next_cursor(
        &mut items,
        rows.len(),
        limit,
        CursorEntity::Credential,
        |credential| credential.id.as_uuid(),
    )?;
    tx.commit().await?;
    Ok(ListResponse::new(items, next_cursor))
}

pub async fn create_credential(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    principal_id: PrincipalId,
    request: CredentialCreateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Credential, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let scope = IdempotencyScope::Tenant(tenant_id);

    let mut precheck = pools.begin_tenant_tx(context.clone()).await?;
    let pre_target = find_principal_for_path(precheck.executor(), principal_id)
        .await?
        .ok_or_else(|| not_found("principal not found"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let capability_raw = if actor == pre_target.id {
        PRINCIPAL_SELF_MANAGE
    } else {
        CREDENTIAL_IDENTITY_MANAGE
    };
    let (mut precheck, _authz) = enforce_pep(
        pools,
        precheck,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw,
            action: "credential.create",
            resource_kind: "principal",
            resource_id: Some(pre_target.id.as_uuid()),
            scope: ResourceScope::Tenant { tenant_id },
        },
    )
    .await?;
    if let Some(body) = replay(
        precheck.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_CREDENTIALS,
        idempotency.as_ref(),
    )
    .await?
    {
        let credential: Credential = decode(body)?;
        precheck.commit().await?;
        return Ok(credential);
    }
    if pre_target.status == PrincipalStatus::Revoked {
        return Err(conflict("revoked principal cannot receive credentials"));
    }
    validate_credential_secret(&request.secret)?;
    let expires_at = match request.expires_at {
        PatchField::Value(timestamp) => Some(timestamp),
        PatchField::Missing | PatchField::Null => None,
    };
    precheck.rollback().await?;

    let secret = SecretString::from(request.secret);
    let secret_hash = auth.hash_secret(secret).await?;
    let credential_id = CredentialId::new_v7();

    let mut tx = pools.begin_tenant_tx(context).await?;
    let target = find_principal_for_path(tx.executor(), principal_id)
        .await?
        .ok_or_else(|| not_found("principal not found"))?;
    let (mut tx, authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw,
            action: "credential.create",
            resource_kind: "principal",
            resource_id: Some(target.id.as_uuid()),
            scope: ResourceScope::Tenant { tenant_id },
        },
    )
    .await?;
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_CREDENTIALS,
        idempotency.as_ref(),
    )
    .await?
    {
        let credential: Credential = decode(body)?;
        tx.commit().await?;
        return Ok(credential);
    }
    let (locked_kind, locked_status) =
        lock_principal_for_share(tx.executor(), tenant_id, target.id)
            .await?
            .ok_or_else(|| not_found("principal not found"))?;
    if locked_kind != principal_id.kind() {
        return Err(not_found("principal not found"));
    }
    if locked_status == PrincipalStatus::Revoked {
        return Err(conflict("revoked principal cannot receive credentials"));
    }
    let row = sqlx::query(
        "INSERT INTO core.principal_credentials \
         (id,tenant_id,principal_id,credential_kind,secret_hash,status,expires_at) \
         VALUES ($1,$2,$3,$4,$5,'active',$6) \
         RETURNING id::text AS id_text, tenant_id::text AS tenant_text, credential_kind, status, \
         expires_at, revoked_at, created_at",
    )
    .bind(credential_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(target.id.as_uuid())
    .bind(credential_kind_as_str(request.credential_kind))
    .bind(&secret_hash)
    .bind(expires_at.map(|timestamp| SqlTimestamp::from(timestamp.as_jiff())))
    .fetch_one(tx.executor())
    .await?;
    let credential = credential_from_row(&row, target.id)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_CREDENTIAL_CREATED,
            entity_type: EntityType::Credential,
            entity_id: credential.id,
            operation: EventOperation::Created,
            resource_kind: "credential",
            resource_id: credential.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_CREDENTIALS,
        idempotency.as_ref(),
        StoredResponse {
            status: 201,
            body: encode(&credential)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(credential)
}

pub async fn revoke_credential(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    principal_id: PrincipalId,
    credential_id: CredentialId,
    idempotency: Option<IdempotencyRequest>,
) -> Result<Credential, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let target = find_principal_for_path(tx.executor(), principal_id)
        .await?
        .ok_or_else(|| not_found("principal not found"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let capability_raw = if actor == target.id {
        PRINCIPAL_SELF_MANAGE
    } else {
        CREDENTIAL_IDENTITY_MANAGE
    };
    let (mut tx, authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw,
            action: "credential.revoke",
            resource_kind: "credential",
            resource_id: Some(credential_id.as_uuid()),
            scope: ResourceScope::Tenant { tenant_id },
        },
    )
    .await?;
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_CREDENTIAL_REVOKE,
        idempotency.as_ref(),
    )
    .await?
    {
        let credential: Credential = decode(body)?;
        tx.commit().await?;
        return Ok(credential);
    }
    let row = sqlx::query(
        "SELECT id::text AS id_text, tenant_id::text AS tenant_text, credential_kind, status, \
         expires_at, revoked_at, created_at FROM core.principal_credentials \
         WHERE tenant_id=$1 AND principal_id=$2 AND id=$3 FOR NO KEY UPDATE",
    )
    .bind(tenant_id.as_uuid())
    .bind(target.id.as_uuid())
    .bind(credential_id.as_uuid())
    .fetch_optional(tx.executor())
    .await?
    .ok_or_else(|| not_found("credential not found"))?;
    let credential = credential_from_row(&row, target.id)?;
    let expected_status = credential_status_as_str(credential.status);
    apply_credential_transition(credential.status, CredentialStatus::Revoked)
        .map_err(|_| invalid_transition("invalid state transition"))?;
    let updated_rows = sqlx::query(
        "UPDATE core.principal_credentials \
         SET status='revoked', revoked_at=now(), updated_at=now(), version=version+1 \
         WHERE tenant_id=$1 AND principal_id=$2 AND id=$3 AND status=$4",
    )
    .bind(tenant_id.as_uuid())
    .bind(target.id.as_uuid())
    .bind(credential_id.as_uuid())
    .bind(expected_status)
    .execute(tx.executor())
    .await?
    .rows_affected();
    if updated_rows != 1 {
        return Err(invalid_transition("invalid state transition"));
    }
    let row = sqlx::query(
        "SELECT id::text AS id_text, tenant_id::text AS tenant_text, credential_kind, status, \
         expires_at, revoked_at, created_at FROM core.principal_credentials \
         WHERE tenant_id=$1 AND principal_id=$2 AND id=$3",
    )
    .bind(tenant_id.as_uuid())
    .bind(target.id.as_uuid())
    .bind(credential_id.as_uuid())
    .fetch_one(tx.executor())
    .await?;
    let revoked = credential_from_row(&row, target.id)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_CREDENTIAL_REVOKED,
            entity_type: EntityType::Credential,
            entity_id: revoked.id,
            operation: EventOperation::Revoked,
            resource_kind: "credential",
            resource_id: revoked.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_CREDENTIAL_REVOKE,
        idempotency.as_ref(),
        StoredResponse {
            status: 200,
            body: encode(&revoked)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(revoked)
}
