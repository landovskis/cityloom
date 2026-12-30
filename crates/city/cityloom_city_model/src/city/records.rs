//! The city's records as the sync carries them (`sync::source`): the streets and the junctions of a project's edits
//! document, and the area it chose.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::city::edits::{self, Document, Draft, EDITS_KEY, JUNCTIONS, STREETS};
use crate::city::store::AREA_KEY;
use crate::sync::source::{RecordSource, Shared};
use cityloom_util_place_model::area::Area;

fn edits_draft(scoped: &Shared) -> Option<Draft> {
    match edits::draft(scoped.recall(EDITS_KEY).as_deref()) {
        Ok(draft) => Some(draft),
        Err(Document::Empty) => Some(Draft::new()),
        Err(_) => None,
    }
}

/// One section of the edits document.
pub struct EditRecords {
    section: &'static str,
}

impl EditRecords {
    pub fn streets() -> EditRecords {
        EditRecords { section: STREETS }
    }

    pub fn junctions() -> EditRecords {
        EditRecords { section: JUNCTIONS }
    }
}

impl RecordSource for EditRecords {
    fn usable(&self, scoped: &Shared) -> bool {
        edits_draft(scoped).is_some()
    }

    fn read(&self, scoped: &Shared, key: &str) -> Option<Value> {
        edits_draft(scoped)?.get_raw(self.section, key).filter(|r| !edits::is_stale(r)).cloned()
    }

    fn keeps(&self, _key: &str, _body: &Value) -> bool {
        true
    }

    fn write(&self, scoped: &Shared, key: &str, body: &Value) -> bool {
        let Some(mut draft) = edits_draft(scoped) else { return false };
        // A stale record is not kept; it is done with all the same, so that it is not pulled again and again (the
        // view-model answers it with a removal before it gets here).
        if edits::is_stale(body) {
            return true;
        }
        draft.put_raw(self.section, key, body.clone()) && scoped.remember(EDITS_KEY, &draft.to_json())
    }

    fn remove(&self, scoped: &Shared, key: &str) -> bool {
        let Some(mut draft) = edits_draft(scoped) else { return false };
        if draft.get_raw(self.section, key).is_none() {
            return true;
        }
        draft.remove_raw(self.section, key);
        scoped.remember(EDITS_KEY, &draft.to_json())
    }

    fn stale_body(&self, body: &Value) -> bool {
        edits::is_stale(body)
    }

    fn stale_keys(&self, scoped: &Shared) -> BTreeSet<String> {
        // a project with no document, or one that cannot be read, holds no stale record
        let Some(draft) = scoped.recall(EDITS_KEY).and_then(|text| edits::draft(Some(&text)).ok()) else {
            return BTreeSet::new();
        };
        let mut keys = draft.raw_keys(self.section);
        keys.retain(|key| draft.get_raw(self.section, key).is_some_and(edits::is_stale));
        keys.into_iter().collect()
    }
}

/// The area a project chose, one to a project.
pub struct AreaRecords;

impl RecordSource for AreaRecords {
    fn usable(&self, _scoped: &Shared) -> bool {
        true
    }

    fn read(&self, scoped: &Shared, _key: &str) -> Option<Value> {
        scoped.recall(AREA_KEY).filter(|q| Area::from_query(q).is_some()).map(|query| json!({ "query": query }))
    }

    fn keeps(&self, _key: &str, _body: &Value) -> bool {
        true
    }

    fn write(&self, scoped: &Shared, _key: &str, body: &Value) -> bool {
        match body.get("query").and_then(Value::as_str) {
            Some(query) if Area::from_query(query).is_some() => scoped.remember(AREA_KEY, query),
            _ => false,
        }
    }

    /// The chosen area is never removed.
    fn remove(&self, _scoped: &Shared, _key: &str) -> bool {
        true
    }

    fn stale_body(&self, _body: &Value) -> bool {
        false
    }

    fn stale_keys(&self, _scoped: &Shared) -> BTreeSet<String> {
        BTreeSet::new()
    }
}
