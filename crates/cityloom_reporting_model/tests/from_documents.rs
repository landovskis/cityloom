//! A report built from stored documents, as the server holds them: no browser and no view-model.

use std::collections::BTreeMap;
use std::rc::Rc;

use cityloom_city_model::city::store::CityStore;
use cityloom_report::{Block, ReportData};
use cityloom_reporting_model::reporting::from_documents::{BuildError, Documents, build};
use cityloom_shared_model::shared::area::Area;
use cityloom_shared_model::shared::i18n::Locale;
use cityloom_shared_model::shared::ports::{MemoryStorage, Storage};
use cityloom_shared_model::shared::units::Units;
use cityloom_standards_model::standards::model::Standards;
use cityloom_standards_model::standards::per_project::{self, Kept, OwnCopy};
use cityloom_streetsmodel::{
    Control, Direction, Edge, Junction, Lane, LaneKind, Network, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone, with_importer,
};

fn bendville() -> Area {
    Area::new("Bendville", 45.5, -73.6)
}

/// One street of two driving lanes, 100 m long.
fn network() -> Network {
    let node = |id: u32, x_m| Junction {
        id: NodeId(id),
        provenance: Provenance::of_nodes([NodeRef::new(id as i64)]),
        position: Point::new(x_m, 0.0),
        junction: false,
        control: Control::None,
    };
    let lane = |way| Lane {
        tracks: Vec::new(),
        ways: Vec::new(),
        kind: LaneKind::Driving,
        direction: way,
        width_m: 3.0,
        buffer_type: None,
        windows: vec![],
        shape: vec![],
    };
    Network {
        ways: Vec::new(),
        left_hand: false,
        corridors: vec![],
        junctions: vec![node(1, 0.0), node(2, 100.0)],
        roads: vec![Road {
            edge: Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
            provenance: Provenance::of_ways([WayRef::new(7)]),
            against: Vec::new(),
            name: "Bend Street".into(),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(vec![lane(Direction::Forward), lane(Direction::Backward)])],
            points: vec![Point::new(0.0, 0.0), Point::new(100.0, 0.0)],
        }],
    }
}

/// A browser's storage holding Bendville, after `with` has worked on it.
fn records(with: impl FnOnce(&CityStore, &MemoryStorage)) -> BTreeMap<String, String> {
    let storage = Rc::new(MemoryStorage::default());
    let store = CityStore::for_area(storage.clone(), bendville());
    // The checksum of a tile, which says which importer made it: without it every edit reads as out of date.
    assert!(store.keep_network_from(&network(), Some(&with_importer("ab12"))));
    with(&store, &storage);
    storage.keys().into_iter().filter_map(|k| storage.recall(&k).map(|v| (k, v))).collect()
}

fn narrow(store: &CityStore) {
    let mut street = store.open().street_editor(1, 0).expect("Bendville has its street").snapshot();
    street.segments[0].width_mm -= 100;
    street.segments[1].width_mm += 100;
    assert!(store.write_street(1, street));
    assert_eq!(store.open().view(0).edited, 1, "the edit is kept");
}

fn winter_rules(storage: &MemoryStorage) {
    let own = OwnCopy { uid: "u1".into(), name: "Winter rules".into(), standards: Standards::default(), source: None };
    assert!(per_project::keep(storage, &Kept::Own(Box::new(own))).is_ok());
}

fn documents(records: BTreeMap<String, String>) -> Documents {
    Documents { area: bendville(), records, locale: Locale::En, units: Units::Metres, region: 0, routes: Vec::new() }
}

fn text(data: &ReportData) -> String {
    serde_json::to_string(data).expect("a report is JSON")
}

/// How many places the summary's table says were edited.
fn edited(data: &ReportData) -> String {
    let rows = data.pages[1].iter().find_map(|b| if let Block::Table { rows, .. } = b { Some(rows) } else { None });
    rows.expect("the summary has a table")[1][1].clone()
}

#[test]
fn a_report_is_built_from_stored_documents() {
    let mut given = documents(records(|store, _| narrow(store)));
    let (data, city) = build(&given, "9.9.9", 1_793_966_400_000).expect("a report");
    assert_eq!(city, "Bendville");
    assert_eq!(data.lang, "en");
    assert_eq!(edited(&data), "1");
    assert!(text(&data).contains("9.9.9") && text(&data).contains("Design review report"), "{}", text(&data));

    given.locale = Locale::FrCa;
    let (data, _) = build(&given, "9.9.9", 0).expect("a report");
    assert_eq!(data.lang, "fr-CA");
    assert!(!text(&data).contains("Design review report"), "{}", text(&data));
}

#[test]
fn no_network_is_an_error() {
    assert_eq!(build(&documents(BTreeMap::new()), "1", 0).err(), Some(BuildError::NoStreets));
}

#[test]
fn a_profile_does_not_outlive_its_report() {
    let with = documents(records(|_, storage| winter_rules(storage)));
    let without = documents(records(|_, _| {}));
    assert!(text(&build(&with, "1", 0).expect("a report").0).contains("Winter rules"));
    assert!(!text(&build(&without, "1", 0).expect("a report").0).contains("Winter rules"));
}

/// A report that left out what it could not read would differ from the map, so none is built.
#[test]
fn a_newer_or_damaged_document_builds_no_report() {
    let whole = records(|store, storage| {
        narrow(store);
        winter_rules(storage);
    });
    let network_key = whole.keys().find(|k| k.starts_with("cityloom-network:")).expect("the network is kept").clone();
    for bad in ["{not json", r#"{"version":999}"#] {
        for key in [network_key.as_str(), "cityloom-edits", "cityloom-restrictions", "cityloom-project-standards"] {
            let mut kept = whole.clone();
            kept.insert(key.into(), bad.into());
            assert_eq!(build(&documents(kept), "1", 0).err(), Some(BuildError::Unreadable), "{key} {bad}");
        }
    }
}

/// A project from before it kept a profile of its own follows the browser's, which must then be readable; one that
/// keeps its own does not read it.
#[test]
fn the_browsers_standards_matter_only_to_a_project_without_its_own() {
    let older = records(|_, _| {});
    let own = records(|_, storage| winter_rules(storage));
    for bad in ["{not json", r#"{"version":999}"#] {
        let mut kept = older.clone();
        kept.insert("cityloom-standards".into(), bad.into());
        assert_eq!(build(&documents(kept), "1", 0).err(), Some(BuildError::Unreadable), "{bad}");
        let mut kept = own.clone();
        kept.insert("cityloom-standards".into(), bad.into());
        assert!(build(&documents(kept), "1", 0).is_ok(), "{bad}");
    }
}

/// An empty text is a document that was never written.
#[test]
fn an_empty_document_is_none() {
    let mut kept = records(|_, _| {});
    for key in ["cityloom-edits", "cityloom-restrictions", "cityloom-project-standards", "cityloom-standards"] {
        kept.insert(key.into(), String::new());
    }
    assert!(build(&documents(kept), "1", 0).is_ok());
}
