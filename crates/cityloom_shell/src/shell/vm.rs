//! What every page shares: the account menu (units, region, theme), the details
//! and notes sidebars, the notes tabs. What a choice means to the page's own
//! model is reached through a `Target`; what is remembered, and what is said
//! about it, through the ports; the features above the shell through `ShellPorts`.

use std::rc::Rc;

use leptos::prelude::*;

use crate::shell::ports::{Overtaken, ShareItem, ShellPorts, Unforked};
use crate::shell::session::SessionVm;
use crate::sync::SyncVm;
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_text_model::catalogue::{REGIONS, Side};
use cityloom_util_text_model::i18n::{Args, I18n, LANG_KEY, Locale};
use cityloom_util_text_model::units::Units;

use cityloom_util_ports_model::keys::REGION_KEY;
pub const THEME_KEY: &str = "cityloom-theme";
pub const INSPECTOR_KEY: &str = "cityloom-inspector";
pub const NOTES_KEY: &str = "cityloom-notes";
pub const TAB_KEY: &str = "cityloom-notes-tab";

/// The page the shell is for.
pub trait Target {
    fn set_units(&self, units: Units);
    /// Gives the page's model the region, by index into the catalogue, and says
    /// whether it took it.
    fn apply_region(&self, region: usize) -> bool;
    /// The id of the region the page's model now holds.
    fn region_id(&self) -> String;
    /// The project the page is opened in; none for a page outside a project.
    fn project(&self) -> Option<String> {
        None
    }
    /// Whether the region the page holds is part of its design (a street's or junction's drive side), so a page shown
    /// read-only cannot choose it. False where it is only how the page shows things (the map, a bare page).
    fn region_is_design(&self) -> bool {
        false
    }
}

/// The target of a page that has nothing of its own to bind (a junction that cannot be drawn): the menu
/// still works, and what it chooses is kept for the pages that do.
#[derive(Default)]
pub struct Bare {
    region: std::cell::RefCell<String>,
    project: Option<String>,
}

impl Bare {
    /// The target of a bare page opened in `project`.
    pub fn in_project(project: Option<String>) -> Bare {
        Bare { project, ..Bare::default() }
    }
}

impl Target for Bare {
    fn project(&self) -> Option<String> {
        self.project.clone()
    }

    fn set_units(&self, _: Units) {}

    fn apply_region(&self, region: usize) -> bool {
        *self.region.borrow_mut() = REGIONS[region].id.to_string();
        true
    }

    fn region_id(&self) -> String {
        self.region.borrow().clone()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    pub fn word(self) -> &'static str {
        match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    /// The message that names it.
    fn message(self) -> &'static str {
        match self {
            Theme::Light => "theme-light",
            Theme::Dark => "theme-dark",
        }
    }

    fn parse(word: &str) -> Option<Theme> {
        match word {
            "light" => Some(Theme::Light),
            "dark" => Some(Theme::Dark),
            _ => None,
        }
    }
}

/// One choice in the region list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionOption {
    pub id: &'static str,
    pub label: String,
}

/// Whether a page's notes start open when the person has not chosen. Each page says which, by the room it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotesAtStart {
    /// Open (the pages whose notes take no room from a drawing).
    Open,
    /// Open on a screen roomy enough for them beside the drawing, else closed (the map).
    OpenWhenRoomy,
    /// Closed (the street and junction pages, whose notes are a tray under the drawing: its handle stays in view).
    Closed,
}

impl NotesAtStart {
    /// Whether the notes start open, on a screen that is `roomy` or not.
    pub fn open(self, roomy: bool) -> bool {
        match self {
            NotesAtStart::Open => true,
            NotesAtStart::OpenWhenRoomy => roomy,
            NotesAtStart::Closed => false,
        }
    }
}

pub struct ShellVm {
    features: ShellPorts,
    ports: Ports,
    i18n: Rc<I18n>,
    target: Rc<dyn Target>,
    /// The message that names what the details panel holds on this page: `details-details`, `details-places`.
    details_word: &'static str,
    tabs: Vec<String>,
    units: ArcRwSignal<Units>,
    theme: ArcRwSignal<Option<Theme>>,
    system_dark: ArcRwSignal<bool>,
    region: ArcRwSignal<String>,
    session: Rc<SessionVm>,
    sync: Rc<SyncVm>,
    inspector_open: ArcRwSignal<bool>,
    notes_open: ArcRwSignal<bool>,
    tab: ArcRwSignal<String>,
    /// Whether the project's earlier edits were just cleared (the importer changed) and the notice says so.
    edits_cleared: ArcRwSignal<bool>,
    /// The page of the project a copy of a shared design was just forked into, opened to edit, and its name (#223).
    forked: ArcRwSignal<Option<(String, String, Lost)>>,
    /// Whether a fork is being made: its photos are copied later.
    forking: ArcRwSignal<bool>,
    /// Why the last fork failed: a message key, and the photos it counts where it counts some.
    fork_error: ArcRwSignal<Option<(&'static str, usize)>>,
}

/// The photos a fork did not copy: how many, and the message that says so.
type Lost = (&'static str, usize);

/// The arguments of a message that counts `n` photos (ignored by one that counts none).
fn counted(n: usize) -> Args {
    Args::new().num("count", n as i64)
}

/// The message that names a side of the road.
fn side_message(side: Side) -> &'static str {
    match side {
        Side::Left => "drive-left",
        Side::Right => "drive-right",
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The details and notes panels of a page.
pub struct Panels {
    /// The message that names the details panel.
    pub details_word: &'static str,
    /// The ids of the notes' tabs.
    pub tabs: Vec<String>,
    /// Whether the notes start open when the person has not chosen (`NotesAtStart::open`): a page that cannot spare
    /// the room for them on a narrow screen says no.
    pub notes_default_open: bool,
}

impl ShellVm {
    /// The product's version, which the footer shows.
    pub fn share_item(&self) -> ShareItem {
        self.features.share_item
    }

    pub fn version(&self) -> &'static str {
        self.features.version
    }

    /// The shell of a page whose notes have `tabs`, by id. What was chosen on an
    /// earlier visit is restored; the region is given to the page's model.
    #[cfg(any(test, feature = "testing"))]
    pub fn new(
        features: ShellPorts,
        ports: Ports,
        i18n: Rc<I18n>,
        target: Rc<dyn Target>,
        details_word: &'static str,
        tabs: Vec<String>,
        system_dark: bool,
    ) -> Rc<ShellVm> {
        let panels = Panels { details_word, tabs, notes_default_open: true };
        ShellVm::new_with(features, ports, i18n, target, panels, system_dark)
    }

    /// As `new`, for panels that may start with the notes closed.
    pub fn new_with(features: ShellPorts, ports: Ports, i18n: Rc<I18n>, target: Rc<dyn Target>, panels: Panels, system_dark: bool) -> Rc<ShellVm> {
        let Panels { details_word, tabs, notes_default_open } = panels;
        let storage = ports.storage.clone();
        let recall = |k: &str| storage.recall(k);
        let theme = recall(THEME_KEY).as_deref().and_then(Theme::parse);
        let tab = recall(TAB_KEY).filter(|t| tabs.contains(t)).or_else(|| tabs.first().cloned()).unwrap_or_default();
        let inspector_open = recall(INSPECTOR_KEY).as_deref() != Some("closed");
        let notes_open = match recall(NOTES_KEY).as_deref() {
            Some("closed") => false,
            Some("open") => true,
            _ => notes_default_open,
        };
        let session = SessionVm::new(ports.clone(), i18n.clone());
        // The shell builds what every page shares, the sync among it; the other pages reach it through `sync::hub`.
        let sync = SyncVm::new(ports.clone(), i18n.clone(), features.records.clone());
        session.set_sync(sync.clone());
        let vm = ShellVm {
            session,
            sync,
            i18n,
            target,
            details_word,
            tabs,
            units: ArcRwSignal::new(Units::default()),
            theme: ArcRwSignal::new(theme),
            system_dark: ArcRwSignal::new(system_dark),
            region: ArcRwSignal::new(String::new()),
            inspector_open: ArcRwSignal::new(inspector_open),
            notes_open: ArcRwSignal::new(notes_open),
            tab: ArcRwSignal::new(tab),
            edits_cleared: ArcRwSignal::new(false),
            forked: ArcRwSignal::new(None),
            forking: ArcRwSignal::new(false),
            fork_error: ArcRwSignal::new(None),
            features,
            ports,
        };
        vm.take_region(recall(REGION_KEY).as_deref());
        vm.discard_stale_edits();
        Rc::new(vm)
    }

    // ---- edits cleared ----

    /// Clears the edits of the page's project that were made against a network from before the importer changed
    /// (`Stale::discard`) and, when there were any, shows the notice and says so. Nothing is kept: the next
    /// open finds nothing stale. A page in no project discards nothing, nor does a page shown read-only, which changes
    /// nothing: its stale edits, never applied nor sent, wait for the next page that edits the project.
    fn discard_stale_edits(&self) {
        if self.read_only() {
            return;
        }
        let Some(project) = self.target.project() else { return };
        if self.features.stale.discard(&project) > 0 {
            self.edits_cleared.set(true);
            self.ports.announcer.say(&self.say("shell-edits-cleared"));
        }
    }

    /// Whether the notice that earlier edits were cleared is showing.
    pub fn edits_cleared(&self) -> bool {
        self.edits_cleared.get()
    }

    pub fn dismiss_edits_cleared(&self) {
        self.edits_cleared.set(false);
    }

    // ---- language ----

    /// The words, for a view that puts them in the markup.
    pub fn i18n(&self) -> Rc<I18n> {
        self.i18n.clone()
    }

    /// The language in use; a view that reads it is drawn again when it changes.
    pub fn locale(&self) -> Locale {
        self.i18n.locale()
    }

    /// The person chose a language: the words change, it is remembered, the document says which it is in, and
    /// the change is said in the new language. A store that refuses does not stop the switch: it holds for this visit.
    pub fn set_locale(&self, locale: Locale) {
        self.i18n.set(locale);
        self.ports.storage.remember(LANG_KEY, locale.tag());
        self.ports.page.set_lang(locale.tag());
        self.ports.announcer.say(&self.say("lang-announced"));
    }

    fn say(&self, key: &str) -> String {
        self.i18n.tr_now(key, &Args::new())
    }

    /// `href` as a link of this page: one to the map or an editor names the page's project, so it opens there whichever
    /// project another tab opened since, and read-only where this page is (`cityloom_util_ports_model::project_id::link_in`).
    pub fn link(&self, href: &str) -> String {
        cityloom_util_ports_model::project_id::link_in(href, self.target.project().as_deref(), self.read_only())
    }

    /// Whether the page shows its project read-only, by the question asked to give the page's view-models a storage
    /// that keeps nothing (`OpenProject::read_only`: the address says so, or the project is a copy of a shared design,
    /// #221). The top bar then says so.
    pub fn read_only(&self) -> bool {
        let path = self.ports.page.path();
        let search = path.split_once('?').map_or("", |(_, search)| search);
        self.features.project.read_only(self.target.project().as_deref(), search)
    }

    // ---- fork (#223) ----

    /// Whether the page offers to fork its project: it is a copy of a shared design (a project of the person's own
    /// shown with `view=1` is theirs already) not forked from this page yet.
    pub fn can_fork(&self) -> bool {
        self.forked.get_untracked().is_none() && self.target.project().is_some_and(|id| self.features.project.is_copy(&id))
    }

    /// Makes the copy one of the person's projects, to edit (`OpenProject::fork`), and says so; the page then
    /// offers the same page of the new project (`forked`). A failure is said and shown (`fork_error`), a copy gone since
    /// the page offered the fork (another tab's links made room) among them. Once forked, nothing more.
    pub fn fork(self: &Rc<Self>) {
        if self.forked.get_untracked().is_some() || self.forking.get_untracked() {
            return;
        }
        let Some(copy) = self.target.project() else { return };
        self.forking.set(true);
        let me = Rc::downgrade(self);
        self.features.project.fork(
            &self.ports.photos,
            &copy,
            Box::new(move |forked| {
                let Some(vm) = me.upgrade() else { return };
                vm.forking.set(false);
                match forked {
                    // The copy just made is gone: there is nothing to open, and the fork can be made again.
                    Ok(forked) if forked.meanwhile == Some(Overtaken::Deleted) => vm.refuse_fork(("shell-fork-photos-left", forked.photos_lost)),
                    Ok(forked) => {
                        vm.fork_error.set(None);
                        let href = cityloom_util_ports_model::project_id::editable_in(&vm.ports.page.path(), &forked.id);
                        let key = if forked.meanwhile.is_some() { "shell-fork-photos-left" } else { "shell-fork-photos-lost" };
                        let lost = (key, forked.photos_lost);
                        vm.forked.set(Some((href, forked.name.clone(), lost)));
                        let mut said = vm.i18n.tr_now("shell-forked", &Args::new().str("name", forked.name));
                        if forked.photos_lost > 0 {
                            said = format!("{said} {}", vm.i18n.tr_now(key, &counted(forked.photos_lost)));
                        }
                        vm.ports.announcer.say(&said);
                    }
                    Err(refused) => vm.refuse_fork((
                        match refused {
                            Unforked::Gone => "shell-fork-gone",
                            Unforked::NotKept => "shell-fork-failed",
                            Unforked::Newer => "shell-fork-newer",
                        },
                        0,
                    )),
                }
            }),
        );
    }

    /// Says why there is no copy, and keeps it to show.
    fn refuse_fork(&self, why: (&'static str, usize)) {
        self.fork_error.set(Some(why));
        self.ports.announcer.say(&self.i18n.tr_now(why.0, &counted(why.1)));
    }

    /// Whether a fork is being made; tracked.
    pub fn forking(&self) -> bool {
        self.forking.get()
    }

    /// The page of the project just forked, opened to edit; none before.
    pub fn forked(&self) -> Option<String> {
        self.forked.get().map(|(href, _, _)| href)
    }

    /// What the notice of a copy says: how to change the design, then, once forked, that the copy is the person's.
    pub fn fork_note(&self) -> String {
        match self.forked.get() {
            None => self.i18n.tr("shell-fork-intro", &Args::new()),
            Some((_, name, (key, lost))) => {
                let made = self.i18n.tr("shell-forked", &Args::new().str("name", name));
                if lost == 0 {
                    return made;
                }
                format!("{made} {}", self.i18n.tr(key, &counted(lost)))
            }
        }
    }

    /// Why the last fork failed, in the page's language; none after a fork that worked.
    pub fn fork_error(&self) -> Option<String> {
        self.fork_error.get().map(|(key, n)| self.i18n.tr(key, &counted(n)))
    }

    // ---- export ----

    /// Offers the design work of the page's project as a file.
    pub fn export(&self) {
        self.features.export.clone().export();
    }

    // ---- units ----

    pub fn units(&self) -> Units {
        self.units.get()
    }

    pub fn set_units(&self, units: Units) {
        self.units.set(units);
        self.target.set_units(units);
    }

    // ---- region ----

    pub fn regions(&self) -> Vec<RegionOption> {
        REGIONS
            .iter()
            .map(|r| {
                let args = Args::new()
                    .str("region", self.i18n.tr(&format!("region-{}", r.id), &Args::new()))
                    .str("side", self.i18n.tr(side_message(r.drive_side), &Args::new()));
                RegionOption { id: r.id, label: self.i18n.tr("region-label", &args) }
            })
            .collect()
    }

    /// The id of the region the page's model holds.
    pub fn region(&self) -> String {
        self.region.get()
    }

    /// Whether the region cannot be chosen: the page is shown read-only and its region is part of the design
    /// (`Target::region_is_design`: a street's or junction's drive side). A read-only map's region is only how the city
    /// is shown, the person's preference, and stays free.
    pub fn region_locked(&self) -> bool {
        self.read_only() && self.target.region_is_design()
    }

    /// The person chose a region: the page takes it, it is remembered, and said. Where the region is locked
    /// (`region_locked`) the choice is refused like any edit: the refusal is said, the page keeps its own (the menu
    /// shows it again), and the region kept for the other pages is neither written nor announced, so what is kept and
    /// what the page shows never disagree. The menu is disabled there too (`view::bind_region`).
    pub fn choose_region(&self, id: &str) {
        if self.region_locked() {
            self.ports.announcer.say(&self.i18n.tr_now("read-only-refused", &Args::new()));
            self.region.set(self.target.region_id());
            return;
        }
        self.take_region(Some(id));
        self.ports.storage.remember(REGION_KEY, id);
        if let Some(r) = REGIONS.iter().find(|r| r.id == self.target.region_id()) {
            let args = Args::new().str("region", self.say(&format!("region-{}", r.id))).str("side", self.say(side_message(r.drive_side)));
            self.ports.announcer.say(&self.i18n.tr_now("region-announced", &args));
        }
    }

    fn take_region(&self, id: Option<&str>) {
        if let Some(i) = REGIONS.iter().position(|r| Some(r.id) == id) {
            self.target.apply_region(i);
        }
        self.region.set(self.target.region_id());
    }

    // ---- theme ----

    /// The theme in use: the one chosen, or else the system's.
    pub fn theme(&self) -> Theme {
        self.theme.get().unwrap_or(if self.system_dark.get() { Theme::Dark } else { Theme::Light })
    }

    /// The theme the person chose, if they have; the page follows the system until then.
    pub fn chosen_theme(&self) -> Option<Theme> {
        self.theme.get()
    }

    pub fn follow_system(&self, dark: bool) {
        self.system_dark.set(dark);
    }

    pub fn choose_theme(&self, theme: Theme) {
        self.theme.set(Some(theme));
        self.ports.storage.remember(THEME_KEY, theme.word());
        let args = Args::new().str("theme", self.say(theme.message()));
        self.ports.announcer.say(&self.i18n.tr_now("theme-announced", &args));
    }

    /// Syncing the person's work with the server.
    pub fn sync(&self) -> Rc<SyncVm> {
        self.sync.clone()
    }

    /// The sign-in state, which the sign-in menu shows.
    pub fn session(&self) -> Rc<SessionVm> {
        self.session.clone()
    }

    /// The tab shows again or the network returned: sync runs at once.
    pub fn network_back(&self) {
        self.sync.refresh();
        self.session.recheck();
    }

    // ---- sidebars ----

    pub fn inspector_open(&self) -> bool {
        self.inspector_open.get()
    }

    pub fn notes_open(&self) -> bool {
        self.notes_open.get()
    }

    pub fn toggle_inspector(&self) {
        let open = !self.inspector_open.get_untracked();
        self.inspector_open.set(open);
        self.ports.storage.remember(INSPECTOR_KEY, if open { "open" } else { "closed" });
        let args = Args::new().str("what", capitalised(&self.say(self.details_word)));
        self.ports.announcer.say(&self.i18n.tr_now(if open { "details-shown" } else { "details-hidden" }, &args));
    }

    pub fn toggle_notes(&self) {
        let open = !self.notes_open.get_untracked();
        self.notes_open.set(open);
        self.ports.storage.remember(NOTES_KEY, if open { "open" } else { "closed" });
        self.ports.announcer.say(&self.say(if open { "notes-shown" } else { "notes-hidden" }));
    }

    // ---- the notes tabs ----

    #[cfg(any(test, feature = "testing"))]
    pub fn tabs(&self) -> &[String] {
        &self.tabs
    }

    /// The id of the tab showing.
    /// As `tab`, untracked.
    pub fn tab_now(&self) -> String {
        self.tab.get_untracked()
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn tab(&self) -> String {
        self.tab.get()
    }

    /// Shows a tab of the notes, and opens them if they are closed: where the tabs stay in view with the notes closed
    /// (the street page's tray), choosing one is a way to open them.
    pub fn show_tab(&self, id: &str) {
        if self.tabs.iter().any(|t| t == id) {
            self.tab.set(id.to_string());
            self.ports.storage.remember(TAB_KEY, id);
            if !self.notes_open.get_untracked() {
                self.toggle_notes();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::tests::no_features;
    use cityloom_util_ports_model::ports::{FakePage, MemoryStorage, RecordingAnnouncer, Storage, test_ports_with_page};
    use cityloom_util_text_model::i18n::{Args, LANG_KEY};
    use std::cell::{Cell, RefCell};

    struct Page {
        units: Cell<Units>,
        region: RefCell<String>,
        takes: Cell<bool>,
    }

    struct Fake(Rc<Page>);

    impl Target for Fake {
        fn set_units(&self, units: Units) {
            self.0.units.set(units);
        }
        fn apply_region(&self, region: usize) -> bool {
            if self.0.takes.get() {
                *self.0.region.borrow_mut() = REGIONS[region].id.to_string();
            }
            self.0.takes.get()
        }
        fn region_id(&self) -> String {
            self.0.region.borrow().clone()
        }
    }

    struct Rig {
        vm: Rc<ShellVm>,
        page: Rc<Page>,
        said: Rc<RecordingAnnouncer>,
        storage: Rc<MemoryStorage>,
        /// The document the shell tells its language to.
        doc: Rc<FakePage>,
    }

    fn en() -> Rc<I18n> {
        I18n::new(Locale::En, &[crate::shell::RESOURCES])
    }

    fn tabs() -> Vec<String> {
        ["t-space", "t-checks", "t-changes"].map(String::from).to_vec()
    }

    fn new_page() -> Rc<Page> {
        Rc::new(Page { units: Cell::new(Units::Metres), region: RefCell::new("canada".into()), takes: Cell::new(true) })
    }

    /// The ports of a test with an announcer that records, plus the document and the storage.
    fn ports_for_test() -> (Ports, Rc<RecordingAnnouncer>, Rc<MemoryStorage>, Rc<FakePage>) {
        let (mut ports, doc, storage) = test_ports_with_page();
        let said = Rc::new(RecordingAnnouncer::default());
        ports.announcer = said.clone();
        (ports, said, storage, doc)
    }

    fn rig_in_with(locale: Locale, prepare: impl FnOnce(&MemoryStorage)) -> Rig {
        let (ports, said, storage, doc) = ports_for_test();
        prepare(&storage);
        let page = new_page();
        let vm =
            ShellVm::new(no_features(), ports, I18n::new(locale, &[crate::shell::RESOURCES]), Rc::new(Fake(page.clone())), "details-details", tabs(), false);
        Rig { vm, page, said, storage, doc }
    }

    fn rig_with(prepare: impl FnOnce(&MemoryStorage)) -> Rig {
        rig_in_with(Locale::En, prepare)
    }

    fn rig_in(locale: Locale) -> Rig {
        rig_in_with(locale, |_| {})
    }

    fn rig() -> Rig {
        rig_in(Locale::En)
    }

    fn rig_with_blocked_storage() -> Rig {
        rig_in_with(Locale::En, |s| s.blocked(true))
    }

    #[test]
    fn choosing_french_changes_the_locale_remembers_it_sets_the_page_s_lang_and_says_so_in_french() {
        let r = rig();
        r.vm.set_locale(Locale::FrCa);
        assert_eq!(r.vm.locale(), Locale::FrCa);
        assert_eq!(r.storage.recall(LANG_KEY).as_deref(), Some("fr-CA"));
        assert_eq!(*r.doc.lang.borrow(), "fr-CA");
        assert_eq!(r.said.take(), vec!["Langue\u{a0}: français."]);
    }

    #[test]
    fn choosing_english_says_so_in_english() {
        let r = rig_in(Locale::FrCa);
        r.vm.set_locale(Locale::En);
        assert_eq!((r.storage.recall(LANG_KEY).as_deref(), r.doc.lang.borrow().as_str()), (Some("en"), "en"));
        assert_eq!(r.said.take(), vec!["Language: English."]);
    }

    #[test]
    fn the_language_switches_for_the_session_even_when_storage_is_blocked() {
        let r = rig_with_blocked_storage();
        r.vm.set_locale(Locale::FrCa);
        assert_eq!(r.vm.locale(), Locale::FrCa);
        assert_eq!(*r.doc.lang.borrow(), "fr-CA");
    }

    #[test]
    fn the_shell_starts_in_the_language_that_was_detected() {
        let r = rig_in(Locale::FrCa);
        assert_eq!(r.vm.locale(), Locale::FrCa);
    }

    #[test]
    fn announcements_follow_the_language() {
        let r = rig_in(Locale::FrCa);
        r.vm.toggle_notes();
        r.vm.toggle_inspector();
        r.vm.choose_theme(Theme::Dark);
        r.vm.choose_region("united-kingdom");
        assert_eq!(r.said.take(), vec!["Notes masquées.", "Détails masqués.", "Thème sombre.", "Royaume-Uni\u{a0}: la circulation se fait à gauche."]);
    }

    #[test]
    fn the_regions_are_listed_in_the_language() {
        let r = rig_in(Locale::FrCa);
        assert_eq!(r.vm.regions()[1].label, "États-Unis (droite)");
        r.vm.set_locale(Locale::En);
        assert_eq!(r.vm.regions()[1].label, "United States (right)");
    }

    #[test]
    fn every_region_has_a_name_in_both_languages() {
        let i = I18n::new(Locale::FrCa, &[crate::shell::RESOURCES]);
        for r in REGIONS {
            i.tr_now(&format!("region-{}", r.id), &Args::new());
            i.set(Locale::En);
            i.tr_now(&format!("region-{}", r.id), &Args::new());
            i.set(Locale::FrCa);
        }
        assert_eq!(i.missing(), Vec::<String>::new());
    }

    #[test]
    fn units_start_in_metres_and_the_page_is_told_when_they_change() {
        let r = rig();
        assert_eq!(r.vm.units(), Units::Metres);
        r.vm.set_units(Units::Feet);
        assert_eq!((r.vm.units(), r.page.units.get()), (Units::Feet, Units::Feet));
    }

    #[test]
    fn the_regions_are_listed_with_the_side_traffic_keeps() {
        let r = rig();
        let regions = r.vm.regions();
        assert_eq!(regions[0], RegionOption { id: "canada", label: "Canada (right)".into() });
        assert!(regions.iter().any(|o| o.label == "United Kingdom (left)"));
    }

    #[test]
    fn the_region_chosen_before_is_given_to_the_page_without_a_word_said() {
        let r = rig_with(|s| {
            s.remember(REGION_KEY, "germany");
        });
        assert_eq!(r.vm.region(), "germany");
        assert_eq!(r.page.region.borrow().as_str(), "germany");
        assert!(r.said.take().is_empty());
    }

    #[test]
    fn an_unknown_remembered_region_leaves_the_page_s_own() {
        let r = rig_with(|s| {
            s.remember(REGION_KEY, "atlantis");
        });
        assert_eq!(r.vm.region(), "canada");
    }

    #[test]
    fn choosing_a_region_gives_it_to_the_page_remembers_it_and_says_which_side() {
        let r = rig();
        r.vm.choose_region("united-kingdom");
        assert_eq!(r.vm.region(), "united-kingdom");
        assert_eq!(r.storage.recall(REGION_KEY).as_deref(), Some("united-kingdom"));
        assert_eq!(r.said.take(), vec!["United Kingdom: traffic keeps left."]);
    }

    #[test]
    fn a_region_the_page_refuses_is_not_shown_as_chosen() {
        let r = rig();
        r.page.takes.set(false);
        r.vm.choose_region("germany");
        assert_eq!(r.vm.region(), "canada");
    }

    #[test]
    fn the_theme_follows_the_system_until_one_is_chosen() {
        let r = rig();
        assert_eq!((r.vm.theme(), r.vm.chosen_theme()), (Theme::Light, None));
        r.vm.follow_system(true);
        assert_eq!(r.vm.theme(), Theme::Dark);
        r.vm.choose_theme(Theme::Light);
        r.vm.follow_system(true);
        assert_eq!((r.vm.theme(), r.vm.chosen_theme()), (Theme::Light, Some(Theme::Light)));
        assert_eq!(r.storage.recall(THEME_KEY).as_deref(), Some("light"));
        assert_eq!(r.said.take(), vec!["Light theme."]);
    }

    #[test]
    fn a_theme_chosen_before_is_restored_and_a_junk_one_is_not() {
        let r = rig_with(|s| {
            s.remember(THEME_KEY, "dark");
        });
        assert_eq!(r.vm.chosen_theme(), Some(Theme::Dark));
        let r = rig_with(|s| {
            s.remember(THEME_KEY, "purple");
        });
        assert_eq!(r.vm.chosen_theme(), None);
    }

    #[test]
    fn the_sidebars_are_open_at_first_and_toggling_remembers_and_says() {
        let r = rig();
        assert!(r.vm.inspector_open() && r.vm.notes_open());
        r.vm.toggle_inspector();
        assert!(!r.vm.inspector_open());
        assert_eq!(r.storage.recall(INSPECTOR_KEY).as_deref(), Some("closed"));
        r.vm.toggle_inspector();
        r.vm.toggle_notes();
        assert!(!r.vm.notes_open());
        r.vm.toggle_notes();
        assert_eq!(r.storage.recall(NOTES_KEY).as_deref(), Some("open"));
        assert_eq!(r.said.take(), vec!["Details hidden.", "Details shown.", "Notes hidden.", "Notes shown."]);
    }

    fn rig_notes(default_open: bool, prepare: impl FnOnce(&MemoryStorage)) -> Rig {
        let (ports, said, storage, doc) = ports_for_test();
        prepare(&storage);
        let page = new_page();
        let vm = ShellVm::new_with(
            no_features(),
            ports,
            en(),
            Rc::new(Fake(page.clone())),
            Panels { details_word: "details-details", tabs: tabs(), notes_default_open: default_open },
            false,
        );
        Rig { vm, page, said, storage, doc }
    }

    #[test]
    fn where_the_notes_start_open_follows_the_page() {
        assert!(NotesAtStart::Open.open(false) && NotesAtStart::Open.open(true));
        assert!(!NotesAtStart::OpenWhenRoomy.open(false) && NotesAtStart::OpenWhenRoomy.open(true));
        assert!(!NotesAtStart::Closed.open(false) && !NotesAtStart::Closed.open(true), "the street and junction pages' trays start closed to their handles");
    }

    #[test]
    fn choosing_a_tab_while_the_notes_are_closed_opens_them_on_it() {
        // The street page's notes are a tray whose tabs stay in view when it is closed: a tab is a way to open it.
        let r = rig_notes(false, |_| {});
        r.said.take();
        r.vm.show_tab("t-checks");
        assert!(r.vm.notes_open());
        assert_eq!(r.vm.tab(), "t-checks");
        assert_eq!(r.storage.recall(NOTES_KEY).as_deref(), Some("open"));
        assert_eq!(r.said.take(), vec!["Notes shown."]);
        r.vm.show_tab("t-changes");
        assert!(r.said.take().is_empty(), "already open: nothing more is said");
    }

    #[test]
    fn on_a_screen_too_narrow_for_them_the_notes_start_closed_until_the_person_has_chosen() {
        let r = rig_notes(false, |_| {});
        assert!(!r.vm.notes_open() && r.vm.inspector_open());
        r.vm.toggle_notes();
        assert!(r.vm.notes_open());
        assert_eq!(r.storage.recall(NOTES_KEY).as_deref(), Some("open"));
    }

    #[test]
    fn what_the_person_chose_before_wins_over_the_default_either_way() {
        let r = rig_notes(false, |s| {
            s.remember(NOTES_KEY, "open");
        });
        assert!(r.vm.notes_open(), "opened on an earlier visit, so open");
        let r = rig_notes(true, |s| {
            s.remember(NOTES_KEY, "closed");
        });
        assert!(!r.vm.notes_open());
    }

    #[test]
    fn a_sidebar_closed_before_stays_closed() {
        let r = rig_with(|s| {
            s.remember(INSPECTOR_KEY, "closed");
            s.remember(NOTES_KEY, "closed");
        });
        assert!(!r.vm.inspector_open() && !r.vm.notes_open());
    }

    #[test]
    fn the_left_sidebar_is_named_for_what_the_page_puts_in_it() {
        let (ports, said, _, _) = ports_for_test();
        let vm = ShellVm::new(no_features(), ports, en(), Rc::new(Fake(new_page())), "details-places", vec![], false);
        vm.toggle_inspector();
        assert_eq!(said.take(), vec!["Places hidden."]);
    }

    #[test]
    fn the_first_tab_shows_until_another_is_chosen_and_the_choice_is_remembered() {
        let r = rig();
        assert_eq!(r.vm.tab(), "t-space");
        r.vm.show_tab("t-checks");
        assert_eq!(r.vm.tab(), "t-checks");
        assert_eq!(r.storage.recall(TAB_KEY).as_deref(), Some("t-checks"));
        r.vm.show_tab("t-nothing");
        assert_eq!(r.vm.tab(), "t-checks");
        let r2 = rig_with(|s| {
            s.remember(TAB_KEY, "t-changes");
        });
        assert_eq!(r2.vm.tab(), "t-changes");
        let r3 = rig_with(|s| {
            s.remember(TAB_KEY, "t-gone");
        });
        assert_eq!(r3.vm.tab(), "t-space");
    }

    #[test]
    fn a_page_with_nothing_of_its_own_to_bind_still_has_the_menu_and_keeps_what_is_chosen() {
        let (ports, _, storage, _) = ports_for_test();
        storage.remember(REGION_KEY, "united-kingdom");
        let vm = ShellVm::new(no_features(), ports, en(), Rc::new(Bare::default()), "details-details", tabs(), false);
        assert_eq!(vm.region(), "united-kingdom");
        vm.set_units(Units::Feet);
        assert_eq!(vm.units(), Units::Feet);
        vm.choose_region("germany");
        assert_eq!(vm.region(), "germany");
        assert_eq!(storage.recall(REGION_KEY).as_deref(), Some("germany"));
    }
}
