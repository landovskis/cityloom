#!/usr/bin/env python3
"""Checks that Bazel compiles the shipped crates with the features Cargo gives them.

    scripts/bazel/feature_parity.py web|server

What Bazel compiles is read from `bazel aquery`, what Cargo compiles from `cargo tree`. Both read Cargo.toml and
Cargo.lock, but each resolves features its own way, so a build can succeed and still not be the one Cargo makes.
Exit 1 on a difference.

What ships: `web` must match exactly, for wasm32. `server` is compared on this machine's triple, where one difference
passes: Bazel compiles a crate once, while Cargo compiles a build-time copy apart, so Bazel may add a feature that Cargo
gives that copy, and a crate nothing uses, though not one that Cargo compiles for tests alone. (A crate nothing uses is
an optional dependency that only a weak feature, `dep?/serde`, names: Cargo lists it and does not compile it,
crate_universe does.)

What is compiled for the build itself, proc macros and build dependencies, is compared on both sides, since it decides
what code is generated into what ships. Bazel must compile every crate Cargo compiles for the build, with every feature
Cargo gives it there. Because crate_universe gives a crate one set of features, Bazel may add those Cargo gives the
shipped copy, and may compile the shipped crate for the build as well. A proc macro has no shipped copy, so it must
match exactly. A build script may have the features of either copy and must have those of both. rules_rust's own tools
are not compared.

Standard library only.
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
        "targets": [
            "//crates/cityloom_api:server",
            "//crates/cityloom_api:cityloom_api_release",
            "//crates/cityloom_worker:server",
            "//crates/cityloom_worker:cityloom_worker_release",
        ],
        "platform": None,  # this machine's
        "packages": ["cityloom_api", "cityloom_worker"],
    },
}

FEATURE = re.compile(r'(?:--cfg=)?feature="([^"]+)"')
# A line of `cargo tree` without `--prefix`: the lines that draw the tree, four for each level, and what they lead to.
INDENTED = re.compile(r"([│├└─ ]*)((?:[^│├└─ ].*)?)")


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


def joined(compiles: dict[tuple[str, str], list[set[str]]], label: str = "") -> tuple[Crates, list[str]]:
    """Each crate with the features of all its compiles, and a problem for each that is compiled with more than one set
    of them: joined, the sets could match Cargo's where neither does."""
    split = [
        f"{named(key)}{label}: Bazel compiles it more than once, with features "
        + " and ".join(f"[{', '.join(sorted(features))}]" for features in sets)
        for key, sets in sorted(compiles.items())
        if len(sets) > 1
    ]
    return {key: set().union(*sets) for key, sets in compiles.items()}, split


def features_of(arguments: list[str]) -> set[str]:
    return {m.group(1) for a in arguments if (m := FEATURE.fullmatch(a))}


def environment_of(action: dict) -> dict[str, str]:
    return {e["key"]: e.get("value", "") for e in action.get("environmentVariables", [])}


def is_for_the_build(action: dict) -> bool:
    return any(a.startswith("--out-dir=") and for_the_build(a) for a in action.get("arguments", []))


def compiled(aquery: dict, triple: str) -> tuple[Crates, list[str]]:
    """The crates `bazel aquery --output=jsonproto` shows compiled for `triple`, with their features, and joined()'s
    problems. A compile for the build itself (a build script, a macro) is in an `-exec` configuration and is not one of
    them: compiled_for_the_build() has those."""
    labels = {t["id"]: t["label"] for t in aquery.get("targets", [])}
    compiles: dict[tuple[str, str], list[set[str]]] = {}
    for action in aquery.get("actions", []):
        arguments = action.get("arguments", [])
        if not any(a.startswith("--target") and triple in a for a in arguments):
            continue
        if is_for_the_build(action):
            continue
        environment = environment_of(action)
        label = labels[action["targetId"]]
        if label.startswith("//"):
            key = (environment["CARGO_CRATE_NAME"], "")
        else:
            version = environment["CARGO_PKG_VERSION"]
            key = (package_name(label, version), version)
        features = features_of(arguments)
        if features not in compiles.setdefault(key, []):
            compiles[key].append(features)
    return joined(compiles)


def compiled_for_the_build(aquery: dict) -> tuple[Crates, Crates, list[str]]:
    """The third-party crates compiled for the build itself, their build scripts apart, each with its features, and
    joined()'s problems. Only the hubs of MODULE.bazel's `crate` extension: rules_rust's own tools have other ones."""
    labels = {t["id"]: t["label"] for t in aquery.get("targets", [])}
    actions = [(labels[a["targetId"]], a) for a in aquery.get("actions", [])]
    actions = [(label, a) for label, a in actions if "+crate+" in label]
    # A build script has no crate name and no version of its own: it is its repository's crate.
    repositories = {}
    for label, action in actions:
        if not label.endswith(":_bs_"):
            version = environment_of(action)["CARGO_PKG_VERSION"]
            repositories[label.split("//")[0]] = (package_name(label, version), version)
    libraries: dict[tuple[str, str], list[set[str]]] = {}
    scripts: dict[tuple[str, str], list[set[str]]] = {}
    for label, action in actions:
        if not is_for_the_build(action):
            continue
        repository = label.split("//")[0]
        if repository not in repositories:
            raise ValueError(f"cannot tell which crate this build script is of: {label}")
        compiles = scripts if label.endswith(":_bs_") else libraries
        features = features_of(action.get("arguments", []))
        if features not in compiles.setdefault(repositories[repository], []):
            compiles[repositories[repository]].append(features)
    found, split = joined(libraries, ", for the build")
    found_scripts, split_scripts = joined(scripts, ", its build script")
    return found, found_scripts, split + split_scripts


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


def resolved_for_the_build(tree: str) -> Crates:
    """The copies Cargo compiles for the build itself, with their features: the proc macros, the build dependencies and
    all they use. `tree` is `cargo tree --no-dedupe -f '{p}|{f}'` with its indented lines, which alone say what is under
    what."""
    lines = []
    above: list[bool] = []  # for each crate this line is under, whether it is for the build
    headings: list[int] = []  # the depths of the `[build-dependencies]` headings that still hold
    for line in tree.splitlines():
        prefix, text = INDENTED.fullmatch(line).groups()
        if not text:
            continue
        depth = len(prefix) // 4
        headings = [heading for heading in headings if heading < depth]
        if text == "[build-dependencies]":
            headings.append(depth)
            continue
        del above[depth:]
        build = any(above[-1:]) or depth - 1 in headings or "(proc-macro)" in text.split("|")[0]
        above.append(build)
        if build:
            lines.append(text)
    return resolved("\n".join(lines))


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
            found += only_bazels(key, build_copies, with_tests)
        else:
            found += feature_problems(key, bazel[key], cargo[key], (build_copies or {}).get(key, set()))
    return found


def only_bazels(key: tuple[str, str], build_copies: Crates | None, with_tests: Crates | None) -> list[str]:
    """What is wrong with a crate that only Bazel compiles for what ships; the arguments are those of problems()."""
    if build_copies is None:
        return [f"{named(key)}: only Bazel compiles it"]
    if key in (with_tests or {}) and key not in build_copies:
        return [f"{named(key)}: only Bazel compiles it, and Cargo uses it for tests alone"]
    return []


def feature_problems(key: tuple[str, str], bazel: set[str], cargo: set[str], allowed: set[str]) -> list[str]:
    """How the features Bazel gives a crate differ from Cargo's; `allowed` are those Bazel may add."""
    found = []
    if extra := bazel - cargo - allowed:
        found.append(f"{named(key)}: Bazel adds {', '.join(sorted(extra))}")
    if lacking := cargo - bazel:
        found.append(f"{named(key)}: Bazel lacks {', '.join(sorted(lacking))}")
    return found


def build_problems(libraries: Crates, scripts: Crates, host: Crates, every: Crates, with_tests: Crates) -> list[str]:
    """What makes what Bazel compiles for the build differ from Cargo's. `host` is what Cargo compiles for the build,
    `every` that and what it ships, `with_tests` that and what it compiles for tests."""
    if not host:
        return ["nothing was compared for the build"]
    found = []

    def compare(key: tuple[str, str], name: str, features: set[str], needed: set[str]) -> None:
        if key not in every:
            if key in with_tests:
                found.append(f"{name}: only Bazel compiles it, and Cargo uses it for tests alone")
            return
        if extra := features - every[key]:
            found.append(f"{name}: Bazel adds {', '.join(sorted(extra))}")
        if lacking := needed - features:
            found.append(f"{name}: Bazel lacks {', '.join(sorted(lacking))}")

    for key in sorted(host.keys() | libraries.keys()):
        name = f"{named(key)}, for the build"
        if key not in libraries:
            found.append(f"{name}: Bazel does not compile it")
        else:
            compare(key, name, libraries[key], host.get(key, set()))
    for key in sorted(scripts):
        compare(key, f"{named(key)}, its build script", scripts[key], every.get(key, set()))
    return found


def build_allowances(libraries: Crates, scripts: Crates, host: Crates, every: Crates) -> list[str]:
    """What Bazel compiles for the build beyond Cargo, once build_problems() has found nothing wrong."""
    features = []
    for key in sorted(libraries.keys() & every.keys()):
        if key not in host:
            features.append(f"{named(key)}: only Bazel compiles it for the build")
        elif extra := libraries[key] - host[key]:
            features.append(f"{named(key)}: Bazel adds {', '.join(sorted(extra))}")
    unused = [named(key) for key in sorted((libraries.keys() | scripts.keys()) - every.keys())]
    found = []
    if features:
        found += ["Allowed for the build, for Cargo's shipped copies:", *features]
    if unused:
        found += ["Allowed for the build, crates that nothing in Cargo's build uses:", *unused]
    return found


def output(*command: str) -> str:
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout


def host_triple() -> str:
    return re.search(r"(?m)^host: (.+)$", output("rustc", "--version", "--verbose")).group(1)


def cargo_tree(triple: str, edges: str, packages: list[str], *layout: str) -> str:
    selected = [argument for package in packages for argument in ("-p", package)]
    # --color=never: CI asks for colour, which the lines' reading does not expect.
    return output(
        "cargo", "tree", "--locked", "--color=never", "--target", triple, "-e", edges, *selected, *layout, "-f", "{p}|{f}"
    )


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("shipped", choices=sorted(SHIPPED))
    side = ap.parse_args().shipped
    shipped = SHIPPED[side]
    triple = WASM if side == "web" else host_triple()
    platform = [f"--platforms={shipped['platform']}"] if shipped["platform"] else []
    query = f'mnemonic("Rustc", deps({" + ".join(shipped["targets"])}))'
    aquery = json.loads(output("bazel", "aquery", *platform, "--output=jsonproto", query))
    bazel, split = compiled(aquery, triple)
    libraries, scripts, build_split = compiled_for_the_build(aquery)

    def tree(edges: str) -> Crates:
        return resolved(cargo_tree(triple, edges, shipped["packages"], "--prefix", "none"))

    cargo = tree("normal,no-proc-macro")
    every = tree("normal,build")
    with_tests = tree("normal,build,dev")
    indented = ["--charset", "utf8", "--no-dedupe"]
    host = resolved_for_the_build(cargo_tree(triple, "normal,build", shipped["packages"], *indented))
    build_copies = None if side == "web" else every
    found = split + problems(bazel, cargo, build_copies, with_tests)
    found += build_split + build_problems(libraries, scripts, host, every, with_tests)
    if found:
        print("\n".join(found))
        return 1
    passed = [] if build_copies is None else allowances(bazel, cargo, build_copies)
    passed += build_allowances(libraries, scripts, host, every)
    if passed:
        print("\n".join(passed))
    other = "other " if passed else ""
    print(f"{len(cargo)} crates that ship and {len(host)} for the build, no {other}difference")
    return 0


if __name__ == "__main__":
    sys.exit(main())
