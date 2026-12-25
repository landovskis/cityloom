//! The restrictions as the sync carries them (`sync::source`): one record to a rule.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::restriction::store::RestrictionStore;
use crate::sync::source::{RecordSource, Shared};

pub struct RuleRecords;

impl RecordSource for RuleRecords {
    fn usable(&self, scoped: &Shared) -> bool {
        RestrictionStore::new(scoped.clone()).is_usable()
    }

    fn read(&self, scoped: &Shared, key: &str) -> Option<Value> {
        RestrictionStore::new(scoped.clone()).raw(key)
    }

    fn keeps(&self, _key: &str, _body: &Value) -> bool {
        true
    }

    fn write(&self, scoped: &Shared, key: &str, body: &Value) -> bool {
        // `put_raw` goes through the store's own write, which copies a damaged document aside and replaces it; the
        // sync never does that (the editors do, when the person next edits), so the document must be usable.
        let rules = RestrictionStore::new(scoped.clone());
        rules.is_usable() && rules.put_raw(key, body.clone())
    }

    fn remove(&self, scoped: &Shared, key: &str) -> bool {
        let rules = RestrictionStore::new(scoped.clone());
        rules.is_usable() && (!rules.raw_ids().iter().any(|held| held == key) || rules.remove_raw(key))
    }

    fn stale_body(&self, _body: &Value) -> bool {
        false
    }

    fn stale_keys(&self, _scoped: &Shared) -> BTreeSet<String> {
        BTreeSet::new()
    }
}
