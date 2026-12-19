use crate::auth::storage::{create_human, insert_audit};
use crate::auth::{decode, encode, reject, AuthService};
use crate::idempotency::{persist, replay, IdempotencyRequest, StoredResponse};
use crate::{lookup_tenant_by_id, lookup_tenant_by_slug, DbPools, KernelError, PgSystemTenantTx};
use jiff_sqlx::Timestamp as SqlTimestamp;
use jixia_contracts::{
    ErrorCode, Principal, PrincipalId, RoleAssignmentId, RoleId, SystemBootstrapAdminRequest,
    SystemTenantCreateRequest, SystemTenantCreateResponse, Tenant, TenantId, TenantStatus,
};
use jixia_domain_identity::{
    normalize_email, validate_name, validate_password, IdempotencyMethod, IdempotencyScope,
    TenantLookupRecord,
};
use jixia_kernel_boundary::{SystemContext, SystemPurpose};
use secrecy::SecretString;

pub fn tenant_dto(record: TenantLookupRecord) -> Tenant {
    Tenant {
        id: record.id,
        slug: record.slug,
        name: record.name,
        status: record.status,
        allow_self_registration: record.allow_self_registration,
        created_at: record.created_at,
        updated_at: record.updated_at,
    }
}

impl AuthService {
    pub async fn create_tenant(
        &self,
        pools: &DbPools,
        system: SystemContext,
        request: SystemTenantCreateRequest,
        idempotency: Option<IdempotencyRequest>,
    ) -> Result<SystemTenantCreateResponse, KernelError> {
        validate_name(&request.name)?;
        if let Some(admin) = &request.initial_admin {
            normalize_email(&admin.email)?;
            validate_name(&admin.display_name)?;
            validate_password(&admin.password)?;
        }
        let mut main = pools.begin_main_tx().await?;
        let scope = IdempotencyScope::System;
        if let Some(body) = replay(
            &mut main.tx,
            &scope,
            IdempotencyMethod::Post,
            "/api/v1/system/tenants",
            idempotency.as_ref(),
        )
        .await?
        {
            let response = decode(body)?;
            main.commit().await?;
            return Ok(response);
        }
        let tenant_id = TenantId::new_v7();
        let mut tx = PgSystemTenantTx::bind(main, system, tenant_id).await?;
        let (created_at, updated_at): (SqlTimestamp, SqlTimestamp) = sqlx::query_as("INSERT INTO core.tenants (id,slug,name) VALUES ($1,$2,$3) RETURNING created_at,updated_at")
            .bind(tenant_id.as_uuid()).bind(request.slug.as_str()).bind(&request.name).fetch_one(tx.executor()).await?;
        let tenant = Tenant {
            id: tenant_id,
            slug: request.slug,
            name: request.name,
            status: TenantStatus::Active,
            allow_self_registration: false,
            created_at: jixia_contracts::UtcTimestamp::from_jiff(created_at.to_jiff()),
            updated_at: jixia_contracts::UtcTimestamp::from_jiff(updated_at.to_jiff()),
        };
        let (initial_admin_principal, personal_organization) = if let Some(admin) =
            request.initial_admin
        {
            let email = normalize_email(&admin.email)?;
            let hash = self
                .hash_password(SecretString::from(admin.password))
                .await?;
            let (principal, organization) =
                create_human(tx.executor(), tenant_id, &email, &admin.display_name, &hash).await?;
            ensure_tenant_admin_role_and_assign(tx.executor(), tenant_id, principal.id).await?;
            (Some(principal), Some(organization))
        } else {
            (None, None)
        };
        insert_audit(
            tx.executor(),
            tenant_id,
            initial_admin_principal.as_ref().map(|p| p.id),
            "system.tenant_created",
            "system.tenant_created",
        )
        .await?;
        let response = SystemTenantCreateResponse {
            tenant,
            personal_organization,
            initial_admin_principal,
        };
        let mut main = tx.into_unbound().await?;
        persist(
            &mut main.tx,
            &scope,
            IdempotencyMethod::Post,
            "/api/v1/system/tenants",
            idempotency.as_ref(),
            StoredResponse {
                status: 201,
                body: encode(&response)?,
                ttl: self.idempotency_ttl,
            },
        )
        .await?;
        main.commit().await?;
        Ok(response)
    }

    pub async fn bootstrap_admin(
        &self,
        pools: &DbPools,
        system: SystemContext,
        tenant_id: TenantId,
        request: SystemBootstrapAdminRequest,
        idempotency: Option<IdempotencyRequest>,
    ) -> Result<Principal, KernelError> {
        self.ensure_admin(pools, system, tenant_id, request, idempotency)
            .await?
            .ok_or_else(|| reject(ErrorCode::Conflict, "tenant already has an administrator"))
    }

    async fn ensure_admin(
        &self,
        pools: &DbPools,
        system: SystemContext,
        tenant_id: TenantId,
        request: SystemBootstrapAdminRequest,
        idempotency: Option<IdempotencyRequest>,
    ) -> Result<Option<Principal>, KernelError> {
        let email = normalize_email(&request.email)?;
        validate_name(&request.display_name)?;
        validate_password(&request.password)?;
        let mut tx = pools.begin_system_tenant_tx(system, tenant_id).await?;
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM core.tenants WHERE id=$1 FOR UPDATE")
                .bind(tenant_id.as_uuid())
                .fetch_optional(tx.executor())
                .await?;
        match status.as_deref() {
            None => return Err(reject(ErrorCode::NotFound, "tenant not found")),
            Some("active") => {}
            Some(_) => return Err(reject(ErrorCode::Conflict, "tenant is not active")),
        }
        let scope = IdempotencyScope::Tenant(tenant_id);
        if let Some(body) = replay(
            tx.executor(),
            &scope,
            IdempotencyMethod::Post,
            "/api/v1/system/tenants/{tenant_id}/bootstrap-admin",
            idempotency.as_ref(),
        )
        .await?
        {
            let principal = decode(body)?;
            tx.commit().await?;
            return Ok(Some(principal));
        }
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM core.principals WHERE kind='human')")
                .fetch_one(tx.executor())
                .await?;
        if exists {
            tx.commit().await?;
            return Ok(None);
        }
        let hash = self
            .hash_password(SecretString::from(request.password))
            .await?;
        let (principal, _) = create_human(
            tx.executor(),
            tenant_id,
            &email,
            &request.display_name,
            &hash,
        )
        .await?;
        ensure_tenant_admin_role_and_assign(tx.executor(), tenant_id, principal.id).await?;
        insert_audit(
            tx.executor(),
            tenant_id,
            Some(principal.id),
            "system.admin_bootstrapped",
            "system.admin_bootstrapped",
        )
        .await?;
        persist(
            tx.executor(),
            &scope,
            IdempotencyMethod::Post,
            "/api/v1/system/tenants/{tenant_id}/bootstrap-admin",
            idempotency.as_ref(),
            StoredResponse {
                status: 201,
                body: encode(&principal)?,
                ttl: self.idempotency_ttl,
            },
        )
        .await?;
        tx.commit().await?;
        Ok(Some(principal))
    }

    pub async fn bootstrap_environment(
        &self,
        pools: &DbPools,
        request: SystemTenantCreateRequest,
    ) -> Result<(), KernelError> {
        let Some(admin) = request.initial_admin.clone() else {
            return Err(KernelError::InvalidConfiguration(
                "environment bootstrap requires an administrator".to_owned(),
            ));
        };
        let slug = request.slug.clone();
        let system = SystemContext::new(SystemPurpose::Bootstrap);
        let tenant = match lookup_tenant_by_slug(pools, &slug).await? {
            Some(tenant) => tenant,
            None => match self
                .create_tenant(pools, system.clone(), request, None)
                .await
            {
                Ok(_) => {
                    tracing::info!(tenant_slug = slug.as_str(), status = "bootstrapped");
                    return Ok(());
                }
                Err(error) if error.sqlstate().as_deref() == Some("23505") => {
                    lookup_tenant_by_slug(pools, &slug).await?.ok_or(error)?
                }
                Err(error) => return Err(error),
            },
        };
        let result = self
            .ensure_admin(
                pools,
                system,
                tenant.id,
                SystemBootstrapAdminRequest {
                    email: admin.email,
                    display_name: admin.display_name,
                    password: admin.password,
                },
                None,
            )
            .await?;
        tracing::info!(
            tenant_slug = slug.as_str(),
            status = if result.is_some() {
                "bootstrapped"
            } else {
                "already_bootstrapped"
            }
        );
        Ok(())
    }
}

pub async fn get_system_tenant(
    pools: &DbPools,
    tenant_id: TenantId,
) -> Result<Tenant, KernelError> {
    lookup_tenant_by_id(pools, tenant_id)
        .await?
        .map(tenant_dto)
        .ok_or_else(|| reject(ErrorCode::NotFound, "tenant not found"))
}

pub(crate) async fn ensure_tenant_admin_role_and_assign(
    conn: &mut sqlx::PgConnection,
    tenant_id: TenantId,
    principal_id: PrincipalId,
) -> Result<(), KernelError> {
    let existing_role: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT id FROM core.roles WHERE tenant_id=$1 AND scope_kind='tenant' AND organization_id IS NULL AND space_id IS NULL AND name='tenant_admin' ORDER BY id LIMIT 1",
    )
    .bind(tenant_id.as_uuid())
    .fetch_optional(&mut *conn)
    .await?;
    let role_id = match existing_role {
        Some(role_id) => role_id,
        None => {
            let role_id = RoleId::new_v7();
            sqlx::query(
                "INSERT INTO core.roles (id,tenant_id,scope_kind,name,description) VALUES ($1,$2,'tenant','tenant_admin','Built-in tenant administrator role')",
            )
            .bind(role_id.as_uuid())
            .bind(tenant_id.as_uuid())
            .execute(&mut *conn)
            .await?;
            role_id.as_uuid()
        }
    };
    let assigned: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM core.principal_role_assignments WHERE tenant_id=$1 AND principal_id=$2 AND role_id=$3 AND scope_kind='tenant' AND organization_id IS NULL AND space_id IS NULL)",
    )
    .bind(tenant_id.as_uuid())
    .bind(principal_id.as_uuid())
    .bind(role_id)
    .fetch_one(&mut *conn)
    .await?;
    if !assigned {
        sqlx::query(
            "INSERT INTO core.principal_role_assignments (id,tenant_id,principal_id,role_id,scope_kind) VALUES ($1,$2,$3,$4,'tenant')",
        )
        .bind(RoleAssignmentId::new_v7().as_uuid())
        .bind(tenant_id.as_uuid())
        .bind(principal_id.as_uuid())
        .bind(role_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
