# Common operations. `just` lists them.

wasm_bindgen := `sed -n 's/^wasm-bindgen = "\(.*\)"/\1/p' crates/cityloom_editor/Cargo.toml`

[private]
default:
    @just --list

# Install what building and the browser tests need (once). rustup installs the Rust release of rust-toolchain.toml on
# the first cargo run.
setup:
    npm ci
    cargo install wasm-bindgen-cli --version {{wasm_bindgen}} --root .tools
    # The factory's tests gate reads this from the main checkout's .tools, whichever worktree asks.
    cargo install cargo-mutants --version 27.1.0 --locked --root "$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")/.tools"
    cd tests/e2e && npm ci && npx playwright install chromium

# Install what building the server for deployment needs (once): the musl target, cargo-zigbuild and a hint for zig.
setup-deploy:
    rustup target add x86_64-unknown-linux-musl
    cargo install cargo-zigbuild --locked --root .tools
    @command -v zig >/dev/null || python3 -m ziglang version >/dev/null 2>&1 || echo "zig is needed to cross-build the server for deployment: brew install zig (macOS) or python3 -m pip install ziglang"

# Build the server as it is deployed (without the test provider) and check that the fake provider is not in it.
check-no-fake:
    cargo build --release -p cityloom_api
    dir=$(./scripts/target-dir.sh) && ./scripts/check-no-fake.sh "$dir/release/cityloom_api"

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
    DOCS_WRITABLE_DIRS=website/node_modules \
    E2E_WRITABLE_DIRS=tests/e2e/node_modules \
    exec docker buildx bake "https://github.com/landovskis/build.git#$sha" {{targets}}

# Build the WebAssembly module into web/pkg, then the compressed copies the server sends (scripts/precompress.mjs).
build:
    ./scripts/build.sh
    node scripts/precompress.mjs web/pkg web/vendor

# Unit tests on the host, and a type-check of the wasm-only code that they do not compile. CI runs both with Bazel instead (scripts/ci/bazel.sh).
test: test-host test-wasm

# Unit tests on the host: the whole workspace, or the crates given as `-p <crate>` or `--workspace --exclude <crate>` (CI runs every crate's with Bazel, scripts/ci/bazel.sh); the server's test provider is on whenever the server is tested.
test-host *crates:
    #!/usr/bin/env sh
    set -eu
    [ -n "${DATABASE_URL:-}" ] || { echo "DATABASE_URL is not set: the server's tests need a Postgres (run 'just db' and export the URL it prints)" >&2; exit 1; }
    case " {{crates}} " in
        "  ") exec cargo test --workspace --features cityloom_api/test-provider ;;
        *"-p cityloom_api "* | *" --workspace "*) exec cargo test {{crates}} --features cityloom_api/test-provider ;;
        *) exec cargo test {{crates}} ;;
    esac

# A type-check of the wasm-only code that the host tests do not compile: the workspace without the API, `cityloom_store`, the worker, `cityloom_streetmodel_builder`, `cityloom_transitmodel_builder` and `cityloom_cyclemodel_builder`, or the crates given as `-p <crate>`.
test-wasm *crates:
    #!/usr/bin/env sh
    set -eu
    if [ -z "{{crates}}" ]; then
        exec cargo build --target wasm32-unknown-unknown --workspace --exclude cityloom_api --exclude cityloom_store --exclude cityloom_worker --exclude cityloom_streetmodel_builder --exclude cityloom_transitmodel_builder --exclude cityloom_cyclemodel_builder
    fi
    exec cargo build --target wasm32-unknown-unknown {{crates}}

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

# A Temporal server for local runs of the worker (needs the Temporal CLI): 127.0.0.1:7233, its web UI on :8233, nothing kept once stopped. Arguments go to `temporal server start-dev`.
temporal *args:
    temporal server start-dev {{args}}

# Remove the Postgres that `just db` started.
db-stop:
    docker rm -f cityloom-db

# The test-provider server the browser tests start, pinned for this checkout (scripts/pin-server.sh).
[private]
server:
    cargo build -p cityloom_api --features test-provider
    ./scripts/pin-server.sh

# The browser tests' road data: each OSM fixture of tests/e2e/fixtures imported (`cityloom_streetmodel_builder fixture`) into one network
# tile, tests/e2e/fixtures/generated/<name>.json (gitignored), which the specs serve as a metro tile and the E2E tier packs.
[private]
e2e-fixtures:
    #!/usr/bin/env sh
    set -eu
    mkdir -p tests/e2e/fixtures/generated
    for name in plateau turbo open-ends; do
        cargo run -q -p cityloom_streetmodel_builder -- fixture "tests/e2e/fixtures/$name.osm.pbf" "tests/e2e/fixtures/generated/$name.json"
    done

# All three tiers of browser tests (tests/e2e/tiers.json) after one build; with arguments, just those specs whatever their tier, `archive.spec.ts` skipping itself: `just e2e tests/street.spec.ts`. The integration tier needs `DATABASE_URL`.
e2e *args: build server e2e-fixtures
    #!/usr/bin/env sh
    set -eu
    cd tests/e2e
    if [ -n "{{args}}" ]; then exec npx playwright test {{args}}; fi
    npx playwright test --project=ui
    npx playwright test --project=integration
    cd ../..
    scripts/e2e-archive.sh

# UI tier: one page, the network stubbed, the static server only (no database, no archive). Builds first, like `e2e`.
e2e-ui *args: build server e2e-fixtures
    cd tests/e2e && npx playwright test --project=ui {{args}}

# Integration tier: the real server and a Postgres (`DATABASE_URL`: `just db` starts one): sign-in, the account and the sync. Builds first.
e2e-integration *args: build server e2e-fixtures
    cd tests/e2e && npx playwright test --project=integration {{args}}

# E2E tier: the whole path from data to page. Packs the e2e fixtures (`cityloom_streetmodel_builder pack`) into target/e2e-archive and runs `archive.spec.ts` and the delivery specs, and the map and street specs again, against a fresh server that unpacks it (E2E_ARCHIVE=1). Builds first, like `e2e`.
e2e-archive *args: build server e2e-fixtures
    scripts/e2e-archive.sh {{args}}

# The browser tests this branch's changes need, by CI's own rules (scripts/ci/ci_changes.py), all of them and not only the smoke tests: run it before a pull request. Builds first, takes a free port, and gives the integration tier a database of its own (needs Docker, or `DATABASE_URL`). `--list` only says which.
verify *args:
    python3 scripts/ci/verify.py {{args}}

# Everything: unit tests, then the browser tests.
check: test e2e

# Format the Rust (rustfmt.toml), the scripts and the documentation site (.prettierrc.json).
format:
    cargo fmt
    cd tests/e2e && npx prettier --ignore-path ../../.prettierignore --write . ../../web/*.js ../../website

# Fail if anything is not formatted, without changing it.
format-check:
    cargo fmt --check
    cd tests/e2e && npx prettier --ignore-path ../../.prettierignore --check . ../../web/*.js ../../website

# What the SonarCloud analysis reads, in target/sonar: the Rust coverage as LCOV (host tests only: the wasm-only code and the browser tests are not measured), and Clippy's findings as JSON. Sonar judges the findings, so lints are capped at warnings here; a build error still fails. Needs cargo-llvm-cov (`cargo install cargo-llvm-cov --locked`) and the llvm-tools component.
sonar-reports:
    mkdir -p target/sonar
    cargo llvm-cov --workspace --exclude cityloom_api --exclude cityloom_store --exclude cityloom_worker --lcov --output-path target/sonar/lcov.info
    cargo clippy --workspace --message-format=json -- --cap-lints warn > target/sonar/clippy.json

# Make a city's data, as its config cities/<city>.toml says (`just prepare montreal`; without a city, the known ones are listed): download its extract into data/ if it is not there, keep its roads (needs osmium-tool), import them once into the whole area's network, cut that along the city's grid into network tiles (`<x>_<y>.json`) in the city's folder of web/data (`metro` for Montréal, else `metro-<city>`) and pack them into data/<city>.citymodel. `--refresh` downloads a newer extract; `--extract <path>` reads another file instead. Runs `cityloom_streetmodel_builder prepare`; arguments go to it.
prepare *args:
    cargo run --release -q -p cityloom_streetmodel_builder -- prepare {{args}}

# Make a region's list of places and the roads near each, in data/<region>, as its config regions/<region>.toml says (`just places metro-areas`, Canada's metropolitan areas; needs osmium-tool). One province at a time: its extract (data/<its name>, downloaded if it is not there; `--refresh` downloads a newer one), listing the places inside a city's metropolitan area (the grid, or `listed`, of cities/). A place in a pre-built city's grid gets no roads of its own: its tiles hold them. `--discard-extracts` deletes each extract once read, but those a city is made from. Runs `cityloom_streetmodel_builder places`; arguments go to it.
places *args:
    cargo run --release -q -p cityloom_streetmodel_builder -- places {{args}}

# Pack a city's network tiles, in its folder of web/data, into data/<city>.citymodel (`just pack montreal`; `just prepare` does it as its last step): one tar with a SHA-256 index that the server unpacks at start-up (CITYLOOM_AREAS). Tiles of another grid than the city's are refused. Arguments go to `cityloom_streetmodel_builder pack`; without a city it needs --area, --out, --metro and --source.
pack *args:
    cargo run --release -q -p cityloom_streetmodel_builder -- pack {{args}}

# Keep what the importer makes now of OSM files (XML or PBF, or folders of them; the repository's own by default) in data/importer-snapshot, for `just importer-check` to compare with after a change of the importer. A snapshot is not written over: remove the folder first.
importer-snapshot *inputs:
    cargo run --release -q -p cityloom_streetmodel_builder --example network_parity -- save data/importer-snapshot {{ if inputs == "" { "crates/streets/cityloom_streetmodel_builder/tests/importer tests/e2e/fixtures" } else { inputs } }}

# Import the files of data/importer-snapshot again and say what differs (roads, lanes, junctions, the keys of the edits); fails when anything does. `--tolerance-m 0.05` allows positions to be farther apart than 1 cm, `--show 20` shows more of each kind.
importer-check *args:
    cargo run --release -q -p cityloom_streetmodel_builder --example network_parity -- check data/importer-snapshot {{args}}

# Serve the pages at http://127.0.0.1:8137/ (build first). The server answers range requests, as the map's tiles need.
serve:
    cargo run -p cityloom_api

# Install the documentation site's packages (once; `just setup` does not).
setup-docs:
    cd website && npm ci

# Serve the documentation site (website/, English and fr-CA) with live reload at http://localhost:3000/. Run one language with `just docs --locale fr-CA`.
docs *args:
    cd website && npm start -- {{args}}

# Build the documentation site for both languages into website/build; fails on a broken link.
docs-build:
    cd website && npm run build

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
    cargo clean
    rm -rf web/pkg tests/e2e/test-results tests/e2e/playwright-report
