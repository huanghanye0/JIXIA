use crate::structural::StructuralContext;
use jixia_contracts::{
    effective_delegated_capabilities, enforce, evaluate, AuthorizationRequest, CapabilityId,
    ContractError, Decision, DelegationEvaluation, DelegationGrant, PeppedEvaluation, PolicyEffect,
    PolicyRule, PrincipalId, PrincipalKind, PrincipalStatus, RiskLevel, UtcTimestamp,
};
use std::collections::BTreeSet;

pub fn direct_effective_capabilities(
    explicit: &BTreeSet<CapabilityId>,
    structural: &BTreeSet<CapabilityId>,
) -> BTreeSet<CapabilityId> {
    let mut capabilities = explicit.clone();
    capabilities.extend(structural.iter().cloned());
    capabilities
}

/// Single-hop attenuated delegation law:
/// Effective(G, S, t) = C_G intersect DirectEffective(D, S) when the grant and
/// delegator are valid, otherwise the empty set.
pub fn attenuated_capabilities(
    grant: &DelegationGrant,
    delegator_direct_capabilities: &BTreeSet<CapabilityId>,
    delegator_status: PrincipalStatus,
    now: UtcTimestamp,
) -> BTreeSet<CapabilityId> {
    effective_delegated_capabilities(grant, delegator_direct_capabilities, delegator_status, now)
        .unwrap_or_default()
}

pub fn multi_hop_capabilities() -> BTreeSet<CapabilityId> {
    BTreeSet::new()
}

pub fn first_delegator_providing(
    delegations: &[DelegationEvaluation],
    direct_effective: &BTreeSet<CapabilityId>,
    capability_id: &CapabilityId,
    principal_id: PrincipalId,
    now: UtcTimestamp,
) -> Option<PrincipalId> {
    if direct_effective.contains(capability_id) {
        return None;
    }
    let mut ordered: Vec<&DelegationEvaluation> = delegations
        .iter()
        .filter(|evaluation| evaluation.grant.delegate_principal_id == principal_id)
        .collect();
    ordered.sort_by_key(|evaluation| evaluation.grant.id);
    for evaluation in ordered {
        let effective = attenuated_capabilities(
            &evaluation.grant,
            &evaluation.delegator_capabilities,
            evaluation.delegator_status,
            now,
        );
        if effective.contains(capability_id) {
            return Some(evaluation.grant.delegator_principal_id);
        }
    }
    None
}

pub fn should_synthesize_high_risk_agent_rule(
    principal_kind: PrincipalKind,
    scope_is_space: bool,
    require_approval_for_high_risk: bool,
    risk_level: RiskLevel,
    otherwise_authorized: bool,
) -> bool {
    principal_kind == PrincipalKind::Agent
        && scope_is_space
        && require_approval_for_high_risk
        && otherwise_authorized
        && matches!(risk_level, RiskLevel::High | RiskLevel::Critical)
}

#[derive(Debug, Clone)]
pub struct ChunkedVisiblePage<T> {
    limit: usize,
    items: Vec<T>,
    has_more_visible: bool,
}

impl<T> ChunkedVisiblePage<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            items: Vec::new(),
            has_more_visible: false,
        }
    }

    /// Returns false when the item exceeds the page limit; the caller must
    /// stop scanning and never include the overflow object or its identifier
    /// in a cursor.
    pub fn push(&mut self, item: T) -> bool {
        if self.items.len() >= self.limit {
            self.has_more_visible = true;
            return false;
        }
        self.items.push(item);
        true
    }

    pub const fn has_more_visible(&self) -> bool {
        self.has_more_visible
    }

    pub fn into_parts(self) -> (Vec<T>, bool) {
        (self.items, self.has_more_visible)
    }
}

pub fn synthesized_high_risk_agent_rule(
    principal_id: PrincipalId,
    principal_kind: PrincipalKind,
    capability_id: CapabilityId,
) -> PolicyRule {
    PolicyRule {
        effect: PolicyEffect::RequireApproval,
        principal_id: Some(principal_id),
        principal_kind: Some(principal_kind),
        capability_id,
    }
}

pub fn evaluate_structural_and_explicit(
    explicit: &BTreeSet<CapabilityId>,
    structural_context: &StructuralContext,
) -> BTreeSet<CapabilityId> {
    let structural = crate::structural::structural_capabilities(structural_context);
    direct_effective_capabilities(explicit, &structural)
}

pub fn validate_new_delegation(
    delegator_principal_id: PrincipalId,
    delegate_principal_id: PrincipalId,
    capabilities: &[CapabilityId],
    max_depth: u8,
    expires_at: UtcTimestamp,
    now: UtcTimestamp,
) -> Result<(), ContractError> {
    if max_depth != 1 {
        return Err(ContractError::InvalidDelegation {
            reason: "max_depth must equal 1",
        });
    }
    if delegator_principal_id == delegate_principal_id {
        return Err(ContractError::InvalidDelegation {
            reason: "self delegation is forbidden",
        });
    }
    if capabilities.is_empty() {
        return Err(ContractError::InvalidDelegation {
            reason: "delegation grant has no capabilities",
        });
    }
    if expires_at <= now {
        return Err(ContractError::InvalidDelegation {
            reason: "delegation grant is expired",
        });
    }
    Ok(())
}

pub fn validate_delegation_grant_shape(grant: &DelegationGrant) -> Result<(), ContractError> {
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
    if grant.capabilities.is_empty() {
        return Err(ContractError::InvalidDelegation {
            reason: "delegation grant has no capabilities",
        });
    }
    Ok(())
}

pub fn evaluate_pdp_request(request: &AuthorizationRequest<'_>) -> PeppedEvaluation {
    enforce(request)
}

pub fn raw_decision(request: &AuthorizationRequest<'_>) -> Decision {
    evaluate(request)
}

pub fn cursor_anchor<T: Copy>(has_more_visible: bool, visible: &[T]) -> Option<T> {
    if has_more_visible {
        visible.last().copied()
    } else {
        None
    }
}
