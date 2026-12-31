//! The Export and Import commands of the Account page's design archive section. The view binds to this and decides
//! nothing; the files come and go through the `ArchiveFiles` port and the work through the `Storage` port.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use leptos::prelude::*;

use crate::archive::model::{self, Archive, Choice, Status};
use crate::archive::text::{Differences, Outcome, differences_detail, differences_summary, outcome_text, outcome_text_now};
use crate::project::model::Document;
use crate::sync::model::{Id, Kind, removal_waits};
use crate::sync::repository::{self, Edit};
use cityloom_util_ports_model::ports::{Photo, Ports, put_photos, remove_photo_keys};
use cityloom_util_ports_model::project_id::{FIRST, photo_key, split_photo_key};
use cityloom_util_text_model::i18n::I18n;

/// Where focus is asked to go, so that the view can move it once the change is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    None,
    /// The result line, which is a focus target (`tabindex=-1`) so that a keyboard user lands on what happened.
    Result,
    /// "Keep mine", the safe button of the confirmation.
    Safe,
    /// "Import design…", where the person was when they cancelled.
    Import,
}

pub struct ArchiveVm {
    ports: Ports,
    i18n: Rc<I18n>,
    /// The product's version, which an export names.
    version: &'static str,
    /// What a project keeps beside its design, which travels with it.
    document: Document,
    outcome: ArcRwSignal<Option<Outcome>>,
    waiting: ArcRwSignal<Option<Differences>>,
    held: RefCell<Option<Archive>>,
    /// The photos of the held or running import's presentation that this project had when it was read.
    here: RefCell<BTreeSet<String>>,
    /// An export or an import waits for the photo store.
    working: Cell<bool>,
    focus: ArcRwSignal<(u32, Focus)>,
    /// No project resolves on the page: there is nothing to export and nowhere to import into, so every command does
    /// nothing (the root storage is never written).
    inert: bool,
}

impl ArchiveVm {
    pub fn new(ports: Ports, i18n: Rc<I18n>, version: &'static str, document: Document) -> Rc<ArchiveVm> {
        ArchiveVm::made(ports, i18n, version, document, false)
    }

    /// The archive of the page's project (`project::context::peek`, from the page's own ports); where no project
    /// resolves (none opened, or the one opened last deleted since), one whose commands do nothing.
    pub fn for_page(ports: Ports, i18n: Rc<I18n>, version: &'static str, document: Document) -> Rc<ArchiveVm> {
        match crate::project::context::peek(ports.clone()) {
            Some(ports) => ArchiveVm::made(ports, i18n, version, document, false),
            None => ArchiveVm::made(ports, i18n, version, document, true),
        }
    }

    fn made(ports: Ports, i18n: Rc<I18n>, version: &'static str, document: Document, inert: bool) -> Rc<ArchiveVm> {
        Rc::new(ArchiveVm {
            ports,
            i18n,
            version,
            document,
            outcome: ArcRwSignal::new(None),
            waiting: ArcRwSignal::new(None),
            held: RefCell::new(None),
            here: RefCell::default(),
            working: Cell::new(false),
            focus: ArcRwSignal::new((0, Focus::None)),
            inert,
        })
    }

    pub fn i18n(&self) -> Rc<I18n> {
        self.i18n.clone()
    }

    /// Where focus is asked to go, with a count so that asking twice for one place is seen; tracked.
    pub fn focus_request(&self) -> (u32, Focus) {
        self.focus.get()
    }

    fn ask_focus(&self, to: Focus) {
        self.focus.update(|f| *f = (f.0 + 1, to));
    }

    fn finish(&self, outcome: Outcome, focus: Focus) {
        self.ports.announcer.say(&outcome_text_now(&self.i18n, &outcome));
        self.outcome.set(Some(outcome));
        self.ask_focus(focus);
    }

    /// The last result in words; tracked.
    pub fn result_text(&self) -> Option<String> {
        self.outcome.get().map(|o| outcome_text(&self.i18n, &o))
    }

    /// Whether the last result is a refusal; tracked.
    pub fn result_is_error(&self) -> bool {
        matches!(self.outcome.get(), Some(Outcome::Failed(_)))
    }

    /// Whether an import waits for a choice; tracked.
    pub fn confirming(&self) -> bool {
        self.waiting.get().is_some()
    }

    pub fn summary_text(&self) -> Option<String> {
        self.waiting.get().map(|d| differences_summary(&self.i18n, &d, true))
    }

    /// The places that differ, by kind; none where only the profile does; tracked.
    pub fn detail_text(&self) -> Option<String> {
        self.waiting.get().filter(|d| d.differ > 0).map(|d| differences_detail(&self.i18n, &d))
    }

    /// How the profiles differ, beside the places that do (where only the profile differs, the summary says it);
    /// tracked.
    pub fn profile_text(&self) -> Option<String> {
        let d = self.waiting.get().filter(|d| d.differ > 0)?;
        d.profile.map(|said| cityloom_util_text_model::said::say(&self.i18n, cityloom_util_text_model::units::Units::default(), &said))
    }

    /// The key of the photo `id` of the page's project.
    fn photo_key(&self, id: &str) -> String {
        photo_key(&self.ports.storage.project().unwrap_or_else(|| FIRST.to_string()), id)
    }

    /// Reads those of the photos `ids` that the page's project has, by id. The store is not asked for none.
    fn read_photos(self: &Rc<Self>, ids: Vec<String>, done: impl FnOnce(&Rc<Self>, Vec<(String, Photo)>) + 'static) {
        if ids.is_empty() {
            return done(self, Vec::new());
        }
        let keys = ids.iter().map(|id| self.photo_key(id)).collect();
        let vm = self.clone();
        self.working.set(true);
        self.ports.photos.get_many(
            keys,
            Box::new(move |found| {
                vm.working.set(false);
                done(&vm, found.into_iter().map(|(key, photo)| (split_photo_key(&key).1.to_string(), photo)).collect());
            }),
        );
    }

    /// The photo ids the project's presentation names now.
    fn named_here(&self) -> Vec<String> {
        self.document.raw(&self.ports.storage).map(|value| self.document.named_photos(&value)).unwrap_or_default()
    }

    /// Whether an export or an import still waits for the photo store; where one does, says so.
    fn busy(&self) -> bool {
        let busy = self.working.get();
        if busy {
            self.ports.announcer.say(&outcome_text_now(&self.i18n, &Outcome::Busy));
            self.outcome.set(Some(Outcome::Busy));
        }
        busy
    }

    /// The photos a presentation may name after an import: those the project `has`, those the file carries, and those
    /// its presentation names already, which the import takes nothing from by keeping them named. So a presentation that
    /// differs only by a photo neither side has is the same.
    fn nameable(&self, archive: &Archive, has: &BTreeSet<String>) -> BTreeSet<String> {
        let mut ids = has.clone();
        ids.extend(self.named_here());
        ids.extend(archive.named_photos(&*self.document).into_iter().filter(|id| archive.photo(id).is_some()));
        ids
    }

    /// Offers this device's design work as a file, with the photos the presentation names.
    pub fn export(self: &Rc<Self>) {
        if self.inert || self.busy() {
            return;
        }
        let ids = self.named_here();
        let named = ids.len();
        self.read_photos(ids, move |vm, photos| vm.offer(&photos, named - photos.len()));
    }

    fn offer(&self, photos: &[(String, Photo)], photos_missing: usize) {
        let text = match model::export(&self.ports.storage, photos, self.version, &*self.document) {
            Ok(text) => text,
            Err(e) => return self.finish(Outcome::Failed(e), Focus::Result),
        };
        // The text just made is read back by the rules an import uses: what is offered is what an import accepts.
        let count = match model::parse_and_validate(&text, &*self.document) {
            Ok(a) => a.count(),
            Err(e) => return self.finish(Outcome::Failed(e), Focus::Result),
        };
        if count == 0 {
            return self.finish(Outcome::ExportEmpty, Focus::Result);
        }
        let name = model::file_name(self.ports.storage.now_ms());
        if self.ports.files.save(&name, &text) {
            self.finish(Outcome::Exported { name, count, photos_missing }, Focus::Result);
        } else {
            self.finish(Outcome::ExportFailed, Focus::Result);
        }
    }

    /// Lets the person choose an archive and reads it.
    pub fn import(self: &Rc<Self>) {
        if self.inert || self.busy() {
            return;
        }
        let vm = self.clone();
        self.ports.files.pick(Box::new(move |picked| {
            if let Some(picked) = picked {
                vm.import_text(&picked.text);
            }
        }));
    }

    /// Reads `text` as an archive. Nothing is written unless it is whole and the work it would change is readable;
    /// where places differ, nothing is written until the person chooses.
    pub fn import_text(self: &Rc<Self>, text: &str) {
        if self.inert || self.busy() {
            return;
        }
        self.held.borrow_mut().take();
        self.waiting.set(None);
        let archive = match model::parse_and_validate(text, &*self.document) {
            Ok(a) => a,
            Err(e) => return self.finish(Outcome::Failed(e), Focus::Result),
        };
        self.read_photos(archive.named_photos(&*self.document), move |vm, here| vm.compare(archive, here.into_iter().map(|(id, _)| id).collect()));
    }

    /// Compares the archive with local work, `here` being the photos it names that the project already has: imports at
    /// once where nothing differs, else asks.
    fn compare(self: &Rc<Self>, archive: Archive, here: BTreeSet<String>) {
        let plan = match model::plan_import(&archive.received(&self.nameable(&archive, &here), &*self.document), &self.ports.storage, &*self.document) {
            Ok(p) => p,
            Err(e) => return self.finish(Outcome::Failed(e), Focus::Result),
        };
        *self.here.borrow_mut() = here;
        if !plan.asks() {
            return self.run(archive, Choice::KeepMine);
        }
        let differences = Differences { profile: model::profile_conflict(&archive, &self.ports.storage), ..Differences::of(&plan) };
        self.outcome.set(None);
        // The profile's sentence too, where places differ beside it (it is the summary itself where they do not).
        let mut said = differences_summary(&self.i18n, &differences, false);
        if differences.differ > 0
            && let Some(profile) = &differences.profile
        {
            said = format!("{said} {}", cityloom_util_text_model::said::say_now(&self.i18n, cityloom_util_text_model::units::Units::default(), profile));
        }
        self.ports.announcer.say(&said);
        self.waiting.set(Some(differences));
        *self.held.borrow_mut() = Some(archive);
        self.ask_focus(Focus::Safe);
    }

    /// Puts the photos the presentation will name and the project lacks, then writes the documents.
    fn run(self: &Rc<Self>, archive: Archive, choice: Choice) {
        let here = self.here.take();
        // The presentation that will be in place: the archive's where it is written, else the one here.
        let plan = match model::plan_import(&archive.received(&self.nameable(&archive, &here), &*self.document), &self.ports.storage, &*self.document) {
            Ok(plan) => plan,
            Err(e) => return self.finish(Outcome::Failed(e), Focus::Result),
        };
        let status = plan.entries.iter().find(|e| e.kind == Kind::Presentation).map(|e| e.status);
        let written = matches!(status, Some(Status::New)) || (status == Some(Status::Conflict) && choice == Choice::UseArchive);
        let named = if written {
            archive.named_photos(&*self.document)
        } else {
            let local = self.named_here();
            archive.named_photos(&*self.document).into_iter().filter(|id| local.contains(id)).collect()
        };
        // The photo store has no read-only guard, so it is asked here.
        let writable = !self.ports.storage.read_only();
        let photos: Vec<(String, Photo)> = named
            .iter()
            .filter(|id| writable && !here.contains(*id))
            .filter_map(|id| archive.photo(id).map(|photo| (self.photo_key(id), photo.clone())))
            .collect();
        let keys: Vec<String> = photos.iter().map(|(key, _)| key.clone()).collect();
        let vm = self.clone();
        self.working.set(true);
        put_photos(
            self.ports.photos.clone(),
            photos,
            Box::new(move |failed| {
                vm.working.set(false);
                let put: Vec<String> = keys.into_iter().filter(|key| !failed.contains(key)).collect();
                let mut held = here;
                held.extend(put.iter().map(|key| split_photo_key(key).1.to_string()));
                // What the presentation was to name and will not, and what it names and could not be given.
                let lost = if written { named.iter().filter(|id| !held.contains(*id)).count() } else { failed.len() };
                // What the presentation here names already stays named, so one left as it was is not changed for a photo
                // the store did not take.
                held.extend(vm.named_here());
                vm.write(&archive.received(&held, &*vm.document), choice, put, lost);
            }),
        );
    }

    /// Writes the documents of an import whose photos `put` (their keys) are in the store; a refusal takes them back.
    /// Photos the presentation it replaced named and the new one does not are deleted, for the sync and then here.
    fn write(self: &Rc<Self>, archive: &Archive, choice: Choice, put: Vec<String>, photos_lost: usize) {
        let before = self.named_here();
        let (done, mut changes) = match model::write_documents(archive, &self.ports.storage, choice, &*self.document) {
            Ok(done) => done,
            Err(e) => {
                return self.remove_then_finish(put, Outcome::Failed(e));
            }
        };
        let after = self.named_here();
        changes.extend(put.iter().map(|key| Edit::Put(Id::new(Kind::Photo, split_photo_key(key).1))));
        let replaced: Vec<&str> = before.iter().filter(|id| !after.contains(id)).map(String::as_str).collect();
        changes.extend(replaced.iter().map(|id| Edit::Remove(Id::new(Kind::Photo, id))));
        let queued = repository::queue_for_editor(&*self.ports.storage, changes);
        let unchanged = done.added + done.replaced == 0 && done.kept == 0 && !done.profile_replaced && !done.profile_kept;
        let outcome = match (unchanged, put.len(), photos_lost) {
            (true, 0, 0) if archive.stale() > 0 && archive.is_empty() => Outcome::StaleOnly,
            (true, 0, 0) => Outcome::NothingNew,
            (true, added, 0) => Outcome::PhotosAdded(added),
            _ => Outcome::Imported { done, photos_lost },
        };
        // One whose removal has a server to reach keeps its bytes until it has (`sync::model::removal_waits`).
        let keys = replaced.iter().filter(|id| !removal_waits(&*self.ports.storage, Kind::Photo, id)).map(|id| self.photo_key(id)).collect();
        self.remove_then_finish(keys, if queued { outcome } else { Outcome::Unqueued(Box::new(outcome)) });
    }

    /// Ends an import with `outcome` once the photos `keys` are removed; it is busy until then.
    fn remove_then_finish(self: &Rc<Self>, keys: Vec<String>, outcome: Outcome) {
        let vm = self.clone();
        self.working.set(true);
        remove_photo_keys(
            self.ports.photos.clone(),
            keys,
            Box::new(move || {
                vm.working.set(false);
                vm.finish(outcome, Focus::Result);
            }),
        );
    }

    /// The person's answer to the confirmation. The plan is made again from what is stored now.
    pub fn choose(self: &Rc<Self>, choice: Choice) {
        let Some(archive) = self.held.borrow_mut().take() else { return };
        self.waiting.set(None);
        self.run(archive, choice);
    }

    /// Leaves the import; nothing was written.
    pub fn cancel(&self) {
        if self.held.borrow_mut().take().is_none() {
            return;
        }
        self.waiting.set(None);
        self.finish(Outcome::Cancelled, Focus::Import);
    }
}

impl crate::shell::ports::Export for ArchiveVm {
    fn export(self: std::rc::Rc<Self>) {
        ArchiveVm::export(&self);
    }
}
