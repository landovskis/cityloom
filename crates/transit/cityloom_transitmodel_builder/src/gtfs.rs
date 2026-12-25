//! Reads a GTFS feed (a zip) into agencies, routes, patterns, buses per hour and travel times. No I/O: it is given bytes.
use cityloom_transitmodel::{Agency, Pattern, Period, Route};
use time::Date;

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
    #[error("the feed has no pattern {0}")]
    UnknownPattern(String),
}

/// A feed read once; the same feed and week always give the same answers.
#[derive(Debug)]
pub struct GtfsFeed;

impl GtfsFeed {
    pub fn from_zip(_bytes: &[u8]) -> Result<GtfsFeed, GtfsError> {
        todo!()
    }

    /// Sorted by id.
    pub fn agencies(&self) -> &[Agency] {
        todo!()
    }

    /// Sorted by id.
    pub fn routes(&self) -> &[Route] {
        todo!()
    }

    /// The route's patterns, in a fixed order.
    pub fn patterns(&self, _route_id: &str) -> Vec<Pattern> {
        todo!()
    }

    /// Buses per hour in the period, on the week's Wednesday (weekday periods), Saturday or Sunday.
    /// `week_start` must be a Monday.
    pub fn trips_per_hour(&self, _pattern_id: &str, _week_start: Date, _period: Period) -> Result<f64, GtfsError> {
        todo!()
    }

    /// Seconds between two stops of the pattern's earliest trip; `None` if absent or out of order.
    pub fn scheduled_time(&self, _pattern_id: &str, _from_stop: &str, _to_stop: &str) -> Result<Option<u32>, GtfsError> {
        todo!()
    }
}
