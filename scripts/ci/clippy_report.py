#!/usr/bin/env python3
"""Turn Bazel's Clippy diagnostics into the report SonarCloud imports: a JSON line for each lint, `manifest_path` and rustc's `message`.

    scripts/ci/clippy_report.py <build-events.json> > clippy.json

The build events are what `bazel build --build_event_json_file` writes. They name the diagnostics of the targets of
that build, so that a file left in bazel-bin by an earlier one is not read.
"""

from __future__ import annotations

import json
import sys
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
    for file in diagnostic_files(Path(arguments[0]).read_text().splitlines()):
        lines += Path(file).read_text().splitlines()
    for line in convert(lines, MANIFEST):
        print(line)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
