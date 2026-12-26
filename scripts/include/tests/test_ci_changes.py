"""The CI selector (scripts/ci/ci_changes.py, scripts/ci/spec-map.json): `just test-scripts`.

A pull request skips the Rust and browser jobs when it changes documentation only, and runs only the browser specs
its files can affect. These tests pin the rules, and fail when a spec is in no group or a source folder has no rule,
so a new one cannot be left out of the selection without a failure.
"""

from __future__ import annotations

import json
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts" / "ci"))

import ci_changes  # noqa: E402
import last_deploy  # noqa: E402

MAP = json.loads((ROOT / "scripts" / "ci" / "spec-map.json").read_text(encoding="utf-8"))
TIERS = json.loads((ROOT / "tests" / "e2e" / "tiers.json").read_text(encoding="utf-8"))
SPECS = sorted(p.name[: -len(".spec.ts")] for p in (ROOT / "tests" / "e2e" / "tests").glob("*.spec.ts"))


def paths_ignore(workflow: Path) -> dict[str, list[str] | None]:
    """Every event of a workflow's `on:` block, with its `paths-ignore` list or None when it has none.

    A line scan of the block-style YAML the workflows use: the standard library has no YAML parser.
    """
    lists: dict[str, list[str] | None] = {}
    event, inside, collecting = None, False, False
    for line in workflow.read_text(encoding="utf-8").splitlines():
        if not inside:
            inside = line.startswith("on:")
        elif line and not line.startswith((" ", "#")):
            break
        elif m := re.fullmatch(r"  ([\w-]+):.*", line):
            event, collecting = m.group(1), False
            lists[event] = None
        elif m := re.fullmatch(r"    ([\w-]+):.*", line):
            collecting = m.group(1) == "paths-ignore"
            if collecting:
                lists[event] = []
        elif collecting and (m := re.fullmatch(r"      - (.*)", line)):
            lists[event].append(m.group(1).strip().strip('"'))
    return lists


def pick(*files: str) -> ci_changes.Selection:
    return ci_changes.select(MAP, SPECS, list(files), tiers=TIERS)


TWO_EDITORS = ("cityloom_editor", "cityloom_records")
MARKED = "[package.metadata.cityloom]\neditor = true\n"


def manifests(root: Path, crates: dict) -> Path:
    """A crates/ tree with a Cargo.toml of the given text at each path under it."""
    for path, text in crates.items():
        (root / "crates" / path).mkdir(parents=True)
        (root / "crates" / path / "Cargo.toml").write_text(text, encoding="utf-8")
    return root


def without_rule(root: Path, folders: tuple) -> list:
    """What of the editor crates' src/ no rule of the spec map names: each folder by its mod.rs, each file."""
    found = []
    for folder in folders:
        for entry in sorted((root / folder / "src").iterdir()):
            path = entry.relative_to(root).as_posix() + ("/mod.rs" if entry.is_dir() else "")
            if not ci_changes.matched(MAP, path):
                found.append(path)
    return found


def missing_sonar_sources(properties: str, folders: tuple) -> list:
    """The editor crates' src/ folders that `sonar.sources` does not name."""
    (line,) = re.findall(r"(?m)^sonar\.sources=(.*)$", properties)
    named = {entry.strip() for entry in line.split(",")}
    return [f"{folder}/src" for folder in folders if f"{folder}/src" not in named]


class EditorCrates(unittest.TestCase):
    """The editor's crates are those whose manifest marks them, however deep in crates/."""

    def test_they_are_read_from_the_manifests_at_any_depth_and_sorted(self):
        with tempfile.TemporaryDirectory() as d:
            root = manifests(Path(d), {"cityloom_records": MARKED, "a/group/cityloom_editor": MARKED, "cityloom_streetsmodel": "[package]\n"})
            self.assertEqual(ci_changes.editor_crates(root), ["cityloom_editor", "cityloom_records"])
            self.assertEqual(
                ci_changes.editor_crate_folders(root),
                {"cityloom_editor": "crates/a/group/cityloom_editor", "cityloom_records": "crates/cityloom_records"},
            )

    def test_a_manifest_marks_its_crate_only_in_its_own_table(self):
        self.assertTrue(ci_changes.marks_an_editor_crate('[package]\nname = "a"\n\n' + MARKED + "\n[dependencies]\n"))
        self.assertTrue(ci_changes.marks_an_editor_crate("  [package.metadata.cityloom]\n# why\n  editor=true\n"))
        for manifest in (
            "",
            "[package.metadata.cityloom]\neditor = false\n",
            "[package.metadata.cityloom]\n[features]\neditor = true\n",
            "editor = true\n",
        ):
            with self.subTest(manifest):
                self.assertFalse(ci_changes.marks_an_editor_crate(manifest))

    def test_the_editor_is_among_them(self):
        self.assertIn("cityloom_editor", ci_changes.editor_crates(ROOT))

    def test_the_editor_part_is_every_editor_crate_and_the_others_leave_each_out(self):
        s = ci_changes.Selection(editors=TWO_EDITORS, tiers=TIERS)
        self.assertEqual(
            s.rust_parts,
            [
                {"name": "editor", "args": "-p cityloom_editor -p cityloom_records"},
                {"name": "others", "args": "--workspace --exclude cityloom_editor --exclude cityloom_records"},
            ],
        )
        s = ci_changes.Selection(editors=TWO_EDITORS, crates=["cityloom_streetsmodel", "cityloom_records"], tiers=TIERS)
        self.assertEqual(
            s.rust_parts, [{"name": "editor", "args": "-p cityloom_records"}, {"name": "others", "args": "-p cityloom_streetsmodel"}]
        )

    def test_a_message_file_of_an_editor_crate_selects_every_editor_crate(self):
        # The tests of every editor crate read all the words from disk, whichever crate holds them.
        dependents = {"cityloom_editor": set(), "cityloom_records": set(), "cityloom_server": set()}
        for f in ("crates/cityloom_editor/src/map/i18n/en.ftl", "crates/cityloom_records/src/shared/i18n/fr.ftl"):
            with self.subTest(f):
                self.assertEqual(ci_changes.rust_crates(MAP, [f], dependents, TWO_EDITORS), list(TWO_EDITORS))
        for f, crate in (("crates/cityloom_records/src/shared/units.rs", "cityloom_records"), ("crates/cityloom_server/i18n/en.ftl", "cityloom_server")):
            with self.subTest(f):
                self.assertEqual(ci_changes.rust_crates(MAP, [f], dependents, TWO_EDITORS), [crate])

    def test_a_second_editor_crates_files_are_served_as_the_firsts_are(self):
        carved = ci_changes.carved_out(("crates/cityloom_editor", "crates/cityloom_records"))
        with mock.patch.object(ci_changes, "CARVED_OUT", carved):
            for name in ("shared/contrast.rs", "city/store.rs", "sync/model.rs"):
                with self.subTest(name):
                    self.assertTrue(ci_changes.served("crates/cityloom_records/src/" + name))
            for name in ("guard_sources.rs", "manifest_guard.rs", "ui_guard.rs"):
                with self.subTest(name):
                    self.assertFalse(ci_changes.served("crates/cityloom_records/src/" + name))

    def test_sonar_analyses_every_editor_crate(self):
        # sonar.sources names its folders one by one: a new editor crate needs its line.
        properties = (ROOT / "sonar-project.properties").read_text(encoding="utf-8")
        self.assertEqual(missing_sonar_sources(properties, ci_changes.EDITOR_FOLDERS), [])

    def test_an_editor_crate_sonar_does_not_name_is_found(self):
        folders = ("crates/cityloom_editor", "crates/cityloom_records")
        properties = "sonar.sources=crates/cityloom_editor/src,web\nsonar.tests=crates/cityloom_records/src\n"
        self.assertEqual(missing_sonar_sources(properties, folders), ["crates/cityloom_records/src"])


class Selection(unittest.TestCase):
    def test_a_coordinator_change_runs_no_product_test(self):
        # Treadle is a Cargo workspace of its own, which no CI job builds: its tests are run by hand.
        s = pick(".claude/factory/coordinator/treadle-core/src/lib.rs")
        self.assertFalse(s.rust)

    def test_a_change_to_the_bazel_check_alone_runs_no_browser_test(self):
        # No browser test reads it: it builds and tests beside the required checks.
        s = pick(".github/workflows/bazel.yml")
        self.assertFalse(s.all)
        self.assertEqual(s.specs, [])
        self.assertFalse(s.browser)

    def test_documentation_alone_skips_everything(self):
        s = pick("website/docs/intro.md", "README.md", "website/i18n/fr-CA/x.md", "docs/superpowers/plans/a.md")
        self.assertTrue(s.docs_only)
        self.assertEqual(s.specs, [])
        self.assertFalse(s.browser)

    def test_documentation_and_ci_configuration_need_no_version_bump(self):
        # Neither changes anything the pages show (the version is in their menu).
        for files in (
            ["website/docs/intro.md"],
            [".github/workflows/presubmit.yml"],
            [".github/workflows/docs.yml", "website/docs/intro.md", "CLAUDE.md"],
            [".github/labels.yml", ".github/ISSUE_TEMPLATE/bug.yml"],
            ["scripts/ci/ci_changes.py", "scripts/ci/spec-map.json", "scripts/include/tests/test_ci_changes.py"],
            [".claude/agents/deploy.md", ".github/workflows/presubmit.yml"],
            ["scripts/check-version.sh", ".claude/agents/integrate.md", "CLAUDE.md"],
        ):
            with self.subTest(files):
                self.assertFalse(pick(*files).version)

    def test_ci_configuration_alone_still_runs_every_test(self):
        s = pick(".github/workflows/presubmit.yml", "website/docs/intro.md")
        self.assertFalse(s.version)
        self.assertTrue(s.all)

    def test_anything_else_needs_a_version_bump(self):
        for files in (
            ["crates/cityloom_junction/src/junction/model.rs"],
            [".github/workflows/presubmit.yml", "web/app.css"],
            ["scripts/build.sh"],
            ["something-new/file.rs"],
        ):
            with self.subTest(files):
                self.assertTrue(pick(*files).version)

    def test_an_unknown_change_needs_a_version_bump(self):
        self.assertTrue(ci_changes.select(MAP, SPECS, [], tiers=TIERS).version)

    def test_documentation_with_code_is_code(self):
        s = pick("README.md", "crates/cityloom_junction/src/junction/model/mod.rs")
        self.assertFalse(s.docs_only)
        self.assertTrue(s.ui)

    def test_one_slice_runs_its_specs_and_the_cross_ones(self):
        s = pick("crates/cityloom_junction/src/junction/vm/mod.rs")
        self.assertIn("junction", s.specs)
        self.assertIn("a11y", s.specs)
        self.assertNotIn("street", s.specs)
        self.assertNotIn("sync", s.specs)
        self.assertFalse(s.all)

    def test_editor_code_starts_neither_a_database_nor_the_archive(self):
        editor = [f"cityloom_editor/src/{f}" for f in ("map/model/network.rs",)]
        for f in ("cityloom_street/src/street/vm/mod.rs", "cityloom_junction/src/junction/view/iso/mod.rs", "cityloom_restriction/src/restriction/model.rs", *editor):
            with self.subTest(f):
                s = pick(f"crates/{f}")
                self.assertTrue(s.ui)
                self.assertFalse(s.integration)
                self.assertFalse(s.e2e)

    def test_the_list_of_projects_runs_the_home_specs_and_the_project_store_runs_every_page_that_opens_one(self):
        for f in ("vm.rs", "view.rs", "text.rs", "i18n/en.ftl"):
            with self.subTest(f):
                s = pick(f"crates/cityloom_editor/src/project/{f}")
                self.assertIn("projects", s.specs)
                self.assertIn("a11y", s.specs)
                self.assertNotIn("map", s.specs)
                self.assertNotIn("sync", s.specs)
        # Which project a page opens, the list's store and the move of the old work: every page and the sync use them.
        for f in ("context.rs", "store.rs", "model.rs", "migrate.rs", "mod.rs"):
            with self.subTest(f):
                s = pick(f"crates/cityloom_editor/src/project/{f}")
                for spec in ("projects", "home", "map", "street", "junction", "sync", "account", "archive", "a11y"):
                    self.assertIn(spec, s.specs)
                self.assertTrue(s.integration)
                self.assertTrue(s.e2e)

    def test_the_projects_their_copies_and_the_sync_run_the_share_spec(self):
        # The home page's row links to sharing; a shared design opens as a copy (`project/copies.rs`), which the
        # pages' lookup and the sync keep apart from the person's projects (#221).
        editor = [f"cityloom_editor/src/project/{f}" for f in ("vm.rs", "copies.rs", "context.rs", "store.rs")]
        for f in (*editor, "cityloom_sync/src/sync/local.rs"):
            with self.subTest(f):
                self.assertIn("share", pick(f"crates/{f}").specs)

    def test_the_server_and_the_sync_run_the_integration_tier(self):
        self.assertTrue(pick("crates/cityloom_server/src/app.rs").integration)
        s = pick("crates/cityloom_sync/src/sync/vm.rs")
        self.assertTrue(s.integration)
        self.assertFalse(s.e2e)
        self.assertTrue(pick("crates/cityloom_editor/src/account/vm.rs").integration)

    def test_the_builder_runs_every_spec(self):
        # it packs the archive the E2E tier serves, and makes the fixtures' network tiles every UI and integration spec
        # is served (`cityloom_streetmodel_builder fixture`, `just e2e-fixtures`)
        for path in ("crates/streets/cityloom_streetmodel_builder/src/archive.rs", "crates/streets/cityloom_streetmodel_builder/src/commands.rs"):
            with self.subTest(path):
                s = pick(path)
                self.assertTrue(s.all)
                self.assertTrue(s.ui and s.integration and s.e2e)

    def test_a_unit_test_file_runs_no_browser_test(self):
        s = pick("crates/cityloom_street/src/street/view/tests.rs", "crates/cityloom_editor/src/map/view/tests.rs")
        self.assertFalse(s.docs_only)
        self.assertEqual(s.specs, [])
        self.assertFalse(s.browser)

    def test_a_changed_spec_runs_itself_alone(self):
        s = pick("tests/e2e/tests/speed.spec.ts")
        self.assertEqual(s.specs, ["speed"])

    def test_a_helper_of_the_specs_runs_all(self):
        self.assertTrue(pick("tests/e2e/tests/fixtures.ts").all)
        self.assertTrue(pick("tests/e2e/playwright.config.ts").all)

    def test_shared_code_and_the_build_run_all(self):
        for f in ("crates/cityloom_shared/src/shared/ports.rs", "web/app.css", "justfile", ".github/workflows/presubmit.yml", "Cargo.lock", "crates/cityloom_server/src/app.rs", "scripts/build.sh"):
            with self.subTest(f):
                self.assertTrue(pick(f).all)

    def test_a_file_no_rule_names_runs_all(self):
        s = pick("something-new/file.rs")
        self.assertTrue(s.all)
        self.assertFalse(s.docs_only)

    def test_a_folder_of_src_no_rule_names_runs_all(self):
        self.assertTrue(pick("crates/cityloom_editor/src/brand_new/mod.rs").all)

    def test_slices_union(self):
        s = pick("crates/cityloom_junction/src/junction/vm/mod.rs", "crates/cityloom_editor/src/account/vm.rs")
        self.assertIn("junction", s.specs)
        self.assertIn("account-server", s.specs)

    def test_all_wins_over_a_narrow_file(self):
        s = pick("crates/cityloom_junction/src/junction/vm/mod.rs", "web/app.css")
        self.assertTrue(s.all)

    def test_shared_code_and_main_run_every_tier(self):
        s = pick("web/app.css")
        self.assertTrue(s.ui and s.integration and s.e2e)
        self.assertTrue(ci_changes.select(MAP, SPECS, [], tiers=TIERS).e2e)

    def test_a_changed_spec_runs_its_own_tier_alone(self):
        s = pick("tests/e2e/tests/sync.spec.ts")
        self.assertTrue(s.integration)
        self.assertFalse(s.ui or s.e2e)
        s = pick("tests/e2e/tests/serve.spec.ts")
        self.assertTrue(s.e2e)
        self.assertFalse(s.ui or s.integration)

    def test_no_files_runs_all(self):
        s = pick()
        self.assertTrue(s.all)

    def test_arguments_for_each_tier(self):
        s = pick("web/app.css")
        self.assertEqual((s.spec_args("ui"), s.spec_args("integration"), s.spec_args("e2e")), ("", "", ""))
        s = pick("tests/e2e/tests/speed.spec.ts", "tests/e2e/tests/curb.spec.ts", "tests/e2e/tests/sync.spec.ts")
        self.assertEqual(s.spec_args("ui"), "tests/curb.spec.ts tests/speed.spec.ts")
        self.assertEqual(s.spec_args("integration"), "tests/sync.spec.ts")

    def test_the_archive_spec_repeats_the_pages_over_the_archive(self):
        s = pick("tests/e2e/tests/archive.spec.ts")
        self.assertEqual(s.spec_args("e2e"), "tests/archive.spec.ts tests/map.spec.ts tests/street.spec.ts")
        self.assertEqual(pick("tests/e2e/tests/serve.spec.ts").spec_args("e2e"), "tests/serve.spec.ts")


class Crates(unittest.TestCase):
    """A pull request runs the Rust tests of the crates it touches and of the crates that depend on them."""

    def test_the_dependents_are_read_from_the_manifests(self):
        d = ci_changes.crate_dependents()
        self.assertEqual(
            d["cityloom_streetsmodel"],
            {"cityloom_city", "cityloom_editor", "cityloom_restriction", "cityloom_server", "cityloom_shared", "cityloom_street", "cityloom_streetmodel_builder"},
            "the crates that name it as a path dependency",
        )
        self.assertEqual(d["cityloom_server"], set(), "nothing depends on the server")
        self.assertIn("cityloom_report_pdf", d["cityloom_report"])
        # The editor's controls depend on no crate of the workspace (so on no wording), and a change to them runs every spec.
        self.assertEqual(d["cityloom_ui"], {"cityloom_editor", "cityloom_junction", "cityloom_shell", "cityloom_street"}, "only the editor's crates use the controls")
        self.assertEqual([name for name, users in d.items() if "cityloom_ui" in users], [], "cityloom_ui depends on none")
        self.assertTrue(pick("crates/cityloom_ui/src/radio.rs").all)

    def test_a_crate_runs_with_what_depends_on_it_however_far(self):
        # report -> report_pdf, junction, shared, street and editor; shared -> cityloom_streetmodel_builder; builder -> server
        self.assertEqual(
            pick("crates/cityloom_report/src/lib.rs").crates,
            ["cityloom_city", "cityloom_editor", "cityloom_junction", "cityloom_report", "cityloom_report_pdf", "cityloom_restriction", "cityloom_server", "cityloom_shared", "cityloom_shell", "cityloom_standards", "cityloom_street", "cityloom_streetmodel_builder", "cityloom_sync"],
        )

    def test_a_crate_in_a_group_folder_is_found_with_what_depends_on_it(self):
        d = ci_changes.crate_dependents()
        self.assertEqual(d["cityloom_transitmodel"], {"cityloom_transitmodel_builder", "cityloom_server"})
        self.assertEqual(d["cityloom_transitmodel_builder"], {"cityloom_server"})
        self.assertEqual(pick("crates/transit/cityloom_transitmodel/src/lib.rs").crates,
                         ["cityloom_server", "cityloom_transitmodel", "cityloom_transitmodel_builder"])
        self.assertEqual(pick("crates/transit/cityloom_transitmodel_builder/transit_feeds.json").crates,
                         ["cityloom_server", "cityloom_transitmodel_builder"])

    def test_every_crate_is_a_member_of_the_workspace(self):
        # Cargo says nothing about a crate that no pattern of `members` names: it is never built or tested.
        manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        patterns = re.findall(r'"([^"]+)"', re.search(r"(?m)^members = \[(.*)\]$", manifest).group(1))
        for folder in ci_changes.crate_dirs().values():
            path = folder.relative_to(ROOT).as_posix()
            with self.subTest(path):
                self.assertTrue(any(ci_changes.glob(p, path) for p in patterns), f"no pattern of `members` names {path}")

    def test_the_server_alone_runs_alone(self):
        s = pick("crates/cityloom_server/src/app.rs")
        self.assertEqual(s.crates, ["cityloom_server"])
        self.assertEqual(s.rust_parts, [{"name": "others", "args": "-p cityloom_server"}])
        self.assertTrue(s.server_release)
        self.assertFalse(s.wasm, "the server is not built for the browser")
        self.assertEqual(s.wasm_args, "")

    # The editor's tests take as long as all the others, so they are a part of their own.
    EVERY_CRATE = [{"name": "editor", "args": "-p cityloom_city -p cityloom_editor -p cityloom_junction -p cityloom_restriction -p cityloom_shared -p cityloom_shell -p cityloom_standards -p cityloom_street -p cityloom_sync"},
                   {"name": "others", "args": "--workspace --exclude cityloom_city --exclude cityloom_editor --exclude cityloom_junction --exclude cityloom_restriction --exclude cityloom_shared --exclude cityloom_shell --exclude cityloom_standards --exclude cityloom_street --exclude cityloom_sync"}]

    def test_the_parts_hold_each_selected_crate_once(self):
        s = pick("crates/cityloom_report/src/lib.rs")
        self.assertEqual([p["name"] for p in s.rust_parts], ["editor", "others"])
        named = " ".join(p["args"] for p in s.rust_parts).replace("-p ", "").split()
        self.assertEqual(sorted(named), s.crates)
        self.assertEqual(s.rust_parts[0]["args"], "-p cityloom_city -p cityloom_editor -p cityloom_junction -p cityloom_restriction -p cityloom_shared -p cityloom_shell -p cityloom_standards -p cityloom_street -p cityloom_sync")

    def test_no_crate_is_no_part(self):
        self.assertEqual(pick("tests/e2e/tests/street.spec.ts").rust_parts, [])
        self.assertEqual(pick("website/docs/a.md").rust_parts, [])

    def test_cargo_is_told_which_of_two_crates_of_one_name(self):
        # The design system has a crate called cityloom_ui too, and `cargo test -p cityloom_ui` is then an error.
        s = pick("crates/cityloom_ui/src/radio.rs")
        self.assertIn("cityloom_ui", s.crates)
        for args in (s.rust_parts[-1]["args"], s.wasm_args):
            self.assertRegex(args, r"-p cityloom_ui@\d+\.\d+\.\d+( |$)")

    def test_every_crate_is_named_so_that_the_lock_has_one(self):
        lock = re.findall(r'(?m)^name = "(.+)"\nversion = "(.+)"$', (ROOT / "Cargo.lock").read_text(encoding="utf-8"))
        for crate in ci_changes.crate_dependents():
            with self.subTest(crate):
                name, _, version = ci_changes.crate_spec(crate).partition("@")
                self.assertEqual(len([1 for n, v in lock if n == name and version in ("", v)]), 1)

    def test_a_crate_is_named_with_its_version_only_when_it_has_to_be(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.assertEqual(ci_changes.crate_spec("a", root), "a", "nothing to read")
            (root / "crates" / "a").mkdir(parents=True)
            (root / "crates" / "a" / "Cargo.toml").write_text('[package]\nname = "a"\nversion = "1.2.3"\n', encoding="utf-8")
            one = '[[package]]\nname = "a"\nversion = "1.2.3"\n\n[[package]]\nname = "ab"\nversion = "1.0.0"\n'
            (root / "Cargo.lock").write_text(one, encoding="utf-8")
            self.assertEqual(ci_changes.crate_spec("a", root), "a")
            (root / "Cargo.lock").write_text(one + '\n[[package]]\nname = "a"\nversion = "4.0.0"\n', encoding="utf-8")
            self.assertEqual(ci_changes.crate_spec("a", root), "a@1.2.3")

    def test_the_wasm_check_leaves_out_what_the_browser_does_not_load(self):
        s = pick("crates/cityloom_report/src/lib.rs")
        self.assertEqual(s.wasm_args, "-p cityloom_city -p cityloom_editor -p cityloom_junction -p cityloom_report -p cityloom_report_pdf -p cityloom_restriction -p cityloom_shared -p cityloom_shell -p cityloom_standards -p cityloom_street -p cityloom_sync")
        self.assertTrue(s.wasm)

    def test_a_citys_or_regions_config_runs_every_crate_and_no_browser_spec(self):
        # The builder's tests load every file of cities/ and regions/; the specs' road data is the e2e fixtures', not theirs.
        files = sorted(p.relative_to(ROOT).as_posix() for folder in ("cities", "regions") for p in (ROOT / folder).glob("*.toml"))
        self.assertIn("cities/montreal.toml", files, "cities/ has no config of Montréal")
        self.assertIn("regions/metro-areas.toml", files, "regions/ has no config of the metropolitan areas")
        for f in files:
            with self.subTest(f):
                s = pick(f)
                self.assertIsNone(s.crates)
                self.assertTrue(s.rust and s.version)
                self.assertEqual(s.specs, [])
                self.assertFalse(s.browser)

    def test_a_change_no_crate_reads_runs_no_crate(self):
        for f in ("tests/e2e/tests/street.spec.ts", "scripts/include/tests/test_ci_changes.py", "website/docs/a.md"):
            with self.subTest(f):
                s = pick(f, "scripts/ci/spec-map.json")
                self.assertEqual(s.crates, [])
                self.assertFalse(s.rust or s.wasm or s.server_release)

    def test_what_every_crate_reads_runs_every_crate(self):
        # The tests include the pages and fonts of web/, read the fixtures and are built by the manifests and the workflows.
        for f in (
            "web/street.html",
            "tests/e2e/fixtures/plateau.osm.pbf",
            "Cargo.lock",
            "Cargo.toml",
            "justfile",
            ".github/workflows/presubmit.yml",
            "scripts/build.sh",
            "rust-toolchain.toml",
            "crates/new_crate/src/lib.rs",
        ):
            with self.subTest(f):
                s = pick(f)
                self.assertIsNone(s.crates)
                self.assertEqual((s.rust_parts, s.wasm_args), (self.EVERY_CRATE, ""))
                self.assertTrue(s.rust and s.wasm and s.server_release)

    def test_a_file_among_changed_crates_does_not_narrow_a_wider_change(self):
        s = pick("crates/cityloom_server/src/app.rs", "web/app.css")
        self.assertIsNone(s.crates)

    def test_a_bare_version_bump_runs_every_crate(self):
        # `changed_files` leaves the bump out, so nothing is left to narrow by: the doubtful case runs everything.
        s = ci_changes.select(MAP, SPECS, [], tiers=TIERS, empty_means_none=True)
        self.assertIsNone(s.crates)

    def test_the_wasm_exclusions_are_the_justfiles(self):
        just = (ROOT / "justfile").read_text(encoding="utf-8")
        recipe = re.search(r"(?m)^test-wasm.*\n(?:    .*\n)+", just)
        self.assertIsNotNone(recipe)
        for name in ci_changes.NOT_WASM:
            self.assertIn(f"--exclude {name}", recipe.group(0))
        crates = set(ci_changes.crate_dirs())
        self.assertLessEqual(set(ci_changes.NOT_WASM), crates)

    def test_the_server_feature_is_only_asked_when_the_server_is_tested(self):
        # `cargo test -p other --features cityloom_server/test-provider` is an error: the recipe adds it when it is given the
        # server, by name or in the workspace.
        just = (ROOT / "justfile").read_text(encoding="utf-8")
        self.assertRegex(just, r'\*"-p cityloom_server "\* \| \*" --workspace "\*\) exec cargo test \{\{crates\}\} --features cityloom_server/test-provider')
        self.assertRegex(just, r"\*\) exec cargo test \{\{crates\}\} ;;")


class PageFiles(unittest.TestCase):
    """A page's own files run that page's specs and the cross-page ones, not every spec."""

    def test_a_page_runs_its_own_specs_and_the_cross_ones(self):
        for f, own, other in (
            ("web/account.js", ("account", "account-server"), ("map", "street", "junction", "sync")),
            ("web/map.js", ("map", "world"), ("account", "street", "home")),
            ("web/street.html", ("street", "curb"), ("map", "account")),
            ("web/intersection.html", ("junction",), ("street", "map")),
            ("web/timeline.css", ("timeline",), ("map", "account")),
            ("web/share.js", ("share",), ("map", "timeline")),
            ("web/home.css", ("home", "projects", "about"), ("map", "street")),
        ):
            with self.subTest(f):
                s = pick(f)
                self.assertFalse(s.all)
                for spec in own + ("a11y", "shell"):
                    self.assertIn(spec, s.specs)
                for spec in other:
                    self.assertNotIn(spec, s.specs)

    def test_every_html_page_names_its_own_specs(self):
        for page in sorted((ROOT / "web").glob("*.html")):
            with self.subTest(page.name):
                self.assertFalse(pick(f"web/{page.name}").all, "a page with no rule of its own runs every spec")

    def test_what_every_page_loads_runs_every_spec(self):
        for f in ("web/app.css", "web/boot.js", "web/city.js", "web/brand.svg", "web/fonts/NotoSans-Regular.ttf"):
            with self.subTest(f):
                self.assertTrue(pick(f).all)

    def test_the_map_runtime_runs_the_map_and_the_about_page(self):
        # The About page draws a city of the project opened last with the same map code.
        s = pick("web/mapcanvas.js")
        self.assertLessEqual({"map", "about", "a11y"}, set(s.specs))
        self.assertFalse(s.all)

    def test_a_helper_runs_the_specs_that_import_it(self):
        helpers = ROOT / "tests" / "e2e" / "tests"
        users = sorted(
            p.name[: -len(".spec.ts")] for p in helpers.glob("*.spec.ts") if "account-helpers" in p.read_text(encoding="utf-8")
        )
        self.assertEqual(pick("tests/e2e/tests/account-helpers.ts").specs, users)

    def test_the_scripts_that_only_the_ci_jobs_run_need_no_browser_spec(self):
        for f in ("scripts/check-no-fake.sh", "scripts/check-version.sh", "deploy/Dockerfile", ".github/workflows/docs.yml"):
            with self.subTest(f):
                self.assertEqual(pick(f).specs, [])
        for f in ("scripts/build.sh", "scripts/pin-server.sh", ".github/workflows/presubmit.yml"):
            with self.subTest(f):
                self.assertTrue(pick(f).all)

    def test_a_change_to_the_images_workflow_runs_every_spec(self):
        # CI's jobs run in the toolchain images, built by this workflow from landovskis/build: a pull request that
        # changes how they are built is tested on them, browser tiers included, not first on main.
        # The Rust release is in the images' tag: a bump of rust-toolchain.toml rebuilds them and runs every spec.
        for f in (".github/workflows/images.yml", "rust-toolchain.toml"):
            with self.subTest(f):
                self.assertTrue(pick(f).all)
                self.assertTrue(pick(f).browser)


class Globs(unittest.TestCase):
    def test_star_stays_in_a_folder_and_double_star_crosses(self):
        self.assertTrue(ci_changes.glob("tests/e2e/tests/*.spec.ts", "tests/e2e/tests/a.spec.ts"))
        self.assertFalse(ci_changes.glob("tests/e2e/tests/*.spec.ts", "tests/e2e/tests/sub/a.spec.ts"))
        self.assertTrue(ci_changes.glob("**/*.md", "README.md"))
        self.assertTrue(ci_changes.glob("**/*.md", "a/b/c.md"))
        self.assertTrue(ci_changes.glob("**/tests.rs", "crates/cityloom_editor/src/street/view/tests.rs"))
        self.assertTrue(ci_changes.glob("website/**", "website/docs/a.md"))
        self.assertFalse(ci_changes.glob("website/**", "websites/a"))


class VersionOnly(unittest.TestCase):
    TOML = 'name = "x"\nversion = "0.1.0"\n[dependencies]\na = "1"\n'
    LOCK = '[[package]]\nname = "dep"\nversion = "1.0.0"\n\n[[package]]\nname = "cityloom_editor"\nversion = "0.1.0"\n'

    def test_a_version_bump_is_not_a_change(self):
        self.assertEqual(ci_changes.normalize_toml(self.TOML), ci_changes.normalize_toml(self.TOML.replace("0.1.0", "0.2.0")))
        self.assertEqual(ci_changes.normalize_lock(self.LOCK), ci_changes.normalize_lock(self.LOCK.replace('editor"\nversion = "0.1.0', 'editor"\nversion = "0.2.0')))

    def test_a_dependency_change_is_one(self):
        self.assertNotEqual(ci_changes.normalize_toml(self.TOML), ci_changes.normalize_toml(self.TOML.replace('a = "1"', 'a = "2"')))
        self.assertNotEqual(ci_changes.normalize_lock(self.LOCK), ci_changes.normalize_lock(self.LOCK.replace("1.0.0", "1.0.1")))


class Coverage(unittest.TestCase):
    """Every spec and every source folder is accounted for."""

    def test_every_spec_is_in_a_group(self):
        grouped = {s for specs in MAP["groups"].values() for s in specs}
        self.assertEqual([s for s in SPECS if s not in grouped], [], "a spec in no group of scripts/ci/spec-map.json")
        self.assertEqual(sorted(grouped - set(SPECS)), [], "a group names a spec that is not there")

    def test_every_spec_is_in_exactly_one_tier(self):
        tiers = {name: specs for name, specs in TIERS.items() if name in ("ui", "integration", "e2e")}
        self.assertEqual(sorted(tiers), ["e2e", "integration", "ui"])
        for spec in SPECS:
            with self.subTest(spec):
                in_tiers = [name for name, specs in tiers.items() if spec in specs]
                self.assertEqual(len(in_tiers), 1, f"{spec} is in {in_tiers or 'no tier'} of tests/e2e/tiers.json, not exactly one")
        named = {s for specs in tiers.values() for s in specs}
        self.assertEqual(sorted(named - set(SPECS)), [], "a tier names a spec that is not there")
        for name, specs in tiers.items():
            self.assertEqual(len(specs), len(set(specs)), f"{name} lists a spec twice")

    def test_the_archive_run_repeats_ui_specs_only(self):
        for spec in TIERS["archive_also"]:
            self.assertIn(spec, TIERS["ui"], f"{spec} is repeated in archive mode but is not a UI spec")

    def test_the_browser_tests_live_under_tests(self):
        self.assertTrue((ROOT / "tests" / "e2e" / "tiers.json").is_file())
        # A checkout from before the move keeps an untracked e2e/ (node_modules, generated fixtures): only git's files count.
        self.assertEqual(ci_changes.git("ls-files", "e2e").splitlines(), [])

    def test_nothing_names_the_old_folder(self):
        # The plans and designs under docs/superpowers record what was true when they were written.
        old = re.compile(r"(?<![\w/.-])e2e/|\bcd e2e\b|in `e2e`|et dans `e2e`|in e2e\b|<wt>/e2e\b")
        found = []
        for f in ci_changes.git("ls-files").splitlines():
            if f.startswith("docs/superpowers/") or f.endswith("package-lock.json") or f == "scripts/include/tests/test_ci_changes.py" or not (ROOT / f).is_file():
                continue
            try:
                text = (ROOT / f).read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            found += [f"{f}:{n}" for n, line in enumerate(text.splitlines(), 1) if old.search(line)]
        self.assertEqual(found, [], "these still name e2e/, which is tests/e2e/ now")

    def test_the_prettier_commands_run_from_tests_e2e_reach_the_root(self):
        command = re.compile(r"cd tests/e2e && npx prettier --ignore-path (\S+)[^`\n]*?((?:\.\./)+[\w.*/-]+)?[`\n]")
        checked = 0
        for f in ci_changes.git("ls-files", "*.md", "justfile").splitlines():
            for m in command.finditer((ROOT / f).read_text(encoding="utf-8")):
                for target in filter(None, m.groups()):
                    checked += 1
                    with self.subTest(f"{f}: {target}"):
                        self.assertTrue((ROOT / "tests" / "e2e" / target.split("*")[0]).resolve().exists(), f"{target} from tests/e2e/")
        self.assertGreater(checked, 0)

    def test_every_source_folder_has_a_rule(self):
        self.assertEqual(without_rule(ROOT, ci_changes.EDITOR_FOLDERS), [], "no rule in scripts/ci/spec-map.json names these")

    def test_a_folder_of_any_editor_crate_needs_a_rule(self):
        folders = ("crates/cityloom_editor", "crates/cityloom_records")
        with tempfile.TemporaryDirectory() as d:
            for path in ("crates/cityloom_editor/src/map/mod.rs", "crates/cityloom_records/src/bikeshare/mod.rs"):
                (Path(d) / path).parent.mkdir(parents=True)
                (Path(d) / path).write_text("", encoding="utf-8")
            self.assertEqual(without_rule(Path(d), folders), ["crates/cityloom_records/src/bikeshare/mod.rs"])
            with self.assertRaises(FileNotFoundError):
                without_rule(Path(d), ("crates/cityloom_editor", "crates/cityloom_gone"))

    def test_every_crate_has_a_rule(self):
        for entry in sorted((ROOT / "crates").iterdir()):
            path = f"crates/{entry.name}/src/lib.rs"
            with self.subTest(path):
                self.assertTrue(ci_changes.matched(MAP, path), f"no rule in scripts/ci/spec-map.json names {path}")

    def test_every_top_level_entry_has_a_rule(self):
        # What git tracks: an untracked folder (a build's output, an old checkout's e2e/) is no change a PR can make.
        tracked = ci_changes.git("ls-files").splitlines()
        entries = sorted({f.split("/", 1)[0] + ("/x" if "/" in f else "") for f in tracked})
        for path in entries:
            name = path.removesuffix("/x")
            # The crates are checked on their own; the rest is the assistant's.
            if name in (".claude", ".impeccable", ".kiln", "crates"):
                continue
            with self.subTest(path):
                self.assertTrue(ci_changes.matched(MAP, path), f"no rule in scripts/ci/spec-map.json names {path}")

    def test_the_rules_are_well_formed(self):
        for rule in MAP["rules"]:
            self.assertTrue(rule["paths"])
            self.assertTrue(rule.get("docs") or "specs" in rule)
            specs = rule.get("specs", [])
            if isinstance(specs, list):
                for s in specs:
                    self.assertTrue(s.startswith("@") and s[1:] in MAP["groups"] or s in SPECS, f"unknown {s}")
            else:
                self.assertIn(specs, ("all", "none", "self"))

    def test_the_workflows_ignore_exactly_the_documentation(self):
        # postsubmit.yml and sonar.yml do not start for documentation alone; their `paths-ignore` lists
        # must be the `docs` rule, or a file would start no test at all, or start every job for a change the selector
        # calls documentation. Every event a change starts (all but a manual run) has the list; the order does not matter.
        docs = sorted(next(r["paths"] for r in MAP["rules"] if r.get("docs")))
        events = {
            "postsubmit.yml": {"push"},
            "sonar.yml": {"push", "pull_request"},
        }
        for workflow, started_by in events.items():
            with self.subTest(workflow):
                lists = paths_ignore(ROOT / ".github" / "workflows" / workflow)
                self.assertLessEqual(started_by, set(lists), f"{workflow}: {sorted(lists)}")
                for event, paths in lists.items():
                    if event != "workflow_dispatch":
                        self.assertEqual(sorted(paths or []), docs, f"{workflow} {event}")


def use_paths(tree: str, head: tuple[str, ...] = ()):
    """Every path a `use` tree names, `{...}` groups taken apart; a name given with `as` ends in "as"."""
    tree = tree.strip()
    brace = tree.find("{")
    if brace < 0:
        path, *alias = re.split(r"\s+as\s+", tree)
        yield head + tuple(part.strip() for part in path.split("::") if part.strip()) + (("as",) if alias else ())
        return
    head += tuple(part.strip() for part in tree[:brace].split("::") if part.strip())
    depth, part = 0, ""
    for c in tree[brace + 1 : tree.rindex("}")] + ",":
        depth += {"{": 1, "}": -1}.get(c, 0)
        if c != "," or depth:
            part += c
        else:
            if part.strip():
                yield from use_paths(part, head)
            part = ""


def unhashed(sources: list[str]) -> list[str]:
    """What the sources of the places (places.rs, region.rs) use that neither their cache key covers nor is known to
    decide no place: each line starts with its name. The sources are modules at the top of the crate, so `super::` is
    `crate::` there; their tests, at the end, and their comments are left out."""
    used: dict[str, set[str]] = {}  # by module of the crate, what is taken from it
    model: set[str] = set()
    for source in sources:
        text = re.sub(r"(?m)//.*$", "", re.split(r"#\[cfg\(test\)\]\s*mod ", source)[0])
        uses = r"(?m)^[ \t]*(?:pub(?:\([^)]*\))?\s+)?use\s+([^;]+);"
        rest = re.sub(uses, "", text)
        paths = [path for tree in re.findall(uses, text) for path in use_paths(tree)]
        paths += [tuple(path.split("::")) for path in re.findall(r"\b(?:crate|super|cityloom_streetsmodel)::\w+(?:::\w+)*", rest)]
        # `importer::{self}` imports the module by its name, so `self` goes before the names are looked for.
        paths = [path[:1] + tuple(name for name in path[1:] if name != "self") for path in paths]
        # A module imported by its name is used through it: `use crate::commands;`, then `commands::now()`.
        for module in [path[1] for path in paths if len(path) == 2 and path[0] in ("crate", "super")]:
            paths += [("crate", module, item) for item in re.findall(rf"(?<![\w:]){module}::(\w+|\*)", rest)]
        for path in paths:
            root, names = path[0], path[1:]
            if root == "cityloom_streetsmodel":
                model.update(names[:1])
            elif root in ("crate", "super") and names:
                used.setdefault(names[0], set()).update(names[1:2])
        # A module of its own would be a file that the key does not name.
        for child in re.findall(r"(?m)^[ \t]*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;", text):
            used.setdefault(child, set())
    hashed = {"places", "tiles", "importer", "replication", "osm"}
    decides_no_place = {
        "archive",  # checks the region's id
        "city",  # reads cities/*.toml, which the key hashes
        "commands",  # the repository's root and absolute paths: where files are, nothing that is written in them
        "metro_index",  # the shape of a grid; cities/*.toml gives its numbers
        "prepare",  # downloads the extract
        "progress",  # the display
    }
    new = [name for name in used if name not in hashed | decides_no_place]
    # Of the importer only its mod.rs is hashed: what is taken from it is defined there, not in another of its files.
    importer = (ROOT / "crates" / "streets" / "cityloom_streetmodel_builder" / "src" / "importer" / "mod.rs").read_text(encoding="utf-8")
    definition = r"(?m)^(?:pub(?:\([^)]*\))?\s+)?(?:const|static|fn|struct|enum|type|trait)\s+{}\b"
    new += [f"importer::{item}" for item in used.get("importer", ()) if not re.search(definition.format(re.escape(item)), importer)]
    new += [f"commands::{item}" for item in used.get("commands", set()) - {"repo_root", "absolute"}]
    # Road is hashed (road.rs); Frame is four numbers.
    new += [f"cityloom_streetsmodel::{item}" for item in model - {"Frame", "Road"}]
    return [f"{name} is new: put its file in the places' cache key (postsubmit.yml), or list it in unhashed() with why it decides no place"
            for name in sorted(new)]


class Pipelines(unittest.TestCase):
    """CI is two workflows: presubmit.yml checks a pull request, postsubmit.yml checks main and deploys it."""

    WORKFLOWS = ROOT / ".github" / "workflows"

    def text(self, name: str) -> str:
        return (self.WORKFLOWS / name).read_text(encoding="utf-8")

    def jobs(self, name: str) -> dict[str, str]:
        """The top-level jobs of a workflow, each with its own text."""
        found: dict[str, list[str]] = {}
        inside, job = False, None
        for line in self.text(name).splitlines():
            if not inside:
                inside = line.startswith("jobs:")
            elif m := re.fullmatch(r"  ([\w-]+):\s*", line):
                job = m.group(1)
                found[job] = []
            elif job is not None:
                found[job].append(line)
        return {k: "\n".join(v) for k, v in found.items()}

    def test_ci_turns_the_images_sccache_off(self):
        # The Rust image wraps rustc in sccache for local builds; CI keeps its own cache (rust-cache).
        for name in ("presubmit.yml", "postsubmit.yml"):
            top = self.text(name).split("\njobs:", 1)[0]
            self.assertIn('\n  RUSTC_WRAPPER: ""\n', top, name)

    def test_every_documented_rust_build_mounts_the_compile_cache(self):
        # The `docker run` commands of the "In containers" section of Getting started, in both languages.
        for page in (
            ROOT / "website" / "docs" / "getting-started.md",
            ROOT / "website" / "i18n" / "fr-CA" / "docusaurus-plugin-content-docs" / "current" / "getting-started.md",
        ):
            runs = [
                line
                for line in page.read_text(encoding="utf-8").splitlines()
                if line.startswith("docker run") and re.search(r" cityloom-(rust|e2e) ", line)
            ]
            self.assertTrue(runs, page)
            for line in runs:
                self.assertIn("-v cityloom-sccache:/sccache", line, page)

    def test_ci_yml_is_gone(self):
        self.assertFalse((self.WORKFLOWS / "ci.yml").exists())

    def test_presubmit_runs_on_pull_requests_only(self):
        self.assertEqual(set(paths_ignore(self.WORKFLOWS / "presubmit.yml")), {"pull_request"})

    def test_presubmit_starts_for_every_pull_request(self):
        # main requires its `CI` check: a filter would leave a pull request it skips waiting for that check for ever.
        on = self.text("presubmit.yml").split("\non:\n", 1)[1].split("\n\n", 1)[0]
        self.assertEqual(on.split(), ["pull_request:"])
        self.assertIn("\n    if: always()\n", "\n" + self.jobs("presubmit.yml")["ci"] + "\n")
        self.assertIn("\n    name: CI\n", "\n" + self.jobs("presubmit.yml")["ci"] + "\n")

    def test_documentation_alone_runs_only_the_format_job(self):
        # Every other job of presubmit.yml asks `changes` whether to run, and documentation answers no to each.
        s = pick("website/docs/intro.md", "README.md")
        for name, job in self.jobs("presubmit.yml").items():
            asked = re.search(r"^    if: needs\.changes\.outputs\.(\w+) == 'true'$", job, re.M)
            if name in ("changes", "images", "format", "ci"):
                self.assertIsNone(asked, name)
            else:
                self.assertIsNotNone(asked, name)
                self.assertFalse(getattr(s, asked.group(1)), name)

    def test_postsubmit_runs_on_main_and_by_hand_only(self):
        self.assertEqual(set(paths_ignore(self.WORKFLOWS / "postsubmit.yml")), {"push", "workflow_dispatch"})

    def test_only_postsubmit_deploys(self):
        self.assertNotIn("deploy", self.jobs("presubmit.yml"))
        self.assertIn("deploy", self.jobs("postsubmit.yml"))
        self.assertNotIn("RAILWAY_TOKEN", self.text("presubmit.yml"))

    def test_the_deploy_waits_for_every_check(self):
        jobs = self.jobs("postsubmit.yml")
        self.assertRegex(jobs["deploy-build"], r"needs: \[changes, ci\]")
        self.assertRegex(jobs["deploy"], r"needs: deploy-build\n")
        # A job-level condition such as always() would run the upload past a failed or skipped build.
        self.assertNotRegex(jobs["deploy"], r"(?m)^    if:")
        # The job that fills presubmit's cache checks nothing, so the deploy does not wait for it.
        checks = set(jobs) - {"ci", "deploy-build", "deploy", "presubmit-cache"}
        needed = re.search(r"needs: \[([^\]]*)\]", jobs["ci"])
        self.assertIsNotNone(needed)
        self.assertEqual(checks, {n.strip() for n in needed.group(1).split(",")})

    def test_main_decides_whether_to_deploy(self):
        jobs = self.jobs("postsubmit.yml")
        self.assertIn("scripts/ci/last_deploy.py", jobs["changes"])
        self.assertIn("ci_changes.py --event push", jobs["changes"])
        self.assertIn("actions: read", jobs["changes"])
        self.assertIn("needs.changes.outputs.deploy == 'true'", jobs["deploy-build"])
        self.assertIn("github.ref == 'refs/heads/main'", jobs["deploy-build"])

    def steps(self, job: str) -> list[str]:
        """The steps of a job, each with its own text."""
        return re.split(r"(?m)^      - ", job.split("\n    steps:\n", 1)[1])[1:]

    def test_only_the_upload_step_sees_the_railway_token(self) -> None:
        # What is compiled can read its build's environment (env!, include_str!) and ship it in the public wasm.
        jobs = self.jobs("postsubmit.yml")
        secret = "${{ secrets.RAILWAY_TOKEN }}"
        in_production = []
        for workflow in self.WORKFLOWS.glob("*.y*ml"):  # GitHub runs .yaml files too
            with self.subTest(workflow.name):
                text = self.text(workflow.name)
                expected = 1 if workflow.name == "postsubmit.yml" else 0
                self.assertEqual(len(self.TOKEN_REFERENCE.findall(text)), expected)
                self.assertNotRegex(text, r"(?i)secrets: inherit|tojson\(\s*secrets\s*\)")
            in_production += [(workflow.name, n) for n, job in self.jobs(workflow.name).items() if self.in_production(job)]
        holding = [s for s in self.steps(jobs["deploy"]) if secret in s]
        self.assertEqual(len(holding), 1)
        self.assertIn(f"        env:\n          RAILWAY_TOKEN: {secret}", holding[0])
        self.assertIn('run: scripts/deploy-upload.sh "$RUNNER_TEMP/deploy-stage"', holding[0])
        self.assertEqual(holding[0], self.steps(jobs["deploy"])[-1])
        # The secret belongs to the environment, so a job outside it cannot read it.
        self.assertEqual(in_production, [("postsubmit.yml", "deploy")])

    # Any way an expression names the secret, or picks one by a computed name.
    TOKEN_REFERENCE = re.compile(r"\bsecrets\s*(?:\.\s*RAILWAY_TOKEN\b|\[)", re.IGNORECASE)

    def in_production(self, job: str) -> bool:
        """Whether a job's `environment`, on one line or as a mapping, is production (GitHub ignores the case)."""
        found = re.search(r"(?m)^    environment:(.*(?:\n      .*)*)", job)
        return bool(found and re.search(r"(?i)\bproduction\b", found.group(1)))

    def test_the_token_guard_reads_every_spelling(self) -> None:
        for reference in ("secrets.RAILWAY_TOKEN", "secrets . railway_token", "secrets['RAILWAY_TOKEN']"):
            with self.subTest(reference):
                self.assertTrue(self.TOKEN_REFERENCE.search(f"${{{{{reference}}}}}"))
        self.assertFalse(self.TOKEN_REFERENCE.search("${{ secrets.GITHUB_TOKEN }}"))
        for job in (
            "    environment: production\n",
            "    environment: 'Production'\n",
            "    environment:\n      name: production\n      url: https://x\n",
            "    environment: { name: production }\n",
        ):
            with self.subTest(job):
                self.assertTrue(self.in_production(job))
        self.assertFalse(self.in_production("    environment:\n      name: github-pages\n    # production\n"))

    def actions(self, job: str) -> list[str]:
        """What a job's `uses:` lines name, without the pinned commit; a local action has none."""
        return re.findall(r"(?m)^\s*(?:- )?uses:\s*([^\s@#]+)", job)

    def test_a_local_action_is_not_missed(self) -> None:
        self.assertEqual(self.actions("      - uses: ./.github/actions/browser-tests\n"), ["./.github/actions/browser-tests"])

    def test_the_upload_job_runs_nothing_the_build_could_have_changed(self) -> None:
        # A step can reach the later ones of its job (GITHUB_ENV, GITHUB_PATH, the workspace, the installed tools, a
        # process left running), so the token's job builds nothing, restores no cache and runs none of what was built.
        jobs = self.jobs("postsubmit.yml")
        upload = jobs["deploy"]
        used = self.actions(upload)
        self.assertEqual(used, ["actions/checkout", "actions/download-artifact", "actions/setup-node"])
        self.assertIn("package-manager-cache: false", upload)
        self.assertNotIn("cache:", upload.replace("package-manager-cache: false", ""))
        self.assertEqual(
            re.findall(r"run: (.*)", upload),
            [
                'scripts/deploy-tiles.sh "$RUNNER_TEMP/deploy-stage"',
                "npm install --global @railway/cli@${{ env.RAILWAY_CLI_VERSION }}",
                'scripts/deploy-upload.sh "$RUNNER_TEMP/deploy-stage"',
            ],
        )
        build = jobs["deploy-build"]
        self.assertIn('run: scripts/deploy-build.sh "$RUNNER_TEMP/deploy-stage"', build)
        code = "\n".join(line for line in build.splitlines() if not line.lstrip().startswith("#"))
        for given_to_the_upload_only in ("RAILWAY_", "@railway/cli", "deploy-upload", "just deploy"):
            self.assertNotIn(given_to_the_upload_only, code)
        for text in (build, upload):
            self.assertIn("name: deploy-stage", text)
            self.assertIn("path: ${{ runner.temp }}/deploy-stage", text)
        # web/.gitignore is part of what is uploaded, and an artifact leaves hidden files out unless asked.
        self.assertIn("include-hidden-files: true", build)

    def test_the_upload_job_keeps_the_name_the_last_deploy_is_found_by(self) -> None:
        self.assertIn(f"name: {last_deploy.DEPLOY_JOB}\n", self.jobs("postsubmit.yml")["deploy"])
        self.assertIn("group: deploy-production", self.jobs("postsubmit.yml")["deploy"])

    def test_no_check_waits_for_the_decision(self):
        # Every check runs in full on main; only the deploy reads what the Changes job decided.
        for name, text in self.jobs("postsubmit.yml").items():
            needs = re.search(r"needs: (.*)", text)
            if name not in ("ci", "deploy-build") and needs:
                with self.subTest(name):
                    self.assertNotIn("changes", needs.group(1))

    def test_presubmit_has_the_one_check_to_require(self):
        jobs = self.jobs("presubmit.yml")
        self.assertIn("name: CI", jobs["ci"])
        needed = re.search(r"needs: \[([^\]]*)\]", jobs["ci"])
        self.assertIsNotNone(needed)
        self.assertEqual(set(jobs) - {"ci"}, {n.strip() for n in needed.group(1).split(",")})

    def test_only_presubmit_checks_the_version(self):
        self.assertIn("version", self.jobs("presubmit.yml"))
        self.assertNotIn("version", self.jobs("postsubmit.yml"))

    def test_a_pull_request_runs_the_ui_smoke_tests_only(self):
        # Presubmit is kept under 5 minutes, and the whole tier takes 50 minutes of test time: main runs that.
        ui = self.jobs("presubmit.yml")["ui"]
        self.assertIn("if: needs.changes.outputs.ui == 'true'", ui)
        self.assertIn("run: npx playwright test --project=ui --grep @smoke --shard=${{ matrix.shard }}/2\n", ui)
        self.assertIn("shard: [1, 2]", ui)
        # A skipped matrix job shows its name unexpanded, so the name holds no matrix value (GitHub adds the shard).
        self.assertIn("    name: UI tests\n", ui)
        self.assertIn("fail-fast: false", ui)
        self.assertIn("playwright-report-ui-${{ matrix.shard }}", ui)
        self.assertNotIn("@smoke", self.text("postsubmit.yml"))

    def test_a_pull_request_runs_the_integration_smoke_tests_only(self):
        integration = self.jobs("presubmit.yml")["integration"]
        self.assertIn("if: needs.changes.outputs.integration == 'true'", integration)
        self.assertIn("run: npx playwright test --project=integration --grep @smoke\n", integration)
        self.assertIn("run: npx playwright test --project=integration\n", self.jobs("postsubmit.yml")["integration"])

    def test_the_smoke_tests_are_few_and_none_is_in_the_e2e_tier(self):
        # The UI tier's two runners and the integration tier's one have about 20 seconds for them. To add one, take one
        # away, or time the job again.
        text = {s: (ROOT / "tests/e2e/tests" / f"{s}.spec.ts").read_text(encoding="utf-8") for s in SPECS}
        tagged = {s: t.count("@smoke") for s, t in text.items()}
        # Each on one test: a group's tag, or the word in a title, would select tests that this does not count.
        alone = {s: len(re.findall(r'\{ tag: "@smoke" \},\s*async \(', t)) for s, t in text.items()}
        self.assertEqual(tagged, alone)
        for tier, most in (("ui", 20), ("integration", 3), ("e2e", 0)):
            count = sum(tagged[s] for s in TIERS[tier])
            self.assertLessEqual(count, most, tier)
            self.assertEqual(count > 0, most > 0, tier)

    def test_the_wasm_check_runs_beside_the_host_tests(self):
        # `just test` (the local recipe) is both; in CI they are two jobs, so neither waits for the other.
        jobs = self.jobs("presubmit.yml")
        self.assertIn("just test-host", jobs["test"])
        self.assertNotIn("just test-wasm", jobs["test"])
        self.assertIn("just test-wasm", jobs["wasm"])
        self.assertNotIn("just test-host", jobs["wasm"])

    def test_the_test_builds_carry_no_debug_info(self):
        # Debug info is most of the time the linker spends on the test binaries, and a CI log never shows it.
        self.assertIn('CARGO_PROFILE_TEST_DEBUG: "0"', self.text("presubmit.yml"))

    def test_the_rust_jobs_run_what_the_change_selects(self):
        jobs = self.jobs("presubmit.yml")
        self.assertIn("rust == 'true'", jobs["test"])
        self.assertIn("just test-host $CRATES", jobs["test"])
        self.assertIn("part: ${{ fromJSON(needs.changes.outputs.rust_parts) }}", jobs["test"])
        self.assertIn("wasm == 'true'", jobs["wasm"])
        self.assertIn("just test-wasm $CRATES", jobs["wasm"])
        self.assertIn("server_release == 'true'", jobs["server-release"])
        # The script tests are no CI job: the factory's gates run them before a PR, and a person runs them.
        self.assertNotIn("run: just test-scripts", self.text("presubmit.yml"))
        self.assertNotIn("scripts", jobs)
        self.assertNotIn("scripts", jobs["ci"])
        outputs = self.text("presubmit.yml").split("steps:")[0]
        for name in ("rust", "rust_parts", "wasm", "wasm_args", "server_release"):
            self.assertIn(f"{name}: ${{{{ steps.select.outputs.{name} }}}}", outputs)

    def test_main_runs_every_crate(self):
        post = self.text("postsubmit.yml")
        self.assertNotIn("rust_parts", post)
        found = re.findall(r"- \{ name: (\w+), args: ([^}]*) \}", self.jobs("postsubmit.yml")["test"])
        self.assertEqual([{"name": n, "args": a.strip()} for n, a in found], ci_changes.Selection(all=True).rust_parts)

    def test_a_pull_request_finds_the_cache_main_saved_for_its_unit_tests(self):
        # The cache's key holds the job's id, `key` and RUSTFLAGS: were one of them another on main, every pull request
        # would compile every dependency.
        pre, post = (self.jobs(w)["test"] for w in ("presubmit.yml", "postsubmit.yml"))
        for line in ("key: ${{ matrix.part.name }}", "RUSTFLAGS: -D warnings --cfg erase_components", "CRATES: ${{ matrix.part.args }}", "fail-fast: false"):
            with self.subTest(line):
                self.assertIn(line, pre)
                self.assertIn(line, post)

    def test_a_pull_request_builds_the_site_without_what_only_the_release_needs(self):
        # Link-time optimisation and the smallest compressed copies are about a third of the build, which the browser tests wait for.
        pre, post = (self.jobs(w)["build"] for w in ("presubmit.yml", "postsubmit.yml"))
        self.assertIn('CARGO_PROFILE_RELEASE_LTO: "off"', pre)
        self.assertIn("- run: ./scripts/build.sh\n", pre)
        self.assertNotIn("run: just build\n", pre)
        # Compressed all the same: the server compresses a file that has no copy at each request, which takes the tests'
        # server seconds for the module, and the pages are then not ready when a test starts.
        self.assertIn("- run: node scripts/precompress.mjs --quick web/pkg web/vendor\n", pre)
        # Main tests the build that is deployed.
        self.assertNotIn("CARGO_PROFILE_RELEASE", post)
        self.assertIn("- run: just build\n", post)
        for quick in ("justfile", "scripts/deploy-build.sh"):
            self.assertNotIn("--quick", (ROOT / quick).read_text(encoding="utf-8"), quick)
        for other in ("deploy-build", "server-release"):
            self.assertNotIn("CARGO_PROFILE_RELEASE", self.jobs("postsubmit.yml")[other])

    def test_main_saves_the_cache_of_the_pull_requests_browser_build(self):
        # The key holds `shared-key` and each CARGO and RUST variable: were one another here, every pull request would
        # compile every dependency.
        pre, fill = self.jobs("presubmit.yml")["build"], self.jobs("postsubmit.yml")["presubmit-cache"]
        for line in ("shared-key: presubmit-browser-build\n", 'CARGO_PROFILE_RELEASE_LTO: "off"\n'):
            with self.subTest(line):
                self.assertIn(line, pre)
                self.assertIn(line, fill)
        commands = [re.findall(r"run: (.+)", job) for job in (pre, fill)]
        self.assertEqual(*commands)
        # With the cache there already, it is neither fetched nor built again.
        self.assertIn("lookup-only: true\n", fill)
        self.assertNotIn("lookup-only", pre)
        after = fill.split("rust-cache@", 1)[1]
        self.assertEqual(after.count("run: "), after.count("if: steps.cache.outputs.cache-hit != 'true'\n"))

    def test_a_pull_request_saves_no_rust_cache(self):
        # Saving takes a job up to two minutes, which the browser tests wait for, and a pull request's caches push main's
        # out of the repository's 10 GB. Each cache presubmit restores is one main saves.
        step = re.compile(r"- uses: Swatinem/rust-cache@.*\n((?:        .*\n)*)")
        pre, post = self.jobs("presubmit.yml"), self.jobs("postsubmit.yml")
        cached = {job: step.findall(text) for job, text in pre.items() if "Swatinem/rust-cache" in text}
        self.assertEqual(set(cached), {"test", "wasm", "server-release", "build"})
        for job, steps in cached.items():
            with self.subTest(job):
                self.assertEqual(len(steps), 1)
                self.assertIn("          save-if: false\n", steps[0])
                saver = post["presubmit-cache" if job == "build" else job]
                self.assertIn("Swatinem/rust-cache", saver)
        self.assertNotIn("save-if", self.text("postsubmit.yml"))
        (sonar,) = step.findall(self.jobs("sonar.yml")["sonar"])
        self.assertIn("          save-if: ${{ github.event_name != 'pull_request' }}\n", sonar)

    def test_only_the_part_with_the_server_starts_a_postgres(self):
        # The editor's tests use no database, and starting one takes about 13 seconds. An empty image starts no service.
        for workflow in ("presubmit.yml", "postsubmit.yml"):
            with self.subTest(workflow):
                self.assertIn(
                    "image: ${{ matrix.part.name == 'others' && 'postgres:18' || '' }}\n", self.jobs(workflow)["test"]
                )

    def test_the_e2e_tier_runs_only_after_the_merge(self):
        # The E2E tier (an archive packed and served, the real server's headers) is the slowest to set up and proves what
        # only main needs to: postsubmit runs it before the deploy, presubmit never does.
        self.assertNotIn("e2e", self.jobs("presubmit.yml"))
        self.assertNotIn("scripts/e2e-archive.sh", self.text("presubmit.yml"))
        self.assertIn("e2e", self.jobs("postsubmit.yml"))

    def test_main_splits_the_ui_tier_over_runners(self):
        # Main runs every spec, so the UI tier (the longest job) is split: Playwright gives each shard a share of the tests.
        ui = self.jobs("postsubmit.yml")["ui"]
        self.assertIn("npx playwright test --project=ui --shard=${{ matrix.shard }}/6", ui)
        self.assertIn("shard: [1, 2, 3, 4, 5, 6]", ui)
        self.assertIn("fail-fast: false", ui)
        self.assertIn("playwright-report-ui-${{ matrix.shard }}", ui)

    def test_main_runs_the_host_tests_and_the_wasm_check_side_by_side(self):
        # What `just test` runs, as two jobs, so neither waits for the other.
        jobs = self.jobs("postsubmit.yml")
        self.assertIn("just test-host", jobs["test"])
        self.assertNotIn("just test-wasm", jobs["test"])
        self.assertNotIn("just test-scripts", jobs["test"])
        self.assertIn("just test-wasm", jobs["wasm"])
        self.assertNotIn("just test-host", jobs["wasm"])
        self.assertNotIn("scripts", jobs)

    def test_main_builds_its_tests_without_debug_info(self):
        self.assertIn('CARGO_PROFILE_TEST_DEBUG: "0"', self.text("postsubmit.yml"))
        self.assertIn('CARGO_PROFILE_DEV_DEBUG: "0"', self.text("postsubmit.yml"))

    def test_only_a_pull_request_is_cancelled_by_a_newer_push(self):
        self.assertIn("cancel-in-progress: true", self.text("presubmit.yml"))
        self.assertIn("cancel-in-progress: false", self.text("postsubmit.yml"))

    def test_the_images_workflow_calls_the_shared_build_repository_at_a_commit(self):
        # The toolchain images are built by landovskis/build, pinned by a full commit SHA; the callers read the tag and
        # the registry from this workflow's outputs, which it passes on.
        images = self.text("images.yml")
        self.assertIn("workflow_call:", images)
        self.assertRegex(images, r"outputs:\s*\n\s+tag:")
        self.assertRegex(images, r"uses: landovskis/build/\.github/workflows/images\.yml@[0-9a-f]{40} # v\d+\.\d+\.\d+")
        self.assertIn("versions-script: scripts/ci/image_versions.py\n", images)
        # The versions are read in the called job: every run would wait for the start of one more here.
        self.assertEqual(list(self.jobs("images.yml")), ["images"])
        self.assertIn("prefix: cityloom-", images)

    # The jobs that build or test run in the toolchain images, and which image each takes: Format and the browser build
    # need Rust and Node together, which only the e2e image has.
    IMAGE_JOBS = {
        "presubmit.yml": {
            "format": "e2e",
            "test": "rust",
            "wasm": "rust",
            "server-release": "rust",
            "build": "e2e",
            "ui": "e2e",
            "integration": "e2e",
        },
        "postsubmit.yml": {
            "format": "e2e",
            "test": "rust",
            "wasm": "rust",
            "server-release": "rust",
            "build": "e2e",
            "ui": "e2e",
            "integration": "e2e",
            "e2e": "e2e",
            "presubmit-cache": "e2e",
        },
        "docs.yml": {"build": "docs"},
    }
    RUNNER_JOBS = {
        "presubmit.yml": ("changes", "version", "ci"),
        "postsubmit.yml": ("changes", "ci", "deploy-build", "deploy"),
        "docs.yml": ("deploy",),
    }

    def test_the_toolchain_jobs_run_in_the_images(self):
        for workflow, jobs in self.IMAGE_JOBS.items():
            found = self.jobs(workflow)
            for job, image in jobs.items():
                with self.subTest(workflow=workflow, job=job):
                    text = found[job]
                    self.assertIn("container:", text)
                    self.assertIn(f"cityloom-{image}:${{{{ needs.images.outputs.tag }}}}", text)
                    needs = re.search(r"needs: (\[[^\]]*\]|\S+)", text)
                    self.assertIsNotNone(needs)
                    self.assertIn("images", needs.group(1))

    def test_the_image_jobs_set_up_no_toolchain(self):
        # The image has the toolchain; a setup step left in a job would put a second one beside it.
        setups = (
            "dtolnay/rust-toolchain",
            "actions/setup-node",
            "extractions/setup-just",
            "cargo install wasm-bindgen-cli",
            "playwright install",
        )
        action = (ROOT / ".github" / "actions" / "browser-tests" / "action.yml").read_text(encoding="utf-8")
        for setup in setups:
            self.assertNotIn(setup, action, "browser-tests action")
        for workflow, jobs in self.IMAGE_JOBS.items():
            found = self.jobs(workflow)
            for job in jobs:
                for setup in setups:
                    with self.subTest(workflow=workflow, job=job, setup=setup):
                        self.assertNotIn(setup, found[job])

    def test_the_runner_jobs_stay_on_the_runner(self):
        # What needs no toolchain (the selector, the version check, the summaries) and the deploys,
        # which need tools the images do not have, run on the runner itself.
        for workflow, jobs in self.RUNNER_JOBS.items():
            found = self.jobs(workflow)
            for job in jobs:
                with self.subTest(workflow=workflow, job=job):
                    self.assertNotIn("container:", found[job])

    def test_every_workflow_that_runs_in_the_images_calls_the_images_workflow(self):
        for workflow in self.IMAGE_JOBS:
            with self.subTest(workflow):
                images = self.jobs(workflow)["images"]
                self.assertIn("uses: ./.github/workflows/images.yml", images)
                self.assertIn("packages: write", images)

    def test_only_the_images_job_writes_packages(self):
        # The callers read the images (`packages: read`); only their images job may push, and postsubmit.yml's deploy job,
        # which compiles nothing and publishes the cities' tiles (scripts/deploy-tiles.sh).
        for workflow in self.IMAGE_JOBS:
            with self.subTest(workflow):
                text = self.text(workflow)
                self.assertNotIn("packages: write", text.split("\njobs:")[0])
                for job, body in self.jobs(workflow).items():
                    if job != "images" and (workflow, job) != ("postsubmit.yml", "deploy"):
                        self.assertNotIn("packages: write", body, job)

    def test_a_container_job_reaches_postgres_by_its_name(self):
        # Inside a container the service is reached by its name, not on the runner's localhost.
        for workflow, jobs in {"presubmit.yml": ("test", "integration"), "postsubmit.yml": ("test", "integration")}.items():
            found = self.jobs(workflow)
            for job in jobs:
                with self.subTest(workflow=workflow, job=job):
                    self.assertIn("@postgres:5432/", found[job])
                    self.assertNotIn("@localhost:", found[job])

    def test_the_positive_control_asks_where_the_target_is(self):
        # The Rust image builds into its own CARGO_TARGET_DIR, so the release server is found through target-dir.sh.
        for workflow in ("presubmit.yml", "postsubmit.yml"):
            with self.subTest(workflow):
                job = self.jobs(workflow)["server-release"]
                self.assertIn("scripts/target-dir.sh", job)
                self.assertNotIn("target/release/cityloom_server", job)

    def test_the_rust_cache_keeps_the_build_the_image_makes(self):
        # Swatinem/rust-cache caches <workspace>/target and does not read CARGO_TARGET_DIR, which the Rust image points at
        # /target: each job that caches points the build back into the workspace first, or every run builds cold.
        for workflow, jobs in self.IMAGE_JOBS.items():
            found = self.jobs(workflow)
            for job in jobs:
                text = found[job]
                if "Swatinem/rust-cache" not in text:
                    continue
                with self.subTest(workflow=workflow, job=job):
                    redirect = text.find('echo "CARGO_TARGET_DIR=$GITHUB_WORKSPACE/target" >> "$GITHUB_ENV"')
                    self.assertGreater(redirect, -1)
                    self.assertLess(redirect, text.find("Swatinem/rust-cache"))

    def test_the_deploy_builds_with_the_rust_ci_tests(self):
        # CI runs on the Rust image's pinned release; the deploy and Sonar build on the runner, with the same one, read
        # from rust-toolchain.toml through image_versions.py, so what CI tested is what ships.
        for workflow, job in (("postsubmit.yml", "deploy-build"), ("sonar.yml", "sonar")):
            with self.subTest(workflow):
                text = self.jobs(workflow)[job]
                self.assertNotIn("toolchain: stable", text)
                self.assertIn("scripts/ci/image_versions.py", text)
                self.assertIn("toolchain: ${{ steps.versions.outputs.rust }}", text)

    def test_sonar_skips_the_runs_that_get_no_token(self):
        # GitHub gives the repository's secrets neither to a fork's pull request nor to a run Dependabot started.
        condition = re.search(r"^    if: (.*(?:\n      .*)*)", self.jobs("sonar.yml")["sonar"], re.M)
        self.assertIsNotNone(condition)
        self.assertIn("github.event.pull_request.head.repo.full_name == github.repository", condition.group(1))
        self.assertIn("github.actor != 'dependabot[bot]'", condition.group(1))

    def test_the_deploy_publishes_the_tiles_and_the_build_cannot(self):
        # What compiles could reach a token that writes packages, so the job that builds nothing publishes them.
        jobs = self.jobs("postsubmit.yml")
        self.assertIn("packages: write", jobs["deploy"])
        self.assertIn("contents: read", jobs["deploy"])
        self.assertNotIn("packages: write", jobs["deploy-build"])
        self.assertNotIn("deploy-tiles", jobs["deploy-build"])
        given = [s for s in self.steps(jobs["deploy"]) if "github.token" in s]
        self.assertEqual(len(given), 1)
        self.assertIn('run: scripts/deploy-tiles.sh "$RUNNER_TEMP/deploy-stage"', given[0])
        self.assertNotIn("RAILWAY", given[0])

    def test_each_citys_tiles_are_named_by_all_that_reads_and_imports_the_roads(self):
        names = re.findall(r"NAME: tiles-([\w-]+)-\$\{\{ hashFiles\(([^)]*)\)", self.text("postsubmit.yml"))
        self.assertTrue(names)
        for city, key in names:
            for needed in ("osm.rs", "osm/*.rs", "importer/**"):
                with self.subTest(city=city, needed=needed):
                    self.assertIn(f"crates/streets/cityloom_streetmodel_builder/src/{needed}", re.findall(r"'([^']*)'", key))

    def places_key(self) -> list[str]:
        key = re.search(r"NAME: places-metro-areas-\$\{\{ hashFiles\(([^)]*)\)", self.text("postsubmit.yml"))
        self.assertIsNotNone(key, "the places are kept under no name of their own")
        return re.findall(r"'([^']*)'", key.group(1))

    def test_the_places_name_hashes_what_decides_the_places(self):
        patterns = self.places_key()
        for pattern in patterns:
            with self.subTest(pattern):
                self.assertTrue(list(ROOT.glob(pattern)), "matches no file")
                self.assertTrue(ci_changes.served(pattern.replace("*", "x")))
        for needed in ("crates/streets/cityloom_streetmodel_builder/src/places.rs", "crates/streets/cityloom_streetmodel_builder/src/region.rs",
                       "crates/streets/cityloom_streetmodel_builder/src/tiles.rs", "crates/streets/cityloom_streetmodel_builder/src/replication.rs",
                       "crates/streets/cityloom_streetmodel_builder/src/osm.rs", "crates/streets/cityloom_streetmodel_builder/src/osm/*.rs",
                       "regions/metro-areas.toml", "cities/*.toml"):
            self.assertIn(needed, patterns)
        # The road test places.rs shares with the importer: the file that defines each half of it.
        for definition in (r"const OFF_ROAD_HIGHWAYS\b", r"fn is_name\("):
            with self.subTest(definition):
                found = [p.relative_to(ROOT).as_posix() for p in ROOT.glob("crates/**/src/**/*.rs")
                         if re.search(definition, p.read_text(encoding="utf-8"))]
                self.assertEqual(len(found), 1, found)
                self.assertIn(found[0], patterns)

    def test_what_the_places_are_made_with_is_hashed_or_known_to_decide_none(self):
        src = ROOT / "crates" / "streets" / "cityloom_streetmodel_builder" / "src"
        self.assertEqual(unhashed([(src / name).read_text(encoding="utf-8") for name in ("places.rs", "region.rs")]), [])

    # What places.rs and region.rs use today, in one made-up source that each case below adds to.
    KNOWN = ("use cityloom_streetsmodel::{Frame, Road};\n"
             "use crate::importer::OFF_ROAD_HIGHWAYS;\n"
             "use crate::{archive::is_area, city, commands, metro_index::Grid, places, prepare, progress, replication, tiles};\n"
             "fn f() { commands::repo_root(); commands::absolute(p); }\n")

    def test_the_made_up_source_of_what_is_used_today_passes(self):
        self.assertEqual(unhashed([self.KNOWN]), [])

    def test_every_way_of_using_something_new_is_caught(self):
        for form, named in (
            ("use crate::download;", "download"),
            ("use crate::{city, download};", "download"),
            ("use crate::{\n    city,\n    download::{self, download},\n};", "download"),
            ("pub(crate) use crate::{tiles::{self}, download as fetch};", "download"),
            ("use super::download;", "download"),
            ("use super::{city, download::download};", "download"),
            ("fn g() { super::download::download(); }", "download"),
            ("fn g() { crate::download::download(); }", "download"),
            ("mod helpers;", "helpers"),
            ("use crate::importer::blocks::join;", "importer::blocks"),
            ("use crate::importer::{OFF_ROAD_HIGHWAYS, merge};", "importer::merge"),
            ("use crate::importer;\nfn g() { importer::blocks::run(); }", "importer::blocks"),
            ("fn g() { crate::importer::reversed(); }", "importer::reversed"),
            ("use crate::importer::*;", "importer::*"),
            ("use crate::importer as roads;", "importer::as"),
            ("use crate::importer::{self};\nfn g() { importer::blocks::run(); }", "importer::blocks"),
            ("use crate::importer::{self, OFF_ROAD_HIGHWAYS};\nfn g() { importer::blocks::run(); }", "importer::blocks"),
            ("use crate::{places, importer::{self}};\nfn g() { importer::blocks::run(); }", "importer::blocks"),
            ("fn g() { commands::source_time(e, o); }", "commands::source_time"),
            ("use crate::commands::now;", "commands::now"),
            ("use cityloom_streetsmodel::{Road,\n    Network};", "cityloom_streetsmodel::Network"),
            ("#[cfg(test)]\nfn helper() {}\nuse crate::download;", "download"),
        ):
            with self.subTest(form):
                found = unhashed([self.KNOWN + form + "\n"])
                self.assertEqual(len(found), 1, found)
                self.assertEqual(found[0].split(" ")[0], named)

    def test_the_tests_and_the_comments_of_a_source_are_not_its_uses(self):
        source = "//! `crate::download` is not used.\n#[cfg(test)]\nmod tests {\n    use super::*;\n    use crate::download;\n}\n"
        self.assertEqual(unhashed([self.KNOWN + source]), [])

    def test_the_places_are_kept_and_made_when_no_run_kept_them(self):
        steps = self.steps(self.jobs("postsubmit.yml")["deploy-build"])
        restored = [s for s in steps if s.startswith("id: places-metro-areas\n")]
        self.assertEqual(len(restored), 1)
        self.assertIn('run: scripts/ci/city_data.py "$NAME" data/metro-areas >> "$GITHUB_OUTPUT"', restored[0])
        kept = [s for s in steps if "name: ${{ steps.places-metro-areas.outputs.name }}" in s]
        self.assertEqual(len(kept), 1)
        self.assertIn("actions/upload-artifact@", kept[0])
        self.assertRegex(kept[0], r"path: data/metro-areas\n")
        made = [s for s in steps if "just places" in s]
        self.assertEqual(len(made), 1)
        self.assertIn("PLACES: ${{ steps.places-metro-areas.outputs.found != 'true' && 'metro-areas' || '' }}", made[0])

    def test_the_step_finds_the_extract_of_every_city(self):
        step = next(s for s in self.steps(self.jobs("postsubmit.yml")["deploy-build"]) if "just places" in s)
        extract_of = next(line.strip() for line in step.splitlines() if line.strip().startswith("extract_of()"))
        for config in sorted((ROOT / "cities").glob("*.toml")):
            with self.subTest(config.stem):
                done = subprocess.run(["sh", "-c", f'{extract_of}\nextract_of "$1"', "sh", config.stem], cwd=ROOT,
                                      capture_output=True, text=True, check=True)
                self.assertRegex(done.stdout.strip(), r"^[a-z-]+-latest\.osm\.pbf$")

    def run_preparation(self, cities: str, places: str, failures: int = 0) -> tuple[subprocess.CompletedProcess, list[str], list[str]]:
        """The step that prepares what no run kept, run with stand-ins for what installs, makes, packs and waits, and the
        real scripts/retry.sh. `just` fails its first `failures` times. Returns the run, the log and the pauses. Each
        log line is what was asked for, and whether the extract it reads was there (Québec's, for the places); the last
        ones are what it leaves in data/."""
        step = next(s for s in self.steps(self.jobs("postsubmit.yml")["deploy-build"]) if "just places" in s)
        script = "\n".join(line[10:] for line in step.split("run: |\n", 1)[1].splitlines())
        with tempfile.TemporaryDirectory() as tmp:
            run = Path(tmp) / "run.sh"
            shutil.copytree(ROOT / "cities", Path(tmp) / "cities")
            (Path(tmp) / "scripts").mkdir()
            shutil.copy(ROOT / "scripts" / "retry.sh", Path(tmp) / "scripts" / "retry.sh")
            tools = Path(tmp) / "bin"
            tools.mkdir()
            # The extract of a city, and Québec's for anything else.
            of = 'of() { case "$1" in toronto) n=ontario ;; vancouver) n=british-columbia ;; *) n=quebec ;; esac; echo "data/$n-latest.osm.pbf"; }\n'
            there = '$([ -f "$(of "$2")" ] && echo kept || echo none)'
            # Each recipe leaves what the real one does: a download unless it is there, and its work files. The places
            # leave the extracts that a city is made from.
            for name, body in (
                ("sudo", 'echo "$*" >> log'),
                ("just", of + f'echo "$* {there}" >> log\n'
                         'echo . >> tries\n[ "$(wc -l < tries)" -gt "$FAILURES" ] || exit 1\n'
                         'mkdir -p data\n'
                         'if [ "$1" = places ]; then\n'
                         '  mkdir -p data/places-work data/metro-areas\n'
                         '  : > "$(of montreal)"; : > "$(of toronto)"; : > "$(of vancouver)"\n'
                         'else\n  : > "$(of "$2")"\nfi'),
                ("sleep", 'echo "$1" >> pauses'),
            ):
                (tools / name).write_text(f"#!/bin/sh\n{body}\n", encoding="utf-8")
                (tools / name).chmod(0o755)
            run.write_text(f"{script}\nls data >> log 2>/dev/null || :\n", encoding="utf-8")
            env = {"PATH": f"{tools}:/usr/bin:/bin", "CITIES": cities, "PLACES": places, "FAILURES": str(failures)}
            # As the runner runs a step.
            done = subprocess.run(["bash", "-e", "run.sh"], cwd=tmp, env=env, capture_output=True, text=True, check=False)
            read = lambda name: (Path(tmp) / name).read_text(encoding="utf-8").splitlines() if (Path(tmp) / name).exists() else []
            return done, read("log"), read("pauses")

    def prepared(self, cities: str, places: str) -> list[str]:
        done, log, _ = self.run_preparation(cities, places)
        self.assertEqual(done.returncode, 0, done.stderr)
        return log

    def test_a_download_that_fails_is_tried_again(self):
        done, log, pauses = self.run_preparation("montreal", "", failures=2)
        self.assertEqual((done.returncode, pauses), (0, ["30", "60"]), done.stderr)
        self.assertEqual(sum(line.startswith("prepare montreal") for line in log), 3)

    def test_a_download_that_keeps_failing_fails_the_step(self):
        done, log, pauses = self.run_preparation("", "metro-areas", failures=9)
        self.assertNotEqual(done.returncode, 0)
        self.assertEqual(pauses, ["30", "60", "120"])
        self.assertEqual(sum(line.startswith("places metro-areas") for line in log), 4)

    def test_the_kept_city_data_can_be_found_and_is_kept_before_the_build(self):
        build = self.jobs("postsubmit.yml")["deploy-build"]
        # Without it every look-up fails quietly, and every deploy makes everything again.
        self.assertIn("      actions: read\n", build)
        steps = self.steps(build)
        restores = [at for at, s in enumerate(steps) if "city_data.py" in s]
        uploads = [at for at, s in enumerate(steps) if "actions/upload-artifact@" in s and "outputs.name" in s]
        self.assertEqual((len(restores), len(uploads)), (4, 4))
        for at in restores:
            self.assertIn("GH_TOKEN: ${{ github.token }}", steps[at])
        for at in uploads:
            for setting in ("if-no-files-found: error", "retention-days: 90", "overwrite: true", "include-hidden-files: true"):
                self.assertIn(setting, steps[at])
        deploy_build = next(at for at, s in enumerate(steps) if "scripts/deploy-build.sh" in s)
        self.assertLess(max(uploads), deploy_build)

    def test_the_places_are_made_before_the_cities_and_each_extract_is_downloaded_once(self):
        installed = ["apt-get update", "apt-get install --yes --no-install-recommends osmium-tool"]
        made = "places metro-areas --discard-extracts none"
        # The places leave the cities their extracts, and each city deletes only its own.
        self.assertEqual(self.prepared("montreal toronto vancouver", "metro-areas"),
                         [*installed, made, "prepare montreal kept", "prepare toronto kept", "prepare vancouver kept", "metro-areas"])
        # Nothing reads the extracts of the cities whose tiles are cached: they go, for the disk, with the work files.
        self.assertEqual(self.prepared("toronto", "metro-areas"), [*installed, made, "prepare toronto kept", "metro-areas"])
        self.assertEqual(self.prepared("", "metro-areas"), [*installed, made, "metro-areas"])
        self.assertEqual(self.prepared("montreal", ""), [*installed, "prepare montreal none"])
        self.assertEqual(self.prepared("  ", ""), [])

    def test_the_images_workflow_alone_writes_packages(self):
        # Pushing to GHCR needs `packages: write`; the workflow asks for it on its one job, never at the top.
        images = self.text("images.yml")
        top = images.split("\njobs:")[0]
        self.assertNotIn("packages: write", top)
        self.assertIn("packages: write", self.jobs("images.yml")["images"])


class Deploy(unittest.TestCase):
    """A push to main deploys only when it changed a file the deployed site is built from (DEPLOY_INPUTS), since the
    last deploy: postsubmit.yml's Changes job passes that commit as the base."""

    def test_tests_alone_do_not_deploy(self):
        self.assertFalse(
            ci_changes.deploys(
                [
                    "tests/e2e/tests/map.spec.ts",
                    "crates/cityloom_street/src/street/view/tests.rs",
                    "crates/streets/cityloom_streetmodel_builder/tests/tiles.rs",
                    "crates/cityloom_editor/src/ui_guard.rs",
                    "crates/cityloom_editor/src/guard_sources.rs",
                    "crates/cityloom_editor/src/manifest_guard.rs",
                ]
            )
        )

    def test_ci_configuration_alone_does_not_deploy(self):
        self.assertFalse(ci_changes.deploys([".claude/agents/deploy.md", "scripts/ci/spec-map.json", ".github/workflows/presubmit.yml"]))

    def test_one_input_among_tests_deploys(self):
        self.assertTrue(ci_changes.deploys(["tests/e2e/tests/map.spec.ts", "web/app.css"]))

    def test_the_bazel_files_do_not_deploy(self):
        # A crate's BUILD.bazel is inside crates/, a deploy input, and the deploy builds with Cargo alone.
        self.assertFalse(ci_changes.deploys(["crates/cityloom_editor/BUILD.bazel", "MODULE.bazel"]))

    def test_each_kind_of_input_deploys(self):
        for f in (
            "crates/cityloom_server/src/main.rs",
            "crates/cityloom_server/migrations/0007_x.sql",
            "web/map.html",
            "deploy/Dockerfile",
            "cities/montreal.toml",
            "regions/metro-areas.toml",
            "Cargo.lock",
            "package-lock.json",
            "justfile",
            "scripts/deploy.sh",
            "scripts/deploy-build.sh",
            "scripts/deploy-tiles.sh",
            "scripts/deploy-upload.sh",
            "scripts/precompress.mjs",
            ".github/workflows/postsubmit.yml",
        ):
            with self.subTest(f):
                self.assertTrue(ci_changes.deploys([f]))

    def test_an_unknown_base_deploys(self):
        self.assertTrue(ci_changes.deploys(None))

    def test_a_bare_version_bump_does_not_deploy(self):
        self.assertFalse(ci_changes.deploys([]))  # changed_files has already left the bump out

    def test_a_site_change_behind_a_tests_only_one_deploys(self):
        # The base is the last deployed commit, so a web/ change whose own run failed is still in the diff when a later
        # merge adds only tests.
        self.assertTrue(ci_changes.deploys(["web/app.js", "tests/e2e/tests/street.spec.ts"]))

    def test_a_base_not_behind_head_deploys(self):
        # A repository of its own: CI's checkouts are shallow, so this one's history cannot be counted on.
        with tempfile.TemporaryDirectory() as tmp:
            run = lambda *a: subprocess.run(["git", "-C", tmp, *a], check=True, capture_output=True, text=True).stdout.strip()
            run("init", "-q")
            for n in ("1", "2"):
                (Path(tmp) / "f").write_text(n, encoding="utf-8")
                run("add", "f")
                run("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", n)
            parent, head = run("rev-parse", "HEAD~1"), run("rev-parse", "HEAD")
            with mock.patch.object(ci_changes, "ROOT", Path(tmp)):
                self.assertTrue(ci_changes.behind(parent, head))
                self.assertTrue(ci_changes.behind(head, head))
                self.assertFalse(ci_changes.behind(head, parent))
                self.assertFalse(ci_changes.behind("0" * 40, head))
                self.assertFalse(ci_changes.behind("HEAD~1; rm -rf /", head))

    def test_the_rust_toolchain_file_is_an_input_and_the_images_workflow_is_not(self):
        # The deploy builds with the release in rust-toolchain.toml, so a change to it can change what ships; the
        # workflow that builds the images is only where CI builds and tests.
        self.assertTrue(ci_changes.deploys(["rust-toolchain.toml"]))
        self.assertFalse(ci_changes.deploys([".github/workflows/images.yml"]))

    def test_the_vendored_design_system_is_deployed(self):
        self.assertTrue(ci_changes.deploys(["web/design-system/cityloom.css"]))

    def test_the_kiln_hooks_are_no_input(self):
        # Kiln runs .kiln/hooks on the maintainer's machine before it works an issue; nothing in them is built into the site.
        self.assertFalse(ci_changes.deploys([".kiln/hooks/pre-implement.d/10-tiles"]))
        self.assertTrue(any(ci_changes.glob(p, ".kiln/hooks/pre-implement.d/10-tiles") for p in ci_changes.NOT_SERVED))

    def test_every_tracked_file_is_classified(self):
        def known(f: str) -> bool:
            return ci_changes.served(f) or any(ci_changes.glob(p, f) for p in ci_changes.NOT_SERVED + ci_changes.CARVED_OUT)

        loose = [f for f in ci_changes.git("ls-files").splitlines() if not known(f)]
        self.assertEqual(loose, [], "classify these in DEPLOY_INPUTS or NOT_SERVED (scripts/ci/ci_changes.py)")

    def test_what_is_not_served_is_no_input(self):
        both = [
            f
            for f in ci_changes.git("ls-files").splitlines()
            if any(ci_changes.glob(p, f) for p in ci_changes.NOT_SERVED) and ci_changes.served(f)
        ]
        self.assertEqual(both, [])

    def test_the_tiles_name_reads_only_inputs(self):
        # Every file the name of the deploy job's tiles hashes is a deploy input.
        workflow = (ROOT / ".github" / "workflows" / "postsubmit.yml").read_text(encoding="utf-8")
        key = re.search(r"NAME: tiles-montreal-\$\{\{ hashFiles\(([^)]*)\)", workflow)
        self.assertIsNotNone(key)
        for pattern in [p for p in re.findall(r"'([^']*)'", key.group(1)) if not p.startswith("!")]:
            with self.subTest(pattern):
                self.assertTrue(ci_changes.served(pattern.replace("**", "x.rs")))

    # A served Rust file whose only change is inside #[cfg(test)] items is not built into the site.
    CODE = "pub fn add(a: u8, b: u8) -> u8 {\n    a + b\n}\n"
    TESTS = "\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn adds() {\n        assert_eq!(add(1, 2), 3);\n    }\n}\n"
    MORE = "\n    #[test]\n    fn adds_zero() {\n        assert_eq!(add(0, 0), 0);\n    }\n}\n"

    def same(self, base: str, head: str) -> bool:
        old, new = ci_changes.outside_tests(base), ci_changes.outside_tests(head)
        self.assertIsNotNone(old)
        self.assertIsNotNone(new)
        return old == new

    def test_a_test_added_to_the_tests_module_does_not_count(self):
        base = self.CODE + self.TESTS
        head = self.CODE + self.TESTS[: self.TESTS.rindex("}")] + self.MORE
        self.assertTrue(self.same(base, head))

    def test_a_new_tests_module_does_not_count(self):
        self.assertTrue(self.same(self.CODE, self.CODE + self.TESTS))

    def test_whitespace_and_comments_do_not_count(self):
        head = "// Adds.\n/// Two numbers.\npub fn add(a: u8,\n b: u8) -> u8 { /* sum */ a + b }\n"
        self.assertTrue(self.same(self.CODE, head))

    def test_a_change_outside_the_tests_counts(self):
        head = self.CODE.replace("a + b", "a.saturating_add(b)") + self.TESTS
        self.assertFalse(self.same(self.CODE + self.TESTS, head))

    def test_removing_the_cfg_deploys(self):
        base = self.CODE + "#[cfg(test)]\nfn helper() -> u8 { 1 }\n"
        self.assertFalse(self.same(base, base.replace("#[cfg(test)]\n", "")))

    def test_each_kind_of_item_is_removed(self):
        marked = (
            "#[cfg(test)]\nuse std::fmt;\n",
            "#[cfg(test)]\nconst N: usize = 3;\n",
            "#[cfg(test)]\nconst P: Point = Point { x: 1 };\n",
            "#[cfg(test)]\nfn bytes() -> [u8; 3] { [1, 2, 3] }\n",
            "#[cfg(test)]\nimpl Point { fn origin() -> Self { Point { x: 0 } } }\n",
            "#[cfg(test)]\n#[derive(Debug)]\nstruct S { a: u8 }\n",
            "#[cfg(test)]\nmod fixtures;\n",
            "#[cfg(test)]\npub fn split(&mut self, at: Option<i32>) -> Result<(), Refusal> { Ok(()) }\n",
            "#[cfg(test)]\nfn pairs<A, B>(m: HashMap<A, Vec<B>>) where A: Ord, B: Clone {}\n",
            "#[ cfg ( test ) ]\nmod spaced {}\n",
        )
        for item in marked:
            with self.subTest(item):
                self.assertTrue(self.same(self.CODE + "fn last() {}\n", self.CODE + item + "fn last() {}\n"))

    def test_an_attribute_before_the_mark_goes_with_the_item(self):
        # Rust strips the whole item, the attributes above #[cfg(test)] too: left behind, they would read as the next item's.
        real = "pub fn real() {}\n"
        self.assertFalse(self.same("#[wasm_bindgen]\n" + real, "#[wasm_bindgen]\n#[cfg(test)]\nfn helper() {}\n" + real))
        moved = ("#[derive(Debug)]\n#[cfg(test)]\nstruct S;\npub struct T;\n", "#[cfg(test)]\nstruct S;\n#[derive(Debug)]\npub struct T;\n")
        self.assertFalse(self.same(*moved))
        self.assertTrue(self.same(real, "#[allow(dead_code)]\n#[cfg(test)]\nfn helper() {}\n" + real))
        self.assertTrue(self.same("#![allow(x)]\n" + real, "#![allow(x)]\n#[cfg(test)]\nmod tests {}\n" + real))

    def test_other_conditions_are_code(self):
        for attr in ("#[cfg(not(test))]", "#[cfg(any(test, feature = \"x\"))]", "#[cfg(all(test, unix))]", "#![cfg(test)]"):
            with self.subTest(attr):
                self.assertFalse(self.same(self.CODE, self.CODE + attr + "\nfn f() {}\n"))

    def test_chars_and_lifetimes_do_not_unbalance(self):
        tricky = (
            "\n#[cfg(test)]\nmod tests {\n"
            "    fn a<'a>(s: &'a str) -> &'static str { let _ = ('{', '\\'', '}', b'{', '\\u{7b}'); \"}\" }\n"
            "    const R: &str = r#\"}\"# ;\n"
            "    const B: &[u8] = br\"{\";\n"
            "    /* nested /* } */ still a comment { */\n"
            "    // }\n"
            "}\n"
        )
        self.assertTrue(self.same(self.CODE + "fn last() {}\n", self.CODE + tricky + "fn last() {}\n"))
        self.assertNotIn("last", ci_changes.outside_tests(self.CODE + tricky)[:-1])

    def test_strings_are_code(self):
        self.assertFalse(self.same('const S: &str = "a b";\n', 'const S: &str = "a  b";\n'))
        self.assertFalse(self.same('const S: &str = "// x";\n', 'const S: &str = "// y";\n'))

    def test_what_cannot_be_read_is_none(self):
        for text in (
            'const S: &str = "open;\n',
            "fn f() {} /* open\n",
            "fn f() { (] }\n",
            "fn f() {} }\n",
            "fn f() {\n",
            "struct S {\n    #[cfg(test)]\n    a: u8,\n}\n",
            "fn f(#[cfg(test)] a: u8) {}\n",
            "struct S {\n    #[cfg(test)]\n    a: Vec<u8>,\n    b: u8,\n}\n",
            # An arm is not taken apart: past its `,` (hidden by the `<`) is the next arm's real code.
            "fn f(x: u8) -> u8 { match x { #[cfg(test)] 0 if x < 1 => 1, _ => { real() } } }\n",
            "#[cfg(test)]\nfn f() -> u8 { 1 }\n}\n",
            "#[cfg(test)]\nfn f()",
            "#[cfg(test)]\n",
        ):
            with self.subTest(text):
                self.assertIsNone(ci_changes.outside_tests(text))

    RS = "crates/x/src/a.rs"

    def deploys_between(self, *commits: dict[str, str | None]) -> bool:
        """Whether the files changed from the first commit to the last deploy, in a repository of its own (CI's checkouts
        are shallow). Each commit maps a path to its new text, or None to delete it."""
        with tempfile.TemporaryDirectory() as tmp:
            run = lambda *a: subprocess.run(["git", "-C", tmp, *a], check=True, capture_output=True, text=True).stdout.strip()
            run("init", "-q")
            for n, files in enumerate(commits):
                for path, text in files.items():
                    if text is None:
                        run("rm", "-q", path)
                    else:
                        (Path(tmp) / path).parent.mkdir(parents=True, exist_ok=True)
                        (Path(tmp) / path).write_text(text, encoding="utf-8")
                        run("add", path)
                run("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", str(n), "--allow-empty")
            base, head = run("rev-list", "--max-parents=0", "HEAD"), run("rev-parse", "HEAD")
            with mock.patch.object(ci_changes, "ROOT", Path(tmp)):
                return ci_changes.deploys(ci_changes.changed_files(base, head), base, head)

    def test_a_change_to_test_code_alone_does_not_deploy(self):
        base = self.CODE + self.TESTS
        head = self.CODE + self.TESTS[: self.TESTS.rindex("}")] + self.MORE
        self.assertFalse(self.deploys_between({self.RS: base}, {self.RS: head}))

    def test_a_change_to_code_beside_tests_deploys(self):
        head = self.CODE.replace("a + b", "b + a") + self.TESTS
        self.assertTrue(self.deploys_between({self.RS: self.CODE + self.TESTS}, {self.RS: head}))

    def test_a_new_or_deleted_file_deploys(self):
        only_tests = "#[cfg(test)]\nmod tests {}\n"
        self.assertTrue(self.deploys_between({"web/app.js": ""}, {self.RS: only_tests}))
        self.assertTrue(self.deploys_between({self.RS: only_tests}, {self.RS: None}))

    def test_a_file_that_cannot_be_read_deploys(self):
        self.assertTrue(self.deploys_between({self.RS: "fn f() { (] }\n"}, {self.RS: "fn f() { (] }\n// x\n"}))

    def test_a_file_that_is_not_utf8_deploys(self):
        with mock.patch.object(ci_changes, "git", side_effect=UnicodeDecodeError("utf-8", b"\xff", 0, 1, "invalid")):
            self.assertTrue(ci_changes.changed_outside_tests(self.RS, "a" * 40, "HEAD"))

    def test_a_served_file_that_is_not_rust_deploys(self):
        self.assertTrue(self.deploys_between({"web/app.js": "a"}, {"web/app.js": "b"}))

    def test_test_code_beside_a_site_change_deploys(self):
        commits = ({self.RS: self.CODE, "web/app.js": "a"}, {self.RS: self.CODE + self.TESTS, "web/app.js": "b"})
        self.assertTrue(self.deploys_between(*commits))

    def test_without_a_base_the_path_decides(self):
        self.assertTrue(ci_changes.deploys([self.RS]))

    def test_a_git_error_counts_as_changed(self):
        self.assertTrue(ci_changes.changed_outside_tests(self.RS, "0" * 40, "HEAD"))
        self.assertTrue(ci_changes.changed_outside_tests(self.RS, "HEAD~1; rm -rf /", "HEAD"))


class Revisions(unittest.TestCase):
    def test_only_a_commit_id_or_head_reaches_git(self):
        for bad in ("--output=/tmp/x", "main; rm -rf /", "-p", "a b", "../x", ""):
            self.assertIsNone(ci_changes.changed_files(bad, "HEAD"), bad)
            self.assertIsNone(ci_changes.changed_files("abcdef1234", bad), bad)

    def test_the_pattern_takes_ids_and_head(self):
        for good in ("abcdef1", "A" * 40, "HEAD"):
            self.assertTrue(ci_changes.REVISION.fullmatch(good), good)


if __name__ == "__main__":
    unittest.main()
