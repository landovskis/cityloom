# Storage (`crates/util/storage`)

The editor uses the sync model and view-model in `src/sync/`. See [the sync notes](src/sync/CLAUDE.md). The server targets use `src/store/lib.rs` and the modules below, relative to `src/store/`.

Loaded when working in this folder; the root `CLAUDE.md` has the project-wide rules.

What the API and the worker share: database, migrations, crypto and the rules over what is kept. No web framework. Not built to wasm. Its tests need a Postgres (`just db`).

## Modules

- `crypto`: versioned master keys; per-user data key wrapped under the current master key; AES-256-GCM as `version ‖ nonce ‖ ciphertext ‖ tag`, AD `table.column.<row id>`; identity lookup HMAC.
- `accounts` (rules over a `Repo` trait; `MemoryRepo`; `SessionPurge`), `db` (`PgRepo` seals on write, opens on read; `PgJobs` is what needs no encryption key: the purges and the transit data; migrations in `migrations/`, run under a database lock, so both programs may start at once).
- `work`: rules over metadata, no I/O (`Put`, `plan_batch`, `Ask`); `db/work.rs` is `WorkRepo`. Migration `0002_work.sql`: `users.work_rev`, `users.work_epoch` (new each time storage is turned on), `work` table (row per `(user, kind, key)`, tombstone flag, purged after 90 days). Migration `0003_work_project_kind.sql` lets `work.kind` be `project` (`Kind::Project`; the key is the project id; other kinds' keys may carry a `<project>:` prefix, bare ones are the `first` project's; no row is rewritten, the AD stays `work.<kind>.<key>.<user_id>`). Migration `0004_work_milestone_kind.sql` adds `milestone` (`Kind::Milestone`, a design milestone: one record holding a snapshot of a project's work, key `<id>` for the first project, `<project>:<id>` otherwise; a record may be up to `MAX_RECORD_BYTES`, 1 MiB, and an account holds `MAX_SEALED_BYTES`, 16 MiB). Migration `0007_work_presentation_photo_kinds.sql` adds `presentation` and `photo` (CLM-125). Migration `0008_work_standards_kind.sql` adds `standards` (`Kind::Standards`, a project's standards profile, CLM-113: key `current` for the first project, `<project>:current` otherwise).
- `share`: shared designs (#221), rules over the token and metadata, no I/O; `db/share.rs` is `ShareRepo`; the routes are the API's `api/share.rs`; `SharePurge` is the worker's side.
- `area`: the streets of a place, kept for good (`Kept`, `AreaRepo`); `db/area.rs` is `AreaRepo`; the route is the API's `api/area.rs`. Migration `0009_areas.sql`: `areas`, a row per position and data date, the first one kept wins, `tile` remade only by a newer importer. Public OpenStreetMap data: not sealed, no account, and nothing of a person's in the table or its logs.
- `db/transit.rs` is the `TransitRepo` of `cityloom_transitmodel_builder`. Migration `0010_transit_feeds.sql`: `transit_feed_versions`, a row per feed and Transitland version, the zip in `body` (`bytea`). `store` sends a row with a binary `COPY` (`db/copy.rs`), the file 1 MiB at a time, on a connection it closes afterwards (a dropped `COPY` would leave a pooled one stuck). Public data: not sealed, no account.
- The schedule read from those files (`db/transit/schedule.rs`, migration `0011_transit_schedule.sql`): `transit_loads` (loaded or refused, by which loader version, and the unfinished tries at loading: `begin_load` counts one, `undo_load` takes it back, a save or a refusal clears them) and twelve tables of the feed's rows (its seasons and each pattern's departures in each among them), all keyed by `version_id` with `on delete cascade`. `save_schedule` replaces the feed's older schedule in one transaction, so a feed has one version's at most; `save_refusal` removes no schedule row and keeps `loaded_at`.
  `PgJobs::schedules` (`db/transit/read_schedule.rs`) reads each feed's loaded version back as the reader made it, in one snapshot; a list the schema does not order is sorted there.
- `facts`: the transit facts of each unit (`FactsRepo`, on `PgJobs` and `PgRepo`; `db/facts.rs`). Migration `0012_transit_facts.sql`: `transit_facts`, a row per `(area, tile)`; a kept area's `area` is `facts::area_key` and its `tile` the data date. Migration `0013_transit_facts_version.sql` adds `version`, the `FACTS_VERSION` a row was computed by (1 for those before it; `has_older`). Public data: not sealed, no account.
- `shutdown`: the SIGINT/SIGTERM both programs stop on.

## Key rotation (`db/rotate.rs`; run as `cityloom_api rewrap|rehash`)

- `rewrap` prints `resealed N data keys`. Order matters: (1) deploy with the new key added and `DATA_KEY_CURRENT` set to it; (2) run it (Railway: `railway ssh`, `/app/cityloom_api rewrap`) until it reseals 0; (3) only then remove the old key. A server still on the old current key keeps wrapping new users under it and `rewrap` does not see them.
- `rehash` (only it reads `OLD_LOOKUP_KEY`) needs the server stopped; prints identities checked, rehashed, already on the new key.
