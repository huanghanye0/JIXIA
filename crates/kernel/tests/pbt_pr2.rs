use jixia_contracts::{
    transition_membership, validate_scope_fields, MembershipStatus, OrganizationId, ScopeKind,
    SpaceId,
};
use jixia_domain_identity::{
    validate_assignment_against_role, validate_membership_transition_actor, validate_role_scope,
    MembershipTransitionError,
};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use std::sync::Mutex;

const PBT_SEED: u64 = 0x004a_4958_4941;
const PBT_CASES: u32 = 1000;

const PBT_ORG_A: &str = "org_01900000-0000-7000-8000-000000000201";
const PBT_ORG_B: &str = "org_01900000-0000-7000-8000-000000000202";
const PBT_SPACE_A: &str = "spc_01900000-0000-7000-8000-000000000301";
const PBT_SPACE_B: &str = "spc_01900000-0000-7000-8000-000000000302";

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

fn parse_org(raw: &str) -> OrganizationId {
    match OrganizationId::parse(raw) {
        Ok(value) => value,
        Err(error) => panic!("invalid org id: {error}"),
    }
}

fn parse_space(raw: &str) -> SpaceId {
    match SpaceId::parse(raw) {
        Ok(value) => value,
        Err(error) => panic!("invalid space id: {error}"),
    }
}

fn scope_kind(index: usize) -> ScopeKind {
    match index {
        0 => ScopeKind::Tenant,
        1 => ScopeKind::Organization,
        _ => ScopeKind::Space,
    }
}

fn scope_valid(
    kind: ScopeKind,
    organization_id: Option<OrganizationId>,
    space_id: Option<SpaceId>,
) -> bool {
    match kind {
        ScopeKind::Tenant => organization_id.is_none() && space_id.is_none(),
        ScopeKind::Organization => organization_id.is_some() && space_id.is_none(),
        ScopeKind::Space => organization_id.is_some() && space_id.is_some(),
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_role_and_assignment_scope_compatibility_matrix(
        role_kind_index in 0usize..3,
        role_org_index in 0usize..3,
        role_space_index in 0usize..3,
        assignment_kind_index in 0usize..3,
        assignment_org_index in 0usize..3,
        assignment_space_index in 0usize..3,
    ) {
        announce("pbt_role_and_assignment_scope_compatibility_matrix");
        let orgs = [
            None,
            Some(parse_org(PBT_ORG_A)),
            Some(parse_org(PBT_ORG_B)),
        ];
        let spaces = [
            None,
            Some(parse_space(PBT_SPACE_A)),
            Some(parse_space(PBT_SPACE_B)),
        ];
        let role_kind = scope_kind(role_kind_index);
        let role_org = orgs[role_org_index];
        let role_space = spaces[role_space_index];
        let assignment_kind = scope_kind(assignment_kind_index);
        let assignment_org = orgs[assignment_org_index];
        let assignment_space = spaces[assignment_space_index];

        let expected_role_valid = scope_valid(role_kind, role_org, role_space);
        prop_assert_eq!(
            validate_scope_fields(role_kind, role_org, role_space).is_ok(),
            expected_role_valid
        );
        prop_assert_eq!(
            validate_role_scope(role_kind, role_org, role_space).is_ok(),
            expected_role_valid
        );

        let expected_assignment_valid = scope_valid(assignment_kind, assignment_org, assignment_space);
        prop_assert_eq!(
            validate_scope_fields(assignment_kind, assignment_org, assignment_space).is_ok(),
            expected_assignment_valid
        );
        prop_assert_eq!(
            validate_role_scope(assignment_kind, assignment_org, assignment_space).is_ok(),
            expected_assignment_valid
        );

        let expected_compatible = expected_role_valid
            && expected_assignment_valid
            && role_kind == assignment_kind
            && role_org == assignment_org
            && role_space == assignment_space;
        let outcome = validate_assignment_against_role(
            role_kind,
            role_org,
            role_space,
            assignment_kind,
            assignment_org,
            assignment_space,
        );
        prop_assert_eq!(outcome.is_ok(), expected_compatible);
        if expected_compatible {
            prop_assert!(outcome.is_ok());
        } else {
            match outcome {
                Ok(()) => return Err(TestCaseError::fail("incompatible scope accepted")),
                Err(error) => prop_assert_eq!(error.code(), "VALIDATION_FAILED"),
            }
        }
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_membership_state_machine_and_actor_authorization(
        from_index in 0usize..5,
        to_index in 0usize..5,
        is_admin in any::<bool>(),
        is_org_manager in any::<bool>(),
        is_self in any::<bool>(),
        is_personal_owner in any::<bool>(),
    ) {
        announce("pbt_membership_state_machine_and_actor_authorization");
        let statuses = [
            MembershipStatus::Invited,
            MembershipStatus::Active,
            MembershipStatus::Suspended,
            MembershipStatus::Left,
            MembershipStatus::Revoked,
        ];
        let from_status = statuses[from_index];
        let to_status = statuses[to_index];
        let transition_ok = transition_membership(from_status, to_status).is_ok();
        let self_allowed = matches!(
            (from_status, to_status),
            (MembershipStatus::Invited, MembershipStatus::Active)
                | (MembershipStatus::Active, MembershipStatus::Left)
                | (MembershipStatus::Suspended, MembershipStatus::Left)
        );
        let authorized = is_admin || is_org_manager || (is_self && self_allowed);
        let expected = if !authorized {
            Err(MembershipTransitionError::Forbidden)
        } else if is_personal_owner
            && from_status == MembershipStatus::Active
            && to_status != MembershipStatus::Active
        {
            Err(MembershipTransitionError::PersonalOwnerProtected)
        } else if !transition_ok {
            Err(MembershipTransitionError::InvalidStateTransition)
        } else {
            Ok(())
        };
        let result = validate_membership_transition_actor(
            from_status,
            to_status,
            is_admin,
            is_org_manager,
            is_self,
            is_personal_owner,
        );
        prop_assert_eq!(result, expected);

        if !is_admin && !is_org_manager && !is_self {
            prop_assert_eq!(result, Err(MembershipTransitionError::Forbidden));
        }
        if !is_admin && !is_org_manager && is_self && !self_allowed {
            prop_assert_eq!(result, Err(MembershipTransitionError::Forbidden));
        }
        if is_admin && !is_personal_owner {
            prop_assert_eq!(result.is_ok(), transition_ok);
        }
        if is_personal_owner
            && from_status == MembershipStatus::Active
            && to_status != MembershipStatus::Active
            && authorized
        {
            prop_assert_eq!(result, Err(MembershipTransitionError::PersonalOwnerProtected));
        }
        if result.is_ok() {
            prop_assert!(transition_ok);
            prop_assert!(authorized);
            prop_assert!(!(is_personal_owner
                && from_status == MembershipStatus::Active
                && to_status != MembershipStatus::Active));
        }
    }
}
