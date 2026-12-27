#!/usr/bin/env python3
"""Decides what CI runs for a change (`.github/workflows/presubmit.yml`'s `changes` job).

    scripts/ci/ci_changes.py --event pull_request --base <sha> [--head HEAD]

Reads the files the change touches (git diff base..head) and the rules in scripts/ci/spec-map.json, prints what it
decided and, when GITHUB_OUTPUT is set, writes the job's outputs:

    rust       true when some Rust crate has tests to run: the changed crates and every crate that depends on them (a
               change to anything else Rust reads, such as web/, Cargo.lock or a workflow, runs every crate)
    rust_parts for local runs (the verify skill; CI's Bazel jobs choose by their cache): their tests in two parts, run at once, as JSON: [{"name": "editor", "args": "-p cityloom_editor"}, {"name":
               "others", "args": "-p a -p b"}]; "editor" is every editor crate (`editor_crates`); a part with no crate is
               left out
    wasm       true when some selected crate is built for wasm32; wasm_args, for local runs, their cargo arguments
    version    true unless every file is documentation or CI configuration (CI_CONFIGURATION): the version must be raised
    browser    true when some browser tier runs (the shared build of the wasm and the server)
    ui         true when the UI tier has a spec to run (tests/e2e/tiers.json): presubmit then runs the tier's smoke tests
    integration   the same for the integration tier (the server and a Postgres)
    e2e        true when the E2E tier runs (`just e2e-archive`: the unpacked archive and the delivery specs)
    e2e_specs  its Playwright arguments ("" runs every spec of the tier)
    deploy     push only: true when a file the site is built from (DEPLOY_INPUTS) changed since --base, which
               postsubmit.yml sets to the last deployed commit; also true when that base is not known or not behind HEAD.
               A Rust file whose only change is inside #[cfg(test)] items is not a change (outside_tests); one it
               cannot read is.

Only a pull request is narrowed. postsubmit.yml, which checks main, runs every spec and does not call this. Anything
doubtful runs every spec too: no files, a base that is not there, a file no rule names. A version bump alone
(the version in the editor's Cargo.toml and its line of Cargo.lock) is not a change to those files.

Standard library only.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from collections.abc import Iterator
from dataclasses import dataclass, field
from itertools import takewhile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EDITOR_TOML = "crates/cityloom_editor/Cargo.toml"  # where the product's version is
TIERS = ("ui", "integration", "e2e")  # the tiers of tests/e2e/tiers.json, and the CI job of each
CLAUDE_FILES = ".claude/**"
CI_SCRIPTS = "scripts/ci/**"
CARGO_TOML = "Cargo.toml"
CARGO_LOCK = "Cargo.lock"
# CI configuration and its tooling: they change nothing the pages show, so they need no version bump (they still run
# every test).
CI_CONFIGURATION = (".github/**", CI_SCRIPTS, "scripts/check-version.sh", "scripts/test_check_version.py", CLAUDE_FILES)
# What no Rust crate reads: a change to only these leaves the crates' tests as they were. Anything else outside crates/
# (web/, tests/e2e/fixtures, Cargo.lock, the justfile, the workflows) runs every crate: the tests include_str! the pages, read the
# fixtures and are built by those files. So does BAZEL_COMMANDS, which holds the commands of those checks.
RUST_NEUTRAL = ("tests/e2e/tests/**", "website/**", CI_SCRIPTS, CLAUDE_FILES)
BAZEL_COMMANDS = "scripts/ci/bazel.sh"
# `just test-wasm` leaves these out: they are not built for the browser.
NOT_WASM = ("cityloom_api", "cityloom_store", "cityloom_worker", "cityloom_streetmodel_builder", "cityloom_transitmodel_builder", "cityloom_cyclemodel_builder")
CRATES = ROOT / "crates"
MESSAGES = "**/i18n/*.ftl"  # the words; the tests of every editor crate read all of them from disk


def marks_an_editor_crate(manifest: str) -> bool:
    """Whether a `Cargo.toml` marks its crate as part of the editor, `editor = true` under `[package.metadata.cityloom]`,
    read as the editor's `guard_sources.rs` reads it: no tomllib, which Python has only from 3.11."""
    lines = [line.strip() for line in manifest.splitlines()]
    if "[package.metadata.cityloom]" not in lines:
        return False
    table = takewhile(lambda line: not line.startswith("["), lines[lines.index("[package.metadata.cityloom]") + 1 :])
    return any("".join(line.split()) == "editor=true" for line in table)


def editor_crate_folders(root: Path = ROOT) -> dict[str, str]:
    """Each editor crate's folder from `root`, by its name, however deep in crates/: a folder with no Cargo.toml of its
    own groups crates."""
    found, todo = {}, [root / "crates"]
    while todo:
        for entry in todo.pop().iterdir():
            manifest = entry / "Cargo.toml"
            if manifest.is_file():
                if marks_an_editor_crate(manifest.read_text(encoding="utf-8")):
                    found[entry.name] = entry.relative_to(root).as_posix()
            elif entry.is_dir():
                todo.append(entry)
    return dict(sorted(found.items()))


def editor_crates(root: Path = ROOT) -> list[str]:
    """The crates the editor is made of, sorted."""
    return list(editor_crate_folders(root))


EDITOR_CRATES = tuple(editor_crates())
EDITOR_FOLDERS = tuple(editor_crate_folders().values())
# What `just deploy` and postsubmit.yml's deploy jobs build the site from (scripts/deploy*.sh, scripts/build.sh, the tile
# cache's key): a push to main that changes one of these since the last deploy deploys; any other does not.
DEPLOY_INPUTS = (
    "crates/**",  # every crate is served: the server links cityloom_streetmodel_builder, and the wasm is built from the rest
    "web/**",
    "deploy/**",
    "cities/**",
    "regions/**",
    CARGO_TOML,
    CARGO_LOCK,
    # What Bazel builds with: the dependencies, the Rust release, the flags and the targets.
    "MODULE.bazel*",
    "**/BUILD.bazel",
    "bazel/**",
    "third_party/**",
    "version.bzl",
    ".bazelrc",
    ".bazelversion",
    ".github/actions/bazel/**",  # the Bazel setup of the deploy's build
    "package.json",
    "package-lock.json",
    "justfile",
    "scripts/build.sh",
    "scripts/deploy.sh",
    "scripts/deploy-build.sh",
    "scripts/deploy-tiles.sh",
    "scripts/deploy-upload.sh",
    "scripts/target-dir.sh",
    "scripts/retry.sh",
    "scripts/check-no-fake.sh",
    "scripts/precompress.mjs",
    ".github/workflows/postsubmit.yml",  # the deploy jobs' own steps
    "rust-toolchain.toml",  # the Rust release CI tests on
)
# Inside a folder of DEPLOY_INPUTS, and not served: the tests, the guards, the notes.
def carved_out(editors: tuple[str, ...]) -> tuple[str, ...]:
    """`CARVED_OUT`, with the editor made of the crates in the folders `editors`."""
    return (
        "**/tests.rs",
        "crates/*/tests/**",
        "crates/cycling/*/tests/**",
        "crates/streets/*/tests/**",
        "crates/transit/*/tests/**",
        # guard_sources.rs: what the guards read, test-only as they are
        *(f"{folder}/src/{name}" for name in ("*_guard.rs", "guard_sources.rs") for folder in editors),
        "**/*.md",
        "deploy/temporal/**",  # the Temporal server's image, deployed by hand (`just deploy-temporal`)
    )


CARVED_OUT = carved_out(EDITOR_FOLDERS)
# Everything else git tracks. A new kind of
# file is put on one side by the pull request that adds it.
NOT_SERVED = (
    "tests/**",
    "website/**",
    "docs/**",
    "LICENSE*",
    "*.md",
    CLAUDE_FILES,
    ".impeccable/**",
    ".kiln/**",  # Kiln's hooks, run on the maintainer's machine
    ".github/workflows/images.yml",
    ".github/actions/browser-tests/**",
    ".github/ISSUE_TEMPLATE/**",
    ".github/dependabot.yml",
    ".github/issue-flow.json",
    ".github/issue-labeler.yml",
    ".github/labels.yml",
    ".github/workflows/bazel.yml",
    ".github/workflows/presubmit.yml",
    ".github/workflows/docs.yml",
    ".github/workflows/sonar.yml",
    ".github/workflows/labels.yml",
    ".github/workflows/issue-labels.yml",
    CI_SCRIPTS,
    "scripts/e2e-archive.sh",
    "scripts/check-version.sh",
    "scripts/test_check_version.py",
    "scripts/pin-server.sh",
    "scripts/temporal-image-test.sh",
    "sonar-project.properties",
    "rustfmt.toml",
    ".prettierrc.json",
    ".prettierignore",
    ".gitignore",
    ".env.example",
    ".bazelignore",
    "scripts/bazel/**",
)


def glob(pattern: str, path: str) -> bool:
    """`**` crosses folders (`**/` may be empty), `*` and `?` stay inside one."""
    out, i = "", 0
    while i < len(pattern):
        if pattern.startswith("**/", i):
            out += "(?:.*/)?"
            i += 3
        elif pattern.startswith("**", i):
            out += ".*"
            i += 2
        elif pattern[i] == "*":
            out += "[^/]*"
            i += 1
        elif pattern[i] == "?":
            out += "[^/]"
            i += 1
        else:
            out += re.escape(pattern[i])
            i += 1
    return re.fullmatch(out, path) is not None


def rule_for(rules: dict, path: str) -> dict | None:
    return next((r for r in rules["rules"] if any(glob(p, path) for p in r["paths"])), None)


def matched(rules: dict, path: str) -> bool:
    return rule_for(rules, path) is not None


def is_docs(rules: dict, path: str) -> bool:
    rule = rule_for(rules, path)
    return rule is not None and bool(rule.get("docs"))


def crate_dirs(root: Path = ROOT) -> dict[str, Path]:
    """Each crate's folder by its name: a folder of crates/ with a Cargo.toml, or one of a group folder (crates/cycling/, crates/streets/, crates/transit/),
    which is a folder of crates/ without one."""
    found = {}
    for entry in (root / "crates").iterdir():
        inside = [entry] if (entry / CARGO_TOML).is_file() else [d for d in entry.glob("*") if (d / CARGO_TOML).is_file()]
        found.update({d.name: d for d in inside})
    return found


def crate_dependents() -> dict[str, set[str]]:
    """For each crate of crates/, the crates that depend on it by path (`x = { path = "../x" }`), from their Cargo.toml."""
    dirs = crate_dirs()
    names = {d.resolve(): name for name, d in dirs.items()}
    dependents: dict[str, set[str]] = {name: set() for name in dirs}
    for name, folder in dirs.items():
        toml = (folder / CARGO_TOML).read_text(encoding="utf-8")
        for path in re.findall(r'path\s*=\s*"(\.\./[\w./-]+)"', toml):
            dep = names.get((folder / path).resolve())
            if dep:
                dependents[dep].add(name)
    return dependents


def crate_spec(crate: str, root: Path = ROOT) -> str:
    """What `cargo -p` calls a crate of crates/: its name, or `name@version` when Cargo.lock has another package of that
    name (the design system has a `cityloom_ui` too), which cargo refuses to choose between."""
    try:
        packages = re.findall(rf'(?m)^name = "{re.escape(crate)}"$', (root / CARGO_LOCK).read_text(encoding="utf-8"))
        folder = crate_dirs(root).get(crate, root / "crates" / crate)
        manifest = (folder / CARGO_TOML).read_text(encoding="utf-8")
    except OSError:
        return crate
    version = re.search(r'(?m)^version = "([^"]+)"', manifest)
    return f"{crate}@{version.group(1)}" if len(packages) > 1 and version else crate


def rust_crates(
    rules: dict, files: list[str], dependents: dict[str, set[str]], editors: tuple[str, ...] = EDITOR_CRATES
) -> list[str] | None:
    """The crates whose tests a change needs, sorted: the crates it touches and every crate depending on them, directly or
    not. A message file of an editor crate also runs every other one. None is every crate (a file that no crate owns and
    that the crates may read). Empty is none."""
    touched: set[str] = set()
    for f in files:
        if f != BAZEL_COMMANDS and (is_docs(rules, f) or any(glob(p, f) for p in RUST_NEUTRAL)):
            continue
        # crates/<crate>/... or crates/<group>/<crate>/...
        folders = f.split("/")[1:-1] if f.startswith("crates/") else []
        owner = next((part for part in folders[:2] if part in dependents), None)
        if owner not in dependents:
            return None
        touched.add(owner)
        if owner in editors and glob(MESSAGES, f):
            touched.update(editors)
    return with_dependents(touched, dependents)


def with_dependents(crates: set[str], dependents: dict[str, set[str]]) -> list[str]:
    """These crates and every crate that depends on one of them, directly or not, sorted."""
    closure, todo = set(crates), list(crates)
    while todo:
        for user in dependents[todo.pop()]:
            if user not in closure:
                closure.add(user)
                todo.append(user)
    return sorted(closure)


@dataclass
class Selection:
    docs_only: bool = False
    version: bool = True
    all: bool = False
    crates: list[str] | None = None  # None: every crate
    specs: list[str] = field(default_factory=list)
    tiers: dict = field(default_factory=dict)  # tests/e2e/tiers.json
    editors: tuple[str, ...] = EDITOR_CRATES

    @property
    def rust(self) -> bool:
        return not self.docs_only and (self.crates is None or bool(self.crates))

    @property
    def rust_parts(self) -> list[dict[str, str]]:
        """The editor's tests, which take as long as every other crate's, and the others', each with its cargo arguments."""
        if not self.rust:
            return []

        def named(crates: list[str]) -> str:
            return " ".join(f"-p {crate_spec(c)}" for c in crates)

        if self.crates is None:
            editor = named(list(self.editors))
            others = " ".join(["--workspace", *(f"--exclude {c}" for c in self.editors)])
        else:
            editor = named([c for c in self.crates if c in self.editors])
            others = named([c for c in self.crates if c not in self.editors])
        return [{"name": name, "args": args} for name, args in (("editor", editor), ("others", others)) if args]

    @property
    def wasm_crates(self) -> list[str] | None:
        """The selected crates `just test-wasm` builds; None when it builds the whole workspace."""
        return None if self.crates is None else [c for c in self.crates if c not in NOT_WASM]

    @property
    def wasm(self) -> bool:
        return not self.docs_only and (self.crates is None or bool(self.wasm_crates))

    @property
    def wasm_args(self) -> str:
        return "" if self.crates is None else " ".join(f"-p {crate_spec(c)}" for c in self.wasm_crates or [])

    def runs(self, tier: str) -> bool:
        """Whether the tier has a spec to run (every one on main and for a change nobody can narrow)."""
        return not self.docs_only and (self.all or bool(set(self.tiers[tier]) & set(self.specs)))

    @property
    def ui(self) -> bool:
        return self.runs("ui")

    @property
    def integration(self) -> bool:
        return self.runs("integration")

    @property
    def e2e(self) -> bool:
        return self.runs("e2e")

    @property
    def browser(self) -> bool:
        return any(self.runs(t) for t in TIERS)

    def spec_args(self, tier: str) -> str:
        """The Playwright arguments for one tier: "" runs all of it, else the changed specs it owns."""
        if self.all:
            return ""
        chosen = set(self.tiers[tier]) & set(self.specs)
        if tier == "e2e" and "archive" in chosen:
            chosen |= set(self.tiers["archive_also"])  # the archive spec's change is judged by what the pages do over it
        return " ".join(f"tests/{s}.spec.ts" for s in sorted(chosen))


def specs_for(rules: dict, every_spec: list[str], f: str) -> set[str] | None:
    """The specs one changed file asks for; None when it asks for every spec."""
    specs = rule_for(rules, f)["specs"]
    if specs == "all":
        return None
    if specs == "self":
        name = Path(f).name[: -len(".spec.ts")]
        return {name} if name in every_spec else set()
    chosen: set[str] = set()
    if specs != "none":
        for s in specs:
            chosen.update(rules["groups"][s[1:]] if s.startswith("@") else [s])
    return chosen


def asked_specs(rules: dict, every_spec: list[str], f: str) -> set[str] | None:
    """What select() takes one changed file to ask for: None is every spec, as for a file no rule names; a
    documentation file asks for none."""
    if rule_for(rules, f) is None:
        return None
    return set() if is_docs(rules, f) else specs_for(rules, every_spec, f)


def select(
    rules: dict,
    every_spec: list[str],
    files: list[str],
    tiers: dict,
    empty_means_none: bool = False,
    dependents: dict[str, set[str]] | None = None,
) -> Selection:
    if not files:
        return Selection(all=not empty_means_none, tiers=tiers)
    docs = sum(is_docs(rules, f) for f in files)
    no_version = sum(is_docs(rules, f) or any(glob(p, f) for p in CI_CONFIGURATION) for f in files)
    asked = [asked_specs(rules, every_spec, f) for f in files]
    everything = None in asked
    chosen: set[str] = set().union(*(specs for specs in asked if specs is not None))
    return Selection(
        docs_only=docs == len(files),
        version=no_version < len(files),
        all=everything,
        crates=rust_crates(rules, files, dependents if dependents is not None else crate_dependents()),
        specs=sorted(every_spec if everything else chosen),
        tiers=tiers,
    )


def normalize_toml(text: str) -> str:
    return re.sub(r'(?m)^version = ".*"$', 'version = "-"', text, count=1)


def normalize_lock(text: str) -> str:
    return re.sub(r'(name = "cityloom_editor"\nversion = ")[^"]*', r"\1-", text)


REVISION = re.compile(r"[0-9a-fA-F]{7,64}|HEAD")


def git(*args: str, repo: Path | None = None) -> str:
    return subprocess.run(["git", *args], cwd=repo or ROOT, check=True, capture_output=True, text=True).stdout


def changed_files(base: str, head: str, repo: Path | None = None) -> list[str] | None:
    """The files that differ in `repo` (this one by default), a bare version bump left out; None when the base is not
    known."""
    if not base or set(base) == {"0"}:
        return None
    if not (REVISION.fullmatch(base) and REVISION.fullmatch(head)):
        return None  # only a commit id or HEAD goes to git
    try:
        diff = git("diff", "--name-only", "--no-renames", base, head, "--", repo=repo)
        files = [f for f in diff.splitlines() if f]
        for name, norm in ((EDITOR_TOML, normalize_toml), (CARGO_LOCK, normalize_lock)):
            if name in files and norm(git("show", f"{base}:{name}", repo=repo)) == norm(
                git("show", f"{head}:{name}", repo=repo)
            ):
                files.remove(name)
        return files
    except subprocess.CalledProcessError:
        return None


def served(path: str) -> bool:
    """Whether the deployed site is built from this file."""
    return any(glob(p, path) for p in DEPLOY_INPUTS) and not any(glob(p, path) for p in CARVED_OUT)


# Rust's tokens, as far as telling code from #[cfg(test)] items needs: whitespace and comments are not tokens, a string
# or char is one token whatever it holds, and an operator of several characters is one token (so `- >` is not `->`).
OPERATORS = sorted(
    "<<= >>= ... ..= :: -> => == != <= >= && || += -= *= /= %= ^= &= |= << >> ..".split(), key=len, reverse=True
)
RAW_STRING_START = re.compile(r"[bc]?r(#*)\"")
STRING = re.compile(r"[bc]?\"(?:[^\"\\]|\\.)*\"", re.DOTALL)
CHAR = re.compile(r"b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]{1,6}\}|.)|[^'\\\n])'")
LIFETIME = re.compile(r"'(?:r#)?[^\W\d]\w*")
WORD = re.compile(r"(?:r#)?\w+")  # identifiers, keywords and numbers (a number's parts may split; both sides alike)
MARK = ["#", "[", "cfg", "(", "test", ")", "]"]  # exactly #[cfg(test)]: the code that only `cargo test` builds
PAIRS = {")": "(", "]": "[", "}": "{"}
ANGLES = {"<": 1, ">": -1, ">>": -2}  # how each changes the depth of generics


def comment_end(text: str, i: int) -> int | None:
    """Where the comment that starts at i ends; None when a block comment (which may hold others) does not."""
    if text.startswith("//", i):
        end = text.find("\n", i)
        return len(text) if end < 0 else end + 1
    depth, i = 1, i + 2
    while depth:
        if i >= len(text):
            return None
        if text.startswith("/*", i):
            depth, i = depth + 1, i + 2
        elif text.startswith("*/", i):
            depth, i = depth - 1, i + 2
        else:
            i += 1
    return i


def token_end(text: str, i: int) -> int | None:
    """Where the token that starts at i ends; None when it is a string that does not."""
    c = text[i]
    if m := RAW_STRING_START.match(text, i):
        closer = '"' + m.group(1)
        end = text.find(closer, m.end())
        return None if end < 0 else end + len(closer)
    if c == '"' or (c in "bc" and text.startswith('"', i + 1)):
        m = STRING.match(text, i)
        return None if m is None else m.end()
    if m := CHAR.match(text, i) or LIFETIME.match(text, i) or WORD.match(text, i):
        return m.end()
    return i + len(next((o for o in OPERATORS if text.startswith(o, i)), c))


def rust_tokens(text: str) -> list[str] | None:
    """The tokens of a Rust file; None when a string, char or comment does not end."""
    tokens: list[str] = []
    i = 0
    while i < len(text):
        if text[i].isspace():
            i += 1
            continue
        comment = text.startswith(("//", "/*"), i)
        end = comment_end(text, i) if comment else token_end(text, i)
        if end is None:
            return None
        if not comment:
            tokens.append(text[i:end])
        i = end
    return tokens


def outside_brackets(tokens: list[str], i: int) -> Iterator[tuple[int, str | None]]:
    """From i, each token outside brackets and each closer that leads back outside them, with its place. A closer that
    closes nothing, or another kind of bracket, comes as None and ends them."""
    stack: list[str] = []
    for k in range(i, len(tokens)):
        t = tokens[k]
        if t in "([{":
            stack.append(t)
            continue
        if t in PAIRS and (not stack or stack.pop() != PAIRS[t]):
            yield k, None
            return
        if not stack:
            yield k, t


def item_end(tokens: list[str], i: int) -> int | None:
    """Where the item that starts at i ends (after any further outer attributes): after its first `;` outside brackets, or
    after the `}` closing its first block (and a `;` right after it). None when it reaches a `,` (outside `<…>`, which
    holds a signature's generics), a `=>`, its parent's closer or the end first: a field, an argument or an arm, which
    this does not take apart."""
    angles = 0  # `<` minus `>` outside brackets; a `<` that is less-than only keeps a `,` from ending the item
    bounds = False  # past a `where`, whose bounds a `,` separates (no field, argument or arm holds the keyword)
    for k, t in outside_brackets(tokens, i):
        if t == "}":
            return k + 2 if tokens[k + 1 : k + 2] == [";"] else k + 1
        if t == ";":
            return k + 1
        if t is None or t == "=>" or (t == "," and angles <= 0 and not bounds):
            return None
        bounds = bounds or t == "where"
        angles += ANGLES.get(t, 0)
    return None


def balanced(tokens: list[str]) -> bool:
    stack: list[str] = []
    for t in tokens:
        if t in "([{":
            stack.append(t)
        elif t in PAIRS and (not stack or stack.pop() != PAIRS[t]):
            return False
    return not stack


def drop_outer_attributes(out: list[str]) -> None:
    """Remove the outer attributes (`#[…]`, not `#![…]`) that end the tokens kept so far."""
    while out and out[-1] == "]":
        depth, k = 0, len(out) - 1
        while k >= 0:
            depth += {"]": 1, "[": -1}.get(out[k], 0)
            if depth == 0:
                break
            k -= 1
        if k < 1 or out[k - 1] != "#":
            return  # an index or array, or an inner attribute's `!`: not an outer attribute
        del out[k - 1 :]


def outside_tests(text: str) -> list[str] | None:
    """The tokens of a Rust file with every #[cfg(test)] item left out: what the deployed site is built from. None when
    the file cannot be read with confidence (it then counts as changed)."""
    tokens = rust_tokens(text)
    if tokens is None or not balanced(tokens):
        return None
    out: list[str] = []
    i = 0
    while i < len(tokens):
        if tokens[i : i + len(MARK)] == MARK:
            end = item_end(tokens, i + len(MARK))
            if end is None:
                return None
            drop_outer_attributes(out)  # the attributes above the mark are the item's too
            i = end
        else:
            out.append(tokens[i])
            i += 1
    return out


def changed_outside_tests(path: str, base: str, head: str) -> bool:
    """Whether a Rust file differs between base and head outside its #[cfg(test)] items. A file missing on a side, one
    that cannot be read, and any git error count as changed."""
    if not (REVISION.fullmatch(base) and REVISION.fullmatch(head)):
        return True
    try:
        old, new = (outside_tests(git("show", f"{rev}:{path}")) for rev in (base, head))
    except (subprocess.CalledProcessError, UnicodeDecodeError):
        return True
    return old is None or new is None or old != new


def deploys(files: list[str] | None, base: str = "", head: str = "HEAD") -> bool:
    """Whether a push with these changed files deploys; None (the change is not known) deploys. With the base, a served
    Rust file whose only change is inside #[cfg(test)] items does not count: no code the site is built from changed."""
    if files is None:
        return True

    def counts(f: str) -> bool:
        if not served(f):
            return False
        return not (base and f.endswith(".rs")) or changed_outside_tests(f, base, head)

    return any(counts(f) for f in files)


def behind(base: str, head: str) -> bool:
    """Whether base is an ancestor of head (or head itself), so that the diff between them is what head adds."""
    if not (REVISION.fullmatch(base) and REVISION.fullmatch(head)):
        return False
    try:
        git("merge-base", "--is-ancestor", base, head)
        return True
    except subprocess.CalledProcessError:
        return False


def describe(rule: dict | None) -> str:
    if rule is None:
        return "no rule: all"
    return "docs" if rule.get("docs") else str(rule["specs"])


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--event", default="pull_request")
    ap.add_argument("--base", default="")
    ap.add_argument("--head", default="HEAD")
    ap.add_argument("files", nargs="*", help="the files, instead of git diff (for trying)")
    a = ap.parse_args()

    rules = json.loads((ROOT / "scripts" / "ci" / "spec-map.json").read_text(encoding="utf-8"))
    tiers = json.loads((ROOT / "tests" / "e2e" / "tiers.json").read_text(encoding="utf-8"))
    every = sorted(p.name[: -len(".spec.ts")] for p in (ROOT / "tests" / "e2e" / "tests").glob("*.spec.ts"))
    if a.files:
        files = a.files
    elif a.event == "push" and not behind(a.base, a.head):
        files = None  # the last deploy is not behind this push (or not known): everything is new
    else:
        files = changed_files(a.base, a.head)
    if files is None:
        print("The change is not known: everything runs.")
        s = Selection(all=True, tiers=tiers)
    else:
        # A change of a version number alone leaves nothing to test but the unit tests.
        s = select(rules, every, files, tiers, empty_means_none=True)
        for f in files:
            print(f"  {f}: {describe(rule_for(rules, f))}")
    if a.event != "pull_request" and not s.docs_only:
        s = Selection(all=True, version=s.version, tiers=tiers)
    out = {
        "rust": str(s.rust).lower(),
        "rust_parts": json.dumps(s.rust_parts),
        "wasm": str(s.wasm).lower(),
        "wasm_args": s.wasm_args,
        "version": str(s.version).lower(),
        "browser": str(s.browser).lower(),
        "ui": str(s.ui).lower(),
        "integration": str(s.integration).lower(),
        "e2e": str(s.e2e).lower(),
        "e2e_specs": s.spec_args("e2e"),
    }
    if a.event == "push":
        out["deploy"] = str(deploys(files, "" if a.files else a.base, a.head)).lower()
    print(json.dumps(out))
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as fh:
            fh.writelines(f"{k}={v}\n" for k, v in out.items())
    return 0


if __name__ == "__main__":
    sys.exit(main())
