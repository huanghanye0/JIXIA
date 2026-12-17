#!/usr/bin/env python3
"""Deterministic generator for JIXIA contract fixture corpora."""

from __future__ import annotations

import copy
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCHEMA_DIR = ROOT / "contracts" / "schemas" / "v1"
FIXTURE_DIR = ROOT / "contracts" / "fixtures"

U7 = "01900000-0000-7000-8000-"
ID = {
    "tenant": f"tnt_{U7}000000000101",
    "tenant_b": f"tnt_{U7}000000000201",
    "organization": f"org_{U7}000000000102",
    "human": f"usr_{U7}000000000103",
    "agent": f"agt_{U7}000000000104",
    "service": f"svc_{U7}000000000105",
    "credential": f"crd_{U7}000000000106",
    "space": f"spc_{U7}000000000107",
    "membership": f"mbr_{U7}000000000108",
    "policy": f"pol_{U7}000000000109",
    "config": f"cfg_{U7}00000000010a",
    "role": f"rol_{U7}00000000010b",
    "permission": f"prm_{U7}00000000010c",
    "assignment": f"asn_{U7}00000000010d",
    "delegation": f"del_{U7}00000000010e",
    "resource": f"res_{U7}00000000010f",
    "audit": f"aud_{U7}000000000110",
    "event": f"evt_{U7}000000000111",
    "approval": f"apr_{U7}000000000112",
    "run": f"run_{U7}000000000113",
    "correlation": f"{U7}0000000001ff",
    "causation": f"{U7}0000000002ff",
}
TS = "2026-01-01T00:00:00Z"
TS_FRACTION = "2026-01-01T00:00:00.123456789Z"
TS_LATER = "2027-01-01T00:00:00Z"

BASE = {
    "utc-timestamp": TS,
    "uuid-string": ID["correlation"],
    "capability-id": "space.content.read",
    "slug": "jixia-core",
    "event-type": "space.updated",
    "resource-kind": "document",
    "reason-code": "authz.explicit_deny",
    "tenant-id": ID["tenant"],
    "organization-id": ID["organization"],
    "principal-id": ID["human"],
    "credential-id": ID["credential"],
    "space-id": ID["space"],
    "membership-id": ID["membership"],
    "space-policy-id": ID["policy"],
    "space-config-id": ID["config"],
    "role-id": ID["role"],
    "permission-id": ID["permission"],
    "role-assignment-id": ID["assignment"],
    "delegation-grant-id": ID["delegation"],
    "resource-id": ID["resource"],
    "audit-log-id": ID["audit"],
    "event-id": ID["event"],
    "approval-request-id": ID["approval"],
    "agent-run-id": ID["run"],
    "event-payload": {
        "entity_type": "space",
        "entity_id": ID["space"],
        "operation": "updated",
    },
    "resource-scope": {
        "kind": "space",
        "tenant_id": ID["tenant"],
        "organization_id": ID["organization"],
        "space_id": ID["space"],
    },
    "resource-ref": {
        "resource_id": ID["resource"],
        "scope": {
            "kind": "space",
            "tenant_id": ID["tenant"],
            "organization_id": ID["organization"],
            "space_id": ID["space"],
        },
    },
    "tenant": {
        "id": ID["tenant"],
        "slug": "jixia-core",
        "name": "JIXIA Core",
        "status": "active",
        "allow_self_registration": False,
        "created_at": TS,
        "updated_at": TS,
    },
    "organization": {
        "id": ID["organization"],
        "tenant_id": ID["tenant"],
        "organization_kind": "personal",
        "owner_principal_id": ID["human"],
        "slug": "personal-alice",
        "name": "Alice Personal",
        "status": "active",
        "created_at": TS,
        "updated_at": TS,
    },
    "principal": {
        "id": ID["human"],
        "tenant_id": ID["tenant"],
        "kind": "human",
        "email": "alice@example.com",
        "display_name": "Alice",
        "status": "active",
        "created_at": TS,
        "updated_at": TS,
    },
    "credential": {
        "id": ID["credential"],
        "tenant_id": ID["tenant"],
        "principal_id": ID["human"],
        "credential_kind": "password",
        "status": "active",
        "expires_at": TS_LATER,
        "revoked_at": None,
        "created_at": TS,
    },
    "organization-membership": {
        "id": ID["membership"],
        "tenant_id": ID["tenant"],
        "organization_id": ID["organization"],
        "principal_id": ID["human"],
        "member_role": "owner",
        "status": "active",
        "created_at": TS,
        "updated_at": TS,
    },
    "space": {
        "id": ID["space"],
        "tenant_id": ID["tenant"],
        "organization_id": ID["organization"],
        "slug": "core-space",
        "name": "Core Space",
        "visibility": "organization",
        "status": "active",
        "created_at": TS,
        "updated_at": TS,
        "deleted_at": None,
    },
    "space-membership": {
        "id": ID["membership"],
        "tenant_id": ID["tenant"],
        "space_id": ID["space"],
        "organization_id": ID["organization"],
        "principal_id": ID["human"],
        "status": "active",
        "created_at": TS,
        "updated_at": TS,
    },
    "space-policy": {
        "id": ID["policy"],
        "tenant_id": ID["tenant"],
        "space_id": ID["space"],
        "effect": "require_approval",
        "principal_id": ID["agent"],
        "principal_kind": "agent",
        "capability_id": "space.content.read",
        "created_at": TS,
        "updated_at": TS,
    },
    "space-configuration": {
        "id": ID["config"],
        "tenant_id": ID["tenant"],
        "space_id": ID["space"],
        "version": 1,
        "require_approval_for_high_risk": True,
        "allow_agent_autonomy": False,
        "created_at": TS,
        "updated_at": TS,
    },
    "role": {
        "id": ID["role"],
        "tenant_id": ID["tenant"],
        "scope_kind": "space",
        "organization_id": ID["organization"],
        "space_id": ID["space"],
        "name": "Space Reader",
        "description": "Read-only space role",
        "created_at": TS,
        "updated_at": TS,
    },
    "permission": {
        "id": ID["permission"],
        "tenant_id": ID["tenant"],
        "capability_id": "space.content.read",
        "risk_level": "low",
        "description": "Read space content",
        "created_at": TS,
        "updated_at": TS,
    },
    "principal-role-assignment": {
        "id": ID["assignment"],
        "tenant_id": ID["tenant"],
        "principal_id": ID["human"],
        "role_id": ID["role"],
        "scope_kind": "organization",
        "organization_id": ID["organization"],
        "space_id": None,
        "created_at": TS,
    },
    "delegation-grant": {
        "id": ID["delegation"],
        "tenant_id": ID["tenant"],
        "delegator_principal_id": ID["human"],
        "delegate_principal_id": ID["agent"],
        "capabilities": ["space.content.read"],
        "max_depth": 1,
        "status": "active",
        "expires_at": TS_LATER,
        "created_at": TS,
        "revoked_at": None,
    },
    "resource": {
        "id": ID["resource"],
        "tenant_id": ID["tenant"],
        "resource_kind": "document",
        "resource_scope": "space",
        "organization_id": ID["organization"],
        "space_id": ID["space"],
        "display_name": "Design Document",
        "status": "active",
        "created_at": TS,
        "updated_at": TS,
    },
    "audit-log": {
        "id": ID["audit"],
        "tenant_id": ID["tenant"],
        "occurred_at": TS,
        "actor_principal_id": ID["human"],
        "delegated_by_principal_id": None,
        "action": "space.updated",
        "resource_kind": "document",
        "resource_id": ID["resource"],
        "decision": "allow",
        "reason_code": "authz.allow",
        "correlation_id": ID["correlation"],
        "event_id": ID["event"],
    },
    "outbox-event": {
        "id": ID["event"],
        "tenant_id": ID["tenant"],
        "event_type": "space.updated",
        "event_version": 1,
        "correlation_id": ID["correlation"],
        "causation_id": None,
        "hop_count": 0,
        "actor_principal_id": ID["human"],
        "payload": {
            "entity_type": "space",
            "entity_id": ID["space"],
            "operation": "updated",
        },
        "status": "pending",
        "attempts": 0,
        "available_at": TS,
        "dispatched_at": None,
        "created_at": TS,
    },
    "event-envelope": {
        "event_id": ID["event"],
        "event_type": "space.updated",
        "event_version": 1,
        "tenant_id": ID["tenant"],
        "correlation_id": ID["correlation"],
        "causation_id": None,
        "hop_count": 0,
        "actor_principal_id": ID["human"],
        "payload": {
            "entity_type": "space",
            "entity_id": ID["space"],
            "operation": "updated",
        },
        "occurred_at": TS,
    },
    "approval-request": {
        "id": ID["approval"],
        "tenant_id": ID["tenant"],
        "space_id": ID["space"],
        "requester_principal_id": ID["agent"],
        "capability_id": "space.content.publish",
        "resource_id": ID["resource"],
        "status": "pending",
        "reason_code": "authz.require_approval",
        "correlation_id": ID["correlation"],
        "created_at": TS,
        "decided_at": None,
        "decided_by_principal_id": None,
    },
    "agent-run": {
        "id": ID["run"],
        "tenant_id": ID["tenant"],
        "space_id": ID["space"],
        "agent_principal_id": ID["agent"],
        "status": "running",
        "correlation_id": ID["correlation"],
        "created_at": TS,
        "updated_at": TS,
        "completed_at": None,
    },
}

BASE["auth-session-response"] = {
    "access_token": "jixia-session-token-example",
    "token_type": "Bearer",
    "expires_at": TS_LATER,
    "principal": copy.deepcopy(BASE["principal"]),
}

BASE["system-tenant-create-response"] = {
    "tenant": copy.deepcopy(BASE["tenant"]),
    "personal_organization": None,
    "initial_admin_principal": None,
}

DTO_SCHEMAS = [
    "tenant", "organization", "principal", "credential", "organization-membership",
    "space", "space-membership", "space-policy", "space-configuration", "role",
    "permission", "principal-role-assignment", "delegation-grant", "resource",
    "audit-log", "outbox-event", "event-envelope", "approval-request", "agent-run",
    "auth-session-response", "system-tenant-create-response",
]

ID_SCHEMAS = [
    "tenant-id", "organization-id", "principal-id", "credential-id", "space-id",
    "membership-id", "space-policy-id", "space-config-id", "role-id", "permission-id",
    "role-assignment-id", "delegation-grant-id", "resource-id", "audit-log-id",
    "event-id", "approval-request-id", "agent-run-id",
]

PREFIXES = {
    "tenant-id": "tnt_", "organization-id": "org_", "principal-id": "usr_",
    "credential-id": "crd_", "space-id": "spc_", "membership-id": "mbr_",
    "space-policy-id": "pol_", "space-config-id": "cfg_", "role-id": "rol_",
    "permission-id": "prm_", "role-assignment-id": "asn_",
    "delegation-grant-id": "del_", "resource-id": "res_", "audit-log-id": "aud_",
    "event-id": "evt_", "approval-request-id": "apr_", "agent-run-id": "run_",
}

WHITESPACE = [" ", "\t", "\n", "\r", "\u200b"]

VALID_TIMESTAMPS = [
    "0001-01-01T00:00:00Z",
    "1970-01-01T00:00:00Z",
    "2024-02-29T23:59:59Z",
    "2026-01-01T00:00:00.5Z",
    "2026-01-01T00:00:00.123456789Z",
    "9999-12-30T21:59:59Z",
    "9999-12-30T22:00:00Z",
    "9999-12-30T22:00:00.999999999Z",
]

INVALID_TIMESTAMPS = [
    "9999-12-31T23:59:59.999999999Z",
    "9999-12-31T00:00:00Z",
    "9999-12-30T22:00:01Z",
    "10000-01-01T00:00:00Z",
    "0000-01-01T00:00:00Z",
    "2026-01-01T00:00:00+08:00",
    "2026-01-01T00:00:00+00:00",
    "2026-01-01T00:00:00-05:00",
    "2026-01-01T00:00:00z",
    "2026-01-01t00:00:00Z",
    "2026-01-01T00:00:00",
    "2026-01-01 00:00:00Z",
    "2023-12-31T23:59:60Z",
    "2026-13-01T00:00:00Z",
    "2026-00-01T00:00:00Z",
    "2026-01-00T00:00:00Z",
    "2026-01-32T00:00:00Z",
    "2023-02-29T00:00:00Z",
    "2100-02-29T00:00:00Z",
    "2024-04-31T00:00:00Z",
    "2026-01-01T24:00:00Z",
    "2026-01-01T00:60:00Z",
    "2026-01-01T00:00:60Z",
    "2026-01-01T00:00:00.1234567890Z",
    "2026-01-01T00:00:00.Z",
    "2026-1-01T00:00:00Z",
    "26-01-01T00:00:00Z",
    "2026-01-01T00:00Z",
    " 2026-01-01T00:00:00Z",
    "2026-01-01T00:00:00Z ",
    "2026-01-01T00:00:00Z\n",
    "\t2026-01-01T00:00:00Z",
    "\u200b2026-01-01T00:00:00Z",
    "",
]

ENUM_WHITESPACE_TARGETS = {
    "tenant": ["status"],
    "organization": ["organization_kind", "status"],
    "principal": ["kind", "status"],
    "credential": ["credential_kind", "status"],
    "organization-membership": ["member_role", "status"],
    "space": ["visibility", "status"],
    "space-membership": ["status"],
    "space-policy": ["effect"],
    "role": ["scope_kind"],
    "permission": ["risk_level"],
    "principal-role-assignment": ["scope_kind"],
    "delegation-grant": ["status"],
    "resource": ["resource_scope", "status"],
    "audit-log": ["decision"],
    "outbox-event": ["status"],
    "agent-run": ["status"],
    "approval-request": ["status"],
    "event-payload": ["entity_type", "operation"],
}


def ts_field_names(schema_name: str) -> list[str]:
    mapping = {
        "tenant": ["created_at", "updated_at"],
        "organization": ["created_at", "updated_at"],
        "principal": ["created_at", "updated_at"],
        "credential": ["expires_at", "revoked_at", "created_at"],
        "organization-membership": ["created_at", "updated_at"],
        "space": ["created_at", "updated_at", "deleted_at"],
        "space-membership": ["created_at", "updated_at"],
        "space-policy": ["created_at", "updated_at"],
        "space-configuration": ["created_at", "updated_at"],
        "role": ["created_at", "updated_at"],
        "permission": ["created_at", "updated_at"],
        "principal-role-assignment": ["created_at"],
        "delegation-grant": ["expires_at", "created_at", "revoked_at"],
        "resource": ["created_at", "updated_at"],
        "audit-log": ["occurred_at"],
        "outbox-event": ["available_at", "dispatched_at", "created_at"],
        "event-envelope": ["occurred_at"],
        "approval-request": ["created_at", "decided_at"],
        "agent-run": ["created_at", "updated_at", "completed_at"],
        "auth-session-response": ["expires_at"],
    }
    return mapping.get(schema_name, [])


class CaseCollector:
    def __init__(self) -> None:
        self.cases: list[dict] = []

    def add(self, schema: str, description: str, value, expected: bool) -> None:
        self.cases.append(
            {
                "id": f"case-{len(self.cases) + 1:05d}",
                "schema": schema,
                "description": description,
                "value": value,
                "expected": "accept" if expected else "reject",
            }
        )


def add_common(c: CaseCollector, schema: str, base) -> None:
    c.add(schema, "valid baseline", base, True)


def generate_timestamp_cases(c: CaseCollector) -> None:
    for value in VALID_TIMESTAMPS:
        c.add("utc-timestamp", f"valid timestamp {value}", value, True)
    for value in INVALID_TIMESTAMPS:
        c.add("utc-timestamp", f"invalid timestamp {value!r}", value, False)
    for value in [123, True, None, [], {}]:
        c.add("utc-timestamp", "non-string timestamp", value, False)


def generate_id_cases(c: CaseCollector) -> None:
    for schema in ID_SCHEMAS:
        base = BASE[schema]
        add_common(c, schema, base)
        c.add(schema, "uppercase uuid rejected", base.upper(), False)
        c.add(schema, "uuid v4 rejected", "x_" + "01900000-0000-4000-8000-000000000001", False)
        prefix = PREFIXES[schema]
        base_uuid = base[4:]
        v6 = base_uuid[:14] + "6" + base_uuid[15:]
        wrong_variant = base_uuid[:19] + "c" + base_uuid[20:]
        variant_zero = base_uuid[:19] + "0" + base_uuid[20:]
        c.add(schema, "uuid v6 rejected", prefix + v6, False)
        c.add(schema, "non rfc variant c rejected", prefix + wrong_variant, False)
        c.add(schema, "non rfc variant 0 rejected", prefix + variant_zero, False)
        c.add(schema, "missing prefix rejected", base_uuid, False)
        c.add(schema, "unknown prefix rejected", "zzz_" + base_uuid, False)
        other_prefix = "tnt_" if prefix != "tnt_" else "org_"
        c.add(schema, "wrong prefix rejected", other_prefix + base_uuid, False)
        for ws in WHITESPACE:
            c.add(schema, f"leading whitespace {ws!r} rejected", ws + base, False)
            c.add(schema, f"trailing whitespace {ws!r} rejected", base + ws, False)
        c.add(schema, "short identifier rejected", prefix + base_uuid[:-1], False)
        c.add(schema, "non-string identifier rejected", 123, False)
        # alternate valid v7 with letters and variant b
        alt = prefix + "0190abcd-ef12-7abc-bdef-0123456789ab"
        c.add(schema, "valid alternate v7 accepted", alt, True)


def generate_primitive_cases(c: CaseCollector) -> None:
    for schema, base in BASE.items():
        if not isinstance(base, str) or schema in ID_SCHEMAS or schema == "utc-timestamp":
            continue
        add_common(c, schema, base)
        for ws in WHITESPACE:
            c.add(schema, f"leading whitespace {ws!r} rejected", ws + base, False)
            c.add(schema, f"trailing whitespace {ws!r} rejected", base + ws, False)
        c.add(schema, "uppercase rejected", base.upper(), False)
        c.add(schema, "non-string rejected", 42, False)
        c.add(schema, "empty rejected", "", False)
        c.add(schema, "null rejected", None, False)

    # capability-id
    for value in ["a.b.c", "space.content.read", "a1.b_2.c3_d"]:
        c.add("capability-id", f"valid capability {value}", value, True)
    for value in ["space.read", "space.content", "Space.content.read", "space..read",
                  "space.content.read.extra", "1space.content.read", "space.1content.read",
                  "space.content.1read", "space.content-read", "a" * 129]:
        c.add("capability-id", f"invalid capability {value!r}", value, False)

    # slug
    for value in ["a", "jixia-core", "team-42", "a-1-b"]:
        c.add("slug", f"valid slug {value}", value, True)
    for value in ["-abc", "abc-", "ab--c", "Abc", "a_b", "a.b", "a" * 65]:
        c.add("slug", f"invalid slug {value!r}", value, False)

    # event-type
    for value in ["space.updated", "tenant.created"]:
        c.add("event-type", f"valid event type {value}", value, True)
    for value in ["space", "space.updated.v1", "Space.updated", "space..updated", "space.1updated"]:
        c.add("event-type", f"invalid event type {value!r}", value, False)

    # resource-kind
    for value in ["document", "space_policy", "a1"]:
        c.add("resource-kind", f"valid resource kind {value}", value, True)
    for value in ["Document", "1document", "doc-ument", "doc.ument", "a" * 65]:
        c.add("resource-kind", f"invalid resource kind {value!r}", value, False)

    # reason-code
    for value in ["authz.allow", "authz.explicit_deny", "policy.v1.rejected", "denied"]:
        c.add("reason-code", f"valid reason code {value}", value, True)
    for value in ["Authz.allow", "authz..allow", ".allow", "authz.", "authz.1allow", "a" * 129]:
        c.add("reason-code", f"invalid reason code {value!r}", value, False)

    # uuid-string
    c.add("uuid-string", "valid v7 uuid string", ID["correlation"], True)
    c.add("uuid-string", "valid v4 uuid string accepted as generic uuid", "01900000-0000-4000-8000-000000000001", True)
    for value in ["01900000-0000-7000-8000-00000000000", "01900000-0000-7000-8000-00000000000z",
                  "019000000000-7000-8000-000000000001", ID["correlation"].upper(),
                  " " + ID["correlation"], ID["correlation"] + "\n", "tnt_" + ID["correlation"]]:
        c.add("uuid-string", f"invalid uuid string {value!r}", value, False)


def generate_event_payload_cases(c: CaseCollector) -> None:
    base = BASE["event-payload"]
    add_common(c, "event-payload", base)
    for field in ["entity_type", "entity_id", "operation"]:
        mutated = copy.deepcopy(base)
        del mutated[field]
        c.add("event-payload", f"missing {field}", mutated, False)
    for field, wrong in [("entity_type", "spaces"), ("entity_type", " space"),
                         ("entity_type", "SPACE"), ("operation", "changed"),
                         ("operation", "updated "), ("entity_id", ID["human"] + " "),
                         ("entity_id", "bad_id"), ("entity_type", None), ("entity_id", 5)]:
        mutated = copy.deepcopy(base)
        mutated[field] = wrong
        c.add("event-payload", f"invalid {field}={wrong!r}", mutated, False)
    extra = copy.deepcopy(base)
    extra["extra"] = "nope"
    c.add("event-payload", "unknown field", extra, False)
    for entity_type in ["tenant", "organization", "principal", "credential", "space",
                        "membership", "space_policy", "space_configuration", "role",
                        "permission", "role_assignment", "delegation_grant", "resource",
                        "approval_request", "agent_run"]:
        mutated = copy.deepcopy(base)
        mutated["entity_type"] = entity_type
        c.add("event-payload", f"valid entity type {entity_type}", mutated, True)
    for operation in ["created", "updated", "deleted", "transitioned", "revoked"]:
        mutated = copy.deepcopy(base)
        mutated["operation"] = operation
        c.add("event-payload", f"valid operation {operation}", mutated, True)


def generate_resource_scope_cases(c: CaseCollector) -> None:
    tenant_scope = {"kind": "tenant", "tenant_id": ID["tenant"]}
    org_scope = {"kind": "organization", "tenant_id": ID["tenant"], "organization_id": ID["organization"]}
    space_scope = BASE["resource-scope"]
    for scope in [tenant_scope, org_scope, space_scope]:
        c.add("resource-scope", f"valid {scope['kind']} scope", scope, True)
    c.add("resource-scope", "tenant scope with organization", {**tenant_scope, "organization_id": ID["organization"]}, False)
    c.add("resource-scope", "tenant scope with space", {**tenant_scope, "space_id": ID["space"]}, False)
    c.add("resource-scope", "organization scope with space", {**org_scope, "space_id": ID["space"]}, False)
    c.add("resource-scope", "organization missing organization_id", {"kind": "organization", "tenant_id": ID["tenant"]}, False)
    c.add("resource-scope", "space missing organization_id", {"kind": "space", "tenant_id": ID["tenant"], "space_id": ID["space"]}, False)
    c.add("resource-scope", "space missing space_id", {"kind": "space", "tenant_id": ID["tenant"], "organization_id": ID["organization"]}, False)
    c.add("resource-scope", "tenant missing tenant_id", {"kind": "tenant"}, False)
    c.add("resource-scope", "missing kind", {"tenant_id": ID["tenant"]}, False)
    c.add("resource-scope", "invalid kind", {"kind": "workspace", "tenant_id": ID["tenant"]}, False)
    c.add("resource-scope", "numeric kind", {"kind": 1, "tenant_id": ID["tenant"]}, False)
    c.add("resource-scope", "unknown extra field", {**space_scope, "extra": True}, False)
    c.add("resource-scope", "wrong tenant id prefix", {"kind": "tenant", "tenant_id": ID["organization"]}, False)
    c.add("resource-scope", "whitespace tenant id", {"kind": "tenant", "tenant_id": ID["tenant"] + " "}, False)
    c.add("resource-scope", "non-object scope", ["tenant", ID["tenant"]], False)
    c.add("resource-scope", "null scope", None, False)
    c.add("resource-scope", "invalid organization id uuid", {**org_scope, "organization_id": "org_123"}, False)
    c.add("resource-scope", "invalid space id uuid", {**space_scope, "space_id": "spc_123"}, False)

    ref = BASE["resource-ref"]
    c.add("resource-ref", "valid resource ref", ref, True)
    c.add("resource-ref", "missing resource_id", {"scope": ref["scope"]}, False)
    c.add("resource-ref", "missing scope", {"resource_id": ref["resource_id"]}, False)
    c.add("resource-ref", "unknown field", {**ref, "extra": 1}, False)
    c.add("resource-ref", "invalid resource id", {**ref, "resource_id": "spc_" + ID["space"][4:]}, False)
    c.add("resource-ref", "scope cross variant field", {**ref, "scope": {"kind": "tenant", "tenant_id": ID["tenant"], "space_id": ID["space"]}}, False)
    c.add("resource-ref", "null scope", {**ref, "scope": None}, False)
    for name in ["resource-scope", "resource-ref"]:
        c.add(name, "array instead of object", [], False)
        c.add(name, "string instead of object", "scope", False)


def omission_subject(schema: str, base: dict) -> dict:
    subject = copy.deepcopy(base)
    if schema == "organization":
        subject["organization_kind"] = "standard"
        subject["owner_principal_id"] = None
    elif schema in ("role", "principal-role-assignment"):
        subject["scope_kind"] = "tenant"
        subject["organization_id"] = None
        subject["space_id"] = None
    elif schema == "resource":
        subject["resource_scope"] = "tenant"
        subject["organization_id"] = None
        subject["space_id"] = None
    return subject


def generate_dto_cases(c: CaseCollector, schema: str, schema_doc: dict) -> None:
    base = BASE[schema]
    add_common(c, schema, base)
    props = schema_doc["properties"]
    required = schema_doc["required"]

    optional_fields = [field for field in props if field not in required]
    if optional_fields:
        subject = omission_subject(schema, base)
        omitted_all = copy.deepcopy(subject)
        for field in optional_fields:
            omitted_all.pop(field, None)
        c.add(schema, "all optional fields omitted accepted", omitted_all, True)
        for field in optional_fields:
            omitted_one = copy.deepcopy(subject)
            omitted_one.pop(field, None)
            c.add(schema, f"optional field {field} omitted accepted", omitted_one, True)

    for field in required:
        mutated = copy.deepcopy(base)
        del mutated[field]
        c.add(schema, f"missing required field {field}", mutated, False)

    for field, prop_doc in props.items():
        # wrong type for every property
        if "anyOf" in prop_doc or prop_doc.get("type") not in ("string", "integer", "boolean", "array"):
            wrong = 12345
        elif prop_doc.get("type") == "string":
            wrong = 12345
        elif prop_doc.get("type") == "integer":
            wrong = "1"
        elif prop_doc.get("type") == "boolean":
            wrong = 1
        elif prop_doc.get("type") == "array":
            wrong = "not-an-array"
        else:
            wrong = 12345
        mutated = copy.deepcopy(base)
        mutated[field] = wrong
        c.add(schema, f"wrong type for {field}", mutated, False)

        # optional nullable set to null is accepted unless a scope invariant forbids it
        scope_conditional = schema in ("role", "principal-role-assignment", "resource") and field in ("organization_id", "space_id")
        if "anyOf" in prop_doc and field not in required and not scope_conditional:
            mutated = omission_subject(schema, base)
            mutated[field] = None
            c.add(schema, f"nullable optional {field} set to null accepted", mutated, True)

    extra = copy.deepcopy(base)
    extra["unknown_field"] = "forbidden"
    c.add(schema, "unknown field rejected", extra, False)

    # enum fields: whitespace, uppercase, invalid
    for field in ENUM_WHITESPACE_TARGETS.get(schema, []):
        base_value = base[field]
        for ws in WHITESPACE:
            mutated = copy.deepcopy(base)
            mutated[field] = base_value + ws
            c.add(schema, f"enum {field} trailing whitespace rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated[field] = "invalid_value"
        c.add(schema, f"enum {field} invalid rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated[field] = base_value.upper()
        c.add(schema, f"enum {field} uppercase rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated[field] = None
        c.add(schema, f"enum {field} null rejected", mutated, False)

    # string property whitespace for ID fields and slug/capability based on field schema
    for field, prop_doc in props.items():
        ref_name = prop_doc.get("$ref", "").rsplit("/", 1)[-1].replace(".schema.json", "")
        if ref_name in ID_SCHEMAS and isinstance(base.get(field), str):
            for ws in [" ", "\n"]:
                mutated = copy.deepcopy(base)
                mutated[field] = base[field] + ws
                c.add(schema, f"id field {field} whitespace rejected", mutated, False)
            mutated = copy.deepcopy(base)
            mutated[field] = "tnt_01900000-0000-4000-8000-000000000001"
            c.add(schema, f"id field {field} v4 rejected", mutated, False)
            mutated = copy.deepcopy(base)
            other = "org_" if not base[field].startswith("org_") else "tnt_"
            mutated[field] = other + base[field][4:]
            c.add(schema, f"id field {field} wrong prefix rejected", mutated, False)
        if ref_name == "slug" and isinstance(base.get(field), str):
            mutated = copy.deepcopy(base)
            mutated[field] = base[field] + "-"
            c.add(schema, f"slug field {field} trailing hyphen rejected", mutated, False)
        if ref_name in ("capability-id", "event-type", "resource-kind", "reason-code", "uuid-string") and isinstance(base.get(field), str):
            mutated = copy.deepcopy(base)
            mutated[field] = base[field] + " "
            c.add(schema, f"string field {field} whitespace rejected", mutated, False)

    # timestamp boundaries for timestamp fields
    for field in ts_field_names(schema):
        if field in props and base.get(field) is not None:
            for ts in [VALID_TIMESTAMPS[0], VALID_TIMESTAMPS[-1]]:
                mutated = copy.deepcopy(base)
                mutated[field] = ts
                c.add(schema, f"valid timestamp boundary in {field}", mutated, True)
            for ts in ["2026-01-01T00:00:00+08:00", "2026-01-01T00:00:00z",
                       "10000-01-01T00:00:00Z", "2023-02-29T00:00:00Z",
                       "9999-12-31T23:59:59.999999999Z"]:
                mutated = copy.deepcopy(base)
                mutated[field] = ts
                c.add(schema, f"invalid timestamp in {field}", mutated, False)

    # schema-specific boundary and cross-field rules
    if schema == "principal":
        for kind, prefix in [("human", "usr_"), ("agent", "agt_"), ("service", "svc_")]:
            mutated = copy.deepcopy(base)
            mutated["kind"] = kind
            mutated["id"] = prefix + ID["human"][4:]
            c.add(schema, f"principal id matches kind {kind}", mutated, True)
        for kind in ["human", "agent", "service"]:
            mutated = copy.deepcopy(base)
            mutated["kind"] = kind
            mutated["id"] = ID["human"] if kind != "human" else ID["agent"]
            c.add(schema, f"principal id kind mismatch for {kind}", mutated, False)
    elif schema in ("role", "principal-role-assignment"):
        scope_field = "scope_kind"
        for scope, org, space in [
            ("tenant", None, None),
            ("organization", ID["organization"], None),
            ("space", ID["organization"], ID["space"]),
        ]:
            mutated = copy.deepcopy(base)
            mutated[scope_field] = scope
            mutated["organization_id"] = org
            mutated["space_id"] = space
            c.add(schema, f"valid scope consistency {scope}", mutated, True)
        # tenant scope with org present
        mutated = copy.deepcopy(base)
        mutated[scope_field] = "tenant"
        mutated["organization_id"] = ID["organization"]
        mutated["space_id"] = None
        c.add(schema, "tenant scope with organization_id rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated[scope_field] = "tenant"
        mutated["organization_id"] = None
        mutated["space_id"] = ID["space"]
        c.add(schema, "tenant scope with space_id rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated[scope_field] = "organization"
        mutated["organization_id"] = None
        mutated["space_id"] = None
        c.add(schema, "organization scope missing organization_id rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated[scope_field] = "organization"
        mutated["organization_id"] = ID["organization"]
        mutated["space_id"] = ID["space"]
        c.add(schema, "organization scope with space_id rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated[scope_field] = "space"
        mutated["organization_id"] = ID["organization"]
        mutated["space_id"] = None
        c.add(schema, "space scope missing space_id rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated[scope_field] = "space"
        mutated["organization_id"] = None
        mutated["space_id"] = ID["space"]
        c.add(schema, "space scope missing organization_id rejected", mutated, False)
    elif schema == "resource":
        for scope, org, space in [
            ("tenant", None, None),
            ("organization", ID["organization"], None),
            ("space", ID["organization"], ID["space"]),
        ]:
            mutated = copy.deepcopy(base)
            mutated["resource_scope"] = scope
            mutated["organization_id"] = org
            mutated["space_id"] = space
            c.add(schema, f"valid resource scope consistency {scope}", mutated, True)
        mutated = copy.deepcopy(base)
        mutated["resource_scope"] = "tenant"
        mutated["organization_id"] = ID["organization"]
        mutated["space_id"] = None
        c.add(schema, "tenant resource scope with organization_id rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated["resource_scope"] = "space"
        mutated["space_id"] = None
        c.add(schema, "space resource scope missing space_id rejected", mutated, False)
    elif schema == "space-configuration":
        for version, ok in [(0, False), (1, True), (2, True), (-1, False), (4294967296, False)]:
            mutated = copy.deepcopy(base)
            mutated["version"] = version
            c.add(schema, f"version boundary {version}", mutated, ok)
    elif schema == "delegation-grant":
        for max_depth, ok in [(0, False), (1, True), (2, False), (-1, False)]:
            mutated = copy.deepcopy(base)
            mutated["max_depth"] = max_depth
            c.add(schema, f"max_depth boundary {max_depth}", mutated, ok)
        mutated = copy.deepcopy(base)
        mutated["capabilities"] = []
        c.add(schema, "empty capabilities rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated["capabilities"] = ["space.content.read", "space.content.write"]
        c.add(schema, "multiple capabilities accepted", mutated, True)
        mutated = copy.deepcopy(base)
        mutated["capabilities"] = ["bad capability"]
        c.add(schema, "invalid capability entry rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated["delegate_principal_id"] = base["delegator_principal_id"]
        c.add(schema, "self delegation accepted structurally and rejected by PDP", mutated, True)
    elif schema in ("outbox-event", "event-envelope"):
        for hop, ok in [(-1, False), (0, True), (1, True), (8, True), (9, False), (100, False)]:
            mutated = copy.deepcopy(base)
            mutated["hop_count"] = hop
            c.add(schema, f"hop_count boundary {hop}", mutated, ok)
        for version, ok in [(0, False), (1, True), (2, True), (-1, False), (4294967296, False)]:
            mutated = copy.deepcopy(base)
            mutated["event_version"] = version
            c.add(schema, f"event_version boundary {version}", mutated, ok)
        mutated = copy.deepcopy(base)
        mutated["payload"]["operation"] = "unknown"
        c.add(schema, "invalid payload operation rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated["payload"]["extra"] = 1
        c.add(schema, "payload unknown field rejected", mutated, False)
        if schema == "outbox-event":
            for attempts, ok in [(-1, False), (0, True), (1, True)]:
                mutated = copy.deepcopy(base)
                mutated["attempts"] = attempts
                c.add(schema, f"attempts boundary {attempts}", mutated, ok)
            mutated = copy.deepcopy(base)
            mutated["event_type"] = "space"
            c.add(schema, "invalid event_type rejected", mutated, False)
            mutated = copy.deepcopy(base)
            mutated["correlation_id"] = base["correlation_id"].upper()
            c.add(schema, "uppercase correlation_id rejected", mutated, False)
            mutated = copy.deepcopy(base)
            mutated["status"] = "dead_letter"
            c.add(schema, "dead_letter status accepted", mutated, True)
            mutated = copy.deepcopy(base)
            mutated["dispatched_at"] = TS
            c.add(schema, "dispatched timestamp accepted", mutated, True)
    elif schema == "agent-run":
        for status in ["created", "queued", "running", "waiting_for_tool",
                       "waiting_for_approval", "paused", "completed", "failed",
                       "cancelled", "timed_out"]:
            mutated = copy.deepcopy(base)
            mutated["status"] = status
            c.add(schema, f"agent run status {status} accepted", mutated, True)
    elif schema == "credential":
        for kind in ["password", "api_token", "service_key"]:
            mutated = copy.deepcopy(base)
            mutated["credential_kind"] = kind
            c.add(schema, f"credential kind {kind} accepted", mutated, True)
        mutated = copy.deepcopy(base)
        mutated["status"] = "revoked"
        c.add(schema, "credential revoked status accepted", mutated, True)
    elif schema == "space":
        for visibility in ["private", "organization", "public"]:
            mutated = copy.deepcopy(base)
            mutated["visibility"] = visibility
            c.add(schema, f"space visibility {visibility} accepted", mutated, True)
        mutated = copy.deepcopy(base)
        mutated["status"] = "deleted"
        mutated["deleted_at"] = TS
        c.add(schema, "deleted space with timestamp accepted", mutated, True)
    elif schema == "organization":
        mutated = copy.deepcopy(base)
        mutated["organization_kind"] = "standard"
        mutated["owner_principal_id"] = None
        c.add(schema, "standard organization without owner accepted", mutated, True)
        mutated = copy.deepcopy(base)
        mutated["organization_kind"] = "standard"
        mutated["owner_principal_id"] = ID["agent"]
        c.add(schema, "standard organization with owner accepted", mutated, True)
        mutated = copy.deepcopy(base)
        mutated["owner_principal_id"] = None
        c.add(schema, "personal organization with null owner rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated.pop("owner_principal_id")
        c.add(schema, "personal organization with omitted owner rejected", mutated, False)
    elif schema == "audit-log":
        for decision in ["allow", "deny", "require_approval"]:
            mutated = copy.deepcopy(base)
            mutated["decision"] = decision
            c.add(schema, f"audit decision {decision} accepted", mutated, True)
        mutated = copy.deepcopy(base)
        mutated["delegated_by_principal_id"] = ID["human"]
        c.add(schema, "delegated audit accepted", mutated, True)
    elif schema == "auth-session-response":
        mutated = copy.deepcopy(base)
        mutated["personal_organization"] = copy.deepcopy(BASE["organization"])
        c.add(schema, "register session with personal organization accepted", mutated, True)
        mutated = copy.deepcopy(base)
        mutated["personal_organization"] = None
        c.add(schema, "session with null personal organization rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated["personal_organization"] = {
            **copy.deepcopy(BASE["organization"]),
            "owner_principal_id": None,
        }
        c.add(schema, "session with invalid personal organization rejected", mutated, False)
        for token_type in ["bearer", "Basic", "BEARER", "Bearer "]:
            mutated = copy.deepcopy(base)
            mutated["token_type"] = token_type
            c.add(schema, f"token_type {token_type!r} rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated["access_token"] = ""
        c.add(schema, "empty access_token rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated["principal"] = {**copy.deepcopy(BASE["principal"]), "kind": "agent"}
        c.add(schema, "principal kind mismatch in session rejected", mutated, False)
    elif schema == "system-tenant-create-response":
        mutated = copy.deepcopy(base)
        mutated["personal_organization"] = copy.deepcopy(BASE["organization"])
        mutated["initial_admin_principal"] = copy.deepcopy(BASE["principal"])
        c.add(schema, "tenant create with initial admin and personal organization accepted", mutated, True)
        mutated = copy.deepcopy(base)
        mutated["personal_organization"] = copy.deepcopy(BASE["organization"])
        c.add(schema, "tenant create with personal organization and omitted optional admin accepted", mutated, True)
        mutated = copy.deepcopy(base)
        mutated["initial_admin_principal"] = copy.deepcopy(BASE["principal"])
        c.add(schema, "tenant create with admin principal while organization null accepted", mutated, True)
        mutated = copy.deepcopy(base)
        mutated["personal_organization"] = copy.deepcopy(BASE["principal"])
        c.add(schema, "tenant create with wrong personal organization type rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated["personal_organization"] = {
            **copy.deepcopy(BASE["organization"]),
            "owner_principal_id": None,
        }
        c.add(schema, "tenant create with invalid personal organization rejected", mutated, False)
        mutated = copy.deepcopy(base)
        mutated["initial_admin_principal"] = {
            **copy.deepcopy(BASE["principal"]),
            "id": ID["agent"],
        }
        c.add(schema, "tenant create with invalid admin principal rejected", mutated, False)


def generate_cross_engine_boundary_cases(c: CaseCollector) -> None:
    for schema, field, value in [
        ("event-envelope", "event_version", 1.5),
        ("space-configuration", "version", 1.5),
        ("event-envelope", "hop_count", 1.5),
    ]:
        mutated = copy.deepcopy(BASE[schema])
        mutated[field] = value
        c.add(schema, f"non-integer float {field} {value} rejected", mutated, False)
    mutated = copy.deepcopy(BASE["organization"])
    mutated["__proto__"] = "forbidden"
    c.add("organization", "explicit __proto__ unknown field rejected", mutated, False)


def main() -> None:
    schemas = {
        path.name[:-len(".schema.json")]: json.loads(path.read_text(encoding="utf-8"))
        for path in SCHEMA_DIR.glob("*.schema.json")
    }
    cases = CaseCollector()
    generate_timestamp_cases(cases)
    generate_id_cases(cases)
    generate_primitive_cases(cases)
    generate_event_payload_cases(cases)
    generate_resource_scope_cases(cases)
    for schema in DTO_SCHEMAS:
        generate_dto_cases(cases, schema, schemas[schema])
    generate_cross_engine_boundary_cases(cases)

    boundary_dir = FIXTURE_DIR / "boundary"
    valid_dir = FIXTURE_DIR / "valid"
    invalid_dir = FIXTURE_DIR / "invalid"
    for directory in (boundary_dir, valid_dir, invalid_dir):
        directory.mkdir(parents=True, exist_ok=True)
    for path in boundary_dir.glob("*"):
        if path.is_file():
            path.unlink()
    for path in valid_dir.glob("*"):
        if path.is_file():
            path.unlink()
    for path in invalid_dir.glob("*"):
        if path.is_file():
            path.unlink()

    lines = []
    for case in cases.cases:
        lines.append(json.dumps(case, ensure_ascii=True, separators=(",", ":")))
    (boundary_dir / "cases.jsonl").write_text("\n".join(lines) + "\n", encoding="utf-8")

    for name in sorted(BASE):
        (valid_dir / f"{name}.json").write_text(
            json.dumps(BASE[name], indent=2, ensure_ascii=True) + "\n", encoding="utf-8"
        )

    invalid_samples = {
        "timestamp-offset.json": ("utc-timestamp", "2026-01-01T00:00:00+08:00"),
        "timestamp-jiff-ceiling.json": ("utc-timestamp", "9999-12-31T23:59:59.999999999Z"),
        "tenant-unknown-field.json": ("tenant", {**BASE["tenant"], "extra": True}),
        "principal-kind-mismatch.json": ("principal", {**BASE["principal"], "kind": "agent"}),
        "resource-scope-cross-field.json": ("resource-scope", {"kind": "tenant", "tenant_id": ID["tenant"], "space_id": ID["space"]}),
        "delegation-max-depth.json": ("delegation-grant", {**BASE["delegation-grant"], "max_depth": 2}),
        "event-hop-overflow.json": ("event-envelope", {**BASE["event-envelope"], "hop_count": 9}),
        "id-v4.json": ("tenant-id", "tnt_01900000-0000-4000-8000-000000000001"),
    }
    for filename, (schema_name, value) in invalid_samples.items():
        payload = {"schema": schema_name, "value": value}
        (invalid_dir / filename).write_text(
            json.dumps(payload, indent=2, ensure_ascii=True) + "\n", encoding="utf-8"
        )

    accept_count = sum(1 for case in cases.cases if case["expected"] == "accept")
    reject_count = len(cases.cases) - accept_count
    print(
        f"generated {len(cases.cases)} boundary cases ({accept_count} accept, {reject_count} reject), "
        f"{len(BASE)} valid samples, {len(invalid_samples)} invalid samples"
    )


if __name__ == "__main__":
    main()
