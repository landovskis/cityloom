//! Turns a GTFS feed (a zip on disk) into its transit network: the bus routes, their patterns and stops, travel times
//! and the departures of each period. The zip is read as a stream and `stop_times.txt` is split into bucket files by
//! trip, so memory grows with the trips, stops, patterns and shapes, not with the size of the zip or of
//! `stop_times.txt`. It blocks, so it is run on a blocking thread.
use std::path::Path;

use cityloom_transitmodel::{Feed, TransitNetwork};
use time::Date;

use crate::days::sample_dates;

mod patterns;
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
    #[error("our own disk failed")]
    Scratch,
}

/// The transit network of `feed`, read from its file at `zip`, with service counted on dates chosen from `from`, the day
/// the feed was fetched. `scratch` is a directory of this call's alone; the same zip and date always give the same
/// network.
pub fn transform(zip: &Path, scratch: &Path, from: Date, feed: &Feed) -> Result<TransitNetwork, GtfsError> {
    let mut zip = read::open_zip(zip)?;
    let mut routes = read::bus_routes(&mut zip)?;
    let agencies = read::agencies_of(&mut zip, &mut routes)?;
    let calendar = read::calendar(&mut zip)?;
    let frequencies = read::frequencies(&mut zip)?;
    let stops = read::stops(&mut zip)?;
    let shape_ids = read::shape_ids(&mut zip)?;
    let trips = read::trips(&mut zip, &routes, &shape_ids)?;
    let buckets = read::stop_times(&mut zip, scratch, &stops, &trips)?;
    let folded = patterns::fold(buckets, &trips.list, &frequencies)?;
    let shapes = read::shapes(&mut zip, &shape_ids, &folded.used_shapes())?;
    let stops = read::used_stops(&stops, &folded.used_stops())?;
    let dates = sample_dates(&calendar, &folded.departures_by_service(&trips.services), from);
    let patterns = folded.into_patterns(&routes, &trips.services, &stops, &shapes, &calendar, dates);
    Ok(TransitNetwork { feeds: vec![feed.clone()], agencies, routes, stops: stops.into_values().collect(), patterns, dates })
}
