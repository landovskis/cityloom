//! The street's claims (`street::vm::claims`) on a street of a real city.

use crate::city::binding::CityBinding;
use crate::city::store::CityStore;
use crate::street::vm::StreetVm;
use crate::street::vm::areas::NoAreas;
use crate::street::vm::home::StreetHome;
use cityloom_util_design::claims_page::ClaimsHost;
use cityloom_util_design::claims_page::SETTLE_MS;
use cityloom_util_design::scenarios::ScenarioHost;
use cityloom_util_design_model::claims::{ClaimKey, ClaimKind};
use cityloom_util_design_model::place_facts::{FakeTransit, FeedDate, PlaceRoute, StreetPlaceFacts, TransitCopy};
use cityloom_util_ports_model::ports::{ManualScheduler, MemoryStorage, Ports, RecordingAnnouncer, Storage, test_ports, test_ports_with_time};
use cityloom_util_ports_model::scoped::ScopedStorage;
use cityloom_util_text_model::catalogue::kind_index;
use cityloom_util_text_model::i18n::Locale;
use std::rc::Rc;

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
        vm: StreetVm::new(
            ports,
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            street,
            Some(std::rc::Rc::new(binding.clone())),
            std::rc::Rc::new(NoAreas),
        ),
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
    let travel = r.vm.view_now().segments.iter().find(|s| cityloom_util_text_model::catalogue::KINDS[s.kind].id == "travel").unwrap().uid;
    assert!(r.vm.apply(|e| e.add_variant(travel)), "a bus lane in the morning rush");
    r.vm.quiet(|e| e.set_time(8 * 60));
    assert_eq!(r.vm.view_now().time_min, 8 * 60);
    let s = r.vm.shown();
    assert!(s.chosen.is_empty() && s.rest.is_empty(), "at noon the street is as imported, as the report reads it: {:?}", kinds(s.rest.iter().map(|c| c.key)));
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
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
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
    assert_eq!(cityloom_util_text_model::said::say_now(&r.vm.i18n, r.vm.units_now(), &refusal), "Your own words can be at most 140 characters long.");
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
    let delay = cityloom_util_design::claims_page::SETTLE_MS;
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
    assert_eq!(r.said.take(), [r.vm.i18n().tr_now("not-kept", &cityloom_util_text_model::i18n::Args::new())]);
    assert_eq!(chosen(&r.vm), [ClaimKind::Speed, ClaimKind::Walking, ClaimKind::Driving], "the page shows what is kept");
}

// ---- the buses of the street (CLM-145) ----

/// A street of the sample city on the page of `ports`, learning of its buses from `transit`.
fn open_with(ports: Ports, transit: &FakeTransit) -> Rc<StreetVm> {
    let store = CityStore::sample(ports.storage.clone());
    let edge = store.open().view(0).edges[0].uid;
    let street = store.open().street_editor(edge, 0).unwrap();
    let binding = CityBinding::street(store, edge);
    let i18n = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    StreetVm::with_transit(ports, i18n, street, Some(Rc::new(binding)), Rc::new(NoAreas), Rc::new(transit.clone()))
}

/// One feed's route both ways along the street, fetched on `date`.
fn buses(version: &str, date: &str, reference: &str) -> TransitCopy {
    let sources = vec![FeedDate { feed: "f-a".into(), version: version.into(), date: date.into() }];
    let route = PlaceRoute {
        id: reference.into(),
        reference: reference.into(),
        agency: "STM".into(),
        feed: Some("f-a".into()),
        forward: true,
        backward: true,
        hourly: Some(([600; 6], [600; 6])),
    };
    TransitCopy { street: Some(StreetPlaceFacts { sources, routes: vec![route], stops: Vec::new() }), junction: None }
}

fn bus_words(vm: &StreetVm) -> String {
    let shown = vm.shown();
    let claim = shown.chosen.iter().map(|(c, _)| c).chain(&shown.rest).find(|c| c.key.kind == ClaimKind::BusLane).expect("a bus lane claim");
    format!("{:?} {:?}", claim.said, claim.source)
}

fn add_bus_lane(vm: &StreetVm) {
    assert!(vm.apply(|e| e.add(kind_index("bus").unwrap(), 1) != 0));
}

#[test]
fn a_street_keeps_the_figures_of_its_first_change_until_they_are_updated() {
    let (ports, said, storage, time) = test_ports_with_time();
    let transit = FakeTransit::holding(Some(buses("v1", "2026-09-01", "24")));
    let vm = open_with(ports, &transit);
    add_bus_lane(&vm);
    assert!(bus_words(&vm).contains("\"24\""), "{}", bus_words(&vm));
    assert!(vm.set_note(key(ClaimKind::BusLane), "School side"));
    transit.set(Some(buses("v2", "2026-12-21", "80")));
    assert!(bus_words(&vm).contains("\"24\""), "the figures kept: {}", bus_words(&vm));
    assert_eq!(vm.replaced(), Some((Some("2026-09-01".to_string()), Some("2026-12-21".to_string()))));

    // another page on the same storage, offline, reads the same figures
    let (again, _, _, _) = test_ports_with_time();
    let shared: Rc<dyn Storage> = storage.clone();
    let other = open_with(Ports { storage: shared, ..again }, &FakeTransit::holding(None));
    assert!(bus_words(&other).contains("\"24\""), "{}", bus_words(&other));
    assert_eq!(other.replaced(), None);

    vm.flush();
    time.advance(SETTLE_MS);
    said.take();
    let steps = vm.view_now().can_undo;
    assert!(vm.update_figures());
    time.advance(SETTLE_MS);
    assert_eq!(said.take(), ["The figures have been updated."]);
    assert!(bus_words(&vm).contains("\"80\""), "{}", bus_words(&vm));
    assert_eq!(vm.replaced(), None);
    assert_eq!(vm.view_now().can_undo, steps);
    assert!(vm.undo());
    assert!(vm.redo());
    assert!(bus_words(&vm).contains("\"80\""), "no step of the history: {}", bus_words(&vm));
}

#[test]
fn a_street_whose_facts_arrive_late_shows_the_claims_as_chosen_and_says_nothing() {
    // a choice kept with no copy of the figures, the bus lane's claim first
    let (ports, _, storage, _) = test_ports_with_time();
    let vm = open_with(ports, &FakeTransit::holding(Some(buses("v1", "2026-09-01", "24"))));
    add_bus_lane(&vm);
    vm.flush();
    let mut choice = cityloom_util_design_model::claims::Choice::from_shown(&vm.shown());
    assert_eq!(choice.chosen[0].key, key(ClaimKind::BusLane));
    choice.chosen[0].note = "School side".into();
    let store = CityStore::sample(storage.clone());
    let edge = store.open().view(0).edges[0].uid;
    let binding = CityBinding::street(store, edge);
    assert!(binding.keep_claims(None, Some(choice.clone())));

    let (late, said, _, time) = test_ports_with_time();
    let shared: Rc<dyn Storage> = storage;
    let facts = FakeTransit::holding(None);
    let page = open_with(Ports { storage: shared, ..late }, &facts);
    assert_eq!(page.shown().hidden, [key(ClaimKind::BusLane)]);
    facts.set(Some(buses("v1", "2026-09-01", "24")));
    page.follow_facts();
    time.advance(SETTLE_MS);
    assert_eq!(said.take(), Vec::<String>::new());
    assert_eq!(chosen(&page), choice.chosen.iter().map(|c| c.key.kind).collect::<Vec<_>>(), "as chosen, in order");
    assert_eq!(page.shown().chosen[0].1, "School side");
    assert_eq!(binding.claims(None), Some(choice), "nothing written");
}
