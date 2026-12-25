"""Keeps the feature list whole: `just test-scripts`.

`scripts/ci/features.json` lists the product's features at the level a person tests by hand, so that a test can be
mapped to the feature it covers (the test inventory). Each feature has a stable id, a name in English and in fr-CA,
the pages it lives on, the slice or crate that owns it, the paths of its code (globs) and the browser specs that
cover it. The checks below hold the file against the repository, and are tried against fixture trees that break it.

Every slice of the editor, every other crate, every page of `web/` and every spec of `tests/e2e/tiers.json` belongs to at
least one feature: a slice or a crate when a feature names it as its owner or one of its globs lies inside it. A slice
split between the crates of the editor is one slice, reached through any of its folders.

A Rust test is mapped to a feature when a glob of its `code` matches the test's file. The share of the Rust tests that
are not stays at or below the list's limit, which a change may lower and never raise. Only the Rust tests are counted:
a Playwright test is mapped by its spec, which every feature check above holds, and the script tests hold the checks
and the factory, not a feature of the product.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts" / "ci"))

from ci_changes import EDITOR_FOLDERS  # noqa: E402

FEATURES = Path("scripts/ci/features.json")
EDITOR_SRC = Path("crates/cityloom_editor/src")
CRATES = Path("crates")
WEB = Path("web")
TESTS = Path("tests/e2e/tests")
TIERS = Path("tests/e2e/tiers.json")

FIELDS = {"id", "en", "fr-CA", "pages", "owner", "code", "specs"}
ID = re.compile(r"[a-z][a-z0-9-]*(\.[a-z][a-z0-9-]*)*")
LIMIT = "unmapped_limit_percent"


# A Rust test, by its attribute at the start of a line (read from the source, so that nothing is built): a commented one
# does not count, and one inside a block comment or a raw string would.
RUST_TEST = re.compile(r"^[ \t]*#\[(?:test|sqlx::test|tokio::test)\b", re.MULTILINE)


def rust_tests(root: Path) -> dict[str, int]:
    """How many tests each Rust file of `crates/` holds, by its path; the files with none are left out."""
    counts = {path.relative_to(root).as_posix(): len(RUST_TEST.findall(path.read_text(encoding="utf-8")))
              for path in (root / CRATES).glob("**/*.rs")}
    return {path: count for path, count in counts.items() if count}


def crates_in(entry: Path) -> list[Path]:
    """The crate a folder of crates/ is, or those it groups: a group has no manifest or sources of its own."""
    if (entry / "Cargo.toml").is_file() or (entry / "src").is_dir():
        return [entry]
    return [inside for inside in entry.iterdir() if (inside / "Cargo.toml").is_file()]


def is_percentage(value: object) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool) and 0 <= value <= 100


def too_many_unmapped(limit: object, tests: dict[str, int], mapped: set[str]) -> list[str]:
    """What is wrong with the limit on unmapped Rust tests, or with their share against it."""
    if not is_percentage(limit):
        return [f"{FEATURES}: `{LIMIT}` is {limit!r}, not a percentage (0 to 100)"]
    unmapped = {path: count for path, count in tests.items() if path not in mapped}
    total, loose = sum(tests.values()), sum(unmapped.values())
    if 100 * loose <= limit * total:
        return []
    files = ", ".join(f"{path} ({count})" for path, count in sorted(unmapped.items()))
    return [f"{loose} of {total} Rust tests ({100 * loose / total:.2f} %) are in files that no feature's `code` matches, "
            f"above the limit of {limit} % ({FEATURES}, `{LIMIT}`): name the new tests' file in a feature. Such files: {files}"]


def raised(now: str, base: str) -> list[str]:
    """Whether the limit of the list `now` is above the one it had at the base; both as the file's text."""
    then = json.loads(base).get(LIMIT)
    limit = json.loads(now).get(LIMIT)
    if not is_percentage(then) or not is_percentage(limit) or limit <= then:
        return []
    return [f"{FEATURES}: `{LIMIT}` goes up from {then} to {limit}; it can only be lowered"]


def git(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, text=True, check=False)


def editor_slices(root: Path, editors: tuple[str, ...]) -> dict[str, set[str]]:
    """Each slice of the editor, by its name, with its folder in every crate of `editors` (folders from `root`) that has
    it. A crate with no `src/` is an error."""
    slices: dict[str, set[str]] = {}
    for crate in editors:
        for entry in (root / crate / "src").iterdir():
            if entry.is_dir():
                slices.setdefault(entry.name, set()).add(entry.relative_to(root).as_posix())
    return slices


def problems(root: Path, editors: tuple[str, ...] | None = None) -> list[str]:
    """Everything wrong with the feature list of the tree at `root`, one line each; empty when it is whole."""
    try:
        listed = json.loads((root / FEATURES).read_text(encoding="utf-8"))
        features = listed["features"]
    except (OSError, ValueError, KeyError, TypeError) as error:
        return [f"{FEATURES}: cannot be read as {{\"features\": [...]}} ({error})"]

    slices = editor_slices(root, editors or EDITOR_FOLDERS)
    folders = set().union(*slices.values())
    crates = {crate.relative_to(root).as_posix() for entry in (root / CRATES).iterdir() if entry.is_dir()
              for crate in crates_in(entry) if crate.name != "cityloom_editor"}
    pages = {entry.name for entry in (root / WEB).glob("*.html")}
    tiers = json.loads((root / TIERS).read_text(encoding="utf-8"))
    tiered = {spec for tier in ("ui", "integration", "e2e") for spec in tiers.get(tier, [])}

    found: list[str] = []
    seen: set[str] = set()
    reached: set[str] = set()
    paged: set[str] = set()
    specced: set[str] = set()
    mapped: set[str] = set()
    for index, entry in enumerate(features):
        name = entry.get("id") if isinstance(entry, dict) else None
        where = f"{FEATURES} feature {name or index}"
        if not isinstance(entry, dict):
            found.append(f"{where}: is not an object")
            continue
        found += [f"{where}: has no `{field}`" for field in sorted(FIELDS - entry.keys())]
        found += [f"{where}: has an unknown field `{field}`" for field in sorted(entry.keys() - FIELDS)]

        if not isinstance(name, str) or not ID.fullmatch(name):
            found.append(f"{where}: the id {name!r} is not lower-case words joined by dots")
        elif name in seen:
            found.append(f"{where}: the id {name} is used twice")
        seen.add(name if isinstance(name, str) else "")

        for language in ("en", "fr-CA"):
            if language in entry and not (isinstance(entry[language], str) and entry[language].strip()):
                found.append(f"{where}: the {language} name is empty")

        owner = entry.get("owner")
        if "owner" in entry:
            if owner in folders or owner in crates:
                reached.add(owner)
            else:
                found.append(f"{where}: the owner {owner!r} is neither a slice of the editor nor a crate")

        code = entry.get("code", [])
        if "code" in entry and not code:
            found.append(f"{where}: lists no code")
        for pattern in code:
            matched = [path for path in root.glob(pattern) if path.is_file()]
            if not matched:
                found.append(f"{where}: the glob {pattern} matches no file")
            for path in matched:
                text = path.relative_to(root).as_posix()
                mapped.add(text)
                reached.update(part for part in folders | crates if text.startswith(part + "/"))

        for page in entry.get("pages", []):
            if page in pages:
                paged.add(page)
            else:
                found.append(f"{where}: the page {page} is not in {WEB}")

        for spec in entry.get("specs", []):
            if not (root / TESTS / f"{spec}.spec.ts").is_file():
                found.append(f"{where}: the spec {spec} has no file {TESTS / (spec + '.spec.ts')}")
            elif spec not in tiered:
                found.append(f"{where}: the spec {spec} is in no tier of {TIERS}")
            specced.add(spec)

    unreached = sorted(sorted(named) for named in slices.values() if not named & reached)
    found += [f"the slice {', '.join(named)} belongs to no feature" for named in unreached]
    found += [f"the crate {crate} belongs to no feature" for crate in sorted(crates - reached)]
    found += [f"the page {WEB / page} belongs to no feature" for page in sorted(pages - paged)]
    found += [f"the spec {spec} of {TIERS} belongs to no feature" for spec in sorted(tiered - specced)]
    found += too_many_unmapped(listed.get(LIMIT), rust_tests(root), mapped)
    return found


# Fixture trees.


def write(root: Path, path: Path | str, text: str) -> None:
    file = root / path
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(text, encoding="utf-8")


def feature(**changes) -> dict:
    base = {
        "id": "street.pieces",
        "en": "A street's cross-section is laid out from pieces",
        "fr-CA": "La coupe d’une rue se compose d’éléments",
        "pages": ["street.html"],
        "owner": "crates/cityloom_editor/src/street",
        "code": ["crates/cityloom_editor/src/street/**/*.rs"],
        "specs": ["street"],
    }
    base.update(changes)
    return base


def tree(root: Path, features: list[dict] | None = None, *, slices=("street",), crates=("cityloom_editor",),
         pages=("street.html",), ui=("street",), others: dict[str, list[str]] | None = None,
         spec_files: tuple[str, ...] | None = None, limit: object = 0, rust: dict[str, str] | None = None) -> Path:
    """A small repository: the editor's slices, the other crates, the pages, the specs and their tiers, and the list.

    By default the one feature covers everything; a test changes one thing to see the check fail. `limit` is the list's
    limit on unmapped tests (None: the list has none) and `rust` more Rust files, by their path in `crates/`.
    """
    for name in slices:
        write(root, EDITOR_SRC / name / "mod.rs", "")
    for name in crates:
        if name != "cityloom_editor":
            write(root, CRATES / name / "src" / "lib.rs", "")
    for name in pages:
        write(root, WEB / name, "<!doctype html>\n")
    tiers = {"_comment": "fixture", "ui": list(ui), "integration": [], "e2e": [], "archive_also": []}
    tiers.update(others or {})
    write(root, TIERS, json.dumps(tiers))
    for name in spec_files if spec_files is not None else tuple(ui) + tuple(n for v in (others or {}).values() for n in v):
        write(root, TESTS / f"{name}.spec.ts", "")
    for name, text in (rust or {}).items():
        write(root, CRATES / name, text)
    listed = {"_comment": "fixture", "features": features if features is not None else [feature()]}
    if limit is not None:
        listed[LIMIT] = limit
    write(root, FEATURES, json.dumps(listed, ensure_ascii=False))
    return root


class Case(unittest.TestCase):
    def setUp(self) -> None:
        self._dir = tempfile.TemporaryDirectory()
        self.root = Path(self._dir.name)
        # A fixture's editor is one crate, unless its test names the crates.
        one = mock.patch.object(sys.modules[__name__], "EDITOR_FOLDERS", ("crates/cityloom_editor",))
        one.start()
        self.addCleanup(one.stop)

    def tearDown(self) -> None:
        self._dir.cleanup()

    def assertOneProblem(self, root: Path, *words: str) -> None:
        found = problems(root)
        self.assertEqual(len(found), 1, found)
        for word in words:
            self.assertIn(word, found[0])


class TheFile(Case):
    def test_a_whole_list_has_no_problem(self) -> None:
        self.assertEqual(problems(tree(self.root)), [])

    def test_a_missing_file_is_a_problem(self) -> None:
        root = tree(self.root)
        (root / FEATURES).unlink()
        self.assertOneProblem(root, str(FEATURES))

    def test_a_file_that_is_not_json_is_a_problem(self) -> None:
        root = tree(self.root)
        write(root, FEATURES, "{ not json")
        self.assertOneProblem(root, str(FEATURES))

    def test_a_field_missing_or_unknown_is_named(self) -> None:
        broken = feature()
        del broken["owner"]
        broken["tests"] = []
        found = problems(tree(self.root, [broken]))
        self.assertTrue(any("owner" in p for p in found), found)
        self.assertTrue(any("tests" in p for p in found), found)


class Ids(Case):
    def test_two_features_with_one_id_are_a_problem(self) -> None:
        self.assertOneProblem(tree(self.root, [feature(), feature(en="Again", **{"fr-CA": "Encore"})]),
                              "street.pieces")

    def test_an_id_that_is_not_dotted_lower_case_is_a_problem(self) -> None:
        self.assertOneProblem(tree(self.root, [feature(id="Street Pieces")]), "Street Pieces")


class Names(Case):
    def test_an_empty_english_name_is_a_problem(self) -> None:
        self.assertOneProblem(tree(self.root, [feature(en=" ")]), "street.pieces", "en")

    def test_a_missing_french_name_is_a_problem(self) -> None:
        self.assertOneProblem(tree(self.root, [feature(**{"fr-CA": ""})]), "street.pieces", "fr-CA")


class Paths(Case):
    def test_a_glob_that_matches_no_file_is_a_problem(self) -> None:
        root = tree(self.root, [feature(code=["crates/cityloom_editor/src/street/**/*.rs",
                                              "crates/cityloom_editor/src/gone/*.rs"])])
        self.assertOneProblem(root, "crates/cityloom_editor/src/gone/*.rs")

    def test_a_feature_with_no_code_is_a_problem(self) -> None:
        self.assertOneProblem(tree(self.root, [feature(code=[])]), "street.pieces", "code")

    def test_an_owner_that_is_not_a_slice_or_a_crate_is_a_problem(self) -> None:
        root = tree(self.root, [feature(owner="crates/cityloom_editor/src/street/model")])
        self.assertTrue(any("crates/cityloom_editor/src/street/model" in p for p in problems(root)))

    def test_a_page_not_in_web_is_a_problem(self) -> None:
        root = tree(self.root, [feature(pages=["street.html", "gone.html"])])
        self.assertOneProblem(root, "gone.html")


class Specs(Case):
    def test_a_spec_with_no_file_is_a_problem(self) -> None:
        root = tree(self.root, [feature(specs=["street", "gone"])])
        found = problems(root)
        self.assertTrue(any("gone" in p for p in found), found)

    def test_a_spec_file_in_no_tier_is_a_problem(self) -> None:
        root = tree(self.root, [feature(specs=["street", "loose"])], spec_files=("street", "loose"))
        self.assertOneProblem(root, "loose")


class Coverage(Case):
    def test_a_slice_no_feature_owns_or_reaches_is_named(self) -> None:
        self.assertOneProblem(tree(self.root, slices=("street", "timeline")), "timeline")

    def test_a_slice_is_reached_by_a_glob_inside_it(self) -> None:
        other = feature(id="timeline.milestones", owner="crates/cityloom_editor/src/street",
                        code=["crates/cityloom_editor/src/timeline/*.rs"], specs=[])
        self.assertEqual(problems(tree(self.root, [feature(), other], slices=("street", "timeline"))), [])

    TWO = ("crates/cityloom_editor", "crates/group/cityloom_records")

    def records(self, root: Path, listed: dict) -> None:
        write(root, CRATES / "group/cityloom_records/Cargo.toml", "")
        write(root, FEATURES, json.dumps({"features": [feature(), listed], LIMIT: 0}))

    def test_a_slice_split_between_crates_is_one_slice(self) -> None:
        root = tree(self.root)
        write(root, CRATES / "group/cityloom_records/src/street/model/mod.rs", "")
        self.records(root, feature(id="records.kept", owner="crates/group/cityloom_records",
                                   code=["crates/group/cityloom_records/src/**/*.rs"], specs=[]))
        self.assertEqual(problems(root, self.TWO), [])

    def test_a_slice_of_the_second_editor_crate_alone_is_named(self) -> None:
        root = tree(self.root)
        write(root, CRATES / "group/cityloom_records/src/sync/mod.rs", "")
        self.records(root, feature(id="records.kept", owner="crates/group/cityloom_records",
                                   code=["crates/group/cityloom_records/Cargo.toml"], specs=[]))
        self.assertEqual(problems(root, self.TWO), ["the slice crates/group/cityloom_records/src/sync belongs to no feature"])

    def test_an_editor_crate_that_is_not_there_is_not_passed_over(self) -> None:
        with self.assertRaises(FileNotFoundError):
            problems(tree(self.root), ("crates/cityloom_editor", "crates/cityloom_gone"))

    def test_a_crate_in_a_group_folder_is_a_crate_of_its_own(self) -> None:
        root = tree(self.root, crates=("cityloom_editor", "transit/feeds"))
        write(root, CRATES / "transit" / "feeds" / "Cargo.toml", "")
        self.assertOneProblem(root, "the crate crates/transit/feeds belongs to no feature")

    def test_a_crate_no_feature_reaches_is_named(self) -> None:
        self.assertOneProblem(tree(self.root, crates=("cityloom_editor", "cityloom_server")), "cityloom_server")

    def test_a_page_in_no_feature_is_named(self) -> None:
        self.assertOneProblem(tree(self.root, pages=("street.html", "credits.html")), "credits.html")

    def test_a_tiered_spec_in_no_feature_is_named(self) -> None:
        self.assertOneProblem(tree(self.root, others={"integration": ["sync"]}), "sync")


MAPPED = "cityloom_editor/src/street/model/pieces.rs"
UNMAPPED = "cityloom_editor/src/lib.rs"


def tests(count: int, attribute: str = "#[test]") -> str:
    return "".join(f"    {attribute}\n    fn t{n}() {{}}\n" for n in range(count))


class Unmapped(Case):
    """A Rust test is mapped when a feature's `code` matches its file; the share that is not stays within the limit."""

    def test_each_kind_of_rust_test_counts_by_its_file(self) -> None:
        root = tree(self.root, rust={MAPPED: tests(2) + tests(1, '#[sqlx::test(migrations = "x")]'),
                                     UNMAPPED: tests(1, "#[tokio::test]")})
        self.assertEqual(rust_tests(root), {f"crates/{MAPPED}": 3, f"crates/{UNMAPPED}": 1})

    def test_a_commented_test_another_attribute_and_a_file_with_no_test_do_not_count(self) -> None:
        root = tree(self.root, rust={MAPPED: "// #[test]\n/// #[test]\n#[test_case]\n#[cfg(test)]\nlet a = \"#[test]\";\n"})
        self.assertEqual(rust_tests(root), {})

    def test_a_share_at_the_limit_is_no_problem(self) -> None:
        self.assertEqual(problems(tree(self.root, limit=25, rust={MAPPED: tests(3), UNMAPPED: tests(1)})), [])

    def test_a_share_above_the_limit_names_the_figures_and_the_files(self) -> None:
        root = tree(self.root, limit=24.99, rust={MAPPED: tests(3), UNMAPPED: tests(1)})
        self.assertOneProblem(root, "1 of 4", "25.00 %", "24.99 %", f"crates/{UNMAPPED} (1)")

    def test_a_mapped_file_is_not_named(self) -> None:
        root = tree(self.root, limit=0, rust={MAPPED: tests(3), UNMAPPED: tests(1)})
        self.assertNotIn(MAPPED, problems(root)[0])

    def test_a_star_stays_in_one_folder(self) -> None:
        flat = feature(code=["crates/cityloom_editor/src/street/*.rs"])
        self.assertOneProblem(tree(self.root, [flat], rust={MAPPED: tests(1)}), MAPPED)

    def test_a_tree_with_no_rust_test_is_within_any_limit(self) -> None:
        self.assertEqual(problems(tree(self.root, limit=0)), [])

    def test_a_missing_limit_is_a_problem(self) -> None:
        self.assertOneProblem(tree(self.root, limit=None), LIMIT)

    def test_a_limit_that_is_not_a_percentage_is_a_problem(self) -> None:
        for limit in ("19", True, -1, 100.5, float("nan")):
            with self.subTest(limit=limit):
                self.assertOneProblem(tree(self.root, limit=limit), LIMIT)


class OnlyLowered(unittest.TestCase):
    """The limit is never above the one it had at the base of the change."""

    def test_a_limit_above_the_bases_is_a_problem(self) -> None:
        found = raised(json.dumps({LIMIT: 20.01}), json.dumps({LIMIT: 20}))
        self.assertEqual(len(found), 1, found)
        self.assertIn("20.01", found[0])

    def test_a_limit_kept_or_lowered_is_not(self) -> None:
        self.assertEqual(raised(json.dumps({LIMIT: 20}), json.dumps({LIMIT: 20})), [])
        self.assertEqual(raised(json.dumps({LIMIT: 3}), json.dumps({LIMIT: 20})), [])

    def test_a_limit_taken_out_is_left_to_the_check_of_the_list(self) -> None:
        self.assertEqual(raised(json.dumps({"features": []}), json.dumps({LIMIT: 20})), [])

    def test_a_base_with_no_limit_yet_allows_any(self) -> None:
        self.assertEqual(raised(json.dumps({LIMIT: 20}), json.dumps({"features": []})), [])


class TheRepository(unittest.TestCase):
    """The list in the repository: this fails when a slice, crate, page or spec is added and no feature takes it, and
    when too many Rust tests are in files that no feature takes."""

    def test_the_feature_list_is_whole(self) -> None:
        self.assertEqual(problems(ROOT), [])

    def test_the_limit_on_unmapped_tests_is_not_raised(self) -> None:
        """Against `FEATURES_BASE` (a pull request's base, when something sets it), else the commit the branch left `origin/main` at."""
        base = os.environ.get("FEATURES_BASE")
        if not base:
            left = git("merge-base", "origin/main", "HEAD")
            if left.returncode:
                self.skipTest("no origin/main to compare with")
            base = left.stdout.strip()
        self.assertEqual(git("cat-file", "-e", f"{base}^{{commit}}").returncode, 0, f"the base {base} is not in this clone")
        then = git("show", f"{base}:{FEATURES.as_posix()}")
        if then.returncode:
            self.skipTest(f"{base} has no {FEATURES}")
        self.assertEqual(raised((ROOT / FEATURES).read_text(encoding="utf-8"), then.stdout), [])

    def test_it_stays_at_tens_of_features(self) -> None:
        count = len(json.loads((ROOT / FEATURES).read_text(encoding="utf-8"))["features"])
        self.assertTrue(20 <= count <= 99, count)


if __name__ == "__main__":
    unittest.main()
