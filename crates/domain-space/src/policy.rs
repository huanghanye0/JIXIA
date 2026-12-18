use crate::SpaceError;
use jixia_contracts::{CapabilityId, PrincipalId, PrincipalKind};

pub fn validate_policy_target(
    principal_id: Option<PrincipalId>,
    principal_kind: Option<PrincipalKind>,
) -> Result<(), SpaceError> {
    match (principal_id, principal_kind) {
        (Some(id), Some(kind)) if id.kind() != kind => Err(SpaceError::InvalidPolicy {
            reason: "principal_id kind must match principal_kind",
        }),
        _ => Ok(()),
    }
}

pub fn validate_capability_id(raw: &str) -> Result<CapabilityId, SpaceError> {
    CapabilityId::parse(raw).map_err(|_| SpaceError::ValidationFailed {
        reason: "capability_id must be three lowercase segments",
    })
}
