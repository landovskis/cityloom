<img src="web/logo-wordmark.svg" alt="CityLoom" height="56">

# CityLoom

Streetmix at city scale: residents compose and compare whole-city scenarios.
This repository holds three surfaces: a city map (`map.html`), the street cross-section editor (`street.html`) and the intersection editor (`intersection.html`). The home page lists your projects, each tied to one metropolitan area, and an About page (`about.html`) says what CityLoom is for; every page's top bar links the two, and a map is opened from its project; its streets come from OpenStreetMap (read from network tiles that the importer made) and become a city that the map opens the other two surfaces on, a street or junction at a time. What is edited is kept in browser storage.

- `crates/`: every crate. The editor is one crate per feature (a vertical slice), `crates/cityloom_<slice>/`, its code in `src/<slice>/` with its own model, view-model and views; `cityloom_shared`, the kernel they all use; and `cityloom_editor`, the composition root that puts them together and builds the WebAssembly module:
  - `street/`, `junction/`: the editors. `model/` has the editing rules, `vm/` the view-model (with the words said to a screen reader), `view/` the Leptos views and their tests.
  - `map/`: the city map (view-model, the overlay and its projection onto the map, views). `city/`: the city (made from OpenStreetMap), how it is kept in storage (`store.rs`) and the binding a page writes back through (`binding.rs`). `shell/`: the settings menu, sidebars and notes tabs every page shares.
  - `shared/`: what every slice uses: the catalogue and units, the ports a view-model reaches the browser through (`ports.rs`, with test fakes) and their browser side (`platform.rs`), the reactive `core.rs`, the `keeper.rs` that debounces writes, and the helpers views bind with.
- A view-model has no page in it: it owns the model, exposes properties that are ready to show (words, flags, lists) and takes commands, and reaches the browser only through the ports, so it is tested on the host with fakes. A view (Leptos, client-side rendered) binds to those properties and sends commands; it decides nothing. Components are drawn to HTML in tests; `shell/view.rs` binds the markup the pages share and is checked in the browser.
- A slice reaches another only through that slice's model (or `city`'s store and binding, or `shell`'s `Target`), never its view-model or views; `shared` depends on no slice. The compiler and the guards hold this ([Architecture](website/docs/architecture/index.md#crates)).
- `web/`: the pages' markup and a few lines of start-up per page that load the module and call `mount_*`; no logic.
- All catalogue widths, rules and capacity rates are synthetic placeholders.

## Build and run

[`just`](https://just.systems) wraps the common operations (`just` lists them):

```sh
just setup    # once: wasm-bindgen-cli at the version Cargo.toml pins (into .tools), the factory tests gate's cargo-mutants, and the browser tests' dependencies
just build    # the WebAssembly module, into web/pkg
just serve    # http://127.0.0.1:8137/ (cargo run -p cityloom_server)
just db       # a throwaway Postgres in Docker, for the server's tests and the account spec
just test     # cargo test, and a type-check of the wasm-only code
just e2e      # all three tiers of browser tests after a fresh build; arguments run just those specs, e.g. `just e2e tests/street.spec.ts`
just e2e-ui           # one tier alone: UI (no database, no archive)
just e2e-integration  # the real server and a Postgres (`DATABASE_URL`)
just e2e-archive      # the unpacked archive and the delivery specs
just check    # test, then e2e
just format   # rustfmt and Prettier (just format-check only checks)
```

Without `just`: `cargo test --workspace --features cityloom_server/test-provider` (the server's tests need a Postgres: `just db` starts one and prints the `DATABASE_URL` to export; `just test` checks both), `./scripts/build.sh`, `cargo run -p cityloom_server`, and `cargo build -p cityloom_server --features test-provider && ./scripts/pin-server.sh` then `cd tests/e2e && npx playwright test` (the tests start the pinned copy of the server).

The server's tests and the account spec need a Postgres: `just db`, then `export DATABASE_URL=...` as it prints.

A [Bazel](https://bazel.build) build is being set up beside Cargo. `bazel test //crates/...` runs the Rust tests (the server's need the same `DATABASE_URL`). `just` and the checks a pull request must pass still use Cargo. A new crate needs a `BUILD.bazel` and its `Cargo.toml` in the lists of `MODULE.bazel`: `manifests` of the hub `crates` and, if it ships, `members` and `manifests` of the web's or the server's. `.github/workflows/bazel.yml` tries the Bazel build on Linux, started by hand or by a push to an `alex/bazel-*` branch. Run `bazel clean --expunge` before you remove a worktree, because Bazel keeps that worktree's build output outside it.

## End-to-end tests

Playwright drives the built pages in Chromium (`tests/e2e/`). `just e2e` builds first; the Rust server (`cityloom_server`) serves `web/` for the run (range requests included), with the fake sign-in provider and, for the integration tier, a Postgres; the specs are in three tiers (`tests/e2e/tiers.json`), each its own CI job; `E2E_PORT` moves it off port 8137 when something else holds that.

## Continuous integration

`.github/workflows/presubmit.yml` runs on pull requests and `.github/workflows/postsubmit.yml` on pushes to `main`: formatting, the unit tests (with warnings denied), and the browser tests, each through `just`. Presubmit runs only the browser specs a change can affect and checks the version; its final `CI` job passes only if all of its jobs did, and `main` requires that one check, on a branch up to date with it. Postsubmit runs every spec and then deploys. A failed browser run keeps its Playwright report and traces as an artifact. Actions are pinned to a commit, and Dependabot proposes weekly updates for them, the Cargo dependencies and the browser tests' npm packages.

## The Montréal data

One command makes the road tiles below, from the city's config, `cities/montreal.toml`. It first downloads the city's OpenStreetMap extract (Geofabrik's Quebec extract, about 1.2 GB) into `data/` unless it is there already; `just prepare montreal --refresh` downloads a newer one, `just prepare montreal --extract <path>` reads another file instead, and an interrupted download carries on where it stopped when run again:

```sh
brew install osmium-tool   # osmium keeps the roads the tiles are made of
just prepare montreal
```

It also imports them and cuts the network into tiles, and packs the tiles into one archive, `data/montreal.citymodel` (a tar with a SHA-256 index); `just pack montreal` packs them again without running the rest. `just prepare` with no city, or with one that has no file, lists the cities there are and stops before downloading anything.

### Add a city

A city is one file, `cities/<id>.toml`, checked in. `just prepare <id>` reads it; `cities/toronto.toml` is an example. The app offers the city once it is also in the catalogue of `crates/cityloom_shared/src/shared/area.rs`, with its name in both languages, and `.github/workflows/postsubmit.yml` caches and prepares its tiles. Its keys:

- `id`: the file's name, which is also the archive's area name: 1 to 64 lower-case letters, digits and hyphens.
- `extract_url`: the `http://` or `https://` address of the city's OpenStreetMap extract. Its last part, a plain file name ending in `.osm.pbf`, is the extract's name in `data/`. Two cities share an extract only by giving the same address.
- `more_extract_urls`: optional; further extracts, for a city in more than one province. Each is cut to the city's box and the pieces merged.
- `tiles`: the folder of its tiles in `web/data`, `metro-<id>`. Montréal's file has no such key: its folder is `metro`.
- `[grid]`: the tiles, in degrees. `west` and `south` are the south-west corner of tile `0_0`; `tile_width` and `tile_height` the size of a tile's core; `columns` and `rows` the number of tiles, west to east and south to north. The grid must lie on the earth and hold at least one tile.
- `[margin]`: how far a tile reaches past its core, in degrees, `lon` and `lat`. Each must be at least the 400 m an area reaches from its centre, measured at the grid's edge nearest a pole.
- `prebuilt`: `false` for a metropolitan area whose tiles the deploy does not make (a place there has its streets fetched when first asked for); left out, `true`.
- `[listed]`: the rectangle (`west`, `south`, `east`, `north`) in which `just places` lists places, when that is more than the grid; left out, the grid.

Every metropolitan area of Canada has a file, most with `prebuilt = false`.

Each city keeps its own extract, its own work folder, `data/metro-work/<id>`, its own tiles, `web/data/metro-<id>`, and its own archive, `data/<id>.citymodel`. A file that misses a key, has one it does not know or fails a check is refused before anything is downloaded, with the file and the key named. The builder's test `every_city_file_loads` (`cargo test -p cityloom_streetmodel_builder --test city`) loads every file of `cities/`.

## Montréal metro tiles

The roads of the whole Montréal metropolitan area are imported once, and the network is cut into JSON tiles that are served with the pages (1,718 tiles, about 570 MB of JSON, in `web/data/metro`; the server compresses them on the fly), so that
a place there is read from the tile that holds it and cut out of it in the browser.

Toronto (2,240 tiles, about 700 MB, 7.1 GB of memory to import) and Vancouver (755 tiles, about 350 MB) are made the same way, by `just prepare toronto` and `just prepare vancouver`, in `web/data/metro-toronto` and `web/data/metro-vancouver`.

The tiles are not kept in git; `web/data/metro/index.json` is a placeholder that names none, and the command above
overwrites it. Deploy the folders of all three cities with the pages. Without tiles no place opens: a place no tile holds is reported as not covered.
