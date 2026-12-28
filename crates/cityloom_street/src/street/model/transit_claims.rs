//! What a street's design gives the buses that run along it (CLM-145), as claims: data only, like `claims`, with the
//! figures of the facts handed in.

use cityloom_streetsmodel::street::window_mask;

use crate::shared::catalogue::kind_index;
use crate::shared::claims::{Claim, ClaimKey, ClaimKind, judged, listed, source_line};
use crate::shared::place_facts::{Period, PlaceRoute, StreetPlaceFacts};
use crate::street::model::{Arg, SLOT_MIN, Said, Segment, Street};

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
        periods = [operating(*week), operating(*week)];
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
    let feeds: Vec<&str> = routes.iter().filter_map(|(r, ..)| r.feed.as_deref()).collect();
    let agencies: Vec<String> = routes.iter().filter(|(r, ..)| r.feed.is_some()).map(|(r, ..)| r.agency.clone()).collect();
    let sources: Vec<_> = facts.sources.iter().filter(|s| feeds.contains(&s.feed.as_str())).cloned().collect();
    let mut claim = judged(ClaimKey::of(ClaimKind::BusLane), said, Vec::new(), &[]);
    claim.source = Some(source_line(&agencies, &sources));
    Some(claim)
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
    use crate::shared::place_facts::FeedDate;
    use crate::shared::testing::{en, fr};
    use crate::street::model::claims::claims;
    use crate::street::model::{Editor, Speed, StreetExt, Variant, zoned};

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
}
