use crate::error::ContractError;
use core::fmt;
use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize, Serializer};
use uuid::Uuid;

pub const PREFIXED_ID_LEN: usize = 40;

fn is_lower_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}

fn validate_uuid_text(text: &str, require_v7: bool) -> Result<Uuid, ContractError> {
    let bytes = text.as_bytes();
    if bytes.len() != 36 {
        return Err(ContractError::InvalidIdentifier {
            reason: "uuid must be 36 characters",
        });
    }
    for (index, &byte) in bytes.iter().enumerate() {
        if matches!(index, 8 | 13 | 18 | 23) {
            if byte != b'-' {
                return Err(ContractError::InvalidIdentifier {
                    reason: "uuid must use canonical hyphens",
                });
            }
        } else if !is_lower_hex(byte) {
            return Err(ContractError::InvalidIdentifier {
                reason: "uuid must use lowercase hexadecimal",
            });
        }
    }
    if require_v7 {
        if bytes[14] != b'7' {
            return Err(ContractError::InvalidIdentifier {
                reason: "uuid version must be 7",
            });
        }
        if !matches!(bytes[19], b'8' | b'9' | b'a' | b'b') {
            return Err(ContractError::InvalidIdentifier {
                reason: "uuid variant must be RFC 9562",
            });
        }
    }
    Uuid::parse_str(text).map_err(|_| ContractError::InvalidIdentifier {
        reason: "uuid is not parseable",
    })
}

fn parse_raw_prefixed(raw: &str) -> Result<(&'static str, Uuid), ContractError> {
    let bytes = raw.as_bytes();
    if bytes.len() != PREFIXED_ID_LEN {
        return Err(ContractError::InvalidIdentifier {
            reason: "prefixed identifier must be 40 characters",
        });
    }
    if bytes[3] != b'_' {
        return Err(ContractError::InvalidIdentifier {
            reason: "prefixed identifier must contain underscore at index 3",
        });
    }
    let prefix: &'static str = match &raw[..4] {
        "tnt_" => "tnt_",
        "org_" => "org_",
        "usr_" => "usr_",
        "agt_" => "agt_",
        "svc_" => "svc_",
        "crd_" => "crd_",
        "spc_" => "spc_",
        "mbr_" => "mbr_",
        "pol_" => "pol_",
        "cfg_" => "cfg_",
        "rol_" => "rol_",
        "prm_" => "prm_",
        "asn_" => "asn_",
        "del_" => "del_",
        "res_" => "res_",
        "aud_" => "aud_",
        "evt_" => "evt_",
        "apr_" => "apr_",
        "run_" => "run_",
        _ => {
            return Err(ContractError::InvalidIdentifier {
                reason: "unknown identifier prefix",
            })
        }
    };
    let uuid = validate_uuid_text(&raw[4..], true)?;
    Ok((prefix, uuid))
}

pub fn parse_any_entity_id(raw: &str) -> Result<(), ContractError> {
    parse_raw_prefixed(raw).map(|_| ())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrincipalKind {
    Human,
    Agent,
    Service,
}

impl PrincipalKind {
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Human => "usr_",
            Self::Agent => "agt_",
            Self::Service => "svc_",
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Agent => "agent",
            Self::Service => "service",
        }
    }
}

impl fmt::Display for PrincipalKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

macro_rules! single_prefix_id {
    ($name:ident, $prefix:literal, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(Uuid);

        impl $name {
            pub const PREFIX: &'static str = $prefix;

            pub fn new_v7() -> Self {
                Self(Uuid::now_v7())
            }

            pub fn parse(raw: &str) -> Result<Self, ContractError> {
                let (prefix, uuid) = parse_raw_prefixed(raw)?;
                if prefix != $prefix {
                    return Err(ContractError::InvalidIdentifier {
                        reason: "identifier prefix mismatch",
                    });
                }
                Ok(Self(uuid))
            }

            pub const fn as_uuid(&self) -> Uuid {
                self.0
            }

            pub fn to_external(&self) -> String {
                format!("{}{}", $prefix, self.0.hyphenated())
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}{}", $prefix, self.0.hyphenated())
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.to_external())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let raw = String::deserialize(deserializer)?;
                Self::parse(&raw).map_err(de::Error::custom)
            }
        }
    };
}

single_prefix_id!(TenantId, "tnt_", "Tenant identifier (tnt_ prefix).");
single_prefix_id!(
    OrganizationId,
    "org_",
    "Organization identifier (org_ prefix)."
);
single_prefix_id!(CredentialId, "crd_", "Credential identifier (crd_ prefix).");
single_prefix_id!(SpaceId, "spc_", "Space identifier (spc_ prefix).");
single_prefix_id!(MembershipId, "mbr_", "Membership identifier (mbr_ prefix).");
single_prefix_id!(
    SpacePolicyId,
    "pol_",
    "Space policy identifier (pol_ prefix)."
);
single_prefix_id!(
    SpaceConfigId,
    "cfg_",
    "Space configuration identifier (cfg_ prefix)."
);
single_prefix_id!(RoleId, "rol_", "Role identifier (rol_ prefix).");
single_prefix_id!(PermissionId, "prm_", "Permission identifier (prm_ prefix).");
single_prefix_id!(
    RoleAssignmentId,
    "asn_",
    "Role assignment identifier (asn_ prefix)."
);
single_prefix_id!(
    DelegationGrantId,
    "del_",
    "Delegation grant identifier (del_ prefix)."
);
single_prefix_id!(ResourceId, "res_", "Resource identifier (res_ prefix).");
single_prefix_id!(AuditLogId, "aud_", "Audit log identifier (aud_ prefix).");
single_prefix_id!(EventId, "evt_", "Event identifier (evt_ prefix).");
single_prefix_id!(
    ApprovalRequestId,
    "apr_",
    "Approval request identifier (apr_ prefix)."
);
single_prefix_id!(AgentRunId, "run_", "Agent run identifier (run_ prefix).");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PrincipalId {
    uuid: Uuid,
    kind: PrincipalKind,
}

impl PrincipalId {
    pub fn new_v7(kind: PrincipalKind) -> Self {
        Self {
            uuid: Uuid::now_v7(),
            kind,
        }
    }

    pub fn parse(raw: &str) -> Result<Self, ContractError> {
        let (prefix, uuid) = parse_raw_prefixed(raw)?;
        let kind = match prefix {
            "usr_" => PrincipalKind::Human,
            "agt_" => PrincipalKind::Agent,
            "svc_" => PrincipalKind::Service,
            _ => {
                return Err(ContractError::InvalidIdentifier {
                    reason: "principal identifier prefix must be usr_, agt_ or svc_",
                })
            }
        };
        Ok(Self { uuid, kind })
    }

    pub const fn kind(&self) -> PrincipalKind {
        self.kind
    }

    pub const fn as_uuid(&self) -> Uuid {
        self.uuid
    }

    pub fn to_external(&self) -> String {
        format!("{}{}", self.kind.prefix(), self.uuid.hyphenated())
    }
}

impl fmt::Display for PrincipalId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.kind.prefix(), self.uuid.hyphenated())
    }
}

impl Serialize for PrincipalId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_external())
    }
}

impl<'de> Deserialize<'de> for PrincipalId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(de::Error::custom)
    }
}

/// A canonical lowercase UUID in hyphenated form, used for correlation and causation identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UuidString(Uuid);

impl UuidString {
    pub fn parse(raw: &str) -> Result<Self, ContractError> {
        validate_uuid_text(raw, false).map(Self)
    }

    pub fn new_v7() -> Self {
        Self(Uuid::now_v7())
    }

    pub const fn as_uuid(&self) -> Uuid {
        self.0
    }
}

impl fmt::Display for UuidString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.hyphenated())
    }
}

impl Serialize for UuidString {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for UuidString {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(de::Error::custom)
    }
}

/// Strictly validated prefixed identifier accepted by event payloads.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AnyEntityId(String);

impl AnyEntityId {
    pub fn parse(raw: &str) -> Result<Self, ContractError> {
        parse_any_entity_id(raw)?;
        Ok(Self(raw.to_owned()))
    }
}

impl fmt::Display for AnyEntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for AnyEntityId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for AnyEntityId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(de::Error::custom)
    }
}
