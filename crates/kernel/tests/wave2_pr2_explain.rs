mod support;

use jixia_contracts::{OrganizationId, PrincipalId, PrincipalKind, SpaceId, TenantId};
use jixia_kernel::run_migrations;
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use std::error::Error;

fn parse_execution_time_ms(plan: &str) -> Option<f64> {
    plan.lines().find_map(|line| {
        let value = line.strip_prefix("Execution Time: ")?.strip_suffix(" ms")?;
        let parsed = value.trim().parse::<f64>().ok()?;
        parsed.is_finite().then_some(parsed)
    })
}

fn median_execution_ms(samples: &[f64]) -> Option<f64> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|left, right| left.total_cmp(right));
    let length = sorted.len();
    if length % 2 == 1 {
        Some(sorted[length / 2])
    } else {
        Some((sorted[length / 2 - 1] + sorted[length / 2]) / 2.0)
    }
}

struct Seed {
    tenant_id: TenantId,
    human_id: PrincipalId,
    agent_id: PrincipalId,
    organization_id: OrganizationId,
    space_id: SpaceId,
}

async fn seed_tenant(pool: &PgPool, tenant_id: TenantId) -> Result<Seed, Box<dyn Error>> {
    let suffix = tenant_id.as_uuid().simple().to_string();
    let human_id = PrincipalId::new_v7(PrincipalKind::Human);
    let agent_id = PrincipalId::new_v7(PrincipalKind::Agent);
    let mut tx = pool.begin().await?;
    sqlx::query("INSERT INTO core.tenants (id, slug, name) VALUES ($1, $2, $3)")
        .bind(tenant_id.as_uuid())
        .bind(format!("w2pr2-{suffix}"))
        .bind("Wave2 PR2 Explain Tenant")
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
        .bind(format!("Wave2 PR2 {kind}"))
        .execute(&mut *tx)
        .await?;
    }
    let organization_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO core.organizations \
         (id, tenant_id, organization_kind, slug, name) \
         VALUES (uuidv7(), $1, 'standard', $2, 'Wave2 PR2 Org') RETURNING id::uuid",
    )
    .bind(tenant_id.as_uuid())
    .bind(format!("org-{suffix}"))
    .fetch_one(&mut *tx)
    .await?;
    let organization_id = OrganizationId::parse(&format!("org_{organization_id}"))?;
    let space_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO core.spaces \
         (id, tenant_id, organization_id, slug, name, visibility, status) \
         VALUES (uuidv7(), $1, $2, $3, 'Wave2 PR2 Space', 'private', 'active') RETURNING id::uuid",
    )
    .bind(tenant_id.as_uuid())
    .bind(organization_id.as_uuid())
    .bind(format!("space-{suffix}"))
    .fetch_one(&mut *tx)
    .await?;
    let space_id = SpaceId::parse(&format!("spc_{space_id}"))?;
    tx.commit().await?;
    Ok(Seed {
        tenant_id,
        human_id,
        agent_id,
        organization_id,
        space_id,
    })
}

async fn seed_bulk(pool: &PgPool, seed: &Seed, decoy_count: i64) -> Result<(), Box<dyn Error>> {
    let tenant = seed.tenant_id.as_uuid();
    let tenant_simple = tenant.simple().to_string();
    let org = seed.organization_id.as_uuid();
    let human = seed.human_id.as_uuid();
    let agent = seed.agent_id.as_uuid();
    sqlx::query(
        "INSERT INTO core.organizations \
         (id, tenant_id, organization_kind, slug, name) \
         SELECT uuidv7(), $1, 'standard', $2 || '-' || g, 'Bulk Org ' || g \
         FROM generate_series(1, 600) g",
    )
    .bind(tenant)
    .bind(format!("bulk-org-{}", &tenant_simple[..8]))
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO core.spaces \
         (id, tenant_id, organization_id, slug, name, visibility, status) \
         SELECT uuidv7(), $1, $2, $3 || '-' || g, 'Bulk Space ' || g, 'private', 'active' \
         FROM generate_series(1, 600) g",
    )
    .bind(tenant)
    .bind(org)
    .bind(format!("bulk-space-{}", &tenant_simple[..8]))
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO core.space_configurations (id, tenant_id, space_id) \
         SELECT uuidv7(), s.tenant_id, s.id FROM core.spaces s WHERE s.tenant_id=$1",
    )
    .bind(tenant)
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO core.roles \
         (id, tenant_id, scope_kind, organization_id, space_id, name) \
         SELECT uuidv7(), $1, 'space', $2, s.id, 'Bulk Role ' || row_number() OVER (ORDER BY s.id) \
         FROM (SELECT id FROM core.spaces WHERE tenant_id=$1 ORDER BY id LIMIT 600) s",
    )
    .bind(tenant)
    .bind(org)
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO core.permissions \
         (id, tenant_id, capability_id, risk_level, description) \
         SELECT uuidv7(), $1, 'bulk.permission.cap' || g, 'low', 'Bulk permission ' || g \
         FROM generate_series(1, 600) g",
    )
    .bind(tenant)
    .execute(pool)
    .await?;
    sqlx::query(
        "WITH r AS (SELECT id, row_number() OVER (ORDER BY id) rn FROM core.roles WHERE tenant_id=$1), \
              p AS (SELECT id, row_number() OVER (ORDER BY id) rn FROM core.permissions WHERE tenant_id=$1) \
         INSERT INTO core.role_permissions (tenant_id, role_id, permission_id) \
         SELECT $1, r.id, p.id FROM r JOIN p ON p.rn = r.rn",
    )
    .bind(tenant)
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO core.principal_role_assignments \
         (id, tenant_id, principal_id, role_id, scope_kind, organization_id, space_id) \
         SELECT uuidv7(), $1, $3, r.id, 'space', r.organization_id, r.space_id \
         FROM core.roles r WHERE r.tenant_id=$1 AND r.scope_kind='space'",
    )
    .bind(tenant)
    .bind(org)
    .bind(agent)
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO core.organization_memberships \
         (id, tenant_id, organization_id, principal_id, member_role, status) \
         SELECT uuidv7(), $1, o.id, $2, 'member', 'active' \
         FROM core.organizations o WHERE o.tenant_id=$1",
    )
    .bind(tenant)
    .bind(human)
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO core.space_memberships \
         (id, tenant_id, space_id, organization_id, principal_id, status) \
         SELECT uuidv7(), $1, s.id, s.organization_id, $2, 'active' \
         FROM core.spaces s WHERE s.tenant_id=$1",
    )
    .bind(tenant)
    .bind(agent)
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO core.space_policies \
         (id, tenant_id, space_id, effect, capability_id) \
         SELECT uuidv7(), $1, s.id, 'allow', 'role.definition.read' \
         FROM core.spaces s WHERE s.tenant_id=$1",
    )
    .bind(tenant)
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO core.delegation_grants \
         (id, tenant_id, delegator_principal_id, delegate_principal_id, capabilities, max_depth, status, expires_at) \
         SELECT uuidv7(), $1, $2, $3, ARRAY['space.content.read'], 1, 'active', now() + interval '1 day' \
         FROM generate_series(1, 600)",
    )
    .bind(tenant)
    .bind(human)
    .bind(agent)
    .execute(pool)
    .await?;
    for _ in 0..decoy_count {
        let decoy_tenant = TenantId::new_v7();
        let decoy = seed_tenant(pool, decoy_tenant).await?;
        let decoy_tenant_uuid = decoy.tenant_id.as_uuid();
        let decoy_simple = decoy_tenant_uuid.simple().to_string();
        sqlx::query(
            "INSERT INTO core.organizations \
             (id, tenant_id, organization_kind, slug, name) \
             SELECT uuidv7(), $1, 'standard', $2 || '-' || g, 'Decoy Org ' || g \
             FROM generate_series(1, 300) g",
        )
        .bind(decoy_tenant_uuid)
        .bind(format!("decoy-org-{}", &decoy_simple[..8]))
        .execute(pool)
        .await?;
        sqlx::query(
            "INSERT INTO core.spaces \
             (id, tenant_id, organization_id, slug, name, visibility, status) \
             SELECT uuidv7(), $1, $2, $3 || '-' || g, 'Decoy Space ' || g, 'private', 'active' \
             FROM generate_series(1, 300) g",
        )
        .bind(decoy_tenant_uuid)
        .bind(decoy.organization_id.as_uuid())
        .bind(format!("decoy-space-{}", &decoy_simple[..8]))
        .execute(pool)
        .await?;
        sqlx::query(
            "INSERT INTO core.roles \
             (id, tenant_id, scope_kind, organization_id, space_id, name) \
             SELECT uuidv7(), $1, 'space', $2, s.id, 'Decoy Role ' || row_number() OVER (ORDER BY s.id) \
             FROM (SELECT id FROM core.spaces WHERE tenant_id=$1 ORDER BY id LIMIT 300) s",
        )
        .bind(decoy_tenant_uuid)
        .bind(decoy.organization_id.as_uuid())
        .execute(pool)
        .await?;
        sqlx::query(
            "INSERT INTO core.principal_role_assignments \
             (id, tenant_id, principal_id, role_id, scope_kind, organization_id, space_id) \
             SELECT uuidv7(), $1, $2, r.id, 'space', r.organization_id, r.space_id \
             FROM core.roles r WHERE r.tenant_id=$1 AND r.scope_kind='space'",
        )
        .bind(decoy_tenant_uuid)
        .bind(decoy.agent_id.as_uuid())
        .execute(pool)
        .await?;
        sqlx::query(
            "INSERT INTO core.organization_memberships \
             (id, tenant_id, organization_id, principal_id, member_role, status) \
             SELECT uuidv7(), $1, o.id, $2, 'member', 'active' \
             FROM core.organizations o WHERE o.tenant_id=$1",
        )
        .bind(decoy_tenant_uuid)
        .bind(decoy.human_id.as_uuid())
        .execute(pool)
        .await?;
        sqlx::query(
            "INSERT INTO core.space_memberships \
             (id, tenant_id, space_id, organization_id, principal_id, status) \
             SELECT uuidv7(), $1, s.id, s.organization_id, $2, 'active' \
             FROM core.spaces s WHERE s.tenant_id=$1",
        )
        .bind(decoy_tenant_uuid)
        .bind(decoy.agent_id.as_uuid())
        .execute(pool)
        .await?;
        sqlx::query(
            "INSERT INTO core.space_policies \
             (id, tenant_id, space_id, effect, capability_id) \
             SELECT uuidv7(), $1, s.id, 'allow', 'role.definition.read' \
             FROM core.spaces s WHERE s.tenant_id=$1",
        )
        .bind(decoy_tenant_uuid)
        .execute(pool)
        .await?;
        sqlx::query(
            "INSERT INTO core.delegation_grants \
             (id, tenant_id, delegator_principal_id, delegate_principal_id, capabilities, max_depth, status, expires_at) \
             SELECT uuidv7(), $1, $2, $3, ARRAY['space.content.read'], 1, 'active', now() + interval '1 day' \
             FROM generate_series(1, 300)",
        )
        .bind(decoy_tenant_uuid)
        .bind(decoy.human_id.as_uuid())
        .bind(decoy.agent_id.as_uuid())
        .execute(pool)
        .await?;
    }
    sqlx::query(
        "ANALYZE core.organizations, core.spaces, core.space_configurations, core.roles, \
                 core.permissions, core.role_permissions, core.principal_role_assignments, \
                 core.organization_memberships, core.space_memberships, core.space_policies, \
                 core.delegation_grants",
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[test]
fn wave2_pr2_explain_tenant_prefix_indexes_and_batch_prefetch() {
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
        seed_bulk(&superuser, &seed, 3).await?;
        let app_pool = PgPoolOptions::new()
            .max_connections(2)
            .connect(&env.app_url)
            .await?;
        let mut tx = app_pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(seed.tenant_id.as_uuid().to_string())
            .execute(&mut *tx)
            .await?;

        let tenant = seed.tenant_id.as_uuid();
        let cursor = uuid::Uuid::now_v7();
        let human = seed.human_id.as_uuid();
        let agent = seed.agent_id.as_uuid();
        let org = seed.organization_id.as_uuid();
        let space = seed.space_id.as_uuid();
        let grants: Vec<uuid::Uuid> = vec![seed.space_id.as_uuid()];
        let subjects: Vec<uuid::Uuid> = vec![human, agent];

        let cases: Vec<(&str, String, &str, &str)> = vec![
            (
                "organizations_stage1",
                "SELECT o.id::text FROM core.organizations o \
                 LEFT JOIN core.principals owner ON owner.tenant_id=o.tenant_id AND owner.id=o.owner_principal_id \
                 WHERE o.tenant_id=$1::core.jixia_uuidv7 AND ($2::uuid IS NULL OR o.id < $2::uuid) \
                 ORDER BY o.id DESC LIMIT 23"
                    .to_owned(),
                "organizations",
                "organizations",
            ),
            (
                "spaces_stage1",
                "SELECT s.id::text, coalesce(c.require_approval_for_high_risk, FALSE) \
                 FROM core.spaces s \
                 LEFT JOIN core.space_configurations c ON c.tenant_id=s.tenant_id AND c.space_id=s.id \
                 WHERE s.tenant_id=$1::core.jixia_uuidv7 AND s.status <> 'deleted' \
                   AND ($2::uuid IS NULL OR s.id < $2::uuid) \
                 ORDER BY s.id DESC LIMIT 23"
                    .to_owned(),
                "spaces",
                "spaces_tenant_id_key",
            ),
            (
                "roles_stage1",
                "SELECT r.id::text FROM core.roles r \
                 WHERE r.tenant_id=$1::core.jixia_uuidv7 AND ($2::uuid IS NULL OR r.id < $2::uuid) \
                   AND NOT (r.scope_kind='space' AND EXISTS ( \
                     SELECT 1 FROM core.spaces sd \
                     WHERE sd.tenant_id=r.tenant_id AND sd.id=r.space_id AND sd.status='deleted')) \
                 ORDER BY r.id DESC LIMIT 23"
                    .to_owned(),
                "roles",
                "roles_tenant_id_key",
            ),
            (
                "role_assignments_stage1",
                "SELECT a.id::text FROM core.principal_role_assignments a \
                 LEFT JOIN core.principals p ON p.tenant_id=a.tenant_id AND p.id=a.principal_id \
                 WHERE a.tenant_id=$1::core.jixia_uuidv7 AND ($2::uuid IS NULL OR a.id < $2::uuid) \
                   AND NOT (a.space_id IS NOT NULL AND EXISTS ( \
                     SELECT 1 FROM core.spaces sd \
                     WHERE sd.tenant_id=a.tenant_id AND sd.id=a.space_id AND sd.status='deleted')) \
                 ORDER BY a.id DESC LIMIT 23"
                    .to_owned(),
                "principal_role_assignments",
                "principal_role_assignments_tenant_id_key",
            ),
            (
                "batch_delegation_grants",
                "SELECT g.id::text FROM core.delegation_grants g \
                 JOIN core.principals dp ON dp.tenant_id=g.tenant_id AND dp.id=g.delegator_principal_id \
                 JOIN core.principals cp ON cp.tenant_id=g.tenant_id AND cp.id=g.delegate_principal_id \
                 WHERE g.tenant_id=$1::core.jixia_uuidv7 AND g.delegate_principal_id=$2 \
                   AND g.status='active' AND g.expires_at > now() \
                 ORDER BY g.id ASC"
                    .to_owned(),
                "delegation_grants",
                "delegation_grants_",
            ),
            (
                "batch_tenant_admin_flags",
                "SELECT a.principal_id::text FROM core.principal_role_assignments a \
                 JOIN core.principals p ON p.tenant_id=a.tenant_id AND p.id=a.principal_id \
                 JOIN core.roles r ON r.tenant_id=a.tenant_id AND r.id=a.role_id \
                 WHERE a.tenant_id=$1::core.jixia_uuidv7 AND a.principal_id = ANY($2::uuid[]) \
                   AND a.scope_kind='tenant' AND a.organization_id IS NULL AND a.space_id IS NULL \
                   AND r.scope_kind='tenant' AND r.organization_id IS NULL AND r.space_id IS NULL \
                   AND r.name='tenant_admin'"
                    .to_owned(),
                "principal_role_assignments",
                "principal_role_assignments_",
            ),
            (
                "batch_organization_memberships",
                "SELECT m.principal_id::text FROM core.organization_memberships m \
                 JOIN core.principals p ON p.tenant_id=m.tenant_id AND p.id=m.principal_id \
                 WHERE m.tenant_id=$1::core.jixia_uuidv7 AND m.principal_id = ANY($2::uuid[]) \
                   AND m.status='active'"
                    .to_owned(),
                "organization_memberships",
                "organization_memberships_",
            ),
            (
                "batch_explicit_rbac",
                "SELECT a.principal_id::text, perm.capability_id \
                 FROM core.principal_role_assignments a \
                 JOIN core.principals p ON p.tenant_id=a.tenant_id AND p.id=a.principal_id \
                 JOIN core.roles r ON r.tenant_id=a.tenant_id AND r.id=a.role_id \
                 JOIN core.role_permissions rp ON rp.tenant_id=r.tenant_id AND rp.role_id=r.id \
                 JOIN core.permissions perm ON perm.tenant_id=rp.tenant_id AND perm.id=rp.permission_id \
                 WHERE a.tenant_id=$1::core.jixia_uuidv7 AND a.principal_id = ANY($2::uuid[])"
                    .to_owned(),
                "principal_role_assignments",
                "principal_role_assignments_",
            ),
            (
                "batch_spaces_chunk",
                "SELECT s.id::text, s.organization_id::text, s.visibility, s.status, \
                        coalesce(c.require_approval_for_high_risk, FALSE) \
                 FROM core.spaces s \
                 LEFT JOIN core.space_configurations c ON c.tenant_id=s.tenant_id AND c.space_id=s.id \
                 WHERE s.tenant_id=$1::core.jixia_uuidv7 AND s.id = ANY($2::uuid[])"
                    .to_owned(),
                "spaces",
                "spaces_",
            ),
            (
                "batch_space_memberships_chunk",
                "SELECT sm.space_id::text, sm.principal_id::text \
                 FROM core.space_memberships sm \
                 JOIN core.principals p ON p.tenant_id=sm.tenant_id AND p.id=sm.principal_id \
                 WHERE sm.tenant_id=$1::core.jixia_uuidv7 AND sm.space_id = ANY($2::uuid[]) \
                   AND sm.principal_id = ANY($3::uuid[]) AND sm.status='active'"
                    .to_owned(),
                "space_memberships",
                "space_memberships_tenant_space_principal_idx",
            ),
            (
                "batch_space_policies_chunk",
                "SELECT p.space_id::text, p.effect FROM core.space_policies p \
                 LEFT JOIN core.principals owner ON owner.tenant_id=p.tenant_id AND owner.id=p.principal_id \
                 WHERE p.tenant_id=$1::core.jixia_uuidv7 AND p.space_id = ANY($2::uuid[]) \
                   AND p.capability_id=$3 \
                   AND (p.principal_id IS NULL OR p.principal_id=$4) \
                   AND (p.principal_kind IS NULL OR p.principal_kind=$5)"
                    .to_owned(),
                "space_policies",
                "space_policies_tenant_space_capability_idx",
            ),
        ];
        let max_execution_ms = 15.0_f64;
        let sample_runs = 3usize;
        let case_count = cases.len();
        let mut highest_median_ms = 0.0_f64;
        for (name, query, table, expected_index) in cases {
            let explain_sql = format!("EXPLAIN (ANALYZE, BUFFERS) {query}");
            let mut samples = Vec::with_capacity(sample_runs);
            for sample_index in 0..sample_runs {
                let plan_rows: Vec<String> = match name {
                    "batch_delegation_grants" => {
                        sqlx::query_scalar(sqlx::AssertSqlSafe(explain_sql.clone()))
                            .bind(tenant)
                            .bind(agent)
                            .fetch_all(&mut *tx)
                            .await?
                    }
                    "batch_tenant_admin_flags"
                    | "batch_organization_memberships"
                    | "batch_explicit_rbac" => {
                        sqlx::query_scalar(sqlx::AssertSqlSafe(explain_sql.clone()))
                            .bind(tenant)
                            .bind(&subjects)
                            .fetch_all(&mut *tx)
                            .await?
                    }
                    "batch_spaces_chunk" => {
                        sqlx::query_scalar(sqlx::AssertSqlSafe(explain_sql.clone()))
                            .bind(tenant)
                            .bind(&grants)
                            .fetch_all(&mut *tx)
                            .await?
                    }
                    "batch_space_memberships_chunk" => {
                        sqlx::query_scalar(sqlx::AssertSqlSafe(explain_sql.clone()))
                            .bind(tenant)
                            .bind(&grants)
                            .bind(&subjects)
                            .fetch_all(&mut *tx)
                            .await?
                    }
                    "batch_space_policies_chunk" => {
                        sqlx::query_scalar(sqlx::AssertSqlSafe(explain_sql.clone()))
                            .bind(tenant)
                            .bind(&grants)
                            .bind("role.definition.read")
                            .bind(human)
                            .bind("human")
                            .fetch_all(&mut *tx)
                            .await?
                    }
                    _ => {
                        sqlx::query_scalar(sqlx::AssertSqlSafe(explain_sql.clone()))
                            .bind(tenant)
                            .bind(cursor)
                            .fetch_all(&mut *tx)
                            .await?
                    }
                };
                let plan = plan_rows.join("\n");
                let execution_ms = parse_execution_time_ms(&plan).ok_or_else(|| {
                    format!(
                        "EXPLAIN plan for {name} sample {sample_index} is missing a parseable Execution Time line: {plan}"
                    )
                })?;
                if sample_index == 0 {
                    println!("EXPLAIN_PR2_TARGET={name}\n{plan}");
                }
                assert!(
                    plan.contains(expected_index),
                    "{name} sample {sample_index} plan did not use {expected_index}: {plan}"
                );
                assert!(
                    !plan.contains(&format!("Seq Scan on core.{table}")),
                    "{name} sample {sample_index} plan contains full table seq scan on core.{table}: {plan}"
                );
                assert!(
                    !plan.contains("Seq Scan on core."),
                    "{name} sample {sample_index} plan contains a full table seq scan: {plan}"
                );
                assert!(
                    execution_ms.is_finite(),
                    "{name} sample {sample_index} execution time must be finite"
                );
                samples.push(execution_ms);
            }
            let median_ms = median_execution_ms(&samples).ok_or_else(|| {
                format!("EXPLAIN plan for {name} produced no execution time samples")
            })?;
            let min_ms = samples.iter().copied().fold(f64::INFINITY, f64::min);
            let max_ms = samples.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            println!(
                "EXPLAIN_PR2_SUMMARY name={name} execution_ms={median_ms:.3} min_ms={min_ms:.3} max_ms={max_ms:.3} samples={sample_runs} threshold_ms={max_execution_ms:.3} index={expected_index} seq_scan=0 under_threshold={}",
                median_ms < max_execution_ms
            );
            assert!(
                median_ms.is_finite() && median_ms < max_execution_ms,
                "{name} median execution time {median_ms:.3}ms exceeds the anti-degradation ceiling {max_execution_ms:.3}ms"
            );
            if median_ms > highest_median_ms {
                highest_median_ms = median_ms;
            }
        }
        println!(
            "EXPLAIN_PR2_SUMMARY_TOTAL cases={case_count} samples_per_case={sample_runs} max_median_ms={highest_median_ms:.3} threshold_ms={max_execution_ms:.3} all_under_threshold=true"
        );
        assert_eq!(seed.organization_id.to_external().len(), 40);
        assert_eq!(seed.space_id.to_external().len(), 40);
        let _ = (org, space);
        tx.rollback().await?;
        app_pool.close().await;
        superuser.close().await;
        Ok::<(), Box<dyn Error>>(())
    });
    if let Err(error) = outcome {
        panic!("wave2 PR2 explain probe failed: {error}");
    }
}
