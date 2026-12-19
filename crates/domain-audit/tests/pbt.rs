use jixia_contracts::{ApprovalStatus, AuditDecision, ResourceId};
use jixia_domain_audit::{
    approval_status_as_str, audit_decision_as_str, parse_approval_status, parse_audit_decision,
    project_resource_id, RESOURCE_KIND_RESOURCE,
};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use std::sync::Mutex;

const PBT_SEED: u64 = 0x004a_4958_4941;
const PBT_CASES: u32 = 1000;

fn pbt_config() -> ProptestConfig {
    ProptestConfig {
        cases: PBT_CASES,
        rng_seed: RngSeed::Fixed(PBT_SEED),
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

fn announce(property: &str) {
    static ANNOUNCED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let mut announced = match ANNOUNCED.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if !announced.iter().any(|existing| existing == property) {
        announced.push(property.to_owned());
        println!(
            "PBT property={property} seed=0x004a_4958_4941 ({PBT_SEED}) cases={PBT_CASES} iterations={PBT_CASES}"
        );
    }
}

const KINDS: [&str; 8] = [
    "resource",
    "space",
    "organization",
    "delegation_grant",
    "authorization",
    "role",
    "audit_log",
    "principal",
];

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave2_audit_resource_id_projection_invariants(
        kind_index in 0usize..8,
        uuid_variant in 0u8..4,
    ) {
        announce("pbt_wave2_audit_resource_id_projection_invariants");
        let kind = KINDS[kind_index];
        let (uuid_text, valid) = match uuid_variant {
            0 => ("01900000-0000-7000-8000-000000000101", true),
            1 => ("01900000-0000-7000-8000-0000000001ff", true),
            2 => ("01900000-0000-7000-8000-00000000010A", false),
            _ => ("01900000-0000-4000-8000-000000000101", false),
        };
        let projected_absent = project_resource_id(kind, None).expect("absent projection");
        prop_assert_eq!(projected_absent, None);
        let projected = project_resource_id(kind, Some(uuid_text));
        if kind != RESOURCE_KIND_RESOURCE {
            prop_assert_eq!(projected.expect("non-resource projection"), None);
            prop_assert_eq!(
                project_resource_id(kind, Some("not-a-uuid")).expect("non-resource ignores uuid"),
                None
            );
        } else if valid {
            let resource_id: ResourceId = projected.expect("valid resource").expect("some id");
            prop_assert_eq!(resource_id.to_external(), format!("res_{uuid_text}"));
        } else {
            prop_assert!(projected.is_err());
        }
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave2_audit_decision_and_approval_status_roundtrip(
        decision_index in 0usize..3,
        approval_index in 0usize..4,
    ) {
        announce("pbt_wave2_audit_decision_and_approval_status_roundtrip");
        let decisions = [
            AuditDecision::Allow,
            AuditDecision::Deny,
            AuditDecision::RequireApproval,
        ];
        let decision = decisions[decision_index];
        let rendered = audit_decision_as_str(decision);
        prop_assert_eq!(parse_audit_decision(rendered).expect("parse decision"), decision);
        prop_assert!(parse_audit_decision("unknown").is_err());
        let approvals = [
            ApprovalStatus::Pending,
            ApprovalStatus::Approved,
            ApprovalStatus::Rejected,
            ApprovalStatus::Expired,
        ];
        let approval = approvals[approval_index];
        let rendered_approval = approval_status_as_str(approval);
        prop_assert_eq!(
            parse_approval_status(rendered_approval).expect("parse approval"),
            approval
        );
        prop_assert!(parse_approval_status("unknown").is_err());
    }
}
