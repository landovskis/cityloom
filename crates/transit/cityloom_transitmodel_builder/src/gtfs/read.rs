//! The feed's files, each read from the zip as a stream of CSV rows that share one record.
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use cityloom_transitmodel::{Agency, Headway, Route, Stop};
use time::Date;
use zip::result::ZipError;

use super::patterns::{Buckets, Call, TripRow};
use super::{GtfsError, Limits, TEXT_CAP};
use crate::days::Calendar;

/// The feed's zip, and the most read from it.
pub(super) struct Zip {
    archive: zip::ZipArchive<BufReader<File>>,
    limits: Limits,
    /// What is left of [`Limits::kept_bytes`].
    budget: Budget,
    /// What is left of [`Limits::total_bytes`].
    unpacked: Budget,
}

/// The bytes that may still be kept in memory, or unpacked, shared by the files.
#[derive(Clone)]
struct Budget(Rc<Cell<u64>>);

/// The bytes a kept row is counted as, over its own.
const ROW_COST: u64 = 64;

impl Budget {
    /// Charges a row, or an entry kept like one, of `bytes` of its own.
    fn row(&self, file: &str, bytes: usize) -> Result<(), GtfsError> {
        self.take(file, bytes as u64 + ROW_COST)
    }

    fn take(&self, file: &str, bytes: u64) -> Result<(), GtfsError> {
        let left = self.0.get().checked_sub(bytes).ok_or_else(|| too_large(file, "kept_bytes"))?;
        self.0.set(left);
        Ok(())
    }
}

/// The most bytes read for one record or header. A small compressed file can unpack into a field with no end.
const RECORD_CAP: usize = 1 << 20;

/// A source that fails once `left` bytes are read and more are asked for.
struct Capped<R> {
    source: R,
    left: usize,
}

impl<R: Read> Read for Capped<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a record over the cap"));
        }
        let most = buffer.len().min(self.left);
        let read = self.source.read(&mut buffer[..most])?;
        self.left -= read;
        Ok(read)
    }
}

/// The error of a file that unpacks past a limit, the one named, carried by an `io::Error` through the CSV reader.
#[derive(Debug, thiserror::Error)]
#[error("a file over the limit")]
struct OverLimit(&'static str);

fn over(limit: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, OverLimit(limit))
}

/// One file of the zip, which fails once it has given `left` bytes and has more, or the zip's files have together
/// given what `total` holds.
struct Bounded<R> {
    source: R,
    left: u64,
    total: Budget,
}

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            // One byte more tells a file of exactly the limit from a longer one.
            return match self.source.read(&mut [0])? {
                0 => Ok(0),
                _ => Err(over("file_bytes")),
            };
        }
        let most = usize::try_from(self.left).map_or(buffer.len(), |left| buffer.len().min(left));
        let read = self.source.read(&mut buffer[..most])?;
        self.left -= read as u64;
        let total = self.total.0.get().checked_sub(read as u64).ok_or_else(|| over("total_bytes"))?;
        self.total.0.set(total);
        Ok(read)
    }
}

/// Whether the error is of our disk. A damaged zip makes errors too, which the system did not give or which say that a
/// position asked for is not one.
fn is_our_disk(error: &io::Error) -> bool {
    error.raw_os_error().is_some() && error.kind() != io::ErrorKind::InvalidInput
}

fn read_failure(file: &str, error: &io::Error) -> GtfsError {
    if let Some(&OverLimit(limit)) = error.get_ref().and_then(<dyn std::error::Error + Send + Sync>::downcast_ref) {
        return too_large(file, limit);
    }
    if is_our_disk(error) {
        tracing::error!(file, %error, "our disk failed while the feed was read");
        GtfsError::Scratch
    } else {
        tracing::warn!(file, %error, "a feed file could not be read");
        malformed(file)
    }
}

pub(super) fn too_large(file: &str, limit: &str) -> GtfsError {
    tracing::warn!(file, limit, "the feed is over a limit");
    GtfsError::TooLarge { file: file.to_string() }
}

/// A copy of a text to keep, if it is at most [`TEXT_CAP`] bytes.
fn text(file: &str, value: &str) -> Result<String, GtfsError> {
    if value.len() > TEXT_CAP { Err(too_large(file, "TEXT_CAP")) } else { Ok(value.to_string()) }
}

/// The start of a refused value, short enough to show in an error.
fn shown(value: &str) -> String {
    value.chars().take(64).collect()
}

fn malformed(file: &str) -> GtfsError {
    GtfsError::Malformed { file: file.to_string() }
}

fn duplicate(file: &str, id: &str) -> GtfsError {
    GtfsError::Duplicate { file: file.to_string(), id: shown(id) }
}

pub(super) fn open_zip(path: &Path, limits: Limits) -> Result<Zip, GtfsError> {
    // Linux opens a directory and fails only later, as if the zip were bad.
    let opened = File::open(path).and_then(|file| match file.metadata()?.is_dir() {
        true => Err(std::io::ErrorKind::IsADirectory.into()),
        false => Ok(file),
    });
    let file = opened.map_err(|error| {
        tracing::error!(path = %path.display(), %error, "the feed's file could not be opened");
        GtfsError::Scratch
    })?;
    let archive = zip::ZipArchive::new(BufReader::new(file)).map_err(|error| match error {
        ZipError::Io(error) if is_our_disk(&error) => {
            tracing::error!(path = %path.display(), %error, "our disk failed while the feed was opened");
            GtfsError::Scratch
        }
        _ => {
            tracing::warn!(path = %path.display(), %error, "the feed is not read as a zip");
            GtfsError::NotAZip
        }
    })?;
    Ok(Zip { archive, limits, budget: Budget(Rc::new(Cell::new(limits.kept_bytes))), unpacked: Budget(Rc::new(Cell::new(limits.total_bytes))) })
}

/// One CSV file of the feed: its columns, and its rows still to be read.
struct Csv<R: Read> {
    file: &'static str,
    columns: HashMap<String, usize>,
    reader: csv::Reader<Capped<R>>,
    max_rows: usize,
    /// What each row is charged to; `None` for a file whose rows are not kept as they are.
    budget: Option<Budget>,
}

impl<R: Read> Csv<R> {
    fn new(file: &'static str, source: R, max_rows: usize, budget: Option<Budget>) -> Result<Csv<R>, GtfsError> {
        let source = Capped { source, left: RECORD_CAP };
        let mut reader = csv::ReaderBuilder::new().flexible(true).trim(csv::Trim::All).from_reader(source);
        let headers = reader.headers().map_err(|error| Self::failure(file, &error))?;
        // The CSV reader skips a byte order mark it gets in one piece; this takes one it did not.
        let columns = headers.iter().enumerate().map(|(i, name)| (name.trim_start_matches('\u{feff}').to_string(), i)).collect();
        reader.get_mut().left = RECORD_CAP;
        Ok(Csv { file, columns, reader, max_rows, budget })
    }

    fn failure(file: &str, error: &csv::Error) -> GtfsError {
        match error.kind() {
            csv::ErrorKind::Io(error) => read_failure(file, error),
            _ => {
                tracing::warn!(file, %error, "a feed file could not be read");
                malformed(file)
            }
        }
    }

    fn col(&self, name: &str) -> Result<usize, GtfsError> {
        self.opt(name).ok_or_else(|| GtfsError::MissingColumn { file: self.file.to_string(), column: name.to_string() })
    }

    fn opt(&self, name: &str) -> Option<usize> {
        self.columns.get(name).copied()
    }

    /// Hands each row in turn to `row`.
    fn rows(mut self, mut row: impl FnMut(&csv::StringRecord) -> Result<(), GtfsError>) -> Result<(), GtfsError> {
        let mut record = csv::StringRecord::new();
        let mut rows = 0;
        while self.reader.read_record(&mut record).map_err(|error| Self::failure(self.file, &error))? {
            // What the CSV reader has read ahead was taken from the record before's share.
            self.reader.get_mut().left = RECORD_CAP;
            rows += 1;
            if rows > self.max_rows {
                return Err(too_large(self.file, "rows"));
            }
            if let Some(budget) = &self.budget {
                budget.row(self.file, record.as_slice().len())?;
            }
            row(&record)?;
        }
        Ok(())
    }
}

/// The feed's file of that name, if it has one.
fn optional<'z>(zip: &'z mut Zip, name: &'static str) -> Result<Option<Csv<impl Read + 'z>>, GtfsError> {
    let limits = zip.limits;
    let (max_rows, budget) = match name {
        "stop_times.txt" => (limits.stop_time_rows, None),
        "shapes.txt" => (limits.shape_rows, None),
        _ => (usize::MAX, Some(zip.budget.clone())),
    };
    let total = zip.unpacked.clone();
    match zip.archive.by_name(name) {
        Ok(entry) => Csv::new(name, Bounded { source: entry, left: limits.file_bytes, total }, max_rows, budget).map(Some),
        Err(ZipError::FileNotFound) => Ok(None),
        Err(ZipError::Io(error)) => Err(read_failure(name, &error)),
        Err(_) => Err(malformed(name)),
    }
}

fn required<'z>(zip: &'z mut Zip, name: &'static str) -> Result<Csv<impl Read + 'z>, GtfsError> {
    optional(zip, name)?.ok_or_else(|| GtfsError::MissingFile(name.to_string()))
}

fn cell(row: &csv::StringRecord, index: usize) -> &str {
    row.get(index).unwrap_or("")
}

fn opt_cell(row: &csv::StringRecord, index: Option<usize>) -> &str {
    index.map_or("", |i| cell(row, i))
}

/// `H:MM:SS` where the hour may pass 24, as seconds.
fn parse_time(file: &str, value: &str) -> Result<u32, GtfsError> {
    let bad = || GtfsError::BadTime { file: file.to_string(), value: shown(value) };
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
    let bad = || GtfsError::BadDate { file: file.to_string(), value: shown(value) };
    if value.len() != 8 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let (y, m, d): (i32, u8, u8) = (value[..4].parse().map_err(|_| bad())?, value[4..6].parse().map_err(|_| bad())?, value[6..].parse().map_err(|_| bad())?);
    let month = time::Month::try_from(m).map_err(|_| bad())?;
    Date::from_calendar_date(y, month, d).map_err(|_| bad())
}

/// The arrival and departure of a stop time: either one stands for the other when the feed gives only one.
fn call_times(file: &str, arrival: &str, departure: &str) -> Result<Option<(u32, u32)>, GtfsError> {
    if arrival.is_empty() && departure.is_empty() {
        return Ok(None);
    }
    let given = |value: &str, other: &str| parse_time(file, if value.is_empty() { other } else { value });
    Ok(Some((given(arrival, departure)?, given(departure, arrival)?)))
}

/// Refuses a kept id or name with a NUL byte, which Postgres takes in no text.
fn no_nul(file: &str, texts: &[&str]) -> Result<(), GtfsError> {
    if texts.iter().any(|text| text.contains('\0')) { Err(malformed(file)) } else { Ok(()) }
}

/// A latitude or longitude, finite and at most `limit` degrees from zero.
fn degrees(file: &str, text: &str, limit: f64) -> Result<f64, GtfsError> {
    text.parse::<f64>().ok().filter(|value| value.abs() <= limit).ok_or_else(|| malformed(file))
}

/// The first id that `sorted` holds twice.
fn twice<T>(sorted: &[T], id: impl Fn(&T) -> &str) -> Option<&str> {
    sorted.windows(2).find(|pair| id(&pair[0]) == id(&pair[1])).map(|pair| id(&pair[0]))
}

/// The bus routes (type 3, and 700 to 799), sorted by id.
pub(super) fn bus_routes(zip: &mut Zip) -> Result<Vec<Route>, GtfsError> {
    let t = required(zip, "routes.txt")?;
    let file = t.file;
    let (id, kind) = (t.col("route_id")?, t.col("route_type")?);
    let (agency, short, long) = (t.opt("agency_id"), t.opt("route_short_name"), t.opt("route_long_name"));
    let mut routes = Vec::new();
    t.rows(|r| {
        routes.push(Route {
            id: text(file, cell(r, id))?,
            agency_id: text(file, opt_cell(r, agency))?,
            short_name: text(file, opt_cell(r, short))?,
            long_name: text(file, opt_cell(r, long))?,
            route_type: cell(r, kind).parse().map_err(|_| malformed(file))?,
            patterns: Vec::new(),
        });
        Ok(())
    })?;
    routes.sort_by(|a, b| a.id.cmp(&b.id));
    if let Some(id) = twice(&routes, |route| &route.id) {
        return Err(duplicate(file, id));
    }
    routes.retain(|route| route.route_type == 3 || (700..800).contains(&route.route_type));
    for route in &routes {
        no_nul(file, &[&route.id, &route.agency_id, &route.short_name, &route.long_name])?;
    }
    Ok(routes)
}

/// The agencies of `routes`, sorted by id. A route that names none is given the feed's only agency.
pub(super) fn agencies_of(zip: &mut Zip, routes: &mut [Route]) -> Result<Vec<Agency>, GtfsError> {
    let budget = zip.budget.clone();
    let t = required(zip, "agency.txt")?;
    let file = t.file;
    let (name, id) = (t.col("agency_name")?, t.opt("agency_id"));
    let mut agencies = Vec::new();
    t.rows(|r| {
        agencies.push(Agency { id: text(file, opt_cell(r, id))?, name: text(file, cell(r, name))? });
        Ok(())
    })?;
    agencies.sort_by(|a, b| a.id.cmp(&b.id));
    if let Some(id) = twice(&agencies, |agency| &agency.id) {
        return Err(duplicate(file, id));
    }
    if let [only] = agencies.as_slice() {
        for route in routes.iter_mut().filter(|route| route.agency_id.is_empty()) {
            // A copy that no row of the feed paid for.
            budget.take(file, only.id.len() as u64)?;
            route.agency_id.clone_from(&only.id);
        }
    }
    let named: HashSet<&str> = routes.iter().map(|route| route.agency_id.as_str()).collect();
    agencies.retain(|agency| named.contains(agency.id.as_str()));
    for agency in &agencies {
        no_nul(file, &[&agency.id, &agency.name])?;
    }
    Ok(agencies)
}

/// When each service runs, from `calendar.txt`, `calendar_dates.txt` or both.
pub(super) fn calendar(zip: &mut Zip) -> Result<Calendar, GtfsError> {
    let mut calendar = Calendar::default();
    let has_weekly = weekly(zip, &mut calendar)?;
    let has_exceptions = exceptions(zip, &mut calendar)?;
    if has_weekly || has_exceptions { Ok(calendar) } else { Err(GtfsError::MissingFile("calendar.txt".to_string())) }
}

/// Whether there is a `calendar.txt`.
fn weekly(zip: &mut Zip, calendar: &mut Calendar) -> Result<bool, GtfsError> {
    let Some(t) = optional(zip, "calendar.txt")? else { return Ok(false) };
    let file = t.file;
    let id = t.col("service_id")?;
    let mut day_cols = [0; 7];
    for (col, name) in day_cols.iter_mut().zip(["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"]) {
        *col = t.col(name)?;
    }
    let (start, end) = (t.col("start_date")?, t.col("end_date")?);
    let mut seen = HashSet::new();
    t.rows(|r| {
        let service = cell(r, id);
        if !seen.insert(text(file, service)?) {
            return Err(duplicate(file, service));
        }
        let days = day_cols.map(|col| cell(r, col) == "1");
        calendar.add_weekly(service, days, parse_date(file, cell(r, start))?, parse_date(file, cell(r, end))?);
        Ok(())
    })?;
    Ok(true)
}

/// Whether there is a `calendar_dates.txt`.
fn exceptions(zip: &mut Zip, calendar: &mut Calendar) -> Result<bool, GtfsError> {
    let Some(t) = optional(zip, "calendar_dates.txt")? else { return Ok(false) };
    let file = t.file;
    let (id, date, kind) = (t.col("service_id")?, t.col("date")?, t.col("exception_type")?);
    t.rows(|r| {
        let kind: u8 = cell(r, kind).parse().map_err(|_| malformed(file))?;
        calendar.add_exception(&text(file, cell(r, id))?, parse_date(file, cell(r, date))?, kind);
        Ok(())
    })?;
    Ok(true)
}

/// The longest headway read: a day.
const MAX_HEADWAY_SECS: u32 = 86_400;

/// For each trip of `frequencies.txt`, its windows, sorted; no two of one trip start at the same time.
pub(super) fn frequencies(zip: &mut Zip) -> Result<HashMap<String, Vec<Headway>>, GtfsError> {
    let mut out: HashMap<String, Vec<Headway>> = HashMap::new();
    let Some(t) = optional(zip, "frequencies.txt")? else { return Ok(out) };
    let file = t.file;
    let (id, start, end, headway) = (t.col("trip_id")?, t.col("start_time")?, t.col("end_time")?, t.col("headway_secs")?);
    t.rows(|r| {
        let headway: u32 = cell(r, headway).parse().map_err(|_| malformed(file))?;
        if headway == 0 || headway > MAX_HEADWAY_SECS {
            return Err(malformed(file));
        }
        let window = Headway { start: parse_time(file, cell(r, start))?, end: parse_time(file, cell(r, end))?, every: headway };
        out.entry(text(file, cell(r, id))?).or_default().push(window);
        Ok(())
    })?;
    out.values_mut().for_each(|windows| windows.sort_unstable());
    let twice = out.iter().filter(|(_, windows)| windows.windows(2).any(|pair| pair[0].start == pair[1].start));
    match twice.map(|(trip, _)| trip).min() {
        Some(trip) => Err(duplicate(file, trip)),
        None => Ok(out),
    }
}

/// A row of `stops.txt`; its coordinates are read only if a pattern uses it.
pub(super) struct StopRow {
    id: String,
    name: String,
    lat: String,
    lon: String,
}

/// Every stop, sorted by id, so that the order of the indices is the order of the ids.
pub(super) fn stops(zip: &mut Zip) -> Result<Vec<StopRow>, GtfsError> {
    let t = required(zip, "stops.txt")?;
    let file = t.file;
    let id = t.col("stop_id")?;
    let (name, lat, lon) = (t.opt("stop_name"), t.opt("stop_lat"), t.opt("stop_lon"));
    let mut stops = Vec::new();
    t.rows(|r| {
        let kept = |col| text(file, opt_cell(r, col));
        stops.push(StopRow { id: text(file, cell(r, id))?, name: kept(name)?, lat: kept(lat)?, lon: kept(lon)? });
        Ok(())
    })?;
    stops.sort_by(|a, b| a.id.cmp(&b.id));
    match twice(&stops, |stop| &stop.id) {
        Some(id) => Err(duplicate(file, id)),
        None => Ok(stops),
    }
}

/// The stops at the indices `used`, by index.
pub(super) fn used_stops(stops: &[StopRow], used: &BTreeSet<u32>) -> Result<BTreeMap<u32, Stop>, GtfsError> {
    used.iter()
        .map(|&index| {
            let row = &stops[index as usize];
            no_nul("stops.txt", &[&row.id, &row.name])?;
            if row.lat.is_empty() || row.lon.is_empty() {
                return Err(GtfsError::MissingCoordinates { stop_id: shown(&row.id) });
            }
            let (lat, lon) = (degrees("stops.txt", &row.lat, 90.0)?, degrees("stops.txt", &row.lon, 180.0)?);
            Ok((index, Stop { id: row.id.clone(), name: row.name.clone(), lat, lon }))
        })
        .collect()
}

/// The ids of the shapes `shapes.txt` has, sorted.
pub(super) fn shape_ids(zip: &mut Zip) -> Result<Vec<String>, GtfsError> {
    let budget = zip.budget.clone();
    let Some(t) = optional(zip, "shapes.txt")? else { return Ok(Vec::new()) };
    let file = t.file;
    let id = t.col("shape_id")?;
    let mut ids = BTreeSet::new();
    t.rows(|r| {
        if !ids.contains(cell(r, id)) {
            budget.row(file, cell(r, id).len())?;
            ids.insert(text(file, cell(r, id))?);
        }
        Ok(())
    })?;
    Ok(ids.into_iter().collect())
}

/// A shape's points (latitude, longitude), in order.
pub(super) type Shape = Arc<[(f64, f64)]>;

/// The points, in order, of the shapes at the indices `used` of `ids`.
pub(super) fn shapes(zip: &mut Zip, ids: &[String], used: &BTreeSet<u32>) -> Result<HashMap<u32, Shape>, GtfsError> {
    let budget = zip.budget.clone();
    let Some(t) = optional(zip, "shapes.txt")? else { return Ok(HashMap::new()) };
    let file = t.file;
    let (id, lat, lon, seq) = (t.col("shape_id")?, t.col("shape_pt_lat")?, t.col("shape_pt_lon")?, t.col("shape_pt_sequence")?);
    let mut points: HashMap<u32, Vec<(u32, f64, f64)>> = HashMap::new();
    t.rows(|r| {
        let sequence: u32 = cell(r, seq).parse().map_err(|_| malformed(file))?;
        let point = (sequence, degrees(file, cell(r, lat), 90.0)?, degrees(file, cell(r, lon), 180.0)?);
        if let Ok(index) = ids.binary_search_by(|known| known.as_str().cmp(cell(r, id)))
            && used.contains(&(index as u32))
        {
            budget.take(file, size_of_val(&point) as u64)?;
            points.entry(index as u32).or_default().push(point);
        }
        Ok(())
    })?;
    Ok(points
        .into_iter()
        .map(|(id, mut points)| {
            points.sort_by_key(|point| point.0);
            (id, points.into_iter().map(|(_, lat, lon)| (lat, lon)).collect::<Vec<_>>().into())
        })
        .collect())
}

/// What `trips.txt` says.
pub(super) struct Trips {
    /// Every trip sorted by id, so that the order of the indices is the order of the ids; `None` for one of a route
    /// that is not kept.
    pub list: Vec<(String, Option<TripRow>)>,
    /// The service ids, which a trip names by index.
    pub services: Vec<String>,
}

pub(super) fn trips(zip: &mut Zip, routes: &[Route], shape_ids: &[String]) -> Result<Trips, GtfsError> {
    let most_services = zip.limits.services;
    let t = required(zip, "trips.txt")?;
    let file = t.file;
    let (trip, route, service) = (t.col("trip_id")?, t.col("route_id")?, t.col("service_id")?);
    let (direction, shape) = (t.opt("direction_id"), t.opt("shape_id"));
    let mut list = Vec::new();
    let mut services: Vec<String> = Vec::new();
    let mut service_index: HashMap<String, u32> = HashMap::new();
    t.rows(|r| {
        let direction = opt_cell(r, direction);
        let direction = if direction.is_empty() { 0 } else { direction.parse().map_err(|_| malformed(file))? };
        let (trip_id, name) = (text(file, cell(r, trip))?, text(file, cell(r, service))?);
        let kept = routes.binary_search_by(|known| known.id.as_str().cmp(cell(r, route))).ok().map(|route| {
            let name = name.as_str();
            let service = service_index.get(name).copied().unwrap_or_else(|| {
                let index = services.len() as u32;
                services.push(name.to_string());
                service_index.insert(name.to_string(), index);
                index
            });
            // A trip that names no shape has none, whatever `shapes.txt` holds under an empty id.
            let shape = Some(opt_cell(r, shape)).filter(|id| !id.is_empty());
            let shape = shape.and_then(|id| shape_ids.binary_search_by(|known| known.as_str().cmp(id)).ok()).map(|index| index as u32);
            TripRow { route: route as u32, service, direction, shape }
        });
        if kept.is_some() {
            no_nul(file, &[&trip_id, &name])?;
            if services.len() > most_services {
                return Err(too_large(file, "services"));
            }
        }
        list.push((trip_id, kept));
        Ok(())
    })?;
    list.sort_by(|a, b| a.0.cmp(&b.0));
    match twice(&list, |trip| &trip.0) {
        Some(id) => Err(duplicate(file, id)),
        None => Ok(Trips { list, services }),
    }
}

/// Splits the kept trips' rows of `stop_times.txt` into the bucket files. A row with no stop id is
/// skipped unchecked (GTFS-Flex names a location there instead, which no pattern holds); every other row is checked.
pub(super) fn stop_times(zip: &mut Zip, scratch: &Path, stops: &[StopRow], trips: &Trips) -> Result<Buckets, GtfsError> {
    let zip_limits = zip.limits;
    let t = required(zip, "stop_times.txt")?;
    let file = t.file;
    let (trip, arrival, departure) = (t.col("trip_id")?, t.col("arrival_time")?, t.col("departure_time")?);
    let (stop, sequence) = (t.col("stop_id")?, t.col("stop_sequence")?);
    let most_calls = zip_limits.trip_calls;
    let mut buckets = Buckets::create(scratch)?;
    let mut calls = vec![0u32; trips.list.len()];
    let mut unknown = 0u64;
    t.rows(|r| {
        let stop_id = cell(r, stop);
        if stop_id.is_empty() {
            return Ok(());
        }
        let times = call_times(file, cell(r, arrival), cell(r, departure))?;
        let Ok(stop) = stops.binary_search_by(|known| known.id.as_str().cmp(stop_id)) else {
            return Err(GtfsError::DanglingStop { stop_id: shown(stop_id) });
        };
        let sequence: u32 = cell(r, sequence).parse().map_err(|_| malformed(file))?;
        let trip_id = cell(r, trip);
        let Ok(trip) = trips.list.binary_search_by(|known| known.0.as_str().cmp(trip_id)) else {
            unknown += 1;
            return Ok(());
        };
        if trips.list[trip].1.is_some() {
            if calls[trip] == most_calls {
                tracing::warn!(trip = %shown(trip_id), "a trip has more calls than are read");
                return Err(too_large(file, "trip_calls"));
            }
            calls[trip] += 1;
            buckets.push(trip_id, &Call { trip: trip as u32, sequence, stop: stop as u32, times })?;
        }
        Ok(())
    })?;
    if unknown > 0 {
        tracing::warn!(rows = unknown, "stop times of trips that trips.txt does not have");
    }
    Ok(buckets)
}
