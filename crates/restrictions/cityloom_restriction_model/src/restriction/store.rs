//! The area restrictions as this browser keeps them: one document for every area, whatever tile is loaded,
//! read again and changed one record at a time, so another tab's restrictions survive a write.

use std::collections::BTreeMap;
use std::rc::Rc;

use serde_json::Value;

use crate::restriction::model::{LonLat, Restriction, Rule, number_of};
use crate::sync::model::{Id, Kind};
pub use crate::sync::repository::Saved;
use crate::sync::repository::{Edit, save_edit};
use cityloom_util_ports_model::ports::Storage;

/// The shape of the document. Raised when the shape changes.
pub const VERSION: u32 = 1;
/// Where the document is kept.
pub const RESTRICTIONS_KEY: &str = "cityloom-restrictions";
/// Where a document that could not be read is copied before the first write replaces it.
pub const DAMAGED_KEY: &str = "cityloom-restrictions-damaged";

/// The document. A record this build cannot read (one a newer build wrote under the same version) is held as it
/// was, written back unchanged and never listed.
#[derive(Clone, Debug, PartialEq)]
pub struct Restrictions {
    pub version: u32,
    /// The number the next restriction takes at least: it only rises, so an id that was deleted is not issued again.
    pub next_id: u32,
    /// By id, `r<n>`.
    pub restrictions: BTreeMap<String, Restriction>,
    /// What could not be read, by id.
    unreadable: BTreeMap<String, Value>,
    /// The record objects as they were read, so that a field this build does not know survives a change to it.
    raw: BTreeMap<String, serde_json::Map<String, Value>>,
    /// The document's own keys other than the three above, as read.
    others: serde_json::Map<String, Value>,
}

impl Default for Restrictions {
    fn default() -> Self {
        Restrictions::new()
    }
}

impl Restrictions {
    /// An empty document of the current version.
    pub fn new() -> Self {
        Restrictions {
            version: VERSION,
            next_id: 1,
            restrictions: BTreeMap::new(),
            unreadable: BTreeMap::new(),
            raw: BTreeMap::new(),
            others: serde_json::Map::new(),
        }
    }

    pub fn to_json(&self) -> String {
        let mut records = serde_json::Map::new();
        for (id, r) in &self.restrictions {
            // As it was read, but for the fields that changed: what a newer build added, at any depth, stays.
            let mut record = self.raw.get(id).cloned().unwrap_or_default();
            let was = serde_json::from_value::<Restriction>(Value::Object(record.clone())).ok().map(|w| Restriction { id: id.clone(), ..w });
            if was.as_ref() != Some(r) {
                let Value::Object(known) = serde_json::to_value(r).expect("a restriction serialises") else { unreachable!("a record is an object") };
                let old = was.and_then(|w| serde_json::to_value(w).ok()).unwrap_or_default();
                for (field, value) in known {
                    if old.get(&field) != Some(&value) {
                        record.insert(field, value);
                    }
                }
            }
            records.insert(id.clone(), Value::Object(record));
        }
        for (id, raw) in &self.unreadable {
            records.insert(id.clone(), raw.clone());
        }
        let mut doc = self.others.clone();
        doc.insert("version".into(), self.version.into());
        doc.insert("next_id".into(), self.next_id.into());
        doc.insert("restrictions".into(), Value::Object(records));
        Value::Object(doc).to_string()
    }

    /// Every restriction with its id, in the order of their numbers (an id of another shape last).
    pub fn list(&self) -> Vec<Restriction> {
        let mut all: Vec<Restriction> = self.restrictions.iter().map(|(id, r)| Restriction { id: id.clone(), ..r.clone() }).collect();
        all.sort_by_key(|r| (number_of(&r.id).unwrap_or(u32::MAX), r.id.clone()));
        all
    }

    fn holds(&self, id: &str) -> bool {
        self.restrictions.contains_key(id) || self.unreadable.contains_key(id)
    }

    /// The id the next restriction takes: the number after the largest ever issued or kept.
    pub fn next_id(&self) -> String {
        let kept = self.restrictions.keys().chain(self.unreadable.keys()).filter_map(|id| number_of(id)).max().unwrap_or(0);
        format!("r{}", self.next_id.max(kept.saturating_add(1)))
    }

    /// Keeps `r` under its id, and never issues that number or a lower one again.
    fn insert(&mut self, r: Restriction) {
        if let Some(n) = number_of(&r.id) {
            self.next_id = self.next_id.max(n.saturating_add(1));
        }
        self.restrictions.insert(r.id.clone(), r);
    }
}

/// What the store held.
#[derive(Debug)]
pub enum Document {
    /// Nothing was kept.
    Empty,
    Current(Restrictions),
    /// Written by a newer build: not read, and never written over.
    Future,
    /// Not a document of this version; the text is kept so it can be copied aside.
    Damaged(String),
}

pub fn parse(stored: Option<&str>) -> Document {
    let Some(raw) = stored.filter(|s| !s.trim().is_empty()) else { return Document::Empty };
    let damaged = || Document::Damaged(raw.to_string());
    let Ok(value) = serde_json::from_str::<Value>(raw) else { return damaged() };
    // A version that is a number of another kind than an integer, or a string, is some later build's.
    match &value["version"] {
        Value::Null => return damaged(),
        Value::Number(n) if n.as_u64() == Some(u64::from(VERSION)) => {}
        Value::Number(n) if n.as_u64() == Some(0) => return damaged(),
        _ => return Document::Future,
    }
    let Some(records) = value["restrictions"].as_object() else { return damaged() };
    let mut doc = Restrictions::new();
    doc.next_id = value["next_id"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(1);
    for (key, kept) in value.as_object().into_iter().flatten() {
        if !matches!(key.as_str(), "version" | "next_id" | "restrictions") {
            doc.others.insert(key.clone(), kept.clone());
        }
    }
    for (id, record) in records {
        match serde_json::from_value::<Restriction>(record.clone()) {
            Ok(r) => {
                doc.restrictions.insert(id.clone(), Restriction { id: id.clone(), ..r });
                if let Value::Object(fields) = record {
                    doc.raw.insert(id.clone(), fields.clone());
                }
            }
            Err(_) => {
                doc.unreadable.insert(id.clone(), record.clone());
            }
        }
    }
    Document::Current(doc)
}

fn finite(ring: &[LonLat]) -> bool {
    ring.iter().flatten().all(|c| c.is_finite())
}

/// The restrictions kept in this browser.
#[derive(Clone)]
pub struct RestrictionStore {
    storage: Rc<dyn Storage>,
}

impl RestrictionStore {
    pub fn new(storage: Rc<dyn Storage>) -> RestrictionStore {
        RestrictionStore { storage }
    }

    fn document(&self) -> Document {
        parse(self.storage.recall(RESTRICTIONS_KEY).as_deref())
    }

    /// Every restriction kept, in the order of their numbers; none when the document is a newer build's or damaged.
    pub fn all(&self) -> Vec<Restriction> {
        match self.document() {
            Document::Current(doc) => doc.list(),
            _ => Vec::new(),
        }
    }

    /// Whether the document was written by a newer build, which this one must leave alone.
    pub fn is_future(&self) -> bool {
        matches!(self.document(), Document::Future)
    }

    /// Apply a change to the latest document. A damaged document is copied aside first.
    fn write<R>(&self, change: impl FnOnce(&mut Restrictions) -> Option<R>) -> Option<R> {
        let mut doc = match self.document() {
            Document::Future => return None,
            Document::Empty => Restrictions::new(),
            Document::Current(doc) => doc,
            Document::Damaged(raw) => {
                // The first copy may hold what can be recovered: a later one does not replace it.
                if self.storage.recall(DAMAGED_KEY).is_none() && !self.storage.remember(DAMAGED_KEY, &raw) {
                    return None;
                }
                Restrictions::new()
            }
        };
        let done = change(&mut doc)?;
        self.storage.remember(RESTRICTIONS_KEY, &doc.to_json()).then_some(done)
    }

    /// The id a new rule takes: random where the storage has randomness, else the next number.
    fn fresh_id(&self, doc: &Restrictions) -> String {
        match self.storage.random_hex() {
            Some(hex) => format!("r-{hex}"),
            None => doc.next_id(),
        }
    }

    /// Local edits with separate results for the browser write and the sync mark.
    pub fn edits(&self) -> RuleRepository<'_> {
        RuleRepository { store: self }
    }

    /// Keeps a new restriction under a new id, and gives it back with that id.
    pub fn add(&self, name: &str, rule: Rule, ring: Vec<LonLat>) -> Option<Restriction> {
        self.edits().add(name, rule, ring).map(|saved| saved.value)
    }

    /// Changes the restriction `id` as it is kept now. False when it is no longer kept, or was not kept again.
    pub fn update(&self, id: &str, change: impl FnOnce(&mut Restriction)) -> bool {
        self.edits().update(id, change).is_some()
    }

    pub fn remove(&self, id: &str) -> bool {
        self.edits().remove(id).is_some()
    }

    /// Keeps a deleted restriction again: under its own id if that is free, else under a new one. Gives it back with
    /// the id it has now.
    pub fn restore(&self, r: &Restriction) -> Option<Restriction> {
        self.edits().restore(r).map(|saved| saved.value)
    }

    /// Whether the document can be read and changed: none kept, or one of this version.
    pub fn is_usable(&self) -> bool {
        matches!(self.document(), Document::Empty | Document::Current(_))
    }

    /// Every id kept, the rules this build cannot read too. For the sync, which carries records as they are.
    pub fn raw_ids(&self) -> Vec<String> {
        match self.document() {
            Document::Current(doc) => doc.restrictions.keys().chain(doc.unreadable.keys()).cloned().collect(),
            _ => Vec::new(),
        }
    }

    /// The record `id` as the document keeps it.
    pub fn raw(&self, id: &str) -> Option<Value> {
        let Document::Current(doc) = self.document() else { return None };
        let whole: Value = serde_json::from_str(&doc.to_json()).ok()?;
        whole["restrictions"].get(id).cloned()
    }

    /// Keeps `record` under `id` as given: a rule this build can read becomes a rule, one it cannot is held as it
    /// came and written back unchanged. Not an edit: nothing is marked. The caller checks `is_usable()` first: this
    /// goes through the store's own write, which copies a damaged document aside and replaces it.
    pub fn put_raw(&self, id: &str, record: Value) -> bool {
        self.write(|doc| {
            match serde_json::from_value::<Restriction>(record.clone()) {
                Ok(r) if finite(&r.ring) => {
                    doc.unreadable.remove(id);
                    if let Value::Object(fields) = &record {
                        doc.raw.insert(id.to_string(), fields.clone());
                    }
                    doc.insert(Restriction { id: id.to_string(), ..r });
                }
                _ => {
                    doc.restrictions.remove(id);
                    doc.raw.remove(id);
                    doc.unreadable.insert(id.to_string(), record);
                }
            }
            Some(())
        })
        .is_some()
    }

    /// Removes the record `id`, whatever it is. Not an edit: nothing is marked. The caller checks `is_usable()` first,
    /// as `put_raw` says.
    pub fn remove_raw(&self, id: &str) -> bool {
        self.write(|doc| {
            doc.restrictions.remove(id);
            doc.raw.remove(id);
            doc.unreadable.remove(id);
            Some(())
        })
        .is_some()
    }

    /// Gives every rule whose id is `r<n>` a random one, once, when the device first starts syncing: two devices'
    /// `r1` must never meet as one rule. `fresh` makes the digits; None stops. Says which ids became which. Not an
    /// edit: the sync claims the new ids as never marked.
    pub fn rename_numbered(&self, fresh: &mut dyn FnMut() -> Option<String>) -> Vec<(String, String)> {
        self.write(|doc| {
            let old: Vec<String> = doc.restrictions.keys().chain(doc.unreadable.keys()).filter(|id| number_of(id).is_some()).cloned().collect();
            let mut renamed = Vec::new();
            for id in old {
                let Some(hex) = fresh() else { break };
                let new = format!("r-{hex}");
                if doc.holds(&new) {
                    continue;
                }
                if let Some(r) = doc.restrictions.remove(&id) {
                    if let Some(fields) = doc.raw.remove(&id) {
                        doc.raw.insert(new.clone(), fields);
                    }
                    doc.restrictions.insert(new.clone(), Restriction { id: new.clone(), ..r });
                } else if let Some(record) = doc.unreadable.remove(&id) {
                    doc.unreadable.insert(new.clone(), record);
                }
                renamed.push((id, new));
            }
            (!renamed.is_empty()).then_some(renamed)
        })
        .unwrap_or_default()
    }
}

/// Applies typed changes to the latest rules, preserving fields and records this build cannot interpret.
pub struct RuleRepository<'a> {
    store: &'a RestrictionStore,
}

impl RuleRepository<'_> {
    fn write<T>(&self, change: impl FnOnce(&mut Restrictions) -> Option<(Edit, T)>) -> Option<Saved<T>> {
        save_edit(&*self.store.storage, || self.store.write(change))
    }

    fn insert(&self, make_rule: impl FnOnce(&Restrictions) -> Restriction) -> Option<Saved<Restriction>> {
        self.write(|doc| {
            let rule = make_rule(doc);
            if doc.holds(&rule.id) {
                return None;
            }
            doc.insert(rule.clone());
            Some((Edit::Put(Id::new(Kind::Rule, &rule.id)), rule))
        })
    }

    pub fn add(&self, name: &str, rule: Rule, ring: Vec<LonLat>) -> Option<Saved<Restriction>> {
        if !finite(&ring) {
            return None;
        }
        self.insert(|doc| Restriction { id: self.store.fresh_id(doc), name: name.to_string(), rule, ring })
    }

    pub fn update(&self, id: &str, change: impl FnOnce(&mut Restriction)) -> Option<Saved<()>> {
        self.write(|doc| {
            let rule = doc.restrictions.get_mut(id)?;
            let before = rule.clone();
            change(rule);
            if !finite(&rule.ring) {
                return None;
            }
            let edit = if *rule == before { Edit::Unchanged } else { Edit::Put(Id::new(Kind::Rule, id)) };
            Some((edit, ()))
        })
    }

    pub fn remove(&self, id: &str) -> Option<Saved<()>> {
        self.write(|doc| {
            doc.restrictions.remove(id)?;
            Some((Edit::Remove(Id::new(Kind::Rule, id)), ()))
        })
    }

    pub fn restore(&self, rule: &Restriction) -> Option<Saved<Restriction>> {
        if !finite(&rule.ring) {
            return None;
        }
        self.insert(|doc| {
            let id = if doc.holds(&rule.id) { self.store.fresh_id(doc) } else { rule.id.clone() };
            Restriction { id, ..rule.clone() }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use cityloom_util_ports_model::ports::{MemoryStorage, test_ports};

    const RING: [LonLat; 3] = [[-73.60, 45.52], [-73.59, 45.52], [-73.59, 45.53]];

    fn store() -> (RestrictionStore, Rc<MemoryStorage>) {
        let (ports, _, storage) = test_ports();
        (RestrictionStore::new(ports.storage), storage)
    }

    fn names(s: &RestrictionStore) -> Vec<(String, String)> {
        s.all().into_iter().map(|r| (r.id, r.name)).collect()
    }

    #[test]
    fn nothing_kept_is_no_restriction_and_each_added_one_takes_the_next_id() {
        let (s, storage) = store();
        assert!(s.all().is_empty() && !s.is_future());
        let a = s.add("A", Rule::CarFree, RING.to_vec()).unwrap();
        let b = s.add("", Rule::SpeedLimit { kmh: 30 }, RING.to_vec()).unwrap();
        assert_eq!((a.id.as_str(), b.id.as_str()), ("r1", "r2"));
        assert_eq!(names(&s), [("r1".to_string(), "A".to_string()), ("r2".to_string(), String::new())]);
        let Document::Current(doc) = parse(storage.recall(RESTRICTIONS_KEY).as_deref()) else { panic!("not read back") };
        assert_eq!(doc.version, VERSION);
        assert_eq!(doc.list(), s.all(), "the document round-trips, its records given back their ids");
    }

    #[test]
    fn the_list_is_in_the_order_of_the_numbers_and_the_next_id_is_one_more_than_the_largest() {
        let mut doc = Restrictions::new();
        for id in ["r10", "r9", "r2"] {
            doc.restrictions.insert(id.into(), Restriction { id: id.into(), name: id.into(), rule: Rule::CarFree, ring: RING.to_vec() });
        }
        assert_eq!(doc.list().iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["r2", "r9", "r10"]);
        assert_eq!(doc.next_id(), "r11");
        assert_eq!(Restrictions::new().next_id(), "r1");
    }

    #[test]
    fn a_newer_version_is_neither_listed_nor_written_over() {
        let (s, storage) = store();
        let newer = r#"{"version":2,"restrictions":{}}"#;
        storage.remember(RESTRICTIONS_KEY, newer);
        assert!(s.all().is_empty() && s.is_future());
        assert_eq!(s.add("A", Rule::CarFree, RING.to_vec()), None);
        assert_eq!(storage.recall(RESTRICTIONS_KEY).as_deref(), Some(newer));
    }

    #[test]
    fn a_damaged_document_is_copied_aside_before_the_first_write_replaces_it() {
        let (s, storage) = store();
        storage.remember(RESTRICTIONS_KEY, "{not json");
        assert!(s.all().is_empty() && !s.is_future());
        assert_eq!(s.add("A", Rule::CarFree, RING.to_vec()).unwrap().id, "r1");
        assert_eq!(storage.recall(DAMAGED_KEY).as_deref(), Some("{not json"));
        assert_eq!(names(&s), [("r1".to_string(), "A".to_string())]);
        assert!(matches!(parse(Some(r#"{"version":1,"restrictions":5}"#)), Document::Damaged(_)), "an old shape is damaged too");
        assert!(matches!(parse(Some("  ")), Document::Empty));
    }

    #[test]
    fn two_tabs_each_change_only_their_own_record() {
        let (ports, ..) = test_ports();
        let (one, two) = (RestrictionStore::new(ports.storage.clone()), RestrictionStore::new(ports.storage));
        one.add("A", Rule::CarFree, RING.to_vec()).unwrap();
        two.add("B", Rule::CarFree, RING.to_vec()).unwrap();
        assert!(one.update("r1", |r| r.name = "A2".into()));
        assert_eq!(names(&two), [("r1".to_string(), "A2".to_string()), ("r2".to_string(), "B".to_string())]);
        assert!(two.remove("r1"));
        assert!(!one.update("r1", |r| r.name = "back".into()), "a change to one another tab removed is not taken");
        assert!(!one.remove("r1"));
        assert_eq!(names(&one), [("r2".to_string(), "B".to_string())]);
    }

    #[test]
    fn a_restored_restriction_keeps_its_id_unless_another_took_it() {
        let (s, _) = store();
        s.add("A", Rule::CarFree, RING.to_vec()).unwrap();
        let b = s.add("B", Rule::CarFree, RING.to_vec()).unwrap();
        assert!(s.remove("r2"));
        assert_eq!(s.restore(&b).unwrap().id, "r2", "free again");
        assert_eq!(s.restore(&b).unwrap().id, "r3", "taken now");
        assert_eq!(names(&s).len(), 3);
    }

    #[test]
    fn a_removed_id_is_not_issued_again_so_a_stale_tab_cannot_hit_another_record() {
        let (ports, ..) = test_ports();
        let (a, b) = (RestrictionStore::new(ports.storage.clone()), RestrictionStore::new(ports.storage));
        for n in 1..=5 {
            a.add(&format!("n{n}"), Rule::CarFree, RING.to_vec()).unwrap();
        }
        assert!(b.remove("r5"));
        assert_eq!(b.add("new", Rule::CarFree, RING.to_vec()).unwrap().id, "r6");
        assert!(!a.update("r5", |r| r.name = "stale".into()));
        assert!(!a.remove("r5"));
        assert_eq!(names(&a).last().unwrap(), &("r6".to_string(), "new".to_string()));
    }

    #[test]
    fn a_record_that_cannot_be_read_is_left_out_but_kept_unchanged() {
        let (s, storage) = store();
        let odd = r#"{"name":"later","ring":[[1.0,2.0]],"rule":{"kind":"school_street"}}"#;
        storage.remember(
            RESTRICTIONS_KEY,
            &format!(r#"{{"version":1,"restrictions":{{"r1":{odd},"r2":{{"name":"G","rule":{{"kind":"car_free"}},"ring":[[-73.6,45.5]]}}}}}}"#),
        );
        assert_eq!(names(&s), [("r2".to_string(), "G".to_string())]);
        assert!(!s.is_future());
        let kept = |storage: &MemoryStorage| storage.recall(RESTRICTIONS_KEY).unwrap();
        assert_eq!(s.add("N", Rule::CarFree, RING.to_vec()).unwrap().id, "r3");
        assert!(kept(&storage).contains(odd));
        assert!(s.update("r2", |r| r.name = "G2".into()));
        assert!(kept(&storage).contains(odd));
        assert!(s.remove("r3"));
        assert!(kept(&storage).contains(odd));
        assert_eq!(names(&s), [("r2".to_string(), "G2".to_string())]);
        assert_eq!(storage.recall(DAMAGED_KEY), None, "nothing was damaged");
        assert!(s.restore(&Restriction { id: "r1".into(), name: "x".into(), rule: Rule::CarFree, ring: RING.to_vec() }).unwrap().id != "r1");
        assert!(kept(&storage).contains(odd), "an unreadable record's id is taken");
    }

    #[test]
    fn a_second_damage_keeps_the_first_backup() {
        let (s, storage) = store();
        storage.remember(RESTRICTIONS_KEY, "{first");
        s.add("A", Rule::CarFree, RING.to_vec()).unwrap();
        storage.remember(RESTRICTIONS_KEY, "{second");
        s.add("B", Rule::CarFree, RING.to_vec()).unwrap();
        assert_eq!(storage.recall(DAMAGED_KEY).as_deref(), Some("{first"));
        assert_eq!(names(&s).len(), 1);
    }

    struct NoBackup(Rc<MemoryStorage>);
    impl Storage for NoBackup {
        fn recall(&self, key: &str) -> Option<String> {
            self.0.recall(key)
        }
        fn remember(&self, key: &str, value: &str) -> bool {
            key != DAMAGED_KEY && self.0.remember(key, value)
        }
        fn keys(&self) -> Vec<String> {
            self.0.keys()
        }
        fn now_ms(&self) -> u64 {
            self.0.now_ms()
        }
        fn random_hex(&self) -> Option<String> {
            self.0.random_hex()
        }
        fn identity(&self) -> usize {
            self.0.identity()
        }
    }

    #[test]
    fn a_damaged_document_that_cannot_be_backed_up_is_not_replaced() {
        let (_, _, storage) = test_ports();
        let s = RestrictionStore::new(Rc::new(NoBackup(storage.clone())));
        storage.remember(RESTRICTIONS_KEY, "{not json");
        assert_eq!(s.add("A", Rule::CarFree, RING.to_vec()), None);
        assert_eq!(storage.recall(RESTRICTIONS_KEY).as_deref(), Some("{not json"));
    }

    #[test]
    fn a_vertex_that_is_not_finite_is_not_kept() {
        let (s, _) = store();
        let bad = vec![[f64::NAN, 1.0], [2.0, 3.0], [4.0, f64::INFINITY]];
        assert_eq!(s.add("A", Rule::CarFree, bad.clone()), None);
        let a = s.add("A", Rule::CarFree, RING.to_vec()).unwrap();
        assert!(!s.update("r1", |r| r.ring = bad.clone()));
        assert_eq!(s.restore(&Restriction { id: "r9".into(), ring: bad, ..a.clone() }), None);
        assert_eq!(s.all(), [a]);
    }

    #[test]
    fn a_newer_document_is_kept_byte_for_byte_after_a_change_that_is_refused() {
        let (s, storage) = store();
        let newer = r#"{"version":2,"restrictions":{"r1":{"x":1}}}"#;
        storage.remember(RESTRICTIONS_KEY, newer);
        assert!(!s.update("r1", |r| r.name = "x".into()));
        assert!(!s.remove("r1"));
        assert_eq!(s.restore(&Restriction { id: "r7".into(), name: String::new(), rule: Rule::CarFree, ring: RING.to_vec() }), None);
        assert_eq!(storage.recall(RESTRICTIONS_KEY).as_deref(), Some(newer));
    }

    #[test]
    fn a_blocked_storage_keeps_nothing_and_says_so() {
        let (s, storage) = store();
        storage.blocked(true);
        assert_eq!(s.add("A", Rule::CarFree, RING.to_vec()), None);
        assert!(s.all().is_empty());
    }

    const MIXED: &str = r#"{"version":1,"next_id":3,"zone":{"a":1},"restrictions":{"r1":{"name":"A","rule":{"kind":"car_free"},"ring":[[-73.6,45.52],[-73.59,45.52],[-73.59,45.53]],"schedule":"weekdays"},"r2":{"name":"B","rule":{"kind":"car_free"},"ring":[[-73.6,45.52],[-73.59,45.52],[-73.59,45.53]],"tag":[1,2]}}}"#;

    fn mixed() -> (RestrictionStore, Rc<MemoryStorage>) {
        let (s, storage) = store();
        storage.remember(RESTRICTIONS_KEY, MIXED);
        (s, storage)
    }

    fn kept(storage: &MemoryStorage) -> serde_json::Value {
        serde_json::from_str(&storage.recall(RESTRICTIONS_KEY).unwrap()).unwrap()
    }

    #[test]
    fn what_this_build_does_not_know_survives_every_kind_of_write() {
        let (s, storage) = mixed();
        let start = kept(&storage);
        // add: the other records and the top level are untouched
        let c = s.add("C", Rule::CarFree, RING.to_vec()).unwrap();
        let v = kept(&storage);
        assert_eq!(
            (&v["zone"], &v["restrictions"]["r1"]["schedule"], &v["restrictions"]["r2"]["tag"]),
            (&start["zone"], &start["restrictions"]["r1"]["schedule"], &start["restrictions"]["r2"]["tag"])
        );
        // update: the changed record keeps its own unknown field, takes the new known ones
        assert!(s.update("r1", |r| r.name = "A2".into()));
        let v = kept(&storage);
        assert_eq!((v["restrictions"]["r1"]["schedule"].as_str(), v["restrictions"]["r1"]["name"].as_str()), (Some("weekdays"), Some("A2")));
        assert_eq!(v["restrictions"]["r2"], start["restrictions"]["r2"]);
        assert_eq!(v["zone"], start["zone"]);
        // remove
        assert!(s.remove(&c.id));
        assert!(s.remove("r2"));
        let v = kept(&storage);
        assert_eq!((v["restrictions"]["r1"]["schedule"].as_str(), &v["zone"]), (Some("weekdays"), &start["zone"]));
        assert!(v["restrictions"].get("r2").is_none());
        // restore
        let back = s.restore(&Restriction { id: "r2".into(), name: "B".into(), rule: Rule::CarFree, ring: RING.to_vec() }).unwrap();
        assert_eq!(back.id, "r2");
        let v = kept(&storage);
        assert_eq!((v["restrictions"]["r1"]["schedule"].as_str(), &v["zone"]), (Some("weekdays"), &start["zone"]));
    }

    #[test]
    fn a_version_that_is_not_an_integer_is_a_newer_document_and_left_alone() {
        for text in [r#"{"version":1.0,"restrictions":{}}"#, r#"{"version":"2","restrictions":{}}"#] {
            let (s, storage) = store();
            storage.remember(RESTRICTIONS_KEY, text);
            assert!(s.is_future(), "{text}");
            assert_eq!(s.add("A", Rule::CarFree, RING.to_vec()), None);
            assert_eq!(storage.recall(RESTRICTIONS_KEY).as_deref(), Some(text));
            assert_eq!(storage.recall(DAMAGED_KEY), None);
        }
    }

    #[test]
    fn the_largest_id_does_not_overflow() {
        let (s, storage) = store();
        storage.remember(RESTRICTIONS_KEY, &format!(r#"{{"version":1,"next_id":{max},"restrictions":{{"r{max}":{{"name":"x"}}}}}}"#, max = u32::MAX));
        let before = storage.recall(RESTRICTIONS_KEY);
        assert_eq!(s.add("A", Rule::CarFree, RING.to_vec()), None, "no id is left, and the one kept is not written over");
        assert_eq!(storage.recall(RESTRICTIONS_KEY), before);
    }

    #[test]
    fn what_a_newer_build_added_inside_a_rule_survives_writes_to_other_records_and_to_its_own() {
        let (s, storage) = store();
        let ring = r#"[[-73.6,45.52],[-73.59,45.52],[-73.59,45.53]]"#;
        let r1 = format!(r#"{{"name":"A","ring":{ring},"rule":{{"hours":"7-9","kind":"car_free"}}}}"#);
        let r3 = format!(r#"{{"name":"S","ring":{ring},"rule":{{"kind":"speed_limit","kmh":30,"zone":"school"}}}}"#);
        storage.remember(RESTRICTIONS_KEY, &format!(r#"{{"version":1,"next_id":4,"restrictions":{{"r1":{r1},"r3":{r3}}}}}"#));
        let rule_of = |id: &str| kept(&storage)["restrictions"][id]["rule"].clone();
        let (hours, zone) = (serde_json::json!({"hours":"7-9","kind":"car_free"}), serde_json::json!({"kind":"speed_limit","kmh":30,"zone":"school"}));
        let other = s.add("B", Rule::CarFree, RING.to_vec()).unwrap();
        assert_eq!((rule_of("r1"), rule_of("r3")), (hours.clone(), zone.clone()), "an add");
        assert!(s.update(&other.id, |r| r.name = "B2".into()));
        assert_eq!((rule_of("r1"), rule_of("r3")), (hours.clone(), zone.clone()), "a rename of another record");
        assert!(s.remove(&other.id));
        assert_eq!((rule_of("r1"), rule_of("r3")), (hours.clone(), zone.clone()), "a removal");
        assert!(s.update("r1", |r| r.name = "A2".into()));
        assert!(s.update("r3", |r| r.name = "S2".into()));
        assert_eq!((rule_of("r1"), rule_of("r3")), (hours.clone(), zone.clone()), "a rename of its own record");
        assert_eq!(kept(&storage)["restrictions"]["r1"]["name"], "A2");
        s.restore(&Restriction { id: other.id.clone(), name: "B".into(), rule: Rule::CarFree, ring: RING.to_vec() }).unwrap();
        assert_eq!((rule_of("r1"), rule_of("r3")), (hours, zone), "a restore");
        assert!(s.update("r3", |r| r.rule = Rule::SpeedLimit { kmh: 20 }));
        assert_eq!(rule_of("r3"), serde_json::json!({"kind":"speed_limit","kmh":20}), "a changed rule replaces the rule whole");
    }

    use crate::sync::model::{self as sync, Entry};

    fn marked(storage: &MemoryStorage, name: &str) -> Option<Entry> {
        sync::open(storage).unwrap().records.get(name).cloned()
    }

    #[test]
    fn a_refused_mark_is_distinct_from_a_refused_edit_or_an_unchanged_rule() {
        let (store, storage) = store();
        let edits = store.edits();
        let rule = edits.add("A", Rule::CarFree, RING.to_vec()).unwrap().value;
        let before = storage.recall(sync::SYNC_KEY);
        storage.refuse(sync::SYNC_KEY);
        assert!(!edits.update(&rule.id, |_| {}).unwrap().mark_failed);
        assert!(edits.update(&rule.id, |r| r.name = "B".into()).unwrap().mark_failed);
        assert_eq!(store.all()[0].name, "B");
        assert!(edits.remove(&rule.id).unwrap().mark_failed);
        assert!(store.all().is_empty());
        assert!(edits.restore(&rule).unwrap().mark_failed);
        assert_eq!(store.all(), [rule]);
        assert_eq!(storage.recall(sync::SYNC_KEY), before);

        storage.refuse_nothing();
        storage.refuse(RESTRICTIONS_KEY);
        assert!(edits.remove("r1").is_none());
        assert_eq!(storage.recall(sync::SYNC_KEY), before);
    }

    #[test]
    fn adding_changing_removing_and_restoring_a_rule_each_mark_it() {
        let (s, storage) = store();
        storage.set_now(1_800_000_000_000);
        let a = s.add("A", Rule::CarFree, RING.to_vec()).unwrap();
        let name = format!("rule/{}", a.id);
        assert_eq!(marked(&storage, &name).map(|e| (e.pending, e.deleted, e.edited_at)), Some((true, false, "2027-01-15T08:00:00.000Z".to_string())));
        storage.tick(1_000);
        assert!(s.update(&a.id, |r| r.name = "B".into()));
        assert_eq!(marked(&storage, &name).unwrap().edited_at, "2027-01-15T08:00:01.000Z");
        storage.tick(1_000);
        assert!(s.remove(&a.id));
        assert_eq!(marked(&storage, &name).map(|e| (e.deleted, e.edited_at)), Some((true, "2027-01-15T08:00:02.000Z".to_string())));
        storage.tick(1_000);
        let back = s.restore(&Restriction { name: "B".into(), ..a.clone() }).unwrap();
        let after = marked(&storage, &format!("rule/{}", back.id)).unwrap();
        assert_eq!((after.deleted, after.pending, after.edited_at.as_str()), (false, true, "2027-01-15T08:00:03.000Z"));
    }

    #[test]
    fn new_rules_get_random_ids_where_the_storage_has_randomness_and_sequential_ones_where_it_has_none() {
        let (s, storage) = store();
        assert_eq!(s.add("A", Rule::CarFree, RING.to_vec()).unwrap().id, "r1", "a fake without randomness keeps the old ids");
        storage.with_randomness(true);
        let (b, c) = (s.add("B", Rule::CarFree, RING.to_vec()).unwrap(), s.add("C", Rule::CarFree, RING.to_vec()).unwrap());
        assert!(b.id.starts_with("r-") && b.id.len() == 34 && b.id != c.id, "{} {}", b.id, c.id);
        assert!(crate::sync::model::valid_key(&b.id));
        assert_eq!(s.all().first().map(|r| r.id.clone()).as_deref(), Some("r1"), "the numbered rule is listed first, then the others in id order");
    }

    #[test]
    fn numbered_rules_are_renamed_once_keeping_their_fields_and_the_unreadable_ones() {
        let (s, storage) = store();
        let a = s.add("A", Rule::CarFree, RING.to_vec()).unwrap();
        let mut doc: serde_json::Value = serde_json::from_str(&storage.recall(RESTRICTIONS_KEY).unwrap()).unwrap();
        doc["restrictions"]["r1"]["from_a_newer_build"] = serde_json::json!({"x": 1});
        doc["restrictions"]["r7"] = serde_json::json!({"shape": "unknown"});
        storage.remember(RESTRICTIONS_KEY, &doc.to_string());
        let before_marks = storage.recall(sync::SYNC_KEY);
        storage.with_randomness(true);
        let renamed = s.rename_numbered(&mut || storage.random_hex());
        assert_eq!(renamed.len(), 2);
        assert!(renamed.iter().all(|(old, new)| (old == "r1" || old == "r7") && new.starts_with("r-")));
        let kept: serde_json::Value = serde_json::from_str(&storage.recall(RESTRICTIONS_KEY).unwrap()).unwrap();
        let new_a = &renamed.iter().find(|(old, _)| old == "r1").unwrap().1;
        let new_odd = &renamed.iter().find(|(old, _)| old == "r7").unwrap().1;
        assert_eq!(kept["restrictions"][new_a]["from_a_newer_build"]["x"], 1, "what a newer build added goes with the rule");
        assert_eq!(kept["restrictions"][new_a]["name"], a.name);
        assert_eq!(kept["restrictions"][new_odd]["shape"], "unknown", "a rule this build cannot read is renamed as it is");
        assert!(kept["restrictions"].get("r1").is_none() && kept["restrictions"].get("r7").is_none());
        assert_eq!(s.rename_numbered(&mut || storage.random_hex()), Vec::<(String, String)>::new(), "once");
        assert_eq!(storage.recall(sync::SYNC_KEY), before_marks, "renaming is not an edit: the sync claims the new ids as never marked");
    }

    #[test]
    fn the_raw_operations_keep_a_newer_builds_fields_and_do_not_mark() {
        let (s, storage) = store();
        let record =
            serde_json::json!({"name": "Far", "rule": {"kind": "car_free"}, "ring": [[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]], "future": {"y": [1]}});
        assert!(s.put_raw("r-abc", record.clone()));
        assert_eq!(s.raw("r-abc"), Some(record.clone()));
        assert_eq!(s.raw_ids(), ["r-abc"]);
        assert_eq!(s.all().len(), 1);
        assert!(s.put_raw("r-odd", serde_json::json!({"shape": "unknown"})));
        assert_eq!(s.raw("r-odd"), Some(serde_json::json!({"shape": "unknown"})), "a record this build cannot read is kept as it came");
        assert_eq!(s.all().len(), 1);
        assert!(s.remove_raw("r-abc"));
        assert_eq!(s.raw("r-abc"), None);
        assert_eq!(storage.recall(sync::SYNC_KEY), None, "the sync's own writes are not edits");
    }

    #[test]
    fn a_newer_or_damaged_document_is_not_usable_and_an_empty_or_current_one_is() {
        let (s, storage) = store();
        assert!(s.is_usable());
        storage.remember(RESTRICTIONS_KEY, r#"{"version":9,"restrictions":{}}"#);
        assert!(!s.is_usable());
        storage.remember(RESTRICTIONS_KEY, "{broken");
        assert!(!s.is_usable());
    }

    #[test]
    fn an_update_that_changes_nothing_is_not_an_edit_and_marks_nothing_again() {
        let (s, storage) = store();
        storage.set_now(1_800_000_000_000);
        let a = s.add("A", Rule::CarFree, RING.to_vec()).unwrap();
        storage.tick(5_000);
        assert!(s.update(&a.id, |_| {}));
        assert!(s.update(&a.id, |r| r.name = "A".into()));
        assert_eq!(marked(&storage, &format!("rule/{}", a.id)).unwrap().edited_at, "2027-01-15T08:00:00.000Z");
    }
}
