//! The claims of the street and junction pages against the transit facts of their area (CLM-145): the pages as the
//! composition root opens them, on a city made from a network, with the server's answer through the ports.

use std::rc::Rc;

use cityloom_streetsmodel::{
    Control, Direction, Edge, Junction, Lane, LaneKind, Network, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone,
};
use cityloom_transitmodel::{JunctionFacts, Passage, RouteFacts, SeasonDates, Source, StopFacts, StreetFacts, TurnKind, UnitFacts};
use leptos::prelude::{GetUntracked, Memo, Owner};

use crate::city::store::CityStore;
use crate::junction::model::transit::Mode;
use crate::shared::area::Area;
use crate::shared::catalogue::kind_index;
use crate::shared::claims::{Claim, ClaimKind, ClaimsHost};
use crate::shared::place_facts::{ArmRoute, FeedDate, PlaceRoute, PlaceStop, PlaceTransit, TransitCopy};
use crate::shared::ports::{FakeFetcher, TestPorts, test_ports_full};
use crate::transit::PlaceOnCity;
use crate::{open_junction_with_store, open_street_with_store, sync};

fn area() -> Area {
    Area::new("Testville", 45.52, -73.58)
}

fn lane(kind: LaneKind, direction: Direction) -> Lane {
    Lane { tracks: Vec::new(), ways: Vec::new(), kind, direction, width_m: 3.2, buffer_type: None, windows: vec![], shape: vec![] }
}

/// Way `id`, a two-way street from node `from` to node `to`, along `points`.
fn road(id: u32, from: u32, to: u32, points: [(f64, f64); 2]) -> Road {
    let lanes = vec![
        lane(LaneKind::Sidewalk, Direction::Backward),
        lane(LaneKind::Driving, Direction::Backward),
        lane(LaneKind::Driving, Direction::Forward),
        lane(LaneKind::Sidewalk, Direction::Forward),
    ];
    Road {
        edge: Edge { id: RoadId(id), from: NodeId(from), to: NodeId(to) },
        provenance: Provenance::of_ways([WayRef::new(id.into())]),
        against: Vec::new(),
        name: format!("Street {id}"),
        road_type: RoadType::Local,
        zones: vec![Zone::whole(lanes)],
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
    }
}

/// A signal at node 2, where way 1 (200 m, from the west), way 2 (to the east) and way 3 (to the north) meet. In the
/// city made of it, the streets and nodes keep these numbers.
fn network() -> Network {
    let node = |id: u32, x, y, junction| Junction {
        id: NodeId(id),
        provenance: Provenance::of_nodes([NodeRef::new(id.into())]),
        position: Point::new(x, y),
        junction,
        control: if junction { Control::Signals } else { Control::None },
    };
    Network {
        junctions: vec![node(1, 100.0, 300.0, false), node(2, 300.0, 300.0, true), node(3, 500.0, 300.0, false), node(4, 300.0, 500.0, false)],
        roads: vec![
            road(1, 1, 2, [(100.0, 300.0), (300.0, 300.0)]),
            road(2, 2, 3, [(300.0, 300.0), (500.0, 300.0)]),
            road(3, 2, 4, [(300.0, 300.0), (300.0, 500.0)]),
        ],
        ..Network::default()
    }
}

fn lon_lat(x: f64, y: f64) -> [f64; 2] {
    area().bounds().frame().lon_lat(x, y)
}

/// Route 24 of STM along way 1, running the way `line` does and arriving at the junction by it, with 5 departures in the
/// morning peak, and a stop 150 m from the west end of the map's frame.
fn facts(line: [(f64, f64); 2]) -> UnitFacts {
    let [lon, lat] = lon_lat(150.0, 300.0);
    UnitFacts {
        sources: vec![Source {
            feed: "f-stm".into(),
            version: "v1".into(),
            fetched: "2026-09-01".into(),
            agencies: vec![],
            seasons: vec![SeasonDates { start: "2026-01-01".into(), end: "2026-12-31".into() }],
        }],
        streets: vec![StreetFacts {
            ways: vec![1],
            line: line.iter().map(|&(x, y)| lon_lat(x, y)).collect(),
            routes: vec![RouteFacts {
                source: 0,
                id: "r24".into(),
                short_name: "24".into(),
                long_name: "Sherbrooke".into(),
                agency: "STM".into(),
                forward: Some(vec![[5, 0, 0, 0, 0, 0]]),
                backward: None,
            }],
            travel: vec![],
            stops: vec![StopFacts { source: 0, id: "s1".into(), name: "Peel".into(), forward: true, lon, lat, routes: vec!["r24".into()] }],
            osm: vec![],
        }],
        junctions: vec![JunctionFacts {
            node: 2,
            routes: vec![Passage { source: 0, route: "r24".into(), from_ways: vec![1], to_ways: vec![2], turn: TurnKind::Straight }],
            osm: vec![],
        }],
    }
}

const EASTWARD: [(f64, f64); 2] = [(100.0, 300.0), (300.0, 300.0)];
const WESTWARD: [(f64, f64); 2] = [(300.0, 300.0), (100.0, 300.0)];

/// A project over the network's roads, its page at `path`, and the fetcher that is asked for the tile index.
fn world(path: &str) -> (TestPorts, Rc<FakeFetcher>) {
    let mut t = test_ports_full();
    let fetcher = Rc::new(FakeFetcher::default());
    t.ports.fetcher = fetcher.clone();
    let projects = crate::project::ProjectStore::new(t.ports.storage.clone());
    let p = projects.create("Testville").unwrap();
    assert_eq!(p.id, "p1");
    assert!(projects.put_raw(crate::project::model::Project { area: area().to_query(), ..p }));
    let own = crate::shared::scoped::in_project(t.ports.clone(), "p1").storage;
    assert!(CityStore::for_area(own, area()).keep_network_from(&network(), Some(&cityloom_streetsmodel::with_importer("testville"))));
    *t.page.path.borrow_mut() = path.into();
    (t, fetcher)
}

/// The tile index comes, then the server's answer to the ask.
fn answer(t: &TestPorts, fetcher: &FakeFetcher, body: serde_json::Value) {
    fetcher.answer(Ok(crate::shared::tiles::testing::covering(area().lat, area().lon, None, "A road").0));
    assert!(t.transit.answer(Ok(body.to_string().into_bytes())), "asked");
}

fn given(facts: &UnitFacts) -> serde_json::Value {
    serde_json::json!({ "stamp": "s1", "facts": facts })
}

fn claim(host: &impl ClaimsHost, kind: ClaimKind) -> Option<Claim> {
    let shown = host.shown();
    shown.chosen.into_iter().map(|(c, _)| c).chain(shown.rest).find(|c| c.key.kind == kind)
}

#[test]
fn a_bus_lane_drawn_on_a_street_of_the_city_is_claimed_from_the_areas_facts() {
    sync::hub::reset();
    let (t, fetcher) = world("/street.html?street=1&project=p1");
    let (sheet, _) = open_street_with_store(t.ports.clone(), 1).expect("street 1");
    let vm = sheet.view_model();
    let mut lane = 0;
    assert!(vm.apply(|e| {
        lane = e.add(kind_index("bus").unwrap(), 2);
        lane != 0 && {
            e.set_direction(lane, Some(0));
            true
        }
    }));
    assert!(claim(&*vm, ClaimKind::BusLane).is_none(), "still loading");
    answer(&t, &fetcher, given(&facts(EASTWARD)));
    let found = claim(&*vm, ClaimKind::BusLane).expect("a bus lane claim, of the facts that have arrived");
    let said = format!("{:?}", found.said);
    assert!(said.contains("\"24\""), "{said}");
    assert!(format!("{:?}", found.source).contains("STM"), "{:?}", found.source);
    // the facts run `away` only: a lane the other way has no bus to claim
    assert!(vm.apply(|e| e.set_direction(lane, Some(1))));
    assert!(claim(&*vm, ClaimKind::BusLane).is_none());
    sync::hub::reset();
}

#[test]
fn the_same_for_a_junctions_priority() {
    sync::hub::reset();
    let (t, fetcher) = world("/intersection.html?junction=2&project=p1");
    let (editor, _) = open_junction_with_store(t.ports.clone(), 2).expect("junction 2");
    let vm = editor.vm();
    let arm = vm.read(|j| j.current().arms.iter().find(|a| a.edge == 1).map(|a| a.uid)).expect("way 1's arm");
    // a queue jump is the transit the arm needs to be given priority
    assert!(vm.apply(|j| j.set_approach(arm, 2)));
    assert!(vm.apply(|j| j.set_transit_priority(arm, Some(Mode::EarlyGreen))), "{:?}", vm.read(|j| j.refusal()));
    assert!(claim(&*vm, ClaimKind::SignalPriority).is_none(), "still loading");
    answer(&t, &fetcher, given(&facts(EASTWARD)));
    let found = claim(&*vm, ClaimKind::SignalPriority).expect("a signal priority claim");
    let said = format!("{:?}", found.said);
    assert!(said.contains("\"24\""), "{said}");
    let source = format!("{:?}", found.source);
    assert!(source.contains("STM") && source.contains("2026-09-01"), "{source}");
    sync::hub::reset();
}

#[test]
fn with_transit_off_no_transit_claim_is_offered() {
    sync::hub::reset();
    let (t, fetcher) = world("/street.html?street=1&project=p1");
    let (sheet, _) = open_street_with_store(t.ports.clone(), 1).expect("street 1");
    let vm = sheet.view_model();
    assert!(vm.apply(|e| e.add(kind_index("bus").unwrap(), 2) != 0));
    answer(&t, &fetcher, serde_json::json!({ "available": false }));
    assert!(claim(&*vm, ClaimKind::BusLane).is_none() && claim(&*vm, ClaimKind::BusStops).is_none());
    assert_eq!(vm.replaced(), None);
    sync::hub::reset();
}

/// What the adapter of `place` says once `facts` are the server's answer.
fn current(place: fn(&CityStore, u32) -> PlaceOnCity, uid: u32, facts: &UnitFacts) -> Option<TransitCopy> {
    let (t, fetcher) = world("/street.html?project=p1");
    let ports = crate::project::context::peek(t.ports.clone()).expect("p1");
    let store = CityStore::current(ports.storage.clone(), crate::project::context::area_of(&*ports.storage));
    let transit = place(&store, uid);
    crate::transit_facts(ports, crate::i18n_for(crate::shared::i18n::Locale::En), area(), transit.taker());
    assert_eq!(transit.current(), None, "nothing is known yet");
    answer(&t, &fetcher, given(facts));
    transit.current()
}

fn feed() -> Vec<FeedDate> {
    vec![FeedDate { feed: "f-stm".into(), version: "v1".into(), date: "2026-09-01".into() }]
}

#[test]
fn a_stop_is_placed_along_a_road_that_runs_against_the_stored_line() {
    let street = current(PlaceOnCity::street, 1, &facts(WESTWARD)).and_then(|c| c.street).expect("the street's facts");
    // the feed's `forward` is westward here, against the road: 5 departures in 3 hours are 167 hundredths
    let route = PlaceRoute {
        id: "r24".into(),
        reference: "24".into(),
        agency: "STM".into(),
        feed: Some("f-stm".into()),
        forward: false,
        backward: true,
        hourly: Some(([0; 6], [167, 0, 0, 0, 0, 0])),
    };
    assert_eq!(street.routes, [route]);
    assert_eq!(street.stops.len(), 1);
    let PlaceStop { along_mm, forward, ref feed, ref routes } = street.stops[0];
    assert_eq!((forward, feed.as_str(), routes.as_slice()), (false, "f-stm", &["r24".to_string()][..]));
    assert!((49_900..=50_100).contains(&along_mm), "50 m from the road's west end: {along_mm}");
    assert_eq!(street.sources, self::feed());
}

#[test]
fn a_street_no_route_uses_has_empty_facts_and_a_junction_names_the_streets_buses_arrive_by() {
    let none = current(PlaceOnCity::street, 3, &facts(EASTWARD)).expect("known");
    assert_eq!(none.street, Some(Default::default()));
    assert_eq!(current(PlaceOnCity::street, 99, &facts(EASTWARD)), None, "no such street: never known");
    assert_eq!(current(PlaceOnCity::junction, 99, &facts(EASTWARD)), None);
    let junction = current(PlaceOnCity::junction, 2, &facts(EASTWARD)).and_then(|c| c.junction).expect("the junction's facts");
    let key = crate::city::model::City::from_network(&network(), "Testville").street_key(1).expect("street 1 has a key");
    let route = ArmRoute { from: key, reference: "24".into(), feed: "f-stm".into(), agency: "STM".into() };
    assert_eq!((junction.routes, junction.sources), (vec![route], feed()));
}

// The claims panel draws again only for what it tracks.
#[test]
fn facts_that_arrive_late_reach_what_tracks_them() {
    let (t, fetcher) = world("/street.html?project=p1");
    let ports = crate::project::context::peek(t.ports.clone()).expect("p1");
    let store = CityStore::current(ports.storage.clone(), crate::project::context::area_of(&*ports.storage));
    let transit = PlaceOnCity::street(&store, 1);
    let owner = Owner::new();
    owner.with(|| {
        let taker = transit.taker();
        let routes = Memo::new(move |_| transit.current().and_then(|c| c.street).map(|s| s.routes.len()));
        assert_eq!(routes.get_untracked(), None);
        crate::transit_facts(ports, crate::i18n_for(crate::shared::i18n::Locale::En), area(), taker);
        assert_eq!(routes.get_untracked(), None, "made, with no answer yet");
        answer(&t, &fetcher, given(&facts(EASTWARD)));
        assert_eq!(routes.get_untracked(), Some(1));
    });
}
