---
title: Project layout
slug: /project-layout
---

# Project layout

This page says where things are in the repository. [Architecture](architecture/index.md) explains how the code inside them
fits together.

## The top level

| Folder                | What it holds                                                                                                                                                                                                                                                                    |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/`             | Every Rust crate (see [The crates](#the-crates)), each with a `BUILD.bazel`.                                                                                                                                                                                                     |
| `bazel/`              | How a crate is built (`crate.bzl`), which crate may depend on which (`slices.bzl`) and the platforms Bazel builds for.                                                                                                                                                           |
| `third_party/`        | The third-party crates, `crates.MODULE.bazel`, and the lock files that pin them.                                                                                                                                                                                                 |
| `cities/`             | One configuration file per city that `just prepare <city>` can prepare, `cities/<id>.toml`, one for each metropolitan area of Canada: its OpenStreetMap extract's address, its grid of tiles, their margin and whether the deploy builds it.                                     |
| `regions/`            | One configuration file per region whose places `just places <region>` can make, `regions/<id>.toml`: the provinces it reads and the address of each one's OpenStreetMap extract.                                                                                                 |
| `web/`                | What the server sends to the browser: the pages, their start-up scripts, stylesheets, fonts and icons (see [`web/`](#web)).                                                                                                                                                      |
| `tests/e2e/`          | The Playwright browser tests: the specs in `tests/`, small OpenStreetMap extracts in `fixtures/`, and `tiers.json`, which puts each spec in one tier (UI, integration or E2E).                                                                                                   |
| `scripts/`            | The shell and Node scripts the `justfile` and CI run: building, deploying and checking the version. `scripts/ci/` holds CI's change selector and its rules (`spec-map.json`).                                                                                                    |
| `Documentation/site/` | This documentation (Docusaurus). The English pages are in `Documentation/site/docs/`, the French ones in `Documentation/site/i18n/fr-CA/docusaurus-plugin-content-docs/current/`, each split into `user-guide/` and `software/`.                                                 |
| `Documentation/`      | Working documents that are not on this site: the French glossary (`glossary-fr-ca.md`) and the design specs and implementation plans in `superpowers/`. The data model is drawn on this site: [Data model: streets and junctions](architecture/data-model-streets-junctions.md). |
| `deploy/`             | The Dockerfiles of the images that `just deploy` uploads to Railway, the server's and the worker's, and the worker's Railway settings. Nothing is compiled in them.                                                                                                              |
| `.github/`            | The CI workflows, the issue forms, the labels (`labels.yml`), the rules that turn issue answers into labels, Dependabot's settings (actions and npm packages).                                                                                                                   |
| `.claude/`            | The agents used by Claude Code, such as the ones that merge pull requests and watch their deploys.                                                                                                                                                                               |

The files at the top level:

- `MODULE.bazel` and `MODULE.bazel.lock`: the Rust release, the rules and the tools that Bazel fetches. `BUILD.bazel`,
  `.bazelrc` and `.bazelversion`: the files at the root that tests read, the build's flags and the Bazel release.
- `version.bzl`: the product's version.
- `renovate.json`: Renovate's settings (the Bazel modules and the Rust crates).
- `justfile`: every task; run `just` to list them.
- `package.json`: what the pages load from npm at run time (MapLibre), copied into `web/vendor/` by the build.
- `.env.example`: every variable the server reads, with how to make each key.
- `README.md`, and `CLAUDE.md` with one more in most folders: notes for people and coding agents working in that part of
  the code.
- `DESIGN.md`, `PRODUCT.md` and `.impeccable/`: the design system and the product brief that the design tools read.
- `rustfmt.toml`, `.prettierrc.json` and `.prettierignore`: the formatting rules (`just format`).
- `sonar-project.properties`: SonarCloud's settings.

### Made by the tools, not kept in git

| Path                                      | Made by                   | What it is                                                                                                                                                                         |
| ----------------------------------------- | ------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `bazel-*`                                 | `bazel`                   | Links to Bazel's outputs, which are kept outside the checkout.                                                                                                                     |
| `target/`                                 | `just sonar-reports`      | SonarCloud's reports.                                                                                                                                                              |
| `web/pkg/`                                | `just build`              | The WebAssembly modules and their JavaScript glue.                                                                                                                                 |
| `web/vendor/`                             | `just build`              | MapLibre's script, worker and stylesheet, from the npm package Bazel fetches.                                                                                                      |
| `web/data/metro/`, `web/data/metro-<id>/` | `just prepare <city>`     | The network tiles (`<x>_<y>.json`) of Montréal, and of each other city, with their `index.json`.                                                                                   |
| `data/`                                   | `just prepare <city>`     | Each city's extract, its osmium work files in `metro-work/<id>/`, and its packed area archive, `<id>.citymodel` (Montréal's: Geofabrik's Quebec extract and `montreal.citymodel`). |
| `data/metro-areas/`                       | `just places metro-areas` | The list of places of Canada's metropolitan areas, `places.json`, and each place's roads in `cuts/`, which the server imports from and the deploy ships.                           |
| `Documentation/site/build/`               | `just docs-build`         | This site, built.                                                                                                                                                                  |

## The crates

The crates are in `crates/`. Some are grouped in folders of their own: the city's in `crates/city/`, the cycling plugin and its data crates in `crates/cycling/`, the editor, shell and shared controls in `crates/editor/`, the map crates in `crates/map/`,
the presentation and its screen in `crates/presentation/`, the projects, place search, timeline, archive and sharing crates in `crates/projects/`, the report's in `crates/reporting/` (the PDF writer,
`cityloom_report_pdf`, in `crates/reporting/formats/pdf/`), the restriction crates in `crates/restrictions/`, the API and worker in `crates/server/`, the design standards' in `crates/standards/`, the street and junction crates and their presentation extensions in
`crates/streets/`, the sync's in `crates/util/storage/` and the transit plugin and its data crates in `crates/transit/`. Those that run in the browser are built to WebAssembly.

| Crate                           | Runs in                   | What it is                                                                                                                                                                                                                                                                 |
| ------------------------------- | ------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `cityloom_editor`               | The browser               | The editor's composition root: it puts the features together into the WebAssembly module every page loads, and holds the guards. `version.bzl` holds the product's version, which the batch that merges a change to the app raises.                                        |
| `cityloom_<slice>`              | The browser               | One crate per feature of the editor: its logic and views (see [The editor's crates and folders](#the-editors-crates-and-folders)).                                                                                                                                         |
| `cityloom_util_ports_model`     | The browser and server    | Service contracts, storage, project identifiers and test fakes.                                                                                                                                                                                                            |
| `cityloom_util_text_model`      | The browser and server    | Catalogue, translations, units and dates.                                                                                                                                                                                                                                  |
| `cityloom_util_place_model`     | The browser and server    | Areas, tile indexes and street provenance.                                                                                                                                                                                                                                 |
| `cityloom_util_draw_model`      | The browser and server    | Diagrams, SVG, report figures and contrast checks.                                                                                                                                                                                                                         |
| `cityloom_util_design_model`    | The browser and server    | Scenarios, goals, claims, transit facts and rule sources.                                                                                                                                                                                                                  |
| `cityloom_util_browser`         | The browser               | Browser adapters, offline storage and live announcements.                                                                                                                                                                                                                  |
| `cityloom_util_view`            | The browser               | Reactive state, input binding, focus and controls.                                                                                                                                                                                                                         |
| `cityloom_util_design`          | The browser               | Shared panels for scenarios, comparisons, goals and claims.                                                                                                                                                                                                                |
| `cityloom_i18n`                 | The browser               | The translation engine in `crates/util/`: the locale, messages looked up in English and Canadian French, and their typesetting. No words.                                                                                                                                  |
| `cityloom_plugin`               | The browser               | What a plugin of the editor is: its id, category, words. It depends on no other crate.                                                                                                                                                                                     |
| `cityloom_page_plugin`          | The browser               | The contract of a page plugin: its page’s file.                                                                                                                                                                                                                            |
| `cityloom_map_plugin`           | The browser and server    | The map plugin contract, including the shared network index and findings.                                                                                                                                                                                                  |
| `cityloom_street_map`           | The browser and server    | The Streets page and checks for emergency access, crossings, lane counts and walking routes (`crates/streets/`).                                                                                                                                                           |
| `cityloom_transit_map`          | The browser and server    | The Transit page and checks for transit lanes, routes and stops (`crates/transit/`).                                                                                                                                                                                       |
| `cityloom_cycling_map`          | The browser and server    | The Cycling page and checks for disconnected cycling links and bike lanes that end at a node (`crates/cycling/`).                                                                                                                                                          |
| `cityloom_registry`             | The browser               | The list of the plugins and what each provides, written by the build from `bazel/slices.bzl`; no sources of its own (`crates/editor/registry/`).                                                                                                                           |
| `cityloom_ui`                   | The browser               | The controls the editor's pages share: the radio group, the stepper and its number field, and the section of the details. It holds no wording and uses no other crate of the repository.                                                                                   |
| `cityloom_streetsmodel`         | Browser, builder, server  | The plain street network that `cityloom_streetmodel_builder` produces and the editor reads (serde only).                                                                                                                                                                   |
| `cityloom_report`               | The browser               | The design-review report as plain data (serde only). The editor fills it and hands it to the PDF writer.                                                                                                                                                                   |
| `cityloom_report_pdf`           | The browser               | The PDF writer. It is a module of its own, `web/pkg/cityloom_report_pdf*`, that `web/report.js` loads the first time a report is asked for, so its large dependency (krilla) stays out of the editor's module. The build fails if the editor links it.                     |
| `cityloom_api`                  | The server                | The server: it sends `web/`, signs people in and keeps accounts and stored work in Postgres. `tests/` holds its integration tests.                                                                                                                                         |
| `cityloom_storage`              | The browser and server    | In `crates/util/storage/`, the sync model and view-model live in `src/sync/`. The server and worker use `src/store/` for the database, encryption and storage rules. The schema is in `migrations/`.                                                                       |
| `cityloom_worker`               | The server                | The background jobs, a program of its own: the weekly fetch of the transit feeds and the daily purges.                                                                                                                                                                     |
| `cityloom_streetmodel_builder`  | A developer's machine, CI | The data preparation behind `just prepare` and `just pack`: it downloads the extract, imports it once (`src/importer/`), cuts the network into tiles and packs them into a `.citymodel` archive (`src/archive/`), which the server unpacks. It lives in `crates/streets/`. |
| `cityloom_cyclemodel`           | The server                | The cycling data as it is kept (`crates/cycling/`). Empty so far.                                                                                                                                                                                                          |
| `cityloom_cyclemodel_builder`   | The server                | Makes the cycling data (`crates/cycling/`). Empty so far.                                                                                                                                                                                                                  |
| `cityloom_transitmodel`         | The browser and server    | Transit data (`crates/transit/`): feeds, versions, retention and networks. It also builds routes for network checks and calculates bus frequencies for the map.                                                                                                            |
| `cityloom_transitmodel_builder` | The server                | Makes the transit data (`crates/transit/`): each feed's latest version from Transitland, the file from the agency, the list in `cityloom_transitmodel`'s `transit_feeds.json`. Also transforms a GTFS feed into the transit network.                                       |

## The editor's crates and folders

The editor has one crate per feature (a slice), `cityloom_<slice>`, whose code is in the folder of the slice,
`crates/…/cityloom_<slice>/src/<slice>/` (in its group's folder, if it has one); `sync/` is in `crates/util/storage/src/sync/`, utility modules are in `crates/util/`, and `across/` in `cityloom_editor`.
[Architecture](architecture/index.md#crates) says which may depend on which.

| Folder          | What it holds                                                                                                                   |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| `street/`       | The street editor.                                                                                                              |
| `junction/`     | The junction editor, with its geometry, its 2.5D drawing (`iso/`), stops and signals.                                           |
| `transit/`      | The transit plugin: the area’s transit facts and the words of its map page.                                                     |
| `cycling/`      | The cycling plugin and the words of its map page.                                                                               |
| `map/`          | The city map drawn by MapLibre, the Area rules panel and the Network checks.                                                    |
| `shell/`        | What every page shares: the menu, the language switch, shortcuts and the Sign in menu.                                          |
| `account/`      | The Account page.                                                                                                               |
| `city/`         | The city: its layout, storage, projection onto the earth, the edits document, and the import of a network.                      |
| `place/`        | Where a city comes from: place search, and fetching an area's streets.                                                          |
| `presentation/` | Presentation mode: a project's presentation and its panel on the map.                                                           |
| `restriction/`  | The rules declared over an area of the map.                                                                                     |
| `project/`      | The projects: the list on the home page and which project a page is opened in.                                                  |
| `standards/`    | Project-specific design standards: local thresholds that the street, junction and map checks use in place of the built-in ones. |
| `timeline/`     | The design timeline: named milestones of a project's work.                                                                      |
| `sync/`         | Keeps a signed-in person's work on the server, when they chose it, and merges it between devices.                               |
| `archive/`      | The design archive: export and import of a person's work as one file.                                                           |
| `share/`        | Sharing a project by a link.                                                                                                    |
| `across/`       | Tests only: those of a lower slice that need a later one, or what `cityloom_editor`'s `lib.rs` puts together.                   |
| `crates/util/`  | Shared utilities for catalogue, units, ports, translations, test helpers. They depend on no slice.                              |

Inside an editing slice, `model.rs` holds the rules, `vm.rs` the view-model, `text.rs` the words for a screen reader,
`tests.rs` the tests and `i18n/en.ftl` and `i18n/fr.ftl` the messages; the views sit beside them. In the three largest
slices, `street/`, `junction/` and `map/`, each layer has a folder of its own: `model/`, `vm/` and `view/` (with
`model/mod.rs`, `vm/mod.rs` and `view/mod.rs` in place of `model.rs`, `vm.rs` and `view.rs`, and the tests in
`view/tests.rs`); only `mod.rs`, `i18n/` and `CLAUDE.md` stay at the slice's root. Besides `across/`,
`crates/editor/cityloom_editor/src/` holds:

- `lib.rs`: the entry points the pages call (`mount_*`) and the registry of every slice's messages.
- `guard_sources.rs`: what the guards read, the files of every editor crate.
- `layer_guard.rs` checks layers within each slice, browser access, crate roots and version reads.
- `figures_guard.rs`: a test that fails when a figure verified against its document has another value in CityLoom.
- `i18n_guard.rs`: a test that fails when a translated file holds wording of its own instead of a message.
- `layout_guard.rs`: a test that fails when a file is left at the root of `street/`, `junction/` or `map/` instead of in
  one of its layers, or when `editor/cityloom_editor/src/` holds a folder other than `across/`.
- `ui_guard.rs`: a test that fails when a slice draws its own radio group, stepper or headed section of the details
  instead of `cityloom_ui`'s, or its own question, tabs or scrolling table instead of the design system's.
- `atlas_contract.rs`: a test that keeps what is built and the Atlas table's list of measures in step.

## `web/`

The server sends these files. A page loads its script and stylesheets from `v/<build>/`, an address tied to the build,
so a browser never mixes files from two deploys.

| Page                | Script        | What it is                                                              |
| ------------------- | ------------- | ----------------------------------------------------------------------- |
| `index.html`        | `home.js`     | Home: the person's projects.                                            |
| `about.html`        | `about.js`    | What CityLoom is for.                                                   |
| `map.html`          | `map.js`      | The city map. `mapcanvas.js` is the adapter that owns the MapLibre map. |
| `street.html`       | `app.js`      | The street editor.                                                      |
| `intersection.html` | `junction.js` | The junction editor.                                                    |
| `account.html`      | `account.js`  | The Account page.                                                       |
| `timeline.html`     | `timeline.js` | The design timeline.                                                    |
| `compare.html`      | `compare.js`  | Two designs of a street or junction side by side.                       |
| `credits.html`      |               | The credits, in English only.                                           |

The page scripts are start-up glue: they load the WebAssembly module and call its `mount_*` function. The other files:

- `boot.js`: the message shown when a page's code cannot be loaded or started. It and `sw.js` are the scripts outside
  `v/<build>/`.
- `sw.js`: the offline worker, which answers from a presentation's offline copy when the network fails.
- `city.js`: reads which place a page was opened for from its address (`?street=7`, `?junction=3`).
- `report.js`: loads the PDF writer and its fonts the first time a report is asked for.
- `design-system/`: what the pages load of the [design system](https://github.com/landovskis/design-system), vendored at the release `design_system_cityloom` pins in `third_party/crates.MODULE.bazel`: `forge.css` (the shared site header, loader, buttons, form fields, notices, empty states, questions, tabs, switches, folds, lists, status tags, scrolling tables, menus and copy button), `cityloom.css` and `cityloom-editor.css` (the CityLoom brand: the colour tokens, light and dark, the shadows, radii and layout sizes) and `fonts/` (Overpass and Overpass Mono, with their licences). Every page sets `data-brand="cityloom"` on `<html>` and loads `fonts/cityloom.css`, `forge.css` and `cityloom.css`, in that order, before `app.css`; the street, junction and comparison pages load `cityloom-editor.css` (the editors' own tokens) between `app.css` and `editor.css`. To move to another release, change the tag there, run `just repin` and copy them from its `styles/` folder.
- `app.css` (every page), `editor.css` (the street and junction editors), `home.css` (home and About), and
  `about.css`, `account.css`, `compare.css` and `timeline.css` for their pages. The map page uses MapLibre's stylesheet from
  `vendor/`.
- `fonts/`: the Noto Sans fonts the PDF report embeds. `glyphs/`: the map's label glyphs. `licenses/`: the licences of
  what is shipped from others.
- The logo, icons and `favicon.svg`.
