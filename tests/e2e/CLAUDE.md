# End-to-end tests (`tests/e2e/`)

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

## General

- Playwright specs `tests/e2e/tests/*.spec.ts`, one per page; `shell.spec.ts` runs the same checks on all three. Each tier is a Bazel test target (`BUILD.bazel`, `bazel/browser_test.bzl`) over the site Bazel builds, never `web/` of the checkout; `bazel-run.mjs` is its runner. Drags/pointer behaviour is covered only here.
- `fixtures.ts`: fails every test on a page error; fresh browser context each (empty storage); starts on the Plateau (automatic fixture serves its metro network tile, no network); stores `cityloom-lang=en` (`language.spec.ts` switches).
- Open editors by the address the map gives a place (`openStreet`, `openJunction`, from `placesOnMap`); the map has no list of places.
- Each run takes a free port and starts its own server. `npx playwright test` by hand does not work: the config names the target to use. Reports and traces are in `bazel-testlogs/tests/e2e/<tier>/test.outputs`.
- Arguments: `--test_arg=tests/x.spec.ts`, `--test_arg=--grep=…`, `--test_arg=--shard=N/6`; `just e2e-debug tests/x.spec.ts` shows a window. A passing tier is not run again (`--nocache_test_results` runs it).
- A file a spec reads must be in the target's `data` (`browser_test.bzl`): a test sees only its runfiles.

## Tiers

- Each spec is in exactly one tier of `tests/e2e/tiers.json` (`playwright.config.ts` throws otherwise) and in one group of `scripts/ci/spec-map.json`. `archive_also` (map, street) are UI specs the E2E tier runs again over the archive.
- `{ tag: "@smoke" }` marks the UI and integration tests that presubmit runs, at most 20 and 3; presubmit is kept under 5 minutes, so the rest of both tiers runs only in postsubmit, after the merge. Before a pull request, `just verify` runs every spec the change can affect; one spec alone: `just e2e tests/<name>.spec.ts`.
- The tiers and their recipes: `Documentation/site/docs/software/testing/levels.md`; their CI jobs: `Documentation/site/docs/software/testing/when-tests-run.md`.

## Fixtures

- The OSM fixtures are imported into JSON network tiles by the genrule `//tests/e2e:fixtures` (into `bazel-bin`), which every tier depends on; `fixtures.ts` names them `PLATEAU_TILE`, `TURBO_TILE`, `OPEN_ENDS_TILE`, and `tileFrom(file)` answers a request for a tile with one. Test data: `Documentation/site/docs/software/testing/test-data.md`.
- `photo.jpg`, the picture `presentation.spec.ts` chooses, is our own portrait with EXIF Orientation 6, made by `node fixtures/make-photo.mjs` (from `tests/e2e`). The photo picker's `<input type=file>` is never in the page: give it the file through the `filechooser` event, not `page.setInputFiles`.
- `about.spec.ts` checks the city behind the About card is read from the metro tile and no other host is asked (no Overpass), and, on every page, the top bar (Projects and About, the current one `aria-current="page"`, no Map link, the logo to `index.html`); `home.spec.ts` that the list asks for no road tile; `world.spec.ts` serves a one-place tile from `PLATEAU_TILE`.
- `junction.spec.ts` turbo tests serve `TURBO_TILE`: no Plateau junction has room for the basic layout. `street.spec.ts` serves `OPEN_ENDS_TILE` for open street ends (its source `open-ends.osm` has a `<bounds>` element, which sets the box the tile's positions are in).
- `restrictions.spec.ts`: area by clicks and by keyboard (map focused, Enter places a corner at the centre, Shift+Enter closes).
- Map page: `mapReady(page)` waits for places; MapLibre is a WebGL canvas (`window.cityloomMap`).

## The offline worker

`playwright.config.ts` blocks service workers for every spec: a worker's requests go past `page.route`. `offline.spec.ts` allows them; it routes with `context.route`, which does see them, and unroutes before `setOffline(true)`. Its tests that change the site serve their own copy of `web/` on a free port.

## Server and account specs

- Run against `cityloom_api --features test-provider`: `playwright.config.ts` starts the server that `CITYLOOM_E2E_SERVER` names (`//crates/server/cityloom_api:cityloom_api`, in the target's `data`), with fixed test keys, `FAKE_PROVIDER=1` and the caller's `DATABASE_URL`.
- The server is given its own tests' list of places (`CITYLOOM_PLACES`, `server/cityloom_api/tests/data/places`: the Plateau, with no `city`, and Westmount, which names a city), and `serveWorld` answers `data/places.json` with an empty list over it; a test of the real list and `/api/area` (`sync.spec.ts`) unroutes that.
- `fixtures.ts` ignores console errors for `/api/me` and `/api/providers` (401/404/503 normal signed out) and lets `/api/work` ones through. A spec that fails `/api/me/*` on purpose annotates `failing-account-api`.
- `serveWorld` answers `/api/transit` (the map's ask for timetables) with `{ "available": false }` in every tier, over the server or the archive; a spec that needs the real answer calls `page.unroute("**/api/transit")` before it opens the map, and a spec's own `page.route` wins over the stub (`TRANSIT_ANSWER`: a timetable with one route on one street).
- `account-server.spec.ts`: fake-provider sign-in, unique `sub` per test, needs `DATABASE_URL`. `account.spec.ts`: stubbed answers, no database.
- `sync.spec.ts`: two contexts as two devices of one account (`account-helpers.ts`; real server, fake provider, Postgres: needs `DATABASE_URL`); `setOffline`, synthetic `visibilitychange`/`online`. Covers keepalive push on leave, conflict, opt-out reaching the other device, merge at sign-in, and projects: each project's street reaching a clean browser (no seeded project: `cleanBrowser`) in its own project, a rename reaching the other device, a delete sending a device with the project open to `index.html?missing=1`, a presentation changed on two devices apart (`pick` of `fixtures.ts` presses a place on the map), and rows an older CityLoom wrote (bare keys, no project record, `PUT /api/work` with the site's `Origin`) landing in the first project. `openStreetIn` opens a street by an address naming the project (going to `map.html?project=` and leaving at once can beat the page's remembering it).

## Archive mode

`E2E_ARCHIVE=1` (`just e2e-archive`, the E2E tier: only the `e2e` project, with `archive_also` added): `fixtures.ts` skips routes for the metro index and default tile (a route would answer before the server and prove nothing); `playwright.config.ts` starts a fresh server (never reused) with `CITYLOOM_AREAS` and `DATA_ROOT` in the test's temporary folder, which it unpacks and serves: the runner copies there the archive of `//tests/e2e:archive`.
