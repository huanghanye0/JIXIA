use jixia_contracts::{ApprovalStatus, AuditDecision, ResourceId, UtcTimestamp};
use jixia_domain_audit::{
    approval_status_as_str, archive_jsonl_file_name, archive_manifest_file_name,
    audit_decision_as_str, format_archive_jsonl_line, format_archive_manifest_json,
    parse_approval_status, parse_audit_decision, project_resource_id,
    validate_archive_batch_bounds, validate_archive_batch_limit, validate_archive_cursor_monotonic,
    validate_archive_purge_conservation, validate_archive_sha256_hex, validate_archive_uri,
    validate_audit_retention_cutoff, AuditArchiveManifest, AuditArchiveRecord,
    RESOURCE_KIND_RESOURCE,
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

fn parse_timestamp(raw: &str) -> UtcTimestamp {
    match UtcTimestamp::parse(raw) {
        Ok(value) => value,
        Err(error) => panic!("invalid test timestamp {raw}: {error}"),
    }
}

fn uuid_text(tail: u64) -> String {
    format!(
        "01900000-0000-7000-8000-{:012x}",
        tail & 0x0000_ffff_ffff_ffff
    )
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave4_audit_retention_cutoff_floor(
        fraction_nanos in 0u32..1_000_000_000,
        selector in 0usize..4,
    ) {
        announce("pbt_wave4_audit_retention_cutoff_floor");
        let now = parse_timestamp("2026-01-01T00:00:00Z");
        let (raw, expected_ok) = match selector {
            0 => (
                format!("2025-01-01T00:00:00.{fraction_nanos:09}Z"),
                fraction_nanos == 0,
            ),
            1 => ("2024-12-31T23:59:59Z".to_owned(), true),
            2 => ("2025-01-01T00:00:01Z".to_owned(), false),
            _ => ("2024-01-01T00:00:00Z".to_owned(), true),
        };
        let cutoff = parse_timestamp(&raw);
        prop_assert_eq!(
            validate_audit_retention_cutoff(cutoff, now).is_ok(),
            expected_ok,
            "cutoff={} selector={}",
            raw,
            selector
        );
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave4_audit_archive_cursor_and_batch_bounds(
        previous_tail in 0u64..4096,
        next_tail in 0u64..4096,
        second_offset in 0u8..2,
        row_count in 0u64..16,
    ) {
        announce("pbt_wave4_audit_archive_cursor_and_batch_bounds");
        let previous_id = uuid_text(previous_tail);
        let next_id = uuid_text(next_tail);
        let previous_ts = parse_timestamp("2025-01-01T00:00:00Z");
        let next_ts = if second_offset == 0 {
            parse_timestamp("2025-01-01T00:00:00Z")
        } else {
            parse_timestamp("2025-01-01T00:00:01Z")
        };
        let expected_monotonic =
            (second_offset > 0) || (next_id.as_str() > previous_id.as_str());
        prop_assert_eq!(
            validate_archive_cursor_monotonic(Some((previous_ts, &previous_id)), (next_ts, &next_id)).is_ok(),
            expected_monotonic
        );
        prop_assert!(validate_archive_cursor_monotonic(None, (next_ts, &next_id)).is_ok());

        let cutoff = parse_timestamp("2025-06-01T00:00:00Z");
        let min_ts = parse_timestamp("2025-01-01T00:00:00Z");
        let max_ts = parse_timestamp("2025-01-02T00:00:00Z");
        let bounds_ok = row_count > 0;
        prop_assert_eq!(
            validate_archive_batch_bounds(
                row_count,
                min_ts,
                &previous_id,
                max_ts,
                &next_id,
                cutoff,
            ).is_ok(),
            bounds_ok
        );
        prop_assert!(validate_archive_batch_bounds(
            row_count.max(1),
            max_ts,
            &previous_id,
            min_ts,
            &next_id,
            cutoff,
        )
        .is_err());
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave4_audit_archive_purge_conservation(
        row_count in 0u64..10_000,
        purged_rows in 0u64..10_000,
        deleted_rows in 0u64..10_000,
    ) {
        announce("pbt_wave4_audit_archive_purge_conservation");
        let total = purged_rows.saturating_add(deleted_rows);
        let result = validate_archive_purge_conservation(purged_rows, deleted_rows, row_count);
        if purged_rows.checked_add(deleted_rows).is_some() && total <= row_count {
            prop_assert_eq!(result, Ok(total));
        } else {
            prop_assert!(result.is_err());
        }
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_wave4_audit_archive_jsonl_and_manifest_determinism(
        raw_chars in prop::collection::vec(any::<char>(), 0..24),
        row_tail in 0u64..4096,
        row_count in 1u64..10_000,
    ) {
        announce("pbt_wave4_audit_archive_jsonl_and_manifest_determinism");
        let dynamic_text: String = raw_chars.into_iter().collect();
        let audit_id = uuid_text(row_tail);
        let tenant_id = uuid_text(row_tail + 1);
        let correlation_id = uuid_text(row_tail + 2);
        let occurred_at = parse_timestamp("2025-01-01T00:00:00Z");
        let cutoff = parse_timestamp("2025-06-01T00:00:00Z");
        let record = AuditArchiveRecord {
            id: &audit_id,
            tenant_id: &tenant_id,
            occurred_at,
            actor_principal_id: None,
            delegated_by_principal_id: Some(&dynamic_text),
            action: &dynamic_text,
            resource_kind: "resource",
            resource_id: Some(&audit_id),
            decision: "allow",
            reason_code: &dynamic_text,
            correlation_id: &correlation_id,
            event_id: None,
        };
        let first_line = format_archive_jsonl_line(&record);
        let second_line = format_archive_jsonl_line(&record);
        prop_assert_eq!(&first_line, &second_line);
        let starts_with_id = first_line.starts_with("{\"id\":\"");
        let ends_with_object = first_line.ends_with('}');
        prop_assert!(starts_with_id);
        prop_assert!(ends_with_object);
        prop_assert!(!first_line.contains('\n'));
        prop_assert!(!first_line.contains('\r'));
        let id_pos = first_line.find("\"id\":");
        let tenant_pos = first_line.find("\"tenant_id\":");
        let occurred_pos = first_line.find("\"occurred_at\":");
        let action_pos = first_line.find("\"action\":");
        let event_pos = first_line.find("\"event_id\":");
        prop_assert!(id_pos < tenant_pos && tenant_pos < occurred_pos && occurred_pos < action_pos && action_pos < event_pos);

        let sha = "a".repeat(64);
        let uri = archive_jsonl_file_name(&tenant_id, &audit_id);
        prop_assert_eq!(&uri, &format!("{tenant_id}-{audit_id}.jsonl"));
        let manifest_name = archive_manifest_file_name(&tenant_id, &audit_id);
        prop_assert_eq!(
            &manifest_name,
            &format!("{tenant_id}-{audit_id}.manifest.json")
        );
        let manifest = AuditArchiveManifest {
            batch_id: &audit_id,
            tenant_id: &tenant_id,
            cutoff_occurred_at: cutoff,
            row_count,
            min_occurred_at: occurred_at,
            min_audit_id: &audit_id,
            max_occurred_at: occurred_at,
            max_audit_id: &audit_id,
            sha256_hex: &sha,
            archive_uri: &uri,
        };
        let first_manifest = format_archive_manifest_json(&manifest);
        let second_manifest = format_archive_manifest_json(&manifest);
        prop_assert_eq!(&first_manifest, &second_manifest);
        let manifest_starts = first_manifest.starts_with("{\"manifest_version\":1,\"batch_id\":");
        let expected_row_count = format!("\"row_count\":{row_count}");
        prop_assert!(manifest_starts);
        prop_assert!(first_manifest.contains(&expected_row_count));
        prop_assert!(!first_manifest.contains('\n'));
        prop_assert_eq!(validate_archive_batch_limit(1), Ok(()));
        prop_assert_eq!(validate_archive_batch_limit(5000), Ok(()));
        prop_assert!(validate_archive_batch_limit(0).is_err());
        prop_assert!(validate_archive_batch_limit(5001).is_err());
        prop_assert!(validate_archive_sha256_hex(&sha).is_ok());
        prop_assert!(validate_archive_sha256_hex(&"A".repeat(64)).is_err());
        prop_assert!(validate_archive_uri(&uri).is_ok());
        prop_assert!(validate_archive_uri("").is_err());
    }
}
