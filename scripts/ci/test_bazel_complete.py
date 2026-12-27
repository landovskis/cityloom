"""Tests of bazel_complete.py: python3 -m unittest discover -s scripts/ci -p 'test_*.py'."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import bazel_complete

GOOD = """
_LEPTOS = "=1"
crate.spec(
    package = "leptos",
    version = _LEPTOS,
    features = ["csr", "ssr"],
    repositories = ["crates"],
)
crate.spec(
    package = "leptos",
    version = _LEPTOS,
    features = ["csr"],
    repositories = ["crates_web", "crates_server"],
)
crate.spec(package = "temporalio-sdk", version = "=1", features = ["testing"], repositories = ["crates"])
[
    crate.annotation(crate = name, repositories = ["crates"], rustc_flags = [])
    for name in ["leptos"]
]
crate.annotation(crate = "other", rustc_env = {})
"""


class Hubs(unittest.TestCase):
    def test_the_hubs_of_the_tests_may_name_them(self) -> None:
        self.assertEqual(bazel_complete.hub_faults(GOOD), [])

    def test_a_shipped_hub_names_neither_ssr_nor_testing(self) -> None:
        for hub in ["crates_web", "crates_server"]:
            for feature in ["ssr", "testing"]:
                spec = f'crate.spec(package = "leptos", features = ["{feature}"], repositories = ["crates", "{hub}"])'
                self.assertEqual(
                    bazel_complete.hub_faults(spec),
                    [f"third_party: leptos turns on {feature} in {hub}, which is shipped"],
                )
                note = f'crate.annotation(crate = "leptos", crate_features = ["{feature}"], repositories = ["{hub}"])'
                self.assertEqual(
                    bazel_complete.hub_faults(note),
                    [f"third_party: leptos turns on {feature} in {hub}, which is shipped"],
                )

    def test_an_annotation_of_every_hub_counts(self) -> None:
        note = 'crate.annotation(crate = "leptos", crate_features = ["ssr"])'
        self.assertEqual(
            bazel_complete.hub_faults(note),
            [f"third_party: leptos turns on ssr in {hub}, which is shipped" for hub in ["crates_server", "crates_web"]],
        )

    def test_what_cannot_be_read_is_a_fault(self) -> None:
        for text in [
            'crate.spec(package = "a")',
            'crate.spec(package = "a", repositories = HUBS)',
            'crate.spec(package = "a", features = F, repositories = ["crates_web"])',
            'crate.spec(package = "a", features = ["b"] + F, repositories = ["crates_web"])',
            "crate.spec(**more)",
        ]:
            found = bazel_complete.hub_faults(text)
            self.assertTrue(len(found) == 1 and "cannot read" in found[0], f"{text}: {found}")


class Crates(unittest.TestCase):
    """`missing` of a repository with no manifest: the crate cityloom_sync, in a group folder, beside the editor's."""

    SYNC = "crates/group/cityloom_sync"

    def crate(self, files: dict[str, str], build: str | None = "", listed: str = "") -> list[str]:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            data = f'"//{self.SYNC}:guard_inputs" "//{self.SYNC}:sources"'
            everything = {
                "bazel/slices.bzl": f'EDITOR_CRATES = [\n    "cityloom_editor",\n{listed}]\n',
                "third_party/crates.MODULE.bazel": "",
                "crates/cityloom_editor/src/lib.rs": "",
                "crates/cityloom_editor/BUILD.bazel": f'":guard_inputs" {data}',
                **{f"{self.SYNC}/{path}": text for path, text in files.items()},
            }
            if build is not None:
                everything[f"{self.SYNC}/BUILD.bazel"] = build
            for path, text in everything.items():
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_text(text, encoding="utf-8")
            return bazel_complete.missing(root)

    def fault(self, what: str) -> str:
        return f"{self.SYNC}: {what}"

    def test_a_crate_declared_with_the_repository_s_macros_passes(self) -> None:
        build = 'load("//bazel:crate.bzl", "cityloom_library")\n'
        self.assertEqual(self.crate({"src/lib.rs": ""}, build, '    "cityloom_sync",\n'), [])

    def test_a_crate_without_a_build_file_fails(self) -> None:
        for files in [{"src/lib.rs": ""}, {"src/main.rs": ""}, {"tests/x.rs": ""}]:
            self.assertIn(self.fault("no BUILD.bazel"), self.crate(files, None), files)

    def test_tests_with_no_target_fail(self) -> None:
        test = "#[test]\nfn t() {}\n"
        for files, what in [
            ({"src/lib.rs": test}, "tests in src/ and no cityloom_unit_test"),
            ({"src/main.rs": test}, "tests in src/main.rs and no cityloom_main_test"),
            ({"src/lib.rs": "", "tests/x.rs": test}, "tests/ and no cityloom_integration_tests"),
            ({"src/lib.rs": "", "examples/tool.rs": test}, "the tested example tool has no target"),
            ({"src/lib.rs": "", "examples/tool/main.rs": "", "examples/tool/a.rs": test}, "the tested example tool has no target"),
        ]:
            self.assertEqual(self.crate(files), [self.fault(what)], files)

    def test_an_example_without_tests_needs_no_target(self) -> None:
        self.assertEqual(self.crate({"src/lib.rs": "", "examples/tool.rs": "fn main() {}\n"}), [])

    def test_a_crate_that_loads_the_rust_rules_itself_fails(self) -> None:
        fault = self.fault("BUILD.bazel loads rules_rust's rules, which the crate rules of bazel/slices.bzl do not see")
        for repository in ["@rules_rust", "@@rules_rust"]:
            build = f'load("{repository}//rust:defs.bzl", "rust_library")\n'
            self.assertEqual(self.crate({"src/lib.rs": ""}, build), [fault], repository)

    def test_a_listed_editor_crate_that_is_not_there_fails(self) -> None:
        fault = "bazel/slices.bzl: EDITOR_CRATES names cityloom_gone, which is no crate"
        self.assertIn(fault, self.crate({"src/lib.rs": ""}, "", '    "cityloom_gone",\n'))


if __name__ == "__main__":
    unittest.main()
