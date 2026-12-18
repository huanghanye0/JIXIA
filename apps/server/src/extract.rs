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
            .and_then(|v| v.to_str().ok());
        if !content_type.is_some_and(is_json_media_type) {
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
    Ok(idempotency_key(headers)?.map(|key| IdempotencyRequest { key, digest }))
}

pub fn idempotency_key(headers: &HeaderMap) -> Result<Option<IdempotencyKey>, HttpError> {
    let mut values = headers.get_all("idempotency-key").iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(HttpError::validation());
    }
    let value = value.to_str().map_err(|_| HttpError::validation())?;
    let key = IdempotencyKey::parse(value).map_err(|_| HttpError::validation())?;
    Ok(Some(key))
}

fn is_json_media_type(value: &str) -> bool {
    let media_type = value
        .split(';')
        .next()
        .unwrap_or_default()
        .trim_matches([' ', '\t']);
    let Some((kind, subtype)) = media_type.split_once('/') else {
        return false;
    };
    if !kind.eq_ignore_ascii_case("application")
        || subtype.is_empty()
        || !subtype.bytes().all(is_token_byte)
    {
        return false;
    }
    subtype.eq_ignore_ascii_case("json")
        || (subtype.len() > "+json".len()
            && subtype[subtype.len() - "+json".len()..].eq_ignore_ascii_case("+json"))
}

fn is_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}
