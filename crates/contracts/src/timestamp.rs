use crate::error::ContractError;
use core::fmt;
use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize, Serializer};

pub fn parse_utc_timestamp(raw: &str) -> Result<jiff::Timestamp, ContractError> {
    let bytes = raw.as_bytes();
    if bytes.len() < 20 || bytes.len() > 30 {
        return Err(ContractError::InvalidTimestamp);
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
        || bytes[bytes.len() - 1] != b'Z'
    {
        return Err(ContractError::InvalidTimestamp);
    }
    let is_digit = |b: u8| b.is_ascii_digit();
    if !bytes[..4].iter().all(|&b| is_digit(b))
        || !bytes[5..7].iter().all(|&b| is_digit(b))
        || !bytes[8..10].iter().all(|&b| is_digit(b))
        || !bytes[11..13].iter().all(|&b| is_digit(b))
        || !bytes[14..16].iter().all(|&b| is_digit(b))
        || !bytes[17..19].iter().all(|&b| is_digit(b))
    {
        return Err(ContractError::InvalidTimestamp);
    }
    let digits = |range: core::ops::Range<usize>| -> u32 {
        raw[range]
            .bytes()
            .fold(0_u32, |acc, b| acc * 10 + u32::from(b - b'0'))
    };
    let year = digits(0..4);
    let month = digits(5..7);
    let day = digits(8..10);
    let hour = digits(11..13);
    let minute = digits(14..16);
    let second = digits(17..19);
    if year == 0
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return Err(ContractError::InvalidTimestamp);
    }
    if bytes.len() > 20 {
        if bytes[19] != b'.' {
            return Err(ContractError::InvalidTimestamp);
        }
        let fraction_len = bytes.len() - 21;
        if fraction_len == 0 || fraction_len > 9 {
            return Err(ContractError::InvalidTimestamp);
        }
        if !bytes[20..bytes.len() - 1].iter().all(|&b| is_digit(b)) {
            return Err(ContractError::InvalidTimestamp);
        }
    }
    raw.parse::<jiff::Timestamp>()
        .map_err(|_| ContractError::InvalidTimestamp)
}

/// Wire timestamp constrained to canonical RFC 3339 UTC `Z` form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct UtcTimestamp(jiff::Timestamp);

impl UtcTimestamp {
    pub fn parse(raw: &str) -> Result<Self, ContractError> {
        parse_utc_timestamp(raw).map(Self)
    }

    pub const fn from_jiff(timestamp: jiff::Timestamp) -> Self {
        Self(timestamp)
    }

    pub const fn as_jiff(&self) -> jiff::Timestamp {
        self.0
    }

    pub fn to_canonical_string(&self) -> String {
        self.0.to_string()
    }
}

impl fmt::Display for UtcTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Serialize for UtcTimestamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_canonical_string())
    }
}

impl<'de> Deserialize<'de> for UtcTimestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(de::Error::custom)
    }
}
