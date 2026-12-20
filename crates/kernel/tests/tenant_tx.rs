mod support;

use jixia_contracts::{
    AuditLogId, CredentialId, DelegationGrantId, EventId, MembershipId, OrganizationId,
    PermissionId, PrincipalId, PrincipalKind, RoleAssignmentId, RoleId, SpaceConfigId, SpaceId,
    SpacePolicyId, TenantId, UuidString,
};
use jixia_kernel::{
    insert_space, run_migrations, visible_row_counts, DbPools, KernelError, NewSpace, PgTenantTx,
    MAIN_POOL_MAX_CONNECTIONS,
};
use jixia_kernel_boundary::{AuditChannel, AuditRecord, DeniedAudit, TenantContext};
use sqlx::postgres::PgPoolOptions;
use sqlx::{AssertSqlSafe, PgPool};
use std::error::Error;
use std::time::Duration;

type TestResult = Result<(), Box<dyn Error>>;

#[derive(Clone, Copy)]
struct TenantFixture {
    tenant_id: TenantId,
    human_principal_id: PrincipalId,
    organization_id: OrganizationId,
    event_id: EventId,
}

#[derive(Debug)]
enum ProbeOutcome {
    CrossTenantDenied,
    Committed(SpaceId, TenantId),
    RolledBack(SpaceId),
    Dropped(SpaceId),
}

async fn superuser_pool(url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new().max_connections(4).connect(url).await
}

async fn seed_tenant_fixture(
    superuser: &PgPool,
    tenant_id: TenantId,
) -> Result<TenantFixture, Box<dyn Error>> {
    let suffix = tenant_id.as_uuid().to_string();
    let human = PrincipalId::new_v7(PrincipalKind::Human);
    let agent = PrincipalId::new_v7(PrincipalKind::Agent);
    let organization = OrganizationId::new_v7();
    let credential = CredentialId::new_v7();
    let organization_membership = MembershipId::new_v7();
    let space = SpaceId::new_v7();
    let space_membership = MembershipId::new_v7();
    let policy = SpacePolicyId::new_v7();
    let configuration = SpaceConfigId::new_v7();
    let role = RoleId::new_v7();
    let permission = PermissionId::new_v7();
    let role_assignment = RoleAssignmentId::new_v7();
    let delegation = DelegationGrantId::new_v7();
    let resource = jixia_contracts::ResourceId::new_v7();
    let audit = AuditLogId::new_v7();
    let event = EventId::new_v7();
    let correlation = UuidString::new_v7();
    let auth_session_id = UuidString::new_v7();

    let mut tx = superuser.begin().await?;
    sqlx::query("INSERT INTO core.tenants (id, slug, name) VALUES ($1, $2, $3)")
        .bind(tenant_id.as_uuid())
        .bind(format!("tenant-{suffix}"))
        .bind(format!("Tenant {suffix}"))
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO core.principals (id, tenant_id, kind, email, display_name) \
         VALUES ($1, $2, 'human', $3, $4)",
    )
    .bind(human.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(format!("human-{suffix}@example.test"))
    .bind("Fixture Human")
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.principals (id, tenant_id, kind, email, display_name) \
         VALUES ($1, $2, 'agent', $3, $4)",
    )
    .bind(agent.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(format!("agent-{suffix}@example.test"))
    .bind("Fixture Agent")
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.organizations \
         (id, tenant_id, organization_kind, owner_principal_id, slug, name) \
         VALUES ($1, $2, 'personal', $3, $4, $5)",
    )
    .bind(organization.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(human.as_uuid())
    .bind(format!("personal-{suffix}"))
    .bind("Fixture Personal")
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.principal_credentials \
         (id, tenant_id, principal_id, credential_kind, secret_hash) \
         VALUES ($1, $2, $3, 'password', '$argon2id$fixture')",
    )
    .bind(credential.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(human.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.organization_memberships \
         (id, tenant_id, organization_id, principal_id, member_role, status) \
         VALUES ($1, $2, $3, $4, 'owner', 'active')",
    )
    .bind(organization_membership.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(organization.as_uuid())
    .bind(human.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.spaces \
         (id, tenant_id, organization_id, slug, name, visibility, status) \
         VALUES ($1, $2, $3, $4, 'Fixture Space', 'organization', 'active')",
    )
    .bind(space.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(organization.as_uuid())
    .bind(format!("space-{suffix}"))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.space_memberships \
         (id, tenant_id, space_id, organization_id, principal_id, status) \
         VALUES ($1, $2, $3, $4, $5, 'active')",
    )
    .bind(space_membership.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(space.as_uuid())
    .bind(organization.as_uuid())
    .bind(human.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.space_policies \
         (id, tenant_id, space_id, effect, principal_id, principal_kind, capability_id) \
         VALUES ($1, $2, $3, 'allow', $4, 'human', 'space.content.read')",
    )
    .bind(policy.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(space.as_uuid())
    .bind(human.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.space_configurations \
         (id, tenant_id, space_id, version, require_approval_for_high_risk, allow_agent_autonomy) \
         VALUES ($1, $2, $3, 1, true, false)",
    )
    .bind(configuration.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(space.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.roles \
         (id, tenant_id, scope_kind, organization_id, space_id, name, description) \
         VALUES ($1, $2, 'tenant', NULL, NULL, 'Tenant Admin', NULL)",
    )
    .bind(role.as_uuid())
    .bind(tenant_id.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.permissions (id, tenant_id, capability_id, risk_level, description) \
         VALUES ($1, $2, 'space.content.read', 'low', 'Fixture permission')",
    )
    .bind(permission.as_uuid())
    .bind(tenant_id.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.role_permissions (tenant_id, role_id, permission_id) VALUES ($1, $2, $3)",
    )
    .bind(tenant_id.as_uuid())
    .bind(role.as_uuid())
    .bind(permission.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.principal_role_assignments \
         (id, tenant_id, principal_id, role_id, scope_kind, organization_id, space_id) \
         VALUES ($1, $2, $3, $4, 'tenant', NULL, NULL)",
    )
    .bind(role_assignment.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(human.as_uuid())
    .bind(role.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.delegation_grants \
         (id, tenant_id, delegator_principal_id, delegate_principal_id, capabilities, max_depth, status, expires_at) \
         VALUES ($1, $2, $3, $4, ARRAY['space.content.read'], 1, 'active', now() + interval '30 days')",
    )
    .bind(delegation.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(human.as_uuid())
    .bind(agent.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.resources \
         (id, tenant_id, resource_kind, resource_scope, organization_id, space_id, display_name, status) \
         VALUES ($1, $2, 'document', 'space', $3, $4, 'Fixture Resource', 'active')",
    )
    .bind(resource.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(organization.as_uuid())
    .bind(space.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.audit_logs \
         (id, tenant_id, actor_principal_id, action, resource_kind, resource_id, decision, reason_code, correlation_id) \
         VALUES ($1, $2, $3, 'space.read', 'document', $4, 'allow', 'authz.allow', $5)",
    )
    .bind(audit.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(human.as_uuid())
    .bind(resource.as_uuid())
    .bind(correlation.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.outbox_events \
         (id, tenant_id, event_type, event_version, correlation_id, hop_count, actor_principal_id, payload) \
         VALUES ($1, $2, 'space.updated', 1, $3, 0, $4, '{\"entity_type\":\"space\",\"operation\":\"updated\"}'::jsonb)",
    )
    .bind(event.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(correlation.as_uuid())
    .bind(human.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO runtime.auth_sessions \
         (id, tenant_id, principal_id, token_hash, expires_at) \
         VALUES ($1, $2, $3, $4, now() + interval '30 days')",
    )
    .bind(auth_session_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(human.as_uuid())
    .bind(vec![0x5a_u8; 32])
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO runtime.idempotency_keys \
         (scope_key, http_method, route_template, idempotency_key, tenant_id, request_sha256, status_code, response_body, expires_at) \
         VALUES ($1, 'POST', '/api/v1/spaces', $2, $3, $4, 201, '{}'::jsonb, now() + interval '1 day')",
    )
    .bind(tenant_id.to_external())
    .bind(format!("probe-{suffix}"))
    .bind(tenant_id.as_uuid())
    .bind(vec![0x3c_u8; 32])
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(TenantFixture {
        tenant_id,
        human_principal_id: human,
        organization_id: organization,
        event_id: event,
    })
}

async fn seed_system_idempotency_key(superuser: &PgPool) -> TestResult {
    sqlx::query(
        "INSERT INTO runtime.idempotency_keys \
         (scope_key, http_method, route_template, idempotency_key, request_sha256, status_code, response_body, expires_at) \
         VALUES ('system', 'POST', '/api/v1/system/tenants', 'system-probe', $1, 201, '{}'::jsonb, now() + interval '1 day') \
         ON CONFLICT (scope_key, http_method, route_template, idempotency_key) DO NOTHING",
    )
    .bind(vec![0x7e_u8; 32])
    .execute(superuser)
    .await?;
    Ok(())
}

fn assert_fixture_counts(counts: &jixia_kernel::VisibleRowCounts) {
    for table in jixia_kernel::CORE_TABLES {
        let expected = if table == "principals" { 2 } else { 1 };
        assert_eq!(
            counts.get(table),
            Some(expected),
            "unexpected visible count for core.{table}"
        );
    }
    assert_eq!(counts.get("auth_sessions"), Some(1));
    assert_eq!(counts.get("idempotency_keys"), Some(1));
    assert_eq!(counts.get("approval_requests"), Some(0));
    assert_eq!(counts.get("outbox_consumer_receipts"), Some(0));
    assert_eq!(counts.entries().len(), 21);
}

fn assert_fixture_counts_with_spaces(counts: &jixia_kernel::VisibleRowCounts, spaces: i64) {
    for table in jixia_kernel::CORE_TABLES {
        let expected = if table == "principals" {
            2
        } else if table == "spaces" {
            spaces
        } else {
            1
        };
        assert_eq!(
            counts.get(table),
            Some(expected),
            "unexpected visible count for core.{table}"
        );
    }
    assert_eq!(counts.get("auth_sessions"), Some(1));
    assert_eq!(counts.get("idempotency_keys"), Some(1));
    assert_eq!(counts.get("approval_requests"), Some(0));
    assert_eq!(counts.get("outbox_consumer_receipts"), Some(0));
    assert_eq!(counts.entries().len(), 21);
}

fn assert_probe_counts(counts: &jixia_kernel::VisibleRowCounts) {
    for table in jixia_kernel::CORE_TABLES {
        if table == "spaces" {
            assert!(
                counts.get(table).is_some_and(|count| count >= 1),
                "visible spaces must include the seeded fixture space"
            );
        } else {
            let expected = if table == "principals" { 2 } else { 1 };
            assert_eq!(
                counts.get(table),
                Some(expected),
                "unexpected visible count for core.{table}"
            );
        }
    }
    assert_eq!(counts.get("auth_sessions"), Some(1));
    assert_eq!(counts.get("idempotency_keys"), Some(1));
    assert_eq!(counts.get("approval_requests"), Some(0));
    assert_eq!(counts.get("outbox_consumer_receipts"), Some(0));
    assert_eq!(counts.entries().len(), 21);
}

async fn raw_app_pool(app_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(2)
        .connect(app_url)
        .await
}

#[test]
fn concurrent_cross_tenant_probes_report_zero_leakage() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = superuser_pool(&env.migrator_url).await?;
        seed_system_idempotency_key(&superuser).await?;
        let fixture_a = seed_tenant_fixture(&superuser, TenantId::new_v7()).await?;
        let fixture_b = seed_tenant_fixture(&superuser, TenantId::new_v7()).await?;
        let pools = std::sync::Arc::new(DbPools::connect(&env.app_url, &env.app_url).await?);

        let mut handles = Vec::with_capacity(1000);
        for index in 0..1000usize {
            let pools = std::sync::Arc::clone(&pools);
            let (current, foreign) = if index % 2 == 0 {
                (fixture_a, fixture_b)
            } else {
                (fixture_b, fixture_a)
            };
            handles.push(sqlx::__rt::spawn(async move {
                let context = TenantContext::new(current.tenant_id, current.human_principal_id);
                let mut tx = PgTenantTx::begin(&pools, context).await?;
                let counts = visible_row_counts(&mut tx).await?;
                assert_probe_counts(&counts);
                match index % 4 {
                    0 => {
                        let space_id = SpaceId::new_v7();
                        let slug = format!("cross-{index}-{}", space_id.as_uuid());
                        let result = insert_space(
                            &mut tx,
                            &NewSpace {
                                id: space_id,
                                tenant_id: foreign.tenant_id,
                                organization_id: foreign.organization_id,
                                slug: &slug,
                                name: "Cross Tenant Probe",
                            },
                        )
                        .await;
                        match result {
                            Err(error) if error.is_insufficient_privilege() => {}
                            Err(error) => return Err(error),
                            Ok(()) => {
                                return Err(KernelError::InvalidConfiguration(
                                    "cross-tenant insert was accepted".to_owned(),
                                ))
                            }
                        }
                        tx.rollback().await?;
                        Ok::<ProbeOutcome, KernelError>(ProbeOutcome::CrossTenantDenied)
                    }
                    1 => {
                        let space_id = SpaceId::new_v7();
                        let slug = format!("commit-{index}-{}", space_id.as_uuid());
                        insert_space(
                            &mut tx,
                            &NewSpace {
                                id: space_id,
                                tenant_id: current.tenant_id,
                                organization_id: current.organization_id,
                                slug: &slug,
                                name: "Committed Probe",
                            },
                        )
                        .await?;
                        tx.commit().await?;
                        Ok(ProbeOutcome::Committed(space_id, current.tenant_id))
                    }
                    2 => {
                        let space_id = SpaceId::new_v7();
                        let slug = format!("rollback-{index}-{}", space_id.as_uuid());
                        insert_space(
                            &mut tx,
                            &NewSpace {
                                id: space_id,
                                tenant_id: current.tenant_id,
                                organization_id: current.organization_id,
                                slug: &slug,
                                name: "Rolled Back Probe",
                            },
                        )
                        .await?;
                        tx.rollback().await?;
                        Ok(ProbeOutcome::RolledBack(space_id))
                    }
                    _ => {
                        let space_id = SpaceId::new_v7();
                        let slug = format!("drop-{index}-{}", space_id.as_uuid());
                        insert_space(
                            &mut tx,
                            &NewSpace {
                                id: space_id,
                                tenant_id: current.tenant_id,
                                organization_id: current.organization_id,
                                slug: &slug,
                                name: "Dropped Probe",
                            },
                        )
                        .await?;
                        drop(tx);
                        Ok(ProbeOutcome::Dropped(space_id))
                    }
                }
            }));
        }

        let mut outcomes = Vec::with_capacity(1000);
        for handle in handles {
            outcomes.push(handle.await?);
        }
        assert!(!pools.main_pool_has_tenant_residue().await?);

        let mut committed = Vec::new();
        let mut rolled_back = Vec::new();
        let mut dropped = Vec::new();
        let mut denied = 0usize;
        let mut committed_a = 0i64;
        let mut committed_b = 0i64;
        for outcome in outcomes {
            match outcome {
                ProbeOutcome::CrossTenantDenied => denied += 1,
                ProbeOutcome::Committed(id, tenant_id) => {
                    if tenant_id == fixture_a.tenant_id {
                        committed_a += 1;
                    } else {
                        committed_b += 1;
                    }
                    committed.push(id);
                }
                ProbeOutcome::RolledBack(id) => rolled_back.push(id),
                ProbeOutcome::Dropped(id) => dropped.push(id),
            }
        }
        assert_eq!(denied, 250);
        assert_eq!(committed.len(), 250);
        assert_eq!(rolled_back.len(), 250);
        assert_eq!(dropped.len(), 250);

        for id in committed {
            let count: i64 = sqlx::query_scalar("SELECT count(*) FROM core.spaces WHERE id = $1")
                .bind(id.as_uuid())
                .fetch_one(&superuser)
                .await?;
            assert_eq!(count, 1, "committed probe space must exist");
        }
        for id in rolled_back.into_iter().chain(dropped) {
            let count: i64 = sqlx::query_scalar("SELECT count(*) FROM core.spaces WHERE id = $1")
                .bind(id.as_uuid())
                .fetch_one(&superuser)
                .await?;
            assert_eq!(
                count, 0,
                "rolled back or dropped probe space must not exist"
            );
        }
        for (fixture, committed_count) in [(fixture_a, committed_a), (fixture_b, committed_b)] {
            let context = TenantContext::new(fixture.tenant_id, fixture.human_principal_id);
            let mut tx = PgTenantTx::begin(&pools, context).await?;
            let counts = visible_row_counts(&mut tx).await?;
            assert_eq!(counts.get("spaces"), Some(1 + committed_count));
            assert_fixture_counts_with_spaces(&counts, 1 + committed_count);
            tx.rollback().await?;
        }

        pools.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("concurrent tenant probe failed: {error}");
    }
}

#[test]
fn main_pool_saturation_does_not_block_denied_audit_sink() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = superuser_pool(&env.migrator_url).await?;
        let fixture = seed_tenant_fixture(&superuser, TenantId::new_v7()).await?;
        let pools = DbPools::connect(&env.app_url, &env.app_url).await?;

        let mut guards = Vec::with_capacity(MAIN_POOL_MAX_CONNECTIONS as usize);
        for _ in 0..MAIN_POOL_MAX_CONNECTIONS {
            guards.push(pools.begin_main_tx().await?);
        }

        let record = AuditRecord {
            action: "space.updated".to_owned(),
            reason_code: "authz.explicit_deny".to_owned(),
            correlation_id: UuidString::new_v7(),
        };
        let channel = AuditChannel::<DeniedAudit>::denied(record);
        let sink = pools.denied_audit_sink();
        let audit_id = match sqlx::__rt::timeout(
            Duration::from_secs(5),
            sink.persist_denied(fixture.tenant_id, channel),
        )
        .await
        {
            Ok(result) => result?,
            Err(_) => {
                return Err("denied audit sink timed out while main pool was saturated".into())
            }
        };

        let row: Option<(String, String)> =
            sqlx::query_as("SELECT decision, reason_code FROM core.audit_logs WHERE id = $1")
                .bind(audit_id.as_uuid())
                .fetch_optional(&superuser)
                .await?;
        assert_eq!(
            row,
            Some(("deny".to_owned(), "authz.explicit_deny".to_owned()))
        );

        for guard in guards {
            guard.rollback().await?;
        }
        pools.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("main pool saturation probe failed: {error}");
    }
}

#[test]
fn connect_rejects_superuser_bypassrls_and_nologin_roles() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        match DbPools::connect(&env.migrator_url, &env.app_url).await {
            Err(KernelError::RolePolicyViolation { .. }) => {}
            Err(error) => return Err(format!("unexpected main pool error: {error}").into()),
            Ok(_) => return Err("superuser main pool must be rejected".into()),
        }
        match DbPools::connect(&env.app_url, &env.migrator_url).await {
            Err(KernelError::RolePolicyViolation { .. }) => {}
            Err(error) => return Err(format!("unexpected audit pool error: {error}").into()),
            Ok(_) => return Err("superuser audit pool must be rejected".into()),
        }

        let superuser = superuser_pool(&env.migrator_url).await?;
        let role_suffix = UuidString::new_v7().as_uuid().to_string().replace('-', "");
        let bypass_role = format!("jixia_bypass_{role_suffix}");
        let create_role = format!(
            "CREATE ROLE {bypass_role} NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS LOGIN PASSWORD 'bypass_probe'"
        );
        sqlx::query(AssertSqlSafe(create_role))
            .execute(&superuser)
            .await?;
        let bypass_url = replace_url_credentials(&env.app_url, &bypass_role, "bypass_probe");
        match DbPools::connect(&bypass_url, &env.app_url).await {
            Err(KernelError::RolePolicyViolation { .. }) => {}
            Err(error) => {
                let _ = drop_role(&superuser, &bypass_role).await;
                return Err(format!("unexpected bypass pool error: {error}").into());
            }
            Ok(_) => {
                let _ = drop_role(&superuser, &bypass_role).await;
                return Err("BYPASSRLS role must be rejected".into());
            }
        }
        drop_role(&superuser, &bypass_role).await?;

        let auth_lookup_login_url =
            replace_url_credentials(&env.app_url, "jixia_auth_lookup", "not_allowed");
        if let Ok(pool) = PgPoolOptions::new()
            .max_connections(1)
            .connect(&auth_lookup_login_url)
            .await
        {
            pool.close().await;
            return Err("jixia_auth_lookup must not be able to log in".into());
        }
        let can_login: bool = sqlx::query_scalar(
            "SELECT rolcanlogin FROM pg_roles WHERE rolname = 'jixia_auth_lookup'",
        )
        .fetch_one(&superuser)
        .await?;
        assert!(!can_login);
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("role policy probe failed: {error}");
    }
}

#[test]
fn auth_lookup_functions_and_direct_tenant_select_are_least_privilege() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = superuser_pool(&env.migrator_url).await?;
        let fixture = seed_tenant_fixture(&superuser, TenantId::new_v7()).await?;
        let slug_text = format!("tenant-{}", fixture.tenant_id.as_uuid());
        let app_pool = raw_app_pool(&env.app_url).await?;

        let direct_tenant_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM core.tenants")
            .fetch_one(&app_pool)
            .await?;
        assert_eq!(
            direct_tenant_rows, 0,
            "jixia_app direct core.tenants access must fail closed"
        );

        let by_slug: Option<(String, String, String, String, bool)> = sqlx::query_as(
            "SELECT id::text, slug, name, status, allow_self_registration \
             FROM core.lookup_tenant_by_slug($1)",
        )
        .bind(&slug_text)
        .fetch_optional(&app_pool)
        .await?;
        let expected = Some((
            fixture.tenant_id.as_uuid().to_string(),
            slug_text.clone(),
            format!("Tenant {}", fixture.tenant_id.as_uuid()),
            "active".to_owned(),
            false,
        ));
        assert_eq!(by_slug, expected);

        let by_id: Option<(String, String, String, String, bool)> = sqlx::query_as(
            "SELECT id::text, slug, name, status, allow_self_registration \
             FROM core.lookup_tenant_by_id($1::uuid)",
        )
        .bind(fixture.tenant_id.as_uuid())
        .fetch_optional(&app_pool)
        .await?;
        assert_eq!(by_id, expected);

        let missing: Option<(String,)> =
            sqlx::query_as("SELECT id::text FROM core.lookup_tenant_by_slug('missing-tenant')")
                .fetch_optional(&app_pool)
                .await?;
        assert!(missing.is_none());

        let foreign_tenant_id = TenantId::new_v7();
        let missing_id: Option<(String,)> =
            sqlx::query_as("SELECT id::text FROM core.lookup_tenant_by_id($1::uuid)")
                .bind(foreign_tenant_id.as_uuid())
                .fetch_optional(&app_pool)
                .await?;
        assert!(missing_id.is_none());

        let pools = DbPools::connect(&env.app_url, &env.app_url).await?;
        let slug = jixia_contracts::Slug::parse(&slug_text)?;
        let lookup_slug = jixia_kernel::lookup_tenant_by_slug(&pools, &slug).await?;
        assert_eq!(
            lookup_slug.as_ref().map(|record| record.id),
            Some(fixture.tenant_id)
        );
        let lookup_id = jixia_kernel::lookup_tenant_by_id(&pools, fixture.tenant_id).await?;
        assert_eq!(
            lookup_id.as_ref().map(|record| record.id),
            Some(fixture.tenant_id)
        );

        pools.close().await;
        app_pool.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("auth lookup probe failed: {error}");
    }
}

#[test]
fn runtime_idempotency_and_auth_sessions_enforce_bidirectional_isolation() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = superuser_pool(&env.migrator_url).await?;
        seed_system_idempotency_key(&superuser).await?;
        let fixture_a = seed_tenant_fixture(&superuser, TenantId::new_v7()).await?;
        let fixture_b = seed_tenant_fixture(&superuser, TenantId::new_v7()).await?;
        let pools = DbPools::connect(&env.app_url, &env.app_url).await?;

        for fixture in [fixture_a, fixture_b] {
            let context = TenantContext::new(fixture.tenant_id, fixture.human_principal_id);
            let mut tx = PgTenantTx::begin(&pools, context).await?;
            let counts = visible_row_counts(&mut tx).await?;
            assert_fixture_counts(&counts);
            tx.rollback().await?;
        }
        pools.close().await;

        let app_pool = raw_app_pool(&env.app_url).await?;
        let mut system_tx = app_pool.begin().await?;
        let system_visible: (i64, i64, i64) = sqlx::query_as(
            "SELECT count(*), \
                    count(*) FILTER (WHERE tenant_id IS NOT NULL), \
                    count(*) FILTER (WHERE scope_key = 'system') \
             FROM runtime.idempotency_keys",
        )
        .fetch_one(&mut *system_tx)
        .await?;
        assert_eq!(system_visible, (1, 0, 1));
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(fixture_a.tenant_id.as_uuid().to_string())
            .execute(&mut *system_tx)
            .await?;
        let tenant_a_visible: (i64, i64, i64) = sqlx::query_as(
            "SELECT count(*), \
                    count(*) FILTER (WHERE tenant_id IS NULL), \
                    count(*) FILTER (WHERE tenant_id = $1) \
             FROM runtime.idempotency_keys",
        )
        .bind(fixture_a.tenant_id.as_uuid())
        .fetch_one(&mut *system_tx)
        .await?;
        assert_eq!(tenant_a_visible, (1, 0, 1));
        system_tx.rollback().await?;

        let mut cross_tx = app_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(fixture_a.tenant_id.as_uuid().to_string())
            .execute(&mut *cross_tx)
            .await?;
        let cross_insert = sqlx::query(
            "INSERT INTO runtime.idempotency_keys \
             (scope_key, http_method, route_template, idempotency_key, tenant_id, request_sha256, status_code, response_body, expires_at) \
             VALUES ($1, 'POST', '/api/v1/spaces', 'cross-tenant-idempotency', $2, $3, 201, '{}'::jsonb, now() + interval '1 day')",
        )
        .bind(fixture_b.tenant_id.to_external())
        .bind(fixture_b.tenant_id.as_uuid())
        .bind(vec![0x11_u8; 32])
        .execute(&mut *cross_tx)
        .await;
        match cross_insert {
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501") => {}
            Err(error) => {
                return Err(format!("unexpected cross-tenant idempotency error: {error}").into())
            }
            Ok(_) => return Err("cross-tenant idempotency insert must be rejected".into()),
        }
        cross_tx.rollback().await?;

        let mut session_tx = app_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(fixture_a.tenant_id.as_uuid().to_string())
            .execute(&mut *session_tx)
            .await?;
        let sessions_a: i64 = sqlx::query_scalar("SELECT count(*) FROM runtime.auth_sessions")
            .fetch_one(&mut *session_tx)
            .await?;
        assert_eq!(sessions_a, 1);
        let cross_session = sqlx::query(
            "INSERT INTO runtime.auth_sessions (id, tenant_id, principal_id, token_hash, expires_at) \
             VALUES ($1, $2, $3, $4, now() + interval '1 day')",
        )
        .bind(UuidString::new_v7().as_uuid())
        .bind(fixture_b.tenant_id.as_uuid())
        .bind(fixture_b.human_principal_id.as_uuid())
        .bind(vec![0x22_u8; 32])
        .execute(&mut *session_tx)
        .await;
        match cross_session {
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501") => {}
            Err(error) => {
                return Err(format!("unexpected cross-tenant session error: {error}").into())
            }
            Ok(_) => return Err("cross-tenant session insert must be rejected".into()),
        }
        session_tx.rollback().await?;

        let delete_session = sqlx::query("DELETE FROM runtime.auth_sessions")
            .execute(&app_pool)
            .await;
        match delete_session {
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501") => {}
            Err(error) => return Err(format!("unexpected session delete error: {error}").into()),
            Ok(_) => return Err("jixia_app must not delete auth_sessions".into()),
        }

        app_pool.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("runtime isolation probe failed: {error}");
    }
}

#[test]
fn fail_closed_context_returns_zero_rows_and_rejects_writes() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = superuser_pool(&env.migrator_url).await?;
        let fixture = seed_tenant_fixture(&superuser, TenantId::new_v7()).await?;
        let app_pool = raw_app_pool(&env.app_url).await?;

        for setting in [None, Some("")] {
            let mut tx = app_pool.begin().await?;
            if let Some(value) = setting {
                sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
                    .bind(value)
                    .execute(&mut *tx)
                    .await?;
            }
            let mut sql = String::new();
            for (index, table) in jixia_kernel::CORE_TABLES.iter().enumerate() {
                if index > 0 {
                    sql.push_str(" UNION ALL ");
                }
                sql.push_str(&format!(
                    "SELECT '{table}'::text AS table_name, count(*)::bigint AS row_count FROM core.{table}"
                ));
            }
            let core_counts: Vec<(String, i64)> = sqlx::query_as(AssertSqlSafe(sql))
                .fetch_all(&mut *tx)
                .await?;
            for (table, count) in core_counts {
                assert_eq!(
                    count, 0,
                    "core.{table} must fail closed for setting {setting:?}"
                );
            }
            let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM runtime.auth_sessions")
                .fetch_one(&mut *tx)
                .await?;
            assert_eq!(sessions, 0);
            let receipts: i64 =
                sqlx::query_scalar("SELECT count(*) FROM runtime.outbox_consumer_receipts")
                    .fetch_one(&mut *tx)
                    .await?;
            assert_eq!(
                receipts, 0,
                "runtime.outbox_consumer_receipts must fail closed for setting {setting:?}"
            );
            let receipt_write = sqlx::query(
                "INSERT INTO runtime.outbox_consumer_receipts (tenant_id, consumer_name, event_id) \
                 VALUES ($1, 'fail.closed', $2)",
            )
            .bind(fixture.tenant_id.as_uuid())
            .bind(fixture.event_id.as_uuid())
            .execute(&mut *tx)
            .await;
            match receipt_write {
                Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501") => {}
                Err(error) => {
                    return Err(format!("unexpected fail-closed receipt error: {error}").into())
                }
                Ok(_) => return Err("receipt write with empty or unset context must fail".into()),
            }
            tx.rollback().await?;

            let mut tx = app_pool.begin().await?;
            if let Some(value) = setting {
                sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
                    .bind(value)
                    .execute(&mut *tx)
                    .await?;
            }
            let write_result = sqlx::query(
                "INSERT INTO core.spaces (id, tenant_id, organization_id, slug, name) \
                 VALUES ($1, $2, $3, $4, 'Fail Closed Probe')",
            )
            .bind(SpaceId::new_v7().as_uuid())
            .bind(fixture.tenant_id.as_uuid())
            .bind(fixture.organization_id.as_uuid())
            .bind(format!("fail-closed-{}", UuidString::new_v7()))
            .execute(&mut *tx)
            .await;
            match write_result {
                Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501") => {}
                Err(error) => {
                    return Err(format!("unexpected fail-closed write error: {error}").into())
                }
                Ok(_) => return Err("write with empty or unset context must fail".into()),
            }
            tx.rollback().await?;
        }

        app_pool.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("fail-closed probe failed: {error}");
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

async fn drop_role(superuser: &PgPool, role: &str) -> TestResult {
    let statement = format!("DROP ROLE {role}");
    sqlx::query(AssertSqlSafe(statement))
        .execute(superuser)
        .await?;
    Ok(())
}
