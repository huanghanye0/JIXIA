mod support;

use jixia_contracts::{
    AnyEntityId, EntityType, ErrorCode, EventEnvelope, EventId, EventOperation, EventPayload,
    OrganizationId, PrincipalId, PrincipalKind, ResourceId, SpaceId, TenantId, UuidString,
};
use jixia_domain_events::{BackoffPolicy, OUTBOX_DISPATCHED_RETENTION_DAYS};
use jixia_kernel::outbox::{
    enqueue_derived_event, record_allowed_write_attributed, try_claim_consumer_receipt,
    AllowedWrite, DeliveryError, DeliveryReceipt, EventTransport, OutboxDispatcher,
    EVENT_SPACE_CREATED,
};
use jixia_kernel::{insert_space, run_migrations, DbPools, KernelError, NewSpace, PgTenantTx};
use jixia_kernel_boundary::TenantContext;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Connection, PgConnection, PgPool, Row};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::future::Future;
use std::pin::Pin;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

type TestResult = Result<(), Box<dyn Error>>;

static OUTBOX_TEST_LOCK: Mutex<()> = Mutex::new(());

fn serial_guard() -> MutexGuard<'static, ()> {
    OUTBOX_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Default)]
struct TransportState {
    delivered: Mutex<Vec<EventEnvelope>>,
    retryable_events: Mutex<BTreeSet<EventId>>,
    permanent_events: Mutex<BTreeSet<EventId>>,
}

#[derive(Clone, Default)]
struct TestTransport {
    state: Arc<TransportState>,
}

impl TestTransport {
    fn new() -> Self {
        Self::default()
    }

    fn fail_retryable(&self, event_id: EventId) {
        let mut events = self
            .state
            .retryable_events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        events.insert(event_id);
    }

    fn fail_permanent(&self, event_id: EventId) {
        let mut events = self
            .state
            .permanent_events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        events.insert(event_id);
    }

    fn delivered_ids(&self) -> Vec<EventId> {
        let delivered = self
            .state
            .delivered
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        delivered.iter().map(|envelope| envelope.event_id).collect()
    }

    fn delivered_counts(&self) -> BTreeMap<EventId, usize> {
        let delivered = self
            .state
            .delivered
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut counts = BTreeMap::new();
        for envelope in delivered.iter() {
            *counts.entry(envelope.event_id).or_insert(0) += 1;
        }
        counts
    }
}

impl EventTransport for TestTransport {
    fn deliver<'a>(
        &'a self,
        envelope: &'a EventEnvelope,
    ) -> Pin<Box<dyn Future<Output = Result<DeliveryReceipt, DeliveryError>> + Send + 'a>> {
        let event_id = envelope.event_id;
        let state = Arc::clone(&self.state);
        Box::pin(async move {
            let permanent = state
                .permanent_events
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .contains(&event_id);
            if permanent {
                return Err(DeliveryError::Permanent {
                    reason: "test_permanent",
                });
            }
            let retryable = state
                .retryable_events
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .contains(&event_id);
            if retryable {
                return Err(DeliveryError::Retryable {
                    reason: "test_retryable",
                });
            }
            state
                .delivered
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(envelope.clone());
            Ok(DeliveryReceipt { accepted: true })
        })
    }
}

#[derive(Clone, Copy)]
struct TenantSeed {
    tenant_id: TenantId,
    actor_id: PrincipalId,
    organization_id: OrganizationId,
}

struct SeedEvent<'a> {
    tenant_id: TenantId,
    actor_id: Option<PrincipalId>,
    event_type: &'a str,
    event_version: i32,
    status: &'a str,
    attempts: i32,
    available_offset_secs: f64,
    dispatched_offset_secs: Option<f64>,
    hop_count: i16,
    correlation_id: UuidString,
    causation_id: Option<UuidString>,
    payload: serde_json::Value,
}

impl<'a> SeedEvent<'a> {
    fn valid(
        tenant_id: TenantId,
        actor_id: Option<PrincipalId>,
        event_type: &'a str,
    ) -> Result<Self, Box<dyn Error>> {
        let resource_id = ResourceId::new_v7();
        let payload = serde_json::to_value(EventPayload {
            entity_type: EntityType::Resource,
            entity_id: AnyEntityId::parse(&resource_id.to_external())?,
            operation: EventOperation::Created,
        })?;
        Ok(Self {
            tenant_id,
            actor_id,
            event_type,
            event_version: 1,
            status: "pending",
            attempts: 0,
            available_offset_secs: -60.0,
            dispatched_offset_secs: None,
            hop_count: 0,
            correlation_id: UuidString::new_v7(),
            causation_id: None,
            payload,
        })
    }
}

struct EventState {
    status: String,
    attempts: i32,
    dispatched_at_set: bool,
    correlation_id: String,
    causation_id: Option<String>,
    hop_count: i16,
    event_version: i32,
}

async fn connect_superuser(url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new().max_connections(8).connect(url).await
}

async fn connect_app(url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new().max_connections(4).connect(url).await
}

async fn seed_tenant(superuser: &PgPool) -> Result<TenantSeed, sqlx::Error> {
    let tenant_id = TenantId::new_v7();
    let actor_id = PrincipalId::new_v7(PrincipalKind::Human);
    let organization_id = OrganizationId::new_v7();
    let suffix = tenant_id.as_uuid().to_string();
    let mut tx = superuser.begin().await?;
    sqlx::query("INSERT INTO core.tenants (id, slug, name) VALUES ($1, $2, $3)")
        .bind(tenant_id.as_uuid())
        .bind(format!("w3outbox-{suffix}"))
        .bind(format!("Wave3 Outbox {suffix}"))
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO core.principals (id, tenant_id, kind, email, display_name) \
         VALUES ($1, $2, 'human', $3, 'Outbox Actor')",
    )
    .bind(actor_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(format!("outbox-{suffix}@example.test"))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.organizations \
         (id, tenant_id, organization_kind, owner_principal_id, slug, name) \
         VALUES ($1, $2, 'personal', $3, $4, 'Outbox Personal')",
    )
    .bind(organization_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(actor_id.as_uuid())
    .bind(format!("outbox-personal-{suffix}"))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(TenantSeed {
        tenant_id,
        actor_id,
        organization_id,
    })
}

async fn insert_event(superuser: &PgPool, spec: SeedEvent<'_>) -> Result<EventId, Box<dyn Error>> {
    let event_id = EventId::new_v7();
    sqlx::query(
        "INSERT INTO core.outbox_events \
         (id, tenant_id, event_type, event_version, correlation_id, causation_id, hop_count, \
          actor_principal_id, payload, status, attempts, available_at, dispatched_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, \
                 now() + ($12::double precision * interval '1 second'), \
                 CASE WHEN $13::double precision IS NULL THEN NULL \
                      ELSE now() + ($13::double precision * interval '1 second') END)",
    )
    .bind(event_id.as_uuid())
    .bind(spec.tenant_id.as_uuid())
    .bind(spec.event_type)
    .bind(spec.event_version)
    .bind(spec.correlation_id.as_uuid())
    .bind(spec.causation_id.map(|value| value.as_uuid()))
    .bind(spec.hop_count)
    .bind(spec.actor_id.map(|value| value.as_uuid()))
    .bind(spec.payload)
    .bind(spec.status)
    .bind(spec.attempts)
    .bind(spec.available_offset_secs)
    .bind(spec.dispatched_offset_secs)
    .execute(superuser)
    .await?;
    Ok(event_id)
}

async fn event_state(
    superuser: &PgPool,
    tenant_id: TenantId,
    event_id: EventId,
) -> Result<EventState, Box<dyn Error>> {
    let row = sqlx::query(
        "SELECT status, attempts, dispatched_at IS NOT NULL AS dispatched_set, \
                correlation_id::text AS correlation_text, causation_id::text AS causation_text, \
                hop_count, event_version \
         FROM core.outbox_events \
         WHERE tenant_id = $1::core.jixia_uuidv7 AND id = $2::core.jixia_uuidv7",
    )
    .bind(tenant_id.as_uuid())
    .bind(event_id.as_uuid())
    .fetch_one(superuser)
    .await?;
    Ok(EventState {
        status: row.try_get("status")?,
        attempts: row.try_get("attempts")?,
        dispatched_at_set: row.try_get("dispatched_set")?,
        correlation_id: row.try_get("correlation_text")?,
        causation_id: row.try_get("causation_text")?,
        hop_count: row.try_get("hop_count")?,
        event_version: row.try_get("event_version")?,
    })
}

async fn available_delay_ms(
    superuser: &PgPool,
    tenant_id: TenantId,
    event_id: EventId,
) -> Result<f64, Box<dyn Error>> {
    let delay: f64 = sqlx::query_scalar(
        "SELECT (extract(epoch FROM (available_at - now())) * 1000)::double precision \
         FROM core.outbox_events \
         WHERE tenant_id = $1::core.jixia_uuidv7 AND id = $2::core.jixia_uuidv7",
    )
    .bind(tenant_id.as_uuid())
    .bind(event_id.as_uuid())
    .fetch_one(superuser)
    .await?;
    Ok(delay)
}

async fn cleanup_events(superuser: &PgPool, tenant_id: TenantId) -> TestResult {
    sqlx::query("DELETE FROM runtime.outbox_consumer_receipts WHERE tenant_id = $1")
        .bind(tenant_id.as_uuid())
        .execute(superuser)
        .await?;
    sqlx::query("DELETE FROM core.outbox_events WHERE tenant_id = $1")
        .bind(tenant_id.as_uuid())
        .execute(superuser)
        .await?;
    Ok(())
}

fn make_dispatcher(
    pools: Arc<DbPools>,
    transport: Arc<dyn EventTransport>,
    policy: BackoffPolicy,
    batch_size: u32,
) -> Result<OutboxDispatcher, KernelError> {
    make_dispatcher_with_timing(
        pools,
        transport,
        policy,
        batch_size,
        Duration::from_millis(100),
        Duration::from_secs(3600),
    )
}

fn make_dispatcher_with_timing(
    pools: Arc<DbPools>,
    transport: Arc<dyn EventTransport>,
    policy: BackoffPolicy,
    batch_size: u32,
    idle_wait: Duration,
    retention_interval: Duration,
) -> Result<OutboxDispatcher, KernelError> {
    OutboxDispatcher::new(
        pools,
        transport,
        policy,
        batch_size,
        idle_wait,
        retention_interval,
    )
}

async fn shutdown_future(stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::SeqCst) {
        sqlx::__rt::sleep(Duration::from_millis(5)).await;
    }
}

struct SlowTransport {
    delivered: Arc<AtomicUsize>,
    delay: Duration,
}

impl EventTransport for SlowTransport {
    fn deliver<'a>(
        &'a self,
        _envelope: &'a EventEnvelope,
    ) -> Pin<Box<dyn Future<Output = Result<DeliveryReceipt, DeliveryError>> + Send + 'a>> {
        let delivered = Arc::clone(&self.delivered);
        let delay = self.delay;
        Box::pin(async move {
            sqlx::__rt::sleep(delay).await;
            delivered.fetch_add(1, Ordering::SeqCst);
            Ok(DeliveryReceipt { accepted: true })
        })
    }
}

fn replace_url_credentials(url: &str, username: &str, password: &str) -> String {
    let scheme_end = match url.find("://") {
        Some(index) => index + 3,
        None => return url.to_owned(),
    };
    let rest = &url[scheme_end..];
    let host_start = match rest.find('@') {
        Some(index) => index + 1,
        None => 0,
    };
    format!(
        "{}{}:{}@{}",
        &url[..scheme_end],
        username,
        password,
        &rest[host_start..]
    )
}

fn container_log_deadlock_markers() -> Option<usize> {
    let output = Command::new("docker")
        .args(["logs", "postgres"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Some(text.matches("40P01").count())
}

#[test]
fn wave3_outbox_migration_role_functions_and_consumer_rls() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let app_pool = connect_app(&env.app_url).await?;
        let seed_a = seed_tenant(&superuser).await?;
        let seed_b = seed_tenant(&superuser).await?;

        let runtime_tables: i64 =
            sqlx::query_scalar("SELECT count(*) FROM pg_tables WHERE schemaname = 'runtime'")
                .fetch_one(&superuser)
                .await?;
        assert_eq!(runtime_tables, 5);
        let runtime_functions: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
             WHERE n.nspname = 'runtime'",
        )
        .fetch_one(&superuser)
        .await?;
        assert_eq!(runtime_functions, 8);
        let hardened_functions: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
             WHERE n.nspname = 'runtime' AND p.prosecdef \
               AND pg_get_userbyid(p.proowner) = 'jixia_outbox_worker' \
               AND 'search_path=pg_catalog' = ANY(p.proconfig)",
        )
        .fetch_one(&superuser)
        .await?;
        assert_eq!(hardened_functions, 4);
        let public_function_grants: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
             CROSS JOIN LATERAL aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) acl \
             WHERE n.nspname = 'runtime' AND acl.grantee = 0",
        )
        .fetch_one(&superuser)
        .await?;
        assert_eq!(public_function_grants, 0);
        let app_executable: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
             WHERE n.nspname = 'runtime' AND has_function_privilege('jixia_app', p.oid, 'EXECUTE')",
        )
        .fetch_one(&superuser)
        .await?;
        assert_eq!(app_executable, 4);
        let worker_flags: (bool, bool, bool, bool, bool) = sqlx::query_as(
            "SELECT rolsuper, rolbypassrls, rolcreatedb, rolcreaterole, rolcanlogin \
             FROM pg_roles WHERE rolname = 'jixia_outbox_worker'",
        )
        .fetch_one(&superuser)
        .await?;
        assert_eq!(worker_flags, (false, true, false, false, false));
        let receipt_rls: (bool, bool) = sqlx::query_as(
            "SELECT relrowsecurity, relforcerowsecurity FROM pg_class \
             WHERE oid = 'runtime.outbox_consumer_receipts'::regclass",
        )
        .fetch_one(&superuser)
        .await?;
        assert_eq!(receipt_rls, (true, true));
        let receipt_policy: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_policies \
             WHERE schemaname = 'runtime' AND tablename = 'outbox_consumer_receipts' \
               AND policyname = 'outbox_consumer_receipts_tenant_isolation' \
               AND position('app.current_tenant_id' IN coalesce(qual, '')) > 0 \
               AND position('app.current_tenant_id' IN coalesce(with_check, '')) > 0",
        )
        .fetch_one(&superuser)
        .await?;
        assert_eq!(receipt_policy, 1);

        let worker_login_url =
            replace_url_credentials(&env.app_url, "jixia_outbox_worker", "not_allowed");
        if let Ok(pool) = PgConnection::connect(&worker_login_url).await {
            let _ = pool.close().await;
            return Err("jixia_outbox_worker must not be able to log in".into());
        }

        let event_a = insert_event(
            &superuser,
            SeedEvent::valid(seed_a.tenant_id, Some(seed_a.actor_id), "resource.created")?,
        )
        .await?;
        let mut future_b =
            SeedEvent::valid(seed_b.tenant_id, Some(seed_b.actor_id), "resource.created")?;
        future_b.available_offset_secs = 3600.0;
        let event_b = insert_event(&superuser, future_b).await?;

        let dispatch_tenants: Vec<(String,)> =
            sqlx::query_as("SELECT tenant_id::text FROM runtime.outbox_dispatch_tenants()")
                .fetch_all(&app_pool)
                .await?;
        let dispatch_tenant_ids: Vec<String> =
            dispatch_tenants.into_iter().map(|(value,)| value).collect();
        assert!(
            dispatch_tenant_ids.contains(&seed_a.tenant_id.as_uuid().to_string()),
            "due pending tenant must be returned"
        );
        assert!(
            !dispatch_tenant_ids.contains(&seed_b.tenant_id.as_uuid().to_string()),
            "future pending tenant must not be returned"
        );
        let next_due_consistent: bool = sqlx::query_scalar(
            "SELECT (SELECT runtime.outbox_next_due_at()) = \
                    (SELECT min(available_at) FROM core.outbox_events WHERE status = 'pending')",
        )
        .fetch_one(&superuser)
        .await?;
        assert!(next_due_consistent);

        let receipt_for_b: Result<sqlx::postgres::PgQueryResult, sqlx::Error> = sqlx::query(
            "INSERT INTO runtime.outbox_consumer_receipts (tenant_id, consumer_name, event_id) \
             VALUES ($1, 'rls.test', $2)",
        )
        .bind(seed_b.tenant_id.as_uuid())
        .bind(event_b.as_uuid())
        .execute(&superuser)
        .await;
        receipt_for_b?;

        let mut tx = app_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(seed_a.tenant_id.as_uuid().to_string())
            .execute(&mut *tx)
            .await?;
        let visible_a: i64 =
            sqlx::query_scalar("SELECT count(*) FROM runtime.outbox_consumer_receipts")
                .fetch_one(&mut *tx)
                .await?;
        assert_eq!(visible_a, 0, "tenant A must not see tenant B receipts");
        let cross_insert = sqlx::query(
            "INSERT INTO runtime.outbox_consumer_receipts (tenant_id, consumer_name, event_id) \
             VALUES ($1, 'rls.cross', $2)",
        )
        .bind(seed_b.tenant_id.as_uuid())
        .bind(event_b.as_uuid())
        .execute(&mut *tx)
        .await;
        match cross_insert {
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501") => {}
            Err(error) => {
                return Err(format!("unexpected cross-tenant receipt error: {error}").into())
            }
            Ok(_) => return Err("cross-tenant receipt insert must be rejected".into()),
        }
        tx.rollback().await?;

        let mut tx_b = app_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(seed_b.tenant_id.as_uuid().to_string())
            .execute(&mut *tx_b)
            .await?;
        let visible_b: i64 =
            sqlx::query_scalar("SELECT count(*) FROM runtime.outbox_consumer_receipts")
                .fetch_one(&mut *tx_b)
                .await?;
        assert_eq!(visible_b, 1);
        let delete_receipt = sqlx::query("DELETE FROM runtime.outbox_consumer_receipts")
            .execute(&mut *tx_b)
            .await;
        match delete_receipt {
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501") => {}
            Err(error) => return Err(format!("unexpected receipt delete error: {error}").into()),
            Ok(_) => return Err("jixia_app must not delete receipts directly".into()),
        }
        tx_b.rollback().await?;

        let delete_outbox = sqlx::query("DELETE FROM core.outbox_events")
            .execute(&app_pool)
            .await;
        match delete_outbox {
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501") => {}
            Err(error) => return Err(format!("unexpected outbox delete error: {error}").into()),
            Ok(_) => return Err("jixia_app must not delete core.outbox_events directly".into()),
        }

        let event_a_check = event_state(&superuser, seed_a.tenant_id, event_a).await?;
        assert_eq!(event_a_check.status, "pending");

        cleanup_events(&superuser, seed_a.tenant_id).await?;
        cleanup_events(&superuser, seed_b.tenant_id).await?;
        superuser.close().await;
        app_pool.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave3 outbox migration security test failed: {error}");
    }
}

#[test]
fn wave3_outbox_pep_transaction_atomic_commit_and_rollback() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let app_pool = connect_app(&env.app_url).await?;
        let commit_seed = seed_tenant(&superuser).await?;
        let rollback_seed = seed_tenant(&superuser).await?;

        let mut tx = app_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(commit_seed.tenant_id.as_uuid().to_string())
            .execute(&mut *tx)
            .await?;
        let commit_space = SpaceId::new_v7();
        sqlx::query(
            "INSERT INTO core.spaces \
             (id, tenant_id, organization_id, slug, name, visibility, status) \
             VALUES ($1, $2, $3, $4, 'Outbox Atomic Commit', 'organization', 'active')",
        )
        .bind(commit_space.as_uuid())
        .bind(commit_seed.tenant_id.as_uuid())
        .bind(commit_seed.organization_id.as_uuid())
        .bind(format!("outbox-commit-{}", commit_space.as_uuid()))
        .execute(&mut *tx)
        .await?;
        let commit_event = record_allowed_write_attributed(
            &mut tx,
            commit_seed.tenant_id,
            commit_seed.actor_id,
            None,
            AllowedWrite {
                event_type: EVENT_SPACE_CREATED,
                entity_type: EntityType::Space,
                entity_id: commit_space,
                operation: EventOperation::Created,
                resource_kind: "space",
                resource_id: commit_space.as_uuid(),
            },
        )
        .await?;
        tx.commit().await?;

        let commit_counts: (i64, i64, i64) = sqlx::query_as(
            "SELECT \
               (SELECT count(*) FROM core.spaces WHERE tenant_id=$1 AND id=$2), \
               (SELECT count(*) FROM core.audit_logs WHERE tenant_id=$1 AND decision='allow' AND reason_code='authz.allow' AND event_id=$3), \
               (SELECT count(*) FROM core.outbox_events WHERE tenant_id=$1 AND id=$3 AND event_type='space.created')",
        )
        .bind(commit_seed.tenant_id.as_uuid())
        .bind(commit_space.as_uuid())
        .bind(commit_event.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(commit_counts, (1, 1, 1));

        let mut tx_rb = app_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(rollback_seed.tenant_id.as_uuid().to_string())
            .execute(&mut *tx_rb)
            .await?;
        let rollback_space = SpaceId::new_v7();
        sqlx::query(
            "INSERT INTO core.spaces \
             (id, tenant_id, organization_id, slug, name, visibility, status) \
             VALUES ($1, $2, $3, $4, 'Outbox Atomic Rollback', 'organization', 'active')",
        )
        .bind(rollback_space.as_uuid())
        .bind(rollback_seed.tenant_id.as_uuid())
        .bind(rollback_seed.organization_id.as_uuid())
        .bind(format!("outbox-rollback-{}", rollback_space.as_uuid()))
        .execute(&mut *tx_rb)
        .await?;
        let _rollback_event = record_allowed_write_attributed(
            &mut tx_rb,
            rollback_seed.tenant_id,
            rollback_seed.actor_id,
            None,
            AllowedWrite {
                event_type: EVENT_SPACE_CREATED,
                entity_type: EntityType::Space,
                entity_id: rollback_space,
                operation: EventOperation::Created,
                resource_kind: "space",
                resource_id: rollback_space.as_uuid(),
            },
        )
        .await?;
        tx_rb.rollback().await?;

        let rollback_counts: (i64, i64, i64) = sqlx::query_as(
            "SELECT \
               (SELECT count(*) FROM core.spaces WHERE tenant_id=$1), \
               (SELECT count(*) FROM core.audit_logs WHERE tenant_id=$1), \
               (SELECT count(*) FROM core.outbox_events WHERE tenant_id=$1)",
        )
        .bind(rollback_seed.tenant_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(rollback_counts, (0, 0, 0));

        cleanup_events(&superuser, commit_seed.tenant_id).await?;
        cleanup_events(&superuser, rollback_seed.tenant_id).await?;
        superuser.close().await;
        app_pool.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave3 outbox PEP atomicity test failed: {error}");
    }
}

#[test]
fn wave3_outbox_dispatch_state_machine_retry_dead_letter_and_versions() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let seed_a = seed_tenant(&superuser).await?;
        let seed_b = seed_tenant(&superuser).await?;
        let pools = Arc::new(DbPools::connect(&env.app_url, &env.app_url).await?);
        let transport = TestTransport::new();

        let due_a = insert_event(
            &superuser,
            SeedEvent::valid(seed_a.tenant_id, Some(seed_a.actor_id), "resource.created")?,
        )
        .await?;
        let due_b = insert_event(
            &superuser,
            SeedEvent::valid(seed_b.tenant_id, Some(seed_b.actor_id), "resource.created")?,
        )
        .await?;
        let not_due = {
            let mut spec =
                SeedEvent::valid(seed_a.tenant_id, Some(seed_a.actor_id), "resource.created")?;
            spec.available_offset_secs = 3600.0;
            insert_event(&superuser, spec).await?
        };
        let retry_event = {
            let mut spec =
                SeedEvent::valid(seed_a.tenant_id, Some(seed_a.actor_id), "resource.created")?;
            spec.correlation_id = UuidString::new_v7();
            insert_event(&superuser, spec).await?
        };
        transport.fail_retryable(retry_event);
        let permanent_event = {
            let mut spec =
                SeedEvent::valid(seed_a.tenant_id, Some(seed_a.actor_id), "resource.created")?;
            spec.correlation_id = UuidString::new_v7();
            insert_event(&superuser, spec).await?
        };
        transport.fail_permanent(permanent_event);
        let unsupported_version = {
            let mut spec =
                SeedEvent::valid(seed_a.tenant_id, Some(seed_a.actor_id), "resource.created")?;
            spec.event_version = 2;
            insert_event(&superuser, spec).await?
        };
        let invalid_payload = {
            let mut spec =
                SeedEvent::valid(seed_a.tenant_id, Some(seed_a.actor_id), "resource.created")?;
            spec.payload = serde_json::json!({"unexpected": true});
            insert_event(&superuser, spec).await?
        };
        let inconsistent_pending = {
            let mut spec =
                SeedEvent::valid(seed_a.tenant_id, Some(seed_a.actor_id), "resource.created")?;
            spec.dispatched_offset_secs = Some(0.0);
            insert_event(&superuser, spec).await?
        };
        let exhausted_budget = {
            let mut spec =
                SeedEvent::valid(seed_a.tenant_id, Some(seed_a.actor_id), "resource.created")?;
            spec.attempts = 3;
            insert_event(&superuser, spec).await?
        };

        let policy = BackoffPolicy::new(3, 1000, 3_600_000)?;
        let dispatcher =
            make_dispatcher(Arc::clone(&pools), Arc::new(transport.clone()), policy, 50)?;
        let report = dispatcher.run_once().await?;
        assert!(report.tenants_scanned >= 2);
        assert!(report.delivered >= 2);
        assert!(report.dead_lettered >= 4);

        for (tenant_id, event_id) in [(seed_a.tenant_id, due_a), (seed_b.tenant_id, due_b)] {
            let state = event_state(&superuser, tenant_id, event_id).await?;
            assert_eq!(state.status, "dispatched");
            assert_eq!(state.attempts, 1);
            assert!(state.dispatched_at_set);
        }
        let not_due_state = event_state(&superuser, seed_a.tenant_id, not_due).await?;
        assert_eq!(not_due_state.status, "pending");
        assert_eq!(not_due_state.attempts, 0);
        assert!(!not_due_state.dispatched_at_set);
        assert!(!transport.delivered_ids().contains(&not_due));

        let retry_state = event_state(&superuser, seed_a.tenant_id, retry_event).await?;
        assert_eq!(retry_state.status, "pending");
        assert_eq!(retry_state.attempts, 1);
        assert!(!retry_state.dispatched_at_set);
        let first_delay = available_delay_ms(&superuser, seed_a.tenant_id, retry_event).await?;
        assert!(
            first_delay > 500.0 && first_delay < 1500.0,
            "first retry delay {first_delay} ms"
        );

        sqlx::query(
            "UPDATE core.outbox_events SET available_at = now() - interval '1 second' \
             WHERE tenant_id = $1::core.jixia_uuidv7 AND id = $2::core.jixia_uuidv7",
        )
        .bind(seed_a.tenant_id.as_uuid())
        .bind(retry_event.as_uuid())
        .execute(&superuser)
        .await?;
        dispatcher.run_once().await?;
        let retry_state_2 = event_state(&superuser, seed_a.tenant_id, retry_event).await?;
        assert_eq!(retry_state_2.status, "pending");
        assert_eq!(retry_state_2.attempts, 2);
        let second_delay = available_delay_ms(&superuser, seed_a.tenant_id, retry_event).await?;
        assert!(
            second_delay > 1500.0 && second_delay < 2500.0,
            "second retry delay {second_delay} ms"
        );

        sqlx::query(
            "UPDATE core.outbox_events SET available_at = now() - interval '1 second' \
             WHERE tenant_id = $1::core.jixia_uuidv7 AND id = $2::core.jixia_uuidv7",
        )
        .bind(seed_a.tenant_id.as_uuid())
        .bind(retry_event.as_uuid())
        .execute(&superuser)
        .await?;
        dispatcher.run_once().await?;
        let retry_state_3 = event_state(&superuser, seed_a.tenant_id, retry_event).await?;
        assert_eq!(retry_state_3.status, "dead_letter");
        assert_eq!(retry_state_3.attempts, 3);
        assert!(!retry_state_3.dispatched_at_set);
        assert!(!transport.delivered_ids().contains(&retry_event));

        let permanent_state = event_state(&superuser, seed_a.tenant_id, permanent_event).await?;
        assert_eq!(permanent_state.status, "dead_letter");
        assert_eq!(permanent_state.attempts, 1);
        assert!(!permanent_state.dispatched_at_set);
        assert!(!transport.delivered_ids().contains(&permanent_event));

        let unsupported_state =
            event_state(&superuser, seed_a.tenant_id, unsupported_version).await?;
        assert_eq!(unsupported_state.status, "dead_letter");
        assert_eq!(unsupported_state.attempts, 1);
        assert_eq!(unsupported_state.event_version, 2);
        assert!(!transport.delivered_ids().contains(&unsupported_version));

        let invalid_state = event_state(&superuser, seed_a.tenant_id, invalid_payload).await?;
        assert_eq!(invalid_state.status, "dead_letter");
        assert_eq!(invalid_state.attempts, 1);
        assert!(!transport.delivered_ids().contains(&invalid_payload));

        let inconsistent_state =
            event_state(&superuser, seed_a.tenant_id, inconsistent_pending).await?;
        assert_eq!(inconsistent_state.status, "dead_letter");
        assert_eq!(inconsistent_state.attempts, 1);
        assert!(!inconsistent_state.dispatched_at_set);
        assert!(!transport.delivered_ids().contains(&inconsistent_pending));

        let exhausted_state = event_state(&superuser, seed_a.tenant_id, exhausted_budget).await?;
        assert_eq!(exhausted_state.status, "dead_letter");
        assert_eq!(exhausted_state.attempts, 3);
        assert!(!transport.delivered_ids().contains(&exhausted_budget));

        dispatcher.run_once().await?;
        let retry_after_dead = event_state(&superuser, seed_a.tenant_id, retry_event).await?;
        assert_eq!(retry_after_dead.status, "dead_letter");
        assert_eq!(retry_after_dead.attempts, 3);

        cleanup_events(&superuser, seed_a.tenant_id).await?;
        cleanup_events(&superuser, seed_b.tenant_id).await?;
        pools.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave3 outbox dispatch state machine test failed: {error}");
    }
}

#[test]
fn wave3_outbox_derivation_hop_causation_and_check_constraint() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let seed = seed_tenant(&superuser).await?;
        let pools = DbPools::connect(&env.app_url, &env.app_url).await?;

        let parent = insert_event(
            &superuser,
            SeedEvent::valid(seed.tenant_id, Some(seed.actor_id), "resource.created")?,
        )
        .await?;
        let parent_state = event_state(&superuser, seed.tenant_id, parent).await?;

        let mut tx =
            PgTenantTx::begin(&pools, TenantContext::new(seed.tenant_id, seed.actor_id)).await?;
        let child_entity = ResourceId::new_v7();
        let child = enqueue_derived_event(
            &mut tx,
            parent,
            "resource.created",
            EntityType::Resource,
            AnyEntityId::parse(&child_entity.to_external())?,
            EventOperation::Created,
            Some(seed.actor_id),
        )
        .await?;
        tx.commit().await?;
        let child_state = event_state(&superuser, seed.tenant_id, child).await?;
        assert_eq!(child_state.hop_count, 1);
        assert_eq!(
            child_state.causation_id.as_deref(),
            Some(parent.as_uuid().to_string().as_str())
        );
        assert_eq!(child_state.correlation_id, parent_state.correlation_id);
        assert_eq!(child_state.status, "pending");
        assert_eq!(child_state.attempts, 0);

        let hop7 = {
            let mut spec =
                SeedEvent::valid(seed.tenant_id, Some(seed.actor_id), "resource.created")?;
            spec.hop_count = 7;
            insert_event(&superuser, spec).await?
        };
        let mut tx =
            PgTenantTx::begin(&pools, TenantContext::new(seed.tenant_id, seed.actor_id)).await?;
        let hop8_entity = ResourceId::new_v7();
        let hop8 = enqueue_derived_event(
            &mut tx,
            hop7,
            "resource.created",
            EntityType::Resource,
            AnyEntityId::parse(&hop8_entity.to_external())?,
            EventOperation::Created,
            Some(seed.actor_id),
        )
        .await?;
        tx.commit().await?;
        assert_eq!(
            event_state(&superuser, seed.tenant_id, hop8)
                .await?
                .hop_count,
            8
        );

        let events_before: i64 =
            sqlx::query_scalar("SELECT count(*) FROM core.outbox_events WHERE tenant_id = $1")
                .bind(seed.tenant_id.as_uuid())
                .fetch_one(&superuser)
                .await?;
        let mut tx =
            PgTenantTx::begin(&pools, TenantContext::new(seed.tenant_id, seed.actor_id)).await?;
        let overflow_entity = ResourceId::new_v7();
        let overflow = enqueue_derived_event(
            &mut tx,
            hop8,
            "resource.created",
            EntityType::Resource,
            AnyEntityId::parse(&overflow_entity.to_external())?,
            EventOperation::Created,
            Some(seed.actor_id),
        )
        .await;
        match overflow {
            Err(KernelError::Request { code, detail }) => {
                assert_eq!(code, ErrorCode::ValidationFailed);
                assert_eq!(detail, "INVALID_EVENT: event hop limit exceeded");
            }
            Err(error) => return Err(format!("unexpected hop overflow error: {error}").into()),
            Ok(_) => return Err("hop overflow must not insert a child event".into()),
        }
        tx.commit().await?;
        let events_after: i64 =
            sqlx::query_scalar("SELECT count(*) FROM core.outbox_events WHERE tenant_id = $1")
                .bind(seed.tenant_id.as_uuid())
                .fetch_one(&superuser)
                .await?;
        assert_eq!(events_after, events_before);
        let hop8_state = event_state(&superuser, seed.tenant_id, hop8).await?;
        assert_eq!(hop8_state.status, "dead_letter");
        assert!(!hop8_state.dispatched_at_set);

        let dispatched_hop8 = {
            let mut spec =
                SeedEvent::valid(seed.tenant_id, Some(seed.actor_id), "resource.created")?;
            spec.hop_count = 8;
            spec.status = "dispatched";
            spec.attempts = 1;
            spec.dispatched_offset_secs = Some(0.0);
            insert_event(&superuser, spec).await?
        };
        let mut tx =
            PgTenantTx::begin(&pools, TenantContext::new(seed.tenant_id, seed.actor_id)).await?;
        let terminal_entity = ResourceId::new_v7();
        let terminal_overflow = enqueue_derived_event(
            &mut tx,
            dispatched_hop8,
            "resource.created",
            EntityType::Resource,
            AnyEntityId::parse(&terminal_entity.to_external())?,
            EventOperation::Created,
            Some(seed.actor_id),
        )
        .await;
        assert!(terminal_overflow.is_err());
        tx.commit().await?;
        let terminal_state = event_state(&superuser, seed.tenant_id, dispatched_hop8).await?;
        assert_eq!(terminal_state.status, "dispatched");
        assert!(terminal_state.dispatched_at_set);

        let direct_hop9 = sqlx::query(
            "INSERT INTO core.outbox_events \
             (id, tenant_id, event_type, event_version, correlation_id, hop_count, payload) \
             VALUES ($1, $2, 'resource.created', 1, $3, 9, $4)",
        )
        .bind(EventId::new_v7().as_uuid())
        .bind(seed.tenant_id.as_uuid())
        .bind(UuidString::new_v7().as_uuid())
        .bind(serde_json::json!({
            "entity_type": "resource",
            "entity_id": "res_01900000-0000-7000-8000-000000000107",
            "operation": "created"
        }))
        .execute(&superuser)
        .await;
        match direct_hop9 {
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("23514") => {}
            Err(error) => return Err(format!("unexpected hop_count=9 error: {error}").into()),
            Ok(_) => return Err("hop_count=9 must violate the database check".into()),
        }

        cleanup_events(&superuser, seed.tenant_id).await?;
        pools.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave3 outbox derivation test failed: {error}");
    }
}

#[test]
fn wave3_outbox_retention_cleanup_is_idempotent_and_fail_closed() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let app_pool = connect_app(&env.app_url).await?;
        let seed = seed_tenant(&superuser).await?;
        let other = seed_tenant(&superuser).await?;
        let pools = Arc::new(DbPools::connect(&env.app_url, &env.app_url).await?);

        let old_dispatched = {
            let mut spec =
                SeedEvent::valid(seed.tenant_id, Some(seed.actor_id), "resource.created")?;
            spec.status = "dispatched";
            spec.attempts = 1;
            spec.dispatched_offset_secs =
                Some(-(f64::from(OUTBOX_DISPATCHED_RETENTION_DAYS as i32) * 86_400.0) - 86_400.0);
            insert_event(&superuser, spec).await?
        };
        let recent_dispatched = {
            let mut spec =
                SeedEvent::valid(seed.tenant_id, Some(seed.actor_id), "resource.created")?;
            spec.status = "dispatched";
            spec.attempts = 1;
            spec.dispatched_offset_secs = Some(-29.0 * 86_400.0);
            insert_event(&superuser, spec).await?
        };
        let dead_letter = {
            let mut spec =
                SeedEvent::valid(seed.tenant_id, Some(seed.actor_id), "resource.created")?;
            spec.status = "dead_letter";
            spec.attempts = 3;
            spec.dispatched_offset_secs = Some(-400.0 * 86_400.0);
            insert_event(&superuser, spec).await?
        };
        let pending = {
            let mut spec =
                SeedEvent::valid(seed.tenant_id, Some(seed.actor_id), "resource.created")?;
            spec.available_offset_secs = -400.0 * 86_400.0;
            insert_event(&superuser, spec).await?
        };
        let other_old = {
            let mut spec =
                SeedEvent::valid(other.tenant_id, Some(other.actor_id), "resource.created")?;
            spec.status = "dispatched";
            spec.attempts = 1;
            spec.dispatched_offset_secs = Some(-31.0 * 86_400.0);
            insert_event(&superuser, spec).await?
        };
        for (tenant_id, event_id) in [
            (seed.tenant_id, old_dispatched),
            (seed.tenant_id, recent_dispatched),
            (seed.tenant_id, dead_letter),
        ] {
            sqlx::query(
                "INSERT INTO runtime.outbox_consumer_receipts (tenant_id, consumer_name, event_id) \
                 VALUES ($1, 'retention.test', $2)",
            )
            .bind(tenant_id.as_uuid())
            .bind(event_id.as_uuid())
            .execute(&superuser)
            .await?;
        }

        let retention_days = i32::try_from(OUTBOX_DISPATCHED_RETENTION_DAYS)?;
        let retention_tenants: Vec<(String,)> = sqlx::query_as(
            "SELECT tenant_id::text FROM runtime.outbox_retention_tenants(now() - make_interval(days => $1))",
        )
        .bind(retention_days)
        .fetch_all(&app_pool)
        .await?;
        let retention_tenant_ids: Vec<String> = retention_tenants
            .into_iter()
            .map(|(value,)| value)
            .collect();
        assert!(retention_tenant_ids.contains(&seed.tenant_id.as_uuid().to_string()));
        assert!(retention_tenant_ids.contains(&other.tenant_id.as_uuid().to_string()));

        let mut tx = app_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(seed.tenant_id.as_uuid().to_string())
            .execute(&mut *tx)
            .await?;
        let wrong_prune: i64 = sqlx::query_scalar(
            "SELECT runtime.prune_dispatched_outbox($1::core.jixia_uuidv7, now() - make_interval(days => 30))",
        )
        .bind(other.tenant_id.as_uuid())
        .fetch_one(&mut *tx)
        .await?;
        assert_eq!(
            wrong_prune, 0,
            "prune must fail closed for mismatched tenant"
        );
        tx.commit().await?;
        assert_eq!(
            event_state(&superuser, other.tenant_id, other_old)
                .await?
                .status,
            "dispatched"
        );

        let transport = TestTransport::new();
        let policy = BackoffPolicy::new(5, 1000, 3_600_000)?;
        let dispatcher = make_dispatcher(Arc::clone(&pools), Arc::new(transport), policy, 50)?;
        let first_report = dispatcher.run_retention_once().await?;
        assert!(
            first_report.deleted >= 2,
            "expected old dispatched rows pruned"
        );
        assert!(event_state(&superuser, seed.tenant_id, old_dispatched)
            .await
            .is_err());
        assert!(event_state(&superuser, other.tenant_id, other_old)
            .await
            .is_err());
        assert_eq!(
            event_state(&superuser, seed.tenant_id, recent_dispatched)
                .await?
                .status,
            "dispatched"
        );
        assert_eq!(
            event_state(&superuser, seed.tenant_id, dead_letter)
                .await?
                .status,
            "dead_letter"
        );
        assert_eq!(
            event_state(&superuser, seed.tenant_id, pending)
                .await?
                .status,
            "pending"
        );
        let old_receipts: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM runtime.outbox_consumer_receipts WHERE tenant_id = $1 AND event_id = $2",
        )
        .bind(seed.tenant_id.as_uuid())
        .bind(old_dispatched.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(old_receipts, 0, "pruned event receipts must cascade");
        let kept_receipts: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM runtime.outbox_consumer_receipts WHERE tenant_id = $1 AND event_id IN ($2, $3)",
        )
        .bind(seed.tenant_id.as_uuid())
        .bind(recent_dispatched.as_uuid())
        .bind(dead_letter.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(kept_receipts, 2, "retained events keep their receipts");

        let second_report = dispatcher.run_retention_once().await?;
        assert_eq!(
            second_report.deleted, 0,
            "retention cleanup must be idempotent"
        );
        assert_eq!(
            event_state(&superuser, seed.tenant_id, recent_dispatched)
                .await?
                .status,
            "dispatched"
        );
        assert_eq!(
            event_state(&superuser, seed.tenant_id, dead_letter)
                .await?
                .status,
            "dead_letter"
        );
        assert_eq!(
            event_state(&superuser, seed.tenant_id, pending)
                .await?
                .status,
            "pending"
        );

        cleanup_events(&superuser, seed.tenant_id).await?;
        cleanup_events(&superuser, other.tenant_id).await?;
        pools.close().await;
        superuser.close().await;
        app_pool.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave3 outbox retention test failed: {error}");
    }
}

#[test]
fn wave3_outbox_consumer_receipt_idempotency_and_rollback_redelivery() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let seed = seed_tenant(&superuser).await?;
        let pools = Arc::new(DbPools::connect(&env.app_url, &env.app_url).await?);
        let event_id = insert_event(
            &superuser,
            SeedEvent::valid(seed.tenant_id, Some(seed.actor_id), "resource.created")?,
        )
        .await?;

        let mut tx =
            PgTenantTx::begin(&pools, TenantContext::new(seed.tenant_id, seed.actor_id)).await?;
        assert!(try_claim_consumer_receipt(&mut tx, "consumer.one", event_id).await?);
        assert!(!try_claim_consumer_receipt(&mut tx, "consumer.one", event_id).await?);
        let first_space = SpaceId::new_v7();
        insert_space(
            &mut tx,
            &NewSpace {
                id: first_space,
                tenant_id: seed.tenant_id,
                organization_id: seed.organization_id,
                slug: &format!("consumer-{}", first_space.as_uuid()),
                name: "Consumer Side Effect",
            },
        )
        .await?;
        tx.commit().await?;

        let mut tx =
            PgTenantTx::begin(&pools, TenantContext::new(seed.tenant_id, seed.actor_id)).await?;
        assert!(!try_claim_consumer_receipt(&mut tx, "consumer.one", event_id).await?);
        tx.commit().await?;

        let mut tx =
            PgTenantTx::begin(&pools, TenantContext::new(seed.tenant_id, seed.actor_id)).await?;
        assert!(try_claim_consumer_receipt(&mut tx, "consumer.two", event_id).await?);
        tx.commit().await?;

        let receipt_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM runtime.outbox_consumer_receipts WHERE tenant_id = $1 AND event_id = $2",
        )
        .bind(seed.tenant_id.as_uuid())
        .bind(event_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(
            receipt_count, 2,
            "consumers are independent for the same event"
        );
        let spaces: i64 =
            sqlx::query_scalar("SELECT count(*) FROM core.spaces WHERE tenant_id = $1 AND id = $2")
                .bind(seed.tenant_id.as_uuid())
                .bind(first_space.as_uuid())
                .fetch_one(&superuser)
                .await?;
        assert_eq!(spaces, 1, "side effect must execute exactly once");

        let rollback_event = insert_event(
            &superuser,
            SeedEvent::valid(seed.tenant_id, Some(seed.actor_id), "resource.created")?,
        )
        .await?;
        let rollback_space = SpaceId::new_v7();
        let mut tx =
            PgTenantTx::begin(&pools, TenantContext::new(seed.tenant_id, seed.actor_id)).await?;
        assert!(try_claim_consumer_receipt(&mut tx, "consumer.one", rollback_event).await?);
        insert_space(
            &mut tx,
            &NewSpace {
                id: rollback_space,
                tenant_id: seed.tenant_id,
                organization_id: seed.organization_id,
                slug: &format!("consumer-rb-{}", rollback_space.as_uuid()),
                name: "Rolled Back Side Effect",
            },
        )
        .await?;
        tx.rollback().await?;
        let rollback_receipts: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM runtime.outbox_consumer_receipts WHERE tenant_id = $1 AND event_id = $2",
        )
        .bind(seed.tenant_id.as_uuid())
        .bind(rollback_event.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(rollback_receipts, 0);
        let rollback_spaces: i64 =
            sqlx::query_scalar("SELECT count(*) FROM core.spaces WHERE tenant_id = $1 AND id = $2")
                .bind(seed.tenant_id.as_uuid())
                .bind(rollback_space.as_uuid())
                .fetch_one(&superuser)
                .await?;
        assert_eq!(rollback_spaces, 0);

        let mut tx =
            PgTenantTx::begin(&pools, TenantContext::new(seed.tenant_id, seed.actor_id)).await?;
        assert!(try_claim_consumer_receipt(&mut tx, "consumer.one", rollback_event).await?);
        insert_space(
            &mut tx,
            &NewSpace {
                id: rollback_space,
                tenant_id: seed.tenant_id,
                organization_id: seed.organization_id,
                slug: &format!("consumer-rb-{}", rollback_space.as_uuid()),
                name: "Redelivered Side Effect",
            },
        )
        .await?;
        tx.commit().await?;
        let mut tx =
            PgTenantTx::begin(&pools, TenantContext::new(seed.tenant_id, seed.actor_id)).await?;
        assert!(!try_claim_consumer_receipt(&mut tx, "consumer.one", rollback_event).await?);
        tx.commit().await?;
        let redelivered_spaces: i64 =
            sqlx::query_scalar("SELECT count(*) FROM core.spaces WHERE tenant_id = $1 AND id = $2")
                .bind(seed.tenant_id.as_uuid())
                .bind(rollback_space.as_uuid())
                .fetch_one(&superuser)
                .await?;
        assert_eq!(redelivered_spaces, 1);

        let mut tx =
            PgTenantTx::begin(&pools, TenantContext::new(seed.tenant_id, seed.actor_id)).await?;
        let invalid_name = try_claim_consumer_receipt(&mut tx, "Invalid Name", event_id).await;
        match invalid_name {
            Err(KernelError::Request { code, .. }) => assert_eq!(code, ErrorCode::ValidationFailed),
            Err(error) => return Err(format!("unexpected invalid consumer error: {error}").into()),
            Ok(_) => return Err("invalid consumer name must be rejected".into()),
        }
        let long_name = "a".repeat(129);
        let too_long = try_claim_consumer_receipt(&mut tx, &long_name, event_id).await;
        match too_long {
            Err(KernelError::Request { code, .. }) => assert_eq!(code, ErrorCode::ValidationFailed),
            Err(error) => return Err(format!("unexpected long consumer error: {error}").into()),
            Ok(_) => return Err("overlong consumer name must be rejected".into()),
        }
        tx.rollback().await?;

        cleanup_events(&superuser, seed.tenant_id).await?;
        pools.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave3 outbox consumer receipt test failed: {error}");
    }
}

#[test]
fn wave3_outbox_concurrent_skip_locked_and_deadlock_dual_source() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let seed = seed_tenant(&superuser).await?;
        let pools = Arc::new(DbPools::connect(&env.app_url, &env.app_url).await?);
        let transport = TestTransport::new();
        let mut event_ids = BTreeSet::new();
        for _ in 0..60 {
            event_ids.insert(
                insert_event(
                    &superuser,
                    SeedEvent::valid(seed.tenant_id, Some(seed.actor_id), "resource.created")?,
                )
                .await?,
            );
        }
        let baseline_deadlocks: i64 = sqlx::query_scalar(
            "SELECT deadlocks FROM pg_stat_database WHERE datname = current_database()",
        )
        .fetch_one(&superuser)
        .await?;
        let baseline_log_markers = container_log_deadlock_markers();

        let policy = BackoffPolicy::new(5, 1000, 3_600_000)?;
        let mut handles = Vec::new();
        for _ in 0..4 {
            let dispatcher = Arc::new(make_dispatcher(
                Arc::clone(&pools),
                Arc::new(transport.clone()),
                policy,
                15,
            )?);
            handles.push(sqlx::__rt::spawn(async move {
                loop {
                    let report = dispatcher.run_once().await?;
                    if report.delivered == 0 && report.retried == 0 && report.dead_lettered == 0 {
                        break;
                    }
                }
                Ok::<(), KernelError>(())
            }));
        }
        for handle in handles {
            handle.await?;
        }

        let counts = transport.delivered_counts();
        for event_id in &event_ids {
            assert_eq!(
                counts.get(event_id).copied(),
                Some(1),
                "event {event_id} must be delivered exactly once"
            );
            let state = event_state(&superuser, seed.tenant_id, *event_id).await?;
            assert_eq!(state.status, "dispatched");
            assert_eq!(state.attempts, 1);
            assert!(state.dispatched_at_set);
        }

        let after_deadlocks: i64 = sqlx::query_scalar(
            "SELECT deadlocks FROM pg_stat_database WHERE datname = current_database()",
        )
        .fetch_one(&superuser)
        .await?;
        let deadlock_delta = after_deadlocks - baseline_deadlocks;
        println!("W3_DEADLOCK_SOURCE pg_stat_database delta={deadlock_delta}");
        println!("W3_DEADLOCK_DELTA={deadlock_delta}");
        assert_eq!(deadlock_delta, 0, "postgres deadlock counter increased");
        let after_log_markers = container_log_deadlock_markers();
        if let (Some(before), Some(after)) = (baseline_log_markers, after_log_markers) {
            println!("W3_DEADLOCK_SOURCE container_logs baseline={before} after={after}");
            assert_eq!(after, before, "container logs gained 40P01 markers");
        } else {
            println!("W3_DEADLOCK_SOURCE container_logs unavailable");
        }

        cleanup_events(&superuser, seed.tenant_id).await?;
        pools.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave3 outbox concurrent dispatch test failed: {error}");
    }
}

#[test]
fn wave3_outbox_explain_claim_and_receipt_indexes() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let app_pool = connect_app(&env.app_url).await?;
        let target = seed_tenant(&superuser).await?;
        let decoy = seed_tenant(&superuser).await?;
        let payload = serde_json::json!({
            "entity_type": "resource",
            "entity_id": "res_01900000-0000-7000-8000-000000000107",
            "operation": "created"
        });
        sqlx::query(
            "INSERT INTO core.outbox_events \
             (tenant_id, event_type, event_version, correlation_id, hop_count, payload, status, attempts, available_at, dispatched_at) \
             SELECT $1, 'resource.created', 1, uuidv7(), 0, $2, 'pending', 0, now(), NULL \
             FROM generate_series(1, 300)",
        )
        .bind(target.tenant_id.as_uuid())
        .bind(&payload)
        .execute(&superuser)
        .await?;
        sqlx::query(
            "INSERT INTO core.outbox_events \
             (tenant_id, event_type, event_version, correlation_id, hop_count, payload, status, attempts, available_at, dispatched_at) \
             SELECT $1, 'resource.created', 1, uuidv7(), 0, $2, 'dispatched', 1, now(), now() \
             FROM generate_series(1, 12000)",
        )
        .bind(decoy.tenant_id.as_uuid())
        .bind(&payload)
        .execute(&superuser)
        .await?;
        sqlx::query(
            "INSERT INTO core.outbox_events \
             (tenant_id, event_type, event_version, correlation_id, hop_count, payload, status, attempts, available_at, dispatched_at) \
             SELECT $1, 'receipt.indexed', 1, uuidv7(), 0, $2, 'dispatched', 1, now(), now() \
             FROM generate_series(1, 12000) AS g",
        )
        .bind(target.tenant_id.as_uuid())
        .bind(&payload)
        .execute(&superuser)
        .await?;
        sqlx::query(
            "INSERT INTO runtime.outbox_consumer_receipts (tenant_id, consumer_name, event_id) \
             SELECT tenant_id, 'explain.consumer', id FROM core.outbox_events \
             WHERE tenant_id = $1 AND event_type = 'receipt.indexed'",
        )
        .bind(target.tenant_id.as_uuid())
        .execute(&superuser)
        .await?;
        sqlx::query("ANALYZE core.outbox_events")
            .execute(&superuser)
            .await?;
        sqlx::query("ANALYZE runtime.outbox_consumer_receipts")
            .execute(&superuser)
            .await?;

        let claim_explain = format!(
            "EXPLAIN (ANALYZE, BUFFERS, FORMAT TEXT) \
             SELECT id::text, tenant_id::text, event_type, event_version, \
                    correlation_id::text, causation_id::text, hop_count, actor_principal_id::text, \
                    payload, status, attempts, available_at, dispatched_at, created_at \
             FROM core.outbox_events \
             WHERE tenant_id = '{}'::core.jixia_uuidv7 \
               AND status = 'pending' \
               AND available_at <= now() \
             ORDER BY available_at ASC, id ASC \
             LIMIT 50 \
             FOR UPDATE SKIP LOCKED",
            target.tenant_id.as_uuid()
        );
        let mut tx = app_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(target.tenant_id.as_uuid().to_string())
            .execute(&mut *tx)
            .await?;
        let claim_plan: Vec<(String,)> = sqlx::query_as(sqlx::AssertSqlSafe(claim_explain))
            .fetch_all(&mut *tx)
            .await?;
        tx.rollback().await?;
        let claim_plan_text = claim_plan
            .iter()
            .map(|(line,)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        println!("W3_EXPLAIN_CLAIM_PLAN\n{claim_plan_text}");
        assert!(
            !claim_plan_text.contains("Seq Scan on core.outbox_events"),
            "claim query must not sequentially scan outbox_events"
        );
        assert!(
            claim_plan_text.contains("outbox_events_tenant_status_available_idx"),
            "claim query must use the tenant status available index"
        );

        let receipt_event: String = sqlx::query_scalar(
            "SELECT id::text FROM core.outbox_events \
             WHERE tenant_id = $1 AND event_type = 'receipt.indexed' LIMIT 1",
        )
        .bind(target.tenant_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        let receipt_explain = format!(
            "EXPLAIN (ANALYZE, BUFFERS, FORMAT TEXT) \
             SELECT 1 FROM runtime.outbox_consumer_receipts \
             WHERE tenant_id = '{}'::uuid \
               AND consumer_name = 'explain.consumer' \
               AND event_id = '{receipt_event}'::uuid",
            target.tenant_id.as_uuid()
        );
        let mut tx = app_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(target.tenant_id.as_uuid().to_string())
            .execute(&mut *tx)
            .await?;
        let receipt_plan: Vec<(String,)> = sqlx::query_as(sqlx::AssertSqlSafe(receipt_explain))
            .fetch_all(&mut *tx)
            .await?;
        tx.rollback().await?;
        let receipt_plan_text = receipt_plan
            .iter()
            .map(|(line,)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        println!("W3_EXPLAIN_RECEIPT_PLAN\n{receipt_plan_text}");
        assert!(
            !receipt_plan_text.contains("Seq Scan on runtime.outbox_consumer_receipts"),
            "receipt lookup must not sequentially scan receipts"
        );
        assert!(
            receipt_plan_text.contains("outbox_consumer_receipts_pkey"),
            "receipt lookup must use the primary key index"
        );

        cleanup_events(&superuser, target.tenant_id).await?;
        cleanup_events(&superuser, decoy.tenant_id).await?;
        superuser.close().await;
        app_pool.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave3 outbox explain index test failed: {error}");
    }
}

#[test]
fn wave3_outbox_receipt_force_rls_mutation_gate() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let app_pool = connect_app(&env.app_url).await?;
        let seed_a = seed_tenant(&superuser).await?;
        let seed_b = seed_tenant(&superuser).await?;
        let event_b = insert_event(
            &superuser,
            SeedEvent::valid(seed_b.tenant_id, Some(seed_b.actor_id), "resource.created")?,
        )
        .await?;

        async fn cross_insert(
            app_pool: &PgPool,
            setting_tenant: TenantId,
            row_tenant: TenantId,
            event_id: EventId,
        ) -> Result<(), sqlx::Error> {
            let mut tx = app_pool.begin().await?;
            sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
                .bind(setting_tenant.as_uuid().to_string())
                .execute(&mut *tx)
                .await?;
            let result = sqlx::query(
                "INSERT INTO runtime.outbox_consumer_receipts (tenant_id, consumer_name, event_id) \
                 VALUES ($1, 'mutation.gate', $2)",
            )
            .bind(row_tenant.as_uuid())
            .bind(event_id.as_uuid())
            .execute(&mut *tx)
            .await
            .map(|_| ());
            let _ = tx.rollback().await;
            result
        }

        let baseline = cross_insert(&app_pool, seed_a.tenant_id, seed_b.tenant_id, event_b).await;
        assert!(matches!(
            &baseline,
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501")
        ));

        sqlx::query(
            "ALTER POLICY outbox_consumer_receipts_tenant_isolation \
             ON runtime.outbox_consumer_receipts WITH CHECK (true)",
        )
        .execute(&superuser)
        .await?;
        let mutated = cross_insert(&app_pool, seed_a.tenant_id, seed_b.tenant_id, event_b).await;

        sqlx::query(
            "ALTER POLICY outbox_consumer_receipts_tenant_isolation \
             ON runtime.outbox_consumer_receipts \
             USING (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid) \
             WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid)",
        )
        .execute(&superuser)
        .await?;
        let restored = cross_insert(&app_pool, seed_a.tenant_id, seed_b.tenant_id, event_b).await;

        assert!(
            mutated.is_ok(),
            "weakened policy should accept cross-tenant insert"
        );
        assert!(matches!(
            &restored,
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501")
        ));
        println!("W3_RECEIPT_RLS_MUTATION mutation_detected=true restored_fail_closed=true");

        cleanup_events(&superuser, seed_a.tenant_id).await?;
        cleanup_events(&superuser, seed_b.tenant_id).await?;
        superuser.close().await;
        app_pool.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave3 outbox receipt mutation gate failed: {error}");
    }
}

#[test]
fn wave3_outbox_run_forever_locked_due_row_does_not_busy_spin() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let seed = seed_tenant(&superuser).await?;
        let pools = Arc::new(DbPools::connect(&env.app_url, &env.app_url).await?);
        let transport = TestTransport::new();
        let event_id = insert_event(
            &superuser,
            SeedEvent::valid(seed.tenant_id, Some(seed.actor_id), "resource.created")?,
        )
        .await?;

        let lock_pool = PgPoolOptions::new()
            .max_connections(1)
            .connect(&env.migrator_url)
            .await?;
        let mut lock_tx = lock_pool.begin().await?;
        let locked: Option<uuid::Uuid> = sqlx::query_scalar(
            "SELECT id FROM core.outbox_events \
             WHERE tenant_id = $1::core.jixia_uuidv7 AND id = $2::core.jixia_uuidv7 \
             FOR UPDATE",
        )
        .bind(seed.tenant_id.as_uuid())
        .bind(event_id.as_uuid())
        .fetch_optional(&mut *lock_tx)
        .await?;
        assert!(locked.is_some(), "due event must be lockable");

        let policy = BackoffPolicy::new(5, 1000, 3_600_000)?;
        let drain = make_dispatcher(
            Arc::clone(&pools),
            Arc::new(TestTransport::new()),
            policy,
            50,
        )?;
        loop {
            let report = drain.run_once().await?;
            if report.delivered == 0 && report.retried == 0 && report.dead_lettered == 0 {
                break;
            }
        }

        let baseline_commits: i64 = sqlx::query_scalar(
            "SELECT xact_commit::bigint FROM pg_stat_database WHERE datname = current_database()",
        )
        .fetch_one(&superuser)
        .await?;
        let stop = Arc::new(AtomicBool::new(false));
        let dispatcher = Arc::new(make_dispatcher_with_timing(
            Arc::clone(&pools),
            Arc::new(transport.clone()),
            policy,
            50,
            Duration::from_millis(200),
            Duration::from_secs(3600),
        )?);
        let task_stop = Arc::clone(&stop);
        let task =
            sqlx::__rt::spawn(
                async move { dispatcher.run_forever(shutdown_future(task_stop)).await },
            );

        sqlx::__rt::sleep(Duration::from_millis(1200)).await;
        let after_commits: i64 = sqlx::query_scalar(
            "SELECT xact_commit::bigint FROM pg_stat_database WHERE datname = current_database()",
        )
        .fetch_one(&superuser)
        .await?;
        let commit_delta = after_commits - baseline_commits;
        println!("W3_SPIN_LOCKED_DUE_COMMIT_DELTA={commit_delta}");
        assert!(
            commit_delta <= 60,
            "run_forever busy-spun while due row was locked: xact_commit delta {commit_delta} in 1.2s with idle_wait=200ms"
        );
        assert!(
            !transport.delivered_ids().contains(&event_id),
            "locked due event must not be delivered before lock release"
        );

        lock_tx.rollback().await?;
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut delivered = false;
        while Instant::now() < deadline {
            if transport.delivered_ids().contains(&event_id) {
                delivered = true;
                break;
            }
            sqlx::__rt::sleep(Duration::from_millis(10)).await;
        }
        assert!(
            delivered,
            "event was not delivered promptly after lock release"
        );
        let state = event_state(&superuser, seed.tenant_id, event_id).await?;
        assert_eq!(state.status, "dispatched");
        assert_eq!(state.attempts, 1);

        stop.store(true, Ordering::SeqCst);
        task.await?;
        cleanup_events(&superuser, seed.tenant_id).await?;
        lock_pool.close().await;
        pools.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave3 outbox run_forever locked row spin test failed: {error}");
    }
}

#[test]
fn wave3_outbox_retention_not_starved_by_continuous_dispatch() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let seed = seed_tenant(&superuser).await?;
        let pools = Arc::new(DbPools::connect(&env.app_url, &env.app_url).await?);
        let old_dispatched = {
            let mut spec =
                SeedEvent::valid(seed.tenant_id, Some(seed.actor_id), "resource.created")?;
            spec.status = "dispatched";
            spec.attempts = 1;
            spec.dispatched_offset_secs =
                Some(-(f64::from(OUTBOX_DISPATCHED_RETENTION_DAYS as i32) * 86_400.0) - 86_400.0);
            insert_event(&superuser, spec).await?
        };
        sqlx::query(
            "INSERT INTO runtime.outbox_consumer_receipts (tenant_id, consumer_name, event_id) \
             VALUES ($1, 'retention.busy', $2)",
        )
        .bind(seed.tenant_id.as_uuid())
        .bind(old_dispatched.as_uuid())
        .execute(&superuser)
        .await?;
        let payload = serde_json::json!({
            "entity_type": "resource",
            "entity_id": "res_01900000-0000-7000-8000-000000000107",
            "operation": "created"
        });
        sqlx::query(
            "INSERT INTO core.outbox_events \
             (tenant_id, event_type, event_version, correlation_id, hop_count, payload, status, attempts, available_at) \
             SELECT $1, 'resource.created', 1, uuidv7(), 0, $2, 'pending', 0, now() \
             FROM generate_series(1, 4000)",
        )
        .bind(seed.tenant_id.as_uuid())
        .bind(&payload)
        .execute(&superuser)
        .await?;

        let delivered = Arc::new(AtomicUsize::new(0));
        let transport = SlowTransport {
            delivered: Arc::clone(&delivered),
            delay: Duration::from_millis(50),
        };
        let policy = BackoffPolicy::new(5, 1000, 3_600_000)?;
        let dispatcher = Arc::new(make_dispatcher_with_timing(
            Arc::clone(&pools),
            Arc::new(transport),
            policy,
            25,
            Duration::from_millis(50),
            Duration::from_secs(60),
        )?);
        let stop = Arc::new(AtomicBool::new(false));
        let started = Instant::now();
        let task_stop = Arc::clone(&stop);
        let task =
            sqlx::__rt::spawn(
                async move { dispatcher.run_forever(shutdown_future(task_stop)).await },
            );
        let deadline = Instant::now() + Duration::from_secs(70);
        let mut cleaned = false;
        while Instant::now() < deadline {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM core.outbox_events \
                 WHERE tenant_id = $1 AND id = $2)",
            )
            .bind(seed.tenant_id.as_uuid())
            .bind(old_dispatched.as_uuid())
            .fetch_one(&superuser)
            .await?;
            if !exists {
                cleaned = true;
                break;
            }
            sqlx::__rt::sleep(Duration::from_millis(100)).await;
        }
        let elapsed = started.elapsed();
        let delivered_at_cleanup = delivered.load(Ordering::SeqCst);
        let remaining_pending: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM core.outbox_events WHERE tenant_id = $1 AND status = 'pending'",
        )
        .bind(seed.tenant_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        stop.store(true, Ordering::SeqCst);
        task.await?;
        if !cleaned {
            return Err(format!(
                "retention cleanup starved under continuous dispatch: elapsed_ms={} delivered={delivered_at_cleanup} remaining_pending={remaining_pending}",
                elapsed.as_millis()
            )
            .into());
        }
        assert!(
            delivered_at_cleanup > 0,
            "workload must be continuously dispatching when retention runs"
        );
        assert!(
            remaining_pending > 0,
            "workload must still be busy when retention runs"
        );
        let old_receipts: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM runtime.outbox_consumer_receipts WHERE tenant_id = $1 AND event_id = $2",
        )
        .bind(seed.tenant_id.as_uuid())
        .bind(old_dispatched.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(
            old_receipts, 0,
            "retention must delete the old event receipt"
        );
        println!(
            "W3_RETENTION_BUSY_NO_STARVATION elapsed_ms={} delivered={} remaining_pending={}",
            elapsed.as_millis(),
            delivered_at_cleanup,
            remaining_pending
        );
        cleanup_events(&superuser, seed.tenant_id).await?;
        pools.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave3 outbox retention busy starvation test failed: {error}");
    }
}

#[test]
fn wave4_dispatcher_partial_tenant_failure_does_not_starve_healthy_tenant() {
    let Some(env) = support::load() else {
        return;
    };
    let _guard = serial_guard();
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = connect_superuser(&env.migrator_url).await?;
        let bad = seed_tenant(&superuser).await?;
        let healthy = seed_tenant(&superuser).await?;
        let bad_event = insert_event(
            &superuser,
            SeedEvent::valid(bad.tenant_id, Some(bad.actor_id), "resource.created")?,
        )
        .await?;
        let mut healthy_events = Vec::new();
        for _ in 0..8 {
            healthy_events.push(
                insert_event(
                    &superuser,
                    SeedEvent::valid(
                        healthy.tenant_id,
                        Some(healthy.actor_id),
                        "resource.created",
                    )?,
                )
                .await?,
            );
        }
        let failure_function = format!(
            "CREATE OR REPLACE FUNCTION runtime.wave4_injected_outbox_failure() \
             RETURNS trigger LANGUAGE plpgsql AS $$ \
             BEGIN \
               IF OLD.tenant_id = '{}' THEN \
                 RAISE EXCEPTION 'injected outbox failure' USING ERRCODE = '40001'; \
               END IF; \
               RETURN NEW; \
             END; $$",
            bad.tenant_id.as_uuid()
        );
        sqlx::query(sqlx::AssertSqlSafe(failure_function))
            .execute(&superuser)
            .await?;
        sqlx::query(
            "CREATE TRIGGER wave4_injected_outbox_failure \
             BEFORE UPDATE ON core.outbox_events \
             FOR EACH ROW EXECUTE FUNCTION runtime.wave4_injected_outbox_failure()",
        )
        .execute(&superuser)
        .await?;

        let pools = Arc::new(DbPools::connect(&env.app_url, &env.app_url).await?);
        let transport = TestTransport::new();
        let policy = BackoffPolicy::new(5, 100, 3_600_000)?;
        let dispatcher = Arc::new(make_dispatcher_with_timing(
            Arc::clone(&pools),
            Arc::new(transport.clone()),
            policy,
            1,
            Duration::from_millis(50),
            Duration::from_secs(3600),
        )?);
        let stop = Arc::new(AtomicBool::new(false));
        let task_stop = Arc::clone(&stop);
        let started = Instant::now();
        let task =
            sqlx::__rt::spawn(
                async move { dispatcher.run_forever(shutdown_future(task_stop)).await },
            );
        let deadline = started + Duration::from_secs(5);
        let mut all_delivered = false;
        while Instant::now() < deadline {
            let counts = transport.delivered_counts();
            if healthy_events
                .iter()
                .all(|event_id| counts.get(event_id).copied() == Some(1))
            {
                all_delivered = true;
                break;
            }
            sqlx::__rt::yield_now().await;
        }
        let elapsed = started.elapsed();
        stop.store(true, Ordering::SeqCst);
        let run_result = task.await;
        sqlx::query("DROP TRIGGER wave4_injected_outbox_failure ON core.outbox_events")
            .execute(&superuser)
            .await?;
        sqlx::query("DROP FUNCTION runtime.wave4_injected_outbox_failure()")
            .execute(&superuser)
            .await?;
        cleanup_events(&superuser, bad.tenant_id).await?;
        cleanup_events(&superuser, healthy.tenant_id).await?;
        pools.close().await;
        superuser.close().await;

        run_result?;
        assert!(
            all_delivered,
            "healthy tenant events were starved by a failing tenant: elapsed_ms={}",
            elapsed.as_millis()
        );
        assert!(
            elapsed < Duration::from_secs(5),
            "partial dispatch failures must use a short capped backoff, elapsed_ms={}",
            elapsed.as_millis()
        );
        println!(
            "W4_DISPATCH_PARTIAL_TENANT_ISOLATION healthy_events=8 failed_tenants=1 elapsed_ms={}",
            elapsed.as_millis()
        );
        let _ = bad_event;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave4 dispatcher partial tenant failure test failed: {error}");
    }
}

#[test]
fn wave4_dispatcher_retention_backoff_is_independent_from_dispatch_success() {
    use jixia_kernel::outbox::dispatcher::{DispatchRoundSignal, DispatcherBackoffState};

    let policy = match BackoffPolicy::new(5, 100, 1_000) {
        Ok(value) => value,
        Err(error) => panic!("valid backoff policy rejected: {error}"),
    };
    let idle = Duration::from_millis(50);
    let mut state = DispatcherBackoffState::new();
    let first = state.on_retention_outcome(false, &policy);
    let second = state.on_retention_outcome(false, &policy);
    let third = state.on_retention_outcome(false, &policy);
    assert_eq!(first, Some(Duration::from_millis(100)));
    assert_eq!(second, Some(Duration::from_millis(200)));
    assert_eq!(third, Some(Duration::from_millis(400)));
    assert_eq!(state.retention_error_streak(), 3);

    assert_eq!(
        state.on_dispatch_outcome(DispatchRoundSignal::FullSuccess, &policy, idle),
        None
    );
    assert_eq!(state.dispatch_error_streak(), 0);
    assert_eq!(
        state.retention_error_streak(),
        3,
        "healthy dispatch must not reset retention failure backoff"
    );
    assert_eq!(
        state.on_retention_outcome(false, &policy),
        Some(Duration::from_millis(800))
    );
    assert_eq!(
        state.on_retention_outcome(false, &policy),
        Some(Duration::from_millis(1_000))
    );
    assert_eq!(
        state.on_clock_outcome(false, &policy),
        Some(Duration::from_millis(100)),
        "clock failures use their own streak"
    );
    assert_eq!(state.clock_error_streak(), 1);
    assert_eq!(state.retention_error_streak(), 5);
    assert_eq!(
        state.on_dispatch_outcome(DispatchRoundSignal::PartialProgress, &policy, idle),
        Some(idle)
    );
    assert_eq!(state.dispatch_error_streak(), 0);
    assert_eq!(state.retention_error_streak(), 5);
    assert_eq!(state.clock_error_streak(), 1);
    assert_eq!(state.on_retention_outcome(true, &policy), None);
    assert_eq!(state.retention_error_streak(), 0);
    assert_eq!(state.on_clock_outcome(true, &policy), None);
    assert_eq!(state.clock_error_streak(), 0);
    println!(
        "W4_RETENTION_BACKOFF_INDEPENDENT retention_delays_ms=100,200,400,800,1000 dispatch_reset=false clock_streak_independent=true"
    );
}
