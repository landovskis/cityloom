# `cityloom_worker`

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

The background jobs, a program and a Railway service (`cityloom-worker`) of their own. It serves nothing, has no port and holds no encryption key: it uses `cityloom_store`'s `PgJobs`. Not built to wasm. `bazel run //crates/cityloom_worker:cityloom_worker` runs it.

- Variables: `DATABASE_URL`, `TRANSITLAND_API_KEY` and `SITE_URL` (and `RUST_LOG`; without it the filter is `info`). Unset or blank counts as unset. Without a usable `DATABASE_URL` it says why and waits to be stopped: exiting would only have Railway start it again (`deploy/worker.railway.json`: restart `ALWAYS`).
- `start` makes no connection: each job waits for `db::spawn_migrations` (`ready`).
- `jobs`: expired sessions and expired shares (bodies, then markers), each at once and then daily.
- Deploy: `deploy/worker.Dockerfile`, uploaded after the API by `scripts/deploy-upload.sh`.
- Tests: `tests/jobs_db.rs` needs a Postgres (`just db`); the others use fakes.

## Transit facts (`facts.rs`, `tiles.rs`)

- `FactsJob` computes what the schedules say of each unit (`cityloom_transitmodel_builder`'s `aggregate.rs`) and keeps it, gzipped, through `FactsRepo`. A unit is a tile of the metro areas of `CITIES`, fetched from the site (`SITE_URL`), or a kept area.
- After each weekly refresh: every tile, then every area. Hourly (`spawn_new_areas`, with or without a Transitland key): only the areas with no facts, and the schedules are loaded only when there is one. One run at a time (a lock, which the feed refresh takes too), one unit at a time, each on a blocking thread; the schedules are loaded once a run and shared.
- A unit whose stamp is the kept one is left alone: SHA-256 of `FACTS_VERSION`, each feed's `feed:version` and the unit's data (the tile's checksum with `IMPORTER_VERSION`, or the area's tile bytes). A change to the computation alone computes nothing again until `FACTS_VERSION` or one of those changes.
- A tile with no street and no junction keeps nothing; an area is kept even so, so that the catch-up does not take it up again. A city with no `index.json` is skipped. A unit that fails is logged and the others go on; an area that cannot be read or panics the computation is left out of the hourly runs until the weekly run or a restart (a database failure is retried). A fetched tile whose SHA-256 does not match the index's checksum fails. With no schedule loaded at all, the tiles are left as they are. A kept area is logged by its date alone, never its position or its `area` key.
- `SITE_URL`: the site's address, no path (as the server's `BASE_URL`). Without a usable one the tiles are skipped with a warning (and one at start-up: an unusable one always, an unset one only with a Transitland key); the areas are still computed. Fetches time out, are capped in size and follow redirects on the site's host only.

## Transit feeds (`transit.rs`)

- Schedule: a task of the worker, `transit::spawn_refresh` (started by `start` once the migrations have run, `ready`), not Railway's cron: the worker is running anyway for the purges. It sleeps until `next_run` (Monday 04:00 America/Toronto, the daylight-time rule written out in `transit.rs`: no tz database), refreshes, and repeats. No pass at start-up: a deploy fetches nothing.
- A refresh makes one Transitland call per feed (`feed_versions?feed_onestop_id=<id>&limit=1`, the key in an `apikey` header), 25 a week. A version whose `sha1` is kept is skipped; any other is downloaded from the agency's address (never Transitland's own download, which needs a paid plan), capped at `MAX_FEED_BYTES`, hashed with SHA-256 and kept. The download waits in a temporary file, so the worker needs a writable temp directory on disk with up to 256 MiB free (a memory-backed `/tmp` loses the memory saving). A feed that fails keeps the version before it and is logged by its feed id and an error kind; the others go on.
- `refresh` fetches every feed, then purges, then loads, last so that a load that kills the process stops no fetch. It loads each feed's newest kept version (`cityloom_transitmodel_builder`'s `load.rs`), whatever its fetch did, unless this `LOADER_VERSION` or a newer one has loaded or refused it, so the first load is the Monday after a deploy. A try is committed before the read (`begin_load`); a version with 2 unfinished tries at this `LOADER_VERSION` is given up (logged, counted `load_failed`). A refused feed is recorded (`transit_loads.failed_at`, `error`) and keeps the older schedule; a failure of the database or our disk, or a panicked task, records no refusal, takes its try back (`undo_load`, which a database that is down also fails) and is tried next week. The load writes the zip and the stop-time bucket files (20 bytes a row, up to 1 GB at the row limit) to a temporary directory, so size the temp disk for both; the transform holds the trips, stops, shapes and patterns in memory.
- Retention: 24 calendar months (`cityloom_transitmodel::retention_cutoff`); the purge in each refresh keeps each feed's newest version, however old.
- Key: `TRANSITLAND_API_KEY` (`Settings`), a `TransitKey` whose `Debug` is redacted; `TransitError` holds kinds only, never an address or the key. Without a key the worker logs that transit data is off; without a database no job runs.
