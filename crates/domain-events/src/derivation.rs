use crate::error::EventsError;
use jixia_contracts::{EventId, UuidString, MAX_EVENT_HOP_COUNT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostEventRef {
    pub event_id: EventId,
    pub correlation_id: UuidString,
    pub hop_count: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DerivedEventPlan {
    pub causation_id: UuidString,
    pub hop_count: u8,
    pub correlation_id: UuidString,
}

pub fn plan_derived_event(parent: &HostEventRef) -> Result<DerivedEventPlan, EventsError> {
    if parent.hop_count >= MAX_EVENT_HOP_COUNT {
        return Err(EventsError::HopLimitExceeded);
    }
    let next_hop_count = parent.hop_count + 1;
    let causation_raw = parent.event_id.as_uuid().to_string();
    let causation_id = UuidString::parse(&causation_raw)?;
    Ok(DerivedEventPlan {
        causation_id,
        hop_count: next_hop_count,
        correlation_id: parent.correlation_id,
    })
}
