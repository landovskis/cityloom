use std::rc::Rc;

use serde_json::json;

use super::model::*;
use super::offline::{PRESENT_ASSETS, Readiness, files_to_keep, holds, readiness};
use super::photos::*;
use super::present::{STEP_MIN_ZOOM, StepDrawing, page_language};
use super::store::{DAMAGED_KEY, PRESENTATION_KEY, PresentationStore, RECORD};
use crate::shared::i18n::Locale;
use crate::shared::ports::{Kept, MemoryStorage, Photo, PhotoError, Storage, test_ports, test_ports_full};
use crate::shared::scoped::ScopedStorage;
use crate::shared::testing::count;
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

#[test]
fn both_languages_have_the_same_messages() {
    assert_eq!(crate::shared::testing::parity_problems(super::RESOURCES.en, super::RESOURCES.fr), Vec::<String>::new());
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

// ---- presenting (CLM-126) ----

#[test]
fn only_a_page_of_the_site_other_than_the_share_page_can_be_gone_back_to() {
    let from = |referrer: &str| crate::shared::ports::came_from_a_page(referrer, "https://cityloom.example");
    assert!(from("https://cityloom.example/map.html?project=p1") && from("https://cityloom.example/"));
    assert!(!from("https://cityloom.example/share.html?present=1") && !from("https://cityloom.example/share.html#cut"));
    assert!(!from("") && !from("https://mail.example/inbox") && !from("https://cityloom.example.org/map.html"));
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

// ---- the present page (CLM-126, C3) ----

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
fn the_page_takes_the_presentation_s_language_else_the_person_s() {
    let t = test_ports_full();
    t.storage.remember(crate::shared::i18n::LANG_KEY, "fr-CA");
    assert_eq!(page_language(&t.ports), Locale::FrCa);
    PresentationStore::new(t.ports.storage.clone()).change_in(Locale::En, |p| p.set_title("x")).unwrap();
    assert_eq!(page_language(&t.ports), Locale::En);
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
/// - every MapLibre file `//:site` puts under `vendor/` (`_MAPLIBRE` of `bazel/site.bzl`): MapLibre finds its worker beside itself, which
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
    let rule = include_str!("../../../../bazel/site.bzl");
    let names = rule.lines().find_map(|line| line.strip_prefix("_MAPLIBRE = [")).expect("bazel/site.bzl lists MapLibre's files");
    found.extend(names.split('"').skip(1).step_by(2).map(|name| format!("vendor/{name}")));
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
fn a_kept_address_is_compared_as_a_path_of_the_site() {
    let kept = texts(&["https://cityloom.example/glyphs/Noto%20Sans%20Regular/0-255.pbf"]);
    assert!(holds(&kept, &texts(&["glyphs/Noto Sans Regular/0-255.pbf"])));
}

#[test]
fn the_pages_with_the_offline_worker_name_their_build() {
    let meta = r#"<meta name="cityloom-build" content="{{build}}">"#;
    for (name, page) in [
        ("present", include_str!("../../../../web/present.html")),
        ("map", include_str!("../../../../web/map.html")),
        ("transit", include_str!("../../../../web/transit.html")),
        ("cycling", include_str!("../../../../web/cycling.html")),
    ] {
        assert!(page.contains(meta), "{name}");
    }
}
