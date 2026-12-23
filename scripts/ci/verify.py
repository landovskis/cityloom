#!/usr/bin/env python3
"""Runs the browser tests that this branch's changes need, all of them, before its pull request (`just verify`).

    just verify            build, then run them
    just verify --list     only say which

The rules are those of CI's selector (ci_changes.py, spec-map.json), but presubmit runs only the tests tagged @smoke:
what else a change breaks would show only after the merge. Compares with where the branch left origin/main, and counts
what is not committed yet. Picks a free port (or E2E_PORT), so it can run beside a server or another checkout's tests.
The integration tier uses DATABASE_URL as it is when it is set. Otherwise it gets a new database in `just db`'s Postgres,
dropped afterwards, because checkouts whose migrations differ cannot share one.

Standard library only; scripts/include/tests/test_verify.py tests it.
"""

from __future__ import annotations

import argparse
import contextlib
import json
import os
import socket
import subprocess
import sys
import time
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

import ci_changes
from ci_changes import ROOT

PLAYWRIGHT = ["npx", "playwright", "test"]


class NoDatabase(Exception):
    """The integration tier's database cannot be made."""


@dataclass
class Step:
    tier: str
    command: list[str]
    folder: Path = ROOT
    database: bool = False


def changed(base: str, repo: Path = ROOT) -> list[str]:
    """The files that differ from where HEAD left `base`, uncommitted and new ones too, a bare version bump left out."""
    try:
        start = ci_changes.git("merge-base", base, "HEAD", repo=repo).strip()
    except subprocess.CalledProcessError:
        sys.exit(f"verify: cannot compare with {base}: fetch it, or name another with --base")
    files = set(ci_changes.git("diff", "--name-only", "--no-renames", start, "--", repo=repo).splitlines())
    for name, norm in (
        (ci_changes.EDITOR_TOML, ci_changes.normalize_toml),
        ("Cargo.lock", ci_changes.normalize_lock),
    ):
        if name in files and (repo / name).exists():
            before = ci_changes.git("show", f"{start}:{name}", repo=repo)
            if norm(before) == norm((repo / name).read_text(encoding="utf-8")):
                files.remove(name)
    files.update(ci_changes.git("ls-files", "--others", "--exclude-standard", repo=repo).splitlines())
    return sorted(files)


def selection(files: list[str]) -> ci_changes.Selection:
    rules = json.loads((ROOT / "scripts/ci/spec-map.json").read_text(encoding="utf-8"))
    tiers = json.loads((ROOT / "tests/e2e/tiers.json").read_text(encoding="utf-8"))
    every = sorted(p.name[: -len(".spec.ts")] for p in (ROOT / "tests/e2e/tests").glob("*.spec.ts"))
    return ci_changes.select(rules, every, files, tiers, empty_means_none=True)


def steps(s: ci_changes.Selection) -> list[Step]:
    """What to run, a tier at a time; a tier with no specs named runs whole."""
    found = []
    for tier in ci_changes.TIERS:
        if not s.runs(tier):
            continue
        specs = s.spec_args(tier).split()
        if tier == "e2e":
            found.append(Step(tier, ["scripts/e2e-archive.sh", *specs]))
        else:
            command = [*PLAYWRIGHT, f"--project={tier}", *specs]
            found.append(Step(tier, command, ROOT / "tests/e2e", database=tier == "integration"))
    return found


@contextlib.contextmanager
def database() -> Iterator[str]:
    """DATABASE_URL, or a new database in `just db`'s Postgres, dropped afterwards."""
    if url := os.environ.get("DATABASE_URL"):
        yield url
        return
    try:
        printed = subprocess.run(["just", "db"], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    except subprocess.CalledProcessError as e:
        raise NoDatabase(f"`just db` failed: {e.stderr.strip()}") from e
    server = printed.strip().split("DATABASE_URL=", 1)[1].rsplit("/", 1)[0]
    name = f"verify_{os.getpid()}"
    in_container = ["docker", "exec", "cityloom-db"]
    ready = [*in_container, "pg_isready", "-q", "-h", "127.0.0.1", "-U", "postgres"]
    for _ in range(60):
        if subprocess.run(ready, check=False).returncode == 0:
            break
        time.sleep(0.5)
    else:
        raise NoDatabase("the Postgres of `just db` does not answer")
    if subprocess.run([*in_container, "createdb", "-U", "postgres", name], check=False).returncode != 0:
        raise NoDatabase(f"cannot create the database {name}")
    try:
        yield f"{server}/{name}"
    finally:
        subprocess.run([*in_container, "dropdb", "--force", "-U", "postgres", name], check=False)


def free_port() -> str:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return str(s.getsockname()[1])


def run(todo: list[Step]) -> dict[str, bool]:
    """Builds once, then runs every tier even when one fails; whether each passed."""
    if subprocess.call(["just", "build", "server", "e2e-fixtures"], cwd=ROOT) != 0:
        sys.exit("verify: the build failed, no browser test ran")
    passed = {}
    for step in todo:
        env = {**os.environ, "E2E_PORT": os.environ.get("E2E_PORT") or free_port()}
        try:
            with database() if step.database else contextlib.nullcontext() as url:
                if url:
                    env["DATABASE_URL"] = url
                passed[step.tier] = subprocess.call(step.command, cwd=step.folder, env=env) == 0
        except NoDatabase as e:
            print(f"verify: the {step.tier} tier did not run: {e}", file=sys.stderr)
            passed[step.tier] = False
    return passed


def main() -> int:
    ap = argparse.ArgumentParser(prog="just verify", description="Run the browser tests this branch's changes need.")
    ap.add_argument("--base", default="origin/main", help="what the branch is compared with (origin/main)")
    ap.add_argument("--list", action="store_true", help="only say what would run")
    a = ap.parse_args()
    files = changed(a.base)
    todo = steps(selection(files))
    print(f"{len(files)} changed files")
    if not todo:
        print("No browser test covers them.")
        return 0
    for step in todo:
        specs = [arg for arg in step.command if arg.endswith(".spec.ts")]
        print(f"  {step.tier}: {' '.join(specs) or 'every spec'}")
    if a.list:
        return 0
    sys.stdout.flush()
    passed = run(todo)
    print("\n" + "\n".join(f"  {tier}: {'passed' if ok else 'FAILED'}" for tier, ok in passed.items()))
    return 0 if all(passed.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
