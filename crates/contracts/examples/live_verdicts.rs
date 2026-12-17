use jixia_contracts::{
    AuthSessionResponse, Principal, Problem, SystemTenantCreateResponse, Tenant,
};
use serde_json::Value;
use std::error::Error;
use std::io::{self, BufRead, Write};

fn validate(schema: &str, value: &Value) -> Result<bool, String> {
    match schema {
        "auth-session-response" => {
            Ok(serde_json::from_value::<AuthSessionResponse>(value.clone()).is_ok())
        }
        "system-tenant-create-response" => {
            Ok(serde_json::from_value::<SystemTenantCreateResponse>(value.clone()).is_ok())
        }
        "tenant" => Ok(serde_json::from_value::<Tenant>(value.clone()).is_ok()),
        "principal" => Ok(serde_json::from_value::<Principal>(value.clone()).is_ok()),
        "problem" => Ok(serde_json::from_value::<Problem>(value.clone()).is_ok()),
        other => Err(format!("unsupported live differential schema: {other}")),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut output = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let request: Value = serde_json::from_str(&line)?;
        let id = request
            .get("id")
            .and_then(Value::as_str)
            .ok_or("missing live verdict id")?;
        let schema = request
            .get("schema")
            .and_then(Value::as_str)
            .ok_or("missing live verdict schema")?;
        let value = request.get("value").ok_or("missing live verdict value")?;
        let accept = validate(schema, value)?;
        writeln!(
            output,
            "{}",
            serde_json::json!({ "id": id, "schema": schema, "accept": accept })
        )?;
    }
    output.flush()?;
    Ok(())
}
