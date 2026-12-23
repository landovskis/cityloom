#!/usr/bin/env python3
"""Checks that Bazel compiles the shipped crates with the features Cargo gives them.

    scripts/bazel/feature_parity.py web|server

What Bazel compiles is read from `bazel aquery`, what Cargo compiles from `cargo tree`. Both read Cargo.toml and
Cargo.lock, but each resolves features its own way, so a build can succeed and still not be the one Cargo makes.
Exit 1 on a difference.

`web` must match exactly, for wasm32. `server` is compared on this machine's triple, where one difference passes: Bazel
compiles a crate once, while Cargo compiles a build-time copy apart, so Bazel may add a feature that Cargo gives that
copy, and a crate nothing uses, though not one that Cargo compiles for tests alone. (A crate nothing uses is an
optional dependency that only a weak feature, `dep?/serde`, names: Cargo lists it and does not compile it,
crate_universe does.)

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

# A crate is its package's name, with `_` for `-`, and its version. A crate of this repository has no version here:
# Bazel tells rustc its Cargo package's values through a file, which wins over what the action's environment shows.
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
        # The binary that is deployed, and its library.
        "targets": ["//crates/cityloom_server:server", "//crates/cityloom_server:cityloom_server_release"],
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


def package_name(label: str, version: str) -> str:
    """The package of a third-party crate, from its repository's name (`...__<package>-<version>//:<library>`). What
    an action tells rustc is the library's name, which a package may choose freely (md-5's is md5)."""
    repository = label.split("//")[0]
    suffix = "-" + version.replace("+", "-")  # as the repository's name writes it
    if "__" not in repository or not repository.endswith(suffix):
        raise ValueError(f"cannot tell which package of version {version} this is: {label}")
    return repository.rsplit("__", 1)[1].removesuffix(suffix).replace("-", "_")


def compiled(aquery: dict, triple: str) -> tuple[Crates, list[str]]:
    """The crates `bazel aquery --output=jsonproto` shows compiled for `triple`, with their features, and a problem for
    each that is compiled with more than one set of them: joined, the sets could match Cargo's where neither does. A
    compile for the build itself (a build script, a macro) is in an `-exec` configuration and is not one of them."""
    labels = {t["id"]: t["label"] for t in aquery.get("targets", [])}
    compiles: dict[tuple[str, str], list[set[str]]] = {}
    for action in aquery.get("actions", []):
        arguments = action.get("arguments", [])
        if not any(a.startswith("--target") and triple in a for a in arguments):
            continue
        if any(a.startswith("--out-dir=") and for_the_build(a) for a in arguments):
            continue
        environment = {e["key"]: e.get("value", "") for e in action.get("environmentVariables", [])}
        label = labels[action["targetId"]]
        if label.startswith("//"):
            key = (environment["CARGO_CRATE_NAME"], "")
        else:
            version = environment["CARGO_PKG_VERSION"]
            key = (package_name(label, version), version)
        features = {m.group(1) for a in arguments if (m := FEATURE.fullmatch(a))}
        if features not in compiles.setdefault(key, []):
            compiles[key].append(features)
    split = [
        f"{named(key)}: Bazel compiles it more than once, with features "
        + " and ".join(f"[{', '.join(sorted(features))}]" for features in sets)
        for key, sets in sorted(compiles.items())
        if len(sets) > 1
    ]
    return {key: set().union(*sets) for key, sets in compiles.items()}, split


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


def allowances(bazel: Crates, cargo: Crates, build_copies: Crates) -> list[str]:
    """What Bazel compiles beyond Cargo, once problems() has found nothing wrong, each kind under its own heading."""
    features = []
    unused = []
    for key in sorted(bazel):
        extra = bazel[key] - cargo.get(key, set())
        if key not in cargo and key not in build_copies:
            unused.append(named(key))
        elif key not in cargo:
            features.append(f"{named(key)}: only Bazel compiles it for what ships")
        elif extra:
            features.append(f"{named(key)}: Bazel adds {', '.join(sorted(extra))}")
    found = []
    if features:
        found += ["Allowed, for Cargo's build-time copies:", *features]
    if unused:
        found += ["Allowed, crates that nothing in Cargo's build uses:", *unused]
    return found


def problems(
    bazel: Crates, cargo: Crates, build_copies: Crates | None = None, with_tests: Crates | None = None
) -> list[str]:
    """What makes Bazel's build differ from Cargo's; none when they agree. With `build_copies`, the features Cargo gives
    the copies it compiles for the build itself, Bazel may add those, and crates of its own. `with_tests` is that and
    what Cargo compiles for tests: a crate Bazel takes from there alone is a test's dependency in what ships."""
    if not cargo:
        return ["nothing was compared"]
    found = []
    for key in sorted(cargo.keys() | bazel.keys()):
        if key not in bazel:
            found.append(f"{named(key)}: Bazel does not compile it")
        elif key not in cargo:
            if build_copies is None:
                found.append(f"{named(key)}: only Bazel compiles it")
            elif key in (with_tests or {}) and key not in build_copies:
                found.append(f"{named(key)}: only Bazel compiles it, and Cargo uses it for tests alone")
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
    bazel, split = compiled(json.loads(output("bazel", "aquery", *platform, "--output=jsonproto", query)), triple)
    cargo = cargo_tree(triple, "normal,no-proc-macro", shipped["packages"])
    build_copies = None if side == "web" else cargo_tree(triple, "normal,build", shipped["packages"])
    with_tests = None if side == "web" else cargo_tree(triple, "normal,build,dev", shipped["packages"])
    found = split + problems(bazel, cargo, build_copies, with_tests)
    if found:
        print("\n".join(found))
        return 1
    if build_copies is not None and (passed := allowances(bazel, cargo, build_copies)):
        print("\n".join(passed))
        print(f"{len(cargo)} crates, no other difference")
        return 0
    print(f"{len(cargo)} crates, no difference")
    return 0


if __name__ == "__main__":
    sys.exit(main())
