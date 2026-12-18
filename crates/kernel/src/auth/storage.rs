use super::{token, AuthService};
use crate::KernelError;
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{
    AuthSessionResponse, CredentialId, Organization, OrganizationId, OrganizationKind,
    OrganizationStatus, Principal, PrincipalId, PrincipalKind, PrincipalStatus, Slug, TenantId,
    TokenType, UtcTimestamp,
};
use jixia_domain_identity::personal_org_name;
use sqlx::{postgres::PgRow, Row};

fn principal(row: PgRow) -> Result<Principal, KernelError> {
    let kind: String = row.try_get("kind")?;
    let prefix = match kind.as_str() {
        "human" => "usr",
        "agent" => "agt",
        "service" => "svc",
        _ => return Err(KernelError::Crypto),
    };
    let id = PrincipalId::parse(&format!(
        "{prefix}_{}",
        row.try_get::<String, _>("id_text")?
    ))?;
    let status: String = row.try_get("status")?;
    Ok(Principal {
        id,
        kind: id.kind(),
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))?,
        email: row.try_get("email")?,
        display_name: row.try_get("display_name")?,
        status: match status.as_str() {
            "active" => PrincipalStatus::Active,
            "suspended" => PrincipalStatus::Suspended,
            "revoked" => PrincipalStatus::Revoked,
            _ => return Err(KernelError::Crypto),
        },
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
        updated_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("updated_at")?.to_jiff(),
        ),
    })
}

pub(crate) async fn fetch_principal(
    conn: &mut sqlx::PgConnection,
    id: PrincipalId,
) -> Result<Principal, KernelError> {
    principal(sqlx::query("SELECT id::text AS id_text, tenant_id::text AS tenant_text, kind,email,display_name,status,created_at,updated_at FROM core.principals WHERE id=$1")
        .bind(id.as_uuid()).fetch_one(conn).await?)
}

pub(crate) async fn find_principal_by_email(
    conn: &mut sqlx::PgConnection,
    email: &str,
) -> Result<Option<Principal>, KernelError> {
    sqlx::query("SELECT id::text AS id_text, tenant_id::text AS tenant_text, kind,email,display_name,status,created_at,updated_at FROM core.principals WHERE lower(email)=$1")
        .bind(email).fetch_optional(conn).await?.map(principal).transpose()
}

pub(crate) async fn fetch_organization(
    conn: &mut sqlx::PgConnection,
    id: OrganizationId,
) -> Result<Organization, KernelError> {
    let row = sqlx::query("SELECT id::text AS id_text, tenant_id::text AS tenant_text,owner_principal_id::text AS owner_text,slug,name,status,created_at,updated_at FROM core.organizations WHERE id=$1 AND organization_kind='personal'")
        .bind(id.as_uuid()).fetch_one(conn).await?;
    Ok(Organization {
        id,
        tenant_id: TenantId::parse(&format!("tnt_{}", row.try_get::<String, _>("tenant_text")?))?,
        organization_kind: OrganizationKind::Personal,
        owner_principal_id: Some(PrincipalId::parse(&format!(
            "usr_{}",
            row.try_get::<String, _>("owner_text")?
        ))?),
        slug: Slug::parse(&row.try_get::<String, _>("slug")?)?,
        name: row.try_get("name")?,
        status: match row.try_get::<String, _>("status")?.as_str() {
            "active" => OrganizationStatus::Active,
            "suspended" => OrganizationStatus::Suspended,
            "archived" => OrganizationStatus::Archived,
            _ => return Err(KernelError::Crypto),
        },
        created_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("created_at")?.to_jiff(),
        ),
        updated_at: UtcTimestamp::from_jiff(
            row.try_get::<SqlTimestamp, _>("updated_at")?.to_jiff(),
        ),
    })
}

pub(crate) async fn create_human(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    email: &str,
    display_name: &str,
    hash: &str,
) -> Result<(Principal, Organization), KernelError> {
    let principal_id = PrincipalId::new_v7(PrincipalKind::Human);
    let org_id = OrganizationId::new_v7();
    sqlx::query("INSERT INTO core.principals (id,tenant_id,kind,email,display_name,status) VALUES ($1,$2,'human',$3,$4,'active')")
        .bind(principal_id.as_uuid()).bind(tenant_id.as_uuid()).bind(email).bind(display_name).execute(&mut *conn).await?;
    sqlx::query("INSERT INTO core.organizations (id,tenant_id,organization_kind,owner_principal_id,slug,name,status) VALUES ($1,$2,'personal',$3,$4,$5,'active')")
        .bind(org_id.as_uuid()).bind(tenant_id.as_uuid()).bind(principal_id.as_uuid()).bind(format!("personal-{}", principal_id.as_uuid())).bind(personal_org_name(display_name)).execute(&mut *conn).await?;
    sqlx::query("INSERT INTO core.organization_memberships (tenant_id,organization_id,principal_id,member_role,status) VALUES ($1,$2,$3,'owner','active')")
        .bind(tenant_id.as_uuid()).bind(org_id.as_uuid()).bind(principal_id.as_uuid()).execute(&mut *conn).await?;
    sqlx::query("INSERT INTO core.principal_credentials (id,tenant_id,principal_id,credential_kind,secret_hash,status) VALUES ($1,$2,$3,'password',$4,'active')")
        .bind(CredentialId::new_v7().as_uuid()).bind(tenant_id.as_uuid()).bind(principal_id.as_uuid()).bind(hash).execute(&mut *conn).await?;
    Ok((
        fetch_principal(&mut *conn, principal_id).await?,
        fetch_organization(conn, org_id).await?,
    ))
}

pub(crate) async fn issue_session(
    conn: &mut sqlx::PgConnection,
    auth: &AuthService,
    principal: Principal,
    organization: Option<Organization>,
) -> Result<AuthSessionResponse, KernelError> {
    let token = token::issue_token(principal.tenant_id)?;
    let digest = token::token_digest(&auth.pepper, token.as_str())?;
    let expires: SqlTimestamp = sqlx::query_scalar("INSERT INTO runtime.auth_sessions (tenant_id,principal_id,token_hash,expires_at) VALUES ($1,$2,$3,now()+$4::double precision*interval '1 second') RETURNING expires_at")
        .bind(principal.tenant_id.as_uuid()).bind(principal.id.as_uuid()).bind(digest.as_bytes().as_slice()).bind(auth.session_ttl as f64).fetch_one(conn).await?;
    Ok(AuthSessionResponse {
        access_token: token.as_str().to_owned(),
        token_type: TokenType::Bearer,
        expires_at: UtcTimestamp::from_jiff(expires.to_jiff()),
        principal,
        personal_organization: organization,
    })
}

pub(crate) async fn insert_audit(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    actor: Option<PrincipalId>,
    action: &str,
    reason: &str,
) -> Result<(), KernelError> {
    sqlx::query("INSERT INTO core.audit_logs (tenant_id,actor_principal_id,action,resource_kind,resource_id,decision,reason_code,correlation_id) VALUES ($1,$2,$3,$4,$5,'allow',$6,$7)")
        .bind(tenant_id.as_uuid()).bind(actor.map(|id| id.as_uuid())).bind(action).bind(if actor.is_some() { "principal" } else { "tenant" })
        .bind(actor.map_or(tenant_id.as_uuid(), |id| id.as_uuid())).bind(reason).bind(uuid::Uuid::now_v7()).execute(conn).await?;
    Ok(())
}
