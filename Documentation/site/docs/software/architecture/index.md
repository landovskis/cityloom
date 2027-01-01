---
title: Architecture
sidebar_label: Overview
slug: /architecture
---

# Architecture

This page is the overview of how CityLoom's code fits together. The Architecture section of the sidebar will hold more
pages beside it. A path that starts with a slice's folder (`street/…`) is in that slice's crate,
`crates/…/cityloom_<slice>/src/<slice>/`; `sync/…` is in `crates/util/storage/src/sync/`; utility modules are in `crates/util/`; `lib.rs`, the guards
and `across/` are in `crates/editor/cityloom_editor/src/`. Where a slice has a model crate (see [Model crates](#model-crates)),
its `model/`, `draw/` and `i18n/` are in `crates/…/cityloom_<slice>_model/src/<slice>/`.

[C4 diagrams](c4.md) draw the whole system: its context, containers, components and deployment.

## Vertical slices

The code is organised by feature, one crate per slice, not by layer (see [Crates](#crates)). New code goes in the slice
that owns the feature.

| Slice                    | What it holds                                                                                                                                                                                                                                                                                                                                          |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `account/`               | The Account page: linked sign-ins, where the work is kept, deleting the account.                                                                                                                                                                                                                                                                       |
| `archive/`               | The design archive: export and import of a project's edits, area rules and presentation, photos included, as one file.                                                                                                                                                                                                                                 |
| `city/`                  | The city: its layout, its storage, its projection onto the earth, the edits document and the import of a network.                                                                                                                                                                                                                                      |
| `junction/`              | The junction editor, with its geometry, its 2.5D drawing, stops and signals, and its half of the comparison page.                                                                                                                                                                                                                                      |
| `map/`                   | The city map drawn by MapLibre, the Area rules panel, the network checks, what the design review report is made from, and the About page's city.                                                                                                                                                                                                       |
| `place/`                 | Where a city comes from: the places a project can be made in and their search, the tile index, and getting and cutting out the roads of the place a project opens on, from the tiles or from the server.                                                                                                                                               |
| `presentation/`          | Presentation mode: the project's presentation (its words, places and photos), its storage and its panel on the map.                                                                                                                                                                                                                                    |
| `presentation_street/`   | A plugin of the presentation: what a street's step shows.                                                                                                                                                                                                                                                                                              |
| `presentation_junction/` | A plugin of the presentation: what a junction's step shows.                                                                                                                                                                                                                                                                                            |
| `presentation_screen/`   | A plugin of the presentation: full screen on `present.html`, and keeping it to run offline.                                                                                                                                                                                                                                                            |
| `reporting/`             | The reporting plugin: the design review report of a map.                                                                                                                                                                                                                                                                                               |
| `project/`               | The projects: the list on the home page, which project a page is opened in (`context.rs`), the copies of shared designs (`copies.rs`), the move of the work from before projects (`migrate.rs`) and getting a page’s roads before it opens the city (`loading.rs`).                                                                                    |
| `restriction/`           | The rules declared over an area of the map.                                                                                                                                                                                                                                                                                                            |
| `share/`                 | Sharing a project by a link: the share format, the share page (making a project's links, opening one) and its calls to the server.                                                                                                                                                                                                                     |
| `crates/util/`           | Shared utilities for catalogue, units, ports, a city’s area and the metropolitan areas (`area.rs`), translations, `Said`, the comparison page's frame (`compare.rs`, `compare_view.rs`), a place's scenarios (`scenarios.rs`), a project's storage (`scoped.rs`) and the disabled controls of a read-only page (`locked.rs`). They depend on no slice. |
| `across/`                | Tests only: those of a lower slice that need a later one, or what `lib.rs` puts together.                                                                                                                                                                                                                                                              |
| `shell/`                 | What every page shares: the settings menu, the details and notes panels, the language switch, the Sign in menu (`session.rs`), the header's Share menu (`share.rs`) and making a copy of a shared design one of the person's projects.                                                                                                                 |
| `standards/`             | Standards profiles: local thresholds that the street, junction and map checks and the report read in place of the built-in ones.                                                                                                                                                                                                                       |
| `standard_qc_mtq/`       | A standard plugin: the Québec (MTQ) design standard.                                                                                                                                                                                                                                                                                                   |
| `standard_qc_mtl/`       | A standard plugin: the Montréal design standard.                                                                                                                                                                                                                                                                                                       |
| `street/`                | The street editor, and its half of the comparison page.                                                                                                                                                                                                                                                                                                |
| `sync/`                  | Keeps a signed-in person's work on the server, when they chose it, and merges it between devices.                                                                                                                                                                                                                                                      |
| `timeline/`              | A project's milestones and their page, `timeline.html`.                                                                                                                                                                                                                                                                                                |
| `transit/`               | The buses of a project’s area: the worker’s facts for each street and junction (routes, frequencies, travel times, stops) joined to the area’s own roads. Also the transit plugin and the words of `transit.html`.                                                                                                                                     |
| `cycling/`               | The cycling plugin and the words of `cycling.html`.                                                                                                                                                                                                                                                                                                    |

A slice may use another slice's `model`, the modules open to every slice (`city::store`,
`city::projection`, `city::edits`, `restriction::store` and `sync::hub`) and
the utility crates. Keep view-models, views and text private. Expose the specific interfaces other slices need.
The utility crates use no slice.
`lib.rs` is the composition root: it may use any slice, and a page made of several slices is put together there (see
[Pages and entry points](#pages-and-entry-points)).

To add a dependency, list the provider under the consuming slice in `DEPENDS` in `bazel/slices.bzl`.
Give the reason and add the target to the consumer's `BUILD.bazel`. The provider must come earlier
in `ORDER` and satisfy the plugin rules. If a lower slice needs behaviour from a higher one, define
a port in the lower slice and supply it in the composition root.

For example, `sync::model` uses
no other slice, only the utility crates and the sync's own hub; the stores and the editors use it (`Id`, `Kind`, `Change`,
`Origin`, `Report`, `mark`). The sync itself uses no
slice: it reads and writes each kind of record through a port (`sync::source`), which the slice that keeps the records
implements in its `records.rs`; `lib.rs` puts the sources together. The street, junction, city and map slices use
`standards::model`.

## Crates

Each slice is a crate, `cityloom_<slice>`, whose code is in `crates/…/cityloom_<slice>/src/<slice>/`. Each slice imports the utility crates it needs from `crates/util/`. `cityloom_editor`, the composition root, is over all of them: it is the only one that
builds the editor's WebAssembly module, and it holds `lib.rs`, the guards, the tests of `across/` and the product's
version. `EDITOR_CRATES` in `bazel/slices.bzl` names these crates.

The slices are in an order, and a crate depends only on those before it: `sync`, `standards`, `standard_qc_mtq`, `standard_qc_mtl`, `shell`, `street`,
`junction`, `cycling`, `city`, `restriction`, `timeline`, `place`, `transit`, `project`, `archive`, `share`, `account`,
`map`, `presentation`, `presentation_junction`, `presentation_screen`, `presentation_street`, `reporting`.

Three things hold the boundaries:

- The compiler refuses a cycle between crates, and a use of what another crate keeps private. A slice's `vm` and `view`
  are private to its crate; what other crates need of them is re-exported by name.
- [`bazel/slices.bzl`](https://github.com/alandovskis/cityloom/blob/main/bazel/slices.bzl) turns
  `DEPENDS` into target visibility. Bazel rejects an unauthorized consumer during analysis, including
  a test in that package. A model package gets access only to other models among the editor libraries.
- [`layer_guard.rs`](https://github.com/alandovskis/cityloom/blob/main/crates/editor/cityloom_editor/src/layer_guard.rs)
  checks the layers within a slice. Bazel visibility applies to packages, so Rust privacy and review
  govern which items a consumer may use inside a visible library.

A test of a crate above may need what a slice keeps private. Each slice therefore has a `testing` library, built with
the `testing` feature, which makes its `vm`, its `view` and its test helpers visible. Only tests and other `testing`
libraries may depend on it: the crate rules refuse it in what is shipped. [Testing one feature crate](../testing/index.md#testing-one-feature-crate) says where such tests are.

The dependencies between the slices' crates, named here without `cityloom_` (an arrow reads "depends on"). One that
follows from others is not drawn, and every one of them may also depend on the utility crates:

```mermaid
flowchart LR
  standards --> sync
  standard_qc_mtq --> standards
  standard_qc_mtl --> standards
  shell --> sync
  street --> shell
  street --> standards
  junction --> street
  city --> junction
  restriction --> city
  presentation --> project
  presentation_street --> presentation
  presentation_junction --> presentation
  presentation_screen --> presentation
  place --> city
  transit --> city
  timeline --> restriction
  project --> place
  project --> timeline
  archive --> project
  share --> archive
  account --> archive
  map --> project
  reporting --> map
```

### Model crates

The server builds the design review report, so what the report reads compiles without a browser. A slice it needs is
split in two: `cityloom_<slice>_model` holds its model, its words and its pure renderers, and `cityloom_<slice>` its
view-model and views, re-exporting the model crate's modules under the same paths. `standards`, `street`, `junction`, `city`, `restriction`, `map` and `reporting` have one. A model crate names no Leptos,
no `web_sys` and no other browser crate (`bazel/slices.bzl` refuses the dependency), and depends on no slice's view
crate. Its `draw/` folder holds renderers: they use the model and the utility crates, and the model does not use them.
`cityloom_reporting_model` builds a report from the documents a browser keeps (`reporting/from_documents.rs`); a test
holds it to the report the map gives.

In `crates/util/storage/`, the `model` target supplies `cityloom_storage_model` and the `web` target re-exports its sync modules under `cityloom_storage::sync`. The `store` and `server` targets build the Postgres store for the API and worker.

### Plugins

A plugin is a feature the core is not to know by name. Each implements the `Plugin` trait (from `cityloom_plugin`: its
id, kind and words). The build lists them: `bazel/registry.bzl` writes the crate `cityloom_registry` from `PLUGINS` and
`PLUGIN_PLACES` of `bazel/slices.bzl`, so a new plugin needs no list in `cityloom_editor`, and the editor stays one
WebAssembly module. The editor reads them through a `PluginRegistry`, which holds them in order and refuses a second plugin of
an id.

Each plugin type has its contract in a library of its own, in `crates/editor/plugins/`. A page plugin
(`PagePlugin`, from `cityloom_page_plugin`) has a page: a file in `web/`. A map plugin (`MapPlugin`, from
`cityloom_map_plugin`) declares a page, its goals, checks, title and whether it has "Does it work?". It also runs its
checks on the shared network index. The registry pairs each travel plugin with its map plugin. The Streets page
(`map.html`) uses `cityloom_street_map`, Transit uses `cityloom_transit_map` and Cycling uses `cityloom_cycling_map`.
The map and the server report run all three sets of checks in the same order. Each page displays the checks its plugin lists.
`cityloom_editor` lists the page plugins, which only the tests read.

There are four kinds:

| Kind      | Plugins                                                               | May depend on                                     |
| --------- | --------------------------------------------------------------------- | ------------------------------------------------- |
| Travel    | `street` and `junction` (streets), `transit`, `cycling`               | the core, and plugins of its own category         |
| Output    | `presentation`, `reporting`                                           | the core and any travel plugin                    |
| Extension | `presentation_street`, `presentation_junction`, `presentation_screen` | what its host may, and its host, the presentation |
| Standard  | `standard_qc_mtq`, `standard_qc_mtl`                                  | the core                                          |

`bazel/slices.bzl` holds the rules. Nothing but `cityloom_editor` depends on a standard, on an extension, its host included, or on an
output plugin (but for its extensions), and a crate that is not a plugin, the core, depends on no plugin. The core does
not meet the last one for travel plugins yet: `CORE_STILL_USES` lists the pairs still to be removed, and it only shrinks.

The core reaches an output plugin through ports it declares and what `cityloom_editor` hands it: the map lends the report
what it has worked out (`map::model::report_input`) and shows the presentation's panel through `PresentationPanel`; a
project, its copies and its archives carry a presentation through `project::model::TravellingDocument`. The presentation
has two ports of its own, which its extensions implement: a step (`presentation::step::StepKind`: what a kind of place
shows) and a format (`presentation::format::Format`: how the presentation is delivered).

A standard plugin is one design standard: a `standards::shipped::Shipped` with the figures it sets apart from the
built-in ones, each with where it was checked, the provinces where a new project starts on it, and its name. The
`standards` slice holds none: `cityloom_editor` registers them as the module loads. The built-in figures are not a
standard, and stay in the slice.

## Layers inside a slice

A slice holds, as it needs them, these layers:

- The model: the editing rules and pure computation over the domain, with no Leptos and no wording. In the street and
  junction slices it has no DOM, no signals and no I/O. An edit returns a `bool`, and a refusal carries a reason.
- The view-model: it exposes presentation-ready reactive getters and takes commands. It reaches the browser only
  through the [ports](#ports).
- The views: Leptos views that bind to a view-model and forward events. They decide nothing.

In the three largest slices, `street/`, `junction/` and `map/`, each layer is a folder: `model/`, `vm/` and `view/`.
Only `mod.rs` (the entry points), `i18n/` and `CLAUDE.md` stay at the slice's root; `layout_guard.rs` fails otherwise.
In the street and junction slices, `vm/` also holds the words for a screen reader (`text.rs`), the key state machines
(`keys.rs`) and the handle the views take (`watch.rs`); in the map slice, it holds the sub-view-models, the camera, the
report and what is built for the map. `view/` holds the Leptos views, the SVG drawing and the component tests
(`view/tests.rs`).

[`layer_guard.rs`](https://github.com/alandovskis/cityloom/blob/main/crates/editor/cityloom_editor/src/layer_guard.rs) also holds the layers. In `street/`, `junction/` and `map/`, the model uses neither the
view-model nor the views of its slice, the view-model does not use the views, and neither takes the slice whole. In
every slice, the model (`model.rs`, `model/`) names neither Leptos nor the browser's crates (`web_sys`, `js_sys`,
`gloo`, `wasm_bindgen` and their families). The view-model (`vm.rs`, `vm/`) names neither the browser's crates, even
through Leptos, nor Leptos's `document()` and `window()`. The guard's `EXCEPTIONS` table lets a break pass, with its
reason.

The other slices keep their files side by side at their root: `model.rs`, `vm.rs`, `view.rs`, `text.rs`, `tests.rs`
and `i18n/`, as each needs. The shell keeps its `vm.rs`, its Leptos views and `tests.rs` side by side.

Drawing is done by pure functions that return SVG strings, set with `inner_html` (`street/draw/iso/`,
`junction/draw/iso/`, and `map/view/svg.rs` for the About page's city only). Pointer and keyboard logic are pure state
machines with tests. The map page is the exception: it draws with MapLibre and no SVG.

## Pages and entry points

Each page of `web/` has a script that loads the editor's module and calls its entry point:

| Page                | Script        | Entry point                                                                                       |
| ------------------- | ------------- | ------------------------------------------------------------------------------------------------- |
| `index.html`        | `home.js`     | `mount_projects` (`lib.rs`): the person's projects.                                               |
| `about.html`        | `about.js`    | `mount_about` (`lib.rs`), then `prepare_city` and `mount_city`: About CityLoom.                   |
| `map.html`          | `map.js`      | `mount_map` (`lib.rs`).                                                                           |
| `street.html`       | `app.js`      | `open_street` (`lib.rs`), `mount_street_page` (`street/mod.rs`) and `mount_standards` (`lib.rs`). |
| `intersection.html` | `junction.js` | `enter_junction`, `open_junction` (`lib.rs`) and `mount_page` (`junction/mod.rs`).                |
| `account.html`      | `account.js`  | `mount_account` (`lib.rs`).                                                                       |
| `timeline.html`     | `timeline.js` | `mount_timeline` (`lib.rs`): a project's milestones.                                              |
| `share.html`        | `share.js`    | `mount_share` (`lib.rs`): a project's share links, or a share link being opened.                  |
| `compare.html`      | `compare.js`  | `mount_compare` (`lib.rs`): two designs of one street or junction.                                |
| `present.html`      | `present.js`  | `prepare_present`, then `mount_present` (`lib.rs`): the project's presentation, full screen.      |

`credits.html` loads no module. Each script but `present.js` (the presentation has no top bar) then mounts the shell (`mount_shell`). Its target is a `shell::Target`, which
`StreetVm`, `JunctionVm` and `MapVm` implement; the About page hands it its city's `MapVm`. The home, timeline, share
and Account pages, and a junction that cannot be drawn, hand it a `shell::Bare`; the comparison page hands it a
`CompareTarget` over one. The pages that open the city
(`about.js`, `map.js`, `app.js`, `junction.js`, `compare.js` and `present.js`) call `prepare_city` (`lib.rs`, which runs `project/loading.rs`; `present.js`
calls `prepare_present`, `lib.rs`, the same in the presentation's language) before they open it: it
gets the roads of the area the person is working in, unless they are already kept.

`lib.rs` is the composition root, where slices may meet. The home page is `project::mount_list`, handed the share
slice's `share::links::ProjectShares` as its `project::model::ProjectLinks`, so that a project's share links end before
it does. The About page runs `project::migrate::move_legacy_work` and then `map::mount_about`, so the project slice uses
no other slice's page. The timeline, share and
comparison pages are put together there too, and `i18n_for` registers every slice's messages.

A page in no project that syncs first runs `project::migrate::move_legacy_work`, which moves the work from before
projects into the first project: the home page (through `ProjectsVm::new_with`), the About page, the Account page
(`lib.rs`, `mount_account`) and the share page when it opens a link.

A page of a project opens inside it (`project::context::open_page`): the project its address names with
`?project=<id>`, else the one opened last. Where there is none, the page goes to `index.html?missing=1`. The links to
a project's pages carry `project=<id>` (`cityloom_util_ports_model::project_id::link`).

A project is opened read-only when its address holds `&view=1`, or when it is a copy of a shared design
(`project::context::read_only`). The page's storage then refuses every write of the design
(`ScopedStorage::only_to_read`, which `Storage::read_only` reports), every view-model's `read_only()` refuses edits, and
the shell's top bar says so. The links between a project's pages keep `view=1`.

The comparison page, `compare.html?street=<edge>` or `compare.html?junction=<node>`, is opened by the Compare link of a
street's or junction's scenario panel. It shows two designs of the place (the baseline or a scenario) side by side,
with what differs in the second. It is read-only: `mount_compare` only peeks at the project
(`project::context::peek`) and writes nothing. The street or junction slice draws its half (`mount_compare_street`,
`mount_compare_junction`) inside the frame of `crates/util/cityloom_util_design/src/compare_view.rs`.

The share page, `share.html?project=<id>`, makes a project's share links: the `share/` slice composes a snapshot of the
project and sends it to the server's `/api/share`. A link, `share.html#<token>`, opens a shared design: the page fetches
the snapshot, keeps it as a copy (`project::copies`) that is never synced and is not one of the person's projects, and
opens its map read-only. `share.html?present=1#<token>` opens the copy's presentation instead (`present.html`), where the
snapshot carries one. [Sharing a design](../../user-guide/sharing.md) says what is kept, for whom and for how long.

## Ports

A view-model reaches the browser only through ports. They are the fields of `Ports`, in `crates/util/cityloom_util_ports_model/src/ports.rs`:

- `Navigator`: opens another page of the site.
- `PdfWriter`: writes the design review as a PDF.
- `Downloads`: gives a person a file to keep.
- `Fetcher`: asks a server for something (HTTP).
- `Announcer`: says something to a person who cannot see the page.
- `Storage`: keeps strings between visits.
- `Scheduler`: runs something after a delay.
- `Mapper`: the map the page shows the city on.
- `Page`: the page itself: its address, the browser's language, the clipboard.
- `Account`: the person's account on the server.
- `WorkSync`: the person's work on the server.
- `ArchiveFiles`: a design archive handed over as a file, and a file chosen.
- `ShareApi`: the server's shared designs (`/api/share`).

`crates/util/cityloom_util_ports_model/src/ports.rs` also holds their fakes, and `test_ports()` and `test_ports_with_time()` give a set of them: this is how
view-models are tested natively, without a browser. `crates/util/cityloom_util_browser/src/platform.rs` is their browser side: `browser_ports()` and
`browser_ports_in(project)`, whose storage is the project's.

## Translation

The model never holds wording. It says things as `Said` data (a message key and arguments) that the current language
renders, so a history follows a language switch. Each slice that owns messages has `i18n/en.ftl` and `i18n/fr.ftl`
(Fluent), and a test fails when the two differ. The French terms are in `Documentation/glossary-fr-ca.md`.

## WebAssembly modules

The browser runs two WebAssembly modules, both driven by `wasm-bindgen`:

- the editor, `cityloom_editor`, which every page but `credits.html` loads;
- the PDF writer, `cityloom_report_pdf`, loaded only the first time a report is asked for, so that its large dependency
  (krilla) stays out of the editor's module. The editor hands it the report as plain data (`cityloom_report`).

A city's street network is prepared ahead of time, not in the browser: `cityloom_streetmodel_builder` imports the whole
metropolitan area once and cuts the network (`cityloom_streetsmodel`) into JSON tiles that the editor fetches and cuts a place
out of. A town's streets are imported by the server when first asked for, with the same importer. The importer has its
own reader and its own rules for lanes and for how streets meet. It is behind the `import` feature of
`cityloom_streetmodel_builder`, which the server uses, and never reaches the browser. The server, `cityloom_api`, and the worker, `cityloom_worker`, are not built to WebAssembly; what they share, the
database, its migrations, the encryption and the rules over what is kept, is `cityloom_storage`.
The cycling data has two crates of its own, in `crates/cycling/`: `cityloom_cyclemodel` and `cityloom_cyclemodel_builder`, both empty so far.
The transit data has two crates of its own, in `crates/transit/`: `cityloom_transitmodel` (the feeds and their versions
as they are kept, the transit network read from a feed, the bus routes OpenStreetMap maps, the routes used by network checks and the bus frequencies shown on the map) and `cityloom_transitmodel_builder` (which fetches the feeds
and also transforms a GTFS feed into that network). After fetching the feeds, the worker's weekly run loads each network,
its bus schedule, into [the transit schedule tables](./data-model-server.md#transit-feeds).
[Project layout](../project-layout.md#the-crates) lists every crate.

How the crates depend on one another, outside their tests (an arrow reads "depends on"):

```mermaid
flowchart LR
  subgraph browser [In the browser]
    editor[cityloom_editor]
    slices["the slices' 17 crates"]
    shared[crates/util]
    plugin[cityloom_plugin]
    registry[cityloom_registry]
    pageplugin[cityloom_page_plugin]
    mapplugin[cityloom_map_plugin]
    i18n[cityloom_i18n]
    pdf[cityloom_report_pdf]
  end
  ui[cityloom_ui]
  report[cityloom_report]
  model[cityloom_streetsmodel]
  builder[cityloom_streetmodel_builder]
  server[cityloom_api]
  worker[cityloom_worker]
  store[cityloom_storage]
  transit[cityloom_transitmodel]
  fetcher[cityloom_transitmodel_builder]
  cycle[cityloom_cyclemodel]
  cyclebuilder[cityloom_cyclemodel_builder]
  editor --> slices
  editor --> shared
  editor --> model
  slices --> shared
  slices --> ui
  slices --> model
  slices --> transit
  slices --> report
  editor --> plugin
  slices --> plugin
  shared --> plugin
  shared --> i18n
  i18n --> plugin
  editor --> mapplugin
  editor --> pageplugin
  slices --> mapplugin
  slices --> pageplugin
  editor --> registry
  registry --> slices
  registry --> mapplugin
  mapplugin --> plugin
  pageplugin --> plugin
  shared --> model
  shared --> report

  pdf --> report
  builder -. import feature .-> model
  server -- import feature --> builder
  server --> model
  server --> store
  worker --> store
  transit --> model
  fetcher --> transit
  cyclebuilder --> cycle
  store --> transit
  store --> fetcher
  store -- import feature --> builder
  worker --> transit
  worker --> fetcher
```

The streets map (`street/model/map.rs`) turns the network into streets and connections. The city supplies the junction
rules in `city/import.rs`. A meeting of three to five arms becomes a junction if the editor can draw it.

## Accounts and the server

A person can sign in with OpenStreetMap, Google, Microsoft or Apple (OpenID Connect, Authorization Code with PKCE).
An identity is the provider and its subject; an email is never used to find or join an account. Providers are
linked by hand on the Account page.

Everything the server stores about a person is encrypted: each field is sealed with AES-256-GCM under a key made for
that person, which is itself sealed under a master key held in the server's environment, and bound to its table, column
and row. Identities are found by an HMAC of the provider and subject. Deleting an account removes its rows at once;
copies in backups disappear when the backups expire. Signed out, the site works exactly as before, and it still
works when the server's account side is unavailable.

The server also keeps shared designs at `/api/share`: the snapshot a share link opens, kept 90 days, as
[Sharing a design](../../user-guide/sharing.md) explains.

And it answers the streets of a place at `/api/area`, which anyone may ask without signing in: the first request
imports the roads and keeps the area, and nothing of who asked is kept or, when it succeeds, logged.

At `/api/transit` it answers, to anyone, the transit facts the worker computed for the streets of a metro area's tile or
of such an area. A position is never logged.

## Cloud edits

A person who chose "Store my work on the server" has the work of every project kept under their account: the projects
themselves, their street and junction edits, area rules, presentation and its photos, chosen area and milestones. Every device they sign in on gets
them. The browser's storage stays the working copy, so the editors work offline and catch up when the network returns.
Each place is a record with a revision the account's counter gives it; a device asks for what is above the last
revision it saw, and sends what it changed. When two devices changed the same place, the later edit wins on both, and
the device whose change lost says so. A street or a junction loses nothing by it: the server gives a change made without
having seen its own back, and the device merges the two (`city/merge.rs`). What only one of them changed is taken from
it, and where both changed one design the version that lost is kept as a scenario of the place. Two tabs of one browser
do the same: a page saves against the design it opened (`CityStore::write_street_over`), and shows what another tab saves. The record bodies are sealed like everything else the server stores, bound to
their kind, key and account; the place keys (OpenStreetMap ids), the rule, project and photo ids and the edit times are not sealed,
because the server matches and sorts on them. Turning storage off deletes the server copy and keeps the browser's;
deleting the account deletes the server copy too. Preferences (theme, language, panels) stay on each device.

## JavaScript

Logic belongs in Rust. The page scripts in `web/` (`home.js`, `about.js`, `map.js`, `app.js` for the street page,
`junction.js`, `account.js`, `timeline.js`, `share.js`, `compare.js` and `present.js`) are start-up glue: they load the module, call
`mount_*` and mount the shell. The street, junction and comparison scripts also set up the hatch patterns; the street
and junction scripts flush the page's edits on `pagehide`, and `map.js` creates the map (`present.js` the presentation's two). `boot.js` shows a notice when a
page's module cannot be loaded or started, `city.js` reads which place a page was opened for, and `report.js` loads the
PDF writer. The one exception to the rule is `web/mapcanvas.js`, the adapter that owns the MapLibre map; `web/sw.js`, the offline
worker, is a second, and only answers requests from the caches the module fills ([With no connection](runtime.md#with-no-connection)).

## Data model

[Data model: projects and what the browser keeps](data-model-projects.md) says what a project is made of and what every
key of the browser's storage holds, how the edits are kept, what the design archive carries, and how the work from
before projects was moved into the first project.
