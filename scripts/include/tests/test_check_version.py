"""What CI asks of the version (scripts/check-version.sh): `just test-scripts`.

A pull request into an integration branch leaves the version as it is (its body names the release level on a `Release:`
line), and the integration branch raises it once. Each test runs a copy of the script in a temporary git repository
whose base commit is at 0.1.0.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
SCRIPT = ROOT / "scripts" / "check-version.sh"
BASE_VERSION = "0.1.0"
RAISED_VERSION = "0.1.1"


class CheckVersion(unittest.TestCase):
    def status(self, head_version: str, *args: str, **env: str) -> int:
        """The script's exit status for a head at `head_version`, run as `check-version.sh <args> base`."""
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            # Neither the person's git configuration (signing, hooks) nor a GIT_DIR from a hook reaches this repository.
            clean = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
            clean.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")

            def git(*command: str) -> None:
                identity = ["-c", "user.name=Test", "-c", "user.email=test@example.com"]
                subprocess.run(["git", *identity, *command], cwd=repo, env=clean, check=True, capture_output=True)

            script = repo / "scripts" / "check-version.sh"
            script.parent.mkdir()
            shutil.copy(SCRIPT, script)
            cargo_toml = repo / "crates" / "cityloom_editor" / "Cargo.toml"
            cargo_toml.parent.mkdir(parents=True)

            def commit(version: str, message: str) -> None:
                cargo_toml.write_text(f'[package]\nname = "cityloom_editor"\nversion = "{version}"\n', encoding="utf-8")
                git("add", "-A")
                git("commit", "--allow-empty", "-m", message)

            git("init")
            commit(BASE_VERSION, "base")
            git("tag", "base")
            commit(head_version, "head")
            result = subprocess.run(
                [str(script), *args, "base"], env={**clean, **env}, capture_output=True, text=True, check=False
            )
            return result.returncode

    def assert_statuses(self, unchanged: int, raised: int, *args: str, **env: str) -> None:
        for head_version, expected in ((BASE_VERSION, unchanged), (RAISED_VERSION, raised)):
            with self.subTest(head_version=head_version):
                self.assertEqual(self.status(head_version, *args, **env), expected)

    def test_default_needs_a_higher_version(self) -> None:
        self.assert_statuses(1, 0)

    def test_unchanged_refuses_a_raised_version(self) -> None:
        self.assert_statuses(0, 1, "--unchanged")

    def test_an_integration_branch_must_raise_it(self) -> None:
        self.assert_statuses(1, 0, "--pull-request", HEAD_REF="integration/20261128-1200", PR_BODY="Release: patch")

    def test_a_release_line_means_unchanged(self) -> None:
        self.assert_statuses(0, 1, "--pull-request", HEAD_REF="alex/topic", PR_BODY="x\r\nRelease: minor\r\ny")

    def test_a_dependabot_branch_leaves_the_version(self) -> None:
        # Dependabot can neither raise the version nor write a Release: line. Its description quotes the dependency's
        # release notes, so whatever lines they hold do not count.
        for body in ("Bumps tokio.", "Release: patch\r\nRelease: minor"):
            with self.subTest(body=body):
                self.assert_statuses(0, 1, "--pull-request", HEAD_REF="dependabot/cargo/tokio-1.54.2", PR_BODY=body)

    def test_no_release_line_is_as_before(self) -> None:
        self.assert_statuses(1, 0, "--pull-request", HEAD_REF="alex/topic", PR_BODY="Releases: patch")

    def test_only_ascii_space_may_follow_the_level_in_any_locale(self) -> None:
        # In a UTF-8 locale [[:space:]] would take the em space: the factory's batch script does not.
        self.assert_statuses(
            1, 0, "--pull-request", HEAD_REF="alex/topic", PR_BODY="Release: patch\u2003", LC_ALL="C.UTF-8"
        )

    def test_two_different_release_lines_fail(self) -> None:
        # Both heads: at the base's version alone, falling back to the "higher" rule would fail too.
        self.assert_statuses(1, 1, "--pull-request", HEAD_REF="alex/topic", PR_BODY="Release: patch\r\nRelease: minor")

    def test_the_same_release_line_twice_means_unchanged(self) -> None:
        self.assert_statuses(0, 1, "--pull-request", HEAD_REF="alex/topic", PR_BODY="Release: patch\r\nRelease: patch")


if __name__ == "__main__":
    unittest.main()
