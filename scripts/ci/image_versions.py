#!/usr/bin/env python3
"""Prints the versions the toolchain images and the CI jobs share, as `key=value` lines.

    scripts/ci/image_versions.py [--root <checkout>]

    rust          RUST of MODULE.bazel, the one home of the Rust release
    wasm-bindgen  WASM_BINDGEN of MODULE.bazel, which has to be the release of the `wasm-bindgen` crate the site is
                  built with (third_party/crates_web.lock)
    playwright    @playwright/test's version of tests/e2e in pnpm-lock.yaml

When GITHUB_OUTPUT is set, the lines are also appended there. Standard library only.
"""

from __future__ import annotations

import argparse
import os
import re
import sys
from pathlib import Path

MODULE = Path("MODULE.bazel")
WEB_LOCK = Path("third_party/crates_web.lock")
LOCK = Path("pnpm-lock.yaml")
# The `tests/e2e` project's entry for Playwright, under `importers:`: the lines of a project are indented further than it.
LOCKED_PLAYWRIGHT = re.compile(
    r"^  tests/e2e:\n(?:(?:    .*)?\n)*?      '@playwright/test':\n        specifier: .*\n        version: ([^\s(]+)", re.MULTILINE
)
LOCKED_WASM_BINDGEN = re.compile(r'^name = "wasm-bindgen"\nversion = "(.*)"$', re.MULTILINE)


def module_value(root: Path, name: str) -> str:
    found = re.search(rf'^{name} = "(.*)"$', (root / MODULE).read_text(encoding="utf-8"), re.MULTILINE)
    if not found:
        raise SystemExit(f"image_versions.py: no '{name} = \"<version>\"' line in {MODULE.as_posix()}")
    return found.group(1)


def wasm_bindgen_version(root: Path) -> str:
    version = module_value(root, "WASM_BINDGEN")
    locked = LOCKED_WASM_BINDGEN.findall((root / WEB_LOCK).read_text(encoding="utf-8"))
    if locked != [version]:
        raise SystemExit(
            f"image_versions.py: WASM_BINDGEN of {MODULE.as_posix()} is {version} and the wasm-bindgen crate of "
            f"{WEB_LOCK.as_posix()} is {', '.join(locked) or 'not there'}: they must be one release"
        )
    return version


def playwright_version(root: Path) -> str:
    found = LOCKED_PLAYWRIGHT.search((root / LOCK).read_text(encoding="utf-8"))
    if not found:
        raise SystemExit(f"image_versions.py: no @playwright/test version of tests/e2e in {LOCK.as_posix()}")
    return found.group(1)


def image_versions(root: Path) -> dict[str, str]:
    return {
        "rust": module_value(root, "RUST"),
        "wasm-bindgen": wasm_bindgen_version(root),
        "playwright": playwright_version(root),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    lines = "".join(f"{key}={value}\n" for key, value in image_versions(parser.parse_args().root).items())
    print(lines, end="")
    if output := os.environ.get("GITHUB_OUTPUT"):
        with open(output, "a", encoding="utf-8") as f:
            f.write(lines)
    return 0


if __name__ == "__main__":
    sys.exit(main())
