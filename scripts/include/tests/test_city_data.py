"""The city data an earlier run kept (scripts/ci/city_data.py), which postsubmit.yml's Build for deploy restores: `just test-scripts`.

The choice is tested on GitHub's answers as data; the command itself runs with a stand-in `gh` on the PATH, so no test
asks GitHub.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
SCRIPT = ROOT / "scripts" / "ci" / "city_data.py"
sys.path.insert(0, str(ROOT / "scripts" / "ci"))

import city_data  # noqa: E402


def artifact(run: int, created: str = "2026-12-01T00:00:00Z", branch: str = "main", fork: bool = False, expired: bool = False) -> dict:
    return {"expired": expired, "created_at": created,
            "workflow_run": {"id": run, "head_branch": branch, "repository_id": 1, "head_repository_id": 2 if fork else 1}}


class Newest(unittest.TestCase):
    def test_the_newest_of_mains_is_taken(self):
        found = [artifact(1, "2026-12-01T00:00:00Z"), artifact(3, "2026-12-03T00:00:00Z"), artifact(2, "2026-12-02T00:00:00Z")]
        self.assertEqual(city_data.newest(found), 3)

    def test_what_another_branch_or_a_fork_uploaded_is_never_taken(self):
        # A fork's pull request can upload any name, from a branch it calls main.
        self.assertIsNone(city_data.newest([artifact(1, branch="topic"), artifact(2, fork=True)]))

    def test_an_expired_one_is_passed_over(self):
        self.assertIsNone(city_data.newest([artifact(1, expired=True)]))

    def test_one_whose_run_is_not_told_is_passed_over(self):
        self.assertIsNone(city_data.newest([{"expired": False, "created_at": "x", "workflow_run": None}]))


class Command(unittest.TestCase):
    def run_with_gh(self, gh: str, existing: bool = False) -> tuple[subprocess.CompletedProcess, bool]:
        with tempfile.TemporaryDirectory() as tmp:
            fake = Path(tmp) / "gh"
            fake.write_text("#!/bin/sh\n" + gh, encoding="utf-8")
            fake.chmod(0o755)
            into = Path(tmp) / "data"
            if existing:
                into.mkdir()
            env = {**os.environ, "PATH": f"{tmp}:{os.environ['PATH']}", "GITHUB_REPOSITORY": "o/r"}
            done = subprocess.run([sys.executable, str(SCRIPT), "tiles-x", str(into)], env=env, capture_output=True, text=True)
            return done, into.exists()

    # `gh api` lists, `gh run download <run> ... --dir <into>` downloads (the folder is the last argument).
    @staticmethod
    def gh(download: str) -> str:
        listed = json.dumps({"artifacts": [artifact(7)]})
        return f"""case "$1" in
api) echo '{listed}' ;;
*) [ "$3" = 7 ] || exit 9; for into; do :; done; {download} ;;
esac
"""

    def test_what_is_found_is_downloaded_and_said(self):
        done, there = self.run_with_gh(self.gh('mkdir -p "$into"; echo downloaded'))
        self.assertEqual((done.returncode, done.stdout, there), (0, "name=tiles-x\nfound=true\n", True), done.stderr)

    def test_nothing_kept_says_so(self):
        done, there = self.run_with_gh("echo '{\"artifacts\": []}'\n")
        self.assertEqual((done.returncode, done.stdout, there), (0, "name=tiles-x\nfound=false\n", False), done.stderr)

    def test_github_that_cannot_be_asked_makes_it_anew(self):
        done, there = self.run_with_gh("echo 'HTTP 403' >&2\nexit 1\n")
        self.assertEqual((done.returncode, done.stdout, there), (0, "name=tiles-x\nfound=false\n", False))
        self.assertIn("403", done.stderr)

    def test_half_a_download_is_removed(self):
        done, there = self.run_with_gh(self.gh('mkdir -p "$into"; : > "$into/index.json"; exit 1'))
        self.assertEqual((done.returncode, done.stdout, there), (0, "name=tiles-x\nfound=false\n", False), done.stderr)

    def test_a_folder_that_was_there_is_left_after_a_failed_download(self):
        done, there = self.run_with_gh(self.gh("exit 1"), existing=True)
        self.assertEqual((done.stdout, there), ("name=tiles-x\nfound=false\n", True), done.stderr)


if __name__ == "__main__":
    unittest.main()
