use crate::{DbPools, KernelError, PgTenantTx};
use jiff_sqlx::Timestamp as JiffSqlxTimestamp;
use jixia_contracts::{OrganizationId, Slug, SpaceId, TenantId, UtcTimestamp};
use jixia_domain_identity::{parse_tenant_status, TenantLookupRecord};
use sqlx::AssertSqlSafe;

pub const CORE_TABLES: [&str; 17] = [
    "tenants",
    "principals",
    "organizations",
    "principal_credentials",
    "organization_memberships",
    "spaces",
    "space_memberships",
    "space_policies",
    "space_configurations",
    "roles",
    "permissions",
    "role_permissions",
    "principal_role_assignments",
    "delegation_grants",
    "resources",
    "audit_logs",
    "outbox_events",
];

pub const RUNTIME_TABLES: [&str; 4] = [
    "auth_sessions",
    "idempotency_keys",
    "approval_requests",
    "outbox_consumer_receipts",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleRowCounts {
    counts: std::collections::BTreeMap<String, i64>,
}

impl VisibleRowCounts {
    pub fn get(&self, table: &str) -> Option<i64> {
        self.counts.get(table).copied()
    }

    pub fn entries(&self) -> &std::collections::BTreeMap<String, i64> {
        &self.counts
    }
}

/// Counts visible rows across all core and runtime tables through the active
/// tenant transaction. Any raw pool or connection is rejected at compile time:
///
/// ```compile_fail
/// use jixia_kernel::repositories::visible_row_counts;
/// use sqlx::PgPool;
///
/// fn misuse(pool: &PgPool) {
///     let _ = visible_row_counts(pool);
/// }
/// ```
pub async fn visible_row_counts(tx: &mut PgTenantTx<'_>) -> Result<VisibleRowCounts, KernelError> {
    let mut sql = String::new();
    for (index, table) in CORE_TABLES.iter().enumerate() {
        if index > 0 {
            sql.push_str(" UNION ALL ");
        }
        sql.push_str(&format!(
            "SELECT '{table}'::text AS table_name, count(*)::bigint AS row_count FROM core.{table}"
        ));
    }
    for table in RUNTIME_TABLES.iter() {
        sql.push_str(&format!(
            " UNION ALL SELECT '{table}'::text AS table_name, count(*)::bigint AS row_count FROM runtime.{table}"
        ));
    }
    let rows: Vec<(String, i64)> = sqlx::query_as(AssertSqlSafe(sql))
        .fetch_all(tx.executor())
        .await?;
    let mut counts = std::collections::BTreeMap::new();
    for (table_name, row_count) in rows {
        counts.insert(table_name, row_count);
    }
    Ok(VisibleRowCounts { counts })
}

pub struct NewSpace<'a> {
    pub id: SpaceId,
    pub tenant_id: TenantId,
    pub organization_id: OrganizationId,
    pub slug: &'a str,
    pub name: &'a str,
}

/// Inserts a space through the tenant transaction. Raw connections are
/// rejected at compile time:
///
/// ```compile_fail
/// use jixia_kernel::repositories::{insert_space, NewSpace};
/// use sqlx::PgConnection;
///
/// fn misuse(conn: &mut PgConnection, space: &NewSpace<'_>) {
///     let _ = insert_space(conn, space);
/// }
/// ```
pub async fn insert_space(
    tx: &mut PgTenantTx<'_>,
    space: &NewSpace<'_>,
) -> Result<(), KernelError> {
    sqlx::query(
        "INSERT INTO core.spaces (id, tenant_id, organization_id, slug, name) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(space.id.as_uuid())
    .bind(space.tenant_id.as_uuid())
    .bind(space.organization_id.as_uuid())
    .bind(space.slug)
    .bind(space.name)
    .execute(tx.executor())
    .await?;
    Ok(())
}

type TenantLookupRow = (
    String,
    String,
    String,
    String,
    bool,
    JiffSqlxTimestamp,
    JiffSqlxTimestamp,
);

fn decode_tenant_lookup_row(row: TenantLookupRow) -> Result<TenantLookupRecord, KernelError> {
    let (id_text, slug_text, name, status_text, allow_self_registration, created_at, updated_at) =
        row;
    let id = TenantId::parse(&format!("tnt_{id_text}"))?;
    let slug = Slug::parse(&slug_text)?;
    let status = parse_tenant_status(&status_text)?;
    Ok(TenantLookupRecord {
        id,
        slug,
        name,
        status,
        allow_self_registration,
        created_at: UtcTimestamp::from_jiff(created_at.to_jiff()),
        updated_at: UtcTimestamp::from_jiff(updated_at.to_jiff()),
    })
}

pub async fn lookup_tenant_by_slug(
    pools: &DbPools,
    slug: &Slug,
) -> Result<Option<TenantLookupRecord>, KernelError> {
    let row: Option<TenantLookupRow> = sqlx::query_as(
        "SELECT id::text, slug, name, status, allow_self_registration, created_at, updated_at \
         FROM core.lookup_tenant_by_slug($1)",
    )
    .bind(slug.as_str())
    .fetch_optional(pools.main_pool_internal())
    .await?;
    match row {
        Some(value) => Ok(Some(decode_tenant_lookup_row(value)?)),
        None => Ok(None),
    }
}

pub async fn lookup_tenant_by_id(
    pools: &DbPools,
    tenant_id: TenantId,
) -> Result<Option<TenantLookupRecord>, KernelError> {
    let row: Option<TenantLookupRow> = sqlx::query_as(
        "SELECT id::text, slug, name, status, allow_self_registration, created_at, updated_at \
         FROM core.lookup_tenant_by_id($1::uuid)",
    )
    .bind(tenant_id.as_uuid())
    .fetch_optional(pools.main_pool_internal())
    .await?;
    match row {
        Some(value) => Ok(Some(decode_tenant_lookup_row(value)?)),
        None => Ok(None),
    }
}
