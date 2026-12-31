---
title: Getting started
slug: /getting-started
---

# Getting started

This page is for developers. The repository uses [`just`](https://just.systems/) to run its tasks; run `just` with no
argument to list them.

## What you need

- [Bazelisk](https://github.com/bazelbuild/bazelisk), installed as `bazel`: it runs the Bazel release that
  `.bazelversion` names, and Bazel fetches the Rust release (`RUST` in `MODULE.bazel`) and its tools itself. No Rust
  installation is needed.
- A C and C++ toolchain (the command-line tools of Xcode on macOS, gcc and g++ on Linux), git and Python 3.
- Node.js and npm, for this documentation site only.
- `just`.
- Docker, for the Postgres of the server's tests (`just db`).

Bazel fetches everything else: the Rust release, the third-party crates, Node, the npm packages (the map's library,
MapLibre, and Playwright) and the headless Chromium the browser tests run. The first build downloads them and takes much
longer than the later ones. Only `just e2e-debug`, which shows a browser window, needs a step of its own, once:

```sh
just setup   # Playwright's full Chromium
```

## Build and serve

```sh
just build   # release wasm of both modules into web/pkg, MapLibre into web/vendor
just serve   # http://127.0.0.1:8137/
```

`just build` runs `scripts/build.sh`. It has Bazel assemble the site (`//:site`): the editor and the PDF writer as two
WebAssembly modules with their `wasm-bindgen` JavaScript, the map's libraries, and the compressed copies the server
sends. It copies `pkg` and `vendor` of it into `web/` (not kept in git). The browser tests run over the same target.

`just serve` runs the Rust server as it is deployed (`//crates/server/cityloom_api:cityloom_api_release`), and not the background jobs: `bazel run //crates/server/cityloom_worker:cityloom_worker`, given the same `DATABASE_URL`, runs those. It serves `web/` and answers range requests. Set `E2E_PORT` to use another port. Without `DATABASE_URL` the account routes answer 503 and
the pages are signed out.

## Map data

```sh
just prepare montreal
```

This runs `cityloom_streetmodel_builder`, the repository's Rust tool (`bazel run -c opt //crates/streets/cityloom_streetmodel_builder:cityloom_streetmodel_builder -- prepare`; its arguments are
the recipe's), for the city of `cities/montreal.toml`. It downloads the city's OpenStreetMap extract, Geofabrik's Quebec
extract, into `data/` if it is not there (about 1.2 GB; `just prepare montreal --refresh` takes a newer one, and
`just prepare montreal --extract <path>` reads another file instead). It then keeps the metropolitan area's roads (needs
`osmium-tool`), imports them once and cuts the resulting street network along the city's grid into JSON
tiles in `web/data/metro` (about 1,700 tiles, about 570 MB). Last, it packs them into one archive,
`data/montreal.citymodel`, a tar with a SHA-256 index that the server unpacks at start-up. The tiles, the archive are
ignored by git. `just pack montreal` packs the tiles again without the rest.

`just prepare toronto` and `just prepare vancouver` do the same for the two other cities, from Geofabrik's Ontario and
British Columbia extracts (about 1.0 GB and 1.2 GB), into `web/data/metro-toronto` (about 2,200 tiles, 700 MB) and
`web/data/metro-vancouver` (about 750 tiles, 350 MB). Toronto's import takes about 7 GB of memory. A project in a city
whose tiles are not made opens on a place that is not covered.

`just prepare` with no city, or with a city that has no file in `cities/`, lists the cities there are and stops before
downloading anything.

### Add a city

A city is one configuration file, `cities/<id>.toml`, checked in. `just prepare <id>` reads it, and
`cities/toronto.toml` is an example. The app offers the city once it is also in the catalogue of
`crates/util/cityloom_util_place_model/src/area.rs`, with its name in both languages, and has its cache step in
`.github/workflows/postsubmit.yml`, which prepares its tiles for the deploy. Its keys:

- `id`: the file's name, which is also the archive's area name: 1 to 64 lower-case letters, digits and hyphens.
- `extract_url`: the `http://` or `https://` address of the city's OpenStreetMap extract. Its last part, a plain file
  name ending in `.osm.pbf`, is the extract's name in `data/`. Two cities share an extract only by giving the same
  address.
- `more_extract_urls`: optional. Further extracts, for a city that lies in more than one province, as
  Ottawa-Gatineau does. Each is cut to the city's box and the pieces merged.
- `tiles`: the folder of its tiles in `web/data`, `metro-<id>`. Montréal's file has no such key: its folder is `metro`.
- `[grid]`: the tiles, in degrees. `west` and `south` are the south-west corner of tile `0_0`; `tile_width` and
  `tile_height` the size of a tile's core; `columns` and `rows` the number of tiles, west to east and south to north.
  The grid must lie on the earth and hold at least one tile.
- `[margin]`: how far a tile reaches past its core, in degrees, `lon` and `lat`. Each must be at least the 400 m an area
  reaches from its centre, measured at the grid's edge nearest a pole.
- `prebuilt`: `false` for a metropolitan area whose tiles the deploy does not make; left out, `true`. A place in such an
  area has its streets fetched when it is first asked for. The app's catalogue names only pre-built cities.
- `[listed]`: the rectangle, `west`, `south`, `east` and `north` in degrees, in which `just places` lists places, when
  that is more than the grid; left out, the grid. Montréal's reaches north of its tiles.

Every metropolitan area of Canada has a file, most with `prebuilt = false`. To build one of them ahead of time, remove
that line and add the rest of what a new city needs, above.

Each city keeps its own extract, its own work folder, `data/metro-work/<id>`, its own tiles, `web/data/metro-<id>`, and its own
archive, `data/<id>.citymodel`. A file that misses a key, has one it does not know or fails a
check is refused before anything is downloaded, with the file and the key named. The builder's test
`every_city_file_loads` (`bazel test //crates/streets/cityloom_streetmodel_builder:city`) loads every file of `cities/`, so a new city is
checked with the other tests.

Opening a place needs the road tiles: without them no place opens, the default one included, and the page that opens it says the place is not covered.

## Tests and formatting

```sh
just db            # a throwaway Postgres in Docker for the server's tests and the account spec
just test          # every crate's tests, and a wasm32 build of the code the host tests do not compile; needs `DATABASE_URL`
just e2e           # runs the three tiers of Playwright tests in tests/e2e/, over what Bazel builds for them (`just e2e-ui`, `just e2e-integration` and `just e2e-archive` run one each); the integration tier needs `DATABASE_URL`
just check         # check-format, then Clippy; no tests
just format        # rustfmt and Prettier
just check-format  # the same, without changing anything
```

Each feature of the editor is a crate of its own, so `just test-host cityloom_street` tests one alone;
[Testing one feature crate](testing/index.md#testing-one-feature-crate) says which tests are elsewhere.

CI is two workflows. `.github/workflows/presubmit.yml` checks every pull request and `.github/workflows/postsubmit.yml` checks `main` in full once the
pull request is merged, then deploys it. Both run `just check-format`, the Rust tests and checks (presubmit only for the crates the change touches, postsubmit for every crate) and the browser tests with compiler warnings denied (Bazel's `--config=ci`), so a new compiler warning fails
them; presubmit leaves out the E2E tier (the packed archive) and all but the smoke tests of the UI and integration tiers, which only postsubmit runs. A workflow of its own, `.github/workflows/docs.yml`, checks and builds this documentation (what `just docs-build` runs) when a change
touches `Documentation/site/`, and publishes it to GitHub Pages from main. For a change to documentation alone, presubmit runs only its formatting job and postsubmit does not start. A Postgres service runs for presubmit's `Rust integration tests` and `Browser tests` jobs and postsubmit's Rust and
browser integration jobs; presubmit's Unit tests have none. A pull request, apart from the integration pull request, does not raise the version in
`version.bzl`: its description asks for a release on a line `Release: patch`, `minor`, `major` or
`none`. The batch that merges it raises the version on its integration pull request, where CI requires the higher
version. That pull request is titled `Release <version>: CLM-<a>, CLM-<b>`, or `Release: CLM-<a>` when there is no new
version. `none` is for a change made only of documentation and CI configuration (`CI_CONFIGURATION` in
`scripts/ci/ci_changes.py`: `.github/`, `scripts/ci/`, `scripts/check-version.sh` and `.claude/`).

[Testing](testing/index.md) says which level a test belongs to and where a new one goes, and
[What must pass before a merge](testing/when-tests-run.md#what-must-pass-before-a-merge) says what must pass before a
merge.

`just db` starts the Postgres in a container named `cityloom-db` on 127.0.0.1:55432 and prints the line to run:
`export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/cityloom`. The server's tests and the account spec
(`tests/e2e/tests/account-server.spec.ts`) need it, and say so when it is missing. `just db-stop` removes the container.

## Third-party crates

The third-party crates are declared in `third_party/crates.MODULE.bazel`, each at an exact version, and a lock file in
`third_party/` pins all that they depend on. After an edit of that file, resolve them again and commit what changes:

```sh
just repin                  # every hub
just repin serde            # that crate alone
just repin getrandom@0.3.4  # one of two versions of a crate
```

Renovate opens the pull requests that update the crates and the Bazel modules (`renovate.json`). CI fails on a lock
that is not up to date.

## Your editor

`just rust-analyzer`, run once, writes VS Code's rust-analyzer settings in `.vscode/`, which ask Bazel for the crates.

## Disk space

Bazel keeps each worktree's build output outside it. Before you remove a worktree, run `bazel clean --expunge` in it.
The results that worktrees share are in `~/.cache/cityloom-bazel`, which Bazel keeps under 10 GB.

## In containers

CI builds and tests in four toolchain images, `cityloom-rust`, `cityloom-js`, `cityloom-docs` and `cityloom-e2e`, which
[`landovskis/build`](https://github.com/landovskis/build) makes. `just images` builds them here, from the release of
`landovskis/build` that `.github/workflows/images.yml` pins and with the versions CI uses (`RUST` and `WASM_BINDGEN` of
`MODULE.bazel`, and Playwright's lock). It downloads `landovskis/build` over HTTPS and needs Docker with `buildx`:

```sh
just images        # all four; cityloom-rust is built before cityloom-e2e, which starts from it
just images docs   # or only the ones named
```

The images hold no Bazel: each CI job that builds Rust installs Bazelisk and the tools Bazel needs first
(`.github/actions/bazel`). On your machine, run the `just` recipes directly. The documentation needs only Node, so the
docs image can build and serve it without installing Node on the host. Each checkout gets a volume of its own for the
packages, named after its folder and a checksum of its path. Set the prefix once in the shell, at the checkout's root:

```sh
v=cityloom-$(basename "$PWD" | tr -c 'A-Za-z0-9_.\n-' '-')-$(pwd -P | cksum | cut -d ' ' -f 1)
```

Build the documentation site in English and fr-CA:

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD":/src -v "$v-website-node-modules":/src/Documentation/site/node_modules -w /src/Documentation/site cityloom-docs sh -c 'npm ci && npm run build'
```

Serve the documentation site with live reload on http://localhost:3000/cityloom/. As with `just docs`, the port is open
on the host's loopback only, and the server shows one language at a time: add `--locale fr-CA` after `--host 0.0.0.0`
for the French site.

```sh
docker run --rm -it --user "$(id -u):$(id -g)" -p 127.0.0.1:3000:3000 -v "$PWD":/src -v "$v-website-node-modules":/src/Documentation/site/node_modules -w /src/Documentation/site cityloom-docs npm run start -- --host 0.0.0.0
```

`--user` makes the files the container writes into the checkout belong to you. You need it on Linux. Before you remove a
worktree, remove its volumes, with `v` set as above:

```sh
docker volume ls -q --filter "name=^$v-" | xargs docker volume rm
```

## Accounts and deployment

The server reads its settings from the environment; `.env.example` lists every variable with how to make a key. The
account side needs `BASE_URL`, `DATABASE_URL`, `COOKIE_KEY`, `DATA_KEYS`, `DATA_KEY_CURRENT` and `LOOKUP_KEY`; a
provider is offered only when all of its variables are set. Without the account variables the site is served and
`/auth/*` and `/api/*` answer 503. `/api/work` has its own rate limit, `WORK_RATE_PERIOD_SECS` (default 1) and
`WORK_RATE_BURST` (default 60), apart from the sign-in routes' `AUTH_RATE_*`. So have `/api/share`
(`SHARE_RATE_PERIOD_SECS`, default 1; `SHARE_RATE_BURST`, default 30), `/api/area` (`AREA_RATE_PERIOD_SECS`,
default 2; `AREA_RATE_BURST`, default 20) and `/api/transit` (`TRANSIT_RATE_PERIOD_SECS`, default 2;
`TRANSIT_RATE_BURST`, default 20). `CITYLOOM_PLACES` is the folder `just places metro-areas` makes
(`data/metro-areas`): the server gives its `places.json` to the home page and imports new areas from its cuts. Without it,
only the three cities can be chosen.

Register the redirect URL `https://cityloom.app/auth/{osm|google|microsoft|apple}/callback` with each provider.

Back up `DATA_KEYS` and `LOOKUP_KEY` in a password manager: losing them loses all the data. To rotate a master key, in this
order:

1. Add the new key to `DATA_KEYS` (keep the old one) and set `DATA_KEY_CURRENT` to the new id. Deploy, and wait until
   the server runs with these values.
2. Run `cityloom_api rewrap`. It prints `resealed N data keys`. Run it again until it prints
   `resealed 0 data keys`.
3. Only then remove the old key from `DATA_KEYS`, and deploy.

The order matters: a server still running with the old current key keeps wrapping new users under the old key, and
`rewrap` does not see users created after it started. Removing the old key then leaves those accounts impossible to
open, and their data is lost. On Railway, open a shell in the running service with `railway ssh` and run
`/app/cityloom_api rewrap` (the image's `WORKDIR` is `/app`; the service's variables are already in the
environment). To rotate the lookup key, set `OLD_LOOKUP_KEY` to the old one, `LOOKUP_KEY` to the new one, stop the server and
run `cityloom_api rehash`: a sign-in during the run could create a duplicate account. It prints how many identities
it checked, how many it rehashed and how many were already on the new key.

`just deploy` builds the wasm, the server and the worker for Linux (`x86_64-unknown-linux-musl`), refuses a server that holds the
fake provider, publishes the cities' tiles and the places of Canada's metropolitan areas as container images, and uploads the rest of
`web/` and the server to the `cityloom` service on Railway, then the worker to the `cityloom-worker` service. Both
services must exist: `cityloom-worker` has no address, `DATABASE_URL` referring to the Postgres service's, and
`TRANSITLAND_API_KEY` for the transit feeds and `SITE_URL`, the site's address, for the transit facts of its tiles. The image reads the places from `CITYLOOM_PLACES=/app/places`; make them first with
`just places metro-areas` (needs osmium-tool), which downloads Geofabrik's extracts of nine provinces, about 4.5 GB,
unless `data/` has them.
It needs Bazel, which fetches zig, the C compiler and linker of the static server, Node and Docker. When the tiles or the places have changed, log in first with an account that may write the
packages of `landovskis`: `docker login ghcr.io`. `just check-no-fake` runs the same check on a
release build, as CI does.

Deleting an account removes its rows at once. Copies in backups expire with Railway's retention.

### Manual checks, once per provider

Run these after registering a provider (see `.env.example` for its variables), with a browser that has no session.

1. Sign in from the map page. You land on the Account page, the storage choice is shown with nothing selected, and the
   header shows your name.
2. Choose where your work is kept, sign out, and sign in again: the same account, the choice kept.
3. Link a second provider, sign out, sign in with the second one: the same account. Unlink the first; the last sign-in
   has no Unlink button.
4. Cancel at the provider's consent page: the page says "Sign-in cancelled." and nothing was created.
5. Look at the server's logs: they hold paths, statuses, providers and outcomes, and no email, token or cookie.
6. Delete the account from its page: the confirmation is in the page, not a dialog; afterwards signing in with the same
   provider asks for the storage choice again.
7. On Railway, confirm that the rightmost entry of `X-Forwarded-For` is the client's address: the rate limit counts
   that entry. From a shell on your machine run
   `for i in $(seq 1 25); do curl -s -o /dev/null -w '%{http_code} ' -H "X-Forwarded-For: 10.0.0.$i" https://cityloom.app/auth/google/start; done`
   (a different made-up leftmost address each time): the last codes must be 429 (burst 20), because the proxy appends
   your real address and that is the key. A request from another network (a phone on mobile data) at the same moment
   must still be answered 303. If the 429 never comes, or the other network is limited too, Railway's proxy does not
   append the address the way the server assumes; stop and look at `client_address` in `server/cityloom_api/src/app.rs`.
8. Choose “Store my work on the server” on the Account page, edit a street, and open the site on a second device signed
   in to the same account: the street shows the edit after the tab is shown again.

Apple: sign in, sign out, and sign in again without removing the app from your Apple ID: the name stays (Apple sends it
only the first time). Hide-my-email gives a relay address as the label. The token exchange must succeed with the client
secret in the body (`client_secret_post`), and Apple must accept `openid` in the scope.
Microsoft: sign in once with a personal account and once with a work or school account: two separate identities.
Google: until the consent screen is verified, Google shows an "unverified app" warning; that is expected.
Key rotation: `rewrap` only after the server runs on the new current key, repeated until it prints `resealed 0 data keys`, and the old key removed last; `rehash` needs the server stopped (see above). Check the printed line.

## The Temporal server

The background jobs are to move to a self-hosted Temporal server, the Railway service `cityloom-temporal`, built from
`deploy/temporal/`; nothing uses it yet. It has no public address and no authorizer: only the project's private network reaches it. It keeps
its data in two databases of the site's Postgres, `temporal` and `temporal_visibility`, which it makes and migrates at
each start (`deploy/temporal/start.sh`).

### First set-up

1. As `postgres`, on the site's database, list the roles and databases with `\du` and `\l`. The next step revokes
   `connect` on the site's database from `PUBLIC`: any other role that is not a superuser and has no grant of its own on
   that database would be locked out. Grant it `connect` first.
2. Run `deploy/temporal/role.sql` once, as the Postgres superuser, on the site's database, with the new role's password
   in the environment variable `TEMPORAL_PASSWORD`. Never pass it as `-v password=`, which puts it on the command line.
   It needs `psql` 15 or later (for `\getenv`).

   The password must be letters and digits only, such as the output of `openssl rand -hex 32`: keep it for step 4.
   Temporal writes it unescaped into its configuration file, so a `"` or a `\` in it stops the server at its start, and
   nothing says so before. Do not press Enter at an empty prompt: the script would then make a role with no password,
   and cannot be run again, since the role exists (set the password with `\password temporal` instead).

   ```sh
   read -rs TEMPORAL_PASSWORD && export TEMPORAL_PASSWORD
   psql -v ON_ERROR_STOP=1 -h <host> -p <port> -U postgres -d <site database> -f deploy/temporal/role.sql
   unset TEMPORAL_PASSWORD
   ```

   It makes the role `temporal` (it may log in and make databases, with at most 40 connections).

3. Check that the role cannot reach the site's data: this must answer `f` (false).

   ```sql
   select has_database_privilege('temporal', '<site database>', 'connect');
   ```

4. Create the service `cityloom-temporal` on Railway with these variables:

   | Variable         | Value                                     |
   | ---------------- | ----------------------------------------- |
   | `POSTGRES_SEEDS` | The Postgres host, on the private network |
   | `DB_PORT`        | Its port (5432 if unset)                  |
   | `POSTGRES_USER`  | `temporal`                                |
   | `POSTGRES_PWD`   | The password of step 2                    |

5. Deploy it with `just deploy-temporal` (needs the Railway CLI, logged in). No workflow deploys it.
6. After the first start, read its log, and check that the role holds at most 28 connections:

   ```sql
   select count(*) from pg_stat_activity where usename = 'temporal';
   ```

### Settings that are fixed, and upgrades

- The image sets `NUM_HISTORY_SHARDS=512`. It is permanent: once the server has started on its databases, it cannot be
  changed.
- Upgrade one minor version at a time. Change the two `FROM` tags of `deploy/temporal/Dockerfile` (the server and
  `admin-tools`, of the same release) and the `temporalio/admin-tools` tag pinned in `scripts/temporal-image-test.sh`,
  run `just temporal-image-test` (Docker; no CI job runs it), then `just deploy-temporal`. The start script migrates the
  schema. Dependabot does not watch these tags.
- Redeploying the server may run the old and the new one at once for a short time. They can then contend for the history
  shards, and together approach the role's limit of 40 connections. This has not been tested.

### Rotate the role's password

1. As `postgres`, in `psql`, run `\password temporal` and type the new password, again letters and digits only (such as
   from `openssl rand -hex 32`: a `"` or a `\` stops the server at its start). `psql` sends only its hash, so the
   password is not in Postgres's log or in your shell's history.
2. Set `POSTGRES_PWD` on `cityloom-temporal` to the new password and redeploy the service. Do this at once: until then
   the server cannot open new connections.

## This documentation

```sh
just setup-docs  # install this documentation's packages (once)
just docs        # serve the site with live reload
just docs-build  # build both languages into Documentation/site/build
```

The English pages are in `Documentation/site/docs/` and the French ones in
`Documentation/site/i18n/fr-CA/docusaurus-plugin-content-docs/current/`, each with the User Guide in `user-guide/` and the Software pages in `software/`. A page exists in both
languages.
