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
