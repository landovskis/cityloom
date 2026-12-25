//! The street page's headline claims (CLM-121): `StreetVm` as a `shared::claims_page::ClaimsPage`, so the claims
//! panel's host. The claims are the design shown against the street as imported (`street::model::claims`); the
//! advocate's choice is kept with the design through the page's home (`StreetHome::keep_claims`), never in the
//! street's history, so choosing a claim is no edit Undo takes back.

use std::rc::{Rc, Weak};

use crate::shared::claims::{Choice, Claim};
use crate::shared::claims_page::{self, ClaimsPage, ClaimsState};
use crate::shared::i18n::I18n;
use crate::shared::ports::Scheduler;
use crate::shared::units::Units;
use crate::street::vm::StreetVm;

impl StreetVm {
    /// Reads the choice of design `scenario` (None: the baseline) as the city keeps it: when the page opens, shows
    /// another design or the sync brings the place's record.
    pub(super) fn reload_claims(&self, scenario: Option<u32>) {
        claims_page::reload(self, self.home.as_ref().and_then(|h| h.claims(scenario)));
    }

    /// After an edit kept: says, once the edits have settled, which chosen claims it hid or brought back.
    pub(super) fn watch_claims(&self) {
        if self.today.is_some() {
            claims_page::watch(self);
        }
    }
}

impl ClaimsPage for StreetVm {
    fn i18n(&self) -> Rc<I18n> {
        self.i18n.clone()
    }

    fn units(&self) -> Units {
        StreetVm::units(self)
    }

    fn units_now(&self) -> Units {
        StreetVm::units_now(self)
    }

    fn read_only(&self) -> bool {
        StreetVm::read_only(self)
    }

    fn refuse_read_only(&self) -> bool {
        StreetVm::refuse_read_only(self)
    }

    /// The design against the street as imported, both read at their first stretch and at noon; none for a street that
    /// is not of the city.
    fn offered_claims(&self) -> Vec<Claim> {
        let Some((before, before_street)) = &self.today else { return Vec::new() };
        // the design as the report reads it, not the stretch or the time of day the page now shows
        leptos::prelude::Track::track(&self.core.version());
        let (after, after_street) = self.core.read(|e| (e.default_view(), e.snapshot()));
        crate::street::model::claims::claims(before, before_street, &after, &after_street)
    }

    fn claims_state(&self) -> &ClaimsState {
        &self.claims
    }

    fn keep_choice(&self, choice: &Choice) -> bool {
        // the design's own record must hold what waits to be kept before its choice is written beside it
        self.flush();
        self.home.as_ref().is_some_and(|h| h.keep_claims(self.scenarios.active_now(), Some(choice.clone())))
    }

    fn announce(&self, text: &str) {
        self.ports.announcer.say(text);
    }

    fn scheduler(&self) -> Rc<dyn Scheduler> {
        self.ports.scheduler.clone()
    }

    fn me(&self) -> Weak<Self> {
        self.me.clone()
    }
}

#[cfg(test)]
mod tests {
    use crate::street::vm::areas::NoAreas;
    use std::rc::Rc;

    use crate::city::binding::CityBinding;
    use crate::city::store::CityStore;
    use crate::shared::catalogue::kind_index;
    use crate::shared::claims::{ClaimKey, ClaimKind, ClaimsHost};
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{ManualScheduler, MemoryStorage, Ports, RecordingAnnouncer, Storage, test_ports, test_ports_with_time};
    use crate::shared::scenarios::ScenarioHost;
    use crate::shared::scoped::ScopedStorage;
    use crate::street::vm::StreetVm;
    use crate::street::vm::home::StreetHome;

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
        let binding = CityBinding::street(store, edge);
        Rig {
            vm: StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), street, Some(std::rc::Rc::new(binding.clone())), std::rc::Rc::new(NoAreas)),
            said,
            time,
            storage,
            binding,
        }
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
    fn the_claims_read_the_design_at_noon_whatever_time_the_page_shows() {
        let r = rig();
        let travel = r.vm.view_now().segments.iter().find(|s| crate::shared::catalogue::KINDS[s.kind].id == "travel").unwrap().uid;
        assert!(r.vm.apply(|e| e.add_variant(travel)), "a bus lane in the morning rush");
        r.vm.quiet(|e| e.set_time(8 * 60));
        assert_eq!(r.vm.view_now().time_min, 8 * 60);
        let s = r.vm.shown();
        assert!(
            s.chosen.is_empty() && s.rest.is_empty(),
            "at noon the street is as imported, as the report reads it: {:?}",
            kinds(s.rest.iter().map(|c| c.key))
        );
        assert!(r.vm.set_speed(Some(30)));
        assert_eq!(chosen(&r.vm), [ClaimKind::Speed], "an edit that holds at noon is claimed");
    }

    #[test]
    fn the_claims_read_the_first_stretch_and_the_streets_speed_whatever_stretch_is_chosen() {
        let r = rig();
        widen(&r);
        let whole = r.vm.shown();
        let length = r.vm.view_now().zones.length_mm;
        assert!(r.vm.apply(|e| e.split_zone(Some(length / 2)).is_ok()), "a second stretch, now chosen");
        assert_eq!(r.vm.view_now().zones.selected, 1);
        assert!(r.vm.set_speed(Some(40)), "the second stretch's own limit");
        assert_eq!(r.vm.shown(), whole, "the same claims as with the first stretch chosen, as the report gives them");
        r.vm.pick_whole();
        assert!(r.vm.set_speed(Some(30)), "the whole street picked: the street's own limit");
        let speed = r.vm.shown().chosen.into_iter().find(|(c, _)| c.key.kind == ClaimKind::Speed).expect("the speed claimed").0;
        assert!(format!("{:?}", speed.said).contains("Num(30)"), "the street's new limit is claimed: {:?}", speed.said);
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
        assert_eq!(r.said.take(), ["Dropped: Space for walking: 7.0 m (23 %) before, 25.0 m (83 %) after."]);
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
        let binding = CityBinding::street(store, edge);
        let vm = StreetVm::new(
            Ports { storage, ..ports },
            crate::shared::testing::i18n_for(Locale::En),
            street,
            Some(std::rc::Rc::new(binding.clone())),
            std::rc::Rc::new(NoAreas),
        );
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
        let refusal = r.vm.note_refused(key(ClaimKind::Speed)).expect("the field says why");
        assert_eq!(crate::shared::said::say_now(&r.vm.i18n, r.vm.units_now(), &refusal), "Your own words can be at most 140 characters long.");
        assert!(r.said.take().is_empty(), "said by the field's own live error, not twice");
        assert_eq!(r.vm.note_refused(key(ClaimKind::Walking)), None, "of that claim alone");
        assert_eq!(r.binding.claims(None), None, "nothing written");
        assert!(r.vm.set_note(key(ClaimKind::Walking), "Wider"), "another claim's words");
        assert!(r.vm.note_refused(key(ClaimKind::Speed)).is_some(), "leave its refusal under its field");
        assert!(r.vm.move_claim(key(ClaimKind::Walking), -1), "another claim moved");
        assert!(r.vm.note_refused(key(ClaimKind::Speed)).is_some(), "leaves it too");
        assert!(r.vm.drop_claim(key(ClaimKind::Speed)) && r.vm.choose(key(ClaimKind::Speed)));
        assert_eq!(r.vm.note_refused(key(ClaimKind::Speed)), None, "dropped and chosen again, its field starts clear");
        assert!(!r.vm.set_note(key(ClaimKind::Speed), &"a".repeat(141)));
        assert!(r.vm.set_note(key(ClaimKind::Speed), "Safer for children"));
        assert_eq!(r.vm.note_refused(key(ClaimKind::Speed)), None, "words kept clear the refusal");
        assert!(!r.vm.set_note(key(ClaimKind::Speed), &"a".repeat(141)));
        assert!(r.vm.set_note(key(ClaimKind::Speed), "Safer for children"), "the words kept, typed again");
        assert_eq!(r.vm.note_refused(key(ClaimKind::Speed)), None, "words that change nothing clear it too");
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
        let delay = crate::shared::claims_page::SETTLE_MS;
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
        let edge = r.binding.edge().unwrap();
        assert!(r.binding.store.change_street_scenarios(edge, |s, _| s.delete(id)).is_ok());
        r.said.take();
        assert!(!r.vm.drop_claim(key(ClaimKind::Walking)));
        assert_eq!(r.said.take(), [r.vm.i18n().tr_now("not-kept", &crate::shared::i18n::Args::new())]);
        assert_eq!(chosen(&r.vm), [ClaimKind::Speed, ClaimKind::Walking, ClaimKind::Driving], "the page shows what is kept");
    }
}
