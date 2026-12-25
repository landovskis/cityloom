//! A project's standards profile as the sync carries it (`sync::source`): the project's one document
//! (`per_project`), checked by `per_project::parse`.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::standards::per_project;
use crate::sync::source::{RecordSource, Shared};

pub struct StandardsRecords;

impl RecordSource for StandardsRecords {
    /// A damaged or newer profile document is never written over by the sync (the person's next choice replaces a
    /// damaged one).
    fn usable(&self, scoped: &Shared) -> bool {
        per_project::read(&**scoped) != per_project::Read::Unreadable
    }

    fn read(&self, scoped: &Shared, _key: &str) -> Option<Value> {
        match per_project::read(&**scoped) {
            per_project::Read::Kept(kept) => Some(per_project::document(&kept)),
            _ => None,
        }
    }

    /// Not a newer build's, or one with figures this build refuses.
    fn keeps(&self, _key: &str, body: &Value) -> bool {
        per_project::parse(body).is_some()
    }

    fn write(&self, scoped: &Shared, _key: &str, body: &Value) -> bool {
        self.usable(scoped) && per_project::parse(body).is_some() && scoped.remember(per_project::KEY, &body.to_string())
    }

    /// Without its record the project is one from before (it follows the browser's choice).
    fn remove(&self, scoped: &Shared, _key: &str) -> bool {
        self.usable(scoped) && (scoped.recall(per_project::KEY).is_none_or(|t| t.is_empty()) || scoped.remember(per_project::KEY, ""))
    }

    fn stale_body(&self, _body: &Value) -> bool {
        false
    }

    fn stale_keys(&self, _scoped: &Shared) -> BTreeSet<String> {
        BTreeSet::new()
    }
}
