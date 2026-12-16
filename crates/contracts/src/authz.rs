use crate::dto::DelegationGrant;
use crate::error::ContractError;
use crate::id::PrincipalId;
use crate::id::{PrincipalKind, TenantId};
use crate::primitives::CapabilityId;
use crate::resource::ResourceRef;
use crate::state::{DelegationGrantStatus, PolicyEffect, PrincipalStatus, SpaceStatus};
use crate::timestamp::UtcTimestamp;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DenyReason {
    PrincipalNotActive,
    SpaceDeleted,
    ExplicitDeny,
    CapabilityNotGranted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny(DenyReason),
    RequireApproval,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyRule {
    pub effect: PolicyEffect,
    pub principal_id: Option<PrincipalId>,
    pub principal_kind: Option<PrincipalKind>,
    pub capability_id: CapabilityId,
}

impl PolicyRule {
    fn matches(
        &self,
        principal_id: PrincipalId,
        principal_kind: PrincipalKind,
        capability_id: &CapabilityId,
    ) -> bool {
        self.capability_id == *capability_id
            && self.principal_id.is_none_or(|id| id == principal_id)
            && self
                .principal_kind
                .is_none_or(|kind| kind == principal_kind)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelegationEvaluation {
    pub delegator_status: PrincipalStatus,
    pub delegator_capabilities: BTreeSet<CapabilityId>,
    pub grant: DelegationGrant,
}

pub struct AuthorizationRequest<'a> {
    pub principal_id: PrincipalId,
    pub principal_kind: PrincipalKind,
    pub principal_status: PrincipalStatus,
    pub space_status: Option<SpaceStatus>,
    pub capability_id: &'a CapabilityId,
    pub assigned_capabilities: &'a BTreeSet<CapabilityId>,
    pub policies: &'a [PolicyRule],
    pub delegations: &'a [DelegationEvaluation],
    pub now: UtcTimestamp,
}

/// Computes the attenuated capability set granted by a delegation grant.
///
/// The result always satisfies `Effective(Grant) subseteq Effective(Delegator) intersect Grant.capabilities`.
pub fn effective_delegated_capabilities(
    grant: &DelegationGrant,
    delegator_capabilities: &BTreeSet<CapabilityId>,
    delegator_status: PrincipalStatus,
    now: UtcTimestamp,
) -> Result<BTreeSet<CapabilityId>, ContractError> {
    if grant.max_depth != 1 {
        return Err(ContractError::InvalidDelegation {
            reason: "max_depth must equal 1",
        });
    }
    if grant.delegator_principal_id == grant.delegate_principal_id {
        return Err(ContractError::InvalidDelegation {
            reason: "self delegation is forbidden",
        });
    }
    if delegator_status != PrincipalStatus::Active {
        return Err(ContractError::InvalidDelegation {
            reason: "delegator principal is not active",
        });
    }
    if grant.status != DelegationGrantStatus::Active {
        return Err(ContractError::InvalidDelegation {
            reason: "delegation grant is not active",
        });
    }
    if grant.expires_at <= now {
        return Err(ContractError::InvalidDelegation {
            reason: "delegation grant is expired",
        });
    }
    if grant.capabilities.is_empty() {
        return Err(ContractError::InvalidDelegation {
            reason: "delegation grant has no capabilities",
        });
    }
    Ok(grant
        .capabilities
        .iter()
        .filter(|capability| delegator_capabilities.contains(*capability))
        .cloned()
        .collect())
}

/// Three-state policy decision point with explicit-deny precedence.
pub fn evaluate(request: &AuthorizationRequest<'_>) -> Decision {
    if request.principal_status != PrincipalStatus::Active {
        return Decision::Deny(DenyReason::PrincipalNotActive);
    }
    if request.space_status == Some(SpaceStatus::Deleted) {
        return Decision::Deny(DenyReason::SpaceDeleted);
    }
    let mut matching_allow = false;
    let mut matching_require_approval = false;
    for policy in request.policies {
        if !policy.matches(
            request.principal_id,
            request.principal_kind,
            request.capability_id,
        ) {
            continue;
        }
        match policy.effect {
            PolicyEffect::Deny => return Decision::Deny(DenyReason::ExplicitDeny),
            PolicyEffect::RequireApproval => matching_require_approval = true,
            PolicyEffect::Allow => matching_allow = true,
        }
    }
    if matching_require_approval {
        return Decision::RequireApproval;
    }
    let mut effective: BTreeSet<CapabilityId> = request.assigned_capabilities.clone();
    for delegation in request.delegations {
        if delegation.grant.delegate_principal_id != request.principal_id {
            continue;
        }
        if let Ok(capabilities) = effective_delegated_capabilities(
            &delegation.grant,
            &delegation.delegator_capabilities,
            delegation.delegator_status,
            request.now,
        ) {
            effective.extend(capabilities);
        }
    }
    if matching_allow || effective.contains(request.capability_id) {
        Decision::Allow
    } else {
        Decision::Deny(DenyReason::CapabilityNotGranted)
    }
}

/// Stage 1 security trimming (list level): only rows of the caller's tenant survive.
pub fn security_trim_list_stage1(
    caller_tenant: TenantId,
    candidates: &[ResourceRef],
) -> Vec<&ResourceRef> {
    candidates
        .iter()
        .filter(|candidate| candidate.scope.tenant_id() == caller_tenant)
        .collect()
}

/// Stage 2 security trimming (object level): object access requires an Allow decision.
pub fn security_trim_object_stage2(request: &AuthorizationRequest<'_>) -> bool {
    matches!(evaluate(request), Decision::Allow)
}

#[derive(Debug, Clone)]
pub struct PeppedEvaluation {
    pub decision: Decision,
    pub auditable_reason: &'static str,
}

/// Policy enforcement point wrapper mapping a decision to a stable reason code.
pub fn enforce(request: &AuthorizationRequest<'_>) -> PeppedEvaluation {
    let decision = evaluate(request);
    let auditable_reason = match &decision {
        Decision::Allow => "authz.allow",
        Decision::RequireApproval => "authz.require_approval",
        Decision::Deny(DenyReason::PrincipalNotActive) => "authz.principal_not_active",
        Decision::Deny(DenyReason::SpaceDeleted) => "authz.space_deleted",
        Decision::Deny(DenyReason::ExplicitDeny) => "authz.explicit_deny",
        Decision::Deny(DenyReason::CapabilityNotGranted) => "authz.capability_not_granted",
    };
    PeppedEvaluation {
        decision,
        auditable_reason,
    }
}
