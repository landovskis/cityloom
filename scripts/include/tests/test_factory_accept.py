"""What the product owner may accept in the user's place (.claude/factory/accept.py): `just test-scripts`.

An accepted pull request merges, and merging deploys, so `gate.py accept-scope` fails closed: these tests pin which
paths it refuses, which changes to the shared lists it lets through, and that what it cannot read is refused. And
`gate.py verdict`, which passes the product owner's verdict only with its proof. git is real, in a throwaway repository.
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
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from typing import Callable
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / ".claude" / "factory"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import accept  # noqa: E402
import ci_changes  # noqa: E402
import gate  # noqa: E402
from test_factory_gate import commit, git  # noqa: E402

EDITOR = "crates/cityloom_editor"
SRC = f"{EDITOR}/src"
STREET = "crates/cityloom_street/src/street"
TOML = f"{EDITOR}/Cargo.toml"

TOML_BASE = '[package]\nname = "cityloom_editor"\nversion = "0.1.0"\n\n[dependencies]\nserde = "1.0.0"\n'
LOCK_BASE = '[[package]]\nname = "cityloom_editor"\nversion = "0.1.0"\n\n[[package]]\nname = "serde"\nversion = "1.0.0"\n'


def problems(files: dict) -> list:
    """scope_problems over `files`: each path with its text at the base and at the head, an ordinary file at both."""
    modes = dict.fromkeys(files, ("100644", "100644"))
    return accept.scope_problems(sorted(files), files.__getitem__, gate.version_only, modes)


def edited(path: str) -> dict:
    return {path: ("before\n", "after\n")}


class EditorCrates(unittest.TestCase):
    """What is refused by its place in the editor is refused in whichever crate of the editor it is."""

    TWO = ("crates/cityloom_editor", "crates/group/cityloom_records")

    def test_the_factory_reads_the_editor_crates_from_the_manifests(self) -> None:
        self.assertEqual(sorted(accept.EDITORS), sorted({EDITOR, *ci_changes.EDITOR_FOLDERS}))

    def test_a_second_editor_crate_is_judged_as_the_first_is(self) -> None:
        second = "crates/group/cityloom_records/src/"
        with mock.patch.object(accept, "PROTECTED", accept.protected(self.TWO)), mock.patch.object(accept, "RISKY", accept.risky(self.TWO)):
            for name in ("shared/contrast.rs", "guard_sources.rs", "manifest_guard.rs", "i18n_guard.rs"):
                with self.subTest(name):
                    self.assertEqual(problems(edited(second + name)), [f"{second}{name}: protected: a guard"])
            self.assertEqual(problems(edited(second + "city/store.rs")), [f"{second}city/store.rs: risky: stored data or its migration"])
            self.assertEqual(problems(edited(second + "sync/model.rs")), [f"{second}sync/model.rs: risky: accounts, sign-in, sharing or sync"])

    def test_each_pattern_is_built_for_every_editor_crate(self) -> None:
        rows = (("src/**/store.rs", "stored"), ("src/sync/**", "accounts"))
        self.assertEqual(
            accept.in_editor_crates(rows, ("a", "b")),
            (("a/src/**/store.rs", "stored"), ("b/src/**/store.rs", "stored"), ("a/src/sync/**", "accounts"), ("b/src/sync/**", "accounts")),
        )


class Scope(unittest.TestCase):
    def assert_refused(self, files: dict, path: str) -> None:
        found = problems(files)
        self.assertEqual(len(found), 1, found)
        self.assertTrue(found[0].startswith(f"{path}: "), found[0])

    def test_a_normal_feature_passes(self) -> None:
        files = {}
        for path in [
            f"{STREET}/model/mod.rs",
            f"{STREET}/i18n/fr.ftl",
            "web/app.css",
            "tests/e2e/tests/street.spec.ts",
            "website/docs/projects.md",
        ]:
            files.update(edited(path))
        files[TOML] = (TOML_BASE, TOML_BASE.replace('version = "0.1.0"', 'version = "0.2.0"'))
        files["Cargo.lock"] = (LOCK_BASE, LOCK_BASE.replace('version = "0.1.0"', 'version = "0.2.0"'))
        self.assertEqual(problems(files), [])

    def test_each_protected_path_refuses(self) -> None:
        for path in [
            ".claude/agents/product-owner.md",
            ".github/labels.yml",
            "scripts/check-version.sh",
            f"{SRC}/i18n_guard.rs",
            f"{SRC}/layout_guard.rs",
            f"{SRC}/dependency_guard.rs",
            f"{SRC}/guard_sources.rs",
            f"{SRC}/manifest_guard.rs",
            f"{SRC}/shared/contrast.rs",
            "crates/cityloom_shared/src/shared/contrast.rs",
            "PRODUCT.md",
            "CLAUDE.md",
            f"{STREET}/CLAUDE.md",
            "DESIGN.md",
            "docs/glossary-fr-ca.md",
            "justfile",
            "sonar-project.properties",
            "tests/e2e/playwright.config.ts",
        ]:
            with self.subTest(path):
                self.assert_refused(edited(path), path)

    def test_each_risky_path_refuses(self) -> None:
        for path in [
            "crates/cityloom_server/migrations/0007_x.sql",
            "crates/cityloom_server/src/work.rs",
            f"{SRC}/shared/store.rs",
            "crates/cityloom_shared/src/shared/store.rs",
            f"{SRC}/city/store/mod.rs",
            f"{SRC}/project/migrate.rs",
            f"{SRC}/account/vm.rs",
            f"{SRC}/share/model.rs",
            "crates/cityloom_sync/src/sync/hub.rs",
            "package.json",
            "tests/e2e/package-lock.json",
            "website/package.json",
            "rustfmt.toml",
            "deploy/Dockerfile",
            ".github/workflows/images.yml",
            "railway.toml",
            ".railwayignore",
            "crates/streets/cityloom_streetsmodel/Cargo.toml",
        ]:
            with self.subTest(path):
                self.assert_refused(edited(path), path)

    def test_each_path_outside_the_allow_list_refuses(self) -> None:
        for path in [
            "unittest/__init__.py",
            ".cargo/config.toml",
            "tests/e2e/.npmrc",
            "tests/e2e/npm-shrinkwrap.json",
            "rust-toolchain.toml",
            f"{EDITOR}/build.rs",
            ".gitattributes",
            ".prettierignore",
            ".mcp.json",
            "tests/e2e/helpers.ts",
            "website/docusaurus.config.ts",
            "website/src/pages/index.tsx",
            "cities/montreal.toml",
            "Web/app.css",
        ]:
            with self.subTest(path):
                self.assert_refused(edited(path), path)

    def test_each_allowed_folder_passes(self) -> None:
        for path in [
            "crates/cityloom_junction/src/junction/view/iso/build.rs",
            "crates/cityloom_ui/tests/keys.rs",
            "web/street.html",
            "tests/e2e/tests/street.spec.ts",
            "tests/e2e/fixtures/plateau.osm.pbf",
            "website/docs/projects.md",
            "website/i18n/fr-CA/docusaurus-plugin-content-docs/current/projects.md",
            "website/sidebars.ts",
            "docs/notes.md",
        ]:
            with self.subTest(path):
                self.assertEqual(problems(edited(path)), [])

    def assert_refused_by_its_own_rule(self, paths: list[str]) -> None:
        """Each of `paths` is refused by a rule that names it, not for where it is or its type, whatever its case."""
        for path in [variant for p in paths for variant in (p, p.swapcase())]:
            with self.subTest(path):
                found = problems(edited(path))
                self.assertEqual(len(found), 1, found)
                self.assertRegex(found[0], "^" + re.escape(path) + ": (protected|risky): ")

    def test_more_tool_configuration_refuses_by_name(self) -> None:
        self.assert_refused_by_its_own_rule([
            "web/prettier.config.js",
            "tests/e2e/tests/prettier.config.ts",
            "docs/package.yaml",
            "web/jsconfig.json",
            "website/i18n/jsconfig.base.json",
            "crates/cityloom_ui/src/.rustfmt.toml",
            "web/.ignore",
            "docs/.editorconfig",
            "crates/cityloom_ui/src/clippy.toml",
            "crates/cityloom_ui/src/.clippy.toml",
        ])

    def test_installed_vendored_and_built_code_refuses(self) -> None:
        self.assert_refused_by_its_own_rule([
            "web/node_modules/x/index.js",
            "tests/e2e/tests/node_modules/x/index.ts",
            "crates/cityloom_ui/src/node_modules/x.rs",
            "web/vendor/maplibre-gl.js",
            "web/vendor/maplibre-gl.css",
            "web/pkg/cityloom_editor.js",
        ])

    def test_the_crates_the_deploy_job_runs_are_deployment(self) -> None:
        for path in [
            "crates/streets/cityloom_streetmodel_builder/src/lib.rs",
            "crates/streets/cityloom_streetmodel_builder/tests/importer/a.osm",
            "crates/streets/cityloom_streetsmodel/src/catalogue.rs",
            "crates/streets/cityloom_streetsmodel/tests/import.rs",
        ]:
            for variant in (path, path.swapcase()):
                with self.subTest(variant):
                    self.assertEqual(problems(edited(variant)), [f"{variant}: risky: deployment"])

    def test_each_area_admits_the_types_it_holds(self) -> None:
        for folder, types in [
            (f"{STREET}/", ["rs", "ftl", "md"]),
            ("crates/cityloom_ui/tests/", ["rs", "json", "osm"]),
            ("web/", ["css", "html", "js", "pbf", "png", "svg", "ttf", "txt"]),
            ("tests/e2e/tests/", ["ts"]),
            ("tests/e2e/fixtures/", ["osm", "pbf"]),
            ("website/docs/", ["md"]),
            ("website/i18n/fr-CA/", ["json", "md"]),
            ("docs/", ["md"]),
        ]:
            for kind in types:
                with self.subTest(f"{folder}a.{kind}"):
                    self.assertEqual(problems(edited(f"{folder}a.{kind}")), [])

    def test_each_area_refuses_any_other_type(self) -> None:
        configuration = ["a.toml", "a.yaml", "a.yml", "a.cjs", "a.mjs", "a.mts", "a.cts", "Makefile"]
        for folder, others in [
            (f"{STREET}/", ["a.js", "a.ts", "a.json", "a.sh", "a.RS"]),
            ("crates/cityloom_ui/tests/", ["a.js", "a.ts", "a.py"]),
            ("web/", ["a.ts", "a.json", "a.rs", "a.sh", "a.wasm", "a.CSS"]),
            ("tests/e2e/tests/", ["a.js", "a.json", "a.sh"]),
            ("tests/e2e/fixtures/", ["a.js", "a.ts", "a.json"]),
            ("website/docs/", ["a.js", "a.ts", "a.mdx", "a.json"]),
            ("website/i18n/fr-CA/", ["a.js", "a.ts", "a.tsx"]),
            ("docs/", ["a.js", "a.ts", "a.py"]),
        ]:
            for name in configuration + others:
                path = folder + name
                with self.subTest(path):
                    self.assertEqual(problems(edited(path)), [f"{path}: not a type of file a feature has in that folder"])

    def test_a_path_with_a_dot_segment_refuses(self) -> None:
        reason = "a file or folder whose name starts with a dot"
        for path in [
            "web/.well-known/x.txt",
            "web/.well-known/apple/x.txt",
            "docs/.x/a.md",
            "docs/a/.x/b/c.md",
            f"{SRC}/.hidden/a.rs",
            "crates/.hidden/src/a.rs",
            "tests/e2e/tests/.x/a.spec.ts",
            "website/i18n/.x/a.json",
            "docs/.a.md",
            "web/.env",
        ]:
            with self.subTest(path):
                self.assertEqual(problems(edited(path)), [f"{path}: {reason}"])

    def test_a_dot_inside_a_name_is_not_a_dot_segment(self) -> None:
        for path in ["web/v1.2/a.txt", "docs/a.b/c.d.md"]:
            with self.subTest(path):
                self.assertEqual(problems(edited(path)), [])

    def test_a_protected_dot_path_keeps_its_own_refusal(self) -> None:
        self.assert_refused_by_its_own_rule([
            "web/.claude/settings.json",
            ".github/labels.yml",
            "docs/.prettierrc.json",
            "crates/cityloom_ui/src/.cargo/config.toml",
        ])

    def test_a_name_that_is_only_a_type_has_no_extension(self) -> None:
        for path in ["docs/md", f"{STREET}/rs", "tests/e2e/tests/ts", "web/js"]:
            with self.subTest(path):
                self.assertEqual(problems(edited(path)), [f"{path}: not a type of file a feature has in that folder"])

    def test_rules_and_tool_configuration_refuse_at_any_depth(self) -> None:
        self.assert_refused_by_its_own_rule([
            "web/.claude/settings.json",
            "docs/CLAUDE.md",
            "web/CLAUDE.local.md",
            "docs/AGENTS.md",
            "web/.mcp.json",
            "tests/e2e/tests/.npmrc",
            "web/npm-shrinkwrap.json",
            "tests/e2e/tests/tsconfig.json",
            "website/docs/tsconfig.base.json",
            "crates/cityloom_ui/src/.cargo/config.toml",
            "web/.prettierrc",
            "docs/.prettierrc.json",
            "web/.prettierignore",
            "web/.gitattributes",
            "docs/.gitmodules",
        ])

    def test_every_guard_of_a_crates_source_refuses(self) -> None:
        self.assert_refused_by_its_own_rule([f"{SRC}/ui_guard.rs", "crates/cityloom_ui/src/deep/new_guard.rs"])

    def test_the_case_of_a_name_does_not_get_it_through(self) -> None:
        self.assert_refused_by_its_own_rule([
            "docs/Claude.md",
            "web/.NPMRC",
            "web/Package.json",
            "web/Cargo.TOML",
            "web/RustFmt.toml",
            "web/Railway.toml",
            f"{SRC}/UI_Guard.rs",
            f"{SRC}/Shared/Contrast.rs",
            f"{SRC}/Sync/hub.rs",
            f"{SRC}/city/Store.rs",
        ])

    def test_the_migration_refuses_as_a_folder_too(self) -> None:
        self.assert_refused_by_its_own_rule([f"{SRC}/project/migrate/mod.rs"])

    def test_another_crates_version_alone_still_refuses(self) -> None:
        path = "crates/streets/cityloom_streetsmodel/Cargo.toml"
        self.assert_refused({path: ('version = "0.1.0"\n', 'version = "0.2.0"\n')}, path)

    def test_a_path_with_a_control_character_refuses(self) -> None:
        # `**` in a pattern does not cross a newline, so such a path would match nothing and pass.
        path = "scripts/a\nb.sh"
        found = problems(edited(path))
        self.assertEqual(len(found), 1, found)
        self.assertIn(repr(path), found[0])

    def test_cargo_files_may_change_only_the_editors_version(self) -> None:
        added = TOML_BASE + 'left-pad = "1.0.0"\n'
        other = LOCK_BASE.replace('name = "serde"\nversion = "1.0.0"', 'name = "serde"\nversion = "1.0.1"')
        for name, path, texts in [
            ("a dependency added", TOML, (TOML_BASE, added)),
            ("another package's version", "Cargo.lock", (LOCK_BASE, other)),
            ("a new Cargo.toml", "crates/new/Cargo.toml", (None, TOML_BASE)),
            ("the editor's Cargo.toml new", TOML, (None, TOML_BASE)),
            ("the editor's Cargo.toml gone", TOML, (TOML_BASE, None)),
            ("a second Cargo.lock", "website/Cargo.lock", (LOCK_BASE, LOCK_BASE)),
        ]:
            with self.subTest(name):
                self.assert_refused({path: texts}, path)


FEATURES = {
    "_comment": "the features",
    "unmapped_limit_percent": 19.47,
    "features": [
        {"id": "a", "en": "A", "code": ["a.rs", "b.rs"], "specs": ["street"]},
        {"id": "b", "en": "B", "code": ["c.rs"], "specs": []},
    ],
}
TIERS = {"_comment": "the tiers", "ui": ["about", "street"], "e2e": ["serve"], "archive_also": ["street"]}
SPEC_MAP = {
    "_comment": "the map",
    "groups": {"street": ["street", "edits"]},
    "rules": [
        {"paths": ["docs/**"], "docs": True},
        {"paths": ["crates/**"], "specs": ["@street"]},
    ],
}


def dumps(value: object) -> str:
    return json.dumps(value, indent=2) + "\n"


def changed(value: dict, change: Callable[[dict], object]) -> str:
    copy = json.loads(json.dumps(value))
    change(copy)
    return dumps(copy)


class Lists(unittest.TestCase):
    def passes(self, path: str, base: dict, change: Callable[[dict], object]) -> None:
        self.assertEqual(problems({path: (dumps(base), changed(base, change))}), [])

    def refuses(self, path: str, before: str | None, after: str | None) -> None:
        found = problems({path: (before, after)})
        self.assertEqual(len(found), 1, found)
        self.assertTrue(found[0].startswith(f"{path}: "), found[0])

    def test_a_list_may_only_gain_entries(self) -> None:
        features, tiers = "scripts/ci/features.json", "tests/e2e/tiers.json"
        new = {"id": "c", "en": "C", "code": ["d.rs"], "specs": []}
        for name, path, base, change in [
            ("a new feature", features, FEATURES, lambda f: f["features"].append(new)),
            ("a new feature between two", features, FEATURES, lambda f: f["features"].insert(1, new)),
            ("a new glob", features, FEATURES, lambda f: f["features"][0]["code"].insert(1, "e.rs")),
            ("a new spec in a tier", tiers, TIERS, lambda t: t["ui"].insert(1, "green")),
        ]:
            with self.subTest(name):
                self.passes(path, base, change)

        repeated = dict(FEATURES["features"][0], code=["a.rs", "b.rs", "z.rs"])
        for name, path, base, change in [
            ("a feature removed", features, FEATURES, lambda f: f["features"].pop()),
            ("a glob removed", features, FEATURES, lambda f: f["features"][0]["code"].pop()),
            ("a key removed", features, FEATURES, lambda f: f["features"][0].pop("en")),
            ("a string changed", features, FEATURES, lambda f: f["features"][0].update(en="Other")),
            ("an id changed", features, FEATURES, lambda f: f["features"][0].update(id="z")),
            ("features reordered", features, FEATURES, lambda f: f["features"].reverse()),
            ("globs reordered", features, FEATURES, lambda f: f["features"][0]["code"].reverse()),
            ("the limit raised", features, FEATURES, lambda f: f.update(unmapped_limit_percent=50)),
            ("the limit lowered", features, FEATURES, lambda f: f.update(unmapped_limit_percent=1)),
            ("an id repeated", features, FEATURES, lambda f: f["features"].insert(0, repeated)),
            ("a list made an object", features, FEATURES, lambda f: f.update(features={})),
            ("a spec removed", tiers, TIERS, lambda t: t["ui"].pop()),
            ("a spec changed", tiers, TIERS, lambda t: t.update(ui=["about", "streets"])),
            ("specs reordered", tiers, TIERS, lambda t: t["ui"].reverse()),
            ("a tier removed", tiers, TIERS, lambda t: t.pop("e2e")),
        ]:
            with self.subTest(name):
                self.refuses(path, dumps(base), changed(base, change))

        for path, base in [(features, FEATURES), (tiers, TIERS)]:
            text = dumps(base)
            for name, before, after in [
                ("deleted", text, None),
                ("new", None, text),
                ("invalid at the head", text, "{"),
                ("invalid at the base", "{", text),
                ("a key twice", text, text.replace("{", '{"_comment": "x",', 1)),
                ("not a number JSON knows", text, text.replace("{", '{"x": NaN,', 1)),
                ("nested too deep to read", text, "[" * 100_000),
            ]:
                with self.subTest(f"{path} {name}"):
                    self.refuses(path, before, after)

    def test_a_number_is_not_a_boolean(self) -> None:
        self.refuses("tests/e2e/tiers.json", '{"a": 1}', '{"a": true}')

    def test_the_spec_map_may_only_gain_groups_and_members(self) -> None:
        path = "scripts/ci/spec-map.json"
        for name, change in [
            ("a new group", lambda m: m["groups"].update(green=["green"])),
            ("a new member", lambda m: m["groups"]["street"].insert(1, "green")),
        ]:
            with self.subTest(name):
                self.passes(path, SPEC_MAP, change)

        rule = {"paths": ["web/**"], "specs": "none"}
        for name, change in [
            ("a rule at the start", lambda m: m["rules"].insert(0, rule)),
            ("a rule at the end", lambda m: m["rules"].append(rule)),
            ("a path in a rule", lambda m: m["rules"][0]["paths"].append("web/**")),
            ("a boolean made a number", lambda m: m["rules"][0].update(docs=1)),
            ("a member removed", lambda m: m["groups"]["street"].pop()),
            ("a group removed", lambda m: m["groups"].pop("street")),
            ("the rules gone", lambda m: m.pop("rules")),
            ("a new key beside the groups", lambda m: m.update(skip=["street"])),
        ]:
            with self.subTest(name):
                self.refuses(path, dumps(SPEC_MAP), changed(SPEC_MAP, change))


def tree_commit(repo: Path, entries: list[tuple[str, str, bytes]]) -> str:
    """A commit on HEAD that adds `entries` (mode, object, path) to its tree, made in the index alone, so a path or a
    mode the file system cannot hold can be in it. HEAD and the index are left as they were."""
    info = b"".join(f"{mode} {sha}\t".encode() + path + b"\0" for mode, sha, path in entries)
    subprocess.run(["git", "update-index", "-z", "--index-info"], cwd=repo, input=info, check=True)
    tree = git(repo, "write-tree")
    made = git(repo, "commit-tree", tree, "-p", "HEAD", "-m", "from the index")
    git(repo, "read-tree", "HEAD")
    return made


class Repository(unittest.TestCase):
    """A throwaway repository with one commit, the base."""

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.repo = Path(self.tmp.name)
        git(self.repo, "init", "-q", "-b", "work")
        self.base = commit(
            self.repo,
            {
                "scripts/a.py": "print('a')\n",
                "web/app.css": "a {}\n",
                TOML: TOML_BASE,
                "tests/e2e/tiers.json": dumps(TIERS),
            },
            "base",
        )
        saved = os.environ.pop("DATABASE_URL", None)
        self.addCleanup(lambda: saved is None or os.environ.__setitem__("DATABASE_URL", saved))


def blob(case: Repository) -> str:
    return git(case.repo, "rev-parse", f"{case.base}:web/app.css")


class ChangedPaths(Repository):
    """`Gate._changed`, which every gate reads the change by."""

    def changed(self, made: str, repo: Path | None = None) -> list[str]:
        return gate.Gate(repo or self.repo)._changed(self.base, made)

    def test_the_first_path_keeps_its_leading_space_or_newline(self) -> None:
        for path in [" scripts/a.py", "\nscripts/a.py"]:
            with self.subTest(repr(path)):
                made = tree_commit(self.repo, [("100644", blob(self), path.encode())])
                self.assertEqual(self.changed(made), [path])
                self.assertEqual(list(gate.Gate(self.repo)._modes(self.base, made)), [path])

    def test_each_path_has_its_own_modes(self) -> None:
        made = tree_commit(self.repo, [("100755", blob(self), b"web/a.sh"), ("120000", blob(self), b"web/b")])
        self.assertEqual(
            gate.Gate(self.repo)._modes(self.base, made),
            {"web/a.sh": ("000000", "100755"), "web/b": ("000000", "120000")},
        )

    def test_a_path_that_is_not_utf8_is_refused(self) -> None:
        made = tree_commit(self.repo, [("100644", blob(self), b"scripts/\xff.py")])
        with self.assertRaisesRegex(gate.Refused, "not UTF-8"):
            self.changed(made)
        reader = gate.Gate(self.repo)
        with self.assertRaisesRegex(gate.Refused, "not UTF-8"):
            reader._modes(self.base, made)

    def test_a_submodule_set_to_be_ignored_is_listed(self) -> None:
        ignored = '[submodule "s"]\n\tpath = web/s\n\turl = ./s\n\tignore = all\n'
        self.base = commit(self.repo, {".gitmodules": ignored}, "a submodule's settings")
        made = tree_commit(self.repo, [("160000", self.base, b"web/s")])
        self.assertEqual(self.changed(made), ["web/s"])

    def test_a_folder_of_the_repository_lists_every_change(self) -> None:
        git(self.repo, "config", "diff.relative", "true")
        made = commit(self.repo, {"scripts/a.py": "changed\n"}, "a script")
        self.assertEqual(self.changed(made, self.repo / "web"), ["scripts/a.py"])
        self.assertEqual(list(gate.Gate(self.repo / "web")._modes(self.base, made)), ["scripts/a.py"])


class AcceptScopeGate(Repository):
    def command(self, base: str | None = None) -> tuple[int, str]:
        out = io.StringIO()
        with redirect_stdout(out):
            code = gate.main(["accept-scope", "--repo", str(self.repo), "--base", base or self.base])
        return code, out.getvalue()

    def test_a_rename_out_of_a_protected_path_refuses(self) -> None:
        (self.repo / "tools").mkdir()
        git(self.repo, "mv", "scripts/a.py", "tools/a.py")
        git(self.repo, "commit", "-q", "-m", "move")
        code, out = self.command()
        self.assertEqual(code, 1, out)
        self.assertIn("problem: scripts/a.py: ", out)

    def test_a_path_git_would_quote_is_still_refused(self) -> None:
        commit(self.repo, {"scripts/é.py": "x\n"}, "a new script")
        report = gate.Gate(self.repo).accept_scope(self.base)
        self.assertEqual(len(report.problems), 1, report.problems)
        self.assertTrue(report.problems[0].startswith("scripts/é.py: "), report.problems[0])

    def test_no_database_is_needed(self) -> None:
        grown = changed(TIERS, lambda t: t["ui"].append("world"))
        version = TOML_BASE.replace('version = "0.1.0"', 'version = "0.2.0"')
        commit(self.repo, {"web/app.css": "b {}\n", TOML: version, "tests/e2e/tiers.json": grown}, "a feature")
        self.assertNotIn("DATABASE_URL", os.environ)
        self.assertEqual(self.command(), (0, "PASS accept-scope gate\n"))

    def test_the_blobs_are_read_as_they_are(self) -> None:
        # A trailing newline lost by stripping would hide this change to a version file.
        commit(self.repo, {TOML: TOML_BASE + "\n"}, "a blank line")
        self.assertEqual(self.command()[0], 1)

    def test_a_change_of_line_endings_alone_is_not_hidden(self) -> None:
        (self.repo / TOML).write_bytes(TOML_BASE.replace("\n", "\r\n").encode())
        git(self.repo, "-c", "core.autocrlf=false", "commit", "-q", "-am", "line endings")
        code, out = self.command()
        self.assertEqual(code, 1, out)
        self.assertIn(f"problem: {TOML}: ", out)

    def test_a_list_that_is_not_text_is_refused(self) -> None:
        (self.repo / "tests/e2e/tiers.json").write_bytes(b"\xff\xfe")
        git(self.repo, "commit", "-q", "-am", "bytes")
        code, out = self.command()
        self.assertEqual(code, 2, out)
        self.assertIn("tests/e2e/tiers.json", out)

    def test_a_dirty_worktree_is_refused(self) -> None:
        commit(self.repo, {"web/app.css": "b {}\n"}, "a feature")
        (self.repo / "web/app.css").write_text("c {}\n", encoding="utf-8")
        code, out = self.command()
        self.assertEqual(code, 2, out)
        self.assertIn("uncommitted", out)

    def test_a_head_not_after_the_base_is_refused(self) -> None:
        self.assertEqual(self.command()[0], 2)
        later = commit(self.repo, {"web/app.css": "b {}\n"}, "later")
        git(self.repo, "checkout", "-q", "--detach", self.base)
        self.assertEqual(self.command(later)[0], 2)

    def test_what_git_cannot_read_is_refused(self) -> None:
        commit(self.repo, {"web/app.css": "b {}\n"}, "a feature")
        self.assertEqual(self.command("no-such-rev")[0], 2)

    def assert_the_one_problem(self, path: str, reason: str) -> None:
        code, out = self.command()
        self.assertEqual(code, 1, out)
        found = [line for line in out.splitlines() if line.startswith("  problem: ")]
        self.assertEqual(len(found), 1, out)
        self.assertTrue(found[0].startswith(f"  problem: {path}: "), out)
        self.assertIn(reason, found[0])

    def link(self, path: str, target: str) -> None:
        (self.repo / path).unlink(missing_ok=True)
        (self.repo / path).symlink_to(target)

    def commit_all(self) -> str:
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", "a change")
        return git(self.repo, "rev-parse", "HEAD")

    def test_a_symbolic_link_refuses(self) -> None:
        for path in ["web/app.css", "tests/e2e/tiers.json", "web/new.css"]:
            with self.subTest(path):
                git(self.repo, "reset", "-q", "--hard", self.base)
                self.link(path, "../scripts/a.py")
                self.commit_all()
                self.assert_the_one_problem(path, "symbolic link")

    def test_a_symbolic_link_taken_away_refuses(self) -> None:
        self.link("web/link.css", "app.css")
        self.base = self.commit_all()
        (self.repo / "web/link.css").unlink()
        self.commit_all()
        self.assert_the_one_problem("web/link.css", "symbolic link")

    def test_a_submodule_set_to_be_ignored_refuses(self) -> None:
        ignored = '[submodule "s"]\n\tpath = web/s\n\turl = ./s\n\tignore = all\n'
        self.base = commit(self.repo, {".gitmodules": ignored}, "a submodule's settings")
        git(self.repo, "reset", "-q", "--hard", tree_commit(self.repo, [("160000", self.base, b"web/s")]))
        self.assert_the_one_problem("web/s", "submodule")

    def test_a_change_of_mode_refuses(self) -> None:
        for before, after in [(0o644, 0o755), (0o755, 0o644)]:
            with self.subTest(oct(after)):
                (self.repo / "web/app.css").chmod(before)
                git(self.repo, "add", "-A")
                git(self.repo, "commit", "-q", "--allow-empty", "-m", "the mode before")
                self.base = git(self.repo, "rev-parse", "HEAD")
                (self.repo / "web/app.css").chmod(after)
                self.commit_all()
                self.assert_the_one_problem("web/app.css", "mode")

    def test_a_new_executable_refuses(self) -> None:
        (self.repo / "web/run.sh").write_text("echo\n", encoding="utf-8")
        (self.repo / "web/run.sh").chmod(0o755)
        self.commit_all()
        self.assert_the_one_problem("web/run.sh", "executable")

    def test_new_files_and_executables_that_stay_so_pass(self) -> None:
        (self.repo / "web/app.css").chmod(0o755)
        self.base = self.commit_all()
        commit(self.repo, {"web/app.css": "b {}\n", "web/new.css": "c {}\n"}, "a feature")
        self.assertEqual(self.command()[0], 0)

    def test_a_file_taken_away_passes(self) -> None:
        for mode in [0o644, 0o755]:
            with self.subTest(oct(mode)):
                git(self.repo, "reset", "-q", "--hard", self.base)
                (self.repo / "web/gone.css").write_text("c {}\n", encoding="utf-8")
                (self.repo / "web/gone.css").chmod(mode)
                before = self.commit_all()
                (self.repo / "web/gone.css").unlink()
                self.commit_all()
                self.assertEqual(self.command(before)[0], 0)

    def test_each_pair_of_modes(self) -> None:
        absent, file, executable, link, submodule = "000000", "100644", "100755", "120000", "160000"
        for before, after, passes in [
            (absent, file, True),
            (file, file, True),
            (executable, executable, True),
            (file, absent, True),
            (absent, "100664", False),
            (link, file, False),
            (submodule, file, False),
            (submodule, absent, False),
            (submodule, submodule, False),
            (link, link, False),
        ]:
            # A protected path and a shared list too: the mode is said first, and once.
            for path in ["web/a.css", "justfile", "tests/e2e/tiers.json"]:
                if passes and path != "web/a.css":
                    continue
                with self.subTest(f"{before} {after} {path}"):
                    found = accept.scope_problems(
                        [path], lambda _: ("a", "b"), gate.version_only, {path: (before, after)}
                    )
                    self.assertEqual(len(found), 0 if passes else 1, found)
                    if not passes:
                        self.assertRegex(found[0], "mode|symbolic link or a submodule")

    def test_the_version_files_are_the_other_gates(self) -> None:
        self.assertEqual(accept.VERSION_FILES, gate.VERSION_FILES)


HEAD = "0123456789abcdef0123456789abcdef01234567"
PNG = b"\x89PNG\r\n\x1a\n" + b"the rest of an image"


def entry(number: int) -> dict:
    return {"id": number, "did": "did", "saw": "saw", "screenshot": f"shots/{number}.png", "script": f"{number}.ts"}


def accepted(head: str = HEAD) -> dict:
    return {"verdict": "accept", "head": head, "criteria": [entry(n) for n in (1, 2, 3, 4)], "findings": [], "ideas": ["x"]}


def rejected() -> dict:
    finding = {"criterion": 2, "observed": "observed", "steps": "steps"}
    return {"verdict": "reject", "head": HEAD, "criteria": [entry(2)], "findings": [finding]}


def unjudged() -> dict:
    return {"verdict": "cannot-judge", "head": HEAD, "reason": "the app does not start"}


def proof(folder: Path) -> None:
    """The screenshot and the script of each criterion, in `folder`."""
    (folder / "shots").mkdir(parents=True)
    for number in (1, 2, 3, 4):
        (folder / f"shots/{number}.png").write_bytes(PNG)
        (folder / f"{number}.ts").write_text("script\n", encoding="utf-8")


class Verdict(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.folder = self.root / "scratch"
        proof(self.folder)
        (self.root / "x").write_bytes(b"a file outside the folder")
        self.file = self.root / "verdict.json"
        self.file.write_text("{}", encoding="utf-8")

    def found(self, verdict: object) -> list:
        return accept.verdict_problems(verdict, HEAD, self.folder, self.file)

    def test_the_verdict_file_must_be_named(self) -> None:
        verdict = accepted()
        with self.assertRaises(TypeError):
            accept.verdict_problems(verdict, HEAD, self.folder)

    def assert_refused(self, made: Callable[[], dict], change: Callable[[dict], object], says: str) -> None:
        """`made()` passes, and with `change` has the one problem, which names `says`."""
        verdict = made()
        self.assertEqual(self.found(verdict), [])
        change(verdict)
        found = self.found(verdict)
        self.assertEqual(len(found), 1, found)
        self.assertIn(says, found[0])

    def test_each_kind_of_verdict_passes_with_its_proof(self) -> None:
        for made in [accepted, rejected, unjudged]:
            with self.subTest(made.__name__):
                self.assertEqual(self.found(made()), [])

    def test_an_unknown_verdict_refuses(self) -> None:
        for value in ["accepted", "Accept", "", None, ["accept"], {"accept": 1}]:
            with self.subTest(repr(value)):
                self.assert_refused(accepted, lambda v: v.update(verdict=value), "verdict")
        self.assert_refused(accepted, lambda v: v.pop("verdict"), "verdict")

    def test_a_head_other_than_the_worktrees_refuses(self) -> None:
        for made in [accepted, rejected, unjudged]:
            for value in [HEAD[:7], HEAD.upper(), HEAD + "\n", "f" * 40, "HEAD", "", None]:
                with self.subTest(f"{made.__name__} {value!r}"):
                    self.assert_refused(made, lambda v: v.update(head=value), "head")
            with self.subTest(f"{made.__name__} none"):
                self.assert_refused(made, lambda v: v.pop("head"), "head")

    def test_an_accept_needs_each_criterion_once(self) -> None:
        for number in (1, 2, 3, 4):
            with self.subTest(f"without {number}"):
                self.assert_refused(accepted, lambda v: v["criteria"].pop(number - 1), f"criterion {number}")
        self.assert_refused(accepted, lambda v: v["criteria"].append(entry(3)), "criterion 3")

    def test_an_id_that_is_no_criterion_refuses(self) -> None:
        for value in [0, 5, "1", 1.0, True, None, [1], {}]:
            with self.subTest(repr(value)):
                verdict = accepted()
                verdict["criteria"][0]["id"] = value
                found = self.found(verdict)
                self.assertTrue(any("`id`" in p for p in found), found)

    def test_a_criterion_repeated_refuses_a_reject_too(self) -> None:
        self.assert_refused(rejected, lambda v: v["criteria"].append(entry(2)), "criterion 2")

    def test_an_accept_with_a_finding_refuses(self) -> None:
        finding = {"criterion": 1, "observed": "observed", "steps": "steps"}
        self.assert_refused(accepted, lambda v: v["findings"].append(finding), "finding")

    def test_a_reject_needs_a_finding(self) -> None:
        self.assert_refused(rejected, lambda v: v["findings"].clear(), "finding")

    def test_a_findings_criterion_needs_an_entry(self) -> None:
        for value in [1, 5, "2", 2.0, True, None, [2]]:
            with self.subTest(repr(value)):
                self.assert_refused(rejected, lambda v: v["findings"][0].update(criterion=value), "`criterion`")
        self.assert_refused(rejected, lambda v: v["findings"][0].pop("criterion"), "`criterion`")

    def test_what_was_done_seen_and_found_may_not_be_blank(self) -> None:
        for made, where, key in [
            (accepted, "criteria", "did"),
            (accepted, "criteria", "saw"),
            (rejected, "findings", "observed"),
            (rejected, "findings", "steps"),
        ]:
            for value in ["", " \n\t", None, 1, ["x"]]:
                with self.subTest(f"{key} {value!r}"):
                    self.assert_refused(made, lambda v: v[where][0].update({key: value}), f"`{key}`")
            with self.subTest(f"{key} gone"):
                self.assert_refused(made, lambda v: v[where][0].pop(key), f"`{key}`")

    def test_a_cannot_judge_needs_its_reason(self) -> None:
        for value in ["", "  ", None, 1]:
            with self.subTest(repr(value)):
                self.assert_refused(unjudged, lambda v: v.update(reason=value), "reason")
        self.assert_refused(unjudged, lambda v: v.pop("reason"), "reason")

    def test_only_a_cannot_judge_gives_a_reason(self) -> None:
        for made in [accepted, rejected]:
            with self.subTest(made.__name__):
                self.assert_refused(made, lambda v: v.update(reason="could not open it"), "reason")

    def test_a_cannot_judge_that_shows_criteria_shows_their_proof(self) -> None:
        verdict = dict(unjudged(), criteria=[dict(entry(1), screenshot="none.png")])
        found = self.found(verdict)
        self.assertEqual(len(found), 1, found)
        self.assertIn("screenshot", found[0])

    def assert_the_proof_refused(self, value: object, says: str) -> None:
        for key in ["screenshot", "script"]:
            with self.subTest(f"{key} {value!r}"):
                self.assert_refused(accepted, lambda v: v["criteria"][0].update({key: value}), f"`{key}` {says}")

    def test_a_proof_not_named_refuses(self) -> None:
        for value in ["", "  ", None, 1, ["1.ts"]]:
            self.assert_the_proof_refused(value, "is missing, blank or not text")
        for key in ["screenshot", "script"]:
            self.assert_refused(accepted, lambda v: v["criteria"][0].pop(key), f"`{key}`")

    def test_a_proof_that_is_no_file_with_content_refuses(self) -> None:
        (self.folder / "empty").write_bytes(b"")
        for value in ["none.png", "shots", ".", "empty", "1.ts/none"]:
            self.assert_the_proof_refused(value, "is not a file with content")

    def test_a_proof_whose_name_no_file_can_have_refuses(self) -> None:
        (self.folder / "loop").symlink_to("loop")
        for value in ["a\0b", "a\ud800", "a" * 5000, "loop"]:
            for key in ["screenshot", "script"]:
                with self.subTest(f"{key} {value[:8]!r}"):
                    verdict = accepted()
                    verdict["criteria"][0][key] = value
                    found = self.found(verdict)
                    self.assertEqual(len(found), 1, found)
                    self.assertIn(f"`{key}`", found[0])
                    found[0].encode("utf-8")  # the gate prints it

    def test_a_proof_outside_the_folder_refuses(self) -> None:
        (self.folder / "out.png").symlink_to(self.root / "x")
        (self.folder / "up").symlink_to(self.root)
        (self.root / "scratch-old").mkdir()
        (self.root / "scratch-old" / "1.png").write_bytes(b"another judgment's")
        for value in ["../x", "shots/../../x", "out.png", "up/x", "../scratch-old/1.png"]:
            self.assert_the_proof_refused(value, "is outside the folder")

    def test_an_absolute_path_refuses_even_into_the_folder(self) -> None:
        for value in [str(self.root / "x"), str(self.folder / "1.ts")]:
            self.assert_the_proof_refused(value, "is an absolute path")

    def test_a_link_that_stays_in_the_folder_passes(self) -> None:
        (self.folder / "same.png").symlink_to("shots/1.png")
        verdict = accepted()
        verdict["criteria"][0]["screenshot"] = "same.png"
        self.assertEqual(self.found(verdict), [])

    def test_a_folder_reached_through_a_link_holds_its_files(self) -> None:
        (self.root / "link").symlink_to(self.folder)
        self.assertEqual(accept.verdict_problems(accepted(), HEAD, self.root / "link", self.file), [])

    def test_a_screenshot_that_is_no_png_refuses(self) -> None:
        signature = PNG[:8]
        for name, content in [
            ("text.png", b"what the page showed\n"),
            ("jpeg.png", b"\xff\xd8\xff\xe0 a JPEG"),
            ("short.png", signature[:7]),
            ("late.png", b" " + PNG),
            ("lines.png", PNG.replace(b"\r\n", b"\n", 1)),
        ]:
            with self.subTest(name):
                (self.folder / name).write_bytes(content)
                self.assert_refused(
                    accepted, lambda v: v["criteria"][0].update(screenshot=name), "`screenshot` is not a PNG"
                )
        (self.folder / "bare.png").write_bytes(signature)
        verdict = accepted()
        verdict["criteria"][0]["screenshot"] = "bare.png"
        self.assertEqual(self.found(verdict), [])

    def test_a_script_that_is_a_screenshot_refuses(self) -> None:
        (self.folder / "soft.ts").symlink_to("shots/1.png")
        os.link(self.folder / "shots/1.png", self.folder / "hard.ts")
        for value in ["shots/1.png", "shots/4.png", "shots/../shots/1.png", "soft.ts", "hard.ts"]:
            with self.subTest(value):
                self.assert_refused(
                    accepted, lambda v: v["criteria"][0].update(script=value), "criteria[0]: `script` is also a screenshot"
                )
        # The later criterion's script, the earlier one's screenshot.
        self.assert_refused(
            accepted, lambda v: v["criteria"][3].update(script="shots/1.png"), "criteria[3]: `script` is also a screenshot"
        )

    def test_a_script_that_is_the_verdict_file_refuses(self) -> None:
        file = self.folder / "verdict.json"
        file.write_text("{}", encoding="utf-8")
        (self.folder / "soft.ts").symlink_to("verdict.json")
        os.link(file, self.folder / "hard.ts")
        for value in ["verdict.json", "soft.ts", "hard.ts"]:
            with self.subTest(value):
                verdict = accepted()
                verdict["criteria"][0]["script"] = value
                found = accept.verdict_problems(verdict, HEAD, self.folder, file)
                self.assertEqual(len(found), 1, found)
                self.assertIn("criteria[0]: `script` is the verdict file", found[0])
        self.assertEqual(accept.verdict_problems(accepted(), HEAD, self.folder, file), [])

    def test_a_verdict_file_that_cannot_be_compared_refuses(self) -> None:
        found = accept.verdict_problems(accepted(), HEAD, self.folder, self.root / "gone.json")
        self.assertEqual(len(found), 4, found)
        self.assertIn("`script` cannot be compared", found[0])

    def test_one_screenshot_and_one_script_may_serve_every_criterion(self) -> None:
        verdict = accepted()
        for found in verdict["criteria"]:
            found.update(screenshot="shots/1.png", script="1.ts")
        self.assertEqual(self.found(verdict), [])

    def test_what_is_not_an_object_refuses(self) -> None:
        for value in [[accepted()], [], "accept", 1, True, None]:
            with self.subTest(repr(value)[:40]):
                found = self.found(value)
                self.assertEqual(len(found), 1, found)
                self.assertIn("not an object", found[0])

    def test_a_list_that_is_not_one_refuses(self) -> None:
        for key in ["criteria", "findings"]:
            for value in [{}, {"1": entry(1)}, "all", 4, None]:
                for made in [accepted, rejected, unjudged]:
                    with self.subTest(f"{made.__name__} {key} {value!r}"[:80]):
                        verdict = dict(made(), **{key: value})
                        found = self.found(verdict)
                        self.assertTrue(any(p.startswith(f"`{key}` is not a list") for p in found), found)

    def test_an_accept_and_a_reject_state_both_lists(self) -> None:
        for made in [accepted, rejected]:
            for key in ["criteria", "findings"]:
                with self.subTest(f"{made.__name__} {key}"):
                    verdict = made()
                    del verdict[key]
                    found = self.found(verdict)
                    self.assertTrue(any(p.startswith(f"`{key}` is not a list") for p in found), found)

    def test_an_item_that_is_not_an_object_refuses(self) -> None:
        for key in ["criteria", "findings"]:
            for value in ["1", 1, None, []]:
                with self.subTest(f"{key} {value!r}"):
                    self.assert_refused(rejected, lambda v: v[key].append(value), "not an object")

    def test_ideas_are_text_and_may_be_left_out(self) -> None:
        verdict = accepted()
        del verdict["ideas"]
        self.assertEqual(self.found(verdict), [])
        for value in ["an idea", None, [1], [{}]]:
            with self.subTest(repr(value)):
                self.assert_refused(accepted, lambda v: v.update(ideas=value), "`ideas`")

    def test_a_key_the_shape_does_not_have_refuses(self) -> None:
        for made, change in [
            (accepted, lambda v: v.update(finding=[{"observed": "it fails"}])),
            (accepted, lambda v: v["criteria"][0].update(problem="it fails")),
            (rejected, lambda v: v["findings"][0].update(severity="low")),
        ]:
            self.assert_refused(made, change, "unknown key")


class VerdictGate(Repository):
    def setUp(self) -> None:
        super().setUp()
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.scratch = Path(tmp.name)
        proof(self.scratch)
        self.file = self.scratch / "verdict.json"

    def command(self, repo: Path | None = None, folder: Path | None = None) -> tuple[int, str]:
        out = io.StringIO()
        args = ["verdict", "--repo", str(repo or self.repo), "--verdict", str(self.file)]
        args += ["--folder", str(folder or self.scratch)]
        with redirect_stdout(out):
            code = gate.main(args)
        return code, out.getvalue()

    def write(self, verdict: object) -> None:
        self.file.write_text(json.dumps(verdict), encoding="utf-8")

    def test_a_verdict_of_head_passes_with_no_database(self) -> None:
        self.write(accepted(self.base))
        self.assertNotIn("DATABASE_URL", os.environ)
        self.assertEqual(self.command(), (0, "PASS verdict gate\n"))

    def assert_dirty_refused(self) -> None:
        self.write(accepted(self.base))
        code, out = self.command()
        self.assertEqual(code, 2, out)
        self.assertIn("uncommitted", out)

    def test_a_changed_tracked_file_is_refused(self) -> None:
        (self.repo / "web/app.css").write_text("c {}\n", encoding="utf-8")
        self.assert_dirty_refused()

    def test_an_untracked_file_is_refused(self) -> None:
        (self.repo / "web/new.css").write_text("c {}\n", encoding="utf-8")
        self.assert_dirty_refused()

    def test_no_setting_hides_an_untracked_file(self) -> None:
        git(self.repo, "config", "status.showUntrackedFiles", "no")
        (self.repo / "web/new.css").write_text("c {}\n", encoding="utf-8")
        self.assert_dirty_refused()

    def test_an_ignored_file_passes(self) -> None:
        self.base = commit(self.repo, {".gitignore": "built/\n"}, "ignore")
        (self.repo / "built").mkdir()
        (self.repo / "built/app.wasm").write_bytes(b"wasm")
        self.write(accepted(self.base))
        self.assertEqual(self.command(), (0, "PASS verdict gate\n"))

    def test_a_folder_in_the_worktree_or_around_it_is_refused(self) -> None:
        # Ignored, so the worktree is clean: it is the place that is refused.
        self.base = commit(self.repo, {".gitignore": "scratch/\n"}, "ignore")
        proof(self.repo / "scratch")
        links = tempfile.TemporaryDirectory()
        self.addCleanup(links.cleanup)
        into = Path(links.name) / "into"
        into.symlink_to(self.repo / "scratch")
        self.write(accepted(self.base))
        for name, repo, folder in [
            ("in the worktree", self.repo, self.repo / "scratch"),
            ("the worktree", self.repo, self.repo),
            ("around the worktree", self.repo, self.repo.parent),
            ("the root of the file system", self.repo, Path(self.repo.anchor)),
            ("a link into the worktree", self.repo, into),
            ("a way out and back in", self.repo, self.repo / "web" / ".." / "scratch"),
            ("in the worktree, which --repo names a folder of", self.repo / "web", self.repo / "scratch"),
        ]:
            with self.subTest(name):
                code, out = self.command(repo, folder)
                self.assertEqual(code, 2, out)
                self.assertIn("--folder", out)

    def test_the_case_of_the_folders_name_does_not_get_it_in(self) -> None:
        self.base = commit(self.repo, {".gitignore": "scratch/\n"}, "ignore")
        proof(self.repo / "scratch")
        other = self.repo.parent / self.repo.name.swapcase() / "scratch"
        if not other.is_dir():
            self.skipTest("this file system tells the cases apart")
        self.write(accepted(self.base))
        self.assertEqual(self.command(folder=other)[0], 2)

    def test_a_folder_beside_the_worktree_with_a_longer_name_passes(self) -> None:
        beside = self.repo.parent / (self.repo.name + "-scratch")
        self.addCleanup(shutil.rmtree, beside, True)
        proof(beside)
        self.write(accepted(self.base))
        self.assertEqual(self.command(folder=beside), (0, "PASS verdict gate\n"))

    def test_a_folder_that_is_no_directory_is_refused(self) -> None:
        (self.scratch / "loop").symlink_to("loop")
        # A verdict that shows no proof, so no missing file would stop it.
        self.write(dict(unjudged(), head=self.base))
        for name, folder in [
            ("not there", self.scratch / "none"),
            ("a link loop", self.scratch / "loop"),
            ("a file", self.scratch / "1.ts"),
            ("below a file", self.scratch / "1.ts" / "none"),
            ("a name too long", self.scratch / ("a" * 5000)),
            ("not there, in the worktree", self.repo / "none"),
        ]:
            with self.subTest(name):
                code, out = self.command(folder=folder)
                self.assertEqual(code, 2, out)
                self.assertIn("REFUSED verdict gate: --folder is not a directory: ", out)

    def test_a_script_that_is_the_verdict_file_fails(self) -> None:
        verdict = accepted(self.base)
        verdict["criteria"][0]["script"] = self.file.name
        self.write(verdict)
        code, out = self.command()
        self.assertEqual(code, 1, out)
        self.assertIn("`script` is the verdict file", out)

    def test_a_verdict_of_an_earlier_head_fails(self) -> None:
        self.write(accepted(self.base))
        commit(self.repo, {"web/app.css": "b {}\n"}, "moved on")
        code, out = self.command()
        self.assertEqual(code, 1, out)
        self.assertIn("FAIL verdict gate\n  problem: `head`", out)

    def test_a_file_that_cannot_be_read_as_json_is_refused(self) -> None:
        good = json.dumps(accepted(self.base))
        for name, content in [
            ("no file", None),
            ("empty", b""),
            ("not JSON", b"accept"),
            ("text around it", f"The verdict:\n{good}".encode()),
            ("not UTF-8", b"\xff\xfe"),
            ("a key twice", good.replace("{", '{"verdict": "reject", ', 1).encode()),
            ("not a number JSON knows", good.replace("{", '{"x": NaN, ', 1).encode()),
            ("nested too deep to read", b"[" * 100_000),
        ]:
            with self.subTest(name):
                self.file.unlink(missing_ok=True)
                if content is not None:
                    self.file.write_bytes(content)
                code, out = self.command()
                self.assertEqual(code, 2, out)
                self.assertTrue(out.startswith("REFUSED verdict gate: "), out)

    def test_a_folder_that_is_no_repository_is_refused(self) -> None:
        self.write(accepted(self.base))
        for repo in [self.scratch, self.scratch / "none"]:
            with self.subTest(repo.name):
                code, out = self.command(repo)
                self.assertEqual(code, 2, out)

    def test_each_argument_is_needed(self) -> None:
        args = ["--repo", str(self.repo), "--verdict", str(self.file), "--folder", str(self.scratch)]
        for at in (2, 4):
            with self.subTest(args[at]):
                err = io.StringIO()
                with redirect_stderr(err), self.assertRaises(SystemExit) as stopped:
                    gate.main(["verdict", *args[:at], *args[at + 2 :]])
                self.assertEqual(stopped.exception.code, 2)
                self.assertIn("verdict needs", err.getvalue())


if __name__ == "__main__":
    unittest.main()
