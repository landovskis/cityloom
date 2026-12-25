#!/usr/bin/env python3
"""Checks that Bazel runs the Rust tests that Cargo runs.

    scripts/bazel/test_parity.py

Each side builds its test programs and asks them for their tests with `--list`. A new test, test file or `main.rs` with
tests that Bazel is not told of would otherwise go unrun there without a word. Exit 1 on a difference.

A target's tests are keyed `<package>:unit` (src/lib.rs), `<package>:unit_main` (src/main.rs) or
`<package>:<name>` (a test or an example), which is how Bazel's targets are named. Cargo's doctests are
`<package>:doctests`: Bazel has no such target, so a doctest is a difference. Bazel's key is the target's folder
under crates/ (without a group folder such as streets/) and its name, so a crate's folder must be named as its package.

On Bazel's side only what `bazel test //crates/...` runs counts: a `manual` target is left out, so it shows as not run,
and a target with `args` is refused, since they can leave tests out. .bazelrc must not filter tests either, which
scripts/include/tests/test_bazel.py holds.

Cargo's side is one command, `cargo test --message-format=json-render-diagnostics -- --list`. Its JSON lines say which
package and target each test program belongs to; the `Running` line above each list names the program. Cargo writes
`Running` to stderr and the programs write their lists to stdout, one program after the other, so both go into one pipe,
which keeps them in order. Each list ends with its count, which is checked, so a lost or misplaced line stops the check.
The doctests have no program of their own, which is why Cargo is asked to list them all rather than each program run.

Tests that use the database need no DATABASE_URL to be listed. Standard library only;
scripts/include/tests/test_bazel.py tests it.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# Each key's tests, by name. An ignored one has IGNORED behind its name.
Tests = dict[str, set[str]]

IGNORED = " (ignored)"
# The server's tests need its fake sign-in provider. --color=never: CI asks for colour, which the patterns do not read.
CARGO = [
    "cargo",
    "test",
    "--locked",
    "--color=never",
    "--workspace",
    "--features",
    "cityloom_server/test-provider",
    "--message-format=json-render-diagnostics",
    "--",
    "--list",
]
RUST_TESTS = 'kind("rust_test rule", //crates/...)'
# A wildcard leaves `manual` targets out, but naming them, as this script does to build them, does not.
BAZEL_TESTS = f'{RUST_TESTS} except attr("tags", "[\\[ ]manual[,\\]]", //crates/...)'

RUNNING = re.compile(r"\s*Running [^(]+ \((.+)\)")
DOCTESTS = re.compile(r"\s*Doc-tests (\S+)")
TEST = re.compile(r"(.+): (?:test|benchmark)")
COUNT = re.compile(r"(\d+) tests?, (\d+) benchmarks?")


def listed(key: str, lines: list[str]) -> set[str]:
    """The tests in what one test program prints for `--list`."""
    names = [m[1] for line in lines if (m := TEST.fullmatch(line))]
    counts = [int(m[1]) + int(m[2]) for line in lines if (m := COUNT.fullmatch(line))]
    if counts != [len(names)]:
        raise ValueError(f"{key}: {len(names)} tests read, but the list counts {counts}")
    return set(names)


def key_of(artifact: dict) -> str:
    """The key of a test program, from Cargo's `compiler-artifact` message."""
    # A package id ends `#<version>` in a folder named after the package, else `#<name>@<version>`.
    path, fragment = artifact["package_id"].split("#")
    package = fragment.split("@")[0] if "@" in fragment else path.rsplit("/", 1)[1]
    kind = artifact["target"]["kind"]
    if "bin" in kind:
        target = "unit_main"
    elif "test" in kind or "example" in kind or "bench" in kind:
        target = artifact["target"]["name"]
    else:  # a library, whatever its crate types
        target = "unit"
    return f"{package}:{target}"


def add_program(programs: dict[str, str], message: dict) -> None:
    """Adds the test program of one of Cargo's messages, if it reports one, to `programs` (file name to key)."""
    if message["reason"] != "compiler-artifact" or not message["profile"]["test"] or not message["executable"]:
        return
    key = key_of(message)
    if key in programs.values():
        raise ValueError(f"{key}: two test programs have this key, so one could hide the other's tests")
    programs[Path(message["executable"]).name] = key


def heading(line: str, programs: dict[str, str]) -> str | None:
    """The key whose list starts after this line; None when the line starts no list."""
    if running := RUNNING.fullmatch(line):
        program = Path(running[1]).name
        if program not in programs:
            raise ValueError(f"Cargo ran a test program that it did not report: {program}")
        return programs[program]
    if doctests := DOCTESTS.fullmatch(line):
        return f"{doctests[1]}:doctests"
    return None


def cargo_tests(listing: str) -> Tests:
    """The tests in the output of CARGO, stdout and stderr together."""
    # Each key must get one list and only one: a second would replace the first, a missing one would not be compared.
    programs: dict[str, str] = {}  # a test program's file name, which has a hash, to its key
    sections: dict[str, list[str]] = {}
    lines: list[str] | None = None  # of the section being read

    for line in listing.splitlines():
        if line.startswith("{"):
            add_program(programs, json.loads(line))
        elif (key := heading(line, programs)) is not None:
            if key in sections:
                raise ValueError(f"{key}: Cargo lists this key twice, so one list could hide the other")
            lines = sections[key] = []
        elif lines is not None:
            lines.append(line)
    if unlisted := sorted(set(programs.values()) - sections.keys()):
        raise ValueError(f"{', '.join(unlisted)}: Cargo reported a test program and listed no tests for it")
    return {key: listed(key, found) for key, found in sections.items()}


def marked(tests: Tests, ignored: Tests) -> Tests:
    """`tests` with IGNORED behind the names that `ignored` holds."""
    return {
        key: {name + IGNORED if name in ignored.get(key, ()) else name for name in names}
        for key, names in tests.items()
    }


def differences(cargo: Tests, bazel: Tests) -> list[str]:
    """What makes the tests Bazel runs differ from Cargo's; none when they agree."""
    if not any(cargo.values()) and not any(bazel.values()):
        return ["no tests were listed"]
    found = []
    for key in sorted(cargo.keys() | bazel.keys()):
        ours = {name.removesuffix(IGNORED): name for name in cargo.get(key, ())}
        theirs = {name.removesuffix(IGNORED): name for name in bazel.get(key, ())}
        if ours and not theirs:
            found.append(f"{key}: Bazel does not run this target (tests: {len(ours)})")
        elif theirs and not ours:
            found.append(f"{key}: only Bazel runs this target (tests: {len(theirs)})")
        else:
            found += name_differences(key, ours, theirs)
    return found


def name_differences(key: str, ours: dict[str, str], theirs: dict[str, str]) -> list[str]:
    """How one target's tests differ: `ours` (Cargo's) and `theirs` map each test's name to how it is listed."""
    found = []
    for name in sorted(ours.keys() | theirs.keys()):
        if name not in theirs:
            found.append(f"{key}: Bazel does not run {ours[name]}")
        elif name not in ours:
            found.append(f"{key}: only Bazel runs {theirs[name]}")
        elif ours[name] != theirs[name]:
            side = "Cargo" if ours[name] != name else "Bazel"
            found.append(f"{key}: only {side} ignores {name}")
    return found


def output(*command: str) -> str:
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout


def cargo_listing(*flags: str) -> str:
    done = subprocess.run([*CARGO, *flags], cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    if done.returncode:
        print("\n".join(line for line in done.stdout.splitlines() if not line.startswith("{")), file=sys.stderr)
        sys.exit(done.returncode)
    return done.stdout


def bazel_key(label: str) -> str:
    """The key of a test target of crates/: //crates/<folder>:<name>, or //crates/<group>/<folder>:<name>, is
    `<folder>:<name>`, and a crate's folder is named as its package, which is Cargo's side of the key."""
    return label.split("//crates/", 1)[1].rsplit("/", 1)[-1]


def bazel_tests() -> tuple[Tests, Tests]:
    """Every test of the programs that `bazel test //crates/...` runs, and the ignored ones."""
    if with_args := output("bazel", "query", f'attr("args", "\\[.+\\]", {RUST_TESTS})').split():
        sys.exit(f"{', '.join(with_args)} has `args`, with which its tests cannot be compared: they can leave tests out")
    # cquery, not query: it also says where each program is put.
    found = output(
        "bazel",
        "cquery",
        BAZEL_TESTS,
        "--output=starlark",
        "--starlark:expr='%s %s' % (target.label, providers(target)['FilesToRunProvider'].executable.path)",
    )
    programs: dict[str, str] = {}
    for line in found.splitlines():
        label, program = line.split(" ", 1)
        programs[label] = program
    subprocess.run(["bazel", "build", *programs], cwd=ROOT, check=True)
    tests: Tests = {}
    ignored: Tests = {}
    for label, program in programs.items():
        key = bazel_key(label)
        path = str(ROOT / program)
        tests[key] = listed(key, output(path, "--list").splitlines())
        ignored[key] = listed(key, output(path, "--list", "--ignored").splitlines())
    return tests, ignored


def total(side: str, tests: Tests) -> str:
    names = [name for key in tests for name in tests[key]]
    return f"{side}: {len(names)} tests, {sum(name.endswith(IGNORED) for name in names)} of them ignored"


def main() -> int:
    argparse.ArgumentParser(description=__doc__.splitlines()[0]).parse_args()
    cargo = marked(cargo_tests(cargo_listing()), cargo_tests(cargo_listing("--ignored")))
    bazel = marked(*bazel_tests())
    found = differences(cargo, bazel)
    if found:
        print("\n".join(found))
        return 1
    print(total("Cargo", cargo))
    print(total("Bazel", bazel))
    print("no difference")
    return 0


if __name__ == "__main__":
    sys.exit(main())
