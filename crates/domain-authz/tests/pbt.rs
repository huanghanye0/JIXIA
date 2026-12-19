use jixia_contracts::{
    effective_delegated_capabilities, evaluate, AuthorizationRequest, CapabilityId, Decision,
    DelegationEvaluation, DelegationGrant, DelegationGrantId, DelegationGrantStatus, DenyReason,
    PolicyEffect, PolicyRule, PrincipalId, PrincipalKind, PrincipalStatus, SpaceStatus, TenantId,
    UtcTimestamp,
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

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave2_should_synthesize_high_risk_agent_rule_law(
        kind_index in 0u8..3,
        scope_is_space in any::<bool>(),
        require_approval_for_high_risk in any::<bool>(),
        risk_index in 0u8..4,
        otherwise_authorized in any::<bool>(),
    ) {
        announce("pbt_wave2_should_synthesize_high_risk_agent_rule_law");
        let principal_kind = match kind_index {
            0 => PrincipalKind::Human,
            1 => PrincipalKind::Agent,
            _ => PrincipalKind::Service,
        };
        let risk_level = match risk_index {
            0 => jixia_contracts::RiskLevel::Low,
            1 => jixia_contracts::RiskLevel::Medium,
            2 => jixia_contracts::RiskLevel::High,
            _ => jixia_contracts::RiskLevel::Critical,
        };
        let synthesized = jixia_domain_authz::should_synthesize_high_risk_agent_rule(
            principal_kind,
            scope_is_space,
            require_approval_for_high_risk,
            risk_level,
            otherwise_authorized,
        );
        let expected = principal_kind == PrincipalKind::Agent
            && scope_is_space
            && require_approval_for_high_risk
            && matches!(
                risk_level,
                jixia_contracts::RiskLevel::High | jixia_contracts::RiskLevel::Critical
            )
            && otherwise_authorized;
        prop_assert_eq!(synthesized, expected);
        if !otherwise_authorized {
            prop_assert!(!synthesized, "unauthorized agent must never synthesize approval");
        }
        if synthesized {
            let rule = jixia_domain_authz::synthesized_high_risk_agent_rule(
                agent(),
                principal_kind,
                cap("space.lifecycle.manage"),
            );
            prop_assert_eq!(rule.effect, PolicyEffect::RequireApproval);
            prop_assert_eq!(rule.principal_id, Some(agent()));
            prop_assert_eq!(rule.principal_kind, Some(PrincipalKind::Agent));
            prop_assert_eq!(rule.capability_id, cap("space.lifecycle.manage"));
        }
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave2_capability_catalog_and_structural_baseline(
        tenant_admin in any::<bool>(),
        visibility_index in 0u8..3,
        space_member in any::<bool>(),
    ) {
        announce("pbt_wave2_capability_catalog_and_structural_baseline");
        let expected_new = [
            ("tenant.settings.read", jixia_contracts::RiskLevel::Low, "tenant.read"),
            ("organization.lifecycle.create", jixia_contracts::RiskLevel::Medium, "organization.create"),
            ("role.assignment.read", jixia_contracts::RiskLevel::Low, "role_assignment.list"),
            ("space.policy.read", jixia_contracts::RiskLevel::Low, "space_policy.list"),
            ("space.configuration.read", jixia_contracts::RiskLevel::Low, "space_configuration.read"),
        ];
        for (raw, risk, action) in expected_new {
            let spec = jixia_domain_authz::builtin_capability(raw);
            prop_assert!(spec.is_some(), "missing builtin capability {raw}");
            if let Some(spec) = spec {
                prop_assert_eq!(spec.default_risk, risk);
                prop_assert_eq!(spec.denied_audit_action, action);
            }
        }
        let self_caps = jixia_domain_authz::self_capability_ids();
        for raw in [
            "tenant.settings.read",
            "organization.lifecycle.create",
            "permission.definition.read",
        ] {
            prop_assert!(self_caps.contains(&cap(raw)), "self capability missing {raw}");
        }
        let space_read = jixia_domain_authz::space_read_capability_ids();
        for raw in [
            "role.definition.read",
            "role.permission.read",
            "space.member.read",
            "membership.space.read",
        ] {
            prop_assert!(space_read.contains(&cap(raw)), "space read capability missing {raw}");
        }
        let org_manager = jixia_domain_authz::org_manager_capability_ids();
        for raw in [
            "space.policy.read",
            "space.configuration.read",
            "role.assignment.read",
        ] {
            prop_assert!(org_manager.contains(&cap(raw)), "org manager capability missing {raw}");
        }
        let visibility = match visibility_index {
            0 => jixia_contracts::Visibility::Private,
            1 => jixia_contracts::Visibility::Organization,
            _ => jixia_contracts::Visibility::Public,
        };
        let space_caps = structural_capabilities(&StructuralContext {
            scope: StructuralScope::Space { visibility },
            tenant_admin,
            organization_role: Some(jixia_contracts::MemberRole::Member),
            space_member,
        });
        if tenant_admin || space_member || visibility == jixia_contracts::Visibility::Public {
            prop_assert!(space_caps.contains(&cap("role.definition.read")));
            prop_assert!(space_caps.contains(&cap("role.permission.read")));
        }
        let org_member_caps = structural_capabilities(&StructuralContext {
            scope: StructuralScope::Organization,
            tenant_admin: false,
            organization_role: Some(jixia_contracts::MemberRole::Member),
            space_member: false,
        });
        prop_assert!(!org_member_caps.contains(&cap("role.assignment.read")));
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave2_chunked_visible_page_zero_leak(
        mask in prop::collection::vec(any::<bool>(), 0..80),
        limit in 1usize..8,
        extra_chunk in 0usize..24,
    ) {
        announce("pbt_wave2_chunked_visible_page_zero_leak");
        let chunk_size = limit + extra_chunk + 1;
        let mut collected = Vec::new();
        let mut cursor: Option<usize> = None;
        let mut pages = 0usize;
        loop {
            pages += 1;
            prop_assert!(pages <= mask.len() + 2, "pagination did not terminate");
            let start = cursor.unwrap_or(0);
            let mut page = jixia_domain_authz::ChunkedVisiblePage::new(limit);
            let mut scan = start;
            while !page.has_more_visible() {
                let end = (scan + chunk_size).min(mask.len());
                if end == scan {
                    break;
                }
                let mut stopped = false;
                for (offset, visible) in mask[scan..end].iter().enumerate() {
                    if *visible {
                        let index = scan + offset;
                        if !page.push(index) {
                            stopped = true;
                            break;
                        }
                    }
                }
                if stopped {
                    break;
                }
                scan = end;
            }
            let (items, has_more) = page.into_parts();
            for index in &items {
                prop_assert!(mask[*index]);
            }
            prop_assert!(items.len() <= limit);
            prop_assert_eq!(
                jixia_domain_authz::cursor_anchor(has_more, &items),
                if has_more { items.last().copied() } else { None }
            );
            if has_more {
                let last = items.last().expect("has_more requires visible anchor");
                prop_assert!(mask[*last]);
                cursor = Some(*last + 1);
                collected.extend(items.iter().copied());
            } else {
                collected.extend(items.iter().copied());
                break;
            }
        }
        let expected: Vec<usize> = mask
            .iter()
            .enumerate()
            .filter_map(|(index, visible)| visible.then_some(index))
            .collect();
        prop_assert_eq!(collected, expected);
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave2_pep_three_state_and_delegated_attribution_law(
        direct_has in any::<bool>(),
        grant_has in any::<bool>(),
        delegator_status_index in 0u8..3,
        grant_status_index in 0u8..3,
        expired in any::<bool>(),
        policy_effect_index in 0u8..4,
    ) {
        announce("pbt_wave2_pep_three_state_and_delegated_attribution_law");
        let target = human();
        let delegator = agent();
        let target_cap = cap("space.lifecycle.manage");
        let now = ts("2026-06-01T00:00:00Z");
        let expires_at = if expired { ts("2026-05-01T00:00:00Z") } else { ts("2026-07-01T00:00:00Z") };
        let mut delegator_caps = BTreeSet::new();
        delegator_caps.insert(target_cap.clone());
        let mut direct = BTreeSet::new();
        if direct_has {
            direct.insert(target_cap.clone());
        }
        let grant_caps = if grant_has { vec![target_cap.clone()] } else { Vec::new() };
        let delegation_grant = grant(
            "31",
            delegator,
            target,
            grant_caps,
            grant_status(grant_status_index),
            expires_at,
        );
        let effective = attenuated_capabilities(
            &delegation_grant,
            &delegator_caps,
            status(delegator_status_index),
            now,
        );
        let evaluations = vec![DelegationEvaluation {
            delegator_status: status(delegator_status_index),
            delegator_capabilities: delegator_caps,
            grant: delegation_grant,
        }];
        let attribution = jixia_domain_authz::first_delegator_providing(
            &evaluations,
            &direct,
            &target_cap,
            target,
            now,
        );
        let expected_attribution = if direct_has {
            None
        } else if effective.contains(&target_cap) {
            Some(delegator)
        } else {
            None
        };
        prop_assert_eq!(attribution, expected_attribution);

        let policies: Vec<PolicyRule> = match policy_effect_index {
            0 => Vec::new(),
            1 => vec![PolicyRule {
                effect: PolicyEffect::Allow,
                principal_id: Some(target),
                principal_kind: Some(PrincipalKind::Human),
                capability_id: target_cap.clone(),
            }],
            2 => vec![PolicyRule {
                effect: PolicyEffect::Deny,
                principal_id: Some(target),
                principal_kind: Some(PrincipalKind::Human),
                capability_id: target_cap.clone(),
            }],
            _ => vec![PolicyRule {
                effect: PolicyEffect::RequireApproval,
                principal_id: Some(target),
                principal_kind: Some(PrincipalKind::Human),
                capability_id: target_cap.clone(),
            }],
        };
        let request = AuthorizationRequest {
            principal_id: target,
            principal_kind: PrincipalKind::Human,
            principal_status: PrincipalStatus::Active,
            space_status: None,
            capability_id: &target_cap,
            assigned_capabilities: &direct,
            policies: &policies,
            delegations: &evaluations,
            now,
        };
        let decision = evaluate(&request);
        let expected_decision = match policy_effect_index {
            2 => Decision::Deny(DenyReason::ExplicitDeny),
            3 => Decision::RequireApproval,
            1 => Decision::Allow,
            _ if effective.contains(&target_cap) || direct_has => Decision::Allow,
            _ => Decision::Deny(DenyReason::CapabilityNotGranted),
        };
        prop_assert_eq!(&decision, &expected_decision);
        if matches!(&decision, Decision::Allow | Decision::RequireApproval)
            && expected_attribution.is_some()
        {
            prop_assert_eq!(attribution, expected_attribution);
        }
    }
}
