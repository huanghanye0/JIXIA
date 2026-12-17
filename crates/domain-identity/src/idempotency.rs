use crate::{BoxFuture, IdentityError};
use jixia_contracts::{TenantId, UtcTimestamp};

pub const IDEMPOTENCY_KEY_MAX_LEN: usize = 128;
pub const ROUTE_TEMPLATE_MAX_LEN: usize = 200;
pub const SCOPE_KEY_MAX_LEN: usize = 64;
pub const SYSTEM_SCOPE_KEY: &str = "system";
pub const PREAUTH_SCOPE_KEY: &str = "preauth";
pub const TENANT_SCOPE_PREFIX: &str = "tnt_";
pub const REQUEST_DIGEST_LEN: usize = 32;
pub const MIN_STATUS_CODE: u16 = 100;
pub const MAX_STATUS_CODE: u16 = 599;

pub fn is_valid_idempotency_key(raw: &str) -> bool {
    (1..=IDEMPOTENCY_KEY_MAX_LEN).contains(&raw.len())
        && raw.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
}

pub fn is_valid_route_template(raw: &str) -> bool {
    let length = raw.chars().count();
    (1..=ROUTE_TEMPLATE_MAX_LEN).contains(&length)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IdempotencyKey(String);

impl IdempotencyKey {
    pub fn parse(raw: &str) -> Result<Self, IdentityError> {
        if is_valid_idempotency_key(raw) {
            Ok(Self(raw.to_owned()))
        } else {
            Err(IdentityError::InvalidIdempotencyKey)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdempotencyMethod {
    Post,
    Put,
    Patch,
    Delete,
}

impl IdempotencyMethod {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, IdentityError> {
        match raw {
            "POST" => Ok(Self::Post),
            "PUT" => Ok(Self::Put),
            "PATCH" => Ok(Self::Patch),
            "DELETE" => Ok(Self::Delete),
            _ => Err(IdentityError::InvalidIdempotencyRecord {
                reason: "unsupported idempotency HTTP method",
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IdempotencyScope {
    System,
    Preauth,
    Tenant(TenantId),
}

impl IdempotencyScope {
    /// Storage scope key matching the database CHECK constraint.
    pub fn storage_key(&self) -> String {
        match self {
            Self::System => SYSTEM_SCOPE_KEY.to_owned(),
            Self::Preauth => PREAUTH_SCOPE_KEY.to_owned(),
            Self::Tenant(tenant_id) => tenant_id.to_external(),
        }
    }

    pub fn from_storage_key(key: &str) -> Result<Self, IdentityError> {
        match key {
            SYSTEM_SCOPE_KEY => Ok(Self::System),
            PREAUTH_SCOPE_KEY => Ok(Self::Preauth),
            other if other.starts_with(TENANT_SCOPE_PREFIX) => {
                let tenant_id =
                    TenantId::parse(other).map_err(|_| IdentityError::InvalidIdempotencyScope)?;
                if other.len() > SCOPE_KEY_MAX_LEN || other != tenant_id.to_external() {
                    return Err(IdentityError::InvalidIdempotencyScope);
                }
                Ok(Self::Tenant(tenant_id))
            }
            _ => Err(IdentityError::InvalidIdempotencyScope),
        }
    }

    pub const fn tenant_id(&self) -> Option<TenantId> {
        match self {
            Self::Tenant(tenant_id) => Some(*tenant_id),
            Self::System | Self::Preauth => None,
        }
    }

    pub fn is_consistent_with(&self, tenant_id: Option<TenantId>) -> bool {
        match (self, tenant_id) {
            (Self::System | Self::Preauth, None) => true,
            (Self::Tenant(left), Some(right)) => *left == right,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RequestDigest([u8; REQUEST_DIGEST_LEN]);

impl RequestDigest {
    pub const fn from_bytes(bytes: [u8; REQUEST_DIGEST_LEN]) -> Self {
        Self(bytes)
    }

    pub fn from_slice(bytes: &[u8]) -> Result<Self, IdentityError> {
        let array: [u8; REQUEST_DIGEST_LEN] =
            bytes
                .try_into()
                .map_err(|_| IdentityError::InvalidIdempotencyRecord {
                    reason: "request digest must be 32 bytes",
                })?;
        Ok(Self(array))
    }

    pub const fn as_bytes(&self) -> &[u8; REQUEST_DIGEST_LEN] {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdempotencyRecord {
    pub scope: IdempotencyScope,
    pub http_method: IdempotencyMethod,
    pub route_template: String,
    pub idempotency_key: IdempotencyKey,
    pub request_sha256: RequestDigest,
    pub status_code: u16,
    pub response_body: String,
    pub created_at: UtcTimestamp,
    pub expires_at: UtcTimestamp,
}

impl IdempotencyRecord {
    pub fn validate(&self) -> Result<(), IdentityError> {
        if !is_valid_route_template(&self.route_template) {
            return Err(IdentityError::InvalidIdempotencyRecord {
                reason: "route template must be 1 to 200 characters",
            });
        }
        if !(MIN_STATUS_CODE..=MAX_STATUS_CODE).contains(&self.status_code) {
            return Err(IdentityError::InvalidIdempotencyRecord {
                reason: "status code must be between 100 and 599",
            });
        }
        let scope_key = self.scope.storage_key();
        if scope_key.is_empty() || scope_key.chars().count() > SCOPE_KEY_MAX_LEN {
            return Err(IdentityError::InvalidIdempotencyScope);
        }
        Ok(())
    }
}

/// Persistence port for `runtime.idempotency_keys`.
pub trait IdempotencyRepository: Send + Sync {
    fn find_entry<'a>(
        &'a self,
        scope: IdempotencyScope,
        http_method: IdempotencyMethod,
        route_template: String,
        idempotency_key: IdempotencyKey,
    ) -> BoxFuture<'a, Result<Option<IdempotencyRecord>, IdentityError>>;

    fn insert_entry<'a>(
        &'a self,
        record: IdempotencyRecord,
    ) -> BoxFuture<'a, Result<(), IdentityError>>;

    fn delete_expired<'a>(&'a self, now: UtcTimestamp)
        -> BoxFuture<'a, Result<u64, IdentityError>>;
}
