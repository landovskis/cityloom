use std::rc::Rc;

use super::store::{PLACEHOLDER_NAME, VERSION};
use super::*;
use crate::shared::ports::{MemoryStorage, Storage, test_ports};
use crate::shared::project_id::valid;
use crate::sync::model::{Id, Kind, Loaded, load, mark};

fn store() -> (ProjectStore, Rc<MemoryStorage>) {
    let (ports, _, storage) = test_ports();
    (ProjectStore::new(ports.storage), storage)
}

fn entry_of(storage: &MemoryStorage, id: &Id) -> Option<crate::sync::model::Entry> {
    let Loaded::Current(doc) = load(storage) else { return None };
    doc.entry(id).cloned()
}

#[test]
fn create_trims_keeps_and_gives_the_default_area() {
    let (s, storage) = store();
    storage.set_now(1_000);
    let p = s.create("  Plateau  ").unwrap();
    assert_eq!(p.name, "Plateau");
    assert_eq!(p.area, crate::shared::area::default_area().to_query());
    assert_eq!(p.created_at, crate::sync::model::stamp(1_000));
    assert!(valid(&p.id));
    assert_eq!(s.get(&p.id), Some(p.clone()));
    assert_eq!(s.list(), vec![p]);
}

#[test]
fn a_project_is_made_in_the_metropolitan_area_chosen_and_keeps_where_its_map_opens() {
    use crate::shared::area::{MONTREAL, metro, metro_of};
    let (s, _) = store();
    let montreal = metro(MONTREAL).unwrap();
    let p = s.create_in("Plateau", &montreal.start(), montreal.province).unwrap();
    // The record keeps an area query, as every build reads it: the place in the metropolitan area its map opens on.
    assert_eq!(p.area, montreal.start().to_query());
    let area = crate::shared::area::Area::from_query(&p.area).unwrap();
    assert_eq!(metro_of(&area), Some(montreal));
    assert_eq!(s.get(&p.id).unwrap().area, p.area);
}

#[test]
fn a_project_made_at_an_area_keeps_it_as_given_and_refuses_one_no_page_could_open() {
    let (s, _) = store();
    let p = s.create_at("Plateau", "area=45.5,-73.5&name=Plateau").unwrap();
    assert_eq!(p.area, "area=45.5,-73.5&name=Plateau");
    assert_eq!(s.create_at("Nowhere", "not an area"), Err(Refused::Unusable));
    assert_eq!(s.list(), vec![p], "nothing kept for the refused one");
}

#[test]
fn ids_are_random_where_storage_has_randomness_and_numbered_where_it_has_none() {
    let (s, storage) = store();
    let a = s.create("A").unwrap();
    let b = s.create("B").unwrap();
    assert_eq!((a.id.as_str(), b.id.as_str()), ("p1", "p2"));
    storage.with_randomness(true);
    let c = s.create("C").unwrap();
    assert!(c.id.starts_with("p-") && c.id.len() == 14 && valid(&c.id), "{}", c.id);
}

#[test]
fn a_name_that_is_empty_or_over_eighty_characters_is_refused() {
    let (s, storage) = store();
    assert_eq!(s.create("  "), Err(Refused::Empty));
    assert_eq!(s.create(&"é".repeat(81)), Err(Refused::TooLong));
    assert!(s.create(&"é".repeat(80)).is_ok());
    assert_eq!(s.list().len(), 1);
    assert!(storage.recall(DAMAGED_KEY).is_none());
}

#[test]
fn the_list_keeps_creation_order() {
    let (s, _) = store();
    for name in ["B", "A", "C"] {
        s.create(name).unwrap();
    }
    assert_eq!(s.list().iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["B", "A", "C"]);
}

#[test]
fn rename_changes_only_the_name() {
    let (s, _) = store();
    let a = s.create("A").unwrap();
    s.create("B").unwrap();
    assert_eq!(s.rename(&a.id, " Z "), Ok(()));
    let now = s.get(&a.id).unwrap();
    assert_eq!(now, Project { name: "Z".into(), ..a.clone() });
    assert_eq!(s.rename("nope", "X"), Err(Refused::Unknown));
    assert_eq!(s.rename(&a.id, ""), Err(Refused::Empty));
    assert_eq!(s.list().len(), 2);
}

#[test]
fn delete_removes_the_record_and_its_scoped_keys_and_no_other_projects() {
    let (s, storage) = store();
    let a = s.create("A").unwrap();
    let b = s.create("B").unwrap();
    for p in [&a, &b] {
        for key in crate::shared::scoped::SCOPED_KEYS {
            storage.remember(&format!("{key}@{}", p.id), "{\"x\":1}");
        }
    }
    storage.remember("cityloom-lang", "fr");
    assert!(s.open(&a.id));
    assert!(s.delete(&a.id));
    assert_eq!(s.list(), vec![b.clone()]);
    for key in crate::shared::scoped::SCOPED_KEYS {
        assert!(storage.recall(&format!("{key}@{}", a.id)).is_none_or(|v| v.is_empty()), "{key}");
        assert_eq!(storage.recall(&format!("{key}@{}", b.id)).as_deref(), Some("{\"x\":1}"));
    }
    assert_eq!(storage.recall("cityloom-lang").as_deref(), Some("fr"));
    assert_eq!(s.last_opened(), None);
    let tomb = entry_of(&storage, &Id::new(Kind::Project, &a.id)).unwrap();
    assert!(tomb.deleted && tomb.pending);
    assert!(!s.delete(&a.id), "already gone");
}

#[test]
fn open_remembers_a_project_that_exists_and_refuses_one_that_does_not() {
    let (s, _) = store();
    let a = s.create("A").unwrap();
    let b = s.create("B").unwrap();
    assert_eq!(s.last_opened(), None);
    assert!(s.open(&a.id));
    assert!(!s.open("nope"));
    assert_eq!(s.last_opened(), Some(a.id.clone()));
    assert!(s.open(&b.id));
    assert_eq!(s.last_opened(), Some(b.id));
}

#[test]
fn creating_marks_the_project_record_pending() {
    let (s, storage) = store();
    let p = s.create("A").unwrap();
    let e = entry_of(&storage, &Id::new(Kind::Project, &p.id)).unwrap();
    assert!(e.pending && !e.deleted);
}

#[test]
fn last_changed_is_the_newest_entry_of_the_project() {
    let (s, storage) = store();
    storage.set_now(1_000);
    let a = s.create("A").unwrap();
    let b = s.create("B").unwrap();
    assert_eq!(last_changed(&*storage, &a), a.created_at);
    storage.set_now(2_000);
    mark(&*storage, Kind::Street, &format!("{}:w1~n2~n3", a.id), false);
    storage.set_now(3_000);
    mark(&*storage, Kind::Rule, &format!("{}:r-abc", a.id), false);
    storage.set_now(9_000);
    mark(&*storage, Kind::Street, &format!("{}:w7~n8", b.id), false);
    assert_eq!(last_changed(&*storage, &a), crate::sync::model::stamp(3_000));
    assert_eq!(last_changed(&*storage, &b), crate::sync::model::stamp(9_000));
}

#[test]
fn a_newer_document_is_left_alone() {
    let (s, storage) = store();
    let newer = r#"{"version":99,"projects":[]}"#;
    storage.remember(PROJECTS_KEY, newer);
    assert!(!s.is_usable());
    assert_eq!(s.create("A"), Err(Refused::Unusable));
    assert_eq!(s.rename("x", "A"), Err(Refused::Unusable));
    assert!(!s.delete("x"));
    assert_eq!(storage.recall(PROJECTS_KEY).as_deref(), Some(newer));
    assert!(storage.recall(DAMAGED_KEY).is_none());
}

#[test]
fn a_damaged_document_is_copied_aside_only_by_the_next_successful_create() {
    let (s, storage) = store();
    storage.remember(PROJECTS_KEY, "{broken");
    assert!(!s.is_usable());
    assert!(s.list().is_empty());
    assert_eq!(s.create(""), Err(Refused::Empty));
    assert!(storage.recall(DAMAGED_KEY).is_none(), "a refused change copies nothing");
    assert_eq!(storage.recall(PROJECTS_KEY).as_deref(), Some("{broken"));
    let p = s.create("A").unwrap();
    assert_eq!(storage.recall(DAMAGED_KEY).as_deref(), Some("{broken"));
    assert_eq!(s.list(), vec![p]);
    assert!(s.is_usable());
    let doc: serde_json::Value = serde_json::from_str(&storage.recall(PROJECTS_KEY).unwrap()).unwrap();
    assert_eq!(doc["version"], VERSION);
}

#[test]
fn a_placeholder_is_listed_without_a_mark_and_renaming_it_makes_it_the_persons() {
    let (s, storage) = store();
    assert!(s.ensure("p9"));
    assert!(s.ensure("p9"), "already there");
    assert!(!s.ensure("Not An Id"));
    let p = s.get("p9").unwrap();
    assert!(p.placeholder && p.name == PLACEHOLDER_NAME);
    assert_eq!(s.list().len(), 1);
    assert_eq!(entry_of(&storage, &Id::new(Kind::Project, "p9")), None);
    assert_eq!(s.rename("p9", PLACEHOLDER_NAME), Ok(()));
    assert!(!s.get("p9").unwrap().placeholder);
    assert!(entry_of(&storage, &Id::new(Kind::Project, "p9")).is_some_and(|e| e.pending), "the same name, but now chosen: it is sent");
}

fn scoped(storage: &Rc<MemoryStorage>, project: &str) -> Rc<dyn Storage> {
    Rc::new(crate::shared::scoped::ScopedStorage::new(storage.clone(), project))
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
            .change_in(crate::shared::i18n::Locale::En, |d| d.set_title("Walk"))
            .unwrap();
        assert!(CityStore::choose(&*scoped(&storage, &p.id), &crate::shared::area::default_area()));
    }
    // A junction known only to the sync document (its own document no longer holds it): marked deleted too.
    mark(&*storage, Kind::Junction, &format!("{}:n7", a.id), false);
    storage.set_now(5_000);
    assert!(s.delete(&a.id));
    let wire = |kind: Kind, key: &str| Id::new(kind, &crate::shared::project_id::wire_key(&a.id, key));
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
        assert_eq!(e.edited_at, crate::sync::model::stamp(5_000), "{id:?}");
    }
    let other = |kind: Kind, key: &str| Id::new(kind, &crate::shared::project_id::wire_key(&b.id, key));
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

/// A first-project key starting with another project's id (an older build's tab kept a pulled `p-abc:` record under
/// it, or an archive brought it) would travel as that project's record: it is not the first project's to send or to
/// remove.
#[test]
fn a_first_project_key_that_names_another_project_is_not_its_record_and_deleting_first_leaves_that_project_alone() {
    let (s, storage) = store();
    let p = s.create("Plateau").unwrap();
    let stray = format!("{}:w1", p.id);
    let mut draft = crate::city::edits::Draft::new();
    assert!(draft.put_raw(crate::city::edits::STREETS, "w9", serde_json::json!({"mine": "first"})));
    assert!(draft.put_raw(crate::city::edits::STREETS, &stray, serde_json::json!({"stray": 1})));
    storage.remember("cityloom-edits@first", &draft.to_json());
    let root: Rc<dyn Storage> = storage.clone();
    assert_eq!(store::records(&root, "first"), [(Kind::Street, "w9".to_string())]);
    // the first project is a project like another: deleting it marks its own records only
    let area = crate::shared::area::default_area().to_query();
    assert!(s.put_raw(Project { id: "first".into(), name: "First".into(), area, created_at: crate::sync::model::stamp(0), placeholder: false }));
    assert!(s.delete("first"));
    assert!(entry_of(&storage, &Id::new(Kind::Street, "w9")).is_some_and(|e| e.deleted));
    assert_eq!(entry_of(&storage, &Id::new(Kind::Street, &stray)), None, "{stray} is project {}'s", p.id);
}

#[test]
fn rename_and_delete_on_a_damaged_list_copy_nothing_aside_and_leave_it() {
    let (s, storage) = store();
    storage.remember(PROJECTS_KEY, "{broken");
    assert_eq!(s.rename("p1", "A"), Err(Refused::Unknown));
    assert!(!s.delete("p1"));
    assert!(storage.recall(DAMAGED_KEY).is_none(), "a refused change copies nothing");
    assert_eq!(storage.recall(PROJECTS_KEY).as_deref(), Some("{broken"));
}

#[test]
fn a_numbered_id_is_never_used_again_after_its_project_was_deleted() {
    let (s, storage) = store();
    let a = s.create("A").unwrap();
    let b = s.create("B").unwrap();
    assert!(s.delete(&b.id));
    assert_eq!(s.create("C").unwrap().id, "p3", "p2 was deleted: its tombstone must not come back to life");
    assert!(s.delete(&a.id));
    // a project the sync document knows of but the list does not
    mark(&*storage, Kind::Project, "p7", true);
    assert_eq!(s.create("D").unwrap().id, "p8");
}

#[test]
fn last_changed_of_the_first_project_counts_bare_keys_and_not_other_projects() {
    let (s, storage) = store();
    storage.set_now(1_000);
    let p1 = s.create("A").unwrap();
    let first = Project {
        id: crate::shared::project_id::FIRST.into(),
        name: "F".into(),
        area: p1.area.clone(),
        created_at: crate::sync::model::stamp(0),
        placeholder: false,
    };
    assert_eq!(last_changed(&*storage, &first), first.created_at, "the p1 project record is not the first project's");
    storage.set_now(2_000);
    mark(&*storage, Kind::Street, "w1~n2~n3", false);
    storage.set_now(4_000);
    mark(&*storage, Kind::Street, &format!("{}:w1~n2~n3", p1.id), false);
    assert_eq!(last_changed(&*storage, &first), crate::sync::model::stamp(2_000));
}

#[test]
fn last_changed_counts_the_projects_own_record() {
    let (s, storage) = store();
    storage.set_now(1_000);
    let a = s.create("A").unwrap();
    storage.set_now(2_000);
    mark(&*storage, Kind::Street, &format!("{}:w1", a.id), false);
    storage.set_now(7_000);
    s.rename(&a.id, "B").unwrap();
    assert_eq!(last_changed(&*storage, &a), crate::sync::model::stamp(7_000));
}

// ---- the streets of a deleted project's area ----

mod freed_streets {
    use std::rc::Rc;

    use cityloom_streetsmodel::Network;

    use crate::city::store::CityStore;
    use crate::map::vm::MapVm;
    use crate::project::context::enter;
    use crate::project::model::Project;
    use crate::project::{ProjectStore, copies};
    use crate::shared::area::Area;
    use crate::shared::ports::{MemoryStorage, Storage, TestPorts, test_ports_full};

    const DATE: &str = "2026-04-23";

    fn rimouski() -> Area {
        Area::new("Rimouski", 48.4502, -68.53).dated(DATE)
    }

    fn keys(area: &Area) -> [String; 3] {
        ["cityloom-network", "cityloom-checksum", "cityloom-context"].map(|base| format!("{base}:{}", area.key()))
    }

    /// What the page of an area keeps: its streets, the checksum of their data and the roads around it.
    fn keep_streets(storage: &Rc<dyn Storage>, area: &Area) {
        let store = CityStore::for_area(storage.clone(), area.clone());
        assert!(store.keep_network_from(&Network::default(), Some("ab12")));
        assert!(store.keep_context(&[vec![[-68.53, 48.45], [-68.52, 48.45]]], Some("ab12")));
    }

    fn kept(storage: &MemoryStorage, area: &Area) -> [bool; 3] {
        keys(area).map(|key| storage.recall(&key).is_some_and(|value| !value.is_empty()))
    }

    fn everything(storage: &MemoryStorage) -> Vec<(String, String)> {
        let mut keys = storage.keys();
        keys.sort();
        keys.into_iter().map(|key| (key.clone(), storage.recall(&key).unwrap_or_default())).collect()
    }

    fn world() -> (TestPorts, ProjectStore) {
        let t = test_ports_full();
        let store = ProjectStore::new(t.ports.storage.clone());
        (t, store)
    }

    /// A project made in `area`, its streets kept.
    fn made(t: &TestPorts, store: &ProjectStore, name: &str, area: &Area) -> Project {
        let project = store.create_in(name, area, "QC").unwrap();
        keep_streets(&t.ports.storage, area);
        project
    }

    #[test]
    fn deleting_the_one_project_of_a_dated_area_frees_its_streets_and_nothing_else() {
        let (t, store) = world();
        let project = made(&t, &store, "A", &rimouski());
        // The same place with other dates, and another place: each keeps what is its own.
        let others = [rimouski().dated("2026-07-01"), Area::new("Chambly", 45.4502, -73.2867), Area::new("Matane", 48.8500, -67.5300).dated(DATE)];
        for area in &others {
            keep_streets(&t.ports.storage, area);
        }
        t.storage.remember("cityloom-lang", "fr");
        let before: Vec<_> = everything(&t.storage).into_iter().filter(|(key, _)| key.contains(':')).collect();
        assert!(store.delete(&project.id));
        assert_eq!(kept(&t.storage, &rimouski()), [false; 3]);
        for (key, value) in before.into_iter().filter(|(key, _)| !keys(&rimouski()).contains(key)) {
            assert_eq!(t.storage.recall(&key), Some(value), "{key}");
        }
        assert_eq!(t.storage.recall("cityloom-lang").as_deref(), Some("fr"));
    }

    #[test]
    fn another_project_of_the_same_area_keeps_the_streets_until_it_goes_too() {
        let (t, store) = world();
        let a = made(&t, &store, "A", &rimouski());
        // Another name for the same position and date is the same area.
        let b = made(&t, &store, "B", &Area::new("Rimouski-Centre", 48.4502, -68.53).dated(DATE));
        assert!(store.delete(&a.id));
        assert_eq!(kept(&t.storage, &rimouski()), [true; 3]);
        assert!(store.delete(&b.id));
        assert_eq!(kept(&t.storage, &rimouski()), [false; 3]);
    }

    #[test]
    fn a_copy_of_a_shared_design_in_the_same_area_keeps_the_streets() {
        let (t, store) = world();
        let project = made(&t, &store, "A", &rimouski());
        copies::keep(&t.ports.storage, "token", "Shared", &rimouski().to_query(), &[]).unwrap();
        assert!(store.delete(&project.id));
        assert_eq!(kept(&t.storage, &rimouski()), [true; 3]);
    }

    #[test]
    fn an_undated_area_s_streets_stay() {
        let (t, store) = world();
        let chambly = Area::new("Chambly", 45.4502, -73.2867);
        let project = made(&t, &store, "A", &chambly);
        assert!(store.delete(&project.id));
        assert_eq!(kept(&t.storage, &chambly), [true; 3]);
    }

    #[test]
    fn a_project_removed_by_the_sync_frees_its_streets() {
        let (t, store) = world();
        let project = made(&t, &store, "A", &rimouski());
        assert!(store.remove_raw(&project.id));
        assert_eq!(kept(&t.storage, &rimouski()), [false; 3]);
    }

    #[test]
    fn a_record_whose_area_cannot_be_read_frees_nothing() {
        let (t, store) = world();
        keep_streets(&t.ports.storage, &rimouski());
        let project = made(&t, &store, "A", &Area::new("Chambly", 45.4502, -73.2867));
        assert!(store.put_raw(Project { area: format!("area=nowhere&data={DATE}"), ..project.clone() }));
        assert!(store.delete(&project.id));
        assert_eq!(kept(&t.storage, &rimouski()), [true; 3]);
    }

    #[test]
    fn a_map_open_on_the_deleted_project_reads_its_city_again_without_failing() {
        let (t, store) = world();
        let project = made(&t, &store, "A", &rimouski());
        assert!(store.open(&project.id));
        let page = enter(t.ports.clone()).unwrap();
        let vm = MapVm::new(page.clone(), crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), "9.9.9");
        assert!(store.delete(&project.id));
        let after = everything(&t.storage);
        // As after the Back button, or another tab's write.
        vm.reload();
        vm.areas().reload();
        let city = CityStore::for_area(page.storage.clone(), rimouski());
        assert_eq!((city.has_network(), city.checksum(), city.context(), city.source_ways().len()), (false, None, None, 0));
        city.open();
        assert_eq!(everything(&t.storage), after, "and nothing is written of the project that is gone");
    }
}

// ---- migration of the work kept before projects existed ----

mod migration {
    use std::cell::Cell;

    use super::super::migrate_legacy;
    use super::*;
    use crate::across::sync_vm::device;
    use crate::city::store::CityStore;
    use crate::shared::area::{Area, default_area};
    use crate::shared::ports::Ports;
    use crate::shared::project_id::FIRST;
    use crate::shared::scoped::SCOPED_KEYS;
    use crate::sync::model::stamp;
    use crate::sync::testing::{ServerSim, T0, ada};

    const NAME: &str = "My first project";

    fn world() -> (Ports, Rc<MemoryStorage>) {
        let (ports, _, storage) = test_ports();
        (ports, storage)
    }

    fn legacy_all(storage: &MemoryStorage) {
        storage.remember("cityloom-edits", "{\"edits\":1}");
        storage.remember("cityloom-edits-damaged", "{not json");
        storage.remember("cityloom-restrictions", "{\"rules\":1}");
        storage.remember("cityloom-restrictions-damaged", "{also not");
        storage.remember("cityloom-area", &default_area().to_query());
    }

    fn snapshot(storage: &MemoryStorage) -> Vec<(String, Option<String>)> {
        let mut keys = storage.keys();
        keys.sort();
        keys.into_iter().map(|k| (k.clone(), storage.recall(&k))).collect()
    }

    fn montreal_elsewhere() -> String {
        Area::new("Verdun", 45.4586, -73.5719).to_query()
    }

    #[test]
    fn legacy_work_moves_into_the_first_project_and_the_old_keys_are_blank() {
        let (ports, storage) = world();
        legacy_all(&storage);
        assert!(migrate_legacy(&ports.storage, NAME));
        let list = ProjectStore::new(ports.storage.clone()).list();
        assert_eq!(list, vec![Project { id: "first".into(), name: NAME.into(), area: default_area().to_query(), created_at: stamp(0), placeholder: false }]);
        assert_eq!(storage.recall("cityloom-edits@first").as_deref(), Some("{\"edits\":1}"));
        assert_eq!(storage.recall("cityloom-edits-damaged@first").as_deref(), Some("{not json"));
        assert_eq!(storage.recall("cityloom-restrictions@first").as_deref(), Some("{\"rules\":1}"));
        assert_eq!(storage.recall("cityloom-restrictions-damaged@first").as_deref(), Some("{also not"));
        assert_eq!(storage.recall("cityloom-area@first"), Some(default_area().to_query()));
        for key in SCOPED_KEYS {
            assert!(storage.recall(key).is_none_or(|v| v.is_empty()), "{key} is blank");
        }
    }

    #[test]
    fn the_stored_area_is_the_projects_when_it_is_in_montreal() {
        let (ports, storage) = world();
        storage.remember("cityloom-edits", "{}");
        storage.remember("cityloom-area", &montreal_elsewhere());
        assert!(migrate_legacy(&ports.storage, NAME));
        assert_eq!(ProjectStore::new(ports.storage.clone()).get(FIRST).unwrap().area, montreal_elsewhere());
        assert_eq!(storage.recall("cityloom-area@first"), Some(montreal_elsewhere()));
    }

    #[test]
    fn restrictions_alone_trigger_the_move() {
        let (ports, storage) = world();
        storage.remember("cityloom-restrictions", "{\"rules\":1}");
        assert!(migrate_legacy(&ports.storage, NAME));
        assert_eq!(storage.recall("cityloom-restrictions@first").as_deref(), Some("{\"rules\":1}"));
        assert_eq!(ProjectStore::new(ports.storage.clone()).get(FIRST).unwrap().area, default_area().to_query());
    }

    #[test]
    fn an_area_alone_creates_nothing() {
        let (ports, storage) = world();
        storage.remember("cityloom-area", &montreal_elsewhere());
        let before = snapshot(&storage);
        assert!(!migrate_legacy(&ports.storage, NAME));
        assert!(ProjectStore::new(ports.storage.clone()).list().is_empty());
        assert_eq!(snapshot(&storage), before);
    }

    #[test]
    fn no_legacy_data_or_only_blank_data_creates_nothing() {
        let (ports, storage) = world();
        assert!(!migrate_legacy(&ports.storage, NAME));
        storage.remember("cityloom-edits", "");
        storage.remember("cityloom-restrictions", "  ");
        let before = snapshot(&storage);
        assert!(!migrate_legacy(&ports.storage, NAME));
        assert_eq!(snapshot(&storage), before);
        assert!(ProjectStore::new(ports.storage.clone()).list().is_empty());
    }

    #[test]
    fn a_second_run_returns_false_and_changes_nothing() {
        let (ports, storage) = world();
        legacy_all(&storage);
        assert!(migrate_legacy(&ports.storage, NAME));
        let before = snapshot(&storage);
        assert!(!migrate_legacy(&ports.storage, NAME));
        assert_eq!(snapshot(&storage), before);
    }

    #[test]
    fn with_a_project_already_listed_a_stray_legacy_key_stays_put() {
        let (ports, storage) = world();
        let s = ProjectStore::new(ports.storage.clone());
        s.create("Mine").unwrap();
        storage.remember("cityloom-edits", "{\"stray\":1}");
        let before = snapshot(&storage);
        assert!(!migrate_legacy(&ports.storage, NAME));
        assert_eq!(snapshot(&storage), before);
        assert_eq!(s.list().len(), 1);
    }

    #[test]
    fn a_real_first_project_takes_the_work_and_keeps_its_record() {
        let (ports, storage) = world();
        let s = ProjectStore::new(ports.storage.clone());
        let named = Project { id: "first".into(), name: "Named".into(), area: montreal_elsewhere(), created_at: stamp(5), placeholder: false };
        s.put_raw(named.clone());
        storage.remember("cityloom-edits", "{\"stray\":1}");
        assert!(migrate_legacy(&ports.storage, NAME));
        assert_eq!(storage.recall("cityloom-edits@first").as_deref(), Some("{\"stray\":1}"));
        assert!(storage.recall("cityloom-edits").is_none_or(|v| v.is_empty()));
        assert_eq!(s.list(), vec![named], "a record the sync brought is the person's: neither renamed nor moved");
    }

    #[test]
    fn an_area_outside_montreal_or_unreadable_is_ignored_and_left_alone() {
        for bad in [Area::new("Berlin", 52.5, 13.4).to_query(), "area=nonsense".to_string(), "sample".to_string()] {
            let (ports, storage) = world();
            storage.remember("cityloom-edits", "{}");
            storage.remember("cityloom-area", &bad);
            assert!(migrate_legacy(&ports.storage, NAME), "{bad}");
            assert_eq!(ProjectStore::new(ports.storage.clone()).get(FIRST).unwrap().area, default_area().to_query(), "{bad}");
            assert_eq!(storage.recall("cityloom-edits@first").as_deref(), Some("{}"));
            assert!(storage.recall("cityloom-area@first").is_none(), "{bad}");
            assert_eq!(storage.recall("cityloom-area").as_deref(), Some(bad.as_str()), "not lost");
        }
    }

    #[test]
    fn a_copy_the_storage_refuses_leaves_everything_in_place_and_the_next_run_finishes() {
        let (ports, storage) = world();
        legacy_all(&storage);
        storage.refuse("cityloom-restrictions@first");
        assert!(!migrate_legacy(&ports.storage, NAME));
        assert!(ProjectStore::new(ports.storage.clone()).list().is_empty(), "no project while the work is not all copied");
        assert_eq!(storage.recall("cityloom-edits").as_deref(), Some("{\"edits\":1}"));
        assert_eq!(storage.recall("cityloom-restrictions").as_deref(), Some("{\"rules\":1}"));
        assert_eq!(storage.recall("cityloom-area"), Some(default_area().to_query()));
        storage.refuse_nothing();
        assert!(migrate_legacy(&ports.storage, NAME));
        assert_eq!(storage.recall("cityloom-restrictions@first").as_deref(), Some("{\"rules\":1}"));
        assert_eq!(storage.recall("cityloom-edits@first").as_deref(), Some("{\"edits\":1}"));
        assert_eq!(ProjectStore::new(ports.storage.clone()).list().len(), 1);
        assert!(storage.recall("cityloom-edits").is_none_or(|v| v.is_empty()));
    }

    #[test]
    fn a_storage_that_refuses_everything_loses_nothing() {
        let (ports, storage) = world();
        legacy_all(&storage);
        storage.blocked(true);
        let before = snapshot(&storage);
        assert!(!migrate_legacy(&ports.storage, NAME));
        assert_eq!(snapshot(&storage), before);
    }

    #[test]
    fn a_list_that_cannot_be_kept_leaves_the_legacy_keys_and_the_next_run_finishes() {
        let (ports, storage) = world();
        legacy_all(&storage);
        storage.refuse(PROJECTS_KEY);
        assert!(!migrate_legacy(&ports.storage, NAME));
        assert_eq!(storage.recall("cityloom-edits").as_deref(), Some("{\"edits\":1}"));
        assert!(storage.recall(PROJECTS_KEY).is_none());
        storage.refuse_nothing();
        assert!(migrate_legacy(&ports.storage, NAME));
        assert_eq!(storage.recall("cityloom-edits@first").as_deref(), Some("{\"edits\":1}"));
        assert_eq!(ProjectStore::new(ports.storage.clone()).list().len(), 1);
    }

    #[test]
    fn an_old_key_the_storage_will_not_blank_is_reported_and_the_work_is_in_the_project() {
        let (ports, storage) = world();
        legacy_all(&storage);
        storage.refuse("cityloom-edits");
        assert!(!migrate_legacy(&ports.storage, NAME));
        assert_eq!(storage.recall("cityloom-edits@first").as_deref(), Some("{\"edits\":1}"));
        assert_eq!(ProjectStore::new(ports.storage.clone()).list().len(), 1);
    }

    #[test]
    fn a_damaged_or_newer_list_is_not_touched_and_nothing_moves() {
        for raw in ["{not json", "{\"version\":99,\"projects\":[]}"] {
            let (ports, storage) = world();
            legacy_all(&storage);
            storage.remember(PROJECTS_KEY, raw);
            let before = snapshot(&storage);
            assert!(!migrate_legacy(&ports.storage, NAME), "{raw}");
            assert_eq!(snapshot(&storage), before, "{raw}");
        }
    }

    /// A document of this version with the given street records, as the sync or an editor writes it.
    fn edits_doc(streets: &[(&str, &str)]) -> String {
        let mut draft = crate::city::edits::Draft::new();
        for (key, v) in streets {
            assert!(draft.put_raw(crate::city::edits::STREETS, key, serde_json::json!({ "v": v })));
        }
        draft.to_json()
    }

    fn street_of(storage: &MemoryStorage, key: &str, id: &str) -> Option<String> {
        let draft = crate::city::edits::draft(storage.recall(key).as_deref()).ok()?;
        draft.get_raw(crate::city::edits::STREETS, id)?["v"].as_str().map(str::to_string)
    }

    #[test]
    fn pulled_rows_and_legacy_work_are_merged_record_by_record() {
        let (ports, storage) = world();
        let s = ProjectStore::new(ports.storage.clone());
        // the sync pulled server rows into a placeholder `first` before the legacy work was moved
        assert!(s.ensure(FIRST));
        storage.remember("cityloom-edits@first", &edits_doc(&[("shared", "pulled"), ("settled", "pulled"), ("only-pulled", "pulled")]));
        storage.remember("cityloom-edits", &edits_doc(&[("shared", "legacy"), ("settled", "legacy"), ("only-legacy", "legacy")]));
        // an unsent local edit of `shared` and of `only-legacy`; `settled` was synced
        assert!(mark(&*ports.storage, Kind::Street, "shared", false));
        assert!(mark(&*ports.storage, Kind::Street, "only-legacy", false));
        assert!(migrate_legacy(&ports.storage, NAME));
        let kept = "cityloom-edits@first";
        assert_eq!(street_of(&storage, kept, "shared").as_deref(), Some("legacy"), "the pending local edit wins");
        assert_eq!(street_of(&storage, kept, "settled").as_deref(), Some("pulled"), "no pending edit: the pulled one stands");
        assert_eq!(street_of(&storage, kept, "only-pulled").as_deref(), Some("pulled"));
        assert_eq!(street_of(&storage, kept, "only-legacy").as_deref(), Some("legacy"), "nothing stranded");
        assert!(storage.recall("cityloom-edits").is_none_or(|v| v.is_empty()));
        assert!(!s.get(FIRST).unwrap().placeholder);
    }

    /// An older build's tab kept the records it pulled from project p-abc under their wire keys (`p-abc:w1`) in the
    /// old document; in `first` they would travel as p-abc's own. They are p-abc's, on the server: they are dropped.
    #[test]
    fn records_another_project_left_in_the_old_documents_do_not_move_into_the_first() {
        for pulled_first in [false, true] {
            let (ports, storage) = world();
            let s = ProjectStore::new(ports.storage.clone());
            let scoped: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(ports.storage.clone(), FIRST));
            if pulled_first {
                assert!(s.ensure(FIRST));
                storage.remember("cityloom-edits@first", &edits_doc(&[("pulled", "pulled")]));
                assert!(crate::restriction::store::RestrictionStore::new(scoped.clone()).put_raw("r-pulled", serde_json::json!({ "v": "pulled" })));
            }
            storage.remember("cityloom-edits", &edits_doc(&[("w1", "legacy"), ("p-abc:w1", "p-abc's")]));
            let legacy = crate::restriction::store::RestrictionStore::new(ports.storage.clone());
            for id in ["r-1", "p-abc:r-2"] {
                assert!(legacy.put_raw(id, serde_json::json!({ "v": "legacy" })));
            }
            assert!(migrate_legacy(&ports.storage, NAME), "{pulled_first}");
            let kept = "cityloom-edits@first";
            assert_eq!(street_of(&storage, kept, "w1").as_deref(), Some("legacy"), "{pulled_first}");
            assert_eq!(street_of(&storage, kept, "p-abc:w1"), None, "{pulled_first}");
            let rules = crate::restriction::store::RestrictionStore::new(scoped);
            assert!(rules.raw("r-1").is_some(), "{pulled_first}");
            assert!(rules.raw("p-abc:r-2").is_none(), "{pulled_first}");
            assert!(storage.recall("cityloom-edits").is_none_or(|v| v.is_empty()));
        }
    }

    #[test]
    fn rules_are_merged_by_id_the_same_way() {
        let (ports, storage) = world();
        let s = ProjectStore::new(ports.storage.clone());
        assert!(s.ensure(FIRST));
        let scoped: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(ports.storage.clone(), FIRST));
        let pulled = crate::restriction::store::RestrictionStore::new(scoped.clone());
        let legacy = crate::restriction::store::RestrictionStore::new(ports.storage.clone());
        for id in ["r-shared", "r-settled", "r-pulled"] {
            assert!(pulled.put_raw(id, serde_json::json!({ "v": "pulled" })));
        }
        for id in ["r-shared", "r-settled", "r-legacy"] {
            assert!(legacy.put_raw(id, serde_json::json!({ "v": "legacy" })));
        }
        assert!(mark(&*ports.storage, Kind::Rule, "r-shared", false));
        assert!(mark(&*ports.storage, Kind::Rule, "r-legacy", false));
        assert!(migrate_legacy(&ports.storage, NAME));
        let v = |id: &str| pulled.raw(id).map(|r| r["v"].clone());
        assert_eq!(v("r-shared"), Some("legacy".into()));
        assert_eq!(v("r-settled"), Some("pulled".into()));
        assert_eq!(v("r-pulled"), Some("pulled".into()));
        assert_eq!(v("r-legacy"), Some("legacy".into()));
        assert!(storage.recall("cityloom-restrictions").is_none_or(|x| x.is_empty()));
    }

    #[test]
    fn a_scoped_area_key_is_left_as_it_is_and_the_project_s_record_names_the_legacy_area() {
        let (ports, storage) = world();
        let s = ProjectStore::new(ports.storage.clone());
        assert!(s.ensure(FIRST));
        storage.remember("cityloom-edits", &edits_doc(&[("a", "x")]));
        storage.remember("cityloom-area@first", &default_area().to_query());
        storage.remember("cityloom-area", &montreal_elsewhere());
        assert!(migrate_legacy(&ports.storage, NAME));
        assert_eq!(storage.recall("cityloom-area@first"), Some(default_area().to_query()), "the key is not written over");
        assert_eq!(s.get(FIRST).unwrap().area, montreal_elsewhere(), "the record, which the pages open, names the legacy area");
        let scoped = crate::shared::scoped::ScopedStorage::new(ports.storage.clone(), FIRST);
        assert_eq!(crate::project::context::area_of(&scoped).map(|a| a.to_query()), Some(montreal_elsewhere()));
    }

    #[test]
    fn a_scoped_document_that_cannot_be_merged_leaves_everything_and_the_project_unlisted() {
        let newer = "{\"version\":99,\"streets\":{}}";
        for scoped in ["{not json", newer] {
            let (ports, storage) = world();
            let s = ProjectStore::new(ports.storage.clone());
            assert!(s.ensure(FIRST));
            storage.remember("cityloom-edits@first", scoped);
            storage.remember("cityloom-edits", &edits_doc(&[("a", "x")]));
            storage.remember("cityloom-restrictions", "{\"rules\":1}");
            let before = snapshot(&storage);
            assert!(!migrate_legacy(&ports.storage, NAME), "{scoped}");
            assert_eq!(snapshot(&storage), before, "{scoped}: nothing written, nothing blanked");
            assert!(s.get(FIRST).unwrap().placeholder, "{scoped}: still a placeholder, so a later run can retry");
        }
    }

    #[test]
    fn a_legacy_document_that_cannot_be_read_is_not_merged_over_a_pulled_one() {
        let (ports, storage) = world();
        let s = ProjectStore::new(ports.storage.clone());
        assert!(s.ensure(FIRST));
        storage.remember("cityloom-edits@first", &edits_doc(&[("a", "pulled")]));
        storage.remember("cityloom-edits", "{not json");
        let before = snapshot(&storage);
        assert!(!migrate_legacy(&ports.storage, NAME));
        assert_eq!(snapshot(&storage), before);
    }

    /// A storage that says it kept `key` and keeps something else.
    struct Lying {
        inner: Rc<MemoryStorage>,
        key: &'static str,
    }

    impl Storage for Lying {
        fn recall(&self, key: &str) -> Option<String> {
            self.inner.recall(key)
        }
        fn remember(&self, key: &str, value: &str) -> bool {
            self.inner.remember(key, if key == self.key && !value.is_empty() { "garbage" } else { value })
        }
        fn keys(&self) -> Vec<String> {
            self.inner.keys()
        }
        fn now_ms(&self) -> u64 {
            self.inner.now_ms()
        }
        fn random_hex(&self) -> Option<String> {
            self.inner.random_hex()
        }
        fn identity(&self) -> usize {
            self.inner.identity()
        }
    }

    #[test]
    fn a_copy_that_reads_back_differently_is_undone_so_the_next_run_is_not_blocked() {
        let (_, storage) = world();
        legacy_all(&storage);
        let lying: Rc<dyn Storage> = Rc::new(Lying { inner: storage.clone(), key: "cityloom-restrictions@first" });
        assert!(!migrate_legacy(&lying, NAME));
        assert!(storage.recall("cityloom-restrictions@first").is_none_or(|v| v.is_empty()), "the bad copy is not left behind");
        assert_eq!(storage.recall("cityloom-restrictions").as_deref(), Some("{\"rules\":1}"));
        assert!(ProjectStore::new(lying.clone()).list().is_empty());
        let honest: Rc<dyn Storage> = storage.clone();
        assert!(migrate_legacy(&honest, NAME));
        assert_eq!(storage.recall("cityloom-restrictions@first").as_deref(), Some("{\"rules\":1}"));
    }

    #[test]
    fn a_conflicting_salvage_copy_is_left_alone_and_reported() {
        let (ports, storage) = world();
        legacy_all(&storage);
        storage.remember("cityloom-edits-damaged@first", "{older damaged");
        assert!(!migrate_legacy(&ports.storage, NAME));
        assert_eq!(storage.recall("cityloom-edits-damaged@first").as_deref(), Some("{older damaged"));
        assert_eq!(storage.recall("cityloom-edits-damaged").as_deref(), Some("{not json"));
        assert_eq!(storage.recall("cityloom-edits@first").as_deref(), Some("{\"edits\":1}"), "the rest moved");
    }

    #[test]
    fn a_copy_an_earlier_run_made_is_recognised_and_the_old_key_blanked() {
        let (ports, storage) = world();
        storage.remember("cityloom-edits", "{\"edits\":1}");
        storage.remember("cityloom-edits@first", "{\"edits\":1}");
        assert!(migrate_legacy(&ports.storage, NAME));
        assert!(storage.recall("cityloom-edits").is_none_or(|v| v.is_empty()));
        assert_eq!(storage.recall("cityloom-edits@first").as_deref(), Some("{\"edits\":1}"));
    }

    #[test]
    fn a_placeholder_first_the_sync_made_is_adopted() {
        let (ports, storage) = world();
        storage.set_now(777_000);
        let s = ProjectStore::new(ports.storage.clone());
        assert!(s.ensure(FIRST));
        assert!(s.get(FIRST).unwrap().placeholder);
        // a pulled bare-key record landed in the project; this device also has legacy work
        storage.remember("cityloom-edits", "{\"edits\":1}");
        assert!(migrate_legacy(&ports.storage, NAME));
        assert_eq!(
            s.list(),
            vec![Project { id: "first".into(), name: NAME.into(), area: default_area().to_query(), created_at: stamp(0), placeholder: false }]
        );
        assert_eq!(storage.recall("cityloom-edits@first").as_deref(), Some("{\"edits\":1}"));
        assert!(storage.recall("cityloom-edits").is_none_or(|v| v.is_empty()));
        assert!(entry_of(&storage, &Id::new(Kind::Project, "first")).is_some_and(|e| e.pending), "now sent");
    }

    #[test]
    fn a_placeholder_alone_does_not_start_a_migration_and_another_placeholder_is_not_adopted() {
        let (ports, _) = world();
        let s = ProjectStore::new(ports.storage.clone());
        assert!(s.ensure(FIRST));
        assert!(!migrate_legacy(&ports.storage, NAME), "no legacy data");
        assert!(s.get(FIRST).unwrap().placeholder);
        let (ports, storage2) = world();
        let s = ProjectStore::new(ports.storage.clone());
        assert!(s.ensure("p1"));
        storage2.remember("cityloom-edits", "{}");
        assert!(!migrate_legacy(&ports.storage, NAME));
        assert_eq!(storage2.recall("cityloom-edits").as_deref(), Some("{}"));
    }

    fn legacy_street(d: &crate::sync::testing::Device, by: i32) -> String {
        let store = CityStore::sample(d.ports.storage.clone());
        let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
        s.segments[0].width_mm -= by;
        s.segments[1].width_mm += by;
        assert!(store.write_street(1, s));
        store.open().street_record(1).unwrap().0
    }

    /// Edits street `edge` as an editor of a build from before projects did: under the bare keys, marked pending.
    fn legacy_edit(d: &crate::sync::testing::Device, edge: u32, by: i32) -> String {
        let store = CityStore::sample(d.ports.storage.clone());
        let mut s = store.open().street_editor(edge, 0).unwrap().snapshot();
        s.segments[0].width_mm -= by;
        s.segments[1].width_mm += by;
        assert!(store.write_street(edge, s));
        store.open().street_record(edge).unwrap().0
    }

    #[test]
    fn legacy_work_with_a_pending_entry_synced_before_the_migration_sends_no_removal_and_goes_up_after_it() {
        crate::sync::hub::reset();
        let server = ServerSim::new();
        let d = device(&server, T0 + 100_000);
        let key = legacy_edit(&d, 1, 100);
        assert!(entry_of(&d.storage, &Id::new(Kind::Street, &key)).is_some_and(|e| e.pending), "the old build marked it");
        // a page that syncs (the Account page) before the home page has moved the work
        d.vm.known(&ada());
        assert_eq!(server.tombstones(), 0, "the work is still under the old keys: nothing may go up as a removal");
        assert!(!server.live().contains(&format!("street/{key}")));
        assert!(migrate_legacy(&d.ports.storage, NAME));
        d.storage.set_now(T0 + 200_000);
        d.vm.sync();
        assert_eq!(server.tombstones(), 0);
        assert!(server.live().contains(&format!("street/{key}")), "{:?}", server.live());
        assert!(server.row("street", &key).is_some_and(|r| r.edited_at == stamp(T0 + 100_000)), "with the time it was edited");
    }

    /// The move failed (a full storage refused the copy) and a sync then brought another project, so the move can no
    /// longer run and the places are no longer paused: what the old document still holds must not go up as a removal.
    #[test]
    fn work_left_under_the_old_keys_after_a_failed_move_never_goes_up_as_a_removal() {
        crate::sync::hub::reset();
        let server = ServerSim::new();
        let laptop = device(&server, T0 + 50_000);
        ProjectStore::new(laptop.ports.storage.clone()).create("Plateau").unwrap();
        laptop.vm.known(&ada());
        let phone = device(&server, T0 + 100_000);
        let held = legacy_kinds(&phone);
        phone.storage.refuse("cityloom-edits@first");
        assert!(!migrate_legacy(&phone.ports.storage, NAME));
        phone.vm.known(&ada());
        assert!(ProjectStore::new(phone.ports.storage.clone()).list().iter().any(|p| p.id != FIRST), "another project came down");
        assert_eq!(server.tombstones(), 0, "{:?}", server.live());
        for id in &held {
            assert!(entry_of(&phone.storage, id).is_some_and(|e| e.pending && !e.deleted), "{} still waits", id.name());
        }
        // nor as the page is left
        phone.vm.leave();
        assert_eq!(server.tombstones(), 0, "{:?}", server.live());
        for id in &held {
            assert!(entry_of(&phone.storage, id).is_some_and(|e| e.pending), "{}", id.name());
        }
    }

    /// Work of each kind an older build kept under the bare keys and marked: a street, a junction, a rule and the area.
    fn legacy_kinds(d: &crate::sync::testing::Device) -> Vec<Id> {
        let street = legacy_edit(d, 1, 100);
        let mut draft = crate::city::edits::draft(d.storage.recall("cityloom-edits").as_deref()).unwrap();
        assert!(draft.put_raw(crate::city::edits::JUNCTIONS, "n7", serde_json::json!({ "v": "legacy" })));
        d.storage.remember("cityloom-edits", &draft.to_json());
        assert!(mark(&*d.ports.storage, Kind::Junction, "n7", false));
        let ring = serde_json::json!([[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]]);
        let rule = serde_json::json!({"name": "R", "rule": {"kind": "car_free"}, "ring": ring});
        assert!(crate::restriction::store::RestrictionStore::new(d.ports.storage.clone()).put_raw("r-legacy", rule));
        assert!(mark(&*d.ports.storage, Kind::Rule, "r-legacy", false));
        d.storage.remember("cityloom-area", &default_area().to_query());
        assert!(mark(&*d.ports.storage, Kind::Area, crate::sync::model::AREA_RECORD, false));
        vec![
            Id::new(Kind::Street, &street),
            Id::new(Kind::Junction, "n7"),
            Id::new(Kind::Rule, "r-legacy"),
            Id::new(Kind::Area, crate::sync::model::AREA_RECORD),
        ]
    }

    /// The move failed, the first project and another came down, and the person deletes the first: what the first held
    /// goes as removals, the work still under the old keys stays waiting.
    #[test]
    fn deleting_the_first_project_after_a_failed_move_leaves_the_old_work_waiting() {
        crate::sync::hub::reset();
        let server = ServerSim::new();
        let laptop = device(&server, T0 + 50_000);
        let laptop_key = legacy_edit(&laptop, 2, 150);
        assert!(migrate_legacy(&laptop.ports.storage, NAME));
        ProjectStore::new(laptop.ports.storage.clone()).create("Plateau").unwrap();
        laptop.vm.known(&ada());
        let phone = device(&server, T0 + 100_000);
        let phone_key = legacy_edit(&phone, 1, 100);
        phone.storage.refuse("cityloom-edits@first");
        assert!(!migrate_legacy(&phone.ports.storage, NAME));
        phone.storage.refuse_nothing();
        phone.vm.known(&ada());
        let store = ProjectStore::new(phone.ports.storage.clone());
        assert!(store.get(FIRST).is_some() && store.list().len() == 2, "{:?}", store.list());
        phone.storage.set_now(T0 + 200_000);
        assert!(store.delete(FIRST));
        phone.vm.sync();
        assert!(!server.live().contains(&format!("street/{laptop_key}")), "the first project's street went as a removal");
        assert!(server.row("street", &laptop_key).is_some());
        assert!(server.row("street", &phone_key).is_none(), "the old work did not go up, as a removal or otherwise");
        assert!(entry_of(&phone.storage, &Id::new(Kind::Street, &phone_key)).is_some_and(|e| e.pending));
    }

    /// The move leaves an area outside Montreal under the bare key on purpose: it is no unfinished move, and deleting
    /// the first project sends the area's removal.
    #[test]
    fn an_area_the_move_leaves_behind_does_not_hold_back_the_removal_of_the_first_project_s_area() {
        crate::sync::hub::reset();
        let server = ServerSim::new();
        let d = device(&server, T0 + 100_000);
        legacy_edit(&d, 1, 100);
        d.storage.remember("cityloom-area", &Area::new("Berlin", 52.5, 13.4).to_query());
        let area = Id::new(Kind::Area, crate::sync::model::AREA_RECORD);
        assert!(mark(&*d.ports.storage, area.kind, &area.key, false));
        assert!(migrate_legacy(&d.ports.storage, NAME));
        assert!(d.storage.recall("cityloom-area").is_some_and(|a| !a.is_empty()), "left where it was");
        d.vm.known(&ada());
        d.storage.set_now(T0 + 200_000);
        assert!(ProjectStore::new(d.ports.storage.clone()).delete(FIRST));
        d.vm.sync();
        assert!(server.row("area", &area.key).is_some(), "{:?}", server.live());
        assert!(!server.live().contains(&area.name()));
        assert!(entry_of(&d.storage, &area).is_some_and(|e| !e.pending), "sent");
    }

    /// A record the old document no longer holds was removed: its removal goes up, the old document notwithstanding.
    #[test]
    fn a_record_the_old_document_no_longer_holds_is_sent_as_a_removal() {
        crate::sync::hub::reset();
        let server = ServerSim::new();
        let d = device(&server, T0 + 100_000);
        ProjectStore::new(d.ports.storage.clone()).create("Plateau").unwrap();
        let kept = legacy_edit(&d, 1, 100);
        assert!(mark(&*d.ports.storage, Kind::Street, "w-gone", true));
        d.vm.known(&ada());
        assert_eq!(server.tombstones(), 1, "{:?}", server.live());
        assert!(server.row("street", "w-gone").is_some());
        assert!(!server.live().contains(&format!("street/{kept}")));
        assert!(entry_of(&d.storage, &Id::new(Kind::Street, &kept)).is_some_and(|e| e.pending), "the old document's still waits");
    }

    #[test]
    fn a_real_first_project_pulled_before_the_migration_still_takes_the_legacy_work() {
        crate::sync::hub::reset();
        let server = ServerSim::new();
        // the laptop moved its work and sent its first project
        let laptop = device(&server, T0 + 100_000);
        let laptop_key = legacy_edit(&laptop, 1, 100);
        assert!(migrate_legacy(&laptop.ports.storage, "Laptop's name"));
        laptop.vm.known(&ada());
        assert!(server.live().contains(&"project/first".to_string()));
        // the phone, still holding work from before projects, syncs first and pulls that project
        let phone = device(&server, T0 + 200_000);
        let phone_key = legacy_edit(&phone, 2, 150);
        phone.vm.known(&ada());
        let pulled = ProjectStore::new(phone.ports.storage.clone()).get(FIRST).expect("the project came down");
        assert!(!pulled.placeholder);
        let places = |d: &crate::sync::testing::Device| crate::project::store::records(&d.ports.storage, FIRST);
        assert!(!places(&phone).contains(&(Kind::Street, laptop_key.clone())), "the places wait for the move");
        assert!(migrate_legacy(&phone.ports.storage, NAME), "a real first project does not strand the old work");
        assert!(places(&phone).contains(&(Kind::Street, phone_key.clone())), "{:?}", places(&phone));
        assert!(phone.storage.recall("cityloom-edits").is_none_or(|v| v.is_empty()));
        assert_eq!(ProjectStore::new(phone.ports.storage.clone()).get(FIRST).unwrap().name, "Laptop's name", "the pulled record stands");
        phone.storage.set_now(T0 + 300_000);
        phone.vm.sync();
        assert!(server.live().contains(&format!("street/{phone_key}")), "{:?}", server.live());
        assert!(places(&phone).contains(&(Kind::Street, laptop_key.clone())), "the laptop's place came down once the move was made");
        assert_eq!(server.tombstones(), 0);
    }

    fn first_width(d: &crate::sync::testing::Device) -> i32 {
        let scoped: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(d.ports.storage.clone(), FIRST));
        CityStore::sample(scoped).open().street_editor(1, 0).unwrap().snapshot().segments[0].width_mm
    }

    #[test]
    fn migration_creates_no_entry_for_the_records_it_moves_and_leaves_them_to_the_claim() {
        let (ports, storage) = world();
        storage.set_now(9_000_000);
        let store = CityStore::sample(ports.storage.clone());
        let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(store.write_street(1, s));
        let street = store.open().street_record(1).unwrap().0;
        storage.remember("cityloom-area", &default_area().to_query());
        // work an older build wrote with no mark
        storage.remember(crate::sync::model::SYNC_KEY, "");
        assert!(migrate_legacy(&ports.storage, NAME));
        for id in [Id::new(Kind::Street, &street), Id::new(Kind::Area, crate::sync::model::AREA_RECORD)] {
            assert!(entry_of(&storage, &id).is_none(), "{} left for the claim, which keeps its own time", id.name());
        }
        let project = entry_of(&storage, &Id::new(Kind::Project, "first")).expect("the project is claimed");
        assert!(project.pending && !project.deleted);
        assert_eq!(project.edited_at, stamp(0), "older than any real edit or rename of it");
    }

    #[test]
    fn a_synced_records_entry_is_untouched_by_the_migration() {
        let (ports, storage) = world();
        storage.set_now(9_000_000);
        let store = CityStore::sample(ports.storage.clone());
        let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(store.write_street(1, s));
        let id = Id::new(Kind::Street, &store.open().street_record(1).unwrap().0);
        let mut doc = crate::sync::model::open(&*storage).unwrap();
        let synced = crate::sync::model::Entry { edited_at: stamp(1_000), pending: false, deleted: false, rev: 4, blocked: false };
        doc.records.insert(id.name(), synced.clone());
        assert!(crate::sync::model::save(&*storage, &doc));
        assert!(migrate_legacy(&ports.storage, NAME));
        assert_eq!(entry_of(&storage, &id), Some(synced));
    }

    #[test]
    fn the_project_is_claimed_only_where_the_sync_document_has_no_entry_for_it() {
        let (ports, storage) = world();
        storage.set_now(9_000_000);
        storage.remember("cityloom-edits", "{}");
        let id = Id::new(Kind::Project, "first");
        let mut doc = crate::sync::model::open(&*storage).unwrap();
        let renamed = crate::sync::model::Entry { edited_at: stamp(5_000_000), pending: false, deleted: false, rev: 3, blocked: false };
        doc.records.insert(id.name(), renamed.clone());
        assert!(crate::sync::model::save(&*storage, &doc));
        assert!(migrate_legacy(&ports.storage, NAME));
        assert_eq!(entry_of(&storage, &id), Some(renamed), "a rename or a pulled record keeps its entry");
    }

    #[test]
    fn a_newer_edit_made_elsewhere_stands_on_both_devices_after_the_migration() {
        crate::sync::hub::reset();
        let server = ServerSim::new();
        let laptop = device(&server, T0 + 100_000);
        let phone = device(&server, T0 + 100_000);
        // both worked before projects and had synced: the street is the same, the phone's entry says so
        let key = legacy_street(&laptop, 100);
        assert_eq!(legacy_street(&phone, 100), key);
        // the laptop moves its work and sends it (a sync waits for the move: `legacy_waiting`)
        assert!(migrate_legacy(&laptop.ports.storage, NAME));
        laptop.vm.known(&ada());
        let row = server.row("street", &key).unwrap();
        let mut doc = crate::sync::model::open(&*phone.storage).unwrap();
        doc.user = Some("ada".into());
        doc.epoch = Some("e1".into());
        doc.rev = row.rev;
        let id = Id::new(Kind::Street, &key);
        doc.records
            .insert(id.name(), crate::sync::model::Entry { edited_at: row.edited_at.clone(), pending: false, deleted: false, rev: row.rev, blocked: false });
        assert!(crate::sync::model::save(&*phone.storage, &doc));
        // the laptop edits the street later and sends it
        laptop.storage.set_now(T0 + 150_000);
        let scoped: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(laptop.ports.storage.clone(), FIRST));
        let store = CityStore::sample(scoped);
        let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(store.write_street(1, s));
        laptop.vm.sync();
        let newer = first_width(&laptop);
        // the phone migrates later, with its stale copy, and syncs
        phone.storage.set_now(T0 + 300_000);
        assert!(migrate_legacy(&phone.ports.storage, NAME));
        phone.vm.known(&ada());
        laptop.vm.sync();
        assert_eq!(first_width(&phone), newer, "the laptop's later edit reached the phone");
        assert_eq!(first_width(&laptop), newer, "and was not overwritten by the phone's stale copy");
    }

    #[test]
    fn two_devices_that_migrate_apart_end_with_one_first_project_and_no_duplicate_places() {
        crate::sync::hub::reset();
        let server = ServerSim::new();
        let laptop = device(&server, T0 + 100_000);
        let phone = device(&server, T0 + 200_000);
        let mut keys = Vec::new();
        for (d, by) in [(&laptop, 100), (&phone, 150)] {
            let store = CityStore::sample(d.ports.storage.clone());
            let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
            s.segments[0].width_mm -= by;
            s.segments[1].width_mm += by;
            assert!(store.write_street(1, s));
            keys.push(store.open().street_record(1).unwrap().0);
            d.storage.remember("cityloom-area", &default_area().to_query());
        }
        assert_eq!(keys[0], keys[1]);
        assert!(migrate_legacy(&laptop.ports.storage, NAME));
        assert!(migrate_legacy(&phone.ports.storage, NAME));
        laptop.vm.known(&ada());
        let report = Rc::new(Cell::new(crate::sync::model::Report::default()));
        let r = report.clone();
        phone.vm.enable("ada", Box::new(move |x| r.set(x)));
        assert!(report.get().ok);
        laptop.vm.sync();
        let mut live = server.live();
        live.sort();
        assert_eq!(live, [format!("area/{}", crate::sync::model::AREA_RECORD), "project/first".to_string(), format!("street/{}", keys[0])]);
        for d in [&laptop, &phone] {
            let list = ProjectStore::new(d.ports.storage.clone()).list();
            assert_eq!(list.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["first"]);
            assert!(!list[0].placeholder);
            let streets = crate::project::store::records(&d.ports.storage, FIRST).into_iter().filter(|(k, _)| *k == Kind::Street).count();
            assert_eq!(streets, 1);
            assert!(d.storage.recall("cityloom-edits").is_none_or(|v| v.is_empty()));
        }
        // the later edit won on both
        let w = |d: &crate::sync::testing::Device| {
            let scoped: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(d.ports.storage.clone(), FIRST));
            CityStore::sample(scoped).open().street_editor(1, 0).unwrap().snapshot().segments[0].width_mm
        };
        assert_eq!(w(&laptop), w(&phone));
    }
}

mod context {
    use crate::project::context::{MISSING_HREF, Resolved, enter, leave_when_removed, open_page, resolve};
    use crate::project::{LAST_KEY, Project, ProjectStore};
    use crate::shared::ports::{Storage, TestPorts, test_ports_full};
    use crate::sync::hub;
    use crate::sync::model::{Change, Id, Kind, Origin, stamp};

    /// A browser with the projects `first` and `p1`.
    fn two_projects() -> TestPorts {
        let t = test_ports_full();
        let store = ProjectStore::new(t.ports.storage.clone());
        let first = Project {
            id: "first".into(),
            name: "First".into(),
            area: crate::shared::area::default_area().to_query(),
            created_at: stamp(0),
            placeholder: false,
        };
        assert!(store.put_raw(first));
        assert_eq!(store.create("Plateau").unwrap().id, "p1");
        t
    }

    #[test]
    fn the_project_the_address_names_is_opened() {
        let t = two_projects();
        assert_eq!(resolve(&t.ports.storage, "?project=p1"), Resolved::Project("p1".into()));
        assert_eq!(resolve(&t.ports.storage, "street=7&project=p1"), Resolved::Project("p1".into()));
    }

    #[test]
    fn a_project_that_is_not_here_is_missing_even_when_another_was_opened_last() {
        let t = two_projects();
        assert!(ProjectStore::new(t.ports.storage.clone()).open("first"));
        assert_eq!(resolve(&t.ports.storage, "?project=zzz"), Resolved::Missing);
        assert_eq!(resolve(&t.ports.storage, "?street=7&project="), Resolved::Missing);
        assert_eq!(resolve(&t.ports.storage, "?street=7&project"), Resolved::Missing);
    }

    #[test]
    fn with_no_project_named_the_one_opened_last_is_opened() {
        let t = two_projects();
        assert!(ProjectStore::new(t.ports.storage.clone()).open("first"));
        assert_eq!(resolve(&t.ports.storage, ""), Resolved::Project("first".into()));
        assert_eq!(resolve(&t.ports.storage, "?street=7"), Resolved::Project("first".into()));
    }

    #[test]
    fn with_no_project_named_and_none_opened_it_is_missing() {
        let t = two_projects();
        assert_eq!(resolve(&t.ports.storage, ""), Resolved::Missing);
        // one opened last and deleted since is none
        t.storage.remember(LAST_KEY, "p9");
        assert_eq!(resolve(&t.ports.storage, "?street=7"), Resolved::Missing);
    }

    #[test]
    fn entering_a_project_scopes_the_storage_and_remembers_it() {
        let t = two_projects();
        *t.page.path.borrow_mut() = "/street.html?street=7&project=p1".into();
        let ports = enter(t.ports.clone()).expect("p1 is here");
        assert_eq!(ports.storage.project().as_deref(), Some("p1"));
        assert_eq!(t.storage.recall(LAST_KEY).as_deref(), Some("p1"));
        assert!(t.navigator.take().is_empty());
        ports.storage.remember("cityloom-edits", "x");
        assert_eq!(t.storage.recall("cityloom-edits@p1").as_deref(), Some("x"));
        assert_eq!(t.storage.recall("cityloom-edits"), None);
    }

    #[test]
    fn a_page_for_a_deleted_project_goes_to_the_list_and_writes_nothing() {
        let t = two_projects();
        assert!(ProjectStore::new(t.ports.storage.clone()).delete("p1"));
        let before: Vec<(String, Option<String>)> = t.storage.keys().into_iter().map(|k| (k.clone(), t.storage.recall(&k))).collect();
        *t.page.path.borrow_mut() = "/street.html?street=7&project=p1".into();
        assert!(enter(t.ports.clone()).is_none());
        assert_eq!(t.navigator.take_replaced(), [MISSING_HREF]);
        let after: Vec<(String, Option<String>)> = t.storage.keys().into_iter().map(|k| (k.clone(), t.storage.recall(&k))).collect();
        assert_eq!(after, before, "nothing is written");
    }

    /// Another tab deletes the project (no sync tells this one): the editor still open here must not bring it back with
    /// its next flush, neither its documents nor a mark.
    #[test]
    fn a_page_whose_project_another_tab_deleted_writes_and_marks_nothing() {
        use crate::project::context::peek;
        let t = two_projects();
        *t.page.path.borrow_mut() = "/street.html?street=7&project=p1".into();
        let page = open_page(t.ports.clone()).expect("p1 is here");
        let look = peek(t.ports.clone()).expect("p1 is here");
        let edits = crate::city::edits::EDITS_KEY;
        assert!(page.storage.remember(edits, "{\"version\":5}"), "while the project is here the page keeps its work");
        // the other tab: its own handle on the same browser storage
        let other: std::rc::Rc<dyn Storage> = t.storage.clone();
        assert!(ProjectStore::new(other).delete("p1"));
        let before: Vec<(String, Option<String>)> = t.storage.keys().into_iter().map(|k| (k.clone(), t.storage.recall(&k))).collect();
        for ports in [&page, &look] {
            assert!(!ports.storage.remember(edits, "{\"version\":5,\"streets\":{}}"));
            assert!(!crate::sync::model::mark(&*ports.storage, Kind::Street, "w1", false));
        }
        let after: Vec<(String, Option<String>)> = t.storage.keys().into_iter().map(|k| (k.clone(), t.storage.recall(&k))).collect();
        assert_eq!(after, before, "nothing written, nothing marked");
        let doc = crate::sync::model::open(&*t.storage).unwrap();
        assert!(doc.entry(&Id::new(Kind::Street, "p1:w1")).is_none());
    }

    /// A page whose address says `view=1` shows its project read-only: the page, a look at it and its editors can read the
    /// project and keep nothing in it, neither its documents nor a mark; without it the same project is written as ever.
    #[test]
    fn a_page_opened_to_view_its_project_reads_it_and_writes_and_marks_nothing() {
        use crate::project::context::peek;
        let t = two_projects();
        let edits = crate::city::edits::EDITS_KEY;
        *t.page.path.borrow_mut() = "/street.html?street=7&project=p1".into();
        assert!(open_page(t.ports.clone()).expect("p1 is here").storage.remember(edits, "{\"version\":5}"));
        assert!(!open_page(t.ports.clone()).unwrap().storage.read_only());
        *t.page.path.borrow_mut() = "/street.html?street=7&project=p1&view=1".into();
        let page = open_page(t.ports.clone()).expect("p1 is here");
        let entered = enter(t.ports.clone()).expect("p1 is here");
        let look = peek(t.ports.clone()).expect("p1 is here");
        let before: Vec<(String, Option<String>)> = t.storage.keys().into_iter().map(|k| (k.clone(), t.storage.recall(&k))).collect();
        for ports in [&page, &entered, &look] {
            assert!(ports.storage.read_only());
            assert_eq!(ports.storage.project().as_deref(), Some("p1"));
            assert_eq!(ports.storage.recall(edits).as_deref(), Some("{\"version\":5}"), "it reads the project");
            assert!(!ports.storage.remember(edits, "{\"version\":5,\"streets\":{}}"));
            assert!(!crate::sync::model::mark(&*ports.storage, Kind::Street, "w1", false));
        }
        let after: Vec<(String, Option<String>)> = t.storage.keys().into_iter().map(|k| (k.clone(), t.storage.recall(&k))).collect();
        assert_eq!(after, before, "nothing written, nothing marked");
        assert!(t.navigator.take().is_empty() && t.navigator.take_replaced().is_empty());
        assert_eq!(crate::shared::project_id::link_for("map.html", &*page.storage), "map.html?project=p1&view=1");
    }

    #[test]
    fn a_page_opened_to_view_its_project_still_keeps_a_place_s_roads_and_the_goal_but_no_design() {
        use crate::city::store::CityStore;
        use crate::project::context::peek;
        use crate::shared::area::default_area;
        use crate::shared::goals::{Goal, GoalChoice};
        let t = two_projects();
        *t.page.path.borrow_mut() = "/map.html?project=p1&view=1".into();
        let look = peek(t.ports.clone()).expect("p1 is here");
        assert!(look.storage.read_only());
        let city = CityStore::for_area(look.storage.clone(), default_area());
        assert!(!city.has_network());
        assert!(city.keep_network_from(&cityloom_streetsmodel::Network::default(), Some("sum")), "the roads are the person's cache");
        assert!(CityStore::for_area(t.ports.storage.clone(), default_area()).has_network(), "kept for every project");
        assert_eq!(city.checksum().as_deref(), Some("sum"));
        GoalChoice::new(look.storage.clone()).set(Some(Goal::Buses));
        assert_eq!(GoalChoice::new(t.ports.storage.clone()).get_untracked(), Some(Goal::Buses), "the goal is the person's");
        let design = |storage: &crate::shared::ports::MemoryStorage| -> Vec<(String, Option<String>)> {
            let mut keys: Vec<String> = storage
                .keys()
                .into_iter()
                .filter(|k| !k.starts_with("cityloom-network") && !k.starts_with("cityloom-checksum") && k != crate::shared::goals::GOAL_KEY)
                .collect();
            keys.sort();
            keys.into_iter().map(|k| (k.clone(), storage.recall(&k))).collect()
        };
        let before = design(&t.storage);
        assert!(!look.storage.remember(crate::city::edits::EDITS_KEY, "{\"version\":5}"));
        assert!(!look.storage.remember(crate::city::store::AREA_KEY, &default_area().to_query()));
        assert!(!look.storage.remember(crate::project::store::PROJECTS_KEY, "{}"), "the list of projects is the design the sync carries");
        assert!(!crate::sync::model::mark(&*look.storage, Kind::Street, "w1", false));
        assert_eq!(design(&t.storage), before, "neither the design nor a mark written");
    }

    #[test]
    fn the_design_keys_a_page_only_to_read_refuses_name_the_projects_list() {
        use crate::shared::scoped::DESIGN_KEYS;
        assert!(DESIGN_KEYS.contains(&crate::project::store::PROJECTS_KEY) && DESIGN_KEYS.contains(&crate::project::store::DAMAGED_KEY));
        assert!(DESIGN_KEYS.contains(&crate::project::copies::COPIES_KEY));
    }

    /// A copy of a shared design opens on every page, and only to read, whether or not its address says `view=1`.
    #[test]
    fn a_copy_of_a_shared_design_opens_only_to_read_whatever_the_address_says() {
        use crate::project::context::peek;
        let t = two_projects();
        let id = crate::project::copies::keep(
            &t.ports.storage,
            "tok",
            "Shared",
            &crate::shared::area::default_area().to_query(),
            &[(crate::city::edits::EDITS_KEY, "{\"version\":5}")],
        )
        .unwrap();
        for path in [format!("/map.html?project={id}&view=1"), format!("/street.html?street=7&project={id}")] {
            *t.page.path.borrow_mut() = path.clone();
            let page = open_page(t.ports.clone()).expect("the copy opens");
            let look = peek(t.ports.clone()).expect("the copy opens");
            for ports in [&page, &look] {
                assert!(ports.storage.read_only(), "{path}");
                assert_eq!(ports.storage.recall(crate::city::edits::EDITS_KEY).as_deref(), Some("{\"version\":5}"));
                assert!(!ports.storage.remember(crate::city::edits::EDITS_KEY, "{}"));
                assert!(!crate::sync::model::mark(&*ports.storage, Kind::Street, "w1", false));
            }
        }
        assert_eq!(crate::project::context::area_of(&*open_page(t.ports.clone()).unwrap().storage), Some(crate::shared::area::default_area()));
        assert_eq!(ProjectStore::new(t.ports.storage.clone()).last_opened(), None, "a copy is not remembered as the person's project opened last");
        *t.page.path.borrow_mut() = "/map.html?project=p1".into();
        assert!(!open_page(t.ports.clone()).unwrap().storage.read_only(), "the person's own projects are written as ever");
    }

    /// "Edit a copy" takes the shared design's presentation with it, and sends it as the person's own (CLM-125).
    #[test]
    fn editing_a_copy_keeps_its_presentation() {
        use crate::presentation::store::{PRESENTATION_KEY, RECORD};
        let t = two_projects();
        let doc = "{\"version\":1,\"title\":\"Rachel\",\"later\":true}";
        let area = crate::shared::area::default_area().to_query();
        let copy = crate::project::copies::keep(&t.ports.storage, "tok", "Shared", &area, &[(PRESENTATION_KEY, doc)]).unwrap();
        let out = std::rc::Rc::new(std::cell::RefCell::new(None));
        let answer = out.clone();
        crate::project::copies::fork(&t.ports.storage, &t.ports.photos, &copy, Box::new(move |forked| *answer.borrow_mut() = Some(forked)));
        let forked = out.take().expect("answered").unwrap().project;
        assert_eq!(t.storage.recall(&format!("{PRESENTATION_KEY}@{}", forked.id)).as_deref(), Some(doc));
        let id = Id { kind: Kind::Presentation, key: format!("{}:{RECORD}", forked.id) };
        assert!(
            crate::sync::model::open(&*t.ports.storage).is_some_and(|doc| doc.entry(&id).is_some_and(|e| e.pending)),
            "the fork's presentation waits to be sent"
        );
    }

    /// One question says whether a page shows its project only to read, for the storage the page gets and for the shell's
    /// top bar alike: its address says so, or the project is a copy of a shared design.
    #[test]
    fn a_page_is_read_only_where_its_address_says_so_or_its_project_is_a_copy() {
        use crate::project::context::read_only;
        let t = two_projects();
        let id = crate::project::copies::keep(&t.ports.storage, "tok", "Shared", &crate::shared::area::default_area().to_query(), &[]).unwrap();
        let root = &*t.ports.storage;
        assert!(read_only(root, Some(&id), "project=s1") && read_only(root, Some(&id), ""));
        assert!(read_only(root, Some("p1"), "project=p1&view=1") && read_only(root, None, "view=1"));
        assert!(!read_only(root, Some("p1"), "project=p1") && !read_only(root, None, ""));
    }

    /// The person's list knows only their projects: a copy's id is no project to remember, open or remove; only the
    /// pages' own lookup (`context::find`) knows it.
    #[test]
    fn only_the_pages_lookup_knows_a_copy_and_the_list_s_own_calls_do_not() {
        let t = two_projects();
        let id = crate::project::copies::keep(&t.ports.storage, "tok", "Shared", &crate::shared::area::default_area().to_query(), &[]).unwrap();
        let store = ProjectStore::new(t.ports.storage.clone());
        assert!(crate::project::store::find(&*t.ports.storage, &id).is_none() && store.get(&id).is_none());
        assert_eq!(crate::project::context::find(&*t.ports.storage, &id).map(|p| p.name).as_deref(), Some("Shared"));
        assert_eq!(crate::project::context::find(&*t.ports.storage, "p1").map(|p| p.id).as_deref(), Some("p1"));
        assert!(!store.open(&id), "a copy is not remembered as the project opened last");
        t.storage.remember(LAST_KEY, &id);
        assert_eq!(store.last_opened(), None);
        assert!(store.remove_raw(&id), "nothing listed to remove");
        assert_eq!(crate::project::copies::list(&*t.ports.storage).len(), 1, "the copy is not the list's to remove");
        assert_eq!(store.list().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["first", "p1"]);
    }

    #[test]
    fn a_look_at_the_page_s_project_neither_sends_the_page_away_nor_remembers_it() {
        use crate::project::context::peek;
        let t = two_projects();
        *t.page.path.borrow_mut() = "/map.html?project=p1".into();
        assert_eq!(peek(t.ports.clone()).unwrap().storage.project().as_deref(), Some("p1"));
        // nothing resolves: no project's ports, and none of the page's own (root) storage for anything to write into
        *t.page.path.borrow_mut() = "/map.html?project=gone".into();
        assert!(peek(t.ports.clone()).is_none());
        *t.page.path.borrow_mut() = "/".into();
        assert!(peek(t.ports.clone()).is_none(), "none opened");
        assert!(ProjectStore::new(t.ports.storage.clone()).open("p1"));
        assert_eq!(peek(t.ports.clone()).unwrap().storage.project().as_deref(), Some("p1"), "the one opened last");
        assert!(ProjectStore::new(t.ports.storage.clone()).delete("p1"));
        assert!(peek(t.ports.clone()).is_none(), "the one opened last, deleted since");
        assert!(t.navigator.take().is_empty() && t.navigator.take_replaced().is_empty());
        assert!(t.storage.recall(LAST_KEY).is_none_or(|v| v.is_empty()));
    }

    fn news(kind: Kind, key: &str, origin: Origin) -> Change {
        Change { id: Id::new(kind, key), origin }
    }

    #[test]
    fn the_page_leaves_for_the_list_when_a_sync_removes_its_project() {
        hub::reset();
        let t = two_projects();
        *t.page.path.borrow_mut() = "/map.html?project=p1".into();
        assert!(open_page(t.ports.clone()).is_some());
        // another project's news, a place's, or its own while it is still listed: the page stays
        hub::publish(&[news(Kind::Project, "first", Origin::Remote)]);
        hub::publish(&[news(Kind::Project, "p1", Origin::Remote)]);
        hub::publish(&[news(Kind::Street, "p1:w1~n1~n2", Origin::Remote)]);
        assert!(t.navigator.take().is_empty() && t.navigator.take_replaced().is_empty());
        assert!(ProjectStore::new(t.ports.storage.clone()).remove_raw("p1"));
        hub::publish(&[news(Kind::Project, "p1", Origin::Remote)]);
        assert_eq!(t.navigator.take_replaced(), [MISSING_HREF]);
        assert!(t.navigator.take().is_empty(), "the page is replaced, not stacked under the list");
        hub::reset();
    }

    #[test]
    fn a_replaced_record_that_takes_the_project_away_sends_the_page_away_and_shuts_its_storage() {
        hub::reset();
        let t = two_projects();
        let scoped = std::rc::Rc::new(crate::shared::scoped::ScopedStorage::new(t.ports.storage.clone(), "first"));
        leave_when_removed(&t.ports, &scoped);
        assert!(scoped.remember("cityloom-edits", "x"), "open while the project is listed");
        assert!(ProjectStore::new(t.ports.storage.clone()).remove_raw("first"));
        hub::publish(&[news(Kind::Project, "first", Origin::Replaced)]);
        assert_eq!(t.navigator.take_replaced(), [MISSING_HREF]);
        assert!(!scoped.remember("cityloom-edits", "y"), "nothing more of the gone project is kept");
        assert_eq!(t.storage.recall("cityloom-edits@first").as_deref(), Some(""), "blanked by the removal, and left so");
        hub::reset();
    }
}

/// The home page: the list of projects, its view-model and its markup.
pub(crate) mod page {
    use std::rc::Rc;

    use leptos::prelude::*;

    use crate::city::edits::EDITS_KEY;
    use crate::project::text::changed_text;
    use crate::project::view::ProjectsView;
    use crate::project::vm::{Focus, ProjectsVm, Row};
    use crate::project::{LAST_KEY, PROJECTS_KEY, ProjectStore, RESOURCES};
    use crate::shared::i18n::{Args, Locale};
    use crate::shared::ports::{Storage, TestPorts, test_ports_full};
    use crate::shared::testing::html;
    use crate::shared::testing::parity_problems;
    use crate::sync::model::stamp;

    /// 2026-11-12, 15:00 UTC.
    const NOV_12: u64 = 1_794_495_600_000;
    /// 2026-03-01, 09:00 UTC.
    const MAR_1: u64 = 1_772_355_600_000;
    const LEGACY_EDITS: &str = r#"{"version":5,"streets":{},"junctions":{}}"#;

    fn page_in(locale: Locale, t: &TestPorts) -> Rc<ProjectsVm> {
        ProjectsVm::new(t.ports.clone(), crate::shared::testing::i18n_for(locale))
    }

    fn page() -> (Rc<ProjectsVm>, TestPorts) {
        let t = test_ports_full();
        (page_in(Locale::En, &t), t)
    }

    /// Makes the project `name` in Montréal, the first of the places offered before anything is typed.
    fn create(vm: &ProjectsVm, name: &str) -> bool {
        vm.pick_place("0");
        vm.create(name)
    }

    fn names(vm: &ProjectsVm) -> Vec<String> {
        vm.rows().into_iter().map(|r| r.name).collect()
    }

    fn id_of(vm: &ProjectsVm, name: &str) -> String {
        vm.rows().into_iter().find(|r| r.name == name).unwrap().id
    }

    #[test]
    fn the_ftl_files_have_the_same_messages_and_variables() {
        assert_eq!(parity_problems(RESOURCES.en, RESOURCES.fr), Vec::<String>::new());
    }

    #[test]
    fn a_browser_with_no_projects_has_an_empty_list() {
        let (vm, _) = page();
        assert!(vm.is_empty());
        assert_eq!(vm.rows(), Vec::<Row>::new());
        assert_eq!(vm.notice(), None);
    }

    #[test]
    fn the_work_from_before_projects_is_the_first_project_named_in_the_page_s_language() {
        for (locale, name) in [(Locale::En, "First project"), (Locale::FrCa, "Premier projet")] {
            let t = test_ports_full();
            t.storage.remember(EDITS_KEY, LEGACY_EDITS);
            let vm = page_in(locale, &t);
            assert_eq!(names(&vm), [name]);
            assert_eq!(vm.rows()[0].id, "first");
            assert!(t.storage.recall(EDITS_KEY).is_none_or(|v| v.is_empty()), "no legacy key is left");
            assert_eq!(t.storage.recall("cityloom-edits@first").as_deref(), Some(LEGACY_EDITS));
            // The work was where the pages opened before: they still open it.
            assert_eq!(t.storage.recall(LAST_KEY).as_deref(), Some("first"));
        }
    }

    /// A project whose places the sync brought before its record (an older CityLoom's rows, under bare keys, are the
    /// first project's) is a placeholder: it is named in the page's language, the first project as the migration names
    /// it, any other as a project; the delete question names it so too.
    #[test]
    fn a_placeholder_is_named_in_the_page_s_language() {
        for (locale, first, other) in [(Locale::En, "First project", "Project"), (Locale::FrCa, "Premier projet", "Projet")] {
            let t = test_ports_full();
            let store = ProjectStore::new(t.ports.storage.clone());
            assert!(store.ensure("first"));
            assert!(store.ensure("p9"));
            let vm = page_in(locale, &t);
            let mut shown = names(&vm);
            shown.sort();
            let mut want = vec![first.to_string(), other.to_string()];
            want.sort();
            assert_eq!(shown, want, "{locale:?}");
            vm.ask_delete("first");
            assert!(vm.delete_question().unwrap().contains(first), "{locale:?}");
            t.announcer.take();
            assert!(vm.confirm_delete());
            let said = t.announcer.take();
            assert!(said.last().is_some_and(|s| s.contains(first)), "the deletion names it so too: {said:?}");
        }
    }

    #[test]
    fn a_project_opened_before_is_still_the_one_opened_last_after_a_load() {
        let t = test_ports_full();
        let store = ProjectStore::new(t.ports.storage.clone());
        let p = store.create("Plateau").unwrap();
        store.create("Verdun").unwrap();
        store.open(&p.id);
        t.storage.remember(EDITS_KEY, LEGACY_EDITS);
        page_in(Locale::En, &t);
        assert_eq!(t.storage.recall(LAST_KEY), Some(p.id));
        assert_eq!(t.storage.recall(EDITS_KEY).as_deref(), Some(LEGACY_EDITS), "with projects listed nothing is moved");
    }

    // ---- choosing the place ------------------------------------------------------------------

    use crate::place::gazetteer::PLACES_URL;
    use crate::shared::ports::{AreaFailure, FakeFetcher};

    /// The date of `LIST`'s data.
    pub(crate) const DATE: &str = "2026-04-23";

    /// The server's list of places, as the tests answer it.
    pub(crate) const LIST: &str = r#"{"data":"2026-04-23","places":[
        {"name":"Rimouski","kind":"city","lat":48.4489,"lon":-68.524,"province":"QC"},
        {"name":"Matane","kind":"town","lat":48.8450,"lon":-67.5300,"province":"QC"},
        {"name":"Knowlton","kind":"village","lat":45.2192,"lon":-72.5085,"near":"Lac-Brome","province":"QC"},
        {"name":"Twin","kind":"islet","lat":46.0,"lon":-72.0,"near":"Alma","province":"QC"},
        {"name":"Chambly","kind":"city","lat":45.4500,"lon":-73.2870,"city":"montreal","province":"QC"}
    ]}"#;

    /// A home page with a fetcher the test answers.
    pub(crate) struct Home {
        pub(crate) vm: Rc<ProjectsVm>,
        pub(crate) t: TestPorts,
        pub(crate) fetcher: Rc<FakeFetcher>,
    }

    /// The home page over `t`'s storage.
    pub(crate) fn home_over(locale: Locale, mut t: TestPorts) -> Home {
        let fetcher = Rc::new(FakeFetcher::default());
        t.ports.fetcher = fetcher.clone();
        Home { vm: page_in(locale, &t), t, fetcher }
    }

    pub(crate) fn home() -> Home {
        home_over(Locale::En, test_ports_full())
    }

    impl Home {
        /// Opens the form's list and answers it with `LIST`, if it was asked.
        pub(crate) fn places(&self) {
            self.vm.open_places();
            self.fetcher.answer(Ok(LIST.as_bytes().to_vec()));
        }

        /// Types `text` and picks the first place it offers.
        pub(crate) fn choose(&self, text: &str) {
            self.places();
            self.vm.type_place(text);
            let id = self.vm.place_options().first().unwrap_or_else(|| panic!("{text} finds a place")).id.clone();
            self.vm.pick_place(&id);
        }

        /// Makes the project `name` in the first place `text` finds, and gives its id.
        pub(crate) fn make(&self, name: &str, text: &str) -> String {
            self.choose(text);
            assert!(self.vm.create(name));
            id_of(&self.vm, name)
        }
    }

    fn offered(vm: &ProjectsVm) -> Vec<(String, String)> {
        vm.place_options().into_iter().map(|o| (o.name, o.detail)).collect()
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn the_list_of_places_is_asked_for_once_when_the_form_first_needs_it() {
        let h = home();
        assert!(h.fetcher.asked().is_empty(), "not before the form needs it");
        h.vm.open_places();
        h.vm.open_places();
        assert_eq!(h.fetcher.asked(), [(PLACES_URL.to_string(), None)]);
        assert!(h.fetcher.answer(Ok(LIST.as_bytes().to_vec())));
        h.vm.open_places();
        assert!(h.fetcher.asked().is_empty(), "the list is had");
    }

    #[test]
    fn a_list_that_failed_is_asked_for_again_at_the_next_opening() {
        let h = home();
        h.vm.open_places();
        assert!(h.fetcher.answer(Err("404".into())));
        h.vm.open_places();
        assert_eq!(h.fetcher.asked().len(), 1);
        assert!(h.fetcher.answer(Ok(LIST.as_bytes().to_vec())));
        h.vm.type_place("rimou");
        assert_eq!(offered(&h.vm), pairs(&[("Rimouski", "City, QC")]));
        assert_eq!(h.vm.place_status(), "1 place matches, 1 shown");
    }

    #[test]
    fn without_the_list_the_three_cities_are_offered_and_the_form_says_why() {
        let unlisted = "The list of places could not be loaded. Only the three cities can be chosen for now.";
        for answer in [Err("404".to_string()), Ok(b"<!doctype html>".to_vec())] {
            let h = home();
            h.vm.open_places();
            assert!(h.fetcher.answer(answer));
            assert_eq!(offered(&h.vm), pairs(&[("Montréal", ""), ("Toronto", ""), ("Vancouver", "")]));
            assert_eq!(h.vm.place_status(), unlisted);
            h.vm.type_place("rimouski");
            assert_eq!((offered(&h.vm), h.vm.place_status()), (Vec::new(), unlisted.to_string()), "not said to be uncovered");
            h.vm.type_place("toron");
            h.vm.pick_place(&h.vm.place_options()[0].id);
            assert!(h.vm.create("Study"));
        }
    }

    #[test]
    fn an_option_says_its_kind_and_what_it_is_near_in_the_page_s_language() {
        for (locale, village, near) in [
            (Locale::En, "Village, near Lac-Brome, QC", "near Alma, QC"),
            (Locale::FrCa, "Village, à proximité\u{a0}: Lac-Brome, QC", "à proximité\u{a0}: Alma, QC"),
        ] {
            let h = home_over(locale, test_ports_full());
            h.places();
            h.vm.type_place("knowl");
            assert_eq!(offered(&h.vm), pairs(&[("Knowlton", village)]));
            h.vm.type_place("twin");
            assert_eq!(offered(&h.vm), pairs(&[("Twin", near)]), "a kind with no word leaves what it is near");
        }
    }

    #[test]
    fn two_places_of_one_name_are_told_apart_by_their_province() {
        let h = home();
        h.vm.open_places();
        let places = ["ON", "NS"].map(|province| format!(r#"{{"name":"Windsor","kind":"town","lat":45.0,"lon":-64.0,"province":"{province}"}}"#));
        let list = format!(r#"{{"data":"{DATE}","places":[{}]}}"#, places.join(","));
        assert!(h.fetcher.answer(Ok(list.into_bytes())));
        h.vm.type_place("windsor");
        let mut details: Vec<String> = offered(&h.vm).into_iter().map(|(_, detail)| detail).collect();
        details.sort();
        assert_eq!(details, ["Town, NS", "Town, ON"]);
    }

    #[test]
    fn the_form_says_how_many_places_match() {
        let h = home();
        h.places();
        assert_eq!(h.vm.place_status(), "", "nothing typed: the three cities");
        h.vm.type_place("rimou");
        assert_eq!(h.vm.place_status(), "1 place matches, 1 shown");
        h.vm.type_place("moncton");
        assert_eq!(
            h.vm.place_status(),
            "No place matches. CityLoom covers places with named streets in Canada's metropolitan areas, as Statistics Canada defines them."
        );
        let fr = home_over(Locale::FrCa, test_ports_full());
        fr.places();
        fr.vm.type_place("moncton");
        assert_eq!(
            fr.vm.place_status(),
            "Aucun lieu ne correspond. CityLoom couvre les lieux qui ont des rues nommées dans les régions métropolitaines du Canada, telles que Statistique Canada les définit."
        );
        let names: Vec<String> = (0..12).map(|i| format!(r#"{{"name":"Lac {i:02}","kind":"hamlet","lat":46.0,"lon":-72.0,"province":"QC"}}"#)).collect();
        let h = home();
        h.vm.open_places();
        h.vm.type_place("lac");
        assert_eq!(h.vm.place_status(), "", "nothing is said to be missing while the list is on its way");
        assert!(h.fetcher.answer(Ok(format!(r#"{{"data":"2026-04-23","places":[{}]}}"#, names.join(",")).into_bytes())));
        assert_eq!(h.vm.place_status(), "12 places match, 8 shown");
    }

    #[test]
    fn a_pick_names_the_place_and_typing_after_it_clears_the_pick() {
        let h = home();
        h.choose("rimou");
        assert_eq!((h.vm.place_text(), h.vm.place_status()), ("Rimouski".to_string(), String::new()));
        h.vm.type_place("Rimous");
        assert_eq!(h.vm.place_text(), "Rimous");
        assert!(!h.vm.create("Study"), "the pick is gone");
        h.vm.type_place("");
        assert_eq!(offered(&h.vm), pairs(&[("Montréal", ""), ("Toronto", ""), ("Vancouver", "")]));
    }

    #[test]
    fn create_without_a_place_is_refused_and_makes_nothing() {
        for (locale, why) in [(Locale::En, "Choose a place from the list."), (Locale::FrCa, "Choisissez un lieu dans la liste.")] {
            let h = home_over(locale, test_ports_full());
            h.places();
            h.vm.type_place("Rimouski");
            assert!(!h.vm.create("Study"), "typing a name is not choosing");
            assert_eq!(h.vm.place_error().as_deref(), Some(why));
            assert_eq!((h.vm.create_error(), h.t.announcer.take()), (None, vec![why.to_string()]));
            assert_eq!(h.vm.focus_request().1, Focus::PlaceField);
            assert!(h.vm.is_empty());
            h.vm.type_place("Rimouski ");
            assert_eq!(h.vm.place_error(), None, "typing clears the refusal");
        }
    }

    #[test]
    fn a_refused_name_keeps_the_pick_and_a_create_empties_the_place() {
        let h = home();
        h.choose("rimou");
        assert!(!h.vm.create(" "));
        assert_eq!((h.vm.place_text(), h.vm.place_error()), ("Rimouski".to_string(), None));
        assert!(h.vm.create("Study"));
        assert_eq!(h.vm.place_text(), "");
        assert!(!h.vm.create("Other"), "the place is chosen again for another project");
    }

    // ---- what is made ------------------------------------------------------------------------

    fn kept(h: &Home, id: &str) -> crate::project::Project {
        ProjectStore::new(h.t.ports.storage.clone()).get(id).unwrap()
    }

    #[test]
    fn a_project_in_a_town_keeps_its_position_the_date_of_the_list_s_data_and_quebec_s_profile() {
        use crate::standards::per_project::{Kept, Read, read};
        let h = home();
        let id = h.make("Study", "rimou");
        assert_eq!(kept(&h, &id).area, format!("area=48.4489,-68.5240&name=Rimouski&data={DATE}"));
        let scoped = crate::shared::scoped::ScopedStorage::new(h.t.ports.storage.clone(), &id);
        assert_eq!(read(&scoped), Read::Kept(Kept::Shipped("qc-mtq".to_string())));
        assert_eq!(h.vm.rows()[0].area_label, "Rimouski");
    }

    #[test]
    fn a_project_starts_on_the_profile_of_its_places_province() {
        use crate::standards::per_project::{Read, read};
        let h = home();
        h.vm.open_places();
        let list = format!(r#"{{"data":"{DATE}","places":[{{"name":"Truro","kind":"town","lat":45.3647,"lon":-63.2800,"province":"NS"}}]}}"#);
        assert!(h.fetcher.answer(Ok(list.into_bytes())));
        let id = h.make("Study", "truro");
        let scoped = crate::shared::scoped::ScopedStorage::new(h.t.ports.storage.clone(), &id);
        assert_eq!(read(&scoped), Read::Legacy);
    }

    #[test]
    fn a_project_in_a_pre_built_city_is_made_as_before_and_asks_the_server_for_nothing() {
        let h = home();
        for (text, metro) in [("montr", "montreal"), ("toron", "toronto"), ("vanc", "vancouver")] {
            let id = h.make(metro, text);
            assert_eq!(kept(&h, &id).area, crate::shared::area::metro(metro).unwrap().start().to_query());
        }
        let id = h.make("Chambly study", "chambly");
        assert_eq!(kept(&h, &id).area, "area=45.4500,-73.2870&name=Chambly", "a listed place of a pre-built city has no date");
        assert_eq!(h.t.areas.calls(), Vec::<(String, String)>::new());
        let mut labels: Vec<String> = h.vm.rows().into_iter().map(|r| r.area_label).collect();
        labels.sort();
        assert_eq!(labels, ["Chambly", "Montréal", "Toronto", "Vancouver"]);
    }

    #[test]
    fn creating_adds_a_row_and_an_empty_name_is_refused_with_a_reason() {
        let (vm, t) = page();
        assert!(create(&vm, "  Plateau "));
        assert_eq!(names(&vm), ["Plateau"]);
        assert!(!vm.is_empty());
        assert_eq!(vm.create_error(), None);
        assert_eq!(vm.rows()[0].area_label, "Montréal");
        assert!(!create(&vm, ""));
        assert_eq!(vm.create_error().as_deref(), Some("Give the project a name."));
        assert!(!create(&vm, &"x".repeat(81)));
        assert_eq!(vm.create_error().as_deref(), Some("A project name has at most 80 characters."));
        assert_eq!(names(&vm), ["Plateau"]);
        assert!(create(&vm, "Verdun"));
        assert_eq!(vm.create_error(), None, "a project taken clears the reason");
        assert_eq!(t.announcer.take().last().map(String::as_str), Some("Project Verdun created."));
    }

    #[test]
    fn a_refused_name_is_said_aloud_in_the_page_s_language() {
        // Enter in the field submits it and focus stays there: the reason must be said, not only shown.
        for (locale, empty, long) in [
            (Locale::En, "Give the project a name.", "A project name has at most 80 characters."),
            (Locale::FrCa, "Donnez un nom au projet.", "Le nom d’un projet compte au plus 80 caractères."),
        ] {
            let t = test_ports_full();
            let vm = page_in(locale, &t);
            assert!(!create(&vm, " "));
            assert_eq!(t.announcer.take(), [empty]);
            assert!(create(&vm, "Plateau"));
            t.announcer.take();
            let id = id_of(&vm, "Plateau");
            vm.start_rename(&id);
            assert!(!vm.rename(&id, &"x".repeat(81)));
            assert_eq!(t.announcer.take(), [long]);
        }
    }

    #[test]
    fn renaming_changes_the_row_and_an_empty_name_is_refused() {
        let (vm, _) = page();
        create(&vm, "Plateau");
        let id = id_of(&vm, "Plateau");
        vm.start_rename(&id);
        assert_eq!(vm.renaming().as_deref(), Some(id.as_str()));
        assert!(!vm.rename(&id, " "));
        assert_eq!(vm.rename_error().as_deref(), Some("Give the project a name."));
        assert_eq!(vm.renaming().as_deref(), Some(id.as_str()), "the form stays open");
        assert!(vm.rename(&id, "Mile End"));
        assert_eq!(names(&vm), ["Mile End"]);
        assert_eq!(vm.renaming(), None);
        assert_eq!(vm.rename_error(), None);
        vm.start_rename(&id);
        vm.cancel_rename();
        assert_eq!(vm.renaming(), None);
    }

    #[test]
    fn deleting_is_asked_first_and_cancelling_deletes_nothing() {
        let (vm, t) = page();
        create(&vm, "Plateau");
        create(&vm, "Verdun");
        let id = id_of(&vm, "Plateau");
        t.storage.remember(&format!("cityloom-edits@{id}"), "{}");
        vm.ask_delete(&id);
        assert_eq!(vm.deleting().map(|r| r.id), Some(id.clone()));
        assert_eq!(vm.delete_question().as_deref(), Some("Delete Plateau and everything in it? This cannot be undone."));
        vm.cancel_delete();
        assert_eq!(vm.deleting(), None);
        assert_eq!(names(&vm).len(), 2);
        assert_eq!(t.storage.recall(&format!("cityloom-edits@{id}")).as_deref(), Some("{}"));

        vm.ask_delete(&id);
        assert!(vm.confirm_delete());
        assert_eq!(names(&vm), ["Verdun"]);
        assert_eq!(vm.deleting(), None);
        assert!(t.storage.recall(&format!("cityloom-edits@{id}")).is_none_or(|v| v.is_empty()), "the project's own keys go with it");
        assert_eq!(t.announcer.take().last().map(String::as_str), Some("Project Plateau deleted."));
        assert!(!vm.confirm_delete(), "nothing is asked any more");
    }

    #[test]
    fn deleting_says_so_and_goes_to_the_heading_when_the_list_cannot_be_changed() {
        let (vm, t) = page();
        create(&vm, "Plateau");
        create(&vm, "Verdun");
        let id = id_of(&vm, "Plateau");
        vm.ask_delete(&id);
        let (before, _) = vm.focus_request();
        t.storage.refuse(PROJECTS_KEY);
        t.announcer.take();

        assert!(!vm.confirm_delete(), "the list could not be changed, so nothing is deleted");
        let left = names(&vm);
        assert_eq!(left.len(), 2);
        assert!(left.iter().any(|n| n == "Plateau") && left.iter().any(|n| n == "Verdun"), "both are still listed: {left:?}");
        assert_eq!(vm.deleting(), None, "the question is closed");
        assert_eq!(t.announcer.take().last().map(String::as_str), Some("The list of projects could not be changed on this device."));
        assert_eq!(vm.focus_request(), (before.wrapping_add(1), Focus::Heading));
    }

    /// A project's share links made on this device, as the share slice would end them (#221): `live` of them, each
    /// ending answered when a test says.
    #[derive(Default)]
    struct Links {
        live: std::cell::Cell<usize>,
        /// Listed, but past their expiry by this device's clock.
        expired_here: std::cell::Cell<usize>,
        /// Ends them before `end` returns.
        at_once: std::cell::Cell<bool>,
        progress: std::cell::RefCell<Option<Box<dyn Fn(crate::project::model::Ending)>>>,
        asked: std::cell::RefCell<Vec<(String, Box<dyn FnOnce(Result<(), crate::shared::said::Said>)>)>>,
    }

    impl crate::project::model::ProjectLinks for Links {
        fn live(&self, _: &str) -> usize {
            self.live.get()
        }
        fn listed(&self, _: &str) -> usize {
            self.live.get() + self.expired_here.get()
        }
        fn end(&self, id: &str, progress: Box<dyn Fn(crate::project::model::Ending)>, done: Box<dyn FnOnce(Result<(), crate::shared::said::Said>)>) {
            if self.at_once.get() {
                return done(Ok(()));
            }
            *self.progress.borrow_mut() = Some(progress);
            self.asked.borrow_mut().push((id.to_string(), done));
        }
    }

    impl Links {
        fn step(&self, step: crate::project::model::Ending) {
            (self.progress.borrow().as_ref().expect("ending"))(step);
        }

        fn answer(&self, answer: Result<(), crate::shared::said::Said>) {
            let (_, done) = self.asked.borrow_mut().remove(0);
            done(answer);
        }
    }

    fn page_with_links(live: usize) -> (Rc<ProjectsVm>, TestPorts, Rc<Links>) {
        let t = test_ports_full();
        let links = Rc::new(Links::default());
        links.live.set(live);
        (ProjectsVm::new_with(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), links.clone()), t, links)
    }

    /// The links made of a project stop working with it, so that their maker can still end them: they are deleted on the
    /// server before the project is, and the question says so first.
    #[test]
    fn a_project_with_share_links_has_them_deleted_on_the_server_before_it_goes() {
        let (vm, t, links) = page_with_links(2);
        create(&vm, "Plateau");
        let id = id_of(&vm, "Plateau");
        vm.ask_delete(&id);
        assert_eq!(
            vm.delete_question().as_deref(),
            Some("Delete Plateau and everything in it? Its 2 share links made on this device stop working too. This cannot be undone.")
        );
        assert!(!vm.confirm_delete(), "not deleted yet: its links first");
        assert_eq!(links.asked.borrow().iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(), [id.clone()]);
        assert!(vm.ending() && names(&vm) == ["Plateau"]);
        assert!(!vm.confirm_delete(), "asked once only");
        vm.cancel_delete();
        assert!(vm.deleting().is_some(), "the question stays while its links are deleted");
        assert_eq!(links.asked.borrow().len(), 1);
        links.answer(Ok(()));
        assert!(!vm.ending());
        assert_eq!(names(&vm), Vec::<String>::new());
        assert_eq!(vm.deleting(), None);
        assert_eq!(t.announcer.take().last().map(String::as_str), Some("Project Plateau deleted."));
        let (vm, _, links) = page_with_links(1);
        create(&vm, "Verdun");
        vm.ask_delete(&id_of(&vm, "Verdun"));
        assert_eq!(
            vm.delete_question().as_deref(),
            Some("Delete Verdun and everything in it? Its share link made on this device stops working too. This cannot be undone.")
        );
        let (vm, _, links0) = page_with_links(0);
        create(&vm, "Rosemont");
        vm.ask_delete(&id_of(&vm, "Rosemont"));
        assert!(vm.confirm_delete(), "no link: deleted at once");
        assert!(links0.asked.borrow().is_empty() && links.asked.borrow().is_empty());
    }

    #[test]
    fn a_project_whose_share_links_could_not_be_deleted_is_kept_and_says_why() {
        let (vm, t, links) = page_with_links(1);
        create(&vm, "Plateau");
        let id = id_of(&vm, "Plateau");
        vm.ask_delete(&id);
        vm.confirm_delete();
        t.announcer.take();
        links.answer(Err(crate::shared::said::Said::new("share-error-network")));
        assert_eq!(names(&vm), ["Plateau"], "kept, links and all");
        assert_eq!(vm.deleting().map(|r| r.id), Some(id.clone()), "the question stays, to try again or cancel");
        let words = "Plateau was not deleted: its share links could not be deleted first. The server could not be reached. Check your connection and try again. You can delete it anyway: its share links then keep working, and count toward your account's limit of links that still work, until they expire.";
        assert_eq!(t.announcer.take(), [words]);
        assert_eq!(vm.delete_error().as_deref(), Some(words));
        assert!(!vm.ending());
        vm.confirm_delete();
        assert_eq!(links.asked.borrow().len(), 1, "tried again");
        assert_eq!(vm.delete_error(), None, "the reason goes while it tries again");
        vm.cancel_delete();
        assert!(vm.deleting().is_some());
        links.answer(Err(crate::shared::said::Said::new("share-error-network")));
        vm.cancel_delete();
        assert_eq!((vm.deleting(), vm.delete_error()), (None, None));
    }

    /// A link this device's clock says has expired may still work on the server (the clock may be wrong): it is sent
    /// to the server before the project goes all the same, though the question does not count it.
    #[test]
    fn a_link_expired_by_this_device_s_clock_is_still_sent_before_the_project_goes() {
        let t = test_ports_full();
        t.storage.set_now(1_800_000_000_000); // 2027-01-15T08:00:00Z
        let links = Rc::new(crate::share::links::ProjectShares::new(t.ports.clone()));
        let vm = ProjectsVm::new_with(t.ports.clone(), crate::shared::testing::i18n_for(Locale::En), links);
        create(&vm, "Plateau");
        let id = id_of(&vm, "Plateau");
        let store = crate::share::store::ShareStore::new(Rc::new(crate::shared::scoped::ScopedStorage::new(t.ports.storage.clone(), &id)));
        store.add(crate::share::store::Made {
            token: "late".into(),
            created_at: "2026-10-17T08:00:00.000Z".into(),
            expires_at: "2027-01-15T07:00:00.000Z".into(),
            presentation: false,
        });
        vm.ask_delete(&id);
        assert_eq!(vm.delete_question().as_deref(), Some("Delete Plateau and everything in it? This cannot be undone."), "none still works by this clock");
        assert!(!vm.confirm_delete());
        assert_eq!(t.share.calls(), [crate::shared::ports::ShareCall::Delete("late".into())], "sent all the same");
        assert_eq!(names(&vm), ["Plateau"]);
        assert!(t.share.answer(crate::shared::ports::ShareReply::Deleted(Ok(()))));
        assert_eq!(names(&vm), Vec::<String>::new());
    }

    /// A project whose links cannot be ended from here (the account that made them was deleted, so every request is
    /// signed out; or another account is signed in) can still be deleted: the question then offers to delete it anyway,
    /// saying that its links keep working until they expire.
    #[test]
    fn a_project_whose_links_cannot_be_ended_from_here_can_be_deleted_anyway() {
        for reason in ["share-error-end-signed-out", "share-error-not-yours"] {
            let (vm, t, links) = page_with_links(1);
            create(&vm, "Plateau");
            let id = id_of(&vm, "Plateau");
            vm.ask_delete(&id);
            assert!(!vm.delete_anyway(), "{reason}: offered only once its links could not be ended");
            assert!(!vm.can_delete_anyway());
            let out = markup(vm.clone());
            assert!(!out.contains(r#"id="project-delete-anyway""#), "{out}");
            vm.confirm_delete();
            links.answer(Err(crate::shared::said::Said::new(reason)));
            assert!(vm.can_delete_anyway());
            assert!(vm.delete_error().unwrap().ends_with("You can delete it anyway: its share links then keep working, and count toward your account's limit of links that still work, until they expire."));
            let out = markup(vm.clone());
            let anyway = crate::shared::testing::button_tag(&out, "project-delete-anyway");
            assert!(anyway.contains(r#"class="btn btn--danger""#), "{anyway}");
            assert!(out.contains("Delete anyway"), "{out}");
            t.announcer.take();
            assert!(vm.delete_anyway(), "{reason}");
            assert_eq!(names(&vm), Vec::<String>::new(), "{reason}");
            assert_eq!(vm.deleting(), None);
            assert_eq!(t.announcer.take(), ["Project Plateau deleted."]);
            assert!(!vm.can_delete_anyway());
        }
    }

    /// While its links are deleted, nothing else touches the question or the rename form: renaming, another question,
    /// cancelling all wait, so the question and its reason stay where they are.
    #[test]
    fn while_its_links_are_deleted_renaming_and_other_questions_wait() {
        let (vm, _, links) = page_with_links(1);
        create(&vm, "Plateau");
        create(&vm, "Verdun");
        let (plateau, verdun) = (id_of(&vm, "Plateau"), id_of(&vm, "Verdun"));
        vm.ask_delete(&plateau);
        vm.confirm_delete();
        vm.start_rename(&plateau);
        vm.start_rename(&verdun);
        assert_eq!(vm.renaming(), None, "no rename form while it waits");
        assert!(!vm.rename(&verdun, "Other"));
        assert_eq!(names(&vm).len(), 2);
        vm.ask_delete(&verdun);
        vm.cancel_delete();
        assert_eq!(vm.deleting().map(|r| r.id), Some(plateau.clone()), "the question stays on its project");
        links.answer(Err(crate::shared::said::Said::new("share-error-network")));
        assert!(vm.delete_error().is_some());
        vm.start_rename(&verdun);
        assert_eq!(vm.renaming().as_deref(), Some(verdun.as_str()), "once it is over, renaming is back");
    }

    /// The question's count of links follows what is left of them after some were deleted and one could not be.
    #[test]
    fn the_question_counts_the_links_left_after_some_could_not_be_deleted() {
        let (vm, _, links) = page_with_links(2);
        create(&vm, "Plateau");
        vm.ask_delete(&id_of(&vm, "Plateau"));
        assert!(vm.delete_question().unwrap().contains("Its 2 share links"));
        vm.confirm_delete();
        links.live.set(1);
        // The count is the page's (a signal the view tracks), counted when asked and again when the deleting stops.
        assert!(vm.delete_question().unwrap().contains("Its 2 share links"), "kept while they are deleted");
        links.answer(Err(crate::shared::said::Said::new("share-error-network")));
        let question = vm.delete_question().unwrap();
        assert!(question.contains("Its share link made on this device stops"), "{question}");
    }

    /// A long run of links shows how many are left after each, and says when the server asked to wait.
    #[test]
    fn while_its_links_are_deleted_the_question_follows_each_step() {
        use crate::project::model::Ending;
        let (vm, _, links) = page_with_links(3);
        create(&vm, "Plateau");
        vm.ask_delete(&id_of(&vm, "Plateau"));
        vm.confirm_delete();
        links.live.set(2);
        links.step(Ending::Going);
        assert!(vm.delete_question().unwrap().contains("Its 2 share links"), "{:?}", vm.delete_question());
        links.step(Ending::Waiting);
        let waiting = "The server asked to wait a moment: its share links are asked for again shortly… The project is deleted once they are; until then this cannot be cancelled.";
        assert_eq!(vm.ending_status().as_deref(), Some(waiting));
        links.live.set(1);
        links.step(Ending::Going);
        assert!(vm.ending_status().unwrap().starts_with("Deleting its share links on the server…"));
        assert!(vm.delete_question().unwrap().contains("Its share link made on this device stops"));
        let fr = crate::shared::testing::i18n_for(Locale::FrCa);
        assert!(fr.tr_now("project-delete-waiting", &Args::new()).starts_with("Le serveur a demandé d’attendre un instant"));
    }

    /// While its links are deleted the question says so, which is also why Cancel and Escape wait.
    #[test]
    fn while_its_links_are_deleted_the_question_says_so() {
        let (vm, _, links) = page_with_links(1);
        create(&vm, "Plateau");
        vm.ask_delete(&id_of(&vm, "Plateau"));
        assert_eq!(vm.ending_status(), None);
        vm.confirm_delete();
        let words = "Deleting its share links on the server… The project is deleted once they are; until then this cannot be cancelled.";
        assert_eq!(vm.ending_status().as_deref(), Some(words));
        let out = markup(vm.clone());
        let status = out.split(r#"<p id="project-delete-status" role="status">"#).nth(1).expect("the status line");
        assert!(status.starts_with(words), "{status}");
        links.answer(Ok(()));
        assert_eq!(vm.ending_status(), None);
        let fr = crate::shared::testing::i18n_for(Locale::FrCa);
        assert!(fr.tr_now("project-delete-ending", &Args::new()).starts_with("Suppression de ses liens de partage sur le serveur…"));
    }

    /// Links that end before `end` returns leave the project deleted when `confirm_delete` returns, and it says so.
    #[test]
    fn a_project_whose_links_end_at_once_is_said_deleted_by_confirm() {
        let (vm, _, links) = page_with_links(1);
        links.at_once.set(true);
        create(&vm, "Plateau");
        vm.ask_delete(&id_of(&vm, "Plateau"));
        assert!(vm.confirm_delete());
        assert_eq!(names(&vm), Vec::<String>::new());
    }

    /// While a project's links are deleted, every row's Rename and Delete say they wait too (they would do nothing).
    #[test]
    fn while_its_links_are_deleted_every_row_s_rename_and_delete_wait() {
        let (vm, _, links) = page_with_links(1);
        create(&vm, "Plateau");
        create(&vm, "Verdun");
        let ids = [id_of(&vm, "Plateau"), id_of(&vm, "Verdun")];
        let out = markup(vm.clone());
        for id in &ids {
            for what in ["rename", "delete"] {
                let button = crate::shared::testing::button_tag(&out, &format!("project-{what}-{id}"));
                assert!(button.contains(r#"aria-disabled="false""#), "{button}");
            }
        }
        vm.ask_delete(&ids[0]);
        vm.confirm_delete();
        let out = markup(vm.clone());
        for id in &ids {
            for what in ["rename", "delete"] {
                let button = crate::shared::testing::button_tag(&out, &format!("project-{what}-{id}"));
                assert!(button.contains(r#"aria-disabled="true""#) && !button.contains(" disabled"), "{button}");
            }
        }
        links.answer(Ok(()));
    }

    #[test]
    fn while_its_links_are_deleted_the_question_s_buttons_wait_and_keep_focus() {
        let (vm, _, _links) = page_with_links(1);
        create(&vm, "Plateau");
        vm.ask_delete(&id_of(&vm, "Plateau"));
        vm.confirm_delete();
        let out = markup(vm);
        for id in ["project-delete-safe", "project-delete-yes"] {
            let button = crate::shared::testing::button_tag(&out, id);
            assert!(button.contains(r#"aria-disabled="true""#) && !button.contains(" disabled"), "{button}");
        }
    }

    #[test]
    fn the_rows_are_newest_change_first() {
        let (vm, t) = page();
        t.storage.set_now(MAR_1);
        create(&vm, "Old");
        t.storage.set_now(MAR_1 + 1_000);
        create(&vm, "Newer");
        assert_eq!(names(&vm), ["Newer", "Old"]);
        t.storage.set_now(NOV_12);
        assert!(vm.rename(&id_of(&vm, "Old"), "Renamed"));
        assert_eq!(names(&vm), ["Renamed", "Newer"]);
        assert_eq!(vm.rows()[0].changed, "Changed November 12, 2026");
    }

    #[test]
    fn opening_remembers_the_project_and_goes_to_its_map() {
        let (vm, t) = page();
        create(&vm, "Plateau");
        let id = id_of(&vm, "Plateau");
        vm.open(&id);
        assert_eq!(t.storage.recall(LAST_KEY), Some(id.clone()));
        assert_eq!(t.navigator.take(), [format!("map.html?project={id}")]);
        vm.open("gone");
        assert!(t.navigator.take().is_empty(), "a project that is not listed is not opened");
    }

    #[test]
    fn a_page_sent_back_because_its_project_is_gone_says_so() {
        let t = test_ports_full();
        *t.page.path.borrow_mut() = "/index.html?missing=1".into();
        assert_eq!(page_in(Locale::En, &t).notice().as_deref(), Some("That project is no longer here."));
        assert_eq!(page_in(Locale::FrCa, &t).notice().as_deref(), Some("Ce projet n’est plus ici."));
        *t.page.path.borrow_mut() = "/index.html?missing=10".into();
        assert_eq!(page_in(Locale::En, &t).notice(), None);
    }

    /// A bookmark from before projects names no project and none was opened, so the page was sent here; the work it
    /// was about is then moved into the first project, which is here: nothing is gone.
    #[test]
    fn a_page_sent_back_before_the_work_from_before_projects_was_moved_says_nothing_is_gone() {
        let t = test_ports_full();
        *t.page.path.borrow_mut() = "/index.html?missing=1".into();
        t.storage.remember(EDITS_KEY, LEGACY_EDITS);
        let vm = page_in(Locale::En, &t);
        assert_eq!(vm.notice(), None);
        assert_eq!(names(&vm), ["First project"]);
        // a later visit, the work long moved, for a project that is truly not here
        assert_eq!(page_in(Locale::En, &t).notice().as_deref(), Some("That project is no longer here."));
    }

    #[test]
    fn moving_the_work_from_before_projects_opens_the_first_project_once_and_says_so() {
        use crate::project::migrate::move_legacy_work;
        let t = test_ports_full();
        let en = crate::shared::testing::i18n_for(Locale::En);
        assert!(!move_legacy_work(&t.ports.storage, &en), "nothing to move");
        t.storage.remember(EDITS_KEY, LEGACY_EDITS);
        assert!(move_legacy_work(&t.ports.storage, &en));
        let store = ProjectStore::new(t.ports.storage.clone());
        assert_eq!(store.get("first").unwrap().name, "First project");
        assert_eq!(store.last_opened().as_deref(), Some("first"));
        assert!(!move_legacy_work(&t.ports.storage, &en), "moved already");
        // a project opened before stays the one opened last
        let t = test_ports_full();
        let other = ProjectStore::new(t.ports.storage.clone());
        other.ensure("first");
        t.storage.remember(LAST_KEY, "first");
        t.storage.remember(EDITS_KEY, LEGACY_EDITS);
        assert!(move_legacy_work(&t.ports.storage, &crate::shared::testing::i18n_for(Locale::FrCa)));
        assert_eq!(other.get("first").unwrap().name, "Premier projet");
    }

    #[test]
    fn a_change_is_dated_in_the_page_s_language_and_an_unknown_one_is_not() {
        let (en, fr) = (crate::shared::testing::i18n_for(Locale::En), crate::shared::testing::i18n_for(Locale::FrCa));
        assert_eq!(changed_text(&en, &stamp(NOV_12)), "Changed November 12, 2026");
        assert_eq!(changed_text(&fr, &stamp(NOV_12)), "Modifié le 12 novembre 2026");
        assert_eq!(changed_text(&en, &stamp(MAR_1)), "Changed March 1, 2026");
        assert_eq!(changed_text(&fr, &stamp(MAR_1)), "Modifié le 1er mars 2026");
        // The first project's record is made at the epoch: when it last changed is not known.
        assert_eq!(changed_text(&en, &stamp(0)), "");
        assert_eq!(changed_text(&en, "not a time"), "");
    }

    #[test]
    fn a_project_the_sync_brings_shows_at_once() {
        crate::sync::hub::reset();
        let (vm, t) = page();
        assert!(vm.is_empty());
        ProjectStore::new(t.ports.storage.clone()).create("From elsewhere").unwrap();
        let id = crate::sync::model::Id::new(crate::sync::model::Kind::Project, "p1");
        crate::sync::hub::publish(&[crate::sync::model::Change { id, origin: crate::sync::model::Origin::Remote }]);
        assert_eq!(names(&vm), ["From elsewhere"]);
        crate::sync::hub::reset();
    }

    // ---- the markup --------------------------------------------------------------------------

    fn markup(vm: Rc<ProjectsVm>) -> String {
        html(move || view! { <ProjectsView vm=vm/> }.into_any())
    }

    #[test]
    fn the_list_has_a_heading_and_one_item_per_project_named_with_its_area() {
        let (vm, _) = page();
        create(&vm, "Plateau");
        create(&vm, "Verdun <b>");
        let id = id_of(&vm, "Plateau");
        let out = markup(vm.clone());
        assert_eq!(out.matches("<h1").count(), 1);
        assert!(out.contains(r#"id="projects-heading""#) && out.contains("Your projects"));
        assert_eq!(out.matches(r#"class="record""#).count(), 2, "{out}");
        // An item is named by the project's name and its area, both shown.
        assert!(out.contains(&format!(r#"aria-labelledby="project-name-{id} project-area-{id}""#)), "{out}");
        assert!(out.contains(&format!(r#"id="project-area-{id}""#)));
        assert!(out.contains(&format!(r#"<span id="project-area-{id}">Montréal</span>"#)), "{out}");
        assert!(out.contains(&format!(r#"href="map.html?project={id}""#)));
        // Its timeline is one link away, named for the project.
        assert!(out.contains(&format!(r#"id="project-timeline-{id}""#)) && out.contains(&format!(r#"href="timeline.html?project={id}""#)), "{out}");
        assert!(out.contains(r#"aria-label="Timeline of Plateau""#), "{out}");
        // And its share link's page (#221).
        assert!(out.contains(&format!(r#"id="project-share-{id}""#)) && out.contains(&format!(r#"href="share.html?project={id}""#)), "{out}");
        assert!(out.contains(r#"aria-label="Share Plateau""#), "{out}");
        assert!(out.contains(r#"aria-label="Rename Plateau""#) && out.contains(r#"aria-label="Delete Plateau""#));
        assert!(out.contains("Verdun &lt;b&gt;"), "a name is text, not markup");
        assert!(!out.contains("empty-state"));
    }

    #[test]
    fn an_empty_list_asks_for_the_first_project_and_the_form_asks_for_a_town_or_city() {
        let (vm, _) = page();
        let out = markup(vm);
        assert!(out.contains("<h1"));
        assert!(out.contains(r#"class="empty-state""#) && out.contains("You have no projects yet."));
        assert!(!out.contains(r#"class="record""#), "{out}");
        assert!(out.contains(r#"<label for="project-name""#) && out.contains(r#"id="project-name""#));
        assert!(out.contains(r#"<label for="project-place""#) && out.contains("Town or city"), "{out}");
        assert!(!out.contains("<select"), "{out}");
    }

    // ---- the place of a project ---------------------------------------------------------------

    fn record(id: &str, area: &str) -> crate::project::Project {
        crate::project::Project { id: id.into(), name: id.into(), area: area.into(), created_at: stamp(0), placeholder: false }
    }

    #[test]
    fn a_row_names_its_project_s_place_and_the_city_for_its_starting_place() {
        use crate::shared::area::{Area, default_area};
        for (locale, montreal) in [(Locale::En, "Montréal"), (Locale::FrCa, "Montréal")] {
            let t = test_ports_full();
            let store = ProjectStore::new(t.ports.storage.clone());
            // A record made before the catalogue: the Plateau (the city's starting place), or another place in Montréal.
            assert!(store.put_raw(record("p1", &default_area().to_query())));
            assert!(store.put_raw(record("p2", &Area::new("Verdun", 45.4586, -73.5719).to_query())));
            // A place no metropolitan area holds is named by its own name too.
            assert!(store.put_raw(record("p3", &Area::new("Berlin", 52.5, 13.4).to_query())));
            // An area that cannot be read opens the default area: it is named by the default metropolitan area.
            assert!(store.put_raw(record("p4", "area=nonsense")));
            assert!(store.put_raw(record("p5", "")));
            // With no name, a place is called by its position, not by the date of its streets.
            assert!(store.put_raw(record("p6", &Area::new("", 48.4489, -68.524).dated("2026-04-23").to_query())));
            // With no name, a place in a metropolitan area is called by the city's.
            assert!(store.put_raw(record("p7", &Area::new("", 45.4586, -73.5719).to_query())));
            let vm = page_in(locale, &t);
            let mut labels: Vec<(String, String)> = vm.rows().into_iter().map(|r| (r.id, r.area_label)).collect();
            labels.sort();
            let want = [("p1", montreal), ("p2", "Verdun"), ("p3", "Berlin"), ("p4", montreal), ("p5", montreal), ("p6", "48.4489,-68.5240"), ("p7", montreal)];
            assert_eq!(labels, want.map(|(id, label)| (id.to_string(), label.to_string())), "{locale:?}");
        }
    }

    #[test]
    fn the_first_project_moved_from_before_projects_is_named_by_its_place() {
        let t = test_ports_full();
        t.storage.remember(EDITS_KEY, LEGACY_EDITS);
        t.storage.remember("cityloom-area", &crate::shared::area::Area::new("Verdun", 45.4586, -73.5719).to_query());
        let vm = page_in(Locale::En, &t);
        assert_eq!(vm.rows().into_iter().map(|r| (r.id, r.area_label)).collect::<Vec<_>>(), [("first".to_string(), "Verdun".to_string())]);
    }

    #[test]
    fn the_form_has_a_labelled_field_for_the_town_or_city_said_to_be_fixed() {
        for (locale, label, hint) in [
            (Locale::En, "Town or city", "A place with named streets in a Canadian metropolitan area. It cannot be changed once the project is created."),
            (
                Locale::FrCa,
                "Ville ou village",
                "Un lieu qui a des rues nommées dans une région métropolitaine du Canada. Le lieu ne peut plus être changé une fois le projet créé.",
            ),
        ] {
            let t = test_ports_full();
            let out = markup(page_in(locale, &t));
            let field = &out[out.find(r#"<label for="project-place""#).expect(&out)..];
            assert!(field.starts_with(&format!(r#"<label for="project-place" class="form-field__label">{label}</label>"#)), "{field}");
            let input = &field[field.find("<input").unwrap()..];
            let input = &input[..input.find('>').unwrap()];
            assert!(input.contains(r#"role="combobox""#) && input.contains(r#"aria-describedby="project-place-hint""#), "{input}");
            assert!(out.contains(hint), "{out}");
        }
    }

    #[test]
    fn a_project_s_place_is_shown_and_nothing_changes_it() {
        let h = home();
        let id = h.make("Study", "rimou");
        h.vm.start_rename(&id);
        let out = markup(h.vm);
        // One field for a place, the create form's; the row and its rename form have none.
        assert_eq!(out.matches(r#"role="combobox""#).count(), 1, "{out}");
        let row = &out[out.find(r#"class="record""#).unwrap()..out.find("</li>").unwrap()];
        assert!(row.contains(&format!(r#"<span id="project-area-{id}">Rimouski</span>"#)), "{row}");
        assert!(row.contains("Town or city"), "{row}");
        assert!(!row.contains(r#"role="combobox""#), "{row}");
    }

    // ---- the streets of a project's place, in its row ------------------------------------------

    /// The markup of the item of project `id`.
    fn row_of<'a>(out: &'a str, id: &str) -> &'a str {
        let named = out.find(&format!(r#"aria-labelledby="project-name-{id} "#)).unwrap_or_else(|| panic!("a row: {out}"));
        let row = &out[out[..named].rfind("<li").unwrap()..];
        &row[..row.find("</li>").unwrap()]
    }

    /// A row has the link to its map and one status for its life, holding `status`.
    fn assert_row_says(row: &str, id: &str, status: &str) {
        assert!(row.contains(&format!(r#"id="project-name-{id}" href="map.html?project={id}""#)), "the name stays a link: {row}");
        assert_eq!(row.matches(r#"role="status""#).count(), 1, "{row}");
        assert!(row.contains(&format!(r#"<p role="status" class="project-streets-status">{status}</p>"#)), "{row}");
    }

    /// The row's buttons about its streets: `retry`, `current`, or neither. Each is named by its own words and the
    /// project's name.
    fn assert_row_offers(row: &str, id: &str, offered: Option<(&str, &str)>) {
        for what in ["retry", "current"] {
            let button = format!(r#"id="project-{what}-{id}""#);
            match offered {
                Some((offered, words)) if offered == what => {
                    let tag = crate::shared::testing::button_tag(row, &format!("project-{what}-{id}"));
                    assert!(tag.contains(r#"type="button""#), "{tag}");
                    assert!(tag.contains(&format!(r#"aria-labelledby="project-{what}-{id} project-name-{id}""#)), "{tag}");
                    let after = &row[row.find(&tag).unwrap() + tag.len()..];
                    assert!(after.starts_with(&format!("{words}</button>")), "{after}");
                }
                _ => assert!(!row.contains(&button), "no {what}: {row}"),
            }
        }
    }

    #[test]
    fn a_row_says_its_streets_are_being_got() {
        for (locale, getting) in
            [(Locale::En, "Getting the streets… You can leave this page."), (Locale::FrCa, "Chargement des rues… Vous pouvez quitter cette page.")]
        {
            let h = home_over(locale, test_ports_full());
            let id = h.make("Study", "rimou");
            let out = markup(h.vm.clone());
            assert_row_says(row_of(&out, &id), &id, getting);
            assert_row_offers(row_of(&out, &id), &id, None);
        }
    }

    #[test]
    fn a_row_with_nothing_to_get_has_an_empty_status_and_no_button() {
        let h = home();
        let id = h.make("Study", "toron");
        let out = markup(h.vm.clone());
        assert_row_says(row_of(&out, &id), &id, "");
        assert_row_offers(row_of(&out, &id), &id, None);
    }

    /// The row of a project in Rimouski whose request answered `failure`, and its id.
    fn failed_row(locale: Locale, failure: AreaFailure) -> (String, String) {
        let h = home_over(locale, test_ports_full());
        let id = h.make("Study", "rimou");
        assert!(h.t.areas.answer(Err(failure)));
        let out = markup(h.vm.clone());
        (row_of(&out, &id).to_string(), id)
    }

    #[test]
    fn a_failed_row_says_why_and_offers_to_try_again() {
        for (locale, again, busy) in [
            (Locale::En, "Try again", "Many towns are being fetched right now. Try again in a moment."),
            (Locale::FrCa, "Réessayer", "Les rues de nombreuses villes sont demandées en ce moment. Réessayez dans un instant."),
        ] {
            let (row, id) = failed_row(locale, AreaFailure::Busy);
            // The reason is announced once, by the page's live region: here it is only shown.
            assert_row_says(&row, &id, "");
            assert!(row.contains(&format!(r#"<p class="project-error">{busy}</p>"#)), "{row}");
            assert_row_offers(&row, &id, Some(("retry", again)));
        }
    }

    #[test]
    fn a_row_whose_data_is_gone_offers_the_current_streets() {
        let (row, id) = failed_row(Locale::En, AreaFailure::DataGone { current: "2026-10-01".into() });
        assert!(row.contains("The map data was updated before this project"), "{row}");
        assert_row_offers(&row, &id, Some(("current", "Use the current streets")));
    }

    #[test]
    fn current_streets_refused_is_said_in_the_row_until_the_next_command() {
        for (locale, why) in [
            (Locale::En, "The list of projects could not be changed on this device."),
            (Locale::FrCa, "La liste des projets n’a pas pu être modifiée sur cet appareil."),
        ] {
            let h = home_over(locale, test_ports_full());
            let id = h.make("Study", "rimou");
            assert!(h.t.areas.answer(Err(AreaFailure::DataGone { current: "2026-10-01".into() })));
            h.t.announcer.take();
            h.t.storage.refuse(PROJECTS_KEY);
            let said = format!(r#"<p class="project-error">{why}</p>"#);
            h.vm.use_current(&id);
            assert_eq!(h.t.announcer.take(), [why.to_string()]);
            let out = markup(h.vm.clone());
            let row = row_of(&out, &id);
            assert!(row.contains(&said), "{row}");
            assert_row_offers(row, &id, Some(("current", if locale == Locale::En { "Use the current streets" } else { "Utiliser les rues actuelles" })));

            // The next command takes it away.
            h.t.storage.refuse_nothing();
            assert!(h.vm.rename(&id, "Other"));
            let out = markup(h.vm.clone());
            assert!(!out.contains(why), "{out}");
            // And so does the current streets taken after all: a later failure does not bring it back.
            h.t.storage.refuse(PROJECTS_KEY);
            h.vm.use_current(&id);
            h.t.storage.refuse_nothing();
            h.vm.use_current(&id);
            assert_eq!(h.vm.streets(&id), crate::project::vm::Streets::Getting);
            assert!(h.t.areas.answer(Err(AreaFailure::DataGone { current: "2027-01-01".into() })));
            let out = markup(h.vm.clone());
            assert!(!out.contains(why), "{out}");
        }
    }

    #[test]
    fn a_row_with_nothing_to_get_for_its_place_says_why_and_offers_nothing() {
        let (row, id) = failed_row(Locale::En, AreaFailure::NotCovered);
        assert!(row.contains(r#"<p class="project-error">"#), "{row}");
        assert_row_offers(&row, &id, None);
    }

    #[test]
    fn a_question_before_deleting_and_a_refusal_are_in_the_page() {
        let (vm, _) = page();
        create(&vm, "Plateau");
        create(&vm, "");
        vm.ask_delete(&id_of(&vm, "Plateau"));
        let out = markup(vm);
        assert!(out.contains("Delete Plateau and everything in it?"));
        assert!(out.contains(r#"id="project-delete-safe""#));
        assert!(out.contains("Give the project a name.") && out.contains(r#"aria-invalid="true""#));
    }

    #[test]
    fn the_missing_project_notice_is_a_status_and_goes_once_the_person_does_something() {
        let t = test_ports_full();
        *t.page.path.borrow_mut() = "/index.html?missing=1".into();
        let out = markup(page_in(Locale::En, &t));
        assert!(out.contains(r#"role="status""#) && out.contains("That project is no longer here."), "{out}");
        assert!(!out.contains(r#"role="alert""#));
        type Command = fn(&ProjectsVm);
        let commands: [(&str, Command); 4] = [
            ("create", |vm| assert!(create(vm, "Plateau"))),
            ("open", |vm| vm.open("first")),
            ("rename", |vm| assert!(vm.rename("first", "Renamed"))),
            ("delete", |vm| {
                vm.ask_delete("first");
                assert!(vm.confirm_delete());
            }),
        ];
        for (what, command) in commands {
            let t = test_ports_full();
            let first = crate::project::Project {
                id: "first".into(),
                name: "First".into(),
                area: crate::shared::area::default_area().to_query(),
                created_at: crate::sync::model::stamp(0),
                placeholder: false,
            };
            assert!(ProjectStore::new(t.ports.storage.clone()).put_raw(first));
            *t.page.path.borrow_mut() = "/index.html?missing=1".into();
            let vm = page_in(Locale::En, &t);
            assert!(vm.notice().is_some(), "{what}");
            command(&vm);
            assert_eq!(vm.notice(), None, "{what}");
            assert!(!markup(vm).contains("That project is no longer here."), "{what}");
        }
        // With nothing to say, the status is there and empty, so a notice is never a new node.
        let (vm, _) = page();
        let out = markup(vm);
        assert!(out.contains(r#"role="status""#) && out.contains("hidden"));
    }

    #[test]
    fn the_rename_form_says_which_project_it_renames() {
        let (vm, _) = page();
        create(&vm, "Plateau");
        vm.start_rename(&id_of(&vm, "Plateau"));
        let out = markup(vm);
        let form = &out[out.find("<form").unwrap()..];
        let form = &form[..form.find('>').unwrap()];
        assert!(form.contains(r#"aria-label="Rename Plateau""#), "{form}");
    }

    #[test]
    fn the_page_speaks_french() {
        let t = test_ports_full();
        let vm = page_in(Locale::FrCa, &t);
        create(&vm, "Plateau");
        let out = markup(vm);
        assert!(out.contains("Vos projets"), "{out}");
        assert!(out.contains(r#"aria-label="Renommer Plateau""#));
    }

    #[test]
    fn the_project_slice_uses_no_other_slice_s_page_the_home_page_is_put_together_in_lib_rs() {
        let sources = [
            ("mod.rs", include_str!("mod.rs")),
            ("vm.rs", include_str!("vm.rs")),
            ("view.rs", include_str!("view.rs")),
            ("text.rs", include_str!("text.rs")),
            ("context.rs", include_str!("context.rs")),
            ("store.rs", include_str!("store.rs")),
            ("migrate.rs", include_str!("migrate.rs")),
            ("model.rs", include_str!("model.rs")),
        ];
        for (file, src) in sources {
            for slice in ["map", "street", "junction", "shell", "account", "archive"] {
                assert!(!src.contains(&format!("crate::{slice}::")), "project/{file} uses the {slice} slice");
            }
        }
        let lib = include_str!("../lib.rs");
        assert!(lib.contains("project::mount_list("), "lib.rs puts the home page together");
        assert!(lib.contains("map::mount_about("), "lib.rs puts the About page together");
    }

    const INDEX_HTML: &str = include_str!("../../../../web/index.html");
    const HOME_JS: &str = include_str!("../../../../web/home.js");

    #[test]
    fn the_home_page_s_first_stop_is_a_skip_link_to_the_list_and_the_list_is_all_it_holds() {
        let skip = INDEX_HTML.find(r##"<a class="skip-link" href="#projects-heading" data-i18n="project-skip">"##).expect("a skip link to the list");
        assert!(skip < INDEX_HTML.find("<header").unwrap(), "before the bar");
        assert!(INDEX_HTML.contains(r#"id="projects-slot""#), "the list's slot");
        assert_eq!(INDEX_HTML.matches("<h1").count(), 0, "the list's heading is the page's only h1, drawn with the list");
        // About CityLoom is a page of its own (about.html): no About section, no city behind the list.
        for gone in ["project-about-heading", "map-home-heading", "hero", "data/metro/index.json"] {
            assert!(!INDEX_HTML.contains(gone), "{gone:?} is still on the home page");
        }
        // The list needs no city: the page's script only draws it and binds the shell.
        assert!(HOME_JS.contains("wasm.mount_projects()") && HOME_JS.contains(".mount_shell()"));
        assert!(!HOME_JS.contains("prepare_city") && !HOME_JS.contains("mount_city") && !HOME_JS.contains("city.js"), "{HOME_JS}");
    }

    #[test]
    fn every_data_i18n_key_in_index_html_exists_in_both_languages_and_its_english_is_the_message() {
        use crate::shell::view::i18n_keys;
        let (en, fr) = (crate::shared::testing::i18n_for(Locale::En), crate::shared::testing::i18n_for(Locale::FrCa));
        let keys = i18n_keys(INDEX_HTML);
        assert!(keys.len() >= 12, "the page should have been converted: {}", keys.len());
        for (key, fallback) in keys {
            assert_eq!(fallback, en.tr_now(&key, &Args::new()), "{key}");
            fr.tr_now(&key, &Args::new());
        }
        assert_eq!(en.missing(), Vec::<String>::new(), "missing in en");
        assert_eq!(fr.missing(), Vec::<String>::new(), "missing in fr");
    }

    #[test]
    fn index_html_has_a_language_row_and_sets_the_language_in_the_head() {
        assert!(INDEX_HTML.contains(r#"data-lang="en" lang="en" aria-pressed="true">English<"#));
        assert!(INDEX_HTML.contains(r#"data-lang="fr-CA" lang="fr" aria-pressed="false">Français<"#));
        assert_eq!(INDEX_HTML.matches("<script>").count(), 1);
        assert!(INDEX_HTML.contains(r#"localStorage.getItem("cityloom-lang")"#));
    }

    #[test]
    fn the_window_title_of_the_home_page_is_its_message_in_english_and_says_projects_in_french() {
        // mount_list sets the title in the language of the page; the markup's own is the English message.
        let en = crate::shared::testing::i18n_for(Locale::En);
        assert!(INDEX_HTML.contains(&format!("<title>{}</title>", en.tr_now("project-page-title", &Args::new()))));
        assert!(!INDEX_HTML.contains("<title data-i18n"), "the shell does not write the title");
        assert_eq!(en.tr_now("project-page-title", &Args::new()), "CityLoom projects");
        assert_eq!(crate::shared::testing::i18n_for(Locale::FrCa).tr_now("project-page-title", &Args::new()), "Projets CityLoom");
    }
}

#[test]
fn deleting_a_project_tombstones_its_standards_record() {
    use crate::standards::per_project::{Kept, keep};
    let root: std::rc::Rc<dyn crate::shared::ports::Storage> = std::rc::Rc::new(crate::shared::ports::MemoryStorage::default());
    let store = crate::project::store::ProjectStore::new(root.clone());
    let p = store.create("Plateau").unwrap();
    keep(&crate::shared::scoped::ScopedStorage::new(root.clone(), &p.id), &Kept::Builtin).unwrap();
    assert!(crate::project::store::records(&root, &p.id).contains(&(crate::sync::model::Kind::Standards, "current".to_string())));
    assert!(store.delete(&p.id));
    let crate::sync::model::Loaded::Current(doc) = crate::sync::model::load(&*root) else { panic!("a sync document") };
    let entry = doc.records.get(&format!("standards/{}:current", p.id)).expect("the profile's record is marked");
    assert!(entry.deleted && entry.pending);
    assert_eq!(root.recall(&format!("cityloom-project-standards@{}", p.id)).as_deref().filter(|t| !t.is_empty()), None);
}

mod profile_at_creation {
    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::project::copies;
    use crate::project::store::ProjectStore;
    use crate::shared::area::{MONTREAL, metro};
    use crate::shared::ports::{MemoryPhotos, MemoryStorage, PhotoStore, Storage};
    use crate::shared::scoped::ScopedStorage;
    use crate::standards::per_project::{Kept, Read, document, read};

    fn root() -> Rc<dyn Storage> {
        Rc::new(MemoryStorage::default())
    }

    fn kept(root: &Rc<dyn Storage>, id: &str) -> Read {
        read(&ScopedStorage::new(root.clone(), id))
    }

    #[test]
    fn a_project_made_in_quebec_starts_on_quebec() {
        let root = root();
        let p = ProjectStore::new(root.clone()).create_in("Plateau", &metro(MONTREAL).unwrap().start(), "QC").unwrap();
        assert_eq!(kept(&root, &p.id), Read::Kept(Kept::Shipped("qc-mtq".into())));
        let crate::sync::model::Loaded::Current(doc) = crate::sync::model::load(&*root) else { panic!("a sync document") };
        assert!(doc.records.get(&format!("standards/{}:current", p.id)).is_some_and(|e| e.pending), "it travels with the project");
    }

    #[test]
    fn a_project_made_where_no_profile_ships_keeps_none() {
        for (id, province) in [("toronto", "ON"), ("vancouver", "BC")] {
            let root = root();
            let metro = metro(id).unwrap();
            assert_eq!(metro.province, province);
            let p = ProjectStore::new(root.clone()).create_in("Elsewhere", &metro.start(), metro.province).unwrap();
            assert_eq!(kept(&root, &p.id), Read::Legacy, "{id}");
        }
    }

    #[test]
    fn create_at_keeps_no_profile() {
        let root = root();
        let p = ProjectStore::new(root.clone()).create_at("Somewhere", &metro(MONTREAL).unwrap().start().to_query()).unwrap();
        assert_eq!(kept(&root, &p.id), Read::Legacy);
    }

    #[test]
    fn the_placeholder_project_is_legacy() {
        let root = root();
        assert!(ProjectStore::new(root.clone()).ensure("p7"));
        assert_eq!(kept(&root, "p7"), Read::Legacy);
    }

    #[test]
    fn a_fork_keeps_the_shared_profile() {
        let root = root();
        let profile = document(&Kept::Builtin).to_string();
        let id = copies::keep(&root, "tok", "Shared", &metro(MONTREAL).unwrap().start().to_query(), &[(crate::standards::per_project::KEY, profile.as_str())])
            .unwrap();
        let photos: Rc<dyn PhotoStore> = Rc::new(MemoryPhotos::default());
        let answer = Rc::new(RefCell::new(None));
        let out = answer.clone();
        copies::fork(&root, &photos, &id, Box::new(move |forked| *out.borrow_mut() = Some(forked)));
        let forked = answer.take().expect("answered").unwrap().project;
        assert_eq!(kept(&root, &forked.id), Read::Kept(Kept::Builtin));
    }

    #[test]
    fn montreal_is_in_quebec_and_quebec_ships_a_profile() {
        assert_eq!(metro(MONTREAL).unwrap().province, "QC");
        assert_eq!(crate::standards::shipped::for_province("QC").map(|s| s.id), Some("qc-mtq"));
        assert!(crate::standards::shipped::for_province("ON").is_none());
    }
}

/// "Edit a copy" takes the shared design's photos too, as new records of the new project (CLM-125).
#[test]
fn editing_a_copy_keeps_its_photos() {
    use crate::presentation::store::PRESENTATION_KEY;
    use crate::shared::ports::{Photo, PhotoStore};
    let t = crate::shared::ports::test_ports_full();
    let doc = serde_json::json!({"version": 1, "title": "Rachel", "later": true,
        "steps": [{"place": "w1", "photos": ["p-1", "p-gone", "p-2"]}]});
    let area = crate::shared::area::default_area().to_query();
    let copy = crate::project::copies::keep(&t.ports.storage, "tok", "Shared", &area, &[(PRESENTATION_KEY, &doc.to_string())]).unwrap();
    let photo = |id: &str| Photo { id: id.into(), alt: "A crossing".into(), mime: "image/jpeg".into(), bytes: vec![1, 2, 3] };
    for id in ["p-1", "p-2"] {
        t.photos.put(&format!("{copy}:{id}"), photo(id), Box::new(|_| {}));
    }
    let out = std::rc::Rc::new(std::cell::RefCell::new(None));
    let answer = out.clone();
    crate::project::copies::fork(&t.ports.storage, &t.ports.photos, &copy, Box::new(move |forked| *answer.borrow_mut() = Some(forked)));
    let forked = out.take().expect("answered").unwrap();
    assert_eq!(forked.photos_lost, 1);
    let new = forked.project.id;
    let kept: serde_json::Value = serde_json::from_str(&t.storage.recall(&format!("{PRESENTATION_KEY}@{new}")).unwrap()).unwrap();
    assert_eq!(kept["steps"][0]["photos"], serde_json::json!(["p-1", "p-2"]), "what was not there is not named");
    assert_eq!(kept["later"], true);
    for id in ["p-1", "p-2"] {
        let found = std::rc::Rc::new(std::cell::RefCell::new(None));
        let answer = found.clone();
        t.photos.get(&format!("{new}:{id}"), Box::new(move |photo| *answer.borrow_mut() = photo));
        assert_eq!(found.take(), Some(photo(id)), "{id}");
    }
    let sync = crate::sync::model::open(&*t.storage).unwrap();
    for id in ["p-1", "p-2"] {
        let entry = crate::sync::model::Id::new(crate::sync::model::Kind::Photo, &format!("{new}:{id}"));
        assert!(sync.entry(&entry).is_some_and(|e| e.pending && !e.deleted), "{id}");
    }
    let gone = crate::sync::model::Id::new(crate::sync::model::Kind::Photo, &format!("{new}:p-gone"));
    assert!(sync.entry(&gone).is_none());
}

/// A photo store that never answers: the tab closed before it did.
struct NeverPhotos;

impl crate::shared::ports::PhotoStore for NeverPhotos {
    fn put(&self, _: &str, _: crate::shared::ports::Photo, _: Box<dyn FnOnce(Result<(), crate::shared::ports::PhotoError>)>) {}
    fn get(&self, _: &str, _: Box<dyn FnOnce(Option<crate::shared::ports::Photo>)>) {}
    fn get_many(&self, _: Vec<String>, _: Box<dyn FnOnce(Vec<(String, crate::shared::ports::Photo)>)>) {}
    fn remove(&self, _: &str, _: Box<dyn FnOnce(bool)>) {}
    fn keys(&self, _: &str, _: Box<dyn FnOnce(Vec<String>)>) {}
}

/// Closed in the middle of "Edit a copy", the new project is whole: its presentation, naming no photo it was not given.
#[test]
fn a_fork_interrupted_while_its_photos_are_copied_is_a_whole_project() {
    use crate::presentation::store::{PRESENTATION_KEY, RECORD};
    let t = crate::shared::ports::test_ports_full();
    let doc = serde_json::json!({"version": 1, "title": "Rachel", "later": true, "steps": [{"place": "w1", "photos": ["p-1"]}]});
    let area = crate::shared::area::default_area().to_query();
    let copy = crate::project::copies::keep(&t.ports.storage, "tok", "Shared", &area, &[(PRESENTATION_KEY, &doc.to_string())]).unwrap();
    let silent: std::rc::Rc<dyn crate::shared::ports::PhotoStore> = std::rc::Rc::new(NeverPhotos);
    crate::project::copies::fork(&t.ports.storage, &silent, &copy, Box::new(|_| panic!("the store never answers")));
    let new = ProjectStore::new(t.ports.storage.clone()).list()[0].id.clone();
    let kept: serde_json::Value = serde_json::from_str(&t.storage.recall(&format!("{PRESENTATION_KEY}@{new}")).unwrap()).unwrap();
    assert_eq!((&kept["title"], &kept["later"], &kept["steps"][0]["photos"]), (&"Rachel".into(), &true.into(), &serde_json::json!([])));
    let sync = crate::sync::model::open(&*t.storage).unwrap();
    let presentation = crate::sync::model::Id::new(crate::sync::model::Kind::Presentation, &format!("{new}:{RECORD}"));
    assert!(sync.entry(&presentation).is_some_and(|e| e.pending && !e.deleted));
    assert!(sync.records.keys().all(|name| !name.starts_with("picture/")), "no photo waits");
}

/// The date of an area's data travels in the area query, which these keep as text.
mod dated_area {
    use std::rc::Rc;

    use super::super::{ProjectStore, copies};
    use crate::shared::area::Area;
    use crate::shared::ports::{MemoryStorage, Storage};

    const DATED: &str = "area=48.4489,-68.5240&name=Rimouski&data=2026-04-23";

    fn root() -> Rc<dyn Storage> {
        Rc::new(MemoryStorage::default())
    }

    #[test]
    fn a_rename_keeps_it() {
        let store = ProjectStore::new(root());
        let p = store.create_at("Study", DATED).unwrap();
        assert_eq!(store.rename(&p.id, "Other"), Ok(()));
        assert_eq!(store.get(&p.id).unwrap().area, DATED);
    }

    #[test]
    fn a_pulled_record_keeps_it_and_its_pages_open_that_date() {
        let root = root();
        let store = ProjectStore::new(root.clone());
        let mut pulled = ProjectStore::new(self::root()).create_at("Study", DATED).unwrap();
        pulled.id = "p7".into();
        assert!(store.put_raw(pulled));
        assert_eq!(store.get("p7").unwrap().area, DATED);
        let page = crate::shared::scoped::ScopedStorage::new(root, "p7");
        assert_eq!(
            crate::city::store::CityStore::current_area(&page, crate::project::context::area_of(&page)),
            Area::new("Rimouski", 48.4489, -68.524).dated("2026-04-23")
        );
    }

    #[test]
    fn a_share_a_copy_of_it_and_a_fork_keep_it() {
        let root = root();
        let text = crate::share::model::compose(&root, "Study", DATED, "0.0.0", "2026-12-23T00:00:00.000Z", &[]).unwrap().text;
        let shared = crate::share::model::parse_and_validate(&text).unwrap();
        assert_eq!(shared.area, DATED);
        let id = copies::keep(&root, "tok", &shared.name, &shared.area, &[]).unwrap();
        assert_eq!(copies::find(&*root, &id).unwrap().area, DATED);
        let photos: Rc<dyn crate::shared::ports::PhotoStore> = Rc::new(crate::shared::ports::MemoryPhotos::default());
        let out = Rc::new(std::cell::RefCell::new(None));
        let answer = out.clone();
        copies::fork(&root, &photos, &id, Box::new(move |forked| *answer.borrow_mut() = Some(forked)));
        let forked = out.take().expect("answered").unwrap();
        assert_eq!(ProjectStore::new(root).get(&forked.project.id).unwrap().area, DATED);
    }
}
