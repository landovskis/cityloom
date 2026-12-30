//! The standards profiles this browser keeps: one document, `cityloom-standards`, with the profiles and which one is
//! active. Browser-only: it belongs to no project and is never marked for the sync. Each change re-reads the document,
//! so another tab's profiles survive a write. A profile is exported as a standalone JSON file with its own schema
//! version and imported through the same validation as an edit.

use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::standards::model::{Active, Refusal, Standards, clean_name, set_active};
use crate::standards::per_project;
use crate::standards::shipped::shipped;
use cityloom_util_ports_model::ports::Storage;
use cityloom_util_text_model::said::Arg;

/// The shape of the document. Raised when the shape changes; version 1, before the figures of the calming, green, stop
/// and transition checks, version 2, before the junction's, and version 3, before the network checks',
/// are read as this one (a figure they do not hold is the built-in one) and written back as it.
pub const VERSION: u32 = 4;
/// Where the document is kept.
pub const STANDARDS_KEY: &str = "cityloom-standards";
/// Where a document that could not be read is copied before the first write replaces it.
pub const DAMAGED_KEY: &str = "cityloom-standards-damaged";
/// The most profiles a browser keeps.
pub const MAX_PROFILES: usize = 20;
/// What an exported file says it is.
pub const EXPORT_SCHEMA: &str = "cityloom-standards";
/// The version of the exported file's shape. Raised when the shape changes; a file of version 1 to 3 still imports,
/// taking the built-in figure for what it does not set.
pub const EXPORT_VERSION: u32 = 4;

/// A named set of thresholds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub standards: Standards,
    /// The uid its projects' copies carry, where it was added from a copy kept elsewhere (`keep_foreign`), so that copy
    /// and the milestones made under it stay the same profile; else none, and the uid is `per_project::uid_of` its
    /// source (CLM-113).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Doc {
    version: u32,
    #[serde(default)]
    active: Option<String>,
    #[serde(default)]
    next_id: u32,
    #[serde(default)]
    profiles: Vec<Profile>,
    /// This browser's own id, given on the first write (CLM-113): a project's copy of an own profile names it
    /// (`source_of`), so an edit here reaches only the copies made here, never another browser's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    browser: Option<String>,
}

impl Doc {
    fn new() -> Doc {
        Doc { version: VERSION, active: None, next_id: 1, profiles: Vec::new(), browser: None }
    }
}

enum Loaded {
    Empty,
    Current(Doc),
    Future,
    Damaged(String),
}

/// An exported profile.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    schema: String,
    schema_version: u32,
    name: String,
    standards: Standards,
}

/// The profile chosen, whether the browser's own or one that comes with CityLoom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub id: String,
    /// The person's own name for it, or the message naming a shipped one.
    pub name: Arg,
    pub standards: Standards,
    /// Its id in `shipped::all`, for one that comes with CityLoom.
    pub shipped: Option<&'static str>,
}

/// The browser's profiles.
#[derive(Clone)]
pub struct StandardsStore {
    storage: Rc<dyn Storage>,
}

impl StandardsStore {
    /// Over `storage`: the key is not one of a project's, so a project's scoped storage reads the same document.
    pub fn new(storage: Rc<dyn Storage>) -> StandardsStore {
        StandardsStore { storage }
    }

    fn load(&self) -> Loaded {
        let Some(raw) = self.storage.recall(STANDARDS_KEY).filter(|r| !r.trim().is_empty()) else { return Loaded::Empty };
        // A newer build's document is recognised by its version alone.
        let version = serde_json::from_str::<serde_json::Value>(&raw).ok().and_then(|v| v.get("version")?.as_u64());
        match version {
            Some(v) if v > u64::from(VERSION) => Loaded::Future,
            _ => match serde_json::from_str::<Doc>(&raw) {
                Ok(doc) if (1..=VERSION).contains(&doc.version) => Loaded::Current(doc),
                _ => Loaded::Damaged(raw),
            },
        }
    }

    /// Whether this build reads the document: none kept, or one of its version that is not damaged.
    pub fn is_readable(&self) -> bool {
        matches!(self.load(), Loaded::Empty | Loaded::Current(_))
    }

    /// Every profile, in creation order; none where the document is damaged or a newer build's.
    pub fn list(&self) -> Vec<Profile> {
        match self.load() {
            Loaded::Current(doc) => doc.profiles,
            _ => Vec::new(),
        }
    }

    pub fn get(&self, id: &str) -> Option<Profile> {
        self.list().into_iter().find(|p| p.id == id)
    }

    /// The id of the profile in force, when the document names one that is still there or one that comes with CityLoom.
    pub fn active_id(&self) -> Option<String> {
        match self.load() {
            Loaded::Current(doc) => doc.active.filter(|id| shipped(id).is_some() || doc.profiles.iter().any(|p| &p.id == id)),
            _ => None,
        }
    }

    /// The browser's own profile in force; none when the one in force comes with CityLoom.
    pub fn active(&self) -> Option<Profile> {
        self.active_id().and_then(|id| self.get(&id))
    }

    /// The profile in force, whichever it is.
    pub fn chosen(&self) -> Option<Chosen> {
        let id = self.active_id()?;
        if let Some(s) = shipped(&id) {
            return Some(Chosen { id, name: Arg::Msg(s.name), standards: s.standards(), shipped: Some(s.id) });
        }
        let p = self.get(&id)?;
        Some(Chosen { id: p.id, name: Arg::Text(p.name), standards: p.standards, shipped: None })
    }

    /// Whether the document can be changed: none kept, or one of this version (a damaged one is replaced).
    pub fn is_usable(&self) -> bool {
        !matches!(self.load(), Loaded::Future)
    }

    /// Applies `change` to the document as it is kept now and keeps the result, and makes the profile in force on the
    /// page the one the street model reads again (`activate`).
    fn write<R>(&self, change: impl FnOnce(&mut Doc) -> Result<R, Refusal>) -> Result<R, Refusal> {
        let (mut doc, damaged) = match self.load() {
            Loaded::Future => return Err(Refusal::Newer),
            Loaded::Empty => (Doc::new(), None),
            Loaded::Current(doc) => (doc, None),
            Loaded::Damaged(raw) => (Doc::new(), Some(raw)),
        };
        let done = change(&mut doc)?;
        doc.version = VERSION;
        if doc.browser.is_none() {
            // Random where the storage has randomness (every browser); a test fake's clock otherwise.
            doc.browser = Some(self.storage.random_hex().unwrap_or_else(|| format!("b{:x}", self.storage.now_ms())));
        }
        if let Some(raw) = damaged
            && self.storage.recall(DAMAGED_KEY).is_none()
            && !self.storage.remember(DAMAGED_KEY, &raw)
        {
            return Err(Refusal::Storage);
        }
        let text = serde_json::to_string(&doc).expect("the document serialises");
        if !self.storage.remember(STANDARDS_KEY, &text) {
            return Err(Refusal::Storage);
        }
        // The page's project may keep a profile of its own, which stays in force whatever the browser's choice.
        activate(self.storage.clone());
        Ok(done)
    }

    /// Where a project's copy of the own profile `id` says it comes from: `<browser>:<id>`, this browser's id first
    /// (given now, by a write, to a document from before CLM-113). None for no such own profile.
    pub fn source_of(&self, id: &str) -> Option<String> {
        self.get(id)?;
        if self.source_known(id).is_none() {
            self.write(|_| Ok(())).ok()?;
        }
        self.source_known(id)
    }

    /// `source_of` without writing: None while this browser has no id yet (no copy can then name it).
    pub fn source_known(&self, id: &str) -> Option<String> {
        match self.load() {
            Loaded::Current(doc) if doc.profiles.iter().any(|p| p.id == id) => doc.browser.map(|b| format!("{b}:{id}")),
            _ => None,
        }
    }

    /// Adds an own profile named `name` with `standards`, from a project's copy whose uid is `uid` (CLM-113): every copy
    /// of the profile then carries that uid. Its id. It is not chosen.
    pub fn add_kept(&self, name: &str, standards: Standards, uid: &str) -> Result<String, Refusal> {
        self.write(|doc| Self::add(doc, name, standards, Some(uid.to_string())))
    }

    /// The uid a project's copy of own profile `id` carries: the one it was added with, else `per_project::uid_of`
    /// its source (giving this browser its id first, so the uid never changes later). None for no such profile, or
    /// where the browser's document cannot be written.
    pub fn copy_uid(&self, id: &str) -> Option<String> {
        if let Some(uid) = self.get(id)?.uid {
            return Some(uid);
        }
        self.source_of(id).map(|source| crate::standards::per_project::uid_of(&source))
    }

    /// Makes the browser's chosen profile the one in force on this page (the built-in figures where none is chosen).
    pub fn activate(&self) {
        set_active(self.chosen().map(|c| Active { name: c.name, standards: c.standards, shipped: c.shipped }));
    }

    fn taken(doc: &Doc, name: &str, except: Option<&str>) -> bool {
        doc.profiles.iter().any(|p| Some(p.id.as_str()) != except && p.name.to_lowercase() == name.to_lowercase())
    }

    fn add(doc: &mut Doc, name: &str, standards: Standards, uid: Option<String>) -> Result<String, Refusal> {
        let name = clean_name(name)?;
        if Self::taken(doc, &name, None) {
            return Err(Refusal::NameTaken);
        }
        if doc.profiles.len() >= MAX_PROFILES {
            return Err(Refusal::TooMany { max: MAX_PROFILES });
        }
        standards.validate()?;
        // An id that was removed is not issued again.
        let highest = doc.profiles.iter().filter_map(|p| p.id.strip_prefix('s')?.parse::<u32>().ok()).max().unwrap_or(0);
        let id = format!("s{}", doc.next_id.max(highest + 1));
        doc.next_id = doc.next_id.max(highest + 1) + 1;
        doc.profiles.push(Profile { id: id.clone(), name, standards, uid });
        Ok(id)
    }

    /// A new profile, with the built-in figures, to be edited. Its id.
    pub fn create(&self, name: &str) -> Result<String, Refusal> {
        self.write(|doc| Self::add(doc, name, Standards::default(), None))
    }

    /// A new profile of the browser's own, named `name`, with the figures of profile `id` (its own or one that comes
    /// with CityLoom). Its id. It is not chosen.
    pub fn copy(&self, id: &str, name: &str) -> Result<String, Refusal> {
        self.write(|doc| {
            let standards = match shipped(id) {
                Some(s) => s.standards(),
                None => doc.profiles.iter().find(|p| p.id == id).ok_or(Refusal::Unknown)?.standards.clone(),
            };
            Self::add(doc, name, standards, None)
        })
    }

    /// Refuses a profile that comes with CityLoom.
    fn own(id: &str) -> Result<(), Refusal> {
        if shipped(id).is_some() { Err(Refusal::Shipped) } else { Ok(()) }
    }

    /// Gives a profile another name.
    pub fn rename(&self, id: &str, name: &str) -> Result<(), Refusal> {
        Self::own(id)?;
        self.write(|doc| {
            let name = clean_name(name)?;
            if Self::taken(doc, &name, Some(id)) {
                return Err(Refusal::NameTaken);
            }
            doc.profiles.iter_mut().find(|p| p.id == id).ok_or(Refusal::Unknown)?.name = name;
            Ok(())
        })
    }

    /// Replaces a profile's figures, which must be valid.
    pub fn update(&self, id: &str, standards: Standards) -> Result<(), Refusal> {
        Self::own(id)?;
        self.write(|doc| {
            standards.validate()?;
            doc.profiles.iter_mut().find(|p| p.id == id).ok_or(Refusal::Unknown)?.standards = standards;
            Ok(())
        })
    }

    /// Chooses the profile in force (the browser's own or one that comes with CityLoom), or none (the built-in figures).
    pub fn select(&self, id: Option<&str>) -> Result<(), Refusal> {
        self.write(|doc| {
            if let Some(id) = id
                && shipped(id).is_none()
                && !doc.profiles.iter().any(|p| p.id == id)
            {
                return Err(Refusal::Unknown);
            }
            doc.active = id.map(str::to_string);
            Ok(())
        })
    }

    /// Removes a profile; if it was in force the built-in figures are again.
    pub fn remove(&self, id: &str) -> Result<(), Refusal> {
        Self::own(id)?;
        self.write(|doc| {
            let before = doc.profiles.len();
            doc.profiles.retain(|p| p.id != id);
            if doc.profiles.len() == before {
                return Err(Refusal::Unknown);
            }
            if doc.active.as_deref() == Some(id) {
                doc.active = None;
            }
            Ok(())
        })
    }

    /// A profile as a standalone file: its name and figures under the file's own schema version.
    pub fn export(&self, id: &str) -> Option<String> {
        let p = self.get(id)?;
        let file = Export { schema: EXPORT_SCHEMA.into(), schema_version: EXPORT_VERSION, name: p.name, standards: p.standards };
        Some(serde_json::to_string_pretty(&file).expect("the export serialises"))
    }

    /// Adds the profile an exported file holds, as valid as an edited one must be. Its id. It is not chosen.
    pub fn import(&self, text: &str) -> Result<String, Refusal> {
        // The version first, so that a newer file is told apart from one that is no profile.
        let value: serde_json::Value = serde_json::from_str(text).map_err(|_| Refusal::ImportUnreadable)?;
        if value.get("schema").and_then(|s| s.as_str()) != Some(EXPORT_SCHEMA) {
            return Err(Refusal::ImportUnreadable);
        }
        let found = value.get("schema_version").and_then(|v| v.as_u64()).ok_or(Refusal::ImportUnreadable)?;
        if !(1..=u64::from(EXPORT_VERSION)).contains(&found) {
            return Err(Refusal::ImportVersion { found: u32::try_from(found).unwrap_or(u32::MAX) });
        }
        let file: Export = serde_json::from_value(value).map_err(|_| Refusal::ImportUnreadable)?;
        self.write(|doc| Self::add(doc, &file.name, file.standards, None))
    }
}

/// Makes the profile of the page's project the one in force on this page (`per_project`, over the page's scoped
/// storage): the one the project keeps; the built-in figures where its document cannot be read; the browser's chosen
/// profile for a project from before projects kept one (legacy).
pub fn activate(storage: Rc<dyn Storage>) {
    match per_project::read(&*storage) {
        per_project::Read::Kept(kept) => set_active(kept.active()),
        per_project::Read::Unreadable => set_active(None),
        per_project::Read::Legacy => StandardsStore::new(storage).activate(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::standards::model::{self, ACCESS_LANE_MM, Field, WidthRange};
    use cityloom_util_ports_model::ports::MemoryStorage;

    fn store() -> (StandardsStore, Rc<MemoryStorage>) {
        let storage = Rc::new(MemoryStorage::default());
        (StandardsStore::new(storage.clone()), storage)
    }

    fn tidy() -> model::Restore {
        model::activate_for_test("", Standards::default())
    }

    #[test]
    fn a_profile_is_created_listed_renamed_edited_and_removed() {
        let _r = tidy();
        let (s, _) = store();
        assert!(s.list().is_empty());
        let id = s.create(" City of X ").unwrap();
        assert_eq!(s.list(), vec![Profile { id: id.clone(), name: "City of X".into(), standards: Standards::default(), uid: None }]);
        s.rename(&id, "Region of Y").unwrap();
        let mut edited = Standards::default();
        edited.access_lane_mm = 3500;
        s.update(&id, edited.clone()).unwrap();
        assert_eq!(s.get(&id).unwrap().name, "Region of Y");
        assert_eq!(s.get(&id).unwrap().standards, edited);
        s.remove(&id).unwrap();
        assert!(s.list().is_empty());
        assert_eq!(s.remove(&id), Err(Refusal::Unknown));
    }

    #[test]
    fn invalid_names_and_figures_are_refused_and_nothing_is_kept() {
        let _r = tidy();
        let (s, storage) = store();
        assert_eq!(s.create("  "), Err(Refusal::NameEmpty));
        let id = s.create("A").unwrap();
        assert_eq!(s.create("a"), Err(Refusal::NameTaken));
        let other = s.create("B").unwrap();
        assert_eq!(s.rename(&other, "A"), Err(Refusal::NameTaken));
        assert_eq!(s.rename(&other, "B"), Ok(()));
        let bad = Standards { access_lane_mm: 10, ..Standards::default() };
        assert!(matches!(s.update(&id, bad), Err(Refusal::Length { field: Field::AccessLane, .. })));
        assert_eq!(s.get(&id).unwrap().standards, Standards::default());
        assert_eq!(storage.keys(), vec![STANDARDS_KEY.to_string()]);
    }

    #[test]
    fn selecting_a_profile_puts_it_in_force_and_clearing_or_removing_it_puts_the_built_in_figures_back() {
        let _r = tidy();
        let (s, _) = store();
        let id = s.create("City of X").unwrap();
        s.update(&id, Standards { access_lane_mm: 3500, ..Standards::default() }).unwrap();
        assert_eq!(model::access_lane_mm(), ACCESS_LANE_MM);
        s.select(Some(&id)).unwrap();
        assert_eq!(s.active_id(), Some(id.clone()));
        assert_eq!(model::access_lane_mm(), 3500);
        assert_eq!(model::active_name(), Some(cityloom_util_text_model::said::Arg::Text("City of X".into())));
        s.select(None).unwrap();
        assert_eq!(model::access_lane_mm(), ACCESS_LANE_MM);
        s.select(Some(&id)).unwrap();
        s.remove(&id).unwrap();
        assert_eq!(s.active_id(), None);
        assert_eq!(model::active_name(), None);
        assert_eq!(s.select(Some("nope")), Err(Refusal::Unknown));
    }

    #[test]
    fn a_shipped_profile_is_chosen_as_an_own_one_and_puts_its_figures_in_force() {
        use crate::standards::shipped::testing::QUEBEC_MTQ;
        use cityloom_util_text_model::catalogue::kind_index;
        use cityloom_util_text_model::said::Arg;
        let _r = tidy();
        let (s, storage) = store();
        assert!(s.list().is_empty(), "a shipped profile is not one of the browser's");
        s.select(Some(QUEBEC_MTQ)).unwrap();
        assert_eq!(s.active_id().as_deref(), Some(QUEBEC_MTQ));
        assert_eq!(model::kind_bounds(kind_index("parking").unwrap()), (2500, 3000));
        assert_eq!(model::kind_bounds(kind_index("travel").unwrap()).0, 3000);
        assert_eq!(model::kind_bounds(kind_index("bike").unwrap()).0, 1500);
        assert_eq!(model::active_name(), Some(Arg::Msg("standards-profile-qc-mtq")));
        assert_eq!(s.chosen().map(|c| c.shipped), Some(Some(QUEBEC_MTQ)));
        // Only the choice is kept: the figures are the code's, so a new version changes them for everyone.
        let kept: serde_json::Value = serde_json::from_str(&storage.recall(STANDARDS_KEY).unwrap()).unwrap();
        assert_eq!(kept["active"], QUEBEC_MTQ);
        assert_eq!(kept["profiles"], serde_json::json!([]));
        // Opened again, it is in force again.
        set_active(None);
        StandardsStore::new(storage.clone()).activate();
        assert_eq!(model::kind_bounds(kind_index("parking").unwrap()).0, 2500);
    }

    #[test]
    fn a_shipped_profile_is_never_changed_renamed_or_removed() {
        use crate::standards::shipped::testing::QUEBEC_MTQ;
        let _r = tidy();
        let (s, _) = store();
        assert_eq!(s.update(QUEBEC_MTQ, Standards::default()), Err(Refusal::Shipped));
        assert_eq!(s.rename(QUEBEC_MTQ, "Mine"), Err(Refusal::Shipped));
        assert_eq!(s.remove(QUEBEC_MTQ), Err(Refusal::Shipped));
        assert_eq!(s.export(QUEBEC_MTQ), None, "copy it first");
    }

    #[test]
    fn copying_a_profile_makes_an_own_one_with_its_figures_that_can_then_be_changed() {
        use crate::standards::shipped::{shipped, testing::QUEBEC_MTQ};
        let _r = tidy();
        let (s, _) = store();
        let id = s.copy(QUEBEC_MTQ, "Québec, adapted").unwrap();
        let copy = s.get(&id).unwrap();
        assert_eq!((copy.name.as_str(), &copy.standards), ("Québec, adapted", &shipped(QUEBEC_MTQ).unwrap().standards()));
        assert_eq!(s.active_id(), None, "a copy is not chosen");
        assert_eq!(s.update(&id, Standards::default()), Ok(()));
        let again = s.copy(&id, "Again").unwrap();
        assert_eq!(s.get(&again).unwrap().standards, Standards::default());
        assert_eq!(s.copy(QUEBEC_MTQ, "again"), Err(Refusal::NameTaken));
        assert_eq!(s.copy("nope", "Other"), Err(Refusal::Unknown));
    }

    #[test]
    fn editing_the_profile_in_force_takes_effect_at_once() {
        let _r = tidy();
        let (s, _) = store();
        let id = s.create("X").unwrap();
        s.select(Some(&id)).unwrap();
        s.update(&id, Standards { access_lane_mm: 4000, ..Standards::default() }).unwrap();
        assert_eq!(model::access_lane_mm(), 4000);
    }

    #[test]
    fn the_chosen_profile_is_in_force_when_a_page_opens() {
        let _r = tidy();
        let (s, storage) = store();
        let id = s.create("X").unwrap();
        s.update(&id, Standards { access_lane_mm: 4000, ..Standards::default() }).unwrap();
        s.select(Some(&id)).unwrap();
        model::set_active(None);
        activate(storage);
        assert_eq!(model::access_lane_mm(), 4000);
    }

    #[test]
    fn an_exported_profile_imports_again_with_its_figures() {
        let _r = tidy();
        let (s, _) = store();
        let id = s.create("City of X").unwrap();
        let mut st = Standards::default();
        st.kind_widths.insert("travel".into(), WidthRange { min_mm: 2800, max_mm: 3600 });
        st.target_kmh.insert("local".into(), 30);
        s.update(&id, st.clone()).unwrap();
        let file = s.export(&id).unwrap();
        assert!(file.contains("\"schema\": \"cityloom-standards\""));
        let (other, _) = store();
        let imported = other.import(&file).unwrap();
        assert_eq!(other.get(&imported).unwrap().name, "City of X");
        assert_eq!(other.get(&imported).unwrap().standards, st);
        // not chosen by being imported
        assert_eq!(other.active_id(), None);
        // the same name again is refused, as when created
        assert_eq!(other.import(&file), Err(Refusal::NameTaken));
    }

    #[test]
    fn an_import_is_validated_like_an_edit() {
        let _r = tidy();
        let (s, _) = store();
        let file = |body: &str| format!(r#"{{"schema":"cityloom-standards","schema_version":1,"name":"X","standards":{body}}}"#);
        assert!(matches!(s.import(&file(r#"{"access_lane_mm":10}"#)), Err(Refusal::Length { field: Field::AccessLane, .. })));
        assert_eq!(s.import(&file(r#"{"speed_choices":[]}"#)), Err(Refusal::SpeedsEmpty));
        assert_eq!(s.import(&file(r#"{"target_kmh":{"lane":30}}"#)), Err(Refusal::UnknownClass("lane".into())));
        assert_eq!(s.import(&file(r#"{"unheard_of":1}"#)), Err(Refusal::ImportUnreadable));
        assert_eq!(s.import("not json"), Err(Refusal::ImportUnreadable));
        assert_eq!(s.import(r#"{"schema":"other","schema_version":1}"#), Err(Refusal::ImportUnreadable));
        assert_eq!(s.import(r#"{"schema":"cityloom-standards","schema_version":5,"name":"X","standards":{}}"#), Err(Refusal::ImportVersion { found: 5 }));
        assert_eq!(s.import(&file("{}")).map(|_| ()), Ok(()));
        assert_eq!(s.list().len(), 1);
    }

    #[test]
    fn a_blocked_storage_refuses_and_a_newer_document_is_left_alone() {
        let _r = tidy();
        let (s, storage) = store();
        storage.blocked(true);
        assert_eq!(s.create("X"), Err(Refusal::Storage));
        storage.blocked(false);
        storage.remember(STANDARDS_KEY, r#"{"version":5,"profiles":[]}"#);
        assert_eq!(s.create("X"), Err(Refusal::Newer));
        assert!(!s.is_usable());
        assert_eq!(storage.recall(STANDARDS_KEY).unwrap(), r#"{"version":5,"profiles":[]}"#);
    }

    #[test]
    fn a_damaged_document_is_copied_aside_and_replaced_by_the_next_change() {
        let _r = tidy();
        let (s, storage) = store();
        storage.remember(STANDARDS_KEY, "{oops");
        assert!(s.list().is_empty());
        s.create("X").unwrap();
        assert_eq!(storage.recall(DAMAGED_KEY).as_deref(), Some("{oops"));
        assert_eq!(s.list().len(), 1);
    }

    #[test]
    fn an_id_that_was_removed_is_not_issued_again() {
        let _r = tidy();
        let (s, _) = store();
        let a = s.create("A").unwrap();
        s.remove(&a).unwrap();
        assert_ne!(s.create("B").unwrap(), a);
    }

    #[test]
    fn a_browser_keeps_a_limited_number_of_profiles() {
        let _r = tidy();
        let (s, _) = store();
        for n in 0..MAX_PROFILES {
            s.create(&format!("P{n}")).unwrap();
        }
        assert_eq!(s.create("one more"), Err(Refusal::TooMany { max: MAX_PROFILES }));
    }

    #[test]
    fn the_profiles_are_kept_for_the_browser_and_not_for_the_sync() {
        let _r = tidy();
        let (s, storage) = store();
        s.create("X").unwrap();
        assert_eq!(storage.keys(), vec![STANDARDS_KEY.to_string()]);
    }

    #[test]
    fn an_export_is_version_4_and_holds_the_new_figures() {
        let _r = tidy();
        let (s, _) = store();
        let id = s.create("City of X").unwrap();
        let mut st = Standards::default();
        assert!(st.set_figure(Field::Ramp, 1_500) && st.set_figure(Field::MaxCycle, 90) && st.set_figure(Field::LaneStep, 2));
        s.update(&id, st.clone()).unwrap();
        let file = s.export(&id).unwrap();
        let value: serde_json::Value = serde_json::from_str(&file).unwrap();
        assert_eq!(value["schema"], "cityloom-standards");
        assert_eq!(value["schema_version"], 4);
        assert_eq!(value["standards"]["calming"]["ramp_mm"], 1_500);
        assert_eq!(value["standards"]["junctions"]["max_cycle_s"], 90);
        assert_eq!(value["standards"]["network"]["max_lane_step"], 2);
        let (other, _) = store();
        let imported = other.import(&file).unwrap();
        assert_eq!(other.get(&imported).unwrap().standards, st);
        let bad = file.replace("City of X", "City of Y").replace("\"max_cycle_s\": 90", "\"max_cycle_s\": 300");
        assert_eq!(other.import(&bad), Err(Refusal::Figure { field: Field::MaxCycle, min: 60, max: 240 }));
    }

    #[test]
    fn a_version_1_export_imports_with_the_built_in_figures_for_what_it_does_not_set() {
        let _r = tidy();
        let (s, _) = store();
        let file = r#"{"schema":"cityloom-standards","schema_version":1,"name":"Older","standards":{"access_lane_mm":3500,"target_kmh":{"local":30}}}"#;
        let id = s.import(file).unwrap();
        let st = s.get(&id).unwrap().standards;
        assert_eq!((st.access_lane_mm, st.target_kmh.get("local").copied()), (3500, Some(30)));
        for field in &Field::FORM[1..] {
            assert_eq!(st.figure(*field), field.builtin(), "{field:?}");
        }
    }

    #[test]
    fn an_older_document_is_read_and_written_back_as_version_4() {
        let _r = tidy();
        for version in [1, 2, 3] {
            let (s, storage) = store();
            let older = r#"{"version":N,"active":"s1","next_id":2,"profiles":[{"id":"s1","name":"Older","standards":{"access_lane_mm":3500}}]}"#;
            storage.remember(STANDARDS_KEY, &older.replace("\"version\":N", &format!("\"version\":{version}")));
            assert!(s.is_usable());
            let list = s.list();
            assert_eq!(list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Older"]);
            assert_eq!(s.active_id().as_deref(), Some("s1"));
            for field in &Field::FORM[1..] {
                assert_eq!(list[0].standards.figure(*field), field.builtin(), "{field:?}");
            }
            s.create("Newer").unwrap();
            let doc: serde_json::Value = serde_json::from_str(&storage.recall(STANDARDS_KEY).unwrap()).unwrap();
            assert_eq!(doc["version"], 4);
            assert_eq!(s.list().len(), 2, "the older profile is kept");
            assert_eq!(storage.recall(DAMAGED_KEY), None, "an older document is not damaged");
        }
    }
}
