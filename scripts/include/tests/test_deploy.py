"""The deploy's scripts (scripts/deploy.sh and its parts, deploy-build.sh, deploy-tiles.sh and deploy-upload.sh): `just test-scripts`.

The real scripts run in a tree of their own. What compiles or uploads is a stand-in that records what it was given: the
build's tools write down whether they can see the Railway token, `docker` keeps the names of the images pushed to it, and
`railway` writes down the token and the files.
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
TOKEN = "stand-in-token"


class DeployScripts(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name).resolve()
        self.tree = self.dir / "tree"
        self.bin = self.dir / "bin"
        self.log = self.dir / "log"
        self.bin.mkdir()
        (self.tree / "scripts").mkdir(parents=True)
        for name in ("deploy.sh", "deploy-build.sh", "deploy-tiles.sh", "deploy-upload.sh", "retry.sh"):
            shutil.copy2(ROOT / "scripts" / name, self.tree / "scripts" / name)
        (self.tree / "deploy").mkdir()
        shutil.copy2(ROOT / "deploy" / "Dockerfile", self.tree / "deploy" / "Dockerfile")
        self.write(self.tree / "cities" / "first.toml", 'id = "first"\n')
        self.write(self.tree / "cities" / "second.toml", 'id = "second"\n# Its folder.\ntiles = "metro-second"\n')
        # Its tiles are not made ahead of time: none are asked for.
        self.write(self.tree / "cities" / "third.toml", 'id = "third"\ntiles = "metro-third"\nprebuilt = false\n')
        for folder in ("metro", "metro-second"):
            self.write(self.tree / "web" / "data" / folder / "index.json", "{}\n")
        self.write(self.tree / "web" / ".gitignore", "/data\n")
        self.write(self.tree / "data" / "metro-areas" / "places.json", "{}\n")
        self.write(self.tree / "data" / "metro-areas" / "cuts" / "46.0000,-72.0000.osm.gz", "cut\n")
        self.write(self.tree / "scripts" / "precompress.mjs", "")
        self.write(self.tree / "target" / "x86_64-unknown-linux-musl" / "release" / "cityloom_server", "server\n")
        self.stand_in(self.tree / "scripts" / "build.sh", self.sees_token("build.sh"))
        self.stand_in(self.tree / "scripts" / "check-no-fake.sh", self.sees_token("check-no-fake.sh"))
        self.stand_in(self.tree / "scripts" / "target-dir.sh", f'echo "{self.tree / "target"}"')
        for tool in ("node", "cargo", "cargo-zigbuild", "zig"):
            self.stand_in(self.bin / tool, self.sees_token(tool))
        self.stand_in(self.bin / "rustup", "echo x86_64-unknown-linux-musl")
        self.stand_in(
            self.bin / "railway",
            f'echo "railway token=${{RAILWAY_TOKEN-unset}}" >> "{self.log}"\n'
            f'echo "$*" > "{self.dir / "railway-args"}"\n'
            f'cp -Rp "$2" "{self.dir / "uploaded"}"',
        )

        # A registry: an image is there once pushed, and anyone may pull it unless the file `private` is there.
        self.stand_in(
            self.bin / "docker",
            f"""echo "docker $* config=${{DOCKER_CONFIG:+own}}" >> "{self.dir / "docker-log"}"
for last; do :; done
case "$1 $2 $3" in
  "login "*) cat > "{self.dir / "docker-password"}" ;;
  "buildx imagetools inspect") for a; do case "$a" in *cityloom-tiles:*) grep -qxF "$a" "{self.dir / "pushed"}" 2>/dev/null || exit 1 ;; esac; done
    echo sha256:{"a" * 64} ;;
  "buildx build "*) while [ "$1" != --tag ]; do shift; done; echo "$2" >> "{self.dir / "pushed"}"; ls -A "$last" >> "{self.dir / "context"}"; cat > /dev/null ;;
  "manifest inspect "*) [ ! -e "{self.dir / "private"}" ] || exit 1 ;;
esac""",
        )

    def docker(self, command: str) -> list[str]:
        log = self.dir / "docker-log"
        lines = log.read_text(encoding="utf-8").splitlines() if log.exists() else []
        return [line for line in lines if line.startswith(f"docker {command}")]

    def tiled_stage(self) -> Path:
        stage = self.stage()
        shutil.copy2(ROOT / "deploy" / "Dockerfile", stage / "Dockerfile")
        self.write(stage / "places" / "places.json", "{}\n")
        self.write(stage / "places" / "cuts" / "46.0000,-72.0000.osm.gz", "cut\n")
        for folder in ("metro", "metro-second"):
            self.write(stage / "web" / "data" / folder / "index.json", f"{folder}\n")
            self.write(stage / "web" / "data" / folder / "0_0.json", "{}\n")
        return stage

    def write(self, path: Path, text: str) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def stand_in(self, path: Path, body: str) -> None:
        self.write(path, f"#!/bin/sh\n{body}\n")
        path.chmod(0o755)

    def sees_token(self, who: str) -> str:
        return f'echo "{who} token=${{RAILWAY_TOKEN-unset}} api=${{RAILWAY_API_TOKEN-unset}}" >> "{self.log}"'

    def run_script(self, name: str, *args: str, **env: str) -> subprocess.CompletedProcess:
        base = {k: v for k, v in os.environ.items() if not k.startswith("RAILWAY_")}
        return subprocess.run(
            [str(self.tree / "scripts" / name), *args],
            cwd=self.dir,
            env={**base, "PATH": f"{self.bin}{os.pathsep}{os.environ['PATH']}", **env},
            capture_output=True,
            text=True,
            check=False,
        )

    def logged(self) -> list[str]:
        return self.log.read_text(encoding="utf-8").splitlines() if self.log.exists() else []

    def stage(self) -> Path:
        stage = self.dir / "stage"
        self.write(stage / "web" / "index.html", "<p>\n")
        self.write(stage / "Dockerfile", "FROM scratch\nCOPY --from=places@sha256:0 / places/\n")
        self.write(stage / "cityloom_server", "server\n")
        (stage / "cityloom_server").chmod(0o644)  # a CI artifact keeps no file modes
        return stage

    def test_deploy_builds_then_uploads(self) -> None:
        done = self.run_script("deploy.sh", RAILWAY_TOKEN=TOKEN)
        self.assertEqual(done.returncode, 0, done.stderr)
        uploaded = self.dir / "uploaded"
        for f in ("cityloom_server", "Dockerfile", "web/.gitignore"):
            self.assertTrue((uploaded / f).is_file(), f)
        self.assertEqual(list((uploaded / "web").glob("data/metro*")), [], "the tiles are in images, not in the upload")
        self.assertFalse((uploaded / "places").exists(), "the places are in an image, not in the upload")
        self.assertEqual((uploaded / "Dockerfile").read_text(encoding="utf-8").count("COPY --from="), 3)
        self.assertEqual(self.logged()[-1], f"railway token={TOKEN}")

    def test_no_build_step_sees_the_token(self) -> None:
        done = self.run_script("deploy.sh", RAILWAY_TOKEN=TOKEN, RAILWAY_API_TOKEN=TOKEN)
        self.assertEqual(done.returncode, 0, done.stderr)
        built = self.logged()[:-1]
        self.assertEqual({line.split()[0] for line in built}, {"build.sh", "node", "cargo", "check-no-fake.sh"})
        for line in built:
            self.assertTrue(line.endswith("token=unset api=unset"), line)

    def test_a_deploy_without_the_token_uses_the_logged_in_cli(self) -> None:
        done = self.run_script("deploy.sh")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(self.logged()[-1], "railway token=unset")

    def test_a_failed_build_uploads_nothing(self) -> None:
        self.stand_in(self.tree / "scripts" / "check-no-fake.sh", "exit 1")
        self.assertNotEqual(self.run_script("deploy.sh").returncode, 0)
        self.assertFalse((self.dir / "uploaded").exists())

    def test_the_build_stages_where_it_is_told_and_uploads_nothing(self) -> None:
        done = self.run_script("deploy-build.sh", "out")  # relative to where it is run from, not to the repository
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertTrue((self.dir / "out" / "cityloom_server").is_file())
        self.assertFalse((self.dir / "uploaded").exists())

    def test_the_build_refuses_a_city_without_its_tiles(self) -> None:
        for city, folder in (("first", "metro"), ("second", "metro-second")):
            with self.subTest(city):
                index = self.tree / "web" / "data" / folder / "index.json"
                index.unlink()
                done = self.run_script("deploy-build.sh", f"out-{city}")
                self.write(index, "{}\n")
                self.assertNotEqual(done.returncode, 0)
                self.assertIn(f"web/data/{folder}/index.json", done.stderr)
                self.assertIn(f"just prepare {city}", done.stderr)
                self.assertEqual(self.logged(), [], "nothing is built")

    def test_the_build_refuses_to_run_without_the_places(self) -> None:
        places_dir = self.tree / "data" / "metro-areas"
        for name in ("places.json", "cuts"):
            with self.subTest(name):
                (places_dir / name).rename(self.dir / name)
                done = self.run_script("deploy-build.sh", f"out-{name}")
                (self.dir / name).rename(places_dir / name)
                self.assertNotEqual(done.returncode, 0)
                self.assertIn(f"data/metro-areas/{name}", done.stderr)
                self.assertIn("just places metro-areas", done.stderr)
                self.assertEqual(self.logged(), [], "nothing is built")

    def test_the_build_stages_the_list_of_places_and_the_cuts_alone(self) -> None:
        self.write(self.tree / "data" / "metro-areas" / "left-over", "x")
        self.write(self.tree / "data" / "places-work" / "metro-areas" / "roads.osm.pbf", "x")
        done = self.run_script("deploy-build.sh", "out")
        self.assertEqual(done.returncode, 0, done.stderr)
        out = self.dir / "out"
        staged = sorted(p.relative_to(out / "places").as_posix() for p in (out / "places").rglob("*") if p.is_file())
        self.assertEqual(staged, ["cuts/46.0000,-72.0000.osm.gz", "places.json"])
        self.assertFalse((out / "web" / "places").exists(), "web/ is public")
        self.assertEqual(list(out.rglob("places.json")), [out / "places" / "places.json"])

    def test_the_staged_places_are_readable_by_the_images_user(self) -> None:
        # The image's server runs as a user of its own and does not start on a folder it cannot read; a COPY keeps modes.
        places_dir = self.tree / "data" / "metro-areas"
        for path, mode in ((places_dir / "places.json", 0o600), (places_dir / "cuts" / "46.0000,-72.0000.osm.gz", 0o600), (places_dir / "cuts", 0o700)):
            path.chmod(mode)
        done = self.run_script("deploy-build.sh", "out")
        self.assertEqual(done.returncode, 0, done.stderr)
        places = self.dir / "out" / "places"
        for path in (places, *places.rglob("*")):
            needed = 0o005 if path.is_dir() else 0o004
            self.assertEqual(path.stat().st_mode & needed, needed, path)

    def test_the_image_names_the_folder_of_the_places(self) -> None:
        lines = (ROOT / "deploy" / "Dockerfile").read_text(encoding="utf-8").splitlines()
        self.assertIn("WORKDIR /app", lines)
        self.assertTrue(any(line.startswith("ENV ") and "CITYLOOM_PLACES=/app/places" in line.split() for line in lines))
        # The upload holds none: scripts/deploy-tiles.sh copies them from their image.
        self.assertNotIn("COPY places places", lines)

    def test_the_places_leave_the_stage_for_an_image_of_their_own(self) -> None:
        stage = self.tiled_stage()
        done = self.run_script("deploy-tiles.sh", "stage")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertFalse((stage / "places").exists())
        refs = (self.dir / "pushed").read_text(encoding="utf-8").splitlines()
        [ref] = [r for r in refs if ":places-" in r]
        self.assertRegex(ref, r"^ghcr\.io/landovskis/cityloom-tiles:places-[0-9a-f]{64}$")
        lines = (stage / "Dockerfile").read_text(encoding="utf-8").splitlines()
        copy = f"COPY --from={ref}@sha256:{'a' * 64} / places/"
        self.assertLess(lines.index("WORKDIR /app"), lines.index(copy))
        self.assertLess(lines.index(copy), lines.index("COPY cityloom_server cityloom_server"))

    def test_a_stage_without_places_is_refused(self) -> None:
        shutil.rmtree(self.tiled_stage() / "places")
        done = self.run_script("deploy-tiles.sh", "stage")
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("no places", done.stderr)
        self.assertFalse((self.dir / "pushed").exists())

    def test_the_deploy_recipes_comment_names_what_the_deploy_needs(self) -> None:
        above = (ROOT / "justfile").read_text(encoding="utf-8").split("\ndeploy:\n")[0].split("\n\n")[-1]
        for command in ("just prepare", "just places metro-areas"):
            self.assertIn(command, above)

    def test_the_build_refuses_a_folder_with_files_in_it(self) -> None:
        self.write(self.dir / "out" / "left-over", "x")
        done = self.run_script("deploy-build.sh", "out")
        self.assertNotEqual(done.returncode, 0)
        self.assertEqual(self.logged(), [])

    def test_the_tiles_leave_the_stage_for_an_image_of_each_city(self) -> None:
        stage = self.tiled_stage()
        done = self.run_script("deploy-tiles.sh", "stage")
        self.assertEqual(done.returncode, 0, done.stderr)
        pushed = (self.dir / "pushed").read_text(encoding="utf-8").splitlines()
        self.assertEqual(len(pushed), 3)
        pushed = pushed[:2]
        for ref, folder in zip(pushed, ("metro-second", "metro")):
            self.assertRegex(ref, rf"^ghcr\.io/landovskis/cityloom-tiles:{folder}-[0-9a-f]{{64}}$")
        self.assertEqual((self.dir / "context").read_text(encoding="utf-8").split(), ["0_0.json", "index.json"] * 2 + ["cuts", "places.json"])
        self.assertFalse(list((stage / "web" / "data").glob("metro*")))
        # Copied by digest, before what each deploy changes, so that Railway can keep the layers.
        lines = (stage / "Dockerfile").read_text(encoding="utf-8").splitlines()
        copies = [f"COPY --from={r}@sha256:{'a' * 64} / web/data/{f}/" for r, f in zip(pushed, ("metro-second", "metro"))]
        first = lines.index(copies[0])
        self.assertEqual(lines[first : first + 2], copies)
        self.assertLess(lines.index("WORKDIR /app"), first)
        self.assertLess(first, lines.index("COPY cityloom_server cityloom_server"))
        self.assertEqual([x for x in lines if not x.startswith("COPY --from=")], (ROOT / "deploy" / "Dockerfile").read_text(encoding="utf-8").splitlines())

    def test_tiles_already_published_are_not_pushed_again(self) -> None:
        for _ in range(2):
            self.tiled_stage()
            self.assertEqual(self.run_script("deploy-tiles.sh", "stage").returncode, 0)
            shutil.rmtree(self.dir / "stage")
        self.assertEqual(len(self.docker("buildx build")), 3)
        stage = self.tiled_stage()
        self.write(stage / "web" / "data" / "metro" / "0_0.json", "changed\n")
        self.assertEqual(self.run_script("deploy-tiles.sh", "stage").returncode, 0)
        self.assertEqual(len(self.docker("buildx build")), 4, "only the city whose tiles changed")

    def test_tiles_nobody_can_pull_stop_the_deploy_once_all_are_published(self) -> None:
        # GHCR makes a new package private, and Railway pulls without an account: say so here, not in its build.
        self.write(self.dir / "private", "")
        done = self.run_script("deploy.sh")
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("https://github.com/orgs/landovskis/packages/container/cityloom-tiles/settings", done.stderr)
        self.assertEqual(len((self.dir / "pushed").read_text(encoding="utf-8").splitlines()), 3)
        self.assertFalse((self.dir / "uploaded").exists())
        # Asked with an empty configuration, so without the login that pushed them.
        self.assertTrue(all(line.endswith("config=own") for line in self.docker("manifest inspect")))

    def test_the_login_is_given_on_stdin_and_ended(self) -> None:
        self.tiled_stage()
        done = self.run_script("deploy-tiles.sh", "stage", GHCR_TOKEN=TOKEN, GHCR_USER="someone")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual((self.dir / "docker-password").read_text(encoding="utf-8").strip(), TOKEN)
        self.assertNotIn(TOKEN, (self.dir / "docker-log").read_text(encoding="utf-8"))
        self.assertEqual(len(self.docker("logout ghcr.io")), 1)

    def test_a_stage_without_tiles_is_refused(self) -> None:
        shutil.rmtree(self.tiled_stage() / "web" / "data")
        done = self.run_script("deploy-tiles.sh", "stage")
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("no tiles", done.stderr)

    def test_the_upload_refuses_tiles(self) -> None:
        self.tiled_stage()
        done = self.run_script("deploy-upload.sh", "stage")
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("deploy-tiles.sh", done.stderr)
        self.assertEqual(self.logged(), [])

    def test_the_upload_refuses_places_it_would_carry(self) -> None:
        self.write(self.stage() / "places" / "places.json", "{}\n")
        done = self.run_script("deploy-upload.sh", "stage")
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("deploy-tiles.sh", done.stderr)
        self.assertEqual(self.logged(), [])

    def test_the_upload_refuses_an_image_without_places(self) -> None:
        self.write(self.stage() / "Dockerfile", "FROM scratch\n")
        done = self.run_script("deploy-upload.sh", "stage")
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("deploy-tiles.sh", done.stderr)
        self.assertEqual(self.logged(), [])

    def test_the_upload_makes_the_server_executable_and_runs_nothing_it_was_given(self) -> None:
        stage = self.stage()
        done = self.run_script("deploy-upload.sh", "stage", RAILWAY_TOKEN=TOKEN)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertTrue(os.access(self.dir / "uploaded" / "cityloom_server", os.X_OK))
        self.assertEqual(self.logged(), [f"railway token={TOKEN}"])  # no build tool and no staged file ran
        args = (self.dir / "railway-args").read_text(encoding="utf-8")
        self.assertTrue(args.startswith(f"up {stage} --path-as-root --ci "), args)
        self.assertIn("--environment production --service cityloom", args)

    def test_the_upload_leaves_no_compressed_copy_older_than_its_file(self) -> None:
        # An artifact keeps no file times either, and the server does not send a copy older than its file.
        # The suffixes are the precompressor's own, so that a coding added to it fails here until the upload dates it too.
        precompress = (ROOT / "scripts" / "precompress.mjs").read_text(encoding="utf-8")
        found = re.search(r"/\\\.\(([\w|]+)\)\$/\.test\(path\) && !present", precompress)  # the stale copies' line
        self.assertIsNotNone(found)
        suffixes = found.group(1).split("|")
        stage = self.stage()
        for suffix in suffixes:
            copy = stage / "web" / f"index.html.{suffix}"
            self.write(copy, "x")
            os.utime(copy, (1_000_000, 1_000_000))
        done = self.run_script("deploy-upload.sh", "stage")
        self.assertEqual(done.returncode, 0, done.stderr)
        web = self.dir / "uploaded" / "web"
        for suffix in suffixes:
            self.assertGreaterEqual((web / f"index.html.{suffix}").stat().st_mtime, (web / "index.html").stat().st_mtime)

    def test_the_upload_refuses_an_incomplete_stage(self) -> None:
        for missing in ("cityloom_server", "Dockerfile", "web"):
            with self.subTest(missing):
                stage = self.stage()
                target = stage / missing
                shutil.rmtree(target) if target.is_dir() else target.unlink()
                done = self.run_script("deploy-upload.sh", "stage")
                self.assertNotEqual(done.returncode, 0)
                self.assertIn(f"stage has no {missing}", done.stderr)
                self.assertEqual(self.logged(), [])
                shutil.rmtree(stage)


if __name__ == "__main__":
    unittest.main()
