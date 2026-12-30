//! A map open on a deleted project: `project` frees the streets, and `map`, a later slice, reads again.

use std::rc::Rc;

use cityloom_streetsmodel::Network;

use crate::city::store::CityStore;
use crate::map::vm::MapVm;
use crate::project::ProjectStore;
use crate::project::context::enter;
use crate::project::model::Project;
use cityloom_util_place_model::area::Area;
use cityloom_util_ports_model::ports::{MemoryStorage, Storage, TestPorts, test_ports_full};

const DATE: &str = "2026-04-23";

fn rimouski() -> Area {
    Area::new("Rimouski", 48.4502, -68.53).dated(DATE)
}

/// What the page of an area keeps: its streets, the checksum of their data and the roads around it.
fn keep_streets(storage: &Rc<dyn Storage>, area: &Area) {
    let store = CityStore::for_area(storage.clone(), area.clone());
    assert!(store.keep_network_from(&Network::default(), Some("ab12")));
    assert!(store.keep_context(&[vec![[-68.53, 48.45], [-68.52, 48.45]]], Some("ab12")));
}

fn everything(storage: &MemoryStorage) -> Vec<(String, String)> {
    let mut keys = storage.keys();
    keys.sort();
    keys.into_iter().map(|key| (key.clone(), storage.recall(&key).unwrap_or_default())).collect()
}

fn world() -> (TestPorts, ProjectStore) {
    let t = test_ports_full();
    let store = ProjectStore::new(t.ports.storage.clone());
    (t, store)
}

/// A project made in `area`, its streets kept.
fn made(t: &TestPorts, store: &ProjectStore, name: &str, area: &Area) -> Project {
    let project = store.create_in(name, area, "QC").unwrap();
    keep_streets(&t.ports.storage, area);
    project
}

#[test]
fn a_map_open_on_the_deleted_project_reads_its_city_again_without_failing() {
    let (t, store) = world();
    let project = made(&t, &store, "A", &rimouski());
    assert!(store.open(&project.id));
    let page = enter(t.ports.clone()).unwrap();
    let vm = MapVm::new(page.clone(), cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En));
    assert!(store.delete(&project.id, &crate::PresentationDocument));
    let after = everything(&t.storage);
    // As after the Back button, or another tab's write.
    vm.reload();
    vm.areas().reload();
    let city = CityStore::for_area(page.storage.clone(), rimouski());
    assert_eq!((city.has_network(), city.checksum(), city.context(), city.source_ways().len()), (false, None, None, 0));
    city.open();
    assert_eq!(everything(&t.storage), after, "and nothing is written of the project that is gone");
}
