#!/usr/bin/env python3
"""Fails when a crate has tests that no Bazel target runs, or is kept from the editor's guards.

    scripts/ci/bazel_complete.py

`bazel test //crates/...` runs only the targets the BUILD.bazel files declare: a new crate, `main.rs` with tests, test
file or example without one would pass unrun. This reads the files alone, in a second, with neither Bazel nor Cargo;
scripts/bazel/test_parity.py compares the two builds test by test, on main. The editor's guards read every crate of
crates/, and under Bazel only those its BUILD.bazel lists: an unlisted one would pass unchecked. Exit 1 when something
is missing.
Standard library only.
"""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

HAS_TEST = re.compile(r"^\s*#\[(?:(?:\w+::)*test\b|cfg\(test\b)", re.MULTILINE)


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


def unseen(root: Path, crates: list[Path]) -> list[str]:
    """What the editor's guards would not see: each is data of the editor's unit test (its BUILD.bazel)."""
    editor = root / "crates/cityloom_editor"
    rules = (editor / "BUILD.bazel").read_text(encoding="utf-8")
    found = []
    for crate in crates:
        manifest = tomllib.loads((crate / "Cargo.toml").read_text(encoding="utf-8"))
        marked = manifest.get("package", {}).get("metadata", {}).get("cityloom", {}).get("editor")
        package = "" if crate == editor else f"//{crate.relative_to(root).as_posix()}"
        wanted = ["guard_inputs"] + (["sources"] if marked and crate != editor else [])
        name = crate.relative_to(root).as_posix()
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
    return found + unseen(root, crates)


def main() -> int:
    found = missing(ROOT)
    for line in found:
        print(line, file=sys.stderr)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
