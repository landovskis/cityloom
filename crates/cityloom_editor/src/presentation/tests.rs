use std::rc::Rc;

use leptos::prelude::*;
use serde_json::json;

use super::figure_svg::{labels, svg};
use super::keys::Go;
use super::model::*;
use super::offline::{PRESENT_ASSETS, Readiness, files_to_keep, holds, readiness};
use super::offline_view::OfflineControl;
use super::photos::*;
use super::present::{CanvasPort, Drawing, FRAME_PAD, Picture, PresentVm, STEP_MIN_ZOOM, Seen, StepDrawing, Surroundings, page_language};
use super::present_view::PresentView;
use super::store::{DAMAGED_KEY, PRESENTATION_KEY, PresentationStore, RECORD};
use super::view::PresentationView;
use super::vm::PanelVm;
use crate::city::model::City;
use crate::city::projection::Projection;
use crate::city::store::CityStore;
use crate::map::vm::{Design, overlay};
use crate::shared::area::Area;
use crate::shared::i18n::{Args, I18n, Locale};
use crate::shared::ports::{
    FakeFetcher, FakeMapper, KeepFailure, Kept, MapCall, MapEvent, MemoryPhotos, MemoryStorage, Photo, PhotoError, PhotoStore, Ports, RecordingAnnouncer,
    Storage, TestPorts, test_ports, test_ports_full,
};
use crate::shared::said::Said;
use crate::shared::scoped::ScopedStorage;
use crate::shared::testing::{count, html};
use crate::shared::units::Units;
use crate::street::model::CalmingKind;
use crate::sync::model::{Id, Kind, open};

fn with_places(places: &[&str]) -> Presentation {
    let mut p = Presentation::default();
    for place in places {
        p.add_step(place).unwrap();
    }
    p
}

fn places(p: &Presentation) -> Vec<&str> {
    p.steps.iter().map(|s| s.place.as_str()).collect()
}

#[test]
fn a_title_over_80_characters_is_refused() {
    let mut p = Presentation::default();
    p.set_title("Saint-Denis").unwrap();
    assert_eq!(p.set_title(&"é".repeat(81)), Err(Refused::TooLong));
    assert_eq!(p.title, "Saint-Denis");
    assert_eq!(p.set_title(&"é".repeat(80)), Ok(()));
}

#[test]
fn a_place_is_added_once() {
    let mut p = Presentation::default();
    assert_eq!(p.add_step("n7"), Ok(()));
    assert_eq!(p.add_step("n7"), Err(Refused::Duplicate));
    assert_eq!(p.steps.len(), 1);
}

#[test]
fn steps_stop_at_twenty() {
    let mut p = Presentation::default();
    for i in 0..MAX_STEPS {
        p.add_step(&format!("n{i}")).unwrap();
    }
    assert_eq!(p.add_step("n99"), Err(Refused::TooMany));
    assert_eq!(p.steps.len(), MAX_STEPS);
}

#[test]
fn moving_a_step_keeps_the_others_in_order() {
    let mut p = with_places(&["a", "b", "c"]);
    p.move_step(0, 2).unwrap();
    assert_eq!(places(&p), ["b", "c", "a"]);
    assert_eq!(p.move_step(0, 3), Err(Refused::Unknown));
    assert_eq!(places(&p), ["b", "c", "a"]);
}

#[test]
fn a_step_holds_three_photos_and_a_presentation_twelve() {
    let mut p = with_places(&["a", "b", "c", "d", "e"]);
    for id in ["p1", "p2", "p3"] {
        p.add_photo(0, id).unwrap();
    }
    assert_eq!(p.add_photo(0, "p4"), Err(Refused::TooMany));
    for (step, ids) in [(1, ["p5", "p6", "p7"]), (2, ["p8", "p9", "p10"]), (3, ["p11", "p12", "p13"])] {
        for id in ids {
            assert_eq!(p.add_photo(step, id), Ok(()));
        }
    }
    assert_eq!(p.add_photo(4, "p14"), Err(Refused::PhotoFull));
    assert_eq!(p.steps.iter().map(|s| s.photos.len()).sum::<usize>(), MAX_PHOTOS);
    p.remove_photo(0, "p2").unwrap();
    assert_eq!(p.steps[0].photos, ["p1", "p3"]);
    assert_eq!(p.remove_photo(0, "p2"), Err(Refused::Unknown));
    assert_eq!(p.add_photo(9, "x"), Err(Refused::Unknown));
}

#[test]
fn more_than_five_places_warns() {
    let mut p = with_places(&["a", "b", "c", "d", "e"]);
    assert!(!too_long_to_speak(&p));
    p.add_step("f").unwrap();
    assert!(too_long_to_speak(&p));
}

fn resolve(key: &str) -> Option<Place> {
    match key {
        "w1~a~b" => Some(Place::Street(1)),
        "n7" => Some(Place::Junction(7)),
        _ => None,
    }
}

#[test]
fn shown_skips_places_that_are_gone() {
    let p = with_places(&["w1~a~b", "n9", "n7"]);
    let (shown, dropped) = shown(&p, &resolve);
    assert_eq!(shown, [Shown::Title, Shown::Place { index: 0, uid: Place::Street(1) }, Shown::Place { index: 2, uid: Place::Junction(7) }, Shown::Closing]);
    assert_eq!(dropped, [1]);
}

#[test]
fn an_empty_presentation_shows_title_and_closing() {
    let (shown, dropped) = shown(&Presentation::default(), &resolve);
    assert_eq!(shown, [Shown::Title, Shown::Closing]);
    assert!(dropped.is_empty());
}

#[test]
fn serde_round_trips_and_keeps_unknown_fields_out_of_the_model() {
    let doc = json!({
        "version": 1,
        "language": "fr",
        "title": "Une rue Saint-Denis pour tout le monde",
        "presenter": "Association des résidents du Plateau",
        "closing": "Nous demandons au conseil d'adopter le tracé présenté.",
        "after": null,
        "steps": [
            { "place": "w123~45~67", "title": "Saint-Denis à Rachel", "line": "La traversée passe de 18 m à 9 m.", "photos": ["p3f9a"] }
        ]
    });
    let p: Presentation = serde_json::from_value(doc.clone()).unwrap();
    assert_eq!(p.language, crate::shared::i18n::Locale::FrCa);
    assert_eq!(p.steps[0].photos, ["p3f9a"]);
    let mut back = serde_json::to_value(&p).unwrap();
    // `version` belongs to the store's envelope, not the model.
    back.as_object_mut().unwrap().insert("version".into(), json!(1));
    assert_eq!(back, doc);
    let extra: Presentation = serde_json::from_value(json!({ "language": "en", "future": 1, "steps": [] })).unwrap();
    assert_eq!(extra.language, crate::shared::i18n::Locale::En);
}

#[test]
fn a_refusal_names_its_message() {
    assert_eq!(Refused::PhotoFull.said().key, "presentation-refused-photo-full");
    assert_eq!(Refused::ReadOnly.said().key, "presentation-refused-read-only");
}

#[test]
fn removing_a_step_keeps_the_others_and_an_unknown_one_is_refused() {
    let mut p = with_places(&["a", "b", "c"]);
    p.remove_step(1).unwrap();
    assert_eq!(places(&p), ["a", "c"]);
    assert_eq!(p.remove_step(2), Err(Refused::Unknown));
    assert_eq!(places(&p), ["a", "c"]);
}

#[test]
fn a_step_title_and_line_have_their_limits_and_a_refusal_changes_nothing() {
    let mut p = with_places(&["a"]);
    p.set_step_title(0, "Rachel").unwrap();
    p.set_step_line(0, "Nine metres").unwrap();
    assert_eq!(p.set_step_title(0, &"é".repeat(81)), Err(Refused::TooLong));
    assert_eq!(p.set_step_line(0, &"é".repeat(201)), Err(Refused::TooLong));
    assert_eq!(p.set_step_title(1, "x"), Err(Refused::Unknown));
    assert_eq!(p.set_step_line(1, "x"), Err(Refused::Unknown));
    assert_eq!((p.steps[0].title.as_str(), p.steps[0].line.as_str()), ("Rachel", "Nine metres"));
    assert_eq!(p.set_step_title(0, &"é".repeat(80)), Ok(()));
    assert_eq!(p.set_step_line(0, &"é".repeat(200)), Ok(()));
}

#[test]
fn the_presenter_and_the_closing_have_their_limits() {
    let mut p = Presentation::default();
    assert_eq!(p.set_presenter(&"é".repeat(81)), Err(Refused::TooLong));
    assert_eq!(p.set_presenter(&"é".repeat(80)), Ok(()));
    assert_eq!(p.set_closing(&"é".repeat(201)), Err(Refused::TooLong));
    assert_eq!(p.set_closing(&"é".repeat(200)), Ok(()));
    assert_eq!(p.presenter.chars().count(), 80);
    assert_eq!(p.closing.chars().count(), 200);
}

#[test]
fn text_is_kept_trimmed() {
    let mut p = with_places(&["a"]);
    p.set_title("  Saint-Denis \n").unwrap();
    p.set_step_line(0, " Nine metres ").unwrap();
    assert_eq!(p.title, "Saint-Denis");
    assert_eq!(p.steps[0].line, "Nine metres");
    // Trimmed first: 80 characters with padding is allowed.
    assert_eq!(p.set_title(&format!("  {}  ", "é".repeat(80))), Ok(()));
}

#[test]
fn a_photo_is_added_once_to_a_step() {
    let mut p = with_places(&["a"]);
    p.add_photo(0, "p1").unwrap();
    assert_eq!(p.add_photo(0, "p1"), Err(Refused::Duplicate));
    assert_eq!(p.steps[0].photos, ["p1"]);
}

#[test]
fn after_is_trimmed_blank_is_the_baseline_and_a_long_name_is_refused() {
    let mut p = Presentation::default();
    p.set_after(Some("  Plan B ")).unwrap();
    assert_eq!(p.after.as_deref(), Some("Plan B"));
    assert_eq!(p.set_after(Some(&"é".repeat(81))), Err(Refused::TooLong));
    assert_eq!(p.after.as_deref(), Some("Plan B"));
    p.set_after(Some("   ")).unwrap();
    assert_eq!(p.after, None);
    p.set_after(Some("Plan B")).unwrap();
    p.set_after(None).unwrap();
    assert_eq!(p.after, None);
}

#[test]
fn an_empty_place_or_photo_id_is_refused() {
    let mut p = Presentation::default();
    assert_eq!(p.add_step(""), Err(Refused::Unknown));
    assert_eq!(p.add_step("  "), Err(Refused::Unknown));
    assert!(p.steps.is_empty());
    p.add_step("a").unwrap();
    assert_eq!(p.add_photo(0, ""), Err(Refused::Unknown));
    assert_eq!(p.add_photo(0, " "), Err(Refused::Unknown));
    assert!(p.steps[0].photos.is_empty());
}

fn store() -> (PresentationStore, Rc<MemoryStorage>) {
    let (ports, _, storage) = test_ports();
    (PresentationStore::new(ports.storage), storage)
}

/// `(pending, deleted)` of the presentation's sync entry.
fn pending(storage: &MemoryStorage) -> Option<(bool, bool)> {
    open(storage)?.entry(&Id::new(Kind::Presentation, RECORD)).map(|e| (e.pending, e.deleted))
}

/// Chooses `language` on a page in `page`.
fn choose(s: &PresentationStore, page: Locale, language: Locale) {
    let chosen = s.change_in(page, |p| {
        p.language = language;
        Ok(())
    });
    assert_eq!(chosen, Ok(()));
}

#[test]
fn a_language_chosen_before_any_content_is_kept_here_and_marks_nothing() {
    let cases: [(Locale, &[Locale]); 3] = [(Locale::FrCa, &[Locale::En]), (Locale::En, &[Locale::FrCa]), (Locale::FrCa, &[Locale::En, Locale::FrCa])];
    for ((page, choices), damaged) in cases.iter().flat_map(|c| [(*c, false), (*c, true)]) {
        let (s, storage) = store();
        if damaged {
            storage.remember(PRESENTATION_KEY, "not a document");
        }
        for language in choices {
            choose(&s, page, *language);
            assert_eq!(s.load().language, *language, "kept here");
            assert_eq!((s.raw(), pending(&storage)), (None, None), "{page:?} {choices:?}, damaged: {damaged}");
        }
    }
}

#[test]
fn a_field_this_build_does_not_know_is_content() {
    let (s, storage) = store();
    storage.remember(PRESENTATION_KEY, r#"{"version":1,"language":"fr","music":"calm"}"#);
    assert_eq!(s.raw().map(|r| r["music"].clone()), Some(serde_json::json!("calm")));
    choose(&s, Locale::En, Locale::En);
    assert_eq!(pending(&storage), Some((true, false)));
}

#[test]
fn a_presentation_with_content_that_is_emptied_is_marked_once() {
    for language in [Locale::En, Locale::FrCa] {
        let (s, storage) = store();
        s.change_in(language, |p| p.set_title("A")).unwrap();
        storage.remember(crate::sync::model::SYNC_KEY, "");
        assert_eq!(s.change_in(language, |p| p.set_title("")), Ok(()));
        assert_eq!((s.raw(), pending(&storage)), (None, Some((true, false))), "so the sync sends it as a removal");
        storage.remember(crate::sync::model::SYNC_KEY, "");
        choose(&s, language, if language == Locale::En { Locale::FrCa } else { Locale::En });
        assert_eq!(pending(&storage), None, "blank to blank");
    }
}

#[test]
fn a_change_is_kept_and_marked() {
    let (s, storage) = store();
    assert!(s.is_usable() && s.load() == Presentation::default());
    assert_eq!(s.change_in(Locale::En, |p| p.set_title("Saint-Denis")), Ok(()));
    assert_eq!(s.load().title, "Saint-Denis");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&storage.recall(PRESENTATION_KEY).unwrap()).unwrap()["version"], 1);
    assert_eq!(pending(&storage), Some((true, false)));
    assert_eq!(s.change_in(Locale::En, |p| p.add_step("n7")), Ok(()));
    assert_eq!(places(&s.load()), ["n7"]);
}

#[test]
fn a_refused_edit_keeps_and_marks_nothing() {
    let (s, storage) = store();
    assert_eq!(s.change_in(Locale::En, |p| p.set_title(&"x".repeat(81))), Err(Refused::TooLong));
    assert_eq!((storage.recall(PRESENTATION_KEY), pending(&storage)), (None, None));
}

#[test]
fn an_unchanged_write_marks_nothing() {
    let (s, storage) = store();
    s.change_in(Locale::En, |p| p.set_title("A")).unwrap();
    storage.remember("cityloom-sync", "");
    let before = storage.recall(PRESENTATION_KEY);
    assert_eq!(s.change_in(Locale::En, |p| p.set_title("A")), Ok(()));
    assert_eq!(s.change_in(Locale::En, |_| Ok(())), Ok(()));
    assert_eq!((storage.recall(PRESENTATION_KEY), storage.recall("cityloom-sync").as_deref()), (before, Some("")));
    let (blank, storage) = store();
    assert_eq!(blank.change_in(Locale::En, |p| p.set_title("  ")), Ok(()));
    assert_eq!((storage.recall(PRESENTATION_KEY), pending(&storage)), (None, None), "nothing blank is kept");
}

#[test]
fn a_read_only_project_refuses_and_keeps_nothing() {
    let (ports, _, storage) = test_ports();
    let scoped: Rc<dyn Storage> = Rc::new(ScopedStorage::new(ports.storage, "p1").only_to_read());
    let s = PresentationStore::new(scoped);
    assert_eq!(s.change_in(Locale::En, |p| p.set_title("A")), Err(Refused::ReadOnly));
    assert!(storage.keys().is_empty(), "{:?}", storage.keys());
}

#[test]
fn a_newer_document_is_neither_read_nor_written() {
    let (s, storage) = store();
    let newer = r#"{"version":2,"title":"From the future"}"#;
    storage.remember(PRESENTATION_KEY, newer);
    assert!(!s.is_usable());
    assert_eq!(s.load(), Presentation::default());
    assert_eq!(s.change_in(Locale::En, |p| p.set_title("A")), Err(Refused::Unusable));
    assert!(!s.put_raw(json!({"version": 1})) && !s.remove_raw());
    assert_eq!((storage.recall(PRESENTATION_KEY).as_deref(), s.raw()), (Some(newer), None));
    assert_eq!((storage.recall(DAMAGED_KEY), pending(&storage)), (None, None));
}

#[test]
fn a_damaged_document_is_copied_aside_once() {
    let (s, storage) = store();
    storage.remember(PRESENTATION_KEY, "not json");
    assert!(!s.is_usable() && s.load() == Presentation::default());
    assert_eq!(s.change_in(Locale::En, |p| p.set_title("A")), Ok(()));
    assert_eq!(storage.recall(DAMAGED_KEY).as_deref(), Some("not json"));
    assert!(s.is_usable());
    storage.remember(PRESENTATION_KEY, r#"{"version":1,"title":5}"#);
    assert_eq!(s.change_in(Locale::En, |p| p.set_title("B")), Ok(()));
    assert_eq!(storage.recall(DAMAGED_KEY).as_deref(), Some("not json"), "the first copy stays");
    assert_eq!(s.load().title, "B");
}

#[test]
fn a_field_a_newer_build_adds_survives_a_change() {
    let (s, storage) = store();
    storage.remember(PRESENTATION_KEY, r#"{"version":1,"title":"A","theme":{"dark":true},"steps":[{"place":"n1","mood":"calm"}]}"#);
    assert_eq!(s.change_in(Locale::En, |p| p.set_title("B")), Ok(()));
    assert_eq!(s.change_in(Locale::En, |p| p.set_step_title(0, "Corner")), Ok(()));
    assert_eq!(s.change_in(Locale::En, |p| p.add_step("n2")), Ok(()));
    assert_eq!(s.change_in(Locale::En, |p| p.move_step(0, 1)), Ok(()));
    let raw = s.raw().unwrap();
    assert_eq!((raw["title"].clone(), raw["theme"].clone()), (json!("B"), json!({"dark": true})));
    assert_eq!(s.load().steps[1].place, "n1");
    assert_eq!((raw["steps"][1]["mood"].clone(), raw["steps"][1]["title"].clone()), (json!("calm"), json!("Corner")));
}

#[test]
fn the_syncs_own_writes_are_never_marked_and_keep_the_record_as_it_came() {
    let (s, storage) = store();
    assert_eq!(s.raw(), None);
    let body = json!({"version": 1, "language": "fr", "title": "De ailleurs", "theme": [1]});
    assert!(s.put_raw(body.clone()));
    assert_eq!((s.raw(), s.load().title.as_str(), pending(&storage)), (Some(body), "De ailleurs", None));
    assert!(!s.put_raw(json!({"version": 2})) && !s.put_raw(json!("text")) && !s.put_raw(json!({"title": "no version"})));
    assert!(s.remove_raw() && s.remove_raw());
    assert_eq!((s.raw(), s.load(), pending(&storage)), (None, Presentation::default(), None));
}

#[test]
fn a_write_the_storage_refuses_is_said_and_marks_nothing() {
    let (s, storage) = store();
    storage.refuse(PRESENTATION_KEY);
    assert_eq!(s.change_in(Locale::En, |p| p.set_title("A")), Err(Refused::Unusable));
    assert!(!s.put_raw(json!({"version": 1, "title": "A"})));
    assert_eq!((storage.recall(PRESENTATION_KEY), pending(&storage)), (None, None));
}

#[test]
fn a_damaged_document_that_cannot_be_copied_aside_is_not_written_over() {
    let (s, storage) = store();
    storage.remember(PRESENTATION_KEY, "not json");
    storage.refuse(DAMAGED_KEY);
    assert_eq!(s.change_in(Locale::En, |p| p.set_title("A")), Err(Refused::Unusable));
    assert_eq!((storage.recall(PRESENTATION_KEY).as_deref(), pending(&storage)), (Some("not json"), None));
}

// ---- the panel's view-model ---------------------------------------------------------------

/// A panel over the sample city, in `locale`, with what it said.
fn panel_in(locale: Locale) -> (Rc<PanelVm>, Rc<RecordingAnnouncer>, Rc<MemoryStorage>, CityStore) {
    let t = test_ports_full();
    // the server's pages name their build
    *t.page.build.borrow_mut() = BUILD.to_string();
    let (ports, announcer, storage) = (t.ports, t.announcer, t.storage);
    let store = CityStore::sample(ports.storage.clone());
    let city = store.clone();
    let vm = panel_vm(ports, crate::shared::testing::i18n_for(locale), Rc::new(move || Some(city.open())));
    (vm, announcer, storage, store)
}

fn panel() -> (Rc<PanelVm>, Rc<RecordingAnnouncer>, Rc<MemoryStorage>, CityStore) {
    panel_in(Locale::En)
}

/// The keys of the sample city's streets, in order.
fn street_keys(store: &CityStore) -> Vec<String> {
    let city = store.open();
    (1..=city.view(0).edges.len() as u32).filter_map(|uid| city.street_key(uid)).collect()
}

fn said(vm: &PanelVm, said: &Said) -> String {
    crate::shared::said::say_now(&vm.i18n(), Units::Metres, said)
}

#[test]
fn adding_the_picked_place_makes_a_step_named_after_it() {
    let (vm, announcer, _, store) = panel();
    let key = street_keys(&store)[0].clone();
    assert!(vm.add_place(&key));
    let steps = vm.steps();
    assert_eq!(steps.len(), 1);
    assert_eq!((steps[0].index, steps[0].key.as_str(), steps[0].gone, steps[0].lacks_scenario), (0, key.as_str(), false, false));
    let called = store.open().view(0).edges[0].called.clone();
    assert_eq!(steps[0].place_name, called);
    assert_eq!(announcer.take(), [format!("{} added to the presentation, place 1 of 1.", said(&vm, &called))]);
    assert!(!vm.add_place(&key), "once only");
    assert_eq!(announcer.take(), ["That place is already in the presentation."]);
}

#[test]
fn a_junction_is_named_as_the_city_names_it() {
    let (vm, _, _, store) = panel();
    let city = store.open();
    let node = city.view(0).nodes.iter().find(|n| n.junction && city.junction_key(n.uid).is_some()).map(|n| (n.uid, n.name.clone())).unwrap();
    assert!(vm.add_place(&city.junction_key(node.0).unwrap()));
    assert_eq!(vm.steps()[0].place_name, node.1);
}

#[test]
fn a_place_that_cannot_be_kept_is_refused() {
    let (vm, announcer, storage, _) = panel();
    vm.add_picked(None);
    assert_eq!(announcer.take(), [vm.i18n().tr_now("presentation-refused-unknown", &Args::new())]);
    assert!(storage.recall(PRESENTATION_KEY).is_none());
}

#[test]
fn moving_announces_the_new_position() {
    let (vm, announcer, _, store) = panel();
    let keys = street_keys(&store);
    vm.add_place(&keys[0]);
    vm.add_place(&keys[1]);
    let first = vm.steps()[0].place_name.clone();
    announcer.take();
    assert!(vm.move_down(&keys[0]));
    assert_eq!(announcer.take(), [format!("{} moved to place 2 of 2.", said(&vm, &first))]);
    assert_eq!(vm.steps()[1].key, keys[0]);
    assert!(vm.move_up(&keys[0]));
    assert_eq!(announcer.take(), [format!("{} moved to place 1 of 2.", said(&vm, &first))]);
    assert!(!vm.move_up(&keys[0]) && !vm.move_down(&keys[1]));
    assert_eq!(announcer.take(), ["This place is already first.", "This place is already last."]);
}

#[test]
fn removing_announces_and_names_the_step_that_takes_its_place() {
    let (vm, announcer, _, store) = panel();
    let keys = street_keys(&store);
    for key in &keys[..3] {
        vm.add_place(key);
    }
    let name = said(&vm, &vm.steps()[1].place_name);
    announcer.take();
    assert_eq!(vm.remove(&keys[1]), Some(Some(keys[2].clone())), "the step that moved up");
    assert_eq!(announcer.take(), [format!("{name} removed from the presentation. 2 places left.")]);
    assert_eq!(vm.remove(&keys[2]), Some(Some(keys[0].clone())), "else the one before");
    assert_eq!(vm.remove(&keys[0]), Some(None), "none left");
    announcer.take();
    assert_eq!(vm.remove(&keys[0]), None, "nothing to remove");
    assert_eq!(announcer.take().len(), 0, "a step no longer there is not announced");
}

#[test]
fn a_gone_place_is_flagged_and_counted_out() {
    let (vm, _, storage, store) = panel();
    vm.add_place(&street_keys(&store)[0]);
    vm.add_place("w999~n1~n2");
    let steps = vm.steps();
    assert_eq!((steps[0].gone, steps[1].gone, steps[1].lacks_scenario), (false, true, false));
    assert_eq!(said(&vm, &steps[1].place_name), "A place no longer in the city");
    assert_eq!(vm.gone_count(), 1);
    assert_eq!(vm.gone_notice().as_deref(), Some("One place is no longer in the city. It is left out of the presentation."));
    assert!(PresentationStore::new(storage).load().steps.len() == 2, "kept, to be removed by the person");
}

#[test]
fn a_place_without_the_named_scenario_is_flagged() {
    let (vm, _, _, store) = panel();
    let keys = street_keys(&store);
    store.change_street_scenarios(1, |s, base| s.create("Wider", base.clone())).unwrap();
    vm.refresh();
    vm.add_place(&keys[0]);
    vm.add_place(&keys[1]);
    assert_eq!(vm.after_choices(), ["Wider"]);
    assert!(vm.steps().iter().all(|s| !s.lacks_scenario), "the baseline lacks nothing");
    assert!(vm.set_after(Some("Wider")));
    assert_eq!(vm.after().as_deref(), Some("Wider"));
    assert_eq!(vm.steps().iter().map(|s| s.lacks_scenario).collect::<Vec<_>>(), [false, true]);
    assert_eq!(vm.lacking_count(), 1);
    assert_eq!(vm.lacking_notice().as_deref(), Some("One place has no scenario named Wider. It shows the design as it is now."));
    vm.add_place(&keys[2]);
    assert_eq!(vm.lacking_notice().as_deref(), Some("2 places have no scenario named Wider. They show the design as it is now."));
    assert!(vm.set_after(Some("Gone plan")));
    assert_eq!(vm.after_choices(), ["Wider", "Gone plan"], "a chosen name no place has stays chosen");
}

#[test]
fn a_name_chosen_in_another_case_is_the_city_s_name() {
    let (vm, _, storage, store) = panel();
    store.change_street_scenarios(1, |s, base| s.create("Wider", base.clone())).unwrap();
    PresentationStore::new(storage).change_in(Locale::En, |p| p.set_after(Some("WIDER"))).unwrap();
    assert_eq!((vm.after().as_deref(), vm.after_choices()), (Some("Wider"), vec!["Wider".to_string()]));
    vm.shown();
    let shown = vm.clone();
    let h = html(move || view! { <super::view::PresentationView vm=shown/> }.into_any());
    let option = &h[h.find("<option value=\"Wider\"").expect("its option")..];
    assert!(option[..option.find('>').unwrap()].contains("selected"), "{h}");
}

#[test]
fn a_newer_presentation_is_said_to_be_unusable() {
    let (vm, announcer, storage, _) = panel();
    assert_eq!(vm.unusable_notice(), None);
    storage.remember(PRESENTATION_KEY, r#"{"version":2}"#);
    assert!(vm.unusable_notice().is_some());
    assert!(!vm.set_title("A"));
    assert_eq!(announcer.take(), [vm.i18n().tr_now("presentation-refused-unusable", &Args::new())]);
}

#[test]
fn there_are_no_notices_when_nothing_is_wrong_and_a_refused_step_edit_says_why() {
    let (vm, announcer, _, store) = panel();
    let key = street_keys(&store)[0].clone();
    vm.add_place(&key);
    assert_eq!((vm.long_notice(), vm.gone_notice(), vm.lacking_notice()), (None, None, None));
    announcer.take();
    assert!(!vm.set_step_title(&key, &"a".repeat(81)) && !vm.set_step_line("w999~n1~n2", "x"));
    assert_eq!(announcer.take(), ["That text is too long."], "a step no longer there is a silent no-op");
}

#[test]
fn a_step_that_is_gone_or_lacks_the_scenario_says_so_and_the_ends_cannot_move_further() {
    let (vm, _, _, store) = panel();
    store.change_street_scenarios(1, |s, base| s.create("Wider", base.clone())).unwrap();
    let keys = street_keys(&store);
    vm.add_place(&keys[1]);
    vm.add_place("w999~n1~n2");
    assert!(vm.set_after(Some("Wider")));
    vm.shown();
    let shown = vm.clone();
    let h = html(move || view! { <super::view::PresentationView vm=shown/> }.into_any());
    assert!(h.contains("No longer in the city, so it is left out"), "{h}");
    assert!(h.contains("Has no scenario named Wider"), "{h}");
    assert_eq!(count(&h, "aria-disabled=\"true\""), 2, "the first cannot go up, the last cannot go down: {h}");
    assert!(!h.contains("No places yet"), "{h}");
}

#[test]
fn an_empty_presentation_says_how_to_add_a_place() {
    let (vm, ..) = panel();
    vm.shown();
    let h = html(move || view! { <super::view::PresentationView vm=vm/> }.into_any());
    assert!(h.contains("No places yet") && h.contains("Add to presentation"), "{h}");
}

#[test]
fn the_fields_are_kept() {
    let (vm, _, storage, store) = panel();
    let key = street_keys(&store)[0].clone();
    vm.add_place(&key);
    assert!(vm.set_title(" Saint-Denis ") && vm.set_presenter("Ada") && vm.set_closing("Ask") && vm.set_language("fr"));
    assert!(vm.set_step_title(&key, "Now") && vm.set_step_line(&key, "Calm"));
    let p = PresentationStore::new(storage).load();
    assert_eq!((p.title.as_str(), p.presenter.as_str(), p.closing.as_str(), p.language), ("Saint-Denis", "Ada", "Ask", Locale::FrCa));
    assert_eq!((p.steps[0].title.as_str(), p.steps[0].line.as_str()), ("Now", "Calm"));
    assert_eq!((vm.title(), vm.presenter(), vm.closing(), vm.language()), ("Saint-Denis".into(), "Ada".into(), "Ask".into(), "fr"));
}

#[test]
fn read_only_changes_nothing_and_says_so() {
    let (mut ports, announcer, storage) = test_ports();
    PresentationStore::new(storage.clone()).change_in(Locale::En, |p| p.add_step("n1")).unwrap();
    ports.storage = Rc::new(ScopedStorage::new(ports.storage, "p1").only_to_read());
    let kept = storage.keys();
    let vm = panel_vm(ports, crate::shared::testing::i18n_for(Locale::En), Rc::new(|| None));
    assert!(vm.read_only());
    assert!(!vm.set_title("A") && !vm.set_presenter("A") && !vm.set_closing("A") && !vm.set_language("fr") && !vm.set_after(None));
    assert!(!vm.set_step_title("n1", "A") && !vm.set_step_line("n1", "A") && !vm.add_place("n2") && !vm.move_up("n1") && !vm.move_down("n1"));
    assert_eq!(vm.remove("n1"), None);
    let said = announcer.take();
    assert_eq!(said.len(), 11);
    assert!(said.iter().all(|s| s == "This design is open read-only: nothing can be changed."), "{said:?}");
    assert_eq!(storage.keys(), kept);
}

#[test]
fn six_places_warn() {
    let (vm, _, _, store) = panel();
    for key in &street_keys(&store)[..5] {
        vm.add_place(key);
    }
    assert!(!vm.warns_length());
    vm.add_place("w999~n1~n2");
    assert!(vm.warns_length());
    assert_eq!(vm.long_notice().as_deref(), Some("More than 5 places: the talk may run long."));
}

#[test]
fn a_city_without_roads_flags_nothing() {
    let (ports, ..) = test_ports();
    let vm = panel_vm(ports, crate::shared::testing::i18n_for(Locale::En), Rc::new(|| None));
    vm.add_place("n1");
    assert_eq!((vm.steps()[0].gone, vm.steps()[0].lacks_scenario), (false, false));
}

#[test]
fn the_present_link_names_the_project_and_keeps_read_only() {
    let (mut ports, ..) = test_ports();
    let scoped = ScopedStorage::new(ports.storage.clone(), "p1").only_to_read();
    ports.storage = Rc::new(scoped);
    let vm = panel_vm(ports, crate::shared::testing::i18n_for(Locale::En), Rc::new(|| None));
    assert_eq!(vm.present_href(), "present.html?project=p1&view=1");
}

#[test]
fn the_city_row_counts_the_places() {
    let (vm, _, _, store) = panel();
    assert_eq!(vm.summary(), "None yet");
    vm.add_place(&street_keys(&store)[0]);
    assert_eq!(vm.summary(), "One place");
    let (fr, ..) = panel_in(Locale::FrCa);
    assert_eq!(fr.summary(), "Aucun lieu pour l’instant");
}

/// The stored presentation changed behind the panel, as another tab does it.
fn behind(storage: &Rc<MemoryStorage>, edit: impl FnOnce(&mut Presentation) -> Result<(), Refused>) {
    PresentationStore::new(storage.clone()).change_in(Locale::En, edit).unwrap();
}

#[test]
fn a_press_on_a_row_drawn_before_another_change_acts_on_that_place_or_on_none() {
    let (vm, announcer, storage, store) = panel();
    let keys = street_keys(&store);
    for key in &keys[..3] {
        vm.add_place(key);
    }
    let drawn = vm.steps();
    announcer.take();
    let kept = || PresentationStore::new(storage.clone()).load().steps.iter().map(|s| (s.place.clone(), s.title.clone())).collect::<Vec<_>>();

    // another tab turns the order about: c, a, b
    behind(&storage, |p| p.move_step(2, 0));
    assert!(vm.set_step_title(&drawn[0].id, "Mine"));
    assert_eq!(kept()[1], (keys[0].clone(), "Mine".to_string()), "the title goes to its own place");
    assert!(vm.move_down(&drawn[0].id));
    assert_eq!(kept().iter().map(|s| s.0.clone()).collect::<Vec<_>>(), [keys[2].clone(), keys[1].clone(), keys[0].clone()]);
    assert_eq!(announcer.take().len(), 1);
    assert!(vm.remove(&drawn[1].id).is_some());
    assert_eq!(kept().iter().map(|s| s.0.clone()).collect::<Vec<_>>(), [keys[2].clone(), keys[0].clone()]);
    announcer.take();

    // the other tab removes a place this one still draws
    behind(&storage, |p| p.remove_step(0));
    let before = kept();
    assert!(!vm.move_up(&drawn[2].id) && !vm.move_down(&drawn[2].id) && !vm.set_step_line(&drawn[2].id, "x"));
    assert_eq!(vm.remove(&drawn[2].id), None);
    assert_eq!(kept(), before, "nothing else is touched");
    assert_eq!(announcer.take(), Vec::<String>::new(), "and no wrong step is named");
    assert_eq!(vm.steps().len(), 1, "the panel shows what is kept");
}

#[test]
fn a_new_presentation_takes_the_page_s_language() {
    let (vm, _, storage, store) = panel_in(Locale::FrCa);
    let kept = || PresentationStore::new(storage.clone()).load().language;
    assert_eq!(vm.language(), "fr", "nothing is kept yet");
    assert!(storage.recall(PRESENTATION_KEY).is_none());
    vm.add_place(&street_keys(&store)[0]);
    assert_eq!((vm.language(), kept()), ("fr", Locale::FrCa));
    // removed by the sync, it is new again
    assert!(PresentationStore::new(storage.clone()).remove_raw());
    assert_eq!(vm.language(), "fr");
    assert!(vm.set_title("Talk"));
    assert_eq!(kept(), Locale::FrCa);
}

#[test]
fn a_language_chosen_first_of_all_is_kept() {
    let (vm, _, storage, _) = panel_in(Locale::FrCa);
    assert!(vm.set_language("en"));
    assert_eq!(vm.language(), "en");
    assert_eq!(PresentationStore::new(storage).load().language, Locale::En);
}

#[test]
fn an_existing_presentation_keeps_its_own_language() {
    let (vm, _, storage, store) = panel_in(Locale::FrCa);
    behind(&storage, |p| p.set_title("Talk"));
    assert_eq!(vm.language(), "en");
    vm.add_place(&street_keys(&store)[0]);
    assert_eq!(PresentationStore::new(storage.clone()).load().language, Locale::En);
    // emptied by hand it is still the one that was
    assert!(vm.set_title("") && vm.remove(&street_keys(&store)[0]).is_some());
    assert_eq!(vm.language(), "en");
}

#[test]
fn the_list_keeps_its_role_and_read_only_locks_the_controls() {
    let page = |read_only: bool| {
        let (mut ports, _, storage) = test_ports();
        PresentationStore::new(storage.clone()).change_in(Locale::En, |p| p.add_step("n1")).unwrap();
        if read_only {
            // `first` keeps its records under the bare keys only when unscoped, so write the scoped one too
            let own = ScopedStorage::new(ports.storage.clone(), "p1");
            PresentationStore::new(Rc::new(own)).change_in(Locale::En, |p| p.add_step("n1")).unwrap();
            ports.storage = Rc::new(ScopedStorage::new(ports.storage, "p1").only_to_read());
        }
        let vm = panel_vm(ports, crate::shared::testing::i18n_for(Locale::En), Rc::new(|| None));
        vm.shown();
        html(move || view! { <super::view::PresentationView vm=vm/> }.into_any())
    };
    let h = page(false);
    assert!(h.contains("role=\"list\""), "{h}");
    assert!(!h.contains("read-only-controls"), "{h}");
    let h = page(true);
    // the settings, and the step's fields and buttons
    assert_eq!(count(&h, "class=\"read-only-controls\""), 2, "{h}");
    for control in ["id=\"presentation-language\"", "id=\"presentation-after\"", "id=\"presentation-remove-n1\""] {
        let at = h.find(control).unwrap_or_else(|| panic!("{control}: {h}"));
        let open = h[..at].rfind("<fieldset disabled").expect("inside a locked fieldset");
        assert!(!h[open..at].contains("</fieldset>"), "{control}: {h}");
    }
}

#[test]
fn both_languages_have_the_same_messages() {
    assert_eq!(crate::shared::testing::parity_problems(super::RESOURCES.en, super::RESOURCES.fr), Vec::<String>::new());
}

// ---- the panel ------------------------------------------------------------------------------

#[test]
fn every_control_has_a_name_and_the_list_is_a_list() {
    let (vm, _, _, store) = panel();
    let keys = street_keys(&store);
    vm.add_place(&keys[0]);
    vm.add_place(&keys[1]);
    vm.shown();
    let shown = vm.clone();
    let h = html(move || view! { <super::view::PresentationView vm=shown/> }.into_any());
    let names: Vec<String> = vm.steps().iter().map(|s| said(&vm, &s.place_name)).collect();
    for (i, name) in names.iter().enumerate() {
        for word in ["Move up", "Move down", "Remove"] {
            let label = format!("aria-label=\"{word}: place {}, {name}\"", i + 1);
            assert!(h.contains(&label), "{label} in {h}");
        }
        for field in ["Title", "Line"] {
            assert!(h.contains(&format!(">{field} for place {}, {name}</label>", i + 1)), "{field} {i} in {h}");
        }
    }
    let list = &h[h.find("<ol").expect("an ordered list")..h.find("</ol>").unwrap()];
    assert!(list.contains("aria-labelledby=\"presentation-list-heading\""));
    assert_eq!(count(list, "<li"), 2);
    for id in ["presentation-title", "presentation-presenter", "presentation-closing", "presentation-language", "presentation-after"] {
        assert!(h.contains(&format!("for=\"{id}\"")) && h.contains(&format!("id=\"{id}\"")), "{id} labelled");
    }
    assert!(!h.contains("presentation-long"), "two places do not warn");
}

#[test]
fn the_panel_draws_nothing_until_its_level_is_shown() {
    let (vm, ..) = panel();
    let shown = vm.clone();
    let h = html(move || view! { <super::view::PresentationView vm=shown/> }.into_any());
    assert!(!h.contains("presentation-title"), "{h}");
}

#[test]
fn a_newer_presentation_says_it_cannot_be_changed_here() {
    for (locale, words) in [
        (Locale::En, "This presentation was made by a newer version of CityLoom, so it cannot be changed here."),
        (Locale::FrCa, "Cette présentation vient d’une version plus récente de CityLoom\u{a0}: elle ne peut pas être modifiée ici."),
    ] {
        let (vm, _, storage, _) = panel_in(locale);
        storage.remember(PRESENTATION_KEY, r#"{"version":2}"#);
        assert_eq!((vm.unusable_notice().as_deref(), vm.damaged_notice()), (Some(words), None));
    }
}

#[test]
fn a_damaged_presentation_says_so_until_the_next_change() {
    let (vm, _, storage, _) = panel();
    assert_eq!(vm.damaged_notice(), None);
    storage.remember(PRESENTATION_KEY, "not json");
    vm.shown();
    let words = "The presentation kept here could not be read; a new one starts with your next change.";
    assert_eq!((vm.damaged_notice().as_deref(), vm.unusable_notice()), (Some(words), None));
    let shown = vm.clone();
    let h = html(move || view! { <super::view::PresentationView vm=shown/> }.into_any());
    assert!(h.contains(words), "{h}");
    assert!(vm.set_title("A"));
    assert_eq!(vm.damaged_notice(), None);
}

#[test]
fn a_damaged_presentation_on_a_read_only_page_says_only_that_it_cannot_be_read() {
    for (locale, words) in [(Locale::En, "The presentation kept here could not be read."), (Locale::FrCa, "La présentation conservée ici est illisible.")] {
        let (mut ports, _, storage) = test_ports();
        storage.remember(&format!("{PRESENTATION_KEY}@first"), "not json");
        ports.storage = Rc::new(ScopedStorage::new(ports.storage.clone(), "first").only_to_read());
        let vm = panel_vm(ports, crate::shared::testing::i18n_for(locale), Rc::new(|| None));
        vm.shown();
        assert_eq!(vm.damaged_notice().as_deref(), Some(words));
    }
}

#[test]
fn the_words_of_a_presentation_say_their_language() {
    let (vm, _, _, store) = panel();
    vm.add_place(&street_keys(&store)[0]);
    vm.shown();
    for language in ["en", "fr"] {
        assert!(vm.set_language(language));
        let shown = vm.clone();
        let h = html(move || view! { <super::view::PresentationView vm=shown/> }.into_any());
        for (code, name) in [("en", "English"), ("fr", "Français")] {
            let at = h.find(&format!(">{name}</option>")).or_else(|| h.find(&format!(">{name}<!"))).unwrap_or_else(|| panic!("{name}: {h}"));
            let tag = &h[h[..at].rfind("<option").unwrap()..at];
            assert!(tag.contains(&format!("lang=\"{code}\"")), "{tag}");
        }
        let inputs: Vec<&str> = h.match_indices("<input").map(|(at, _)| &h[at..at + h[at..].find('>').unwrap()]).collect();
        assert_eq!(inputs.len(), 5, "title, presenter, closing and the step's two: {h}");
        for input in inputs {
            assert!(input.contains(&format!("lang=\"{language}\"")), "{language}: {input}");
        }
    }
}

#[test]
fn a_change_of_this_device_s_that_a_later_one_replaced_is_said() {
    use crate::sync::model::{Change, Origin};
    for (project, key) in [(None, "current"), (Some("p1"), "p1:current")] {
        crate::sync::hub::reset();
        let (mut ports, announcer, _) = test_ports();
        if let Some(project) = project {
            ports.storage = Rc::new(ScopedStorage::new(ports.storage, project));
        }
        let _vm = panel_vm(ports, crate::shared::testing::i18n_for(Locale::En), Rc::new(|| None));
        let change = |kind, key: &str, origin| Change { id: Id::new(kind, key), origin };
        crate::sync::hub::publish(&[
            change(Kind::Presentation, key, Origin::Remote),
            change(Kind::Presentation, "p2:current", Origin::Replaced),
            change(Kind::Street, key, Origin::Replaced),
        ]);
        assert!(announcer.take().is_empty(), "nothing of this one's was lost");
        crate::sync::hub::publish(&[change(Kind::Presentation, key, Origin::Replaced)]);
        assert_eq!(announcer.take(), ["Your change to the presentation was replaced by a later one."], "{project:?}");
    }
}

#[test]
fn an_unknown_field_with_no_value_is_not_content() {
    let (s, storage) = store();
    storage.remember(PRESENTATION_KEY, r#"{"version":1,"language":"fr","music":null}"#);
    assert_eq!(s.raw(), None);
    choose(&s, Locale::En, Locale::En);
    assert_eq!(pending(&storage), None);
}

// ---- photos ----

#[test]
fn encode_plan_keeps_1600_on_the_long_side() {
    assert_eq!(encode_plan(4000, 3000), (1600, 1200));
    assert_eq!(encode_plan(3000, 4000), (1200, 1600));
    assert_eq!(encode_plan(1600, 900), (1600, 900));
    assert_eq!(encode_plan(800, 600), (800, 600));
    assert_eq!(encode_plan(100_000, 3), (1600, 1), "a sliver keeps a pixel");
    assert_eq!(encode_plan(0, 0), (1, 1), "a canvas has a pixel");
}

#[test]
fn attempts_are_08_then_06_then_1200_at_06() {
    let attempts: Vec<(u32, f64)> = ATTEMPTS.iter().map(|a| (a.long_side, a.quality)).collect();
    assert_eq!(attempts, [(1600, 0.8), (1600, 0.6), (1200, 0.6)]);
    assert_eq!(scaled(4000, 3000, ATTEMPTS[2].long_side), (1200, 900));
    assert_eq!((fits(MAX_PHOTO_BYTES), fits(MAX_PHOTO_BYTES + 1), MAX_PHOTO_BYTES), (true, false, 300_000));
}

#[test]
fn photo_ids_are_p_and_12_hex() {
    assert_eq!(photo_id("0123456789abcdef0123456789abcdef").as_deref(), Some("p-0123456789ab"));
    assert_eq!(photo_id("0123456789a"), None);
    let id = photo_id(&crate::shared::random::hex128()).unwrap();
    assert!(id.len() == 14 && id.starts_with("p-") && id[2..].bytes().all(|c| c.is_ascii_hexdigit()), "{id}");
}

fn photo(id: &str) -> Photo {
    Photo { id: id.into(), alt: "A crossing".into(), mime: "image/jpeg".into(), bytes: vec![0xff, 0xd8, 0xff] }
}

/// What a port's callback was given, each time it was called.
fn answers<T: 'static>(ask: impl FnOnce(Box<dyn FnOnce(T)>)) -> Vec<T> {
    let got = Rc::new(std::cell::RefCell::new(Vec::new()));
    let into = got.clone();
    ask(Box::new(move |answer| into.borrow_mut().push(answer)));
    got.take()
}

#[test]
fn memory_photos_round_trip_and_report_full() {
    let t = test_ports_full();
    let photos = t.ports.photos.clone();
    assert_eq!(answers(|done| photos.put("first:p-1", photo("p-1"), done)), [Ok(())]);
    assert_eq!(answers(|done| photos.get("first:p-1", done)), [Some(photo("p-1"))]);
    t.photos.set_full(true);
    assert_eq!(answers(|done| photos.put("first:p-2", photo("p-2"), done)), [Err(PhotoError::Full)]);
    assert_eq!(answers(|done| photos.get("first:p-2", done)), [None]);
    assert_eq!(answers(|done| photos.remove("first:p-1", done)), [true], "a full store can still be emptied");
    assert_eq!(answers(|done| photos.get("first:p-1", done)), [None]);
}

// ---- photos on a step --------------------------------------------------------------------------

/// A panel over the sample city with `places` steps, fakes for the photos, and the steps' row ids.
fn photo_panel(places: usize) -> (Rc<PanelVm>, TestPorts, Vec<String>) {
    let t = test_ports_full();
    t.storage.with_randomness(true);
    let store = CityStore::sample(t.ports.storage.clone());
    let keys: Vec<String> = street_keys(&store).into_iter().take(places).collect();
    let vm = panel_vm(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), Rc::new(move || Some(store.open())));
    for key in &keys {
        vm.add_place(key);
    }
    t.announcer.take();
    (vm, t, keys)
}

/// Chooses a picture for the step `step` and keeps it under `alt`.
fn keep(vm: &PanelVm, t: &TestPorts, step: &str, alt: &str) {
    t.picker.stage(Ok(vec![0xff, 0xd8, 0xff]));
    vm.add_photo(step);
    assert!(vm.confirm_alt(alt), "{alt}");
}

/// The keys the photo store holds.
fn kept_photos(t: &TestPorts) -> Vec<String> {
    answers(|done| t.ports.photos.keys("", done)).pop().unwrap()
}

/// `(pending, deleted)` of the photo's sync entry, under the key it travels by.
fn photo_entry(storage: &MemoryStorage, key: &str) -> Option<(bool, bool)> {
    open(storage)?.entry(&Id::new(Kind::Photo, key)).map(|e| (e.pending, e.deleted))
}

fn photo_entries(storage: &MemoryStorage) -> usize {
    open(storage).map_or(0, |doc| doc.records.keys().filter(|name| name.starts_with("picture/")).count())
}

fn photos_of(storage: &Rc<MemoryStorage>) -> Vec<Vec<String>> {
    PresentationStore::new(storage.clone()).load().steps.into_iter().map(|s| s.photos).collect()
}

#[test]
fn a_photo_needs_alt_text_before_it_is_kept() {
    let (vm, t, steps) = photo_panel(1);
    t.picker.stage(Ok(vec![1, 2, 3]));
    vm.add_photo(&steps[0]);
    assert_eq!(vm.pending_alt().map(|p| p.step), Some(steps[0].clone()));
    for (alt, words) in
        [("   ", "Describe the photo before keeping it.".to_string()), (&"é".repeat(151), "Keep the description to 150 characters or fewer.".to_string())]
    {
        assert!(!vm.confirm_alt(alt));
        // the field's own error says it (`FormField`: a polite live region), so it is not announced a second time
        assert_eq!((vm.alt_error(&steps[0]), vm.photo_notice(&steps[0])), (Some(words), None));
        assert_eq!(t.announcer.take(), Vec::<String>::new());
        assert!(vm.pending_alt().is_some(), "still asked");
        assert_eq!((kept_photos(&t), photos_of(&t.storage), photo_entries(&t.storage)), (Vec::<String>::new(), vec![Vec::<String>::new()], 0));
    }
    assert!(vm.confirm_alt(&format!("  {}  ", "é".repeat(150))));
    assert!(vm.pending_alt().is_none() && vm.alt_error(&steps[0]).is_none());
    let id = photos_of(&t.storage)[0][0].clone();
    assert!(id.starts_with("p-") && id.len() == 14, "{id}");
    assert_eq!(kept_photos(&t), [format!("first:{id}")]);
    let kept = vm.thumb(&id).flatten().expect("the thumbnail's bytes");
    assert_eq!(
        (kept.id.as_str(), kept.alt.as_str(), kept.mime.as_str(), kept.bytes.as_slice()),
        (id.as_str(), "é".repeat(150).as_str(), "image/jpeg", &[1u8, 2, 3][..])
    );
    assert_eq!(photo_entry(&t.storage, &id), Some((true, false)));
    assert_eq!(t.announcer.take().len(), 1, "said to be added");
}

#[test]
fn a_cancelled_question_or_a_closed_chooser_changes_nothing_and_shows_no_error() {
    let (vm, t, steps) = photo_panel(1);
    vm.add_photo(&steps[0]);
    assert!(vm.pending_alt().is_none() && vm.photo_notice(&steps[0]).is_none(), "the chooser was closed");
    assert!(t.announcer.take().is_empty());
    t.picker.stage(Ok(vec![1]));
    vm.add_photo(&steps[0]);
    vm.cancel_alt();
    assert!(vm.pending_alt().is_none());
    assert!(!vm.confirm_alt("A crossing"), "nothing is asked any more");
    assert_eq!((kept_photos(&t), photo_entries(&t.storage)), (Vec::<String>::new(), 0));
}

#[test]
fn a_file_that_cannot_be_used_says_why() {
    let (vm, t, steps) = photo_panel(1);
    for (error, words) in [
        (PhotoError::NotAnImage, "That file is not a picture this browser can read."),
        (PhotoError::TooLarge, "That picture is too large, even made smaller. Choose another one."),
        (PhotoError::Unavailable, "This browser could not keep the photo. Nothing was changed."),
    ] {
        t.picker.stage(Err(error));
        vm.add_photo(&steps[0]);
        assert_eq!(vm.photo_notice(&steps[0]).as_deref(), Some(words));
        assert_eq!(t.announcer.take(), [words]);
        assert!(vm.pending_alt().is_none());
    }
}

/// Confirms a photo against a store that will not keep it, and expects `words` and nothing changed.
fn refused_by_the_store(break_it: impl FnOnce(&TestPorts), words: &str) {
    let (vm, t, steps) = photo_panel(1);
    let before = t.storage.recall(PRESENTATION_KEY);
    t.picker.stage(Ok(vec![1]));
    vm.add_photo(&steps[0]);
    break_it(&t);
    vm.confirm_alt("A crossing");
    assert_eq!(vm.photo_notice(&steps[0]).as_deref(), Some(words));
    assert_eq!(t.announcer.take(), [words]);
    assert_eq!((t.storage.recall(PRESENTATION_KEY), photo_entries(&t.storage)), (before, 0));
    t.photos.set_unavailable(false);
    assert_eq!(kept_photos(&t), Vec::<String>::new());
}

#[test]
fn the_store_unavailable_says_so_and_changes_nothing() {
    refused_by_the_store(|t| t.photos.set_unavailable(true), "This browser could not keep the photo. Nothing was changed.");
}

#[test]
fn the_store_full_says_so_and_changes_nothing() {
    refused_by_the_store(|t| t.photos.set_full(true), "This browser has no room left for photos. Nothing was changed.");
}

#[test]
fn a_photo_the_presentation_cannot_take_after_all_is_not_left_in_the_store() {
    let (vm, t, steps) = photo_panel(1);
    t.picker.stage(Ok(vec![1]));
    vm.add_photo(&steps[0]);
    // another tab fills the step while the question is open
    behind(&t.storage, |p| ["a", "b", "c"].iter().try_for_each(|id| p.add_photo(0, id)));
    assert!(!vm.confirm_alt("A crossing"));
    assert_eq!((kept_photos(&t), photo_entries(&t.storage)), (Vec::<String>::new(), 0));
    assert_eq!(vm.photo_notice(&steps[0]).as_deref(), Some("A place can hold 3 photos at most."));
}

#[test]
fn removing_a_photo_marks_it_deleted() {
    let (vm, t, steps) = photo_panel(1);
    keep(&vm, &t, &steps[0], "A crossing");
    keep(&vm, &t, &steps[0], "A bench");
    let ids = photos_of(&t.storage)[0].clone();
    t.announcer.take();
    assert_eq!(vm.remove_photo(&steps[0], &ids[0]), Some(Some(ids[1].clone())), "the photo that takes its place");
    assert_eq!(photos_of(&t.storage), [vec![ids[1].clone()]]);
    assert_eq!(kept_photos(&t), [format!("first:{}", ids[1])]);
    assert_eq!(photo_entry(&t.storage, &ids[0]), Some((true, true)));
    assert_eq!(photo_entry(&t.storage, &ids[1]), Some((true, false)));
    assert_eq!(t.announcer.take().len(), 1);
    assert_eq!(vm.remove_photo(&steps[0], &ids[1]), Some(None), "none left");
    assert_eq!(vm.remove_photo(&steps[0], &ids[1]), None, "nothing to remove");
}

#[test]
fn a_fourth_photo_on_a_step_is_refused() {
    let (vm, t, steps) = photo_panel(1);
    for alt in ["a", "b", "c"] {
        keep(&vm, &t, &steps[0], alt);
    }
    assert_eq!(photos_of(&t.storage)[0].len(), 3, "each has an id of its own");
    t.announcer.take();
    t.picker.stage(Ok(vec![1]));
    vm.add_photo(&steps[0]);
    assert!(vm.pending_alt().is_none());
    assert_eq!(t.announcer.take(), ["A place can hold 3 photos at most."]);
    assert_eq!(vm.photo_notice(&steps[0]).as_deref(), Some("A place can hold 3 photos at most."));
    assert_eq!((kept_photos(&t).len(), photos_of(&t.storage)[0].len()), (3, 3));
    assert_eq!(answers(|done| t.ports.photo_picker.pick(done)), [Ok(vec![1])], "the chooser was never opened");
}

#[test]
fn a_thirteenth_photo_is_refused() {
    let (vm, t, steps) = photo_panel(5);
    for step in &steps[..4] {
        for alt in ["a", "b", "c"] {
            keep(&vm, &t, step, alt);
        }
    }
    t.announcer.take();
    t.picker.stage(Ok(vec![1]));
    vm.add_photo(&steps[4]);
    assert!(vm.pending_alt().is_none());
    assert_eq!(t.announcer.take(), ["The presentation holds as many photos as it can."]);
    assert_eq!(kept_photos(&t).len(), 12);
}

#[test]
fn removing_a_step_drops_its_photos_but_not_one_another_step_holds() {
    let (vm, t, steps) = photo_panel(2);
    keep(&vm, &t, &steps[0], "mine");
    keep(&vm, &t, &steps[0], "shared");
    let ids = photos_of(&t.storage)[0].clone();
    behind(&t.storage, |p| p.add_photo(1, &ids[1]));
    assert!(vm.remove(&steps[0]).is_some());
    assert_eq!(kept_photos(&t), [format!("first:{}", ids[1])]);
    assert_eq!(photo_entry(&t.storage, &ids[0]), Some((true, true)));
    assert_eq!(photo_entry(&t.storage, &ids[1]), Some((true, false)));
}

/// Puts a photo in the store under each of `keys`.
fn plant(t: &TestPorts, keys: &[&str]) {
    for key in keys {
        assert_eq!(answers(|done| t.ports.photos.put(key, photo(key), done)), [Ok(())]);
    }
}

#[test]
fn an_orphan_photo_is_swept() {
    let (vm, t, steps) = photo_panel(1);
    keep(&vm, &t, &steps[0], "kept");
    let kept = format!("first:{}", photos_of(&t.storage)[0][0]);
    plant(&t, &["first:p-orphan", "p2:p-other"]);
    let marked = photo_entries(&t.storage);
    vm.shown();
    let mut expected = vec![kept, "p2:p-other".to_string()];
    expected.sort();
    assert_eq!(kept_photos(&t), expected, "another project's photos are its own");
    assert_eq!(photo_entries(&t.storage), marked, "swept here only: nothing for the sync");
}

#[test]
fn nothing_is_swept_where_the_presentation_cannot_be_trusted() {
    for document in [None, Some(""), Some("not json"), Some(r#"{"version":2}"#)] {
        let (vm, t, _) = photo_panel(0);
        if let Some(document) = document {
            t.storage.remember(PRESENTATION_KEY, document);
        }
        plant(&t, &["first:p-1"]);
        vm.shown();
        assert_eq!(kept_photos(&t), ["first:p-1"], "{document:?}");
        assert_eq!(photo_entries(&t.storage), 0);
    }
}

#[test]
fn a_read_only_project_keeps_every_photo_and_takes_none() {
    let mut t = test_ports_full();
    t.storage.with_randomness(true);
    let own: Rc<dyn Storage> = Rc::new(ScopedStorage::new(t.ports.storage.clone(), "p1"));
    let store = PresentationStore::new(own);
    store.change_in(Locale::En, |p| p.add_step("n1")).unwrap();
    store.change_in(Locale::En, |p| p.add_photo(0, "p-used")).unwrap();
    plant(&t, &["p1:p-used", "p1:p-orphan"]);
    t.ports.storage = Rc::new(ScopedStorage::new(t.ports.storage.clone(), "p1").only_to_read());
    let vm = panel_vm(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), Rc::new(|| None));
    vm.shown();
    let kept = t.storage.keys();
    t.picker.stage(Ok(vec![1]));
    vm.add_photo("n1");
    assert!(vm.pending_alt().is_none() && !vm.confirm_alt("x"));
    assert_eq!(vm.remove_photo("n1", "p-used"), None);
    assert_eq!(kept_photos(&t), ["p1:p-orphan", "p1:p-used"]);
    assert_eq!(t.storage.keys(), kept);
    assert_eq!(photo_entries(&t.storage), 0);
    assert!(t.announcer.take().iter().all(|s| s == "This design is open read-only: nothing can be changed."));
    // shown, and locked
    let h = html(move || view! { <super::view::PresentationView vm=vm/> }.into_any());
    for control in ["id=\"presentation-photo-add-n1\"", "id=\"presentation-photo-remove-p-used\""] {
        let at = h.find(control).unwrap_or_else(|| panic!("{control}: {h}"));
        let open = h[..at].rfind("<fieldset disabled").expect("inside a locked fieldset");
        assert!(!h[open..at].contains("</fieldset>"), "{control}: {h}");
    }
}

#[test]
fn a_project_s_photo_travels_under_its_own_key() {
    let mut t = test_ports_full();
    t.storage.with_randomness(true);
    t.ports.storage = Rc::new(ScopedStorage::new(t.ports.storage.clone(), "p1"));
    let vm = panel_vm(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), Rc::new(|| None));
    vm.add_place("n1");
    keep(&vm, &t, "n1", "A crossing");
    let id = PresentationStore::new(t.ports.storage.clone()).load().steps[0].photos[0].clone();
    assert_eq!(kept_photos(&t), [format!("p1:{id}")]);
    assert_eq!(photo_entry(&t.storage, &format!("p1:{id}")), Some((true, false)));
}

#[test]
fn a_thumbnail_has_its_alt_text_and_a_remove_button_that_names_it() {
    let (vm, t, steps) = photo_panel(1);
    keep(&vm, &t, &steps[0], "A wide crossing");
    let place = said(&vm, &vm.steps()[0].place_name);
    behind(&t.storage, |p| p.add_photo(0, "p-elsewhere"));
    // a new panel, as on the next visit: the bytes come from the store
    let store = CityStore::sample(t.ports.storage.clone());
    let vm = panel_vm(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), Rc::new(move || Some(store.open())));
    vm.shown();
    let shown = vm.clone();
    let h = html(move || view! { <super::view::PresentationView vm=shown/> }.into_any());
    assert!(h.contains("alt=\"A wide crossing\""), "{h}");
    assert!(h.contains(&format!("aria-label=\"Remove photo 1 of place 1, {place}, A wide crossing\"")), "{h}");
    assert!(h.contains(&format!("aria-label=\"Remove photo 2 of place 1, {place}, not on this device\"")), "{h}");
    assert!(h.contains(&format!("aria-label=\"Add photo: place 1, {place}\"")), "{h}");
    assert!(!h.contains("role=\"group\""), "nothing asked: {h}");
}

#[test]
fn the_alt_question_is_a_labelled_group_with_a_count() {
    let (vm, t, steps) = photo_panel(1);
    vm.shown();
    t.picker.stage(Ok(vec![1]));
    vm.add_photo(&steps[0]);
    let id = steps[0].clone();
    let h = html(move || view! { <super::view::PresentationView vm=vm/> }.into_any());
    let group = &h[h.find("role=\"group\"").unwrap_or_else(|| panic!("{h}"))..];
    assert!(h.contains("Describe the photo for place 1"), "{h}");
    assert!(group.contains(&format!("for=\"presentation-alt-{id}\"")) && group.contains(&format!("id=\"presentation-alt-{id}\"")), "{h}");
    assert!(group.contains("150 characters left"), "{h}");
    assert!(group.contains("Keep photo") && group.contains("Cancel"), "{h}");
}

#[test]
fn a_question_goes_with_its_step() {
    let (vm, t, steps) = photo_panel(1);
    t.picker.stage(Ok(vec![1]));
    vm.add_photo(&steps[0]);
    assert!(!vm.confirm_alt(""));
    assert!(vm.remove(&steps[0]).is_some());
    assert!(vm.add_place(&steps[0]));
    assert_eq!((vm.pending_alt(), vm.photo_notice(&steps[0])), (None, None), "nothing is left over for the place added again");
}

/// A photo store whose `put` answers only when the test says, as IndexedDB answers later.
#[derive(Default)]
struct LatePhotos {
    kept: MemoryPhotos,
    waiting: std::cell::RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl LatePhotos {
    fn answer(&self) {
        for answer in self.waiting.take() {
            answer();
        }
    }
}

impl PhotoStore for LatePhotos {
    fn put(&self, key: &str, photo: Photo, done: Box<dyn FnOnce(Result<(), PhotoError>)>) {
        self.kept.put(key, photo, Box::new(|_| {}));
        self.waiting.borrow_mut().push(Box::new(move || done(Ok(()))));
    }
    fn get(&self, key: &str, done: Box<dyn FnOnce(Option<Photo>)>) {
        self.kept.get(key, done);
    }
    fn get_many(&self, keys: Vec<String>, done: Box<dyn FnOnce(Vec<(String, Photo)>)>) {
        self.kept.get_many(keys, done);
    }
    fn remove(&self, key: &str, done: Box<dyn FnOnce(bool)>) {
        self.kept.remove(key, done);
    }
    fn keys(&self, prefix: &str, done: Box<dyn FnOnce(Vec<String>)>) {
        self.kept.keys(prefix, done);
    }
}

#[test]
fn a_photo_kept_after_its_step_has_gone_is_taken_out_again() {
    let mut t = test_ports_full();
    t.storage.with_randomness(true);
    let late = Rc::new(LatePhotos::default());
    t.ports.photos = late.clone();
    let vm = panel_vm(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), Rc::new(|| None));
    vm.add_place("n1");
    t.picker.stage(Ok(vec![1]));
    vm.add_photo("n1");
    assert!(vm.confirm_alt("A crossing"));
    assert_eq!(photos_of(&t.storage), [Vec::<String>::new()], "not named until the store has it");
    behind(&t.storage, |p| p.remove_step(0));
    late.answer();
    assert_eq!(answers(|done| late.keys("", done)), [Vec::<String>::new()]);
    assert_eq!(photo_entries(&t.storage), 0);
}

#[test]
fn a_photo_without_an_id_to_take_is_not_kept() {
    let (vm, t, steps) = photo_panel(1);
    t.storage.with_randomness(false);
    t.picker.stage(Ok(vec![1]));
    vm.add_photo(&steps[0]);
    assert!(!vm.confirm_alt("A crossing"));
    assert_eq!(vm.photo_notice(&steps[0]).as_deref(), Some("This browser could not keep the photo. Nothing was changed."));
    assert_eq!((kept_photos(&t), photo_entries(&t.storage)), (Vec::<String>::new(), 0));
}

#[test]
fn a_photo_another_step_holds_too_stays_when_one_step_lets_it_go() {
    let (vm, t, steps) = photo_panel(2);
    keep(&vm, &t, &steps[0], "shared");
    let id = photos_of(&t.storage)[0][0].clone();
    behind(&t.storage, |p| p.add_photo(1, &id));
    assert_eq!(vm.remove_photo(&steps[0], &id), Some(None));
    assert_eq!(kept_photos(&t), [format!("first:{id}")]);
    assert_eq!(photo_entry(&t.storage, &id), Some((true, false)));
}

#[test]
fn a_photo_that_arrives_with_a_sync_is_shown() {
    crate::sync::hub::reset();
    let (vm, t, _) = photo_panel(1);
    behind(&t.storage, |p| p.add_photo(0, "p-late"));
    vm.shown();
    assert_eq!(vm.thumb("p-late"), Some(None), "not on this device yet");
    plant(&t, &["first:p-late"]);
    crate::sync::hub::publish(&[crate::sync::model::Change { id: Id::new(Kind::Photo, "p-late"), origin: crate::sync::model::Origin::Remote }]);
    assert_eq!(vm.thumb("p-late").flatten().map(|p| p.alt.clone()).as_deref(), Some("A crossing"));
}

const LET_GO: &str = "The photo that waited for a description was let go.";

#[test]
fn a_press_on_add_photo_lets_the_waiting_picture_go_first() {
    let (vm, t, steps) = photo_panel(2);
    t.picker.stage(Ok(vec![1]));
    vm.add_photo(&steps[0]);
    assert!(!vm.confirm_alt(""));
    t.announcer.take();
    t.picker.stage(Ok(vec![2]));
    vm.add_photo(&steps[1]);
    assert_eq!(t.announcer.take(), [LET_GO]);
    assert_eq!(vm.pending_alt().map(|p| p.step), Some(steps[1].clone()));
    assert_eq!(vm.photo_notice(&steps[0]), None, "what was said of the dropped question goes with it");
    // the same step, and a chooser closed without a choice: nothing waits any more
    vm.add_photo(&steps[1]);
    assert_eq!(t.announcer.take(), [LET_GO]);
    assert_eq!(vm.pending_alt(), None);
    assert_eq!(kept_photos(&t), Vec::<String>::new());
}

#[test]
fn a_step_that_cannot_be_saved_with_its_photo_says_so_at_the_step() {
    let (vm, t, steps) = photo_panel(1);
    t.picker.stage(Ok(vec![1]));
    vm.add_photo(&steps[0]);
    t.storage.refuse(PRESENTATION_KEY);
    t.announcer.take();
    vm.confirm_alt("A crossing");
    let words = vm.i18n().tr_now("presentation-refused-unusable", &Args::new());
    assert_eq!(vm.photo_notice(&steps[0]), Some(words.clone()));
    assert_eq!(t.announcer.take(), [words]);
    assert_eq!((kept_photos(&t), photo_entries(&t.storage)), (Vec::<String>::new(), 0));
}

#[test]
fn a_question_whose_step_has_gone_is_forgotten() {
    for noticed_by in ["a refresh", "the command that adds the place again"] {
        let (vm, t, steps) = photo_panel(1);
        t.picker.stage(Ok(vec![1]));
        vm.add_photo(&steps[0]);
        // another tab removes the place
        behind(&t.storage, |p| p.remove_step(0));
        if noticed_by == "a refresh" {
            vm.refresh();
            assert_eq!(vm.pending_alt(), None);
        }
        assert!(vm.add_place(&steps[0]));
        assert_eq!(vm.pending_alt(), None, "{noticed_by}");
    }
}

#[test]
fn a_photo_added_elsewhere_is_read_when_the_panel_is_drawn_again() {
    let (vm, t, _) = photo_panel(1);
    vm.shown();
    let shown = |id: &str| vm.thumb(id).map(|photo| photo.is_some());
    behind(&t.storage, |p| p.add_photo(0, "p-there"));
    plant(&t, &["first:p-there"]);
    assert!(vm.set_title("Talk"));
    assert_eq!(shown("p-there"), Some(true));
    behind(&t.storage, |p| p.add_photo(0, "p-nowhere"));
    assert!(vm.set_presenter("Ada"));
    assert_eq!(shown("p-nowhere"), Some(false), "said not to be on this device");
    plant(&t, &["first:p-nowhere"]);
    assert!(vm.set_closing("Ask"));
    assert_eq!(shown("p-nowhere"), Some(false), "a redraw reads only what has not been read");
    vm.refresh();
    assert_eq!(shown("p-nowhere"), Some(true), "a sync, or the panel shown again, asks again");
}

#[test]
fn a_photo_refusal_is_announced_once_and_shown_without_a_live_region() {
    let (vm, t, steps) = photo_panel(1);
    vm.shown();
    t.picker.stage(Err(PhotoError::NotAnImage));
    vm.add_photo(&steps[0]);
    assert_eq!(t.announcer.take().len(), 1);
    let h = html(move || view! { <super::view::PresentationView vm=vm/> }.into_any());
    let at = h.find("That file is not a picture").unwrap_or_else(|| panic!("shown: {h}"));
    assert!(h[..at].rfind("<p").is_some_and(|p| h[p..at].contains("presentation-photo-trouble")), "{h}");
    // the offline line is the panel's one live region of its own, and says nothing of photos
    let rest = h.replace(r#"<p id="presentation-offline-status" role="status">"#, "<p>");
    assert!(!rest.contains("role=\"status\"") && !rest.contains("role=\"alert\"") && !rest.contains("aria-live=\"assertive\""), "{h}");
}

#[test]
fn a_press_on_a_full_step_keeps_another_step_s_waiting_picture() {
    let (vm, t, steps) = photo_panel(2);
    for n in 0..3 {
        keep(&vm, &t, &steps[1], &format!("photo {n}"));
    }
    t.picker.stage(Ok(vec![9]));
    vm.add_photo(&steps[0]);
    t.announcer.take();
    vm.add_photo(&steps[1]);
    assert_eq!(vm.pending_alt().map(|p| p.step), Some(steps[0].clone()), "the question stays");
    assert!(vm.photo_notice(&steps[1]).is_some());
    assert!(t.announcer.take().iter().all(|s| s != LET_GO));
}

/// A photo store that answers `get_many` only when the test says, with what it held when asked, as IndexedDB may.
#[derive(Default)]
struct LateReads {
    kept: MemoryPhotos,
    waiting: std::cell::RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl LateReads {
    /// Answers the read number `at` of those waiting.
    fn answer(&self, at: usize) {
        let answer = self.waiting.borrow_mut().remove(at);
        answer();
    }
}

impl PhotoStore for LateReads {
    fn put(&self, key: &str, photo: Photo, done: Box<dyn FnOnce(Result<(), PhotoError>)>) {
        self.kept.put(key, photo, done);
    }
    fn get(&self, key: &str, done: Box<dyn FnOnce(Option<Photo>)>) {
        self.kept.get(key, done);
    }
    fn get_many(&self, keys: Vec<String>, done: Box<dyn FnOnce(Vec<(String, Photo)>)>) {
        let found = Rc::new(std::cell::RefCell::new(Vec::new()));
        let now = found.clone();
        self.kept.get_many(keys, Box::new(move |photos| *now.borrow_mut() = photos));
        self.waiting.borrow_mut().push(Box::new(move || done(found.take())));
    }
    fn remove(&self, key: &str, done: Box<dyn FnOnce(bool)>) {
        self.kept.remove(key, done);
    }
    fn keys(&self, prefix: &str, done: Box<dyn FnOnce(Vec<String>)>) {
        self.kept.keys(prefix, done);
    }
}

#[test]
fn a_refresh_during_a_read_asks_again_and_a_late_nothing_does_not_hide_the_photo() {
    for answers_in in [[0, 0], [1, 0]] {
        let mut t = test_ports_full();
        let late = Rc::new(LateReads::default());
        t.ports.photos = late.clone();
        let vm = panel_vm(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), Rc::new(|| None));
        vm.add_place("n1");
        behind(&t.storage, |p| p.add_photo(0, "p-late"));
        vm.shown();
        // the photo arrives while the first read is still out
        late.kept.put("first:p-late", photo("p-late"), Box::new(|_| {}));
        vm.refresh();
        assert_eq!(late.waiting.borrow().len(), 2, "asked again");
        for at in answers_in {
            late.answer(at);
        }
        assert!(vm.thumb("p-late").flatten().is_some(), "{answers_in:?}");
    }
}

#[test]
fn the_sweep_spares_a_photo_the_server_holds() {
    let (vm, t, _) = photo_panel(1);
    plant(&t, &["first:p-held", "first:p-removed", "first:p-unsent"]);
    let mut doc = open(&*t.storage).expect("the sync document");
    let entry = |rev, deleted| crate::sync::model::Entry { edited_at: "2027-01-15T08:00:00.000Z".into(), pending: false, deleted, rev, blocked: false };
    doc.records.insert("picture/p-held".into(), entry(4, false));
    doc.records.insert("picture/p-removed".into(), entry(5, true));
    doc.records.insert("picture/p-unsent".into(), entry(0, false));
    assert!(crate::sync::model::save(&*t.storage, &doc));
    vm.shown();
    assert_eq!(kept_photos(&t), ["first:p-held"], "its removal comes as a tombstone");
}

#[test]
fn nothing_is_swept_where_the_sync_document_cannot_say_what_the_server_holds() {
    for document in ["not json", r#"{"version":99}"#] {
        let (vm, t, _) = photo_panel(1);
        plant(&t, &["first:p-orphan"]);
        t.storage.remember(crate::sync::model::SYNC_KEY, document);
        vm.shown();
        assert_eq!(kept_photos(&t), ["first:p-orphan"], "{document}");
        assert_eq!(t.storage.recall(crate::sync::model::SYNC_KEY).as_deref(), Some(document), "and it is not written");
    }
}

#[test]
fn the_sweep_looks_up_a_project_s_photo_under_its_own_key() {
    let mut t = test_ports_full();
    t.ports.storage = Rc::new(ScopedStorage::new(t.ports.storage.clone(), "p1"));
    PresentationStore::new(t.ports.storage.clone()).change_in(Locale::En, |p| p.add_step("n1")).unwrap();
    plant(&t, &["p1:p-held", "p1:p-orphan"]);
    let mut doc = open(&*t.storage).expect("the sync document");
    let entry = crate::sync::model::Entry { edited_at: "2027-01-15T08:00:00.000Z".into(), pending: false, deleted: false, rev: 4, blocked: false };
    doc.records.insert("picture/p1:p-held".into(), entry);
    assert!(crate::sync::model::save(&*t.storage, &doc));
    panel_vm(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), Rc::new(|| None)).shown();
    assert_eq!(kept_photos(&t), ["p1:p-held"]);
}

#[test]
fn a_shared_copy_says_a_photo_it_lacks_was_not_carried_by_its_link() {
    for (locale, copy_words, own_words) in
        [(Locale::En, "not carried by this link", "not on this device"), (Locale::FrCa, "non transmise par ce lien", "absente de cet appareil")]
    {
        let t = test_ports_full();
        let copy = crate::project::copies::keep(&t.ports.storage, "tok", "Shared", "q", &[]).unwrap();
        for (id, words) in [(copy.as_str(), copy_words), ("p1", own_words)] {
            let mut ports = t.ports.clone();
            ports.storage = Rc::new(ScopedStorage::new(t.ports.storage.clone(), id));
            let vm = panel_vm(ports, crate::shared::testing::i18n_for(locale), Rc::new(|| None));
            assert_eq!(vm.missing_photo(), words, "{id}");
        }
    }
}

/// Says the device's work goes to an account's server copy.
fn syncing(storage: &MemoryStorage) {
    let mut doc = open(storage).expect("the sync document");
    doc.user = Some("ada".into());
    assert!(crate::sync::model::save(storage, &doc));
}

#[test]
fn a_removed_photo_is_hidden_at_once_and_kept_until_the_server_has_its_removal() {
    let (vm, t, steps) = photo_panel(2);
    keep(&vm, &t, &steps[0], "A crossing");
    keep(&vm, &t, &steps[1], "A bench");
    let ids: Vec<String> = photos_of(&t.storage).concat();
    syncing(&t.storage);
    assert!(vm.remove_photo(&steps[0], &ids[0]).is_some());
    assert!(vm.remove(&steps[1]).is_some());
    assert!(ids.iter().all(|id| photo_entry(&t.storage, id) == Some((true, true)) && vm.thumb(id).is_none()), "gone from the panel");
    assert_eq!(kept_photos(&t).len(), 2, "the bytes wait for the server");
    vm.shown();
    assert_eq!(kept_photos(&t).len(), 2, "and the sweep spares them");
}

/// A photo store that lists its keys only when the test says, with what it held when asked, as IndexedDB may.
#[derive(Default)]
struct LateKeys {
    kept: MemoryPhotos,
    waiting: std::cell::RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl PhotoStore for LateKeys {
    fn put(&self, key: &str, photo: Photo, done: Box<dyn FnOnce(Result<(), PhotoError>)>) {
        self.kept.put(key, photo, done);
    }
    fn get(&self, key: &str, done: Box<dyn FnOnce(Option<Photo>)>) {
        self.kept.get(key, done);
    }
    fn get_many(&self, keys: Vec<String>, done: Box<dyn FnOnce(Vec<(String, Photo)>)>) {
        self.kept.get_many(keys, done);
    }
    fn remove(&self, key: &str, done: Box<dyn FnOnce(bool)>) {
        self.kept.remove(key, done);
    }
    fn keys(&self, prefix: &str, done: Box<dyn FnOnce(Vec<String>)>) {
        let found = Rc::new(std::cell::RefCell::new(Vec::new()));
        let now = found.clone();
        self.kept.keys(prefix, Box::new(move |keys| *now.borrow_mut() = keys));
        self.waiting.borrow_mut().push(Box::new(move || done(found.take())));
    }
}

#[test]
fn a_photo_a_step_takes_while_the_sweep_waits_for_the_keys_is_kept() {
    let mut t = test_ports_full();
    let late = Rc::new(LateKeys::default());
    t.ports.photos = late.clone();
    for id in ["p-new", "p-orphan"] {
        late.kept.put(&format!("first:{id}"), photo(id), Box::new(|_| {}));
    }
    let vm = panel_vm(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), Rc::new(|| None));
    vm.add_place("n1");
    vm.shown();
    behind(&t.storage, |p| p.add_photo(0, "p-new"));
    for answer in late.waiting.take() {
        answer();
    }
    let left = Rc::new(std::cell::RefCell::new(Vec::new()));
    let answer = left.clone();
    late.kept.keys("", Box::new(move |keys| *answer.borrow_mut() = keys));
    assert_eq!(left.take(), ["first:p-new"]);
}

#[test]
fn a_refused_description_is_the_field_s_error_and_the_field_takes_any_length() {
    let (vm, t, steps) = photo_panel(1);
    vm.shown();
    t.picker.stage(Ok(vec![1]));
    vm.add_photo(&steps[0]);
    let id = steps[0].clone();
    let field = |vm: &Rc<PanelVm>| {
        let shown = vm.clone();
        let h = html(move || view! { <super::view::PresentationView vm=shown/> }.into_any());
        let at = h.find(&format!("id=\"presentation-alt-{id}\"")).unwrap_or_else(|| panic!("{h}"));
        let tag = h[h[..at].rfind("<input").unwrap()..].split_inclusive('>').next().unwrap().to_string();
        (h, tag)
    };
    let (_, tag) = field(&vm);
    assert!(!tag.contains("aria-invalid") && !tag.contains("maxlength"), "{tag}");
    assert!(tag.contains(&format!("aria-describedby=\"presentation-alt-{id}-hint\"")), "{tag}");
    assert!(!vm.confirm_alt(""));
    let (h, tag) = field(&vm);
    assert!(tag.contains("aria-invalid=\"true\""), "{tag}");
    assert!(tag.contains(&format!("aria-describedby=\"presentation-alt-{id}-hint presentation-alt-{id}-error\"")), "{tag}");
    assert!(h.contains("Describe the photo before keeping it."), "{h}");
    assert!(!h.contains("presentation-photo-trouble"), "said once: {h}");
}

// ---- presenting (CLM-126) ----

fn words(vm: &PresentVm, said: &Said) -> String {
    crate::shared::said::say_now(&vm.i18n(), Units::Metres, said)
}

const BACK: &str = "map.html?project=p";

fn projection() -> Projection {
    Projection::new(Area::new("Plateau", 45.5261, -73.5978).bounds(), [0.0, 0.0])
}

/// The sample city, its street 1 with a scenario "Wider" whose design differs, and the keys of its streets and of
/// its first junction.
fn presented_city(t: &TestPorts) -> (City, Vec<String>, String) {
    let store = CityStore::sample(t.ports.storage.clone());
    store
        .change_street_scenarios(1, |s, base| {
            let mut wider = base.clone();
            wider.segments[0].width_mm += 500;
            wider.segments[1].width_mm -= 500;
            s.create("Wider", wider)
        })
        .unwrap();
    let city = store.open();
    let streets = street_keys(&store);
    let junction =
        city.view(0).nodes.iter().filter(|n| n.junction).find_map(|n| city.junction_key(n.uid).filter(|_| city.junction_editor(n.uid, 0).is_some())).unwrap();
    (city, streets, junction)
}

/// Keeps a presentation of `places` with a title, a presenter, a closing ask, After "Wider".
fn keep_presented(t: &TestPorts, places: &[&str]) {
    PresentationStore::new(t.ports.storage.clone())
        .change_in(Locale::En, |p| {
            p.set_title("Saint-Denis")?;
            p.set_presenter("Sam")?;
            p.set_closing("Adopt the design.")?;
            p.set_after(Some("Wider"))?;
            places.iter().try_for_each(|place| p.add_step(place))
        })
        .unwrap();
}

/// The area the composition root reads for the project of `ports`.
fn area_of(ports: &Ports) -> Area {
    let area = crate::project::context::area_of(&*ports.storage);
    CityStore::current(ports.storage.clone(), area).area().clone()
}

/// The panel as the composition root builds it: with its project's area and whether the project is a copy.
fn panel_vm(ports: Ports, i18n: Rc<I18n>, city: Rc<dyn Fn() -> Option<City>>) -> Rc<PanelVm> {
    let area = area_of(&ports);
    let copied = crate::copy_check(&ports);
    PanelVm::new(ports, i18n, city, area, copied)
}

/// The present page's view-model as the composition root builds it: with its project's area and the map's drawing.
fn present_vm(
    ports: Ports,
    i18n: Rc<I18n>,
    city: City,
    region: usize,
    projection: Projection,
    context: Option<Vec<Vec<[f64; 2]>>>,
    back: String,
) -> Rc<PresentVm> {
    let surroundings = Surroundings { back, area: area_of(&ports), plan: Rc::new(crate::map::vm::plan::MapPlan) };
    PresentVm::new(ports, i18n, city, region, projection, context, surroundings)
}

fn present(t: &TestPorts, city: City) -> Rc<PresentVm> {
    present_vm(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), city, 0, projection(), None, BACK.to_string())
}

/// A presentation of the first two streets and a junction, over the sample city.
fn presenting() -> (Rc<PresentVm>, TestPorts) {
    let t = test_ports_full();
    let (city, streets, junction) = presented_city(&t);
    keep_presented(&t, &[&streets[0], &streets[1], &junction]);
    (present(&t, city), t)
}

#[test]
fn start_asks_for_full_screen_and_shows_the_first_place() {
    let (vm, t) = presenting();
    assert_eq!((vm.at(), vm.started(), vm.shown()), (0, false, Shown::Title));
    assert_eq!((vm.heading().as_str(), vm.line().as_str()), ("Saint-Denis", "Sam"));
    assert!(t.screen.take().is_empty(), "not without a press");
    vm.start();
    assert_eq!(t.screen.take(), ["enter"]);
    assert_eq!((vm.at(), vm.started()), (1, true));
    assert_eq!(vm.shown(), Shown::Place { index: 0, uid: Place::Street(1) });
}

#[test]
fn going_past_the_end_stays_on_the_closing() {
    let (vm, t) = presenting();
    vm.start();
    for _ in 0..10 {
        vm.go(Go::Next);
    }
    assert_eq!((vm.at(), vm.shown()), (vm.count() - 1, Shown::Closing));
    assert_eq!((vm.heading().as_str(), vm.line().as_str()), ("Our request", "Adopt the design."));
    t.announcer.take();
    vm.go(Go::Next);
    assert!(t.announcer.take().is_empty(), "no move, nothing said");
    for _ in 0..10 {
        vm.go(Go::Previous);
    }
    assert_eq!((vm.at(), vm.shown()), (0, Shown::Title));
}

#[test]
fn home_and_end_reach_title_and_closing() {
    let (vm, _t) = presenting();
    vm.start();
    vm.go(Go::Last);
    assert_eq!(vm.shown(), Shown::Closing);
    vm.go(Go::First);
    assert_eq!(vm.shown(), Shown::Title);
}

#[test]
fn leaving_exits_full_screen_and_goes_back() {
    let (vm, t) = presenting();
    vm.start();
    t.screen.take();
    vm.go(Go::Leave);
    assert_eq!(t.screen.take(), ["exit"]);
    assert_eq!(t.navigator.take(), [BACK]);
}

/// A presentation opened from a share link has no page behind it that can be had with no network (CLM-128).
#[test]
fn leaving_with_nowhere_to_go_back_to_stays_at_the_title_and_says_why() {
    let (vm, t) = presenting();
    vm.start();
    t.screen.take();
    t.announcer.take();
    t.navigator.stuck.set(true);
    vm.go(Go::Leave);
    let why = "There is no connection, so the map cannot be opened. The presentation can be started again.";
    assert_eq!((vm.shown(), vm.started()), (Shown::Title, false));
    assert_eq!(t.screen.take(), ["exit"]);
    assert!(t.navigator.take().is_empty());
    assert_eq!(t.announcer.take().last().map(String::as_str), Some(why));
    let page = drawn_page(&vm);
    assert!(page.contains(why) && page.contains("id=\"present-start\""), "{page}");
    // started again, the title no longer says it
    vm.start();
    vm.go(Go::First);
    assert!(!drawn_page(&vm).contains(why));
}

#[test]
fn only_a_page_of_the_site_other_than_the_share_page_can_be_gone_back_to() {
    let from = |referrer: &str| crate::shared::ports::came_from_a_page(referrer, "https://cityloom.example");
    assert!(from("https://cityloom.example/map.html?project=p1") && from("https://cityloom.example/"));
    assert!(!from("https://cityloom.example/share.html?present=1") && !from("https://cityloom.example/share.html#cut"));
    assert!(!from("") && !from("https://mail.example/inbox") && !from("https://cityloom.example.org/map.html"));
}

#[test]
fn each_step_announces_its_title() {
    let (vm, t) = presenting();
    t.announcer.take();
    vm.start();
    let first = vm.heading();
    assert_eq!(t.announcer.take(), [first.clone()]);
    vm.go(Go::Next);
    assert_eq!(t.announcer.take(), [vm.heading()]);
    // the third step is the junction, which no street is named as
    vm.go(Go::Next);
    assert_ne!(vm.heading(), first);
    assert_eq!(t.announcer.take(), [vm.heading()]);
    vm.go(Go::Last);
    assert_eq!(t.announcer.take(), ["Our request"]);
}

#[test]
fn an_empty_presentation_has_two_steps() {
    let t = test_ports_full();
    let (city, _, _) = presented_city(&t);
    let vm = present(&t, city);
    assert_eq!(vm.count(), 2);
    assert_eq!(vm.heading(), "Presentation");
    vm.start();
    assert_eq!((vm.at(), vm.shown()), (1, Shown::Closing));
    assert!(vm.drawing().is_none() && vm.photos().is_empty());
}

#[test]
fn a_gone_place_is_not_a_step() {
    let t = test_ports_full();
    let (city, streets, _) = presented_city(&t);
    keep_presented(&t, &["w999~n1~n2", &streets[1]]);
    let vm = present(&t, city);
    assert_eq!(vm.count(), 3);
    vm.start();
    assert_eq!(vm.shown(), Shown::Place { index: 1, uid: Place::Street(2) });
}

#[test]
fn a_street_step_frames_its_box_and_after_draws_the_scenario() {
    let t = test_ports_full();
    let (city, streets, _) = presented_city(&t);
    keep_presented(&t, &[&streets[0]]);
    let lines = vec![vec![[-73.59, 45.52], [-73.58, 45.53]]];
    let vm = present_vm(
        t.ports.clone(),
        crate::shared::testing::i18n_for(Locale::En),
        CityStore::sample(t.ports.storage.clone()).open(),
        0,
        projection(),
        Some(lines.clone()),
        BACK.to_string(),
    );
    vm.start();
    let Some(Drawing::Street(drawing)) = vm.drawing().as_deref().cloned() else { panic!("a street step draws a street") };
    let maps = vm.city_maps();
    let (before, after) = (city.view(0), city.view_after(0, Some("Wider")));
    assert_eq!(maps.before.pieces, overlay::pieces(&before, &projection(), Design::Before));
    assert_eq!(maps.after.pieces, overlay::pieces(&after, &projection(), Design::After));
    assert_ne!(maps.after.pieces, overlay::pieces(&before, &projection(), Design::After), "the scenario is what differs");
    assert_eq!(maps.before.places, overlay::design_places(&before, &projection()));
    assert_eq!(maps.after.places, overlay::design_places(&after, &projection()));
    assert_eq!(maps.before.calming, overlay::calming(&before, &projection(), Design::Before));
    assert_eq!(maps.after.calming, overlay::calming(&after, &projection(), Design::After));
    assert_eq!((maps.before.context.clone(), maps.after.context.clone()), (overlay::context(&lines), overlay::context(&lines)));
    let boxed = overlay::place_boxes(&before, &projection()).into_iter().find(|(id, _)| id == "s-1").unwrap().1;
    assert_eq!(drawing.frame, boxed);
    assert_eq!(words(&vm, &vm.after_label()), "After · Wider");
}

#[test]
fn a_place_without_the_scenario_is_labelled_as_it_is_now() {
    let t = test_ports_full();
    let (city, streets, junction) = presented_city(&t);
    keep_presented(&t, &[&streets[1], &junction]);
    let vm = present(&t, city);
    vm.start();
    assert_eq!(words(&vm, &vm.after_label()), "After · the design as it is now");
    vm.go(Go::Next);
    assert_eq!(words(&vm, &vm.after_label()), "After · the design as it is now");
}

/// A figure as the view draws it.
fn drawn_svg(picture: &Picture) -> String {
    svg(&picture.figure, &picture.alt)
}

#[test]
fn a_junction_step_draws_two_figures() {
    let (vm, _t) = presenting();
    vm.start();
    vm.go(Go::Next);
    vm.go(Go::Next);
    assert!(matches!(vm.shown(), Shown::Place { index: 2, uid: Place::Junction(_) }));
    let Some(Drawing::Junction(drawing)) = vm.drawing().as_deref().cloned() else { panic!("a junction step draws figures") };
    for svg in [&drawing.before, &drawing.after].map(drawn_svg) {
        assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"), "{svg}");
        assert!(svg.contains("<polygon "), "{svg}");
        assert!(svg.contains("role=\"img\" aria-label=\""), "{svg}");
    }
}

#[test]
fn a_junction_steps_after_draws_its_scenario() {
    let t = test_ports_full();
    let store = CityStore::sample(t.ports.storage.clone());
    let city = store.open();
    let (node, junction) = city.view(0).nodes.iter().filter(|n| n.junction).find_map(|n| city.junction_key(n.uid).map(|k| (n.uid, k))).unwrap();
    store
        .change_junction_scenarios(node, |s, base| {
            let mut other = base.clone();
            other.control = 4; // a roundabout, which the figure draws
            s.create("Wider", other)
        })
        .unwrap();
    keep_presented(&t, &[&junction]);
    let vm = present(&t, store.open());
    vm.start();
    let Some(Drawing::Junction(drawing)) = vm.drawing().as_deref().cloned() else { panic!("a junction step draws figures") };
    assert_ne!(drawn_svg(&drawing.before), drawn_svg(&drawing.after));
    assert_eq!(words(&vm, &vm.after_label()), "After · Wider");
}

#[test]
fn the_counter_reads_3_of_7() {
    let t = test_ports_full();
    let (city, streets, _) = presented_city(&t);
    keep_presented(&t, &streets.iter().take(5).map(String::as_str).collect::<Vec<_>>());
    let vm = present(&t, city);
    vm.start();
    vm.go(Go::Next);
    assert_eq!(words(&vm, &vm.counter()), "3 / 7");
}

#[test]
fn next_on_the_unstarted_title_starts() {
    let (vm, t) = presenting();
    vm.go(Go::Previous);
    assert!(t.screen.take().is_empty() && !vm.started() && vm.at() == 0);
    vm.go(Go::Next);
    assert_eq!(t.screen.take(), ["enter"]);
    assert_eq!((vm.at(), vm.started()), (1, true));
}

#[test]
fn a_steps_photos_are_those_on_this_device_with_their_descriptions() {
    let t = test_ports_full();
    let (city, streets, _) = presented_city(&t);
    keep_presented(&t, &[&streets[0]]);
    PresentationStore::new(t.ports.storage.clone()).change_in(Locale::En, |p| ["p-here", "p-away"].iter().try_for_each(|id| p.add_photo(0, id))).unwrap();
    let photo = Photo { id: "p-here".into(), alt: "The corner today".into(), mime: "image/jpeg".into(), bytes: vec![1, 2, 3] };
    t.photos.put("first:p-here", photo.clone(), Box::new(|r| r.unwrap()));
    let vm = present(&t, city);
    assert!(vm.photos().is_empty(), "the title step has none");
    vm.start();
    assert_eq!(vm.photos().iter().map(|p| (**p).clone()).collect::<Vec<_>>(), [photo]);
}

#[test]
fn a_word_of_a_figure_is_placed_by_its_middle_as_shares_of_the_figure() {
    use cityloom_report::{Figure, Item, Rgb};
    let word = |at, text: &str| Item::Text { at, size: 10.0, color: Rgb(0, 0, 0), text: text.into() };
    let figure = Figure { width: 200.0, height: 100.0, items: vec![word((90.0, 53.0), "ab"), word((-30.0, 500.0), "out")], omitted: 0 };
    let labels = super::figure_svg::labels(&figure);
    let middle = 90.0 + crate::shared::flat::text_width("ab", 10.0) / 2.0;
    assert!((labels[0].left - middle / 2.0).abs() < 1e-3 && (labels[0].top - 50.0).abs() < 1e-3, "{labels:?}");
    assert_eq!((labels[1].left, labels[1].top), (0.0, 100.0), "never outside");
}

#[test]
fn a_map_s_words_join_their_list_with_the_language_s_own_marks() {
    let table = (0, 4_000, CalmingKind::Table, None);
    // a street with no stretch left to draw, only a raised element: no separator leads the list
    let seen = Seen { stretches: Vec::new(), raised: vec![table] };
    let (vm, _t) = presenting();
    let said = seen.said(&Said::new("presentation-closing-heading"), |said| vm.say(said));
    assert_eq!(vm.say(&said), "Our request, seen from above: raised table.");
}

#[test]
fn a_figure_is_written_without_its_words_and_its_label_escaped() {
    use cityloom_report::{Figure, Item, Rgb};
    let figure = Figure {
        width: 10.0,
        height: 5.0,
        items: vec![
            Item::Poly { pts: vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)], fill: Rgb(255, 0, 16), stroke: Some((Rgb(0, 0, 0), 0.5)) },
            Item::Line { pts: vec![(0.0, 0.0), (2.0, 3.0)], color: Rgb(1, 2, 3), width: 1.5 },
            Item::Text { at: (1.0, 2.0), size: 3.0, color: Rgb(0, 0, 0), text: "<script>\"&'".into() },
        ],
        omitted: 0,
    };
    assert_eq!(
        super::figure_svg::svg(&figure, "A \"<b>\" corner"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 5\" role=\"img\" aria-label=\"A &quot;&lt;b&gt;&quot; corner\">\
         <polygon points=\"0,0 1,0 1,1\" fill=\"#ff0010\" stroke=\"#000000\" stroke-width=\"0.5\"/>\
         <polyline points=\"0,0 2,3\" fill=\"none\" stroke=\"#010203\" stroke-width=\"1.5\"/></svg>",
        "no words: they would be a few pixels high on a stage"
    );
    let label = &super::figure_svg::labels(&figure)[0];
    assert_eq!(label.text, "<script>\"&'", "as it is: the view escapes it");
}

#[test]
fn a_place_step_says_its_own_words_else_the_places_name_in_the_documents_language() {
    let t = test_ports_full();
    let (city, streets, _) = presented_city(&t);
    keep_presented(&t, &[&streets[0], &streets[1]]);
    PresentationStore::new(t.ports.storage.clone())
        .change_in(Locale::En, |p| {
            p.set_after(Some("wIDER"))?;
            p.set_step_title(0, "The corner")?;
            p.set_step_line(0, "Make it safe.")
        })
        .unwrap();
    let name = city.place_name(&streets[1]).unwrap();
    let vm = present_vm(t.ports.clone(), crate::shared::testing::i18n_for(Locale::FrCa), city, 0, projection(), None, BACK.to_string());
    vm.start();
    assert_eq!((vm.heading().as_str(), vm.line().as_str()), ("The corner", "Make it safe."));
    assert_eq!(words(&vm, &vm.after_label()), "Après · Wider", "as the city spells it");
    vm.go(Go::Next);
    assert_eq!((vm.heading(), vm.line()), (words(&vm, &name), String::new()));
    assert_eq!(words(&vm, &vm.after_label()), "Après · l’aménagement actuel");
    vm.go(Go::Last);
    assert_eq!(vm.heading(), "Notre demande");
}

#[test]
fn next_on_the_title_after_the_start_only_moves() {
    let (vm, t) = presenting();
    vm.start();
    vm.go(Go::First);
    t.screen.take();
    vm.go(Go::Next);
    assert_eq!(vm.at(), 1);
    assert!(t.screen.take().is_empty());
}
// ---- the present page (CLM-126, C3) ----

fn drawn_page(vm: &Rc<PresentVm>) -> String {
    let vm = vm.clone();
    html(move || view! { <PresentView vm=vm.clone()/> }.into_any())
}

/// The opening tag of the element with `id`.
fn tag_of(page: &str, id: &str) -> String {
    let at = page.find(&format!("id=\"{id}\"")).unwrap_or_else(|| panic!("no #{id} in {page}"));
    let start = page[..at].rfind('<').unwrap();
    page[start..=at + page[at..].find('>').unwrap()].to_string()
}

/// The opening tag of the element that holds the two canvases.
fn maps_tag(page: &str) -> &str {
    let at = page.find("class=\"present-maps").expect("the canvases are always there");
    &page[at..at + page[at..].find('>').unwrap()]
}

/// The step that is the junction of `presenting`.
fn to_junction(vm: &PresentVm) {
    vm.start();
    vm.go(Go::Next);
    vm.go(Go::Next);
}

#[test]
fn the_title_step_offers_start_and_leave() {
    let (vm, _t) = presenting();
    let page = drawn_page(&vm);
    assert!(tag_of(&page, "present-start").starts_with("<button"), "{page}");
    assert!(page.contains("Start full screen") && page.contains("Saint-Denis") && page.contains("Sam"), "{page}");
    let leave = tag_of(&page, "present-leave");
    assert!(leave.starts_with("<button") && !leave.contains("hidden"), "{leave}");
    assert!(maps_tag(&page).contains("present-off"), "no map on the title");
}

#[test]
fn leave_is_always_there_whatever_became_of_full_screen() {
    let (vm, _t) = presenting();
    vm.start();
    // a refusal is never reported, and neither is the browser ending full screen: the button is there whatever
    assert!(drawn_page(&vm).contains("id=\"present-leave\""));
    vm.go(Go::Last);
    let page = drawn_page(&vm);
    assert!(tag_of(&page, "present-leave").starts_with("<button") && !page.contains("id=\"present-start\""), "{page}");
}

#[test]
fn a_street_step_has_two_labelled_canvases() {
    let (vm, _t) = presenting();
    vm.start();
    let page = drawn_page(&vm);
    for (canvas, label, words) in [("present-before", "present-before-label", "Before"), ("present-after", "present-after-label", "After · Wider")] {
        assert!(tag_of(&page, canvas).contains(&format!("aria-labelledby=\"{label}\"")), "{page}");
        let at = page.find(&format!("id=\"{label}\"")).unwrap();
        assert!(page[at..at + page[at..].find("</figcaption>").unwrap()].contains(words), "{page}");
    }
    assert!(!maps_tag(&page).contains("present-off"), "{page}");
}

#[test]
fn a_junction_step_has_two_figures() {
    let (vm, _t) = presenting();
    to_junction(&vm);
    let page = drawn_page(&vm);
    assert_eq!(count(&page, "role=\"img\""), 2, "{page}");
    // each arm's name is written over its end, not drawn in the figure
    assert_eq!(count(&page, "<text"), 0, "{page}");
    let Some(Drawing::Junction(figures)) = vm.drawing().as_deref().cloned() else { panic!("a junction step") };
    for picture in [&figures.before, &figures.after] {
        let names = labels(&picture.figure);
        assert_eq!(names.len(), 4, "{names:?}");
        for (at, label) in names.iter().enumerate() {
            assert!((0.0..=100.0).contains(&label.left) && (0.0..=100.0).contains(&label.top), "{label:?}");
            assert!(names[..at].iter().all(|o| (o.left, o.top) != (label.left, label.top)), "one place each");
            // centred on its place, and moved in only by what would stick out of the picture
            let style = format!(
                "left: {l:.2}%; top: {t:.2}%; transform: translate(clamp(-{l:.2}cqw, -50%, {r:.2}cqw - 100%), clamp(-{t:.2}cqh, -50%, {b:.2}cqh - 100%))",
                l = label.left,
                t = label.top,
                r = 100.0 - label.left,
                b = 100.0 - label.top
            );
            assert!(page.contains(&style) && page.contains(&format!(">{}</span>", label.text)), "{style}: {page}");
        }
        assert!(page.contains(&format!("--ratio: {}", picture.figure.width / picture.figure.height)), "{page}");
    }
    assert_eq!(count(&page, "class=\"present-label\""), 8, "{page}");
    assert!(maps_tag(&page).contains("present-off"), "{page}");
}

#[test]
fn photos_have_their_alt_text() {
    let t = test_ports_full();
    let (city, streets, _) = presented_city(&t);
    keep_presented(&t, &[&streets[0]]);
    PresentationStore::new(t.ports.storage.clone()).change_in(Locale::En, |p| p.add_photo(0, "p-here")).unwrap();
    t.photos.put("first:p-here", photo("p-here"), Box::new(|r| r.unwrap()));
    let vm = present(&t, city);
    vm.start();
    let page = drawn_page(&vm);
    assert!(page.contains(&format!("alt=\"{}\"", photo("p-here").alt)), "{page}");
}

#[test]
fn a_photo_that_arrives_late_is_drawn_and_redraws_no_canvas() {
    let mut t = test_ports_full();
    let late = Rc::new(LateReads::default());
    t.ports.photos = late.clone();
    let (city, streets, _) = presented_city(&t);
    keep_presented(&t, &[&streets[0]]);
    PresentationStore::new(t.ports.storage.clone()).change_in(Locale::En, |p| p.add_photo(0, "p-late")).unwrap();
    late.kept.put("first:p-late", photo("p-late"), Box::new(|r| r.unwrap()));
    let vm = present(&t, city);
    let maps = canvases(&vm);
    vm.start();
    let (drawing, sent) = (vm.drawing().unwrap(), maps.before.pieces_sent());
    let owner = Owner::new();
    owner.set();
    let shown = {
        let vm = StoredValue::new_local(vm.clone());
        Memo::new(move |_| vm.with_value(|v| v.photos().len()))
    };
    assert_eq!(shown.get_untracked(), 0);
    assert!(!drawn_page(&vm).contains("<img"));
    owner.set();
    late.answer(0);
    assert_eq!(shown.get_untracked(), 1, "the images follow the store's answer");
    assert!(drawn_page(&vm).contains("<img"));
    assert!(Rc::ptr_eq(&drawing, &vm.drawing().unwrap()), "drawn once for a step");
    assert_eq!(maps.before.pieces_sent(), sent);
}

#[test]
fn the_step_title_is_a_heading_and_the_counter_shows() {
    let (vm, _t) = presenting();
    vm.start();
    let page = drawn_page(&vm);
    let heading = tag_of(&page, "present-heading");
    assert!(heading.starts_with("<h1") && !heading.contains("tabindex"), "{heading}");
    // a focus that would be lost goes to the stage, which has no name: the live region alone says the title
    let stage = tag_of(&page, "present-stage");
    assert!(stage.contains("tabindex=\"-1\"") && !stage.contains("aria-label"), "{stage}");
    let css = include_str!("../../../../web/present.css");
    assert!(css.contains("#present-stage:focus {\n  outline: none;\n}"));
    assert!(page.contains(&vm.heading()) && page.contains("2 / 5"), "{page}");
}

#[test]
fn a_place_that_cannot_be_drawn_says_so() {
    let (vm, _t) = presenting();
    vm.start();
    let shown = drawn_page(&vm);
    assert!(!shown.contains("This place cannot be drawn."), "{shown}");
    vm.lose_drawing(1);
    let page = drawn_page(&vm);
    assert!(page.contains("This place cannot be drawn.") && maps_tag(&page).contains("present-off"), "{page}");
}

#[test]
fn a_presentation_whose_places_are_all_gone_says_so_on_its_title() {
    let t = test_ports_full();
    let (city, _, _) = presented_city(&t);
    keep_presented(&t, &["w999~n1~n2"]);
    let vm = present(&t, city);
    assert!(drawn_page(&vm).contains("None of the places of this presentation can be shown here."));
    let (vm, _t) = presenting();
    assert!(!drawn_page(&vm).contains("None of the places"));
}

#[test]
fn previous_and_next_are_buttons_that_say_where_the_ends_are() {
    let (vm, _t) = presenting();
    let tags = |vm: &Rc<PresentVm>| {
        let page = drawn_page(vm);
        assert!(page.contains("Previous") && page.contains("Next"), "{page}");
        ["present-previous", "present-next"].map(|id| tag_of(&page, id))
    };
    let held = |tag: &str| tag.contains("aria-disabled=\"true\"");
    let [previous, next] = tags(&vm);
    for tag in [&previous, &next] {
        assert!(tag.starts_with("<button type=\"button\"") && tag.contains("class=\"btn btn--quiet\""), "{tag}");
        assert!(!tag.contains(" disabled"), "it keeps the focus at an end: {tag}");
    }
    assert!(held(&previous) && !held(&next), "{previous} {next}");
    vm.start();
    let [previous, next] = tags(&vm);
    assert!(!held(&previous) && !held(&next), "{previous} {next}");
    vm.go(Go::Last);
    let [previous, next] = tags(&vm);
    assert!(!held(&previous) && held(&next), "{previous} {next}");
}

#[test]
fn a_presentation_that_cannot_be_read_is_explained_on_its_title_and_closing() {
    for (kept, words) in [
        ("not json", "The presentation kept here could not be read."),
        (r#"{"version":2}"#, "This presentation was made by a newer version of CityLoom and cannot be presented by this one."),
    ] {
        let t = test_ports_full();
        let (city, _, _) = presented_city(&t);
        t.ports.storage.remember(PRESENTATION_KEY, kept);
        let vm = present(&t, city);
        assert!(drawn_page(&vm).contains(words), "{kept}: the title");
        vm.go(Go::Last);
        assert!(matches!(vm.shown(), Shown::Closing));
        assert!(drawn_page(&vm).contains(words), "{kept}: the closing");
    }
    let (vm, _t) = presenting();
    for page in [drawn_page(&vm), {
        vm.go(Go::Last);
        drawn_page(&vm)
    }] {
        assert!(!page.contains("could not be read") && !page.contains("newer version"), "{page}");
    }
}

/// What the two maps of the first step are said to draw, for a presentation of street 1 whose After is the sample
/// street with `change` made to it.
fn map_words(locale: Locale, change: impl FnOnce(&mut cityloom_streetsmodel::street::Street)) -> [String; 2] {
    let t = test_ports_full();
    let store = CityStore::sample(t.ports.storage.clone());
    store
        .change_street_scenarios(1, |s, base| {
            let mut changed = base.clone();
            change(&mut changed);
            s.create("Wider", changed)
        })
        .unwrap();
    keep_presented(&t, &[&street_keys(&store)[0]]);
    let vm = present_vm(t.ports.clone(), crate::shared::testing::i18n_for(locale), store.open(), 0, projection(), None, BACK.to_string());
    vm.start();
    let Some(Drawing::Street(street)) = vm.drawing().as_deref().cloned() else { panic!("a street step") };
    street.alts.expect("the street opens")
}

fn kind_at(id: &str) -> usize {
    crate::shared::catalogue::KINDS.iter().position(|k| k.id == id).unwrap()
}

#[test]
fn a_street_map_is_described_from_above_piece_by_piece_in_order() {
    let [before, after] = map_words(Locale::En, |s| s.segments[1].kind = kind_at("bike"));
    assert!(before.starts_with("Sample Avenue 2, seen from above: sidewalk "), "{before}");
    assert!(before.ends_with(" m.") && !before.contains("2.5D") && !before.contains("bike"), "{before}");
    assert!(after.contains("bike lane "), "{after}");
    // as many pieces, one of another kind: the two must not read the same
    assert_eq!(before.matches(", ").count(), after.matches(", ").count(), "{before} {after}");
    assert_ne!(before, after);
}

#[test]
fn a_street_map_that_changes_nothing_says_so() {
    assert_eq!(map_words(Locale::En, |_| {})[1], "Drawn the same as Before.");
    let [before, after] = map_words(Locale::FrCa, |_| {});
    assert!(before.contains(", en vue de dessus\u{a0}: "), "{before}");
    assert_eq!(after, "Dessin identique à celui d’avant.");
}

#[test]
fn a_street_map_names_a_raised_element_and_a_stretch_of_its_own() {
    use cityloom_streetsmodel::street::{Calming, CalmingKind, Zone};
    let [before, after] = map_words(Locale::En, |s| s.calming.push(Calming { from_mm: 5_000, length_mm: 6_000, kind: CalmingKind::Table, first: None }));
    assert!(after.ends_with(", raised table.") && !before.contains("raised"), "{before} {after}");
    // a change past the first stretch counts too
    let [_, after] = map_words(Locale::En, |s| {
        let mut own = s.segments.clone();
        own[1].kind = kind_at("bike");
        s.zones = vec![
            Zone { from_mm: 0, segments: None, name: None, speed: Default::default() },
            Zone { from_mm: 20_000, segments: Some(own), name: None, speed: Default::default() },
        ];
        s.length_mm = Some(40_000);
    });
    assert!(after.contains("; ") && after.contains("bike lane "), "{after}");
}

#[test]
fn each_street_map_carries_its_words() {
    let (vm, _t) = presenting();
    vm.start();
    let Some(Drawing::Street(street)) = vm.drawing().as_deref().cloned() else { panic!("a street step") };
    let page = drawn_page(&vm);
    for (canvas, words) in ["present-before", "present-after"].iter().zip(street.alts.expect("the street opens")) {
        let id = format!("{canvas}-alt");
        assert!(tag_of(&page, canvas).contains(&format!("aria-describedby=\"{id}\"")), "{page}");
        let tag = tag_of(&page, &id);
        assert!(tag.starts_with("<p ") && tag.contains("class=\"sr-only\""), "{tag}");
        let at = page.find(&tag).unwrap() + tag.len();
        assert!(page[at..at + page[at..].find("</p>").unwrap()].contains(&words), "{page}");
    }
}

/// The two canvases of a page, as fakes, with the size each says it has.
struct Canvases {
    before: Rc<FakeMapper>,
    after: Rc<FakeMapper>,
    size: Rc<std::cell::Cell<[f64; 2]>>,
}

fn canvases(vm: &Rc<PresentVm>) -> Canvases {
    let (before, after) = (Rc::new(FakeMapper::default()), Rc::new(FakeMapper::default()));
    let size = Rc::new(std::cell::Cell::new([600.0, 400.0]));
    let port = |mapper: &Rc<FakeMapper>| {
        let size = size.clone();
        CanvasPort { mapper: mapper.clone(), size: Box::new(move || size.get()) }
    };
    vm.mount_canvases(port(&before), port(&after));
    Canvases { before, after, size }
}

fn fitted(calls: &[MapCall]) -> Vec<[f64; 4]> {
    calls.iter().filter_map(|call| if let MapCall::Fit { bounds, .. } = call { Some(*bounds) } else { None }).collect()
}

#[test]
fn each_street_step_is_sent_to_its_canvases_once() {
    let (vm, _t) = presenting();
    // the city's streets are the same on every step: sent as the canvases come, not as a step is up
    let maps = canvases(&vm);
    let city = vm.city_maps();
    for (map, data) in [(&maps.before, &city.before), (&maps.after, &city.after)] {
        let calls = map.take();
        assert!(calls.iter().any(|c| matches!(c, MapCall::Context { data: sent, .. } if *sent == data.context)), "{calls:?}");
        assert!(calls.iter().any(|c| matches!(c, MapCall::Places { data: sent, .. } if *sent == data.places)), "{calls:?}");
        assert_eq!((map.pieces().1, map.calming().1), (data.pieces.clone(), data.calming.clone()));
        assert!(fitted(&calls).is_empty(), "nothing to frame on the title");
    }
    let framed = |vm: &PresentVm| {
        let Some(Drawing::Street(street)) = vm.drawing().as_deref().cloned() else { panic!("a street step") };
        street.framed([600.0 - 2.0 * FRAME_PAD, 400.0 - 2.0 * FRAME_PAD])
    };
    let only_fitted = |vm: &PresentVm| {
        for map in [&maps.before, &maps.after] {
            let calls = map.take();
            assert_eq!((calls.len(), fitted(&calls)), (1, vec![framed(vm)]), "{calls:?}");
            assert_eq!((map.pieces_sent(), map.calming_sent()), (1, 1));
        }
    };
    vm.start();
    only_fitted(&vm);
    vm.go(Go::Next);
    only_fitted(&vm);
    vm.go(Go::Previous);
    only_fitted(&vm);
    vm.go(Go::Last);
    assert!(maps.before.take().is_empty(), "the closing is no map's");
}

#[test]
fn the_maps_show_the_design_and_none_of_the_editor_s_marks() {
    let t = test_ports_full();
    let store = CityStore::sample(t.ports.storage.clone());
    store
        .change_street_scenarios(1, |s, base| {
            let mut narrow = base.clone();
            // every piece far under what any check asks of it
            narrow.segments.iter_mut().for_each(|piece| piece.width_mm = 500);
            s.create("Wider", narrow)
        })
        .unwrap();
    let city = store.open();
    // the city's own maps mark it: it fails a check and is edited
    let after = city.view_after(0, Some("Wider"));
    assert!(after.edges.iter().any(|e| !e.ok && e.edited), "the scenario is one the editor marks");
    assert!(overlay::places(&after, &projection(), &Default::default()).contains("\"bad\""));
    let junction = city.view(0).nodes.iter().filter(|n| n.junction).find_map(|n| city.junction_key(n.uid)).unwrap();
    keep_presented(&t, &[&street_keys(&store)[0], &junction]);
    let vm = present(&t, store.open());
    let maps = canvases(&vm);
    vm.start();
    for map in [&maps.before, &maps.after] {
        let calls = map.take();
        let sent = calls.iter().find_map(|c| if let MapCall::Places { data, .. } = c { Some(data) } else { None }).expect("the places");
        let sent: serde_json::Value = serde_json::from_str(sent).unwrap();
        let features = sent["features"].as_array().unwrap();
        assert!(features.iter().any(|f| f["geometry"]["type"] == "LineString"), "the streets are there, in their plain fill");
        for feature in features {
            let properties = &feature["properties"];
            assert_eq!(properties["status"], "ok", "no check or edited mark: {properties}");
            assert_ne!(properties["conflict"], true, "{properties}");
            assert!(properties.get("radius_m").is_none(), "no junction marker: {properties}");
        }
    }
}

#[test]
fn a_presentation_with_no_street_sends_the_maps_nothing() {
    let t = test_ports_full();
    let (city, _, junction) = presented_city(&t);
    keep_presented(&t, &[&junction]);
    let vm = present(&t, city);
    let maps = canvases(&vm);
    vm.start();
    assert!(maps.before.take().is_empty());
    assert_eq!(maps.after.pieces_sent(), 0);
}

#[test]
fn canvases_that_come_after_the_start_draw_the_step_that_is_up() {
    let (vm, _t) = presenting();
    vm.start();
    let maps = canvases(&vm);
    assert_eq!(fitted(&maps.after.take()).len(), 1);
}

#[test]
fn a_canvas_that_changes_size_is_fitted_again_and_no_other_move_fits_it() {
    let (vm, _t) = presenting();
    let maps = canvases(&vm);
    vm.start();
    maps.before.take();
    maps.after.take();
    maps.before.say(MapEvent::Zoom { zoom: 17.5 });
    assert!(maps.before.take().is_empty(), "same size");
    // full screen: each canvas says so for itself
    maps.size.set([900.0, 600.0]);
    maps.before.say(MapEvent::Zoom { zoom: 17.5 });
    assert_eq!(fitted(&maps.before.take()).len(), 1);
    assert!(maps.after.take().is_empty());
    maps.after.say(MapEvent::Zoom { zoom: 17.5 });
    assert_eq!(fitted(&maps.after.take()).len(), 1);
}

#[test]
fn a_long_street_is_framed_no_farther_than_its_pieces_show_and_a_short_one_as_it_is() {
    let frame = |bounds| StepDrawing { frame: bounds, alts: None };
    let size = [600.0, 400.0];
    let short = [-73.5980, 45.5260, -73.5975, 45.5262];
    assert_eq!(frame(short).framed(size), short);
    let [w, s, e, n] = frame([-73.62, 45.52, -73.58, 45.53]).framed(size);
    // the width 600 px show just above zoom 17
    let widest = 600.0 / (512.0 * 2f64.powf(STEP_MIN_ZOOM + 0.01)) * 360.0;
    assert!((e - w - widest).abs() < 1e-9, "{w} {e}");
    assert!((e + w) / 2.0 + 73.60 < 1e-9 && s > 45.52 && n < 45.53, "about its middle: {w} {s} {e} {n}");
}

#[test]
fn without_webgl_a_street_step_shows_its_figures_and_says_why() {
    let (vm, _t) = presenting();
    let maps = canvases(&vm);
    vm.start();
    assert!(!vm.no_webgl());
    maps.before.say(MapEvent::Failed);
    assert!(vm.no_webgl());
    let page = drawn_page(&vm);
    assert!(maps_tag(&page).contains("present-off") && page.contains("cannot draw the map"), "{page}");
    assert_eq!(count(&page, "role=\"img\""), 2, "{page}");
}

#[test]
fn a_street_s_figures_are_today_s_and_the_scenario_s() {
    let (vm, _t) = presenting();
    assert!(vm.street_figures().is_none(), "none on the title");
    vm.start();
    let figures = vm.street_figures().unwrap();
    assert!(drawn_svg(&figures.before).starts_with("<svg ") && drawn_svg(&figures.after).contains("<polygon "));
    assert_ne!(drawn_svg(&figures.before), drawn_svg(&figures.after), "Wider");
    assert!(Rc::ptr_eq(&figures, &vm.street_figures().unwrap()));
    to_junction(&vm);
    vm.go(Go::Last);
    assert!(vm.street_figures().is_none());
}

#[test]
fn the_page_takes_the_presentation_s_language_else_the_person_s() {
    let t = test_ports_full();
    t.storage.remember(crate::shared::i18n::LANG_KEY, "fr-CA");
    assert_eq!(page_language(&t.ports), Locale::FrCa);
    PresentationStore::new(t.ports.storage.clone()).change_in(Locale::En, |p| p.set_title("x")).unwrap();
    assert_eq!(page_language(&t.ports), Locale::En);
}

#[test]
fn a_french_presentation_is_drawn_in_french() {
    let t = test_ports_full();
    let (city, _, _) = presented_city(&t);
    let vm = present_vm(t.ports.clone(), crate::shared::testing::i18n_for(Locale::FrCa), city, 0, projection(), None, BACK.to_string());
    let page = drawn_page(&vm);
    assert!(page.contains("Démarrer en plein écran") && page.contains("Quitter"), "{page}");
    assert!(page.contains("Précédent") && page.contains("Suivant"), "{page}");
}

#[test]
fn the_panel_links_to_the_present_page() {
    let t = test_ports_full();
    let storage = Rc::new(ScopedStorage::new(t.storage.clone(), "p1").only_to_read());
    let ports = crate::shared::ports::Ports { storage, ..t.ports.clone() };
    let vm = panel_vm(ports, crate::shared::testing::i18n_for(Locale::En), Rc::new(|| None));
    vm.shown();
    let page = html(move || view! { <PresentationView vm=vm.clone()/> }.into_any());
    let link = tag_of(&page, "presentation-present");
    assert!(link.starts_with("<a ") && link.contains("href=\"present.html?project=p1&amp;view=1\""), "{link}");
}

#[test]
fn the_present_page_s_markup() {
    let html = include_str!("../../../../web/present.html");
    assert!(html.contains(r#"<html lang="en" data-brand="cityloom" data-theme="light">"#), "light whatever the app's theme");
    assert!(html.contains(r#"<main id="stage" class="present"></main>"#));
    assert!(html.contains(r#"<output id="live" class="sr-only" aria-live="polite"></output>"#));
    assert!(!html.contains("site-header") && !html.contains("site-foot") && !html.contains("cityloom-theme"));
    assert!(html.contains("vendor/maplibre-gl.css") && html.contains(r#"src="v/{{build}}/present.js""#));
    let script = include_str!("../../../../web/present.js");
    assert_eq!(count(script, "{ interactive: false }"), 1, "both canvases are still");
}

#[test]
fn the_present_stylesheet_sizes_type_by_the_stage_and_animates_nothing() {
    let css = include_str!("../../../../web/present.css");
    assert!(css.contains("width: min(100vw, 177.78vh);") && css.contains("--stage-h: min(56.25vw, 100vh);"));
    for share in ["0.055", "0.036", "0.026"] {
        assert!(css.contains(&format!("font-size: calc(var(--stage-h) * {share});")), "{share}");
    }
    for line in css.lines().map(str::trim) {
        assert!(!line.starts_with("@keyframes"), "{line}");
        if line.starts_with("transition") || line.starts_with("animation") {
            assert!(line.ends_with(": none !important;"), "{line}");
        }
    }
}

#[test]
fn the_map_adapter_keeps_a_still_canvas_still_and_attributed() {
    let js = include_str!("../../../../web/mapcanvas.js");
    assert!(js.contains("export async function createMapCanvas(container, { interactive = true } = {})"));
    assert!(js.contains("      interactive,\n") && js.contains("compact: interactive,") && js.contains("duration: interactive ? ms(300) : 0"));
    assert!(js.contains("OpenStreetMap contributors"));
}

fn texts(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

#[test]
fn the_list_holds_the_page_its_code_glyphs_index_and_tiles() {
    let tiles = texts(&["data/metro-toronto/3_4.json", "data/metro-toronto/3_5.json"]);
    let list = files_to_keep("abc123", "data/metro-toronto", &tiles, &["0-255", "256-511"]);
    let mut wanted = texts(&["present.html", "boot.js"]);
    wanted.extend(PRESENT_ASSETS.iter().map(|asset| format!("v/abc123/{asset}")));
    wanted.extend(texts(&[
        "glyphs/Noto Sans Regular/0-255.pbf",
        "glyphs/Noto Sans Bold/0-255.pbf",
        "glyphs/Noto Sans Regular/256-511.pbf",
        "glyphs/Noto Sans Bold/256-511.pbf",
        "data/metro-toronto/index.json",
        "data/metro-toronto/3_4.json",
        "data/metro-toronto/3_5.json",
    ]));
    assert_eq!(list, wanted);
}

/// What follows each `opening` in `text`, up to `closing`.
fn quoted<'a>(text: &'a str, opening: &str, closing: char) -> impl Iterator<Item = &'a str> {
    text.split(opening).skip(1).filter_map(move |rest| rest.split_once(closing)).map(|(name, _)| name)
}

/// The relative imports of `script`: every literal that starts `./` in any kind of quotes, so a static import, a
/// side-effect one and a dynamic one. A computed path, or one that climbs (`../`), is not seen.
fn relative_imports(script: &str) -> impl Iterator<Item = &str> {
    ['"', '\'', '`'].into_iter().flat_map(move |quote| {
        // the quote and `./` before each literal
        let starts = script.match_indices("./").filter(move |(at, _)| script[..*at].ends_with(quote));
        starts.filter_map(move |(at, _)| script[at + 2..].split_once(quote)).map(|(name, _)| name)
    })
}

/// Every file `scripts` import, as paths from `web/`, and every file those import in turn: each `.js` outside `vendor/`
/// and `pkg/`, which are built, is read with `read`.
fn imported(scripts: Vec<String>, read: impl Fn(&str) -> String) -> std::collections::BTreeSet<String> {
    let mut found = std::collections::BTreeSet::new();
    let mut next = scripts;
    while let Some(script) = next.pop() {
        if !found.insert(script.clone()) || !script.ends_with(".js") || script.starts_with("vendor/") || script.starts_with("pkg/") {
            continue;
        }
        let folder = script.rsplit_once('/').map(|(folder, _)| format!("{folder}/")).unwrap_or_default();
        next.extend(relative_imports(&read(&script)).map(|name| format!("{folder}{name}")));
    }
    found
}

/// What the present page loads under `/v/<build>/`, as its sources name it:
/// - every `v/{{build}}/…"` of `present.html`;
/// - what each of those scripts imports, and so on (`imported`);
/// - every `url('./…')` of the listed stylesheets that are in the repository;
/// - every MapLibre file `scripts/build.sh` copies into `web/vendor`: MapLibre finds its worker beside itself, which
///   no source of ours names. (`vendor/` and `pkg/` are built, so their own contents are not read here.)
fn present_page_references() -> std::collections::BTreeSet<String> {
    let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web");
    let read = |file: &str| std::fs::read_to_string(web.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let page = quoted(include_str!("../../../../web/present.html"), "v/{{build}}/", '"').map(String::from).collect();
    let mut found = imported(page, read);
    for sheet in PRESENT_ASSETS.iter().filter(|asset| asset.ends_with(".css") && !asset.starts_with("vendor/")) {
        let folder = sheet.rsplit_once('/').map(|(folder, _)| format!("{folder}/")).unwrap_or_default();
        found.extend(quoted(&read(sheet), "url('./", '\'').map(|name| format!("{folder}{name}")));
    }
    let build = include_str!("../../../../scripts/build.sh");
    found.extend(build.split_whitespace().filter_map(|word| word.strip_prefix("node_modules/maplibre-gl/dist/")).map(|name| format!("vendor/{name}")));
    found
}

#[test]
fn a_module_only_another_module_imports_is_found() {
    let read = |file: &str| {
        match file {
            "present.js" => r#"const [a, b] = await Promise.all([import("./pkg/glue.js"), import("./mapcanvas.js")]);"#,
            "mapcanvas.js" => "import { x } from './lib/only.js';\nimport(`./late.js`);",
            "lib/only.js" => r#"import "./deeper.js";"#,
            "late.js" | "lib/deeper.js" => "",
            other => panic!("{other} is built or is no script: it is not read"),
        }
        .to_string()
    };
    let found = imported(vec!["present.js".to_string()], read);
    let wanted = ["late.js", "lib/deeper.js", "lib/only.js", "mapcanvas.js", "pkg/glue.js", "present.js"];
    assert_eq!(found.iter().map(String::as_str).collect::<Vec<_>>(), wanted);
}

#[test]
fn every_present_page_reference_is_listed() {
    let listed: std::collections::BTreeSet<String> = PRESENT_ASSETS.iter().map(|asset| asset.to_string()).collect();
    assert_eq!(listed, present_page_references());
    assert_eq!(listed.len(), PRESENT_ASSETS.len(), "each file is listed once");
}

/// A copy of `build` holding `files`, kept at 14:05 UTC on the first day of 1970.
fn copy(build: &str, files: &[String]) -> Kept {
    Kept { build: build.to_string(), files: files.to_vec(), at: 50_700_000 }
}

#[test]
fn ready_only_with_every_file_of_this_build() {
    let wanted = texts(&["present.html", "v/abc/present.js", "data/metro/index.json"]);
    let ready = |kept: &[Kept]| readiness("abc", kept, &wanted);
    let at = Readiness::Ready { at: "1970-01-01T14:05:00.000Z".to_string() };
    let mut more = wanted.clone();
    more.push("data/metro/1_1.json".to_string());
    assert_eq!(ready(&[copy("abc", &wanted)]), at);
    assert_eq!(ready(&[copy("abc", &more)]), at);
    assert_eq!(ready(&[copy("abc", &wanted[..2])]), Readiness::NotReady);
    assert_eq!(ready(&[copy("abc", &[])]), Readiness::NotReady);
    assert_eq!(ready(&[]), Readiness::NotReady);
    // an older copy that stayed beside this build's one does not change it
    assert_eq!(ready(&[copy("old", &wanted), copy("abc", &wanted)]), at);
}

#[test]
fn an_older_build_is_out_of_date() {
    let wanted = texts(&["present.html", "v/new/present.js"]);
    let kept = texts(&["present.html", "v/old/present.js"]);
    assert_eq!(readiness("new", &[copy("old", &kept)], &wanted), Readiness::NotReady, "it holds no road data of this area");
    let with_data = texts(&["present.html", "v/new/present.js", "data/metro/0_0.json"]);
    assert_eq!(readiness("new", &[copy("old", &kept)], &with_data), Readiness::NotReady);
    assert_eq!(readiness("new", &[copy("old", &texts(&["data/metro/0_0.json"]))], &with_data), Readiness::OutOfDate);
    // whatever it holds: an older build's page runs none of this build's files
    assert_eq!(readiness("new", &[copy("old", &with_data)], &with_data), Readiness::OutOfDate);
    // another project's copy of this build does not make this area's older one ready
    assert_eq!(readiness("new", &[copy("new", &kept), copy("old", &with_data)], &with_data), Readiness::OutOfDate);
}

#[test]
fn the_present_maps_write_no_text_so_need_no_glyphs() {
    let (vm, _t) = presenting();
    let maps = canvases(&vm);
    vm.start();
    for map in [&maps.before, &maps.after] {
        let mut sent: Vec<String> = map
            .take()
            .into_iter()
            .filter_map(|call| match call {
                MapCall::Places { layers, .. } | MapCall::Context { layers, .. } => Some(layers),
                _ => None,
            })
            .collect();
        sent.extend([map.pieces().0, map.calming().0, map.curbside().0, map.stops().0].into_iter().filter(|layers| !layers.is_empty()));
        assert!(!sent.is_empty());
        for layers in sent {
            let layers: Vec<serde_json::Value> = serde_json::from_str(&layers).unwrap();
            assert!(layers.iter().all(|layer| layer["type"] != "symbol"), "{layers:?}");
        }
    }
}

#[test]
fn a_kept_address_is_compared_as_a_path_of_the_site() {
    let kept = texts(&["https://cityloom.example/glyphs/Noto%20Sans%20Regular/0-255.pbf"]);
    assert!(holds(&kept, &texts(&["glyphs/Noto Sans Regular/0-255.pbf"])));
}

const BUILD: &str = "b2";

/// The index of the Montréal tiles naming the one that holds the sample city's area, and another far from it.
fn offline_index() -> Vec<u8> {
    let area = crate::shared::area::default_area();
    let (x, y) = (((area.lon + 74.40) / 0.0257).floor() as i64, ((area.lat - 45.20) / 0.018).floor() as i64);
    let mut names = Vec::new();
    for x in x - 1..=x + 1 {
        names.extend((y - 1..=y + 1).map(|y| format!("{x}_{y}")));
    }
    names.push("0_0".to_string());
    json!({ "lon0": -74.40, "lat0": 45.20, "dlon": 0.0257, "dlat": 0.018, "tiles": names }).to_string().into_bytes()
}

/// The tiles of `offline_index` the sample city's area touches.
fn offline_tiles() -> Vec<String> {
    let area = crate::shared::area::default_area();
    crate::shared::tiles::Index::parse(&offline_index(), "data/metro").unwrap().tiles_touching(area.bounds())
}

fn offline_wanted() -> Vec<String> {
    files_to_keep(BUILD, "data/metro", &offline_tiles(), &[])
}

/// Ports of a page of build `BUILD`, with the fetcher that answers for the tile index.
fn offline_ports() -> (TestPorts, Rc<FakeFetcher>) {
    let mut t = test_ports_full();
    *t.page.build.borrow_mut() = BUILD.to_string();
    let fetcher = Rc::new(FakeFetcher::default());
    t.ports.fetcher = fetcher.clone();
    // 2026-11-12T15:04:00Z
    t.offline.set_now(1_794_495_840_000);
    (t, fetcher)
}

fn kept_by(build: &str, files: &[String]) -> Kept {
    Kept { build: build.to_string(), files: files.iter().map(|file| format!("https://cityloom.example/{file}")).collect(), at: 1_794_495_840_000 }
}

/// Answers every fetch still out with the index.
fn answer_index(fetcher: &FakeFetcher) {
    while let Some((url, _)) = fetcher.asked().first() {
        assert_eq!(url, "data/metro/index.json");
        fetcher.answer(Ok(offline_index()));
    }
}

fn offline_panel(t: &TestPorts) -> Rc<PanelVm> {
    let store = CityStore::sample(t.ports.storage.clone());
    panel_vm(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), Rc::new(move || Some(store.open())))
}

#[test]
fn make_ready_keeps_this_builds_files_and_says_ready() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    vm.shown();
    assert_eq!(vm.readiness(), Readiness::NotReady);
    vm.make_ready();
    assert!(vm.offline().making() && t.offline.asked().is_empty(), "nothing is kept before the tiles are known");
    assert_eq!(vm.offline().status_text(), "Making it ready…");
    answer_index(&fetcher);
    assert!(!offline_tiles().is_empty());
    assert_eq!(t.offline.asked(), [(BUILD.to_string(), offline_wanted())]);
    vm.make_ready();
    assert_eq!(t.offline.asked().len(), 1, "one keep at a time");
    t.offline.answer_keep(Ok(()));
    assert_eq!(vm.readiness(), Readiness::Ready { at: "2026-11-12T15:04:00.000Z".to_string() });
    assert!(!vm.offline().making() && !vm.offline().failed());
    assert_eq!(vm.offline().status_text(), "Ready to run offline (as of November 12, 2026, 15:04 UTC)");
    assert!(t.announcer.take().is_empty(), "the line announces itself");
}

#[test]
fn a_failed_keep_says_so_and_stays_not_ready() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    vm.shown();
    vm.make_ready();
    answer_index(&fetcher);
    t.offline.answer_keep(Err(KeepFailure::Other));
    assert_eq!(vm.readiness(), Readiness::NotReady);
    assert!(vm.offline().failed() && !vm.offline().making());
    let shown = vm.offline().clone();
    let html = html(move || view! { <OfflineControl vm=shown/> }.into_any());
    assert!(html.contains("role=\"alert\"") && html.contains("It could not be made ready to run offline."), "{html}");
    // pressed again, the failure goes while it tries
    vm.make_ready();
    assert!(!vm.offline().failed() && vm.offline().making());
}

#[test]
fn a_tile_index_that_cannot_be_had_is_never_ready() {
    let (t, fetcher) = offline_ports();
    // everything but the tiles is kept, as of this build
    t.offline.set_kept(kept_by(BUILD, &files_to_keep(BUILD, "data/metro", &[], &[])));
    let vm = offline_panel(&t);
    vm.shown();
    assert_eq!(vm.readiness(), Readiness::Checking, "the tiles are not known yet");
    fetcher.answer(Err("offline".into()));
    assert_eq!(vm.readiness(), Readiness::NotReady);
    vm.shown();
    answer_index(&fetcher);
    assert_eq!(vm.readiness(), Readiness::NotReady, "a tile is missing");
    vm.make_ready();
    fetcher.answer(Ok(b"<html>".to_vec()));
    assert!(t.offline.asked().is_empty(), "nothing is kept without the tiles");
    assert!(vm.offline().failed() && !vm.offline().making());
}

#[test]
fn a_cache_of_this_build_with_every_file_is_ready_when_the_page_opens() {
    let (t, fetcher) = offline_ports();
    t.offline.set_kept(kept_by(BUILD, &offline_wanted()));
    let vm = offline_panel(&t);
    vm.shown();
    answer_index(&fetcher);
    assert_eq!(vm.readiness(), Readiness::Ready { at: "2026-11-12T15:04:00.000Z".to_string() });
    assert!(t.offline.asked().is_empty());
}

#[test]
fn opening_online_with_an_older_cache_says_out_of_date() {
    let (t, fetcher) = offline_ports();
    let older: Vec<String> = offline_wanted().iter().map(|file| file.replace(BUILD, "b1")).collect();
    t.offline.set_kept(kept_by("b1", &older));
    let vm = offline_panel(&t);
    vm.shown();
    assert_eq!(vm.readiness(), Readiness::Checking, "the area's tiles are not known yet");
    // it was ready: this build's files are kept without a press, and it is said to be out of date until they are
    answer_index(&fetcher);
    assert_eq!(vm.offline().status_text(), "Making it ready…");
    assert_eq!(t.offline.asked(), [(BUILD.to_string(), offline_wanted())]);
    assert_eq!(vm.readiness(), Readiness::OutOfDate);
    assert!(t.announcer.take().is_empty(), "nobody pressed");
    t.offline.answer_keep(Ok(()));
    assert!(matches!(vm.readiness(), Readiness::Ready { .. }));
}

#[test]
fn an_older_cache_of_another_area_is_not_ready_and_not_replaced() {
    let (t, fetcher) = offline_ports();
    t.offline.set_kept(kept_by("b1", &texts(&["present.html", "data/metro/index.json", "data/metro/0_0.json"])));
    let vm = offline_panel(&t);
    vm.shown();
    answer_index(&fetcher);
    assert_eq!(vm.readiness(), Readiness::NotReady);
    assert!(t.offline.asked().is_empty());
}

#[test]
fn an_older_copy_beside_another_project_s_one_of_this_build_is_kept_again() {
    let (t, fetcher) = offline_ports();
    t.offline.set_kept(kept_by(BUILD, &files_to_keep(BUILD, "data/metro", &[], &[])));
    t.offline.add_kept(kept_by("b1", &offline_wanted()));
    let vm = offline_panel(&t);
    vm.shown();
    answer_index(&fetcher);
    assert_eq!(vm.readiness(), Readiness::OutOfDate);
    answer_index(&fetcher);
    assert_eq!(t.offline.asked(), [(BUILD.to_string(), offline_wanted())]);
}

#[test]
fn until_the_first_answer_it_says_it_is_checking() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    t.offline.hold_status();
    vm.shown();
    assert_eq!(vm.readiness(), Readiness::Checking);
    assert_eq!(vm.offline().status_text(), "Checking whether it can run offline…");
    assert!(t.offline.answer_status());
    assert_eq!(vm.readiness(), Readiness::NotReady);
    assert!(fetcher.asked().is_empty());
}

#[test]
fn a_press_that_fails_while_checking_is_not_left_checking() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    t.offline.hold_status();
    vm.shown();
    vm.make_ready();
    fetcher.answer(Err("offline".into()));
    assert_eq!(vm.readiness(), Readiness::NotReady);
}

#[test]
fn the_present_page_registers_the_worker_and_the_panel_when_mounted() {
    let (t, _fetcher) = offline_ports();
    let (city, streets, junction) = presented_city(&t);
    keep_presented(&t, &[&streets[0], &junction]);
    let vm = present(&t, city);
    assert_eq!(t.offline.registered(), [BUILD]);
    assert_eq!(vm.readiness(), Readiness::NotReady);
    let panel = offline_panel(&t);
    assert_eq!(t.offline.registered(), [BUILD], "the panel's vm registers as it is mounted, not as it is made");
    panel.offline().register();
    assert_eq!(t.offline.registered(), [BUILD, BUILD]);
    // a page that names no build has no worker to register
    let none = test_ports_full();
    offline_panel(&none).offline().register();
    assert!(none.offline.registered().is_empty());
}

#[test]
fn the_title_step_alone_offers_to_make_the_presentation_ready() {
    let (t, fetcher) = offline_ports();
    let (city, streets, junction) = presented_city(&t);
    keep_presented(&t, &[&streets[0], &junction]);
    let vm = present(&t, city);
    let shown = vm.clone();
    let title = html(move || view! { <PresentView vm=shown/> }.into_any());
    assert!(title.contains("Not ready to run offline") && title.contains(r#"id="presentation-offline-make""#), "{title}");
    assert!(title.contains("status-tag") && title.contains("btn btn--outline"));
    vm.make_ready();
    let shown = vm.clone();
    let making = html(move || view! { <PresentView vm=shown/> }.into_any());
    assert!(making.contains("Making it ready…") && making.contains(r#"aria-disabled="true""#), "{making}");
    answer_index(&fetcher);
    t.offline.answer_keep(Ok(()));
    let shown = vm.clone();
    let ready = html(move || view! { <PresentView vm=shown/> }.into_any());
    assert!(ready.contains("Ready to run offline (as of"));
    vm.start();
    let step = html(move || view! { <PresentView vm=vm/> }.into_any());
    assert!(!step.contains("presentation-offline-make"));
}

#[test]
fn the_panel_says_whether_the_presentation_can_run_offline() {
    let (t, _fetcher) = offline_ports();
    let vm = offline_panel(&t);
    vm.shown();
    let html = html(move || view! { <PresentationView vm=vm/> }.into_any());
    assert!(html.contains("Not ready to run offline") && html.contains("Make ready to run offline"), "{html}");
    assert!(html.contains(r#"id="presentation-offline-make""#));
}

#[test]
fn the_pages_with_the_offline_worker_name_their_build() {
    let meta = r#"<meta name="cityloom-build" content="{{build}}">"#;
    for (name, page) in [("present", include_str!("../../../../web/present.html")), ("map", include_str!("../../../../web/map.html"))] {
        assert!(page.contains(meta), "{name}");
    }
}

#[test]
fn a_keep_that_is_never_answered_stops_saying_it_is_making() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    vm.shown();
    answer_index(&fetcher);
    vm.make_ready();
    answer_index(&fetcher);
    t.scheduler.advance(59_999);
    assert!(vm.offline().making() && !vm.offline().failed());
    t.scheduler.advance(1);
    assert!(!vm.offline().making() && !vm.offline().failed(), "a wait that ran out is no failure");
    // the line says what a fresh check finds
    answer_index(&fetcher);
    assert_eq!(vm.offline().status_text(), "Not ready to run offline");
    // a keep that was only slow still counts when it answers
    t.offline.answer_keep(Ok(()));
    assert!(matches!(vm.readiness(), Readiness::Ready { .. }) && !vm.offline().failed());
}

#[test]
fn a_status_that_is_never_answered_is_asked_again_after_the_wait() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    t.offline.hold_status();
    vm.make_ready();
    answer_index(&fetcher);
    t.offline.answer_keep(Ok(()));
    assert!(vm.offline().making(), "ready is what the worker says it holds");
    t.scheduler.advance(60_000);
    assert!(!vm.offline().making() && !vm.offline().failed());
    // the first question and the one asked again
    assert!(t.offline.answer_status() && t.offline.answer_status());
    answer_index(&fetcher);
    assert!(matches!(vm.readiness(), Readiness::Ready { .. }) && !vm.offline().failed());
}

#[test]
fn a_try_that_was_answered_is_not_given_up_later() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    vm.make_ready();
    answer_index(&fetcher);
    t.offline.answer_keep(Ok(()));
    t.scheduler.advance(120_000);
    assert!(!vm.offline().failed() && fetcher.asked().is_empty());
}

#[test]
fn giving_up_on_a_keep_does_not_start_another() {
    let (t, fetcher) = offline_ports();
    t.offline.set_kept(kept_by("b1", &offline_wanted()));
    let vm = offline_panel(&t);
    vm.shown();
    answer_index(&fetcher);
    assert_eq!(t.offline.asked().len(), 1, "kept again without a press");
    t.scheduler.advance(60_000);
    answer_index(&fetcher);
    assert_eq!(t.offline.asked().len(), 1);
    assert_eq!(vm.readiness(), Readiness::OutOfDate);
    assert!(!vm.offline().failed(), "nobody pressed");
}

#[test]
fn a_late_index_answer_to_a_check_is_dropped() {
    let (t, fetcher) = offline_ports();
    t.offline.set_kept(kept_by(BUILD, &offline_wanted()));
    let vm = offline_panel(&t);
    vm.shown();
    vm.make_ready();
    // the check's index arrives after the press: it judges nothing
    fetcher.answer(Ok(offline_index()));
    assert_eq!(vm.readiness(), Readiness::Checking);
    assert!(vm.offline().making());
}

#[test]
fn a_late_status_answer_to_a_check_is_dropped() {
    let (t, fetcher) = offline_ports();
    t.offline.set_kept(kept_by(BUILD, &offline_wanted()));
    t.offline.hold_status();
    let vm = offline_panel(&t);
    vm.shown();
    vm.make_ready();
    assert!(t.offline.answer_status());
    assert_eq!(fetcher.asked().len(), 1, "only the press reads the index");
}

#[test]
fn a_check_while_making_asks_nothing() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    vm.make_ready();
    t.offline.hold_status();
    vm.shown();
    assert!(!t.offline.answer_status());
    assert_eq!(fetcher.asked().len(), 1);
    assert!(vm.offline().making());
}

#[test]
fn a_keep_the_worker_then_holds_only_part_of_has_failed() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    t.offline.hold_status();
    vm.make_ready();
    answer_index(&fetcher);
    t.offline.answer_keep(Ok(()));
    t.offline.set_kept(kept_by(BUILD, &offline_wanted()[1..]));
    assert!(t.offline.answer_status());
    assert_eq!(vm.readiness(), Readiness::NotReady);
    assert!(vm.offline().failed() && !vm.offline().making());
    assert_eq!(vm.offline().status_text(), "Not ready to run offline");
    assert!(t.announcer.take().is_empty());
}

#[test]
fn a_failed_keep_without_a_press_stays_out_of_date_and_says_nothing() {
    let (t, fetcher) = offline_ports();
    t.offline.set_kept(kept_by("b1", &offline_wanted()));
    let vm = offline_panel(&t);
    vm.shown();
    answer_index(&fetcher);
    answer_index(&fetcher);
    t.offline.answer_keep(Err(KeepFailure::Other));
    assert_eq!(vm.readiness(), Readiness::OutOfDate);
    assert!(!vm.offline().failed() && !vm.offline().making());
    assert!(t.announcer.take().is_empty());
}

#[test]
fn a_keep_without_a_press_is_tried_once_a_page() {
    let (t, fetcher) = offline_ports();
    t.offline.set_kept(kept_by("b1", &offline_wanted()));
    let vm = offline_panel(&t);
    vm.shown();
    answer_index(&fetcher);
    answer_index(&fetcher);
    t.offline.answer_keep(Err(KeepFailure::Other));
    vm.shown();
    answer_index(&fetcher);
    assert!(t.offline.asked().is_empty());
    assert!(!vm.offline().making());
    // a press still tries
    vm.make_ready();
    answer_index(&fetcher);
    assert_eq!(t.offline.asked().len(), 1);
}

#[test]
fn a_later_check_that_finds_everything_clears_a_failure() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    vm.make_ready();
    answer_index(&fetcher);
    t.offline.answer_keep(Err(KeepFailure::Other));
    assert!(vm.offline().failed());
    t.offline.set_kept(kept_by(BUILD, &offline_wanted()));
    vm.shown();
    answer_index(&fetcher);
    assert!(matches!(vm.readiness(), Readiness::Ready { .. }) && !vm.offline().failed());
}

#[test]
fn an_answer_to_a_keep_given_up_on_is_dropped_once_another_has_begun() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    vm.make_ready();
    answer_index(&fetcher);
    t.scheduler.advance(60_000);
    answer_index(&fetcher);
    vm.make_ready();
    t.offline.answer_keep(Err(KeepFailure::Other));
    assert!(vm.offline().making() && !vm.offline().failed());
}

#[test]
fn a_tile_index_that_arrives_after_giving_up_starts_no_keep() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    vm.make_ready();
    t.scheduler.advance(60_000);
    answer_index(&fetcher);
    assert!(t.offline.asked().is_empty());
    assert!(!vm.offline().failed() && !vm.offline().making());
}

#[test]
fn a_browser_that_keeps_nothing_says_so_and_cannot_make_ready() {
    let (t, fetcher) = offline_ports();
    t.offline.set_unavailable();
    let vm = offline_panel(&t);
    vm.shown();
    assert_eq!(vm.readiness(), Readiness::Unavailable);
    vm.make_ready();
    assert!(!vm.offline().making() && fetcher.asked().is_empty() && t.offline.asked().is_empty());
    assert!(t.announcer.take().is_empty());
    let shown = vm.offline().clone();
    let html = html(move || view! { <OfflineControl vm=shown/> }.into_any());
    assert!(html.contains("This browser cannot keep files to run offline"), "{html}");
    assert!(html.contains(r#"aria-disabled="true""#) && html.contains(r#"aria-describedby="presentation-offline-status""#), "{html}");
}

#[test]
fn a_page_that_names_no_build_has_no_offline_copy_to_make() {
    let t = test_ports_full();
    let vm = offline_panel(&t);
    vm.shown();
    assert_eq!(vm.readiness(), Readiness::Unavailable);
}

#[test]
fn a_failed_keep_says_why() {
    for (why, said) in [
        (KeepFailure::Quota, "not enough storage space"),
        (KeepFailure::Unavailable, "This browser cannot keep files to run offline"),
        (KeepFailure::Other, "It could not be made ready to run offline."),
    ] {
        let (t, fetcher) = offline_ports();
        let vm = offline_panel(&t);
        vm.shown();
        vm.make_ready();
        answer_index(&fetcher);
        t.offline.answer_keep(Err(why));
        let shown = vm.offline().clone();
        let html = html(move || view! { <OfflineControl vm=shown/> }.into_any());
        assert!(html.contains("role=\"alert\"") && html.contains(said), "{why:?} {html}");
    }
}

#[test]
fn a_keep_nobody_pressed_for_that_is_only_part_held_says_nothing() {
    let (t, fetcher) = offline_ports();
    t.offline.set_kept(kept_by("b1", &offline_wanted()));
    let vm = offline_panel(&t);
    vm.shown();
    answer_index(&fetcher);
    t.offline.hold_status();
    answer_index(&fetcher);
    t.offline.answer_keep(Ok(()));
    t.offline.set_kept(kept_by(BUILD, &offline_wanted()[1..]));
    assert!(t.offline.answer_status());
    assert!(!vm.offline().failed() && !vm.offline().making());
    assert!(t.announcer.take().is_empty());
}

#[test]
fn a_keep_nobody_pressed_for_without_the_tile_index_says_nothing() {
    let (t, fetcher) = offline_ports();
    t.offline.set_kept(kept_by("b1", &offline_wanted()));
    let vm = offline_panel(&t);
    vm.shown();
    fetcher.answer(Ok(offline_index()));
    fetcher.answer(Err("offline".into()));
    assert!(t.offline.asked().is_empty());
    assert!(!vm.offline().failed() && !vm.offline().making());
}

#[test]
fn a_keep_given_up_on_that_then_reports_a_failure_says_so() {
    let (t, fetcher) = offline_ports();
    let vm = offline_panel(&t);
    vm.make_ready();
    answer_index(&fetcher);
    t.scheduler.advance(60_000);
    answer_index(&fetcher);
    t.offline.answer_keep(Err(KeepFailure::Quota));
    assert_eq!(vm.offline().failure(), Some(KeepFailure::Quota));
}

#[test]
fn no_keep_is_started_by_itself_while_the_browser_says_it_is_offline() {
    let (t, fetcher) = offline_ports();
    t.offline.set_online(false);
    t.offline.set_kept(kept_by("b1", &offline_wanted()));
    let vm = offline_panel(&t);
    vm.shown();
    answer_index(&fetcher);
    assert_eq!(vm.readiness(), Readiness::OutOfDate);
    assert!(t.offline.asked().is_empty() && !vm.offline().making());
    // back online, the next check keeps: none was used up
    t.offline.set_online(true);
    vm.shown();
    answer_index(&fetcher);
    assert_eq!(t.offline.asked().len(), 1);
}

#[test]
fn a_screen_reader_is_told_when_the_offline_line_changes() {
    let (t, _fetcher) = offline_ports();
    let vm = offline_panel(&t);
    let shown = vm.offline().clone();
    let html = html(move || view! { <OfflineControl vm=shown/> }.into_any());
    assert!(html.contains(r#"<p id="presentation-offline-status" role="status">"#), "{html}");
}
