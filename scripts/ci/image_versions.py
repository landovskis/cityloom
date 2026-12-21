#!/usr/bin/env python3
"""Prints the versions the toolchain images and the CI jobs share, as `key=value` lines.

    scripts/ci/image_versions.py [--root <checkout>]

    rust          the `channel` of rust-toolchain.toml, the one home of the Rust release
    wasm-bindgen  the `wasm-bindgen = "<version>"` line of crates/cityloom_editor/Cargo.toml
    playwright    @playwright/test's version in tests/e2e/package-lock.json

When GITHUB_OUTPUT is set, the lines are also appended there. Standard library only.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import tomllib
from pathlib import Path

TOOLCHAIN = Path("rust-toolchain.toml")
CARGO = Path("crates/cityloom_editor/Cargo.toml")
LOCK = Path("tests/e2e/package-lock.json")
WASM_BINDGEN = re.compile(r'^wasm-bindgen = "(.*)"$', re.MULTILINE)


def rust_version(root: Path) -> str:
    toolchain = tomllib.loads((root / TOOLCHAIN).read_text(encoding="utf-8"))
    channel = toolchain.get("toolchain", {}).get("channel")
    if not channel:
        raise SystemExit(f"image_versions.py: no [toolchain] channel in {TOOLCHAIN.as_posix()}")
    return channel


def wasm_bindgen_version(root: Path) -> str:
    found = WASM_BINDGEN.search((root / CARGO).read_text(encoding="utf-8"))
    if not found:
        raise SystemExit(f"image_versions.py: no 'wasm-bindgen = \"<version>\"' line in {CARGO.as_posix()}")
    return found.group(1)


def playwright_version(root: Path) -> str:
    lock = json.loads((root / LOCK).read_text(encoding="utf-8"))
    version = lock.get("packages", {}).get("node_modules/@playwright/test", {}).get("version")
    if not version:
        raise SystemExit(f"image_versions.py: no @playwright/test version in {LOCK.as_posix()}")
    return version


def image_versions(root: Path) -> dict[str, str]:
    return {
        "rust": rust_version(root),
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
