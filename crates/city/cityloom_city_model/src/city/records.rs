//! The city's records as the sync carries them (`sync::source`): the streets and the junctions of a project's edits
//! document, and the area it chose.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::city::edits::{self, ArmStreet, Document, Draft, EDITS_KEY, JUNCTIONS, JunctionRecord, STREETS, StreetRecord};
use crate::city::merge::{Design, Designs, merge, parts};
use crate::city::store::AREA_KEY;
use crate::junction::model::State;
use crate::street::model::Street;
use crate::sync::model::Parts;
use crate::sync::source::{MergedRecord, RecordSource, Shared, Versions};
use cityloom_util_design_model::scenario_terms::Say;
use cityloom_util_place_model::area::Area;

fn edits_draft(scoped: &Shared) -> Option<Draft> {
    match edits::draft(scoped.recall(EDITS_KEY).as_deref()) {
        Ok(draft) => Some(draft),
        Err(Document::Empty) => Some(Draft::new()),
        Err(_) => None,
    }
}

impl Design for Street {
    /// An edit undone leaves another number for the next piece, and a street kept before its pieces' sources has none.
    fn bare(&self) -> Street {
        Street { next_uid: 0, ..self.without_sources() }
    }
}

impl Design for State {}

fn street_designs(r: &StreetRecord) -> Designs<Street> {
    Designs { baseline: r.street.clone(), claims: r.claims.clone(), scenarios: r.scenarios.clone() }
}

fn junction_designs(r: &JunctionRecord) -> Designs<State> {
    Designs { baseline: r.state.clone(), claims: r.claims.clone(), scenarios: r.scenarios.clone() }
}

fn record<T: serde::de::DeserializeOwned>(body: &Value) -> Option<T> {
    serde_json::from_value(body.clone()).ok()
}

/// `made` as the body to keep: the version it is equal to, as that one is written (with what this build does not know of
/// it), else its own.
fn body_of<T: serde::Serialize + PartialEq>(made: &T, ours: (&T, &Value), theirs: (&T, &Value)) -> Option<Value> {
    match [theirs, ours].into_iter().find(|(r, _)| *r == made) {
        Some((_, body)) => Some(body.clone()),
        None => serde_json::to_value(made).ok(),
    }
}

/// Whether two junction records number the junction's streets alike, so that a design of one can stand in the other.
fn same_arms(a: &JunctionRecord, b: &JunctionRecord) -> bool {
    let one = |a: &ArmStreet, b: &ArmStreet| (a.key.is_some() && a.key == b.key) || !a.ways.is_disjoint(&b.ways);
    a.arm_streets.len() == b.arm_streets.len() && a.arm_streets.iter().all(|(uid, street)| b.arm_streets.get(uid).is_some_and(|other| one(street, other)))
}

fn merge_streets(v: &Versions, say: Say) -> Option<MergedRecord> {
    let (ours, theirs): (StreetRecord, StreetRecord) = (record(v.ours)?, record(v.theirs)?);
    let (d, copies) = merge(v.base, &street_designs(&ours), &street_designs(&theirs), v.ours_later, say);
    let later = if v.ours_later { &ours } else { &theirs };
    // the older stamp: a design drawn before the junctions' points moved is still to follow them (`City::apply_streets`)
    let import = ours.import.min(theirs.import);
    let made = StreetRecord { street: d.baseline, claims: d.claims, scenarios: d.scenarios, import, ..later.clone() };
    // which version the place's own facts come from is no change of a design
    let made = [&theirs, &ours].into_iter().find(|r| street_designs(r) == street_designs(&made)).cloned().unwrap_or(made);
    Some(MergedRecord { body: body_of(&made, (&ours, v.ours), (&theirs, v.theirs))?, copies, lost: false })
}

/// None where the two number the junction's streets otherwise (made from different roads): no design of one stands in the
/// other, so the later record replaces the earlier.
fn merge_junctions(v: &Versions, say: Say) -> Option<MergedRecord> {
    let (ours, theirs): (JunctionRecord, JunctionRecord) = (record(v.ours)?, record(v.theirs)?);
    if !same_arms(&ours, &theirs) {
        return None;
    }
    let (d, copies) = merge(v.base, &junction_designs(&ours), &junction_designs(&theirs), v.ours_later, say);
    let later = if v.ours_later { &ours } else { &theirs };
    // never an older stamp than either had, as `CityStore::put_junction`
    let made = JunctionRecord { state: d.baseline, claims: d.claims, scenarios: d.scenarios, import: ours.import.max(theirs.import), ..later.clone() };
    let made = if junction_designs(&made) == junction_designs(&theirs) { theirs.clone() } else { made };
    Some(MergedRecord { body: body_of(&made, (&ours, v.ours), (&theirs, v.theirs))?, copies, lost: false })
}

/// The parts of a record of `section` that can change apart from the others.
pub(super) fn parts_of(section: &str, body: &Value) -> Option<Parts> {
    if section == STREETS { record(body).map(|r| parts(&street_designs(&r))) } else { record(body).map(|r| parts(&junction_designs(&r))) }
}

/// One section of the edits document.
pub struct EditRecords {
    section: &'static str,
}

impl EditRecords {
    pub fn streets() -> EditRecords {
        EditRecords { section: STREETS }
    }

    pub fn junctions() -> EditRecords {
        EditRecords { section: JUNCTIONS }
    }
}

impl RecordSource for EditRecords {
    fn usable(&self, scoped: &Shared) -> bool {
        edits_draft(scoped).is_some()
    }

    fn read(&self, scoped: &Shared, key: &str) -> Option<Value> {
        edits_draft(scoped)?.get_raw(self.section, key).filter(|r| !edits::is_stale(r)).cloned()
    }

    fn keeps(&self, _key: &str, _body: &Value) -> bool {
        true
    }

    fn write(&self, scoped: &Shared, key: &str, body: &Value) -> bool {
        let Some(mut draft) = edits_draft(scoped) else { return false };
        // A stale record is not kept; it is done with all the same, so that it is not pulled again and again (the
        // view-model answers it with a removal before it gets here).
        if edits::is_stale(body) {
            return true;
        }
        draft.put_raw(self.section, key, body.clone()) && scoped.remember(EDITS_KEY, &draft.to_json())
    }

    fn remove(&self, scoped: &Shared, key: &str) -> bool {
        let Some(mut draft) = edits_draft(scoped) else { return false };
        if draft.get_raw(self.section, key).is_none() {
            return true;
        }
        draft.remove_raw(self.section, key);
        scoped.remember(EDITS_KEY, &draft.to_json())
    }

    fn stale_body(&self, body: &Value) -> bool {
        edits::is_stale(body)
    }

    fn parts(&self, body: &Value) -> Option<Parts> {
        parts_of(self.section, body)
    }

    fn merge(&self, versions: &Versions, say: Say) -> Option<MergedRecord> {
        if self.section == STREETS { merge_streets(versions, say) } else { merge_junctions(versions, say) }
    }

    fn stale_keys(&self, scoped: &Shared) -> BTreeSet<String> {
        // a project with no document, or one that cannot be read, holds no stale record
        let Some(draft) = scoped.recall(EDITS_KEY).and_then(|text| edits::draft(Some(&text)).ok()) else {
            return BTreeSet::new();
        };
        let mut keys = draft.raw_keys(self.section);
        keys.retain(|key| draft.get_raw(self.section, key).is_some_and(edits::is_stale));
        keys.into_iter().collect()
    }
}

/// The area a project chose, one to a project.
pub struct AreaRecords;

impl RecordSource for AreaRecords {
    fn usable(&self, _scoped: &Shared) -> bool {
        true
    }

    fn read(&self, scoped: &Shared, _key: &str) -> Option<Value> {
        scoped.recall(AREA_KEY).filter(|q| Area::from_query(q).is_some()).map(|query| json!({ "query": query }))
    }

    fn keeps(&self, _key: &str, _body: &Value) -> bool {
        true
    }

    fn write(&self, scoped: &Shared, _key: &str, body: &Value) -> bool {
        match body.get("query").and_then(Value::as_str) {
            Some(query) if Area::from_query(query).is_some() => scoped.remember(AREA_KEY, query),
            _ => false,
        }
    }

    /// The chosen area is never removed.
    fn remove(&self, _scoped: &Shared, _key: &str) -> bool {
        true
    }

    fn stale_body(&self, _body: &Value) -> bool {
        false
    }

    fn stale_keys(&self, _scoped: &Shared) -> BTreeSet<String> {
        BTreeSet::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::store::CityStore;
    use cityloom_util_ports_model::ports::MemoryStorage;
    use std::rc::Rc;

    fn say(said: &cityloom_util_text_model::said::Said) -> String {
        said.key.to_string()
    }

    /// The record of street 1, its first piece `mm` narrower, and `more` done to it.
    fn street(mm: i32, more: impl FnOnce(&mut Street)) -> Value {
        let store = CityStore::sample(Rc::new(MemoryStorage::default()));
        let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
        s.segments[0].width_mm -= mm;
        s.segments[1].width_mm += mm;
        more(&mut s);
        assert!(store.write_street(1, s));
        serde_json::to_value(store.open().street_record(1).unwrap().1).unwrap()
    }

    fn merged(base: &Value, ours: &Value, theirs: &Value) -> MergedRecord {
        let records = EditRecords::streets();
        let base = records.parts(base);
        records.merge(&Versions { base: base.as_ref(), ours, theirs, ours_later: true }, &say).unwrap()
    }

    #[test]
    fn a_street_an_undo_left_as_it_was_is_no_change_of_it() {
        let base = street(100, |_| {});
        let undone = street(100, |s| s.next_uid += 3);
        let theirs = street(200, |_| {});
        let m = merged(&base, &undone, &theirs);
        assert_eq!((m.body, m.copies), (theirs, vec![]), "only the number the next piece would take differs");
    }

    #[test]
    fn a_record_the_merge_leaves_as_one_side_is_that_sides_as_written() {
        let (base, ours) = (street(100, |_| {}), street(200, |_| {}));
        let mut theirs = base.clone();
        theirs["from_a_newer_build"] = json!(true);
        assert_eq!(merged(&base, &ours, &theirs).body, ours);
        assert_eq!(merged(&base, &base, &theirs).body, theirs);
    }

    #[test]
    fn a_design_drawn_on_older_roads_keeps_their_stamp_in_a_merge() {
        let stamped = |mm: i32, import: u32| {
            let mut r = street(mm, |_| {});
            r["import"] = json!(import);
            r
        };
        let (base, ours, theirs) = (stamped(100, 17), stamped(200, 18), stamped(300, 17));
        assert_eq!(merged(&base, &ours, &theirs).body["import"], json!(17), "it holds both designs");
        assert_eq!(merged(&base, &ours, &base).body, ours, "only ours: as it was written");
    }

    #[test]
    fn junctions_that_number_their_streets_otherwise_are_not_merged() {
        let store = CityStore::sample(Rc::new(MemoryStorage::default()));
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let record = |mm: i32| {
            let mut editor = store.open().junction_editor(node, 0).unwrap();
            let arm = editor.snapshot().arms[0].uid;
            assert!(editor.set_corner(arm, mm));
            assert!(store.write_junction(node, editor.snapshot()));
            serde_json::to_value(store.open().junction_record(node).unwrap().1).unwrap()
        };
        let (ours, mut theirs) = (record(5_000), record(6_000));
        let merge = |theirs: &Value| EditRecords::junctions().merge(&Versions { base: None, ours: &ours, theirs, ours_later: true }, &say);
        assert!(merge(&theirs).is_some());
        let arms = theirs["arm_streets"].as_object_mut().unwrap();
        let uids: Vec<String> = arms.keys().cloned().collect();
        let (one, other) = (arms[&uids[0]].clone(), arms[&uids[1]].clone());
        arms.insert(uids[0].clone(), other);
        arms.insert(uids[1].clone(), one);
        assert!(merge(&theirs).is_none());
    }
}
