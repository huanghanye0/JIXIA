use jixia_contracts::{
    effective_delegated_capabilities, evaluate, AuthorizationRequest, CapabilityId, Decision,
    DelegationGrant, DelegationGrantId, DelegationGrantStatus, DenyReason, PolicyEffect,
    PolicyRule, PrincipalId, PrincipalKind, PrincipalStatus, SpaceStatus, TenantId, UtcTimestamp,
};
use jixia_domain_authz::{
    attenuated_capabilities, direct_effective_capabilities, structural_capabilities,
    StructuralContext, StructuralScope,
};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use std::collections::BTreeSet;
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

fn cap(raw: &str) -> CapabilityId {
    CapabilityId::parse(raw).expect("valid capability")
}

fn human() -> PrincipalId {
    PrincipalId::parse("usr_01900000-0000-7000-8000-000000000103").expect("human")
}

fn agent() -> PrincipalId {
    PrincipalId::parse("agt_01900000-0000-7000-8000-000000000104").expect("agent")
}

fn tenant() -> TenantId {
    TenantId::parse("tnt_01900000-0000-7000-8000-000000000101").expect("tenant")
}

fn ts(raw: &str) -> UtcTimestamp {
    UtcTimestamp::parse(raw).expect("timestamp")
}

fn grant(
    id_suffix: &str,
    delegator: PrincipalId,
    delegate: PrincipalId,
    capabilities: Vec<CapabilityId>,
    status: DelegationGrantStatus,
    expires_at: UtcTimestamp,
) -> DelegationGrant {
    let id = format!("del_01900000-0000-7000-8000-0000000000{id_suffix}");
    DelegationGrant {
        id: DelegationGrantId::parse(&id).expect("grant id"),
        tenant_id: tenant(),
        delegator_principal_id: delegator,
        delegate_principal_id: delegate,
        capabilities,
        max_depth: 1,
        status,
        expires_at,
        created_at: ts("2026-01-01T00:00:00Z"),
        revoked_at: None,
    }
}

fn status(index: u8) -> PrincipalStatus {
    match index % 3 {
        0 => PrincipalStatus::Active,
        1 => PrincipalStatus::Suspended,
        _ => PrincipalStatus::Revoked,
    }
}

fn grant_status(index: u8) -> DelegationGrantStatus {
    match index % 3 {
        0 => DelegationGrantStatus::Active,
        1 => DelegationGrantStatus::Expired,
        _ => DelegationGrantStatus::Revoked,
    }
}

fn policy_effect(index: u8) -> PolicyEffect {
    match index % 3 {
        0 => PolicyEffect::Allow,
        1 => PolicyEffect::Deny,
        _ => PolicyEffect::RequireApproval,
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave2_pdp_order_partial_order_laws(
        principal_status_index in 0u8..3,
        space_deleted in any::<bool>(),
        policy_effects in prop::collection::vec(0u8..3, 0..6),
        matching_allow in any::<bool>(),
        direct_has_capability in any::<bool>(),
        tenant_admin in any::<bool>(),
    ) {
        announce("pbt_wave2_pdp_order_partial_order_laws");
        let target = human();
        let target_cap = cap("resource.registry.manage");
        let mut assigned = BTreeSet::new();
        if direct_has_capability {
            assigned.insert(target_cap.clone());
        }
        let structural = structural_capabilities(&StructuralContext {
            scope: StructuralScope::Tenant,
            tenant_admin,
            organization_role: None,
            space_member: false,
        });
        let direct = direct_effective_capabilities(&assigned, &structural);
        let policies: Vec<PolicyRule> = policy_effects
            .iter()
            .map(|index| PolicyRule {
                effect: policy_effect(*index),
                principal_id: Some(target),
                principal_kind: Some(PrincipalKind::Human),
                capability_id: if matching_allow { target_cap.clone() } else { cap("space.content.read") },
            })
            .collect();
        let request = AuthorizationRequest {
            principal_id: target,
            principal_kind: PrincipalKind::Human,
            principal_status: status(principal_status_index),
            space_status: if space_deleted { Some(SpaceStatus::Deleted) } else { None },
            capability_id: &target_cap,
            assigned_capabilities: &direct,
            policies: &policies,
            delegations: &[],
            now: ts("2026-06-01T00:00:00Z"),
        };
        let decision = evaluate(&request);
        let matching: Vec<&PolicyRule> = policies
            .iter()
            .filter(|rule| rule.capability_id == target_cap)
            .collect();
        let has_deny = matching.iter().any(|rule| rule.effect == PolicyEffect::Deny);
        let has_require = matching
            .iter()
            .any(|rule| rule.effect == PolicyEffect::RequireApproval);
        let has_allow = matching.iter().any(|rule| rule.effect == PolicyEffect::Allow);
        let expected = if status(principal_status_index) != PrincipalStatus::Active {
            Decision::Deny(DenyReason::PrincipalNotActive)
        } else if space_deleted {
            Decision::Deny(DenyReason::SpaceDeleted)
        } else if has_deny {
            Decision::Deny(DenyReason::ExplicitDeny)
        } else if has_require {
            Decision::RequireApproval
        } else if has_allow || direct.contains(&target_cap) {
            Decision::Allow
        } else {
            Decision::Deny(DenyReason::CapabilityNotGranted)
        };
        prop_assert_eq!(&decision, &expected);
        if status(principal_status_index) == PrincipalStatus::Active
            && !space_deleted
            && tenant_admin
        {
            let mut with_deny = policies.clone();
            with_deny.push(PolicyRule {
                effect: PolicyEffect::Deny,
                principal_id: Some(target),
                principal_kind: Some(PrincipalKind::Human),
                capability_id: target_cap.clone(),
            });
            let denied_request = AuthorizationRequest {
                policies: &with_deny,
                ..request
            };
            prop_assert_eq!(evaluate(&denied_request), Decision::Deny(DenyReason::ExplicitDeny));
        }
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave2_single_hop_attenuation_and_multi_hop_laws(
        delegator_mask in 0u16..(1u16 << 6),
        grant_mask in 0u16..(1u16 << 6),
        b_direct_mask in 0u16..(1u16 << 6),
        delegator_status_index in 0u8..3,
        grant_status_index in 0u8..3,
        expired in any::<bool>(),
    ) {
        announce("pbt_wave2_single_hop_attenuation_and_multi_hop_laws");
        let universe = [
            "space.content.read",
            "space.content.write",
            "space.content.publish",
            "resource.registry.read",
            "resource.registry.manage",
            "audit.log.read",
        ];
        let mut delegator_caps = BTreeSet::new();
        let mut grant_caps = Vec::new();
        let mut b_direct = BTreeSet::new();
        for (index, raw) in universe.iter().enumerate() {
            let bit = 1u16 << index;
            if delegator_mask & bit != 0 {
                delegator_caps.insert(cap(raw));
            }
            if grant_mask & bit != 0 {
                grant_caps.push(cap(raw));
            }
            if b_direct_mask & bit != 0 {
                b_direct.insert(cap(raw));
            }
        }
        let now = ts("2026-06-01T00:00:00Z");
        let expires_at = if expired { ts("2026-05-01T00:00:00Z") } else { ts("2026-07-01T00:00:00Z") };
        let first = grant(
            "11",
            agent(),
            human(),
            grant_caps.clone(),
            grant_status(grant_status_index),
            expires_at,
        );
        let effective = attenuated_capabilities(
            &first,
            &delegator_caps,
            status(delegator_status_index),
            now,
        );
        let direct_result = effective_delegated_capabilities(
            &first,
            &delegator_caps,
            status(delegator_status_index),
            now,
        );
        match direct_result {
            Ok(expected) => {
                prop_assert_eq!(&effective, &expected);
                prop_assert!(effective.is_subset(&delegator_caps));
                let grant_set: BTreeSet<CapabilityId> = grant_caps.iter().cloned().collect();
                prop_assert!(effective.is_subset(&grant_set));
            }
            Err(_) => prop_assert!(effective.is_empty()),
        }
        if grant_status(grant_status_index) != DelegationGrantStatus::Active
            || status(delegator_status_index) != PrincipalStatus::Active
            || expired
            || grant_caps.is_empty()
        {
            prop_assert!(effective.is_empty());
        }
        let first_hop = effective.clone();
        let second_grant_caps: BTreeSet<CapabilityId> = grant_caps.iter().cloned().collect();
        let second = grant(
            "22",
            human(),
            agent(),
            grant_caps,
            DelegationGrantStatus::Active,
            ts("2026-07-01T00:00:00Z"),
        );
        let second_hop = attenuated_capabilities(&second, &b_direct, PrincipalStatus::Active, now);
        let expected_second: BTreeSet<CapabilityId> =
            second_grant_caps.intersection(&b_direct).cloned().collect();
        prop_assert_eq!(&second_hop, &expected_second);
        prop_assert!(second_hop.is_subset(&b_direct));
        let mut would_be_recursive_direct = b_direct.clone();
        would_be_recursive_direct.extend(first_hop.iter().cloned());
        let recursive_model = attenuated_capabilities(
            &second,
            &would_be_recursive_direct,
            PrincipalStatus::Active,
            now,
        );
        for delegated_only in first_hop.difference(&b_direct) {
            prop_assert!(!second_hop.contains(delegated_only));
            prop_assert!(recursive_model.contains(delegated_only));
        }
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave2_structural_capability_scope_laws(
        tenant_admin in any::<bool>(),
        org_role_index in 0u8..4,
        space_member in any::<bool>(),
        visibility_index in 0u8..3,
    ) {
        announce("pbt_wave2_structural_capability_scope_laws");
        let role = match org_role_index {
            0 => Some(jixia_contracts::MemberRole::Owner),
            1 => Some(jixia_contracts::MemberRole::Admin),
            2 => Some(jixia_contracts::MemberRole::Member),
            _ => None,
        };
        let visibility = match visibility_index {
            0 => jixia_contracts::Visibility::Private,
            1 => jixia_contracts::Visibility::Organization,
            _ => jixia_contracts::Visibility::Public,
        };
        let context = StructuralContext {
            scope: StructuralScope::Space { visibility },
            tenant_admin,
            organization_role: role,
            space_member,
        };
        let capabilities = structural_capabilities(&context);
        prop_assert!(capabilities.contains(&cap("principal.self.read")));
        if tenant_admin {
            for spec in jixia_domain_authz::all_builtin_capabilities() {
                if matches!(
                    spec.id,
                    "platform.tenant.bootstrap"
                        | "system.tenant.read"
                        | "system.tenant.manage"
                ) {
                    continue;
                }
                prop_assert!(capabilities.contains(&cap(spec.id)));
            }
        }
        if visibility == jixia_contracts::Visibility::Public || space_member || tenant_admin {
            prop_assert!(capabilities.contains(&cap("space.content.read")));
        }
    }
}
