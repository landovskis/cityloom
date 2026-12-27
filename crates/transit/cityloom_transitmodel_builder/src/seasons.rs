//! Which scheduled seasons a feed holds, and the dates each one's service is counted on. No I/O.
use std::collections::{BTreeMap, HashMap};

use cityloom_transitmodel::{SampledDates, Season};
use time::{Date, Duration, Weekday};

use crate::days::{Calendar, SAMPLE, sample_dates, usual, weekly_from};

/// How long before the day of the load the weeks are looked through from.
const LOOK_BACK: Duration = Duration::days(365);
/// The most weeks looked through: three years.
const SCAN_WEEKS: usize = 156;
/// The fewest weeks of much the same timetable that make a season.
const SEASON_WEEKS: usize = 4;

/// The trips of a week, as the set of their (pattern, trip start) pairs: bit `n` is the pair numbered `n`.
struct Signature(Vec<u64>);

impl Signature {
    fn is_empty(&self) -> bool {
        self.0.iter().all(|&word| word == 0)
    }

    /// Whether the Jaccard index of the two sets is 0.8 or more; that of two empty sets is 1.
    fn similar(&self, other: &Signature) -> bool {
        let (mut both, mut either) = (0u64, 0u64);
        for (a, b) in self.0.iter().zip(&other.0) {
            both += u64::from((a & b).count_ones());
            either += u64::from((a | b).count_ones());
        }
        5 * both >= 4 * either
    }
}

/// Weeks in a row of much the same timetable, or a group of such runs.
struct Run {
    /// The Monday of the first week.
    first: Date,
    weeks: usize,
    /// The signature of the first week, by number.
    signature: usize,
}

fn monday(date: Date) -> Date {
    date.saturating_sub(Duration::days(i64::from(date.weekday().number_days_from_monday())))
}

/// The signature of each week from `start` until `last`, by the Monday of the week, and the signatures by number. Weeks
/// in which the same services run share one, which is made once.
fn weeks(calendar: &Calendar, pairs_by_service: &BTreeMap<String, Vec<u32>>, start: Date, last: Date) -> (Vec<(Date, usize)>, Vec<Signature>) {
    let words = pairs_by_service.values().flatten().max().map_or(0, |&pair| pair as usize / 64 + 1);
    let mut by_services: HashMap<Vec<u64>, usize> = HashMap::new();
    let mut signatures = Vec::new();
    let weeks = std::iter::successors(Some(start), |monday| monday.checked_add(Duration::weeks(1)))
        .take(SCAN_WEEKS)
        .take_while(|&monday| monday <= last)
        .map(|monday| {
            let wednesday = monday.saturating_add(Duration::days(2));
            let mut running = vec![0u64; pairs_by_service.len().div_ceil(64)];
            for (index, service) in pairs_by_service.keys().enumerate() {
                if calendar.runs_on(service, wednesday) {
                    running[index / 64] |= 1 << (index % 64);
                }
            }
            let number = *by_services.entry(running).or_insert_with_key(|running| {
                let mut pairs = vec![0u64; words];
                for (index, of_service) in pairs_by_service.values().enumerate() {
                    if running[index / 64] & (1 << (index % 64)) != 0 {
                        of_service.iter().for_each(|&pair| pairs[pair as usize / 64] |= 1 << (pair % 64));
                    }
                }
                signatures.push(Signature(pairs));
                signatures.len() - 1
            });
            (monday, number)
        })
        .collect();
    (weeks, signatures)
}

/// The weeks in runs: a week joins the run before it when it is similar to the run's first.
fn runs(weeks: &[(Date, usize)], signatures: &[Signature]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for &(monday, signature) in weeks {
        match runs.last_mut() {
            Some(run) if signatures[run.signature].similar(&signatures[signature]) => run.weeks += 1,
            _ => runs.push(Run { first: monday, weeks: 1, signature }),
        }
    }
    runs
}

/// The runs that make seasons, in order. A run joins the latest group before it whose first week is similar to its own,
/// taking in the groups between them, if each of those is shorter than a season; a run with no trips joins none. The
/// groups that last as long as a season and have trips are the seasons.
fn season_groups(runs: Vec<Run>, signatures: &[Signature]) -> Vec<Run> {
    let mut groups: Vec<Run> = Vec::new();
    for run in runs {
        let signature = &signatures[run.signature];
        let mut joined = None;
        if !signature.is_empty() {
            for (index, group) in groups.iter().enumerate().rev() {
                if signatures[group.signature].similar(signature) {
                    joined = Some(index);
                    break;
                }
                if group.weeks >= SEASON_WEEKS {
                    break;
                }
            }
        }
        match joined {
            Some(index) => {
                let between: usize = groups.drain(index + 1..).map(|group| group.weeks).sum();
                groups[index].weeks += between + run.weeks;
            }
            None => groups.push(run),
        }
    }
    // The first season has none before it to take in the short runs that lead to it, so it starts with them.
    let served = groups.iter().find(|group| !signatures[group.signature].is_empty()).map(|group| group.first);
    groups.retain(|group| group.weeks >= SEASON_WEEKS && !signatures[group.signature].is_empty());
    if let (Some(season), Some(served)) = (groups.first_mut(), served) {
        season.first = served;
    }
    groups
}

/// For each kind of day, the date with the upper-median number of departures among up to eight of the season that have
/// any: those from `from` first, then the latest before it.
fn season_dates(calendar: &Calendar, departures_by_service: &BTreeMap<String, u32>, start: Date, end: Date, from: Date) -> SampledDates {
    let pick = |weekday: Weekday| {
        let all: Vec<Date> = weekly_from(start, weekday).take_while(|&date| date <= end).collect();
        let (before, coming) = all.split_at(all.partition_point(|&date| date < from));
        let served = |&date: &Date| Some((date, calendar.departures_on(departures_by_service, date))).filter(|&(_, count)| count > 0);
        let mut sample: Vec<(Date, u64)> = coming.iter().filter_map(served).take(SAMPLE).collect();
        let wanted = SAMPLE - sample.len();
        sample.extend(before.iter().rev().filter_map(served).take(wanted));
        sample.sort_unstable();
        usual(&sample)
    };
    SampledDates { weekday: pick(Weekday::Wednesday), saturday: pick(Weekday::Saturday), sunday: pick(Weekday::Sunday) }
}

/// The feed's seasons that have not ended before the week of `from`, the day it is loaded, sorted by start: found in
/// the trips of each week's Wednesday, `pairs_by_service` numbering the (pattern, trip start) pairs of each service's
/// trips. A season lasts until the next one starts, and the last one to the end of the weeks looked through. A feed with
/// none has one season of all it has, sampled by [`sample_dates`].
pub fn seasons(calendar: &Calendar, departures_by_service: &BTreeMap<String, u32>, pairs_by_service: &BTreeMap<String, Vec<u32>>, from: Date) -> Vec<Season> {
    let first = calendar.first_date(departures_by_service);
    let last = calendar.last_date(departures_by_service);
    let mut found = Vec::new();
    if let (Some(first), Some(last)) = (first, last) {
        let start = monday(first.max(from.saturating_sub(LOOK_BACK)));
        let (weeks, signatures) = weeks(calendar, pairs_by_service, start, last);
        let groups = season_groups(runs(&weeks, &signatures), &signatures);
        // The day each ends: the one before the next starts, and the Sunday of the last week for the last.
        let next_starts = groups.iter().skip(1).map(|group| group.first.saturating_sub(Duration::days(1)));
        let ends = next_starts.chain(weeks.last().map(|&(monday, _)| monday.saturating_add(Duration::days(6))));
        found = groups
            .iter()
            .zip(ends)
            .filter(|&(_, end)| end >= monday(from))
            .map(|(group, end)| Season { start: group.first, end, dates: season_dates(calendar, departures_by_service, group.first, end, from) })
            .collect();
    }
    if found.is_empty() {
        let dates = sample_dates(calendar, departures_by_service, from);
        found.push(Season { start: first.unwrap_or(from), end: last.unwrap_or(from), dates });
    }
    found
}
