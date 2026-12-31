//! The share page's two view-models (#221). `ShareVm` makes, lists, copies and deletes the share links of the project
//! the page is opened in (`share.html?project=<id>`, the project's ports). `OpenVm` opens the link the page's address
//! carries (`share.html#<token>`, the root ports): it fetches the share with no account, checks it whole, keeps it as a
//! copy (`project::copies`, never synced) and goes to its map or its presentation, read-only. The views bind to these and decide nothing.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use leptos::prelude::*;

use crate::project::copies;
use crate::project::model::Document;
use cityloom_util_ports_model::ports::{Photo, PhotoStore, Storage, put_photos, remove_photo_keys};
use cityloom_util_ports_model::project_id::{FIRST, photo_key, split_photo_key};

use crate::share::model::{self, ShareError, valid_token};
use crate::share::store::{Made, ShareStore};
use crate::share::text::{date_text, expiry_text};
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::{say, say_now};
use cityloom_util_text_model::time::stamp;
use cityloom_util_text_model::units::Units;

/// What the page is opened in, which this slice does not look up itself (the composition root does).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub project_name: String,
    /// The project's area, as its record names it (`Area::to_query`).
    pub project_area: String,
    /// The build's version, written into each share.
    pub app_version: String,
}

/// Whether someone is signed in, as far as the page knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Account {
    Unknown,
    SignedOut,
    SignedIn,
    /// The server could not say (down, no network): a link may be asked for, and the server's answer is said.
    Unchecked,
}

/// What the last command did, as data: the words follow a language switch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Created { expires_at: String, photos_left_out: usize },
    Deleted,
    Failed(ShareError),
}

/// A link made here, as the page shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkRow {
    pub token: String,
    /// The whole link, to copy and give.
    pub link: String,
    /// "Works until April 15, 2027" or "Expired on …".
    pub expiry: String,
    pub expired: bool,
    /// The names of the row's field and buttons, each by the link's expiry, so that rows can be told apart by ear.
    pub field_name: String,
    pub copy_name: String,
    pub delete_name: String,
    /// The link straight into the presentation, where the share carries one and still works.
    pub presentation: Option<PresentationRow>,
}

/// The second link of a row, which opens the share's presentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresentationRow {
    pub link: String,
    pub field_name: String,
    pub copy_name: String,
}

/// Where focus should go after a command. The view moves it when `focus_request` changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Focus {
    None,
    /// The field holding the link just made.
    Link(String),
    /// The button that makes a link (after one was deleted).
    Create,
    /// The safe answer of the question asked before deleting a link.
    DeleteSafe,
    /// The Delete button of the row of a link (the question was cancelled).
    DeleteButton(String),
}

pub struct ShareVm {
    ports: Ports,
    i18n: Rc<I18n>,
    context: Context,
    /// What a project keeps beside its design, which a share carries.
    document: Document,
    store: ShareStore,
    account: ArcRwSignal<Account>,
    busy: ArcRwSignal<bool>,
    outcome: ArcRwSignal<Option<Outcome>>,
    version: ArcRwSignal<u32>,
    focus: ArcRwSignal<(u32, Focus)>,
    /// The link the question before deleting is about, while it is asked.
    deleting: ArcRwSignal<Option<String>>,
}

impl ShareVm {
    /// The sharing of the project whose storage `ports` has.
    pub fn new(ports: Ports, i18n: Rc<I18n>, context: Context, document: Document) -> Rc<ShareVm> {
        Rc::new(ShareVm {
            store: ShareStore::new(ports.storage.clone()),
            ports,
            i18n,
            context,
            document,
            account: ArcRwSignal::new(Account::Unknown),
            busy: ArcRwSignal::new(false),
            outcome: ArcRwSignal::new(None),
            version: ArcRwSignal::new(0),
            focus: ArcRwSignal::new((0, Focus::None)),
            deleting: ArcRwSignal::new(None),
        })
    }

    /// The message `key`, for a view (tracked).
    pub fn word(&self, key: &str) -> String {
        self.i18n.tr(key, &Args::new())
    }

    /// The page's heading, naming the project (tracked).
    pub fn heading(&self) -> String {
        self.i18n.tr("share-heading", &Args::new().str("project", self.context.project_name.clone()))
    }

    /// What a share holds and who can see it (tracked).
    pub fn retention(&self) -> String {
        self.i18n.tr("share-retention", &Args::new().num("days", model::RETENTION_DAYS))
    }

    /// The address of the project's map, which the page leads back to: read-only where this page is.
    pub fn back_href(&self) -> String {
        cityloom_util_ports_model::project_id::link_for("map.html", &*self.ports.storage)
    }

    /// Asks the server who is signed in, once; the answer arrives later. Only a server that says nobody is makes the
    /// page signed out; one that could not answer leaves it `Unchecked`.
    pub fn load_account(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        self.ports.account.me(Box::new(move |answer| {
            if let Some(vm) = me.upgrade() {
                vm.account.set(match answer {
                    Ok(_) => Account::SignedIn,
                    Err(cityloom_util_ports_model::ports::AccountError::SignedOut) => Account::SignedOut,
                    Err(_) => Account::Unchecked,
                });
            }
        }));
    }

    /// Who is signed in, as far as the page knows (tracked).
    pub fn account(&self) -> Account {
        self.account.get()
    }

    /// Why a link cannot be made here, before one is asked for (tracked): signed out, or the design is read-only.
    pub fn blocked(&self) -> Option<String> {
        if self.ports.storage.read_only() {
            return Some(say(&self.i18n, Units::Metres, &ShareError::ReadOnly.said()));
        }
        (self.account.get() == Account::SignedOut).then(|| say(&self.i18n, Units::Metres, &ShareError::SignedOut.said()))
    }

    /// A request is on its way (tracked): the buttons wait.
    pub fn busy(&self) -> bool {
        self.busy.get()
    }

    /// What the last command did, in words (tracked), and whether it is an error.
    pub fn outcome(&self) -> Option<(String, bool)> {
        let outcome = self.outcome.get()?;
        Some(match outcome {
            Outcome::Failed(e) => (say(&self.i18n, Units::Metres, &e.said()), true),
            other => (self.outcome_words(&other, false), false),
        })
    }

    fn outcome_words(&self, outcome: &Outcome, now: bool) -> String {
        let tr = |key: &str, args: &Args| if now { self.i18n.tr_now(key, args) } else { self.i18n.tr(key, args) };
        match outcome {
            Outcome::Created { expires_at, photos_left_out } => {
                let created = tr("share-created", &Args::new().str("date", date_text(&self.i18n, expires_at)));
                if *photos_left_out == 0 {
                    return created;
                }
                let megabytes = (model::MAX_BYTES / (1024 * 1024)) as i64;
                let args = Args::new().num("count", *photos_left_out as i64).num("megabytes", megabytes);
                format!("{created} {}", tr("share-photos-left-out", &args))
            }
            Outcome::Deleted => tr("share-deleted", &Args::new()),
            Outcome::Failed(e) => say_now(&self.i18n, Units::Metres, &e.said()),
        }
    }

    /// Keeps what a command did and says it.
    fn done(&self, outcome: Outcome) {
        self.ports.announcer.say(&self.outcome_words(&outcome, true));
        self.outcome.set(Some(outcome));
    }

    fn ask_focus(&self, to: Focus) {
        self.focus.update(|f| *f = (f.0.wrapping_add(1), to));
    }

    /// Where focus is asked to go, with a count so that asking twice for the same place is seen (tracked).
    pub fn focus_request(&self) -> (u32, Focus) {
        self.focus.get()
    }

    /// The links made here for this project, newest first (tracked).
    pub fn links(&self) -> Vec<LinkRow> {
        self.version.track();
        let now = stamp(self.ports.storage.now_ms());
        let origin = self.ports.page.origin();
        self.store
            .list()
            .into_iter()
            .rev()
            .map(|m| {
                let expired = m.expires_at <= now;
                let named = |key: &str| {
                    let args = Args::new().str("state", if expired { "expired" } else { "live" }).str("date", date_text(&self.i18n, &m.expires_at));
                    self.i18n.tr(key, &args)
                };
                LinkRow {
                    link: model::link(&origin, &m.token),
                    expiry: expiry_text(&self.i18n, &m.expires_at, &now),
                    expired,
                    field_name: named("share-link-named"),
                    copy_name: named("share-copy-named"),
                    delete_name: named("share-delete-named"),
                    presentation: (m.presentation && !expired).then(|| PresentationRow {
                        link: model::presentation_link(&origin, &m.token),
                        field_name: named("share-presentation-named"),
                        copy_name: named("share-presentation-copy-named"),
                    }),
                    token: m.token,
                }
            })
            .collect()
    }

    /// Makes a share of the project as it is now, if someone is signed in; the link is kept here, shown, and said.
    pub fn create(self: &Rc<Self>) {
        if self.busy.get_untracked() {
            return;
        }
        if self.ports.storage.read_only() {
            return self.done(Outcome::Failed(ShareError::ReadOnly));
        }
        match self.account.get_untracked() {
            // Not known yet: the button says it waits.
            Account::Unknown => return,
            Account::SignedOut => return self.done(Outcome::Failed(ShareError::SignedOut)),
            Account::SignedIn | Account::Unchecked => {}
        }
        self.busy.set(true);
        let project = self.ports.storage.project().unwrap_or_else(|| FIRST.to_string());
        let kept = self.document.raw(&self.ports.storage);
        let ids = kept.map(|value| self.document.named_photos(&value)).unwrap_or_default();
        if ids.is_empty() {
            return self.send(Vec::new());
        }
        let keys = ids.iter().map(|id| photo_key(&project, id)).collect();
        let me: Weak<ShareVm> = Rc::downgrade(self);
        self.ports.photos.get_many(
            keys,
            Box::new(move |found| {
                let Some(vm) = me.upgrade() else { return };
                vm.send(found.into_iter().map(|(key, photo)| (split_photo_key(&key).1.to_string(), photo)).collect());
            }),
        );
    }

    /// Composes the share with the `photos` read for it and asks the server to keep it.
    fn send(self: &Rc<Self>, photos: Vec<(String, Photo)>) {
        let now = stamp(self.ports.storage.now_ms());
        let context = &self.context;
        let composed =
            match model::compose(&self.ports.storage, &context.project_name, &context.project_area, &context.app_version, &now, &photos, &*self.document) {
                Ok(composed) => composed,
                Err(e) => {
                    self.busy.set(false);
                    return self.done(Outcome::Failed(e));
                }
            };
        let (photos_left_out, presentation) = (composed.photos_left_out, composed.presentation);
        let me: Weak<ShareVm> = Rc::downgrade(self);
        self.ports.share.create(
            composed.text,
            Box::new(move |answer| {
                let Some(vm) = me.upgrade() else { return };
                vm.busy.set(false);
                match answer {
                    Ok(made) => {
                        vm.store.add(Made { token: made.token.clone(), created_at: now, expires_at: made.expires_at.clone(), presentation });
                        vm.version.update(|v| *v = v.wrapping_add(1));
                        vm.done(Outcome::Created { expires_at: made.expires_at, photos_left_out });
                        vm.ask_focus(Focus::Link(made.token));
                    }
                    Err(failure) => {
                        if failure == cityloom_util_ports_model::ports::ShareFailure::SignedOut {
                            vm.account.set(Account::SignedOut);
                        }
                        vm.done(Outcome::Failed(failure.into()));
                        // The button waited without leaving the page: focus is on it again.
                        vm.ask_focus(Focus::Create);
                    }
                }
            }),
        );
    }

    /// Asks before deleting the link `token` made here; its question starts on the safe answer.
    pub fn ask_delete(&self, token: &str) {
        if self.busy.get_untracked() || !self.store.list().iter().any(|m| m.token == token) {
            return;
        }
        self.deleting.set(Some(token.to_string()));
        self.ask_focus(Focus::DeleteSafe);
    }

    /// The link the question before deleting is about, while it is asked (tracked).
    pub fn deleting(&self) -> Option<String> {
        self.deleting.get()
    }

    /// The question asked before deleting a link, naming it by when it stops or stopped working (tracked).
    pub fn delete_question(&self) -> Option<String> {
        let token = self.deleting.get()?;
        let made = self.store.list().into_iter().find(|m| m.token == token)?;
        let state = match (made.expires_at <= stamp(self.ports.storage.now_ms()), made.presentation) {
            (true, _) => "expired",
            (false, true) => "presents",
            (false, false) => "live",
        };
        Some(self.i18n.tr("share-delete-confirm", &Args::new().str("state", state).str("date", date_text(&self.i18n, &made.expires_at))))
    }

    /// Drops the question; focus goes back to the row's Delete button.
    pub fn cancel_delete(&self) {
        if let Some(token) = self.deleting.get_untracked() {
            self.deleting.set(None);
            self.ask_focus(Focus::DeleteButton(token));
        }
    }

    /// Deletes the link the question is about. False where nothing was asked, or another request is on its way: the
    /// question then stays open, to be answered again once it is back.
    pub fn confirm_delete(self: &Rc<Self>) -> bool {
        if self.busy.get_untracked() {
            return false;
        }
        let Some(token) = self.deleting.get_untracked() else { return false };
        self.deleting.set(None);
        // The question goes with its buttons: focus waits on the row's Delete button.
        self.ask_focus(Focus::DeleteButton(token.clone()));
        self.delete(&token);
        true
    }

    /// Deletes the share behind `token` on the server and forgets it here; a share the server no longer has (not found,
    /// expired, deleted) is forgotten too.
    fn delete(self: &Rc<Self>, token: &str) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        let (me, token_kept): (Weak<ShareVm>, String) = (Rc::downgrade(self), token.to_string());
        self.ports.share.delete(
            token,
            Box::new(move |answer| {
                let Some(vm) = me.upgrade() else { return };
                vm.busy.set(false);
                use cityloom_util_ports_model::ports::ShareFailure as F;
                match answer {
                    Ok(()) | Err(F::NotFound | F::Expired | F::Deleted) => {
                        vm.store.remove(&token_kept);
                        vm.version.update(|v| *v = v.wrapping_add(1));
                        vm.done(Outcome::Deleted);
                        vm.ask_focus(Focus::Create);
                    }
                    Err(failure) => {
                        vm.done(Outcome::Failed(failure.into()));
                        vm.ask_focus(Focus::DeleteButton(token_kept.clone()));
                    }
                }
            }),
        );
    }
}

/// How opening a link stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    Working,
    /// The copy is kept without this many of its photos, which the browser did not take: the page stays to say so.
    PhotosLost(usize),
    Failed(ShareError),
}

pub struct OpenVm {
    ports: Ports,
    i18n: Rc<I18n>,
    document: Document,
    state: ArcRwSignal<Opening>,
    /// The copy's address, once kept.
    copy: RefCell<Option<String>>,
}

impl OpenVm {
    /// Opening the link of a page whose ports are the root's (the page is in no project).
    pub fn new(ports: Ports, i18n: Rc<I18n>, document: Document) -> Rc<OpenVm> {
        Rc::new(OpenVm { ports, i18n, document, state: ArcRwSignal::new(Opening::Working), copy: RefCell::new(None) })
    }

    /// The message `key`, for a view (tracked).
    pub fn word(&self, key: &str) -> String {
        self.i18n.tr(key, &Args::new())
    }

    pub fn state(&self) -> Opening {
        self.state.get()
    }

    /// What the page says while it works, or why it could not open the link (tracked).
    pub fn message(&self) -> String {
        match self.state.get() {
            Opening::Working => self.word("share-opening"),
            Opening::PhotosLost(n) => self.i18n.tr("share-open-photos-lost", &Args::new().num("count", n as i64)),
            Opening::Failed(e) => say(&self.i18n, Units::Metres, &e.said_opening()),
        }
    }

    /// The copy's address, where the page stays to say something before going to it; tracked.
    pub fn copy_href(&self) -> Option<String> {
        match self.state.get() {
            Opening::PhotosLost(_) => self.copy.borrow().clone(),
            Opening::Working | Opening::Failed(_) => None,
        }
    }

    /// What the link to `copy_href` is called (a message's key): the design, or its presentation.
    pub fn copy_label(&self) -> &'static str {
        if self.copy.borrow().as_deref().is_some_and(|href| href.starts_with("present.html")) {
            "share-open-continue-presentation"
        } else {
            "share-open-continue"
        }
    }

    /// Where the focus goes once loading ends: the link the page stays for, which the message describes; tracked.
    pub fn focus_target(&self) -> Option<&'static str> {
        self.copy_href().map(|_| "sharing-open-copy")
    }

    fn fail(&self, e: ShareError) {
        self.state.set(Opening::Failed(e));
    }

    /// Fetches the share the address names, checks it whole, keeps it as a copy and goes to it, read-only. Any
    /// failure is said and nothing is kept.
    pub fn start(self: &Rc<Self>) {
        let token = self.ports.page.hash();
        if !valid_token(&token) {
            return self.fail(ShareError::BadLink);
        }
        let me: Weak<OpenVm> = Rc::downgrade(self);
        let kept_token = token.clone();
        self.ports.share.open(
            &token,
            Box::new(move |answer| {
                let Some(vm) = me.upgrade() else { return };
                match answer.map_err(ShareError::from).and_then(|text| model::parse_and_validate(&text, &*vm.document)) {
                    Ok(shared) => vm.keep(kept_token.clone(), shared),
                    Err(e) => vm.fail(e),
                }
            }),
        );
    }

    /// Keeps the share as the copy of the link `token`: its photos first, then its documents. A copy's photos are
    /// written and removed here only (its pages open it to read).
    fn keep(self: &Rc<Self>, token: String, mut shared: model::Shared) {
        let id = copies::id_for(&self.ports.storage, &token);
        let photos = shared.photos.iter().map(|(photo, body)| (photo_key(&id, photo), body.clone())).collect();
        let me = self.clone();
        put_photos(
            self.ports.photos.clone(),
            photos,
            Box::new(move |failed| {
                let lost: Vec<String> = failed.iter().map(|key| split_photo_key(key).1.to_string()).collect();
                shared.drop_photos(&lost, &*me.document);
                me.write_copy(&id, &token, &shared, &lost);
            }),
        );
    }

    /// Writes the documents of the copy `id`, removes the photos no copy keeps any more, and goes to its map, or to its
    /// presentation where the link asks for it (`model::presentation_link`) and the share carries one. `lost`
    /// are the ids the store did not take.
    fn write_copy(self: &Rc<Self>, id: &str, token: &str, shared: &model::Shared, lost: &[String]) {
        let documents = shared.documents(&*self.document);
        let documents: Vec<(&str, &str)> = documents.iter().map(|(key, text)| (*key, text.as_str())).collect();
        let kept = copies::keep_as(&self.ports.storage, id, token, &shared.name, &shared.area, &documents);
        // This copy keeps what was put for it: not an older picture under an id the store did not take now.
        let put = shared.photos.keys().filter(|photo| !lost.contains(photo));
        let keep: Vec<String> = if kept.is_ok() { put.map(|photo| photo_key(id, photo)).collect() } else { Vec::new() };
        // A link that asks for a presentation its share does not carry opens the design, as any other.
        let path = self.ports.page.path();
        let presents = shared.presents() && model::opens_presentation(path.split_once('?').map_or("", |(_, search)| search));
        let (me, copy, lost) = (self.clone(), id.to_string(), lost.len());
        sweep_copy_photos(
            self.ports.photos.clone(),
            self.ports.storage.clone(),
            copy.clone(),
            keep,
            Box::new(move || match kept {
                Err(_) => me.fail(ShareError::Storage),
                Ok(_) => {
                    let page = if presents { "present.html" } else { "map.html" };
                    let href = format!("{page}?project={copy}&{}", cityloom_util_ports_model::project_id::VIEW);
                    if lost == 0 {
                        return me.ports.navigator.replace(&href);
                    }
                    *me.copy.borrow_mut() = Some(href);
                    me.ports.announcer.say(&me.i18n.tr_now("share-open-photos-lost", &Args::new().num("count", lost as i64)));
                    me.state.set(Opening::PhotosLost(lost));
                }
            }),
        );
    }
}

/// Removes the photos under a copy's id that no listed copy keeps, then calls `done` (the page leaves only once they are
/// gone): those of a copy evicted, not kept, or never listed because its page was closed first; and of the copy `id`
/// just written, those not in `keep`. Another tab opening another link at this very moment would lose the photos it has
/// put and not yet listed, and its copy then says its link did not carry them. The copies listed are read once the store
/// has answered, so that one another tab listed meanwhile keeps its photos.
fn sweep_copy_photos(store: Rc<dyn PhotoStore>, storage: Rc<dyn Storage>, id: String, keep: Vec<String>, done: Box<dyn FnOnce()>) {
    let remover = store.clone();
    // Every copy's id starts with `s`, and no project's does.
    store.keys(
        "s",
        Box::new(move |keys| {
            let listed: Vec<String> = copies::list(&*storage).into_iter().map(|c| c.id).collect();
            let stale = keys
                .into_iter()
                .filter(|key| {
                    let project = split_photo_key(key).0;
                    !listed.iter().any(|copy| copy == project) || (project == id && !keep.contains(key))
                })
                .collect();
            remove_photo_keys(remover, stale, done);
        }),
    );
}
