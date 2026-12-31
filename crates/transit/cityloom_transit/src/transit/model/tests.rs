use cityloom_streetsmodel::{Control, Edge, Frame, Junction, Network, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone};
use cityloom_transitmodel::{
    JunctionFacts, OsmPassage, OsmRoute, Passage, Period, RouteFacts, SeasonDates, Source, StopFacts, StreetFacts, TravelTime, TurnKind, UnitFacts,
};

use super::*;

const TODAY: &str = "2026-03-01";

fn frame() -> Frame {
    Frame { south: 45.5, west: -73.6, north: 45.51, east: -73.59 }
}

fn lon_lat(x: f64, y: f64) -> [f64; 2] {
    frame().lon_lat(x, y).map(|v| (v * 1e5).round() / 1e5)
}

/// A road along `points`, in metres, from node `from` to node `to`.
fn road(id: u32, from: u32, to: u32, ways: &[i64], points: &[(f64, f64)]) -> Road {
    Road {
        edge: Edge { id: RoadId(id), from: NodeId(from), to: NodeId(to) },
        provenance: Provenance::of_ways(ways.iter().map(|&w| WayRef::new(w))),
        against: Vec::new(),
        name: "Rue".to_owned(),
        road_type: RoadType::Local,
        zones: vec![Zone::whole(vec![])],
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
    }
}

fn junction(id: u32, node: i64, x: f64, y: f64) -> Junction {
    let provenance = Provenance::of_nodes([NodeRef::new(node)]);
    Junction { id: NodeId(id), provenance, position: Point::new(x, y), junction: true, control: Control::None }
}

fn network(roads: Vec<Road>, junctions: Vec<Junction>) -> Network {
    Network { roads, junctions, ..Network::default() }
}

/// One road of way 10, 200 m from west to east.
fn one_road() -> Network {
    network(vec![road(1, 1, 2, &[10], &[(100.0, 300.0), (300.0, 300.0)])], vec![])
}

fn source(seasons: &[(&str, &str)]) -> Source {
    Source {
        feed: "f-stm".to_owned(),
        version: "abc".to_owned(),
        fetched: "2026-02-20".to_owned(),
        agencies: vec![],
        seasons: seasons.iter().map(|&(start, end)| SeasonDates { start: start.to_owned(), end: end.to_owned() }).collect(),
    }
}

fn feed_ref() -> FeedRef {
    FeedRef { feed: "f-stm".to_owned(), version: "abc".to_owned(), date: "2026-02-20".to_owned() }
}

/// A street of `ways` along `points`, with nothing on it.
fn street(ways: &[i64], points: &[(f64, f64)]) -> StreetFacts {
    StreetFacts { ways: ways.to_vec(), line: points.iter().map(|&(x, y)| lon_lat(x, y)).collect(), routes: vec![], travel: vec![], stops: vec![], osm: vec![] }
}

/// Route `id` of the first source, with these departures in each season, each way it runs.
fn route(id: &str, forward: Option<&[u32]>, backward: Option<&[u32]>) -> RouteFacts {
    let counts = |seasons: &[u32]| seasons.iter().map(|&n| [n; 6]).collect();
    RouteFacts {
        source: 0,
        id: id.to_owned(),
        short_name: format!("#{id}"),
        long_name: format!("Line {id}"),
        agency: "STM".to_owned(),
        forward: forward.map(counts),
        backward: backward.map(counts),
    }
}

fn osm_route(id: i64, forward: bool, backward: bool) -> OsmRoute {
    OsmRoute { id, reference: "24".to_owned(), name: "Bus 24".to_owned(), operator: "STM".to_owned(), forward, backward }
}

fn facts(streets: Vec<StreetFacts>) -> UnitFacts {
    UnitFacts { sources: vec![source(&[("2026-01-01", "2026-06-30")])], streets, junctions: vec![] }
}

fn joined(network: &Network, facts: &UnitFacts) -> AreaTransit {
    join(network, &frame(), Some(facts), TODAY)
}

fn travel(season: u32, forward: bool, seconds: u32) -> TravelTime {
    TravelTime { source: 0, forward, season, seconds: [Some(seconds); 6] }
}

fn stop(id: &str, forward: bool, x: f64, y: f64) -> StopFacts {
    let [lon, lat] = lon_lat(x, y);
    StopFacts { source: 0, id: id.to_owned(), name: format!("Stop {id}"), forward, lon, lat, routes: vec!["r".to_owned()] }
}

#[test]
fn no_facts_give_nothing() {
    assert_eq!(join(&one_road(), &frame(), None, TODAY), AreaTransit::default());
    assert_eq!(joined(&one_road(), &UnitFacts::default()), AreaTransit::default());
}

#[test]
fn a_feed_street_gives_its_routes_and_not_openstreetmaps() {
    let mut s = street(&[10], &[(100.0, 300.0), (300.0, 300.0)]);
    s.routes = vec![route("r", Some(&[18]), None)];
    s.travel = vec![travel(0, true, 40)];
    // the worker stores none beside feed routes; a street that did would still give the feed's alone
    s.osm = vec![osm_route(7, true, true)];
    let area = joined(&one_road(), &facts(vec![s]));
    let found = &area.streets[&RoadId(1)];
    assert_eq!(found.provider, Provider::Feed);
    // 18 departures: over 3 h in the morning peak, 6 h at midday, 15 h on a Saturday
    let per_hour = [6.0, 3.0, 6.0, 3.6, 1.2, 1.2];
    assert_eq!(
        found.routes,
        [StreetRoute {
            id: "r".to_owned(),
            reference: "#r".to_owned(),
            name: "Line r".to_owned(),
            agency: "STM".to_owned(),
            forward: true,
            backward: false,
            buses_per_hour: Some((per_hour, [0.0; 6])),
            source: Some(feed_ref()),
        }]
    );
    assert_eq!(found.travel, [Travel { forward: true, seconds: [Some(40); 6], source: feed_ref() }]);
}

#[test]
fn a_street_without_a_feed_gives_openstreetmaps_routes_without_frequencies() {
    let mut s = street(&[10], &[(100.0, 300.0), (300.0, 300.0)]);
    s.osm = vec![osm_route(7, true, false)];
    let area = joined(&one_road(), &facts(vec![s]));
    assert_eq!(
        area.streets[&RoadId(1)],
        StreetTransit {
            provider: Provider::OpenStreetMap,
            routes: vec![StreetRoute {
                id: "7".to_owned(),
                reference: "24".to_owned(),
                name: "Bus 24".to_owned(),
                agency: "STM".to_owned(),
                forward: true,
                backward: false,
                buses_per_hour: None,
                source: None,
            }],
            travel: vec![],
            stops: vec![],
        }
    );
}

#[test]
fn a_cut_road_finds_its_street() {
    let mut s = street(&[10], &[(0.0, 300.0), (600.0, 300.0)]);
    s.routes = vec![route("r", Some(&[1]), None)];
    // the middle third of the stored street, 3 m beside it
    let cut = network(vec![road(5, 8, 9, &[10], &[(200.0, 303.0), (400.0, 303.0)])], vec![]);
    assert!(joined(&cut, &facts(vec![s.clone()])).streets.contains_key(&RoadId(5)));
    let far = network(vec![road(5, 8, 9, &[10], &[(200.0, 310.0), (400.0, 310.0)])], vec![]);
    assert!(joined(&far, &facts(vec![s.clone()])).streets.is_empty(), "10 m away is not this street");
    let other = network(vec![road(5, 8, 9, &[11], &[(200.0, 300.0), (400.0, 300.0)])], vec![]);
    assert!(joined(&other, &facts(vec![s])).streets.is_empty(), "another way on the same line is not this street");
}

#[test]
fn a_road_drawn_the_other_way_swaps_directions() {
    let mut s = street(&[10], &[(100.0, 300.0), (300.0, 300.0)]);
    s.routes = vec![route("r", Some(&[18]), None)];
    s.travel = vec![travel(0, true, 40)];
    s.stops = vec![stop("a", true, 200.0, 296.0)];
    let turned = network(vec![road(1, 2, 1, &[10], &[(300.0, 300.0), (100.0, 300.0)])], vec![]);
    let found = joined(&turned, &facts(vec![s])).streets.remove(&RoadId(1)).expect("the road has facts");
    assert!(!found.routes[0].forward && found.routes[0].backward);
    let (forward, backward) = found.routes[0].buses_per_hour.expect("a timetable");
    assert_eq!((forward[0], backward[0]), (0.0, 6.0));
    assert!(!found.travel[0].forward);
    assert!(!found.stops[0].forward);

    let mut osm = street(&[10], &[(100.0, 300.0), (300.0, 300.0)]);
    osm.osm = vec![osm_route(7, true, false)];
    let found = joined(&turned, &facts(vec![osm])).streets.remove(&RoadId(1)).expect("the road has facts");
    assert!(!found.routes[0].forward && found.routes[0].backward);
}

#[test]
fn a_closed_street_is_turned_by_the_way_it_runs() {
    let ring = [(100.0, 100.0), (200.0, 100.0), (200.0, 200.0), (100.0, 200.0), (100.0, 100.0)];
    let mut s = street(&[10], &ring);
    s.routes = vec![route("r", Some(&[18]), None)];
    let forward_of = |points: &[(f64, f64)]| {
        let found = joined(&network(vec![road(1, 1, 1, &[10], points)], vec![]), &facts(vec![s.clone()]));
        found.streets[&RoadId(1)].routes[0].forward
    };
    let mut back = ring;
    back.reverse();
    assert!(forward_of(&ring));
    assert!(!forward_of(&back));
    // a piece across the seam, where the ring's two ends would be out of order
    assert!(forward_of(&[(100.0, 150.0), (100.0, 100.0), (150.0, 100.0)]));
}

#[test]
fn two_pieces_of_one_way_take_their_own_facts() {
    let mut west = street(&[10], &[(0.0, 300.0), (200.0, 300.0)]);
    west.routes = vec![route("west", Some(&[1]), None)];
    let mut east = street(&[10], &[(200.0, 300.0), (400.0, 300.0)]);
    east.routes = vec![route("east", Some(&[1]), None)];
    let two = network(vec![road(1, 1, 2, &[10], &[(10.0, 300.0), (190.0, 300.0)]), road(2, 2, 3, &[10], &[(210.0, 300.0), (390.0, 300.0)])], vec![]);
    let area = joined(&two, &facts(vec![west, east]));
    assert_eq!(area.streets[&RoadId(1)].routes[0].id, "west");
    assert_eq!(area.streets[&RoadId(2)].routes[0].id, "east");
}

/// Travel time and frequency say which season was taken: season `i` takes `i + 1` seconds and has `3 * (i + 1)`
/// departures.
fn season_taken(seasons: &[(&str, &str)], today: &str) -> u32 {
    let mut s = street(&[10], &[(100.0, 300.0), (300.0, 300.0)]);
    let departures: Vec<u32> = (1..=seasons.len() as u32).map(|n| 3 * n).collect();
    s.routes = vec![route("r", Some(&departures), None)];
    s.travel = (0..seasons.len() as u32).map(|i| travel(i, true, i + 1)).collect();
    let mut facts = facts(vec![s]);
    facts.sources = vec![source(seasons)];
    let found = join(&one_road(), &frame(), Some(&facts), today).streets.remove(&RoadId(1)).expect("the road has facts");
    assert_eq!(found.travel.len(), 1, "one season's travel time");
    let seconds = found.travel[0].seconds[0].expect("a time");
    assert_eq!(found.routes[0].buses_per_hour.expect("a timetable").0[0], f64::from(seconds));
    seconds - 1
}

const SEASONS: [(&str, &str); 3] = [("2026-01-01", "2026-02-28"), ("2026-03-01", "2026-05-31"), ("2026-07-01", "2026-08-31")];

#[test]
fn the_season_holding_today_is_used() {
    assert_eq!(season_taken(&SEASONS, "2026-01-01"), 0, "its first day");
    assert_eq!(season_taken(&SEASONS, "2026-05-31"), 1, "its last day");
    assert_eq!(season_taken(&SEASONS, "2026-08-01"), 2);
}

#[test]
fn no_season_holding_today_takes_the_next_then_the_last() {
    assert_eq!(season_taken(&SEASONS, "2026-06-15"), 2, "between two: the next");
    assert_eq!(season_taken(&SEASONS, "2025-12-01"), 0, "before all: the first");
    assert_eq!(season_taken(&SEASONS, "2027-01-01"), 2, "after all: the last");
}

#[test]
fn a_source_with_no_season_has_routes_without_frequencies() {
    let mut s = street(&[10], &[(100.0, 300.0), (300.0, 300.0)]);
    s.routes = vec![route("r", Some(&[]), None)];
    let mut facts = facts(vec![s]);
    facts.sources = vec![source(&[])];
    let found = joined(&one_road(), &facts).streets.remove(&RoadId(1)).expect("the road has facts");
    assert!(found.routes[0].forward);
    assert_eq!(found.routes[0].buses_per_hour, None);
}

#[test]
fn a_stop_keeps_its_position_and_routes() {
    let mut s = street(&[10], &[(100.0, 300.0), (300.0, 300.0)]);
    s.routes = vec![route("r", Some(&[1]), None)];
    s.stops = vec![stop("a", true, 150.0, 296.0)];
    let found = joined(&one_road(), &facts(vec![s])).streets.remove(&RoadId(1)).expect("the road has facts");
    let [lon, lat] = lon_lat(150.0, 296.0);
    assert_eq!(
        found.stops,
        [StopFact { id: "a".to_owned(), name: "Stop a".to_owned(), forward: true, lon, lat, routes: vec!["r".to_owned()], source: feed_ref() }]
    );
}

/// A junction, node 100, at (200, 200), of an east-west way 10 through it, cut in two there, and way 20 to the north.
/// Roads 1 (west arm) and 2 (east arm) run eastward, road 3 (north arm) runs northward.
fn crossroads() -> Network {
    network(
        vec![
            road(1, 1, 5, &[10], &[(0.0, 200.0), (195.0, 200.0)]),
            road(2, 5, 2, &[10], &[(205.0, 200.0), (400.0, 200.0)]),
            road(3, 5, 3, &[20], &[(200.0, 205.0), (200.0, 400.0)]),
        ],
        vec![junction(5, 100, 200.0, 200.0)],
    )
}

fn passage(route: &str, from: i64, to: i64, turn: TurnKind) -> Passage {
    Passage {
        source: 0,
        route: route.to_owned(),
        from_ways: vec![from],
        to_ways: vec![to],
        turn,
        from_forward: false,
        to_forward: false,
        departures: Vec::new(),
    }
}

fn at_crossroads(passages: Vec<Passage>, streets: Vec<StreetFacts>) -> JunctionTransit {
    let mut facts = facts(streets);
    facts.junctions = vec![JunctionFacts { node: 100, routes: passages, osm: vec![] }];
    joined(&crossroads(), &facts).junctions.remove(&NodeId(5)).expect("the junction has facts")
}

/// Each route's turn and roads.
fn ways_through(junction: &JunctionTransit) -> Vec<(Option<TurnKind>, Option<u32>, Option<u32>)> {
    junction.routes.iter().map(|r| (r.turn, r.from.map(|id| id.0), r.to.map(|id| id.0))).collect()
}

#[test]
fn a_junction_gives_turns() {
    let mut on_west = street(&[10], &[(0.0, 200.0), (195.0, 200.0)]);
    on_west.routes = vec![route("r", Some(&[1]), None)];
    let found = at_crossroads(vec![passage("r", 10, 20, TurnKind::Left)], vec![on_west]);
    assert_eq!(found.provider, Provider::Feed);
    assert_eq!(found.routes.len(), 1);
    let route = &found.routes[0];
    assert_eq!((route.id.as_str(), route.reference.as_str(), route.turn), ("r", "#r", Some(TurnKind::Left)));
    assert_eq!(route.source, Some(feed_ref()));
    assert_eq!(route.agency, "STM");
}

#[test]
fn a_junction_route_names_the_roads_it_comes_from_and_goes_to() {
    // both arms of way 10 could be where it comes from: only the west one turns left into the north
    let left = at_crossroads(vec![passage("r", 10, 20, TurnKind::Left)], vec![]);
    assert_eq!(ways_through(&left), [(Some(TurnKind::Left), Some(1), Some(3))]);
    let right = at_crossroads(vec![passage("r", 10, 20, TurnKind::Right)], vec![]);
    assert_eq!(ways_through(&right), [(Some(TurnKind::Right), Some(2), Some(3))]);

    // straight along one way: the geometry allows both directions, the streets' say which the route runs
    let arm = |points: &[(f64, f64)], forward: Option<&[u32]>, backward: Option<&[u32]>| {
        let mut s = street(&[10], points);
        s.routes = vec![route("r", forward, backward)];
        s
    };
    let west = [(0.0, 200.0), (195.0, 200.0)];
    let east = [(205.0, 200.0), (400.0, 200.0)];
    let straight = || vec![passage("r", 10, 10, TurnKind::Straight)];
    let eastward = at_crossroads(straight(), vec![arm(&west, Some(&[1]), None), arm(&east, Some(&[1]), None)]);
    assert_eq!(ways_through(&eastward), [(Some(TurnKind::Straight), Some(1), Some(2))]);
    let westward = at_crossroads(straight(), vec![arm(&west, None, Some(&[1])), arm(&east, None, Some(&[1]))]);
    assert_eq!(ways_through(&westward), [(Some(TurnKind::Straight), Some(2), Some(1))]);
    // run both ways, the one passage the worker keeps is both
    let both = at_crossroads(straight(), vec![arm(&west, Some(&[1]), Some(&[1])), arm(&east, Some(&[1]), Some(&[1]))]);
    assert_eq!(ways_through(&both), [(Some(TurnKind::Straight), Some(1), Some(2)), (Some(TurnKind::Straight), Some(2), Some(1))]);
}

#[test]
fn a_junction_route_whose_road_the_network_lacks_names_none() {
    let found = at_crossroads(vec![passage("r", 99, 20, TurnKind::Left)], vec![]);
    assert_eq!(ways_through(&found), [(Some(TurnKind::Left), None, Some(3))]);
    assert_eq!(found.routes[0].reference, "", "no street says its number");
}

#[test]
fn a_junction_without_a_feed_gives_openstreetmaps_routes() {
    let mut facts = facts(vec![]);
    facts.junctions = vec![JunctionFacts { node: 100, routes: vec![], osm: vec![OsmPassage { id: 7, reference: "24".to_owned() }] }];
    let area = joined(&crossroads(), &facts);
    let route = JunctionRoute {
        id: "7".to_owned(),
        reference: "24".to_owned(),
        agency: String::new(),
        turn: None,
        from: None,
        to: None,
        buses_per_hour: None,
        source: None,
    };
    assert_eq!(area.junctions, BTreeMap::from([(NodeId(5), JunctionTransit { provider: Provider::OpenStreetMap, routes: vec![route] })]));
}

#[test]
fn a_point_is_placed_along_a_road_from_its_start() {
    let bent = road(1, 1, 2, &[10], &[(100.0, 300.0), (200.0, 300.0), (200.0, 600.0)]);
    assert_eq!(share_along(&bent, (100.0, 290.0)), 0.0);
    assert_eq!(share_along(&bent, (195.0, 400.0)), 0.5);
    // beyond an end is at that end
    assert_eq!(share_along(&bent, (200.0, 900.0)), 1.0);
}

#[test]
fn a_point_past_an_end_is_told_from_one_beside_the_road() {
    // east for 100 m, then north for 300 m
    let bent = road(1, 1, 2, &[10], &[(100.0, 300.0), (200.0, 300.0), (200.0, 600.0)]);
    for beside in [(100.0, 300.0), (97.0, 300.0), (100.0, 260.0), (150.0, 340.0), (240.0, 450.0), (200.0, 603.0), (260.0, 600.0)] {
        assert!(!past_an_end(&bent, beside), "{beside:?}");
    }
    for past in [(80.0, 300.0), (80.0, 320.0), (200.0, 620.0), (230.0, 700.0)] {
        assert!(past_an_end(&bent, past), "{past:?}");
    }
    // a road that ends where it starts has no end to be past
    let ring = road(2, 1, 1, &[10], &[(100.0, 300.0), (200.0, 300.0), (200.0, 400.0), (100.0, 300.0)]);
    assert!(!past_an_end(&ring, (60.0, 300.0)));
}

#[test]
fn a_stop_is_off_a_road_it_could_not_have_been_matched_beside() {
    let straight = road(1, 1, 2, &[10], &[(100.0, 300.0), (200.0, 300.0)]);
    assert!(!off_the_road(&straight, (150.0, 335.0)), "the matcher's 30 m and the road's 5 m from its stored street");
    assert!(off_the_road(&straight, (150.0, 335.1)));
}

fn stop_ids(area: &AreaTransit, road: u32) -> Vec<&str> {
    area.streets.get(&RoadId(road)).map_or_else(Vec::new, |s| s.stops.iter().map(|s| s.id.as_str()).collect())
}

#[test]
fn a_street_with_only_stops_keeps_them_as_the_feeds() {
    let mut s = street(&[10], &[(100.0, 300.0), (300.0, 300.0)]);
    s.stops = vec![stop("a", true, 150.0, 296.0)];
    let turned = network(vec![road(1, 2, 1, &[10], &[(300.0, 300.0), (100.0, 300.0)])], vec![]);
    let found = joined(&turned, &facts(vec![s])).streets.remove(&RoadId(1)).expect("the road has facts");
    assert_eq!((found.provider, found.routes.len(), found.travel.len()), (Provider::Feed, 0, 0));
    assert_eq!(found.stops.len(), 1);
    assert!(!found.stops[0].forward);

    let nothing = street(&[10], &[(100.0, 300.0), (300.0, 300.0)]);
    assert!(joined(&one_road(), &facts(vec![nothing])).streets.is_empty());
}

#[test]
fn a_street_with_stops_and_openstreetmaps_routes_keeps_both() {
    let mut s = street(&[10], &[(100.0, 300.0), (300.0, 300.0)]);
    s.stops = vec![stop("a", true, 150.0, 296.0)];
    s.osm = vec![osm_route(7, true, false)];
    let found = joined(&one_road(), &facts(vec![s])).streets.remove(&RoadId(1)).expect("the road has facts");
    assert_eq!(found.provider, Provider::OpenStreetMap);
    assert_eq!((found.routes[0].id.as_str(), found.stops[0].id.as_str()), ("7", "a"));
}

#[test]
fn each_stop_goes_to_the_nearest_piece_of_its_street() {
    let mut s = street(&[10], &[(0.0, 300.0), (400.0, 300.0)]);
    s.routes = vec![route("r", Some(&[1]), None)];
    s.stops = vec![stop("west", true, 50.0, 296.0), stop("east", true, 350.0, 296.0), stop("between", true, 210.0, 296.0)];
    let pieces = network(vec![road(1, 1, 2, &[10], &[(0.0, 300.0), (180.0, 300.0)]), road(2, 3, 4, &[10], &[(220.0, 300.0), (400.0, 300.0)])], vec![]);
    let area = joined(&pieces, &facts(vec![s.clone()]));
    assert_eq!(stop_ids(&area, 1), ["west"]);
    assert_eq!(stop_ids(&area, 2), ["east", "between"]);
    // a single piece has them all, those beyond its ends too
    let one = network(vec![road(1, 1, 2, &[10], &[(0.0, 300.0), (180.0, 300.0)])], vec![]);
    assert_eq!(stop_ids(&joined(&one, &facts(vec![s])), 1), ["west", "east", "between"]);
}

#[test]
fn a_short_road_beside_a_streets_end_does_not_take_it() {
    let mut s = street(&[10], &[(100.0, 300.0), (300.0, 300.0)]);
    s.routes = vec![route("r", Some(&[1]), None)];
    let taken = |points: &[(f64, f64)]| !joined(&network(vec![road(1, 1, 2, &[10], points)], vec![]), &facts(vec![s.clone()])).streets.is_empty();
    assert!(!taken(&[(301.0, 300.0), (309.0, 300.0)]), "the next road along the way");
    assert!(!taken(&[(301.0, 300.0), (304.0, 300.0)]), "a shorter one");
    assert!(!taken(&[(91.0, 300.0), (99.0, 300.0)]), "the one before");
    assert!(!taken(&[(200.0, 296.0), (200.0, 304.0)]), "one across it");
    assert!(taken(&[(292.0, 300.0), (300.0, 300.0)]), "its own last stretch");
    assert!(taken(&[(0.0, 300.0), (400.0, 300.0)]), "a road that runs on past both ends");
}

#[test]
fn a_junction_route_does_not_leave_by_the_road_it_arrives_by() {
    let mut without_east = crossroads();
    without_east.roads.remove(1);
    let through = |turn| {
        let mut facts = facts(vec![]);
        facts.junctions = vec![JunctionFacts { node: 100, routes: vec![passage("r", 10, 10, turn)], osm: vec![] }];
        ways_through(&joined(&without_east, &facts).junctions[&NodeId(5)])
    };
    assert_eq!(through(TurnKind::Straight), [(Some(TurnKind::Straight), Some(1), None)]);
    assert_eq!(through(TurnKind::UTurn), [(Some(TurnKind::UTurn), Some(1), Some(1))]);
}

#[test]
fn an_arm_too_short_to_give_a_direction_takes_no_part_in_telling_the_turn() {
    // the east arm is a remnant of 2 m, across the way of travel: by its line the straight run through turns
    let mut net = crossroads();
    net.roads[1] = road(2, 5, 2, &[10], &[(205.0, 201.0), (205.0, 199.0)]);
    let through = |net: &Network, turn| {
        let mut facts = facts(vec![]);
        facts.junctions = vec![JunctionFacts { node: 100, routes: vec![passage("r", 10, 10, turn)], osm: vec![] }];
        ways_through(&joined(net, &facts).junctions[&NodeId(5)])
    };
    assert_eq!(through(&net, TurnKind::Straight), [(Some(TurnKind::Straight), Some(1), Some(2)), (Some(TurnKind::Straight), Some(2), Some(1))]);
    // an arm with a line of its own is told by it: straight through is no right turn
    assert_eq!(through(&crossroads(), TurnKind::Right), [(Some(TurnKind::Right), None, None)]);
}

#[test]
fn a_short_arm_that_could_go_with_either_of_two_arms_is_not_paired() {
    // the north arm is a remnant whose line says nothing, and way 10 goes on both west and east from it: by that line
    // neither is a left turn
    let mut net = crossroads();
    net.roads[2] = road(3, 5, 3, &[20], &[(199.0, 205.0), (201.0, 205.0)]);
    let mut facts = facts(vec![]);
    facts.junctions = vec![JunctionFacts { node: 100, routes: vec![passage("r", 20, 10, TurnKind::Left)], osm: vec![] }];
    assert_eq!(ways_through(&joined(&net, &facts).junctions[&NodeId(5)]), [(Some(TurnKind::Left), Some(3), None)]);
}

/// A passage of version 2: the way it runs along the road it comes from and the one it goes to, and `departures[i]`
/// in every period of season `i`.
fn departing(passage: Passage, (from_forward, to_forward): (bool, bool), departures: &[u32]) -> Passage {
    Passage { from_forward, to_forward, departures: departures.iter().map(|&n| [n; 6]).collect(), ..passage }
}

/// Way 10's two arms at the crossroads, as stored: both lines run eastward, and nothing is said of them.
fn arms_of_way_10() -> Vec<StreetFacts> {
    vec![street(&[10], &[(0.0, 200.0), (195.0, 200.0)]), street(&[10], &[(205.0, 200.0), (400.0, 200.0)])]
}

/// The stored streets of all three arms of the crossroads: way 10's two, and way 20's, whose line runs north.
fn arms() -> Vec<StreetFacts> {
    let mut streets = arms_of_way_10();
    streets.push(street(&[20], &[(200.0, 205.0), (200.0, 400.0)]));
    streets
}

/// Buses per hour of `departures` departures in each period.
fn per_hour(departures: u32) -> [f64; 6] {
    std::array::from_fn(|i| Period::ALL[i].buses_per_hour(departures))
}

/// Each route's roads and buses per hour.
fn buses_through(junction: &JunctionTransit) -> Vec<(Option<u32>, Option<u32>, Option<[f64; 6]>)> {
    junction.routes.iter().map(|r| (r.from.map(|id| id.0), r.to.map(|id| id.0), r.buses_per_hour)).collect()
}

/// Straight along way 10, eastward with 18 departures and westward with 36.
fn both_ways_straight() -> Vec<Passage> {
    let straight = || passage("r", 10, 10, TurnKind::Straight);
    vec![departing(straight(), (true, true), &[18]), departing(straight(), (false, false), &[36])]
}

#[test]
fn each_arm_of_a_straight_through_gets_its_own_direction_s_buses() {
    let found = at_crossroads(both_ways_straight(), arms_of_way_10());
    assert_eq!(buses_through(&found), [(Some(1), Some(2), Some(per_hour(18))), (Some(2), Some(1), Some(per_hour(36)))]);
}

#[test]
fn a_road_drawn_against_the_stored_line_still_takes_the_right_direction() {
    // the west arm is drawn westward, from the junction, against its stored line
    let mut net = crossroads();
    net.roads[0] = road(1, 5, 1, &[10], &[(195.0, 200.0), (0.0, 200.0)]);
    let mut facts = facts(arms_of_way_10());
    facts.junctions = vec![JunctionFacts { node: 100, routes: both_ways_straight(), osm: vec![] }];
    let found = joined(&net, &facts).junctions.remove(&NodeId(5)).expect("the junction has facts");
    assert_eq!(buses_through(&found), [(Some(1), Some(2), Some(per_hour(18))), (Some(2), Some(1), Some(per_hour(36)))]);
}

#[test]
fn version_1_passages_have_no_frequency() {
    // they say neither way: straight along one way is both, as before
    let found = at_crossroads(vec![passage("r", 10, 10, TurnKind::Straight)], arms_of_way_10());
    assert_eq!(buses_through(&found), [(Some(1), Some(2), None), (Some(2), Some(1), None)]);
}

#[test]
fn a_turn_has_the_buses_of_its_sources_season() {
    let left = || vec![departing(passage("r", 10, 20, TurnKind::Left), (true, true), &[18, 36])];
    let of = |seasons: &[(&str, &str)]| {
        let mut facts = facts(arms());
        facts.sources = vec![source(seasons)];
        facts.junctions = vec![JunctionFacts { node: 100, routes: left(), osm: vec![] }];
        joined(&crossroads(), &facts).junctions[&NodeId(5)].routes[0].buses_per_hour
    };
    assert_eq!(of(&[("2025-09-01", "2025-12-31"), ("2026-01-01", "2026-06-30")]), Some(per_hour(36)));
    assert_eq!(of(&[]), None);
}

#[test]
fn two_nodes_of_one_junction_do_not_double_the_buses() {
    let mut net = crossroads();
    net.junctions[0].provenance = Provenance::of_nodes([NodeRef::new(100), NodeRef::new(101)]);
    let at = |node, departures| {
        let left = departing(passage("r", 10, 20, TurnKind::Left), (true, true), &[departures]);
        JunctionFacts { node, routes: vec![left], osm: vec![] }
    };
    for (first, second) in [(18, 36), (36, 18)] {
        let mut facts = facts(arms());
        facts.junctions = vec![at(100, first), at(101, second)];
        let found = joined(&net, &facts).junctions.remove(&NodeId(5)).expect("the junction has facts");
        assert_eq!(buses_through(&found), [(Some(1), Some(3), Some(per_hour(36)))]);
    }
}

#[test]
fn two_passages_of_one_node_on_one_pair_add_up() {
    // two streets of the worker's that are one road each side here: their ways differ, their roads do not
    let left = departing(passage("r", 10, 20, TurnKind::Left), (true, true), &[18]);
    let longer = Passage { from_ways: vec![10, 11], ..left.clone() };
    let found = at_crossroads(vec![left, longer], arms());
    assert_eq!(buses_through(&found), [(Some(1), Some(3), Some(per_hour(36)))]);
}

#[test]
fn each_end_of_a_turn_is_taken_by_its_own_direction() {
    // into the junction eastward along way 10, out of it southward along way 20, whose line runs north
    let turn = |flags| ways_through(&at_crossroads(vec![departing(passage("r", 10, 20, TurnKind::Left), flags, &[18])], arms()));
    assert_eq!(turn((true, true)), [(Some(TurnKind::Left), Some(1), Some(3))]);
    // the north arm is not left southward along a northward line, and it is the only arm of way 20
    assert_eq!(turn((true, false)), [(Some(TurnKind::Left), Some(1), None)]);
    assert_eq!(turn((false, true)), [(Some(TurnKind::Left), Some(2), Some(3))]);
}

#[test]
fn the_nodes_of_a_junction_are_compared_period_by_period() {
    let mut net = crossroads();
    net.junctions[0].provenance = Provenance::of_nodes([NodeRef::new(100), NodeRef::new(101)]);
    let at = |node, departures: [u32; 6]| {
        let left = Passage { from_forward: true, to_forward: true, departures: vec![departures], ..passage("r", 10, 20, TurnKind::Left) };
        JunctionFacts { node, routes: vec![left], osm: vec![] }
    };
    let mut facts = facts(arms());
    facts.junctions = vec![at(100, [30, 6, 30, 5, 30, 1]), at(101, [3, 60, 3, 50, 3, 10])];
    let found = joined(&net, &facts).junctions.remove(&NodeId(5)).expect("the junction has facts");
    let most = [30, 60, 30, 50, 30, 10];
    assert_eq!(found.routes[0].buses_per_hour, Some(std::array::from_fn(|i| Period::ALL[i].buses_per_hour(most[i]))));
}

#[test]
fn a_road_that_starts_and_ends_at_the_junction_is_run_either_way() {
    let ring = road(1, 5, 5, &[10], &[(200.0, 200.0), (100.0, 200.0), (100.0, 100.0), (200.0, 200.0)]);
    for turned in [false, true] {
        for arriving in [false, true] {
            for forward in [false, true] {
                assert!(goes(&ring, turned, NodeId(5), arriving, forward), "{turned} {arriving} {forward}");
            }
        }
    }
}

#[test]
fn a_turn_by_an_arm_with_no_stored_street_has_no_frequency() {
    // eastward alone, but nothing tells the arms which way a passage runs: it is listed both ways through
    let eastward = || vec![departing(passage("r", 10, 10, TurnKind::Straight), (true, true), &[18])];
    let found = at_crossroads(eastward(), vec![]);
    assert_eq!(buses_through(&found), [(Some(1), Some(2), None), (Some(2), Some(1), None)]);
    // only the west arm, or only the east one, took a stored street: the way through is told, its figure is not
    for matched in arms_of_way_10() {
        let found = at_crossroads(eastward(), vec![matched]);
        assert_eq!(buses_through(&found), [(Some(1), Some(2), None)]);
    }
}

#[test]
fn a_road_that_is_run_both_ways_adds_the_two_up() {
    // way 20 leaves the junction and comes back to it, so it is left both along its stored line and against it
    let ring = [(200.0, 200.0), (200.0, 300.0), (260.0, 300.0), (200.0, 200.0)];
    let mut net = crossroads();
    net.roads[2] = road(3, 5, 5, &[20], &ring);
    let mut streets = arms_of_way_10();
    streets.push(street(&[20], &ring));
    let mut facts = facts(streets);
    let left = |to_forward, departures| departing(passage("r", 10, 20, TurnKind::Left), (true, to_forward), &[departures]);
    facts.junctions = vec![JunctionFacts { node: 100, routes: vec![left(true, 18), left(false, 36)], osm: vec![] }];
    let found = joined(&net, &facts).junctions.remove(&NodeId(5)).expect("the junction has facts");
    let both: [f64; 6] = std::array::from_fn(|i| per_hour(18)[i] + per_hour(36)[i]);
    assert_eq!(buses_through(&found), [(Some(1), Some(3), Some(both))]);
}
