#!/usr/bin/env python3
"""Runs the browser tests with Bazel (`just e2e` and its siblings).

    e2e.py [--tier ui|integration|e2e] [argument...]    `bazel test`, the arguments going to Playwright
    e2e.py --debug tests/<name>.spec.ts                 `bazel run` of the spec's tier with a window

A spec (tests/<name>.spec.ts, with or without a line number) picks its tier from tests/e2e/tiers.json.

Standard library only.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys

from ci_changes import ROOT, TIERS

TEST = ["bazel", "test", "--config=erase"]


def spec_of(arg: str) -> str | None:
    """`street` for a `tests/street.spec.ts:12` in any folder, None for what names no spec file."""
    name = arg.split(":")[0].rsplit("/", 1)[-1]
    return name.removesuffix(".spec.ts") if name.endswith(".spec.ts") else None


def tier_of(spec: str, tiers: dict) -> str:
    for tier in TIERS:
        if spec in tiers[tier]:
            return tier
    sys.exit(f"e2e: {spec}.spec.ts is in no tier of tests/e2e/tiers.json")


def as_argument(arg: str) -> str:
    """A spec as Playwright takes it: from tests/e2e."""
    return arg.removeprefix("tests/e2e/") if spec_of(arg) else arg


def test_args(args: list[str]) -> list[str]:
    return [f"--test_arg={as_argument(arg)}" for arg in args]


def commands(args: list[str], tiers: dict, tier: str | None = None) -> list[list[str]]:
    if tier is not None:
        if tier not in TIERS:
            sys.exit("e2e: unknown test tier")
        return [[*TEST, f"//tests/e2e:{tier}", *test_args(args)]]
    options = [arg for arg in args if not spec_of(arg)]
    specs: dict[str, list[str]] = {}
    for arg in args:
        if name := spec_of(arg):
            specs.setdefault(tier_of(name, tiers), []).append(arg)
    if not specs:
        if options:  # a filter may match no test of a tier
            options.append("--pass-with-no-tests")
        return [[*TEST, "--keep_going", *(f"//tests/e2e:{t}" for t in TIERS), *test_args(options)]]
    return [[*TEST, f"//tests/e2e:{t}", *test_args([*specs[t], *options])] for t in TIERS if t in specs]


def debug(spec: str, tiers: dict) -> list[str]:
    spec = as_argument(spec)
    name = spec_of(spec)
    if not name or not re.fullmatch(r"(?:tests/)?\w[\w.-]*\.spec\.ts(?::[0-9]+){0,2}", spec):
        sys.exit("e2e: name the spec to debug, as tests/<name>.spec.ts")
    return ["bazel", "run", "--config=erase", f"//tests/e2e:{tier_of(name, tiers)}", "--", spec, "--headed"]


def main(argv: list[str]) -> int:
    tiers = json.loads((ROOT / "tests/e2e/tiers.json").read_text(encoding="utf-8"))
    if argv[:1] == ["--debug"] and len(argv) == 2:
        return subprocess.call(debug(argv[1], tiers), cwd=ROOT)
    tier = None
    if argv[:1] == ["--tier"] and len(argv) > 1:
        tier, argv = argv[1], argv[2:]
    codes = [subprocess.call(command, cwd=ROOT) for command in commands(argv, tiers, tier)]
    return next((code for code in codes if code), 0)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
