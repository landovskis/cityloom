-- What the transit schedules say of each street and junction of a unit (`facts.rs`): made by the worker, read by the
-- API. A unit is a metro's tile or an area of `areas`. All public data, so nothing is sealed, and no row refers to an
-- account.
create table transit_facts (
  area    text not null,          -- a metro id, or "at:<lat_e4>,<lon_e4>"
  tile    text not null,          -- "<x>_<y>", or the data date
  stamp   text not null,
  facts   bytea not null,         -- gzipped UnitFacts JSON
  made_at timestamptz not null,
  primary key (area, tile)
);
