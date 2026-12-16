#!/usr/bin/env python3
"""Deterministic generator for the JIXIA OS OpenAPI 3.1 contract."""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "contracts" / "openapi" / "v1" / "core-api.yaml"

UUIDV7 = r"[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}"
SLUG_PATTERN = r"^[a-z0-9]+(?:-[a-z0-9]+)*$"
CAPABILITY_PATTERN = r"^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$"
REASON_PATTERN = r"^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$"
ID_FILES = {
    "tenant_id": "tenant-id",
    "organization_id": "organization-id",
    "principal_id": "principal-id",
    "credential_id": "credential-id",
    "space_id": "space-id",
    "membership_id": "membership-id",
    "policy_id": "space-policy-id",
    "role_id": "role-id",
    "permission_id": "permission-id",
    "assignment_id": "role-assignment-id",
    "grant_id": "delegation-grant-id",
    "resource_id": "resource-id",
}

DTO_COMPONENTS = [
    "Tenant", "Organization", "Principal", "Credential", "OrganizationMembership",
    "Space", "SpaceMembership", "SpacePolicy", "SpaceConfiguration", "Role",
    "Permission", "PrincipalRoleAssignment", "DelegationGrant", "Resource", "AuditLog",
    "OutboxEvent", "EventEnvelope", "ApprovalRequest", "AgentRun",
]
DTO_FILE = {
    "Tenant": "tenant",
    "Organization": "organization",
    "Principal": "principal",
    "Credential": "credential",
    "OrganizationMembership": "organization-membership",
    "Space": "space",
    "SpaceMembership": "space-membership",
    "SpacePolicy": "space-policy",
    "SpaceConfiguration": "space-configuration",
    "Role": "role",
    "Permission": "permission",
    "PrincipalRoleAssignment": "principal-role-assignment",
    "DelegationGrant": "delegation-grant",
    "Resource": "resource",
    "AuditLog": "audit-log",
    "OutboxEvent": "outbox-event",
    "EventEnvelope": "event-envelope",
    "ApprovalRequest": "approval-request",
    "AgentRun": "agent-run",
}


BASE_URI = "https://schemas.jixia.dev/v1"

SCHEMA_COMPONENT = {
    "tenant": "Tenant",
    "organization": "Organization",
    "principal": "Principal",
    "credential": "Credential",
    "organization-membership": "OrganizationMembership",
    "space": "Space",
    "space-membership": "SpaceMembership",
    "space-policy": "SpacePolicy",
    "space-configuration": "SpaceConfiguration",
    "role": "Role",
    "permission": "Permission",
    "principal-role-assignment": "PrincipalRoleAssignment",
    "delegation-grant": "DelegationGrant",
    "resource": "Resource",
    "audit-log": "AuditLog",
    "outbox-event": "OutboxEvent",
    "event-envelope": "EventEnvelope",
    "approval-request": "ApprovalRequest",
    "agent-run": "AgentRun",
    "tenant-id": "TenantId",
    "organization-id": "OrganizationId",
    "principal-id": "PrincipalId",
    "credential-id": "CredentialId",
    "space-id": "SpaceId",
    "membership-id": "MembershipId",
    "space-policy-id": "SpacePolicyId",
    "space-config-id": "SpaceConfigId",
    "role-id": "RoleId",
    "permission-id": "PermissionId",
    "role-assignment-id": "RoleAssignmentId",
    "delegation-grant-id": "DelegationGrantId",
    "resource-id": "ResourceId",
    "audit-log-id": "AuditLogId",
    "event-id": "EventId",
    "approval-request-id": "ApprovalRequestId",
    "agent-run-id": "AgentRunId",
    "utc-timestamp": "UtcTimestamp",
    "uuid-string": "UuidString",
    "capability-id": "CapabilityId",
    "slug": "Slug",
    "event-type": "EventType",
    "resource-kind": "ResourceKind",
    "reason-code": "ReasonCode",
    "event-payload": "EventPayload",
    "resource-scope": "ResourceScope",
    "resource-ref": "ResourceRef",
}


def load_contract_schemas() -> dict:
    schema_dir = ROOT / "contracts" / "schemas" / "v1"
    documents = {}
    for path in sorted(schema_dir.glob("*.schema.json")):
        name = path.name[: -len(".schema.json")]
        documents[name] = json.loads(path.read_text(encoding="utf-8"))
    return documents


def rewrite_schema_refs(node):
    if isinstance(node, dict):
        result = {}
        for key, value in node.items():
            if key in ("$schema", "$id"):
                continue
            if key == "$ref" and isinstance(value, str) and value.startswith(BASE_URI + "/"):
                filename = value.rsplit("/", 1)[-1]
                schema_name = filename[: -len(".schema.json")]
                result[key] = f"#/components/schemas/{SCHEMA_COMPONENT[schema_name]}"
            else:
                result[key] = rewrite_schema_refs(value)
        return result
    if isinstance(node, list):
        return [rewrite_schema_refs(item) for item in node]
    return node


def ref(name: str) -> dict:
    return {"$ref": f"#/components/schemas/{name}"}


def external(name: str) -> dict:
    return {"$ref": f"#/components/schemas/{SCHEMA_COMPONENT[name]}"}


def nullable_ref(name: str) -> dict:
    return {"anyOf": [ref(name), {"type": "null"}]}


def nullable_external(name: str) -> dict:
    return {"anyOf": [external(name), {"type": "null"}]}


def nullable_string() -> dict:
    return {"anyOf": [{"type": "string"}, {"type": "null"}]}


def obj(properties: dict, required: list[str]) -> dict:
    document = {
        "type": "object",
        "additionalProperties": False,
        "properties": properties,
    }
    if required:
        document["required"] = required
    return document


def list_schema(item: str) -> dict:
    return obj(
        {
            "items": {"type": "array", "items": ref(item)},
            "next_cursor": nullable_string(),
        },
        ["items"],
    )


def build_components() -> dict:
    schemas: dict = {}
    schemas["ErrorCode"] = {
        "type": "string",
        "enum": [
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
        ],
    }
    schemas["ErrorDetail"] = obj(
        {
            "field": {"type": "string"},
            "message": {"type": "string"},
            "code": ref("ErrorCode"),
        },
        ["field", "message"],
    )
    schemas["Problem"] = obj(
        {
            "type": {"type": "string"},
            "title": {"type": "string"},
            "status": {"type": "integer", "minimum": 100, "maximum": 599},
            "detail": {"type": "string"},
            "instance": {"type": "string"},
            "code": ref("ErrorCode"),
            "trace_id": {"type": "string"},
            "errors": {"type": "array", "items": ref("ErrorDetail")},
        },
        ["type", "title", "status", "code"],
    )

    for schema_name, document in load_contract_schemas().items():
        schemas[SCHEMA_COMPONENT[schema_name]] = rewrite_schema_refs(document)

    schemas["LoginRequest"] = obj(
        {
            "tenant_slug": {"type": "string", "pattern": SLUG_PATTERN, "maxLength": 64},
            "email": {"type": "string"},
            "password": {"type": "string", "minLength": 1},
        },
        ["tenant_slug", "email", "password"],
    )
    schemas["RegisterRequest"] = obj(
        {
            "tenant_slug": {"type": "string", "pattern": SLUG_PATTERN, "maxLength": 64},
            "email": {"type": "string"},
            "password": {"type": "string", "minLength": 1},
            "display_name": {"type": "string"},
        },
        ["tenant_slug", "email", "password", "display_name"],
    )
    schemas["InitialAdmin"] = obj(
        {
            "email": {"type": "string"},
            "display_name": {"type": "string"},
            "password": {"type": "string", "minLength": 1},
        },
        ["email", "display_name", "password"],
    )
    schemas["SystemTenantCreateRequest"] = obj(
        {
            "slug": {"type": "string", "pattern": SLUG_PATTERN, "maxLength": 64},
            "name": {"type": "string"},
            "initial_admin": ref("InitialAdmin"),
        },
        ["slug", "name"],
    )
    schemas["SystemTenantCreateResponse"] = obj(
        {
            "tenant": ref("Tenant"),
            "personal_organization": ref("Organization"),
            "initial_admin_principal": nullable_ref("Principal"),
        },
        ["tenant", "personal_organization"],
    )
    schemas["SystemBootstrapAdminRequest"] = obj(
        {
            "email": {"type": "string"},
            "display_name": {"type": "string"},
            "password": {"type": "string", "minLength": 1},
        },
        ["email", "display_name", "password"],
    )
    schemas["TenantUpdateRequest"] = obj(
        {
            "name": {"type": "string"},
            "allow_self_registration": {"type": "boolean"},
        },
        [],
    )
    schemas["OrganizationCreateRequest"] = obj(
        {
            "slug": {"type": "string", "pattern": SLUG_PATTERN, "maxLength": 64},
            "name": {"type": "string"},
        },
        ["slug", "name"],
    )
    schemas["OrganizationUpdateRequest"] = obj(
        {
            "slug": {"type": "string", "pattern": SLUG_PATTERN, "maxLength": 64},
            "name": {"type": "string"},
        },
        [],
    )
    schemas["StateTransitionRequest"] = obj(
        {"to_status": {"type": "string", "minLength": 1}},
        ["to_status"],
    )
    schemas["PrincipalCreateRequest"] = obj(
        {
            "kind": {"type": "string", "enum": ["human", "agent", "service"]},
            "email": nullable_string(),
            "display_name": {"type": "string"},
        },
        ["kind", "display_name"],
    )
    schemas["PrincipalUpdateRequest"] = obj(
        {
            "email": nullable_string(),
            "display_name": {"type": "string"},
        },
        [],
    )
    schemas["CredentialCreateRequest"] = obj(
        {
            "credential_kind": {"type": "string", "enum": ["password", "api_token", "service_key"]},
            "secret": {"type": "string", "minLength": 1},
            "expires_at": nullable_ref("UtcTimestamp"),
        },
        ["credential_kind", "secret"],
    )
    schemas["OrganizationMembershipCreateRequest"] = obj(
        {
            "principal_id": ref("PrincipalId"),
            "member_role": {"type": "string", "enum": ["owner", "admin", "member"]},
        },
        ["principal_id", "member_role"],
    )
    schemas["OrganizationMembershipUpdateRequest"] = obj(
        {"member_role": {"type": "string", "enum": ["owner", "admin", "member"]}},
        ["member_role"],
    )
    schemas["SpaceCreateRequest"] = obj(
        {
            "organization_id": ref("OrganizationId"),
            "slug": {"type": "string", "pattern": SLUG_PATTERN, "maxLength": 64},
            "name": {"type": "string"},
            "visibility": {"type": "string", "enum": ["private", "organization", "public"]},
        },
        ["organization_id", "slug", "name", "visibility"],
    )
    schemas["SpaceUpdateRequest"] = obj(
        {
            "slug": {"type": "string", "pattern": SLUG_PATTERN, "maxLength": 64},
            "name": {"type": "string"},
            "visibility": {"type": "string", "enum": ["private", "organization", "public"]},
        },
        [],
    )
    schemas["SpacePolicyCreateRequest"] = obj(
        {
            "effect": {"type": "string", "enum": ["allow", "deny", "require_approval"]},
            "principal_id": nullable_ref("PrincipalId"),
            "principal_kind": {
                "anyOf": [
                    {"type": "string", "enum": ["human", "agent", "service"]},
                    {"type": "null"},
                ]
            },
            "capability_id": ref("CapabilityId"),
        },
        ["effect", "capability_id"],
    )
    schemas["SpacePolicyUpdateRequest"] = obj(
        {
            "effect": {"type": "string", "enum": ["allow", "deny", "require_approval"]},
            "principal_id": nullable_ref("PrincipalId"),
            "principal_kind": {
                "anyOf": [
                    {"type": "string", "enum": ["human", "agent", "service"]},
                    {"type": "null"},
                ]
            },
            "capability_id": ref("CapabilityId"),
        },
        [],
    )
    schemas["SpaceConfigurationPutRequest"] = obj(
        {
            "version": {"type": "integer", "minimum": 1, "maximum": 4294967295},
            "require_approval_for_high_risk": {"type": "boolean"},
            "allow_agent_autonomy": {"type": "boolean"},
        },
        ["version", "require_approval_for_high_risk", "allow_agent_autonomy"],
    )
    schemas["SpaceMembershipCreateRequest"] = obj(
        {"principal_id": ref("PrincipalId")},
        ["principal_id"],
    )
    schemas["RoleCreateRequest"] = obj(
        {
            "scope_kind": {"type": "string", "enum": ["tenant", "organization", "space"]},
            "organization_id": nullable_ref("OrganizationId"),
            "space_id": nullable_ref("SpaceId"),
            "name": {"type": "string"},
            "description": nullable_string(),
        },
        ["scope_kind", "name"],
    )
    schemas["RoleUpdateRequest"] = obj(
        {
            "name": {"type": "string"},
            "description": nullable_string(),
        },
        [],
    )
    schemas["PermissionCreateRequest"] = obj(
        {
            "capability_id": ref("CapabilityId"),
            "risk_level": {"type": "string", "enum": ["low", "medium", "high", "critical"]},
            "description": {"type": "string"},
        },
        ["capability_id", "risk_level", "description"],
    )
    schemas["RolePermissionBindRequest"] = obj(
        {"permission_id": ref("PermissionId")},
        ["permission_id"],
    )
    schemas["RoleAssignmentCreateRequest"] = obj(
        {
            "principal_id": ref("PrincipalId"),
            "role_id": ref("RoleId"),
            "scope_kind": {"type": "string", "enum": ["tenant", "organization", "space"]},
            "organization_id": nullable_ref("OrganizationId"),
            "space_id": nullable_ref("SpaceId"),
        },
        ["principal_id", "role_id", "scope_kind"],
    )
    schemas["DelegationGrantCreateRequest"] = obj(
        {
            "delegator_principal_id": ref("PrincipalId"),
            "delegate_principal_id": ref("PrincipalId"),
            "capabilities": {
                "type": "array",
                "minItems": 1,
                "items": ref("CapabilityId"),
            },
            "max_depth": {"type": "integer", "const": 1},
            "expires_at": ref("UtcTimestamp"),
        },
        ["delegator_principal_id", "delegate_principal_id", "capabilities", "max_depth", "expires_at"],
    )
    schemas["AuthzCheckRequest"] = obj(
        {
            "principal_id": ref("PrincipalId"),
            "capability_id": ref("CapabilityId"),
            "scope": ref("ResourceScope"),
        },
        ["principal_id", "capability_id", "scope"],
    )
    schemas["AuthzDecisionResponse"] = obj(
        {
            "decision": {"type": "string", "enum": ["allow", "deny", "require_approval"]},
            "reason_code": {"type": "string", "pattern": REASON_PATTERN, "maxLength": 128},
        },
        ["decision", "reason_code"],
    )
    schemas["ResourceCreateRequest"] = obj(
        {
            "resource_kind": {"type": "string", "pattern": r"^[a-z][a-z0-9_]*$", "maxLength": 64},
            "resource_scope": {"type": "string", "enum": ["tenant", "organization", "space"]},
            "organization_id": nullable_ref("OrganizationId"),
            "space_id": nullable_ref("SpaceId"),
            "display_name": {"type": "string"},
        },
        ["resource_kind", "resource_scope", "display_name"],
    )
    schemas["ResourceResolveRequest"] = obj(
        {
            "resource_id": ref("ResourceId"),
            "scope": ref("ResourceScope"),
        },
        ["resource_id", "scope"],
    )

    lists = {
        "OrganizationList": "Organization",
        "PrincipalList": "Principal",
        "CredentialList": "Credential",
        "OrganizationMembershipList": "OrganizationMembership",
        "SpaceList": "Space",
        "SpaceMembershipList": "SpaceMembership",
        "SpacePolicyList": "SpacePolicy",
        "RoleList": "Role",
        "PermissionList": "Permission",
        "PrincipalRoleAssignmentList": "PrincipalRoleAssignment",
        "DelegationGrantList": "DelegationGrant",
        "ResourceList": "Resource",
        "AuditLogList": "AuditLog",
    }
    for name, item in lists.items():
        schemas[name] = list_schema(item)
    return schemas


def build_parameters() -> dict:
    return {
        "IdempotencyKey": {
            "name": "Idempotency-Key",
            "in": "header",
            "required": False,
            "description": "Client supplied idempotency key (1..=128 visible ASCII).",
            "schema": {
                "type": "string",
                "minLength": 1,
                "maxLength": 128,
                "pattern": r"^[\x21-\x7E]{1,128}$",
            },
        },
        "Cursor": {
            "name": "cursor",
            "in": "query",
            "required": False,
            "description": "Opaque UUIDv7 keyset cursor.",
            "schema": {"type": "string", "maxLength": 256},
        },
        "Limit": {
            "name": "limit",
            "in": "query",
            "required": False,
            "description": "Page size.",
            "schema": {"type": "integer", "minimum": 1, "maximum": 100, "default": 20},
        },
    }


def build_responses() -> dict:
    def problem(description: str) -> dict:
        return {
            "description": description,
            "content": {
                "application/problem+json": {
                    "schema": ref("Problem"),
                }
            },
        }

    return {
        "BadRequest": problem("Validation failed (RFC 9457 problem+json)."),
        "Unauthorized": problem("Authentication failed."),
        "Forbidden": problem("Authorization denied."),
        "NotFound": problem("Resource not found."),
        "Conflict": problem("State or uniqueness conflict."),
        "PreconditionFailed": problem("Optimistic lock precondition failed."),
        "RateLimited": problem("Rate limit exceeded."),
        "InternalError": problem("Unexpected server error."),
    }


def path_parameter(name: str) -> dict:
    filename = ID_FILES.get(name)
    if filename is None:
        raise ValueError(f"unknown path parameter {name}")
    return {
        "name": name,
        "in": "path",
        "required": True,
        "schema": external(filename),
    }


def operation(
    operation_id: str,
    tag: str,
    summary: str,
    security: str,
    success_status: str,
    success_schema: str | None,
    *,
    request_schema: str | None = None,
    paginated: bool = False,
    path_params: list[str] | None = None,
    mutating: bool = False,
) -> dict:
    if security == "none":
        security_block: list = []
    elif security == "bearer":
        security_block = [{"bearerAuth": []}]
    elif security == "system":
        security_block = [{"systemBearerAuth": []}]
    else:
        raise ValueError(security)
    parameters: list = []
    for name in path_params or []:
        parameters.append(path_parameter(name))
    if mutating:
        parameters.append({"$ref": "#/components/parameters/IdempotencyKey"})
    if paginated:
        parameters.append({"$ref": "#/components/parameters/Cursor"})
        parameters.append({"$ref": "#/components/parameters/Limit"})
    doc: dict = {
        "operationId": operation_id,
        "tags": [tag],
        "summary": summary,
        "security": security_block,
    }
    if parameters:
        doc["parameters"] = parameters
    if request_schema is not None:
        doc["requestBody"] = {
            "required": True,
            "content": {
                "application/json": {"schema": ref(request_schema)}
            },
        }
    if success_schema is None:
        success_response: dict = {"description": "Successful operation."}
    else:
        success_response = {
            "description": "Successful operation.",
            "content": {
                "application/json": {"schema": ref(success_schema)}
            },
        }
    responses: dict = {success_status: success_response}
    responses["400"] = {"$ref": "#/components/responses/BadRequest"}
    responses["401"] = {"$ref": "#/components/responses/Unauthorized"}
    responses["403"] = {"$ref": "#/components/responses/Forbidden"}
    responses["404"] = {"$ref": "#/components/responses/NotFound"}
    responses["409"] = {"$ref": "#/components/responses/Conflict"}
    responses["412"] = {"$ref": "#/components/responses/PreconditionFailed"}
    responses["429"] = {"$ref": "#/components/responses/RateLimited"}
    responses["500"] = {"$ref": "#/components/responses/InternalError"}
    doc["responses"] = responses
    return doc


def build_paths() -> dict:
    def make_path(entries: list[tuple[str, dict]]) -> dict:
        return dict(entries)

    paths: dict = {}
    paths["/healthz"] = make_path([
        ("get", operation("getHealthz", "System", "Liveness probe.", "none", "200", None)),
    ])
    paths["/readyz"] = make_path([
        ("get", operation("getReadyz", "System", "Readiness probe.", "none", "200", None)),
    ])
    paths["/api/v1/auth/login"] = make_path([
        ("post", operation(
            "login", "Auth", "Authenticate a principal in a tenant.", "none", "200", "Principal",
            request_schema="LoginRequest", mutating=True,
        )),
    ])
    paths["/api/v1/auth/register"] = make_path([
        ("post", operation(
            "register", "Auth", "Self-register when tenant policy allows.", "none", "201", "Principal",
            request_schema="RegisterRequest", mutating=True,
        )),
    ])
    paths["/api/v1/auth/logout"] = make_path([
        ("post", operation("logout", "Auth", "Revoke the current session credential.", "bearer", "204", None, mutating=True)),
    ])
    paths["/api/v1/auth/me"] = make_path([
        ("get", operation("getMe", "Auth", "Return the authenticated principal.", "bearer", "200", "Principal")),
    ])
    paths["/api/v1/system/tenants"] = make_path([
        ("post", operation(
            "createSystemTenant", "System", "Provision a tenant with optional initial admin.", "system", "201",
            "SystemTenantCreateResponse", request_schema="SystemTenantCreateRequest", mutating=True,
        )),
    ])
    paths["/api/v1/system/tenants/{tenant_id}"] = make_path([
        ("get", operation(
            "getSystemTenant", "System", "Fetch a tenant as platform operator.", "system", "200", "Tenant",
            path_params=["tenant_id"],
        )),
    ])
    paths["/api/v1/system/tenants/{tenant_id}/bootstrap-admin"] = make_path([
        ("post", operation(
            "bootstrapSystemTenantAdmin", "System", "Create the first admin of an uninitialized tenant.", "system",
            "201", "Principal", request_schema="SystemBootstrapAdminRequest",
            path_params=["tenant_id"], mutating=True,
        )),
    ])
    paths["/api/v1/tenant"] = make_path([
        ("get", operation("getSelfTenant", "Tenant", "Return the current tenant.", "bearer", "200", "Tenant")),
        ("patch", operation(
            "updateSelfTenant", "Tenant", "Update the current tenant.", "bearer", "200", "Tenant",
            request_schema="TenantUpdateRequest", mutating=True,
        )),
    ])
    paths["/api/v1/organizations"] = make_path([
        ("get", operation("listOrganizations", "Organizations", "List organizations.", "bearer", "200", "OrganizationList", paginated=True)),
        ("post", operation(
            "createOrganization", "Organizations", "Create a standard organization.", "bearer", "201",
            "Organization", request_schema="OrganizationCreateRequest", mutating=True,
        )),
    ])
    paths["/api/v1/organizations/{organization_id}"] = make_path([
        ("get", operation(
            "getOrganization", "Organizations", "Get an organization.", "bearer", "200", "Organization",
            path_params=["organization_id"],
        )),
        ("patch", operation(
            "updateOrganization", "Organizations", "Update an organization.", "bearer", "200", "Organization",
            request_schema="OrganizationUpdateRequest", path_params=["organization_id"], mutating=True,
        )),
    ])
    paths["/api/v1/organizations/{organization_id}/transitions"] = make_path([
        ("post", operation(
            "transitionOrganization", "Organizations", "Apply a lifecycle transition.", "bearer", "200", "Organization",
            request_schema="StateTransitionRequest", path_params=["organization_id"], mutating=True,
        )),
    ])
    paths["/api/v1/principals"] = make_path([
        ("get", operation("listPrincipals", "Principals", "List principals.", "bearer", "200", "PrincipalList", paginated=True)),
        ("post", operation(
            "createPrincipal", "Principals", "Create a principal.", "bearer", "201", "Principal",
            request_schema="PrincipalCreateRequest", mutating=True,
        )),
    ])
    paths["/api/v1/principals/{principal_id}"] = make_path([
        ("get", operation(
            "getPrincipal", "Principals", "Get a principal.", "bearer", "200", "Principal",
            path_params=["principal_id"],
        )),
        ("patch", operation(
            "updatePrincipal", "Principals", "Update a principal.", "bearer", "200", "Principal",
            request_schema="PrincipalUpdateRequest", path_params=["principal_id"], mutating=True,
        )),
    ])
    paths["/api/v1/principals/{principal_id}/transitions"] = make_path([
        ("post", operation(
            "transitionPrincipal", "Principals", "Apply a principal lifecycle transition.", "bearer", "200", "Principal",
            request_schema="StateTransitionRequest", path_params=["principal_id"], mutating=True,
        )),
    ])
    paths["/api/v1/principals/{principal_id}/credentials"] = make_path([
        ("get", operation(
            "listCredentials", "Credentials", "List credentials of a principal.", "bearer", "200", "CredentialList",
            paginated=True, path_params=["principal_id"],
        )),
        ("post", operation(
            "createCredential", "Credentials", "Create a credential for a principal.", "bearer", "201", "Credential",
            request_schema="CredentialCreateRequest", path_params=["principal_id"], mutating=True,
        )),
    ])
    paths["/api/v1/principals/{principal_id}/credentials/{credential_id}/revoke"] = make_path([
        ("post", operation(
            "revokeCredential", "Credentials", "Revoke a credential.", "bearer", "200", "Credential",
            path_params=["principal_id", "credential_id"], mutating=True,
        )),
    ])
    paths["/api/v1/organizations/{organization_id}/memberships"] = make_path([
        ("get", operation(
            "listOrganizationMemberships", "Memberships", "List organization memberships.", "bearer", "200",
            "OrganizationMembershipList", paginated=True, path_params=["organization_id"],
        )),
        ("post", operation(
            "createOrganizationMembership", "Memberships", "Invite a principal to an organization.", "bearer",
            "201", "OrganizationMembership", request_schema="OrganizationMembershipCreateRequest",
            path_params=["organization_id"], mutating=True,
        )),
    ])
    paths["/api/v1/organizations/{organization_id}/memberships/{membership_id}"] = make_path([
        ("patch", operation(
            "updateOrganizationMembership", "Memberships", "Update an organization membership.", "bearer", "200",
            "OrganizationMembership", request_schema="OrganizationMembershipUpdateRequest",
            path_params=["organization_id", "membership_id"], mutating=True,
        )),
    ])
    paths["/api/v1/organizations/{organization_id}/memberships/{membership_id}/transitions"] = make_path([
        ("post", operation(
            "transitionOrganizationMembership", "Memberships", "Apply a membership transition.", "bearer", "200",
            "OrganizationMembership", request_schema="StateTransitionRequest",
            path_params=["organization_id", "membership_id"], mutating=True,
        )),
    ])
    paths["/api/v1/spaces"] = make_path([
        ("get", operation("listSpaces", "Spaces", "List spaces visible to the caller.", "bearer", "200", "SpaceList", paginated=True)),
        ("post", operation(
            "createSpace", "Spaces", "Create a space.", "bearer", "201", "Space",
            request_schema="SpaceCreateRequest", mutating=True,
        )),
    ])
    paths["/api/v1/spaces/{space_id}"] = make_path([
        ("get", operation(
            "getSpace", "Spaces", "Get a space.", "bearer", "200", "Space", path_params=["space_id"],
        )),
        ("patch", operation(
            "updateSpace", "Spaces", "Update a space.", "bearer", "200", "Space",
            request_schema="SpaceUpdateRequest", path_params=["space_id"], mutating=True,
        )),
    ])
    paths["/api/v1/spaces/{space_id}/transitions"] = make_path([
        ("post", operation(
            "transitionSpace", "Spaces", "Apply a space lifecycle transition.", "bearer", "200", "Space",
            request_schema="StateTransitionRequest", path_params=["space_id"], mutating=True,
        )),
    ])
    paths["/api/v1/spaces/{space_id}/policies"] = make_path([
        ("get", operation(
            "listSpacePolicies", "SpacePolicies", "List policies of a space.", "bearer", "200", "SpacePolicyList",
            paginated=True, path_params=["space_id"],
        )),
        ("post", operation(
            "createSpacePolicy", "SpacePolicies", "Create a space policy.", "bearer", "201", "SpacePolicy",
            request_schema="SpacePolicyCreateRequest", path_params=["space_id"], mutating=True,
        )),
    ])
    paths["/api/v1/spaces/{space_id}/policies/{policy_id}"] = make_path([
        ("patch", operation(
            "updateSpacePolicy", "SpacePolicies", "Update a space policy.", "bearer", "200", "SpacePolicy",
            request_schema="SpacePolicyUpdateRequest", path_params=["space_id", "policy_id"], mutating=True,
        )),
    ])
    paths["/api/v1/spaces/{space_id}/configuration"] = make_path([
        ("get", operation(
            "getSpaceConfiguration", "SpaceConfigurations", "Get the space configuration.", "bearer", "200",
            "SpaceConfiguration", path_params=["space_id"],
        )),
        ("put", operation(
            "putSpaceConfiguration", "SpaceConfigurations", "Replace the space configuration with optimistic locking.",
            "bearer", "200", "SpaceConfiguration", request_schema="SpaceConfigurationPutRequest",
            path_params=["space_id"], mutating=True,
        )),
    ])
    paths["/api/v1/spaces/{space_id}/memberships"] = make_path([
        ("get", operation(
            "listSpaceMemberships", "Memberships", "List space memberships.", "bearer", "200", "SpaceMembershipList",
            paginated=True, path_params=["space_id"],
        )),
        ("post", operation(
            "createSpaceMembership", "Memberships", "Add a principal to a space.", "bearer", "201", "SpaceMembership",
            request_schema="SpaceMembershipCreateRequest", path_params=["space_id"], mutating=True,
        )),
    ])
    paths["/api/v1/spaces/{space_id}/memberships/{membership_id}/transitions"] = make_path([
        ("post", operation(
            "transitionSpaceMembership", "Memberships", "Apply a space membership transition.", "bearer", "200",
            "SpaceMembership", request_schema="StateTransitionRequest",
            path_params=["space_id", "membership_id"], mutating=True,
        )),
    ])
    paths["/api/v1/roles"] = make_path([
        ("get", operation("listRoles", "Roles", "List roles.", "bearer", "200", "RoleList", paginated=True)),
        ("post", operation(
            "createRole", "Roles", "Create a role.", "bearer", "201", "Role",
            request_schema="RoleCreateRequest", mutating=True,
        )),
    ])
    paths["/api/v1/roles/{role_id}"] = make_path([
        ("get", operation("getRole", "Roles", "Get a role.", "bearer", "200", "Role", path_params=["role_id"])),
        ("patch", operation(
            "updateRole", "Roles", "Update a role.", "bearer", "200", "Role",
            request_schema="RoleUpdateRequest", path_params=["role_id"], mutating=True,
        )),
    ])
    paths["/api/v1/permissions"] = make_path([
        ("get", operation("listPermissions", "Permissions", "List permissions.", "bearer", "200", "PermissionList", paginated=True)),
        ("post", operation(
            "createPermission", "Permissions", "Create a permission.", "bearer", "201", "Permission",
            request_schema="PermissionCreateRequest", mutating=True,
        )),
    ])
    paths["/api/v1/roles/{role_id}/permissions"] = make_path([
        ("get", operation(
            "listRolePermissions", "Permissions", "List permissions bound to a role.", "bearer", "200", "PermissionList",
            path_params=["role_id"],
        )),
        ("post", operation(
            "bindRolePermission", "Permissions", "Bind a permission to a role.", "bearer", "200", "Permission",
            request_schema="RolePermissionBindRequest", path_params=["role_id"], mutating=True,
        )),
    ])
    paths["/api/v1/roles/{role_id}/permissions/{permission_id}"] = make_path([
        ("delete", operation(
            "unbindRolePermission", "Permissions", "Unbind a permission from a role.", "bearer", "204", None,
            path_params=["role_id", "permission_id"], mutating=True,
        )),
    ])
    paths["/api/v1/role-assignments"] = make_path([
        ("get", operation(
            "listRoleAssignments", "RoleAssignments", "List role assignments.", "bearer", "200",
            "PrincipalRoleAssignmentList", paginated=True,
        )),
        ("post", operation(
            "createRoleAssignment", "RoleAssignments", "Assign a role to a principal.", "bearer", "201",
            "PrincipalRoleAssignment", request_schema="RoleAssignmentCreateRequest", mutating=True,
        )),
    ])
    paths["/api/v1/delegation-grants"] = make_path([
        ("get", operation(
            "listDelegationGrants", "DelegationGrants", "List delegation grants.", "bearer", "200",
            "DelegationGrantList", paginated=True,
        )),
        ("post", operation(
            "createDelegationGrant", "DelegationGrants", "Create a single-hop delegation grant.", "bearer", "201",
            "DelegationGrant", request_schema="DelegationGrantCreateRequest", mutating=True,
        )),
    ])
    paths["/api/v1/delegation-grants/{grant_id}"] = make_path([
        ("get", operation(
            "getDelegationGrant", "DelegationGrants", "Get a delegation grant.", "bearer", "200", "DelegationGrant",
            path_params=["grant_id"],
        )),
    ])
    paths["/api/v1/delegation-grants/{grant_id}/revoke"] = make_path([
        ("post", operation(
            "revokeDelegationGrant", "DelegationGrants", "Revoke a delegation grant.", "bearer", "200",
            "DelegationGrant", path_params=["grant_id"], mutating=True,
        )),
    ])
    paths["/api/v1/authz/check"] = make_path([
        ("post", operation(
            "checkAuthorization", "Authorization", "Evaluate the three-state PDP decision.", "bearer", "200",
            "AuthzDecisionResponse", request_schema="AuthzCheckRequest", mutating=True,
        )),
    ])
    paths["/api/v1/resources"] = make_path([
        ("get", operation("listResources", "Resources", "List resource registry entries.", "bearer", "200", "ResourceList", paginated=True)),
        ("post", operation(
            "createResource", "Resources", "Register a resource index entry.", "bearer", "201", "Resource",
            request_schema="ResourceCreateRequest", mutating=True,
        )),
    ])
    paths["/api/v1/resources/{resource_id}"] = make_path([
        ("get", operation(
            "getResource", "Resources", "Get a resource index entry.", "bearer", "200", "Resource",
            path_params=["resource_id"],
        )),
    ])
    paths["/api/v1/resources/resolve"] = make_path([
        ("post", operation(
            "resolveResource", "Resources", "Resolve a resource reference within the caller tenant.", "bearer", "200",
            "Resource", request_schema="ResourceResolveRequest", mutating=True,
        )),
    ])
    paths["/api/v1/audit-logs"] = make_path([
        ("get", operation(
            "listAuditLogs", "AuditLogs", "List immutable audit log entries.", "bearer", "200", "AuditLogList",
            paginated=True,
        )),
    ])
    return paths


def scalar(value) -> str:
    if value is None:
        return "null"
    if value is True:
        return "true"
    if value is False:
        return "false"
    if isinstance(value, (int, float)):
        return str(value)
    return json.dumps(value, ensure_ascii=True)


def emit_yaml(obj, indent: int = 0) -> list[str]:
    pad = " " * indent
    lines: list[str] = []
    if isinstance(obj, dict):
        if not obj:
            return [pad + "{}"]
        for key, value in obj.items():
            rendered_key = json.dumps(str(key), ensure_ascii=True)
            if isinstance(value, dict):
                if value:
                    lines.append(f"{pad}{rendered_key}:")
                    lines.extend(emit_yaml(value, indent + 2))
                else:
                    lines.append(f"{pad}{rendered_key}: {{}}")
            elif isinstance(value, list):
                if value:
                    lines.append(f"{pad}{rendered_key}:")
                    lines.extend(emit_yaml(value, indent + 2))
                else:
                    lines.append(f"{pad}{rendered_key}: []")
            else:
                lines.append(f"{pad}{rendered_key}: {scalar(value)}")
        return lines
    if isinstance(obj, list):
        if not obj:
            return [pad + "[]"]
        for item in obj:
            if isinstance(item, (dict, list)) and item:
                lines.append(f"{pad}-")
                lines.extend(emit_yaml(item, indent + 2))
            else:
                if isinstance(item, dict):
                    lines.append(f"{pad}- {{}}")
                elif isinstance(item, list):
                    lines.append(f"{pad}- []")
                else:
                    lines.append(f"{pad}- {scalar(item)}")
        return lines
    return [pad + scalar(obj)]


def main() -> None:
    openapi_doc = {
        "openapi": "3.1.0",
        "info": {
            "title": "JIXIA OS Core API",
            "version": "1.0.0",
            "summary": "Phase 1 core HTTP contract for the JIXIA authorization-first collaboration kernel.",
            "license": {"name": "MIT OR Apache-2.0"},
        },
        "servers": [{"url": "/"}],
        "tags": [
            {"name": "System"},
            {"name": "Auth"},
            {"name": "Tenant"},
            {"name": "Organizations"},
            {"name": "Principals"},
            {"name": "Credentials"},
            {"name": "Memberships"},
            {"name": "Spaces"},
            {"name": "SpacePolicies"},
            {"name": "SpaceConfigurations"},
            {"name": "Roles"},
            {"name": "Permissions"},
            {"name": "RoleAssignments"},
            {"name": "DelegationGrants"},
            {"name": "Authorization"},
            {"name": "Resources"},
            {"name": "AuditLogs"},
        ],
        "paths": build_paths(),
        "components": {
            "securitySchemes": {
                "bearerAuth": {
                    "type": "http",
                    "scheme": "bearer",
                    "bearerFormat": "JWT",
                    "description": "Tenant-scoped principal access token.",
                },
                "systemBearerAuth": {
                    "type": "http",
                    "scheme": "bearer",
                    "bearerFormat": "Opaque",
                    "description": "Platform bootstrap token restricted to /api/v1/system/*.",
                },
            },
            "parameters": build_parameters(),
            "responses": build_responses(),
            "schemas": build_components(),
        },
    }
    OUT.parent.mkdir(parents=True, exist_ok=True)
    text = "\n".join(emit_yaml(openapi_doc)) + "\n"
    OUT.write_text(text, encoding="utf-8")
    operation_count = sum(len(methods) for methods in openapi_doc["paths"].values())
    print(f"generated {OUT} with {len(openapi_doc['paths'])} paths and {operation_count} operations")


if __name__ == "__main__":
    main()
