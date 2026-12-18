use jixia_contracts::{TenantId, UuidString};
use jixia_domain_identity::SessionToken;
use jixia_domain_identity::{
    is_valid_idempotency_key, is_valid_route_template, IdempotencyKey, IdempotencyScope,
    RequestDigest,
};
use jixia_kernel::auth::{
    password::PasswordHasherService,
    token::{token_digest, token_from_entropy},
};
use jixia_kernel::idempotency::request_digest;
use jixia_kernel::tenant_config_value;
use secrecy::SecretString;
use std::sync::OnceLock;

fn cheap_passwords() -> &'static PasswordHasherService {
    static PASSWORDS: OnceLock<PasswordHasherService> = OnceLock::new();
    PASSWORDS.get_or_init(|| {
        PasswordHasherService::with_params(
            argon2::Params::new(8, 1, 1, None).expect("test parameters"),
        )
        .expect("test hasher")
    })
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_session_token_roundtrip_and_tamper_rejection(bytes in proptest::array::uniform16(any::<u8>()), entropy in proptest::array::uniform32(any::<u8>()), index in 0_usize..80) {
        announce("pbt_session_token_roundtrip_and_tamper_rejection");
        let tenant = TenantId::parse(&format!("tnt_{}", uuid_v7_text(bytes))).expect("tenant");
        let token = token_from_entropy(tenant, &entropy).expect("token");
        prop_assert_eq!(SessionToken::parse(token.as_str()).ok(), Some(token.clone()));
        prop_assert_eq!(token.tenant_id(), tenant);
        let pepper = SecretString::from("test-pepper-with-at-least-32-bytes");
        let digest = token_digest(&pepper, token.as_str()).expect("digest");
        let mut tampered = token.as_str().as_bytes().to_vec();
        tampered[index] = if tampered[index] == b'A' { b'B' } else { b'A' };
        let tampered = String::from_utf8(tampered).expect("ascii");
        prop_assert_ne!(token_digest(&pepper, &tampered).expect("digest"), digest);
        prop_assert!(SessionToken::parse(&format!("{}!", token.as_str())).is_err(), "overlong token accepted");
        prop_assert!(SessionToken::parse(&token.as_str()[1..]).is_err());
        prop_assert!(!format!("{token:?}").contains(token.as_str()), "token Debug leaked");
    }

    #[test]
    fn pbt_password_hash_verify_invariants(password in prop::collection::vec(any::<char>(), 1..40).prop_map(|chars| chars.into_iter().collect::<String>())) {
        announce("pbt_password_hash_verify_invariants");
        let service = cheap_passwords();
        let input = SecretString::from(password.clone());
        let first = service.hash(&input).expect("hash");
        let second = service.hash(&input).expect("hash");
        prop_assert_ne!(&first, &second);
        prop_assert!(service.verify_or_dummy(&input, Some(&first)));
        prop_assert!(!service.verify_or_dummy(&SecretString::from(format!("{password}!")), Some(&first)), "perturbed password accepted");
        prop_assert!(!service.verify_or_dummy(&input, None));
        prop_assert!(!service.verify_or_dummy(&input, Some("invalid-phc")));
        prop_assert!(first.starts_with("$argon2id$v=19$"));
    }

    #[test]
    fn pbt_idempotency_key_grammar_and_digest_collision(key in valid_idempotency_key_strategy(), body in prop::collection::vec(any::<u8>(), 0..512)) {
        announce("pbt_idempotency_key_grammar_and_digest_collision");
        prop_assert!(IdempotencyKey::parse(&key).is_ok());
        for invalid in ["".to_owned(), " ".to_owned(), "\n".to_owned(), "x".repeat(129)] {
            prop_assert!(IdempotencyKey::parse(&invalid).is_err());
        }
        let mut other = body.clone(); other.push(0);
        prop_assert_ne!(request_digest(&body), request_digest(&other));
        prop_assert_eq!(request_digest(&body), request_digest(&body));
    }

    #[test]
    fn pbt_wave0_request_unknown_field_rejection(key in "extra[a-z]{1,40}") {
        announce("pbt_wave0_request_unknown_field_rejection");
        let mut login = serde_json::json!({"tenant_slug":"demo","email":"user@example.com","password":"secret"});
        let mut register = login.clone(); register["display_name"] = serde_json::json!("User");
        let mut admin = serde_json::json!({"email":"user@example.com","password":"secret","display_name":"User"});
        let mut tenant = serde_json::json!({"slug":"demo","name":"Demo"});
        login[&key] = serde_json::json!(true); register[&key] = serde_json::json!(true); admin[&key] = serde_json::json!(true); tenant[&key] = serde_json::json!(true);
        prop_assert!(serde_json::from_value::<jixia_contracts::LoginRequest>(login).is_err());
        prop_assert!(serde_json::from_value::<jixia_contracts::RegisterRequest>(register).is_err());
        prop_assert!(serde_json::from_value::<jixia_contracts::InitialAdmin>(admin.clone()).is_err());
        prop_assert!(serde_json::from_value::<jixia_contracts::SystemBootstrapAdminRequest>(admin).is_err());
        prop_assert!(serde_json::from_value::<jixia_contracts::SystemTenantCreateRequest>(tenant).is_err());
    }
}

#[test]
fn production_argon2_parameters_and_dummy_verification() {
    let service = PasswordHasherService::new().expect("hasher");
    let input = SecretString::from("production-parameter-canary");
    let hash = service.hash(&input).expect("hash");
    assert!(hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
    assert!(service.verify_or_dummy(&input, Some(&hash)));
    assert!(!service.verify_or_dummy(&input, None));
}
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
