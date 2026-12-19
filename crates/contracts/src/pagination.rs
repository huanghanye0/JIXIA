use crate::error::ContractError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const DEFAULT_PAGE_LIMIT: u32 = 20;
pub const MIN_PAGE_LIMIT: u32 = 1;
pub const MAX_PAGE_LIMIT: u32 = 100;
pub const MAX_CURSOR_LEN: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageLimit(u32);

impl PageLimit {
    pub fn new(value: u32) -> Result<Self, ContractError> {
        if (MIN_PAGE_LIMIT..=MAX_PAGE_LIMIT).contains(&value) {
            Ok(Self(value))
        } else {
            Err(ContractError::ValidationFailed {
                reason: "page limit must be between 1 and 100",
            })
        }
    }

    pub const fn value(self) -> u32 {
        self.0
    }
}

impl Default for PageLimit {
    fn default() -> Self {
        Self(DEFAULT_PAGE_LIMIT)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CursorEntity {
    Organization,
    Principal,
    Credential,
    OrganizationMembership,
    Space,
    SpaceMembership,
    SpacePolicy,
    Role,
    Permission,
    RoleAssignment,
    DelegationGrant,
    Resource,
    AuditLog,
}

impl CursorEntity {
    pub const ALL: [Self; 13] = [
        Self::Organization,
        Self::Principal,
        Self::Credential,
        Self::OrganizationMembership,
        Self::Space,
        Self::SpaceMembership,
        Self::SpacePolicy,
        Self::Role,
        Self::Permission,
        Self::RoleAssignment,
        Self::DelegationGrant,
        Self::Resource,
        Self::AuditLog,
    ];

    pub const fn tag(self) -> &'static str {
        match self {
            Self::Organization => "org",
            Self::Principal => "prn",
            Self::Credential => "crd",
            Self::OrganizationMembership => "omb",
            Self::Space => "spc",
            Self::SpaceMembership => "smb",
            Self::SpacePolicy => "pol",
            Self::Role => "rol",
            Self::Permission => "prm",
            Self::RoleAssignment => "asn",
            Self::DelegationGrant => "del",
            Self::Resource => "res",
            Self::AuditLog => "aud",
        }
    }
}

const BASE64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

fn base64url_encode(input: &[u8]) -> String {
    let mut output = String::with_capacity((input.len() * 4).div_ceil(3));
    for chunk in input.chunks(3) {
        let first = u32::from(chunk[0]);
        let second = chunk.get(1).copied().map(u32::from).unwrap_or(0);
        let third = chunk.get(2).copied().map(u32::from).unwrap_or(0);
        let combined = (first << 16) | (second << 8) | third;
        let indices = [
            (combined >> 18) & 0x3f,
            (combined >> 12) & 0x3f,
            (combined >> 6) & 0x3f,
            combined & 0x3f,
        ];
        let count = match chunk.len() {
            1 => 2,
            2 => 3,
            _ => 4,
        };
        for index in &indices[..count] {
            output.push(char::from(BASE64URL_ALPHABET[*index as usize]));
        }
    }
    output
}

fn base64url_decode(raw: &str) -> Result<Vec<u8>, ContractError> {
    if raw.is_empty() || raw.len() % 4 == 1 {
        return Err(ContractError::ValidationFailed {
            reason: "cursor must be canonical base64url without padding",
        });
    }
    let mut output = Vec::with_capacity(raw.len() * 3 / 4);
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for &byte in raw.as_bytes() {
        let Some(value) = base64url_value(byte) else {
            return Err(ContractError::ValidationFailed {
                reason: "cursor contains a non-base64url character",
            });
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    if bits > 0 {
        let mask = (1_u32 << bits) - 1;
        if buffer & mask != 0 {
            return Err(ContractError::ValidationFailed {
                reason: "cursor has non-canonical trailing bits",
            });
        }
    }
    Ok(output)
}

fn validate_uuid_v7(id: Uuid) -> Result<(), ContractError> {
    let simple = id.simple().to_string();
    let bytes = simple.as_bytes();
    if bytes.len() != 32 || bytes[12] != b'7' || !matches!(bytes[16], b'8' | b'9' | b'a' | b'b') {
        return Err(ContractError::ValidationFailed {
            reason: "cursor uuid must be RFC 9562 uuidv7",
        });
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeysetCursor {
    entity: CursorEntity,
    id: Uuid,
}

impl KeysetCursor {
    pub fn new(entity: CursorEntity, id: Uuid) -> Result<Self, ContractError> {
        validate_uuid_v7(id)?;
        Ok(Self { entity, id })
    }

    pub const fn entity(&self) -> CursorEntity {
        self.entity
    }

    pub const fn id(&self) -> Uuid {
        self.id
    }

    pub fn encode(&self) -> String {
        let plaintext = format!("v1:{}:{}", self.entity.tag(), self.id.simple());
        base64url_encode(plaintext.as_bytes())
    }

    pub fn decode(raw: &str, expected: CursorEntity) -> Result<Self, ContractError> {
        if raw.is_empty() || raw.len() > MAX_CURSOR_LEN {
            return Err(ContractError::ValidationFailed {
                reason: "cursor length is out of range",
            });
        }
        let decoded = base64url_decode(raw)?;
        let text = core::str::from_utf8(&decoded).map_err(|_| ContractError::ValidationFailed {
            reason: "cursor is not valid utf-8",
        })?;
        let mut segments = text.split(':');
        let (Some(version), Some(tag), Some(hex), None) = (
            segments.next(),
            segments.next(),
            segments.next(),
            segments.next(),
        ) else {
            return Err(ContractError::ValidationFailed {
                reason: "cursor must have three segments",
            });
        };
        if version != "v1" || tag != expected.tag() {
            return Err(ContractError::ValidationFailed {
                reason: "cursor version or entity tag mismatch",
            });
        }
        let hex_bytes = hex.as_bytes();
        if hex_bytes.len() != 32
            || !hex_bytes
                .iter()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
        {
            return Err(ContractError::ValidationFailed {
                reason: "cursor uuid must be 32 lowercase hex characters",
            });
        }
        if hex_bytes[12] != b'7' || !matches!(hex_bytes[16], b'8' | b'9' | b'a' | b'b') {
            return Err(ContractError::ValidationFailed {
                reason: "cursor uuid must be RFC 9562 uuidv7",
            });
        }
        let hyphenated = format!(
            "{}-{}-{}-{}-{}",
            &hex[0..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..32]
        );
        let id = Uuid::parse_str(&hyphenated).map_err(|_| ContractError::ValidationFailed {
            reason: "cursor uuid is not parseable",
        })?;
        Ok(Self {
            entity: expected,
            id,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListResponse<T> {
    pub items: Vec<T>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

impl<T> ListResponse<T> {
    pub const fn new(items: Vec<T>, next_cursor: Option<String>) -> Self {
        Self { items, next_cursor }
    }
}
