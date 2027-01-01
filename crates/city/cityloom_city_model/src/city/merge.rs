//! Two versions of one place, changed apart on two devices, made one: what only one of them changed is taken from it,
//! and where both changed a design the later version stands and the other is kept as a scenario, so that no design is
//! lost. What each changed is told from the version both started from, of which only marks are kept (`parts`).

use serde::Serialize;

use crate::city::scenario::{Scenario, Scenarios};
use crate::sync::model::Parts;
use cityloom_util_design_model::claims::Choice;
use cityloom_util_design_model::scenario_terms::Say;

/// A design the merge can compare.
pub trait Design: Serialize + PartialEq + Clone {
    /// The design without what may differ between two records of one design.
    fn bare(&self) -> Self {
        self.clone()
    }
}

/// A place's designs, as a street's or a junction's record keeps them.
#[derive(Clone, Debug, PartialEq)]
pub struct Designs<T> {
    pub baseline: T,
    pub claims: Option<Choice>,
    pub scenarios: Scenarios<T>,
}

/// A short mark of a value as it is written: two values with one mark are taken for the same (FNV-1a, 64 bits, which is
/// written here because the marks are kept, and the standard library's hash may change).
fn mark(value: &impl Serialize) -> String {
    let text = serde_json::to_string(value).unwrap_or_default();
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// The name of a part of scenario `id`, or of the baseline.
fn part(id: Option<u32>, what: &str) -> String {
    id.map_or_else(|| what.to_string(), |id| format!("{id}.{what}"))
}

/// A mark of each part of `designs` that can change apart from the others.
pub fn parts<T: Design>(designs: &Designs<T>) -> Parts {
    let mut parts = Parts::from([(part(None, "design"), mark(&designs.baseline.bare())), (part(None, "claims"), mark(&designs.claims))]);
    for s in designs.scenarios.iter() {
        parts.insert(part(Some(s.id), "name"), mark(&s.name));
        parts.insert(part(Some(s.id), "design"), mark(&s.design.bare()));
        parts.insert(part(Some(s.id), "claims"), mark(&s.claims));
    }
    parts
}

/// Which version a part is taken from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Ours,
    Theirs,
    /// Both changed it, or it is not known which did.
    Clash,
}

struct Merge<'a> {
    base: Option<&'a Parts>,
    ours_later: bool,
}

impl Merge<'_> {
    fn pick<V: Serialize + PartialEq>(&self, key: &str, ours: &V, theirs: &V) -> Pick {
        if ours == theirs {
            return Pick::Theirs;
        }
        match self.base.and_then(|base| base.get(key)) {
            Some(was) if *was == mark(theirs) => Pick::Ours,
            Some(was) if *was == mark(ours) => Pick::Theirs,
            _ => Pick::Clash,
        }
    }

    fn is_ours(&self, pick: Pick) -> bool {
        pick == Pick::Ours || (pick == Pick::Clash && self.ours_later)
    }

    /// The design and the claims of the baseline or of scenario `id`, and those of the version that lost where both
    /// changed them.
    #[allow(clippy::type_complexity)]
    fn design<T: Design>(
        &self,
        id: Option<u32>,
        ours: (&T, &Option<Choice>),
        theirs: (&T, &Option<Choice>),
    ) -> ((T, Option<Choice>), Option<(T, Option<Choice>)>) {
        let owned = |(design, claims): (&T, &Option<Choice>)| (design.clone(), claims.clone());
        let design = self.pick(&part(id, "design"), &ours.0.bare(), &theirs.0.bare());
        let claims = self.pick(&part(id, "claims"), ours.1, theirs.1);
        if design == Pick::Clash {
            let (stands, lost) = if self.ours_later { (ours, theirs) } else { (theirs, ours) };
            return (owned(stands), Some(owned(lost)));
        }
        let from = |pick| if self.is_ours(pick) { ours } else { theirs };
        let lost = (claims == Pick::Clash).then(|| owned(if self.ours_later { theirs } else { ours }));
        ((from(design).0.clone(), from(claims).1.clone()), lost)
    }

    /// Whether `s`, which the other version does not have, was deleted there: the version both started from had it, and
    /// it was not changed here since (a change is kept over a deletion).
    fn deleted<T: Design>(&self, s: &Scenario<T>) -> bool {
        let was = |what: &str| self.base.and_then(|base| base.get(&part(Some(s.id), what)));
        was("name") == Some(&mark(&s.name)) && was("design") == Some(&mark(&s.design.bare())) && was("claims") == Some(&mark(&s.claims))
    }

    /// Whether two scenarios of one number are one scenario: the version both started from had it, or they have one name.
    /// Its name says so and not its design, which two made apart from one baseline share.
    fn is_one<T>(&self, ours: &Scenario<T>, theirs: &Scenario<T>) -> bool {
        self.base.is_some_and(|base| base.contains_key(&part(Some(ours.id), "name"))) || ours.name.to_lowercase() == theirs.name.to_lowercase()
    }
}

/// `ours` and `theirs` made one, and the name of the scenario that keeps each replaced version, where one had to be
/// kept. `base`: the parts of the version both started from; unknown, whatever differs is taken as changed on both
/// sides. `ours_later`: which one stands then. `say` words the name of a replaced version.
pub fn merge<T: Design>(base: Option<&Parts>, ours: &Designs<T>, theirs: &Designs<T>, ours_later: bool, say: Say) -> (Designs<T>, Vec<String>) {
    let merge = Merge { base, ours_later };
    let mut lost: Vec<(Option<String>, (T, Option<Choice>))> = Vec::new();
    let ((baseline, claims), replaced) = merge.design(None, (&ours.baseline, &ours.claims), (&theirs.baseline, &theirs.claims));
    lost.extend(replaced.map(|r| (None, r)));

    let mut kept: Vec<Scenario<T>> = Vec::new();
    let mut added: Vec<&Scenario<T>> = Vec::new();
    for t in theirs.scenarios.iter() {
        match ours.scenarios.get(t.id) {
            Some(o) if merge.is_one(o, t) => {
                let ((design, claims), replaced) = merge.design(Some(t.id), (&o.design, &o.claims), (&t.design, &t.claims));
                let named = if merge.is_ours(merge.pick(&part(Some(t.id), "name"), &o.name, &t.name)) { o } else { t };
                lost.extend(replaced.map(|r| (Some(named.name.clone()), r)));
                kept.push(Scenario { id: t.id, name: named.name.clone(), design, claims });
            }
            Some(o) => {
                // two scenarios made apart under one number: theirs keeps it
                kept.push(t.clone());
                added.push(o);
            }
            None if merge.deleted(t) => {}
            None => kept.push(t.clone()),
        }
    }
    added.extend(ours.scenarios.iter().filter(|o| theirs.scenarios.get(o.id).is_none() && !merge.deleted(o)));
    let mut scenarios = Scenarios::default();
    kept.into_iter().chain(added.into_iter().cloned()).for_each(|s| scenarios.take(s, say));
    let mut copies = Vec::new();
    for (of, (design, claims)) in lost {
        let name = scenarios.keep_replaced(of.as_deref(), design, claims, say);
        // one version may have been the design of several
        if !copies.contains(&name) {
            copies.push(name);
        }
    }
    (Designs { baseline, claims, scenarios }, copies)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_util_design_model::claims::{Chosen, ClaimKey, ClaimKind};
    use cityloom_util_text_model::said::{Arg, Said};

    impl Design for i32 {}

    fn say(said: &Said) -> String {
        said.args.iter().find_map(|(_, a)| if let Arg::Text(t) = a { Some(format!("{t} (old)")) } else { None }).unwrap_or_else(|| "old".into())
    }

    /// A place of one number for each design: the baseline, then its scenarios by name.
    fn place(baseline: i32, scenarios: &[(&str, i32)]) -> Designs<i32> {
        let mut kept = Scenarios::default();
        for (name, design) in scenarios {
            kept.create(name, *design).unwrap();
        }
        Designs { baseline, claims: None, scenarios: kept }
    }

    fn seen(d: &Designs<i32>) -> (i32, Vec<(u32, &str, i32)>) {
        (d.baseline, d.scenarios.iter().map(|s| (s.id, s.name.as_str(), s.design)).collect())
    }

    /// Merges both ways round, which must come to the same designs, and gives it with ours the later.
    fn merged(base: Option<&Designs<i32>>, ours: &Designs<i32>, theirs: &Designs<i32>) -> (Designs<i32>, Vec<String>) {
        let base = base.map(parts);
        let (a, copy) = merge(base.as_ref(), ours, theirs, true, &say);
        let (b, _) = merge(base.as_ref(), theirs, ours, false, &say);
        let designs = |d: &Designs<i32>| {
            let mut all: Vec<(String, i32)> = d.scenarios.iter().map(|s| (s.name.clone(), s.design)).collect();
            all.sort();
            (d.baseline, all)
        };
        assert_eq!(designs(&a), designs(&b), "whichever device merges");
        (a, copy)
    }

    #[test]
    fn what_only_one_side_changed_is_taken_from_it() {
        let base = place(1, &[("A", 10), ("B", 20)]);
        let (d, copy) = merged(Some(&base), &place(2, &[("A", 10), ("B", 21)]), &place(1, &[("A", 11), ("B", 20)]));
        assert_eq!((seen(&d), copy), ((2, vec![(1, "A", 11), (2, "B", 21)]), vec![]));
    }

    #[test]
    fn a_design_both_changed_keeps_the_later_and_the_other_as_a_scenario() {
        let base = place(1, &[("A", 10)]);
        let (d, copy) = merged(Some(&base), &place(2, &[("A", 12)]), &place(3, &[("A", 13)]));
        assert_eq!((seen(&d), copy), ((2, vec![(1, "A", 12), (2, "old", 3), (3, "A (old)", 13)]), vec!["old".to_string(), "A (old)".to_string()]));
    }

    #[test]
    fn one_change_made_on_both_sides_is_no_clash() {
        let same = place(2, &[("A", 12)]);
        assert_eq!(merged(Some(&place(1, &[("A", 10)])), &same, &same), (same.clone(), vec![]));
        assert_eq!(merged(None, &same, &same), (same.clone(), vec![]));
    }

    #[test]
    fn where_the_start_is_not_known_nothing_that_differs_is_dropped() {
        let (d, copy) = merged(None, &place(2, &[("A", 10)]), &place(3, &[]));
        assert_eq!((seen(&d), copy), ((2, vec![(1, "A", 10), (2, "old", 3)]), vec!["old".to_string()]));
    }

    #[test]
    fn scenarios_made_apart_under_one_number_are_both_kept() {
        let (d, copy) = merge(Some(&parts(&place(1, &[]))), &place(1, &[("Ours", 5)]), &place(1, &[("Theirs", 6)]), true, &say);
        assert_eq!((seen(&d), copy), ((1, vec![(1, "Theirs", 6), (2, "Ours", 5)]), vec![]));
    }

    #[test]
    fn a_deletion_stands_unless_the_scenario_was_changed_on_the_other_side() {
        let base = place(1, &[("A", 10), ("B", 20)]);
        let mut without_a = base.clone();
        without_a.scenarios.delete(1).unwrap();
        assert_eq!(seen(&merged(Some(&base), &base, &without_a).0).1, [(2, "B", 20)]);
        let mut changed = base.clone();
        changed.scenarios.set_design(1, 11).unwrap();
        let both = merged(Some(&base), &changed, &without_a).0;
        assert_eq!(both.scenarios.get(1).map(|s| s.design), Some(11), "the change is kept over the deletion");
    }

    #[test]
    fn a_rename_and_an_edit_of_one_scenario_are_both_kept() {
        let base = place(1, &[("A", 10)]);
        let mut renamed = base.clone();
        renamed.scenarios.rename(1, "Z").unwrap();
        let (d, copy) = merged(Some(&base), &renamed, &place(1, &[("A", 11)]));
        assert_eq!((seen(&d), copy), ((1, vec![(1, "Z", 11)]), vec![]));
    }

    #[test]
    fn two_scenarios_never_end_with_one_name() {
        let base = place(1, &[("A", 10), ("B", 20)]);
        let (mut ours, mut theirs) = (base.clone(), base.clone());
        ours.scenarios.rename(1, "Q").unwrap();
        theirs.scenarios.rename(2, "q").unwrap();
        let (d, _) = merge(Some(&parts(&base)), &ours, &theirs, true, &say);
        assert_eq!(seen(&d).1, [(1, "Q", 10), (2, "q (old)", 20)]);
    }

    #[test]
    fn claims_chosen_on_one_side_go_with_a_design_changed_on_the_other() {
        let base = place(1, &[]);
        let ours = Designs { claims: Some(Choice::default()), ..base.clone() };
        let (d, copy) = merge(Some(&parts(&base)), &ours, &place(2, &[]), false, &say);
        assert_eq!((d.baseline, d.claims.is_some(), copy), (2, true, vec![]));
    }

    #[test]
    fn claims_changed_on_both_sides_leave_the_design_only_one_changed() {
        let base = place(1, &[]);
        let ours = Designs { claims: Some(Choice::default()), ..base.clone() };
        let note = Chosen { key: ClaimKey::of(ClaimKind::Walking), note: "Theirs".into() };
        let theirs = Designs { claims: Some(Choice { chosen: vec![note], transit: None }), ..place(2, &[]) };
        let (d, _) = merge(Some(&parts(&base)), &ours, &theirs, true, &say);
        assert_eq!((d.baseline, &d.claims), (2, &ours.claims), "their design, and the later choice");
        assert_eq!(
            d.scenarios.iter().map(|s| (s.design, s.claims.clone())).collect::<Vec<_>>(),
            [(2, theirs.claims)],
            "the other choice is kept with its design"
        );
    }

    #[test]
    fn one_version_replaced_in_two_designs_is_named_once() {
        let (_, copies) = merge(None, &place(5, &[("A", 5)]), &place(6, &[("A", 7)]), false, &say);
        assert_eq!(copies, ["old"]);
    }

    /// The marks are kept: a change to how one is made would have every design read as changed.
    #[test]
    fn a_mark_is_the_one_kept_marks_were_made_with() {
        assert_eq!(mark(&"a"), format!("{:016x}", b"\"a\"".iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(1_099_511_628_211))));
    }
}
