#![forbid(unsafe_code)]

//! Pure authorization policy decision point rules for JIXIA OS.
//!
//! The crate has no runtime IO dependencies. SQLx implementations live in
//! `crates/kernel` and depend on the rules defined here.

pub mod catalog;
pub mod error;
pub mod pdp;
pub mod structural;

pub use catalog::{
    all_builtin_capabilities, builtin_capability, default_risk_level, denied_audit_action,
    is_builtin_capability, CapabilitySpec, CAPABILITY_CATALOG,
};
pub use error::AuthzError;
pub use pdp::{
    attenuated_capabilities, cursor_anchor, direct_effective_capabilities, evaluate_pdp_request,
    evaluate_structural_and_explicit, first_delegator_providing, multi_hop_capabilities,
    raw_decision, should_synthesize_high_risk_agent_rule, synthesized_high_risk_agent_rule,
    validate_delegation_grant_shape, validate_new_delegation, ChunkedVisiblePage,
};
pub use structural::{
    is_tenant_admin_capability_scope, org_manager_capability_ids, self_capability_ids,
    space_read_capability_ids, structural_capabilities, StructuralContext, StructuralScope,
};
