//! The home page: the person's projects, to open, create, rename and delete. The view binds to this and decides
//! nothing. It works on the ROOT storage: the list belongs to no project.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use cityloom_ui::ComboOption;
use leptos::prelude::*;

use crate::place::gazetteer::{Found, Gazetteer, PLACES_URL};
use crate::project::getting::Getter;
pub use crate::project::getting::{Next, Streets};
use crate::project::migrate::move_legacy_work;
use crate::project::model::Document;
#[cfg(any(test, feature = "testing"))]
use crate::project::model::NoLinks;
use crate::project::model::{Ending, Project, ProjectLinks, clean_name};
use crate::project::store::{ProjectStore, last_changed, remove_photos};
use crate::project::text::{changed_text, place_detail, refused_key};
use crate::sync::hub;
use cityloom_util_place_model::area::{Area, Metro, default_metro, metro_of};
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_ports_model::project_id::{FIRST, link};
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::{Said, say, say_now};
use cityloom_util_text_model::units::Units;

/// A project as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub name: String,
    /// The name of the project's area.
    pub area_label: String,
    /// When it last changed, in the page's language; empty where that is not known.
    pub changed: String,
}

/// How far the list of places is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Listing {
    NotAsked,
    Asked,
    Had,
    /// It could not be fetched or read: asked for again when the form next opens its list.
    Failed,
}

/// Where focus should go after what the person was using was removed or moved. The view-model cannot touch the page,
/// so the view moves focus when `ProjectsVm::focus_request` changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Focus {
    None,
    /// The list's heading, which is always there.
    Heading,
    /// The name field of the create form.
    CreateField,
    /// The name field of the rename form, which just opened.
    RenameField,
    /// The Rename button of the project.
    RenameButton(String),
    /// The Delete button of the project.
    DeleteButton(String),
    /// The field of the create form where a town or city is chosen.
    PlaceField,
    /// The project's name, the link to its map.
    NameLink(String),
    /// "Cancel", the safe button of the question before deleting.
    DeleteSafe,
}

pub struct ProjectsVm {
    ports: Ports,
    i18n: Rc<I18n>,
    store: ProjectStore,
    /// Changed whenever the list may have: read by `rows` so the view follows.
    version: ArcRwSignal<u32>,
    /// The key of the message saying why the last create was refused.
    create_error: ArcRwSignal<Option<&'static str>>,
    /// The project whose current streets were last refused and why (a message's key), until the next command.
    use_refused: ArcRwSignal<Option<(String, &'static str)>>,
    renaming: ArcRwSignal<Option<String>>,
    rename_error: ArcRwSignal<Option<&'static str>>,
    deleting: ArcRwSignal<Option<String>>,
    /// The project's share links, which end before it does (#221).
    links: Rc<dyn ProjectLinks>,
    document: Document,
    /// Its links are being deleted on the server: the question waits.
    ending: ArcRwSignal<bool>,
    /// The server asked to wait before the next try (its rate limit).
    waiting: ArcRwSignal<bool>,
    /// How many of its links still work, as the question says: counted when it is asked and when the deleting stops.
    links_left: ArcRwSignal<usize>,
    /// Why its links could not be deleted, so the project was kept: the project's name and the reason.
    delete_error: ArcRwSignal<Option<(String, Said)>>,
    me: Weak<ProjectsVm>,
    /// The streets of the projects made here, one at a time.
    getter: Rc<Getter>,
    /// The places a project can be made in: the pre-built cities until the server's list is had.
    places: RefCell<Gazetteer>,
    listing: Cell<Listing>,
    /// Changed when the list of places is had or could not be.
    listed: ArcRwSignal<u32>,
    /// What is typed in the place field.
    typed: ArcRwSignal<String>,
    /// The place chosen for a new project; typing drops it.
    picked: ArcRwSignal<Option<Found>>,
    /// Whether the last create was refused for want of a place.
    place_refused: ArcRwSignal<bool>,
    /// Whether the page was sent here because its project is no longer here, until the person does something.
    missing: ArcRwSignal<bool>,
    focus: ArcRwSignal<(u32, Focus)>,
}

/// Whether the page's query string says it was sent here from a project that is not here (`?missing=1`).
fn was_missing(path: &str) -> bool {
    path.split_once('?').is_some_and(|(_, query)| query.split('#').next().unwrap_or("").split('&').any(|pair| pair == "missing=1"))
}

impl ProjectsVm {
    /// The list of the browser whose ROOT storage `ports` has. The work kept from before projects is first moved into
    /// the first project, named in the page's language; that project is then the one the pages open.
    #[cfg(any(test, feature = "testing"))]
    pub fn new(ports: Ports, i18n: Rc<I18n>) -> Rc<ProjectsVm> {
        ProjectsVm::new_with(ports, i18n, Rc::new(NoLinks), crate::project::model::FakeDocument::handed())
    }

    /// The list, with the projects' share links (#221), which a project's deletion ends first, and `document`, what a
    /// project keeps beside its design.
    pub fn new_with(ports: Ports, i18n: Rc<I18n>, links: Rc<dyn ProjectLinks>, document: Document) -> Rc<ProjectsVm> {
        let store = ProjectStore::new(ports.storage.clone());
        // A page sent here because it named no project (a bookmark from before projects) has its project once the
        // work is moved: nothing is gone then.
        let moved = move_legacy_work(&ports.storage, &i18n);
        let missing = was_missing(&ports.page.path()) && !moved;
        let getter = Getter::new(ports.clone(), i18n.clone());
        let vm = Rc::new_cyclic(|me| ProjectsVm {
            ports,
            i18n,
            store,
            version: ArcRwSignal::new(0),
            create_error: ArcRwSignal::new(None),
            use_refused: ArcRwSignal::new(None),
            renaming: ArcRwSignal::new(None),
            rename_error: ArcRwSignal::new(None),
            deleting: ArcRwSignal::new(None),
            links,
            document,
            ending: ArcRwSignal::new(false),
            waiting: ArcRwSignal::new(false),
            links_left: ArcRwSignal::new(0),
            delete_error: ArcRwSignal::new(None),
            me: me.clone(),
            getter,
            places: RefCell::new(Gazetteer::cities()),
            listing: Cell::new(Listing::NotAsked),
            listed: ArcRwSignal::new(0),
            typed: ArcRwSignal::new(String::new()),
            picked: ArcRwSignal::new(None),
            place_refused: ArcRwSignal::new(false),
            missing: ArcRwSignal::new(missing),
            focus: ArcRwSignal::new((0, Focus::None)),
        });
        // What a sync brings or takes (a project made, renamed or deleted elsewhere, a place changed) shows at once.
        let me: Weak<ProjectsVm> = Rc::downgrade(&vm);
        hub::register(
            || {},
            move |_| {
                if let Some(vm) = me.upgrade() {
                    vm.refresh();
                }
            },
        );
        // What an earlier visit left unfinished is taken up again, without a word.
        vm.getter.next();
        vm
    }

    pub fn i18n(&self) -> Rc<I18n> {
        self.i18n.clone()
    }

    /// The message `key`, for a view: drawn again when the language is switched.
    pub fn word(&self, key: &str) -> String {
        self.i18n.tr(key, &Args::new())
    }

    /// The message `key` naming the project `name`, for a view.
    pub fn named(&self, key: &str, name: &str) -> String {
        self.i18n.tr(key, &Args::new().str("name", name.to_string()))
    }

    /// Reads the list again: another tab or the sync changed it, or what waits for streets.
    pub fn refresh(&self) {
        self.version.update(|v| *v = v.wrapping_add(1));
        self.getter.next();
    }

    fn say(&self, key: &str, name: &str) {
        self.ports.announcer.say(&self.i18n.tr_now(key, &Args::new().str("name", name.to_string())));
    }

    /// Says why a name was refused. The reason is also shown beside the field, but a person who submitted with Enter
    /// is still in the field, and moving focus there again tells a screen reader nothing.
    fn refuse(&self, key: &str) {
        self.ports.announcer.say(&self.i18n.tr_now(key, &Args::new()));
    }

    fn ask_focus(&self, to: Focus) {
        self.focus.update(|f| *f = (f.0.wrapping_add(1), to));
    }

    /// Where focus is asked to go, with a count so that asking twice for the same place is seen; tracked.
    pub fn focus_request(&self) -> (u32, Focus) {
        self.focus.get()
    }

    // ---- the list ----

    /// The projects, the one changed last first (creation order between equals); tracked.
    pub fn rows(&self) -> Vec<Row> {
        self.version.track();
        let mut projects: Vec<(String, Project)> = self.store.list().into_iter().map(|p| (last_changed(&*self.ports.storage, &p), p)).collect();
        projects.sort_by(|a, b| b.0.cmp(&a.0));
        projects
            .into_iter()
            .map(|(when, p)| Row { changed: changed_text(&self.i18n, &when), area_label: self.area_label(&p), name: self.name_of(&p), id: p.id })
            .collect()
    }

    /// The name of a project's place, in the page's language (tracked): the name the area of its record has, whatever
    /// build made it; the city's where that area is the starting place of a metropolitan area, or has no name but lies
    /// in one; else its position. An area that cannot be read opens the default area, so it is named by the default
    /// metropolitan area.
    fn area_label(&self, project: &Project) -> String {
        let Some(area) = Area::from_query(&project.area) else { return self.metro_name(default_metro()) };
        match metro_of(&area) {
            Some(metro) if area.name.is_empty() || area.position() == metro.start().position() => self.metro_name(metro),
            _ if area.name.is_empty() => area.position(),
            _ => area.name,
        }
    }

    fn metro_name(&self, metro: &Metro) -> String {
        // Nothing a metropolitan area's name says has a length in it.
        say(&self.i18n, Units::Metres, &metro.name())
    }

    /// The name a project is shown by. A placeholder (its places came from the sync before its record, or with none, as
    /// an older CityLoom's rows do for the first project) holds no name of the person's: it is named in the page's
    /// language, the first project as the migration names it.
    fn name_of(&self, project: &Project) -> String {
        match (project.placeholder, project.id == FIRST) {
            (false, _) => project.name.clone(),
            (true, true) => self.word("project-first-name"),
            (true, false) => self.word("project-placeholder-name"),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.version.track();
        self.store.list().is_empty()
    }

    /// What the page says first when it was sent here from a project that is no longer here, until the person's first
    /// command; tracked.
    pub fn notice(&self) -> Option<String> {
        self.missing.get().then(|| self.word("project-gone"))
    }

    /// The person did something: the notice of a project that is gone has been seen.
    fn acted(&self) {
        if self.missing.get_untracked() {
            self.missing.set(false);
        }
        if self.use_refused.with_untracked(Option::is_some) {
            self.use_refused.set(None);
        }
    }

    // ---- the place of a new project ----

    /// The place field wants its options: the server's list of places is asked for, once, and again after a failure.
    pub fn open_places(&self) {
        if !matches!(self.listing.get(), Listing::NotAsked | Listing::Failed) {
            return;
        }
        self.listing.set(Listing::Asked);
        let me = self.me.clone();
        self.ports.fetcher.fetch(
            PLACES_URL,
            None,
            Box::new(move |answer| {
                let Some(vm) = me.upgrade() else { return };
                match answer.and_then(|json| Gazetteer::parse(&json)) {
                    Ok(places) => {
                        *vm.places.borrow_mut() = places;
                        vm.listing.set(Listing::Had);
                    }
                    Err(_) => vm.listing.set(Listing::Failed),
                }
                vm.listed.update(|v| *v = v.wrapping_add(1));
            }),
        );
    }

    /// The person typed `text` in the place field: no place is chosen any more.
    pub fn type_place(&self, text: &str) {
        self.typed.set(text.to_string());
        self.picked.set(None);
        self.place_refused.set(false);
    }

    /// The person chose the option `id` of `place_options`.
    pub fn pick_place(&self, id: &str) {
        let Some(found) = self.places.borrow().by_id(id) else { return };
        self.picked.set(Some(found));
        self.place_refused.set(false);
    }

    /// What the place field shows: the chosen place's name, else what is typed; tracked.
    pub fn place_text(&self) -> String {
        match self.picked.get() {
            Some(found) => say(&self.i18n, Units::Metres, &found.name),
            None => self.typed.get(),
        }
    }

    /// The places the field's text finds, and how many match; tracked.
    fn found(&self) -> (Vec<Found>, usize) {
        self.listed.track();
        self.places.borrow().search(&self.place_text())
    }

    /// The options of the place field's list; tracked.
    pub fn place_options(&self) -> Vec<ComboOption> {
        self.found()
            .0
            .into_iter()
            .map(|found| ComboOption { name: say(&self.i18n, Units::Metres, &found.name), detail: place_detail(&self.i18n, &found), id: found.id })
            .collect()
    }

    /// What there is to say about the options: that the list could not be had, else, for a typed text, how many places
    /// match; empty while there is nothing to say. Tracked.
    pub fn place_status(&self) -> String {
        let (shown, matched) = self.found();
        if self.listing.get() == Listing::Failed {
            return self.word("project-place-unlisted");
        }
        if self.picked.with(Option::is_some) || self.typed.with(|t| t.trim().is_empty()) {
            return String::new();
        }
        match matched {
            // While the list is on its way, the place may yet be in it.
            0 if self.listing.get() == Listing::Asked => String::new(),
            0 => self.word("project-place-none"),
            _ => self.i18n.tr("project-place-count", &Args::new().num("count", matched as i64).num("shown", shown.len() as i64)),
        }
    }

    /// Why the last create was refused for its place; tracked.
    pub fn place_error(&self) -> Option<String> {
        self.place_refused.get().then(|| self.word("project-refused-place"))
    }

    // ---- create ----

    /// Keeps a new project named `name` in the chosen place; says why where it is refused. True where it was kept, the
    /// place field then being empty again.
    pub fn create(&self, name: &str) -> bool {
        self.acted();
        self.create_error.set(None);
        self.place_refused.set(false);
        let refused = match (clean_name(name), self.picked.get_untracked()) {
            (Err(refused), _) => refused,
            (Ok(_), None) => {
                self.place_refused.set(true);
                self.refuse("project-refused-place");
                self.ask_focus(Focus::PlaceField);
                return false;
            }
            (Ok(_), Some(place)) => match self.store.create_in(name, &place.area, place.province) {
                Ok(project) => {
                    self.typed.set(String::new());
                    self.picked.set(None);
                    self.refresh();
                    self.say("project-created", &project.name);
                    self.getter.want(&project.id);
                    return true;
                }
                Err(refused) => refused,
            },
        };
        self.create_error.set(Some(refused_key(refused)));
        self.refuse(refused_key(refused));
        self.ask_focus(Focus::CreateField);
        false
    }

    /// Why the last create was refused for its name, or for the list it could not be added to; tracked.
    pub fn create_error(&self) -> Option<String> {
        self.create_error.get().map(|key| self.word(key))
    }

    // ---- streets ----

    /// Where the streets of project `id`'s place stand; tracked.
    pub fn streets(&self, id: &str) -> Streets {
        self.version.track();
        self.getter.streets(id)
    }

    /// Asks again for streets that could not be had (`Next::Retry`). The button that asked goes, so focus goes to the
    /// project's name.
    pub fn get_streets(&self, id: &str) {
        self.acted();
        if self.getter.retry(id) {
            self.ask_focus(Focus::NameLink(id.to_string()));
        }
    }

    /// Takes the current streets for a project whose own are gone (`Next::UseCurrent`): the date of its data changes,
    /// by this command alone. Focus goes to the project's name, the button being gone.
    pub fn use_current(&self, id: &str) {
        self.acted();
        match self.getter.use_current(id) {
            Some(Ok(())) => {
                self.refresh();
                self.ask_focus(Focus::NameLink(id.to_string()));
            }
            Some(Err(refused)) => {
                self.use_refused.set(Some((id.to_string(), refused_key(refused))));
                self.refuse(refused_key(refused));
            }
            None => {}
        }
    }

    /// Why the current streets of project `id` were refused, shown in its row; tracked.
    pub fn use_error(&self, id: &str) -> Option<String> {
        self.use_refused.get().filter(|(refused, _)| refused == id).map(|(_, key)| self.word(key))
    }

    // ---- rename ----

    /// Opens the rename form of project `id`; any question before deleting is dropped.
    pub fn start_rename(&self, id: &str) {
        if self.waits() {
            return;
        }
        self.deleting.set(None);
        self.rename_error.set(None);
        self.renaming.set(Some(id.to_string()));
        self.ask_focus(Focus::RenameField);
    }

    pub fn cancel_rename(&self) {
        if self.waits() {
            return;
        }
        if let Some(id) = self.renaming.get_untracked() {
            self.renaming.set(None);
            self.rename_error.set(None);
            self.ask_focus(Focus::RenameButton(id));
        }
    }

    /// The project whose rename form is open; tracked.
    pub fn renaming(&self) -> Option<String> {
        self.renaming.get()
    }

    /// Why the last rename was refused; tracked.
    pub fn rename_error(&self) -> Option<String> {
        self.rename_error.get().map(|key| self.word(key))
    }

    /// Gives project `id` the name `name`; says why where it is refused, and the form stays open. True where it was kept.
    pub fn rename(&self, id: &str, name: &str) -> bool {
        if self.waits() {
            return false;
        }
        self.acted();
        match self.store.rename(id, name) {
            Ok(()) => {
                self.renaming.set(None);
                self.rename_error.set(None);
                self.refresh();
                let kept = self.store.get(id).map(|p| p.name).unwrap_or_default();
                self.say("project-renamed", &kept);
                self.ask_focus(Focus::RenameButton(id.to_string()));
                true
            }
            Err(refused) => {
                self.rename_error.set(Some(refused_key(refused)));
                self.refuse(refused_key(refused));
                self.ask_focus(Focus::RenameField);
                false
            }
        }
    }

    // ---- delete ----

    /// While a project's share links are deleted on the server, every command over the question and the rename form
    /// waits (they would close the question, and the reason it may come to show), the question saying why.
    fn waits(&self) -> bool {
        self.ending.get_untracked()
    }

    /// Asks before deleting project `id`; any rename form is closed.
    pub fn ask_delete(&self, id: &str) {
        if self.waits() || self.store.get(id).is_none() {
            return;
        }
        self.renaming.set(None);
        self.delete_error.set(None);
        self.links_left.set(self.links.live(id));
        self.deleting.set(Some(id.to_string()));
        self.ask_focus(Focus::DeleteSafe);
    }

    /// The project the question is about, while it is asked; tracked.
    pub fn deleting(&self) -> Option<Row> {
        let id = self.deleting.get()?;
        self.rows().into_iter().find(|r| r.id == id)
    }

    /// The question asked before deleting, which says that the project's share links made here stop working too;
    /// tracked.
    pub fn delete_question(&self) -> Option<String> {
        let row = self.deleting()?;
        Some(match self.links_left.get() {
            0 => self.named("project-delete-confirm", &row.name),
            n => self.i18n.tr("project-delete-confirm-links", &Args::new().str("name", row.name).num("count", n as i64)),
        })
    }

    /// The project's share links are being deleted on the server, before it is (tracked): the question waits.
    pub fn ending(&self) -> bool {
        self.ending.get()
    }

    /// What the question says while the project's share links are deleted on the server (tracked): also why Cancel
    /// and Escape wait.
    pub fn ending_status(&self) -> Option<String> {
        self.ending.get().then(|| self.word(if self.waiting.get() { "project-delete-waiting" } else { "project-delete-ending" }))
    }

    /// Why the project was kept: its share links could not be deleted first (tracked).
    pub fn delete_error(&self) -> Option<String> {
        let (name, reason) = self.delete_error.get()?;
        let reason = say(&self.i18n, Units::Metres, &reason);
        let failed = self.i18n.tr("project-delete-links-failed", &Args::new().str("name", name).str("reason", reason));
        Some(self.i18n.tr("project-delete-anyway-offer", &Args::new().str("failed", failed)))
    }

    /// Drops the question, unless the project's links are being deleted (it then waits for them).
    pub fn cancel_delete(&self) {
        if self.waits() {
            return;
        }
        if let Some(id) = self.deleting.get_untracked() {
            self.deleting.set(None);
            self.delete_error.set(None);
            self.ask_focus(Focus::DeleteButton(id));
        }
    }

    /// Deletes the project the question is about, with everything in it. Where share links made here of it still work,
    /// they are deleted on the server first (#221) and the project goes once they are; should one not be, the project
    /// is kept and the question says why. True where the project was deleted by the time this returns (its links, if
    /// any, ended at once); false where nothing was asked, its links are still being deleted or could not be, or the
    /// list could not be changed.
    pub fn confirm_delete(&self) -> bool {
        if self.waits() {
            return false;
        }
        let Some(id) = self.deleting.get_untracked() else { return false };
        self.acted();
        self.delete_error.set(None);
        // Any link listed goes to the server, one this device's clock says has expired too: the server decides.
        if self.links.listed(&id) == 0 {
            return self.delete_now(&id);
        }
        self.ending.set(true);
        let deleted = Rc::new(std::cell::Cell::new(false));
        let (me, kept, told) = (self.me.clone(), id.clone(), deleted.clone());
        self.waiting.set(false);
        let (step_me, step_id) = (self.me.clone(), id.clone());
        let progress = Box::new(move |step: Ending| {
            if let Some(vm) = step_me.upgrade() {
                vm.waiting.set(step == Ending::Waiting);
                vm.links_left.set(vm.links.live(&step_id));
            }
        });
        self.links.end(
            &id,
            progress,
            Box::new(move |answer| {
                let Some(vm) = me.upgrade() else { return };
                vm.ending.set(false);
                vm.waiting.set(false);
                match answer {
                    Ok(()) => told.set(vm.delete_now(&kept)),
                    Err(reason) => {
                        let name = vm.store.get(&kept).map(|p| vm.name_of(&p)).unwrap_or_default();
                        let words = vm.i18n.tr_now(
                            "project-delete-links-failed",
                            &Args::new().str("name", name.clone()).str("reason", say_now(&vm.i18n, Units::Metres, &reason)),
                        );
                        vm.ports.announcer.say(&vm.i18n.tr_now("project-delete-anyway-offer", &Args::new().str("failed", words)));
                        vm.delete_error.set(Some((name, reason)));
                        // Some may have gone before one could not: the question counts what is left.
                        vm.links_left.set(vm.links.live(&kept));
                    }
                }
            }),
        );
        deleted.get()
    }

    /// Whether the question offers to delete the project without ending its share links (tracked): once they could not
    /// be ended from here (signed out, another account, no server), so that a project is never kept for good by them.
    pub fn can_delete_anyway(&self) -> bool {
        self.delete_error.with(Option::is_some)
    }

    /// Deletes the project the question is about although its share links could not be ended: they keep working until
    /// they expire. False where that was not offered.
    pub fn delete_anyway(&self) -> bool {
        if self.waits() || self.delete_error.with_untracked(Option::is_none) {
            return false;
        }
        let Some(id) = self.deleting.get_untracked() else { return false };
        self.acted();
        self.delete_error.set(None);
        self.delete_now(&id)
    }

    /// Deletes project `id` now, with everything in it.
    fn delete_now(&self, id: &str) -> bool {
        self.deleting.set(None);
        let name = self.store.get(id).map(|p| self.name_of(&p)).unwrap_or_default();
        let done = self.store.delete(id, &*self.document);
        self.refresh();
        if done {
            remove_photos(&self.ports.photos, id);
            self.say("project-deleted", &name);
        } else {
            self.ports.announcer.say(&self.i18n.tr_now("project-refused-unusable", &Args::new()));
        }
        self.ask_focus(Focus::Heading);
        done
    }

    // ---- open ----

    /// The address of project `id`'s map.
    pub fn href(&self, id: &str) -> String {
        link("map.html", Some(id))
    }

    /// The address of project `id`'s timeline.
    pub fn timeline_href(&self, id: &str) -> String {
        link("timeline.html", Some(id))
    }

    /// The address of the page that shares project `id` by a link (#221).
    pub fn share_href(&self, id: &str) -> String {
        link("share.html", Some(id))
    }

    /// Remembers project `id` as the one opened last and goes to its map. Nothing where it is not listed.
    pub fn open(&self, id: &str) {
        self.acted();
        if self.store.open(id) {
            self.ports.navigator.go(&self.href(id));
        }
    }
}
