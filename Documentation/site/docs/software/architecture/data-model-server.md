---
title: "Data model: the server's database"
sidebar_label: "Data model: server"
slug: /architecture/data-model-server
---

# Data model: the server's database

This page describes the Postgres schema that the server (`cityloom_api`) and the worker (`cityloom_worker`) share, as
migrations `0001` to `0012` leave it (`crates/util/storage/migrations/`). Both run them at start-up, one at a time
under a database lock. The paths below are relative to `crates/util/storage/` unless they name another crate. Where
they and the database run is on [How CityLoom runs](./runtime.md); what the browser keeps is on
[Data model: projects](./data-model-projects.md).

## The tables

The database has twenty-one tables. None of `users`, `areas`, `transit_feed_versions` and `transit_facts` refers to
another table.
`identities`, `sessions`, `work` and `shares` refer to `users`, by the foreign key
`user_id references users (id) on delete cascade`. The other thirteen, the transit schedule, refer to
`transit_feed_versions` by `version_id`, also `on delete cascade`; they are drawn under
[Transit feeds](#transit-feeds).

```mermaid
erDiagram
  users ||--|{ identities : "signs in with"
  users ||--o{ sessions : "is signed in on"
  users ||--o{ work : "stores"
  users ||--o{ shares : "made"
  users {
    uuid id PK
    bytea wrapped_key "sealed under a master key"
    smallint master_key_id
    bytea display_name "sealed"
    bytea store_on_server "sealed"
    timestamptz created_at
    bigint work_rev
    bigint work_floor
    uuid work_epoch
  }
  identities {
    bytea lookup PK "HMAC"
    uuid user_id FK
    bytea provider "sealed"
    bytea subject "sealed"
    bytea label "sealed, optional"
    timestamptz created_at
  }
  sessions {
    bytea token_hash PK "SHA-256"
    uuid user_id FK
    timestamptz created_at
    timestamptz last_seen_at
    timestamptz expires_at
  }
  work {
    uuid user_id PK, FK
    text kind PK
    text key PK
    bigint rev
    timestamptz edited_at
    timestamptz changed_at
    boolean deleted
    bytea body "sealed, null when deleted"
  }
  shares {
    uuid id PK
    bytea lookup UK "SHA-256"
    uuid user_id FK
    timestamptz created_at
    timestamptz expires_at
    boolean deleted
    bytea body "sealed under the token's key"
  }
  areas {
    integer lat_e4 PK
    integer lon_e4 PK
    date data_date PK
    bytea osm "gzipped OSM XML"
    bytea tile "gzipped JSON"
    integer importer
    timestamptz created_at
  }
  transit_facts {
    text area PK
    text tile PK
    text stamp
    integer version
    bytea facts "gzipped JSON"
    timestamptz made_at
  }
  transit_feed_versions {
    uuid id PK
    text feed_id "Transitland feed id"
    text transitland_sha1 "unique with feed_id"
    text sha256 "our own hash"
    timestamptz fetched_at
    text source_url
    bigint byte_size
    bytea body "the GTFS zip"
  }
```

Every person has at least one identity. `PgRepo::create_user` (`src/store/db.rs`) inserts the user and the first identity in
one transaction, and `remove_identity` refuses to remove the last one (`Removal::Last`).

The checks:

- `work.kind` is one of `street`, `junction`, `rule`, `area`, `project`, `milestone`, `presentation`,
  `photo` and `standards`.
- `work.key` is 1 to 200 characters long.
- A `work` row is either deleted with no body, or not deleted with a body.
- `shares.lookup` is 32 bytes long.
- A deleted share has no body (`not deleted or body is null`).
- `areas.lat_e4` is between -900,000 and 900,000 and `areas.lon_e4` between -1,800,000 and 1,800,000: a position in
  ten-thousandths of a degree.
- `transit_feed_versions` holds one row for each feed and Transitland version (`unique (feed_id, transitland_sha1)`).
- A `transit_loads` row says that the version was loaded, refused or both (`loaded_at` or `failed_at`, with the
  `loader_version` that did it), that tries at loading it did not finish (`attempt_loader_version` and `attempts`), or
  both.

The indexes, besides the primary keys and `shares.lookup`'s unique one:

- `identities_user_id` on `identities (user_id)`.
- `sessions_expires_at` on `sessions (expires_at)` and `sessions_user_id` on `sessions (user_id)`.
- `work_user_rev` on `work (user_id, rev)`.
- `shares_expires` on `shares (expires_at)`.
- `shares_user_created` on `shares (user_id, created_at)`.
- `shares_live` on `shares (user_id, expires_at)`, partial: only the rows `where body is not null`.
- `transit_feed_versions_feed_fetched` on `transit_feed_versions (feed_id, fetched_at desc)`.

The transit schedule tables have no index beyond their primary keys, which each begin with `version_id`:
`transit_loads (version_id)`, `transit_agencies (version_id, agency_id)`, `transit_routes (version_id, route_id)`,
`transit_stops (version_id, stop_id)`, `transit_patterns (version_id, pattern_id)`,
`transit_pattern_stops (version_id, pattern_id, seq)`, `transit_pattern_timings (version_id, pattern_id, timing)`,
`transit_services (version_id, service_id)`, `transit_service_dates (version_id, service_id, date)`,
`transit_trips (version_id, trip_id)`, `transit_trip_headways (version_id, trip_id, start_s)`,
`transit_seasons (version_id, season)` and
`transit_pattern_service (version_id, pattern_id, season, period)`. None refers to another of them.

Later migrations changed the tables of earlier ones:

- `0002_work.sql` adds `work_rev`, `work_floor` and `work_epoch` to `users`, and makes `work`.
- `0003_work_project_kind.sql` and `0004_work_milestone_kind.sql` each drop and add again the check `work_kind_check`:
  the first adds the kind `project`, the second the kind `milestone`.
- `0006_share_bounds.sql` drops the index `shares_user` that `0005_shares.sql` made, and adds `shares_user_created`
  and `shares_live`.
- `0007_work_presentation_photo_kinds.sql` drops and adds `work_kind_check` again, with the kinds `presentation` and
  `photo`.
- `0008_work_standards_kind.sql` drops and adds `work_kind_check` again, adding the kind `standards`.

`0009_areas.sql` makes `areas`, `0010_transit_feeds.sql` makes `transit_feed_versions` and `0011_transit_schedule.sql`
makes the thirteen transit schedule tables, and `0012_transit_facts.sql` makes `transit_facts`; none of the four
changes an earlier table. `0013_transit_facts_version.sql` adds `version` to `transit_facts`, 1 in the rows already
there.

## Keys and secrets

The server's keys come from its environment (`.env.example`). This page names them by their variables only.

- Each person has a data key of 256 random bits. It is stored in `users.wrapped_key`, sealed under a master key.
- `DATA_KEYS` holds the master keys, each 256 bits, with an id. `DATA_KEY_CURRENT` names the one that seals new data
  keys. `users.master_key_id` records which master key sealed the row's data key.
- `LOOKUP_KEY` keys the HMAC that finds an identity (`identities.lookup`).
- `OLD_LOOKUP_KEY` is read only by `cityloom_api rehash`, when the lookup key changes.

A sealed value is AES-256-GCM, stored as one version byte (`1`), a 12-byte nonce, the ciphertext and a 16-byte tag
(`src/store/crypto.rs`). Its associated data is `<table>.<column>.<row id>`, so a value opens only in the place it was sealed
for: another row, column or table refuses it. The data key's own associated data is `users.wrapped_key.<user id>`.

`cityloom_api rewrap` seals the data keys again under the current master key, and `cityloom_api rehash`
recomputes the identity lookups under a new `LOOKUP_KEY` (`src/store/db/rotate.rs`). The order of the steps is in
[Getting started](../getting-started.md).

## How each column is stored

"Sealed" means AES-256-GCM under the person's data key, unless the row says otherwise. The row id in the associated
data is given for each. Nothing of `areas`, `transit_feed_versions`, `transit_facts` or the transit schedule tables is sealed: it is
public data, and holds nothing of a person's.

| Table                     | Column                   | Stored as                                                                                    | Why                                                                                                                                                                                           |
| ------------------------- | ------------------------ | -------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `users`                   | `id`                     | In the clear                                                                                 | `identities`, `sessions`, `work` and `shares` refer to it (`user_id`).                                                                                                                        |
| `users`                   | `wrapped_key`            | Sealed under the master key of `master_key_id`, row id the user id                           | It is the data key.                                                                                                                                                                           |
| `users`                   | `master_key_id`          | In the clear                                                                                 | The server picks the master key that opens `wrapped_key` by it, and `rewrap` finds the rows under an older one.                                                                               |
| `users`                   | `display_name`           | Sealed, row id the user id                                                                   |                                                                                                                                                                                               |
| `users`                   | `store_on_server`        | Sealed, row id the user id: `1`, `0`, or `-` while not chosen                                |                                                                                                                                                                                               |
| `users`                   | `created_at`             | In the clear                                                                                 | A default of the database: the server never reads it.                                                                                                                                         |
| `users`                   | `work_rev`               | In the clear                                                                                 | The account's revision counter, which every push raises and every pull compares.                                                                                                              |
| `users`                   | `work_floor`             | In the clear                                                                                 | The highest revision of a purged tombstone, which a pull compares.                                                                                                                            |
| `users`                   | `work_epoch`             | In the clear                                                                                 | The id of the account's current copy of the work on the server, new each time storage is turned on, which a pull compares with the epoch the device read last (`410 reset` when they differ). |
| `identities`              | `lookup`                 | HMAC-SHA256 under `LOOKUP_KEY` of the provider, a `0x00` byte and the subject                | The server finds the identity by it at sign-in, without keeping the subject in the clear.                                                                                                     |
| `identities`              | `user_id`                | In the clear                                                                                 | The row belongs to the account.                                                                                                                                                               |
| `identities`              | `provider`               | Sealed, row id the lookup in hex                                                             |                                                                                                                                                                                               |
| `identities`              | `subject`                | Sealed, row id the lookup in hex                                                             |                                                                                                                                                                                               |
| `identities`              | `label`                  | Sealed, row id the lookup in hex; may be null                                                |                                                                                                                                                                                               |
| `identities`              | `created_at`             | In the clear                                                                                 | The account's sign-ins are listed in its order, and `/api/me` gives it with each.                                                                                                             |
| `sessions`                | `token_hash`             | SHA-256 of the cookie's token; the token is never stored                                     | The server finds the session by it.                                                                                                                                                           |
| `sessions`                | `user_id`                | In the clear                                                                                 | The row belongs to the account.                                                                                                                                                               |
| `sessions`                | `created_at`             | In the clear                                                                                 | Written when the session starts; the server does not read it.                                                                                                                                 |
| `sessions`                | `last_seen_at`           | In the clear                                                                                 | A session used more than a day after this is given 30 more days.                                                                                                                              |
| `sessions`                | `expires_at`             | In the clear                                                                                 | A session past it is refused and deleted, and the worker's daily pass deletes the rest.                                                                                                       |
| `work`                    | `user_id`                | In the clear                                                                                 | The row belongs to the account.                                                                                                                                                               |
| `work`                    | `kind`                   | In the clear                                                                                 | The server matches on it.                                                                                                                                                                     |
| `work`                    | `key`                    | In the clear                                                                                 | The server matches on it.                                                                                                                                                                     |
| `work`                    | `rev`                    | In the clear                                                                                 | A pull sorts and pages by it.                                                                                                                                                                 |
| `work`                    | `edited_at`              | In the clear                                                                                 | The later edit wins: the server compares it with a pushed record's. A street or junction pushed on another revision than the row's is given back to be merged, even when later.               |
| `work`                    | `changed_at`             | In the clear                                                                                 | Tombstones are purged 90 days after it.                                                                                                                                                       |
| `work`                    | `deleted`                | In the clear                                                                                 | A pull from revision 0 leaves tombstones out.                                                                                                                                                 |
| `work`                    | `body`                   | Sealed, associated data `work.<kind>.<key>.<user id>`; null when deleted                     |                                                                                                                                                                                               |
| `shares`                  | `id`                     | In the clear                                                                                 | The body's associated data names it.                                                                                                                                                          |
| `shares`                  | `lookup`                 | SHA-256 of `cityloom.share.lookup`, a `0x00` byte and the token; the token is never stored   | The server finds the share by it.                                                                                                                                                             |
| `shares`                  | `user_id`                | In the clear                                                                                 | Only the share's creator may delete it, and the account's shares are counted.                                                                                                                 |
| `shares`                  | `created_at`             | In the clear                                                                                 | The shares made in the last day are counted.                                                                                                                                                  |
| `shares`                  | `expires_at`             | In the clear                                                                                 | The share ends then, and its marker is deleted 365 days later.                                                                                                                                |
| `shares`                  | `deleted`                | In the clear                                                                                 | A deleted share's link says so.                                                                                                                                                               |
| `shares`                  | `body`                   | Sealed under a key made from the token, associated data `share.body.<id>`; null once dropped | Neither a master key nor a data key opens it.                                                                                                                                                 |
| `areas`                   | `lat_e4`                 | In the clear                                                                                 | With `lon_e4` and `data_date`, the server finds the area by it.                                                                                                                               |
| `areas`                   | `lon_e4`                 | In the clear                                                                                 | As `lat_e4`.                                                                                                                                                                                  |
| `areas`                   | `data_date`              | In the clear                                                                                 | The date of the data: each date keeps its own area, so newer data replaces none.                                                                                                              |
| `areas`                   | `osm`                    | In the clear, gzipped OSM XML                                                                | A newer importer reads the same data again from it.                                                                                                                                           |
| `areas`                   | `tile`                   | In the clear, gzipped `NetworkTile` JSON                                                     | The streets of the area.                                                                                                                                                                      |
| `areas`                   | `importer`               | In the clear                                                                                 | The version of the importer that made `tile`: only a newer one's tile replaces it.                                                                                                            |
| `areas`                   | `created_at`             | In the clear                                                                                 | When the area was first kept; the server does not read it.                                                                                                                                    |
| `transit_feed_versions`   | `id`                     | In the clear                                                                                 | The row's own id.                                                                                                                                                                             |
| `transit_feed_versions`   | `feed_id`                | In the clear                                                                                 | The Transitland feed id, which the weekly refresh looks a version up by.                                                                                                                      |
| `transit_feed_versions`   | `transitland_sha1`       | In the clear                                                                                 | The `sha1` Transitland gives the version: a version already kept for the feed is not downloaded again.                                                                                        |
| `transit_feed_versions`   | `sha256`                 | In the clear                                                                                 | Our own hash of the file as downloaded.                                                                                                                                                       |
| `transit_feed_versions`   | `fetched_at`             | In the clear                                                                                 | When the worker fetched the version; a version is purged 24 months after it, except a feed's newest.                                                                                          |
| `transit_feed_versions`   | `source_url`             | In the clear                                                                                 | The agency's address the file came from, never a Transitland download.                                                                                                                        |
| `transit_feed_versions`   | `byte_size`              | In the clear                                                                                 | The size of `body`, so listing needs not read the bytes.                                                                                                                                      |
| `transit_feed_versions`   | `body`                   | In the clear, the GTFS zip                                                                   | The file, kept as downloaded.                                                                                                                                                                 |
| `transit_loads`           | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_loads`           | `loader_version`         | In the clear                                                                                 | The version of the reader that loaded or refused it: a newer one reads the version again. Null while no load has finished.                                                                    |
| `transit_loads`           | `attempt_loader_version` | In the clear                                                                                 | The version of the reader that made the unfinished tries; null once one finishes.                                                                                                             |
| `transit_loads`           | `attempts`               | In the clear                                                                                 | How many tries at loading by that reader have not finished.                                                                                                                                   |
| `transit_loads`           | `loaded_at`              | In the clear                                                                                 | When the schedule was loaded; null if it never was.                                                                                                                                           |
| `transit_loads`           | `failed_at`              | In the clear                                                                                 | When the reader refused the version; null if it did not.                                                                                                                                      |
| `transit_loads`           | `error`                  | In the clear                                                                                 | The reason for the refusal, at most 512 bytes. It may quote a value of the feed.                                                                                                              |
| `transit_agencies`        | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_agencies`        | `agency_id`              | In the clear                                                                                 | The feed’s own id.                                                                                                                                                                            |
| `transit_agencies`        | `name`                   | In the clear                                                                                 | The agency’s name.                                                                                                                                                                            |
| `transit_routes`          | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_routes`          | `route_id`               | In the clear                                                                                 | The feed’s own id.                                                                                                                                                                            |
| `transit_routes`          | `agency_id`              | In the clear                                                                                 | The route’s agency, which `agency.txt` need not have.                                                                                                                                         |
| `transit_routes`          | `short_name`             | In the clear                                                                                 | The route’s number or short name.                                                                                                                                                             |
| `transit_routes`          | `long_name`              | In the clear                                                                                 | The route’s long name.                                                                                                                                                                        |
| `transit_routes`          | `route_type`             | In the clear                                                                                 | GTFS’s type: 3, or 700 to 799 (buses).                                                                                                                                                        |
| `transit_stops`           | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_stops`           | `stop_id`                | In the clear                                                                                 | The feed’s own id.                                                                                                                                                                            |
| `transit_stops`           | `name`                   | In the clear                                                                                 | The stop’s name.                                                                                                                                                                              |
| `transit_stops`           | `lat`                    | In the clear                                                                                 | Its latitude.                                                                                                                                                                                 |
| `transit_stops`           | `lon`                    | In the clear                                                                                 | Its longitude.                                                                                                                                                                                |
| `transit_patterns`        | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_patterns`        | `pattern_id`             | In the clear                                                                                 | Made by the reader: route, direction and a number.                                                                                                                                            |
| `transit_patterns`        | `route_id`               | In the clear                                                                                 | The pattern’s route.                                                                                                                                                                          |
| `transit_patterns`        | `direction`              | In the clear                                                                                 | GTFS’s `direction_id`.                                                                                                                                                                        |
| `transit_patterns`        | `shape_lats`             | In the clear                                                                                 | The latitudes of the shape’s points; empty when the feed has no shape.                                                                                                                        |
| `transit_patterns`        | `shape_lons`             | In the clear                                                                                 | Their longitudes.                                                                                                                                                                             |
| `transit_pattern_stops`   | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_pattern_stops`   | `pattern_id`             | In the clear                                                                                 | The pattern.                                                                                                                                                                                  |
| `transit_pattern_stops`   | `seq`                    | In the clear                                                                                 | The stop’s position in the pattern, from 0.                                                                                                                                                   |
| `transit_pattern_stops`   | `stop_id`                | In the clear                                                                                 | The stop called at.                                                                                                                                                                           |
| `transit_pattern_timings` | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_pattern_timings` | `pattern_id`             | In the clear                                                                                 | The pattern.                                                                                                                                                                                  |
| `transit_pattern_timings` | `timing`                 | In the clear                                                                                 | The number of the sequence of times within the pattern.                                                                                                                                       |
| `transit_pattern_timings` | `arrival_s`              | In the clear                                                                                 | Seconds from a trip’s start, one per stop; null where the feed gives none.                                                                                                                    |
| `transit_pattern_timings` | `departure_s`            | In the clear                                                                                 | As `arrival_s`, for departures.                                                                                                                                                               |
| `transit_services`        | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_services`        | `service_id`             | In the clear                                                                                 | The feed’s own id.                                                                                                                                                                            |
| `transit_services`        | `weekdays`               | In the clear                                                                                 | Monday first; null without a `calendar.txt` row.                                                                                                                                              |
| `transit_services`        | `start_date`             | In the clear                                                                                 | The first date of that row, or null.                                                                                                                                                          |
| `transit_services`        | `end_date`               | In the clear                                                                                 | Its last date, or null.                                                                                                                                                                       |
| `transit_service_dates`   | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_service_dates`   | `service_id`             | In the clear                                                                                 | The service.                                                                                                                                                                                  |
| `transit_service_dates`   | `date`                   | In the clear                                                                                 | A date of `calendar_dates.txt`.                                                                                                                                                               |
| `transit_service_dates`   | `added`                  | In the clear                                                                                 | Whether the date is added to the service or removed from it.                                                                                                                                  |
| `transit_trips`           | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_trips`           | `trip_id`                | In the clear                                                                                 | The feed’s own id.                                                                                                                                                                            |
| `transit_trips`           | `pattern_id`             | In the clear                                                                                 | The pattern the trip follows.                                                                                                                                                                 |
| `transit_trips`           | `timing`                 | In the clear                                                                                 | Which of the pattern’s sequences of times it keeps.                                                                                                                                           |
| `transit_trips`           | `service_id`             | In the clear                                                                                 | The service it belongs to.                                                                                                                                                                    |
| `transit_trips`           | `start_s`                | In the clear                                                                                 | Its start, in seconds after midnight.                                                                                                                                                         |
| `transit_trip_headways`   | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_trip_headways`   | `trip_id`                | In the clear                                                                                 | The trip that is repeated.                                                                                                                                                                    |
| `transit_trip_headways`   | `start_s`                | In the clear                                                                                 | The window’s start, in seconds after midnight.                                                                                                                                                |
| `transit_trip_headways`   | `end_s`                  | In the clear                                                                                 | Its end, not included.                                                                                                                                                                        |
| `transit_trip_headways`   | `headway_s`              | In the clear                                                                                 | The seconds between departures.                                                                                                                                                               |
| `transit_seasons`         | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_seasons`         | `season`                 | In the clear                                                                                 | The season’s number, from 0 in the order of their start.                                                                                                                                      |
| `transit_seasons`         | `start_date`             | In the clear                                                                                 | The Monday of its first week (for the first season, of the first week with trips), or the feed’s first date of service when no season was found.                                              |
| `transit_seasons`         | `end_date`               | In the clear                                                                                 | The day before the next season starts, the Sunday of the last week looked through for the last one, or the feed’s last date of service when no season was found.                              |
| `transit_seasons`         | `weekday_date`           | In the clear                                                                                 | The date its weekday service is counted on; null when it has none.                                                                                                                            |
| `transit_seasons`         | `saturday_date`          | In the clear                                                                                 | As `weekday_date`, for Saturday.                                                                                                                                                              |
| `transit_seasons`         | `sunday_date`            | In the clear                                                                                 | As `weekday_date`, for Sunday.                                                                                                                                                                |
| `transit_pattern_service` | `version_id`             | In the clear                                                                                 | The kept version the row was read from.                                                                                                                                                       |
| `transit_pattern_service` | `pattern_id`             | In the clear                                                                                 | The pattern.                                                                                                                                                                                  |
| `transit_pattern_service` | `season`                 | In the clear                                                                                 | The season the departures are of, as `transit_seasons` numbers it.                                                                                                                            |
| `transit_pattern_service` | `period`                 | In the clear                                                                                 | The period’s name, such as `weekday_midday`.                                                                                                                                                  |
| `transit_pattern_service` | `trips`                  | In the clear                                                                                 | The departures from the first stop inside the period on the season’s sampled date.                                                                                                            |
| `transit_pattern_service` | `buses_per_hour`         | In the clear                                                                                 | `trips` divided by the hours of the period.                                                                                                                                                   |
| `transit_facts`           | `area`                   | In the clear                                                                                 | A metro id, or `at:<lat_e4>,<lon_e4>` for a kept area: with `tile`, the unit.                                                                                                                 |
| `transit_facts`           | `tile`                   | In the clear                                                                                 | `<x>_<y>`, a metro's tile, or the date of a kept area's data.                                                                                                                                 |
| `transit_facts`           | `stamp`                  | In the clear                                                                                 | Changes when the facts do.                                                                                                                                                                    |
| `transit_facts`           | `version`                | In the clear                                                                                 | The `FACTS_VERSION` the facts were computed by.                                                                                                                                               |
| `transit_facts`           | `facts`                  | In the clear, gzipped `UnitFacts` JSON                                                       | What the schedules say of the unit's streets and junctions.                                                                                                                                   |
| `transit_facts`           | `made_at`                | In the clear                                                                                 | When the facts were last kept.                                                                                                                                                                |

The `work` table's own comment gives the reason for its clear columns: the server matches and sorts on them, and they
say nothing about the person by themselves.

## Work records and browser documents

A person who stores their work on the server has one `work` row for each record the browser sends
(`crates/server/cityloom_api/src/api/work.rs`). The server checks the kind, the key and the time, and passes the body through as the browser sent
it, sealed. Each kind other than `project` is a part of a project's documents in the browser; a `project` record is
the project's entry of `cityloom-projects`, which no project holds (`crates/projects/cityloom_project/src/project/records.rs`). Both
are described on [Data model: projects](./data-model-projects.md#every-key-the-browser-keeps):

| `kind`         | The browser document                                                                        | `key`              |
| -------------- | ------------------------------------------------------------------------------------------- | ------------------ |
| `street`       | A street of the `streets` section of `cityloom-edits`                                       | The street's key   |
| `junction`     | A junction of the `junctions` section of `cityloom-edits`                                   | The junction's key |
| `rule`         | An area rule of `cityloom-restrictions`                                                     | The rule's id      |
| `area`         | `cityloom-area`, sent as `{"query": …}`                                                     | `current`          |
| `milestone`    | A milestone of `cityloom-milestones`                                                        | The milestone's id |
| `presentation` | `cityloom-presentation`, the whole document                                                 | `current`          |
| `photo`        | A photo of the presentation, `{id, alt, mime, data}` (base64), from the browser's IndexedDB | The photo's id     |
| `standards`    | `cityloom-project-standards`, the project's profile                                         | `current`          |
| `project`      | The project's entry of `cityloom-projects`                                                  | The project's id   |

- `key` is the wire key. For `street`, `junction`, `rule`, `area`, `milestone`, `presentation`, `photo` and `standards`, a record of the first project, whose
  id is `first`, keeps its bare key, and a record of any other project has `<project>:<key>`
  (`crates/util/cityloom_util_ports_model/src/project_id.rs`). A `project` record's key is the project's id itself, for every
  project. A key is 1 to 200 characters of letters, digits and `~_.:-` (`src/store/work.rs`, `valid_key`).
- `rev` is the account's revision when the row last changed. `users.work_rev` is the counter: each record a push
  accepts takes the next revision.
- `edited_at` is when the device made the edit. A time later than the server's clock is stored as the server's time.
- `changed_at` is when the row last changed on the server.
- A record removed in the browser stays as a tombstone: `deleted` is true and `body` is null, so other devices learn of
  the removal. A pull from revision 0 gets no tombstones.
- Tombstones whose `changed_at` is more than 90 days old (`TOMBSTONE_DAYS`) are deleted at the next pull or push, and
  `users.work_floor` is raised to the highest revision deleted. A pull that began above revision 0 and below the floor
  is answered `410 resync`.
- `users.work_epoch` changes each time storage is turned on. A pull that names another epoch is answered `410 reset`.

An account holds at most 5,000 records (`MAX_RECORDS`) and 16 MiB of sealed bodies (`MAX_SEALED_BYTES`). A record's
body is at most 1 MiB (`MAX_RECORD_BYTES`), and a push carries at most 100 records (`MAX_BATCH`).

## Areas

An `areas` row keeps the streets of a place for good (`src/store/area.rs`, `src/store/db/area.rs`), so that a project keeps the
streets it was made from when the data is refreshed. A row is one position in the data of one date, and the first
one kept for them stays: after that, only `tile` and `importer` change, and only for a newer importer. No row says who
asked for it.

## Transit feeds

With a `TRANSITLAND_API_KEY`, the worker fetches Quebec's GTFS feeds every Monday at 04:00 (America/Toronto) from a task
of its own (`crates/server/cityloom_worker/src/transit.rs`, `transit::spawn_refresh`, started once the migrations have run; a deploy does not start a
pass). The fetching is `cityloom_transitmodel_builder`, and what is kept is described by `cityloom_transitmodel`, both in
`crates/transit/`. For each of the feeds of `cityloom_transitmodel`'s `transit_feeds.json` it makes one call to Transitland's REST API for the latest version,
and downloads the file from the agency's own address only when that version's `sha1` is not already kept. A feed that
fails keeps the version before it and is logged, and the others go on. After each pass, the versions fetched more than
24 months ago are dropped (`src/store/db/transit.rs`, `purge`), except the newest one of each feed. Without the key, the
worker logs that transit data is off.

### Loading the schedule

Once every feed has been fetched and the old versions dropped, the same pass loads each feed's newest kept version,
whatever its fetch did (`crates/transit/cityloom_transitmodel_builder/src/load.rs`), unless this reader or a newer one
has loaded or refused it (`LOADER_VERSION`; raising it has each feed's newest kept version read again without waiting
for a new file, and no older one). The loads come last so that one that kills the worker stops no fetch. A deploy loads
nothing: the first load is on the Monday after it, and includes versions kept before there was a load.

Before reading a version, the loader commits a try in `transit_loads` (`attempts`, for its `LOADER_VERSION`), which a
load or a refusal clears. A version with two unfinished tries, as a load that runs out of memory leaves, is not tried
again by that reader: each pass logs it and counts it among the failed loads. A newer reader starts over. A try keeps
what an earlier reader loaded.

The file is read back from the database 1 MiB at a time into a temporary directory, transformed on a blocking thread
(`gtfs::transform`) and saved with `COPY` in one transaction, which also deletes the schedule of the feed's older
versions. Only bus routes are read. The directory is removed afterwards.

- **Seasons.** A feed may hold several timetables, such as a fall one and a winter one, and service is counted for each.
  Weeks start on Monday, and are looked through from the later of the feed's first date of service and 365 days before
  the day of the load, to its last date of service, at most 156 weeks. A week is known by the pairs of pattern and trip
  start that run on its Wednesday; a trip with no departure adds none. A week joins the run of weeks before it when it
  shares at least 0.8 of the run's first week's pairs (the Jaccard index). A run joins the latest group of runs before it
  whose first week is similar to its own, taking in the groups between them, if each of those is shorter than 4 weeks, so
  that holiday weeks and short runs count toward their season; a run with no trips joins none. A group of 4 weeks or more
  with trips is a season. The first season also takes in the shorter groups before it, so it starts with the first week
  that has trips. A season lasts until the day before the next one starts, and the last one until the Sunday of
  the last week looked through. A season that ended before the week of the load is dropped. A feed with no season left
  has one, of all it has.
- **Dates.** For each of weekday, Saturday and Sunday, up to 8 dates of that kind (Wednesdays for weekdays) of the season
  that have a departure are compared: those from the day of the load, then the latest before it. The one with the median
  number of departures is used (the upper median of an even count, then the earliest), so that a holiday is passed over.
  A kind with no service in the season has no date and no trips. The one season of a feed with none found takes the dates
  of the next 8 weeks that have a departure, or, for a kind with none there, the first 8 such dates from the feed's first
  date of service.
- **Refusal.** A feed the reader cannot take (not a zip, a missing file or column, a malformed value, or over a limit,
  such as 8 GiB unpacked over the files read, 10,000,000 shape points over all patterns, 1,000,000 pattern stops over all
  patterns or 1,000,000 patterns times seasons, which keep one feed from filling the database) is recorded in `transit_loads` with `failed_at` and
  `error`, and is not tried again by the same reader. The reason is logged without control characters before it is
  saved. The schedule the feed had stays, and a version loaded before by an older reader keeps
  `loaded_at`. That schedule goes with its version when the purge drops it, 24 months after it was fetched.
- **Our own failures.** A failure of the database or of the worker's disk, or a loading task that panics, records
  no refusal and takes its try back, and the load is tried again the next week.

The worker logs how many feeds were loaded and how many failed to load, with the feed's id for each failure.

```mermaid
erDiagram
  transit_feed_versions ||--o| transit_loads : "was tried, loaded or refused as"
  transit_feed_versions ||--o{ transit_agencies : "is read into"
  transit_feed_versions ||--o{ transit_routes : "is read into"
  transit_feed_versions ||--o{ transit_stops : "is read into"
  transit_feed_versions ||--o{ transit_patterns : "is read into"
  transit_feed_versions ||--o{ transit_pattern_stops : "is read into"
  transit_feed_versions ||--o{ transit_pattern_timings : "is read into"
  transit_feed_versions ||--o{ transit_services : "is read into"
  transit_feed_versions ||--o{ transit_service_dates : "is read into"
  transit_feed_versions ||--o{ transit_trips : "is read into"
  transit_feed_versions ||--o{ transit_trip_headways : "is read into"
  transit_feed_versions ||--o{ transit_seasons : "is read into"
  transit_feed_versions ||--o{ transit_pattern_service : "is read into"
```

## Transit facts

A row of `transit_facts` keeps what the transit schedules say of the streets and junctions of one unit (`src/store/facts.rs`,
`src/store/db/facts.rs`): a metro's tile, or an area of `areas`, whose `area` is `at:<lat_e4>,<lon_e4>` and whose `tile` is the
date of its data. How the facts are computed, served and joined is on [Transit facts](./transit-facts.md). Keeping a unit's facts again replaces them. It is made from public data only and refers to no other
table, so a feed's purge leaves it.

The worker writes them (`crates/server/cityloom_worker/src/facts.rs`): after each weekly pass over the feeds, the tiles of
Quebec's metro areas, read from the site, and every kept area; and each hour the areas that have no row yet. A unit whose
`stamp` would not change is not computed again. A tile the schedules and OpenStreetMap's bus routes say nothing of has no
row; an area always has one.

## Share links

A share link carries a token: 32 random bytes in base64url. The server never stores the token and never logs it. A
`shares` row keeps:

- `lookup`, the hash of the token the row is found by (`src/store/share.rs`, `Token::lookup`);
- `body`, the snapshot as the browser sent it, sealed under a key made from the token (`Token::body_key`, an
  HMAC-SHA256 keyed with the token). Without the link, the database and the server's keys together open nothing;
- the account that made it, when it was made, when it expires, and whether it was deleted.

A share ends 90 days after it is made (`RETENTION_DAYS`), or earlier when its creator deletes it. Deleting a share that
is still live drops its body and sets `deleted`. Deleting one that has expired drops its body and leaves it expired.
Either way the row stays as a marker, so the link says that the share expired or was deleted, not that there never was
one.

A purge runs once the migrations have run, and then once a day (the worker's `jobs::spawn_share_purge`; `src/store/db/share.rs`, `purge`). It
drops the body of every expired share and deletes every marker 365 days past its expiry (`MARKER_DAYS`). A read of an
expired share drops its body at once.

An account holds at most 50 live shares (`MAX_LIVE_SHARES`), counted over `shares_live`, and makes at most 100 shares
in any 24 hours (`MAX_SHARES_PER_DAY`), deleted ones included, counted over `shares_user_created`. Both are counted
while the account's row is locked, over indexes that the markers do not grow.

## Deleting an account and turning storage off

**Deleting an account** deletes its `users` row (`src/store/db.rs`, `delete_user`). The foreign keys remove the rest at
once: every row of `identities`, `sessions`, `work` and `shares` of the account, the markers of its shares included. A
link to one of its shares then answers `404 not-found`, as a link that never was. The `areas`, `transit_feed_versions`, `transit_facts` and
transit schedule rows stay: they are no account's.

**Turning storage off** (`set_storage`, in one transaction) records the choice, deletes every `work` row of the account
and sets `work_rev` and `work_floor` back to 0. The account, its identities, its sessions and its shares stay. Turning
storage on again gives the account a new `work_epoch`; choosing it while it is already on changes nothing.
`DELETE /api/work` (`src/store/db/work.rs`, `clear`) also deletes every `work` row and sets the counters back to 0, with a new
`work_epoch`; the app never calls it.

**Backups.** The rows deleted stay in the server's backups until those backups expire, according to Railway's retention
period.
