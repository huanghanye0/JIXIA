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
    assert!(
        operation_count >= 50,
        "expected full Phase 1 endpoint coverage"
    );
    println!(
        "OPENAPI_SECURITY_OK operations={} whitelist={}",
        operation_count,
        whitelist_found.len()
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
