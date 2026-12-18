use jixia_contracts::{
    AgentRun, AgentRunId, ApprovalRequest, ApprovalRequestId, AuditLog, AuditLogId,
    AuthSessionResponse, CapabilityId, Credential, CredentialId, DelegationGrant,
    DelegationGrantId, EventEnvelope, EventId, EventPayload, EventType, MembershipId, Organization,
    OrganizationId, OrganizationMembership, OutboxEvent, Permission, PermissionId, Principal,
    PrincipalId, PrincipalRoleAssignment, Problem, ReasonCode, Resource, ResourceId, ResourceKind,
    ResourceRef, ResourceScope, Role, RoleAssignmentId, RoleId, Slug, Space, SpaceConfigId,
    SpaceConfiguration, SpaceId, SpaceMembership, SpacePolicy, SpacePolicyId,
    SystemTenantCreateResponse, Tenant, TenantId, UtcTimestamp, UuidString,
};
use serde::Deserialize;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
pub struct Case {
    pub id: String,
    pub schema: String,
    pub description: String,
    pub value: Value,
    pub expected: String,
}

pub fn fixtures_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contracts/fixtures")
}

pub fn load_cases() -> Vec<Case> {
    let path = fixtures_root().join("boundary/cases.jsonl");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("failed to read {}: {error}", path.display()),
    };
    let mut cases = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Case>(line) {
            Ok(case) => cases.push(case),
            Err(error) => panic!("failed to parse case line: {error}"),
        }
    }
    cases
}

pub fn validate_rust(schema: &str, value: &Value) -> bool {
    match schema {
        "utc-timestamp" => serde_json::from_value::<UtcTimestamp>(value.clone()).is_ok(),
        "uuid-string" => serde_json::from_value::<UuidString>(value.clone()).is_ok(),
        "capability-id" => serde_json::from_value::<CapabilityId>(value.clone()).is_ok(),
        "slug" => serde_json::from_value::<Slug>(value.clone()).is_ok(),
        "event-type" => serde_json::from_value::<EventType>(value.clone()).is_ok(),
        "resource-kind" => serde_json::from_value::<ResourceKind>(value.clone()).is_ok(),
        "reason-code" => serde_json::from_value::<ReasonCode>(value.clone()).is_ok(),
        "tenant-id" => serde_json::from_value::<TenantId>(value.clone()).is_ok(),
        "organization-id" => serde_json::from_value::<OrganizationId>(value.clone()).is_ok(),
        "principal-id" => serde_json::from_value::<PrincipalId>(value.clone()).is_ok(),
        "credential-id" => serde_json::from_value::<CredentialId>(value.clone()).is_ok(),
        "space-id" => serde_json::from_value::<SpaceId>(value.clone()).is_ok(),
        "membership-id" => serde_json::from_value::<MembershipId>(value.clone()).is_ok(),
        "space-policy-id" => serde_json::from_value::<SpacePolicyId>(value.clone()).is_ok(),
        "space-config-id" => serde_json::from_value::<SpaceConfigId>(value.clone()).is_ok(),
        "role-id" => serde_json::from_value::<RoleId>(value.clone()).is_ok(),
        "permission-id" => serde_json::from_value::<PermissionId>(value.clone()).is_ok(),
        "role-assignment-id" => serde_json::from_value::<RoleAssignmentId>(value.clone()).is_ok(),
        "delegation-grant-id" => serde_json::from_value::<DelegationGrantId>(value.clone()).is_ok(),
        "resource-id" => serde_json::from_value::<ResourceId>(value.clone()).is_ok(),
        "audit-log-id" => serde_json::from_value::<AuditLogId>(value.clone()).is_ok(),
        "event-id" => serde_json::from_value::<EventId>(value.clone()).is_ok(),
        "approval-request-id" => serde_json::from_value::<ApprovalRequestId>(value.clone()).is_ok(),
        "agent-run-id" => serde_json::from_value::<AgentRunId>(value.clone()).is_ok(),
        "event-payload" => serde_json::from_value::<EventPayload>(value.clone()).is_ok(),
        "resource-scope" => serde_json::from_value::<ResourceScope>(value.clone()).is_ok(),
        "resource-ref" => serde_json::from_value::<ResourceRef>(value.clone()).is_ok(),
        "tenant" => serde_json::from_value::<Tenant>(value.clone()).is_ok(),
        "organization" => serde_json::from_value::<Organization>(value.clone()).is_ok(),
        "principal" => serde_json::from_value::<Principal>(value.clone()).is_ok(),
        "credential" => serde_json::from_value::<Credential>(value.clone()).is_ok(),
        "organization-membership" => {
            serde_json::from_value::<OrganizationMembership>(value.clone()).is_ok()
        }
        "space" => serde_json::from_value::<Space>(value.clone()).is_ok(),
        "space-membership" => serde_json::from_value::<SpaceMembership>(value.clone()).is_ok(),
        "space-policy" => serde_json::from_value::<SpacePolicy>(value.clone()).is_ok(),
        "space-configuration" => {
            serde_json::from_value::<SpaceConfiguration>(value.clone()).is_ok()
        }
        "role" => serde_json::from_value::<Role>(value.clone()).is_ok(),
        "permission" => serde_json::from_value::<Permission>(value.clone()).is_ok(),
        "principal-role-assignment" => {
            serde_json::from_value::<PrincipalRoleAssignment>(value.clone()).is_ok()
        }
        "delegation-grant" => serde_json::from_value::<DelegationGrant>(value.clone()).is_ok(),
        "resource" => serde_json::from_value::<Resource>(value.clone()).is_ok(),
        "audit-log" => serde_json::from_value::<AuditLog>(value.clone()).is_ok(),
        "outbox-event" => serde_json::from_value::<OutboxEvent>(value.clone()).is_ok(),
        "event-envelope" => serde_json::from_value::<EventEnvelope>(value.clone()).is_ok(),
        "approval-request" => serde_json::from_value::<ApprovalRequest>(value.clone()).is_ok(),
        "agent-run" => serde_json::from_value::<AgentRun>(value.clone()).is_ok(),
        "auth-session-response" => {
            serde_json::from_value::<AuthSessionResponse>(value.clone()).is_ok()
        }
        "system-tenant-create-response" => {
            serde_json::from_value::<SystemTenantCreateResponse>(value.clone()).is_ok()
        }
        "problem" => serde_json::from_value::<Problem>(value.clone()).is_ok(),
        other => panic!("unknown schema in fixture: {other}"),
    }
}
