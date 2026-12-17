use jixia_contracts::{
    effective_delegated_capabilities, evaluate, transition_agent_run, transition_credential,
    transition_delegation_grant, transition_membership, transition_organization,
    transition_principal, transition_space, transition_tenant, AgentRunId, AgentRunStatus,
    ApprovalRequestId, AuditLogId, AuthorizationRequest, CapabilityId, CredentialId,
    CredentialStatus, Decision, DelegationGrant, DelegationGrantId, DelegationGrantStatus,
    DenyReason, EventEnvelope, EventId, MembershipId, MembershipStatus, OrganizationId,
    OrganizationStatus, PermissionId, PolicyEffect, PolicyRule, PrincipalId, PrincipalKind,
    PrincipalStatus, ResourceId, RoleAssignmentId, RoleId, SpaceConfigId, SpaceId, SpacePolicyId,
    SpaceStatus, TenantId, TenantStatus, UtcTimestamp, CODE_INVALID_STATE_TRANSITION,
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
            "PBT property={property} seed={PBT_SEED} cases={PBT_CASES} iterations={PBT_CASES}"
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
