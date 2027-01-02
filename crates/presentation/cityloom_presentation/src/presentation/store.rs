//! One project's presentation as this browser keeps it: a document `{"version":1, ...the presentation's fields}`, read
//! again and changed whole. A field a newer build adds survives a change. Takes the project's storage
//! (`ScopedStorage`), never the root.

use std::collections::BTreeSet;
use std::rc::Rc;

use serde_json::{Map, Value};

use crate::presentation::model::{Presentation, Refused};
use crate::sync::model::{Id, Kind};
use crate::sync::repository::{self, Edit};
use cityloom_util_ports_model::ports::Storage;
use cityloom_util_text_model::i18n::Locale;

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

    /// No content: nothing to carry, whatever its language, which stays on this device until there is some. A field
    /// this build does not know is content, unless it is null.
    fn is_blank(&self) -> bool {
        self.presentation == Presentation { language: self.presentation.language, ..Presentation::default() } && self.others.values().all(Value::is_null)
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

    /// Whether what is kept cannot be read: the next change copies it aside and starts a new one.
    pub fn is_damaged(&self) -> bool {
        matches!(self.document(), Document::Damaged(_))
    }

    /// The presentation; an empty one where none is kept, or the document is damaged or a newer build's.
    pub fn load(&self) -> Presentation {
        match self.document() {
            Document::Current(doc) => doc.presentation,
            _ => Presentation::default(),
        }
    }

    /// Whether no presentation is kept: none was ever made here, or it was removed. A damaged one counts as none, since
    /// the next change starts a new one.
    pub fn is_absent(&self) -> bool {
        matches!(self.document(), Document::Empty | Document::Damaged(_))
    }

    /// Applies `edit` to the presentation as it is kept now, keeps the result and marks it for the sync, only where
    /// the document changed. Refused with `ReadOnly` where the project is shown read-only, with `Unusable` where the
    /// document is a newer build's (left alone) or cannot be kept, with whatever `edit` refuses (nothing is kept). A
    /// damaged document is copied aside first, once, and replaced. Where none is kept, `edit` starts from a blank
    /// presentation in `language`, and nothing is kept unless it changes that. A change from no content to no content
    /// (only the language) is kept but not marked: the sync would send it as a removal, which would take away a
    /// presentation another device made and this one has not pulled yet. One emptied of its content is marked, so that
    /// the removal is sent.
    pub fn change_in(&self, language: Locale, edit: impl FnOnce(&mut Presentation) -> Result<(), Refused>) -> Result<(), Refused> {
        self.write_in(language, edit, false)
    }

    /// The panel owns the photo bytes. Only its step edits change the photo records alongside the presentation.
    pub(super) fn change_step(&self, language: Locale, edit: impl FnOnce(&mut Presentation) -> Result<(), Refused>) -> Result<(), Refused> {
        self.write_in(language, edit, true)
    }

    fn write_in(&self, language: Locale, edit: impl FnOnce(&mut Presentation) -> Result<(), Refused>, track_photos: bool) -> Result<(), Refused> {
        if self.storage.read_only() {
            return Err(Refused::ReadOnly);
        }
        let new = || {
            let mut doc = Doc::blank();
            doc.presentation.language = language;
            doc
        };
        let mut doc = match self.document() {
            Document::Future => return Err(Refused::Unusable),
            Document::Empty => new(),
            Document::Current(doc) => doc,
            Document::Damaged(raw) => {
                // The first copy may hold what can be recovered: a later one does not replace it.
                if self.storage.recall(DAMAGED_KEY).is_none() && !self.storage.remember(DAMAGED_KEY, &raw) {
                    return Err(Refused::Unusable);
                }
                new()
            }
        };
        let (before, had_content) = (doc.to_value(), !doc.is_blank());
        edit(&mut doc.presentation)?;
        let after = doc.to_value();
        // Nothing is kept for an edit that changes nothing, of what is kept or of a new presentation.
        if before == after {
            return Ok(());
        }
        if !self.storage.remember(PRESENTATION_KEY, &after.to_string()) {
            return Err(Refused::Unusable);
        }
        let presentation = Edit::put_if(had_content || !doc.is_blank(), Kind::Presentation, RECORD);
        if !track_photos {
            repository::queue(&*self.storage, [presentation]);
            return Ok(());
        }
        // A photo can belong to several steps. Only the first reference and the last removal change its record.
        let old_photos = photo_ids(&before);
        let new_photos = photo_ids(&after);
        let added = new_photos.difference(&old_photos).map(|id| Edit::Put(Id::new(Kind::Photo, id)));
        let removed = old_photos.difference(&new_photos).map(|id| Edit::Remove(Id::new(Kind::Photo, id)));
        repository::queue(&*self.storage, std::iter::once(presentation).chain(added).chain(removed));
        Ok(())
    }

    /// The record as the document keeps it, word for word, none where nothing is kept or the document cannot be read. One with no
    /// content is none too (`is_blank`): the sync, the share link and the archive treat it as absent.
    pub fn raw(&self) -> Option<Value> {
        match self.document() {
            // As kept, not as this build would write it: the sync carries a record with nothing added or dropped.
            Document::Current(doc) if !doc.is_blank() => serde_json::from_str(&self.storage.recall(PRESENTATION_KEY)?).ok(),
            _ => None,
        }
    }

    /// `record` as this build writes a document, with every field; none where it is not one this build can keep.
    pub(super) fn whole(record: &Value) -> Option<Value> {
        match parse(Some(&record.to_string())) {
            Document::Current(doc) => Some(doc.to_value()),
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

    /// Removes the record: the storage has no removal, so an empty text is kept, which reads as none. Not an
    /// edit: nothing is marked. False where the document cannot be changed.
    pub fn remove_raw(&self) -> bool {
        match self.document() {
            Document::Empty => true,
            Document::Current(_) => self.storage.remember(PRESENTATION_KEY, ""),
            Document::Future | Document::Damaged(_) => false,
        }
    }
}

fn photo_ids(document: &Value) -> BTreeSet<&str> {
    document["steps"].as_array().into_iter().flatten().flat_map(|step| step["photos"].as_array().into_iter().flatten()).filter_map(Value::as_str).collect()
}
