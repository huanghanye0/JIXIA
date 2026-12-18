#!/usr/bin/env python3
"""Negative regression suite for the migration guardrails in verify_contracts.py.

Each case copies the repository into an isolated temporary snapshot, mutates
only the snapshot copy of migrations/0002_wave0_runtime_support.sql and asserts
that the guardrail script rejects the mutation with a controlled failure rather
than accepting it or crashing.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from collections.abc import Callable

ROOT = Path(__file__).resolve().parent.parent
MIGRATION_0002 = Path("migrations/0002_wave0_runtime_support.sql")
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


def check_negative_case(
    name: str,
    mutate: Callable[[str], str],
    failures: list[str],
) -> None:
    with tempfile.TemporaryDirectory(prefix=f"jixia-verify-{name}-") as temp:
        snapshot = copy_snapshot(Path(temp))
        migration = snapshot / MIGRATION_0002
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


def main() -> int:
    failures: list[str] = []
    check_baseline(failures)
    check_dependency_boundaries(failures)
    check_domain_space_boundaries(failures)
    for name, mutate in CASES:
        check_negative_case(name, mutate, failures)
    if failures:
        print(f"NEGATIVE_GUARDRAIL_SUITE_FAILED ({len(failures)} failures):")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    print(
        f"NEGATIVE_GUARDRAIL_SUITE_OK cases={len(CASES)} baseline=valid"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
