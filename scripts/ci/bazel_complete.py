#!/usr/bin/env python3
"""Fails when a crate has tests that no Bazel target runs, is kept from the editor's guards or from the crate rules of
bazel/slices.bzl, or what is shipped is built with a test feature.

    scripts/ci/bazel_complete.py

`bazel test //crates/...` runs only the targets the BUILD.bazel files declare: a new crate, `main.rs` with tests, test
file or example without one would pass unrun. This reads the files alone, in a second, with neither Bazel nor Cargo;
scripts/bazel/test_parity.py compares the two builds test by test, on main. The editor's guards read every crate of
crates/, and under Bazel only those its BUILD.bazel lists: an unlisted one would pass unchecked. The crate rules are
checked by the macros of bazel/crate.bzl, so a crate declares its targets with those. What is shipped takes third-party
crates from the hubs `crates_web` and `crates_server`, which name neither `ssr` (Leptos's server-side rendering) nor
`testing`. Exit 1 when something is missing.
Standard library only.
"""

from __future__ import annotations

import ast
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

HAS_TEST = re.compile(r"^\s*#\[(?:(?:\w+::)*test\b|cfg\(test\b)", re.MULTILINE)
RUST_RULES = re.compile(r'^load\(\s*"@{1,2}rules_rust//rust[:/]', re.MULTILINE)

SHIPPED_HUBS = ["crates_server", "crates_web"]
TEST_FEATURES = ["ssr", "testing"]


def has_tests(path: Path) -> bool:
    return HAS_TEST.search(path.read_text(encoding="utf-8")) is not None


def missing_in(crate: Path) -> list[str]:
    """What the crate in this folder has that its BUILD.bazel does not run."""
    build = crate / "BUILD.bazel"
    if not build.is_file():
        return ["no BUILD.bazel"]
    rules = build.read_text(encoding="utf-8")
    main = crate / "src/main.rs"
    found = []
    if RUST_RULES.search(rules):
        found.append("BUILD.bazel loads rules_rust's rules, which the crate rules of bazel/slices.bzl do not see")
    if any(has_tests(f) for f in (crate / "src").rglob("*.rs") if f != main) and "cityloom_unit_test(" not in rules:
        found.append("tests in src/ and no cityloom_unit_test")
    if main.is_file() and has_tests(main) and "cityloom_main_test(" not in rules:
        found.append("tests in src/main.rs and no cityloom_main_test")
    if any((crate / "tests").glob("*.rs")) and "cityloom_integration_tests(" not in rules:
        found.append("tests/ and no cityloom_integration_tests")
    manifest = tomllib.loads((crate / "Cargo.toml").read_text(encoding="utf-8"))
    for example in manifest.get("example", []):
        if example.get("test") and f'"{example["name"]}"' not in rules:
            found.append(f"the tested example {example['name']} has no target")
    return found


def strings(node: ast.expr) -> list[str] | None:
    """The list of strings written out at `node`, or None for anything else."""
    if isinstance(node, ast.List) and all(isinstance(e, ast.Constant) and isinstance(e.value, str) for e in node.elts):
        return [e.value for e in node.elts]
    return None


def hub_faults(text: str) -> list[str]:
    """The test features that `text`, third_party/crates.MODULE.bazel, turns on in a hub of what is shipped."""
    found = []
    for node in ast.walk(ast.parse(text)):
        if not isinstance(node, ast.Call):
            continue
        call = ast.unparse(node.func)
        if call not in ("crate.spec", "crate.annotation"):
            continue
        given = {keyword.arg: keyword.value for keyword in node.keywords}
        spec = call == "crate.spec"
        named = given.get("package" if spec else "crate")
        name = named.value if isinstance(named, ast.Constant) else f"line {node.lineno}"
        wanted = given.get("features" if spec else "crate_features")
        if node.args or None in given:
            found.append(f"third_party: {name}: cannot read its arguments")
            continue
        if wanted is None and not spec:
            continue
        # An annotation that names no hub is every hub's.
        hubs = strings(given["repositories"]) if "repositories" in given else None if spec else SHIPPED_HUBS
        features = [] if wanted is None else strings(wanted)
        if hubs is None:
            found.append(f"third_party: {name}: cannot read its repositories")
            continue
        shipped = [hub for hub in SHIPPED_HUBS if hub in hubs]
        if shipped and features is None:
            found.append(f"third_party: {name}: cannot read its features")
            continue
        found += [
            f"third_party: {name} turns on {feature} in {hub}, which is shipped"
            for hub in shipped
            for feature in TEST_FEATURES
            if feature in features
        ]
    return found


def editor_crates(root: Path) -> list[str]:
    """EDITOR_CRATES of bazel/slices.bzl."""
    for node in ast.parse((root / "bazel/slices.bzl").read_text(encoding="utf-8")).body:
        if isinstance(node, ast.Assign) and ast.unparse(node.targets[0]) == "EDITOR_CRATES":
            names = strings(node.value)
            if names is not None:
                return names
    raise ValueError("bazel/slices.bzl has no list EDITOR_CRATES")


def unseen(root: Path, crates: list[Path]) -> list[str]:
    """What the editor's guards would not see: each is data of the editor's unit test (its BUILD.bazel)."""
    editor = root / "crates/cityloom_editor"
    rules = (editor / "BUILD.bazel").read_text(encoding="utf-8")
    found = []
    listed = editor_crates(root)
    for crate in crates:
        manifest = tomllib.loads((crate / "Cargo.toml").read_text(encoding="utf-8"))
        marked = manifest.get("package", {}).get("metadata", {}).get("cityloom", {}).get("editor")
        package = "" if crate == editor else f"//{crate.relative_to(root).as_posix()}"
        wanted = ["guard_inputs"] + (["sources"] if marked and crate != editor else [])
        name = crate.relative_to(root).as_posix()
        if bool(marked) != (crate.name in listed):
            found.append(f"{name}: `editor = true` in its Cargo.toml and EDITOR_CRATES of bazel/slices.bzl differ")
        found += [
            f'{name}: not in data of crates/cityloom_editor/BUILD.bazel: "{package}:{target}"'
            for target in wanted
            if f'"{package}:{target}"' not in rules
        ]
    return found


def missing(root: Path) -> list[str]:
    crates = sorted(manifest.parent for manifest in (root / "crates").rglob("Cargo.toml"))
    if not crates:
        return ["no crate found under crates/"]
    found = [f"{crate.relative_to(root)}: {what}" for crate in crates for what in missing_in(crate)]
    hubs = hub_faults((root / "third_party/crates.MODULE.bazel").read_text(encoding="utf-8"))
    return found + unseen(root, crates) + hubs


def main() -> int:
    found = missing(ROOT)
    for line in found:
        print(line, file=sys.stderr)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
