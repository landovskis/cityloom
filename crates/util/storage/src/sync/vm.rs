//! Runs the sync. Signed in with storage on the server, it pulls, merges and pushes: when a page opens (once the
//! account says storage is on), shortly after a write (debounced like the save, and not more than once every two
//! seconds), when the tab shows again, when the network returns, and, with `keepalive`, when the page is left. A
//! failure leaves everything marked to send. It never blocks editing, and it does not keep a connection open.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use leptos::prelude::*;

use crate::sync::model::{self, Change, Entry, Id, Kind, MarkId, Origin, Report, SyncDoc};
use crate::sync::repository::Outcome;
use crate::sync::source::Sources;
use crate::sync::{hub, local, repository, text};
use cityloom_util_ports_model::ports::{Me, Ports, WorkAsk, WorkError, WorkPushed, WorkPut, WorkRecord, WorkStatus};
use cityloom_util_ports_model::project_id::wire_key;
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::{Said, say_now};
use cityloom_util_text_model::units::Units;

/// After the last write, before a run.
const DEBOUNCE_MS: u32 = 250;
/// Between two runs that writes start: the server's limit for these routes is about one call a second.
const MIN_GAP_MS: u64 = 2_000;
/// A run does at most this many calls; a server that never says it is done does not hold the page.
const MAX_ROUNDS: u32 = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Nobody is signed in, or the person did not choose to store their work on the server.
    Off,
    Synced,
    /// Something waits to be sent, or the last run failed.
    NotSynced,
    /// A document of the browser is damaged or from a newer build: its records are neither sent nor changed.
    Paused,
    /// The server holds work this build cannot keep (a newer build's): it is left there until CityLoom is updated.
    Newer,
}

/// Where a page that lost a photo pulls from, valid for the account and server copy it was read from.
struct Resume {
    user: Option<String>,
    epoch: Option<String>,
    rev: i64,
}

/// Told the report of the run waited for.
type Waiter = Box<dyn FnOnce(Report)>;

pub struct SyncVm {
    ports: Ports,
    i18n: Rc<I18n>,
    /// Where the records are read and written.
    sources: Rc<Sources>,
    /// The account whose work is synced, while storage on the server is chosen and someone is signed in.
    user: RefCell<Option<String>>,
    status: ArcRwSignal<Status>,
    running: Cell<bool>,
    /// A write or a request came while a run was going: run again when it ends.
    again: Cell<bool>,
    timer: Cell<Option<u32>>,
    last_end: Cell<u64>,
    told_paused: Cell<bool>,
    told_large: Cell<bool>,
    told_photo: Cell<bool>,
    /// A later save of the same record can queue it. A successful push of other records cannot confirm it.
    unqueued: RefCell<BTreeSet<MarkId>>,
    photos: local::Photos,
    /// Set once the photo store failed to take a pulled photo on this page: the account and the server copy it happened
    /// with, and where this page's later runs pull from. The saved revision stays below the photo, so the next page asks
    /// for it again; without this every run of this page would pull from there.
    retry_at_next_page: RefCell<Option<Resume>>,
    /// The wire keys of the photos asked of the store that it has not answered for.
    asked: RefCell<BTreeSet<String>>,
    /// The server refused the account's work for an account-wide limit (records or bytes): nothing is pushed on this
    /// page any more (the next page open tries again, and so does turning storage on), though pulls go on.
    capped: Cell<bool>,
    /// Told when the server answers for another account than the one this page believes in: the page asks the session
    /// again who is signed in (the shell wires it).
    account_changed: RefCell<Option<Box<dyn Fn()>>>,
    /// Those waiting for the end of the run (the Account page, to count what it merged).
    waiting: RefCell<Vec<Waiter>>,
    /// Asked for while a run was going: they wait for the next run, which starts after the one going.
    queued: RefCell<Vec<Waiter>>,
}

impl hub::Syncs for SyncVm {
    fn enable(self: Rc<Self>, user: &str, done: Box<dyn FnOnce(Report)>) {
        SyncVm::enable(&self, user, done);
    }

    fn disable(&self) {
        SyncVm::disable(self);
    }

    fn stop(&self) {
        SyncVm::stop(self);
    }
}

impl SyncVm {
    /// `ports.storage` is the ROOT storage, never a project's (`ScopedStorage`): the sync carries every project, and
    /// `sync::local` finds each record's project from its wire key. Given a project's storage it refuses, in a release
    /// build too: it would prefix that project's keys a second time.
    pub fn new(ports: Ports, i18n: Rc<I18n>, sources: Rc<Sources>) -> Rc<SyncVm> {
        assert!(ports.storage.project().is_none(), "the sync is given the root storage, not a project's");
        let key = ports.storage.identity();
        let vm = Rc::new(SyncVm {
            photos: local::Photos::new(sources.clone(), ports.photos.clone()),
            ports,
            i18n,
            sources,
            user: RefCell::new(None),
            status: ArcRwSignal::new(Status::Off),
            running: Cell::new(false),
            again: Cell::new(false),
            timer: Cell::new(None),
            last_end: Cell::new(0),
            told_paused: Cell::new(false),
            told_large: Cell::new(false),
            told_photo: Cell::new(false),
            unqueued: RefCell::default(),
            retry_at_next_page: RefCell::default(),
            asked: RefCell::default(),
            capped: Cell::new(false),
            account_changed: RefCell::new(None),
            waiting: RefCell::new(Vec::new()),
            queued: RefCell::new(Vec::new()),
        });
        let weak = Rc::downgrade(&vm);
        hub::on_marked(key, move |ids, outcome| {
            if let Some(vm) = weak.upgrade() {
                match outcome {
                    hub::Mark::Queued => {
                        let mut unqueued = vm.unqueued.borrow_mut();
                        for id in ids {
                            unqueued.remove(id);
                        }
                        drop(unqueued);
                        vm.touch();
                    }
                    hub::Mark::Refused | hub::Mark::RefusedInEditor => vm.mark_failed(ids, outcome),
                }
            }
        });
        let installed: Rc<dyn hub::Syncs> = vm.clone();
        hub::install(&installed);
        vm
    }

    /// What to do when the session cookie turns out to be another account's than the one this page believes in.
    pub fn on_account_changed(&self, f: Box<dyn Fn()>) {
        *self.account_changed.borrow_mut() = Some(f);
    }

    /// The state, drawn again when it changes.
    pub fn status(&self) -> Status {
        self.status.get()
    }

    fn mark_failed(self: &Rc<Self>, ids: &[MarkId], outcome: hub::Mark) {
        self.unqueued.borrow_mut().extend(ids.iter().cloned());
        if self.user.borrow().is_some() {
            self.status.set(Status::NotSynced);
        }
        if matches!(outcome, hub::Mark::RefusedInEditor) {
            return;
        }
        // Let the editor finish its save announcement first. The browser's live region keeps the last message.
        let weak = Rc::downgrade(self);
        self.ports.scheduler.after(
            0,
            Box::new(move || {
                if let Some(vm) = weak.upgrade() {
                    vm.say("sync-not-queued");
                }
            }),
        );
    }

    /// What the menu says of it, in the page's language; None when nothing is synced.
    pub fn status_text(&self) -> Option<String> {
        text::status_text(&self.i18n, self.status.get())
    }

    fn say(&self, key: &str) {
        self.ports.announcer.say(&self.i18n.tr_now(key, &Args::new()));
    }

    /// The account says who is signed in: with storage on the server, sync starts.
    pub fn known(self: &Rc<Self>, me: &Me) {
        if me.store_on_server == Some(true) {
            *self.user.borrow_mut() = Some(me.id.clone());
            self.status.set(Status::NotSynced);
            self.sync();
        } else {
            self.stop();
        }
    }

    /// The person just chose to store their work on the server: merge it with the account's, then tell `done`.
    pub fn enable(self: &Rc<Self>, user: &str, done: Box<dyn FnOnce(Report)>) {
        *self.user.borrow_mut() = Some(user.to_string());
        self.status.set(Status::NotSynced);
        self.told_paused.set(false);
        self.told_large.set(false);
        self.told_photo.set(false);
        self.capped.set(false);
        self.sync_with(Some(done));
    }

    /// Sync stops (signed out, or storage not on the server); what waits to be sent stays marked.
    pub fn stop(&self) {
        self.user.borrow_mut().take();
        self.cancel_timer();
        self.status.set(Status::Off);
        // A request queued behind a run that is going would otherwise wait for a run that no longer starts.
        for done in self.queued.take() {
            done(Report::default());
        }
    }

    /// Storage on the server was turned off (here, or on another device): sync stops and what it knew of the server is
    /// forgotten (the account, the copy, the revisions). The browser's work stays, and so does each record's edit time,
    /// as a record waiting to be sent: if storage is turned on later it competes with the new copy by those times, as
    /// on a device that was away (`SyncDoc::restart`), and an older copy cannot beat a later edit made meanwhile.
    pub fn disable(&self) {
        self.stop();
        if let Some(mut doc) = model::open(&*self.ports.storage) {
            doc.restart();
            doc.user = None;
            model::save(&*self.ports.storage, &doc);
        }
    }

    /// The tab shows again, or the network returned: run at once.
    pub fn refresh(self: &Rc<Self>) {
        if self.user.borrow().is_some() {
            self.sync();
        }
    }

    /// A store marked a record.
    pub fn touch(self: &Rc<Self>) {
        if self.user.borrow().is_none() {
            return;
        }
        if self.status.get_untracked() == Status::Synced {
            self.status.set(Status::NotSynced);
        }
        if self.running.get() {
            self.again.set(true);
        } else {
            self.schedule();
        }
    }

    /// The page is being left (the editors have already written what they hold): send what waits, as a request that
    /// outlives the page, cut to what the browser allows. Nothing is pulled and nothing waits for the answer.
    pub fn leave(self: &Rc<Self>) {
        if self.user.borrow().is_none() || self.capped.get() {
            return;
        }
        self.cancel_timer();
        let Some(doc) = model::open(&*self.ports.storage) else { return };
        let batch = repository::next_batch(&self.sources, &self.ports.storage, doc, None);
        if !batch.is_empty() {
            repository::sending(&self.sources, &*self.ports.storage, &batch);
            self.ports.work.push(batch, true, Box::new(|_| {}));
        }
    }

    pub fn sync(self: &Rc<Self>) {
        self.sync_with(None);
    }

    fn cancel_timer(&self) {
        if let Some(id) = self.timer.take() {
            self.ports.scheduler.cancel(id);
        }
    }

    fn schedule(self: &Rc<Self>) {
        if self.timer.get().is_some() {
            return;
        }
        let last = self.last_end.get();
        let gap = self.ports.storage.now_ms().saturating_sub(last);
        let wait = if last > 0 && gap < MIN_GAP_MS { (MIN_GAP_MS - gap) as u32 } else { DEBOUNCE_MS };
        let me = Rc::downgrade(self);
        let id = self.ports.scheduler.after(
            wait.max(DEBOUNCE_MS),
            Box::new(move || {
                if let Some(vm) = me.upgrade() {
                    vm.timer.set(None);
                    vm.sync();
                }
            }),
        );
        self.timer.set(Some(id));
    }

    fn sync_with(self: &Rc<Self>, done: Option<Box<dyn FnOnce(Report)>>) {
        if let Some(done) = done {
            self.queued.borrow_mut().push(done);
        }
        let Some(user) = self.user.borrow().clone() else {
            self.waiting.borrow_mut().append(&mut self.queued.borrow_mut());
            self.release(Report::default());
            return;
        };
        if self.running.replace(true) {
            self.again.set(true);
            return;
        }
        self.waiting.borrow_mut().append(&mut self.queued.borrow_mut());
        self.cancel_timer();
        // The editors write what they hold, so it is marked before the stores are read.
        hub::flush();
        let storage = self.ports.storage.clone();
        let Some(mut doc) = model::open(&*storage) else {
            self.tell_paused();
            self.end(Report::default(), Status::Paused);
            return;
        };
        // Another account than the document's: nothing of the document is touched until the server has said that the
        // session really is this account's (`Run::pull`), since a tab that still believes in the previous account
        // would otherwise restamp the store under the new account's cookie.
        let switching = doc.user.as_deref() != Some(user.as_str());
        if !switching {
            let claimed = self.prepare(&mut doc, &user);
            self.save_prepared(&doc, &claimed);
        }
        // A document an older build wrote may have stepped over records of a kind that build did not know: everything
        // is pulled once, as after a purged tombstone (pending work stays: a full pull drops only synced ghosts).
        let catch_up = doc.kinds < model::KINDS;
        let (rev, epoch) = if switching {
            (0, None)
        } else if catch_up {
            (0, doc.epoch.clone())
        } else {
            (self.resume(&doc).map_or(doc.rev, |rev| rev.max(doc.rev)), doc.epoch.clone())
        };
        let run = Rc::new(Run {
            vm: self.clone(),
            user,
            switching: Cell::new(switching),
            full: Cell::new(rev == 0),
            pulled: RefCell::new(Vec::new()),
            rev: Cell::new(rev),
            sent: Cell::new(0),
            received: Cell::new(0),
            changes: RefCell::new(Vec::new()),
            epoch: RefCell::new(epoch.clone()),
            paused: Cell::new(false),
            skipped: Cell::new(None),
            newer: Cell::new(false),
            failed_apply: Cell::new(false),
            held: RefCell::new(BTreeSet::new()),
            single: Cell::new(false),
            photos_out: Cell::new(0),
            photo_lost: Cell::new(false),
            answers: RefCell::new(Vec::new()),
            holding: Cell::new(false),
            advance_to: Cell::new(None),
            rounds: Cell::new(0),
        });
        run.pull(WorkAsk::first(rev).with_epoch(epoch));
    }

    /// Readies the document for `user`: another account starts over, the `r<n>` rules get their ids, and the records of
    /// the stores that were never marked are claimed.
    fn prepare(&self, doc: &mut SyncDoc, user: &str) -> Vec<MarkId> {
        let storage = &self.ports.storage;
        if doc.user.as_deref() != Some(user) {
            doc.switch_user(user);
        }
        self.rename_rules(doc);
        let all_usable = Kind::ALL.iter().all(|kind| local::usable(&self.sources, storage, *kind));
        let local = local::ids(&self.sources, storage);
        let unqueued = self.unqueued.borrow();
        let recovered = if unqueued.is_empty() {
            Vec::new()
        } else {
            local.iter().filter(|id| doc.entry(id).is_none()).map(|id| MarkId::Wire(id.clone())).filter(|mark| unqueued.contains(mark)).collect()
        };
        model::claim_unmarked(doc, &local, &cityloom_util_text_model::time::stamp(storage.now_ms()), all_usable);
        recovered
    }

    /// Only the new marks from this scan can clear a failed mark. An older push can still be in flight
    /// when another edit of that record fails to queue.
    fn save_prepared(&self, doc: &SyncDoc, recovered: &[MarkId]) {
        if model::save(&*self.ports.storage, doc) {
            let mut unqueued = self.unqueued.borrow_mut();
            for mark in recovered {
                unqueued.remove(mark);
            }
        }
    }

    /// Gives the `r<n>` rules random ids (once: later there are none). A rule that had been sent under its old id is
    /// removed there; the new ids are claimed as never marked.
    fn rename_rules(&self, doc: &mut SyncDoc) {
        // The root storage: every project's rules are renamed, each in its own document.
        let storage = self.ports.storage.clone();
        for (project, old, new) in self.sources.projects.rename_rules(&storage) {
            let id = Id::new(Kind::Rule, &wire_key(&project, &old));
            let mut unqueued = self.unqueued.borrow_mut();
            if unqueued.remove(&MarkId::Wire(id.clone())) {
                unqueued.insert(MarkId::Wire(Id::new(Kind::Rule, &wire_key(&project, &new))));
            }
            let seen = doc.entry(&id).map_or(0, |e| e.rev);
            if seen > 0 {
                doc.records.insert(
                    id.name(),
                    Entry { edited_at: cityloom_util_text_model::time::stamp(storage.now_ms()), pending: true, deleted: true, rev: seen, blocked: false },
                );
            } else {
                doc.forget(&id);
            }
        }
    }

    fn release(&self, report: Report) {
        for done in self.waiting.take() {
            done(report);
        }
    }

    fn end(self: &Rc<Self>, report: Report, status: Status) {
        self.running.set(false);
        self.last_end.set(self.ports.storage.now_ms());
        self.status.set(if self.user.borrow().is_some() { status } else { Status::Off });
        self.release(report);
        if self.again.replace(false) {
            self.schedule();
        }
    }

    fn tell_paused(&self) {
        if !self.told_paused.replace(true) {
            self.say("sync-paused");
        }
    }

    fn tell_large(&self, kind: &str, limit: &str) {
        if kind == Kind::Photo.as_str() {
            if !self.told_photo.replace(true) {
                self.say("sync-too-large-photo");
            }
        } else if !self.told_large.replace(true) {
            self.say(text::too_large_key(limit));
        }
    }

    /// Asks the store for the waiting photos not read yet. No run waits for it: the other kinds go on, and an answer
    /// that comes later starts another run. A waiting photo that the store does not give and no step names (swept
    /// before it was sent, or its presentation replaced) is forgotten: it could never go.
    fn load_photos(self: &Rc<Self>) {
        let Some(doc) = model::open(&*self.ports.storage) else { return };
        let waiting: BTreeSet<String> = doc
            .records
            .iter()
            .filter(|(_, e)| e.pending && !e.deleted && !e.blocked)
            .filter_map(|(name, _)| Id::from_name(name).filter(|id| id.kind == Kind::Photo).map(|id| id.key))
            .collect();
        self.photos.retain(&waiting);
        let wanted: Vec<String> = waiting.into_iter().filter(|wire| self.photos.read(wire).is_none() && self.asked.borrow_mut().insert(wire.clone())).collect();
        if wanted.is_empty() {
            return;
        }
        let at_once = Rc::new(Cell::new(true));
        let (vm, now, asked) = (self.clone(), at_once.clone(), wanted.clone());
        self.photos.load(
            wanted,
            Box::new(move |missing| {
                for wire in &asked {
                    vm.asked.borrow_mut().remove(wire);
                }
                let forgot = vm.forget_dead(&missing);
                if !now.get() && (forgot || missing.len() < asked.len()) {
                    vm.touch();
                }
            }),
        );
        at_once.set(false);
    }

    /// Drops from the sync document the waiting photos among `missing` that no step names. Says whether it dropped one.
    fn forget_dead(&self, missing: &[String]) -> bool {
        let storage = &self.ports.storage;
        let Some(mut doc) = model::open(&**storage) else { return false };
        let dead: Vec<Id> = missing
            .iter()
            .map(|wire| Id::new(Kind::Photo, wire))
            .filter(|id| doc.entry(id).is_some_and(|e| e.pending && !e.deleted) && !local::named(&self.sources, storage, &id.key))
            .collect();
        for id in &dead {
            doc.forget(id);
        }
        !dead.is_empty() && model::save(&**storage, &doc)
    }

    /// Where this page pulls from after losing a photo (`retry_at_next_page`), where `doc` is still of that copy.
    fn resume(&self, doc: &SyncDoc) -> Option<i64> {
        let resume = self.retry_at_next_page.borrow();
        resume.as_ref().filter(|r| r.user == doc.user && r.epoch == doc.epoch).map(|r| r.rev)
    }

    /// The state a finished run leaves.
    fn status_after(&self, ok: bool, paused: bool, newer: bool) -> Status {
        if self.user.borrow().is_none() {
            return Status::Off;
        }
        let storage = &self.ports.storage;
        if paused || Kind::ALL.into_iter().any(|kind| !local::usable(&self.sources, storage, kind)) {
            self.tell_paused();
            return Status::Paused;
        }
        // Work on the server this build cannot keep is not here, and stays there: the status says so where it is shown
        // (a message in the live region would be replaced by the run's next one).
        // Work still to send comes first: it is what the person can act on.
        let waiting = model::open(&**storage).is_some_and(|doc| doc.has_pending(&|_| true));
        if !ok || waiting || !self.unqueued.borrow().is_empty() {
            Status::NotSynced
        } else if newer {
            Status::Newer
        } else {
            Status::Synced
        }
    }
}

/// What became of a record from the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Applied {
    /// Applied, kept local, or nothing to do.
    Done,
    /// Left alone: its kind is paused or the server could not open it. The revision must not move past it.
    Left,
    /// A store refused it.
    Failed,
    /// A photo asked of the photo store, which answers later (`Run::take_answers`).
    Later,
}

/// What the photo store answered to a run.
enum Answer {
    /// A pulled record was written or removed, or could not be.
    Applied(Id, WorkRecord, bool),
    /// Whether it has a photo removed on the server that the presentation here names (`Run::settle_named`).
    Named { id: Id, rev: i64, tombstone: Option<WorkRecord>, has: bool },
    /// Whether it has a photo whose waiting removal was taken back.
    Withdrawn { id: Id, has: bool },
}

/// One pass: pull everything above the revision seen, merge it, push what waits.
struct Run {
    vm: Rc<SyncVm>,
    /// The account this run syncs for.
    user: String,
    /// The document belongs to another account: it is switched when the first page has shown the session is this one's.
    switching: Cell<bool>,
    /// The pull is from revision 0: what comes is everything the server has, so what it does not list is gone.
    full: Cell<bool>,
    pulled: RefCell<Vec<WorkRecord>>,
    rev: Cell<i64>,
    sent: Cell<usize>,
    received: Cell<usize>,
    changes: RefCell<Vec<Change>>,
    /// The copy of the account's work the pages came from (None until the first page, and after a reset).
    epoch: RefCell<Option<String>>,
    /// A kind was not usable: the status says syncing is paused.
    paused: Cell<bool>,
    /// The lowest revision of a pulled record left alone (a paused kind, a body the server could not open, one this
    /// build cannot keep): the revision stops just before it, so the record is pulled again by the next run instead
    /// of being missed for good, and only from there.
    skipped: Cell<Option<i64>>,
    /// A pulled record was one this build cannot keep (a newer build's): the status says the work is not all here.
    newer: Cell<bool>,
    failed_apply: Cell<bool>,
    /// Places (by `Id::name`) the server superseded with a record that could not be applied: not sent again this run.
    held: RefCell<BTreeSet<String>>,
    /// A batch was refused for its size: the records go one at a time, to find the one that is too big.
    single: Cell<bool>,
    /// Pulled photos the photo store has not answered for.
    photos_out: Cell<usize>,
    /// A pulled photo could not be written or removed: the revision stays below it, so that a pull brings it again.
    photo_lost: Cell<bool>,
    /// What the photo store has answered and the document does not say yet.
    answers: RefCell<Vec<Answer>>,
    /// A copy of the document is being changed: the answers wait for it.
    holding: Cell<bool>,
    /// Where the merge put the revision, taken once the photo store has every photo; None while the merge failed.
    advance_to: Cell<Option<i64>>,
    rounds: Cell<u32>,
}

impl Run {
    fn round(&self) -> bool {
        self.rounds.set(self.rounds.get() + 1);
        self.rounds.get() <= MAX_ROUNDS
    }

    fn pull(self: &Rc<Self>, ask: WorkAsk) {
        if !self.round() {
            return self.finish(false);
        }
        let run = self.clone();
        self.vm.ports.work.pull(
            ask.clone(),
            Box::new(move |answer| match answer {
                Ok(page) if page.user.as_ref().is_some_and(|u| *u != run.user) => {
                    // The cookie is another account's than this page believes in (it was signed in elsewhere): this
                    // page is out of date, and syncs for no one until the session is read again.
                    run.vm.stop();
                    run.finish(false);
                    if let Some(told) = run.vm.account_changed.borrow().as_ref() {
                        told();
                    }
                }
                Ok(page) => {
                    run.pulled.borrow_mut().extend(page.records);
                    *run.epoch.borrow_mut() = Some(page.epoch.clone());
                    if page.more {
                        // The next page goes on from this one's revision and still says where the pull began.
                        run.pull(ask.continued(page.rev).with_epoch(Some(page.epoch)));
                    } else {
                        run.rev.set(page.rev);
                        run.merge();
                    }
                }
                // The server purged a tombstone this device never saw (or its counter was reset): take everything.
                Err(WorkError::Resync) if ask.start != 0 => {
                    run.pulled.borrow_mut().clear();
                    run.full.set(true);
                    run.pull(WorkAsk::first(0).with_epoch(ask.epoch));
                }
                // Storage was turned off and on again while this device was away: merge as when storage is turned on.
                Err(WorkError::Reset) => run.reset(),
                Err(e) => run.fail(e),
            }),
        );
    }

    /// The account's server copy was turned off and on again while this device was away: its revisions mean nothing to
    /// the new copy. Merge as when storage is turned on: every record this device holds competes again with its own
    /// time (`SyncDoc::restart`), the new copy is pulled whole, and nothing is removed locally (the ghost removal is
    /// for a purged tombstone only).
    fn reset(self: &Rc<Self>) {
        let storage = self.vm.ports.storage.clone();
        let Some(mut doc) = model::open(&*storage) else {
            self.paused.set(true);
            return self.finish(false);
        };
        doc.restart();
        model::save(&*storage, &doc);
        self.pulled.borrow_mut().clear();
        self.full.set(false);
        *self.epoch.borrow_mut() = None;
        self.rev.set(0);
        self.pull(WorkAsk::first(0));
    }

    /// Notes a pulled record of revision `rev` left alone.
    fn skip(&self, rev: i64) {
        self.skipped.set(Some(self.skipped.get().map_or(rev, |low| low.min(rev))));
    }

    /// A record made against a network from before the cutoff: a stamped copy here replaces it, else any copy here goes.
    fn apply_stale(&self, doc: &mut SyncDoc, id: Id, remote: &WorkRecord) -> Applied {
        let storage = &self.vm.ports.storage;
        let stamped = local::read(&self.vm.sources, storage, &id).is_some();
        if !stamped && !local::remove(&self.vm.sources, storage, &id) {
            return Applied::Failed;
        }
        let entry =
            Entry { edited_at: cityloom_util_text_model::time::stamp(storage.now_ms()), pending: true, deleted: !stamped, rev: remote.rev, blocked: false };
        doc.records.insert(id.name(), entry);
        doc.set_base(&id, None);
        Applied::Done
    }

    /// Applies a record from the server to the stores and the document.
    fn apply(self: &Rc<Self>, doc: &mut SyncDoc, remote: &WorkRecord) -> Applied {
        let Some(id) = Id::of_record(remote) else { return Applied::Done };
        let storage = &self.vm.ports.storage;
        if !local::usable(&self.vm.sources, storage, id.kind) {
            self.paused.set(true);
            self.skip(remote.rev);
            return Applied::Left;
        }
        // A live record with no body the server did not explain is no record to apply: it is left alone as a corrupt one.
        if !remote.deleted && remote.body.is_none() && remote.error.is_none() {
            self.skip(remote.rev);
            return Applied::Left;
        }
        // A live record this build cannot keep (`local::keeps`: a photo, a newer build's presentation or profile) is left
        // alone the same way: not adopted, so it is pulled again after an update, and not a failure, which would stop
        // every run before its push.
        if !remote.deleted && remote.body.as_ref().is_some_and(|body| !local::keeps(&self.vm.sources, &id, body)) {
            self.skip(remote.rev);
            self.newer.set(true);
            return Applied::Left;
        }
        if id.kind == Kind::Photo {
            return self.apply_photo(doc, id, remote);
        }
        // A stale street or junction (made against a network from before the cutoff, `local::stale`) is no record
        // to keep. A stamped copy here (`local::read` gives no stale one), waiting or synced, stays and goes up again on
        // top of the server's revision, replacing the stale record there; otherwise any stale copy here goes and the
        // removal goes up. The entry is written on the document the caller saves (a mark would be overwritten by it).
        if !remote.deleted && remote.body.as_ref().is_some_and(|body| local::stale(&self.vm.sources, id.kind, body)) {
            return self.apply_stale(doc, id, remote);
        }
        let i18n = &self.vm.i18n;
        // what a merge names is a scenario's name, which holds no length: any units do
        let say = |said: &Said| say_now(i18n, Units::Metres, said);
        let Some(outcome) = repository::merge(&self.vm.sources, storage, doc, &id, remote, &say) else {
            return Applied::Failed;
        };
        match outcome {
            Outcome::Skipped => {
                self.skip(remote.rev);
                Applied::Left
            }
            Outcome::Unchanged => Applied::Done,
            Outcome::Changed(origin) => {
                if id.kind == Kind::Project && remote.deleted {
                    self.vm.photos.forget_project(&id.key);
                }
                if id.kind.is_place() {
                    self.received.set(self.received.get() + 1);
                }
                self.changes.borrow_mut().push(Change { id: id.clone(), origin });
                Applied::Done
            }
        }
    }

    /// Asks the photo store whether it has `id`; the answer is written into the document by `take_answers`.
    fn ask_photo(self: &Rc<Self>, id: Id, answer: impl FnOnce(Id, bool) -> Answer + 'static) {
        self.photos_out.set(self.photos_out.get() + 1);
        let (run, asked) = (self.clone(), id.clone());
        self.vm.photos.has(&id.key, Box::new(move |has| run.answered(answer(asked, has))));
    }

    /// One answer of the photo store, which may come after the merge.
    fn answered(self: &Rc<Self>, answer: Answer) {
        self.photos_out.set(self.photos_out.get() - 1);
        self.answers.borrow_mut().push(answer);
        self.answered_later();
    }

    /// Asks the photo store to take a pulled photo, or to remove it. The entry says so only once it has
    /// (`take_answers`): until then the device's record is unchanged and the revision stays below it.
    fn apply_photo(self: &Rc<Self>, doc: &mut SyncDoc, id: Id, remote: &WorkRecord) -> Applied {
        if remote.error.is_some() {
            self.skip(remote.rev);
            return Applied::Left;
        }
        let entry = doc.entry(&id);
        // Taken already: it comes again where the revision was held back.
        if entry.is_some_and(|e| !e.pending && e.rev == remote.rev && e.deleted == remote.deleted) {
            return Applied::Done;
        }
        // A photo never changes under its id, so a copy waiting here loses nothing to the server's; only a removal, on
        // either side, competes by time.
        if entry.is_some_and(|e| e.pending && (e.deleted || remote.deleted) && e.edited_at > remote.edited_at) {
            model::kept_local(doc, &id, remote.rev);
            return Applied::Done;
        }
        // A removal made without knowing of a change here that still names the photo.
        if remote.deleted && local::named(&self.vm.sources, &self.vm.ports.storage, &id.key) {
            let (rev, tombstone) = (remote.rev, Some(remote.clone()));
            self.ask_photo(id, move |id, has| Answer::Named { id, rev, tombstone, has });
            return Applied::Later;
        }
        self.photos_out.set(self.photos_out.get() + 1);
        let (run, answered, record) = (self.clone(), id.clone(), remote.clone());
        let done = Box::new(move |done| run.answered(Answer::Applied(answered, record, done)));
        match &remote.body {
            Some(body) if !remote.deleted => self.vm.photos.write(&self.vm.ports.storage, &id, body, done),
            _ => self.vm.photos.remove(&id, done),
        }
        Applied::Later
    }

    /// Writes into `doc` what the photo store has answered.
    fn take_answers(&self, doc: &mut SyncDoc) {
        for answer in self.answers.take() {
            match answer {
                Answer::Applied(id, remote, true) => self.adopt_photo(doc, id, &remote),
                Answer::Applied(..) => self.photo_lost.set(true),
                Answer::Named { id, rev, tombstone, has } => self.settle_named(doc, id, rev, tombstone, has),
                Answer::Withdrawn { id, has } => self.settle_withdrawn(doc, &id, has),
            }
        }
    }

    /// Takes back the waiting removal of a photo the presentation here names, now that the store has said whether it
    /// has the bytes. Without them there is nothing to keep: the entry is forgotten and, where the server may have the
    /// photo, everything is pulled again, since it may be far below the revision.
    fn settle_withdrawn(&self, doc: &mut SyncDoc, id: &Id, has: bool) {
        self.held.borrow_mut().remove(&id.name());
        // Removed again, or sent, since it was asked: that stands.
        if !doc.removal_waits(id) || !local::named(&self.vm.sources, &self.vm.ports.storage, &id.key) {
            return;
        }
        if has {
            doc.withdraw_removal(id);
        } else {
            let seen = doc.entry(id).map_or(0, |e| e.rev);
            doc.forget(id);
            if seen > 0 {
                doc.rev = 0;
                self.photo_lost.set(true);
            }
        }
        // It may be too late for this run's push, or for its status.
        self.vm.touch();
    }

    /// The photo store has written or removed what `remote` says.
    fn adopt_photo(&self, doc: &mut SyncDoc, id: Id, remote: &WorkRecord) {
        // Removed here while the store was being written: a removal still waiting stands, and goes up; an entry already
        // past this record (the removal was sent) is not taken back to it.
        if doc.entry(&id).is_some_and(|e| e.rev > remote.rev || (e.pending && e.deleted && e.edited_at > remote.edited_at)) {
            return;
        }
        model::adopted(doc, &id, remote);
        self.changes.borrow_mut().push(Change { id, origin: Origin::Remote });
    }

    /// A removal from the server (`tombstone`; none where a full pull no longer listed it) of a photo the presentation
    /// named. With the bytes here (`has`) the photo stays and goes up again over the removal; without them there is
    /// nothing to send, and the removal is taken.
    fn settle_named(&self, doc: &mut SyncDoc, id: Id, rev: i64, tombstone: Option<WorkRecord>, has: bool) {
        let storage = &self.vm.ports.storage;
        // Removed here since it was asked: that removal stands and goes up.
        if doc.entry(&id).is_some_and(|e| e.pending && e.deleted) && !local::named(&self.vm.sources, storage, &id.key) {
            return;
        }
        if has && local::named(&self.vm.sources, storage, &id.key) {
            let entry = Entry { edited_at: cityloom_util_text_model::time::stamp(storage.now_ms()), pending: true, deleted: false, rev, blocked: false };
            doc.records.insert(id.name(), entry);
            // It may be too late for this run's push.
            self.vm.touch();
            return;
        }
        if has {
            self.vm.photos.remove(&id, Box::new(|_| {}));
        }
        match tombstone {
            Some(remote) => model::adopted(doc, &id, &remote),
            None => doc.forget(&id),
        }
        self.changes.borrow_mut().push(Change { id, origin: Origin::Remote });
    }

    /// Moves the revision on to what was pulled, once nothing of it is left behind. A photo the store did not take holds
    /// the saved revision back for the rest of this page (`SyncVm::retry_at_next_page`), unless a full pull got every
    /// photo after all.
    fn advance(&self, doc: &mut SyncDoc) {
        let lost_before = !self.full.get() && self.vm.resume(doc).is_some();
        let settled = self.photos_out.get() == 0;
        if settled && !self.photo_lost.get() && !lost_before {
            if let Some(rev) = self.advance_to.get() {
                doc.rev = rev;
                self.vm.retry_at_next_page.take();
            }
            return;
        }
        if self.full.get() {
            // Everything was pulled, so a photo still to be had may be below the old revision: pull everything again.
            doc.rev = 0;
        }
        if let Some(rev) = self.advance_to.get().filter(|_| settled) {
            *self.vm.retry_at_next_page.borrow_mut() = Some(Resume { user: doc.user.clone(), epoch: doc.epoch.clone(), rev });
        }
    }

    /// The photo store answered after the merge: the stored document takes it, unless it is now another account's or
    /// another copy's.
    fn answered_later(&self) {
        if self.holding.get() {
            return;
        }
        let storage = self.vm.ports.storage.clone();
        let Some(mut doc) = model::open(&*storage) else { return };
        if doc.user.as_deref() != Some(self.user.as_str()) || doc.epoch != *self.epoch.borrow() {
            return;
        }
        let before = self.changes.borrow().len();
        self.take_answers(&mut doc);
        // A later run may have read further already.
        let seen = doc.rev;
        self.advance(&mut doc);
        doc.rev = doc.rev.max(seen);
        model::save(&*storage, &doc);
        hub::publish(&self.changes.borrow()[before..]);
    }

    /// After a full pull: what this device holds as synced that the server did not list goes.
    fn drop_unlisted(self: &Rc<Self>, doc: &mut SyncDoc, listed: &BTreeSet<String>) {
        let storage = self.vm.ports.storage.clone();
        // The server listed everything it has: a place this device holds as synced that is not among them is gone.
        let ghosts: Vec<Id> = doc
            .records
            .iter()
            .filter(|(name, e)| !e.pending && !e.deleted && e.rev > 0 && !listed.contains(*name))
            .filter_map(|(name, _)| Id::from_name(name))
            .filter(|id| id.kind != Kind::Area && local::usable(&self.vm.sources, &storage, id.kind))
            .collect();
        for id in ghosts {
            if id.kind == Kind::Photo && local::named(&self.vm.sources, &storage, &id.key) {
                // A removal (a full pull lists no tombstone) of a photo the presentation kept here still names.
                let rev = doc.entry(&id).map_or(0, |e| e.rev);
                self.ask_photo(id, move |id, has| Answer::Named { id, rev, tombstone: None, has });
                continue;
            }
            if id.kind == Kind::Photo {
                // Whether the store has it is not known yet: removing what is not there does nothing. One it cannot
                // remove is left with no entry, and the panel's sweep takes it.
                self.vm.photos.remove(&id, Box::new(|_| {}));
                self.changes.borrow_mut().push(Change { id: id.clone(), origin: Origin::Remote });
                doc.forget(&id);
                continue;
            }
            let here = local::read(&self.vm.sources, &storage, &id).is_some();
            if here && !local::remove(&self.vm.sources, &storage, &id) {
                self.failed_apply.set(true);
                continue;
            }
            if here {
                if id.kind == Kind::Project {
                    self.vm.photos.forget_project(&id.key);
                }
                if id.kind.is_place() {
                    self.received.set(self.received.get() + 1);
                }
                self.changes.borrow_mut().push(Change { id: id.clone(), origin: Origin::Remote });
            }
            doc.forget(&id);
        }
    }

    fn merge(self: &Rc<Self>) {
        let storage = self.vm.ports.storage.clone();
        // Read again: another tab may have written since the run began.
        let Some(mut doc) = model::open(&*storage) else {
            self.paused.set(true);
            return self.finish(false);
        };
        let recovered = if self.switching.replace(false) { self.vm.prepare(&mut doc, &self.user) } else { Vec::new() };
        let mut pulled = self.pulled.take();
        // Photos last: what is asked of a photo's removal is what the presentation says once the whole pull is applied,
        // and one edited after the removal has a later revision than its tombstone.
        pulled.sort_by_key(|r| r.kind == Kind::Photo.as_str());
        self.holding.set(true);
        let mut listed = BTreeSet::new();
        for remote in &pulled {
            if let Some(id) = Id::of_record(remote) {
                listed.insert(id.name());
            }
            if self.apply(&mut doc, remote) == Applied::Failed {
                self.failed_apply.set(true);
            }
        }
        if self.full.get() {
            self.drop_unlisted(&mut doc, &listed);
        }
        if self.failed_apply.get() {
            // The revision stays where it was, so the page is pulled again; nothing is sent over what could not be kept.
            self.take_answers(&mut doc);
            self.advance(&mut doc);
            self.holding.set(false);
            self.vm.save_prepared(&doc, &recovered);
            hub::publish(&self.changes.borrow());
            return self.finish(false);
        }
        doc.epoch = self.epoch.borrow().clone();
        // A run that skipped a record stops the revision just before it: the next run pulls it again, and only from
        // there (a revision older than the run's start is never reached: every record pulled is past it).
        self.advance_to.set(Some(self.skipped.get().map_or(self.rev.get(), |low| self.rev.get().min(low - 1))));
        if self.full.get() {
            // Everything the server holds was pulled, and what was left alone will be pulled again: no kind is stepped
            // over any more.
            doc.kinds = model::KINDS;
        }
        self.take_answers(&mut doc);
        self.advance(&mut doc);
        self.holding.set(false);
        self.vm.save_prepared(&doc, &recovered);
        hub::publish(&self.changes.borrow());
        self.push();
    }

    /// A removal of a photo the presentation here still names is never sent, however the two came to disagree (the
    /// server's presentation stood, or this device's was edited before the removal went): it is held back while the
    /// store is asked whether it has the bytes (`settle_withdrawn`). The document keeps the removal as it was until
    /// the answer, so a page closed meanwhile asks again.
    fn withhold_named_removals(self: &Rc<Self>) {
        let storage = self.vm.ports.storage.clone();
        let Some(doc) = model::open(&*storage) else { return };
        let named: Vec<Id> = doc
            .records
            .keys()
            .filter_map(|name| Id::from_name(name))
            .filter(|id| {
                id.kind == Kind::Photo && !self.held.borrow().contains(&id.name()) && doc.removal_waits(id) && local::named(&self.vm.sources, &storage, &id.key)
            })
            .collect();
        for id in named {
            self.held.borrow_mut().insert(id.name());
            self.ask_photo(id, |id, has| Answer::Withdrawn { id, has });
        }
    }

    fn push(self: &Rc<Self>) {
        if !self.round() {
            return self.finish(false);
        }
        self.withhold_named_removals();
        self.vm.load_photos();
        let storage = self.vm.ports.storage.clone();
        let Some(doc) = model::open(&*storage) else {
            self.paused.set(true);
            return self.finish(false);
        };
        // The places the server superseded with a record that could not be applied are left out of this run.
        let mut sendable = doc;
        for name in self.held.borrow().iter() {
            if let Some(e) = sendable.records.get_mut(name) {
                e.pending = false;
            }
        }
        let mut batch = repository::next_batch(&self.vm.sources, &storage, sendable, Some(&self.vm.photos));
        if self.single.get() {
            batch.truncate(1);
        }
        if batch.is_empty() {
            return self.finish(!self.failed_apply.get());
        }
        if self.vm.capped.get() {
            // The account is full: what waits stays marked on this device.
            return self.finish(false);
        }
        repository::sending(&self.vm.sources, &*storage, &batch);
        let sent = batch.clone();
        let run = self.clone();
        self.vm.ports.work.push(
            batch,
            false,
            Box::new(move |answer| match answer {
                Ok(pushed) => {
                    run.absorb(&sent, pushed);
                    run.push();
                }
                // The account is full (records or bytes): no record is at fault, so none is blocked. Nothing more is
                // pushed on this page; it is said once.
                // A photo goes alone, so one refused for the account's limits is the one blocked: the other work goes on.
                Err(WorkError::TooLarge(limit)) if (limit == "records" || limit == "bytes") && sent[0].kind != Kind::Photo.as_str() => {
                    run.vm.capped.set(true);
                    run.vm.tell_large(&sent[0].kind, &limit);
                    run.finish(false);
                }
                // Too big for the server: the batch goes again one record at a time, to find the one that is.
                Err(WorkError::TooLarge(_)) if sent.len() > 1 => {
                    run.single.set(true);
                    run.push();
                }
                // A record refused on its own stays on this device: it is left out of what follows and said once.
                Err(WorkError::TooLarge(limit)) => {
                    run.block(&sent[0], &limit);
                    run.push();
                }
                Err(e) => run.fail(e),
            }),
        );
    }

    /// The server refused this record for its size on its own: it is blocked (`model::block`), which keeps it on this
    /// device and out of later batches until the person edits the place again, and the limit is said once.
    fn block(&self, put: &WorkPut, limit: &str) {
        let storage = self.vm.ports.storage.clone();
        if let Some(mut doc) = model::open(&*storage) {
            model::block(&mut doc, put);
            model::save(&*storage, &doc);
        }
        self.vm.tell_large(&put.kind, limit);
    }

    /// What the server said of a batch: the records it took stop waiting; for each it did not take, the server's
    /// record (a later edit) replaces the device's.
    fn absorb(self: &Rc<Self>, sent: &[WorkPut], pushed: WorkPushed) {
        let storage = self.vm.ports.storage.clone();
        let Some(mut doc) = model::open(&*storage) else { return };
        let before = self.changes.borrow().len();
        self.holding.set(true);
        for result in pushed.results {
            let Some(put) = sent.iter().find(|p| p.kind == result.kind && p.key == result.key) else { continue };
            let Some(kind) = Kind::parse(&put.kind) else { continue };
            match result.status {
                WorkStatus::Accepted => {
                    repository::accepted(&self.vm.sources, &mut doc, put, result.rev);
                    // The server has a photo's removal: only now do its bytes go from this device.
                    let id = Id { kind, key: put.key.clone() };
                    if kind == Kind::Photo && put.deleted && doc.entry(&id).is_some_and(|e| e.deleted && !e.pending) {
                        self.vm.photos.remove(&id, Box::new(|_| {}));
                    }
                    if kind.is_place() {
                        self.sent.set(self.sent.get() + 1);
                    }
                    // The batch that was too big is behind: the rest goes together again.
                    self.single.set(false);
                }
                WorkStatus::Superseded => {
                    let Some(remote) = result.record else { continue };
                    let id = Id { kind, key: put.key.clone() };
                    // The server could not open the record it has, so there is nothing to merge with: a later edit
                    // here goes up again on top of it, and takes its place.
                    if remote.error.is_some() && doc.entry(&id).is_some_and(|e| e.pending && e.edited_at > remote.edited_at) {
                        model::kept_local(&mut doc, &id, remote.rev);
                        continue;
                    }
                    match self.apply(&mut doc, &remote) {
                        Applied::Done => {}
                        // The server's later record cannot be had here, or a photo's not yet: the record stays marked,
                        // but it is not sent again in this run (the server would say the same, and the run would
                        // never end).
                        applied => {
                            self.held.borrow_mut().insert(Id { kind, key: put.key.clone() }.name());
                            if applied == Applied::Failed {
                                self.failed_apply.set(true);
                            }
                        }
                    }
                }
            }
        }
        self.take_answers(&mut doc);
        self.holding.set(false);
        model::save(&*storage, &doc);
        // What the server's later edits changed here: open editors reload and say the person's change lost.
        hub::publish(&self.changes.borrow()[before..]);
    }

    fn fail(self: &Rc<Self>, error: WorkError) {
        match error {
            WorkError::SignedOut => {
                self.vm.stop();
                self.finish(false);
            }
            WorkError::StorageOff => {
                self.vm.disable();
                self.finish(false);
            }
            // A 413 is `push`'s own business, and a pull is not told `Resync` or `Reset` twice: they end the run here.
            WorkError::TooLarge(_) | WorkError::Resync | WorkError::Reset | WorkError::Unavailable | WorkError::Refused => self.finish(false),
        }
    }

    fn finish(self: &Rc<Self>, ok: bool) {
        let report = Report { ok, sent: self.sent.get(), received: self.received.get() };
        let status = self.vm.status_after(ok, self.paused.get(), self.newer.get());
        self.vm.end(report, status);
    }
}
