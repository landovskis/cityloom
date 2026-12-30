//! `project::store` tests that need a later slice or the record sources the composition root puts together.

use std::rc::Rc;

use crate::project::store::ProjectStore;
use crate::sync::model::{Id, Kind, Loaded, load, mark};
use cityloom_util_ports_model::ports::{MemoryStorage, Storage, test_ports};

fn store() -> (ProjectStore, Rc<MemoryStorage>) {
    let (ports, _, storage) = test_ports();
    (ProjectStore::new(ports.storage), storage)
}

fn entry_of(storage: &MemoryStorage, id: &Id) -> Option<crate::sync::model::Entry> {
    let Loaded::Current(doc) = load(storage) else { return None };
    doc.entry(id).cloned()
}

fn scoped(storage: &Rc<MemoryStorage>, project: &str) -> Rc<dyn Storage> {
    Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(storage.clone(), project))
}

#[test]
fn delete_marks_every_record_of_the_project_deleted_and_no_other_projects() {
    // Ruling 1: the server and other devices drop the deleted project's places too.
    use crate::city::store::CityStore;
    use crate::restriction::model::Rule;
    use crate::restriction::store::RestrictionStore;
    let (s, storage) = store();
    let a = s.create("A").unwrap();
    let b = s.create("B").unwrap();
    let ring = vec![[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]];
    let mut keys = Vec::new();
    for p in [&a, &b] {
        let city = CityStore::sample(scoped(&storage, &p.id));
        let mut street = city.open().street_editor(1, 0).unwrap().snapshot();
        street.segments[0].width_mm -= 100;
        street.segments[1].width_mm += 100;
        assert!(city.write_street(1, street));
        keys.push(city.open().street_record(1).unwrap().0);
        RestrictionStore::new(scoped(&storage, &p.id)).add("Zone", Rule::CarFree, ring.clone()).unwrap();
        let milestone = crate::timeline::model::Draft {
            name: "Before".into(),
            auto: false,
            app_version: "0".into(),
            author: None,
            summary: Default::default(),
            snapshot: Default::default(),
        };
        crate::timeline::store::MilestoneStore::new(scoped(&storage, &p.id)).create(milestone).unwrap();
        crate::presentation::store::PresentationStore::new(scoped(&storage, &p.id))
            .change_in(cityloom_util_text_model::i18n::Locale::En, |d| d.set_title("Walk"))
            .unwrap();
        assert!(CityStore::choose(&*scoped(&storage, &p.id), &cityloom_util_place_model::area::default_area()));
    }
    // A junction known only to the sync document (its own document no longer holds it): marked deleted too.
    mark(&*storage, Kind::Junction, &format!("{}:n7", a.id), false);
    storage.set_now(5_000);
    assert!(s.delete(&a.id, &crate::PresentationDocument));
    let wire = |kind: Kind, key: &str| Id::new(kind, &cityloom_util_ports_model::project_id::wire_key(&a.id, key));
    for id in [
        wire(Kind::Street, &keys[0]),
        wire(Kind::Rule, "r1"),
        wire(Kind::Milestone, "m1"),
        wire(Kind::Presentation, "current"),
        wire(Kind::Area, "current"),
        wire(Kind::Junction, "n7"),
        Id::new(Kind::Project, &a.id),
    ] {
        let e = entry_of(&storage, &id).unwrap_or_else(|| panic!("{id:?} has an entry"));
        assert!(e.deleted && e.pending, "{id:?}");
        assert_eq!(e.edited_at, cityloom_util_text_model::time::stamp(5_000), "{id:?}");
    }
    let other = |kind: Kind, key: &str| Id::new(kind, &cityloom_util_ports_model::project_id::wire_key(&b.id, key));
    for id in [
        other(Kind::Street, &keys[1]),
        other(Kind::Rule, "r1"),
        other(Kind::Milestone, "m1"),
        other(Kind::Presentation, "current"),
        other(Kind::Area, "current"),
    ] {
        assert!(!entry_of(&storage, &id).unwrap_or_else(|| panic!("{id:?} has an entry")).deleted, "{id:?}");
    }
    let listed = crate::sync::local::ids(&crate::record_sources(), &(storage.clone() as Rc<dyn Storage>));
    assert!(listed.iter().all(|id| !id.key.starts_with(&format!("{}:", a.id))), "{listed:?}");
    assert!(listed.contains(&other(Kind::Street, &keys[1])));
    assert!(listed.contains(&other(Kind::Presentation, "current")));
}

/// The date of an area's data travels in the area query, which a share keeps as text.
mod dated_area {
    use std::rc::Rc;

    use crate::project::{ProjectStore, copies};
    use cityloom_util_ports_model::ports::{MemoryStorage, Storage};

    const DATED: &str = "area=48.4489,-68.5240&name=Rimouski&data=2026-04-23";

    fn root() -> Rc<dyn Storage> {
        Rc::new(MemoryStorage::default())
    }

    #[test]
    fn a_share_a_copy_of_it_and_a_fork_keep_it() {
        let root = root();
        let text = crate::share::model::compose(&root, "Study", DATED, "0.0.0", "2026-12-23T00:00:00.000Z", &[], &crate::PresentationDocument).unwrap().text;
        let shared = crate::share::model::parse_and_validate(&text, &crate::PresentationDocument).unwrap();
        assert_eq!(shared.area, DATED);
        let id = copies::keep(&root, "tok", &shared.name, &shared.area, &[]).unwrap();
        assert_eq!(copies::find(&*root, &id).unwrap().area, DATED);
        let photos: Rc<dyn cityloom_util_ports_model::ports::PhotoStore> = Rc::new(cityloom_util_ports_model::ports::MemoryPhotos::default());
        let out = Rc::new(std::cell::RefCell::new(None));
        let answer = out.clone();
        copies::fork(&root, &photos, &crate::presentation_document(), &id, Box::new(move |forked| *answer.borrow_mut() = Some(forked)));
        let forked = out.take().expect("answered").unwrap();
        assert_eq!(ProjectStore::new(root).get(&forked.project.id).unwrap().area, DATED);
    }
}
