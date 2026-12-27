"""Tests of check-version.sh: python3 -m unittest discover -s scripts -p 'test_*.py'."""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "check-version.sh"
EDITOR_TOML = "crates/cityloom_editor/Cargo.toml"


def manifest(version: str) -> str:
    return f'[package]\nname = "cityloom_editor"\nversion = "{version}"\n'


def bzl(version: str) -> str:
    return f'"""The product\'s version."""\n\nVERSION = "{version}"\n'


class CheckVersion(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.repo = Path(folder.name)
        self.git("init", "-q")
        (self.repo / "scripts").mkdir()
        shutil.copy2(SCRIPT, self.repo / "scripts" / SCRIPT.name)

    def git(self, *args: str) -> None:
        settings = ("-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false")
        subprocess.run(["git", *settings, *args], cwd=self.repo, check=True, capture_output=True)

    def write(self, files: dict[str, str | None]) -> None:
        """Writes these files, and removes those given as None."""
        for name, text in files.items():
            path = self.repo / name
            if text is None:
                path.unlink()
                continue
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")

    def commit(self, files: dict[str, str | None]) -> None:
        self.write(files)
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "c")
        self.git("branch", "-f", "base")

    def check(self, *args: str, **env: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [str(self.repo / "scripts" / SCRIPT.name), *args, "base"],
            env={**os.environ, **env},
            capture_output=True,
            text=True,
        )

    def passes(self, *args: str, **env: str) -> str:
        done = self.check(*args, **env)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip()

    def fails(self, *args: str, **env: str) -> str:
        done = self.check(*args, **env)
        self.assertNotEqual(done.returncode, 0, done.stdout)
        return done.stderr

    def test_a_base_without_version_bzl_is_read_from_the_editors_manifest(self) -> None:
        self.commit({EDITOR_TOML: manifest("1.2.3")})
        self.write({"version.bzl": bzl("1.2.4"), EDITOR_TOML: None})
        self.assertEqual(self.passes(), "version 1.2.3 -> 1.2.4")
        self.assertIn("version.bzl", self.fails("--unchanged"))

    def test_an_older_base_is_read_from_the_root_manifest(self) -> None:
        self.commit({"Cargo.toml": manifest("1.2.3")})
        self.write({"version.bzl": bzl("1.2.4")})
        self.assertEqual(self.passes(), "version 1.2.3 -> 1.2.4")

    def test_a_base_with_version_bzl_is_read_from_it(self) -> None:
        self.commit({"version.bzl": bzl("2.0.0"), EDITOR_TOML: manifest("1.0.0")})
        self.write({EDITOR_TOML: None})
        self.assertEqual(self.passes("--unchanged"), "version 2.0.0 unchanged")
        message = self.fails()
        self.assertIn("Bump the version in version.bzl", message)
        self.assertNotIn("cargo", message)

    def test_a_lower_version_fails(self) -> None:
        self.commit({"version.bzl": bzl("2.0.0")})
        self.write({"version.bzl": bzl("1.9.9")})
        self.fails()

    def test_a_release_line_leaves_the_version_as_it_is(self) -> None:
        self.commit({"version.bzl": bzl("2.0.0")})
        env = {"HEAD_REF": "alex/x", "PR_BODY": "Release: patch\r\n"}
        self.assertEqual(self.passes("--pull-request", **env), "version 2.0.0 unchanged")

    def test_an_update_bot_branch_leaves_the_version_whatever_it_quotes(self) -> None:
        self.commit({"version.bzl": bzl("2.0.0")})
        for branch in ["dependabot/npm_and_yarn/x", "renovate/bazel-modules-and-crates"]:
            env = {"HEAD_REF": branch, "PR_BODY": "Release: minor\nRelease: major\n"}
            self.assertEqual(self.passes("--pull-request", **env), "version 2.0.0 unchanged")

    def test_a_head_without_version_bzl_fails(self) -> None:
        self.commit({EDITOR_TOML: manifest("1.2.3")})
        self.fails("--unchanged")


if __name__ == "__main__":
    unittest.main()
