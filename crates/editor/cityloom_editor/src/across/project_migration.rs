//! The move of the work from before projects, followed by the sync over every slice's records, which the composition
//! root puts together.

use std::cell::Cell;
use std::rc::Rc;

use crate::across::sync_vm::device;
use crate::city::store::CityStore;
use crate::project::migrate_legacy;
use crate::project::store::ProjectStore;
use crate::sync::model::{Id, Kind, Loaded, load, mark};
use crate::sync::testing::{ServerSim, T0, ada};
use cityloom_util_place_model::area::{Area, default_area};
use cityloom_util_ports_model::ports::{MemoryStorage, Storage};
use cityloom_util_ports_model::project_id::FIRST;
use cityloom_util_text_model::time::stamp;

const NAME: &str = "My first project";

fn entry_of(storage: &MemoryStorage, id: &Id) -> Option<crate::sync::model::Entry> {
    let Loaded::Current(doc) = load(storage) else { return None };
    doc.entry(id).cloned()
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
    vec![Id::new(Kind::Street, &street), Id::new(Kind::Junction, "n7"), Id::new(Kind::Rule, "r-legacy"), Id::new(Kind::Area, crate::sync::model::AREA_RECORD)]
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
    assert!(store.delete(FIRST, &crate::PresentationDocument));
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
    assert!(ProjectStore::new(d.ports.storage.clone()).delete(FIRST, &crate::PresentationDocument));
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
    let places = |d: &crate::sync::testing::Device| crate::project::store::records(&d.ports.storage, FIRST, &crate::PresentationDocument);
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
    let scoped: Rc<dyn Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(d.ports.storage.clone(), FIRST));
    CityStore::sample(scoped).open().street_editor(1, 0).unwrap().snapshot().segments[0].width_mm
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
    doc.records.insert(id.name(), crate::sync::model::Entry { edited_at: row.edited_at.clone(), pending: false, deleted: false, rev: row.rev, blocked: false });
    assert!(crate::sync::model::save(&*phone.storage, &doc));
    // the laptop edits the street later and sends it
    laptop.storage.set_now(T0 + 150_000);
    let scoped: Rc<dyn Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(laptop.ports.storage.clone(), FIRST));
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
        let streets =
            crate::project::store::records(&d.ports.storage, FIRST, &crate::PresentationDocument).into_iter().filter(|(k, _)| *k == Kind::Street).count();
        assert_eq!(streets, 1);
        assert!(d.storage.recall("cityloom-edits").is_none_or(|v| v.is_empty()));
    }
    // the later edit won on both
    let w = |d: &crate::sync::testing::Device| {
        let scoped: Rc<dyn Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(d.ports.storage.clone(), FIRST));
        CityStore::sample(scoped).open().street_editor(1, 0).unwrap().snapshot().segments[0].width_mm
    };
    assert_eq!(w(&laptop), w(&phone));
}
