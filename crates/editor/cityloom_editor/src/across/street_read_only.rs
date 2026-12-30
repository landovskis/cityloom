//! A street of a real city shown read-only (`Storage::read_only`, a page opened with `project_id::VIEW`): every edit is refused, by the
//! page or by a command called as it is, and nothing reaches the city or the sync; choosing and looking still work.

use crate::city::binding::CityBinding;
use crate::city::store::CityStore;
use crate::street::model::CalmingKind;
use crate::street::model::Editor;
use crate::street::model::GreenForm;
use crate::street::model::{GreenKind, Template};
use crate::street::vm::StreetVm;
use crate::street::vm::add_menu::Item;
use crate::street::vm::areas::NoAreas;
use crate::street::vm::level::Level;
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_ports_model::ports::{ManualScheduler, MemoryStorage, RecordingAnnouncer, Storage, test_ports_with_time};
use cityloom_util_ports_model::scoped::ScopedStorage;
use cityloom_util_text_model::catalogue::{Side, kind_index};
use cityloom_util_text_model::i18n::Locale;
use std::rc::Rc;

struct Rig {
    vm: Rc<StreetVm>,
    said: Rc<RecordingAnnouncer>,
    time: Rc<ManualScheduler>,
    storage: Rc<MemoryStorage>,
}

/// Every key the browser holds, with its value.
fn stored(storage: &MemoryStorage) -> Vec<(String, Option<String>)> {
    let mut keys = storage.keys();
    keys.sort();
    keys.into_iter().map(|k| (k.clone(), storage.recall(&k))).collect()
}

/// A street of project `p1` edited once before (so there is something to undo and start over from), opened on a
/// page that views the project read-only, in `locale`.
fn rig_in(locale: Locale) -> Rig {
    let (ports, said, storage, time) = test_ports_with_time();
    let own: Rc<dyn Storage> = Rc::new(ScopedStorage::new(storage.clone(), "p1"));
    let store = CityStore::sample(own);
    let edge = store.open().view(0).edges[0].uid;
    let mut s = store.open().street_editor(edge, 0).unwrap().snapshot();
    s.segments[0].width_mm += 100;
    assert!(store.write_street(edge, s));
    let view: Rc<dyn Storage> = Rc::new(ScopedStorage::new(storage.clone(), "p1").only_to_read());
    let store = CityStore::sample(view.clone());
    let street = store.open().street_editor(edge, 0).unwrap();
    let binding = CityBinding::street(store, edge);
    let vm = StreetVm::new(
        Ports { storage: view, ..ports },
        cityloom_util_text_model::word_testing::i18n_for(locale),
        street,
        Some(std::rc::Rc::new(binding)),
        std::rc::Rc::new(NoAreas),
    );
    Rig { vm, said, time, storage }
}

fn rig() -> Rig {
    rig_in(Locale::En)
}

const REFUSED: &str = "This design is open read-only: nothing can be changed.";

/// The region (the shell gives the one kept, on load and when chosen) is the design's drive side: shown read-only
/// it is not taken, and nothing is said, so a page opened with the other side kept says nothing on load.
#[test]
fn a_region_is_not_taken_and_nothing_is_said() {
    use crate::shell::Target;
    let r = rig();
    assert!(r.vm.region_is_design(), "the drive side is the design's");
    let (street, region) = (r.vm.read(|e| e.snapshot()), r.vm.region_id());
    let left = cityloom_util_text_model::catalogue::REGIONS.iter().position(|g| g.id == "united-kingdom").unwrap();
    assert_ne!(region, "united-kingdom");
    assert!(!r.vm.apply_region(left));
    assert_eq!((r.vm.read(|e| e.snapshot()), r.vm.region_id()), (street, region));
    assert!(r.said.take().is_empty());
}

#[test]
fn the_street_says_it_is_read_only_and_one_opened_to_edit_is_not() {
    assert!(rig().vm.read_only());
    let (ports, ..) = test_ports_with_time();
    assert!(!StreetVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), Editor::new(0), None, std::rc::Rc::new(NoAreas)).read_only());
}

/// The hint under the drawing names only the keys that work: shown read-only, the arrows that choose.
#[test]
fn the_focus_hint_names_only_what_the_keys_still_do() {
    assert_eq!(rig().vm.focus_hint_key(), "st-focus-hint-read-only");
    let (ports, ..) = test_ports_with_time();
    assert_eq!(
        StreetVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), Editor::new(0), None, std::rc::Rc::new(NoAreas)).focus_hint_key(),
        "st-focus-hint"
    );
    let tr = |locale| cityloom_util_text_model::word_testing::i18n_for(locale).tr_now("st-focus-hint-read-only", &cityloom_util_text_model::i18n::Args::new());
    assert_eq!(tr(Locale::En), "Arrows select.");
    assert_eq!(tr(Locale::FrCa), "Les flèches sélectionnent.");
}

#[test]
fn every_edit_command_is_refused_and_said_and_leaves_the_street_and_the_storage_as_they_were() {
    let r = rig();
    let before = stored(&r.storage);
    let street = r.vm.read(|e| e.snapshot());
    let uid = r.vm.view_now().segments[0].uid;
    let (revisions, can) = (r.vm.view_now().revisions.len(), (r.vm.view_now().can_undo, r.vm.view_now().changed));
    assert!(can.0 && can.1, "the earlier edit can be undone and started over from");
    let travel = kind_index("travel").unwrap();
    let refused: Vec<(&str, Box<dyn Fn(&StreetVm) -> bool>)> = vec![
        ("apply", Box::new(move |vm| vm.apply(|e| e.nudge_width(uid, 100)))),
        ("undo", Box::new(|vm| vm.undo())),
        ("redo", Box::new(|vm| vm.redo())),
        ("reset", Box::new(|vm| vm.reset())),
        ("template", Box::new(|vm| vm.apply_template(Template::School))),
        ("measure", Box::new(|vm| vm.apply_measure("B1"))),
        ("transform", Box::new(|vm| vm.apply_choice(crate::street::vm::transform::Choice::Template(Template::Greenway)))),
        ("add a piece", Box::new(move |vm| vm.add_item(Item::Piece(travel)))),
        ("add green", Box::new(|vm| vm.add_green_clear(GreenForm::new(GreenKind::Bed)))),
        ("split", Box::new(|vm| vm.split_zone(None))),
        ("boundary", Box::new(|vm| vm.move_boundary(10_000))),
        ("boundary drag", Box::new(|vm| vm.begin_boundary_drag())),
        ("speed", Box::new(|vm| vm.set_speed(Some(30)))),
        ("calming", Box::new(|vm| vm.add_calming(CalmingKind::Table, 7_000))),
    ];
    for (what, command) in &refused {
        assert!(!command(&r.vm), "{what} is refused");
        assert_eq!(r.said.take(), [REFUSED], "{what} says why");
        assert_eq!(r.vm.read(|e| e.snapshot()), street, "{what} changes nothing");
    }
    r.vm.end_gesture(true);
    r.vm.flush();
    r.time.advance(1_000);
    assert_eq!(r.vm.read(|e| e.snapshot()), street);
    assert_eq!(r.vm.view_now().revisions.len(), revisions, "the earlier edit and nothing more");
    assert_eq!(stored(&r.storage), before, "nothing written, nothing marked for the sync");
}

#[test]
fn a_change_made_by_any_other_way_is_put_back_and_nothing_is_kept() {
    let r = rig();
    let before = stored(&r.storage);
    let street = r.vm.read(|e| e.snapshot());
    let uid = r.vm.view_now().segments[0].uid;
    let refused = "This design is open read-only: nothing can be changed.";
    assert!(!r.vm.edit(|e| e.nudge_width(uid, 100)), "the model took it, and the page refuses it: no edit to announce");
    assert_eq!(r.said.take(), [refused]);
    assert!(!r.vm.quiet(|e| e.remove(uid)));
    r.vm.quiet(|e| e.begin_gesture());
    assert!(!r.vm.quiet(|e| e.nudge_width(uid, 100)));
    r.vm.end_gesture(true);
    assert_eq!(r.vm.read(|e| e.snapshot()), street);
    r.time.advance(1_000);
    r.vm.flush();
    assert_eq!(stored(&r.storage), before);
    let said = r.said.take();
    assert!(!said.is_empty() && said.iter().all(|s| s == refused), "each change refused and said, none announced as an edit: {said:?}");
}

#[test]
fn choosing_and_looking_still_work() {
    let r = rig();
    let before = stored(&r.storage);
    let uid = r.vm.view_now().segments[1].uid;
    r.vm.select(Some(uid));
    assert_eq!(r.vm.view_now().selected, Some(uid));
    assert!(!r.said.take().is_empty(), "the choice is said");
    r.vm.select_relative(1);
    assert_ne!(r.vm.view_now().selected, Some(uid));
    r.vm.show_level(Level::Street);
    assert_eq!(r.vm.level(), Level::Street);
    r.vm.quiet(|e| e.set_time(8 * 60));
    assert_eq!(r.vm.view_now().time_min, 8 * 60, "the time of day shown is not the street");
    r.vm.select_curb(Side::Right, 0);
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
fn a_link_from_the_street_keeps_the_project_read_only() {
    assert_eq!(rig().vm.link("map.html"), "map.html?project=p1&view=1");
}
