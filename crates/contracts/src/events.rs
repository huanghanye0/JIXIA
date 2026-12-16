use crate::error::ContractError;
use crate::id::{AnyEntityId, EventId, PrincipalId, TenantId, UuidString};
use crate::primitives::EventType;
use crate::timestamp::UtcTimestamp;
use serde::{Deserialize, Serialize};

pub const MAX_EVENT_HOP_COUNT: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityType {
    Tenant,
    Organization,
    Principal,
    Credential,
    Space,
    Membership,
    SpacePolicy,
    SpaceConfiguration,
    Role,
    Permission,
    RoleAssignment,
    DelegationGrant,
    Resource,
    ApprovalRequest,
    AgentRun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventOperation {
    Created,
    Updated,
    Deleted,
    Transitioned,
    Revoked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventPayload {
    pub entity_type: EntityType,
    pub entity_id: AnyEntityId,
    pub operation: EventOperation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EventEnvelope {
    pub event_id: EventId,
    pub event_type: EventType,
    pub event_version: u32,
    pub tenant_id: TenantId,
    pub correlation_id: UuidString,
    pub causation_id: Option<UuidString>,
    pub hop_count: u8,
    pub actor_principal_id: Option<PrincipalId>,
    pub payload: EventPayload,
    pub occurred_at: UtcTimestamp,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEventEnvelope {
    event_id: EventId,
    event_type: EventType,
    event_version: u32,
    tenant_id: TenantId,
    correlation_id: UuidString,
    causation_id: Option<UuidString>,
    hop_count: u32,
    actor_principal_id: Option<PrincipalId>,
    payload: EventPayload,
    occurred_at: UtcTimestamp,
}

impl EventEnvelope {
    pub fn validate(&self) -> Result<(), ContractError> {
        if self.event_version == 0 {
            return Err(ContractError::InvalidEvent {
                reason: "event_version must be at least 1",
            });
        }
        if self.hop_count > MAX_EVENT_HOP_COUNT {
            return Err(ContractError::InvalidEvent {
                reason: "hop_count must not exceed MAX_EVENT_HOP_COUNT",
            });
        }
        Ok(())
    }

    /// Returns the next hop count for a derived event or rejects overflow.
    pub fn next_hop_count(&self) -> Result<u8, ContractError> {
        let next = u16::from(self.hop_count) + 1;
        if next > u16::from(MAX_EVENT_HOP_COUNT) {
            Err(ContractError::InvalidEvent {
                reason: "event hop limit exceeded",
            })
        } else {
            u8::try_from(next).map_err(|_| ContractError::InvalidEvent {
                reason: "hop_count overflow",
            })
        }
    }
}

impl TryFrom<RawEventEnvelope> for EventEnvelope {
    type Error = ContractError;

    fn try_from(raw: RawEventEnvelope) -> Result<Self, Self::Error> {
        if raw.event_version == 0 {
            return Err(ContractError::InvalidEvent {
                reason: "event_version must be at least 1",
            });
        }
        let hop_count = u8::try_from(raw.hop_count).map_err(|_| ContractError::InvalidEvent {
            reason: "hop_count out of range",
        })?;
        if hop_count > MAX_EVENT_HOP_COUNT {
            return Err(ContractError::InvalidEvent {
                reason: "hop_count must not exceed MAX_EVENT_HOP_COUNT",
            });
        }
        Ok(Self {
            event_id: raw.event_id,
            event_type: raw.event_type,
            event_version: raw.event_version,
            tenant_id: raw.tenant_id,
            correlation_id: raw.correlation_id,
            causation_id: raw.causation_id,
            hop_count,
            actor_principal_id: raw.actor_principal_id,
            payload: raw.payload,
            occurred_at: raw.occurred_at,
        })
    }
}

impl<'de> Deserialize<'de> for EventEnvelope {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = RawEventEnvelope::deserialize(deserializer)?;
        Self::try_from(raw).map_err(serde::de::Error::custom)
    }
}
