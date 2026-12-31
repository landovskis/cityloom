//! The street's view-model (`street::vm`) over a real city and its areas' rules.

use crate::city::binding::CityBinding;
use crate::city::store::CityStore;
use crate::restriction::fixtures::{bent_midpoint, bent_store, square};
use crate::restriction::model::Rule;
use crate::restriction::on_street::HeldAreas;
use crate::restriction::store::RestrictionStore;
use crate::street::model::Editor;
use crate::street::model::StreetExt;
use crate::street::model::{Street, ZoneEnd, ZoneFrame, zoned};
use crate::street::vm::StreetVm;
use crate::street::vm::areas::NoAreas;
use crate::street::vm::home::StreetHome;
use crate::street::vm::impact::Impact;
use crate::street::vm::level::Level;
use crate::street::vm::text;
use crate::sync::model::{Change, Origin};
use cityloom_util_design_model::scenario_terms::ScenarioStore;
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_ports_model::ports::{ManualScheduler, MemoryStorage, RecordingAnnouncer, test_ports_with_time};
use cityloom_util_text_model::catalogue::Side;
use cityloom_util_text_model::i18n::Locale;
use std::rc::Rc;

struct Rig {
    vm: Rc<StreetVm>,
    said: Rc<RecordingAnnouncer>,
    time: Rc<ManualScheduler>,
    storage: Rc<MemoryStorage>,
}

fn rig(sample: usize) -> Rig {
    let (ports, said, storage, time) = test_ports_with_time();
    Rig {
        vm: StreetVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), Editor::new(sample), None, std::rc::Rc::new(NoAreas)),
        said,
        time,
        storage,
    }
}

fn city_rig() -> (Rig, CityBinding) {
    let (ports, said, storage, time) = test_ports_with_time();
    let store = CityStore::sample(ports.storage.clone());
    let edge = store.open().view(0).edges[0].uid;
    let street = store.open().street_editor(edge, 0).unwrap();
    let binding = CityBinding::street(store, edge);
    (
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
        },
        binding,
    )
}

/// The width of the rig's first piece, as the editor holds it.
fn width(r: &Rig) -> i32 {
    r.vm.view_now().segments[0].width_mm
}

/// The width of the first piece of design `scenario` as the city keeps it.
fn kept_width(binding: &CityBinding, scenario: Option<u32>) -> i32 {
    binding.street_editor(scenario).unwrap().snapshot().segments[0].width_mm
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
    let baseline = width(&r);
    assert!(r.vm.create_scenario("Wider bike lane"));
    assert_eq!(last_said(&r), "Scenario “Wider bike lane” made from the baseline. Now editing it.");
    let wider = r.vm.scenario_state().active_now().unwrap();
    let uid = first(&r.vm);
    assert!(r.vm.apply(|e| e.nudge_width(uid, 200)));
    assert!(r.vm.create_scenario("  Parking kept "));
    let parking = r.vm.scenario_state().active_now().unwrap();
    assert_eq!(width(&r), baseline, "a new scenario starts as the baseline, whatever was shown");
    let names: Vec<String> = r.vm.scenario_state().items().into_iter().map(|i| i.name).collect();
    assert_eq!(names, ["Wider bike lane", "Parking kept"]);
    assert!(r.vm.switch_scenario(Some(wider)));
    assert_eq!(last_said(&r), "Now showing scenario “Wider bike lane”.");
    assert_eq!(width(&r), baseline + 200, "the edit made in it, written when it was left");
    assert!(r.vm.switch_scenario(None));
    assert_eq!(last_said(&r), "Now showing the baseline.");
    assert_eq!(width(&r), baseline);
    assert!(r.vm.switch_scenario(Some(parking)));
    assert_eq!(width(&r), baseline);
    r.vm.flush();
    assert_eq!((kept_width(&binding, None), kept_width(&binding, Some(wider)), kept_width(&binding, Some(parking))), (baseline, baseline + 200, baseline));
    assert_eq!(binding.store.open().view(0).edited, 0, "the map reads the baseline");
}

#[test]
fn an_edit_in_a_scenario_changes_only_it_and_can_be_undone_and_redone() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, binding) = city_rig();
    let uid = first(&r.vm);
    assert!(r.vm.apply(|e| e.nudge_width(uid, -100)), "an edit of the baseline");
    let baseline = width(&r);
    assert!(r.vm.create_scenario("Wider bike lane"));
    let id = r.vm.scenario_state().active_now().unwrap();
    assert!(r.vm.apply(|e| e.nudge_width(uid, 300)));
    r.vm.flush();
    assert_eq!((kept_width(&binding, Some(id)), kept_width(&binding, None)), (baseline + 300, baseline), "only the scenario changed");
    assert!(r.vm.undo());
    r.vm.flush();
    assert_eq!(kept_width(&binding, Some(id)), baseline, "undone in the scenario");
    assert!(r.vm.redo());
    r.time.advance(1_000);
    assert_eq!(kept_width(&binding, Some(id)), baseline + 300, "redone, and kept by the keeper as any edit is");
    assert_eq!(kept_width(&binding, None), baseline);
}

#[test]
fn right_after_a_switch_undo_has_nothing_to_undo_and_start_over_touches_only_the_design_shown() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, binding) = city_rig();
    let uid = first(&r.vm);
    assert!(r.vm.apply(|e| e.nudge_width(uid, -100)), "an edit of the baseline");
    let baseline = width(&r);
    assert!(r.vm.create_scenario("Wider bike lane"));
    let wider = r.vm.scenario_state().active_now().unwrap();
    assert!(r.vm.apply(|e| e.nudge_width(uid, 300)));
    assert!(r.vm.create_scenario("Parking kept"));
    let parking = r.vm.scenario_state().active_now().unwrap();
    assert!(r.vm.apply(|e| e.nudge_width(uid, 100)));
    // this page, and a page opened again on the same street (a reload), each switching to a scenario
    let (ports, _, _, _) = test_ports_with_time();
    let again = StreetVm::new(
        ports,
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        binding.street_editor(None).unwrap(),
        Some(std::rc::Rc::new(binding.clone())),
        std::rc::Rc::new(NoAreas),
    );
    for vm in [&r.vm, &again] {
        assert!(vm.switch_scenario(Some(wider)));
        assert!(!vm.view_now().can_undo, "nothing was done in it since it was shown");
        assert!(!vm.undo());
        assert_eq!(vm.view_now().segments[0].width_mm, baseline + 300);
        vm.flush();
    }
    assert_eq!(
        (kept_width(&binding, None), kept_width(&binding, Some(wider)), kept_width(&binding, Some(parking))),
        (baseline, baseline + 300, baseline + 100)
    );
    // Start over gives the street as imported, in the scenario shown only, as a step undo takes back
    assert!(r.vm.reset());
    r.vm.flush();
    let imported = binding.store.open().street_editor_today(binding_edge(&binding), 0).unwrap().snapshot().segments[0].width_mm;
    assert_eq!((kept_width(&binding, None), kept_width(&binding, Some(wider)), kept_width(&binding, Some(parking))), (baseline, imported, baseline + 100));
    assert!(r.vm.undo());
    r.vm.flush();
    assert_eq!(kept_width(&binding, Some(wider)), baseline + 300);
    assert!(!r.vm.undo());
}

/// The city rig's street with every piece sourced from way 7 (version 3), kept as the city's street `edge`, and a
/// network holding that way; a page opened over it.
fn sourced_rig(tag: &str) -> (Rig, CityBinding, u32) {
    use crate::city::store::CityStore;
    use cityloom_streetsmodel::street::ReadWay;
    use cityloom_streetsmodel::street::{PieceSource, RoadSide};
    use cityloom_streetsmodel::{Network, SourceWay};
    let (ports, said, storage, time) = test_ports_with_time();
    let store = CityStore::sample(ports.storage.clone());
    let edge = store.open().view(0).edges[0].uid;
    let mut street = store.open().street_editor(edge, 0).unwrap().snapshot();
    street.pieces_sourced = true;
    for piece in &mut street.segments {
        piece.source = Some(PieceSource {
            kind: piece.kind,
            read_width_mm: piece.width_mm,
            width_mm: piece.width_mm,
            direction: piece.direction,
            variants: Vec::new(),
            side: RoadSide::Middle,
            lanes: Vec::new(),
            ways: vec![ReadWay { id: 7, version: Some(3), against: false }],
            tracks: Vec::new(),
        });
    }
    let way = SourceWay { id: 7, version: Some(3), tags: [("name".to_string(), tag.to_string())].into() };
    assert!(store.keep_network(&Network { ways: vec![way], ..Network::default() }));
    let binding = CityBinding::street(store, edge);
    let editor = Editor::from_street(&street, &street, 0);
    let vm = StreetVm::new(
        ports,
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        editor,
        Some(std::rc::Rc::new(binding.clone())),
        std::rc::Rc::new(NoAreas),
    );
    let uid = street.segments[0].uid;
    (Rig { vm, said, time, storage }, binding, uid)
}

fn name_tag(source: Option<crate::street::vm::osm_source::OsmSource>) -> Option<String> {
    use crate::street::vm::osm_source::OsmSource;
    let (OsmSource::AsRead(read) | OsmSource::Edited { read, .. }) = source? else { return None };
    read.ways[0].tags.as_ref()?.others.iter().find(|(k, _)| k == "name").map(|(_, v)| v.clone())
}

#[test]
fn the_section_reads_the_kept_networks_ways_once() {
    let (r, binding, uid) = sourced_rig("Main");
    assert_eq!(name_tag(r.vm.osm_source(uid)).as_deref(), Some("Main"));
    // the network goes: what the page read stays
    assert!(binding.store.keep_network(&cityloom_streetsmodel::Network::default()));
    assert_eq!(name_tag(r.vm.osm_source(uid)).as_deref(), Some("Main"));
    assert_eq!(r.vm.osm_source(uid + 1000), None, "no such piece");
}

#[test]
fn a_piece_of_another_stretch_shows_that_stretch_s_source() {
    use crate::street::vm::osm_source::OsmSource;
    let (r, _binding, uid) = sourced_rig("Main");
    let mut street = r.vm.read(|e| e.snapshot());
    let mut own = street.segments.clone();
    own[0].source.as_mut().unwrap().ways[0].id = 8;
    // a section of its own holds other pieces: one that only reads other ways is the base section
    own[1].width_mm += 100;
    street = crate::street::model::zoned(street, &[0, 50_000], 100_000);
    street.zones[1].segments = Some(own);
    let editor = Editor::from_street(&street, &street, 0);
    let vm =
        StreetVm::new(r.vm.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), editor, r.vm.home.clone(), std::rc::Rc::new(NoAreas));
    let way_of = |vm: &StreetVm| match vm.osm_source(uid) {
        Some(OsmSource::AsRead(read) | OsmSource::Edited { read, .. }) => read.ways[0].id,
        other => panic!("{other:?}"),
    };
    assert_eq!(way_of(&vm), 7, "the first stretch");
    vm.select_zone(1);
    assert_eq!(way_of(&vm), 8, "the second stretch's own section");
}

#[test]
fn an_edited_street_kept_before_sources_still_says_so() {
    use crate::street::vm::osm_source::OsmSource;
    let (r, binding) = city_rig();
    // the city's street as a document before sources kept it: no source on any piece, not sourced
    let edge = binding_edge(&binding);
    let street = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
    assert!(!street.pieces_sourced && street.segments.iter().all(|p| p.source.is_none()));
    assert!(binding.store.write_street(edge, street));
    let uids: Vec<u32> = r.vm.view_now().segments.iter().map(|s| s.uid).collect();
    assert!(uids.iter().all(|&u| r.vm.osm_source(u) == Some(OsmSource::SavedBefore)));
    assert!(r.vm.apply(|e| e.nudge_width(uids[0], 100)));
    r.vm.flush();
    assert!(uids.iter().all(|&u| r.vm.osm_source(u) == Some(OsmSource::SavedBefore)), "also after an edit is kept");
    let kept = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
    assert!(!kept.pieces_sourced);
}

fn binding_edge(binding: &CityBinding) -> u32 {
    let edge = binding.edge().unwrap();
    edge
}

#[test]
fn a_scenario_is_duplicated_renamed_and_deleted_once_the_delete_is_confirmed() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, binding) = city_rig();
    assert!(!r.vm.duplicate_scenario("Copy") && !r.vm.rename_scenario("Copy") && !r.vm.delete_scenario(), "the baseline is none of these");
    assert!(r.vm.create_scenario("Wider bike lane"));
    let uid = first(&r.vm);
    assert!(r.vm.apply(|e| e.nudge_width(uid, 200)));
    let edited = width(&r);
    assert!(r.vm.duplicate_scenario("Parking kept"));
    assert_eq!(last_said(&r), "Scenario “Wider bike lane” duplicated as “Parking kept”. Now editing the copy.");
    assert_eq!(width(&r), edited, "the copy has the edit just made");
    assert!(r.vm.rename_scenario("Parking kept, wider"));
    assert_eq!(last_said(&r), "Scenario “Parking kept” renamed “Parking kept, wider”.");
    assert!(!r.vm.delete_scenario(), "the first press asks");
    assert!(r.vm.scenario_state().asking_delete_now());
    assert_eq!(last_said(&r), "Delete scenario “Parking kept, wider”? Press Confirm delete to delete it.");
    assert!(r.vm.delete_scenario());
    assert_eq!(last_said(&r), "Scenario “Parking kept, wider” deleted. Now showing the baseline.");
    assert_eq!(r.vm.scenario_state().active_now(), None);
    assert_eq!(binding.scenarios().len(), 1);
    assert!(r.vm.switch_scenario(Some(binding.scenarios()[0].0)));
    assert!(!r.vm.delete_scenario());
    assert!(r.vm.switch_scenario(None));
    assert!(!r.vm.scenario_state().asking_delete_now(), "anything else done withdraws the question");
}

#[test]
fn each_refusal_is_announced_and_kept_for_the_name_field_in_the_language_of_the_page() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, _) = city_rig();
    assert!(r.vm.create_scenario("Wider bike lane"));
    r.said.take();
    let state = r.vm.scenario_state();
    assert!(!r.vm.create_scenario("   "));
    assert_eq!(last_said(&r), "Give the scenario a name.");
    assert_eq!(state.refusal().map(|s| s.key), Some("scenario-name-empty"));
    assert!(!r.vm.create_scenario(&"x".repeat(61)));
    assert_eq!(last_said(&r), "A scenario name can be at most 60 characters long.");
    r.vm.i18n().set(Locale::FrCa);
    assert!(!r.vm.create_scenario("wider BIKE lane"));
    assert_eq!(last_said(&r), "Un autre scénario s’appelle déjà «\u{a0}wider BIKE lane\u{a0}».");
    for i in 1..8 {
        assert!(r.vm.create_scenario(&format!("S{i}")));
    }
    assert!(!r.vm.create_scenario("One more"));
    assert_eq!(last_said(&r), "Un lieu garde au plus 8 scénarios. Supprimez-en un pour en créer un autre.");
    assert!(!r.vm.switch_scenario(Some(99)));
    assert_eq!(last_said(&r), "Ce scénario n’existe plus.");
    assert!(r.vm.switch_scenario(None));
    assert_eq!(state.refusal(), None, "an action done clears the refusal");
}

#[test]
fn a_sync_reloads_the_scenario_shown_and_falls_back_to_the_baseline_when_it_is_gone() {
    use crate::sync::hub;
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_design_model::scenario_terms::Action;
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    assert!(r.vm.create_scenario("Wider bike lane"));
    let id = r.vm.scenario_state().active_now().unwrap();
    let baseline = width(&r);
    // another tab edits the scenario
    let mut s = binding.street_editor(Some(id)).unwrap().snapshot();
    s.segments[0].width_mm -= 100;
    s.segments[1].width_mm += 100;
    assert_eq!(binding.keep_street_in(s, Some(id)), Ok(()));
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(width(&r), baseline - 100, "the scenario shown, as the other tab left it");
    assert!(!r.vm.view_now().can_undo && !r.vm.undo(), "its history starts at the design reloaded, not at the import");
    assert_eq!(width(&r), baseline - 100);
    // (a refused undo still asks the keeper to write: that write is done before the other tab acts)
    r.vm.flush();
    // and then deletes it
    binding.act(Action::Delete(id)).unwrap();
    r.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.scenario_state().active_now(), None);
    assert_eq!(r.said.take(), ["That scenario is no longer here: it was deleted elsewhere. Now showing the baseline."]);
    assert!(r.vm.scenario_state().items().is_empty());
    assert_eq!(width(&r), baseline);
    assert!(!r.vm.view_now().can_undo, "the baseline shown starts a history of its own");
    hub::reset();
}

#[test]
fn an_edit_of_a_scenario_deleted_elsewhere_shows_the_baseline_says_so_and_leaves_the_storage_warning_for_real_failures() {
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_design_model::scenario_terms::Action;
    let (r, binding) = city_rig();
    let baseline = width(&r);
    assert!(r.vm.create_scenario("Wider bike lane"));
    let id = r.vm.scenario_state().active_now().unwrap();
    // another tab deletes it, and this one goes on editing it
    binding.act(Action::Delete(id)).unwrap();
    let uid = first(&r.vm);
    assert!(r.vm.apply(|e| e.nudge_width(uid, 200)));
    r.said.take();
    r.time.advance(1_000);
    assert_eq!(r.said.take(), ["That scenario is no longer here: it was deleted elsewhere, so your last change to it was not kept. Now showing the baseline."]);
    assert_eq!(r.vm.scenario_state().active_now(), None);
    assert!(r.vm.scenario_state().items().is_empty());
    assert_eq!((width(&r), kept_width(&binding, None)), (baseline, baseline), "the edit did not reach the baseline");
    assert!(!r.vm.view_now().can_undo, "the baseline shown starts a history of its own");
    // a storage that really fails is still said
    r.storage.refuse(crate::city::edits::EDITS_KEY);
    assert!(r.vm.apply(|e| e.nudge_width(uid, 200)));
    r.time.advance(1_000);
    assert_eq!(r.said.take().last().map(String::as_str), Some("This browser is not keeping your changes, so other pages will not see them."));
}

const GONE_EDIT: &str = "That scenario is no longer here: it was deleted elsewhere, so your last change to it was not kept. Now showing the baseline.";

#[test]
fn an_action_whose_flush_finds_the_scenario_gone_stops_there_with_the_baseline_shown() {
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_design_model::scenario_terms::Action;
    let actions: [(&str, fn(&StreetVm) -> bool); 5] = [
        ("switch", |vm| vm.switch_scenario(None)),
        ("create", |vm| vm.create_scenario("Parking kept")),
        ("duplicate", |vm| vm.duplicate_scenario("Copy")),
        ("rename", |vm| vm.rename_scenario("Renamed")),
        ("delete", |vm| vm.delete_scenario()),
    ];
    for (what, action) in actions {
        let (r, binding) = city_rig();
        let baseline = width(&r);
        assert!(r.vm.create_scenario("Wider bike lane"));
        let id = r.vm.scenario_state().active_now().unwrap();
        let uid = first(&r.vm);
        // an edit waits in the keeper while another tab deletes the scenario
        assert!(r.vm.apply(|e| e.nudge_width(uid, 200)));
        binding.act(Action::Delete(id)).unwrap();
        r.said.take();
        assert!(!action(&r.vm), "{what}: it stops once the flush found the scenario gone");
        assert_eq!(r.said.take(), [GONE_EDIT], "{what}: only the lost edit is said");
        assert_eq!(r.vm.scenario_state().refusal(), None, "{what}: no refusal is left under the field");
        assert_eq!(r.vm.scenario_state().active_now(), None, "{what}");
        assert!(binding.scenarios().is_empty(), "{what}: nothing was made");
        assert_eq!((width(&r), kept_width(&binding, None)), (baseline, baseline), "{what}: the baseline is unchanged");
    }
}

#[test]
fn a_scenario_deleted_elsewhere_while_only_a_piece_was_chosen_in_it_says_no_change_was_lost() {
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_design_model::scenario_terms::Action;
    let (r, binding) = city_rig();
    assert!(r.vm.create_scenario("Wider bike lane"));
    let id = r.vm.scenario_state().active_now().unwrap();
    // choosing a piece and a refused undo ask the keeper to write, though nothing changed
    r.vm.select(Some(first(&r.vm)));
    assert!(!r.vm.undo());
    binding.act(Action::Delete(id)).unwrap();
    r.said.take();
    r.time.advance(1_000);
    assert_eq!(r.said.take(), ["That scenario is no longer here: it was deleted elsewhere. Now showing the baseline."]);
    assert_eq!(r.vm.scenario_state().active_now(), None);
}

#[test]
fn the_baseline_shown_for_a_scenario_deleted_elsewhere_keeps_the_piece_chosen() {
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_design_model::scenario_terms::Action;
    let (r, binding) = city_rig();
    assert!(r.vm.create_scenario("Wider bike lane"));
    let id = r.vm.scenario_state().active_now().unwrap();
    let uid = r.vm.view_now().segments[1].uid;
    r.vm.select(Some(uid));
    assert!(r.vm.apply(|e| e.nudge_width(uid, 200)));
    binding.act(Action::Delete(id)).unwrap();
    r.time.advance(1_000);
    assert_eq!(r.vm.scenario_state().active_now(), None);
    assert_eq!(r.vm.view_now().selected, Some(uid), "the piece is still chosen in the baseline, which has it");
    assert_eq!(r.vm.level(), Level::Piece, "and the details panel still shows it");
}

#[test]
fn shown_read_only_the_scenarios_can_be_looked_at_and_no_action_on_them_is_taken() {
    use cityloom_util_design::scenarios::ScenarioHost;
    use cityloom_util_ports_model::ports::{Storage, test_ports};
    use cityloom_util_ports_model::scoped::ScopedStorage;
    let (ports, said, root) = test_ports();
    // a scenario made on a page that could edit, then the project opened read-only
    let writable: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root.clone(), "p1"));
    let edge = CityStore::sample(writable.clone()).open().view(0).edges[0].uid;
    let id = CityStore::sample(writable).change_street_scenarios(edge, |s, base| s.create("Wider bike lane", base.clone())).unwrap();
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
    assert!(vm.scenarios_offered());
    assert!(vm.switch_scenario(Some(id)), "looking at a scenario is choosing, which goes on");
    said.take();
    let refused = "This design is open read-only: nothing can be changed.";
    let actions: [(&str, &dyn Fn() -> bool); 5] = [
        ("create", &|| vm.create_scenario("Parking kept")),
        ("duplicate", &|| vm.duplicate_scenario("Copy")),
        ("rename", &|| vm.rename_scenario("Renamed")),
        ("delete", &|| vm.delete_scenario()),
        ("delete again", &|| vm.delete_scenario()),
    ];
    for (what, action) in actions {
        assert!(!action(), "{what}");
        assert_eq!(said.take(), [refused], "{what}: refused as every edit is, not as a storage failure");
    }
    assert_eq!(vm.scenario_state().refusal(), None);
    assert_eq!(binding.scenarios(), [(id, "Wider bike lane".to_string())], "nothing changed");
}

/// Another device's edit of the rig's street, applied to the city.
fn remote_edit(binding: &CityBinding) {
    let edge = binding.edge().unwrap();
    let mut s = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
    s.segments[0].width_mm -= 100;
    s.segments[1].width_mm += 100;
    assert!(binding.store.write_street(edge, s));
}

#[test]
fn a_street_changed_by_a_sync_is_reloaded_and_announced_and_one_that_did_not_change_is_left_alone() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Id, Kind, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let before = r.vm.core.read(|e| e.snapshot().segments[0].width_mm);
    remote_edit(&binding);
    let own = binding.record().unwrap();
    r.said.take();
    hub::publish(&[Change { id: own.clone(), origin: Origin::Remote }]);
    assert_eq!(r.vm.core.read(|e| e.snapshot().segments[0].width_mm), before - 100);
    assert_eq!(r.said.take(), ["Updated from another device."]);
    // the same news again changes nothing and says nothing
    hub::publish(&[Change { id: own.clone(), origin: Origin::Remote }]);
    assert!(r.said.take().is_empty());
    // a change of another kind is none of this page's business
    hub::publish(&[Change { id: Id::new(Kind::Rule, "r-1"), origin: Origin::Remote }]);
    assert!(r.said.take().is_empty());
}

#[test]
fn a_street_whose_own_change_lost_says_so_and_in_french_when_the_page_is() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    remote_edit(&binding);
    r.vm.i18n().set(Locale::FrCa);
    r.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Replaced }]);
    assert_eq!(r.said.take(), ["Votre modification de ce lieu a été remplacée par une plus récente."]);
}

#[test]
fn a_sync_asking_the_editor_to_flush_has_what_is_waiting_written_first() {
    use crate::sync::hub;
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let uid = first(&r.vm);
    assert!(r.vm.apply(|e| e.nudge_width(uid, 100)));
    assert_eq!(binding.store.open().view(0).edited, 0, "the save waits for its moment");
    hub::flush();
    assert_eq!(binding.store.open().view(0).edited, 1, "a sync is about to read the stores");
}

#[test]
fn a_reload_keeps_the_selected_piece_and_a_drag_under_way_that_the_sync_did_not_touch_goes_on() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let uid = first(&r.vm);
    r.vm.select(Some(uid));
    remote_edit(&binding);
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.view_now().selected, Some(uid), "the selection survives the reload");
    // a drag under way, not yet written: a sync of this very street writes it first, so nothing differs
    r.vm.edit(|e| e.begin_gesture());
    assert!(r.vm.quiet(|e| e.nudge_width(uid, 100)));
    let dragged = r.vm.core.read(|e| e.snapshot());
    r.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert!(r.said.take().is_empty());
    assert_eq!(r.vm.core.read(|e| e.snapshot()), dragged);
    r.vm.end_gesture(true);
    assert!(r.vm.view_now().can_undo, "the drag is still one undoable edit");
}

#[test]
fn an_edit_made_a_moment_before_a_sync_is_not_lost_and_nothing_is_announced() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let uid = first(&r.vm);
    assert!(r.vm.apply(|e| e.nudge_width(uid, 100)));
    let edited = r.vm.core.read(|e| e.snapshot());
    assert_eq!(binding.store.open().view(0).edited, 0, "still waiting in the keeper");
    r.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.core.read(|e| e.snapshot()), edited, "the later edit wins");
    assert!(r.said.take().is_empty());
    assert_eq!(binding.store.open().view(0).edited, 1, "and it was written, to be sent on the next run");
}

#[test]
fn another_streets_change_does_not_touch_this_editor() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Id, Kind, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let uid = first(&r.vm);
    assert!(r.vm.apply(|e| e.nudge_width(uid, 100)));
    r.said.take();
    hub::publish(&[Change { id: Id::new(Kind::Street, "another"), origin: Origin::Remote }]);
    assert!(r.said.take().is_empty());
    assert_eq!(binding.store.open().view(0).edited, 0, "not even written: the news is not about this street");
}

#[test]
fn a_reload_during_a_drag_when_the_city_differs_refuses_the_drag_that_follows() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    r.vm.edit(|e| e.begin_gesture());
    r.time.advance(1_000); // nothing waits to be written
    assert_eq!(r.time.pending(), 0);
    remote_edit(&binding);
    // the drag has not changed anything yet, so the city's newer street wins
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert!(!r.vm.quiet(|e| e.resize_boundary(0, 50)), "the drag's next step is refused");
    let reloaded = r.vm.core.read(|e| e.snapshot());
    r.said.take();
    r.vm.end_gesture(true);
    assert_eq!(r.vm.core.read(|e| e.snapshot()), reloaded, "ending the dead drag changes nothing");
    assert!(r.said.take().is_empty());
}

fn first(vm: &StreetVm) -> u32 {
    vm.view_now().segments[0].uid
}

// ---- the summary of the last change (#64) ----

fn says(r: &Rig, impact: &Impact) -> Vec<String> {
    let (i18n, units) = (r.vm.i18n().clone(), r.vm.units_now());
    let mut lines = vec![text::say_now(&i18n, units, &impact.headline)];
    lines.extend(impact.uses.iter().map(|u| text::say_now(&i18n, units, &u.said())));
    lines.extend(impact.now_passing.iter().map(|s| format!("passes: {}", text::say_now(&i18n, units, s))));
    lines.extend(impact.now_failing.iter().map(|s| format!("fails: {}", text::say_now(&i18n, units, s))));
    lines
}

#[test]
fn the_summary_is_for_the_edit_made_here_and_a_sync_reload_clears_it() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let uid = first(&r.vm);
    assert!(r.vm.apply(|e| e.set_width(uid, 3_000)));
    r.time.advance(600);
    assert!(r.vm.impact_now().is_some());
    remote_edit(&binding);
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.impact_now(), None);
}

#[test]
fn a_street_inside_an_area_is_summarized_against_the_area_s_rule_too() {
    use crate::restriction::model::Rule;
    use cityloom_util_text_model::catalogue::kind_index;
    let r = bendville_rig(&[("Car zone", Rule::CarFree, 0.0)]);
    assert!(r.vm.apply(|e| e.make_pedestrian(kind_index("sidewalk").unwrap())));
    r.time.advance(600);
    assert!(says(&r, &r.vm.impact_now().unwrap()).contains(&"passes: Area rule: Car zone".to_string()));
    assert!(r.vm.undo());
    r.time.advance(600);
    assert!(says(&r, &r.vm.impact_now().unwrap()).contains(&"fails: Area rule: Car zone".to_string()));
}

#[test]
fn a_sandbox_keeps_nothing_in_storage() {
    use cityloom_util_ports_model::ports::Storage;
    let r = rig(0);
    let uid = first(&r.vm);
    r.vm.edit(|e| e.nudge_width(uid, 100));
    r.time.advance(1_000);
    assert_eq!(r.time.pending(), 0);
    assert_eq!(r.storage.recall(crate::city::edits::EDITS_KEY), None);
}

#[test]
fn what_is_made_of_a_city_street_is_kept_in_the_city_a_moment_after_the_last_change() {
    let (r, binding) = city_rig();
    let uid = first(&r.vm);
    assert!(r.vm.edit(|e| e.nudge_width(uid, 100)));
    r.time.advance(200);
    assert_eq!(binding.store.open().view(0).edited, 0, "not yet");
    r.time.advance(100);
    assert_eq!(binding.store.open().view(0).edited, 1);
    assert!(r.said.take().is_empty());
}

#[test]
fn leaving_the_page_keeps_what_is_waiting_at_once() {
    let (r, binding) = city_rig();
    let uid = first(&r.vm);
    r.vm.edit(|e| e.nudge_width(uid, 100));
    r.vm.flush();
    assert_eq!(binding.store.open().view(0).edited, 1);
}

#[test]
fn a_city_that_cannot_be_written_is_said_once_and_the_page_goes_on() {
    let (r, _) = city_rig();
    r.storage.blocked(true);
    let uid = first(&r.vm);
    r.vm.edit(|e| e.nudge_width(uid, 100));
    r.time.advance(300);
    r.vm.edit(|e| e.nudge_width(uid, 100));
    r.time.advance(300);
    assert_eq!(
        r.said.take(),
        vec![
            cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En)
                .tr_now("not-kept", &cityloom_util_text_model::i18n::Args::new())
        ]
    );
    assert_eq!(r.vm.view_now().revisions.len(), 2);
}

#[test]
fn a_city_that_cannot_be_written_is_said_in_the_language_of_the_page() {
    let (r, _) = city_rig();
    r.vm.i18n().set(Locale::FrCa);
    r.storage.blocked(true);
    let uid = first(&r.vm);
    r.vm.edit(|e| e.nudge_width(uid, 100));
    r.time.advance(300);
    r.vm.edit(|e| e.nudge_width(uid, 100));
    r.time.advance(300);
    assert_eq!(r.said.take(), vec!["Ce navigateur ne conserve pas vos modifications, alors les autres pages ne les verront pas."]);
}

#[test]
fn a_scenario_the_browser_cannot_keep_is_said_and_not_made() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, _) = city_rig();
    r.storage.blocked(true);
    r.said.take();
    assert!(!r.vm.create_scenario("Wider bike lane"));
    assert_eq!(
        r.said.take(),
        vec![cityloom_util_text_model::word_testing::i18n_for(Locale::En).tr_now("not-kept", &cityloom_util_text_model::i18n::Args::new())]
    );
    assert!(r.vm.scenario_state().items().is_empty(), "no scenario is listed");
    assert_eq!(r.vm.scenario_state().active_now(), None, "the baseline is still shown");
}

/// Bendville's street on its page, with the areas kept first.
fn bendville_rig(areas: &[(&str, Rule, f64)]) -> Rig {
    let (ports, said, storage, time) = test_ports_with_time();
    let store = bent_store(storage.clone());
    let (_, mid) = bent_midpoint(&store);
    for (name, rule, east) in areas {
        RestrictionStore::new(storage.clone()).add(name, *rule, square([mid[0] + east, mid[1]], 0.0005)).unwrap();
    }
    let street = store.open().street_editor(1, 0).unwrap();
    let binding = CityBinding::street(store, 1);
    let areas = Rc::new(HeldAreas::holding(&ports, &binding.store, 1));
    Rig {
        vm: StreetVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), street, Some(std::rc::Rc::new(binding)), areas),
        said,
        time,
        storage,
    }
}

#[test]
fn a_street_inside_an_area_is_checked_against_its_rule_and_follows_the_edits() {
    let r = bendville_rig(&[("Car zone", Rule::CarFree, 0.0), ("Elsewhere", Rule::CarFree, 0.05)]);
    let checks = r.vm.area_checks();
    assert_eq!(checks.len(), 1, "only the area that holds the street's midpoint");
    assert!(!checks[0].ok);
    assert_eq!(cityloom_util_text_model::word_testing::en(&checks[0].label), "Area rule: Car zone");
    let uid = first(&r.vm);
    assert!(r.vm.apply(|e| e.remove(uid)));
    assert_eq!(cityloom_util_text_model::word_testing::en(&r.vm.area_checks()[0].detail[1]), "It has a driving lane.");
}

#[test]
fn a_street_outside_every_area_or_not_of_the_city_has_no_area_check() {
    assert!(bendville_rig(&[]).vm.area_checks().is_empty());
    assert!(rig(0).vm.area_checks().is_empty(), "a sandbox street lies nowhere");
    assert!(city_rig().0.vm.area_checks().is_empty(), "the sample city lies nowhere");
}

#[test]
fn a_city_with_a_network_but_a_layout_that_lies_nowhere_has_no_area_check_even_under_an_area() {
    let (ports, _, storage, _) = test_ports_with_time();
    let everywhere = vec![[-180.0, -85.0], [180.0, -85.0], [180.0, 85.0], [-180.0, 85.0]];
    RestrictionStore::new(storage.clone()).add("Everywhere", Rule::CarFree, everywhere).unwrap();
    let store = CityStore::sample(ports.storage.clone());
    assert!(store.has_network() && store.open().origin_m().is_none());
    let edge = store.open().view(0).edges[0].uid;
    let street = store.open().street_editor(edge, 0).unwrap();
    let binding = CityBinding::street(store, edge);
    let areas = Rc::new(HeldAreas::holding(&ports, &binding.store, edge));
    assert!(
        StreetVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), street, Some(std::rc::Rc::new(binding)), areas)
            .area_checks()
            .is_empty()
    );
}

#[test]
fn only_selecting_a_piece_of_a_place_never_edited_marks_nothing_for_the_sync() {
    let (r, _) = city_rig();
    let uid = first(&r.vm);
    r.vm.select(Some(uid));
    r.vm.flush();
    r.time.advance(1_000);
    assert_eq!(cityloom_util_ports_model::ports::Storage::recall(&*r.storage, crate::sync::model::SYNC_KEY), None, "looking is not editing");
}

const LENGTH: i32 = 40_000;

fn frame() -> Option<ZoneFrame> {
    Some(ZoneFrame { length_mm: LENGTH, from_end: ZoneEnd::First })
}

/// The sample street divided at `starts` (a 40 m street anchored at its first end), on a page of its own.
fn zoned_rig(street: Street, starts: &[i32]) -> Rig {
    let street = zoned(street, starts, LENGTH);
    let (ports, said, storage, time) = test_ports_with_time();
    let editor = Editor::from_street(&street, &street, 0).with_frame(frame());
    Rig { vm: StreetVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), editor, None, std::rc::Rc::new(NoAreas)), said, time, storage }
}

fn sample_rig(starts: &[i32]) -> Rig {
    zoned_rig(Street::sample(0, Side::Right), starts)
}

#[test]
fn a_refused_split_says_why_in_the_page_language_and_changes_nothing() {
    let (ports, said, storage, time) = test_ports_with_time();
    let store = CityStore::sample(ports.storage.clone());
    let edge = store.open().view(0).edges[0].uid;
    let street = store.open().street_editor(edge, 0).unwrap().with_frame(None);
    let binding = CityBinding::street(store, edge);
    let vm = StreetVm::new(
        ports,
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        street,
        Some(std::rc::Rc::new(binding.clone())),
        std::rc::Rc::new(NoAreas),
    );
    assert!(!vm.split_zone(None));
    assert_eq!(said.take(), ["Both ends of this street are cut by the edge of the map, so it can only be changed along its whole length."]);
    assert!(vm.view_now().revisions.is_empty());
    vm.i18n().set(Locale::FrCa);
    assert!(!vm.split_zone(None));
    assert_eq!(said.take(), ["Les deux extrémités de cette rue sont coupées par le bord de la carte\u{a0}: on ne peut la modifier que sur toute sa longueur."]);
    time.advance(1_000);
    assert_eq!(binding.store.open().view(0).edited, 0, "nothing was kept");
    assert_eq!(cityloom_util_ports_model::ports::Storage::recall(&*storage, crate::sync::model::SYNC_KEY), None);
    // a stretch too short carries the minimum in the page's units
    let r = sample_rig(&[]);
    assert!(!r.vm.split_zone(Some(2_000)));
    assert_eq!(r.said.take(), ["A stretch must be at least 5.0 m long."]);
}

#[test]
fn a_zone_edit_is_kept_in_the_city_after_the_debounce() {
    let (r, binding) = city_rig();
    let edge = binding.edge().unwrap();
    assert!(r.vm.split_zone(None));
    r.said.take();
    assert_eq!(binding.store.open().view(0).edited, 0, "not yet");
    r.time.advance(300);
    assert_eq!(binding.store.open().view(0).edited, 1);
    let kept = binding.store.open().street_editor(edge, 0).unwrap();
    assert_eq!(kept.view().zones.zones.len(), 2);
}

#[test]
fn a_sync_reload_keeps_the_selected_zone_and_the_frame() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let edge = binding.edge().unwrap();
    assert!(r.vm.split_zone(None));
    assert!(r.vm.split_zone(None));
    r.vm.select_zone(1);
    r.vm.flush();
    // another device changed a width, keeping the zones
    let mut s = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
    s.segments[0].width_mm -= 100;
    s.segments[1].width_mm += 100;
    assert!(binding.store.write_street(edge, s));
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.read(|e| e.zone()), 1);
    assert_eq!(r.vm.read(|e| e.frame()), binding.store.open().street_editor(edge, 0).unwrap().frame());
    assert!(r.vm.read(|e| e.frame()).is_some());
    // the zones are gone from the city: the selection falls back to the first
    let mut s = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
    s.zones.clear();
    s.length_mm = None;
    s.segments[0].width_mm -= 100;
    s.segments[1].width_mm += 100;
    assert!(binding.store.write_street(edge, s));
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.read(|e| e.zone()), 0);
}

#[test]
fn a_sync_reload_keeps_the_chosen_raised_element_stretch_and_the_panel_on_it() {
    use crate::street::vm::level::Level;
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let edge = binding.edge().unwrap();
    r.vm.select_calming(0);
    assert_eq!(r.vm.level(), Level::Calming);
    r.vm.flush();
    // another device changed a width
    let mut s = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
    s.segments[0].width_mm -= 100;
    s.segments[1].width_mm += 100;
    assert!(binding.store.write_street(edge, s));
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.view_now().calming_strip.selected, Some(0), "the stretch stays chosen");
    assert_eq!(r.vm.level(), Level::Calming, "and the panel stays on it");
}

#[test]
fn a_sync_reload_keeps_the_selected_piece_of_a_zone_that_is_not_the_first() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let edge = binding.edge().unwrap();
    assert!(r.vm.split_zone(None));
    r.vm.select_zone(1);
    let uid = first(&r.vm);
    r.vm.select(Some(uid));
    r.vm.flush();
    let mut s = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
    s.segments[0].width_mm -= 100;
    s.segments[1].width_mm += 100;
    assert!(binding.store.write_street(edge, s));
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.read(|e| e.zone()), 1);
    assert_eq!(r.vm.view_now().selected, Some(uid));
}

#[test]
fn a_sync_reload_keeps_the_pick_clamped_to_the_city_s_street_and_says_when_it_moved() {
    use crate::street::model::{MIN_ZONE_MM, Speed, Zone};
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    let edge = binding.edge().unwrap();
    let frame = r.vm.read(|e| e.frame()).expect("the city's street has an end to measure from");
    let length = frame.length_mm;
    let (from, to) = (length / 4 / 1_000 * 1_000, length * 3 / 4 / 1_000 * 1_000);
    assert!(to - from > 3 * MIN_ZONE_MM, "a street long enough for this test: {length}");
    assert!(r.vm.pick_stretch(from, to));
    r.vm.flush();
    r.said.take();
    // another device changed a width: the pick stays as it was
    remote_edit(&binding);
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.picked(), Some((from, to)));
    assert_eq!(r.said.take(), ["Updated from another device."]);
    // another device made the street change 2 m inside the pick: the pick's start snaps to that boundary
    let mut s = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
    let at = r.vm.read(|e| e.anchored_mm(from + 2_000));
    let mut own = s.segments.clone();
    own.last_mut().unwrap().width_mm += 100;
    s.zones = vec![
        Zone { from_mm: 0, segments: None, name: None, speed: Speed::Undecided },
        Zone { from_mm: at, segments: Some(own), name: None, speed: Speed::Undecided },
    ];
    s.from_end = frame.from_end;
    s.length_mm = Some(length);
    assert!(binding.store.write_street(edge, s));
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
    assert_eq!(r.vm.picked(), Some((from + 2_000, to)));
    let m = |mm: i32| format!("{:.1} m", f64::from(mm) / 1_000.0);
    assert_eq!(r.said.take(), [format!("Updated from another device. From {} to {}, {} long.", m(from + 2_000), m(to), m(to - from - 2_000))]);
}

/// Another tab on the same street: a page of its own over the same browser storage.
fn second_tab(r: &Rig, binding: &CityBinding) -> Rig {
    let (mut ports, said, _, time) = test_ports_with_time();
    ports.storage = r.storage.clone();
    let edge = binding.edge().unwrap();
    let store = CityStore::sample(ports.storage.clone());
    let street = store.open().street_editor(edge, 0).unwrap();
    let home = std::rc::Rc::new(CityBinding::street(store, edge));
    let i18n = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
    Rig { vm: StreetVm::new(ports, i18n, street, Some(home), std::rc::Rc::new(NoAreas)), said, time, storage: r.storage.clone() }
}

/// The first piece's width in each scenario kept for the street, by name.
fn kept_scenarios(binding: &CityBinding) -> Vec<(String, i32)> {
    binding.scenarios().into_iter().map(|(id, name)| (name, kept_width(binding, Some(id)))).collect()
}

#[test]
fn a_street_edited_in_two_tabs_keeps_the_later_edit_and_the_other_as_a_scenario_and_says_so() {
    let (a, binding) = city_rig();
    let b = second_tab(&a, &binding);
    let before = width(&a);
    let uid = first(&a.vm);
    assert!(a.vm.apply(|e| e.nudge_width(uid, 100)));
    a.vm.flush();
    assert!(b.vm.apply(|e| e.nudge_width(uid, 200)));
    b.said.take();
    b.vm.flush();
    assert_eq!(kept_width(&binding, None), before + 200, "the later edit stands");
    assert_eq!(kept_scenarios(&binding), [("Replaced version".to_string(), before + 100)], "the other tab's is not lost");
    assert_eq!(b.said.take(), ["This place was also changed elsewhere. The other version is kept under Scenarios as “Replaced version”."]);
    // the page goes on editing over what it wrote itself: no more copies
    assert!(b.vm.apply(|e| e.nudge_width(uid, 100)));
    b.vm.flush();
    assert_eq!((kept_width(&binding, None), kept_scenarios(&binding).len()), (before + 300, 1));
}

#[test]
fn a_tab_that_changed_nothing_does_not_write_its_older_street_over_another_tabs() {
    let (a, binding) = city_rig();
    let b = second_tab(&a, &binding);
    let before = width(&a);
    let uid = first(&a.vm);
    assert!(a.vm.apply(|e| e.nudge_width(uid, 100)));
    a.vm.flush();
    // choosing a piece also has the page write
    b.vm.select(Some(uid));
    b.vm.flush();
    assert_eq!(kept_width(&binding, None), before + 100);
    assert_eq!(width(&b), before + 100, "the page shows what the other tab made");
    assert_eq!(kept_scenarios(&binding), []);
}

#[test]
fn the_same_scenario_edited_in_two_tabs_keeps_both_versions_and_leaves_the_baseline() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (a, binding) = city_rig();
    let before = width(&a);
    assert!(a.vm.create_scenario("Wider"));
    let id = a.vm.scenario_state().active_now();
    let b = second_tab(&a, &binding);
    assert!(b.vm.switch_scenario(id));
    let uid = first(&a.vm);
    assert!(a.vm.apply(|e| e.nudge_width(uid, 100)));
    a.vm.flush();
    assert!(b.vm.apply(|e| e.nudge_width(uid, 200)));
    b.vm.flush();
    assert_eq!(kept_scenarios(&binding), [("Wider".to_string(), before + 200), ("Wider (replaced)".to_string(), before + 100)]);
    assert_eq!(kept_width(&binding, None), before);
}

#[test]
fn a_page_shows_what_another_tab_kept_once_its_writes_pause_and_says_so() {
    let (a, binding) = city_rig();
    let b = second_tab(&a, &binding);
    let (ports, _, _, time) = test_ports_with_time();
    let vm = b.vm.clone();
    let heard = crate::other_tab_wrote(&ports, move || vm.changed_elsewhere());
    let uid = first(&a.vm);
    assert!(a.vm.apply(|e| e.nudge_width(uid, 100)));
    a.vm.flush();
    b.said.take();
    heard(Some("cityloom-lang"));
    time.advance(1_000);
    assert_ne!(width(&b), width(&a), "another key is no design");
    heard(Some("cityloom-edits"));
    heard(Some("cityloom-edits"));
    time.advance(1_000);
    assert_eq!(width(&b), width(&a));
    assert_eq!(b.said.take(), ["Updated with a change made elsewhere."], "said once");
    assert!(kept_scenarios(&binding).is_empty());
}

#[test]
fn an_edit_waiting_when_another_tab_writes_is_kept_with_the_other_beside_it() {
    let (a, binding) = city_rig();
    let b = second_tab(&a, &binding);
    let uid = first(&a.vm);
    assert!(a.vm.apply(|e| e.nudge_width(uid, 100)));
    a.vm.flush();
    assert!(b.vm.apply(|e| e.nudge_width(uid, 200)));
    let (as_, bs) = (width(&a), width(&b));
    b.vm.changed_elsewhere();
    assert_eq!(width(&b), bs);
    a.said.take();
    a.vm.changed_elsewhere();
    assert_eq!((width(&a), kept_scenarios(&binding)), (bs, vec![("Replaced version".to_string(), as_)]));
}

#[test]
fn a_version_a_sync_kept_as_a_scenario_is_said_by_its_name() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    hub::reset();
    let (r, binding) = city_rig();
    r.vm.watch_sync();
    r.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::OursKept(vec!["Replaced version".into()]) }]);
    assert_eq!(r.said.take(), ["A later change made elsewhere replaced yours. Your version is kept under Scenarios as “Replaced version”."]);
}

#[test]
fn a_scenario_given_another_number_by_a_merge_stays_the_one_shown() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, binding) = city_rig();
    assert!(r.vm.create_scenario("Mine"));
    let shown = r.vm.scenario_state().active_now().unwrap();
    let store = CityStore::sample(r.storage.clone());
    let (theirs, mine) = store
        .change_street_scenarios(binding.edge().unwrap(), |s, baseline| {
            s.delete(shown)?;
            Ok((s.create("Theirs", baseline.clone())?, s.create("Mine", baseline.clone())?))
        })
        .unwrap();
    assert_ne!(mine, shown);
    r.vm.changed_elsewhere();
    assert_eq!(r.vm.scenario_state().active_now(), Some(mine), "not {theirs}");
}

#[test]
fn an_edit_goes_to_the_scenario_shown_even_where_another_tab_gave_it_another_number_since() {
    use cityloom_util_design::scenarios::ScenarioHost;
    let (r, binding) = city_rig();
    let before = width(&r);
    assert!(r.vm.create_scenario("Mine"));
    let shown = r.vm.scenario_state().active_now().unwrap();
    let uid = first(&r.vm);
    assert!(r.vm.apply(|e| e.nudge_width(uid, 100)));
    CityStore::sample(r.storage.clone())
        .change_street_scenarios(binding.edge().unwrap(), |s, baseline| {
            s.delete(shown)?;
            s.create("Theirs", baseline.clone())?;
            s.create("Mine", baseline.clone())
        })
        .unwrap();
    r.vm.flush();
    assert_eq!(kept_scenarios(&binding), [("Theirs".to_string(), before), ("Mine".to_string(), before + 100)]);
}

#[test]
fn an_edit_written_over_a_merge_is_not_said_to_have_lost_to_it() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    use cityloom_util_design::scenarios::ScenarioHost;
    hub::reset();
    let (a, binding) = city_rig();
    let b = second_tab(&a, &binding);
    let before = width(&a);
    let uid = first(&a.vm);
    b.vm.watch_sync();
    // what a merge left: another version as the design, and this page's earlier one beside it
    assert!(a.vm.create_scenario("Replaced version"));
    assert!(a.vm.switch_scenario(None));
    assert!(a.vm.apply(|e| e.nudge_width(uid, 100)));
    a.vm.flush();
    assert!(b.vm.apply(|e| e.nudge_width(uid, 200)));
    b.said.take();
    // as the merge publishes it once it has written, with the edit still waiting in the page
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::OursKept(vec!["Replaced version".into()]) }]);
    assert_eq!((width(&b), kept_width(&binding, None)), (before + 200, before + 200), "the edit stands");
    assert_eq!(
        b.said.take().last().map(String::as_str),
        Some("This place was also changed elsewhere. The versions replaced are kept under Scenarios: Replaced version, Replaced version 2.")
    );
}

#[test]
fn an_edit_written_over_the_imported_street_a_merge_left_is_not_said_to_have_lost_either() {
    use crate::sync::hub;
    use crate::sync::model::{Change, Origin};
    use cityloom_util_design::scenarios::ScenarioHost;
    hub::reset();
    let (a, binding) = city_rig();
    let before = width(&a);
    let uid = first(&a.vm);
    assert!(a.vm.apply(|e| e.nudge_width(uid, 100)));
    a.vm.flush();
    let b = second_tab(&a, &binding);
    b.vm.watch_sync();
    // what a merge left: the street as imported, and this page's version beside it
    assert!(a.vm.create_scenario("Replaced version"));
    assert!(a.vm.switch_scenario(None));
    assert!(a.vm.apply(|e| e.nudge_width(uid, -100)));
    a.vm.flush();
    assert!(b.vm.apply(|e| e.nudge_width(uid, 200)));
    b.said.take();
    hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::OursKept(vec!["Replaced version".into()]) }]);
    assert_eq!((width(&b), kept_width(&binding, None)), (before + 300, before + 300), "the edit stands");
    assert_eq!(
        b.said.take().last().map(String::as_str),
        Some("This place was also changed elsewhere. The version replaced is kept under Scenarios: Replaced version.")
    );
}
