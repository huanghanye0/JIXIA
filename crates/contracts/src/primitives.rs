use crate::error::ContractError;
use core::fmt;
use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize, Serializer};

macro_rules! validated_string {
    ($name:ident, $doc:literal, $validate:expr) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(String);

        impl $name {
            pub fn parse(raw: &str) -> Result<Self, ContractError> {
                let validator: fn(&str) -> bool = $validate;
                if validator(raw) {
                    Ok(Self(raw.to_owned()))
                } else {
                    Err(ContractError::ValidationFailed {
                        reason: concat!("invalid ", $doc),
                    })
                }
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0)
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

fn is_lower_slug_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

pub fn is_valid_slug(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > 64 {
        return false;
    }
    raw.split('-').all(is_lower_slug_segment)
}

fn is_identifier_segment(segment: &str) -> bool {
    let mut bytes = segment.bytes();
    match bytes.next() {
        Some(first) if first.is_ascii_lowercase() => {}
        _ => return false,
    }
    bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub fn is_valid_capability(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > 128 {
        return false;
    }
    let segments: Vec<&str> = raw.split('.').collect();
    segments.len() == 3
        && segments
            .iter()
            .all(|segment| is_identifier_segment(segment))
}

pub fn is_valid_event_type(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > 128 {
        return false;
    }
    let segments: Vec<&str> = raw.split('.').collect();
    segments.len() == 2
        && segments
            .iter()
            .all(|segment| is_identifier_segment(segment))
}

pub fn is_valid_resource_kind(raw: &str) -> bool {
    !raw.is_empty() && raw.len() <= 64 && is_identifier_segment(raw)
}

pub fn is_valid_reason_code(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > 128 {
        return false;
    }
    raw.split('.').all(is_identifier_segment)
}

validated_string!(Slug, "Slug", is_valid_slug);
validated_string!(CapabilityId, "CapabilityId", is_valid_capability);
validated_string!(EventType, "EventType", is_valid_event_type);
validated_string!(ResourceKind, "ResourceKind", is_valid_resource_kind);
validated_string!(ReasonCode, "ReasonCode", is_valid_reason_code);
