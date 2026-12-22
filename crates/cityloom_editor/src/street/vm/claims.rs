//! The street page's headline claims (CLM-121): `StreetVm` as the `ClaimsHost` of the claims panel. The claims are
//! the design shown against the street as imported (`street::model::claims`); the advocate's choice is kept with the
//! design through the page's binding (`CityBinding::keep_claims`), never in the street's history, so choosing a
//! claim is no edit Undo takes back. A chosen claim an edit ends stays chosen, hidden, and is said once the edits have
//! settled, as is one an edit brings back; neither writes anything.

use std::rc::Rc;

use leptos::prelude::*;

use crate::shared::claims::{Choice, Claim, ClaimKey, ClaimsHost, Shown, shown, with_meets};
use crate::shared::i18n::I18n;
use crate::shared::said::{Arg, Said, say_now};
use crate::shared::units::Units;
use crate::street::vm::{IMPACT_DELAY_MS, StreetVm};

impl StreetVm {
    /// The claims the design shown offers against the street as imported, in the fixed order; none for a street that
    /// is not of the city. Tracked: drawn again when the street changes.
    fn offered_claims(&self) -> Vec<Claim> {
        let Some((before, before_street)) = &self.today else { return Vec::new() };
        let after = self.view();
        let after_street = self.core.read(|e| e.snapshot());
        crate::street::model::claims::claims(before, before_street, &after, &after_street)
    }

    /// What the claims panel shows, for a command: nothing is watched.
    fn shown_now(&self) -> Shown {
        untrack(|| self.claims_shown())
    }

    fn claims_shown(&self) -> Shown {
        let offered = self.offered_claims();
        self.claims.with(|choice| shown(&offered, choice.as_ref()))
    }

    /// Reads the choice of design `scenario` (None: the baseline) as the city keeps it, when the design shown changes
    /// or the sync brings its record; what is hidden then is not news.
    pub(super) fn reload_claims(&self, scenario: Option<u32>) {
        let chosen = self.binding.as_ref().and_then(|b| b.claims(scenario));
        self.claims.set(chosen);
        self.settle_claims();
    }

    /// Takes what is hidden now as said, and drops a change waiting to be said.
    fn settle_claims(&self) {
        self.cancel_claims_timer();
        *self.claims_hidden.borrow_mut() = self.shown_now().hidden;
    }

    fn cancel_claims_timer(&self) {
        if let Some(id) = self.claims_timer.take() {
            self.ports.scheduler.cancel(id);
        }
    }

    /// After an edit: says, once the edits have settled, which chosen claims it hid or brought back.
    pub(super) fn watch_claims(&self) {
        if self.today.is_none() {
            return;
        }
        self.cancel_claims_timer();
        let me = self.me.clone();
        let id = self.ports.scheduler.after(
            IMPACT_DELAY_MS,
            Box::new(move || {
                if let Some(vm) = me.upgrade() {
                    vm.claims_timer.set(None);
                    vm.say_hidden_change();
                }
            }),
        );
        self.claims_timer.set(Some(id));
    }

    fn say_hidden_change(&self) {
        let now = self.shown_now().hidden;
        let before = std::mem::replace(&mut *self.claims_hidden.borrow_mut(), now.clone());
        let dropped = now.iter().filter(|k| !before.contains(k)).count();
        let back = before.iter().filter(|k| !now.contains(k)).count();
        let parts: Vec<String> = [("claims-dropped", dropped), ("claims-back", back)]
            .into_iter()
            .filter(|&(_, n)| n > 0)
            .map(|(key, n)| say_now(&self.i18n, self.units_now(), &Said::new(key).with("count", Arg::Num(n as i64))))
            .collect();
        if !parts.is_empty() {
            self.ports.announcer.say(&parts.join(" "));
        }
    }

    /// Changes the choice of the design shown by `f` (given the claims offered, in order) and keeps it. Refused shown
    /// read-only; says so where it was not kept. The choice changed, or None.
    fn change_claims(&self, f: impl FnOnce(&mut Choice, &[ClaimKey]) -> bool) -> Option<Choice> {
        if self.refuse_read_only() {
            return None;
        }
        let offered = untrack(|| self.offered_claims());
        let mut choice = self.claims.with_untracked(|kept| kept.clone().unwrap_or_else(|| Choice::from_shown(&shown(&offered, None))));
        let offered: Vec<ClaimKey> = offered.iter().map(|c| c.key).collect();
        if !f(&mut choice, &offered) {
            return None;
        }
        // the design's own record must hold what waits to be kept before its choice is written beside it
        self.flush();
        let kept = self.binding.as_ref().is_some_and(|b| b.keep_claims(self.scenarios.active_now(), Some(choice.clone())));
        if !kept {
            self.say_now_key("not-kept");
            return None;
        }
        self.claims.set(Some(choice.clone()));
        self.settle_claims();
        Some(choice)
    }

    /// What `key` says, with the standard it meets, among the claims offered now.
    fn claim_said(&self, key: ClaimKey) -> Option<Said> {
        untrack(|| self.offered_claims()).into_iter().find(|c| c.key == key).map(|c| with_meets(&c))
    }

    fn tell_claim(&self, message: &'static str, key: ClaimKey, more: impl FnOnce(Said) -> Said) {
        let Some(claim) = self.claim_said(key) else { return };
        let said = more(Said::new(message).with("claim", Arg::Said(Box::new(claim))));
        self.ports.announcer.say(&say_now(&self.i18n, self.units_now(), &said));
    }
}

impl ClaimsHost for StreetVm {
    fn i18n(&self) -> Rc<I18n> {
        self.i18n.clone()
    }

    fn units(&self) -> Units {
        StreetVm::units(self)
    }

    fn read_only(&self) -> bool {
        StreetVm::read_only(self)
    }

    fn shown(&self) -> Shown {
        self.claims_shown()
    }

    fn choose(&self, key: ClaimKey) -> bool {
        let done = self.change_claims(|choice, _| choice.choose(key)).is_some();
        if done {
            self.tell_claim("claims-told-chosen", key, |s| s);
        }
        done
    }

    fn drop_claim(&self, key: ClaimKey) -> bool {
        let done = self.change_claims(|choice, _| choice.drop_claim(key)).is_some();
        if done {
            self.tell_claim("claims-told-dropped", key, |s| s);
        }
        done
    }

    fn move_claim(&self, key: ClaimKey, by: i32) -> bool {
        if self.change_claims(|choice, offered| choice.move_claim(key, by, offered)).is_none() {
            return false;
        }
        let chosen = self.shown_now().chosen;
        let at = chosen.iter().position(|(c, _)| c.key == key).map_or(0, |i| i + 1);
        let count = chosen.len();
        self.tell_claim("claims-moved", key, |s| s.with("position", Arg::Num(at as i64)).with("count", Arg::Num(count as i64)));
        true
    }

    fn set_note(&self, key: ClaimKey, text: &str) -> bool {
        let mut outcome = Ok(false);
        let kept = self
            .change_claims(|choice, _| {
                outcome = choice.set_note(key, text);
                outcome == Ok(true)
            })
            .is_some();
        match outcome {
            Ok(true) => kept,
            Err(why) => {
                self.ports.announcer.say(&say_now(&self.i18n, self.units_now(), &why.said()));
                false
            }
            // the same words again, or a claim not chosen: nothing to write (refused read-only was said)
            Ok(false) => !self.read_only() && self.shown_now().chosen.iter().any(|(c, _)| c.key == key),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use crate::city::binding::{CityBinding, Place};
    use crate::city::store::CityStore;
    use crate::shared::catalogue::kind_index;
    use crate::shared::claims::{ClaimKey, ClaimKind, ClaimsHost};
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{ManualScheduler, MemoryStorage, Ports, RecordingAnnouncer, Storage, test_ports, test_ports_with_time};
    use crate::shared::scenarios::ScenarioHost;
    use crate::shared::scoped::ScopedStorage;
    use crate::street::vm::StreetVm;

    struct Rig {
        vm: Rc<StreetVm>,
        said: Rc<RecordingAnnouncer>,
        time: Rc<ManualScheduler>,
        storage: Rc<MemoryStorage>,
        binding: CityBinding,
    }

    fn open(storage: Rc<MemoryStorage>, ports: Ports, said: Rc<RecordingAnnouncer>, time: Rc<ManualScheduler>) -> Rig {
        let store = CityStore::sample(ports.storage.clone());
        let edge = store.open().view(0).edges[0].uid;
        let street = store.open().street_editor(edge, 0).unwrap();
        let binding = CityBinding { store, place: Place::Street(edge) };
        Rig { vm: StreetVm::new(ports, crate::i18n_for(Locale::En), street, Some(binding.clone())), said, time, storage, binding }
    }

    fn rig() -> Rig {
        let (ports, said, storage, time) = test_ports_with_time();
        open(storage, ports, said, time)
    }

    /// The same page opened again on the same storage, as a reload opens it.
    fn reopened(r: &Rig) -> Rig {
        let (ports, said, _, time) = test_ports_with_time();
        let storage: Rc<dyn Storage> = r.storage.clone();
        open(r.storage.clone(), Ports { storage, ..ports }, said, time)
    }

    fn kinds(keys: impl IntoIterator<Item = ClaimKey>) -> Vec<ClaimKind> {
        keys.into_iter().map(|k| k.kind).collect()
    }

    fn chosen(vm: &StreetVm) -> Vec<ClaimKind> {
        kinds(vm.shown().chosen.into_iter().map(|(c, _)| c.key))
    }

    /// Slower and car-free: the speed limit, walking, driving and parking change.
    fn widen(r: &Rig) {
        assert!(r.vm.set_speed(Some(20)));
        assert!(r.vm.apply(|e| e.make_pedestrian(kind_index("sidewalk").unwrap())));
        r.vm.flush();
        r.time.advance(1_000);
        r.said.take();
    }

    fn key(kind: ClaimKind) -> ClaimKey {
        ClaimKey::of(kind)
    }

    #[test]
    fn an_unedited_street_offers_nothing() {
        let r = rig();
        let s = r.vm.shown();
        assert!(s.chosen.is_empty() && s.rest.is_empty() && s.hidden.is_empty());
    }

    #[test]
    fn a_widened_street_shows_its_claims_first_three_chosen() {
        let r = rig();
        widen(&r);
        let s = r.vm.shown();
        assert_eq!(chosen(&r.vm), [ClaimKind::Speed, ClaimKind::Walking, ClaimKind::Driving], "the first three, in the fixed order");
        assert!(!s.rest.is_empty(), "the others offered: {:?}", kinds(s.rest.iter().map(|c| c.key)));
        assert_eq!(r.binding.claims(None), None, "showing the default writes nothing");
    }

    #[test]
    fn choosing_and_reordering_is_kept_and_survives_a_reload() {
        let r = rig();
        widen(&r);
        assert!(r.vm.drop_claim(key(ClaimKind::Walking)));
        assert_eq!(r.said.take(), [format!("Dropped: {}", super::say_now(r.vm.i18n(), r.vm.units_now(), &r.vm.claim_said(key(ClaimKind::Walking)).unwrap()))]);
        assert!(r.vm.move_claim(key(ClaimKind::Driving), -1));
        let moved = r.said.take().pop().unwrap();
        assert!(moved.ends_with(": now 1 of 2."), "{moved}");
        assert!(r.vm.set_note(key(ClaimKind::Driving), "  One lane fewer for cars  "));
        assert!(r.vm.choose(key(ClaimKind::Parking)));
        assert!(r.said.take().pop().unwrap().starts_with("Chosen: "));
        let order = [ClaimKind::Driving, ClaimKind::Speed, ClaimKind::Parking];
        assert_eq!(chosen(&r.vm), order);
        let again = reopened(&r);
        assert_eq!(chosen(&again.vm), order, "the order is kept with the design");
        assert_eq!(again.vm.shown().chosen[0].1, "One lane fewer for cars", "and the words, trimmed");
    }

    #[test]
    fn each_scenario_has_its_own_claims() {
        let r = rig();
        widen(&r);
        assert!(r.vm.drop_claim(key(ClaimKind::Walking)));
        assert!(r.vm.create_scenario("Car-free"));
        let id = r.vm.scenario_state().active_now();
        assert_eq!(chosen(&r.vm), [ClaimKind::Speed, ClaimKind::Walking, ClaimKind::Driving], "a new scenario starts with none chosen");
        assert!(r.vm.drop_claim(key(ClaimKind::Driving)));
        assert!(r.vm.switch_scenario(None));
        assert_eq!(chosen(&r.vm), [ClaimKind::Speed, ClaimKind::Driving], "the baseline keeps its own");
        assert!(r.vm.switch_scenario(id));
        assert_eq!(chosen(&r.vm), [ClaimKind::Speed, ClaimKind::Walking], "and the scenario its own");
    }

    #[test]
    fn an_edit_that_ends_a_claim_hides_it_and_undo_brings_it_back() {
        let r = rig();
        assert!(r.vm.set_speed(Some(20)));
        r.vm.flush();
        assert_eq!(chosen(&r.vm), [ClaimKind::Speed], "chosen by default");
        // words on it write the default as the advocate's choice
        assert!(r.vm.set_note(key(ClaimKind::Speed), "Slower by half"));
        let kept = r.binding.claims(None);
        assert!(kept.is_some());
        r.said.take();
        assert!(r.vm.undo());
        assert_eq!(r.vm.shown().hidden, [key(ClaimKind::Speed)], "hidden, not forgotten");
        r.said.take();
        r.time.advance(1_000);
        assert_eq!(r.said.take(), ["A chosen claim no longer holds and is hidden."]);
        assert!(r.vm.redo());
        r.said.take();
        r.time.advance(1_000);
        assert_eq!(r.said.take(), ["A hidden claim holds again and is shown."]);
        assert_eq!(chosen(&r.vm), [ClaimKind::Speed]);
        assert_eq!(r.vm.shown().chosen[0].1, "Slower by half");
        r.vm.flush();
        assert_eq!(r.binding.claims(None), kept, "the choice is unchanged throughout");
    }

    #[test]
    fn read_only_refuses_and_writes_nothing() {
        let (ports, said, root) = test_ports();
        let writable: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root.clone(), "p1"));
        let store = CityStore::sample(writable.clone());
        let edge = store.open().view(0).edges[0].uid;
        let mut street = store.open().street_editor(edge, 0).unwrap();
        assert!(street.set_speed(Some(20)));
        assert!(store.write_street(edge, street.snapshot()));
        let storage: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root.clone(), "p1").only_to_read());
        let store = CityStore::sample(storage.clone());
        let street = store.open().street_editor(edge, 0).unwrap();
        let binding = CityBinding { store, place: Place::Street(edge) };
        let vm = StreetVm::new(Ports { storage, ..ports }, crate::i18n_for(Locale::En), street, Some(binding.clone()));
        assert_eq!(chosen(&vm), [ClaimKind::Speed], "the claims can be read");
        let before = root.recall("cityloom-edits@p1");
        let refused = "This design is open read-only: nothing can be changed.";
        let actions: [(&str, &dyn Fn() -> bool); 4] = [
            ("choose", &|| vm.choose(key(ClaimKind::Speed))),
            ("drop", &|| vm.drop_claim(key(ClaimKind::Speed))),
            ("move", &|| vm.move_claim(key(ClaimKind::Speed), 1)),
            ("note", &|| vm.set_note(key(ClaimKind::Speed), "Slower")),
        ];
        for (what, action) in actions {
            assert!(!action(), "{what}");
            assert_eq!(said.take(), [refused], "{what}");
        }
        assert_eq!(root.recall("cityloom-edits@p1"), before, "nothing written");
        assert_eq!(binding.claims(None), None);
    }

    #[test]
    fn a_claim_edit_is_not_a_design_edit() {
        let r = rig();
        widen(&r);
        let could_undo = r.vm.view_now().can_undo;
        let revision = r.vm.view_now().revisions.len();
        assert!(r.vm.drop_claim(key(ClaimKind::Walking)));
        assert_eq!(r.vm.view_now().can_undo, could_undo);
        assert_eq!(r.vm.view_now().revisions.len(), revision, "no step in the history");
        assert!(r.vm.undo());
        assert_eq!(r.binding.claims(None).map(|c| c.chosen.len()), Some(2), "undo leaves the choice alone");
    }

    #[test]
    fn words_too_long_are_refused_and_said() {
        let r = rig();
        widen(&r);
        assert!(!r.vm.set_note(key(ClaimKind::Speed), &"a".repeat(141)));
        assert_eq!(r.said.take(), ["Your own words can be at most 140 characters long."]);
        assert_eq!(r.binding.claims(None), None, "nothing written");
    }

    #[test]
    fn commands_that_change_nothing_say_and_write_nothing() {
        let r = rig();
        widen(&r);
        assert!(!r.vm.move_claim(key(ClaimKind::Speed), -1), "the first goes no higher");
        assert!(!r.vm.move_claim(key(ClaimKind::Driving), 1), "the last no lower");
        assert!(!r.vm.choose(key(ClaimKind::Speed)), "already chosen");
        assert!(!r.vm.drop_claim(key(ClaimKind::Parking)), "not chosen");
        assert!(!r.vm.set_note(key(ClaimKind::Parking), "Fewer spaces"), "words on a claim not chosen");
        assert!(r.vm.set_note(key(ClaimKind::Speed), ""), "the same words are kept as they are");
        assert_eq!(r.said.take(), Vec::<String>::new());
        assert_eq!(r.binding.claims(None), None, "nothing written");
    }

    #[test]
    fn a_run_of_edits_is_said_once_it_settles() {
        let r = rig();
        widen(&r);
        assert!(r.vm.set_note(key(ClaimKind::Speed), "Slower"));
        // both steps taken back before the claims are said: one sentence, counted, a full delay after the last
        let delay = crate::street::vm::IMPACT_DELAY_MS;
        assert!(r.vm.undo());
        r.time.advance(delay / 2);
        assert!(r.vm.undo());
        r.said.take();
        r.time.advance(delay / 2 + 1);
        assert_eq!(r.said.take(), Vec::<String>::new(), "each edit puts it off");
        r.time.advance(delay);
        assert_eq!(r.said.take(), ["3 chosen claims no longer hold and are hidden."]);
        // taken back and done again before it settles: nothing to say
        assert!(r.vm.redo());
        assert!(r.vm.undo());
        r.said.take();
        r.time.advance(1_000);
        assert_eq!(r.said.take(), Vec::<String>::new());
        assert!(r.vm.redo());
        r.said.take();
        r.time.advance(1_000);
        assert_eq!(r.said.take(), ["A hidden claim holds again and is shown."]);
    }

    #[test]
    fn a_choice_not_kept_is_said_and_not_shown() {
        let r = rig();
        widen(&r);
        assert!(r.vm.create_scenario("Car-free"));
        let id = r.vm.scenario_state().active_now().unwrap();
        // deleted in another tab
        let Place::Street(edge) = r.binding.place else { unreachable!() };
        assert!(r.binding.store.change_street_scenarios(edge, |s, _| s.delete(id)).is_ok());
        r.said.take();
        assert!(!r.vm.drop_claim(key(ClaimKind::Walking)));
        assert_eq!(r.said.take(), [r.vm.i18n().tr_now("not-kept", &crate::shared::i18n::Args::new())]);
        assert_eq!(chosen(&r.vm), [ClaimKind::Speed, ClaimKind::Walking, ClaimKind::Driving], "the page shows what is kept");
    }
}
