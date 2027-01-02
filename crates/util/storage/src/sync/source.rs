//! Where the sync gets the records from: each slice that keeps some gives a source for its kind, and the projects give
//! the set of projects. The composition root puts them together (`Sources`). A source reads and writes raw JSON with
//! nothing added or dropped, and never marks (`local`).

use std::collections::BTreeSet;
use std::rc::Rc;

use serde::Serialize;
use serde_json::Value;

use crate::sync::model::{Id, Kind, Parts};
use cityloom_util_ports_model::ports::{Photo, PhotoStore, Storage};
use cityloom_util_text_model::said::Said;

/// The root storage, or one project's view of it.
pub type Shared = Rc<dyn Storage>;

/// Two versions of one record, changed apart: this device's, which waits to be sent, and the server's.
pub struct Versions<'a> {
    /// The parts of the version both were made from (`RecordSource::parts`); none where it is not known.
    pub base: Option<&'a Parts>,
    pub ours: &'a Value,
    pub theirs: &'a Value,
    /// Whether this device's was made later.
    pub ours_later: bool,
}

/// Two versions made one.
pub struct MergedRecord {
    pub body: Value,
    /// For each design both changed, the name the version that lost is kept under in `body`.
    pub copies: Vec<String>,
    /// Whether a change of the version that is not the later gave way with nothing kept of it.
    pub lost: bool,
}

/// A short mark of a part as it is written (`RecordSource::parts`): two parts with one mark are taken for the same
/// (FNV-1a, 64 bits, which is written here because the marks are kept, and the standard library's hash may change).
pub fn mark_of(part: &impl Serialize) -> String {
    let text = serde_json::to_string(part).unwrap_or_default();
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// The records of one kind, as one project keeps them: `scoped` is that project's storage, `key` the record's key in it
/// (not its wire key).
pub trait RecordSource {
    /// Whether the project's document of this kind can be read and changed.
    fn usable(&self, scoped: &Shared) -> bool;
    /// The record as kept; none where there is none, or it is not to be sent.
    fn read(&self, scoped: &Shared, key: &str) -> Option<Value>;
    /// Whether this build can ever keep `body` as the record `key`: a write that fails for one it can is tried again.
    fn keeps(&self, key: &str, body: &Value) -> bool;
    /// Keeps `body` as the record. False where the document is unusable, the body is not what the kind holds, or
    /// storage refused.
    fn write(&self, scoped: &Shared, key: &str, body: &Value) -> bool;
    /// Removes the record; false where the document is unusable or storage refused. One that is not kept is removed
    /// already.
    fn remove(&self, scoped: &Shared, key: &str) -> bool;
    /// Whether `body` is one made against a network this build has left behind: neither kept nor sent.
    fn stale_body(&self, body: &Value) -> bool;
    /// The keys of the records kept that are such ones.
    fn stale_keys(&self, scoped: &Shared) -> BTreeSet<String>;
    /// A mark of each part of `body` that can be changed apart from the others, by which a later `merge` tells what each
    /// side changed. None for a kind whose records are not merged.
    fn parts(&self, _body: &Value) -> Option<Parts> {
        None
    }
    /// Both versions in one record, so that neither device's work is lost; `say` words the name of what is kept twice.
    /// None where they cannot be merged: the later one then replaces the other. A kind that merges is one of the
    /// server's (`Kind::merges` there): the server sends such a record back to be merged where it was changed since.
    fn merge(&self, _versions: &Versions, _say: &dyn Fn(&Said) -> String) -> Option<MergedRecord> {
        None
    }
}

/// Whether an unfinished move still holds a record.
pub type Holds = Box<dyn Fn(&Id) -> bool>;

/// The projects, over the root storage, which the list belongs to.
pub trait ProjectSet {
    /// Whether the list can be read and changed.
    fn usable(&self, root: &Shared) -> bool;
    /// The first project, always, then every other listed one.
    fn ids(&self, root: &Shared) -> Vec<String>;
    /// The records `project` holds, by kind and key, stale ones included.
    fn records(&self, root: &Shared, project: &str) -> Vec<(Kind, String)>;
    /// The listed projects whose own record is sent: all but placeholders.
    fn synced(&self, root: &Shared) -> Vec<String>;
    /// The record of the project `id`, as sent; none where it is not listed or is a placeholder.
    fn read(&self, root: &Shared, id: &str) -> Option<Value>;
    /// Keeps `body` as the record of the project `id`.
    fn write(&self, root: &Shared, id: &str, body: &Value) -> bool;
    /// Removes the project and what it holds.
    fn remove(&self, root: &Shared, id: &str) -> bool;
    /// Whether the list holds the project `id`.
    fn listed(&self, root: &Shared, id: &str) -> bool;
    /// Adds a placeholder where the list has no project `id`; true where it is (now) listed.
    fn ensure(&self, root: &Shared, id: &str) -> bool;
    /// Removes from `store` every photo of a project that was removed.
    fn forget_photos(&self, store: &Rc<dyn PhotoStore>, project: &str);
    /// Whether work from before projects waits to be moved: no record but a project's own is to be sent or changed.
    fn legacy_waiting(&self, root: &Shared) -> bool;
    /// Which records an unfinished move still holds, read once; none where no move is unfinished.
    fn legacy_hold(&self, root: &Shared) -> Option<Holds>;
    /// Gives every project's numbered rules (`r<n>`) random ids; says which became which: the project, the old id and
    /// the new one.
    fn rename_rules(&self, root: &Shared) -> Vec<(String, String, String)>;
}

/// What the sync asks about a photo. The photo store keeps it and answers later, so the sync itself reads, writes and
/// removes it there (`local::Photos`); what a photo is, and which are wanted, the presentation says.
pub trait PhotoRecords {
    /// The photo `id` that `body` holds; none where the body is not one this build keeps.
    fn photo(&self, id: &str, body: &Value) -> Option<Photo>;
    /// Whether the presentation of the project `scoped` names the photo `id`, or cannot be read to say.
    fn named(&self, scoped: &Shared, id: &str) -> bool;
}

/// The source of every kind that is kept in a project's documents, the photos, and the projects.
pub struct Sources {
    pub street: Box<dyn RecordSource>,
    pub junction: Box<dyn RecordSource>,
    pub rule: Box<dyn RecordSource>,
    pub area: Box<dyn RecordSource>,
    pub milestone: Box<dyn RecordSource>,
    pub presentation: Box<dyn RecordSource>,
    pub standards: Box<dyn RecordSource>,
    pub photos: Box<dyn PhotoRecords>,
    pub projects: Box<dyn ProjectSet>,
}

impl Sources {
    /// The source of `kind`'s records in a project; none for a project's own record (`projects`) and a photo (`photos`).
    pub(super) fn of(&self, kind: Kind) -> Option<&dyn RecordSource> {
        match kind {
            Kind::Street => Some(&*self.street),
            Kind::Junction => Some(&*self.junction),
            Kind::Rule => Some(&*self.rule),
            Kind::Area => Some(&*self.area),
            Kind::Milestone => Some(&*self.milestone),
            Kind::Presentation => Some(&*self.presentation),
            Kind::Standards => Some(&*self.standards),
            Kind::Project | Kind::Photo => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The marks are kept: a change to how one is made would have every part read as changed.
    #[test]
    fn a_mark_is_the_one_kept_marks_were_made_with() {
        assert_eq!(
            mark_of(&"a"),
            format!("{:016x}", b"\"a\"".iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(1_099_511_628_211)))
        );
    }
}
