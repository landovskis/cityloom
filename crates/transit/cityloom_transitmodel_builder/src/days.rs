//! When a feed's services run, and a usual Wednesday, Saturday and Sunday of all it has. No I/O.
use std::collections::BTreeMap;

use cityloom_transitmodel::{SampledDates, ServiceDay, Weekly};
use time::{Date, Duration, Weekday};

/// The dates of one kind of day that are compared.
pub(crate) const SAMPLE: usize = 8;
/// The most weeks looked through from a feed's first date of service: ten years.
const SCAN_WEEKS: usize = 520;

/// When each service of a feed runs: its `calendar.txt` rows and `calendar_dates.txt` exceptions.
#[derive(Debug, Default)]
pub struct Calendar {
    weekly: BTreeMap<String, Weekly>,
    exceptions: BTreeMap<String, BTreeMap<Date, u8>>,
}

impl Calendar {
    /// The days of the week, Monday first, a service runs on from `start` to `end`, both included.
    pub fn add_weekly(&mut self, service_id: &str, days: [bool; 7], start: Date, end: Date) {
        self.weekly.insert(service_id.to_string(), Weekly { days, start, end });
    }

    /// `kind` 1 adds the date to the service and 2 removes it.
    pub fn add_exception(&mut self, service_id: &str, date: Date, kind: u8) {
        self.exceptions.entry(service_id.to_string()).or_default().insert(date, kind);
    }

    /// Whether the service runs on the date.
    pub fn runs_on(&self, service_id: &str, date: Date) -> bool {
        match self.exceptions.get(service_id).and_then(|dates| dates.get(&date)) {
            Some(1) => true,
            Some(2) => false,
            _ => self.weekly.get(service_id).is_some_and(|w| w.start <= date && date <= w.end && w.days[usize::from(date.weekday().number_days_from_monday())]),
        }
    }

    /// The service's day, with no trips yet.
    pub fn service_day(&self, service_id: &str) -> ServiceDay {
        let dates = |wanted: u8| self.exceptions.get(service_id).into_iter().flatten().filter(|&(_, &kind)| kind == wanted).map(|(&date, _)| date).collect();
        let weekly = self.weekly.get(service_id).copied();
        ServiceDay { service_id: service_id.to_string(), weekly, added: dates(1), removed: dates(2), trips: Vec::new() }
    }

    /// The earliest date any of the services could run on: a weekly start or an added date.
    pub(crate) fn first_date(&self, departures_by_service: &BTreeMap<String, u32>) -> Option<Date> {
        departures_by_service
            .iter()
            .filter(|&(_, &departures)| departures > 0)
            .flat_map(|(service, _)| {
                let start = self.weekly.get(service).filter(|w| w.days.contains(&true) && w.start <= w.end).map(|w| w.start);
                let added = self.exceptions.get(service).and_then(|dates| dates.iter().find(|&(_, &kind)| kind == 1)).map(|(&date, _)| date);
                [start, added]
            })
            .flatten()
            .min()
    }

    /// The latest date any of the services could run on: a weekly end or an added date.
    pub(crate) fn last_date(&self, departures_by_service: &BTreeMap<String, u32>) -> Option<Date> {
        departures_by_service
            .iter()
            .filter(|&(_, &departures)| departures > 0)
            .flat_map(|(service, _)| {
                let end = self.weekly.get(service).filter(|w| w.days.contains(&true) && w.start <= w.end).map(|w| w.end);
                let added = self.exceptions.get(service).and_then(|dates| dates.iter().rfind(|&(_, &kind)| kind == 1)).map(|(&date, _)| date);
                [end, added]
            })
            .flatten()
            .max()
    }

    /// The departures of every service that runs on the date.
    pub(crate) fn departures_on(&self, departures_by_service: &BTreeMap<String, u32>, date: Date) -> u64 {
        departures_by_service.iter().filter(|(service, _)| self.runs_on(service, date)).map(|(_, &departures)| u64::from(departures)).sum()
    }
}

/// The dates falling on `weekday`, from the first on or after `from`, a week apart.
pub(crate) fn weekly_from(from: Date, weekday: Weekday) -> impl Iterator<Item = Date> {
    let ahead = (7 + weekday.number_days_from_monday() - from.weekday().number_days_from_monday()) % 7;
    std::iter::successors(from.checked_add(Duration::days(i64::from(ahead))), |date| date.checked_add(Duration::weeks(1)))
}

/// Of dates in order with their departures, the earliest one with the upper-median count.
pub(crate) fn usual(dates: &[(Date, u64)]) -> Option<Date> {
    let mut counts: Vec<u64> = dates.iter().map(|&(_, count)| count).collect();
    counts.sort_unstable();
    let median = *counts.get(counts.len() / 2)?;
    dates.iter().find(|&&(_, count)| count == median).map(|&(date, _)| date)
}

/// For each kind of day, the date with the upper-median number of departures among those of the next eight from
/// `from` that have any, the earliest of equals. A kind with none there takes the first eight that have any from the
/// feed's first date of service.
pub fn sample_dates(calendar: &Calendar, departures_by_service: &BTreeMap<String, u32>, from: Date) -> SampledDates {
    let first = calendar.first_date(departures_by_service);
    let pick = |weekday: Weekday| {
        let served = |date: Date| Some((date, calendar.departures_on(departures_by_service, date))).filter(|&(_, count)| count > 0);
        let coming: Vec<(Date, u64)> = weekly_from(from, weekday).take(SAMPLE).filter_map(served).collect();
        usual(&coming).or_else(|| {
            let own: Vec<(Date, u64)> = weekly_from(first?, weekday).take(SCAN_WEEKS).filter_map(served).take(SAMPLE).collect();
            usual(&own)
        })
    };
    SampledDates { weekday: pick(Weekday::Wednesday), saturday: pick(Weekday::Saturday), sunday: pick(Weekday::Sunday) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    const WEEKDAYS: [bool; 7] = [true, true, true, true, true, false, false];
    /// A Monday.
    const FROM: Date = date!(2026 - 01 - 05);

    fn departures(of: &[(&str, u32)]) -> BTreeMap<String, u32> {
        of.iter().map(|&(service, count)| (service.to_string(), count)).collect()
    }

    fn weekdays(start: Date, end: Date) -> Calendar {
        let mut calendar = Calendar::default();
        calendar.add_weekly("WK", WEEKDAYS, start, end);
        calendar
    }

    fn all_year() -> Calendar {
        weekdays(date!(2026 - 01 - 01), date!(2026 - 12 - 31))
    }

    #[test]
    fn the_usual_wednesday_is_picked() {
        let dates = sample_dates(&all_year(), &departures(&[("WK", 10)]), FROM);
        assert_eq!(dates.weekday, Some(date!(2026 - 01 - 07)));
    }

    #[test]
    fn a_holiday_wednesday_is_passed_over() {
        let mut calendar = all_year();
        calendar.add_exception("WK", date!(2026 - 01 - 07), 2);
        calendar.add_exception("HOL", date!(2026 - 01 - 07), 1);
        let dates = sample_dates(&calendar, &departures(&[("WK", 10), ("HOL", 3)]), FROM);
        assert_eq!(dates.weekday, Some(date!(2026 - 01 - 14)));
    }

    #[test]
    fn a_service_id_per_date_still_passes_over_the_holiday() {
        let wednesdays = [
            date!(2026 - 01 - 07),
            date!(2026 - 01 - 14),
            date!(2026 - 01 - 21),
            date!(2026 - 01 - 28),
            date!(2026 - 02 - 04),
            date!(2026 - 02 - 11),
            date!(2026 - 02 - 18),
            date!(2026 - 02 - 25),
        ];
        let mut calendar = Calendar::default();
        let mut by_service = BTreeMap::new();
        for (i, day) in wednesdays.into_iter().enumerate() {
            let service = format!("D{i}");
            calendar.add_exception(&service, day, 1);
            by_service.insert(service, if i == 0 { 3 } else { 10 });
        }
        assert_eq!(sample_dates(&calendar, &by_service, FROM).weekday, Some(date!(2026 - 01 - 14)));
    }

    #[test]
    fn an_even_number_of_dates_takes_the_upper_median() {
        let mut calendar = weekdays(FROM, date!(2026 - 01 - 14));
        calendar.add_exception("MORE", date!(2026 - 01 - 14), 1);
        let dates = sample_dates(&calendar, &departures(&[("WK", 10), ("MORE", 5)]), FROM);
        assert_eq!(dates.weekday, Some(date!(2026 - 01 - 14)));
    }

    #[test]
    fn of_two_dates_the_holiday_is_passed_over() {
        let mut calendar = weekdays(FROM, date!(2026 - 01 - 14));
        calendar.add_exception("WK", date!(2026 - 01 - 07), 2);
        calendar.add_exception("HOL", date!(2026 - 01 - 07), 1);
        let dates = sample_dates(&calendar, &departures(&[("WK", 10), ("HOL", 3)]), FROM);
        assert_eq!(dates.weekday, Some(date!(2026 - 01 - 14)));
    }

    #[test]
    fn dates_past_the_feeds_end_do_not_count() {
        let dates = sample_dates(&weekdays(date!(2026 - 01 - 01), date!(2026 - 01 - 21)), &departures(&[("WK", 10)]), FROM);
        assert!(dates.weekday.is_some_and(|d| d <= date!(2026 - 01 - 21)), "{:?}", dates.weekday);
    }

    #[test]
    fn a_feed_that_has_ended_uses_its_own_dates() {
        let dates = sample_dates(&weekdays(date!(2025 - 03 - 03), date!(2025 - 04 - 27)), &departures(&[("WK", 10)]), FROM);
        assert_eq!(dates.weekday, Some(date!(2025 - 03 - 05)));
    }

    #[test]
    fn an_ended_feed_of_exceptions_alone_uses_its_own_dates() {
        let mut calendar = Calendar::default();
        calendar.add_exception("D", date!(2025 - 03 - 05), 1);
        calendar.add_exception("D", date!(2025 - 03 - 12), 1);
        let dates = sample_dates(&calendar, &departures(&[("D", 10)]), FROM);
        assert_eq!(dates.weekday, Some(date!(2025 - 03 - 05)));
    }

    #[test]
    fn a_kind_with_no_service_has_no_date() {
        let mut calendar = all_year();
        calendar.add_weekly("SA", [false, false, false, false, false, true, false], date!(2026 - 01 - 01), date!(2026 - 12 - 31));
        let dates = sample_dates(&calendar, &departures(&[("WK", 10), ("SA", 4)]), FROM);
        assert_eq!(dates.saturday, Some(date!(2026 - 01 - 10)));
        assert_eq!(dates.sunday, None);
    }
}
