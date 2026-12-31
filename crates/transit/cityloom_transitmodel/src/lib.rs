//! Transit data as CityLoom keeps it: the chosen feeds, their versions and how long they stay; and the transit network
//! read from a feed, the bus routes OpenStreetMap maps, and the unit facts (`facts`): what the transit network says of
//! each street and junction of a unit. No I/O.
use std::path::PathBuf;

use time::{Date, OffsetDateTime};

pub mod bus;
pub mod facts;
pub mod map;
pub mod routes;
pub mod schedule;
pub use bus::{BusRoute, BusRoutes, BusUse, TransitTile};
pub use facts::{
    FACTS_VERSION, JunctionFacts, OsmPassage, OsmRoute, Passage, RouteFacts, SeasonDates, Source, StopFacts, StreetFacts, TravelTime, TurnKind, UnitFacts,
};
pub use schedule::{Agency, DayKind, Headway, Period, Route, SampledDates, Season, ServiceDay, ServicePattern, Stop, Timing, TransitNetwork, Trip, Weekly};

/// A road whose own line is shorter than this says nothing of the way it runs: it is a remnant of cutting back from its
/// junctions, and its line may run across the way of travel. The worker's matcher and the editor's join both go by it.
pub const MIN_HEADING_M: f64 = 5.0;
/// Two junctions no farther apart than this are one crossing, split in two.
pub const SAME_CROSSING_M: f64 = 15.0;
/// How far from a CityLoom stop's span a feed's stop may lie and still be that stop. The worker's matcher and the street
/// page both go by it.
pub const STREET_STOP_M: f64 = 20.0;
/// A stop or a shape point farther than this from every road is left unmatched by the worker's matcher. The pages go by
/// it to say which stops of a stored street are on a road of it.
pub const MATCH_THRESHOLD_M: f64 = 30.0;

/// A chosen feed: its Transitland feed id, the agency's download address and what crediting it takes. A feed whose
/// licence is not known cannot be chosen: without these it is not read.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Feed {
    pub id: String,
    pub url: String,
    pub agency: String,
    pub licence: String,
    /// Where the licence or the agency's terms are read.
    pub licence_url: String,
    /// The wording the agency fixes, without the date of the last update, which goes with the figures.
    #[serde(default)]
    pub credit: Option<String>,
}

/// The committed list of feeds (`transit_feeds.json`).
pub fn feeds() -> Vec<Feed> {
    serde_json::from_str(include_str!("../transit_feeds.json")).expect("transit_feeds.json is a list of feeds")
}

/// Versions fetched before this (24 calendar months before `now`) may be dropped.
pub fn retention_cutoff(now: OffsetDateTime) -> OffsetDateTime {
    let (year, month, day) = (now.year() - 2, now.month(), now.day());
    let day = day.min(time::util::days_in_month(month, year));
    now.replace_date(Date::from_calendar_date(year, month, day).expect("a valid day"))
}

/// What Transitland says of a feed's latest version.
#[derive(Debug, Clone, PartialEq)]
pub struct LatestVersion {
    pub sha1: String,
    pub fetched_at: Option<OffsetDateTime>,
}

/// A version to keep.
#[derive(Debug, Clone, PartialEq)]
pub struct NewVersion {
    pub feed_id: String,
    pub transitland_sha1: String,
    /// Our own hash of the file, lower-case hex SHA-256.
    pub sha256: String,
    pub fetched_at: OffsetDateTime,
    pub source_url: String,
    /// The file that holds the bytes; it lives until the store has answered.
    pub body: PathBuf,
    pub byte_size: i64,
}

/// A kept version, without its bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionMeta {
    pub feed_id: String,
    pub transitland_sha1: String,
    pub sha256: String,
    pub fetched_at: OffsetDateTime,
    pub source_url: String,
    pub byte_size: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn retention_is_24_calendar_months() {
        assert_eq!(retention_cutoff(datetime!(2026-12-25 12:30 UTC)), datetime!(2024-12-25 12:30 UTC));
        assert_eq!(retention_cutoff(datetime!(2028-02-29 00:00 UTC)), datetime!(2026-02-28 00:00 UTC), "no 29 February two years before");
    }
}
