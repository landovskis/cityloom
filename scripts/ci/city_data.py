#!/usr/bin/env python3
"""Restores city data an earlier run of main kept as an artifact, for postsubmit.yml's Build for deploy.

    GITHUB_REPOSITORY=<owner/name> scripts/ci/city_data.py NAME FOLDER >> "$GITHUB_OUTPUT"

NAME says what the data is made from (it ends in a hash of the code and config), so an artifact of that name is the
data this checkout would make. Downloads the newest one a run on main uploaded into FOLDER and prints `name=NAME` and
`found=true`. Prints `found=false`, leaves no FOLDER behind and exits 0 when there is none, or GitHub cannot be asked,
or the download fails (the reason goes to stderr): the job then makes the data. Needs `gh` with a token that can read
Actions (GH_TOKEN).

Artifacts, not the Actions cache: the Rust caches fill the repository's cache and push out what only a deploy reads.

Standard library only.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ARTIFACTS = "repos/{repo}/actions/artifacts?name={name}&per_page=100"


def newest(artifacts: list[dict]) -> int | None:
    """The run that uploaded the newest of `artifacts` (GitHub's list of one name) that may be used, or None.

    Only main's: a pull request, a fork's too, can upload an artifact of any name, and what is restored goes live.
    """
    usable = []
    for artifact in artifacts:
        run = artifact.get("workflow_run") or {}
        ours = run.get("repository_id") is not None and run.get("repository_id") == run.get("head_repository_id")
        if ours and run.get("head_branch") == "main" and not artifact["expired"]:
            usable.append((artifact["created_at"], run["id"]))
    return max(usable)[1] if usable else None


def gh(*args: str) -> str:
    return subprocess.run(["gh", *args], capture_output=True, text=True, check=True).stdout


def restore(repo: str, name: str, folder: Path) -> bool:
    existed = folder.exists()
    try:
        if not re.fullmatch(r"[\w-]+/[\w-][\w.-]*", repo):
            raise ValueError("invalid repository")
        run = newest(json.loads(gh("api", ARTIFACTS.format(repo=repo, name=name)))["artifacts"])
        if run is None:
            print(f"city_data.py: no run of main kept {name}: it is made now", file=sys.stderr)
            return False
        if type(run) is not int or run <= 0:
            raise ValueError("invalid workflow run")
        gh("run", "download", str(run), f"--repo={repo}", f"--name={name}", f"--dir={folder}")
        return True
    except (subprocess.CalledProcessError, OSError, ValueError, KeyError, TypeError) as err:
        detail = err.stderr.strip() if isinstance(err, subprocess.CalledProcessError) else str(err)
        print(f"city_data.py: {name} could not be restored ({detail}): it is made now", file=sys.stderr)
        # What a download left half done would be taken for the data.
        if not existed:
            shutil.rmtree(folder, ignore_errors=True)
        return False


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: city_data.py NAME FOLDER", file=sys.stderr)
        return 2
    name, folder = sys.argv[1], Path(sys.argv[2])
    if not re.fullmatch(r"[a-zA-Z0-9][\w.-]*", name):
        print("city_data.py: invalid artifact name", file=sys.stderr)
        return 2
    found = restore(os.environ.get("GITHUB_REPOSITORY", ""), name, folder)
    print(f"name={name}")
    print(f"found={'true' if found else 'false'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
