-- The streets of a place (`area.rs`): made the first time someone asks for it, and kept for good, so a project keeps
-- the streets it was made from when the data is refreshed. A row is one position (in ten-thousandths of a degree) in
-- the data of one date. `osm` is what lets a newer importer read the same data again and replace `tile`. It is all
-- public OpenStreetMap data, so nothing is sealed, and no row says who asked for it: the table refers to no account.
create table areas (
  lat_e4     integer not null check (lat_e4 between -900000 and 900000),
  lon_e4     integer not null check (lon_e4 between -1800000 and 1800000),
  data_date  date not null,
  osm        bytea not null,          -- gzipped OSM XML
  tile       bytea not null,          -- gzipped NetworkTile JSON
  importer   integer not null,        -- the version of the importer that made `tile`
  created_at timestamptz not null,
  primary key (lat_e4, lon_e4, data_date)
);
