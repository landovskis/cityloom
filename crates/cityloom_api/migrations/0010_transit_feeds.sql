-- Quebec's transit feeds (`transit.rs`): GTFS zips fetched weekly and kept for 24 months. A row is one version of one
-- feed, known by its Transitland feed id and the sha1 Transitland gives that version; `sha256` is our own hash of
-- the file. All public data, so nothing is sealed, and no row refers to an account.
create table transit_feed_versions (
  id               uuid primary key,
  feed_id          text not null,
  transitland_sha1 text not null,
  sha256           text not null,
  fetched_at       timestamptz not null,
  source_url       text not null,       -- the agency's address the file came from
  byte_size        bigint not null,
  body             bytea not null,      -- the zip as downloaded
  unique (feed_id, transitland_sha1)
);

create index transit_feed_versions_feed_fetched on transit_feed_versions (feed_id, fetched_at desc);
