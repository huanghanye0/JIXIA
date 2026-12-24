#!/usr/bin/env python3
"""Static guardrails for the JIXIA OS Phase 0 foundation specification.

Stdlib only. Exits 0 only when every contract, guardrail and index check passes.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

EXPECTED_TABLES = [
    "tenants",
    "principals",
    "organizations",
    "principal_credentials",
    "organization_memberships",
    "spaces",
    "space_memberships",
    "space_policies",
    "space_configurations",
    "roles",
    "permissions",
    "role_permissions",
    "principal_role_assignments",
    "delegation_grants",
    "resources",
    "audit_logs",
    "outbox_events",
]

EXPECTED_PREFIXES = [
    "tnt_", "org_", "usr_", "agt_", "svc_", "crd_", "spc_", "mbr_", "pol_",
    "cfg_", "rol_", "prm_", "asn_", "del_", "res_", "aud_", "evt_", "apr_",
    "run_",
]

EXPECTED_ID_SCHEMAS = [
    "tenant-id", "organization-id", "principal-id", "credential-id", "space-id",
    "membership-id", "space-policy-id", "space-config-id", "role-id",
    "permission-id", "role-assignment-id", "delegation-grant-id", "resource-id",
    "audit-log-id", "event-id", "approval-request-id", "agent-run-id",
]

PHASE1_EVIDENCE = "docs/plan/phase-1-evidence.md"

PHASE1_EVIDENCE_SECTIONS = [
    "## Layer A: Phase 0 Completeness Gate",
    "### A1. Specification and ADRs",
    "### A2. Database Contract",
    "### A3. Rust Contracts and Typestates",
    "### A4. OpenAPI, Schemas and Three-Way Differential",
    "### A5. Guardrails, Language and CI",
    "## Layer B: Phase 1 Runnable Acceptance Gate",
    "### B1. Runtime and Tenancy",
    "### B2. Authorization Behavior",
    "### B3. Audit, Outbox and Resources",
    "### B4. API Contract and Client Parity",
    "### B5. Evidence and CI",
    "## Verification Commands",
    "## Load Benchmark Evidence",
    "## PBT and Differential Evidence",
    "## Deadlock Evidence",
    "## CI Jobs",
]

PHASE1_EVIDENCE_COMMANDS = [
    "cargo fmt --all -- --check",
    "cargo clippy --workspace --all-targets -- -D warnings",
    "cargo deny check bans licenses",
    "PROPTEST_CASES=1000 cargo test --workspace -- --nocapture",
    "pnpm install --frozen-lockfile",
    "pnpm --filter @jixia/api-client run gen",
    "git diff --exit-code packages/api-client/src/generated",
    "pnpm --filter @jixia/api-client run typecheck",
    "pnpm --filter @jixia/api-client run test:differential",
    "pnpm --filter @jixia/api-client run test:live-differential",
    "python scripts/verify_contracts.py",
    "python scripts/test_verify_contracts.py",
    "cargo run --release -p jixia-server --example load_bench --",
]

PHASE1_EVIDENCE_RESULTS = [
    "ALL RLS CHECKS PASSED",
    "ALL RLS MUTATION GATE CHECKS PASSED",
    "ALL CONTRACT GUARDRAILS PASSED",
    "NEGATIVE_GUARDRAIL_SUITE_OK",
    "LIVE_THREE_WAY_DIFFERENTIAL_OK",
    "THREE_WAY_DIFFERENTIAL_OK",
    "W4_HARDENING_COLD_START_OK",
    "W4_HARDENING_CONCURRENCY_OK",
    "EXPLAIN_PR2_SUMMARY_TOTAL",
    "MIGRATION_BASELINE_DIFF_ZERO",
    "seed=0x004a_4958_4941",
    "cases=1000",
    "rust-contracts-and-deny",
    "postgres19-rls-verify",
    "openapi-ts-zod-parity",
    "spec-static-guardrails",
    "wave0-runtime-integration",
]

EXPECTED_CORE_DOCS = [
    "docs/foundation-spec-v1.md",
    "docs/product/mvp-scope.md",
    "docs/product/vision.md",
    "docs/domain/tenant-and-organization.md",
    "docs/domain/principal.md",
    "docs/domain/space.md",
    "docs/domain/membership.md",
    "docs/domain/resource-reference.md",
    "docs/domain/overview.md",
    "docs/domain/authorization-and-capability.md",
    "docs/architecture/core-architecture.md",
    "docs/architecture/database-v1.md",
    "docs/architecture/api-v1.md",
    "docs/architecture/contracts/event-contract.md",
    "docs/architecture/contracts/agent-contract.md",
    "docs/architecture/contracts/plugin-contract.md",
    "docs/rfc/0001-phase-0-core-boundaries-and-contracts.md",
    "docs/plan/phase-1-task-breakdown.md",
    "docs/plan/acceptance-criteria.md",
    "docs/engineering/ai-agent-guidelines.md",
    PHASE1_EVIDENCE,
]
ADR_FILES = [
    "docs/decisions/README.md",
    "docs/decisions/0000-template.md",
    "docs/decisions/0001-modular-monolith-and-tech-stack.md",
    "docs/decisions/0002-multi-tenant-quad-defense-isolation.md",
    "docs/decisions/0003-hybrid-authorization-and-two-stage-security-trimming.md",
    "docs/decisions/0004-bidirectional-audit-channels-and-dedicated-audit-pool.md",
    "docs/decisions/0005-openapi-contract-first-and-cross-engine-parity.md",
    "docs/decisions/0006-bounded-context-enforcement.md",
    "docs/decisions/0007-typed-prefixed-uuidv7-and-resource-ref.md",
    "docs/decisions/0008-personal-organization-and-public-space-boundaries.md",
    "docs/decisions/0009-archival-retention-and-audit-redaction.md",
    "docs/decisions/0010-self-hosted-bootstrap-and-pre-auth-boundary.md",
    "docs/decisions/0011-outbox-dispatch-and-retention.md",
    "docs/decisions/0012-audit-retention-and-phase1-hardening.md",
    "docs/decisions/0013-community-bounded-context.md",
    "docs/decisions/0014-community-space-one-to-one-mapping.md",
    "docs/decisions/0015-community-delegates-membership-to-core.md",
    "docs/decisions/0016-principal-as-unified-community-actor.md",
    "docs/decisions/0017-core-authorization-single-enforcement-point.md",
    "docs/decisions/0018-community-owned-business-data-schema.md",
    "docs/decisions/0019-separate-topic-post-comment-aggregates.md",
    "docs/decisions/0020-bounded-community-settings-model.md",
    "docs/decisions/0021-postgresql-composite-ownership-constraints.md",
    "docs/decisions/0022-community-events-via-core-outbox.md",
    "docs/decisions/0023-community-modular-monolith-boundary.md",
    "docs/decisions/0024-defer-plugin-runtime-in-community-m1.md",
]

EXPECTED_PHASE2_M1_DOCS = [
    "docs/phase-2/m1/README.md",
    "docs/phase-2/m1/M1-01-core-implementation-audit.md",
    "docs/phase-2/m1/M1-02-domain-boundary.md",
    "docs/phase-2/m1/M1-03-domain-model.md",
    "docs/phase-2/m1/M1-04-database-design.md",
    "docs/phase-2/m1/M1-05-core-integration-contracts.md",
    "docs/phase-2/m1/M1-06-authorization-design.md",
    "docs/phase-2/m1/M1-07-domain-events.md",
    "docs/phase-2/m1/M1-08-api-contracts.md",
    "docs/phase-2/m1/M1-09-test-strategy.md",
    "docs/phase-2/m1/M1-10-architecture-review.md",
    "docs/phase-2/m1/M1-12-acceptance-report.md",
    "docs/phase-2/m1/audits/M1-01-project-structure-and-domain-audit.md",
    "docs/phase-2/m1/audits/M1-01-identity-and-principal-audit.md",
    "docs/phase-2/m1/audits/M1-01-tenant-and-organization-audit.md",
    "docs/phase-2/m1/audits/M1-01-resource-and-space-audit.md",
    "docs/phase-2/m1/audits/M1-01-membership-audit.md",
    "docs/phase-2/m1/audits/M1-01-authorization-audit.md",
    "docs/phase-2/m1/audits/M1-01-event-outbox-and-audit-log-audit.md",
    "docs/phase-2/m1/audits/M1-01-database-audit.md",
    "docs/phase-2/m1/audits/M1-01-api-contract-and-testing-audit.md",
    "docs/phase-2/m1/audits/M1-01-config-plugin-and-agent-audit.md",
    "docs/phase-2/m1/gap-analysis/M1-01-integration-gap-analysis.md",
    "docs/phase-2/m1/gap-analysis/M1-01-remediation-plan.md",
    "docs/phase-2/m1/domains/M1-02-domain-overview.md",
    "docs/phase-2/m1/domains/M1-02-core-boundary.md",
    "docs/phase-2/m1/domains/M1-02-community-boundary.md",
    "docs/phase-2/m1/domains/M1-02-domain-ownership.md",
    "docs/phase-2/m1/domains/M1-02-context-map.md",
    "docs/phase-2/m1/domains/M1-02-module-dependency-rules.md",
    "docs/phase-2/m1/domains/M1-02-architecture-decisions.md",
]

M1_FINAL_REPORT = "docs/phase-2/m1/M1-01-core-implementation-audit.md"

M1_02_INDEX_DOC = "docs/phase-2/m1/M1-02-domain-boundary.md"
M1_02_ARCHITECTURE_DECISIONS_DOC = (
    "docs/phase-2/m1/domains/M1-02-architecture-decisions.md"
)
M1_02_DOMAIN_DOCS = (
    "docs/phase-2/m1/domains/M1-02-domain-overview.md",
    "docs/phase-2/m1/domains/M1-02-core-boundary.md",
    "docs/phase-2/m1/domains/M1-02-community-boundary.md",
    "docs/phase-2/m1/domains/M1-02-domain-ownership.md",
    "docs/phase-2/m1/domains/M1-02-context-map.md",
    "docs/phase-2/m1/domains/M1-02-module-dependency-rules.md",
    "docs/phase-2/m1/domains/M1-02-architecture-decisions.md",
)
M1_02_REQUIRED_ANCHORS = (
    "bounded-context-definition",
    "inter-module-communication-matrix",
    "future-rust-crate-mapping",
)
M1_02_DECISION_FIELDS = (
    "Decision",
    "Context",
    "Rationale",
    "Alternatives",
    "Consequences",
    "Status",
)

EXPECTED_M1_AUDIT_DOCS = [
    doc
    for doc in EXPECTED_PHASE2_M1_DOCS
    if "/audits/" in doc or "/gap-analysis/" in doc
]

EXPECTED_WORKSPACE_MEMBERS = [
    "crates/contracts",
    "crates/kernel-boundary",
    "crates/domain-identity",
    "crates/domain-space",
    "crates/domain-authz",
    "crates/domain-audit",
    "crates/domain-resources",
    "crates/domain-events",
    "crates/kernel",
    "apps/server",
]

EXPECTED_WAVE2_DOMAIN_CRATES = [
    "domain-authz",
    "domain-audit",
    "domain-resources",
]

EXPECTED_WAVE3_DOMAIN_CRATES = [
    "domain-events",
]

EXPECTED_CI_JOBS = {
    "rust-contracts-and-deny": "Rust Contracts, Typestate compile_fail, PBT, Clippy and Cargo-Deny",
    "postgres19-rls-verify": "PostgreSQL 19 Core Schema DDL, Fail-Closed FORCE RLS and Mutation Gate",
    "openapi-ts-zod-parity": "OpenAPI 3.1, TypeScript/Zod Codegen and Three-Way Differential Gate",
    "spec-static-guardrails": "Foundation Spec Static Integrity, Link, Language and Guardrail Check",
    "wave0-runtime-integration": "Phase 1 Runtime Integration, Concurrency RLS and Live Contract Differential",
}

EXPECTED_ERROR_CODES = [
    "UNAUTHENTICATED", "FORBIDDEN", "NOT_FOUND", "VALIDATION_FAILED", "CONFLICT",
    "IDEMPOTENCY_KEY_CONFLICT", "INVALID_STATE_TRANSITION", "RATE_LIMITED",
    "PRECONDITION_FAILED", "INTERNAL_ERROR",
]

WHITELIST = {
    ("/healthz", "get"),
    ("/readyz", "get"),
    ("/api/v1/auth/login", "post"),
    ("/api/v1/auth/register", "post"),
}

HTTP_METHODS = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]
MUTATING_METHODS = ["post", "put", "patch", "delete"]
EXPECTED_OPENAPI_PATHS = 43
EXPECTED_OPENAPI_OPERATIONS = 62
EXPECTED_MUTATING_OPERATIONS = 36
IDEMPOTENCY_KEY_PARAMETER_REF = "#/components/parameters/IdempotencyKey"

REQUIRED_OPENAPI_PATHS = [
    "/healthz", "/readyz", "/api/v1/auth/login", "/api/v1/auth/register",
    "/api/v1/auth/me", "/api/v1/auth/logout", "/api/v1/system/tenants",
    "/api/v1/system/tenants/{tenant_id}",
    "/api/v1/system/tenants/{tenant_id}/bootstrap-admin", "/api/v1/tenant",
    "/api/v1/organizations", "/api/v1/organizations/{organization_id}",
    "/api/v1/organizations/{organization_id}/transitions",
    "/api/v1/principals", "/api/v1/principals/{principal_id}",
    "/api/v1/principals/{principal_id}/transitions",
    "/api/v1/principals/{principal_id}/credentials",
    "/api/v1/principals/{principal_id}/credentials/{credential_id}/revoke",
    "/api/v1/organizations/{organization_id}/memberships",
    "/api/v1/spaces", "/api/v1/spaces/{space_id}",
    "/api/v1/spaces/{space_id}/transitions",
    "/api/v1/spaces/{space_id}/policies",
    "/api/v1/spaces/{space_id}/configuration",
    "/api/v1/spaces/{space_id}/memberships",
    "/api/v1/roles", "/api/v1/permissions", "/api/v1/role-assignments",
    "/api/v1/delegation-grants",
    "/api/v1/delegation-grants/{grant_id}",
    "/api/v1/delegation-grants/{grant_id}/revoke",
    "/api/v1/authz/check", "/api/v1/resources",
    "/api/v1/resources/{resource_id}", "/api/v1/resources/resolve",
    "/api/v1/audit-logs",
]

REQUIRED_FOUNDATION_TARGETS = [
    "AGENTS.md",
    "README.md",
    "deny.toml",
    "rust-toolchain.toml",
    "Cargo.toml",
    ".github/workflows/ci.yml",
    "docs/product/mvp-scope.md",
    "docs/product/vision.md",
    "docs/domain/tenant-and-organization.md",
    "docs/domain/principal.md",
    "docs/domain/space.md",
    "docs/domain/membership.md",
    "docs/domain/resource-reference.md",
    "docs/domain/overview.md",
    "docs/domain/authorization-and-capability.md",
    "docs/architecture/core-architecture.md",
    "docs/architecture/database-v1.md",
    "docs/architecture/api-v1.md",
    "docs/architecture/contracts/event-contract.md",
    "docs/architecture/contracts/agent-contract.md",
    "docs/architecture/contracts/plugin-contract.md",
    "docs/rfc/0001-phase-0-core-boundaries-and-contracts.md",
    "docs/plan/phase-1-task-breakdown.md",
    "docs/plan/acceptance-criteria.md",
    "docs/engineering/ai-agent-guidelines.md",
    "docs/decisions/README.md",
    "docs/decisions/0000-template.md",
    "docs/decisions/0001-modular-monolith-and-tech-stack.md",
    "docs/decisions/0002-multi-tenant-quad-defense-isolation.md",
    "docs/decisions/0003-hybrid-authorization-and-two-stage-security-trimming.md",
    "docs/decisions/0004-bidirectional-audit-channels-and-dedicated-audit-pool.md",
    "docs/decisions/0005-openapi-contract-first-and-cross-engine-parity.md",
    "docs/decisions/0006-bounded-context-enforcement.md",
    "docs/decisions/0007-typed-prefixed-uuidv7-and-resource-ref.md",
    "docs/decisions/0008-personal-organization-and-public-space-boundaries.md",
    "docs/decisions/0009-archival-retention-and-audit-redaction.md",
    "docs/decisions/0010-self-hosted-bootstrap-and-pre-auth-boundary.md",
    "docs/decisions/0011-outbox-dispatch-and-retention.md",
    "docs/decisions/0012-audit-retention-and-phase1-hardening.md",
    "contracts/database/v1/core-schema.sql",
    "contracts/database/v1/verify-rls.sql",
    "contracts/database/v1/verify-rls-mutation.sql",
    "contracts/openapi/v1/core-api.yaml",
    "contracts/schemas/v1",
    "contracts/fixtures/boundary/cases.jsonl",
    "scripts/verify_contracts.py",
    "crates/contracts/Cargo.toml",
    "crates/kernel-boundary/Cargo.toml",
    "crates/domain-events/Cargo.toml",
    "packages/api-client/package.json",
    "packages/api-client/src/generated/schemas.ts",
    "packages/api-client/src/generated/openapi.d.ts",
    "packages/api-client/scripts/differential.ts",
]

SKIP_DIRS = {
    ".git", "node_modules", "target", "dist", "build", ".pnpm-store",
    ".pi-lens", "__pycache__", ".venv", ".idea", ".vscode",
}

BINARY_EXTENSIONS = {
    ".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico", ".pdf", ".zip", ".gz",
    ".tar", ".exe", ".dll", ".so", ".dylib", ".wasm", ".woff", ".woff2",
    ".ttf", ".eot", ".otf", ".bin", ".class",
}

CJK_RANGES = [
    (0x2E80, 0x2EFF), (0x3000, 0x303F), (0x3040, 0x30FF), (0x3100, 0x312F),
    (0x3190, 0x31FF), (0x3400, 0x4DBF), (0x4E00, 0x9FFF), (0xA000, 0xA4CF),
    (0xAC00, 0xD7AF), (0xF900, 0xFAFF), (0xFE30, 0xFE4F), (0xFF00, 0xFFEF),
    (0x20000, 0x2A6DF), (0x2A700, 0x2EBEF), (0x2F800, 0x2FA1F),
    (0x30000, 0x323AF),
]

FORBIDDEN_DB_TAGS = ["postgres" + ":16", "postgresql" + ":16"]


def rel(path: Path) -> str:
    try:
        return path.resolve().relative_to(ROOT.resolve()).as_posix()
    except ValueError:
        return path.as_posix()


def iter_text_files():
    for current_root, dirs, files in os.walk(ROOT):
        dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
        for name in sorted(files):
            path = Path(current_root) / name
            if path.suffix.lower() in BINARY_EXTENSIONS:
                continue
            try:
                text = path.read_text(encoding="utf-8-sig")
            except (UnicodeDecodeError, OSError):
                continue
            yield path, text


def has_cjk(text: str) -> bool:
    for char in text:
        code = ord(char)
        for low, high in CJK_RANGES:
            if low <= code <= high:
                return True
    return False


def parse_yaml_subset(text: str) -> dict:
    lines = []
    for raw in text.splitlines():
        if not raw.strip():
            continue
        indent = len(raw) - len(raw.lstrip(" "))
        lines.append((indent, raw.strip()))

    def parse_scalar(raw_value: str):
        if raw_value == "true":
            return True
        if raw_value == "false":
            return False
        if raw_value == "null":
            return None
        if raw_value == "{}":
            return {}
        if raw_value == "[]":
            return []
        if raw_value.startswith('"'):
            value, end = json.JSONDecoder().raw_decode(raw_value)
            if raw_value[end:].strip():
                raise ValueError(f"trailing scalar content: {raw_value!r}")
            return value
        return int(raw_value)

    def parse_block(index: int, indent: int):
        if index >= len(lines):
            raise ValueError("unexpected end of YAML")
        current_indent, content = lines[index]
        if current_indent != indent:
            raise ValueError(f"unexpected indent {current_indent} != {indent} at {content!r}")
        if content == "-" or content.startswith("- "):
            items = []
            while index < len(lines) and lines[index][0] == indent:
                item_content = lines[index][1]
                if item_content == "-":
                    index += 1
                    child, index = parse_block(index, indent + 2)
                    items.append(child)
                elif item_content.startswith("- "):
                    items.append(parse_scalar(item_content[2:].strip()))
                    index += 1
                else:
                    break
            return items, index
        mapping = {}
        while index < len(lines):
            current_indent, content = lines[index]
            if current_indent < indent:
                break
            if current_indent > indent:
                raise ValueError(f"unexpected deeper indent at {content!r}")
            if content == "-":
                break
            key, end = json.JSONDecoder().raw_decode(content)
            if not isinstance(key, str):
                raise ValueError("YAML subset mapping keys must be strings")
            rest = content[end:].strip()
            if not rest.startswith(":"):
                raise ValueError(f"missing colon in {content!r}")
            rest = rest[1:].strip()
            if rest:
                mapping[key] = parse_scalar(rest)
                index += 1
            else:
                index += 1
                if index < len(lines) and lines[index][0] > indent:
                    child, index = parse_block(index, lines[index][0])
                    mapping[key] = child
                else:
                    mapping[key] = None
        return mapping, index

    if not lines:
        raise ValueError("empty YAML document")
    document, consumed = parse_block(0, 0)
    if consumed != len(lines):
        raise ValueError("trailing YAML content")
    if not isinstance(document, dict):
        raise ValueError("top-level YAML document must be a mapping")
    return document


def check_core_schema(failures: list[str]) -> None:
    path = ROOT / "contracts/database/v1/core-schema.sql"
    if not path.is_file():
        failures.append("missing contracts/database/v1/core-schema.sql")
        return
    sql = path.read_text(encoding="utf-8")
    create_tables = re.findall(r"CREATE TABLE\s+([A-Za-z_][A-Za-z0-9_]*\.)?([A-Za-z_][A-Za-z0-9_]*)\s*\(", sql)
    core_tables = [table for schema, table in create_tables if schema == "core."]
    if len(create_tables) != 17:
        failures.append(f"core-schema.sql must create exactly 17 tables, found {len(create_tables)}")
    for schema, table in create_tables:
        if schema != "core.":
            failures.append(f"core-schema.sql table {schema or ''}{table} is not in core schema")
    if sorted(core_tables) != sorted(EXPECTED_TABLES):
        failures.append(f"core-schema.sql table set mismatch: {sorted(core_tables)}")
    if re.search(r"CREATE\s+TABLE\s+(IF\s+NOT\s+EXISTS\s+)?public\.", sql, re.IGNORECASE):
        failures.append("core-schema.sql must not create public schema tables")
    if "CREATE DOMAIN core.jixia_uuidv7 AS uuid" not in sql:
        failures.append("core-schema.sql missing core.jixia_uuidv7 domain")
    if not re.search(r"CREATE ROLE jixia_app NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS", sql):
        failures.append("core-schema.sql missing least-privilege jixia_app role")
    if "REVOKE UPDATE, DELETE ON core.audit_logs FROM jixia_app" not in sql:
        failures.append("core-schema.sql missing explicit audit_logs UPDATE/DELETE revoke")
    if "CREATE TRIGGER audit_logs_append_only" not in sql:
        failures.append("core-schema.sql missing append-only audit trigger")
    if "GRANT USAGE ON SCHEMA core TO jixia_app" not in sql:
        failures.append("core-schema.sql missing core schema usage grant")
    policy_statements = re.findall(r"CREATE POLICY\s+tenant_isolation\s+ON\s+core\.([a-z_]+)", sql)
    if sorted(policy_statements) != sorted(EXPECTED_TABLES):
        failures.append(f"core-schema.sql policy set mismatch: {sorted(policy_statements)}")
    if len(re.findall(r"CREATE POLICY\s+", sql)) != 17:
        failures.append("core-schema.sql must declare exactly one policy per core table")
    for table in EXPECTED_TABLES:
        if not re.search(rf"ALTER TABLE core\.{table} ENABLE ROW LEVEL SECURITY;", sql):
            failures.append(f"core.{table} missing ENABLE ROW LEVEL SECURITY")
        if not re.search(rf"ALTER TABLE core\.{table} FORCE ROW LEVEL SECURITY;", sql):
            failures.append(f"core.{table} missing FORCE ROW LEVEL SECURITY")
        pattern = (
            rf"CREATE POLICY tenant_isolation ON core\.{table}\s+FOR ALL\s+"
            r"USING \([^;]*app\.current_tenant_id[^;]*\)\s+"
            r"WITH CHECK \([^;]*app\.current_tenant_id[^;]*\);"
        )
        if not re.search(pattern, sql, re.DOTALL):
            failures.append(f"core.{table} missing fail-closed tenant_isolation USING/WITH CHECK")
    if "hop_count <= 8" not in sql:
        failures.append("core.outbox_events missing hop_count <= 8 check")
    if "max_depth = 1" not in sql:
        failures.append("core.delegation_grants missing max_depth = 1 check")
    if "gen_random_uuid" in sql:
        failures.append("core-schema.sql must not use gen_random_uuid() for id defaults")
    uuidv7_defaults = sql.count("DEFAULT uuidv7()")
    if uuidv7_defaults != 16:
        failures.append(
            f"core-schema.sql must declare 16 DEFAULT uuidv7() id defaults, found {uuidv7_defaults}"
        )
    for filename in ["verify-rls.sql", "verify-rls-mutation.sql"]:
        verify_path = ROOT / "contracts/database/v1" / filename
        if not verify_path.is_file():
            failures.append(f"missing contracts/database/v1/{filename}")
            continue
        verify_text = verify_path.read_text(encoding="utf-8")
        if "ALL RLS" not in verify_text:
            failures.append(f"{filename} missing final pass notice")
        if filename == "verify-rls.sql":
            if "current_setting('server_version_num')::int < 190000" not in verify_text:
                failures.append("verify-rls.sql missing PostgreSQL 19 server_version_num assertion")
            if "INSERT INTO core.tenants (slug, name)" not in verify_text:
                failures.append("verify-rls.sql missing omitted-id DEFAULT uuidv7() INSERT probe")
            if "ILIKE '%gen_random_uuid%'" not in verify_text:
                failures.append("verify-rls.sql missing catalog guard against gen_random_uuid()")


def check_phase1_evidence(failures: list[str]) -> None:
    path = ROOT / PHASE1_EVIDENCE
    if not path.is_file():
        failures.append(f"missing Phase 1 evidence report: {PHASE1_EVIDENCE}")
        return
    text = path.read_text(encoding="utf-8")
    if has_cjk(text):
        failures.append(f"{PHASE1_EVIDENCE} must contain only English text (CJK characters found)")
    for section in PHASE1_EVIDENCE_SECTIONS:
        if section not in text:
            failures.append(f"{PHASE1_EVIDENCE} missing required section: {section}")
    for command in PHASE1_EVIDENCE_COMMANDS:
        if command not in text:
            failures.append(f"{PHASE1_EVIDENCE} missing required command evidence: {command}")
    for result in PHASE1_EVIDENCE_RESULTS:
        if result not in text:
            failures.append(f"{PHASE1_EVIDENCE} missing required result evidence: {result}")


def check_language_and_db_tag(failures: list[str]) -> None:
    cjk_hits = []
    tag_hits = []
    for path, text in iter_text_files():
        if has_cjk(text):
            for line_no, line in enumerate(text.splitlines(), start=1):
                if has_cjk(line):
                    cjk_hits.append(f"{rel(path)}:{line_no}")
                    break
        lower = text.lower()
        for tag in FORBIDDEN_DB_TAGS:
            if tag in lower:
                tag_hits.append(f"{rel(path)} contains forbidden image tag {tag}")
    if cjk_hits:
        failures.append("CJK text found in repository files: " + ", ".join(cjk_hits[:20]))
    if tag_hits:
        failures.extend(tag_hits)


def strip_fenced_code(text: str) -> str:
    output = []
    in_fence = False
    for line in text.splitlines():
        if line.strip().startswith("```"):
            in_fence = not in_fence
            continue
        if not in_fence:
            output.append(line)
    return "\n".join(output)


def slugify_heading(text: str) -> str:
    cleaned = text.strip().lower()
    cleaned = re.sub(r"`([^`]*)`", r"\1", cleaned)
    cleaned = re.sub(r"<[^>]+>", "", cleaned)
    cleaned = re.sub(r"[*~]", "", cleaned)
    cleaned = re.sub(r"[^\w\s-]", "", cleaned)
    cleaned = cleaned.replace(" ", "-")
    return cleaned


def markdown_headings(path: Path) -> set[str]:
    headings = set()
    if not path.is_file() or path.suffix.lower() != ".md":
        return headings
    text = strip_fenced_code(path.read_text(encoding="utf-8"))
    for line in text.splitlines():
        match = re.match(r"^#{1,6}\s+(.*?)\s*#*\s*$", line)
        if match:
            headings.add(slugify_heading(match.group(1)))
    return headings


def extract_links(text: str) -> list[str]:
    stripped = strip_fenced_code(text)
    targets = []
    for match in re.finditer(r"!?\[[^\]]*\]\(([^)]+)\)", stripped):
        target = match.group(1).strip()
        if target.startswith("<") and target.endswith(">"):
            target = target[1:-1]
        targets.append(target)
    return targets


def resolve_link(source: Path, target: str) -> tuple[Path | None, str | None]:
    if re.match(r"^[A-Za-z][A-Za-z0-9+.-]*:", target):
        return None, None
    path_part, _, anchor = target.partition("#")
    if path_part:
        resolved = (source.parent / path_part).resolve()
    else:
        resolved = source.resolve()
    return resolved, (anchor if anchor else None)


def check_markdown_links(failures: list[str]) -> dict[str, set[Path]]:
    link_map: dict[str, set[Path]] = {}
    for path, _text in iter_text_files():
        if path.suffix.lower() != ".md":
            continue
        text = path.read_text(encoding="utf-8")
        resolved_targets: set[Path] = set()
        for target in extract_links(text):
            resolved, anchor = resolve_link(path, target)
            if resolved is None:
                continue
            if not resolved.exists():
                failures.append(f"broken markdown link in {rel(path)}: {target}")
                continue
            resolved_targets.add(resolved)
            if anchor:
                if resolved.suffix.lower() != ".md":
                    failures.append(f"anchor on non-markdown link in {rel(path)}: {target}")
                elif anchor not in markdown_headings(resolved):
                    failures.append(f"broken markdown anchor in {rel(path)}: {target}")
        link_map[rel(path)] = resolved_targets
    return link_map


def check_foundation_index(failures: list[str], link_map: dict[str, set[Path]]) -> None:
    required_files = [
        "README.md", "AGENTS.md", "deny.toml", "rust-toolchain.toml", "Cargo.toml",
        "Cargo.lock", "pnpm-workspace.yaml",
        "contracts/openapi/v1/core-api.yaml", "contracts/database/v1/core-schema.sql",
        "contracts/database/v1/verify-rls.sql", "contracts/database/v1/verify-rls-mutation.sql",
        "crates/contracts/Cargo.toml", "crates/kernel-boundary/Cargo.toml",
        "packages/api-client/package.json", "packages/api-client/tsconfig.json",
        "packages/api-client/src/generated/schemas.ts",
        "packages/api-client/src/generated/openapi.d.ts",
        "packages/api-client/scripts/differential.ts",
        "scripts/verify_contracts.py", "contracts/fixtures/boundary/cases.jsonl",
        "docker-compose.yml", "migrations/0001_core_schema.sql",
        "migrations/0002_wave0_runtime_support.sql",
        "migrations/0003_wave2_approval_requests.sql",
        "migrations/0004_wave3_outbox_dispatch.sql",
        "migrations/0005_wave4_audit_retention.sql",
        "crates/domain-identity/Cargo.toml", "crates/domain-space/Cargo.toml",
        "crates/domain-authz/Cargo.toml", "crates/domain-audit/Cargo.toml",
        "crates/domain-resources/Cargo.toml",
        "crates/domain-events/Cargo.toml",
        "crates/kernel/Cargo.toml", "apps/server/Cargo.toml",
    ] + EXPECTED_CORE_DOCS + ADR_FILES + EXPECTED_PHASE2_M1_DOCS
    for item in required_files:
        if not (ROOT / item).is_file():
            failures.append(f"required file missing: {item}")

    readme = ROOT / "README.md"
    if readme.is_file():
        readme_text = readme.read_text(encoding="utf-8")
        for target in ["AGENTS.md", "docs/foundation-spec-v1.md"]:
            if target not in readme_text:
                failures.append(f"README.md must link to {target}")

    foundation = ROOT / "docs/foundation-spec-v1.md"
    if not foundation.is_file():
        return
    foundation_links = link_map.get("docs/foundation-spec-v1.md", set())
    linked_relative = {rel(path) for path in foundation_links}
    for target in REQUIRED_FOUNDATION_TARGETS:
        if target == "contracts/schemas/v1":
            if not any(item.startswith("contracts/schemas/v1") for item in linked_relative):
                failures.append("docs/foundation-spec-v1.md must link to contracts/schemas/v1")
        elif target not in linked_relative:
            failures.append(f"docs/foundation-spec-v1.md missing link to {target}")

    decisions_readme = ROOT / "docs/decisions/README.md"
    if decisions_readme.is_file():
        decisions_links = {rel(path) for path in link_map.get("docs/decisions/README.md", set())}
        for adr in ADR_FILES:
            if adr == "docs/decisions/README.md":
                continue
            if adr not in decisions_links:
                failures.append(f"docs/decisions/README.md missing link to {adr}")

    m1_readme = ROOT / "docs/phase-2/m1/README.md"
    if m1_readme.is_file():
        m1_links = {rel(path) for path in link_map.get("docs/phase-2/m1/README.md", set())}
        for doc in EXPECTED_PHASE2_M1_DOCS:
            if doc == "docs/phase-2/m1/README.md":
                continue
            if doc not in m1_links:
                failures.append(f"docs/phase-2/m1/README.md missing link to {doc}")

    final_report = ROOT / M1_FINAL_REPORT
    if final_report.is_file():
        report_links = {rel(path) for path in link_map.get(M1_FINAL_REPORT, set())}
        for doc in EXPECTED_M1_AUDIT_DOCS:
            if doc not in report_links:
                failures.append(f"{M1_FINAL_REPORT} missing link to {doc}")

    m1_02_index = ROOT / M1_02_INDEX_DOC
    if m1_02_index.is_file():
        index_links = {rel(path) for path in link_map.get(M1_02_INDEX_DOC, set())}
        for doc in M1_02_DOMAIN_DOCS:
            if doc not in index_links:
                failures.append(f"{M1_02_INDEX_DOC} missing link to {doc}")
        index_headings = markdown_headings(m1_02_index)
        for anchor in M1_02_REQUIRED_ANCHORS:
            if anchor not in index_headings:
                failures.append(
                    f"{M1_02_INDEX_DOC} missing required heading anchor #{anchor}"
                )

    decisions_doc = ROOT / M1_02_ARCHITECTURE_DECISIONS_DOC
    if decisions_doc.is_file():
        decisions_text = decisions_doc.read_text(encoding="utf-8")
        decision_matches = list(
            re.finditer(r"^###\s+(D-\d{2})\b.*$", decisions_text, re.MULTILINE)
        )
        decision_ids = {match.group(1) for match in decision_matches}
        for number in range(1, 15):
            decision_id = f"D-{number:02d}"
            if decision_id not in decision_ids:
                failures.append(
                    f"{M1_02_ARCHITECTURE_DECISIONS_DOC} missing decision heading {decision_id}"
                )
        for index, match in enumerate(decision_matches):
            decision_id = match.group(1)
            start = match.start()
            end = (
                decision_matches[index + 1].start()
                if index + 1 < len(decision_matches)
                else len(decisions_text)
            )
            section = decisions_text[start:end]
            for field in M1_02_DECISION_FIELDS:
                if not re.search(rf"\*\*{field}:\*\*", section):
                    failures.append(
                        f"{M1_02_ARCHITECTURE_DECISIONS_DOC} {decision_id} "
                        f"missing required field: {field}"
                    )

    required_adr_sections = ["Status", "Context", "Decision", "Consequences", "Evidence", "Alternatives"]
    for adr in ADR_FILES[2:]:
        path = ROOT / adr
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8")
        for section in required_adr_sections:
            if not re.search(rf"^##\s+{section}\b", text, re.MULTILINE):
                failures.append(f"{adr} missing section: {section}")


def split_sql_statements(text: str) -> list[str]:
    statements: list[str] = []
    buffer: list[str] = []
    index = 0
    length = len(text)
    while index < length:
        char = text[index]
        next_char = text[index + 1] if index + 1 < length else ""
        if char == "'":
            buffer.append(char)
            index += 1
            while index < length:
                current = text[index]
                buffer.append(current)
                index += 1
                if current == "'":
                    if index < length and text[index] == "'":
                        buffer.append("'")
                        index += 1
                    else:
                        break
            continue
        if char == '"':
            buffer.append(char)
            index += 1
            while index < length:
                current = text[index]
                buffer.append(current)
                index += 1
                if current == '"':
                    if index < length and text[index] == '"':
                        buffer.append('"')
                        index += 1
                    else:
                        break
            continue
        if char == "-" and next_char == "-":
            index += 2
            while index < length and text[index] not in "\r\n":
                index += 1
            buffer.append(" ")
            continue
        if char == "/" and next_char == "*":
            index += 2
            while index + 1 < length and not (text[index] == "*" and text[index + 1] == "/"):
                index += 1
            index = min(index + 2, length)
            buffer.append(" ")
            continue
        if char == "$":
            tag_match = re.match(r"\$[A-Za-z_][A-Za-z0-9_]*\$|\$\$", text[index:])
            if tag_match:
                tag = tag_match.group(0)
                buffer.append(tag)
                index += len(tag)
                end_tag = text.find(tag, index)
                if end_tag == -1:
                    buffer.append(text[index:])
                    index = length
                    break
                buffer.append(text[index : end_tag + len(tag)])
                index = end_tag + len(tag)
                continue
        if char == ";":
            statement = re.sub(r"\s+", " ", "".join(buffer)).strip()
            if statement:
                statements.append(statement)
            buffer = []
            index += 1
            continue
        buffer.append(char)
        index += 1
    tail = re.sub(r"\s+", " ", "".join(buffer)).strip()
    if tail:
        statements.append(tail)
    return statements


def normalize_sql_signature(raw: str) -> str:
    return re.sub(r"\s+", "", raw.lower())


def parse_grant_statement(statement: str) -> list[tuple[str, str, str, str]]:
    match = re.match(
        r"^GRANT\s+(.+?)\s+ON\s+(.+?)\s+TO\s+(.+?)(?:\s+WITH\s+GRANT\s+OPTION)?\s*$",
        statement,
        re.IGNORECASE,
    )
    if not match:
        raise ValueError("unrecognized GRANT syntax")
    privileges = [
        re.sub(r"\s+", " ", item.strip()).upper()
        for item in match.group(1).split(",")
        if item.strip()
    ]
    if not privileges:
        raise ValueError("GRANT without privileges")
    target = match.group(2).strip()
    targets: list[tuple[str, str]] = []
    schema_match = re.fullmatch(r"SCHEMA\s+(.+)", target, re.IGNORECASE)
    if schema_match:
        schema_names = [item.strip().lower() for item in schema_match.group(1).split(",")]
        if not schema_names or any(
            re.fullmatch(r"[a-z_][a-z0-9_]*", name) is None for name in schema_names
        ):
            raise ValueError("unrecognized GRANT schema list")
        targets = [("SCHEMA", name) for name in schema_names]
    else:
        function_match = re.fullmatch(r"FUNCTION\s+(.+)", target, re.IGNORECASE)
        if function_match:
            targets = [("FUNCTION", normalize_sql_signature(function_match.group(1)))]
        else:
            table_target = re.sub(r"^TABLE\s+", "", target, flags=re.IGNORECASE).strip()
            table_match = re.fullmatch(
                r"([A-Za-z_][A-Za-z0-9_]*)\.([A-Za-z_][A-Za-z0-9_]*)",
                table_target,
            )
            if table_match is None:
                raise ValueError("unrecognized GRANT target")
            targets = [
                ("TABLE", f"{table_match.group(1).lower()}.{table_match.group(2).lower()}")
            ]
    roles = [role.strip().strip('"').lower() for role in match.group(3).split(",") if role.strip()]
    if not roles:
        raise ValueError("GRANT without grantee")
    return [
        (role, object_kind, object_name, privilege)
        for role in roles
        for object_kind, object_name in targets
        for privilege in privileges
    ]


def check_migrations(failures: list[str]) -> None:
    compose = ROOT / "docker-compose.yml"
    if not compose.is_file():
        failures.append("missing docker-compose.yml")
    else:
        compose_text = compose.read_text(encoding="utf-8")
        if "postgres:19-alpine3.25" not in compose_text:
            failures.append("docker-compose.yml must use postgres:19-alpine3.25")
        for forbidden in FORBIDDEN_DB_TAGS:
            if forbidden in compose_text.lower():
                failures.append("docker-compose.yml contains forbidden database tag")

    core_path = ROOT / "contracts/database/v1/core-schema.sql"
    migration_path = ROOT / "migrations/0001_core_schema.sql"
    if not core_path.is_file() or not migration_path.is_file():
        failures.append("missing core schema or migration 0001")
    else:
        def normalized_lines(text: str) -> list[str]:
            return text.replace("\r\n", "\n").replace("\r", "\n").split("\n")

        core_lines = normalized_lines(core_path.read_text(encoding="utf-8"))
        begin_indices = [i for i, line in enumerate(core_lines) if line.strip() == "BEGIN;"]
        commit_indices = [i for i, line in enumerate(core_lines) if line.strip() == "COMMIT;"]
        if len(begin_indices) != 1 or len(commit_indices) != 1:
            failures.append("contracts/database/v1/core-schema.sql must contain one BEGIN; and one COMMIT;")
            contract_body = None
        else:
            drop = {begin_indices[0], commit_indices[0]}
            contract_body = "\n".join(line for i, line in enumerate(core_lines) if i not in drop)

        migration_lines = normalized_lines(migration_path.read_text(encoding="utf-8"))
        if any(line.strip() in ("BEGIN;", "COMMIT;") for line in migration_lines):
            failures.append("migrations/0001_core_schema.sql must not contain BEGIN; or COMMIT;")
            migration_body = None
        else:
            migration_body = "\n".join(migration_lines)
        if contract_body is not None and migration_body is not None:
            contract_hash = hashlib.sha256(contract_body.encode("utf-8")).hexdigest()
            migration_hash = hashlib.sha256(migration_body.encode("utf-8")).hexdigest()
            if contract_hash != migration_hash:
                failures.append(
                    "migrations/0001_core_schema.sql drifted from contracts/database/v1/core-schema.sql: "
                    f"contract={contract_hash} migration={migration_hash}"
                )

    runtime_path = ROOT / "migrations/0002_wave0_runtime_support.sql"
    if not runtime_path.is_file():
        failures.append("missing migrations/0002_wave0_runtime_support.sql")
        return
    runtime_text = runtime_path.read_text(encoding="utf-8")
    flattened = re.sub(r"\s+", " ", runtime_text).lower()
    required_fragments = [
        "CREATE SCHEMA runtime;",
        "CREATE TABLE runtime.auth_sessions (",
        "token_hash BYTEA NOT NULL CHECK (octet_length(token_hash) = 32)",
        "ALTER TABLE runtime.auth_sessions ENABLE ROW LEVEL SECURITY;",
        "ALTER TABLE runtime.auth_sessions FORCE ROW LEVEL SECURITY;",
        "CREATE POLICY tenant_isolation ON runtime.auth_sessions",
        "CREATE TABLE runtime.idempotency_keys (",
        "CHECK (idempotency_key ~ '^[\\x21-\\x7E]{1,128}$')",
        "ALTER TABLE runtime.idempotency_keys ENABLE ROW LEVEL SECURITY;",
        "ALTER TABLE runtime.idempotency_keys FORCE ROW LEVEL SECURITY;",
        "CREATE POLICY idempotency_scope_isolation ON runtime.idempotency_keys",
    ]
    for fragment in required_fragments:
        if fragment.lower() not in flattened:
            failures.append(f"0002_wave0_runtime_support.sql missing invariant fragment: {fragment}")

    statements = split_sql_statements(runtime_text)
    allowed_statement_patterns = [
        r"^CREATE\s+ROLE\b",
        r"^CREATE\s+(?:OR\s+REPLACE\s+)?FUNCTION\b",
        r"^CREATE\s+SCHEMA\b",
        r"^CREATE\s+TABLE\b",
        r"^CREATE\s+INDEX\b",
        r"^CREATE\s+POLICY\b",
        r"^ALTER\s+FUNCTION\b",
        r"^ALTER\s+TABLE\b",
        r"^GRANT\b",
        r"^REVOKE\b",
    ]
    for statement in statements:
        if not any(re.match(pattern, statement, re.IGNORECASE) for pattern in allowed_statement_patterns):
            failures.append(
                "0002_wave0_runtime_support.sql contains an unexpected statement: "
                + statement[:80]
            )

    role_statements = [
        statement
        for statement in statements
        if re.match(r"^CREATE\s+ROLE\b", statement, re.IGNORECASE)
    ]
    expected_role_attributes = {
        "NOSUPERUSER",
        "NOCREATEDB",
        "NOCREATEROLE",
        "BYPASSRLS",
        "NOLOGIN",
    }
    if len(role_statements) != 1:
        failures.append(
            "0002_wave0_runtime_support.sql must declare exactly one CREATE ROLE, "
            f"found {len(role_statements)}"
        )
    else:
        role_match = re.match(r"^CREATE\s+ROLE\s+(\S+)(.*)$", role_statements[0], re.IGNORECASE)
        if role_match is None or role_match.group(1).strip('"').lower() != "jixia_auth_lookup":
            failures.append("jixia_auth_lookup role declaration is malformed or renamed")
        else:
            attributes = set(role_match.group(2).upper().split())
            if attributes != expected_role_attributes:
                failures.append(
                    "jixia_auth_lookup role attributes must be exactly "
                    f"{sorted(expected_role_attributes)}, found {sorted(attributes)}"
                )

    function_statements = [
        statement
        for statement in statements
        if re.match(r"^CREATE\s+(?:OR\s+REPLACE\s+)?FUNCTION\b", statement, re.IGNORECASE)
    ]
    expected_function_names = ["core.lookup_tenant_by_id", "core.lookup_tenant_by_slug"]
    found_function_names: list[str] = []
    for statement in function_statements:
        header = re.match(
            r"^CREATE\s+(?:OR\s+REPLACE\s+)?FUNCTION\s+([A-Za-z_][A-Za-z0-9_.]*)\s*\(",
            statement,
            re.IGNORECASE,
        )
        if header is None:
            failures.append("0002_wave0_runtime_support.sql has an unparseable CREATE FUNCTION")
            continue
        found_function_names.append(header.group(1).lower())
        if not re.search(r"\bSECURITY\s+DEFINER\b", statement, re.IGNORECASE):
            failures.append(f"function {header.group(1)} must be SECURITY DEFINER")
        if not re.search(r"\bSET\s+search_path\s*=\s*pg_catalog\b", statement, re.IGNORECASE):
            failures.append(f"function {header.group(1)} must set search_path = pg_catalog")
    if len(function_statements) != 2:
        failures.append(
            "0002_wave0_runtime_support.sql must declare exactly two functions "
            f"(case-insensitive), found {len(function_statements)}"
        )
    if sorted(found_function_names) != expected_function_names:
        failures.append(
            "0002_wave0_runtime_support.sql function set mismatch: "
            f"found {sorted(found_function_names)}"
        )
    if len(re.findall(r"\bSECURITY\s+DEFINER\b", " ".join(statements), re.IGNORECASE)) != 2:
        failures.append(
            "0002_wave0_runtime_support.sql must contain exactly two SECURITY DEFINER clauses"
        )

    expected_owner_alters = [
        ("core.lookup_tenant_by_id(core.jixia_uuidv7)", "jixia_auth_lookup"),
        ("core.lookup_tenant_by_slug(text)", "jixia_auth_lookup"),
    ]
    actual_owner_alters: list[tuple[str, str]] = []
    for statement in statements:
        if not re.match(r"^ALTER\s+FUNCTION\b", statement, re.IGNORECASE):
            continue
        owner_match = re.match(
            r"^ALTER\s+FUNCTION\s+(.+?)\s+OWNER\s+TO\s+([A-Za-z_][A-Za-z0-9_]*)\s*$",
            statement,
            re.IGNORECASE,
        )
        if owner_match is None:
            failures.append("unparseable ALTER FUNCTION OWNER statement in 0002 migration")
            continue
        actual_owner_alters.append(
            (
                normalize_sql_signature(owner_match.group(1)),
                owner_match.group(2).lower(),
            )
        )
    if sorted(actual_owner_alters) != expected_owner_alters:
        failures.append(
            "0002_wave0_runtime_support.sql function ownership mismatch: "
            f"found {sorted(actual_owner_alters)}"
        )

    expected_revokes = [
        ("core.lookup_tenant_by_id(core.jixia_uuidv7)", "PUBLIC"),
        ("core.lookup_tenant_by_slug(text)", "PUBLIC"),
    ]
    actual_revokes: list[tuple[str, str]] = []
    for statement in statements:
        if not re.match(r"^REVOKE\b", statement, re.IGNORECASE):
            continue
        revoke_match = re.match(
            r"^REVOKE\s+ALL(?:\s+PRIVILEGES)?\s+ON\s+FUNCTION\s+(.+?)\s+FROM\s+(.+?)\s*$",
            statement,
            re.IGNORECASE,
        )
        if revoke_match is None:
            failures.append("unparseable REVOKE statement in 0002 migration")
            continue
        function_name = normalize_sql_signature(revoke_match.group(1))
        for grantee in revoke_match.group(2).split(","):
            cleaned = grantee.strip().strip('"').upper()
            if cleaned:
                actual_revokes.append((function_name, cleaned))
    if sorted(actual_revokes) != expected_revokes:
        failures.append(
            "0002_wave0_runtime_support.sql function REVOKE set mismatch: "
            f"found {sorted(actual_revokes)}"
        )

    expected_grants = {
        ("jixia_auth_lookup", "SCHEMA", "core", "USAGE"),
        ("jixia_auth_lookup", "TABLE", "core.tenants", "SELECT"),
        ("jixia_app", "FUNCTION", "core.lookup_tenant_by_slug(text)", "EXECUTE"),
        ("jixia_app", "FUNCTION", "core.lookup_tenant_by_id(core.jixia_uuidv7)", "EXECUTE"),
        ("jixia_app", "SCHEMA", "runtime", "USAGE"),
        ("jixia_app", "TABLE", "runtime.auth_sessions", "SELECT"),
        ("jixia_app", "TABLE", "runtime.auth_sessions", "INSERT"),
        ("jixia_app", "TABLE", "runtime.auth_sessions", "UPDATE"),
        ("jixia_app", "TABLE", "runtime.idempotency_keys", "SELECT"),
        ("jixia_app", "TABLE", "runtime.idempotency_keys", "INSERT"),
        ("jixia_app", "TABLE", "runtime.idempotency_keys", "DELETE"),
    }
    actual_grants: list[tuple[str, str, str, str]] = []
    for statement in statements:
        if not re.match(r"^GRANT\b", statement, re.IGNORECASE):
            continue
        if re.search(r"\bWITH\s+GRANT\s+OPTION\b", statement, re.IGNORECASE):
            failures.append("GRANT ... WITH GRANT OPTION is forbidden in 0002 migration")
        try:
            actual_grants.extend(parse_grant_statement(statement))
        except ValueError as error:
            failures.append(f"unparseable GRANT statement in 0002 migration: {error}")
    actual_grant_set = set(actual_grants)
    if len(actual_grants) != len(actual_grant_set) or actual_grant_set != expected_grants:
        missing = sorted(expected_grants - actual_grant_set)
        extra = sorted(actual_grant_set - expected_grants)
        failures.append(
            "0002_wave0_runtime_support.sql GRANT set mismatch: "
            f"missing={missing} extra={extra}"
        )

    if re.search(r"\bPASSWORD\b", runtime_text, re.IGNORECASE):
        failures.append("migration SQL must not contain hardcoded passwords")
    if re.search(r"\b(?:BEGIN|COMMIT)\s*;", runtime_text, re.IGNORECASE):
        failures.append("migrations must not contain explicit BEGIN/COMMIT; SQLx wraps transactions")

    approval_path = ROOT / "migrations/0003_wave2_approval_requests.sql"
    if not approval_path.is_file():
        failures.append("missing migrations/0003_wave2_approval_requests.sql")
    else:
        approval_text = approval_path.read_text(encoding="utf-8")
        approval_flat = re.sub(r"\s+", " ", approval_text).lower()
        approval_fragments = [
            "CREATE TABLE runtime.approval_requests (",
            "status IN ('pending', 'approved', 'rejected', 'expired')",
            "correlation_id UUID NOT NULL",
            "CONSTRAINT approval_requests_tenant_id_key UNIQUE (tenant_id, id)",
            "CONSTRAINT approval_requests_decision_consistency_check CHECK",
            "CONSTRAINT approval_requests_tenant_fkey FOREIGN KEY (tenant_id) REFERENCES core.tenants(id)",
            "CONSTRAINT approval_requests_requester_fkey FOREIGN KEY (tenant_id, requester_principal_id) REFERENCES core.principals(tenant_id, id)",
            "CONSTRAINT approval_requests_space_fkey FOREIGN KEY (tenant_id, space_id) REFERENCES core.spaces(tenant_id, id)",
            "CONSTRAINT approval_requests_resource_fkey FOREIGN KEY (tenant_id, resource_id) REFERENCES core.resources(tenant_id, id)",
            "CONSTRAINT approval_requests_decided_by_fkey FOREIGN KEY (tenant_id, decided_by_principal_id) REFERENCES core.principals(tenant_id, id)",
            "ALTER TABLE runtime.approval_requests ENABLE ROW LEVEL SECURITY;",
            "ALTER TABLE runtime.approval_requests FORCE ROW LEVEL SECURITY;",
            "CREATE POLICY approval_requests_tenant_isolation ON runtime.approval_requests",
            "REVOKE ALL ON runtime.approval_requests FROM PUBLIC;",
            "GRANT SELECT, INSERT, UPDATE ON runtime.approval_requests TO jixia_app;",
        ]
        for fragment in approval_fragments:
            if fragment.lower() not in approval_flat:
                failures.append(
                    f"0003_wave2_approval_requests.sql missing invariant fragment: {fragment}"
                )
        if not re.search(
            r"CREATE POLICY approval_requests_tenant_isolation ON runtime\.approval_requests\s+"
            r"USING\s+\([^;]*app\.current_tenant_id[^;]*\)\s+"
            r"WITH CHECK\s+\([^;]*app\.current_tenant_id[^;]*\);",
            approval_text,
            re.DOTALL | re.IGNORECASE,
        ):
            failures.append(
                "0003_wave2_approval_requests.sql policy must use fail-closed tenant_isolation USING/WITH CHECK"
            )
        approval_statements = split_sql_statements(approval_text)
        approval_allowed_patterns = [
            r"^CREATE\s+TABLE\b",
            r"^CREATE\s+INDEX\b",
            r"^ALTER\s+TABLE\b",
            r"^CREATE\s+POLICY\b",
            r"^GRANT\b",
            r"^REVOKE\b",
        ]
        expected_approval_grants = {
            ("jixia_app", "TABLE", "runtime.approval_requests", "SELECT"),
            ("jixia_app", "TABLE", "runtime.approval_requests", "INSERT"),
            ("jixia_app", "TABLE", "runtime.approval_requests", "UPDATE"),
        }
        actual_approval_grants: list[tuple[str, str, str, str]] = []
        for statement in approval_statements:
            if not any(
                re.match(pattern, statement, re.IGNORECASE)
                for pattern in approval_allowed_patterns
            ):
                failures.append(
                    "0003_wave2_approval_requests.sql contains an unexpected statement: "
                    + statement[:80]
                )
                continue
            stripped = statement.strip()
            lower = stripped.lower()
            if lower.startswith("create table"):
                if not re.match(
                    r"^CREATE\s+TABLE\s+runtime\.approval_requests\b",
                    stripped,
                    re.IGNORECASE,
                ):
                    failures.append(
                        "0003_wave2_approval_requests.sql must only create runtime.approval_requests"
                    )
            elif lower.startswith("create index"):
                if "runtime.approval_requests" not in lower:
                    failures.append(
                        "0003_wave2_approval_requests.sql index must target runtime.approval_requests"
                    )
            elif lower.startswith("alter table") or lower.startswith("create policy"):
                if "runtime.approval_requests" not in lower:
                    failures.append(
                        "0003_wave2_approval_requests.sql must only alter policy on runtime.approval_requests"
                    )
                if re.search(r"\b(?:core|public)\.", lower):
                    failures.append(
                        "0003_wave2_approval_requests.sql must not modify core or public schemas"
                    )
            elif lower.startswith("grant"):
                if re.search(r"\bWITH\s+GRANT\s+OPTION\b", stripped, re.IGNORECASE):
                    failures.append("GRANT ... WITH GRANT OPTION is forbidden in 0003 migration")
                try:
                    for grant in parse_grant_statement(stripped):
                        if grant[1] != "TABLE" or grant[2] != "runtime.approval_requests":
                            failures.append(
                                "0003_wave2_approval_requests.sql GRANT targets a forbidden object: "
                                + str(grant)
                            )
                        actual_approval_grants.append(grant)
                except ValueError as error:
                    failures.append(
                        f"unparseable GRANT statement in 0003 migration: {error}"
                    )
            elif lower.startswith("revoke"):
                if not re.fullmatch(
                    r"REVOKE\s+ALL\s+ON\s+runtime\.approval_requests\s+FROM\s+PUBLIC\s*",
                    stripped,
                    re.IGNORECASE,
                ):
                    failures.append(
                        "0003_wave2_approval_requests.sql only allows REVOKE ALL ON runtime.approval_requests FROM PUBLIC"
                    )
        if len(actual_approval_grants) != len(set(actual_approval_grants)) or set(
            actual_approval_grants
        ) != expected_approval_grants:
            failures.append(
                "0003_wave2_approval_requests.sql GRANT set mismatch: "
                f"found={sorted(set(actual_approval_grants))}"
            )
        if re.search(r"\bPASSWORD\b", approval_text, re.IGNORECASE):
            failures.append("0003 migration SQL must not contain hardcoded passwords")
        if re.search(r"\b(?:BEGIN|COMMIT)\s*;", approval_text, re.IGNORECASE):
            failures.append("migrations must not contain explicit BEGIN/COMMIT; SQLx wraps transactions")


def check_migration_0004(failures: list[str]) -> None:
    path = ROOT / "migrations/0004_wave3_outbox_dispatch.sql"
    if not path.is_file():
        failures.append("missing migrations/0004_wave3_outbox_dispatch.sql")
        return
    text = path.read_text(encoding="utf-8")
    flat = re.sub(r"\s+", " ", text).lower()
    required_fragments = [
        "CREATE ROLE jixia_outbox_worker NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS NOLOGIN;",
        "GRANT USAGE ON SCHEMA core TO jixia_outbox_worker;",
        "GRANT USAGE ON SCHEMA runtime TO jixia_outbox_worker;",
        "GRANT SELECT, DELETE ON core.outbox_events TO jixia_outbox_worker;",
        "CREATE TABLE runtime.outbox_consumer_receipts (",
        "tenant_id core.jixia_uuidv7 NOT NULL",
        "consumer_name TEXT NOT NULL CHECK (",
        "consumer_name ~ '^[a-z][a-z0-9_]*(\\.[a-z][a-z0-9_]*)*$'",
        "AND char_length(consumer_name) BETWEEN 1 AND 128",
        "event_id core.jixia_uuidv7 NOT NULL",
        "PRIMARY KEY (tenant_id, consumer_name, event_id)",
        "CONSTRAINT outbox_consumer_receipts_tenant_fkey FOREIGN KEY (tenant_id) REFERENCES core.tenants(id) ON DELETE RESTRICT",
        "CONSTRAINT outbox_consumer_receipts_event_fkey FOREIGN KEY (tenant_id, event_id) REFERENCES core.outbox_events(tenant_id, id) ON DELETE CASCADE",
        "CREATE INDEX outbox_consumer_receipts_tenant_processed_idx ON runtime.outbox_consumer_receipts (tenant_id, processed_at);",
        "ALTER TABLE runtime.outbox_consumer_receipts ENABLE ROW LEVEL SECURITY;",
        "ALTER TABLE runtime.outbox_consumer_receipts FORCE ROW LEVEL SECURITY;",
        "CREATE POLICY outbox_consumer_receipts_tenant_isolation ON runtime.outbox_consumer_receipts FOR ALL",
        "REVOKE ALL ON runtime.outbox_consumer_receipts FROM PUBLIC;",
        "GRANT SELECT, INSERT ON runtime.outbox_consumer_receipts TO jixia_app;",
        "GRANT SELECT, DELETE ON runtime.outbox_consumer_receipts TO jixia_outbox_worker;",
        "CREATE FUNCTION runtime.outbox_dispatch_tenants()",
        "CREATE FUNCTION runtime.outbox_next_due_at()",
        "CREATE FUNCTION runtime.outbox_retention_tenants(p_dispatched_before TIMESTAMPTZ)",
        "CREATE FUNCTION runtime.prune_dispatched_outbox(",
        "NULLIF(current_setting('app.current_tenant_id', true), '')::uuid = p_tenant_id",
        "o.status = 'dispatched'",
        "o.dispatched_at IS NOT NULL",
        "o.dispatched_at < p_dispatched_before",
        "DELETE FROM runtime.outbox_consumer_receipts AS r",
        "DELETE FROM core.outbox_events AS o",
    ]
    for fragment in required_fragments:
        if fragment.lower() not in flat:
            failures.append(
                f"0004_wave3_outbox_dispatch.sql missing invariant fragment: {fragment}"
            )
    if not re.search(
        r"CREATE POLICY outbox_consumer_receipts_tenant_isolation\s+ON runtime\.outbox_consumer_receipts\s+"
        r"FOR ALL\s+USING \(tenant_id = NULLIF\(current_setting\('app\.current_tenant_id', true\), ''\)::uuid\)\s+"
        r"WITH CHECK \(tenant_id = NULLIF\(current_setting\('app\.current_tenant_id', true\), ''\)::uuid\);",
        text,
        re.DOTALL | re.IGNORECASE,
    ):
        failures.append(
            "0004_wave3_outbox_dispatch.sql policy must use fail-closed tenant_isolation USING/WITH CHECK"
        )
    if re.search(r"\bPASSWORD\b", text, re.IGNORECASE):
        failures.append("0004 migration SQL must not contain hardcoded passwords")
    if re.search(r"\b(?:BEGIN|COMMIT)\s*;", text, re.IGNORECASE):
        failures.append("migrations must not contain explicit BEGIN/COMMIT; SQLx wraps transactions")

    statements = split_sql_statements(text)
    allowed_patterns = [
        r"^CREATE\s+ROLE\b",
        r"^GRANT\b",
        r"^REVOKE\b",
        r"^CREATE\s+TABLE\b",
        r"^CREATE\s+INDEX\b",
        r"^ALTER\s+TABLE\b",
        r"^CREATE\s+POLICY\b",
        r"^CREATE\s+(?:OR\s+REPLACE\s+)?FUNCTION\b",
        r"^ALTER\s+FUNCTION\b",
    ]
    role_statements = []
    function_statements = []
    expected_functions = [
        "runtime.outbox_dispatch_tenants",
        "runtime.outbox_next_due_at",
        "runtime.outbox_retention_tenants",
        "runtime.prune_dispatched_outbox",
    ]
    found_functions: list[str] = []
    expected_function_signatures = {
        "runtime.outbox_dispatch_tenants()",
        "runtime.outbox_next_due_at()",
        "runtime.outbox_retention_tenants(timestamptz)",
        "runtime.prune_dispatched_outbox(core.jixia_uuidv7,timestamptz)",
    }
    actual_owner_alters: list[tuple[str, str]] = []
    actual_revokes: list[tuple[str, str]] = []
    actual_grants: list[tuple[str, str, str, str]] = []
    for statement in statements:
        stripped = statement.strip()
        lower = stripped.lower()
        if not any(re.match(pattern, stripped, re.IGNORECASE) for pattern in allowed_patterns):
            failures.append(
                "0004_wave3_outbox_dispatch.sql contains an unexpected statement: "
                + stripped[:80]
            )
            continue
        if lower.startswith("create role"):
            role_statements.append(stripped)
            continue
        if lower.startswith("create table"):
            if not re.match(
                r"^CREATE\s+TABLE\s+runtime\.outbox_consumer_receipts\s*\(",
                stripped,
                re.IGNORECASE,
            ):
                failures.append(
                    "0004_wave3_outbox_dispatch.sql must only create runtime.outbox_consumer_receipts"
                )
            if re.search(r"\bpublic\.", lower):
                failures.append(
                    "0004_wave3_outbox_dispatch.sql must not create or reference public schema tables"
                )
            continue
        if lower.startswith("create index"):
            if not re.search(
                r"\bON\s+runtime\.outbox_consumer_receipts\b",
                stripped,
                re.IGNORECASE,
            ):
                failures.append(
                    "0004_wave3_outbox_dispatch.sql index must target runtime.outbox_consumer_receipts"
                )
            if re.search(r"\b(?:core|public)\.", lower):
                failures.append(
                    "0004_wave3_outbox_dispatch.sql index must not touch core or public schemas"
                )
            continue
        if lower.startswith("alter table"):
            if not re.match(
                r"^ALTER\s+TABLE\s+runtime\.outbox_consumer_receipts\b",
                stripped,
                re.IGNORECASE,
            ):
                failures.append(
                    "0004_wave3_outbox_dispatch.sql must only alter runtime.outbox_consumer_receipts"
                )
            if re.search(r"\b(?:core|public)\.", lower):
                failures.append(
                    "0004_wave3_outbox_dispatch.sql must not modify core or public schemas"
                )
            continue
        if lower.startswith("create policy"):
            if not re.match(
                r"^CREATE\s+POLICY\s+outbox_consumer_receipts_tenant_isolation\s+ON\s+runtime\.outbox_consumer_receipts\b",
                stripped,
                re.IGNORECASE,
            ):
                failures.append(
                    "0004_wave3_outbox_dispatch.sql must only create the receipt tenant isolation policy"
                )
            if re.search(r"\b(?:core|public)\.", lower):
                failures.append(
                    "0004_wave3_outbox_dispatch.sql policy must not touch core or public schemas"
                )
            continue
        if re.match(r"^CREATE\s+(?:OR\s+REPLACE\s+)?FUNCTION\b", stripped, re.IGNORECASE):
            function_statements.append(stripped)
            header = re.match(
                r"^CREATE\s+(?:OR\s+REPLACE\s+)?FUNCTION\s+([A-Za-z_][A-Za-z0-9_.]*)\s*\(",
                stripped,
                re.IGNORECASE,
            )
            if header is None:
                failures.append("0004_wave3_outbox_dispatch.sql has an unparseable CREATE FUNCTION")
                continue
            found_functions.append(header.group(1).lower())
            if not re.search(r"\bSECURITY\s+DEFINER\b", stripped, re.IGNORECASE):
                failures.append(f"function {header.group(1)} must be SECURITY DEFINER")
            if not re.search(r"\bSET\s+search_path\s*=\s*pg_catalog\b", stripped, re.IGNORECASE):
                failures.append(f"function {header.group(1)} must set search_path = pg_catalog")
            continue
        if lower.startswith("alter function"):
            owner_match = re.match(
                r"^ALTER\s+FUNCTION\s+(.+?)\s+OWNER\s+TO\s+([A-Za-z_][A-Za-z0-9_]*)\s*$",
                stripped,
                re.IGNORECASE,
            )
            if owner_match is None:
                failures.append("unparseable ALTER FUNCTION OWNER statement in 0004 migration")
                continue
            actual_owner_alters.append(
                (
                    normalize_sql_signature(owner_match.group(1)),
                    owner_match.group(2).lower(),
                )
            )
            continue
        if lower.startswith("revoke"):
            revoke_match = re.match(
                r"^REVOKE\s+ALL(?:\s+PRIVILEGES)?\s+ON\s+(?:FUNCTION\s+)?(.+?)\s+FROM\s+(.+?)\s*$",
                stripped,
                re.IGNORECASE,
            )
            if revoke_match is None:
                failures.append("unparseable REVOKE statement in 0004 migration")
                continue
            target = revoke_match.group(1)
            target_key = (
                normalize_sql_signature(target)
                if "(" in target
                else target.strip().strip('"').lower()
            )
            for grantee in revoke_match.group(2).split(","):
                cleaned = grantee.strip().strip('"').upper()
                if cleaned:
                    actual_revokes.append((target_key, cleaned))
            continue
        if lower.startswith("grant"):
            if re.search(r"\bWITH\s+GRANT\s+OPTION\b", stripped, re.IGNORECASE):
                failures.append("GRANT ... WITH GRANT OPTION is forbidden in 0004 migration")
            try:
                grants = parse_grant_statement(stripped)
            except ValueError as error:
                failures.append(f"unparseable GRANT statement in 0004 migration: {error}")
                continue
            for grant in grants:
                if grant[0] == "public":
                    failures.append(
                        "0004_wave3_outbox_dispatch.sql must not grant privileges to PUBLIC"
                    )
                actual_grants.append(grant)
            continue

    if len(role_statements) != 1:
        failures.append(
            "0004_wave3_outbox_dispatch.sql must declare exactly one CREATE ROLE, "
            f"found {len(role_statements)}"
        )
    else:
        role_match = re.match(r"^CREATE\s+ROLE\s+(\S+)(.*)$", role_statements[0], re.IGNORECASE)
        if role_match is None or role_match.group(1).strip('"').lower() != "jixia_outbox_worker":
            failures.append("jixia_outbox_worker role declaration is malformed or renamed")
        else:
            attributes = set(role_match.group(2).upper().split())
            expected_role_attributes = {
                "NOSUPERUSER",
                "NOCREATEDB",
                "NOCREATEROLE",
                "BYPASSRLS",
                "NOLOGIN",
            }
            if attributes != expected_role_attributes:
                failures.append(
                    "jixia_outbox_worker role attributes must be exactly "
                    f"{sorted(expected_role_attributes)}, found {sorted(attributes)}"
                )
    if len(function_statements) != 4:
        failures.append(
            "0004_wave3_outbox_dispatch.sql must declare exactly four functions "
            f"(case-insensitive), found {len(function_statements)}"
        )
    if sorted(found_functions) != expected_functions:
        failures.append(
            "0004_wave3_outbox_dispatch.sql function set mismatch: "
            f"found {sorted(found_functions)}"
        )
    expected_owner_alters = [
        (signature, "jixia_outbox_worker")
        for signature in sorted(expected_function_signatures)
    ]
    if sorted(actual_owner_alters) != expected_owner_alters:
        failures.append(
            "0004_wave3_outbox_dispatch.sql function ownership mismatch: "
            f"found {sorted(actual_owner_alters)}"
        )
    expected_revokes = sorted(
        [("runtime.outbox_consumer_receipts", "PUBLIC")]
        + [(signature, "PUBLIC") for signature in expected_function_signatures]
    )
    if sorted(actual_revokes) != expected_revokes:
        failures.append(
            "0004_wave3_outbox_dispatch.sql REVOKE set mismatch: "
            f"found {sorted(actual_revokes)}"
        )
    expected_grants = {
        ("jixia_outbox_worker", "SCHEMA", "core", "USAGE"),
        ("jixia_outbox_worker", "SCHEMA", "runtime", "USAGE"),
        ("jixia_outbox_worker", "TABLE", "core.outbox_events", "SELECT"),
        ("jixia_outbox_worker", "TABLE", "core.outbox_events", "DELETE"),
        ("jixia_app", "TABLE", "runtime.outbox_consumer_receipts", "SELECT"),
        ("jixia_app", "TABLE", "runtime.outbox_consumer_receipts", "INSERT"),
        ("jixia_outbox_worker", "TABLE", "runtime.outbox_consumer_receipts", "SELECT"),
        ("jixia_outbox_worker", "TABLE", "runtime.outbox_consumer_receipts", "DELETE"),
        ("jixia_app", "FUNCTION", "runtime.outbox_dispatch_tenants()", "EXECUTE"),
        ("jixia_app", "FUNCTION", "runtime.outbox_next_due_at()", "EXECUTE"),
        ("jixia_app", "FUNCTION", "runtime.outbox_retention_tenants(timestamptz)", "EXECUTE"),
        (
            "jixia_app",
            "FUNCTION",
            "runtime.prune_dispatched_outbox(core.jixia_uuidv7,timestamptz)",
            "EXECUTE",
        ),
    }
    actual_grant_set = set(actual_grants)
    if len(actual_grants) != len(actual_grant_set) or actual_grant_set != expected_grants:
        missing = sorted(expected_grants - actual_grant_set)
        extra = sorted(actual_grant_set - expected_grants)
        failures.append(
            "0004_wave3_outbox_dispatch.sql GRANT set mismatch: "
            f"missing={missing} extra={extra}"
        )


def check_migration_0005(failures: list[str]) -> None:
    path = ROOT / "migrations/0005_wave4_audit_retention.sql"
    if not path.is_file():
        failures.append("missing migrations/0005_wave4_audit_retention.sql")
        return
    text = path.read_text(encoding="utf-8")
    flat = re.sub(r"\s+", " ", text).lower()
    required_fragments = [
        "CREATE ROLE jixia_audit_retention NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS NOLOGIN;",
        "GRANT USAGE ON SCHEMA core, runtime TO jixia_audit_retention;",
        "GRANT SELECT, INSERT, DELETE ON core.audit_logs TO jixia_audit_retention;",
        "GRANT SELECT ON core.tenants TO jixia_audit_retention;",
        "CREATE OR REPLACE FUNCTION core.prevent_audit_log_mutation()",
        "SET search_path = pg_catalog",
        "TG_OP = 'DELETE'",
        "current_user = 'jixia_audit_retention'",
        "pg_catalog.current_setting('jixia.audit_retention_purge', true) = 'on'",
        "OLD.occurred_at < (pg_catalog.now() - interval '365 days')",
        "USING ERRCODE = '42501'",
        "CREATE TABLE runtime.audit_archive_batches (",
        "id core.jixia_uuidv7 PRIMARY KEY DEFAULT uuidv7()",
        "tenant_id core.jixia_uuidv7 NOT NULL REFERENCES core.tenants (id) ON DELETE RESTRICT",
        "cutoff_occurred_at TIMESTAMPTZ NOT NULL",
        "row_count BIGINT NOT NULL CHECK (row_count > 0)",
        "min_occurred_at TIMESTAMPTZ NOT NULL",
        "min_audit_id core.jixia_uuidv7 NOT NULL",
        "max_occurred_at TIMESTAMPTZ NOT NULL",
        "max_audit_id core.jixia_uuidv7 NOT NULL",
        "sha256_hex TEXT NOT NULL CHECK (sha256_hex ~ '^[0-9a-f]{64}$')",
        "archive_uri TEXT NOT NULL CHECK (length(archive_uri) BETWEEN 1 AND 1024)",
        "status TEXT NOT NULL CHECK (status IN ('exported', 'purged'))",
        "exported_at TIMESTAMPTZ NOT NULL DEFAULT now()",
        "purged_at TIMESTAMPTZ",
        "purged_rows BIGINT NOT NULL DEFAULT 0 CHECK (purged_rows >= 0)",
        "(min_occurred_at < max_occurred_at) OR (min_occurred_at = max_occurred_at AND min_audit_id <= max_audit_id)",
        "max_occurred_at < cutoff_occurred_at",
        "(status = 'exported' AND purged_at IS NULL) OR (status = 'purged' AND purged_at IS NOT NULL)",
        "purged_rows <= row_count",
        "CREATE INDEX audit_archive_batches_tenant_status_idx ON runtime.audit_archive_batches (tenant_id, status, exported_at DESC);",
        "ALTER TABLE runtime.audit_archive_batches ENABLE ROW LEVEL SECURITY;",
        "ALTER TABLE runtime.audit_archive_batches FORCE ROW LEVEL SECURITY;",
        "CREATE POLICY audit_archive_batches_tenant_isolation ON runtime.audit_archive_batches FOR ALL",
        "REVOKE ALL ON runtime.audit_archive_batches FROM PUBLIC;",
        "GRANT SELECT, INSERT, UPDATE ON runtime.audit_archive_batches TO jixia_audit_retention;",
        "CREATE FUNCTION runtime.audit_retention_tenants(p_cutoff TIMESTAMPTZ)",
        "CREATE FUNCTION runtime.export_expired_audit_batch(",
        "CREATE FUNCTION runtime.register_audit_archive_batch(",
        "p_batch_id core.jixia_uuidv7",
        "p_tenant_id core.jixia_uuidv7",
        "p_cutoff TIMESTAMPTZ",
        "p_row_count BIGINT",
        "p_min_occurred_at TIMESTAMPTZ",
        "p_min_audit_id core.jixia_uuidv7",
        "p_max_occurred_at TIMESTAMPTZ",
        "p_max_audit_id core.jixia_uuidv7",
        "p_sha256_hex TEXT",
        "p_archive_uri TEXT",
        "CREATE FUNCTION runtime.purge_archived_audit_chunk(",
        "p_chunk_limit INTEGER",
        "p_correlation_id UUID",
        "PERFORM pg_catalog.pg_advisory_xact_lock(",
        "hashtextextended('jixia.audit_retention:' || p_tenant_id::text, 0)",
        "SELECT b.status,",
        "WHERE b.id = p_batch_id",
        "p_limit < 1 OR p_limit > 5000",
        "p_chunk_limit < 1 OR p_chunk_limit > 5000",
        "PERFORM pg_catalog.set_config('jixia.audit_retention_purge', 'on', true);",
        "WITH target AS (",
        "DELETE FROM core.audit_logs AS a",
        "USING target AS t",
        "RETURNING a.id",
        "SELECT count(*) INTO v_deleted FROM deleted;",
        "v_purged_rows + v_deleted > v_row_count",
        "v_cutoff_occurred_at > pg_catalog.now() - interval '365 days'",
        "IF v_status = 'purged' THEN",
        "status = 'purged'",
        "purged_at = pg_catalog.now()",
        "action,",
        "'audit.retention.purged'",
        "'audit_log'",
        "'maintenance.audit_retention_purged'",
        "batch_completed",
    ]
    for fragment in required_fragments:
        if fragment.lower() not in flat:
            failures.append(
                f"0005_wave4_audit_retention.sql missing invariant fragment: {fragment}"
            )
    if re.search(
        r"CREATE POLICY audit_archive_batches_tenant_isolation\s+ON runtime\.audit_archive_batches\s+"
        r"FOR ALL\s+USING \(tenant_id = NULLIF\(current_setting\('app\.current_tenant_id', true\), ''\)::uuid\)\s+"
        r"WITH CHECK \(tenant_id = NULLIF\(current_setting\('app\.current_tenant_id', true\), ''\)::uuid\);",
        text,
        re.DOTALL | re.IGNORECASE,
    ) is None:
        failures.append(
            "0005_wave4_audit_retention.sql policy must use fail-closed tenant_isolation USING/WITH CHECK"
        )
    if re.search(r"\bPASSWORD\b", text, re.IGNORECASE):
        failures.append("0005 migration SQL must not contain hardcoded passwords")
    if re.search(r"\b(?:BEGIN|COMMIT)\s*;", text, re.IGNORECASE):
        failures.append("migrations must not contain explicit BEGIN/COMMIT; SQLx wraps transactions")
    if re.search(r"\bWITH\s+GRANT\s+OPTION\b", text, re.IGNORECASE):
        failures.append("GRANT ... WITH GRANT OPTION is forbidden in 0005 migration")
    if re.search(r"\bFOR\s+UPDATE\s+SKIP\s+LOCKED\b", text, re.IGNORECASE):
        failures.append(
            "0005 migration must not use FOR UPDATE SKIP LOCKED because jixia_audit_retention has zero UPDATE privilege"
        )
    if re.search(r"\bUPDATE\b[^;]*\bON\s+core\.audit_logs\b", text, re.IGNORECASE | re.DOTALL):
        failures.append(
            "0005 migration must not grant any table-level or column-level UPDATE on core.audit_logs"
        )
    if re.search(r"\bUPDATE\s+core\.audit_logs\b", text, re.IGNORECASE):
        failures.append("0005 migration must not update core.audit_logs")

    statements = split_sql_statements(text)
    allowed_patterns = [
        r"^CREATE\s+ROLE\b",
        r"^GRANT\b",
        r"^REVOKE\b",
        r"^CREATE\s+TABLE\b",
        r"^CREATE\s+INDEX\b",
        r"^ALTER\s+TABLE\b",
        r"^CREATE\s+POLICY\b",
        r"^CREATE\s+(?:OR\s+REPLACE\s+)?FUNCTION\b",
        r"^ALTER\s+FUNCTION\b",
    ]
    expected_runtime_functions = {
        "runtime.audit_retention_tenants": (
            "create function runtime.audit_retention_tenants(p_cutoff timestamptz)"
        ),
        "runtime.export_expired_audit_batch": (
            "create function runtime.export_expired_audit_batch(p_tenant_id core.jixia_uuidv7, "
            "p_cutoff timestamptz, p_after_occurred_at timestamptz, p_after_id core.jixia_uuidv7, p_limit integer)"
        ),
        "runtime.register_audit_archive_batch": (
            "create function runtime.register_audit_archive_batch(p_batch_id core.jixia_uuidv7, "
            "p_tenant_id core.jixia_uuidv7, p_cutoff timestamptz, p_row_count bigint, "
            "p_min_occurred_at timestamptz, p_min_audit_id core.jixia_uuidv7, "
            "p_max_occurred_at timestamptz, p_max_audit_id core.jixia_uuidv7, "
            "p_sha256_hex text, p_archive_uri text)"
        ),
        "runtime.purge_archived_audit_chunk": (
            "create function runtime.purge_archived_audit_chunk(p_batch_id core.jixia_uuidv7, "
            "p_tenant_id core.jixia_uuidv7, p_chunk_limit integer, p_correlation_id uuid)"
        ),
    }
    expected_function_signatures = {
        "runtime.audit_retention_tenants(timestamptz)",
        "runtime.export_expired_audit_batch(core.jixia_uuidv7,timestamptz,timestamptz,core.jixia_uuidv7,integer)",
        (
            "runtime.register_audit_archive_batch(core.jixia_uuidv7,core.jixia_uuidv7,"
            "timestamptz,bigint,timestamptz,core.jixia_uuidv7,timestamptz,core.jixia_uuidv7,text,text)"
        ),
        "runtime.purge_archived_audit_chunk(core.jixia_uuidv7,core.jixia_uuidv7,integer,uuid)",
    }
    role_statements: list[str] = []
    runtime_function_statements: list[str] = []
    trigger_function_statements: list[str] = []
    found_runtime_functions: list[str] = []
    actual_owner_alters: list[tuple[str, str]] = []
    actual_revokes: list[tuple[str, str]] = []
    actual_grants: list[tuple[str, str, str, str]] = []
    for statement in statements:
        stripped = statement.strip()
        lower = stripped.lower()
        if not any(re.match(pattern, stripped, re.IGNORECASE) for pattern in allowed_patterns):
            failures.append(
                "0005_wave4_audit_retention.sql contains an unexpected statement: "
                + stripped[:80]
            )
            continue
        if lower.startswith("create role"):
            role_statements.append(stripped)
            continue
        if lower.startswith("create table"):
            if not re.match(
                r"^CREATE\s+TABLE\s+runtime\.audit_archive_batches\s*\(",
                stripped,
                re.IGNORECASE,
            ):
                failures.append(
                    "0005_wave4_audit_retention.sql must only create runtime.audit_archive_batches"
                )
            if re.search(r"\bpublic\.", lower):
                failures.append(
                    "0005_wave4_audit_retention.sql must not create or reference public schema tables"
                )
            continue
        if lower.startswith("create index"):
            if not re.match(
                r"^CREATE\s+INDEX\s+audit_archive_batches_tenant_status_idx\s+ON\s+runtime\.audit_archive_batches\s*\(",
                stripped,
                re.IGNORECASE,
            ):
                failures.append(
                    "0005_wave4_audit_retention.sql index must target runtime.audit_archive_batches"
                )
            if re.search(r"\b(?:core|public)\.", lower):
                failures.append(
                    "0005_wave4_audit_retention.sql index must not touch core or public schemas"
                )
            continue
        if lower.startswith("alter table"):
            if not re.match(
                r"^ALTER\s+TABLE\s+runtime\.audit_archive_batches\s+(?:ENABLE|FORCE)\s+ROW\s+LEVEL\s+SECURITY\s*$",
                stripped,
                re.IGNORECASE,
            ):
                failures.append(
                    "0005_wave4_audit_retention.sql may only ENABLE/FORCE RLS on runtime.audit_archive_batches"
                )
            if re.search(r"\b(?:core|public)\.", lower):
                failures.append(
                    "0005_wave4_audit_retention.sql must not modify core or public schemas"
                )
            continue
        if lower.startswith("create policy"):
            if not re.match(
                r"^CREATE\s+POLICY\s+audit_archive_batches_tenant_isolation\s+ON\s+runtime\.audit_archive_batches\b",
                stripped,
                re.IGNORECASE,
            ):
                failures.append(
                    "0005_wave4_audit_retention.sql must only create the archive batches tenant isolation policy"
                )
            if re.search(r"\b(?:core|public)\.", lower):
                failures.append(
                    "0005_wave4_audit_retention.sql policy must not touch core or public schemas"
                )
            continue
        if re.match(r"^CREATE\s+(?:OR\s+REPLACE\s+)?FUNCTION\b", stripped, re.IGNORECASE):
            if lower.startswith("create or replace function core.prevent_audit_log_mutation()"):
                trigger_function_statements.append(stripped)
                if re.search(r"\bSECURITY\s+DEFINER\b", stripped, re.IGNORECASE):
                    failures.append(
                        "core.prevent_audit_log_mutation must remain SECURITY INVOKER"
                    )
                if not re.search(r"\bSET\s+search_path\s*=\s*pg_catalog\b", stripped, re.IGNORECASE):
                    failures.append(
                        "core.prevent_audit_log_mutation must set search_path = pg_catalog"
                    )
                continue
            lowered_statement = re.sub(r"\s+", " ", stripped).lower()
            lowered_statement = re.sub(r"\(\s+", "(", lowered_statement)
            lowered_statement = re.sub(r"\s+\)", ")", lowered_statement)
            matched_name = None
            for name, expected_header in expected_runtime_functions.items():
                if lowered_statement.startswith(expected_header):
                    matched_name = name
                    break
            if matched_name is None:
                failures.append(
                    "0005_wave4_audit_retention.sql has an unexpected or malformed CREATE FUNCTION: "
                    + stripped[:120]
                )
                continue
            found_runtime_functions.append(matched_name)
            runtime_function_statements.append(stripped)
            if not re.search(r"\bSECURITY\s+DEFINER\b", stripped, re.IGNORECASE):
                failures.append(f"function {matched_name} must be SECURITY DEFINER")
            if not re.search(r"\bSET\s+search_path\s*=\s*pg_catalog\b", stripped, re.IGNORECASE):
                failures.append(f"function {matched_name} must set search_path = pg_catalog")
            continue
        if lower.startswith("alter function"):
            owner_match = re.match(
                r"^ALTER\s+FUNCTION\s+(.+?)\s+OWNER\s+TO\s+([A-Za-z_][A-Za-z0-9_]*)\s*$",
                stripped,
                re.IGNORECASE,
            )
            if owner_match is None:
                failures.append("unparseable ALTER FUNCTION OWNER statement in 0005 migration")
                continue
            actual_owner_alters.append(
                (
                    normalize_sql_signature(owner_match.group(1)),
                    owner_match.group(2).lower(),
                )
            )
            continue
        if lower.startswith("revoke"):
            revoke_match = re.match(
                r"^REVOKE\s+ALL(?:\s+PRIVILEGES)?\s+ON\s+(?:FUNCTION\s+)?(.+?)\s+FROM\s+(.+?)\s*$",
                stripped,
                re.IGNORECASE,
            )
            if revoke_match is None:
                failures.append("unparseable REVOKE statement in 0005 migration")
                continue
            target = revoke_match.group(1)
            target_key = (
                normalize_sql_signature(target)
                if "(" in target
                else target.strip().strip('"').lower()
            )
            for grantee in revoke_match.group(2).split(","):
                cleaned = grantee.strip().strip('"').upper()
                if cleaned:
                    actual_revokes.append((target_key, cleaned))
            continue
        if lower.startswith("grant"):
            if re.search(r"\bWITH\s+GRANT\s+OPTION\b", stripped, re.IGNORECASE):
                failures.append("GRANT ... WITH GRANT OPTION is forbidden in 0005 migration")
            try:
                grants = parse_grant_statement(stripped)
            except ValueError as error:
                failures.append(f"unparseable GRANT statement in 0005 migration: {error}")
                continue
            for grant in grants:
                if grant[0] == "public":
                    failures.append(
                        "0005_wave4_audit_retention.sql must not grant privileges to PUBLIC"
                    )
                actual_grants.append(grant)
            continue

    if len(role_statements) != 1:
        failures.append(
            "0005_wave4_audit_retention.sql must declare exactly one CREATE ROLE, "
            f"found {len(role_statements)}"
        )
    else:
        role_match = re.match(r"^CREATE\s+ROLE\s+(\S+)(.*)$", role_statements[0], re.IGNORECASE)
        if role_match is None or role_match.group(1).strip('"').lower() != "jixia_audit_retention":
            failures.append("jixia_audit_retention role declaration is malformed or renamed")
        else:
            attributes = set(role_match.group(2).upper().split())
            expected_role_attributes = {
                "NOSUPERUSER",
                "NOCREATEDB",
                "NOCREATEROLE",
                "BYPASSRLS",
                "NOLOGIN",
            }
            if attributes != expected_role_attributes:
                failures.append(
                    "jixia_audit_retention role attributes must be exactly "
                    f"{sorted(expected_role_attributes)}, found {sorted(attributes)}"
                )
    if len(trigger_function_statements) != 1:
        failures.append(
            "0005_wave4_audit_retention.sql must declare exactly one trigger function replacement, "
            f"found {len(trigger_function_statements)}"
        )
    if len(runtime_function_statements) != 4:
        failures.append(
            "0005_wave4_audit_retention.sql must declare exactly four runtime functions "
            f"(case-insensitive), found {len(runtime_function_statements)}"
        )
    if sorted(found_runtime_functions) != sorted(expected_runtime_functions):
        failures.append(
            "0005_wave4_audit_retention.sql function set mismatch: "
            f"found {sorted(found_runtime_functions)}"
        )
    expected_owner_alters = [
        (signature, "jixia_audit_retention")
        for signature in sorted(expected_function_signatures)
    ]
    if sorted(actual_owner_alters) != expected_owner_alters:
        failures.append(
            "0005_wave4_audit_retention.sql function ownership mismatch: "
            f"found {sorted(actual_owner_alters)}"
        )
    expected_revokes = sorted(
        [("runtime.audit_archive_batches", "PUBLIC")]
        + [(signature, "PUBLIC") for signature in expected_function_signatures]
    )
    if sorted(actual_revokes) != expected_revokes:
        failures.append(
            "0005_wave4_audit_retention.sql REVOKE set mismatch: "
            f"found {sorted(actual_revokes)}"
        )
    expected_grants = {
        ("jixia_audit_retention", "SCHEMA", "core", "USAGE"),
        ("jixia_audit_retention", "SCHEMA", "runtime", "USAGE"),
        ("jixia_audit_retention", "TABLE", "core.audit_logs", "SELECT"),
        ("jixia_audit_retention", "TABLE", "core.audit_logs", "INSERT"),
        ("jixia_audit_retention", "TABLE", "core.audit_logs", "DELETE"),
        ("jixia_audit_retention", "TABLE", "core.tenants", "SELECT"),
        ("jixia_audit_retention", "TABLE", "runtime.audit_archive_batches", "SELECT"),
        ("jixia_audit_retention", "TABLE", "runtime.audit_archive_batches", "INSERT"),
        ("jixia_audit_retention", "TABLE", "runtime.audit_archive_batches", "UPDATE"),
    }
    actual_grant_set = set(actual_grants)
    if len(actual_grants) != len(actual_grant_set) or actual_grant_set != expected_grants:
        missing = sorted(expected_grants - actual_grant_set)
        extra = sorted(actual_grant_set - expected_grants)
        failures.append(
            "0005_wave4_audit_retention.sql GRANT set mismatch: "
            f"missing={missing} extra={extra}"
        )


def check_ci(failures: list[str]) -> None:
    path = ROOT / ".github/workflows/ci.yml"
    if not path.is_file():
        failures.append("missing .github/workflows/ci.yml")
        return
    text = path.read_text(encoding="utf-8")
    lines = text.splitlines()
    in_jobs = False
    jobs: dict[str, str] = {}
    current_job = None
    for line in lines:
        if re.match(r"^jobs:\s*$", line):
            in_jobs = True
            continue
        if in_jobs and re.match(r"^\S", line) and not line.startswith("jobs:"):
            in_jobs = False
        if not in_jobs:
            continue
        job_match = re.match(r"^  ([A-Za-z0-9_-]+):\s*$", line)
        if job_match:
            current_job = job_match.group(1)
            jobs.setdefault(current_job, "")
            continue
        if current_job:
            name_match = re.match(r"^    name:\s*(.+?)\s*$", line)
            if name_match:
                jobs[current_job] = name_match.group(1).strip().strip('"').strip("'")
    if jobs != EXPECTED_CI_JOBS:
        failures.append(f"CI jobs mismatch: expected {EXPECTED_CI_JOBS}, found {jobs}")
    required_snippets = [
        "postgres:19-alpine3.25",
        "git init --object-format=sha256",
        "git remote add origin",
        "git fetch --depth=1 --no-tags origin",
        "git checkout --detach refs/remotes/origin/ci",
        "actions/setup-node@v4",
        "pnpm/action-setup@v4",
        "dtolnay/rust-toolchain@stable",
        "cargo fmt --all -- --check",
        "cargo clippy --workspace --all-targets -- -D warnings",
        "cargo deny check bans licenses",
        "PROPTEST_CASES=1000 cargo test --workspace -- --nocapture",
        "psql -h localhost -U postgres -d jixia_verify -v ON_ERROR_STOP=1",
        "contracts/database/v1/core-schema.sql",
        "contracts/database/v1/verify-rls.sql",
        "contracts/database/v1/verify-rls-mutation.sql",
        "pnpm install --no-frozen-lockfile",
        "pnpm --filter @jixia/api-client run gen",
        "git diff --exit-code packages/api-client/src/generated",
        "pnpm --filter @jixia/api-client run typecheck",
        "pnpm --filter @jixia/api-client run test:differential",
        "python scripts/verify_contracts.py",
        "python scripts/test_verify_contracts.py",
        "branches: [main]",
        "wave0-runtime-integration",
        "Phase 1 Runtime Integration, Concurrency RLS and Live Contract Differential",
        "MIGRATOR_DATABASE_URL",
        "BASELINE_DATABASE_URL",
        "JIXIA_APP_PASSWORD",
        "migrations/0001_core_schema.sql",
        "migrations/0002_wave0_runtime_support.sql",
        "migrations/0003_wave2_approval_requests.sql",
        "migrations/0004_wave3_outbox_dispatch.sql",
        "migrations/0005_wave4_audit_retention.sql",
        "JIXIA_OUTBOX_DISPATCHER_ENABLED",
        "cargo test -p jixia-kernel -p jixia-server",
    ]
    for snippet in required_snippets:
        if snippet not in text:
            failures.append(f"ci.yml missing required step/snippet: {snippet}")
    if "actions/checkout@" in text:
        failures.append("ci.yml must use SHA-256 aware manual checkout, not actions/checkout")
    if text.count("git init --object-format=sha256") != 5:
        failures.append("ci.yml must initialize SHA-256 git in all five jobs")
    if "pull_request:" not in text or "push:" not in text:
        failures.append("ci.yml must trigger on push and pull_request")


def check_openapi(failures: list[str]) -> None:
    path = ROOT / "contracts/openapi/v1/core-api.yaml"
    if not path.is_file():
        failures.append("missing contracts/openapi/v1/core-api.yaml")
        return
    try:
        document = parse_yaml_subset(path.read_text(encoding="utf-8"))
    except ValueError as error:
        failures.append(f"failed to parse core-api.yaml with subset parser: {error}")
        return
    if document.get("openapi") != "3.1.0":
        failures.append("core-api.yaml openapi must be 3.1.0")
    components = document.get("components", {})
    schemes = components.get("securitySchemes", {})
    for scheme in ["bearerAuth", "systemBearerAuth"]:
        if scheme not in schemes:
            failures.append(f"core-api.yaml missing security scheme {scheme}")
    paths = document.get("paths", {})
    found_whitelist = set()
    operation_count = 0
    operation_ids = []
    for path_key, path_item in paths.items():
        if not isinstance(path_item, dict):
            failures.append(f"OpenAPI path {path_key} is not a mapping")
            continue
        for method in HTTP_METHODS:
            operation = path_item.get(method)
            if operation is None:
                continue
            operation_count += 1
            operation_id = operation.get("operationId")
            operation_ids.append(operation_id)
            if "security" not in operation:
                failures.append(f"OpenAPI operation {method} {path_key} omits security")
                continue
            security = operation.get("security")
            if not isinstance(security, list):
                failures.append(f"OpenAPI operation {operation_id} security is not a list")
                continue
            if len(security) == 0:
                found_whitelist.add((path_key, method))
            else:
                for requirement in security:
                    if not isinstance(requirement, dict) or not requirement:
                        failures.append(f"OpenAPI operation {operation_id} has invalid security requirement")
                    elif not all(key in ("bearerAuth", "systemBearerAuth") for key in requirement):
                        failures.append(f"OpenAPI operation {operation_id} references unknown security scheme")
    if found_whitelist != WHITELIST:
        failures.append(f"OpenAPI security whitelist mismatch: {sorted(found_whitelist)}")
    if len(operation_ids) != len(set(operation_ids)):
        failures.append("OpenAPI contains duplicate operationId values")
    if len(paths) != EXPECTED_OPENAPI_PATHS:
        failures.append(
            f"OpenAPI path count must be exactly {EXPECTED_OPENAPI_PATHS}, found {len(paths)}"
        )
    if operation_count != EXPECTED_OPENAPI_OPERATIONS:
        failures.append(
            f"OpenAPI operation count must be exactly {EXPECTED_OPENAPI_OPERATIONS}, found {operation_count}"
        )
    mutating_count = 0
    for path_key, path_item in paths.items():
        if not isinstance(path_item, dict):
            continue
        path_parameters = path_item.get("parameters", [])
        if not isinstance(path_parameters, list):
            path_parameters = []
        for method in MUTATING_METHODS:
            operation = path_item.get(method)
            if operation is None:
                continue
            mutating_count += 1
            operation_parameters = operation.get("parameters", [])
            if not isinstance(operation_parameters, list):
                failures.append(
                    f"OpenAPI mutating operation {method.upper()} {path_key} parameters is not a list"
                )
                continue
            declares_idempotency = any(
                isinstance(parameter, dict)
                and parameter.get("$ref") == IDEMPOTENCY_KEY_PARAMETER_REF
                for parameter in operation_parameters + path_parameters
            )
            if not declares_idempotency:
                failures.append(
                    f"OpenAPI mutating operation {method.upper()} {path_key} must reference {IDEMPOTENCY_KEY_PARAMETER_REF}"
                )
    if mutating_count != EXPECTED_MUTATING_OPERATIONS:
        failures.append(
            f"OpenAPI mutating operation count must be exactly {EXPECTED_MUTATING_OPERATIONS}, found {mutating_count}"
        )
    for required_path in REQUIRED_OPENAPI_PATHS:
        if required_path not in paths:
            failures.append(f"OpenAPI missing required path {required_path}")
    schemas = components.get("schemas", {})
    schema_enum = schemas.get("ErrorCode", {}).get("enum", [])
    if schema_enum != EXPECTED_ERROR_CODES:
        failures.append(f"OpenAPI ErrorCode enum mismatch: {schema_enum}")

    def success_schema_ref(path_key: str, method: str, status: str) -> str | None:
        operation = paths.get(path_key, {}).get(method, {})
        responses = operation.get("responses", {})
        response = responses.get(status, {})
        schema = response.get("content", {}).get("application/json", {}).get("schema", {})
        reference = schema.get("$ref")
        return reference if isinstance(reference, str) else None

    for path_key, status in [
        ("/api/v1/auth/login", "200"),
        ("/api/v1/auth/register", "201"),
    ]:
        if success_schema_ref(path_key, "post", status) != "#/components/schemas/AuthSessionResponse":
            failures.append(
                f"OpenAPI POST {path_key} {status} must return strict AuthSessionResponse"
            )
    if (
        success_schema_ref("/api/v1/system/tenants", "post", "201")
        != "#/components/schemas/SystemTenantCreateResponse"
    ):
        failures.append("OpenAPI POST /api/v1/system/tenants must return SystemTenantCreateResponse")

    auth_response = schemas.get("AuthSessionResponse", {})
    if auth_response.get("type") != "object" or auth_response.get("additionalProperties") is not False:
        failures.append("OpenAPI AuthSessionResponse must be a strict object schema")
    auth_required = set(auth_response.get("required", []))
    for required_field in ["access_token", "token_type", "expires_at", "principal"]:
        if required_field not in auth_required:
            failures.append(f"OpenAPI AuthSessionResponse missing required field {required_field}")
    auth_properties = auth_response.get("properties", {})
    if auth_properties.get("access_token", {}).get("minLength") != 1:
        failures.append("OpenAPI AuthSessionResponse.access_token must require minLength 1")
    if auth_properties.get("token_type", {}).get("const") != "Bearer":
        failures.append("OpenAPI AuthSessionResponse.token_type must be const Bearer")
    if auth_properties.get("expires_at", {}).get("$ref") != "#/components/schemas/UtcTimestamp":
        failures.append("OpenAPI AuthSessionResponse.expires_at must reference UtcTimestamp")
    if auth_properties.get("principal", {}).get("$ref") != "#/components/schemas/Principal":
        failures.append("OpenAPI AuthSessionResponse.principal must reference Principal")
    if (
        auth_properties.get("personal_organization", {}).get("$ref")
        != "#/components/schemas/Organization"
    ):
        failures.append(
            "OpenAPI AuthSessionResponse.personal_organization must reference Organization"
        )

    system_response = schemas.get("SystemTenantCreateResponse", {})
    if (
        system_response.get("type") != "object"
        or system_response.get("additionalProperties") is not False
    ):
        failures.append("OpenAPI SystemTenantCreateResponse must be a strict object schema")
    system_required = set(system_response.get("required", []))
    if "tenant" not in system_required or "personal_organization" not in system_required:
        failures.append("OpenAPI SystemTenantCreateResponse must require tenant and personal_organization")
    if "initial_admin_principal" in system_required:
        failures.append("OpenAPI SystemTenantCreateResponse must keep initial_admin_principal optional")
    system_properties = system_response.get("properties", {})

    def is_nullable_ref(prop: dict, expected: str) -> bool:
        branches = prop.get("anyOf", [])
        if not isinstance(branches, list) or len(branches) != 2:
            return False
        refs = [
            branch["$ref"]
            for branch in branches
            if isinstance(branch, dict) and "$ref" in branch
        ]
        nulls = [
            branch
            for branch in branches
            if isinstance(branch, dict) and branch.get("type") == "null"
        ]
        return refs == [expected] and len(nulls) == 1 and "$ref" not in prop

    if not is_nullable_ref(
        system_properties.get("personal_organization", {}), "#/components/schemas/Organization"
    ):
        failures.append(
            "OpenAPI SystemTenantCreateResponse.personal_organization must be anyOf [Organization, null]"
        )
    if not is_nullable_ref(
        system_properties.get("initial_admin_principal", {}), "#/components/schemas/Principal"
    ):
        failures.append(
            "OpenAPI SystemTenantCreateResponse.initial_admin_principal must be anyOf [Principal, null]"
        )

    def check_strict(node, location: str) -> None:
        if isinstance(node, dict):
            if node.get("type") == "object" and node.get("additionalProperties") is not False:
                failures.append(f"OpenAPI object schema at {location} lacks additionalProperties:false")
            for key, value in node.items():
                check_strict(value, f"{location}/{key}")
        elif isinstance(node, list):
            for index, item in enumerate(node):
                check_strict(item, f"{location}/{index}")

    check_strict(document, "#")
    parameters = components.get("parameters", {})
    idempotency = parameters.get("IdempotencyKey", {}).get("schema", {})
    if not (
        idempotency.get("minLength") == 1
        and idempotency.get("maxLength") == 128
        and isinstance(idempotency.get("pattern"), str)
    ):
        failures.append("OpenAPI IdempotencyKey parameter constraints mismatch")
    limit = parameters.get("Limit", {}).get("schema", {})
    if not (limit.get("minimum") == 1 and limit.get("maximum") == 100 and limit.get("default") == 20):
        failures.append("OpenAPI Limit parameter constraints mismatch")
    if "Cursor" not in parameters:
        failures.append("OpenAPI missing Cursor pagination parameter")


LIVE_DIFFERENTIAL_FILE = "packages/api-client/scripts/live_differential.ts"
LIVE_API_CALL_PATTERN = re.compile(
    r'\bapi\(\s*baseUrl\s*,\s*"(GET|POST|PUT|PATCH|DELETE)"\s*,\s*(?:"([^"]+)"|`([^`]+)`)'
)


def normalize_openapi_path(path: str) -> str:
    return re.sub(r"\{[^/{}]+\}", "{}", path)


ID_SEGMENT_PATTERN = re.compile(
    r"^(?:tnt|org|usr|agt|svc|crd|spc|mbr|pol|cfg|rol|prm|asn|del|res|aud|evt|apr|run)_"
)


def normalize_live_ts_path(path: str) -> str:
    without_query = path.split("?", 1)[0]
    with_placeholders = re.sub(r"\$\{[^}]*\}", "{}", without_query)
    return "/".join(
        "{}" if ID_SEGMENT_PATTERN.match(segment) else segment
        for segment in with_placeholders.split("/")
    )


def check_live_differential_coverage(failures: list[str]) -> None:
    openapi_path = ROOT / "contracts/openapi/v1/core-api.yaml"
    script_path = ROOT / LIVE_DIFFERENTIAL_FILE
    if not openapi_path.is_file():
        failures.append("missing contracts/openapi/v1/core-api.yaml")
        return
    if not script_path.is_file():
        failures.append(f"missing {LIVE_DIFFERENTIAL_FILE}")
        return
    try:
        document = parse_yaml_subset(openapi_path.read_text(encoding="utf-8"))
    except ValueError as error:
        failures.append(f"failed to parse core-api.yaml with subset parser: {error}")
        return
    paths = document.get("paths", {})
    if not isinstance(paths, dict):
        failures.append("OpenAPI paths must be a mapping")
        return
    if len(paths) != EXPECTED_OPENAPI_PATHS:
        failures.append(
            f"OpenAPI path count must be exactly {EXPECTED_OPENAPI_PATHS}, found {len(paths)}"
        )
    expected_operations: set[tuple[str, str]] = set()
    for path_key, path_item in paths.items():
        if not isinstance(path_item, dict):
            failures.append(f"OpenAPI path {path_key} is not a mapping")
            continue
        for method in HTTP_METHODS:
            if path_item.get(method) is None:
                continue
            expected_operations.add(
                (method.upper(), normalize_openapi_path(path_key))
            )
    if len(expected_operations) != EXPECTED_OPENAPI_OPERATIONS:
        failures.append(
            "OpenAPI normalized operation count must be exactly "
            f"{EXPECTED_OPENAPI_OPERATIONS}, found {len(expected_operations)}"
        )
    script_text = script_path.read_text(encoding="utf-8")
    covered_operations: set[tuple[str, str]] = set()
    for match in LIVE_API_CALL_PATTERN.finditer(script_text):
        method = match.group(1)
        raw_path = match.group(2) if match.group(2) is not None else match.group(3)
        covered_operations.add((method, normalize_live_ts_path(raw_path)))
    missing = sorted(expected_operations - covered_operations)
    if missing:
        formatted = ", ".join(f"{method} {path}" for method, path in missing)
        failures.append(
            f"live_differential.ts missing {len(missing)} OpenAPI operations: {formatted}"
        )
    unexpected = sorted(covered_operations - expected_operations)
    if unexpected:
        formatted = ", ".join(f"{method} {path}" for method, path in unexpected)
        failures.append(
            f"live_differential.ts covers {len(unexpected)} operations absent from OpenAPI: {formatted}"
        )


def check_schemas_and_fixtures(failures: list[str]) -> None:
    schema_dir = ROOT / "contracts/schemas/v1"
    schema_files = sorted(schema_dir.glob("*.schema.json"))
    if len(schema_files) < 40:
        failures.append(f"expected at least 40 JSON Schemas, found {len(schema_files)}")
    names = {path.name[: -len(".schema.json")] for path in schema_files}
    for expected_id in EXPECTED_ID_SCHEMAS:
        if expected_id not in names:
            failures.append(f"missing ID schema {expected_id}.schema.json")
    for expected_dto in ["auth-session-response", "system-tenant-create-response"]:
        if expected_dto not in names:
            failures.append(f"missing DTO schema {expected_dto}.schema.json")

    def check_strict(node, location: str) -> None:
        if isinstance(node, dict):
            if node.get("type") == "object" and node.get("additionalProperties") is not False:
                failures.append(f"JSON Schema object at {location} lacks additionalProperties:false")
            for key, value in node.items():
                check_strict(value, f"{location}/{key}")
        elif isinstance(node, list):
            for index, item in enumerate(node):
                check_strict(item, f"{location}/{index}")

    documents: dict[str, dict] = {}
    for path in schema_files:
        try:
            document = json.loads(path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as error:
            failures.append(f"invalid JSON schema {rel(path)}: {error}")
            continue
        documents[path.name[: -len(".schema.json")]] = document
        if document.get("$schema") != "https://json-schema.org/draft/2020-12/schema":
            failures.append(f"{rel(path)} must declare Draft 2020-12 $schema")
        if not str(document.get("$id", "")).startswith("https://schemas.jixia.dev/v1/"):
            failures.append(f"{rel(path)} must declare canonical $id")
        check_strict(document, rel(path))

    organization_doc = documents.get("organization", {})
    personal_rule_found = False
    for rule in organization_doc.get("allOf", []):
        if_cond = rule.get("if", {})
        then_cond = rule.get("then", {})
        kind_const = (
            if_cond.get("properties", {}).get("organization_kind", {}).get("const")
        )
        owner_required = "owner_principal_id" in then_cond.get("required", [])
        owner_ref = (
            then_cond.get("properties", {})
            .get("owner_principal_id", {})
            .get("$ref")
        )
        if (
            kind_const == "personal"
            and owner_required
            and owner_ref == "https://schemas.jixia.dev/v1/principal-id.schema.json"
        ):
            personal_rule_found = True
    if not personal_rule_found:
        failures.append(
            "organization.schema.json must require a non-null principal-id owner for personal organizations"
        )

    auth_doc = documents.get("auth-session-response", {})
    if auth_doc.get("type") != "object" or auth_doc.get("additionalProperties") is not False:
        failures.append("auth-session-response.schema.json must be strict object")
    if set(auth_doc.get("required", [])) != {
        "access_token",
        "token_type",
        "expires_at",
        "principal",
    }:
        failures.append("auth-session-response.schema.json required fields mismatch")
    auth_props_doc = auth_doc.get("properties", {})
    if auth_props_doc.get("token_type", {}).get("const") != "Bearer":
        failures.append("auth-session-response.schema.json token_type must be const Bearer")
    if auth_props_doc.get("access_token", {}).get("minLength") != 1:
        failures.append("auth-session-response.schema.json access_token must have minLength 1")
    if (
        auth_props_doc.get("personal_organization", {}).get("$ref")
        != "https://schemas.jixia.dev/v1/organization.schema.json"
    ):
        failures.append(
            "auth-session-response.schema.json personal_organization must reference organization schema"
        )

    system_doc = documents.get("system-tenant-create-response", {})
    if system_doc.get("type") != "object" or system_doc.get("additionalProperties") is not False:
        failures.append("system-tenant-create-response.schema.json must be strict object")
    if set(system_doc.get("required", [])) != {"tenant", "personal_organization"}:
        failures.append("system-tenant-create-response.schema.json required fields mismatch")
    system_props_doc = system_doc.get("properties", {})
    for prop_name, expected_ref in [
        ("personal_organization", "https://schemas.jixia.dev/v1/organization.schema.json"),
        ("initial_admin_principal", "https://schemas.jixia.dev/v1/principal.schema.json"),
    ]:
        branches = system_props_doc.get(prop_name, {}).get("anyOf", [])
        refs = [
            branch["$ref"]
            for branch in branches
            if isinstance(branch, dict) and "$ref" in branch
        ]
        has_null = any(
            isinstance(branch, dict) and branch.get("type") == "null" for branch in branches
        )
        if refs != [expected_ref] or not has_null or len(branches) != 2:
            failures.append(
                f"system-tenant-create-response.schema.json {prop_name} must be anyOf [ref, null]"
            )

    boundary = ROOT / "contracts/fixtures/boundary/cases.jsonl"
    if not boundary.is_file():
        failures.append("missing contracts/fixtures/boundary/cases.jsonl")
        return
    cases = []
    for line_no, line in enumerate(boundary.read_text(encoding="utf-8").splitlines(), start=1):
        if not line.strip():
            continue
        try:
            case = json.loads(line)
        except json.JSONDecodeError as error:
            failures.append(f"invalid boundary case at line {line_no}: {error}")
            continue
        if not {"id", "schema", "value", "expected"} <= set(case):
            failures.append(f"boundary case line {line_no} missing fields")
            continue
        if case["expected"] not in ("accept", "reject"):
            failures.append(f"boundary case {case['id']} has invalid expected value")
        if case["schema"] not in names:
            failures.append(f"boundary case {case['id']} references unknown schema {case['schema']}")
        cases.append(case)
    if len(cases) < 500:
        failures.append(f"boundary corpus must have at least 500 cases, found {len(cases)}")
    for schema_name, document in documents.items():
        if document.get("type") != "object" or "properties" not in document:
            continue
        required_fields = set(document.get("required", []))
        optional_fields = [
            field for field in document.get("properties", {}) if field not in required_fields
        ]
        if not optional_fields:
            continue
        covered = any(
            case["schema"] == schema_name
            and case["expected"] == "accept"
            and isinstance(case["value"], dict)
            and all(field not in case["value"] for field in optional_fields)
            for case in cases
        )
        if not covered:
            failures.append(
                f"boundary corpus missing accepted all-optional-fields-omitted case for {schema_name}"
            )
    ids = [case["id"] for case in cases]
    if len(ids) != len(set(ids)):
        failures.append("boundary corpus has duplicate case ids")
    for directory in ["valid", "invalid"]:
        target = ROOT / "contracts/fixtures" / directory
        if not target.is_dir() or not list(target.glob("*.json")):
            failures.append(f"fixtures directory contracts/fixtures/{directory} is empty or missing")


def walk_toml_dependencies(node, path_desc: str, failures: list[str]) -> None:
    if not isinstance(node, dict):
        return
    for key, value in node.items():
        if key in ("dependencies", "dev-dependencies", "build-dependencies"):
            if isinstance(value, dict):
                for name in value:
                    if name == "chrono":
                        failures.append(f"chrono dependency declared in {path_desc} [{key}]")
        if key == "workspace" and isinstance(value, dict):
            walk_toml_dependencies(value, path_desc, failures)
        if key == "target" and isinstance(value, dict):
            for target_name, target_table in value.items():
                walk_toml_dependencies(target_table, f"{path_desc} target.{target_name}", failures)


SERVER_SQLX_FAILURE = (
    "apps/server production source must not reference the test-only "
    "jixia_kernel::sqlx re-export"
)

RUST_CHAR_LITERAL_PATTERN = re.compile(
    r"'(?:\\(?:x[0-9A-Fa-f]{2}|u\{[0-9A-Fa-f]{1,6}\}|.)|[^'\\\n])'"
)
RUST_RAW_STRING_START = re.compile(r'r(#*)"')


def strip_rust_comments(text: str) -> str:
    """Replace Rust comments and string literals with spaces while preserving code structure."""
    output: list[str] = []
    index = 0
    length = len(text)
    while index < length:
        character = text[index]
        following = text[index + 1] if index + 1 < length else ""
        if character == "/" and following == "/":
            index += 2
            while index < length and text[index] != "\n":
                index += 1
            output.append(" ")
            continue
        if character == "/" and following == "*":
            depth = 1
            index += 2
            while index < length and depth > 0:
                if text.startswith("/*", index):
                    depth += 1
                    index += 2
                elif text.startswith("*/", index):
                    depth -= 1
                    index += 2
                else:
                    index += 1
            output.append(" ")
            continue
        if character == "r":
            raw_match = RUST_RAW_STRING_START.match(text, index)
            if raw_match is not None:
                terminator = '"' + raw_match.group(1)
                body_start = raw_match.end()
                terminator_index = text.find(terminator, body_start)
                if terminator_index == -1:
                    index = length
                else:
                    index = terminator_index + len(terminator)
                output.append(" ")
                continue
        if character == '"':
            end = index + 1
            while end < length:
                if text[end] == "\\":
                    end += 2
                    continue
                if text[end] == '"':
                    end += 1
                    break
                end += 1
            output.append(" ")
            index = end
            continue
        if character == "'":
            literal = RUST_CHAR_LITERAL_PATTERN.match(text, index)
            if literal is not None:
                output.append(text[index:literal.end()])
                index = literal.end()
                continue
        output.append(character)
        index += 1
    return "".join(output)


def parse_use_tree(
    tokens: list[str], position: int, prefix: list[str]
) -> tuple[list[list[str]], int]:
    paths: list[list[str]] = []
    current = list(prefix)
    while position < len(tokens):
        token = tokens[position]
        if token in (",", "}"):
            if current != prefix:
                paths.append(current)
            return paths, position
        if token == "::":
            position += 1
            continue
        if token == "as":
            position += 2
            paths.append(current)
            return paths, position
        if token == "self":
            position += 1
            if position < len(tokens) and tokens[position] == "as":
                position += 2
            paths.append(current)
            return paths, position
        if token == "*":
            position += 1
            paths.append(current + ["*"])
            return paths, position
        if token == "{":
            position += 1
            while position < len(tokens) and tokens[position] != "}":
                child_paths, new_position = parse_use_tree(tokens, position, current)
                paths.extend(child_paths)
                if new_position == position:
                    break
                position = new_position
                if position < len(tokens) and tokens[position] == ",":
                    position += 1
            if position < len(tokens) and tokens[position] == "}":
                position += 1
            return paths, position
        current.append(token)
        position += 1
    if current != prefix:
        paths.append(current)
    return paths, position


def use_tree_imports_kernel_sqlx(statement: str) -> bool:
    tokens = re.findall(
        r"r#[A-Za-z_][A-Za-z0-9_]*|[A-Za-z_][A-Za-z0-9_]*|\*|::|\{|\}|,", statement
    )
    paths, _ = parse_use_tree(tokens, 0, [])
    return any(
        len(path) >= 2
        and path[0].removeprefix("r#") == "jixia_kernel"
        and path[1].removeprefix("r#") in {"sqlx", "*"}
        for path in paths
    )


def server_source_references_kernel_sqlx(text: str) -> bool:
    code = strip_rust_comments(text)
    if re.search(r"\bjixia_kernel\s*::\s*(?:r#)?sqlx\b", code):
        return True
    return any(
        use_tree_imports_kernel_sqlx(match.group(1))
        for match in re.finditer(r"(?<!r#)\buse\b(?!\s*<)([^;]*);", code, re.DOTALL)
    )


def check_server_sqlx_guard(failures: list[str]) -> None:
    for path in sorted((ROOT / "apps/server/src").rglob("*.rs")):
        if server_source_references_kernel_sqlx(path.read_text(encoding="utf-8")):
            failures.append(f"{SERVER_SQLX_FAILURE}: {rel(path)}")


def check_rust_and_deps(failures: list[str]) -> None:
    cargo_files = (
        [ROOT / "Cargo.toml"]
        + sorted((ROOT / "crates").glob("*/Cargo.toml"))
        + sorted((ROOT / "apps").glob("*/Cargo.toml"))
    )
    parsed_manifests: dict[str, dict] = {}
    for cargo_file in cargo_files:
        if not cargo_file.is_file():
            failures.append(f"missing {rel(cargo_file)}")
            continue
        text = cargo_file.read_text(encoding="utf-8")
        try:
            data = tomllib.loads(text)
        except tomllib.TOMLDecodeError as error:
            failures.append(f"invalid TOML {rel(cargo_file)}: {error}")
            continue
        parsed_manifests[rel(cargo_file)] = data
        walk_toml_dependencies(data, rel(cargo_file), failures)
        if "chrono" in text.lower():
            failures.append(f"chrono mention found in {rel(cargo_file)}")

    for member in EXPECTED_WORKSPACE_MEMBERS:
        manifest_key = f"{member}/Cargo.toml"
        data = parsed_manifests.get(manifest_key)
        if data is None:
            failures.append(f"missing workspace member manifest {manifest_key}")
            continue
        if data.get("package", {}).get("publish") is not False:
            failures.append(f"{member} must set publish = false")
        if data.get("lints", {}).get("workspace") is not True:
            failures.append(f"{member} must inherit workspace lints")

    lock_path = ROOT / "Cargo.lock"
    if not lock_path.is_file():
        failures.append("missing Cargo.lock")
    else:
        lock_text = lock_path.read_text(encoding="utf-8").lower()
        if "chrono" in lock_text:
            failures.append("Cargo.lock contains chrono")
        if "postgres" + "ql:16" in lock_text:
            failures.append("Cargo.lock contains forbidden database tag")

    deny_path = ROOT / "deny.toml"
    if not deny_path.is_file():
        failures.append("missing deny.toml")
    else:
        deny_text = deny_path.read_text(encoding="utf-8")
        for needle in ['wildcards = "deny"', "allow-wildcard-paths = true", '"chrono"', '"sqlx"', '"axum"', '"tokio"']:
            if needle not in deny_text:
                failures.append(f"deny.toml missing required entry: {needle}")

    root_cargo = ROOT / "Cargo.toml"
    if root_cargo.is_file():
        try:
            root_data = tomllib.loads(root_cargo.read_text(encoding="utf-8"))
        except tomllib.TOMLDecodeError:
            root_data = {}
        members = root_data.get("workspace", {}).get("members", [])
        if members != EXPECTED_WORKSPACE_MEMBERS:
            failures.append(f"workspace members mismatch: {members}")
        rust_lints = root_data.get("workspace", {}).get("lints", {}).get("rust", {})
        if rust_lints.get("unsafe_code") != "forbid":
            failures.append("workspace lints must set unsafe_code = forbid")

    allowed_contract_deps = {"serde", "jiff", "uuid"}
    allowed_contract_dev = {"serde_json", "proptest", "jsonschema", "serde_yaml"}
    contracts_manifest = ROOT / "crates/contracts/Cargo.toml"
    if contracts_manifest.is_file():
        data = tomllib.loads(contracts_manifest.read_text(encoding="utf-8"))
        if data.get("package", {}).get("publish") is not False:
            failures.append("crates/contracts must set publish = false")
        deps = set(data.get("dependencies", {}).keys())
        if not deps <= allowed_contract_deps:
            failures.append(f"crates/contracts production dependencies not allowed: {sorted(deps - allowed_contract_deps)}")
        dev_deps = set(data.get("dev-dependencies", {}).keys())
        if not dev_deps <= allowed_contract_dev:
            failures.append(f"crates/contracts dev dependencies not allowed: {sorted(dev_deps - allowed_contract_dev)}")
    boundary_manifest = ROOT / "crates/kernel-boundary/Cargo.toml"
    if boundary_manifest.is_file():
        data = tomllib.loads(boundary_manifest.read_text(encoding="utf-8"))
        if data.get("package", {}).get("publish") is not False:
            failures.append("crates/kernel-boundary must set publish = false")
        deps = set(data.get("dependencies", {}).keys())
        if deps != {"jixia-contracts"}:
            failures.append(f"crates/kernel-boundary dependencies must be only jixia-contracts, found {sorted(deps)}")
        if data.get("lints", {}).get("workspace") is not True:
            failures.append("crates/kernel-boundary must inherit workspace lints")

    domain_manifest = parsed_manifests.get("crates/domain-identity/Cargo.toml")
    if domain_manifest is not None:
        deps = set(domain_manifest.get("dependencies", {}).keys())
        expected_domain_deps = {"jixia-contracts", "jixia-kernel-boundary", "thiserror"}
        if deps != expected_domain_deps:
            failures.append(
                f"crates/domain-identity production dependencies must be exactly {sorted(expected_domain_deps)}, found {sorted(deps)}"
            )
    domain_space_manifest = parsed_manifests.get("crates/domain-space/Cargo.toml")
    if domain_space_manifest is not None:
        deps = set(domain_space_manifest.get("dependencies", {}).keys())
        expected_domain_space_deps = {"jixia-contracts", "jixia-kernel-boundary", "thiserror"}
        if deps != expected_domain_space_deps:
            failures.append(
                f"crates/domain-space production dependencies must be exactly {sorted(expected_domain_space_deps)}, found {sorted(deps)}"
            )
    for crate_name in EXPECTED_WAVE2_DOMAIN_CRATES + EXPECTED_WAVE3_DOMAIN_CRATES:
        manifest = parsed_manifests.get(f"crates/{crate_name}/Cargo.toml")
        if manifest is None:
            failures.append(f"missing manifest for crates/{crate_name}")
            continue
        deps = set(manifest.get("dependencies", {}).keys())
        expected_deps = {"jixia-contracts", "jixia-kernel-boundary", "thiserror"}
        if deps != expected_deps:
            failures.append(
                f"crates/{crate_name} production dependencies must be exactly {sorted(expected_deps)}, found {sorted(deps)}"
            )
        dev_deps = set(manifest.get("dev-dependencies", {}).keys())
        if not dev_deps <= {"proptest"}:
            failures.append(
                f"crates/{crate_name} dev dependencies not allowed: {sorted(dev_deps - {'proptest'})}"
            )
    kernel_manifest = parsed_manifests.get("crates/kernel/Cargo.toml")
    if kernel_manifest is not None:
        deps = set(kernel_manifest.get("dependencies", {}).keys())
        dev_deps = set(kernel_manifest.get("dev-dependencies", {}).keys())
        allowed_kernel = {
            "jixia-contracts", "jixia-kernel-boundary", "jixia-domain-identity",
            "jixia-domain-space", "jixia-domain-authz", "jixia-domain-audit",
            "jixia-domain-resources", "jixia-domain-events",
            "sqlx", "jiff", "jiff-sqlx", "uuid", "serde", "serde_json", "argon2",
            "sha2", "hmac", "subtle", "secrecy", "zeroize", "base64", "rand", "tracing", "thiserror",
        }
        if not deps <= allowed_kernel:
            failures.append(f"crates/kernel production dependencies not allowed: {sorted(deps - allowed_kernel)}")
        if "sqlx" not in deps or "jiff-sqlx" not in deps:
            failures.append("crates/kernel must depend on sqlx and jiff-sqlx")
        if not dev_deps <= {"proptest"}:
            failures.append(f"crates/kernel dev dependencies not allowed: {sorted(dev_deps - {'proptest'})}")
    server_manifest = parsed_manifests.get("apps/server/Cargo.toml")
    if server_manifest is not None:
        deps = set(server_manifest.get("dependencies", {}).keys())
        forbidden_server = {"sqlx", "jiff-sqlx"}
        if deps & forbidden_server:
            failures.append(f"apps/server must not define forbidden dependencies: {sorted(deps & forbidden_server)}")
        for required_dep in ["axum", "tokio", "secrecy", "tracing", "tracing-subscriber", "thiserror"]:
            if required_dep not in deps:
                failures.append(f"apps/server missing required dependency {required_dep}")
        server_sources = "\n".join(
            path.read_text(encoding="utf-8")
            for path in sorted((ROOT / "apps/server/src").glob("*.rs"))
        )
        if "SecretString" not in server_sources:
            failures.append("apps/server configuration must use secrecy::SecretString")

    pop_blocks = 0
    boundary_pop_blocks = 0
    kernel_pop_blocks = 0
    rust_roots = [ROOT / "crates", ROOT / "apps"]
    rust_paths = sorted(path for root in rust_roots for path in root.rglob("*.rs"))
    for path in rust_paths:
        text = path.read_text(encoding="utf-8")
        if re.search(r"#\[\s*(allow|expect)\s*\(", text):
            failures.append(f"forbidden lint escape attribute in {rel(path)}")
        if re.search(r"\bunsafe\s+(fn|impl|trait|extern|\{)", text):
            failures.append(f"forbidden unsafe code in {rel(path)}")
        is_production_source = "src" in path.parts and path.suffix == ".rs"
        if is_production_source and re.search(r"\.(unwrap|expect)\s*\(", text):
            failures.append(f"forbidden unwrap/expect in production source {rel(path)}")
        if is_production_source:
            count = text.count("```compile_fail")
            pop_blocks += count
            rel_path = rel(path)
            if rel_path.startswith("crates/kernel-boundary/"):
                boundary_pop_blocks += count
            if rel_path.startswith("crates/kernel/"):
                kernel_pop_blocks += count
    legacy_guard_path = ROOT / "crates/kernel/src/guard.rs"
    if legacy_guard_path.exists():
        failures.append(
            "forbidden legacy guard module exists: crates/kernel/src/guard.rs"
        )
    legacy_guard_tokens = ("Wave1Guard", "crate::guard", "GuardDecision", "deny_request(")
    for path in rust_paths:
        text = path.read_text(encoding="utf-8")
        for token in legacy_guard_tokens:
            if token in text:
                failures.append(
                    f"forbidden legacy guard token {token} in {rel(path)}"
                )
    if boundary_pop_blocks < 3:
        failures.append(
            f"kernel-boundary must contain at least 3 compile_fail doctests, found {boundary_pop_blocks}"
        )
    if kernel_pop_blocks < 2:
        failures.append(
            f"crates/kernel must contain at least 2 compile_fail doctests, found {kernel_pop_blocks}"
        )
    if pop_blocks < 5:
        failures.append(f"workspace must contain at least 5 compile_fail doctests, found {pop_blocks}")


def check_prefixes_and_ids(failures: list[str]) -> None:
    rust_sources = "\n".join(
        path.read_text(encoding="utf-8")
        for path in sorted((ROOT / "crates/contracts/src").glob("*.rs"))
    )
    doc_texts = "\n".join(
        path.read_text(encoding="utf-8")
        for path in sorted((ROOT / "docs").rglob("*.md"))
    )
    for prefix in EXPECTED_PREFIXES:
        if f'"{prefix}"' not in rust_sources:
            failures.append(f"prefix {prefix} missing from crates/contracts")
        if prefix not in doc_texts:
            failures.append(f"prefix {prefix} missing from docs")
    for table in EXPECTED_TABLES:
        if table not in doc_texts:
            failures.append(f"table name {table} missing from docs")
    pdm = ROOT / ".github/workflows/ci.yml"
    if pdm.is_file():
        ci_text = pdm.read_text(encoding="utf-8")
        if "postgres:19-alpine3.25" not in ci_text:
            failures.append("CI must use postgres:19-alpine3.25")
        for forbidden in FORBIDDEN_DB_TAGS:
            if forbidden in ci_text.lower():
                failures.append("CI contains forbidden database image tag")


def check_api_client(failures: list[str]) -> None:
    package_json = ROOT / "packages/api-client/package.json"
    if not package_json.is_file():
        failures.append("missing packages/api-client/package.json")
        return
    data = json.loads(package_json.read_text(encoding="utf-8"))
    banned_prefixes = ("react", "@tanstack/", "next", "vue", "svelte", "@sveltejs/", "solid-js", "preact", "@angular/", "nuxt")
    for section in ("dependencies", "devDependencies", "peerDependencies", "optionalDependencies"):
        for name in data.get(section, {}):
            if name.startswith(banned_prefixes):
                failures.append(f"packages/api-client must not depend on UI framework {name}")
    scripts = data.get("scripts", {})
    for script in ("gen", "typecheck", "test:differential"):
        if script not in scripts:
            failures.append(f"packages/api-client missing script {script}")
    client_dir = ROOT / "packages/api-client"
    for path in client_dir.rglob("*"):
        if "node_modules" in path.parts:
            continue
        if path.suffix.lower() in (".tsx", ".jsx"):
            failures.append(f"UI component file forbidden: {rel(path)}")
        if path.suffix.lower() in (".ts", ".mjs", ".js"):
            text = path.read_text(encoding="utf-8")
            if "@ts-ignore" in text or "@ts-expect-error" in text:
                failures.append(f"TypeScript escape comment in {rel(path)}")
            if re.search(r":\s*any\b", text) or re.search(r"\bas\s+any\b", text) or "<any>" in text:
                failures.append(f"forbidden any type in {rel(path)}")
            if "ZodIssueCode" in text:
                failures.append(f"deprecated ZodIssueCode API in {rel(path)}")
        if path.name in ("react", "react-dom") or path.name.endswith(".tsx"):
            failures.append(f"forbidden UI artifact {rel(path)}")
    generated_schemas = client_dir / "src/generated/schemas.ts"
    if generated_schemas.is_file():
        generated_text = generated_schemas.read_text(encoding="utf-8")
        if ".strict()" not in generated_text:
            failures.append("generated Zod schemas must use .strict()")
    else:
        failures.append("missing generated Zod schemas")


def main() -> int:
    failures: list[str] = []
    check_core_schema(failures)
    check_migrations(failures)
    check_migration_0004(failures)
    check_migration_0005(failures)
    check_language_and_db_tag(failures)
    link_map = check_markdown_links(failures)
    check_foundation_index(failures, link_map)
    check_phase1_evidence(failures)
    check_ci(failures)
    check_openapi(failures)
    check_live_differential_coverage(failures)
    check_schemas_and_fixtures(failures)
    check_server_sqlx_guard(failures)
    check_rust_and_deps(failures)
    check_prefixes_and_ids(failures)
    check_api_client(failures)

    if failures:
        print(f"CONTRACT GUARDRAILS FAILED ({len(failures)} failures):")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    print(
        "ALL CONTRACT GUARDRAILS PASSED: 17 core tables with FORCE RLS, "
        f"{len(sorted((ROOT / 'contracts/schemas/v1').glob('*.schema.json')))} JSON Schemas strict, "
        "OpenAPI 3.1 security whitelist exact, zero CJK, zero broken links, zero chrono, "
        "zero forbidden database tags, CI jobs exact, api-client free of UI frameworks."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
