//! One project's presentation as this browser keeps it: a document `{"version":1, ...the presentation's fields}`, read
//! again and changed whole. A field a newer build adds survives a change. Takes the project's storage
//! (`ScopedStorage`), never the root.

use std::rc::Rc;

use serde_json::{Map, Value};

use crate::presentation::model::{Presentation, Refused};
use crate::shared::ports::Storage;
use crate::sync::model::{Kind, mark};

/// The shape of the document. Raised when the shape changes.
pub const VERSION: u32 = 1;
/// Where the document is kept (scoped: `cityloom-presentation@<project>`).
pub const PRESENTATION_KEY: &str = "cityloom-presentation";
/// Where a document that could not be read is copied before the first write replaces it.
pub const DAMAGED_KEY: &str = "cityloom-presentation-damaged";
/// The key of the project's one presentation record, for the sync (`current` in `first`, `<project>:current` elsewhere).
pub const RECORD: &str = "current";

/// A presentation and the document's own fields this build does not know.
struct Doc {
    presentation: Presentation,
    others: Map<String, Value>,
}

impl Doc {
    fn blank() -> Doc {
        Doc { presentation: Presentation::default(), others: Map::new() }
    }

    /// Nothing is kept for a presentation with no content.
    fn is_blank(&self) -> bool {
        self.presentation == Presentation::default() && self.others.is_empty()
    }

    fn to_value(&self) -> Value {
        let Value::Object(fields) = serde_json::to_value(&self.presentation).expect("a presentation serialises") else {
            unreachable!("a presentation is an object")
        };
        let mut doc = self.others.clone();
        doc.extend(fields);
        doc.insert("version".into(), VERSION.into());
        Value::Object(doc)
    }
}

enum Document {
    Empty,
    Current(Doc),
    /// Written by a newer build: not read, and never written over.
    Future,
    /// Not a document of this version; the text is kept so it can be copied aside.
    Damaged(String),
}

fn parse(stored: Option<&str>) -> Document {
    let Some(raw) = stored.filter(|s| !s.trim().is_empty()) else { return Document::Empty };
    let damaged = || Document::Damaged(raw.to_string());
    let Ok(Value::Object(mut whole)) = serde_json::from_str::<Value>(raw) else { return damaged() };
    match whole.remove("version") {
        Some(Value::Number(n)) if n.as_u64() == Some(u64::from(VERSION)) => {}
        Some(Value::Number(n)) if n.as_u64().is_some_and(|v| v > u64::from(VERSION)) => return Document::Future,
        _ => return damaged(),
    }
    let Ok(presentation) = serde_json::from_value::<Presentation>(Value::Object(whole.clone())) else { return damaged() };
    // What the presentation holds is dropped from the rest, so a change replaces it and keeps only what is not known.
    let Value::Object(known) = serde_json::to_value(Presentation::default()).expect("a presentation serialises") else {
        unreachable!("a presentation is an object")
    };
    whole.retain(|name, _| !known.contains_key(name));
    Document::Current(Doc { presentation, others: whole })
}

/// A project's presentation.
#[derive(Clone)]
pub struct PresentationStore {
    storage: Rc<dyn Storage>,
}

impl PresentationStore {
    pub fn new(storage: Rc<dyn Storage>) -> PresentationStore {
        PresentationStore { storage }
    }

    fn document(&self) -> Document {
        parse(self.storage.recall(PRESENTATION_KEY).as_deref())
    }

    /// Whether the document can be read and changed: none kept, or one of this version.
    pub fn is_usable(&self) -> bool {
        matches!(self.document(), Document::Empty | Document::Current(_))
    }

    /// Whether the document was written by a newer build, and so is neither read nor written.
    pub fn is_future(&self) -> bool {
        matches!(self.document(), Document::Future)
    }

    /// The presentation; an empty one where none is kept, or the document is damaged or a newer build's.
    pub fn load(&self) -> Presentation {
        match self.document() {
            Document::Current(doc) => doc.presentation,
            _ => Presentation::default(),
        }
    }

    /// Applies `edit` to the presentation as it is kept now, keeps the result and marks it for the sync, only where
    /// the document changed. Refused with `ReadOnly` where the project is shown read-only, with `Unusable` where the
    /// document is a newer build's (left alone) or cannot be kept, with whatever `edit` refuses (nothing is kept). A
    /// damaged document is copied aside first, once, and replaced.
    pub fn change(&self, edit: impl FnOnce(&mut Presentation) -> Result<(), Refused>) -> Result<(), Refused> {
        if self.storage.read_only() {
            return Err(Refused::ReadOnly);
        }
        let (mut doc, before) = match self.document() {
            Document::Future => return Err(Refused::Unusable),
            Document::Empty => (Doc::blank(), None),
            Document::Current(doc) => {
                let before = doc.to_value();
                (doc, Some(before))
            }
            Document::Damaged(raw) => {
                // The first copy may hold what can be recovered: a later one does not replace it.
                if self.storage.recall(DAMAGED_KEY).is_none() && !self.storage.remember(DAMAGED_KEY, &raw) {
                    return Err(Refused::Unusable);
                }
                (Doc::blank(), None)
            }
        };
        edit(&mut doc.presentation)?;
        let after = doc.to_value();
        // Nothing is kept for a blank presentation that was never kept, whatever was tried.
        let changed = match &before {
            Some(before) => *before != after,
            None => !doc.is_blank(),
        };
        if !changed {
            return Ok(());
        }
        if !self.storage.remember(PRESENTATION_KEY, &after.to_string()) {
            return Err(Refused::Unusable);
        }
        mark(&*self.storage, Kind::Presentation, RECORD, false);
        Ok(())
    }

    /// The record as the document keeps it, word for word, none where nothing is kept or the document cannot be read. A blank
    /// document is none too: it is what removing the record leaves.
    pub fn raw(&self) -> Option<Value> {
        match self.document() {
            // As kept, not as this build would write it: the sync carries a record with nothing added or dropped.
            Document::Current(doc) if !doc.is_blank() => serde_json::from_str(&self.storage.recall(PRESENTATION_KEY)?).ok(),
            _ => None,
        }
    }

    /// Whether `record` is a presentation document this build can keep: an object of this version that it can read.
    pub fn can_keep(record: &Value) -> bool {
        matches!(parse(Some(&record.to_string())), Document::Current(_))
    }

    /// Keeps `record` as given: an object of this version. Not an edit: nothing is marked. False where the document
    /// cannot be changed (a newer build's, or damaged: the editors copy it aside when the person next edits), the
    /// record is not one this build can keep, or storage refused.
    pub fn put_raw(&self, record: Value) -> bool {
        self.is_usable() && PresentationStore::can_keep(&record) && self.storage.remember(PRESENTATION_KEY, &record.to_string())
    }

    /// Removes the record, as far as nothing is kept (the storage has no removal: a blank document is kept). Not an
    /// edit: nothing is marked. False where the document cannot be changed.
    pub fn remove_raw(&self) -> bool {
        match self.document() {
            Document::Empty => true,
            Document::Current(doc) if doc.is_blank() => true,
            Document::Current(_) => self.storage.remember(PRESENTATION_KEY, &Doc::blank().to_value().to_string()),
            Document::Future | Document::Damaged(_) => false,
        }
    }
}
