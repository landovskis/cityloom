# Common operations. `just` lists them.

[private]
default:
    @just --list

# Playwright's full Chromium, which `just e2e-debug` opens (once). Everything else Bazel fetches itself.
setup:
    bazel run //tests/e2e:playwright -- install chromium

# Resolve the third-party crates again, after an edit of third_party/crates.MODULE.bazel or a Renovate pull request: commit what changes (third_party/*.lock, MODULE.bazel.lock). With a crate (`just repin serde`), update that crate alone in the hubs that have it, and leave the others; a crate that a lock has in two versions is named `name@version` (`just repin getrandom@0.3.4`).
repin crate="":
    #!/usr/bin/env sh
    set -eu
    crate={{quote(crate)}}
    if [ -z "$crate" ]; then
        CARGO_BAZEL_REPIN=1 exec bazel mod deps
    fi
    # A hub is named as its lock file, and a repin fails on a package or version that the hub does not have.
    name=${crate%%@*}
    version=
    case "$crate" in *@*) version=${crate#*@}; version=${version%%=*} ;; esac
    hubs=$(awk -v name="$name" -v version="$version" '
        $0 == "name = \"" name "\"" {
            getline
            split($0, field, "\"")
            if (version == "" || field[2] == version || index(field[2], version ".") == 1) {
                hub = FILENAME; sub(".*/", "", hub); sub("[.]lock$", "", hub); print hub
            }
        }' third_party/*.lock | sort -u | paste -s -d , -)
    [ -n "$hubs" ] || { echo "no hub in third_party/ has the crate $crate" >&2; exit 1; }
    CARGO_BAZEL_REPIN="$crate" CARGO_BAZEL_REPIN_ONLY="$hubs" exec bazel mod deps

# Write VS Code's rust-analyzer settings (.vscode/), which ask Bazel for the crates. Run it once.
rust-analyzer:
    bazel run @rules_rust//tools/rust_analyzer:setup -- vscode

# Build the server as it is deployed (without the test provider) and check that the fake provider is not in it.
check-no-fake:
    bazel build --config=release //crates/cityloom_api:cityloom_api_release
    ./scripts/check-no-fake.sh bazel-bin/crates/cityloom_api/cityloom_api_release

# Build the toolchain images locally (cityloom-<rust|js|docs|e2e>:latest), or only the targets given, with landovskis/build's bake file at the commit that .github/workflows/images.yml pins and the versions CI passes (scripts/ci/image_versions.py).
images *targets:
    #!/usr/bin/env sh
    set -eu
    sha=$(sed -n 's|^ *uses: landovskis/build/\.github/workflows/images\.yml@\([0-9a-f]\{40\}\).*|\1|p' .github/workflows/images.yml)
    [ -n "$sha" ] || { echo "no 'uses: landovskis/build/...@<sha>' line in .github/workflows/images.yml" >&2; exit 1; }
    versions=$(./scripts/ci/image_versions.py)
    version() { printf '%s\n' "$versions" | sed -n "s/^$1=//p"; }
    PREFIX=cityloom- \
    SOURCE=https://github.com/landovskis/cityloom \
    RUST_VERSION=$(version rust) \
    WASM_BINDGEN_VERSION=$(version wasm-bindgen) \
    PLAYWRIGHT_VERSION=$(version playwright) \
    RUST_WRITABLE_DIRS="target node_modules .tools" \
    JS_WRITABLE_DIRS=node_modules \
    E2E_WRITABLE_DIRS=tests/e2e/node_modules \
    exec docker buildx bake "https://github.com/landovskis/build.git#$sha" {{targets}}

# Build the site with Bazel and copy it into web/: web/pkg and web/vendor, with the compressed copies the server sends.
build:
    ./scripts/build.sh

# Unit tests on the host, and a type-check of the wasm-only code that they do not compile.
test: test-host test-wasm

# Unit tests on the host (scripts/ci/bazel.sh, as CI runs them): every crate's, or those of the crate folders given (`just test-host cityloom_street`).
test-host *crates:
    #!/usr/bin/env sh
    set -eu
    [ -n "${DATABASE_URL:-}" ] || { echo "DATABASE_URL is not set: the server's tests need a Postgres (run 'just db' and export the URL it prints)" >&2; exit 1; }
    exec scripts/ci/bazel.sh tests {{crates}}

# A type-check of the wasm-only code that the host tests do not compile: the editor and the report's PDF with every crate under them and the cycling and transit models, or the crate folders given (`just test-wasm cityloom_street`).
test-wasm *crates:
    scripts/ci/bazel.sh wasm {{crates}}

# A throwaway Postgres for the server's tests, on 127.0.0.1 only (port 55432 unless given). Running it again starts the same container. It prints the DATABASE_URL to export; `just db-stop` removes it.
db port="55432":
    #!/usr/bin/env sh
    set -eu
    if docker container inspect cityloom-db >/dev/null 2>&1; then
        docker start cityloom-db >/dev/null
        port=$(docker port cityloom-db 5432/tcp | head -n 1 | sed 's/.*://')
    else
        docker run -d --name cityloom-db -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=cityloom -p 127.0.0.1:{{port}}:5432 postgres:18 >/dev/null
        port={{port}}
    fi
    echo "export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:$port/cityloom"

# Remove the Postgres that `just db` started.
db-stop:
    docker rm -f cityloom-db

# The browser tests: all three tiers, or the specs named (`just e2e tests/street.spec.ts`); integration needs `DATABASE_URL`.
e2e *args:
    python3 scripts/ci/e2e.py {{args}}

# UI tier: one page, the network stubbed, the static server only (no database, no archive).
e2e-ui *args:
    python3 scripts/ci/e2e.py --tier ui {{args}}

# Integration tier: the real server and a Postgres (`DATABASE_URL`: `just db` starts one): sign-in, the account and the sync.
e2e-integration *args:
    python3 scripts/ci/e2e.py --tier integration {{args}}

# E2E tier: the whole path from data to page, over a fresh server that unpacks the fixtures' archive.
e2e-archive *args:
    python3 scripts/ci/e2e.py --tier e2e {{args}}

# One spec with a browser window to watch, on this machine's display: `just e2e-debug tests/street.spec.ts` (`just setup` once).
e2e-debug spec:
    python3 scripts/ci/e2e.py --debug {{spec}}

# The browser tests this branch's changes need, by CI's own rules (scripts/ci/ci_changes.py), all of them and not only the smoke tests: run it before a pull request. Gives the integration tier a database of its own (needs Docker, or `DATABASE_URL`). `--list` only says which.
verify *args:
    python3 scripts/ci/verify.py {{args}}

# The formatting, then Clippy. No tests: `just test` and `just e2e`.
check: check-format clippy

# Clippy on the libraries and programs, with its default lints: any finding fails.
clippy:
    #!/usr/bin/env sh
    set -eu
    targets=$({{clippy_targets}})
    bazel build --keep_going --aspects=@rules_rust//rust:defs.bzl%rust_clippy_aspect --output_groups=clippy_checks --skip_incompatible_explicit_targets -- $targets

# Format the Rust (rustfmt.toml), the scripts and the documentation site (.prettierrc.json).
format:
    bazel run @rules_rust//:rustfmt
    {{prettier}} --write {{prettified}}

# Fail if anything is not formatted, without changing it.
check-format:
    bazel build --keep_going --config=rustfmt //...
    {{prettier}} --check {{prettified}}

# Prettier as Bazel fetches it. `bazel run` starts it in a folder of its own, so every path is absolute.
prettier := "bazel run //tests/e2e:prettier -- --ignore-path " + quote(justfile_directory() / ".prettierignore")
prettified := quote(justfile_directory() / "tests/e2e") + " " + quote(justfile_directory()) + "/web/*.js " + quote(justfile_directory() / "Documentation/site")

# What Clippy reads: not the `testing` libraries, which hold the fixtures of other crates' tests, nor what is `testonly` (examples); `web` is skipped, being for wasm only.
clippy_targets := """
    bazel query 'kind("rust_(library|shared_library|binary) rule", //crates/...) except filter(":testing$", //crates/...) except attr(testonly, 1, //crates/...)'
"""

# What the SonarCloud analysis reads, in target/sonar: the Rust coverage as LCOV (the tests of every crate but the server's three: the wasm-only code and the browser tests are not measured), and Clippy's findings as JSON, on the libraries and programs. Sonar judges the findings, so lints are capped at warnings here; a build error still fails.
sonar-reports:
    #!/usr/bin/env sh
    set -eu
    mkdir -p target/sonar
    # What a run that fails leaves is not the last one's reports.
    rm -f target/sonar/lcov.info target/sonar/clippy.json
    # `erase`, as the tests (scripts/ci/bazel.sh).
    bazel coverage --config=erase --build_tests_only -- //crates/... -//crates/cityloom_api/... -//crates/cityloom_store/... -//crates/cityloom_worker/...
    cp "$(bazel info output_path)/_coverage/_coverage_report.dat" target/sonar/lcov.info
    targets=$({{clippy_targets}})
    bazel build --config=clippy --skip_incompatible_explicit_targets --build_event_json_file=target/sonar/clippy-events.json -- $targets
    scripts/ci/clippy_report.py target/sonar/clippy-events.json > target/sonar/clippy.json

# The data recipes run where they are typed (`no-cd`), so that a relative path given to one is read from that folder:
# the program gets it from Bazel (BUILD_WORKING_DIRECTORY) and finds the repository the same way.
data_tool := "bazel run -c opt //crates/streets/cityloom_streetmodel_builder:cityloom_streetmodel_builder --"
parity := "bazel run -c opt //crates/streets/cityloom_streetmodel_builder:network_parity_program --"
snapshot := quote(justfile_directory() / "data/importer-snapshot")
fixtures := quote(justfile_directory() / "crates/streets/cityloom_streetmodel_builder/tests/importer") + " " + quote(justfile_directory() / "tests/e2e/fixtures")

# Make a city's data, as its config cities/<city>.toml says (`just prepare montreal`; without a city, the known ones are listed): download its extract into data/ if it is not there, keep its roads (needs osmium-tool), import them once into the whole area's network, cut that along the city's grid into network tiles (`<x>_<y>.json`) in the city's folder of web/data (`metro` for Montréal, else `metro-<city>`) and pack them into data/<city>.citymodel. `--refresh` downloads a newer extract; `--extract <path>` reads another file instead. Runs `cityloom_streetmodel_builder prepare`; arguments go to it.
[no-cd]
prepare *args:
    {{data_tool}} prepare {{args}}

# Make a region's list of places and the roads near each, in data/<region>, as its config regions/<region>.toml says (`just places metro-areas`, Canada's metropolitan areas; needs osmium-tool). One province at a time: its extract (data/<its name>, downloaded if it is not there; `--refresh` downloads a newer one), listing the places inside a city's metropolitan area (the grid, or `listed`, of cities/). A place in a pre-built city's grid gets no roads of its own: its tiles hold them. `--discard-extracts` deletes each extract once read, but those a city is made from. Runs `cityloom_streetmodel_builder places`; arguments go to it.
[no-cd]
places *args:
    {{data_tool}} places {{args}}

# Pack a city's network tiles, in its folder of web/data, into data/<city>.citymodel (`just pack montreal`; `just prepare` does it as its last step): one tar with a SHA-256 index that the server unpacks at start-up (CITYLOOM_AREAS). Tiles of another grid than the city's are refused. Arguments go to `cityloom_streetmodel_builder pack`; without a city it needs --area, --out, --metro and --source.
[no-cd]
pack *args:
    {{data_tool}} pack {{args}}

# Keep what the importer makes now of OSM files (XML or PBF, or folders of them; the repository's own by default) in data/importer-snapshot, for `just importer-check` to compare with after a change of the importer. A snapshot is not written over: remove the folder first.
[no-cd]
importer-snapshot *inputs:
    {{parity}} save {{snapshot}} {{ if inputs == "" { fixtures } else { inputs } }}

# Import the files of data/importer-snapshot again and say what differs (roads, lanes, junctions, the keys of the edits); fails when anything does. `--tolerance-m 0.05` allows positions to be farther apart than 1 cm, `--show 20` shows more of each kind.
[no-cd]
importer-check *args:
    {{parity}} check {{snapshot}} {{args}}

# Serve the pages at http://127.0.0.1:8137/ (build first). The server answers range requests, as the map's tiles need.
# It is the server without the test provider, and runs in the workspace (`bazel run` would start it in a folder of
# Bazel's), so that `web/` and a relative CITYLOOM_AREAS, DATA_ROOT or CITYLOOM_PLACES are read from there.
serve:
    bazel run --run_under="cd {{quote(justfile_directory())}} && exec" //crates/cityloom_api:cityloom_api_release

# Serve the documentation site (Documentation/site/, English and fr-CA) with live reload at http://localhost:3000/. Run one language with `just docs --locale fr-CA`.
# Docusaurus watches the sources, so this is pnpm as Bazel fetches it, installing into the source tree, not a Bazel build.
docs *args:
    bazel run -- @pnpm//:pnpm --dir {{quote(justfile_directory())}} install --frozen-lockfile --filter cityloom-website
    bazel run -- @pnpm//:pnpm --dir {{quote(justfile_directory() / "Documentation/site")}} start {{args}}

# Build the documentation site for both languages into bazel-bin/Documentation/site/build; fails on a broken link.
docs-build:
    bazel build //Documentation/site

# Build, then upload the site to Railway (the cityloom project; needs the Railway CLI, logged in, `just prepare`'s tiles and `just places metro-areas`'s places).
deploy:
    ./scripts/deploy.sh

# Upload the Temporal server's image (deploy/temporal) to Railway's cityloom-temporal service, which builds it. By hand only: no workflow deploys it.
deploy-temporal:
    railway up deploy/temporal --path-as-root --ci --project ae2bfc37-376c-4ff2-b11d-afa8f0c89b78 --environment production --service cityloom-temporal

# Build the Temporal server's image and try it against a throwaway Postgres (needs Docker).
temporal-image-test:
    ./scripts/temporal-image-test.sh

# Remove build output.
clean:
    bazel clean
    rm -rf web/pkg web/vendor target
