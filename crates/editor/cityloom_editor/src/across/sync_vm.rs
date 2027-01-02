//! The sync view-model over the records that the later slices keep: the tests of `sync` that need those slices, or
//! `record_sources`, which the composition root puts together.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use serde_json::{Value, json};

use crate::city::store::CityStore;
use crate::presentation::store::PresentationStore;
use crate::project::ProjectStore;
use crate::restriction::model::Rule;
use crate::restriction::store::RestrictionStore;
use crate::sync::model::{self, Change, Id, Kind, Origin, Report};
use crate::sync::testing::{Device, ServerSim, T0, ada, page};
use crate::sync::vm::{Status, SyncVm};
use crate::sync::{hub, local};
use cityloom_util_ports_model::ports::{
    FakeWorkSync, ManualScheduler, Me, MemoryPhotos, MemoryStorage, Photo, PhotoError, PhotoStore, Ports, RecordingAnnouncer, Storage, WorkAsk, WorkCall,
    WorkError, WorkPage, WorkPushed, WorkRecord, WorkReply, WorkResult, WorkStatus, test_ports_with_time,
};
use cityloom_util_text_model::i18n::Locale;

/// Where the first project keeps its edits: the sync reads every project's records from its own documents.
const FIRST_EDITS: &str = "cityloom-edits@first";

/// The first project's view of a device's storage, where its stores keep its places.
fn first(storage: &Rc<dyn Storage>) -> Rc<dyn Storage> {
    Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(storage.clone(), cityloom_util_ports_model::project_id::FIRST))
}

/// The sync carries every project: given a project's storage it would prefix that project's wire keys a second time,
/// so it refuses one, in a release build too (an `assert!`, not a `debug_assert!`).
#[test]
#[should_panic(expected = "the sync is given the root storage, not a project's")]
fn the_sync_refuses_a_project_s_storage() {
    let (ports, ..) = test_ports_with_time();
    SyncVm::new(
        cityloom_util_ports_model::scoped::in_project(ports, "p1"),
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        std::rc::Rc::new(crate::record_sources()),
    );
}

pub(crate) fn device(server: &Rc<ServerSim>, now: u64) -> Device {
    let (mut ports, announcer, storage, scheduler) = test_ports_with_time();
    storage.set_now(now);
    ports.work = server.clone();
    let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
    Device { ports, storage, scheduler, announcer, vm }
}

/// Moves `by` mm from the first piece of street `edge` to the second and writes it, as the editor does. Gives the key.
fn edit_street(d: &Device, edge: u32, by: i32) -> String {
    let store = CityStore::sample(first(&d.ports.storage));
    let mut s = store.open().street_editor(edge, 0).unwrap().snapshot();
    s.segments[0].width_mm -= by;
    s.segments[1].width_mm += by;
    assert!(store.write_street(edge, s));
    store.open().street_record(edge).unwrap().0
}

fn width(d: &Device, edge: u32) -> i32 {
    CityStore::sample(first(&d.ports.storage)).open().street_editor(edge, 0).unwrap().snapshot().segments[0].width_mm
}

/// A street or junction record's `body` stamped as made against the importer of the cutoff, so that it is not stale
/// (`city::edits::is_stale`): the sync neither keeps nor sends a stale one.
fn stamped(mut body: Value) -> Value {
    body["import"] = json!(crate::city::edits::STALE_BEFORE_IMPORT);
    body
}

fn street_id(key: &str) -> Id {
    Id::new(Kind::Street, key)
}

fn record_of(d: &Device, id: &Id) -> Option<Value> {
    local::read(&crate::record_sources(), &d.ports.storage, id)
}

#[test]
fn a_failed_sync_mark_keeps_the_street_and_reports_the_local_save_only_on_its_device() {
    let server = ServerSim::new();
    let here = device(&server, T0);
    let other = device(&server, T0);
    let key = edit_street(&here, 1, 100);
    here.vm.known(&ada());
    let sent = server.row("street", &key).unwrap().body;
    assert_eq!(here.vm.status(), Status::Synced);
    here.storage.refuse(model::SYNC_KEY);
    let before = width(&here, 1);
    edit_street(&here, 1, 100);
    assert_eq!(width(&here, 1), before - 100);
    here.scheduler.advance(10_000);
    other.scheduler.advance(10_000);
    assert_eq!(here.announcer.take(), ["Saved in this browser, but the change could not be queued for sync."]);
    assert!(other.announcer.take().is_empty());
    assert_eq!(here.vm.status(), Status::NotSynced);
    here.storage.refuse_nothing();
    edit_street(&here, 2, 100);
    here.vm.sync();
    assert_eq!(server.row("street", &key).unwrap().body, sent);
    assert_eq!(here.vm.status(), Status::NotSynced, "a different street does not cover the missed mark");
    edit_street(&here, 1, 100);
    here.vm.sync();
    assert_ne!(server.row("street", &key).unwrap().body, sent);
    assert_eq!(here.vm.status(), Status::Synced, "a later save of the same record queued it");
}

#[test]
fn a_rejected_first_project_key_does_not_alias_another_projects_mark() {
    use crate::sync::repository::{self, Edit};
    let server = ServerSim::new();
    let d = device(&server, T0);
    d.vm.known(&ada());
    repository::queue(&*first(&d.ports.storage), [Edit::Put(Id::new(Kind::Street, "p1:w1"))]);
    repository::queue(&*in_project(&d, "p1"), [Edit::Put(Id::new(Kind::Street, "w1"))]);
    d.vm.refresh();
    assert_eq!(d.vm.status(), Status::NotSynced);
}

#[test]
fn a_refresh_recovers_a_new_street_and_a_renamed_rule_after_failed_marks() {
    let server = ServerSim::new();
    let here = device(&server, T0);
    here.vm.known(&ada());
    here.storage.refuse(model::SYNC_KEY);
    let key = edit_street(&here, 1, 100);
    let rules = RestrictionStore::new(first(&here.ports.storage));
    let rule = rules.add("Zone", Rule::CarFree, vec![[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]]).unwrap();
    assert_eq!(rule.id, "r1");
    here.storage.with_randomness(true);
    here.storage.refuse_nothing();
    here.vm.refresh();
    assert_eq!(server.row("street", &key).unwrap().body, record_of(&here, &street_id(&key)));
    let renamed = &rules.all()[0].id;
    assert_ne!(renamed, &rule.id);
    assert_eq!(server.row("rule", renamed).unwrap().body, rules.raw(renamed));
    assert_eq!(here.vm.status(), Status::Synced);
}

#[test]
fn enabling_merges_this_browsers_work_with_the_servers_and_counts_each_way() {
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 100_000);
    let key1 = edit_street(&laptop, 1, 100);
    laptop.vm.known(&ada());
    assert_eq!(server.live(), [format!("street/{key1}")]);
    // the phone worked signed out: street 1 earlier than the laptop did, street 2 on its own
    let phone = device(&server, T0 + 50_000);
    edit_street(&phone, 1, 150);
    phone.storage.set_now(T0 + 60_000);
    let key2 = edit_street(&phone, 2, 100);
    let report = Rc::new(Cell::new(Report::default()));
    let r = report.clone();
    phone.vm.enable("ada", Box::new(move |x| r.set(x)));
    assert_eq!(
        (report.get().ok, report.get().sent, report.get().received),
        (true, 2, 1),
        "street 2 went up; street 1 came down, and went up with the phone's version beside it"
    );
    assert_eq!(scenario_widths(&phone, 1).len(), 1, "the phone's earlier work on street 1 is not lost");
    assert_eq!(width(&phone, 1), width(&laptop, 1), "the later edit won on the phone");
    assert_eq!(server.live().len(), 2);
    assert!(server.live().contains(&format!("street/{key2}")));
    assert_eq!(phone.vm.status(), Status::Synced);
}

#[test]
fn a_local_record_never_marked_counts_as_edited_when_storage_is_turned_on() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0 + 10_000);
    // work from before anything was marked (an older build's): written to the store with no mark
    let key = "w9~n1~n2";
    assert!(local::write(&crate::record_sources(), &d.ports.storage, &street_id(key), &stamped(json!({"old": true}))));
    server.seed("street", key, stamped(json!({"newer": true})), "2027-01-15T07:00:00.000Z");
    d.vm.known(&ada());
    let row = server.row("street", key).unwrap();
    assert_eq!(row.body, Some(stamped(json!({"old": true}))), "edited at the moment storage was turned on, so later than the server's");
    assert_eq!(row.edited_at, cityloom_util_text_model::time::stamp(T0 + 10_000));
}

#[test]
fn an_edit_on_one_device_reaches_the_other_when_it_opens_and_the_editor_is_told() {
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 100_000);
    let key = edit_street(&laptop, 1, 100);
    laptop.vm.known(&ada());
    let told = Rc::new(RefCell::new(Vec::new()));
    let t = told.clone();
    hub::register(|| {}, move |changes: &[Change]| t.borrow_mut().extend(changes.iter().map(|c| (c.id.name(), c.origin.clone()))));
    let phone = device(&server, T0 + 200_000);
    phone.vm.known(&ada());
    assert_eq!(width(&phone, 1), width(&laptop, 1));
    assert_eq!(*told.borrow(), [(format!("street/{key}"), Origin::Remote)]);
}

#[test]
fn the_later_edit_wins_per_place_and_the_device_whose_change_lost_is_told() {
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 100_000);
    edit_street(&laptop, 1, 100);
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 110_000);
    phone.vm.known(&ada());
    // both edit the same place while apart: the phone first, the laptop later
    phone.storage.set_now(T0 + 120_000);
    edit_street(&phone, 1, 120);
    laptop.storage.set_now(T0 + 130_000);
    edit_street(&laptop, 1, 140);
    let told = Rc::new(RefCell::new(Vec::new()));
    let t = told.clone();
    hub::register(|| {}, move |changes: &[Change]| t.borrow_mut().extend(changes.iter().map(|c| c.origin.clone())));
    laptop.vm.sync();
    phone.vm.sync();
    assert_eq!(width(&phone, 1), width(&laptop, 1), "both keep the later edit");
    assert_eq!(*told.borrow(), [Origin::OursKept(vec!["Replaced version".into()])], "the phone's own change lost, and it is told where it is kept");
}

#[test]
fn a_second_account_on_the_same_browser_starts_at_revision_zero_and_sends_no_deletion() {
    // a_second_account_on_the_same_browser_...: Review Focus 1
    hub::reset();
    let ada_server = ServerSim::new();
    let d = device(&ada_server, T0 + 100_000);
    let own = edit_street(&d, 1, 100);
    d.vm.known(&ada());
    ada_server.seed("street", "w5~n1~n2", stamped(json!({})), "2027-01-15T07:00:00.000Z");
    d.vm.refresh();
    assert_eq!(model::open(&*d.storage).unwrap().rev, 2, "Ada's revision");
    d.vm.stop();
    let bob_server = ServerSim::new();
    for key in ["w9~n1~n2", "w9~n2~n3", "w9~n3~n4"] {
        bob_server.seed("street", key, stamped(json!({"bob": key})), "2027-01-15T07:00:00.000Z");
    }
    let calls_before = ada_server.calls.borrow().len();
    let bobs = SyncVm::new(
        Ports { work: bob_server.clone(), ..d.ports.clone() },
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        std::rc::Rc::new(crate::record_sources()),
    );
    bobs.known(&Me { id: "bob".into(), ..ada() });
    assert_eq!(bob_server.calls.borrow()[0], "pull 0", "Ada's revision 2 is not Bob's");
    assert_eq!(bob_server.tombstones(), 0);
    assert!(bob_server.live().contains(&format!("street/{own}")), "what was in the browser is merged into the account that turns storage on");
    assert_eq!(bob_server.live().len(), 5, "Bob's three, the one Ada made here, and the one Ada's account sent here");
    assert_eq!(ada_server.calls.borrow().len(), calls_before, "nothing more went to Ada's account");
    let doc = model::open(&*d.storage).unwrap();
    assert_eq!(doc.user.as_deref(), Some("bob"));
}

#[test]
fn storage_off_from_the_server_stops_syncing_and_clears_the_state_but_keeps_the_work() {
    // storage_off_from_the_server_...: Review Focus 2
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    let key = edit_street(&d, 1, 100);
    d.vm.known(&ada());
    server.rows.borrow_mut().clear();
    server.storing.set(false); // another device turned storage off
    edit_street(&d, 1, 150);
    d.vm.refresh();
    assert_eq!(d.vm.status(), Status::Off);
    let doc = model::open(&*d.storage).unwrap();
    assert_eq!((doc.user, doc.epoch, doc.rev), (None, None, 0), "the server's numbers are forgotten");
    assert!(doc.records.values().all(|e| e.rev == 0), "and so are the records'");
    assert!(record_of(&d, &street_id(&key)).is_some(), "the browser's work stays");
    assert_eq!(server.live().len(), 0, "and nothing was resurrected on the server");
    assert_eq!(*server.calls.borrow().last().unwrap(), "pull 0", "no push followed the refusal");
}

#[test]
fn a_resync_removes_what_the_server_no_longer_lists_and_keeps_what_waits() {
    // a_resync_removes_...: Review Focus 3
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 100_000);
    let key1 = edit_street(&laptop, 1, 100);
    laptop.storage.set_now(T0 + 101_000);
    let key2 = edit_street(&laptop, 2, 100);
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 200_000);
    phone.vm.known(&ada());
    assert!(record_of(&phone, &street_id(&key1)).is_some());
    server.purge("street", &key1); // gone, with the tombstone nobody saw
    phone.storage.set_now(T0 + 300_000);
    let key3 = edit_street(&phone, 3, 100);
    let told = Rc::new(RefCell::new(Vec::new()));
    let t = told.clone();
    hub::register(|| {}, move |changes: &[Change]| t.borrow_mut().extend(changes.iter().map(|c| (c.id.name(), c.origin.clone()))));
    let before = server.calls.borrow().len();
    phone.vm.sync();
    assert_eq!(
        server.calls.borrow()[before..],
        ["pull 2", "pull 0", "push 1 keepalive=false"],
        "the stale pull is refused, the full one follows, then what waited"
    );
    assert_eq!(record_of(&phone, &street_id(&key1)), None, "a place the server no longer lists is not kept as a ghost");
    assert!(record_of(&phone, &street_id(&key2)).is_some());
    assert!(record_of(&phone, &street_id(&key3)).is_some(), "what waited is kept");
    assert!(server.live().contains(&format!("street/{key3}")), "and sent");
    assert_eq!(*told.borrow(), [(format!("street/{key1}"), Origin::Remote)]);
}

#[test]
fn a_newer_edits_document_pauses_the_streets_but_the_rules_still_sync_and_it_is_said_once() {
    // a_newer_edits_document_pauses_...: Review Focus 4
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    let newer = r#"{"version":99,"streets":{"w1":{"from":"the future"}}}"#;
    d.storage.remember(FIRST_EDITS, newer);
    let ring = vec![[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]];
    RestrictionStore::new(first(&d.ports.storage)).add("Zone", Rule::CarFree, ring).unwrap();
    server.seed("street", "w2~n1~n2", stamped(json!({"theirs": true})), "2027-01-15T07:00:00.000Z");
    d.vm.known(&ada());
    assert_eq!(d.vm.status(), Status::Paused);
    assert_eq!(server.live(), ["rule/r1", "street/w2~n1~n2"], "the rule went up");
    assert_eq!(d.storage.recall(FIRST_EDITS).as_deref(), Some(newer), "the newer document is neither read, applied to, nor replaced");
    let said = d.announcer.take();
    assert_eq!(said.iter().filter(|s| s.starts_with("Syncing is paused")).count(), 1, "{said:?}");
    d.vm.refresh();
    assert!(d.announcer.take().iter().all(|s| !s.starts_with("Syncing is paused")), "said once");
    assert_eq!(d.vm.status_text().as_deref(), Some("Syncing is paused"));
}

#[test]
fn the_echo_of_ones_own_record_is_not_announced_and_does_not_reload_an_editor() {
    // the_echo_of_ones_own_record_...: Review Focus 5
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    edit_street(&d, 1, 100);
    d.vm.known(&ada());
    let told = Rc::new(Cell::new(0));
    let t = told.clone();
    hub::register(|| {}, move |_: &[Change]| t.set(t.get() + 1));
    d.vm.refresh(); // pulls the record it just sent
    d.vm.refresh();
    assert_eq!(told.get(), 0);
    assert!(d.announcer.take().is_empty());
}

#[test]
fn an_unsaved_edit_is_flushed_first_and_goes_in_the_same_run() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    let store = CityStore::sample(first(&d.ports.storage));
    hub::register(
        move || {
            let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
            s.segments[0].width_mm -= 100;
            s.segments[1].width_mm += 100;
            store.write_street(1, s);
        },
        |_: &[Change]| {},
    );
    d.vm.known(&ada());
    assert_eq!(server.live().len(), 1, "what the editor held was written, marked and sent by the sync that asked for it");
}

#[test]
fn while_offline_changes_stay_marked_and_go_when_the_network_returns() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    server.down.set(true);
    edit_street(&d, 1, 100);
    d.vm.known(&ada());
    assert_eq!(d.vm.status(), Status::NotSynced);
    assert_eq!(d.vm.status_text().as_deref(), Some("Not synced yet"));
    assert_eq!(server.live().len(), 0);
    assert!(model::open(&*d.storage).unwrap().has_pending(&|_| true));
    server.down.set(false);
    d.vm.refresh(); // the tab shows again, or the network returns
    assert_eq!((d.vm.status(), server.live().len()), (Status::Synced, 1));
    assert_eq!(d.vm.status_text().as_deref(), Some("Synced"));
}

#[test]
fn a_write_is_synced_after_the_debounce_and_a_burst_is_one_run_at_most_every_two_seconds() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    d.vm.known(&ada());
    d.storage.tick(10_000); // well past the last run
    let before = server.calls.borrow().len();
    edit_street(&d, 1, 100);
    edit_street(&d, 1, 50);
    edit_street(&d, 1, 25);
    assert_eq!(d.scheduler.pending(), 1, "a burst of writes waits for one run");
    assert_eq!(d.vm.status(), Status::NotSynced);
    d.scheduler.advance(249);
    assert_eq!(server.calls.borrow().len(), before, "not before the debounce");
    d.scheduler.advance(1);
    assert_eq!(server.live().len(), 1);
    assert_eq!(d.vm.status(), Status::Synced);
    // the next write comes at once: it waits out the two seconds between runs
    let after = server.calls.borrow().len();
    edit_street(&d, 2, 100);
    d.scheduler.advance(1_000);
    assert_eq!(server.calls.borrow().len(), after);
    d.scheduler.advance(1_000);
    assert_eq!(server.live().len(), 2);
}

#[test]
fn leaving_the_page_pushes_what_waits_with_keepalive_and_pulls_nothing() {
    hub::reset();
    let (mut ports, _, storage, scheduler) = test_ports_with_time();
    let work = Rc::new(FakeWorkSync::default());
    ports.work = work.clone();
    storage.set_now(T0);
    let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
    vm.known(&ada());
    assert_eq!(work.calls(), [WorkCall::Pull(WorkAsk::first(0))]);
    assert!(work.answer(WorkReply::Page(Ok(page(0)))));
    let store = CityStore::sample(first(&ports.storage));
    let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
    s.segments[0].width_mm -= 100;
    s.segments[1].width_mm += 100;
    assert!(store.write_street(1, s));
    assert_eq!(scheduler.pending(), 1);
    vm.leave();
    assert_eq!(scheduler.pending(), 0, "the debounced run is cancelled: the page is going");
    match work.calls().as_slice() {
        [WorkCall::Push { batch, keepalive: true }] => assert_eq!((batch.len(), batch[0].kind.as_str()), (1, "street")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_413_is_retried_one_record_at_a_time_and_the_refused_record_is_blocked_and_said_once() {
    hub::reset();
    let (mut ports, announcer, storage, _) = test_ports_with_time();
    let work = Rc::new(FakeWorkSync::default());
    ports.work = work.clone();
    storage.set_now(T0);
    let store = CityStore::sample(first(&ports.storage));
    for edge in [1, 2] {
        let mut s = store.open().street_editor(edge, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(store.write_street(edge, s));
    }
    let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
    vm.known(&ada());
    assert!(work.answer(WorkReply::Page(Ok(page(0)))));
    let sent = |work: &FakeWorkSync| match work.calls().as_slice() {
        [WorkCall::Push { batch, .. }] => batch.iter().map(|p| p.key.clone()).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    let both = sent(&work);
    assert_eq!(both.len(), 2);
    // the server refuses the batch for its size: the same records go again, one at a time, to find the one
    assert!(work.answer(WorkReply::Pushed(Err(WorkError::TooLarge("batch".into())))));
    assert_eq!(sent(&work), [both[0].clone()]);
    // the first is too big: it stays on this device, and what follows leaves it out
    assert!(work.answer(WorkReply::Pushed(Err(WorkError::TooLarge("record".into())))));
    assert_eq!(sent(&work), [both[1].clone()]);
    let taken = WorkResult { kind: "street".into(), key: both[1].clone(), status: WorkStatus::Accepted, rev: 1, record: None };
    assert!(work.answer(WorkReply::Pushed(Ok(WorkPushed { rev: 1, results: vec![taken] }))));
    assert_eq!(vm.status(), Status::NotSynced, "one place is still only on this device");
    let doc = model::open(&*storage).unwrap();
    let refused: Vec<String> = doc.records.iter().filter(|(_, e)| e.blocked).map(|(name, _)| name.clone()).collect();
    assert_eq!(refused, [format!("street/{}", both[0])]);
    assert!(doc.entry(&street_id(&both[1])).is_some_and(|e| !e.pending), "the other one was taken");
    let too_big = |announcer: &RecordingAnnouncer| announcer.take().into_iter().filter(|s| s.contains("too big")).collect::<Vec<_>>();
    assert_eq!(too_big(&announcer), ["A place is too big for the server (64 KB), so it stays on this device only."]);
    // the next run sends nothing of it and does not say it again
    vm.refresh();
    assert!(work.answer(WorkReply::Page(Ok(page(0)))));
    assert!(work.calls().is_empty(), "nothing is sent: one record is blocked, the other was taken");
    assert!(too_big(&announcer).is_empty());
}

/// Two places edited in a browser whose server answers with a fake the test drives; the first pull answered empty.
fn two_waiting_places() -> (Rc<FakeWorkSync>, Rc<RecordingAnnouncer>, Rc<MemoryStorage>, Rc<ManualScheduler>, Rc<SyncVm>, Ports) {
    hub::reset();
    let (mut ports, announcer, storage, scheduler) = test_ports_with_time();
    let work = Rc::new(FakeWorkSync::default());
    ports.work = work.clone();
    storage.set_now(T0);
    let store = CityStore::sample(first(&ports.storage));
    for edge in [1, 2] {
        let mut s = store.open().street_editor(edge, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(store.write_street(edge, s));
    }
    let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
    vm.known(&ada());
    assert!(work.answer(WorkReply::Page(Ok(page(0)))));
    (work, announcer, storage, scheduler, vm, ports)
}

#[test]
fn an_older_push_cannot_clear_a_failed_edit_made_while_it_was_in_flight() {
    let (work, _, storage, _, vm, ports) = two_waiting_places();
    let calls = work.calls();
    let [WorkCall::Push { batch: sent, .. }] = calls.as_slice() else { panic!("expected a push") };
    let store = CityStore::sample(first(&ports.storage));
    let mut street = store.open().street_editor(1, 0).unwrap().snapshot();
    let key = store.open().street_record(1).unwrap().0;
    let first_body = sent.iter().find(|put| put.key == key).unwrap().body.clone();
    storage.tick(1_000);
    storage.refuse(model::SYNC_KEY);
    street.segments[0].width_mm -= 100;
    street.segments[1].width_mm += 100;
    assert!(store.write_street(1, street));
    storage.refuse_nothing();
    let results = sent
        .iter()
        .enumerate()
        .map(|(i, put)| WorkResult { kind: put.kind.clone(), key: put.key.clone(), status: WorkStatus::Accepted, rev: i as i64 + 1, record: None })
        .collect();
    assert!(work.answer(WorkReply::Pushed(Ok(WorkPushed { rev: 2, results }))));
    assert_ne!(local::read(&crate::record_sources(), &ports.storage, &street_id(&key)), first_body);
    assert_eq!(vm.status(), Status::NotSynced);
}

#[test]
fn a_batch_refused_over_a_record_limit_goes_one_at_a_time_and_the_refused_one_is_blocked_and_said_once() {
    let (work, announcer, storage, ..) = two_waiting_places();
    assert!(work.answer(WorkReply::Pushed(Err(WorkError::TooLarge("batch".into())))));
    let first = match work.calls().as_slice() {
        [WorkCall::Push { batch, .. }] => batch.iter().map(|p| p.key.clone()).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert_eq!(first.len(), 1, "one at a time now");
    assert!(work.answer(WorkReply::Pushed(Err(WorkError::TooLarge("record".into())))));
    let doc = model::open(&*storage).unwrap();
    assert!(doc.entry(&street_id(&first[0])).is_some_and(|e| e.blocked));
    assert_eq!(announcer.take().iter().filter(|s| s.contains("too big")).count(), 1);
    assert!(work.answer(WorkReply::Pushed(Ok(WorkPushed { rev: 1, results: vec![] }))), "the other record goes next");
}

#[test]
fn an_account_wide_limit_blocks_nothing_stops_pushing_for_the_page_and_is_said_once() {
    for (limit, said) in [
        ("records", "The server keeps at most 5,000 records per account, so the rest stays on this device only."),
        ("bytes", "The server keeps at most 16 MB of work per account, so the rest stays on this device only."),
    ] {
        let (work, announcer, storage, scheduler, vm, ports) = two_waiting_places();
        assert!(work.answer(WorkReply::Pushed(Err(WorkError::TooLarge(limit.into())))));
        assert!(work.calls().is_empty(), "{limit}: no retry, one at a time or otherwise");
        let doc = model::open(&*storage).unwrap();
        assert!(doc.records.values().all(|e| !e.blocked && e.pending), "{limit}: nothing is blocked, both still wait");
        assert_eq!(vm.status(), Status::NotSynced);
        assert_eq!(announcer.take(), [said]);
        // a later write and a tab shown again pull but never push again, and say nothing more
        let store = CityStore::sample(first(&ports.storage));
        let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 50;
        s.segments[1].width_mm += 50;
        assert!(store.write_street(1, s));
        scheduler.advance(10_000);
        vm.refresh();
        while work.answer(WorkReply::Page(Ok(page(0)))) {}
        assert!(work.calls().is_empty(), "{limit}: {:?}", work.calls());
        assert!(announcer.take().is_empty(), "{limit}: said once");
        assert_eq!(vm.status(), Status::NotSynced);
        // storage turned on again on this page (or the next page open, which is a new view-model) tries again
        vm.enable("ada", Box::new(|_| {}));
        assert!(work.answer(WorkReply::Page(Ok(page(0)))));
        assert!(matches!(work.calls().as_slice(), [WorkCall::Push { .. }]), "{limit}");
    }
}

#[test]
fn a_pull_of_several_pages_is_not_started_over_by_a_tombstone_purged_meanwhile() {
    hub::reset();
    let server = ServerSim::new();
    for i in 0..600 {
        server.seed("street", &format!("w{i}~n1~n2"), stamped(json!({"n": i})), "2027-01-15T07:00:00.000Z");
    }
    server.seed("rule", "old", json!({}), "2027-01-15T07:00:00.000Z");
    server.purge("rule", "old"); // its tombstone was purged: the floor (602) is above every revision the pages go on from
    let d = device(&server, T0);
    d.vm.known(&ada());
    assert_eq!(*server.calls.borrow(), ["pull 0", "pull 500 from 0"], "the second page is judged by where the pull began");
    assert_eq!(model::open(&*d.storage).unwrap().rev, 602);
    assert_eq!(local::ids(&crate::record_sources(), &d.ports.storage).len(), 600);
}

#[test]
fn a_run_that_skipped_a_record_does_not_move_the_revision_on_so_the_record_comes_back() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    d.storage.remember(FIRST_EDITS, r#"{"version":99,"streets":{}}"#);
    server.seed("street", "w2~n1~n2", stamped(json!({"theirs": true})), "2027-01-15T07:00:00.000Z");
    d.vm.known(&ada());
    assert_eq!(d.vm.status(), Status::Paused);
    assert_eq!(model::open(&*d.storage).unwrap().rev, 0, "the street was skipped, so the revision stays where it was");
    // the document can be read again
    d.storage.forget(FIRST_EDITS);
    d.vm.refresh();
    assert!(record_of(&d, &street_id("w2~n1~n2")).is_some(), "it comes back with the next run");
    assert_eq!((d.vm.status(), model::open(&*d.storage).unwrap().rev), (Status::Synced, 1));
}

#[test]
fn a_device_that_missed_an_off_and_on_again_merges_keeps_its_own_records_and_removes_nothing() {
    // a_device_that_missed_an_off_and_on_...: Review Focus 6
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 100_000);
    let mine = edit_street(&laptop, 1, 100);
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 200_000);
    phone.vm.known(&ada());
    assert!(record_of(&phone, &street_id(&mine)).is_some());
    // another device turns storage off and on again and makes a place: the counter is at 1 again, as the phone's revision is
    server.cycle();
    let tablet = device(&server, T0 + 300_000);
    let theirs = edit_street(&tablet, 2, 100);
    tablet.vm.known(&ada());
    assert_eq!(server.live(), [format!("street/{theirs}")]);
    let told = Rc::new(RefCell::new(Vec::new()));
    let t = told.clone();
    hub::register(|| {}, move |changes: &[Change]| t.borrow_mut().extend(changes.iter().map(|c| (c.id.name(), c.origin.clone()))));
    let before = server.calls.borrow().len();
    phone.vm.sync();
    assert_eq!(
        server.calls.borrow()[before..],
        ["pull 1", "pull 0", "push 1 keepalive=false"],
        "reset, the whole new copy, then what the phone has and it lacks"
    );
    assert!(record_of(&phone, &street_id(&mine)).is_some(), "what the phone had is kept ...");
    assert!(record_of(&phone, &street_id(&theirs)).is_some(), "... and what the other device made arrives");
    assert_eq!(server.live().len(), 2, "the phone's record is sent to the new copy");
    assert_eq!(*told.borrow(), [(format!("street/{theirs}"), Origin::Remote)], "nothing the phone had was removed or replaced");
    assert_eq!(phone.vm.status(), Status::Synced);
}

#[test]
fn a_failed_apply_does_not_advance_the_revision_and_nothing_is_sent_over_it() {
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 100_000);
    edit_street(&laptop, 1, 100);
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 200_000);
    phone.storage.refuse(FIRST_EDITS); // the browser's storage is full
    phone.vm.known(&ada());
    assert_eq!(phone.vm.status(), Status::NotSynced);
    assert_eq!(model::open(&*phone.storage).unwrap().rev, 0, "it will pull that page again");
    assert_eq!(server.calls.borrow().iter().filter(|c| c.starts_with("push") && c.contains("keepalive")).count(), 1, "only the laptop's push");
    phone.storage.refuse_nothing();
    phone.vm.refresh();
    assert_eq!(width(&phone, 1), width(&laptop, 1));
}

#[test]
fn rules_made_before_syncing_are_renamed_once_so_two_devices_r1_never_meet() {
    hub::reset();
    let server = ServerSim::new();
    let ring = vec![[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]];
    let laptop = device(&server, T0 + 1_000);
    let phone = device(&server, T0 + 2_000);
    for (d, name) in [(&laptop, "Laptop"), (&phone, "Phone")] {
        let r = RestrictionStore::new(first(&d.ports.storage)).add(name, Rule::CarFree, ring.clone()).unwrap();
        assert_eq!(r.id, "r1", "both made their first rule before syncing");
        d.storage.with_randomness(true);
    }
    laptop.vm.known(&ada());
    phone.vm.known(&ada());
    laptop.vm.refresh();
    let live = server.live();
    assert_eq!(live.len(), 2, "{live:?}: two rules, not one");
    assert!(live.iter().all(|k| k.starts_with("rule/r-")), "{live:?}");
    for d in [&laptop, &phone] {
        let names: Vec<String> = RestrictionStore::new(first(&d.ports.storage)).all().into_iter().map(|r| r.name).collect();
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(RestrictionStore::new(first(&d.ports.storage)).raw("r1").is_none());
    }
}

#[test]
fn a_rule_removed_on_one_device_is_removed_on_the_other() {
    hub::reset();
    let server = ServerSim::new();
    let ring = vec![[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]];
    let laptop = device(&server, T0 + 1_000);
    laptop.storage.with_randomness(true);
    let rule = RestrictionStore::new(first(&laptop.ports.storage)).add("Zone", Rule::CarFree, ring).unwrap();
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 2_000);
    phone.vm.known(&ada());
    assert_eq!(RestrictionStore::new(first(&phone.ports.storage)).all().len(), 1);
    laptop.storage.set_now(T0 + 3_000);
    assert!(RestrictionStore::new(first(&laptop.ports.storage)).remove(&rule.id));
    laptop.vm.refresh();
    assert_eq!(server.tombstones(), 1);
    phone.vm.refresh();
    assert_eq!(RestrictionStore::new(first(&phone.ports.storage)).all().len(), 0);
}

#[test]
fn a_presentation_reaches_the_other_device_and_clearing_it_removes_it_there() {
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 1_000);
    let written = PresentationStore::new(first(&laptop.ports.storage));
    written.change_in(Locale::En, |p| p.set_title("Saint-Denis")).unwrap();
    laptop.vm.known(&ada());
    assert_eq!(server.live(), ["presentation/current"]);
    let phone = device(&server, T0 + 2_000);
    phone.vm.known(&ada());
    let read = PresentationStore::new(first(&phone.ports.storage));
    assert_eq!(read.load().title, "Saint-Denis");
    laptop.storage.set_now(T0 + 3_000);
    written.change_in(Locale::En, |p| p.set_title("")).unwrap();
    laptop.vm.refresh();
    assert_eq!((server.live().len(), server.tombstones()), (0, 1), "a blank presentation goes up as a removal");
    phone.vm.refresh();
    assert_eq!((read.load(), read.raw()), (Default::default(), None));
}

#[test]
fn a_language_chosen_before_any_pull_does_not_remove_the_presentation_made_elsewhere() {
    let theirs = json!({"version": 1, "language": "en", "title": "Theirs"});
    // The page's language, and what is chosen on it, with nothing else filled in.
    let cases: [(Locale, &[Locale]); 3] = [(Locale::FrCa, &[Locale::En]), (Locale::En, &[Locale::FrCa]), (Locale::FrCa, &[Locale::En, Locale::FrCa])];
    for (page, choices) in cases {
        hub::reset();
        let server = ServerSim::new();
        server.seed("presentation", "current", theirs.clone(), &cityloom_util_text_model::time::stamp(T0));
        let laptop = device(&server, T0 + 5_000);
        let mine = PresentationStore::new(first(&laptop.ports.storage));
        // later than the other device's work
        for language in choices {
            mine.change_in(page, |p| {
                p.language = *language;
                Ok(())
            })
            .unwrap();
        }
        let case = format!("{page:?} {choices:?}");
        assert!(local::ids(&crate::record_sources(), &laptop.ports.storage).iter().all(|id| id.kind != Kind::Presentation), "{case}: nothing to claim");
        laptop.vm.known(&ada());
        assert_eq!((server.live(), server.tombstones()), (vec!["presentation/current".to_string()], 0), "{case}");
        assert_eq!(server.row("presentation", "current").unwrap().body.as_ref(), Some(&theirs), "{case}");
        assert_eq!(mine.load().title, "Theirs", "{case}: and it arrives here");
    }
}

#[test]
fn a_photo_this_build_cannot_read_is_left_alone_and_the_rest_still_syncs() {
    hub::reset();
    let server = ServerSim::new();
    server.seed("photo", "ph-abc", json!({"jpeg": "AA=="}), &cityloom_util_text_model::time::stamp(T0));
    let laptop = device(&server, T0 + 1_000);
    let key = edit_street(&laptop, 1, 100);
    laptop.vm.known(&ada());
    assert!(server.live().contains(&format!("street/{key}")), "{:?}", server.live());
    assert_eq!(laptop.vm.status(), Status::Newer, "work on the server this build cannot keep, said where the status is");
    let doc = crate::sync::model::open(&*laptop.storage).unwrap();
    assert_eq!(doc.entry(&Id::new(Kind::Photo, "ph-abc")), None, "not adopted");
    assert_eq!(doc.rev, 0, "so it is pulled again, by a build that can read it");
    laptop.storage.set_now(T0 + 2_000);
    let second = edit_street(&laptop, 2, 100);
    laptop.vm.refresh();
    assert!(server.live().contains(&format!("street/{second}")), "{:?}", server.live());
}

#[test]
fn a_presentation_this_build_cannot_read_is_left_alone_on_both_sides() {
    let unreadable = [json!({"version": 2, "title": "Newer"}), json!({"version": 1, "title": 5})];
    // Without a presentation of its own on this device, and with an older one still waiting to go up.
    for (body, have_mine) in unreadable.iter().flat_map(|body| [(body, false), (body, true)]) {
        hub::reset();
        let server = ServerSim::new();
        server.seed("presentation", "current", body.clone(), &cityloom_util_text_model::time::stamp(T0 + 5_000));
        let laptop = device(&server, T0 + 1_000);
        let mine = PresentationStore::new(first(&laptop.ports.storage));
        if have_mine {
            mine.change_in(Locale::En, |p| p.set_title("Mine")).unwrap();
        }
        let key = edit_street(&laptop, 1, 100);
        laptop.vm.known(&ada());
        let case = format!("{body}, {have_mine}");
        assert!(server.live().contains(&format!("street/{key}")), "{case}: {:?}", server.live());
        // A change of this device's own that the server will not take still waits, and is said so.
        assert_eq!(laptop.vm.status(), if have_mine { Status::NotSynced } else { Status::Newer }, "{case}");
        assert_eq!(server.row("presentation", "current").unwrap().body.as_ref(), Some(body), "{case}: not written over");
        assert_eq!(mine.load().title, if have_mine { "Mine" } else { "" }, "{case}");
        assert_eq!(crate::sync::model::open(&*laptop.storage).unwrap().rev, 0, "{case}: pulled again later");
    }
}

#[test]
fn signing_out_stops_syncing_but_keeps_the_marks_and_disabling_clears_them() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    d.vm.known(&ada());
    d.vm.stop();
    assert_eq!(d.vm.status(), Status::Off);
    edit_street(&d, 1, 100); // signed out: marked, not sent
    assert_eq!(d.scheduler.pending(), 0);
    assert_eq!(server.live().len(), 0);
    assert!(model::open(&*d.storage).unwrap().has_pending(&|_| true));
    d.vm.known(&ada()); // signs in again
    assert_eq!(server.live().len(), 1, "the work made signed out goes up");
    d.vm.disable();
    let doc = model::open(&*d.storage).unwrap();
    assert_eq!((doc.user.as_deref(), doc.rev, doc.epoch.as_deref()), (None, 0, None), "the server's numbers are forgotten");
    assert_eq!(d.vm.status_text(), None);
}

#[test]
fn signed_out_from_the_server_on_a_pull_stops_syncing_and_keeps_the_work_waiting() {
    hub::reset();
    let (mut ports, _, storage, scheduler) = test_ports_with_time();
    let work = Rc::new(FakeWorkSync::default());
    ports.work = work.clone();
    storage.set_now(T0);
    let store = CityStore::sample(first(&ports.storage));
    let widen = |by: i32| {
        let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
        s.segments[0].width_mm -= by;
        s.segments[1].width_mm += by;
        assert!(store.write_street(1, s));
        store.open().street_record(1).unwrap().0
    };
    let key = widen(100);
    let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
    vm.known(&ada());
    // the session ended meanwhile: the server says nobody is signed in
    assert!(work.answer(WorkReply::Page(Err(WorkError::SignedOut))));
    assert_eq!(vm.status(), Status::Off);
    assert_eq!(vm.status_text(), None);
    assert!(work.calls().is_empty(), "no push followed the refusal: {:?}", work.calls());
    // signed out: a later edit is marked, not scheduled
    widen(50);
    assert_eq!(scheduler.pending(), 0, "nothing is scheduled once signed out");
    assert!(model::open(&*storage).unwrap().has_pending(&|_| true), "the work still waits to be sent");
    assert!(local::read(&crate::record_sources(), &ports.storage, &street_id(&key)).is_some(), "the browser's work stays");
}

#[test]
fn signed_out_from_the_server_on_a_push_stops_syncing_and_keeps_both_places_waiting() {
    let (work, _, storage, scheduler, vm, ports) = two_waiting_places();
    assert!(work.answer(WorkReply::Pushed(Err(WorkError::SignedOut))));
    assert_eq!(vm.status(), Status::Off);
    assert_eq!(vm.status_text(), None);
    assert!(work.calls().is_empty(), "no retry, one at a time or otherwise: {:?}", work.calls());
    let doc = model::open(&*storage).unwrap();
    assert_eq!(doc.records.len(), 2);
    assert!(doc.records.values().all(|e| e.pending && !e.blocked), "both places still wait, neither is blocked");
    let store = CityStore::sample(first(&ports.storage));
    let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
    s.segments[0].width_mm -= 50;
    s.segments[1].width_mm += 50;
    assert!(store.write_street(1, s));
    assert_eq!(scheduler.pending(), 0, "nothing is scheduled once signed out");
    scheduler.advance(10_000);
    assert!(work.calls().is_empty(), "nothing more is asked of the server: {:?}", work.calls());
}

#[test]
fn a_sync_document_from_a_newer_cityloom_pauses_the_sync_leaves_it_alone_and_is_said_once() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    let newer = r#"{"version":99,"user":"ada","records":{"street/w1":{"from":"the future"}}}"#;
    d.storage.remember(model::SYNC_KEY, newer);
    edit_street(&d, 1, 100);
    d.vm.known(&ada());
    assert_eq!(d.vm.status(), Status::Paused);
    assert_eq!(d.vm.status_text().as_deref(), Some("Syncing is paused"));
    assert_eq!(
        d.announcer.take(),
        [
            "Syncing is paused: some of the work saved in this browser was written by a newer version of CityLoom or cannot be read, so it is neither sent nor changed."
        ]
    );
    d.vm.refresh();
    assert!(d.announcer.take().is_empty(), "said once");
    assert_eq!(d.vm.status(), Status::Paused);
    assert_eq!(d.storage.recall(model::SYNC_KEY).as_deref(), Some(newer), "the newer document is neither read nor replaced");
    assert!(server.calls.borrow().is_empty(), "the server is never called: {:?}", server.calls.borrow());
    assert!(server.live().is_empty());
}

#[test]
fn stopping_releases_a_request_queued_behind_a_run_that_is_going() {
    use cityloom_util_ports_model::ports::test_ports_full;
    hub::reset();
    let t = test_ports_full();
    let vm = SyncVm::new(t.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
    vm.known(&ada()); // a run starts and waits for the server
    let told = Rc::new(Cell::new(false));
    let c = told.clone();
    vm.enable("ada", Box::new(move |_| c.set(true))); // queued behind that run
    assert!(!told.get(), "still waiting for the next run");
    vm.stop();
    assert!(told.get(), "signing out does not leave the Account page waiting for ever");
}

#[test]
fn a_person_who_never_chose_server_storage_is_never_synced() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    edit_street(&d, 1, 100);
    for choice in [None, Some(false)] {
        d.vm.known(&Me { store_on_server: choice, ..ada() });
        assert_eq!(d.vm.status(), Status::Off);
    }
    assert!(server.calls.borrow().is_empty());
}

#[test]
fn a_record_the_server_superseded_is_published_so_an_open_editor_reloads_and_is_told_its_change_lost() {
    let (work, _, _, _, _, _) = two_waiting_places();
    let told = Rc::new(RefCell::new(Vec::new()));
    let t = told.clone();
    hub::register(|| {}, move |changes: &[Change]| t.borrow_mut().extend(changes.iter().map(|c| (c.id.name(), c.origin.clone()))));
    let batch = match work.calls().as_slice() {
        [WorkCall::Push { batch, .. }] => batch.clone(),
        other => panic!("{other:?}"),
    };
    let theirs = WorkRecord {
        kind: "street".into(),
        key: batch[0].key.clone(),
        rev: 5,
        edited_at: cityloom_util_text_model::time::stamp(T0 + 60_000),
        deleted: false,
        body: Some(stamped(json!({"theirs": true}))),
        error: None,
    };
    let results = vec![
        WorkResult { kind: "street".into(), key: batch[0].key.clone(), status: WorkStatus::Superseded, rev: 5, record: Some(theirs) },
        WorkResult { kind: "street".into(), key: batch[1].key.clone(), status: WorkStatus::Accepted, rev: 6, record: None },
    ];
    assert!(work.answer(WorkReply::Pushed(Ok(WorkPushed { rev: 6, results }))));
    assert_eq!(*told.borrow(), [(format!("street/{}", batch[0].key), Origin::Replaced)]);
}

#[test]
fn what_was_applied_before_a_store_refused_a_record_is_still_published() {
    hub::reset();
    let server = ServerSim::new();
    let ring = vec![[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]];
    let laptop = device(&server, T0 + 100_000);
    edit_street(&laptop, 1, 100);
    RestrictionStore::new(first(&laptop.ports.storage)).add("Zone", Rule::CarFree, ring).unwrap();
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 200_000);
    phone.storage.refuse(FIRST_EDITS); // the street cannot be kept, the rule can
    let told = Rc::new(RefCell::new(Vec::new()));
    let t = told.clone();
    hub::register(|| {}, move |changes: &[Change]| t.borrow_mut().extend(changes.iter().map(|c| c.id.name())));
    phone.vm.known(&ada());
    assert_eq!(*told.borrow(), ["rule/r1"]);
}

#[test]
fn a_batch_413_does_not_send_the_rest_of_the_backlog_one_record_per_call() {
    hub::reset();
    let (mut ports, _, storage, _) = test_ports_with_time();
    let work = Rc::new(FakeWorkSync::default());
    ports.work = work.clone();
    storage.set_now(T0);
    let store = CityStore::sample(first(&ports.storage));
    for edge in [1, 2, 3] {
        let mut s = store.open().street_editor(edge, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(store.write_street(edge, s));
    }
    let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
    vm.known(&ada());
    assert!(work.answer(WorkReply::Page(Ok(page(0)))));
    assert!(work.answer(WorkReply::Pushed(Err(WorkError::TooLarge("batch".into())))));
    let one = match work.calls().as_slice() {
        [WorkCall::Push { batch, .. }] => batch.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(one.len(), 1);
    let taken = WorkResult { kind: "street".into(), key: one[0].key.clone(), status: WorkStatus::Accepted, rev: 1, record: None };
    assert!(work.answer(WorkReply::Pushed(Ok(WorkPushed { rev: 1, results: vec![taken] }))));
    match work.calls().as_slice() {
        [WorkCall::Push { batch, .. }] => assert_eq!(batch.len(), 2, "the rest goes together again"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn enabling_during_a_run_waits_for_the_run_it_triggers() {
    hub::reset();
    let (mut ports, _, storage, scheduler) = test_ports_with_time();
    let work = Rc::new(FakeWorkSync::default());
    ports.work = work.clone();
    storage.set_now(T0);
    let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
    vm.known(&ada()); // a run is going: its pull is not answered yet
    let reports = Rc::new(RefCell::new(Vec::new()));
    let r = reports.clone();
    vm.enable("ada", Box::new(move |x| r.borrow_mut().push(x)));
    assert!(work.answer(WorkReply::Page(Ok(page(0)))));
    assert!(reports.borrow().is_empty(), "the run that was going is not the merge enable asked for");
    scheduler.advance(10_000);
    assert!(work.answer(WorkReply::Page(Ok(page(0)))));
    assert_eq!(reports.borrow().len(), 1);
}

#[test]
fn a_device_that_saw_storage_go_off_keeps_its_edit_times_so_it_cannot_overwrite_a_later_edit_when_it_returns() {
    // T1: both devices have S; T2: storage off; T3: the laptop edits S; T4: storage on; T5: the phone returns.
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 100_000);
    let key = edit_street(&laptop, 1, 100);
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 110_000);
    phone.vm.known(&ada());
    assert_eq!(width(&phone, 1), width(&laptop, 1));
    // storage goes off; the phone's open page learns it from a 409
    server.rows.borrow_mut().clear();
    server.storing.set(false);
    phone.vm.refresh();
    assert_eq!(phone.vm.status(), Status::Off);
    laptop.vm.disable();
    // the laptop edits S with storage off
    laptop.storage.set_now(T0 + 300_000);
    edit_street(&laptop, 1, 200);
    let edited = width(&laptop, 1);
    // storage is turned on again, on the laptop
    server.storing.set(true);
    server.cycle();
    laptop.storage.set_now(T0 + 400_000);
    laptop.vm.enable("ada", Box::new(|_| {}));
    assert!(server.row("street", &key).unwrap().body.is_some());
    // the phone returns, later still
    phone.storage.set_now(T0 + 500_000);
    phone.vm.known(&ada());
    assert_eq!(width(&phone, 1), edited, "the laptop's later edit reached the phone");
    assert_eq!(width(&laptop, 1), edited, "and the phone's older copy did not overwrite it on the server");
    assert_eq!(server.row("street", &key).unwrap().edited_at, cityloom_util_text_model::time::stamp(T0 + 300_000));
}

#[test]
fn a_damaged_sync_document_is_copied_aside_once_and_its_records_are_claimed_so_that_the_servers_copy_wins() {
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 100_000);
    let key = edit_street(&laptop, 1, 100);
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 110_000);
    phone.vm.known(&ada());
    // the laptop edits again, later; the phone's sync document is damaged
    laptop.storage.set_now(T0 + 200_000);
    edit_street(&laptop, 1, 150);
    laptop.vm.refresh();
    let theirs = width(&laptop, 1);
    phone.storage.remember(model::SYNC_KEY, "{damaged");
    // work the server does not have: it goes up
    phone.storage.set_now(T0 + 300_000);
    let own = edit_street(&phone, 2, 100);
    phone.vm.refresh();
    assert_eq!(phone.storage.recall(model::DAMAGED_KEY).as_deref(), Some("{damaged"), "copied aside");
    assert_eq!(width(&phone, 1), theirs, "the server's later copy won over the phone's stale one");
    assert!(server.live().contains(&format!("street/{own}")), "what only the phone had went up");
    assert!(server.row("street", &key).unwrap().edited_at > cityloom_util_text_model::time::stamp(T0 + 100_000));
}

#[test]
fn a_store_that_was_unusable_at_the_first_claim_still_has_its_records_claimed_as_old_work_when_it_recovers() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    let key = edit_street(&d, 1, 100);
    let edits = d.storage.recall(FIRST_EDITS).unwrap();
    // the sync document is damaged, and for a while the edits document is a newer build's
    d.storage.remember(model::SYNC_KEY, "{damaged");
    d.storage.remember(FIRST_EDITS, r#"{"version":99}"#);
    server.seed("street", &key, stamped(json!({"theirs": true})), "2027-01-15T07:00:00.000Z");
    d.vm.known(&ada());
    // the build is back (a rule keeps the document busy meanwhile), later
    d.storage.remember(FIRST_EDITS, &edits);
    d.storage.set_now(T0 + 600_000);
    d.vm.refresh();
    assert_eq!(record_of(&d, &street_id(&key)), Some(stamped(json!({"theirs": true}))), "the server's copy won over the street that came back");
    assert_eq!(server.row("street", &key).unwrap().body, Some(stamped(json!({"theirs": true}))));
}

#[test]
fn a_corrupt_record_in_a_pull_does_not_move_the_revision_past_it_and_comes_back_once_the_server_can_open_it() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    server.seed("street", "w1~n1~n2", stamped(json!({"fine": true})), "2027-01-15T07:00:00.000Z");
    server.seed_corrupt("street", "w2~n1~n2", "2027-01-15T07:00:01.000Z");
    d.vm.known(&ada());
    assert!(record_of(&d, &street_id("w1~n1~n2")).is_some(), "the readable record is applied");
    assert!(record_of(&d, &street_id("w2~n1~n2")).is_none());
    assert_eq!(model::open(&*d.storage).unwrap().rev, 1, "the revision stops just before the record that was skipped, past the one kept");
    assert_eq!(server.calls.borrow().iter().filter(|c| c.starts_with("push")).count(), 0, "nothing is sent over it");
    // the server can open it now
    server.rows.borrow_mut().get_mut(&("street".to_string(), "w2~n1~n2".to_string())).map(|r| {
        r.corrupt = false;
        r.body = Some(stamped(json!({"repaired": true})));
    });
    d.vm.refresh();
    assert_eq!(record_of(&d, &street_id("w2~n1~n2")), Some(stamped(json!({"repaired": true}))));
    assert_eq!(model::open(&*d.storage).unwrap().rev, 2);
}

#[test]
fn a_superseded_record_that_cannot_be_applied_is_not_sent_again_in_the_same_run() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    let key = edit_street(&d, 1, 100); // marked at T0
    // the server holds a later edit of the place that it cannot open
    server.seed_corrupt("street", &key, "2027-01-15T09:00:00.000Z");
    d.vm.known(&ada());
    let pushes = server.calls.borrow().iter().filter(|c| c.starts_with("push")).count();
    assert!(pushes <= 1, "the same record was sent {pushes} times in one run");
    assert!(server.row("street", &key).unwrap().corrupt, "the server's record was not overwritten");
    assert_eq!(d.vm.status(), Status::NotSynced, "the place still waits");
    assert!(model::open(&*d.storage).unwrap().has_pending(&|_| true), "and stays marked");
}

#[test]
fn a_later_edit_of_a_street_replaces_a_record_the_server_cannot_open() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    let key = edit_street(&d, 1, 100); // marked at T0
    server.seed_corrupt("street", &key, "2027-01-15T07:00:00.000Z");
    d.vm.known(&ada());
    let row = server.row("street", &key).unwrap();
    assert!(!row.corrupt && row.body == record_of(&d, &street_id(&key)), "the edit took its place");
    assert_eq!(d.vm.status(), Status::Synced);
}

#[test]
fn a_tab_that_still_believes_in_the_previous_account_does_not_sync_under_the_new_ones_cookie() {
    hub::reset();
    let server = ServerSim::new();
    *server.user.borrow_mut() = Some("bob".into()); // the browser's cookie is Bob's
    let tab2 = device(&server, T0 + 100_000);
    edit_street(&tab2, 1, 100);
    let bob = Me { id: "bob".into(), display_name: "Bob".into(), store_on_server: Some(true), identities: vec![] };
    tab2.vm.known(&bob);
    // tab 1 was open as Ada and is shown again
    let tab1 = SyncVm::new(tab2.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
    let asked = Rc::new(Cell::new(0));
    let a = asked.clone();
    tab1.on_account_changed(Box::new(move || a.set(a.get() + 1)));
    let before = model::open(&*tab2.storage).unwrap();
    let calls = server.calls.borrow().len();
    tab1.known(&ada());
    assert_eq!(model::open(&*tab2.storage).unwrap(), before, "Ada's tab leaves the sync document as Bob's tab left it");
    assert_eq!(*server.calls.borrow().last().unwrap(), "pull 0", "it asked and stopped");
    assert_eq!(server.calls.borrow().len(), calls + 1, "and sent nothing");
    assert_eq!((asked.get(), tab1.status()), (1, Status::Off), "the page is told to read the session again");
    tab2.vm.refresh();
    assert_eq!(server.calls.borrow().iter().filter(|c| c.starts_with("push")).count(), 1, "the store is not sent again");
    assert_eq!(model::open(&*tab2.storage).unwrap().user.as_deref(), Some("bob"));
}

/// The project `project`'s own view of the device's storage, as its pages will have it.
fn in_project(d: &Device, project: &str) -> Rc<dyn Storage> {
    Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(d.ports.storage.clone(), project))
}

/// As `edit_street`, in `project`.
fn edit_street_in(d: &Device, project: &str, edge: u32, by: i32) -> String {
    let store = CityStore::sample(in_project(d, project));
    let mut s = store.open().street_editor(edge, 0).unwrap().snapshot();
    s.segments[0].width_mm -= by;
    s.segments[1].width_mm += by;
    assert!(store.write_street(edge, s));
    store.open().street_record(edge).unwrap().0
}

fn width_in(d: &Device, project: &str, edge: u32) -> i32 {
    CityStore::sample(in_project(d, project)).open().street_editor(edge, 0).unwrap().snapshot().segments[0].width_mm
}

#[test]
fn two_projects_records_go_up_and_come_down_on_another_device_each_in_its_project() {
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 1_000);
    let plateau = ProjectStore::new(laptop.ports.storage.clone()).create("Plateau").unwrap();
    let key = edit_street_in(&laptop, "first", 1, 100);
    assert_eq!(edit_street_in(&laptop, &plateau.id, 1, 300), key, "the same place in both projects");
    laptop.vm.known(&ada());
    let live = server.live();
    for name in [format!("street/{key}"), format!("street/{}:{key}", plateau.id), format!("project/{}", plateau.id)] {
        assert!(live.contains(&name), "{name} in {live:?}");
    }
    let phone = device(&server, T0 + 2_000);
    phone.vm.known(&ada());
    let listed = ProjectStore::new(phone.ports.storage.clone()).list();
    assert_eq!(listed.iter().filter(|p| !p.placeholder).cloned().collect::<Vec<_>>(), vec![plateau.clone()]);
    // no device here made the first project (moving existing work into it is not part of this test): its places came
    // without its record, so it stands as a placeholder that reaches them
    assert!(listed.iter().any(|p| p.id == "first" && p.placeholder), "{listed:?}");
    assert!(!server.live().contains(&"project/first".to_string()), "and a placeholder is never sent");
    assert_eq!(width_in(&phone, "first", 1), width_in(&laptop, "first", 1));
    assert_eq!(width_in(&phone, &plateau.id, 1), width_in(&laptop, &plateau.id, 1));
    assert_ne!(width_in(&phone, "first", 1), width_in(&phone, &plateau.id, 1), "each project kept its own");
}

#[test]
#[should_panic(expected = "root storage")]
fn the_sync_refuses_a_projects_storage() {
    let (mut ports, _, storage, _) = test_ports_with_time();
    ports.storage = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(storage, "p1"));
    SyncVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
}

#[test]
fn opting_in_uploads_all_local_projects() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0 + 1_000);
    let store = ProjectStore::new(d.ports.storage.clone());
    let a = store.create("A").unwrap();
    let b = store.create("B").unwrap();
    let ka = edit_street_in(&d, &a.id, 1, 100);
    let kb = edit_street_in(&d, &b.id, 2, 100);
    let kf = edit_street_in(&d, "first", 3, 100);
    let report = Rc::new(Cell::new(Report::default()));
    let r = report.clone();
    d.vm.enable("ada", Box::new(move |x| r.set(x)));
    assert!(report.get().ok);
    let mut live = server.live();
    live.sort();
    let mut want = vec![
        format!("project/{}", a.id),
        format!("project/{}", b.id),
        // each new project starts on Québec (MTQ), and its profile travels with it (CLM-113)
        format!("standards/{}:current", a.id),
        format!("standards/{}:current", b.id),
        format!("street/{}:{ka}", a.id),
        format!("street/{}:{kb}", b.id),
        format!("street/{kf}"),
    ];
    want.sort();
    assert_eq!(live, want);
}

/// The merge report says "places" (streets, junctions, rules, the area): a project's own record is no place, so it
/// is counted neither way.
#[test]
fn the_merge_report_counts_places_and_not_the_projects_own_records() {
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 1_000);
    let plateau = ProjectStore::new(laptop.ports.storage.clone()).create("Plateau").unwrap();
    edit_street_in(&laptop, &plateau.id, 1, 100);
    let report = Rc::new(Cell::new(Report::default()));
    let r = report.clone();
    laptop.vm.enable("ada", Box::new(move |x| r.set(x)));
    assert!(server.live().contains(&format!("project/{}", plateau.id)), "the project's record went up");
    assert_eq!((report.get().ok, report.get().sent, report.get().received), (true, 1, 0), "one street sent");
    let phone = device(&server, T0 + 2_000);
    let report = Rc::new(Cell::new(Report::default()));
    let r = report.clone();
    phone.vm.enable("ada", Box::new(move |x| r.set(x)));
    assert!(ProjectStore::new(phone.ports.storage.clone()).get(&plateau.id).is_some(), "the project's record came down");
    assert_eq!((report.get().ok, report.get().sent, report.get().received), (true, 0, 1), "one street received");
}

/// A full pull drops what the server no longer lists; of that, only places count as received.
#[test]
fn a_resync_counts_the_places_it_drops_and_not_a_projects_own_record() {
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 1_000);
    let plateau = ProjectStore::new(laptop.ports.storage.clone()).create("Plateau").unwrap();
    let key = edit_street_in(&laptop, "first", 1, 100);
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 2_000);
    phone.vm.known(&ada());
    assert!(ProjectStore::new(phone.ports.storage.clone()).get(&plateau.id).is_some());
    server.purge("project", &plateau.id); // both gone, with tombstones nobody saw
    server.purge("street", &key);
    let report = Rc::new(Cell::new(Report::default()));
    let r = report.clone();
    phone.vm.enable("ada", Box::new(move |x| r.set(x)));
    assert!(ProjectStore::new(phone.ports.storage.clone()).get(&plateau.id).is_none(), "the project is dropped");
    assert_eq!(record_of(&phone, &street_id(&key)), None, "and the street");
    assert_eq!((report.get().ok, report.get().received), (true, 1), "only the street counts");
}

#[test]
fn a_project_deleted_on_one_device_is_gone_from_the_other_with_its_places_and_its_server_rows() {
    hub::reset();
    let server = ServerSim::new();
    let laptop = device(&server, T0 + 1_000);
    let store = ProjectStore::new(laptop.ports.storage.clone());
    let plateau = store.create("Plateau").unwrap();
    let key = edit_street_in(&laptop, &plateau.id, 1, 100);
    edit_street_in(&laptop, "first", 1, 100);
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 2_000);
    phone.vm.known(&ada());
    let gone = street_id(&format!("{}:{key}", plateau.id));
    assert!(record_of(&phone, &gone).is_some());
    laptop.storage.set_now(T0 + 3_000);
    assert!(store.delete(&plateau.id, &crate::PresentationDocument));
    laptop.vm.refresh();
    assert_eq!(server.live(), [format!("street/{key}")], "only the first project's street is left on the server");
    phone.storage.set_now(T0 + 4_000);
    phone.vm.refresh();
    assert!(ProjectStore::new(phone.ports.storage.clone()).get(&plateau.id).is_none());
    assert_eq!(record_of(&phone, &gone), None);
    assert!(record_of(&phone, &street_id(&key)).is_some());
    assert!(!local::ids(&crate::record_sources(), &phone.ports.storage).contains(&gone));
}

#[test]
fn numbered_rules_of_every_project_are_renamed_once_under_their_project() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0 + 1_000);
    let p = ProjectStore::new(d.ports.storage.clone()).create("Plateau").unwrap();
    let ring = vec![[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]];
    for project in ["first", p.id.as_str()] {
        assert_eq!(RestrictionStore::new(in_project(&d, project)).add("Zone", Rule::CarFree, ring.clone()).unwrap().id, "r1");
    }
    d.storage.with_randomness(true);
    d.vm.known(&ada());
    let rules: Vec<String> = server.live().into_iter().filter(|k| k.starts_with("rule/")).collect();
    assert_eq!(rules.len(), 2, "{rules:?}");
    assert!(rules.iter().any(|k| k.starts_with("rule/r-")), "{rules:?}");
    assert!(rules.iter().any(|k| k.starts_with(&format!("rule/{}:r-", p.id))), "{rules:?}");
    for project in ["first", p.id.as_str()] {
        assert!(RestrictionStore::new(in_project(&d, project)).raw("r1").is_none(), "{project}");
    }
}

/// A browser whose server answers with a fake the test drives, its first pull asked and not yet answered.
fn pulling() -> (Rc<FakeWorkSync>, Rc<MemoryStorage>, Rc<SyncVm>) {
    hub::reset();
    let (mut ports, _, storage, _) = test_ports_with_time();
    let work = Rc::new(FakeWorkSync::default());
    ports.work = work.clone();
    storage.set_now(T0);
    let vm = SyncVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
    (work, storage, vm)
}

/// The server's live street `key`, at revision `rev`.
fn live_street(key: &str, rev: i64, body: Value) -> WorkRecord {
    WorkRecord { kind: "street".into(), key: key.into(), rev, edited_at: "2027-01-15T07:00:00.000Z".into(), deleted: false, body: Some(body), error: None }
}

#[test]
fn a_pulled_stale_record_is_not_kept_and_is_answered_with_its_removal() {
    let (work, storage, vm) = pulling();
    // this device still holds its own stale copy of the place
    storage.remember(FIRST_EDITS, &json!({"version": 5, "streets": {"w1~n1~n2": {"ways": [1]}}}).to_string());
    vm.known(&ada());
    let stale = live_street("w1~n1~n2", 4, json!({"ways": [1], "street": {"from": "an older build"}}));
    assert!(work.answer(WorkReply::Page(Ok(WorkPage { records: vec![stale], ..page(4) }))));
    assert!(!storage.recall(FIRST_EDITS).unwrap().contains("w1~n1~n2"), "neither the pulled record nor the local copy is kept");
    let entry = model::open(&*storage).unwrap().entry(&street_id("w1~n1~n2")).cloned().unwrap();
    assert!(entry.pending && entry.deleted && !entry.blocked);
    assert_eq!((entry.rev, entry.edited_at), (4, cityloom_util_text_model::time::stamp(T0)), "on top of the server's revision, edited now");
    match work.calls().as_slice() {
        [WorkCall::Push { batch, .. }] => {
            assert_eq!(batch.len(), 1);
            assert_eq!((batch[0].key.as_str(), batch[0].deleted, batch[0].base_rev, &batch[0].body), ("w1~n1~n2", true, 4, &None));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_pulled_stamped_record_is_kept_as_before() {
    let (work, storage, vm) = pulling();
    vm.known(&ada());
    let body = json!({"ways": [1], "street": {"x": 1}, "import": crate::city::edits::STALE_BEFORE_IMPORT});
    assert!(work.answer(WorkReply::Page(Ok(WorkPage { records: vec![live_street("w1~n1~n2", 4, body.clone())], ..page(4) }))));
    let root: Rc<dyn Storage> = storage.clone();
    assert_eq!(local::read(&crate::record_sources(), &root, &street_id("w1~n1~n2")), Some(body));
    let entry = model::open(&*storage).unwrap().entry(&street_id("w1~n1~n2")).cloned().unwrap();
    assert!(!entry.pending && !entry.deleted && entry.rev == 4, "the server's record is what this device has");
    assert!(work.calls().is_empty(), "nothing goes back");
}

/// Keeps a stamped copy of street `key` on the device, its entry waiting to be sent or synced at revision 2.
fn stamped_copy(storage: &Rc<MemoryStorage>, key: &str, pending: bool) -> Value {
    let root: Rc<dyn Storage> = storage.clone();
    let mine = stamped(json!({"ways": [1], "street": {"mine": true}}));
    assert!(local::write(&crate::record_sources(), &root, &street_id(key), &mine));
    let mut doc = model::open(&**storage).unwrap();
    let entry = model::Entry { edited_at: "2027-01-15T07:30:00.000Z".into(), pending, deleted: false, rev: 2, blocked: false };
    doc.records.insert(street_id(key).name(), entry);
    assert!(model::save(&**storage, &doc));
    mine
}

/// The one push the fake was asked, as (key, deleted, base_rev, body).
fn the_push(work: &FakeWorkSync) -> (String, bool, i64, Option<Value>) {
    match work.calls().as_slice() {
        [WorkCall::Push { batch, .. }] if batch.len() == 1 => (batch[0].key.clone(), batch[0].deleted, batch[0].base_rev, batch[0].body.clone()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_pulled_stale_record_does_not_remove_a_stamped_copy_which_is_sent_over_it_waiting_or_not() {
    for pending in [true, false] {
        let (work, storage, vm) = pulling();
        let mine = stamped_copy(&storage, "w1~n1~n2", pending);
        vm.known(&ada());
        let stale = live_street("w1~n1~n2", 4, json!({"ways": [1], "street": {"from": "an older build"}}));
        assert!(work.answer(WorkReply::Page(Ok(WorkPage { records: vec![stale], ..page(4) }))));
        let root: Rc<dyn Storage> = storage.clone();
        assert_eq!(local::read(&crate::record_sources(), &root, &street_id("w1~n1~n2")), Some(mine.clone()), "pending {pending}: the copy is kept");
        let entry = model::open(&*storage).unwrap().entry(&street_id("w1~n1~n2")).cloned().unwrap();
        assert!(entry.pending && !entry.deleted, "pending {pending}");
        assert_eq!((entry.rev, entry.edited_at), (4, cityloom_util_text_model::time::stamp(T0)), "pending {pending}: on top of the stale revision, edited now");
        assert_eq!(the_push(&work), ("w1~n1~n2".to_string(), false, 4, Some(mine)), "pending {pending}");
    }
}

#[test]
fn a_stale_record_that_supersedes_a_stamped_copy_does_not_remove_it_and_the_copy_goes_again_over_it() {
    let (work, storage, vm) = pulling();
    let mine = stamped_copy(&storage, "w1~n1~n2", true);
    vm.known(&ada());
    assert!(work.answer(WorkReply::Page(Ok(page(2)))));
    assert_eq!(the_push(&work).3, Some(mine.clone()), "the copy goes up");
    // an older build's tab got there first: the server answers with its stale record
    let stale = live_street("w1~n1~n2", 5, json!({"ways": [1], "street": {"from": "an older build"}}));
    let superseded = WorkResult { kind: "street".into(), key: "w1~n1~n2".into(), status: WorkStatus::Superseded, rev: 5, record: Some(stale) };
    assert!(work.answer(WorkReply::Pushed(Ok(WorkPushed { rev: 5, results: vec![superseded] }))));
    let root: Rc<dyn Storage> = storage.clone();
    assert_eq!(local::read(&crate::record_sources(), &root, &street_id("w1~n1~n2")), Some(mine.clone()), "the copy is kept");
    assert_eq!(the_push(&work), ("w1~n1~n2".to_string(), false, 5, Some(mine)), "and sent again on top of the stale revision");
}

/// Makes `d`'s sync document one an older build wrote: no `kinds`, and moved past the server's revision `rev` as such a
/// build does past a record of a kind it does not know.
fn as_older_build(d: &Device, rev: i64) {
    let raw = d.storage.recall("cityloom-sync").expect("a sync document");
    let mut doc: Value = serde_json::from_str(&raw).unwrap();
    doc.as_object_mut().unwrap().remove("kinds");
    doc["rev"] = json!(rev);
    d.storage.remember("cityloom-sync", &doc.to_string());
}

#[test]
fn a_document_from_before_the_kind_pulls_everything_once() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    d.vm.known(&ada());
    let profile = json!({"version": 1, "profile": {"shipped": "qc-mtq"}});
    server.seed("standards", "current", profile.clone(), "2027-01-15T07:00:00.000Z");
    as_older_build(&d, server.rev.get());
    let before = server.calls.borrow().len();
    d.vm.refresh();
    assert_eq!(server.calls.borrow()[before], "pull 0", "the records an older build stepped over are pulled again");
    assert_eq!(record_of(&d, &Id::new(Kind::Standards, "current")), Some(profile));
    assert_eq!(model::open(&*d.storage).unwrap().kinds, model::KINDS);
    let before = server.calls.borrow().len();
    d.vm.refresh();
    assert_eq!(server.calls.borrow()[before], format!("pull {}", server.rev.get()), "once is enough");
}

#[test]
fn a_catch_up_that_skips_a_record_is_done_and_pulls_again_only_from_it() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    d.vm.known(&ada());
    let mtq = json!({"version": 1, "profile": {"shipped": "qc-mtq"}});
    server.seed("standards", "p1:current", mtq.clone(), "2027-01-15T07:00:00.000Z");
    server.seed("standards", "current", json!({"version": 2, "profile": {"later": true}}), "2027-01-15T07:00:00.000Z");
    let unreadable = server.rev.get();
    server.seed("standards", "p2:current", mtq, "2027-01-15T07:00:00.000Z");
    as_older_build(&d, server.rev.get());
    d.vm.refresh();
    let doc = model::open(&*d.storage).unwrap();
    assert_eq!(doc.kinds, model::KINDS, "the catch-up has seen everything");
    assert_eq!(doc.rev, unreadable - 1, "the revision stops just before the record it could not keep");
    let before = server.calls.borrow().len();
    d.vm.refresh();
    assert_eq!(server.calls.borrow()[before], format!("pull {}", unreadable - 1), "only from it, not everything again");
}

#[test]
fn the_catch_up_pull_keeps_pending_work() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    d.vm.known(&ada());
    as_older_build(&d, server.rev.get());
    d.storage.set_now(T0 + 50_000);
    let key = edit_street(&d, 4, 100);
    d.vm.refresh();
    assert!(record_of(&d, &street_id(&key)).is_some(), "what waited is kept");
    assert!(server.live().contains(&format!("street/{key}")), "and sent");
}

#[test]
fn a_profile_this_build_cannot_read_is_left_alone_and_the_rest_still_syncs() {
    hub::reset();
    let server = ServerSim::new();
    let d = device(&server, T0);
    for (key, body) in [("current", json!({"version": 2, "profile": {"later": true}})), ("p9:current", json!({"version": 1, "profile": 7}))] {
        server.seed("standards", key, body, "2027-01-15T07:00:00.000Z");
    }
    d.storage.set_now(T0 + 50_000);
    let key = edit_street(&d, 4, 100);
    d.vm.known(&ada());
    assert!(server.live().contains(&format!("street/{key}")), "the device's work still goes up");
    assert_eq!(record_of(&d, &Id::new(Kind::Standards, "current")), None, "nothing this build cannot read is kept");
    assert!(d.storage.recall("cityloom-project-standards@first").is_none());
    assert_eq!(model::open(&*d.storage).unwrap().rev, 0, "the revision stays before them, so a later build takes them");
    // Shown where the status is, in words that say why, rather than said once in the live region, where a later
    // message ("merged", "updated from another device") would replace it before it is heard.
    assert_eq!(d.vm.status(), Status::Newer, "not all of the work is here");
    assert_eq!(d.vm.status_text().as_deref(), Some("Some work on the server cannot be read by this version of CityLoom"));
    d.vm.refresh();
    assert_eq!(d.vm.status(), Status::Newer, "until CityLoom is updated");
    // an edit not yet sent says so first: it is what the person can act on
    server.fail_pushes.set(true);
    edit_street(&d, 5, 100);
    d.vm.refresh();
    assert_eq!(d.vm.status(), Status::NotSynced);
}

// ---- what the sync does with each kind of record ----

// A body here is stamped with the importer of the cutoff (11), and the edits document it goes in is written as
// version 17: both stand in the stored texts below.
const STAMP: &str = "2027-01-15T08:00:00.000Z";
const HOME: &str = "area=45.5000,-73.6000&name=Home";
const RING: [[f64; 2]; 3] = [[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]];
const NO_PROJECT: &str = r#"{"projects":[],"version":1}"#;
/// The edits document once its one street is removed: a section no record was ever kept in is not written.
const NO_STREETS: &str = r#"{"streets":{},"version":17}"#;

/// The list holding `id`, a project named Plateau.
fn list_of(id: &str) -> String {
    format!(r#"{{"projects":[{{"area":"{HOME}","created_at":"{STAMP}","id":"{id}","name":"Plateau"}}],"version":1}}"#)
}

fn browser() -> (Rc<dyn Storage>, Rc<MemoryStorage>) {
    let (ports, _, storage, _) = test_ports_with_time();
    storage.set_now(T0);
    (ports.storage, storage)
}

/// Everything the browser keeps, by key.
fn all_kept(storage: &MemoryStorage) -> BTreeMap<String, String> {
    storage.keys().into_iter().filter_map(|key| storage.recall(&key).map(|value| (key, value))).collect()
}

fn with(before: &BTreeMap<String, String>, key: &str, value: &str) -> BTreeMap<String, String> {
    let mut after = before.clone();
    after.insert(key.to_string(), value.to_string());
    after
}

/// The key of `project`'s record of `kind` (not its wire key).
fn key_of(kind: Kind, project: &str) -> &str {
    match kind {
        Kind::Street => "w1~n1~n2",
        Kind::Junction => "n7",
        Kind::Rule => "r-abc",
        Kind::Milestone => "m-abc",
        Kind::Area | Kind::Presentation | Kind::Standards => "current",
        Kind::Project => project,
        Kind::Photo => "photo-1",
    }
}

fn id_of(kind: Kind, project: &str) -> Id {
    let key = key_of(kind, project);
    if kind == Kind::Project { Id::new(kind, key) } else { Id::new(kind, &cityloom_util_ports_model::project_id::wire_key(project, key)) }
}

fn body_of(kind: Kind) -> Value {
    match kind {
        Kind::Street => json!({"ways": [1], "import": 11}),
        Kind::Junction => json!({"nodes": [7], "import": 11}),
        Kind::Rule => json!({"name": "R", "rule": {"kind": "car_free"}, "ring": RING}),
        Kind::Milestone => json!({"name": "One"}),
        Kind::Presentation => json!({"version": 1, "title": "T"}),
        Kind::Area => json!({"query": HOME}),
        Kind::Standards => json!({"version": 1, "profile": "builtin"}),
        Kind::Project => json!({"name": "Plateau", "area": HOME, "created_at": STAMP}),
        Kind::Photo => shot_body("photo-1"),
    }
}

/// Where `project` keeps a record of `kind`, the text kept once `body_of` is written, and once it is removed again.
/// None for a photo, which the photo store keeps.
fn kept_as(kind: Kind, project: &str) -> Option<(String, String, String)> {
    let rules =
        r#"{"next_id":1,"restrictions":{"r-abc":{"name":"R","ring":[[-73.6,45.52],[-73.59,45.52],[-73.59,45.53]],"rule":{"kind":"car_free"}}},"version":1}"#;
    let (base, written, removed): (&str, String, &str) = match kind {
        Kind::Street => ("cityloom-edits", r#"{"streets":{"w1~n1~n2":{"import":11,"ways":[1]}},"version":17}"#.into(), NO_STREETS),
        Kind::Junction => ("cityloom-edits", r#"{"junctions":{"n7":{"import":11,"nodes":[7]}},"version":17}"#.into(), r#"{"junctions":{},"version":17}"#),
        Kind::Rule => ("cityloom-restrictions", rules.into(), r#"{"next_id":1,"restrictions":{},"version":1}"#),
        Kind::Milestone => ("cityloom-milestones", r#"{"milestones":{"m-abc":{"name":"One"}},"version":1}"#.into(), r#"{"milestones":{},"version":1}"#),
        Kind::Presentation => ("cityloom-presentation", r#"{"title":"T","version":1}"#.into(), ""),
        // The chosen area is never removed.
        Kind::Area => ("cityloom-area", HOME.into(), HOME),
        Kind::Standards => ("cityloom-project-standards", r#"{"profile":"builtin","version":1}"#.into(), ""),
        Kind::Project => return Some(("cityloom-projects".into(), list_of(project), NO_PROJECT.into())),
        Kind::Photo => return None,
    };
    Some((format!("{base}@{project}"), written, removed.into()))
}

/// The photo `id` through `local::Photos`, in a browser of its own: written to the store, listed once a step names it,
/// read back and removed.
fn photo_round_trips(project: &str, id: &Id) {
    let (s, memory) = browser();
    memory.remember("cityloom-projects", &list_of(project));
    let store = Rc::new(MemoryPhotos::default());
    let photos = local::Photos::new(Rc::new(crate::record_sources()), store.clone());
    let key = format!("{project}:photo-1");
    let before = all_kept(&memory);
    let written = Rc::new(Cell::new(None));
    let told = written.clone();
    photos.write(&s, id, &body_of(Kind::Photo), Box::new(move |done| told.set(Some(done))));
    assert_eq!(written.get(), Some(true), "{key}");
    assert_eq!(held(&*store, &key), Some(shot("photo-1")), "{key}");
    assert_eq!(all_kept(&memory), before, "nothing but the store is written: {key}");

    name_shot(&s, project, "photo-1");
    assert!(local::named(&crate::record_sources(), &s, &id.key), "{key}");
    assert!(local::ids(&crate::record_sources(), &s).contains(id), "{key}");
    assert_eq!(photos.read(&id.key), None, "not asked yet");
    photos.load(vec![id.key.clone()], Box::new(|missing| assert_eq!(missing, Vec::<String>::new())));
    assert_eq!(photos.read(&id.key), Some(body_of(Kind::Photo)), "{key}");

    let removed = Rc::new(Cell::new(None));
    let told = removed.clone();
    photos.remove(id, Box::new(move |done| told.set(Some(done))));
    assert_eq!((removed.get(), held(&*store, &key)), (Some(true), None), "{key}");
}

#[test]
fn every_kind_round_trips() {
    for project in ["first", "p1"] {
        for kind in Kind::ALL {
            let case = format!("{project} {kind:?}");
            let (s, memory) = browser();
            let mut listed = Vec::new();
            // every project but the one the record is of: that one is what is written
            if kind != Kind::Project {
                memory.remember("cityloom-projects", &list_of(project));
                listed.push(Id::new(Kind::Project, project));
            }
            let (id, body) = (id_of(kind, project), body_of(kind));
            let before = all_kept(&memory);
            let kept = kept_as(kind, project);
            assert!(local::usable(&crate::record_sources(), &s, kind), "{case}");
            assert_eq!(local::ids(&crate::record_sources(), &s), listed, "{case}");
            assert_eq!(local::read(&crate::record_sources(), &s, &id), None, "{case}");
            assert!(local::keeps(&crate::record_sources(), &id, &body), "{case}");
            assert_eq!(local::write(&crate::record_sources(), &s, &id, &body), kind != Kind::Photo, "{case}");
            let written = kept.as_ref().map_or_else(|| before.clone(), |(key, written, _)| with(&before, key, written));
            assert_eq!(all_kept(&memory), written, "{case}");
            let mut holds = listed.clone();
            if kind != Kind::Photo {
                holds.insert(0, id.clone());
            }
            assert_eq!(local::ids(&crate::record_sources(), &s), holds, "{case}");
            let read = match kind {
                Kind::Photo => None,
                Kind::Project => Some(json!({"id": project, "name": "Plateau", "area": HOME, "created_at": STAMP})),
                _ => Some(body.clone()),
            };
            assert_eq!(local::read(&crate::record_sources(), &s, &id), read, "{case}");
            // a photo is removed by `local::Photos` alone
            assert_eq!(local::remove(&crate::record_sources(), &s, &id), kind != Kind::Photo, "{case}");
            if kind == Kind::Photo {
                photo_round_trips(project, &id);
            }
            let removed = kept.as_ref().map_or_else(|| before.clone(), |(key, _, removed)| with(&before, key, removed));
            assert_eq!(all_kept(&memory), removed, "{case}");
            assert_eq!(local::ids(&crate::record_sources(), &s), if kind == Kind::Area { holds } else { listed }, "{case}");
        }
    }
}

#[test]
fn every_record_is_listed_by_project_and_kind_and_then_the_projects_that_are_the_persons() {
    let (s, memory) = browser();
    let entry = |id: &str, more: &str| format!(r#"{{"area":"{HOME}","created_at":"{STAMP}","id":"{id}","name":"N"{more}}}"#);
    let list = format!(r#"{{"projects":[{},{},{}],"version":1}}"#, entry("p1", ""), entry("first", ""), entry("p2", r#","placeholder":true"#));
    memory.remember("cityloom-projects", &list);
    let kinds = [Kind::Street, Kind::Junction, Kind::Rule, Kind::Milestone, Kind::Presentation, Kind::Area, Kind::Standards];
    for project in ["p2", "p1", "first"] {
        for kind in kinds.iter().rev() {
            assert!(local::write(&crate::record_sources(), &s, &id_of(*kind, project), &body_of(*kind)), "{project} {kind:?}");
        }
    }
    assert!(local::write(&crate::record_sources(), &s, &Id::new(Kind::Street, "has space"), &body_of(Kind::Street)), "kept, though the server would refuse it");
    let mut expected: Vec<Id> = ["first", "p1", "p2"].into_iter().flat_map(|project| kinds.iter().map(move |kind| id_of(*kind, project))).collect();
    expected.extend([Id::new(Kind::Project, "p1"), Id::new(Kind::Project, "first")]);
    assert_eq!(local::ids(&crate::record_sources(), &s), expected);
    assert_eq!(local::read(&crate::record_sources(), &s, &Id::new(Kind::Project, "p2")), None, "a placeholder is not sent");
    assert_eq!(local::read(&crate::record_sources(), &s, &Id::new(Kind::Project, "p9")), None);
    assert_eq!(
        local::read(&crate::record_sources(), &s, &Id::new(Kind::Project, "first")),
        Some(json!({"id": "first", "name": "N", "area": HOME, "created_at": STAMP}))
    );
}

#[test]
fn legacy_work_is_held() {
    let (s, memory) = browser();
    assert!(local::legacy_hold(&crate::record_sources(), &s).is_none());
    let old_edits = r#"{"junctions":{"n7":{"import":11,"nodes":[7]}},"streets":{"w1~n1~n2":{"import":11,"ways":[1]},"w2":{"import":11}},"version":17}"#;
    let old_rules =
        r#"{"next_id":1,"restrictions":{"r-abc":{"name":"R","ring":[[-73.6,45.52],[-73.59,45.52],[-73.59,45.53]],"rule":{"kind":"car_free"}}},"version":1}"#;
    memory.remember("cityloom-edits", old_edits);
    memory.remember("cityloom-restrictions", old_rules);
    memory.remember("cityloom-area", HOME);
    // while the move can still run, no place is sent or changed; the projects are
    for kind in Kind::ALL {
        assert_eq!(local::usable(&crate::record_sources(), &s, kind), kind == Kind::Project, "{kind:?}");
    }
    memory.remember("cityloom-projects", &list_of("p1"));
    for kind in Kind::ALL {
        assert!(local::usable(&crate::record_sources(), &s, kind), "another project is listed, so nothing waits: {kind:?}");
    }
    assert!(local::write(&crate::record_sources(), &s, &Id::new(Kind::Street, "w2"), &body_of(Kind::Street)), "`first` holds w2");
    let holds = |hold: &local::LegacyHold, held: &[Kind]| {
        for project in ["first", "p1"] {
            for kind in Kind::ALL {
                assert_eq!(hold.holds(&id_of(kind, project)), project == "first" && held.contains(&kind), "{project} {kind:?}");
            }
        }
    };
    let hold = local::legacy_hold(&crate::record_sources(), &s).expect("a move is unfinished");
    holds(&hold, &[Kind::Street, Kind::Junction, Kind::Rule, Kind::Area]);
    assert!(!hold.holds(&Id::new(Kind::Street, "w2")), "`first` holds it");
    assert!(!hold.holds(&Id::new(Kind::Street, "w9")), "neither does: a removal");
    assert!(!hold.holds(&Id::new(Kind::Junction, "n9")));
    assert!(!hold.holds(&Id::new(Kind::Rule, "r-9")));
    for kind in [Kind::Street, Kind::Junction, Kind::Rule, Kind::Area] {
        assert!(local::write(&crate::record_sources(), &s, &id_of(kind, "first"), &body_of(kind)), "{kind:?}");
    }
    holds(&hold, &[Kind::Street, Kind::Junction, Kind::Rule, Kind::Area]);
    holds(&local::legacy_hold(&crate::record_sources(), &s).unwrap(), &[]);
}

#[test]
fn a_stale_edit_is_neither_listed_nor_written() {
    for project in ["first", "p1"] {
        let (s, memory) = browser();
        memory.remember("cityloom-projects", &list_of(project));
        let mut listed = vec![Id::new(Kind::Project, project)];
        let edits_key = format!("cityloom-edits@{project}");
        let stored = r#"{"junctions":{"n7":{"import":10,"nodes":[7]}},"streets":{"w1~n1~n2":{"ways":[1]},"w2":{"import":11}},"version":17}"#;
        memory.remember(&edits_key, stored);
        let (street, junction) = (id_of(Kind::Street, project), id_of(Kind::Junction, project));
        let fresh = Id::new(Kind::Street, &cityloom_util_ports_model::project_id::wire_key(project, "w2"));
        listed.insert(0, fresh.clone());
        assert_eq!(local::ids(&crate::record_sources(), &s), listed, "{project}");
        assert_eq!((local::read(&crate::record_sources(), &s, &street), local::read(&crate::record_sources(), &s, &junction)), (None, None), "{project}");
        assert_eq!(local::read(&crate::record_sources(), &s, &fresh), Some(json!({"import": 11})), "{project}");
        let before = all_kept(&memory);
        for (id, body) in [(&street, json!({"ways": [1]})), (&junction, json!({"import": 10})), (&fresh, json!({"import": 10, "new": true}))] {
            assert!(local::keeps(&crate::record_sources(), id, &body), "{project} {id:?}");
            assert!(local::write(&crate::record_sources(), &s, id, &body), "done with: {project} {id:?}");
        }
        assert_eq!(all_kept(&memory), before, "{project}");
        assert!(local::remove(&crate::record_sources(), &s, &street) && local::remove(&crate::record_sources(), &s, &junction), "{project}");
        assert_eq!(memory.recall(&edits_key).as_deref(), Some(r#"{"junctions":{},"streets":{"w2":{"import":11}},"version":17}"#), "{project}");
    }
    // the answer yes also lets a project the list lacks be added
    let (s, memory) = browser();
    assert!(local::write(&crate::record_sources(), &s, &Id::new(Kind::Street, "p9:w1"), &json!({"import": 10})));
    let area = cityloom_util_place_model::area::default_area().to_query();
    let list = format!(r#"{{"projects":[{{"area":"{area}","created_at":"{STAMP}","id":"p9","name":"Project","placeholder":true}}],"version":1}}"#);
    assert_eq!(all_kept(&memory), BTreeMap::from([("cityloom-projects".to_string(), list)]));
}

#[test]
fn an_unreadable_document_pauses_its_kind() {
    let cases: [(&str, &[Kind]); 5] = [
        ("cityloom-edits", &[Kind::Street, Kind::Junction]),
        ("cityloom-restrictions", &[Kind::Rule]),
        ("cityloom-milestones", &[Kind::Milestone]),
        ("cityloom-presentation", &[Kind::Presentation]),
        ("cityloom-project-standards", &[Kind::Standards]),
    ];
    for (base, paused) in cases {
        for bad in ["{broken", r#"{"version":99}"#] {
            for project in ["first", "p1"] {
                let case = format!("{base}@{project} {bad}");
                let (s, memory) = browser();
                memory.remember("cityloom-projects", &list_of("p1"));
                memory.remember(&format!("{base}@{project}"), bad);
                for kind in Kind::ALL {
                    assert_eq!(local::usable(&crate::record_sources(), &s, kind), !paused.contains(&kind), "{case} {kind:?}");
                }
                let before = all_kept(&memory);
                assert_eq!(local::ids(&crate::record_sources(), &s), [Id::new(Kind::Project, "p1")], "{case}");
                for &kind in paused {
                    let id = id_of(kind, project);
                    assert_eq!(local::read(&crate::record_sources(), &s, &id), None, "{case} {kind:?}");
                    assert!(!local::write(&crate::record_sources(), &s, &id, &body_of(kind)), "{case} {kind:?}");
                    assert!(!local::remove(&crate::record_sources(), &s, &id), "{case} {kind:?}");
                }
                assert_eq!(all_kept(&memory), before, "not written over, nor copied aside: {case}");
                // the kind is paused, yet a write for the project whose document is sound is still a write
                let other = if project == "first" { "p1" } else { "first" };
                for &kind in paused {
                    assert!(local::write(&crate::record_sources(), &s, &id_of(kind, other), &body_of(kind)), "{case} {kind:?}");
                }
            }
        }
    }
}

#[test]
fn an_unreadable_project_list_blocks_writes_but_allows_street_removal() {
    for bad in ["{broken", r#"{"version":99,"projects":[]}"#] {
        let (s, memory) = browser();
        assert!(local::write(&crate::record_sources(), &s, &id_of(Kind::Street, "first"), &body_of(Kind::Street)));
        memory.remember("cityloom-projects", bad);
        for kind in Kind::ALL {
            assert_eq!(local::usable(&crate::record_sources(), &s, kind), kind != Kind::Project, "{bad} {kind:?}");
        }
        assert_eq!(local::ids(&crate::record_sources(), &s), [id_of(Kind::Street, "first")], "{bad}");
        let before = all_kept(&memory);
        for project in ["first", "p1"] {
            for kind in Kind::ALL {
                assert!(!local::write(&crate::record_sources(), &s, &id_of(kind, project), &body_of(kind)), "no list, no write: {bad} {project} {kind:?}");
            }
        }
        assert_eq!(local::read(&crate::record_sources(), &s, &Id::new(Kind::Project, "p1")), None, "{bad}");
        assert!(!local::remove(&crate::record_sources(), &s, &Id::new(Kind::Project, "p1")), "{bad}");
        assert_eq!(all_kept(&memory), before, "{bad}");
        assert!(local::remove(&crate::record_sources(), &s, &id_of(Kind::Street, "first")), "a removal does not read the list: {bad}");
        assert_eq!(memory.recall("cityloom-edits@first").as_deref(), Some(NO_STREETS), "{bad}");
    }
}

#[test]
fn what_is_not_a_record_is_refused_and_what_is_not_there_is_removed_already() {
    let (s, memory) = browser();
    let empty = BTreeMap::new();
    for kind in Kind::ALL {
        // a photo is removed by `local::Photos` alone
        assert_eq!(local::remove(&crate::record_sources(), &s, &id_of(kind, "first")), kind != Kind::Photo, "{kind:?}");
        assert_eq!(local::remove(&crate::record_sources(), &s, &id_of(kind, "p8")), kind != Kind::Photo, "{kind:?}");
    }
    assert_eq!(all_kept(&memory), empty, "nothing is written for them");

    let project = Id::new(Kind::Project, "p1");
    for body in [json!("text"), json!({"name": "No area"}), json!({"name": "X", "area": "area=nonsense", "created_at": STAMP})] {
        assert!(local::keeps(&crate::record_sources(), &project, &body), "{body}");
        assert!(!local::write(&crate::record_sources(), &s, &project, &body), "{body}");
    }
    assert!(!local::write(&crate::record_sources(), &s, &Id::new(Kind::Project, "Not An Id"), &body_of(Kind::Project)));
    for body in [json!({"query": "area=nonsense"}), json!({"query": 1}), json!({})] {
        assert!(local::keeps(&crate::record_sources(), &id_of(Kind::Area, "first"), &body), "{body}");
        assert!(!local::write(&crate::record_sources(), &s, &id_of(Kind::Area, "first"), &body), "{body}");
    }
    for (id, body) in [
        (Id::new(Kind::Presentation, "other"), body_of(Kind::Presentation)),
        (id_of(Kind::Presentation, "first"), json!({"version": 9})),
        (id_of(Kind::Standards, "first"), json!({"version": 1, "profile": "nothing"})),
        (id_of(Kind::Photo, "first"), json!({"bytes": "..."})),
    ] {
        assert!(!local::keeps(&crate::record_sources(), &id, &body), "{id:?}");
        assert!(!local::write(&crate::record_sources(), &s, &id, &body), "{id:?}");
        assert_eq!(local::read(&crate::record_sources(), &s, &id), None, "{id:?}");
    }
    assert_eq!(all_kept(&memory), empty);
    for kind in [Kind::Street, Kind::Junction, Kind::Rule, Kind::Milestone] {
        assert!(local::keeps(&crate::record_sources(), &id_of(kind, "first"), &json!({"anything": 1})), "{kind:?}");
    }

    // only the project's one presentation is the record, for reading, writing and removing
    let presentation = id_of(Kind::Presentation, "first");
    assert!(local::write(&crate::record_sources(), &s, &presentation, &body_of(Kind::Presentation)));
    let other = Id::new(Kind::Presentation, "other");
    let before = all_kept(&memory);
    assert_eq!(local::read(&crate::record_sources(), &s, &other), None);
    assert!(local::remove(&crate::record_sources(), &s, &other));
    assert_eq!(all_kept(&memory), before);

    // the key names the project, and a project the server sent is no placeholder
    let (s, memory) = browser();
    let body = json!({"id": "other", "name": "Plateau", "area": HOME, "created_at": STAMP, "placeholder": true});
    assert!(local::write(&crate::record_sources(), &s, &project, &body));
    assert_eq!(all_kept(&memory), BTreeMap::from([("cityloom-projects".to_string(), list_of("p1"))]));
}

#[test]
fn a_record_of_a_project_the_list_lacks_adds_a_placeholder_except_a_profile() {
    let area = cityloom_util_place_model::area::default_area().to_query();
    let placeholder =
        |id: &str| format!(r#"{{"projects":[{{"area":"{area}","created_at":"{STAMP}","id":"{id}","name":"Project","placeholder":true}}],"version":1}}"#);
    // the first project is one the list may lack, like any other
    for project in ["first", "p9"] {
        for kind in Kind::ALL {
            if matches!(kind, Kind::Project | Kind::Photo) {
                continue;
            }
            let (s, memory) = browser();
            assert!(local::write(&crate::record_sources(), &s, &id_of(kind, project), &body_of(kind)), "{project} {kind:?}");
            let (key, written, _) = kept_as(kind, project).unwrap();
            let mut expected = BTreeMap::from([(key, written)]);
            if kind != Kind::Standards {
                expected.insert("cityloom-projects".into(), placeholder(project));
            }
            assert_eq!(all_kept(&memory), expected, "{project} {kind:?}");
        }
    }
    // a browser that will not keep the placeholder keeps the record and says no
    let (s, memory) = browser();
    memory.refuse("cityloom-projects");
    assert!(!local::write(&crate::record_sources(), &s, &id_of(Kind::Street, "p9"), &body_of(Kind::Street)));
    let (key, written, _) = kept_as(Kind::Street, "p9").unwrap();
    assert_eq!(all_kept(&memory), BTreeMap::from([(key, written)]));
    // one that will not keep the record adds no placeholder
    let (s, memory) = browser();
    memory.refuse("cityloom-edits@p9");
    assert!(!local::write(&crate::record_sources(), &s, &id_of(Kind::Street, "p9"), &body_of(Kind::Street)));
    assert_eq!(all_kept(&memory), BTreeMap::new());
}

#[test]
fn numbered_rules_are_renamed_in_every_readable_project_and_one_already_sent_is_removed_there() {
    let (work, storage, vm) = pulling();
    let root: Rc<dyn Storage> = storage.clone();
    let projects = ProjectStore::new(root.clone());
    let (one, two) = (projects.create("One").unwrap().id, projects.create("Two").unwrap().id);
    assert_eq!((one.as_str(), two.as_str()), ("p1", "p2"));
    let in_project = |id: &str| -> Rc<dyn Storage> { Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(root.clone(), id)) };
    for project in ["first", "p1"] {
        assert_eq!(RestrictionStore::new(in_project(project)).add("Zone", Rule::CarFree, RING.to_vec()).unwrap().id, "r1");
    }
    storage.remember("cityloom-restrictions@p2", "{broken");
    let mut doc = model::open(&*storage).unwrap();
    doc.user = Some("ada".into());
    doc.records
        .insert("rule/p1:r1".into(), model::Entry { edited_at: "2027-01-15T07:00:00.000Z".into(), pending: false, deleted: false, rev: 5, blocked: false });
    model::save(&*storage, &doc);
    storage.with_randomness(true);
    storage.set_now(T0 + 1_000);
    vm.known(&ada());
    assert_eq!(work.calls().len(), 1, "the pull");
    let renamed = |project: &str| {
        let ids = RestrictionStore::new(in_project(project)).raw_ids();
        assert!(ids.len() == 1 && ids[0].starts_with("r-"), "{project}: {ids:?}");
        ids[0].clone()
    };
    let (first_new, one_new) = (renamed("first"), renamed("p1"));
    assert_ne!(first_new, one_new);
    assert_eq!(storage.recall("cityloom-restrictions@p2").as_deref(), Some("{broken"), "left as it is");
    let doc = model::open(&*storage).unwrap();
    let rules: Vec<(String, bool, bool, i64, String)> = doc
        .records
        .iter()
        .filter(|(name, _)| name.starts_with("rule/"))
        .map(|(name, e)| (name.clone(), e.pending, e.deleted, e.rev, e.edited_at.clone()))
        .collect();
    let now = cityloom_util_text_model::time::stamp(T0 + 1_000);
    let mut expected = vec![
        (format!("rule/{first_new}"), true, false, 0, now.clone()),
        (format!("rule/p1:{one_new}"), true, false, 0, now.clone()),
        ("rule/p1:r1".to_string(), true, true, 5, now),
    ];
    expected.sort();
    assert_eq!(rules, expected, "an old id never sent is forgotten");
}

// ---- photos ----

/// The bytes of every test photo, and as the record carries them.
const SHOT: [u8; 3] = [1, 2, 3];
const SHOT64: &str = "AQID";

fn shot(id: &str) -> Photo {
    Photo { id: id.to_string(), alt: "A crossing".into(), mime: "image/jpeg".into(), bytes: SHOT.to_vec() }
}

fn shot_body(id: &str) -> Value {
    json!({"id": id, "alt": "A crossing", "mime": "image/jpeg", "data": SHOT64})
}

fn device_with(server: &Rc<ServerSim>, now: u64, photos: Rc<dyn PhotoStore>) -> Device {
    let (mut ports, announcer, storage, scheduler) = test_ports_with_time();
    storage.set_now(now);
    ports.work = server.clone();
    ports.photos = photos;
    let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources()));
    Device { ports, storage, scheduler, announcer, vm }
}

fn photo_device(server: &Rc<ServerSim>, now: u64) -> (Device, Rc<MemoryPhotos>) {
    let photos = Rc::new(MemoryPhotos::default());
    (device_with(server, now, photos.clone()), photos)
}

/// Keeps a photo in `project`'s presentation as the panel does: the store first, then the step, then the mark.
fn add_shot(storage: &Rc<dyn Storage>, photos: &dyn PhotoStore, project: &str, id: &str) {
    photos.put(&format!("{project}:{id}"), shot(id), Box::new(|_| {}));
    name_shot(storage, project, id);
    let own = local::scoped(storage, project);
    model::mark(&*own, Kind::Photo, id, false);
}

/// Names the photo `id` in a step of `project`'s presentation, without a mark for the photo.
fn name_shot(storage: &Rc<dyn Storage>, project: &str, id: &str) {
    if project != "first" {
        assert!(ProjectStore::new(storage.clone()).ensure(project));
    }
    PresentationStore::new(local::scoped(storage, project))
        .change_in(Locale::En, |p| {
            if p.steps.is_empty() {
                p.add_step("n1")?;
            }
            p.add_photo(0, id)
        })
        .unwrap();
}

/// What the store holds under `key`.
fn held(photos: &dyn PhotoStore, key: &str) -> Option<Photo> {
    let found = Rc::new(RefCell::new(None));
    let answer = found.clone();
    photos.get(key, Box::new(move |photo| *answer.borrow_mut() = photo));
    found.take()
}

fn photo_entry(storage: &MemoryStorage, wire: &str) -> Option<model::Entry> {
    model::open(storage).unwrap().entry(&Id::new(Kind::Photo, wire)).cloned()
}

/// A photo store that reads and writes only when the test says, as IndexedDB answers later.
#[derive(Default)]
struct LateStore {
    kept: Rc<MemoryPhotos>,
    waiting: RefCell<Vec<Box<dyn FnOnce()>>>,
    refusing: Rc<Cell<bool>>,
    /// Whether `get` answers later too.
    late_get: Cell<bool>,
}

impl LateStore {
    fn answer(&self) {
        for answer in self.waiting.take() {
            answer();
        }
    }
}

impl PhotoStore for LateStore {
    fn put(&self, key: &str, photo: Photo, done: Box<dyn FnOnce(Result<(), PhotoError>)>) {
        let (kept, refusing, key) = (self.kept.clone(), self.refusing.clone(), key.to_string());
        self.waiting.borrow_mut().push(Box::new(move || if refusing.get() { done(Err(PhotoError::Full)) } else { kept.put(&key, photo, done) }));
    }
    fn get(&self, key: &str, done: Box<dyn FnOnce(Option<Photo>)>) {
        if !self.late_get.get() {
            return self.kept.get(key, done);
        }
        let (kept, key) = (self.kept.clone(), key.to_string());
        self.waiting.borrow_mut().push(Box::new(move || kept.get(&key, done)));
    }
    fn get_many(&self, keys: Vec<String>, done: Box<dyn FnOnce(Vec<(String, Photo)>)>) {
        let kept = self.kept.clone();
        self.waiting.borrow_mut().push(Box::new(move || kept.get_many(keys, done)));
    }
    fn remove(&self, key: &str, done: Box<dyn FnOnce(bool)>) {
        self.kept.remove(key, done);
    }
    fn keys(&self, prefix: &str, done: Box<dyn FnOnce(Vec<String>)>) {
        self.kept.keys(prefix, done);
    }
}

#[test]
fn a_pending_photo_goes_up_alone_with_its_bytes() {
    for (project, wire) in [("first", "p-1"), ("p1", "p1:p-1")] {
        hub::reset();
        let server = ServerSim::new();
        let (d, photos) = photo_device(&server, T0);
        add_shot(&d.ports.storage, &*photos, project, "p-1");
        edit_street(&d, 1, 100);
        d.vm.known(&ada());
        assert_eq!(server.row("photo", wire).and_then(|r| r.body), Some(shot_body("p-1")), "{project}");
        assert_eq!(*server.calls.borrow(), ["pull 0", "push 2 keepalive=false", "push 1 keepalive=false"], "{project}: the photo goes last, alone");
        assert!(photo_entry(&d.storage, wire).is_some_and(|e| !e.pending && e.rev > 0), "{project}");
        assert_eq!(d.vm.status(), Status::Synced, "{project}");
    }
}

#[test]
fn a_photo_not_yet_read_stays_pending_and_other_kinds_go() {
    hub::reset();
    let server = ServerSim::new();
    let (d, photos) = photo_device(&server, T0);
    add_shot(&d.ports.storage, &*photos, "first", "p-1");
    photos.set_unavailable(true);
    let street = edit_street(&d, 1, 100);
    d.vm.known(&ada());
    assert_eq!(server.live(), ["presentation/current".to_string(), format!("street/{street}")]);
    assert_eq!(server.tombstones(), 0, "no body is not a removal");
    assert!(photo_entry(&d.storage, "p-1").is_some_and(|e| e.pending && !e.deleted && !e.blocked));
    assert_eq!(d.vm.status(), Status::NotSynced, "not paused");
    photos.set_unavailable(false);
    d.vm.refresh();
    assert!(server.row("photo", "p-1").is_some_and(|r| !r.deleted));
    assert_eq!(d.vm.status(), Status::Synced);
}

#[test]
fn a_photo_store_slow_to_answer_holds_back_no_other_kind_and_the_photo_goes_when_it_does() {
    hub::reset();
    let server = ServerSim::new();
    let late = Rc::new(LateStore::default());
    let d = device_with(&server, T0, late.clone());
    add_shot(&d.ports.storage, &*late.kept, "first", "p-1");
    edit_street(&d, 1, 100);
    d.vm.known(&ada());
    assert_eq!(server.live().len(), 2, "the street and the presentation: {:?}", server.live());
    d.storage.tick(5_000);
    let second = edit_street(&d, 2, 100);
    d.scheduler.advance(10_000);
    assert!(server.live().contains(&format!("street/{second}")), "a later write still goes");
    assert_eq!(server.tombstones(), 0);
    late.answer();
    d.scheduler.advance(10_000);
    assert!(server.row("photo", "p-1").is_some_and(|r| !r.deleted));
    assert_eq!(d.vm.status(), Status::Synced);
}

#[test]
fn a_photo_the_person_removed_goes_up_as_a_removal_whatever_the_store_says() {
    hub::reset();
    let server = ServerSim::new();
    let (d, photos) = photo_device(&server, T0);
    add_shot(&d.ports.storage, &*photos, "first", "p-1");
    d.vm.known(&ada());
    photos.set_unavailable(true);
    d.storage.tick(5_000);
    remove_shot_step(&d.ports.storage);
    d.vm.refresh();
    assert!(server.row("photo", "p-1").is_some_and(|r| r.deleted));
}

#[test]
fn a_pulled_photo_is_kept_in_the_photo_store() {
    hub::reset();
    let server = ServerSim::new();
    let at = cityloom_util_text_model::time::stamp(T0);
    server.seed("photo", "p-1", shot_body("p-1"), &at);
    server.seed("photo", "p1:p-2", shot_body("p-2"), &at);
    let (d, photos) = photo_device(&server, T0 + 1_000);
    d.vm.known(&ada());
    assert_eq!(held(&*photos, "first:p-1"), Some(shot("p-1")));
    assert_eq!(held(&*photos, "p1:p-2"), Some(shot("p-2")));
    assert!(ProjectStore::new(d.ports.storage.clone()).get("p1").is_some(), "its project is listed, so it can be reached");
    for wire in ["p-1", "p1:p-2"] {
        assert!(photo_entry(&d.storage, wire).is_some_and(|e| !e.pending && !e.deleted && e.rev > 0), "{wire}");
    }
    assert_eq!(model::open(&*d.storage).unwrap().rev, 2);
    assert_eq!(*server.calls.borrow(), ["pull 0"], "nothing goes back up");
}

#[test]
fn a_pulled_photo_deletion_removes_it() {
    hub::reset();
    let server = ServerSim::new();
    let (laptop, mine) = photo_device(&server, T0 + 1_000);
    add_shot(&laptop.ports.storage, &*mine, "first", "p-1");
    laptop.vm.known(&ada());
    let (phone, theirs) = photo_device(&server, T0 + 2_000);
    phone.vm.known(&ada());
    assert!(held(&*theirs, "first:p-1").is_some());
    laptop.storage.set_now(T0 + 3_000);
    remove_shot_step(&laptop.ports.storage);
    laptop.vm.refresh();
    phone.vm.refresh();
    assert_eq!(held(&*theirs, "first:p-1"), None);
    assert!(photo_entry(&phone.storage, "p-1").is_some_and(|e| !e.pending && e.deleted));
    assert_eq!(model::open(&*phone.storage).unwrap().rev, server.rev.get());
}

#[test]
fn a_photo_refused_as_too_large_is_blocked_alone() {
    for limit in ["record", "bytes", "records"] {
        hub::reset();
        let (mut ports, announcer, storage, _) = test_ports_with_time();
        let work = Rc::new(FakeWorkSync::default());
        let photos = Rc::new(MemoryPhotos::default());
        ports.work = work.clone();
        ports.photos = photos.clone();
        storage.set_now(T0);
        add_shot(&ports.storage, &*photos, "first", "p-1");
        let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources()));
        vm.known(&ada());
        assert!(work.answer(WorkReply::Page(Ok(page(0)))));
        let kinds = |work: &FakeWorkSync| match work.calls().as_slice() {
            [WorkCall::Push { batch, .. }] => batch.iter().map(|p| p.kind.clone()).collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };
        assert_eq!(kinds(&work), ["presentation"]);
        let taken = WorkResult { kind: "presentation".into(), key: "current".into(), status: WorkStatus::Accepted, rev: 1, record: None };
        assert!(work.answer(WorkReply::Pushed(Ok(WorkPushed { rev: 1, results: vec![taken] }))));
        assert_eq!(kinds(&work), ["photo"]);
        assert!(work.answer(WorkReply::Pushed(Err(WorkError::TooLarge(limit.into())))));
        assert!(work.calls().is_empty(), "{limit}");
        assert!(photo_entry(&storage, "p-1").is_some_and(|e| e.blocked && e.pending), "{limit}");
        assert_eq!(announcer.take(), ["The server has no room for a photo of your presentation, so it stays on this device only."], "{limit}");
        // the account is not held to be full over one photo: later work still goes
        let store = CityStore::sample(first(&ports.storage));
        let mut s = store.open().street_editor(1, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(store.write_street(1, s));
        vm.refresh();
        assert!(work.answer(WorkReply::Page(Ok(page(1)))));
        assert_eq!(kinds(&work), ["street"], "{limit}");
    }
}

#[test]
fn the_keepalive_push_carries_no_photo() {
    hub::reset();
    let (mut ports, _, storage, _) = test_ports_with_time();
    let work = Rc::new(FakeWorkSync::default());
    let photos = Rc::new(MemoryPhotos::default());
    ports.work = work.clone();
    ports.photos = photos.clone();
    storage.set_now(T0);
    add_shot(&ports.storage, &*photos, "first", "p-1");
    let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources()));
    vm.known(&ada());
    assert!(work.answer(WorkReply::Page(Ok(page(0)))));
    // the first push is still unanswered, so both are listed
    vm.leave();
    match work.calls().as_slice() {
        [WorkCall::Push { keepalive: false, .. }, WorkCall::Push { batch, keepalive: true }] => {
            assert_eq!(batch.iter().map(|p| p.kind.as_str()).collect::<Vec<_>>(), ["presentation"])
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_waiting_photo_that_is_nowhere_is_forgotten_and_one_still_named_waits() {
    hub::reset();
    let server = ServerSim::new();
    let (d, _photos) = photo_device(&server, T0);
    // swept before it was sent, or its presentation replaced
    model::mark(&*first(&d.ports.storage), Kind::Photo, "p-gone", false);
    // named by a step, and not on this device (yet)
    name_shot(&d.ports.storage, "first", "p-named");
    model::mark(&*first(&d.ports.storage), Kind::Photo, "p-named", false);
    d.vm.known(&ada());
    assert_eq!(photo_entry(&d.storage, "p-gone"), None, "dropped, not retried for ever");
    assert!(photo_entry(&d.storage, "p-named").is_some_and(|e| e.pending && !e.deleted));
    assert_eq!((server.live(), server.tombstones()), (vec!["presentation/current".to_string()], 0), "and never sent as a removal");
}

#[test]
fn a_photo_the_server_no_longer_lists_is_removed_from_the_store() {
    hub::reset();
    let server = ServerSim::new();
    let (d, photos) = photo_device(&server, T0);
    add_shot(&d.ports.storage, &*photos, "first", "p-1");
    d.vm.known(&ada());
    assert!(held(&*photos, "first:p-1").is_some());
    // no step names it any more: one the presentation still named would go back up
    d.storage.set_now(T0 + 1_000);
    PresentationStore::new(first(&d.ports.storage)).change_in(Locale::En, |p| p.remove_step(0)).unwrap();
    d.vm.refresh();
    server.purge("photo", "p-1");
    d.vm.refresh();
    assert_eq!(held(&*photos, "first:p-1"), None);
    assert_eq!(photo_entry(&d.storage, "p-1"), None);
    assert!(server.row("photo", "p-1").is_none(), "and never sent as a removal");
}

#[test]
fn a_photo_record_this_build_cannot_read_is_not_kept() {
    let unreadable = [
        json!({"id": "p-1"}),
        json!({"id": "p-1", "alt": "x", "mime": "image/jpeg", "data": "!!"}),
        json!({"alt": 1, "mime": "image/jpeg", "data": SHOT64}),
        // what a share link and an archive refuse too (`presentation::model::read_photo`)
        json!({"id": "p-1", "alt": "x", "mime": "image/svg+xml", "data": SHOT64}),
        json!({"id": "p-1", "alt": "x".repeat(151), "mime": "image/jpeg", "data": SHOT64}),
        json!({"id": "p-1", "alt": " ", "mime": "image/jpeg", "data": SHOT64}),
        json!({"id": "p-1", "alt": "x", "mime": "image/jpeg", "data": "A".repeat(409_604)}),
    ];
    for body in unreadable {
        hub::reset();
        let server = ServerSim::new();
        server.seed("photo", "p-1", body.clone(), &cityloom_util_text_model::time::stamp(T0));
        let (d, photos) = photo_device(&server, T0 + 1_000);
        d.vm.known(&ada());
        assert_eq!(held(&*photos, "first:p-1"), None, "{body}");
        assert_eq!((photo_entry(&d.storage, "p-1"), model::open(&*d.storage).unwrap().rev), (None, 0), "{body}");
    }
}

#[test]
fn a_pulled_photo_the_store_refuses_is_brought_again_by_the_next_page() {
    hub::reset();
    let server = ServerSim::new();
    let at = cityloom_util_text_model::time::stamp(T0);
    server.seed("photo", "p-1", shot_body("p-1"), &at);
    server.seed("street", "w2~n1~n2", stamped(json!({"theirs": true})), &at);
    let (d, photos) = photo_device(&server, T0 + 1_000);
    photos.set_full(true);
    d.vm.known(&ada());
    assert!(record_of(&d, &street_id("w2~n1~n2")).is_some(), "the other kinds arrive");
    assert_eq!((photo_entry(&d.storage, "p-1"), model::open(&*d.storage).unwrap().rev), (None, 0));
    photos.set_full(false);
    SyncVm::new(d.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources())).known(&ada());
    assert_eq!(held(&*photos, "first:p-1"), Some(shot("p-1")));
    assert_eq!(model::open(&*d.storage).unwrap().rev, 2);
}

#[test]
fn the_revision_moves_past_a_photo_only_once_the_store_has_it() {
    hub::reset();
    let server = ServerSim::new();
    server.seed("photo", "p-1", shot_body("p-1"), &cityloom_util_text_model::time::stamp(T0));
    let late = Rc::new(LateStore::default());
    let d = device_with(&server, T0 + 1_000, late.clone());
    late.refusing.set(true);
    d.vm.known(&ada());
    let rev = || model::open(&*d.storage).unwrap().rev;
    assert_eq!((photo_entry(&d.storage, "p-1"), rev()), (None, 0), "the put has not answered");
    late.answer();
    assert_eq!((photo_entry(&d.storage, "p-1"), rev()), (None, 0), "it failed");
    late.refusing.set(false);
    // the next page open tries again
    let next = SyncVm::new(d.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources()));
    next.known(&ada());
    assert_eq!(rev(), 0);
    late.answer();
    assert_eq!(rev(), 1);
    assert!(photo_entry(&d.storage, "p-1").is_some_and(|e| !e.pending && e.rev == 1));
    assert!(held(&*late.kept, "first:p-1").is_some());
}

/// A record this build cannot keep holds the revision below it (`local::keeps`), so what is above it comes again
/// with each pull; a photo already taken is not written again.
#[test]
fn a_photo_above_a_record_this_build_cannot_keep_is_pulled_again_but_written_once() {
    hub::reset();
    let server = ServerSim::new();
    let at = cityloom_util_text_model::time::stamp(T0);
    server.seed("presentation", "current", json!({"version": 2}), &at);
    server.seed("photo", "p-1", shot_body("p-1"), &at);
    let (d, photos) = photo_device(&server, T0 + 1_000);
    d.vm.known(&ada());
    assert!(held(&*photos, "first:p-1").is_some());
    photos.remove("first:p-1", Box::new(|_| {}));
    d.vm.refresh();
    assert_eq!(*server.calls.borrow(), ["pull 0", "pull 0"]);
    assert_eq!(held(&*photos, "first:p-1"), None, "not written again");
}

#[test]
fn a_photo_claimed_before_it_arrived_takes_the_servers_copy() {
    hub::reset();
    let server = ServerSim::new();
    let (phone, theirs) = photo_device(&server, T0 + 60_000);
    name_shot(&phone.ports.storage, "first", "p-1");
    phone.vm.known(&ada());
    assert!(photo_entry(&phone.storage, "p-1").is_some_and(|e| e.pending), "claimed: a step names it");
    // made elsewhere before this device first saw the step, and sent only now
    server.seed("photo", "p-1", shot_body("p-1"), &cityloom_util_text_model::time::stamp(T0));
    phone.vm.refresh();
    assert_eq!(held(&*theirs, "first:p-1"), Some(shot("p-1")));
    assert!(photo_entry(&phone.storage, "p-1").is_some_and(|e| !e.pending && !e.deleted));
}

#[test]
fn a_photo_the_server_supersedes_with_a_removal_goes_from_the_store_and_one_that_cannot_be_kept_is_not_sent_again() {
    for removed in [true, false] {
        hub::reset();
        let (mut ports, _, storage, _) = test_ports_with_time();
        let work = Rc::new(FakeWorkSync::default());
        let photos = Rc::new(MemoryPhotos::default());
        ports.work = work.clone();
        ports.photos = photos.clone();
        storage.set_now(T0);
        photos.put("first:p-1", shot("p-1"), Box::new(|_| {}));
        model::mark(&*first(&ports.storage), Kind::Photo, "p-1", false);
        let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources()));
        vm.known(&ada());
        assert!(work.answer(WorkReply::Page(Ok(page(0)))));
        work.calls();
        if !removed {
            photos.set_full(true);
        }
        let record = WorkRecord {
            kind: "photo".into(),
            key: "p-1".into(),
            rev: 4,
            edited_at: cityloom_util_text_model::time::stamp(T0 + 9_000),
            deleted: removed,
            body: (!removed).then(|| shot_body("p-1")),
            error: None,
        };
        let result = WorkResult { kind: "photo".into(), key: "p-1".into(), status: WorkStatus::Superseded, rev: 4, record: Some(record) };
        assert!(work.answer(WorkReply::Pushed(Ok(WorkPushed { rev: 4, results: vec![result] }))));
        assert!(work.calls().is_empty(), "{removed}: not sent again in this run");
        assert_eq!(held(&*photos, "first:p-1").is_none(), removed);
        assert_eq!(photo_entry(&storage, "p-1").map(|e| (e.pending, e.deleted)), Some(if removed { (false, true) } else { (true, false) }));
    }
}

#[test]
fn deleting_a_project_takes_its_photos_from_the_store_here_and_on_another_device() {
    hub::reset();
    let server = ServerSim::new();
    let (laptop, mine) = photo_device(&server, T0 + 1_000);
    add_shot(&laptop.ports.storage, &*mine, "p1", "p-1");
    name_shot(&laptop.ports.storage, "p1", "p-unmarked");
    assert!(
        local::ids(&crate::record_sources(), &laptop.ports.storage).contains(&Id::new(Kind::Photo, "p1:p-unmarked")),
        "a photo a step names is a record of the project"
    );
    mine.put("p1:p-orphan", shot("p-orphan"), Box::new(|_| {}));
    mine.put("p10:p-other", shot("p-other"), Box::new(|_| {}));
    // a project of the person's own, which travels: a placeholder does not
    ProjectStore::new(laptop.ports.storage.clone()).rename("p1", "Talk").unwrap();
    laptop.vm.known(&ada());
    let (phone, theirs) = photo_device(&server, T0 + 2_000);
    phone.vm.known(&ada());
    theirs.put("p1:p-orphan", shot("p-orphan"), Box::new(|_| {}));
    theirs.put("p10:p-other", shot("p-other"), Box::new(|_| {}));
    let keys = |photos: &MemoryPhotos| {
        let found = Rc::new(RefCell::new(Vec::new()));
        let answer = found.clone();
        photos.keys("", Box::new(move |keys| *answer.borrow_mut() = keys));
        found.take()
    };
    laptop.storage.set_now(T0 + 3_000);
    let projects = crate::project::vm::ProjectsVm::new(laptop.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En));
    projects.ask_delete("p1");
    assert!(projects.confirm_delete());
    assert_eq!(keys(&mine), ["p10:p-other"]);
    assert!(photo_entry(&laptop.storage, "p1:p-1").is_some_and(|e| e.pending && e.deleted));
    laptop.vm.refresh();
    assert!(server.row("photo", "p1:p-1").is_some_and(|r| r.deleted));
    phone.vm.refresh();
    assert_eq!(keys(&theirs), ["p10:p-other"], "the one no record names goes with its project too");
}

/// A device whose photo store answers late, with one photo on the server still to be pulled.
fn late_pull() -> (Rc<ServerSim>, Rc<LateStore>, Device) {
    hub::reset();
    let server = ServerSim::new();
    server.seed("photo", "p-1", shot_body("p-1"), &cityloom_util_text_model::time::stamp(T0));
    let late = Rc::new(LateStore::default());
    let d = device_with(&server, T0 + 1_000, late.clone());
    d.vm.known(&ada());
    (server, late, d)
}

#[test]
fn a_photo_removed_while_the_store_is_taking_it_stays_removed_and_the_removal_goes_up() {
    let (server, late, d) = late_pull();
    model::mark(&*first(&d.ports.storage), Kind::Photo, "p-1", true);
    late.answer();
    assert!(photo_entry(&d.storage, "p-1").is_some_and(|e| e.pending && e.deleted), "the removal stands");
    d.scheduler.advance(10_000);
    assert!(server.row("photo", "p-1").is_some_and(|r| r.deleted));
}

#[test]
fn a_late_answer_is_dropped_once_the_document_is_of_another_account_or_copy() {
    for change in ["user", "epoch"] {
        let (_, late, d) = late_pull();
        let mut doc = model::open(&*d.storage).unwrap();
        match change {
            "user" => doc.user = Some("bob".into()),
            _ => doc.epoch = Some("e9".into()),
        }
        assert!(model::save(&*d.storage, &doc));
        late.answer();
        assert_eq!(model::open(&*d.storage).unwrap(), doc, "{change}");
    }
}

#[test]
fn a_photo_lost_in_a_full_pull_brings_the_revision_back_to_the_start() {
    hub::reset();
    let server = ServerSim::new();
    server.seed("photo", "p-1", shot_body("p-1"), &cityloom_util_text_model::time::stamp(T0));
    let (d, photos) = photo_device(&server, T0 + 1_000);
    d.vm.known(&ada());
    // a tombstone was purged past this device, which pulls everything again; the photo must be written again
    server.purge("rule", "none");
    let mut doc = model::open(&*d.storage).unwrap();
    doc.records.remove("picture/p-1");
    assert!(model::save(&*d.storage, &doc));
    photos.set_full(true);
    d.vm.refresh();
    assert_eq!(model::open(&*d.storage).unwrap().rev, 0, "not left at the old revision, above the photo");
    photos.set_full(false);
    SyncVm::new(d.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources())).known(&ada());
    assert_eq!(model::open(&*d.storage).unwrap().rev, server.rev.get());
}

#[test]
fn a_removal_and_a_live_photo_compete_by_time() {
    // removed here later than the server's live record: the removal goes up
    hub::reset();
    let server = ServerSim::new();
    let (d, photos) = photo_device(&server, T0 + 10_000);
    add_shot(&d.ports.storage, &*photos, "first", "p-1");
    remove_shot_step(&d.ports.storage);
    server.seed("photo", "p-1", shot_body("p-1"), &cityloom_util_text_model::time::stamp(T0));
    d.vm.known(&ada());
    assert!(server.row("photo", "p-1").is_some_and(|r| r.deleted));

    // removed there later than the copy waiting here: the server supersedes the push with its removal, which is taken
    hub::reset();
    let server = ServerSim::new();
    let (d, photos) = photo_device(&server, T0 + 1_000);
    d.vm.known(&ada());
    server.seed("photo", "p-1", shot_body("p-1"), &cityloom_util_text_model::time::stamp(T0 + 20_000));
    if let Some(row) = server.rows.borrow_mut().get_mut(&("photo".to_string(), "p-1".to_string())) {
        (row.deleted, row.body) = (true, None);
    }
    // waiting here, and named by no step (one a step named would go back up)
    photos.put("first:p-1", shot("p-1"), Box::new(|_| {}));
    model::mark(&*first(&d.ports.storage), Kind::Photo, "p-1", false);
    d.vm.refresh();
    assert_eq!(held(&*photos, "first:p-1"), None);
    assert!(photo_entry(&d.storage, "p-1").is_some_and(|e| !e.pending && e.deleted));
}

#[test]
fn a_photo_the_server_cannot_open_is_left_alone() {
    hub::reset();
    let server = ServerSim::new();
    server.seed_corrupt("photo", "p-1", &cityloom_util_text_model::time::stamp(T0));
    let (d, photos) = photo_device(&server, T0 + 1_000);
    d.vm.known(&ada());
    assert_eq!(held(&*photos, "first:p-1"), None);
    assert_eq!((photo_entry(&d.storage, "p-1"), model::open(&*d.storage).unwrap().rev), (None, 0));
}

#[test]
fn a_waiting_photo_of_a_presentation_that_cannot_be_read_is_kept() {
    hub::reset();
    let server = ServerSim::new();
    let (d, _photos) = photo_device(&server, T0);
    d.storage.remember("cityloom-presentation@first", r#"{"version":99}"#);
    model::mark(&*first(&d.ports.storage), Kind::Photo, "p-1", false);
    d.vm.known(&ada());
    assert!(photo_entry(&d.storage, "p-1").is_some_and(|e| e.pending));
}

#[test]
fn a_photo_removed_and_sent_while_the_store_was_taking_it_is_not_brought_back_by_the_late_answer() {
    let (server, late, d) = late_pull();
    model::mark(&*first(&d.ports.storage), Kind::Photo, "p-1", true);
    // the removal goes up before the store answers: the entry no longer waits, and is past the record pulled
    d.vm.refresh();
    assert!(photo_entry(&d.storage, "p-1").is_some_and(|e| !e.pending && e.deleted && e.rev == 2));
    late.answer();
    assert!(photo_entry(&d.storage, "p-1").is_some_and(|e| e.deleted && e.rev == 2), "the older record is not adopted over it");
    assert!(server.row("photo", "p-1").is_some_and(|r| r.deleted));
}

// ---- photos a design came without (CLM-125) ----

/// A device that opens the share `text` and makes the copy its own: the new project's photos are all it was given.
fn open_and_fork(d: &Device, text: String) {
    use cityloom_util_ports_model::ports::{FakePage, FakeShare, ShareReply};
    let token = "A".repeat(43);
    let (share, page) = (Rc::new(FakeShare::default()), Rc::new(FakePage::default()));
    *page.fragment.borrow_mut() = Some(token);
    let mut ports = d.ports.clone();
    ports.share = share.clone();
    ports.page = page;
    let open = crate::share::vm::OpenVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), crate::presentation_document());
    open.start();
    assert!(share.answer(ShareReply::Opened(Ok(text))));
    assert_eq!(open.message(), "Opening the shared design…");
    let copy = crate::project::copies::list(&*d.ports.storage)[0].id.clone();
    crate::project::copies::fork(
        &d.ports.storage,
        &d.ports.photos,
        &crate::presentation_document(),
        &copy,
        Box::new(|forked| assert_eq!(forked.unwrap().photos_lost, 3)),
    );
}

fn five_photo_presentation() -> Value {
    json!({"version": 1, "title": "Rachel", "steps": [
        {"place": "w1", "photos": ["p-1", "p-2", "p-3"]}, {"place": "w2", "photos": ["p-4", "p-5"]}]})
}

fn pending_names(storage: &MemoryStorage) -> Vec<String> {
    model::open(storage).unwrap().records.into_iter().filter(|(_, e)| e.pending).map(|(name, _)| name).collect()
}

#[test]
fn a_share_with_more_photos_than_fit_edited_as_a_copy_reaches_synced() {
    hub::reset();
    let server = ServerSim::new();
    let (d, _) = photo_device(&server, T0);
    let maker: Rc<dyn Storage> = Rc::new(MemoryStorage::default());
    maker.remember(crate::presentation::store::PRESENTATION_KEY, &five_photo_presentation().to_string());
    let all: Vec<(String, Photo)> = (1..=5)
        .map(|n| (format!("p-{n}"), Photo { bytes: vec![1; cityloom_util_ports_model::photo_plan::MAX_PHOTO_BYTES], ..shot(&format!("p-{n}")) }))
        .collect();
    let area = cityloom_util_place_model::area::default_area().to_query();
    let composed = crate::share::model::compose(&maker, "Plateau", &area, "1", "x", &all, &crate::PresentationDocument).unwrap();
    assert_eq!(composed.photos_left_out, 3);
    open_and_fork(&d, composed.text);
    d.vm.known(&ada());
    assert_eq!(pending_names(&d.storage), Vec::<String>::new(), "no photo waits that can never come");
    assert_eq!(server.live().iter().filter(|name| name.starts_with("photo/")).count(), 2);
    assert_eq!(d.vm.status(), Status::Synced);
}

#[test]
fn an_archive_that_lacks_a_photo_reaches_synced() {
    hub::reset();
    let server = ServerSim::new();
    let (d, _) = photo_device(&server, T0);
    let archive = json!({"kind": "cityloom-design", "format_version": 1, "presentation": five_photo_presentation(),
        "photos": {"p-2": {"alt": "A crossing", "mime": "image/jpeg", "data": SHOT64}}});
    // The pages give the archive the project's storage, here the first one's.
    let mut ports = d.ports.clone();
    ports.storage = first(&d.ports.storage);
    crate::archive::vm::ArchiveVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), "9.9.9", crate::presentation_document())
        .import_text(&archive.to_string());
    d.vm.known(&ada());
    assert_eq!(pending_names(&d.storage), Vec::<String>::new());
    assert_eq!(server.live(), ["photo/p-2", "presentation/current"]);
    assert_eq!(d.vm.status(), Status::Synced);
}

/// A pulled photo the store has not answered for holds the revision where it was; once it has, the revision goes only
/// to just before a record this build cannot keep, whether that record is above the photo or below it.
#[test]
fn a_late_photo_answer_moves_the_revision_only_to_just_before_a_skipped_record() {
    let at = cityloom_util_text_model::time::stamp(T0);
    for (skipped_first, from_a_cursor, fails) in
        [(false, false, false), (true, false, false), (false, true, false), (true, true, false), (false, false, true), (true, false, true), (false, true, true)]
    {
        let case = format!("skipped below the photo: {skipped_first}, from a cursor: {from_a_cursor}, the store fails: {fails}");
        hub::reset();
        let server = ServerSim::new();
        let late = Rc::new(LateStore::default());
        let d = device_with(&server, T0 + 1_000, late.clone());
        if from_a_cursor {
            server.seed("street", "w1~n1~n2", stamped(json!({"earlier": true})), &at);
            server.seed("street", "w3~n1~n2", stamped(json!({"earlier": true})), &at);
        }
        // With nothing on the server yet, or with what is there now: the run that leaves the cursor.
        d.vm.known(&ada());
        let start = server.rev.get();
        assert_eq!(model::open(&*d.storage).unwrap().rev, start, "{case}");

        let photo = |server: &ServerSim| server.seed("photo", "p-1", shot_body("p-1"), &at);
        let unreadable = |server: &ServerSim| {
            server.seed("standards", "current", json!({"version": 2, "profile": {"later": true}}), &at);
            server.rev.get()
        };
        let skipped = if skipped_first {
            let skipped = unreadable(&server);
            photo(&server);
            skipped
        } else {
            photo(&server);
            unreadable(&server)
        };
        server.seed("street", "w2~n1~n2", stamped(json!({"theirs": true})), &at);
        late.refusing.set(fails);
        d.vm.refresh();
        let rev = || model::open(&*d.storage).unwrap().rev;
        assert!(record_of(&d, &street_id("w2~n1~n2")).is_some(), "{case}: the other records do not wait for the store");
        assert_eq!(rev(), start, "{case}: not moved before the answer");

        late.answer();
        let expected = if fails { start } else { skipped - 1 };
        assert_eq!(rev(), expected, "{case}");
        assert_eq!(photo_entry(&d.storage, "p-1").is_some(), !fails, "{case}");

        let before = server.calls.borrow().len();
        d.vm.refresh();
        // a failed write leaves the saved revision for the next page; this one asks from where it would have gone
        assert_eq!(server.calls.borrow()[before], format!("pull {}", skipped - 1), "{case}: the next pull starts there");
    }
}

/// The step goes as the panel removes it: the presentation changes and the photo is marked removed. Its bytes stay until
/// the server has the removal.
fn remove_shot_step(storage: &Rc<dyn Storage>) {
    let own = first(storage);
    PresentationStore::new(own.clone()).change_in(Locale::En, |p| p.remove_step(0)).unwrap();
    model::mark(&*own, Kind::Photo, "p-1", true);
}

#[test]
fn a_removal_loses_with_the_presentation_change_it_came_with() {
    hub::reset();
    let server = ServerSim::new();
    let (laptop, mine) = photo_device(&server, T0 + 1_000);
    add_shot(&laptop.ports.storage, &*mine, "first", "p-1");
    laptop.vm.known(&ada());
    let (phone, theirs) = photo_device(&server, T0 + 2_000);
    phone.vm.known(&ada());
    phone.storage.set_now(T0 + 3_000);
    remove_shot_step(&phone.ports.storage);
    // the laptop's later change, which still names the photo, is the one that stands
    laptop.storage.set_now(T0 + 4_000);
    PresentationStore::new(first(&laptop.ports.storage)).change_in(Locale::En, |p| p.add_step("n2")).unwrap();
    laptop.vm.refresh();
    let before = server.calls.borrow().len();
    phone.vm.refresh();
    assert!(server.calls.borrow()[before..].iter().all(|c| c != "pull 0"), "no full pull: the bytes were kept");
    assert!(server.row("photo", "p-1").is_some_and(|r| !r.deleted), "the removal is never sent");
    assert!(photo_entry(&phone.storage, "p-1").is_some_and(|e| !e.pending && !e.deleted && e.rev > 0));
    assert_eq!(held(&*theirs, "first:p-1"), Some(shot("p-1")));
    laptop.vm.refresh();
    assert_eq!(held(&*mine, "first:p-1"), Some(shot("p-1")));
}

#[test]
fn a_removal_of_a_photo_not_yet_sent_goes_up_after_all_where_the_presentation_that_stands_names_it() {
    hub::reset();
    let server = ServerSim::new();
    let (phone, theirs) = photo_device(&server, T0);
    add_shot(&phone.ports.storage, &*theirs, "first", "p-1");
    // the presentation goes, the photo does not: the store cannot be read
    theirs.set_unavailable(true);
    phone.vm.known(&ada());
    assert!(server.row("photo", "p-1").is_none());
    let mut stands = server.row("presentation", "current").and_then(|r| r.body).unwrap();
    stands["steps"][0]["line"] = json!("Rachel");
    phone.storage.set_now(T0 + 1_000);
    remove_shot_step(&phone.ports.storage);
    server.seed("presentation", "current", stands, &cityloom_util_text_model::time::stamp(T0 + 2_000));
    theirs.set_unavailable(false);
    phone.vm.refresh();
    assert!(server.row("photo", "p-1").is_some_and(|r| !r.deleted));
    assert!(photo_entry(&phone.storage, "p-1").is_some_and(|e| !e.pending && !e.deleted));
}

#[test]
fn a_removal_is_not_sent_where_the_answer_to_the_presentation_supersedes_it() {
    hub::reset();
    let (mut ports, _, storage, _) = test_ports_with_time();
    let work = Rc::new(FakeWorkSync::default());
    let photos = Rc::new(MemoryPhotos::default());
    ports.work = work.clone();
    ports.photos = photos.clone();
    storage.set_now(T0);
    add_shot(&ports.storage, &*photos, "first", "p-1");
    let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources()));
    vm.known(&ada());
    let naming = PresentationStore::new(first(&ports.storage)).raw().unwrap();
    assert!(work.answer(WorkReply::Page(Ok(page(0)))));
    for (kind, key, rev) in [("presentation", "current", 1), ("photo", "p-1", 2)] {
        let taken = WorkResult { kind: kind.into(), key: key.into(), status: WorkStatus::Accepted, rev, record: None };
        assert!(work.answer(WorkReply::Pushed(Ok(WorkPushed { rev, results: vec![taken] }))));
    }
    storage.set_now(T0 + 1_000);
    remove_shot_step(&ports.storage);
    vm.refresh();
    work.calls();
    assert!(work.answer(WorkReply::Page(Ok(page(2)))));
    let record = WorkRecord {
        kind: "presentation".into(),
        key: "current".into(),
        rev: 3,
        edited_at: cityloom_util_text_model::time::stamp(T0 + 9_000),
        deleted: false,
        body: Some(naming),
        error: None,
    };
    let lost = WorkResult { kind: "presentation".into(), key: "current".into(), status: WorkStatus::Superseded, rev: 3, record: Some(record) };
    work.calls();
    assert!(work.answer(WorkReply::Pushed(Ok(WorkPushed { rev: 3, results: vec![lost] }))));
    assert!(work.calls().is_empty(), "the removal is dropped");
    assert!(photo_entry(&storage, "p-1").is_some_and(|e| !e.pending && !e.deleted && e.rev == 2));
    assert_eq!(held(&*photos, "first:p-1"), Some(shot("p-1")));
}

#[test]
fn the_bytes_of_a_removed_photo_go_once_the_server_has_the_removal() {
    hub::reset();
    let server = ServerSim::new();
    let (d, photos) = photo_device(&server, T0);
    add_shot(&d.ports.storage, &*photos, "first", "p-1");
    d.vm.known(&ada());
    d.storage.set_now(T0 + 1_000);
    server.fail_pushes.set(true);
    remove_shot_step(&d.ports.storage);
    d.vm.refresh();
    assert_eq!(held(&*photos, "first:p-1"), Some(shot("p-1")), "the push failed");
    server.fail_pushes.set(false);
    d.vm.refresh();
    assert!(server.row("photo", "p-1").is_some_and(|r| r.deleted));
    assert_eq!(held(&*photos, "first:p-1"), None);
}

/// A photo the store cannot take holds the saved revision back, so a later page asks again; this page does not pull the
/// whole account over and over for it.
#[test]
fn a_photo_the_store_cannot_take_is_asked_for_again_by_the_next_page_and_not_by_every_run() {
    hub::reset();
    let server = ServerSim::new();
    let at = cityloom_util_text_model::time::stamp(T0);
    server.seed("photo", "p-1", shot_body("p-1"), &at);
    server.seed("street", "w2~n1~n2", stamped(json!({"theirs": true})), &at);
    let (d, photos) = photo_device(&server, T0 + 1_000);
    photos.set_full(true);
    d.vm.known(&ada());
    let last = || server.calls.borrow().last().cloned().unwrap();
    let above = server.rev.get();
    for _ in 0..2 {
        d.vm.refresh();
        assert_eq!(last(), format!("pull {above}"));
    }
    assert_eq!(model::open(&*d.storage).unwrap().rev, 0, "the saved revision still waits for the photo");
    photos.set_full(false);
    SyncVm::new(d.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources())).known(&ada());
    assert_eq!(last(), "pull 0", "the next page asks for everything again");
    assert_eq!(held(&*photos, "first:p-1"), Some(shot("p-1")));
    assert_eq!(model::open(&*d.storage).unwrap().rev, above);
}

#[test]
fn a_presentation_takes_back_only_its_own_project_s_removals_of_photos_it_names() {
    hub::reset();
    let server = ServerSim::new();
    let (laptop, mine) = photo_device(&server, T0 + 1_000);
    add_shot(&laptop.ports.storage, &*mine, "p1", "p-1");
    add_shot(&laptop.ports.storage, &*mine, "first", "p-1");
    ProjectStore::new(laptop.ports.storage.clone()).rename("p1", "Talk").unwrap();
    laptop.vm.known(&ada());
    let (phone, theirs) = photo_device(&server, T0 + 2_000);
    phone.vm.known(&ada());
    phone.storage.set_now(T0 + 3_000);
    let own = local::scoped(&phone.ports.storage, "p1");
    for storage in [first(&phone.ports.storage), own] {
        PresentationStore::new(storage.clone()).change_in(Locale::En, |p| p.remove_step(0)).unwrap();
        model::mark(&*storage, Kind::Photo, "p-1", true);
    }
    // only p1's presentation is changed later elsewhere; the first project's removal stands
    laptop.storage.set_now(T0 + 4_000);
    PresentationStore::new(local::scoped(&laptop.ports.storage, "p1")).change_in(Locale::En, |p| p.add_step("n2")).unwrap();
    laptop.vm.refresh();
    phone.vm.refresh();
    assert!(server.row("photo", "p1:p-1").is_some_and(|r| !r.deleted));
    assert_eq!(held(&*theirs, "p1:p-1"), Some(shot("p-1")));
    assert!(server.row("photo", "p-1").is_some_and(|r| r.deleted));
    assert_eq!(held(&*theirs, "first:p-1"), None);
}

#[test]
fn a_pulled_photo_at_the_description_s_limit_is_kept_and_one_under_an_unusable_id_is_not() {
    hub::reset();
    let server = ServerSim::new();
    let at = cityloom_util_text_model::time::stamp(T0);
    let longest = json!({"id": "p-1", "alt": "é".repeat(150), "mime": "image/jpeg", "data": SHOT64});
    server.seed("photo", "p-1", longest, &at);
    server.seed("photo", "p1:p.2", shot_body("p.2"), &at);
    let (d, photos) = photo_device(&server, T0 + 1_000);
    d.vm.known(&ada());
    assert_eq!(held(&*photos, "first:p-1").map(|p| p.alt.chars().count()), Some(150), "characters, not bytes");
    assert_eq!(held(&*photos, "p1:p.2"), None);
}

/// A laptop and a phone that both hold `project`'s photo `p-1`, the laptop the one that added it.
fn two_with_a_shot(project: &str) -> (Rc<ServerSim>, (Device, Rc<MemoryPhotos>), (Device, Rc<MemoryPhotos>)) {
    hub::reset();
    let server = ServerSim::new();
    let laptop = photo_device(&server, T0 + 1_000);
    add_shot(&laptop.0.ports.storage, &*laptop.1, project, "p-1");
    // a title, so that the presentation is not blank once the step goes
    PresentationStore::new(local::scoped(&laptop.0.ports.storage, project))
        .change_in(Locale::En, |p| {
            p.title = "Rachel".into();
            Ok(())
        })
        .unwrap();
    laptop.0.vm.known(&ada());
    let phone = photo_device(&server, T0 + 2_000);
    phone.0.vm.known(&ada());
    assert_eq!(held(&*phone.1, &format!("{project}:p-1")), Some(shot("p-1")));
    // so that the laptop's next pull is an incremental one
    laptop.0.vm.refresh();
    assert!(model::open(&*laptop.0.storage).unwrap().rev > 0);
    (server, laptop, phone)
}

/// Changes the step that holds the photo, so that it outlives its removal on the other device.
fn change_shot_step(d: &Device, at: u64) {
    d.storage.set_now(at);
    PresentationStore::new(first(&d.ports.storage)).change_in(Locale::En, |p| p.set_step_line(0, "Changed")).unwrap();
}

/// A step removed on one device, where the other changed something else: the photo goes from both with its step.
#[test]
fn a_photo_goes_with_its_removed_step_when_the_other_device_changed_another() {
    let (server, (laptop, mine), (phone, theirs)) = two_with_a_shot("first");
    phone.storage.set_now(T0 + 3_000);
    remove_shot_step(&phone.ports.storage);
    laptop.storage.set_now(T0 + 4_000);
    PresentationStore::new(first(&laptop.ports.storage)).change_in(Locale::En, |p| p.add_step("n2")).unwrap();
    phone.vm.refresh();
    laptop.vm.refresh();
    phone.vm.refresh();
    assert!(server.row("photo", "p-1").is_some_and(|r| r.deleted));
    for (d, photos) in [(&laptop, &mine), (&phone, &theirs)] {
        assert_eq!(steps(d), as_steps(&[("n2", "")]));
        assert_eq!(held(&**photos, "first:p-1"), None);
        assert_eq!(d.vm.status(), Status::Synced);
    }
}

#[test]
fn photos_put_in_one_step_on_two_devices_apart_are_shown_on_both() {
    let (_server, (laptop, mine), (phone, theirs)) = two_with_a_shot("first");
    for (d, photos, id, at) in [(&laptop, &mine, "p-2", T0 + 3_000), (&phone, &theirs, "p-3", T0 + 4_000)] {
        d.storage.set_now(at);
        add_shot(&d.ports.storage, &**photos, "first", id);
    }
    laptop.vm.refresh();
    phone.vm.refresh();
    laptop.vm.refresh();
    for (d, photos) in [(&laptop, &mine), (&phone, &theirs)] {
        assert_eq!(presentation(d).load().steps[0].photos, ["p-1", "p-2", "p-3"]);
        for id in ["p-1", "p-2", "p-3"] {
            assert_eq!(held(&**photos, &format!("first:{id}")), Some(shot(id)));
        }
        assert_eq!(d.vm.status(), Status::Synced);
    }
}

/// The removal is synced before the other device's later presentation, which still names the photo: the tombstone does
/// not take the bytes the kept presentation needs, and the photo goes back up over it.
#[test]
fn a_tombstone_does_not_take_a_photo_the_kept_presentation_still_names() {
    // an incremental pull brings the tombstone; a full pull lists no tombstone at all
    for full in [false, true] {
        let (server, (laptop, mine), (phone, theirs)) = two_with_a_shot("first");
        phone.storage.set_now(T0 + 3_000);
        remove_shot_step(&phone.ports.storage);
        change_shot_step(&laptop, T0 + 4_000);
        phone.vm.refresh();
        assert_eq!((server.tombstones(), held(&*theirs, "first:p-1")), (1, None));
        if full {
            let storage = &*laptop.ports.storage;
            let mut doc = model::open(storage).unwrap();
            doc.rev = 0;
            assert!(model::save(storage, &doc));
        }
        laptop.vm.refresh();
        assert!(server.row("photo", "p-1").is_some_and(|r| !r.deleted), "full {full}: the photo goes back up");
        assert_eq!(held(&*mine, "first:p-1"), Some(shot("p-1")), "full {full}");
        assert!(photo_entry(&laptop.storage, "p-1").is_some_and(|e| !e.pending && !e.deleted), "full {full}");
        phone.vm.refresh();
        assert_eq!(held(&*theirs, "first:p-1"), Some(shot("p-1")), "full {full}");
    }
}

#[test]
fn a_photo_of_a_project_deleted_elsewhere_and_then_edited_here_is_kept() {
    let (server, (laptop, mine), (phone, theirs)) = two_with_a_shot("p1");
    phone.storage.set_now(T0 + 3_000);
    assert!(ProjectStore::new(phone.ports.storage.clone()).delete("p1", &crate::PresentationDocument));
    laptop.storage.set_now(T0 + 4_000);
    ProjectStore::new(laptop.ports.storage.clone()).rename("p1", "Talk").unwrap();
    PresentationStore::new(local::scoped(&laptop.ports.storage, "p1")).change_in(Locale::En, |p| p.add_step("n2")).unwrap();
    phone.vm.refresh();
    laptop.vm.refresh();
    assert!(server.row("photo", "p1:p-1").is_some_and(|r| !r.deleted));
    assert_eq!(held(&*mine, "p1:p-1"), Some(shot("p-1")));
    phone.vm.refresh();
    assert_eq!(held(&*theirs, "p1:p-1"), Some(shot("p-1")));
}

/// A device that never had the bytes has nothing to send back: the removal stands, and nothing waits for good.
#[test]
fn a_tombstone_for_a_photo_this_device_does_not_hold_is_taken() {
    let (server, (laptop, mine), (phone, _)) = two_with_a_shot("first");
    mine.remove("first:p-1", Box::new(|_| {}));
    phone.storage.set_now(T0 + 3_000);
    remove_shot_step(&phone.ports.storage);
    change_shot_step(&laptop, T0 + 4_000);
    phone.vm.refresh();
    laptop.vm.refresh();
    assert_eq!(server.tombstones(), 1);
    assert!(photo_entry(&laptop.storage, "p-1").is_some_and(|e| !e.pending && e.deleted));
}

/// A removal taken back where the bytes are already gone: the entry is forgotten and everything is pulled again, by the
/// next page at the latest, so that the photo comes back.
#[test]
fn a_removal_taken_back_without_the_bytes_pulls_the_photo_again() {
    let (server, _laptop, (phone, theirs)) = two_with_a_shot("first");
    let mut stands = server.row("presentation", "current").and_then(|r| r.body).unwrap();
    stands["steps"][0]["line"] = json!("Rachel");
    phone.storage.set_now(T0 + 3_000);
    remove_shot_step(&phone.ports.storage);
    theirs.remove("first:p-1", Box::new(|_| {}));
    server.seed("presentation", "current", stands, &cityloom_util_text_model::time::stamp(T0 + 4_000));
    phone.vm.refresh();
    assert!(server.row("photo", "p-1").is_some_and(|r| !r.deleted), "the removal is never sent");
    let next = SyncVm::new(phone.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources()));
    next.known(&ada());
    assert_eq!(held(&*theirs, "first:p-1"), Some(shot("p-1")));
    assert!(photo_entry(&phone.storage, "p-1").is_some_and(|e| !e.pending && !e.deleted && e.rev > 0));
}

/// A phone holding `p-1` has removed it, and has just pulled a later presentation from elsewhere that still names it:
/// the removal is taken back once the store, which has not answered yet, says whether it still has the bytes.
fn a_removal_awaiting_the_store(bytes: bool) -> (Rc<ServerSim>, Device, Rc<LateStore>) {
    let (server, _laptop, _) = two_with_a_shot("first");
    let late = Rc::new(LateStore::default());
    let phone = device_with(&server, T0 + 2_000, late.clone());
    phone.vm.known(&ada());
    late.answer();
    assert_eq!(held(&*late.kept, "first:p-1"), Some(shot("p-1")));
    let mut stands = server.row("presentation", "current").and_then(|r| r.body).unwrap();
    stands["steps"][0]["line"] = json!("Plateau");
    phone.storage.set_now(T0 + 3_000);
    remove_shot_step(&phone.ports.storage);
    if !bytes {
        late.kept.remove("first:p-1", Box::new(|_| {}));
    }
    server.seed("presentation", "current", stands, &cityloom_util_text_model::time::stamp(T0 + 4_000));
    late.late_get.set(true);
    phone.vm.refresh();
    assert!(server.row("photo", "p-1").is_some_and(|r| !r.deleted), "nothing is sent while the store is asked");
    (server, phone, late)
}

/// The next page of `d`, its store answering whatever is asked.
fn next_page(d: &Device, late: &LateStore) -> Rc<SyncVm> {
    let next = SyncVm::new(d.ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources()));
    next.known(&ada());
    late.answer();
    next
}

#[test]
fn a_late_answer_without_the_bytes_forgets_the_entry_and_the_next_page_pulls_the_photo() {
    let (server, phone, late) = a_removal_awaiting_the_store(false);
    late.answer();
    assert_eq!(photo_entry(&phone.storage, "p-1"), None);
    assert_eq!(model::open(&*phone.storage).unwrap().rev, 0);
    let before = server.calls.borrow().len();
    phone.vm.refresh();
    phone.vm.refresh();
    late.answer();
    assert!(server.calls.borrow()[before..].iter().all(|c| c != "pull 0"), "this page does not pull everything again");
    assert_eq!(model::open(&*phone.storage).unwrap().rev, 0, "the next page still will");
    next_page(&phone, &late);
    assert_eq!(held(&*late.kept, "first:p-1"), Some(shot("p-1")));
    assert!(photo_entry(&phone.storage, "p-1").is_some_and(|e| !e.pending && !e.deleted && e.rev > 0));
}

#[test]
fn a_late_answer_with_the_bytes_takes_the_removal_back() {
    let (server, phone, late) = a_removal_awaiting_the_store(true);
    late.answer();
    assert_eq!(held(&*late.kept, "first:p-1"), Some(shot("p-1")));
    assert!(photo_entry(&phone.storage, "p-1").is_some_and(|e| !e.pending && !e.deleted && e.rev > 0));
    phone.vm.refresh();
    assert!(server.row("photo", "p-1").is_some_and(|r| !r.deleted));
}

#[test]
fn a_photo_removed_again_before_the_store_answers_stays_removed() {
    for bytes in [false, true] {
        let (server, phone, late) = a_removal_awaiting_the_store(bytes);
        let rev = model::open(&*phone.storage).unwrap().rev;
        phone.storage.set_now(T0 + 5_000);
        remove_shot_step(&phone.ports.storage);
        late.answer();
        assert!(photo_entry(&phone.storage, "p-1").is_some_and(|e| e.pending && e.deleted), "bytes {bytes}: the new removal stands");
        assert!(rev > 0 && model::open(&*phone.storage).unwrap().rev >= rev, "bytes {bytes}: the revision is not reset");
        phone.vm.refresh();
        assert!(server.row("photo", "p-1").is_some_and(|r| r.deleted), "bytes {bytes}");
    }
}

#[test]
fn a_page_closed_before_the_store_answers_does_not_lose_the_question() {
    for bytes in [false, true] {
        let (server, phone, late) = a_removal_awaiting_the_store(bytes);
        // the page closes: what it asked is never answered to anyone
        drop(late.waiting.take());
        next_page(&phone, &late);
        next_page(&phone, &late);
        assert_eq!(held(&*late.kept, "first:p-1"), Some(shot("p-1")), "bytes {bytes}");
        assert!(photo_entry(&phone.storage, "p-1").is_some_and(|e| !e.pending && !e.deleted && e.rev > 0), "bytes {bytes}");
        assert!(server.row("photo", "p-1").is_some_and(|r| !r.deleted), "bytes {bytes}");
    }
}

#[test]
fn a_superseding_presentation_without_the_bytes_forgets_the_removal_and_pulls_everything() {
    hub::reset();
    let (mut ports, _, storage, _) = test_ports_with_time();
    let work = Rc::new(FakeWorkSync::default());
    let photos = Rc::new(MemoryPhotos::default());
    ports.work = work.clone();
    ports.photos = photos.clone();
    storage.set_now(T0);
    add_shot(&ports.storage, &*photos, "first", "p-1");
    let vm = SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources()));
    vm.known(&ada());
    let naming = PresentationStore::new(first(&ports.storage)).raw().unwrap();
    assert!(work.answer(WorkReply::Page(Ok(page(0)))));
    for (kind, key, rev) in [("presentation", "current", 1), ("photo", "p-1", 2)] {
        let taken = WorkResult { kind: kind.into(), key: key.into(), status: WorkStatus::Accepted, rev, record: None };
        assert!(work.answer(WorkReply::Pushed(Ok(WorkPushed { rev, results: vec![taken] }))));
    }
    storage.set_now(T0 + 1_000);
    remove_shot_step(&ports.storage);
    photos.remove("first:p-1", Box::new(|_| {}));
    vm.refresh();
    assert!(work.answer(WorkReply::Page(Ok(page(2)))));
    let record = WorkRecord {
        kind: "presentation".into(),
        key: "current".into(),
        rev: 3,
        edited_at: cityloom_util_text_model::time::stamp(T0 + 9_000),
        deleted: false,
        body: Some(naming),
        error: None,
    };
    let lost = WorkResult { kind: "presentation".into(), key: "current".into(), status: WorkStatus::Superseded, rev: 3, record: Some(record) };
    work.calls();
    assert!(work.answer(WorkReply::Pushed(Ok(WorkPushed { rev: 3, results: vec![lost] }))));
    assert!(work.calls().is_empty(), "the removal is not sent");
    assert_eq!((photo_entry(&storage, "p-1"), model::open(&*storage).unwrap().rev), (None, 0));
    SyncVm::new(ports.clone(), cityloom_util_text_model::word_testing::i18n_for(Locale::En), Rc::new(crate::record_sources())).known(&ada());
    assert!(matches!(&work.calls()[..], [WorkCall::Pull(ask)] if ask.since == 0 && ask.start == 0), "everything is pulled");
}

#[test]
fn a_photo_never_sent_and_gone_is_forgotten_without_pulling_everything() {
    hub::reset();
    let server = ServerSim::new();
    let (phone, theirs) = photo_device(&server, T0);
    add_shot(&phone.ports.storage, &*theirs, "first", "p-1");
    theirs.set_unavailable(true);
    phone.vm.known(&ada());
    let mut stands = server.row("presentation", "current").and_then(|r| r.body).unwrap();
    stands["steps"][0]["line"] = json!("Rachel");
    phone.storage.set_now(T0 + 1_000);
    remove_shot_step(&phone.ports.storage);
    theirs.set_unavailable(false);
    theirs.remove("first:p-1", Box::new(|_| {}));
    server.seed("presentation", "current", stands, &cityloom_util_text_model::time::stamp(T0 + 2_000));
    phone.vm.refresh();
    assert_eq!(photo_entry(&phone.storage, "p-1"), None);
    assert!(model::open(&*phone.storage).unwrap().rev > 0, "the server never had it: there is nothing to pull back");
}

/// The page closes before the store answers, and the presentation is edited before the next one pulls: it then keeps
/// this device's presentation, so nothing pulled takes the removal back. It is still never sent.
#[test]
fn a_removal_of_a_photo_the_presentation_here_names_is_never_sent() {
    for bytes in [false, true] {
        let (server, phone, late) = a_removal_awaiting_the_store(bytes);
        drop(late.waiting.take());
        phone.storage.set_now(T0 + 6_000);
        PresentationStore::new(first(&phone.ports.storage)).change_in(Locale::En, |p| p.add_step("n2")).unwrap();
        let next = next_page(&phone, &late);
        assert!(server.row("photo", "p-1").is_some_and(|r| !r.deleted), "bytes {bytes}: the removal is not sent");
        if bytes {
            assert_eq!(held(&*late.kept, "first:p-1"), Some(shot("p-1")));
        }
        phone.scheduler.advance(60_000);
        late.answer();
        if bytes {
            assert_eq!(next.status(), Status::Synced, "a store that answers does not leave it waiting");
        }
        // without the bytes, the next page brings them
        let last = next_page(&phone, &late);
        last.refresh();
        late.answer();
        assert_eq!(last.status(), Status::Synced, "bytes {bytes}");
        assert_eq!(held(&*late.kept, "first:p-1"), Some(shot("p-1")), "bytes {bytes}");
        assert!(photo_entry(&phone.storage, "p-1").is_some_and(|e| !e.pending && !e.deleted), "bytes {bytes}");
        // once no step names it, its removal goes as any other
        phone.storage.set_now(T0 + 9_000);
        let own = first(&phone.ports.storage);
        PresentationStore::new(own.clone()).change_in(Locale::En, |p| p.remove_step(0).and_then(|()| p.remove_step(0))).unwrap();
        model::mark(&*own, Kind::Photo, "p-1", true);
        next_page(&phone, &late);
        assert!(server.row("photo", "p-1").is_some_and(|r| r.deleted), "bytes {bytes}");
        assert_eq!(held(&*late.kept, "first:p-1"), None, "bytes {bytes}");
    }
}

fn presentation(d: &Device) -> PresentationStore {
    PresentationStore::new(first(&d.ports.storage))
}

/// The places of a device's presentation, each with its line, in order.
fn steps(d: &Device) -> Vec<(String, String)> {
    presentation(d).load().steps.into_iter().map(|s| (s.place, s.line)).collect()
}

fn as_steps(steps: &[(&str, &str)]) -> Vec<(String, String)> {
    steps.iter().map(|(place, line)| (place.to_string(), line.to_string())).collect()
}

/// Two devices of one account that hold the same presentation, synced: a title and a step for each of `places`.
fn two_presenters(server: &Rc<ServerSim>, places: &[&str]) -> (Device, Device) {
    hub::reset();
    let laptop = device(server, T0 + 100_000);
    presentation(&laptop)
        .change_in(Locale::En, |p| {
            p.set_title("Saint-Denis")?;
            places.iter().try_for_each(|place| p.add_step(place))
        })
        .unwrap();
    laptop.vm.known(&ada());
    let phone = device(server, T0 + 110_000);
    phone.vm.known(&ada());
    assert_eq!(steps(&phone), steps(&laptop));
    (laptop, phone)
}

#[test]
fn steps_added_on_two_devices_apart_are_both_kept_whichever_syncs_first() {
    for laptop_first in [true, false] {
        let server = ServerSim::new();
        let (laptop, phone) = two_presenters(&server, &["w1"]);
        laptop.storage.set_now(T0 + 120_000);
        presentation(&laptop).change_in(Locale::En, |p| p.add_step("w2")).unwrap();
        phone.storage.set_now(T0 + 130_000);
        presentation(&phone).change_in(Locale::En, |p| p.add_step("w3")).unwrap();
        let (a, b) = if laptop_first { (&laptop, &phone) } else { (&phone, &laptop) };
        a.vm.sync();
        b.vm.sync();
        a.vm.sync();
        assert_eq!(steps(&laptop), steps(&phone));
        let mut places: Vec<String> = steps(&laptop).into_iter().map(|(place, _)| place).collect();
        assert_eq!(places.remove(0), "w1");
        places.sort();
        assert_eq!(places, ["w2", "w3"], "laptop first: {laptop_first}");
        assert_eq!((laptop.vm.status(), phone.vm.status()), (Status::Synced, Status::Synced));
    }
}

#[test]
fn a_step_sent_as_the_page_closes_over_a_presentation_it_never_saw_loses_nothing() {
    let server = ServerSim::new();
    let (laptop, phone) = two_presenters(&server, &["w1"]);
    phone.storage.set_now(T0 + 120_000);
    presentation(&phone).change_in(Locale::En, |p| p.add_step("w2")).unwrap();
    phone.vm.sync();
    laptop.storage.set_now(T0 + 130_000);
    presentation(&laptop).change_in(Locale::En, |p| p.set_step_line(0, "Wider")).unwrap();
    // no pull before it
    laptop.vm.leave();
    laptop.vm.sync();
    phone.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!(steps(d), as_steps(&[("w1", "Wider"), ("w2", "")]));
    }
}

#[test]
fn a_step_removed_on_one_device_stays_removed_when_another_changed_the_rest() {
    let server = ServerSim::new();
    let (laptop, phone) = two_presenters(&server, &["w1", "w2"]);
    laptop.storage.set_now(T0 + 120_000);
    presentation(&laptop).change_in(Locale::En, |p| p.remove_step(0)).unwrap();
    laptop.vm.sync();
    phone.storage.set_now(T0 + 130_000);
    presentation(&phone).change_in(Locale::En, |p| p.set_step_line(1, "Kept")).unwrap();
    phone.vm.sync();
    laptop.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!(steps(d), as_steps(&[("w2", "Kept")]));
    }
}

#[test]
fn a_line_both_devices_rewrote_is_the_later_one_and_each_way_round_it_is_said() {
    for (laptop_at, stands, origin) in [(120_000, "On the phone", "OtherReplaced"), (140_000, "On the laptop", "Replaced")] {
        let server = ServerSim::new();
        let (laptop, phone) = two_presenters(&server, &["w1"]);
        laptop.storage.set_now(T0 + laptop_at);
        presentation(&laptop).change_in(Locale::En, |p| p.set_step_line(0, "On the laptop")).unwrap();
        laptop.vm.sync();
        phone.storage.set_now(T0 + 130_000);
        presentation(&phone).change_in(Locale::En, |p| p.set_step_line(0, "On the phone")).unwrap();
        let told = Rc::new(RefCell::new(Vec::new()));
        let t = told.clone();
        hub::register(|| {}, move |changes: &[Change]| t.borrow_mut().extend(changes.iter().map(|c| format!("{:?}", c.origin))));
        phone.vm.sync();
        assert_eq!(*told.borrow(), [origin]);
        laptop.vm.sync();
        for d in [&laptop, &phone] {
            assert_eq!(steps(d), as_steps(&[("w1", stands)]));
        }
    }
}

#[test]
fn a_presentation_each_device_emptied_in_part_goes_as_a_removal() {
    let server = ServerSim::new();
    let (laptop, phone) = two_presenters(&server, &["w1"]);
    laptop.storage.set_now(T0 + 120_000);
    presentation(&laptop).change_in(Locale::En, |p| p.remove_step(0)).unwrap();
    laptop.vm.sync();
    phone.storage.set_now(T0 + 130_000);
    presentation(&phone).change_in(Locale::En, |p| p.set_title("")).unwrap();
    phone.vm.sync();
    laptop.vm.sync();
    assert_eq!((server.live().len(), server.tombstones()), (0, 1));
    for d in [&laptop, &phone] {
        assert!(presentation(d).raw().is_none());
        assert_eq!(d.vm.status(), Status::Synced);
    }
}

/// The first piece's width in each scenario a device keeps for street `edge`, by name.
fn scenario_widths(d: &Device, edge: u32) -> Vec<(String, i32)> {
    let city = CityStore::sample(first(&d.ports.storage)).open();
    let Some(scenarios) = city.street_scenarios(edge) else { return Vec::new() };
    scenarios.iter().map(|s| (s.name.clone(), s.design.segments[0].width_mm)).collect()
}

/// Two devices of one account that hold the same edit of street 1, synced.
fn two_devices(server: &Rc<ServerSim>) -> (Device, Device) {
    hub::reset();
    let laptop = device(server, T0 + 100_000);
    edit_street(&laptop, 1, 100);
    laptop.vm.known(&ada());
    let phone = device(server, T0 + 110_000);
    phone.vm.known(&ada());
    assert_eq!(width(&phone, 1), width(&laptop, 1));
    (laptop, phone)
}

#[test]
fn an_edit_already_synced_is_kept_as_a_scenario_when_another_device_edited_without_having_seen_it() {
    let server = ServerSim::new();
    let (laptop, phone) = two_devices(&server);
    phone.storage.set_now(T0 + 120_000);
    edit_street(&phone, 1, 120);
    phone.vm.sync();
    let phones = width(&phone, 1);
    laptop.storage.set_now(T0 + 130_000);
    edit_street(&laptop, 1, 140);
    let laptops = width(&laptop, 1);
    laptop.vm.sync();
    phone.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!(width(d, 1), laptops, "the later edit stands");
        assert_eq!(scenario_widths(d, 1), [("Replaced version".to_string(), phones)], "the other is not lost");
        assert_eq!(d.vm.status(), Status::Synced);
    }
}

#[test]
fn an_edit_waiting_that_loses_to_a_later_one_is_kept_as_a_scenario_on_every_device() {
    let server = ServerSim::new();
    let (laptop, phone) = two_devices(&server);
    phone.storage.set_now(T0 + 120_000);
    edit_street(&phone, 1, 120);
    let phones = width(&phone, 1);
    laptop.storage.set_now(T0 + 130_000);
    edit_street(&laptop, 1, 140);
    laptop.vm.sync();
    phone.vm.sync();
    laptop.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!(scenario_widths(d, 1), [("Replaced version".to_string(), phones)]);
        assert_eq!(width(d, 1), width(&laptop, 1));
    }
}

#[test]
fn an_edit_sent_as_the_page_closes_over_one_it_never_saw_loses_neither() {
    let server = ServerSim::new();
    let (laptop, phone) = two_devices(&server);
    phone.storage.set_now(T0 + 120_000);
    edit_street(&phone, 1, 120);
    phone.vm.sync();
    let phones = width(&phone, 1);
    laptop.storage.set_now(T0 + 130_000);
    edit_street(&laptop, 1, 140);
    let laptops = width(&laptop, 1);
    // no pull before it
    laptop.vm.leave();
    laptop.vm.sync();
    phone.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!((width(d, 1), scenario_widths(d, 1)), (laptops, vec![("Replaced version".to_string(), phones)]));
    }
}

#[test]
fn a_scenario_made_on_one_device_and_a_baseline_edited_on_another_merge_with_no_copy() {
    let server = ServerSim::new();
    let (laptop, phone) = two_devices(&server);
    phone.storage.set_now(T0 + 120_000);
    let made = CityStore::sample(first(&phone.ports.storage)).change_street_scenarios(1, |s, baseline| s.create("Parking kept", baseline.clone()));
    assert!(made.is_ok());
    let before = width(&phone, 1);
    laptop.storage.set_now(T0 + 130_000);
    edit_street(&laptop, 1, 140);
    let laptops = width(&laptop, 1);
    laptop.vm.sync();
    phone.vm.sync();
    laptop.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!((width(d, 1), scenario_widths(d, 1)), (laptops, vec![("Parking kept".to_string(), before)]));
    }
}

#[test]
fn two_scenarios_made_apart_under_one_number_are_both_kept() {
    let server = ServerSim::new();
    let (laptop, phone) = two_devices(&server);
    for (d, name, at) in [(&phone, "On the phone", T0 + 120_000), (&laptop, "On the laptop", T0 + 130_000)] {
        d.storage.set_now(at);
        let store = CityStore::sample(first(&d.ports.storage));
        assert!(store.change_street_scenarios(1, |s, baseline| s.create(name, baseline.clone())).is_ok());
    }
    laptop.vm.sync();
    phone.vm.sync();
    laptop.vm.sync();
    for d in [&laptop, &phone] {
        let names: Vec<String> = scenario_widths(d, 1).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["On the laptop", "On the phone"]);
    }
}

#[test]
fn a_junction_edited_on_two_devices_apart_keeps_both_versions() {
    let server = ServerSim::new();
    hub::reset();
    let node =
        CityStore::sample(Rc::new(cityloom_util_ports_model::ports::MemoryStorage::default())).open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let edit = |d: &Device, corner: i32| {
        let store = CityStore::sample(first(&d.ports.storage));
        let mut editor = store.open().junction_editor(node, 0).unwrap();
        let arm = editor.snapshot().arms[0].uid;
        assert!(editor.set_corner(arm, corner), "the edit changes the junction");
        assert!(store.write_junction(node, editor.snapshot()));
    };
    let laptop = device(&server, T0 + 100_000);
    edit(&laptop, 5_000);
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 110_000);
    phone.vm.known(&ada());
    phone.storage.set_now(T0 + 120_000);
    edit(&phone, 6_000);
    phone.vm.sync();
    laptop.storage.set_now(T0 + 130_000);
    edit(&laptop, 7_000);
    laptop.vm.sync();
    phone.vm.sync();
    for d in [&laptop, &phone] {
        let city = CityStore::sample(first(&d.ports.storage)).open();
        let (_, record) = city.junction_record(node).unwrap();
        let corner = |s: &crate::junction::model::State| s.arms[0].corner_mm;
        assert_eq!(corner(&record.state), 7_000);
        assert_eq!(record.scenarios.iter().map(|s| (s.name.as_str(), corner(&s.design))).collect::<Vec<_>>(), [("Replaced version", 6_000)]);
    }
}

#[test]
fn a_scenario_added_to_a_street_nobody_had_edited_does_not_take_the_place_of_an_edit_made_elsewhere() {
    let server = ServerSim::new();
    hub::reset();
    let laptop = device(&server, T0 + 100_000);
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 100_000);
    phone.vm.known(&ada());
    let imported = width(&phone, 1);
    laptop.storage.set_now(T0 + 120_000);
    edit_street(&laptop, 1, 140);
    let edited = width(&laptop, 1);
    phone.storage.set_now(T0 + 130_000);
    assert!(CityStore::sample(first(&phone.ports.storage)).change_street_scenarios(1, |s, b| s.create("Parking kept", b.clone())).is_ok());
    laptop.vm.sync();
    phone.vm.sync();
    laptop.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!((width(d, 1), scenario_widths(d, 1)), (edited, vec![("Parking kept".to_string(), imported)]));
    }
}

#[test]
fn a_scenario_added_before_signing_in_does_not_take_the_place_of_an_edit_made_elsewhere() {
    let server = ServerSim::new();
    hub::reset();
    let laptop = device(&server, T0 + 100_000);
    laptop.vm.known(&ada());
    let phone = device(&server, T0 + 100_000);
    let imported = width(&phone, 1);
    laptop.storage.set_now(T0 + 120_000);
    edit_street(&laptop, 1, 140);
    let edited = width(&laptop, 1);
    phone.storage.set_now(T0 + 130_000);
    assert!(CityStore::sample(first(&phone.ports.storage)).change_street_scenarios(1, |s, b| s.create("Parking kept", b.clone())).is_ok());
    laptop.vm.sync();
    phone.vm.known(&ada());
    phone.vm.sync();
    laptop.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!((width(d, 1), scenario_widths(d, 1)), (edited, vec![("Parking kept".to_string(), imported)]));
    }
}

#[test]
fn an_edit_after_one_whose_answer_was_lost_does_not_clash_with_it() {
    let server = ServerSim::new();
    hub::reset();
    let d = device(&server, T0 + 100_000);
    server.lose_answers.set(true);
    edit_street(&d, 1, 100);
    d.vm.known(&ada());
    assert_eq!((server.live().len(), d.vm.status()), (1, Status::NotSynced), "kept by the server, which this device was never told");
    server.lose_answers.set(false);
    d.storage.set_now(T0 + 120_000);
    edit_street(&d, 1, 140);
    let last = width(&d, 1);
    d.vm.sync();
    assert_eq!((width(&d, 1), scenario_widths(&d, 1)), (last, vec![]));
    assert_eq!(d.vm.status(), Status::Synced);
}

#[test]
fn edits_sent_as_pages_close_do_not_clash_with_each_other() {
    let server = ServerSim::new();
    let (laptop, _) = two_devices(&server);
    for (at, by) in [(120_000, 140), (130_000, 60)] {
        laptop.storage.set_now(T0 + at);
        edit_street(&laptop, 1, by);
        laptop.vm.leave();
    }
    laptop.storage.set_now(T0 + 140_000);
    edit_street(&laptop, 1, 50);
    let last = width(&laptop, 1);
    laptop.vm.sync();
    assert_eq!((width(&laptop, 1), scenario_widths(&laptop, 1)), (last, vec![]));
}

#[test]
fn an_edit_made_elsewhere_over_one_whose_answer_was_lost_still_clashes_with_a_later_one() {
    let server = ServerSim::new();
    let (laptop, phone) = two_devices(&server);
    laptop.storage.set_now(T0 + 120_000);
    edit_street(&laptop, 1, 140);
    laptop.vm.leave();
    phone.vm.sync();
    phone.storage.set_now(T0 + 130_000);
    edit_street(&phone, 1, 60);
    phone.vm.sync();
    let phones = width(&phone, 1);
    laptop.storage.set_now(T0 + 140_000);
    edit_street(&laptop, 1, 50);
    let last = width(&laptop, 1);
    laptop.vm.sync();
    assert_eq!((width(&laptop, 1), scenario_widths(&laptop, 1)), (last, vec![("Replaced version".to_string(), phones)]));
}

#[test]
fn a_synced_edit_outlives_an_older_copy_sent_to_a_server_that_was_turned_off_and_on() {
    let server = ServerSim::new();
    let (laptop, phone) = two_devices(&server);
    let old = width(&phone, 1);
    laptop.storage.set_now(T0 + 120_000);
    edit_street(&laptop, 1, 140);
    laptop.vm.sync();
    let edited = width(&laptop, 1);
    server.cycle();
    // the phone never had the edit, and is the first to fill the new copy
    phone.vm.sync();
    assert_eq!(server.live().len(), 1);
    laptop.vm.sync();
    phone.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!((width(d, 1), scenario_widths(d, 1)), (edited, vec![("Replaced version".to_string(), old)]));
    }
}

#[test]
fn two_scenarios_made_apart_under_one_number_stay_two_where_one_was_sent_as_a_page_closed() {
    let server = ServerSim::new();
    let (laptop, phone) = two_devices(&server);
    for (d, name, at) in [(&phone, "Narrow", T0 + 120_000), (&laptop, "Wide", T0 + 130_000)] {
        d.storage.set_now(at);
        let store = CityStore::sample(first(&d.ports.storage));
        assert!(store.change_street_scenarios(1, |s, baseline| s.create(name, baseline.clone())).is_ok());
        d.vm.leave();
    }
    laptop.vm.sync();
    phone.vm.sync();
    for d in [&laptop, &phone] {
        let names: Vec<String> = scenario_widths(d, 1).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["Narrow", "Wide"]);
    }
}

#[test]
fn a_change_undone_elsewhere_is_not_overwritten_by_the_device_that_was_never_told_its_own_was_taken() {
    let server = ServerSim::new();
    let (laptop, phone) = two_devices(&server);
    let old = width(&laptop, 1);
    laptop.storage.set_now(T0 + 120_000);
    edit_street(&laptop, 1, 140);
    let edited = width(&laptop, 1);
    laptop.vm.leave();
    phone.vm.sync();
    phone.storage.set_now(T0 + 130_000);
    edit_street(&phone, 1, -140);
    assert_eq!(width(&phone, 1), old);
    phone.vm.sync();
    laptop.vm.sync();
    phone.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!((width(d, 1), scenario_widths(d, 1)), (old, vec![("Replaced version".to_string(), edited)]));
    }
}

#[test]
fn a_scenario_restored_elsewhere_outlives_a_deletion_whose_answer_was_lost() {
    let server = ServerSim::new();
    let (laptop, phone) = two_devices(&server);
    let store = |d: &Device| CityStore::sample(first(&d.ports.storage));
    laptop.storage.set_now(T0 + 120_000);
    assert!(store(&laptop).change_street_scenarios(1, |s, baseline| s.create("S", baseline.clone())).is_ok());
    laptop.vm.sync();
    laptop.storage.set_now(T0 + 130_000);
    assert!(store(&laptop).change_street_scenarios(1, |s, _| s.delete(1)).is_ok());
    laptop.vm.leave();
    phone.vm.sync();
    assert_eq!(scenario_widths(&phone, 1), []);
    phone.storage.set_now(T0 + 140_000);
    assert!(store(&phone).change_street_scenarios(1, |s, baseline| s.create("S", baseline.clone())).is_ok());
    phone.vm.sync();
    laptop.vm.sync();
    phone.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!(scenario_widths(d, 1).len(), 1);
    }
}

#[test]
fn a_change_undone_elsewhere_is_not_taken_for_a_version_sent_that_never_arrived() {
    let server = ServerSim::new();
    let (laptop, phone) = two_devices(&server);
    let old = width(&laptop, 1);
    // sent with the design as it was, and never arrived
    laptop.storage.set_now(T0 + 120_000);
    assert!(CityStore::sample(first(&laptop.ports.storage)).change_street_scenarios(1, |s, baseline| s.create("S", baseline.clone())).is_ok());
    server.down.set(true);
    laptop.vm.leave();
    server.down.set(false);
    laptop.storage.set_now(T0 + 130_000);
    edit_street(&laptop, 1, 140);
    let edited = width(&laptop, 1);
    laptop.vm.leave();
    phone.vm.sync();
    phone.storage.set_now(T0 + 140_000);
    edit_street(&phone, 1, -140);
    phone.vm.sync();
    laptop.vm.sync();
    phone.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!((width(d, 1), scenario_widths(d, 1)), (old, vec![("S".to_string(), old), ("Replaced version".to_string(), edited)]));
    }
}

#[test]
fn a_design_restored_elsewhere_is_not_overwritten_by_the_device_whose_removal_was_not_answered_for() {
    let server = ServerSim::new();
    let (laptop, phone) = two_devices(&server);
    laptop.storage.set_now(T0 + 120_000);
    let key = edit_street(&laptop, 1, 140);
    let edited = width(&laptop, 1);
    laptop.vm.sync();
    laptop.storage.set_now(T0 + 130_000);
    // as restoring a milestone from before the edit does
    assert!(local::remove(&crate::record_sources(), &laptop.ports.storage, &street_id(&key)));
    assert!(model::mark(&*first(&laptop.ports.storage), Kind::Street, &key, true));
    laptop.vm.leave();
    phone.vm.sync();
    let imported = width(&phone, 1);
    assert_ne!(imported, edited);
    phone.storage.set_now(T0 + 140_000);
    edit_street(&phone, 1, imported - edited);
    phone.vm.sync();
    laptop.storage.set_now(T0 + 150_000);
    edit_street(&laptop, 1, 20);
    let later = width(&laptop, 1);
    laptop.vm.sync();
    phone.vm.sync();
    for d in [&laptop, &phone] {
        assert_eq!((width(d, 1), scenario_widths(d, 1)), (later, vec![("Replaced version".to_string(), edited)]));
    }
}
