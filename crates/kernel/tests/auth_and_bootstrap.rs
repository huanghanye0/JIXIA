mod support;

use jixia_contracts::{
    AuthSessionResponse, ErrorCode, InitialAdmin, LoginRequest, PrincipalStatus, RegisterRequest,
    SystemBootstrapAdminRequest, SystemTenantCreateRequest, TenantId, TenantStatus,
};
use jixia_domain_identity::{IdempotencyKey, SessionToken, TenantLookupRecord};
use jixia_kernel::auth::AuthenticatedSession;
use jixia_kernel::idempotency::{request_digest, IdempotencyRequest};
use jixia_kernel::{lookup_tenant_by_slug, run_migrations, AuthService, DbPools, KernelError};
use jixia_kernel_boundary::{SystemContext, SystemPurpose};
use secrecy::SecretString;
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Row};
use std::error::Error;
use std::sync::Arc;

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

const SYSTEM_TOKEN: &str = "jixia_sys_test_token_0123456789abcdef";
const PEPPER: &str = "jixia_pepper_test_secret_0123456789abcdef0123456789";
const PASSWORD: &str = "wave0-p@ssword";

fn unique(prefix: &str) -> String {
    let uuid = uuid::Uuid::now_v7().simple().to_string();
    format!("{prefix}-{}", &uuid[..20])
}

fn slug() -> jixia_contracts::Slug {
    jixia_contracts::Slug::parse(&unique("pr2")).expect("generated slug")
}

fn email(prefix: &str) -> String {
    format!("{prefix}-{}@example.com", unique("user"))
}

async fn service() -> Result<AuthService, KernelError> {
    AuthService::new(
        SecretString::from(SYSTEM_TOKEN),
        SecretString::from(PEPPER),
        3600,
        3600,
    )
}

async fn admin_pool(migrator_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(2)
        .connect(migrator_url)
        .await
}

fn idempotency(key: &str, request: &impl serde::Serialize) -> IdempotencyRequest {
    let bytes = serde_json::to_vec(request).expect("request serialization");
    IdempotencyRequest {
        key: IdempotencyKey::parse(key).expect("key"),
        digest: request_digest(&bytes),
    }
}

fn request(slug: jixia_contracts::Slug, admin: Option<(&str, &str)>) -> SystemTenantCreateRequest {
    SystemTenantCreateRequest {
        slug,
        name: "Wave Zero Tenant".to_owned(),
        initial_admin: admin.map(|(email, display_name)| InitialAdmin {
            email: email.to_owned(),
            display_name: display_name.to_owned(),
            password: PASSWORD.to_owned(),
        }),
    }
}

#[test]
fn login_logout_session_and_uniform_authentication_failures() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(login_logout_and_failures(&env.migrator_url, &env.app_url));
    if let Err(error) = outcome {
        panic!("auth integration failed: {error}");
    }
}

async fn login_logout_and_failures(migrator_url: &str, app_url: &str) -> TestResult {
    run_migrations(migrator_url).await?;
    let pools = Arc::new(DbPools::connect(app_url, app_url).await?);
    let auth = service().await?;
    let system = SystemContext::new(SystemPurpose::TenantProvisioning);
    let admin_email = email("admin");
    let tenant_slug = slug();
    let created = auth
        .create_tenant(
            &pools,
            system.clone(),
            request(tenant_slug.clone(), Some((&admin_email, "Tenant Admin"))),
            None,
        )
        .await?;
    let tenant_id = created.tenant.id;
    let principal_id = created.initial_admin_principal.as_ref().expect("admin").id;

    let login = auth
        .login(
            &pools,
            LoginRequest {
                tenant_slug: tenant_slug.clone(),
                email: format!("  {}  ", admin_email.to_uppercase()),
                password: PASSWORD.to_owned(),
            },
        )
        .await?;
    assert_eq!(login.principal.id, principal_id);
    assert_eq!(login.token_type, jixia_contracts::TokenType::Bearer);
    assert!(login.personal_organization.is_none());
    let token = SessionToken::parse(&login.access_token)?;
    assert_eq!(token.tenant_id(), tenant_id);
    assert_eq!(login.access_token.len(), 80);
    assert!(!format!("{login:?}").contains(&login.access_token));
    let authenticated = auth.authenticate(&pools, &login.access_token).await?;
    assert_eq!(authenticated.principal, login.principal);
    assert_eq!(authenticated.context.tenant_id(), tenant_id);
    assert_eq!(authenticated.context.actor_principal_id(), principal_id);

    let pool = admin_pool(migrator_url).await?;
    let stored: Vec<u8> = sqlx::query_scalar(
        "SELECT token_hash FROM runtime.auth_sessions WHERE tenant_id=$1 AND principal_id=$2",
    )
    .bind(tenant_id.as_uuid())
    .bind(principal_id.as_uuid())
    .fetch_one(&pool)
    .await?;
    assert_eq!(stored.len(), 32);
    assert_ne!(stored, login.access_token.as_bytes());
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs WHERE tenant_id=$1 AND action='auth.login' AND decision='allow'",
    )
    .bind(tenant_id.as_uuid())
    .fetch_one(&pool)
    .await?;
    assert_eq!(audit_count, 1);

    auth.logout(&pools, authenticated.clone(), None).await?;
    match auth.authenticate(&pools, &login.access_token).await {
        Err(KernelError::Request {
            code: ErrorCode::Unauthenticated,
            detail: "invalid credentials",
        }) => {}
        other => return Err(format!("revoked session must be rejected, found {other:?}").into()),
    }
    let revoked_status: String =
        sqlx::query_scalar("SELECT status FROM runtime.auth_sessions WHERE tenant_id=$1 AND id=$2")
            .bind(tenant_id.as_uuid())
            .bind(authenticated.session_id.as_uuid())
            .fetch_one(&pool)
            .await?;
    assert_eq!(revoked_status, "revoked");

    for _ in 0..2 {
        auth.logout(
            &pools,
            authenticated.clone(),
            Some(IdempotencyRequest {
                key: IdempotencyKey::parse("logout-idempotency-key")?,
                digest: request_digest(&[]),
            }),
        )
        .await?;
    }

    let disallowed = auth
        .register(
            &pools,
            RegisterRequest {
                tenant_slug: tenant_slug.clone(),
                email: email("blocked"),
                password: PASSWORD.to_owned(),
                display_name: "Blocked".to_owned(),
            },
            None,
        )
        .await
        .expect_err("registration must be forbidden");
    assert!(matches!(
        disallowed,
        KernelError::Request {
            code: ErrorCode::Forbidden,
            detail: "self registration is not allowed"
        }
    ));

    sqlx::query("UPDATE core.tenants SET allow_self_registration=true WHERE id=$1")
        .bind(tenant_id.as_uuid())
        .execute(&pool)
        .await?;
    let suspended_email = email("suspended");
    let revoked_email = email("revoked");
    let suspended = auth
        .register(
            &pools,
            RegisterRequest {
                tenant_slug: tenant_slug.clone(),
                email: suspended_email.clone(),
                password: PASSWORD.to_owned(),
                display_name: "Suspended".to_owned(),
            },
            None,
        )
        .await?;
    let revoked = auth
        .register(
            &pools,
            RegisterRequest {
                tenant_slug: tenant_slug.clone(),
                email: revoked_email.clone(),
                password: PASSWORD.to_owned(),
                display_name: "Revoked".to_owned(),
            },
            None,
        )
        .await?;
    assert!(suspended.personal_organization.is_some());
    assert!(revoked.personal_organization.is_some());
    sqlx::query("UPDATE core.principals SET status='suspended' WHERE id=$1")
        .bind(suspended.principal.id.as_uuid())
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE core.principals SET status='revoked' WHERE id=$1")
        .bind(revoked.principal.id.as_uuid())
        .execute(&pool)
        .await?;

    let attempts = [
        (slug(), admin_email.clone(), PASSWORD.to_owned()),
        (
            tenant_slug.clone(),
            admin_email.clone(),
            "wrong-password".to_owned(),
        ),
        (tenant_slug.clone(), email("unknown"), PASSWORD.to_owned()),
        (tenant_slug.clone(), suspended_email, PASSWORD.to_owned()),
        (tenant_slug.clone(), revoked_email, PASSWORD.to_owned()),
    ];
    for (attempt_slug, attempt_email, attempt_password) in attempts {
        let error = auth
            .login(
                &pools,
                LoginRequest {
                    tenant_slug: attempt_slug,
                    email: attempt_email,
                    password: attempt_password,
                },
            )
            .await
            .expect_err("invalid login must be rejected");
        assert!(
            matches!(
                error,
                KernelError::Request {
                    code: ErrorCode::Unauthenticated,
                    detail: "invalid credentials"
                }
            ),
            "unexpected login error: {error:?}"
        );
    }
    let denied: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs WHERE tenant_id=$1 AND action='auth.login' AND decision='deny' AND reason_code='auth.invalid_credentials'",
    )
    .bind(tenant_id.as_uuid())
    .fetch_one(&pool)
    .await?;
    assert_eq!(denied, 4);

    sqlx::query("UPDATE core.principals SET status='active' WHERE id=$1")
        .bind(principal_id.as_uuid())
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE core.tenants SET status='suspended' WHERE id=$1")
        .bind(tenant_id.as_uuid())
        .execute(&pool)
        .await?;
    let tenant_suspended = auth
        .login(
            &pools,
            LoginRequest {
                tenant_slug,
                email: admin_email,
                password: PASSWORD.to_owned(),
            },
        )
        .await
        .expect_err("suspended tenant must not login");
    assert!(matches!(
        tenant_suspended,
        KernelError::Request {
            code: ErrorCode::Unauthenticated,
            detail: "invalid credentials"
        }
    ));

    let active_session = auth.authenticate(&pools, &login.access_token).await;
    assert!(active_session.is_err());

    pool.close().await;
    pools.close().await;
    Ok(())
}

#[test]
fn registration_is_atomic_idempotent_and_never_persists_tokens() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(registration_flow(&env.migrator_url, &env.app_url));
    if let Err(error) = outcome {
        panic!("registration integration failed: {error}");
    }
}

async fn registration_flow(migrator_url: &str, app_url: &str) -> TestResult {
    run_migrations(migrator_url).await?;
    let pools = Arc::new(DbPools::connect(app_url, app_url).await?);
    let auth = service().await?;
    let system = SystemContext::new(SystemPurpose::TenantProvisioning);
    let tenant_slug = slug();
    let created = auth
        .create_tenant(&pools, system, request(tenant_slug.clone(), None), None)
        .await?;
    let tenant_id = created.tenant.id;
    assert!(created.personal_organization.is_none());
    assert!(created.initial_admin_principal.is_none());
    let serialized = serde_json::to_value(&created)?;
    assert!(serialized
        .get("personal_organization")
        .is_some_and(|v| v.is_null()));
    assert!(serialized
        .get("initial_admin_principal")
        .is_some_and(|v| v.is_null()));

    let unknown = auth
        .register(
            &pools,
            RegisterRequest {
                tenant_slug: slug(),
                email: email("missing-tenant"),
                password: PASSWORD.to_owned(),
                display_name: "Unknown".to_owned(),
            },
            None,
        )
        .await
        .expect_err("unknown tenant registration must be forbidden");
    assert!(matches!(
        unknown,
        KernelError::Request {
            code: ErrorCode::Forbidden,
            detail: "self registration is not allowed"
        }
    ));

    let pool = admin_pool(migrator_url).await?;
    sqlx::query("UPDATE core.tenants SET allow_self_registration=true WHERE id=$1")
        .bind(tenant_id.as_uuid())
        .execute(&pool)
        .await?;
    let member_email = email("member");
    let body = RegisterRequest {
        tenant_slug: tenant_slug.clone(),
        email: format!(" {} ", member_email.to_uppercase()),
        password: PASSWORD.to_owned(),
        display_name: "Member User".to_owned(),
    };
    let first = auth
        .register(&pools, body.clone(), Some(idempotency("register-1", &body)))
        .await?;
    let organization = first
        .personal_organization
        .as_ref()
        .expect("personal organization");
    assert_eq!(organization.owner_principal_id, Some(first.principal.id));
    assert_eq!(organization.name, "Member User's personal organization");
    assert_eq!(
        first.principal.email.as_deref(),
        Some(member_email.as_str())
    );

    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM core.principals WHERE tenant_id=$1), (SELECT count(*) FROM core.organizations WHERE tenant_id=$1), (SELECT count(*) FROM core.organization_memberships WHERE tenant_id=$1), (SELECT count(*) FROM core.principal_credentials WHERE tenant_id=$1)",
    )
    .bind(tenant_id.as_uuid())
    .fetch_one(&pool)
    .await?;
    assert_eq!(counts, (1, 1, 1, 1));
    let audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.audit_logs WHERE tenant_id=$1 AND action='auth.registered' AND reason_code='auth.register_allowed' AND decision='allow'",
    )
    .bind(tenant_id.as_uuid())
    .fetch_one(&pool)
    .await?;
    assert_eq!(audit, 1);
    let sessions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM runtime.auth_sessions WHERE tenant_id=$1")
            .bind(tenant_id.as_uuid())
            .fetch_one(&pool)
            .await?;
    assert_eq!(sessions, 1);

    let replay = auth
        .register(&pools, body.clone(), Some(idempotency("register-1", &body)))
        .await?;
    assert_eq!(replay.principal.id, first.principal.id);
    assert_eq!(
        replay.personal_organization.as_ref().map(|o| o.id),
        Some(organization.id)
    );
    assert_ne!(replay.access_token, first.access_token);
    let sessions_after_replay: i64 =
        sqlx::query_scalar("SELECT count(*) FROM runtime.auth_sessions WHERE tenant_id=$1")
            .bind(tenant_id.as_uuid())
            .fetch_one(&pool)
            .await?;
    assert_eq!(sessions_after_replay, 2);

    let mut changed = body.clone();
    changed.display_name = "Different Payload".to_owned();
    let changed_idempotency = idempotency("register-1", &changed);
    let conflict = auth
        .register(&pools, changed, Some(changed_idempotency))
        .await
        .expect_err("different payload must conflict");
    assert!(matches!(
        conflict,
        KernelError::Request {
            code: ErrorCode::IdempotencyKeyConflict,
            detail: "idempotency key was used with a different request"
        }
    ));

    let duplicate = auth
        .register(&pools, body.clone(), Some(idempotency("register-2", &body)))
        .await
        .expect_err("duplicate principal must conflict");
    assert_eq!(duplicate.sqlstate().as_deref(), Some("23505"));

    let mut tx = pool.begin().await?;
    let rows = sqlx::query(
        "SELECT scope_key, route_template, idempotency_key, status_code, response_body::text AS body FROM runtime.idempotency_keys WHERE tenant_id=$1 ORDER BY idempotency_key",
    )
    .bind(tenant_id.as_uuid())
    .fetch_all(&mut *tx)
    .await?;
    assert_eq!(rows.len(), 1);
    let body_text: String = rows[0].try_get("body")?;
    let scope_key: String = rows[0].try_get("scope_key")?;
    let status_code: i16 = rows[0].try_get("status_code")?;
    assert_eq!(scope_key, tenant_id.to_external());
    assert_eq!(status_code, 201);
    assert!(!body_text.contains(&first.access_token));
    assert!(!body_text.contains(&replay.access_token));
    assert!(!body_text.contains(PASSWORD));
    assert!(!body_text.contains("access_token"));
    let parsed_body: serde_json::Value = serde_json::from_str(&body_text)?;
    assert_eq!(
        parsed_body.get("principal_id"),
        Some(&serde_json::Value::String(first.principal.id.to_external()))
    );
    assert_eq!(
        parsed_body.get("personal_organization_id"),
        Some(&serde_json::Value::String(organization.id.to_external()))
    );
    tx.commit().await?;

    let login = auth
        .login(
            &pools,
            LoginRequest {
                tenant_slug,
                email: member_email,
                password: PASSWORD.to_owned(),
            },
        )
        .await?;
    assert_eq!(login.principal.id, first.principal.id);
    assert_eq!(login.principal.status, PrincipalStatus::Active);

    pool.close().await;
    pools.close().await;
    Ok(())
}

#[test]
fn bootstrap_admin_persists_and_replays_idempotently() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(bootstrap_admin_flow(&env.migrator_url, &env.app_url));
    if let Err(error) = outcome {
        panic!("bootstrap admin integration failed: {error}");
    }
}

async fn bootstrap_admin_flow(migrator_url: &str, app_url: &str) -> TestResult {
    run_migrations(migrator_url).await?;
    let pools = Arc::new(DbPools::connect(app_url, app_url).await?);
    let auth = service().await?;
    let system = SystemContext::new(SystemPurpose::TenantProvisioning);
    let slug_created = slug();
    let created = auth
        .create_tenant(
            &pools,
            system.clone(),
            request(slug_created.clone(), None),
            None,
        )
        .await?;
    let tenant_id = created.tenant.id;
    let admin_email = email("bootstrap-admin");
    let body = SystemBootstrapAdminRequest {
        email: admin_email.clone(),
        display_name: "Bootstrap Admin".to_owned(),
        password: PASSWORD.to_owned(),
    };
    let first_key = idempotency("bootstrap-admin-key", &body);
    let principal = auth
        .bootstrap_admin(
            &pools,
            system.clone(),
            tenant_id,
            body.clone(),
            Some(first_key),
        )
        .await?;
    assert_eq!(principal.email.as_deref(), Some(admin_email.as_str()));
    let replay = auth
        .bootstrap_admin(
            &pools,
            system.clone(),
            tenant_id,
            body.clone(),
            Some(idempotency("bootstrap-admin-key", &body)),
        )
        .await?;
    assert_eq!(replay.id, principal.id);

    let extra = auth
        .bootstrap_admin(&pools, system.clone(), tenant_id, body.clone(), None)
        .await
        .expect_err("existing admin must conflict");
    assert!(matches!(
        extra,
        KernelError::Request {
            code: ErrorCode::Conflict,
            detail: "tenant already has an administrator"
        }
    ));

    let pool = admin_pool(migrator_url).await?;
    let humans: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.principals WHERE tenant_id=$1 AND kind='human'",
    )
    .bind(tenant_id.as_uuid())
    .fetch_one(&pool)
    .await?;
    assert_eq!(humans, 1);
    let owned_orgs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.organizations WHERE tenant_id=$1 AND organization_kind='personal'",
    )
    .bind(tenant_id.as_uuid())
    .fetch_one(&pool)
    .await?;
    assert_eq!(owned_orgs, 1);

    let missing_id = TenantId::new_v7();
    let missing = auth
        .bootstrap_admin(&pools, system, missing_id, body, None)
        .await
        .expect_err("missing tenant must be not found");
    assert!(matches!(
        missing,
        KernelError::Request {
            code: ErrorCode::NotFound,
            detail: "tenant not found"
        }
    ));
    let tenant = lookup_tenant_by_slug(&pools, &slug_created)
        .await?
        .expect("tenant");
    assert_eq!(tenant.status, TenantStatus::Active);

    pool.close().await;
    pools.close().await;
    Ok(())
}

#[test]
fn environment_bootstrap_is_idempotent() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(environment_bootstrap_flow(&env.migrator_url, &env.app_url));
    if let Err(error) = outcome {
        panic!("environment bootstrap integration failed: {error:?}");
    }
}

async fn environment_bootstrap_flow(migrator_url: &str, app_url: &str) -> TestResult {
    run_migrations(migrator_url).await?;
    let pools = Arc::new(DbPools::connect(app_url, app_url).await?);
    let auth = service().await?;
    let tenant_slug = slug();
    let admin_email = email("env-admin");
    let request_value = request(
        tenant_slug.clone(),
        Some((&admin_email, "Environment Admin")),
    );
    auth.bootstrap_environment(&pools, request_value.clone())
        .await?;
    auth.bootstrap_environment(&pools, request_value.clone())
        .await?;
    let tenant: TenantLookupRecord = lookup_tenant_by_slug(&pools, &tenant_slug)
        .await?
        .expect("bootstrapped tenant");
    let pool = admin_pool(migrator_url).await?;
    let humans: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.principals WHERE tenant_id=$1 AND kind='human'",
    )
    .bind(tenant.id.as_uuid())
    .fetch_one(&pool)
    .await?;
    assert_eq!(humans, 1);
    let orgs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.organizations WHERE tenant_id=$1 AND organization_kind='personal'",
    )
    .bind(tenant.id.as_uuid())
    .fetch_one(&pool)
    .await?;
    assert_eq!(orgs, 1);
    let memberships: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.organization_memberships WHERE tenant_id=$1 AND member_role='owner'",
    )
    .bind(tenant.id.as_uuid())
    .fetch_one(&pool)
    .await?;
    assert_eq!(memberships, 1);
    let credentials: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM core.principal_credentials WHERE tenant_id=$1 AND credential_kind='password'",
    )
    .bind(tenant.id.as_uuid())
    .fetch_one(&pool)
    .await?;
    assert_eq!(credentials, 1);
    let login = auth
        .login(
            &pools,
            LoginRequest {
                tenant_slug,
                email: admin_email,
                password: PASSWORD.to_owned(),
            },
        )
        .await?;
    assert_eq!(login.principal.display_name, "Environment Admin");
    let AuthSessionResponse { access_token, .. } = login;
    assert!(auth.authenticate(&pools, &access_token).await.is_ok());
    let authenticated: AuthenticatedSession = auth.authenticate(&pools, &access_token).await?;
    assert_eq!(authenticated.context.tenant_id(), tenant.id);

    pool.close().await;
    pools.close().await;
    Ok(())
}
