//! Reads back the schedules `schedule.rs` saved: each feed's, from the thirteen tables, as the reader of the feed made
//! it. Every list is sorted here, by the bytes of the ids, which the database's collation need not keep. What a network
//! shares between patterns (stop ids, a service's dates) is shared again.
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use cityloom_transitmodel::{
    Agency, Feed, Headway, Period, Route, SampledDates, Season, ServiceDay, ServicePattern, Stop, Timing, TransitNetwork, Trip, Weekly,
};
use cityloom_transitmodel_builder::TransitError;
use cityloom_transitmodel_builder::aggregate::Schedule;
use sqlx::postgres::{PgConnection, PgRow};
use sqlx::{AssertSqlSafe, Row};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{PgJobs, store_error};

/// What a row holds is nothing `schedule.rs` writes; logged by the `column`.
fn corrupt(column: &'static str) -> TransitError {
    tracing::error!(column, "a transit schedule could not be read back");
    TransitError::Store
}

fn get<'r, T>(row: &'r PgRow, column: &str) -> Result<T, TransitError>
where
    T: sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres>,
{
    row.try_get(column).map_err(store_error)
}

/// An `int4` column as the unsigned or narrower number it was.
fn number<T: TryFrom<i32>>(row: &PgRow, column: &'static str) -> Result<T, TransitError> {
    T::try_from(get::<i32>(row, column)?).map_err(|_| corrupt(column))
}

/// The version's rows of one table.
async fn rows(tx: &mut PgConnection, table: &'static str, version: Uuid) -> Result<Vec<PgRow>, TransitError> {
    // The table is one of this file's names.
    sqlx::query(AssertSqlSafe(format!("select * from {table} where version_id = $1"))).bind(version).fetch_all(tx).await.map_err(store_error)
}

/// Each key's values, in the order of their numbers.
fn in_order<T>(numbered: HashMap<String, BTreeMap<u32, T>>) -> HashMap<String, Vec<T>> {
    numbered.into_iter().map(|(key, values)| (key, values.into_values().collect())).collect()
}

/// Two arrays of one row, which hold one value each for the same things, paired; refused by the `column` of the second
/// when their lengths differ.
fn zipped<A, B>(first: Vec<A>, second: Vec<B>, column: &'static str) -> Result<impl Iterator<Item = (A, B)>, TransitError> {
    if first.len() != second.len() {
        return Err(corrupt(column));
    }
    Ok(first.into_iter().zip(second))
}

impl PgJobs {
    /// The schedule of each feed's loaded version, in the order of `feeds`; a feed with none is left out.
    pub async fn schedules(&self, feeds: &[Feed]) -> Result<Vec<Schedule>, TransitError> {
        // One snapshot, so that a schedule saved meanwhile is seen whole or not at all.
        let mut tx = self.pool.begin().await.map_err(store_error)?;
        sqlx::query("set transaction isolation level repeatable read read only").execute(&mut *tx).await.map_err(store_error)?;
        let mut schedules = Vec::new();
        for feed in feeds {
            let loaded = sqlx::query(
                "select v.id, v.sha256, v.fetched_at from transit_feed_versions v join transit_loads l on l.version_id = v.id \
                 where v.feed_id = $1 and l.loaded_at is not null order by v.fetched_at desc limit 1",
            )
            .bind(&feed.id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(store_error)?;
            let Some(loaded) = loaded else { continue };
            let network = network(&mut tx, get(&loaded, "id")?, feed).await?;
            schedules.push(Schedule {
                feed: feed.id.clone(),
                version: get(&loaded, "sha256")?,
                fetched: get::<OffsetDateTime>(&loaded, "fetched_at")?.date(),
                network,
            });
        }
        tx.commit().await.map_err(store_error)?;
        Ok(schedules)
    }
}

async fn network(tx: &mut PgConnection, version: Uuid, feed: &Feed) -> Result<TransitNetwork, TransitError> {
    Ok(TransitNetwork {
        feeds: vec![feed.clone()],
        agencies: agencies(tx, version).await?,
        routes: routes(tx, version).await?,
        stops: stops(tx, version).await?,
        seasons: seasons(tx, version).await?,
    })
}

async fn agencies(tx: &mut PgConnection, version: Uuid) -> Result<Vec<Agency>, TransitError> {
    let mut agencies = rows(tx, "transit_agencies", version)
        .await?
        .iter()
        .map(|row| Ok(Agency { id: get(row, "agency_id")?, name: get(row, "name")? }))
        .collect::<Result<Vec<_>, TransitError>>()?;
    agencies.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(agencies)
}

async fn stops(tx: &mut PgConnection, version: Uuid) -> Result<Vec<Stop>, TransitError> {
    let mut stops = rows(tx, "transit_stops", version)
        .await?
        .iter()
        .map(|row| Ok(Stop { id: get(row, "stop_id")?, name: get(row, "name")?, lat: get(row, "lat")?, lon: get(row, "lon")? }))
        .collect::<Result<Vec<_>, TransitError>>()?;
    stops.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(stops)
}

async fn seasons(tx: &mut PgConnection, version: Uuid) -> Result<Vec<Season>, TransitError> {
    let mut seasons = BTreeMap::new();
    for row in rows(tx, "transit_seasons", version).await? {
        let season = Season {
            start: get(&row, "start_date")?,
            end: get(&row, "end_date")?,
            dates: SampledDates { weekday: get(&row, "weekday_date")?, saturday: get(&row, "saturday_date")?, sunday: get(&row, "sunday_date")? },
        };
        seasons.insert(number::<u32>(&row, "season")?, season);
    }
    Ok(seasons.into_values().collect())
}

/// The routes, each with its patterns.
async fn routes(tx: &mut PgConnection, version: Uuid) -> Result<Vec<Route>, TransitError> {
    let mut routes = BTreeMap::new();
    for row in rows(tx, "transit_routes", version).await? {
        let route = Route {
            id: get(&row, "route_id")?,
            agency_id: get(&row, "agency_id")?,
            short_name: get(&row, "short_name")?,
            long_name: get(&row, "long_name")?,
            route_type: number(&row, "route_type")?,
            patterns: Vec::new(),
        };
        routes.insert(route.id.clone(), route);
    }
    // In id order, so each route's patterns come sorted.
    for (route, pattern) in patterns(tx, version).await?.into_values() {
        routes.get_mut(&route).ok_or_else(|| corrupt("transit_patterns.route_id"))?.patterns.push(pattern);
    }
    Ok(routes.into_values().collect())
}

/// The patterns by id, each with its route's id.
async fn patterns(tx: &mut PgConnection, version: Uuid) -> Result<BTreeMap<String, (String, ServicePattern)>, TransitError> {
    let mut stops = pattern_stops(tx, version).await?;
    let mut timings = pattern_timings(tx, version).await?;
    let mut departures = pattern_service(tx, version).await?;
    let mut service_days = service_days(tx, version).await?;
    let mut patterns = BTreeMap::new();
    for row in rows(tx, "transit_patterns", version).await? {
        let id: String = get(&row, "pattern_id")?;
        let lats: Vec<f64> = get(&row, "shape_lats")?;
        let lons: Vec<f64> = get(&row, "shape_lons")?;
        let pattern = ServicePattern {
            id: id.clone(),
            direction: number(&row, "direction")?,
            stops: stops.remove(&id).unwrap_or_default(),
            shape: zipped(lats, lons, "transit_patterns.shape_lons")?.collect::<Vec<_>>().into(),
            departures: departures.remove(&id).unwrap_or_default(),
            timings: timings.remove(&id).unwrap_or_default(),
            service_days: service_days.remove(&id).unwrap_or_default(),
        };
        patterns.insert(id, (get(&row, "route_id")?, pattern));
    }
    Ok(patterns)
}

/// Each pattern's stops in the order called, each id held once.
async fn pattern_stops(tx: &mut PgConnection, version: Uuid) -> Result<HashMap<String, Vec<Arc<str>>>, TransitError> {
    let mut ids: HashMap<String, Arc<str>> = HashMap::new();
    let mut calls: HashMap<String, BTreeMap<u32, Arc<str>>> = HashMap::new();
    for row in rows(tx, "transit_pattern_stops", version).await? {
        let stop: String = get(&row, "stop_id")?;
        let shared = Arc::clone(ids.entry(stop).or_insert_with_key(|stop| stop.as_str().into()));
        calls.entry(get(&row, "pattern_id")?).or_default().insert(number(&row, "seq")?, shared);
    }
    Ok(in_order(calls))
}

/// Each pattern's timings, by their number.
async fn pattern_timings(tx: &mut PgConnection, version: Uuid) -> Result<HashMap<String, Vec<Timing>>, TransitError> {
    let mut timings: HashMap<String, BTreeMap<u32, Timing>> = HashMap::new();
    for row in rows(tx, "transit_pattern_timings", version).await? {
        let arrivals: Vec<Option<i32>> = get(&row, "arrival_s")?;
        let departures: Vec<Option<i32>> = get(&row, "departure_s")?;
        let timing = zipped(arrivals, departures, "transit_pattern_timings.departure_s")?
            .map(|call| match call {
                (Some(arrival), Some(departure)) => Ok(Some((arrival, departure))),
                (None, None) => Ok(None),
                _ => Err(corrupt("transit_pattern_timings.departure_s")),
            })
            .collect::<Result<_, _>>()?;
        timings.entry(get(&row, "pattern_id")?).or_default().insert(number(&row, "timing")?, timing);
    }
    Ok(in_order(timings))
}

/// Each pattern's departures in each period, by season. `buses_per_hour` follows from them.
async fn pattern_service(tx: &mut PgConnection, version: Uuid) -> Result<HashMap<String, Vec<[u32; 6]>>, TransitError> {
    let mut counts: HashMap<String, BTreeMap<u32, [u32; 6]>> = HashMap::new();
    for row in rows(tx, "transit_pattern_service", version).await? {
        let name: String = get(&row, "period")?;
        let period = Period::ALL.iter().position(|period| period.name() == name).ok_or_else(|| corrupt("transit_pattern_service.period"))?;
        let seasons = counts.entry(get(&row, "pattern_id")?).or_default();
        seasons.entry(number(&row, "season")?).or_default()[period] = number(&row, "trips")?;
    }
    Ok(in_order(counts))
}

/// Each service with no trips yet, as a pattern's day starts from it.
async fn services(tx: &mut PgConnection, version: Uuid) -> Result<HashMap<String, ServiceDay>, TransitError> {
    // By service: the dates added to it and those removed.
    let mut dates: HashMap<String, (Vec<Date>, Vec<Date>)> = HashMap::new();
    for row in rows(tx, "transit_service_dates", version).await? {
        let (added, removed) = dates.entry(get(&row, "service_id")?).or_default();
        if get(&row, "added")? { added } else { removed }.push(get(&row, "date")?);
    }
    let shared = |mut dates: Vec<Date>| -> Arc<[Date]> {
        dates.sort_unstable();
        dates.into()
    };

    let mut services = HashMap::new();
    for row in rows(tx, "transit_services", version).await? {
        let id: String = get(&row, "service_id")?;
        let weekly = match (get::<Option<Vec<bool>>>(&row, "weekdays")?, get(&row, "start_date")?, get(&row, "end_date")?) {
            (Some(days), Some(start), Some(end)) => Some(Weekly { days: days.try_into().map_err(|_| corrupt("transit_services.weekdays"))?, start, end }),
            (None, None, None) => None,
            _ => return Err(corrupt("transit_services.weekdays")),
        };
        let (added, removed) = dates.remove(&id).unwrap_or_default();
        let day = ServiceDay { service_id: id.clone(), weekly, added: shared(added), removed: shared(removed), trips: Vec::new() };
        services.insert(id, day);
    }
    Ok(services)
}

/// Each pattern's service days, sorted by service id, with their trips sorted by id.
async fn service_days(tx: &mut PgConnection, version: Uuid) -> Result<HashMap<String, Vec<ServiceDay>>, TransitError> {
    let services = services(tx, version).await?;
    let mut headways: HashMap<String, Vec<Headway>> = HashMap::new();
    for row in rows(tx, "transit_trip_headways", version).await? {
        let headway = Headway { start: number(&row, "start_s")?, end: number(&row, "end_s")?, every: number(&row, "headway_s")? };
        headways.entry(get(&row, "trip_id")?).or_default().push(headway);
    }

    let mut trips: HashMap<String, BTreeMap<String, Vec<Trip>>> = HashMap::new();
    for row in rows(tx, "transit_trips", version).await? {
        let id: String = get(&row, "trip_id")?;
        let mut windows = headways.remove(&id).unwrap_or_default();
        windows.sort_unstable();
        let trip = Trip { id, start: number(&row, "start_s")?, timing: number(&row, "timing")?, headways: windows };
        trips.entry(get(&row, "pattern_id")?).or_default().entry(get(&row, "service_id")?).or_default().push(trip);
    }

    trips
        .into_iter()
        .map(|(pattern, by_service)| {
            let days = by_service
                .into_iter()
                .map(|(service, mut trips)| {
                    trips.sort_by(|a, b| a.id.cmp(&b.id));
                    let day = services.get(&service).ok_or_else(|| corrupt("transit_trips.service_id"))?;
                    Ok(ServiceDay { trips, ..day.clone() })
                })
                .collect::<Result<Vec<_>, TransitError>>()?;
            Ok((pattern, days))
        })
        .collect()
}
