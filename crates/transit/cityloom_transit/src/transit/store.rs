//! The facts as last given for an area, kept for a visit without the server: the person's cache, never synced,
//! exported or archived.

use std::rc::Rc;

use cityloom_transitmodel::UnitFacts;
use serde::{Deserialize, Serialize};

use cityloom_util_place_model::area::Area;
use cityloom_util_ports_model::keys::TRANSIT_KEY;
use cityloom_util_ports_model::ports::Storage;

/// The facts of an area, with the stamp the server knows them by.
#[derive(Serialize, Deserialize)]
pub(super) struct Kept {
    pub stamp: String,
    pub facts: UnitFacts,
    /// The `FACTS_VERSION` of the build that kept them: an older one drops the fields it does not know, so what it
    /// kept is not the server's facts of that stamp. 1 for those kept before it was said.
    #[serde(default = "first_version")]
    pub version: u32,
}

fn first_version() -> u32 {
    1
}

pub(super) struct TransitStore {
    storage: Rc<dyn Storage>,
    key: String,
}

impl TransitStore {
    pub fn new(storage: Rc<dyn Storage>, area: &Area) -> TransitStore {
        TransitStore { storage, key: format!("{TRANSIT_KEY}:{}", area.key()) }
    }

    /// What is kept; none where nothing is. What cannot be read is removed.
    pub fn kept(&self) -> Option<Kept> {
        let kept = serde_json::from_str(&self.storage.recall(&self.key)?).ok();
        if kept.is_none() {
            self.drop_kept();
        }
        kept
    }

    /// Whether it was kept or not, the page has the facts, so nothing is said of a refused write. What was kept before
    /// is out of date then, and is removed.
    pub fn keep(&self, kept: &Kept) {
        let written = serde_json::to_string(kept).is_ok_and(|json| self.storage.remember(&self.key, &json));
        if !written {
            self.drop_kept();
        }
    }

    pub fn drop_kept(&self) {
        if self.storage.recall(&self.key).is_some_and(|kept| !kept.is_empty()) {
            // `Storage` has no removal: an empty value reads as a key never kept
            self.storage.remember(&self.key, "");
        }
    }
}
