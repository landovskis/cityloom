//! What a GTFS feed reads into: agencies, routes, patterns and the periods their service is counted in. No I/O.
use time::Date;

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
}

/// The trips of a route that run one direction over the same ordered stops. `shape` is `(lat, lon)` points in order;
/// empty when the feed has no shape for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    /// `"<route>:<direction>:<n>"`, `n` by sorted stop list; the same for the same feed.
    pub id: String,
    pub route_id: String,
    pub direction: u8,
    pub stops: Vec<String>,
    pub shape: Vec<(f64, f64)>,
}

/// The date each kind of day is counted on; `None` for a kind the feed has no service on.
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
}
