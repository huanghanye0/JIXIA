pub mod password;
pub(crate) mod storage;
pub mod token;

use crate::idempotency::{
    canonical_request_digest, persist, replay, IdempotencyRequest, StoredResponse,
};
use crate::pdp::{enforce_pep, PepRequest, PrincipalSnapshot};
use crate::{lookup_tenant_by_slug, DbPools, KernelError};
use jixia_contracts::{
    AuthSessionResponse, ErrorCode, LoginRequest, OrganizationId, Principal, PrincipalId,
    RegisterRequest, ResourceScope, TenantStatus, UuidString,
};
use jixia_domain_identity::{
    normalize_email, parse_principal_kind, validate_name, validate_password, IdempotencyKey,
    IdempotencyMethod, IdempotencyScope, SessionToken,
};
use jixia_kernel_boundary::{
    AuditChannel, AuditRecord, SystemContext, SystemPurpose, TenantContext,
};
use password::PasswordHasherService;
use secrecy::SecretString;
use serde_json::json;
use std::sync::Arc;
use storage::{create_human, fetch_organization, fetch_principal, insert_audit, issue_session};

#[derive(Clone)]
pub struct AuthService {
    pub(crate) passwords: Arc<PasswordHasherService>,
    pub(crate) pepper: SecretString,
    system_token: SecretString,
    pub(crate) session_ttl: u64,
    pub(crate) idempotency_ttl: u64,
}

#[derive(Debug, Clone)]
pub struct AuthenticatedSession {
    pub context: TenantContext,
    pub session_id: UuidString,
    pub principal: Principal,
}

impl AuthService {
    pub fn new(
        system_token: SecretString,
        pepper: SecretString,
        session_ttl: u64,
        idempotency_ttl: u64,
    ) -> Result<Self, KernelError> {
        Ok(Self {
            passwords: Arc::new(PasswordHasherService::new()?),
            pepper,
            system_token,
            session_ttl,
            idempotency_ttl,
        })
    }

    pub fn authenticates_system(&self, raw: &str) -> bool {
        token::system_token_matches(&self.system_token, raw)
    }

    pub(crate) async fn hash_password(
        &self,
        password: SecretString,
    ) -> Result<String, KernelError> {
        let passwords = Arc::clone(&self.passwords);
        sqlx::__rt::spawn_blocking(move || passwords.hash(&password)).await
    }

    pub async fn hash_secret(&self, secret: SecretString) -> Result<String, KernelError> {
        self.hash_password(secret).await
    }

    async fn verify_password(&self, password: SecretString, stored: Option<String>) -> bool {
        let passwords = Arc::clone(&self.passwords);
        sqlx::__rt::spawn_blocking(move || passwords.verify_or_dummy(&password, stored.as_deref()))
            .await
    }

    pub async fn login(
        &self,
        pools: &DbPools,
        request: LoginRequest,
    ) -> Result<AuthSessionResponse, KernelError> {
        validate_password(&request.password)?;
        let email = normalize_email(&request.email)?;
        let password = SecretString::from(request.password);
        let tenant = lookup_tenant_by_slug(pools, &request.tenant_slug).await?;
        let Some(tenant) = tenant.filter(|tenant| tenant.status == TenantStatus::Active) else {
            self.verify_password(password, None).await;
            return Err(unauthenticated());
        };
        let mut tx = pools
            .begin_system_tenant_tx(SystemContext::new(SystemPurpose::Bootstrap), tenant.id)
            .await?;
        let principal = storage::find_principal_by_email(tx.executor(), &email).await?;
        let credential: Option<(String, bool)> = if let Some(principal) = &principal {
            sqlx::query_as("SELECT secret_hash, (expires_at IS NULL OR expires_at>now()) FROM core.principal_credentials WHERE principal_id=$1 AND credential_kind='password' AND status='active' ORDER BY created_at DESC LIMIT 1")
                .bind(principal.id.as_uuid()).fetch_optional(tx.executor()).await?
        } else {
            None
        };
        let valid = self
            .verify_password(password, credential.as_ref().map(|(hash, _)| hash.clone()))
            .await;
        let permitted = valid
            && credential.as_ref().is_some_and(|(_, fresh)| *fresh)
            && principal
                .as_ref()
                .is_some_and(|p| p.status == jixia_contracts::PrincipalStatus::Active);
        if !permitted {
            tx.rollback().await?;
            pools
                .denied_audit_sink()
                .persist_denied(
                    tenant.id,
                    AuditChannel::denied(AuditRecord {
                        action: "auth.login".to_owned(),
                        reason_code: "auth.invalid_credentials".to_owned(),
                        correlation_id: UuidString::new_v7(),
                    }),
                )
                .await?;
            return Err(unauthenticated());
        }
        let principal = principal.ok_or_else(unauthenticated)?;
        let response = issue_session(tx.executor(), self, principal.clone(), None).await?;
        insert_audit(
            tx.executor(),
            tenant.id,
            Some(principal.id),
            "auth.login",
            "auth.login_succeeded",
        )
        .await?;
        tx.commit().await?;
        Ok(response)
    }

    pub async fn register(
        &self,
        pools: &DbPools,
        request: RegisterRequest,
        idempotency: Option<IdempotencyRequest>,
    ) -> Result<AuthSessionResponse, KernelError> {
        validate_password(&request.password)?;
        validate_name(&request.display_name)?;
        let email = normalize_email(&request.email)?;
        let tenant = lookup_tenant_by_slug(pools, &request.tenant_slug).await?;
        let Some(tenant) =
            tenant.filter(|t| t.status == TenantStatus::Active && t.allow_self_registration)
        else {
            return Err(reject(
                ErrorCode::Forbidden,
                "self registration is not allowed",
            ));
        };
        let mut tx = pools
            .begin_system_tenant_tx(SystemContext::new(SystemPurpose::Bootstrap), tenant.id)
            .await?;
        let scope = IdempotencyScope::Tenant(tenant.id);
        if let Some(body) = replay(
            tx.executor(),
            &scope,
            IdempotencyMethod::Post,
            "/api/v1/auth/register",
            idempotency.as_ref(),
        )
        .await?
        {
            let principal_id: PrincipalId = decode(
                body.get("principal_id")
                    .cloned()
                    .ok_or(KernelError::Crypto)?,
            )?;
            let organization_id: OrganizationId = decode(
                body.get("personal_organization_id")
                    .cloned()
                    .ok_or(KernelError::Crypto)?,
            )?;
            let principal = fetch_principal(tx.executor(), principal_id).await?;
            let organization = fetch_organization(tx.executor(), organization_id).await?;
            if principal.status != jixia_contracts::PrincipalStatus::Active {
                return Err(unauthenticated());
            }
            let response =
                issue_session(tx.executor(), self, principal, Some(organization)).await?;
            tx.commit().await?;
            return Ok(response);
        }
        let hash = self
            .hash_password(SecretString::from(request.password))
            .await?;
        let (principal, organization) = create_human(
            tx.executor(),
            tenant.id,
            &email,
            &request.display_name,
            &hash,
        )
        .await?;
        let response = issue_session(
            tx.executor(),
            self,
            principal.clone(),
            Some(organization.clone()),
        )
        .await?;
        insert_audit(
            tx.executor(),
            tenant.id,
            Some(principal.id),
            "auth.registered",
            "auth.register_allowed",
        )
        .await?;
        persist(
            tx.executor(),
            &scope,
            IdempotencyMethod::Post,
            "/api/v1/auth/register",
            idempotency.as_ref(),
            StoredResponse {
                status: 201,
                body: json!({"principal_id":principal.id,"personal_organization_id":organization.id}),
                ttl: self.idempotency_ttl,
            },
        )
        .await?;
        tx.commit().await?;
        Ok(response)
    }

    pub async fn authenticate(
        &self,
        pools: &DbPools,
        raw: &str,
    ) -> Result<AuthenticatedSession, KernelError> {
        let token = SessionToken::parse(raw).map_err(|_| unauthenticated())?;
        let digest = token::token_digest(&self.pepper, token.as_str())?;
        let mut tx = pools
            .begin_system_tenant_tx(
                SystemContext::new(SystemPurpose::Bootstrap),
                token.tenant_id(),
            )
            .await?;
        let row: Option<(String, String, String)> = sqlx::query_as("SELECT s.id::text,s.principal_id::text,p.kind FROM runtime.auth_sessions s JOIN core.principals p ON p.tenant_id=s.tenant_id AND p.id=s.principal_id JOIN core.tenants t ON t.id=s.tenant_id WHERE s.token_hash=$1 AND s.status='active' AND s.revoked_at IS NULL AND s.expires_at>now() AND p.status='active' AND t.status='active'")
            .bind(digest.as_bytes().as_slice()).fetch_optional(tx.executor()).await?;
        let (session_id, principal_id, principal_kind) = row.ok_or_else(unauthenticated)?;
        let kind = parse_principal_kind(&principal_kind).map_err(|_| unauthenticated())?;
        let principal = fetch_principal(
            tx.executor(),
            PrincipalId::parse(&format!("{}{principal_id}", kind.prefix()))?,
        )
        .await?;
        tx.commit().await?;
        Ok(AuthenticatedSession {
            context: TenantContext::new(token.tenant_id(), principal.id),
            session_id: UuidString::parse(&session_id)?,
            principal,
        })
    }

    pub async fn logout(
        &self,
        pools: &DbPools,
        session: AuthenticatedSession,
        idempotency_key: Option<IdempotencyKey>,
    ) -> Result<(), KernelError> {
        let idempotency = idempotency_key.map(|key| {
            let identity = format!(
                "{}:{}",
                session.session_id.as_uuid(),
                session.principal.id.to_external()
            );
            IdempotencyRequest {
                key,
                digest: canonical_request_digest(
                    IdempotencyMethod::Post,
                    "/api/v1/auth/logout",
                    &[],
                    Some(&identity),
                    &[],
                ),
            }
        });
        let tenant_id = session.context.tenant_id();
        let actor_snapshot = PrincipalSnapshot::from_principal(&session.principal);
        let tx = pools.begin_tenant_tx(session.context).await?;
        let (mut tx, _authz) = enforce_pep(
            pools,
            tx,
            PepRequest {
                actor: &actor_snapshot,
                capability_raw: jixia_domain_authz::catalog::PRINCIPAL_SELF_MANAGE,
                action: "auth.logout",
                resource_kind: "tenant",
                resource_id: Some(tenant_id.as_uuid()),
                scope: ResourceScope::Tenant { tenant_id },
            },
        )
        .await?;
        let scope = IdempotencyScope::Tenant(tenant_id);
        if replay(
            tx.executor(),
            &scope,
            IdempotencyMethod::Post,
            "/api/v1/auth/logout",
            idempotency.as_ref(),
        )
        .await?
        .is_none()
        {
            sqlx::query("UPDATE runtime.auth_sessions SET status='revoked',revoked_at=now(),updated_at=now() WHERE id=$1 AND status='active'")
                .bind(session.session_id.as_uuid()).execute(tx.executor()).await?;
            insert_audit(
                tx.executor(),
                tenant_id,
                Some(session.principal.id),
                "auth.logout",
                "auth.logout_succeeded",
            )
            .await?;
            persist(
                tx.executor(),
                &scope,
                IdempotencyMethod::Post,
                "/api/v1/auth/logout",
                idempotency.as_ref(),
                StoredResponse {
                    status: 204,
                    body: json!(null),
                    ttl: self.idempotency_ttl,
                },
            )
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

pub(crate) fn unauthenticated() -> KernelError {
    reject(ErrorCode::Unauthenticated, "invalid credentials")
}
pub(crate) fn reject(code: ErrorCode, detail: &'static str) -> KernelError {
    KernelError::Request { code, detail }
}
pub(crate) fn decode<T: serde::de::DeserializeOwned>(
    body: serde_json::Value,
) -> Result<T, KernelError> {
    serde_json::from_value(body).map_err(|_| KernelError::Crypto)
}
pub(crate) fn encode<T: serde::Serialize>(body: &T) -> Result<serde_json::Value, KernelError> {
    serde_json::to_value(body).map_err(|_| KernelError::Crypto)
}
