#!/usr/bin/env python3
"""Deterministic generator for JIXIA JSON Schema Draft 2020-12 contracts."""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCHEMA_DIR = ROOT / "contracts" / "schemas" / "v1"
BASE_ID = "https://schemas.jixia.dev/v1"
DRAFT = "https://json-schema.org/draft/2020-12/schema"

UUIDV7 = r"[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}"
PREFIXES = [
    "tnt", "org", "usr", "agt", "svc", "crd", "spc", "mbr", "pol",
    "cfg", "rol", "prm", "asn", "del", "res", "aud", "evt", "apr", "run",
]
SINGLE_PREFIX_TYPES = [
    ("tenant-id", "tnt_"),
    ("organization-id", "org_"),
    ("credential-id", "crd_"),
    ("space-id", "spc_"),
    ("membership-id", "mbr_"),
    ("space-policy-id", "pol_"),
    ("space-config-id", "cfg_"),
    ("role-id", "rol_"),
    ("permission-id", "prm_"),
    ("role-assignment-id", "asn_"),
    ("delegation-grant-id", "del_"),
    ("resource-id", "res_"),
    ("audit-log-id", "aud_"),
    ("event-id", "evt_"),
    ("approval-request-id", "apr_"),
    ("agent-run-id", "run_"),
]

YEAR_0001_9998 = (
    r"(?:000[1-9]|00[1-9][0-9]|0[1-9][0-9]{2}|[1-8][0-9]{3}"
    r"|9[0-8][0-9]{2}|99[0-8][0-9]|999[0-8])"
)
TIME_TAIL = r"(?:[01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9](?:\.[0-9]{1,9})?Z"
MONTH_DAY = r"(?:0[1-9]|1[0-2])-(?:0[1-9]|[12][0-9]|3[01])"
TIMESTAMP_PATTERN = (
    "^("
    + YEAR_0001_9998 + "-" + MONTH_DAY + "T" + TIME_TAIL
    + "|9999-(?:0[1-9]|1[0-1])-(?:0[1-9]|[12][0-9]|3[01])T" + TIME_TAIL
    + "|9999-12-(?:0[1-9]|[12][0-9])T" + TIME_TAIL
    + "|9999-12-30T(?:[01][0-9]|2[0-1]):[0-5][0-9]:[0-5][0-9](?:\\.[0-9]{1,9})?Z"
    + "|9999-12-30T22:00:00(?:\\.[0-9]{1,9})?Z"
    + ")$"
)

CAPABILITY_PATTERN = r"^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$"
SLUG_PATTERN = r"^[a-z0-9]+(?:-[a-z0-9]+)*$"


def schema_id(name: str) -> str:
    return f"{BASE_ID}/{name}.schema.json"


def ref(name: str) -> dict:
    return {"$ref": schema_id(name)}


def nullable(name: str) -> dict:
    return {"anyOf": [ref(name), {"type": "null"}]}


def nullable_string() -> dict:
    return {"anyOf": [{"type": "string"}, {"type": "null"}]}


def obj(properties: dict, required: list[str]) -> dict:
    return {
        "type": "object",
        "additionalProperties": False,
        "required": required,
        "properties": properties,
    }


def leaf(name: str, title: str, **kwargs) -> dict:
    doc = {"$schema": DRAFT, "$id": schema_id(name), "title": title}
    doc.update(kwargs)
    return doc


def strict_string(name: str, pattern: str, length: int, title: str) -> dict:
    return leaf(
        name, title,
        type="string",
        pattern=pattern,
        minLength=length,
        maxLength=length,
    )


def build_schemas() -> dict[str, dict]:
    schemas: dict[str, dict] = {}

    schemas["utc-timestamp"] = leaf(
        "utc-timestamp",
        "UtcTimestamp",
        description="Canonical RFC 3339 UTC timestamp ending in Z within the jiff representable range.",
        type="string",
        format="date-time",
        pattern=TIMESTAMP_PATTERN,
        minLength=20,
        maxLength=30,
    )
    schemas["uuid-string"] = leaf(
        "uuid-string",
        "UuidString",
        type="string",
        pattern=r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$",
        minLength=36,
        maxLength=36,
    )
    schemas["capability-id"] = leaf(
        "capability-id",
        "CapabilityId",
        type="string",
        pattern=CAPABILITY_PATTERN,
        minLength=1,
        maxLength=128,
    )
    schemas["slug"] = leaf(
        "slug",
        "Slug",
        type="string",
        pattern=SLUG_PATTERN,
        minLength=1,
        maxLength=64,
    )
    schemas["event-type"] = leaf(
        "event-type",
        "EventType",
        type="string",
        pattern=r"^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$",
        minLength=1,
        maxLength=128,
    )
    schemas["resource-kind"] = leaf(
        "resource-kind",
        "ResourceKind",
        type="string",
        pattern=r"^[a-z][a-z0-9_]*$",
        minLength=1,
        maxLength=64,
    )
    schemas["reason-code"] = leaf(
        "reason-code",
        "ReasonCode",
        type="string",
        pattern=r"^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$",
        minLength=1,
        maxLength=128,
    )

    for name, prefix in SINGLE_PREFIX_TYPES:
        schemas[name] = strict_string(
            name, f"^{prefix}{UUIDV7}$", 40, name.replace("-", " ").title().replace(" ", "")
        )
    schemas["principal-id"] = strict_string(
        "principal-id", f"^(?:usr_|agt_|svc_){UUIDV7}$", 40, "PrincipalId"
    )

    any_prefix = "|".join(PREFIXES)
    schemas["event-payload"] = leaf(
        "event-payload",
        "EventPayload",
        **obj(
            {
                "entity_type": {
                    "type": "string",
                    "enum": [
                        "tenant", "organization", "principal", "credential", "space",
                        "membership", "space_policy", "space_configuration", "role",
                        "permission", "role_assignment", "delegation_grant", "resource",
                        "approval_request", "agent_run",
                    ],
                },
                "entity_id": {
                    "type": "string",
                    "pattern": f"^(?:{any_prefix})_{UUIDV7}$",
                    "minLength": 40,
                    "maxLength": 40,
                },
                "operation": {
                    "type": "string",
                    "enum": ["created", "updated", "deleted", "transitioned", "revoked"],
                },
            },
            ["entity_type", "entity_id", "operation"],
        ),
    )

    schemas["resource-scope"] = leaf(
        "resource-scope",
        "ResourceScope",
        oneOf=[
            obj(
                {
                    "kind": {"const": "tenant"},
                    "tenant_id": ref("tenant-id"),
                },
                ["kind", "tenant_id"],
            ),
            obj(
                {
                    "kind": {"const": "organization"},
                    "tenant_id": ref("tenant-id"),
                    "organization_id": ref("organization-id"),
                },
                ["kind", "tenant_id", "organization_id"],
            ),
            obj(
                {
                    "kind": {"const": "space"},
                    "tenant_id": ref("tenant-id"),
                    "organization_id": ref("organization-id"),
                    "space_id": ref("space-id"),
                },
                ["kind", "tenant_id", "organization_id", "space_id"],
            ),
        ],
    )

    schemas["resource-ref"] = leaf(
        "resource-ref",
        "ResourceRef",
        **obj(
            {
                "resource_id": ref("resource-id"),
                "scope": ref("resource-scope"),
            },
            ["resource_id", "scope"],
        ),
    )

    ts = ref("utc-timestamp")
    status_tenant = ["active", "suspended", "archived"]
    status_principal = ["active", "suspended", "revoked"]
    status_membership = ["invited", "active", "suspended", "left", "revoked"]
    principal_kinds = ["human", "agent", "service"]

    schemas["tenant"] = leaf(
        "tenant", "Tenant",
        **obj(
            {
                "id": ref("tenant-id"),
                "slug": ref("slug"),
                "name": {"type": "string"},
                "status": {"type": "string", "enum": status_tenant},
                "allow_self_registration": {"type": "boolean"},
                "created_at": ts,
                "updated_at": ts,
            },
            ["id", "slug", "name", "status", "allow_self_registration", "created_at", "updated_at"],
        ),
    )

    schemas["organization"] = leaf(
        "organization", "Organization",
        **obj(
            {
                "id": ref("organization-id"),
                "tenant_id": ref("tenant-id"),
                "organization_kind": {"type": "string", "enum": ["personal", "standard"]},
                "owner_principal_id": nullable("principal-id"),
                "slug": ref("slug"),
                "name": {"type": "string"},
                "status": {"type": "string", "enum": status_tenant},
                "created_at": ts,
                "updated_at": ts,
            },
            ["id", "tenant_id", "organization_kind", "slug", "name", "status", "created_at", "updated_at"],
        ),
    )
    schemas["organization"]["allOf"] = [
        {
            "if": {"properties": {"organization_kind": {"const": "personal"}}},
            "then": {
                "required": ["owner_principal_id"],
                "properties": {"owner_principal_id": ref("principal-id")},
            },
        },
    ]

    schemas["principal"] = leaf(
        "principal", "Principal",
        **obj(
            {
                "id": ref("principal-id"),
                "tenant_id": ref("tenant-id"),
                "kind": {"type": "string", "enum": principal_kinds},
                "email": nullable_string(),
                "display_name": {"type": "string"},
                "status": {"type": "string", "enum": status_principal},
                "created_at": ts,
                "updated_at": ts,
            },
            ["id", "tenant_id", "kind", "display_name", "status", "created_at", "updated_at"],
        ),
    )
    schemas["principal"]["allOf"] = [
        {
            "if": {"properties": {"kind": {"const": "human"}}},
            "then": {"properties": {"id": {"type": "string", "pattern": f"^usr_{UUIDV7}$"}}},
        },
        {
            "if": {"properties": {"kind": {"const": "agent"}}},
            "then": {"properties": {"id": {"type": "string", "pattern": f"^agt_{UUIDV7}$"}}},
        },
        {
            "if": {"properties": {"kind": {"const": "service"}}},
            "then": {"properties": {"id": {"type": "string", "pattern": f"^svc_{UUIDV7}$"}}},
        },
    ]

    schemas["credential"] = leaf(
        "credential", "Credential",
        **obj(
            {
                "id": ref("credential-id"),
                "tenant_id": ref("tenant-id"),
                "principal_id": ref("principal-id"),
                "credential_kind": {"type": "string", "enum": ["password", "api_token", "service_key"]},
                "status": {"type": "string", "enum": ["active", "revoked"]},
                "expires_at": nullable("utc-timestamp"),
                "revoked_at": nullable("utc-timestamp"),
                "created_at": ts,
            },
            ["id", "tenant_id", "principal_id", "credential_kind", "status", "created_at"],
        ),
    )

    schemas["organization-membership"] = leaf(
        "organization-membership", "OrganizationMembership",
        **obj(
            {
                "id": ref("membership-id"),
                "tenant_id": ref("tenant-id"),
                "organization_id": ref("organization-id"),
                "principal_id": ref("principal-id"),
                "member_role": {"type": "string", "enum": ["owner", "admin", "member"]},
                "status": {"type": "string", "enum": status_membership},
                "created_at": ts,
                "updated_at": ts,
            },
            ["id", "tenant_id", "organization_id", "principal_id", "member_role", "status", "created_at", "updated_at"],
        ),
    )

    schemas["space"] = leaf(
        "space", "Space",
        **obj(
            {
                "id": ref("space-id"),
                "tenant_id": ref("tenant-id"),
                "organization_id": ref("organization-id"),
                "slug": ref("slug"),
                "name": {"type": "string"},
                "visibility": {"type": "string", "enum": ["private", "organization", "public"]},
                "status": {"type": "string", "enum": ["active", "archived", "deleted"]},
                "created_at": ts,
                "updated_at": ts,
                "deleted_at": nullable("utc-timestamp"),
            },
            ["id", "tenant_id", "organization_id", "slug", "name", "visibility", "status", "created_at", "updated_at"],
        ),
    )

    schemas["space-membership"] = leaf(
        "space-membership", "SpaceMembership",
        **obj(
            {
                "id": ref("membership-id"),
                "tenant_id": ref("tenant-id"),
                "space_id": ref("space-id"),
                "organization_id": ref("organization-id"),
                "principal_id": ref("principal-id"),
                "status": {"type": "string", "enum": status_membership},
                "created_at": ts,
                "updated_at": ts,
            },
            ["id", "tenant_id", "space_id", "organization_id", "principal_id", "status", "created_at", "updated_at"],
        ),
    )

    schemas["space-policy"] = leaf(
        "space-policy", "SpacePolicy",
        **obj(
            {
                "id": ref("space-policy-id"),
                "tenant_id": ref("tenant-id"),
                "space_id": ref("space-id"),
                "effect": {"type": "string", "enum": ["allow", "deny", "require_approval"]},
                "principal_id": nullable("principal-id"),
                "principal_kind": {"anyOf": [{"type": "string", "enum": principal_kinds}, {"type": "null"}]},
                "capability_id": ref("capability-id"),
                "created_at": ts,
                "updated_at": ts,
            },
            ["id", "tenant_id", "space_id", "effect", "capability_id", "created_at", "updated_at"],
        ),
    )

    schemas["space-configuration"] = leaf(
        "space-configuration", "SpaceConfiguration",
        **obj(
            {
                "id": ref("space-config-id"),
                "tenant_id": ref("tenant-id"),
                "space_id": ref("space-id"),
                "version": {"type": "integer", "minimum": 1, "maximum": 4294967295},
                "require_approval_for_high_risk": {"type": "boolean"},
                "allow_agent_autonomy": {"type": "boolean"},
                "created_at": ts,
                "updated_at": ts,
            },
            ["id", "tenant_id", "space_id", "version", "require_approval_for_high_risk", "allow_agent_autonomy", "created_at", "updated_at"],
        ),
    )

    def scope_conditionals(scope_field: str) -> list[dict]:
        return [
            {
                "if": {"properties": {scope_field: {"const": "tenant"}}},
                "then": {
                    "properties": {
                        "organization_id": {"type": "null"},
                        "space_id": {"type": "null"},
                    }
                },
            },
            {
                "if": {"properties": {scope_field: {"const": "organization"}}},
                "then": {
                    "required": ["organization_id"],
                    "properties": {
                        "organization_id": ref("organization-id"),
                        "space_id": {"type": "null"},
                    },
                },
            },
            {
                "if": {"properties": {scope_field: {"const": "space"}}},
                "then": {
                    "required": ["organization_id", "space_id"],
                    "properties": {
                        "organization_id": ref("organization-id"),
                        "space_id": ref("space-id"),
                    },
                },
            },
        ]

    schemas["role"] = leaf(
        "role", "Role",
        **obj(
            {
                "id": ref("role-id"),
                "tenant_id": ref("tenant-id"),
                "scope_kind": {"type": "string", "enum": ["tenant", "organization", "space"]},
                "organization_id": nullable("organization-id"),
                "space_id": nullable("space-id"),
                "name": {"type": "string"},
                "description": nullable_string(),
                "created_at": ts,
                "updated_at": ts,
            },
            ["id", "tenant_id", "scope_kind", "name", "created_at", "updated_at"],
        ),
    )
    schemas["role"]["allOf"] = scope_conditionals("scope_kind")

    schemas["permission"] = leaf(
        "permission", "Permission",
        **obj(
            {
                "id": ref("permission-id"),
                "tenant_id": ref("tenant-id"),
                "capability_id": ref("capability-id"),
                "risk_level": {"type": "string", "enum": ["low", "medium", "high", "critical"]},
                "description": {"type": "string"},
                "created_at": ts,
                "updated_at": ts,
            },
            ["id", "tenant_id", "capability_id", "risk_level", "description", "created_at", "updated_at"],
        ),
    )

    schemas["principal-role-assignment"] = leaf(
        "principal-role-assignment", "PrincipalRoleAssignment",
        **obj(
            {
                "id": ref("role-assignment-id"),
                "tenant_id": ref("tenant-id"),
                "principal_id": ref("principal-id"),
                "role_id": ref("role-id"),
                "scope_kind": {"type": "string", "enum": ["tenant", "organization", "space"]},
                "organization_id": nullable("organization-id"),
                "space_id": nullable("space-id"),
                "created_at": ts,
            },
            ["id", "tenant_id", "principal_id", "role_id", "scope_kind", "created_at"],
        ),
    )
    schemas["principal-role-assignment"]["allOf"] = scope_conditionals("scope_kind")

    schemas["delegation-grant"] = leaf(
        "delegation-grant", "DelegationGrant",
        **obj(
            {
                "id": ref("delegation-grant-id"),
                "tenant_id": ref("tenant-id"),
                "delegator_principal_id": ref("principal-id"),
                "delegate_principal_id": ref("principal-id"),
                "capabilities": {
                    "type": "array",
                    "minItems": 1,
                    "items": ref("capability-id"),
                },
                "max_depth": {"type": "integer", "const": 1},
                "status": {"type": "string", "enum": ["active", "expired", "revoked"]},
                "expires_at": ref("utc-timestamp"),
                "created_at": ref("utc-timestamp"),
                "revoked_at": nullable("utc-timestamp"),
            },
            ["id", "tenant_id", "delegator_principal_id", "delegate_principal_id", "capabilities", "max_depth", "status", "expires_at", "created_at"],
        ),
    )

    schemas["resource"] = leaf(
        "resource", "Resource",
        **obj(
            {
                "id": ref("resource-id"),
                "tenant_id": ref("tenant-id"),
                "resource_kind": ref("resource-kind"),
                "resource_scope": {"type": "string", "enum": ["tenant", "organization", "space"]},
                "organization_id": nullable("organization-id"),
                "space_id": nullable("space-id"),
                "display_name": {"type": "string"},
                "status": {"type": "string", "enum": ["active", "archived", "deleted"]},
                "created_at": ts,
                "updated_at": ts,
            },
            ["id", "tenant_id", "resource_kind", "resource_scope", "display_name", "status", "created_at", "updated_at"],
        ),
    )
    schemas["resource"]["allOf"] = scope_conditionals("resource_scope")

    schemas["audit-log"] = leaf(
        "audit-log", "AuditLog",
        **obj(
            {
                "id": ref("audit-log-id"),
                "tenant_id": ref("tenant-id"),
                "occurred_at": ref("utc-timestamp"),
                "actor_principal_id": nullable("principal-id"),
                "delegated_by_principal_id": nullable("principal-id"),
                "action": {"type": "string"},
                "resource_kind": ref("resource-kind"),
                "resource_id": nullable("resource-id"),
                "decision": {"type": "string", "enum": ["allow", "deny", "require_approval"]},
                "reason_code": ref("reason-code"),
                "correlation_id": ref("uuid-string"),
                "event_id": nullable("event-id"),
            },
            ["id", "tenant_id", "occurred_at", "action", "resource_kind", "decision", "reason_code", "correlation_id"],
        ),
    )

    schemas["outbox-event"] = leaf(
        "outbox-event", "OutboxEvent",
        **obj(
            {
                "id": ref("event-id"),
                "tenant_id": ref("tenant-id"),
                "event_type": ref("event-type"),
                "event_version": {"type": "integer", "minimum": 1, "maximum": 4294967295},
                "correlation_id": ref("uuid-string"),
                "causation_id": nullable("uuid-string"),
                "hop_count": {"type": "integer", "minimum": 0, "maximum": 8},
                "actor_principal_id": nullable("principal-id"),
                "payload": ref("event-payload"),
                "status": {"type": "string", "enum": ["pending", "dispatched", "dead_letter"]},
                "attempts": {"type": "integer", "minimum": 0, "maximum": 4294967295},
                "available_at": ref("utc-timestamp"),
                "dispatched_at": nullable("utc-timestamp"),
                "created_at": ref("utc-timestamp"),
            },
            ["id", "tenant_id", "event_type", "event_version", "correlation_id", "hop_count", "payload", "status", "attempts", "available_at", "created_at"],
        ),
    )

    schemas["event-envelope"] = leaf(
        "event-envelope", "EventEnvelope",
        **obj(
            {
                "event_id": ref("event-id"),
                "event_type": ref("event-type"),
                "event_version": {"type": "integer", "minimum": 1, "maximum": 4294967295},
                "tenant_id": ref("tenant-id"),
                "correlation_id": ref("uuid-string"),
                "causation_id": nullable("uuid-string"),
                "hop_count": {"type": "integer", "minimum": 0, "maximum": 8},
                "actor_principal_id": nullable("principal-id"),
                "payload": ref("event-payload"),
                "occurred_at": ref("utc-timestamp"),
            },
            ["event_id", "event_type", "event_version", "tenant_id", "correlation_id", "hop_count", "payload", "occurred_at"],
        ),
    )

    schemas["approval-request"] = leaf(
        "approval-request", "ApprovalRequest",
        **obj(
            {
                "id": ref("approval-request-id"),
                "tenant_id": ref("tenant-id"),
                "space_id": nullable("space-id"),
                "requester_principal_id": ref("principal-id"),
                "capability_id": ref("capability-id"),
                "resource_id": nullable("resource-id"),
                "status": {"type": "string", "enum": ["pending", "approved", "rejected", "expired"]},
                "reason_code": ref("reason-code"),
                "correlation_id": ref("uuid-string"),
                "created_at": ref("utc-timestamp"),
                "decided_at": nullable("utc-timestamp"),
                "decided_by_principal_id": nullable("principal-id"),
            },
            ["id", "tenant_id", "requester_principal_id", "capability_id", "status", "reason_code", "correlation_id", "created_at"],
        ),
    )

    schemas["agent-run"] = leaf(
        "agent-run", "AgentRun",
        **obj(
            {
                "id": ref("agent-run-id"),
                "tenant_id": ref("tenant-id"),
                "space_id": ref("space-id"),
                "agent_principal_id": ref("principal-id"),
                "status": {
                    "type": "string",
                    "enum": [
                        "created", "queued", "running", "waiting_for_tool",
                        "waiting_for_approval", "paused", "completed", "failed",
                        "cancelled", "timed_out",
                    ],
                },
                "correlation_id": ref("uuid-string"),
                "created_at": ref("utc-timestamp"),
                "updated_at": ref("utc-timestamp"),
                "completed_at": nullable("utc-timestamp"),
            },
            ["id", "tenant_id", "space_id", "agent_principal_id", "status", "correlation_id", "created_at", "updated_at"],
        ),
    )

    schemas["auth-session-response"] = leaf(
        "auth-session-response", "AuthSessionResponse",
        description="Strict login and registration session response with bearer credential metadata.",
        **obj(
            {
                "access_token": {"type": "string", "minLength": 1},
                "token_type": {"type": "string", "const": "Bearer"},
                "expires_at": ref("utc-timestamp"),
                "principal": ref("principal"),
                "personal_organization": {
                    **ref("organization"),
                    "description": "Included when registration atomically creates the personal organization.",
                },
            },
            ["access_token", "token_type", "expires_at", "principal"],
        ),
    )

    schemas["system-tenant-create-response"] = leaf(
        "system-tenant-create-response", "SystemTenantCreateResponse",
        description="Strict system tenant provisioning response with optional admin and personal organization.",
        **obj(
            {
                "tenant": ref("tenant"),
                "personal_organization": {
                    **nullable("organization"),
                    "description": "Returned only when initial_admin is supplied; otherwise null.",
                },
                "initial_admin_principal": {
                    **nullable("principal"),
                    "description": "Returned only when initial_admin is supplied; otherwise null or omitted.",
                },
            },
            ["tenant", "personal_organization"],
        ),
    )

    return schemas


def main() -> None:
    SCHEMA_DIR.mkdir(parents=True, exist_ok=True)
    schemas = build_schemas()
    for existing in SCHEMA_DIR.glob("*.schema.json"):
        existing.unlink()
    for name in sorted(schemas):
        path = SCHEMA_DIR / f"{name}.schema.json"
        path.write_text(
            json.dumps(schemas[name], indent=2, ensure_ascii=True) + "\n",
            encoding="utf-8",
        )
    print(f"generated {len(schemas)} schemas in {SCHEMA_DIR}")


if __name__ == "__main__":
    main()
