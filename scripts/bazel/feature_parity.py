#!/usr/bin/env python3
"""Checks that Bazel compiles the shipped crates with the features Cargo gives them.

    scripts/bazel/feature_parity.py web|server

What Bazel compiles is read from `bazel aquery`, what Cargo compiles from `cargo tree`. Both read Cargo.toml and
Cargo.lock, but each resolves features its own way, so a build can succeed and still not be the one Cargo makes.
Exit 1 on a difference.

`web` must match exactly, for wasm32. `server` is compared on this machine's triple, where one difference passes: Bazel
compiles a crate once, while Cargo compiles a build-time copy apart, so Bazel may add a feature that Cargo gives that
copy, and a crate nothing uses.

Standard library only; scripts/include/tests/test_bazel.py tests it.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# A crate is its name, as rustc has it, and its version. A crate of this repository has no version here: Bazel tells
# rustc its Cargo package's values through a file, which wins over what the action's environment shows.
Crates = dict[tuple[str, str], set[str]]

WASM = "wasm32-unknown-unknown"
# What each side is asked for: the roots of what ships, for Bazel and for Cargo.
SHIPPED = {
    "web": {
        "targets": ["//crates/cityloom_editor:web", "//crates/cityloom_report_pdf:web"],
        "platform": "//bazel/triples:wasm",
        "packages": ["cityloom_editor", "cityloom_report_pdf"],
    },
    "server": {
        "targets": ["//crates/cityloom_server:server"],
        "platform": None,  # this machine's
        "packages": ["cityloom_server"],
    },
}

FEATURE = re.compile(r'(?:--cfg=)?feature="([^"]+)"')


def for_the_build(argument: str) -> bool:
    """Whether `--out-dir` is in a configuration for the build itself. Only the configuration's folder says so: a
    crate's own folder may have the same letters (futures-executor)."""
    path = argument.removeprefix("--out-dir=").split("/")
    return "-exec" in path[1]


def compiled(aquery: dict, triple: str) -> Crates:
    """The crates `bazel aquery --output=jsonproto` shows compiled for `triple`, with their features. A compile for the
    build itself (a build script, a macro) is in an `-exec` configuration and is not one of them."""
    labels = {t["id"]: t["label"] for t in aquery.get("targets", [])}
    crates: Crates = {}
    for action in aquery.get("actions", []):
        arguments = action.get("arguments", [])
        if not any(a.startswith("--target") and triple in a for a in arguments):
            continue
        if any(a.startswith("--out-dir=") and for_the_build(a) for a in arguments):
            continue
        environment = {e["key"]: e.get("value", "") for e in action.get("environmentVariables", [])}
        ours = labels[action["targetId"]].startswith("//")
        key = (environment["CARGO_CRATE_NAME"], "" if ours else environment["CARGO_PKG_VERSION"])
        crates.setdefault(key, set()).update(m.group(1) for a in arguments if (m := FEATURE.fullmatch(a)))
    return crates


def resolved(tree: str) -> Crates:
    """The crates of `cargo tree --prefix none -f '{p}|{f}'`, with their features."""
    crates: Crates = {}
    for line in tree.splitlines():
        if "|" not in line:
            continue
        package, features = line.removesuffix(" (*)").split("|")  # (*) marks a crate printed before
        name, version, *source = package.split(" ")
        ours = any(part.startswith("(/") for part in source)  # a folder, not a registry or a git repository
        key = (name.replace("-", "_"), "" if ours else version.removeprefix("v"))
        crates.setdefault(key, set()).update(f for f in features.split(",") if f)
    return crates


def named(key: tuple[str, str]) -> str:
    return " ".join(part for part in key if part)


def allowances(bazel: Crates, cargo: Crates) -> list[str]:
    """What Bazel compiles beyond Cargo: the crates and the features."""
    found = []
    for key in sorted(bazel):
        if key not in cargo:
            found.append(f"{named(key)}: only Bazel compiles it")
        elif extra := bazel[key] - cargo[key]:
            found.append(f"{named(key)}: Bazel adds {', '.join(sorted(extra))}")
    return found


def problems(bazel: Crates, cargo: Crates, build_copies: Crates | None = None) -> list[str]:
    """What makes Bazel's build differ from Cargo's; none when they agree. With `build_copies`, the features Cargo gives
    the copies it compiles for the build itself, Bazel may add those, and crates of its own."""
    if not cargo:
        return ["nothing was compared"]
    found = []
    for key in sorted(cargo.keys() | bazel.keys()):
        if key not in bazel:
            found.append(f"{named(key)}: Bazel does not compile it")
        elif key not in cargo:
            if build_copies is None:
                found.append(f"{named(key)}: only Bazel compiles it")
        else:
            extra = bazel[key] - cargo[key] - (build_copies or {}).get(key, set())
            if extra:
                found.append(f"{named(key)}: Bazel adds {', '.join(sorted(extra))}")
            if lacking := cargo[key] - bazel[key]:
                found.append(f"{named(key)}: Bazel lacks {', '.join(sorted(lacking))}")
    return found


def output(*command: str) -> str:
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout


def host_triple() -> str:
    return re.search(r"(?m)^host: (.+)$", output("rustc", "--version", "--verbose")).group(1)


def cargo_tree(triple: str, edges: str, packages: list[str]) -> Crates:
    selected = [argument for package in packages for argument in ("-p", package)]
    tree = output(
        "cargo", "tree", "--locked", "--target", triple, "-e", edges, *selected, "--prefix", "none", "-f", "{p}|{f}"
    )
    return resolved(tree)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("shipped", choices=sorted(SHIPPED))
    side = ap.parse_args().shipped
    shipped = SHIPPED[side]
    triple = WASM if side == "web" else host_triple()
    platform = [f"--platforms={shipped['platform']}"] if shipped["platform"] else []
    query = f'mnemonic("Rustc", deps({" + ".join(shipped["targets"])}))'
    bazel = compiled(json.loads(output("bazel", "aquery", *platform, "--output=jsonproto", query)), triple)
    cargo = cargo_tree(triple, "normal,no-proc-macro", shipped["packages"])
    build_copies = None if side == "web" else cargo_tree(triple, "normal,build", shipped["packages"])
    found = problems(bazel, cargo, build_copies)
    if found:
        print("\n".join(found))
        return 1
    if build_copies is not None and (passed := allowances(bazel, cargo)):
        print("\n".join(["Allowed, for Cargo's build-time copies:", *passed]))
        print(f"{len(cargo)} crates, no other difference")
        return 0
    print(f"{len(cargo)} crates, no difference")
    return 0


if __name__ == "__main__":
    sys.exit(main())
