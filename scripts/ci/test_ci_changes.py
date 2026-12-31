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
            "crates/map/cityloom_map/BUILD.bazel",
            ".github/actions/bazel/action.yml",
        ]:
            s = select(path)
            self.assertEqual((s.rust, s.wasm, s.all, s.version), (True, True, True, not path.startswith(".github")), path)

    def test_a_change_to_the_website_selects_nothing(self) -> None:
        s = select("Documentation/site/docs/software/getting-started.md", "Documentation/site/docusaurus.config.ts")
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
            self.assertFalse(ci_changes.served(f"crates/editor/cityloom_editor/src/{name}"), name)
        self.assertTrue(ci_changes.served("crates/editor/cityloom_editor/src/lib.rs"))

    def test_the_browser_tests_are_not_deploy_inputs(self) -> None:
        for name in ["tests/e2e/BUILD.bazel", "tests/e2e/bazel-run.mjs"]:
            self.assertFalse(ci_changes.served(name), name)

    def test_no_output_of_crate_arguments(self) -> None:
        self.assertFalse(hasattr(ci_changes.Selection, "rust_parts"))
        self.assertFalse(hasattr(ci_changes.Selection, "wasm_args"))


class ChangedCrates(unittest.TestCase):
    def test_map_plugin_changes_run_the_network_and_page_tests(self) -> None:
        for folder in [
            "streets/cityloom_street_map",
            "cycling/cityloom_cycling_map",
            "transit/cityloom_transit_map",
            "editor/plugins/map",
        ]:
            with self.subTest(folder=folder):
                files = [f"crates/{folder}/src/lib.rs"]
                self.assertEqual(
                    ci_changes.changed_crates(RULES, files),
                    sorted(["map/cityloom_map", "map/cityloom_map_model", folder]),
                )

    def test_only_the_crates_whose_files_changed_are_named(self) -> None:
        files = [
            "crates/streets/cityloom_street/src/street/mod.rs",
            "crates/streets/cityloom_streetsmodel/BUILD.bazel",
            "Documentation/site/docs/software/getting-started.md",
        ]
        self.assertEqual(
            ci_changes.changed_crates(RULES, files), ["streets/cityloom_street", "streets/cityloom_streetsmodel"]
        )

    def test_a_model_crate_brings_the_slice_split_from_it(self) -> None:
        # the slice's crate holds the tests of the model's words and view-models
        files = ["crates/streets/cityloom_street_model/src/street/i18n/en.ftl", "crates/util/cityloom_util_design_model/src/lib.rs"]
        self.assertEqual(
            ci_changes.changed_crates(RULES, files),
            ["streets/cityloom_street", "streets/cityloom_street_model", "util/cityloom_util_design", "util/cityloom_util_design_model"],
        )

    def test_a_crate_whose_name_only_ends_in_model_brings_no_other(self) -> None:
        files = ["crates/streets/cityloom_streetsmodel/src/lib.rs"]
        self.assertEqual(ci_changes.changed_crates(RULES, files), ["streets/cityloom_streetsmodel"])

    def test_a_file_outside_the_crates_beside_a_crate_means_every_crate(self) -> None:
        for path in ["MODULE.bazel", "bazel/crate.bzl", "web/map.html", "scripts/ci/bazel.sh"]:
            self.assertIsNone(ci_changes.changed_crates(RULES, ["crates/streets/cityloom_street/src/lib.rs", path]), path)

    def test_a_version_bump_alone_builds_none(self) -> None:
        out = ci_changes.crate_outputs(RULES, select(), [], "pull_request")
        self.assertEqual(out["rust"], "false")

    def test_a_change_in_no_crate_builds_none(self) -> None:
        for path in ["MODULE.bazel", "bazel/crate.bzl", "web/map.html", "crates/cityloom_gone/src/lib.rs"]:
            self.assertEqual(ci_changes.changed_crates(RULES, [path]), [], path)
            out = ci_changes.crate_outputs(RULES, select(path), [path], "pull_request")
            self.assertEqual(
                out, {"rust": "false", "wasm": "false", "crates": "", "wasm_crates": "", "database": "false"}, path
            )

    def test_a_change_with_no_web_target_skips_the_wasm_check(self) -> None:
        files = ["crates/server/cityloom_worker/src/lib.rs"]
        out = ci_changes.crate_outputs(RULES, select(*files), files, "pull_request")
        self.assertEqual(out, {"rust": "true", "wasm": "false", "crates": "server/cityloom_worker", "wasm_crates": "", "database": "true"})

    def test_storage_has_both_a_web_target_and_database_tests(self) -> None:
        for path in ["crates/util/storage/src/sync/model.rs", "crates/util/storage/src/store/db.rs"]:
            out = ci_changes.crate_outputs(RULES, select(path), [path], "pull_request")
            self.assertEqual(out, {"rust": "true", "wasm": "true", "crates": "util/storage", "wasm_crates": "util/storage", "database": "true"})

    def test_a_push_names_no_crate_and_checks_the_wasm(self) -> None:
        files = ["crates/server/cityloom_worker/src/lib.rs"]
        out = ci_changes.crate_outputs(RULES, select(*files), files, "push")
        self.assertEqual(out, {"rust": "true", "wasm": "true", "crates": "", "wasm_crates": "", "database": "true"})

    def test_a_change_with_no_database_test_skips_the_integration_tests(self) -> None:
        files = ["crates/streets/cityloom_street/src/street/mod.rs"]
        out = ci_changes.crate_outputs(RULES, select(*files), files, "pull_request")
        self.assertEqual(out["database"], "false")

    def test_a_change_rust_does_not_read_runs_no_database_test(self) -> None:
        files = ["Documentation/site/docs/software/getting-started.md"]
        out = ci_changes.crate_outputs(RULES, select(*files), files, "pull_request")
        self.assertEqual(out["database"], "false")

    def test_the_wasm_check_takes_only_the_crates_with_a_web_target(self) -> None:
        self.assertEqual(ci_changes.with_web(["server/cityloom_worker", "streets/cityloom_street"]), ["streets/cityloom_street"])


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
