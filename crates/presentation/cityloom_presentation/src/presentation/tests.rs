use std::rc::Rc;

use serde_json::{Value, json};

use super::model::*;
use super::photos::photo_id;
use super::records::PresentationRecords;
use super::store::{DAMAGED_KEY, PRESENTATION_KEY, PresentationStore, RECORD};
use crate::sync::model::{Id, Kind, open};
use crate::sync::source::{MergedRecord, RecordSource, Versions};
use cityloom_util_ports_model::photo_plan::{ATTEMPTS, MAX_PHOTO_BYTES, encode_plan, fits, scaled};
use cityloom_util_ports_model::ports::{MemoryStorage, Photo, PhotoError, Storage, test_ports, test_ports_full};
use cityloom_util_ports_model::scoped::ScopedStorage;
use cityloom_util_text_model::i18n::Locale;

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
        "w1~a~b" => Some(Place { kind: 0, uid: 1 }),
        "n7" => Some(Place { kind: 1, uid: 7 }),
        _ => None,
    }
}

#[test]
fn shown_skips_places_that_are_gone() {
    let p = with_places(&["w1~a~b", "n9", "n7"]);
    let (shown, dropped) = shown(&p, &resolve);
    assert_eq!(
        shown,
        [Shown::Title, Shown::Place { index: 0, uid: Place { kind: 0, uid: 1 } }, Shown::Place { index: 2, uid: Place { kind: 1, uid: 7 } }, Shown::Closing]
    );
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
    assert_eq!(p.language, cityloom_util_text_model::i18n::Locale::FrCa);
    assert_eq!(p.steps[0].photos, ["p3f9a"]);
    let mut back = serde_json::to_value(&p).unwrap();
    // `version` belongs to the store's envelope, not the model.
    back.as_object_mut().unwrap().insert("version".into(), json!(1));
    assert_eq!(back, doc);
    let extra: Presentation = serde_json::from_value(json!({ "language": "en", "future": 1, "steps": [] })).unwrap();
    assert_eq!(extra.language, cityloom_util_text_model::i18n::Locale::En);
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
fn a_presentation_and_its_photo_references_are_queued_together() {
    let (store, storage) = store();
    let marks = Rc::new(std::cell::Cell::new(0));
    let count = marks.clone();
    crate::sync::hub::on_marked(storage.identity(), move |_, _| count.set(count.get() + 1));
    store
        .change_step(Locale::En, |p| {
            p.add_step("n1")?;
            p.add_step("n2")?;
            p.add_photo(0, "p1")?;
            p.add_photo(1, "p1")
        })
        .unwrap();
    let photo = Id::new(Kind::Photo, "p1");
    let doc = open(&*storage).unwrap();
    assert_eq!(marks.get(), 1);
    assert!(doc.entry(&photo).unwrap().pending);
    assert!(doc.entry(&Id::new(Kind::Presentation, RECORD)).unwrap().pending);
    store.change_step(Locale::En, |p| p.remove_step(0)).unwrap();
    assert!(!open(&*storage).unwrap().entry(&photo).unwrap().deleted);
    store.change_step(Locale::En, |p| p.remove_step(0)).unwrap();
    assert!(open(&*storage).unwrap().entry(&photo).unwrap().deleted);
    assert_eq!(marks.get(), 3);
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

// ---- two versions made one, as the sync does ----

/// Ours, the later, and theirs, both made from `base`.
fn merged(base: &Value, ours: &Value, theirs: &Value) -> Option<MergedRecord> {
    let base = PresentationRecords.parts(base);
    PresentationRecords.merge(&Versions { base: base.as_ref(), ours, theirs, ours_later: true }, &|_| String::new())
}

fn record(title: &str, steps: &[Value]) -> Value {
    json!({ "version": 1, "title": title, "steps": steps })
}

#[test]
fn what_a_newer_build_added_outlives_a_merge() {
    let base = record("T", &[json!({ "place": "a" })]);
    let mut ours = record("T", &[json!({ "place": "a", "tempo": 4 })]);
    ours["pace"] = json!("slow");
    let body = merged(&base, &ours, &record("Theirs", &[json!({ "place": "a" })])).unwrap().body;
    assert_eq!((&body["title"], &body["pace"], &body["steps"][0]["tempo"]), (&json!("Theirs"), &json!("slow"), &json!(4)));
    assert!(PresentationStore::can_keep(&body));
}

#[test]
fn a_merge_that_comes_to_one_side_gives_its_record_word_for_word() {
    // neither has every field this build writes
    let (base, changed) = (record("T", &[]), record("Changed", &[]));
    assert_eq!(merged(&base, &changed, &base).unwrap().body, changed);
    assert_eq!(merged(&base, &base, &changed).unwrap().body, changed);
}

#[test]
fn a_version_this_build_cannot_read_is_not_merged() {
    let good = record("T", &[]);
    for bad in [json!({ "version": 2, "title": "T" }), json!({ "version": 1, "steps": 3 })] {
        assert!(PresentationRecords.parts(&bad).is_none());
        assert!(merged(&good, &good, &bad).is_none() && merged(&good, &bad, &good).is_none(), "{bad}");
    }
}

#[test]
fn a_merge_past_the_limits_drops_nothing_and_can_be_cut_back() {
    let side = |name: &str| {
        let photos: Vec<String> = (0..MAX_PHOTOS_PER_STEP).map(|i| format!("{name}{i}")).collect();
        let added = (0..MAX_STEPS - 1).map(|i| json!({ "place": format!("{name}{i}") }));
        record("T", &std::iter::once(json!({ "place": "a", "photos": photos })).chain(added).collect::<Vec<_>>())
    };
    let body = merged(&record("T", &[json!({ "place": "a" })]), &side("x"), &side("y")).unwrap().body;
    let storage: Rc<dyn Storage> = Rc::new(MemoryStorage::default());
    let store = PresentationStore::new(Rc::new(ScopedStorage::new(storage, "first")));
    assert!(store.put_raw(body));
    let kept = store.load();
    assert_eq!((kept.steps.len(), kept.steps[0].photos.len()), (2 * MAX_STEPS - 1, 2 * MAX_PHOTOS_PER_STEP));
    let change = |edit: &dyn Fn(&mut Presentation) -> Result<(), Refused>| store.change_in(Locale::En, edit);
    assert_eq!(change(&|p| p.add_step("more")), Err(Refused::TooMany));
    assert_eq!(change(&|p| p.add_photo(0, "more")), Err(Refused::TooMany));
    for _ in 0..MAX_STEPS {
        change(&|p| p.remove_step(1)).unwrap();
    }
    assert_eq!(change(&|p| p.add_step("more")), Ok(()));
}

// ---- the panel's view-model ---------------------------------------------------------------

#[test]
fn both_languages_have_the_same_messages() {
    assert_eq!(cityloom_util_text_model::word_testing::parity_problems(super::RESOURCES.en, super::RESOURCES.fr), Vec::<String>::new());
}

// ---- the panel ------------------------------------------------------------------------------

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
    let id = photo_id(&cityloom_util_browser::random::hex128()).unwrap();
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

// ---- presenting (CLM-126) ----
