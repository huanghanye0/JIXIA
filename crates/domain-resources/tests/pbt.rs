use jixia_contracts::{
    OrganizationId, ResourceId, ResourceScope, ResourceStatus, ScopeKind, SpaceId, SpaceStatus,
    TenantId,
};
use jixia_domain_resources::{
    is_resource_hidden, paginate_visible_resource_ids, parse_resource_status, parse_scope_kind,
    resource_scope_from_parts, resource_status_as_str, scope_kind_as_str,
    validate_resource_scope_fields,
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

fn tenant() -> TenantId {
    TenantId::parse("tnt_01900000-0000-7000-8000-000000000101").expect("tenant")
}

fn org(raw: &str) -> OrganizationId {
    OrganizationId::parse(raw).expect("organization")
}

fn space(raw: &str) -> SpaceId {
    SpaceId::parse(raw).expect("space")
}

fn resource_id(index: usize) -> ResourceId {
    ResourceId::parse(&format!(
        "res_01900000-0000-7000-8000-0000000000{:02x}",
        index + 1
    ))
    .expect("resource id")
}

fn status(index: u8) -> ResourceStatus {
    match index % 3 {
        0 => ResourceStatus::Active,
        1 => ResourceStatus::Archived,
        _ => ResourceStatus::Deleted,
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave2_resource_scope_union_and_hidden_rules(
        kind_index in 0u8..3,
        org_index in 0u8..3,
        space_index in 0u8..3,
        resource_status_index in 0u8..3,
        space_status_index in 0u8..4,
    ) {
        announce("pbt_wave2_resource_scope_union_and_hidden_rules");
        let kinds = [ScopeKind::Tenant, ScopeKind::Organization, ScopeKind::Space];
        let kind = kinds[(kind_index % 3) as usize];
        let organizations = [
            None,
            Some(org("org_01900000-0000-7000-8000-000000000201")),
            Some(org("org_01900000-0000-7000-8000-000000000202")),
        ];
        let spaces = [
            None,
            Some(space("spc_01900000-0000-7000-8000-000000000301")),
            Some(space("spc_01900000-0000-7000-8000-000000000302")),
        ];
        let organization_id = organizations[(org_index % 3) as usize];
        let space_id = spaces[(space_index % 3) as usize];
        let expected_valid = match kind {
            ScopeKind::Tenant => organization_id.is_none() && space_id.is_none(),
            ScopeKind::Organization => organization_id.is_some() && space_id.is_none(),
            ScopeKind::Space => organization_id.is_some() && space_id.is_some(),
        };
        prop_assert_eq!(
            validate_resource_scope_fields(kind, organization_id, space_id).is_ok(),
            expected_valid
        );
        if expected_valid {
            let scope = resource_scope_from_parts(tenant(), kind, organization_id, space_id)
                .expect("valid scope");
            prop_assert_eq!(scope.tenant_id(), tenant());
            prop_assert_eq!(scope.organization_id(), organization_id);
            prop_assert_eq!(scope.space_id(), space_id);
            match scope {
                ResourceScope::Tenant { .. } => prop_assert_eq!(kind, ScopeKind::Tenant),
                ResourceScope::Organization { .. } => prop_assert_eq!(kind, ScopeKind::Organization),
                ResourceScope::Space { .. } => prop_assert_eq!(kind, ScopeKind::Space),
            }
        } else {
            prop_assert!(resource_scope_from_parts(tenant(), kind, organization_id, space_id).is_err());
        }
        prop_assert_eq!(parse_scope_kind(scope_kind_as_str(kind)).expect("scope"), kind);
        let resource_status = status(resource_status_index);
        prop_assert_eq!(
            parse_resource_status(resource_status_as_str(resource_status)).expect("status"),
            resource_status
        );
        let space_status = match space_status_index {
            0 => None,
            1 => Some(SpaceStatus::Active),
            2 => Some(SpaceStatus::Archived),
            3 => Some(SpaceStatus::Deleted),
            _ => None,
        };
        let expected_hidden =
            resource_status == ResourceStatus::Deleted || space_status == Some(SpaceStatus::Deleted);
        prop_assert_eq!(is_resource_hidden(resource_status, space_status), expected_hidden);
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave2_chunked_stage_pagination_equivalence_and_zero_cursor_leakage(
        visible_mask in 0u32..(1u32 << 20),
        limit in 1usize..8,
        chunk_a in 1usize..9,
        chunk_b in 1usize..9,
    ) {
        announce("pbt_wave2_chunked_stage_pagination_equivalence_and_zero_cursor_leakage");
        let mut candidates: Vec<ResourceId> = (0..20).map(resource_id).collect();
        candidates.sort_by(|left, right| right.cmp(left));
        let mut visible = BTreeSet::new();
        for (index, candidate) in candidates.iter().enumerate() {
            if visible_mask & (1u32 << index) != 0 {
                visible.insert(*candidate);
            }
        }
        let (page_a, cursor_a) =
            paginate_visible_resource_ids(&candidates, limit, chunk_a, &visible);
        let (page_b, cursor_b) =
            paginate_visible_resource_ids(&candidates, limit, chunk_b, &visible);
        prop_assert_eq!(&page_a, &page_b);
        prop_assert_eq!(cursor_a, cursor_b);
        let all_visible: Vec<ResourceId> = candidates
            .iter()
            .filter(|candidate| visible.contains(candidate))
            .copied()
            .collect();
        let expected_page: Vec<ResourceId> = all_visible.iter().take(limit).copied().collect();
        prop_assert_eq!(&page_a, &expected_page);
        let expected_cursor = if all_visible.len() > limit {
            expected_page.last().copied()
        } else {
            None
        };
        prop_assert_eq!(cursor_a, expected_cursor);
        for item in &page_a {
            prop_assert!(visible.contains(item));
        }
        if let Some(cursor) = cursor_a {
            prop_assert!(visible.contains(&cursor));
            prop_assert_eq!(Some(&cursor), page_a.last());
        }
        let first_page_index = page_a
            .last()
            .and_then(|last| candidates.iter().position(|candidate| candidate == last));
        if let (Some(cursor), Some(index)) = (cursor_a, first_page_index) {
            let remaining = &candidates[index + 1..];
            let (next_page, _) =
                paginate_visible_resource_ids(remaining, limit, chunk_b, &visible);
            let mut combined = page_a.clone();
            combined.extend(next_page);
            let expected_take = all_visible.iter().take(limit * 2).copied().collect::<Vec<_>>();
            prop_assert_eq!(&combined, &expected_take);
            for item in &combined {
                prop_assert!(visible.contains(item));
            }
            prop_assert!(!combined.contains(&cursor) || combined.iter().filter(|item| **item == cursor).count() == 1);
        }
    }
}
