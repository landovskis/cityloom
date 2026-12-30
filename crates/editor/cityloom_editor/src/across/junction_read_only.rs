//! A junction of a real city shown read-only.

use crate::junction::model::Junction;
use crate::junction::vm::JunctionVm;
use cityloom_util_ports_model::ports::Ports;
use std::rc::Rc;

use crate::city::binding::CityBinding;
use crate::city::store::CityStore;
use crate::junction::model::signal::Pattern;
use crate::junction::model::{SIGNAL, Target};
use cityloom_util_ports_model::ports::{ManualScheduler, MemoryStorage, RecordingAnnouncer, Storage, test_ports_with_time};
use cityloom_util_ports_model::scoped::ScopedStorage;
use cityloom_util_text_model::i18n::Locale;

struct Rig {
    vm: Rc<JunctionVm>,
    said: Rc<RecordingAnnouncer>,
    time: Rc<ManualScheduler>,
    storage: Rc<MemoryStorage>,
}

fn stored(storage: &MemoryStorage) -> Vec<(String, Option<String>)> {
    let mut keys = storage.keys();
    keys.sort();
    keys.into_iter().map(|k| (k.clone(), storage.recall(&k))).collect()
}

/// A junction of project `p1` signalled and with a corner changed before (so there is something to undo and start
/// over from), opened on a page that views the project read-only, in `locale`.
fn rig_in(locale: Locale) -> Rig {
    let (ports, said, storage, time) = test_ports_with_time();
    let own: Rc<dyn Storage> = Rc::new(ScopedStorage::new(storage.clone(), "p1"));
    let store = CityStore::sample(own);
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let mut j = store.open().junction_editor(node, 0).unwrap();
    let arm = j.current().arms[0].uid;
    j.set_control(SIGNAL);
    assert!(j.set_corner(arm, 7_000));
    assert!(j.add_plan("Night"), "a time-of-day plan to show");
    assert!(store.write_junction(node, j.snapshot()));
    let view: Rc<dyn Storage> = Rc::new(ScopedStorage::new(storage.clone(), "p1").only_to_read());
    let store = CityStore::sample(view.clone());
    let junction = store.open().junction_editor(node, 0).unwrap();
    let binding = CityBinding::junction(store, node);
    let vm = JunctionVm::new(Ports { storage: view, ..ports }, cityloom_util_text_model::word_testing::i18n_for(locale), junction, Some(Rc::new(binding)));
    Rig { vm, said, time, storage }
}

fn rig() -> Rig {
    rig_in(Locale::En)
}

const REFUSED: &str = "This design is open read-only: nothing can be changed.";

/// The region (the shell gives the one kept, on load and when chosen) changes the junction's drive side: shown
/// read-only it is not taken, and nothing is said, so a page opened with the other side kept says nothing on load.
#[test]
fn a_region_is_not_taken_and_nothing_is_said() {
    use crate::shell::Target;
    let r = rig();
    assert!(r.vm.region_is_design(), "the drive side is the design's");
    let (junction, region) = (r.vm.read(|j| j.snapshot()), r.vm.region_id());
    let left = cityloom_util_text_model::catalogue::REGIONS.iter().position(|g| g.id == "united-kingdom").unwrap();
    assert_ne!(region, "united-kingdom");
    assert!(!r.vm.apply_region(left));
    assert_eq!((r.vm.read(|j| j.snapshot()), r.vm.region_id()), (junction, region));
    assert!(r.said.take().is_empty());
}

#[test]
fn the_junction_says_it_is_read_only_and_one_opened_to_edit_is_not() {
    assert!(rig().vm.read_only());
    let (ports, ..) = test_ports_with_time();
    assert!(!JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), Junction::new(0), None).read_only());
}

#[test]
fn every_edit_command_is_refused_and_said_and_leaves_the_junction_and_the_storage_as_they_were() {
    let r = rig();
    let before = stored(&r.storage);
    let junction = r.vm.read(|j| j.snapshot());
    let arm = r.vm.view_now().arms[0].uid;
    assert!(r.vm.view_now().can_undo && r.vm.view_now().changed, "the earlier edit can be undone and started over from");
    assert!(r.vm.view_now().signal.is_some(), "a signal to plan");
    let refused: Vec<(&str, Box<dyn Fn(&JunctionVm) -> bool>)> = vec![
        ("apply", Box::new(move |vm| vm.apply(|j| j.set_corner(arm, 9_000)))),
        ("undo", Box::new(|vm| vm.undo())),
        ("redo", Box::new(|vm| vm.redo())),
        ("reset", Box::new(|vm| vm.reset())),
        ("turbo", Box::new(|vm| vm.choose_turbo(Some(0)))),
        ("pattern", Box::new(|vm| vm.choose_pattern(0, Pattern::Scramble))),
        ("walk", Box::new(move |vm| vm.toggle_phase_walk(0, arm))),
        ("ride", Box::new(move |vm| vm.toggle_phase_ride(0, arm))),
    ];
    for (what, command) in &refused {
        assert!(!command(&r.vm), "{what} is refused");
        assert_eq!(r.said.take(), [REFUSED], "{what} says why");
        assert_eq!(r.vm.read(|j| j.snapshot()), junction, "{what} changes nothing");
    }
    r.vm.load_sample(1);
    assert_eq!(r.said.take(), [REFUSED]);
    r.vm.flush();
    r.time.advance(1_000);
    assert_eq!(r.vm.read(|j| j.snapshot()), junction);
    assert_eq!(stored(&r.storage), before, "nothing written, nothing marked for the sync");
}

#[test]
fn a_calls_edit_is_refused_and_said_once_and_changes_nothing() {
    let r = rig();
    let before = stored(&r.storage);
    let junction = r.vm.read(|j| j.snapshot());
    let arm = r.vm.view_now().arms.iter().find(|a| a.crossing.is_some()).unwrap().uid;
    assert!(!r.vm.set_on_call(arm, true), "on call is refused");
    assert_eq!(r.said.take(), [REFUSED], "said once, the read-only sentence and no other reason");
    assert!(!r.vm.set_call_rate(arm, 20), "a rate is refused");
    assert_eq!(r.said.take(), [REFUSED]);
    assert!(!r.vm.set_detection(arm, crate::junction::model::calls::Detection::Passive), "a detection is refused");
    assert_eq!(r.said.take(), [REFUSED]);
    assert_eq!(r.vm.read(|j| j.snapshot()), junction, "nothing changed");
    r.vm.flush();
    r.time.advance(1_000);
    assert_eq!(stored(&r.storage), before, "nothing written, nothing marked for the sync");
}

#[test]
fn a_change_made_by_any_other_way_is_put_back_and_nothing_is_kept() {
    let r = rig();
    let before = stored(&r.storage);
    let junction = r.vm.read(|j| j.snapshot());
    let arm = r.vm.view_now().arms[0].uid;
    assert!(!r.vm.edit(|j| j.set_corner(arm, 9_000)), "the model took it, and the page refuses it: no edit to announce");
    assert_eq!(r.vm.read(|j| j.snapshot()), junction, "and it was put back");
    assert_eq!(r.said.take(), ["This design is open read-only: nothing can be changed."]);
    r.vm.flush();
    r.time.advance(1_000);
    assert_eq!(stored(&r.storage), before);
    assert!(r.said.take().is_empty());
}

#[test]
fn choosing_and_looking_still_work() {
    let r = rig();
    let before = stored(&r.storage);
    let arm = r.vm.view_now().arms[0].uid;
    r.vm.select(Target::Arm(arm));
    assert_eq!(r.vm.view_now().selected.uid, arm);
    assert!(!r.said.take().is_empty(), "the choice is said");
    let chosen = |vm: &JunctionVm| (vm.view_now().selected.kind, vm.view_now().selected.uid);
    let first = chosen(&r.vm);
    r.vm.select_relative(1);
    assert_ne!(chosen(&r.vm), first, "the next thing round the junction");
    r.vm.show_plan();
    assert!(r.vm.plan_shown(), "the signal plan can be looked at");
    r.said.take();
    assert!(r.vm.view_plan(1), "a time-of-day plan can be shown: it only chooses what is shown");
    assert_eq!(r.vm.read(|j| j.viewing()), 1);
    assert_eq!(r.said.take(), ["Showing plan “Night”: its timing and response settings are shown and edited."]);
    assert!(!r.vm.add_plan("Evening"));
    assert_eq!(r.said.take(), [REFUSED]);
    assert!(!r.vm.apply(|j| j.remove_plan(1)));
    assert_eq!(r.said.take(), [REFUSED]);
    r.vm.flush();
    r.time.advance(1_000);
    assert_eq!(stored(&r.storage), before);
}

#[test]
fn the_refusal_is_said_in_the_language_of_the_page() {
    let r = rig_in(Locale::FrCa);
    assert!(!r.vm.undo());
    assert_eq!(r.said.take(), ["Cet aménagement est ouvert en lecture seule\u{a0}: rien ne peut y être modifié."]);
}

#[test]
fn a_link_from_the_junction_keeps_the_project_read_only() {
    assert_eq!(rig().vm.link("street.html?street=7"), "street.html?street=7&project=p1&view=1");
}
