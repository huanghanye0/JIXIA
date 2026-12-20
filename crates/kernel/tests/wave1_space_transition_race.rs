mod support;

use jixia_contracts::{
    ErrorCode, InitialAdmin, LoginRequest, OrganizationCreateRequest, Slug, SpaceCreateRequest,
    SpaceStatus, StateTransitionRequest, SystemTenantCreateRequest, Visibility,
};
use jixia_kernel::{
    identity_service, run_migrations, space_service, AuthService, AuthenticatedSession, DbPools,
    KernelError,
};
use jixia_kernel_boundary::{SystemContext, SystemPurpose};
use secrecy::SecretString;
use sqlx::postgres::PgPoolOptions;
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};

const SYSTEM_TOKEN: &str = "jixia_sys_test_token_0123456789abcdef";
const PEPPER: &str = "jixia_pepper_test_secret_0123456789abcdef0123456789";
const PASSWORD: &str = "Space-Race-P@ssword";

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

fn unique(prefix: &str) -> String {
    format!("{prefix}-{}", uuid::Uuid::now_v7().simple())
}

#[test]
fn space_terminal_transition_race_does_not_return_not_found() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(run_race(&env.migrator_url, &env.app_url));
    if let Err(error) = outcome {
        panic!("space transition race regression failed: {error}");
    }
}

async fn run_race(migrator_url: &str, app_url: &str) -> TestResult {
    run_migrations(migrator_url).await?;
    let pools = Arc::new(DbPools::connect(app_url, app_url).await?);
    let auth = AuthService::new(
        SecretString::from(SYSTEM_TOKEN),
        SecretString::from(PEPPER),
        3600,
        3600,
    )?;
    let tenant_slug = Slug::parse(&unique("t"))?;
    let admin_email = format!("admin-{}@example.com", unique("user"));
    let created = auth
        .create_tenant(
            &pools,
            SystemContext::new(SystemPurpose::TenantProvisioning),
            SystemTenantCreateRequest {
                slug: tenant_slug.clone(),
                name: "Space Race Tenant".to_owned(),
                initial_admin: Some(InitialAdmin {
                    email: admin_email.clone(),
                    display_name: "Space Race Admin".to_owned(),
                    password: PASSWORD.to_owned(),
                }),
            },
            None,
        )
        .await?;
    let tenant_id = created.tenant.id;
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
    let session: AuthenticatedSession = auth.authenticate(&pools, &login.access_token).await?;
    let organization = identity_service::create_organization(
        &pools,
        &auth,
        &session,
        OrganizationCreateRequest {
            slug: Slug::parse(&unique("org"))?,
            name: "Space Race Org".to_owned(),
        },
        None,
    )
    .await?;
    let space = space_service::create_space(
        &pools,
        &auth,
        &session,
        SpaceCreateRequest {
            organization_id: organization.id,
            slug: Slug::parse(&unique("space"))?,
            name: "Space Race Space".to_owned(),
            visibility: Visibility::Organization,
        },
        None,
    )
    .await?;
    let space_id = space.id;

    let lock_pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(migrator_url)
        .await?;
    let mut lock_tx = lock_pool.begin().await?;
    sqlx::query("LOCK TABLE core.space_configurations IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *lock_tx)
        .await?;

    let transition_pools = Arc::clone(&pools);
    let transition_auth = auth.clone();
    let transition_session = session.clone();
    let transition_task = sqlx::__rt::spawn(async move {
        space_service::transition_space(
            &transition_pools,
            &transition_auth,
            &transition_session,
            space_id,
            StateTransitionRequest {
                to_status: "deleted".to_owned(),
            },
            None,
        )
        .await
    });

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let waiting_on_config: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_locks \
             WHERE relation = 'core.space_configurations'::regclass AND NOT granted",
        )
        .fetch_one(&mut *lock_tx)
        .await?;
        if waiting_on_config > 0 {
            break;
        }
        if Instant::now() >= deadline {
            return Err("timed out waiting for space transition to block on config lock".into());
        }
        sqlx::__rt::sleep(Duration::from_millis(10)).await;
    }

    let updater_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(migrator_url)
        .await?;
    let update_pool = updater_pool.clone();
    let update_task = sqlx::__rt::spawn(async move {
        let result = sqlx::query(
            "UPDATE core.spaces \
             SET status='deleted', deleted_at=now(), updated_at=now(), version=version+1 \
             WHERE tenant_id=$1 AND id=$2 AND status <> 'deleted'",
        )
        .bind(tenant_id.as_uuid())
        .bind(space_id.as_uuid())
        .execute(&update_pool)
        .await?;
        Ok::<u64, sqlx::Error>(result.rows_affected())
    });

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let waiting_update: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE wait_event_type = 'Lock' AND query LIKE 'UPDATE core.spaces SET status=%'",
        )
        .fetch_one(&mut *lock_tx)
        .await?;
        let current_status: String =
            sqlx::query_scalar("SELECT status FROM core.spaces WHERE tenant_id=$1 AND id=$2")
                .bind(tenant_id.as_uuid())
                .bind(space_id.as_uuid())
                .fetch_one(&mut *lock_tx)
                .await?;
        if waiting_update > 0 || current_status == "deleted" {
            break;
        }
        if Instant::now() >= deadline {
            return Err("timed out waiting for competing space update".into());
        }
        sqlx::__rt::sleep(Duration::from_millis(10)).await;
    }

    lock_tx.rollback().await?;
    let transition_outcome = transition_task.await;
    let updated_rows = update_task.await?;
    match transition_outcome {
        Ok(updated) => {
            assert_eq!(updated.status, SpaceStatus::Deleted);
            assert_eq!(updated_rows, 0);
        }
        Err(KernelError::Request {
            code: ErrorCode::InvalidStateTransition,
            ..
        }) => {}
        Err(KernelError::Request { code, detail }) => {
            return Err(
                format!("terminal space transition race returned {code:?}: {detail}").into(),
            )
        }
        Err(error) => return Err(format!("unexpected space transition error: {error}").into()),
    }

    pools.close().await;
    updater_pool.close().await;
    lock_pool.close().await;
    Ok(())
}
