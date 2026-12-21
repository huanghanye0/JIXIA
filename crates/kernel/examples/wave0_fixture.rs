use jixia_contracts::{
    AnyEntityId, EntityType, EventId, EventOperation, EventPayload, EventType, OrganizationId,
    PermissionId, PrincipalId, ResourceId, RoleId, SpaceId, TenantId, UuidString,
};
use jixia_kernel::audit_retention::{AuditRetentionMaintenance, AuditRetentionOptions};
use sha2::{Digest, Sha256};
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection};
use std::error::Error;
use std::io::{self, Write};
use std::path::PathBuf;
use std::str::FromStr;

type OutboxStatusRow = (String, String, i32, bool, String, String, Option<String>);

fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let url = std::env::var("MIGRATOR_DATABASE_URL")?;
    sqlx::test_block_on(async move {
        let options = PgConnectOptions::from_str(&url)?.disable_statement_logging();
        let mut connection = options.connect().await?;
        let result = run(&mut connection, &args).await;
        connection.close().await?;
        result
    })
}

async fn run(
    connection: &mut sqlx::PgConnection,
    args: &[String],
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let arguments: Vec<&str> = args.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["enable-registration", slug] => {
            let result = sqlx::query("UPDATE core.tenants SET allow_self_registration=TRUE, updated_at=now() WHERE slug=$1")
                .bind(slug)
                .execute(&mut *connection)
                .await?;
            require_one(result.rows_affected(), "tenant")?;
        }
        ["set-principal-status", tenant, email, status] => {
            let tenant_id = TenantId::parse(tenant)?;
            let status = match *status {
                "active" => "active",
                "suspended" => "suspended",
                "revoked" => "revoked",
                _ => return Err("invalid principal status".into()),
            };
            let result = sqlx::query("UPDATE core.principals SET status=$1, updated_at=now() WHERE tenant_id=$2 AND lower(email)=lower($3)")
                .bind(status)
                .bind(tenant_id.as_uuid())
                .bind(email)
                .execute(&mut *connection)
                .await?;
            require_one(result.rows_affected(), "principal")?;
        }
        ["set-tenant-status", tenant, status] => {
            let tenant_id = TenantId::parse(tenant)?;
            let status = match *status {
                "active" => "active",
                "suspended" => "suspended",
                "archived" => "archived",
                _ => return Err("invalid tenant status".into()),
            };
            let result =
                sqlx::query("UPDATE core.tenants SET status=$1, updated_at=now() WHERE id=$2")
                    .bind(status)
                    .bind(tenant_id.as_uuid())
                    .execute(&mut *connection)
                    .await?;
            require_one(result.rows_affected(), "tenant")?;
        }
        ["set-organization-status", organization, status] => {
            let organization_id = OrganizationId::parse(organization)?;
            if !matches!(*status, "active" | "suspended" | "archived") {
                return Err("invalid organization status".into());
            }
            let stored: String = sqlx::query_scalar(
                "UPDATE core.organizations SET status=$1, updated_at=now() WHERE id=$2 RETURNING status",
            )
            .bind(status)
            .bind(organization_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if stored != *status {
                return Err("organization status was not persisted".into());
            }
        }
        ["verify-logout", tenant, principal, active, revoked, audits] => {
            let tenant_id = TenantId::parse(tenant)?;
            let principal_id = PrincipalId::parse(principal)?;
            let counts: (i64, i64) = sqlx::query_as(
                "SELECT count(*) FILTER (WHERE status='active' AND revoked_at IS NULL), count(*) FILTER (WHERE status='revoked' AND revoked_at IS NOT NULL) FROM runtime.auth_sessions WHERE tenant_id=$1 AND principal_id=$2",
            )
            .bind(tenant_id.as_uuid())
            .bind(principal_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            let audit_count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.audit_logs WHERE tenant_id=$1 AND actor_principal_id=$2 AND action='auth.logout' AND reason_code='auth.logout_succeeded' AND decision='allow'",
            )
            .bind(tenant_id.as_uuid())
            .bind(principal_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if counts != (active.parse()?, revoked.parse()?)
                || audit_count != audits.parse::<i64>()?
            {
                return Err(format!(
                    "logout database evidence differs: active={}, revoked={}, audits={audit_count}",
                    counts.0, counts.1
                )
                .into());
            }
        }
        ["expire-credential", tenant, email] => {
            let tenant_id = TenantId::parse(tenant)?;
            let result = sqlx::query(
                "UPDATE core.principal_credentials c SET expires_at=now()-interval '1 second', updated_at=now() FROM core.principals p WHERE c.principal_id=p.id AND c.tenant_id=p.tenant_id AND p.tenant_id=$1 AND lower(p.email)=lower($2) AND c.credential_kind='password'",
            )
            .bind(tenant_id.as_uuid())
            .bind(email)
            .execute(&mut *connection)
            .await?;
            require_one(result.rows_affected(), "credential")?;
        }
        ["verify-idempotency-safe"] => {
            let unsafe_rows: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM runtime.idempotency_keys WHERE response_body::text LIKE '%access_token%' OR response_body::text LIKE '%jxk_%' OR response_body ? 'password' OR response_body::text LIKE '%secret%' OR response_body::text LIKE '%argon2%'",
            )
            .fetch_one(&mut *connection)
            .await?;
            if unsafe_rows != 0 {
                return Err("idempotency response_body contains forbidden secret material".into());
            }
        }
        ["verify-human-revocation", tenant, principal] => {
            let tenant_id = TenantId::parse(tenant)?;
            let principal_id = PrincipalId::parse(principal)?;
            let (kind, status): (String, String) = sqlx::query_as(
                "SELECT kind, status FROM core.principals WHERE tenant_id=$1 AND id=$2",
            )
            .bind(tenant_id.as_uuid())
            .bind(principal_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if status != "revoked" {
                return Err(format!("principal status must be revoked, found {status}").into());
            }
            if kind == "human" {
                let org_status: Option<String> = sqlx::query_scalar(
                    "SELECT status FROM core.organizations WHERE tenant_id=$1 AND owner_principal_id=$2 AND organization_kind='personal'",
                )
                .bind(tenant_id.as_uuid())
                .bind(principal_id.as_uuid())
                .fetch_optional(&mut *connection)
                .await?;
                if org_status.as_deref() != Some("archived") {
                    return Err(format!(
                        "personal organization must be archived on revocation, found {:?}",
                        org_status
                    )
                    .into());
                }
            }
            let (active_sessions, revoked_sessions): (i64, i64) = sqlx::query_as(
                "SELECT count(*) FILTER (WHERE status='active'), count(*) FILTER (WHERE status='revoked' AND revoked_at IS NOT NULL) FROM runtime.auth_sessions WHERE tenant_id=$1 AND principal_id=$2",
            )
            .bind(tenant_id.as_uuid())
            .bind(principal_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if active_sessions != 0 || revoked_sessions < 1 {
                return Err(format!(
                    "auth sessions not fully revoked: active={active_sessions} revoked={revoked_sessions}"
                )
                .into());
            }
            let (active_credentials, revoked_credentials): (i64, i64) = sqlx::query_as(
                "SELECT count(*) FILTER (WHERE status='active'), count(*) FILTER (WHERE status='revoked' AND revoked_at IS NOT NULL) FROM core.principal_credentials WHERE tenant_id=$1 AND principal_id=$2",
            )
            .bind(tenant_id.as_uuid())
            .bind(principal_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if active_credentials != 0 || revoked_credentials < 1 {
                return Err(format!(
                    "credentials not fully revoked: active={active_credentials} revoked={revoked_credentials}"
                )
                .into());
            }
        }
        ["verify-suspended-cascade", tenant, principal] => {
            let tenant_id = TenantId::parse(tenant)?;
            let principal_id = PrincipalId::parse(principal)?;
            let status: String = sqlx::query_scalar(
                "SELECT status FROM core.principals WHERE tenant_id=$1 AND id=$2",
            )
            .bind(tenant_id.as_uuid())
            .bind(principal_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if status != "suspended" {
                return Err(format!("principal status must be suspended, found {status}").into());
            }
            let active_sessions: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM runtime.auth_sessions WHERE tenant_id=$1 AND principal_id=$2 AND status='active'",
            )
            .bind(tenant_id.as_uuid())
            .bind(principal_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if active_sessions != 0 {
                return Err(format!(
                    "suspended principal still has {active_sessions} active sessions"
                )
                .into());
            }
            let active_credentials: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.principal_credentials WHERE tenant_id=$1 AND principal_id=$2 AND status='active'",
            )
            .bind(tenant_id.as_uuid())
            .bind(principal_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if active_credentials < 1 {
                return Err("suspension must keep active credentials".into());
            }
            let org_status: Option<String> = sqlx::query_scalar(
                "SELECT status FROM core.organizations WHERE tenant_id=$1 AND owner_principal_id=$2 AND organization_kind='personal'",
            )
            .bind(tenant_id.as_uuid())
            .bind(principal_id.as_uuid())
            .fetch_optional(&mut *connection)
            .await?;
            if org_status.as_deref() == Some("archived") {
                return Err("suspension must not archive the personal organization".into());
            }
        }
        ["verify-audit-deny", tenant, actor, action, min_count] => {
            let tenant_id = TenantId::parse(tenant)?;
            let actor_id = PrincipalId::parse(actor)?;
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.audit_logs WHERE tenant_id=$1 AND actor_principal_id=$2 AND action=$3 AND decision='deny'",
            )
            .bind(tenant_id.as_uuid())
            .bind(actor_id.as_uuid())
            .bind(action)
            .fetch_one(&mut *connection)
            .await?;
            if count < min_count.parse::<i64>()? {
                return Err(format!(
                    "expected at least {min_count} denied audit rows for {action}, found {count}"
                )
                .into());
            }
        }
        ["verify-allowed-write", tenant, event_type, entity_type, entity_id, operation] => {
            let tenant_id = TenantId::parse(tenant)?;
            let outbox_count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.outbox_events WHERE tenant_id=$1 AND event_type=$2 AND event_version=1 AND hop_count=0 AND payload->>'entity_type'=$3 AND payload->>'entity_id'=$4 AND payload->>'operation'=$5",
            )
            .bind(tenant_id.as_uuid())
            .bind(event_type)
            .bind(entity_type)
            .bind(entity_id)
            .bind(operation)
            .fetch_one(&mut *connection)
            .await?;
            if outbox_count < 1 {
                return Err(format!("missing outbox event {event_type} for {entity_id}").into());
            }
            let matched_audit: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.outbox_events o JOIN core.audit_logs a ON a.tenant_id=o.tenant_id AND a.correlation_id=o.correlation_id AND a.event_id=o.id WHERE o.tenant_id=$1 AND o.event_type=$2 AND a.decision='allow' AND a.reason_code='authz.allow' AND a.action=o.event_type",
            )
            .bind(tenant_id.as_uuid())
            .bind(event_type)
            .fetch_one(&mut *connection)
            .await?;
            if matched_audit < outbox_count {
                return Err(format!(
                    "outbox events lack matching allow audit rows: outbox={outbox_count} matched={matched_audit}"
                )
                .into());
            }
        }
        ["verify-no-secret-material", tenant, canary] => {
            let tenant_id = TenantId::parse(tenant)?;
            let pattern = format!("%{canary}%");
            let argon_pattern = "%$argon2%";
            let idempotency_rows: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM runtime.idempotency_keys WHERE tenant_id=$1 AND (response_body::text LIKE $2 OR response_body::text LIKE $3)",
            )
            .bind(tenant_id.as_uuid())
            .bind(&pattern)
            .bind(argon_pattern)
            .fetch_one(&mut *connection)
            .await?;
            let audit_rows: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.audit_logs WHERE tenant_id=$1 AND (to_jsonb(audit_logs)::text LIKE $2 OR to_jsonb(audit_logs)::text LIKE $3)",
            )
            .bind(tenant_id.as_uuid())
            .bind(&pattern)
            .bind(argon_pattern)
            .fetch_one(&mut *connection)
            .await?;
            let outbox_rows: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.outbox_events WHERE tenant_id=$1 AND (to_jsonb(outbox_events)::text LIKE $2 OR to_jsonb(outbox_events)::text LIKE $3)",
            )
            .bind(tenant_id.as_uuid())
            .bind(&pattern)
            .bind(argon_pattern)
            .fetch_one(&mut *connection)
            .await?;
            let credential_plaintext: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.principal_credentials WHERE tenant_id=$1 AND secret_hash LIKE $2",
            )
            .bind(tenant_id.as_uuid())
            .bind(&pattern)
            .fetch_one(&mut *connection)
            .await?;
            if idempotency_rows != 0
                || audit_rows != 0
                || outbox_rows != 0
                || credential_plaintext != 0
            {
                return Err(format!(
                    "secret material leaked: idempotency={idempotency_rows} audit={audit_rows} outbox={outbox_rows} credentials={credential_plaintext}"
                )
                .into());
            }
        }
        ["verify-credential-argon2", tenant, credential] => {
            let tenant_id = TenantId::parse(tenant)?;
            let credential_id = jixia_contracts::CredentialId::parse(credential)?;
            let hash: String = sqlx::query_scalar(
                "SELECT secret_hash FROM core.principal_credentials WHERE tenant_id=$1 AND id=$2",
            )
            .bind(tenant_id.as_uuid())
            .bind(credential_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if !hash.starts_with("$argon2id$") || hash.len() < 40 {
                return Err("credential secret_hash is not a production Argon2id hash".into());
            }
        }
        ["verify-config-version", tenant, space, version] => {
            let tenant_id = TenantId::parse(tenant)?;
            let space_id = jixia_contracts::SpaceId::parse(space)?;
            let stored: i32 = sqlx::query_scalar(
                "SELECT version FROM core.space_configurations WHERE tenant_id=$1 AND space_id=$2",
            )
            .bind(tenant_id.as_uuid())
            .bind(space_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if i64::from(stored) != version.parse::<i64>()? {
                return Err(format!(
                    "space configuration version mismatch: stored={stored} expected={version}"
                )
                .into());
            }
        }
        ["verify-space-deleted", tenant, space, expected_slug] => {
            let tenant_id = TenantId::parse(tenant)?;
            let space_id = jixia_contracts::SpaceId::parse(space)?;
            let (status, slug): (String, String) =
                sqlx::query_as("SELECT status, slug FROM core.spaces WHERE tenant_id=$1 AND id=$2")
                    .bind(tenant_id.as_uuid())
                    .bind(space_id.as_uuid())
                    .fetch_one(&mut *connection)
                    .await?;
            let deleted_present: bool = sqlx::query_scalar(
                "SELECT deleted_at IS NOT NULL FROM core.spaces WHERE tenant_id=$1 AND id=$2",
            )
            .bind(tenant_id.as_uuid())
            .bind(space_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if status != "deleted" || !deleted_present || slug != *expected_slug {
                return Err(format!(
                    "space must be deleted with retained slug: status={status} deleted_at_set={deleted_present} slug={slug}"
                )
                .into());
            }
        }
        ["verify-credential-status", tenant, credential, expected_status] => {
            let tenant_id = TenantId::parse(tenant)?;
            let credential_id = jixia_contracts::CredentialId::parse(credential)?;
            let (status, revoked_present): (String, bool) = sqlx::query_as(
                "SELECT status, revoked_at IS NOT NULL FROM core.principal_credentials WHERE tenant_id=$1 AND id=$2",
            )
            .bind(tenant_id.as_uuid())
            .bind(credential_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            let consistent = if expected_status == &"revoked" {
                status == "revoked" && revoked_present
            } else {
                status == "active" && !revoked_present
            };
            if !consistent {
                return Err(format!(
                    "credential state mismatch: status={status} revoked_at_set={revoked_present} expected={expected_status}"
                )
                .into());
            }
        }
        ["verify-active-credential-count", tenant, principal, expected] => {
            let tenant_id = TenantId::parse(tenant)?;
            let principal_id = PrincipalId::parse(principal)?;
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.principal_credentials WHERE tenant_id=$1 AND principal_id=$2 AND status='active'",
            )
            .bind(tenant_id.as_uuid())
            .bind(principal_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if count != expected.parse::<i64>()? {
                return Err(format!(
                    "active credential count mismatch for {principal}: found {count} expected {expected}"
                )
                .into());
            }
        }
        ["verify-entity-version", tenant, kind, entity, expected] => {
            let tenant_id = TenantId::parse(tenant)?;
            let uuid = match *kind {
                "organization" => jixia_contracts::OrganizationId::parse(entity)?.as_uuid(),
                "principal" => jixia_contracts::PrincipalId::parse(entity)?.as_uuid(),
                "space" => jixia_contracts::SpaceId::parse(entity)?.as_uuid(),
                "credential" => jixia_contracts::CredentialId::parse(entity)?.as_uuid(),
                _ => return Err("unsupported version entity kind".into()),
            };
            let stored: i32 = match *kind {
                "organization" => {
                    sqlx::query_scalar(
                        "SELECT version FROM core.organizations WHERE tenant_id=$1 AND id=$2",
                    )
                    .bind(tenant_id.as_uuid())
                    .bind(uuid)
                    .fetch_one(&mut *connection)
                    .await?
                }
                "principal" => {
                    sqlx::query_scalar(
                        "SELECT version FROM core.principals WHERE tenant_id=$1 AND id=$2",
                    )
                    .bind(tenant_id.as_uuid())
                    .bind(uuid)
                    .fetch_one(&mut *connection)
                    .await?
                }
                "space" => {
                    sqlx::query_scalar(
                        "SELECT version FROM core.spaces WHERE tenant_id=$1 AND id=$2",
                    )
                    .bind(tenant_id.as_uuid())
                    .bind(uuid)
                    .fetch_one(&mut *connection)
                    .await?
                }
                "credential" => sqlx::query_scalar(
                    "SELECT version FROM core.principal_credentials WHERE tenant_id=$1 AND id=$2",
                )
                .bind(tenant_id.as_uuid())
                .bind(uuid)
                .fetch_one(&mut *connection)
                .await?,
                _ => return Err("unsupported version entity kind".into()),
            };
            if i64::from(stored) != expected.parse::<i64>()? {
                return Err(format!(
                    "entity version mismatch for {kind} {entity}: stored={stored} expected={expected}"
                )
                .into());
            }
        }
        ["verify-event-count", tenant, event_type, entity_id, expected] => {
            let tenant_id = TenantId::parse(tenant)?;
            let expected_count = expected.parse::<i64>()?;
            let outbox_count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.outbox_events WHERE tenant_id=$1 AND event_type=$2 AND payload->>'entity_id'=$3",
            )
            .bind(tenant_id.as_uuid())
            .bind(event_type)
            .bind(entity_id)
            .fetch_one(&mut *connection)
            .await?;
            let audit_count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.outbox_events o JOIN core.audit_logs a ON a.tenant_id=o.tenant_id AND a.correlation_id=o.correlation_id AND a.event_id=o.id WHERE o.tenant_id=$1 AND o.event_type=$2 AND o.payload->>'entity_id'=$3 AND a.decision='allow' AND a.reason_code='authz.allow' AND a.action=o.event_type",
            )
            .bind(tenant_id.as_uuid())
            .bind(event_type)
            .bind(entity_id)
            .fetch_one(&mut *connection)
            .await?;
            if outbox_count != expected_count || audit_count != expected_count {
                return Err(format!(
                    "event count mismatch for {event_type} {entity_id}: outbox={outbox_count} audit={audit_count} expected={expected_count}"
                )
                .into());
            }
        }
        ["verify-organization-membership-row-count", tenant, organization, principal, expected] => {
            let tenant_id = TenantId::parse(tenant)?;
            let organization_id = OrganizationId::parse(organization)?;
            let principal_id = PrincipalId::parse(principal)?;
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.organization_memberships WHERE tenant_id=$1 AND organization_id=$2 AND principal_id=$3",
            )
            .bind(tenant_id.as_uuid())
            .bind(organization_id.as_uuid())
            .bind(principal_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if count != expected.parse::<i64>()? {
                return Err(format!(
                    "organization membership row count mismatch: found {count} expected {expected}"
                )
                .into());
            }
        }
        ["verify-space-membership-row-count", tenant, space, principal, expected] => {
            let tenant_id = TenantId::parse(tenant)?;
            let space_id = SpaceId::parse(space)?;
            let principal_id = PrincipalId::parse(principal)?;
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.space_memberships WHERE tenant_id=$1 AND space_id=$2 AND principal_id=$3",
            )
            .bind(tenant_id.as_uuid())
            .bind(space_id.as_uuid())
            .bind(principal_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if count != expected.parse::<i64>()? {
                return Err(format!(
                    "space membership row count mismatch: found {count} expected {expected}"
                )
                .into());
            }
        }
        ["verify-role-permission-row-count", tenant, role, permission, expected] => {
            let tenant_id = TenantId::parse(tenant)?;
            let role_id = RoleId::parse(role)?;
            let permission_id = PermissionId::parse(permission)?;
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.role_permissions WHERE tenant_id=$1 AND role_id=$2 AND permission_id=$3",
            )
            .bind(tenant_id.as_uuid())
            .bind(role_id.as_uuid())
            .bind(permission_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            if count != expected.parse::<i64>()? {
                return Err(format!(
                    "role permission row count mismatch: found {count} expected {expected}"
                )
                .into());
            }
        }
        ["verify-role-assignment-row-count", tenant, principal, role, scope_kind, organization, space, expected] =>
        {
            let tenant_id = TenantId::parse(tenant)?;
            let principal_id = PrincipalId::parse(principal)?;
            let role_id = RoleId::parse(role)?;
            if !matches!(*scope_kind, "tenant" | "organization" | "space") {
                return Err("invalid role assignment scope kind".into());
            }
            let organization_uuid = if *organization == "-" {
                None
            } else {
                Some(OrganizationId::parse(organization)?.as_uuid())
            };
            let space_uuid = if *space == "-" {
                None
            } else {
                Some(SpaceId::parse(space)?.as_uuid())
            };
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.principal_role_assignments WHERE tenant_id=$1 AND principal_id=$2 AND role_id=$3 AND scope_kind=$4 AND organization_id IS NOT DISTINCT FROM $5 AND space_id IS NOT DISTINCT FROM $6",
            )
            .bind(tenant_id.as_uuid())
            .bind(principal_id.as_uuid())
            .bind(role_id.as_uuid())
            .bind(*scope_kind)
            .bind(organization_uuid)
            .bind(space_uuid)
            .fetch_one(&mut *connection)
            .await?;
            if count != expected.parse::<i64>()? {
                return Err(format!(
                    "role assignment row count mismatch: found {count} expected {expected}"
                )
                .into());
            }
        }
        ["audit-decision-count", tenant, actor, action, decision] => {
            let tenant_id = TenantId::parse(tenant)?;
            let actor_id = PrincipalId::parse(actor)?;
            if !matches!(*decision, "allow" | "deny" | "require_approval") {
                return Err("invalid audit decision".into());
            }
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.audit_logs WHERE tenant_id=$1 AND actor_principal_id=$2 AND action=$3 AND decision=$4",
            )
            .bind(tenant_id.as_uuid())
            .bind(actor_id.as_uuid())
            .bind(*action)
            .bind(*decision)
            .fetch_one(&mut *connection)
            .await?;
            println!("AUDIT_DECISION_COUNT={count}");
        }
        ["resource-count", tenant, display_name] => {
            let tenant_id = TenantId::parse(tenant)?;
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.resources WHERE tenant_id=$1 AND display_name=$2",
            )
            .bind(tenant_id.as_uuid())
            .bind(display_name)
            .fetch_one(&mut *connection)
            .await?;
            println!("RESOURCE_COUNT={count}");
        }
        ["approval-request-count", tenant, actor, status] => {
            let tenant_id = TenantId::parse(tenant)?;
            let actor_id = PrincipalId::parse(actor)?;
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM runtime.approval_requests WHERE tenant_id=$1 AND requester_principal_id=$2 AND status=$3",
            )
            .bind(tenant_id.as_uuid())
            .bind(actor_id.as_uuid())
            .bind(status)
            .fetch_one(&mut *connection)
            .await?;
            println!("APPROVAL_REQUEST_COUNT={count}");
        }
        ["set-resource-status", tenant, resource, status] => {
            let tenant_id = TenantId::parse(tenant)?;
            let resource_id = jixia_contracts::ResourceId::parse(resource)?;
            if !matches!(*status, "active" | "archived" | "deleted") {
                return Err("invalid resource status".into());
            }
            let result = sqlx::query(
                "UPDATE core.resources SET status=$1, updated_at=now(), version=version+1 WHERE tenant_id=$2 AND id=$3",
            )
            .bind(*status)
            .bind(tenant_id.as_uuid())
            .bind(resource_id.as_uuid())
            .execute(&mut *connection)
            .await?;
            require_one(result.rows_affected(), "resource")?;
        }
        ["verify-approval-request", tenant, actor, action, capability, space, delegated, min_count] =>
        {
            let tenant_id = TenantId::parse(tenant)?;
            let actor_id = PrincipalId::parse(actor)?;
            let space_id = if *space == "-" {
                None
            } else {
                Some(SpaceId::parse(space)?.as_uuid())
            };
            let delegated_id = if *delegated == "-" {
                None
            } else {
                Some(PrincipalId::parse(delegated)?.as_uuid())
            };
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM runtime.approval_requests ar \
                 JOIN core.audit_logs a ON a.tenant_id=ar.tenant_id \
                   AND a.correlation_id=ar.correlation_id \
                   AND a.decision='require_approval' \
                   AND a.reason_code=ar.reason_code \
                   AND a.action=$3 \
                 JOIN core.outbox_events o ON o.tenant_id=ar.tenant_id \
                   AND o.correlation_id=ar.correlation_id \
                   AND o.event_type='approval_request.created' \
                   AND o.payload->>'entity_id' = ('apr_' || ar.id::text) \
                 WHERE ar.tenant_id=$1 AND ar.requester_principal_id=$2 \
                   AND ar.capability_id=$4 AND ar.status='pending' \
                   AND ar.space_id IS NOT DISTINCT FROM $5::uuid \
                   AND a.delegated_by_principal_id IS NOT DISTINCT FROM $6::uuid",
            )
            .bind(tenant_id.as_uuid())
            .bind(actor_id.as_uuid())
            .bind(*action)
            .bind(*capability)
            .bind(space_id)
            .bind(delegated_id)
            .fetch_one(&mut *connection)
            .await?;
            let minimum = min_count.parse::<i64>()?;
            if count < minimum {
                return Err(format!(
                    "expected at least {minimum} approved requests for {action}/{capability}, found {count}"
                )
                .into());
            }
            println!("APPROVAL_REQUEST_VERIFIED={count}");
        }
        ["hold-space-lock", tenant, space] => {
            let tenant_id = TenantId::parse(tenant)?;
            let space_id = SpaceId::parse(space)?;
            sqlx::query("BEGIN").execute(&mut *connection).await?;
            let locked: Option<uuid::Uuid> = sqlx::query_scalar(
                "SELECT id FROM core.spaces WHERE tenant_id=$1 AND id=$2 FOR UPDATE",
            )
            .bind(tenant_id.as_uuid())
            .bind(space_id.as_uuid())
            .fetch_optional(&mut *connection)
            .await?;
            if locked.is_none() {
                sqlx::query("ROLLBACK").execute(&mut *connection).await?;
                return Err("space not found".into());
            }
            println!("SPACE_LOCK_HELD=1");
            io::stdout().flush()?;
            let mut line = String::new();
            let _ = io::stdin().read_line(&mut line)?;
            sqlx::query("ROLLBACK").execute(&mut *connection).await?;
        }
        ["deadlock-count"] => {
            let deadlocks: i64 = sqlx::query_scalar(
                "SELECT deadlocks FROM pg_stat_database WHERE datname=current_database()",
            )
            .fetch_one(&mut *connection)
            .await?;
            println!("DEADLOCK_COUNT={deadlocks}");
        }
        ["outbox-status-by-entity", tenant, event_type, entity_id] => {
            let tenant_id = TenantId::parse(tenant)?;
            let row: Option<OutboxStatusRow> = sqlx::query_as(
                "SELECT id::text, status, attempts, dispatched_at IS NOT NULL, \
                            correlation_id::text, available_at::text, dispatched_at::text \
                     FROM core.outbox_events \
                     WHERE tenant_id=$1 AND event_type=$2 AND payload->>'entity_id'=$3 \
                     ORDER BY created_at DESC, id DESC LIMIT 1",
            )
            .bind(tenant_id.as_uuid())
            .bind(*event_type)
            .bind(*entity_id)
            .fetch_optional(&mut *connection)
            .await?;
            let (
                event_id,
                status,
                attempts,
                dispatched_set,
                correlation_id,
                available_at,
                dispatched_at,
            ) = row.ok_or("outbox event not found")?;
            println!("OUTBOX_EVENT_ID=evt_{event_id}");
            println!("OUTBOX_EVENT_STATUS={status}");
            println!("OUTBOX_EVENT_ATTEMPTS={attempts}");
            println!(
                "OUTBOX_EVENT_DISPATCHED_AT_SET={}",
                u8::from(dispatched_set)
            );
            println!("OUTBOX_EVENT_CORRELATION_ID={correlation_id}");
            println!("OUTBOX_EVENT_AVAILABLE_AT={available_at}");
            println!(
                "OUTBOX_EVENT_DISPATCHED_AT={}",
                dispatched_at.as_deref().unwrap_or("-")
            );
        }
        ["outbox-dead-letter-count", tenant] => {
            let tenant_id = TenantId::parse(tenant)?;
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.outbox_events WHERE tenant_id=$1 AND status='dead_letter'",
            )
            .bind(tenant_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            println!("DEAD_LETTER_COUNT={count}");
        }
        ["outbox-event-counts", tenant] => {
            let tenant_id = TenantId::parse(tenant)?;
            let (pending, dispatched, dead_letter): (i64, i64, i64) = sqlx::query_as(
                "SELECT count(*) FILTER (WHERE status='pending'), \
                        count(*) FILTER (WHERE status='dispatched'), \
                        count(*) FILTER (WHERE status='dead_letter') \
                 FROM core.outbox_events WHERE tenant_id=$1",
            )
            .bind(tenant_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            println!("OUTBOX_PENDING={pending}");
            println!("OUTBOX_DISPATCHED={dispatched}");
            println!("OUTBOX_DEAD_LETTER={dead_letter}");
        }
        ["seed-outbox-event", tenant, event_type, event_version, status, attempts, available_offset_ms, hop_count] =>
        {
            let tenant_id = TenantId::parse(tenant)?;
            let parsed_event_type = EventType::parse(event_type)?;
            let event_version = event_version.parse::<i32>()?;
            if !matches!(*status, "pending" | "dispatched" | "dead_letter") {
                return Err("invalid outbox status".into());
            }
            let attempts = attempts.parse::<i32>()?;
            let available_offset_ms = available_offset_ms.parse::<i64>()?;
            let hop_count = hop_count.parse::<i16>()?;
            let event_id = EventId::new_v7();
            let resource_id = ResourceId::new_v7();
            let payload = serde_json::to_value(EventPayload {
                entity_type: EntityType::Resource,
                entity_id: AnyEntityId::parse(&resource_id.to_external())?,
                operation: EventOperation::Created,
            })?;
            let correlation_id = UuidString::new_v7();
            let dispatched_at = if *status == "dispatched" {
                Some("now()")
            } else {
                None
            };
            if dispatched_at.is_some() {
                sqlx::query(
                    "INSERT INTO core.outbox_events \
                     (id, tenant_id, event_type, event_version, correlation_id, hop_count, payload, status, attempts, available_at, dispatched_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, now() + ($10::double precision * interval '1 millisecond'), now())",
                )
                .bind(event_id.as_uuid())
                .bind(tenant_id.as_uuid())
                .bind(parsed_event_type.as_str())
                .bind(event_version)
                .bind(correlation_id.as_uuid())
                .bind(hop_count)
                .bind(payload)
                .bind(*status)
                .bind(attempts)
                .bind(available_offset_ms as f64)
                .execute(&mut *connection)
                .await?;
            } else {
                sqlx::query(
                    "INSERT INTO core.outbox_events \
                     (id, tenant_id, event_type, event_version, correlation_id, hop_count, payload, status, attempts, available_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, now() + ($10::double precision * interval '1 millisecond'))",
                )
                .bind(event_id.as_uuid())
                .bind(tenant_id.as_uuid())
                .bind(parsed_event_type.as_str())
                .bind(event_version)
                .bind(correlation_id.as_uuid())
                .bind(hop_count)
                .bind(payload)
                .bind(*status)
                .bind(attempts)
                .bind(available_offset_ms as f64)
                .execute(&mut *connection)
                .await?;
            }
            println!("SEEDED_EVENT_ID={}", event_id.to_external());
            println!("SEEDED_ENTITY_ID={}", resource_id.to_external());
        }
        ["seed-audit-rows", tenant, count, age_seconds] => {
            let tenant_id = TenantId::parse(tenant)?;
            let count = count.parse::<i64>()?;
            let age_seconds = age_seconds.parse::<f64>()?;
            if !(1..=5000).contains(&count) {
                return Err("audit row count must be between 1 and 5000".into());
            }
            let inserted = sqlx::query(
                "INSERT INTO core.audit_logs \
                 (id, tenant_id, occurred_at, action, resource_kind, resource_id, decision, reason_code, correlation_id) \
                 SELECT uuidv7(), $1, now() - make_interval(secs => $2) + (g * interval '1 microsecond'), \
                        'wave4.audit.fixture', 'resource', uuidv7(), 'allow', 'authz.allow', uuidv7() \
                 FROM generate_series(1, $3::bigint) AS g",
            )
            .bind(tenant_id.as_uuid())
            .bind(age_seconds)
            .bind(count)
            .execute(&mut *connection)
            .await?
            .rows_affected();
            println!("SEEDED_AUDIT_ROWS={inserted}");
        }
        ["audit-retention-state", tenant] => {
            let tenant_id = TenantId::parse(tenant)?;
            let (expired, total): (i64, i64) = sqlx::query_as(
                "SELECT count(*) FILTER (WHERE occurred_at < now() - interval '365 days'), count(*) \
                 FROM core.audit_logs WHERE tenant_id = $1",
            )
            .bind(tenant_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            let (batches, exported, purged, purged_rows): (i64, i64, i64, i64) = sqlx::query_as(
                "SELECT count(*), \
                        count(*) FILTER (WHERE status = 'exported'), \
                        count(*) FILTER (WHERE status = 'purged'), \
                        coalesce(sum(purged_rows), 0)::bigint \
                 FROM runtime.audit_archive_batches WHERE tenant_id = $1",
            )
            .bind(tenant_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            let summaries: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM core.audit_logs \
                 WHERE tenant_id = $1 AND action = 'audit.retention.purged' \
                   AND reason_code = 'maintenance.audit_retention_purged'",
            )
            .bind(tenant_id.as_uuid())
            .fetch_one(&mut *connection)
            .await?;
            println!("AUDIT_EXPIRED={expired}");
            println!("AUDIT_TOTAL={total}");
            println!("ARCHIVE_BATCHES={batches}");
            println!("ARCHIVE_EXPORTED={exported}");
            println!("ARCHIVE_PURGED={purged}");
            println!("ARCHIVE_PURGED_ROWS={purged_rows}");
            println!("RETENTION_SUMMARY_ROWS={summaries}");
        }
        ["export-audit-batches-only", export_dir, batch_size] => {
            let parsed_size = batch_size.parse::<u32>()?;
            let url = std::env::var("MIGRATOR_DATABASE_URL")?;
            let mut maintenance = AuditRetentionMaintenance::connect(&url).await?;
            let mut options = AuditRetentionOptions::new(PathBuf::from(export_dir));
            options.batch_size = parsed_size;
            let report = maintenance.export_only(&options).await?;
            maintenance.close().await?;
            println!("EXPORTED_BATCHES={}", report.exported_batches);
            println!("EXPORTED_ROWS={}", report.exported_rows);
        }
        ["run-migrations"] => {
            let url = std::env::var("MIGRATOR_DATABASE_URL")?;
            jixia_kernel::run_migrations(&url).await?;
            println!("MIGRATIONS_APPLIED=1");
        }
        ["sha256-file", path] => {
            let bytes = std::fs::read(path)?;
            let digest = Sha256::digest(&bytes);
            let mut hex = String::with_capacity(digest.len() * 2);
            for byte in digest {
                hex.push_str(&format!("{byte:02x}"));
            }
            println!("SHA256={hex}");
        }
        ["create-superuser-role", role, password] => {
            if role.is_empty()
                || !role
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
            {
                return Err("role name must be lowercase alphanumeric or underscore".into());
            }
            let escaped = password.replace('\'', "''");
            let statement = format!("CREATE ROLE {role} LOGIN SUPERUSER PASSWORD '{escaped}'");
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .execute(&mut *connection)
                .await?;
            println!("ROLE_CREATED={role}");
        }
        ["drop-role", role] => {
            if role.is_empty()
                || !role
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
            {
                return Err("role name must be lowercase alphanumeric or underscore".into());
            }
            let statement = format!("DROP ROLE {role}");
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .execute(&mut *connection)
                .await?;
            println!("ROLE_DROPPED={role}");
        }
        ["receipt-count", tenant, consumer_name, event_id] => {
            let tenant_id = TenantId::parse(tenant)?;
            let event_uuid = if *event_id == "-" {
                None
            } else {
                Some(EventId::parse(event_id)?.as_uuid())
            };
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM runtime.outbox_consumer_receipts \
                 WHERE tenant_id=$1 AND consumer_name=$2 AND ($3::uuid IS NULL OR event_id=$3)",
            )
            .bind(tenant_id.as_uuid())
            .bind(*consumer_name)
            .bind(event_uuid)
            .fetch_one(&mut *connection)
            .await?;
            println!("RECEIPT_COUNT={count}");
        }
        _ => return Err("unsupported fixture command".into()),
    }
    Ok(())
}

fn require_one(rows: u64, entity: &str) -> Result<(), Box<dyn Error + Send + Sync>> {
    if rows == 1 {
        Ok(())
    } else {
        Err(format!("expected one {entity} row, updated {rows}").into())
    }
}
