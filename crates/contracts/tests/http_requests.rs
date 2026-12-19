use jixia_contracts::{
    CredentialCreateRequest, ErrorCode, ErrorDetail, InitialAdmin, ListResponse, LoginRequest,
    PatchField, Problem, RegisterRequest, SpaceConfigurationPutRequest,
    SystemBootstrapAdminRequest, SystemTenantCreateRequest, Tenant,
};
use serde_json::json;

#[test]
fn requests_reject_unknown_fields_and_explicit_null_admin() {
    let identity =
        json!({"email":"admin@example.com", "password":"secret-password", "display_name":"Admin"});
    let mut login =
        json!({"tenant_slug":"demo", "email":"admin@example.com", "password":"secret-password"});
    login["extra"] = json!(true);
    assert!(serde_json::from_value::<LoginRequest>(login).is_err());
    let mut register = identity.clone();
    register["tenant_slug"] = json!("demo");
    register["extra"] = json!(true);
    assert!(serde_json::from_value::<RegisterRequest>(register).is_err());
    let mut admin = identity;
    admin["extra"] = json!(true);
    assert!(serde_json::from_value::<InitialAdmin>(admin.clone()).is_err());
    assert!(serde_json::from_value::<SystemBootstrapAdminRequest>(admin).is_err());
    assert!(serde_json::from_value::<SystemTenantCreateRequest>(
        json!({"slug":"demo","name":"Demo","initial_admin":null})
    )
    .is_err());
    assert!(serde_json::from_value::<SystemTenantCreateRequest>(
        json!({"slug":"demo","name":"Demo","extra":true})
    )
    .is_err());
    let omitted =
        serde_json::from_value::<SystemTenantCreateRequest>(json!({"slug":"demo","name":"Demo"}))
            .expect("omitted initial_admin must deserialize");
    assert!(omitted.initial_admin.is_none());
    let provided = serde_json::from_value::<SystemTenantCreateRequest>(
        json!({"slug":"demo","name":"Demo","initial_admin":{"email":"admin@example.com","display_name":"Admin","password":"secret-password"}}),
    )
    .expect("valid initial_admin");
    assert!(provided.initial_admin.is_some());
}

#[test]
fn request_debug_output_redacts_passwords_and_problem_codes_are_frozen() {
    let login = LoginRequest {
        tenant_slug: jixia_contracts::Slug::parse("demo").expect("slug"),
        email: "admin@example.com".to_owned(),
        password: "login-secret-canary".to_owned(),
    };
    let register = RegisterRequest {
        tenant_slug: jixia_contracts::Slug::parse("demo").expect("slug"),
        email: "admin@example.com".to_owned(),
        password: "register-secret-canary".to_owned(),
        display_name: "Admin".to_owned(),
    };
    let admin = InitialAdmin {
        email: "admin@example.com".to_owned(),
        display_name: "Admin".to_owned(),
        password: "initial-secret-canary".to_owned(),
    };
    let bootstrap = SystemBootstrapAdminRequest {
        email: "admin@example.com".to_owned(),
        display_name: "Admin".to_owned(),
        password: "bootstrap-secret-canary".to_owned(),
    };
    for (debug, canary) in [
        (format!("{login:?}"), "login-secret-canary"),
        (format!("{register:?}"), "register-secret-canary"),
        (format!("{admin:?}"), "initial-secret-canary"),
        (format!("{bootstrap:?}"), "bootstrap-secret-canary"),
    ] {
        assert!(!debug.contains(canary));
        assert!(debug.contains("[REDACTED]"));
    }
    let codes = [
        (ErrorCode::Unauthenticated, "UNAUTHENTICATED"),
        (ErrorCode::Forbidden, "FORBIDDEN"),
        (ErrorCode::NotFound, "NOT_FOUND"),
        (ErrorCode::ValidationFailed, "VALIDATION_FAILED"),
        (ErrorCode::Conflict, "CONFLICT"),
        (
            ErrorCode::IdempotencyKeyConflict,
            "IDEMPOTENCY_KEY_CONFLICT",
        ),
        (
            ErrorCode::InvalidStateTransition,
            "INVALID_STATE_TRANSITION",
        ),
        (ErrorCode::RateLimited, "RATE_LIMITED"),
        (ErrorCode::PreconditionFailed, "PRECONDITION_FAILED"),
        (ErrorCode::InternalError, "INTERNAL_ERROR"),
    ];
    for (code, expected) in codes {
        let problem = Problem {
            problem_type: "about:blank".to_owned(),
            title: "Title".to_owned(),
            status: 400,
            code,
            detail: Some("detail".to_owned()),
            instance: None,
            trace_id: None,
            errors: Some(vec![ErrorDetail {
                field: "email".to_owned(),
                message: "invalid".to_owned(),
                code: Some(code),
            }]),
        };
        let serialized = serde_json::to_value(&problem).expect("problem serialization");
        assert_eq!(serialized["code"], expected);
        assert!(serialized.get("instance").is_none());
        let parsed: Problem = serde_json::from_value(serialized).expect("problem roundtrip");
        assert_eq!(parsed.code, code);
    }
    let mut raw_problem = serde_json::to_value(Problem {
        problem_type: "about:blank".to_owned(),
        title: "Title".to_owned(),
        status: 400,
        code: ErrorCode::ValidationFailed,
        detail: None,
        instance: None,
        trace_id: None,
        errors: None,
    })
    .expect("problem serialization");
    raw_problem["unknown"] = json!(true);
    assert!(serde_json::from_value::<Problem>(raw_problem).is_err());
}

#[test]
fn wave1_request_debug_redaction_and_list_response_strictness() {
    let request = CredentialCreateRequest {
        credential_kind: jixia_contracts::CredentialKind::ApiToken,
        secret: "credential-debug-canary".to_owned(),
        expires_at: PatchField::Missing,
    };
    let debug = format!("{request:?}");
    assert!(!debug.contains("credential-debug-canary"));
    assert!(debug.contains("[REDACTED]"));
    let parsed: CredentialCreateRequest = serde_json::from_value(json!({
        "credential_kind": "api_token",
        "secret": "credential-debug-canary"
    }))
    .expect("valid credential request");
    assert_eq!(parsed.expires_at, PatchField::Missing);
    assert!(
        serde_json::from_value::<SpaceConfigurationPutRequest>(json!({
            "version": 0,
            "require_approval_for_high_risk": true,
            "allow_agent_autonomy": false
        }))
        .is_err()
    );
    let list = ListResponse::<Tenant> {
        items: Vec::new(),
        next_cursor: None,
    };
    let serialized = serde_json::to_value(&list).expect("list serialization");
    assert!(serialized.get("next_cursor").is_none());
    let mut raw = serialized;
    raw["unknown"] = json!(true);
    assert!(serde_json::from_value::<ListResponse<Tenant>>(raw).is_err());
}

#[test]
fn wave1_pr2_request_dto_strictness_and_scope_validation() {
    use jixia_contracts::{
        validate_scope_fields, OrganizationMembershipCreateRequest,
        OrganizationMembershipUpdateRequest, PermissionCreateRequest, RoleAssignmentCreateRequest,
        RoleCreateRequest, RolePermissionBindRequest, RoleUpdateRequest, ScopeKind,
        SpaceMembershipCreateRequest,
    };
    let org = "org_01900000-0000-7000-8000-000000000201";
    let space = "spc_01900000-0000-7000-8000-000000000301";
    let user = "usr_01900000-0000-7000-8000-000000000401";
    let role = "rol_01900000-0000-7000-8000-000000000501";
    let permission = "prm_01900000-0000-7000-8000-000000000601";

    let mut value = json!({"principal_id": user, "member_role": "member", "extra": true});
    assert!(serde_json::from_value::<OrganizationMembershipCreateRequest>(value).is_err());
    value = json!({"principal_id": user, "member_role": "member"});
    assert!(serde_json::from_value::<OrganizationMembershipCreateRequest>(value).is_ok());
    assert!(
        serde_json::from_value::<OrganizationMembershipUpdateRequest>(
            json!({"member_role": "admin"})
        )
        .is_ok()
    );
    assert!(
        serde_json::from_value::<SpaceMembershipCreateRequest>(json!({
            "principal_id": user
        }))
        .is_ok()
    );

    let role_create = serde_json::from_value::<RoleCreateRequest>(json!({
        "scope_kind": "organization",
        "organization_id": org,
        "space_id": null,
        "name": "Role",
        "description": null
    }))
    .expect("valid role create");
    assert_eq!(role_create.scope_kind, ScopeKind::Organization);
    assert!(role_create.organization_id.is_some());
    assert!(role_create.space_id.is_none());
    assert!(role_create.description.is_none());
    assert!(serde_json::from_value::<RoleCreateRequest>(json!({
        "scope_kind": "space",
        "organization_id": org,
        "space_id": space,
        "name": "Role",
        "extra": true
    }))
    .is_err());

    let role_update = serde_json::from_value::<RoleUpdateRequest>(json!({
        "name": "Updated",
        "description": null
    }))
    .expect("valid role update");
    assert_eq!(role_update.name.as_deref(), Some("Updated"));
    assert_eq!(role_update.description, PatchField::Null);
    assert!(serde_json::from_value::<RoleUpdateRequest>(json!({"name": null})).is_err());
    let missing = serde_json::from_value::<RoleUpdateRequest>(json!({})).expect("empty update");
    assert_eq!(missing.description, PatchField::Missing);

    let parsed_permission = serde_json::from_value::<PermissionCreateRequest>(json!({
        "capability_id": "space.content.read",
        "risk_level": "high",
        "description": "Read content"
    }))
    .expect("valid permission create");
    assert_eq!(
        parsed_permission.risk_level,
        jixia_contracts::RiskLevel::High
    );
    assert!(serde_json::from_value::<PermissionCreateRequest>(json!({
        "capability_id": "invalid",
        "risk_level": "high",
        "description": "Read content"
    }))
    .is_err());
    assert!(serde_json::from_value::<RolePermissionBindRequest>(json!({
        "permission_id": permission,
        "extra": true
    }))
    .is_err());
    assert!(serde_json::from_value::<RolePermissionBindRequest>(json!({
        "permission_id": permission
    }))
    .is_ok());

    let assignment = serde_json::from_value::<RoleAssignmentCreateRequest>(json!({
        "principal_id": user,
        "role_id": role,
        "scope_kind": "space",
        "organization_id": org,
        "space_id": space
    }))
    .expect("valid assignment create");
    assert_eq!(assignment.scope_kind, ScopeKind::Space);
    assert!(
        serde_json::from_value::<RoleAssignmentCreateRequest>(json!({
            "principal_id": user,
            "role_id": role,
            "scope_kind": "tenant",
            "organization_id": org
        }))
        .is_ok()
    );

    assert!(validate_scope_fields(ScopeKind::Tenant, None, None).is_ok());
    assert!(validate_scope_fields(ScopeKind::Tenant, Some(organization(org)), None).is_err());
    assert!(validate_scope_fields(ScopeKind::Organization, Some(organization(org)), None).is_ok());
    assert!(validate_scope_fields(ScopeKind::Organization, None, None).is_err());
    assert!(validate_scope_fields(
        ScopeKind::Space,
        Some(organization(org)),
        Some(space_id(space))
    )
    .is_ok());
    assert!(validate_scope_fields(ScopeKind::Space, Some(organization(org)), None).is_err());
}

fn organization(raw: &str) -> jixia_contracts::OrganizationId {
    jixia_contracts::OrganizationId::parse(raw).expect("organization id")
}

fn space_id(raw: &str) -> jixia_contracts::SpaceId {
    jixia_contracts::SpaceId::parse(raw).expect("space id")
}

#[test]
fn wave2_request_dto_strictness_and_delegation_validation() {
    use jixia_contracts::{
        AuthzCheckRequest, AuthzDecisionResponse, DelegationGrantCreateRequest,
        ResourceCreateRequest, ResourceResolveRequest,
    };
    let admin = "usr_01900000-0000-7000-8000-000000000401";
    let agent = "agt_01900000-0000-7000-8000-000000000402";
    let org = "org_01900000-0000-7000-8000-000000000201";
    let space = "spc_01900000-0000-7000-8000-000000000301";
    let resource = "res_01900000-0000-7000-8000-000000000701";
    let tenant = "tnt_01900000-0000-7000-8000-000000000101";

    let valid_grant = json!({
        "delegator_principal_id": admin,
        "delegate_principal_id": agent,
        "capabilities": ["resource.registry.read"],
        "max_depth": 1,
        "expires_at": "2035-01-01T00:00:00Z"
    });
    let parsed: DelegationGrantCreateRequest =
        serde_json::from_value(valid_grant.clone()).expect("valid grant");
    assert_eq!(parsed.max_depth, 1);
    assert_eq!(parsed.capabilities.len(), 1);
    let mut unknown = valid_grant.clone();
    unknown["extra"] = json!(true);
    assert!(serde_json::from_value::<DelegationGrantCreateRequest>(unknown).is_err());
    let mut depth = valid_grant.clone();
    depth["max_depth"] = json!(2);
    assert!(serde_json::from_value::<DelegationGrantCreateRequest>(depth).is_err());
    let mut empty = valid_grant.clone();
    empty["capabilities"] = json!([]);
    assert!(serde_json::from_value::<DelegationGrantCreateRequest>(empty).is_err());
    let mut self_delegation = valid_grant.clone();
    self_delegation["delegate_principal_id"] = json!(admin);
    assert!(serde_json::from_value::<DelegationGrantCreateRequest>(self_delegation).is_err());
    let mut bad_capability = valid_grant;
    bad_capability["capabilities"] = json!(["invalid"]);
    assert!(serde_json::from_value::<DelegationGrantCreateRequest>(bad_capability).is_err());

    let authz = serde_json::from_value::<AuthzCheckRequest>(json!({
        "principal_id": agent,
        "capability_id": "resource.registry.read",
        "scope": {"kind": "space", "tenant_id": tenant, "organization_id": org, "space_id": space}
    }))
    .expect("valid authz check");
    assert_eq!(
        authz.principal_id.kind(),
        jixia_contracts::PrincipalKind::Agent
    );
    assert!(serde_json::from_value::<AuthzCheckRequest>(json!({
        "principal_id": agent,
        "capability_id": "resource.registry.read",
        "scope": {"kind": "tenant", "tenant_id": tenant},
        "extra": true
    }))
    .is_err());
    let response: AuthzDecisionResponse = serde_json::from_value(json!({
        "decision": "require_approval",
        "reason_code": "authz.require_approval"
    }))
    .expect("valid authz response");
    assert_eq!(
        serde_json::to_value(&response).expect("serialize"),
        json!({"decision": "require_approval", "reason_code": "authz.require_approval"})
    );
    assert!(serde_json::from_value::<AuthzDecisionResponse>(json!({
        "decision": "require_approval",
        "reason_code": "authz.require_approval",
        "extra": true
    }))
    .is_err());

    let omitted = serde_json::from_value::<ResourceCreateRequest>(json!({
        "resource_kind": "document",
        "resource_scope": "tenant",
        "display_name": "Document"
    }))
    .expect("omitted scope ids");
    assert!(omitted.organization_id.is_none());
    assert!(omitted.space_id.is_none());
    let explicit_null = serde_json::from_value::<ResourceCreateRequest>(json!({
        "resource_kind": "document",
        "resource_scope": "tenant",
        "organization_id": null,
        "space_id": null,
        "display_name": "Document"
    }))
    .expect("explicit null scope ids");
    assert!(explicit_null.organization_id.is_none());
    let scoped = serde_json::from_value::<ResourceCreateRequest>(json!({
        "resource_kind": "document",
        "resource_scope": "space",
        "organization_id": org,
        "space_id": space,
        "display_name": "Document"
    }))
    .expect("space scope");
    assert_eq!(scoped.resource_scope, jixia_contracts::ScopeKind::Space);
    assert!(serde_json::from_value::<ResourceCreateRequest>(json!({
        "resource_kind": "document",
        "resource_scope": "tenant",
        "display_name": "Document",
        "extra": true
    }))
    .is_err());
    assert!(serde_json::from_value::<ResourceResolveRequest>(json!({
        "resource_id": resource,
        "scope": {"kind": "organization", "tenant_id": tenant, "organization_id": org},
        "extra": true
    }))
    .is_err());
    let resolve = serde_json::from_value::<ResourceResolveRequest>(json!({
        "resource_id": resource,
        "scope": {"kind": "space", "tenant_id": tenant, "organization_id": org, "space_id": space}
    }))
    .expect("valid resolve");
    assert_eq!(resolve.resource_id.to_external(), resource);
}
