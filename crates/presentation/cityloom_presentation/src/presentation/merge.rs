//! Two versions of a project's presentation, changed apart on two devices, made one. Steps are matched by their place,
//! and each field of the presentation or of a step is taken from the side that changed it, so that steps added, words
//! written and photos put in on either device are kept. What each changed is told from the version both started from,
//! of which only marks are kept (`parts`). A field both rewrote has one value: the later stands, and `Merged::lost`
//! says so. It works on the document as written, so that what a newer build added merges too.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use crate::sync::model::Parts;
use crate::sync::source::mark_of;

type Fields = Map<String, Value>;

/// The part that holds the places in order. It is kept whole, not as a mark, so that one side's new order is told apart
/// from a step the other added.
const ORDER: &str = "order";

pub struct Merged {
    pub document: Value,
    /// Whether a change of one version gave way to the other's.
    pub lost: bool,
}

/// The steps of `document`, each with its place. None where one place has two, which no edit makes: they cannot be told
/// apart.
fn steps(document: &Value) -> Option<Vec<(&str, &Fields)>> {
    let steps: Vec<(&str, &Fields)> = document["steps"].as_array()?.iter().map(|s| Some((s["place"].as_str()?, s.as_object()?))).collect::<Option<_>>()?;
    let places: BTreeSet<&str> = steps.iter().map(|(place, _)| *place).collect();
    (places.len() == steps.len()).then_some(steps)
}

fn photos(step: &Fields) -> Vec<&str> {
    step.get("photos").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect()
}

/// The fields a presentation or a step has beside those merged in their own way.
fn plain(name: &str) -> bool {
    !matches!(name, "version" | "steps" | "place" | "photos")
}

fn document_part(name: &str) -> String {
    format!("doc/{name}")
}

fn step_part(place: &str, name: &str) -> String {
    format!("step/{place}/{name}")
}

fn photo_part(place: &str, id: &str) -> String {
    step_part(place, &format!("photos/{id}"))
}

fn step_parts(place: &str, step: &Fields) -> Parts {
    let fields = step.iter().filter(|(name, _)| plain(name)).map(|(name, value)| (step_part(place, name), mark_of(value)));
    fields.chain(photos(step).into_iter().map(|id| (photo_part(place, id), mark_of(&id)))).collect()
}

/// A mark of each part of `document` that can change apart from the others.
pub fn parts(document: &Value) -> Option<Parts> {
    let steps = steps(document)?;
    let mut parts: Parts = document.as_object()?.iter().filter(|(name, _)| plain(name)).map(|(name, value)| (document_part(name), mark_of(value))).collect();
    parts.insert(ORDER.into(), json!(steps.iter().map(|(place, _)| place).collect::<Vec<_>>()).to_string());
    steps.iter().for_each(|(place, step)| parts.extend(step_parts(place, step)));
    Some(parts)
}

struct Merge<'a> {
    base: &'a Parts,
    ours_later: bool,
    lost: bool,
}

impl Merge<'_> {
    /// Ours or theirs, where both changed the same thing.
    fn later<T>(&mut self, ours: T, theirs: T) -> T {
        self.lost = true;
        if self.ours_later { ours } else { theirs }
    }

    fn field(&mut self, part: &str, ours: &Value, theirs: &Value) -> Value {
        let was = self.base.get(part);
        let empty = |value: &Value| matches!(value, Value::Null) || value.as_str() == Some("");
        if ours == theirs || was == Some(&mark_of(ours)) {
            theirs.clone()
        } else if was == Some(&mark_of(theirs)) {
            ours.clone()
        } else if empty(ours) {
            // what was written is kept over what was cleared, or never filled in
            theirs.clone()
        } else if empty(theirs) {
            ours.clone()
        } else {
            self.later(ours, theirs).clone()
        }
    }

    fn fields(&mut self, part: &dyn Fn(&str) -> String, ours: &Fields, theirs: &Fields) -> Fields {
        let names: BTreeSet<&String> = ours.keys().chain(theirs.keys()).filter(|name| plain(name)).collect();
        let of = |fields: &Fields, name: &str| fields.get(name).cloned().unwrap_or_default();
        names.into_iter().map(|name| (name.clone(), self.field(&part(name), &of(ours, name), &of(theirs, name)))).collect()
    }

    /// The photos of both, but for one the version both started from had and a side took out.
    fn photos(&self, place: &str, ours: &Fields, theirs: &Fields) -> Vec<Value> {
        let (ours, theirs) = (photos(ours), photos(theirs));
        let had = |id: &str| self.base.contains_key(&photo_part(place, id));
        let of_theirs = theirs.iter().filter(|id| ours.contains(id) || !had(id));
        of_theirs.chain(ours.iter().filter(|id| !theirs.contains(id) && !had(id))).map(|id| json!(id)).collect()
    }

    fn step(&mut self, place: &str, ours: &Fields, theirs: &Fields) -> Value {
        let mut step = self.fields(&|name| step_part(place, name), ours, theirs);
        step.insert("place".into(), json!(place));
        step.insert("photos".into(), self.photos(place, ours, theirs).into());
        Value::Object(step)
    }

    /// Whether a step the other version does not have was removed there: the version both started from had it, and
    /// nothing of it was changed here since (a change is kept over a removal).
    fn removed(&self, place: &str, step: &Fields) -> bool {
        let prefix = step_part(place, "");
        let was: Parts = self.base.iter().filter(|(part, _)| part.starts_with(&prefix)).map(|(part, mark)| (part.clone(), mark.clone())).collect();
        was == step_parts(place, step)
    }

    /// The places `kept`, in the order of the side that moved some, each step only the other side has after the one it
    /// follows there.
    fn order<'s>(&mut self, ours: Vec<&'s str>, theirs: Vec<&'s str>, kept: &BTreeMap<&str, Value>) -> Vec<&'s str> {
        let was: Option<Vec<String>> = self.base.get(ORDER).and_then(|order| serde_json::from_str(order).ok());
        let common = |places: &[&'s str]| -> Vec<&'s str> { places.iter().copied().filter(|p| ours.contains(p) && theirs.contains(p)).collect() };
        // whether a side has the steps that all three hold in the order they were
        let moved = |places: &[&str]| {
            was.as_ref().is_none_or(|was| {
                let held_by_all = |p: &str| ours.contains(&p) && theirs.contains(&p) && was.iter().any(|w| w == p);
                !places.iter().copied().filter(|p| held_by_all(p)).eq(was.iter().map(String::as_str).filter(|p| held_by_all(p)))
            })
        };
        let ours_leads = common(&ours) != common(&theirs) && moved(&ours) && (!moved(&theirs) || self.later(true, false));
        let (lead, other) = if ours_leads { (ours, theirs) } else { (theirs, ours) };
        let mut order: Vec<&str> = lead.iter().copied().filter(|p| kept.contains_key(p)).collect();
        for (i, place) in other.iter().enumerate().filter(|(_, p)| kept.contains_key(*p) && !lead.contains(p)) {
            let mut at = other[..i].iter().rev().find_map(|before| order.iter().position(|p| p == before)).map_or(0, |at| at + 1);
            // after what the leading side added there
            while order.get(at).is_some_and(|p| !other.contains(p)) {
                at += 1;
            }
            order.insert(at, place);
        }
        order
    }

    /// The steps of both, each made one with the other side's of its place, but for those a side removed.
    fn steps(&mut self, ours: &[(&str, &Fields)], theirs: &[(&str, &Fields)]) -> Vec<Value> {
        let (our_step, their_step): (BTreeMap<&str, &Fields>, BTreeMap<&str, &Fields>) = (ours.iter().copied().collect(), theirs.iter().copied().collect());
        let mut kept: BTreeMap<&str, Value> = BTreeMap::new();
        for place in our_step.keys().chain(their_step.keys()).copied().collect::<BTreeSet<_>>() {
            match (our_step.get(place), their_step.get(place)) {
                (Some(o), Some(t)) => drop(kept.insert(place, self.step(place, o, t))),
                (Some(step), None) | (None, Some(step)) if !self.removed(place, step) => drop(kept.insert(place, Value::Object((*step).clone()))),
                _ => {}
            }
        }
        let order = self.order(ours.iter().map(|(place, _)| *place).collect(), theirs.iter().map(|(place, _)| *place).collect(), &kept);
        order.into_iter().filter_map(|place| kept.remove(place)).collect()
    }
}

/// `ours` and `theirs`, documents as this build writes them, made one. `base`: the parts of the version both started
/// from; where it is not known, whatever differs is taken as changed on both sides and every step is kept. None where
/// one of them holds a place twice. The result may hold more steps or photos than a person may add: none is dropped.
pub fn merge(base: Option<&Parts>, ours: &Value, theirs: &Value, ours_later: bool) -> Option<Merged> {
    let unknown = Parts::new();
    let mut merge = Merge { base: base.unwrap_or(&unknown), ours_later, lost: false };
    let steps = merge.steps(&steps(ours)?, &steps(theirs)?);
    let mut document = merge.fields(&document_part, ours.as_object()?, theirs.as_object()?);
    document.insert("version".into(), theirs["version"].clone());
    document.insert("steps".into(), steps.into());
    Some(Merged { document: Value::Object(document), lost: merge.lost })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(place: &str, line: &str, photos: &[&str]) -> Value {
        json!({ "place": place, "title": "", "line": line, "photos": photos })
    }

    fn talk(title: &str, steps: &[Value]) -> Value {
        json!({ "version": 1, "title": title, "after": null, "steps": steps })
    }

    /// Steps with no words, at `places`.
    fn at(places: &[&str]) -> Value {
        talk("T", &places.iter().map(|p| step(p, "", &[])).collect::<Vec<_>>())
    }

    fn places(document: &Value) -> Vec<&str> {
        steps(document).unwrap().into_iter().map(|(place, _)| place).collect()
    }

    /// Ours, the later, merged with theirs.
    fn merged(base: Option<&Value>, ours: &Value, theirs: &Value) -> (Value, bool) {
        let base = base.map(|b| parts(b).unwrap());
        let m = merge(base.as_ref(), ours, theirs, true).unwrap();
        (m.document, m.lost)
    }

    #[test]
    fn what_only_one_side_changed_is_taken_from_it() {
        let base = talk("T", &[step("a", "", &[]), step("b", "", &[])]);
        let ours = talk("T", &[step("a", "Ours", &[]), step("b", "", &[])]);
        let theirs = talk("Theirs", &[step("a", "", &[]), step("b", "Theirs", &[])]);
        assert_eq!(merged(Some(&base), &ours, &theirs), (talk("Theirs", &[step("a", "Ours", &[]), step("b", "Theirs", &[])]), false));
    }

    #[test]
    fn two_fields_of_one_step_changed_apart_are_both_kept() {
        let base = at(&["a"]);
        let mut ours = base.clone();
        ours["steps"][0]["title"] = json!("Ours");
        let (d, lost) = merged(Some(&base), &ours, &talk("T", &[step("a", "Theirs", &[])]));
        assert_eq!((&d["steps"][0]["title"], &d["steps"][0]["line"], lost), (&json!("Ours"), &json!("Theirs"), false));
    }

    #[test]
    fn a_field_both_rewrote_is_the_later_one_and_is_told() {
        let (ours, theirs) = (talk("Ours", &[]), talk("Theirs", &[]));
        let base = parts(&talk("T", &[])).unwrap();
        for (ours_later, stands) in [(true, &ours), (false, &theirs)] {
            let m = merge(Some(&base), &ours, &theirs, ours_later).unwrap();
            assert_eq!((&m.document, m.lost), (stands, true));
        }
    }

    #[test]
    fn what_was_written_is_kept_over_what_was_cleared() {
        let base = talk("T", &[]);
        for (ours, theirs) in [("", "Written"), ("Written", "")] {
            assert_eq!(merged(Some(&base), &talk(ours, &[]), &talk(theirs, &[])), (talk("Written", &[]), false));
            assert_eq!(merged(None, &talk(ours, &[]), &talk(theirs, &[])), (talk("Written", &[]), false));
        }
    }

    #[test]
    fn a_removed_step_goes_unless_it_was_changed_on_the_other_side() {
        let base = at(&["a", "b"]);
        assert_eq!(merged(Some(&base), &at(&["b"]), &base), (at(&["b"]), false));
        assert_eq!(merged(Some(&base), &base, &at(&["b"])), (at(&["b"]), false));
        for changed in [step("a", "Changed", &[]), step("a", "", &["p"])] {
            let changed = talk("T", &[changed, step("b", "", &[])]);
            assert_eq!(merged(Some(&base), &at(&["b"]), &changed), (changed.clone(), false));
        }
    }

    #[test]
    fn a_step_whose_photo_was_taken_out_is_changed() {
        let base = talk("T", &[step("a", "", &["p"])]);
        assert_eq!(merged(Some(&base), &at(&["a"]), &at(&[])).0, at(&["a"]));
    }

    #[test]
    fn where_the_start_is_not_known_every_step_and_photo_is_kept() {
        let (d, _) = merged(None, &talk("T", &[step("a", "", &["p"]), step("b", "", &[])]), &talk("T", &[step("a", "", &["q"]), step("c", "", &[])]));
        assert_eq!((places(&d), &d["steps"][0]["photos"]), (vec!["a", "c", "b"], &json!(["q", "p"])));
    }

    #[test]
    fn photos_put_in_apart_are_both_kept_and_one_taken_out_goes() {
        let of = |photos: &[&str]| talk("T", &[step("a", "", photos)]);
        assert_eq!(merged(Some(&of(&["x", "y"])), &of(&["x", "ours"]), &of(&["x", "y", "theirs"])), (of(&["x", "theirs", "ours"]), false));
    }

    #[test]
    fn steps_moved_on_one_side_keep_their_order_and_take_the_other_sides_new_step() {
        let base = at(&["a", "b", "c"]);
        let (moved, added) = (at(&["c", "a", "b"]), at(&["a", "new", "b", "c"]));
        assert_eq!(merged(Some(&base), &moved, &added), (at(&["c", "a", "new", "b"]), false));
        assert_eq!(merged(Some(&base), &added, &moved), (at(&["c", "a", "new", "b"]), false));
    }

    #[test]
    fn steps_moved_on_both_sides_take_the_later_order_and_it_is_told() {
        let (base, ours, theirs) = (at(&["a", "b", "c"]), at(&["c", "a", "b"]), at(&["b", "a", "c"]));
        assert_eq!(merged(Some(&base), &ours, &theirs), (ours.clone(), true));
        assert_eq!(merged(Some(&base), &ours, &ours), (ours.clone(), false), "one move made on both sides");
    }

    #[test]
    fn steps_moved_on_one_side_keep_their_order_when_the_other_removed_one() {
        let (base, moved, removed) = (at(&["a", "b", "c"]), at(&["c", "b", "a"]), at(&["a", "c"]));
        assert_eq!(merged(Some(&base), &moved, &removed), (at(&["c", "a"]), false));
        assert_eq!(merged(Some(&base), &removed, &moved), (at(&["c", "a"]), false));
        assert_eq!(merged(Some(&base), &removed, &removed), (removed.clone(), false), "removed on both sides");
    }

    #[test]
    fn one_place_added_on_both_sides_is_one_step_with_the_later_words_and_it_is_told() {
        let added = |line: &str| talk("T", &[step("a", "", &[]), step("new", line, &[])]);
        assert_eq!(merged(Some(&at(&["a"])), &added("Ours"), &added("Theirs")), (added("Ours"), true));
    }

    #[test]
    fn where_the_start_is_not_known_what_gives_way_is_told() {
        assert_eq!(merged(None, &talk("Ours", &[]), &talk("Theirs", &[])), (talk("Ours", &[]), true));
        assert_eq!(merged(None, &at(&["a", "b"]), &at(&["b", "a"])), (at(&["a", "b"]), true));
    }

    #[test]
    fn a_new_first_step_stays_first() {
        assert_eq!(places(&merged(Some(&at(&["a"])), &at(&["new", "a"]), &at(&["a", "b"])).0), ["new", "a", "b"]);
    }

    #[test]
    fn a_field_a_newer_build_added_merges_too() {
        let base = at(&["a"]);
        let (mut ours, theirs) = (base.clone(), talk("Theirs", &[step("a", "", &[])]));
        ours["tempo"] = json!(3);
        ours["steps"][0]["tempo"] = json!(4);
        let (d, lost) = merged(Some(&base), &ours, &theirs);
        assert_eq!((&d["title"], &d["tempo"], &d["steps"][0]["tempo"], lost), (&json!("Theirs"), &json!(3), &json!(4), false));
    }

    #[test]
    fn a_place_held_twice_is_not_merged() {
        assert!(parts(&at(&["a", "a"])).is_none() && merge(None, &at(&["a", "a"]), &at(&["a"]), true).is_none());
    }
}
