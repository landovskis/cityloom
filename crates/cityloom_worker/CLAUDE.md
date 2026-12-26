# `cityloom_worker`

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

The background jobs, a program and a Railway service (`cityloom-worker`) of their own. It serves only `GET /health` and holds no encryption key: it uses `cityloom_store`'s `PgJobs`. The jobs are Temporal workflows on a self-hosted server (`deploy/temporal/`), run by a worker in this process. Not built to wasm. `cargo run -p cityloom_worker` runs it, against `temporal server start-dev`.

- Variables: `DATABASE_URL`, `TEMPORAL_ADDRESS` (`host:port` or a URL), `PORT` (8080), `TRANSITLAND_API_KEY` and `RUST_LOG`. Unset or blank counts as unset. Without a usable `DATABASE_URL` or `TEMPORAL_ADDRESS` it says why, serves `/health`, runs no job and waits to be stopped: exiting would only have Railway start it again (`deploy/worker.railway.json`: restart `ALWAYS`, health check `/health`).
- `lib.rs` `run`: the health server, then `db::spawn_migrations`, then connect, namespace, schedules, one trigger of each purge that is not paused (once for each start of the program; never `transit-refresh`), and the worker. A failure is logged and tried again in the program (1 s doubling to 30 s). The program exits 1, for Railway to start it again, only when the health port cannot be opened, the health server ends, or a worker asked to shut down has not within 10 s (seen when the server lost the namespace). On SIGTERM a worker that takes longer is left, and the exit is 0.
- `/health` is 200 while the process runs: `database` (`waiting`, `ready`), `temporal` (`off`: no address; `disconnected`; `connected`) and `jobs`, each with its `last_run` (`at`, `succeeded`) and `next_run`, empty unless connected. Read every 60 s; when a schedule or the namespace is gone, they are made again.
- Logs (`logging.rs`): `RUST_LOG` says how much (`info` without it), of an allow list of targets it cannot widen: `cityloom_*`, `sqlx`, `temporalio_sdk`, `temporalio_workflow`, `temporalio_common`, and of the SDK's core only why a workflow task failed (non-determinism among them). The rest of its client, its core and the transport carries the server's address. An SDK upgrade has to read their log calls again. Errors logged here are fixed words and gRPC codes.
- Run timeouts: the purges 2 h, `transit-refresh` 48 h. A run that keeps failing its workflow task then ends `TimedOut` and shows as failed; without one it would run for ever and every later run be skipped.
- Jobs: `share_purge.rs` and `session_cleanup.rs` (daily, expired shares' bodies then markers, and expired sessions), `transit.rs` (weekly). `temporal.rs` has the schedules; whether one is paused stays as the operator left it.
- Deploy: `deploy/worker.Dockerfile`, uploaded after the API by `scripts/deploy-upload.sh`.
- Tests: `tests/jobs_db.rs` needs a Postgres (`just db`). `tests/temporal_dev.rs` needs a server named by `TEMPORAL_ADDRESS` and without one skips, as in CI. The others use fakes; no test starts or downloads a server.

## Transit feeds (`transit.rs`)

- Schedule: `transit-refresh`, Monday 04:00 America/Toronto (the server knows the daylight time). No pass at start-up: a deploy fetches nothing. The workflow refreshes one feed at a time, then purges.
- A refresh makes one Transitland call per feed (`feed_versions?feed_onestop_id=<id>&limit=1`, the key in an `apikey` header), 25 a week. A version whose `sha1` is kept is skipped; any other is downloaded from the agency's address (never Transitland's own download, which needs a paid plan), capped at `MAX_FEED_BYTES`, hashed with SHA-256 and kept. A feed that fails keeps the version before it and is logged by its feed id and an error kind; the others go on.
- Retention: 24 calendar months (`cityloom_transitmodel::retention_cutoff`); the purge after each refresh keeps each feed's newest version, however old.
- Key: `TRANSITLAND_API_KEY` (`Settings`), a `TransitKey` whose `Debug` is redacted; `TransitError` holds kinds only, never an address or the key. Without a key the worker logs that transit data is off and the workflow finds no feeds; its schedule exists all the same.
