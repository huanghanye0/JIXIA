use jixia_contracts::{
    effective_delegated_capabilities, evaluate, transition_agent_run, transition_credential,
    transition_delegation_grant, transition_membership, transition_organization,
    transition_principal, transition_space, transition_tenant, AgentRunId, AgentRunStatus,
    ApprovalRequestId, AuditLogId, AuthorizationRequest, CapabilityId, CredentialCreateRequest,
    CredentialId, CredentialStatus, CursorEntity, Decision, DelegationGrant, DelegationGrantId,
    DelegationGrantStatus, DenyReason, EventEnvelope, EventId, KeysetCursor, ListResponse,
    MembershipId, MembershipStatus, OrganizationCreateRequest, OrganizationId,
    OrganizationMembershipCreateRequest, OrganizationMembershipUpdateRequest, OrganizationStatus,
    OrganizationUpdateRequest, PageLimit, PatchField, PermissionCreateRequest, PermissionId,
    PolicyEffect, PolicyRule, PrincipalCreateRequest, PrincipalId, PrincipalKind, PrincipalStatus,
    PrincipalUpdateRequest, ResourceId, RoleAssignmentCreateRequest, RoleAssignmentId,
    RoleCreateRequest, RoleId, RolePermissionBindRequest, RoleUpdateRequest, ScopeKind,
    SpaceConfigId, SpaceConfigurationPutRequest, SpaceCreateRequest, SpaceId,
    SpaceMembershipCreateRequest, SpacePolicyCreateRequest, SpacePolicyId,
    SpacePolicyUpdateRequest, SpaceStatus, SpaceUpdateRequest, StateTransitionRequest, TenantId,
    TenantStatus, TenantUpdateRequest, UtcTimestamp, CODE_INVALID_STATE_TRANSITION, MAX_CURSOR_LEN,
    MAX_EVENT_HOP_COUNT,
};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use serde_json::{json, Value};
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

fn fixed_ts(raw: &str) -> UtcTimestamp {
    match UtcTimestamp::parse(raw) {
        Ok(value) => value,
        Err(error) => panic!("invalid fixed timestamp {raw}: {error}"),
    }
}

fn fixed_cap(raw: &str) -> CapabilityId {
    match CapabilityId::parse(raw) {
        Ok(value) => value,
        Err(error) => panic!("invalid fixed capability {raw}: {error}"),
    }
}

fn fixed_tenant() -> TenantId {
    match TenantId::parse("tnt_01900000-0000-7000-8000-000000000101") {
        Ok(value) => value,
        Err(error) => panic!("invalid fixed tenant id: {error}"),
    }
}

fn fixed_human() -> PrincipalId {
    match PrincipalId::parse("usr_01900000-0000-7000-8000-000000000103") {
        Ok(value) => value,
        Err(error) => panic!("invalid fixed human principal id: {error}"),
    }
}

fn fixed_agent() -> PrincipalId {
    match PrincipalId::parse("agt_01900000-0000-7000-8000-000000000104") {
        Ok(value) => value,
        Err(error) => panic!("invalid fixed agent principal id: {error}"),
    }
}

const PREFIXES: [&str; 19] = [
    "tnt_", "org_", "usr_", "agt_", "svc_", "crd_", "spc_", "mbr_", "pol_", "cfg_", "rol_", "prm_",
    "asn_", "del_", "res_", "aud_", "evt_", "apr_", "run_",
];

macro_rules! check_single_id {
    ($ty:ty, $raw:expr) => {{
        let raw = $raw;
        let parsed = match <$ty>::parse(&raw) {
            Ok(parsed) => parsed,
            Err(error) => panic!("valid id rejected: {error}"),
        };
        let json = match serde_json::to_value(parsed) {
            Ok(json) => json,
            Err(error) => panic!("id serialize failed: {error}"),
        };
        let serialized = match &json {
            Value::String(value) => value.clone(),
            other => panic!("id serialized to non-string: {other}"),
        };
        if serialized != raw {
            panic!("serialized id {serialized} differs from {raw}");
        }
        let back: $ty = match serde_json::from_value(json) {
            Ok(back) => back,
            Err(error) => panic!("id deserialize failed: {error}"),
        };
        if back != parsed {
            panic!("id roundtrip mismatch");
        }
        Ok::<String, ()>(serialized)
    }};
}

fn roundtrip_id(index: usize, uuid_text: &str) -> Result<String, ()> {
    let raw = format!("{}{}", PREFIXES[index], uuid_text);
    match index {
        0 => check_single_id!(TenantId, raw),
        1 => check_single_id!(OrganizationId, raw),
        2..=4 => {
            let parsed = match PrincipalId::parse(&raw) {
                Ok(parsed) => parsed,
                Err(_) => return Err(()),
            };
            let expected_kind = match index {
                2 => PrincipalKind::Human,
                3 => PrincipalKind::Agent,
                _ => PrincipalKind::Service,
            };
            if parsed.kind() != expected_kind {
                return Err(());
            }
            check_single_id!(PrincipalId, raw)
        }
        5 => check_single_id!(CredentialId, raw),
        6 => check_single_id!(SpaceId, raw),
        7 => check_single_id!(MembershipId, raw),
        8 => check_single_id!(SpacePolicyId, raw),
        9 => check_single_id!(SpaceConfigId, raw),
        10 => check_single_id!(RoleId, raw),
        11 => check_single_id!(PermissionId, raw),
        12 => check_single_id!(RoleAssignmentId, raw),
        13 => check_single_id!(DelegationGrantId, raw),
        14 => check_single_id!(ResourceId, raw),
        15 => check_single_id!(AuditLogId, raw),
        16 => check_single_id!(EventId, raw),
        17 => check_single_id!(ApprovalRequestId, raw),
        _ => check_single_id!(AgentRunId, raw),
    }
}

fn uuid_v7_text(bytes: [u8; 16]) -> String {
    let mut data = bytes;
    data[6] = (data[6] & 0x0f) | 0x70;
    data[8] = (data[8] & 0x3f) | 0x80;
    let hex: String = data.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_01_prefixed_ids_roundtrip(
        index in 0usize..19,
        bytes in proptest::array::uniform16(any::<u8>()),
    ) {
        announce("pbt_01_prefixed_ids_roundtrip");
        let uuid_text = uuid_v7_text(bytes);
        let raw = format!("{}{}", PREFIXES[index], uuid_text);
        let roundtrip = roundtrip_id(index, &uuid_text);
        match roundtrip {
            Ok(out) => prop_assert_eq!(out, raw.clone()),
            Err(()) => return Err(TestCaseError::fail("valid id rejected")),
        }

        let mut bad_version = uuid_text.clone().into_bytes();
        bad_version[14] = b'6';
        let bad_version = format!("{}{}", PREFIXES[index], String::from_utf8_lossy(&bad_version));
        prop_assert!(jixia_contracts::AnyEntityId::parse(&bad_version).is_err());

        let mut bad_variant = uuid_text.clone().into_bytes();
        bad_variant[19] = b'c';
        let bad_variant = format!("{}{}", PREFIXES[index], String::from_utf8_lossy(&bad_variant));
        prop_assert!(jixia_contracts::AnyEntityId::parse(&bad_variant).is_err());

        let uppercase = raw.to_uppercase();
        prop_assert!(jixia_contracts::AnyEntityId::parse(&uppercase).is_err());
        let trailing_space = format!("{raw} ");
        prop_assert!(jixia_contracts::AnyEntityId::parse(&trailing_space).is_err());
        let bad_prefix = format!("zzz_{uuid_text}");
        prop_assert!(jixia_contracts::AnyEntityId::parse(&bad_prefix).is_err());
        let usr_raw = format!("usr_{}", uuid_text);
        let agt_raw = format!("agt_{}", uuid_text);
        let svc_raw = format!("svc_{}", uuid_text);
        let tnt_raw = format!("tnt_{}", uuid_text);
        prop_assert!(jixia_contracts::PrincipalId::parse(&usr_raw).is_ok());
        prop_assert!(jixia_contracts::PrincipalId::parse(&agt_raw).is_ok());
        prop_assert!(jixia_contracts::PrincipalId::parse(&svc_raw).is_ok());
        prop_assert!(PrincipalId::parse(&tnt_raw).is_err());
    }
}

macro_rules! state_machine_pbt {
    ($fn_name:ident, $label:literal, $status:ident, $transition:ident, [$($variant:ident),+]) => {
        proptest! {
            #![proptest_config(pbt_config())]
            #[test]
            fn $fn_name(steps in prop::collection::vec(0usize..32, 0..40)) {
                announce($label);
                let states: &[$status] = &[$($status::$variant),+];
                let mut current = states[0];
                for step in steps {
                    let next = states[step % states.len()];
                    let allowed = current.can_transition_to(next);
                    let result = $transition(current, next);
                    if allowed {
                        let applied = match result {
                            Ok(state) => state,
                            Err(error) => return Err(TestCaseError::fail(
                                format!("allowed transition rejected: {}", error.code())
                            )),
                        };
                        prop_assert_eq!(applied, next);
                        current = applied;
                    } else {
                        match result {
                            Ok(_) => return Err(TestCaseError::fail("forbidden transition accepted")),
                            Err(error) => prop_assert_eq!(error.code(), CODE_INVALID_STATE_TRANSITION),
                        }
                    }
                    if current.is_terminal() {
                        for candidate in states {
                            prop_assert!(!current.can_transition_to(*candidate));
                            match $transition(current, *candidate) {
                                Ok(_) => return Err(TestCaseError::fail("terminal state transitioned")),
                                Err(error) => prop_assert_eq!(error.code(), CODE_INVALID_STATE_TRANSITION),
                            }
                        }
                    }
                }
            }
        }
    };
}

state_machine_pbt!(
    pbt_02_tenant_state_machine,
    "pbt_02_state_machine_tenant",
    TenantStatus,
    transition_tenant,
    [Active, Suspended, Archived]
);
state_machine_pbt!(
    pbt_02_org_state_machine,
    "pbt_02_state_machine_organization",
    OrganizationStatus,
    transition_organization,
    [Active, Suspended, Archived]
);
state_machine_pbt!(
    pbt_02_principal_state_machine,
    "pbt_02_state_machine_principal",
    PrincipalStatus,
    transition_principal,
    [Active, Suspended, Revoked]
);
state_machine_pbt!(
    pbt_02_credential_state_machine,
    "pbt_02_state_machine_credential",
    CredentialStatus,
    transition_credential,
    [Active, Revoked]
);
state_machine_pbt!(
    pbt_02_space_state_machine,
    "pbt_02_state_machine_space",
    SpaceStatus,
    transition_space,
    [Active, Archived, Deleted]
);
state_machine_pbt!(
    pbt_02_membership_state_machine,
    "pbt_02_state_machine_membership",
    MembershipStatus,
    transition_membership,
    [Invited, Active, Suspended, Left, Revoked]
);
state_machine_pbt!(
    pbt_02_delegation_state_machine,
    "pbt_02_state_machine_delegation",
    DelegationGrantStatus,
    transition_delegation_grant,
    [Active, Expired, Revoked]
);
state_machine_pbt!(
    pbt_02_agent_run_state_machine,
    "pbt_02_state_machine_agent_run",
    AgentRunStatus,
    transition_agent_run,
    [
        Created,
        Queued,
        Running,
        WaitingForTool,
        WaitingForApproval,
        Paused,
        Completed,
        Failed,
        Cancelled,
        TimedOut
    ]
);

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_03_pdp_explicit_deny_and_status_priority(
        principal_status_index in 0usize..3,
        space_status_index in 0usize..4,
        assigned in any::<bool>(),
        policy_specs in prop::collection::vec((0usize..3, 0usize..3, any::<bool>()), 0..6),
    ) {
        announce("pbt_03_pdp_explicit_deny_and_status_priority");
        let principal_status = match principal_status_index {
            0 => PrincipalStatus::Active,
            1 => PrincipalStatus::Suspended,
            _ => PrincipalStatus::Revoked,
        };
        let space_status = match space_status_index {
            0 => None,
            1 => Some(SpaceStatus::Active),
            2 => Some(SpaceStatus::Archived),
            _ => Some(SpaceStatus::Deleted),
        };
        let actor = fixed_human();
        let actor_kind = PrincipalKind::Human;
        let capability = fixed_cap("space.content.read");
        let other_capability = fixed_cap("space.content.write");
        let mut policies: Vec<PolicyRule> = Vec::new();
        for (effect_index, match_index, matches_capability) in &policy_specs {
            let effect = match effect_index {
                0 => PolicyEffect::Allow,
                1 => PolicyEffect::Deny,
                _ => PolicyEffect::RequireApproval,
            };
            let principal_id = match match_index {
                0 => Some(actor),
                _ => None,
            };
            let principal_kind = match match_index {
                1 => Some(actor_kind),
                _ => None,
            };
            policies.push(PolicyRule {
                effect,
                principal_id,
                principal_kind,
                capability_id: if *matches_capability { capability.clone() } else { other_capability.clone() },
            });
        }
        let assigned_set = if assigned {
            let mut set = std::collections::BTreeSet::new();
            set.insert(capability.clone());
            set
        } else {
            std::collections::BTreeSet::new()
        };
        let now = fixed_ts("2026-01-01T00:00:00Z");
        let request = AuthorizationRequest {
            principal_id: actor,
            principal_kind: actor_kind,
            principal_status,
            space_status,
            capability_id: &capability,
            assigned_capabilities: &assigned_set,
            policies: &policies,
            delegations: &[],
            now,
        };
        let decision = evaluate(&request);

        let matching_deny = policies.iter().any(|policy| {
            policy.effect == PolicyEffect::Deny
                && policy.capability_id == capability
                && policy.principal_id.is_none_or(|id| id == actor)
                && policy.principal_kind.is_none_or(|kind| kind == actor_kind)
        });
        let matching_require = policies.iter().any(|policy| {
            policy.effect == PolicyEffect::RequireApproval
                && policy.capability_id == capability
                && policy.principal_id.is_none_or(|id| id == actor)
                && policy.principal_kind.is_none_or(|kind| kind == actor_kind)
        });
        let matching_allow = policies.iter().any(|policy| {
            policy.effect == PolicyEffect::Allow
                && policy.capability_id == capability
                && policy.principal_id.is_none_or(|id| id == actor)
                && policy.principal_kind.is_none_or(|kind| kind == actor_kind)
        });
        if principal_status != PrincipalStatus::Active {
            prop_assert_eq!(decision, Decision::Deny(DenyReason::PrincipalNotActive));
        } else if space_status == Some(SpaceStatus::Deleted) {
            prop_assert_eq!(decision, Decision::Deny(DenyReason::SpaceDeleted));
        } else if matching_deny {
            prop_assert_eq!(decision, Decision::Deny(DenyReason::ExplicitDeny));
        } else if matching_require {
            prop_assert_eq!(decision, Decision::RequireApproval);
        } else if matching_allow || assigned {
            prop_assert_eq!(decision, Decision::Allow);
        } else {
            prop_assert_eq!(decision, Decision::Deny(DenyReason::CapabilityNotGranted));
        }

        let mut with_deny = policies.clone();
        with_deny.push(PolicyRule {
            effect: PolicyEffect::Deny,
            principal_id: Some(actor),
            principal_kind: Some(actor_kind),
            capability_id: capability.clone(),
        });
        let request_with_deny = AuthorizationRequest {
            principal_id: actor,
            principal_kind: actor_kind,
            principal_status,
            space_status,
            capability_id: &capability,
            assigned_capabilities: &assigned_set,
            policies: &with_deny,
            delegations: &[],
            now,
        };
        let decision_with_deny = evaluate(&request_with_deny);
        if principal_status != PrincipalStatus::Active {
            prop_assert_eq!(decision_with_deny, Decision::Deny(DenyReason::PrincipalNotActive));
        } else if space_status == Some(SpaceStatus::Deleted) {
            prop_assert_eq!(decision_with_deny, Decision::Deny(DenyReason::SpaceDeleted));
        } else {
            prop_assert_eq!(decision_with_deny, Decision::Deny(DenyReason::ExplicitDeny));
        }
    }
}

fn caps_from_bits(bits: u8) -> std::collections::BTreeSet<CapabilityId> {
    let mut set = std::collections::BTreeSet::new();
    if bits & 1 != 0 {
        set.insert(fixed_cap("space.content.read"));
    }
    if bits & 2 != 0 {
        set.insert(fixed_cap("space.content.write"));
    }
    if bits & 4 != 0 {
        set.insert(fixed_cap("space.member.manage"));
    }
    set
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_04_delegation_attenuation(
        delegator_bits in 0u8..8,
        grant_bits in 0u8..8,
        status_index in 0usize..3,
        expires_before_now in any::<bool>(),
        max_depth in 1u8..=2,
        self_delegation in any::<bool>(),
    ) {
        announce("pbt_04_delegation_attenuation");
        let delegator_caps = caps_from_bits(delegator_bits);
        let grant_caps: Vec<CapabilityId> = {
            let mut iter = caps_from_bits(grant_bits).into_iter();
            match iter.next() {
                Some(first) => {
                    let mut caps = vec![first];
                    caps.extend(iter);
                    caps
                }
                None => Vec::new(),
            }
        };
        let status = match status_index {
            0 => DelegationGrantStatus::Active,
            1 => DelegationGrantStatus::Expired,
            _ => DelegationGrantStatus::Revoked,
        };
        let delegator = fixed_human();
        let delegate = if self_delegation { delegator } else { fixed_agent() };
        let now = fixed_ts("2026-06-01T00:00:00Z");
        let expires_at = if expires_before_now {
            fixed_ts("2026-01-01T00:00:00Z")
        } else {
            fixed_ts("2027-01-01T00:00:00Z")
        };
        let grant = DelegationGrant {
            id: match DelegationGrantId::parse("del_01900000-0000-7000-8000-00000000010e") {
                Ok(id) => id,
                Err(error) => return Err(TestCaseError::fail(format!("bad id: {error}"))),
            },
            tenant_id: fixed_tenant(),
            delegator_principal_id: delegator,
            delegate_principal_id: delegate,
            capabilities: grant_caps.clone(),
            max_depth,
            status,
            expires_at,
            created_at: fixed_ts("2025-01-01T00:00:00Z"),
            revoked_at: None,
        };
        let result = effective_delegated_capabilities(&grant, &delegator_caps, PrincipalStatus::Active, now);
        let structurally_valid = max_depth == 1
            && !self_delegation
            && status == DelegationGrantStatus::Active
            && !expires_before_now
            && !grant_caps.is_empty();
        if structurally_valid {
            let effective = match result {
                Ok(effective) => effective,
                Err(error) => return Err(TestCaseError::fail(format!("valid delegation rejected: {}", error.code()))),
            };
            let grant_set: std::collections::BTreeSet<CapabilityId> = grant_caps.iter().cloned().collect();
            for capability in &effective {
                prop_assert!(delegator_caps.contains(capability));
                prop_assert!(grant_set.contains(capability));
            }
            for candidate in delegator_caps.intersection(&grant_set) {
                prop_assert!(effective.contains(candidate));
            }
        } else {
            match result {
                Ok(_) => return Err(TestCaseError::fail("invalid delegation accepted")),
                Err(error) => prop_assert_eq!(error.code(), "INVALID_DELEGATION"),
            }
        }

        if !self_delegation && !grant_caps.is_empty() {
            let inactive_delegator = effective_delegated_capabilities(
                &grant,
                &delegator_caps,
                PrincipalStatus::Suspended,
                now,
            );
            match inactive_delegator {
                Ok(_) => return Err(TestCaseError::fail("inactive delegator accepted")),
                Err(error) => prop_assert_eq!(error.code(), "INVALID_DELEGATION"),
            }
        }
    }
}

fn base_envelope_json(hop_count: i64) -> Value {
    json!({
        "event_id": "evt_01900000-0000-7000-8000-000000000111",
        "event_type": "space.updated",
        "event_version": 1,
        "tenant_id": "tnt_01900000-0000-7000-8000-000000000101",
        "correlation_id": "01900000-0000-7000-8000-0000000001ff",
        "causation_id": null,
        "hop_count": hop_count,
        "actor_principal_id": "usr_01900000-0000-7000-8000-000000000103",
        "payload": {
            "entity_type": "space",
            "entity_id": "spc_01900000-0000-7000-8000-000000000107",
            "operation": "updated"
        },
        "occurred_at": "2026-01-01T00:00:00Z"
    })
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_05_event_envelope_hop_limit(hop_count in -2i64..=14) {
        announce("pbt_05_event_envelope_hop_limit");
        let value = base_envelope_json(hop_count);
        let parsed = serde_json::from_value::<EventEnvelope>(value.clone());
        if (0..=i64::from(MAX_EVENT_HOP_COUNT)).contains(&hop_count) {
            let envelope = match parsed {
                Ok(envelope) => envelope,
                Err(error) => return Err(TestCaseError::fail(format!("valid envelope rejected: {error}"))),
            };
            prop_assert_eq!(u64::from(envelope.hop_count), u64::try_from(hop_count).unwrap_or(u64::MAX));
            let serialized = match serde_json::to_value(&envelope) {
                Ok(value) => value,
                Err(error) => return Err(TestCaseError::fail(format!("serialize failed: {error}"))),
            };
            prop_assert_eq!(serialized, value);
            let next = envelope.next_hop_count();
            if envelope.hop_count == MAX_EVENT_HOP_COUNT {
                match next {
                    Ok(_) => return Err(TestCaseError::fail("hop limit overflow accepted")),
                    Err(error) => prop_assert_eq!(error.code(), "INVALID_EVENT"),
                }
            } else {
                prop_assert_eq!(next.ok(), Some(envelope.hop_count + 1));
            }
        } else {
            prop_assert!(parsed.is_err());
        }
    }
}

fn canonical_timestamp(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: i32,
    nanos: u32,
) -> String {
    let fraction = if nanos == 0 {
        String::new()
    } else {
        let mut digits = format!("{nanos:09}");
        while digits.ends_with('0') {
            digits.pop();
        }
        format!(".{digits}")
    };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{fraction}Z")
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_06_utc_timestamp_roundtrip_and_order(
        year in 1i32..=9998,
        month in 1i32..=12,
        day in 1i32..=28,
        hour in 0i32..=23,
        minute in 0i32..=59,
        second in 0i32..=59,
        nanos in 0u32..1_000_000_000,
        other_year in 1i32..=9998,
        other_month in 1i32..=12,
        other_day in 1i32..=28,
        other_hour in 0i32..=23,
        other_minute in 0i32..=59,
        other_second in 0i32..=59,
        other_nanos in 0u32..1_000_000_000,
    ) {
        announce("pbt_06_utc_timestamp_roundtrip_and_order");
        let raw = canonical_timestamp(year, month, day, hour, minute, second, nanos);
        let timestamp = match UtcTimestamp::parse(&raw) {
            Ok(timestamp) => timestamp,
            Err(error) => return Err(TestCaseError::fail(format!("valid timestamp rejected: {error}"))),
        };
        let serialized = timestamp.to_string();
        prop_assert_eq!(&serialized, &raw);
        let reparsed = match UtcTimestamp::parse(&serialized) {
            Ok(timestamp) => timestamp,
            Err(error) => return Err(TestCaseError::fail(format!("roundtrip failed: {error}"))),
        };
        prop_assert_eq!(reparsed, timestamp);

        let other_raw = canonical_timestamp(other_year, other_month, other_day, other_hour, other_minute, other_second, other_nanos);
        let other = match UtcTimestamp::parse(&other_raw) {
            Ok(timestamp) => timestamp,
            Err(error) => return Err(TestCaseError::fail(format!("valid timestamp rejected: {error}"))),
        };
        let expected_order = (year, month, day, hour, minute, second, nanos)
            .cmp(&(other_year, other_month, other_day, other_hour, other_minute, other_second, other_nanos));
        prop_assert_eq!(timestamp.cmp(&other), expected_order);

        for invalid in [
            "2026-01-01T00:00:00+08:00",
            "2026-01-01T00:00:00+00:00",
            "2026-01-01T00:00:00z",
            "2026-01-01t00:00:00Z",
            "2026-01-01T00:00:00",
            "10000-01-01T00:00:00Z",
            "0000-01-01T00:00:00Z",
            "2023-02-29T00:00:00Z",
            "2023-12-31T23:59:60Z",
            "9999-12-31T23:59:59.999999999Z",
            " 2026-01-01T00:00:00Z",
            "2026-01-01T00:00:00Z\n",
        ] {
            let parsed = UtcTimestamp::parse(invalid);
            prop_assert!(parsed.is_err());
            if let Ok(timestamp) = parsed {
                return Err(TestCaseError::fail(format!("invalid timestamp accepted: {timestamp}")));
            }
        }
    }
}

fn uuid_from_v7_bytes(bytes: [u8; 16]) -> uuid::Uuid {
    let text = uuid_v7_text(bytes);
    match uuid::Uuid::parse_str(&text) {
        Ok(id) => id,
        Err(error) => panic!("canonical v7 uuid must parse: {error}"),
    }
}

fn encode_b64url(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map(u32::from).unwrap_or(0);
        let b2 = chunk.get(2).copied().map(u32::from).unwrap_or(0);
        let combined = (b0 << 16) | (b1 << 8) | b2;
        let indices = [
            (combined >> 18) & 63,
            (combined >> 12) & 63,
            (combined >> 6) & 63,
            combined & 63,
        ];
        let chars = match chunk.len() {
            1 => 2,
            2 => 3,
            _ => 4,
        };
        for &index in &indices[..chars] {
            out.push(char::from(ALPHABET[index as usize]));
        }
    }
    out
}

fn ascii_text(bytes: Vec<u8>) -> Result<String, TestCaseError> {
    String::from_utf8(bytes).map_err(|_| TestCaseError::fail("expected ascii bytes"))
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_keyset_cursor_roundtrip_and_tamper_rejection(
        entity_index in 0usize..13,
        bytes in proptest::array::uniform16(any::<u8>()),
        tamper_index in 0usize..64,
    ) {
        announce("pbt_keyset_cursor_roundtrip_and_tamper_rejection");
        let entity = CursorEntity::ALL[entity_index];
        let id = uuid_from_v7_bytes(bytes);
        let cursor = match KeysetCursor::new(entity, id) {
            Ok(cursor) => cursor,
            Err(error) => return Err(TestCaseError::fail(format!("valid cursor rejected: {error}"))),
        };
        let encoded = cursor.encode();
        prop_assert!(encoded.len() <= MAX_CURSOR_LEN);
        prop_assert!(encoded.len() > 8);
        prop_assert_eq!(KeysetCursor::decode(&encoded, entity).ok(), Some(cursor));
        prop_assert_eq!(KeysetCursor::decode(&encoded, entity).map(|c| c.entity()), Ok(entity));
        for other in CursorEntity::ALL {
            if other != entity {
                prop_assert!(
                    KeysetCursor::decode(&encoded, other).is_err(),
                    "cross-entity tag accepted"
                );
            }
        }
        for padded in [format!("{encoded}="), format!("{encoded}=="), format!("={encoded}")] {
            prop_assert!(KeysetCursor::decode(&padded, entity).is_err(), "padding accepted");
        }
        for spaced in [
            format!("{encoded} "),
            format!(" {encoded}"),
            format!("{encoded}\n"),
            format!("{encoded}\t"),
            format!("{encoded}\u{00a0}"),
        ] {
            prop_assert!(KeysetCursor::decode(&spaced, entity).is_err(), "whitespace accepted");
        }
        for forbidden in ['=', ' ', '!', '.', '+', '/', '\t', '\n'] {
            let index = tamper_index % encoded.len();
            let mut tampered = encoded.clone().into_bytes();
            tampered[index] = forbidden as u8;            let tampered = ascii_text(tampered)?;
            prop_assert!(
                KeysetCursor::decode(&tampered, entity).is_err(),
                "non-alphabet tamper accepted"
            );
        }
        let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let index = tamper_index % encoded.len();
        let original = encoded.as_bytes()[index];
        let mut replacement = alphabet[(tamper_index + 7) % alphabet.len()];
        if replacement == original {
            replacement = alphabet[(tamper_index + 11) % alphabet.len()];
        }
        let mut tampered = encoded.clone().into_bytes();
        tampered[index] = replacement;        let tampered = ascii_text(tampered)?;
        match KeysetCursor::decode(&tampered, entity) {
            Ok(decoded) => prop_assert_ne!(decoded, cursor),
            Err(error) => prop_assert_eq!(error.code(), "VALIDATION_FAILED"),
        }

        let uuid_text = uuid_v7_text(bytes);
        let hex = uuid_text.replace('-', "");
        let mut bad_version = hex.clone().into_bytes();
        bad_version[12] = b'4';        let bad_version_hex = ascii_text(bad_version)?;
        let crafted = encode_b64url(format!("v1:{}:{}", entity.tag(), bad_version_hex).as_bytes());
        prop_assert!(
            matches!(KeysetCursor::decode(&crafted, entity), Err(error) if error.code() == "VALIDATION_FAILED"),
            "non-v7 uuid accepted"
        );
        let mut bad_variant = hex.clone().into_bytes();
        bad_variant[16] = b'c';        let bad_variant_hex = ascii_text(bad_variant)?;
        let crafted = encode_b64url(format!("v1:{}:{}", entity.tag(), bad_variant_hex).as_bytes());
        prop_assert!(
            matches!(KeysetCursor::decode(&crafted, entity), Err(error) if error.code() == "VALIDATION_FAILED"),
            "non-RFC9562 variant accepted"
        );
        let mut uppercase = hex.clone().into_bytes();
        uppercase[0] = if uppercase[0].is_ascii_digit() { b'A' } else { uppercase[0].to_ascii_uppercase() };        let uppercase_hex = ascii_text(uppercase)?;
        let crafted = encode_b64url(format!("v1:{}:{}", entity.tag(), uppercase_hex).as_bytes());
        prop_assert!(
            matches!(KeysetCursor::decode(&crafted, entity), Err(error) if error.code() == "VALIDATION_FAILED"),
            "uppercase hex accepted"
        );
        let wrong_version = encode_b64url(format!("v2:{}:{}", entity.tag(), hex).as_bytes());
        prop_assert!(KeysetCursor::decode(&wrong_version, entity).is_err());
        let wrong_tag = encode_b64url(format!("v1:{}:{}", "zzz", hex).as_bytes());
        prop_assert!(KeysetCursor::decode(&wrong_tag, entity).is_err());
        let other_tag = CursorEntity::ALL[(entity_index + 1) % CursorEntity::ALL.len()].tag();
        let cross = encode_b64url(format!("v1:{other_tag}:{hex}").as_bytes());
        prop_assert!(KeysetCursor::decode(&cross, entity).is_err());
        let trailing = encode_b64url(format!("v1:{}:{hex}0", entity.tag()).as_bytes());
        prop_assert!(KeysetCursor::decode(&trailing, entity).is_err());
        prop_assert!(KeysetCursor::decode("", entity).is_err());
        prop_assert!(KeysetCursor::decode(&"A".repeat(MAX_CURSOR_LEN + 1), entity).is_err());
        prop_assert!(PageLimit::new(0).is_err());
        prop_assert!(PageLimit::new(101).is_err());
        prop_assert_eq!(PageLimit::new(1).map(PageLimit::value), Ok(1));
        prop_assert_eq!(PageLimit::new(100).map(PageLimit::value), Ok(100));
        prop_assert_eq!(PageLimit::default().value(), 20);
        let _ = ListResponse::<jixia_contracts::Tenant> {
            items: Vec::new(),
            next_cursor: None,
        };
    }
}

const PBT_ORG_ID: &str = "org_01900000-0000-7000-8000-000000000101";
const PBT_USR_ID: &str = "usr_01900000-0000-7000-8000-000000000102";
const PBT_CAP: &str = "space.content.read";

macro_rules! reject_unknown_field {
    ($ty:ty, $base:expr, $key:expr) => {{
        let mut value = $base.clone();
        value[$key] = json!(true);
        prop_assert!(
            serde_json::from_value::<$ty>(value).is_err(),
            "{} accepted an unknown field",
            stringify!($ty)
        );
    }};
}

macro_rules! reject_null_field {
    ($ty:ty, $base:expr, $field:expr) => {{
        let mut value = $base.clone();
        value[$field] = Value::Null;
        prop_assert!(
            serde_json::from_value::<$ty>(value).is_err(),
            "{} accepted null for {}",
            stringify!($ty),
            $field
        );
    }};
}

fn check_principal_create_tristate(base: &Value) -> Result<(), TestCaseError> {
    let with_value = match serde_json::from_value::<PrincipalCreateRequest>(base.clone()) {
        Ok(parsed) => parsed,
        Err(error) => {
            return Err(TestCaseError::fail(format!(
                "valid principal create rejected: {error}"
            )))
        }
    };
    prop_assert_eq!(
        &with_value.email,
        &PatchField::Value("user@example.com".to_owned())
    );
    let mut missing = base.clone();
    missing.as_object_mut().map(|object| object.remove("email"));
    let missing = match serde_json::from_value::<PrincipalCreateRequest>(missing) {
        Ok(parsed) => parsed,
        Err(error) => {
            return Err(TestCaseError::fail(format!(
                "omitted email rejected: {error}"
            )))
        }
    };
    prop_assert_eq!(&missing.email, &PatchField::Missing);
    let mut nulled = base.clone();
    nulled["email"] = Value::Null;
    let nulled = match serde_json::from_value::<PrincipalCreateRequest>(nulled) {
        Ok(parsed) => parsed,
        Err(error) => return Err(TestCaseError::fail(format!("null email rejected: {error}"))),
    };
    prop_assert_eq!(&nulled.email, &PatchField::Null);
    prop_assert_ne!(&missing.email, &nulled.email);
    Ok(())
}

fn check_principal_update_tristate(base: &Value) -> Result<(), TestCaseError> {
    let with_value = match serde_json::from_value::<PrincipalUpdateRequest>(base.clone()) {
        Ok(parsed) => parsed,
        Err(error) => {
            return Err(TestCaseError::fail(format!(
                "valid principal update rejected: {error}"
            )))
        }
    };
    prop_assert_eq!(
        &with_value.email,
        &PatchField::Value("user@example.com".to_owned())
    );
    let mut missing = base.clone();
    missing.as_object_mut().map(|object| object.remove("email"));
    let missing = match serde_json::from_value::<PrincipalUpdateRequest>(missing) {
        Ok(parsed) => parsed,
        Err(error) => {
            return Err(TestCaseError::fail(format!(
                "omitted email rejected: {error}"
            )))
        }
    };
    prop_assert_eq!(&missing.email, &PatchField::Missing);
    let mut nulled = base.clone();
    nulled["email"] = Value::Null;
    let nulled = match serde_json::from_value::<PrincipalUpdateRequest>(nulled) {
        Ok(parsed) => parsed,
        Err(error) => return Err(TestCaseError::fail(format!("null email rejected: {error}"))),
    };
    prop_assert_eq!(&nulled.email, &PatchField::Null);
    prop_assert_ne!(&missing.email, &nulled.email);
    Ok(())
}

fn check_space_policy_create_tristate(base: &Value) -> Result<(), TestCaseError> {
    let full = match serde_json::from_value::<SpacePolicyCreateRequest>(base.clone()) {
        Ok(parsed) => parsed,
        Err(error) => {
            return Err(TestCaseError::fail(format!(
                "valid policy create rejected: {error}"
            )))
        }
    };
    prop_assert_eq!(
        &full.principal_id,
        &PatchField::Value(match PrincipalId::parse(PBT_USR_ID) {
            Ok(id) => id,
            Err(_) => return Err(TestCaseError::fail("fixed usr id")),
        })
    );
    prop_assert_eq!(
        &full.principal_kind,
        &PatchField::Value(PrincipalKind::Human)
    );
    let mut missing = base.clone();
    if let Some(object) = missing.as_object_mut() {
        object.remove("principal_id");
        object.remove("principal_kind");
    }
    let missing = match serde_json::from_value::<SpacePolicyCreateRequest>(missing) {
        Ok(parsed) => parsed,
        Err(error) => {
            return Err(TestCaseError::fail(format!(
                "omitted policy target rejected: {error}"
            )))
        }
    };
    prop_assert_eq!(&missing.principal_id, &PatchField::Missing);
    prop_assert_eq!(&missing.principal_kind, &PatchField::Missing);
    let mut nulled = base.clone();
    nulled["principal_id"] = Value::Null;
    nulled["principal_kind"] = Value::Null;
    let nulled = match serde_json::from_value::<SpacePolicyCreateRequest>(nulled) {
        Ok(parsed) => parsed,
        Err(error) => {
            return Err(TestCaseError::fail(format!(
                "null policy target rejected: {error}"
            )))
        }
    };
    prop_assert_eq!(&nulled.principal_id, &PatchField::Null);
    prop_assert_eq!(&nulled.principal_kind, &PatchField::Null);
    prop_assert_ne!(&missing.principal_id, &nulled.principal_id);
    prop_assert_ne!(&missing.principal_kind, &nulled.principal_kind);
    Ok(())
}

fn check_space_policy_update_tristate(base: &Value) -> Result<(), TestCaseError> {
    let full = match serde_json::from_value::<SpacePolicyUpdateRequest>(base.clone()) {
        Ok(parsed) => parsed,
        Err(error) => {
            return Err(TestCaseError::fail(format!(
                "valid policy update rejected: {error}"
            )))
        }
    };
    prop_assert_eq!(
        &full.principal_id,
        &PatchField::Value(match PrincipalId::parse(PBT_USR_ID) {
            Ok(id) => id,
            Err(_) => return Err(TestCaseError::fail("fixed usr id")),
        })
    );
    prop_assert_eq!(
        &full.principal_kind,
        &PatchField::Value(PrincipalKind::Human)
    );
    let mut missing = base.clone();
    if let Some(object) = missing.as_object_mut() {
        object.remove("principal_id");
        object.remove("principal_kind");
    }
    let missing = match serde_json::from_value::<SpacePolicyUpdateRequest>(missing) {
        Ok(parsed) => parsed,
        Err(error) => {
            return Err(TestCaseError::fail(format!(
                "omitted policy target rejected: {error}"
            )))
        }
    };
    prop_assert_eq!(&missing.principal_id, &PatchField::Missing);
    prop_assert_eq!(&missing.principal_kind, &PatchField::Missing);
    let mut nulled = base.clone();
    nulled["principal_id"] = Value::Null;
    nulled["principal_kind"] = Value::Null;
    let nulled = match serde_json::from_value::<SpacePolicyUpdateRequest>(nulled) {
        Ok(parsed) => parsed,
        Err(error) => {
            return Err(TestCaseError::fail(format!(
                "null policy target rejected: {error}"
            )))
        }
    };
    prop_assert_eq!(&nulled.principal_id, &PatchField::Null);
    prop_assert_eq!(&nulled.principal_kind, &PatchField::Null);
    prop_assert_ne!(&missing.principal_id, &nulled.principal_id);
    prop_assert_ne!(&missing.principal_kind, &nulled.principal_kind);
    Ok(())
}

fn check_wave1_request_dto(
    dto_index: usize,
    unknown_key: &str,
    null_selector: usize,
) -> Result<(), TestCaseError> {
    match dto_index {
        0 => {
            let base = json!({"name":"Tenant Name","allow_self_registration":true});
            reject_unknown_field!(TenantUpdateRequest, base, unknown_key);
            reject_null_field!(TenantUpdateRequest, base, "name");
            reject_null_field!(TenantUpdateRequest, base, "allow_self_registration");
            let parsed = match serde_json::from_value::<TenantUpdateRequest>(base) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "valid tenant update rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(parsed.name.as_deref(), Some("Tenant Name"));
            prop_assert_eq!(parsed.allow_self_registration, Some(true));
            let empty = match serde_json::from_value::<TenantUpdateRequest>(json!({})) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "empty tenant update rejected: {error}"
                    )))
                }
            };
            prop_assert!(empty.name.is_none() && empty.allow_self_registration.is_none());
        }
        1 => {
            let base = json!({"slug":"acme","name":"Acme"});
            reject_unknown_field!(OrganizationCreateRequest, base, unknown_key);
            reject_null_field!(OrganizationCreateRequest, base, "slug");
            reject_null_field!(OrganizationCreateRequest, base, "name");
            prop_assert!(serde_json::from_value::<OrganizationCreateRequest>(base).is_ok());
        }
        2 => {
            let base = json!({"slug":"acme","name":"Acme"});
            reject_unknown_field!(OrganizationUpdateRequest, base, unknown_key);
            reject_null_field!(OrganizationUpdateRequest, base, "slug");
            reject_null_field!(OrganizationUpdateRequest, base, "name");
            let empty = match serde_json::from_value::<OrganizationUpdateRequest>(json!({})) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "empty organization update rejected: {error}"
                    )))
                }
            };
            prop_assert!(empty.slug.is_none() && empty.name.is_none());
            prop_assert!(serde_json::from_value::<OrganizationUpdateRequest>(base).is_ok());
        }
        3 => {
            let base = json!({"to_status":"active"});
            reject_unknown_field!(StateTransitionRequest, base, unknown_key);
            reject_null_field!(StateTransitionRequest, base, "to_status");
            let empty_status =
                serde_json::from_value::<StateTransitionRequest>(json!({"to_status":""}));
            prop_assert!(empty_status.is_err());
            let parsed = match serde_json::from_value::<StateTransitionRequest>(base) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "valid transition rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(parsed.to_status, "active");
        }
        4 => {
            let base = json!({"kind":"human","email":"user@example.com","display_name":"User"});
            reject_unknown_field!(PrincipalCreateRequest, base, unknown_key);
            reject_null_field!(PrincipalCreateRequest, base, "kind");
            reject_null_field!(PrincipalCreateRequest, base, "display_name");
            check_principal_create_tristate(&base)?;
        }
        5 => {
            let base = json!({"email":"user@example.com","display_name":"User"});
            reject_unknown_field!(PrincipalUpdateRequest, base, unknown_key);
            reject_null_field!(PrincipalUpdateRequest, base, "display_name");
            check_principal_update_tristate(&base)?;
        }
        6 => {
            let base = json!({"credential_kind":"password","secret":"dto-secret-canary","expires_at":"2026-01-01T00:00:00Z"});
            reject_unknown_field!(CredentialCreateRequest, base, unknown_key);
            reject_null_field!(CredentialCreateRequest, base, "credential_kind");
            reject_null_field!(CredentialCreateRequest, base, "secret");
            let empty_secret = serde_json::from_value::<CredentialCreateRequest>(
                json!({"credential_kind":"password","secret":""}),
            );
            prop_assert!(empty_secret.is_err());
            let parsed = match serde_json::from_value::<CredentialCreateRequest>(base.clone()) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "valid credential create rejected: {error}"
                    )))
                }
            };
            prop_assert!(matches!(&parsed.expires_at, PatchField::Value(_)));
            let mut missing = base.clone();
            missing
                .as_object_mut()
                .map(|object| object.remove("expires_at"));
            let missing = match serde_json::from_value::<CredentialCreateRequest>(missing) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "omitted expires_at rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(&missing.expires_at, &PatchField::Missing);
            let mut nulled = base.clone();
            nulled["expires_at"] = Value::Null;
            let nulled = match serde_json::from_value::<CredentialCreateRequest>(nulled) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "null expires_at rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(&nulled.expires_at, &PatchField::Null);
            prop_assert_ne!(&missing.expires_at, &nulled.expires_at);
            let debug = format!("{parsed:?}");
            prop_assert!(!debug.contains("dto-secret-canary"));
            prop_assert!(debug.contains("[REDACTED]"));
        }
        7 => {
            let base = json!({"organization_id":PBT_ORG_ID,"slug":"space-one","name":"Space One","visibility":"private"});
            reject_unknown_field!(SpaceCreateRequest, base, unknown_key);
            for field in ["organization_id", "slug", "name", "visibility"] {
                reject_null_field!(SpaceCreateRequest, base, field);
            }
            prop_assert!(serde_json::from_value::<SpaceCreateRequest>(base).is_ok());
        }
        8 => {
            let base = json!({"slug":"space-one","name":"Space One","visibility":"public"});
            reject_unknown_field!(SpaceUpdateRequest, base, unknown_key);
            for field in ["slug", "name", "visibility"] {
                reject_null_field!(SpaceUpdateRequest, base, field);
            }
            let empty = match serde_json::from_value::<SpaceUpdateRequest>(json!({})) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "empty space update rejected: {error}"
                    )))
                }
            };
            prop_assert!(
                empty.slug.is_none() && empty.name.is_none() && empty.visibility.is_none()
            );
            prop_assert!(serde_json::from_value::<SpaceUpdateRequest>(base).is_ok());
        }
        9 => {
            let base = json!({"effect":"allow","principal_id":PBT_USR_ID,"principal_kind":"human","capability_id":PBT_CAP});
            reject_unknown_field!(SpacePolicyCreateRequest, base, unknown_key);
            reject_null_field!(SpacePolicyCreateRequest, base, "effect");
            reject_null_field!(SpacePolicyCreateRequest, base, "capability_id");
            check_space_policy_create_tristate(&base)?;
        }
        10 => {
            let base = json!({"effect":"deny","principal_id":PBT_USR_ID,"principal_kind":"human","capability_id":"space.content.write"});
            reject_unknown_field!(SpacePolicyUpdateRequest, base, unknown_key);
            reject_null_field!(SpacePolicyUpdateRequest, base, "effect");
            reject_null_field!(SpacePolicyUpdateRequest, base, "capability_id");
            check_space_policy_update_tristate(&base)?;
            let empty = match serde_json::from_value::<SpacePolicyUpdateRequest>(json!({})) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "empty policy update rejected: {error}"
                    )))
                }
            };
            prop_assert!(empty.effect.is_none() && empty.capability_id.is_none());
            prop_assert_eq!(empty.principal_id, PatchField::Missing);
        }
        11 => {
            let base = json!({"version":1,"require_approval_for_high_risk":true,"allow_agent_autonomy":false});
            reject_unknown_field!(SpaceConfigurationPutRequest, base, unknown_key);
            for field in [
                "version",
                "require_approval_for_high_risk",
                "allow_agent_autonomy",
            ] {
                reject_null_field!(SpaceConfigurationPutRequest, base, field);
            }
            let zero_version = serde_json::from_value::<SpaceConfigurationPutRequest>(
                json!({"version":0,"require_approval_for_high_risk":true,"allow_agent_autonomy":false}),
            );
            prop_assert!(zero_version.is_err());
            let huge_version = serde_json::from_value::<SpaceConfigurationPutRequest>(
                json!({"version":4294967296_u64,"require_approval_for_high_risk":true,"allow_agent_autonomy":false}),
            );
            prop_assert!(huge_version.is_err());
            let parsed = match serde_json::from_value::<SpaceConfigurationPutRequest>(base) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "valid configuration rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(parsed.version, 1);
            prop_assert!(parsed.require_approval_for_high_risk);
            prop_assert!(!parsed.allow_agent_autonomy);
        }
        _ => return Err(TestCaseError::fail("invalid DTO index")),
    }
    let _ = null_selector;
    Ok(())
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave1_request_strict_unknown_field_and_null_rejection(
        dto_index in 0usize..12,
        unknown_key in "extra_[a-z0-9]{1,24}",
        null_selector in 0usize..16,
    ) {
        announce("pbt_wave1_request_strict_unknown_field_and_null_rejection");
        check_wave1_request_dto(dto_index, &unknown_key, null_selector)?;
    }
}

const PBT_ORG_B: &str = "org_01900000-0000-7000-8000-000000000105";
const PBT_SPACE_ID: &str = "spc_01900000-0000-7000-8000-000000000106";
const PBT_ROLE_ID: &str = "rol_01900000-0000-7000-8000-000000000107";
const PBT_PERMISSION_ID: &str = "prm_01900000-0000-7000-8000-000000000108";

macro_rules! reject_pr2_unknown_field {
    ($ty:ty, $base:expr, $key:expr) => {{
        let mut value = $base.clone();
        value[$key] = json!(true);
        prop_assert!(
            serde_json::from_value::<$ty>(value).is_err(),
            "{} accepted an unknown field",
            stringify!($ty)
        );
    }};
}

macro_rules! reject_pr2_null_field {
    ($ty:ty, $base:expr, $field:expr) => {{
        let mut value = $base.clone();
        value[$field] = Value::Null;
        prop_assert!(
            serde_json::from_value::<$ty>(value).is_err(),
            "{} accepted null for {}",
            stringify!($ty),
            $field
        );
    }};
}

fn check_wave1_pr2_request_dto(
    dto_index: usize,
    unknown_key: &str,
    null_selector: usize,
) -> Result<(), TestCaseError> {
    let _ = null_selector;
    match dto_index {
        0 => {
            let base = json!({"principal_id": PBT_USR_ID, "member_role": "member"});
            reject_pr2_unknown_field!(OrganizationMembershipCreateRequest, base, unknown_key);
            reject_pr2_null_field!(OrganizationMembershipCreateRequest, base, "principal_id");
            reject_pr2_null_field!(OrganizationMembershipCreateRequest, base, "member_role");
            let invalid = serde_json::from_value::<OrganizationMembershipCreateRequest>(
                json!({"principal_id": PBT_USR_ID, "member_role": "invalid"}),
            );
            prop_assert!(invalid.is_err());
            let parsed = match serde_json::from_value::<OrganizationMembershipCreateRequest>(base) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "valid org membership create rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(parsed.member_role, jixia_contracts::MemberRole::Member);
        }
        1 => {
            let base = json!({"member_role": "admin"});
            reject_pr2_unknown_field!(OrganizationMembershipUpdateRequest, base, unknown_key);
            reject_pr2_null_field!(OrganizationMembershipUpdateRequest, base, "member_role");
            let invalid = serde_json::from_value::<OrganizationMembershipUpdateRequest>(
                json!({"member_role": "invalid"}),
            );
            prop_assert!(invalid.is_err());
            let parsed = match serde_json::from_value::<OrganizationMembershipUpdateRequest>(base) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "valid org membership update rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(parsed.member_role, jixia_contracts::MemberRole::Admin);
        }
        2 => {
            let base = json!({"principal_id": PBT_USR_ID});
            reject_pr2_unknown_field!(SpaceMembershipCreateRequest, base, unknown_key);
            reject_pr2_null_field!(SpaceMembershipCreateRequest, base, "principal_id");
            let parsed = match serde_json::from_value::<SpaceMembershipCreateRequest>(base) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "valid space membership create rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(parsed.principal_id.to_external(), PBT_USR_ID);
        }
        3 => {
            let base = json!({
                "scope_kind": "organization",
                "organization_id": PBT_ORG_ID,
                "space_id": null,
                "name": "Org Role",
                "description": "Role description"
            });
            reject_pr2_unknown_field!(RoleCreateRequest, base, unknown_key);
            reject_pr2_null_field!(RoleCreateRequest, base, "scope_kind");
            reject_pr2_null_field!(RoleCreateRequest, base, "name");
            let invalid = serde_json::from_value::<RoleCreateRequest>(json!({
                "scope_kind": "invalid",
                "organization_id": PBT_ORG_ID,
                "name": "Org Role"
            }));
            prop_assert!(invalid.is_err());
            let parsed = match serde_json::from_value::<RoleCreateRequest>(base.clone()) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "valid role create rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(parsed.scope_kind, ScopeKind::Organization);
            prop_assert!(parsed.organization_id.is_some());
            prop_assert!(parsed.space_id.is_none());
            prop_assert_eq!(parsed.description.as_deref(), Some("Role description"));
            let nullable = serde_json::from_value::<RoleCreateRequest>(json!({
                "scope_kind": "space",
                "organization_id": PBT_ORG_ID,
                "space_id": PBT_SPACE_ID,
                "name": "Space Role",
                "description": null
            }));
            let nullable = match nullable {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "nullable role create rejected: {error}"
                    )))
                }
            };
            prop_assert!(nullable.description.is_none());
            let omitted = serde_json::from_value::<RoleCreateRequest>(json!({
                "scope_kind": "tenant",
                "name": "Tenant Role"
            }));
            let omitted = match omitted {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "omitted role scope rejected: {error}"
                    )))
                }
            };
            prop_assert!(omitted.organization_id.is_none() && omitted.space_id.is_none());
        }
        4 => {
            let base = json!({"name": "Updated Role", "description": "Updated description"});
            reject_pr2_unknown_field!(RoleUpdateRequest, base, unknown_key);
            reject_pr2_null_field!(RoleUpdateRequest, base, "name");
            let parsed = match serde_json::from_value::<RoleUpdateRequest>(base.clone()) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "valid role update rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(parsed.name.as_deref(), Some("Updated Role"));
            prop_assert_eq!(
                parsed.description,
                PatchField::Value("Updated description".to_owned())
            );
            let mut omitted = base.clone();
            omitted
                .as_object_mut()
                .map(|object| object.remove("description"));
            let missing = match serde_json::from_value::<RoleUpdateRequest>(omitted) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "omitted role description rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(&missing.description, &PatchField::Missing);
            let mut nulled = base;
            nulled["description"] = Value::Null;
            let null_value = match serde_json::from_value::<RoleUpdateRequest>(nulled) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "null role description rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(&null_value.description, &PatchField::Null);
            prop_assert_ne!(&missing.description, &null_value.description);
            let empty = match serde_json::from_value::<RoleUpdateRequest>(json!({})) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "empty role update rejected: {error}"
                    )))
                }
            };
            prop_assert!(empty.name.is_none());
            prop_assert_eq!(empty.description, PatchField::Missing);
        }
        5 => {
            let base = json!({
                "capability_id": "space.content.read",
                "risk_level": "high",
                "description": "Read space content"
            });
            reject_pr2_unknown_field!(PermissionCreateRequest, base, unknown_key);
            for field in ["capability_id", "risk_level", "description"] {
                reject_pr2_null_field!(PermissionCreateRequest, base, field);
            }
            let invalid_capability = serde_json::from_value::<PermissionCreateRequest>(json!({
                "capability_id": "invalid",
                "risk_level": "low",
                "description": "Read"
            }));
            prop_assert!(invalid_capability.is_err());
            let invalid_risk = serde_json::from_value::<PermissionCreateRequest>(json!({
                "capability_id": "space.content.read",
                "risk_level": "unknown",
                "description": "Read"
            }));
            prop_assert!(invalid_risk.is_err());
            let parsed = match serde_json::from_value::<PermissionCreateRequest>(base) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "valid permission create rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(parsed.capability_id.as_str(), "space.content.read");
            prop_assert_eq!(parsed.risk_level, jixia_contracts::RiskLevel::High);
            prop_assert_eq!(parsed.description, "Read space content");
        }
        6 => {
            let base = json!({"permission_id": PBT_PERMISSION_ID});
            reject_pr2_unknown_field!(RolePermissionBindRequest, base, unknown_key);
            reject_pr2_null_field!(RolePermissionBindRequest, base, "permission_id");
            let parsed = match serde_json::from_value::<RolePermissionBindRequest>(base) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "valid role permission bind rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(parsed.permission_id.to_external(), PBT_PERMISSION_ID);
        }
        7 => {
            let base = json!({
                "principal_id": PBT_USR_ID,
                "role_id": PBT_ROLE_ID,
                "scope_kind": "space",
                "organization_id": PBT_ORG_ID,
                "space_id": PBT_SPACE_ID
            });
            reject_pr2_unknown_field!(RoleAssignmentCreateRequest, base, unknown_key);
            for field in ["principal_id", "role_id", "scope_kind"] {
                reject_pr2_null_field!(RoleAssignmentCreateRequest, base, field);
            }
            let invalid_scope = serde_json::from_value::<RoleAssignmentCreateRequest>(json!({
                "principal_id": PBT_USR_ID,
                "role_id": PBT_ROLE_ID,
                "scope_kind": "invalid"
            }));
            prop_assert!(invalid_scope.is_err());
            let parsed = match serde_json::from_value::<RoleAssignmentCreateRequest>(base) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "valid role assignment create rejected: {error}"
                    )))
                }
            };
            prop_assert_eq!(parsed.principal_id.to_external(), PBT_USR_ID);
            prop_assert_eq!(parsed.role_id.to_external(), PBT_ROLE_ID);
            prop_assert_eq!(parsed.scope_kind, ScopeKind::Space);
            let tenant = match serde_json::from_value::<RoleAssignmentCreateRequest>(json!({
                "principal_id": PBT_USR_ID,
                "role_id": PBT_ROLE_ID,
                "scope_kind": "tenant",
                "organization_id": null,
                "space_id": null
            })) {
                Ok(parsed) => parsed,
                Err(error) => {
                    return Err(TestCaseError::fail(format!(
                        "nullable tenant assignment rejected: {error}"
                    )))
                }
            };
            prop_assert!(tenant.organization_id.is_none() && tenant.space_id.is_none());
        }
        _ => return Err(TestCaseError::fail("invalid PR-2 DTO index")),
    }
    let _ = PermissionId::parse(PBT_PERMISSION_ID);
    let _ = RoleId::parse(PBT_ROLE_ID);
    let _ = OrganizationId::parse(PBT_ORG_B);
    Ok(())
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave1_pr2_request_strict_unknown_field_and_null_rejection(
        dto_index in 0usize..8,
        unknown_key in "extra_[a-z0-9]{1,24}",
        null_selector in 0usize..16,
    ) {
        announce("pbt_wave1_pr2_request_strict_unknown_field_and_null_rejection");
        check_wave1_pr2_request_dto(dto_index, &unknown_key, null_selector)?;
    }
}

const PR2_CURSOR_ENTITIES: [CursorEntity; 5] = [
    CursorEntity::OrganizationMembership,
    CursorEntity::SpaceMembership,
    CursorEntity::Role,
    CursorEntity::Permission,
    CursorEntity::RoleAssignment,
];

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_pr2_keyset_cursor_entity_isolation(
        entity_index in 0usize..5,
        bytes in proptest::array::uniform16(any::<u8>()),
        tamper_index in 0usize..64,
    ) {
        announce("pbt_pr2_keyset_cursor_entity_isolation");
        let entity = PR2_CURSOR_ENTITIES[entity_index];
        let id = uuid_from_v7_bytes(bytes);
        let cursor = match KeysetCursor::new(entity, id) {
            Ok(cursor) => cursor,
            Err(error) => return Err(TestCaseError::fail(format!("valid cursor rejected: {error}"))),
        };
        let encoded = cursor.encode();
        prop_assert_eq!(KeysetCursor::decode(&encoded, entity).ok(), Some(cursor));
        for candidate in PR2_CURSOR_ENTITIES {
            if candidate != entity {
                prop_assert!(KeysetCursor::decode(&encoded, candidate).is_err());
            }
        }
        for candidate in CursorEntity::ALL {
            if candidate != entity {
                prop_assert!(KeysetCursor::decode(&encoded, candidate).is_err());
            }
        }
        for entity_candidate in PR2_CURSOR_ENTITIES {
            let cursor = match KeysetCursor::new(entity_candidate, uuid_from_v7_bytes(bytes)) {
                Ok(cursor) => cursor,
                Err(error) => return Err(TestCaseError::fail(format!("valid cursor rejected: {error}"))),
            };
            let encoded_candidate = cursor.encode();
            prop_assert_eq!(KeysetCursor::decode(&encoded_candidate, entity_candidate).ok(), Some(cursor));
            for other in PR2_CURSOR_ENTITIES {
                if other != entity_candidate {
                    prop_assert!(KeysetCursor::decode(&encoded_candidate, other).is_err());
                }
            }
        }
        let six = format!("{encoded}!");
        prop_assert!(KeysetCursor::decode(&six, entity).is_err());
        let index = tamper_index % encoded.len();
        let mut tampered = encoded.into_bytes();
        tampered[index] = b'!';
        let tampered = match String::from_utf8(tampered) {
            Ok(value) => value,
            Err(_) => return Err(TestCaseError::fail("ascii tamper")),
        };
        prop_assert!(KeysetCursor::decode(&tampered, entity).is_err());
        let _ = PBT_CAP;
    }
}
