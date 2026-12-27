//! `city::store` tests that open a project's pages: which area a project names is the project slice's.

use std::rc::Rc;

use cityloom_streetsmodel::Network;

use crate::city::store::{AREA_KEY, CityStore};
use crate::shared::area::{Area, default_area};
use crate::shared::ports::{MemoryStorage, Storage, test_ports};

/// Keeps `network` as the tiles of this build's importer make it (a checksum with its `+i<N>`), so a record
/// written over it is fresh.
fn fresh(store: &CityStore, network: &Network) -> bool {
    store.keep_network_from(network, Some(&cityloom_streetsmodel::with_importer("test")))
}

/// Root storage listing one project, `p1`, whose record names the area `area` (an `Area::to_query`, or anything);
/// and that project's storage.
fn listed(area: &str, placeholder: bool) -> (Rc<MemoryStorage>, Rc<dyn Storage>) {
    use crate::project::model::Project;
    use crate::project::store::PROJECTS_KEY;
    let (_, _, root) = test_ports();
    let project = Project { id: "p1".into(), name: "Here".into(), area: area.into(), created_at: "2027-01-15T08:00:00.000Z".into(), placeholder };
    assert!(root.remember(PROJECTS_KEY, &serde_json::json!({"version": 1, "projects": [project]}).to_string()));
    let scoped: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(root.clone(), "p1"));
    (root, scoped)
}

fn mile_end() -> Area {
    Area::new("Mile End, Montréal", 45.5265, -73.597)
}

fn tiny_network() -> Network {
    use cityloom_streetsmodel::{Control, Direction, Edge, Junction, Lane, LaneKind, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone};
    let node = |id: u32, x_m, junction| Junction {
        buses: Vec::new(),
        id: NodeId(id),
        provenance: Provenance::of_nodes([NodeRef::new(id as i64)]),
        position: Point::new(x_m, 0.0),
        junction,
        control: Control::None,
    };
    let lane = |kind, way| Lane { tracks: Vec::new(), ways: Vec::new(), kind, direction: way, width_m: 3.0, buffer_type: None, windows: vec![], shape: vec![] };
    Network {
        bus_routes: Vec::new(),
        ways: Vec::new(),
        left_hand: false,
        corridors: vec![],
        junctions: vec![node(1, 0.0, false), node(2, 100.0, false)],
        roads: vec![Road {
            buses: Vec::new(),
            edge: Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
            provenance: Provenance::of_ways([WayRef::new(7)]),
            against: Vec::new(),
            name: "Only Street".into(),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(vec![lane(LaneKind::Driving, Direction::Forward), lane(LaneKind::Driving, Direction::Backward)])],
            points: vec![Point::new(0.0, 0.0), Point::new(100.0, 0.0)],
        }],
    }
}

#[test]
fn a_project_s_pages_open_the_area_its_record_names() {
    // The record names Mile End and the project's own area key was never written: Mile End, not the default.
    let (root, scoped) = listed(&mile_end().to_query(), false);
    assert_eq!(scoped.recall(AREA_KEY), None);
    assert_eq!(CityStore::current_area(&*scoped, crate::project::context::area_of(&*scoped)), mile_end());
    assert_eq!(CityStore::current(scoped.clone(), crate::project::context::area_of(&*scoped)).area(), &mile_end());
    // the record wins over an area key that says something else
    assert!(scoped.remember(AREA_KEY, &Area::new("Elsewhere", 45.4, -73.7).to_query()));
    assert_eq!(CityStore::current_area(&*scoped, crate::project::context::area_of(&*scoped)), mile_end());
    // the root storage belongs to no project: it reads its own key, as before
    let root: Rc<dyn Storage> = root;
    assert_eq!(CityStore::current_area(&*root, crate::project::context::area_of(&*root)), default_area());
}

#[test]
fn a_project_whose_record_is_a_placeholder_unreadable_or_gone_opens_its_area_key_else_the_default() {
    for (area, placeholder) in [(mile_end().to_query(), true), ("area=nonsense".to_string(), false)] {
        let (_, scoped) = listed(&area, placeholder);
        assert_eq!(CityStore::current_area(&*scoped, crate::project::context::area_of(&*scoped)), default_area(), "{area} {placeholder}");
        let kept = Area::new("Verdun", 45.45, -73.57);
        assert!(scoped.remember(AREA_KEY, &kept.to_query()));
        assert_eq!(CityStore::current_area(&*scoped, crate::project::context::area_of(&*scoped)), kept, "{area} {placeholder}");
    }
    // a project that is not listed (deleted since)
    let (_, _, root) = test_ports();
    let scoped: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(root, "gone"));
    assert_eq!(CityStore::current_area(&*scoped, crate::project::context::area_of(&*scoped)), default_area());
}

#[test]
fn pages_open_the_area_that_was_chosen_and_the_default_before_one_is() {
    let (ports, _, storage) = test_ports();
    assert_eq!(CityStore::current_area(&*storage, crate::project::context::area_of(&*storage)), default_area());
    let chosen = Area::new("Testville", 1.0, 2.0);
    assert!(CityStore::choose(&*storage, &chosen));
    assert_eq!(CityStore::current_area(&*storage, crate::project::context::area_of(&*storage)), chosen);
    // its roads are not kept yet: the pages have its city, with no places in it
    let store = CityStore::current(ports.storage.clone(), crate::project::context::area_of(&*ports.storage));
    assert_eq!(store.area(), &chosen);
    assert!(!store.has_network());
    assert_eq!(store.open().view(0).places, 0);
    fresh(&store, &tiny_network());
    assert_eq!(CityStore::current(ports.storage.clone(), crate::project::context::area_of(&*ports.storage)).open().view(0).name, "Testville");
    storage.remember(AREA_KEY, "area=nonsense");
    assert_eq!(CityStore::current_area(&*storage, crate::project::context::area_of(&*storage)), default_area());
}

#[test]
fn what_an_older_visit_kept_as_the_sample_city_is_the_default_area_now() {
    let (ports, _, storage) = test_ports();
    storage.remember(AREA_KEY, "sample");
    assert_eq!(CityStore::current_area(&*storage, crate::project::context::area_of(&*storage)), default_area());
    assert_eq!(CityStore::current(ports.storage.clone(), crate::project::context::area_of(&*ports.storage)).area(), &default_area());
}
