use std::rc::Rc;

use serde_json::json;

use super::model::*;
use super::store::{DAMAGED_KEY, PRESENTATION_KEY, PresentationStore, RECORD};
use crate::shared::ports::{MemoryStorage, Storage, test_ports};
use crate::shared::scoped::ScopedStorage;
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

#[test]
fn a_change_is_kept_and_marked() {
    let (s, storage) = store();
    assert!(s.is_usable() && s.load() == Presentation::default());
    assert_eq!(s.change(|p| p.set_title("Saint-Denis")), Ok(()));
    assert_eq!(s.load().title, "Saint-Denis");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&storage.recall(PRESENTATION_KEY).unwrap()).unwrap()["version"], 1);
    assert_eq!(pending(&storage), Some((true, false)));
    assert_eq!(s.change(|p| p.add_step("n7")), Ok(()));
    assert_eq!(places(&s.load()), ["n7"]);
}

#[test]
fn a_refused_edit_keeps_and_marks_nothing() {
    let (s, storage) = store();
    assert_eq!(s.change(|p| p.set_title(&"x".repeat(81))), Err(Refused::TooLong));
    assert_eq!((storage.recall(PRESENTATION_KEY), pending(&storage)), (None, None));
}

#[test]
fn an_unchanged_write_marks_nothing() {
    let (s, storage) = store();
    s.change(|p| p.set_title("A")).unwrap();
    storage.remember("cityloom-sync", "");
    let before = storage.recall(PRESENTATION_KEY);
    assert_eq!(s.change(|p| p.set_title("A")), Ok(()));
    assert_eq!(s.change(|_| Ok(())), Ok(()));
    assert_eq!((storage.recall(PRESENTATION_KEY), storage.recall("cityloom-sync").as_deref()), (before, Some("")));
    let (blank, storage) = store();
    assert_eq!(blank.change(|p| p.set_title("  ")), Ok(()));
    assert_eq!((storage.recall(PRESENTATION_KEY), pending(&storage)), (None, None), "nothing blank is kept");
}

#[test]
fn a_read_only_project_refuses_and_keeps_nothing() {
    let (ports, _, storage) = test_ports();
    let scoped: Rc<dyn Storage> = Rc::new(ScopedStorage::new(ports.storage, "p1").only_to_read());
    let s = PresentationStore::new(scoped);
    assert_eq!(s.change(|p| p.set_title("A")), Err(Refused::ReadOnly));
    assert!(storage.keys().is_empty(), "{:?}", storage.keys());
}

#[test]
fn a_newer_document_is_neither_read_nor_written() {
    let (s, storage) = store();
    let newer = r#"{"version":2,"title":"From the future"}"#;
    storage.remember(PRESENTATION_KEY, newer);
    assert!(!s.is_usable());
    assert_eq!(s.load(), Presentation::default());
    assert_eq!(s.change(|p| p.set_title("A")), Err(Refused::Unusable));
    assert!(!s.put_raw(json!({"version": 1})) && !s.remove_raw());
    assert_eq!((storage.recall(PRESENTATION_KEY).as_deref(), s.raw()), (Some(newer), None));
    assert_eq!((storage.recall(DAMAGED_KEY), pending(&storage)), (None, None));
}

#[test]
fn a_damaged_document_is_copied_aside_once() {
    let (s, storage) = store();
    storage.remember(PRESENTATION_KEY, "not json");
    assert!(!s.is_usable() && s.load() == Presentation::default());
    assert_eq!(s.change(|p| p.set_title("A")), Ok(()));
    assert_eq!(storage.recall(DAMAGED_KEY).as_deref(), Some("not json"));
    assert!(s.is_usable());
    storage.remember(PRESENTATION_KEY, r#"{"version":1,"title":5}"#);
    assert_eq!(s.change(|p| p.set_title("B")), Ok(()));
    assert_eq!(storage.recall(DAMAGED_KEY).as_deref(), Some("not json"), "the first copy stays");
    assert_eq!(s.load().title, "B");
}

#[test]
fn a_field_a_newer_build_adds_survives_a_change() {
    let (s, storage) = store();
    storage.remember(PRESENTATION_KEY, r#"{"version":1,"title":"A","theme":{"dark":true},"steps":[{"place":"n1","mood":"calm"}]}"#);
    assert_eq!(s.change(|p| p.set_title("B")), Ok(()));
    assert_eq!(s.change(|p| p.set_step_title(0, "Corner")), Ok(()));
    assert_eq!(s.change(|p| p.add_step("n2")), Ok(()));
    assert_eq!(s.change(|p| p.move_step(0, 1)), Ok(()));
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
    assert_eq!(s.change(|p| p.set_title("A")), Err(Refused::Unusable));
    assert!(!s.put_raw(json!({"version": 1, "title": "A"})));
    assert_eq!((storage.recall(PRESENTATION_KEY), pending(&storage)), (None, None));
}

#[test]
fn a_damaged_document_that_cannot_be_copied_aside_is_not_written_over() {
    let (s, storage) = store();
    storage.remember(PRESENTATION_KEY, "not json");
    storage.refuse(DAMAGED_KEY);
    assert_eq!(s.change(|p| p.set_title("A")), Err(Refused::Unusable));
    assert_eq!((storage.recall(PRESENTATION_KEY).as_deref(), pending(&storage)), (Some("not json"), None));
}
