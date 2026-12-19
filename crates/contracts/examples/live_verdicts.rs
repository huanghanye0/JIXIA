use jixia_contracts::{
    AuditLog, AuthSessionResponse, AuthzDecisionResponse, Credential, DelegationGrant,
    ListResponse, Organization, OrganizationMembership, Permission, Principal,
    PrincipalRoleAssignment, Problem, Resource, Role, Space, SpaceConfiguration, SpaceMembership,
    SpacePolicy, SystemTenantCreateResponse, Tenant,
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
        "organization" => Ok(serde_json::from_value::<Organization>(value.clone()).is_ok()),
        "principal" => Ok(serde_json::from_value::<Principal>(value.clone()).is_ok()),
        "credential" => Ok(serde_json::from_value::<Credential>(value.clone()).is_ok()),
        "organization-membership" => {
            Ok(serde_json::from_value::<OrganizationMembership>(value.clone()).is_ok())
        }
        "space" => Ok(serde_json::from_value::<Space>(value.clone()).is_ok()),
        "space-membership" => Ok(serde_json::from_value::<SpaceMembership>(value.clone()).is_ok()),
        "space-policy" => Ok(serde_json::from_value::<SpacePolicy>(value.clone()).is_ok()),
        "role" => Ok(serde_json::from_value::<Role>(value.clone()).is_ok()),
        "permission" => Ok(serde_json::from_value::<Permission>(value.clone()).is_ok()),
        "principal-role-assignment" => {
            Ok(serde_json::from_value::<PrincipalRoleAssignment>(value.clone()).is_ok())
        }
        "space-configuration" => {
            Ok(serde_json::from_value::<SpaceConfiguration>(value.clone()).is_ok())
        }
        "organization-list" => {
            Ok(serde_json::from_value::<ListResponse<Organization>>(value.clone()).is_ok())
        }
        "principal-list" => {
            Ok(serde_json::from_value::<ListResponse<Principal>>(value.clone()).is_ok())
        }
        "credential-list" => {
            Ok(serde_json::from_value::<ListResponse<Credential>>(value.clone()).is_ok())
        }
        "organization-membership-list" => Ok(serde_json::from_value::<
            ListResponse<OrganizationMembership>,
        >(value.clone())
        .is_ok()),
        "space-list" => Ok(serde_json::from_value::<ListResponse<Space>>(value.clone()).is_ok()),
        "space-membership-list" => {
            Ok(serde_json::from_value::<ListResponse<SpaceMembership>>(value.clone()).is_ok())
        }
        "space-policy-list" => {
            Ok(serde_json::from_value::<ListResponse<SpacePolicy>>(value.clone()).is_ok())
        }
        "role-list" => Ok(serde_json::from_value::<ListResponse<Role>>(value.clone()).is_ok()),
        "permission-list" => {
            Ok(serde_json::from_value::<ListResponse<Permission>>(value.clone()).is_ok())
        }
        "principal-role-assignment-list" => Ok(serde_json::from_value::<
            ListResponse<PrincipalRoleAssignment>,
        >(value.clone())
        .is_ok()),
        "delegation-grant" => Ok(serde_json::from_value::<DelegationGrant>(value.clone()).is_ok()),
        "delegation-grant-list" => {
            Ok(serde_json::from_value::<ListResponse<DelegationGrant>>(value.clone()).is_ok())
        }
        "authz-decision-response" => {
            Ok(serde_json::from_value::<AuthzDecisionResponse>(value.clone()).is_ok())
        }
        "resource" => Ok(serde_json::from_value::<Resource>(value.clone()).is_ok()),
        "resource-list" => {
            Ok(serde_json::from_value::<ListResponse<Resource>>(value.clone()).is_ok())
        }
        "audit-log" => Ok(serde_json::from_value::<AuditLog>(value.clone()).is_ok()),
        "audit-log-list" => {
            Ok(serde_json::from_value::<ListResponse<AuditLog>>(value.clone()).is_ok())
        }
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
