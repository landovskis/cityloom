//! The report built from the documents a browser keeps, with no browser and no view-model. Given what the map is
//! given, it is the report the map would give.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use cityloom_report::ReportData;

use crate::city::projection;
use crate::city::store::{CityStore, NETWORK_KEY};
use crate::map::model::network::RouteRead;
use crate::map::model::report_input::{ReportInput, gather};
use crate::reporting::report;
use crate::restriction::store::RestrictionStore;
use crate::shared::area::Area;
use crate::shared::catalogue::REGIONS;
use crate::shared::i18n::{I18n, Locale};
use crate::shared::ports::Storage;
use crate::shared::units::Units;

/// What a report is built from.
pub struct Documents {
    /// The area the project's city is made from.
    pub area: Area,
    /// Storage key to text, as the browser keeps them.
    pub records: BTreeMap<String, String>,
    pub locale: Locale,
    pub units: Units,
    /// The region the person chose, by its index; one there is no region for reads as the first.
    pub region: usize,
    pub routes: Vec<RouteRead>,
}

/// Why no report was built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildError {
    /// No street network is kept, or it has no streets.
    NoStreets,
    /// The street network kept cannot be read.
    Unreadable,
}

/// The documents as the storage the stores read. What they write while reading stays here and is dropped.
struct Held {
    records: RefCell<BTreeMap<String, String>>,
    now_ms: u64,
}

impl Storage for Held {
    fn recall(&self, key: &str) -> Option<String> {
        self.records.borrow().get(key).cloned()
    }

    fn remember(&self, key: &str, value: &str) -> bool {
        self.records.borrow_mut().insert(key.to_string(), value.to_string());
        true
    }

    fn keys(&self) -> Vec<String> {
        self.records.borrow().keys().cloned().collect()
    }

    fn now_ms(&self) -> u64 {
        self.now_ms
    }

    fn random_hex(&self) -> Option<String> {
        None
    }

    fn identity(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }
}

/// The report of the city the documents keep, and the city's name. It makes the documents' standards profile the one
/// in force on the calling thread, so a thread builds one report at a time.
pub fn build(documents: &Documents, version: &str, now_ms: u64) -> Result<(ReportData, String), BuildError> {
    let storage: Rc<dyn Storage> = Rc::new(Held { records: RefCell::new(documents.records.clone()), now_ms });
    crate::standards::store::activate(storage.clone());
    let store = CityStore::for_area(storage.clone(), documents.area.clone());
    if store.network().is_none() {
        let kept = storage.recall(&format!("{NETWORK_KEY}:{}", documents.area.key())).is_some();
        return Err(if kept { BuildError::Unreadable } else { BuildError::NoStreets });
    }
    let region = if documents.region < REGIONS.len() { documents.region } else { 0 };
    let city = store.open();
    let view = city.view(region);
    if view.edges.is_empty() {
        return Err(BuildError::NoStreets);
    }
    let projection = projection::for_store(&store, view.origin_m);
    let rules = RestrictionStore::new(storage).all();
    let link = |uid| format!("street.html?street={uid}");
    let (network, areas) = gather(&city, &view, projection.as_ref(), &rules, region, &documents.routes, &link);
    let i18n = I18n::new(
        documents.locale,
        &[
            crate::city::RESOURCES,
            crate::junction::RESOURCES,
            crate::map::RESOURCES,
            crate::reporting::RESOURCES,
            crate::restriction::RESOURCES,
            crate::standards::RESOURCES,
            crate::street::RESOURCES,
        ],
    );
    let input = ReportInput { city: &city, view: Rc::new(view), network: Rc::new(network), areas, region, units: documents.units };
    Ok((report::of_input(&input, version, now_ms, &i18n), input.view.name.to_string()))
}
