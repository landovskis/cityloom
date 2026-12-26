//! The milestones as the sync carries them (`sync::source`): one record to a milestone.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::sync::source::{RecordSource, Shared};
use crate::timeline::store::MilestoneStore;

pub struct MilestoneRecords;

impl RecordSource for MilestoneRecords {
    fn usable(&self, scoped: &Shared) -> bool {
        MilestoneStore::new(scoped.clone()).is_usable()
    }

    fn read(&self, scoped: &Shared, key: &str) -> Option<Value> {
        MilestoneStore::new(scoped.clone()).raw(key)
    }

    fn keeps(&self, _key: &str, _body: &Value) -> bool {
        true
    }

    fn write(&self, scoped: &Shared, key: &str, body: &Value) -> bool {
        let milestones = MilestoneStore::new(scoped.clone());
        milestones.is_usable() && milestones.put_raw(key, body.clone())
    }

    fn remove(&self, scoped: &Shared, key: &str) -> bool {
        let milestones = MilestoneStore::new(scoped.clone());
        milestones.is_usable() && (!milestones.raw_ids().iter().any(|held| held == key) || milestones.remove_raw(key))
    }

    fn stale_body(&self, _body: &Value) -> bool {
        false
    }

    fn stale_keys(&self, _scoped: &Shared) -> BTreeSet<String> {
        BTreeSet::new()
    }
}
