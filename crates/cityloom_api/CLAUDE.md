# `cityloom_api`

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

Workspace binary and library, the server. What it shares with the worker (database, crypto, rules) is `cityloom_store`; the background jobs are `cityloom_worker`. Not built to wasm (`just test` type-checks wasm with `--exclude cityloom_api --exclude cityloom_store --exclude cityloom_worker --exclude cityloom_streetmodel_builder`).

## Modules

- `static_files`: static site (`403` for a path leaving `web/`, `400` for a bad escape, ranges, `index.html`).
- `main.rs`: without `RUST_LOG` the filter is `info`; a failed import is logged by `area`.
- `config`: env into `Config` (`.env.example`); key fields `Zeroizing`. `AccountSide::Off(OffReason)` when `DATABASE_URL` or a key variable is missing/invalid: `/auth/*` and `/api/*` answer 503, site still served. A database down at start-up is not `Off`: lazy pool, `require_ready` answers 503 until a background task has migrated.
- `session`: `__Host-cityloom-session`, 30 days sliding, refreshed after a day. `flow`: `__Host-cityloom-flow`, encrypted, ten minutes, `safe_return`.
- `providers`: one OpenID Connect client for OpenStreetMap, Google, Microsoft, Apple. `apple.rs` signs/renews Apple's client secret; `microsoft.rs` checks the issuer against the token's own tenant.
- `auth`, `api` (`api/transit.rs` is `/api/transit`, below; `api/work.rs` is `/api/work`, see `crates/sync/cityloom_sync/src/sync/CLAUDE.md`).
- `app`: router, Origin check on changes, `require_ready`, request logs without queries (and without a share's token: `loggable_path`). Rate limits keyed on the rightmost `X-Forwarded-For` (Railway's proxy appends it; `client_address`): `/auth` `AUTH_RATE_PERIOD_SECS`/`AUTH_RATE_BURST` (6 s, 20); `/api/work` own limiter `WORK_RATE_PERIOD_SECS`/`WORK_RATE_BURST` (1 s, 60); `/api/share` own limiter `SHARE_RATE_PERIOD_SECS`/`SHARE_RATE_BURST` (1 s, 30); `/api/area` own limiter `AREA_RATE_PERIOD_SECS`/`AREA_RATE_BURST` (2 s, 20); `/api/transit` own limiter `TRANSIT_RATE_PERIOD_SECS`/`TRANSIT_RATE_BURST` (2 s, 20). `tests/e2e/playwright.config.ts` raises the bursts.
- `fake_provider`: feature `test-provider` only, never in a release (`scripts/check-no-fake.sh`); tests pick who signs in with the `fake-login` cookie.

## Shared designs (`share.rs`, migration `0005_shares.sql`)

- `POST /api/share` (signed in, Origin-checked) takes the share document as the browser made it (`kind` `cityloom-share`, integer `format_version` 1; a higher one is `422 newer`, anything else `400`, over `share::MAX_BODY_BYTES` (1 MiB, `work::MAX_RECORD_BYTES`) `413 {"error":"too-large","limit":"share"}`), keeps it 90 days (`RETENTION_DAYS`) and answers `201 {token, expires_at}`. An account holds at most 50 live shares (`MAX_LIVE_SHARES`, `409 full`) and makes at most 100 in any 24 hours, deleted ones too (`MAX_SHARES_PER_DAY`, `409 {"error":"too-many-today","limit":100}`), so a make-and-delete loop cannot pile up markers; both are counted under the account's row lock over indexes the markers do not grow (`shares_live`, partial on `body is not null`; `shares_user_created`, migration `0006_share_bounds.sql`), and the body is sealed before the lock is taken. The log tells the two 409s apart: `too-many-today` at warn, `full` at info, each with the user id and the bound, never a token.
- `GET /api/share` with the token in the `Share-Token` header (`api::share::TOKEN_HEADER`; never in the path or the query, which proxies and edge logs may keep: `/api/share/<token>` is no route, a 404) needs no session: `200` the body as sent, `404 not-found` (no such link, no header, or text that is no token), `410 expired`, `410 deleted`. `Referrer-Policy: no-referrer`; every `/api` answer is `Cache-Control: no-store` and `X-Content-Type-Options: nosniff`.
- `DELETE /api/share` with the token in `Share-Token` (signed in, Origin-checked): the creator's only (`403 not-yours`), `204`; again, `204`. Without `DATABASE_URL` all of these answer 503.
- Token: 32 bytes of `getrandom`, base64url (43 characters); never stored, never logged (the request log holds no header; `app::loggable_path` hides one put in a path all the same; `Token`'s `Debug`). Row found by `lookup`, SHA-256 of the token under the domain `cityloom.share.lookup` (not the identity HMAC: `rehash` could not recompute it without the token). Body sealed under `Token::body_key` (HMAC-SHA256 keyed with the token), AD `share.body.<id>`: no master key or data key opens it, so the database and the server's keys together give nothing without the link. No rotation needed.
- Deleting or expiring drops the body and keeps the row as a marker (`deleted` flag, `expires_at`) until `MARKER_DAYS` (365) past the expiry, so the link says expired/deleted, not not-found. The worker's daily purge drops expired bodies and old markers; a read of an expired share drops its body at once. The account's deletion removes its rows (cascade).

## Areas route (`api/area.rs`)

- `POST /api/area` (Origin-checked, no sign-in), body `{"lat": 48.4489, "lon": -68.524, "data": "2026-04-23"}` (`data` optional; at most 1 KB, no other field) answers `200`, the area's `TransitTile` in JSON (a `NetworkTile`, with room for the OpenStreetMap bus routes on it, which what reads only streets skips) with `Area-Checksum: <data date>+i<importer that made the tile>` (`with_importer_version`). The kept gzip is sent as it is when `Accept-Encoding` allows gzip, else unzipped; `Vary: accept-encoding` on both.
- An area made today has no bus route: the places builder cuts ways only (a known limit, CLM-136), so the cut it is made from holds no route relation.
- Errors `{"error": …}`: `400 bad-request`, `403 origin`, `404 not-covered`, `410 data-gone` (with `current`, the date of the data there is), `422 no-roads`, `429 too-many` (with the limiter's `Retry-After`), `503 busy`, `503 unavailable`, `504 timeout`; without the database or before the migrations, `503 account-unavailable`, not counted against the limit.
- `CITYLOOM_PLACES` (the folder of `places.json` and `cuts/`, `area::Source`): unset or empty, only kept areas are answered; set and unreadable, the server does not start, even with the account side off. `/data/places.json` is that folder's `places.json` (`static_files`), for anyone, with or without the account side; without the variable it is a 404, never a file of `web/data/`, and nothing else of the folder is served. The deploy ships the folder as the image's `/app/places` and `deploy/Dockerfile` sets the variable, so a deploy needs `just places metro-areas`, and a folder the user `app` cannot read takes the site down. A request answered with a current or newly made area logs no position, and no request logs who asked; a failure's line may name the position, and so does the warning when a kept area cannot be remade, though that request succeeds.

## Transit facts route (`api/transit.rs`)

- `POST /api/transit` (Origin-checked, no sign-in; the data is public), body at most 1 KB with no other field: `{"area": "<city id>", "tiles": ["x_y", …]}` (1 to 4 tiles, each once) or `{"lat", "lon", "data": "YYYY-MM-DD"}` (rounded as `/api/area` rounds it), each with an optional `"have": "<stamp>"`. It only reads what the worker kept (`FactsRepo`).
- `200`: `{"available": false}` when no unit has facts, `{"unchanged": true}` when `have` is the stamp, else `{"stamp", "facts": UnitFacts}`. With several tiles asked for, the stamp is the SHA-256 of the stamps of those found, in request order, joined by line breaks, their lists are concatenated and `source` indexes remapped onto one list without duplicates.
- Two answers are built at once (`app::TRANSIT_AT_ONCE`), from reading the facts to the JSON; a request waits 5 s (`TRANSIT_QUEUE`) for its turn. `unchanged` needs none. This route alone compresses its answers (fastest level).
- Errors: `400 bad-request`, `403 origin`, `429 too-many`, `503 unavailable` (no turn in time, the store is down, or kept facts cannot be read or unpack to more than 32 MiB in all), and `503 account-unavailable` as for `/api/area`. The log never holds a position or an area's key.

## Auth rules

- Logs never hold a token, code, cookie, email, `sub` or label.
- Callback outcomes: `#account=<new|signed-in|linked|already-linked|conflict|cancelled|failed>`; `conflict` adds `&provider=<slug>`.
- A callback with a `state` not the flow cookie's leaves that cookie alone (another tab's live flow).

## Area archive

- With `CITYLOOM_AREAS` (folder of `.citymodel` files, one per area; several must include `montreal`, `static_files::ROOT_AREA`) and `DATA_ROOT` (writable; both in `.env.example`), start-up unpacks each (`lib.rs::unpack_areas`, `cityloom_streetmodel_builder::archive::unpack_folder`): verifies index trailer and each member's size and SHA-256 (no path taken from the tar), writes to `DATA_ROOT/.unpack-*`, renames to `DATA_ROOT/<area>/` (`metro/` with the `index.json` it writes).
- Marker `.index-sha256` with the same trailer and every file at its size skips the unpack on restart. Any failure (no archive, two of one area, several without `montreal`, bad index, wrong checksum, unwritable folder) is fatal.
- `/data/metro-<area>/` is served from that area's folder, and `/data/metro/` from the only area's or, of several, `montreal`'s, by `static_files::router_with_data` with the existing rules; an area with no archive is a 404, never `web/data/`. Without the variable `web/data/` is served.
- Limits: the deploy still ships the folders, from a public image of each city (`scripts/deploy-tiles.sh`), not this archive; files verified when written, only sizes on restart; bytes after the tar end marker ignored.

## Delivery of the code (`static_files.rs`)

- Scripts, styles, wasm, vendored libs are served under `/v/<build>/…`; `<build>` is a content hash computed by the server (not `build.sh`): metadata pass at most every 2 s on a blocking thread, only for a page or `/v/` address, content hashed only when a file changed. Pages get it wherever the markup writes `{{build}}` (`href="v/{{build}}/app.css"`, `src="v/{{build}}/home.js"`, preloads).
- Relative imports/fetches (`./pkg/…`, wasm beside glue, `./city.js`) resolve under the same prefix, so glue never pairs with another build's wasm. Another build's prefix: 404 `no-store`.
- Versioned URLs: `public, max-age=31536000, immutable`. Pages: filled per request, whole, weak `ETag` (no ranges, no `Last-Modified`; `If-None-Match` weak, lists and `*`; HEAD from the GET); a 304 carries the 200's `Cache-Control`, which keeps the configured `CACHE_CONTROL` (`no-cache` in production).
- New code references must be `v/{{build}}/`; `cityloom_api/tests/static_files.rs` fails on any other and on a reference to a missing file. Exceptions: favicons and `logo-*` svgs by name; `boot.js` is the one script a page names that is not under `v/`; `sw.js` is the second unversioned script.
- Not versioned: `data/` (tile index `max-age=300, stale-while-revalidate=600`; tiles `CACHE_CONTROL`: a cached old tile would persist under a new checksum), `glyphs/`, `fonts/` (one day).
- `scripts/precompress.mjs` (run by `//:site`, which `just build`, `scripts/deploy-build.sh` and the browser tests take) writes `.br`/`.gz` beside the `pkg` and `vendor` files (gitignored in `web/`); sent as is unless older than the file (then that coding is left out and the file compressed on the fly). Other text, the metro `.json` tiles included, is compressed on the fly (full 200 responses only; Range requests stay raw 206).

### The offline worker (`web/sw.js`, CLM-127)

- Served at the root as `/sw.js`, unversioned, with the site's `Cache-Control` as `boot.js` is (`sw_js_is_served_unversioned`): a service worker's scope is the folder it is served from, so under `/v/<build>/` it could not answer for the pages. `present.html` and `map.html` register it as `sw.js?build=<build>` (their `cityloom-build` meta), so a new build installs a new one. It is part of the build hash, as every root script is.
- It writes no cache: the page does (`cityloom_editor` `shared/offline.rs`), one cache per build. The worker answers a GET from the network first and from a cache only when the network fails, so the site online is unchanged.

### Boot failure

- Pages that run the module carry a hidden `#boot-failed` notice in both languages (`data-boot` keys `ui-boot-*`; checked by `shell::tests`), shown by `window.cityloomBootFailed()` (`web/boot.js`: classic script before the entry script, unversioned so it exists when the build's addresses do not).
- The entry script's `onerror` calls it when the entry script or a static import (`city.js`, `mapcanvas.js`) is a 404 (a deploy after the page opened does this to `/v/<old build>/`); each entry script wraps only `import()` and `init()` of the glue in `try … catch` and calls it.
- Home mounts the list of projects (`mount_projects`) and reads no city. The About page (`about.html`) mounts its words first (`mount_about`), the city after roads arrive (`AboutPage::mount_city`, `lib.rs`; `#hero-facts-slot` keeps room for the facts line). Pages are served by the same generic rule (any `*.html` gets its `{{build}}`), so a new page needs no server change.

## Tests

`cityloom_api/tests/`: `auth_flow`, `api`, `rotate`, `providers`, `static_files`, `unavailable`, `work_api`, `share_api`, `transit_api`, `area_api` (with `data/places/`, a one-place folder), `areas`, `data_mount`. The database tests are in `cityloom_store/tests/`.
