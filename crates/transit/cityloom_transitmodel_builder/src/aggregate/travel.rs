//! How long each street takes to cross: the trips of a pattern, timed where its shape enters and leaves the street.
use std::collections::BTreeMap;

use cityloom_streetsmodel::RoadId;
use cityloom_transitmodel::{DayKind, Period, SampledDates, ServiceDay, ServicePattern, TransitNetwork, Trip};
use time::Date;

use super::ground::{self, Ground, Xy};
use crate::gtfs::patterns::departures;
use crate::matching::{MATCH_THRESHOLD_M, PatternMatch};

/// How far past an end of a pattern's line a street may reach and still be timed from that end.
const END_SLACK_M: f64 = 10.0;
/// Two places this near along a line are one.
const SAME_PLACE_M: f64 = 0.01;

/// The crossing times seen in each period: the seconds, each with how many departures take them.
#[derive(Default)]
pub(super) struct Samples([Vec<(u32, u64)>; 6]);

impl Samples {
    pub fn add(&mut self, other: Samples) {
        for (all, more) in self.0.iter_mut().zip(other.0) {
            all.extend(more);
        }
    }

    /// The median of each period's departures, the lower of the two middle ones for an even number.
    pub fn medians(mut self) -> [Option<u32>; 6] {
        std::array::from_fn(|period| {
            let seen = &mut self.0[period];
            seen.sort_unstable();
            let mut left = seen.iter().map(|&(_, count)| count).sum::<u64>().checked_sub(1)? / 2;
            seen.iter().find_map(|&(seconds, count)| {
                if left < count {
                    return Some(seconds);
                }
                left -= count;
                None
            })
        })
    }
}

/// Where a street starts and ends along a pattern's line, travelled one way.
struct Pass {
    road: RoadId,
    forward: bool,
    enter: f64,
    leave: f64,
}

/// A timed stop: how far along the line it is, and a trip's arrival and departure there.
struct Call {
    along: f64,
    arrival: f64,
    departure: f64,
}

/// The crossing times of the pattern's trips, by street, direction and season; only those with some.
pub(super) fn of_pattern(ground: &Ground, network: &TransitNetwork, pattern: &ServicePattern, matches: &[PatternMatch]) -> Vec<(RoadId, bool, u32, Samples)> {
    if !matches.iter().flat_map(|m| &m.steps).any(|step| ground.street(step.road).is_some()) {
        return Vec::new();
    }
    let stops: Vec<Option<Xy>> = pattern.stops.iter().map(|id| ground::stop(&network.stops, id).map(|s| ground.local((s.lat, s.lon)))).collect();
    let line = if pattern.shape.is_empty() {
        Line::new(stops.iter().flatten().copied().collect())
    } else {
        Line::new(pattern.shape.iter().map(|&p| ground.local(p)).collect())
    };
    let Some(line) = line else { return Vec::new() };
    let located: Vec<Xy> = stops.iter().flatten().copied().collect();
    let mut found = line.project_in_order(&located).into_iter();
    let stops: Vec<Option<f64>> = stops.iter().map(|at| at.and_then(|_| found.next()).map(|place| place.along)).collect();
    let passes = passes(ground, &line, matches);

    let mut out: BTreeMap<(RoadId, bool, u32), Samples> = BTreeMap::new();
    for day in &pattern.service_days {
        let running: Vec<[bool; 3]> = network.seasons.iter().map(|season| running(day, season.dates)).collect();
        for trip in &day.trips {
            let weights: Vec<[u64; 6]> = running.iter().map(|running| weights(trip, running)).collect();
            if weights.iter().flatten().all(|&weight| weight == 0) {
                continue;
            }
            let calls: Vec<Call> = pattern
                .times(trip)
                .into_iter()
                .zip(&stops)
                .filter_map(|(times, along)| {
                    let ((arrival, departure), along) = (times?, (*along)?);
                    Some(Call { along, arrival: f64::from(arrival), departure: f64::from(departure) })
                })
                .collect();
            // each street once each way, by the first pass the trip's times reach around
            let mut crossed: BTreeMap<(RoadId, bool), u32> = BTreeMap::new();
            for pass in &passes {
                if let (Some(enter), Some(leave)) = (entering(&calls, pass.enter), leaving(&calls, pass.leave))
                    && leave >= enter
                {
                    crossed.entry((pass.road, pass.forward)).or_insert((leave - enter).round() as u32);
                }
            }
            for ((road, forward), seconds) in crossed {
                for (season, weights) in (0..).zip(&weights) {
                    for (period, &weight) in weights.iter().enumerate().filter(|&(_, &weight)| weight > 0) {
                        out.entry((road, forward, season)).or_default().0[period].push((seconds, weight));
                    }
                }
            }
        }
    }
    out.into_iter().map(|((road, forward, season), samples)| (road, forward, season, samples)).collect()
}

/// Whether the service runs on the season's sampled weekday, Saturday and Sunday.
fn running(day: &ServiceDay, dates: SampledDates) -> [bool; 3] {
    let runs = |date: Date| {
        day.added.binary_search(&date).is_ok()
            || (day.removed.binary_search(&date).is_err()
                && day.weekly.is_some_and(|w| w.start <= date && date <= w.end && w.days[usize::from(date.weekday().number_days_from_monday())]))
    };
    [dates.weekday, dates.saturday, dates.sunday].map(|date| date.is_some_and(runs))
}

/// The departures of the trip inside each period, on the days it runs.
fn weights(trip: &Trip, running: &[bool; 3]) -> [u64; 6] {
    Period::ALL.map(|period| {
        let day = match period.day_kind() {
            DayKind::Weekday => 0,
            DayKind::Saturday => 1,
            DayKind::Sunday => 2,
        };
        let (from, to) = period.window_secs();
        match () {
            () if !running[day] => 0,
            () if trip.headways.is_empty() => u64::from((from..to).contains(&trip.start)),
            () => u64::from(departures(&trip.headways, from, to)),
        }
    })
}

/// When the trip is at `along`, on its way into a street: as late as its calls there say.
fn entering(calls: &[Call], along: f64) -> Option<f64> {
    let before = calls.iter().rposition(|c| c.along <= along + SAME_PLACE_M)?;
    let here = &calls[before];
    if here.along >= along - SAME_PLACE_M {
        return Some(here.departure);
    }
    calls.get(before + 1).map(|next| between(here, next, along))
}

/// When the trip is at `along`, on its way out of a street: as early as its calls there say.
fn leaving(calls: &[Call], along: f64) -> Option<f64> {
    let after = calls.iter().position(|c| c.along >= along - SAME_PLACE_M)?;
    let here = &calls[after];
    if here.along <= along + SAME_PLACE_M {
        return Some(here.arrival);
    }
    after.checked_sub(1).map(|before| between(&calls[before], here, along))
}

fn between(from: &Call, to: &Call, along: f64) -> f64 {
    from.departure + (to.arrival - from.departure) * (along - from.along) / (to.along - from.along)
}

/// The passes over the unit's streets, in the order the pattern makes them: those whose two ends its line reaches.
fn passes(ground: &Ground, line: &Line, matches: &[PatternMatch]) -> Vec<Pass> {
    let mut ends = Vec::new();
    let mut steps = Vec::new();
    for step in matches.iter().flat_map(|m| &m.steps) {
        // streets the unit does not own are placed too: they hold the order of the others
        let Some((first, last)) = ground.ends(step.road) else { continue };
        ends.extend(if step.forward { [first, last] } else { [last, first] });
        steps.push(step);
    }
    let places = line.project_in_order(&ends);
    steps
        .into_iter()
        .zip(places.as_chunks::<2>().0)
        .filter(|(step, at)| ground.street(step.road).is_some() && at.iter().all(|place| place.reached))
        .map(|(step, at)| Pass { road: step.road, forward: step.forward, enter: at[0].along, leave: at[1].along })
        .collect()
}

/// Where a place falls on a line.
struct Place {
    along: f64,
    /// Whether the line passes by the place, and does not merely end short of it.
    reached: bool,
}

/// A line in the unit's metres, with how far along it each point is.
struct Line {
    points: Vec<Xy>,
    along: Vec<f64>,
}

impl Line {
    /// `None` for fewer than two points.
    fn new(points: Vec<Xy>) -> Option<Line> {
        let mut sum = 0.0;
        let along = std::iter::once(0.0)
            .chain(points.windows(2).map(|w| {
                sum += (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
                sum
            }))
            .collect();
        (points.len() >= 2).then_some(Line { points, along })
    }

    /// How far along segment `i` the point nearest to `p` is, not before `least`; its distance from `p`, to the
    /// millimetre so that equal places are equal; and how far past an end of the whole line `p` lies.
    fn nearest(&self, i: usize, p: Xy, least: f64) -> (f64, f64, f64) {
        let (a, b) = (self.points[i], self.points[i + 1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = self.along[i + 1] - self.along[i];
        let t = if length > 0.0 { ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (length * length) } else { 0.0 };
        let past = match () {
            () if i == 0 && t < 0.0 => -t * length,
            () if i + 2 == self.points.len() && t > 1.0 => (t - 1.0) * length,
            () => 0.0,
        };
        let along = (self.along[i] + t.clamp(0.0, 1.0) * length).max(least);
        let on = if length > 0.0 { (along - self.along[i]) / length } else { 0.0 };
        let distance = (p.0 - a.0 - on * dx).hypot(p.1 - a.1 - on * dy);
        (along, (distance * 1_000.0).round() / 1_000.0, past)
    }

    /// Puts each place on the line, none before the one it follows, choosing for each the segment that makes their
    /// total distance least, the earliest of equals. Within a segment a place that falls behind the one before it is
    /// put level with it and the earlier one is not moved back, so this is not always the nearest placing in all.
    fn project_in_order(&self, places: &[Xy]) -> Vec<Place> {
        /// One place on one segment: the least total distance to it, and where it is.
        #[derive(Clone, Copy)]
        struct Choice {
            total: f64,
            along: f64,
        }
        let segments = self.points.len() - 1;
        // for each place and segment, only the segment of the place before is kept: there may be many of both
        let mut before: Vec<Vec<u32>> = Vec::with_capacity(places.len());
        let mut row: Vec<Choice> = Vec::new();
        for &p in places {
            // the cheapest of the previous place's segments before this one
            let mut earlier: Option<(f64, usize)> = None;
            let mut back = Vec::with_capacity(segments);
            let next = (0..segments)
                .map(|i| {
                    let choice = |j: usize, so_far: f64, least: f64| {
                        let (along, distance, _) = self.nearest(i, p, least);
                        (j, Choice { total: so_far + distance, along })
                    };
                    let (j, best) = match row.get(i) {
                        None => choice(0, 0.0, 0.0),
                        Some(&previous) => {
                            let here = choice(i, previous.total, previous.along);
                            let best = match earlier {
                                Some((total, j)) => {
                                    let jumped = choice(j, total, 0.0);
                                    if jumped.1.total <= here.1.total { jumped } else { here }
                                }
                                None => here,
                            };
                            if earlier.is_none_or(|(total, _)| previous.total < total) {
                                earlier = Some((previous.total, i));
                            }
                            best
                        }
                    };
                    back.push(j as u32);
                    best
                })
                .collect();
            row = next;
            before.push(back);
        }

        let mut at = (0..row.len()).min_by(|&a, &b| row[a].total.total_cmp(&row[b].total)).unwrap_or(0);
        let mut chosen: Vec<usize> = before
            .iter()
            .rev()
            .map(|back| {
                let segment = at;
                at = back[segment] as usize;
                segment
            })
            .collect();
        chosen.reverse();

        // walked forward again, each place lies where the choice of its segment put it
        let (mut segment, mut along) = (0, 0.0);
        places
            .iter()
            .zip(chosen)
            .map(|(&p, next)| {
                let least = if next == segment { along } else { 0.0 };
                let (at, distance, past) = self.nearest(next, p, least);
                (segment, along) = (next, at);
                Place { along, reached: distance <= MATCH_THRESHOLD_M && past <= END_SLACK_M }
            })
            .collect()
    }
}
