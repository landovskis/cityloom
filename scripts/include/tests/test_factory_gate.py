"""The software factory's red and green gates (.claude/factory/gate.py): `just test-scripts`.

The gates decide whether the test-writer's red commit and the implementer's green head may go on. These tests pin
what each gate reads from cargo's and Playwright's output, what it counts as a test file, and what it refuses. The
cargo and Playwright runs are faked; git is real, in a throwaway repository.
"""

from __future__ import annotations

import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest
from collections import defaultdict
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / ".claude" / "factory"))

import ci_changes  # noqa: E402
import gate  # noqa: E402

CARGO_LIST_BASE = """\
   Compiling cityloom_streetsmodel v0.1.0
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.2s
     Running unittests src/lib.rs (target/debug/deps/cityloom_streetsmodel-0a1b2c3d4e5f6789)
street::tests::keeps_lanes: test
street::tests::drops_empty: test

2 tests, 0 benchmarks
     Running tests/import.rs (target/debug/deps/import-89abcdef01234567)
reads_a_way: test

1 test, 0 benchmarks
   Doc-tests cityloom_streetsmodel
src/lib.rs - street::Street (line 12): test

1 test, 0 benchmarks
"""

CARGO_RUN_RED = """\
     Running unittests src/lib.rs (target/debug/deps/cityloom_streetsmodel-0a1b2c3d4e5f6789)

running 3 tests
test street::tests::keeps_lanes ... ok
test street::tests::drops_empty ... ok
test street::tests::splits_at_a_junction ... FAILED

failures:

---- street::tests::splits_at_a_junction stdout ----
thread 'street::tests::splits_at_a_junction' panicked at src/street.rs:40:9:
not yet implemented

test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out

error: test failed, to rerun pass `-p cityloom_streetsmodel --lib`
     Running tests/import.rs (target/debug/deps/import-89abcdef01234567)

running 1 test
test reads_a_way ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
   Doc-tests cityloom_streetsmodel

running 1 test
test src/lib.rs - street::Street (line 12) ... ignored

test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out
error: 1 target failed:
    `-p cityloom_streetsmodel --lib`
"""


def playwright_report(*tests: tuple[str, list[str], str]) -> dict:
    """A Playwright JSON report: each test as (file, title path, status), the path's head a describe block."""
    suites: dict[str, dict] = {}
    for file, titles, status in tests:
        top = suites.setdefault(file, {"title": file, "file": file, "specs": [], "suites": []})
        parent = top
        for title in titles[:-1]:
            child = next((s for s in parent["suites"] if s["title"] == title), None)
            if child is None:
                child = {"title": title, "file": file, "specs": [], "suites": []}
                parent["suites"].append(child)
            parent = child
        test = {"projectName": "ui", "status": status, "results": []}
        parent["specs"].append({"title": titles[-1], "file": file, "tests": [test]})
    return {"suites": list(suites.values())}


class CargoOutput(unittest.TestCase):
    def test_a_listing_names_each_test_by_its_binary(self):
        self.assertEqual(
            gate.cargo_listing(CARGO_LIST_BASE),
            {
                "cityloom_streetsmodel unittests src/lib.rs::street::tests::keeps_lanes",
                "cityloom_streetsmodel unittests src/lib.rs::street::tests::drops_empty",
                "import tests/import.rs::reads_a_way",
                "doc cityloom_streetsmodel::src/lib.rs - street::Street (line 12)",
            },
        )

    def test_a_run_gives_each_test_its_outcome(self):
        self.assertEqual(
            gate.cargo_results(CARGO_RUN_RED),
            {
                "cityloom_streetsmodel unittests src/lib.rs::street::tests::keeps_lanes": "ok",
                "cityloom_streetsmodel unittests src/lib.rs::street::tests::drops_empty": "ok",
                "cityloom_streetsmodel unittests src/lib.rs::street::tests::splits_at_a_junction": "failed",
                "import tests/import.rs::reads_a_way": "ok",
                "doc cityloom_streetsmodel::src/lib.rs - street::Street (line 12)": "ignored",
            },
        )

    def test_should_panic_and_ignore_reasons_are_not_part_of_the_name(self):
        out = (
            "     Running unittests src/lib.rs (target/debug/deps/a-0123456789abcdef)\n"
            "test x::panics - should panic ... ok\n"
            "test x::slow ... ignored, needs a database\n"
        )
        self.assertEqual(
            gate.cargo_results(out),
            {"a unittests src/lib.rs::x::panics": "ok", "a unittests src/lib.rs::x::slow": "ignored"},
        )

    def test_the_hash_of_the_binary_is_not_part_of_the_name(self):
        one = "     Running unittests src/lib.rs (target/debug/deps/a-0123456789abcdef)\nt: test\n"
        two = "     Running unittests src/lib.rs (/abs/target/debug/deps/a-fedcba9876543210)\nt: test\n"
        self.assertEqual(gate.cargo_listing(one), gate.cargo_listing(two))

    def test_a_compile_error_is_told_apart_from_a_failing_test(self):
        self.assertTrue(gate.did_not_compile(1, "error[E0425]: cannot find function `split` in this scope\n"))
        self.assertTrue(gate.did_not_compile(101, "error: could not compile `cityloom_streetsmodel` (lib test)\n"))
        self.assertFalse(gate.did_not_compile(101, CARGO_RUN_RED))
        self.assertFalse(gate.did_not_compile(0, "warning: unused variable\n"))


class PlaywrightOutput(unittest.TestCase):
    def test_each_test_is_named_by_its_file_title_path_and_project(self):
        report = playwright_report(
            ("street.spec.ts", ["Street", "adds a lane"], "expected"),
            ("street.spec.ts", ["Street", "splits", "at a junction"], "unexpected"),
            ("map.spec.ts", ["opens"], "skipped"),
        )
        self.assertEqual(
            gate.playwright_results(report),
            {
                "street.spec.ts::Street > adds a lane::ui": "expected",
                "street.spec.ts::Street > splits > at a junction::ui": "unexpected",
                "map.spec.ts::opens::ui": "skipped",
            },
        )

    def test_a_listing_has_no_outcome_but_the_same_names(self):
        report = playwright_report(("street.spec.ts", ["Street", "adds a lane"], "expected"))
        for spec in report["suites"][0]["suites"][0]["specs"]:
            for test in spec["tests"]:
                del test["status"]
        self.assertEqual(gate.playwright_results(report), {"street.spec.ts::Street > adds a lane::ui": None})


class TestFiles(unittest.TestCase):
    def test_what_only_the_test_writer_may_change(self):
        for path in [
            "crates/cityloom_street/src/street/view/tests.rs",
            "crates/cityloom_editor/src/across/mod.rs",
            "crates/cityloom_editor/src/across/sync_vm.rs",
            "crates/cityloom_sync/src/sync/testing.rs",
            "crates/streets/cityloom_streetsmodel/tests/import.rs",
            "crates/cityloom_server/tests/fixtures/a.json",
            "tests/e2e/tests/street.spec.ts",
            "tests/e2e/fixtures/plateau.osm.pbf",
            "tests/e2e/tiers.json",
            "scripts/ci/spec-map.json",
        ]:
            with self.subTest(path):
                self.assertTrue(gate.is_test_file(path))

    def test_what_the_implementer_writes(self):
        for path in [
            "crates/cityloom_street/src/street/model/mod.rs",
            "crates/cityloom_editor/Cargo.toml",
            "Cargo.lock",
            "crates/cityloom_street/src/street/i18n/en.ftl",
            "tests/e2e/helpers.ts",
            "web/app.css",
        ]:
            with self.subTest(path):
                self.assertFalse(gate.is_test_file(path))
                self.assertFalse(gate.is_guarded(path))

    def test_the_guarded_set_holds_the_tests_the_checks_and_the_factory(self):
        for path in [
            "tests/e2e/tests/street.spec.ts",
            ".github/workflows/presubmit.yml",
            "scripts/check-version.sh",
            ".claude/factory/gate.py",
            ".claude/settings.json",
            "crates/cityloom_editor/src/i18n_guard.rs",
            "crates/cityloom_editor/src/layout_guard.rs",
            "crates/cityloom_editor/src/dependency_guard.rs",
            "crates/cityloom_editor/src/guard_sources.rs",
            "crates/cityloom_editor/src/manifest_guard.rs",
            "crates/cityloom_editor/src/shared/contrast.rs",
            "crates/cityloom_shared/src/shared/contrast.rs",
            "crates/cityloom_editor/src/across/shell_page.rs",
            "crates/cityloom_sync/src/sync/testing.rs",
        ]:
            with self.subTest(path):
                self.assertTrue(gate.is_guarded(path))


class SecondEditorCrate(unittest.TestCase):
    """A second editor crate's files are guarded, and the tests flow held to them, as the first crate's are."""

    FOLDERS = ("crates/cityloom_editor", "crates/group/cityloom_records")
    CONTRAST, STORE, SYNC = (
        f"crates/group/cityloom_records/src/{name}" for name in ("shared/contrast.rs", "city/store.rs", "sync/model.rs")
    )

    def test_its_guards_are_guarded_and_its_code_is_not(self):
        with mock.patch.object(gate, "GUARDED", gate.guarded(self.FOLDERS)):
            self.assertEqual([gate.is_guarded(p) for p in (self.CONTRAST, self.STORE, self.SYNC)], [True, False, False])
            for name in ("guard_sources.rs", "manifest_guard.rs", "i18n_guard.rs"):
                self.assertTrue(gate.is_guarded(f"crates/group/cityloom_records/src/{name}"))

    def test_the_tests_flow_may_change_its_contrast_measures_alone(self):
        repo = mock.Mock()
        repo._show.side_effect = lambda rev, path: f"pub fn {rev}() {{}}\n"
        with mock.patch.object(gate, "GUARDED", gate.guarded(self.FOLDERS)), mock.patch.object(
            gate, "TESTS_FLOW_FILES", gate.tests_flow_files(self.FOLDERS)
        ):
            found = gate.Gate._only_tests(repo, "base", "head", [self.CONTRAST, self.STORE, self.SYNC])
        product = "product code changed, and only test code (#[cfg(test)]) may"
        self.assertEqual(found, [f"{self.STORE}: {product}", f"{self.SYNC}: {product}"])


class CfgTestBlocks(unittest.TestCase):
    def test_a_test_module_is_one_block_to_its_closing_brace(self):
        src = 'fn a() {}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn b() { assert_eq!(1, 1); }\n}\n\nfn c() {}\n'
        self.assertEqual(gate.cfg_test_blocks(src), ['#[cfg(test)]\nmod tests {\n    #[test]\n    fn b() { assert_eq!(1, 1); }\n}'])

    def test_a_test_only_item_ends_at_its_semicolon(self):
        src = "#[cfg(test)]\nuse crate::shared::testing::fake;\nfn a() {}\n"
        self.assertEqual(gate.cfg_test_blocks(src), ["#[cfg(test)]\nuse crate::shared::testing::fake;"])

    def test_further_attributes_belong_to_the_item(self):
        src = '#[cfg(test)]\n#[path = "x.rs"]\nmod x;\n'
        self.assertEqual(gate.cfg_test_blocks(src), ['#[cfg(test)]\n#[path = "x.rs"]\nmod x;'])

    def test_braces_in_strings_chars_and_comments_do_not_count(self):
        src = (
            "#[cfg(test)]\nmod tests {\n"
            '    const A: &str = "}";\n'
            "    const B: char = '}';\n"
            '    const C: &str = r#"}"}"#;\n'
            "    // }\n"
            "    /* } /* } */ */\n"
            "    fn life<'a>(x: &'a str) -> &'a str { x }\n"
            "}\nfn after() {}\n"
        )
        blocks = gate.cfg_test_blocks(src)
        self.assertEqual(len(blocks), 1)
        self.assertTrue(blocks[0].endswith("x }\n}"))

    def test_an_attribute_in_a_string_or_comment_is_not_one(self):
        src = 'const S: &str = "#[cfg(test)] mod x {}";\n// #[cfg(test)]\nfn a() {}\n'
        self.assertEqual(gate.cfg_test_blocks(src), [])

    def test_test_inside_all_or_any_counts(self):
        src = "#[cfg(all(test, not(target_arch = \"wasm32\")))]\nmod native { fn t() {} }\n"
        self.assertEqual(len(gate.cfg_test_blocks(src)), 1)

    def test_a_cfg_that_only_mentions_a_test_feature_does_not(self):
        for attr in ['#[cfg(feature = "test-provider")]', '#[cfg(any(feature = "test-provider"))]']:
            with self.subTest(attr):
                self.assertEqual(gate.cfg_test_blocks(attr + "\nmod fake { }\n"), [])


class JudgeRed(unittest.TestCase):
    def test_new_tests_that_fail_and_old_ones_that_pass_go_on(self):
        base = {"a", "b"}
        red = {"a": "ok", "b": "ignored", "c": "failed"}
        self.assertEqual(gate.judge_red(base, red, "Rust"), ([], ["c"]))

    def test_a_new_test_that_already_passes_is_refused(self):
        problems, _ = gate.judge_red({"a"}, {"a": "ok", "c": "ok"}, "Rust")
        self.assertEqual(problems, ["Rust: the new test c already passes: it does not prove the change"])

    def test_a_new_test_that_is_ignored_is_refused(self):
        problems, _ = gate.judge_red(set(), {"c": "ignored"}, "Rust")
        self.assertEqual(problems, ["Rust: the new test c is ignored or skipped"])

    def test_an_old_test_that_now_fails_is_refused(self):
        problems, _ = gate.judge_red({"a"}, {"a": "failed", "c": "failed"}, "Rust")
        self.assertEqual(problems, ["Rust: the existing test a fails"])

    def test_a_removed_test_is_refused(self):
        problems, _ = gate.judge_red({"a", "gone"}, {"a": "ok", "c": "failed"}, "Rust")
        self.assertEqual(problems, ["Rust: the test gone is gone"])

    def test_playwright_outcomes_read_the_same(self):
        red = {"s::old::ui": "expected", "s::new::ui": "unexpected", "s::skip::ui": "skipped"}
        self.assertEqual(gate.judge_red({"s::old::ui", "s::skip::ui"}, red, "Playwright"), ([], ["s::new::ui"]))


def identified() -> dict[str, str]:
    """The environment with a name and email for git: CI's runner has none of its own, so a merge would stop there."""
    return dict(
        os.environ,
        GIT_AUTHOR_NAME="t",
        GIT_AUTHOR_EMAIL="t@example.invalid",
        GIT_COMMITTER_NAME="t",
        GIT_COMMITTER_EMAIL="t@example.invalid",
    )


def git(cwd: Path, *args: str) -> str:
    done = subprocess.run(["git", *args], cwd=cwd, env=identified(), check=True, capture_output=True, text=True)
    return done.stdout.strip()


def commit(cwd: Path, files: dict[str, str], message: str) -> str:
    for name, text in files.items():
        path = cwd / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    git(cwd, "add", "-A")
    git(cwd, "commit", "-q", "-m", message)
    return git(cwd, "rev-parse", "HEAD")


class RunbookRedComparison(unittest.TestCase):
    """factory-build R5 holds a rewritten red commit's tests against the old red commit's by a shell block that reads two
    of the red gate's reports. These run that block, as the runbook has it, on reports gate.py writes for tests it names
    from cargo's output: a change to the report's line or to a doctest's line number that the block does not follow
    fails here."""

    RUNBOOK = ROOT / ".claude" / "skills" / "factory-build" / "SKILL.md"
    SHELLS = [["/bin/bash", "--norc"]] + ([[shutil.which("zsh"), "-f"]] if shutil.which("zsh") else [])
    PLAIN = ("splits_at_a_junction", "keeps_lanes")
    # A doctest as a run names it: its item, and what follows the line number.
    DOCTESTS = (("street::Street", ""), ("street::Lane", " - compile"), ("street::Zone", " - compile fail"))

    def names(self, plain: tuple, doctests: tuple, first_line: int) -> list:
        """The new tests the red gate lists for a run in which these fail, the doctests from `first_line` on."""
        out = "     Running unittests src/lib.rs (target/debug/deps/m-0123456789abcdef)\n"
        out += "".join(f"test street::tests::{name} ... FAILED\n" for name in plain)
        out += "   Doc-tests m\n"
        for at, (item, how) in enumerate(doctests):
            out += f"test src/lib.rs - {item} (line {first_line + 7 * at}){how} ... FAILED\n"
        return gate.judge_red(set(), gate.cargo_results(out), "Rust")[1]

    def report(self, new_tests: list, problems: tuple = ()) -> str:
        return gate.Report("red", problems=list(problems), new_tests=new_tests).text() + "\n"

    def compare(self, old: str | None, new: str | None) -> list:
        """The lines the runbook's block prints for these two reports (None: no such file), the same in every shell."""
        blocks = re.findall(r"^ *```sh\n(.*?)^ *```$", self.RUNBOOK.read_text(encoding="utf-8"), re.M | re.S)
        found = [block for block in blocks if "names()" in block]
        self.assertEqual(len(found), 1, "factory-build has one block that compares the red reports")
        with tempfile.TemporaryDirectory() as folder:
            script = textwrap.dedent(found[0])
            for place, text in (("<old report>", old), ("<new report>", new)):
                self.assertIn(place, script)
                path = Path(folder) / place.strip("<>").replace(" ", "-")
                if text is not None:
                    path.write_text(text, encoding="utf-8")
                script = script.replace(place, str(path))
            printed = {}
            for shell in self.SHELLS:
                done = subprocess.run([*shell, "-c", script], capture_output=True, text=True, cwd=folder)
                printed[shell[0]] = done.stdout.splitlines()
        first = printed[self.SHELLS[0][0]]
        for shell, lines in printed.items():
            self.assertEqual(lines, first, shell)
        return first

    def test_the_same_tests_are_compared_wherever_a_doctests_lines_are(self) -> None:
        old, new = self.names(self.PLAIN, self.DOCTESTS, 12), self.names(self.PLAIN, self.DOCTESTS, 340)
        self.assertEqual(len(old), len(self.PLAIN) + len(self.DOCTESTS))
        self.assertNotEqual(old, new)
        self.assertEqual(self.compare(self.report(old), self.report(new)), ["compared"])

    def test_a_test_the_new_report_does_not_list_is_named_as_gate_py_names_it_without_its_line(self) -> None:
        old = self.names(self.PLAIN, self.DOCTESTS, 12)
        for name in old:
            with self.subTest(name=name):
                same = gate._same_test(name)
                # gate.py reads a line number in every doctest's name, so the block has one to take out too.
                self.assertEqual(same != name, name.startswith("doc "))
                rest = [other for other in old if other != name]
                self.assertEqual(self.compare(self.report(old), self.report(rest)), [same, "compared"])

    def test_a_new_report_that_lists_nothing_names_every_old_test(self) -> None:
        old = self.names(self.PLAIN, self.DOCTESTS, 12)
        printed = self.compare(self.report(old), self.report([]))
        self.assertEqual(printed, [*sorted(map(gate._same_test, old)), "compared"])

    def test_an_old_report_no_test_is_read_from_is_not_compared(self) -> None:
        new = self.report(self.names(self.PLAIN, self.DOCTESTS, 12))
        for what, old in (
            ("it lists none", self.report([])),
            ("its lines have another form", new.replace("  new test: ", "  added test: ")),
        ):
            with self.subTest(what):
                self.assertEqual(self.compare(old, new), ["not compared"])

    def test_a_report_that_did_not_pass_or_is_not_there_is_not_compared(self) -> None:
        passed = self.report(self.names(self.PLAIN, (), 1))
        failed = self.report(self.names(self.PLAIN, (), 1), ("Rust: the test x is gone",))
        for what, old, new in (("old", failed, passed), ("new", passed, failed), ("no old", None, passed), ("no new", passed, None)):
            with self.subTest(what):
                self.assertEqual(self.compare(old, new), ["not compared"])


class FakeRunner:
    """Answers cargo and Playwright by the commit checked out, records every command, runs git for real."""

    def __init__(self, repo: Path, listings: dict[str, str], runs: dict[str, tuple[int, str]], playwright=None, ignored=None):
        self.repo = repo
        self.listings = listings
        self.ignored = ignored or {}  # what `--list --ignored` names, by commit; none unless said
        self.listed_at: list[str] = []
        self.runs = runs
        self.playwright = playwright or {}
        self.commands: list[tuple[str, ...]] = []
        self.envs: list[dict] = []

    def __call__(self, cmd, cwd, env=None):
        self.commands.append(tuple(cmd))
        self.envs.append(env or {})
        head = git(self.repo, "rev-parse", "HEAD")
        if cmd[:2] == ["cargo", "test"]:
            if "--ignored" in cmd:
                return 0, self.ignored.get(head, "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\n")
            if "--list" in cmd:
                self.listed_at.append(head)
                return 0, self.listings[head]
            return self.runs[head]
        if cmd[:3] == ["npx", "playwright", "test"]:
            report = self.playwright[(head, "--list" in cmd)]
            Path(env["PLAYWRIGHT_JSON_OUTPUT_FILE"]).write_text(json.dumps(report), encoding="utf-8")
            failed = any(s == "unexpected" for s in gate.playwright_results(report).values())
            return (1 if failed else 0), ""
        return 0, ""


class Gates(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name)
        git(self.repo, "init", "-q", "-b", "work")
        self.base = commit(
            self.repo,
            {
                "crates/m/src/street.rs": "pub fn keep() {}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn keeps() {}\n}\n",
                "crates/m/Cargo.toml": '[package]\nname = "m"\nversion = "0.1.0"\n',
            },
            "base",
        )
        os.environ.setdefault("DATABASE_URL", "postgres://unused")

    def tearDown(self):
        self.tmp.cleanup()

    def red_commit(self, extra: dict[str, str] | None = None) -> str:
        files = {
            "crates/m/src/street.rs": (
                "pub fn keep() {}\npub fn split() -> usize { todo!() }\n\n#[cfg(test)]\nmod tests {\n"
                "    #[test]\n    fn keeps() {}\n    #[test]\n    fn splits() { assert_eq!(super::split(), 2); }\n}\n"
            )
        }
        files.update(extra or {})
        return commit(self.repo, files, "Red: splits\n\nFactory-Red: CLM-1")

    def test_the_red_gate_passes_a_red_commit_whose_new_test_fails(self):
        red = self.red_commit()
        runner = FakeRunner(
            self.repo,
            listings={self.base: "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\ntests::keeps: test\n"},
            runs={
                red: (
                    101,
                    "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\n"
                    "test tests::keeps ... ok\ntest tests::splits ... FAILED\n",
                )
            },
        )
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, [])
        self.assertEqual(report.new_tests, ["m unittests src/lib.rs::tests::splits"])
        # It lists the tests at the base, comes back to the branch it started on, and leaves no change behind.
        self.assertEqual(git(self.repo, "rev-parse", "--abbrev-ref", "HEAD"), "work")
        self.assertEqual(git(self.repo, "status", "--porcelain"), "")
        self.assertIn(tuple(gate.WASM_BUILD), runner.commands)

    def test_the_red_gate_refuses_a_red_commit_that_does_not_compile(self):
        red = self.red_commit()
        runner = FakeRunner(
            self.repo,
            listings={self.base: "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\ntests::keeps: test\n"},
            runs={red: (101, "error[E0425]: cannot find function `split`\nerror: could not compile `m` (lib test)\n")},
        )
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, ["Rust: the tests do not compile at the red commit: add the new API as signatures with todo!() bodies"])

    def test_the_red_gate_refuses_a_commit_with_no_new_test(self):
        red = commit(self.repo, {"crates/m/src/other.rs": "pub fn x() {}\n"}, "Red: nothing")
        runner = FakeRunner(
            self.repo,
            listings={self.base: "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\ntests::keeps: test\n"},
            runs={red: (0, "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\ntest tests::keeps ... ok\n")},
        )
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, ["the red commit adds no test"])

    def test_the_red_gate_refuses_a_dirty_worktree(self):
        self.red_commit()
        (self.repo / "loose.rs").write_text("x", encoding="utf-8")
        g = gate.Gate(self.repo, FakeRunner(self.repo, {}, {}))
        with self.assertRaises(gate.Refused):
            g.red(self.base)

    def test_the_red_gate_runs_the_specs_with_new_browser_tests(self):
        red = self.red_commit({"tests/e2e/tests/street.spec.ts": "// a new test\n"})
        listing = "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\ntests::keeps: test\n"
        runner = FakeRunner(
            self.repo,
            listings={self.base: listing},
            runs={red: (101, "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\ntest tests::keeps ... ok\ntest tests::splits ... FAILED\n")},
            playwright={
                (self.base, True): playwright_report(("street.spec.ts", ["adds a lane"], "expected")),
                (red, True): playwright_report(("street.spec.ts", ["adds a lane"], "expected"), ("street.spec.ts", ["splits"], "expected")),
                (red, False): playwright_report(("street.spec.ts", ["adds a lane"], "expected"), ("street.spec.ts", ["splits"], "unexpected")),
            },
        )
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, [])
        self.assertIn("street.spec.ts::splits::ui", report.new_tests)
        self.assertIn(("npx", "playwright", "test", "tests/street.spec.ts", "--reporter=json"), runner.commands)

    BASE_SPECS = (
        ("street.spec.ts", ["adds a lane"], "expected"),
        ("street.spec.ts", ["drops a lane"], "expected"),
        ("map.spec.ts", ["opens the city"], "expected"),
        ("map.spec.ts", ["zooms"], "expected"),
        ("home.spec.ts", ["lists the projects"], "expected"),
    )

    def browser_red_runner(self, red: str, red_listing: tuple | dict, red_run: tuple) -> FakeRunner:
        """A base with three specs; the red commit's listing (tests, or a whole report) and the run the gate asks for."""
        listing = "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\ntests::keeps: test\n"
        return FakeRunner(
            self.repo,
            listings={self.base: listing},
            runs={red: (101, "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\ntest tests::keeps ... ok\ntest tests::splits ... FAILED\n")},
            playwright={
                (self.base, True): playwright_report(*self.BASE_SPECS),
                (red, True): red_listing if isinstance(red_listing, dict) else playwright_report(*red_listing),
                (red, False): playwright_report(*red_run),
            },
        )

    def test_the_red_gate_runs_every_spec_when_a_shared_helper_changed(self):
        red = self.red_commit({"tests/e2e/tests/street.spec.ts": "// a new test\n", "tests/e2e/tests/fixtures.ts": "// a changed helper\n"})
        splits = ("street.spec.ts", ["splits"], "unexpected")
        broken = ("home.spec.ts", ["lists the projects"], "unexpected")
        runner = self.browser_red_runner(
            red,
            red_listing=self.BASE_SPECS + (("street.spec.ts", ["splits"], "expected"),),
            red_run=self.BASE_SPECS[:4] + (broken, splits),
        )
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, ["Playwright: the existing test home.spec.ts::lists the projects::ui fails"])
        self.assertEqual(self.playwright_runs(runner), [("npx", "playwright", "test", "--reporter=json")])

    def test_the_red_gate_checks_the_browser_tests_when_only_a_helper_changed(self):
        red = self.red_commit({"tests/e2e/tests/fixtures.ts": "// a changed helper\n"})
        broken = ("home.spec.ts", ["lists the projects"], "unexpected")
        runner = self.browser_red_runner(red, red_listing=self.BASE_SPECS, red_run=self.BASE_SPECS[:4] + (broken,))
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, ["Playwright: the existing test home.spec.ts::lists the projects::ui fails"])

    def test_the_red_gate_says_a_spec_does_not_load_instead_of_naming_its_tests_gone(self):
        red = self.red_commit({"tests/e2e/tests/street.spec.ts": "// a new test\n", "tests/e2e/tests/map.spec.ts": "// a bad import\n"})
        # One file that does not load empties Playwright's whole listing (1.65): no suite, only the error.
        listing = {
            "suites": [],
            "errors": [
                {
                    "message": "Error: Cannot find module './missing'\n\n   at map.spec.ts:3",
                    "location": {"file": str(self.repo / "tests/e2e/tests/map.spec.ts"), "line": 3, "column": 1},
                }
            ],
        }
        runner = self.browser_red_runner(red, red_listing=listing, red_run=())
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, ["Playwright: map.spec.ts does not load: Error: Cannot find module './missing'"])
        self.assertEqual(self.playwright_runs(runner), [])

    def test_a_shared_file_renamed_to_a_note_still_runs_every_spec(self):
        self.base = commit(self.repo, {"tests/e2e/fixtures/plateau.osm": "<osm/>\n"}, "a fixture")
        git(self.repo, "mv", "tests/e2e/fixtures/plateau.osm", "tests/e2e/fixtures/plateau.md")
        red = self.red_commit({"tests/e2e/tests/street.spec.ts": "// a new test\n"})
        splits = ("street.spec.ts", ["splits"], "unexpected")
        runner = self.browser_red_runner(
            red,
            red_listing=self.BASE_SPECS + (("street.spec.ts", ["splits"], "expected"),),
            red_run=self.BASE_SPECS + (splits,),
        )
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, [])
        self.assertEqual(self.playwright_runs(runner), [("npx", "playwright", "test", "--reporter=json")])

    def test_a_new_spec_listed_in_the_tiers_runs_alone(self):
        red = self.red_commit({"tests/e2e/tests/split.spec.ts": "// a new spec\n", "tests/e2e/tiers.json": "{}\n", "tests/e2e/CLAUDE.md": "notes\n"})
        runner = self.browser_red_runner(
            red,
            red_listing=self.BASE_SPECS + (("split.spec.ts", ["splits"], "expected"),),
            red_run=(("split.spec.ts", ["splits"], "unexpected"),),
        )
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, [])
        self.assertEqual(self.playwright_runs(runner), [("npx", "playwright", "test", "tests/split.spec.ts", "--reporter=json")])

    def playwright_runs(self, runner: FakeRunner) -> list[tuple[str, ...]]:
        return [c for c in runner.commands if c[:3] == ("npx", "playwright", "test") and "--list" not in c]

    def test_the_red_gate_does_not_count_the_tests_of_specs_it_did_not_run_as_gone(self):
        red = self.red_commit({"tests/e2e/tests/street.spec.ts": "// a new test\n"})
        splits = ("street.spec.ts", ["splits"], "expected")
        runner = self.browser_red_runner(
            red,
            red_listing=self.BASE_SPECS + (splits,),
            red_run=self.BASE_SPECS[:2] + (("street.spec.ts", ["splits"], "unexpected"),),
        )
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, [])
        self.assertIn("street.spec.ts::splits::ui", report.new_tests)
        self.assertEqual(self.playwright_runs(runner), [("npx", "playwright", "test", "tests/street.spec.ts", "--reporter=json")])

    def test_the_red_gate_still_refuses_a_test_gone_from_a_spec_it_ran(self):
        red = self.red_commit({"tests/e2e/tests/street.spec.ts": "// a new test\n"})
        splits = ("street.spec.ts", ["splits"], "unexpected")
        runner = self.browser_red_runner(
            red,
            red_listing=(self.BASE_SPECS[0], splits) + self.BASE_SPECS[2:],
            red_run=(self.BASE_SPECS[0], splits),
        )
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, ["Playwright: the test street.spec.ts::drops a lane::ui is gone"])

    def test_the_red_gate_refuses_a_test_gone_from_a_changed_spec_with_no_new_test(self):
        red = self.red_commit({"tests/e2e/tests/street.spec.ts": "// a new test\n", "tests/e2e/tests/map.spec.ts": "// one test fewer\n"})
        splits = ("street.spec.ts", ["splits"], "unexpected")
        runner = self.browser_red_runner(
            red,
            red_listing=self.BASE_SPECS[:3] + (self.BASE_SPECS[4], splits),
            red_run=self.BASE_SPECS[:3] + (splits,),
        )
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, ["Playwright: the test map.spec.ts::zooms::ui is gone"])

    def test_the_red_gate_refuses_a_spec_deleted_whole(self):
        red = self.red_commit({"tests/e2e/tests/street.spec.ts": "// a new test\n"})
        splits = ("street.spec.ts", ["splits"], "unexpected")
        runner = self.browser_red_runner(
            red,
            red_listing=self.BASE_SPECS[:2] + (self.BASE_SPECS[4], splits),
            red_run=self.BASE_SPECS[:2] + (splits,),
        )
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(
            report.problems,
            ["Playwright: the test map.spec.ts::opens the city::ui is gone", "Playwright: the test map.spec.ts::zooms::ui is gone"],
        )
        # A spec that has no test left is not run.
        self.assertEqual(self.playwright_runs(runner), [("npx", "playwright", "test", "tests/street.spec.ts", "--reporter=json")])

    def test_the_red_gate_runs_a_changed_spec_and_refuses_an_old_test_that_now_fails(self):
        red = self.red_commit({"tests/e2e/tests/street.spec.ts": "// a new test\n", "tests/e2e/tests/map.spec.ts": "// a broken test\n"})
        splits = ("street.spec.ts", ["splits"], "unexpected")
        runner = self.browser_red_runner(
            red,
            red_listing=self.BASE_SPECS + (splits,),
            red_run=self.BASE_SPECS[:2] + (("map.spec.ts", ["opens the city"], "unexpected"), self.BASE_SPECS[3], splits),
        )
        report = gate.Gate(self.repo, runner).red(self.base)
        self.assertEqual(report.problems, ["Playwright: the existing test map.spec.ts::opens the city::ui fails"])
        self.assertEqual(
            self.playwright_runs(runner),
            [("npx", "playwright", "test", "tests/map.spec.ts", "tests/street.spec.ts", "--reporter=json")],
        )

    def green_setup(self):
        red = self.red_commit()
        green = commit(self.repo, {"crates/m/src/street.rs": (self.repo / "crates/m/src/street.rs").read_text().replace("todo!()", "2")}, "Split")
        return red, green

    def passing_runner(self, *heads: str) -> FakeRunner:
        out = "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\ntest tests::keeps ... ok\ntest tests::splits ... ok\n"
        return FakeRunner(self.repo, defaultdict(lambda: RED_LISTING), {h: (0, out) for h in heads})

    def test_the_green_gate_passes_when_every_test_passes_and_no_test_changed(self):
        red, green = self.green_setup()
        runner = self.passing_runner(green)
        report = gate.Gate(self.repo, runner).green(self.base, red)
        self.assertEqual(report.problems, [])
        # Green is built as CI builds it: warnings are errors.
        cargo_envs = [e for c, e in zip(runner.commands, runner.envs) if c[0] == "cargo" and "--list" not in c]
        self.assertTrue(cargo_envs and all(e.get("RUSTFLAGS") == "-D warnings" for e in cargo_envs))
        self.assertIn(("just", "format-check"), runner.commands)
        self.assertIn(("scripts/check-version.sh", "--unchanged", self.base), runner.commands)

    def test_the_green_report_names_each_new_test_that_passes(self):
        # The evidence check looks for each new test in both reports: failing in the red one, passing in the green one.
        red, green = self.green_setup()
        report = gate.Gate(self.repo, self.passing_runner(green)).green(self.base, red)
        self.assertEqual(report.passing, ["m unittests src/lib.rs::tests::splits"])
        self.assertEqual(report.text(), "PASS green gate\n  passes: m unittests src/lib.rs::tests::splits")

    def test_the_green_report_names_no_new_test_that_fails_or_is_ignored(self):
        for outcome in ("FAILED", "ignored"):
            with self.subTest(outcome):
                git(self.repo, "reset", "-q", "--hard", self.base)
                report = self.green_report(f"test tests::keeps ... ok\ntest tests::splits ... {outcome}\n")
                self.assertEqual(report.passing, [])
                self.assertNotEqual(report.problems, [])

    def test_the_green_report_names_the_browser_tests_that_pass(self):
        red = self.red_commit({"tests/e2e/tests/street.spec.ts": "test('splits', () => {});\n"})
        code = (self.repo / "crates/m/src/street.rs").read_text().replace("todo!()", "2")
        green = commit(self.repo, {"crates/m/src/street.rs": code}, "Split")
        runner = self.passing_runner(green)
        for status, passing in (("expected", ["street.spec.ts::splits::ui"]), ("skipped", []), ("unexpected", [])):
            with self.subTest(status):
                runner.playwright = {(green, False): playwright_report(("street.spec.ts", ["splits"], status))}
                report = gate.Gate(self.repo, runner).green(self.base, red)
                self.assertEqual(report.passing, ["m unittests src/lib.rs::tests::splits", *passing])

    def test_the_green_gate_refuses_a_change_to_a_test_block(self):
        red, _ = self.green_setup()
        path = self.repo / "crates/m/src/street.rs"
        head = commit(self.repo, {"crates/m/src/street.rs": path.read_text().replace("assert_eq!(super::split(), 2)", "assert!(true)")}, "Loosen")
        report = gate.Gate(self.repo, self.passing_runner(head)).green(self.base, red)
        self.assertEqual(report.problems, ["crates/m/src/street.rs: a #[cfg(test)] block changed since the red commit"])

    def test_the_green_gate_refuses_a_change_to_a_guarded_file(self):
        red, _ = self.green_setup()
        head = commit(self.repo, {"tests/e2e/tiers.json": "{}\n", ".github/workflows/x.yml": "on: push\n"}, "Touch")
        report = gate.Gate(self.repo, self.passing_runner(head)).green(self.base, red)
        self.assertEqual(
            report.problems,
            [
                ".github/workflows/x.yml: changed since the red commit, and only the test-writer may change it",
                "tests/e2e/tiers.json: changed since the red commit, and only the test-writer may change it",
            ],
        )

    def test_the_green_gate_refuses_a_change_to_the_dependency_guards_tables(self):
        # The tables are outside the guard's #[cfg(test)] block, so only its place in the guarded set protects them.
        guard = "crates/cityloom_editor/src/dependency_guard.rs"
        for table in ("ALLOWED", "EXCEPTIONS"):
            with self.subTest(table):
                red = self.red_commit({guard: f"const {table}: &[Entry] = &[];\n"})
                head = commit(self.repo, {guard: f"const {table}: &[Entry] = &[ENTRY];\n"}, "Allow")
                report = gate.Gate(self.repo, self.passing_runner(head)).green(self.base, red)
                self.assertEqual(report.problems, [f"{guard}: changed since the red commit, and only the test-writer may change it"])

    def test_the_green_gate_refuses_a_failing_test(self):
        red, green = self.green_setup()
        out = "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\ntest tests::keeps ... ok\ntest tests::splits ... FAILED\n"
        runner = FakeRunner(self.repo, {red: RED_LISTING}, {green: (101, out)})
        report = gate.Gate(self.repo, runner).green(self.base, red)
        self.assertEqual(report.problems, ["Rust: m unittests src/lib.rs::tests::splits fails"])

    # ---- listing another commit leaves the worktree as it was -------------------------------------------------------

    LOCK = "Cargo.lock"

    def rewriting_lock_on_listing(self, runner: FakeRunner, seen: list[str]):
        """As cargo does with a stale lock: a listing rewrites it. `seen` gets the lock each full test run finds."""

        def run(cmd, cwd, env=None):
            if "--list" in cmd:
                (self.repo / self.LOCK).write_text("rewritten by cargo\n", encoding="utf-8")
            elif cmd[:2] == ["cargo", "test"]:
                seen.append((self.repo / self.LOCK).read_text(encoding="utf-8"))
            return runner(cmd, cwd, env)

        return run

    def assert_back_and_clean(self, head: str) -> None:
        self.assertEqual(git(self.repo, "rev-parse", "--abbrev-ref", "HEAD"), "work")
        self.assertEqual(git(self.repo, "rev-parse", "HEAD"), head)
        self.assertEqual(git(self.repo, "status", "--porcelain", "--untracked-files=all"), "")

    def test_a_lock_the_red_listing_rewrites_does_not_keep_green_from_coming_back(self):
        cases = {"the head's lock differs": "the head's\n", "the head's lock is the same": "the red commit's\n"}
        for case, lock in cases.items():
            with self.subTest(case):
                git(self.repo, "reset", "-q", "--hard", self.base)
                red = self.red_commit({self.LOCK: "the red commit's\n"})
                code = (self.repo / "crates/m/src/street.rs").read_text().replace("todo!()", "2")
                green = commit(self.repo, {"crates/m/src/street.rs": code, self.LOCK: lock}, "Split")
                seen: list[str] = []
                runner = self.rewriting_lock_on_listing(self.passing_runner(green), seen)
                report = gate.Gate(self.repo, runner).green(self.base, red)
                self.assertEqual(report.problems, [])
                self.assertEqual(seen, [lock])  # the head is run with its own lock
                self.assert_back_and_clean(green)

    def test_a_lock_the_base_listing_rewrites_does_not_keep_red_from_coming_back(self):
        for case, lock in {"differs": "the red commit's\n", "is the same": "the base's\n"}.items():
            with self.subTest(case):
                git(self.repo, "reset", "-q", "--hard", self.base)
                base = commit(self.repo, {self.LOCK: "the base's\n"}, "a lock")
                red = self.red_commit({self.LOCK: lock})
                run = "test tests::keeps ... ok\ntest tests::splits ... FAILED\n"
                seen: list[str] = []
                runner = self.rewriting_lock_on_listing(
                    FakeRunner(self.repo, {base: RUNNING + "tests::keeps: test\n"}, {red: (101, RUNNING + run)}), seen
                )
                report = gate.Gate(self.repo, runner).red(base)
                self.assertEqual(report.problems, [])
                self.assertEqual(seen, [lock])
                self.assert_back_and_clean(red)

    def test_a_lock_rewritten_before_the_listing_does_not_stop_it(self):
        # The browser's build runs before the other commit is checked out, and cargo is what builds it.
        base = commit(self.repo, {self.LOCK: "the base's\n"}, "a lock")
        head = commit(self.repo, {self.LOCK: "the head's\n"}, "another")
        g = gate.Gate(self.repo)
        (self.repo / self.LOCK).write_text("rewritten by cargo\n", encoding="utf-8")
        with g._checked_out(base):
            self.assertEqual((self.repo / self.LOCK).read_text(encoding="utf-8"), "the base's\n")
        self.assert_back_and_clean(head)

    def test_a_worktree_that_cannot_be_put_back_as_it_was_is_refused(self):
        head = git(self.repo, "rev-parse", "HEAD")
        later = commit(self.repo, {"crates/m/src/x.rs": "\n"}, "later")
        g = gate.Gate(self.repo)
        index_lock = self.repo / ".git" / "index.lock"
        checked_out = g._checked_out(head)
        with self.assertRaisesRegex(gate.Refused, "could not be put back"):
            with checked_out:
                index_lock.write_text("", encoding="utf-8")
        index_lock.unlink()
        git(self.repo, "checkout", "-q", "-f", "work")
        checked_out = g._checked_out(head)
        with self.assertRaisesRegex(gate.Refused, "left changes"):
            with checked_out:
                (self.repo / "made.txt").write_text("x", encoding="utf-8")
        self.assertEqual(git(self.repo, "rev-parse", "HEAD"), later)
        (self.repo / "made.txt").unlink()
        checked_out = g._checked_out("no-such-rev")
        with self.assertRaisesRegex(gate.Refused, "cannot check out"):
            with checked_out:
                pass

    # ---- red: no test of the base is newly ignored ----------------------------------------------------------------

    def red_report(self, listing: str, results: str, ignored: str = ""):
        red = self.red_commit()
        runner = FakeRunner(
            self.repo,
            {self.base: RUNNING + listing},
            {red: (101, RUNNING + results)},
            ignored={self.base: RUNNING + ignored},
        )
        return gate.Gate(self.repo, runner).red(self.base)

    def test_the_red_gate_refuses_a_test_of_the_base_it_finds_ignored(self):
        # As a top-level #[test] given an #[ignore] that its text does not show.
        report = self.red_report("keeps: test\n", "test keeps ... ignored\ntest tests::splits ... FAILED\n")
        self.assertEqual(report.problems, ["Rust: the test m unittests src/lib.rs::keeps is ignored"])

    def test_the_red_gate_refuses_a_doctest_newly_ignored(self):
        doc = "   Doc-tests m\n"
        report = self.red_report(
            "tests::keeps: test\n" + doc + "src/lib.rs - S (line 3): test\n",
            "test tests::keeps ... ok\ntest tests::splits ... FAILED\n" + doc + "test src/lib.rs - S (line 3) ... ignored\n",
        )
        self.assertEqual(report.problems, ["Rust: the test doc m::src/lib.rs - S is ignored"])

    def test_a_test_ignored_at_the_base_may_stay_so_in_the_red_commit(self):
        report = self.red_report(
            "tests::keeps: test\n",
            "test tests::keeps ... ignored, slow\ntest tests::splits ... FAILED\n",
            ignored="tests::keeps: test\n",
        )
        self.assertEqual(report.problems, [])

    def test_the_red_gate_refuses_to_judge_without_the_bases_listings(self):
        red = self.red_commit()
        for failing in ("--list", "--ignored"):
            with self.subTest(failing):
                plain = FakeRunner(self.repo, {self.base: RED_LISTING}, {red: (101, RUNNING)})

                def listing_that_fails(cmd, cwd, env=None):
                    code, out = plain(cmd, cwd, env)
                    return (101, "error: could not compile `m`\n") if cmd[-1] == failing else (code, out)

                judge = gate.Gate(self.repo, listing_that_fails)
                with self.assertRaisesRegex(gate.Refused, "list the tests"):
                    judge.red(self.base)
                self.assert_back_and_clean(red)

    # ---- green: every test of the red commit is still there, whatever the text says ---------------------------------

    def green_report(self, results: str, listing: str | None = None, ignored: str | None = None):
        """The green gate where the red commit lists `listing` (`ignored` of them ignored) and the head runs `results`."""
        red, green = self.green_setup()
        runner = FakeRunner(
            self.repo,
            {red: listing or RED_LISTING},
            {green: (0, RUNNING + results)},
            ignored={red: RUNNING + (ignored or "")},
        )
        report = gate.Gate(self.repo, runner).green(self.base, red)
        self.assertEqual(runner.listed_at, [red])
        self.assertEqual(git(self.repo, "rev-parse", "--abbrev-ref", "HEAD"), "work")
        self.assertEqual(git(self.repo, "rev-parse", "HEAD"), green)
        return report

    def test_the_green_gate_refuses_a_test_of_the_red_commit_that_is_gone(self):
        # As wrapped in a module that is never built: its text is as it was, and nothing runs it.
        report = self.green_report("test tests::splits ... ok\n")
        self.assertEqual(report.problems, ["Rust: the test m unittests src/lib.rs::tests::keeps is gone"])

    def test_the_green_gate_refuses_a_file_of_tests_no_longer_in_the_build(self):
        # As with its `mod` line removed from the parent: none of the file's tests is in the run.
        report = self.green_report("")
        self.assertEqual(
            report.problems,
            [
                "Rust: the test m unittests src/lib.rs::tests::keeps is gone",
                "Rust: the test m unittests src/lib.rs::tests::splits is gone",
            ],
        )

    def test_the_green_gate_refuses_a_test_ignored_since_the_red_commit(self):
        report = self.green_report("test tests::keeps ... ignored\ntest tests::splits ... ok\n")
        self.assertEqual(report.problems, ["Rust: the test m unittests src/lib.rs::tests::keeps is ignored"])

    def test_a_test_ignored_at_the_red_commit_may_stay_so(self):
        report = self.green_report(
            "test tests::keeps ... ignored, slow\ntest tests::splits ... ok\n", ignored="tests::keeps: test\n"
        )
        self.assertEqual(report.problems, [])

    def test_a_doctest_is_the_same_wherever_its_lines_are(self):
        # `--list` names a doctest by its line and no more; a run adds how it is built. Both move with the code.
        doc = "   Doc-tests m\n"
        listing = RED_LISTING + doc + "src/lib.rs - S (line 3): test\nsrc/lib.rs - S (line 9): test\n"
        kept = "test tests::keeps ... ok\ntest tests::splits ... ok\n" + doc
        report = self.green_report(
            kept + "test src/lib.rs - S (line 5) - compile fail ... ok\ntest src/lib.rs - S (line 11) - compile ... ok\n", listing
        )
        self.assertEqual(report.problems, [])

    def test_the_green_gate_refuses_a_doctest_that_is_one_fewer(self):
        doc = "   Doc-tests m\n"
        listing = RED_LISTING + doc + "src/lib.rs - S (line 3): test\nsrc/lib.rs - S (line 9): test\n"
        kept = "test tests::keeps ... ok\ntest tests::splits ... ok\n" + doc
        report = self.green_report(kept + "test src/lib.rs - S (line 5) ... ok\n", listing)
        self.assertEqual(report.problems, ["Rust: the test doc m::src/lib.rs - S is gone"])

    def test_the_green_gate_refuses_to_judge_without_the_red_commits_listing(self):
        red, green = self.green_setup()
        cases = {"fails": (101, "error: could not compile `m`\n"), "names no test": (0, RUNNING)}
        for case, answer in cases.items():
            for failing in ("--list", "--ignored"):
                if case == "names no test" and failing == "--ignored":
                    continue  # none ignored is the usual answer
                with self.subTest((case, failing)):
                    plain = self.passing_runner(green)

                    def listing_that(cmd, cwd, env=None):
                        code, out = plain(cmd, cwd, env)
                        return answer if cmd[-1] == failing else (code, out)

                    judge = gate.Gate(self.repo, listing_that)
                    with self.assertRaisesRegex(gate.Refused, "list the tests"):
                        judge.green(self.base, red)
                    self.assertEqual(git(self.repo, "rev-parse", "--abbrev-ref", "HEAD"), "work")

    def test_a_missing_tool_is_the_environment_not_the_change(self):
        red, green = self.green_setup()
        runner = self.passing_runner(green)
        plain = runner.__call__

        def missing_prettier(cmd, cwd, env=None):
            code, out = plain(cmd, cwd, env)
            return (127, "sh: prettier: command not found") if cmd == ["just", "format-check"] else (code, out)

        g = gate.Gate(self.repo, missing_prettier)
        with self.assertRaises(gate.Refused) as caught:
            g.green(self.base, red)
        self.assertIn("just setup", str(caught.exception))

    def test_the_green_gate_refuses_a_red_commit_that_is_not_in_the_history(self):
        red, _ = self.green_setup()
        git(self.repo, "checkout", "-q", "-b", "other", self.base)
        commit(self.repo, {"crates/m/src/x.rs": "\n"}, "Elsewhere")
        g = gate.Gate(self.repo, self.passing_runner())
        with self.assertRaises(gate.Refused):
            g.green(self.base, red)

    def test_the_green_gate_refuses_the_red_commit_itself(self):
        red = self.red_commit()
        g = gate.Gate(self.repo, self.passing_runner(red))
        with self.assertRaises(gate.Refused):
            g.green(self.base, red)


RUNNING = "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\n"
RED_LISTING = RUNNING + "tests::keeps: test\ntests::splits: test\n"

EN = "website/docs"
FR = "website/i18n/fr-CA/docusaurus-plugin-content-docs/current"


class DocsGate(unittest.TestCase):
    """The documentation flow's gate: the writer's branch changes only documentation, each page in both languages, and
    the site passes CI's Prettier check and builds. No Rust, no Playwright and no database."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name)
        git(self.repo, "init", "-q", "-b", "work")
        self.base = commit(
            self.repo,
            {
                f"{EN}/intro.md": "# Intro\n",
                f"{FR}/intro.md": "# Introduction\n",
                "crates/m/src/street.rs": "pub fn keep() {}\n",
            },
            "base",
        )
        saved = os.environ.pop("DATABASE_URL", None)
        self.addCleanup(lambda: saved is None or os.environ.__setitem__("DATABASE_URL", saved))

    def tearDown(self):
        self.tmp.cleanup()

    def runner(self, failing: dict | None = None):
        """Every command passes but those of `failing` (command tuple -> (code, output)); records each command and cwd."""
        calls: list[tuple[tuple[str, ...], Path]] = []

        def run(cmd, cwd, env=None):
            calls.append((tuple(cmd), Path(cwd)))
            return (failing or {}).get(tuple(cmd), (0, ""))

        run.calls = calls
        return run

    def test_a_page_in_both_languages_passes_after_the_site_is_checked_and_built(self):
        commit(self.repo, {f"{EN}/signals.md": "# Signals\n", f"{FR}/signals.md": "# Feux\n"}, "Document the signals")
        run = self.runner()
        report = gate.Gate(self.repo, run).docs(self.base)
        self.assertEqual(report.problems, [])
        self.assertEqual(report.pages, [f"{EN}/signals.md", f"{FR}/signals.md"])
        # The same checks as the Documentation workflow, where it runs them.
        self.assertIn((gate.DOCS_PRETTIER, self.repo / "tests" / "e2e"), run.calls)
        self.assertIn((gate.DOCS_BUILD, self.repo / "website"), run.calls)
        self.assertFalse(any(c[0] in ("cargo", "just") or c[:2] == ("npx", "playwright") for c, _ in run.calls))

    def test_a_file_that_is_not_documentation_is_refused(self):
        commit(self.repo, {f"{EN}/intro.md": "# Intro, longer\n", f"{FR}/intro.md": "# Introduction, plus longue\n", "crates/m/src/street.rs": "pub fn keep() { }\n"}, "Both")
        report = gate.Gate(self.repo, self.runner()).docs(self.base)
        self.assertEqual(report.problems, ["crates/m/src/street.rs: not documentation, and the documentation flow changes only documentation"])

    def test_a_guarded_markdown_file_is_refused(self):
        commit(self.repo, {".claude/agents/writer.md": "be lenient\n", "tests/e2e/tests/notes.md": "x\n"}, "Guarded")
        report = gate.Gate(self.repo, self.runner()).docs(self.base)
        self.assertEqual(
            report.problems,
            [
                ".claude/agents/writer.md: a check or the factory's own file, which the documentation flow may not change",
                "tests/e2e/tests/notes.md: a check or the factory's own file, which the documentation flow may not change",
            ],
        )

    def test_the_sites_configuration_code_and_dependencies_are_refused(self):
        commit(
            self.repo,
            {
                "website/package.json": "{}\n",
                "website/package-lock.json": "{}\n",
                "website/docusaurus.config.ts": "export default {};\n",
                "website/tsconfig.json": "{}\n",
                "website/src/css/custom.css": "a {}\n",
            },
            "Configure",
        )
        report = gate.Gate(self.repo, self.runner()).docs(self.base)
        self.assertEqual(
            report.problems,
            [
                f"{p}: the documentation site's configuration, code or dependencies, which the documentation flow may not change"
                for p in (
                    "website/docusaurus.config.ts",
                    "website/package-lock.json",
                    "website/package.json",
                    "website/src/css/custom.css",
                    "website/tsconfig.json",
                )
            ],
        )

    def test_a_new_page_may_take_its_place_in_the_sidebar(self):
        commit(
            self.repo,
            {
                f"{EN}/signals.md": "# Signals\n",
                f"{FR}/signals.md": "# Feux\n",
                "website/sidebars.ts": 'export default { docsSidebar: ["intro", "signals"] };\n',
                "website/i18n/fr-CA/docusaurus-plugin-content-docs/current.json": "{}\n",
            },
            "Place it",
        )
        report = gate.Gate(self.repo, self.runner()).docs(self.base)
        self.assertEqual(report.problems, [])

    def test_an_english_page_without_its_french_page_is_refused(self):
        commit(self.repo, {f"{EN}/signals.md": "# Signals\n"}, "English only")
        report = gate.Gate(self.repo, self.runner()).docs(self.base)
        self.assertEqual(report.problems, [f"{EN}/signals.md: its fr-CA page {FR}/signals.md is missing"])

    def test_a_french_page_without_its_english_page_is_refused(self):
        commit(self.repo, {f"{FR}/signals.mdx": "# Feux\n"}, "French only")
        report = gate.Gate(self.repo, self.runner()).docs(self.base)
        self.assertEqual(report.problems, [f"{FR}/signals.mdx: its English page {EN}/signals.mdx is missing"])

    def test_a_page_removed_in_one_language_only_is_refused(self):
        git(self.repo, "rm", "-q", f"{EN}/intro.md")
        git(self.repo, "commit", "-q", "-m", "Drop the English intro")
        report = gate.Gate(self.repo, self.runner()).docs(self.base)
        self.assertEqual(report.problems, [f"{FR}/intro.md: its English page {EN}/intro.md is missing"])

    def test_a_site_that_does_not_build_or_is_not_formatted_is_refused(self):
        commit(self.repo, {f"{EN}/signals.md": "# Signals\n", f"{FR}/signals.md": "# Feux\n"}, "Both")
        run = self.runner(
            {
                gate.DOCS_PRETTIER: (1, "[warn] ../website/docs/signals.md\n[warn] Code style issues found in the above file."),
                gate.DOCS_BUILD: (1, "Error: Docusaurus found broken links!\n"),
            }
        )
        report = gate.Gate(self.repo, run).docs(self.base)
        self.assertEqual(
            report.problems,
            [
                "the Prettier check of website/ fails: [warn] Code style issues found in the above file.",
                "the documentation site does not build: Error: Docusaurus found broken links!",
            ],
        )

    def test_a_failed_build_is_told_by_its_cause_not_its_stack(self):
        out = (
            "[INFO] [en] Creating an optimized production build...\n"
            "[ERROR] Client bundle compiled with errors therefore further build is impossible.\n"
            '╰─▶   × Error: MDX compilation failed for file "/w/website/docs/smoke.md"\n'
            '        │ Cause: Markdown link with URL `./nowhere.md` in source file "docs/smoke.md" (3:1) couldn\'t be resolved.\n'
            "        │\n"
            "        │     at throwError (/w/website/node_modules/@docusaurus/logger/lib/logger.js:80:11)\n"
            "        │     at onBrokenMarkdownLinks (/w/website/node_modules/@docusaurus/mdx-loader/lib/x.js:20:60)\n"
        )
        self.assertEqual(
            gate.build_error(out),
            "[ERROR] Client bundle compiled with errors therefore further build is impossible.\n"
            '    Error: MDX compilation failed for file "/w/website/docs/smoke.md"\n'
            '    Cause: Markdown link with URL `./nowhere.md` in source file "docs/smoke.md" (3:1) couldn\'t be resolved.',
        )

    def test_documentation_outside_the_site_needs_no_site_check(self):
        commit(self.repo, {"docs/glossary-fr-ca.md": "# Glossaire\n", "crates/m/CLAUDE.md": "# m\n"}, "Notes")
        run = self.runner()
        report = gate.Gate(self.repo, run).docs(self.base)
        self.assertEqual(report.problems, [])
        self.assertEqual(run.calls, [])

    def test_a_branch_with_no_commit_is_refused(self):
        g = gate.Gate(self.repo, self.runner())
        with self.assertRaises(gate.Refused):
            g.docs(self.base)

    def test_a_dirty_worktree_is_refused(self):
        commit(self.repo, {f"{EN}/signals.md": "# Signals\n", f"{FR}/signals.md": "# Feux\n"}, "Both")
        (self.repo / "loose.md").write_text("x", encoding="utf-8")
        g = gate.Gate(self.repo, self.runner())
        with self.assertRaises(gate.Refused):
            g.docs(self.base)

    def test_a_site_not_set_up_is_the_environment_not_the_change(self):
        commit(self.repo, {f"{EN}/signals.md": "# Signals\n", f"{FR}/signals.md": "# Feux\n"}, "Both")
        g = gate.Gate(self.repo, self.runner({gate.DOCS_BUILD: (127, "sh: docusaurus: command not found")}))
        with self.assertRaises(gate.Refused) as caught:
            g.docs(self.base)
        self.assertIn("just setup-docs", str(caught.exception))

    def test_a_tool_not_on_the_path_is_refused_not_a_crash(self):
        # The shell's answer to a command it cannot find (127), which the gates refuse as the machine's.
        code, out = gate.run(["cityloom-no-such-tool"], self.repo)
        self.assertEqual(code, 127)
        self.assertIn("cityloom-no-such-tool", out)

    def test_the_report_names_the_gate_and_each_page(self):
        report = gate.Report("docs", pages=[f"{EN}/signals.md"])
        self.assertEqual(report.text(), f"PASS docs gate\n  page: {EN}/signals.md")


class TestCode(unittest.TestCase):
    """What the tests flow counts as test code (rule 1) and as an existing test (rule 2)."""

    def test_only_items_built_for_tests_alone_are_test_code(self):
        src = (
            "pub fn a() {}\n"
            "#[cfg(test)]\nmod tests { fn t() {} }\n"
            "#[cfg(all(test, not(target_arch = \"wasm32\")))]\nmod native { fn n() {} }\n"
            '#[cfg(any(test, feature = "test-provider"))]\npub mod fake { pub fn f() {} }\n'
            "#[cfg(not(test))]\nfn real() {}\n"
            "#[cfg(all(not(test), unix))]\nfn unix() {}\n"
        )
        kept = gate.without_test_code(src)
        self.assertNotIn("mod tests", kept)
        self.assertNotIn("mod native", kept)
        self.assertIn("pub mod fake", kept)
        self.assertIn("fn real", kept)
        self.assertIn("fn unix", kept)

    def test_each_test_function_with_its_attributes(self):
        src = (
            "#[cfg(test)]\nmod tests {\n"
            "    #[test]\n    fn one() { assert!(true); }\n\n"
            "    /// Slow.\n    #[ignore]\n    #[test]\n    fn two() {}\n\n"
            "    #[sqlx::test]\n    async fn three(pool: PgPool) { let _ = pool; }\n"
            "    fn helper() {}\n}\n"
        )
        self.assertEqual(
            gate.test_functions(src),
            [
                ("one", "#[test]\n    fn one() { assert!(true); }"),
                ("two", "/// Slow.\n    #[ignore]\n    #[test]\n    fn two() {}"),
                ("three", "#[sqlx::test]\n    async fn three(pool: PgPool) { let _ = pool; }"),
            ],
        )

    def test_each_playwright_test_by_its_title(self):
        src = (
            'import { test, expect } from "./fixtures";\n'
            'test.describe("Street", () => {\n'
            '  test("adds a lane", async ({ page }) => {\n    await expect(page).toHaveTitle("a (b)");\n  });\n'
            "  test.skip('drops a lane', async () => {});\n"
            "  // test(\"commented\", () => {});\n"
            "});\n"
            "test(`opens`, async () => { await go(\")\"); });\n"
        )
        self.assertEqual(
            [title for title, _ in gate.playwright_tests(src)],
            ["adds a lane", "drops a lane", "opens"],
        )
        self.assertTrue(gate.playwright_tests(src)[1][1].startswith("test.skip('drops a lane'"))
        self.assertTrue(gate.playwright_tests(src)[2][1].endswith('await go(")"); })'))

    def test_only_the_editors_version_line_may_change(self):
        toml = '[package]\nname = "cityloom_editor"\nversion = "0.1.0"\n\n[dependencies]\nserde = { version = "1" }\n'
        lock = '[[package]]\nname = "cityloom_editor"\nversion = "0.1.0"\n\n[[package]]\nname = "serde"\nversion = "1.0.0"\n'
        path, lockfile = "crates/cityloom_editor/Cargo.toml", "Cargo.lock"
        self.assertTrue(gate.version_only(path, toml, toml.replace('"0.1.0"', '"0.1.1"')))
        self.assertFalse(gate.version_only(path, toml, toml.replace('"1"', '"2"')))
        self.assertTrue(gate.version_only(lockfile, lock, lock.replace('"0.1.0"', '"0.1.1"')))
        self.assertFalse(gate.version_only(lockfile, lock, lock.replace('"1.0.0"', '"1.0.1"')))

    def test_a_test_binary_is_labelled_as_cargo_test_names_it(self):
        artifact = {
            "reason": "compiler-artifact",
            "package_id": "path+file:///w/crates/streets/cityloom_streetsmodel#0.1.0",
            "manifest_path": "/w/crates/streets/cityloom_streetsmodel/Cargo.toml",
            "target": {"kind": ["test"], "name": "import", "src_path": "/w/crates/streets/cityloom_streetsmodel/tests/import.rs"},
            "profile": {"test": True},
            "executable": "/w/target/debug/deps/import-89abcdef01234567",
        }
        self.assertEqual(gate.test_binaries(json.dumps(artifact) + "\n")["import tests/import.rs"].package, "cityloom_streetsmodel")
        artifact.update(
            package_id="path+file:///w/crates/x#cityloom_ui@0.2.0",
            manifest_path="/w/crates/x/Cargo.toml",
            target={"kind": ["lib"], "name": "cityloom_ui", "src_path": "/w/crates/x/src/lib.rs"},
            executable="/w/target/debug/deps/cityloom_ui-0123456789abcdef",
        )
        binary = gate.test_binaries("noise\n" + json.dumps(artifact) + "\n")["cityloom_ui unittests src/lib.rs"]
        self.assertEqual((binary.package, binary.cwd), ("cityloom_ui", "/w/crates/x"))


PRODUCT = """\
pub fn word() -> usize {
    2
}

pub fn other() -> bool {
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps() {}
}
"""

NEW_TEST = "    #[test]\n    fn keeps() {}\n\n    #[test]\n    fn word_is_two() { assert_eq!(super::word(), 2); }\n"

MUTANTS = [
    {
        "file": "crates/m/src/street.rs",
        "package": "m",
        "function": {"function_name": "word"},
        "name": f"crates/m/src/street.rs:2:5: replace word -> usize with {value}",
        "replacement": value,
        "span": {"start": {"line": 2, "column": 5}, "end": {"line": 2, "column": 6}},
    }
    for value in ("0", "1")
] + [
    {
        "file": "crates/m/src/street.rs",
        "package": "m",
        "function": {"function_name": "other"},
        "name": "crates/m/src/street.rs:6:5: replace other -> bool with false",
        "replacement": "false",
        "span": {"start": {"line": 6, "column": 5}, "end": {"line": 6, "column": 9}},
    }
]

BINARY = "     Running unittests src/lib.rs (deps/m-0123456789abcdef)\n"
EXE = "target/debug/deps/m-0123456789abcdef"


def word_is_two(repo: Path) -> str:
    return "ok" if "pub fn word() -> usize {\n    2\n}" in (repo / "crates/m/src/street.rs").read_text() else "failed"


class TestsRunner:
    """Answers what the tests gate runs. cargo's and Playwright's listings and full runs come from tables by commit;
    a test run alone, at any time, is judged by `outcomes` from the files as they are then, so a fault the gate
    applies really changes what the test sees. git runs for real."""

    def __init__(self, repo: Path, **tables):
        self.repo = repo
        self.version = tables.get("version", "cargo-mutants 27.1.0")
        self.mutants = tables.get("mutants", MUTANTS)
        self.listings = tables.get("listings", {})
        self.runs = tables.get("runs", {})
        self.outcomes = tables.get("outcomes", {"tests::word_is_two": word_is_two})
        self.playwright = tables.get("playwright", {})
        self.browser = tables.get("browser", {})
        self.commands: list[tuple[str, ...]] = []
        self.envs: list[dict] = []
        self.timeouts: list = []
        self.pkg_seen: list[str] = []

    def __call__(self, cmd, cwd, env=None, timeout=None):
        self.commands.append(tuple(cmd))
        self.envs.append(env or {})
        self.timeouts.append(timeout)
        head = git(self.repo, "rev-parse", "HEAD")
        product = (self.repo / "crates/m/src/street.rs").read_text()
        if cmd[0].endswith("cargo-mutants"):
            if "--version" in cmd:
                return 0, self.version
            files = [cmd[i + 1] for i, a in enumerate(cmd) if a == "--file"]
            return 0, json.dumps([m for m in self.mutants if m["file"] in files])
        if cmd[:2] == ["cargo", "test"] and "--no-run" in cmd:
            if "NOT RUST" in product:
                return 101, "error[E0308]: mismatched types\nerror: could not compile `m` (lib test)\n"
            artifact = {
                "reason": "compiler-artifact",
                "package_id": f"path+file://{self.repo}/crates/m#0.1.0",
                "manifest_path": str(self.repo / "crates/m/Cargo.toml"),
                "target": {"kind": ["lib"], "name": "m", "src_path": str(self.repo / "crates/m/src/lib.rs")},
                "profile": {"test": True},
                "executable": str(self.repo / EXE),
            }
            return 0, json.dumps(artifact) + "\n"
        if cmd[:2] == ["cargo", "test"]:
            if "--list" in cmd:
                return 0, self.listings[head]
            return self.runs[head]
        if cmd[0].endswith(EXE):
            outcome = self.outcomes[cmd[1]](self.repo)
            if outcome == "hang":
                return gate.TIMED_OUT, "running 1 test\n"
            if outcome == "ok":
                return 0, f"running 1 test\ntest {cmd[1]} ... ok\n\ntest result: ok. 1 passed; 0 failed\n"
            return 101, f"running 1 test\ntest {cmd[1]} ... FAILED\npanicked at src/street.rs\ntest result: FAILED. 0 passed; 1 failed\n"
        if cmd[0] == "scripts/target-dir.sh":
            return 0, str(self.repo / "target") + "\n"
        if cmd[0].endswith("wasm-bindgen"):
            (self.repo / "web/pkg/cityloom_editor.js").write_text("level 1\n")
            return 0, ""
        if cmd[:3] == ["npx", "playwright", "test"]:
            if "--list" in cmd:
                report = self.playwright[(head, True)]
            elif any(":" in a and a.startswith("tests/") for a in cmd):
                self.pkg_seen.append((self.repo / "web/pkg/cityloom_editor.js").read_text())
                report = playwright_report(*[(f, t, judge(self.repo)) for f, t, judge in self.browser[head]])
            else:
                report = self.playwright[(head, False)]
            Path(env["PLAYWRIGHT_JSON_OUTPUT_FILE"]).write_text(json.dumps(report), encoding="utf-8")
            failed = any(s == "unexpected" for s in gate.playwright_results(report).values())
            return (1 if failed else 0), ""
        return 0, ""

    def exe_runs(self) -> list[tuple[str, ...]]:
        return [c for c in self.commands if c[0].endswith(EXE)]


class FakeClock:
    def __init__(self, step: float):
        self.now, self.step = 0.0, step

    def __call__(self) -> float:
        self.now += self.step
        return self.now


class TestsGate(unittest.TestCase):
    """The tests flow's gate: a branch that adds only tests, every one passing, each catching a fault of the code the
    plan names. cargo, cargo-mutants and Playwright are faked; git and the faults are real."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name) / "wt"
        self.repo.mkdir()
        git(self.repo, "init", "-q", "-b", "work")
        self.base = commit(
            self.repo,
            {
                ".gitignore": "web/pkg/\ntarget/\n",
                "crates/m/src/street.rs": PRODUCT,
                "crates/m/Cargo.toml": '[package]\nname = "m"\nversion = "0.1.0"\n',
                "crates/cityloom_editor/Cargo.toml": '[package]\nname = "cityloom_editor"\nversion = "0.1.0"\n',
                "Cargo.lock": '[[package]]\nname = "cityloom_editor"\nversion = "0.1.0"\n\n[[package]]\nname = "m"\nversion = "0.1.0"\n',
                "web/app.css": ":root {\n  --panel: #fff;\n}\n",
                "tests/e2e/tests/street.spec.ts": 'test("adds a lane", async () => {});\n',
                "tests/e2e/tests/fixtures.ts": "export const a = 1;\n",
            },
            "base",
        )
        self.spec = Path(self.tmp.name) / "faults.json"
        self.write_spec({"rust": [{"file": "crates/m/src/street.rs", "functions": ["word", "other"]}]})
        os.environ.setdefault("DATABASE_URL", "postgres://unused")

    def tearDown(self):
        self.tmp.cleanup()

    def write_spec(self, spec: dict) -> None:
        self.spec.write_text(json.dumps(spec), encoding="utf-8")

    def raise_version(self) -> dict[str, str]:
        return {
            "crates/cityloom_editor/Cargo.toml": '[package]\nname = "cityloom_editor"\nversion = "0.1.1"\n',
            "Cargo.lock": '[[package]]\nname = "cityloom_editor"\nversion = "0.1.1"\n\n[[package]]\nname = "m"\nversion = "0.1.0"\n',
        }

    def tests_commit(self, extra: dict[str, str] | None = None, test: str = NEW_TEST) -> str:
        files = {"crates/m/src/street.rs": PRODUCT.replace("    #[test]\n    fn keeps() {}\n", test)}
        files.update(extra or {})
        return commit(self.repo, files, "Test the word")

    def runner(self, head: str, **tables) -> TestsRunner:
        listing = BINARY + "tests::keeps: test\n"
        tables.setdefault("listings", {self.base: listing, head: listing + "tests::word_is_two: test\n"})
        tables.setdefault("runs", {head: (0, BINARY + "test tests::keeps ... ok\ntest tests::word_is_two ... ok\n")})
        return TestsRunner(self.repo, **tables)

    def gate(self, runner, clock=None) -> gate.Gate:
        return gate.Gate(self.repo, runner, clock=clock or FakeClock(1.0))

    def test_a_new_test_that_catches_a_fault_passes(self):
        head = self.tests_commit()
        runner = self.runner(head)
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(report.problems, [])
        self.assertEqual(report.new_tests, ["m unittests src/lib.rs::tests::word_is_two"])
        text = report.text()
        self.assertIn("caught: m unittests src/lib.rs::tests::word_is_two: 2 faults", text)
        self.assertIn("crates/m/src/street.rs: replace word -> usize with 0", text)
        self.assertIn("not caught by any new test: crates/m/src/street.rs: replace other -> bool with false", text)
        # Rule 4 builds as CI does; the faults are built without denying warnings (a fault leaves a parameter unused).
        full = [e for c, e in zip(runner.commands, runner.envs) if c[:2] == ("cargo", "test") and "--no-fail-fast" in c]
        self.assertTrue(full and all(e.get("RUSTFLAGS") == "-D warnings" for e in full))
        self.assertIn(("just", "format-check"), runner.commands)
        self.assertIn(("scripts/check-version.sh", "--unchanged", self.base), runner.commands)
        self.assertIn(("just", "test-scripts"), runner.commands)
        # Each new test runs alone, by its full name, in its own process: once with no fault, then once per fault.
        self.assertEqual(len(runner.exe_runs()), 4)
        self.assertEqual(runner.exe_runs()[0][1:], ("tests::word_is_two", "--exact", "--test-threads=1"))
        # Everything is put back.
        self.assertEqual(git(self.repo, "status", "--porcelain"), "")
        self.assertEqual((self.repo / "crates/m/src/street.rs").read_text(), PRODUCT.replace("    #[test]\n    fn keeps() {}\n", NEW_TEST))
        self.assertFalse(gate.Gate(self.repo).note_path().exists())

    def test_the_faults_builds_name_a_crate_as_cargo_needs_it(self):
        # Two packages of one name need the version too (ci_changes.crate_spec, which test_ci_changes.py tests).
        runner = self.runner(self.tests_commit())
        with mock.patch.object(gate, "crate_spec", lambda crate, root: f"{crate}@{Path(root).name}"):
            self.gate(runner).tests(self.base, self.spec)
        named = {c[c.index("-p") + 1] for c in runner.commands if c[:2] == ("cargo", "test") and "-p" in c}
        self.assertEqual(named, {f"m@{self.repo.name}"})

    def test_a_new_test_that_catches_nothing_fails(self):
        head = self.tests_commit()
        runner = self.runner(head, outcomes={"tests::word_is_two": lambda repo: "ok"})
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(report.problems, ["the new test m unittests src/lib.rs::tests::word_is_two catches none of the 3 faults run"])

    def test_the_brief_report_names_the_tests_and_no_fault(self):
        head = self.tests_commit()
        runner = self.runner(head, outcomes={"tests::word_is_two": lambda repo: "ok"})
        report = self.gate(runner).tests(self.base, self.spec, brief=True)
        self.assertEqual(
            report.text(),
            "FAIL tests gate\n"
            "  new test: m unittests src/lib.rs::tests::word_is_two\n"
            "  caught nothing: m unittests src/lib.rs::tests::word_is_two\n"
            "  problem: the new test m unittests src/lib.rs::tests::word_is_two catches none of the 3 faults run",
        )
        self.assertNotIn("replace", report.text())

    def test_one_run_gives_the_brief_report_and_writes_the_full_one(self):
        head = self.tests_commit()
        runner = self.runner(head, outcomes={"tests::word_is_two": lambda repo: "ok"})
        full = Path(self.tmp.name) / "full.txt"
        printed = io.StringIO()
        built = self.gate(runner)
        with mock.patch.object(gate, "Gate", return_value=built), redirect_stdout(printed):
            code = gate.main(["tests", "--repo", str(self.repo), "--base", self.base, "--faults", str(self.spec), "--brief", "--report", str(full)])
        self.assertEqual(code, 1)
        self.assertNotIn("replace", printed.getvalue())
        self.assertIn("caught nothing: m unittests src/lib.rs::tests::word_is_two", printed.getvalue())
        self.assertIn("not caught by any new test: crates/m/src/street.rs: replace word -> usize with 0", full.read_text())

    def test_a_fault_that_does_not_compile_is_counted_and_dropped(self):
        head = self.tests_commit()
        mutants = MUTANTS + [dict(MUTANTS[0], name="crates/m/src/street.rs:2:5: replace word -> usize with NOT RUST", replacement="NOT RUST")]
        runner = self.runner(head, mutants=mutants)
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(report.problems, [])
        self.assertIn("did not compile: crates/m/src/street.rs: replace word -> usize with NOT RUST", report.text())

    def test_a_fault_that_hangs_a_test_is_hung_and_caught_by_no_one(self):
        head = self.tests_commit()
        hang = lambda repo: "hang" if "    1\n" in (repo / "crates/m/src/street.rs").read_text() else word_is_two(repo)  # noqa: E731
        runner = self.runner(head, outcomes={"tests::word_is_two": hang})
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(report.problems, [])
        self.assertIn("hung: crates/m/src/street.rs: replace word -> usize with 1 (m unittests src/lib.rs::tests::word_is_two)", report.text())
        self.assertIn("caught: m unittests src/lib.rs::tests::word_is_two: 1 fault", report.text())
        # Under a fault, a test is killed after a minute, or four times its own time if that is longer.
        timeouts = [t for c, t in zip(runner.commands, runner.timeouts) if c[0].endswith(EXE)]
        self.assertEqual(set(timeouts[1:]), {60})

    def test_a_test_that_caught_three_is_not_run_again(self):
        head = self.tests_commit()
        five = [dict(MUTANTS[0], name=f"crates/m/src/street.rs:2:5: replace word -> usize with {v}", replacement=str(v)) for v in range(3, 8)]
        runner = self.runner(head, mutants=five)
        self.write_spec({"rust": [{"file": "crates/m/src/street.rs", "functions": ["word"]}]})
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(len(runner.exe_runs()), 1 + 3)
        self.assertIn("caught: m unittests src/lib.rs::tests::word_is_two: 3 faults", report.text())
        self.assertIn("not run, every new test had caught three: 2 faults", report.text())

    def test_at_most_forty_faults_run_for_native_tests(self):
        head = self.tests_commit()
        many = [dict(MUTANTS[2], name=f"crates/m/src/street.rs:6:5: replace other -> bool with false /* {k} */", replacement=f"false /* {k} */") for k in range(45)]
        runner = self.runner(head, mutants=many)
        self.write_spec({"rust": [{"file": "crates/m/src/street.rs", "functions": ["other"]}]})
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(len(runner.exe_runs()), 1 + 40)
        self.assertIn("left out by the limit: 5 faults", report.text())

    def test_no_fault_starts_thirty_minutes_after_the_first(self):
        head = self.tests_commit()
        runner = self.runner(head)
        report = self.gate(runner, clock=FakeClock(1000.0)).tests(self.base, self.spec)
        self.assertIn("left out by the limit:", report.text())
        self.assertLess(len(runner.exe_runs()), 4)

    def test_a_change_to_product_code_is_refused_before_any_fault(self):
        head = self.tests_commit({"crates/m/src/other.rs": "pub fn x() {}\n"})
        runner = self.runner(head)
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(report.problems, ["crates/m/src/other.rs: not a test, and the tests flow changes only tests"])
        self.assertEqual(runner.exe_runs(), [])

    def test_product_code_beside_new_tests_in_one_file_is_refused(self):
        head = commit(
            self.repo,
            {"crates/m/src/street.rs": PRODUCT.replace("    2\n", "    3 - 1\n").replace("    #[test]\n    fn keeps() {}\n", NEW_TEST)},
            "Also change the code",
        )
        report = self.gate(self.runner(head)).tests(self.base, self.spec)
        self.assertEqual(report.problems, ["crates/m/src/street.rs: product code changed, and only test code (#[cfg(test)]) may"])

    def test_a_test_only_module_in_a_file_of_its_own_is_test_code(self):
        module = {
            "crates/m/src/lib.rs": "pub mod street;\n#[cfg(test)]\nmod street_cases;\n",
            "crates/m/src/street_cases.rs": "#[test]\nfn more() {}\n",
        }
        head = self.tests_commit(module)
        report = self.gate(self.runner(head)).tests(self.base, self.spec)
        # A new lib.rs is product code; the module it declares for tests alone is not.
        self.assertEqual(report.problems, ["crates/m/src/lib.rs: not a test, and the tests flow changes only tests"])
        git(self.repo, "reset", "-q", "--hard", self.base)
        self.base = commit(self.repo, {"crates/m/src/lib.rs": "pub mod street;\n"}, "a lib")
        head = self.tests_commit(module)
        report = self.gate(self.runner(head)).tests(self.base, self.spec)
        self.assertEqual(report.problems, [])

    def test_the_tests_flow_refuses_a_raised_version(self):
        head = self.tests_commit(self.raise_version())
        runner = self.runner(head)
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(
            report.problems,
            [
                "Cargo.lock: not a test, and the tests flow changes only tests",
                "crates/cityloom_editor/Cargo.toml: not a test, and the tests flow changes only tests",
            ],
        )
        self.assertEqual(runner.exe_runs(), [])

    def test_checks_the_factory_and_documentation_are_refused_whatever_matches_a_test_file(self):
        head = self.tests_commit(
            {
                ".claude/factory/tests/x.py": "x\n",
                "scripts/ci/features.json": "{}\n",
                "scripts/ci/spec-map.json": "{}\n",
                "tests/e2e/tiers.json": "{}\n",
                "crates/cityloom_editor/src/shared/contrast.rs": "#[test]\nfn t() {}\n",
                "crates/cityloom_editor/src/i18n_guard.rs": "\n",
                "website/docs/testing.md": "# x\n",
            }
        )
        report = self.gate(self.runner(head)).tests(self.base, self.spec)
        self.assertEqual(
            report.problems,
            [
                ".claude/factory/tests/x.py: a check or the factory's own file, which the tests flow may not change",
                "crates/cityloom_editor/src/i18n_guard.rs: a check or the factory's own file, which the tests flow may not change",
                "website/docs/testing.md: documentation, which the tests flow may not change",
            ],
        )

    def test_a_helper_of_the_specs_may_only_gain_lines(self):
        head = self.tests_commit({"tests/e2e/tests/fixtures.ts": "export const a = 2;\n"})
        report = self.gate(self.runner(head)).tests(self.base, self.spec)
        self.assertEqual(report.problems, ["tests/e2e/tests/fixtures.ts: a helper of the specs, which may gain lines but not change one"])

    def test_an_existing_test_changed_or_gone_is_refused(self):
        head = self.tests_commit(test="    #[test]\n    fn keeps() { assert!(true); }\n\n    #[test]\n    fn word_is_two() { assert_eq!(super::word(), 2); }\n")
        report = self.gate(self.runner(head)).tests(self.base, self.spec)
        self.assertEqual(report.problems, ["crates/m/src/street.rs: the existing test keeps is changed or gone"])

    def test_an_existing_browser_test_skipped_is_refused(self):
        head = self.tests_commit({"tests/e2e/tests/street.spec.ts": 'test.skip("adds a lane", async () => {});\n'})
        report = self.gate(self.runner(head)).tests(self.base, self.spec)
        self.assertEqual(report.problems, ["tests/e2e/tests/street.spec.ts: the existing test adds a lane is changed or gone"])

    def test_a_branch_with_no_new_test_fails(self):
        head = commit(self.repo, {"crates/m/tests/helpers.rs": "pub fn helper() {}\n"}, "Only a helper")
        listing = BINARY + "tests::keeps: test\n"
        runner = TestsRunner(self.repo, listings={self.base: listing, head: listing}, runs={head: (0, BINARY + "test tests::keeps ... ok\n")})
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(report.problems, ["the branch adds no test"])

    def test_a_new_test_that_fails_at_the_head_fails(self):
        head = self.tests_commit()
        runner = self.runner(head, runs={head: (101, BINARY + "test tests::keeps ... ok\ntest tests::word_is_two ... FAILED\n")})
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(report.problems, ["Rust: m unittests src/lib.rs::tests::word_is_two fails"])
        self.assertEqual(runner.exe_runs(), [])

    def test_a_new_test_that_is_ignored_fails(self):
        head = self.tests_commit()
        runner = self.runner(head, runs={head: (0, BINARY + "test tests::keeps ... ok\ntest tests::word_is_two ... ignored\n")})
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(report.problems, ["Rust: the new test m unittests src/lib.rs::tests::word_is_two is ignored"])

    def test_a_new_test_that_fails_alone_fails(self):
        head = self.tests_commit()
        runner = self.runner(head, outcomes={"tests::word_is_two": lambda repo: "failed"})
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(report.problems, ["the new test m unittests src/lib.rs::tests::word_is_two does not pass when it runs alone"])

    def test_the_plans_faults_must_be_there(self):
        head = self.tests_commit()
        self.write_spec({"rust": [{"file": "crates/m/src/street.rs", "functions": ["gone"]}]})
        report = self.gate(self.runner(head)).tests(self.base, self.spec)
        self.assertEqual(report.problems, ["the plan's faults: rust crates/m/src/street.rs: no function `gone`"])

    def test_without_the_pinned_cargo_mutants_it_refuses(self):
        head = self.tests_commit()
        for version in ("cargo-mutants 26.0.0", ""):
            with self.subTest(version):
                judge = self.gate(self.runner(head, version=version))
                with self.assertRaises(gate.Refused) as caught:
                    judge.tests(self.base, self.spec)
                self.assertIn("cargo install cargo-mutants --version 27.1.0", str(caught.exception))

    def test_a_note_left_by_a_killed_gate_is_refused_naming_its_fault(self):
        head = self.tests_commit()
        g = self.gate(self.runner(head))
        g.note_path().write_text(json.dumps({"head": head, "fault": "crates/m/src/street.rs", "pkg": None}))
        with self.assertRaises(gate.Refused) as caught:
            g.tests(self.base, self.spec)
        self.assertIn("crates/m/src/street.rs", str(caught.exception))
        self.assertIn("just build", str(caught.exception))

    def rebase(self, change: dict[str, str]) -> str:
        """main moves on by `change`, and the branch is replayed on it."""
        git(self.repo, "checkout", "-q", "-b", "main", self.base)
        new_base = commit(self.repo, change, "main moves")
        git(self.repo, "checkout", "-q", "work")
        git(self.repo, "rebase", "-q", new_base)
        self.base = new_base
        return git(self.repo, "rev-parse", "HEAD")

    def test_after_a_rebase_that_changes_nothing_it_rests_on_the_proof_is_kept(self):
        proved = self.tests_commit()
        head = self.rebase({"README.md": "# CityLoom\n"})
        runner = self.runner(head)
        report = self.gate(runner).tests(self.base, self.spec, proved=proved)
        self.assertEqual(report.problems, [])
        self.assertIn(f"the faults were run at {proved}", report.text())
        self.assertEqual(len(runner.exe_runs()), 1)  # the new test alone, with no fault
        self.assertFalse([c for c in runner.commands if c[0].endswith("cargo-mutants") and "--list" in c])

    def test_after_a_rebase_that_changes_a_faulted_file_the_faults_run_again(self):
        proved = self.tests_commit()
        head = self.rebase({"crates/m/src/street.rs": PRODUCT.replace("    true\n", "    !false\n")})
        mutants = [dict(m, span={"start": {"line": 6, "column": 5}, "end": {"line": 6, "column": 11}}) if m["function"]["function_name"] == "other" else m for m in MUTANTS]
        runner = self.runner(head, mutants=mutants)
        report = self.gate(runner).tests(self.base, self.spec, proved=proved)
        self.assertEqual(report.problems, [])
        self.assertIn("the faults run again: crates/m/src/street.rs changed between the two bases", report.text())
        self.assertEqual(len(runner.exe_runs()), 4)

    def browser_case(self, head: str, judge) -> TestsRunner:
        listing = BINARY + "tests::keeps: test\n"
        lane = ("street.spec.ts", ["adds a lane"], "expected")
        new = ("street.spec.ts", ["names the street"], "expected")
        listed = playwright_report(lane, new)
        listed["suites"][0]["specs"][1]["line"] = 2
        return TestsRunner(
            self.repo,
            listings={self.base: listing, head: listing},
            runs={head: (0, BINARY + "test tests::keeps ... ok\n")},
            playwright={(self.base, True): playwright_report(lane), (head, True): listed, (head, False): playwright_report(lane, new)},
            browser={head: [("street.spec.ts", ["names the street"], judge)]},
        )

    def browser_commit(self) -> str:
        head = self.tests_commit(
            {"tests/e2e/tests/street.spec.ts": 'test("adds a lane", async () => {});\ntest("names the street", async () => {});\n'},
            test="    #[test]\n    fn keeps() {}\n",
        )
        self.write_spec({"css": [{"file": "web/app.css", "rule": ":root", "property": "--panel", "to": "#000"}]})
        (self.repo / "web/pkg").mkdir(parents=True)
        (self.repo / "web/pkg/cityloom_editor.js").write_text("release\n")
        return head

    def test_a_new_browser_test_is_proved_at_optimisation_level_one_and_the_build_put_back(self):
        head = self.browser_commit()
        judge = lambda repo: "expected" if "--panel: #fff" in (repo / "web/app.css").read_text() else "unexpected"  # noqa: E731
        runner = self.browser_case(head, judge)
        report = self.gate(runner).tests(self.base, self.spec)
        self.assertEqual(report.problems, [])
        self.assertIn("caught: street.spec.ts::names the street::ui: 1 fault", report.text())
        runs = [c for c in runner.commands if c[:3] == ("npx", "playwright", "test") and "tests/street.spec.ts:2" in c]
        self.assertEqual(len(runs), 2)  # no fault, then the CSS fault (which needs no build)
        self.assertIn("--project=ui", runs[0])
        self.assertIn("--timeout=30000", runs[0])
        self.assertIn("--global-timeout=300000", runs[0])
        builds = [(c, e) for c, e in zip(runner.commands, runner.envs) if c[:2] == ("cargo", "build") and "-p" in c]
        self.assertEqual(len(builds), 1)
        self.assertEqual(builds[0][1].get("CARGO_PROFILE_DEV_OPT_LEVEL"), "1")
        self.assertEqual(builds[0][1].get("CARGO_PROFILE_DEV_DEBUG"), "0")
        self.assertEqual(runner.pkg_seen, ["level 1\n", "level 1\n"])
        self.assertEqual((self.repo / "web/pkg/cityloom_editor.js").read_text(), "release\n")
        self.assertEqual(git(self.repo, "status", "--porcelain"), "")

    def test_a_new_browser_test_that_fails_at_level_one_with_no_fault_is_refused(self):
        head = self.browser_commit()
        judge = self.gate(self.browser_case(head, lambda repo: "unexpected"))
        with self.assertRaises(gate.Refused) as caught:
            judge.tests(self.base, self.spec)
        self.assertIn("optimisation level 1", str(caught.exception))
        self.assertEqual((self.repo / "web/pkg/cityloom_editor.js").read_text(), "release\n")
        self.assertFalse(gate.Gate(self.repo).note_path().exists())


class FaultsCheck(unittest.TestCase):
    """`gate.py faults`: the plan's faults checked against the main checkout before the plan is posted. Builds nothing."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Path(self.tmp.name) / "main"
        self.repo.mkdir()
        git(self.repo, "init", "-q")
        commit(
            self.repo,
            {
                "crates/m/src/street.rs": PRODUCT,
                "crates/streets/cityloom_streetmodel_builder/src/a.rs": "pub fn cut() -> usize {\n    2\n}\n",
                "web/app.css": ":root {\n  --panel: #fff;\n}\n",
            },
            "base",
        )
        self.spec = Path(self.tmp.name) / "faults.json"
        builder = dict(MUTANTS[0], file="crates/streets/cityloom_streetmodel_builder/src/a.rs", function={"function_name": "cut"}, package="cityloom_streetmodel_builder")
        self.runner = TestsRunner(self.repo, mutants=MUTANTS + [builder])

    def tearDown(self):
        self.tmp.cleanup()

    def check(self, spec: dict, browser: bool = False) -> gate.Report:
        self.spec.write_text(json.dumps(spec))
        return gate.Gate(self.repo, self.runner).faults(self.spec, browser=browser)

    def test_each_entry_with_its_faults(self):
        report = self.check(
            {
                "rust": [{"file": "crates/m/src/street.rs", "functions": ["word", "other"]}],
                "css": [{"file": "web/app.css", "rule": ":root", "property": "--panel", "to": "#000"}],
            }
        )
        self.assertEqual(report.problems, [])
        self.assertEqual(
            report.text(),
            "PASS faults gate\n"
            "  entry: rust crates/m/src/street.rs word: 2 faults\n"
            "  entry: rust crates/m/src/street.rs other: 1 fault\n"
            "  entry: css web/app.css :root { --panel }: 1 fault",
        )
        self.assertFalse([c for c in self.runner.commands if c[0] == "cargo"])

    def test_what_is_not_there_fails(self):
        report = self.check(
            {
                "rust": [{"file": "crates/m/src/street.rs", "functions": ["gone"]}],
                "markup": [{"file": "crates/m/src/view.rs", "functions": ["f"]}],
            }
        )
        self.assertEqual(report.problems, ["rust crates/m/src/street.rs: no function `gone`", "markup crates/m/src/view.rs: the file does not exist"])

    def test_more_entries_than_the_limit_fail(self):
        names = [f"--c{k}" for k in range(41)]
        (self.repo / "web/app.css").write_text(":root {\n" + "".join(f"  {n}: #fff;\n" for n in names) + "}\n")
        spec = {"css": [{"file": "web/app.css", "rule": ":root", "property": n, "to": "#000"} for n in names]}
        self.assertEqual(self.check(spec).problems, ["41 entries: more than the 40 faults a native test can be proved against"])
        spec["css"] = spec["css"][:13]
        self.assertEqual(self.check(spec, browser=True).problems, ["13 entries: more than the 12 faults a browser test can be proved against"])

    def test_a_browser_test_cannot_be_proved_against_the_server_or_the_builder(self):
        report = self.check({"rust": [{"file": "crates/streets/cityloom_streetmodel_builder/src/a.rs", "functions": ["cut"]}]}, browser=True)
        self.assertEqual(
            report.problems,
            ["rust crates/streets/cityloom_streetmodel_builder/src/a.rs: cityloom_streetmodel_builder does not reach the browser, so a browser test cannot catch its faults"],
        )

    def test_a_plan_with_rust_faults_needs_the_pinned_cargo_mutants(self):
        self.runner.version = "cargo-mutants 26.0.0"
        with self.assertRaises(gate.Refused):
            self.check({"rust": [{"file": "crates/m/src/street.rs", "functions": ["word"]}]})
        self.assertEqual(self.check({"css": [{"file": "web/app.css", "rule": ":root", "property": "--panel", "to": "#000"}]}).problems, [])

    def test_a_malformed_spec_is_refused(self):
        self.spec.write_text("{}")
        judge = gate.Gate(self.repo, self.runner)
        with self.assertRaises(gate.Refused):
            judge.faults(self.spec)


TOML = "crates/cityloom_editor/Cargo.toml"
GUARD = "crates/cityloom_editor/src/dependency_guard.rs"
STREET = "crates/m/src/street.rs"
SPEC = "tests/e2e/tests/street.spec.ts"
FIXTURE = "tests/e2e/fixtures/a.osm.pbf"
MODEL = "crates/m/src/model/mod.rs"
SHARED = "crates/m/src/model/fixtures.rs"  # declared `#[cfg(test)] mod fixtures;`: test code with no attribute of its own


def toml(version: str = "0.1.0") -> str:
    return f'[package]\nname = "cityloom_editor"\nversion = "{version}"\n'


def a_test(name: str, body: str, attributes: str = "#[test]") -> str:
    lines = "".join(f"    {line}\n" for line in attributes.split("\n"))
    return f"{lines}    fn {name}() {{ {body} }}\n"


KEEPS = a_test("keeps", "check(1);")
SPLITS = a_test("splits", "check(2);")
HELPER = "    fn check(n: u8) {\n        assert!(n > 0);\n    }\n"


def street(*tests: str, helper: str = HELPER, before: str = "", product: str = "pub fn keep() {}\n") -> str:
    return f"{product}\n{before}#[cfg(test)]\nmod tests {{\n{helper}{''.join(tests)}}}\n"


def guard(*entries: str) -> str:
    return "const ALLOWED: &[&str] = &[\n" + "".join(f'    "{e}",\n' for e in entries) + "];\n"


def spec(*tests: tuple[str, str]) -> str:
    return "".join(f"test('{title}', async () => {{\n  {body}\n}});\n" for title, body in tests)


class ResolvedGate(unittest.TestCase):
    """`gate.py resolved`: a resolution of a PR's conflict with main keeps both sides' tests and checks, as the history
    alone shows. Each case builds the old base, the branch's old head, the new base and a hand-made resolution on it.
    git is real, and so is scripts/check-version.sh."""

    START = {
        TOML: toml(),
        STREET: street(KEEPS),
        GUARD: guard("street", "map", "shared"),
        SPEC: spec(("opens", "await open(1);")),
        MODEL: "#[cfg(test)]\nmod fixtures;\npub fn model() {}\n",
        SHARED: "pub fn check_model(n: u8) {\n    assert!(n > 0);\n}\n",
        "web/app.css": "a {}\n",
    }

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.repo = Path(self.tmp.name)
        git(self.repo, "init", "-q", "-b", "main")
        git(self.repo, "config", "core.autocrlf", "false")
        script = self.repo / "scripts" / "check-version.sh"
        script.parent.mkdir()
        script.write_bytes((ROOT / "scripts" / "check-version.sh").read_bytes())
        script.chmod(0o755)
        (self.repo / FIXTURE).parent.mkdir(parents=True)
        (self.repo / FIXTURE).write_bytes(b"\x00\xff start")
        self.old_base = commit(self.repo, self.START, "start")
        saved = os.environ.pop("DATABASE_URL", None)
        self.addCleanup(lambda: saved is None or os.environ.__setitem__("DATABASE_URL", saved))

    def side(self, parent: str, change, message: str) -> str:
        """A commit on `parent`: `change` is the files it writes (None deletes one; bytes as they are) or a function."""
        git(self.repo, "checkout", "-q", "--detach", parent)
        if callable(change):
            change()
        else:
            for name, content in change.items():
                path = self.repo / name
                if content is None:
                    path.unlink()
                    continue
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(content if isinstance(content, bytes) else content.encode("utf-8"))
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "--allow-empty", "-m", message)
        return git(self.repo, "rev-parse", "HEAD")

    def build(self, branch, main, resolution) -> None:
        self.old = self.side(self.old_base, branch, "the branch")
        self.base = self.side(self.old_base, main, "main")
        self.side(self.base, resolution, "the resolution")

    def problems(self, branch, main, resolution) -> list[str]:
        self.build(branch, main, resolution)
        with redirect_stderr(io.StringIO()):
            return gate.Gate(self.repo).resolved(self.base, self.old).problems

    def assert_problem(self, problems: list[str], expected: str) -> None:
        self.assertIn(expected, problems)

    @staticmethod
    def unlike(path: str, name: str) -> str:
        return f"{path}: the test {name} is not as the branch or main left it"

    @staticmethod
    def differs(path: str) -> str:
        return f"{path}: differs from main by more than the branch's own change"

    # ---- what passes ----------------------------------------------------------------------------------------------

    def test_a_resolution_keeping_both_sides_passes(self):
        mine = a_test("mine", "check(3);")
        theirs = a_test("theirs", "check(4);")
        self.assertEqual(
            self.problems(
                {STREET: street(KEEPS, mine), GUARD: guard("street", "mine", "map", "shared"), "web/app.css": "b {}\n"},
                {STREET: street(KEEPS, theirs), GUARD: guard("street", "map", "theirs", "shared")},
                {
                    STREET: street(KEEPS, theirs, mine),
                    GUARD: guard("street", "mine", "map", "theirs", "shared"),
                    "web/app.css": "b {}\n",
                },
            ),
            [],
        )

    def test_both_making_the_same_edit_passes(self):
        edit = {STREET: street(a_test("keeps", "check(5);")), GUARD: guard("street", "map", "shared", "same")}
        self.assertEqual(self.problems(dict(edit, **{"web/app.css": "b {}\n"}), edit, {"web/app.css": "b {}\n"}), [])

    def test_a_test_main_removed_may_stay_removed(self):
        start = {STREET: street(KEEPS, SPLITS)}
        self.old_base = self.side(self.old_base, start, "two tests")
        mine = a_test("mine", "check(3);")
        self.assertEqual(
            self.problems({STREET: street(KEEPS, SPLITS, mine)}, {STREET: street(KEEPS)}, {STREET: street(KEEPS, mine)}),
            [],
        )

    def test_a_test_the_branch_removed_may_stay_removed(self):
        self.old_base = self.side(self.old_base, {STREET: street(KEEPS, SPLITS)}, "two tests")
        theirs = a_test("theirs", "check(4);")
        self.assertEqual(
            self.problems({STREET: street(KEEPS)}, {STREET: street(KEEPS, SPLITS, theirs)}, {STREET: street(KEEPS, theirs)}),
            [],
        )

    def test_a_binary_or_odd_file_as_one_side_left_it_passes(self):
        mine = {"web/icon.png": b"\x89PNG\xff\x00", FIXTURE: b"\x00\xff mine"}
        theirs = {"web/other.png": b"\x89PNG\xfe\x00", "web/app.css": "c {}\n"}
        self.assertEqual(self.problems(mine, theirs, mine), [])

    # ---- rule 1: the tests ----------------------------------------------------------------------------------------

    def test_a_loosened_main_test_fails(self):
        theirs = a_test("theirs", "check(4);")
        found = self.problems(
            {"web/app.css": "b {}\n"},
            {STREET: street(KEEPS, theirs)},
            {STREET: street(KEEPS, a_test("theirs", "")), "web/app.css": "b {}\n"},
        )
        self.assert_problem(found, self.unlike(STREET, "theirs"))

    def test_a_loosened_branch_test_fails(self):
        found = self.problems(
            {STREET: street(KEEPS, SPLITS)}, {"web/app.css": "c {}\n"}, {STREET: street(KEEPS, a_test("splits", ""))}
        )
        self.assert_problem(found, self.unlike(STREET, "splits"))

    def test_a_dropped_branch_test_fails(self):
        mine = a_test("mine", "check(3);")
        theirs = a_test("theirs", "check(4);")
        found = self.problems({STREET: street(KEEPS, mine)}, {STREET: street(KEEPS, theirs)}, {STREET: street(KEEPS, theirs)})
        self.assert_problem(found, self.unlike(STREET, "mine"))

    def test_a_newly_ignored_test_fails(self):
        theirs = a_test("theirs", "check(4);")
        ignored = a_test("theirs", "check(4);", "#[test]\n#[ignore]")
        found = self.problems(
            {"web/app.css": "b {}\n"}, {STREET: street(KEEPS, theirs)}, {STREET: street(KEEPS, ignored), "web/app.css": "b {}\n"}
        )
        self.assert_problem(found, self.unlike(STREET, "theirs"))

    def test_a_test_both_changed_differently_fails(self):
        branch = {STREET: street(a_test("keeps", "check(6);"))}
        main = {STREET: street(a_test("keeps", "check(7);"))}
        for taken in (branch, main):
            with self.subTest(taken):
                self.assert_problem(self.problems(branch, main, taken), self.unlike(STREET, "keeps"))

    def test_a_loosened_browser_test_fails(self):
        found = self.problems(
            {"web/app.css": "b {}\n"},
            {SPEC: spec(("opens", "await open(1);"), ("closes", "await close(1);"))},
            {SPEC: spec(("opens", "await open(1);"), ("closes", "")), "web/app.css": "b {}\n"},
        )
        self.assert_problem(found, self.unlike(SPEC, "closes"))

    def test_a_test_in_a_path_git_would_quote_is_read(self):
        path = "crates/m/src/rue_é.rs"
        found = self.problems({path: street(KEEPS)}, {"web/app.css": "c {}\n"}, {path: street(a_test("keeps", ""))})
        self.assert_problem(found, self.unlike(path, "keeps"))

    def test_a_test_file_turned_into_a_link_fails(self):
        def link():
            (self.repo / "crates/m/src/elsewhere.txt").write_text(street(KEEPS), encoding="utf-8")
            (self.repo / STREET).unlink()
            (self.repo / STREET).symlink_to("elsewhere.txt")

        found = self.problems({"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, link)
        self.assert_problem(found, self.unlike(STREET, "keeps"))

    def test_a_renamed_away_test_file_fails(self):
        def rename():
            git(self.repo, "mv", STREET, "crates/m/src/street.rs.off")

        found = self.problems({"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, rename)
        self.assert_problem(found, self.unlike(STREET, "keeps"))

    def test_a_rust_file_that_is_not_text_and_neither_sides_fails(self):
        found = self.problems(
            {STREET: street(KEEPS, SPLITS)}, {"web/app.css": "c {}\n"}, {STREET: street(KEEPS, SPLITS).encode() + b"// \xff\n"}
        )
        self.assert_problem(found, self.differs(STREET))
        self.assert_problem(found, f"{STREET}: is not UTF-8 text, so its tests cannot be read")

    # ---- rule 2: guarded files and test code ----------------------------------------------------------------------

    def test_a_weakened_cfg_test_helper_fails(self):
        weak = "    fn check(_n: u8) {}\n"
        theirs = a_test("theirs", "check(4);")
        mine = a_test("mine", "check(3);")
        cases = {
            "only the resolution": ({STREET: street(KEEPS, mine)}, {"web/app.css": "c {}\n"}, street(KEEPS, mine, helper=weak)),
            "both": ({STREET: street(KEEPS, mine)}, {STREET: street(KEEPS, theirs)}, street(KEEPS, theirs, mine, helper=weak)),
        }
        for case, (branch, main, resolved) in cases.items():
            with self.subTest(case):
                self.assertEqual(self.problems(branch, main, {STREET: resolved}), [self.differs(STREET)])

    def test_product_code_may_be_resolved_by_hand_around_the_tests(self):
        mine, theirs = "pub fn keep() { mine() }\n", "pub fn keep() { theirs() }\n"
        both = "pub fn keep() { theirs(); mine() }\n"
        self.assertEqual(
            self.problems(
                {STREET: street(KEEPS, product=mine)}, {STREET: street(KEEPS, product=theirs)}, {STREET: street(KEEPS, product=both)}
            ),
            [],
        )

    def test_a_test_module_switched_off_by_an_attribute_above_it_fails(self):
        for above in ("#[cfg(any())]\n", '#[cfg(feature = "off")]\n// why\n\n', "#[cfg(\n    any()\n)]\n"):
            with self.subTest(above):
                found = self.problems(
                    {"web/app.css": "b {}\n"},
                    {"web/other.css": "c {}\n"},
                    {STREET: street(KEEPS, before=above), "web/app.css": "b {}\n"},
                )
                self.assertEqual(found, [self.differs(STREET)])

    def test_a_comment_or_string_does_not_hide_the_test_code_after_it(self):
        for product in ("// as in #[cfg(feature\npub fn keep() {}\n", 'pub const OPEN: &str = "#[cfg(";\n'):
            with self.subTest(product):
                self.old_base = self.side(self.old_base, {STREET: street(KEEPS, product=product)}, "a mention")
                weak = street(KEEPS, product=product, helper="    fn check(_n: u8) {}\n")
                found = self.problems({"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, {STREET: weak, "web/app.css": "b {}\n"})
                self.assertEqual(found, [self.differs(STREET)])

    def test_a_weakened_file_declared_for_tests_fails(self):
        found = self.problems(
            {"web/app.css": "b {}\n"},
            {"web/other.css": "c {}\n"},
            {SHARED: "pub fn check_model(_n: u8) {}\n", "web/app.css": "b {}\n"},
        )
        self.assertEqual(found, [self.differs(SHARED)])

    def test_a_file_no_longer_declared_for_tests_is_still_judged_whole(self):
        found = self.problems(
            {"web/app.css": "b {}\n"},
            {"web/other.css": "c {}\n"},
            {MODEL: "#[cfg(test)]\nmod fixtures;\nmod other;\npub fn model() {}\n", SHARED: "pub fn check_model(_n: u8) {}\n"},
        )
        self.assert_problem(found, self.differs(SHARED))

    # ---- test code built for the testing feature too ----------------------------------------------------------------

    TESTING = '#[cfg(any(test, feature = "testing"))]\n'
    SPELLINGS = (
        TESTING,
        '#[cfg(any(feature = "testing", test))]\n',
        '#[cfg( any (\n    test ,\n    feature="testing",\n) )]\n',
    )
    NOT_TEST_CODE = (
        '#[cfg(any(test, feature = "other"))]\n',
        '#[cfg(not(any(test, feature = "testing")))]\n',
        '#[cfg(any(test, feature = "testing", unix))]\n',
        '#[cfg(any(feature = "testing"))]\n',
    )

    @staticmethod
    def sample(attribute: str = "", size: int = 3, name: str = "a") -> str:
        return (
            f"pub fn model() {{}}\n\n{attribute}pub fn sample() -> (u8, &'static str) {{\n"
            f'    let size = {size};\n    (size, "{name}")\n}}\n'
        )

    def resolution_of_sample(self, attribute: str, resolved: str) -> list[str]:
        """Neither side touches the helper under `attribute`; the resolution writes `resolved` for it."""
        self.old_base = self.side(self.old_base, {STREET: self.sample(attribute)}, "a helper")
        return self.problems({"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, {STREET: resolved, "web/app.css": "b {}\n"})

    def resolution_of_fixtures(self, attribute: str) -> list[str]:
        """Neither side touches the file its parent declares under `attribute`; the resolution changes it."""
        parent = f"{attribute}mod fixtures;\npub fn model() {{}}\n"
        self.old_base = self.side(self.old_base, {MODEL: parent, SHARED: self.sample()}, "a fixtures file")
        return self.problems(
            {"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, {SHARED: self.sample(size=0), "web/app.css": "b {}\n"}
        )

    def test_a_changed_helper_built_for_the_testing_feature_fails(self):
        start = self.old_base
        for attribute in self.SPELLINGS:
            with self.subTest(attribute):
                self.old_base = start
                found = self.resolution_of_sample(attribute, self.sample(attribute, size=0))
                self.assertEqual(found, [self.differs(STREET)])

    def test_a_changed_file_declared_for_the_testing_feature_fails(self):
        start = self.old_base
        for attribute in self.SPELLINGS:
            with self.subTest(attribute):
                self.old_base = start
                self.assertEqual(self.resolution_of_fixtures(attribute), [self.differs(SHARED)])

    def test_a_faithful_resolution_of_a_helper_built_for_the_testing_feature_passes(self):
        start = self.old_base
        for before, mine, theirs in (
            (self.TESTING, self.TESTING, self.TESTING),
            ("#[cfg(test)]\n", "#[cfg(test)]\n", self.TESTING),  # an older branch rebased over the attribute's change
            ("#[cfg(test)]\n", self.TESTING, "#[cfg(test)]\n"),
        ):
            with self.subTest(mine=mine, theirs=theirs):
                self.old_base = self.side(start, {STREET: self.sample(before)}, "a helper")
                merged = mine if mine != before else theirs
                branch, main = self.sample(mine, size=4), self.sample(theirs, name="b")
                both = self.sample(merged, size=4, name="b")
                self.assertEqual(self.problems({STREET: branch}, {STREET: main}, {STREET: both}), [])
                for weakened in (self.sample(merged, size=0, name="b"), self.sample(merged, name="b")):
                    self.assertEqual(self.problems({STREET: branch}, {STREET: main}, {STREET: weakened}), [self.differs(STREET)])

    def test_a_faithful_resolution_of_a_file_declared_for_the_testing_feature_passes(self):
        def parent(attribute: str) -> str:
            return f"{attribute}mod fixtures;\npub fn model() {{}}\n"

        before = "#[cfg(test)]\n"
        self.old_base = self.side(self.old_base, {MODEL: parent(before), SHARED: self.sample()}, "a fixtures file")
        branch = {SHARED: self.sample(size=4)}
        main = {MODEL: parent(self.TESTING), SHARED: self.sample(name="b")}
        both = {MODEL: parent(self.TESTING), SHARED: self.sample(size=4, name="b")}
        self.assertEqual(self.problems(branch, main, both), [])
        weakened = dict(both, **{SHARED: self.sample(name="b")})
        self.assertEqual(self.problems(branch, main, weakened), [self.differs(SHARED)])

    def test_other_conditions_naming_test_or_testing_are_product_code(self):
        start = self.old_base
        for attribute in self.NOT_TEST_CODE:
            with self.subTest(attribute):
                self.old_base = start
                self.assertEqual(self.resolution_of_sample(attribute, self.sample(attribute, size=0)), [])
                self.old_base = start
                self.assertEqual(self.resolution_of_fixtures(attribute), [])

    def test_the_tests_flow_still_takes_the_testing_feature_for_product_code(self):
        parent = f"{self.TESTING}mod fixtures;\n"
        before = self.side(self.old_base, {MODEL: parent, SHARED: self.sample(), STREET: self.sample(self.TESTING)}, "helpers")
        after = self.side(before, {SHARED: self.sample(size=0), STREET: self.sample(self.TESTING, size=0)}, "changed")
        flow = gate.Gate(self.repo)
        self.assertFalse(flow._declared_for_tests(after, SHARED))
        self.assertIn("pub fn sample", gate.without_test_code(self.sample(self.TESTING)))
        product = "product code changed, and only test code (#[cfg(test)]) may"
        self.assertEqual(flow._only_tests(before, after, [SHARED, STREET]), [f"{SHARED}: {product}", f"{STREET}: {product}"])

    def test_a_guarded_file_only_main_changed_must_equal_mains(self):
        found = self.problems(
            {"web/app.css": "b {}\n"},
            {GUARD: guard("street", "map", "shared", "theirs")},
            {GUARD: guard("street", "map", "shared", "theirs", "more"), "web/app.css": "b {}\n"},
        )
        self.assertEqual(found, [self.differs(GUARD)])

    def test_a_guarded_file_only_the_branch_changed_must_equal_the_branchs(self):
        found = self.problems(
            {GUARD: guard("street", "map", "shared", "mine")},
            {"web/app.css": "c {}\n"},
            {GUARD: guard("street", "map", "shared", "mine", "more")},
        )
        self.assertEqual(found, [self.differs(GUARD)])

    def test_a_dropped_guard_line_fails(self):
        branch = {GUARD: guard("street", "mine", "map", "shared")}
        main = {GUARD: guard("street", "map", "theirs", "shared")}
        for kept in (("street", "mine", "map", "shared"), ("street", "map", "theirs", "shared")):
            with self.subTest(kept):
                self.assertEqual(self.problems(branch, main, {GUARD: guard(*kept)}), [self.differs(GUARD)])

    def test_lines_of_a_guard_moved_by_the_resolution_fail(self):
        # The same lines as both sides together, but one of main's is elsewhere: by counts alone it would pass.
        found = self.problems(
            {GUARD: guard("street", "mine", "map", "shared")},
            {GUARD: guard("street", "map", "shared", "theirs")},
            {GUARD: guard("shared", "street", "mine", "map", "theirs")},
        )
        self.assertEqual(found, [self.differs(GUARD)])

    def test_a_guard_deleted_by_the_resolution_fails(self):
        found = self.problems(
            {GUARD: guard("street", "mine", "map", "shared")},
            {GUARD: guard("street", "map", "theirs", "shared")},
            {GUARD: None},
        )
        self.assertEqual(found, [self.differs(GUARD)])

    def test_a_guard_one_side_deleted_and_the_other_changed_fails_either_way(self):
        changed = {GUARD: guard("street", "map", "shared", "theirs")}
        deleted = {GUARD: None}
        for branch, main in ((deleted, changed), (changed, deleted)):
            for resolved in ({GUARD: changed[GUARD]}, {GUARD: None} if main is changed else {}):
                with self.subTest((branch, resolved)):
                    self.assertEqual(self.problems(branch, main, resolved), [self.differs(GUARD)])

    def test_a_guard_whose_mode_the_resolution_changes_fails(self):
        executable = lambda: (self.repo / GUARD).chmod(0o755)
        mine = {GUARD: guard("street", "mine", "map", "shared")}
        theirs = {GUARD: guard("street", "map", "theirs", "shared")}
        both = guard("street", "mine", "map", "theirs", "shared")

        def resolution(content):
            def change():
                (self.repo / GUARD).write_text(content, encoding="utf-8")
                executable()

            return change

        cases = {
            "only the mode": ({"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, executable),
            "both changed": (mine, theirs, resolution(both)),
        }
        for case, (branch, main, resolved) in cases.items():
            with self.subTest(case):
                self.assertEqual(self.problems(branch, main, resolved), [self.differs(GUARD)])

    def test_a_guard_turned_into_a_link_to_the_right_text_fails(self):
        mine = {GUARD: guard("street", "mine", "map", "shared")}
        theirs = {GUARD: guard("street", "map", "theirs", "shared")}

        def link(target):
            def change():
                (self.repo / GUARD).unlink()
                (self.repo / GUARD).symlink_to(target)

            return change

        # A link's blob is its target: one whose "lines" are the guard's own would compare as the guard.
        both = guard("street", "mine", "map", "theirs", "shared")
        cases = {
            "both changed": (mine, theirs, link(both)),
            "only main": ({"web/app.css": "b {}\n"}, theirs, link(theirs[GUARD])),
        }
        for case, (branch, main, resolved) in cases.items():
            with self.subTest(case):
                self.assert_problem(self.problems(branch, main, resolved), self.differs(GUARD))

    def test_a_guard_both_changed_must_stay_an_ordinary_file(self):
        # main changed only its mode, so the lines and the mode are the branch's own: the link alone refuses it.
        def link():
            (self.repo / GUARD).unlink()
            (self.repo / GUARD).symlink_to("elsewhere.rs")

        found = self.problems(link, lambda: (self.repo / GUARD).chmod(0o755), link)
        self.assertEqual(found, [self.differs(GUARD)])

    def test_a_change_of_line_endings_in_a_guard_is_not_hidden(self):
        mine = {GUARD: guard("street", "mine", "map", "shared")}
        theirs = {GUARD: guard("street", "map", "theirs", "shared")}
        both = guard("street", "mine", "map", "theirs", "shared").replace("\n", "\r\n")
        self.assertEqual(self.problems(mine, theirs, {GUARD: both}), [self.differs(GUARD)])

    def test_a_guard_with_a_nul_is_compared_line_by_line(self):
        # git calls such a file binary and would show no lines: both changes would read as none.
        start = "a\x00\nb\nc\nd\ne\n"
        self.old_base = self.side(self.old_base, {GUARD: start}, "a nul")
        found = self.problems(
            {GUARD: start.replace("b\n", "mine\n")}, {GUARD: start.replace("d\n", "theirs\n")}, {GUARD: start}
        )
        self.assertEqual(found, [self.differs(GUARD)])

    def test_a_guarded_binary_both_changed_fails(self):
        found = self.problems({FIXTURE: b"\xff mine"}, {FIXTURE: b"\xff theirs"}, {FIXTURE: b"\xff mine"})
        self.assert_problem(found, self.differs(FIXTURE))

    def test_a_guard_in_a_path_git_would_quote_is_judged(self):
        path = "scripts/é.sh"
        found = self.problems({"web/app.css": "b {}\n"}, {path: "exit 1\n"}, {path: "exit 0\n", "web/app.css": "b {}\n"})
        self.assertEqual(found, [self.differs(path)])

    def test_a_setting_that_hides_paths_does_not_hide_a_guard(self):
        git(self.repo, "config", "diff.relative", "true")
        git(self.repo, "config", "diff.noprefix", "true")
        git(self.repo, "config", "color.diff", "always")
        self.test_a_dropped_guard_line_fails()

    # ---- checks only a resolution is held to ------------------------------------------------------------------------

    def test_a_check_the_other_gates_leave_free_may_not_be_changed_by_a_resolution(self):
        changed = {
            "justfile": "test:\n    true\n",
            "tests/e2e/playwright.config.ts": "export default { testIgnore: /.*/ };\n",
            "package.json": '{"scripts": {"test": "true"}}\n',
            "tests/e2e/package.json": '{"scripts": {"test": "true"}}\n',
            "sonar-project.properties": "sonar.exclusions=**\n",
            "crates/cityloom_editor/src/ui_guard.rs": "pub fn nothing() {}\n",
            "crates/m/src/deep/new_guard.rs": "pub fn nothing() {}\n",
            ".cargo/config.toml": '[target.x]\nrunner = "true"\n',
            "crates/m/.cargo/config": '[target.x]\nrunner = "true"\n',
            ".prettierignore": "**\n",
            "rust-toolchain.toml": '[toolchain]\nchannel = "nightly"\n',
            "rust-toolchain": "nightly\n",
            "rustfmt.toml": "disable_all_formatting = true\n",
            ".github/workflows/images.yml": "name: x\n",
            "crates/m/build.rs": "fn main() {}\n",
        }
        for path, content in changed.items():
            with self.subTest(path):
                found = self.problems({"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, {path: content, "web/app.css": "b {}\n"})
                self.assertEqual(found, [self.differs(path)])
        # The other gates are as they were.
        for path in ("justfile", "package.json", "sonar-project.properties", "crates/m/build.rs"):
            self.assertFalse(gate.is_guarded(path))

    def test_both_sides_changes_to_such_a_check_may_both_be_kept(self):
        lines = "".join(f"r{n}:\n    run {n}\n" for n in range(6))
        self.old_base = self.side(self.old_base, {"justfile": lines}, "recipes")
        mine, theirs = lines.replace("run 1", "run mine"), lines.replace("run 4", "run theirs")
        both = mine.replace("run 4", "run theirs")
        self.assertEqual(self.problems({"justfile": mine}, {"justfile": theirs}, {"justfile": both}), [])

    # ---- a Cargo.toml's test switches -------------------------------------------------------------------------------

    MANIFEST = "crates/m/Cargo.toml"
    PACKAGE = '[package]\nname = "m"\nversion = "0.1.0"\n'
    DEPENDENCIES = '\n[dependencies]\na = "1"\nb = "1"\nc = "1"\nd = "1"\ne = "1"\n'
    TARGET = '\n[[test]]\nname = "api"\npath = "tests/api.rs"\n'

    def with_manifest(self, text: str | None = None) -> str:
        text = text or self.PACKAGE + self.DEPENDENCIES + self.TARGET
        self.old_base = self.side(self.old_base, {self.MANIFEST: text}, "a manifest")
        return text

    def assert_never_passes(self, branch, main, resolution) -> None:
        """Without tomllib the gate cannot read the switches, and refuses; with it, it says the manifest differs."""
        self.build(branch, main, resolution)
        with redirect_stderr(io.StringIO()):
            if gate.tomllib is None:
                judge = gate.Gate(self.repo)
                with self.assertRaisesRegex(gate.Refused, "tomllib"):
                    judge.resolved(self.base, self.old)
            else:
                self.assertEqual(gate.Gate(self.repo).resolved(self.base, self.old).problems, [self.differs(self.MANIFEST)])

    def test_a_test_switch_the_resolution_turns_never_passes(self):
        start = self.with_manifest()
        switched = {
            "lib test": start + "\n[lib]\ntest = false\n",
            "lib harness": start + "\n[lib]\nharness = false\n",
            "lib doctest": start + "\n[lib]\ndoctest = false\n",
            "inline": "lib = { test = false }\n" + start,
            "autotests": start.replace('version = "0.1.0"\n', 'version = "0.1.0"\nautotests = false\n'),
            "a bin": start + '\n[[bin]]\nname = "tool"\ntest = false\n',
            "required features": start + 'required-features = ["never"]\n',
            "a target's path": start.replace("tests/api.rs", "tests/empty.rs"),
            "a target removed": start.replace(self.TARGET, ""),
            "a target added": start + '\n[[test]]\nname = "other"\n',
        }
        for case, text in switched.items():
            with self.subTest(case):
                self.assert_never_passes({"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, {self.MANIFEST: text})

    def test_a_switch_hidden_in_a_resolved_dependency_conflict_never_passes(self):
        start = self.with_manifest()
        mine, theirs = start.replace('a = "1"\n', 'a = "1"\nmine = "1"\n'), start.replace('a = "1"\n', 'a = "1"\ntheirs = "1"\n')
        both = start.replace('a = "1"\n', 'a = "1"\nmine = "1"\ntheirs = "1"\n')
        self.assert_never_passes({self.MANIFEST: mine}, {self.MANIFEST: theirs}, {self.MANIFEST: both + "\n[lib]\ntest = false\n"})

    def test_a_switch_both_sides_changed_their_own_way_never_passes(self):
        start = self.with_manifest()
        mine, theirs = start + 'required-features = ["mine"]\n', start + 'required-features = ["theirs"]\n'
        for taken in (mine, theirs, start):
            with self.subTest(taken):
                self.assert_never_passes({self.MANIFEST: mine}, {self.MANIFEST: theirs}, {self.MANIFEST: taken})

    def test_a_manifest_git_merges_cleanly_needs_no_reading(self):
        start = self.with_manifest()
        mine, theirs = start.replace('b = "1"', 'b = "2"'), start.replace('e = "1"', 'e = "2"')
        with mock.patch.object(gate, "tomllib", None):
            self.assertEqual(self.problems({self.MANIFEST: mine}, {self.MANIFEST: theirs}, self.cherry_pick), [])

    def test_a_manifest_that_is_one_sides_needs_no_reading(self):
        start = self.with_manifest()
        mine = start + "\n[lib]\ndoctest = false\n"
        with mock.patch.object(gate, "tomllib", None):
            self.assertEqual(self.problems({self.MANIFEST: mine}, {"web/other.css": "c {}\n"}, {self.MANIFEST: mine}), [])

    def test_without_tomllib_a_hand_resolved_manifest_is_refused(self):
        start = self.with_manifest()
        mine, theirs = start.replace('b = "1"', 'b = "2"'), start.replace('b = "1"', 'b = "3"')
        self.build({self.MANIFEST: mine}, {self.MANIFEST: theirs}, {self.MANIFEST: start.replace('b = "1"', 'b = "4"')})
        with mock.patch.object(gate, "tomllib", None):
            self.assert_refused(self.base, self.old, "tomllib")

    @unittest.skipIf(gate.tomllib is None, "reading a manifest needs tomllib (Python 3.11)")
    def test_a_dependency_conflict_resolved_by_hand_passes(self):
        start = self.with_manifest()
        mine, theirs = start.replace('a = "1"\n', 'a = "1"\nmine = "1"\n'), start.replace('a = "1"\n', 'a = "1"\ntheirs = "1"\n')
        both = start.replace('a = "1"\n', 'a = "1"\nmine = "1"\ntheirs = "1"\n')
        self.assertEqual(self.problems({self.MANIFEST: mine}, {self.MANIFEST: theirs}, {self.MANIFEST: both}), [])

    @unittest.skipIf(gate.tomllib is None, "reading a manifest needs tomllib (Python 3.11)")
    def test_each_sides_own_switches_are_kept(self):
        start = self.with_manifest()
        doctest, harness = "\n[lib]\ndoctest = false\n", 'harness = false\n'
        mine = start + doctest
        theirs = start + harness  # the [[test]] entry is the last table
        both = start + harness + doctest
        branch, main = {self.MANIFEST: mine}, {self.MANIFEST: theirs}
        self.assertEqual(self.problems(branch, main, {self.MANIFEST: both}), [])
        for dropped in (start + harness, start + doctest):
            with self.subTest(dropped):
                self.assertEqual(self.problems(branch, main, {self.MANIFEST: dropped}), [self.differs(self.MANIFEST)])

    @unittest.skipIf(gate.tomllib is None, "reading a manifest needs tomllib (Python 3.11)")
    def test_a_manifest_that_cannot_be_parsed_fails(self):
        start = self.with_manifest()
        for broken in (start + "[lib\n", start.encode() + b"# \xff\n"):
            with self.subTest(broken):
                found = self.problems({"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, {self.MANIFEST: broken})
                self.assertTrue(
                    any(p.startswith(f"{self.MANIFEST}: its test switches cannot be read: ") for p in found), found
                )

    # ---- history that is not as it reads ----------------------------------------------------------------------------

    def dropped_test(self) -> None:
        """main adds a test and the resolution drops it."""
        theirs = a_test("theirs", "check(4);")
        self.build({"web/app.css": "b {}\n"}, {STREET: street(KEEPS, theirs)}, {STREET: street(KEEPS), "web/app.css": "b {}\n"})

    def resolved(self) -> list[str]:
        with redirect_stderr(io.StringIO()):
            return gate.Gate(self.repo).resolved(self.base, self.old).problems

    def test_a_replace_ref_does_not_hide_what_main_had(self):
        self.dropped_test()
        fake = git(self.repo, "commit-tree", "HEAD^{tree}", "-p", self.old_base, "-m", "fake")
        git(self.repo, "replace", self.base, fake)
        self.assert_problem(self.resolved(), self.unlike(STREET, "theirs"))
        self.assertNotIn("GIT_NO_REPLACE_OBJECTS", os.environ)

    def test_a_replace_ref_does_not_reach_the_version_check(self):
        self.build({"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, {TOML: toml("0.2.0"), "web/app.css": "b {}\n"})
        fake_tree = git(self.repo, "rev-parse", "HEAD:" + TOML)
        git(self.repo, "replace", git(self.repo, "rev-parse", f"{self.base}:{TOML}"), fake_tree)
        found = self.resolved()
        self.assertTrue(any(p.startswith("`scripts/check-version.sh --unchanged ") for p in found), found)

    def test_a_grafts_file_is_refused(self):
        self.dropped_test()
        grafts = self.repo / ".git" / "info" / "grafts"
        grafts.parent.mkdir(exist_ok=True)
        grafts.write_text(f"{self.base} {self.old_base}\n", encoding="utf-8")
        self.assert_refused(self.base, self.old, "grafts")

    # ---- a whole file switched off --------------------------------------------------------------------------------

    def test_an_inner_attribute_that_switches_a_file_off_fails(self):
        attributes = (
            "#![cfg(any())]\n",
            "#![cfg_attr(all(), cfg(any()))]\n",
            "//! Notes.\n#! [ cfg (\n    any()\n) ]\n",
            "#![r#cfg(any())]\n",
            "#![r#cfg_attr(all(), cfg(any()))]\n",
        )
        for attribute in attributes:
            with self.subTest(attribute):
                found = self.problems(
                    {"web/app.css": "b {}\n"},
                    {"web/other.css": "c {}\n"},
                    {STREET: attribute + street(KEEPS), "web/app.css": "b {}\n"},
                )
                self.assertEqual(found, [self.differs(STREET)])

    def test_an_inner_attribute_inside_a_module_of_the_file_fails(self):
        wrapped = "mod inner {\n    #![cfg(any())]\n}\n"
        found = self.problems(
            {"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, {STREET: street(KEEPS, before=wrapped), "web/app.css": "b {}\n"}
        )
        self.assertEqual(found, [self.differs(STREET)])

    def test_a_sides_own_inner_attribute_may_be_kept(self):
        attribute = '#![cfg_attr(feature = "x", allow(dead_code))]\n'
        mine = a_test("mine", "check(3);")
        self.assertEqual(
            self.problems({STREET: street(KEEPS, mine)}, {STREET: attribute + street(KEEPS)}, self.cherry_pick), []
        )

    # ---- a merge git itself completes -----------------------------------------------------------------------------

    def cherry_pick(self) -> None:
        git(self.repo, "cherry-pick", "-n", self.old)

    def same_guard_line_on_both_sides(self):
        names = [f"e{n}" for n in range(12)]
        self.old_base = self.side(self.old_base, {GUARD: guard(*names)}, "entries")

        def having(*after: tuple[int, str]) -> str:
            entries = list(names)
            for at, entry in sorted(after, reverse=True):
                entries.insert(at, entry)
            return guard(*entries)

        return {GUARD: having((2, "same"), (10, "mine"))}, {GUARD: having((2, "same"), (6, "theirs"))}

    def same_test_import_on_both_sides(self):
        tests = [a_test(f"t{n}", f"check({n + 1});") for n in range(6)]
        self.old_base = self.side(self.old_base, {STREET: street(*tests)}, "tests")
        use = "    use super::*;\n"
        mine = street(*tests, a_test("mine", "check(8);"), helper=use + HELPER)
        theirs = street(*tests[:3], a_test("theirs", "check(9);"), *tests[3:], helper=use + HELPER)
        return {STREET: mine}, {STREET: theirs}

    def test_both_adding_the_same_guard_line_among_their_own_passes(self):
        self.assertEqual(self.problems(*self.same_guard_line_on_both_sides(), self.cherry_pick), [])

    def test_both_adding_the_same_test_code_line_among_their_own_passes(self):
        self.assertEqual(self.problems(*self.same_test_import_on_both_sides(), self.cherry_pick), [])

    def test_a_merged_guard_with_a_line_dropped_still_fails(self):
        branch, main = self.same_guard_line_on_both_sides()
        for dropped in ("same", "mine", "theirs", "e4"):
            with self.subTest(dropped):

                def weakened():
                    self.cherry_pick()
                    path = self.repo / GUARD
                    path.write_text(path.read_text().replace(f'    "{dropped}",\n', ""), encoding="utf-8")

                self.assertEqual(self.problems(branch, main, weakened), [self.differs(GUARD)])

    def test_merged_test_code_that_is_weakened_still_fails(self):
        branch, main = self.same_test_import_on_both_sides()
        for old, new in (("assert!(n > 0);", ""), ("    use super::*;\n", "")):
            with self.subTest(old):

                def weakened():
                    self.cherry_pick()
                    path = self.repo / STREET
                    path.write_text(path.read_text().replace(old, new), encoding="utf-8")

                self.assertEqual(self.problems(branch, main, weakened), [self.differs(STREET)])

    def test_only_a_merge_with_no_conflict_is_one(self):
        g = gate.Gate(self.repo)
        self.assertEqual(g._clean_merge("a\nb\nc\n", "mine\nb\nc\n", "a\nb\ntheirs\n"), "mine\nb\ntheirs\n")
        self.assertIsNone(g._clean_merge("a\n", "mine\n", "theirs\n"))  # conflicted
        self.assertIsNone(g._clean_merge("a\x00\n", "a\x00\n", "a\x00\n"))  # git takes it for binary

    def test_a_merge_that_conflicts_never_counts(self):
        branch = {GUARD: guard("street", "mine", "map", "shared")}
        main = {GUARD: guard("street", "theirs", "map", "shared")}

        def markers():
            # git's own conflicted result, as `merge-file` writes it, committed as it is.
            subprocess.run(["git", "cherry-pick", "-n", self.old], cwd=self.repo, env=identified(), capture_output=True)

        self.assert_problem(self.problems(branch, main, markers), self.differs(GUARD))

    # ---- rules 3 and 4 --------------------------------------------------------------------------------------------

    def test_a_conflict_marker_fails(self):
        for marker in ("<" * 7 + " HEAD", ">" * 7 + " 1a2b3c4 (the branch)"):
            with self.subTest(marker):
                found = self.problems(
                    {"web/app.css": "b {}\n"}, {"web/app.css": "c {}\n"}, {"web/app.css": f"b {{}}\n{marker}\nc {{}}\n"}
                )
                self.assertEqual(found, ["web/app.css: a conflict marker is left"])

    def test_a_file_that_is_not_text_and_neither_sides_is_reported(self):
        found = self.problems({"web/icon.png": b"\xff mine"}, {"web/icon.png": b"\xff theirs"}, {"web/icon.png": b"\xff other"})
        self.assertEqual(found, ["web/icon.png: neither the branch's nor main's, and not UTF-8 text, so it cannot be checked"])

    def test_a_link_that_is_neither_sides_is_reported(self):
        def link():
            (self.repo / "web/app.css").unlink()
            (self.repo / "web/app.css").symlink_to("other.css")

        found = self.problems({"web/app.css": "b {}\n"}, {"web/app.css": "c {}\n"}, link)
        self.assertEqual(found, ["web/app.css: neither the branch's nor main's, and not an ordinary file, so it cannot be checked"])

    def test_a_raised_version_fails(self):
        found = self.problems({"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, {TOML: toml("0.2.0"), "web/app.css": "b {}\n"})
        self.assertEqual(len(found), 1, found)
        self.assertTrue(found[0].startswith(f"`scripts/check-version.sh --unchanged {self.base}` fails: "), found[0])

    def test_a_raised_version_is_told_as_one_without_tomllib(self):
        with mock.patch.object(gate, "tomllib", None):
            self.test_a_raised_version_fails()

    def test_a_raised_version_hides_no_other_change_to_a_manifest(self):
        switched = toml("0.2.0") + "\n[lib]\ntest = false\n"
        spread = toml().replace('"0.1.0"', '"0.2.0\n[lib]\ntest = false\n"')
        for text in (switched, spread):
            with self.subTest(text), mock.patch.object(gate, "tomllib", None):
                self.build({"web/app.css": "b {}\n"}, {"web/other.css": "c {}\n"}, {TOML: text, "web/app.css": "b {}\n"})
                self.assert_refused(self.base, self.old, "tomllib")

    # ---- the red commits ------------------------------------------------------------------------------------------

    RED = "Tests\n\nFactory-Red: CLM-1\n\nCo-Authored-By: T <t@example.invalid>"

    def chain(self, parent: str, *steps: tuple) -> list[str]:
        """Commits one on the other from `parent`, each step its change and its message; each one's sha."""
        made = []
        for change, message in steps:
            parent = self.side(parent, change, message)
            made.append(parent)
        return made

    def rebased(self, branch: list[tuple], main: dict, resolution: list[tuple]) -> tuple[list[str], list[str], list[str]]:
        """The branch's commits and the resolution's, each a chain, and the gate's problems; with the two chains."""
        was = self.chain(self.old_base, *branch)
        self.old = was[-1]
        self.base = self.side(self.old_base, main, "main")
        now = self.chain(self.base, *resolution)
        return was, now, self.resolved()

    # A branch the review rejected once: tests, code, then tests that rewrite the first one and add another, and code.
    MINE = a_test("mine", "check(3);")
    REWRITTEN = a_test("mine", "check(6);")
    MORE = a_test("more", "check(7);")
    THEIRS = a_test("theirs", "check(4);")

    def rejected_once(self, *theirs: str) -> list[tuple]:
        """That branch; with `theirs`, as rebased over main's tests."""
        stub, done = "pub fn keep() { todo!() }\n", "pub fn keep() {}\npub fn add() {}\n"
        return [
            ({STREET: street(KEEPS, *theirs, self.MINE, product=stub)}, self.RED),
            ({STREET: street(KEEPS, *theirs, self.MINE, product=done)}, "Code"),
            ({STREET: street(KEEPS, *theirs, self.REWRITTEN, self.MORE, product=done)}, self.RED),
            ({STREET: street(KEEPS, *theirs, self.REWRITTEN, self.MORE, product=done + "pub fn more() {}\n")}, "More code"),
        ]

    def at_red(self, now: str, was: str, problem: str) -> str:
        return f"red commit {now[:12]} (was {was[:12]}): {problem}"

    def test_a_later_red_commit_may_rewrite_an_earlier_ones_test(self):
        main = {STREET: street(KEEPS, self.THEIRS)}
        _, _, found = self.rebased(self.rejected_once(), main, self.rejected_once(self.THEIRS))
        self.assertEqual(found, [])

    def test_a_red_commit_with_another_test_that_a_later_commit_restores_fails(self):
        branch = self.rejected_once()
        for restored_by in (1, 2):
            with self.subTest(restored_by=restored_by):
                self.setUp()
                resolution = self.rejected_once(self.THEIRS)
                bogus = a_test("mine", "panic!();")
                for at in range(restored_by):
                    files, message = resolution[at]
                    resolution[at] = ({STREET: files[STREET].replace(self.MINE, bogus)}, message)
                was, now, found = self.rebased(branch, {STREET: street(KEEPS, self.THEIRS)}, resolution)
                problems = (self.unlike(STREET, "mine"), self.differs(STREET))  # the test, and the block that holds it
                self.assertEqual(found, [self.at_red(now[0], was[0], p) for p in problems])

    def test_a_red_commit_with_other_test_code_or_checks_that_a_later_commit_restores_fails(self):
        failing = "    fn check(n: u8) {\n        panic!();\n    }\n"
        for path, spoilt in (
            (STREET, street(KEEPS, self.MINE, helper=failing)),
            (GUARD, guard("street", "map")),
        ):
            with self.subTest(path):
                self.setUp()
                tests, code = {STREET: street(KEEPS, self.MINE)}, {"web/app.css": "b {}\n"}
                restored = {path: self.START[path] if path == GUARD else tests[STREET]}
                was, now, found = self.rebased(
                    [(tests, self.RED), (code, "Code")],
                    {"web/other.css": "c {}\n"},
                    [({**tests, path: spoilt}, self.RED), ({**code, **restored}, "Code")],
                )
                self.assertEqual(found, [self.at_red(now[0], was[0], self.differs(path))])

    def test_a_red_commit_added_or_gone_fails(self):
        branch = self.rejected_once()
        files = [change for change, _ in branch]
        cases = {
            "gone": ([branch[0], branch[1], (files[2], "Tests"), branch[3]], 1),
            "added": ([branch[0], (files[1], self.RED), branch[2], branch[3]], 3),
        }
        for case, (resolution, count) in cases.items():
            with self.subTest(case):
                self.setUp()
                _, _, found = self.rebased(branch, {"web/other.css": "c {}\n"}, resolution)
                self.assertEqual(found, [f"the history has {count} red commits, and had 2 before the rebase"])

    def test_a_red_commit_that_names_another_issue_fails(self):
        branch = self.rejected_once()
        resolution = list(branch)
        resolution[0] = (branch[0][0], self.RED.replace("CLM-1", "CLM-2"))
        was, now, found = self.rebased(branch, {"web/other.css": "c {}\n"}, resolution)
        self.assertEqual(found, [self.at_red(now[0], was[0], "its Factory-Red line is not the one it had")])

    def test_another_number_of_red_commits_at_the_start_fails(self):
        # The red gate runs at the last of them: with fewer there, the later ones' tests would not be the ones it runs.
        first = ({STREET: street(KEEPS, self.MINE)}, self.RED)
        second = ({STREET: street(KEEPS, self.REWRITTEN)}, self.RED)
        code, between = ({"web/app.css": "b {}\n"}, "Code"), ({"web/extra.css": "d {}\n"}, "Between")
        for case, (branch, resolution, now_at, was_at) in {
            "a commit put between them": ([first, second, code], [first, between, second, code], 1, 2),
            "the commit between them gone": ([first, between, second, code], [first, second, code], 2, 1),
        }.items():
            with self.subTest(case):
                self.setUp()
                _, _, found = self.rebased(branch, {"web/other.css": "c {}\n"}, resolution)
                self.assertEqual(
                    found, [f"the history starts with {now_at} red commits, and started with {was_at} before the rebase"]
                )

    def test_a_dropped_commit_that_is_not_red_passes(self):
        branch = self.rejected_once()
        bumped = branch[:2] + [({TOML: toml("0.1.1")}, "Raise"), ({TOML: toml(), **branch[2][0]}, self.RED), branch[3]]
        _, _, found = self.rebased(bumped, {"web/other.css": "c {}\n"}, branch)
        self.assertEqual(found, [])

    def test_a_merge_commit_in_the_resolution_fails(self):
        branch = [({STREET: street(KEEPS, self.MINE)}, self.RED), ({"web/app.css": "b {}\n"}, "Code")]
        self.old = self.chain(self.old_base, *branch)[-1]
        self.base = self.side(self.old_base, {"web/other.css": "c {}\n"}, "main")
        red, code = self.chain(self.base, *branch)
        git(self.repo, "checkout", "-q", "--detach", red)
        git(self.repo, "merge", "-q", "--no-ff", "-m", "Merge", code)
        merge = git(self.repo, "rev-parse", "HEAD")
        self.assertEqual(self.resolved(), [f"{merge[:12]}: a merge commit, which a rebase does not make"])

    def test_a_branch_that_had_merged_main_into_itself_passes_rebased_flat(self):
        # Before the merge the first red commit stands on the old base; after it, the second on main's first commit.
        red = ({STREET: street(KEEPS, self.MINE)}, self.RED)
        first = self.chain(self.old_base, red, ({"web/app.css": "b {}\n"}, "Code"))
        theirs = {STREET: street(KEEPS, self.THEIRS)}
        early = self.side(self.old_base, theirs, "main")
        git(self.repo, "checkout", "-q", "--detach", first[-1])
        # It stops at the conflict, which the test resolves by hand: a merge that never started would leave no merge.
        merge = ["git", "merge", "-q", "--no-ff", "--no-commit", early]
        subprocess.run(merge, cwd=self.repo, env=identified(), capture_output=True)
        git(self.repo, "rev-parse", "--verify", "-q", "MERGE_HEAD")
        (self.repo / STREET).write_text(street(KEEPS, self.THEIRS, self.MINE), encoding="utf-8")
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", "Merge main")
        merged = git(self.repo, "rev-parse", "HEAD")
        later = {STREET: street(KEEPS, self.THEIRS, self.REWRITTEN)}
        self.old = self.side(merged, later, self.RED)
        self.base = self.side(early, {"web/other.css": "c {}\n"}, "more of main")
        self.chain(
            self.base,
            ({STREET: street(KEEPS, self.THEIRS, self.MINE)}, self.RED),
            ({"web/app.css": "b {}\n"}, "Code"),
            (later, self.RED),
        )
        self.assertEqual(self.resolved(), [])

    # ---- what is refused ------------------------------------------------------------------------------------------

    def assert_refused(self, base: str, old: str, why: str) -> None:
        judge = gate.Gate(self.repo)
        with self.assertRaisesRegex(gate.Refused, why):
            judge.resolved(base, old)

    def usual(self) -> None:
        self.build({STREET: street(KEEPS, SPLITS)}, {"web/app.css": "c {}\n"}, {STREET: street(KEEPS, SPLITS)})

    def test_a_head_not_on_the_new_base_is_refused(self):
        self.usual()
        git(self.repo, "checkout", "-q", "--detach", self.old)
        self.assert_refused(self.base, self.old, "is not a commit after the base")
        git(self.repo, "checkout", "-q", "--detach", self.base)
        self.assert_refused(self.base, self.old, "is not a commit after the base")

    def test_an_old_head_already_on_the_new_base_is_refused(self):
        # Given the resolution itself as the old head, every rule would compare it with itself and pass.
        self.usual()
        self.assert_refused(self.base, git(self.repo, "rev-parse", "HEAD"), "is not the head from before the rebase")

    def test_an_old_head_with_no_change_of_its_own_is_refused(self):
        self.usual()
        self.assert_refused(self.base, self.old_base, "holds no change of its own")

    def test_a_dirty_worktree_is_refused(self):
        self.usual()
        (self.repo / "web/new.css").write_text("x", encoding="utf-8")
        self.assert_refused(self.base, self.old, "uncommitted")

    def test_what_git_cannot_read_is_refused(self):
        self.usual()
        self.assert_refused(self.base, "no-such-rev", "git cannot read")
        self.assert_refused("no-such-rev", self.old, "git cannot read")

    def test_histories_with_no_common_commit_are_refused(self):
        self.usual()
        tree = git(self.repo, "rev-parse", f"{self.old}^{{tree}}")
        apart = git(self.repo, "commit-tree", tree, "-m", "apart")
        self.assert_refused(self.base, apart, "no single common commit")

    def test_a_check_script_that_cannot_run_is_refused(self):
        self.usual()
        judge = gate.Gate(self.repo, lambda cmd, cwd, env=None: (127, "sh: not found"))
        with self.assertRaisesRegex(gate.Refused, "could not run a tool"):
            judge.resolved(self.base, self.old)

    def test_the_command_reports_and_needs_no_database(self):
        self.usual()
        out = io.StringIO()
        with redirect_stdout(out), redirect_stderr(io.StringIO()):
            code = gate.main(["resolved", "--repo", str(self.repo), "--base", self.base, "--old", self.old])
        self.assertEqual((code, out.getvalue()), (0, "PASS resolved gate\n"))


class Commands(unittest.TestCase):
    def test_resolved_needs_the_old_head(self):
        err = io.StringIO()
        with redirect_stderr(err), self.assertRaises(SystemExit) as stopped:
            gate.main(["resolved", "--repo", ".", "--base", "HEAD"])
        self.assertEqual(stopped.exception.code, 2)
        self.assertIn("resolved needs --old", err.getvalue())

    def test_the_documentation_commands_are_the_workflows(self):
        workflow = (ROOT / ".github" / "workflows" / "docs.yml").read_text(encoding="utf-8")
        self.assertIn("run: " + " ".join(gate.DOCS_PRETTIER) + "\n        working-directory: tests/e2e", workflow)
        self.assertIn("run: " + " ".join(gate.DOCS_BUILD) + "\n        working-directory: website", workflow)

    def test_cargo_mutants_is_the_main_checkouts_from_any_worktree(self):
        common = subprocess.run(
            ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"], cwd=ROOT, check=True, capture_output=True, text=True
        ).stdout.strip()
        self.assertEqual(gate.MUTANTS, Path(common).parent / ".tools" / "bin" / "cargo-mutants")

    def test_the_rust_commands_are_the_justfiles(self):
        justfile = (ROOT / "justfile").read_text(encoding="utf-8")
        for command in (gate.CARGO_TEST, gate.WASM_BUILD):
            with self.subTest(command):
                self.assertIn(" ".join(command), justfile)

    def test_the_wasm_build_leaves_out_the_crates_ci_does_and_no_browser_test_runs_them(self):
        excluded = {crate for flag, crate in zip(gate.WASM_BUILD, gate.WASM_BUILD[1:]) if flag == "--exclude"}
        self.assertEqual(excluded, set(ci_changes.NOT_WASM))
        self.assertLessEqual(excluded, gate.NOT_BROWSER)


class SetupRecipe(unittest.TestCase):
    def test_just_setup_installs_the_cargo_mutants_the_tests_gate_pins_where_it_looks(self):
        # The gate reads the main checkout's .tools from any worktree, so setup installs there.
        justfile = (ROOT / "justfile").read_text()
        recipe = re.search(r"^setup:\n((?:    .*\n)+)", justfile, re.MULTILINE).group(1)
        main = '"$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")/.tools"'
        self.assertIn(f"    cargo install cargo-mutants --version {gate.MUTANTS_VERSION} --locked --root {main}\n", recipe)


if __name__ == "__main__":
    unittest.main()
