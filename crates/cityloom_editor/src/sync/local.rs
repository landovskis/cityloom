//! The stores' records as the sync carries them: raw JSON by kind and key, read and written with nothing added or
//! dropped (a newer build's fields pass through), and never marked (a marked record would be sent back). A kind whose
//! document is damaged or from a newer build, in any project, is not `usable`: nothing is read, listed, written or
//! replaced for it. The records themselves are reached through `sources` (`sync::source`), one for each kind.
//!
//! Every function takes the ROOT storage. A record's key is its wire key (`shared::project_id`): the project is read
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

use crate::shared::ports::{Photo, PhotoStore};
use crate::shared::project_id::{photo_key, split_key, wire_key};
use crate::shared::scoped::ScopedStorage;
use crate::sync::model::{Id, Kind, valid_key};
use crate::sync::source::{Shared, Sources};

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
            !keys.as_ref().is_some_and(|keys| keys.contains(key))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::edits::{self, Draft, EDITS_KEY, STREETS};
    use crate::project::store::{PLACEHOLDER_NAME, ProjectStore};
    use crate::record_sources;
    use crate::shared::ports::Storage;
    use crate::shared::ports::{MemoryStorage, test_ports};
    use crate::street::model::StreetExt;
    use crate::sync::model::AREA_RECORD;
    use serde_json::json;

    /// Where the first project keeps its edits.
    const FIRST_EDITS: &str = "cityloom-edits@first";

    /// `body` stamped as made against the importer of the cutoff, so that it is not stale (`edits::is_stale`).
    fn stamped(mut body: Value) -> Value {
        body["import"] = json!(edits::STALE_BEFORE_IMPORT);
        body
    }

    fn storage() -> (Rc<dyn Storage>, Rc<MemoryStorage>) {
        let (ports, _, memory) = test_ports();
        (ports.storage, memory)
    }

    #[test]
    fn claims_ride_the_sync_untouched_and_lock_older_builds_out() {
        let (s, memory) = storage();
        let street = Id::new(Kind::Street, "w1~n2~n3");
        let body = stamped(json!({"ways": [1], "street": {}, "claims": {"chosen": [{"key": {"kind": "walking"}, "note": "Twice as wide"}]}}));
        assert!(write(&record_sources(), &s, &street, &body));
        assert_eq!(read(&record_sources(), &s, &street).as_ref(), Some(&body), "sent and received as kept");
        let doc: Value = serde_json::from_str(&memory.recall(FIRST_EDITS).unwrap()).unwrap();
        assert_eq!(doc["version"], json!(edits::CLAIMS_VERSION), "a build that does not know claims leaves the document alone");
    }

    #[test]
    fn each_kind_is_listed_read_written_and_removed_without_marking() {
        let (s, memory) = storage();
        let street = Id::new(Kind::Street, "w1~n2~n3");
        let junction = Id::new(Kind::Junction, "n7");
        let rule = Id::new(Kind::Rule, "r-abc");
        let area = Id::new(Kind::Area, AREA_RECORD);
        assert_eq!(ids(&record_sources(), &s), Vec::<Id>::new());
        let ring = json!([[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]]);
        let bodies = [
            (street.clone(), stamped(json!({"ways": [1], "street": {"x": 1}, "newer": {"z": [1]}}))),
            (junction.clone(), stamped(json!({"nodes": [7]}))),
            (rule.clone(), json!({"name": "R", "rule": {"kind": "car_free"}, "ring": ring})),
            (area.clone(), json!({"query": "area=45.5000,-73.6000&name=Home"})),
        ];
        for (id, body) in &bodies {
            assert!(write(&record_sources(), &s, id, body), "{id:?}");
            assert_eq!(read(&record_sources(), &s, id).as_ref(), Some(body), "{id:?}");
        }
        let mut listed = ids(&record_sources(), &s);
        listed.sort();
        assert_eq!(listed, [street.clone(), junction.clone(), rule.clone(), area.clone()]);
        for (id, _) in &bodies {
            assert!(remove(&record_sources(), &s, id), "{id:?}");
        }
        assert_eq!(read(&record_sources(), &s, &street), None);
        assert_eq!(read(&record_sources(), &s, &junction), None);
        assert_eq!(read(&record_sources(), &s, &rule), None);
        assert!(read(&record_sources(), &s, &area).is_some(), "the chosen area is never removed, only replaced");
        assert_eq!(memory.recall("cityloom-sync"), None, "reading and writing for the sync is not an edit");
    }

    #[test]
    fn a_milestone_is_listed_read_written_and_removed_in_its_project_without_marking() {
        let (s, memory) = storage();
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        let first = Id::new(Kind::Milestone, "m-abc");
        let other = Id::new(Kind::Milestone, "p1:m-def");
        let body = |name: &str| json!({"name": name, "created_at": "2027-01-01T00:00:00.000Z", "app_version": "9", "summary": {"streets": 1, "junctions": 0, "rules": 0}, "edits": {"version": 5}, "newer": [1]});
        for (id, name) in [(&first, "One"), (&other, "Two")] {
            assert!(write(&record_sources(), &s, id, &body(name)), "{id:?}");
            assert_eq!(read(&record_sources(), &s, id), Some(body(name)), "{id:?}");
        }
        assert!(memory.recall("cityloom-milestones@first").is_some() && memory.recall("cityloom-milestones@p1").is_some());
        let mut listed: Vec<Id> = ids(&record_sources(), &s).into_iter().filter(|id| id.kind == Kind::Milestone).collect();
        listed.sort();
        assert_eq!(listed, [first.clone(), other.clone()]);
        assert!(
            remove(&record_sources(), &s, &first) && remove(&record_sources(), &s, &other) && remove(&record_sources(), &s, &other),
            "removing what is gone is done"
        );
        assert_eq!((read(&record_sources(), &s, &first), read(&record_sources(), &s, &other)), (None, None));
        assert_eq!(memory.recall("cityloom-sync"), None, "reading and writing for the sync is not an edit");
    }

    #[test]
    fn a_standards_record_is_listed_read_written_and_removed_in_its_project_without_marking() {
        let (s, memory) = storage();
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        let first = Id::new(Kind::Standards, "current");
        let other = Id::new(Kind::Standards, "p1:current");
        let shipped = json!({"version": 1, "profile": {"shipped": "qc-mtq"}});
        let builtin = json!({"version": 1, "profile": "builtin"});
        for (id, body) in [(&first, &shipped), (&other, &builtin)] {
            assert!(write(&record_sources(), &s, id, body), "{id:?}");
            assert_eq!(read(&record_sources(), &s, id).as_ref(), Some(body), "{id:?}");
        }
        assert!(memory.recall("cityloom-project-standards@first").is_some() && memory.recall("cityloom-project-standards@p1").is_some());
        let mut listed: Vec<Id> = ids(&record_sources(), &s).into_iter().filter(|id| id.kind == Kind::Standards).collect();
        listed.sort();
        assert_eq!(listed, [first.clone(), other.clone()]);
        assert!(!write(&record_sources(), &s, &other, &json!({"version": 1, "profile": "nothing"})), "a body that is no profile is not kept");
        assert!(
            remove(&record_sources(), &s, &first) && remove(&record_sources(), &s, &other) && remove(&record_sources(), &s, &other),
            "removing what is gone is done"
        );
        assert_eq!((read(&record_sources(), &s, &first), read(&record_sources(), &s, &other)), (None, None));
        assert_eq!(memory.recall("cityloom-sync"), None, "reading and writing for the sync is not an edit");
    }

    #[test]
    fn a_standards_record_before_its_project_creates_no_project() {
        let (s, _) = storage();
        let body = json!({"version": 1, "profile": {"shipped": "qc-mtq"}});
        assert!(write(&record_sources(), &s, &Id::new(Kind::Standards, "p9:current"), &body), "kept, waiting for its project");
        assert!(ProjectStore::new(s.clone()).get("p9").is_none(), "no placeholder project is made for a profile");
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p9"), &project_body("Later")));
        assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Standards, "p9:current")), Some(body));
    }

    #[test]
    fn a_newer_standards_document_pauses_the_kind() {
        let (s, memory) = storage();
        memory.remember("cityloom-project-standards@first", r#"{"version":9,"profile":"later"}"#);
        assert!(!usable(&record_sources(), &s, Kind::Standards));
        assert!(usable(&record_sources(), &s, Kind::Street));
        assert!(!write(&record_sources(), &s, &Id::new(Kind::Standards, "current"), &json!({"version": 1, "profile": "builtin"})));
    }

    #[test]
    fn a_damaged_milestones_document_pauses_milestones_alone() {
        let (s, memory) = storage();
        memory.remember("cityloom-milestones@first", "not json");
        assert!(!usable(&record_sources(), &s, Kind::Milestone));
        assert!(usable(&record_sources(), &s, Kind::Street) && usable(&record_sources(), &s, Kind::Rule) && usable(&record_sources(), &s, Kind::Project));
        assert!(!write(&record_sources(), &s, &Id::new(Kind::Milestone, "m-abc"), &json!({"name": "A"})));
        assert!(!remove(&record_sources(), &s, &Id::new(Kind::Milestone, "m-abc")));
        assert_eq!(memory.recall("cityloom-milestones@first").as_deref(), Some("not json"), "not written over");
        assert_eq!(memory.recall("cityloom-milestones-damaged@first"), None, "and not copied aside: the editors do that");
    }

    #[test]
    fn a_presentation_is_listed_read_written_and_removed_in_its_project_without_marking() {
        let (s, memory) = storage();
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        let first = Id::new(Kind::Presentation, "current");
        let other = Id::new(Kind::Presentation, "p1:current");
        let body = |title: &str| json!({"version": 1, "language": "fr", "title": title, "steps": [{"place": "n1"}], "newer": [1]});
        for (id, title) in [(&first, "One"), (&other, "Two")] {
            assert!(write(&record_sources(), &s, id, &body(title)), "{id:?}");
            assert_eq!(read(&record_sources(), &s, id), Some(body(title)), "{id:?}");
        }
        assert!(memory.recall("cityloom-presentation@first").is_some() && memory.recall("cityloom-presentation@p1").is_some());
        let mut listed: Vec<Id> = ids(&record_sources(), &s).into_iter().filter(|id| id.kind == Kind::Presentation).collect();
        listed.sort();
        assert_eq!(listed, [first.clone(), other.clone()]);
        assert!(
            remove(&record_sources(), &s, &first) && remove(&record_sources(), &s, &other) && remove(&record_sources(), &s, &other),
            "removing what is gone is done"
        );
        assert_eq!((read(&record_sources(), &s, &first), read(&record_sources(), &s, &other)), (None, None));
        assert!(ids(&record_sources(), &s).iter().all(|id| id.kind != Kind::Presentation));
        assert_eq!(memory.recall("cityloom-sync"), None, "reading and writing for the sync is not an edit");
    }

    #[test]
    fn a_damaged_presentation_pauses_presentations_alone() {
        let (s, memory) = storage();
        memory.remember("cityloom-presentation@first", "not json");
        assert!(!usable(&record_sources(), &s, Kind::Presentation));
        assert!(
            usable(&record_sources(), &s, Kind::Street)
                && usable(&record_sources(), &s, Kind::Rule)
                && usable(&record_sources(), &s, Kind::Milestone)
                && usable(&record_sources(), &s, Kind::Project)
        );
        assert!(!write(&record_sources(), &s, &Id::new(Kind::Presentation, "current"), &json!({"version": 1})));
        assert!(!remove(&record_sources(), &s, &Id::new(Kind::Presentation, "current")));
        assert_eq!(memory.recall("cityloom-presentation@first").as_deref(), Some("not json"), "not written over");
        assert_eq!(memory.recall("cityloom-presentation-damaged@first"), None, "and not copied aside: the editors do that");
    }

    fn many_zone_record(zones: usize) -> Value {
        use crate::city::edits::StreetRecord;
        use crate::shared::catalogue::Side;
        use crate::street::model::{Street, zoned};
        let starts: Vec<i32> = (0..zones as i32).map(|i| i * 5_000).collect();
        let mut street = zoned(Street::sample(0, Side::Right), &starts, zones as i32 * 5_000);
        for (i, zone) in street.zones.iter_mut().enumerate() {
            let mut own = street.segments.clone();
            own[0].width_mm += 10 * i as i32;
            zone.segments = Some(own);
            zone.name = Some(format!("Zone {i}"));
        }
        let record = StreetRecord {
            ways: [7].into(),
            nodes: [1, 2].into(),
            leaving: [(1, 90)].into(),
            street,
            scenarios: Default::default(),
            claims: None,
            import: Some(edits::STALE_BEFORE_IMPORT),
        };
        serde_json::to_value(record).unwrap()
    }

    #[test]
    fn writing_a_zoned_street_through_the_sync_makes_the_document_the_import_stamp_version_so_an_older_build_will_not_touch_it() {
        let (s, memory) = storage();
        let version = || serde_json::from_str::<Value>(&memory.recall(FIRST_EDITS).unwrap()).unwrap()["version"].clone();
        let zoned = Id::new(Kind::Street, "w7~n1~n2");
        let body = many_zone_record(2);
        assert!(write(&record_sources(), &s, &zoned, &body));
        assert_eq!(version(), edits::IMPORT_STAMP_VERSION, "the newest version: a stamped record is kept, with its zones");
        assert_eq!(read(&record_sources(), &s, &zoned), Some(body), "and the record is read back whole");
    }

    #[test]
    fn a_many_zone_street_record_fits_a_keepalive_batch() {
        use crate::sync::model::{Entry, KEEPALIVE_BYTES, SyncDoc, next_batch};
        let body = many_zone_record(20);
        let mut doc = SyncDoc::new();
        doc.records
            .insert("street/w7~n1~n2".into(), Entry { edited_at: "2027-01-15T08:00:00.000Z".into(), pending: true, deleted: false, rev: 0, blocked: false });
        let batch = next_batch(&doc, &|_| Some(body.clone()), &|_| true, true);
        assert_eq!(batch.len(), 1, "a 20-zone record is sent in a keepalive batch");
        let size = serde_json::to_string(&batch[0]).unwrap().len();
        assert!(size < KEEPALIVE_BYTES, "{size} bytes");
    }

    #[test]
    fn an_area_that_is_not_an_area_is_refused() {
        let (s, _) = storage();
        let area = Id::new(Kind::Area, AREA_RECORD);
        assert!(!write(&record_sources(), &s, &area, &json!({"query": "area=nonsense"})));
        assert!(!write(&record_sources(), &s, &area, &json!({"other": 1})));
        assert_eq!(read(&record_sources(), &s, &area), None);
    }

    #[test]
    fn a_document_from_a_newer_build_or_a_damaged_one_is_unusable_and_never_written_or_replaced() {
        // sync_..._unusable: Review Focus 4
        let (s, memory) = storage();
        memory.remember(FIRST_EDITS, r#"{"version":99,"streets":{}}"#);
        memory.remember("cityloom-restrictions@first", "{broken");
        assert!(!usable(&record_sources(), &s, Kind::Street) && !usable(&record_sources(), &s, Kind::Junction) && !usable(&record_sources(), &s, Kind::Rule));
        assert!(usable(&record_sources(), &s, Kind::Area));
        assert!(!write(&record_sources(), &s, &Id::new(Kind::Street, "k"), &stamped(json!({}))));
        assert!(!write(&record_sources(), &s, &Id::new(Kind::Rule, "r-1"), &json!({"name": "x", "rule": {"kind": "car_free"}, "ring": []})));
        assert!(!remove(&record_sources(), &s, &Id::new(Kind::Street, "k")));
        assert!(!remove(&record_sources(), &s, &Id::new(Kind::Rule, "r-1")));
        assert_eq!(ids(&record_sources(), &s), Vec::<Id>::new());
        assert_eq!(memory.recall(FIRST_EDITS).as_deref(), Some(r#"{"version":99,"streets":{}}"#));
        assert_eq!(memory.recall("cityloom-restrictions@first").as_deref(), Some("{broken"));
        assert_eq!(memory.recall("cityloom-restrictions-damaged@first"), None, "no copy aside either: the editors do that when the person next edits");
    }

    fn project_body(name: &str) -> Value {
        json!({"id": "ignored", "name": name, "area": crate::shared::area::default_area().to_query(), "created_at": "2027-01-15T08:00:00.000Z"})
    }

    fn list_ids(s: &Rc<dyn Storage>) -> Vec<String> {
        ProjectStore::new(s.clone()).list().into_iter().map(|p| p.id).collect()
    }

    #[test]
    fn a_stale_record_is_neither_listed_nor_read() {
        // project `first` was never opened since the discard came, so its stale records are still kept
        let (s, memory) = storage();
        let doc = json!({
            "version": edits::IMPORT_STAMP_VERSION,
            "streets": {"w1~n1~n2": {"ways": [1]}, "w2~n2~n3": {"ways": [2], "import": edits::STALE_BEFORE_IMPORT}},
            "junctions": {"n7": {"nodes": [7], "import": 10}},
        });
        memory.remember(FIRST_EDITS, &doc.to_string());
        let (stale_street, stale_junction) = (Id::new(Kind::Street, "w1~n1~n2"), Id::new(Kind::Junction, "n7"));
        let stamped = Id::new(Kind::Street, "w2~n2~n3");
        assert_eq!(ids(&record_sources(), &s), [stamped.clone()]);
        assert_eq!((read(&record_sources(), &s, &stale_street), read(&record_sources(), &s, &stale_junction)), (None, None));
        assert_eq!(read(&record_sources(), &s, &stamped), Some(json!({"ways": [2], "import": edits::STALE_BEFORE_IMPORT})));
    }

    #[test]
    fn a_stale_body_is_not_written() {
        let (s, memory) = storage();
        let street = Id::new(Kind::Street, "w1~n1~n2");
        assert!(write(&record_sources(), &s, &street, &json!({"ways": [1], "import": 10})), "done with, so that it is not tried again");
        assert!(memory.recall(FIRST_EDITS).is_none_or(|doc| !doc.contains("w1~n1~n2")), "but not kept");
        assert!(write(&record_sources(), &s, &street, &json!({"ways": [1], "import": edits::STALE_BEFORE_IMPORT})));
        assert!(memory.recall(FIRST_EDITS).unwrap().contains("w1~n1~n2"), "a stamped one is");
    }

    #[test]
    fn two_projects_keep_the_same_place_apart_under_their_wire_keys() {
        let (s, memory) = storage();
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        let first = Id::new(Kind::Street, "w1");
        let other = Id::new(Kind::Street, "p1:w1");
        assert!(write(&record_sources(), &s, &first, &stamped(json!({"mine": "first"}))));
        assert!(write(&record_sources(), &s, &other, &stamped(json!({"mine": "p1"}))));
        let mut listed = ids(&record_sources(), &s);
        listed.sort();
        assert_eq!(listed, [other.clone(), first.clone(), Id::new(Kind::Project, "p1")]);
        assert!(memory.recall("cityloom-edits@p1").unwrap().contains("\"p1\""));
        assert!(!memory.recall("cityloom-edits@p1").unwrap().contains("\"first\""));
        assert!(memory.recall("cityloom-edits@first").unwrap().contains("\"first\""));
        assert_eq!(memory.recall(EDITS_KEY), None, "the first project's records are its own too");
        assert_eq!(read(&record_sources(), &s, &first), Some(stamped(json!({"mine": "first"}))));
        assert_eq!(read(&record_sources(), &s, &other), Some(stamped(json!({"mine": "p1"}))));
        assert!(remove(&record_sources(), &s, &other));
        assert_eq!(read(&record_sources(), &s, &other), None);
        assert_eq!(read(&record_sources(), &s, &first), Some(stamped(json!({"mine": "first"}))), "removing it from p1 leaves the first project's");
        assert_eq!(memory.recall("cityloom-sync"), None);
    }

    #[test]
    fn a_copy_of_a_shared_design_is_never_listed_read_or_sent() {
        let (s, _) = storage();
        let mut draft = Draft::new();
        assert!(draft.put_raw(STREETS, "w1", json!({"mine": "shared"})));
        let copy =
            crate::project::copies::keep(&s, "tok", "Shared", &crate::shared::area::default_area().to_query(), &[(EDITS_KEY, &draft.to_json())]).unwrap();
        assert!(crate::project::context::find(&*s, &copy).is_some(), "the pages find it");
        assert!(ProjectStore::new(s.clone()).get(&copy).is_none(), "the person's list does not");
        assert!(!projects(&record_sources(), &s).contains(&copy));
        assert!(ids(&record_sources(), &s).iter().all(|id| !id.key.starts_with(&copy)), "{:?}", ids(&record_sources(), &s));
        assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Project, &copy)), None, "its record never leaves the device");
        assert!(usable(&record_sources(), &s, Kind::Street));
    }

    #[test]
    fn rules_and_the_area_go_by_project_too() {
        let (s, memory) = storage();
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        let ring = json!([[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]]);
        let rule = Id::new(Kind::Rule, "p1:r-abc");
        let area = Id::new(Kind::Area, "p1:current");
        assert!(write(&record_sources(), &s, &rule, &json!({"name": "R", "rule": {"kind": "car_free"}, "ring": ring})));
        assert!(write(&record_sources(), &s, &area, &json!({"query": "area=45.5000,-73.6000&name=Home"})));
        assert!(memory.recall("cityloom-restrictions@p1").is_some_and(|d| d.contains("r-abc")));
        assert_eq!(memory.recall("cityloom-area@p1").as_deref(), Some("area=45.5000,-73.6000&name=Home"));
        assert_eq!(memory.recall("cityloom-restrictions"), None);
        assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Rule, "r-abc")), None, "the first project has no such rule");
        let mut listed = ids(&record_sources(), &s);
        listed.sort();
        assert_eq!(listed, [rule.clone(), area.clone(), Id::new(Kind::Project, "p1")]);
    }

    #[test]
    fn a_project_record_is_kept_in_the_list_without_a_mark_and_replaced_in_place() {
        let (s, memory) = storage();
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p2"), &project_body("Rosemont")));
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Le Plateau")));
        let list = ProjectStore::new(s.clone()).list();
        assert_eq!(list.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect::<Vec<_>>(), [("p1", "Le Plateau"), ("p2", "Rosemont")]);
        assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Project, "p1")).unwrap()["name"], "Le Plateau");
        assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Project, "p1")).unwrap()["id"], "p1", "the key names the project, not the body");
        assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Project, "p9")), None);
        assert_eq!(memory.recall("cityloom-sync"), None, "the sync's own writes are never marked");
    }

    #[test]
    fn a_project_record_that_is_not_a_project_is_refused() {
        let (s, _) = storage();
        let p1 = Id::new(Kind::Project, "p1");
        assert!(!write(&record_sources(), &s, &p1, &json!({"name": "No area"})));
        assert!(!write(&record_sources(), &s, &p1, &json!({"name": "X", "area": "area=nonsense", "created_at": "2027-01-15T08:00:00.000Z"})));
        assert!(!write(&record_sources(), &s, &Id::new(Kind::Project, "Not An Id"), &project_body("X")));
        assert_eq!(list_ids(&s), Vec::<String>::new());
    }

    #[test]
    fn removing_a_project_record_removes_its_places_and_its_entry_without_a_mark() {
        let (s, memory) = storage();
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p2"), &project_body("Rosemont")));
        assert!(write(&record_sources(), &s, &Id::new(Kind::Street, "p1:w1"), &stamped(json!({"x": 1}))));
        assert!(write(&record_sources(), &s, &Id::new(Kind::Street, "p2:w1"), &stamped(json!({"x": 2}))));
        assert!(ProjectStore::new(s.clone()).open("p1"));
        assert!(remove(&record_sources(), &s, &Id::new(Kind::Project, "p1")));
        assert_eq!(list_ids(&s), ["p2"]);
        assert!(memory.recall("cityloom-edits@p1").is_none_or(|v| v.is_empty()));
        assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Street, "p1:w1")), None);
        assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Street, "p2:w1")), Some(stamped(json!({"x": 2}))));
        assert_eq!(ProjectStore::new(s.clone()).last_opened(), None);
        assert_eq!(memory.recall("cityloom-sync"), None);
        assert!(remove(&record_sources(), &s, &Id::new(Kind::Project, "p1")), "removing what is gone is done");
    }

    #[test]
    fn a_record_for_a_project_not_in_the_list_brings_a_placeholder_that_its_own_record_replaces() {
        let (s, memory) = storage();
        memory.set_now(1_800_000_000_000);
        assert!(write(&record_sources(), &s, &Id::new(Kind::Street, "p9:w1"), &stamped(json!({"x": 1}))));
        let placeholder = ProjectStore::new(s.clone()).get("p9").expect("its places are reachable");
        assert_eq!(placeholder.name, PLACEHOLDER_NAME);
        assert_eq!(placeholder.area, crate::shared::area::default_area().to_query());
        assert_eq!(placeholder.created_at, crate::sync::model::stamp(1_800_000_000_000));
        assert!(placeholder.placeholder);
        assert!(write(&record_sources(), &s, &Id::new(Kind::Street, "p9:w2"), &stamped(json!({"x": 2}))));
        assert_eq!(ProjectStore::new(s.clone()).list().len(), 1, "one placeholder");
        // the placeholder never leaves the device: it would replace the project's name elsewhere
        assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Project, "p9")), None);
        assert!(!ids(&record_sources(), &s).contains(&Id::new(Kind::Project, "p9")));
        assert!(ids(&record_sources(), &s).contains(&Id::new(Kind::Street, "p9:w1")), "its places do go");
        assert!(write(
            &record_sources(),
            &s,
            &Id::new(Kind::Project, "p9"),
            &json!({"name": "Verdun", "area": crate::shared::area::default_area().to_query(), "created_at": "2027-01-15T08:00:00.000Z", "placeholder": true})
        ));
        let list = ProjectStore::new(s.clone()).list();
        assert_eq!(list.iter().map(|p| (p.id.as_str(), p.name.as_str(), p.placeholder)).collect::<Vec<_>>(), [("p9", "Verdun", false)]);
        assert!(ids(&record_sources(), &s).contains(&Id::new(Kind::Project, "p9")));
        assert_eq!(read(&record_sources(), &s, &Id::new(Kind::Street, "p9:w1")), Some(stamped(json!({"x": 1}))));
        assert_eq!(memory.recall("cityloom-sync"), None);
    }

    #[test]
    fn removing_a_record_of_a_project_not_in_the_list_adds_nothing() {
        let (s, memory) = storage();
        assert!(remove(&record_sources(), &s, &Id::new(Kind::Street, "p8:w1")));
        assert!(remove(&record_sources(), &s, &Id::new(Kind::Rule, "p8:r-abc")));
        assert_eq!(list_ids(&s), Vec::<String>::new());
        assert_eq!(memory.recall("cityloom-edits@p8"), None);
        assert_eq!(memory.recall("cityloom-restrictions@p8"), None);
    }

    #[test]
    fn a_record_for_a_project_is_refused_while_the_list_cannot_be_changed() {
        let (s, memory) = storage();
        memory.remember(crate::project::PROJECTS_KEY, r#"{"version":99,"projects":[]}"#);
        assert!(!usable(&record_sources(), &s, Kind::Project));
        assert!(!write(&record_sources(), &s, &Id::new(Kind::Street, "p9:w1"), &stamped(json!({"x": 1}))));
        assert!(!write(&record_sources(), &s, &Id::new(Kind::Project, "p9"), &project_body("Verdun")));
        assert!(!remove(&record_sources(), &s, &Id::new(Kind::Project, "p9")));
        assert_eq!(memory.recall("cityloom-edits@p9"), None);
    }

    #[test]
    fn the_places_wait_while_work_from_before_projects_waits_to_be_moved() {
        let (s, memory) = storage();
        for legacy in ["cityloom-edits", "cityloom-restrictions"] {
            memory.remember(legacy, "{}");
            for kind in [Kind::Street, Kind::Junction, Kind::Rule, Kind::Area] {
                assert!(!usable(&record_sources(), &s, kind), "{legacy}: {kind:?}");
            }
            assert!(usable(&record_sources(), &s, Kind::Project), "the projects still come and go: a pulled `first` takes the work");
            memory.remember(legacy, " ");
            assert!(usable(&record_sources(), &s, Kind::Street), "a blank key is no work");
        }
        // with another project listed the move can no longer run: nothing waits on it
        memory.remember("cityloom-edits", "{}");
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        assert!(usable(&record_sources(), &s, Kind::Street));
    }

    #[test]
    fn work_under_the_old_keys_is_held_only_while_the_move_is_unfinished() {
        let (s, memory) = storage();
        let street = Id::new(Kind::Street, "w1");
        let area = Id::new(Kind::Area, AREA_RECORD);
        // nothing kept under the old edits or rules: no move is waiting, nothing is held, not even an area left behind
        memory.remember("cityloom-area", &crate::shared::area::default_area().to_query());
        assert!(legacy_hold(&record_sources(), &s).is_none());
        let mut draft = Draft::new();
        assert!(draft.put_raw(STREETS, "w1", stamped(json!({"x": 1}))));
        memory.remember(EDITS_KEY, &draft.to_json());
        let hold = legacy_hold(&record_sources(), &s).expect("a move is waiting");
        assert!(hold.holds(&street));
        assert!(!hold.holds(&Id::new(Kind::Street, "w2")), "gone from the old document: a removal");
        assert!(!hold.holds(&Id::new(Kind::Street, "p1:w1")), "another project's");
        assert!(hold.holds(&area), "a Montreal area the move would take");
        // an area the move would leave behind is not held
        memory.remember("cityloom-area", &crate::shared::area::Area::new("Berlin", 52.5, 13.4).to_query());
        assert!(!legacy_hold(&record_sources(), &s).unwrap().holds(&area));
        // once `first` holds it, it is sent from there
        assert!(write(&record_sources(), &s, &street, &stamped(json!({"x": 2}))));
        assert!(!legacy_hold(&record_sources(), &s).unwrap().holds(&street));
    }

    #[test]
    fn an_old_document_that_cannot_be_read_holds_every_record_of_its_kinds() {
        let (s, memory) = storage();
        memory.remember(EDITS_KEY, "{broken");
        let hold = legacy_hold(&record_sources(), &s).expect("a move is waiting");
        assert!(hold.holds(&Id::new(Kind::Street, "w9")) && hold.holds(&Id::new(Kind::Junction, "n9")));
        assert!(!hold.holds(&Id::new(Kind::Rule, "r-9")), "the rules are readable, and hold none");
        memory.remember(EDITS_KEY, "");
        memory.remember("cityloom-restrictions", "{broken");
        let hold = legacy_hold(&record_sources(), &s).expect("a move is waiting");
        assert!(hold.holds(&Id::new(Kind::Rule, "r-9")));
        assert!(!hold.holds(&Id::new(Kind::Street, "w9")));
    }

    #[test]
    fn a_damaged_document_in_any_project_pauses_its_kind() {
        let (s, memory) = storage();
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        assert!(usable(&record_sources(), &s, Kind::Street) && usable(&record_sources(), &s, Kind::Rule) && usable(&record_sources(), &s, Kind::Project));
        memory.remember("cityloom-edits@p1", "{broken");
        assert!(!usable(&record_sources(), &s, Kind::Street) && !usable(&record_sources(), &s, Kind::Junction));
        assert!(usable(&record_sources(), &s, Kind::Rule));
        assert!(!write(&record_sources(), &s, &Id::new(Kind::Street, "p1:w1"), &stamped(json!({}))));
        assert_eq!(memory.recall("cityloom-edits@p1").as_deref(), Some("{broken"));
    }

    #[test]
    fn a_wire_key_over_two_hundred_characters_is_not_listed_but_stays_readable() {
        // Review Focus 1. A random project id has 14 characters: with its `:` a 190-character key becomes 205.
        let (s, _) = storage();
        let project = "p-0123456789ab";
        assert!(write(&record_sources(), &s, &Id::new(Kind::Project, project), &project_body("Plateau")));
        let long = format!("w{}", "1".repeat(189));
        assert_eq!(long.len(), 190);
        let id = Id::new(Kind::Street, &format!("{project}:{long}"));
        assert_eq!(id.key.len(), 205);
        assert!(write(&record_sources(), &s, &id, &stamped(json!({"x": 1}))));
        assert!(write(&record_sources(), &s, &Id::new(Kind::Street, &long), &stamped(json!({"x": 2}))));
        let listed = ids(&record_sources(), &s);
        assert!(!listed.contains(&id), "{} characters", id.key.len());
        assert!(listed.contains(&Id::new(Kind::Street, &long)), "the first project's bare key fits");
        assert_eq!(read(&record_sources(), &s, &id), Some(stamped(json!({"x": 1}))));
    }

    #[test]
    fn a_key_the_server_would_refuse_is_not_listed() {
        let (s, _) = storage();
        assert!(write(&record_sources(), &s, &Id::new(Kind::Street, "has space"), &stamped(json!({}))));
        assert!(write(&record_sources(), &s, &Id::new(Kind::Street, "fine"), &stamped(json!({}))));
        assert_eq!(ids(&record_sources(), &s), [Id::new(Kind::Street, "fine")]);
    }
}
