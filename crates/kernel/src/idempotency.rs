use crate::KernelError;
use jixia_contracts::ErrorCode;
use jixia_domain_identity::{IdempotencyKey, IdempotencyScope, RequestDigest};
use serde_json::Value;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

#[derive(Clone)]
pub struct IdempotencyRequest {
    pub key: IdempotencyKey,
    pub digest: RequestDigest,
}

pub fn request_digest(bytes: &[u8]) -> RequestDigest {
    RequestDigest::from_bytes(Sha256::digest(bytes).into())
}

pub(crate) async fn replay(
    conn: &mut sqlx::PgConnection,
    scope: &IdempotencyScope,
    route: &str,
    request: Option<&IdempotencyRequest>,
) -> Result<Option<Value>, KernelError> {
    let Some(request) = request else {
        return Ok(None);
    };
    let scope_key = scope.storage_key();
    let lock = request_digest(
        &serde_json::to_vec(&(scope_key.as_str(), "POST", route, request.key.as_str()))
            .map_err(|_| KernelError::Crypto)?,
    );
    let mut lock_bytes = [0_u8; 8];
    lock_bytes.copy_from_slice(&lock.as_bytes()[..8]);
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(i64::from_be_bytes(lock_bytes))
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM runtime.idempotency_keys WHERE scope_key=$1 AND http_method='POST' AND route_template=$2 AND idempotency_key=$3 AND expires_at<=now()")
        .bind(&scope_key).bind(route).bind(request.key.as_str()).execute(&mut *conn).await?;
    let stored: Option<(Vec<u8>, Value)> = sqlx::query_as("SELECT request_sha256, response_body FROM runtime.idempotency_keys WHERE scope_key=$1 AND http_method='POST' AND route_template=$2 AND idempotency_key=$3")
        .bind(scope_key).bind(route).bind(request.key.as_str()).fetch_optional(conn).await?;
    match stored {
        Some((digest, body)) if bool::from(digest.as_slice().ct_eq(request.digest.as_bytes())) => {
            Ok(Some(body))
        }
        Some(_) => Err(KernelError::Request {
            code: ErrorCode::IdempotencyKeyConflict,
            detail: "idempotency key was used with a different request",
        }),
        None => Ok(None),
    }
}

pub(crate) async fn persist(
    conn: &mut sqlx::PgConnection,
    scope: &IdempotencyScope,
    route: &str,
    request: Option<&IdempotencyRequest>,
    status: i16,
    body: Value,
    ttl: u64,
) -> Result<(), KernelError> {
    let Some(request) = request else {
        return Ok(());
    };
    sqlx::query("INSERT INTO runtime.idempotency_keys (scope_key,http_method,route_template,idempotency_key,tenant_id,request_sha256,status_code,response_body,expires_at) VALUES ($1,'POST',$2,$3,$4,$5,$6,$7,now()+$8::double precision*interval '1 second')")
        .bind(scope.storage_key()).bind(route).bind(request.key.as_str()).bind(scope.tenant_id().map(|id| id.as_uuid()))
        .bind(request.digest.as_bytes().as_slice()).bind(status).bind(body).bind(ttl as f64).execute(conn).await?;
    Ok(())
}
