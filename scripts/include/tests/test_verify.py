"""`just verify` (scripts/ci/verify.py): the browser tests a branch's changes need, run before its pull request."""

from __future__ import annotations

import contextlib
import io
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts" / "ci"))

import verify  # noqa: E402


class Steps(unittest.TestCase):
    def test_a_change_to_shared_code_runs_the_three_tiers_whole(self):
        steps = verify.steps(verify.selection(["crates/cityloom_shared/src/shared/ports.rs"]))
        self.assertEqual([s.tier for s in steps], ["ui", "integration", "e2e"])
        self.assertEqual(steps[0].command, ["npx", "playwright", "test", "--project=ui"])
        self.assertEqual(steps[2].command, ["scripts/e2e-archive.sh"])

    def test_a_junction_change_runs_the_specs_of_every_page_too(self):
        # The eye-level button broke editors.spec.ts, not the specs of the pages it was added to.
        steps = verify.steps(verify.selection(["crates/cityloom_junction/src/junction/view/mod.rs"]))
        self.assertEqual([s.tier for s in steps], ["ui"])
        self.assertIn("tests/editors.spec.ts", steps[0].command)
        self.assertIn("tests/junction.spec.ts", steps[0].command)
        self.assertNotIn("tests/map.spec.ts", steps[0].command)

    def test_each_spec_goes_to_its_own_tier(self):
        steps = verify.steps(verify.selection(["tests/e2e/tests/sync.spec.ts", "tests/e2e/tests/serve.spec.ts"]))
        self.assertEqual(steps[0].command, ["npx", "playwright", "test", "--project=integration", "tests/sync.spec.ts"])
        self.assertEqual(steps[1].command, ["scripts/e2e-archive.sh", "tests/serve.spec.ts"])

    def test_only_the_integration_tier_needs_a_database(self):
        steps = verify.steps(verify.selection(["justfile"]))
        self.assertEqual([s.tier for s in steps if s.database], ["integration"])

    def test_documentation_and_unit_tests_run_nothing(self):
        for files in ([], ["website/docs/intro.md"], ["crates/cityloom_street/src/street/view/tests.rs"]):
            with self.subTest(files):
                self.assertEqual(verify.steps(verify.selection(files)), [])


class Changes(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.repo = Path(tmp.name)
        self.git("init", "-q", "-b", "main")
        self.write("crates/cityloom_editor/Cargo.toml", '[package]\nname = "cityloom_editor"\nversion = "1.0.0"\n')
        self.write("kept.rs", "a")
        self.commit()

    def git(self, *args: str) -> None:
        identity = ("-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false")
        subprocess.run(["git", *identity, *args], cwd=self.repo, check=True, capture_output=True)

    def write(self, name: str, text: str) -> None:
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def commit(self) -> None:
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "x")

    def test_committed_uncommitted_and_new_files_count_and_mains_own_do_not(self):
        self.git("checkout", "-q", "-b", "branch")
        self.write("committed.rs", "a")
        self.commit()
        self.git("checkout", "-q", "main")
        self.write("theirs.rs", "a")
        self.commit()
        self.git("checkout", "-q", "branch")
        self.write("kept.rs", "b")
        self.write("new.rs", "a")
        self.assertEqual(verify.changed("main", self.repo), ["committed.rs", "kept.rs", "new.rs"])

    def test_a_version_bump_alone_is_no_change(self):
        self.write("crates/cityloom_editor/Cargo.toml", '[package]\nname = "cityloom_editor"\nversion = "1.0.1"\n')
        self.assertEqual(verify.changed("main", self.repo), [])
        self.write("crates/cityloom_editor/Cargo.toml", '[package]\nname = "other"\nversion = "1.0.1"\n')
        self.assertEqual(verify.changed("main", self.repo), ["crates/cityloom_editor/Cargo.toml"])

    def test_a_deleted_file_counts(self):
        (self.repo / "kept.rs").unlink()
        self.assertEqual(verify.changed("main", self.repo), ["kept.rs"])

    def test_an_unknown_base_stops(self):
        with self.assertRaises(SystemExit):
            verify.changed("no-such-branch", self.repo)


class Run(unittest.TestCase):
    def test_every_tier_runs_after_a_failure_and_the_result_is_a_failure(self):
        ran = []

        def call(command, **_):
            ran.append(command)
            return 1 if "--project=ui" in command else 0

        steps = verify.steps(verify.selection(["justfile"]))
        with mock.patch.object(verify.subprocess, "call", call), mock.patch.dict("os.environ", {"DATABASE_URL": "x"}):
            self.assertEqual(verify.run(steps), {"ui": False, "integration": True, "e2e": True})
        self.assertEqual(ran[0], ["just", "build", "server", "e2e-fixtures"])

    def test_a_failed_build_runs_no_test(self):
        steps = verify.steps(verify.selection(["justfile"]))
        with mock.patch.object(verify.subprocess, "call", return_value=1) as call, self.assertRaises(SystemExit):
            verify.run(steps)
        self.assertEqual(call.call_count, 1)

    def test_only_the_integration_tier_is_given_the_database_and_each_runs_in_its_folder(self):
        ran = []

        def call(command, cwd, env=None):
            ran.append((cwd, env))
            return 0

        steps = verify.steps(verify.selection(["justfile"]))
        own = mock.patch.object(verify, "database", return_value=contextlib.nullcontext("postgres://own"))
        with mock.patch.object(verify.subprocess, "call", call), own, mock.patch.dict("os.environ", {"E2E_PORT": "8291"}):
            os.environ.pop("DATABASE_URL", None)
            verify.run(steps)
        self.assertEqual([env.get("DATABASE_URL") for _, env in ran[1:]], [None, "postgres://own", None])
        self.assertEqual({env["E2E_PORT"] for _, env in ran[1:]}, {"8291"})
        self.assertEqual([cwd for cwd, _ in ran[1:]], [ROOT / "tests/e2e", ROOT / "tests/e2e", ROOT])

    def test_no_database_fails_the_integration_tier_and_the_others_still_run(self):
        steps = verify.steps(verify.selection(["justfile"]))
        no_docker = subprocess.CalledProcessError(1, ["just", "db"], stderr="Cannot connect to the Docker daemon")
        with (
            mock.patch.object(verify.subprocess, "call", return_value=0),
            mock.patch.object(verify.subprocess, "run", side_effect=no_docker),
            mock.patch.dict("os.environ"),
        ):
            os.environ.pop("DATABASE_URL", None)
            self.assertEqual(verify.run(steps), {"ui": True, "integration": False, "e2e": True})


class Database(unittest.TestCase):
    def setUp(self):
        self.ran = []
        self.ready = 0

        def run(command, **_):
            self.ran.append(command)
            printed = "export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/cityloom\n"
            return mock.Mock(stdout=printed, returncode=self.ready if "pg_isready" in command else 0)

        for patch in (
            mock.patch.object(verify.subprocess, "run", run),
            mock.patch.object(verify.time, "sleep"),
            mock.patch.dict("os.environ"),
        ):
            patch.start()
            self.addCleanup(patch.stop)
        os.environ.pop("DATABASE_URL", None)

    def test_the_callers_is_used_as_it_is(self):
        os.environ["DATABASE_URL"] = "postgres://theirs"
        with verify.database() as url:
            self.assertEqual(url, "postgres://theirs")
        self.assertEqual(self.ran, [])

    def test_its_own_is_dropped_even_after_an_error(self):
        with self.assertRaises(KeyboardInterrupt), verify.database() as url:
            raise KeyboardInterrupt
        name = f"verify_{os.getpid()}"
        self.assertEqual(url, f"postgres://postgres:postgres@127.0.0.1:55432/{name}")
        self.assertEqual(self.ran[-1][2:], ["cityloom-db", "dropdb", "--force", "-U", "postgres", name])

    def test_a_postgres_that_never_answers_creates_nothing(self):
        self.ready = 1
        with self.assertRaises(verify.NoDatabase), verify.database():
            pass
        self.assertFalse(any("createdb" in command for command in self.ran))


class Main(unittest.TestCase):
    def main(self, *args: str, files: list[str], passed: dict[str, bool] | None = None) -> tuple[int, str, mock.Mock]:
        out = io.StringIO()
        with (
            mock.patch.object(verify, "changed", return_value=files) as changed,
            mock.patch.object(verify, "run", return_value=passed) as run,
            mock.patch.object(sys, "argv", ["verify.py", *args]),
            contextlib.redirect_stdout(out),
        ):
            code = verify.main()
        self.base = changed.call_args.args[0]
        return code, out.getvalue(), run

    def test_list_runs_nothing(self):
        code, out, run = self.main("--list", "--base", "main", files=["justfile"])
        self.assertEqual((code, self.base), (0, "main"))
        self.assertIn("ui: every spec", out)
        run.assert_not_called()

    def test_nothing_to_run_says_so(self):
        code, out, run = self.main(files=["CLAUDE.md"])
        self.assertEqual((code, self.base), (0, "origin/main"))
        self.assertIn("No browser test covers them.", out)
        run.assert_not_called()

    def test_one_failed_tier_fails(self):
        self.assertEqual(self.main(files=["justfile"], passed={"ui": True, "e2e": True})[0], 0)
        code, out, _ = self.main(files=["justfile"], passed={"ui": False, "e2e": True})
        self.assertEqual(code, 1)
        self.assertIn("ui: FAILED", out)


if __name__ == "__main__":
    unittest.main()
