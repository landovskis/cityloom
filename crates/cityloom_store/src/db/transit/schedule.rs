//! Saves the schedule read from a version: in one transaction, the feed's older rows are deleted and each table is sent
//! with a binary `COPY`, a piece at a time, so that no table is ever whole in memory.
use std::collections::BTreeMap;

use cityloom_transitmodel::{Period, ServiceDay, TransitNetwork};
use cityloom_transitmodel_builder::TransitError;
use sqlx::postgres::{PgConnection, PgCopyIn};
use sqlx::{Connection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::super::copy::CopyBuf;
use super::{PIECE, store_error};

/// Deletes the rows of every version of a feed, `$1`, from the table.
macro_rules! delete {
    ($table:literal) => {
        concat!("delete from ", $table, " where version_id in (select id from transit_feed_versions where feed_id = $1)")
    };
}

const DELETES: [&str; 13] = [
    delete!("transit_loads"),
    delete!("transit_agencies"),
    delete!("transit_routes"),
    delete!("transit_stops"),
    delete!("transit_patterns"),
    delete!("transit_pattern_stops"),
    delete!("transit_pattern_timings"),
    delete!("transit_services"),
    delete!("transit_service_dates"),
    delete!("transit_trips"),
    delete!("transit_trip_headways"),
    delete!("transit_pattern_service"),
    delete!("transit_seasons"),
];

/// A number as an `int4`, which every count and time of a feed that was read fits; one that does not is refused, and
/// logged by the `column` it was for.
fn int4(column: &'static str, value: impl TryInto<i32>) -> Result<i32, TransitError> {
    value.try_into().map_err(|_| {
        tracing::error!(column, "a number of a transit schedule fits no column");
        TransitError::Store
    })
}

/// The `COPY` into one table, whose statement names `version_id` and then `fields` columns. What is built is sent once
/// it is a piece long. One dropped before `finish` fails the `COPY`.
struct Table<'c> {
    copy: PgCopyIn<&'c mut PgConnection>,
    buf: CopyBuf,
    version: Uuid,
    fields: i16,
}

impl<'c> Table<'c> {
    async fn open(connection: &'c mut PgConnection, statement: &'static str, version: Uuid, fields: i16) -> Result<Table<'c>, TransitError> {
        let copy = connection.copy_in_raw(statement).await.map_err(store_error)?;
        let mut buf = CopyBuf(Vec::new());
        buf.header();
        Ok(Table { copy, buf, version, fields })
    }

    /// Starts a row; the caller then writes its `fields` columns.
    async fn row(&mut self) -> Result<&mut CopyBuf, TransitError> {
        if self.buf.0.len() >= PIECE {
            self.send().await?;
        }
        self.buf.row(self.fields + 1);
        self.buf.uuid(self.version);
        Ok(&mut self.buf)
    }

    async fn send(&mut self) -> Result<(), TransitError> {
        self.copy.send(self.buf.0.as_slice()).await.map_err(store_error)?;
        self.buf.0.clear();
        Ok(())
    }

    async fn finish(mut self) -> Result<(), TransitError> {
        self.buf.trailer();
        self.send().await?;
        self.copy.finish().await.map_err(store_error)?;
        Ok(())
    }
}

pub(super) async fn save(
    pool: &PgPool,
    feed_id: &str,
    sha1: &str,
    loader_version: i32,
    at: OffsetDateTime,
    network: &TransitNetwork,
) -> Result<(), TransitError> {
    let mut connection = pool.acquire().await.map_err(store_error)?;
    // Never back to the pool, as in `store`: a call dropped part way through a `COPY` would leave it stuck.
    connection.close_on_drop();
    // Rolled back unless committed, so that a failure leaves the schedule the feed had.
    let mut tx = connection.begin().await.map_err(store_error)?;
    let version: Option<Uuid> = sqlx::query_scalar("select id from transit_feed_versions where feed_id = $1 and transitland_sha1 = $2")
        .bind(feed_id)
        .bind(sha1)
        .fetch_optional(&mut *tx)
        .await
        .map_err(store_error)?;
    let Some(version) = version else {
        tracing::error!("there is no version to keep a schedule of");
        return Err(TransitError::Store);
    };
    for delete in DELETES {
        sqlx::query(delete).bind(feed_id).execute(&mut *tx).await.map_err(store_error)?;
    }

    agencies(&mut tx, version, network).await?;
    routes(&mut tx, version, network).await?;
    stops(&mut tx, version, network).await?;
    patterns(&mut tx, version, network).await?;
    pattern_stops(&mut tx, version, network).await?;
    pattern_timings(&mut tx, version, network).await?;
    services(&mut tx, version, network).await?;
    trips(&mut tx, version, network).await?;
    trip_headways(&mut tx, version, network).await?;
    pattern_service(&mut tx, version, network).await?;
    seasons(&mut tx, version, network).await?;

    // Last, with the rows it speaks of.
    let mut table = Table::open(&mut tx, "copy transit_loads (version_id, loader_version, loaded_at) from stdin (format binary)", version, 2).await?;
    let row = table.row().await?;
    row.int4(loader_version);
    row.timestamptz(at);
    table.finish().await?;
    tx.commit().await.map_err(store_error)
}

async fn agencies(tx: &mut PgConnection, version: Uuid, network: &TransitNetwork) -> Result<(), TransitError> {
    let mut table = Table::open(tx, "copy transit_agencies (version_id, agency_id, name) from stdin (format binary)", version, 2).await?;
    for agency in &network.agencies {
        let row = table.row().await?;
        row.text(&agency.id);
        row.text(&agency.name);
    }
    table.finish().await
}

async fn routes(tx: &mut PgConnection, version: Uuid, network: &TransitNetwork) -> Result<(), TransitError> {
    let statement = "copy transit_routes (version_id, route_id, agency_id, short_name, long_name, route_type) from stdin (format binary)";
    let mut table = Table::open(tx, statement, version, 5).await?;
    for route in &network.routes {
        let row = table.row().await?;
        row.text(&route.id);
        row.text(&route.agency_id);
        row.text(&route.short_name);
        row.text(&route.long_name);
        row.int4(i32::from(route.route_type));
    }
    table.finish().await
}

async fn stops(tx: &mut PgConnection, version: Uuid, network: &TransitNetwork) -> Result<(), TransitError> {
    let mut table = Table::open(tx, "copy transit_stops (version_id, stop_id, name, lat, lon) from stdin (format binary)", version, 4).await?;
    for stop in &network.stops {
        let row = table.row().await?;
        row.text(&stop.id);
        row.text(&stop.name);
        row.float8(stop.lat);
        row.float8(stop.lon);
    }
    table.finish().await
}

async fn patterns(tx: &mut PgConnection, version: Uuid, network: &TransitNetwork) -> Result<(), TransitError> {
    let statement = "copy transit_patterns (version_id, pattern_id, route_id, direction, shape_lats, shape_lons) from stdin (format binary)";
    let mut table = Table::open(tx, statement, version, 5).await?;
    for route in &network.routes {
        for pattern in &route.patterns {
            let row = table.row().await?;
            row.text(&pattern.id);
            row.text(&route.id);
            row.int4(i32::from(pattern.direction));
            row.float8_array(&pattern.shape.iter().map(|&(lat, _)| lat).collect::<Vec<_>>());
            row.float8_array(&pattern.shape.iter().map(|&(_, lon)| lon).collect::<Vec<_>>());
        }
    }
    table.finish().await
}

async fn pattern_stops(tx: &mut PgConnection, version: Uuid, network: &TransitNetwork) -> Result<(), TransitError> {
    let mut table = Table::open(tx, "copy transit_pattern_stops (version_id, pattern_id, seq, stop_id) from stdin (format binary)", version, 3).await?;
    for pattern in network.routes.iter().flat_map(|route| &route.patterns) {
        for (seq, stop) in pattern.stops.iter().enumerate() {
            let row = table.row().await?;
            row.text(&pattern.id);
            row.int4(int4("transit_pattern_stops.seq", seq)?);
            row.text(stop);
        }
    }
    table.finish().await
}

async fn pattern_timings(tx: &mut PgConnection, version: Uuid, network: &TransitNetwork) -> Result<(), TransitError> {
    let statement = "copy transit_pattern_timings (version_id, pattern_id, timing, arrival_s, departure_s) from stdin (format binary)";
    let mut table = Table::open(tx, statement, version, 4).await?;
    for pattern in network.routes.iter().flat_map(|route| &route.patterns) {
        for (number, timing) in pattern.timings.iter().enumerate() {
            let row = table.row().await?;
            row.text(&pattern.id);
            row.int4(int4("transit_pattern_timings.timing", number)?);
            row.int4_array(&timing.iter().map(|call| call.map(|(arrival, _)| arrival)).collect::<Vec<_>>());
            row.int4_array(&timing.iter().map(|call| call.map(|(_, departure)| departure)).collect::<Vec<_>>());
        }
    }
    table.finish().await
}

/// A service's calendar and dates are the same in every pattern it has a day in, and are sent once.
async fn services(tx: &mut PgConnection, version: Uuid, network: &TransitNetwork) -> Result<(), TransitError> {
    let services: BTreeMap<&str, &ServiceDay> =
        network.routes.iter().flat_map(|route| &route.patterns).flat_map(|pattern| &pattern.service_days).map(|day| (day.service_id.as_str(), day)).collect();

    let statement = "copy transit_services (version_id, service_id, weekdays, start_date, end_date) from stdin (format binary)";
    let mut table = Table::open(&mut *tx, statement, version, 4).await?;
    for (service_id, day) in &services {
        let row = table.row().await?;
        row.text(service_id);
        match day.weekly {
            Some(weekly) => {
                row.bool_array(&weekly.days);
                row.date(weekly.start);
                row.date(weekly.end);
            }
            None => (0..3).for_each(|_| row.null()),
        }
    }
    table.finish().await?;

    let statement = "copy transit_service_dates (version_id, service_id, date, added) from stdin (format binary)";
    let mut table = Table::open(tx, statement, version, 3).await?;
    for (service_id, day) in &services {
        for (dates, added) in [(&day.added, true), (&day.removed, false)] {
            for &date in dates.iter() {
                let row = table.row().await?;
                row.text(service_id);
                row.date(date);
                row.bool(added);
            }
        }
    }
    table.finish().await
}

async fn trips(tx: &mut PgConnection, version: Uuid, network: &TransitNetwork) -> Result<(), TransitError> {
    let statement = "copy transit_trips (version_id, trip_id, pattern_id, timing, service_id, start_s) from stdin (format binary)";
    let mut table = Table::open(tx, statement, version, 5).await?;
    for pattern in network.routes.iter().flat_map(|route| &route.patterns) {
        for day in &pattern.service_days {
            for trip in &day.trips {
                let row = table.row().await?;
                row.text(&trip.id);
                row.text(&pattern.id);
                row.int4(int4("transit_trips.timing", trip.timing)?);
                row.text(&day.service_id);
                row.int4(int4("transit_trips.start_s", trip.start)?);
            }
        }
    }
    table.finish().await
}

async fn trip_headways(tx: &mut PgConnection, version: Uuid, network: &TransitNetwork) -> Result<(), TransitError> {
    let statement = "copy transit_trip_headways (version_id, trip_id, start_s, end_s, headway_s) from stdin (format binary)";
    let mut table = Table::open(tx, statement, version, 4).await?;
    for pattern in network.routes.iter().flat_map(|route| &route.patterns) {
        for trip in pattern.service_days.iter().flat_map(|day| &day.trips) {
            for headway in &trip.headways {
                let row = table.row().await?;
                row.text(&trip.id);
                row.int4(int4("transit_trip_headways.start_s", headway.start)?);
                row.int4(int4("transit_trip_headways.end_s", headway.end)?);
                row.int4(int4("transit_trip_headways.headway_s", headway.every)?);
            }
        }
    }
    table.finish().await
}

async fn pattern_service(tx: &mut PgConnection, version: Uuid, network: &TransitNetwork) -> Result<(), TransitError> {
    let statement = "copy transit_pattern_service (version_id, pattern_id, season, period, trips, buses_per_hour) from stdin (format binary)";
    let mut table = Table::open(tx, statement, version, 5).await?;
    for pattern in network.routes.iter().flat_map(|route| &route.patterns) {
        for (season, counts) in pattern.departures.iter().enumerate() {
            let season = int4("transit_pattern_service.season", season)?;
            for (period, &departures) in Period::ALL.into_iter().zip(counts) {
                let row = table.row().await?;
                row.text(&pattern.id);
                row.int4(season);
                row.text(period.name());
                row.int4(int4("transit_pattern_service.trips", departures)?);
                row.float8(period.buses_per_hour(departures));
            }
        }
    }
    table.finish().await
}

async fn seasons(tx: &mut PgConnection, version: Uuid, network: &TransitNetwork) -> Result<(), TransitError> {
    let statement = "copy transit_seasons (version_id, season, start_date, end_date, weekday_date, saturday_date, sunday_date) from stdin (format binary)";
    let mut table = Table::open(tx, statement, version, 6).await?;
    for (number, season) in network.seasons.iter().enumerate() {
        let row = table.row().await?;
        row.int4(int4("transit_seasons.season", number)?);
        row.date(season.start);
        row.date(season.end);
        for date in [season.dates.weekday, season.dates.saturday, season.dates.sunday] {
            match date {
                Some(date) => row.date(date),
                None => row.null(),
            }
        }
    }
    table.finish().await
}
