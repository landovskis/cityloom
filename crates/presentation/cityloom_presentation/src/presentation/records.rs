//! The presentation as the sync carries it (`sync::source`): a project's one record, `store::RECORD`, and what its
//! photos are.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::presentation::merge;
use crate::presentation::model::read_photo;
use crate::presentation::store::{PresentationStore, RECORD};
use crate::sync::model::Parts;
use crate::sync::source::{MergedRecord, PhotoRecords, RecordSource, Shared, Versions};
use cityloom_util_ports_model::ports::Photo;
use cityloom_util_text_model::said::Said;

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

    fn stale_keys(&self, _scoped: &Shared) -> BTreeSet<String> {
        BTreeSet::new()
    }

    fn parts(&self, body: &Value) -> Option<Parts> {
        merge::parts(&PresentationStore::whole(body)?)
    }

    fn merge(&self, v: &Versions, _say: &dyn Fn(&Said) -> String) -> Option<MergedRecord> {
        let (ours, theirs) = (PresentationStore::whole(v.ours)?, PresentationStore::whole(v.theirs)?);
        let merged = merge::merge(v.base, &ours, &theirs, v.ours_later)?;
        // one that comes to what a side had is that side's record, word for word
        let body = match merged.document {
            made if made == theirs => v.theirs.clone(),
            made if made == ours => v.ours.clone(),
            made => made,
        };
        Some(MergedRecord { body, copies: Vec::new(), lost: merged.lost })
    }
}

pub struct PresentationPhotos;

impl PhotoRecords for PresentationPhotos {
    /// By the checks a share link's and an archive's photos pass (`model::read_photo`): a pulled photo is trusted no
    /// further than one of those.
    fn photo(&self, id: &str, body: &Value) -> Option<Photo> {
        read_photo(id, body)
    }

    fn named(&self, scoped: &Shared, id: &str) -> bool {
        let store = PresentationStore::new(scoped.clone());
        !store.is_usable() || store.load().steps.iter().any(|step| step.photos.iter().any(|photo| photo == id))
    }
}
