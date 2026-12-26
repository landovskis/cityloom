---
title: How CityLoom runs
sidebar_label: How it runs
---

# How CityLoom runs

This page follows CityLoom as it runs: how the street network is prepared from OpenStreetMap, what is deployed, and
what happens when a page opens, when a person edits a street, and when a design is shared. How the code is organised is
on the [overview](./index.md). A path that starts with a slice's folder (`street/…`) is in that slice's crate,
`crates/cityloom_<slice>/src/<slice>/`; `shared/…` is in `crates/cityloom_shared/src/shared/`; `lib.rs`, the guards
and `across/` are in `crates/cityloom_editor/src/`.

## From OpenStreetMap to tiles

The street network is prepared ahead of time by `cityloom_streetmodel_builder`, never in the browser, one city at a time. A city
is a configuration file, `cities/<id>.toml`, that gives its OpenStreetMap extract's address, its grid of tiles and their
margin. `just prepare montreal` runs every step for Montréal: it downloads the city's extract, Geofabrik's Quebec
extract, into `data/` unless it is already there, keeps the roads with osmium-tool, imports them once,
cuts the network along the city's grid into tiles, and packs the tiles into the city's area archive.

```mermaid
flowchart LR
  geofabrik[Geofabrik]
  config["The city's config<br/>cities/&lt;id&gt;.toml"]
  subgraph prepare [just prepare &lt;id&gt;]
    extract["The city's extract<br/>data/quebec-latest.osm.pbf for Montréal"]
    subgraph tiles [cityloom_streetmodel_builder tiles]
      roads["The area's roads<br/>data/metro-work/&lt;id&gt;"]
      network["The whole area's network<br/>in memory"]
      metro["Network tiles and index.json<br/>web/data/metro"]
    end
    subgraph pack [cityloom_streetmodel_builder pack, just pack &lt;id&gt;]
      archive["Area archive<br/>data/&lt;id&gt;.citymodel"]
    end
  end
  config -- extract_url, grid, margin --> prepare
  geofabrik -- download --> extract
  extract -- osmium-tool --> roads
  roads -- importer --> network
  network -- cut into tiles --> metro
  metro -- pack --> archive
```

- osmium-tool is a program of its own, not part of the repository. It keeps the roads of the metropolitan area (the
  steps `area`, `highways`, `tracks` and `merge`), in `data/metro-work/<id>`, so cities do not overwrite each other's
  files.
- The importer, `cityloom_streetmodel_builder::importer` (feature `import`), reads the whole area's filtered roads in one import.
- The network is cut along the city's grid, each tile its core widened by the city's margin (Montréal's: 51 by 34
  tiles, a margin of 0.5 km), written as `<x>_<y>.json`. `index.json` lists them with their checksums.
  Montréal's are in `web/data/metro`, another city's in `web/data/metro-<id>`, the folder its config names (`tiles`).
- The archive is one deterministic tar: `cityloom.idx` (magic `CLOOMIDX`, version 2, a SHA-256 trailer), then
  `networks/<x>_<y>.json`.

`just pack <id>` runs only the last step, and refuses tiles of another grid than the city's.
`cargo run -p cityloom_streetmodel_builder --release -- tiles <id>` or `-- pack <id>` runs one step.
The steps write their logs in `data/logs`.

[Importing the streets](./street-import.md) shows what the importer does, step by step.

Who uses what the steps make:

- The editor reads the tiles from `/data/metro/`, or `/data/metro-<id>/` for another city than Montréal (see [A page opening](#a-page-opening)).
- The `deploy-build` job of `.github/workflows/postsubmit.yml` runs on a push to main once every check passed. It keeps
  each city's tiles, and the places of Canada's metropolitan areas and their cuts (`data/metro-areas`), as workflow artifacts, not in the Actions cache, which
  the Rust caches fill. An artifact's name hashes what the data is made from: for tiles, the city's config
  (`cities/montreal.toml`) and the sources that make the tiles. `scripts/ci/city_data.py` restores the newest artifact of
  that name that a run on main uploaded. For the cities that have none, the job installs osmium-tool and runs
  `just prepare <id>`, one city after another; without the places, it runs `just places metro-areas` before the cities.
  That reads the extracts of the nine provinces that have a metropolitan area, one at a time, and leaves those a city is
  made from, so that each is downloaded once. It tries each of the two again when it fails. It then uploads all of the
  data again, so none expires while deploys go on: it takes
  90 days without a deploy to lose it. It then runs `scripts/deploy-build.sh` and passes what that stages,
  `web/` with the tiles in it and not the archive, and the places, to the `deploy` job. That job publishes each city's
  tiles, and the places, as public container images with `scripts/deploy-tiles.sh`, and uploads the rest with
  `scripts/deploy-upload.sh`.
  Only its upload step is given the Railway token.
- A server reads the archives only when `CITYLOOM_AREAS` names a folder of `.citymodel` files, one per city, Montréal's
  among them when there are several. At start-up it checks each archive and unpacks it into `DATA_ROOT/<area>/` (`lib.rs::unpack_areas` in `cityloom_api`), and serves
  `/data/metro/` and `/data/metro-<area>/` from there. Without it, they come from `web/data/`.
- The E2E tier of the browser tests (`just e2e-archive`) packs `tests/e2e/fixtures/generated/plateau.json` with
  `cityloom_streetmodel_builder pack`, given no city but `--area`, `--out`, `--metro` and `--source`, into `target/e2e-archive`, and runs against a server that unpacks it.

## The deployed system

The site runs on Railway as three services beside a Postgres database: the server, `cityloom_api`, the worker,
`cityloom_worker`, and a Temporal server, `cityloom-temporal`. The browser runs the pages and the two WebAssembly
modules; the server sends them, and keeps accounts, stored work and shared designs. The worker runs the
[background jobs](#background-jobs) and serves only `GET /health`. It has no encryption key. Both programs bring the
database to the current schema when they start.

```mermaid
flowchart LR
  subgraph browser [Browser]
    pages["Pages and scripts<br/>web/*.html, web/*.js"]
    editor["cityloom_editor<br/>WebAssembly"]
    pdf["cityloom_report_pdf<br/>WebAssembly, on demand"]
    maplibre["MapLibre<br/>web/mapcanvas.js"]
    storage[("Browser storage")]
  end
  subgraph railway [Railway]
    subgraph image [Alpine image]
      server[cityloom_api]
      web["web/, the tiles included"]
      places["places/, the metropolitan areas' cuts"]
    end
    subgraph jobs [Alpine image]
      worker[cityloom_worker]
    end
    temporal["cityloom-temporal<br/>Temporal server"]
    postgres[("Postgres")]
  end
  subgraph providers [Identity providers, OpenID Connect]
    osm[OpenStreetMap]
    google[Google]
    microsoft[Microsoft]
    apple[Apple]
  end
  pages --> editor
  pages -.->|web/report.js| pdf
  editor --> maplibre
  editor --> storage
  pages -- "pages, code" --> server
  editor -- "/data/metro/, /data/places.json, /auth, /api/work, /api/share" --> server
  editor -- "/api/area" --> server
  server --> web
  server --> places
  server -- DATABASE_URL --> postgres
  worker -- DATABASE_URL --> postgres
  worker -- TEMPORAL_ADDRESS --> temporal
  temporal -- its own databases --> postgres
  server -- sign-in --> providers
```

- `scripts/build.sh` builds both modules into `web/pkg` with `wasm-bindgen --target web`, and fails if the editor links
  the PDF writer. `web/report.js` loads `cityloom_report_pdf` the first time a report is asked for, and the editor
  reaches it through `globalThis.cityloomReportPdf`. `createMapCanvas` in `web/mapcanvas.js` makes the MapLibre map,
  from the copy `scripts/build.sh` puts in `web/vendor`.
- `just deploy` (`scripts/deploy.sh`) runs `scripts/deploy-build.sh`, `scripts/deploy-tiles.sh`, then `scripts/deploy-upload.sh`. The build
  refuses to run unless every pre-built city of `cities/` has its tiles (`web/data/metro/index.json` for Montréal) and the
  metropolitan areas' places are made (`data/metro-areas/places.json` and `data/metro-areas/cuts/`, by
  `just places metro-areas`). It runs `scripts/build.sh`, builds `cityloom_api` and `cityloom_worker` for
  `x86_64-unknown-linux-musl` and checks the server holds no fake provider (`scripts/check-no-fake.sh`). It then copies `web/`, `places.json` and `cuts/` as
  `places/` (beside `web/`, which is public), the server and `deploy/Dockerfile` into one folder, and the worker,
  `deploy/worker.Dockerfile` and `deploy/worker.railway.json` into another. `scripts/deploy-upload.sh` sends the first
  with `railway up` to the `cityloom` service, then the second to the `cityloom-worker` service. The build is not given
  the Railway token. The Temporal server is deployed apart, by hand (`just deploy-temporal`; see
  [The Temporal server](../getting-started.md#the-temporal-server)).
- Railway refuses an upload that holds the tiles of three cities, and the places are too large for it as well.
  `scripts/deploy-tiles.sh` takes both out of the folder first. It publishes each city's tiles, and the places, as
  images, `ghcr.io/landovskis/cityloom-tiles:<folder>-<hash>`, where `<hash>` is made from the files, so what has not
  changed is not published again. It adds a `COPY --from` line for each image to the uploaded `Dockerfile`. The package
  must be public, because Railway pulls it without an account: the script stops the deploy when it is not.
- The image, `deploy/Dockerfile`, is `alpine:3` with `ca-certificates`. Nothing is compiled in it. It holds `places/`
  and runs `./cityloom_api` with `WEB_ROOT=/app/web`, `CITYLOOM_PLACES=/app/places` and `CACHE_CONTROL=no-cache`,
  on the port Railway gives in `PORT`.
- The worker's image, `deploy/worker.Dockerfile`, is the same base with `cityloom_worker` alone. It needs
  `DATABASE_URL` and `TEMPORAL_ADDRESS`, and `TRANSITLAND_API_KEY` for the transit feeds. It has no public address; it
  serves `/health` on `PORT` (8080 if unset). `deploy/worker.railway.json` has Railway check `/health` when it deploys
  and restart the service whenever it stops.
- The Temporal server's image, `deploy/temporal/Dockerfile`, is Temporal's own server image with `psql`, the schema
  tools and `start.sh`, which makes and migrates the databases `temporal` and `temporal_visibility`.
- The server's routes are `/auth/{provider}/start`, `/auth/{provider}/callback` and `/auth/signout`; `/api/me`,
  `/api/providers` and `/api/me/storage`; `/api/work` (`GET`, `PUT`, `DELETE`); `/api/share` (`POST`, `GET`,
  `DELETE`); and `/api/area` (`POST`). Every other address is the static site. Scripts, styles and WebAssembly are sent under `/v/<build>/`, where
  `<build>` is a hash of their content that the server computes.
- `/api/area` answers the streets of a place, and anyone may ask without signing in. Its guards are the Origin check and
  a rate limit per address (`AREA_RATE_PERIOD_SECS`, default 2, and `AREA_RATE_BURST`, default 20). A new area is
  imported from the folder `CITYLOOM_PLACES` names (`places.json` and `cuts/`, as `just places` makes them) and kept in
  Postgres; without the variable only the kept areas are answered. A folder that is set and cannot be read stops the
  server.
- The four providers are OpenStreetMap, Google, Microsoft and Apple (`osm`, `google`, `microsoft`, `apple`), all as one
  OpenID Connect client.
- Postgres holds the tables `users`, `identities`, `sessions`, `work`, `shares` and `areas`
  (`cityloom_store/migrations/`). On Railway, `DATABASE_URL` refers to the Postgres service's. Without `DATABASE_URL`, `/auth/*` and `/api/*` answer 503
  and the site is still served.

How accounts, stored work and shared designs are kept, and how they are encrypted, is on the
[overview](./index.md#accounts-and-the-server).

## Background jobs

Each job is a Temporal workflow in the namespace `cityloom`, run by the worker on the task queue `cityloom-jobs`. A
schedule of the server starts it:

| Schedule          | When                                | What it does                                                                                 | A run may take |
| ----------------- | ----------------------------------- | -------------------------------------------------------------------------------------------- | -------------- |
| `share-purge`     | Every 24 hours, at 00:00 UTC        | Drops the bodies of expired shares, then old markers                                         | 2 hours        |
| `session-cleanup` | Every 24 hours, at 00:00 UTC        | Deletes expired sessions                                                                     | 2 hours        |
| `transit-refresh` | Mondays at 04:00, `America/Toronto` | Refreshes Quebec's transit feeds one after the other, then drops the versions past retention | 48 hours       |

- A workflow does its work in activities. A purge's activity has 10 minutes an attempt and five attempts; a feed's has
  30 minutes and three. A feed that still fails is counted and the others go on.
- A run past its time ends as failed. While a run is going, the next one is skipped. A run missed while the server was
  down starts if the server comes back within 24 hours. The server keeps finished runs for 30 days.
- At each start the worker makes the namespace and the schedules as this release has them, and runs both purges once,
  but not `transit-refresh`: a deploy fetches nothing. A schedule that an operator paused stays paused, and is not run
  at start.
- The jobs, the purges included, run only while the worker has both a database and Temporal. Without `TEMPORAL_ADDRESS`
  or a usable `DATABASE_URL` it runs none and waits. When Temporal does not answer, it tries again, at first after 1
  second and at most every 30. It exits, for Railway to start it again, only when it cannot serve `/health` or its
  Temporal worker will not shut down.
- `GET /health` answers 200 while the program runs, whatever the state of the database or of Temporal, so a passing
  health check does not mean that jobs run. Its body holds `database` (`waiting` or `ready`), `temporal` (`off`: no
  address; `disconnected`; `connected`) and `jobs`, each with its `last_run` (`at`, and `succeeded`, null while it runs)
  and its `next_run` (null when paused). `jobs` is empty unless connected, and is read again every 60 seconds.
- The worker's log never holds the server's address: it takes only some targets of the Temporal SDK and replaces every
  IP address and the server's host with `[address]` (`crates/cityloom_worker/src/logging.rs`). `RUST_LOG` changes the
  level and cannot add targets.

## A page opening

The map page shows how a page of a project opens. Its script, `web/map.js`, loads the module, gets the roads, then
hands the module the map.

```mermaid
sequenceDiagram
  participant js as map.js
  participant prep as prepare_city / Loader
  participant tiles as Server /data/metro/
  participant area as Server /api/area
  participant mount as mount_map
  participant ctx as project::context
  participant vm as MapVm / CityStore
  participant maplibre as MapLibre
  js->>js: import the module and mapcanvas.js, wasm.default()
  js->>prep: prepare_city()
  alt the area carries the date of its data
    alt roads kept, made by this importer
      prep-->>js: ready
    else
      prep->>area: POST api/area {lat, lon, data}
      area-->>prep: one network tile, Area-Checksum
      prep->>prep: clip_to the place's box, keep_network_from
      prep-->>js: ready, or the problem in words
    end
  else no date
    prep->>tiles: GET data/metro/index.json
    alt roads kept, and the tile's checksum unchanged
      prep-->>js: ready
    else
      prep->>tiles: GET each tile the place's box reaches
      prep->>prep: absorb the tiles, clip_to the place's box, keep_network_from
      prep-->>js: ready, or the problem in words
    end
  end
  js->>maplibre: createMapCanvas("map-canvas")
  js->>mount: mount_map(canvas)
  mount->>ctx: open_page(browser_ports())
  alt no project
    ctx-->>js: the page goes to index.html?missing=1
  else the project of ?project=, else the one opened last
    ctx-->>mount: the ports, with the project's storage
    mount->>vm: MapVm::new
    vm->>vm: CityStore::open lays out the kept network
    vm->>maplibre: the places, through the Mapper port
    mount-->>js: the page
    js->>js: mount_shell(), bind_report()
  end
```

- `prepare_city` (`lib.rs`, which hands `project::loading` the page’s ports and words) reads the page's project without sending the page anywhere
  (`project::context::peek`). It builds `CityStore::current` and runs `place::loader::Loader::load` (through
  `load_for_page`), then resolves with an empty string, or with the problem in words. When the data of the project's date
  is gone, `load_for_page` also notes the project for the home page to offer the current streets. It keeps what was said
  for the page too (`place::why_no_roads`): `mount_map` hands it to `MapVm`, and a map with no roads shows it on screen in
  place of its general `map-no-roads`, without announcing it a second time. The other pages do not read it.
- `Loader::load` has two sources of roads, and the area's date alone decides which (`Area.data`, `&data=` in the area
  query), not where the place is.
- With a date, it asks the server (`AreaApi`, `POST api/area`) for one network tile of that place and date, never the
  city's tiles. It cuts and keeps it as below, under a key that ends in `/<date>`, with the answer's `Area-Checksum`
  (`<date>+i<importer>`). Roads already kept are asked for again only when another importer made them, and stand when
  that fails.
- With no date, it fetches the tile index of the city that holds the place (`tiles_of`), Montréal's
  `data/metro/index.json` when none does. Roads already kept stay unless the index gives another checksum for the tile
  that holds the place. Otherwise it fetches every tile the place's box reaches (`tiles_touching`), merges them with
  `Network::absorb`, cuts the place's box out with `Network::clip_to`, and keeps the result with
  `CityStore::keep_network_from`. A place no tile holds is not covered (`place-not-covered`).
- `mount_map` runs `any_spawner::Executor::init_wasm_bindgen()`, then `project::context::open_page`. The project is the
  one `?project=<id>` names, else the one opened last. When the address names a project that is not here, or names none
  and none was opened before, the page goes to `index.html?missing=1` and `mount_map` gives nothing. `open_page` scopes
  the storage to the project (`ScopedStorage::guarded`) and remembers the project as the one opened last.
- With `view=1` in the address (`shared::project_id::VIEW`), or when the project is a copy of a shared design, the
  storage is only read (`ScopedStorage::only_to_read`) and `project::context::read_only` is true.
- `MapVm::new` opens `CityStore::current`. `CityStore::open` lays out the network kept under `cityloom-network` with
  `Layout::from_network`. MapLibre draws the city through the `Mapper` port (`BrowserMapper`, over the canvas).

The street page's script, `web/app.js`, calls `prepare_city`, then `open_street`, `mount_street_page`,
`mount_standards` and `mount_shell`. `open_street` (and `open_junction` for the junction page) calls `open_page` too.
When the city has no such street, the page goes to the project's `map.html`. The street is drawn as SVG by the pure
renderers of `street/view/iso/`, not by MapLibre.

## With no connection

A presentation can be made ready to run with no network (presentation mode, on the map's panel and the present page's
title step). The Rust in `presentation/offline.rs` lists what to keep: `present.html`, `boot.js`, the page's versioned
files and the area's road tiles. The page keeps them itself, in Cache Storage (`shared/offline.rs`), one keep at a time
across tabs under a Web Lock. The offline worker, `web/sw.js`, only answers from those caches. It is served unversioned
at the site's root, so that its scope is the whole site.

```mermaid
sequenceDiagram
  participant vm as OfflineVm
  participant offline as BrowserOffline
  participant server as Server
  participant cache as CacheStorage cityloom-#lt;build#gt;
  vm->>server: GET the tile index of the area
  vm->>offline: keep (build, files)
  offline->>server: GET present.html, still of this build?
  offline->>server: GET the files
  offline->>cache: the files, then the record of when
  offline->>server: GET what else the older caches held of the road tiles
  offline->>cache: delete the older caches
  offline-->>vm: kept, or why not
  vm->>offline: status
  offline->>cache: read the complete caches
  offline-->>vm: each copy's build, files, time
```

- The worker answers only for `present.html`, `boot.js` and what is under `v/`, `data/` and `glyphs/`. Every other
  address, the server's API with it, goes past it.
- Those requests go to the network first. A cache answers only when the network fails or the server answers with an
  error (5xx), so the site online is as it was. Requests never write to a cache; only a keep does.
- A keep that fails leaves an older complete cache in place. An older cache also stays when road tiles it held for
  another project cannot be fetched again.
- After a new release, the kept build still runs with no network. Online, where the old cache held this presentation's
  tiles, the page says it is out of date and keeps the new build's files by itself, once per page load. With no network it does not try. A failure of
  that keep is not shown.

## A project made in a town

The home page's create form searches the pre-built cities and the server's list of places (`place/gazetteer.rs`). It
asks for the list (`GET data/places.json`) when the place field first opens its options. A place of the list that names
a pre-built city (Montréal's tiles hold it) gives an area with no date; any other gives an area with the list's date.
A place is found by its `name` and by its other ones (`names`, which the list holds where OpenStreetMap gives them); a
`name` with no Latin letter is shown, and kept as the area's name, after the first of the others that has one.

```mermaid
sequenceDiagram
  participant vm as ProjectsVm
  participant getter as project::getting::Getter
  participant storage as Browser storage
  participant server as /api/area
  vm->>storage: create_in: the project's record, its area with data=date
  vm->>getter: want(id)
  getter->>storage: the id, in cityloom-getting
  getter->>server: POST api/area {lat, lon, data}
  alt the streets
    server-->>getter: one network tile, Area-Checksum
    getter->>storage: the roads, under position/date
    getter->>storage: the id leaves cityloom-getting
  else refused
    server-->>getter: an error code
    getter-->>vm: the row says why, with what can be done
  end
```

- `Getter` (`project/getting.rs`) asks for one project's streets at a time, the oldest waiting first, through the same
  `Loader::load`. "One at a time" holds for a tab: each open home tab asks for its own streets.
- The ids that wait are in `cityloom-getting`, which is never synced, so a later visit takes up what was left.
- The date changes only by `ProjectStore::use_data`, when the person takes the current streets after the server answered
  that the date's data is gone.

## An edit

An edit changes the model at once. It is written to the browser's storage a moment later, and sent to the server only
when the person chose "Store my work on the server" on the Account page.

```mermaid
sequenceDiagram
  actor person as Person
  participant vm as StreetVm
  participant editor as Editor
  participant keeper as Keeper
  participant binding as CityBinding
  participant store as CityStore
  participant storage as Browser storage
  participant hub as sync::hub
  participant sync as SyncVm
  participant work as /api/work
  person->>vm: an edit
  vm->>editor: core_edit, refused when read-only
  vm->>keeper: touch()
  Note over keeper: 250 ms after the last touch, or at once on pagehide
  keeper->>vm: keep_now()
  vm->>binding: keep_street_in(street, scenario)
  binding->>store: write_street or write_street_scenario
  store->>storage: the street's record, in the project's cityloom-edits
  store->>storage: sync::model::mark, when the stored record changed
  store->>hub: marked
  hub->>sync: touch()
  opt Storage on the server
    Note over sync: 250 ms after the last mark, 2 s at least after the last run
    sync->>work: GET /api/work, what changed elsewhere
    sync->>work: PUT /api/work, the marked records
  end
```

- `StreetVm::edit` changes the street (`Editor`) through `core_edit`, then calls `touch`. Nothing is kept while the
  page is read-only. `JunctionVm` does the same for a junction, with `write_junction`.
- `Keeper` (`shared/keeper.rs`) writes 250 ms after the last `touch`, through the `Scheduler` port. `flush` writes at
  once when a write is waiting. A write that fails is said once (`not-kept`).
- On `pagehide`, `web/app.js` calls the page's `flush`. The shell also calls `sync::hub::flush()`, so every editor
  writes what it holds, and then `SyncVm::leave`, which sends what waits as a `keepalive` request cut to 60,000 bytes.
- `CityStore::write_street` opens the city as it is stored now, and keeps the one record in the project's edits
  document, `cityloom-edits@<project>` (`shared/scoped.rs`). When the stored record changed, it calls
  `sync::model::mark`, which marks the record in the sync document and calls `sync::hub::marked`.
- The shell builds the page's `SyncVm`, which hears marks through `sync::hub::on_marked`. Its `touch` does nothing
  unless the person is signed in with storage on the server. A run asks `/api/work` for what changed since the last
  one, then sends the marked records with `WorkSync::push`, a `PUT /api/work`.

How the server keeps stored work, and what happens when two devices changed the same place, is on the
[overview](./index.md#cloud-edits).

## Sharing a design

A share link carries a snapshot of a project. Making one needs an account; opening one does not. What is kept, for
whom and for how long is in [Sharing a design](../sharing.md).

```mermaid
sequenceDiagram
  participant page as share.html
  participant vm as ShareVm / OpenVm
  participant api as ShareApi
  participant server as /api/share
  participant db as Postgres
  participant copies as project::copies
  participant map as map.html
  Note over page,map: Making a link, share.html?project=id
  page->>vm: mount_share, open_page
  vm->>vm: compose the snapshot, 1 MiB at most
  vm->>api: create
  api->>server: POST /api/share, signed in
  server->>db: the snapshot, sealed under a key from the token
  server-->>api: 201, the token and when it expires
  vm->>vm: ShareStore keeps the token, the link is share.html#35;token
  Note over page,map: Opening a link, share.html#35;token
  page->>vm: mount_share, mount_open, OpenVm::start
  vm->>api: open(token)
  api->>server: GET /api/share, the token in Share-Token
  server->>db: the share the token finds
  server-->>api: 200, the snapshot as sent
  vm->>vm: parse_and_validate
  vm->>copies: keep, a copy of its own
  vm->>map: map.html?project=copy&view=1, or present.html where the link asks for the presentation
```

- `web/share.js` calls `mount_share` (`lib.rs`). When the address opens a link (`share::model::opens_a_link`), it moves
  the work from before projects (`project::migrate::move_legacy_work`) and calls `share::mount_open`. Otherwise it
  opens the page's project with `project::context::open_page` and draws its share links.
- `ShareVm::create` reads the presentation's photos from the `PhotoStore`, composes the project's `cityloom-edits`,
  `cityloom-restrictions` and `cityloom-presentation`, with those photos while the text stays within 1 MiB, into one
  `cityloom-share` document (`share::model::compose`), calls `ShareApi::create`, and keeps the token in `cityloom-shares` on this device
  (`ShareStore::add`), with whether the snapshot carries a presentation. The link is `<origin>/share.html#<token>`: the
  token rides in the fragment. Where the snapshot carries a presentation, the page also offers
  `<origin>/share.html?present=1#<token>` (`share::model::presentation_link`).
- `ShareApi` is the port to `/api/share`: `create`, `open` and `delete` are `POST`, `GET` and `DELETE`, the token in
  the `Share-Token` header. The server keeps a share 90 days (`RETENTION_DAYS`). It seals the body under a key made
  from the token (`Token::body_key`) and never stores the token. `GET` needs no session.
- `OpenVm::start` fetches the share, checks it whole (`share::model::parse_and_validate`), puts its photos in the
  `PhotoStore` under the copy's id, then keeps it with `project::copies::keep_as`, removing the photos of copies that
  went. The copy is listed in `cityloom-shared-copies`, is never synced, and is not one of the
  person's projects. The page then goes to `map.html?project=<copy>&view=1`, or, for a presentation link
  to a share that carries one, to `present.html?project=<copy>&view=1`. A copy opens read-only whatever its
  address says.
