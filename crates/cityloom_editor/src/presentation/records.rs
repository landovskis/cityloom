//! The presentation as the sync carries it (`sync::source`): a project's one record, `store::RECORD`.

use serde_json::Value;

use crate::presentation::store::{PresentationStore, RECORD};
use crate::sync::source::{RecordSource, Shared};

pub struct PresentationRecords;

impl RecordSource for PresentationRecords {
    fn usable(&self, scoped: &Shared) -> bool {
        PresentationStore::new(scoped.clone()).is_usable()
    }

    fn read(&self, scoped: &Shared, key: &str) -> Option<Value> {
        PresentationStore::new(scoped.clone()).raw().filter(|_| key == RECORD)
    }

    fn keeps(&self, key: &str, body: &Value) -> bool {
        key == RECORD && PresentationStore::can_keep(body)
    }

    fn write(&self, scoped: &Shared, key: &str, body: &Value) -> bool {
        key == RECORD && PresentationStore::new(scoped.clone()).put_raw(body.clone())
    }

    fn remove(&self, scoped: &Shared, key: &str) -> bool {
        key != RECORD || PresentationStore::new(scoped.clone()).remove_raw()
    }

    fn stale_body(&self, _body: &Value) -> bool {
        false
    }

    fn stale_kept(&self, _scoped: &Shared, _key: &str) -> bool {
        false
    }
}
