#!/usr/bin/env python3
"""Negative regression suite for the migration guardrails in verify_contracts.py.

Each case copies the repository into an isolated temporary snapshot, mutates
only the snapshot copy of migrations/0002_wave0_runtime_support.sql and asserts
that the guardrail script rejects the mutation with a controlled failure rather
than accepting it or crashing.
"""

from __future__ import annotations

import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from collections.abc import Callable

ROOT = Path(__file__).resolve().parent.parent
MIGRATION_0002 = Path("migrations/0002_wave0_runtime_support.sql")
MIGRATION_0003 = Path("migrations/0003_wave2_approval_requests.sql")
MIGRATION_0004 = Path("migrations/0004_wave3_outbox_dispatch.sql")
MIGRATION_0005 = Path("migrations/0005_wave4_audit_retention.sql")
LIVE_DIFFERENTIAL = Path("packages/api-client/scripts/live_differential.ts")
OPENAPI_CONTRACT = Path("contracts/openapi/v1/core-api.yaml")
PHASE1_EVIDENCE = Path("docs/plan/phase-1-evidence.md")
SERVER_SOURCE = Path("apps/server/src/lib.rs")
SERVER_TEST_SOURCE = Path("apps/server/tests/support_sqlx_reference.rs")
SERVER_SQLX_FAILURE = (
    "apps/server production source must not reference the test-only "
    "jixia_kernel::sqlx re-export"
)
SKIP_NAMES = {
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".pnpm-store",
    ".pi-lens",
    "__pycache__",
    ".venv",
    ".idea",
    ".vscode",
}


def copy_snapshot(destination: Path) -> Path:
    snapshot = destination / "repo"
    shutil.copytree(
        ROOT,
        snapshot,
        ignore=shutil.ignore_patterns(*SKIP_NAMES),
    )
    return snapshot


def run_guardrails(snapshot: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(snapshot / "scripts" / "verify_contracts.py")],
        cwd=snapshot,
        text=True,
        capture_output=True,
        check=False,
    )


def append_sql(statement: str) -> Callable[[str], str]:
    def mutate(text: str) -> str:
        if not text.endswith("\n"):
            text += "\n"
        return text + statement + "\n"

    return mutate


def remove_line(line: str) -> Callable[[str], str]:
    def mutate(text: str) -> str:
        target = line + "\n"
        if target not in text:
            raise AssertionError(f"required baseline line not found: {line}")
        return text.replace(target, "", 1)

    return mutate


def remove_block(block: str) -> Callable[[str], str]:
    def mutate(text: str) -> str:
        if block not in text:
            raise AssertionError(f"required baseline block not found: {block.splitlines()[0]}")
        return text.replace(block, "", 1)

    return mutate


def replace_once(old: str, new: str) -> Callable[[str], str]:
    def mutate(text: str) -> str:
        if old not in text:
            raise AssertionError(f"required baseline text not found: {old[:80]}")
        return text.replace(old, new, 1)

    return mutate


CASES: list[tuple[str, Callable[[str], str]]] = [
    (
        "append_auth_sessions_delete_grant",
        append_sql("GRANT DELETE ON runtime.auth_sessions TO jixia_app;"),
    ),
    (
        "append_idempotency_update_grant",
        append_sql("GRANT UPDATE ON runtime.idempotency_keys TO jixia_app;"),
    ),
    (
        "append_lowercase_principals_grant",
        append_sql("grant select on core.principals to jixia_auth_lookup;"),
    ),
    (
        "append_lowercase_third_function",
        append_sql(
            "create function core.shadow_reader() returns void language sql "
            "security definer as $$ select null::void $$;"
        ),
    ),
    (
        "append_lowercase_auth_sessions_delete_grant",
        append_sql("grant delete on runtime.auth_sessions to jixia_app;"),
    ),
    (
        "append_grant_all_privileges",
        append_sql("GRANT ALL PRIVILEGES ON runtime.idempotency_keys TO jixia_app;"),
    ),
    (
        "append_grant_with_grant_option",
        append_sql("GRANT SELECT ON runtime.auth_sessions TO jixia_app WITH GRANT OPTION;"),
    ),
    (
        "append_extra_superuser_role",
        append_sql("CREATE ROLE extra_reader LOGIN SUPERUSER;"),
    ),
    (
        "remove_auth_sessions_grant",
        remove_line("GRANT SELECT, INSERT, UPDATE ON runtime.auth_sessions TO jixia_app;"),
    ),
    (
        "remove_idempotency_grant",
        remove_line("GRANT SELECT, INSERT, DELETE ON runtime.idempotency_keys TO jixia_app;"),
    ),
]


def check_baseline(failures: list[str]) -> None:
    with tempfile.TemporaryDirectory(prefix="jixia-verify-baseline-") as temp:
        snapshot = copy_snapshot(Path(temp))
        result = run_guardrails(snapshot)
        if result.returncode != 0 or "ALL CONTRACT GUARDRAILS PASSED" not in result.stdout:
            failures.append(
                "valid snapshot unexpectedly failed baseline guardrails "
                f"rc={result.returncode}: {result.stdout[-500:]}{result.stderr[-500:]}"
            )


CASES_0003: list[tuple[str, Callable[[str], str]]] = [
    (
        "wave2_remove_force_rls",
        remove_line("ALTER TABLE runtime.approval_requests FORCE ROW LEVEL SECURITY;"),
    ),
    (
        "wave2_remove_enable_rls",
        remove_line("ALTER TABLE runtime.approval_requests ENABLE ROW LEVEL SECURITY;"),
    ),
    (
        "wave2_append_delete_grant",
        append_sql("GRANT DELETE ON runtime.approval_requests TO jixia_app;"),
    ),
    (
        "wave2_append_all_privileges",
        append_sql("GRANT ALL PRIVILEGES ON runtime.approval_requests TO jixia_app;"),
    ),
    (
        "wave2_append_public_select",
        append_sql("GRANT SELECT ON runtime.approval_requests TO PUBLIC;"),
    ),
    (
        "wave2_append_core_table_grant",
        append_sql("GRANT SELECT ON core.resources TO jixia_app;"),
    ),
    (
        "wave2_remove_select_insert_update_grant",
        remove_line("GRANT SELECT, INSERT, UPDATE ON runtime.approval_requests TO jixia_app;"),
    ),
    (
        "wave2_append_core_alter",
        append_sql("ALTER TABLE core.audit_logs DISABLE ROW LEVEL SECURITY;"),
    ),
]


CASES_0004: list[tuple[str, Callable[[str], str]]] = [
    (
        "wave3_remove_receipt_force_rls",
        remove_line("ALTER TABLE runtime.outbox_consumer_receipts FORCE ROW LEVEL SECURITY;"),
    ),
    (
        "wave3_remove_receipt_enable_rls",
        remove_line("ALTER TABLE runtime.outbox_consumer_receipts ENABLE ROW LEVEL SECURITY;"),
    ),
    (
        "wave3_grant_app_delete_core_outbox",
        append_sql("GRANT DELETE ON core.outbox_events TO jixia_app;"),
    ),
    (
        "wave3_append_public_receipt_select",
        append_sql("GRANT SELECT ON runtime.outbox_consumer_receipts TO PUBLIC;"),
    ),
    (
        "wave3_append_public_function_execute",
        append_sql("GRANT EXECUTE ON FUNCTION runtime.outbox_dispatch_tenants() TO PUBLIC;"),
    ),
    (
        "wave3_remove_table_public_revoke",
        remove_line("REVOKE ALL ON runtime.outbox_consumer_receipts FROM PUBLIC;"),
    ),
    (
        "wave3_remove_function_public_revoke",
        remove_line("REVOKE ALL ON FUNCTION runtime.outbox_next_due_at() FROM PUBLIC;"),
    ),
    (
        "wave3_role_login",
        replace_once(
            "CREATE ROLE jixia_outbox_worker NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS NOLOGIN;",
            "CREATE ROLE jixia_outbox_worker NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS LOGIN;",
        ),
    ),
    (
        "wave3_function_missing_security_definer",
        replace_once(
            "LANGUAGE sql\nSTABLE\nSECURITY DEFINER\nSET search_path = pg_catalog",
            "LANGUAGE sql\nSTABLE\nSET search_path = pg_catalog",
        ),
    ),
    (
        "wave3_function_missing_search_path",
        replace_once(
            "SECURITY DEFINER\nSET search_path = pg_catalog",
            "SECURITY DEFINER",
        ),
    ),
    (
        "wave3_core_table_tamper",
        append_sql("ALTER TABLE core.outbox_events DISABLE ROW LEVEL SECURITY;"),
    ),
    (
        "wave3_begin_statement",
        append_sql("BEGIN;"),
    ),
    (
        "wave3_password_statement",
        append_sql("CREATE ROLE shadow_worker LOGIN PASSWORD 'secret';"),
    ),
    (
        "wave3_policy_weak_with_check",
        replace_once(
            "WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);",
            "WITH CHECK (true);",
        ),
    ),
    (
        "wave3_remove_prune_owner",
        remove_line(
            "ALTER FUNCTION runtime.prune_dispatched_outbox(core.jixia_uuidv7, TIMESTAMPTZ) OWNER TO jixia_outbox_worker;"
        ),
    ),
]


CASES_0005: list[tuple[str, Callable[[str], str]]] = [
    (
        "wave4_remove_archive_force_rls",
        remove_line("ALTER TABLE runtime.audit_archive_batches FORCE ROW LEVEL SECURITY;"),
    ),
    (
        "wave4_remove_archive_enable_rls",
        remove_line("ALTER TABLE runtime.audit_archive_batches ENABLE ROW LEVEL SECURITY;"),
    ),
    (
        "wave4_role_login",
        replace_once(
            "CREATE ROLE jixia_audit_retention NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS NOLOGIN;",
            "CREATE ROLE jixia_audit_retention NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS LOGIN;",
        ),
    ),
    (
        "wave4_role_superuser",
        replace_once(
            "CREATE ROLE jixia_audit_retention NOSUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS NOLOGIN;",
            "CREATE ROLE jixia_audit_retention SUPERUSER NOCREATEDB NOCREATEROLE BYPASSRLS NOLOGIN;",
        ),
    ),
    (
        "wave4_remove_table_public_revoke",
        remove_line("REVOKE ALL ON runtime.audit_archive_batches FROM PUBLIC;"),
    ),
    (
        "wave4_append_public_table_select",
        append_sql("GRANT SELECT ON runtime.audit_archive_batches TO PUBLIC;"),
    ),
    (
        "wave4_append_app_table_select",
        append_sql("GRANT SELECT ON runtime.audit_archive_batches TO jixia_app;"),
    ),
    (
        "wave4_append_app_function_execute",
        append_sql(
            "GRANT EXECUTE ON FUNCTION runtime.audit_retention_tenants(TIMESTAMPTZ) TO jixia_app;"
        ),
    ),
    (
        "wave4_append_audit_update_grant",
        append_sql("GRANT UPDATE ON core.audit_logs TO jixia_audit_retention;"),
    ),
    (
        "wave4_append_audit_column_update_grant",
        append_sql("GRANT UPDATE (id) ON core.audit_logs TO jixia_audit_retention;"),
    ),
    (
        "wave4_append_public_function_execute",
        append_sql(
            "GRANT EXECUTE ON FUNCTION runtime.purge_archived_audit_chunk(core.jixia_uuidv7, core.jixia_uuidv7, INTEGER, UUID) TO PUBLIC;"
        ),
    ),
    (
        "wave4_remove_function_public_revoke",
        remove_line("REVOKE ALL ON FUNCTION runtime.audit_retention_tenants(TIMESTAMPTZ) FROM PUBLIC;"),
    ),
    (
        "wave4_function_missing_security_definer",
        replace_once("SECURITY DEFINER\n", ""),
    ),
    (
        "wave4_trigger_missing_search_path",
        replace_once(
            "LANGUAGE plpgsql\nSET search_path = pg_catalog\nAS $$\nBEGIN\n    IF TG_OP",
            "LANGUAGE plpgsql\nAS $$\nBEGIN\n    IF TG_OP",
        ),
    ),
    (
        "wave4_function_missing_search_path",
        replace_once(
            "CREATE FUNCTION runtime.audit_retention_tenants(p_cutoff TIMESTAMPTZ)\nRETURNS TABLE(tenant_id core.jixia_uuidv7)\nLANGUAGE plpgsql\nSTABLE\nSECURITY DEFINER\nSET search_path = pg_catalog",
            "CREATE FUNCTION runtime.audit_retention_tenants(p_cutoff TIMESTAMPTZ)\nRETURNS TABLE(tenant_id core.jixia_uuidv7)\nLANGUAGE plpgsql\nSTABLE\nSECURITY DEFINER",
        ),
    ),
    (
        "wave4_remove_owner_alter",
        remove_line(
            "ALTER FUNCTION runtime.audit_retention_tenants(TIMESTAMPTZ) OWNER TO jixia_audit_retention;"
        ),
    ),
    (
        "wave4_trigger_missing_365_days",
        replace_once(
            "OLD.occurred_at < (pg_catalog.now() - interval '365 days')",
            "OLD.occurred_at < (pg_catalog.now() - interval '364 days')",
        ),
    ),
    (
        "wave4_trigger_missing_current_user",
        replace_once("       AND current_user = 'jixia_audit_retention'\n", ""),
    ),
    (
        "wave4_trigger_missing_purge_guc",
        replace_once(
            "       AND pg_catalog.current_setting('jixia.audit_retention_purge', true) = 'on'\n",
            "",
        ),
    ),
    (
        "wave4_trigger_security_definer",
        replace_once(
            "LANGUAGE plpgsql\nSET search_path = pg_catalog\nAS $$\nBEGIN\n    IF TG_OP",
            "LANGUAGE plpgsql\nSECURITY DEFINER\nSET search_path = pg_catalog\nAS $$\nBEGIN\n    IF TG_OP",
        ),
    ),
    (
        "wave4_remove_trigger_function_replacement",
        remove_block(
            "CREATE OR REPLACE FUNCTION core.prevent_audit_log_mutation()\n"
            "RETURNS trigger\n"
            "LANGUAGE plpgsql\n"
            "SET search_path = pg_catalog\n"
            "AS $$\n"
            "BEGIN\n"
            "    IF TG_OP = 'DELETE'\n"
            "       AND current_user = 'jixia_audit_retention'\n"
            "       AND pg_catalog.current_setting('jixia.audit_retention_purge', true) = 'on'\n"
            "       AND OLD.occurred_at < (pg_catalog.now() - interval '365 days')\n"
            "    THEN\n"
            "        RETURN OLD;\n"
            "    END IF;\n"
            "    RAISE EXCEPTION 'core.audit_logs is append-only and rejects UPDATE and DELETE'\n"
            "        USING ERRCODE = '42501';\n"
            "END;\n"
            "$$;\n"
        ),
    ),
    (
        "wave4_register_old_nine_parameters",
        replace_once(
            "CREATE FUNCTION runtime.register_audit_archive_batch(\n"
            "  p_batch_id core.jixia_uuidv7,\n"
            "  p_tenant_id core.jixia_uuidv7,",
            "CREATE FUNCTION runtime.register_audit_archive_batch(\n"
            "  p_tenant_id core.jixia_uuidv7,",
        ),
    ),
    (
        "wave4_purge_for_update_skip_locked",
        replace_once(
            "    ORDER BY a.occurred_at ASC, a.id ASC\n"
            "    LIMIT p_chunk_limit\n"
            "  ),\n"
            "  deleted AS (",
            "    ORDER BY a.occurred_at ASC, a.id ASC\n"
            "    LIMIT p_chunk_limit\n"
            "    FOR UPDATE SKIP LOCKED\n"
            "  ),\n"
            "  deleted AS (",
        ),
    ),
    (
        "wave4_purge_missing_advisory_lock",
        replace_once(
            "  PERFORM pg_catalog.pg_advisory_xact_lock(\n"
            "    pg_catalog.hashtextextended('jixia.audit_retention:' || p_tenant_id::text, 0)\n"
            "  );\n",
            "",
        ),
    ),
    (
        "wave4_purge_missing_cutoff_recheck",
        replace_once(
            "  IF v_cutoff_occurred_at > pg_catalog.now() - interval '365 days' THEN\n"
            "    RAISE EXCEPTION 'audit archive cutoff must be at least 365 days in the past'\n"
            "      USING ERRCODE = '22023';\n"
            "  END IF;\n",
            "",
        ),
    ),
    (
        "wave4_remove_archive_cutoff_check",
        remove_line(
            "  CONSTRAINT audit_archive_batches_cutoff_check CHECK (max_occurred_at < cutoff_occurred_at),"
        ),
    ),
    (
        "wave4_remove_archive_grant",
        remove_line(
            "GRANT SELECT, INSERT, UPDATE ON runtime.audit_archive_batches TO jixia_audit_retention;"
        ),
    ),
    (
        "wave4_remove_role_audit_delete_grant",
        remove_line("GRANT SELECT, INSERT, DELETE ON core.audit_logs TO jixia_audit_retention;"),
    ),
    (
        "wave4_core_table_tamper",
        append_sql("ALTER TABLE core.audit_logs DISABLE ROW LEVEL SECURITY;"),
    ),
    (
        "wave4_begin_statement",
        append_sql("BEGIN;"),
    ),
    (
        "wave4_password_statement",
        append_sql("CREATE ROLE shadow_audit LOGIN PASSWORD 'secret';"),
    ),
    (
        "wave4_with_grant_option",
        append_sql(
            "GRANT SELECT ON runtime.audit_archive_batches TO jixia_audit_retention WITH GRANT OPTION;"
        ),
    ),
    (
        "wave4_policy_weak_with_check",
        replace_once(
            "WITH CHECK (tenant_id = NULLIF(current_setting('app.current_tenant_id', true), '')::uuid);",
            "WITH CHECK (true);",
        ),
    ),
]


EVIDENCE_CASES: list[
    tuple[str, Path, Callable[[str], str] | None, str]
] = [
    (
        "wave4_evidence_missing_file",
        PHASE1_EVIDENCE,
        None,
        "missing Phase 1 evidence report",
    ),
    (
        "wave4_evidence_cjk_text",
        PHASE1_EVIDENCE,
        lambda text: text + "\n\u4e2d\u6587\n",
        "must contain only English text",
    ),
    (
        "wave4_evidence_missing_layer_b_section",
        PHASE1_EVIDENCE,
        remove_line("### B3. Audit, Outbox and Resources"),
        "missing required section",
    ),
    (
        "wave4_evidence_missing_load_bench_section",
        PHASE1_EVIDENCE,
        remove_line("## Load Benchmark Evidence"),
        "missing required section",
    ),
    (
        "wave4_evidence_missing_command_anchor",
        PHASE1_EVIDENCE,
        lambda text: text.replace(
            "python scripts/test_verify_contracts.py",
            "python scripts/test_other.py",
        ),
        "missing required command evidence",
    ),
    (
        "wave4_evidence_missing_result_anchor",
        PHASE1_EVIDENCE,
        lambda text: text.replace(
            "ALL RLS CHECKS PASSED",
            "RLS CHECKS RECORDED",
        ),
        "missing required result evidence",
    ),
]


SERVER_SQLX_REJECT_CASES: list[tuple[str, str]] = [
    (
        "server_sqlx_direct_use",
        "\nuse jixia_kernel::sqlx;\n",
    ),
    (
        "server_sqlx_path_reference",
        "\nfn kernel_sqlx_probe(pool: jixia_kernel::sqlx::PgPool) -> jixia_kernel::sqlx::PgPool {\n"
        "    pool\n"
        "}\n",
    ),
    (
        "server_sqlx_grouped_use",
        "\nuse jixia_kernel::{sqlx, AuthService};\n",
    ),
    (
        "server_sqlx_raw_identifier_use",
        "\nuse jixia_kernel::r#sqlx;\n",
    ),
    (
        "server_sqlx_multiline_nested_use",
        "\nuse jixia_kernel::{\n"
        "    sqlx::{\n"
        "        postgres::PgPoolOptions,\n"
        "        PgPool,\n"
        "    },\n"
        "    AuthService,\n"
        "};\n",
    ),
    (
        "server_sqlx_raw_string_offset_use",
        "\nconst SQL: &str = r#\"SELECT 1\"#;\n"
        "use jixia_kernel::sqlx;\n",
    ),
    (
        "server_sqlx_raw_string_comment_token_use",
        "\nconst SQL: &str = r#\"/*\"#;\n"
        "use jixia_kernel::sqlx;\n",
    ),
    (
        "server_sqlx_raw_identifier_grouped_use",
        "\nuse r#jixia_kernel::{AuthService, sqlx};\n",
    ),
    (
        "server_sqlx_raw_identifier_grouped_raw_use",
        "\nuse r#jixia_kernel::{AuthService, r#sqlx};\n",
    ),
    (
        "server_sqlx_raw_identifier_glob_use",
        "\nuse r#jixia_kernel::*;\n",
    ),
    (
        "server_sqlx_doc_string_before_grouped_use",
        "\n#[doc = \"use bearer auth\"]\n"
        "use jixia_kernel::{AuthService, sqlx};\n",
    ),
    (
        "server_sqlx_function_string_before_grouped_use",
        "\nfn hint() -> &'static str { \"use bearer auth\" }\n"
        "use jixia_kernel::{AuthService, sqlx};\n",
    ),
    (
        "server_sqlx_raw_identifier_keyword_before_use",
        "\nfn r#use() {}\nuse jixia_kernel::sqlx;\n",
    ),
    (
        "server_sqlx_precise_capture_before_grouped_use",
        "\nfn capture<'a, T>(value: &'a T) -> impl Sized + use<'a, T> { value }\n"
        "use jixia_kernel::{AuthService, sqlx};\n",
    ),
]

SERVER_SQLX_ALLOW_CASES: list[tuple[str, Path, str]] = [
    (
        "server_sqlx_comment_only",
        SERVER_SOURCE,
        "\n// use jixia_kernel::sqlx;\n"
        "/* use jixia_kernel::{sqlx, AuthService}; */\n",
    ),
    (
        "server_sqlx_test_source",
        SERVER_TEST_SOURCE,
        "use jixia_kernel::sqlx;\n",
    ),
    (
        "server_sqlx_ordinary_string_only",
        SERVER_SOURCE,
        "\nconst SERVER_SQLX_LITERAL: &str = \"jixia_kernel::sqlx\";\n",
    ),
]


def check_server_sqlx_guard_cases(failures: list[str]) -> None:
    for name, addition in SERVER_SQLX_REJECT_CASES:
        with tempfile.TemporaryDirectory(prefix=f"jixia-{name}-") as temp:
            snapshot = copy_snapshot(Path(temp))
            target = snapshot / SERVER_SOURCE
            original = target.read_text(encoding="utf-8")
            target.write_text(original + addition, encoding="utf-8")
            result = run_guardrails(snapshot)
            combined = result.stdout + result.stderr
            if result.returncode == 0:
                failures.append(
                    f"{name}: guardrails accepted a production jixia_kernel::sqlx reference "
                    "(rc=0, ALL CONTRACT GUARDRAILS PASSED)"
                )
                continue
            if "Traceback" in combined or "AttributeError" in combined:
                failures.append(
                    f"{name}: guardrails crashed instead of recording a controlled failure"
                )
                continue
            if "CONTRACT GUARDRAILS FAILED" not in result.stdout:
                failures.append(
                    f"{name}: guardrails failed without CONTRACT GUARDRAILS FAILED output "
                    f"(rc={result.returncode})"
                )
                continue
            if SERVER_SQLX_FAILURE not in result.stdout:
                failures.append(
                    f"{name}: expected failure text {SERVER_SQLX_FAILURE!r} not reported"
                )
                continue
            print(f"NEGATIVE_SERVER_SQLX_REJECTED case={name} rc={result.returncode}")

    for name, relative_path, contents in SERVER_SQLX_ALLOW_CASES:
        with tempfile.TemporaryDirectory(prefix=f"jixia-{name}-") as temp:
            snapshot = copy_snapshot(Path(temp))
            target = snapshot / relative_path
            if relative_path == SERVER_SOURCE:
                original = target.read_text(encoding="utf-8")
                target.write_text(original + contents, encoding="utf-8")
            else:
                target.write_text(contents, encoding="utf-8")
            result = run_guardrails(snapshot)
            combined = result.stdout + result.stderr
            if result.returncode != 0:
                failures.append(
                    f"{name}: guardrails rejected an allowed source "
                    f"(rc={result.returncode}): {result.stdout[-500:]}{result.stderr[-500:]}"
                )
                continue
            if "ALL CONTRACT GUARDRAILS PASSED" not in result.stdout:
                failures.append(
                    f"{name}: guardrails did not report success for an allowed source"
                )
                continue
            if "Traceback" in combined or "AttributeError" in combined:
                failures.append(
                    f"{name}: guardrails crashed while accepting an allowed source"
                )
                continue
            print(f"NEGATIVE_SERVER_SQLX_ALLOWED case={name} rc=0")


def check_evidence_negative_cases(failures: list[str]) -> None:
    for name, relative_path, mutate, expected in EVIDENCE_CASES:
        with tempfile.TemporaryDirectory(prefix=f"jixia-{name}-") as temp:
            snapshot = copy_snapshot(Path(temp))
            target = snapshot / relative_path
            if mutate is None:
                target.unlink()
            else:
                original = target.read_text(encoding="utf-8")
                try:
                    mutated = mutate(original)
                except AssertionError as error:
                    failures.append(f"{name}: mutation setup failed: {error}")
                    continue
                if mutated == original:
                    failures.append(f"{name}: mutation did not change {relative_path}")
                    continue
                target.write_text(mutated, encoding="utf-8")
            result = run_guardrails(snapshot)
            combined = result.stdout + result.stderr
            if result.returncode == 0:
                failures.append(
                    f"{name}: guardrails accepted a forbidden mutation (rc=0, ALL CONTRACT GUARDRAILS PASSED)"
                )
                continue
            if "Traceback" in combined or "AttributeError" in combined:
                failures.append(
                    f"{name}: guardrails crashed instead of recording a controlled failure"
                )
                continue
            if "CONTRACT GUARDRAILS FAILED" not in result.stdout:
                failures.append(
                    f"{name}: guardrails failed without CONTRACT GUARDRAILS FAILED output "
                    f"(rc={result.returncode})"
                )
                continue
            if expected not in result.stdout:
                failures.append(
                    f"{name}: expected failure text {expected!r} not reported"
                )
                continue
            print(f"NEGATIVE_EVIDENCE_REJECTED case={name} rc={result.returncode}")


WAVE3_CASES: list[tuple[str, Path, Callable[[str], str]]] = [
    (
        "wave3_remove_healthz_probe",
        LIVE_DIFFERENTIAL,
        remove_block(
            "    const healthzResponse = recordExchange(\n"
            "      \"healthz\",\n"
            "      \"none\",\n"
            "      await api(baseUrl, \"GET\", \"/healthz\", {}, undefined),\n"
            "      200,\n"
            "      \"application/json\",\n"
            "    );\n"
        ),
    ),
    (
        "wave3_remove_roles_list_operation",
        LIVE_DIFFERENTIAL,
        remove_line(
            "      await api(baseUrl, \"GET\", \"/api/v1/roles\", authA, undefined),"
        ),
    ),
    (
        "wave3_remove_mutating_idempotency_key_ref",
        OPENAPI_CONTRACT,
        remove_block(
            "      \"parameters\":\n"
            "        -\n"
            "          \"$ref\": \"#/components/parameters/IdempotencyKey\"\n"
        ),
    ),
]


def check_wave3_contract_negative_cases(failures: list[str]) -> None:
    for name, relative_path, mutate in WAVE3_CASES:
        with tempfile.TemporaryDirectory(prefix=f"jixia-{name}-") as temp:
            snapshot = copy_snapshot(Path(temp))
            target = snapshot / relative_path
            original = target.read_text(encoding="utf-8")
            try:
                mutated = mutate(original)
            except AssertionError as error:
                failures.append(f"{name}: mutation setup failed: {error}")
                continue
            if mutated == original:
                failures.append(f"{name}: mutation did not change {relative_path}")
                continue
            target.write_text(mutated, encoding="utf-8")
            result = run_guardrails(snapshot)
            combined = result.stdout + result.stderr
            if result.returncode == 0:
                failures.append(
                    f"{name}: guardrails accepted a forbidden mutation (rc=0, ALL CONTRACT GUARDRAILS PASSED)"
                )
                continue
            if "Traceback" in combined or "AttributeError" in combined:
                failures.append(
                    f"{name}: guardrails crashed instead of recording a controlled failure"
                )
                continue
            if "CONTRACT GUARDRAILS FAILED" not in result.stdout:
                failures.append(
                    f"{name}: guardrails failed without CONTRACT GUARDRAILS FAILED output "
                    f"(rc={result.returncode})"
                )
                continue
            print(f"NEGATIVE_GUARDRAIL_REJECTED case={name} rc={result.returncode}")


def check_negative_case(
    name: str,
    mutate: Callable[[str], str],
    failures: list[str],
    migration_path: Path = MIGRATION_0002,
) -> None:
    with tempfile.TemporaryDirectory(prefix=f"jixia-verify-{name}-") as temp:
        snapshot = copy_snapshot(Path(temp))
        migration = snapshot / migration_path
        original = migration.read_text(encoding="utf-8")
        try:
            mutated = mutate(original)
        except AssertionError as error:
            failures.append(f"{name}: mutation setup failed: {error}")
            return
        if mutated == original:
            failures.append(f"{name}: mutation did not change the migration")
            return
        migration.write_text(mutated, encoding="utf-8")
        result = run_guardrails(snapshot)
        combined = result.stdout + result.stderr
        if result.returncode == 0:
            failures.append(
                f"{name}: guardrails accepted a forbidden mutation (rc=0, ALL CONTRACT GUARDRAILS PASSED)"
            )
            return
        if "Traceback" in combined or "AttributeError" in combined:
            failures.append(f"{name}: guardrails crashed instead of recording a controlled failure")
            return
        if "CONTRACT GUARDRAILS FAILED" not in result.stdout:
            failures.append(
                f"{name}: guardrails failed without CONTRACT GUARDRAILS FAILED output "
                f"(rc={result.returncode})"
            )
            return
        print(f"NEGATIVE_GUARDRAIL_REJECTED case={name} rc={result.returncode}")


def check_dependency_boundaries(failures: list[str]) -> None:
    cases = [
        ("server_sqlx", Path("apps/server/Cargo.toml"), "sqlx", "apps/server must not define forbidden dependencies"),
        ("server_jiff_sqlx", Path("apps/server/Cargo.toml"), "jiff-sqlx", "apps/server must not define forbidden dependencies"),
        ("kernel_tokio", Path("crates/kernel/Cargo.toml"), "tokio", "crates/kernel production dependencies not allowed"),
    ]
    for name, path, dependency, expected in cases:
        with tempfile.TemporaryDirectory(prefix=f"jixia-deps-{name}-") as temp:
            snapshot = copy_snapshot(Path(temp))
            manifest = snapshot / path
            original = manifest.read_text(encoding="utf-8")
            manifest.write_text(original.replace("[dependencies]\n", f"[dependencies]\n{dependency}.workspace = true\n", 1), encoding="utf-8")
            result = run_guardrails(snapshot)
            if result.returncode == 0 or expected not in result.stdout or "Traceback" in result.stderr:
                failures.append(f"{name}: dependency boundary was not rejected correctly")
            else:
                print(f"NEGATIVE_DEPENDENCY_REJECTED case={name} rc={result.returncode}")


def check_domain_space_boundaries(failures: list[str]) -> None:
    cases = [
        (
            "domain_space_sqlx",
            "sqlx.workspace = true\n",
            "crates/domain-space production dependencies must be exactly",
        ),
        (
            "domain_space_domain_identity",
            'jixia-domain-identity = { path = "../domain-identity" }\n',
            "crates/domain-space production dependencies must be exactly",
        ),
        (
            "domain_space_remove_thiserror",
            None,
            "crates/domain-space production dependencies must be exactly",
        ),
    ]
    for name, addition, expected in cases:
        with tempfile.TemporaryDirectory(prefix=f"jixia-domain-space-{name}-") as temp:
            snapshot = copy_snapshot(Path(temp))
            manifest = snapshot / "crates/domain-space/Cargo.toml"
            original = manifest.read_text(encoding="utf-8")
            if addition is None:
                mutated = original.replace("thiserror.workspace = true\n", "", 1)
                if mutated == original:
                    failures.append(f"{name}: mutation setup failed to remove thiserror")
                    continue
            else:
                marker = "[dependencies]\n"
                if marker not in original:
                    failures.append(f"{name}: missing dependencies table")
                    continue
                mutated = original.replace(marker, marker + addition, 1)
            manifest.write_text(mutated, encoding="utf-8")
            result = run_guardrails(snapshot)
            if result.returncode == 0 or expected not in result.stdout or "Traceback" in result.stderr:
                failures.append(f"{name}: domain-space dependency boundary was not rejected correctly")
            else:
                print(f"NEGATIVE_DOMAIN_SPACE_REJECTED case={name} rc={result.returncode}")


def check_wave2_domain_boundaries(failures: list[str]) -> None:
    for crate_name in ["domain-authz", "domain-audit", "domain-resources"]:
        cases = [
            (
                f"{crate_name}_sqlx",
                "sqlx.workspace = true\n",
                f"crates/{crate_name} production dependencies must be exactly",
            ),
            (
                f"{crate_name}_cross_domain",
                'jixia-domain-identity = { path = "../domain-identity" }\n',
                f"crates/{crate_name} production dependencies must be exactly",
            ),
            (
                f"{crate_name}_remove_thiserror",
                None,
                f"crates/{crate_name} production dependencies must be exactly",
            ),
        ]
        for name, addition, expected in cases:
            with tempfile.TemporaryDirectory(prefix=f"jixia-{name}-") as temp:
                snapshot = copy_snapshot(Path(temp))
                manifest = snapshot / f"crates/{crate_name}/Cargo.toml"
                original = manifest.read_text(encoding="utf-8")
                if addition is None:
                    mutated = original.replace("thiserror.workspace = true\n", "", 1)
                    if mutated == original:
                        failures.append(f"{name}: mutation setup failed to remove thiserror")
                        continue
                else:
                    marker = "[dependencies]\n"
                    if marker not in original:
                        failures.append(f"{name}: missing dependencies table")
                        continue
                    mutated = original.replace(marker, marker + addition, 1)
                manifest.write_text(mutated, encoding="utf-8")
                result = run_guardrails(snapshot)
                if result.returncode == 0 or expected not in result.stdout or "Traceback" in result.stderr:
                    failures.append(f"{name}: domain crate dependency boundary was not rejected correctly")
                else:
                    print(f"NEGATIVE_WAVE2_DOMAIN_REJECTED case={name} rc={result.returncode}")


def check_domain_events_boundaries(failures: list[str]) -> None:
    cases = [
        (
            "domain_events_sqlx",
            "dependencies",
            "sqlx.workspace = true\n",
            "crates/domain-events production dependencies must be exactly",
        ),
        (
            "domain_events_cross_domain",
            "dependencies",
            'jixia-domain-identity = { path = "../domain-identity" }\n',
            "crates/domain-events production dependencies must be exactly",
        ),
        (
            "domain_events_remove_thiserror",
            "remove_thiserror",
            None,
            "crates/domain-events production dependencies must be exactly",
        ),
        (
            "domain_events_dev_dependency",
            "dev_dependencies",
            "serde_json.workspace = true\n",
            "crates/domain-events dev dependencies not allowed",
        ),
    ]
    for name, kind, addition, expected in cases:
        with tempfile.TemporaryDirectory(prefix=f"jixia-{name}-") as temp:
            snapshot = copy_snapshot(Path(temp))
            manifest = snapshot / "crates/domain-events/Cargo.toml"
            original = manifest.read_text(encoding="utf-8")
            if kind == "remove_thiserror":
                mutated = original.replace("thiserror.workspace = true\n", "", 1)
                if mutated == original:
                    failures.append(f"{name}: mutation setup failed to remove thiserror")
                    continue
            elif kind == "dev_dependencies":
                marker = "[dev-dependencies]\n"
                if marker not in original:
                    failures.append(f"{name}: missing dev-dependencies table")
                    continue
                mutated = original.replace(marker, marker + addition, 1)
            else:
                marker = "[dependencies]\n"
                if marker not in original:
                    failures.append(f"{name}: missing dependencies table")
                    continue
                mutated = original.replace(marker, marker + addition, 1)
            manifest.write_text(mutated, encoding="utf-8")
            result = run_guardrails(snapshot)
            if result.returncode == 0 or expected not in result.stdout or "Traceback" in result.stderr:
                failures.append(f"{name}: domain-events dependency boundary was not rejected correctly")
            else:
                print(f"NEGATIVE_DOMAIN_EVENTS_REJECTED case={name} rc={result.returncode}")


M1_02_DOMAIN_LINK_PATHS = [
    Path("docs/phase-2/m1/domains/M1-02-domain-overview.md"),
    Path("docs/phase-2/m1/domains/M1-02-core-boundary.md"),
    Path("docs/phase-2/m1/domains/M1-02-community-boundary.md"),
    Path("docs/phase-2/m1/domains/M1-02-domain-ownership.md"),
    Path("docs/phase-2/m1/domains/M1-02-context-map.md"),
    Path("docs/phase-2/m1/domains/M1-02-module-dependency-rules.md"),
    Path("docs/phase-2/m1/domains/M1-02-architecture-decisions.md"),
]
M1_02_INDEX_DOC = Path("docs/phase-2/m1/M1-02-domain-boundary.md")
M1_02_ARCHITECTURE_DECISIONS_DOC = Path(
    "docs/phase-2/m1/domains/M1-02-architecture-decisions.md"
)

M1_DOC_PATHS = [
    Path("docs/phase-2/m1/README.md"),
    Path("docs/phase-2/m1/M1-01-core-implementation-audit.md"),
    Path("docs/phase-2/m1/M1-02-domain-boundary.md"),
    Path("docs/phase-2/m1/M1-03-domain-model.md"),
    Path("docs/phase-2/m1/M1-04-database-design.md"),
    Path("docs/phase-2/m1/M1-05-core-integration-contracts.md"),
    Path("docs/phase-2/m1/M1-06-authorization-design.md"),
    Path("docs/phase-2/m1/M1-07-domain-events.md"),
    Path("docs/phase-2/m1/M1-08-api-contracts.md"),
    Path("docs/phase-2/m1/M1-09-test-strategy.md"),
    Path("docs/phase-2/m1/M1-10-architecture-review.md"),
    Path("docs/phase-2/m1/M1-12-acceptance-report.md"),
    Path("docs/phase-2/m1/audits/M1-01-project-structure-and-domain-audit.md"),
    Path("docs/phase-2/m1/audits/M1-01-identity-and-principal-audit.md"),
    Path("docs/phase-2/m1/audits/M1-01-tenant-and-organization-audit.md"),
    Path("docs/phase-2/m1/audits/M1-01-resource-and-space-audit.md"),
    Path("docs/phase-2/m1/audits/M1-01-membership-audit.md"),
    Path("docs/phase-2/m1/audits/M1-01-authorization-audit.md"),
    Path("docs/phase-2/m1/audits/M1-01-event-outbox-and-audit-log-audit.md"),
    Path("docs/phase-2/m1/audits/M1-01-database-audit.md"),
    Path("docs/phase-2/m1/audits/M1-01-api-contract-and-testing-audit.md"),
    Path("docs/phase-2/m1/audits/M1-01-config-plugin-and-agent-audit.md"),
    Path("docs/phase-2/m1/gap-analysis/M1-01-integration-gap-analysis.md"),
    Path("docs/phase-2/m1/gap-analysis/M1-01-remediation-plan.md"),
    Path("docs/phase-2/m1/domains/M1-02-domain-overview.md"),
    Path("docs/phase-2/m1/domains/M1-02-core-boundary.md"),
    Path("docs/phase-2/m1/domains/M1-02-community-boundary.md"),
    Path("docs/phase-2/m1/domains/M1-02-domain-ownership.md"),
    Path("docs/phase-2/m1/domains/M1-02-context-map.md"),
    Path("docs/phase-2/m1/domains/M1-02-module-dependency-rules.md"),
    Path("docs/phase-2/m1/domains/M1-02-architecture-decisions.md"),
]

M1_FINAL_REPORT = Path("docs/phase-2/m1/M1-01-core-implementation-audit.md")

M1_REPORT_LINK_PATHS = [
    path
    for path in M1_DOC_PATHS
    if "audits" in path.parts or "gap-analysis" in path.parts
]

M1_ADR_PATHS = [
    Path("docs/decisions/0013-community-bounded-context.md"),
    Path("docs/decisions/0014-community-space-one-to-one-mapping.md"),
    Path("docs/decisions/0015-community-delegates-membership-to-core.md"),
    Path("docs/decisions/0016-principal-as-unified-community-actor.md"),
    Path("docs/decisions/0017-core-authorization-single-enforcement-point.md"),
    Path("docs/decisions/0018-community-owned-business-data-schema.md"),
    Path("docs/decisions/0019-separate-topic-post-comment-aggregates.md"),
    Path("docs/decisions/0020-bounded-community-settings-model.md"),
    Path("docs/decisions/0021-postgresql-composite-ownership-constraints.md"),
    Path("docs/decisions/0022-community-events-via-core-outbox.md"),
    Path("docs/decisions/0023-community-modular-monolith-boundary.md"),
    Path("docs/decisions/0024-defer-plugin-runtime-in-community-m1.md"),
]


def remove_links_to_document(document_name: str) -> Callable[[str], str]:
    pattern = re.compile(r"\]\(" + re.escape(document_name) + r"(?:#[^)]*)?\)")

    def mutate(text: str) -> str:
        mutated = pattern.sub("](README.md)", text)
        if mutated == text:
            raise AssertionError(f"no markdown links to remove for {document_name}")
        return mutated

    return mutate


def remove_d07_consequences(text: str) -> str:
    marker = "### D-07"
    start = text.find(marker)
    if start == -1:
        raise AssertionError("missing D-07 decision heading")
    next_heading = text.find("\n### ", start + 1)
    end = len(text) if next_heading == -1 else next_heading
    section = text[start:end]
    mutated = re.sub(
        r"^- \*\*Consequences:\*\*.*\n?",
        "",
        section,
        count=1,
        flags=re.MULTILINE,
    )
    if mutated == section:
        raise AssertionError("missing Consequences field in D-07")
    return text[:start] + mutated + text[end:]


def check_m1_negative_cases(failures: list[str]) -> None:
    cases: list[tuple[str, Path, Callable[[str], str] | None, str | tuple[str, ...]]] = []
    for path in M1_ADR_PATHS:
        cases.append(
            (
                f"m1_missing_adr_{path.stem}",
                path,
                None,
                f"required file missing: {path.as_posix()}",
            )
        )
    for path in M1_DOC_PATHS:
        cases.append(
            (
                f"m1_missing_doc_{path.stem}",
                path,
                None,
                f"required file missing: {path.as_posix()}",
            )
        )
    for path in M1_DOC_PATHS:
        if path.name == "README.md":
            continue
        cases.append(
            (
                f"m1_unlinked_doc_{path.stem}",
                Path("docs/phase-2/m1/README.md"),
                remove_links_to_document(
                    path.relative_to(Path("docs/phase-2/m1")).as_posix()
                ),
                f"docs/phase-2/m1/README.md missing link to {path.as_posix()}",
            )
        )
    for path in M1_REPORT_LINK_PATHS:
        relative_target = path.relative_to(Path("docs/phase-2/m1")).as_posix()
        cases.append(
            (
                f"m1_final_report_unlinked_{path.stem}",
                M1_FINAL_REPORT,
                remove_links_to_document(relative_target),
                f"{M1_FINAL_REPORT.as_posix()} missing link to {path.as_posix()}",
            )
        )
    for path in M1_02_DOMAIN_LINK_PATHS:
        relative_target = path.relative_to(Path("docs/phase-2/m1")).as_posix()
        cases.append(
            (
                f"m1_02_index_unlinked_{path.stem}",
                M1_02_INDEX_DOC,
                remove_links_to_document(relative_target),
                f"{M1_02_INDEX_DOC.as_posix()} missing link to {path.as_posix()}",
            )
        )
    cases.append(
        (
            "m1_cjk_doc_text",
            Path("docs/phase-2/m1/M1-02-domain-boundary.md"),
            lambda text: text + "\n\nCJK probe: \u8bed\u8a00\u68c0\u67e5\n",
            "CJK text found in repository files: docs/phase-2/m1/M1-02-domain-boundary.md",
        )
    )
    cases.append(
        (
            "m1_broken_relative_link",
            Path("docs/phase-2/m1/M1-02-domain-boundary.md"),
            lambda text: text + "\n[broken](missing-document.md)\n",
            "broken markdown link in docs/phase-2/m1/M1-02-domain-boundary.md: missing-document.md",
        )
    )
    cases.append(
        (
            "m1_broken_anchor",
            Path("docs/phase-2/m1/M1-12-acceptance-report.md"),
            lambda text: text + "\n[broken anchor](M1-03-domain-model.md#no-such-heading)\n",
            "broken markdown anchor in docs/phase-2/m1/M1-12-acceptance-report.md: M1-03-domain-model.md#no-such-heading",
        )
    )
    cases.append(
        (
            "m1_decisions_readme_missing_adr_link",
            Path("docs/decisions/README.md"),
            remove_links_to_document("0013-community-bounded-context.md"),
            "docs/decisions/README.md missing link to docs/decisions/0013-community-bounded-context.md",
        )
    )
    cases.append(
        (
            "m1_adr_missing_evidence_section",
            Path("docs/decisions/0013-community-bounded-context.md"),
            lambda text: text.replace("## Evidence\n", "", 1),
            "docs/decisions/0013-community-bounded-context.md missing section: Evidence",
        )
    )
    cases.append(
        (
            "m1_02_architecture_decisions_missing_d07_consequences",
            M1_02_ARCHITECTURE_DECISIONS_DOC,
            remove_d07_consequences,
            f"{M1_02_ARCHITECTURE_DECISIONS_DOC.as_posix()} D-07 missing required field: Consequences",
        )
    )
    cases.append(
        (
            "m1_02_missing_core_anchor",
            M1_02_INDEX_DOC,
            remove_block("## Bounded context definition\n"),
            (
                "broken markdown anchor in docs/phase-2/m1/M1-12-acceptance-report.md: "
                "M1-02-domain-boundary.md#bounded-context-definition",
                "docs/phase-2/m1/M1-02-domain-boundary.md missing required heading anchor #bounded-context-definition",
            ),
        )
    )
    for name, relative_path, mutate, expected in cases:
        with tempfile.TemporaryDirectory(prefix=f"jixia-{name}-") as temp:
            snapshot = copy_snapshot(Path(temp))
            target = snapshot / relative_path
            if mutate is None:
                target.unlink()
            else:
                original = target.read_text(encoding="utf-8")
                try:
                    mutated = mutate(original)
                except AssertionError as error:
                    failures.append(f"{name}: mutation setup failed: {error}")
                    continue
                if mutated == original:
                    failures.append(f"{name}: mutation did not change {relative_path}")
                    continue
                target.write_text(mutated, encoding="utf-8")
            result = run_guardrails(snapshot)
            combined = result.stdout + result.stderr
            if result.returncode == 0:
                failures.append(
                    f"{name}: guardrails accepted a forbidden mutation (rc=0, ALL CONTRACT GUARDRAILS PASSED)"
                )
                continue
            if "Traceback" in combined or "AttributeError" in combined:
                failures.append(
                    f"{name}: guardrails crashed instead of recording a controlled failure"
                )
                continue
            if "CONTRACT GUARDRAILS FAILED" not in result.stdout:
                failures.append(
                    f"{name}: guardrails failed without CONTRACT GUARDRAILS FAILED output "
                    f"(rc={result.returncode})"
                )
                continue
            expected_texts = (expected,) if isinstance(expected, str) else expected
            missing_texts = [item for item in expected_texts if item not in result.stdout]
            if missing_texts:
                failures.append(
                    f"{name}: expected failure text {missing_texts!r} not reported"
                )
                continue
            print(f"NEGATIVE_M1_REJECTED case={name} rc={result.returncode}")


def check_legacy_guard_negative_cases(failures: list[str]) -> None:
    cases = [
        (
            "legacy_guard_module_present",
            "guard_file",
            "forbidden legacy guard module exists",
        ),
        (
            "legacy_guard_wave1_token",
            "Wave1Guard",
            "forbidden legacy guard token Wave1Guard",
        ),
        (
            "legacy_guard_module_token",
            "crate::guard",
            "forbidden legacy guard token crate::guard",
        ),
        (
            "legacy_guard_decision_token",
            "GuardDecision",
            "forbidden legacy guard token GuardDecision",
        ),
        (
            "legacy_guard_deny_request_token",
            "deny_request(",
            "forbidden legacy guard token deny_request(",
        ),
    ]
    for name, mutation, expected in cases:
        with tempfile.TemporaryDirectory(prefix=f"jixia-{name}-") as temp:
            snapshot = copy_snapshot(Path(temp))
            if mutation == "guard_file":
                target = snapshot / "crates/kernel/src/guard.rs"
                target.write_text("pub struct Wave1Guard;\n", encoding="utf-8")
            else:
                target = snapshot / "crates/kernel/src/lib.rs"
                original = target.read_text(encoding="utf-8")
                target.write_text(
                    original + f"\n// {mutation}\n",
                    encoding="utf-8",
                )
            result = run_guardrails(snapshot)
            combined = result.stdout + result.stderr
            if result.returncode == 0:
                failures.append(f"{name}: guardrails accepted forbidden legacy guard mutation")
            elif "Traceback" in combined:
                failures.append(f"{name}: guardrails crashed instead of recording a controlled failure")
            elif expected not in result.stdout:
                failures.append(
                    f"{name}: expected failure text {expected!r} not reported: {result.stdout[-500:]}"
                )
            else:
                print(f"NEGATIVE_LEGACY_GUARD_REJECTED case={name} rc={result.returncode}")


def main() -> int:
    failures: list[str] = []
    check_baseline(failures)
    check_dependency_boundaries(failures)
    check_domain_space_boundaries(failures)
    check_wave2_domain_boundaries(failures)
    check_domain_events_boundaries(failures)
    check_legacy_guard_negative_cases(failures)
    check_server_sqlx_guard_cases(failures)
    check_evidence_negative_cases(failures)
    check_wave3_contract_negative_cases(failures)
    check_m1_negative_cases(failures)
    for name, mutate in CASES:
        check_negative_case(name, mutate, failures)
    for name, mutate in CASES_0003:
        check_negative_case(name, mutate, failures, MIGRATION_0003)
    for name, mutate in CASES_0004:
        check_negative_case(name, mutate, failures, MIGRATION_0004)
    for name, mutate in CASES_0005:
        check_negative_case(name, mutate, failures, MIGRATION_0005)
    if failures:
        print(f"NEGATIVE_GUARDRAIL_SUITE_FAILED ({len(failures)} failures):")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    total_cases = (
        len(CASES)
        + len(CASES_0003)
        + len(CASES_0004)
        + len(CASES_0005)
        + len(EVIDENCE_CASES)
        + len(WAVE3_CASES)
        + 1
        + 3
        + 3
        + 9
        + 4
        + 5
        + len(SERVER_SQLX_REJECT_CASES)
        + len(SERVER_SQLX_ALLOW_CASES)
        + len(M1_ADR_PATHS)
        + len(M1_DOC_PATHS)
        + len(M1_DOC_PATHS) - 1
        + len(M1_REPORT_LINK_PATHS)
        + len(M1_02_DOMAIN_LINK_PATHS)
        + 1
        + 2
        + 2
        + 2
    )
    print(f"NEGATIVE_GUARDRAIL_SUITE_OK cases={total_cases} baseline=valid")
    return 0


class VerifyContractsGuardrailTest(unittest.TestCase):
    def test_guardrail_negative_regression_suite(self) -> None:
        self.assertEqual(main(), 0)


if __name__ == "__main__":
    sys.exit(main())
