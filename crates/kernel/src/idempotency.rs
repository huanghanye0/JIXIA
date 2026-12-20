use crate::KernelError;
use jixia_contracts::ErrorCode;
use jixia_domain_identity::{IdempotencyKey, IdempotencyMethod, IdempotencyScope, RequestDigest};
use serde_json::Value;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

#[derive(Clone)]
pub struct IdempotencyRequest {
    pub key: IdempotencyKey,
    pub digest: RequestDigest,
}

pub(crate) struct StoredResponse {
    pub status: i16,
    pub body: Value,
    pub ttl: u64,
}

pub fn request_digest(bytes: &[u8]) -> RequestDigest {
    RequestDigest::from_bytes(Sha256::digest(bytes).into())
}

fn update_length_prefixed(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
}

pub fn canonical_request_digest(
    method: IdempotencyMethod,
    route_template: &str,
    path_params: &[(&str, &str)],
    implicit_identity: Option<&str>,
    raw_body: &[u8],
) -> RequestDigest {
    let mut hasher = Sha256::new();
    update_length_prefixed(&mut hasher, b"jixia-idempotency-v1");
    update_length_prefixed(&mut hasher, method.as_str().as_bytes());
    update_length_prefixed(&mut hasher, route_template.as_bytes());
    hasher.update((path_params.len() as u64).to_be_bytes());
    for (name, value) in path_params {
        update_length_prefixed(&mut hasher, name.as_bytes());
        update_length_prefixed(&mut hasher, value.as_bytes());
    }
    match implicit_identity {
        Some(identity) => {
            hasher.update([1_u8]);
            update_length_prefixed(&mut hasher, identity.as_bytes());
        }
        None => hasher.update([0_u8]),
    }
    update_length_prefixed(&mut hasher, raw_body);
    RequestDigest::from_bytes(hasher.finalize().into())
}

pub(crate) async fn lock_request(
    conn: &mut sqlx::PgConnection,
    scope: &IdempotencyScope,
    method: IdempotencyMethod,
    route: &str,
    request: Option<&IdempotencyRequest>,
) -> Result<(), KernelError> {
    let Some(request) = request else {
        return Ok(());
    };
    let scope_key = scope.storage_key();
    let method_text = method.as_str();
    let lock = request_digest(
        &serde_json::to_vec(&(scope_key.as_str(), method_text, route, request.key.as_str()))
            .map_err(|_| KernelError::Crypto)?,
    );
    let mut lock_bytes = [0_u8; 8];
    lock_bytes.copy_from_slice(&lock.as_bytes()[..8]);
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(i64::from_be_bytes(lock_bytes))
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub(crate) async fn replay(
    conn: &mut sqlx::PgConnection,
    scope: &IdempotencyScope,
    method: IdempotencyMethod,
    route: &str,
    request: Option<&IdempotencyRequest>,
) -> Result<Option<Value>, KernelError> {
    lock_request(&mut *conn, scope, method, route, request).await?;
    let Some(request) = request else {
        return Ok(None);
    };
    let scope_key = scope.storage_key();
    let method_text = method.as_str();
    sqlx::query("DELETE FROM runtime.idempotency_keys WHERE scope_key=$1 AND http_method=$2 AND route_template=$3 AND idempotency_key=$4 AND expires_at<=now()")
        .bind(&scope_key)
        .bind(method_text)
        .bind(route)
        .bind(request.key.as_str())
        .execute(&mut *conn)
        .await?;
    let stored: Option<(Vec<u8>, Value)> = sqlx::query_as("SELECT request_sha256, response_body FROM runtime.idempotency_keys WHERE scope_key=$1 AND http_method=$2 AND route_template=$3 AND idempotency_key=$4")
        .bind(&scope_key)
        .bind(method_text)
        .bind(route)
        .bind(request.key.as_str())
        .fetch_optional(conn)
        .await?;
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
    method: IdempotencyMethod,
    route: &str,
    request: Option<&IdempotencyRequest>,
    response: StoredResponse,
) -> Result<(), KernelError> {
    let Some(request) = request else {
        return Ok(());
    };
    sqlx::query("INSERT INTO runtime.idempotency_keys (scope_key,http_method,route_template,idempotency_key,tenant_id,request_sha256,status_code,response_body,expires_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,now()+$9::double precision*interval '1 second')")
        .bind(scope.storage_key())
        .bind(method.as_str())
        .bind(route)
        .bind(request.key.as_str())
        .bind(scope.tenant_id().map(|id| id.as_uuid()))
        .bind(request.digest.as_bytes().as_slice())
        .bind(response.status)
        .bind(response.body)
        .bind(response.ttl as f64)
        .execute(conn)
        .await?;
    Ok(())
}
