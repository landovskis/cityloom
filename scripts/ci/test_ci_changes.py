"""Tests of ci_changes.py: python3 -m unittest discover -s scripts/ci -p 'test_*.py'."""

from __future__ import annotations

import json
import subprocess
import tempfile
import unittest
from pathlib import Path

import ci_changes

RULES = json.loads((ci_changes.ROOT / "scripts/ci/spec-map.json").read_text(encoding="utf-8"))
TIERS = json.loads((ci_changes.ROOT / "tests/e2e/tiers.json").read_text(encoding="utf-8"))
EVERY = sorted(p.name[: -len(".spec.ts")] for p in (ci_changes.ROOT / "tests/e2e/tests").glob("*.spec.ts"))


def select(*files: str) -> ci_changes.Selection:
    return ci_changes.select(RULES, EVERY, list(files), TIERS, empty_means_none=True)


class Selections(unittest.TestCase):
    def test_what_bazel_builds_with_selects_the_crates_the_wasm_and_every_spec(self) -> None:
        for path in [
            "third_party/crates.MODULE.bazel",
            "third_party/crates_web.lock",
            "MODULE.bazel",
            ".bazelrc",
            "bazel/crate.bzl",
            "crates/cityloom_map/BUILD.bazel",
            ".github/actions/bazel/action.yml",
        ]:
            s = select(path)
            self.assertEqual((s.rust, s.wasm, s.all, s.version), (True, True, True, not path.startswith(".github")), path)

    def test_a_change_to_the_website_selects_nothing(self) -> None:
        s = select("website/docs/getting-started.md", "website/docusaurus.config.ts")
        self.assertEqual((s.rust, s.wasm, s.browser, s.version), (False, False, False, False))

    def test_a_spec_alone_leaves_the_crates_as_they_were(self) -> None:
        s = select("tests/e2e/tests/street.spec.ts")
        self.assertEqual((s.rust, s.wasm, s.ui), (False, False, True))

    def test_the_commands_of_ci_s_bazel_jobs_run_the_crates(self) -> None:
        self.assertTrue(select("scripts/ci/bazel.sh").rust)

    def test_every_tracked_file_is_served_or_named_as_not_served(self) -> None:
        tracked = ci_changes.git("ls-files").splitlines()
        nowhere = [
            f for f in tracked if not any(ci_changes.glob(p, f) for p in ci_changes.DEPLOY_INPUTS + ci_changes.NOT_SERVED)
        ]
        self.assertEqual(nowhere, [])

    def test_the_editor_s_guards_are_not_deploy_inputs(self) -> None:
        for name in ["ui_guard.rs", "guard_sources.rs"]:
            self.assertFalse(ci_changes.served(f"crates/cityloom_editor/src/{name}"), name)
        self.assertTrue(ci_changes.served("crates/cityloom_editor/src/lib.rs"))

    def test_the_browser_tests_are_not_deploy_inputs(self) -> None:
        for name in ["tests/e2e/BUILD.bazel", "tests/e2e/bazel-run.mjs"]:
            self.assertFalse(ci_changes.served(name), name)

    def test_no_output_of_crate_arguments(self) -> None:
        self.assertFalse(hasattr(ci_changes.Selection, "rust_parts"))
        self.assertFalse(hasattr(ci_changes.Selection, "wasm_args"))


class Versions(unittest.TestCase):
    def changed(self, before: dict[str, str], after: dict[str, str]) -> list[str] | None:
        with tempfile.TemporaryDirectory() as folder:
            repo = Path(folder)

            def git(*args: str) -> str:
                settings = ("-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false")
                done = subprocess.run(["git", *settings, *args], cwd=repo, check=True, capture_output=True, text=True)
                return done.stdout.strip()

            def commit(files: dict[str, str]) -> str:
                for name, text in files.items():
                    (repo / name).write_text(text, encoding="utf-8")
                git("add", "-A")
                git("commit", "-q", "--allow-empty", "-m", "c")
                return git("rev-parse", "HEAD")

            git("init", "-q")
            return ci_changes.changed_files(commit(before), commit(after), repo)

    def test_a_release_bump_of_version_bzl_alone_is_not_a_change(self) -> None:
        self.assertEqual(self.changed({"version.bzl": 'VERSION = "1.0.0"\n'}, {"version.bzl": 'VERSION = "1.0.1"\n'}), [])

    def test_anything_else_in_version_bzl_is(self) -> None:
        after = 'VERSION = "1.0.1"\nOTHER = 1\n'
        self.assertEqual(self.changed({"version.bzl": 'VERSION = "1.0.0"\n'}, {"version.bzl": after}), ["version.bzl"])

    def test_a_version_bzl_that_is_new_is_a_change(self) -> None:
        self.assertEqual(self.changed({"a": ""}, {"version.bzl": 'VERSION = "1.0.0"\n'}), ["version.bzl"])


if __name__ == "__main__":
    unittest.main()
