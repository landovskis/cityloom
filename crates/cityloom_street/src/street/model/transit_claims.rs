//! What a street's design gives the buses that run along it (CLM-145), as claims: data only, like `claims`, with the
//! figures of the facts handed in.

use cityloom_streetsmodel::street::window_mask;

use crate::shared::catalogue::kind_index;
use crate::shared::claims::{Claim, ClaimKey, ClaimKind, judged, listed, source_line};
use crate::shared::place_facts::{Period, PlaceRoute, PlaceStop, StreetPlaceFacts};
use crate::street::model::stop::stop_stands;
use crate::street::model::{Arg, SLOT_MIN, Said, Segment, Stop, StopKind, Street, ZoneEnd};

/// The quarter hours of each day of the week, Monday first, as bits.
type Week = [u128; 7];

/// A direction of travel along the street: forward, `DIRECTIONS`' `away`, then backward.
const DIRECTIONS_ALONG: [usize; 2] = [0, 1];

/// Every quarter hour of a day: a window that ends where it starts is the whole day.
fn all_day() -> u128 {
    window_mask(0, 0)
}

/// The days OSM opening hours name (`Mo-Fr,Su`), Monday first; every day for none. `None` where a part of them is not
/// understood, such as public holidays.
fn days_of(days: Option<&str>) -> Option<[bool; 7]> {
    const NAMES: [&str; 7] = ["mo", "tu", "we", "th", "fr", "sa", "su"];
    let day = |name: &str| NAMES.iter().position(|n| name.eq_ignore_ascii_case(n));
    let Some(days) = days else { return Some([true; 7]) };
    let mut out = [false; 7];
    for token in days.split([',', ' ']).filter(|t| !t.is_empty()) {
        let (from, to) = token.split_once('-').unwrap_or((token, token));
        let (from, to) = (day(from)?, day(to)?);
        (0..=(to + 7 - from) % 7).for_each(|i| out[(from + i) % 7] = true);
    }
    out.contains(&true).then_some(out)
}

/// Whether the days of every window of a piece that is ever a bus lane are understood.
fn days_understood(piece: &Segment) -> bool {
    let bus = kind_index("bus");
    let ever_bus = !piece.tram && (Some(piece.kind) == bus || piece.variants.iter().any(|v| Some(v.kind) == bus));
    !ever_bus || piece.variants.iter().all(|v| days_of(v.days.as_deref()).is_some())
}

/// When `piece` is a bus lane, forward then backward: as its own kind outside its windows, and in the windows of that
/// kind. A lane with no direction runs both ways. A tram's lane is none.
fn bus_times(piece: &Segment) -> [Week; 2] {
    let mut times = [[0; 7]; 2];
    let bus = kind_index("bus");
    if piece.tram {
        return times;
    }
    let mut add = |direction: Option<usize>, day: usize, mask: u128| {
        for d in DIRECTIONS_ALONG.into_iter().filter(|&d| direction.is_none_or(|own| own == d)) {
            times[d][day] |= mask;
        }
    };
    for day in 0..7 {
        let mut covered = 0;
        for v in piece.variants.iter().filter(|v| days_of(v.days.as_deref()).is_some_and(|days| days[day])) {
            let mask = window_mask(v.from_min, v.to_min);
            covered |= mask;
            if Some(v.kind) == bus {
                add(v.direction, day, mask);
            }
        }
        if Some(piece.kind) == bus {
            add(piece.direction, day, all_day() & !covered);
        }
    }
    times
}

/// The stretches of the street, each with its pieces and its share of the length. `None` where the length is not known.
fn stretches(street: &Street) -> Option<Vec<(&[Segment], f64)>> {
    let sections = street.sections();
    if street.zones.is_empty() {
        return Some(sections.into_iter().map(|s| (s, 1.0)).collect());
    }
    let length = street.length_mm.filter(|&l| l > 0)?;
    let ends = street.zones.iter().skip(1).map(|z| z.from_mm).chain([length]);
    let shares = street.zones.iter().zip(ends).map(|(z, end)| f64::from((end - z.from_mm).max(0)) / f64::from(length));
    Some(sections.into_iter().zip(shares).collect())
}

/// The share of the street's length that has a bus lane, at any time, running `direction`.
fn lane_share(stretches: &[(&[Segment], f64)], direction: usize) -> f64 {
    let has_lane = |pieces: &[Segment]| pieces.iter().any(|p| bus_times(p)[direction] != [0; 7]);
    stretches.iter().filter(|(pieces, _)| has_lane(pieces)).map(|(_, share)| share).sum()
}

/// When there is a bus lane running `direction` on some stretch.
fn lane_hours(stretches: &[(&[Segment], f64)], direction: usize) -> Week {
    let mut hours = [0; 7];
    for piece in stretches.iter().flat_map(|(pieces, _)| pieces.iter()) {
        let times = bus_times(piece)[direction];
        (0..7).for_each(|day| hours[day] |= times[day]);
    }
    hours
}

/// The different hours of the bus lanes running one of the directions `counted` that are not all day, and whether
/// another of them is all day.
fn part_time_hours(stretches: &[(&[Segment], f64)], counted: [bool; 2]) -> (Vec<Week>, bool) {
    let mut schedules = Vec::new();
    let mut some_all_day = false;
    for piece in stretches.iter().flat_map(|(pieces, _)| pieces.iter()) {
        let times = bus_times(piece);
        for d in DIRECTIONS_ALONG.into_iter().filter(|&d| counted[d]) {
            if times[d] == [all_day(); 7] {
                some_all_day = true;
            } else if times[d] != [0; 7] && !schedules.contains(&times[d]) {
                schedules.push(times[d]);
            }
        }
    }
    (schedules, some_all_day)
}

/// Whether a lane operating at `hours` does so at some time of the period.
fn operates_in(hours: &Week, period: Period) -> bool {
    // the period's kind of day, as the days of the week of that kind
    let days = match period {
        Period::Saturday => 5..6,
        Period::Sunday => 6..7,
        _ => 0..5,
    };
    let (from, to) = period.window_secs();
    let window = window_mask((from / 60) as i32, (to / 60) as i32);
    hours[days].iter().any(|day| day & window != 0)
}

/// Whether the route runs in `direction` and leaves in one of `periods`, or has no timetable to say when it does.
fn serves(route: &PlaceRoute, direction: usize, periods: &[Period]) -> bool {
    let runs = [route.forward, route.backward][direction];
    let leaves = |figures: [u32; 6]| Period::ALL.iter().zip(figures).any(|(p, hundredths)| hundredths > 0 && periods.contains(p));
    runs && !periods.is_empty() && route.hourly.is_none_or(|(forward, backward)| leaves([forward, backward][direction]))
}

/// The routes of `named` in the directions gaining lane, and which of those are counted: those a route runs in one of
/// that direction's `periods`.
fn counted_routes<'a>(named: &[&'a PlaceRoute], gained: [bool; 2], periods: &[Vec<Period>; 2]) -> ([bool; 2], Vec<(&'a PlaceRoute, bool, bool)>) {
    let counted: [bool; 2] = std::array::from_fn(|d| gained[d] && named.iter().any(|r| serves(r, d, &periods[d])));
    let routes = named
        .iter()
        .map(|&r| (r, counted[0] && serves(r, 0, &periods[0]), counted[1] && serves(r, 1, &periods[1])))
        .filter(|&(_, forward, backward)| forward || backward)
        .collect();
    (counted, routes)
}

/// The claim of the bus lane `after` adds to or lengthens in `before`, in the directions whose length of bus lane grew
/// and that a route runs while the lane does.
pub fn bus_lane(before: &Street, after: &Street, facts: &StreetPlaceFacts) -> Option<Claim> {
    let (before, after) = (stretches(before)?, stretches(after)?);
    if !before.iter().chain(&after).flat_map(|(pieces, _)| pieces.iter()).all(days_understood) {
        return None;
    }
    let operating = |hours: Week| -> Vec<Period> { Period::ALL.into_iter().filter(|&p| operates_in(&hours, p)).collect() };
    let gained: [bool; 2] = std::array::from_fn(|d| lane_share(&after, d) > lane_share(&before, d) + SAME_SHARE);
    let named: Vec<&PlaceRoute> = facts.routes.iter().filter(|r| !r.reference.trim().is_empty()).collect();
    // the periods the lane of each direction operates in
    let mut periods: [Vec<Period>; 2] = std::array::from_fn(|d| operating(lane_hours(&after, d)));
    let (mut counted, mut routes) = counted_routes(&named, gained, &periods);
    // with one part-time schedule, nothing is named or quoted for a time it does not cover
    if let [week] = part_time_hours(&after, counted).0.as_slice() {
        // narrowed, never added to: a direction no period of whose own lane is covered stays out
        let week = operating(*week);
        periods.iter_mut().for_each(|own| own.retain(|p| week.contains(p)));
        (counted, routes) = counted_routes(&named, gained, &periods);
    }
    if routes.is_empty() {
        return None;
    }
    let (schedules, some_all_day) = part_time_hours(&after, counted);
    // no figure where the parts of the lane keep different hours or a route has no timetable
    let quotable = schedules.len() <= 1 && routes.iter().all(|(r, ..)| r.hourly.is_some());
    // too few to make one bus an hour is no figure to quote
    // (the counted directions have the same periods wherever a figure is quoted)
    let quoted = quotable
        .then(|| busiest(&routes, &periods[usize::from(!counted[0])]))
        .flatten()
        .map(|(period, hundredths)| (period, (hundredths + 50) / 100))
        .filter(|&(_, buses)| buses > 0);
    let (names, count) = route_names(&routes)?;
    let directions: Vec<usize> = DIRECTIONS_ALONG.into_iter().filter(|&d| counted[d]).collect();
    // the mean of the directions counted
    let pct = |stretches: &[(&[Segment], f64)]| percent(directions.iter().map(|&d| lane_share(stretches, d)).sum::<f64>() / directions.len() as f64);
    let mut said = match quoted {
        Some((period, buses)) => Said::new("claim-bus-lane").with("buses", Arg::Num(i64::from(buses))).with("period", Arg::Msg(period_key(period))),
        None => Said::new("claim-bus-lane-no-timetable"),
    }
    .with("count", Arg::Num(count))
    .with("routes", Arg::Said(Box::new(names)))
    .with("directions", Arg::Num(directions.len() as i64))
    .with("before_pct", Arg::Num(pct(&before)))
    .with("after_pct", Arg::Num(pct(&after)));
    match schedules.as_slice() {
        [] => {}
        [week] => {
            let key = if some_all_day { "claim-bus-lane-part-hours" } else { "claim-bus-lane-hours" };
            said = Said::new(key).with("claim", Arg::Said(Box::new(said))).with("hours", Arg::Said(Box::new(hours_said(week)?)));
        }
        _ => said = Said::new("claim-bus-lane-differing").with("claim", Arg::Said(Box::new(said))),
    }
    Some(transit_claim(ClaimKind::BusLane, said, &routes, facts))
}

/// The claim of `kind` saying `said` of `routes`, with the line that says where they come from.
fn transit_claim(kind: ClaimKind, said: Said, routes: &[(&PlaceRoute, bool, bool)], facts: &StreetPlaceFacts) -> Claim {
    let feeds: Vec<&str> = routes.iter().filter_map(|(r, ..)| r.feed.as_deref()).collect();
    let agencies: Vec<String> = routes.iter().filter(|(r, ..)| r.feed.is_some()).map(|(r, ..)| r.agency.clone()).collect();
    let sources: Vec<_> = facts.sources.iter().filter(|s| feeds.contains(&s.feed.as_str())).cloned().collect();
    let mut claim = judged(ClaimKey::of(kind), said, Vec::new(), &[]);
    claim.source = Some(source_line(&agencies, &sources));
    claim
}

/// How far from the middle of a design's stop the feed's stop it takes its routes from may be.
const SAME_STOP_MM: i32 = 30_000;

/// The claim of what the design's stops that are a bulb or an island, or have a shelter, are and which routes serve
/// them, of those that can stand as built (`stop_stands`, as the editor checks and draws them). It says nothing of Before: an imported street has no stops, so what is there today is not known.
pub fn bus_stops(after: &Street, facts: &StreetPlaceFacts) -> Option<Claim> {
    let length = after.length_mm.filter(|&l| l > 0)?;
    let mut routes = Vec::new();
    let mut entries = Vec::new();
    let built = after.stops.iter().filter(|s| s.kind != StopKind::Curb || s.shelter);
    for stop in built.filter(|s| stop_stands(s, &sections_of(after, s, length), after.side)) {
        let Some((entry, served)) = stop_entry(after, stop, length, facts) else { continue };
        entries.push(entry);
        routes.extend(served);
    }
    let said = Said::new("claim-bus-stops").with("stops", Arg::Said(Box::new(listed(entries)?)));
    Some(transit_claim(ClaimKind::BusStops, said, &routes, facts))
}

/// The sections of the stretches `stop` is on.
fn sections_of<'a>(street: &'a Street, stop: &Stop, length: i32) -> Vec<&'a [Segment]> {
    let ends = street.zones.iter().skip(1).map(|z| z.from_mm).chain([length]);
    let on: Vec<bool> = street.zones.iter().zip(ends).map(|(z, end)| z.from_mm < stop.to_mm() && stop.from_mm < end).collect();
    // a street with no zones is its one section
    street.sections().into_iter().enumerate().filter(|&(i, _)| on.is_empty() || on[i]).map(|(_, pieces)| pieces).collect()
}

/// What is said of `stop`, and the routes it says, each with the direction counted; `None` where no feed stop near it
/// gives it a route. A route is named where it runs the stop's way and leaves at some time, as far as is known.
fn stop_entry<'a>(street: &Street, stop: &Stop, length: i32, facts: &'a StreetPlaceFacts) -> Option<(Said, Vec<(&'a PlaceRoute, bool, bool)>)> {
    // the side traffic keeps to runs forward; a stop that stands has a lane going that way
    let direction = usize::from(stop.side != street.side);
    let middle = stop.from_mm + stop.length_mm / 2;
    // on the axis of the feed's stops, from `edge.from`
    let at = match street.from_end {
        ZoneEnd::First => middle,
        ZoneEnd::Last => length - middle,
    };
    // each feed's nearest stop that way, so that no agency's routes are dropped for another's nearer stop
    let mut nearest: Vec<&PlaceStop> = Vec::new();
    let off = |s: &PlaceStop| s.along_mm.abs_diff(at);
    for near in facts.stops.iter().filter(|s| s.forward == (direction == 0) && off(s) <= SAME_STOP_MM.unsigned_abs()) {
        match nearest.iter_mut().find(|n| n.feed == near.feed) {
            Some(n) if off(near) < off(n) => *n = near,
            Some(_) => {}
            None => nearest.push(near),
        }
    }
    let serving = |r: &PlaceRoute| nearest.iter().any(|s| r.feed.as_deref() == Some(s.feed.as_str()) && s.routes.contains(&r.id));
    let routes: Vec<(&PlaceRoute, bool, bool)> = facts
        .routes
        .iter()
        .filter(|r| serving(r) && !r.reference.trim().is_empty() && serves(r, direction, &Period::ALL))
        .map(|r| (r, direction == 0, direction == 1))
        .collect();
    let (names, count) = route_names(&routes)?;
    // as for a bus lane: no figure where a route has no timetable, or too few to make one bus an hour
    let quoted = routes
        .iter()
        .all(|(r, ..)| r.hourly.is_some())
        .then(|| busiest(&routes, &Period::ALL))
        .flatten()
        .map(|(period, hundredths)| (period, (hundredths + 50) / 100))
        .filter(|&(_, buses)| buses > 0);
    let served = match quoted {
        Some((period, buses)) => Said::new("claim-stop-served").with("buses", Arg::Num(i64::from(buses))).with("period", Arg::Msg(period_key(period))),
        None => Said::new("claim-stop-routes"),
    }
    .with("count", Arg::Num(count))
    .with("routes", Arg::Said(Box::new(names)));
    let key = match stop.kind {
        StopKind::Bulb => "claim-stop-bulb",
        StopKind::Island => "claim-stop-island",
        StopKind::Curb => "claim-stop-shelter",
    };
    let said = Said::new(key).with("shelter", Arg::Num(i64::from(stop.shelter))).with("served", Arg::Said(Box::new(served)));
    Some((said, routes))
}

/// How far apart two shares of a length may be and be the same one.
const SAME_SHARE: f64 = 1e-9;

/// A share as a whole percentage: 0 and 100 only for none and all of it.
fn percent(share: f64) -> i64 {
    if share <= SAME_SHARE {
        0
    } else if share >= 1.0 - SAME_SHARE {
        100
    } else {
        ((share * 100.0).round() as i64).clamp(1, 99)
    }
}

/// The routes as they are listed, and how many they are: one by its number and agency, with the agency where the number
/// is under more than one.
fn route_names(routes: &[(&PlaceRoute, bool, bool)]) -> Option<(Said, i64)> {
    let mut each: Vec<(&str, &str)> = Vec::new();
    for (route, ..) in routes {
        let one = (route.reference.trim(), route.agency.trim());
        if !each.contains(&one) {
            each.push(one);
        }
    }
    let text = |text: &str| Arg::Text(text.to_string());
    let names = each.iter().map(|&(reference, agency)| {
        if !agency.is_empty() && each.iter().any(|&(r, a)| r == reference && a != agency) {
            Said::new("claim-route-agency").with("reference", text(reference)).with("agency", text(agency))
        } else {
            Said::new("claim-text").with("text", text(reference))
        }
    });
    Some((listed(names.collect())?, each.len() as i64))
}

/// The period of `periods` with the most buses, and the hundredths of buses per hour then, summed over `routes`, each
/// with whether its forward and its backward figures count. A tie takes the first in `Period::ALL`; `None` where no
/// bus leaves in any of them.
pub(super) fn busiest(routes: &[(&PlaceRoute, bool, bool)], periods: &[Period]) -> Option<(Period, u32)> {
    let mut best: Option<(Period, u32)> = None;
    for (at, period) in Period::ALL.into_iter().enumerate().filter(|(_, p)| periods.contains(p)) {
        let sum: u32 =
            routes.iter().filter_map(|&(route, forward, backward)| route.hourly.map(|(f, b)| u32::from(forward) * f[at] + u32::from(backward) * b[at])).sum();
        if sum > best.map_or(0, |(_, most)| most) {
            best = Some((period, sum));
        }
    }
    best
}

/// The message that names a period.
fn period_key(period: Period) -> &'static str {
    match period {
        Period::WeekdayMorningPeak => "claim-period-weekday-morning-peak",
        Period::WeekdayMidday => "claim-period-weekday-midday",
        Period::WeekdayEveningPeak => "claim-period-weekday-evening-peak",
        Period::WeekdayEvening => "claim-period-weekday-evening",
        Period::Saturday => "claim-period-saturday",
        Period::Sunday => "claim-period-sunday",
    }
}

/// A week's hours in words: the days that share the same hours, then those hours, without the days where every day does.
fn hours_said(week: &Week) -> Option<Said> {
    let mut groups: Vec<(u128, [bool; 7])> = Vec::new();
    for (day, &mask) in week.iter().enumerate().filter(|(_, mask)| **mask != 0) {
        match groups.iter_mut().find(|(m, _)| *m == mask) {
            Some((_, days)) => days[day] = true,
            None => groups.push((mask, std::array::from_fn(|d| d == day))),
        }
    }
    let said = groups.into_iter().filter_map(|(mask, days)| {
        let hours = times_said(mask)?;
        Some(match days {
            [true, true, true, true, true, true, true] => hours,
            _ => Said::new("claim-hours-days").with("days", Arg::Said(Box::new(days_said(days)?))).with("hours", Arg::Said(Box::new(hours))),
        })
    });
    listed(said.collect())
}

/// Things said one after the other with commas; none for nothing.
fn commas(items: Vec<Said>) -> Option<Said> {
    items
        .into_iter()
        .rev()
        .reduce(|rest, first| Said::new("claim-hours-more").with("first", Arg::Said(Box::new(first))).with("rest", Arg::Said(Box::new(rest))))
}

/// Days of the week as the piece pane writes them: `Mo-Fr`, `Sa, Su`.
fn days_said(days: [bool; 7]) -> Option<Said> {
    const KEYS: [&str; 7] = ["day-mo", "day-tu", "day-we", "day-th", "day-fr", "day-sa", "day-su"];
    let day = |d: usize| Said::new("claim-text").with("text", Arg::Msg(KEYS[d]));
    let mut out = Vec::new();
    let mut at = 0;
    while at < 7 {
        let end = (at..7).find(|&d| !days[d]).unwrap_or(7);
        match end - at {
            0 => {}
            1 => out.push(day(at)),
            2 => out.extend([day(at), day(at + 1)]),
            _ => out.push(Said::new("claim-days-range").with("from", Arg::Msg(KEYS[at])).with("to", Arg::Msg(KEYS[end - 1]))),
        }
        at = end + 1;
    }
    commas(out)
}

/// The times of a day's quarter hours, each run from its start to its end; a run over midnight is one.
fn times_said(mask: u128) -> Option<Said> {
    if mask == all_day() {
        return Some(Said::new("claim-hours-all-day"));
    }
    let slots = 24 * 60 / SLOT_MIN;
    let on = |slot: i32| mask >> slot & 1 == 1;
    // a run starts where the slot before, around the clock, is off
    let runs = (0..slots).filter(|&s| on(s) && !on((s + slots - 1) % slots)).map(|from| {
        let to = (from..from + slots).find(|&s| !on(s % slots)).unwrap_or(from);
        Said::new("claim-hours-range").with("from", Arg::Clock(from * SLOT_MIN)).with("to", Arg::Clock(to % slots * SLOT_MIN))
    });
    commas(runs.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::catalogue::{KINDS, Side};
    use crate::shared::place_facts::{FeedDate, PlaceStop};
    use crate::shared::testing::{en, fr};
    use crate::street::model::claims::claims;
    use crate::street::model::{Editor, Speed, Stop, StopKind, StreetExt, Variant, ZoneEnd, zoned};

    const PEAK: usize = 0;
    const MIDDAY: usize = 1;
    const EVENING_PEAK: usize = 2;
    const EVENING: usize = 3;
    const SATURDAY: usize = 4;

    fn sample() -> Street {
        Street::sample(0, Side::Right)
    }

    fn parking() -> usize {
        sample().segments.iter().position(|p| p.kind == kind_index("parking").unwrap()).unwrap()
    }

    /// Sample Street 1 with its first parking lane a bus lane all day, running `direction`.
    fn with_lane(direction: usize) -> Street {
        let mut s = sample();
        let bus = kind_index("bus").unwrap();
        let piece = &mut s.segments[parking()];
        (piece.kind, piece.material, piece.direction, piece.curb) = (bus, KINDS[bus].materials[0], Some(direction), None);
        s
    }

    fn window(from_h: i32, to_h: i32, days: Option<&str>) -> Variant {
        let bus = kind_index("bus").unwrap();
        let days = days.map(str::to_string);
        Variant { kind: bus, material: KINDS[bus].materials[0], direction: Some(0), from_min: from_h * 60, to_min: to_h * 60, days }
    }

    /// Sample Street 1 with its first parking lane a bus lane during `windows`, forward.
    fn timed(windows: Vec<Variant>) -> Street {
        let mut s = sample();
        s.segments[parking()].variants = windows;
        s
    }

    fn per_period(figures: &[(usize, u32)]) -> [u32; 6] {
        let mut all = [0; 6];
        for &(period, hundredths) in figures {
            all[period] = hundredths;
        }
        all
    }

    /// A route of feed `f-a` running forward only, with `figures` hundredths of buses per hour.
    fn route(reference: &str, figures: &[(usize, u32)]) -> PlaceRoute {
        PlaceRoute {
            id: reference.to_string(),
            reference: reference.to_string(),
            agency: "STM".to_string(),
            feed: Some("f-a".to_string()),
            forward: true,
            backward: false,
            hourly: Some((per_period(figures), [0; 6])),
        }
    }

    fn feed(feed: &str) -> FeedDate {
        FeedDate { feed: feed.to_string(), version: "v1".to_string(), date: "2026-12-21".to_string() }
    }

    fn facts(routes: Vec<PlaceRoute>) -> StreetPlaceFacts {
        StreetPlaceFacts { sources: vec![feed("f-a")], routes, stops: Vec::new() }
    }

    fn two_routes() -> StreetPlaceFacts {
        facts(vec![route("24", &[(PEAK, 1_800), (MIDDAY, 900)]), route("80", &[(PEAK, 600)])])
    }

    fn claim(before: &Street, after: &Street, facts: &StreetPlaceFacts) -> Claim {
        bus_lane(before, after, facts).expect("a bus lane claim")
    }

    fn words(after: &Street, facts: &StreetPlaceFacts) -> String {
        en(&claim(&sample(), after, facts).said)
    }

    #[test]
    fn a_new_bus_lane_names_its_routes_and_their_busiest_period() {
        let c = claim(&sample(), &with_lane(0), &two_routes());
        assert_eq!(c.key.kind, ClaimKind::BusLane);
        assert_eq!(c.key.arm, None);
        assert!(c.rules.is_empty() && c.meets.is_none());
        assert_eq!(
            en(&c.said),
            "Bus lane: routes 24; 80, 24 buses per hour (weekday morning peak). Street length with a bus lane in the direction gaining one: 0 % before, 100 % after."
        );
        assert_eq!(
            fr(&c.said),
            "Voie réservée aux autobus\u{a0}: lignes 24; 80, 24 autobus par heure (pointe du matin en semaine). Longueur de la rue avec une voie réservée aux autobus dans le sens qui en gagne une\u{a0}: 0\u{a0}% avant, 100\u{a0}% après."
        );
        assert_eq!(en(c.source.as_ref().unwrap()), "STM, schedule of 2026-12-21");
    }

    #[test]
    fn one_route_and_one_bus_are_said_in_the_singular() {
        assert_eq!(
            words(&with_lane(0), &facts(vec![route("24", &[(PEAK, 100)])])),
            "Bus lane: route 24, 1 bus per hour (weekday morning peak). Street length with a bus lane in the direction gaining one: 0 % before, 100 % after."
        );
    }

    #[test]
    fn the_bus_lane_claim_is_offered_first() {
        let (before, mut after) = (sample(), with_lane(0));
        after.speed = Speed::Kmh(30);
        let view = |s: &Street| Editor::from_street(&before, s, 0).view();
        let kinds = |transit: Option<&StreetPlaceFacts>| -> Vec<ClaimKind> {
            claims(&view(&before), &before, &view(&after), &after, transit).iter().map(|c| c.key.kind).collect()
        };
        assert_eq!(kinds(Some(&two_routes()))[..2], [ClaimKind::BusLane, ClaimKind::Speed]);
        assert_eq!(kinds(None)[0], ClaimKind::Speed, "no facts, no transit claim");
    }

    #[test]
    fn only_the_lanes_direction_is_counted() {
        let both = PlaceRoute { backward: true, hourly: Some((per_period(&[(PEAK, 1_800)]), per_period(&[(PEAK, 600)]))), ..route("24", &[]) };
        let there = facts(vec![both, route("80", &[(PEAK, 900)])]);
        let text = words(&with_lane(1), &there);
        assert!(text.starts_with("Bus lane: route 24, 6 buses per hour"), "{text}");
        let text = words(&with_lane(0), &there);
        assert!(text.starts_with("Bus lane: routes 24; 80, 27 buses per hour"), "{text}");
        assert_eq!(bus_lane(&sample(), &with_lane(1), &facts(vec![route("80", &[(PEAK, 900)])])), None, "no route that way");
    }

    #[test]
    fn a_lane_on_half_the_stretches_is_half_the_length() {
        let before = zoned(sample(), &[0, 50_000], 100_000);
        let mut after = before.clone();
        after.zones[1].segments = Some(with_lane(0).segments);
        let text = en(&claim(&before, &after, &two_routes()).said);
        assert!(text.ends_with("Street length with a bus lane in the direction gaining one: 0 % before, 50 % after."), "{text}");
        let mut all = after.clone();
        all.zones[0].segments = Some(with_lane(0).segments);
        let text = en(&claim(&after, &all, &two_routes()).said);
        assert!(text.ends_with("Street length with a bus lane in the direction gaining one: 50 % before, 100 % after."), "{text}");
        assert_eq!(bus_lane(&all, &after, &two_routes()), None, "a lane shortened");
    }

    #[test]
    fn a_peak_only_lane_quotes_a_period_it_operates_in_and_says_its_hours() {
        let there = facts(vec![route("24", &[(PEAK, 1_800), (MIDDAY, 3_000), (EVENING_PEAK, 1_200), (SATURDAY, 2_400)])]);
        let text = words(&timed(vec![window(7, 9, Some("Mo-Fr")), window(16, 18, Some("Mo-Fr"))]), &there);
        assert_eq!(
            text,
            "Bus lane: route 24, 18 buses per hour (weekday morning peak). Street length with a bus lane in the direction gaining one: 0 % before, 100 % after. The lane operates Mo-Fr 07:00–09:00, 16:00–18:00."
        );
        // every day: it runs on Saturday too
        let text = words(&timed(vec![window(7, 9, None)]), &there);
        assert!(text.contains("24 buses per hour (Saturday)") && text.ends_with("The lane operates 07:00–09:00."), "{text}");
        let weekend = timed(vec![window(7, 9, Some("Sa,Su"))]);
        let text = words(&weekend, &there);
        assert!(text.contains("24 buses per hour (Saturday)") && text.ends_with("The lane operates Sa, Su 07:00–09:00."), "{text}");
        let c = claim(&sample(), &timed(vec![window(7, 9, Some("Mo-Fr"))]), &there);
        assert!(fr(&c.said).ends_with("Heures de la voie\u{a0}: lun.-ven. 07:00–09:00."), "{}", fr(&c.said));
    }

    #[test]
    fn a_bus_lane_given_up_at_night_says_its_hours() {
        let mut s = with_lane(0);
        let parking = kind_index("parking").unwrap();
        s.segments[self::parking()].variants = vec![Variant { kind: parking, material: KINDS[parking].materials[0], direction: None, ..window(19, 7, None) }];
        let text = words(&s, &two_routes());
        assert!(text.ends_with("The lane operates 07:00–19:00."), "{text}");
    }

    #[test]
    fn hours_past_midnight_still_find_a_period() {
        let there = facts(vec![route("24", &[(PEAK, 1_800), (EVENING, 600)])]);
        let text = words(&timed(vec![window(22, 2, Some("Mo-Fr"))]), &there);
        assert!(text.contains("6 buses per hour (weekday evening)") && text.ends_with("The lane operates Mo-Fr 22:00–02:00."), "{text}");
        let text = words(&timed(vec![window(23, 7, Some("Mo-Fr"))]), &there);
        assert!(text.contains("18 buses per hour (weekday morning peak)"), "{text}");
    }

    #[test]
    fn a_lane_whose_hours_overlap_no_period_offers_nothing() {
        let night = timed(vec![window(1, 4, Some("Mo-Fr"))]);
        assert_eq!(bus_lane(&sample(), &night, &two_routes()), None);
        let osm = PlaceRoute { feed: None, hourly: None, ..route("24", &[]) };
        assert_eq!(bus_lane(&sample(), &night, &facts(vec![osm])), None);
    }

    #[test]
    fn too_few_buses_to_round_to_one_are_not_quoted() {
        let text = words(&with_lane(0), &facts(vec![route("24", &[(PEAK, 33)])]));
        assert_eq!(text, "Bus lane: route 24. Street length with a bus lane in the direction gaining one: 0 % before, 100 % after.");
    }

    #[test]
    fn a_part_time_lane_names_only_the_routes_that_run_while_it_does() {
        let there = facts(vec![route("24", &[(PEAK, 600)]), route("80", &[(EVENING_PEAK, 900)])]);
        let c = claim(&sample(), &timed(vec![window(7, 9, Some("Mo-Fr"))]), &there);
        assert!(en(&c.said).starts_with("Bus lane: route 24, 6 buses"), "{}", en(&c.said));
        let evening = facts(vec![route("80", &[(EVENING_PEAK, 900)])]);
        assert_eq!(bus_lane(&sample(), &timed(vec![window(7, 9, Some("Mo-Fr"))]), &evening), None);
    }

    /// A route of feed `f-a` with `forward` and `backward` figures.
    fn two_way(reference: &str, forward: &[(usize, u32)], backward: &[(usize, u32)]) -> PlaceRoute {
        PlaceRoute { backward: true, hourly: Some((per_period(forward), per_period(backward))), ..route(reference, &[]) }
    }

    /// `street` with its last parking lane a bus lane too, all day, running backward.
    fn with_lane_back(mut street: Street) -> Street {
        let bus = kind_index("bus").unwrap();
        let last = street.segments.iter().rposition(|p| p.kind == kind_index("parking").unwrap()).unwrap();
        let piece = &mut street.segments[last];
        (piece.kind, piece.material, piece.direction, piece.curb) = (bus, KINDS[bus].materials[0], Some(1), None);
        street
    }

    #[test]
    fn a_new_lane_beside_one_there_already_measures_only_the_direction_gaining() {
        let there = facts(vec![two_way("24", &[(PEAK, 1_800)], &[(PEAK, 600)])]);
        let c = claim(&with_lane(0), &with_lane_back(with_lane(0)), &there);
        assert_eq!(
            en(&c.said),
            "Bus lane: route 24, 6 buses per hour (weekday morning peak). Street length with a bus lane in the direction gaining one: 0 % before, 100 % after."
        );
    }

    #[test]
    fn two_directions_gaining_are_measured_together_as_their_mean() {
        let before = zoned(sample(), &[0, 50_000], 100_000);
        let mut after = before.clone();
        after.zones[0].segments = Some(with_lane_back(with_lane(0)).segments);
        after.zones[1].segments = Some(with_lane(0).segments);
        let there = facts(vec![two_way("24", &[(PEAK, 600)], &[(PEAK, 600)])]);
        let c = claim(&before, &after, &there);
        assert!(en(&c.said).ends_with("Street length with a bus lane, both directions together: 0 % before, 75 % after."), "{}", en(&c.said));
        assert!(fr(&c.said).contains("autobus, les deux sens confondus\u{a0}: 0\u{a0}% avant, 75\u{a0}% après."), "{}", fr(&c.said));
    }

    /// Sample Street 1 with a bus lane all day forward, and another backward Mo-Fr 07:00-09:00.
    fn all_day_forward_and_peak_backward() -> Street {
        let mut s = with_lane(0);
        let last = s.segments.iter().rposition(|p| p.kind == kind_index("parking").unwrap()).unwrap();
        s.segments[last].variants = vec![Variant { direction: Some(1), ..window(7, 9, Some("Mo-Fr")) }];
        s
    }

    #[test]
    fn every_direction_is_quoted_and_named_while_the_part_time_lane_operates() {
        let there =
            facts(vec![two_way("24", &[(PEAK, 600), (MIDDAY, 1_200)], &[(PEAK, 300), (MIDDAY, 3_000)]), two_way("80", &[(EVENING, 900)], &[(EVENING, 900)])]);
        let c = claim(&sample(), &all_day_forward_and_peak_backward(), &there);
        assert_eq!(
            en(&c.said),
            "Bus lane: route 24, 9 buses per hour (weekday morning peak). Street length with a bus lane, both directions together: 0 % before, 100 % after. Part of the lane operates only Mo-Fr 07:00–09:00."
        );
    }

    #[test]
    fn a_direction_whose_lane_no_period_covers_stays_out_beside_a_peak_one() {
        let mut after = timed(vec![window(7, 9, Some("Mo-Fr"))]);
        let last = after.segments.iter().rposition(|p| p.kind == kind_index("parking").unwrap()).unwrap();
        after.segments[last].variants = vec![Variant { direction: Some(1), ..window(1, 4, Some("Mo-Fr")) }];
        let there = facts(vec![two_way("24", &[(PEAK, 1_800)], &[(PEAK, 600)])]);
        let c = claim(&sample(), &after, &there);
        assert_eq!(
            en(&c.said),
            "Bus lane: route 24, 18 buses per hour (weekday morning peak). Street length with a bus lane in the direction gaining one: 0 % before, 100 % after. The lane operates Mo-Fr 07:00–09:00."
        );
    }

    #[test]
    fn a_part_time_lane_beside_an_all_day_one_names_no_route_it_is_closed_to() {
        let (before, after) = half_peak(true);
        let there = facts(vec![route("24", &[(PEAK, 1_800)]), route("80", &[(EVENING, 900)])]);
        let text = en(&claim(&before, &after, &there).said);
        assert!(text.starts_with("Bus lane: route 24, 18 buses"), "{text}");
        assert_eq!(bus_lane(&before, &after, &facts(vec![route("80", &[(EVENING, 900)])])), None);
    }

    #[test]
    fn an_all_day_lane_beside_one_no_period_covers_offers_nothing() {
        let (before, mut after) = half_peak(true);
        after.zones[1].segments = Some(timed(vec![window(1, 4, Some("Mo-Fr"))]).segments);
        assert_eq!(bus_lane(&before, &after, &two_routes()), None);
    }

    #[test]
    fn a_tidal_pair_of_lanes_quotes_no_buses() {
        let mut after = timed(vec![window(7, 9, Some("Mo-Fr"))]);
        let last = after.segments.iter().rposition(|p| p.kind == kind_index("parking").unwrap()).unwrap();
        after.segments[last].variants = vec![Variant { direction: Some(1), ..window(16, 18, Some("Mo-Fr")) }];
        let there = facts(vec![two_way("24", &[(PEAK, 1_800)], &[(EVENING_PEAK, 1_200)])]);
        let c = claim(&sample(), &after, &there);
        assert_eq!(
            en(&c.said),
            "Bus lane: route 24. Street length with a bus lane, both directions together: 0 % before, 100 % after. Parts of the lane operate at different times."
        );
        assert!(fr(&c.said).ends_with("Des parties de la voie sont en service à des heures différentes."), "{}", fr(&c.said));
    }

    #[test]
    fn a_morning_half_and_an_evening_half_quote_no_buses() {
        let before = zoned(sample(), &[0, 50_000], 100_000);
        let mut after = before.clone();
        after.zones[0].segments = Some(timed(vec![window(7, 9, Some("Mo-Fr"))]).segments);
        after.zones[1].segments = Some(timed(vec![window(16, 18, Some("Mo-Fr"))]).segments);
        let c = claim(&before, &after, &facts(vec![route("24", &[(PEAK, 1_800), (EVENING_PEAK, 1_200)])]));
        assert_eq!(
            en(&c.said),
            "Bus lane: route 24. Street length with a bus lane in the direction gaining one: 0 % before, 100 % after. Parts of the lane operate at different times."
        );
    }

    #[test]
    fn a_sliver_is_neither_none_nor_all() {
        for (at, pct) in [(99_800, "1 %"), (200, "99 %")] {
            let before = zoned(sample(), &[0, at], 100_000);
            let mut after = before.clone();
            after.zones[1].segments = Some(with_lane(0).segments);
            let text = en(&claim(&before, &after, &two_routes()).said);
            assert!(text.ends_with(&format!("0 % before, {pct} after.")), "{text}");
        }
    }

    #[test]
    fn days_that_are_not_understood_offer_nothing() {
        for days in ["PH", "Mo-Fr PH", ""] {
            assert_eq!(bus_lane(&sample(), &timed(vec![window(7, 9, Some(days))]), &two_routes()), None, "{days:?}");
        }
    }

    #[test]
    fn an_unchanged_lane_no_route_or_no_facts_offers_nothing() {
        assert_eq!(bus_lane(&with_lane(0), &with_lane(0), &two_routes()), None);
        assert_eq!(bus_lane(&with_lane(0), &sample(), &two_routes()), None);
        assert_eq!(bus_lane(&sample(), &with_lane(0), &facts(Vec::new())), None);
        assert_eq!(bus_lane(&sample(), &with_lane(0), &StreetPlaceFacts::default()), None);
        let mut tram = with_lane(0);
        tram.segments[parking()].tram = true;
        assert_eq!(bus_lane(&sample(), &tram, &two_routes()), None, "a tram lane is no bus lane");
    }

    #[test]
    fn openstreetmap_routes_are_named_without_a_frequency() {
        let osm = PlaceRoute { feed: None, hourly: None, agency: String::new(), ..route("24", &[]) };
        let there = StreetPlaceFacts { routes: vec![osm], ..Default::default() };
        let c = claim(&sample(), &with_lane(0), &there);
        assert_eq!(en(&c.said), "Bus lane: route 24. Street length with a bus lane in the direction gaining one: 0 % before, 100 % after.");
        assert_eq!(
            fr(&c.said),
            "Voie réservée aux autobus\u{a0}: ligne 24. Longueur de la rue avec une voie réservée aux autobus dans le sens qui en gagne une\u{a0}: 0\u{a0}% avant, 100\u{a0}% après."
        );
        assert_eq!(en(c.source.as_ref().unwrap()), "Routes from OpenStreetMap");
    }

    #[test]
    fn a_route_with_no_departures_is_not_named() {
        let idle = PlaceRoute { agency: "RTL".to_string(), feed: Some("f-b".to_string()), ..route("99", &[]) };
        let there = StreetPlaceFacts { sources: vec![feed("f-a"), feed("f-b")], routes: vec![route("24", &[(PEAK, 600)]), idle.clone()], stops: Vec::new() };
        let c = claim(&sample(), &with_lane(0), &there);
        assert!(en(&c.said).starts_with("Bus lane: route 24, 6 buses"), "{}", en(&c.said));
        assert_eq!(en(c.source.as_ref().unwrap()), "STM, schedule of 2026-12-21", "nor its agency");
        assert_eq!(bus_lane(&sample(), &with_lane(0), &facts(vec![idle])), None);
    }

    #[test]
    fn two_feeds_with_one_route_number_are_both_counted() {
        let other = PlaceRoute { agency: "RTL".to_string(), feed: Some("f-b".to_string()), ..route("24", &[(PEAK, 600)]) };
        let there = StreetPlaceFacts { sources: vec![feed("f-a"), feed("f-b")], routes: vec![route("24", &[(PEAK, 1_800)]), other], stops: Vec::new() };
        let c = claim(&sample(), &with_lane(0), &there);
        assert!(en(&c.said).starts_with("Bus lane: routes 24 (STM); 24 (RTL), 24 buses"), "{}", en(&c.said));
        assert_eq!(en(c.source.as_ref().unwrap()), "RTL; STM, schedule of 2026-12-21");
    }

    #[test]
    fn one_agencys_route_in_two_feeds_is_one_route() {
        let again = PlaceRoute { feed: Some("f-b".to_string()), ..route("24", &[(PEAK, 600)]) };
        let there = StreetPlaceFacts { sources: vec![feed("f-a"), feed("f-b")], routes: vec![route("24", &[(PEAK, 1_800)]), again], stops: Vec::new() };
        assert!(words(&with_lane(0), &there).starts_with("Bus lane: route 24, 24 buses"));
    }

    #[test]
    fn a_tie_takes_the_first_period() {
        let route = route("24", &[(MIDDAY, 600), (EVENING, 600)]);
        assert_eq!(busiest(&[(&route, true, false)], &[Period::WeekdayEvening, Period::WeekdayMidday]), Some((Period::WeekdayMidday, 600)));
        assert_eq!(busiest(&[(&route, false, true)], &Period::ALL), None);
        assert_eq!(busiest(&[(&route, true, false)], &[]), None);
    }

    /// A 100 000 mm street whose first half has the all day lane or not, and second half a lane Mo-Fr 07:00-09:00.
    fn half_peak(first_all_day: bool) -> (Street, Street) {
        let mut before = zoned(sample(), &[0, 50_000], 100_000);
        if first_all_day {
            before.zones[0].segments = Some(with_lane(0).segments);
        }
        let mut after = before.clone();
        after.zones[1].segments = Some(timed(vec![window(7, 9, Some("Mo-Fr"))]).segments);
        (before, after)
    }

    #[test]
    fn a_peak_only_stretch_beside_an_all_day_one_is_said_as_part_of_the_lane() {
        let there = facts(vec![route("24", &[(PEAK, 1_800), (MIDDAY, 3_000)])]);
        let (before, after) = half_peak(true);
        let c = claim(&before, &after, &there);
        assert_eq!(
            en(&c.said),
            "Bus lane: route 24, 18 buses per hour (weekday morning peak). Street length with a bus lane in the direction gaining one: 50 % before, 100 % after. Part of the lane operates only Mo-Fr 07:00–09:00."
        );
        assert!(fr(&c.said).ends_with("Une partie de la voie n’est en service que\u{a0}: lun.-ven. 07:00–09:00."), "{}", fr(&c.said));
        // the all day lane is the new one
        let mut both = after.clone();
        both.zones[0].segments = Some(with_lane(0).segments);
        let mut peak_first = after.clone();
        peak_first.zones[0].segments = None;
        assert!(en(&claim(&peak_first, &both, &there).said).contains("Part of the lane operates only Mo-Fr 07:00–09:00."));
    }

    #[test]
    fn a_street_of_stretches_with_no_length_offers_nothing() {
        let (before, mut after) = half_peak(false);
        after.length_mm = None;
        assert_eq!(bus_lane(&before, &after, &two_routes()), None);
        after.length_mm = Some(0);
        assert_eq!(bus_lane(&before, &after, &two_routes()), None);
    }

    #[test]
    fn days_wrap_around_the_week() {
        let text = words(&timed(vec![window(7, 9, Some("Fr-Mo"))]), &two_routes());
        assert!(text.ends_with("The lane operates Mo, Fr-Su 07:00–09:00."), "{text}");
    }

    #[test]
    fn days_with_different_hours_are_said_apart() {
        let weekend = vec![window(7, 9, Some("Mo")), window(10, 12, Some("We")), window(13, 15, Some("Su"))];
        let text = words(&timed(weekend), &two_routes());
        assert!(text.ends_with("The lane operates Mo 07:00–09:00; We 10:00–12:00; Su 13:00–15:00."), "{text}");
        // given up on weekday nights only
        let mut s = with_lane(0);
        let parked = kind_index("parking").unwrap();
        s.segments[parking()].variants = vec![Variant { kind: parked, material: KINDS[parked].materials[0], direction: None, ..window(19, 7, Some("Mo-Fr")) }];
        let c = claim(&sample(), &s, &two_routes());
        assert!(en(&c.said).ends_with("The lane operates Mo-Fr 07:00–19:00; Sa, Su all day."), "{}", en(&c.said));
        assert!(fr(&c.said).ends_with("lun.-ven. 07:00–19:00; sam., dim. toute la journée."), "{}", fr(&c.said));
    }

    #[test]
    fn a_lane_that_runs_both_ways_counts_both_directions() {
        let mut both_ways = with_lane(0);
        both_ways.segments[parking()].direction = None;
        let back = PlaceRoute { forward: false, backward: true, hourly: Some(([0; 6], per_period(&[(PEAK, 900)]))), ..route("80", &[]) };
        let text = words(&both_ways, &facts(vec![route("24", &[(PEAK, 600)]), back]));
        assert!(text.starts_with("Bus lane: routes 24; 80, 15 buses per hour"), "{text}");
    }

    #[test]
    fn a_route_with_no_timetable_is_named_beside_the_others_and_one_with_no_number_is_not() {
        let osm = PlaceRoute { feed: None, hourly: None, ..route("80", &[]) };
        let unnumbered = route(" ", &[(PEAK, 900)]);
        let text = words(&with_lane(0), &facts(vec![route("24", &[(PEAK, 600)]), osm, unnumbered.clone()]));
        assert!(text.starts_with("Bus lane: routes 24; 80. Street length"), "{text}");
        assert_eq!(bus_lane(&sample(), &with_lane(0), &facts(vec![unnumbered])), None);
    }

    #[test]
    fn each_period_is_named_in_both_languages() {
        let names: Vec<(String, String)> = Period::ALL.map(period_key).map(|key| (en(&Said::new(key)), fr(&Said::new(key)))).to_vec();
        let expected = [
            ("weekday morning peak", "pointe du matin en semaine"),
            ("weekday midday", "milieu de journée en semaine"),
            ("weekday evening peak", "pointe de l’après-midi en semaine"),
            ("weekday evening", "soirée en semaine"),
            ("Saturday", "samedi"),
            ("Sunday", "dimanche"),
        ];
        assert_eq!(names, expected.map(|(en, fr)| (en.to_string(), fr.to_string())));
    }

    /// A 100 000 mm street like Sample Street 1 with `stops`, measured from its first end.
    fn with_stops(mut street: Street, stops: Vec<Stop>) -> Street {
        (street.length_mm, street.stops) = (Some(100_000), stops);
        street
    }

    /// A 10 000 mm stop whose middle is `middle_mm` from the anchored end.
    fn stop(side: Side, middle_mm: i32, kind: StopKind, shelter: bool) -> Stop {
        Stop { side, from_mm: middle_mm - 5_000, length_mm: 10_000, kind, shelter, name: None }
    }

    fn feed_stop(forward: bool, along_mm: i32, routes: &[&str]) -> PlaceStop {
        PlaceStop { feed: "f-a".to_string(), forward, along_mm, routes: routes.iter().map(|r| r.to_string()).collect() }
    }

    fn with_feed_stops(routes: Vec<PlaceRoute>, stops: Vec<PlaceStop>) -> StreetPlaceFacts {
        StreetPlaceFacts { stops, ..facts(routes) }
    }

    /// Routes 24 and 80 forward and route 55 backward, with a stop each way at 20 000 mm from `edge.from`.
    fn a_stop_each_way() -> StreetPlaceFacts {
        let back = PlaceRoute { forward: false, backward: true, hourly: Some(([0; 6], per_period(&[(MIDDAY, 400)]))), ..route("55", &[]) };
        let mut routes = two_routes().routes;
        routes.push(back);
        with_feed_stops(routes, vec![feed_stop(true, 20_000, &["24", "80"]), feed_stop(false, 20_000, &["55"])])
    }

    fn stops_words(after: &Street, facts: &StreetPlaceFacts) -> String {
        en(&bus_stops(after, facts).expect("a bus stops claim").said)
    }

    /// Pieces from the left edge to the right one, as (kind, width, direction).
    fn section(pieces: &[(&str, i32, Option<usize>)]) -> Vec<Segment> {
        let piece = |(i, &(kind, width, direction)): (usize, &(&str, i32, Option<usize>))| {
            let mut piece = Segment::new(100 + i as u32, kind_index(kind).unwrap(), width);
            piece.direction = direction;
            piece
        };
        pieces.iter().enumerate().map(piece).collect()
    }

    /// A two-way street whose right side, from the lane out, is `curbside`.
    fn right_side(curbside: &[(&str, i32)]) -> Vec<Segment> {
        let mut pieces = vec![("sidewalk", 3_000, None), ("travel", 3_300, Some(1)), ("travel", 3_300, Some(0))];
        pieces.extend(curbside.iter().map(|&(kind, width)| (kind, width, None)));
        section(&pieces)
    }

    const FOR_A_BULB: [(&str, i32); 2] = [("parking", 2_500), ("sidewalk", 3_000)];
    const FOR_AN_ISLAND: [(&str, i32); 3] = [("buffer", 4_000), ("bike", 2_000), ("sidewalk", 3_000)];
    const FOR_A_CURB_STOP: [(&str, i32); 1] = [("sidewalk", 4_000)];

    /// A 100 000 mm street that has room on its right for a bulb to 30 m, an island to 50 m and a curb stop after.
    fn three_stretches(stops: Vec<Stop>) -> Street {
        let mut s = zoned(sample(), &[0, 30_000, 50_000], 100_000);
        for (zone, curbside) in s.zones.iter_mut().zip([&FOR_A_BULB[..], &FOR_AN_ISLAND, &FOR_A_CURB_STOP]) {
            zone.segments = Some(right_side(curbside));
        }
        s.stops = stops;
        s
    }

    #[test]
    fn a_bulb_an_island_and_a_shelter_are_described() {
        let after = three_stretches(vec![
            stop(Side::Right, 20_000, StopKind::Bulb, false),
            stop(Side::Right, 40_000, StopKind::Island, false),
            stop(Side::Right, 60_000, StopKind::Curb, true),
        ]);
        let routes = two_routes().routes;
        let there = with_feed_stops(routes, vec![feed_stop(true, 20_000, &["24", "80"]), feed_stop(true, 40_000, &["24"]), feed_stop(true, 60_000, &["80"])]);
        let c = bus_stops(&after, &there).expect("a bus stops claim");
        assert_eq!(c.key, ClaimKey::of(ClaimKind::BusStops));
        assert!(c.rules.is_empty() && c.meets.is_none());
        assert_eq!(
            en(&c.said),
            "Stops with an extension, island or shelter: Curb extension (routes 24; 80, 24 buses per hour, weekday morning peak): the bus stops in its lane; Boarding island (route 24, 18 buses per hour, weekday morning peak): the bus stops in its lane; Stop with a shelter (route 80, 6 buses per hour, weekday morning peak)."
        );
        assert_eq!(
            fr(&c.said),
            "Arrêts avec avancée de trottoir, îlot ou abribus\u{a0}: Avancée de trottoir (lignes 24; 80, 24 autobus par heure, pointe du matin en semaine)\u{a0}: l’autobus s’arrête dans sa voie; Îlot d’embarquement (ligne 24, 18 autobus par heure, pointe du matin en semaine)\u{a0}: l’autobus s’arrête dans sa voie; Arrêt avec abribus (ligne 80, 6 autobus par heure, pointe du matin en semaine)."
        );
        for word in ["new", "added", "moved", "no longer"] {
            assert!(!en(&c.said).contains(word), "{word}");
        }
        assert_eq!(en(c.source.as_ref().unwrap()), "STM, schedule of 2026-12-21");
    }

    #[test]
    fn a_sheltered_bulb_and_island_say_the_shelter() {
        let after = three_stretches(vec![stop(Side::Right, 20_000, StopKind::Bulb, true), stop(Side::Right, 40_000, StopKind::Island, true)]);
        let there = with_feed_stops(two_routes().routes, vec![feed_stop(true, 30_000, &["80"])]);
        let c = bus_stops(&after, &there).unwrap();
        let served = "(route 80, 6 buses per hour, weekday morning peak): the bus stops in its lane";
        assert_eq!(
            en(&c.said),
            format!("Stops with an extension, island or shelter: Curb extension with a shelter {served}; Boarding island with a shelter {served}.")
        );
        let text = fr(&c.said);
        assert!(text.contains("Avancée de trottoir avec abribus (") && text.contains("Îlot d’embarquement avec abribus ("), "{text}");
    }

    #[test]
    fn a_plain_curb_stop_is_left_out() {
        // room for a bulb on the left, and for a sheltered curb stop on the right
        let mut s = sample();
        s.segments =
            section(&[("sidewalk", 3_000, None), ("parking", 2_500, None), ("travel", 3_300, Some(1)), ("travel", 3_300, Some(0)), ("sidewalk", 4_000, None)]);
        let plain = stop(Side::Right, 20_000, StopKind::Curb, false);
        assert_eq!(bus_stops(&with_stops(s.clone(), vec![plain.clone()]), &a_stop_each_way()), None);
        let sheltered = Stop { shelter: true, ..plain.clone() };
        assert!(bus_stops(&with_stops(s.clone(), vec![sheltered]), &a_stop_each_way()).is_some());
        let text = stops_words(&with_stops(s, vec![plain, stop(Side::Left, 20_000, StopKind::Bulb, false)]), &a_stop_each_way());
        assert!(text.starts_with("Stops with an extension, island or shelter: Curb extension (route 55, 4 buses") && !text.contains("24"), "{text}");
        assert_eq!(bus_stops(&sample(), &a_stop_each_way()), None, "no stops");
    }

    #[test]
    fn a_stop_the_editors_checks_refuse_is_left_out() {
        let claimed = |pieces: Vec<Segment>, stop: Stop| {
            let mut s = with_stops(sample(), vec![stop]);
            s.segments = pieces;
            bus_stops(&s, &a_stop_each_way()).is_some()
        };
        let bulb = stop(Side::Right, 20_000, StopKind::Bulb, false);
        let island = stop(Side::Right, 20_000, StopKind::Island, false);
        let shelter = stop(Side::Right, 20_000, StopKind::Curb, true);
        assert!(claimed(right_side(&FOR_A_BULB), bulb.clone()));
        assert!(claimed(right_side(&FOR_AN_ISLAND), island.clone()));
        assert!(claimed(right_side(&FOR_A_CURB_STOP), shelter.clone()));
        assert!(!claimed(right_side(&FOR_A_CURB_STOP), bulb.clone()), "no parking, or parking removed since");
        assert!(!claimed(right_side(&[("buffer", 2_500), ("sidewalk", 3_000)]), island), "no bike lane");
        assert!(!claimed(right_side(&FOR_A_BULB), shelter.clone()), "parking between the lane and the curb stop");
        assert!(!claimed(right_side(&[("sidewalk", 2_000)]), shelter), "no room for the shelter");
        assert!(!claimed(right_side(&[("parking", 2_500)]), Stop { shelter: true, ..bulb }), "nor on a narrow bulb");
    }

    #[test]
    fn a_stop_with_no_feed_stop_within_30_m_is_left_out() {
        let after = with_stops(sample(), vec![stop(Side::Right, 20_000, StopKind::Bulb, false)]);
        let at = |along_mm| with_feed_stops(two_routes().routes, vec![feed_stop(true, along_mm, &["24"])]);
        assert!(bus_stops(&after, &at(50_000)).is_some());
        assert_eq!(bus_stops(&after, &at(50_001)), None);
        assert_eq!(bus_stops(&after, &facts(two_routes().routes)), None, "no feed stops");
        let nearest = with_feed_stops(two_routes().routes, vec![feed_stop(true, 35_000, &["80"]), feed_stop(true, 18_000, &["24"])]);
        assert!(stops_words(&after, &nearest).contains("(route 24, 18 buses"), "the nearest");
        let mut unmeasured = after.clone();
        unmeasured.length_mm = None;
        assert_eq!(bus_stops(&unmeasured, &at(20_000)), None);
    }

    #[test]
    fn a_side_maps_to_its_direction_in_both_traffic_sides() {
        for (driving, forward_side, backward_side) in [(Side::Right, Side::Right, Side::Left), (Side::Left, Side::Left, Side::Right)] {
            let at = |side| with_stops(Street::sample(0, driving), vec![stop(side, 20_000, StopKind::Bulb, false)]);
            let text = stops_words(&at(forward_side), &a_stop_each_way());
            assert!(text.contains("(routes 24; 80,"), "{driving:?} {text}");
            let text = stops_words(&at(backward_side), &a_stop_each_way());
            assert!(text.contains("(route 55,"), "{driving:?} {text}");
        }
    }

    /// Sample Street 1 with every lane running forward.
    fn one_way() -> Street {
        let mut s = sample();
        s.segments.iter_mut().filter(|p| p.direction.is_some()).for_each(|p| p.direction = Some(0));
        s
    }

    #[test]
    fn a_one_way_street_claims_no_stop_on_the_side_no_lane_serves() {
        let there = with_feed_stops(two_routes().routes, vec![feed_stop(true, 20_000, &["24"])]);
        let at = |side| with_stops(one_way(), vec![stop(side, 20_000, StopKind::Bulb, false)]);
        assert!(stops_words(&at(Side::Right), &there).contains("(route 24, 18 buses"));
        assert_eq!(bus_stops(&at(Side::Left), &there), None);
        // nor does a two-way street's left stop take the feed's stop across it
        let left = with_stops(sample(), vec![stop(Side::Left, 20_000, StopKind::Bulb, false)]);
        assert_eq!(bus_stops(&left, &there), None);
    }

    #[test]
    fn a_stop_is_judged_on_every_stretch_it_is_on() {
        // two-way for the first half, one-way forward for the second
        let mut after = zoned(sample(), &[0, 50_000], 100_000);
        after.zones[1].segments = Some(one_way().segments);
        let there = a_stop_each_way();
        after.stops = vec![stop(Side::Left, 20_000, StopKind::Bulb, false)];
        assert!(stops_words(&after, &there).contains("(route 55,"));
        for middle in [50_000, 80_000] {
            after.stops = vec![stop(Side::Left, middle, StopKind::Bulb, false)];
            let near = with_feed_stops(there.routes.clone(), vec![feed_stop(false, middle, &["55"])]);
            assert_eq!(bus_stops(&after, &near), None, "{middle}");
        }
    }

    #[test]
    fn each_feeds_nearest_stop_gives_its_routes() {
        let other = PlaceRoute { agency: "RTL".to_string(), feed: Some("f-b".to_string()), ..route("90", &[(PEAK, 600)]) };
        let stops =
            vec![feed_stop(true, 21_000, &["24"]), feed_stop(true, 40_000, &["80"]), PlaceStop { feed: "f-b".to_string(), ..feed_stop(true, 45_000, &["90"]) }];
        let mut routes = two_routes().routes;
        routes.push(other);
        let there = StreetPlaceFacts { sources: vec![feed("f-a"), feed("f-b")], routes, stops };
        let after = with_stops(sample(), vec![stop(Side::Right, 20_000, StopKind::Bulb, false)]);
        let c = bus_stops(&after, &there).unwrap();
        assert!(en(&c.said).contains("(routes 24; 90, 24 buses per hour"), "{}", en(&c.said));
        assert_eq!(en(c.source.as_ref().unwrap()), "RTL; STM, schedule of 2026-12-21");
    }

    #[test]
    fn a_street_measured_from_its_last_end_is_matched() {
        let mut after = with_stops(sample(), vec![stop(Side::Right, 80_000, StopKind::Bulb, false)]);
        after.from_end = ZoneEnd::Last;
        let at = |along_mm| with_feed_stops(two_routes().routes, vec![feed_stop(true, along_mm, &["24"])]);
        assert!(bus_stops(&after, &at(20_000)).is_some());
        assert!(bus_stops(&after, &at(50_000)).is_some());
        assert_eq!(bus_stops(&after, &at(80_000)), None);
    }

    #[test]
    fn a_stops_routes_are_those_that_leave_its_way_and_a_figure_needs_every_timetable() {
        let after = with_stops(sample(), vec![stop(Side::Right, 20_000, StopKind::Bulb, false)]);
        let at = |routes, ids: &[&str]| with_feed_stops(routes, vec![feed_stop(true, 20_000, ids)]);
        let unscheduled = PlaceRoute { hourly: None, ..route("80", &[]) };
        let text = stops_words(&after, &at(vec![route("24", &[(PEAK, 600)]), unscheduled], &["24", "80"]));
        assert_eq!(text, "Stops with an extension, island or shelter: Curb extension (routes 24; 80): the bus stops in its lane.");
        let text = stops_words(&after, &at(vec![route("24", &[(PEAK, 33)])], &["24"]));
        assert!(text.contains("(route 24):"), "{text}");
        let idle = at(vec![route("24", &[]), route(" ", &[(PEAK, 600)])], &["24", " "]);
        assert_eq!(bus_stops(&after, &idle), None, "no departures, and no number");
        let other = PlaceRoute { feed: Some("f-b".to_string()), ..route("24", &[(PEAK, 600)]) };
        assert_eq!(bus_stops(&after, &at(vec![other], &["24"])), None, "another feed's route of the same id");
    }

    #[test]
    fn the_stops_claim_is_offered_with_the_transit_claims() {
        let before = sample();
        let after = with_stops(with_lane(0), vec![stop(Side::Right, 20_000, StopKind::Bulb, false)]);
        let view = |s: &Street| Editor::from_street(&before, s, 0).view();
        let offered = claims(&view(&before), &before, &view(&after), &after, Some(&a_stop_each_way()));
        let kinds: Vec<ClaimKind> = offered.iter().map(|c| c.key.kind).collect();
        assert_eq!(kinds[..2], [ClaimKind::BusLane, ClaimKind::BusStops]);
    }
}
