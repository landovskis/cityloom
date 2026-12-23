//! Whether the presentation can run offline, and what makes it so: the map's panel and the present page's title step
//! each hold one. It asks the offline worker (the `Offline` port) what is kept and compares it with what the
//! presentation needs (`offline.rs`), which is known only once the tile index of the project's area has been read.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use leptos::prelude::*;

use crate::city::store::CityStore;
use crate::place::area::{Area, tiles_of};
use crate::place::tiles::{Index, index_url};
use crate::presentation::offline::{Readiness, files_to_keep, readiness};
use crate::presentation::text::readiness_text;
use crate::shared::i18n::{Args, I18n};
use crate::shared::ports::{KeepFailure, Ports};

#[derive(Clone, PartialEq)]
struct State {
    readiness: Readiness,
    making: bool,
    failed: Option<KeepFailure>,
}

/// How long a keep waits before the line stops saying the presentation is being made ready and says what is kept: a
/// request can hang, and another tab's keep holds the lock this one waits for. That is no failure, and the keep still
/// counts when it answers. A minute, because a keep downloads the page's code and the area's tiles, which takes tens
/// of seconds on a slow connection.
const ANSWER_MS: u32 = 60_000;

/// The files the presentation needs, or none where the tile index could not be had.
type Wanted = Box<dyn FnOnce(&OfflineVm, Option<Vec<String>>)>;

pub struct OfflineVm {
    ports: Ports,
    i18n: Rc<I18n>,
    /// The build of this page; empty where the page names none, which has no worker.
    build: String,
    /// The project's area, whose tiles are kept.
    area: Area,
    state: ArcRwSignal<State>,
    /// Counts what was asked, so that a late answer to an older question is let go.
    asked: Cell<u32>,
    /// Counts the keeps begun, apart from `asked`: one given up on still counts when it answers, until another begins.
    tries: Cell<u32>,
    /// Whether a keep was started without a press: one a page load, or a keep that fails would be tried at every check.
    rekept: Cell<bool>,
    /// The wait of the keep under way.
    timer: Cell<Option<u32>>,
    me: Weak<OfflineVm>,
}

impl OfflineVm {
    /// Over the project `ports.storage` keeps, in the words of `i18n`.
    pub fn new(ports: Ports, i18n: Rc<I18n>) -> Rc<OfflineVm> {
        let area = CityStore::current(ports.storage.clone()).area().clone();
        let build = ports.page.build();
        // a page that names no build has no worker
        let readiness = match !build.is_empty() && ports.offline.available() {
            true => Readiness::Checking,
            false => Readiness::Unavailable,
        };
        Rc::new_cyclic(|me| OfflineVm {
            ports,
            i18n,
            build,
            area,
            state: ArcRwSignal::new(State { readiness, making: false, failed: None }),
            asked: Cell::default(),
            tries: Cell::default(),
            rekept: Cell::default(),
            timer: Cell::default(),
            me: me.clone(),
        })
    }

    /// Registers this build's worker.
    pub fn register(&self) {
        if !self.build.is_empty() {
            self.ports.offline.register(&self.build);
        }
    }

    /// Asks what is kept. Where an older build's files are kept and they held this presentation's tiles, it was ready:
    /// this build's files are kept in their place without a press.
    pub fn check(&self) {
        self.look(true);
    }

    /// `check`; without `rekeep` an older build's files are only said to be out of date.
    fn look(&self, rekeep: bool) {
        if self.unavailable() || self.state.get_untracked().making {
            return;
        }
        let (ask, me) = (self.next_ask(), self.me.clone());
        self.ports.offline.status(Box::new(move |kept| {
            let Some(vm) = me.upgrade().filter(|vm| vm.asked.get() == ask) else { return };
            if kept.is_empty() {
                vm.set_readiness(Readiness::NotReady);
                return;
            }
            vm.wanted(Box::new(move |vm, wanted| {
                if vm.asked.get() != ask {
                    return;
                }
                let readiness = wanted.map_or(Readiness::NotReady, |wanted| readiness(&vm.build, &kept, &wanted));
                let out_of_date = readiness == Readiness::OutOfDate;
                vm.set_readiness(readiness);
                if rekeep && out_of_date && vm.ports.offline.online() && !vm.rekept.replace(true) {
                    vm.make(false);
                }
            }));
        }));
    }

    /// Keeps what the presentation needs. Called from a press.
    pub fn make_ready(&self) {
        self.make(true);
    }

    /// `pressed`: the person asked, and is told how it goes, a failure with it.
    fn make(&self, pressed: bool) {
        if self.unavailable() || self.state.get_untracked().making {
            return;
        }
        // a check still out answers for before this
        self.next_ask();
        self.state.update(|s| (s.making, s.failed) = (true, None));
        if pressed {
            self.announce("presentation-offline-making");
        }
        let this = self.tries.get().wrapping_add(1);
        self.tries.set(this);
        self.stop_waiting();
        let me = self.me.clone();
        self.timer.set(Some(self.ports.scheduler.after(
            ANSWER_MS,
            Box::new(move || {
                if let Some(vm) = me.upgrade() {
                    vm.give_up();
                }
            }),
        )));
        self.wanted(Box::new(move |vm, wanted| {
            // an index that arrives after the try was given up starts no keep
            if vm.tries.get() != this || !vm.state.get_untracked().making {
                return;
            }
            let Some(wanted) = wanted else {
                vm.fail(pressed.then_some(KeepFailure::Other));
                return;
            };
            let me = vm.me.clone();
            vm.ports.offline.keep(
                &vm.build,
                wanted.clone(),
                Box::new(move |kept| {
                    let Some(vm) = me.upgrade().filter(|vm| vm.tries.get() == this) else { return };
                    match kept {
                        Ok(_) => vm.confirm(this, wanted, pressed),
                        Err(why) => vm.fail(pressed.then_some(why)),
                    }
                }),
            );
        }));
    }

    /// The files were kept: ready is what the worker then says it holds.
    fn confirm(&self, this: u32, wanted: Vec<String>, pressed: bool) {
        let me = self.me.clone();
        self.ports.offline.status(Box::new(move |kept| {
            let Some(vm) = me.upgrade().filter(|vm| vm.tries.get() == this) else { return };
            vm.stop_waiting();
            // a check still out answers for before this
            vm.next_ask();
            let readiness = readiness(&vm.build, &kept, &wanted);
            let ready = matches!(readiness, Readiness::Ready { .. });
            vm.state.set(State { readiness, making: false, failed: (!ready && pressed).then_some(KeepFailure::Other) });
            if ready && pressed {
                vm.ports.announcer.say(&vm.status_text_now());
            }
        }));
    }

    /// Nothing answered in `ANSWER_MS`: stop saying it is being made, and ask what is kept.
    fn give_up(&self) {
        self.fail(None);
        self.look(false);
    }

    fn stop_waiting(&self) {
        if let Some(timer) = self.timer.take() {
            self.ports.scheduler.cancel(timer);
        }
    }

    /// The try is over. A failure to be said is shown in a notice that announces itself.
    fn fail(&self, why: Option<KeepFailure>) {
        self.stop_waiting();
        self.state.update(|s| {
            (s.making, s.failed) = (false, why);
            // the press superseded the check that had not answered
            if s.readiness == Readiness::Checking {
                s.readiness = Readiness::NotReady;
            }
        });
    }

    /// Reads the tile index of the area's folder, and gives the files wanted.
    fn wanted(&self, done: Wanted) {
        let dir = tiles_of(&self.area);
        let me = self.me.clone();
        self.ports.fetcher.fetch(
            &index_url(dir),
            None,
            Box::new(move |fetched| {
                let Some(vm) = me.upgrade() else { return };
                let index = fetched.ok().and_then(|bytes| Index::parse(&bytes, dir).ok());
                let wanted = index.map(|index| files_to_keep(&vm.build, dir, &index.tiles_touching(vm.area.bounds()), &[]));
                done(&vm, wanted);
            }),
        );
    }

    fn next_ask(&self) -> u32 {
        let ask = self.asked.get().wrapping_add(1);
        self.asked.set(ask);
        ask
    }

    fn set_readiness(&self, readiness: Readiness) {
        // a failure said earlier no longer holds once everything is kept
        self.state.update(|s| {
            if matches!(readiness, Readiness::Ready { .. }) {
                s.failed = None;
            }
            s.readiness = readiness;
        });
    }

    fn announce(&self, key: &'static str) {
        self.ports.announcer.say(&self.i18n.tr_now(key, &Args::new()));
    }

    fn status_text_now(&self) -> String {
        readiness_text(&self.i18n, &self.state.get_untracked().readiness)
    }

    /// Tracked.
    pub fn readiness(&self) -> Readiness {
        self.state.get().readiness
    }

    /// Whether the files are being kept; tracked.
    pub fn making(&self) -> bool {
        self.state.get().making
    }

    /// Whether this browser keeps nothing for this page.
    fn unavailable(&self) -> bool {
        self.state.get_untracked().readiness == Readiness::Unavailable
    }

    /// Why the last try did not keep everything, if it did not; tracked.
    pub fn failure(&self) -> Option<KeepFailure> {
        self.state.get().failed
    }

    /// Tracked.
    pub fn failed(&self) -> bool {
        self.failure().is_some()
    }

    /// The words for why the last try failed; tracked.
    pub fn failure_text(&self) -> String {
        self.word(match self.failure() {
            Some(KeepFailure::Quota) => "presentation-offline-quota",
            Some(KeepFailure::Unavailable) => "presentation-offline-unavailable",
            _ => "presentation-offline-failed",
        })
    }

    /// How it stands, in words: that it is being made ready, else what is kept; tracked.
    pub fn status_text(&self) -> String {
        if self.making() { self.word("presentation-offline-making") } else { readiness_text(&self.i18n, &self.readiness()) }
    }

    /// The words of `key`, for a view.
    pub fn word(&self, key: &'static str) -> String {
        self.i18n.tr(key, &Args::new())
    }
}
