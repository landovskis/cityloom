//! The report the map downloads and the one built from the same stored documents are the same report.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::map::MapTransit;
use crate::map::vm::MapVm;
use crate::reporting::ReportVm;
use crate::restriction::fixtures::{bendville, bent_midpoint, bent_store, square};
use crate::restriction::model::Rule;
use crate::restriction::store::RestrictionStore;
use crate::standards::per_project::{self, Kept, OwnCopy};
use cityloom_transitmodel::map::MapStreet;
use cityloom_transitmodel::routes::{RouteRead, RouteRun};
use cityloom_util_ports_model::ports::{MemoryStorage, Ports, Storage, test_ports};
use cityloom_util_text_model::i18n::Locale;
use cityloom_util_text_model::units::Units;

const NOW: u64 = 1_793_966_400_000;

/// A route along the city's street, both ways. The map is handed these through its transit port; a report built from
/// documents is given them beside the documents.
fn routes() -> Vec<RouteRead> {
    let runs = vec![RouteRun { street: 1, forward: true }, RouteRun { street: 1, forward: false }];
    vec![RouteRead { name: "R77".into(), agency: "STM".into(), runs, turns: Vec::new(), stops: Vec::new() }]
}

struct Transit;

impl MapTransit for Transit {
    fn notice(&self) -> Option<String> {
        None
    }

    fn routes(&self) -> Rc<Vec<RouteRead>> {
        Rc::new(routes())
    }

    fn timetable(&self) -> bool {
        true
    }

    fn street(&self, _: u32) -> Option<MapStreet> {
        None
    }
}

/// A browser's storage holding a city with an edit, an area rule that the street breaks and a profile of its own.
fn worked_on() -> Rc<MemoryStorage> {
    let storage = Rc::new(MemoryStorage::default());
    storage.set_now(NOW);
    let store = bent_store(storage.clone());
    let checksum = cityloom_streetsmodel::with_importer("ab12");
    assert!(store.keep_network_from(&store.network().expect("Bendville's roads are kept"), Some(&checksum)));
    let mut street = store.open().street_editor(1, 0).expect("Bendville has its street").snapshot();
    street.segments[0].width_mm -= 100;
    street.segments[1].width_mm += 100;
    assert!(store.write_street(1, street));
    assert_eq!(store.open().view(0).edited, 1, "the edit is kept");
    let (_, at) = bent_midpoint(&store);
    assert!(RestrictionStore::new(storage.clone()).add("Old town", Rule::CarFree, square(at, 0.001)).is_some());
    let own = OwnCopy { uid: "u1".into(), name: "Winter rules".into(), standards: Default::default(), source: None };
    assert!(per_project::keep(&*storage, &Kept::Own(Box::new(own))).is_ok());
    storage
}

#[test]
fn the_map_and_the_documents_give_the_same_report() {
    for locale in [Locale::En, Locale::FrCa] {
        for units in [Units::Metres, Units::Feet] {
            let storage = worked_on();
            let ports = Ports { storage: storage.clone(), ..test_ports().0 };
            crate::standards::store::activate(storage.clone());
            let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
            let map = MapVm::new(ports.clone(), i18n.clone());
            map.set_units(units);
            map.set_transit(Rc::new(Transit));
            let report = ReportVm::new(ports, i18n, "9.9.9", Box::new(move |f| map.with_report_input(|input| f(input))));

            let records: BTreeMap<String, String> = storage.keys().into_iter().filter_map(|k| storage.recall(&k).map(|v| (k, v))).collect();
            let documents = crate::reporting::from_documents::Documents { area: bendville(), records, locale, units, region: 0, routes: routes() };
            let (built, city) = crate::reporting::from_documents::build(&documents, "9.9.9", NOW).expect("a report");

            assert_eq!(city, "Bendville");
            // the report under comparison holds the rule, the profile and the route
            let json = serde_json::to_string(&built).expect("a report is JSON");
            for held in ["Old town", "Winter rules", "R77"] {
                assert!(json.contains(held), "{held}: {json}");
            }
            assert_eq!(built, report.report_data(), "{locale:?} {units:?}");
        }
    }
}
