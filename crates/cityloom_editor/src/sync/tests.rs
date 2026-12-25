//! The sync view-model against a stand-in for the server that keeps the server's rules (revisions, accept or
//! supersede, tombstones, a floor for 410), and against the manual fake for the order of calls.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use serde_json::{Value, json};

use crate::city::store::CityStore;
use crate::presentation::store::PresentationStore;
use crate::project::ProjectStore;
use crate::restriction::model::Rule;
use crate::restriction::store::RestrictionStore;
use crate::shared::i18n::{Args, Locale};
use crate::shared::ports::{
    FakeWorkSync, ManualScheduler, Me, MemoryStorage, Ports, RecordingAnnouncer, Storage, WorkAnswer, WorkAsk, WorkCall, WorkError, WorkPage, WorkPushed,
    WorkPut, WorkRecord, WorkReply, WorkResult, WorkStatus, WorkSync, test_ports_with_time,
};
use crate::sync::model::{self, Change, Id, Kind, Origin, Report};
use crate::sync::vm::{Status, SyncVm};
use crate::sync::{RESOURCES, hub, local, text};

/// Where the first project keeps its edits: the sync reads every project's records from its own documents.
const FIRST_EDITS: &str = "cityloom-edits@first";

/// The first project's view of a device's storage, where its stores keep its places.
fn first(storage: &Rc<dyn Storage>) -> Rc<dyn Storage> {
    Rc::new(crate::shared::scoped::ScopedStorage::new(storage.clone(), crate::shared::project_id::FIRST))
}

#[derive(Clone)]
pub(crate) struct Row {
    pub(crate) rev: i64,
    pub(crate) edited_at: String,
    deleted: bool,
    body: Option<Value>,
    /// The server could not open the body: it comes with `error: "corrupt"` and none.
    corrupt: bool,
}

/// The server's rules in memory: one account.
pub(crate) struct ServerSim {
    rows: RefCell<BTreeMap<(String, String), Row>>,
    rev: Cell<i64>,
    floor: Cell<i64>,
    storing: Cell<bool>,
    down: Cell<bool>,
    /// Pushes fail as `down` does; pulls still answer.
    fail_pushes: Cell<bool>,
    /// The copy of the account's work: another one after `cycle`.
    epoch: RefCell<String>,
    /// The server's clock, as a stamp; None means no time is ahead of it.
    now: RefCell<Option<String>>,
    calls: RefCell<Vec<String>>,
    /// The account the session cookie in this browser belongs to, as a pull says it; None says nothing.
    user: RefCell<Option<String>>,
}

impl ServerSim {
    pub(crate) fn new() -> Rc<ServerSim> {
        Rc::new(ServerSim {
            rows: RefCell::new(BTreeMap::new()),
            rev: Cell::new(0),
            floor: Cell::new(0),
            storing: Cell::new(true),
            down: Cell::new(false),
            fail_pushes: Cell::new(false),
            epoch: RefCell::new("e1".into()),
            now: RefCell::new(None),
            calls: RefCell::new(Vec::new()),
            user: RefCell::new(None),
        })
    }

    /// Another device turned storage off and on again: the copy is a new one, with its counter back at 0.
    fn cycle(&self) {
        self.rows.borrow_mut().clear();
        self.rev.set(0);
        self.floor.set(0);
        let next = format!("{}+", self.epoch.borrow());
        *self.epoch.borrow_mut() = next;
    }

    fn record(key: &(String, String), row: &Row) -> WorkRecord {
        WorkRecord {
            kind: key.0.clone(),
            key: key.1.clone(),
            rev: row.rev,
            edited_at: row.edited_at.clone(),
            deleted: row.deleted,
            body: row.body.clone(),
            error: row.corrupt.then(|| "corrupt".to_string()),
        }
    }

    /// The live records as `kind/key`.
    pub(crate) fn live(&self) -> Vec<String> {
        self.rows.borrow().iter().filter(|(_, r)| !r.deleted).map(|((k, key), _)| format!("{k}/{key}")).collect()
    }

    pub(crate) fn tombstones(&self) -> usize {
        self.rows.borrow().values().filter(|r| r.deleted).count()
    }

    pub(crate) fn row(&self, kind: &str, key: &str) -> Option<Row> {
        self.rows.borrow().get(&(kind.to_string(), key.to_string())).cloned()
    }

    fn seed(&self, kind: &str, key: &str, body: Value, at: &str) {
        self.rev.set(self.rev.get() + 1);
        self.rows
            .borrow_mut()
            .insert((kind.into(), key.into()), Row { rev: self.rev.get(), edited_at: at.into(), deleted: false, body: Some(body), corrupt: false });
    }

    /// A record whose body the server cannot open (a key that was lost).
    fn seed_corrupt(&self, kind: &str, key: &str, at: &str) {
        self.rev.set(self.rev.get() + 1);
        self.rows.borrow_mut().insert((kind.into(), key.into()), Row { rev: self.rev.get(), edited_at: at.into(), deleted: false, body: None, corrupt: true });
    }

    /// A tombstone that was purged: the row is gone and a device from before it must resync.
    fn purge(&self, kind: &str, key: &str) {
        self.rows.borrow_mut().remove(&(kind.to_string(), key.to_string()));
        self.rev.set(self.rev.get() + 1);
        self.floor.set(self.rev.get());
    }

    fn pulled(&self, ask: WorkAsk) -> Result<WorkPage, WorkError> {
        if self.down.get() {
            return Err(WorkError::Unavailable);
        }
        if !self.storing.get() {
            return Err(WorkError::StorageOff);
        }
        if ask.epoch.as_ref().is_some_and(|epoch| *epoch != *self.epoch.borrow()) {
            return Err(WorkError::Reset);
        }
        if (ask.start > 0 && ask.start < self.floor.get()) || ask.since > self.rev.get() {
            return Err(WorkError::Resync);
        }
        let mut records: Vec<WorkRecord> =
            self.rows.borrow().iter().filter(|(_, r)| r.rev > ask.since && (!r.deleted || ask.start > 0)).map(|(k, r)| ServerSim::record(k, r)).collect();
        records.sort_by_key(|r| r.rev);
        let more = records.len() > 500;
        records.truncate(500);
        let rev = if more { records.last().map_or(self.rev.get(), |r| r.rev) } else { self.rev.get() };
        Ok(WorkPage { epoch: self.epoch.borrow().clone(), rev, more, records, user: self.user.borrow().clone() })
    }

    fn pushed(&self, batch: Vec<WorkPut>) -> Result<WorkPushed, WorkError> {
        if self.down.get() || self.fail_pushes.get() {
            return Err(WorkError::Unavailable);
        }
        if !self.storing.get() {
            return Err(WorkError::StorageOff);
        }
        let mut results = Vec::new();
        for put in batch {
            let key = (put.kind.clone(), put.key.clone());
            let existing = self.rows.borrow().get(&key).cloned();
            // a time ahead of the server's clock counts as the clock
            let at = match &*self.now.borrow() {
                Some(now) if put.edited_at > *now => now.clone(),
                _ => put.edited_at.clone(),
            };
            let accept = existing.as_ref().is_none_or(|row| row.rev == put.base_rev || at > row.edited_at);
            if accept {
                self.rev.set(self.rev.get() + 1);
                let row = Row { rev: self.rev.get(), edited_at: at, deleted: put.deleted, body: put.body.clone(), corrupt: false };
                self.rows.borrow_mut().insert(key, row.clone());
                results.push(WorkResult { kind: put.kind, key: put.key, status: WorkStatus::Accepted, rev: row.rev, record: None });
            } else {
                let row = existing.expect("superseded means there is a row");
                results.push(WorkResult {
                    kind: put.kind,
                    key: put.key,
                    status: WorkStatus::Superseded,
                    rev: row.rev,
                    record: Some(ServerSim::record(&key, &row)),
                });
            }
        }
        Ok(WorkPushed { rev: self.rev.get(), results })
    }
}

impl WorkSync for ServerSim {
    fn pull(&self, ask: WorkAsk, done: WorkAnswer<WorkPage>) {
        let call = if ask.since == ask.start { format!("pull {}", ask.since) } else { format!("pull {} from {}", ask.since, ask.start) };
        self.calls.borrow_mut().push(call);
        done(self.pulled(ask));
    }
    fn push(&self, batch: Vec<WorkPut>, keepalive: bool, done: WorkAnswer<WorkPushed>) {
        self.calls.borrow_mut().push(format!("push {} keepalive={keepalive}", batch.len()));
        done(self.pushed(batch));
    }
    fn clear(&self, done: WorkAnswer<()>) {
        self.calls.borrow_mut().push("clear".into());
        self.rows.borrow_mut().clear();
        self.rev.set(0);
        self.floor.set(0);
        done(Ok(()));
    }
}

/// A page of the server's answer with nothing in it.
fn page(rev: i64) -> WorkPage {
    WorkPage { epoch: "e1".into(), rev, more: false, records: vec![], user: None }
}

/// A browser: its storage, its clock, and a sync view-model talking to `server`.
pub(crate) struct Device {
    pub(crate) ports: Ports,
    pub(crate) storage: Rc<MemoryStorage>,
    scheduler: Rc<ManualScheduler>,
    announcer: Rc<RecordingAnnouncer>,
    pub(crate) vm: Rc<SyncVm>,
}

/// The sync carries every project: given a project's storage it would prefix that project's wire keys a second time,
/// so it refuses one, in a release build too (an `assert!`, not a `debug_assert!`).
#[test]
#[should_panic(expected = "the sync is given the root storage, not a project's")]
fn the_sync_refuses_a_project_s_storage() {
    let (ports, ..) = test_ports_with_time();
    SyncVm::new(crate::shared::scoped::in_project(ports, "p1"), crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
}

pub(crate) fn device(server: &Rc<ServerSim>, now: u64) -> Device {
    let (mut ports, announcer, storage, scheduler) = test_ports_with_time();
    storage.set_now(now);
    ports.work = server.clone();
    let vm = SyncVm::new(ports.clone(), crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
    Device { ports, storage, scheduler, announcer, vm }
}

/// The time the tests start from: 2027-01-15T08:00:00Z.
pub(crate) const T0: u64 = 1_800_000_000_000;

pub(crate) fn ada() -> Me {
    Me { id: "ada".into(), display_name: "Ada".into(), store_on_server: Some(true), identities: vec![] }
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
fn the_ftl_files_have_the_same_messages_and_variables() {
    assert_eq!(crate::shared::i18n::tests::parity_problems(RESOURCES.en, RESOURCES.fr), Vec::<String>::new());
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
    assert_eq!((report.get().ok, report.get().sent, report.get().received), (true, 1, 1), "street 2 went up, street 1 came down");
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
    assert_eq!(row.edited_at, model::stamp(T0 + 10_000));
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
    hub::register(|| {}, move |changes: &[Change]| t.borrow_mut().extend(changes.iter().map(|c| (c.id.name(), c.origin))));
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
    hub::register(|| {}, move |changes: &[Change]| t.borrow_mut().extend(changes.iter().map(|c| c.origin)));
    laptop.vm.sync();
    phone.vm.sync();
    assert_eq!(width(&phone, 1), width(&laptop, 1), "both keep the later edit");
    assert_eq!(*told.borrow(), [Origin::Replaced], "the phone's own change lost, and it is told so");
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
    let bobs = SyncVm::new(Ports { work: bob_server.clone(), ..d.ports.clone() }, crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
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
    hub::register(|| {}, move |changes: &[Change]| t.borrow_mut().extend(changes.iter().map(|c| (c.id.name(), c.origin))));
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
    let vm = SyncVm::new(ports.clone(), crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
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
    let vm = SyncVm::new(ports.clone(), crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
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
    let vm = SyncVm::new(ports.clone(), crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
    vm.known(&ada());
    assert!(work.answer(WorkReply::Page(Ok(page(0)))));
    (work, announcer, storage, scheduler, vm, ports)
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
    hub::register(|| {}, move |changes: &[Change]| t.borrow_mut().extend(changes.iter().map(|c| (c.id.name(), c.origin))));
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
fn the_server_stand_in_decides_as_the_shared_truth_table_says() {
    // The file the server's own unit test reads (cityloom_server/src/work.rs): the stand-in cannot drift from the rule.
    let cases: Vec<Value> = serde_json::from_str(include_str!("../../../cityloom_server/tests/data/accept_rules.json")).unwrap();
    assert!(cases.len() >= 7, "the table is not empty");
    let secs = |v: &Value| model::stamp(T0 + v.as_i64().unwrap() as u64 * 1000);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let server = ServerSim::new();
        if let Some(row) = case["row"].as_object() {
            let rev = row["rev"].as_i64().unwrap();
            server.rev.set(rev);
            server.rows.borrow_mut().insert(
                ("street".into(), "a".into()),
                Row { rev, edited_at: secs(&row["edited_at"]), deleted: false, body: Some(json!({"was": true})), corrupt: false },
            );
        }
        *server.now.borrow_mut() = Some(secs(&case["now"]));
        let put = WorkPut {
            kind: "street".into(),
            key: "a".into(),
            base_rev: case["put"]["base_rev"].as_i64().unwrap(),
            edited_at: secs(&case["put"]["edited_at"]),
            deleted: false,
            body: Some(json!({"is": true})),
        };
        let got = server.pushed(vec![put]).unwrap();
        let verdict = if got.results[0].status == WorkStatus::Accepted { "accepted" } else { "superseded" };
        assert_eq!((verdict, got.results[0].rev), (case["verdict"].as_str().unwrap(), case["rev"].as_i64().unwrap()), "{name}");
        assert_eq!(server.row("street", "a").unwrap().edited_at, secs(&case["at"]), "{name}");
    }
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
        server.seed("presentation", "current", theirs.clone(), &crate::sync::model::stamp(T0));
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
fn a_photo_this_build_does_not_keep_is_left_alone_and_the_rest_still_syncs() {
    hub::reset();
    let server = ServerSim::new();
    server.seed("photo", "ph-abc", json!({"jpeg": "AA=="}), &crate::sync::model::stamp(T0));
    let laptop = device(&server, T0 + 1_000);
    let key = edit_street(&laptop, 1, 100);
    laptop.vm.known(&ada());
    assert!(server.live().contains(&format!("street/{key}")), "{:?}", server.live());
    assert_eq!(laptop.vm.status(), Status::Newer, "work on the server this build cannot keep, said where the status is");
    let doc = crate::sync::model::open(&*laptop.storage).unwrap();
    assert_eq!(doc.entry(&Id::new(Kind::Photo, "ph-abc")), None, "not adopted");
    assert_eq!(doc.rev, 0, "so it is pulled again, by a build that keeps photos");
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
        server.seed("presentation", "current", body.clone(), &crate::sync::model::stamp(T0 + 5_000));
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
    let vm = SyncVm::new(ports.clone(), crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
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
    use crate::shared::ports::test_ports_full;
    hub::reset();
    let t = test_ports_full();
    let vm = SyncVm::new(t.ports.clone(), crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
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
fn the_status_and_the_announcements_are_said_in_both_languages() {
    let en = crate::i18n_for(Locale::En);
    let fr = crate::i18n_for(Locale::FrCa);
    assert_eq!(text::status_text(&en, Status::Off), None);
    assert_eq!(text::status_text(&en, Status::Synced).as_deref(), Some("Synced"));
    assert_eq!(text::status_text(&fr, Status::NotSynced).as_deref(), Some("Pas encore synchronisé"));
    let merged = |i: &crate::shared::i18n::I18n, sent, received| i.tr_now("sync-merged", &Args::new().num("sent", sent).num("received", received));
    assert_eq!(merged(&en, 1, 0), "Your work was merged with your account: 1 place sent, 0 places received.");
    assert_eq!(merged(&en, 3, 2), "Your work was merged with your account: 3 places sent, 2 places received.");
    assert_eq!(merged(&fr, 0, 1), "Votre travail a été fusionné avec votre compte\u{a0}: 0 lieu envoyé, 1 lieu reçu.");
    assert!(en.missing().is_empty() && fr.missing().is_empty());
}

#[test]
fn a_record_the_server_superseded_is_published_so_an_open_editor_reloads_and_is_told_its_change_lost() {
    let (work, _, _, _, _, _) = two_waiting_places();
    let told = Rc::new(RefCell::new(Vec::new()));
    let t = told.clone();
    hub::register(|| {}, move |changes: &[Change]| t.borrow_mut().extend(changes.iter().map(|c| (c.id.name(), c.origin))));
    let batch = match work.calls().as_slice() {
        [WorkCall::Push { batch, .. }] => batch.clone(),
        other => panic!("{other:?}"),
    };
    let theirs = WorkRecord {
        kind: "street".into(),
        key: batch[0].key.clone(),
        rev: 5,
        edited_at: model::stamp(T0 + 60_000),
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
    let vm = SyncVm::new(ports.clone(), crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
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
    let vm = SyncVm::new(ports.clone(), crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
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
fn the_numbers_and_units_of_the_french_messages_do_not_break_across_lines() {
    let fr = crate::i18n_for(Locale::FrCa);
    assert_eq!(
        fr.tr_now("sync-too-large-bytes", &Args::new()),
        "Le serveur conserve au plus 16\u{a0}Mo de travail par compte; le reste demeure sur cet appareil seulement."
    );
    assert!(fr.tr_now("sync-too-large-records", &Args::new()).contains("5\u{a0}000\u{a0}enregistrements"));
    assert!(fr.tr_now("sync-too-large-record", &Args::new()).contains("64\u{a0}Ko"));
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
    assert_eq!(server.row("street", &key).unwrap().edited_at, model::stamp(T0 + 300_000));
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
    assert!(server.row("street", &key).unwrap().edited_at > model::stamp(T0 + 100_000));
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
fn a_tab_that_still_believes_in_the_previous_account_does_not_sync_under_the_new_ones_cookie() {
    hub::reset();
    let server = ServerSim::new();
    *server.user.borrow_mut() = Some("bob".into()); // the browser's cookie is Bob's
    let tab2 = device(&server, T0 + 100_000);
    edit_street(&tab2, 1, 100);
    let bob = Me { id: "bob".into(), display_name: "Bob".into(), store_on_server: Some(true), identities: vec![] };
    tab2.vm.known(&bob);
    // tab 1 was open as Ada and is shown again
    let tab1 = SyncVm::new(tab2.ports.clone(), crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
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

#[test]
fn a_mark_through_a_project_scoped_storage_carries_the_project_in_its_key() {
    let inner = Rc::new(MemoryStorage::default());
    let scoped = crate::shared::scoped::ScopedStorage::new(inner.clone(), "p1");
    assert!(model::mark(&scoped, Kind::Street, "w1", false));
    let doc = model::open(&scoped).unwrap();
    assert!(doc.entry(&Id::new(Kind::Street, "p1:w1")).is_some());
    assert!(doc.entry(&Id::new(Kind::Street, "w1")).is_none());

    let plain = MemoryStorage::default();
    assert!(model::mark(&plain, Kind::Street, "w1", false));
    let doc = model::open(&plain).unwrap();
    assert!(doc.entry(&Id::new(Kind::Street, "w1")).is_some());
    assert!(doc.entry(&Id::new(Kind::Street, "p1:w1")).is_none());
}

#[test]
fn a_mark_whose_wire_key_would_name_another_project_is_not_kept() {
    let inner = Rc::new(MemoryStorage::default());
    let first = crate::shared::scoped::ScopedStorage::new(inner.clone(), "first");
    assert!(!model::mark(&first, Kind::Street, "p-abc:w1", false), "it would travel as project p-abc's w1");
    assert!(model::open(&first).unwrap().records.is_empty());
    let other = crate::shared::scoped::ScopedStorage::new(inner.clone(), "p1");
    assert!(model::mark(&other, Kind::Street, "p-abc:w1", false), "p1:p-abc:w1 comes back as p1's");
}

#[test]
fn a_mark_whose_wire_key_the_server_would_refuse_is_not_kept() {
    // Review Focus 1: a record the server answers 400 for would stop every batch it is in.
    let inner = Rc::new(MemoryStorage::default());
    let scoped = crate::shared::scoped::ScopedStorage::new(inner.clone(), "p-0123456789ab");
    let long = format!("w{}", "1".repeat(189));
    assert!(!model::mark(&scoped, Kind::Street, &long, false), "p-0123456789ab:{long} is 205 characters");
    assert!(model::open(&scoped).unwrap().records.is_empty());
    assert!(model::mark(&*inner, Kind::Street, &long, false), "bare, the same key fits");
}

/// The project `project`'s own view of the device's storage, as its pages will have it.
fn in_project(d: &Device, project: &str) -> Rc<dyn Storage> {
    Rc::new(crate::shared::scoped::ScopedStorage::new(d.ports.storage.clone(), project))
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
    ports.storage = Rc::new(crate::shared::scoped::ScopedStorage::new(storage, "p1"));
    SyncVm::new(ports, crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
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
    assert!(store.delete(&plateau.id));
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
    let vm = SyncVm::new(ports, crate::i18n_for(Locale::En), std::rc::Rc::new(crate::record_sources()));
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
    assert_eq!((entry.rev, entry.edited_at), (4, model::stamp(T0)), "on top of the server's revision, edited now");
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
        assert_eq!((entry.rev, entry.edited_at), (4, model::stamp(T0)), "pending {pending}: on top of the stale revision, edited now");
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

/// The six kinds every build has known since the sync began; each kind after them raised `KINDS` (CLM-113), so a
/// device an older build stepped over catches up. A new kind without a raised `KINDS` fails here.
#[test]
fn each_kind_after_the_first_six_raises_kinds() {
    assert_eq!(Kind::ALL.len(), 6 + model::KINDS as usize);
}

#[test]
fn a_new_document_needs_no_catch_up() {
    assert_eq!(model::SyncDoc::new().kinds, model::KINDS);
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
    if kind == Kind::Project { Id::new(kind, key) } else { Id::new(kind, &crate::shared::project_id::wire_key(project, key)) }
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
        Kind::Photo => json!({"bytes": "..."}),
    }
}

/// Where `project` keeps a record of `kind`, the text kept once `body_of` is written, and once it is removed again.
/// None for a photo, which is not kept.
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
            assert_eq!(local::keeps(&crate::record_sources(), &id, &body), kind != Kind::Photo, "{case}");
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
            assert!(local::remove(&crate::record_sources(), &s, &id), "{case}");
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
        let fresh = Id::new(Kind::Street, &crate::shared::project_id::wire_key(project, "w2"));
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
    let area = crate::shared::area::default_area().to_query();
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
        assert!(local::remove(&crate::record_sources(), &s, &id_of(kind, "first")), "{kind:?}");
        assert!(local::remove(&crate::record_sources(), &s, &id_of(kind, "p8")), "{kind:?}");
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
        (id_of(Kind::Photo, "first"), body_of(Kind::Photo)),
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
    let area = crate::shared::area::default_area().to_query();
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
    let in_project = |id: &str| -> Rc<dyn Storage> { Rc::new(crate::shared::scoped::ScopedStorage::new(root.clone(), id)) };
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
    let now = model::stamp(T0 + 1_000);
    let mut expected = vec![
        (format!("rule/{first_new}"), true, false, 0, now.clone()),
        (format!("rule/p1:{one_new}"), true, false, 0, now.clone()),
        ("rule/p1:r1".to_string(), true, true, 5, now),
    ];
    expected.sort();
    assert_eq!(rules, expected, "an old id never sent is forgotten");
}
