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
    def crate(self, build: str, mark: bool, listed: str = "") -> list[str]:
        """`missing` of a repository with the one crate cityloom_sync, beside the editor's."""
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            table = "[package.metadata.cityloom]\neditor = true\n" if mark else ""
            data = '"//crates/cityloom_sync:guard_inputs" "//crates/cityloom_sync:sources"'
            files = {
                "bazel/slices.bzl": f'EDITOR_CRATES = [\n    "cityloom_editor",\n{listed}]\n',
                "third_party/crates.MODULE.bazel": "",
                "crates/cityloom_editor/Cargo.toml": "[package.metadata.cityloom]\neditor = true\n",
                "crates/cityloom_editor/BUILD.bazel": f'":guard_inputs" {data}',
                "crates/cityloom_sync/Cargo.toml": table,
                "crates/cityloom_sync/BUILD.bazel": build,
            }
            for path, text in files.items():
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_text(text, encoding="utf-8")
            return bazel_complete.missing(root)

    def test_a_crate_declared_with_the_repository_s_macros_passes(self) -> None:
        self.assertEqual(
            self.crate('load("//bazel:crate.bzl", "cityloom_library")\n', True, '    "cityloom_sync",\n'), []
        )

    def test_a_crate_that_loads_the_rust_rules_itself_fails(self) -> None:
        fault = "BUILD.bazel loads rules_rust's rules, which the crate rules of bazel/slices.bzl do not see"
        for repository in ["@rules_rust", "@@rules_rust"]:
            build = f'load("{repository}//rust:defs.bzl", "rust_library")\n'
            self.assertEqual(self.crate(build, False), [f"crates/cityloom_sync: {fault}"], repository)

    def test_the_manifest_s_mark_is_held_to_the_crate_rules_list(self) -> None:
        fault = "crates/cityloom_sync: `editor = true` in its Cargo.toml and EDITOR_CRATES of bazel/slices.bzl differ"
        self.assertIn(fault, self.crate("", True))
        self.assertIn(fault, self.crate("", False, '    "cityloom_sync",\n'))


if __name__ == "__main__":
    unittest.main()
