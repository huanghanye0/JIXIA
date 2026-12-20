use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

fn openapi_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contracts/openapi/v1/core-api.yaml")
}

fn load_openapi() -> Value {
    let path = openapi_path();
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("failed to read {}: {error}", path.display()),
    };
    match serde_yaml::from_str::<Value>(&text) {
        Ok(value) => value,
        Err(error) => panic!("failed to parse OpenAPI YAML: {error}"),
    }
}

const HTTP_METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

#[test]
fn openapi_security_boundaries_are_exact() {
    let document = load_openapi();
    assert_eq!(
        document.get("openapi").and_then(Value::as_str),
        Some("3.1.0")
    );
    let schemes = document
        .pointer("/components/securitySchemes")
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("missing securitySchemes"));
    assert!(schemes.contains_key("bearerAuth"));
    assert!(schemes.contains_key("systemBearerAuth"));

    let paths = document
        .get("paths")
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("missing paths"));
    let mut whitelist_found: BTreeSet<(String, String)> = BTreeSet::new();
    let mut operation_ids: BTreeSet<String> = BTreeSet::new();
    let mut operation_count = 0usize;
    for (path, item) in paths {
        let item_map = match item.as_object() {
            Some(map) => map,
            None => panic!("path item {path} is not an object"),
        };
        for method in HTTP_METHODS {
            let operation = match item_map.get(method) {
                Some(operation) => operation,
                None => continue,
            };
            operation_count += 1;
            let operation_id = match operation.get("operationId").and_then(Value::as_str) {
                Some(id) => id.to_owned(),
                None => panic!("operation {method} {path} missing operationId"),
            };
            assert!(
                operation_ids.insert(operation_id.clone()),
                "duplicate operationId {operation_id}"
            );
            let security = match operation.get("security") {
                Some(security) => match security.as_array() {
                    Some(array) => array,
                    None => panic!("security of {operation_id} is not an array"),
                },
                None => panic!("operation {operation_id} omits security"),
            };
            if security.is_empty() {
                whitelist_found.insert((path.clone(), method.to_owned()));
            } else {
                let valid = security.iter().all(|requirement| {
                    requirement.as_object().is_some_and(|map| {
                        !map.is_empty()
                            && map
                                .keys()
                                .all(|key| key == "bearerAuth" || key == "systemBearerAuth")
                    })
                });
                assert!(
                    valid,
                    "operation {operation_id} has invalid security requirement"
                );
            }
        }
    }
    let expected: BTreeSet<(String, String)> = [
        ("/healthz".to_owned(), "get".to_owned()),
        ("/readyz".to_owned(), "get".to_owned()),
        ("/api/v1/auth/login".to_owned(), "post".to_owned()),
        ("/api/v1/auth/register".to_owned(), "post".to_owned()),
    ]
    .into_iter()
    .collect();
    assert_eq!(
        whitelist_found, expected,
        "unauthenticated whitelist drifted"
    );
    assert_eq!(
        operation_count, 62,
        "expected exact Phase 1 endpoint coverage"
    );
    println!(
        "OPENAPI_SECURITY_OK operations={} whitelist={}",
        operation_count,
        whitelist_found.len()
    );
}

#[test]
fn openapi_mutating_operations_declare_idempotency_key() {
    let document = load_openapi();
    let paths = document
        .get("paths")
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("missing paths"));
    let mutating_methods = ["post", "put", "patch", "delete"];
    let mut mutating_count = 0usize;
    for (path, item) in paths {
        let item_map = match item.as_object() {
            Some(map) => map,
            None => panic!("path item {path} is not an object"),
        };
        let path_parameters = item_map
            .get("parameters")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for method in mutating_methods {
            let operation = match item_map.get(method) {
                Some(operation) => operation,
                None => continue,
            };
            mutating_count += 1;
            let operation_parameters = operation
                .get("parameters")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let declares_idempotency = operation_parameters
                .iter()
                .chain(path_parameters.iter())
                .any(|parameter| {
                    parameter.get("$ref").and_then(Value::as_str)
                        == Some("#/components/parameters/IdempotencyKey")
                });
            assert!(
                declares_idempotency,
                "mutating operation {method} {path} must reference #/components/parameters/IdempotencyKey"
            );
        }
    }
    assert_eq!(
        mutating_count, 36,
        "expected exactly 36 mutating operations"
    );
    println!(
        "OPENAPI_IDEMPOTENCY_OK mutating_operations={} idempotency_key_refs={}",
        mutating_count, mutating_count
    );
}

fn check_object_schemas(value: &Value, path: &str, violations: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if map.get("type").and_then(Value::as_str) == Some("object") {
                let additional = map.get("additionalProperties");
                if additional != Some(&Value::Bool(false)) {
                    violations.push(format!(
                        "{path} object schema without additionalProperties:false"
                    ));
                }
            }
            for (key, child) in map {
                check_object_schemas(child, &format!("{path}/{key}"), violations);
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                check_object_schemas(item, &format!("{path}/{index}"), violations);
            }
        }
        _ => {}
    }
}

#[test]
fn openapi_objects_strict_and_error_codes_frozen() {
    let document = load_openapi();
    let mut violations = Vec::new();
    check_object_schemas(&document, "#", &mut violations);
    assert!(
        violations.is_empty(),
        "OpenAPI schema strictness violations:\n{}",
        violations.join("\n")
    );

    let error_codes: BTreeSet<String> = document
        .pointer("/components/schemas/ErrorCode/enum")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("missing ErrorCode enum"))
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let expected: BTreeSet<String> = [
        "UNAUTHENTICATED",
        "FORBIDDEN",
        "NOT_FOUND",
        "VALIDATION_FAILED",
        "CONFLICT",
        "IDEMPOTENCY_KEY_CONFLICT",
        "INVALID_STATE_TRANSITION",
        "RATE_LIMITED",
        "PRECONDITION_FAILED",
        "INTERNAL_ERROR",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    assert_eq!(error_codes, expected, "ErrorCode enumeration drifted");

    let idempotency = document
        .pointer("/components/parameters/IdempotencyKey/schema")
        .unwrap_or_else(|| panic!("missing IdempotencyKey parameter"));
    assert_eq!(
        idempotency.get("minLength").and_then(Value::as_u64),
        Some(1)
    );
    assert_eq!(
        idempotency.get("maxLength").and_then(Value::as_u64),
        Some(128)
    );
    assert!(idempotency.get("pattern").and_then(Value::as_str).is_some());

    let limit = document
        .pointer("/components/parameters/Limit/schema")
        .unwrap_or_else(|| panic!("missing Limit parameter"));
    assert_eq!(limit.get("minimum").and_then(Value::as_u64), Some(1));
    assert_eq!(limit.get("maximum").and_then(Value::as_u64), Some(100));
    assert_eq!(limit.get("default").and_then(Value::as_u64), Some(20));

    assert!(
        document
            .pointer("/components/parameters/Cursor/schema")
            .is_some(),
        "missing Cursor parameter"
    );
}

fn check_refs(value: &Value, base_dir: &std::path::Path, missing: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let Some(reference) = map.get("$ref").and_then(Value::as_str) {
                if let Some(relative) = reference.strip_prefix("../../schemas/v1/") {
                    let target = base_dir.join("../../schemas/v1").join(relative);
                    if !target.is_file() {
                        missing.push(format!("unresolved external ref {reference}"));
                    }
                }
            }
            for child in map.values() {
                check_refs(child, base_dir, missing);
            }
        }
        Value::Array(items) => {
            for item in items {
                check_refs(item, base_dir, missing);
            }
        }
        _ => {}
    }
}

#[test]
fn openapi_external_references_resolve_and_paths_cover_phase_one() {
    let document = load_openapi();
    let base_dir = match openapi_path().parent() {
        Some(dir) => dir.to_path_buf(),
        None => panic!("OpenAPI path has no parent"),
    };
    let mut missing = Vec::new();
    check_refs(&document, &base_dir, &mut missing);
    assert!(
        missing.is_empty(),
        "OpenAPI external refs missing:\n{}",
        missing.join("\n")
    );
    let paths = document
        .get("paths")
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("missing paths"));
    for required in [
        "/healthz",
        "/readyz",
        "/api/v1/auth/login",
        "/api/v1/auth/register",
        "/api/v1/system/tenants",
        "/api/v1/system/tenants/{tenant_id}/bootstrap-admin",
        "/api/v1/tenant",
        "/api/v1/organizations",
        "/api/v1/principals",
        "/api/v1/principals/{principal_id}/credentials",
        "/api/v1/organizations/{organization_id}/memberships",
        "/api/v1/spaces",
        "/api/v1/spaces/{space_id}/transitions",
        "/api/v1/spaces/{space_id}/policies",
        "/api/v1/spaces/{space_id}/configuration",
        "/api/v1/spaces/{space_id}/memberships",
        "/api/v1/roles",
        "/api/v1/permissions",
        "/api/v1/roles/{role_id}/permissions",
        "/api/v1/role-assignments",
        "/api/v1/delegation-grants",
        "/api/v1/delegation-grants/{grant_id}/revoke",
        "/api/v1/authz/check",
        "/api/v1/resources",
        "/api/v1/resources/resolve",
        "/api/v1/audit-logs",
    ] {
        assert!(
            paths.contains_key(required),
            "missing required path {required}"
        );
    }
}

fn operation_success_schema_ref(document: &Value, path: &str, status: &str) -> String {
    let reference = document
        .get("paths")
        .and_then(|paths| paths.get(path))
        .and_then(|item| item.get("post"))
        .and_then(|operation| operation.get("responses"))
        .and_then(|responses| responses.get(status))
        .and_then(|response| response.get("content"))
        .and_then(|content| content.get("application/json"))
        .and_then(|media| media.get("schema"))
        .and_then(|schema| schema.get("$ref"))
        .and_then(Value::as_str);
    match reference {
        Some(reference) => reference.to_owned(),
        None => panic!("operation {path} {status} lacks success schema ref"),
    }
}

fn assert_nullable_ref(schema: &Value, expected_ref: &str, location: &str) {
    let branches = match schema.get("anyOf").and_then(Value::as_array) {
        Some(branches) => branches,
        None => panic!("{location} must declare anyOf"),
    };
    let has_ref = branches
        .iter()
        .any(|branch| branch.get("$ref").and_then(Value::as_str) == Some(expected_ref));
    let has_null = branches
        .iter()
        .any(|branch| branch.get("type").and_then(Value::as_str) == Some("null"));
    assert!(has_ref, "{location} must allow {expected_ref}");
    assert!(has_null, "{location} must allow null");
    assert_eq!(
        branches.len(),
        2,
        "{location} must contain exactly the ref and null branches"
    );
    assert!(
        schema.get("$ref").is_none(),
        "{location} must not be a bare non-nullable ref"
    );
}

#[test]
fn auth_session_and_system_provisioning_response_contracts_are_explicit() {
    let document = load_openapi();
    assert_eq!(
        operation_success_schema_ref(&document, "/api/v1/auth/login", "200"),
        "#/components/schemas/AuthSessionResponse"
    );
    assert_eq!(
        operation_success_schema_ref(&document, "/api/v1/auth/register", "201"),
        "#/components/schemas/AuthSessionResponse"
    );
    assert_eq!(
        operation_success_schema_ref(&document, "/api/v1/system/tenants", "201"),
        "#/components/schemas/SystemTenantCreateResponse"
    );

    let schemas = document
        .pointer("/components/schemas")
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("missing components.schemas"));

    let auth = schemas
        .get("AuthSessionResponse")
        .unwrap_or_else(|| panic!("missing AuthSessionResponse component"));
    assert_eq!(
        auth.get("type").and_then(Value::as_str),
        Some("object"),
        "AuthSessionResponse must be an object"
    );
    assert_eq!(
        auth.get("additionalProperties"),
        Some(&Value::Bool(false)),
        "AuthSessionResponse must set additionalProperties:false"
    );
    let auth_required: BTreeSet<&str> = auth
        .get("required")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("AuthSessionResponse missing required list"))
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let expected_required: BTreeSet<&str> =
        ["access_token", "token_type", "expires_at", "principal"]
            .into_iter()
            .collect();
    assert_eq!(
        auth_required, expected_required,
        "AuthSessionResponse required fields drifted"
    );
    let auth_props = auth
        .get("properties")
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("AuthSessionResponse missing properties"));
    assert_eq!(
        auth_props
            .get("access_token")
            .and_then(|prop| prop.get("minLength"))
            .and_then(Value::as_u64),
        Some(1),
        "AuthSessionResponse.access_token must be non-empty"
    );
    assert_eq!(
        auth_props
            .get("token_type")
            .and_then(|prop| prop.get("const"))
            .and_then(Value::as_str),
        Some("Bearer"),
        "AuthSessionResponse.token_type must be const Bearer"
    );
    assert_eq!(
        auth_props
            .get("expires_at")
            .and_then(|prop| prop.get("$ref"))
            .and_then(Value::as_str),
        Some("#/components/schemas/UtcTimestamp"),
        "AuthSessionResponse.expires_at must reference UtcTimestamp"
    );
    assert_eq!(
        auth_props
            .get("principal")
            .and_then(|prop| prop.get("$ref"))
            .and_then(Value::as_str),
        Some("#/components/schemas/Principal"),
        "AuthSessionResponse.principal must reference Principal"
    );
    assert_eq!(
        auth_props
            .get("personal_organization")
            .and_then(|prop| prop.get("$ref"))
            .and_then(Value::as_str),
        Some("#/components/schemas/Organization"),
        "AuthSessionResponse.personal_organization must reference Organization"
    );

    let system_response = schemas
        .get("SystemTenantCreateResponse")
        .unwrap_or_else(|| panic!("missing SystemTenantCreateResponse component"));
    assert_eq!(
        system_response.get("additionalProperties"),
        Some(&Value::Bool(false)),
        "SystemTenantCreateResponse must set additionalProperties:false"
    );
    let system_required: BTreeSet<&str> = system_response
        .get("required")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("SystemTenantCreateResponse missing required list"))
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let expected_system_required: BTreeSet<&str> =
        ["tenant", "personal_organization"].into_iter().collect();
    assert_eq!(
        system_required, expected_system_required,
        "SystemTenantCreateResponse required fields drifted"
    );
    let system_props = system_response
        .get("properties")
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("SystemTenantCreateResponse missing properties"));
    assert_nullable_ref(
        system_props
            .get("personal_organization")
            .unwrap_or_else(|| panic!("missing personal_organization property")),
        "#/components/schemas/Organization",
        "SystemTenantCreateResponse.personal_organization",
    );
    assert_nullable_ref(
        system_props
            .get("initial_admin_principal")
            .unwrap_or_else(|| panic!("missing initial_admin_principal property")),
        "#/components/schemas/Principal",
        "SystemTenantCreateResponse.initial_admin_principal",
    );
}
