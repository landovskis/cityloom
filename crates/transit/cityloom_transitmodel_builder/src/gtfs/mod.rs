//! Turns a GTFS feed (a zip on disk) into its transit network: the bus routes, their service patterns, service days
//! and trips, the stops, the scheduled seasons and the departures of each period in each. The zip is read as a stream and `stop_times.txt` is split
//! into bucket files by trip, of which one at a time is held. Memory grows with the trips, stops, shapes, service dates,
//! frequencies and patterns, with each pattern's distinct timings times its stops (all the rows of `stop_times.txt`
//! when no two trips keep the same time) and with one bucket; [`Limits`] bounds what a feed can ask for. It blocks, so
//! it is run on a blocking thread.
use std::path::Path;

use cityloom_transitmodel::{Feed, TransitNetwork};
use time::Date;

use crate::seasons::seasons;

pub(crate) mod patterns;
mod read;

/// Why a feed was refused, or `Scratch`: our own disk failed, which says nothing of the feed.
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
    #[error("{file} has the id {id} twice")]
    Duplicate { file: String, id: String },
    #[error("the stop {stop_id} has no coordinates")]
    MissingCoordinates { stop_id: String },
    #[error("{file} holds more than is read from a feed")]
    TooLarge { file: String },
    #[error("our own disk failed")]
    Scratch,
}

/// The most bytes of an id or a name that is kept.
pub const TEXT_CAP: usize = 512;

/// The most read from a feed, well above a large city's: the zip may unpack to any size. A feed past one is refused as
/// `TooLarge`.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// The unpacked bytes of one file.
    pub file_bytes: u64,
    /// The unpacked bytes of all that is read of the zip; `shapes.txt`, read twice, counts twice.
    pub total_bytes: u64,
    /// What is kept of the files, apart from `stop_times.txt`: each row's bytes and 64 more; each shape id, counted
    /// like a row; the bytes of each point of a shape a trip follows; and each copy of the only agency's id given to a
    /// route. It is a count, not the memory used, which may be some times more.
    pub kept_bytes: u64,
    /// The rows of `shapes.txt`.
    pub shape_rows: usize,
    /// The rows of `stop_times.txt`.
    pub stop_time_rows: usize,
    /// The rows with a stop of one kept trip in `stop_times.txt`.
    pub trip_calls: u32,
    /// The points of the shapes of all the patterns, a shape counted once for each pattern that follows it.
    pub pattern_shape_points: usize,
    /// The stops of all the patterns, a stop counted once for each time a pattern calls there.
    pub pattern_stops: usize,
    /// The services of the kept trips; choosing the seasons and their dates looks at each on up to 1,740 dates.
    pub services: usize,
    /// The patterns times the seasons: each keeps its departures of each period.
    pub pattern_seasons: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            file_bytes: 4 << 30,
            total_bytes: 8 << 30,
            kept_bytes: 512 << 20,
            shape_rows: 20_000_000,
            stop_time_rows: 50_000_000,
            trip_calls: 5_000,
            services: 100_000,
            pattern_shape_points: 10_000_000,
            pattern_stops: 1_000_000,
            pattern_seasons: 1_000_000,
        }
    }
}

/// [`transform_within`] the default limits.
pub fn transform(zip: &Path, scratch: &Path, from: Date, feed: &Feed) -> Result<TransitNetwork, GtfsError> {
    transform_within(zip, scratch, from, feed, &Limits::default())
}

/// The transit network of `feed`, read from its file at `zip`, with service counted on dates of each of its seasons,
/// chosen from `from`, the day the feed is loaded. The files written under the directory `scratch` are removed before it returns; the same zip and
/// date always give the same network.
pub fn transform_within(zip: &Path, scratch: &Path, from: Date, feed: &Feed, limits: &Limits) -> Result<TransitNetwork, GtfsError> {
    // Every event of this transform names its feed.
    let _span = tracing::info_span!("gtfs", feed = %feed.id).entered();
    let mut zip = read::open_zip(zip, *limits)?;
    let mut routes = read::bus_routes(&mut zip)?;
    let agencies = read::agencies_of(&mut zip, &mut routes)?;
    let calendar = read::calendar(&mut zip)?;
    let frequencies = read::frequencies(&mut zip)?;
    let stops = read::stops(&mut zip)?;
    let shape_ids = read::shape_ids(&mut zip)?;
    let trips = read::trips(&mut zip, &routes, &shape_ids)?;
    // Removed with all it holds when it goes out of scope, whatever the result.
    let own = tempfile::tempdir_in(scratch).map_err(patterns::scratch_failed)?;
    let buckets = read::stop_times(&mut zip, own.path(), &stops, &trips)?;
    let folded = patterns::fold(buckets, &trips, &frequencies)?;
    let shapes = read::shapes(&mut zip, &shape_ids, &folded.used_shapes())?;
    folded.check_size(&shapes, limits)?;
    let stops = read::used_stops(&stops, &folded.used_stops())?;
    let seasons = seasons(&calendar, &folded.departures_by_service(&trips.services), &folded.pairs_by_service(&trips.services), from);
    folded.check_seasons(seasons.len(), limits)?;
    folded.put_under(&mut routes, &trips.services, &stops, &shapes, &calendar, &seasons)?;
    Ok(TransitNetwork { feeds: vec![feed.clone()], agencies, routes, stops: stops.into_values().collect(), seasons })
}
