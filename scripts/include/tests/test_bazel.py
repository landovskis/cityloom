"""The Bazel build that sits beside Cargo (MODULE.bazel): `just test-scripts`.

What has to be written down twice is held to agree here.
"""

from __future__ import annotations

import re
import sys
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts" / "bazel"))

import feature_parity as parity  # noqa: E402

CARGO = {("serde", "1.0.229"): {"std"}}
SERDE_TARGET = {"id": 1, "label": "@@rules_rust++crate+crates_web__serde-1.0.229//:serde"}
MODEL_TARGET = {"id": 2, "label": "//crates/cityloom_model:web"}


class Hubs(unittest.TestCase):
    def test_the_workspaces_hub_watches_every_members_manifest(self) -> None:
        module = (ROOT / "MODULE.bazel").read_text(encoding="utf-8")
        self.assertEqual(
            sorted(re.findall(r'^        "//:(crates/.*/Cargo.toml)",$', module, re.M)),
            sorted(path.relative_to(ROOT).as_posix() for path in ROOT.glob("crates/*/Cargo.toml")),
            "a manifest missing from `manifests` of the hub `crates` can change without Bazel noticing",
        )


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
    def compiled(self, *actions: dict) -> dict:
        return parity.compiled(
            {"targets": [SERDE_TARGET, MODEL_TARGET], "actions": list(actions)}, "wasm32-unknown-unknown"
        )

    def test_the_name_version_and_features_of_a_compile(self) -> None:
        found = self.compiled(rustc(1, "serde", "1.0.229", "std", "derive"))
        self.assertEqual(found, {("serde", "1.0.229"): {"std", "derive"}})

    def test_a_crate_without_features_is_still_listed(self) -> None:
        self.assertEqual(self.compiled(rustc(1, "serde", "1.0.229")), {("serde", "1.0.229"): set()})

    def test_two_compiles_of_one_crate_join_their_features(self) -> None:
        found = self.compiled(rustc(1, "serde", "1.0.229", "std"), rustc(1, "serde", "1.0.229", "rc"))
        self.assertEqual(found, {("serde", "1.0.229"): {"std", "rc"}})

    def test_a_crate_of_this_repository_has_no_version(self) -> None:
        self.assertEqual(self.compiled(rustc(2, "cityloom_model", "0.0.0")), {("cityloom_model", ""): set()})

    def test_a_compile_for_another_triple_is_left_out(self) -> None:
        self.assertEqual(self.compiled(rustc(1, "serde", "1.0.229", triple="aarch64-apple-darwin")), {})

    def test_a_compile_for_the_build_itself_is_left_out(self) -> None:
        self.assertEqual(self.compiled(rustc(1, "serde", "1.0.229", out="darwin-opt-exec")), {})

    def test_a_crate_whose_own_folder_has_exec_in_its_name_is_not_the_builds(self) -> None:
        found = self.compiled(rustc(1, "futures_executor", "0.3.34", out="darwin_arm64-fastbuild"))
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
        bazel = {**CARGO, ("cityloom_model", ""): set()}
        self.assertEqual(parity.problems(bazel, CARGO), ["cityloom_model: only Bazel compiles it"])

    def test_what_build_copies_let_pass_is_listed(self) -> None:
        bazel = {("serde", "1.0.229"): {"std", "rc"}, ("libc", "0.2.0"): set()}
        self.assertEqual(parity.problems(bazel, CARGO, {("serde", "1.0.229"): {"rc"}}), [])
        self.assertEqual(
            parity.allowances(bazel, CARGO),
            ["libc 0.2.0: only Bazel compiles it", "serde 1.0.229: Bazel adds rc"],
        )

    def test_no_crates_at_all_is_a_problem(self) -> None:
        self.assertEqual(parity.problems({}, {}), ["nothing was compared"])

    def test_nothing_from_cargo_is_a_problem_even_with_build_copies(self) -> None:
        self.assertEqual(parity.problems(dict(CARGO), {}, {}), ["nothing was compared"])


if __name__ == "__main__":
    unittest.main()
