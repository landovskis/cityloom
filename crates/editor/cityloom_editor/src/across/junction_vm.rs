//! The junction's view-model (`junction::vm`) over a real city.

use crate::junction::model::{Junction, State};
use crate::junction::vm::JunctionVm;
use crate::junction::vm::home::JunctionHome;
use cityloom_util_design_model::scenario_terms::ScenarioStore;
use leptos::prelude::*;
use std::rc::Rc;

use crate::city::binding::CityBinding;
use crate::city::store::CityStore;
use cityloom_util_ports_model::ports::{ManualScheduler, MemoryStorage, RecordingAnnouncer, Storage, test_ports_with_time};

struct Rig {
    vm: Rc<JunctionVm>,
    said: Rc<RecordingAnnouncer>,
    time: Rc<ManualScheduler>,
    storage: Rc<MemoryStorage>,
}

fn rig(sample: usize) -> Rig {
    let (ports, said, storage, time) = test_ports_with_time();
    Rig {
        vm: JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En), Junction::new(sample), None),
        said,
        time,
        storage,
    }
}

#[test]
fn a_junction_changed_by_a_sync_is_reloaded_and_announced() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let node = binding.node().unwrap();
    let mut j = binding.store.open().junction_editor(node, 0).unwrap();
    let arm = j.current().arms[0].uid;
    assert!(j.set_corner(arm, 7_000));
    assert!(binding.store.write_junction(node, j.snapshot()));
    r.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.core.read(|j| j.current().arms[0].corner_mm), 7_000);
    assert_eq!(r.said.take(), ["Updated from another device."]);
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert!(r.said.take().is_empty(), "nothing differs now");
}

#[test]
fn a_sync_reloads_the_scenario_shown_and_falls_back_to_the_baseline_when_it_is_gone() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_design_model::scenario_terms::Action;
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let imported = corner(&r);
    assert!(r.vm.create_scenario("Raised"));
    let id = r.vm.scenario_state().active_now().unwrap();
    r.vm.plan.set(true);
    // another tab edits the scenario
    let mut j = binding.junction_editor(Some(id)).unwrap();
    assert!(j.set_corner(j.current().arms[0].uid, imported + 1_000));
    assert_eq!(binding.keep_junction_in(j.snapshot(), Some(id)), Ok(()));
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(corner(&r), imported + 1_000, "the scenario shown, as the other tab left it");
    assert!(!r.vm.view_now().can_undo && !r.vm.undo(), "its history starts at the design reloaded, not at the import");
    assert_eq!(corner(&r), imported + 1_000);
    // (a refused undo still asks the keeper to write: that write is done before the other tab acts)
    r.vm.flush();
    // and then deletes it
    binding.act(Action::Delete(id)).unwrap();
    r.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.scenario_state().active_now(), None);
    assert_eq!(r.said.take().last().map(String::as_str), Some("That scenario is no longer here: it was deleted elsewhere. Now showing the baseline."));
    assert_eq!(corner(&r), imported);
    assert!(!r.vm.view_now().can_undo);
    assert!(r.vm.plan.get_untracked(), "a fallback the person did not ask for keeps what they were looking at, as it keeps the part chosen");
    hub::reset();
}

#[test]
fn an_edit_of_a_scenario_deleted_elsewhere_shows_the_baseline_says_so_and_leaves_the_storage_warning_for_real_failures() {
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_design_model::scenario_terms::Action;
    let (r, binding) = city_rig();
    let imported = corner(&r);
    assert!(r.vm.create_scenario("Raised"));
    let id = r.vm.scenario_state().active_now().unwrap();
    binding.act(Action::Delete(id)).unwrap();
    let uid = r.vm.read(|j| j.current().arms[0].uid);
    assert!(r.vm.apply(|j| j.set_corner(uid, imported + 1_000)));
    r.said.take();
    r.time.advance(1_000);
    assert_eq!(r.said.take(), ["That scenario is no longer here: it was deleted elsewhere, so your last change to it was not kept. Now showing the baseline."]);
    assert_eq!(r.vm.scenario_state().active_now(), None);
    assert_eq!((corner(&r), kept_corner(&binding, None)), (imported, imported));
    r.storage.refuse(crate::city::edits::EDITS_KEY);
    assert!(r.vm.apply(|j| j.set_corner(uid, imported + 500)));
    r.time.advance(1_000);
    assert_eq!(r.said.take().last().map(String::as_str), Some("This browser is not keeping your changes, so other pages will not see them."));
}

#[test]
fn an_action_whose_flush_finds_the_scenario_gone_stops_there_with_the_baseline_shown() {
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_design_model::scenario_terms::Action;
    let actions: [(&str, fn(&JunctionVm) -> bool); 5] = [
        ("switch", |vm| vm.switch_scenario(None)),
        ("create", |vm| vm.create_scenario("Protected")),
        ("duplicate", |vm| vm.duplicate_scenario("Copy")),
        ("rename", |vm| vm.rename_scenario("Renamed")),
        ("delete", |vm| vm.delete_scenario()),
    ];
    for (what, action) in actions {
        let (r, binding) = city_rig();
        let imported = corner(&r);
        assert!(r.vm.create_scenario("Raised"));
        let id = r.vm.scenario_state().active_now().unwrap();
        let uid = r.vm.read(|j| j.current().arms[0].uid);
        assert!(r.vm.apply(|j| j.set_corner(uid, imported + 1_000)));
        binding.act(Action::Delete(id)).unwrap();
        r.said.take();
        assert!(!action(&r.vm), "{what}: it stops once the flush found the scenario gone");
        assert_eq!(
            r.said.take(),
            ["That scenario is no longer here: it was deleted elsewhere, so your last change to it was not kept. Now showing the baseline."],
            "{what}"
        );
        assert_eq!(r.vm.scenario_state().refusal(), None, "{what}");
        assert_eq!(r.vm.scenario_state().active_now(), None, "{what}");
        assert!(binding.scenarios().is_empty(), "{what}");
        assert_eq!((corner(&r), kept_corner(&binding, None)), (imported, imported), "{what}");
    }
}

#[test]
fn a_scenario_deleted_elsewhere_while_only_a_part_was_chosen_in_it_says_no_change_was_lost() {
    use crate::junction::model::Target;
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_design_model::scenario_terms::Action;
    let (r, binding) = city_rig();
    assert!(r.vm.create_scenario("Raised"));
    let id = r.vm.scenario_state().active_now().unwrap();
    let uid = r.vm.read(|j| j.current().arms[0].uid);
    r.vm.select(Target::Arm(uid));
    r.vm.select_relative(1);
    assert!(!r.vm.redo());
    binding.act(Action::Delete(id)).unwrap();
    r.said.take();
    r.time.advance(1_000);
    assert_eq!(r.said.take(), ["That scenario is no longer here: it was deleted elsewhere. Now showing the baseline."]);
    assert_eq!(r.vm.scenario_state().active_now(), None);
}

#[test]
fn the_baseline_shown_for_a_scenario_deleted_elsewhere_keeps_the_part_chosen() {
    use crate::junction::model::Target;
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_design_model::scenario_terms::Action;
    let (r, binding) = city_rig();
    assert!(r.vm.create_scenario("Raised"));
    let id = r.vm.scenario_state().active_now().unwrap();
    let uid = r.vm.read(|j| j.current().arms[1].uid);
    r.vm.select(Target::Corner(uid));
    let corner_mm = r.vm.read(|j| j.current().arms[1].corner_mm);
    assert!(r.vm.apply(|j| j.set_corner(uid, corner_mm + 1_000)));
    binding.act(Action::Delete(id)).unwrap();
    r.time.advance(1_000);
    assert_eq!(r.vm.scenario_state().active_now(), None);
    assert_eq!(r.vm.read(|j| j.selected), Target::Corner(uid), "the corner is still chosen in the baseline, which has it");
}

#[test]
fn shown_read_only_the_scenarios_can_be_looked_at_and_no_action_on_them_is_taken() {
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_ports_model::ports::{Ports, Storage, test_ports};
    use cityloom_util_ports_model::scoped::ScopedStorage;
    let (ports, said, root) = test_ports();
    let writable: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root.clone(), "p1"));
    let node = CityStore::sample(writable.clone()).open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let id = CityStore::sample(writable).change_junction_scenarios(node, |s, base| s.create("Raised", base.clone())).unwrap();
    let storage: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root.clone(), "p1").only_to_read());
    let store = CityStore::sample(storage.clone());
    let junction = store.open().junction_editor(node, 0).unwrap();
    let binding = CityBinding::junction(store, node);
    let vm = JunctionVm::new(
        Ports { storage, ..ports },
        cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En),
        junction,
        Some(Rc::new(binding.clone())),
    );
    assert!(vm.switch_scenario(Some(id)), "looking at a scenario is choosing, which goes on");
    said.take();
    let actions: [(&str, &dyn Fn() -> bool); 3] =
        [("create", &|| vm.create_scenario("Protected")), ("rename", &|| vm.rename_scenario("Renamed")), ("delete", &|| vm.delete_scenario())];
    for (what, action) in actions {
        assert!(!action(), "{what}");
        assert_eq!(said.take(), ["This design is open read-only: nothing can be changed."], "{what}");
    }
    assert_eq!(binding.scenarios(), [(id, "Raised".to_string())]);
}

#[test]
fn a_junction_edit_made_a_moment_before_a_sync_is_not_lost() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let arm = r.vm.edit(|j| j.current().arms[0].uid);
    assert!(r.vm.edit(|j| j.set_corner(arm, 7_000)));
    assert_eq!(binding.store.open().view(0).edited, 0, "still waiting in the keeper");
    r.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.core.read(|j| j.current().arms[0].corner_mm), 7_000);
    assert!(r.said.take().is_empty());
    assert_eq!(binding.store.open().view(0).edited, 1);
}

#[test]
fn a_junction_whose_own_change_lost_says_so_and_keeps_its_selection() {
    use crate::junction::model::Target;
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let node = binding.node().unwrap();
    let arm = r.vm.edit(|j| j.current().arms[0].uid);
    r.vm.edit(|j| j.select(Target::Arm(arm)));
    r.time.advance(1_000);
    let mut j = binding.store.open().junction_editor(node, 0).unwrap();
    assert!(j.set_corner(arm, 7_000));
    assert!(binding.store.write_junction(node, j.snapshot()));
    r.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Replaced }]);
    assert_eq!(r.said.take(), ["Your change to this place was replaced by a later one."]);
    assert_eq!(r.vm.core.read(|j| j.selected), Target::Arm(arm), "the selection survives the reload");
}

#[test]
fn a_change_to_an_arms_street_reloads_the_junction() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let node = binding.node().unwrap();
    let city = binding.store.open();
    let edge = city.view(0).edges.iter().find(|e| e.a == node || e.b == node).expect("an arm's street").uid;
    let mut s = city.street_editor(edge, 0).unwrap().snapshot();
    s.segments[0].width_mm -= 100;
    s.segments[1].width_mm += 100;
    let sections = |r: &Rig| r.vm.core.read(|j| j.current().arms.iter().map(|a| a.section.clone()).collect::<Vec<_>>());
    let before = sections(&r);
    assert!(binding.store.write_street(edge, s));
    r.said.take();
    let key = binding.store.open().street_key(edge).unwrap();
    hub::publish(&[Change { id: crate::sync::model::Id::new(crate::sync::model::Kind::Street, &key), origin: Origin::Remote }]);
    assert_ne!(sections(&r), before, "the junction read its arm's street again");
    assert_eq!(r.said.take(), ["Updated from another device."]);
}

fn city_rig() -> (Rig, CityBinding) {
    let (ports, said, storage, time) = test_ports_with_time();
    let store = CityStore::sample(ports.storage.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let junction = store.open().junction_editor(node, 0).unwrap();
    let binding = CityBinding::junction(store, node);
    (
        Rig {
            vm: JunctionVm::new(
                ports,
                cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En),
                junction,
                Some(Rc::new(binding.clone())),
            ),
            said,
            time,
            storage,
        },
        binding,
    )
}

/// The first arm's corner radius as the editor holds it, and as the city keeps design `scenario`.
fn corner(r: &Rig) -> i32 {
    r.vm.read(|j| j.current().arms[0].corner_mm)
}

fn kept_corner(binding: &CityBinding, scenario: Option<u32>) -> i32 {
    binding.junction_editor(scenario).unwrap().current().arms[0].corner_mm
}

fn last_said(r: &Rig) -> String {
    r.said.take().pop().unwrap_or_default()
}

#[test]
fn two_named_scenarios_are_made_and_switching_between_them_and_the_baseline_loses_nothing() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, binding) = city_rig();
    assert!(r.vm.scenarios_offered());
    assert_eq!(r.vm.scenario_state().active_now(), None, "the page opens on the baseline");
    let baseline = corner(&r);
    assert!(r.vm.create_scenario("Wider bike lane"));
    assert_eq!(last_said(&r), "Scenario “Wider bike lane” made from the baseline. Now editing it.");
    let wider = r.vm.scenario_state().active_now().unwrap();
    let uid = r.vm.read(|j| j.current().arms[0].uid);
    assert!(r.vm.apply(|j| j.set_corner(uid, baseline + 1_000)));
    assert!(r.vm.create_scenario("Parking kept"));
    let parking = r.vm.scenario_state().active_now().unwrap();
    assert_eq!(corner(&r), baseline, "a new scenario starts as the baseline");
    assert!(r.vm.switch_scenario(Some(wider)));
    assert_eq!(last_said(&r), "Now showing scenario “Wider bike lane”.");
    assert_eq!(corner(&r), baseline + 1_000);
    assert!(r.vm.switch_scenario(None));
    assert_eq!(corner(&r), baseline);
    assert!(r.vm.switch_scenario(Some(parking)));
    r.vm.flush();
    assert_eq!((kept_corner(&binding, None), kept_corner(&binding, Some(wider)), kept_corner(&binding, Some(parking))), (baseline, baseline + 1_000, baseline));
    assert_eq!(binding.store.open().view(0).edited, 0, "the map reads the baseline");
}

#[test]
fn right_after_a_switch_undo_has_nothing_to_undo_and_start_over_touches_only_the_design_shown() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, binding) = city_rig();
    let uid = r.vm.read(|j| j.current().arms[0].uid);
    let imported = corner(&r);
    assert!(r.vm.apply(|j| j.set_corner(uid, imported + 500)), "an edit of the baseline");
    assert!(r.vm.create_scenario("Raised"));
    let raised = r.vm.scenario_state().active_now().unwrap();
    assert!(r.vm.apply(|j| j.set_corner(uid, imported + 1_000)));
    assert!(r.vm.create_scenario("Protected"));
    let protected = r.vm.scenario_state().active_now().unwrap();
    assert!(r.vm.apply(|j| j.set_corner(uid, imported + 1_500)));
    let (ports, _, _, _) = test_ports_with_time();
    let again = JunctionVm::new(
        ports,
        cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En),
        binding.junction_editor(None).unwrap(),
        Some(Rc::new(binding.clone())),
    );
    for vm in [&r.vm, &again] {
        assert!(vm.switch_scenario(Some(raised)));
        assert!(!vm.view_now().can_undo, "nothing was done in it since it was shown");
        assert!(!vm.undo());
        assert_eq!(vm.read(|j| j.current().arms[0].corner_mm), imported + 1_000);
        vm.flush();
    }
    let kept = |s| kept_corner(&binding, s);
    assert_eq!((kept(None), kept(Some(raised)), kept(Some(protected))), (imported + 500, imported + 1_000, imported + 1_500));
    assert!(r.vm.reset());
    r.vm.flush();
    assert_eq!((kept(None), kept(Some(raised)), kept(Some(protected))), (imported + 500, imported, imported + 1_500), "start over: the scenario shown only");
    assert!(r.vm.undo(), "and it can be undone");
    r.vm.flush();
    assert_eq!(kept(Some(raised)), imported + 1_000);
    assert!(!r.vm.undo());
}

#[test]
fn start_over_in_a_scenario_made_from_a_junction_never_edited_can_be_undone() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, binding) = city_rig();
    let imported = corner(&r);
    assert!(r.vm.create_scenario("Raised"));
    let id = r.vm.scenario_state().active_now().unwrap();
    let uid = r.vm.read(|j| j.current().arms[0].uid);
    assert!(r.vm.apply(|j| j.set_corner(uid, imported + 1_000)));
    assert!(r.vm.reset());
    assert_eq!(corner(&r), imported);
    assert!(r.vm.undo(), "the edit comes back");
    r.vm.flush();
    assert_eq!(kept_corner(&binding, Some(id)), imported + 1_000);
}

#[test]
fn an_edit_in_a_scenario_changes_only_it_and_can_be_undone() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, binding) = city_rig();
    let baseline = corner(&r);
    assert!(r.vm.create_scenario("Raised"));
    let id = r.vm.scenario_state().active_now().unwrap();
    let uid = r.vm.read(|j| j.current().arms[0].uid);
    assert!(r.vm.apply(|j| j.set_corner(uid, baseline + 1_000)));
    r.time.advance(1_000);
    assert_eq!((kept_corner(&binding, Some(id)), kept_corner(&binding, None)), (baseline + 1_000, baseline));
    assert!(r.vm.undo());
    r.vm.flush();
    assert_eq!(kept_corner(&binding, Some(id)), baseline);
    assert!(r.vm.redo());
    r.vm.flush();
    assert_eq!((kept_corner(&binding, Some(id)), kept_corner(&binding, None)), (baseline + 1_000, baseline));
}

#[test]
fn a_junction_scenario_is_duplicated_renamed_and_deleted_and_a_refusal_is_said_in_the_language_of_the_page() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, binding) = city_rig();
    assert!(r.vm.create_scenario("Raised"));
    assert!(r.vm.duplicate_scenario("Raised, protected"));
    assert!(r.vm.rename_scenario("Protected"));
    assert_eq!(last_said(&r), "Scenario “Raised, protected” renamed “Protected”.");
    r.vm.i18n().set(cityloom_util_text_model::i18n::Locale::FrCa);
    assert!(!r.vm.rename_scenario("raised"));
    assert_eq!(last_said(&r), "Un autre scénario s’appelle déjà «\u{a0}raised\u{a0}».");
    assert!(!r.vm.delete_scenario());
    assert_eq!(last_said(&r), "Supprimer le scénario «\u{a0}Protected\u{a0}»? Appuyez sur Confirmer la suppression pour le supprimer.");
    assert!(r.vm.delete_scenario());
    assert_eq!(last_said(&r), "Scénario «\u{a0}Protected\u{a0}» supprimé. La référence est maintenant affichée.");
    assert_eq!(binding.scenarios().into_iter().map(|(_, n)| n).collect::<Vec<_>>(), ["Raised"]);
    assert!(!rig(0).vm.scenarios_offered(), "a sample junction outside the city keeps none");
}

#[test]
fn a_sync_that_leaves_a_crossing_on_call_unwalked_says_so_after_the_update() {
    use crate::junction::model::SIGNAL;
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let node = binding.node().unwrap();
    // Another device makes it a signal, puts a crossing on call and walks it in no phase.
    let mut j = binding.store.open().junction_editor(node, 0).unwrap();
    let _ = j.set_control(SIGNAL);
    let arm = j.current().arms.iter().find(|a| a.crossing.is_some()).unwrap().uid;
    assert!(j.set_on_call(arm, true));
    let plan = crate::junction::model::signal::plan(j.current(), 0).unwrap();
    for i in (0..plan.phases.len()).filter(|&i| plan.phases[i].walks.contains(&arm)) {
        assert!(j.set_phase_walk(i, arm, false));
    }
    assert!(binding.store.write_junction(node, j.snapshot()));
    r.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    let t = r.said.take();
    assert_eq!(t.len(), 1);
    assert!(t[0].starts_with("Updated from another device. The crossing of "), "{t:?}");
    assert!(t[0].ends_with("is on call, but no phase walks it, so its calls are not served. Walk it in a phase, or put it back on recall."), "{t:?}");
}

/// The junction of `city_rig`'s record as another device writes it: a signal, its first crossing put on call.
fn on_call_record(binding: &CityBinding) -> (u32, State) {
    use crate::junction::model::SIGNAL;
    let node = binding.node().unwrap();
    let mut j = binding.store.open().junction_editor(node, 0).unwrap();
    let _ = j.set_control(SIGNAL);
    let arm = j.current().arms.iter().find(|a| a.crossing.is_some()).unwrap().uid;
    assert!(j.set_on_call(arm, true));
    (node, j.snapshot())
}

#[test]
fn a_sync_that_opens_the_junction_off_a_signal_says_the_calls_it_took_off_once() {
    use crate::junction::model::PRIORITY;
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    // The record holds a crossing on call on a junction that is no signal (an older build's, say).
    let (node, mut state) = on_call_record(&binding);
    state.control = PRIORITY;
    assert!(binding.store.write_junction(node, state.clone()));
    r.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.said.take(), ["Updated from another device. 1 crossing was taken off call as the junction opened: it is not run by a signal."]);
    // Another change comes, the record still holding the call: the sync took nothing off this time.
    state.arms[1].corner_mm += 1_000;
    assert!(binding.store.write_junction(node, state));
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.said.take(), ["Updated from another device."]);
}

#[test]
fn a_sync_that_suspends_the_signal_says_its_crossings_stay_on_call() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    use cityloom_util_text_model::catalogue::StreetClass;
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let (node, state) = on_call_record(&binding);
    assert!(binding.store.write_junction(node, state));
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    r.said.take();
    // Every street but the one on call is made a walkway elsewhere: one street of traffic, the signal suspended.
    let opened = binding.store.open().junction_editor(node, 0).unwrap();
    let on_call = opened.current().arms.iter().find(|a| a.calls.is_some()).unwrap().uid;
    for a in opened.current().arms.iter().filter(|a| a.uid != on_call) {
        let mut walkway = a.section.clone().unwrap();
        walkway.class = StreetClass::Pedestrian;
        assert!(binding.store.write_street(a.edge, walkway));
    }
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    let t = r.said.take();
    assert!(r.vm.view_now().calls_kept == 1, "suspended, the call kept");
    assert_eq!(t, ["Updated from another device. 1 crossing stays on call for when the signal runs again."]);
}

fn arm(vm: &JunctionVm, bearing: i32) -> u32 {
    vm.read(|j| j.current().arms.iter().find(|a| a.bearing == bearing).unwrap().uid)
}

#[test]
fn a_sandbox_keeps_nothing_in_storage() {
    let r = rig(0);
    let n = arm(&r.vm, 0);
    r.vm.edit(|j| j.set_corner(n, 7_000));
    r.time.advance(1_000);
    assert_eq!(r.time.pending(), 0);
    assert_eq!(r.storage.recall(crate::city::edits::EDITS_KEY), None);
}

#[test]
fn what_is_made_of_a_city_junction_is_kept_in_the_city_a_moment_after_the_last_change() {
    let (r, binding) = city_rig();
    let n = r.vm.view_now().arms[0].uid;
    assert!(r.vm.edit(|j| j.set_corner(n, 7_000)));
    r.time.advance(200);
    assert_eq!(binding.store.open().view(0).edited, 0, "not yet");
    assert!(r.vm.edit(|j| j.set_corner(n, 7_500)));
    r.time.advance(200);
    assert_eq!(binding.store.open().view(0).edited, 0);
    r.time.advance(100);
    assert_eq!(binding.store.open().view(0).edited, 1);
    assert!(r.said.take().is_empty());
}

#[test]
fn leaving_the_page_keeps_what_is_waiting_at_once() {
    let (r, binding) = city_rig();
    let n = r.vm.view_now().arms[0].uid;
    r.vm.edit(|j| j.set_corner(n, 7_000));
    r.vm.flush();
    assert_eq!(binding.store.open().view(0).edited, 1);
}

#[test]
fn a_city_that_cannot_be_written_is_said_once_and_the_page_goes_on() {
    let (r, _) = city_rig();
    r.storage.blocked(true);
    let n = r.vm.view_now().arms[0].uid;
    r.vm.edit(|j| j.set_corner(n, 7_000));
    r.time.advance(300);
    r.vm.edit(|j| j.set_corner(n, 7_500));
    r.time.advance(300);
    assert_eq!(
        r.said.take(),
        vec![
            cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En)
                .tr_now("not-kept", &cityloom_util_text_model::i18n::Args::new())
        ]
    );
    assert_eq!(r.vm.read(|j| j.arm(n).unwrap().corner_mm), 7_500);
}

#[test]
fn only_selecting_on_a_place_never_edited_marks_nothing_for_the_sync() {
    let (r, _) = city_rig();
    let arm = r.vm.read(|j| j.current().arms[0].uid);
    r.vm.select(crate::junction::model::Target::Arm(arm));
    r.vm.flush();
    r.time.advance(1_000);
    assert_eq!(r.storage.recall(crate::sync::model::SYNC_KEY), None, "looking is not editing");
}

#[test]
fn a_junction_edited_in_two_tabs_keeps_the_later_edit_and_the_other_as_a_scenario() {
    let (a, binding) = city_rig();
    let (mut ports, said, _, _) = test_ports_with_time();
    ports.storage = a.storage.clone();
    let node = binding.node().unwrap();
    let store = CityStore::sample(ports.storage.clone());
    let junction = store.open().junction_editor(node, 0).unwrap();
    let i18n = cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En);
    let b = JunctionVm::new(ports, i18n, junction, Some(Rc::new(CityBinding::junction(store, node))));
    let imported = corner(&a);
    let uid = a.vm.read(|j| j.current().arms[0].uid);
    assert!(a.vm.apply(|j| j.set_corner(uid, imported + 1_000)));
    a.vm.flush();
    assert!(b.apply(|j| j.set_corner(uid, imported + 500)));
    said.take();
    b.flush();
    assert_eq!(kept_corner(&binding, None), imported + 500, "the later edit stands");
    let kept: Vec<(String, i32)> = binding.scenarios().into_iter().map(|(id, name)| (name, kept_corner(&binding, Some(id)))).collect();
    assert_eq!(kept, [("Replaced version".to_string(), imported + 1_000)]);
    assert_eq!(said.take(), ["This place was also changed elsewhere. The other version is kept under Scenarios as “Replaced version”."]);
    assert!(b.apply(|j| j.set_corner(uid, imported)));
    b.flush();
    assert_eq!(binding.scenarios().len(), 1, "it goes on over what it wrote itself");
}

#[test]
fn an_edit_goes_to_the_junction_scenario_shown_even_where_another_tab_gave_it_another_number_since() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, binding) = city_rig();
    let before = corner(&r);
    assert!(r.vm.create_scenario("Mine"));
    let shown = r.vm.scenario_state().active_now().unwrap();
    let uid = r.vm.read(|j| j.current().arms[0].uid);
    assert!(r.vm.apply(|j| j.set_corner(uid, before + 500)));
    CityStore::sample(r.storage.clone())
        .change_junction_scenarios(binding.node().unwrap(), |s, baseline| {
            s.delete(shown)?;
            s.create("Theirs", baseline.clone())?;
            s.create("Mine", baseline.clone())
        })
        .unwrap();
    r.vm.flush();
    let kept: Vec<(String, i32)> = binding.scenarios().into_iter().map(|(id, name)| (name, kept_corner(&binding, Some(id)))).collect();
    assert_eq!(kept, [("Theirs".to_string(), before), ("Mine".to_string(), before + 500)]);
}

#[test]
fn a_junction_edit_written_over_a_merge_is_not_said_to_have_lost_to_it() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let before = corner(&r);
    let store = CityStore::sample(r.storage.clone());
    let node = binding.node().unwrap();
    let mut elsewhere = store.open().junction_editor(node, 0).unwrap();
    let uid = elsewhere.snapshot().arms[0].uid;
    assert!(elsewhere.set_corner(uid, before + 1_000));
    assert!(store.write_junction(node, elsewhere.snapshot()));
    assert!(r.vm.apply(|j| j.set_corner(uid, before + 500)));
    r.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::OursKept(vec!["Mine".into()]) }]);
    assert_eq!((corner(&r), kept_corner(&binding, None)), (before + 500, before + 500), "the edit stands");
    assert_eq!(last_said(&r), "This place was also changed elsewhere. The versions replaced are kept under Scenarios: Mine, Replaced version.");
}
