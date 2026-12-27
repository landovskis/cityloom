-- The schedule read from a kept transit feed (`db/transit.rs`): what its zip says of the bus routes. A feed has the
-- schedule of one version at most, its newest loaded one; the zips of older versions stay and can be read again. All
-- public data, so nothing is sealed, and no row refers to an account. Ids are the feed's own, so every key begins with
-- the version, and no table refers to another of these: a route's agency need not be in `agency.txt`.

-- What became of the version: it was loaded, or the reader refused it. Both
-- when a newer reader refuses a version an older one loaded, whose rows stay. A row may also hold only tries at loading
-- that did not finish: the reader counts one before it reads, so that a version that kills the process is given up.
create table transit_loads (
  version_id     uuid primary key references transit_feed_versions (id) on delete cascade,
  loader_version integer,               -- that loaded or refused it; a newer reader reads the version again
  attempt_loader_version integer,       -- of the unfinished tries; both cleared by a load or a refusal
  attempts       integer not null default 0,
  loaded_at      timestamptz,
  failed_at      timestamptz,
  error          text,
  check ((loader_version is not null) = (loaded_at is not null or failed_at is not null)),
  check (loader_version is not null or attempt_loader_version is not null)
);

create table transit_agencies (
  version_id uuid not null references transit_feed_versions (id) on delete cascade,
  agency_id  text not null,
  name       text not null,
  primary key (version_id, agency_id)
);

create table transit_routes (
  version_id uuid not null references transit_feed_versions (id) on delete cascade,
  route_id   text not null,
  agency_id  text not null,
  short_name text not null,
  long_name  text not null,
  route_type integer not null,          -- GTFS's: 3, or 700 to 799
  primary key (version_id, route_id)
);

create table transit_stops (
  version_id uuid not null references transit_feed_versions (id) on delete cascade,
  stop_id    text not null,
  name       text not null,
  lat        double precision not null,
  lon        double precision not null,
  primary key (version_id, stop_id)
);

create table transit_patterns (
  version_id uuid not null references transit_feed_versions (id) on delete cascade,
  pattern_id text not null,
  route_id   text not null,
  direction  integer not null,
  shape_lats double precision[] not null,  -- empty, with shape_lons, when the feed has no shape
  shape_lons double precision[] not null,
  primary key (version_id, pattern_id)
);

create table transit_pattern_stops (
  version_id uuid not null references transit_feed_versions (id) on delete cascade,
  pattern_id text not null,
  seq        integer not null,          -- from 0, in the order called
  stop_id    text not null,
  primary key (version_id, pattern_id, seq)
);

-- One value per stop of the pattern, in seconds from the trip's start; null where the feed gives no time.
create table transit_pattern_timings (
  version_id  uuid not null references transit_feed_versions (id) on delete cascade,
  pattern_id  text not null,
  timing      integer not null,
  arrival_s   integer[] not null,
  departure_s integer[] not null,
  primary key (version_id, pattern_id, timing)
);

create table transit_services (
  version_id uuid not null references transit_feed_versions (id) on delete cascade,
  service_id text not null,
  weekdays   boolean[],                 -- Monday first; all three null without a calendar.txt row
  start_date date,
  end_date   date,
  primary key (version_id, service_id)
);

create table transit_service_dates (
  version_id uuid not null references transit_feed_versions (id) on delete cascade,
  service_id text not null,
  date       date not null,
  added      boolean not null,          -- false: the service does not run that day
  primary key (version_id, service_id, date)
);

create table transit_trips (
  version_id uuid not null references transit_feed_versions (id) on delete cascade,
  trip_id    text not null,
  pattern_id text not null,
  timing     integer not null,
  service_id text not null,
  start_s    integer not null,          -- seconds after midnight
  primary key (version_id, trip_id)
);

-- A departure every `headway_s` from `start_s` until before `end_s`, from frequencies.txt.
create table transit_trip_headways (
  version_id uuid not null references transit_feed_versions (id) on delete cascade,
  trip_id    text not null,
  start_s    integer not null,
  end_s      integer not null,
  headway_s  integer not null,
  primary key (version_id, trip_id, start_s)
);

-- The feed's scheduled seasons, from 0 in the order of their start, and the dates each one's service is counted on.
create table transit_seasons (
  version_id    uuid not null references transit_feed_versions (id) on delete cascade,
  season        integer not null,
  start_date    date not null,
  end_date      date not null,
  weekday_date  date,                   -- null when the season has no service on that kind of day
  saturday_date date,
  sunday_date   date,
  primary key (version_id, season)
);

-- The departures from a pattern's first stop inside a period on its season's sampled date.
create table transit_pattern_service (
  version_id     uuid not null references transit_feed_versions (id) on delete cascade,
  pattern_id     text not null,
  season         integer not null,
  period         text not null,
  trips          integer not null,
  buses_per_hour double precision not null,
  primary key (version_id, pattern_id, season, period)
);
