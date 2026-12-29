//! The presentation as the projects carry it, through the port: the real one, over a project's storage.

use std::cell::RefCell;
use std::rc::Rc;

use crate::PresentationDocument;
use crate::presentation::store::{PRESENTATION_KEY, RECORD};
use crate::project::copies;
use crate::project::model::Document;
use crate::project::store::{ProjectStore, remove_photos};
use crate::shared::ports::{Photo, Storage, test_ports};
use crate::shared::project_id::photo_key;
use crate::shared::scoped::ScopedStorage;
use crate::sync::model::{Kind, open};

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
