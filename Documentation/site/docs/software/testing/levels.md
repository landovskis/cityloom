---
title: Levels of tests
sidebar_label: Levels
slug: /testing/levels
---

# Levels of tests

This page describes each level of tests, and the guards. The recipe and the CI job that run each level, where a new
test goes and the root of the editor's paths are in the [overview](index.md).

## Model unit tests

Each model file keeps its tests beside the code, in a `#[cfg(test)] mod tests`: for example the files of
`street/model/`, and `crates/streets/cityloom_streetsmodel/src/cut.rs`, `graph.rs`, `osm.rs`, `importer.rs` and `corridor.rs`. A
model holds no Leptos and no wording. An edit returns `bool`, and a refusal carries a reason, so a test calls the rule
and reads what it returns. `bazel test //crates/cityloom_shell:unit --test_arg=shell::vm` runs one module; a full test name also works.

`crates/streets/cityloom_streetsmodel/src/street/rules.rs` states rules that hold for every street, such as "a piece nobody edited is
still as read however its street is turned", and tries each on 256 streets made at random with `proptest`. The streets
are the same on every run, so a pull request never fails for a street it did not cause.
`bazel test //crates/streets/cityloom_streetsmodel:unit --test_arg=rules --test_env=PROPTEST_CASES=100000 --test_env=PROPTEST_RNG_SEED=1` looks further. A rule that only says that
doing something twice gives the street back is not enough: a step left out passes it. Say what doing it once must do.

## View-model tests

A view-model reaches the browser only through the ports, so its tests run natively against fakes of them, in
`shared/ports.rs`:

- `test_ports()` gives a set of ports with a `RecordingAnnouncer` (what a screen reader was told) and a
  `MemoryStorage`, which the test can read.
- `test_ports_with_time()` adds a `ManualScheduler`: delayed work runs only when the test calls `advance(ms)`.
- Other helpers in the same file add the rest, such as `test_ports_with_fetcher()`, whose `FakeFetcher` keeps each
  request until the test answers it.

The view-models' tests are the `mod tests` of `street/vm/mod.rs`, `junction/vm/mod.rs` and `map/vm/mod.rs`, among
others. The sync is tested the same way against a server in memory: `ServerSim` and `Device` in `sync/testing.rs`, and
`device()` in `across/sync_vm.rs`.

## Component tests

A component test renders a view to HTML on the host, with `shared::testing::html` (`shared/testing.rs`), and reads the
markup. They are in each slice's `tests.rs`: `account`, `archive`, `junction/view`, `map/view`, `presentation`,
`project`, `share`, `shell`, `standards`, `street/view`, `sync` and `timeline`.

The shared controls' component tests are inline, in `crates/cityloom_ui/src/`: the `mod tests` of `radio.rs`,
`stepper.rs` and `section.rs`, with that crate's own `testing::html` (`testing.rs`).
`just test-host cityloom_ui` runs them.

## The wasm32 build check

`just test-wasm` runs `scripts/ci/bazel.sh wasm`: a `bazel build --platforms=//bazel/triples:wasm` of the `web` targets
of the editor, the report's PDF writer and the cycling and transit models, and so of every crate under them. It runs no
test: it type-checks the code under `cfg(target_arch = "wasm32")`, which the host tests do not compile.

## Server tests

The server's tests are in three crates:

- `crates/cityloom_api/tests/`: `api`, `area_api`, `areas`, `auth_flow`, `data_mount`, `providers`, `rotate`,
  `share_api`, `static_files`, `transit_api`, `unavailable` and `work_api`, with their helpers in `tests/support/mod.rs`.
- `crates/cityloom_store/tests/`, the database: `area_db`, `db`, `no_plaintext`, `share_db`, `transit_db`, `transit_facts_db` and `work_db`.
- `crates/cityloom_worker/tests/`, the background jobs: `jobs_db` (the purges against a database), `transit` (when
  the weekly refresh runs) and `facts` (which transit facts are computed, against a fake site and store).

- A test that needs the database is a `#[sqlx::test]`. It gets a fresh database on the Postgres that `DATABASE_URL`
  names. `areas`, `data_mount`, `providers`, `static_files`, `unavailable`, `facts` and `transit` have none.
- `TestApp` (in `tests/support/mod.rs`) is the server's router over a `PgRepo` with fixed test keys and a fixed clock.
  Its `Browser` keeps cookies in front of the router, and `sign_in` signs it in through the fake provider.
- `api`, `area_api`, `auth_flow`, `providers`, `rotate`, `share_api`, `transit_api` and `work_api` need the server's
  `test-provider` feature. `just test-host` turns it on whenever the server is tested.

`just test-host` refuses to run without `DATABASE_URL`, whichever crates it tests.

## `cityloom_streetmodel_builder` and `cityloom_streetsmodel` tests

`crates/streets/cityloom_streetmodel_builder/tests/` holds the pipeline's tests (`archive`, `city`, `commands`, `ctrl_c`, `download`,
`places`, `prepare`, `progress`, `replication` and `tiles`) and the importer's, which are one test crate, `tests/importer/`:
`import.rs`, `real_city.rs`, `signs.rs`, `sources.rs` and `projection.rs`, with small OpenStreetMap extracts such as `boulevard.osm` and `split_block.osm`.
`cityloom_streetsmodel`'s tests are inline (see [Model unit tests](#model-unit-tests)). `cityloom_streetsmodel::IMPORTER_VERSION` is
raised whenever the importer's output changes for the same data.

### Comparing the importer with itself

The importer's tests check chosen cases. To know that a change leaves everything the importer makes as it was, such as a
part of it rewritten, compare whole networks. Before the change:

```sh
just importer-snapshot
```

It keeps the repository's OpenStreetMap extracts, and the networks the importer makes of them, in
`data/importer-snapshot`. Give it files or folders to keep others. After the change:

```sh
just importer-check
```

It imports the same files again and fails when anything differs: a road, a lane, a junction, a source, the place on
the earth, or a key that edits are kept under. Positions, lengths and widths may differ by 1 cm (`--tolerance-m`
changes this). The code is in `crates/streets/cityloom_streetmodel_builder/examples/network_parity/`; its own tests run with the
builder's, but no CI job makes the comparison.

## Report and PDF tests

- `cityloom_report` has its tests inline, in `crates/reporting/cityloom_report/src/lib.rs`.
- `crates/reporting/formats/pdf/tests/pdf.rs` writes PDFs with `write_pdf` and reads them back with lopdf.
- The editor's tests write the report through the PDF writer: `cityloom_report_pdf` is one of the editor's
  dev-dependencies, so it stays out of the editor's own build. `scripts/build.sh` fails if the editor's JavaScript
  exports `report_pdf`.
- In the browser, `tests/e2e/tests/report.spec.ts` reads the PDF a page makes with `pdfjs-dist`.

## Browser tests

The browser tests are Playwright specs, `tests/e2e/tests/*.spec.ts`, run against the site Bazel builds (`//:site`) and a server built with
the fake provider. `tests/e2e/tiers.json` gives each spec exactly one tier, and each tier is a Bazel test target
(`//tests/e2e:ui`, `:integration`, `:e2e`):

- **UI** (35 specs): one page, the network stubbed, the static server only; no database, no archive. `just e2e-ui`.
- **Integration**: `account-server`, `share` and `sync`, against the real server and a Postgres (`DATABASE_URL`).
  `just e2e-integration`.
- **E2E**: `archive`, `delivery` and `serve`, over a server that unpacks the packed archive, and the real server's
  delivery of the site. `just e2e-archive`.
- **`archive_also`**: `map` and `street` are UI specs that the E2E tier runs again over the unpacked archive.

`tests/e2e/playwright.config.ts` makes one Playwright project per tier, and throws when a spec is in no tier or in two. With
`E2E_ARCHIVE=1` only the E2E project runs, with the `archive_also` specs added. Every project is Desktop Chrome at 1440
by 900. In CI a failed test is retried once, `test.only` fails the run, and two workers run. The server is Bazel's
build with the fake provider, started with `FAKE_PROVIDER=1` and fixed test keys on a free port; no run reuses a server.

A tier's target holds all it needs: the site, the server, the fixtures made into network tiles
(`//tests/e2e:fixtures`), a pinned headless Chromium and the npm packages. Bazel does not run a tier again when none of
that has changed. The targets are `manual` (`bazel test //...` leaves them out) and `exclusive` (one runs at a time).
`just e2e` runs the three; given specs, it runs those, each in its tier: `just e2e tests/street.spec.ts`. Reports and
traces are in `bazel-testlogs/tests/e2e/<tier>/test.outputs`. `just e2e-debug tests/street.spec.ts` shows one spec in a
browser window (`just setup` once).

## The guards

The guards are tests about the code itself. They run with the host tests.

- **`i18n_guard.rs`** fails on wording in the files of its `MIGRATED` list (`LEFT_OUT` names the few left out, each
  with its reason), on a message id used that is not in both languages, on a file of a translated slice in neither
  list, and on a dead entry of `ALLOWED_LITERALS` or `NOT_MESSAGE_IDS`.
- **`dependency_guard.rs`** fails on a use of another slice that its `ALLOWED` table does not allow, on a break of a
  layer or library rule that its `EXCEPTIONS` table does not let pass, on an entry that nothing uses or that has no
  reason, and on a folder of an editor crate's `src/` that is not in `SLICES`. Test code is exempt.
- **`figures_guard.rs`** fails when a figure recorded as verified against its document (`shared::sources::FIGURES`) has
  another value in CityLoom, and on a figure of the table that no slice gives a value for.
- **`layout_guard.rs`** keeps the files of `street/`, `junction/` and `map/` in `model/`, `vm/` and `view/`: their
  roots hold only `mod.rs`, `CLAUDE.md` and `i18n/`. It also lets `editor/cityloom_editor/src/` hold no folder but `across/`.
- **`ui_guard.rs`** fails when a slice draws its own radio group, stepper or headed section of the details instead of
  `cityloom_ui`'s, or its own question, tabs or scrolling table instead of the design system's.
- **`atlas_contract.rs`** holds the Atlas table (`shared::atlas::MEASURES`) as a contract: every measure it lists is
  built, nothing else is, and every measure is named in both languages.
- **`shared/contrast.rs`** measures the colour tokens of the CSS against WCAG 1.4.3 (text) and 1.4.11 (the rest).
- **`no_plaintext.rs`** (in the server's tests) reads every column of `users`, `identities`, `sessions`, `work` and
  `shares` as raw bytes and finds nothing the person signed in with.

The first six are `#[cfg(test)]` modules of `cityloom_editor`; `contrast.rs` is in `cityloom_shared`.

Which crate may depend on which is not a test of the code but a rule of the build: `bazel/slices.bzl`, which fails the
loading of a package whose `BUILD.bazel` names a dependency that its `DEPENDS` table does not list, or that goes against
the order of the slices, and which keeps `testing` libraries out of what is shipped. `bazel/slices_test.bzl` holds those
rules, and `just test-host` runs it.
