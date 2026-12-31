use std::cell::RefCell;
use std::rc::Rc;

use cityloom_streetsmodel::{Control, Edge, Junction, Network, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone};
use cityloom_transitmodel::{
    JunctionFacts, OsmPassage, OsmRoute, Passage, Period, RouteFacts, SeasonDates, Source, StopFacts, StreetFacts, TravelTime, TurnKind, UnitFacts,
};
use leptos::prelude::Owner;
use serde_json::{Value, json};

use super::RESOURCES;
use super::model::Provider;
use super::vm::TransitVm;
use crate::city::store::CityStore;
use cityloom_util_place_model::area::Area;
use cityloom_util_ports_model::keys::TRANSIT_KEY;
use cityloom_util_ports_model::ports::{NoAnswer, Storage, TestPorts, TransitAnswer, TransitApi, test_ports_full};
use cityloom_util_text_model::i18n::Locale;
use cityloom_util_text_model::word_testing::{i18n_for, parity_problems};

const NONE: &str = "No timetable is available.";

fn area() -> Area {
    Area::new("Inland", 45.371, -74.078)
}

fn dated() -> Area {
    Area::new("Rimouski", 48.4489, -68.524).dated("2026-04-23")
}

fn key(area: &Area) -> String {
    format!("{TRANSIT_KEY}:{}", area.key())
}

/// One road of way 10, 200 m from west to east.
fn network() -> Network {
    let road = Road {
        edge: Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
        provenance: Provenance::of_ways([WayRef::new(10)]),
        against: Vec::new(),
        name: "Rue".to_owned(),
        road_type: RoadType::Local,
        zones: vec![Zone::whole(vec![])],
        points: vec![Point::new(100.0, 300.0), Point::new(300.0, 300.0)],
    };
    Network { roads: vec![road], ..Network::default() }
}

/// Route 24 along the road of `area`, with `departures` in the morning peak of each season.
fn facts(area: &Area, departures: &[u32]) -> UnitFacts {
    let at = |x: f64| area.bounds().frame().lon_lat(x, 300.0);
    let [lon, lat] = at(200.0);
    let mut seconds = [None; 6];
    seconds[0] = Some(40);
    UnitFacts {
        sources: vec![Source {
            feed: "f-stm".to_owned(),
            version: "abc".to_owned(),
            fetched: "2026-02-20".to_owned(),
            agencies: vec![],
            seasons: vec![
                SeasonDates { start: "2026-01-01".to_owned(), end: "2026-06-30".to_owned() },
                SeasonDates { start: "2026-07-01".to_owned(), end: "2026-12-31".to_owned() },
            ],
        }],
        streets: vec![StreetFacts {
            ways: vec![10],
            line: vec![at(100.0), at(300.0)],
            routes: vec![RouteFacts {
                source: 0,
                id: "24".to_owned(),
                short_name: "24".to_owned(),
                long_name: "Sherbrooke".to_owned(),
                agency: "STM".to_owned(),
                forward: Some(departures.iter().map(|&n| [n, 0, 0, 0, 0, 0]).collect()),
                backward: None,
            }],
            travel: vec![TravelTime { source: 0, forward: true, season: 0, seconds }],
            stops: vec![StopFacts {
                source: 0,
                id: "s1".to_owned(),
                name: "Sherbrooke / Peel".to_owned(),
                forward: true,
                lon,
                lat,
                routes: vec!["24".to_owned()],
            }],
            osm: vec![],
        }],
        junctions: vec![],
    }
}

fn given(stamp: &str, facts: &UnitFacts) -> Result<Vec<u8>, NoAnswer> {
    Ok(json!({ "stamp": stamp, "facts": facts }).to_string().into_bytes())
}

fn said(body: &str) -> Result<Vec<u8>, NoAnswer> {
    Ok(body.as_bytes().to_vec())
}

/// Ports whose storage holds the area's roads.
fn world(area: &Area) -> TestPorts {
    let t = test_ports_full();
    assert!(CityStore::for_area(t.ports.storage.clone(), area.clone()).keep_network(&network()));
    t
}

/// The view-model as a page makes it, given the files the tile index names.
fn page(t: &TestPorts, area: &Area) -> TransitVm {
    TransitVm::new(t.ports.clone(), area.clone(), vec!["data/metro/12_9.json".to_owned()], i18n_for(Locale::En))
}

/// Ports with facts of stamp `s1` kept for the area, as an earlier visit left them.
fn kept(area: &Area) -> TestPorts {
    let t = world(area);
    let vm = page(&t, area);
    vm.refresh();
    assert!(t.transit.answer(given("s1", &facts(area, &[12, 24]))));
    t
}

fn asked(t: &TestPorts) -> Value {
    let calls = t.transit.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    serde_json::from_str(&calls[0]).unwrap()
}

fn morning(vm: &TransitVm) -> Option<f64> {
    vm.street(RoadId(1)).and_then(|s| s.routes[0].buses_per_hour).map(|(forward, _)| forward[0])
}

#[test]
fn the_transit_ftl_files_have_the_same_messages_and_variables() {
    assert_eq!(parity_problems(RESOURCES.en, RESOURCES.fr), Vec::<String>::new());
}

#[test]
fn reads_the_facts_of_a_fixture_area_through_the_ports() {
    let area = area();
    let t = world(&area);
    let vm = page(&t, &area);
    assert_eq!((vm.street(RoadId(1)), vm.notice()), (None, None), "nothing said before an answer");
    vm.refresh();
    assert_eq!(asked(&t), json!({ "area": "montreal", "tiles": ["12_9"] }));
    assert!(t.transit.answer(given("s1", &facts(&area, &[12]))));

    let street = vm.street(RoadId(1)).unwrap();
    assert_eq!(street.provider, Provider::Feed);
    assert_eq!(
        street.routes.iter().map(|r| (r.reference.as_str(), r.name.as_str(), r.forward, r.backward)).collect::<Vec<_>>(),
        [("24", "Sherbrooke", true, false)]
    );
    assert_eq!(Period::ALL[0].buses_per_hour(12), 4.0);
    assert_eq!(morning(&vm), Some(4.0));
    assert_eq!(street.travel[0].seconds[0], Some(40));
    assert_eq!(street.stops.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Sherbrooke / Peel"]);
    assert_eq!(street.routes[0].source.as_ref().map(|s| s.date.as_str()), Some("2026-02-20"));
    assert_eq!(vm.junction(NodeId(1)), None);
    assert_eq!(vm.notice(), None);
    let stored: Value = serde_json::from_str(&t.storage.recall(&key(&area)).unwrap()).unwrap();
    assert_eq!(stored["stamp"], "s1");
    assert_eq!(serde_json::from_value::<UnitFacts>(stored["facts"].clone()).unwrap(), facts(&area, &[12]));
}

#[test]
fn a_dated_area_is_asked_by_position_and_date() {
    let area = dated();
    let t = world(&area);
    let vm = page(&t, &area);
    vm.refresh();
    assert_eq!(asked(&t), json!({ "lat": 48.4489, "lon": -68.524, "data": "2026-04-23" }));
    assert!(t.transit.answer(given("s1", &facts(&area, &[12]))));
    assert_eq!(morning(&vm), Some(4.0));
    page(&t, &area).refresh();
    assert_eq!(asked(&t), json!({ "lat": 48.4489, "lon": -68.524, "data": "2026-04-23", "have": "s1" }));
}

// A tab still on an older build drops the fields it does not know and keeps the rest under the server's new stamp.
#[test]
fn facts_kept_by_a_build_of_another_format_are_shown_but_asked_for_in_full() {
    let area = area();
    for version in [None, Some(cityloom_transitmodel::FACTS_VERSION - 1)] {
        let t = kept(&area);
        let mut stored: Value = serde_json::from_str(&t.storage.recall(&key(&area)).unwrap()).unwrap();
        assert_eq!(stored["version"], cityloom_transitmodel::FACTS_VERSION);
        match version {
            Some(version) => stored["version"] = version.into(),
            None => drop(stored.as_object_mut().unwrap().remove("version")),
        }
        assert!(t.storage.remember(&key(&area), &stored.to_string()));
        let vm = page(&t, &area);
        assert!(vm.known(), "still shown");
        vm.refresh();
        assert_eq!(asked(&t), json!({ "area": "montreal", "tiles": ["12_9"] }));
    }
}

#[test]
fn the_tiles_asked_are_the_names_each_once_and_four_at_most() {
    let t = test_ports_full();
    let toronto = cityloom_util_place_model::area::metro("toronto").unwrap().start();
    let tiles = ["data/metro-toronto/1_1.json", "1_2", "data/metro-toronto/1_1.json", "2_1", "2_2", "3_3"].map(str::to_owned).to_vec();
    TransitVm::new(t.ports.clone(), toronto, tiles, i18n_for(Locale::En)).refresh();
    assert_eq!(asked(&t), json!({ "area": "toronto", "tiles": ["1_1", "1_2", "2_1", "2_2"] }));
}

#[test]
fn with_no_tile_nothing_is_asked_and_it_says_no_timetable() {
    let area = area();
    let t = world(&area);
    let vm = TransitVm::new(t.ports.clone(), area, vec![], i18n_for(Locale::En));
    vm.refresh();
    assert!(t.transit.calls().is_empty());
    assert_eq!(vm.notice().as_deref(), Some(NONE));
}

// Until facts are held, nothing is known of any street: that is not that no route uses it.
#[test]
fn facts_are_known_once_an_answer_or_a_kept_copy_is_held() {
    let area = area();
    let t = world(&area);
    let vm = page(&t, &area);
    assert!(!vm.known(), "nothing kept");
    vm.refresh();
    assert!(!vm.known(), "still loading");
    assert!(t.transit.answer(Err(NoAnswer)));
    assert!(!vm.known(), "none came");
    vm.refresh();
    assert!(t.transit.answer(given("s1", &facts(&area, &[12, 24]))));
    assert!(vm.known(), "answered");
    assert!(page(&t, &area).known(), "kept");
    vm.refresh();
    assert!(t.transit.answer(said(r#"{"available":false}"#)));
    assert!(!vm.known(), "the server has none");
}

#[test]
fn kept_facts_show_offline() {
    let area = area();
    let t = kept(&area);
    let vm = page(&t, &area);
    assert_eq!(morning(&vm), Some(4.0), "before any answer");
    vm.refresh();
    assert_eq!(asked(&t)["have"], "s1");
    assert!(t.transit.answer(Err(NoAnswer)));
    assert_eq!(morning(&vm), Some(4.0));
}

#[test]
fn the_figures_are_of_todays_season() {
    let area = area();
    let t = kept(&area);
    // 2026-10-01
    t.storage.set_now(1_790_812_800_000);
    assert_eq!(morning(&page(&t, &area)), Some(8.0));
}

#[test]
fn a_new_version_replaces_the_kept_facts() {
    let area = area();
    let t = kept(&area);
    let vm = page(&t, &area);
    vm.refresh();
    assert!(t.transit.answer(given("s2", &facts(&area, &[24]))));
    assert_eq!(morning(&vm), Some(8.0));
    assert_eq!(morning(&page(&t, &area)), Some(8.0));
    page(&t, &area).refresh();
    assert_eq!(asked(&t)["have"], "s2");
}

#[test]
fn unchanged_keeps_them() {
    let area = area();
    let t = kept(&area);
    let before = t.storage.recall(&key(&area));
    let vm = page(&t, &area);
    vm.refresh();
    assert!(t.transit.answer(said(r#"{"unchanged":true}"#)));
    assert_eq!((morning(&vm), vm.notice()), (Some(4.0), None));
    assert_eq!(t.storage.recall(&key(&area)), before);
}

#[test]
fn available_false_drops_them_and_says_no_timetable() {
    let area = area();
    let t = kept(&area);
    let vm = page(&t, &area);
    vm.refresh();
    assert!(t.transit.answer(said(r#"{"available":false}"#)));
    assert_eq!((morning(&vm), vm.notice().as_deref()), (None, Some(NONE)));
    assert_eq!(t.storage.recall(&key(&area)).unwrap_or_default(), "");
    let again = page(&t, &area);
    again.refresh();
    assert_eq!(asked(&t).get("have"), None);
}

#[test]
fn a_failed_ask_keeps_them_without_a_notice() {
    let area = area();
    let t = kept(&area);
    let vm = page(&t, &area);
    vm.refresh();
    assert!(t.transit.answer(Err(NoAnswer)));
    assert_eq!((morning(&vm), vm.notice()), (Some(4.0), None));
}

#[test]
fn a_failed_ask_with_nothing_kept_says_no_timetable_in_the_pages_language() {
    let area = area();
    for (answer, locale, words) in [(Err(NoAnswer), Locale::En, NONE), (said("<html>"), Locale::FrCa, "Aucun horaire n’est disponible.")] {
        let t = world(&area);
        let vm = TransitVm::new(t.ports.clone(), area.clone(), vec!["12_9".to_owned()], i18n_for(locale));
        vm.refresh();
        assert!(t.transit.answer(answer));
        assert_eq!(vm.notice().as_deref(), Some(words));
    }
}

#[test]
fn facts_of_no_timetable_say_so() {
    let area = area();
    let t = world(&area);
    let vm = page(&t, &area);
    vm.refresh();
    assert!(t.transit.answer(given("s1", &UnitFacts::default())));
    assert_eq!(vm.notice().as_deref(), Some(NONE));
    assert_eq!(page(&t, &area).notice().as_deref(), Some(NONE), "kept");
}

#[test]
fn there_is_a_timetable_once_facts_with_a_feed_come() {
    let area = area();
    let t = world(&area);
    let vm = page(&t, &area);
    assert!(!vm.timetable(), "before any answer");
    let route = OsmRoute { id: 7, reference: "2".to_owned(), name: "Rue".to_owned(), operator: "STM".to_owned(), forward: true, backward: true };
    let street = StreetFacts { osm: vec![route], ..street_at(&area, 10, (100.0, 300.0), (300.0, 300.0)) };
    vm.refresh();
    assert!(t.transit.answer(given("s1", &UnitFacts { streets: vec![street], ..UnitFacts::default() })));
    assert!(vm.street(RoadId(1)).is_some() && !vm.timetable(), "OpenStreetMap's routes alone are no timetable");
    vm.refresh();
    assert!(t.transit.answer(given("s2", &facts(&area, &[12]))));
    assert!(vm.timetable());
}

#[test]
fn kept_facts_that_do_not_parse_are_asked_again() {
    let area = area();
    let t = world(&area);
    assert!(t.storage.remember(&key(&area), r#"{"stamp":"s1","facts":{"streets":1}}"#));
    let vm = page(&t, &area);
    assert_eq!((vm.street(RoadId(1)), vm.notice()), (None, None));
    assert_eq!(t.storage.recall(&key(&area)).as_deref(), Some(""), "removed");
    vm.refresh();
    assert_eq!(asked(&t).get("have"), None);
}

#[test]
fn a_refused_write_still_shows_the_facts() {
    let area = area();
    let t = world(&area);
    t.storage.refuse(&key(&area));
    let vm = page(&t, &area);
    vm.refresh();
    assert!(t.transit.answer(given("s1", &facts(&area, &[12]))));
    assert_eq!((morning(&vm), vm.notice()), (Some(4.0), None));
    assert_eq!(t.storage.recall(&key(&area)), None);
}

/// A server whose calls a test answers in any order.
#[derive(Default)]
struct OutOfOrder(RefCell<Vec<Option<TransitAnswer>>>);

impl TransitApi for OutOfOrder {
    fn ask(&self, _: &str, done: TransitAnswer) {
        self.0.borrow_mut().push(Some(done));
    }
}

impl OutOfOrder {
    fn answer(&self, call: usize, result: Result<Vec<u8>, NoAnswer>) {
        let done = self.0.borrow_mut()[call].take().unwrap();
        done(result);
    }
}

#[test]
fn an_ask_never_answered_does_not_stop_the_next_and_a_late_answer_does_not_undo_it() {
    let area = area();
    let mut t = world(&area);
    let server = Rc::new(OutOfOrder::default());
    t.ports.transit = server.clone();
    let vm = page(&t, &area);
    vm.refresh();
    vm.refresh();
    server.answer(1, given("s2", &facts(&area, &[24])));
    assert_eq!(morning(&vm), Some(8.0));
    server.answer(0, given("s1", &facts(&area, &[12])));
    assert_eq!(morning(&vm), Some(8.0));
    vm.refresh();
    server.answer(2, given("s3", &facts(&area, &[36])));
    assert_eq!(morning(&vm), Some(12.0));
}

/// Two asks of a new page, to be answered in any order.
fn two_asks(area: &Area) -> (TestPorts, Rc<OutOfOrder>, TransitVm) {
    let mut t = world(area);
    let server = Rc::new(OutOfOrder::default());
    t.ports.transit = server.clone();
    let vm = page(&t, area);
    vm.refresh();
    vm.refresh();
    (t, server, vm)
}

#[test]
fn an_earlier_answer_is_taken_when_a_later_ask_failed() {
    let area = area();
    let (_t, server, vm) = two_asks(&area);
    server.answer(1, Err(NoAnswer));
    assert_eq!(vm.notice().as_deref(), Some(NONE));
    server.answer(0, given("s1", &facts(&area, &[12])));
    assert_eq!((morning(&vm), vm.notice()), (Some(4.0), None));
}

#[test]
fn earlier_facts_do_not_return_after_a_later_answer_of_none() {
    let area = area();
    let (t, server, vm) = two_asks(&area);
    server.answer(1, said(r#"{"available":false}"#));
    server.answer(0, given("s1", &facts(&area, &[12])));
    assert_eq!((morning(&vm), vm.notice().as_deref()), (None, Some(NONE)));
    assert_eq!(t.storage.recall(&key(&area)), None);
}

#[test]
fn a_body_that_is_none_of_the_three_answers_keeps_what_is_kept() {
    let area = area();
    let t = kept(&area);
    let before = t.storage.recall(&key(&area));
    for body in ["{}", r#"{"stamp":"s2"}"#, r#"{"unchanged":false}"#, r#"{"available":true}"#, r#"{"stamp":"s2","facts":{"streets":1}}"#] {
        let vm = page(&t, &area);
        vm.refresh();
        assert!(t.transit.answer(said(body)));
        assert_eq!((morning(&vm), vm.notice()), (Some(4.0), None), "{body}");
        assert_eq!(t.storage.recall(&key(&area)), before, "{body}");
    }
}

#[test]
fn facts_that_come_later_clear_the_notice() {
    let area = area();
    for none in [said(r#"{"available":false}"#), Err(NoAnswer)] {
        let t = world(&area);
        let vm = page(&t, &area);
        vm.refresh();
        assert!(t.transit.answer(none));
        assert_eq!(vm.notice().as_deref(), Some(NONE));
        vm.refresh();
        assert!(t.transit.answer(given("s1", &facts(&area, &[12]))));
        assert_eq!((morning(&vm), vm.notice()), (Some(4.0), None));
        assert_eq!(morning(&page(&t, &area)), Some(4.0), "kept");
    }
}

#[test]
fn a_refused_write_drops_the_older_kept_facts() {
    let area = area();
    let t = kept(&area);
    let vm = page(&t, &area);
    vm.refresh();
    // as a full storage: nothing may grow
    t.storage.hold_at_most(t.storage.held());
    assert!(t.transit.answer(given("a-much-longer-stamp", &facts(&area, &[24, 24]))));
    assert_eq!(morning(&vm), Some(8.0));
    assert_eq!(t.storage.recall(&key(&area)).as_deref(), Some(""));
}

#[test]
fn an_answer_after_the_view_model_is_gone_is_ignored() {
    let area = area();
    let t = world(&area);
    let owner = Owner::new();
    let vm = owner.with(|| page(&t, &area));
    vm.refresh();
    owner.cleanup();
    assert!(t.transit.answer(given("s1", &facts(&area, &[12]))));
    assert_eq!(t.storage.recall(&key(&area)), None);
    vm.refresh();
    assert!(t.transit.calls().is_empty());
}

/// A stored street of `way` from `from` to `to`, in metres from the south-west corner of `area`'s box, with nothing on it.
fn street_at(area: &Area, way: i64, from: (f64, f64), to: (f64, f64)) -> StreetFacts {
    let at = |(x, y): (f64, f64)| area.bounds().frame().lon_lat(x, y);
    StreetFacts { ways: vec![way], line: vec![at(from), at(to)], routes: vec![], travel: vec![], stops: vec![], osm: vec![] }
}

/// A junction at `node` that the feed's route 24 goes straight through, from way `from` to way `to`.
fn passed(node: i64, from: i64, to: i64) -> JunctionFacts {
    let passage = Passage {
        source: 0,
        route: "24".to_owned(),
        from_ways: vec![from],
        to_ways: vec![to],
        turn: TurnKind::Straight,
        from_forward: false,
        to_forward: false,
        departures: Vec::new(),
    };
    JunctionFacts { node, routes: vec![passage], osm: vec![] }
}

/// A junction at `node` with a route of OpenStreetMap's, which names no way.
fn mapped(node: i64) -> JunctionFacts {
    JunctionFacts { node, routes: vec![], osm: vec![OsmPassage { id: 7, reference: "2".to_owned() }] }
}

/// The streets (by way) and junctions (by node) kept for `area`.
fn stored(t: &TestPorts, area: &Area) -> (Vec<i64>, Vec<i64>, usize) {
    let value: Value = serde_json::from_str(&t.storage.recall(&key(area)).unwrap()).unwrap();
    let facts: UnitFacts = serde_json::from_value(value["facts"].clone()).unwrap();
    (facts.streets.iter().map(|s| s.ways[0]).collect(), facts.junctions.iter().map(|j| j.node).collect(), facts.sources.len())
}

#[test]
fn only_the_facts_of_the_area_are_kept() {
    let area = area();
    let t = test_ports_full();
    let mut network = network();
    let provenance = Provenance::of_nodes([NodeRef::new(501)]);
    network.junctions = vec![Junction { id: NodeId(1), provenance, position: Point::new(100.0, 300.0), junction: true, control: Control::None }];
    assert!(CityStore::for_area(t.ports.storage.clone(), area.clone()).keep_network(&network));
    let mut all = facts(&area, &[12]);
    all.streets.extend([
        // across the box, both of its points outside
        street_at(&area, 11, (-500.0, 400.0), (1500.0, 400.0)),
        // within the margin, and past it
        street_at(&area, 12, (880.0, 300.0), (890.0, 300.0)),
        street_at(&area, 13, (950.0, 300.0), (990.0, 300.0)),
        street_at(&area, 99, (3000.0, 3000.0), (3200.0, 3000.0)),
    ]);
    all.junctions = vec![passed(500, 10, 77), passed(502, 77, 11), passed(503, 99, 13), mapped(501), mapped(504)];
    let vm = page(&t, &area);
    vm.refresh();
    assert!(t.transit.answer(given("s1", &all)));
    assert_eq!(stored(&t, &area), (vec![10, 11, 12], vec![500, 502, 501], 1));
    assert_eq!(morning(&vm), Some(4.0));
    assert!(vm.junction(NodeId(1)).is_some());
}

#[test]
fn an_area_with_no_street_of_a_loaded_timetable_does_not_say_there_is_none() {
    let area = area();
    let t = world(&area);
    let mut far = facts(&area, &[12]);
    far.streets = vec![street_at(&area, 99, (3000.0, 3000.0), (3200.0, 3000.0))];
    let vm = page(&t, &area);
    vm.refresh();
    assert!(t.transit.answer(given("s1", &far)));
    assert_eq!(vm.notice(), None);
    assert_eq!(stored(&t, &area), (vec![], vec![], 1));
    assert_eq!(page(&t, &area).notice(), None);
}

#[test]
fn facts_are_confirmed_only_once_the_server_answers_for_them() {
    let area = area();
    let t = kept(&area);
    for answer in [given("s2", &facts(&area, &[3, 6])), said(r#"{"unchanged":true}"#)] {
        let vm = page(&t, &area);
        assert!(vm.known() && !vm.confirmed(), "kept, not asked");
        vm.refresh();
        assert!(!vm.confirmed(), "pending");
        assert!(t.transit.answer(Err(NoAnswer)));
        assert!(vm.known() && !vm.confirmed(), "failed");
        vm.refresh();
        assert!(t.transit.answer(answer));
        assert!(vm.confirmed());
        // a later ask that fails takes nothing back
        vm.refresh();
        assert!(t.transit.answer(Err(NoAnswer)));
        assert!(vm.confirmed());
    }
}

#[test]
fn an_answer_of_no_facts_takes_back_what_was_confirmed() {
    let area = area();
    let t = kept(&area);
    let vm = page(&t, &area);
    vm.refresh();
    assert!(t.transit.answer(said(r#"{"unchanged":true}"#)));
    assert!(vm.confirmed());
    vm.refresh();
    assert!(t.transit.answer(said(r#"{"available":false}"#)));
    assert!(!vm.confirmed() && !vm.known());
}
