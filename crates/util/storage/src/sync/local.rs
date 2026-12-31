//! The stores' records as the sync carries them: raw JSON by kind and key, read and written with nothing added or
//! dropped (a newer build's fields pass through), and never marked (a marked record would be sent back). A kind whose
//! document is damaged or from a newer build, in any project, is not `usable`: nothing is read, listed, written or
//! replaced for it. The records themselves are reached through `sources` (`sync::source`), one for each kind.
//!
//! Every function takes the ROOT storage. A record's key is its wire key (`cityloom_util_ports_model::project_id`): the project is read
//! from it and the record is kept in that project's own documents (`ScopedStorage`). A `project` record is the
//! project's entry in the list, its key the project id.
//!
//! A photo is kept in the photo store, which answers later: `Photos` reads, writes and removes it, and `read`, `write`
//! and `remove` take no part.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use crate::sync::model::{Id, Kind, valid_key};
use crate::sync::source::{Shared, Sources};
use cityloom_util_ports_model::ports::{Photo, PhotoStore};
use cityloom_util_ports_model::project_id::{photo_key, split_key, wire_key};
use cityloom_util_ports_model::scoped::ScopedStorage;

/// The first project, always, and every listed one.
pub fn projects(sources: &Sources, storage: &Shared) -> Vec<String> {
    sources.projects.ids(storage)
}

/// `project`'s own view of the root storage.
pub fn scoped(storage: &Shared, project: &str) -> Shared {
    Rc::new(ScopedStorage::new(storage.clone(), project))
}

/// Whether this kind's documents can be read and changed: the list for projects, else the kind's document in every
/// project (one damaged project pauses the kind, so nothing is ever written over it).
/// While the work from before projects waits to be moved into `first` (`ProjectSet::legacy_waiting`), no place
/// is: their entries name bare keys, `first`'s, whose documents do not hold them yet, and a pending one would go up as
/// a removal.
pub fn usable(sources: &Sources, storage: &Shared, kind: Kind) -> bool {
    match kind {
        Kind::Project => sources.projects.usable(storage),
        _ => {
            !sources.projects.legacy_waiting(storage)
                && projects(sources, storage).iter().all(|project| {
                    let own = scoped(storage, project);
                    sources.of(kind).is_none_or(|source| source.usable(&own))
                })
        }
    }
}

/// Every record the stores hold, in every project, whose kind is usable there and whose wire key the server would
/// take, and every listed project's own record. A key the server would refuse stays on this device, readable. A stale
/// street or junction record is left out: it is never sent.
pub fn ids(sources: &Sources, storage: &Shared) -> Vec<Id> {
    let mut out = Vec::new();
    for project in projects(sources, storage) {
        let own = scoped(storage, &project);
        // each kind's source is asked once, so that its document is read once for all of the project's records
        let mut stale = BTreeMap::new();
        let records = sources.projects.records(storage, &project).into_iter().filter(|(kind, key)| {
            let keys = stale.entry(*kind).or_insert_with(|| sources.of(*kind).map(|source| source.stale_keys(&own)));
            valid_key(key) && !keys.as_ref().is_some_and(|keys| keys.contains(key))
        });
        out.extend(records.map(|(kind, key)| Id { kind, key: wire_key(&project, &key) }));
    }
    out.extend(sources.projects.synced(storage).iter().map(|id| Id::new(Kind::Project, id)));
    out.retain(|id| valid_key(&id.key));
    out
}

/// The record as kept. A placeholder project is not one, nor a copy of a shared design (`project::copies`, which the
/// list does not hold): neither leaves the device; nor is a stale street or junction record
/// (`RecordSource::stale_keys`), which the project's discard removes when it is next opened.
pub fn read(sources: &Sources, storage: &Shared, id: &Id) -> Option<Value> {
    if id.kind == Kind::Project {
        return sources.projects.read(storage, &id.key);
    }
    let (project, key) = split_key(&id.key);
    sources.of(id.kind)?.read(&scoped(storage, project), key)
}

/// Whether `body`, a record of `kind`, is made against a network this build has left behind.
pub fn stale(sources: &Sources, kind: Kind, body: &Value) -> bool {
    sources.of(kind).is_some_and(|source| source.stale_body(body))
}

/// What an unfinished move still holds under the bare keys and `first`'s documents do not, read once for a push.
pub struct LegacyHold(Box<dyn Fn(&Id) -> bool>);

/// While a move from before projects is unfinished (it failed, or can no longer run since another project is listed),
/// the records it has not taken yet; None where no move is unfinished. Takes the root storage.
pub fn legacy_hold(sources: &Sources, storage: &Shared) -> Option<LegacyHold> {
    sources.projects.legacy_hold(storage).map(LegacyHold)
}

impl LegacyHold {
    /// Whether the record is a first-project one the old documents still hold and `first`'s do not: its pending entry
    /// is not to be sent, since with no body it would go up as a removal. A record neither holds was removed, and its
    /// removal goes up.
    pub fn holds(&self, id: &Id) -> bool {
        (self.0)(id)
    }
}

/// Keeps `body` as the record. False where the kind's document is unusable (damaged or a newer build's: it is not
/// written or replaced), the body is not what the kind holds (an area that is not an area) or storage refused. A record
/// of a project the list does not hold adds a placeholder project, so it can be reached; the project's own record
/// replaces the placeholder. A project's profile alone adds none: it is kept under the project's keys, in force once the
/// project's own record arrives, and a project an older build deleted (its profile record left on the server) never
/// comes back for it. A stale street or junction body is not kept, and the write says yes.
pub fn write(sources: &Sources, storage: &Shared, id: &Id, body: &Value) -> bool {
    if id.kind == Kind::Project {
        return sources.projects.write(storage, &id.key, body);
    }
    let (project, key) = split_key(&id.key);
    // The list is checked first: a record must not be kept where no project could reach it.
    let listed = sources.projects.listed(storage, project);
    if !listed && !sources.projects.usable(storage) {
        return false;
    }
    sources.of(id.kind).is_some_and(|source| source.write(&scoped(storage, project), key, body))
        && (listed || id.kind == Kind::Standards || sources.projects.ensure(storage, project))
}

/// Whether this build can ever keep `body` as the record `id`. Not a photo it cannot read, not a presentation a
/// newer build wrote or one in a shape this build cannot read, and not a standards profile the pages could not read.
/// A write that fails for any other record, or for want of room, is a failure to try again.
pub fn keeps(sources: &Sources, id: &Id, body: &Value) -> bool {
    match id.kind {
        Kind::Project => true,
        Kind::Photo => photo_of(sources, &id.key, body).is_some(),
        kind => sources.of(kind).is_some_and(|source| source.keeps(split_key(&id.key).1, body)),
    }
}

/// Removes the record; false where the kind's document is unusable. A record that is not kept is removed already
/// (nothing is written, so no project's documents appear for it). The chosen area is never removed (there is always
/// one to open): that is a no-op that says yes. Removing a `project` record removes the project's places with it.
pub fn remove(sources: &Sources, storage: &Shared, id: &Id) -> bool {
    if id.kind == Kind::Project {
        return sources.projects.remove(storage, &id.key);
    }
    let (project, key) = split_key(&id.key);
    // A photo is removed by `Photos::remove`.
    id.kind != Kind::Photo && sources.of(id.kind).is_none_or(|source| source.remove(&scoped(storage, project), key))
}

/// The photo store's key of the photo with the wire key `wire`: `<project>:<photo id>`, `first:` for the first project.
fn store_key(wire: &str) -> String {
    let (project, id) = split_key(wire);
    photo_key(project, id)
}

/// A photo record's body: `{id, alt, mime, data}`, the picture in base64.
fn body_of(photo: &Photo) -> Value {
    json!({ "id": photo.id, "alt": photo.alt, "mime": photo.mime, "data": STANDARD.encode(&photo.bytes) })
}

/// The photo a record's body holds, its id the record's key whatever the body says; None where the body is not one
/// (`PhotoRecords::photo`).
fn photo_of(sources: &Sources, wire: &str, body: &Value) -> Option<Photo> {
    sources.photos.photo(split_key(wire).1, body)
}

/// Whether a step of its project's presentation names the photo, or the presentation cannot be read to say.
pub fn named(sources: &Sources, storage: &Shared, wire: &str) -> bool {
    let (project, id) = split_key(wire);
    sources.photos.named(&scoped(storage, project), id)
}

/// The photo records: the store, and the bodies read from it for the pushes, by wire key.
pub struct Photos {
    sources: Rc<Sources>,
    store: Rc<dyn PhotoStore>,
    cache: Rc<RefCell<BTreeMap<String, Value>>>,
}

impl Photos {
    pub fn new(sources: Rc<Sources>, store: Rc<dyn PhotoStore>) -> Photos {
        Photos { sources, store, cache: Rc::default() }
    }

    /// The body, where it has been read; the store is not asked.
    pub fn read(&self, wire: &str) -> Option<Value> {
        self.cache.borrow().get(wire).cloned()
    }

    /// Whether the store has the photo `wire`.
    pub fn has(&self, wire: &str, done: Box<dyn FnOnce(bool)>) {
        self.store.get(&store_key(wire), Box::new(move |photo| done(photo.is_some())));
    }

    /// Lets go of the bodies of the photos not in `wanted`.
    pub fn retain(&self, wanted: &BTreeSet<String>) {
        self.cache.borrow_mut().retain(|wire, _| wanted.contains(wire));
    }

    /// Reads the bodies of `wires` from the store, then tells `done` which the store did not give.
    pub fn load(&self, wires: Vec<String>, done: Box<dyn FnOnce(Vec<String>)>) {
        let (cache, keys) = (self.cache.clone(), wires.iter().map(|wire| store_key(wire)).collect());
        self.store.get_many(
            keys,
            Box::new(move |found| {
                let mut found: BTreeMap<String, Photo> = found.into_iter().collect();
                let mut missing = Vec::new();
                for wire in wires {
                    match found.remove(&store_key(&wire)) {
                        Some(photo) => drop(cache.borrow_mut().insert(wire, body_of(&photo))),
                        None => missing.push(wire),
                    }
                }
                done(missing);
            }),
        );
    }

    /// Keeps `body` as the photo `id`, adding a placeholder for a project the list does not hold, as `write` does.
    /// Tells `done` whether it was kept.
    pub fn write(&self, storage: &Shared, id: &Id, body: &Value, done: Box<dyn FnOnce(bool)>) {
        let project = split_key(&id.key).0.to_string();
        let listed = self.sources.projects.listed(storage, &project);
        // The list is checked first: a photo must not be kept where no project could reach it.
        let Some(photo) = photo_of(&self.sources, &id.key, body).filter(|_| listed || self.sources.projects.usable(storage)) else {
            return done(false);
        };
        let (sources, storage) = (self.sources.clone(), storage.clone());
        self.store.put(&store_key(&id.key), photo, Box::new(move |put| done(put.is_ok() && (listed || sources.projects.ensure(&storage, &project)))));
    }

    /// Removes the photo `id`; tells `done` once the store holds it no more, or that it could not be made to.
    pub fn remove(&self, id: &Id, done: Box<dyn FnOnce(bool)>) {
        self.store.remove(&store_key(&id.key), done);
    }

    /// Removes every photo of a project that was removed.
    pub fn forget_project(&self, project: &str) {
        self.sources.projects.forget_photos(&self.store, project);
    }
}
