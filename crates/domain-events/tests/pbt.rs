use jixia_contracts::{
    EventEnvelope, EventId, EventPayload, EventType, OutboxStatus, TenantId, UuidString,
    MAX_EVENT_HOP_COUNT,
};
use jixia_domain_events::{
    is_outbox_retention_eligible, plan_derived_event, receipt_key, BackoffPolicy, ConsumerName,
    DeadLetterReason, DeliveryOutcome, DispatchAction, EventsError, HostEventRef,
};
use proptest::prelude::*;
use proptest::test_runner::{RngSeed, TestCaseError};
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

fn uuid_v7_text(tail: u64) -> String {
    format!(
        "01900000-0000-7000-8000-{:012x}",
        tail & 0x0000_ffff_ffff_ffff
    )
}

fn event_id(tail: u64) -> EventId {
    match EventId::parse(&format!("evt_{}", uuid_v7_text(tail))) {
        Ok(value) => value,
        Err(error) => panic!("invalid event id: {error}"),
    }
}

fn tenant_id(tail: u64) -> TenantId {
    match TenantId::parse(&format!("tnt_{}", uuid_v7_text(tail))) {
        Ok(value) => value,
        Err(error) => panic!("invalid tenant id: {error}"),
    }
}

fn uuid_string(tail: u64) -> UuidString {
    match UuidString::parse(&uuid_v7_text(tail)) {
        Ok(value) => value,
        Err(error) => panic!("invalid uuid string: {error}"),
    }
}

fn expected_consumer_name(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > 128 {
        return false;
    }
    let mut segment_has_char = false;
    let mut segment_first = true;
    for byte in raw.bytes() {
        if byte == b'.' {
            if !segment_has_char {
                return false;
            }
            segment_has_char = false;
            segment_first = true;
            continue;
        }
        if segment_first {
            if !byte.is_ascii_lowercase() {
                return false;
            }
            segment_first = false;
            segment_has_char = true;
        } else if byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' {
            segment_has_char = true;
        } else {
            return false;
        }
    }
    segment_has_char
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave3_outbox_dispatch_policy(
        max_attempts in 1u32..=20,
        base_ms in 100u64..=60_000,
        max_raw_ms in 1_000u64..=86_400_000,
        current_attempts in 0u32..=24,
        outcome_index in 0usize..3,
    ) {
        announce("pbt_wave3_outbox_dispatch_policy");
        let max_ms = max_raw_ms.max(base_ms);
        let policy = match BackoffPolicy::new(max_attempts, base_ms, max_ms) {
            Ok(value) => value,
            Err(error) => return Err(TestCaseError::fail(format!("valid policy rejected: {error}"))),
        };
        let outcome = match outcome_index {
            0 => DeliveryOutcome::Delivered,
            1 => DeliveryOutcome::RetryableFailure,
            _ => DeliveryOutcome::PermanentFailure,
        };
        let plan = policy.plan(current_attempts, outcome);
        if current_attempts >= max_attempts {
            let rejected = matches!(plan, Err(EventsError::InvalidAttemptState { .. }));
            prop_assert!(rejected);
            return Ok(());
        }
        let action = match plan {
            Ok(value) => value,
            Err(error) => return Err(TestCaseError::fail(format!("valid plan rejected: {error}"))),
        };
        let next_attempts = current_attempts + 1;
        match outcome {
            DeliveryOutcome::Delivered => {
                prop_assert_eq!(action, DispatchAction::MarkDispatched { attempts: next_attempts });
            }
            DeliveryOutcome::PermanentFailure => {
                prop_assert_eq!(
                    action,
                    DispatchAction::DeadLetter {
                        attempts: next_attempts,
                        reason: DeadLetterReason::PermanentFailure,
                    }
                );
            }
            DeliveryOutcome::RetryableFailure => {
                if next_attempts >= max_attempts {
                    prop_assert_eq!(
                        action,
                        DispatchAction::DeadLetter {
                            attempts: next_attempts,
                            reason: DeadLetterReason::RetryBudgetExhausted,
                        }
                    );
                } else {
                    let expected_delay = {
                        let factor = 1_u128 << (next_attempts - 1);
                        let raw = u128::from(base_ms).saturating_mul(factor);
                        u64::try_from(raw.min(u128::from(max_ms))).unwrap_or(max_ms)
                    };
                    prop_assert_eq!(
                        action,
                        DispatchAction::RetryLater {
                            attempts: next_attempts,
                            delay_ms: expected_delay,
                        }
                    );
                    prop_assert!(expected_delay >= base_ms && expected_delay <= max_ms);
                    let previous_delay = if next_attempts > 1 {
                        policy.delay_ms_for_attempt(next_attempts - 1)
                    } else {
                        0
                    };
                    prop_assert!(expected_delay >= previous_delay);
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave3_event_derivation_hop_causation(
        hop_count in 0u8..=(MAX_EVENT_HOP_COUNT + 2),
        event_tail in any::<u64>(),
        correlation_tail in any::<u64>(),
    ) {
        announce("pbt_wave3_event_derivation_hop_causation");
        let parent_id = event_id(event_tail);
        let correlation = uuid_string(correlation_tail);
        let parent = HostEventRef {
            event_id: parent_id,
            correlation_id: correlation,
            hop_count,
        };
        let planned = plan_derived_event(&parent);
        if hop_count >= MAX_EVENT_HOP_COUNT {
            match planned {
                Err(error) => prop_assert_eq!(error.code(), "INVALID_EVENT"),
                Ok(_) => return Err(TestCaseError::fail("hop overflow produced a derived event")),
            }
            return Ok(());
        }
        let plan = match planned {
            Ok(value) => value,
            Err(error) => return Err(TestCaseError::fail(format!("valid derivation rejected: {error}"))),
        };
        prop_assert_eq!(plan.hop_count, hop_count + 1);
        prop_assert_eq!(plan.correlation_id, correlation);
        prop_assert_eq!(plan.causation_id.as_uuid(), parent_id.as_uuid());
        prop_assert_eq!(plan.causation_id.to_string(), parent_id.as_uuid().to_string());
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave3_outbox_retention_safety(
        status_index in 0usize..3,
        dispatched_at in prop::option::of(-100_000_000i64..100_000_000i64),
        cutoff in -100_000_000i64..100_000_000i64,
        equal_boundary in any::<bool>(),
    ) {
        announce("pbt_wave3_outbox_retention_safety");
        let status = match status_index {
            0 => OutboxStatus::Pending,
            1 => OutboxStatus::Dispatched,
            _ => OutboxStatus::DeadLetter,
        };
        let cutoff = if equal_boundary {
            match dispatched_at {
                Some(value) => value,
                None => cutoff,
            }
        } else {
            cutoff
        };
        let eligible = is_outbox_retention_eligible(status, dispatched_at, cutoff);
        let expected = matches!(status, OutboxStatus::Dispatched)
            && dispatched_at.is_some_and(|value| value < cutoff);
        prop_assert_eq!(eligible, expected);
        if matches!(status, OutboxStatus::Pending | OutboxStatus::DeadLetter) {
            prop_assert!(!eligible);
        }
        if dispatched_at.is_none() {
            prop_assert!(!eligible);
        }
        if equal_boundary {
            prop_assert!(!eligible);
        }
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave3_consumer_receipt_idempotency(
        operations in prop::collection::vec((0usize..3, 0usize..4, 0usize..6), 0..40),
        raw_name in prop::collection::vec(prop_oneof![
            Just('a'),
            Just('b'),
            Just('z'),
            Just('0'),
            Just('9'),
            Just('_'),
            Just('.'),
            Just('-'),
            Just('A'),
            Just(' '),
        ], 0..20).prop_map(|chars| chars.into_iter().collect::<String>()),
    ) {
        announce("pbt_wave3_consumer_receipt_idempotency");
        let tenant_tails = [101u64, 202, 303];
        let consumers = ["consumer.one", "consumer.two", "a", "a.b_c"];
        let event_tails = [11u64, 22, 33, 44, 55, 66];
        let mut receipts: BTreeSet<(String, String, String)> = BTreeSet::new();
        let mut side_effects = 0usize;
        for (tenant_index, consumer_index, event_index) in &operations {
            let consumer = match ConsumerName::parse(consumers[*consumer_index]) {
                Ok(value) => value,
                Err(error) => return Err(TestCaseError::fail(format!("valid consumer rejected: {error}"))),
            };
            let key = receipt_key(
                tenant_id(tenant_tails[*tenant_index]),
                &consumer,
                event_id(event_tails[*event_index]),
            );
            let identity = (key.tenant_id.as_uuid().to_string(), key.consumer_name.as_str().to_owned(), key.event_id.as_uuid().to_string());
            let inserted = receipts.insert(identity.clone());
            if inserted {
                side_effects += 1;
            }
        }
        let unique_count = receipts.len();
        prop_assert_eq!(side_effects, unique_count);
        for (tenant_index, consumer_index, event_index) in &operations {
            let consumer = match ConsumerName::parse(consumers[*consumer_index]) {
                Ok(value) => value,
                Err(_) => return Err(TestCaseError::fail("valid consumer rejected")),
            };
            let key = receipt_key(
                tenant_id(tenant_tails[*tenant_index]),
                &consumer,
                event_id(event_tails[*event_index]),
            );
            let identity = (key.tenant_id.as_uuid().to_string(), key.consumer_name.as_str().to_owned(), key.event_id.as_uuid().to_string());
            prop_assert!(receipts.contains(&identity));
        }
        let parsed = ConsumerName::parse(&raw_name);
        prop_assert_eq!(parsed.is_ok(), expected_consumer_name(&raw_name));
        if let Ok(name) = parsed {
            prop_assert_eq!(name.as_str(), raw_name.as_str());
        }
        for invalid in ["", "Upper", "a..b", ".a", "a.", "1a", "a_b-c", &"a".repeat(129)] {
            prop_assert!(ConsumerName::parse(invalid).is_err());
        }
        let valid_128 = "a".repeat(128);
        prop_assert!(ConsumerName::parse(&valid_128).is_ok());
    }
}

#[test]
fn envelope_rejects_hop_count_above_max() {
    let parent = HostEventRef {
        event_id: event_id(1),
        correlation_id: uuid_string(2),
        hop_count: MAX_EVENT_HOP_COUNT,
    };
    assert_eq!(
        plan_derived_event(&parent).map_err(|error| error.code()),
        Err("INVALID_EVENT")
    );
    let base = EventEnvelope {
        event_id: event_id(1),
        event_type: match EventType::parse("space.updated") {
            Ok(value) => value,
            Err(error) => panic!("invalid event type: {error}"),
        },
        event_version: 1,
        tenant_id: tenant_id(3),
        correlation_id: uuid_string(2),
        causation_id: None,
        hop_count: MAX_EVENT_HOP_COUNT,
        actor_principal_id: None,
        payload: EventPayload {
            entity_type: jixia_contracts::EntityType::Space,
            entity_id: match jixia_contracts::AnyEntityId::parse(
                "spc_01900000-0000-7000-8000-000000000107",
            ) {
                Ok(value) => value,
                Err(error) => panic!("invalid entity id: {error}"),
            },
            operation: jixia_contracts::EventOperation::Updated,
        },
        occurred_at: match jixia_contracts::UtcTimestamp::parse("2026-01-01T00:00:00Z") {
            Ok(value) => value,
            Err(error) => panic!("invalid timestamp: {error}"),
        },
    };
    assert!(base.validate().is_ok());
    let mut overflow = base.clone();
    overflow.hop_count = MAX_EVENT_HOP_COUNT + 1;
    assert!(overflow.validate().is_err());
    assert!(overflow.validate().is_err());
}
