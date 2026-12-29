//! The bucket files the stop times are split into, and the folding of each trip into its pattern.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cityloom_transitmodel::{DayKind, Headway, Period, Route, Season, ServiceDay, ServicePattern, Stop, Timing, Trip};

use super::read::{Shape, Trips, too_large};
use super::{GtfsError, Limits};
use crate::days::Calendar;

/// The files the stop times are split into, so that about one part in this many is in memory at a time.
const BUCKETS: usize = 64;
/// The bytes of a call in a bucket file: five numbers.
const RECORD: usize = 20;
/// The time written for a call that has none; a time read is at most 1000 hours.
const NO_TIME: u32 = u32::MAX;

/// A kept trip of `trips.txt`: its route and service by index, its direction and its shape by index, if the feed has
/// that shape.
pub(super) struct TripRow {
    pub route: u32,
    pub service: u32,
    pub direction: u8,
    pub shape: Option<u32>,
}

/// The departures of the window before `time`.
fn before(window: &Headway, time: u32) -> u32 {
    time.min(window.end).saturating_sub(window.start).div_ceil(window.every)
}

/// The departures of the windows from `from` until before `to`.
pub(crate) fn departures(windows: &[Headway], from: u32, to: u32) -> u32 {
    windows.iter().fold(0, |sum, window| sum.saturating_add(before(window, to).saturating_sub(before(window, from))))
}

/// A row of `stop_times.txt`, its trip and stop by index.
pub(super) struct Call {
    pub trip: u32,
    pub sequence: u32,
    pub stop: u32,
    /// Arrival and departure.
    pub times: Option<(u32, u32)>,
}

impl Call {
    fn to_bytes(&self) -> [u8; RECORD] {
        let (arrival, departure) = self.times.unwrap_or((NO_TIME, NO_TIME));
        let mut bytes = [0; RECORD];
        for (part, number) in bytes.as_chunks_mut::<4>().0.iter_mut().zip([self.trip, self.sequence, self.stop, arrival, departure]) {
            *part = number.to_le_bytes();
        }
        bytes
    }

    fn from_bytes(bytes: &[u8]) -> Call {
        let number = |i: usize| u32::from_le_bytes([bytes[4 * i], bytes[4 * i + 1], bytes[4 * i + 2], bytes[4 * i + 3]]);
        let times = Some((number(3), number(4))).filter(|&(arrival, _)| arrival != NO_TIME);
        Call { trip: number(0), sequence: number(1), stop: number(2), times }
    }
}

pub(super) fn scratch_failed(error: io::Error) -> GtfsError {
    tracing::error!(%error, "the scratch directory failed");
    GtfsError::Scratch
}

/// The bucket files being written; a trip's calls all go to one, in the order pushed.
pub(super) struct Buckets {
    files: Vec<(PathBuf, BufWriter<File>)>,
    /// Keyed anew for each transform, so that a feed cannot choose ids that all fall in one bucket.
    hasher: RandomState,
}

impl Buckets {
    pub fn create(scratch: &Path) -> Result<Buckets, GtfsError> {
        (0..BUCKETS)
            .map(|i| {
                let path = scratch.join(format!("stop-times-{i:02}"));
                let file = File::create(&path).map_err(scratch_failed)?;
                Ok((path, BufWriter::new(file)))
            })
            .collect::<Result<_, _>>()
            .map(|files| Buckets { files, hasher: RandomState::new() })
    }

    pub fn push(&mut self, trip_id: &str, call: &Call) -> Result<(), GtfsError> {
        let bucket = (self.hasher.hash_one(trip_id) % BUCKETS as u64) as usize;
        self.files[bucket].1.write_all(&call.to_bytes()).map_err(scratch_failed)
    }
}

/// A pattern's trips folded so far.
#[derive(Default)]
struct Folded {
    /// Each distinct timing and its number, in the order the buckets bring them.
    timings: HashMap<Timing, u32>,
    /// The trips, in the order the buckets bring them, each with its service and that number of its timing.
    trips: Vec<(u32, Trip)>,
    /// The lowest trip that has a shape, and the shape.
    shape: Option<(u32, u32)>,
    /// For each service with a trip here, its departures inside each period and in all.
    services: BTreeMap<u32, ([u32; 6], u32)>,
}

impl Folded {
    /// The number of `timing`, kept only if no earlier trip had it.
    fn intern(&mut self, timing: &[Option<(i32, i32)>]) -> u32 {
        if let Some(&number) = self.timings.get(timing) {
            return number;
        }
        let number = self.timings.len() as u32;
        self.timings.insert(timing.to_vec(), number);
        number
    }

    /// The timings and the trips: the trips sorted by id, and the timings numbered in the order of their first use.
    fn numbered(timings: HashMap<Timing, u32>, mut trips: Vec<(u32, Trip)>) -> (Vec<Timing>, Vec<(u32, Trip)>) {
        trips.sort_unstable_by(|a, b| a.1.id.cmp(&b.1.id));
        let mut renumbered = vec![None; timings.len()];
        let mut used = 0;
        for (_, trip) in &mut trips {
            trip.timing = *renumbered[trip.timing as usize].get_or_insert_with(|| {
                used += 1;
                used - 1
            });
        }
        let mut ordered = vec![Timing::new(); timings.len()];
        for (timing, number) in timings {
            let number = renumbered[number as usize].expect("a timing is kept only for a trip");
            ordered[number as usize] = timing;
        }
        (ordered, trips)
    }
}

/// The service days of a pattern's trips, given in id order, each with its service by index. `days` holds each
/// service's day with no trips, made on its first use, so that the patterns share its dates.
fn service_days<'a>(trips: Vec<(u32, Trip)>, services: &'a [String], calendar: &Calendar, days: &mut HashMap<&'a str, ServiceDay>) -> Vec<ServiceDay> {
    let mut by_id: BTreeMap<&str, Vec<Trip>> = BTreeMap::new();
    for (service, trip) in trips {
        by_id.entry(&services[service as usize]).or_default().push(trip);
    }
    by_id.into_iter().map(|(id, trips)| ServiceDay { trips, ..days.entry(id).or_insert_with(|| calendar.service_day(id)).clone() }).collect()
}

/// A route, direction and stops, all by index. Indices are in id order, so the patterns are too.
type Key = (u32, u8, Vec<u32>);

pub(super) struct Patterns(BTreeMap<Key, Folded>);

/// Folds one bucket after the other into the patterns, removing each file once read.
pub(super) fn fold(buckets: Buckets, trips: &Trips, frequencies: &HashMap<String, Vec<Headway>>) -> Result<Patterns, GtfsError> {
    let mut patterns = Patterns(BTreeMap::new());
    let mut paths = Vec::with_capacity(BUCKETS);
    for (path, mut writer) in buckets.files {
        writer.flush().map_err(scratch_failed)?;
        paths.push(path);
    }
    for path in paths {
        let bytes = std::fs::read(&path).map_err(scratch_failed)?;
        std::fs::remove_file(&path).map_err(scratch_failed)?;
        let mut calls: Vec<Call> = bytes.as_chunks::<RECORD>().0.iter().map(|record| Call::from_bytes(record)).collect();
        drop(bytes);
        // Stable, so calls of one sequence stay in the feed's order.
        calls.sort_by_key(|call| (call.trip, call.sequence));
        for calls in calls.chunk_by(|a, b| a.trip == b.trip) {
            let index = calls[0].trip;
            let (id, row) = &trips.list[index as usize];
            if let Some(row) = row {
                let headways = frequencies.get(id).map_or(&[][..], Vec::as_slice);
                patterns.add(index, id, row, calls, headways);
            }
        }
    }
    Ok(patterns)
}

impl Patterns {
    /// Adds a trip, its calls in order. A trip that gives no time at all is left out.
    fn add(&mut self, index: u32, id: &str, row: &TripRow, calls: &[Call], headways: &[Headway]) {
        let Some(start) = calls.iter().find_map(|call| call.times.map(|times| times.1)) else { return };
        let folded = self.0.entry((row.route, row.direction, calls.iter().map(|call| call.stop).collect())).or_default();
        // A time read is at most 1000 hours, so it and the difference of two fit.
        let from_start = |time: u32| time as i32 - start as i32;
        let timing: Timing = calls.iter().map(|call| call.times.map(|(arrival, departure)| (from_start(arrival), from_start(departure)))).collect();
        let timing = folded.intern(&timing);
        folded.trips.push((row.service, Trip { id: id.to_string(), start, timing, headways: headways.to_vec() }));
        if let Some(shape) = row.shape
            && folded.shape.is_none_or(|(lowest, _)| index < lowest)
        {
            folded.shape = Some((index, shape));
        }
        let (periods, all) = folded.services.entry(row.service).or_default();
        for (count, period) in periods.iter_mut().zip(Period::ALL) {
            let (from, to) = period.window_secs();
            let inside = if headways.is_empty() { u32::from((from..to).contains(&start)) } else { departures(headways, from, to) };
            *count = count.saturating_add(inside);
        }
        let in_all = if headways.is_empty() { 1 } else { departures(headways, 0, u32::MAX) };
        *all = all.saturating_add(in_all);
    }

    pub fn used_stops(&self) -> BTreeSet<u32> {
        self.0.keys().flat_map(|(_, _, stops)| stops.iter().copied()).collect()
    }

    pub fn used_shapes(&self) -> BTreeSet<u32> {
        self.0.values().filter_map(|folded| folded.shape.map(|(_, shape)| shape)).collect()
    }

    /// Refuses patterns that are too much to keep between them: each pattern's stops and shape are kept for it alone, so
    /// a long shape or list of stops that many patterns repeat multiplies.
    pub fn check_size(&self, shapes: &HashMap<u32, Shape>, limits: &Limits) -> Result<(), GtfsError> {
        let (mut points, mut stops) = (0usize, 0usize);
        for ((_, _, called), folded) in &self.0 {
            stops = stops.saturating_add(called.len());
            let shape = folded.shape.and_then(|(_, shape)| shapes.get(&shape));
            points = points.saturating_add(shape.map_or(0, |shape| shape.len()));
        }
        if points > limits.pattern_shape_points {
            return Err(too_large("shapes.txt", "pattern_shape_points"));
        }
        if stops > limits.pattern_stops {
            return Err(too_large("stop_times.txt", "pattern_stops"));
        }
        Ok(())
    }

    /// The departures of each service, over all the patterns.
    pub fn departures_by_service(&self, services: &[String]) -> BTreeMap<String, u32> {
        let mut out: BTreeMap<String, u32> = BTreeMap::new();
        for (&service, &(_, departures)) in self.0.values().flat_map(|folded| &folded.services) {
            let sum = out.entry(services[service as usize].clone()).or_default();
            *sum = sum.saturating_add(departures);
        }
        out
    }

    /// The (pattern, trip start) pairs, numbered, of each service's trips; a trip with no departure has none.
    pub fn pairs_by_service(&self, services: &[String]) -> BTreeMap<String, Vec<u32>> {
        let leaves = |trip: &Trip| trip.headways.is_empty() || departures(&trip.headways, 0, u32::MAX) > 0;
        let mut trips: Vec<(u32, u32, u32)> = self
            .0
            .values()
            .zip(0..)
            .flat_map(|(folded, pattern)| folded.trips.iter().filter(|(_, trip)| leaves(trip)).map(move |(service, trip)| (pattern, trip.start, *service)))
            .collect();
        trips.sort_unstable();
        let mut out: BTreeMap<String, Vec<u32>> = BTreeMap::new();
        for (of_pair, pair) in trips.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)).zip(0..) {
            for &(_, _, service) in of_pair {
                out.entry(services[service as usize].clone()).or_default().push(pair);
            }
        }
        out
    }

    /// Refuses patterns and seasons whose departures, kept for each of both, are too many.
    pub fn check_seasons(&self, seasons: usize, limits: &Limits) -> Result<(), GtfsError> {
        if self.0.len().saturating_mul(seasons) > limits.pattern_seasons {
            return Err(too_large("calendar.txt", "pattern_seasons"));
        }
        Ok(())
    }

    /// Puts each pattern under its route, numbered by its stops within a route and direction, and sorts each route's
    /// patterns by id. A period of a season with more departures than an `i32` holds, which only `frequencies.txt` can ask for, is
    /// refused.
    pub fn put_under(
        self,
        routes: &mut [Route],
        services: &[String],
        stops: &BTreeMap<u32, Stop>,
        shapes: &HashMap<u32, Shape>,
        calendar: &Calendar,
        seasons: &[Season],
    ) -> Result<(), GtfsError> {
        let mut next: HashMap<(u32, u8), usize> = HashMap::new();
        let mut days: HashMap<&str, ServiceDay> = HashMap::new();
        // Each id once, shared by the patterns that call there.
        let ids: HashMap<u32, Arc<str>> = stops.iter().map(|(&index, stop)| (index, stop.id.as_str().into())).collect();
        // For each season, whether each service runs on the date of each kind of day.
        let running: Vec<[Vec<bool>; 3]> = seasons
            .iter()
            .map(|season| {
                [season.dates.weekday, season.dates.saturday, season.dates.sunday]
                    .map(|date| services.iter().map(|service| date.is_some_and(|date| calendar.runs_on(service, date))).collect())
            })
            .collect();
        for ((route, direction, stop_indices), folded) in self.0 {
            let n = next.entry((route, direction)).or_default();
            let id = format!("{}:{direction}:{n}", routes[route as usize].id);
            *n += 1;
            let departures: Vec<[u32; 6]> = running
                .iter()
                .map(|days| {
                    std::array::from_fn(|index| {
                        let day = match Period::ALL[index].day_kind() {
                            DayKind::Weekday => &days[0],
                            DayKind::Saturday => &days[1],
                            DayKind::Sunday => &days[2],
                        };
                        let of_day = folded.services.iter().filter(|&(&service, _)| day[service as usize]);
                        of_day.fold(0u32, |sum, (_, (periods, _))| sum.saturating_add(periods[index]))
                    })
                })
                .collect();
            if departures.iter().flatten().any(|&count| i32::try_from(count).is_err()) {
                tracing::warn!(file = "frequencies.txt", "a period has more departures than can be kept");
                return Err(GtfsError::Malformed { file: "frequencies.txt".to_string() });
            }
            let shape = folded.shape.and_then(|(_, shape)| shapes.get(&shape).cloned()).unwrap_or_default();
            let stops = stop_indices.iter().map(|index| Arc::clone(&ids[index])).collect();
            let (timings, trips) = Folded::numbered(folded.timings, folded.trips);
            let service_days = service_days(trips, services, calendar, &mut days);
            routes[route as usize].patterns.push(ServicePattern { id, direction, stops, shape, departures, timings, service_days });
        }
        for route in routes {
            route.patterns.sort_by(|a, b| a.id.cmp(&b.id));
        }
        Ok(())
    }
}
