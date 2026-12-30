//! The junction's headline claims (`junction::vm`) over a junction of a real city.

use std::rc::Rc;

use crate::city::binding::CityBinding;
use crate::city::store::CityStore;
use crate::junction::model::Junction;
use crate::junction::model::{ALL_WAY_STOP, SIGNAL};
use crate::junction::vm::JunctionVm;
use crate::sync::hub;
use crate::sync::model::{Change, Origin};
use cityloom_util_design::claims_page::ClaimsHost;
use cityloom_util_design::claims_page::SETTLE_MS;
use cityloom_util_design::scenarios::ScenarioHost;
use cityloom_util_design_model::claims::{ClaimKey, ClaimKind, with_meets};
use cityloom_util_design_model::place_facts::{ArmRoute, FakeTransit, FeedDate, JunctionPlaceFacts, TransitCopy};
use cityloom_util_ports_model::ports::{ManualScheduler, MemoryStorage, Ports, RecordingAnnouncer, Storage, test_ports, test_ports_with_time};
use cityloom_util_ports_model::scoped::ScopedStorage;
use cityloom_util_text_model::i18n::Locale;

struct Rig {
    vm: Rc<JunctionVm>,
    said: Rc<RecordingAnnouncer>,
    time: Rc<ManualScheduler>,
    storage: Rc<MemoryStorage>,
    binding: CityBinding,
}

fn open(storage: Rc<MemoryStorage>, ports: Ports, said: Rc<RecordingAnnouncer>, time: Rc<ManualScheduler>) -> Rig {
    let store = CityStore::sample(ports.storage.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let junction = store.open().junction_editor(node, 0).unwrap();
    let binding = CityBinding::junction(store, node);
    Rig {
        vm: JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), junction, Some(Rc::new(binding.clone()))),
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

fn reopened(r: &Rig) -> Rig {
    let (ports, said, _, time) = test_ports_with_time();
    let storage: Rc<dyn Storage> = r.storage.clone();
    open(r.storage.clone(), Ports { storage, ..ports }, said, time)
}

fn chosen(vm: &JunctionVm) -> Vec<ClaimKind> {
    vm.shown().chosen.into_iter().map(|(c, _)| c.key.kind).collect()
}

/// The chosen claims as the page says them.
fn words(vm: &JunctionVm) -> Vec<String> {
    vm.shown().chosen.iter().map(|(c, _)| cityloom_util_text_model::said::say_now(&vm.i18n, vm.units_now(), &with_meets(c))).collect()
}

/// Every corner tightened to 3 m, then the control changed: two claims, the control first, then the corners.
/// Returns how many edits it made, each a step Undo takes back.
fn tighten(r: &Rig) -> usize {
    let uids: Vec<u32> = r.vm.read(|j| j.current().arms.iter().map(|a| a.uid).collect());
    for uid in &uids {
        assert!(r.vm.apply(|j| j.set_corner(*uid, 3_000)));
    }
    let other = if r.vm.read(|j| j.current().control) == ALL_WAY_STOP { SIGNAL } else { ALL_WAY_STOP };
    assert!(r.vm.apply(|j| j.set_control(other)));
    r.vm.flush();
    r.time.advance(SETTLE_MS);
    r.said.take();
    uids.len() + 1
}

/// A street of the junction given narrower lanes, on its own page: the junction it ends at changes, unedited itself.
fn change_a_street_of(storage: &Rc<MemoryStorage>) {
    let store = CityStore::sample(storage.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let arm = store.open().junction_editor(node, 0).unwrap().current().arms[0].uid;
    let mut street = store.open().street_editor(arm, 0).unwrap();
    let lanes: Vec<(u32, i32)> =
        street.view().segments.iter().filter(|s| cityloom_util_text_model::catalogue::KINDS[s.kind].id == "travel").map(|s| (s.uid, s.width_mm)).collect();
    assert!(!lanes.is_empty());
    for (uid, width) in lanes {
        assert!(street.set_width(uid, width - 500));
    }
    assert!(store.write_street(arm, street.snapshot()));
}

#[test]
fn a_junction_changed_only_by_its_streets_offers_nothing_as_the_report_gives_it_no_page() {
    let (ports, said, storage, time) = test_ports_with_time();
    change_a_street_of(&storage);
    let r = open(storage, ports, said, time);
    let moved = crate::junction::model::claims::claims(r.vm.today.as_ref().unwrap(), &r.vm.view(), None, &Default::default());
    assert!(!moved.is_empty(), "the street's change reaches the junction's figures");
    let s = r.vm.shown();
    assert!(s.chosen.is_empty() && s.rest.is_empty(), "nothing offered that no command could keep");
    tighten(&r);
    assert!(!chosen(&r.vm).is_empty(), "its own edit offers claims");
    let first = r.vm.shown().chosen[0].0.key;
    r.vm.drop_claim(first);
    assert!(r.binding.claims(None).is_some_and(|c| !c.chosen.iter().any(|k| k.key == first)), "and a choice is kept");
}

#[test]
fn an_unedited_junction_offers_nothing() {
    let r = rig();
    assert_eq!(r.vm.shown(), Default::default());
}

#[test]
fn a_tightened_junction_is_claimed_on_the_junction_page() {
    let r = rig();
    tighten(&r);
    assert_eq!(chosen(&r.vm), [ClaimKind::Corners, ClaimKind::Control], "most telling first: corners, then control");
    let words = words(&r.vm);
    assert!(words[0].contains("corners tightened"), "{words:?}");
    assert!(words[1].starts_with("Control: "), "{words:?}");
    assert_eq!(r.binding.claims(None), None, "showing the default writes nothing");
}

#[test]
fn dropping_choosing_and_moving_are_kept_and_said() {
    let r = rig();
    tighten(&r);
    let (corners, control) = (ClaimKey::of(ClaimKind::Corners), ClaimKey::of(ClaimKind::Control));
    assert!(r.vm.move_claim(control, -1));
    assert_eq!(chosen(&r.vm), [ClaimKind::Control, ClaimKind::Corners]);
    assert!(r.said.take()[0].starts_with("Control: "), "the claim moved is said");
    assert!(r.vm.drop_claim(corners));
    assert_eq!(chosen(&r.vm), [ClaimKind::Control]);
    assert!(r.said.take()[0].starts_with("Dropped: "));
    assert_eq!(r.vm.shown().rest.iter().map(|c| c.key).collect::<Vec<_>>(), [corners], "a dropped claim is offered again");
    assert!(r.vm.choose(corners));
    assert!(r.said.take()[0].starts_with("Chosen: "));
    assert_eq!(chosen(&r.vm), [ClaimKind::Control, ClaimKind::Corners], "chosen again, at the end");
    let again = reopened(&r);
    assert_eq!(chosen(&again.vm), [ClaimKind::Control, ClaimKind::Corners], "kept in the order the advocate gave");
}

#[test]
fn each_scenario_has_its_own_claims() {
    let r = rig();
    tighten(&r);
    assert!(r.vm.drop_claim(ClaimKey::of(ClaimKind::Control)));
    assert!(r.vm.create_scenario("Tight corners"));
    let id = r.vm.scenario_state().active_now();
    assert!(id.is_some());
    assert_eq!(chosen(&r.vm), [ClaimKind::Corners, ClaimKind::Control], "a new scenario, a copy of the design, starts with none chosen");
    assert!(r.vm.drop_claim(ClaimKey::of(ClaimKind::Corners)));
    assert!(r.vm.switch_scenario(None));
    assert_eq!(chosen(&r.vm), [ClaimKind::Corners], "the baseline keeps its own");
    assert!(r.vm.switch_scenario(id));
    assert_eq!(chosen(&r.vm), [ClaimKind::Control], "and the scenario its own");
}

#[test]
fn a_choice_changed_on_another_device_is_read_on_the_sync() {
    hub::reset();
    let r = rig();
    r.vm.watch_sync();
    tighten(&r);
    assert!(r.vm.drop_claim(ClaimKey::of(ClaimKind::Control)));
    let mut elsewhere = cityloom_util_design_model::claims::Choice::from_shown(&r.vm.shown());
    elsewhere.chosen[0].note = "From the other laptop".into();
    assert!(r.binding.keep_claims(None, Some(elsewhere)));
    r.said.take();
    hub::publish(&[Change { id: r.binding.record().unwrap(), origin: Origin::Remote }]);
    let shown = r.vm.shown();
    assert_eq!(shown.chosen.len(), 1);
    assert_eq!(shown.chosen[0].1, "From the other laptop", "the choice alone changed, and is read");
}

#[test]
fn choosing_survives_a_reload() {
    let r = rig();
    tighten(&r);
    let corners = ClaimKey::of(ClaimKind::Corners);
    assert!(r.vm.set_note(corners, "Slower turns past the school"));
    let again = reopened(&r);
    assert_eq!(chosen(&again.vm), chosen(&r.vm));
    let note = again.vm.shown().chosen.into_iter().find(|(c, _)| c.key == corners).map(|(_, n)| n);
    assert_eq!(note.as_deref(), Some("Slower turns past the school"));
}

#[test]
fn an_edit_that_ends_a_claim_hides_it_and_undo_brings_it_back() {
    let r = rig();
    let steps = tighten(&r);
    let (corners, control) = (ClaimKey::of(ClaimKind::Corners), ClaimKey::of(ClaimKind::Control));
    assert!(r.vm.set_note(corners, "Tighter"));
    let kept = r.binding.claims(None);
    r.said.take();
    for _ in 0..steps {
        assert!(r.vm.undo());
    }
    assert_eq!(r.vm.shown().hidden, [corners, control]);
    r.said.take();
    r.time.advance(SETTLE_MS);
    assert_eq!(r.said.take(), ["2 chosen claims no longer hold and are hidden."], "said once, when the undos settle");
    assert!(r.vm.redo());
    r.said.take();
    r.time.advance(SETTLE_MS);
    assert_eq!(r.said.take(), ["A hidden claim holds again and is shown."]);
    r.vm.flush();
    assert_eq!(r.binding.claims(None), kept, "the choice is unchanged throughout");
}

#[test]
fn read_only_refuses_and_writes_nothing() {
    let (ports, said, root) = test_ports();
    let writable: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root.clone(), "p1"));
    let store = CityStore::sample(writable.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let mut junction = store.open().junction_editor(node, 0).unwrap();
    let uids: Vec<u32> = junction.current().arms.iter().map(|a| a.uid).collect();
    for uid in uids {
        assert!(junction.set_corner(uid, 3_000));
    }
    assert!(store.write_junction(node, junction.snapshot()));
    let storage: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root.clone(), "p1").only_to_read());
    let store = CityStore::sample(storage.clone());
    let junction = store.open().junction_editor(node, 0).unwrap();
    let binding = CityBinding::junction(store, node);
    let vm =
        JunctionVm::new(Ports { storage, ..ports }, cityloom_util_text_model::word_testing::i18n_for(Locale::En), junction, Some(Rc::new(binding.clone())));
    let corners = ClaimKey::of(ClaimKind::Corners);
    assert!(chosen(&vm).contains(&ClaimKind::Corners), "the claims can be read");
    let before = root.recall("cityloom-edits@p1");
    let refused = "This design is open read-only: nothing can be changed.";
    assert!(!vm.drop_claim(corners) && said.take() == [refused], "drop");
    let actions: [(&str, &dyn Fn() -> bool); 3] =
        [("choose", &|| vm.choose(corners)), ("move", &|| vm.move_claim(corners, 1)), ("note", &|| vm.set_note(corners, "Tighter"))];
    for (what, action) in actions {
        assert!(!action(), "{what}");
        assert_eq!(said.take(), [refused], "{what}");
    }
    assert_eq!(root.recall("cityloom-edits@p1"), before, "nothing written");
}

#[test]
fn a_place_that_is_no_drawable_junction_has_no_before() {
    let store = CityStore::sample(test_ports().0.storage.clone());
    let node = store.open().view(0).nodes.iter().find(|n| !n.junction).map(|n| n.uid).expect("the sample city has a meeting that is no junction");
    let binding = CityBinding::junction(store, node);
    assert!(binding.junction_editor_today().is_none(), "a meeting the editor cannot draw has no Before to claim against");
    let (ports, ..) = test_ports();
    let vm = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), Junction::new(0), Some(Rc::new(binding)));
    assert_eq!(vm.shown(), Default::default(), "so its page offers nothing");
}

// ---- the buses of the junction (CLM-145) ----

#[test]
fn a_queue_jump_is_claimed_for_the_routes_that_arrive_by_the_street_and_keeps_them() {
    let (ports, ..) = test_ports_with_time();
    let store = CityStore::sample(ports.storage.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let junction = store.open().junction_editor(node, 0).unwrap();
    let keys: Vec<String> = junction.current().arms.iter().filter_map(|a| store.open().street_key(a.edge)).collect();
    assert!(!keys.is_empty(), "the streets have keys");
    let facts = |version: &str, reference: &str| {
        let sources = vec![FeedDate { feed: "f-a".into(), version: version.into(), date: "2026-09-01".into() }];
        let route = |from: &String| ArmRoute { from: from.clone(), reference: reference.into(), feed: "f-a".into(), agency: "STM".into() };
        TransitCopy { street: None, junction: Some(JunctionPlaceFacts { sources, routes: keys.iter().map(route).collect() }) }
    };
    let transit = FakeTransit::holding(Some(facts("v1", "24")));
    let binding = CityBinding::junction(store, node);
    let i18n = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    let vm = JunctionVm::with_transit(ports, i18n, junction, Some(Rc::new(binding.clone())), Rc::new(transit.clone()));
    let uids: Vec<u32> = vm.read(|j| j.current().arms.iter().map(|a| a.uid).collect());
    assert!(uids.iter().any(|&uid| vm.apply(|j| j.set_approach(uid, 2))), "a queue jump on some street");
    let claim = |vm: &JunctionVm| {
        let shown = vm.shown();
        shown.chosen.into_iter().map(|(c, _)| c).chain(shown.rest).find(|c| c.key.kind == ClaimKind::QueueJump).expect("a queue jump claim")
    };
    assert!(format!("{:?}", claim(&vm).said).contains("\"24\""), "{:?}", claim(&vm).said);
    assert!(vm.set_note(ClaimKey::of(ClaimKind::QueueJump), "By the school"));
    assert_eq!(binding.claims(None).and_then(|c| c.transit), Some(facts("v1", "24")));
    transit.set(Some(facts("v2", "80")));
    assert!(format!("{:?}", claim(&vm).said).contains("\"24\""), "the figures kept");
    assert!(vm.replaced().is_some());
    assert!(vm.update_figures());
    assert!(format!("{:?}", claim(&vm).said).contains("\"80\""), "{:?}", claim(&vm).said);
}
