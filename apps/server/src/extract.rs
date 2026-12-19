use crate::problem::HttpError;
use axum::{
    body::Bytes,
    extract::{FromRequest, FromRequestParts, Request},
};
use http::request::Parts;
use http::{header, HeaderMap};
use jixia_contracts::pagination::{CursorEntity, KeysetCursor, PageLimit, MAX_CURSOR_LEN};
use jixia_domain_identity::{IdempotencyKey, IdempotencyMethod, RequestDigest};
use jixia_kernel::idempotency::{canonical_request_digest, request_digest, IdempotencyRequest};
use serde::de::DeserializeOwned;

pub struct StrictJson<T> {
    pub value: T,
    pub digest: RequestDigest,
    pub raw_body: Vec<u8>,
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
        let value = serde_json::from_slice(&bytes).map_err(|error| {
            if error.to_string().contains("INVALID_DELEGATION") {
                HttpError::validation_detail("INVALID_DELEGATION: invalid delegation request")
            } else {
                HttpError::validation()
            }
        })?;
        Ok(Self {
            value,
            digest: request_digest(&bytes),
            raw_body: bytes.to_vec(),
        })
    }
}

pub struct EmptyQueryExtractor;

impl<S> FromRequestParts<S> for EmptyQueryExtractor
where
    S: Send + Sync,
{
    type Rejection = HttpError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        if parts.uri.query().is_some_and(|query| !query.is_empty()) {
            return Err(HttpError::validation());
        }
        Ok(Self)
    }
}

pub struct PageQueryExtractor {
    cursor: Option<String>,
    limit: PageLimit,
}

impl PageQueryExtractor {
    pub const fn limit(&self) -> PageLimit {
        self.limit
    }

    pub fn decode_cursor(&self, entity: CursorEntity) -> Result<Option<KeysetCursor>, HttpError> {
        self.cursor
            .as_deref()
            .map(|raw| KeysetCursor::decode(raw, entity).map_err(|_| HttpError::validation()))
            .transpose()
    }
}

impl<S> FromRequestParts<S> for PageQueryExtractor
where
    S: Send + Sync,
{
    type Rejection = HttpError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let query = parts.uri.query().unwrap_or("");
        let mut cursor = None;
        let mut limit = PageLimit::default();
        let mut limit_seen = false;
        if !query.is_empty() {
            for pair in query.split('&') {
                let Some((key, value)) = pair.split_once('=') else {
                    return Err(HttpError::validation());
                };
                if value.is_empty() {
                    return Err(HttpError::validation());
                }
                match key {
                    "cursor" => {
                        if cursor.is_some() || value.len() > MAX_CURSOR_LEN {
                            return Err(HttpError::validation());
                        }
                        cursor = Some(value.to_owned());
                    }
                    "limit" => {
                        if limit_seen || !value.bytes().all(|byte| byte.is_ascii_digit()) {
                            return Err(HttpError::validation());
                        }
                        limit_seen = true;
                        let parsed = value.parse::<u32>().map_err(|_| HttpError::validation())?;
                        limit = PageLimit::new(parsed).map_err(|_| HttpError::validation())?;
                    }
                    _ => return Err(HttpError::validation()),
                }
            }
        }
        Ok(Self { cursor, limit })
    }
}

pub fn canonical_idempotency(
    headers: &HeaderMap,
    method: IdempotencyMethod,
    route_template: &str,
    path_params: &[(&str, &str)],
    implicit_identity: Option<&str>,
    raw_body: &[u8],
) -> Result<Option<IdempotencyRequest>, HttpError> {
    let Some(key) = idempotency_key(headers)? else {
        return Ok(None);
    };
    Ok(Some(IdempotencyRequest {
        key,
        digest: canonical_request_digest(
            method,
            route_template,
            path_params,
            implicit_identity,
            raw_body,
        ),
    }))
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
