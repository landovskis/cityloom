# `cityloom_worker`

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

The background jobs, a program and a Railway service (`cityloom-worker`) of their own. It serves nothing, has no port and holds no encryption key: it uses `cityloom_store`'s `PgJobs`. Not built to wasm. `bazel run //crates/cityloom_worker:cityloom_worker` runs it.

- Variables: `DATABASE_URL` and `TRANSITLAND_API_KEY` (and `RUST_LOG`; without it the filter is `info`). Unset or blank counts as unset. Without a usable `DATABASE_URL` it says why and waits to be stopped: exiting would only have Railway start it again (`deploy/worker.railway.json`: restart `ALWAYS`).
- `start` makes no connection: each job waits for `db::spawn_migrations` (`ready`).
- `jobs`: expired sessions and expired shares (bodies, then markers), each at once and then daily.
- Deploy: `deploy/worker.Dockerfile`, uploaded after the API by `scripts/deploy-upload.sh`.
- Tests: `tests/jobs_db.rs` needs a Postgres (`just db`); the others use fakes.

## Transit feeds (`transit.rs`)

- Schedule: a task of the worker, `transit::spawn_refresh` (started by `start` once the migrations have run, `ready`), not Railway's cron: the worker is running anyway for the purges. It sleeps until `next_run` (Monday 04:00 America/Toronto, the daylight-time rule written out in `transit.rs`: no tz database), refreshes, and repeats. No pass at start-up: a deploy fetches nothing.
- A refresh makes one Transitland call per feed (`feed_versions?feed_onestop_id=<id>&limit=1`, the key in an `apikey` header), 25 a week. A version whose `sha1` is kept is skipped; any other is downloaded from the agency's address (never Transitland's own download, which needs a paid plan), capped at `MAX_FEED_BYTES`, hashed with SHA-256 and kept. The download waits in a temporary file, so the worker needs a writable temp directory on disk with up to 256 MiB free (a memory-backed `/tmp` loses the memory saving). A feed that fails keeps the version before it and is logged by its feed id and an error kind; the others go on.
- `refresh` fetches every feed, then purges, then loads, last so that a load that kills the process stops no fetch. It loads each feed's newest kept version (`cityloom_transitmodel_builder`'s `load.rs`), whatever its fetch did, unless this `LOADER_VERSION` or a newer one has loaded or refused it, so the first load is the Monday after a deploy. A try is committed before the read (`begin_load`); a version with 2 unfinished tries at this `LOADER_VERSION` is given up (logged, counted `load_failed`). A refused feed is recorded (`transit_loads.failed_at`, `error`) and keeps the older schedule; a failure of the database or our disk, or a panicked task, records no refusal, takes its try back (`undo_load`, which a database that is down also fails) and is tried next week. The load writes the zip and the stop-time bucket files (20 bytes a row, up to 1 GB at the row limit) to a temporary directory, so size the temp disk for both; the transform holds the trips, stops, shapes and patterns in memory.
- Retention: 24 calendar months (`cityloom_transitmodel::retention_cutoff`); the purge in each refresh keeps each feed's newest version, however old.
- Key: `TRANSITLAND_API_KEY` (`Settings`), a `TransitKey` whose `Debug` is redacted; `TransitError` holds kinds only, never an address or the key. Without a key the worker logs that transit data is off; without a database no job runs.
