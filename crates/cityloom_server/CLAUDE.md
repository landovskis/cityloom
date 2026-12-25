# `cityloom_server`

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

Workspace binary and library, not built to wasm (`just test` type-checks wasm with `--exclude cityloom_server --exclude cityloom_streetmodel_builder`).

## Modules

- `static_files`: static site (`403` for a path leaving `web/`, `400` for a bad escape, ranges, `index.html`).
- `main.rs`: without `RUST_LOG` the filter is `info,osm2streets=off,streets_reader=off` (the importer's own WARN and ERROR lines are noise; a failed import is logged by `area`).
- `config`: env into `Config` (`.env.example`); key fields `Zeroizing`. `AccountSide::Off(OffReason)` when `DATABASE_URL` or a key variable is missing/invalid: `/auth/*` and `/api/*` answer 503, site still served. A database down at start-up is not `Off`: lazy pool, `require_ready` answers 503 until a background task has migrated.
- `crypto`: versioned master keys; per-user data key wrapped under the current master key; AES-256-GCM as `version ‖ nonce ‖ ciphertext ‖ tag`, AD `table.column.<row id>`; identity lookup HMAC.
- `accounts` (rules over a `Repo` trait; `MemoryRepo`), `db` (`PgRepo` seals on write, opens on read; migrations in `cityloom_server/migrations`).
- `session`: `__Host-cityloom-session`, 30 days sliding, refreshed after a day. `flow`: `__Host-cityloom-flow`, encrypted, ten minutes, `safe_return`.
- `providers`: one OpenID Connect client for OpenStreetMap, Google, Microsoft, Apple. `apple.rs` signs/renews Apple's client secret; `microsoft.rs` checks the issuer against the token's own tenant.
- `auth`, `api` (`api/work.rs` is `/api/work`, see `crates/cityloom_sync/src/sync/CLAUDE.md`).
- `work`: rules over metadata, no I/O (`Put`, `plan_batch`, `Ask`); `db/work.rs` is `WorkRepo`. Migration `0002_work.sql`: `users.work_rev`, `users.work_epoch` (new each time storage is turned on), `work` table (row per `(user, kind, key)`, tombstone flag, purged after 90 days). Migration `0003_work_project_kind.sql` lets `work.kind` be `project` (`Kind::Project`; the key is the project id; other kinds' keys may carry a `<project>:` prefix, bare ones are the `first` project's; no row is rewritten, the AD stays `work.<kind>.<key>.<user_id>`). Migration `0004_work_milestone_kind.sql` adds `milestone` (`Kind::Milestone`, a design milestone: one record holding a snapshot of a project's work, key `<id>` for the first project, `<project>:<id>` otherwise; a record may be up to `MAX_RECORD_BYTES`, 1 MiB, and an account holds `MAX_SEALED_BYTES`, 16 MiB). Migration `0007_work_presentation_photo_kinds.sql` adds `presentation` and `photo` (CLM-125). Migration `0008_work_standards_kind.sql` adds `standards` (`Kind::Standards`, a project's standards profile, CLM-113: key `current` for the first project, `<project>:current` otherwise).
- `share`: shared designs (#221), rules over the token and metadata, no I/O; `db/share.rs` is `ShareRepo`; `api/share.rs` the routes (see below).
- `area`: the streets of a place, kept for good (`Kept`, `AreaRepo`); `db/area.rs` is `AreaRepo`; `api/area.rs` is the route (see below). Migration `0009_areas.sql`: `areas`, a row per position and data date, the first one kept wins, `tile` remade only by a newer importer. Public OpenStreetMap data: not sealed, no account, and nothing of a person's in the table or its logs.
- `transit`: the weekly run of the transit feeds' refresh (CLM-137); see below. The feeds and versions are `cityloom_transitmodel`, the fetching is `cityloom_transitmodel_builder` (both in `crates/transit/`), and `db/transit.rs` is its `TransitRepo`. Migration `0010_transit_feeds.sql`: `transit_feed_versions`, a row per feed and Transitland version, the zip in `body` (`bytea`). Public data: not sealed, no account.
- `app`: router, Origin check on changes, `require_ready`, request logs without queries (and without a share's token: `loggable_path`). Rate limits keyed on the rightmost `X-Forwarded-For` (Railway's proxy appends it; `client_address`): `/auth` `AUTH_RATE_PERIOD_SECS`/`AUTH_RATE_BURST` (6 s, 20); `/api/work` own limiter `WORK_RATE_PERIOD_SECS`/`WORK_RATE_BURST` (1 s, 60); `/api/share` own limiter `SHARE_RATE_PERIOD_SECS`/`SHARE_RATE_BURST` (1 s, 30); `/api/area` own limiter `AREA_RATE_PERIOD_SECS`/`AREA_RATE_BURST` (2 s, 20). `tests/e2e/playwright.config.ts` raises the bursts.
- `fake_provider`: feature `test-provider` only, never in a release (`scripts/check-no-fake.sh`); tests pick who signs in with the `fake-login` cookie.

## Shared designs (`share.rs`, migration `0005_shares.sql`)

- `POST /api/share` (signed in, Origin-checked) takes the share document as the browser made it (`kind` `cityloom-share`, integer `format_version` 1; a higher one is `422 newer`, anything else `400`, over `share::MAX_BODY_BYTES` (1 MiB, `work::MAX_RECORD_BYTES`) `413 {"error":"too-large","limit":"share"}`), keeps it 90 days (`RETENTION_DAYS`) and answers `201 {token, expires_at}`. An account holds at most 50 live shares (`MAX_LIVE_SHARES`, `409 full`) and makes at most 100 in any 24 hours, deleted ones too (`MAX_SHARES_PER_DAY`, `409 {"error":"too-many-today","limit":100}`), so a make-and-delete loop cannot pile up markers; both are counted under the account's row lock over indexes the markers do not grow (`shares_live`, partial on `body is not null`; `shares_user_created`, migration `0006_share_bounds.sql`), and the body is sealed before the lock is taken. The log tells the two 409s apart: `too-many-today` at warn, `full` at info, each with the user id and the bound, never a token.
- `GET /api/share` with the token in the `Share-Token` header (`api::share::TOKEN_HEADER`; never in the path or the query, which proxies and edge logs may keep: `/api/share/<token>` is no route, a 404) needs no session: `200` the body as sent, `404 not-found` (no such link, no header, or text that is no token), `410 expired`, `410 deleted`. `Referrer-Policy: no-referrer`; every `/api` answer is `Cache-Control: no-store` and `X-Content-Type-Options: nosniff`.
- `DELETE /api/share` with the token in `Share-Token` (signed in, Origin-checked): the creator's only (`403 not-yours`), `204`; again, `204`. Without `DATABASE_URL` all of these answer 503.
- Token: 32 bytes of `getrandom`, base64url (43 characters); never stored, never logged (the request log holds no header; `app::loggable_path` hides one put in a path all the same; `Token`'s `Debug`). Row found by `lookup`, SHA-256 of the token under the domain `cityloom.share.lookup` (not the identity HMAC: `rehash` could not recompute it without the token). Body sealed under `Token::body_key` (HMAC-SHA256 keyed with the token), AD `share.body.<id>`: no master key or data key opens it, so the database and the server's keys together give nothing without the link. No rotation needed.
- Deleting or expiring drops the body and keeps the row as a marker (`deleted` flag, `expires_at`) until `MARKER_DAYS` (365) past the expiry, so the link says expired/deleted, not not-found. `share::spawn_purge` (once the migrations have run, `ready`, then daily) drops expired bodies and old markers, logging each count (`bodies`, `markers`); a live share without a body is logged at error with its row id (`share`); a read of an expired share drops its body at once. The account's deletion removes its rows (cascade).

## Areas route (`api/area.rs`)

- `POST /api/area` (Origin-checked, no sign-in), body `{"lat": 48.4489, "lon": -68.524, "data": "2026-04-23"}` (`data` optional; at most 1 KB, no other field) answers `200`, the area's `NetworkTile` in JSON with `Area-Checksum: <data date>+i<importer that made the tile>` (`with_importer_version`). The kept gzip is sent as it is when `Accept-Encoding` allows gzip, else unzipped; `Vary: accept-encoding` on both.
- Errors `{"error": …}`: `400 bad-request`, `403 origin`, `404 not-covered`, `410 data-gone` (with `current`, the date of the data there is), `422 no-roads`, `429 too-many` (with the limiter's `Retry-After`), `503 busy`, `503 unavailable`, `504 timeout`; without the database or before the migrations, `503 account-unavailable`, not counted against the limit.
- `CITYLOOM_PLACES` (the folder of `places.json` and `cuts/`, `area::Source`): unset or empty, only kept areas are answered; set and unreadable, the server does not start, even with the account side off. `/data/places.json` is that folder's `places.json` (`static_files`), for anyone, with or without the account side; without the variable it is a 404, never a file of `web/data/`, and nothing else of the folder is served. The deploy ships the folder as the image's `/app/places` and `deploy/Dockerfile` sets the variable, so a deploy needs `just places metro-areas`, and a folder the user `app` cannot read takes the site down. A request answered with a current or newly made area logs no position, and no request logs who asked; a failure's line may name the position, and so does the warning when a kept area cannot be remade, though that request succeeds.

## Transit feeds (`transit.rs`)

- Schedule: an in-server task, `transit::spawn_refresh` (started by `build_account_with_transit` once the migrations have run, `ready`), not Railway's cron, which would need a second service. It sleeps until `next_run` (Monday 04:00 America/Toronto, the daylight-time rule written out in `transit.rs`: no tz database), refreshes, then purges, and repeats. No pass at start-up: a deploy fetches nothing.
- A refresh makes one Transitland call per feed (`feed_versions?feed_onestop_id=<id>&limit=1`, the key in an `apikey` header), 25 a week. A version whose `sha1` is kept is skipped; any other is downloaded from the agency's address (never Transitland's own download, which needs a paid plan), capped at `MAX_FEED_BYTES`, hashed with SHA-256 and kept. A feed that fails keeps the version before it and is logged by its feed id and an error kind; the others go on.
- Retention: 24 calendar months (`cityloom_transitmodel::retention_cutoff`); the purge after each refresh keeps each feed's newest version, however old.
- Key: `TRANSITLAND_API_KEY` (`config::transit_key`), a `TransitKey` whose `Debug` is redacted; `TransitError` holds kinds only, never an address or the key. Without a key the server starts and logs that transit data is off; without the account side (no database) it is off too.

## Auth rules

- Logs never hold a token, code, cookie, email, `sub` or label.
- Callback outcomes: `#account=<new|signed-in|linked|already-linked|conflict|cancelled|failed>`; `conflict` adds `&provider=<slug>`.
- A callback with a `state` not the flow cookie's leaves that cookie alone (another tab's live flow).

## Key rotation (`db/rotate.rs`; `cityloom_server rewrap|rehash`)

- `rewrap` prints `resealed N data keys`. Order matters: (1) deploy with the new key added and `DATA_KEY_CURRENT` set to it; (2) run it (Railway: `railway ssh`, `/app/cityloom_server rewrap`) until it reseals 0; (3) only then remove the old key. A server still on the old current key keeps wrapping new users under it and `rewrap` does not see them.
- `rehash` (only it reads `OLD_LOOKUP_KEY`) needs the server stopped; prints identities checked, rehashed, already on the new key.

## Area archive

- With `CITYLOOM_AREAS` (folder of `.citymodel` files, one per area; several must include `montreal`, `static_files::ROOT_AREA`) and `DATA_ROOT` (writable; both in `.env.example`), start-up unpacks each (`lib.rs::unpack_areas`, `cityloom_streetmodel_builder::archive::unpack_folder`): verifies index trailer and each member's size and SHA-256 (no path taken from the tar), writes to `DATA_ROOT/.unpack-*`, renames to `DATA_ROOT/<area>/` (`metro/` with the `index.json` it writes).
- Marker `.index-sha256` with the same trailer and every file at its size skips the unpack on restart. Any failure (no archive, two of one area, several without `montreal`, bad index, wrong checksum, unwritable folder) is fatal.
- `/data/metro-<area>/` is served from that area's folder, and `/data/metro/` from the only area's or, of several, `montreal`'s, by `static_files::router_with_data` with the existing rules; an area with no archive is a 404, never `web/data/`. Without the variable `web/data/` is served.
- Limits: the deploy still ships the folders, from a public image of each city (`scripts/deploy-tiles.sh`), not this archive; files verified when written, only sizes on restart; bytes after the tar end marker ignored.

## Delivery of the code (`static_files.rs`)

- Scripts, styles, wasm, vendored libs are served under `/v/<build>/…`; `<build>` is a content hash computed by the server (not `build.sh`): metadata pass at most every 2 s on a blocking thread, only for a page or `/v/` address, content hashed only when a file changed. Pages get it wherever the markup writes `{{build}}` (`href="v/{{build}}/app.css"`, `src="v/{{build}}/home.js"`, preloads).
- Relative imports/fetches (`./pkg/…`, wasm beside glue, `./city.js`) resolve under the same prefix, so glue never pairs with another build's wasm. Another build's prefix: 404 `no-store`.
- Versioned URLs: `public, max-age=31536000, immutable`. Pages: filled per request, whole, weak `ETag` (no ranges, no `Last-Modified`; `If-None-Match` weak, lists and `*`; HEAD from the GET); a 304 carries the 200's `Cache-Control`, which keeps the configured `CACHE_CONTROL` (`no-cache` in production).
- New code references must be `v/{{build}}/`; `cityloom_server/tests/static_files.rs` fails on any other and on a reference to a missing file. Exceptions: favicons and `logo-*` svgs by name; `boot.js` is the one script a page names that is not under `v/`; `sw.js` is the second unversioned script.
- Not versioned: `data/` (tile index `max-age=300, stale-while-revalidate=600`; tiles `CACHE_CONTROL`: a cached old tile would persist under a new checksum), `glyphs/`, `fonts/` (one day).
- `scripts/precompress.mjs` (run by `just build` and `scripts/deploy-build.sh` after `build.sh`) writes `.br`/`.gz` beside `web/pkg` and `web/vendor` files (gitignored); sent as is unless older than the file (then that coding is left out and the file compressed on the fly). Other text, the metro `.json` tiles included, is compressed on the fly (full 200 responses only; Range requests stay raw 206).

### The offline worker (`web/sw.js`, CLM-127)

- Served at the root as `/sw.js`, unversioned, with the site's `Cache-Control` as `boot.js` is (`sw_js_is_served_unversioned`): a service worker's scope is the folder it is served from, so under `/v/<build>/` it could not answer for the pages. `present.html` and `map.html` register it as `sw.js?build=<build>` (their `cityloom-build` meta), so a new build installs a new one. It is part of the build hash, as every root script is.
- It writes no cache: the page does (`cityloom_editor` `shared/offline.rs`), one cache per build. The worker answers a GET from the network first and from a cache only when the network fails, so the site online is unchanged.

### Boot failure

- Pages that run the module carry a hidden `#boot-failed` notice in both languages (`data-boot` keys `ui-boot-*`; checked by `shell::tests`), shown by `window.cityloomBootFailed()` (`web/boot.js`: classic script before the entry script, unversioned so it exists when the build's addresses do not).
- The entry script's `onerror` calls it when the entry script or a static import (`city.js`, `mapcanvas.js`) is a 404 (a deploy after the page opened does this to `/v/<old build>/`); each entry script wraps only `import()` and `init()` of the glue in `try … catch` and calls it.
- Home mounts the list of projects (`mount_projects`) and reads no city. The About page (`about.html`) mounts its words first (`mount_about`), the city after roads arrive (`AboutPage::mount_city`, `lib.rs`; `#hero-facts-slot` keeps room for the facts line). Pages are served by the same generic rule (any `*.html` gets its `{{build}}`), so a new page needs no server change.

## Tests

`cityloom_server/tests/`: `auth_flow`, `api`, `db`, `no_plaintext`, `rotate`, `providers`, `static_files`, `unavailable`, `work_api`, `work_db`, `share_api`, `share_db`, `area_api` (with `data/places/`, a one-place folder), `area_db`, `areas`, `data_mount`, `transit` (no database: when the refresh runs), `transit_db`.
