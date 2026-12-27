//! What a GTFS feed reads into: agencies, routes with their service patterns, service days and trips, and the periods their service is counted in. No I/O.
use std::sync::Arc;

use time::Date;

use crate::Feed;

/// A transit agency.
#[derive(Debug, Clone, PartialEq)]
pub struct Agency {
    pub id: String,
    pub name: String,
}

/// A route of an agency; `route_type` is GTFS's (3 is a bus).
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub id: String,
    pub agency_id: String,
    pub short_name: String,
    pub long_name: String,
    pub route_type: u16,
    /// Sorted by id; empty for a route with no trips.
    pub patterns: Vec<ServicePattern>,
}

/// The trips of a route that run one direction over the same ordered stops. `shape` is `(lat, lon)` points in order;
/// empty when the feed has no shape for it.
#[derive(Debug, Clone, PartialEq)]
pub struct ServicePattern {
    /// `"<route>:<direction>:<n>"`, `n` by sorted stop list; the same for the same feed.
    pub id: String,
    pub direction: u8,
    /// Stop ids, each held once and shared by the patterns that call there.
    pub stops: Vec<Arc<str>>,
    /// One list, shared by the patterns that follow the same shape.
    pub shape: Arc<[(f64, f64)]>,
    /// For each of the network's seasons, in their order, the departures from the first stop inside each period on the
    /// season's sampled date, in `Period::ALL` order.
    pub departures: Vec<[u32; 6]>,
    /// Each timing of the trips, once, in the order of their first use by the trips in id order, whatever their
    /// service.
    pub timings: Vec<Timing>,
    /// The services that have a trip in this pattern, sorted by service id.
    pub service_days: Vec<ServiceDay>,
}

impl ServicePattern {
    /// For each stop, the arrival and departure of `trip`, one of this pattern's, in seconds after midnight; `None`
    /// where the feed gives none.
    pub fn times(&self, trip: &Trip) -> Vec<Option<(u32, u32)>> {
        let after_midnight = |offset| trip.start.saturating_add_signed(offset);
        self.timings[trip.timing as usize].iter().map(|call| call.map(|(arrival, departure)| (after_midnight(arrival), after_midnight(departure)))).collect()
    }
}

/// One service of a pattern: the dates it runs on and its trips.
#[derive(Debug, Clone, PartialEq)]
pub struct ServiceDay {
    pub service_id: String,
    /// The service's `calendar.txt` row; `None` for one that has none.
    pub weekly: Option<Weekly>,
    /// The dates `calendar_dates.txt` adds to the service, sorted. One list, shared by the service's day in every
    /// pattern.
    pub added: Arc<[Date]>,
    /// The dates `calendar_dates.txt` removes from it, sorted and shared like `added`.
    pub removed: Arc<[Date]>,
    /// Sorted by id.
    pub trips: Vec<Trip>,
}

/// A row of `calendar.txt`: the days of the week a service runs on, Monday first, from `start` to `end`, both
/// included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weekly {
    pub days: [bool; 7],
    pub start: Date,
    pub end: Date,
}

/// For each stop of a pattern, the arrival and departure in seconds from a trip's start; `None` where the feed gives
/// none. An arrival before the start is negative.
pub type Timing = Vec<Option<(i32, i32)>>;

/// One trip of a pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct Trip {
    pub id: String,
    /// The departure from the first stop that has a time, in seconds after midnight. With `headways`, this is the
    /// template's, from which the timing is measured, and not an actual departure.
    pub start: u32,
    /// The index of the trip's timing in its pattern's `timings`.
    pub timing: u32,
    /// The windows of `frequencies.txt` in which the trip is repeated, sorted; empty for most trips.
    pub headways: Vec<Headway>,
}

/// A departure every `every` seconds from `start` until before `end`, both in seconds after midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Headway {
    pub start: u32,
    pub end: u32,
    pub every: u32,
}

/// A stop a pattern calls at.
#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
    pub id: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

/// What a feed reads into, each list sorted by id.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitNetwork {
    /// The feeds that contributed to the network.
    pub feeds: Vec<Feed>,
    pub agencies: Vec<Agency>,
    pub routes: Vec<Route>,
    pub stops: Vec<Stop>,
    /// The feed's scheduled seasons, sorted by start; at least one.
    pub seasons: Vec<Season>,
}

/// A stretch of weeks with much the same timetable, and the dates its service is counted on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Season {
    pub start: Date,
    pub end: Date,
    pub dates: SampledDates,
}

/// The date each kind of day is counted on; `None` for a kind with no service there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SampledDates {
    pub weekday: Option<Date>,
    pub saturday: Option<Date>,
    pub sunday: Option<Date>,
}

/// A kind of day service is counted on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayKind {
    Weekday,
    Saturday,
    Sunday,
}

/// The periods buses per hour are given for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    WeekdayMorningPeak,
    WeekdayMidday,
    WeekdayEveningPeak,
    WeekdayEvening,
    Saturday,
    Sunday,
}

impl Period {
    pub const ALL: [Period; 6] =
        [Period::WeekdayMorningPeak, Period::WeekdayMidday, Period::WeekdayEveningPeak, Period::WeekdayEvening, Period::Saturday, Period::Sunday];

    /// The period's name, as it is kept.
    pub fn name(self) -> &'static str {
        match self {
            Period::WeekdayMorningPeak => "weekday_morning_peak",
            Period::WeekdayMidday => "weekday_midday",
            Period::WeekdayEveningPeak => "weekday_evening_peak",
            Period::WeekdayEvening => "weekday_evening",
            Period::Saturday => "saturday",
            Period::Sunday => "sunday",
        }
    }

    /// The buses per hour that `departures` inside the period make.
    pub fn buses_per_hour(self, departures: u32) -> f64 {
        let (from, to) = self.window_secs();
        f64::from(departures) / (f64::from(to - from) / 3600.0)
    }

    /// The kind of day the period is on.
    pub fn day_kind(self) -> DayKind {
        match self {
            Period::Saturday => DayKind::Saturday,
            Period::Sunday => DayKind::Sunday,
            _ => DayKind::Weekday,
        }
    }

    /// The period's window as seconds after midnight, start included and end excluded.
    pub fn window_secs(self) -> (u32, u32) {
        let hours = |from: u32, to: u32| (from * 3600, to * 3600);
        match self {
            Period::WeekdayMorningPeak => hours(6, 9),
            Period::WeekdayMidday => hours(9, 15),
            Period::WeekdayEveningPeak => hours(15, 18),
            Period::WeekdayEvening => hours(18, 23),
            Period::Saturday | Period::Sunday => hours(7, 22),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_windows_and_day_kinds() {
        let hours = |a: u32, b: u32| (a * 3600, b * 3600);
        let expected = [
            (Period::WeekdayMorningPeak, DayKind::Weekday, hours(6, 9)),
            (Period::WeekdayMidday, DayKind::Weekday, hours(9, 15)),
            (Period::WeekdayEveningPeak, DayKind::Weekday, hours(15, 18)),
            (Period::WeekdayEvening, DayKind::Weekday, hours(18, 23)),
            (Period::Saturday, DayKind::Saturday, hours(7, 22)),
            (Period::Sunday, DayKind::Sunday, hours(7, 22)),
        ];
        assert_eq!(Period::ALL.len(), expected.len());
        for (period, kind, window) in expected {
            assert_eq!(period.day_kind(), kind, "{period:?}");
            assert_eq!(period.window_secs(), window, "{period:?}");
        }
    }

    #[test]
    fn periods_have_names_and_hourly_rates() {
        let expected = [
            ("weekday_morning_peak", 10.0),
            ("weekday_midday", 5.0),
            ("weekday_evening_peak", 10.0),
            ("weekday_evening", 6.0),
            ("saturday", 2.0),
            ("sunday", 2.0),
        ];
        for (period, (name, rate)) in Period::ALL.into_iter().zip(expected) {
            assert_eq!(period.name(), name);
            assert_eq!(period.buses_per_hour(30), rate, "{name}");
        }
    }
}
