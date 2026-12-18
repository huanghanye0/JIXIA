use jixia_contracts::{PrincipalId, PrincipalKind, TenantId, UuidString};
use jixia_domain_identity::SessionToken;
use jixia_domain_identity::{
    is_valid_idempotency_key, is_valid_route_template, IdempotencyKey, IdempotencyMethod,
    IdempotencyScope, RequestDigest,
};
use jixia_domain_space::{
    next_configuration_version, validate_capability_id, validate_policy_target, SpaceError,
};
use jixia_kernel::auth::{
    password::PasswordHasherService,
    token::{token_digest, token_from_entropy},
};
use jixia_kernel::idempotency::{canonical_request_digest, request_digest};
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

fn method_from_index(index: usize) -> IdempotencyMethod {
    match index {
        0 => IdempotencyMethod::Post,
        1 => IdempotencyMethod::Put,
        2 => IdempotencyMethod::Patch,
        _ => IdempotencyMethod::Delete,
    }
}

fn principal_kind_from_index(index: usize) -> PrincipalKind {
    match index {
        0 => PrincipalKind::Human,
        1 => PrincipalKind::Agent,
        _ => PrincipalKind::Service,
    }
}

fn capability_from_segments(segments: &[String]) -> String {
    segments.join(".")
}

fn expected_capability_grammar(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > 128 {
        return false;
    }
    let segments: Vec<&str> = raw.split('.').collect();
    segments.len() == 3
        && segments.iter().all(|segment| {
            let mut bytes = segment.bytes();
            matches!(bytes.next(), Some(first) if first.is_ascii_lowercase())
                && bytes
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        })
}

proptest! {
    #![proptest_config(pbt_config())]
    #[test]
    fn pbt_canonical_idempotency_digest_collision_and_method_isolation(
        method_index in 0usize..4,
        route_index in 0usize..4,
        param_value in "[a-z0-9-]{0,40}",
        other_param_value in "[a-z0-9-]{0,40}",
        identity in proptest::option::of("[a-z0-9-]{0,24}"),
        body in prop::collection::vec(any::<u8>(), 0..128),
        other_body in prop::collection::vec(any::<u8>(), 0..128),
    ) {
        announce("pbt_canonical_idempotency_digest_collision_and_method_isolation");
        let routes = [
            "/api/v1/tenant",
            "/api/v1/organizations/{organization_id}",
            "/api/v1/principals/{principal_id}/credentials/{credential_id}/revoke",
            "/api/v1/spaces/{space_id}/configuration",
        ];
        let method = method_from_index(method_index);
        let route = routes[route_index];
        let other_route = routes[(route_index + 1) % routes.len()];
        let params = [("target_id", param_value.as_str())];
        let other_params = [("target_id", other_param_value.as_str())];
        let renamed_params = [("other_id", param_value.as_str())];
        let digest = canonical_request_digest(method, route, &params, identity.as_deref(), &body);
        prop_assert_eq!(
            digest,
            canonical_request_digest(method, route, &params, identity.as_deref(), &body)
        );
        for candidate_index in 0usize..4 {
            let other_method = method_from_index(candidate_index);
            if other_method != method {
                prop_assert_ne!(
                    digest,
                    canonical_request_digest(other_method, route, &params, identity.as_deref(), &body)
                );
            }
        }
        prop_assert_ne!(
            digest,
            canonical_request_digest(method, other_route, &params, identity.as_deref(), &body)
        );
        prop_assert_ne!(
            digest,
            canonical_request_digest(method, route, &renamed_params, identity.as_deref(), &body)
        );
        if other_param_value != param_value {
            prop_assert_ne!(
                digest,
                canonical_request_digest(method, route, &other_params, identity.as_deref(), &body)
            );
        }
        if other_body != body {
            prop_assert_ne!(
                digest,
                canonical_request_digest(method, route, &params, identity.as_deref(), &other_body)
            );
        }
        if let Some(other_identity) = identity.as_deref().map(|value| format!("{value}x")) {
            prop_assert_ne!(
                digest,
                canonical_request_digest(method, route, &params, Some(&other_identity), &body)
            );
        }
        prop_assert_ne!(
            canonical_request_digest(method, route, &[], None, &body),
            canonical_request_digest(method, route, &[], Some(""), &body)
        );
        prop_assert_ne!(
            canonical_request_digest(method, route, &[("a", "bc")], None, &body),
            canonical_request_digest(method, route, &[("ab", "c")], None, &body)
        );
        prop_assert_ne!(
            canonical_request_digest(method, route, &[("a", "x"), ("b", "y")], None, &body),
            canonical_request_digest(method, route, &[("a", "y"), ("b", "x")], None, &body)
        );
    }

    #[test]
    fn pbt_space_policy_target_consistency_and_capability_grammar(
        id_present in any::<bool>(),
        id_kind_index in 0usize..3,
        id_bytes in proptest::array::uniform16(any::<u8>()),
        kind_present in any::<bool>(),
        kind_index in 0usize..3,
        segments in prop::collection::vec(
            prop_oneof![
                "[a-z][a-z0-9_]{0,6}",
                "[A-Za-z0-9_]{0,6}",
                "!{0,3}",
                Just(String::new()),
            ],
            0..5,
        ),
    ) {
        announce("pbt_space_policy_target_consistency_and_capability_grammar");
        let id_kind = principal_kind_from_index(id_kind_index);
        let principal_id = if id_present {
            let raw = format!("{}{}", id_kind.prefix(), uuid_v7_text(id_bytes));
            Some(match PrincipalId::parse(&raw) {
                Ok(id) => id,
                Err(_) => return Err(TestCaseError::fail("generated principal id rejected")),
            })
        } else {
            None
        };
        let principal_kind = if kind_present { Some(principal_kind_from_index(kind_index)) } else { None };
        let mismatched = matches!((principal_id, principal_kind), (Some(id), Some(kind)) if id.kind() != kind);
        let target_result = validate_policy_target(principal_id, principal_kind);
        if mismatched {
            match target_result {
                Err(error) => prop_assert_eq!(error.code(), "VALIDATION_FAILED"),
                Ok(()) => return Err(TestCaseError::fail("mismatched principal target accepted")),
            }
        } else {
            prop_assert_eq!(target_result, Ok(()));
        }
        prop_assert!(matches!(validate_policy_target(None, Some(PrincipalKind::Agent)), Ok(())));
        let fixed_human = match PrincipalId::parse(&format!("usr_{}", uuid_v7_text(id_bytes))) {
            Ok(id) => id,
            Err(_) => return Err(TestCaseError::fail("usr id")),
        };
        let mismatch = validate_policy_target(Some(fixed_human), Some(PrincipalKind::Agent)).is_err();
        prop_assert!(mismatch);
        let capability = capability_from_segments(&segments);
        let expected = expected_capability_grammar(&capability);
        let result = validate_capability_id(&capability);
        prop_assert_eq!(result.is_ok(), expected);
        match result {
            Ok(parsed) => prop_assert_eq!(parsed.as_str(), capability.as_str()),
            Err(error) => prop_assert_eq!(error.code(), "VALIDATION_FAILED"),
        }
    }

    #[test]
    fn pbt_space_configuration_optimistic_version_monotonicity(
        current in 0u32..=(i32::MAX as u32 + 5),
        expected in 0u32..=(i32::MAX as u32 + 5),
    ) {
        announce("pbt_space_configuration_optimistic_version_monotonicity");
        let result = next_configuration_version(current, expected);
        if expected == current && current < i32::MAX as u32 {
            prop_assert_eq!(result, Ok(current + 1));
        } else {
            match result {
                Err(error) => {
                    let precondition = matches!(error, SpaceError::PreconditionFailed { .. });
                    prop_assert!(precondition);
                    prop_assert_eq!(error.code(), "PRECONDITION_FAILED");
                }
                Ok(_) => return Err(TestCaseError::fail("invalid version pair accepted")),
            }
        }
        let overflow = next_configuration_version(i32::MAX as u32, i32::MAX as u32);
        let overflow_precondition = matches!(overflow, Err(SpaceError::PreconditionFailed { .. }));
        prop_assert!(overflow_precondition);
        prop_assert_eq!(next_configuration_version(1, 1), Ok(2));
        prop_assert!(next_configuration_version(2, 1).is_err());
    }
}
