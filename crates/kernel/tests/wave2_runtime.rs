mod support;

use jixia_contracts::{
    ApprovalRequestId, CapabilityId, OrganizationId, PrincipalId, PrincipalKind, ResourceId,
    SpaceId, TenantId, UuidString,
};
use jixia_kernel::{
    run_migrations, DbPools, GovernanceDenyAudit, RequireApprovalAudit, MAIN_POOL_MAX_CONNECTIONS,
};
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use std::error::Error;
use std::time::Duration;

struct Seed {
    tenant_id: TenantId,
    human_id: PrincipalId,
    agent_id: PrincipalId,
    organization_id: OrganizationId,
    space_id: SpaceId,
    resource_id: ResourceId,
}

async fn seed_tenant(superuser: &PgPool, tenant_id: TenantId) -> Result<Seed, Box<dyn Error>> {
    let suffix = tenant_id.as_uuid().simple().to_string();
    let human_id = PrincipalId::new_v7(PrincipalKind::Human);
    let agent_id = PrincipalId::new_v7(PrincipalKind::Agent);
    let organization_id = OrganizationId::new_v7();
    let space_id = SpaceId::new_v7();
    let resource_id = ResourceId::new_v7();
    let mut tx = superuser.begin().await?;
    sqlx::query("INSERT INTO core.tenants (id, slug, name) VALUES ($1, $2, $3)")
        .bind(tenant_id.as_uuid())
        .bind(format!("w2-{suffix}"))
        .bind("Wave2 Tenant")
        .execute(&mut *tx)
        .await?;
    for (id, kind, prefix) in [(human_id, "human", "h"), (agent_id, "agent", "a")] {
        sqlx::query(
            "INSERT INTO core.principals (id, tenant_id, kind, email, display_name) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id.as_uuid())
        .bind(tenant_id.as_uuid())
        .bind(kind)
        .bind(format!("{prefix}-{suffix}@example.test"))
        .bind(format!("Wave2 {kind}"))
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "INSERT INTO core.organizations \
         (id, tenant_id, organization_kind, owner_principal_id, slug, name) \
         VALUES ($1, $2, 'personal', $3, $4, 'Wave2 Personal')",
    )
    .bind(organization_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(human_id.as_uuid())
    .bind(format!("personal-{suffix}"))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.organization_memberships \
         (id, tenant_id, organization_id, principal_id, member_role, status) \
         VALUES ($1, $2, $3, $4, 'owner', 'active')",
    )
    .bind(jixia_contracts::MembershipId::new_v7().as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(organization_id.as_uuid())
    .bind(human_id.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.spaces \
         (id, tenant_id, organization_id, slug, name, visibility, status) \
         VALUES ($1, $2, $3, $4, 'Wave2 Space', 'private', 'active')",
    )
    .bind(space_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(organization_id.as_uuid())
    .bind(format!("space-{suffix}"))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.space_configurations \
         (id, tenant_id, space_id, version, require_approval_for_high_risk, allow_agent_autonomy) \
         VALUES ($1, $2, $3, 1, true, false)",
    )
    .bind(jixia_contracts::SpaceConfigId::new_v7().as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(space_id.as_uuid())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO core.resources \
         (id, tenant_id, resource_kind, resource_scope, organization_id, space_id, display_name) \
         VALUES ($1, $2, 'document', 'space', $3, $4, 'Wave2 Resource')",
    )
    .bind(resource_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(organization_id.as_uuid())
    .bind(space_id.as_uuid())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Seed {
        tenant_id,
        human_id,
        agent_id,
        organization_id,
        space_id,
        resource_id,
    })
}

#[test]
fn wave2_governance_audit_sink_isolated_and_approval_atomic() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = PgPoolOptions::new()
            .max_connections(4)
            .connect(&env.migrator_url)
            .await?;
        let seed = seed_tenant(&superuser, TenantId::new_v7()).await?;
        let pools = DbPools::connect(&env.app_url, &env.app_url).await?;

        let mut guards = Vec::with_capacity(MAIN_POOL_MAX_CONNECTIONS as usize);
        for _ in 0..MAIN_POOL_MAX_CONNECTIONS {
            guards.push(pools.begin_main_tx().await?);
        }

        let deny_correlation = UuidString::new_v7();
        let deny_id = match sqlx::__rt::timeout(
            Duration::from_secs(5),
            pools.governance_audit_sink().persist_governance_deny(
                seed.tenant_id,
                Some(seed.human_id),
                GovernanceDenyAudit {
                    action: "resource.create",
                    resource_kind: "resource",
                    resource_id: Some(seed.resource_id.as_uuid()),
                    reason_code: "authz.explicit_deny",
                    delegated_by_principal_id: Some(seed.agent_id),
                },
                deny_correlation,
            ),
        )
        .await
        {
            Ok(result) => result?,
            Err(_) => return Err("governance deny sink timed out under saturation".into()),
        };
        let deny_row: (String, String, Option<uuid::Uuid>, Option<uuid::Uuid>) = sqlx::query_as(
            "SELECT decision, reason_code, actor_principal_id, delegated_by_principal_id \
             FROM core.audit_logs WHERE id=$1",
        )
        .bind(deny_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(deny_row.0, "deny");
        assert_eq!(deny_row.1, "authz.explicit_deny");
        assert_eq!(deny_row.2, Some(seed.human_id.as_uuid()));
        assert_eq!(deny_row.3, Some(seed.agent_id.as_uuid()));

        let correlation = UuidString::new_v7();
        let capability = CapabilityId::parse("resource.registry.manage")?;
        let approval_id = match sqlx::__rt::timeout(
            Duration::from_secs(5),
            pools.governance_audit_sink().persist_require_approval(
                seed.tenant_id,
                RequireApprovalAudit {
                    action: "resource.create",
                    resource_kind: "resource",
                    resource_id: None,
                    capability_id: capability.as_str(),
                    reason_code: "authz.require_approval",
                    requester_principal_id: seed.human_id,
                    delegated_by_principal_id: Some(seed.agent_id),
                    space_id: Some(seed.space_id),
                    correlation_id: correlation,
                },
            ),
        )
        .await
        {
            Ok(result) => result?,
            Err(_) => return Err("approval sink timed out under saturation".into()),
        };
        let approval_row: (String, String, Option<uuid::Uuid>, Option<uuid::Uuid>) =
            sqlx::query_as(
                "SELECT status, reason_code, space_id, resource_id \
             FROM runtime.approval_requests WHERE tenant_id=$1 AND id=$2",
            )
            .bind(seed.tenant_id.as_uuid())
            .bind(approval_id.as_uuid())
            .fetch_one(&superuser)
            .await?;
        assert_eq!(approval_row.0, "pending");
        assert_eq!(approval_row.1, "authz.require_approval");
        assert_eq!(approval_row.2, Some(seed.space_id.as_uuid()));
        assert_eq!(approval_row.3, None);
        let audit_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM core.audit_logs \
             WHERE tenant_id=$1 AND decision='require_approval' AND reason_code='authz.require_approval' \
               AND correlation_id=$2 AND delegated_by_principal_id=$3",
        )
        .bind(seed.tenant_id.as_uuid())
        .bind(correlation.as_uuid())
        .bind(seed.agent_id.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(audit_count, 1);
        let outbox_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM core.outbox_events \
             WHERE tenant_id=$1 AND event_type='approval_request.created' \
               AND payload->>'entity_id'=$2 AND correlation_id=$3",
        )
        .bind(seed.tenant_id.as_uuid())
        .bind(approval_id.to_external())
        .bind(correlation.as_uuid())
        .fetch_one(&superuser)
        .await?;
        assert_eq!(outbox_count, 1);

        for guard in guards {
            guard.rollback().await?;
        }
        pools.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave2 governance audit isolation probe failed: {error}");
    }
}

#[test]
fn wave2_approval_requests_rls_and_audit_logs_immutability() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = PgPoolOptions::new()
            .max_connections(4)
            .connect(&env.migrator_url)
            .await?;
        let seed_a = seed_tenant(&superuser, TenantId::new_v7()).await?;
        let seed_b = seed_tenant(&superuser, TenantId::new_v7()).await?;
        let pools = DbPools::connect(&env.app_url, &env.app_url).await?;
        let capability = CapabilityId::parse("resource.registry.manage")?;

        let approval_a = pools
            .governance_audit_sink()
            .persist_require_approval(
                seed_a.tenant_id,
                RequireApprovalAudit {
                    action: "resource.create",
                    resource_kind: "resource",
                    resource_id: None,
                    capability_id: capability.as_str(),
                    reason_code: "authz.require_approval",
                    requester_principal_id: seed_a.human_id,
                    delegated_by_principal_id: None,
                    space_id: Some(seed_a.space_id),
                    correlation_id: UuidString::new_v7(),
                },
            )
            .await?;
        let approval_b = pools
            .governance_audit_sink()
            .persist_require_approval(
                seed_b.tenant_id,
                RequireApprovalAudit {
                    action: "resource.create",
                    resource_kind: "resource",
                    resource_id: None,
                    capability_id: capability.as_str(),
                    reason_code: "authz.require_approval",
                    requester_principal_id: seed_b.human_id,
                    delegated_by_principal_id: None,
                    space_id: Some(seed_b.space_id),
                    correlation_id: UuidString::new_v7(),
                },
            )
            .await?;

        let app_pool = PgPoolOptions::new()
            .max_connections(4)
            .connect(&env.app_url)
            .await?;
        let mut tx = app_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(seed_a.tenant_id.as_uuid().to_string())
            .execute(&mut *tx)
            .await?;
        let visible: Vec<String> =
            sqlx::query_scalar("SELECT id::text FROM runtime.approval_requests ORDER BY id")
                .fetch_all(&mut *tx)
                .await?;
        assert_eq!(visible, vec![approval_a.as_uuid().to_string()]);
        assert!(!visible.contains(&approval_b.as_uuid().to_string()));
        let cross_insert = sqlx::query(
            "INSERT INTO runtime.approval_requests \
             (id, tenant_id, requester_principal_id, capability_id, status, reason_code, correlation_id) \
             VALUES ($1, $2, $3, $4, 'pending', 'authz.require_approval', $5)",
        )
        .bind(jixia_contracts::ApprovalRequestId::new_v7().as_uuid())
        .bind(seed_b.tenant_id.as_uuid())
        .bind(seed_b.human_id.as_uuid())
        .bind(capability.as_str())
        .bind(UuidString::new_v7().as_uuid())
        .execute(&mut *tx)
        .await;
        match cross_insert {
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501") => {}
            Err(error) => {
                return Err(format!("unexpected cross-tenant insert error: {error}").into())
            }
            Ok(_) => return Err("cross-tenant approval_requests insert was accepted".into()),
        }
        tx.rollback().await?;

        let update_result = sqlx::query("UPDATE core.audit_logs SET action='tampered' WHERE id=$1")
            .bind(jixia_contracts::AuditLogId::new_v7().as_uuid())
            .execute(&app_pool)
            .await;
        match update_result {
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501") => {}
            other => {
                return Err(format!("audit_logs UPDATE must return 42501, got {other:?}").into())
            }
        }
        let delete_result = sqlx::query("DELETE FROM core.audit_logs WHERE id=$1")
            .bind(jixia_contracts::AuditLogId::new_v7().as_uuid())
            .execute(&app_pool)
            .await;
        match delete_result {
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("42501") => {}
            other => {
                return Err(format!("audit_logs DELETE must return 42501, got {other:?}").into())
            }
        }
        let approval_privileges: (bool, bool, bool, bool, bool) = sqlx::query_as(
            "SELECT has_table_privilege('jixia_app', 'runtime.approval_requests', 'SELECT'), \
                    has_table_privilege('jixia_app', 'runtime.approval_requests', 'INSERT'), \
                    has_table_privilege('jixia_app', 'runtime.approval_requests', 'UPDATE'), \
                    has_table_privilege('jixia_app', 'runtime.approval_requests', 'DELETE'), \
                    has_table_privilege('jixia_app', 'runtime.approval_requests', 'TRUNCATE')",
        )
        .fetch_one(&superuser)
        .await?;
        assert_eq!(approval_privileges, (true, true, true, false, false));
        assert_eq!(seed_a.organization_id.to_external().len(), 40);
        assert_eq!(
            ApprovalRequestId::parse(&approval_a.to_external())?,
            approval_a
        );

        app_pool.close().await;
        pools.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave2 approval/audit immutability probe failed: {error}");
    }
}

#[test]
fn wave2_explain_uses_tenant_prefix_indexes() {
    let Some(env) = support::load() else {
        return;
    };
    let outcome = sqlx::test_block_on(async move {
        run_migrations(&env.migrator_url).await?;
        let superuser = PgPoolOptions::new()
            .max_connections(4)
            .connect(&env.migrator_url)
            .await?;
        let seed = seed_tenant(&superuser, TenantId::new_v7()).await?;
        let tenant_uuid = seed.tenant_id.as_uuid();
        for index in 0..1200i32 {
            let resource_id = ResourceId::new_v7();
            let resource_kind = if index < 60 {
                "rare_document"
            } else {
                "common_note"
            };
            sqlx::query(
                "INSERT INTO core.resources \
                 (id, tenant_id, resource_kind, resource_scope, organization_id, space_id, display_name) \
                 VALUES ($1, $2, $3, 'space', $4, $5, $6)",
            )
            .bind(resource_id.as_uuid())
            .bind(tenant_uuid)
            .bind(resource_kind)
            .bind(seed.organization_id.as_uuid())
            .bind(seed.space_id.as_uuid())
            .bind(format!("Bulk Resource {index}"))
            .execute(&superuser)
            .await?;
            let grant_id = jixia_contracts::DelegationGrantId::new_v7();
            let capability: Vec<String> = vec!["resource.registry.read".to_owned()];
            sqlx::query(
                "INSERT INTO core.delegation_grants \
                 (id, tenant_id, delegator_principal_id, delegate_principal_id, capabilities, max_depth, status, expires_at) \
                 VALUES ($1, $2, $3, $4, $5, 1, 'active', now() + interval '1 day')",
            )
            .bind(grant_id.as_uuid())
            .bind(tenant_uuid)
            .bind(seed.human_id.as_uuid())
            .bind(seed.agent_id.as_uuid())
            .bind(capability)
            .execute(&superuser)
            .await?;
            sqlx::query(
                "INSERT INTO core.audit_logs \
                 (id, tenant_id, actor_principal_id, action, resource_kind, resource_id, decision, reason_code, correlation_id) \
                 VALUES ($1, $2, $3, 'resource.created', 'resource', $4, 'allow', 'authz.allow', $5)",
            )
            .bind(jixia_contracts::AuditLogId::new_v7().as_uuid())
            .bind(tenant_uuid)
            .bind(seed.human_id.as_uuid())
            .bind(resource_id.as_uuid())
            .bind(UuidString::new_v7().as_uuid())
            .execute(&superuser)
            .await?;
        }
        for _ in 0..4 {
            let decoy = seed_tenant(&superuser, TenantId::new_v7()).await?;
            let decoy_tenant = decoy.tenant_id.as_uuid();
            let decoy_human = decoy.human_id.as_uuid();
            let decoy_agent = decoy.agent_id.as_uuid();
            let decoy_org = decoy.organization_id.as_uuid();
            let decoy_space = decoy.space_id.as_uuid();
            sqlx::query(
                "INSERT INTO core.delegation_grants \
                 (id, tenant_id, delegator_principal_id, delegate_principal_id, capabilities, max_depth, status, expires_at) \
                 SELECT uuidv7(), $1::uuid, $2::uuid, $3::uuid, ARRAY['space.content.read'], 1, 'active', now() + interval '1 day' \
                 FROM generate_series(1, 1200)",
            )
            .bind(decoy_tenant)
            .bind(decoy_human)
            .bind(decoy_agent)
            .execute(&superuser)
            .await?;
            sqlx::query(
                "INSERT INTO core.resources \
                 (id, tenant_id, resource_kind, resource_scope, organization_id, space_id, display_name) \
                 SELECT uuidv7(), $1::uuid, 'common_note', 'space', $2::uuid, $3::uuid, 'Decoy Resource' \
                 FROM generate_series(1, 1200)",
            )
            .bind(decoy_tenant)
            .bind(decoy_org)
            .bind(decoy_space)
            .execute(&superuser)
            .await?;
            sqlx::query(
                "INSERT INTO core.audit_logs \
                 (id, tenant_id, actor_principal_id, action, resource_kind, resource_id, decision, reason_code, correlation_id) \
                 SELECT uuidv7(), $1::uuid, $2::uuid, 'resource.created', 'resource', NULL, 'allow', 'authz.allow', uuidv7() \
                 FROM generate_series(1, 1200)",
            )
            .bind(decoy_tenant)
            .bind(decoy_human)
            .execute(&superuser)
            .await?;
        }
        sqlx::query("ANALYZE core.resources, core.delegation_grants, core.audit_logs")
            .execute(&superuser)
            .await?;
        let app_pool = PgPoolOptions::new()
            .max_connections(2)
            .connect(&env.app_url)
            .await?;
        let mut tx = app_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(seed.tenant_id.as_uuid().to_string())
            .execute(&mut *tx)
            .await?;

        let queries: Vec<(&str, String, &str, &str)> = vec![
            (
                "delegation_grants_list",
                format!(
                    "SELECT g.id FROM core.delegation_grants g \
                     WHERE g.tenant_id='{tenant_uuid}'::core.jixia_uuidv7 AND g.id < '{}'::uuid \
                     ORDER BY g.id DESC LIMIT 21",
                    jixia_contracts::DelegationGrantId::new_v7().as_uuid()
                ),
                "delegation_grants_tenant_id_key",
                "delegation_grants",
            ),
            (
                "audit_logs_list",
                format!(
                    "SELECT a.id FROM core.audit_logs a \
                     WHERE a.tenant_id='{tenant_uuid}'::core.jixia_uuidv7 AND a.id < '{}'::uuid \
                     ORDER BY a.id DESC LIMIT 21",
                    jixia_contracts::AuditLogId::new_v7().as_uuid()
                ),
                "audit_logs_tenant_id_key",
                "audit_logs",
            ),
            (
                "resources_list",
                format!(
                    "SELECT r.id FROM core.resources r \
                     WHERE r.tenant_id='{tenant_uuid}'::core.jixia_uuidv7 AND r.status <> 'deleted' \
                       AND r.id < '{}'::uuid \
                       AND NOT EXISTS (SELECT 1 FROM core.spaces s \
                         WHERE s.tenant_id=r.tenant_id AND s.id=r.space_id AND s.status='deleted') \
                     ORDER BY r.id DESC LIMIT 21",
                    ResourceId::new_v7().as_uuid()
                ),
                "resources_tenant_id_key",
                "resources",
            ),
            (
                "resources_kind_scope",
                format!(
                    "SELECT r.id FROM core.resources r \
                     WHERE r.tenant_id='{tenant_uuid}'::core.jixia_uuidv7 AND r.resource_kind='rare_document' AND r.resource_scope='space'"
                ),
                "resources_tenant_kind_scope_idx",
                "resources",
            ),
            (
                "resolve_resource",
                format!(
                    "SELECT r.id FROM core.resources r \
                     WHERE r.tenant_id='{tenant_uuid}'::core.jixia_uuidv7 AND r.id='{}'::uuid AND r.resource_scope='space' \
                       AND r.organization_id IS NOT DISTINCT FROM '{}'::uuid \
                       AND r.space_id IS NOT DISTINCT FROM '{}'::uuid \
                       AND r.status <> 'deleted'",
                    seed.resource_id.as_uuid(),
                    seed.organization_id.as_uuid(),
                    seed.space_id.as_uuid()
                ),
                "resources_",
                "resources",
            ),
        ];
        for (name, query, expected_index, table) in queries {
            let explain_sql = format!("EXPLAIN (ANALYZE, BUFFERS) {query}");
            let plan_rows: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(explain_sql))
                .fetch_all(&mut *tx)
                .await?;
            let plan = plan_rows.join("\n");
            println!("EXPLAIN_TARGET={name}\n{plan}");
            assert!(
                plan.contains(expected_index),
                "{name} plan did not use {expected_index}: {plan}"
            );
            assert!(
                !plan.contains(&format!("Seq Scan on core.{table}")),
                "{name} plan contains full table seq scan: {plan}"
            );
        }
        assert!(seed.agent_id.to_external().contains("agt_"));
        tx.rollback().await?;
        app_pool.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave2 explain probe failed: {error}");
    }
}
