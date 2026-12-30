//! The presentation as the core carries it from project to project: the port of `project`, over the presentation's
//! store and model.

use std::collections::BTreeMap;
use std::rc::Rc;

use serde_json::Value;

use crate::presentation::{model, store};
use crate::project::model::TravellingDocument;
use cityloom_util_ports_model::ports::{Photo, Storage};

/// Handed to `project`, `archive`, `share` and `account` by `cityloom_editor`'s `lib.rs`.
pub struct PresentationDocument;

impl TravellingDocument for PresentationDocument {
    fn key(&self) -> &'static str {
        store::PRESENTATION_KEY
    }
    fn record(&self) -> &'static str {
        store::RECORD
    }
    fn field(&self) -> &'static str {
        "presentation"
    }
    fn is_usable(&self, storage: &Rc<dyn Storage>) -> bool {
        store::PresentationStore::new(storage.clone()).is_usable()
    }
    fn is_future(&self, storage: &Rc<dyn Storage>) -> bool {
        store::PresentationStore::new(storage.clone()).is_future()
    }
    fn raw(&self, storage: &Rc<dyn Storage>) -> Option<Value> {
        store::PresentationStore::new(storage.clone()).raw()
    }
    fn can_keep(&self, value: &Value) -> bool {
        store::PresentationStore::can_keep(value)
    }
    fn put_raw(&self, storage: &Rc<dyn Storage>, value: Value) -> bool {
        store::PresentationStore::new(storage.clone()).put_raw(value)
    }
    fn named_photos(&self, value: &Value) -> Vec<String> {
        model::named_photos(value)
    }
    fn keep_photos(&self, value: &mut Value, keep: &dyn Fn(&str) -> bool) -> usize {
        model::keep_photos(value, keep)
    }
    fn carried_photo(&self, photo: &Photo) -> Value {
        model::carried_photo(photo)
    }
    fn read_photos(&self, carried: Option<&Value>, value: &mut Value) -> BTreeMap<String, Photo> {
        model::read_photos(carried, value)
    }
}
