use std::sync::Arc;

use cityloom_streetsmodel::{
    Control, Direction, Edge, Frame, Junction, Lane, LaneKind, Network, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone,
};
use cityloom_transitmodel::{
    Agency, BusRoute, BusRoutes, BusUse, Headway, OsmPassage, OsmRoute, Passage, Period, Route, SampledDates, Season, ServiceDay, ServicePattern, Stop,
    StreetFacts, TransitNetwork, TravelTime, Trip, TurnKind, UnitFacts, Weekly,
};
use time::macros::date;

use super::*;

const FRAME: Frame = Frame { south: 45.5, west: -73.6, north: 45.52, east: -73.57 };
const WEST: i64 = 101;
const EAST: i64 = 102;
const NORTH: i64 = 103;
const SOUTH: i64 = 104;
/// The OpenStreetMap node of the junction in the middle.
const MIDDLE: i64 = 500;

fn lat_lon((x, y): (f64, f64)) -> (f64, f64) {
    let [lon, lat] = FRAME.lon_lat(x, y);
    (lat, lon)
}

/// Four two-way streets of about 200 m that meet at (200, 200); the western one stops 10 m short of the junction.
fn plus() -> Network {
    let road = |id: u32, from: u32, to: u32, way: i64, points: [(f64, f64); 2]| {
        let lane = Lane {
            kind: LaneKind::Driving,
            direction: Direction::Both,
            width_m: 3.0,
            buffer_type: None,
            windows: vec![],
            ways: vec![],
            tracks: vec![],
            shape: vec![],
        };
        Road {
            edge: Edge { id: RoadId(id), from: NodeId(from), to: NodeId(to) },
            provenance: Provenance::of_ways([WayRef::new(way)]),
            against: Vec::new(),
            name: format!("Rue {id}"),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(vec![lane])],
            points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        }
    };
    let junction = |id: u32, (x, y): (f64, f64)| Junction {
        id: NodeId(id),
        provenance: Provenance::of_nodes([NodeRef::new(i64::from(id) * 100)]),
        position: Point::new(x, y),
        junction: id == 5,
        control: Control::None,
    };
    Network {
        junctions: vec![
            junction(1, (0.0, 200.0)),
            junction(2, (400.0, 200.0)),
            junction(3, (200.0, 400.0)),
            junction(4, (200.0, 0.0)),
            junction(5, (200.0, 200.0)),
        ],
        roads: vec![
            road(1, 1, 5, WEST, [(0.0, 200.0), (190.0, 200.0)]),
            road(2, 5, 2, EAST, [(200.0, 200.0), (400.0, 200.0)]),
            road(3, 5, 3, NORTH, [(200.0, 200.0), (200.0, 400.0)]),
            road(4, 5, 4, SOUTH, [(200.0, 200.0), (200.0, 0.0)]),
        ],
        ..Network::default()
    }
}

const STOPS: [(&str, (f64, f64)); 4] = [("a", (0.0, 200.0)), ("b", (200.0, 200.0)), ("c", (400.0, 200.0)), ("n", (200.0, 400.0))];
const EASTBOUND: &[(f64, f64)] = &[(0.0, 200.0), (400.0, 200.0)];
const WESTBOUND: &[(f64, f64)] = &[(400.0, 200.0), (0.0, 200.0)];

fn at(hours: u32, minutes: u32) -> u32 {
    hours * 3600 + minutes * 60
}

/// A trip: its start and, for each stop, the seconds after the start at which it is called.
type Run<'a> = (u32, &'a [Option<i32>]);

const EVERY_MINUTE: &[Option<i32>] = &[Some(0), Some(60), Some(120)];

/// A pattern of route 10 on a weekday service, with the departures its trips make.
fn pattern(id: &str, shape: &[(f64, f64)], stops: &[&str], runs: &[Run]) -> ServicePattern {
    let timings = runs.iter().map(|(_, calls)| calls.iter().map(|call| call.map(|t| (t, t))).collect()).collect();
    let trips = runs.iter().enumerate().map(|(i, &(start, _))| Trip { id: format!("{id}-{i}"), start, timing: i as u32, headways: Vec::new() }).collect();
    let departures = std::array::from_fn(|p| {
        let period = Period::ALL[p];
        let (from, to) = period.window_secs();
        if p < 4 { runs.iter().filter(|(start, _)| (from..to).contains(start)).count() as u32 } else { 0 }
    });
    let weekly = Weekly { days: [true, true, true, true, true, false, false], start: date!(2026 - 01 - 01), end: date!(2026 - 12 - 31) };
    ServicePattern {
        id: id.into(),
        direction: 0,
        stops: stops.iter().map(|&s| s.into()).collect(),
        shape: shape.iter().map(|&p| lat_lon(p)).collect(),
        departures: vec![departures],
        timings,
        service_days: vec![ServiceDay { service_id: "wk".into(), weekly: Some(weekly), added: Arc::from([]), removed: Arc::from([]), trips }],
    }
}

fn schedule(feed: &str, patterns: Vec<ServicePattern>) -> Schedule {
    let stops = STOPS
        .iter()
        .map(|&(id, p)| {
            let (lat, lon) = lat_lon(p);
            Stop { id: id.into(), name: format!("Stop {id}"), lat, lon }
        })
        .collect();
    let dates = SampledDates { weekday: Some(date!(2026 - 01 - 07)), saturday: None, sunday: None };
    Schedule {
        feed: feed.into(),
        version: "v1".into(),
        fetched: date!(2026 - 01 - 05),
        network: TransitNetwork {
            feeds: Vec::new(),
            agencies: vec![Agency { id: "ag".into(), name: "Agency".into() }],
            routes: vec![Route { id: "10".into(), agency_id: "ag".into(), short_name: "10".into(), long_name: "Ten".into(), route_type: 3, patterns }],
            stops,
            seasons: vec![Season { start: date!(2026 - 01 - 01), end: date!(2026 - 06 - 30), dates }],
        },
    }
}

fn both_ways() -> Vec<ServicePattern> {
    vec![
        pattern("10:0:0", EASTBOUND, &["a", "b", "c"], &[(at(7, 0), EVERY_MINUTE), (at(7, 30), EVERY_MINUTE), (at(10, 0), EVERY_MINUTE)]),
        pattern("10:1:0", WESTBOUND, &["c", "b", "a"], &[(at(7, 0), EVERY_MINUTE)]),
    ]
}

fn facts_of(core: Option<Frame>, bus_routes: &BusRoutes, schedules: &[Schedule]) -> UnitFacts {
    let network = plus();
    unit_facts(&Unit { network: &network, bus_routes, frame: FRAME, core }, schedules)
}

fn facts(patterns: Vec<ServicePattern>) -> UnitFacts {
    facts_of(None, &BusRoutes::default(), &[schedule("f-one", patterns)])
}

fn street(facts: &UnitFacts, way: i64) -> &StreetFacts {
    facts.streets.iter().find(|s| s.ways == [way]).unwrap_or_else(|| panic!("no street of way {way}: {:?}", facts.streets))
}

fn ways(facts: &UnitFacts) -> Vec<i64> {
    facts.streets.iter().flat_map(|s| s.ways.clone()).collect()
}

/// Departures in the morning peak and midday of the one season.
fn counts(morning: u32, midday: u32) -> Option<Vec<[u32; 6]>> {
    Some(vec![[morning, midday, 0, 0, 0, 0]])
}

fn travel(facts: &UnitFacts, way: i64, forward: bool) -> Option<[Option<u32>; 6]> {
    street(facts, way).travel.iter().find(|t: &&TravelTime| t.forward == forward).map(|t| t.seconds)
}

#[test]
fn a_route_is_counted_on_each_street_it_runs_each_way() {
    let facts = facts(both_ways());
    assert_eq!(ways(&facts), [WEST, EAST]);
    for way in [WEST, EAST] {
        let [route] = &street(&facts, way).routes[..] else { panic!("one route") };
        assert_eq!((route.source, &*route.id, &*route.short_name, &*route.long_name, &*route.agency), (0, "10", "10", "Ten", "Agency"));
        assert_eq!((&route.forward, &route.backward), (&counts(2, 1), &counts(1, 0)), "way {way}");
    }
    let [source] = &facts.sources[..] else { panic!("one source") };
    assert_eq!((&*source.feed, &*source.version, &*source.fetched), ("f-one", "v1", "2026-01-05"));
    assert_eq!(source.agencies, ["Agency"]);
    assert_eq!((&*source.seasons[0].start, &*source.seasons[0].end), ("2026-01-01", "2026-06-30"));
    assert_eq!(street(&facts, EAST).line, [FRAME.lon_lat(200.0, 200.0), FRAME.lon_lat(400.0, 200.0)].map(|p| p.map(|v| (v * 1e5).round() / 1e5)));
}

#[test]
fn buses_per_period_sum_the_patterns_of_a_route() {
    let mut patterns = both_ways();
    patterns.push(pattern("10:0:1", &[(0.0, 200.0), (200.0, 200.0)], &["a", "b"], &[(at(8, 0), &[Some(0), Some(60)])]));
    let facts = facts(patterns);
    assert_eq!(street(&facts, WEST).routes[0].forward, counts(3, 1));
    assert_eq!(street(&facts, EAST).routes[0].forward, counts(2, 1));
}

/// Two patterns of a route on the western street, which is run from x = 0 to 190: one ends at `ends`, with two
/// departures in the morning peak and one at midday, and one starts at `starts`, with one and three.
fn short_workings(ends: f64, starts: f64) -> Option<Vec<[u32; 6]>> {
    let arriving = [(at(7, 0), EVERY_MINUTE), (at(7, 30), EVERY_MINUTE), (at(10, 0), EVERY_MINUTE)];
    let leaving = [(at(7, 15), EVERY_MINUTE), (at(10, 15), EVERY_MINUTE), (at(11, 0), EVERY_MINUTE), (at(12, 0), EVERY_MINUTE)];
    let facts = facts(vec![
        pattern("10:0:0", &[(0.0, 200.0), (ends, 200.0)], &["a"], &arriving),
        pattern("10:0:1", &[(starts, 200.0), (400.0, 200.0)], &["c"], &leaving),
    ]);
    street(&facts, WEST).routes[0].forward.clone()
}

#[test]
fn a_street_where_one_pattern_ends_and_another_starts_counts_what_passes_a_point_of_it() {
    // each period by the busier of the two, which no bus of the other goes past
    assert_eq!(short_workings(60.0, 130.0), counts(2, 3));
    // meeting at a stop, their lines a few metres over each other
    assert_eq!(short_workings(100.0, 96.0), counts(2, 3));
}

#[test]
fn patterns_that_share_part_of_a_street_are_summed_there() {
    assert_eq!(short_workings(120.0, 70.0), counts(3, 4));
}

#[test]
fn a_pattern_that_only_reaches_into_a_street_is_counted_on_it() {
    let facts = facts(vec![pattern("10:0:0", &[(400.0, 200.0), (182.0, 200.0)], &["c"], &[(at(7, 0), EVERY_MINUTE)])]);
    assert_eq!(street(&facts, WEST).routes[0].backward, counts(1, 0));
}

/// The western street's departures eastward.
fn on_the_west(patterns: Vec<ServicePattern>) -> Option<Vec<[u32; 6]>> {
    street(&facts(patterns), WEST).routes[0].forward.clone()
}

#[test]
fn a_part_shorter_than_what_only_meets_is_still_counted() {
    let once = [(at(7, 0), EVERY_MINUTE)];
    let short = || pattern("10:0:0", &[(50.0, 200.0), (56.0, 200.0)], &["a"], &once);
    assert_eq!(on_the_west(vec![short()]), counts(1, 0));
    // and summed with what runs past its middle
    assert_eq!(on_the_west(vec![short(), pattern("10:0:1", EASTBOUND, &["a", "c"], &once)]), counts(2, 0));
}

#[test]
fn a_pattern_that_runs_part_of_a_street_twice_is_counted_there_once() {
    // east to 100 m, back to 50 m, and east again
    let shape = [(0.0, 200.0), (100.0, 200.0), (50.0, 200.0), (400.0, 200.0)];
    assert_eq!(on_the_west(vec![pattern("10:0:0", &shape, &["a", "c"], &[(at(7, 0), EVERY_MINUTE)])]), counts(1, 0));
}

#[test]
fn each_season_takes_its_own_busiest_point() {
    // two short workings that do not meet, the one that arrives busier in the first season and the other in the second
    let working = |id: &str, shape: &[(f64, f64)], morning: [u32; 2]| {
        let mut p = pattern(id, shape, &["a"], &[(at(7, 0), EVERY_MINUTE)]);
        p.departures = morning.map(|n| [n, 0, 0, 0, 0, 0]).to_vec();
        p
    };
    let mut two =
        schedule("f-one", vec![working("10:0:0", &[(0.0, 200.0), (60.0, 200.0)], [5, 1]), working("10:0:1", &[(130.0, 200.0), (400.0, 200.0)], [2, 7])]);
    let season = two.network.seasons[0];
    two.network.seasons.push(season);
    let facts = facts_of(None, &BusRoutes::default(), &[two]);
    assert_eq!(street(&facts, WEST).routes[0].forward, Some(vec![[5, 0, 0, 0, 0, 0], [7, 0, 0, 0, 0, 0]]));
}

#[test]
fn travel_time_interpolates_between_timed_stops() {
    let facts_ = facts(both_ways());
    // 190 m of the 200 m that take a minute
    let morning_and_midday = |seconds| Some([Some(seconds), Some(seconds), None, None, None, None]);
    assert_eq!(travel(&facts_, WEST, true), morning_and_midday(57));
    assert_eq!(travel(&facts_, EAST, true), morning_and_midday(60));
    assert_eq!(travel(&facts_, WEST, false), Some([Some(57), None, None, None, None, None]));
    // the middle stop is untimed: the whole 400 m takes two minutes; and of four trips the lower middle one counts
    let slow = |t: i32| -> Vec<Option<i32>> { vec![Some(0), None, Some(t)] };
    let (a, b, c, d) = (slow(240), slow(80), slow(160), slow(120));
    let trips: &[Run] = &[(at(7, 0), &a), (at(7, 10), &b), (at(7, 20), &c), (at(7, 30), &d)];
    let facts_ = facts(vec![pattern("10:0:0", EASTBOUND, &["a", "b", "c"], trips)]);
    assert_eq!(travel(&facts_, EAST, true), Some([Some(60), None, None, None, None, None]));
}

#[test]
fn a_trip_without_a_timed_stop_beyond_the_street_gives_it_no_travel_time() {
    let facts = facts(vec![pattern("10:0:0", EASTBOUND, &["a", "b", "c"], &[(at(7, 0), &[Some(0), Some(60), None])])]);
    assert!(travel(&facts, WEST, true).is_some());
    assert_eq!(travel(&facts, EAST, true), None);
}

#[test]
fn an_untimed_feed_has_no_travel_time() {
    let facts = facts(vec![pattern("10:0:0", EASTBOUND, &["a", "b", "c"], &[(at(7, 0), &[None, None, None])])]);
    assert_eq!(street(&facts, WEST).routes[0].forward, counts(1, 0));
    assert!(street(&facts, WEST).travel.is_empty() && street(&facts, EAST).travel.is_empty());
}

#[test]
fn a_headway_trip_is_expanded() {
    let slow: &[Option<i32>] = &[Some(0), Some(120), Some(240)];
    let mut pattern = pattern("10:0:0", EASTBOUND, &["a", "b", "c"], &[(at(0, 0), EVERY_MINUTE), (at(7, 0), slow)]);
    // six departures from 6:00, though the template leaves at midnight
    pattern.service_days[0].trips[0].headways = vec![Headway { start: at(6, 0), end: at(7, 0), every: 600 }];
    pattern.departures = vec![[7, 0, 0, 0, 0, 0]];
    let facts = facts(vec![pattern]);
    assert_eq!(travel(&facts, EAST, true), Some([Some(60), None, None, None, None, None]));
}

#[test]
fn a_trip_past_midnight_is_in_no_morning_period() {
    let facts = facts(vec![pattern("10:0:0", EASTBOUND, &["a", "b", "c"], &[(at(31, 0), EVERY_MINUTE)])]);
    assert_eq!(street(&facts, EAST).routes[0].forward, counts(0, 0));
    assert!(street(&facts, EAST).travel.is_empty());
}

#[test]
fn a_service_removed_on_the_sampled_date_gives_no_travel_time() {
    let mut pattern = pattern("10:0:0", EASTBOUND, &["a", "b", "c"], &[(at(7, 0), EVERY_MINUTE)]);
    pattern.service_days[0].removed = Arc::from([date!(2026 - 01 - 07)]);
    assert!(street(&facts(vec![pattern.clone()]), EAST).travel.is_empty());
    pattern.service_days[0].weekly = None;
    pattern.service_days[0].removed = Arc::from([]);
    pattern.service_days[0].added = Arc::from([date!(2026 - 01 - 07)]);
    assert!(travel(&facts(vec![pattern]), EAST, true).is_some());
}

#[test]
fn a_loop_over_one_street_counts_once() {
    let shape = [(0.0, 200.0), (400.0, 200.0), (0.0, 200.0), (400.0, 200.0)];
    let facts = facts(vec![pattern("10:0:0", &shape, &["a", "c", "a", "c"], &[(at(7, 0), &[Some(0), Some(120), Some(240), Some(360)])])]);
    for way in [WEST, EAST] {
        assert_eq!((&street(&facts, way).routes[0].forward, &street(&facts, way).routes[0].backward), (&counts(1, 0), &counts(1, 0)));
        assert_eq!(street(&facts, way).travel.len(), 2, "one each way");
    }
    assert_eq!(travel(&facts, EAST, true), Some([Some(60), None, None, None, None, None]));
    assert_eq!(travel(&facts, EAST, false), Some([Some(60), None, None, None, None, None]));
}

#[test]
fn a_shape_leaving_the_unit_still_matches() {
    // 3 km of shape and stops far outside, around 400 m of network
    let shape = [(-1300.0, 200.0), (1700.0, 200.0)];
    let mut patterns = vec![pattern("10:0:0", &shape, &["w", "e"], &[(at(7, 0), &[Some(0), Some(600)])])];
    patterns[0].stops = vec!["w".into(), "x".into()];
    let mut schedule = schedule("f-one", patterns);
    for (id, x) in [("w", -1300.0), ("x", 1700.0)] {
        let (lat, lon) = lat_lon((x, 200.0));
        schedule.network.stops.push(Stop { id: id.into(), name: id.into(), lat, lon });
    }
    schedule.network.stops.sort_by(|a, b| a.id.cmp(&b.id));
    let facts = facts_of(None, &BusRoutes::default(), &[schedule]);
    assert_eq!(ways(&facts), [WEST, EAST]);
    assert_eq!(street(&facts, EAST).routes[0].forward, counts(1, 0));
    assert_eq!(travel(&facts, EAST, true), Some([Some(40), None, None, None, None, None]));
}

#[test]
fn a_shape_beside_the_outermost_street_still_matches() {
    // one street, so the bounds of its points have no height
    let mut network = plus();
    network.roads.truncate(1);
    let schedules = [schedule("f-one", vec![pattern("10:0:0", &[(0.0, 195.0), (190.0, 195.0)], &[], &[(at(7, 0), &[])])])];
    let bus_routes = BusRoutes::default();
    let facts = unit_facts(&Unit { network: &network, bus_routes: &bus_routes, frame: FRAME, core: None }, &schedules);
    assert_eq!(ways(&facts), [WEST]);
}

#[test]
fn a_street_at_a_seam_is_stored_by_one_unit() {
    let mut patterns = both_ways();
    patterns.push(pattern("10:0:1", &[(200.0, 0.0), (200.0, 400.0)], &[], &[(at(7, 0), &[])]));
    let schedules = [schedule("f-one", patterns)];
    // the seam runs along the north and south streets
    let seam = FRAME.lon_lat(200.0, 0.0)[0];
    let half = |west: f64, east: f64| Some(Frame { south: FRAME.south, west, north: FRAME.north, east });
    let left = facts_of(half(FRAME.west, seam), &BusRoutes::default(), &schedules);
    let right = facts_of(half(seam, FRAME.east), &BusRoutes::default(), &schedules);
    assert_eq!(ways(&left), [WEST]);
    assert_eq!(ways(&right), [EAST, NORTH, SOUTH]);
    assert!(left.junctions.is_empty() && right.junctions.iter().any(|j| j.node == MIDDLE));
}

#[test]
fn a_junction_keeps_the_turn() {
    let left = pattern("10:0:0", &[(0.0, 200.0), (200.0, 200.0), (200.0, 400.0)], &["a", "n"], &[(at(7, 0), &[Some(0), Some(60)])]);
    let mut again = left.clone();
    again.id = "10:0:1".into();
    let facts = facts(vec![left, again]);
    let [junction] = &facts.junctions[..] else { panic!("one junction: {:?}", facts.junctions) };
    assert_eq!(junction.node, MIDDLE);
    let turn = Passage {
        source: 0,
        route: "10".into(),
        from_ways: vec![WEST],
        to_ways: vec![NORTH],
        turn: TurnKind::Left,
        from_forward: true,
        to_forward: true,
        departures: vec![[2, 0, 0, 0, 0, 0]],
    };
    assert_eq!(junction.routes, [turn]);
}

/// The passage from the street of way `from` to that of way `to`.
fn passage(facts: &UnitFacts, from: i64, to: i64) -> Vec<&Passage> {
    facts.junctions.iter().flat_map(|j| &j.routes).filter(|p| p.from_ways == [from] && p.to_ways == [to]).collect()
}

/// A pattern of route 10 along `shape` with `departures` in the morning peak.
fn leaving(id: &str, shape: &[(f64, f64)], departures: u32) -> ServicePattern {
    let runs: Vec<Run> = (0..departures).map(|i| (at(7, 10 * i), EVERY_MINUTE)).collect();
    pattern(id, shape, &[], &runs)
}

#[test]
fn a_passage_counts_the_departures_of_every_pattern_through_it() {
    let turning = [(0.0, 200.0), (200.0, 200.0), (200.0, 400.0)];
    let facts = facts(vec![leaving("10:0:0", &turning, 4), leaving("10:0:1", &turning, 2)]);
    let [turn] = passage(&facts, WEST, NORTH)[..] else { panic!("one passage: {:?}", facts.junctions) };
    assert_eq!(turn.departures, [[6, 0, 0, 0, 0, 0]]);
}

#[test]
fn a_pattern_passing_twice_counts_once() {
    let shape = [(0.0, 200.0), (400.0, 200.0), (0.0, 200.0), (400.0, 200.0)];
    let facts = facts(vec![leaving("10:0:0", &shape, 3)]);
    let [through] = passage(&facts, WEST, EAST)[..] else { panic!("one passage: {:?}", facts.junctions) };
    assert_eq!(through.departures, [[3, 0, 0, 0, 0, 0]]);
}

#[test]
fn straight_through_each_way_is_two_passages() {
    // one way runs through the junction, so both directions name it on both sides
    let mut network = plus();
    network.roads[1].provenance = Provenance::of_ways([WayRef::new(WEST)]);
    let schedules = [schedule("f-one", vec![leaving("10:0:0", EASTBOUND, 4), leaving("10:1:0", WESTBOUND, 2)])];
    let bus_routes = BusRoutes::default();
    let facts = unit_facts(&Unit { network: &network, bus_routes: &bus_routes, frame: FRAME, core: None }, &schedules);
    let found: Vec<(bool, bool, u32)> = passage(&facts, WEST, WEST).iter().map(|p| (p.from_forward, p.to_forward, p.departures[0][0])).collect();
    assert_eq!(found, [(false, false, 2), (true, true, 4)]);
}

#[test]
fn stops_alone_match_a_pattern_without_shape() {
    let facts = facts(vec![
        pattern("10:0:0", &[], &["a", "c"], &[(at(7, 0), &[Some(0), Some(120)])]),
        pattern("10:1:0", &[], &["c", "a"], &[(at(7, 0), &[Some(0), Some(120)])]),
    ]);
    assert_eq!(ways(&facts), [WEST, EAST]);
    let served = |way| street(&facts, way).stops.iter().map(|s| (s.source, s.id.clone(), s.name.clone(), s.forward)).collect::<Vec<_>>();
    let a = |forward| (0, "a".to_owned(), "Stop a".to_owned(), forward);
    let c = |forward| (0, "c".to_owned(), "Stop c".to_owned(), forward);
    assert_eq!(served(WEST), [a(false), a(true)]);
    assert_eq!(served(EAST), [c(false), c(true)]);
    assert_eq!(travel(&facts, EAST, true), Some([Some(60), None, None, None, None, None]));
}

#[test]
fn a_stop_of_a_pattern_that_runs_a_street_both_ways_gets_the_way_of_its_side() {
    // right-hand traffic: the stop south of the street is served eastbound, the one north of it westbound
    let shape = [(0.0, 200.0), (400.0, 200.0), (0.0, 200.0)];
    let mut schedule = schedule("f-one", vec![pattern("10:0:0", &shape, &["e", "w"], &[(at(7, 0), &[Some(0), Some(60)])])]);
    for (id, y) in [("e", 195.0), ("w", 205.0)] {
        let (lat, lon) = lat_lon((300.0, y));
        schedule.network.stops.push(Stop { id: id.into(), name: id.into(), lat, lon });
    }
    schedule.network.stops.sort_by(|a, b| a.id.cmp(&b.id));
    let facts = facts_of(None, &BusRoutes::default(), &[schedule]);
    let served: Vec<(&str, bool)> = street(&facts, EAST).stops.iter().map(|s| (s.id.as_str(), s.forward)).collect();
    assert_eq!(served, [("e", true), ("w", false)]);
}

#[test]
fn a_stop_has_its_position_and_the_routes_that_serve_it_each_way() {
    let calls: &[Option<i32>] = &[Some(0), Some(120)];
    let mut schedule = schedule("f-one", vec![pattern("10:0:0", EASTBOUND, &["a", "e"], &[(at(7, 0), calls)])]);
    let (lat, lon) = lat_lon((300.0, 195.0));
    schedule.network.stops.push(Stop { id: "e".into(), name: "Stop e".into(), lat, lon });
    schedule.network.stops.sort_by(|a, b| a.id.cmp(&b.id));
    // route 2 calls there too, by two patterns, and only it runs westward, past a stop of its own
    let second = vec![pattern("2:0:0", EASTBOUND, &["a", "e"], &[(at(7, 0), calls)]), pattern("2:0:1", EASTBOUND, &["b", "e"], &[(at(8, 0), calls)])];
    let route = Route { id: "2".into(), patterns: second, short_name: "2".into(), ..schedule.network.routes[0].clone() };
    schedule.network.routes.push(route);
    schedule.network.routes.sort_by(|a, b| a.id.cmp(&b.id));
    let facts = facts_of(None, &BusRoutes::default(), &[schedule]);
    let stop = street(&facts, EAST).stops.iter().find(|s| s.id == "e").expect("the stop is on the eastern street");
    let five = |v: f64| (v * 1e5).round() / 1e5;
    assert_eq!((stop.lon, stop.lat, stop.forward), (five(lon), five(lat), true));
    assert_eq!(stop.routes, ["10", "2"]);
}

fn openstreetmap() -> BusRoutes {
    let route = |id, reference: Option<&str>| BusRoute {
        id,
        reference: reference.map(str::to_owned),
        name: reference.map(|r| format!("Bus {r}")),
        operator: None,
        destination: None,
        missing: 0,
        gaps: 0,
    };
    let used = |route, travel| BusUse { route, travel };
    BusRoutes {
        routes: vec![route(1, Some("7")), route(2, Some("7")), route(3, None)],
        roads: [(RoadId(2), vec![used(1, Some(Direction::Forward))]), (RoadId(3), vec![used(1, Some(Direction::Backward)), used(3, None)])].into(),
        junctions: [(NodeId(5), vec![1, 2, 3])].into(),
    }
}

fn osm(id: i64, reference: &str, name: &str, forward: bool, backward: bool) -> OsmRoute {
    OsmRoute { id, reference: reference.into(), name: name.into(), operator: String::new(), forward, backward }
}

#[test]
fn a_street_without_a_feed_gets_openstreetmaps_routes() {
    let facts = facts_of(None, &openstreetmap(), &[]);
    assert!(facts.sources.is_empty());
    assert_eq!(ways(&facts), [EAST, NORTH]);
    assert_eq!(street(&facts, EAST).osm, [osm(1, "7", "Bus 7", true, false)]);
    assert_eq!(street(&facts, NORTH).osm, [osm(1, "7", "Bus 7", false, true), osm(3, "", "", true, true)]);
    let [junction] = &facts.junctions[..] else { panic!("one junction") };
    let passed = |id, reference: &str| OsmPassage { id, reference: reference.into() };
    assert_eq!((junction.node, &junction.osm), (MIDDLE, &vec![passed(1, "7"), passed(2, "7"), passed(3, "")]));
}

#[test]
fn a_feed_street_gets_no_openstreetmap_routes() {
    let facts = facts_of(None, &openstreetmap(), &[schedule("f-one", both_ways())]);
    assert!(street(&facts, EAST).osm.is_empty());
    assert_eq!(street(&facts, NORTH).osm.len(), 2);
    let [junction] = &facts.junctions[..] else { panic!("one junction") };
    assert!(!junction.routes.is_empty() && junction.osm.is_empty());
}

#[test]
fn a_road_without_an_openstreetmap_way_is_left_out() {
    let mut network = plus();
    network.roads[1].provenance.clear();
    let schedules = [schedule("f-one", both_ways())];
    let bus_routes = BusRoutes::default();
    let facts = unit_facts(&Unit { network: &network, bus_routes: &bus_routes, frame: FRAME, core: None }, &schedules);
    assert_eq!(ways(&facts), [WEST]);
}

#[test]
fn a_feed_that_reaches_nothing_is_no_source() {
    let far = schedule("f-far", vec![pattern("10:0:0", &[(5000.0, 200.0), (6000.0, 200.0)], &[], &[(at(7, 0), &[])])]);
    let facts = facts_of(None, &BusRoutes::default(), &[far, schedule("f-one", both_ways())]);
    assert_eq!(facts.sources.iter().map(|s| &*s.feed).collect::<Vec<_>>(), ["f-one"]);
    assert_eq!(street(&facts, EAST).routes[0].source, 0);
}

#[test]
fn the_same_input_gives_the_same_facts() {
    let schedules = [schedule("f-one", both_ways()), schedule("f-two", both_ways())];
    let turned = [schedules[1].clone(), schedules[0].clone()];
    let json = |schedules: &[Schedule]| serde_json::to_string(&facts_of(None, &openstreetmap(), schedules)).expect("facts serialise");
    assert_eq!(json(&schedules), json(&turned));
    assert_eq!(facts_of(None, &openstreetmap(), &schedules).sources.len(), 2);
}

#[test]
fn each_season_and_kind_of_day_is_counted_apart() {
    let mut schedule = schedule("f-one", vec![pattern("10:0:0", EASTBOUND, &["a", "b", "c"], &[(at(8, 0), EVERY_MINUTE)])]);
    // the second season runs on Saturdays only
    let dates = SampledDates { weekday: None, saturday: Some(date!(2026 - 07 - 11)), sunday: None };
    schedule.network.seasons.push(Season { start: date!(2026 - 07 - 01), end: date!(2026 - 12 - 31), dates });
    let pattern = &mut schedule.network.routes[0].patterns[0];
    pattern.departures = vec![[1, 0, 0, 0, 0, 0], [0, 0, 0, 0, 1, 0]];
    pattern.service_days[0].weekly.as_mut().expect("a weekly service").days = [true; 7];
    let facts = facts_of(None, &BusRoutes::default(), &[schedule]);
    let east = street(&facts, EAST);
    assert_eq!(east.routes[0].forward, Some(vec![[1, 0, 0, 0, 0, 0], [0, 0, 0, 0, 1, 0]]));
    let seen: Vec<(u32, [Option<u32>; 6])> = east.travel.iter().map(|t| (t.season, t.seconds)).collect();
    assert_eq!(seen, [(0, [Some(60), None, None, None, None, None]), (1, [None, None, None, None, Some(60), None])]);
}

#[test]
fn a_junction_keeps_each_kind_of_turn() {
    let to = |id: &str, end: (f64, f64)| pattern(id, &[(0.0, 200.0), (200.0, 200.0), end], &[], &[(at(7, 0), &[])]);
    let facts = facts(vec![to("10:0:0", (200.0, 0.0)), to("10:0:1", (400.0, 200.0)), to("10:0:2", (0.0, 200.0))]);
    let [junction] = &facts.junctions[..] else { panic!("one junction: {:?}", facts.junctions) };
    let turns: Vec<(&[i64], TurnKind)> = junction.routes.iter().map(|p| (p.to_ways.as_slice(), p.turn.clone())).collect();
    assert_eq!(turns, [([WEST].as_slice(), TurnKind::UTurn), ([EAST].as_slice(), TurnKind::Straight), ([SOUTH].as_slice(), TurnKind::Right)]);
}

#[test]
fn a_shape_that_leaves_the_unit_and_returns_counts_once() {
    let shape = [(0.0, 200.0), (400.0, 200.0), (900.0, 200.0), (900.0, 900.0), (0.0, 900.0), (0.0, 200.0), (400.0, 200.0)];
    let facts = facts(vec![pattern("10:0:0", &shape, &[], &[(at(7, 0), &[])])]);
    assert_eq!(street(&facts, EAST).routes[0].forward, counts(1, 0));
    assert_eq!(street(&facts, EAST).routes[0].backward, None);
}

#[test]
fn a_wait_at_a_stop_counts_for_neither_street_beside_it() {
    let mut pattern = pattern("10:0:0", EASTBOUND, &["a", "b", "c"], &[(at(7, 0), EVERY_MINUTE)]);
    // half a minute at the middle stop
    pattern.timings[0] = vec![Some((0, 0)), Some((60, 90)), Some((150, 150))];
    let facts = facts(vec![pattern]);
    assert_eq!(travel(&facts, WEST, true).and_then(|t| t[0]), Some(57));
    assert_eq!(travel(&facts, EAST, true).and_then(|t| t[0]), Some(60));
}

#[test]
fn the_median_is_over_the_trips_of_all_patterns() {
    let slow: &[Option<i32>] = &[Some(0), Some(120), Some(240)];
    let facts = facts(vec![
        pattern("10:0:0", EASTBOUND, &["a", "b", "c"], &[(at(7, 0), EVERY_MINUTE)]),
        pattern("10:0:1", EASTBOUND, &["a", "b", "c"], &[(at(7, 10), slow), (at(7, 20), slow), (at(7, 30), slow)]),
    ]);
    assert_eq!(travel(&facts, EAST, true).and_then(|t| t[0]), Some(120));
}

#[test]
fn a_shape_ending_well_short_of_a_street_end_does_not_time_it() {
    let timed = |end: f64| {
        let calls: &[Option<i32>] = &[Some(0), Some(60), Some(120)];
        let facts = facts(vec![pattern("10:0:0", &[(0.0, 200.0), (end, 200.0)], &["a", "b", "c"], &[(at(7, 0), calls)])]);
        travel(&facts, EAST, true).is_some()
    };
    assert!(timed(395.0));
    assert!(!timed(385.0));
}

#[test]
fn a_two_point_shape_across_a_box_wider_than_its_streets_still_matches() {
    // a street far to the west and one far to the east, so that the box cuts the shape far from any street
    let mut network = plus();
    for (id, from, to) in [(5, -150.0, -100.0), (6, 500.0, 550.0)] {
        let mut road = network.roads[0].clone();
        road.edge = Edge { id: RoadId(id), from: NodeId(10 * id), to: NodeId(10 * id + 1) };
        road.provenance = Provenance::of_ways([WayRef::new(i64::from(id) * 1000)]);
        road.points = vec![Point::new(from, 400.0), Point::new(to, 400.0)];
        network.roads.push(road);
    }
    let shape = [(-1000.0, 200.0), (1000.0, 200.0)];
    let schedules = [schedule("f-one", vec![pattern("10:0:0", &shape, &[], &[(at(7, 0), &[])])])];
    let bus_routes = BusRoutes::default();
    let facts = unit_facts(&Unit { network: &network, bus_routes: &bus_routes, frame: FRAME, core: None }, &schedules);
    assert_eq!(ways(&facts), [WEST, EAST]);
}

#[test]
fn junctions_that_share_their_openstreetmap_node_are_one() {
    let mut network = plus();
    network.junctions[3].provenance = Provenance::of_nodes([NodeRef::new(MIDDLE)]);
    let mut bus_routes = openstreetmap();
    bus_routes.junctions = [(NodeId(4), vec![1]), (NodeId(5), vec![2])].into();
    let facts = unit_facts(&Unit { network: &network, bus_routes: &bus_routes, frame: FRAME, core: None }, &[]);
    let [junction] = &facts.junctions[..] else { panic!("one junction: {:?}", facts.junctions) };
    assert_eq!(junction.osm.iter().map(|p| p.id).collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn a_street_at_a_north_south_seam_is_stored_by_one_unit() {
    let schedules = [schedule("f-one", both_ways())];
    // the seam runs along the west and east streets
    let seam = FRAME.lon_lat(0.0, 200.0)[1];
    let half = |south: f64, north: f64| Some(Frame { south, west: FRAME.west, north, east: FRAME.east });
    let openstreetmap = openstreetmap();
    let below = facts_of(half(FRAME.south, seam), &openstreetmap, &schedules);
    let above = facts_of(half(seam, FRAME.north), &openstreetmap, &schedules);
    assert!(ways(&below).is_empty(), "{:?}", ways(&below));
    assert_eq!(ways(&above), [WEST, EAST, NORTH]);
}

#[test]
fn a_line_that_leaves_the_box_and_returns_is_two_runs() {
    let cut = [0.0, 0.0, 10.0, 10.0];
    let line = [(5.0, 5.0), (5.0, 15.0), (5.0, 25.0), (8.0, 25.0), (8.0, 5.0), (8.0, 8.0)];
    assert_eq!(ground::runs(&line, cut), [vec![(5.0, 5.0), (5.0, 10.0)], vec![(8.0, 10.0), (8.0, 5.0), (8.0, 8.0)]]);
    // across the box with both ends outside, and along it outside an edge
    assert_eq!(ground::runs(&[(5.0, -5.0), (5.0, 15.0)], cut), [vec![(5.0, 0.0), (5.0, 10.0)]]);
    assert!(ground::runs(&[(11.0, 0.0), (11.0, 10.0)], cut).is_empty());
}
