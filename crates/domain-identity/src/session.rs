use crate::{BoxFuture, IdentityError};
use core::fmt;
use jixia_contracts::{PrincipalId, TenantId, UtcTimestamp, UuidString};

pub const SESSION_TOKEN_PREFIX: &str = "jxk_";
pub const SESSION_TOKEN_TENANT_HEX_LEN: usize = 32;
pub const SESSION_TOKEN_RANDOM_B64_LEN: usize = 43;
pub const SESSION_TOKEN_LEN: usize = 80;
pub const SESSION_TOKEN_HASH_LEN: usize = 32;

fn is_lower_hex_byte(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}

fn is_base64url_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'
}

fn base64url_index(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

/// Opaque self-locating tenant session token:
/// `jxk_<32 lowercase hex tenant uuid>.<43 base64url random bytes>`.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionToken {
    raw: String,
    tenant_id: TenantId,
}

impl SessionToken {
    pub fn parse(raw: &str) -> Result<Self, IdentityError> {
        let bytes = raw.as_bytes();
        if bytes.len() != SESSION_TOKEN_LEN || !raw.starts_with(SESSION_TOKEN_PREFIX) {
            return Err(IdentityError::MalformedSessionToken);
        }
        let tenant_hex = &bytes[4..4 + SESSION_TOKEN_TENANT_HEX_LEN];
        if !tenant_hex.iter().all(|byte| is_lower_hex_byte(*byte)) {
            return Err(IdentityError::MalformedSessionToken);
        }
        if bytes[4 + SESSION_TOKEN_TENANT_HEX_LEN] != b'.' {
            return Err(IdentityError::MalformedSessionToken);
        }
        let random_start = 5 + SESSION_TOKEN_TENANT_HEX_LEN;
        let random_bytes = &bytes[random_start..];
        if random_bytes.len() != SESSION_TOKEN_RANDOM_B64_LEN
            || !random_bytes.iter().all(|byte| is_base64url_byte(*byte))
        {
            return Err(IdentityError::MalformedSessionToken);
        }
        let last_index = base64url_index(random_bytes[random_bytes.len() - 1]);
        if !matches!(last_index, Some(index) if index % 4 == 0) {
            return Err(IdentityError::MalformedSessionToken);
        }
        let tenant_hex = match core::str::from_utf8(tenant_hex) {
            Ok(value) => value,
            Err(_) => return Err(IdentityError::MalformedSessionToken),
        };
        let uuid_text = format!(
            "{}-{}-{}-{}-{}",
            &tenant_hex[0..8],
            &tenant_hex[8..12],
            &tenant_hex[12..16],
            &tenant_hex[16..20],
            &tenant_hex[20..32]
        );
        let tenant_id = TenantId::parse(&format!("tnt_{uuid_text}"))
            .map_err(|_| IdentityError::MalformedSessionToken)?;
        Ok(Self {
            raw: raw.to_owned(),
            tenant_id,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.raw
    }

    pub const fn tenant_id(&self) -> TenantId {
        self.tenant_id
    }
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken([REDACTED])")
    }
}

/// 32-byte HMAC-SHA256 digest stored for a session token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionTokenDigest([u8; SESSION_TOKEN_HASH_LEN]);

impl SessionTokenDigest {
    pub const fn from_bytes(bytes: [u8; SESSION_TOKEN_HASH_LEN]) -> Self {
        Self(bytes)
    }

    pub fn from_slice(bytes: &[u8]) -> Result<Self, IdentityError> {
        let array: [u8; SESSION_TOKEN_HASH_LEN] = bytes
            .try_into()
            .map_err(|_| IdentityError::MalformedSessionToken)?;
        Ok(Self(array))
    }

    pub const fn as_bytes(&self) -> &[u8; SESSION_TOKEN_HASH_LEN] {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionStatus {
    Active,
    Revoked,
}

impl SessionStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Revoked => "revoked",
        }
    }
}

pub fn parse_session_status(raw: &str) -> Result<SessionStatus, IdentityError> {
    match raw {
        "active" => Ok(SessionStatus::Active),
        "revoked" => Ok(SessionStatus::Revoked),
        _ => Err(IdentityError::ValidationFailed {
            reason: "unknown session status",
        }),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthSession {
    pub id: UuidString,
    pub tenant_id: TenantId,
    pub principal_id: PrincipalId,
    pub token_hash: SessionTokenDigest,
    pub status: SessionStatus,
    pub expires_at: UtcTimestamp,
    pub revoked_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAuthSession {
    pub tenant_id: TenantId,
    pub principal_id: PrincipalId,
    pub token_hash: SessionTokenDigest,
    pub expires_at: UtcTimestamp,
}

/// Persistence port for `runtime.auth_sessions`.
pub trait SessionRepository: Send + Sync {
    fn create<'a>(
        &'a self,
        session: NewAuthSession,
    ) -> BoxFuture<'a, Result<AuthSession, IdentityError>>;

    fn find_active_by_token_hash<'a>(
        &'a self,
        tenant_id: TenantId,
        token_hash: SessionTokenDigest,
    ) -> BoxFuture<'a, Result<Option<AuthSession>, IdentityError>>;

    fn revoke<'a>(
        &'a self,
        tenant_id: TenantId,
        session_id: UuidString,
    ) -> BoxFuture<'a, Result<AuthSession, IdentityError>>;
}
