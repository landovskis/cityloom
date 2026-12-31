//! The copies of shared designs this browser has opened (#221). A copy is a project of its own (its documents under
//! `<key>@<id>`, as any project's), so the pages open it as they open any: `context::find` knows it (the person's
//! list, `store::find` and `ProjectStore`, does not), and `context` opens it only to read. It is not one of the person's projects: `ProjectStore::list` (the home
//! page, the sync, the move from before projects) does not hold it, nothing of it is ever marked or sent, and it is
//! kept in a document of its own, `cityloom-shared-copies` (`{"version":1,"copies":[…]}`, oldest first), which a page
//! showing a design read-only cannot write (`cityloom_util_ports_model::scoped::DESIGN_KEYS`).
//!
//! Opening the same link again replaces its copy (the same id). At most `MAX_COPIES` are kept, holding at most
//! `MAX_COPIES_BYTES` together, and the browser's storage refusing a copy makes the oldest make room: the oldest goes
//! first, documents and all. Ids are `s-` and 12 hex digits where storage has randomness, else `s<n>`: never a project's own
//! (`p-…`, `p<n>`, `first`), so no record the sync brings can land in a copy. No wording here.

use std::rc::Rc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::project::model::{Document, TravellingDocument};
use crate::project::model::{Project, Refused};
use crate::project::store::ProjectStore;
use crate::sync::model::{Id, Kind};
use crate::sync::repository::{self, Edit};
use cityloom_util_ports_model::ports::{Photo, PhotoStore, Storage, put_photos, remove_photo_keys};
use cityloom_util_ports_model::project_id::{photo_key, split_photo_key, valid};
use cityloom_util_ports_model::scoped::{SCOPED_KEYS, ScopedStorage};

/// Where the copies are listed.
pub const COPIES_KEY: &str = "cityloom-shared-copies";
/// The shape of the document.
pub const VERSION: u32 = 1;
/// The most copies kept on one device: the browser's storage also holds the person's own work.
pub const MAX_COPIES: usize = 10;
/// The most text the copies' documents may hold together (two shares of the largest size the server keeps): a
/// browser keeps about 5 MB for a site, and the person's own work comes first. The newest copy is always kept.
pub const MAX_COPIES_BYTES: usize = 2 * 1024 * 1024;

/// A copy as listed: the project it opens as, and the link it came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SharedCopy {
    pub id: String,
    /// The share link's token, so the same link opens the same copy. Kept on this device only.
    pub token: String,
    pub name: String,
    /// `Area::to_query()`, as the shared design's project named it.
    pub area: String,
    /// When this device opened it (`cityloom_util_text_model::time::stamp`).
    pub opened_at: String,
}

impl SharedCopy {
    /// The copy as the pages open a project.
    pub fn as_project(&self) -> Project {
        Project { id: self.id.clone(), name: self.name.clone(), area: self.area.clone(), created_at: self.opened_at.clone(), placeholder: false }
    }
}

/// The copies listed; none where the document is missing, damaged or a newer build's (a copy can always be opened
/// again from its link: nothing of the person's is lost by starting the list over).
pub fn list(storage: &dyn Storage) -> Vec<SharedCopy> {
    let Some(raw) = storage.recall(COPIES_KEY).filter(|s| !s.trim().is_empty()) else { return Vec::new() };
    let Ok(value) = serde_json::from_str::<Value>(&raw) else { return Vec::new() };
    if value["version"].as_u64() != Some(u64::from(VERSION)) {
        return Vec::new();
    }
    serde_json::from_value(value["copies"].clone()).unwrap_or_default()
}

/// The copy `id` as a project, if this browser keeps one.
pub fn find(storage: &dyn Storage, id: &str) -> Option<Project> {
    list(storage).into_iter().find(|c| c.id == id).map(|c| c.as_project())
}

/// Whether `id` is a copy of a shared design (a page opens it only to read).
pub fn is_copy(storage: &dyn Storage, id: &str) -> bool {
    list(storage).iter().any(|c| c.id == id)
}

/// The id a new copy takes: random where the storage has randomness, else `s<n>` past the highest listed; never one a
/// project or a copy has.
fn fresh_id(storage: &Rc<dyn Storage>, copies: &[SharedCopy]) -> String {
    let taken = |id: &str| copies.iter().any(|c| c.id == id) || ProjectStore::new(storage.clone()).list().iter().any(|p| p.id == id);
    if let Some(hex) = storage.random_hex() {
        let id = format!("s-{}", &hex[..hex.len().min(12)]);
        if valid(&id) && !taken(&id) {
            return id;
        }
    }
    let highest = copies.iter().filter_map(|c| c.id.strip_prefix('s')?.parse::<u64>().ok()).max().unwrap_or(0);
    format!("s{}", highest.saturating_add(1))
}

/// Blanks every document of copy `id` (`Storage` has no removal: an empty value reads as a key never kept).
fn blank(storage: &Rc<dyn Storage>, id: &str) {
    for key in SCOPED_KEYS {
        let name = format!("{key}@{id}");
        if storage.recall(&name).is_some_and(|v| !v.is_empty()) {
            storage.remember(&name, "");
        }
    }
}

fn write_list(storage: &Rc<dyn Storage>, copies: &[SharedCopy]) -> bool {
    storage.remember(COPIES_KEY, &json!({ "version": VERSION, "copies": copies }).to_string())
}

/// How much text the documents of copy `id` hold.
fn size_of(storage: &Rc<dyn Storage>, id: &str) -> usize {
    SCOPED_KEYS.iter().filter_map(|key| storage.recall(&format!("{key}@{id}"))).map(|text| text.len()).sum()
}

/// Keeps a copy of the shared design behind `token`: its project's `name` and `area`, and `documents` (each a key of
/// `SCOPED_KEYS` and the text to keep under it). The copy that link made before is replaced, under the same id. The
/// oldest copies go, documents and all, past `MAX_COPIES` or `MAX_COPIES_BYTES` (the new one counted first), before
/// anything is written; and where the browser still refuses a write (its storage is full: the person's own work is
/// there too), the oldest copy left goes and the copy is written again, until none is left to go. Takes the root
/// storage. Nothing is marked. Where the copy cannot be kept, what was written of it is blanked and it is not listed
/// (`Unusable`), a replaced copy gone with it: every copy can be opened again from its link. Returns the copy's id.
pub fn keep(storage: &Rc<dyn Storage>, token: &str, name: &str, area: &str, documents: &[(&str, &str)]) -> Result<String, Refused> {
    keep_as(storage, &id_for(storage, token), token, name, area, documents)
}

/// The id the copy of the link `token` is to have: the one it has, else a new one. For a caller that keeps the copy's
/// photos before its documents (`keep_as`).
pub fn id_for(storage: &Rc<dyn Storage>, token: &str) -> String {
    let copies = list(&**storage);
    copies.iter().find(|c| c.token == token).map(|c| c.id.clone()).unwrap_or_else(|| fresh_id(storage, &copies))
}

/// `keep` under the id `id_for` gave.
pub fn keep_as(storage: &Rc<dyn Storage>, id: &str, token: &str, name: &str, area: &str, documents: &[(&str, &str)]) -> Result<String, Refused> {
    let copies = list(&**storage);
    let id = id.to_string();
    blank(storage, &id);
    // The budget, newest first: once a copy does not fit, it and every older one go.
    let mut total: usize = documents.iter().map(|(_, text)| text.len()).sum();
    let (mut others, mut full) = (Vec::new(), false);
    for copy in copies.into_iter().rev().filter(|c| c.token != token) {
        let size = size_of(storage, &copy.id);
        full = full || others.len() + 1 >= MAX_COPIES || total + size > MAX_COPIES_BYTES;
        if full {
            blank(storage, &copy.id);
        } else {
            total += size;
            others.insert(0, copy);
        }
    }
    let copy = SharedCopy {
        id: id.clone(),
        token: token.to_string(),
        name: name.to_string(),
        area: area.to_string(),
        opened_at: cityloom_util_text_model::time::stamp(storage.now_ms()),
    };
    let known = documents.iter().all(|(key, _)| SCOPED_KEYS.contains(key));
    let scoped = ScopedStorage::new(storage.clone(), &id);
    loop {
        let listed: Vec<SharedCopy> = others.iter().cloned().chain([copy.clone()]).collect();
        if known && documents.iter().all(|(key, text)| scoped.remember(key, text)) && write_list(storage, &listed) {
            return Ok(id);
        }
        blank(storage, &id);
        if !known || others.is_empty() {
            break;
        }
        // The browser's storage is full: the oldest copy left makes room.
        blank(storage, &others.remove(0).id);
    }
    write_list(storage, &others);
    Err(Refused::Unusable)
}

/// The documents a fork takes from its copy: the design as it was shared, presentation and standards profile (CLM-113)
/// and all (`share::model`'s documents; the share slice's tests check every document a share holds is here).
pub fn forked_keys(document: &dyn TravellingDocument) -> [&'static str; 4] {
    [crate::city::edits::EDITS_KEY, crate::restriction::store::RESTRICTIONS_KEY, document.key(), crate::standards::per_project::KEY]
}

/// Why a copy of a shared design was not made one of the person's projects (`fork`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unforked {
    /// No such copy: never kept, or gone since (the oldest of more than ten copies makes room).
    Gone,
    /// The project or its design was not kept: the browser's storage refused it (most likely full). `create_at`'s other
    /// refusals, a name or area it cannot keep, end here too, though a copy's were checked when its link was opened
    /// (`share::model::parse_and_validate`).
    NotKept,
    /// The list of projects is a newer CityLoom's: this build may not change it.
    Newer,
}

/// A copy made one of the person's projects.
#[derive(Clone, Debug, PartialEq)]
pub struct Forked {
    pub project: Project,
    /// How many photos the copy's presentation names that the new project did not receive.
    pub photos_lost: usize,
    /// What happened to the new project while its photos were copied, which cost it every one of them.
    pub meanwhile: Option<Overtaken>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overtaken {
    /// Its presentation was changed.
    Changed,
    Deleted,
}

/// Makes the copy `id` of a shared design one of the person's projects, to edit (#223): a new project, listed, with
/// the copy's name and area and a copy of its design, marked for the sync with each of its places as the person's own
/// work. The design is written at once, its presentation naming no photo; the photos are then copied, and the
/// presentation written again to name them; one the copy does not have (its link did not carry it) or the browser does
/// not keep is no longer named, and counted (`Forked::photos_lost`): the new project's sync would otherwise wait for it
/// for good. Where the presentation is no longer as first written by then (the person changed it, or deleted the
/// project), it is left alone, the photos just copied are removed, every one is counted and `Forked::meanwhile` says
/// which. The copy stays as it was shared, still a copy (its link opens it again, and replaces it, never the fork).
/// Where it cannot be made (`Unforked`), nothing of it is left listed. Takes the root storage.
pub fn fork(storage: &Rc<dyn Storage>, photos: &Rc<dyn PhotoStore>, document: &Document, id: &str, done: Box<dyn FnOnce(Result<Forked, Unforked>)>) {
    let (project, presentation) = match fork_design(storage, &**document, id) {
        Ok(forked) => forked,
        Err(refused) => return done(Err(refused)),
    };
    let Some(Pictured { text, bare, mut value }) = presentation else { return done(Ok(Forked { project, photos_lost: 0, meanwhile: None })) };
    let (storage, store, new, copy) = (storage.clone(), photos.clone(), project.id.clone(), id.to_string());
    let kind = document.clone();
    let from = kind.named_photos(&value).iter().map(|photo| photo_key(id, photo)).collect();
    photos.get_many(
        from,
        Box::new(move |found| {
            // Each as the new project keeps it.
            let found: Vec<(String, Photo)> = found
                .into_iter()
                .filter(|(key, _)| split_photo_key(key).0 == copy)
                .map(|(key, photo)| (photo_key(&new, split_photo_key(&key).1), photo))
                .collect();
            let keys: Vec<String> = found.iter().map(|(key, _)| key.clone()).collect();
            put_photos(
                store.clone(),
                found,
                Box::new(move |failed| {
                    let kept: Vec<String> = keys.into_iter().filter(|key| !failed.contains(key)).collect();
                    let forked = ScopedStorage::new(storage.clone(), &new);
                    // Changed, or blanked with the project's deletion, while the photos were copied: not written over.
                    if forked.recall(kind.key()).as_ref() != Some(&bare) {
                        let lost = kind.keep_photos(&mut value, &|_| false);
                        let listed = ProjectStore::new(storage).list().iter().any(|p| p.id == new);
                        let meanwhile = Some(if listed { Overtaken::Changed } else { Overtaken::Deleted });
                        return remove_photo_keys(store, kept, Box::new(move || done(Ok(Forked { project, photos_lost: lost, meanwhile }))));
                    }
                    let lost = kind.keep_photos(&mut value, &|photo| kept.contains(&photo_key(&new, photo)));
                    // Word for word where nothing was lost.
                    let text = if lost == 0 { text } else { value.to_string() };
                    if !forked.remember(kind.key(), &text) {
                        ProjectStore::new(storage).delete(&new, &*kind);
                        return remove_photo_keys(store, kept, Box::new(move || done(Err(Unforked::NotKept))));
                    }
                    // The presentation changed, and its photos are new records.
                    let mut records = crate::project::store::records(&storage, &new, &*kind);
                    records.retain(|(kind, _)| matches!(kind, Kind::Presentation | Kind::Photo));
                    repository::queue(&forked, records.into_iter().map(|(kind, key)| Edit::Put(Id { kind, key })));
                    done(Ok(Forked { project, photos_lost: lost, meanwhile: None }));
                }),
            );
        }),
    );
}

/// A presentation whose photos are still to be copied.
struct Pictured {
    /// The copy's text.
    text: String,
    /// What the fork holds meanwhile: the same, naming no photo.
    bare: String,
    /// The document read from `text`.
    value: Value,
}

/// The new project of a fork, whole as far as it goes at once: its streets, junctions, rules and presentation, the last
/// naming no photo yet, all marked for the sync. So a page closed while the photos are copied leaves a project that
/// names none it lacks. Gives the presentation whose photos are to be copied, where it names any.
fn fork_design(storage: &Rc<dyn Storage>, document: &dyn TravellingDocument, id: &str) -> Result<(Project, Option<Pictured>), Unforked> {
    let copy = list(&**storage).into_iter().find(|c| c.id == id).ok_or(Unforked::Gone)?;
    let shared = ScopedStorage::new(storage.clone(), id);
    let mut documents: Vec<(&str, String)> =
        forked_keys(document).into_iter().filter_map(|key| shared.recall(key).filter(|text| !text.is_empty()).map(|text| (key, text))).collect();
    let mut pictured = None;
    for (key, text) in &mut documents {
        // A presentation that is not JSON names nothing this build can find: it travels as it is.
        if *key == document.key()
            && let Ok(value) = serde_json::from_str::<Value>(text)
            && !document.named_photos(&value).is_empty()
        {
            let mut bare = value.clone();
            document.keep_photos(&mut bare, &|_| false);
            let bare = bare.to_string();
            pictured = Some(Pictured { text: std::mem::replace(text, bare.clone()), bare, value });
        }
    }
    let store = ProjectStore::new(storage.clone());
    if store.is_newer() {
        return Err(Unforked::Newer);
    }
    let project = store.create_at(&copy.name, &copy.area).map_err(|_| Unforked::NotKept)?;
    let forked = ScopedStorage::new(storage.clone(), &project.id);
    if !documents.iter().all(|(key, text)| forked.remember(key, text)) {
        store.delete(&project.id, document);
        return Err(Unforked::NotKept);
    }
    let records = crate::project::store::records(storage, &project.id, document);
    repository::queue(&forked, records.into_iter().map(|(kind, key)| Edit::Put(Id { kind, key })));
    Ok((project, pictured))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::model::FakeDocument;
    use cityloom_util_ports_model::ports::MemoryStorage;

    const EDITS: &str = "cityloom-edits";
    const RULES: &str = "cityloom-restrictions";

    fn root() -> (Rc<MemoryStorage>, Rc<dyn Storage>) {
        let memory = Rc::new(MemoryStorage::default());
        (memory.clone(), memory)
    }

    #[test]
    fn a_copy_keeps_its_documents_under_its_own_id_and_is_found_but_not_listed_as_a_project() {
        let (memory, storage) = root();
        let store = ProjectStore::new(storage.clone());
        store.create("Mine").unwrap();
        let id = keep(&storage, "tok-a", "Plateau", "area=45.5,-73.5&name=Plateau", &[(EDITS, "{\"version\":5}"), (RULES, "{\"version\":1}")]).unwrap();
        assert_eq!(id, "s1");
        assert_eq!(memory.recall("cityloom-edits@s1").as_deref(), Some("{\"version\":5}"));
        assert_eq!(memory.recall("cityloom-restrictions@s1").as_deref(), Some("{\"version\":1}"));
        let found = crate::project::context::find(&*storage, "s1").expect("the pages find it");
        assert_eq!((found.name.as_str(), found.area.as_str(), found.placeholder), ("Plateau", "area=45.5,-73.5&name=Plateau", false));
        assert!(store.get("s1").is_none(), "the list's own lookup knows only the person's projects");
        assert!(is_copy(&*storage, "s1") && !is_copy(&*storage, "p1"));
        assert_eq!(store.list().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["p1"], "not one of the person's projects");
        assert!(crate::sync::model::open(&*storage).is_none_or(|doc| doc.records.keys().all(|k| !k.contains("s1"))), "nothing marked");
    }

    #[test]
    fn the_same_link_replaces_its_copy_and_another_link_makes_another() {
        let (memory, storage) = root();
        let first = keep(&storage, "tok-a", "A", "q", &[(EDITS, "one"), (RULES, "rules")]).unwrap();
        let again = keep(&storage, "tok-a", "A2", "q", &[(EDITS, "two")]).unwrap();
        assert_eq!(first, again);
        assert_eq!(memory.recall("cityloom-edits@s1").as_deref(), Some("two"));
        assert_eq!(memory.recall("cityloom-restrictions@s1").as_deref(), Some(""), "what the new copy lacks is gone");
        assert_eq!(list(&*storage).len(), 1);
        assert_eq!(list(&*storage)[0].name, "A2");
        assert_eq!(keep(&storage, "tok-b", "B", "q", &[]).unwrap(), "s2");
        memory.with_randomness(true);
        let random = keep(&storage, "tok-c", "C", "q", &[]).unwrap();
        assert!(random.starts_with("s-") && valid(&random), "{random}");
    }

    #[test]
    fn past_ten_copies_the_oldest_goes_with_its_documents() {
        let (memory, storage) = root();
        for n in 0..MAX_COPIES {
            keep(&storage, &format!("tok-{n}"), "X", "q", &[(EDITS, "e")]).unwrap();
        }
        keep(&storage, "tok-new", "X", "q", &[(EDITS, "e")]).unwrap();
        let ids: Vec<String> = list(&*storage).into_iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), MAX_COPIES);
        assert!(!ids.contains(&"s1".to_string()));
        assert_eq!(memory.recall("cityloom-edits@s1").as_deref(), Some(""));
    }

    #[test]
    fn past_the_size_budget_the_oldest_copies_go_with_their_documents() {
        let (memory, storage) = root();
        let big = "x".repeat(MAX_COPIES_BYTES / 2 - 10);
        let first = keep(&storage, "tok-a", "A", "q", &[(EDITS, &big)]).unwrap();
        let second = keep(&storage, "tok-b", "B", "q", &[(EDITS, &big)]).unwrap();
        assert_eq!(list(&*storage).len(), 2, "two halves of the budget fit");
        let third = keep(&storage, "tok-c", "C", "q", &[(EDITS, &big)]).unwrap();
        let ids: Vec<String> = list(&*storage).into_iter().map(|c| c.id).collect();
        assert_eq!(ids, [second.clone(), third.clone()], "the oldest went for the newest");
        assert_eq!(memory.recall(&format!("cityloom-edits@{first}")).as_deref(), Some(""));
        // Replacing a copy counts its new documents, not its old ones too.
        keep(&storage, "tok-c", "C", "q", &[(EDITS, &big)]).unwrap();
        assert_eq!(list(&*storage).len(), 2);
        // A copy over the whole budget alone is still kept: the others make room for it.
        keep(&storage, "tok-d", "D", "q", &[(EDITS, &"y".repeat(MAX_COPIES_BYTES + 1))]).unwrap();
        assert_eq!(list(&*storage).into_iter().map(|c| c.token).collect::<Vec<_>>(), ["tok-d"]);
    }

    /// The browser's storage is shared with the person's own work: when it refuses a copy, the oldest copies make room,
    /// one at a time, before the copy is given up.
    #[test]
    fn a_full_storage_drops_the_oldest_copies_to_keep_a_new_one() {
        let (memory, storage) = root();
        let doc = "x".repeat(1000);
        let first = keep(&storage, "tok-a", "A", "q", &[(EDITS, &doc)]).unwrap();
        let second = keep(&storage, "tok-b", "B", "q", &[(EDITS, &doc)]).unwrap();
        // Room for what is kept now and a little more, not for a third copy.
        memory.hold_at_most(memory.held() + 500);
        let third = keep(&storage, "tok-c", "C", "q", &[(EDITS, &doc)]).expect("the oldest made room");
        let ids: Vec<String> = list(&*storage).into_iter().map(|c| c.id).collect();
        assert_eq!(ids, [second.clone(), third.clone()]);
        assert_eq!(memory.recall(&format!("cityloom-edits@{first}")).as_deref(), Some(""));
        assert_eq!(memory.recall(&format!("cityloom-edits@{third}")).as_deref(), Some(doc.as_str()));
        // With no other copy to drop, a copy too large for what is left is given up and nothing of it is kept.
        assert_eq!(keep(&storage, "tok-d", "D", "q", &[(EDITS, &"z".repeat(10_000))]), Err(Refused::Unusable));
        assert!(list(&*storage).iter().all(|c| c.token != "tok-d"));
    }

    #[test]
    fn a_refused_write_leaves_no_copy() {
        let (memory, storage) = root();
        memory.refuse("cityloom-restrictions@s1");
        assert_eq!(keep(&storage, "tok-a", "A", "q", &[(EDITS, "e"), (RULES, "r")]), Err(Refused::Unusable));
        assert!(list(&*storage).is_empty());
        assert_eq!(memory.recall("cityloom-edits@s1").as_deref(), Some(""));
        memory.refuse_nothing();
        memory.refuse(COPIES_KEY);
        assert_eq!(keep(&storage, "tok-a", "A", "q", &[(EDITS, "e")]), Err(Refused::Unusable));
        assert_eq!(memory.recall("cityloom-edits@s1").as_deref(), Some(""));
        assert_eq!(keep(&storage, "tok-a", "A", "q", &[("cityloom-sync", "{}")]), Err(Refused::Unusable), "only a project's documents");
    }

    /// An edits document holding one street, as an editor writes it.
    fn edits_with_street(key: &str) -> String {
        let mut draft = crate::city::edits::Draft::new();
        assert!(draft.put_raw(crate::city::edits::STREETS, key, json!({ "v": 1 })));
        draft.to_json()
    }

    /// `fork` over a photo store that answers at once.
    fn forked_now(storage: &Rc<dyn Storage>, id: &str) -> Result<Project, Unforked> {
        let out = Rc::new(std::cell::RefCell::new(None));
        let answer = out.clone();
        let photos: Rc<dyn PhotoStore> = Rc::new(cityloom_util_ports_model::ports::MemoryPhotos::default());
        fork(storage, &photos, &FakeDocument::handed(), id, Box::new(move |forked| *answer.borrow_mut() = Some(forked)));
        out.take().expect("answered").map(|forked| forked.project)
    }

    fn pending(storage: &dyn Storage) -> Vec<String> {
        crate::sync::model::open(storage).map(|doc| doc.records.into_iter().filter(|(_, e)| e.pending).map(|(name, _)| name).collect()).unwrap_or_default()
    }

    #[test]
    fn forking_a_copy_makes_one_of_the_persons_projects_holding_the_same_design() {
        let (memory, storage) = root();
        let edits = edits_with_street("w1~n2~n3");
        let area = "area=45.5,-73.5&name=Plateau";
        let copy = keep(&storage, "tok-a", "Plateau", area, &[(EDITS, &edits), (RULES, "{\"version\":1}")]).unwrap();
        memory.with_randomness(true);
        let forked = forked_now(&storage, &copy).expect("forked");
        assert_ne!(forked.id, copy);
        assert!(forked.id.starts_with("p-"), "an id of the person's own: {}", forked.id);
        assert_eq!((forked.name.as_str(), forked.area.as_str(), forked.placeholder), ("Plateau", area, false));
        let listed = ProjectStore::new(storage.clone()).list();
        assert_eq!(listed, [forked.clone()], "listed among the person's projects");
        assert!(!is_copy(&*storage, &forked.id), "not a copy: a page opens it to edit");
        assert!(!crate::project::context::read_only(&*storage, Some(&forked.id), &format!("project={}", forked.id)));
        assert_eq!(memory.recall(&format!("cityloom-edits@{}", forked.id)), Some(edits.clone()));
        assert_eq!(memory.recall(&format!("cityloom-restrictions@{}", forked.id)).as_deref(), Some("{\"version\":1}"));
        // The fork is the person's work: the sync sends the project and its places.
        let marked = pending(&*storage);
        assert!(marked.contains(&format!("project/{}", forked.id)), "{marked:?}");
        assert!(marked.contains(&format!("street/{}:w1~n2~n3", forked.id)), "{marked:?}");
        // The copy stays as it was shared, still a copy.
        assert!(is_copy(&*storage, &copy));
        assert_eq!(memory.recall(&format!("cityloom-edits@{copy}")), Some(edits));
        assert!(marked.iter().all(|name| !name.contains(&copy)), "nothing of the copy is sent: {marked:?}");
    }

    #[test]
    fn editing_a_fork_leaves_the_shared_copy_as_it_was() {
        let (memory, storage) = root();
        let edits = edits_with_street("w1~n2~n3");
        let copy = keep(&storage, "tok-a", "A", "area=45.5,-73.5&name=A", &[(EDITS, &edits)]).unwrap();
        let forked = forked_now(&storage, &copy).unwrap();
        let scoped = ScopedStorage::new(storage.clone(), &forked.id);
        assert!(scoped.remember(EDITS, &edits_with_street("w9~n8~n7")));
        assert_eq!(memory.recall(&format!("cityloom-edits@{copy}")), Some(edits), "the copy keeps the shared design");
        // Opening the same link again replaces the copy, never the fork.
        keep(&storage, "tok-a", "A", "area=45.5,-73.5&name=A", &[(EDITS, "{}")]).unwrap();
        assert_eq!(memory.recall(&format!("cityloom-edits@{}", forked.id)), Some(edits_with_street("w9~n8~n7")));
    }

    #[test]
    fn forking_twice_makes_two_projects() {
        let (_, storage) = root();
        let copy = keep(&storage, "tok-a", "A", "area=45.5,-73.5&name=A", &[]).unwrap();
        let one = forked_now(&storage, &copy).unwrap();
        let two = forked_now(&storage, &copy).unwrap();
        assert_ne!(one.id, two.id);
        assert_eq!(ProjectStore::new(storage.clone()).list().len(), 2);
    }

    #[test]
    fn only_a_copy_can_be_forked() {
        let (_, storage) = root();
        let mine = ProjectStore::new(storage.clone()).create("Mine").unwrap();
        assert_eq!(forked_now(&storage, &mine.id), Err(Unforked::Gone), "a project of the person's is not a copy");
        assert_eq!(forked_now(&storage, "s9"), Err(Unforked::Gone));
        assert_eq!(ProjectStore::new(storage.clone()).list().len(), 1);
    }

    #[test]
    fn a_fork_the_browser_cannot_keep_leaves_no_project() {
        let (memory, storage) = root();
        let copy = keep(&storage, "tok-a", "A", "area=45.5,-73.5&name=A", &[(EDITS, &edits_with_street("w1~n2~n3"))]).unwrap();
        // The new project's id is `p1` (no randomness): its edits cannot be written.
        memory.refuse("cityloom-edits@p1");
        assert_eq!(forked_now(&storage, &copy), Err(Unforked::NotKept));
        assert!(ProjectStore::new(storage.clone()).list().is_empty(), "nothing listed");
        assert!(pending(&*storage).iter().all(|name| !name.starts_with("street/")), "none of its places is sent");
        assert!(is_copy(&*storage, &copy), "the copy is still there");
        // A list of projects the browser cannot write keeps no fork either.
        memory.refuse_nothing();
        memory.refuse(crate::project::store::PROJECTS_KEY);
        assert_eq!(forked_now(&storage, &copy), Err(Unforked::NotKept));
    }

    /// A list of projects a newer CityLoom wrote cannot take the fork, and no free space would change that: it is a
    /// refusal of its own, so the page can say to reload rather than to free space.
    #[test]
    fn a_fork_into_a_newer_builds_list_of_projects_is_refused_as_such() {
        let (memory, storage) = root();
        let copy = keep(&storage, "tok-a", "A", "area=45.5,-73.5&name=A", &[(EDITS, &edits_with_street("w1~n2~n3"))]).unwrap();
        let newer = "{\"version\":99,\"projects\":[]}";
        memory.remember(crate::project::store::PROJECTS_KEY, newer);
        assert_eq!(forked_now(&storage, &copy), Err(Unforked::Newer));
        assert_eq!(memory.recall(crate::project::store::PROJECTS_KEY).as_deref(), Some(newer), "the newer list is left as it was");
        // A damaged list is not a newer one: it is copied aside and replaced, and the fork is made.
        memory.remember(crate::project::store::PROJECTS_KEY, "{");
        assert!(forked_now(&storage, &copy).is_ok());
    }

    /// A photo store during whose `put` something else happens, once: another tab, or the person, while a fork copies.
    #[derive(Default)]
    struct Meanwhile {
        kept: cityloom_util_ports_model::ports::MemoryPhotos,
        happens: std::cell::RefCell<Option<Box<dyn FnOnce()>>>,
    }

    impl PhotoStore for Meanwhile {
        fn put(&self, key: &str, photo: Photo, done: Box<dyn FnOnce(Result<(), cityloom_util_ports_model::ports::PhotoError>)>) {
            if let Some(happens) = self.happens.take() {
                happens();
            }
            self.kept.put(key, photo, done);
        }
        fn get(&self, key: &str, done: Box<dyn FnOnce(Option<Photo>)>) {
            self.kept.get(key, done);
        }
        fn get_many(&self, keys: Vec<String>, done: Box<dyn FnOnce(Vec<(String, Photo)>)>) {
            self.kept.get_many(keys, done);
        }
        fn remove(&self, key: &str, done: Box<dyn FnOnce(bool)>) {
            self.kept.remove(key, done);
        }
        fn keys(&self, prefix: &str, done: Box<dyn FnOnce(Vec<String>)>) {
            self.kept.keys(prefix, done);
        }
    }

    /// Forks a copy whose presentation names two photos, `happens` to the new project (given its id) while the first is
    /// put. Gives the storage, what the fork answered and the photos then kept.
    fn forked_meanwhile(happens: impl FnOnce(Rc<dyn Storage>, String) + 'static) -> (Rc<MemoryStorage>, Forked, Vec<String>) {
        let (memory, storage) = root();
        let presentation = json!({"version": 1, "title": "Rachel", "steps": [{"place": "w1", "photos": ["p-1", "p-2"]}]}).to_string();
        let copy = keep(&storage, "tok-a", "A", "area=45.5,-73.5&name=A", &[("cityloom-presentation", &presentation)]).unwrap();
        let store = Rc::new(Meanwhile::default());
        for id in ["p-1", "p-2"] {
            let photo = Photo { id: id.into(), alt: "A crossing".into(), mime: "image/jpeg".into(), bytes: vec![1] };
            store.kept.put(&photo_key(&copy, id), photo, Box::new(|_| {}));
        }
        let other = storage.clone();
        *store.happens.borrow_mut() = Some(Box::new(move || {
            let new = ProjectStore::new(other.clone()).list()[0].id.clone();
            happens(other, new);
        }));
        let out = Rc::new(std::cell::RefCell::new(None));
        let answer = out.clone();
        let photos: Rc<dyn PhotoStore> = store.clone();
        fork(&storage, &photos, &FakeDocument::handed(), &copy, Box::new(move |forked| *answer.borrow_mut() = Some(forked)));
        let kept = Rc::new(std::cell::RefCell::new(Vec::new()));
        let answer = kept.clone();
        store.keys("", Box::new(move |keys| *answer.borrow_mut() = keys));
        (memory, out.take().expect("answered").expect("forked"), kept.take())
    }

    /// The presentation was changed while the photos were copied: the change stands, and the fork gets no photo.
    #[test]
    fn a_presentation_changed_while_a_fork_copies_its_photos_is_left_alone() {
        let edited = json!({"version": 1, "title": "Edited", "steps": [{"place": "w1", "photos": []}]}).to_string();
        let theirs = edited.clone();
        let (memory, forked, photos) = forked_meanwhile(move |storage, new| {
            assert!(ScopedStorage::new(storage, &new).remember("cityloom-presentation", &theirs));
        });
        assert_eq!(memory.recall(&format!("cityloom-presentation@{}", forked.project.id)), Some(edited));
        assert_eq!((forked.photos_lost, forked.meanwhile), (2, Some(Overtaken::Changed)));
        assert_eq!(photos, ["s1:p-1", "s1:p-2"], "what it copied is removed");
        assert!(pending(&*memory).iter().all(|name| !name.starts_with("picture/")), "{:?}", pending(&*memory));
    }

    #[test]
    fn a_project_deleted_while_a_fork_copies_its_photos_stays_deleted() {
        let (memory, forked, photos) = forked_meanwhile(|storage, new| {
            ProjectStore::new(storage).delete(&new, &crate::project::model::FakeDocument);
        });
        assert!(ProjectStore::new(memory.clone()).list().is_empty());
        assert_eq!(memory.recall(&format!("cityloom-presentation@{}", forked.project.id)).as_deref(), Some(""), "nothing written over the deletion");
        assert_eq!((forked.photos_lost, forked.meanwhile), (2, Some(Overtaken::Deleted)));
        assert_eq!(photos, ["s1:p-1", "s1:p-2"]);
        assert!(pending(&*memory).iter().all(|name| !name.starts_with("picture/")), "{:?}", pending(&*memory));
    }

    #[test]
    fn a_damaged_or_newer_list_holds_no_copy() {
        let (memory, storage) = root();
        for raw in ["{", "{\"version\":2,\"copies\":[]}", "{\"version\":1,\"copies\":7}"] {
            memory.remember(COPIES_KEY, raw);
            assert!(list(&*storage).is_empty(), "{raw}");
        }
    }
}
