//! The stores' records as the sync carries them: raw JSON by kind and key, read and written with nothing added or
//! dropped (a newer build's fields pass through), and never marked (a marked record would be sent back). A kind whose
//! document is damaged or from a newer build, in any project, is not `usable`: nothing is read, listed, written or
//! replaced for it.
//!
//! Every function takes the ROOT storage. A record's key is its wire key (`shared::project_id`): the project is read
//! from it and the record is kept in that project's own documents (`ScopedStorage`). A `project` record is the
//! project's entry in the list (`ProjectStore`), its key the project id.
//!
//! A photo is kept in the photo store, which answers later: `Photos` reads, writes and removes it, and `read`, `write`
//! and `remove` take no part.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use crate::city::edits::{self, Document, Draft, EDITS_KEY, JUNCTIONS, STREETS};
use crate::city::store::AREA_KEY;
use crate::place::area::Area;
use crate::presentation::model::read_photo;
use crate::presentation::store::{PresentationStore, RECORD};
use crate::project::migrate::{area_moved, legacy_kept, legacy_waiting};
use crate::project::model::Project;
use crate::project::store::{self as projects, ProjectStore};
use crate::restriction::store::RestrictionStore;
use crate::shared::ports::{Photo, PhotoStore, Storage};
use crate::shared::project_id::{FIRST, photo_key, split_key, valid, wire_key};
use crate::shared::scoped::ScopedStorage;
use crate::standards::per_project;
use crate::sync::model::{Id, Kind, valid_key};
use crate::timeline::store::MilestoneStore;

type Shared = Rc<dyn Storage>;

/// The first project, always, and every listed one.
pub fn projects(storage: &Shared) -> Vec<String> {
    let mut out = vec![FIRST.to_string()];
    out.extend(ProjectStore::new(storage.clone()).list().into_iter().map(|p| p.id).filter(|id| id != FIRST));
    out
}

/// `project`'s own view of the root storage.
pub fn scoped(storage: &Shared, project: &str) -> Shared {
    Rc::new(ScopedStorage::new(storage.clone(), project))
}

fn edits_draft(storage: &Shared) -> Option<Draft> {
    match edits::draft(storage.recall(EDITS_KEY).as_deref()) {
        Ok(draft) => Some(draft),
        Err(Document::Empty) => Some(Draft::new()),
        Err(_) => None,
    }
}

fn section(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Street => Some(STREETS),
        Kind::Junction => Some(JUNCTIONS),
        Kind::Rule | Kind::Area | Kind::Project | Kind::Milestone | Kind::Presentation | Kind::Photo | Kind::Standards => None,
    }
}

/// Whether one project's document of this kind can be read and changed.
fn usable_in(scoped: &Shared, kind: Kind) -> bool {
    match kind {
        Kind::Street | Kind::Junction => edits_draft(scoped).is_some(),
        Kind::Rule => RestrictionStore::new(scoped.clone()).is_usable(),
        Kind::Milestone => MilestoneStore::new(scoped.clone()).is_usable(),
        Kind::Presentation => PresentationStore::new(scoped.clone()).is_usable(),
        // A damaged or newer profile document is never written over by the sync (the person's next choice replaces a
        // damaged one).
        Kind::Standards => per_project::read(&**scoped) != per_project::Read::Unreadable,
        // A photo is a value of its own in the photo store: no document of them can be damaged. A store that cannot be
        // read leaves them waiting, and pauses nothing.
        Kind::Area | Kind::Project | Kind::Photo => true,
    }
}

/// Whether this kind's documents can be read and changed: the list for projects, else the kind's document in every
/// project (one damaged project pauses the kind, so nothing is ever written over it).
/// While the work from before projects waits to be moved into `first` (`project::migrate::legacy_waiting`), no place
/// is: their entries name bare keys, `first`'s, whose documents do not hold them yet, and a pending one would go up as
/// a removal.
pub fn usable(storage: &Shared, kind: Kind) -> bool {
    match kind {
        Kind::Project => ProjectStore::new(storage.clone()).is_usable(),
        _ => !legacy_waiting(storage) && projects(storage).iter().all(|project| usable_in(&scoped(storage, project), kind)),
    }
}

/// Every record the stores hold, in every project, whose kind is usable there and whose wire key the server would
/// take, and every listed project's own record. A key the server would refuse stays on this device, readable. A stale
/// street or junction record is left out: it is never sent.
pub fn ids(storage: &Shared) -> Vec<Id> {
    let mut out = Vec::new();
    for project in projects(storage) {
        let draft = edits_draft(&scoped(storage, &project));
        let stale = |kind: Kind, key: &str| {
            let record = section(kind).zip(draft.as_ref()).and_then(|(section, draft)| draft.get_raw(section, key));
            record.is_some_and(edits::is_stale)
        };
        let records = projects::records(storage, &project).into_iter().filter(|(kind, key)| !stale(*kind, key));
        out.extend(records.map(|(kind, key)| Id { kind, key: wire_key(&project, &key) }));
    }
    out.extend(ProjectStore::new(storage.clone()).list().into_iter().filter(|p| !p.placeholder).map(|p| Id::new(Kind::Project, &p.id)));
    out.retain(|id| valid_key(&id.key));
    out
}

/// The record as kept. A placeholder project is not one, nor a copy of a shared design (`project::copies`, which
/// `ProjectStore::list` does not hold): neither leaves the device; nor is a stale street or junction record
/// (`edits::is_stale`), which the project's discard removes when it is next opened.
pub fn read(storage: &Shared, id: &Id) -> Option<Value> {
    if id.kind == Kind::Project {
        let listed = ProjectStore::new(storage.clone()).list().into_iter().find(|p| p.id == id.key);
        return listed.filter(|p| !p.placeholder).and_then(|p| serde_json::to_value(p).ok());
    }
    let (project, key) = split_key(&id.key);
    let storage = &scoped(storage, project);
    match id.kind {
        Kind::Street | Kind::Junction => edits_draft(storage)?.get_raw(section(id.kind)?, key).filter(|r| !edits::is_stale(r)).cloned(),
        Kind::Rule => RestrictionStore::new(storage.clone()).raw(key),
        Kind::Milestone => MilestoneStore::new(storage.clone()).raw(key),
        Kind::Presentation => PresentationStore::new(storage.clone()).raw().filter(|_| key == RECORD),
        Kind::Area => storage.recall(AREA_KEY).filter(|q| Area::from_query(q).is_some()).map(|query| json!({ "query": query })),
        Kind::Standards => match per_project::read(&**storage) {
            per_project::Read::Kept(kept) => Some(per_project::document(&kept)),
            _ => None,
        },
        Kind::Project | Kind::Photo => None,
    }
}

/// The keys a document kept from before projects holds, or all of them where it cannot be read (damaged, or a newer
/// build's): what it holds is not known, so nothing of its kinds may go up as a removal.
enum Held {
    Keys(BTreeSet<String>),
    All,
}

impl Held {
    fn has(&self, key: &str) -> bool {
        match self {
            Held::Keys(keys) => keys.contains(key),
            Held::All => true,
        }
    }
}

/// What an unfinished move still holds under the bare keys and `first`'s documents do not, read once for a push.
pub struct LegacyHold {
    streets: Held,
    junctions: Held,
    rules: Held,
    /// A Montreal area the move would take is kept under the bare key.
    area: bool,
    first_streets: BTreeSet<String>,
    first_junctions: BTreeSet<String>,
    first_rules: BTreeSet<String>,
    first_area: bool,
}

/// While a move from before projects is unfinished (`project::migrate::legacy_kept`: it failed, or can no longer run
/// since another project is listed), the records it has not taken yet; None where no move is unfinished. Takes the
/// root storage, over which the stores read the bare keys: the documents from before projects.
pub fn legacy_hold(storage: &Shared) -> Option<LegacyHold> {
    if !legacy_kept(storage) {
        return None;
    }
    let keys = |draft: &Draft, section: &str| draft.raw_keys(section).into_iter().collect::<BTreeSet<_>>();
    let (streets, junctions) = match edits::draft(storage.recall(EDITS_KEY).as_deref()) {
        Ok(draft) => (Held::Keys(keys(&draft, STREETS)), Held::Keys(keys(&draft, JUNCTIONS))),
        Err(Document::Empty) => (Held::Keys(BTreeSet::new()), Held::Keys(BTreeSet::new())),
        Err(_) => (Held::All, Held::All),
    };
    let old_rules = RestrictionStore::new(storage.clone());
    let rules = if old_rules.is_usable() { Held::Keys(old_rules.raw_ids().into_iter().collect()) } else { Held::All };
    let first = scoped(storage, FIRST);
    let first_draft = edits_draft(&first).unwrap_or_else(Draft::new);
    Some(LegacyHold {
        streets,
        junctions,
        rules,
        area: storage.recall(AREA_KEY).is_some_and(|query| area_moved(&query)),
        first_streets: keys(&first_draft, STREETS),
        first_junctions: keys(&first_draft, JUNCTIONS),
        first_rules: RestrictionStore::new(first.clone()).raw_ids().into_iter().collect(),
        first_area: first.recall(AREA_KEY).is_some_and(|query| Area::from_query(&query).is_some()),
    })
}

impl LegacyHold {
    /// Whether the record is a first-project one the old documents still hold and `first`'s do not: its pending entry
    /// is not to be sent, since with no body it would go up as a removal. A record neither holds was removed, and its
    /// removal goes up.
    pub fn holds(&self, id: &Id) -> bool {
        let (project, key) = split_key(&id.key);
        if project != FIRST {
            return false;
        }
        match id.kind {
            Kind::Street => !self.first_streets.contains(key) && self.streets.has(key),
            Kind::Junction => !self.first_junctions.contains(key) && self.junctions.has(key),
            Kind::Rule => !self.first_rules.contains(key) && self.rules.has(key),
            Kind::Area => !self.first_area && self.area,
            // Milestones began with projects: no document from before them holds any.
            Kind::Project | Kind::Milestone | Kind::Presentation | Kind::Photo | Kind::Standards => false,
        }
    }
}

/// Keeps `body` as the record. False where the kind's document is unusable (damaged or a newer build's: it is not
/// written or replaced), the body is not what the kind holds (an area that is not an area) or storage refused. A record
/// of a project the list does not hold adds a placeholder project, so it can be reached; the project's own record
/// replaces the placeholder. A project's profile alone adds none: it is kept under the project's keys, in force once the
/// project's own record arrives, and a project an older build deleted (its profile record left on the server) never
/// comes back for it. A stale street or junction body (`edits::is_stale`) is not kept, and the write says yes.
pub fn write(storage: &Shared, id: &Id, body: &Value) -> bool {
    let list = ProjectStore::new(storage.clone());
    if id.kind == Kind::Project {
        // The key names the project, whatever the body says.
        let mut body = body.clone();
        let Some(fields) = body.as_object_mut() else { return false };
        fields.insert("id".into(), json!(id.key));
        let Ok(project) = serde_json::from_value::<Project>(body) else { return false };
        let project = Project { placeholder: false, ..project };
        return valid(&project.id) && Area::from_query(&project.area).is_some() && list.put_raw(project);
    }
    let (project, key) = split_key(&id.key);
    // The list is checked first: a record must not be kept where no project could reach it.
    let listed = list.get(project).is_some();
    if !listed && !list.is_usable() {
        return false;
    }
    write_in(&scoped(storage, project), id.kind, key, body) && (listed || id.kind == Kind::Standards || list.ensure(project))
}

/// Whether this build can ever keep `body` as the record `id`. Not a photo it cannot read, not a
/// presentation a newer build wrote or one in a shape this build cannot read, and not a standards profile the pages
/// could not read (a newer build's, or with figures this build refuses: checked as `per_project::parse` reads it). A
/// write that fails for any other record, or for want of room, is a failure to try again.
pub fn keeps(id: &Id, body: &Value) -> bool {
    match id.kind {
        Kind::Photo => photo_of(&id.key, body).is_some(),
        Kind::Presentation => split_key(&id.key).1 == RECORD && PresentationStore::can_keep(body),
        Kind::Standards => per_project::parse(body).is_some(),
        Kind::Street | Kind::Junction | Kind::Rule | Kind::Area | Kind::Project | Kind::Milestone => true,
    }
}

fn write_in(storage: &Shared, kind: Kind, key: &str, body: &Value) -> bool {
    match kind {
        Kind::Street | Kind::Junction => {
            let (Some(mut draft), Some(section)) = (edits_draft(storage), section(kind)) else { return false };
            // A stale record is not kept; it is done with all the same, so that it is not pulled again and again (the
            // view-model answers it with a removal before it gets here).
            if edits::is_stale(body) {
                return true;
            }
            draft.put_raw(section, key, body.clone()) && storage.remember(EDITS_KEY, &draft.to_json())
        }
        Kind::Rule => {
            // `put_raw` goes through the store's own write, which copies a damaged document aside and replaces it; the
            // sync never does that (the editors do, when the person next edits), so the document must be usable.
            let rules = RestrictionStore::new(storage.clone());
            rules.is_usable() && rules.put_raw(key, body.clone())
        }
        Kind::Milestone => {
            let milestones = MilestoneStore::new(storage.clone());
            milestones.is_usable() && milestones.put_raw(key, body.clone())
        }
        Kind::Presentation => key == RECORD && PresentationStore::new(storage.clone()).put_raw(body.clone()),
        Kind::Area => match body.get("query").and_then(Value::as_str) {
            Some(query) if Area::from_query(query).is_some() => storage.remember(AREA_KEY, query),
            _ => false,
        },
        Kind::Standards => usable_in(storage, kind) && per_project::parse(body).is_some() && storage.remember(per_project::KEY, &body.to_string()),
        // A photo is kept by `Photos::write`.
        Kind::Project | Kind::Photo => false,
    }
}

/// Removes the record; false where the kind's document is unusable. A record that is not kept is removed already
/// (nothing is written, so no project's documents appear for it). The chosen area is never removed (there is always
/// one to open): that is a no-op that says yes. Removing a `project` record removes the project's places with it.
pub fn remove(storage: &Shared, id: &Id) -> bool {
    if id.kind == Kind::Project {
        return ProjectStore::new(storage.clone()).remove_raw(&id.key);
    }
    let (project, key) = split_key(&id.key);
    let storage = &scoped(storage, project);
    match id.kind {
        Kind::Street | Kind::Junction => {
            let (Some(mut draft), Some(section)) = (edits_draft(storage), section(id.kind)) else { return false };
            if draft.get_raw(section, key).is_none() {
                return true;
            }
            draft.remove_raw(section, key);
            storage.remember(EDITS_KEY, &draft.to_json())
        }
        Kind::Rule => {
            let rules = RestrictionStore::new(storage.clone());
            rules.is_usable() && (!rules.raw_ids().iter().any(|held| held == key) || rules.remove_raw(key))
        }
        Kind::Milestone => {
            let milestones = MilestoneStore::new(storage.clone());
            milestones.is_usable() && (!milestones.raw_ids().iter().any(|held| held == key) || milestones.remove_raw(key))
        }
        Kind::Presentation => key != RECORD || PresentationStore::new(storage.clone()).remove_raw(),
        // Without its record the project is one from before (it follows the browser's choice).
        Kind::Standards => {
            usable_in(storage, id.kind) && (storage.recall(per_project::KEY).is_none_or(|t| t.is_empty()) || storage.remember(per_project::KEY, ""))
        }
        // The chosen area is never removed.
        Kind::Area | Kind::Project => true,
        // A photo is removed by `Photos::remove`.
        Kind::Photo => false,
    }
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

/// The photo a record's body holds, its id the record's key whatever the body says; None where the body is not one, by
/// the checks a share link's and an archive's photos pass (`presentation::model::read_photo`).
fn photo_of(wire: &str, body: &Value) -> Option<Photo> {
    read_photo(split_key(wire).1, body)
}

/// Whether a step of its project's presentation names the photo, or the presentation cannot be read to say.
pub fn named(storage: &Shared, wire: &str) -> bool {
    let (project, id) = split_key(wire);
    let store = PresentationStore::new(scoped(storage, project));
    !store.is_usable() || store.load().steps.iter().any(|step| step.photos.iter().any(|photo| photo == id))
}

/// The photo records: the store, and the bodies read from it for the pushes, by wire key.
pub struct Photos {
    store: Rc<dyn PhotoStore>,
    cache: Rc<RefCell<BTreeMap<String, Value>>>,
}

impl Photos {
    pub fn new(store: Rc<dyn PhotoStore>) -> Photos {
        Photos { store, cache: Rc::default() }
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
        let list = ProjectStore::new(storage.clone());
        let listed = list.get(&project).is_some();
        // The list is checked first: a photo must not be kept where no project could reach it.
        let Some(photo) = photo_of(&id.key, body).filter(|_| listed || list.is_usable()) else { return done(false) };
        self.store.put(&store_key(&id.key), photo, Box::new(move |put| done(put.is_ok() && (listed || list.ensure(&project)))));
    }

    /// Removes the photo `id`; tells `done` once the store holds it no more, or that it could not be made to.
    pub fn remove(&self, id: &Id, done: Box<dyn FnOnce(bool)>) {
        self.store.remove(&store_key(&id.key), done);
    }

    /// Removes every photo of a project that was removed.
    pub fn forget_project(&self, project: &str) {
        projects::remove_photos(&self.store, project);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::store::PLACEHOLDER_NAME;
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
        assert!(write(&s, &street, &body));
        assert_eq!(read(&s, &street).as_ref(), Some(&body), "sent and received as kept");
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
        assert_eq!(ids(&s), Vec::<Id>::new());
        let ring = json!([[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]]);
        let bodies = [
            (street.clone(), stamped(json!({"ways": [1], "street": {"x": 1}, "newer": {"z": [1]}}))),
            (junction.clone(), stamped(json!({"nodes": [7]}))),
            (rule.clone(), json!({"name": "R", "rule": {"kind": "car_free"}, "ring": ring})),
            (area.clone(), json!({"query": "area=45.5000,-73.6000&name=Home"})),
        ];
        for (id, body) in &bodies {
            assert!(write(&s, id, body), "{id:?}");
            assert_eq!(read(&s, id).as_ref(), Some(body), "{id:?}");
        }
        let mut listed = ids(&s);
        listed.sort();
        assert_eq!(listed, [street.clone(), junction.clone(), rule.clone(), area.clone()]);
        for (id, _) in &bodies {
            assert!(remove(&s, id), "{id:?}");
        }
        assert_eq!(read(&s, &street), None);
        assert_eq!(read(&s, &junction), None);
        assert_eq!(read(&s, &rule), None);
        assert!(read(&s, &area).is_some(), "the chosen area is never removed, only replaced");
        assert_eq!(memory.recall("cityloom-sync"), None, "reading and writing for the sync is not an edit");
    }

    #[test]
    fn a_milestone_is_listed_read_written_and_removed_in_its_project_without_marking() {
        let (s, memory) = storage();
        assert!(write(&s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        let first = Id::new(Kind::Milestone, "m-abc");
        let other = Id::new(Kind::Milestone, "p1:m-def");
        let body = |name: &str| json!({"name": name, "created_at": "2027-01-01T00:00:00.000Z", "app_version": "9", "summary": {"streets": 1, "junctions": 0, "rules": 0}, "edits": {"version": 5}, "newer": [1]});
        for (id, name) in [(&first, "One"), (&other, "Two")] {
            assert!(write(&s, id, &body(name)), "{id:?}");
            assert_eq!(read(&s, id), Some(body(name)), "{id:?}");
        }
        assert!(memory.recall("cityloom-milestones@first").is_some() && memory.recall("cityloom-milestones@p1").is_some());
        let mut listed: Vec<Id> = ids(&s).into_iter().filter(|id| id.kind == Kind::Milestone).collect();
        listed.sort();
        assert_eq!(listed, [first.clone(), other.clone()]);
        assert!(remove(&s, &first) && remove(&s, &other) && remove(&s, &other), "removing what is gone is done");
        assert_eq!((read(&s, &first), read(&s, &other)), (None, None));
        assert_eq!(memory.recall("cityloom-sync"), None, "reading and writing for the sync is not an edit");
    }

    #[test]
    fn a_standards_record_is_listed_read_written_and_removed_in_its_project_without_marking() {
        let (s, memory) = storage();
        assert!(write(&s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        let first = Id::new(Kind::Standards, "current");
        let other = Id::new(Kind::Standards, "p1:current");
        let shipped = json!({"version": 1, "profile": {"shipped": "qc-mtq"}});
        let builtin = json!({"version": 1, "profile": "builtin"});
        for (id, body) in [(&first, &shipped), (&other, &builtin)] {
            assert!(write(&s, id, body), "{id:?}");
            assert_eq!(read(&s, id).as_ref(), Some(body), "{id:?}");
        }
        assert!(memory.recall("cityloom-project-standards@first").is_some() && memory.recall("cityloom-project-standards@p1").is_some());
        let mut listed: Vec<Id> = ids(&s).into_iter().filter(|id| id.kind == Kind::Standards).collect();
        listed.sort();
        assert_eq!(listed, [first.clone(), other.clone()]);
        assert!(!write(&s, &other, &json!({"version": 1, "profile": "nothing"})), "a body that is no profile is not kept");
        assert!(remove(&s, &first) && remove(&s, &other) && remove(&s, &other), "removing what is gone is done");
        assert_eq!((read(&s, &first), read(&s, &other)), (None, None));
        assert_eq!(memory.recall("cityloom-sync"), None, "reading and writing for the sync is not an edit");
    }

    #[test]
    fn a_standards_record_before_its_project_creates_no_project() {
        let (s, _) = storage();
        let body = json!({"version": 1, "profile": {"shipped": "qc-mtq"}});
        assert!(write(&s, &Id::new(Kind::Standards, "p9:current"), &body), "kept, waiting for its project");
        assert!(ProjectStore::new(s.clone()).get("p9").is_none(), "no placeholder project is made for a profile");
        assert!(write(&s, &Id::new(Kind::Project, "p9"), &project_body("Later")));
        assert_eq!(read(&s, &Id::new(Kind::Standards, "p9:current")), Some(body));
    }

    #[test]
    fn a_newer_standards_document_pauses_the_kind() {
        let (s, memory) = storage();
        memory.remember("cityloom-project-standards@first", r#"{"version":9,"profile":"later"}"#);
        assert!(!usable(&s, Kind::Standards));
        assert!(usable(&s, Kind::Street));
        assert!(!write(&s, &Id::new(Kind::Standards, "current"), &json!({"version": 1, "profile": "builtin"})));
    }

    #[test]
    fn a_damaged_milestones_document_pauses_milestones_alone() {
        let (s, memory) = storage();
        memory.remember("cityloom-milestones@first", "not json");
        assert!(!usable(&s, Kind::Milestone));
        assert!(usable(&s, Kind::Street) && usable(&s, Kind::Rule) && usable(&s, Kind::Project));
        assert!(!write(&s, &Id::new(Kind::Milestone, "m-abc"), &json!({"name": "A"})));
        assert!(!remove(&s, &Id::new(Kind::Milestone, "m-abc")));
        assert_eq!(memory.recall("cityloom-milestones@first").as_deref(), Some("not json"), "not written over");
        assert_eq!(memory.recall("cityloom-milestones-damaged@first"), None, "and not copied aside: the editors do that");
    }

    #[test]
    fn a_presentation_is_listed_read_written_and_removed_in_its_project_without_marking() {
        let (s, memory) = storage();
        assert!(write(&s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        let first = Id::new(Kind::Presentation, "current");
        let other = Id::new(Kind::Presentation, "p1:current");
        let body = |title: &str| json!({"version": 1, "language": "fr", "title": title, "steps": [{"place": "n1"}], "newer": [1]});
        for (id, title) in [(&first, "One"), (&other, "Two")] {
            assert!(write(&s, id, &body(title)), "{id:?}");
            assert_eq!(read(&s, id), Some(body(title)), "{id:?}");
        }
        assert!(memory.recall("cityloom-presentation@first").is_some() && memory.recall("cityloom-presentation@p1").is_some());
        let mut listed: Vec<Id> = ids(&s).into_iter().filter(|id| id.kind == Kind::Presentation).collect();
        listed.sort();
        assert_eq!(listed, [first.clone(), other.clone()]);
        assert!(remove(&s, &first) && remove(&s, &other) && remove(&s, &other), "removing what is gone is done");
        assert_eq!((read(&s, &first), read(&s, &other)), (None, None));
        assert!(ids(&s).iter().all(|id| id.kind != Kind::Presentation));
        assert_eq!(memory.recall("cityloom-sync"), None, "reading and writing for the sync is not an edit");
    }

    #[test]
    fn a_damaged_presentation_pauses_presentations_alone() {
        let (s, memory) = storage();
        memory.remember("cityloom-presentation@first", "not json");
        assert!(!usable(&s, Kind::Presentation));
        assert!(usable(&s, Kind::Street) && usable(&s, Kind::Rule) && usable(&s, Kind::Milestone) && usable(&s, Kind::Project));
        assert!(!write(&s, &Id::new(Kind::Presentation, "current"), &json!({"version": 1})));
        assert!(!remove(&s, &Id::new(Kind::Presentation, "current")));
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
        assert!(write(&s, &zoned, &body));
        assert_eq!(version(), edits::IMPORT_STAMP_VERSION, "the newest version: a stamped record is kept, with its zones");
        assert_eq!(read(&s, &zoned), Some(body), "and the record is read back whole");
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
        assert!(!write(&s, &area, &json!({"query": "area=nonsense"})));
        assert!(!write(&s, &area, &json!({"other": 1})));
        assert_eq!(read(&s, &area), None);
    }

    #[test]
    fn a_document_from_a_newer_build_or_a_damaged_one_is_unusable_and_never_written_or_replaced() {
        // sync_..._unusable: Review Focus 4
        let (s, memory) = storage();
        memory.remember(FIRST_EDITS, r#"{"version":99,"streets":{}}"#);
        memory.remember("cityloom-restrictions@first", "{broken");
        assert!(!usable(&s, Kind::Street) && !usable(&s, Kind::Junction) && !usable(&s, Kind::Rule));
        assert!(usable(&s, Kind::Area));
        assert!(!write(&s, &Id::new(Kind::Street, "k"), &stamped(json!({}))));
        assert!(!write(&s, &Id::new(Kind::Rule, "r-1"), &json!({"name": "x", "rule": {"kind": "car_free"}, "ring": []})));
        assert!(!remove(&s, &Id::new(Kind::Street, "k")));
        assert!(!remove(&s, &Id::new(Kind::Rule, "r-1")));
        assert_eq!(ids(&s), Vec::<Id>::new());
        assert_eq!(memory.recall(FIRST_EDITS).as_deref(), Some(r#"{"version":99,"streets":{}}"#));
        assert_eq!(memory.recall("cityloom-restrictions@first").as_deref(), Some("{broken"));
        assert_eq!(memory.recall("cityloom-restrictions-damaged@first"), None, "no copy aside either: the editors do that when the person next edits");
    }

    fn project_body(name: &str) -> Value {
        json!({"id": "ignored", "name": name, "area": crate::place::area::default_area().to_query(), "created_at": "2027-01-15T08:00:00.000Z"})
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
        assert_eq!(ids(&s), [stamped.clone()]);
        assert_eq!((read(&s, &stale_street), read(&s, &stale_junction)), (None, None));
        assert_eq!(read(&s, &stamped), Some(json!({"ways": [2], "import": edits::STALE_BEFORE_IMPORT})));
    }

    #[test]
    fn a_stale_body_is_not_written() {
        let (s, memory) = storage();
        let street = Id::new(Kind::Street, "w1~n1~n2");
        assert!(write(&s, &street, &json!({"ways": [1], "import": 10})), "done with, so that it is not tried again");
        assert!(memory.recall(FIRST_EDITS).is_none_or(|doc| !doc.contains("w1~n1~n2")), "but not kept");
        assert!(write(&s, &street, &json!({"ways": [1], "import": edits::STALE_BEFORE_IMPORT})));
        assert!(memory.recall(FIRST_EDITS).unwrap().contains("w1~n1~n2"), "a stamped one is");
    }

    #[test]
    fn two_projects_keep_the_same_place_apart_under_their_wire_keys() {
        let (s, memory) = storage();
        assert!(write(&s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        let first = Id::new(Kind::Street, "w1");
        let other = Id::new(Kind::Street, "p1:w1");
        assert!(write(&s, &first, &stamped(json!({"mine": "first"}))));
        assert!(write(&s, &other, &stamped(json!({"mine": "p1"}))));
        let mut listed = ids(&s);
        listed.sort();
        assert_eq!(listed, [other.clone(), first.clone(), Id::new(Kind::Project, "p1")]);
        assert!(memory.recall("cityloom-edits@p1").unwrap().contains("\"p1\""));
        assert!(!memory.recall("cityloom-edits@p1").unwrap().contains("\"first\""));
        assert!(memory.recall("cityloom-edits@first").unwrap().contains("\"first\""));
        assert_eq!(memory.recall(EDITS_KEY), None, "the first project's records are its own too");
        assert_eq!(read(&s, &first), Some(stamped(json!({"mine": "first"}))));
        assert_eq!(read(&s, &other), Some(stamped(json!({"mine": "p1"}))));
        assert!(remove(&s, &other));
        assert_eq!(read(&s, &other), None);
        assert_eq!(read(&s, &first), Some(stamped(json!({"mine": "first"}))), "removing it from p1 leaves the first project's");
        assert_eq!(memory.recall("cityloom-sync"), None);
    }

    #[test]
    fn a_copy_of_a_shared_design_is_never_listed_read_or_sent() {
        let (s, _) = storage();
        let mut draft = Draft::new();
        assert!(draft.put_raw(STREETS, "w1", json!({"mine": "shared"})));
        let copy = crate::project::copies::keep(&s, "tok", "Shared", &crate::place::area::default_area().to_query(), &[(EDITS_KEY, &draft.to_json())]).unwrap();
        assert!(crate::project::context::find(&*s, &copy).is_some(), "the pages find it");
        assert!(ProjectStore::new(s.clone()).get(&copy).is_none(), "the person's list does not");
        assert!(!projects(&s).contains(&copy));
        assert!(ids(&s).iter().all(|id| !id.key.starts_with(&copy)), "{:?}", ids(&s));
        assert_eq!(read(&s, &Id::new(Kind::Project, &copy)), None, "its record never leaves the device");
        assert!(usable(&s, Kind::Street));
    }

    #[test]
    fn rules_and_the_area_go_by_project_too() {
        let (s, memory) = storage();
        assert!(write(&s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        let ring = json!([[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]]);
        let rule = Id::new(Kind::Rule, "p1:r-abc");
        let area = Id::new(Kind::Area, "p1:current");
        assert!(write(&s, &rule, &json!({"name": "R", "rule": {"kind": "car_free"}, "ring": ring})));
        assert!(write(&s, &area, &json!({"query": "area=45.5000,-73.6000&name=Home"})));
        assert!(memory.recall("cityloom-restrictions@p1").is_some_and(|d| d.contains("r-abc")));
        assert_eq!(memory.recall("cityloom-area@p1").as_deref(), Some("area=45.5000,-73.6000&name=Home"));
        assert_eq!(memory.recall("cityloom-restrictions"), None);
        assert_eq!(read(&s, &Id::new(Kind::Rule, "r-abc")), None, "the first project has no such rule");
        let mut listed = ids(&s);
        listed.sort();
        assert_eq!(listed, [rule.clone(), area.clone(), Id::new(Kind::Project, "p1")]);
    }

    #[test]
    fn a_project_record_is_kept_in_the_list_without_a_mark_and_replaced_in_place() {
        let (s, memory) = storage();
        assert!(write(&s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        assert!(write(&s, &Id::new(Kind::Project, "p2"), &project_body("Rosemont")));
        assert!(write(&s, &Id::new(Kind::Project, "p1"), &project_body("Le Plateau")));
        let list = ProjectStore::new(s.clone()).list();
        assert_eq!(list.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect::<Vec<_>>(), [("p1", "Le Plateau"), ("p2", "Rosemont")]);
        assert_eq!(read(&s, &Id::new(Kind::Project, "p1")).unwrap()["name"], "Le Plateau");
        assert_eq!(read(&s, &Id::new(Kind::Project, "p1")).unwrap()["id"], "p1", "the key names the project, not the body");
        assert_eq!(read(&s, &Id::new(Kind::Project, "p9")), None);
        assert_eq!(memory.recall("cityloom-sync"), None, "the sync's own writes are never marked");
    }

    #[test]
    fn a_project_record_that_is_not_a_project_is_refused() {
        let (s, _) = storage();
        let p1 = Id::new(Kind::Project, "p1");
        assert!(!write(&s, &p1, &json!({"name": "No area"})));
        assert!(!write(&s, &p1, &json!({"name": "X", "area": "area=nonsense", "created_at": "2027-01-15T08:00:00.000Z"})));
        assert!(!write(&s, &Id::new(Kind::Project, "Not An Id"), &project_body("X")));
        assert_eq!(list_ids(&s), Vec::<String>::new());
    }

    #[test]
    fn removing_a_project_record_removes_its_places_and_its_entry_without_a_mark() {
        let (s, memory) = storage();
        assert!(write(&s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        assert!(write(&s, &Id::new(Kind::Project, "p2"), &project_body("Rosemont")));
        assert!(write(&s, &Id::new(Kind::Street, "p1:w1"), &stamped(json!({"x": 1}))));
        assert!(write(&s, &Id::new(Kind::Street, "p2:w1"), &stamped(json!({"x": 2}))));
        assert!(ProjectStore::new(s.clone()).open("p1"));
        assert!(remove(&s, &Id::new(Kind::Project, "p1")));
        assert_eq!(list_ids(&s), ["p2"]);
        assert!(memory.recall("cityloom-edits@p1").is_none_or(|v| v.is_empty()));
        assert_eq!(read(&s, &Id::new(Kind::Street, "p1:w1")), None);
        assert_eq!(read(&s, &Id::new(Kind::Street, "p2:w1")), Some(stamped(json!({"x": 2}))));
        assert_eq!(ProjectStore::new(s.clone()).last_opened(), None);
        assert_eq!(memory.recall("cityloom-sync"), None);
        assert!(remove(&s, &Id::new(Kind::Project, "p1")), "removing what is gone is done");
    }

    #[test]
    fn a_record_for_a_project_not_in_the_list_brings_a_placeholder_that_its_own_record_replaces() {
        let (s, memory) = storage();
        memory.set_now(1_800_000_000_000);
        assert!(write(&s, &Id::new(Kind::Street, "p9:w1"), &stamped(json!({"x": 1}))));
        let placeholder = ProjectStore::new(s.clone()).get("p9").expect("its places are reachable");
        assert_eq!(placeholder.name, PLACEHOLDER_NAME);
        assert_eq!(placeholder.area, crate::place::area::default_area().to_query());
        assert_eq!(placeholder.created_at, crate::sync::model::stamp(1_800_000_000_000));
        assert!(placeholder.placeholder);
        assert!(write(&s, &Id::new(Kind::Street, "p9:w2"), &stamped(json!({"x": 2}))));
        assert_eq!(ProjectStore::new(s.clone()).list().len(), 1, "one placeholder");
        // the placeholder never leaves the device: it would replace the project's name elsewhere
        assert_eq!(read(&s, &Id::new(Kind::Project, "p9")), None);
        assert!(!ids(&s).contains(&Id::new(Kind::Project, "p9")));
        assert!(ids(&s).contains(&Id::new(Kind::Street, "p9:w1")), "its places do go");
        assert!(write(
            &s,
            &Id::new(Kind::Project, "p9"),
            &json!({"name": "Verdun", "area": crate::place::area::default_area().to_query(), "created_at": "2027-01-15T08:00:00.000Z", "placeholder": true})
        ));
        let list = ProjectStore::new(s.clone()).list();
        assert_eq!(list.iter().map(|p| (p.id.as_str(), p.name.as_str(), p.placeholder)).collect::<Vec<_>>(), [("p9", "Verdun", false)]);
        assert!(ids(&s).contains(&Id::new(Kind::Project, "p9")));
        assert_eq!(read(&s, &Id::new(Kind::Street, "p9:w1")), Some(stamped(json!({"x": 1}))));
        assert_eq!(memory.recall("cityloom-sync"), None);
    }

    #[test]
    fn removing_a_record_of_a_project_not_in_the_list_adds_nothing() {
        let (s, memory) = storage();
        assert!(remove(&s, &Id::new(Kind::Street, "p8:w1")));
        assert!(remove(&s, &Id::new(Kind::Rule, "p8:r-abc")));
        assert_eq!(list_ids(&s), Vec::<String>::new());
        assert_eq!(memory.recall("cityloom-edits@p8"), None);
        assert_eq!(memory.recall("cityloom-restrictions@p8"), None);
    }

    #[test]
    fn a_record_for_a_project_is_refused_while_the_list_cannot_be_changed() {
        let (s, memory) = storage();
        memory.remember(crate::project::PROJECTS_KEY, r#"{"version":99,"projects":[]}"#);
        assert!(!usable(&s, Kind::Project));
        assert!(!write(&s, &Id::new(Kind::Street, "p9:w1"), &stamped(json!({"x": 1}))));
        assert!(!write(&s, &Id::new(Kind::Project, "p9"), &project_body("Verdun")));
        assert!(!remove(&s, &Id::new(Kind::Project, "p9")));
        assert_eq!(memory.recall("cityloom-edits@p9"), None);
    }

    #[test]
    fn the_places_wait_while_work_from_before_projects_waits_to_be_moved() {
        let (s, memory) = storage();
        for legacy in ["cityloom-edits", "cityloom-restrictions"] {
            memory.remember(legacy, "{}");
            for kind in [Kind::Street, Kind::Junction, Kind::Rule, Kind::Area] {
                assert!(!usable(&s, kind), "{legacy}: {kind:?}");
            }
            assert!(usable(&s, Kind::Project), "the projects still come and go: a pulled `first` takes the work");
            memory.remember(legacy, " ");
            assert!(usable(&s, Kind::Street), "a blank key is no work");
        }
        // with another project listed the move can no longer run: nothing waits on it
        memory.remember("cityloom-edits", "{}");
        assert!(write(&s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        assert!(usable(&s, Kind::Street));
    }

    #[test]
    fn work_under_the_old_keys_is_held_only_while_the_move_is_unfinished() {
        let (s, memory) = storage();
        let street = Id::new(Kind::Street, "w1");
        let area = Id::new(Kind::Area, AREA_RECORD);
        // nothing kept under the old edits or rules: no move is waiting, nothing is held, not even an area left behind
        memory.remember("cityloom-area", &crate::place::area::default_area().to_query());
        assert!(legacy_hold(&s).is_none());
        let mut draft = Draft::new();
        assert!(draft.put_raw(STREETS, "w1", stamped(json!({"x": 1}))));
        memory.remember(EDITS_KEY, &draft.to_json());
        let hold = legacy_hold(&s).expect("a move is waiting");
        assert!(hold.holds(&street));
        assert!(!hold.holds(&Id::new(Kind::Street, "w2")), "gone from the old document: a removal");
        assert!(!hold.holds(&Id::new(Kind::Street, "p1:w1")), "another project's");
        assert!(hold.holds(&area), "a Montreal area the move would take");
        // an area the move would leave behind is not held
        memory.remember("cityloom-area", &crate::place::area::Area::new("Berlin", 52.5, 13.4).to_query());
        assert!(!legacy_hold(&s).unwrap().holds(&area));
        // once `first` holds it, it is sent from there
        assert!(write(&s, &street, &stamped(json!({"x": 2}))));
        assert!(!legacy_hold(&s).unwrap().holds(&street));
    }

    #[test]
    fn an_old_document_that_cannot_be_read_holds_every_record_of_its_kinds() {
        let (s, memory) = storage();
        memory.remember(EDITS_KEY, "{broken");
        let hold = legacy_hold(&s).expect("a move is waiting");
        assert!(hold.holds(&Id::new(Kind::Street, "w9")) && hold.holds(&Id::new(Kind::Junction, "n9")));
        assert!(!hold.holds(&Id::new(Kind::Rule, "r-9")), "the rules are readable, and hold none");
        memory.remember(EDITS_KEY, "");
        memory.remember("cityloom-restrictions", "{broken");
        let hold = legacy_hold(&s).expect("a move is waiting");
        assert!(hold.holds(&Id::new(Kind::Rule, "r-9")));
        assert!(!hold.holds(&Id::new(Kind::Street, "w9")));
    }

    #[test]
    fn a_damaged_document_in_any_project_pauses_its_kind() {
        let (s, memory) = storage();
        assert!(write(&s, &Id::new(Kind::Project, "p1"), &project_body("Plateau")));
        assert!(usable(&s, Kind::Street) && usable(&s, Kind::Rule) && usable(&s, Kind::Project));
        memory.remember("cityloom-edits@p1", "{broken");
        assert!(!usable(&s, Kind::Street) && !usable(&s, Kind::Junction));
        assert!(usable(&s, Kind::Rule));
        assert!(!write(&s, &Id::new(Kind::Street, "p1:w1"), &stamped(json!({}))));
        assert_eq!(memory.recall("cityloom-edits@p1").as_deref(), Some("{broken"));
    }

    #[test]
    fn a_wire_key_over_two_hundred_characters_is_not_listed_but_stays_readable() {
        // Review Focus 1. A random project id has 14 characters: with its `:` a 190-character key becomes 205.
        let (s, _) = storage();
        let project = "p-0123456789ab";
        assert!(write(&s, &Id::new(Kind::Project, project), &project_body("Plateau")));
        let long = format!("w{}", "1".repeat(189));
        assert_eq!(long.len(), 190);
        let id = Id::new(Kind::Street, &format!("{project}:{long}"));
        assert_eq!(id.key.len(), 205);
        assert!(write(&s, &id, &stamped(json!({"x": 1}))));
        assert!(write(&s, &Id::new(Kind::Street, &long), &stamped(json!({"x": 2}))));
        let listed = ids(&s);
        assert!(!listed.contains(&id), "{} characters", id.key.len());
        assert!(listed.contains(&Id::new(Kind::Street, &long)), "the first project's bare key fits");
        assert_eq!(read(&s, &id), Some(stamped(json!({"x": 1}))));
    }

    #[test]
    fn a_key_the_server_would_refuse_is_not_listed() {
        let (s, _) = storage();
        assert!(write(&s, &Id::new(Kind::Street, "has space"), &stamped(json!({}))));
        assert!(write(&s, &Id::new(Kind::Street, "fine"), &stamped(json!({}))));
        assert_eq!(ids(&s), [Id::new(Kind::Street, "fine")]);
    }
}
