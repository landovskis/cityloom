"""The publishing of the cities' tiles as images (scripts/deploy-tiles.sh): `just test-scripts`.

Each test runs the script on a small stage folder with a stand-in `docker` on the PATH, which records what it was asked
and keeps the published references in a file, and a `sleep` that only records, so nothing is published and no test waits.
"""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
SCRIPT = ROOT / "scripts" / "deploy-tiles.sh"
IMAGES = "registry.test/tiles"
DIGEST = "sha256:" + "a" * 64
MARKER = "# scripts/deploy-tiles.sh"

DOCKER = f"""#!/bin/sh
case "$*" in
  "buildx imagetools inspect "*)
    grep -qx "$4" "$STATE/published" 2>/dev/null || exit 1
    echo "{DIGEST}" ;;
  "buildx build "*)
    cat > /dev/null
    for argument; do folder=$argument; done
    while [ "$1" != --tag ]; do shift; done
    echo "$2 $folder" >> "$STATE/builds"
    [ -z "${{BUILD_FAILS:-}}" ] || exit 1
    echo "$2" >> "$STATE/published" ;;
  "manifest inspect "*) ;;
  *) echo "unexpected: $*" >&2; exit 9 ;;
esac
"""


class DeployTiles(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name)
        bin_dir = self.dir / "bin"
        bin_dir.mkdir()
        for name, text in (("docker", DOCKER), ("sleep", '#!/bin/sh\necho "$1" >> "$STATE/sleeps"\n')):
            (bin_dir / name).write_text(text, encoding="utf-8")
            (bin_dir / name).chmod(0o755)
        self.stage = self.dir / "stage"
        self.fill_stage()
        env = {k: v for k, v in os.environ.items() if not k.startswith("GHCR_")}
        self.env = {
            **env,
            "PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}",
            "STATE": str(self.dir),
            "TILES_IMAGES": IMAGES,
        }

    def fill_stage(self) -> None:
        """The stage folder as a deploy's build leaves it: two cities' tiles, the places and a Dockerfile to copy them at."""
        for city in ("metro", "metro-quebec"):
            folder = self.stage / "web" / "data" / city
            folder.mkdir(parents=True)
            (folder / "index.json").write_text(f'"{city}"', encoding="utf-8")
        (self.stage / "places" / "cuts").mkdir(parents=True)
        (self.stage / "places" / "places.json").write_text("[]", encoding="utf-8")
        (self.stage / "Dockerfile").write_text(f"FROM x\n{MARKER}\nCMD y\n", encoding="utf-8")

    def deploy(self, **env: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            [str(SCRIPT), str(self.stage)], env={**self.env, **env}, capture_output=True, text=True, check=False
        )

    def recorded(self, name: str) -> list[str]:
        path = self.dir / name
        return path.read_text(encoding="utf-8").splitlines() if path.exists() else []

    def test_each_citys_folder_and_the_places_are_published_and_the_dockerfile_copies_them(self) -> None:
        done = self.deploy()
        self.assertEqual(done.returncode, 0, done.stderr)
        builds = [line.split(" ", 1) for line in self.recorded("builds")]
        self.assertEqual([Path(folder).name for _, folder in builds], ["metro-quebec", "metro", "places"])
        targets = ["web/data/metro-quebec/", "web/data/metro/", "places/"]
        copies = [f"COPY --from={ref}@{DIGEST} / {target}" for (ref, _), target in zip(builds, targets)]
        dockerfile = (self.stage / "Dockerfile").read_text(encoding="utf-8").splitlines()
        self.assertEqual(dockerfile, ["FROM x", MARKER, *copies, "CMD y"])
        for ref, folder in builds:
            self.assertRegex(ref, rf"^{IMAGES}:{Path(folder).name}-[0-9a-f]{{64}}$")
        self.assertEqual(list((self.stage / "web" / "data").iterdir()), [])
        self.assertFalse((self.stage / "places").exists())

    def test_tiles_already_published_are_not_published_again(self) -> None:
        self.assertEqual(self.deploy().returncode, 0)
        published = self.recorded("published")
        self.fill_stage()  # the next deploy's build of the same tiles; the registry keeps what was published
        done = self.deploy()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("metro: already published", done.stdout)
        self.assertEqual(self.recorded("published"), published)

    def test_a_city_that_cannot_be_published_stops_the_deploy_after_three_attempts(self) -> None:
        done = self.deploy(BUILD_FAILS="1")
        self.assertEqual(done.returncode, 1)
        self.assertIn("metro-quebec could not be published", done.stderr)
        self.assertEqual(len(self.recorded("builds")), 3)
        self.assertEqual(self.recorded("sleeps"), ["10", "20"])
        self.assertEqual((self.stage / "Dockerfile").read_text(encoding="utf-8"), f"FROM x\n{MARKER}\nCMD y\n")


if __name__ == "__main__":
    unittest.main()
