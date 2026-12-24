"""The software factory's batch script (.claude/factory/batch.py): `just test-scripts`.

A small agent merges the approved pull requests onto an integration branch, so every mechanical decision is the
script's: whether a head conflicts beyond the editor's version line, the merge, each pull request's release level and
the one version bump. These tests pin them. git is real, in a throwaway repository that neither the person's git
configuration nor a hook's GIT_DIR reaches.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / ".claude" / "factory"))

import batch  # noqa: E402
import gate  # noqa: E402

SCRIPT = ROOT / ".claude" / "factory" / "batch.py"
TOML = "crates/cityloom_editor/Cargo.toml"
LOCK = "Cargo.lock"
CODE = "crates/cityloom_editor/src/lib.rs"
BASE_VERSION = "0.116.14"
NEVER_FETCHED = "0123456789abcdef0123456789abcdef01234567"


def toml(version: str = BASE_VERSION, serde: str = "1.0.0", extra: str = "") -> str:
    return (
        f'[package]\nname = "cityloom_editor"\nversion = "{version}"\nedition = "2024"\n\n'
        f'[dependencies]\nany_spawner = "0.3.0"\njs-sys = "0.3.107"\nserde = "{serde}"\n{extra}'
    )


def lock(version: str = BASE_VERSION, serde: str = "1.0.0") -> str:
    return (
        f'version = 4\n\n[[package]]\nname = "cityloom_editor"\nversion = "{version}"\n'
        f'dependencies = [\n "any_spawner",\n "serde",\n]\n\n[[package]]\nname = "serde"\nversion = "{serde}"\n'
    )


def versions(version: str, **changes: str) -> dict[str, str]:
    """Both version files at `version`."""
    return {TOML: toml(version, **changes), LOCK: lock(version, **changes)}


class Repository(unittest.TestCase):
    """A repository whose `main` has one commit, `self.base`, with both version files at BASE_VERSION."""

    def setUp(self) -> None:
        clean = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        clean.update(
            GIT_CONFIG_GLOBAL=os.devnull,
            GIT_CONFIG_NOSYSTEM="1",
            GIT_AUTHOR_NAME="t",
            GIT_AUTHOR_EMAIL="t@example.invalid",
            GIT_COMMITTER_NAME="t",
            GIT_COMMITTER_EMAIL="t@example.invalid",
        )
        environment = mock.patch.dict(os.environ, clean, clear=True)
        environment.start()
        self.addCleanup(environment.stop)
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.repo = self.folder / "repo"
        self.repo.mkdir()
        self.git("init", "-q", "-b", "main")
        self.base = self.commit({**versions(BASE_VERSION), CODE: "// base\n"}, "base")

    def git(self, *args: str) -> str:
        return subprocess.run(["git", *args], cwd=self.repo, check=True, capture_output=True, text=True).stdout.strip()

    def commit(self, files: dict[str, str | None], message: str) -> str:
        """Writes the files (None deletes one) and commits them."""
        for name, text in files.items():
            path = self.repo / name
            if text is None:
                path.unlink()
                continue
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(text.encode("utf-8"))
        self.git("add", "-A")
        self.git("commit", "-q", "-m", message)
        return self.git("rev-parse", "HEAD")

    def branch(self, name: str, files: dict[str, str | None], start: str | None = None) -> str:
        """A branch of one commit from `start` (the base), leaving `main` checked out; its head."""
        self.git("checkout", "-q", "-b", name, start or self.base)
        head = self.commit(files, name)
        self.git("checkout", "-q", "main")
        return head

    def read(self, name: str) -> str:
        return (self.repo / name).read_bytes().decode("utf-8")

    def cli(self, command: str, *args: str) -> tuple[int, str]:
        done = subprocess.run(
            [sys.executable, str(SCRIPT), command, "--repo", str(self.repo), *args], capture_output=True, text=True
        )
        return done.returncode, done.stdout.strip()


def state(case: Repository) -> tuple[str, str]:
    return case.git("rev-parse", "HEAD"), case.git("status", "--porcelain", "--untracked-files=all")


class Conflicts(Repository):
    def test_version_lines_alone_are_no_conflict(self) -> None:
        theirs = self.branch("pr", versions("0.116.15"))
        ours = self.commit(versions("0.117.0"), "main moved")
        before = state(self)
        self.assertEqual(batch.conflicts(self.repo, ours, theirs), [])
        self.assertEqual(self.cli("conflicts", "--ours", "main", "--theirs", theirs), (0, "clean"))
        self.assertEqual(state(self), before)

    def test_a_dependency_beside_the_version_is_a_real_conflict(self) -> None:
        theirs = self.branch("pr", {TOML: toml("0.116.15", serde="1.0.2")})
        ours = self.commit({TOML: toml("0.117.0", serde="1.0.1")}, "main moved")
        self.assertEqual(batch.conflicts(self.repo, ours, theirs), [TOML])
        self.assertEqual(self.cli("conflicts", "--ours", ours, "--theirs", theirs), (1, TOML))

    def test_every_conflicting_path_is_named_and_a_version_file_alone_is_not(self) -> None:
        theirs = self.branch("pr", {**versions("0.116.15"), CODE: "// theirs\n"})
        ours = self.commit({**versions("0.117.0"), CODE: "// ours\n"}, "main moved")
        self.assertEqual(batch.conflicts(self.repo, ours, theirs), [CODE])

    def test_modify_delete_is_a_real_conflict(self) -> None:
        theirs = self.branch("pr", {LOCK: None})
        ours = self.commit({LOCK: lock("0.117.0")}, "main moved")
        self.assertEqual(batch.conflicts(self.repo, ours, theirs), [LOCK])

    def test_add_add_is_a_real_conflict(self) -> None:
        base = self.commit({LOCK: None}, "no lock")
        theirs = self.branch("pr", {LOCK: lock("0.116.15")}, start=base)
        ours = self.commit({LOCK: lock("0.117.0")}, "main moved")
        self.assertEqual(batch.conflicts(self.repo, ours, theirs), [LOCK])

    def test_an_unknown_sha_is_refused(self) -> None:
        before = state(self)
        for command, args in (
            ("conflicts", ("--ours", "main", "--theirs", NEVER_FETCHED)),
            ("conflicts", ("--ours", NEVER_FETCHED, "--theirs", "main")),
            ("merge", ("--head", NEVER_FETCHED, "--message", "m")),
        ):
            with self.subTest(command=command, args=args):
                status, out = self.cli(command, *args)
                self.assertEqual(status, 2)
                self.assertRegex(out, f"^REFUSED .*{NEVER_FETCHED}")
        with self.assertRaises(gate.Refused):
            batch.conflicts(self.repo, "main", NEVER_FETCHED)
        with self.assertRaises(gate.Refused):
            batch.merge(self.repo, NEVER_FETCHED, "m")
        self.assertEqual(state(self), before)

    def test_histories_with_nothing_in_common_are_refused(self) -> None:
        self.git("checkout", "-q", "--orphan", "other")
        other = self.commit({CODE: "// other\n"}, "unrelated")
        status, out = self.cli("conflicts", "--ours", "main", "--theirs", other)
        self.assertEqual(status, 2)
        self.assertTrue(out.startswith("REFUSED "), out)

    def test_a_repository_that_is_not_there_is_refused(self) -> None:
        self.repo = self.folder / "gone"
        status, out = self.cli("conflicts", "--ours", "main", "--theirs", "main")
        self.assertEqual(status, 2)
        self.assertTrue(out.startswith("REFUSED "), out)


def page(number: int) -> str:
    """A file long and distinct enough that git follows it through a rename."""
    return f"line of file {number}\n" * 20


class ConflictsWithoutStages(Repository):
    """Conflicts that git reports only in its messages, beside a version conflict that does have stages."""

    def sides(
        self, base: dict[str, str | None], theirs: dict[str, str | None], ours: dict[str, str | None]
    ) -> tuple[str, str]:
        """`main` and a pull request from a common commit, each also raising the version."""
        start = self.commit(base, "common")
        head = self.branch("pr", {**versions("0.116.15"), **theirs}, start=start)
        return self.commit({**versions("0.117.0"), **ours}, "main moved"), head

    def assert_real(self, ours: str, head: str, paths: list[str]) -> None:
        with self.assertRaises(subprocess.CalledProcessError):
            self.git("merge", "--no-commit", head)
        self.git("merge", "--abort")
        before = state(self)
        self.assertEqual(batch.conflicts(self.repo, ours, head), paths)
        self.assertEqual(self.cli("conflicts", "--ours", ours, "--theirs", head), (1, "\n".join(paths)))
        self.assertEqual(batch.merge(self.repo, head, "m"), paths)
        self.assertEqual(self.cli("merge", "--head", head, "--message", "m"), (1, "\n".join(paths)))
        self.assertEqual(state(self), before)
        self.assertEqual(before, (ours, ""))

    def test_a_directory_split_in_two_is_a_real_conflict(self) -> None:
        ours, head = self.sides(
            {"d/a": page(1), "d/b": page(2)},
            {"d/new": "new\n"},
            {"d/a": None, "d/b": None, "x/a": page(1), "y/b": page(2)},
        )
        self.assert_real(ours, head, ["d"])

    def test_two_files_renamed_with_their_folders_onto_one_path_are_a_real_conflict(self) -> None:
        ours, head = self.sides(
            {"d/a": page(1), "e/b": page(2)},
            {"d/new": "from d\n", "e/new": "from e\n"},
            {"d/a": None, "e/b": None, "z/a": page(1), "z/b": page(2)},
        )
        self.assert_real(ours, head, ["d/new", "e/new", "z/new"])

    def test_a_kind_of_message_the_script_does_not_know_is_refused(self) -> None:
        """Set so, git moves a new file along with its renamed folder, and says so in a kind that is no conflict's."""
        ours, head = self.sides({"d/a": page(1)}, {"d/new": "new\n"}, {"d/a": None, "z/a": page(1)})
        self.git("config", "merge.directoryRenames", "true")
        before = state(self)
        status, out = self.cli("merge", "--head", head, "--message", "m")
        self.assertEqual(status, 2)
        self.assertRegex(out, "^REFUSED .*Path updated due to directory rename")
        with self.assertRaises(gate.Refused):
            batch.conflicts(self.repo, ours, head)
        self.assertEqual(state(self), before)


    def test_output_that_does_not_say_what_conflicts_is_refused(self) -> None:
        """No git here writes these; should one, nothing is merged, though the version conflict beside it could be
        settled. The unmerged paths are git's own, and the messages are made up."""
        head = self.branch("pr", versions("0.116.15"))
        ours = self.commit(versions("0.117.0"), "main moved")
        run = batch._run
        output = run(self.repo, "merge-tree", "--write-tree", "-z", ours, head).stdout
        unmerged = output[: output.index(b"\0\0") + 2]
        settled = b"1\0Cargo.lock\0CONFLICT (contents)\0text\0"
        for what, made_up in (
            ("no message", unmerged),
            ("only a note", unmerged + b"1\0Cargo.lock\0Auto-merging\0text\0"),
            ("a conflict of no path", unmerged + settled + b"0\0CONFLICT (new)\0text\0"),
            ("contents of no path", unmerged + settled + b"0\0CONFLICT (contents)\0text\0"),
            ("a record cut short", unmerged + settled + b"3\0a\0CONFLICT (new)\0"),
            ("no count", unmerged + settled + b"a\0CONFLICT (new)\0text\0"),
            ("no end of the unmerged paths", unmerged[:-1]),
            ("no unmerged path and no message", unmerged[: unmerged.index(b"\0") + 1] + b"\0"),
        ):
            with self.subTest(what=what):
                self.git("reset", "-q", "--hard", ours)  # a case wrongly merged does not hide the next one
                done = subprocess.CompletedProcess([], 1, made_up, b"")

                def fake(repo: Path, *args: str, **kwargs: object) -> subprocess.CompletedProcess:
                    return done if args[0] == "merge-tree" else run(repo, *args, **kwargs)

                with mock.patch.object(batch, "_run", fake):
                    with self.assertRaises(gate.Refused):
                        batch.merge(self.repo, head, "m")
                self.assertEqual(state(self), (ours, ""))


class EditorsVersionLine(Repository):
    """Only the version line of the [package] table is the editor's; another table's is never touched."""

    TABLE = '\n[dependencies.foo]\nversion = "1.0"\n'

    def assert_real(self, theirs: str, ours: str) -> None:
        start = self.commit({TOML: toml(extra=self.TABLE)}, "common")
        head = self.branch("pr", {TOML: theirs}, start=start)
        tip = self.commit({TOML: ours}, "main moved")
        self.assertEqual(batch.conflicts(self.repo, tip, head), [TOML])
        self.assertEqual(batch.merge(self.repo, head, "m"), [TOML])
        self.assertEqual(state(self), (tip, ""))
        self.assertEqual(self.read(TOML), ours)

    def test_a_side_without_the_packages_version_is_a_real_conflict(self) -> None:
        theirs = toml(extra=self.TABLE).replace(f'version = "{BASE_VERSION}"', "version.workspace = true")
        self.assert_real(theirs, toml("0.117.0", extra=self.TABLE))

    def test_a_second_package_table_is_a_real_conflict(self) -> None:
        second = '\n[package]\nversion = "0.0.1"\n'
        self.assert_real(toml("0.116.15", extra=self.TABLE + second), toml("0.117.0", extra=self.TABLE))

    def test_a_second_editor_entry_in_the_lock_is_a_real_conflict(self) -> None:
        second = '\n[[package]]\nname = "cityloom_editor"\nversion = "0.0.1"\n'
        head = self.branch("pr", {LOCK: lock("0.116.15") + second})
        tip = self.commit({LOCK: lock("0.117.0")}, "main moved")
        self.assertEqual(batch.conflicts(self.repo, tip, head), [LOCK])

    def test_a_git_without_the_diff_option_still_settles_the_version(self) -> None:
        """merge-file knows --diff-algorithm from git 2.44; an older one answers 129."""
        head = self.branch("pr", versions("0.116.15"))
        tip = self.commit(versions("0.117.0"), "main moved")
        run = batch._run

        def older(repo: Path, *args: str, **kwargs: object) -> subprocess.CompletedProcess:
            if "--diff-algorithm=histogram" in args:
                return subprocess.CompletedProcess(args, 129, b"", b"error: unknown option")
            return run(repo, *args, **kwargs)

        with mock.patch.object(batch, "_run", older):
            self.assertEqual(batch.conflicts(self.repo, tip, head), [])

    def test_a_table_above_the_package_keeps_its_version(self) -> None:
        def above(version: str) -> str:
            return '[workspace.metadata.tool]\nversion = "9.9.9"\n\n' + toml(version)

        start = self.commit({TOML: above(BASE_VERSION)}, "common")
        head = self.branch("pr", {TOML: above("0.116.15")}, start=start)
        tip = self.commit({TOML: above("0.117.0")}, "main moved")
        self.assertEqual(batch.merge(self.repo, head, "m"), [])
        self.assertEqual(self.read(TOML), above("0.117.0"))
        self.assertEqual(batch.bump(self.repo, tip, ["patch"]), "0.117.1")
        self.assertEqual(self.read(TOML), above("0.117.1"))

    def test_bump_refuses_a_file_whose_package_has_no_version(self) -> None:
        text = '[package]\nname = "cityloom_editor"\nversion.workspace = true\n' + self.TABLE
        self.commit({TOML: text}, "no version of its own")
        for base in ("HEAD", self.base):
            with self.subTest(base=base):
                with self.assertRaises(gate.Refused):
                    batch.bump(self.repo, base, ["patch"])
                self.assertEqual(self.read(TOML), text)

    def test_lines_that_only_gits_own_diff_calls_a_conflict_are_one(self) -> None:
        """git's merge compares with the histogram algorithm; Myers, merge-file's own, merges these cleanly."""

        def text(version: str, letters: str) -> str:
            return toml(version) + "\n[package.metadata.letters]\n" + "".join(f"{letter}\n" for letter in letters)

        start = self.commit({TOML: text(BASE_VERSION, "abaa")}, "common")
        head = self.branch("pr", {TOML: text("0.116.15", "aa")}, start=start)
        tip = self.commit({TOML: text("0.117.0", "aab")}, "main moved")
        self.assertEqual(batch.conflicts(self.repo, tip, head), [TOML])


class Merge(Repository):
    def test_merge_keeps_our_version_and_theirs_otherwise(self) -> None:
        head = self.branch("pr", {**versions("0.116.15", serde="1.0.2"), CODE: "// theirs\n"})
        ours = self.commit({**versions("0.117.0"), "web/new.js": "// ours\n"}, "main moved")
        self.assertEqual(batch.merge(self.repo, head, "Merge the pull request"), [])
        self.assertEqual(self.read(TOML), toml("0.117.0", serde="1.0.2"))
        self.assertEqual(self.read(LOCK), lock("0.117.0", serde="1.0.2"))
        self.assertEqual(self.read(CODE), "// theirs\n")
        self.assertEqual(self.read("web/new.js"), "// ours\n")
        self.git("merge-base", "--is-ancestor", head, "HEAD")
        self.assertEqual(self.git("rev-list", "--parents", "-n", "1", "HEAD").split()[1:], [ours, head])
        self.assertEqual(self.git("log", "-1", "--format=%B"), "Merge the pull request")
        self.assertEqual(self.git("symbolic-ref", "--short", "HEAD"), "main")
        self.assertEqual(state(self)[1], "")

    def test_a_merge_with_nothing_to_resolve_still_makes_a_merge_commit(self) -> None:
        head = self.branch("pr", {CODE: "// theirs\n"})
        status, out = self.cli("merge", "--head", head, "--message", "m")
        self.assertEqual((status, out), (0, f"merged {self.git('rev-parse', 'HEAD')}"))
        self.assertEqual(self.git("rev-list", "--parents", "-n", "1", "HEAD").split()[1:], [self.base, head])
        self.assertEqual(state(self)[1], "")

    def test_a_head_already_in_the_branch_adds_no_commit(self) -> None:
        ours = self.commit({CODE: "// more\n"}, "main moved")
        self.assertEqual(self.cli("merge", "--head", self.base, "--message", "m"), (0, f"merged {ours}"))
        self.assertEqual(state(self), (ours, ""))

    def test_a_real_conflict_leaves_the_branch_as_it_was(self) -> None:
        head = self.branch("pr", {**versions("0.116.15"), CODE: "// theirs\n"})
        self.commit({**versions("0.117.0"), CODE: "// ours\n"}, "main moved")
        before = state(self)
        self.assertEqual(batch.merge(self.repo, head, "m"), [CODE])
        self.assertEqual(self.cli("merge", "--head", head, "--message", "m"), (1, CODE))
        self.assertEqual(state(self), before)
        self.assertEqual(self.read(CODE), "// ours\n")
        self.assertFalse((self.repo / ".git" / "MERGE_HEAD").exists())

    def test_a_resolution_git_remembers_is_not_applied(self) -> None:
        """rerere would put into `main` a resolution that nobody approved."""
        self.git("config", "rerere.enabled", "true")
        self.git("config", "rerere.autoupdate", "true")
        head = self.branch("pr", {CODE: "// theirs\n"})
        ours = self.commit({CODE: "// ours\n"}, "main moved")
        with self.assertRaises(subprocess.CalledProcessError):
            self.git("merge", head)
        self.commit({CODE: "// remembered\n"}, "resolved by hand")
        self.git("reset", "-q", "--hard", ours)
        with self.assertRaises(subprocess.CalledProcessError):
            self.git("merge", head)
        self.assertEqual(self.read(CODE), "// remembered\n", "git itself applies it")
        self.git("reset", "-q", "--hard", ours)
        self.assertEqual(batch.merge(self.repo, head, "m"), [CODE])
        self.assertEqual(state(self), (ours, ""))

    def test_only_a_full_commit_id_is_merged(self) -> None:
        """A name may point at commits pushed since the approval."""
        first = self.branch("pr", {CODE: "// theirs\n"})
        self.git("checkout", "-q", "pr")
        head = self.commit({CODE: "// pushed since\n"}, "more")
        self.git("checkout", "-q", "main")
        (self.repo / ".git" / "FETCH_HEAD").write_text(f"{head}\t\tbranch 'pr' of .\n", encoding="utf-8")
        self.git("tag", "-a", "-m", "a tag", "tagged", head)
        self.assertNotEqual(first, head)
        before = state(self)
        for name in ("pr", "FETCH_HEAD", "pr~1", "HEAD~0", head[:12], self.git("rev-parse", "tagged")):
            with self.subTest(name=name):
                status, out = self.cli("merge", "--head", name, "--message", "m")
                self.assertEqual(status, 2)
                self.assertRegex(out, "^REFUSED .*full commit id")
                with self.assertRaises(gate.Refused):
                    batch.merge(self.repo, name, "m")
                self.assertEqual(state(self), before)
        self.assertEqual(batch.merge(self.repo, head.upper(), "m"), [])
        self.assertEqual(self.git("rev-parse", "HEAD^2"), head)

    def test_a_dirty_worktree_is_refused(self) -> None:
        head = self.branch("pr", {CODE: "// theirs\n"})
        for name in (CODE, "untracked.txt"):
            with self.subTest(name=name):
                (self.repo / name).write_text("// not committed\n", encoding="utf-8")
                before = state(self)
                status, out = self.cli("merge", "--head", head, "--message", "m")
                self.assertEqual(status, 2)
                self.assertRegex(out, "^REFUSED .*uncommitted")
                self.assertEqual(state(self), before)
                self.git("checkout", "-q", "--", ".")
                self.git("clean", "-qfd")


class Level(Repository):
    def level(self, head: str, body: str = "") -> str:
        return batch.level(self.repo, "main", head, body)

    def level_cli(self, head: str, body: str) -> tuple[int, str]:
        path = self.folder / "body.md"
        path.write_bytes(body.encode("utf-8"))
        return self.cli("level", "--base", "main", "--head", head, "--body-file", str(path))

    def test_level_reads_the_release_line_with_crlf(self) -> None:
        head = self.branch("pr", {CODE: "// theirs\n"})
        body = "What it does.\r\n\r\nRelease: minor\r\nMore.\r\n"
        self.assertEqual(self.level(head, body), "minor")
        self.assertEqual(self.level_cli(head, body), (0, "minor"))

    def test_the_release_line_wins_over_the_branchs_bump(self) -> None:
        head = self.branch("pr", {**versions("0.116.15"), CODE: "// theirs\n"})
        self.assertEqual(self.level(head, "Release: minor\nRelease: minor\n"), "minor")

    def test_only_a_release_line_as_check_version_reads_it_counts(self) -> None:
        head = self.branch("pr", {**versions("0.116.15"), CODE: "// theirs\n"})
        for body in (
            " Release: minor",
            "Release:  minor",
            "release: minor",
            "Release: minor.",
            "Release: minors",
            "Release: <level>",
            "text\rRelease: minor",  # a lone CR ends no line for check-version.sh
            "Release: minor Release: major.",
        ):
            with self.subTest(body=body):
                self.assertEqual(self.level(head, body), "patch")
                self.assertEqual(self.level_cli(head, body), (0, "patch"))

    def test_the_release_line_is_read_as_check_version_reads_it(self) -> None:
        head = self.branch("pr", {**versions("0.116.15"), CODE: "// theirs\n"})
        script = self.repo / "scripts" / "check-version.sh"
        script.parent.mkdir()
        shutil.copy(ROOT / "scripts" / "check-version.sh", script)
        for body in (
            "Release: minor",
            "Release: minor \t\r\nmore",
            "Release: minor\f\v",
            "Release: minor\x1f",  # a space to Python's \s, not to [[:space:]]
            "Release: minor\u00a0.",
            "Release: minor\u2003",
            "Release:\tminor",
            "Release: minor # why",
            "\ufeffRelease: minor",
            "Release: minor\rRelease: major",
            "Release: Minor",
        ):
            with self.subTest(body=body):
                # At the base's version the script passes only a description whose line it reads.
                # A UTF-8 locale, where [[:space:]] would take Unicode's spaces.
                environment = {**os.environ, "LC_ALL": "C.UTF-8", "HEAD_REF": "alex/topic", "PR_BODY": body}
                done = subprocess.run([str(script), "--pull-request", "main"], env=environment, capture_output=True)
                self.assertEqual(self.level(head, body), "minor" if done.returncode == 0 else "patch")

    def test_disagreeing_release_lines_fail(self) -> None:
        head = self.branch("pr", {CODE: "// theirs\n"})
        body = "Release: patch\r\nRelease: minor\r\n"
        with self.assertRaises(batch.No):
            self.level(head, body)
        status, out = self.level_cli(head, body)
        self.assertEqual(status, 1)
        self.assertIn("minor patch", out)

    def test_without_a_line_the_level_is_the_branchs_own_bump(self) -> None:
        for version, expected in (("0.116.15", "patch"), ("0.117.0", "minor"), ("1.0.0", "major")):
            with self.subTest(expected=expected):
                head = self.branch(expected, {**versions(version), CODE: "// theirs\n"})
                self.assertEqual(self.level(head), expected)
        self.assertEqual(self.level(self.branch("docs", {"docs/page.md": "words\n"})), "none")

    def test_the_bump_is_counted_from_the_merge_base(self) -> None:
        head = self.branch("pr", {"docs/page.md": "words\n"})
        self.commit({**versions("0.117.0"), CODE: "// ours\n"}, "main moved")
        self.assertEqual(self.level(head), "none")

    def test_a_version_change_alone_is_no_product_code(self) -> None:
        head = self.branch("pr", {"docs/page.md": "words\n"})
        self.assertEqual(self.level(head, "Release: none"), "none")
        bumped = self.branch("bump", versions("0.116.15"))
        self.assertEqual(self.level(bumped, "Release: none"), "none")

    def test_none_for_product_code_fails(self) -> None:
        head = self.branch("pr", {CODE: "// theirs\n"})
        dependency = self.branch("dependency", {TOML: toml(serde="1.0.2")})
        for sha, body in ((head, ""), (head, "Release: none"), (dependency, "")):
            with self.subTest(sha=sha, body=body):
                with self.assertRaises(batch.No):
                    self.level(sha, body)
        status, out = self.level_cli(head, "")
        self.assertEqual(status, 1)
        self.assertIn("product code", out)

    def test_a_version_that_went_down_fails(self) -> None:
        head = self.branch("pr", {**versions("0.116.13"), CODE: "// theirs\n"})
        with self.assertRaises(batch.No):
            self.level(head)

    def test_an_unknown_revision_or_no_body_file_is_refused(self) -> None:
        status, out = self.level_cli(NEVER_FETCHED, "Release: patch")
        self.assertEqual(status, 2)
        self.assertRegex(out, f"^REFUSED .*{NEVER_FETCHED}")
        status, out = self.cli(
            "level", "--base", "main", "--head", "main", "--body-file", str(self.folder / "no-body.md")
        )
        self.assertEqual(status, 2)
        self.assertTrue(out.startswith("REFUSED "), out)


class PastConflict(Repository):
    """Whether a pull request's head got past a real conflict with main, told from the heads a review read: the product
    owner may not accept one that did."""

    def reviewed_pr(self) -> str:
        """The head the first review read: one commit on the base, changing the editor's code."""
        return self.branch("pr", {CODE: "// theirs\n"})

    def rebased(self, name: str, files: dict[str, str | None]) -> str:
        """The branch made again on today's main, as a rebase leaves it."""
        return self.branch(name, files, start="main")

    def past(self, head: str, *reviewed: str) -> tuple[int, str]:
        args = [part for sha in reviewed for part in ("--reviewed", sha)]
        return self.cli("past-conflict", "--main", "main", "--head", head, *args)

    def assert_refused(self, head: str, reviewed: list[str], conflicting: str, main: str, path: str = CODE) -> None:
        self.assertEqual(self.past(head, *reviewed), (1, f"{conflicting} conflicts with {main}: {path}"))

    def test_an_ordinary_pull_request_never_got_past_one(self) -> None:
        first = self.reviewed_pr()
        self.assertEqual(self.past(first, first), (0, "none"))
        self.commit({"README.md": "unrelated\n"}, "main moved")
        self.assertEqual(self.past(first, first), (0, "none"))
        again = self.rebased("again", {CODE: "// theirs\n"})
        self.assertEqual(self.past(again, first), (0, "none"))
        self.assertEqual(self.past(again, first, again), (0, "none"))

    def test_a_rebase_past_the_version_line_alone_is_none(self) -> None:
        first = self.branch("pr", {**versions("0.116.15"), CODE: "// theirs\n"})
        self.commit(versions("0.117.0"), "a batch raised the version")
        settled = self.rebased("settled", {CODE: "// theirs\n"})
        self.assertEqual(self.past(settled, first), (0, "none"))
        self.assertEqual(self.past(settled, first, settled), (0, "none"))

    def test_a_conflict_the_head_has_not_got_past_is_none(self) -> None:
        first = self.reviewed_pr()
        self.commit({CODE: "// ours\n"}, "main took the same line")
        self.assertEqual(self.past(first, first), (0, "none"))

    def test_a_resolved_head_stays_refused_after_its_review_and_later_commits(self) -> None:
        first = self.reviewed_pr()
        main = self.commit({CODE: "// ours\n"}, "main took the same line")
        resolved = self.rebased("resolved", {CODE: "// ours and theirs\n"})
        self.assert_refused(resolved, [first], first, main)
        # Its own review passed, so it is among the reviewed heads, and a later round adds a commit.
        self.assert_refused(resolved, [first, resolved], first, main)
        self.git("checkout", "-q", "resolved")
        later = self.commit({"later.rs": "// a later round\n"}, "later")
        self.git("checkout", "-q", "main")
        self.assert_refused(later, [first, resolved, later], first, main)
        self.assert_refused(later, [later, resolved, first], first, main)

    def test_a_conflict_main_has_since_undone_still_counts(self) -> None:
        first = self.reviewed_pr()
        main = self.commit({CODE: "// ours\n"}, "main took the same line")
        self.commit({CODE: "// base\n"}, "and gave it back")
        self.assertEqual(batch.conflicts(self.repo, "main", first), [])
        resolved = self.rebased("resolved", {CODE: "// theirs, resolved\n"})
        self.assert_refused(resolved, [first], first, main)

    def test_a_conflict_that_came_in_by_a_merged_batch_counts(self) -> None:
        first = self.reviewed_pr()
        self.branch("other", {CODE: "// another pull request\n"})
        self.git("merge", "-q", "--no-ff", "other", "-m", "a batch")
        batch_merge = self.git("rev-parse", "HEAD")
        resolved = self.rebased("resolved", {CODE: "// both\n"})
        self.assert_refused(resolved, [first], first, batch_merge)

    def test_a_conflict_resolved_by_merging_main_counts(self) -> None:
        first = self.reviewed_pr()
        main = self.commit({CODE: "// ours\n"}, "main took the same line")
        self.git("checkout", "-q", "pr")
        self.git("merge", "-q", "--no-ff", "-X", "theirs", "main", "-m", "main merged in")
        merged = self.git("rev-parse", "HEAD")
        self.git("checkout", "-q", "main")
        self.assert_refused(merged, [first], first, main)

    def test_what_cannot_be_told_is_refused(self) -> None:
        first = self.reviewed_pr()
        for head, reviewed in ((first, (NEVER_FETCHED,)), (NEVER_FETCHED, (first,)), (first, (first, NEVER_FETCHED))):
            with self.subTest(head=head, reviewed=reviewed):
                status, out = self.past(head, *reviewed)
                self.assertEqual(status, 2)
                self.assertRegex(out, f"^REFUSED .*{NEVER_FETCHED}")
        self.git("checkout", "-q", "--orphan", "unrelated")
        unrelated = self.commit({CODE: "// unrelated\n"}, "unrelated")
        self.git("checkout", "-q", "main")
        status, out = self.past(first, unrelated)
        self.assertEqual(status, 2)
        self.assertTrue(out.startswith("REFUSED "), out)

    def test_with_no_reviewed_head_it_says_nothing(self) -> None:
        status, out = self.past(self.reviewed_pr())
        self.assertEqual(status, 2)
        self.assertNotIn("none", out)


class Bump(Repository):
    def test_next_version(self) -> None:
        for levels, expected in (
            (["patch", "minor"], "0.117.0"),
            (["minor", "patch", "none"], "0.117.0"),
            (["patch", "patch"], "0.116.15"),
            (["none", "patch"], "0.116.15"),
            (["none"], "0.116.14"),
            ([], "0.116.14"),
        ):
            with self.subTest(levels=levels):
                self.assertEqual(batch.next_version(BASE_VERSION, levels), expected)
        for levels in (["major"], ["patch", "major"]):
            with self.subTest(levels=levels):
                with self.assertRaises(batch.No):
                    batch.next_version(BASE_VERSION, levels)

    def test_next_version_refuses_what_it_cannot_read(self) -> None:
        for base, levels in (("0.116", ["patch"]), (BASE_VERSION, ["Patch"])):
            with self.subTest(base=base, levels=levels):
                with self.assertRaises(gate.Refused):
                    batch.next_version(base, levels)

    def test_bump_counts_from_the_base_not_the_checked_out_line(self) -> None:
        self.commit(versions("0.116.20", serde="1.0.2"), "a merged pull request's own bump")
        self.assertEqual(batch.bump(self.repo, self.base, ["patch"]), "0.116.15")
        self.assertEqual(self.read(TOML), toml("0.116.15", serde="1.0.2"))
        self.assertEqual(self.read(LOCK), lock("0.116.20", serde="1.0.2"))
        self.assertEqual(self.git("diff", "--numstat"), f"1\t1\t{TOML}")

    def test_bump_of_none_puts_the_bases_version_back(self) -> None:
        self.commit(versions("0.116.20"), "a merged pull request's own bump")
        self.assertEqual(self.cli("bump", "--base", self.base, "--level", "none"), (0, BASE_VERSION))
        self.assertEqual(self.read(TOML), toml(BASE_VERSION))

    def test_bump_takes_several_levels_and_refuses_major(self) -> None:
        self.assertEqual(
            self.cli("bump", "--base", "main", "--level", "patch", "--level", "minor"), (0, "0.117.0")
        )
        self.git("checkout", "-q", "--", ".")
        status, out = self.cli("bump", "--base", "main", "--level", "patch", "--level", "major")
        self.assertEqual(status, 1)
        self.assertIn("major", out)
        self.assertEqual(state(self), (self.base, ""))

    def test_bump_is_refused_on_a_dirty_worktree_or_an_unknown_base(self) -> None:
        status, out = self.cli("bump", "--base", NEVER_FETCHED, "--level", "patch")
        self.assertEqual(status, 2)
        self.assertRegex(out, f"^REFUSED .*{NEVER_FETCHED}")
        (self.repo / CODE).write_text("// not committed\n", encoding="utf-8")
        status, out = self.cli("bump", "--base", "main", "--level", "patch")
        self.assertEqual(status, 2)
        self.assertRegex(out, "^REFUSED .*uncommitted")
        self.assertEqual(self.read(TOML), toml())


if __name__ == "__main__":
    unittest.main()
