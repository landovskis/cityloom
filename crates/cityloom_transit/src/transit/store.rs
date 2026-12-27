//! The facts as last given for an area, kept for a visit without the server: the person's cache, never synced,
//! exported or archived.

use std::rc::Rc;

use cityloom_transitmodel::UnitFacts;
use serde::{Deserialize, Serialize};

use crate::shared::area::Area;
pub use crate::shared::keys::TRANSIT_KEY;
use crate::shared::ports::Storage;

/// The facts of an area, with the stamp the server knows them by.
#[derive(Serialize, Deserialize)]
pub(super) struct Kept {
    pub stamp: String,
    pub facts: UnitFacts,
}

pub(super) struct TransitStore {
    storage: Rc<dyn Storage>,
    key: String,
}

impl TransitStore {
    pub fn new(storage: Rc<dyn Storage>, area: &Area) -> TransitStore {
        TransitStore { storage, key: format!("{TRANSIT_KEY}:{}", area.key()) }
    }

    /// What is kept; none where nothing is, or what is cannot be read.
    pub fn kept(&self) -> Option<Kept> {
        serde_json::from_str(&self.storage.recall(&self.key)?).ok()
    }

    /// Whether it was kept or not, the page has the facts, so nothing is said of a refused write.
    pub fn keep(&self, kept: &Kept) {
        if let Ok(json) = serde_json::to_string(kept) {
            self.storage.remember(&self.key, &json);
        }
    }

    pub fn drop_kept(&self) {
        if self.storage.recall(&self.key).is_some() {
            // `Storage` has no removal: an empty value reads as a key never kept
            self.storage.remember(&self.key, "");
        }
    }
}
