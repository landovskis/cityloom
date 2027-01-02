"""The app capture works CityLoom with Bazel: no Cargo, nothing that was removed, and no `just` recipe that CityLoom does
not have."""

from __future__ import annotations

import os
import re
from pathlib import Path

import pytest

CAPTURE = Path(__file__).resolve().parent / "capture-app.sh"

# A recipe as a script names it: at the start of a code span or line, or after the variables set for it.
RECIPE = re.compile(r"(?:`|^|[A-Z0-9_]+=\S+ )\s*just ([a-z][a-z0-9-]*)", re.MULTILINE)


def test_the_app_is_built_with_cityloom_recipes_and_its_server_started() -> None:
    text = CAPTURE.read_text(encoding="utf-8")
    for needed in (
        "./scripts/build.sh --quick",
        "//crates/server/cityloom_api:cityloom_api",
        "bazel-bin/crates/server/cityloom_api/cityloom_api ",
        "//tests/e2e:playwright -- screenshot",
    ):
        assert needed in text, needed
    for gone in ("cargo", "CARGO", "cityloom_server"):
        assert gone not in text, gone


def test_every_recipe_named_is_one_of_cityloom() -> None:
    root = os.environ.get("CITYLOOM_ROOT")
    if not root:
        pytest.skip("set CITYLOOM_ROOT to a cityloom checkout to run this test")
    justfile = (Path(root) / "justfile").read_text(encoding="utf-8")
    recipes = set(re.findall(r"^([a-z][a-z0-9-]*)(?:[ \t][^\n]*?)?:(?!=)", justfile, re.MULTILINE))
    named = set(RECIPE.findall(CAPTURE.read_text(encoding="utf-8")))
    assert sorted(named - recipes) == []
