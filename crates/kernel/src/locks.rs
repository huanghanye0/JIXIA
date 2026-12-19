use crate::KernelError;
use sha2::{Digest, Sha256};

const BUSINESS_LOCK_PREFIX: &[u8] = b"jixia-biz-lock-v1";

fn update_length_prefixed(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
}

fn business_lock_key(namespace: &str, fields: &[String]) -> i64 {
    let mut hasher = Sha256::new();
    update_length_prefixed(&mut hasher, BUSINESS_LOCK_PREFIX);
    update_length_prefixed(&mut hasher, namespace.as_bytes());
    hasher.update((fields.len() as u64).to_be_bytes());
    for field in fields {
        update_length_prefixed(&mut hasher, field.as_bytes());
    }
    let digest = hasher.finalize();
    let mut key = [0_u8; 8];
    key.copy_from_slice(&digest[..8]);
    i64::from_be_bytes(key)
}

pub(crate) async fn acquire_business_lock(
    conn: &mut sqlx::PgConnection,
    namespace: &str,
    fields: &[String],
) -> Result<(), KernelError> {
    let key = business_lock_key(namespace, fields);
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(key)
        .execute(conn)
        .await?;
    Ok(())
}

pub(crate) const WAVE2_DELEGATION_GRANT_LOCK: &str = "wave2_delegation_grant";
pub(crate) const WAVE2_RESOURCE_LOCK: &str = "wave2_resource";

/// Global lock order L0 for Wave 2 delegation grant writes.
pub(crate) async fn acquire_delegation_grant_lock(
    conn: &mut sqlx::PgConnection,
    tenant_id: jixia_contracts::TenantId,
    delegator_principal_id: jixia_contracts::PrincipalId,
    delegate_principal_id: jixia_contracts::PrincipalId,
) -> Result<(), KernelError> {
    acquire_business_lock(
        conn,
        WAVE2_DELEGATION_GRANT_LOCK,
        &[
            tenant_id.to_external(),
            delegator_principal_id.to_external(),
            delegate_principal_id.to_external(),
        ],
    )
    .await
}

/// Global lock order L0 for Wave 2 resource registry writes.
pub(crate) async fn acquire_resource_lock(
    conn: &mut sqlx::PgConnection,
    tenant_id: jixia_contracts::TenantId,
    resource_scope: &str,
    organization_id: Option<jixia_contracts::OrganizationId>,
    space_id: Option<jixia_contracts::SpaceId>,
) -> Result<(), KernelError> {
    acquire_business_lock(
        conn,
        WAVE2_RESOURCE_LOCK,
        &[
            tenant_id.to_external(),
            resource_scope.to_owned(),
            organization_id
                .map(|id| id.to_external())
                .unwrap_or_default(),
            space_id.map(|id| id.to_external()).unwrap_or_default(),
        ],
    )
    .await
}

/// L1 shared principal row locks acquired in ascending UUID order to prevent
/// AB-BA deadlocks for bidirectional delegation grants.
pub(crate) fn ordered_principal_ids(
    first: jixia_contracts::PrincipalId,
    second: jixia_contracts::PrincipalId,
) -> (jixia_contracts::PrincipalId, jixia_contracts::PrincipalId) {
    if first.as_uuid() <= second.as_uuid() {
        (first, second)
    } else {
        (second, first)
    }
}
