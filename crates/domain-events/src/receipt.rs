use crate::error::EventsError;
use core::fmt;
use jixia_contracts::{EventId, TenantId};

const MAX_CONSUMER_NAME_LEN: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConsumerName(String);

impl ConsumerName {
    pub fn parse(raw: &str) -> Result<Self, EventsError> {
        let bytes = raw.as_bytes();
        if bytes.is_empty() || bytes.len() > MAX_CONSUMER_NAME_LEN {
            return Err(EventsError::InvalidConsumerName);
        }
        let mut segment_start = true;
        for &byte in bytes {
            if byte == b'.' {
                if segment_start {
                    return Err(EventsError::InvalidConsumerName);
                }
                segment_start = true;
            } else if byte.is_ascii_lowercase() {
                segment_start = false;
            } else if byte.is_ascii_digit() || byte == b'_' {
                if segment_start {
                    return Err(EventsError::InvalidConsumerName);
                }
            } else {
                return Err(EventsError::InvalidConsumerName);
            }
        }
        if segment_start {
            return Err(EventsError::InvalidConsumerName);
        }
        Ok(Self(raw.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ConsumerName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReceiptKey {
    pub tenant_id: TenantId,
    pub consumer_name: ConsumerName,
    pub event_id: EventId,
}

pub fn receipt_key(tenant_id: TenantId, consumer: &ConsumerName, event_id: EventId) -> ReceiptKey {
    ReceiptKey {
        tenant_id,
        consumer_name: consumer.clone(),
        event_id,
    }
}
