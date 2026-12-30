//! The presentation as the projects carry it, through the port: the real one, over a project's storage.

use std::cell::RefCell;
use std::rc::Rc;

use crate::PresentationDocument;
use crate::archive::model as archive;
use crate::presentation::store::PresentationStore;
use crate::presentation::store::{PRESENTATION_KEY, RECORD};
use crate::project::copies;
use crate::project::model::Document;
use crate::project::store::{ProjectStore, remove_photos};
use crate::share::model as share;
use crate::sync::model::{Kind, open};
use cityloom_util_ports_model::ports::{Photo, Storage, test_ports};
use cityloom_util_ports_model::project_id::photo_key;
use cityloom_util_ports_model::scoped::ScopedStorage;

fn photo(id: &str) -> Photo {
    Photo { id: id.into(), alt: "A crossing".into(), mime: "image/jpeg".into(), bytes: vec![1] }
}

fn two_photos() -> String {
    serde_json::json!({ "version": 1, "title": "Rachel", "steps": [{ "place": "w1", "photos": ["p-1", "p-2"] }] }).to_string()
}

#[test]
fn deleting_a_project_marks_its_presentation_and_photos() {
    let (ports, ..) = test_ports();
    let store = ProjectStore::new(ports.storage.clone());
    let project = store.create_at("Rachel", "area=45.5,-73.5&name=A").unwrap();
    let scoped: Rc<dyn Storage> = Rc::new(ScopedStorage::new(ports.storage.clone(), &project.id));
    assert!(scoped.remember(PRESENTATION_KEY, &two_photos()));
    for id in ["p-1", "p-2"] {
        ports.photos.put(&photo_key(&project.id, id), photo(id), Box::new(|_| {}));
    }
    assert!(store.delete(&project.id, &PresentationDocument));
    let sync = open(&*ports.storage).unwrap();
    let deleted: Vec<String> = sync.records.iter().filter(|(_, e)| e.deleted).map(|(name, _)| name.clone()).collect();
    for (kind, key) in [(Kind::Presentation, RECORD), (Kind::Photo, "p-1"), (Kind::Photo, "p-2")] {
        let id = crate::sync::model::Id::new(kind, &format!("{}:{key}", project.id));
        assert!(sync.entry(&id).is_some_and(|e| e.deleted && e.pending), "{key}: {deleted:?}");
    }
    remove_photos(&ports.photos, &project.id);
    let left = Rc::new(RefCell::new(None));
    let told = left.clone();
    ports.photos.keys(&photo_key(&project.id, ""), Box::new(move |keys| *told.borrow_mut() = Some(keys)));
    assert_eq!(left.take(), Some(Vec::new()));
}

#[test]
fn a_fork_names_the_photos_it_received() {
    let (ports, ..) = test_ports();
    let copy = copies::keep(&ports.storage, "tok", "Shared", "area=45.5,-73.5&name=A", &[(PRESENTATION_KEY, &two_photos())]).unwrap();
    ports.photos.put(&photo_key(&copy, "p-1"), photo("p-1"), Box::new(|_| {}));
    let answer = Rc::new(RefCell::new(None));
    let told = answer.clone();
    let document: Document = Rc::new(PresentationDocument);
    copies::fork(&ports.storage, &ports.photos, &document, &copy, Box::new(move |forked| *told.borrow_mut() = Some(forked)));
    let forked = answer.take().expect("answered").expect("forked");
    assert_eq!(forked.photos_lost, 1);
    let kept = ports.storage.recall(&format!("{PRESENTATION_KEY}@{}", forked.project.id)).unwrap();
    assert!(kept.contains("p-1") && !kept.contains("p-2"), "{kept}");
}

/// The presentation and photo an archive or a share made before the port carried them.
const BODY: &str = r#""presentation": {"version":1,"title":"Rachel","language":"fr-CA","steps":[{"place":"w1","photos":["p-1"]}]}, "photos": {"p-1":{"alt":"A street","mime":"image/jpeg","data":"/9j/"}}"#;

fn is_the_old_presentation(storage: &Rc<dyn Storage>) {
    let kept = PresentationStore::new(storage.clone()).load();
    assert_eq!(kept.title, "Rachel");
    assert_eq!(kept.steps.len(), 1);
    assert_eq!((kept.steps[0].place.as_str(), &kept.steps[0].photos[..]), ("w1", &["p-1".to_string()][..]));
}

#[test]
fn an_archive_made_before_reads_the_same() {
    let (ports, ..) = test_ports();
    let text = format!(r#"{{"kind":"cityloom-design","format_version":1,{BODY}}}"#);
    let archive = archive::parse_and_validate(&text, &PresentationDocument).unwrap();
    assert_eq!(archive.photo("p-1").map(|p| p.alt.as_str()), Some("A street"));
    archive::apply(&archive, &ports.storage, archive::Choice::UseArchive, &PresentationDocument).unwrap();
    is_the_old_presentation(&ports.storage);
}

#[test]
fn a_share_made_before_opens_the_same() {
    let (ports, ..) = test_ports();
    let text = format!(r#"{{"kind":"cityloom-share","format_version":1,"project":{{"name":"Rachel","area":"area=45.5,-73.5&name=A"}},{BODY}}}"#);
    let shared = share::parse_and_validate(&text, &PresentationDocument).unwrap();
    assert_eq!(shared.photos.get("p-1").map(|p| p.alt.as_str()), Some("A street"));
    for (key, text) in shared.documents(&PresentationDocument) {
        assert!(ports.storage.remember(key, &text));
    }
    is_the_old_presentation(&ports.storage);
}

#[test]
fn a_newer_presentation_is_refused() {
    let (ports, ..) = test_ports();
    assert!(ports.storage.remember(PRESENTATION_KEY, r#"{"version":99}"#));
    let exported = archive::export(&ports.storage, &[], "9.9.9", &PresentationDocument);
    assert!(matches!(exported, Err(archive::ArchiveError::ExportUnreadable)), "{exported:?}");
    let composed = share::compose(&ports.storage, "Rachel", "area=45.5,-73.5&name=A", "9.9.9", "now", &[], &PresentationDocument);
    assert!(matches!(composed, Err(share::ShareError::Unusable)));
    let archived = archive::parse_and_validate(&format!(r#"{{"kind":"cityloom-design","format_version":1,{BODY}}}"#), &PresentationDocument).unwrap();
    let planned = archive::plan_import(&archived, &ports.storage, &PresentationDocument);
    assert!(matches!(planned, Err(archive::ArchiveError::LocalPresentation { newer: true })));
}

// The share's photos are the presentation's own format, so what of it can be trusted is asked of the real one.

fn picture(id: &str, size: usize) -> Photo {
    Photo { id: id.into(), alt: format!("Photo {id}"), mime: "image/jpeg".into(), bytes: vec![7; size] }
}

/// A presentation whose two steps name `p-1`, `p-2`, `p-3` and then `p-4`, `p-5`.
fn pictured() -> serde_json::Value {
    serde_json::json!({"version": 1, "language": "en", "title": "Rachel", "presenter": "", "closing": "", "after": null, "steps": [
        {"place": "w1", "title": "", "line": "", "photos": ["p-1", "p-2", "p-3"]},
        {"place": "w2", "title": "", "line": "", "photos": ["p-4", "p-5"]}]})
}

fn five(size: usize) -> Vec<(String, Photo)> {
    // Out of order on purpose: the steps say the order.
    ["p-5", "p-4", "p-3", "p-2", "p-1"].iter().map(|id| (id.to_string(), picture(id, size))).collect()
}

fn pictured_share(photos: &[(String, Photo)]) -> share::Composed {
    let (ports, ..) = test_ports();
    assert!(ports.storage.remember(PRESENTATION_KEY, &pictured().to_string()));
    let area = cityloom_util_place_model::area::default_area().to_query();
    share::compose(&ports.storage, "Plateau", &area, "0.97.0", "x", photos, &PresentationDocument).unwrap()
}

fn carried(text: &str) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_str(text).unwrap();
    v["photos"].as_object().map(|photos| photos.keys().cloned().collect()).unwrap_or_default()
}

fn step_photos(document: &str) -> Vec<Vec<String>> {
    let v: serde_json::Value = serde_json::from_str(document).unwrap();
    v["steps"].as_array().unwrap().iter().map(|step| serde_json::from_value(step["photos"].clone()).unwrap()).collect()
}

#[test]
fn photos_go_in_step_order_while_they_fit() {
    for (size, fit) in [(250_000, 3), (cityloom_util_ports_model::photo_plan::MAX_PHOTO_BYTES, 2)] {
        let composed = pictured_share(&five(size));
        assert!(composed.text.len() <= share::MAX_BYTES, "{size}");
        assert_eq!(carried(&composed.text), ["p-1", "p-2", "p-3"][..fit], "{size}: the first ones, whole");
        assert_eq!(composed.photos_left_out, 5 - fit, "{size}");
        let shared = share::parse_and_validate(&composed.text, &PresentationDocument).unwrap();
        assert_eq!(shared.photos.values().cloned().collect::<Vec<_>>(), (1..=fit).map(|n| picture(&format!("p-{n}"), size)).collect::<Vec<_>>());
    }
}

#[test]
fn a_photo_the_share_cannot_be_trusted_with_is_ignored_and_its_reference_dropped() {
    let whole = pictured_share(&five(10)).text;
    for (name, broken) in [
        ("not base64", serde_json::json!({"alt": "a", "mime": "image/jpeg", "data": "%%%"})),
        ("an unknown type", serde_json::json!({"alt": "a", "mime": "image/svg+xml", "data": "AQID"})),
        ("too large", serde_json::json!({"alt": "a", "mime": "image/jpeg", "data": "A".repeat(400_008)})),
        ("too long a description", serde_json::json!({"alt": "é".repeat(151), "mime": "image/jpeg", "data": "AQID"})),
        ("no description", serde_json::json!({"mime": "image/jpeg", "data": "AQID"})),
        ("not an object", serde_json::json!("AQID")),
    ] {
        let mut v: serde_json::Value = serde_json::from_str(&whole).unwrap();
        v["photos"]["p-2"] = broken;
        let shared = share::parse_and_validate(&v.to_string(), &PresentationDocument).unwrap();
        assert!(!shared.photos.contains_key("p-2") && shared.photos.len() == 4, "{name}");
        let documents = shared.documents(&PresentationDocument);
        let (_, presentation) = documents.iter().find(|(key, _)| *key == PRESENTATION_KEY).unwrap();
        assert_eq!(step_photos(presentation), [vec!["p-1", "p-3"], vec!["p-4", "p-5"]], "{name}");
    }
}
