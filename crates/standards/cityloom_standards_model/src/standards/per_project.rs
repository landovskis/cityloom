//! The profile one project is checked against (CLM-113): one document per project, `cityloom-project-standards`
//! (`<key>@<project>`, one of `cityloom_util_ports_model::scoped::SCOPED_KEYS`), synced as its own record (`Kind::Standards`, key
//! `current`). It holds the built-in figures, a profile that comes with CityLoom by its id, or a copy of one of the
//! person's own profiles (its name and figures), so the project opens with the same figures on any device. No document
//! is a project from before this (legacy): it follows the browser's choice (`store::StandardsStore::active_id`).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use std::rc::Rc;

use crate::standards::model::{Active, Refusal, Standards, clean_name};
pub use crate::standards::shipped::for_province;
use crate::standards::shipped::shipped;
use crate::sync::model::{Id, Kind, STANDARDS_RECORD};
use crate::sync::repository::{self, Edit};
use cityloom_util_ports_model::ports::Storage;
use cityloom_util_ports_model::scoped::ScopedStorage;
use cityloom_util_text_model::said::Arg;

/// Where a project's document is kept (under the project, as every key of `SCOPED_KEYS`).
pub const KEY: &str = "cityloom-project-standards";
/// Where a document that could not be read is copied before the first write replaces it.
pub const DAMAGED_KEY: &str = "cityloom-project-standards-damaged";
/// The newest shape of the document this build reads and writes. Raised when the shape changes; a newer one is never
/// written over. Version 2 holds a copy with figures of the junction's (CLM-171), version 3 one with figures of
/// the network checks' (CLM-172).
pub const VERSION: u32 = 3;

/// The profile a project keeps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kept {
    /// The built-in figures, chosen.
    Builtin,
    /// A profile that comes with CityLoom, by its id (`shipped::all`). A build that does not know the id reads the
    /// built-in figures.
    Shipped(String),
    /// A copy of one of the person's own profiles.
    Own(Box<OwnCopy>),
}

/// A copy of an own profile, kept with the project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnCopy {
    /// Random, given when the copy is first written: names the copy whatever the browsers' numbering of profiles.
    pub uid: String,
    pub name: String,
    pub standards: Standards,
    /// The own profile it was taken from in this browser (`<browser>:<profile id>`, `store::StandardsStore::source_of`):
    /// an edit of that profile here reaches the copy, an edit in another browser never does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// What a project's storage holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Read {
    /// No document: a project from before this, following the browser's choice.
    Legacy,
    Kept(Kept),
    /// A damaged document, or a newer build's: the built-in figures are in force, and a newer one is not written over.
    Unreadable,
}

/// Which profile a milestone was made under (`timeline`): `builtin`, a shipped id, or `own:<uid>` with its name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileTag {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl ProfileTag {
    /// The profile's name, as an argument for a message; None for the built-in standards. A shipped profile this build
    /// does not know is named by its id.
    pub fn name(&self) -> Option<Arg> {
        if self.key == BUILTIN_TAG {
            return None;
        }
        Some(match (&self.name, shipped(&self.key)) {
            (Some(name), _) => Arg::Text(name.clone()),
            (None, Some(s)) => Arg::Msg(s.name),
            (None, None) => Arg::Text(self.key.clone()),
        })
    }
}

const BUILTIN_TAG: &str = "builtin";

/// The uid of a project's copy of the own profile `source` (`<browser>:<id>`): the same profile always gets the same
/// uid, so choosing it again, or keeping it for a project from before CLM-113, keeps the milestones' tag. A hash
/// (FNV-1a, 64 bits) rather than the source itself, which names the browser and stays out of archives and links.
pub fn uid_of(source: &str) -> String {
    let hash = source.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// The profile the project's checks use now, as a tag (what a milestone records): the project's own, else, for a
/// project from before CLM-113, the browser's choice (an own one as the tag its kept copy would have, `uid_of`); the built-in standards where the
/// project's document cannot be read, as `store::activate` does. For a legacy project's own profile it may write the
/// browser's document once, to give the browser its id (`StandardsStore::copy_uid`), so the tag never changes later.
pub fn in_force_tag(storage: &Rc<dyn Storage>) -> ProfileTag {
    match read(&**storage) {
        Read::Kept(kept) => kept.tag(),
        Read::Unreadable => Kept::Builtin.tag(),
        Read::Legacy => match crate::standards::store::StandardsStore::new(storage.clone()).chosen() {
            None => Kept::Builtin.tag(),
            Some(chosen) => match (chosen.shipped, chosen.name) {
                (Some(id), _) => ProfileTag { key: id.to_string(), name: None },
                (None, name) => {
                    let store = crate::standards::store::StandardsStore::new(storage.clone());
                    let key = match store.copy_uid(&chosen.id) {
                        Some(uid) => format!("own:{uid}"),
                        None => format!("browser:{}", chosen.id),
                    };
                    ProfileTag {
                        key,
                        name: match name {
                            Arg::Text(name) => Some(name),
                            _ => None,
                        },
                    }
                }
            },
        },
    }
}

#[derive(Deserialize)]
struct Doc {
    version: u32,
    profile: Kept,
}

enum Loaded {
    Empty,
    Current(Kept),
    Future,
    Damaged(String),
}

fn load(storage: &dyn Storage) -> Loaded {
    let Some(raw) = storage.recall(KEY).filter(|r| !r.trim().is_empty()) else { return Loaded::Empty };
    let Ok(value) = serde_json::from_str::<Value>(&raw) else { return Loaded::Damaged(raw) };
    if value.get("version").and_then(Value::as_u64).is_some_and(|v| v > u64::from(VERSION)) {
        return Loaded::Future;
    }
    match parse(&value) {
        Some(kept) => Loaded::Current(kept),
        None => Loaded::Damaged(raw),
    }
}

/// What the project whose storage is `storage` keeps.
pub fn read(storage: &dyn Storage) -> Read {
    match load(storage) {
        Loaded::Empty => Read::Legacy,
        Loaded::Current(kept) => Read::Kept(kept),
        Loaded::Future | Loaded::Damaged(_) => Read::Unreadable,
    }
}

/// The longest uid or shipped id a document may hold (CityLoom's are 16 or 32 characters): what a share link or an
/// archive brings is bounded as what a person types is.
const MAX_ID: usize = 64;

/// A whole document (`{version, profile}`) read and checked: a version this build reads, an own copy whose figures are
/// valid and whose name is one a person could give (`clean_name`), and ids no longer than `MAX_ID`. None otherwise.
pub fn parse(document: &Value) -> Option<Kept> {
    let doc: Doc = serde_json::from_value(document.clone()).ok()?;
    if !(1..=VERSION).contains(&doc.version) {
        return None;
    }
    let sound = match &doc.profile {
        Kept::Builtin => true,
        Kept::Shipped(id) => id.chars().count() <= MAX_ID,
        Kept::Own(own) => {
            own.standards.validate().is_ok()
                && !own.uid.is_empty()
                && own.uid.chars().count() <= MAX_ID
                && clean_name(&own.name).is_ok_and(|name| name == own.name)
                // `<browser>:<id>`
                && own.source.as_ref().is_none_or(|source| source.chars().count() <= 2 * MAX_ID + 1)
        }
    };
    sound.then_some(doc.profile)
}

/// The document that keeps `kept`, written as the lowest version that reads it: 3 for a copy that sets a figure of the
/// network checks', else 2 for one that sets a figure of the junction's, else 1, so a build from before those figures
/// still opens it, from the sync or a share link.
pub fn document(kept: &Kept) -> Value {
    let version = match kept {
        Kept::Own(own) if !own.standards.network.is_built_in() => VERSION,
        Kept::Own(own) if !own.standards.junctions.is_built_in() => 2,
        _ => 1,
    };
    json!({ "version": version, "profile": kept })
}

/// Rewrites with `name` and `standards` every project's copy of the own profile whose source is `source`
/// (`StandardsStore::source_of`: this browser's), over the root storage, so an edit of the profile reaches the
/// projects using it; the copy keeps its uid. A project `owned` refuses (a copy of a shared design) is left as it was
/// shared; so is a copy from another browser, a document that cannot be read and one a newer build wrote. How many
/// copies were rewritten, and how many the browser refused to rewrite (those keep the profile's previous figures).
pub fn refresh(root: &Rc<dyn Storage>, owned: &dyn Fn(&str) -> bool, source: &str, name: &str, standards: &Standards) -> (usize, usize) {
    // Every project's document is `KEY@<project>`, the first project's too (only its sync key is bare).
    let projects = root.keys().into_iter().filter_map(|key| key.strip_prefix(KEY)?.strip_prefix('@').map(str::to_string));
    let (mut rewritten, mut refused) = (0, 0);
    for project in projects.filter(|p| owned(p)) {
        let scoped = ScopedStorage::new(root.clone(), &project);
        if let Read::Kept(Kept::Own(copy)) = read(&scoped)
            && copy.source.as_deref() == Some(source)
        {
            let fresh = OwnCopy { uid: copy.uid, name: name.to_string(), standards: standards.clone(), source: copy.source };
            if keep(&scoped, &Kept::Own(Box::new(fresh))).is_ok() {
                rewritten += 1;
            } else {
                refused += 1;
            }
        }
    }
    (rewritten, refused)
}

/// Keeps `kept` as the project's profile and marks the record for the sync, when it changed. Refused where the
/// document is a newer build's (`Newer`) or the browser refuses the write (`Storage`).
pub fn keep(storage: &dyn Storage, kept: &Kept) -> Result<(), Refusal> {
    repository::save(storage, || write_profile(storage, kept).map(|edit| (edit, ())))
}

/// Write the profile as part of a larger import. The caller queues the returned edit with the other records.
pub fn write_profile(storage: &dyn Storage, kept: &Kept) -> Result<Edit, Refusal> {
    let damaged = match load(storage) {
        Loaded::Future => return Err(Refusal::Newer),
        Loaded::Current(now) if &now == kept => return Ok(Edit::Unchanged),
        Loaded::Damaged(raw) => Some(raw),
        Loaded::Empty | Loaded::Current(_) => None,
    };
    if let Some(raw) = damaged
        && storage.recall(DAMAGED_KEY).is_none_or(|d| d.is_empty())
        && !storage.remember(DAMAGED_KEY, &raw)
    {
        return Err(Refusal::Storage);
    }
    if !storage.remember(KEY, &document(kept).to_string()) {
        return Err(Refusal::Storage);
    }
    Ok(Edit::Put(Id::new(Kind::Standards, STANDARDS_RECORD)))
}

impl Kept {
    /// What is in force under it: none for the built-in figures (and a shipped id this build does not know).
    pub fn active(&self) -> Option<Active> {
        match self {
            Kept::Builtin => None,
            Kept::Shipped(id) => shipped(id).map(|s| Active { name: Arg::Msg(s.name), standards: s.standards(), shipped: Some(s.id) }),
            Kept::Own(own) => Some(Active { name: Arg::Text(own.name.clone()), standards: own.standards.clone(), shipped: None }),
        }
    }

    /// Whether the two hold the same profile, whatever copy of it each is.
    pub fn same_profile(&self, other: &Kept) -> bool {
        match (self, other) {
            (Kept::Own(a), Kept::Own(b)) => a.name == b.name && a.standards == b.standards,
            _ => self == other,
        }
    }

    /// It as another browser is to keep it: an own copy without this browser's link to its profile.
    pub fn without_source(&self) -> Kept {
        match self {
            Kept::Own(own) => Kept::Own(Box::new(OwnCopy { source: None, ..OwnCopy::clone(own) })),
            other => other.clone(),
        }
    }

    /// Which profile it is, for a milestone to say.
    pub fn tag(&self) -> ProfileTag {
        match self {
            Kept::Builtin => ProfileTag { key: BUILTIN_TAG.into(), name: None },
            Kept::Shipped(id) => ProfileTag { key: id.clone(), name: None },
            Kept::Own(own) => ProfileTag { key: format!("own:{}", own.uid), name: Some(own.name.clone()) },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::standards::model::{Field, MAX_NAME};
    use crate::sync::model::{Loaded as SyncLoaded, load as load_sync};
    use cityloom_util_ports_model::ports::MemoryStorage;
    use cityloom_util_ports_model::scoped::{SCOPED_KEYS, ScopedStorage};

    fn own(uid: &str, access: i32) -> Kept {
        let mut standards = Standards::default();
        standards.access_lane_mm = access;
        Kept::Own(Box::new(OwnCopy { uid: uid.into(), name: "City of X".into(), standards, source: Some("b1:s1".into()) }))
    }

    #[test]
    fn a_document_from_outside_with_an_oversized_name_or_id_is_damaged() {
        let long = "x".repeat(MAX_NAME + 1);
        let named = |name: &str| json!({"version": 1, "profile": {"own": {"uid": "u1", "name": name, "standards": {}}}});
        assert!(parse(&named("City of X")).is_some());
        assert!(parse(&named(&long)).is_none(), "a name no person could have given it");
        assert!(parse(&named(" City of X ")).is_none(), "nor an untrimmed one");
        let uid = json!({"version": 1, "profile": {"own": {"uid": "u".repeat(MAX_ID + 1), "name": "City of X", "standards": {}}}});
        assert!(parse(&uid).is_none());
        assert!(parse(&json!({"version": 1, "profile": {"shipped": "q".repeat(MAX_ID + 1)}})).is_none());
        let source = json!({"version": 1, "profile": {"own": {"uid": "u1", "name": "City of X", "standards": {}, "source": "s".repeat(2 * MAX_ID + 2)}}});
        assert!(parse(&source).is_none(), "nor a source longer than a browser id and a profile id");
    }

    fn entry_times(root: &dyn Storage, name: &str) -> Option<String> {
        match load_sync(root) {
            SyncLoaded::Current(doc) => doc.records.get(name).map(|e| e.edited_at.clone()),
            _ => None,
        }
    }

    #[test]
    fn absent_is_legacy() {
        assert_eq!(read(&MemoryStorage::default()), Read::Legacy);
    }

    #[test]
    fn each_profile_round_trips() {
        for kept in [Kept::Builtin, Kept::Shipped("qc-mtq".into()), own("u1", 3500)] {
            let s = MemoryStorage::default();
            keep(&s, &kept).unwrap();
            assert_eq!(read(&s), Read::Kept(kept.clone()));
        }
    }

    #[test]
    fn the_document_names_its_profile_plainly() {
        assert_eq!(document(&Kept::Builtin), json!({"version": 1, "profile": "builtin"}));
        assert_eq!(document(&Kept::Shipped("qc-mtq".into())), json!({"version": 1, "profile": {"shipped": "qc-mtq"}}));
        // Written as the lowest version that reads it: a junction figure (CLM-171) needs version 2, a network one
        // (CLM-172) version 3.
        let own = |cycle_s: i64, block_mm: i64| {
            let mut standards = Standards::default();
            assert!(standards.set_figure(Field::MaxCycle, cycle_s) && standards.set_figure(Field::BlockLength, block_mm));
            Kept::Own(Box::new(OwnCopy { uid: "u1".into(), name: "City of X".into(), standards, source: None }))
        };
        for (kept, version) in [(own(120, 250_000), 1), (own(90, 250_000), 2), (own(120, 200_000), 3), (own(90, 200_000), 3)] {
            assert_eq!(document(&kept)["version"], json!(version));
            assert_eq!(parse(&document(&kept)), Some(kept));
        }
    }

    #[test]
    fn keep_marks_the_record_once() {
        let root: Rc<dyn Storage> = Rc::new(MemoryStorage::default());
        let p1 = ScopedStorage::new(root.clone(), "p1");
        keep(&p1, &Kept::Builtin).unwrap();
        let first = entry_times(&*root, "standards/p1:current").expect("marked under the project's wire key");
        keep(&p1, &Kept::Builtin).unwrap();
        assert_eq!(entry_times(&*root, "standards/p1:current"), Some(first));
        keep(&MemoryStorage::default(), &Kept::Builtin).unwrap();
    }

    #[test]
    fn the_first_project_marks_the_bare_key() {
        let root = MemoryStorage::default();
        keep(&root, &Kept::Shipped("qc-mtq".into())).unwrap();
        assert!(entry_times(&root, "standards/current").is_some());
    }

    #[test]
    fn an_own_copy_with_invalid_figures_is_unreadable() {
        let s = MemoryStorage::default();
        s.remember(KEY, &document(&own("u1", 1)).to_string());
        assert_eq!(read(&s), Read::Unreadable);
    }

    #[test]
    fn a_newer_document_is_never_written_over() {
        let s = MemoryStorage::default();
        let newer = r#"{"version":4,"profile":"whatever"}"#;
        s.remember(KEY, newer);
        assert_eq!(read(&s), Read::Unreadable);
        assert_eq!(keep(&s, &Kept::Builtin), Err(Refusal::Newer));
        assert_eq!(s.recall(KEY).as_deref(), Some(newer));
    }

    #[test]
    fn a_damaged_document_is_copied_aside() {
        let s = MemoryStorage::default();
        s.remember(KEY, "{not json");
        assert_eq!(read(&s), Read::Unreadable);
        keep(&s, &Kept::Builtin).unwrap();
        assert_eq!(s.recall(DAMAGED_KEY).as_deref(), Some("{not json"));
        assert_eq!(read(&s), Read::Kept(Kept::Builtin));
    }

    #[test]
    fn same_profile_ignores_uid_and_source() {
        let a = own("u1", 3500);
        let Kept::Own(mut b) = own("u2", 3500) else { unreachable!() };
        b.source = None;
        assert!(a.same_profile(&Kept::Own(b.clone())));
        b.standards.access_lane_mm = 3600;
        assert!(!a.same_profile(&Kept::Own(b)));
        assert!(!a.same_profile(&Kept::Builtin));
        assert!(Kept::Shipped("qc-mtq".into()).same_profile(&Kept::Shipped("qc-mtq".into())));
    }

    #[test]
    fn without_source_drops_the_local_link_only() {
        let Kept::Own(copy) = own("u1", 3500).without_source() else { panic!("still an own copy") };
        assert_eq!((copy.uid.as_str(), copy.source), ("u1", None));
    }

    #[test]
    fn the_active_profile_follows_what_is_kept() {
        assert_eq!(Kept::Builtin.active(), None);
        assert_eq!(Kept::Shipped("nowhere".into()).active(), None);
        assert_eq!(Kept::Shipped("qc-mtq".into()).active().and_then(|a| a.shipped), Some("qc-mtq"));
        let a = own("u1", 3500).active().unwrap();
        assert_eq!((a.name, a.standards.access_lane_mm, a.shipped), (Arg::Text("City of X".into()), 3500, None));
    }

    #[test]
    fn a_tag_names_the_profile() {
        assert_eq!(Kept::Builtin.tag().key, "builtin");
        assert_eq!(Kept::Shipped("qc-mtq".into()).tag().key, "qc-mtq");
        assert_eq!(own("u1", 3500).tag(), ProfileTag { key: "own:u1".into(), name: Some("City of X".into()) });
    }

    #[test]
    fn a_refused_write_is_said_and_marks_nothing() {
        let s = MemoryStorage::default();
        s.refuse(KEY);
        assert_eq!(keep(&s, &Kept::Builtin), Err(Refusal::Storage));
        assert_eq!(entry_times(&s, "standards/current"), None);
        assert_eq!(read(&s), Read::Legacy);
    }

    #[test]
    fn a_changed_profile_is_written_again() {
        let s = MemoryStorage::default();
        keep(&s, &Kept::Builtin).unwrap();
        keep(&s, &Kept::Shipped("qc-mtq".into())).unwrap();
        assert_eq!(read(&s), Read::Kept(Kept::Shipped("qc-mtq".into())));
    }

    #[test]
    fn an_own_copy_without_its_link_leaves_the_field_out() {
        let kept = own("u1", 3500).without_source();
        let doc = document(&kept);
        assert!(doc["profile"]["own"].get("source").is_none());
        assert_eq!(doc["profile"]["own"]["uid"], "u1");
        assert_eq!(parse(&doc), Some(kept));
    }

    #[test]
    fn a_blank_document_is_legacy_and_a_bad_version_unreadable() {
        let s = MemoryStorage::default();
        s.remember(KEY, "  ");
        assert_eq!(read(&s), Read::Legacy);
        s.remember(KEY, r#"{"version":0,"profile":"builtin"}"#);
        assert_eq!(read(&s), Read::Unreadable);
    }

    #[test]
    fn the_kind_is_named_standards_and_is_no_place() {
        assert_eq!(Kind::parse("standards"), Some(Kind::Standards));
        assert!(!Kind::Standards.is_place());
    }

    #[test]
    fn scoped_keys_hold_the_project_standards() {
        assert!(SCOPED_KEYS.contains(&KEY) && SCOPED_KEYS.contains(&DAMAGED_KEY));
    }
}
