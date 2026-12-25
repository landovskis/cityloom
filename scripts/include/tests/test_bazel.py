"""The Bazel build that sits beside Cargo (MODULE.bazel): `just test-scripts`.

What has to be written down twice is held to agree here.
"""

from __future__ import annotations

import ast
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts" / "bazel"))

import feature_parity as parity  # noqa: E402
import test_parity  # noqa: E402

def bzl(path: str) -> dict:
    """What a .bzl file defines. Its Starlark is also Python, once the names Bazel provides are stubbed."""

    def fail(message: str) -> None:
        raise ValueError(message)

    class Attr:
        def __getattr__(self, name: str):
            return lambda **kwargs: None

    names: dict = {"fail": fail, "repository_rule": lambda **kwargs: None, "attr": Attr()}
    exec((ROOT / path).read_text(encoding="utf-8"), names)
    return names


def module_calls(name: str) -> list[dict]:
    """The keyword arguments of each call of `name` in MODULE.bazel, those that are plain values."""
    found = []
    for node in ast.walk(ast.parse((ROOT / "MODULE.bazel").read_text(encoding="utf-8"))):
        if isinstance(node, ast.Call) and ast.unparse(node.func) == name:
            found.append({k.arg: ast.literal_eval(k.value) for k in node.keywords if k.arg})
    return found


CARGO = {("serde", "1.0.229"): {"std"}}
SERDE_TARGET = {"id": 1, "label": "@@rules_rust++crate+crates_web__serde-1.0.229//:serde"}
MODEL_TARGET = {"id": 2, "label": "//crates/streets/cityloom_streetsmodel:web"}
EXECUTOR_TARGET = {"id": 3, "label": "@@rules_rust++crate+crates_web__futures-executor-0.3.34//:futures_executor"}


class Hubs(unittest.TestCase):
    def test_the_workspaces_hub_watches_every_members_manifest(self) -> None:
        module = (ROOT / "MODULE.bazel").read_text(encoding="utf-8")
        self.assertEqual(
            sorted(re.findall(r'^        "//:(crates/.*/Cargo.toml)",$', module, re.M)),
            sorted(path.relative_to(ROOT).as_posix() for path in ROOT.glob("crates/**/Cargo.toml")),
            "a manifest missing from `manifests` of the hub `crates` can change without Bazel noticing",
        )

    def test_a_shipped_hub_reads_the_manifests_of_its_workspaces_members(self) -> None:
        workspaces = {w["name"]: w["members"] for w in module_calls("shipped_workspace")}
        hubs = {}
        for hub in module_calls("crate.from_cargo"):
            if workspace := re.fullmatch(r"@(\w+)//:Cargo.lock", hub["cargo_lockfile"]):
                hubs[workspace[1]] = hub["manifests"]
        self.assertEqual(sorted(hubs), sorted(workspaces), "every shipped workspace feeds one hub")
        self.assertTrue(hubs)
        for workspace, manifests in hubs.items():
            with self.subTest(workspace=workspace):
                expected = [f"@{workspace}//:crates/{member}/Cargo.toml" for member in workspaces[workspace]]
                self.assertEqual(sorted(manifests), sorted([f"@{workspace}//:Cargo.toml", *expected]))


class ShippedManifests(unittest.TestCase):
    def cut(self, manifest: str) -> str:
        return bzl("bazel/shipped.bzl")["_member_manifest"](manifest, False)

    def test_dev_dependencies_and_test_targets_are_left_out(self) -> None:
        manifest = "[dependencies]\nserde = \"1\"\n[dev-dependencies]\ntempfile = \"3\"\n[[test]]\nname = \"a\""
        self.assertEqual(self.cut(manifest), "[dependencies]\nserde = \"1\"")

    def test_a_comment_may_name_dev_dependencies(self) -> None:
        manifest = "# no dev-dependencies\n[dependencies] # nor dev-dependencies here"
        self.assertEqual(self.cut(manifest), manifest)

    def test_dev_dependencies_written_so_that_they_would_stay_fail(self) -> None:
        for manifest in [
            'dev-dependencies.tempfile = "3"',
            '[ dev-dependencies ]\ntempfile = "3"',
            'dev-dependencies = { tempfile = "3" }',
        ]:
            with self.subTest(manifest=manifest), self.assertRaisesRegex(ValueError, "dev-dependencies"):
                self.cut(manifest)

    def test_an_indented_table_header_fails(self) -> None:
        for manifest in ['  [dev-dependencies]\ntempfile = "3"', '[[test]]\nname = "a"\n\t[dependencies]']:
            with self.subTest(manifest=manifest), self.assertRaisesRegex(ValueError, "indented"):
                self.cut(manifest)


class DesignSystemStyles(unittest.TestCase):
    """The patch of bazel/design_system.bzl, run on a small repository in place of the design system's."""

    def patch(self, sources: dict[str, str]) -> tuple[subprocess.CompletedProcess, Path]:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        remote, crate = Path(temporary.name, "remote"), Path(temporary.name, "crate")
        (remote / "styles").mkdir(parents=True)
        (remote / "styles" / "base.css").write_text("a {}\n")
        for name, text in sources.items():
            (crate / name).parent.mkdir(parents=True, exist_ok=True)
            (crate / name).write_text(text)

        # Without the caller's git configuration, which may sign commits or run hooks.
        environment = {**os.environ, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_SYSTEM": os.devnull}

        def git(*arguments: str) -> str:
            identity = ["-c", "user.name=test", "-c", "user.email=test@example.invalid"]
            command = ["git", "-C", str(remote), *identity, *arguments]
            return subprocess.run(command, env=environment, check=True, capture_output=True, text=True).stdout.strip()

        git("init", "--quiet")
        git("add", "styles")
        git("commit", "--quiet", "-m", "styles")
        script = bzl("bazel/design_system.bzl")["_SCRIPT"].format(remote=remote, commit=git("rev-parse", "HEAD"))
        ran = subprocess.run(["sh", "-s"], input=script, cwd=crate, env=environment, capture_output=True, text=True)
        return ran, crate

    def test_the_includes_are_pointed_at_the_fetched_styles(self) -> None:
        ran, crate = self.patch({"src/lib.rs": 'include_str!("../../../styles/base.css");\n'})
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertEqual((crate / "src/lib.rs").read_text(), 'include_str!("../styles/base.css");\n')
        self.assertEqual((crate / "styles/base.css").read_text(), "a {}\n")

    def test_an_include_the_rewrite_leaves_behind_fails(self) -> None:
        for source in [
            {"src/lib.rs": "mod theme;\n", "src/theme/mod.rs": 'include_str!("../../../../styles/base.css");\n'},
            {"src/lib.rs": 'include_str!(concat!("../../", "../../styles/base.css"));\n'},
        ]:
            with self.subTest(source=source):
                ran, _ = self.patch(source)
                self.assertNotEqual(ran.returncode, 0)
                self.assertIn("still includes ../../styles/", ran.stderr)


def rustc(
    target_id: int, crate: str, version: str, *features: str, triple: str = "wasm32-unknown-unknown", out: str = "wasm"
) -> dict:
    """One compile as `bazel aquery --output=jsonproto` prints it."""
    return {
        "targetId": target_id,
        "mnemonic": "Rustc",
        "arguments": [
            "process_wrapper",
            f"--target={triple}",
            f"--out-dir=bazel-out/{out}/bin/external/{crate.replace('_', '-')}-{version}",
            "--check-cfg=cfg(feature, values(any()))",
            *(f'--cfg=feature="{feature}"' for feature in features),
        ],
        "environmentVariables": [
            {"key": "EMPTY"},  # aquery leaves out an empty value
            {"key": "CARGO_CRATE_NAME", "value": crate},
            {"key": "CARGO_PKG_NAME", "value": "web"},  # the target's name, which is no use
            {"key": "CARGO_PKG_VERSION", "value": version},
        ],
    }


class ImporterFeatures(unittest.TestCase):
    def test_the_command_lines_features_are_what_cargos_default_turns_on(self) -> None:
        build = ast.parse((ROOT / "crates/streets/cityloom_streetmodel_builder/BUILD.bazel").read_text(encoding="utf-8"))
        written = [
            ast.literal_eval(node.value)
            for node in build.body
            if isinstance(node, ast.Assign) and ast.unparse(node.targets[0]) == "_COMMAND_LINE"
        ]
        manifest = (ROOT / "crates/streets/cityloom_streetmodel_builder/Cargo.toml").read_text(encoding="utf-8")
        features = tomllib.loads(manifest)["features"]
        turned_on, waiting = set(), ["default"]
        while waiting:
            name = waiting.pop()
            if name in features and name not in turned_on:  # `dep:` and `crate/feature` are not its own
                turned_on.add(name)
                waiting += features[name]
        self.assertEqual(written, [sorted(turned_on)])


class Versions(unittest.TestCase):
    def test_the_rust_release_is_the_toolchains(self) -> None:
        toolchain = tomllib.loads((ROOT / "rust-toolchain.toml").read_text(encoding="utf-8"))
        module = (ROOT / "MODULE.bazel").read_text(encoding="utf-8")
        self.assertEqual(
            re.findall(r'^RUST = "(.*)"$', module, re.M),
            [toolchain["toolchain"]["channel"]],
            "MODULE.bazel and rust-toolchain.toml name different Rust releases",
        )


class Compiled(unittest.TestCase):
    def split_and_compiled(self, *actions: dict) -> tuple[dict, list]:
        aquery = {"targets": [SERDE_TARGET, MODEL_TARGET, EXECUTOR_TARGET], "actions": list(actions)}
        return parity.compiled(aquery, "wasm32-unknown-unknown")

    def compiled(self, *actions: dict) -> dict:
        found, split = self.split_and_compiled(*actions)
        self.assertEqual(split, [])
        return found

    def test_the_name_version_and_features_of_a_compile(self) -> None:
        found = self.compiled(rustc(1, "serde", "1.0.229", "std", "derive"))
        self.assertEqual(found, {("serde", "1.0.229"): {"std", "derive"}})

    def test_a_crate_without_features_is_still_listed(self) -> None:
        self.assertEqual(self.compiled(rustc(1, "serde", "1.0.229")), {("serde", "1.0.229"): set()})

    def test_two_compiles_of_one_crate_with_different_features_are_a_problem(self) -> None:
        _, split = self.split_and_compiled(
            rustc(1, "serde", "1.0.229", "std"),
            rustc(1, "serde", "1.0.229", "rc", "std"),
            rustc(1, "serde", "1.0.229", "std"),
        )
        self.assertEqual(split, ["serde 1.0.229: Bazel compiles it more than once, with features [std] and [rc, std]"])

    def test_two_compiles_of_one_crate_with_the_same_features_are_no_problem(self) -> None:
        found = self.compiled(rustc(1, "serde", "1.0.229", "std"), rustc(1, "serde", "1.0.229", "std"))
        self.assertEqual(found, {("serde", "1.0.229"): {"std"}})

    def test_a_crate_of_this_repository_has_no_version(self) -> None:
        self.assertEqual(self.compiled(rustc(2, "cityloom_streetsmodel", "0.0.0")), {("cityloom_streetsmodel", ""): set()})

    def test_a_crate_is_named_by_its_package_as_cargo_names_it_not_by_its_library(self) -> None:
        for repository, library, version, package in [
            ("md-5-0.11.0", "md5", "0.11.0", "md_5"),
            ("rustls-webpki-0.103.16", "webpki", "0.103.16", "rustls_webpki"),
            # A repository's name cannot hold the `+` of a version.
            ("wasi-0.14.7-wasi-0.2.4", "wasi", "0.14.7+wasi-0.2.4", "wasi"),
        ]:
            with self.subTest(repository=repository):
                target = {"id": 1, "label": f"@@rules_rust++crate+crates_server__{repository}//:{library}"}
                aquery = {"targets": [target], "actions": [rustc(1, library, version)]}
                found, _ = parity.compiled(aquery, "wasm32-unknown-unknown")
                self.assertEqual(found, {(package, version): set()})

    def test_a_crate_whose_package_cannot_be_told_stops_the_check(self) -> None:
        aquery = {"targets": [SERDE_TARGET], "actions": [rustc(1, "serde", "2.0.0")]}
        with self.assertRaisesRegex(ValueError, "serde-1.0.229"):
            parity.compiled(aquery, "wasm32-unknown-unknown")

    def test_a_compile_for_another_triple_is_left_out(self) -> None:
        self.assertEqual(self.compiled(rustc(1, "serde", "1.0.229", triple="aarch64-apple-darwin")), {})

    def test_a_compile_for_the_build_itself_is_left_out(self) -> None:
        self.assertEqual(self.compiled(rustc(1, "serde", "1.0.229", out="darwin-opt-exec")), {})

    def test_a_crate_whose_own_folder_has_exec_in_its_name_is_not_the_builds(self) -> None:
        found = self.compiled(rustc(3, "futures_executor", "0.3.34", out="darwin_arm64-fastbuild"))
        self.assertEqual(list(found), [("futures_executor", "0.3.34")])


class Resolved(unittest.TestCase):
    def test_a_crate_is_named_as_rustc_names_it(self) -> None:
        self.assertEqual(parity.resolved("futures-util v0.3.34|\n"), {("futures_util", "0.3.34"): set()})

    def test_a_crate_printed_twice_joins_its_features(self) -> None:
        tree = "serde v1.0.229|std\nserde v1.0.229|derive (*)\n"
        self.assertEqual(parity.resolved(tree), {("serde", "1.0.229"): {"std", "derive"}})

    def test_a_crate_without_features_is_still_listed(self) -> None:
        found = parity.resolved("itoa v1.0.18|\nryu v1.0.23| (*)\n")
        self.assertEqual(found, {("itoa", "1.0.18"): set(), ("ryu", "1.0.23"): set()})

    def test_a_crate_of_this_repository_has_no_version_and_a_git_crate_has_one(self) -> None:
        tree = (
            "cityloom_ui v0.1.0 (/src/cityloom/crates/cityloom_ui)|\n"
            "cityloom_ui v0.6.0 (https://github.com/landovskis/design-system?tag=v0.6.0#0123abcd)|\n"
        )
        self.assertEqual(parity.resolved(tree), {("cityloom_ui", ""): set(), ("cityloom_ui", "0.6.0"): set()})

    def test_lines_that_are_not_crates_are_skipped(self) -> None:
        self.assertEqual(parity.resolved("\n[build-dependencies]\n"), {})


def built(target_id: int, crate: str, version: str, *features: str) -> dict:
    """A compile for the build itself. A build script has no crate name and no version of its own."""
    action = rustc(target_id, crate, version, *features, triple="aarch64-apple-darwin", out="darwin-opt-exec")
    if not crate:
        action["environmentVariables"] = [{"key": "CARGO_PKG_VERSION", "value": "0.0.0"}]
    return action


class CompiledForTheBuild(unittest.TestCase):
    REPOSITORY = "@@rules_rust++crate+crates_web__serde-1.0.229//"

    def compiled(self, *actions: dict) -> tuple[dict, dict, list]:
        targets = [
            SERDE_TARGET,
            MODEL_TARGET,
            {"id": 4, "label": f"{self.REPOSITORY}:_bs_"},
            # rules_rust's own tools, from its own hub and from none.
            {"id": 5, "label": "@@rules_rust++i2+rrc__num-traits-0.2.19//:num_traits"},
            {"id": 6, "label": "@@rules_rust+//util/process_wrapper:process_wrapper"},
        ]
        return parity.compiled_for_the_build({"targets": targets, "actions": list(actions)})

    def test_the_compiles_of_the_hubs_crates_for_the_build(self) -> None:
        found = self.compiled(
            built(1, "serde", "1.0.229", "derive"),
            rustc(1, "serde", "1.0.229", "std"),
            built(2, "cityloom_streetsmodel", "0.0.0"),
            built(5, "num_traits", "0.2.19", "std"),
            built(6, "process_wrapper", "0.0.0"),
        )
        self.assertEqual(found, ({("serde", "1.0.229"): {"derive"}}, {}, []))

    def test_a_build_script_is_named_as_the_crate_of_its_repository(self) -> None:
        # The repository's crate may be compiled for what ships alone.
        found = self.compiled(built(4, "", "", "std"), rustc(1, "serde", "1.0.229", "std"))
        self.assertEqual(found, ({}, {("serde", "1.0.229"): {"std"}}, []))

    def test_a_build_script_whose_crate_cannot_be_told_stops_the_check(self) -> None:
        script = built(4, "", "", "std")
        with self.assertRaisesRegex(ValueError, "serde-1.0.229//:_bs_"):
            self.compiled(script)

    def test_two_compiles_with_different_features_are_a_problem(self) -> None:
        _, _, split = self.compiled(built(1, "serde", "1.0.229", "std"), built(1, "serde", "1.0.229"))
        self.assertEqual(
            split, ["serde 1.0.229, for the build: Bazel compiles it more than once, with features [std] and []"]
        )


class ResolvedForTheBuild(unittest.TestCase):
    def test_proc_macros_build_dependencies_and_all_they_use_are_for_the_build(self) -> None:
        tree = "\n".join(
            [
                "cityloom_editor v0.1.0 (/src/crates/cityloom_editor)|",
                "├── serde v1.0.229|std",
                "│   ├── serde_derive v1.0.229 (proc-macro)|default",
                "│   │   └── syn v2.0.1|full",
                "│   └── itoa v1.0.18|",
                "│   [build-dependencies]",
                "│   └── autocfg v1.5.1|",
                "│       └── cc v1.0.0|",
                "├── ryu v1.0.23|",
                "[build-dependencies]",
                "└── version_check v0.9.5|",
                "",
                "cityloom_report_pdf v0.1.0 (/src/crates/cityloom_report_pdf)|",
                "└── libc v0.2.0|",
            ]
        )
        self.assertEqual(
            parity.resolved_for_the_build(tree),
            {
                ("serde_derive", "1.0.229"): {"default"},
                ("syn", "2.0.1"): {"full"},
                ("autocfg", "1.5.1"): set(),
                ("cc", "1.0.0"): set(),
                ("version_check", "0.9.5"): set(),
            },
        )


class BuildProblems(unittest.TestCase):
    MACRO = ("leptos_macro", "0.8.20")
    SERDE = ("serde", "1.0.229")
    # What Cargo compiles for the build, and that with what it ships.
    HOST = {MACRO: {"csr"}, SERDE: {"std"}}
    EVERY = {MACRO: {"csr"}, SERDE: {"std", "rc"}, ("yoke", "0.8.4"): {"alloc"}}

    def found(self, libs: dict, scripts: dict | None = None, with_tests: dict | None = None) -> list[str]:
        return parity.build_problems(libs, scripts or {}, self.HOST, self.EVERY, with_tests or self.EVERY)

    def test_equal_sets_have_no_problem(self) -> None:
        self.assertEqual(self.found(dict(self.HOST)), [])
        self.assertEqual(parity.build_allowances(dict(self.HOST), {}, self.HOST, self.EVERY), [])

    def test_a_feature_cargo_gives_neither_copy_is_a_problem(self) -> None:
        found = self.found({**self.HOST, self.MACRO: {"csr", "__internal_erase_components"}})
        self.assertEqual(found, ["leptos_macro 0.8.20, for the build: Bazel adds __internal_erase_components"])

    def test_a_missing_feature_of_the_build_copy_is_a_problem_though_the_shipped_copy_has_more(self) -> None:
        found = self.found({**self.HOST, self.SERDE: {"rc"}})
        self.assertEqual(found, ["serde 1.0.229, for the build: Bazel lacks std"])

    def test_a_crate_bazel_does_not_compile_for_the_build_is_a_problem(self) -> None:
        found = self.found({self.SERDE: {"std"}})
        self.assertEqual(found, ["leptos_macro 0.8.20, for the build: Bazel does not compile it"])

    def test_what_cargo_gives_the_shipped_copy_is_allowed_and_listed(self) -> None:
        libs = {**self.HOST, self.SERDE: {"std", "rc"}, ("yoke", "0.8.4"): {"alloc"}, ("libc", "0.2.0"): set()}
        self.assertEqual(self.found(libs), [])
        self.assertEqual(
            parity.build_allowances(libs, {("heapless", "0.6.1"): {"cas"}}, self.HOST, self.EVERY),
            [
                "Allowed for the build, for Cargo's shipped copies:",
                "serde 1.0.229: Bazel adds rc",
                "yoke 0.8.4: only Bazel compiles it for the build",
                "Allowed for the build, crates that nothing in Cargo's build uses:",
                "heapless 0.6.1",
                "libc 0.2.0",
            ],
        )

    def test_a_crate_only_bazel_compiles_for_the_build_takes_no_feature_cargo_does_not_give(self) -> None:
        found = self.found({**self.HOST, ("yoke", "0.8.4"): {"alloc", "derive"}})
        self.assertEqual(found, ["yoke 0.8.4, for the build: Bazel adds derive"])

    def test_a_crate_cargo_uses_for_tests_alone_is_a_problem(self) -> None:
        tempfile_ = ("tempfile", "3.27.0")
        with_tests = {**self.EVERY, tempfile_: set()}
        self.assertEqual(
            self.found({**self.HOST, tempfile_: set()}, {tempfile_: set()}, with_tests),
            [
                "tempfile 3.27.0, for the build: only Bazel compiles it, and Cargo uses it for tests alone",
                "tempfile 3.27.0, its build script: only Bazel compiles it, and Cargo uses it for tests alone",
            ],
        )

    def test_a_build_script_has_the_features_of_both_of_cargos_copies(self) -> None:
        self.assertEqual(self.found(dict(self.HOST), {self.SERDE: {"std", "rc"}}), [])
        self.assertEqual(
            self.found(dict(self.HOST), {self.SERDE: {"std", "derive"}}),
            [
                "serde 1.0.229, its build script: Bazel adds derive",
                "serde 1.0.229, its build script: Bazel lacks rc",
            ],
        )

    def test_no_crates_for_the_build_from_cargo_is_a_problem(self) -> None:
        self.assertEqual(
            parity.build_problems(dict(self.HOST), {}, {}, self.EVERY, self.EVERY),
            ["nothing was compared for the build"],
        )


class Problems(unittest.TestCase):
    def test_equal_sets_have_no_problem(self) -> None:
        self.assertEqual(parity.problems(dict(CARGO), CARGO), [])

    def test_an_extra_feature_is_a_problem(self) -> None:
        found = parity.problems({("serde", "1.0.229"): {"std", "rc"}}, CARGO)
        self.assertEqual(found, ["serde 1.0.229: Bazel adds rc"])

    def test_a_missing_feature_is_a_problem(self) -> None:
        self.assertEqual(parity.problems({("serde", "1.0.229"): set()}, CARGO), ["serde 1.0.229: Bazel lacks std"])

    def test_a_crate_or_version_bazel_lacks_is_a_problem(self) -> None:
        self.assertEqual(parity.problems({}, CARGO), ["serde 1.0.229: Bazel does not compile it"])

    def test_a_build_time_feature_is_allowed_only_when_cargo_has_it_there(self) -> None:
        bazel = {("serde", "1.0.229"): {"std", "rc"}}
        self.assertEqual(parity.problems(bazel, CARGO, {("serde", "1.0.229"): {"std", "rc"}}), [])
        found = parity.problems(bazel, CARGO, {("serde", "1.0.229"): {"std"}})
        self.assertEqual(found, ["serde 1.0.229: Bazel adds rc"])

    def test_a_crate_only_bazel_compiles_is_a_problem_without_build_copies(self) -> None:
        bazel = {**CARGO, ("cityloom_streetsmodel", ""): set()}
        self.assertEqual(parity.problems(bazel, CARGO), ["cityloom_streetsmodel: only Bazel compiles it"])

    def test_what_build_copies_let_pass_is_listed(self) -> None:
        bazel = {("serde", "1.0.229"): {"std", "rc"}, ("libc", "0.2.0"): set()}
        build = {("serde", "1.0.229"): {"rc"}}
        self.assertEqual(parity.problems(bazel, CARGO, build), [])
        self.assertEqual(
            parity.allowances(bazel, CARGO, build),
            [
                "Allowed, for Cargo's build-time copies:",
                "serde 1.0.229: Bazel adds rc",
                "Allowed, crates that nothing in Cargo's build uses:",
                "libc 0.2.0",
            ],
        )

    def test_a_crate_cargo_compiles_for_the_build_alone_is_not_listed_as_unused(self) -> None:
        bazel = {**CARGO, ("libc", "0.2.0"): set()}
        self.assertEqual(
            parity.allowances(bazel, CARGO, {("libc", "0.2.0"): set()}),
            ["Allowed, for Cargo's build-time copies:", "libc 0.2.0: only Bazel compiles it for what ships"],
        )

    def test_no_allowance_has_no_heading(self) -> None:
        self.assertEqual(parity.allowances(dict(CARGO), CARGO, {}), [])

    def test_a_crate_only_bazel_compiles_is_a_problem_when_cargo_has_it_for_tests_alone(self) -> None:
        bazel = {**CARGO, ("tempfile", "3.27.0"): set(), ("libc", "0.2.0"): set(), ("rstar", "0.8.0"): set()}
        build = {**CARGO, ("libc", "0.2.0"): set()}
        with_tests = {**build, ("tempfile", "3.27.0"): set()}
        self.assertEqual(
            parity.problems(bazel, CARGO, build, with_tests),
            ["tempfile 3.27.0: only Bazel compiles it, and Cargo uses it for tests alone"],
        )

    def test_no_crates_at_all_is_a_problem(self) -> None:
        self.assertEqual(parity.problems({}, {}), ["nothing was compared"])

    def test_nothing_from_cargo_is_a_problem_even_with_build_copies(self) -> None:
        self.assertEqual(parity.problems(dict(CARGO), {}, {}), ["nothing was compared"])


def artifact(package: str, kind: str, name: str, source: str, executable: str | None, test: bool = True) -> str:
    """One artifact as `cargo test --message-format=json` prints it, its other fields left out."""
    return json.dumps(
        {
            "reason": "compiler-artifact",
            "package_id": package,
            "target": {"kind": [kind], "name": name, "src_path": f"/src/{source}"},
            "profile": {"test": test},
            "executable": executable and f"/src/target/debug/deps/{executable}",
        }
    )


MODEL = "path+file:///src/crates/streets/cityloom_streetsmodel#0.1.0"
PDF = "path+file:///src/crates/cityloom_report_pdf#0.1.0"
# A folder that is not named after its package, for which Cargo writes the name too.
SERVER = "path+file:///src/crates/server#cityloom_server@0.1.0"


def header(source: str, executable: str, unit: bool = False) -> str:
    return f"     Running {'unittests ' if unit else ''}{source} (target/debug/deps/{executable})"


def section(head: str, *names: str) -> str:
    count = f"{len(names)} test{'' if len(names) == 1 else 's'}, 0 benchmarks"
    return "\n".join([head, *(f"{name}: test" for name in names), *([""] if names else []), count])


class CargoTests(unittest.TestCase):
    def test_each_target_is_keyed_by_the_package_cargo_names_for_its_executable(self) -> None:
        listing = "\n".join(
            [
                "   Compiling cityloom_streetsmodel v0.1.0",
                artifact(MODEL, "lib", "cityloom_streetsmodel", "lib.rs", "cityloom_streetsmodel-0a1b"),
                artifact(PDF, "test", "pdf", "tests/pdf.rs", "pdf-0c2d"),
                '{"reason":"build-finished","success":true}',
                section(header("src/lib.rs", "cityloom_streetsmodel-0a1b", unit=True), "a::b", "a::c"),
                section(header("tests/pdf.rs", "pdf-0c2d"), "writes"),
            ]
        )
        self.assertEqual(
            test_parity.cargo_tests(listing),
            {"cityloom_streetsmodel:unit": {"a::b", "a::c"}, "cityloom_report_pdf:pdf": {"writes"}},
        )

    def test_a_programs_tests_and_an_examples_have_their_own_keys(self) -> None:
        listing = "\n".join(
            [
                artifact(SERVER, "lib", "cityloom_server", "src/lib.rs", "cityloom_server-1"),
                artifact(SERVER, "bin", "cityloom_server", "src/main.rs", "cityloom_server-2"),
                artifact(SERVER, "example", "compare", "examples/compare/main.rs", "compare-3"),
                # The program as the integration tests run it: not a test.
                artifact(SERVER, "bin", "cityloom_server", "src/main.rs", "cityloom_server", test=False),
                section(header("src/lib.rs", "cityloom_server-1", unit=True), "a"),
                section(header("src/main.rs", "cityloom_server-2", unit=True), "a"),
                section(header("examples/compare/main.rs", "compare-3", unit=True)),
            ]
        )
        self.assertEqual(
            test_parity.cargo_tests(listing),
            {"cityloom_server:unit": {"a"}, "cityloom_server:unit_main": {"a"}, "cityloom_server:compare": set()},
        )

    def test_a_librarys_doctests_are_apart_from_its_tests(self) -> None:
        listing = section("   Doc-tests cityloom_streetsmodel", "crates/streets/cityloom_streetsmodel/src/lib.rs - f (line 1)")
        self.assertEqual(
            test_parity.cargo_tests(listing + "\nall doctests ran in 0.45s"),
            {"cityloom_streetsmodel:doctests": {"crates/streets/cityloom_streetsmodel/src/lib.rs - f (line 1)"}},
        )

    def test_two_targets_with_one_key_stop_the_check(self) -> None:
        listing = "\n".join(
            [
                artifact(SERVER, "bin", "one", "src/main.rs", "one-1"),
                artifact(SERVER, "bin", "two", "src/bin/two.rs", "two-2"),
            ]
        )
        with self.assertRaisesRegex(ValueError, "cityloom_server:unit_main"):
            test_parity.cargo_tests(listing)

    def test_two_sections_with_one_key_stop_the_check(self) -> None:
        # tests/doctests.rs beside the library's doctests.
        listing = "\n".join(
            [
                artifact(MODEL, "test", "doctests", "tests/doctests.rs", "doctests-1"),
                section(header("tests/doctests.rs", "doctests-1"), "a"),
                section("   Doc-tests cityloom_streetsmodel"),
            ]
        )
        with self.assertRaisesRegex(ValueError, "cityloom_streetsmodel:doctests"):
            test_parity.cargo_tests(listing)

    def test_a_reported_program_without_a_list_stops_the_check(self) -> None:
        listing = "\n".join(
            [
                artifact(MODEL, "lib", "cityloom_streetsmodel", "src/lib.rs", "cityloom_streetsmodel-1"),
                artifact(PDF, "test", "pdf", "tests/pdf.rs", "pdf-2"),
                section(header("src/lib.rs", "cityloom_streetsmodel-1", unit=True), "a"),
            ]
        )
        with self.assertRaisesRegex(ValueError, "cityloom_report_pdf:pdf"):
            test_parity.cargo_tests(listing)

    def test_an_executable_cargo_did_not_report_stops_the_check(self) -> None:
        listing = section(header("tests/pdf.rs", "pdf-0c2d"), "writes")
        with self.assertRaisesRegex(ValueError, "pdf-0c2d"):
            test_parity.cargo_tests(listing)

    def test_a_listing_that_lost_or_mixed_up_lines_stops_the_check(self) -> None:
        head = "   Doc-tests cityloom_streetsmodel"
        for listing in [
            f"{head}\na: test\n\n2 tests, 0 benchmarks",
            f"{head}\na: test",
            f"{head}\n{head}\n0 tests, 0 benchmarks",
        ]:
            with self.subTest(listing=listing), self.assertRaisesRegex(ValueError, "cityloom_streetsmodel:doctests"):
                test_parity.cargo_tests(listing)


class BazelTargets(unittest.TestCase):
    def test_a_targets_key_is_its_crates_folder_and_its_name(self) -> None:
        for label in ["@@//crates/streets/cityloom_streetsmodel:unit", "//crates/streets/cityloom_streetsmodel:unit"]:
            with self.subTest(label=label):
                self.assertEqual(test_parity.bazel_key(label), "cityloom_streetsmodel:unit")

    def test_a_target_with_args_is_refused(self) -> None:
        # It would be listed without them, and `args` can leave tests out.
        with mock.patch.object(test_parity, "output", return_value="//crates/streets/cityloom_streetsmodel:unit\n") as output:
            with self.assertRaisesRegex(SystemExit, "//crates/streets/cityloom_streetsmodel:unit has `args`"):
                test_parity.bazel_tests()
        self.assertIn('attr("args"', output.call_args.args[-1])

    def test_the_programs_bazel_test_runs_are_built_and_listed_with_their_ignored_tests(self) -> None:
        def output(*command: str) -> str:
            if command[1] == "query":
                return ""  # no target has `args`
            if command[1] == "cquery":
                self.assertIn('except attr("tags", "[\\[ ]manual[,\\]]"', command[2])
                return "@@//crates/streets/cityloom_streetsmodel:unit bazel-out/bin/unit\n"
            self.assertEqual(command[0], str(ROOT / "bazel-out/bin/unit"))
            return section("", "b") if "--ignored" in command else section("", "a", "b")

        with mock.patch.object(test_parity, "output", output), mock.patch.object(subprocess, "run") as run:
            found = test_parity.bazel_tests()
        self.assertEqual(run.call_args.args[0], ["bazel", "build", "@@//crates/streets/cityloom_streetsmodel:unit"])
        self.assertEqual(found, ({"cityloom_streetsmodel:unit": {"a", "b"}}, {"cityloom_streetsmodel:unit": {"b"}}))


class Bazelrc(unittest.TestCase):
    def setUp(self) -> None:
        lines = (ROOT / ".bazelrc").read_text(encoding="utf-8").splitlines()
        self.options = [line for line in lines if not line.startswith("#")]

    def test_no_line_leaves_tests_out_of_bazel_test(self) -> None:
        # scripts/bazel/test_parity.py lists what the test programs hold, whatever `bazel test` is told to skip.
        filtering = re.compile(r"--test_(?:(?:tag|size|timeout|lang)_filters|filter|arg)\b")
        self.assertEqual([line for line in self.options if filtering.search(line)], [])

    def test_a_resource_a_test_takes_is_known_to_bazel_test_and_not_taken_to_compile_it(self) -> None:
        # A tag of a test is on its compile too, which would run one at a time and fail a `bazel build` that was not
        # told of the resource.
        builds = (path.read_text(encoding="utf-8") for path in ROOT.glob("crates/**/BUILD.bazel"))
        taken = {found for text in builds for found in re.findall(r'"resources:(\w+):(\d+)"', text)}
        taken = {(name, amount) for name, amount in taken if name not in ("cpu", "memory")}
        self.assertTrue(taken)
        for name, amount in sorted(taken):
            with self.subTest(resource=name):
                known = [line for line in self.options if re.fullmatch(rf"test --local_resources={name}=\d+", line)]
                self.assertTrue(known, "`bazel test` refuses a resource it was not told of")
                self.assertIn(f"build --modify_execution_info=Rustc=-resources:{name}:{amount}", self.options)


class TestDifferences(unittest.TestCase):
    def test_equal_sides_have_no_difference(self) -> None:
        sides = {"cityloom_streetsmodel:unit": {"a::b"}}
        self.assertEqual(test_parity.differences(sides, dict(sides)), [])

    def test_a_test_that_one_side_lacks_is_named(self) -> None:
        found = test_parity.differences(
            {"cityloom_streetsmodel:unit": {"a::b", "c"}}, {"cityloom_streetsmodel:unit": {"c", "d"}}
        )
        self.assertEqual(
            found, ["cityloom_streetsmodel:unit: Bazel does not run a::b", "cityloom_streetsmodel:unit: only Bazel runs d"]
        )

    def test_a_target_that_one_side_lacks_whole_is_one_line(self) -> None:
        found = test_parity.differences(
            {"cityloom_streetsmodel:unit": {"a"}, "cityloom_server:unit_main": {"b", "c"}},
            {"cityloom_streetsmodel:unit": {"a"}, "cityloom_server:extra": {"d"}},
        )
        self.assertEqual(
            found,
            [
                "cityloom_server:extra: only Bazel runs this target (tests: 1)",
                "cityloom_server:unit_main: Bazel does not run this target (tests: 2)",
            ],
        )

    def test_a_target_without_tests_on_one_side_and_absent_on_the_other_is_no_difference(self) -> None:
        cargo = {"cityloom_streetsmodel:unit": {"a"}, "cityloom_streetmodel_builder:unit_main": set()}
        self.assertEqual(test_parity.differences(cargo, {"cityloom_streetsmodel:unit": {"a"}}), [])

    def test_a_doctest_is_a_difference(self) -> None:
        cargo = {"cityloom_streetsmodel:unit": {"a"}, "cityloom_streetsmodel:doctests": {"src/lib.rs - f (line 1)"}}
        self.assertEqual(
            test_parity.differences(cargo, {"cityloom_streetsmodel:unit": {"a"}}),
            ["cityloom_streetsmodel:doctests: Bazel does not run this target (tests: 1)"],
        )

    def test_a_test_ignored_on_one_side_only_is_a_difference(self) -> None:
        plain = {"cityloom_editor:unit": {"a", "b"}}
        ignored = test_parity.marked(plain, {"cityloom_editor:unit": {"a"}})
        self.assertEqual(test_parity.differences(ignored, dict(ignored)), [])
        self.assertEqual(
            test_parity.differences(ignored, plain), ["cityloom_editor:unit: only Cargo ignores a"]
        )
        self.assertEqual(
            test_parity.differences(plain, ignored), ["cityloom_editor:unit: only Bazel ignores a"]
        )

    def test_nothing_on_either_side_is_never_equal(self) -> None:
        for empty in [{}, {"cityloom_streetsmodel:unit": set()}]:
            with self.subTest(empty=empty):
                self.assertEqual(test_parity.differences(empty, dict(empty)), ["no tests were listed"])


if __name__ == "__main__":
    unittest.main()
