//! A project and why a change to the list is refused. No wording here: `Refused` is data.

use std::collections::BTreeMap;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use cityloom_util_ports_model::ports::{Photo, Storage};

/// A document a plugin keeps in each project, which travels with the project's design: projects, archives and shared
/// designs carry it through this port, and do not read it. The composition root hands the plugin's.
pub trait TravellingDocument {
    /// The key it is kept under.
    fn key(&self) -> &'static str;
    /// The sync record it is.
    fn record(&self) -> &'static str;
    /// The field of an archive or a shared design that carries it.
    fn field(&self) -> &'static str;
    /// Whether what is kept can be read and written by this build.
    fn is_usable(&self, storage: &Rc<dyn Storage>) -> bool;
    /// Whether what is kept is a newer build's, which this one leaves alone.
    fn is_future(&self, storage: &Rc<dyn Storage>) -> bool;
    /// The document as kept, with whatever a newer build added to it.
    fn raw(&self, storage: &Rc<dyn Storage>) -> Option<Value>;
    /// Whether `value` is a document this build can keep.
    fn can_keep(&self, value: &Value) -> bool;
    /// Keeps `value`, and says whether it was kept.
    fn put_raw(&self, storage: &Rc<dyn Storage>, value: Value) -> bool;
    /// The ids of the photos `value` names.
    fn named_photos(&self, value: &Value) -> Vec<String>;
    /// Drops from `value` the photos `keep` does not hold, and says how many different ones went.
    fn keep_photos(&self, value: &mut Value, keep: &dyn Fn(&str) -> bool) -> usize;
    /// A photo as an archive or a shared design carries it, under its id.
    fn carried_photo(&self, photo: &Photo) -> Value;
    /// The photos `carried` holds for the ids `value` names; one that cannot be trusted is dropped from `value`.
    fn read_photos(&self, carried: Option<&Value>, value: &mut Value) -> BTreeMap<String, Photo>;
}

/// A travelling document, as handed around.
pub type Document = Rc<dyn TravellingDocument>;

/// The longest name, in characters.
pub const NAME_MAX: usize = 80;

/// A named container tied to an area.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// `first`, `p-<hex>` or `p<n>` (`cityloom_util_ports_model::project_id::valid`).
    pub id: String,
    pub name: String,
    /// `Area::to_query()`.
    pub area: String,
    /// `cityloom_util_text_model::time::stamp`.
    pub created_at: String,
    /// Made by the sync for a project whose places came before its own record (`ProjectStore::ensure`): kept on this
    /// device only and never sent, so it cannot replace the project's name elsewhere; the project's record replaces it
    /// when it comes, and a rename makes it the person's own.
    #[serde(default, skip_serializing_if = "is_false")]
    pub placeholder: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Why a change was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Empty,
    TooLong,
    Unknown,
    /// The list is damaged or a newer build's.
    Unusable,
}

/// The name as kept: trimmed, not empty, not over `NAME_MAX` characters.
pub fn clean_name(name: &str) -> Result<String, Refused> {
    let name = name.trim();
    if name.is_empty() {
        Err(Refused::Empty)
    } else if name.chars().count() > NAME_MAX {
        Err(Refused::TooLong)
    } else {
        Ok(name.to_string())
    }
}

/// The share links made on this device of a project (#221), which must stop working before the project goes, so that
/// whoever made them can still end them: once the project is gone, its list of links is gone with it. The share slice
/// keeps them; the composition root (`lib.rs`) hands them to the home page, so the project slice uses no other slice.
pub trait ProjectLinks {
    /// How many links made on this device of project `id` still work by this device's clock: what the question says.
    fn live(&self, id: &str) -> usize;
    /// How many links made on this device of project `id` are listed, expired here or not: any of them is sent to the
    /// server before the project goes, since this device's clock may be wrong.
    fn listed(&self, id: &str) -> usize;
    /// Deletes them on the server, one after the other; `progress` hears each step (a link ended, or a wait the
    /// server asked for), `done` hears `Ok` once none is left, or why one could not be deleted (data: a `Said`), the
    /// rest then left as they are.
    fn end(&self, id: &str, progress: Box<dyn Fn(Ending)>, done: Box<dyn FnOnce(Result<(), cityloom_util_text_model::said::Said>)>);
}

/// A step of ending a project's links.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// A link was ended; the next is on its way.
    Going,
    /// The server asked to wait (its rate limit): the same link is asked again shortly.
    Waiting,
}

/// No links: a page that makes none (and the tests that need none).
pub struct NoLinks;

impl ProjectLinks for NoLinks {
    fn live(&self, _: &str) -> usize {
        0
    }
    fn listed(&self, _: &str) -> usize {
        0
    }
    fn end(&self, _: &str, _: Box<dyn Fn(Ending)>, done: Box<dyn FnOnce(Result<(), cityloom_util_text_model::said::Said>)>) {
        done(Ok(()));
    }
}

/// A travelling document for the tests of the slices that carry one: the presentation's keys, and no more of it than
/// its steps' photos.
#[cfg(any(test, feature = "testing"))]
pub struct FakeDocument;

#[cfg(any(test, feature = "testing"))]
impl FakeDocument {
    pub fn handed() -> Document {
        Rc::new(FakeDocument)
    }

    fn version(storage: &Rc<dyn Storage>) -> Option<Option<u64>> {
        let kept = storage.recall("cityloom-presentation").filter(|text| !text.trim().is_empty())?;
        Some(serde_json::from_str::<Value>(&kept).ok().and_then(|value| value.get("version")?.as_u64()))
    }
}

#[cfg(any(test, feature = "testing"))]
impl TravellingDocument for FakeDocument {
    fn key(&self) -> &'static str {
        "cityloom-presentation"
    }
    fn record(&self) -> &'static str {
        "current"
    }
    fn field(&self) -> &'static str {
        "presentation"
    }
    fn is_usable(&self, storage: &Rc<dyn Storage>) -> bool {
        matches!(FakeDocument::version(storage), None | Some(Some(1)))
    }
    fn is_future(&self, storage: &Rc<dyn Storage>) -> bool {
        matches!(FakeDocument::version(storage), Some(Some(2..)))
    }
    fn raw(&self, storage: &Rc<dyn Storage>) -> Option<Value> {
        let value: Value = serde_json::from_str(&storage.recall(self.key())?).ok()?;
        self.can_keep(&value).then_some(value)
    }
    fn can_keep(&self, value: &Value) -> bool {
        value.get("version").and_then(Value::as_u64) == Some(1)
    }
    fn put_raw(&self, storage: &Rc<dyn Storage>, value: Value) -> bool {
        self.is_usable(storage) && self.can_keep(&value) && storage.remember(self.key(), &value.to_string())
    }
    fn named_photos(&self, value: &Value) -> Vec<String> {
        let steps = value.get("steps").and_then(Value::as_array).into_iter().flatten();
        let mut out: Vec<String> = Vec::new();
        for id in steps.flat_map(|step| step.get("photos").and_then(Value::as_array).into_iter().flatten()).filter_map(Value::as_str) {
            if !out.iter().any(|known| known == id) {
                out.push(id.to_string());
            }
        }
        out
    }
    fn keep_photos(&self, value: &mut Value, keep: &dyn Fn(&str) -> bool) -> usize {
        let lost = self.named_photos(value).iter().filter(|id| !keep(id)).count();
        for step in value.get_mut("steps").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(photos) = step.get_mut("photos").and_then(Value::as_array_mut) {
                photos.retain(|photo| photo.as_str().is_none_or(keep));
            }
        }
        lost
    }
    fn carried_photo(&self, photo: &Photo) -> Value {
        serde_json::json!({ "alt": photo.alt, "mime": photo.mime, "data": photo.bytes })
    }
    fn read_photos(&self, carried: Option<&Value>, value: &mut Value) -> BTreeMap<String, Photo> {
        let text = |photo: &Value, field: &str| photo.get(field).and_then(Value::as_str).unwrap_or_default().to_string();
        let read = |id: String| {
            let photo = carried?.get(&id)?;
            let bytes = photo.get("data")?.as_array()?.iter().filter_map(|b| u8::try_from(b.as_u64()?).ok()).collect();
            Some((id.clone(), Photo { id, alt: text(photo, "alt"), mime: text(photo, "mime"), bytes }))
        };
        self.named_photos(value).into_iter().filter_map(read).collect()
    }
}
