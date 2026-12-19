use crate::auth::storage::lock_principal_for_share;
use crate::auth::{decode, encode, AuthService, AuthenticatedSession};
use crate::idempotency::{persist, replay, IdempotencyRequest, StoredResponse};
use crate::locks::{acquire_delegation_grant_lock, ordered_principal_ids};
use crate::outbox::{
    record_allowed_write_attributed, AllowedWrite, EVENT_DELEGATION_GRANT_CREATED,
    EVENT_DELEGATION_GRANT_REVOKED,
};
use crate::pdp::{
    builtin_capability, evaluate_pdp, evaluate_tenant_capability, now_from_db,
    resolve_pep_evaluation, PdpAuthorization, PdpEvaluation, PepEvaluationContext,
    PrincipalSnapshot,
};
use crate::records::{delegation_grant_from_row, delegation_grant_from_row_with_kinds};
use crate::{DbPools, KernelError};
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{
    ContractError, CursorEntity, Decision, DelegationGrant, DelegationGrantCreateRequest,
    DelegationGrantId, DelegationGrantStatus, EntityType, ErrorCode, EventOperation, KeysetCursor,
    ListResponse, PageLimit, PrincipalId, PrincipalStatus, ResourceScope, TenantId,
};
use jixia_domain_authz::validate_new_delegation;
use jixia_domain_identity::{IdempotencyMethod, IdempotencyScope};
use sqlx::Row;

const ROUTE_DELEGATION_GRANTS: &str = "/api/v1/delegation-grants";
const ROUTE_DELEGATION_GRANT_REVOKE: &str = "/api/v1/delegation-grants/{grant_id}/revoke";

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

fn map_delegation_error(error: ContractError) -> KernelError {
    match error {
        ContractError::InvalidDelegation { reason } => {
            let detail = match reason {
                "max_depth must equal 1" => "INVALID_DELEGATION: max_depth must equal 1",
                "self delegation is forbidden" => {
                    "INVALID_DELEGATION: self delegation is forbidden"
                }
                "delegation grant has no capabilities" => {
                    "INVALID_DELEGATION: delegation grant has no capabilities"
                }
                "delegation grant is expired" => "INVALID_DELEGATION: delegation grant is expired",
                _ => "INVALID_DELEGATION: invalid delegation grant",
            };
            KernelError::Request {
                code: ErrorCode::ValidationFailed,
                detail,
            }
        }
        other => KernelError::Contract(other),
    }
}

fn rejection_error<T>(result: Result<T, KernelError>) -> KernelError {
    match result {
        Err(error) => error,
        Ok(_) => KernelError::Crypto,
    }
}

struct TenantEvaluationRequest {
    capability_raw: &'static str,
    action: &'static str,
    resource_kind: &'static str,
    resource_id: Option<uuid::Uuid>,
}

async fn resolve_tenant_evaluation<'pool>(
    pools: &'pool DbPools,
    tx: crate::PgTenantTx<'pool>,
    actor: PrincipalId,
    request: TenantEvaluationRequest,
    evaluation: PdpEvaluation,
) -> Result<(crate::PgTenantTx<'pool>, PdpAuthorization), KernelError> {
    let capability = builtin_capability(request.capability_raw)?;
    let scope = ResourceScope::Tenant {
        tenant_id: tx.tenant_id(),
    };
    let context = PepEvaluationContext {
        actor_principal_id: actor,
        capability_id: &capability,
        action: request.action,
        resource_kind: request.resource_kind,
        resource_id: request.resource_id,
        scope: &scope,
    };
    resolve_pep_evaluation(pools, tx, &context, evaluation).await
}

async fn fetch_delegation_grant(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    grant_id: DelegationGrantId,
) -> Result<Option<DelegationGrant>, KernelError> {
    let row = sqlx::query(
        "SELECT g.id::text AS id_text, g.tenant_id::text AS tenant_text, \
                g.delegator_principal_id::text AS delegator_text, dp.kind AS delegator_kind, \
                g.delegate_principal_id::text AS delegate_text, cp.kind AS delegate_kind, \
                g.capabilities, g.max_depth, g.status, g.expires_at, g.created_at, g.revoked_at \
         FROM core.delegation_grants g \
         JOIN core.principals dp ON dp.tenant_id=g.tenant_id AND dp.id=g.delegator_principal_id \
         JOIN core.principals cp ON cp.tenant_id=g.tenant_id AND cp.id=g.delegate_principal_id \
         WHERE g.tenant_id=$1 AND g.id=$2",
    )
    .bind(tenant_id.as_uuid())
    .bind(grant_id.as_uuid())
    .fetch_optional(conn)
    .await?;
    row.as_ref().map(delegation_grant_from_row).transpose()
}

async fn lock_delegation_grant(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    grant_id: DelegationGrantId,
) -> Result<Option<DelegationGrant>, KernelError> {
    let locked: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT id FROM core.delegation_grants WHERE tenant_id=$1 AND id=$2 FOR NO KEY UPDATE",
    )
    .bind(tenant_id.as_uuid())
    .bind(grant_id.as_uuid())
    .fetch_optional(&mut *conn)
    .await?;
    if locked.is_none() {
        return Ok(None);
    }
    fetch_delegation_grant(conn, tenant_id, grant_id).await
}

async fn lock_principal_pair(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    delegator_principal_id: PrincipalId,
    delegate_principal_id: PrincipalId,
) -> Result<(), KernelError> {
    let (first, second) = ordered_principal_ids(delegator_principal_id, delegate_principal_id);
    let first_locked = lock_principal_for_share(&mut *conn, tenant_id, first).await?;
    let second_locked = lock_principal_for_share(&mut *conn, tenant_id, second).await?;
    let locked_rows = [(first, first_locked), (second, second_locked)];
    for (principal_id, locked) in locked_rows {
        let Some((kind, _)) = locked else {
            return Err(not_found("principal not found"));
        };
        if kind != principal_id.kind() {
            return Err(not_found("principal not found"));
        }
    }
    for (_, locked) in locked_rows {
        let Some((_, status)) = locked else {
            return Err(not_found("principal not found"));
        };
        if status != PrincipalStatus::Active {
            return Err(conflict("principal is not active"));
        }
    }
    Ok(())
}

pub async fn list_delegation_grants(
    pools: &DbPools,
    session: &AuthenticatedSession,
    cursor: Option<KeysetCursor>,
    limit: PageLimit,
) -> Result<ListResponse<DelegationGrant>, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let mut tx = tx;
    let read_eval = evaluate_tenant_capability(
        tx.executor(),
        tenant_id,
        &actor_snapshot,
        jixia_domain_authz::catalog::DELEGATION_GRANT_READ,
        now,
    )
    .await?;
    let read_requires_approval = matches!(&read_eval.decision, Decision::RequireApproval);
    let mut sees_all = matches!(&read_eval.decision, Decision::Allow);
    if read_requires_approval {
        return Err(rejection_error(
            resolve_tenant_evaluation(
                pools,
                tx,
                actor,
                TenantEvaluationRequest {
                    capability_raw: jixia_domain_authz::catalog::DELEGATION_GRANT_READ,
                    action: "delegation_grant.read",
                    resource_kind: "delegation_grant",
                    resource_id: None,
                },
                read_eval,
            )
            .await,
        ));
    }
    if !sees_all {
        let manage_eval = evaluate_tenant_capability(
            tx.executor(),
            tenant_id,
            &actor_snapshot,
            jixia_domain_authz::catalog::DELEGATION_GRANT_MANAGE,
            now,
        )
        .await?;
        if matches!(&manage_eval.decision, Decision::RequireApproval) {
            return Err(rejection_error(
                resolve_tenant_evaluation(
                    pools,
                    tx,
                    actor,
                    TenantEvaluationRequest {
                        capability_raw: jixia_domain_authz::catalog::DELEGATION_GRANT_MANAGE,
                        action: "delegation_grant.read",
                        resource_kind: "delegation_grant",
                        resource_id: None,
                    },
                    manage_eval,
                )
                .await,
            ));
        }
        sees_all = matches!(&manage_eval.decision, Decision::Allow);
    }
    let fetch_limit = i64::from(limit.value()) + 1;
    let rows = sqlx::query(
        "SELECT g.id::text AS id_text, g.tenant_id::text AS tenant_text, \
                g.delegator_principal_id::text AS delegator_text, \
                g.delegate_principal_id::text AS delegate_text, \
                g.capabilities, g.max_depth, g.status, g.expires_at, g.created_at, g.revoked_at \
         FROM core.delegation_grants g \
         WHERE g.tenant_id=$1::core.jixia_uuidv7 AND ($2::uuid IS NULL OR g.id < $2::uuid) \
           AND ($3::boolean OR g.delegator_principal_id=$4 OR g.delegate_principal_id=$4) \
         ORDER BY g.id DESC LIMIT $5",
    )
    .bind(tenant_id.as_uuid())
    .bind(cursor.map(|value| value.id()))
    .bind(sees_all)
    .bind(actor.as_uuid())
    .bind(fetch_limit)
    .fetch_all(tx.executor())
    .await?;
    let mut principal_texts: Vec<String> = Vec::new();
    for row in &rows {
        principal_texts.push(row.try_get("delegator_text")?);
        principal_texts.push(row.try_get("delegate_text")?);
    }
    principal_texts.sort();
    principal_texts.dedup();
    let kind_rows: Vec<(String, String)> = if principal_texts.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT id::text, kind FROM core.principals \
             WHERE tenant_id=$1 AND id::text = ANY($2::text[])",
        )
        .bind(tenant_id.as_uuid())
        .bind(principal_texts)
        .fetch_all(tx.executor())
        .await?
    };
    let mut kinds = std::collections::BTreeMap::new();
    for (id_text, kind) in kind_rows {
        kinds.insert(id_text, kind);
    }
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        let delegator_text: String = row.try_get("delegator_text")?;
        let delegate_text: String = row.try_get("delegate_text")?;
        let delegator_kind = kinds.get(&delegator_text).ok_or(KernelError::Crypto)?;
        let delegate_kind = kinds.get(&delegate_text).ok_or(KernelError::Crypto)?;
        items.push(delegation_grant_from_row_with_kinds(
            row,
            delegator_kind,
            delegate_kind,
        )?);
    }
    let next_cursor = if rows.len() > limit.value() as usize {
        items.truncate(limit.value() as usize);
        let last = items.last().ok_or(KernelError::Crypto)?;
        Some(KeysetCursor::new(CursorEntity::DelegationGrant, last.id.as_uuid())?.encode())
    } else {
        None
    };
    tx.commit().await?;
    Ok(ListResponse::new(items, next_cursor))
}

pub async fn create_delegation_grant(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    request: DelegationGrantCreateRequest,
    idempotency: Option<IdempotencyRequest>,
) -> Result<DelegationGrant, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let now = now_from_db(tx.executor()).await?;
    if let Err(error) = validate_new_delegation(
        request.delegator_principal_id,
        request.delegate_principal_id,
        &request.capabilities,
        request.max_depth,
        request.expires_at,
        now,
    ) {
        tx.rollback().await?;
        return Err(map_delegation_error(error));
    }
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let mut tx = tx;
    let authorized = if request.delegator_principal_id == actor {
        PdpAuthorization {
            delegated_by_principal_id: None,
        }
    } else {
        let capability = builtin_capability(jixia_domain_authz::catalog::DELEGATION_GRANT_MANAGE)?;
        let scope = ResourceScope::Tenant { tenant_id };
        let evaluation = evaluate_pdp(
            tx.executor(),
            tenant_id,
            &actor_snapshot,
            &capability,
            &scope,
            now,
        )
        .await?;
        let context = PepEvaluationContext {
            actor_principal_id: actor,
            capability_id: &capability,
            action: "delegation_grant.create",
            resource_kind: "delegation_grant",
            resource_id: None,
            scope: &scope,
        };
        if matches!(&evaluation.decision, Decision::Allow) {
            let (returned_tx, granted) =
                resolve_pep_evaluation(pools, tx, &context, evaluation).await?;
            tx = returned_tx;
            granted
        } else {
            return Err(rejection_error(
                resolve_pep_evaluation(pools, tx, &context, evaluation).await,
            ));
        }
    };
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_DELEGATION_GRANTS,
        idempotency.as_ref(),
    )
    .await?
    {
        let grant: DelegationGrant = decode(body)?;
        tx.commit().await?;
        return Ok(grant);
    }
    acquire_delegation_grant_lock(
        tx.executor(),
        tenant_id,
        request.delegator_principal_id,
        request.delegate_principal_id,
    )
    .await?;
    lock_principal_pair(
        tx.executor(),
        tenant_id,
        request.delegator_principal_id,
        request.delegate_principal_id,
    )
    .await?;
    let grant_id = DelegationGrantId::new_v7();
    let capabilities: Vec<String> = request
        .capabilities
        .iter()
        .map(|capability| capability.as_str().to_owned())
        .collect();
    sqlx::query(
        "INSERT INTO core.delegation_grants \
         (id, tenant_id, delegator_principal_id, delegate_principal_id, capabilities, max_depth, status, expires_at) \
         VALUES ($1, $2, $3, $4, $5, 1, 'active', $6)",
    )
    .bind(grant_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(request.delegator_principal_id.as_uuid())
    .bind(request.delegate_principal_id.as_uuid())
    .bind(capabilities)
    .bind(SqlTimestamp::from(request.expires_at.as_jiff()))
    .execute(tx.executor())
    .await?;
    let grant = fetch_delegation_grant(tx.executor(), tenant_id, grant_id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authorized.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_DELEGATION_GRANT_CREATED,
            entity_type: EntityType::DelegationGrant,
            entity_id: grant.id,
            operation: EventOperation::Created,
            resource_kind: "delegation_grant",
            resource_id: grant.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_DELEGATION_GRANTS,
        idempotency.as_ref(),
        StoredResponse {
            status: 201,
            body: encode(&grant)?,
            ttl: auth.idempotency_ttl,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(grant)
}

pub async fn get_delegation_grant(
    pools: &DbPools,
    session: &AuthenticatedSession,
    grant_id: DelegationGrantId,
) -> Result<DelegationGrant, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let grant = fetch_delegation_grant(tx.executor(), tenant_id, grant_id)
        .await?
        .ok_or_else(|| not_found("delegation grant not found"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let is_party = actor == grant.delegator_principal_id || actor == grant.delegate_principal_id;
    let mut tx = tx;
    if !is_party {
        let read_eval = evaluate_tenant_capability(
            tx.executor(),
            tenant_id,
            &actor_snapshot,
            jixia_domain_authz::catalog::DELEGATION_GRANT_READ,
            now,
        )
        .await?;
        let read_requires_approval = matches!(&read_eval.decision, Decision::RequireApproval);
        let read_allowed = matches!(&read_eval.decision, Decision::Allow);
        if read_requires_approval {
            return Err(rejection_error(
                resolve_tenant_evaluation(
                    pools,
                    tx,
                    actor,
                    TenantEvaluationRequest {
                        capability_raw: jixia_domain_authz::catalog::DELEGATION_GRANT_READ,
                        action: "delegation_grant.read",
                        resource_kind: "delegation_grant",
                        resource_id: Some(grant.id.as_uuid()),
                    },
                    read_eval,
                )
                .await,
            ));
        }
        if !read_allowed {
            let manage_eval = evaluate_tenant_capability(
                tx.executor(),
                tenant_id,
                &actor_snapshot,
                jixia_domain_authz::catalog::DELEGATION_GRANT_MANAGE,
                now,
            )
            .await?;
            if matches!(&manage_eval.decision, Decision::Allow) {
                // Manager read access is allowed without a write audit row.
            } else {
                return Err(rejection_error(
                    resolve_tenant_evaluation(
                        pools,
                        tx,
                        actor,
                        TenantEvaluationRequest {
                            capability_raw: jixia_domain_authz::catalog::DELEGATION_GRANT_MANAGE,
                            action: "delegation_grant.read",
                            resource_kind: "delegation_grant",
                            resource_id: Some(grant.id.as_uuid()),
                        },
                        manage_eval,
                    )
                    .await,
                ));
            }
        }
    }
    tx.commit().await?;
    Ok(grant)
}

pub async fn revoke_delegation_grant(
    pools: &DbPools,
    auth: &AuthService,
    session: &AuthenticatedSession,
    grant_id: DelegationGrantId,
    idempotency: Option<IdempotencyRequest>,
) -> Result<DelegationGrant, KernelError> {
    let context = session.context.clone();
    let tenant_id = context.tenant_id();
    let actor = context.actor_principal_id();
    let mut tx = pools.begin_tenant_tx(context).await?;
    let grant = fetch_delegation_grant(tx.executor(), tenant_id, grant_id)
        .await?
        .ok_or_else(|| not_found("delegation grant not found"))?;
    let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
    let now = now_from_db(tx.executor()).await?;
    let mut tx = tx;
    let authorized = if actor == grant.delegator_principal_id {
        PdpAuthorization {
            delegated_by_principal_id: None,
        }
    } else {
        let capability = builtin_capability(jixia_domain_authz::catalog::DELEGATION_GRANT_MANAGE)?;
        let scope = ResourceScope::Tenant { tenant_id };
        let evaluation = evaluate_pdp(
            tx.executor(),
            tenant_id,
            &actor_snapshot,
            &capability,
            &scope,
            now,
        )
        .await?;
        let context = PepEvaluationContext {
            actor_principal_id: actor,
            capability_id: &capability,
            action: "delegation_grant.revoke",
            resource_kind: "delegation_grant",
            resource_id: Some(grant.id.as_uuid()),
            scope: &scope,
        };
        if matches!(&evaluation.decision, Decision::Allow) {
            let (returned_tx, granted) =
                resolve_pep_evaluation(pools, tx, &context, evaluation).await?;
            tx = returned_tx;
            granted
        } else {
            return Err(rejection_error(
                resolve_pep_evaluation(pools, tx, &context, evaluation).await,
            ));
        }
    };
    let scope = IdempotencyScope::Tenant(tenant_id);
    if let Some(body) = replay(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_DELEGATION_GRANT_REVOKE,
        idempotency.as_ref(),
    )
    .await?
    {
        let grant: DelegationGrant = decode(body)?;
        tx.commit().await?;
        return Ok(grant);
    }
    acquire_delegation_grant_lock(
        tx.executor(),
        tenant_id,
        grant.delegator_principal_id,
        grant.delegate_principal_id,
    )
    .await?;
    let locked = lock_delegation_grant(tx.executor(), tenant_id, grant_id)
        .await?
        .ok_or_else(|| not_found("delegation grant not found"))?;
    if locked.status != DelegationGrantStatus::Active || locked.expires_at <= now {
        return Err(invalid_transition("invalid state transition"));
    }
    let updated_rows = sqlx::query(
        "UPDATE core.delegation_grants \
         SET status='revoked', revoked_at=now(), updated_at=now(), version=version+1 \
         WHERE tenant_id=$1 AND id=$2 AND status='active'",
    )
    .bind(tenant_id.as_uuid())
    .bind(grant_id.as_uuid())
    .execute(tx.executor())
    .await?
    .rows_affected();
    if updated_rows != 1 {
        return Err(invalid_transition("invalid state transition"));
    }
    let revoked = fetch_delegation_grant(tx.executor(), tenant_id, grant_id)
        .await?
        .ok_or(KernelError::Crypto)?;
    record_allowed_write_attributed(
        tx.executor(),
        tenant_id,
        actor,
        authorized.delegated_by_principal_id,
        AllowedWrite {
            event_type: EVENT_DELEGATION_GRANT_REVOKED,
            entity_type: EntityType::DelegationGrant,
            entity_id: revoked.id,
            operation: EventOperation::Revoked,
            resource_kind: "delegation_grant",
            resource_id: revoked.id.as_uuid(),
        },
    )
    .await?;
    persist(
        tx.executor(),
        &scope,
        IdempotencyMethod::Post,
        ROUTE_DELEGATION_GRANT_REVOKE,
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
