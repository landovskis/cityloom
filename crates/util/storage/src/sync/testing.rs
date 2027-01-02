//! What the sync's tests and those of the slices over it share: a stand-in for the server, a browser to sync with it,
//! and sources that no test may read.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use serde_json::Value;

use crate::sync::model::Kind;
use crate::sync::source::{Holds, PhotoRecords, ProjectSet, RecordSource, Shared, Sources};
use crate::sync::vm::SyncVm;
use cityloom_util_ports_model::ports::{
    ManualScheduler, Me, MemoryStorage, Photo, PhotoStore, Ports, RecordingAnnouncer, WorkAnswer, WorkAsk, WorkError, WorkPage, WorkPushed, WorkPut,
    WorkRecord, WorkResult, WorkStatus, WorkSync,
};

#[derive(Clone)]
pub struct Row {
    pub rev: i64,
    pub edited_at: String,
    pub deleted: bool,
    pub body: Option<Value>,
    /// The server could not open the body: it comes with `error: "corrupt"` and none.
    pub corrupt: bool,
}

/// The server's rules in memory: one account.
pub struct ServerSim {
    pub rows: RefCell<BTreeMap<(String, String), Row>>,
    pub rev: Cell<i64>,
    pub floor: Cell<i64>,
    pub storing: Cell<bool>,
    pub down: Cell<bool>,
    /// Pushes fail as `down` does; pulls still answer.
    pub fail_pushes: Cell<bool>,
    /// Pushes are kept, but the answer never arrives.
    pub lose_answers: Cell<bool>,
    /// The copy of the account's work: another one after `cycle`.
    pub epoch: RefCell<String>,
    /// The server's clock, as a stamp; None means no time is ahead of it.
    pub now: RefCell<Option<String>>,
    pub calls: RefCell<Vec<String>>,
    /// The account the session cookie in this browser belongs to, as a pull says it; None says nothing.
    pub user: RefCell<Option<String>>,
}

impl ServerSim {
    pub fn new() -> Rc<ServerSim> {
        Rc::new(ServerSim {
            rows: RefCell::new(BTreeMap::new()),
            rev: Cell::new(0),
            floor: Cell::new(0),
            storing: Cell::new(true),
            down: Cell::new(false),
            fail_pushes: Cell::new(false),
            lose_answers: Cell::new(false),
            epoch: RefCell::new("e1".into()),
            now: RefCell::new(None),
            calls: RefCell::new(Vec::new()),
            user: RefCell::new(None),
        })
    }

    /// Another device turned storage off and on again: the copy is a new one, with its counter back at 0.
    pub fn cycle(&self) {
        self.rows.borrow_mut().clear();
        self.rev.set(0);
        self.floor.set(0);
        let next = format!("{}+", self.epoch.borrow());
        *self.epoch.borrow_mut() = next;
    }

    pub fn record(key: &(String, String), row: &Row) -> WorkRecord {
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
    pub fn live(&self) -> Vec<String> {
        self.rows.borrow().iter().filter(|(_, r)| !r.deleted).map(|((k, key), _)| format!("{k}/{key}")).collect()
    }

    pub fn tombstones(&self) -> usize {
        self.rows.borrow().values().filter(|r| r.deleted).count()
    }

    pub fn row(&self, kind: &str, key: &str) -> Option<Row> {
        self.rows.borrow().get(&(kind.to_string(), key.to_string())).cloned()
    }

    pub fn seed(&self, kind: &str, key: &str, body: Value, at: &str) {
        self.rev.set(self.rev.get() + 1);
        self.rows
            .borrow_mut()
            .insert((kind.into(), key.into()), Row { rev: self.rev.get(), edited_at: at.into(), deleted: false, body: Some(body), corrupt: false });
    }

    /// A record whose body the server cannot open (a key that was lost).
    pub fn seed_corrupt(&self, kind: &str, key: &str, at: &str) {
        self.rev.set(self.rev.get() + 1);
        self.rows.borrow_mut().insert((kind.into(), key.into()), Row { rev: self.rev.get(), edited_at: at.into(), deleted: false, body: None, corrupt: true });
    }

    /// A tombstone that was purged: the row is gone and a device from before it must resync.
    pub fn purge(&self, kind: &str, key: &str) {
        self.rows.borrow_mut().remove(&(kind.to_string(), key.to_string()));
        self.rev.set(self.rev.get() + 1);
        self.floor.set(self.rev.get());
    }

    pub fn pulled(&self, ask: WorkAsk) -> Result<WorkPage, WorkError> {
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

    pub fn pushed(&self, batch: Vec<WorkPut>) -> Result<WorkPushed, WorkError> {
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
            let accept = existing.as_ref().is_none_or(|row| {
                row.rev == put.base_rev || (at > row.edited_at && (put.deleted || !matches!(put.kind.as_str(), "street" | "junction" | "presentation")))
            });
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
        let answer = self.pushed(batch);
        done(if self.lose_answers.get() { Err(WorkError::Unavailable) } else { answer });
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
pub fn page(rev: i64) -> WorkPage {
    WorkPage { epoch: "e1".into(), rev, more: false, records: vec![], user: None }
}

/// A browser: its storage, its clock, and a sync view-model talking to `server`.
pub struct Device {
    pub ports: Ports,
    pub storage: Rc<MemoryStorage>,
    pub scheduler: Rc<ManualScheduler>,
    pub announcer: Rc<RecordingAnnouncer>,
    pub vm: Rc<SyncVm>,
}

/// The time the tests start from: 2027-01-15T08:00:00Z.
pub const T0: u64 = 1_800_000_000_000;

pub fn ada() -> Me {
    Me { id: "ada".into(), display_name: "Ada".into(), store_on_server: Some(true), identities: vec![] }
}

/// Sources for a test that keeps no record: every method panics, so that a test which comes to read one says so.
pub fn untouched_sources() -> Sources {
    Sources {
        street: Box::new(Untouched),
        junction: Box::new(Untouched),
        rule: Box::new(Untouched),
        area: Box::new(Untouched),
        milestone: Box::new(Untouched),
        presentation: Box::new(Untouched),
        standards: Box::new(Untouched),
        photos: Box::new(Untouched),
        projects: Box::new(Untouched),
    }
}

struct Untouched;

impl RecordSource for Untouched {
    fn usable(&self, _: &Shared) -> bool {
        unreachable!("no test here reads a record")
    }
    fn read(&self, _: &Shared, _: &str) -> Option<Value> {
        unreachable!("no test here reads a record")
    }
    fn keeps(&self, _: &str, _: &Value) -> bool {
        unreachable!("no test here reads a record")
    }
    fn write(&self, _: &Shared, _: &str, _: &Value) -> bool {
        unreachable!("no test here reads a record")
    }
    fn remove(&self, _: &Shared, _: &str) -> bool {
        unreachable!("no test here reads a record")
    }
    fn stale_body(&self, _: &Value) -> bool {
        unreachable!("no test here reads a record")
    }
    fn stale_keys(&self, _: &Shared) -> BTreeSet<String> {
        unreachable!("no test here reads a record")
    }
}

impl ProjectSet for Untouched {
    fn usable(&self, _: &Shared) -> bool {
        unreachable!("no test here reads a record")
    }
    fn ids(&self, _: &Shared) -> Vec<String> {
        unreachable!("no test here reads a record")
    }
    fn records(&self, _: &Shared, _: &str) -> Vec<(Kind, String)> {
        unreachable!("no test here reads a record")
    }
    fn synced(&self, _: &Shared) -> Vec<String> {
        unreachable!("no test here reads a record")
    }
    fn read(&self, _: &Shared, _: &str) -> Option<Value> {
        unreachable!("no test here reads a record")
    }
    fn write(&self, _: &Shared, _: &str, _: &Value) -> bool {
        unreachable!("no test here reads a record")
    }
    fn remove(&self, _: &Shared, _: &str) -> bool {
        unreachable!("no test here reads a record")
    }
    fn listed(&self, _: &Shared, _: &str) -> bool {
        unreachable!("no test here reads a record")
    }
    fn ensure(&self, _: &Shared, _: &str) -> bool {
        unreachable!("no test here reads a record")
    }
    fn forget_photos(&self, _: &Rc<dyn PhotoStore>, _: &str) {
        unreachable!("no test here reads a record")
    }
    fn legacy_waiting(&self, _: &Shared) -> bool {
        unreachable!("no test here reads a record")
    }
    fn legacy_hold(&self, _: &Shared) -> Option<Holds> {
        unreachable!("no test here reads a record")
    }
    fn rename_rules(&self, _: &Shared) -> Vec<(String, String, String)> {
        unreachable!("no test here reads a record")
    }
}

impl PhotoRecords for Untouched {
    fn photo(&self, _: &str, _: &Value) -> Option<Photo> {
        unreachable!("no test here reads a record")
    }
    fn named(&self, _: &Shared, _: &str) -> bool {
        unreachable!("no test here reads a record")
    }
}
