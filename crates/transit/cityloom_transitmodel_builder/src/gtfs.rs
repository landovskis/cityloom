//! Reads a GTFS feed (a zip) into agencies, routes, patterns, buses per hour and travel times. No I/O: it is given bytes.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Cursor, Read};

use cityloom_transitmodel::{Agency, DayKind, Pattern, Period, Route};
use time::{Date, Duration, Weekday};

/// Why a feed was refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum GtfsError {
    #[error("the file is not a zip")]
    NotAZip,
    #[error("the feed has no {0}")]
    MissingFile(String),
    #[error("{file} has no column {column}")]
    MissingColumn { file: String, column: String },
    #[error("{file} could not be read")]
    Malformed { file: String },
    #[error("{file} has a time that is not one: {value}")]
    BadTime { file: String, value: String },
    #[error("{file} has a date that is not one: {value}")]
    BadDate { file: String, value: String },
    #[error("a stop time names the stop {stop_id}, which stops.txt does not have")]
    DanglingStop { stop_id: String },
    #[error("the week must start on a Monday")]
    NotAMonday,
    #[error("the week is past the last date this reader can handle")]
    WeekOutOfRange,
    #[error("the feed has no pattern {0}")]
    UnknownPattern(String),
}

/// One CSV file of the feed: its columns and rows.
struct Table {
    file: &'static str,
    columns: HashMap<String, usize>,
    rows: Vec<csv::StringRecord>,
}

impl Table {
    fn parse(file: &'static str, text: &str) -> Result<Table, GtfsError> {
        let malformed = || GtfsError::Malformed { file: file.to_string() };
        let text = text.trim_start_matches('\u{feff}');
        let mut reader = csv::ReaderBuilder::new().flexible(true).trim(csv::Trim::All).from_reader(text.as_bytes());
        let columns = reader.headers().map_err(|_| malformed())?.iter().enumerate().map(|(i, name)| (name.to_string(), i)).collect();
        let rows = reader.records().collect::<Result<Vec<_>, _>>().map_err(|_| malformed())?;
        Ok(Table { file, columns, rows })
    }

    fn col(&self, name: &str) -> Result<usize, GtfsError> {
        self.columns.get(name).copied().ok_or_else(|| GtfsError::MissingColumn { file: self.file.to_string(), column: name.to_string() })
    }

    fn opt(&self, name: &str) -> Option<usize> {
        self.columns.get(name).copied()
    }

    fn malformed(&self) -> GtfsError {
        GtfsError::Malformed { file: self.file.to_string() }
    }
}

fn cell(row: &csv::StringRecord, index: usize) -> &str {
    row.get(index).unwrap_or("")
}

fn opt_cell<'a>(row: &'a csv::StringRecord, index: Option<usize>) -> &'a str {
    index.map_or("", |i| cell(row, i))
}

/// `H:MM:SS` where the hour may pass 24, as seconds.
fn parse_time(file: &str, value: &str) -> Result<u32, GtfsError> {
    let bad = || GtfsError::BadTime { file: file.to_string(), value: value.to_string() };
    let mut parts = value.split(':');
    let mut next = |max: u32| -> Result<u32, GtfsError> {
        let part = parts.next().ok_or_else(bad)?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        let n: u32 = part.parse().map_err(|_| bad())?;
        if n > max { Err(bad()) } else { Ok(n) }
    };
    let (h, m, s) = (next(1000)?, next(59)?, next(59)?);
    if parts.next().is_some() {
        return Err(bad());
    }
    Ok(h * 3600 + m * 60 + s)
}

fn parse_date(file: &str, value: &str) -> Result<Date, GtfsError> {
    let bad = || GtfsError::BadDate { file: file.to_string(), value: value.to_string() };
    if value.len() != 8 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let (y, m, d): (i32, u8, u8) = (value[..4].parse().map_err(|_| bad())?, value[4..6].parse().map_err(|_| bad())?, value[6..].parse().map_err(|_| bad())?);
    let month = time::Month::try_from(m).map_err(|_| bad())?;
    Date::from_calendar_date(y, month, d).map_err(|_| bad())
}

/// The days of a `calendar.txt` row and the dates it runs between.
#[derive(Debug)]
struct Weekly {
    days: [bool; 7],
    start: Date,
    end: Date,
}

/// A trip of a pattern: its service, the departures from its first stop, and its stop times.
#[derive(Debug)]
struct PatternTrip {
    service_id: String,
    id: String,
    first_departure: u32,
    departures: Vec<u32>,
    /// (arrival, departure) at each stop of the pattern.
    times: Vec<Option<(u32, u32)>>,
}

#[derive(Debug)]
struct StoredPattern {
    pattern: Pattern,
    /// Sorted by first departure, then id.
    trips: Vec<PatternTrip>,
}

/// A feed read once; the same feed and week always give the same answers.
#[derive(Debug)]
pub struct GtfsFeed {
    agencies: Vec<Agency>,
    routes: Vec<Route>,
    patterns: Vec<StoredPattern>,
    weekly: BTreeMap<String, Weekly>,
    exceptions: BTreeMap<(String, Date), u8>,
}

struct Files<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
}

impl Files<'_> {
    fn text(&mut self, name: &'static str) -> Result<Option<String>, GtfsError> {
        match self.zip.by_name(name) {
            Ok(mut entry) => {
                let mut text = String::new();
                entry.read_to_string(&mut text).map_err(|_| GtfsError::Malformed { file: name.to_string() })?;
                Ok(Some(text))
            }
            Err(zip::result::ZipError::FileNotFound) => Ok(None),
            Err(_) => Err(GtfsError::Malformed { file: name.to_string() }),
        }
    }

    fn required(&mut self, name: &'static str) -> Result<Table, GtfsError> {
        let text = self.text(name)?.ok_or_else(|| GtfsError::MissingFile(name.to_string()))?;
        Table::parse(name, &text)
    }

    fn optional(&mut self, name: &'static str) -> Result<Option<Table>, GtfsError> {
        self.text(name)?.map(|text| Table::parse(name, &text)).transpose()
    }
}

struct TripRow {
    route_id: String,
    service_id: String,
    direction: u8,
    shape_id: String,
}

impl GtfsFeed {
    pub fn from_zip(bytes: &[u8]) -> Result<GtfsFeed, GtfsError> {
        let mut files = Files { zip: zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| GtfsError::NotAZip)? };
        let agency = files.required("agency.txt")?;
        let routes = files.required("routes.txt")?;
        let trips = files.required("trips.txt")?;
        let stop_times = files.required("stop_times.txt")?;
        let stops = files.required("stops.txt")?;
        let calendar = files.optional("calendar.txt")?;
        let calendar_dates = files.optional("calendar_dates.txt")?;
        if calendar.is_none() && calendar_dates.is_none() {
            return Err(GtfsError::MissingFile("calendar.txt".to_string()));
        }
        let shapes = files.optional("shapes.txt")?;
        let frequencies = files.optional("frequencies.txt")?;

        let agencies = read_agencies(&agency)?;
        let routes = read_routes(&routes)?;
        let (weekly, exceptions) = read_service(calendar.as_ref(), calendar_dates.as_ref())?;
        let shapes = shapes.as_ref().map(read_shapes).transpose()?.unwrap_or_default();
        let frequencies = frequencies.as_ref().map(read_frequencies).transpose()?.unwrap_or_default();
        let patterns = read_patterns(&trips, &stop_times, &stops, &shapes, &frequencies)?;
        Ok(GtfsFeed { agencies, routes, patterns, weekly, exceptions })
    }

    /// Sorted by id.
    pub fn agencies(&self) -> &[Agency] {
        &self.agencies
    }

    /// Sorted by id.
    pub fn routes(&self) -> &[Route] {
        &self.routes
    }

    /// The route's patterns, in a fixed order.
    pub fn patterns(&self, route_id: &str) -> Vec<Pattern> {
        self.patterns.iter().filter(|p| p.pattern.route_id == route_id).map(|p| p.pattern.clone()).collect()
    }

    fn pattern(&self, id: &str) -> Result<&StoredPattern, GtfsError> {
        self.patterns.iter().find(|p| p.pattern.id == id).ok_or_else(|| GtfsError::UnknownPattern(id.to_string()))
    }

    fn runs_on(&self, service_id: &str, date: Date) -> bool {
        match self.exceptions.get(&(service_id.to_string(), date)) {
            Some(1) => true,
            Some(2) => false,
            _ => self.weekly.get(service_id).is_some_and(|w| w.start <= date && date <= w.end && w.days[usize::from(date.weekday().number_days_from_monday())]),
        }
    }

    /// Buses per hour in the period, on the week's Wednesday (weekday periods), Saturday or Sunday.
    /// `week_start` must be a Monday.
    pub fn trips_per_hour(&self, pattern_id: &str, week_start: Date, period: Period) -> Result<f64, GtfsError> {
        if week_start.weekday() != Weekday::Monday {
            return Err(GtfsError::NotAMonday);
        }
        let stored = self.pattern(pattern_id)?;
        let offset = match period.day_kind() {
            DayKind::Weekday => 2,
            DayKind::Saturday => 5,
            DayKind::Sunday => 6,
        };
        let day = week_start.checked_add(Duration::days(offset)).ok_or(GtfsError::WeekOutOfRange)?;
        let (from, to) = period.window_secs();
        let count =
            stored.trips.iter().filter(|t| self.runs_on(&t.service_id, day)).flat_map(|t| t.departures.iter()).filter(|d| (from..to).contains(d)).count();
        Ok(count as f64 / (f64::from(to - from) / 3600.0))
    }

    /// Seconds between two stops of the pattern's earliest trip; `None` if absent or out of order.
    pub fn scheduled_time(&self, pattern_id: &str, from_stop: &str, to_stop: &str) -> Result<Option<u32>, GtfsError> {
        let stored = self.pattern(pattern_id)?;
        let stops = &stored.pattern.stops;
        let Some(from) = stops.iter().position(|s| s == from_stop) else { return Ok(None) };
        let Some(to) = stops.iter().skip(from + 1).position(|s| s == to_stop).map(|i| i + from + 1) else { return Ok(None) };
        Ok(stored.trips.first().and_then(|t| match (t.times[from], t.times[to]) {
            (Some(a), Some(b)) => b.0.checked_sub(a.1),
            _ => None,
        }))
    }
}

fn read_agencies(t: &Table) -> Result<Vec<Agency>, GtfsError> {
    let (name, id) = (t.col("agency_name")?, t.opt("agency_id"));
    let mut agencies: Vec<Agency> = t.rows.iter().map(|r| Agency { id: opt_cell(r, id).to_string(), name: cell(r, name).to_string() }).collect();
    agencies.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(agencies)
}

fn read_routes(t: &Table) -> Result<Vec<Route>, GtfsError> {
    let (id, kind) = (t.col("route_id")?, t.col("route_type")?);
    let (agency, short, long) = (t.opt("agency_id"), t.opt("route_short_name"), t.opt("route_long_name"));
    let mut routes = Vec::new();
    for r in &t.rows {
        routes.push(Route {
            id: cell(r, id).to_string(),
            agency_id: opt_cell(r, agency).to_string(),
            short_name: opt_cell(r, short).to_string(),
            long_name: opt_cell(r, long).to_string(),
            route_type: cell(r, kind).parse().map_err(|_| t.malformed())?,
        });
    }
    routes.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(routes)
}

type Service = (BTreeMap<String, Weekly>, BTreeMap<(String, Date), u8>);

fn read_service(calendar: Option<&Table>, dates: Option<&Table>) -> Result<Service, GtfsError> {
    let mut weekly = BTreeMap::new();
    if let Some(t) = calendar {
        let id = t.col("service_id")?;
        let names = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
        let day_cols = names.iter().map(|n| t.col(n)).collect::<Result<Vec<_>, _>>()?;
        let (start, end) = (t.col("start_date")?, t.col("end_date")?);
        for r in &t.rows {
            let mut days = [false; 7];
            for (day, col) in days.iter_mut().zip(&day_cols) {
                *day = cell(r, *col) == "1";
            }
            let service = Weekly { days, start: parse_date(t.file, cell(r, start))?, end: parse_date(t.file, cell(r, end))? };
            weekly.insert(cell(r, id).to_string(), service);
        }
    }
    let mut exceptions = BTreeMap::new();
    if let Some(t) = dates {
        let (id, date, kind) = (t.col("service_id")?, t.col("date")?, t.col("exception_type")?);
        for r in &t.rows {
            let kind: u8 = cell(r, kind).parse().map_err(|_| t.malformed())?;
            exceptions.insert((cell(r, id).to_string(), parse_date(t.file, cell(r, date))?), kind);
        }
    }
    Ok((weekly, exceptions))
}

type Shapes = BTreeMap<String, Vec<(f64, f64)>>;

fn read_shapes(t: &Table) -> Result<Shapes, GtfsError> {
    let (id, lat, lon, seq) = (t.col("shape_id")?, t.col("shape_pt_lat")?, t.col("shape_pt_lon")?, t.col("shape_pt_sequence")?);
    let mut points: BTreeMap<String, Vec<(u32, f64, f64)>> = BTreeMap::new();
    for r in &t.rows {
        let number = |i: usize| cell(r, i).parse::<f64>().map_err(|_| t.malformed());
        let sequence: u32 = cell(r, seq).parse().map_err(|_| t.malformed())?;
        points.entry(cell(r, id).to_string()).or_default().push((sequence, number(lat)?, number(lon)?));
    }
    Ok(points
        .into_iter()
        .map(|(id, mut pts)| {
            pts.sort_by_key(|p| p.0);
            (id, pts.into_iter().map(|(_, a, b)| (a, b)).collect())
        })
        .collect())
}

/// For each trip, its (start, end, headway) windows.
fn read_frequencies(t: &Table) -> Result<BTreeMap<String, Vec<(u32, u32, u32)>>, GtfsError> {
    let (id, start, end, headway) = (t.col("trip_id")?, t.col("start_time")?, t.col("end_time")?, t.col("headway_secs")?);
    let mut out: BTreeMap<String, Vec<(u32, u32, u32)>> = BTreeMap::new();
    for r in &t.rows {
        let headway: u32 = cell(r, headway).parse().map_err(|_| t.malformed())?;
        if headway == 0 {
            return Err(t.malformed());
        }
        let window = (parse_time(t.file, cell(r, start))?, parse_time(t.file, cell(r, end))?, headway);
        out.entry(cell(r, id).to_string()).or_default().push(window);
    }
    Ok(out)
}

fn read_patterns(
    trips: &Table,
    stop_times: &Table,
    stops: &Table,
    shapes: &Shapes,
    frequencies: &BTreeMap<String, Vec<(u32, u32, u32)>>,
) -> Result<Vec<StoredPattern>, GtfsError> {
    let known_stops: BTreeSet<&str> = {
        let id = stops.col("stop_id")?;
        stops.rows.iter().map(|r| cell(r, id)).collect()
    };

    let (trip_id, route, service) = (trips.col("trip_id")?, trips.col("route_id")?, trips.col("service_id")?);
    let (direction, shape) = (trips.opt("direction_id"), trips.opt("shape_id"));
    let mut trip_rows: BTreeMap<String, TripRow> = BTreeMap::new();
    for r in &trips.rows {
        let dir = opt_cell(r, direction);
        let direction = if dir.is_empty() { 0 } else { dir.parse().map_err(|_| trips.malformed())? };
        trip_rows.insert(
            cell(r, trip_id).to_string(),
            TripRow { route_id: cell(r, route).to_string(), service_id: cell(r, service).to_string(), direction, shape_id: opt_cell(r, shape).to_string() },
        );
    }

    let (st_trip, st_arrival, st_departure) = (stop_times.col("trip_id")?, stop_times.col("arrival_time")?, stop_times.col("departure_time")?);
    let (st_stop, st_sequence) = (stop_times.col("stop_id")?, stop_times.col("stop_sequence")?);
    // trip -> (sequence, stop, arrival, departure)
    let mut calls: BTreeMap<&str, Vec<(u32, &str, Option<(u32, u32)>)>> = BTreeMap::new();
    for r in &stop_times.rows {
        let (arrival, departure) = (cell(r, st_arrival), cell(r, st_departure));
        let times = match (arrival.is_empty(), departure.is_empty()) {
            (true, true) => None,
            (true, false) => Some((parse_time(stop_times.file, departure)?, parse_time(stop_times.file, departure)?)),
            (false, true) => Some((parse_time(stop_times.file, arrival)?, parse_time(stop_times.file, arrival)?)),
            (false, false) => Some((parse_time(stop_times.file, arrival)?, parse_time(stop_times.file, departure)?)),
        };
        let stop = cell(r, st_stop);
        if !known_stops.contains(stop) {
            return Err(GtfsError::DanglingStop { stop_id: stop.to_string() });
        }
        let sequence: u32 = cell(r, st_sequence).parse().map_err(|_| stop_times.malformed())?;
        calls.entry(cell(r, st_trip)).or_default().push((sequence, stop, times));
    }

    type Key = (String, u8, Vec<String>);
    let mut grouped: BTreeMap<Key, Vec<PatternTrip>> = BTreeMap::new();
    let mut shape_of: BTreeMap<Key, Vec<(f64, f64)>> = BTreeMap::new();
    for (id, mut stop_calls) in calls {
        let Some(row) = trip_rows.get(id) else { continue };
        stop_calls.sort_by_key(|c| c.0);
        let Some(first) = stop_calls.iter().find_map(|c| c.2.map(|t| t.1)) else { continue };
        let key: Key = (row.route_id.clone(), row.direction, stop_calls.iter().map(|c| c.1.to_string()).collect());
        let departures = match frequencies.get(id) {
            Some(windows) => {
                let mut out = Vec::new();
                for &(start, end, headway) in windows {
                    out.extend((start..end).step_by(headway as usize));
                }
                out.sort_unstable();
                out
            }
            None => vec![first],
        };
        let trip = PatternTrip {
            service_id: row.service_id.clone(),
            id: id.to_string(),
            first_departure: first,
            departures,
            times: stop_calls.iter().map(|c| c.2).collect(),
        };
        if let Some(points) = shapes.get(&row.shape_id) {
            shape_of.entry(key.clone()).or_insert_with(|| points.clone());
        }
        grouped.entry(key).or_default().push(trip);
    }

    let mut next_n: BTreeMap<(String, u8), usize> = BTreeMap::new();
    let mut patterns = Vec::new();
    for ((route_id, direction, stops), mut trips) in grouped {
        let n = next_n.entry((route_id.clone(), direction)).or_default();
        let id = format!("{route_id}:{direction}:{n}");
        *n += 1;
        trips.sort_by(|a, b| (a.first_departure, &a.id).cmp(&(b.first_departure, &b.id)));
        let shape = shape_of.remove(&(route_id.clone(), direction, stops.clone())).unwrap_or_default();
        patterns.push(StoredPattern { pattern: Pattern { id, route_id, direction, stops, shape }, trips });
    }
    Ok(patterns)
}
