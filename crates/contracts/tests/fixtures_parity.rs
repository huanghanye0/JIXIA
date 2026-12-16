mod common;

use common::{fixtures_root, load_cases, validate_rust};
use std::path::PathBuf;

fn schemas_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contracts/schemas/v1")
}
use jsonschema::Resource;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn load_schema_documents() -> (BTreeMap<String, Value>, BTreeMap<String, Value>) {
    let mut by_name = BTreeMap::new();
    let mut by_id = BTreeMap::new();
    let directory = schemas_root();
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) => panic!("failed to read {}: {error}", directory.display()),
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => panic!("failed to read schema dir entry: {error}"),
        };
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => panic!("failed to read {}: {error}", path.display()),
        };
        let value: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(error) => panic!("failed to parse {}: {error}", path.display()),
        };
        let stem = match path.file_name().and_then(|name| name.to_str()) {
            Some(name) => name.trim_end_matches(".schema.json").to_owned(),
            None => panic!("invalid schema filename"),
        };
        let id = match value.get("$id").and_then(Value::as_str) {
            Some(id) => id.to_owned(),
            None => panic!("schema {stem} has no $id"),
        };
        by_name.insert(stem, value.clone());
        by_id.insert(id, value);
    }
    (by_name, by_id)
}

fn build_validator(schema: &Value, all_schemas: &BTreeMap<String, Value>) -> jsonschema::Validator {
    let mut options = jsonschema::options().should_validate_formats(true);
    let resources = all_schemas
        .iter()
        .map(|(id, value)| (id.clone(), Resource::from_contents(value.clone())));
    options = options.with_resources(resources);
    match options.build(schema) {
        Ok(validator) => validator,
        Err(error) => panic!("failed to compile schema: {error}"),
    }
}

#[test]
fn boundary_corpus_rust_and_json_schema_agree() {
    let (by_name, by_id) = load_schema_documents();
    let cases = load_cases();
    assert!(
        cases.len() >= 500,
        "boundary corpus must contain at least 500 cases, found {}",
        cases.len()
    );
    let mut validators: BTreeMap<String, jsonschema::Validator> = BTreeMap::new();
    for case in &cases {
        if validators.contains_key(&case.schema) {
            continue;
        }
        let schema = match by_name.get(&case.schema) {
            Some(schema) => schema,
            None => panic!("missing schema document for {}", case.schema),
        };
        validators.insert(case.schema.clone(), build_validator(schema, &by_id));
    }
    let mut mismatches: Vec<String> = Vec::new();
    for case in &cases {
        let rust_accept = validate_rust(&case.schema, &case.value);
        let schema_accept = match validators.get(&case.schema) {
            Some(validator) => validator.is_valid(&case.value),
            None => panic!("missing validator for {}", case.schema),
        };
        let expected = case.expected == "accept";
        if rust_accept != expected || schema_accept != expected || rust_accept != schema_accept {
            mismatches.push(format!(
                "{} [{}] {}: expected={} rust={} json_schema={}",
                case.id, case.schema, case.description, expected, rust_accept, schema_accept
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "fixture parity mismatches ({}):\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
    println!(
        "FIXTURE_PARITY_OK cases={} schemas={}",
        cases.len(),
        validators.len()
    );
}

fn read_value(path: &Path) -> Value {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => panic!("failed to read {}: {error}", path.display()),
    };
    match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => panic!("failed to parse {}: {error}", path.display()),
    }
}

#[test]
fn valid_and_invalid_sample_directories_agree() {
    let (by_name, by_id) = load_schema_documents();
    let validators: BTreeMap<String, jsonschema::Validator> = by_name
        .iter()
        .map(|(name, schema)| (name.clone(), build_validator(schema, &by_id)))
        .collect();

    let valid_dir = fixtures_root().join("valid");
    let valid_entries = match fs::read_dir(&valid_dir) {
        Ok(entries) => entries,
        Err(error) => panic!("failed to read {}: {error}", valid_dir.display()),
    };
    let mut valid_count = 0usize;
    for entry in valid_entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => panic!("failed to read valid entry: {error}"),
        };
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let schema_name = match path.file_stem().and_then(|stem| stem.to_str()) {
            Some(stem) => stem.to_owned(),
            None => panic!("invalid valid-sample filename"),
        };
        let value = read_value(&path);
        assert!(
            validate_rust(&schema_name, &value),
            "rust rejected valid sample {}",
            path.display()
        );
        let validator = match validators.get(&schema_name) {
            Some(validator) => validator,
            None => panic!("missing validator for valid sample {schema_name}"),
        };
        assert!(
            validator.is_valid(&value),
            "json schema rejected valid sample {}",
            path.display()
        );
        valid_count += 1;
    }
    assert!(
        valid_count >= 20,
        "expected valid samples, found {valid_count}"
    );

    let invalid_dir = fixtures_root().join("invalid");
    let invalid_entries = match fs::read_dir(&invalid_dir) {
        Ok(entries) => entries,
        Err(error) => panic!("failed to read {}: {error}", invalid_dir.display()),
    };
    let mut invalid_count = 0usize;
    for entry in invalid_entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => panic!("failed to read invalid entry: {error}"),
        };
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let wrapper = read_value(&path);
        let schema_name = match wrapper.get("schema").and_then(Value::as_str) {
            Some(name) => name,
            None => panic!("invalid sample {} missing schema", path.display()),
        };
        let value = match wrapper.get("value") {
            Some(value) => value,
            None => panic!("invalid sample {} missing value", path.display()),
        };
        assert!(
            !validate_rust(schema_name, value),
            "rust accepted invalid sample {}",
            path.display()
        );
        let validator = match validators.get(schema_name) {
            Some(validator) => validator,
            None => panic!("missing validator for invalid sample {schema_name}"),
        };
        assert!(
            !validator.is_valid(value),
            "json schema accepted invalid sample {}",
            path.display()
        );
        invalid_count += 1;
    }
    assert!(
        invalid_count >= 4,
        "expected invalid samples, found {invalid_count}"
    );
}
