#[path = "../tests/common/mod.rs"]
mod common;

use common::{load_cases, validate_rust};

fn main() {
    for case in load_cases() {
        let accept = validate_rust(&case.schema, &case.value);
        let verdict = serde_json::json!({
            "id": case.id,
            "schema": case.schema,
            "description": case.description,
            "expected": case.expected,
            "accept": accept,
        });
        println!("RUST_VERDICT {verdict}");
    }
}
