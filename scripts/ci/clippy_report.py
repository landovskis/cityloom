#!/usr/bin/env python3
"""Turn Bazel's Clippy diagnostics into the report SonarCloud imports: a JSON line for each lint, `manifest_path` and rustc's `message`.

    scripts/ci/clippy_report.py <build-events.json> > clippy.json

Pass a JSON file in the workspace or the system temporary directory.
The build events are what `bazel build --build_event_json_file` writes. They name the diagnostics of the targets of
that build, so that a file left in bazel-bin by an earlier one is not read.
"""

from __future__ import annotations

import json
import sys
import tempfile
from collections.abc import Iterable
from pathlib import Path
from urllib.parse import unquote, urlparse

# SonarCloud only needs the path to be there: it looks each file of a finding up from it, and then from its parents.
MANIFEST = "."


def convert(diagnostics: Iterable[str], manifest: str) -> list[str]:
    """The report's line for each Clippy lint among rustc's JSON diagnostics, once each."""
    # A crate is built more than once (its `lib` and `server`), and each build says the same.
    converted: dict[str, None] = {}
    for line in diagnostics:
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
        code = message.get("code") if isinstance(message, dict) else None
        if code and code["code"].startswith("clippy::"):
            converted[json.dumps({"manifest_path": manifest, "message": message})] = None
    return list(converted)


def diagnostic_files(events: Iterable[str]) -> list[str]:
    """The Clippy diagnostics that a build's events name."""
    files = sorted(
        {
            unquote(urlparse(file["uri"]).path)
            for event in events
            for file in json.loads(event).get("namedSetOfFiles", {}).get("files", [])
            if file["name"].endswith(".clippy.diagnostics")
        }
    )
    if not files:
        # An empty report would say that there is nothing to fix.
        raise ValueError("the build made no Clippy diagnostics: was it run with --config=clippy?")
    return files


def main(arguments: list[str]) -> int:
    if len(arguments) != 1:
        print(__doc__, file=sys.stderr)
        return 2
    lines: list[str] = []
    events = Path(arguments[0]).resolve(strict=True)
    if events.suffix != ".json" or not (events.is_relative_to(Path.cwd()) or events.is_relative_to(Path(tempfile.gettempdir()).resolve())):
        raise ValueError("expected a build events JSON file in the workspace or temporary directory")
    output = Path("bazel-out").resolve()
    for file in diagnostic_files(events.read_text().splitlines()):
        path = Path(file).resolve(strict=True)
        if not path.name.endswith(".clippy.diagnostics") or not (path.is_relative_to(output) or path.parent == events.parent):
            raise ValueError("unexpected Clippy diagnostics path")
        lines += path.read_text().splitlines()
    for line in convert(lines, MANIFEST):
        print(line)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
