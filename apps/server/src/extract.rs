use crate::problem::HttpError;
use axum::{
    body::Bytes,
    extract::{FromRequest, Request},
};
use http::{header, HeaderMap};
use jixia_domain_identity::{IdempotencyKey, RequestDigest};
use jixia_kernel::idempotency::{request_digest, IdempotencyRequest};
use serde::de::DeserializeOwned;

pub struct StrictJson<T> {
    pub value: T,
    pub digest: RequestDigest,
}

impl<S, T> FromRequest<S> for StrictJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = HttpError;
    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let content_type = req
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next());
        if !content_type.is_some_and(|v| {
            v == "application/json" || (v.starts_with("application/") && v.ends_with("+json"))
        }) {
            return Err(HttpError::validation());
        }
        let bytes = Bytes::from_request(req, state)
            .await
            .map_err(|_| HttpError::validation())?;
        let value = serde_json::from_slice(&bytes).map_err(|_| HttpError::validation())?;
        Ok(Self {
            value,
            digest: request_digest(&bytes),
        })
    }
}

pub fn idempotency(
    headers: &HeaderMap,
    digest: RequestDigest,
) -> Result<Option<IdempotencyRequest>, HttpError> {
    let mut values = headers.get_all("idempotency-key").iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(HttpError::validation());
    }
    let value = value.to_str().map_err(|_| HttpError::validation())?;
    let key = IdempotencyKey::parse(value).map_err(|_| HttpError::validation())?;
    Ok(Some(IdempotencyRequest { key, digest }))
}
