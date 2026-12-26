//! The bucket files the stop times are split into, and the folding of each trip into its pattern.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use cityloom_transitmodel::{DayKind, Pattern, Period, Route, SampledDates, ScheduledPattern, Stop};

use super::GtfsError;
use crate::days::Calendar;

/// The files the stop times are split into, so that about one part in this many is in memory at a time.
const BUCKETS: usize = 64;
/// The bytes of a call in a bucket file: five numbers.
const RECORD: usize = 20;
/// The time written for a call that has none; a time read is at most 1000 hours.
const NO_TIME: u32 = u32::MAX;

/// A kept trip: its route and service by index, its direction and its shape by index, if the feed has that shape.
pub(super) struct Trip {
    pub route: u32,
    pub service: u32,
    pub direction: u8,
    pub shape: Option<u32>,
}

/// A window of `frequencies.txt`: a departure every `headway` seconds from `start` until before `end`.
pub(super) struct Window {
    pub start: u32,
    pub end: u32,
    pub headway: u32,
}

impl Window {
    /// The departures of the window before `time`.
    fn before(&self, time: u32) -> u32 {
        time.min(self.end).saturating_sub(self.start).div_ceil(self.headway)
    }

    /// The departures of the windows from `from` until before `to`.
    fn departures(windows: &[Window], from: u32, to: u32) -> u32 {
        windows.iter().fold(0, |sum, window| sum.saturating_add(window.before(to).saturating_sub(window.before(from))))
    }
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
        for (part, number) in bytes.chunks_exact_mut(4).zip([self.trip, self.sequence, self.stop, arrival, departure]) {
            part.copy_from_slice(&number.to_le_bytes());
        }
        bytes
    }

    fn from_bytes(bytes: &[u8]) -> Call {
        let number = |i: usize| u32::from_le_bytes([bytes[4 * i], bytes[4 * i + 1], bytes[4 * i + 2], bytes[4 * i + 3]]);
        let times = Some((number(3), number(4))).filter(|&(arrival, _)| arrival != NO_TIME);
        Call { trip: number(0), sequence: number(1), stop: number(2), times }
    }
}

fn scratch_failed(_: io::Error) -> GtfsError {
    GtfsError::Scratch
}

/// The bucket files being written; a trip's calls all go to one, in the order pushed.
pub(super) struct Buckets(Vec<(PathBuf, BufWriter<File>)>);

impl Buckets {
    pub fn create(scratch: &Path) -> Result<Buckets, GtfsError> {
        (0..BUCKETS)
            .map(|i| {
                let path = scratch.join(format!("stop-times-{i:02}"));
                let file = File::create(&path).map_err(scratch_failed)?;
                Ok((path, BufWriter::new(file)))
            })
            .collect::<Result<_, _>>()
            .map(Buckets)
    }

    pub fn push(&mut self, trip_id: &str, call: &Call) -> Result<(), GtfsError> {
        let mut hasher = DefaultHasher::new();
        trip_id.hash(&mut hasher);
        let bucket = (hasher.finish() % BUCKETS as u64) as usize;
        self.0[bucket].1.write_all(&call.to_bytes()).map_err(scratch_failed)
    }
}

/// A pattern's trips folded so far.
#[derive(Default)]
struct Folded {
    /// The first departure, trip and times of the earliest trip, the lowest id of equals.
    earliest: Option<(u32, u32, Vec<Option<(u32, u32)>>)>,
    /// The lowest trip that has a shape, and the shape.
    shape: Option<(u32, u32)>,
    /// For each service, its departures inside each period and in all.
    services: BTreeMap<u32, ([u32; 6], u32)>,
}

/// A route, direction and stops, all by index. Indices are in id order, so the patterns are too.
type Key = (u32, u8, Vec<u32>);

pub(super) struct Patterns(BTreeMap<Key, Folded>);

/// Folds one bucket after the other into the patterns, removing each file once read.
pub(super) fn fold(buckets: Buckets, trips: &[(String, Option<Trip>)], frequencies: &HashMap<String, Vec<Window>>) -> Result<Patterns, GtfsError> {
    let mut patterns = Patterns(BTreeMap::new());
    let mut paths = Vec::with_capacity(BUCKETS);
    for (path, mut writer) in buckets.0 {
        writer.flush().map_err(scratch_failed)?;
        paths.push(path);
    }
    for path in paths {
        let bytes = std::fs::read(&path).map_err(scratch_failed)?;
        std::fs::remove_file(&path).map_err(scratch_failed)?;
        let mut calls: Vec<Call> = bytes.chunks_exact(RECORD).map(Call::from_bytes).collect();
        drop(bytes);
        // Stable, so calls of one sequence stay in the feed's order.
        calls.sort_by_key(|call| (call.trip, call.sequence));
        for calls in calls.chunk_by(|a, b| a.trip == b.trip) {
            let index = calls[0].trip;
            let (id, trip) = &trips[index as usize];
            if let Some(trip) = trip {
                patterns.add(index, trip, calls, frequencies.get(id).map(Vec::as_slice));
            }
        }
    }
    Ok(patterns)
}

impl Patterns {
    /// Adds a trip, its calls in order. A trip that gives no time at all is left out.
    fn add(&mut self, index: u32, trip: &Trip, calls: &[Call], windows: Option<&[Window]>) {
        let Some(first) = calls.iter().find_map(|call| call.times.map(|times| times.1)) else { return };
        let folded = self.0.entry((trip.route, trip.direction, calls.iter().map(|call| call.stop).collect())).or_default();
        if folded.earliest.as_ref().is_none_or(|earliest| (first, index) < (earliest.0, earliest.1)) {
            folded.earliest = Some((first, index, calls.iter().map(|call| call.times).collect()));
        }
        if let Some(shape) = trip.shape
            && folded.shape.is_none_or(|(lowest, _)| index < lowest)
        {
            folded.shape = Some((index, shape));
        }
        let (periods, all) = folded.services.entry(trip.service).or_default();
        for (count, period) in periods.iter_mut().zip(Period::ALL) {
            let (from, to) = period.window_secs();
            let inside = match windows {
                Some(windows) => Window::departures(windows, from, to),
                None => u32::from((from..to).contains(&first)),
            };
            *count = count.saturating_add(inside);
        }
        let departures = windows.map_or(1, |windows| Window::departures(windows, 0, u32::MAX));
        *all = all.saturating_add(departures);
    }

    pub fn used_stops(&self) -> BTreeSet<u32> {
        self.0.keys().flat_map(|(_, _, stops)| stops.iter().copied()).collect()
    }

    pub fn used_shapes(&self) -> BTreeSet<u32> {
        self.0.values().filter_map(|folded| folded.shape.map(|(_, shape)| shape)).collect()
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

    /// The patterns, numbered by their stops within a route and direction, and sorted by id.
    pub fn into_patterns(
        self,
        routes: &[Route],
        services: &[String],
        stops: &BTreeMap<u32, Stop>,
        shapes: &HashMap<u32, Vec<(f64, f64)>>,
        calendar: &Calendar,
        dates: SampledDates,
    ) -> Vec<ScheduledPattern> {
        let mut next: HashMap<(u32, u8), usize> = HashMap::new();
        let mut out: Vec<ScheduledPattern> = self
            .0
            .into_iter()
            .map(|((route, direction, stop_indices), folded)| {
                let n = next.entry((route, direction)).or_default();
                let route_id = routes[route as usize].id.clone();
                let id = format!("{route_id}:{direction}:{n}");
                *n += 1;
                let departures = std::array::from_fn(|index| {
                    let date = match Period::ALL[index].day_kind() {
                        DayKind::Weekday => dates.weekday,
                        DayKind::Saturday => dates.saturday,
                        DayKind::Sunday => dates.sunday,
                    };
                    let Some(date) = date else { return 0 };
                    folded
                        .services
                        .iter()
                        .filter(|&(&service, _)| calendar.runs_on(&services[service as usize], date))
                        .fold(0u32, |sum, (_, (periods, _))| sum.saturating_add(periods[index]))
                });
                let shape = folded.shape.and_then(|(_, shape)| shapes.get(&shape).cloned()).unwrap_or_default();
                let stops = stop_indices.iter().map(|index| stops[index].id.clone()).collect();
                let times = folded.earliest.map(|(_, _, times)| times).unwrap_or_default();
                ScheduledPattern { pattern: Pattern { id, route_id, direction, stops, shape }, times, departures }
            })
            .collect();
        out.sort_by(|a, b| a.pattern.id.cmp(&b.pattern.id));
        out
    }
}
