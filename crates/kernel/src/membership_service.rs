use crate::auth::storage::{
    find_organization, lock_organization_status_for_share, lock_principal_for_share,
};
use crate::auth::{decode, encode, AuthService, AuthenticatedSession};
use crate::idempotency::{persist, replay, IdempotencyRequest, StoredResponse};
use crate::locks::acquire_business_lock;
use crate::outbox::{
    record_allowed_write_attributed, AllowedWrite, EVENT_ORGANIZATION_MEMBERSHIP_CREATED,
    EVENT_ORGANIZATION_MEMBERSHIP_TRANSITIONED, EVENT_ORGANIZATION_MEMBERSHIP_UPDATED,
    EVENT_SPACE_MEMBERSHIP_CREATED, EVENT_SPACE_MEMBERSHIP_TRANSITIONED,
};
use crate::pdp::{
    builtin_capability, enforce_pep, evaluate_pdp, now_from_db, resolve_pep_evaluation,
    write_governance_deny, GovernanceDenyRequest, PepEvaluationContext, PepRequest,
    PrincipalSnapshot,
};
use crate::space_service::{find_space, lock_space_status_for_share};
use crate::{DbPools, KernelError};
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{
    CursorEntity, Decision, EntityType, ErrorCode, EventOperation, KeysetCursor, ListResponse,
    MemberRole, MembershipId, MembershipStatus, OrganizationId, OrganizationKind,
    OrganizationMembership, OrganizationMembershipCreateRequest,
    OrganizationMembershipUpdateRequest, OrganizationStatus, PageLimit, PrincipalId,
    PrincipalStatus, ResourceScope, SpaceId, SpaceMembership, SpaceMembershipCreateRequest,
    SpaceStatus, StateTransitionRequest, TenantId, UtcTimestamp,
};
use jixia_domain_authz::catalog::{
    MEMBERSHIP_ORGANIZATION_MANAGE, MEMBERSHIP_ORGANIZATION_READ, PRINCIPAL_SELF_MANAGE,
    SPACE_MEMBER_MANAGE, SPACE_MEMBER_READ,
};
use jixia_domain_identity::{
    member_role_as_str, membership_status_as_str, parse_member_role, parse_membership_status,
    parse_principal_kind, validate_membership_transition_actor, IdempotencyMethod,
    IdempotencyScope, MembershipTransitionError,
};
use sqlx::{postgres::PgRow, Row};

const ROUTE_ORGANIZATION_MEMBERSHIPS: &str = "/api/v1/organizations/{organization_id}/memberships";
const ROUTE_ORGANIZATION_MEMBERSHIP: &str =
    "/api/v1/organizations/{organization_id}/memberships/{membership_id}";
const ROUTE_ORGANIZATION_MEMBERSHIP_TRANSITIONS: &str =
    "/api/v1/organizations/{organization_id}/memberships/{membership_id}/transitions";
const ROUTE_SPACE_MEMBERSHIPS: &str = "/api/v1/spaces/{space_id}/memberships";
const ROUTE_SPACE_MEMBERSHIP_TRANSITIONS: &str =
    "/api/v1/spaces/{space_id}/memberships/{membership_id}/transitions";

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

const REASON_MEMBERSHIP_TRANSITION_FORBIDDEN: &str = "authz.membership_transition_forbidden";

fn rejection_error<T>(result: Result<T, KernelError>) -> KernelError {
    match result {
        Err(error) => error,
        Ok(_) => KernelError::Crypto,
    }
}

fn self_transition_live_allowed(
    from_status: MembershipStatus,
    to_status: MembershipStatus,
) -> bool {
    matches!(
        (from_status, to_status),
        (MembershipStatus::Invited, MembershipStatus::Active)
            | (MembershipStatus::Active, MembershipStatus::Left)
            | (MembershipStatus::Suspended, MembershipStatus::Left)
    )
}

fn self_transition_replay_candidate(
    from_status: MembershipStatus,
    to_status: MembershipStatus,
    has_idempotency_key: bool,
) -> bool {
    has_idempotency_key
        && matches!(
            (from_status, to_status),
            (MembershipStatus::Active, MembershipStatus::Active)
                | (MembershipStatus::Left, MembershipStatus::Left)
        )
}

async fn deny_membership_transition(
    pools: &DbPools,
    tx: crate::PgTenantTx<'_>,
    actor: PrincipalId,
    action: &'static str,
    resource_kind: &'static str,
    membership_id: MembershipId,
) -> Result<KernelError, KernelError> {
    let tenant_id = tx.tenant_id();
    tx.rollback().await?;
    write_governance_deny(
        pools,
        GovernanceDenyRequest {
            tenant_id,
            actor_principal_id: Some(actor),
            action,
            resource_kind,
            resource_id: Some(membership_id.as_uuid()),
            reason_code: REASON_MEMBERSHIP_TRANSITION_FORBIDDEN,
            delegated_by_principal_id: None,
        },
    )
    .await?;
    Ok(KernelError::Request {
        code: ErrorCode::Forbidden,
        detail: "forbidden",
    })
}

fn principal_id_from_row(
    row: &PgRow,
    id_column: &str,
    kind_column: &str,
) -> Result<PrincipalId, KernelError> {
    let id_text: String = row.try_get(id_column)?;
    let kind_text: String = row.try_get(kind_column)?;
    let kind = parse_principal_kind(&kind_text)?;
    Ok(PrincipalId::parse(&format!("{}{id_text}", kind.prefix()))?)
}

fn organization_membership_from_row(row: &PgRow) -> Result<OrganizationMembership, KernelError> {
    Ok(OrganizationMembership {
        id: MembershipId::parse(&format!("mbr_{}", row.try_get::<String, _>("id_text")?))?,
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))?,
        organization_id: OrganizationId::parse(&format!(
            "org_{}",
            row.try_get::<String, _>("organization_text")?
        ))?,
        principal_id: principal_id_from_row(row, "principal_text", "principal_kind")?,
        member_role: parse_member_role(&row.try_get::<String, _>("member_role")?)?,
        status: parse_membership_status(&row.try_get::<String, _>("status")?)?,
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
        updated_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("updated_at")?.to_jiff(),
        ),
    })
}

fn space_membership_from_row(row: &PgRow) -> Result<SpaceMembership, KernelError> {
    Ok(SpaceMembership {
        id: MembershipId::parse(&format!("mbr_{}", row.try_get::<String, _>("id_text")?))?,
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))?,
        space_id: SpaceId::parse(&format!("spc_{}", row.try_get::<String, _>("space_text")?))?,
        organization_id: OrganizationId::parse(&format!(
            "org_{}",
            row.try_get::<String, _>("organization_text")?
        ))?,
        principal_id: principal_id_from_row(row, "principal_text", "principal_kind")?,
        status: parse_membership_status(&row.try_get::<String, _>("status")?)?,
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
        updated_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("updated_at")?.to_jiff(),
        ),
    })
}

async fn find_organization_membership(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    organization_id: OrganizationId,
    membership_id: MembershipId,
) -> Result<Option<OrganizationMembership>, KernelError> {
    let row = sqlx::query(
        "SELECT m.id::text AS id_text, m.tenant_id::text AS tenant_text, \
         m.organization_id::text AS organization_text, m.principal_id::text AS principal_text, \
         p.kind AS principal_kind, m.member_role, m.status, m.created_at, m.updated_at \
         FROM core.organization_memberships m \
         LEFT JOIN core.principals p ON p.tenant_id=m.tenant_id AND p.id=m.principal_id \
         WHERE m.tenant_id=$1 AND m.organization_id=$2 AND m.id=$3",
    )
    .bind(tenant_id.as_uuid())
    .bind(organization_id.as_uuid())
    .bind(membership_id.as_uuid())
    .fetch_optional(conn)
    .await?;
    row.as_ref()
        .map(organization_membership_from_row)
        .transpose()
}

async fn lock_organization_membership_for_no_key_update(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    organization_id: OrganizationId,
    membership_id: MembershipId,
) -> Result<Option<OrganizationMembership>, KernelError> {
    let locked: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT id FROM core.organization_memberships \
         WHERE tenant_id=$1 AND organization_id=$2 AND id=$3 FOR NO KEY UPDATE",
    )
    .bind(tenant_id.as_uuid())
    .bind(organization_id.as_uuid())
    .bind(membership_id.as_uuid())
    .fetch_optional(&mut *conn)
    .await?;
    if locked.is_none() {
        return Ok(None);
    }
    find_organization_membership(conn, tenant_id, organization_id, membership_id).await
}

async fn find_space_membership(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
    membership_id: MembershipId,
) -> Result<Option<SpaceMembership>, KernelError> {
    let row = sqlx::query(
        "SELECT m.id::text AS id_text, m.tenant_id::text AS tenant_text, \
         m.space_id::text AS space_text, m.organization_id::text AS organization_text, \
         m.principal_id::text AS principal_text, p.kind AS principal_kind, m.status, \
         m.created_at, m.updated_at \
         FROM core.space_memberships m \
         LEFT JOIN core.principals p ON p.tenant_id=m.tenant_id AND p.id=m.principal_id \
         WHERE m.tenant_id=$1 AND m.space_id=$2 AND m.id=$3",
    )
    .bind(tenant_id.as_uuid())
    .bind(space_id.as_uuid())
    .bind(membership_id.as_uuid())
    .fetch_optional(conn)
    .await?;
    row.as_ref().map(space_membership_from_row).transpose()
}

async fn lock_space_membership_for_no_key_update(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    space_id: SpaceId,
    membership_id: MembershipId,
) -> Result<Option<SpaceMembership>, KernelError> {
    let locked: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT id FROM core.space_memberships \
         WHERE tenant_id=$1 AND space_id=$2 AND id=$3 FOR NO KEY UPDATE",
    )
    .bind(tenant_id.as_uuid())
    .bind(space_id.as_uuid())
    .bind(membership_id.as_uuid())
    .fetch_optional(&mut *conn)
    .await?;
    if locked.is_none() {
        return Ok(None);
    }
    find_space_membership(conn, tenant_id, space_id, membership_id).await
}

pub async fn list_organization_memberships(
    pools: &DbPools,
    session: &AuthenticatedSession,
    organization_id: OrganizationId,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<OrganizationMembership>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let organization = find_organization(tx.executor(), organization_id)
        .await?
        .ok_or_else(|| not_found("organization not found"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let (mut tx, _authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: MEMBERSHIP_ORGANIZATION_READ,
            action: "organization_membership.list",
            resource_kind: "organization",
            resource_id: Some(organization.id.as_uuid()),
            scope: ResourceScope::Organization {
                tenant_id,
                organization_id: organization.id,
            },
        },
    )
    .await?;
    let fetch_limit = i64::from(limit.value()) + 1;
    let rows = sqlx::query(
        "SELECT m.id::text AS id_text, m.tenant_id::text AS tenant_text, \
         m.organization_id::text AS organization_text, m.principal_id::text AS principal_text, \
         p.kind AS principal_kind, m.member_role, m.status, m.created_at, m.updated_at \
         FROM core.organization_memberships m \
         LEFT JOIN core.principals p ON p.tenant_id=m.tenant_id AND p.id=m.principal_id \
         WHERE m.tenant_id=$1 AND m.organization_id=$2 \
           AND ($3::uuid IS NULL OR m.id < $3::uuid) \
         ORDER BY m.id DESC LIMIT $4",
    )
    .bind(tenant_id.as_uuid())
    .bind(organization.id.as_uuid())
    .bind(cursor.map(|value| value.id()))
    .bind(fetch_limit)
    .fetch_all(tx.executor())
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(organization_membership_from_row(row)?);
    }
    let next_cursor = if rows.len() > limit.value() as usize {
        items.truncate(limit.value() as usize);
        let last = items.last().ok_or(KernelError::Crypto)?;
        Some(KeysetCursor::new(CursorEntity::OrganizationMembership, last.id.as_uuid())?.encode())
    } else {
        None
    };
    tx.commit().await?;
    Ok(ListResponse::new(items, next_cursor))
}

pub async fn create_organization_membership(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    organization_id: OrganizationId,
    request: OrganizationMembershipCreateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<OrganizationMembership, KernelError> {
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
            capability_raw: MEMBERSHIP_ORGANIZATION_MANAGE,
            action: "organization_membership.create",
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
        ROUTE_ORGANIZATION_MEMBERSHIPS,
        idempotency.as_ref(),
    )
    .await?
    {
        let membership: OrganizationMembership = decode(body)?;
        tx.commit().await?;
        return Ok(membership);
    }
    acquire_business_lock(
        tx.executor(),
        "org_member",
        &[
            tenant_id.to_external(),
            organization.id.to_external(),
            request.principal_id.to_external(),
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
            "revoked principal cannot be added to an organization",
        ));
    }
    let locked_status =
        lock_organization_status_for_share(tx.executor(), tenant_id, organization.id)
            .await?
            .ok_or_else(|| not_found("organization not found"))?;
    if locked_status != OrganizationStatus::Active {
        return Err(conflict("organization is not active"));
    }
    let duplicate: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM core.organization_memberships \
         WHERE tenant_id=$1 AND organization_id=$2 AND principal_id=$3 \
           AND status IN ('invited','active','suspended'))",
    )
    .bind(tenant_id.as_uuid())
    .bind(organization.id.as_uuid())
    .bind(request.principal_id.as_uuid())
    .fetch_one(tx.executor())
    .await?;
    if duplicate {
        return Err(conflict("organization membership already exists"));
    }
    let membership_id = MembershipId::new_v7();
    sqlx::query(
        "INSERT INTO core.organization_memberships \
         (id,tenant_id,organization_id,principal_id,member_role,status) \
         VALUES ($1,$2,$3,$4,$5,'invited')",
    )
    .bind(membership_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(organization.id.as_uuid())
    .bind(request.principal_id.as_uuid())
    .bind(member_role_as_str(request.member_role))
    .execute(tx.executor())
    .await?;
    let membership =
        find_organization_membership(tx.executor(), tenant_id, organization.id, membership_id)
            .await?
            .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_ORGANIZATION_MEMBERSHIP_CREATED,
            entity_type: EntityType::Membership,
            entity_id: membership.id,
            operation: EventOperation::Created,
            resource_kind: "organization_membership",
            resource_id: membership.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_ORGANIZATION_MEMBERSHIPS,
        idempotency.as_ref(),
        StoredResponse {
            status: 201,
            body: encode(&membership)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(membership)
}

pub async fn update_organization_membership(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    organization_id: OrganizationId,
    membership_id: MembershipId,
    request: OrganizationMembershipUpdateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<OrganizationMembership, KernelError> {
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
            capability_raw: MEMBERSHIP_ORGANIZATION_MANAGE,
            action: "organization_membership.update",
            resource_kind: "organization_membership",
            resource_id: Some(membership_id.as_uuid()),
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
        ROUTE_ORGANIZATION_MEMBERSHIP,
        idempotency.as_ref(),
    )
    .await?
    {
        let membership: OrganizationMembership = decode(body)?;
        tx.commit().await?;
        return Ok(membership);
    }
    let existing =
        find_organization_membership(tx.executor(), tenant_id, organization.id, membership_id)
            .await?
            .ok_or_else(|| not_found("organization membership not found"))?;
    let locked_principal =
        lock_principal_for_share(tx.executor(), tenant_id, existing.principal_id).await?;
    if locked_principal.is_none() {
        return Err(not_found("principal not found"));
    }
    lock_organization_status_for_share(tx.executor(), tenant_id, organization.id)
        .await?
        .ok_or_else(|| not_found("organization not found"))?;
    let locked = lock_organization_membership_for_no_key_update(
        tx.executor(),
        tenant_id,
        organization.id,
        membership_id,
    )
    .await?
    .ok_or_else(|| not_found("organization membership not found"))?;
    if locked.status.is_terminal() {
        return Err(conflict("terminal membership cannot change role"));
    }
    if request.member_role != MemberRole::Owner
        && organization.organization_kind == OrganizationKind::Personal
        && organization.owner_principal_id == Some(locked.principal_id)
    {
        return Err(conflict(
            "personal organization owner role cannot be demoted",
        ));
    }
    let updated_rows = sqlx::query(
        "UPDATE core.organization_memberships \
         SET member_role=$1, updated_at=now(), version=version+1 \
         WHERE tenant_id=$2 AND organization_id=$3 AND id=$4 \
           AND status NOT IN ('left','revoked')",
    )
    .bind(member_role_as_str(request.member_role))
    .bind(tenant_id.as_uuid())
    .bind(organization.id.as_uuid())
    .bind(locked.id.as_uuid())
    .execute(tx.executor())
    .await?
    .rows_affected();
    if updated_rows != 1 {
        return Err(conflict("terminal membership cannot change role"));
    }
    let updated =
        find_organization_membership(tx.executor(), tenant_id, organization.id, locked.id)
            .await?
            .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_ORGANIZATION_MEMBERSHIP_UPDATED,
            entity_type: EntityType::Membership,
            entity_id: updated.id,
            operation: EventOperation::Updated,
            resource_kind: "organization_membership",
            resource_id: updated.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Patch,
        ROUTE_ORGANIZATION_MEMBERSHIP,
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

pub async fn transition_organization_membership(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    organization_id: OrganizationId,
    membership_id: MembershipId,
    request: StateTransitionRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<OrganizationMembership, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let organization = find_organization(tx.executor(), organization_id)
        .await?
        .ok_or_else(|| not_found("organization not found"))?;
    let existing =
        find_organization_membership(tx.executor(), tenant_id, organization.id, membership_id)
            .await?
            .ok_or_else(|| not_found("organization membership not found"))?;
    let to_status = parse_membership_status(&request.to_status)
        .map_err(|_| validation_failed("invalid membership status"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let transition_scope = ResourceScope::Organization {
        tenant_id,
        organization_id: organization.id,
    };
    let manage_capability = builtin_capability(MEMBERSHIP_ORGANIZATION_MANAGE)?;
    let manage_eval = evaluate_pdp(
        tx.executor(),
        tenant_id,
        &actor_snapshot,
        &manage_capability,
        &transition_scope,
        now,
    )
    .await?;
    let is_self = actor == existing.principal_id;
    let is_personal_owner = organization.organization_kind == OrganizationKind::Personal
        && organization.owner_principal_id == Some(existing.principal_id);
    let replay_only_self = !matches!(&manage_eval.decision, Decision::Allow)
        && is_self
        && !self_transition_live_allowed(existing.status, to_status)
        && self_transition_replay_candidate(existing.status, to_status, idempotency.is_some());
    if matches!(&manage_eval.decision, Decision::RequireApproval) {
        let eval_context = PepEvaluationContext {
            actor_principal_id: actor,
            capability_id: &manage_capability,
            action: "organization_membership.transition",
            resource_kind: "organization_membership",
            resource_id: Some(existing.id.as_uuid()),
            scope: &transition_scope,
        };
        return Err(rejection_error(
            resolve_pep_evaluation(pools, tx, &eval_context, manage_eval).await,
        ));
    }
    let is_manager = matches!(&manage_eval.decision, Decision::Allow);
    let delegated_by_principal_id = if is_manager {
        manage_eval.delegated_by_principal_id
    } else {
        if !is_self {
            let eval_context = PepEvaluationContext {
                actor_principal_id: actor,
                capability_id: &manage_capability,
                action: "organization_membership.transition",
                resource_kind: "organization_membership",
                resource_id: Some(existing.id.as_uuid()),
                scope: &transition_scope,
            };
            return Err(rejection_error(
                resolve_pep_evaluation(pools, tx, &eval_context, manage_eval).await,
            ));
        }
        let live_allowed = self_transition_live_allowed(existing.status, to_status);
        let replay_candidate =
            self_transition_replay_candidate(existing.status, to_status, idempotency.is_some());
        if !(live_allowed || replay_candidate) {
            return Err(deny_membership_transition(
                pools,
                tx,
                actor,
                "organization_membership.transition",
                "organization_membership",
                existing.id,
            )
            .await?);
        }
        let self_capability = builtin_capability(PRINCIPAL_SELF_MANAGE)?;
        let self_eval = evaluate_pdp(
            tx.executor(),
            tenant_id,
            &actor_snapshot,
            &self_capability,
            &transition_scope,
            now,
        )
        .await?;
        let self_allowed = matches!(&self_eval.decision, Decision::Allow);
        if !self_allowed {
            if replay_candidate
                && !live_allowed
                && matches!(&self_eval.decision, Decision::RequireApproval)
            {
                return Err(deny_membership_transition(
                    pools,
                    tx,
                    actor,
                    "organization_membership.transition",
                    "organization_membership",
                    existing.id,
                )
                .await?);
            }
            let eval_context = PepEvaluationContext {
                actor_principal_id: actor,
                capability_id: &self_capability,
                action: "organization_membership.transition",
                resource_kind: "organization_membership",
                resource_id: Some(existing.id.as_uuid()),
                scope: &transition_scope,
            };
            return Err(rejection_error(
                resolve_pep_evaluation(pools, tx, &eval_context, self_eval).await,
            ));
        }
        self_eval.delegated_by_principal_id
    };
    let scope = IdempotencyScope::Tenant(tenant_id);
    match replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_ORGANIZATION_MEMBERSHIP_TRANSITIONS,
        idempotency.as_ref(),
    )
    .await
    {
        Ok(Some(body)) => {
            let membership: OrganizationMembership = decode(body)?;
            tx.commit().await?;
            return Ok(membership);
        }
        Ok(None) => {
            if replay_only_self {
                return Err(deny_membership_transition(
                    pools,
                    tx,
                    actor,
                    "organization_membership.transition",
                    "organization_membership",
                    existing.id,
                )
                .await?);
            }
        }
        Err(error) => {
            if !is_manager
                && matches!(
                    &error,
                    KernelError::Request { code, .. } if *code == ErrorCode::IdempotencyKeyConflict
                )
            {
                let actor_check = validate_membership_transition_actor(
                    existing.status,
                    to_status,
                    false,
                    false,
                    is_self,
                    is_personal_owner,
                );
                if matches!(actor_check, Err(MembershipTransitionError::Forbidden)) {
                    return Err(deny_membership_transition(
                        pools,
                        tx,
                        actor,
                        "organization_membership.transition",
                        "organization_membership",
                        existing.id,
                    )
                    .await?);
                }
            }
            return Err(error);
        }
    }
    let locked_principal =
        lock_principal_for_share(tx.executor(), tenant_id, existing.principal_id).await?;
    if locked_principal.is_none() {
        return Err(not_found("principal not found"));
    }
    lock_organization_status_for_share(tx.executor(), tenant_id, organization.id)
        .await?
        .ok_or_else(|| not_found("organization not found"))?;
    let locked = lock_organization_membership_for_no_key_update(
        tx.executor(),
        tenant_id,
        organization.id,
        existing.id,
    )
    .await?
    .ok_or_else(|| not_found("organization membership not found"))?;
    match validate_membership_transition_actor(
        locked.status,
        to_status,
        is_manager,
        false,
        is_self,
        is_personal_owner,
    ) {
        Ok(()) => {}
        Err(MembershipTransitionError::Forbidden) => {
            return Err(deny_membership_transition(
                pools,
                tx,
                actor,
                "organization_membership.transition",
                "organization_membership",
                locked.id,
            )
            .await?);
        }
        Err(MembershipTransitionError::PersonalOwnerProtected)
        | Err(MembershipTransitionError::InvalidStateTransition) => {
            return Err(invalid_transition("invalid state transition"));
        }
    }
    let updated_rows = sqlx::query(
        "UPDATE core.organization_memberships \
         SET status=$1, updated_at=now(), version=version+1 \
         WHERE tenant_id=$2 AND organization_id=$3 AND id=$4 AND status=$5",
    )
    .bind(membership_status_as_str(to_status))
    .bind(tenant_id.as_uuid())
    .bind(organization.id.as_uuid())
    .bind(locked.id.as_uuid())
    .bind(membership_status_as_str(locked.status))
    .execute(tx.executor())
    .await?
    .rows_affected();
    if updated_rows != 1 {
        return Err(invalid_transition("invalid state transition"));
    }
    let updated =
        find_organization_membership(tx.executor(), tenant_id, organization.id, locked.id)
            .await?
            .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_ORGANIZATION_MEMBERSHIP_TRANSITIONED,
            entity_type: EntityType::Membership,
            entity_id: updated.id,
            operation: EventOperation::Transitioned,
            resource_kind: "organization_membership",
            resource_id: updated.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_ORGANIZATION_MEMBERSHIP_TRANSITIONS,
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

pub async fn list_space_memberships(
    pools: &DbPools,
    session: &AuthenticatedSession,
    space_id: SpaceId,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<SpaceMembership>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let space = find_space(tx.executor(), tenant_id, space_id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if space.status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let (mut tx, _authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: SPACE_MEMBER_READ,
            action: "space_membership.list",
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
    let fetch_limit = i64::from(limit.value()) + 1;
    let rows = sqlx::query(
        "SELECT m.id::text AS id_text, m.tenant_id::text AS tenant_text, \
         m.space_id::text AS space_text, m.organization_id::text AS organization_text, \
         m.principal_id::text AS principal_text, p.kind AS principal_kind, m.status, \
         m.created_at, m.updated_at \
         FROM core.space_memberships m \
         LEFT JOIN core.principals p ON p.tenant_id=m.tenant_id AND p.id=m.principal_id \
         WHERE m.tenant_id=$1 AND m.space_id=$2 \
           AND ($3::uuid IS NULL OR m.id < $3::uuid) \
         ORDER BY m.id DESC LIMIT $4",
    )
    .bind(tenant_id.as_uuid())
    .bind(space.id.as_uuid())
    .bind(cursor.map(|value| value.id()))
    .bind(fetch_limit)
    .fetch_all(tx.executor())
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(space_membership_from_row(row)?);
    }
    let next_cursor = if rows.len() > limit.value() as usize {
        items.truncate(limit.value() as usize);
        let last = items.last().ok_or(KernelError::Crypto)?;
        Some(KeysetCursor::new(CursorEntity::SpaceMembership, last.id.as_uuid())?.encode())
    } else {
        None
    };
    tx.commit().await?;
    Ok(ListResponse::new(items, next_cursor))
}

pub async fn create_space_membership(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    space_id: SpaceId,
    request: SpaceMembershipCreateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<SpaceMembership, KernelError> {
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
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let (mut tx, authz) = enforce_pep(
        pools,
        tx,
        PepRequest {
            actor: &actor_snapshot,
            capability_raw: SPACE_MEMBER_MANAGE,
            action: "space_membership.create",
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
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_SPACE_MEMBERSHIPS,
        idempotency.as_ref(),
    )
    .await?
    {
        let membership: SpaceMembership = decode(body)?;
        tx.commit().await?;
        return Ok(membership);
    }
    acquire_business_lock(
        tx.executor(),
        "space_member",
        &[
            tenant_id.to_external(),
            space.id.to_external(),
            request.principal_id.to_external(),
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
        return Err(conflict("revoked principal cannot be added to a space"));
    }
    let organization_status =
        lock_organization_status_for_share(tx.executor(), tenant_id, space.organization_id)
            .await?
            .ok_or_else(|| not_found("organization not found"))?;
    if organization_status != OrganizationStatus::Active {
        return Err(conflict("organization is not active"));
    }
    let locked_status = lock_space_status_for_share(tx.executor(), tenant_id, space.id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if locked_status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    if locked_status == SpaceStatus::Archived {
        return Err(conflict("archived space cannot receive members"));
    }
    let duplicate: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM core.space_memberships \
         WHERE tenant_id=$1 AND space_id=$2 AND principal_id=$3 \
           AND status IN ('invited','active','suspended'))",
    )
    .bind(tenant_id.as_uuid())
    .bind(space.id.as_uuid())
    .bind(request.principal_id.as_uuid())
    .fetch_one(tx.executor())
    .await?;
    if duplicate {
        return Err(conflict("space membership already exists"));
    }
    let membership_id = MembershipId::new_v7();
    sqlx::query(
        "INSERT INTO core.space_memberships \
         (id,tenant_id,space_id,organization_id,principal_id,status) \
         VALUES ($1,$2,$3,$4,$5,'invited')",
    )
    .bind(membership_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(space.id.as_uuid())
    .bind(space.organization_id.as_uuid())
    .bind(request.principal_id.as_uuid())
    .execute(tx.executor())
    .await?;
    let membership = find_space_membership(tx.executor(), tenant_id, space.id, membership_id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authz.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_SPACE_MEMBERSHIP_CREATED,
            entity_type: EntityType::Membership,
            entity_id: membership.id,
            operation: EventOperation::Created,
            resource_kind: "space_membership",
            resource_id: membership.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_SPACE_MEMBERSHIPS,
        idempotency.as_ref(),
        StoredResponse {
            status: 201,
            body: encode(&membership)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(membership)
}

pub async fn transition_space_membership(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    space_id: SpaceId,
    membership_id: MembershipId,
    request: StateTransitionRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<SpaceMembership, KernelError> {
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
    let existing = find_space_membership(tx.executor(), tenant_id, space.id, membership_id)
        .await?
        .ok_or_else(|| not_found("space membership not found"))?;
    let to_status = parse_membership_status(&request.to_status)
        .map_err(|_| validation_failed("invalid membership status"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let transition_scope = ResourceScope::Space {
        tenant_id,
        organization_id: space.organization_id,
        space_id: space.id,
    };
    let manage_capability = builtin_capability(SPACE_MEMBER_MANAGE)?;
    let manage_eval = evaluate_pdp(
        tx.executor(),
        tenant_id,
        &actor_snapshot,
        &manage_capability,
        &transition_scope,
        now,
    )
    .await?;
    let is_self = actor == existing.principal_id;
    let replay_only_self = !matches!(&manage_eval.decision, Decision::Allow)
        && is_self
        && !self_transition_live_allowed(existing.status, to_status)
        && self_transition_replay_candidate(existing.status, to_status, idempotency.is_some());
    if matches!(&manage_eval.decision, Decision::RequireApproval) {
        let eval_context = PepEvaluationContext {
            actor_principal_id: actor,
            capability_id: &manage_capability,
            action: "space_membership.transition",
            resource_kind: "space_membership",
            resource_id: Some(existing.id.as_uuid()),
            scope: &transition_scope,
        };
        return Err(rejection_error(
            resolve_pep_evaluation(pools, tx, &eval_context, manage_eval).await,
        ));
    }
    let is_manager = matches!(&manage_eval.decision, Decision::Allow);
    let delegated_by_principal_id = if is_manager {
        manage_eval.delegated_by_principal_id
    } else {
        if !is_self {
            let eval_context = PepEvaluationContext {
                actor_principal_id: actor,
                capability_id: &manage_capability,
                action: "space_membership.transition",
                resource_kind: "space_membership",
                resource_id: Some(existing.id.as_uuid()),
                scope: &transition_scope,
            };
            return Err(rejection_error(
                resolve_pep_evaluation(pools, tx, &eval_context, manage_eval).await,
            ));
        }
        let live_allowed = self_transition_live_allowed(existing.status, to_status);
        let replay_candidate =
            self_transition_replay_candidate(existing.status, to_status, idempotency.is_some());
        if !(live_allowed || replay_candidate) {
            return Err(deny_membership_transition(
                pools,
                tx,
                actor,
                "space_membership.transition",
                "space_membership",
                existing.id,
            )
            .await?);
        }
        let self_capability = builtin_capability(PRINCIPAL_SELF_MANAGE)?;
        let self_eval = evaluate_pdp(
            tx.executor(),
            tenant_id,
            &actor_snapshot,
            &self_capability,
            &transition_scope,
            now,
        )
        .await?;
        let self_allowed = matches!(&self_eval.decision, Decision::Allow);
        if !self_allowed {
            if replay_candidate
                && !live_allowed
                && matches!(&self_eval.decision, Decision::RequireApproval)
            {
                return Err(deny_membership_transition(
                    pools,
                    tx,
                    actor,
                    "space_membership.transition",
                    "space_membership",
                    existing.id,
                )
                .await?);
            }
            let eval_context = PepEvaluationContext {
                actor_principal_id: actor,
                capability_id: &self_capability,
                action: "space_membership.transition",
                resource_kind: "space_membership",
                resource_id: Some(existing.id.as_uuid()),
                scope: &transition_scope,
            };
            return Err(rejection_error(
                resolve_pep_evaluation(pools, tx, &eval_context, self_eval).await,
            ));
        }
        self_eval.delegated_by_principal_id
    };
    let scope = IdempotencyScope::Tenant(tenant_id);
    match replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_SPACE_MEMBERSHIP_TRANSITIONS,
        idempotency.as_ref(),
    )
    .await
    {
        Ok(Some(body)) => {
            let membership: SpaceMembership = decode(body)?;
            tx.commit().await?;
            return Ok(membership);
        }
        Ok(None) => {
            if replay_only_self {
                return Err(deny_membership_transition(
                    pools,
                    tx,
                    actor,
                    "space_membership.transition",
                    "space_membership",
                    existing.id,
                )
                .await?);
            }
        }
        Err(error) => {
            if !is_manager
                && matches!(
                    &error,
                    KernelError::Request { code, .. } if *code == ErrorCode::IdempotencyKeyConflict
                )
            {
                let actor_check = validate_membership_transition_actor(
                    existing.status,
                    to_status,
                    false,
                    false,
                    is_self,
                    false,
                );
                if matches!(actor_check, Err(MembershipTransitionError::Forbidden)) {
                    return Err(deny_membership_transition(
                        pools,
                        tx,
                        actor,
                        "space_membership.transition",
                        "space_membership",
                        existing.id,
                    )
                    .await?);
                }
            }
            return Err(error);
        }
    }
    let locked_principal =
        lock_principal_for_share(tx.executor(), tenant_id, existing.principal_id).await?;
    if locked_principal.is_none() {
        return Err(not_found("principal not found"));
    }
    lock_organization_status_for_share(tx.executor(), tenant_id, space.organization_id)
        .await?
        .ok_or_else(|| not_found("organization not found"))?;
    let locked_space_status = lock_space_status_for_share(tx.executor(), tenant_id, space.id)
        .await?
        .ok_or_else(|| not_found("space not found"))?;
    if locked_space_status == SpaceStatus::Deleted {
        return Err(not_found("space not found"));
    }
    let locked =
        lock_space_membership_for_no_key_update(tx.executor(), tenant_id, space.id, existing.id)
            .await?
            .ok_or_else(|| not_found("space membership not found"))?;
    match validate_membership_transition_actor(
        locked.status,
        to_status,
        is_manager,
        false,
        is_self,
        false,
    ) {
        Ok(()) => {}
        Err(MembershipTransitionError::Forbidden) => {
            return Err(deny_membership_transition(
                pools,
                tx,
                actor,
                "space_membership.transition",
                "space_membership",
                locked.id,
            )
            .await?);
        }
        Err(MembershipTransitionError::PersonalOwnerProtected)
        | Err(MembershipTransitionError::InvalidStateTransition) => {
            return Err(invalid_transition("invalid state transition"));
        }
    }
    let updated_rows = sqlx::query(
        "UPDATE core.space_memberships \
         SET status=$1, updated_at=now(), version=version+1 \
         WHERE tenant_id=$2 AND space_id=$3 AND id=$4 AND status=$5",
    )
    .bind(membership_status_as_str(to_status))
    .bind(tenant_id.as_uuid())
    .bind(space.id.as_uuid())
    .bind(locked.id.as_uuid())
    .bind(membership_status_as_str(locked.status))
    .execute(tx.executor())
    .await?
    .rows_affected();
    if updated_rows != 1 {
        return Err(invalid_transition("invalid state transition"));
    }
    let updated = find_space_membership(tx.executor(), tenant_id, space.id, locked.id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_SPACE_MEMBERSHIP_TRANSITIONED,
            entity_type: EntityType::Membership,
            entity_id: updated.id,
            operation: EventOperation::Transitioned,
            resource_kind: "space_membership",
            resource_id: updated.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_SPACE_MEMBERSHIP_TRANSITIONS,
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
