use jixia_contracts::{TenantId, UuidString};
use jixia_domain_identity::{
    is_valid_idempotency_key, is_valid_route_template, IdempotencyKey, IdempotencyScope,
    RequestDigest,
};
use jixia_kernel::tenant_config_value;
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
            "PBT property={property} seed={PBT_SEED} cases={PBT_CASES} iterations={PBT_CASES}"
        );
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

fn is_lower_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}

fn is_valid_key_bytes(raw: &str) -> bool {
    !raw.is_empty() && raw.len() <= 128 && raw.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
}

fn valid_idempotency_key_strategy() -> impl Strategy<Value = String> {
    prop::collection::vec(0x21_u8..=0x7e_u8, 1..=128)
        .prop_map(|bytes| bytes.into_iter().map(char::from).collect())
}

fn boundary_idempotency_key_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        Just("!".to_owned()),
        Just("a b".to_owned()),
        Just("\u{7f}".to_owned()),
        Just("\u{00e9}".to_owned()),
        Just("x".repeat(127)),
        Just("x".repeat(128)),
        Just("x".repeat(129)),
        Just("A".repeat(128)),
    ]
}

fn arbitrary_idempotency_key_strategy() -> impl Strategy<Value = String> {
    prop::collection::vec(any::<char>(), 0..=130)
        .prop_map(|characters| characters.into_iter().collect())
}

fn idempotency_key_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        5 => valid_idempotency_key_strategy(),
        2 => boundary_idempotency_key_strategy(),
        2 => arbitrary_idempotency_key_strategy(),
    ]
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_tenant_tx_config_string_roundtrip(bytes in proptest::array::uniform16(any::<u8>())) {
        announce("pbt_tenant_tx_config_string_roundtrip");
        let uuid_text = uuid_v7_text(bytes);
        let raw = format!("tnt_{uuid_text}");
        let tenant_id = match TenantId::parse(&raw) {
            Ok(value) => value,
            Err(error) => return Err(TestCaseError::fail(format!("valid tenant rejected: {error}"))),
        };
        let config_value = tenant_config_value(tenant_id);
        prop_assert_eq!(&config_value, &uuid_text);
        prop_assert_eq!(config_value.len(), 36);
        let bytes = config_value.as_bytes();
        prop_assert_eq!(bytes[14], b'7');
        prop_assert!(matches!(bytes[19], b'8' | b'9' | b'a' | b'b'));
        for (index, byte) in bytes.iter().enumerate() {
            if matches!(index, 8 | 13 | 18 | 23) {
                prop_assert_eq!(*byte, b'-');
            } else {
                prop_assert!(is_lower_hex(*byte));
            }
        }
        let roundtrip = match TenantId::parse(&format!("tnt_{config_value}")) {
            Ok(value) => value,
            Err(error) => return Err(TestCaseError::fail(format!("roundtrip failed: {error}"))),
        };
        prop_assert_eq!(roundtrip, tenant_id);
        let external = tenant_id.to_external();
        prop_assert_eq!(external.clone(), format!("tnt_{config_value}"));
        prop_assert_eq!(external.strip_prefix("tnt_"), Some(config_value.as_str()));
        prop_assert!(UuidString::parse(&config_value).is_ok());
        prop_assert!(TenantId::parse(&config_value).is_err());
    }
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_idempotency_key_and_scope_invariants(
        raw in idempotency_key_strategy(),
        bytes in proptest::array::uniform16(any::<u8>()),
        digest_bytes in proptest::array::uniform32(any::<u8>()),
    ) {
        announce("pbt_idempotency_key_and_scope_invariants");
        let expected_valid = is_valid_key_bytes(&raw);
        let parsed = IdempotencyKey::parse(&raw);
        prop_assert_eq!(parsed.is_ok(), expected_valid);
        prop_assert_eq!(is_valid_idempotency_key(&raw), expected_valid);
        if let Ok(key) = &parsed {
            prop_assert_eq!(key.as_str(), raw.as_str());
            prop_assert_eq!(key.as_str().len(), raw.len());
        }

        let boundary_cases = vec![
            String::new(),
            "!".to_owned(),
            "a b".to_owned(),
            "\u{7f}".to_owned(),
            "\u{00e9}".to_owned(),
            "x".repeat(127),
            "x".repeat(128),
            "x".repeat(129),
        ];
        for candidate in &boundary_cases {
            let expected = is_valid_key_bytes(candidate);
            prop_assert_eq!(IdempotencyKey::parse(candidate).is_ok(), expected);
        }

        let uuid_text = uuid_v7_text(bytes);
        let tenant_id = match TenantId::parse(&format!("tnt_{uuid_text}")) {
            Ok(value) => value,
            Err(error) => return Err(TestCaseError::fail(format!("valid tenant rejected: {error}"))),
        };
        let tenant_scope = IdempotencyScope::Tenant(tenant_id);
        let storage_key = tenant_scope.storage_key();
        prop_assert_eq!(storage_key.clone(), format!("tnt_{uuid_text}"));
        prop_assert_eq!(storage_key.clone(), tenant_id.to_external());
        prop_assert_eq!(
            IdempotencyScope::from_storage_key(&storage_key).ok(),
            Some(tenant_scope.clone())
        );
        prop_assert!(tenant_scope.is_consistent_with(Some(tenant_id)));
        prop_assert!(!tenant_scope.is_consistent_with(None));
        prop_assert_eq!(tenant_scope.tenant_id(), Some(tenant_id));

        prop_assert_eq!(IdempotencyScope::System.storage_key(), "system".to_owned());
        prop_assert_eq!(IdempotencyScope::Preauth.storage_key(), "preauth".to_owned());
        prop_assert_eq!(
            IdempotencyScope::from_storage_key("system").ok(),
            Some(IdempotencyScope::System)
        );
        prop_assert_eq!(
            IdempotencyScope::from_storage_key("preauth").ok(),
            Some(IdempotencyScope::Preauth)
        );
        prop_assert!(IdempotencyScope::System.is_consistent_with(None));
        prop_assert!(!IdempotencyScope::System.is_consistent_with(Some(tenant_id)));
        prop_assert!(!IdempotencyScope::Preauth.is_consistent_with(Some(tenant_id)));
        prop_assert!(IdempotencyScope::from_storage_key("tnt_invalid").is_err());
        prop_assert!(IdempotencyScope::from_storage_key("other").is_err());

        prop_assert!(is_valid_route_template("x"));
        prop_assert!(!is_valid_route_template(""));
        prop_assert!(is_valid_route_template(&"r".repeat(200)));
        prop_assert!(!is_valid_route_template(&"r".repeat(201)));

        let digest = RequestDigest::from_bytes(digest_bytes);
        prop_assert_eq!(digest.as_bytes(), &digest_bytes);
        prop_assert_eq!(RequestDigest::from_slice(&digest_bytes).ok(), Some(digest));
        prop_assert!(RequestDigest::from_slice(&digest_bytes[..31]).is_err());
    }
}
