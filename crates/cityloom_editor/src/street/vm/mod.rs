//! The street page's view-model: the street being edited, what is said when it
//! changes, and keeping what is made in the city. The views read its view and
//! send it what the person does.

pub mod add_menu;
pub mod areas;
pub mod claims;
pub mod compare;
pub mod eye;
pub mod home;
pub mod impact;
pub mod keys;
pub mod level;
pub mod osm_source;
pub mod plan;
pub mod row;
pub mod text;
pub mod transform;
pub mod watch;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use leptos::prelude::*;

use crate::shared::catalogue::Side;
use crate::shared::catalogue::{KINDS, StreetClass};
use crate::shared::core::{Core, Presents};
use crate::shared::i18n::{Args, I18n};
use crate::shared::keeper::Keeper;
use crate::shared::ports::Ports;
use crate::shared::said::{Said, say_now};
use crate::shared::scenarios::{ScenarioHost, ScenarioPage, ScenarioState, ScenarioStore, scenario_actions};
use crate::shared::units::Units;
use crate::street::model::CalmingKindExt;
use crate::street::model::{
    CalmingKind, CalmingRefusal, CurbRefusal, Editor, GreenForm, GreenRefusal, Pick, Segment, StopKind, Street, StripCell, Subject, Template, TreeSize, Use,
    View, ZoneEnd, ZoneRefusal,
};
use crate::street::vm::add_menu::{Entry, Item, Topic};
use crate::street::vm::areas::{AreaCheck, StreetAreas};
use crate::street::vm::home::StreetHome;
use crate::street::vm::impact::{Cause, Impact, Input};
use crate::street::vm::level::Level;
use crate::street::vm::osm_source::{OsmSource, osm_source};
use crate::street::vm::row::{CurbRow, Row, StopRow};
use crate::sync::model::{Change, Origin};
use cityloom_model::SourceWay;

impl Presents for Editor {
    type View = View;
    fn present(&self) -> View {
        self.view()
    }
}

/// A step of the details panel's path: the level it shows, worded, and whether it is the level shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    pub level: Level,
    pub label: String,
    pub current: bool,
}

/// One choice of the Speed limit control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeedOption {
    pub kmh: Option<u16>,
    pub label: String,
    pub selected: bool,
    /// The choice "Same as the street", offered where the street has several zones.
    pub street: bool,
}

pub struct StreetVm {
    core: Core<Editor>,
    ports: Ports,
    i18n: Rc<I18n>,
    keeper: Option<Rc<Keeper>>,
    home: Option<Rc<dyn StreetHome>>,
    /// The areas whose outline holds the street, read when the page opened.
    areas: Rc<dyn StreetAreas>,
    /// The kind picked for the free stretch (side, start) chosen on a stops row; another stretch starts from the kind
    /// that fits there.
    stop_pick: ArcRwSignal<Option<(Side, i32, StopKind)>>,
    /// The kind the raised element about to be added starts as.
    calming_pick: ArcRwSignal<CalmingKind>,
    calming_first_pick: ArcRwSignal<Side>,
    /// Whether the drag under way is a drag of a raised element (any gesture is under way, but only this one moves it).
    calming_drag: Cell<bool>,
    /// The shelter ticked for the chosen free stretch, which the stop added there starts with.
    stop_shelter_pick: ArcRwSignal<Option<(Side, i32, bool)>>,
    /// The name typed for the chosen free stretch, which the stop added there starts with.
    stop_name_pick: ArcRwSignal<Option<(Side, i32, String)>>,
    /// The level of the details panel the person reached last (see `level`).
    asked: ArcRwSignal<Level>,
    /// The plan's keyboard point, from the plan's left end: outside the history, like the pick.
    point: ArcRwSignal<i32>,
    /// Where the keyboard's extension of the pick started (Shift with a key), until another key moves the point.
    extend_from: Cell<Option<i32>>,
    /// Whether the keyboard point has moved on its own since the stretch was last picked: its words are then where it is.
    point_alone: ArcRwSignal<bool>,
    goal: crate::shared::goals::GoalChoice,
    /// Whether the Checks tab shows its passing checks.
    passes: crate::shared::check_fold::PassFold,
    /// What the last change did to the street, as shown.
    impact: ArcRwSignal<Option<Impact>>,
    /// What the last change did, waiting for the edits to settle, and the timer that shows it.
    impact_pending: RefCell<Option<Impact>>,
    impact_timer: Cell<Option<u32>>,
    /// The street's scenarios and which design is shown (the baseline when the page opens).
    scenarios: ScenarioState,
    /// Whether the street keeps scenarios: it is a street of the city with a key of its own.
    offers_scenarios: bool,
    /// The design shown as last opened or kept: a write of the same design changes nothing (choosing a piece asks the
    /// keeper to write too), so where it finds the scenario gone no change was lost.
    kept_design: RefCell<Street>,
    /// The ways of the kept network, read from the home the first time the OpenStreetMap section is asked.
    source_ways: RefCell<Option<Rc<Vec<SourceWay>>>>,
    /// The street as imported, worked out once when the page opened: the Before its claims are made against. None for a
    /// street that is not of the city, which offers no claim.
    today: Option<(View, Street)>,
    /// The same street to look at from the sidewalk, which follows the time of day the page shows (`eye`).
    today_editor: Option<Editor>,
    /// The headline claims chosen for the design shown, as the city keeps them (`shared::claims_page`).
    claims: crate::shared::claims_page::ClaimsState,
    me: Weak<StreetVm>,
}

/// How long after the last change the summary of it is shown, in milliseconds.
const IMPACT_DELAY_MS: u32 = 600;

/// The street before an edit: its class, what the summary of the edit is compared with, and the pick.
struct Before {
    class: StreetClass,
    input: Input,
    pick: Pick,
}

impl StreetVm {
    /// A street to edit, saying what it says in the language of `i18n` (the one
    /// instance the shell switches). With a `home` in the city, what is made
    /// is written back to it; otherwise it is a sandbox. `areas` are the areas
    /// whose outline holds the street.
    pub fn new(ports: Ports, i18n: Rc<I18n>, street: Editor, home: Option<Rc<dyn StreetHome>>, areas: Rc<dyn StreetAreas>) -> Rc<StreetVm> {
        let offers_scenarios = home.as_ref().is_some_and(|h| h.record().is_some());
        let scenarios = ScenarioState::default();
        if let Some(h) = &home {
            scenarios.list(h.scenarios());
        }
        let goal = crate::shared::goals::GoalChoice::new(ports.storage.clone());
        let today_editor = home.as_ref().and_then(|h| h.street_editor_today());
        let today = today_editor.as_ref().map(|e| (e.view(), e.snapshot()));
        let vm = Rc::new_cyclic(|me: &std::rc::Weak<StreetVm>| {
            let keeper = home.is_some().then(|| {
                let (keep, told) = (me.clone(), me.clone());
                Keeper::new(
                    ports.scheduler.clone(),
                    move || keep.upgrade().is_some_and(|vm| vm.keep_now()),
                    move || {
                        if let Some(vm) = told.upgrade() {
                            vm.ports.announcer.say(&vm.i18n.tr_now("not-kept", &Args::new()));
                        }
                    },
                )
            });
            StreetVm {
                kept_design: RefCell::new(street.snapshot()),
                core: Core::new(street),
                ports,
                i18n,
                keeper,
                home,
                areas,
                stop_pick: ArcRwSignal::new(None),
                calming_pick: ArcRwSignal::new(CalmingKind::Table),
                calming_first_pick: ArcRwSignal::new(Side::Right),
                calming_drag: Cell::new(false),
                stop_shelter_pick: ArcRwSignal::new(None),
                stop_name_pick: ArcRwSignal::new(None),
                asked: ArcRwSignal::new(Level::Street),
                point: ArcRwSignal::new(0),
                extend_from: Cell::new(None),
                point_alone: ArcRwSignal::new(false),
                goal,
                passes: Default::default(),
                impact: ArcRwSignal::new(None),
                impact_pending: RefCell::new(None),
                impact_timer: Cell::new(None),
                scenarios,
                offers_scenarios,
                source_ways: RefCell::new(None),
                today,
                today_editor,
                claims: Default::default(),
                me: me.clone(),
            }
        });
        vm.reload_claims(None);
        vm
    }

    /// The words of the page, in the language the shell has chosen.
    pub fn i18n(&self) -> &Rc<I18n> {
        &self.i18n
    }

    /// The project the street is edited in; none outside a project.
    pub fn project(&self) -> Option<String> {
        self.ports.storage.project()
    }

    /// `href` to another page of the street's project (`shared::project_id::link_for`): read-only where this one is.
    pub fn link(&self, href: &str) -> String {
        crate::shared::project_id::link_for(href, &*self.ports.storage)
    }

    /// Whether the street is shown read-only (`Storage::read_only`): every edit is refused and said, and nothing is
    /// kept; choosing and looking go on. The page offers no edit then.
    pub fn read_only(&self) -> bool {
        self.ports.storage.read_only()
    }

    /// The message the hint under the drawing says when the keyboard is in it: every key it names, or, shown
    /// read-only, only the arrows that choose (the others are refused).
    pub fn focus_hint_key(&self) -> &'static str {
        if self.read_only() { "st-focus-hint-read-only" } else { "st-focus-hint" }
    }

    /// Says so, and is true, when the street is shown read-only: the command that asks makes no edit.
    fn refuse_read_only(&self) -> bool {
        let read_only = self.read_only();
        if read_only {
            self.say_now_key("read-only-refused");
        }
        read_only
    }

    // ---- what the views read ----

    /// The view, which a view that reads it draws again when the street changes.
    pub fn view(&self) -> Rc<View> {
        self.core.view()
    }

    /// The same, for a command: nothing is watched.
    pub fn view_now(&self) -> Rc<View> {
        self.core.view_now()
    }

    /// How the street stands against each area it is inside, as it is now: drawn again when the street is edited.
    pub fn area_checks(&self) -> Vec<AreaCheck> {
        self.core.version().track();
        self.findings()
    }

    /// The same, for a command: nothing is watched.
    fn findings(&self) -> Vec<AreaCheck> {
        self.findings_for(&self.core.read(|e| e.snapshot()))
    }

    /// How `street` (this one, or a copy of it with an edit tried on it) stands against each area the page's street
    /// is inside.
    fn findings_for(&self, street: &Street) -> Vec<AreaCheck> {
        self.areas.checks(street)
    }

    pub fn units(&self) -> Units {
        self.core.units()
    }

    pub fn units_now(&self) -> Units {
        self.core.units_now()
    }

    pub fn version(&self) -> RwSignal<u32> {
        self.core.version()
    }

    pub fn read<R>(&self, f: impl FnOnce(&Editor) -> R) -> R {
        self.core.read(f)
    }

    /// What the OpenStreetMap section says of piece `uid` of the design shown: the piece of the selected stretch's
    /// section, else of the base, as the street is shown. None for a piece it has none of. The kept network's ways
    /// are read once per page load; without a home (the sample street) there are none.
    pub fn osm_source(&self, uid: u32) -> Option<OsmSource> {
        let (street, zone) = self.core.read(|e| (e.snapshot(), e.zone()));
        let holds = |section: &[Segment]| section.iter().any(|p| p.uid == uid);
        let sections = street.sections();
        let section = sections.get(zone).copied().filter(|s| holds(s)).or_else(|| Some(street.segments.as_slice()).filter(|s| holds(s)))?;
        let ways = Rc::clone(self.source_ways.borrow_mut().get_or_insert_with(|| Rc::new(self.home.as_ref().map(|h| h.source_ways()).unwrap_or_default())));
        let piece = section.iter().find(|p| p.uid == uid)?;
        Some(osm_source(piece, &street, &ways))
    }

    // ---- what the views do ----

    pub fn set_units(&self, units: Units) {
        self.core.set_units(units);
    }

    /// Every change of the editor goes through here: an edit that chose a piece the section did not have (one just
    /// added) shows it in the details panel. The commands that add to a strip ask for their level themselves (see
    /// `level::new_piece` for why a strip is not read here).
    ///
    /// Shown read-only, whatever `f` did to the street's history is put back (what is chosen and shown stays), the
    /// refusal is said and there is no result (None), so nothing announces or records an edit: the commands refuse
    /// first, and this holds for any change that reaches the editor some other way.
    fn core_edit<R>(&self, f: impl FnOnce(&mut Editor) -> R) -> Option<R> {
        let before = self.view_now();
        let r = if self.read_only() {
            let (r, put_back) = self.core.edit(|e| {
                let kept = e.clone();
                let r = f(e);
                let put_back = !e.same_history(&kept);
                if put_back {
                    *e = kept;
                }
                (r, put_back)
            });
            if put_back {
                self.refuse_read_only();
                return None;
            }
            r
        } else {
            self.core.edit(f)
        };
        if level::new_piece(&before, &self.view_now()).is_some() {
            self.ask(Level::Piece);
        }
        Some(r)
    }

    /// Changes the street, tells whatever watches it, and sees that it is kept. Shown read-only, a change that reached
    /// the street's history is refused (`core_edit`) and `R::default()` (false, none) is returned.
    pub fn edit<R: Default>(&self, f: impl FnOnce(&mut Editor) -> R) -> R {
        let Some(r) = self.core_edit(f) else { return R::default() };
        self.touch();
        r
    }

    /// Sees that the street is kept a moment after the last change; nothing is kept while it is shown read-only.
    fn touch(&self) {
        if let Some(k) = self.keeper.as_ref().filter(|_| !self.read_only()) {
            k.touch();
            self.watch_claims();
        }
    }

    /// An edit the person made: announced by what it was and how the pieces
    /// stand. A refused edit says nothing; shown read-only, it says so.
    pub fn apply(&self, f: impl FnOnce(&mut Editor) -> bool) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let before = self.before();
        let done = self.edit(f);
        if done {
            self.say_edit(&before);
        }
        done
    }

    /// A change that is not announced, as each step of a drag is.
    pub fn quiet<R: Default>(&self, f: impl FnOnce(&mut Editor) -> R) -> R {
        self.edit(f)
    }

    /// The planning goal chosen (#72): it marks checks and lists measures, and changes nothing in the street.
    pub fn goal(&self) -> &crate::shared::goals::GoalChoice {
        &self.goal
    }

    /// Whether the Checks tab shows its passing checks (folded at first, not remembered).
    pub fn passes(&self) -> &crate::shared::check_fold::PassFold {
        &self.passes
    }

    /// The level the details panel shows: the one the person reached last while something is chosen there, else the
    /// nearest above it that has (`level::shown`). Watched.
    pub fn level(&self) -> Level {
        let asked = self.asked.get();
        level::shown(asked, &self.view())
    }

    /// The path to the level shown, from the street down, worded; the last step is the current one. Watched.
    pub fn path(&self) -> Vec<Crumb> {
        let v = self.view();
        let shown = level::shown(self.asked.get(), &v);
        let steps = level::path(shown, &v);
        let last = steps.len().saturating_sub(1);
        let units = self.units();
        steps
            .into_iter()
            .enumerate()
            .map(|(i, (level, said))| Crumb { level, label: crate::shared::said::say(&self.i18n, units, &said), current: i == last })
            .collect()
    }

    /// Shows a level of the details panel, from its path; what is chosen stays chosen. The Street step also picks the
    /// whole street.
    pub fn show_level(&self, level: Level) {
        self.ask(level);
        if level == Level::Street {
            self.pick_whole();
        }
    }

    fn ask(&self, level: Level) {
        if self.asked.get_untracked() != level {
            self.asked.set(level);
        }
    }

    /// A command that added a thing to a strip, which is then the chosen one: its level shows when it was added.
    fn added(&self, level: Level, done: bool) -> bool {
        if done {
            self.ask(level);
        }
        done
    }

    /// A selection the person made, announced by what is selected. Pressing a piece shows its details; letting go of
    /// the selection shows the street again.
    pub fn select(&self, uid: Option<u32>) {
        if uid.is_some() {
            self.ask(Level::Piece);
        }
        self.edit(|e| e.select(uid));
        self.say_selection();
    }

    pub fn select_relative(&self, delta: i32) {
        self.ask(Level::Piece);
        self.edit(|e| e.select_relative(delta));
        self.say_selection();
    }

    /// The end of a gesture: kept when `commit`, and announced as an edit if it
    /// changed anything.
    pub fn end_gesture(&self, commit: bool) {
        if commit {
            let before = self.before();
            if self.edit(|e| e.end_gesture()) {
                self.say_edit(&before);
            }
        } else {
            self.edit(|e| e.cancel_gesture());
        }
    }

    pub fn undo(&self) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let before = self.before();
        let done = self.edit(|e| e.undo());
        if done {
            let said = text::undone_text(&self.view_now(), &self.i18n, self.units_now());
            let said = self.with_class_note(said, &before);
            self.ports.announcer.say(&self.with_pick_note(said, before.pick));
            self.record(Cause::Undo, &before);
        }
        done
    }

    pub fn redo(&self) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let before = self.before();
        let done = self.edit(|e| e.redo());
        if done {
            let said = text::redone_text(&self.view_now(), &self.i18n, self.units_now());
            let said = self.with_class_note(said, &before);
            self.ports.announcer.say(&self.with_pick_note(said, before.pick));
            self.record(Cause::Redo, &before);
        }
        done
    }

    pub fn reset(&self) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let before = self.before();
        let done = self.edit(|e| e.reset());
        if done {
            let said = self.with_class_note(text::started_over(&self.i18n), &before);
            self.ports.announcer.say(&self.with_pick_note(said, before.pick));
            self.record(Cause::StartOver, &before);
        }
        done
    }

    /// Lays the selected zone out as a street template, or says why it cannot (and changes nothing).
    pub fn apply_template(&self, template: Template) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let before = self.before();
        let Some(result) = self.core_edit(|e| e.apply_template(template)) else { return false };
        match result {
            Ok(report) => {
                self.touch();
                self.say_edit(&before);
                if let Some(said) = text::template_report(&self.i18n, self.units_now(), &report) {
                    self.ports.announcer.say(&said);
                }
                true
            }
            Err(refusal) => {
                self.ports.announcer.say(&text::template_refused(&self.i18n, self.units_now(), template, refusal));
                false
            }
        }
    }

    /// Arranges the roadway as an Atlas measure, or says it does not suit.
    pub fn apply_measure(&self, code: &str) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let before = self.before();
        let done = self.edit(|e| e.apply_measure(code));
        if done {
            self.say_edit(&before);
        } else {
            self.ports.announcer.say(&text::measure_refused(&self.i18n));
        }
        done
    }

    // ---- sections along the street ----

    /// A section edit the person made: announced like any edit, and a refusal is said in the page's words and changes
    /// nothing.
    fn zone_edit(&self, f: impl FnOnce(&mut Editor) -> Result<(), ZoneRefusal>) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let before = self.before();
        let Some(result) = self.core_edit(f) else { return false };
        match result {
            Ok(()) => {
                self.touch();
                self.say_edit(&before);
                true
            }
            Err(refusal) => {
                self.ports.announcer.say(&text::zone_refused(&self.i18n, self.units_now(), refusal));
                false
            }
        }
    }

    /// Chooses a section for the editor-backed controls that still operate on sections. A missing or cut-off section
    /// is left alone; sections are not a level of the details panel.
    pub fn select_zone(&self, zone: usize) {
        self.edit(|e| e.select_zone(zone));
    }

    /// The zone `delta` places along from the selected one, if there is one.
    pub fn select_zone_relative(&self, delta: i32) {
        let target = self.view_now().zones.selected as i64 + delta as i64;
        if let Ok(zone) = usize::try_from(target) {
            self.select_zone(zone);
        }
    }

    /// The first zone, or the last one that is not cut off (Home and End).
    pub fn select_zone_edge(&self, last: bool) {
        let zones = &self.view_now().zones.zones;
        let target = if last { zones.iter().rev().find(|z| !z.cut_off).map(|z| z.index) } else { Some(0) };
        if let Some(zone) = target {
            self.select_zone(zone);
        }
    }

    #[cfg(test)]
    pub fn split_zone(&self, at_mm: Option<i32>) -> bool {
        self.zone_edit(|e| e.split_zone(at_mm))
    }

    /// Moves the selected zone's start by `delta_mm`, saying why when it cannot.
    #[cfg(test)]
    pub fn nudge_boundary(&self, delta_mm: i32) -> bool {
        let view = self.view_now();
        let Some(from) = view.zones.zones.get(view.zones.selected).map(|z| z.from_mm) else { return false };
        self.move_boundary(from + delta_mm)
    }

    #[cfg(test)]
    pub fn move_boundary(&self, to_mm: i32) -> bool {
        self.zone_edit(|e| e.move_boundary(to_mm))
    }

    /// Starts a drag of a boundary. False, with the reason said, while another drag (of a boundary or a curbside use)
    /// is under way: then nothing is dragged and `end_boundary_drag` is not to be called.
    pub fn begin_boundary_drag(&self) -> bool {
        if self.refuse_read_only() || self.refuse_while_dragging() {
            return false;
        }
        self.edit(|e| e.begin_gesture());
        true
    }

    /// One step of a drag of the boundary: shown, not announced.
    #[cfg(test)]
    pub fn drag_boundary_to(&self, to_mm: i32) {
        self.quiet(|e| e.move_boundary(to_mm).is_ok());
    }

    /// The end of a boundary drag: kept as one edit, and announced, when `commit`.
    pub fn end_boundary_drag(&self, commit: bool) {
        self.end_gesture(commit);
    }

    // ---- the rows along the street: curbside uses and transit stops ----

    /// An edit of a row the person made: announced like any edit; a refusal is said in the words of what was edited
    /// and changes nothing.
    fn row_edit(&self, subject: Subject, f: impl FnOnce(&mut Editor) -> Result<(), CurbRefusal>) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let before = self.before();
        let Some(result) = self.core_edit(f) else { return false };
        match result {
            Ok(()) => {
                self.touch();
                self.say_edit(&before);
                true
            }
            Err(refusal) => {
                self.say_refusal(subject, refusal);
                false
            }
        }
    }

    /// The topic the Add a piece menu opens on: that of what the details panel shows. For an event handler: nothing is
    /// watched.
    pub fn add_menu_opening(&self) -> Topic {
        let v = self.view_now();
        add_menu::opening_topic(level::shown(self.asked.get_untracked(), &v), &v)
    }

    /// A topic's items, each with the reason it cannot be added to the street as it is, if any. Watched.
    pub fn add_entries(&self, topic: Topic) -> Vec<Entry> {
        add_menu::entries(&self.view(), topic)
    }

    /// The items whose name in the page's language holds `query`, in topic order. Watched (the street and the language).
    pub fn add_search(&self, query: &str) -> Vec<Entry> {
        add_menu::search(&self.view(), &self.i18n, query)
    }

    /// Adds the item where the menu has always added it: a piece after the selected one, a stop or traffic calming
    /// element into the chosen free stretch of its row, a green element at the first free place along the street. An
    /// item that cannot be added to the street as it is adds nothing and says why.
    pub fn add_item(&self, item: Item) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let v = self.view_now();
        if let Some(reason) = item.run().unavailable(&v) {
            self.ports.announcer.say(&say_now(&self.i18n, self.units_now(), &reason));
            return false;
        }
        match item {
            Item::Piece(k) => {
                let at = add_menu::insert_index(&v);
                self.apply(|e| e.add(k, at) != 0)
            }
            Item::Stop(k) => {
                self.pick_stop_kind(k);
                self.add_stop(k, crate::standards::model::stop_min_mm())
            }
            Item::Calming(k) => {
                self.pick_calming_kind(k);
                self.add_calming(k, k.default_mm())
            }
            Item::Green(k) => self.add_green_clear(GreenForm::new(k)),
        }
    }

    /// Says how many items the search matches.
    pub fn say_matches(&self, count: usize) {
        self.ports.announcer.say(&self.i18n.tr_now("add-matches", &Args::new().num("count", count as i64)));
    }

    fn say_refusal(&self, subject: Subject, refusal: CurbRefusal) {
        self.ports.announcer.say(&say_now(&self.i18n, self.units_now(), &refusal.said_for(subject)));
    }

    fn say_now_key(&self, key: &str) {
        self.ports.announcer.say(&self.i18n.tr_now(key, &Args::new()));
    }

    /// The chosen cell of the row's strips: its side, the thing in it (an index into the street's list), if any, and
    /// where it starts.
    fn chosen<R: Row>(&self) -> Option<(Side, Option<usize>, i32)> {
        let v = self.view_now();
        R::strips(&v).sides.iter().find_map(|s| {
            let c = s.cells.get(s.selected?)?;
            Some((s.side, c.instance(), c.start_mm()))
        })
    }

    /// Where a thing `length_mm` long added in the chosen free stretch of a row starts, `gap_from_mm` being where that
    /// stretch starts (`start_of_pick_in`).
    fn start_in_gap<R: Row>(&self, gap_from_mm: i32, length_mm: i32) -> i32 {
        let v = self.view_now();
        let gap_to_mm = R::strips(&v).sides.iter().find_map(|s| s.cells.get(s.selected?)).map_or(gap_from_mm, |c| c.end_mm());
        self.start_of_pick_in((gap_from_mm, gap_to_mm), length_mm)
    }

    /// Where a thing `length_mm` long added in the free stretch `gap` (anchored) starts on the plan's left: at the
    /// start of the picked stretch (its left end) when that lies in the free stretch, else at the free stretch's own
    /// left end. Anchored at the last end, a thing starting at a left end runs from `length_mm` before it.
    fn start_of_pick_in(&self, gap: (i32, i32), length_mm: i32) -> i32 {
        let (pick, end) = self.read(|e| (e.pick(), e.anchor_end()));
        let (gap_left, pick_left) = match (end, pick) {
            (ZoneEnd::First, Pick::Stretch { from_mm, .. }) => (gap.0, Some(from_mm)),
            (ZoneEnd::Last, Pick::Stretch { to_mm, .. }) => (gap.1 - length_mm, Some(to_mm - length_mm)),
            (ZoneEnd::First, Pick::Whole) => (gap.0, None),
            (ZoneEnd::Last, Pick::Whole) => (gap.1 - length_mm, None),
        };
        pick_left.filter(|&start| gap.0 <= start && start < gap.1).unwrap_or(gap_left)
    }

    /// Chooses cell `cell` of `side`'s strip, announcing it. A cell that is not there is left alone.
    pub fn select_cell<R: Row>(&self, side: Side, cell: usize) {
        // The drag moves the chosen thing: choosing another would move that one instead.
        if self.core.read(|e| e.dragging()) {
            return;
        }
        let v = self.view_now();
        let Some(s) = R::strips(&v).sides.iter().find(|s| s.side == side) else { return };
        let Some(c) = s.cells.get(cell) else { return };
        let at = c.start_mm();
        self.ask(R::LEVEL);
        self.edit(|e| R::select(e, side, at));
        self.ports.announcer.say(&text::cell_text(R::CELL_KEY, s, cell, &self.i18n, self.units_now()));
    }

    /// The cell `delta` places along from the chosen one on `side` (the first, or the last going back, when none is).
    pub fn select_cell_relative<R: Row>(&self, side: Side, delta: i32) {
        let v = self.view_now();
        let Some(s) = R::strips(&v).sides.iter().find(|s| s.side == side) else { return };
        let target = match s.selected {
            Some(n) => n as i64 + delta as i64,
            None if delta < 0 => s.cells.len() as i64 - 1,
            None => 0,
        };
        if let Ok(cell) = usize::try_from(target) {
            self.select_cell::<R>(side, cell);
        }
    }

    /// The first cell of `side`'s strip, or the last (Home and End).
    pub fn select_cell_edge<R: Row>(&self, side: Side, last: bool) {
        let n = R::strips(&self.view_now()).sides.iter().find(|s| s.side == side).map_or(0, |s| s.cells.len());
        if n > 0 {
            self.select_cell::<R>(side, if last { n - 1 } else { 0 });
        }
    }

    /// Runs `f` on the chosen thing (its index and where it starts); says so when none is chosen.
    fn on_chosen<R: Row>(&self, f: impl FnOnce(&mut Editor, usize, i32) -> Result<(), CurbRefusal>) -> bool {
        match self.chosen::<R>() {
            Some((_, Some(i), from)) => self.row_edit(R::SUBJECT, |e| f(e, i, from)),
            _ => {
                self.say_now_key(R::CHOOSE_THING_KEY);
                false
            }
        }
    }

    /// Moves the chosen thing along the street by `delta_mm`.
    pub fn nudge_cell<R: Row>(&self, delta_mm: i32) -> bool {
        // The model lets a move through inside a gesture (that is how a drag moves); a command is not a drag.
        if self.core.read(|e| e.dragging()) {
            self.say_refusal(R::SUBJECT, CurbRefusal::Dragging);
            return false;
        }
        self.on_chosen::<R>(|e, i, from| R::move_to(e, i, from + delta_mm))
    }

    /// Starts a drag of the chosen thing. False, with the reason said, while another drag is under way or when none
    /// is chosen: then nothing is dragged and `end_cell_drag` is not to be called.
    pub fn begin_cell_drag<R: Row>(&self) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        if !matches!(self.chosen::<R>(), Some((_, Some(_), _))) {
            self.say_now_key(R::CHOOSE_THING_KEY);
            return false;
        }
        let begun = self.edit(|e| R::begin_drag(e));
        if !begun {
            self.say_refusal(R::SUBJECT, CurbRefusal::Dragging);
        }
        begun
    }

    /// One step of a drag of the chosen thing: shown, not announced.
    pub fn drag_cell_to<R: Row>(&self, from_mm: i32) {
        if let Some((_, Some(i), _)) = self.chosen::<R>() {
            self.quiet(|e| R::move_to(e, i, from_mm).is_ok());
        }
    }

    /// The end of a drag: kept as one edit, and announced, when `keep`.
    pub fn end_cell_drag(&self, keep: bool) {
        self.end_gesture(keep);
    }

    // ---- curbside uses ----

    pub fn select_curb(&self, side: Side, cell: usize) {
        self.select_cell::<CurbRow>(side, cell);
    }

    pub fn select_curb_relative(&self, side: Side, delta: i32) {
        self.select_cell_relative::<CurbRow>(side, delta);
    }

    pub fn select_curb_edge(&self, side: Side, last: bool) {
        self.select_cell_edge::<CurbRow>(side, last);
    }

    /// Adds a use of `length_mm` at the start of the chosen gap, or of the pick where that lies in the gap. False, with the reason said, when no gap is chosen or
    /// it was refused.
    pub fn add_curb(&self, use_: Use, length_mm: i32) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        match self.chosen::<CurbRow>() {
            Some((side, None, from_mm)) => {
                let from_mm = self.start_in_gap::<CurbRow>(from_mm, length_mm);
                self.added(Level::Curb, self.row_edit(Subject::Use, |e| e.add_curb(side, from_mm, length_mm, use_)))
            }
            _ => {
                self.say_now_key(CurbRow::CHOOSE_GAP_KEY);
                false
            }
        }
    }

    pub fn set_curb_use(&self, use_: Use) -> bool {
        self.on_chosen::<CurbRow>(|e, i, _| e.set_curb_use(i, use_))
    }

    pub fn resize_curb(&self, length_mm: i32) -> bool {
        self.on_chosen::<CurbRow>(|e, i, _| e.resize_curb(i, length_mm))
    }

    pub fn nudge_curb(&self, delta_mm: i32) -> bool {
        self.nudge_cell::<CurbRow>(delta_mm)
    }

    pub fn remove_curb(&self) -> bool {
        self.on_chosen::<CurbRow>(|e, i, _| e.remove_curb(i))
    }

    pub fn begin_curb_drag(&self) -> bool {
        self.begin_cell_drag::<CurbRow>()
    }

    pub fn drag_curb_to(&self, from_mm: i32) {
        self.drag_cell_to::<CurbRow>(from_mm);
    }

    pub fn end_curb_drag(&self, keep: bool) {
        self.end_cell_drag(keep);
    }

    // ---- raised tables and crossings ----

    /// The chosen cell of the raised elements' strip: the element in it (an index into the street's list), if any, and
    /// where it starts.
    fn calming_chosen(&self) -> Option<(Option<usize>, i32)> {
        let v = self.view_now();
        let c = v.calming_strip.cells.get(v.calming_strip.selected?)?;
        Some((c.element, c.from_mm))
    }

    fn say_calming_refusal(&self, refusal: CalmingRefusal) {
        self.ports.announcer.say(&say_now(&self.i18n, self.units_now(), &refusal.said()));
    }

    /// An edit of the raised elements the person made: announced like any edit; a refusal is said in words and
    /// changes nothing.
    fn calming_edit(&self, f: impl FnOnce(&mut Editor) -> Result<(), CalmingRefusal>) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let before = self.before();
        let Some(result) = self.core_edit(f) else { return false };
        match result {
            Ok(()) => {
                self.touch();
                self.say_edit(&before);
                true
            }
            Err(refusal) => {
                self.say_calming_refusal(refusal);
                false
            }
        }
    }

    /// Runs `f` on the chosen element; says so when a free stretch, or nothing, is chosen.
    fn on_chosen_calming(&self, f: impl FnOnce(&mut Editor, usize, i32) -> Result<(), CalmingRefusal>) -> bool {
        match self.calming_chosen() {
            Some((Some(i), from)) => self.calming_edit(|e| f(e, i, from)),
            _ => {
                self.say_now_key("calming-choose-element");
                false
            }
        }
    }

    /// Chooses cell `cell` of the strip, announcing it. A cell that is not there is left alone, and so is the choice
    /// while a drag is under way (it moves the chosen element).
    pub fn select_calming(&self, cell: usize) {
        if self.core.read(|e| e.dragging()) {
            return;
        }
        let v = self.view_now();
        let Some(c) = v.calming_strip.cells.get(cell) else { return };
        let at = c.from_mm;
        self.ask(Level::Calming);
        self.edit(|e| e.select_calming_at(at));
        self.ports.announcer.say(&text::calming_text(&v.calming_strip, cell, &self.i18n, self.units_now()));
    }

    /// The cell `delta` places along from the chosen one (the first, or the last going back, when none is).
    pub fn select_calming_relative(&self, delta: i32) {
        let v = self.view_now();
        let strip = &v.calming_strip;
        let target = match strip.selected {
            Some(n) => n as i64 + i64::from(delta),
            None if delta < 0 => strip.cells.len() as i64 - 1,
            None => 0,
        };
        if let Ok(cell) = usize::try_from(target) {
            self.select_calming(cell);
        }
    }

    /// The first cell, or the last (Home and End).
    pub fn select_calming_edge(&self, last: bool) {
        let n = self.view_now().calming_strip.cells.len();
        if n > 0 {
            self.select_calming(if last { n - 1 } else { 0 });
        }
    }

    /// The kind the tools show: the chosen element's, else the one picked for a new element. Watched.
    pub fn calming_kind_shown(&self) -> CalmingKind {
        let v = self.view();
        v.calming_strip.selected.and_then(|n| v.calming_strip.cells.get(n)).and_then(|c| c.kind).unwrap_or_else(|| self.calming_pick.get())
    }

    /// The person picks `kind`: it changes the chosen element, or is kept for the next one added.
    pub fn pick_calming_kind(&self, kind: CalmingKind) {
        match self.calming_chosen() {
            Some((Some(_), _)) => {
                self.set_calming_kind(kind);
            }
            _ => self.calming_pick.set(kind),
        }
    }

    /// The side the tools show for a chicane's first build-out: the chosen chicane's own, else the one picked for the
    /// next. Watched.
    pub fn calming_first_shown(&self) -> Side {
        let v = self.view();
        v.calming_strip
            .selected
            .and_then(|n| v.calming_strip.cells.get(n))
            .and_then(|c| c.element)
            .and_then(|k| v.calming.get(k))
            .and_then(|c| c.first)
            .unwrap_or_else(|| self.calming_first_pick.get())
    }

    /// The person picks the side of a chicane's first build-out: it changes the chosen chicane, or is kept for the next
    /// one added.
    pub fn pick_calming_first(&self, side: Side) {
        match self.calming_chosen() {
            Some((Some(_), _)) => {
                self.on_chosen_calming(|e, i, _| e.set_chicane_first(i, side));
            }
            _ => self.calming_first_pick.set(side),
        }
    }

    /// Adds an element of `kind` and `length_mm` at the start of the chosen free stretch, or of the pick where that lies
    /// in it. False, with the reason
    /// said, when no free stretch is chosen or it was refused. A chicane starts on the side picked.
    pub fn add_calming(&self, kind: CalmingKind, length_mm: i32) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        match self.calming_chosen() {
            Some((None, from_mm)) => {
                let v = self.view_now();
                let to_mm = v.calming_strip.selected.and_then(|n| v.calming_strip.cells.get(n)).map_or(from_mm, |c| c.to_mm);
                let from_mm = self.start_of_pick_in((from_mm, to_mm), length_mm);
                let first = Some(self.calming_first_pick.get_untracked());
                self.added(Level::Calming, self.calming_edit(|e| e.add_calming_first(kind, from_mm, length_mm, first).map(|_| ())))
            }
            _ => {
                self.say_now_key("calming-choose-gap");
                false
            }
        }
    }

    pub fn set_calming_kind(&self, kind: CalmingKind) -> bool {
        self.on_chosen_calming(|e, i, _| e.set_calming_kind(i, kind))
    }

    pub fn set_calming_length(&self, length_mm: i32) -> bool {
        self.on_chosen_calming(|e, i, _| e.set_calming_length(i, length_mm))
    }

    pub fn remove_calming(&self) -> bool {
        self.on_chosen_calming(|e, i, _| e.remove_calming(i))
    }

    /// Moves the chosen element to start at `from_mm`. A command is not a drag: refused while one is under way.
    pub fn move_calming(&self, from_mm: i32) -> bool {
        if self.core.read(|e| e.dragging()) {
            self.say_calming_refusal(CalmingRefusal::Dragging);
            return false;
        }
        self.on_chosen_calming(|e, i, _| e.move_calming(i, from_mm))
    }

    /// Moves the chosen element along the street by `delta_mm`.
    pub fn nudge_calming(&self, delta_mm: i32) -> bool {
        if self.core.read(|e| e.dragging()) {
            self.say_calming_refusal(CalmingRefusal::Dragging);
            return false;
        }
        self.on_chosen_calming(|e, i, from| e.move_calming(i, from + delta_mm))
    }

    /// Starts a drag of the chosen element. False, with the reason said, while another drag (of a boundary, a use, a
    /// stop or an element) is under way or when no element is chosen: then nothing is dragged and `end_calming_drag`
    /// has nothing to end.
    pub fn begin_calming_drag(&self) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        if !matches!(self.calming_chosen(), Some((Some(_), _))) {
            self.say_now_key("calming-choose-element");
            return false;
        }
        if self.core.read(|e| e.dragging()) {
            self.say_calming_refusal(CalmingRefusal::Dragging);
            return false;
        }
        self.edit(|e| e.begin_gesture());
        self.calming_drag.set(true);
        true
    }

    /// Whether a drag of an element is under way: the flag, and a gesture still open (an undo or a reload ends one
    /// without telling us).
    fn calming_dragging(&self) -> bool {
        if self.calming_drag.get() && !self.core.read(|e| e.dragging()) {
            self.calming_drag.set(false);
        }
        self.calming_drag.get()
    }

    /// One step of a drag of the chosen element: shown, not announced. Nothing unless a drag of an element is under way.
    pub fn drag_calming_to(&self, from_mm: i32) {
        if !self.calming_dragging() {
            return;
        }
        if let Some((Some(i), _)) = self.calming_chosen() {
            self.quiet(|e| e.move_calming(i, from_mm).is_ok());
        }
    }

    /// The end of a drag of an element: kept as one edit, and announced, when `keep`. Nothing unless one is under way.
    pub fn end_calming_drag(&self, keep: bool) {
        if !self.calming_dragging() {
            return;
        }
        self.calming_drag.set(false);
        self.end_gesture(keep);
    }

    // ---- transit stops ----

    pub fn select_stop(&self, side: Side, cell: usize) {
        self.select_cell::<StopRow>(side, cell);
    }

    pub fn select_stop_relative(&self, side: Side, delta: i32) {
        self.select_cell_relative::<StopRow>(side, delta);
    }

    pub fn select_stop_edge(&self, side: Side, last: bool) {
        self.select_cell_edge::<StopRow>(side, last);
    }

    /// The kind a new stop begins as at the chosen gap: the first that fits there (curb stop, curb extension,
    /// boarding island), else the curb stop. The curb stop when no gap is chosen.
    pub fn default_stop_kind(&self) -> StopKind {
        match self.chosen::<StopRow>() {
            Some((side, None, from_mm)) => self.default_stop_kind_of(side, from_mm),
            _ => StopKind::Curb,
        }
    }

    fn default_stop_kind_of(&self, side: Side, from_mm: i32) -> StopKind {
        self.core.read(|e| e.default_stop_kind(side, from_mm))
    }

    /// The kind the stops tools show: the chosen stop's, else the one picked for the chosen free stretch, else the kind
    /// that fits there. Watched.
    pub fn stop_kind_shown(&self) -> StopKind {
        let chosen = {
            let v = self.view();
            v.stops.sides.iter().find_map(|s| s.cells.get(s.selected?).map(|c| (s.side, c.from_mm, c.kind)))
        };
        match chosen {
            Some((_, _, Some(kind))) => kind,
            Some((side, from, None)) => {
                self.stop_pick.get().filter(|p| (p.0, p.1) == (side, from)).map(|p| p.2).unwrap_or_else(|| self.default_stop_kind_of(side, from))
            }
            None => StopKind::Curb,
        }
    }

    /// The person picks `kind` on the kinds control: it changes the chosen stop, or is kept for the chosen free stretch.
    pub fn pick_stop_kind(&self, kind: StopKind) {
        match self.chosen::<StopRow>() {
            Some((_, Some(_), _)) => {
                self.set_stop_kind(kind);
            }
            Some((side, None, from)) => self.stop_pick.set(Some((side, from, kind))),
            None => {}
        }
    }

    /// Whether the shelter box shows ticked: the chosen stop's, else the one ticked for the chosen free stretch.
    /// Watched.
    pub fn stop_shelter_shown(&self) -> bool {
        let chosen = {
            let v = self.view();
            v.stops.sides.iter().find_map(|s| s.cells.get(s.selected?).map(|c| (s.side, c.from_mm, c.kind.is_some().then_some(c.shelter))))
        };
        match chosen {
            Some((_, _, Some(shelter))) => shelter,
            Some((side, from, None)) => self.stop_shelter_pick.get().filter(|p| (p.0, p.1) == (side, from)).is_some_and(|p| p.2),
            None => false,
        }
    }

    /// Adds a stop of `kind` and `length_mm` at the start of the chosen gap (or of the pick, where that lies in the gap),
    /// with the shelter ticked for that gap.
    /// False, with the reason said, when no gap is chosen or it was refused.
    pub fn add_stop(&self, kind: StopKind, length_mm: i32) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        match self.chosen::<StopRow>() {
            Some((side, None, from_mm)) => {
                let shelter = self.stop_shelter_pick.get_untracked().is_some_and(|p| (p.0, p.1) == (side, from_mm) && p.2);
                let name = self.stop_name_pick.get_untracked().filter(|p| (p.0, p.1) == (side, from_mm)).map(|p| p.2);
                let at = self.start_in_gap::<StopRow>(from_mm, length_mm);
                let added = self.row_edit(Subject::Stop, |e| e.add_stop_named(side, at, length_mm, kind, shelter, name.as_deref()));
                if added {
                    self.stop_shelter_pick.set(None);
                    self.stop_name_pick.set(None);
                }
                self.added(Level::Stop, added)
            }
            _ => {
                self.say_now_key(StopRow::CHOOSE_GAP_KEY);
                false
            }
        }
    }

    pub fn set_stop_kind(&self, kind: StopKind) -> bool {
        self.on_chosen::<StopRow>(|e, i, _| e.set_stop_kind(i, kind))
    }

    /// Sets the shelter of the chosen stop, or keeps it for the stop to be added in the chosen free stretch.
    pub fn set_stop_shelter(&self, on: bool) -> bool {
        match self.chosen::<StopRow>() {
            Some((side, None, from)) => {
                self.stop_shelter_pick.set(Some((side, from, on)));
                true
            }
            _ => self.on_chosen::<StopRow>(|e, i, _| e.set_stop_shelter(i, on)),
        }
    }

    /// The name the stops tools show: the chosen stop's, else the one typed for the chosen free stretch. Watched.
    pub fn stop_name_shown(&self) -> String {
        let chosen = {
            let v = self.view();
            v.stops.sides.iter().find_map(|s| s.cells.get(s.selected?).map(|c| (s.side, c.from_mm, c.kind.is_some().then(|| c.name.clone()))))
        };
        match chosen {
            Some((_, _, Some(name))) => name.unwrap_or_default(),
            Some((side, from, None)) => self.stop_name_pick.get().filter(|p| (p.0, p.1) == (side, from)).map(|p| p.2).unwrap_or_default(),
            None => String::new(),
        }
    }

    /// Names the chosen stop: the name is trimmed and a blank one takes the name away. Nothing is said when the stop
    /// has that name already. On a free stretch the name is kept for the stop to be added there, as the kind and the
    /// shelter are (no edit is made).
    pub fn name_stop(&self, name: &str) -> bool {
        let wanted = Some(name.trim()).filter(|n| !n.is_empty());
        if let Some((side, None, from)) = self.chosen::<StopRow>() {
            self.stop_name_pick.set(wanted.map(|n| (side, from, n.to_string())));
            return true;
        }
        let v = self.view_now();
        let chosen = v.stops.sides.iter().find_map(|s| s.cells.get(s.selected?)).filter(|c| c.instance.is_some());
        if chosen.is_some_and(|c| c.name.as_deref() == wanted) {
            return false;
        }
        self.on_chosen::<StopRow>(|e, i, _| e.name_stop(i, wanted))
    }

    pub fn resize_stop(&self, length_mm: i32) -> bool {
        self.on_chosen::<StopRow>(|e, i, _| e.resize_stop(i, length_mm))
    }

    pub fn nudge_stop(&self, delta_mm: i32) -> bool {
        self.nudge_cell::<StopRow>(delta_mm)
    }

    pub fn remove_stop(&self) -> bool {
        self.on_chosen::<StopRow>(|e, i, _| e.remove_stop(i))
    }

    pub fn begin_stop_drag(&self) -> bool {
        self.begin_cell_drag::<StopRow>()
    }

    pub fn drag_stop_to(&self, from_mm: i32) {
        self.drag_cell_to::<StopRow>(from_mm);
    }

    pub fn end_stop_drag(&self, keep: bool) {
        self.end_cell_drag(keep);
    }

    // ---- trees and green infrastructure ----

    /// An edit of the trees and planting the person made: announced like any edit; a refusal is said and changes
    /// nothing. A command is not a drag, so it is refused while one is under way (the model lets a move through
    /// inside a gesture, which is how a drag moves). False, and silent, when the edit changed nothing.
    fn green_edit(&self, f: impl FnOnce(&mut Editor) -> Result<(), GreenRefusal>) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        if self.core.read(|e| e.dragging()) {
            self.say_green_refusal(GreenRefusal::Dragging);
            return false;
        }
        let (before, revisions) = (self.before(), self.view_now().revisions.len());
        let Some(result) = self.core_edit(f) else { return false };
        match result {
            Ok(()) if self.view_now().revisions.len() == revisions => false,
            Ok(()) => {
                self.touch();
                self.say_edit(&before);
                true
            }
            Err(refusal) => {
                self.say_green_refusal(refusal);
                false
            }
        }
    }

    fn say_green_refusal(&self, refusal: GreenRefusal) {
        self.ports.announcer.say(&say_now(&self.i18n, self.units_now(), &refusal.said()));
    }

    /// Runs `f` on the chosen element (its index in the street's list); says so when none is chosen.
    fn on_chosen_green(&self, f: impl FnOnce(&mut Editor, usize) -> Result<(), GreenRefusal>) -> bool {
        match self.core.read(|e| e.selected_green()) {
            Some(i) => self.green_edit(|e| f(e, i)),
            None => {
                self.say_now_key("green-choose-element");
                false
            }
        }
    }

    /// Chooses element `i` of the Green row, announcing it. One that is not there is left alone, as is the choice
    /// while a drag is under way.
    pub fn select_green(&self, i: usize) {
        if self.core.read(|e| e.dragging()) || i >= self.view_now().green.cells.len() {
            return;
        }
        self.ask(Level::Green);
        self.edit(|e| e.select_green(i));
        self.ports.announcer.say(&text::green_cell_text(&self.view_now().green, i, &self.i18n, self.units_now()));
    }

    /// The element `delta` places along from the chosen one (the first, or the last going back, when none is).
    pub fn select_green_relative(&self, delta: i32) {
        let g = self.view_now().green.clone();
        let target = match g.selected {
            Some(n) => n as i64 + delta as i64,
            None if delta < 0 => g.cells.len() as i64 - 1,
            None => 0,
        };
        if let Ok(i) = usize::try_from(target) {
            self.select_green(i);
        }
    }

    /// The first element of the row, or the last (Home and End).
    pub fn select_green_edge(&self, last: bool) {
        let n = self.view_now().green.cells.len();
        if n > 0 {
            self.select_green(if last { n - 1 } else { 0 });
        }
    }

    /// Moves the chosen element along the street by `delta_mm`.
    pub fn nudge_green(&self, delta_mm: i32) -> bool {
        self.on_chosen_green(|e, i| {
            let from = e.green_at(i).map_or(0, |g| g.from_mm);
            e.move_green(i, from.saturating_add(delta_mm))
        })
    }

    /// Starts a drag of the chosen element. False, with the reason said, while another drag is under way or when none
    /// is chosen; then `end_green_drag` is not to be called.
    pub fn begin_green_drag(&self) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        if self.core.read(|e| e.selected_green()).is_none() {
            self.say_now_key("green-choose-element");
            return false;
        }
        let begun = self.edit(|e| e.begin_green_drag());
        if !begun {
            self.say_green_refusal(GreenRefusal::Dragging);
        }
        begun
    }

    /// One step of a drag of the chosen element: shown, not announced.
    pub fn drag_green_to(&self, from_mm: i32) {
        if let Some(i) = self.core.read(|e| e.selected_green()) {
            self.quiet(|e| e.move_green(i, from_mm).is_ok());
        }
    }

    /// The end of a drag: kept as one edit, and announced, when `keep`.
    pub fn end_green_drag(&self, keep: bool) {
        self.end_gesture(keep);
    }

    /// Adds the element `form` asks for, the defaults filling what it leaves open.
    pub fn add_green(&self, form: GreenForm) -> bool {
        self.added(Level::Green, self.green_edit(|e| e.add_green_from(&form)))
    }

    /// Adds the element `form` asks for at the first place from its start where it overlaps no other.
    pub fn add_green_clear(&self, form: GreenForm) -> bool {
        self.added(Level::Green, self.green_edit(|e| e.add_green_clear(&form)))
    }

    /// Changes the chosen element as `form` says, what it leaves open staying as it is.
    pub fn change_green(&self, form: &GreenForm) -> bool {
        self.on_chosen_green(|e, i| e.change_green(i, form))
    }

    /// Moves the chosen element across, to be centred `fine_mm` from the middle of piece `host` of the section at its start.
    pub fn move_green_across(&self, host: usize, fine_mm: i32) -> bool {
        self.on_chosen_green(|e, i| {
            let Some(g) = e.green_at(i) else { return Ok(()) };
            e.change_green(i, &GreenForm { host: Some(host), fine_mm: Some(fine_mm), ..GreenForm::new(g.kind) })
        })
    }

    /// Gives the chosen element a length and a width.
    pub fn resize_green(&self, length_mm: i32, width_mm: i32) -> bool {
        self.on_chosen_green(|e, i| e.resize_green(i, length_mm, width_mm))
    }

    /// Sets the size of the chosen tree.
    pub fn set_green_size(&self, size: TreeSize) -> bool {
        self.on_chosen_green(|e, i| e.set_green_size(i, size))
    }

    pub fn remove_green(&self) -> bool {
        self.on_chosen_green(|e, i| e.remove_green(i))
    }

    /// The pieces a new element starting at `at_mm` can stand on, as indices into the section there, with their names.
    pub fn hosts_at(&self, at_mm: i32) -> Vec<(usize, Said)> {
        self.core.read(|e| e.hosts_at(at_mm))
    }

    /// Says that a typed length for a zone is not a number.
    pub fn say_bad_number(&self) {
        self.ports.announcer.say(&self.i18n.tr_now("zone-bad-number", &Args::new()));
    }

    /// Says so, and is true, when a drag is under way: nothing but the drag may change the zones.
    fn refuse_while_dragging(&self) -> bool {
        let refusal = self.core.read(|e| e.structure_blocked()).filter(|r| *r == ZoneRefusal::Dragging);
        if let Some(refusal) = refusal {
            self.ports.announcer.say(&text::zone_refused(&self.i18n, self.units_now(), refusal));
        }
        refusal.is_some()
    }

    /// The speed limits the Speed limit control offers: Not set, then the choices, with the street's own value
    /// among them in order when it is none of them. Worded in the page language, drawing again on a switch.
    pub fn speed_options(&self) -> Vec<SpeedOption> {
        let view = self.view();
        let current = view.speed_kmh;
        let mut values: Vec<u16> = crate::standards::model::speed_choices();
        if let Some(n) = current.filter(|n| !values.contains(n)) {
            values.push(n);
            values.sort_unstable();
        }
        let own = !view.speed_follows;
        // Offered only where the street has several zones: a zone may then follow the street's speed limit.
        let street = view.zones.several.then(|| SpeedOption {
            kmh: None,
            label: match view.street_speed_kmh {
                Some(n) => self.i18n.tr("st-speed-street", &Args::new().num("kmh", i64::from(n))),
                None => self.i18n.tr("st-speed-street-not-set", &Args::new()),
            },
            selected: view.speed_follows,
            street: true,
        });
        let not_set = SpeedOption { kmh: None, label: self.i18n.tr("st-speed-not-set", &Args::new()), selected: own && current.is_none(), street: false };
        street
            .into_iter()
            .chain(std::iter::once(not_set))
            .chain(values.into_iter().map(|n| SpeedOption {
                kmh: Some(n),
                label: self.i18n.tr("st-speed-kmh", &Args::new().num("kmh", i64::from(n))),
                selected: own && current == Some(n),
                street: false,
            }))
            .collect()
    }

    /// Sets the speed limit (`None`: not set). False when refused or unchanged; the edit is announced by its label.
    pub fn set_speed(&self, kmh: Option<u16>) -> bool {
        !self.refuse_while_dragging() && self.apply(|e| e.set_speed(kmh))
    }

    /// Gives the selected zone the street's speed limit again. False when refused or already so.
    pub fn follow_street_speed(&self) -> bool {
        !self.refuse_while_dragging() && self.apply(|e| e.follow_street_speed())
    }

    /// Hears the sync, once, when the page opens: before a sync reads the stores this page writes what it holds, and
    /// when a sync changed the city underneath it reloads the street (and says so).
    pub fn watch_sync(self: &Rc<Self>) {
        crate::sync::hub::watch(self, Self::flush, Self::on_synced);
    }

    /// A sync changed streets. If this one now differs from the city, the city's is shown (the selected piece stays
    /// selected if it is still there); the street's own record losing to a later edit is said as that, anything else
    /// as an update. The editor is replaced, so what the person could undo in this place is gone, and so is a drag
    /// under way (a drag was flushed before the sync read the stores, so it is lost only when the city's street
    /// differs from it).
    fn on_synced(&self, changes: &[Change]) {
        let Some(home) = &self.home else { return };
        if home.edge().is_none() {
            return;
        }
        // Only news of this very street is about it.
        let Some(own) = home.record() else { return };
        if !changes.iter().any(|c| c.id == own) {
            return;
        }
        // What the person made in the last moments is later than anything pulled: it is written (and marked, to be
        // sent on the next run) before the editor is compared with the city.
        self.flush();
        scenario_actions::refresh(self);
        // the choice of claims travels with the record, and may have changed alone
        self.reload_claims(self.scenarios.active_now());
        // The scenario shown, as the city now keeps it; the baseline where it is gone (deleted elsewhere).
        let shown = self.scenarios.active_now();
        let Some(fresh) = self.open_design(shown) else {
            if shown.is_some() {
                // the scenario shown was deleted elsewhere: the baseline, said as that rather than as an update
                scenario_actions::gone(self, false);
            }
            return;
        };
        if fresh.snapshot() == self.core.read(|e| e.snapshot()) {
            return;
        }
        let replaced = changes.iter().any(|c| c.id == own && c.origin == Origin::Replaced);
        let pick = self.core.read(|e| e.pick());
        self.replace_street(fresh, true);
        let said = self.i18n.tr_now(if replaced { "sync-replaced" } else { "sync-updated" }, &Args::new());
        self.ports.announcer.say(&self.with_pick_note(said, pick));
    }

    /// The page's place where it keeps scenarios.
    fn scenario_home(&self) -> Option<&Rc<dyn StreetHome>> {
        self.home.as_ref().filter(|_| self.offers_scenarios)
    }

    /// Design `id` (None: the baseline) as the city keeps it now, its history begun there: undo goes back to it and no
    /// further (not to the street as imported, which Start over still gives, as one step undo takes back). What both a
    /// switch and a sync reload show.
    fn open_design(&self, id: Option<u32>) -> Option<Editor> {
        let mut fresh = self.home.as_ref()?.street_editor(id)?;
        fresh.begin_history();
        Some(fresh)
    }

    /// Shows `fresh` in place of the street being edited, with its own history; with `keep_choices`, what is chosen
    /// stays chosen where it is still there.
    fn replace_street(&self, mut fresh: Editor, keep_choices: bool) {
        if keep_choices {
            // The pick stays, clamped to the new street (the frame came with the editor), and so do the stretches
            // chosen on the strips, which the details panel may be showing; the piece is chosen after the pick.
            self.core.read(|e| fresh.keep_choices(e));
            fresh.select(self.view_now().selected);
        }
        *self.kept_design.borrow_mut() = fresh.snapshot();
        self.core.edit(|e| *e = fresh);
        self.forget_impact();
    }

    /// The page is being left: what is waiting to be kept is kept now.
    pub fn flush(&self) {
        if let Some(k) = &self.keeper {
            k.flush();
        }
    }

    /// Writes the street as it now is back to its place in the city.
    fn keep_now(&self) -> bool {
        let Some(home) = &self.home else { return true };
        let street = self.core.read(|e| e.snapshot());
        let changed = *self.kept_design.borrow() != street;
        let kept = home.keep_street_in(street.clone(), self.scenarios.active_now());
        if kept.is_ok() {
            *self.kept_design.borrow_mut() = street;
        }
        scenario_actions::kept(self, kept, changed)
    }

    /// How the street stands before an edit: the class, which an edit may change, and what the impact summary
    /// compares against.
    fn before(&self) -> Before {
        Before { class: self.view_now().class, input: self.impact_input(), pick: self.read(|e| e.pick()) }
    }

    /// The street as the summary of an edit reads it, now.
    fn impact_input(&self) -> Input {
        Input::of(&self.view_now(), &self.findings())
    }

    /// `said`, and after it what the edit did to the street's class, if it changed.
    fn with_class_note(&self, said: String, before: &Before) -> String {
        match text::class_change_text(before.class, &self.view_now(), &self.i18n, self.units_now()) {
            Some(note) => format!("{said} {note}"),
            None => said,
        }
    }

    /// `said`, and after it where the edit did not reach (`Editor::missed`), naming the piece each stretch lacks.
    fn with_missed(&self, said: String) -> String {
        let mut spans: Vec<(i32, i32, usize)> =
            self.read(|e| e.missed().into_iter().map(|(a, b, kind)| (e.left_mm(a).min(e.left_mm(b)), e.left_mm(a).max(e.left_mm(b)), kind)).collect());
        if spans.is_empty() {
            return said;
        }
        spans.sort_unstable();
        let notes: Vec<String> = spans
            .iter()
            .flat_map(|&(from, to, kind)| text::missed_said(&[(from, to)], KINDS[kind].id))
            .map(|m| say_now(&self.i18n, self.units_now(), &m))
            .collect();
        format!("{said} {}", notes.join(" "))
    }

    fn say_edit(&self, before: &Before) {
        if let Some(t) = text::edit_text(&self.view_now(), &self.i18n, self.units_now()) {
            let said = self.with_class_note(t, before);
            self.ports.announcer.say(&self.with_missed(said));
            self.record(Cause::Edit, before);
        }
    }

    // ---- the summary of the last change ----

    /// What the last change did to the street, once the edits have settled: none until the street is changed, and
    /// replaced by the next change. Drawn again when it is published.
    pub fn impact(&self) -> Option<Impact> {
        self.impact.get()
    }

    /// The same, for a command: nothing is watched.
    pub fn impact_now(&self) -> Option<Impact> {
        self.impact.get_untracked()
    }

    /// Works out what a change did and shows it a moment after the last change. Each change puts the showing off,
    /// so a run of keyed edits is summarized by its last, once, and never while the person is still typing.
    fn record(&self, cause: Cause, before: &Before) {
        *self.impact_pending.borrow_mut() = Some(impact::diff(cause, &before.input, &self.impact_input()));
        if let Some(id) = self.impact_timer.take() {
            self.ports.scheduler.cancel(id);
        }
        let me = self.me.clone();
        let id = self.ports.scheduler.after(
            IMPACT_DELAY_MS,
            Box::new(move || {
                if let Some(vm) = me.upgrade() {
                    vm.impact_timer.set(None);
                    let shown = vm.impact_pending.borrow_mut().take();
                    vm.impact.set(shown);
                }
            }),
        );
        self.impact_timer.set(Some(id));
    }

    /// The summary is for the street as it was edited here: a street replaced from outside (a sync) has none.
    fn forget_impact(&self) {
        if let Some(id) = self.impact_timer.take() {
            self.ports.scheduler.cancel(id);
        }
        self.impact_pending.borrow_mut().take();
        self.impact.set(None);
    }

    fn say_selection(&self) {
        if let Some(t) = text::selection_text(&self.view_now(), &self.i18n, self.units_now()) {
            self.ports.announcer.say(&t);
        }
    }
}

impl ScenarioHost for StreetVm {
    fn i18n(&self) -> Rc<I18n> {
        self.i18n.clone()
    }

    fn scenario_state(&self) -> &ScenarioState {
        &self.scenarios
    }

    fn scenarios_offered(&self) -> bool {
        self.offers_scenarios
    }

    fn read_only(&self) -> bool {
        StreetVm::read_only(self)
    }

    fn compare_href(&self) -> Option<String> {
        let edge = self.scenario_home()?.edge()?;
        let b = self.scenarios.active().map(|id| format!("&b={id}")).unwrap_or_default();
        Some(self.link(&format!("compare.html?street={edge}{b}")))
    }

    fn switch_scenario(&self, id: Option<u32>) -> bool {
        scenario_actions::switch(self, id)
    }

    fn create_scenario(&self, name: &str) -> bool {
        scenario_actions::create(self, name)
    }

    fn duplicate_scenario(&self, name: &str) -> bool {
        scenario_actions::duplicate(self, name)
    }

    fn rename_scenario(&self, name: &str) -> bool {
        scenario_actions::rename(self, name)
    }

    fn delete_scenario(&self) -> bool {
        scenario_actions::delete(self)
    }
}

impl ScenarioPage for StreetVm {
    fn store(&self) -> Option<&dyn ScenarioStore> {
        self.scenario_home().map(|h| &**h as &dyn ScenarioStore)
    }

    fn flush(&self) {
        StreetVm::flush(self);
    }

    fn show_design(&self, id: Option<u32>, keep_choices: bool) -> bool {
        let Some(fresh) = self.open_design(id) else { return false };
        self.replace_street(fresh, keep_choices);
        self.reload_claims(id);
        true
    }

    fn tell(&self, said: &Said) {
        self.ports.announcer.say(&text::scenario_text(said, &self.i18n, self.units_now()));
    }
}

impl crate::shell::Target for StreetVm {
    /// The drive side is the design's: a page shown read-only cannot choose it.
    fn region_is_design(&self) -> bool {
        true
    }

    fn set_units(&self, units: Units) {
        StreetVm::set_units(self, units);
    }
    fn project(&self) -> Option<String> {
        StreetVm::project(self)
    }

    /// Shown read-only the street keeps its own region (its drive side is the design): not taken and nothing said, so
    /// the region the shell gives on load, which may be the other side's, makes no edit and no refusal.
    fn apply_region(&self, region: usize) -> bool {
        !self.read_only() && self.edit(|e| e.set_region(region))
    }

    fn region_id(&self) -> String {
        self.view_now().region.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::binding::CityBinding;
    use crate::city::store::CityStore;
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{ManualScheduler, MemoryStorage, RecordingAnnouncer, test_ports_with_time};
    use crate::street::model::StreetExt;
    use crate::street::vm::areas::NoAreas;

    struct Rig {
        vm: Rc<StreetVm>,
        said: Rc<RecordingAnnouncer>,
        time: Rc<ManualScheduler>,
        storage: Rc<MemoryStorage>,
    }

    fn rig(sample: usize) -> Rig {
        let (ports, said, storage, time) = test_ports_with_time();
        Rig {
            vm: StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), Editor::new(sample), None, std::rc::Rc::new(NoAreas)),
            said,
            time,
            storage,
        }
    }

    fn rig_on(street: crate::street::model::Street) -> Rig {
        let (ports, said, storage, time) = test_ports_with_time();
        Rig {
            vm: StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), Editor::from_street(&street, &street, 0), None, std::rc::Rc::new(NoAreas)),
            said,
            time,
            storage,
        }
    }

    #[test]
    fn making_the_street_pedestrian_is_announced_with_what_it_became_and_undo_with_what_it_is_again() {
        use crate::shared::catalogue::kind_index;
        let r = rig(0);
        let sidewalk = kind_index("sidewalk").unwrap();
        assert!(r.vm.apply(|e| e.make_pedestrian(sidewalk)));
        let said = r.said.take();
        assert_eq!(said.len(), 1, "one announcement: the live region keeps only the last one said");
        assert!(said[0].starts_with("Made pedestrian. "), "{said:?}");
        assert!(said[0].ends_with(" Sample Street 1 is now a pedestrian street."), "{said:?}");
        assert!(!r.vm.apply(|e| e.make_pedestrian(sidewalk)), "no piece is a motor piece now");
        assert!(r.said.take().is_empty());
        assert!(r.vm.undo());
        assert!(r.said.take()[0].ends_with(" Sample Street 1 carries traffic again."));
        assert!(r.vm.redo());
        assert!(r.said.take()[0].ends_with(" Sample Street 1 is now a pedestrian street."));
        assert!(r.vm.reset());
        assert!(r.said.take()[0].ends_with(" Sample Street 1 carries traffic again."));
    }

    #[test]
    fn an_edit_that_leaves_the_class_alone_says_nothing_of_it() {
        let r = rig(0);
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.nudge_width(uid, 100)));
        let said = r.said.take();
        assert!(!said[0].contains("pedestrian") && !said[0].contains("traffic again"), "{said:?}");
    }

    #[test]
    fn taking_out_the_last_lane_and_giving_one_back_are_announced_in_the_language_of_the_page() {
        use crate::shared::catalogue::{Side, StreetClass, kind_index};
        use crate::street::model::{Piece, Street};
        let piece = |id: &str| Piece { kind: kind_index(id).unwrap(), width_mm: 3000, direction: None, variants: Vec::new() };
        let r = rig_on(Street::imported(StreetClass::Local, Side::Right, &[piece("sidewalk"), piece("travel")]).named("Rue Rachel"));
        let lane = r.vm.view_now().segments[1].uid;
        assert!(r.vm.apply(|e| e.remove(lane)));
        assert!(r.said.take()[0].ends_with(" Rue Rachel is now a pedestrian street."));
        assert!(r.vm.apply(|e| e.add(kind_index("travel").unwrap(), 1) != 0));
        assert!(r.said.take()[0].ends_with(" Rue Rachel carries traffic again."));
        r.vm.i18n().set(Locale::FrCa);
        assert!(r.vm.undo());
        assert!(r.said.take()[0].ends_with(" Rue Rachel est maintenant une rue piétonne."));
    }

    fn city_rig() -> (Rig, CityBinding) {
        let (ports, said, storage, time) = test_ports_with_time();
        let store = CityStore::sample(ports.storage.clone());
        let edge = store.open().view(0).edges[0].uid;
        let street = store.open().street_editor(edge, 0).unwrap();
        let binding = CityBinding::street(store, edge);
        (
            Rig {
                vm: StreetVm::new(
                    ports,
                    crate::shared::testing::i18n_for(Locale::En),
                    street,
                    Some(std::rc::Rc::new(binding.clone())),
                    std::rc::Rc::new(NoAreas),
                ),
                said,
                time,
                storage,
            },
            binding,
        )
    }

    /// The width of the rig's first piece, as the editor holds it.
    fn width(r: &Rig) -> i32 {
        r.vm.view_now().segments[0].width_mm
    }

    /// The width of the first piece of design `scenario` as the city keeps it.
    fn kept_width(binding: &CityBinding, scenario: Option<u32>) -> i32 {
        binding.street_editor(scenario).unwrap().snapshot().segments[0].width_mm
    }

    fn last_said(r: &Rig) -> String {
        r.said.take().pop().unwrap_or_default()
    }

    #[test]
    fn two_named_scenarios_are_made_and_switching_between_them_and_the_baseline_loses_nothing() {
        use crate::shared::scenarios::ScenarioHost;
        let (r, binding) = city_rig();
        assert!(r.vm.scenarios_offered());
        assert_eq!(r.vm.scenario_state().active_now(), None, "the page opens on the baseline");
        let baseline = width(&r);
        assert!(r.vm.create_scenario("Wider bike lane"));
        assert_eq!(last_said(&r), "Scenario “Wider bike lane” made from the baseline. Now editing it.");
        let wider = r.vm.scenario_state().active_now().unwrap();
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.nudge_width(uid, 200)));
        assert!(r.vm.create_scenario("  Parking kept "));
        let parking = r.vm.scenario_state().active_now().unwrap();
        assert_eq!(width(&r), baseline, "a new scenario starts as the baseline, whatever was shown");
        let names: Vec<String> = r.vm.scenario_state().items().into_iter().map(|i| i.name).collect();
        assert_eq!(names, ["Wider bike lane", "Parking kept"]);
        assert!(r.vm.switch_scenario(Some(wider)));
        assert_eq!(last_said(&r), "Now showing scenario “Wider bike lane”.");
        assert_eq!(width(&r), baseline + 200, "the edit made in it, written when it was left");
        assert!(r.vm.switch_scenario(None));
        assert_eq!(last_said(&r), "Now showing the baseline.");
        assert_eq!(width(&r), baseline);
        assert!(r.vm.switch_scenario(Some(parking)));
        assert_eq!(width(&r), baseline);
        r.vm.flush();
        assert_eq!((kept_width(&binding, None), kept_width(&binding, Some(wider)), kept_width(&binding, Some(parking))), (baseline, baseline + 200, baseline));
        assert_eq!(binding.store.open().view(0).edited, 0, "the map reads the baseline");
    }

    #[test]
    fn an_edit_in_a_scenario_changes_only_it_and_can_be_undone_and_redone() {
        use crate::shared::scenarios::ScenarioHost;
        let (r, binding) = city_rig();
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.nudge_width(uid, -100)), "an edit of the baseline");
        let baseline = width(&r);
        assert!(r.vm.create_scenario("Wider bike lane"));
        let id = r.vm.scenario_state().active_now().unwrap();
        assert!(r.vm.apply(|e| e.nudge_width(uid, 300)));
        r.vm.flush();
        assert_eq!((kept_width(&binding, Some(id)), kept_width(&binding, None)), (baseline + 300, baseline), "only the scenario changed");
        assert!(r.vm.undo());
        r.vm.flush();
        assert_eq!(kept_width(&binding, Some(id)), baseline, "undone in the scenario");
        assert!(r.vm.redo());
        r.time.advance(1_000);
        assert_eq!(kept_width(&binding, Some(id)), baseline + 300, "redone, and kept by the keeper as any edit is");
        assert_eq!(kept_width(&binding, None), baseline);
    }

    #[test]
    fn right_after_a_switch_undo_has_nothing_to_undo_and_start_over_touches_only_the_design_shown() {
        use crate::shared::scenarios::ScenarioHost;
        let (r, binding) = city_rig();
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.nudge_width(uid, -100)), "an edit of the baseline");
        let baseline = width(&r);
        assert!(r.vm.create_scenario("Wider bike lane"));
        let wider = r.vm.scenario_state().active_now().unwrap();
        assert!(r.vm.apply(|e| e.nudge_width(uid, 300)));
        assert!(r.vm.create_scenario("Parking kept"));
        let parking = r.vm.scenario_state().active_now().unwrap();
        assert!(r.vm.apply(|e| e.nudge_width(uid, 100)));
        // this page, and a page opened again on the same street (a reload), each switching to a scenario
        let (ports, _, _, _) = test_ports_with_time();
        let again = StreetVm::new(
            ports,
            crate::shared::testing::i18n_for(Locale::En),
            binding.street_editor(None).unwrap(),
            Some(std::rc::Rc::new(binding.clone())),
            std::rc::Rc::new(NoAreas),
        );
        for vm in [&r.vm, &again] {
            assert!(vm.switch_scenario(Some(wider)));
            assert!(!vm.view_now().can_undo, "nothing was done in it since it was shown");
            assert!(!vm.undo());
            assert_eq!(vm.view_now().segments[0].width_mm, baseline + 300);
            vm.flush();
        }
        assert_eq!(
            (kept_width(&binding, None), kept_width(&binding, Some(wider)), kept_width(&binding, Some(parking))),
            (baseline, baseline + 300, baseline + 100)
        );
        // Start over gives the street as imported, in the scenario shown only, as a step undo takes back
        assert!(r.vm.reset());
        r.vm.flush();
        let imported = binding.store.open().street_editor_today(binding_edge(&binding), 0).unwrap().snapshot().segments[0].width_mm;
        assert_eq!((kept_width(&binding, None), kept_width(&binding, Some(wider)), kept_width(&binding, Some(parking))), (baseline, imported, baseline + 100));
        assert!(r.vm.undo());
        r.vm.flush();
        assert_eq!(kept_width(&binding, Some(wider)), baseline + 300);
        assert!(!r.vm.undo());
    }

    /// The city rig's street with every piece sourced from way 7 (version 3), kept as the city's street `edge`, and a
    /// network holding that way; a page opened over it.
    fn sourced_rig(tag: &str) -> (Rig, CityBinding, u32) {
        use crate::city::store::CityStore;
        use cityloom_model::street::ReadWay;
        use cityloom_model::street::{PieceSource, RoadSide};
        use cityloom_model::{Network, SourceWay};
        let (ports, said, storage, time) = test_ports_with_time();
        let store = CityStore::sample(ports.storage.clone());
        let edge = store.open().view(0).edges[0].uid;
        let mut street = store.open().street_editor(edge, 0).unwrap().snapshot();
        street.pieces_sourced = true;
        for piece in &mut street.segments {
            piece.source = Some(PieceSource {
                kind: piece.kind,
                read_width_mm: piece.width_mm,
                width_mm: piece.width_mm,
                direction: piece.direction,
                variants: Vec::new(),
                side: RoadSide::Middle,
                lanes: Vec::new(),
                ways: vec![ReadWay { id: 7, version: Some(3), against: false }],
                tracks: Vec::new(),
            });
        }
        let way = SourceWay { id: 7, version: Some(3), tags: [("name".to_string(), tag.to_string())].into() };
        assert!(store.keep_network(&Network { ways: vec![way], ..Network::default() }));
        let binding = CityBinding::street(store, edge);
        let editor = Editor::from_street(&street, &street, 0);
        let vm = StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), editor, Some(std::rc::Rc::new(binding.clone())), std::rc::Rc::new(NoAreas));
        let uid = street.segments[0].uid;
        (Rig { vm, said, time, storage }, binding, uid)
    }

    fn name_tag(source: Option<crate::street::vm::osm_source::OsmSource>) -> Option<String> {
        use crate::street::vm::osm_source::OsmSource;
        let (OsmSource::AsRead(read) | OsmSource::Edited { read, .. }) = source? else { return None };
        read.ways[0].tags.as_ref()?.others.iter().find(|(k, _)| k == "name").map(|(_, v)| v.clone())
    }

    #[test]
    fn the_section_reads_the_kept_networks_ways_once() {
        let (r, binding, uid) = sourced_rig("Main");
        assert_eq!(name_tag(r.vm.osm_source(uid)).as_deref(), Some("Main"));
        // the network goes: what the page read stays
        assert!(binding.store.keep_network(&cityloom_model::Network::default()));
        assert_eq!(name_tag(r.vm.osm_source(uid)).as_deref(), Some("Main"));
        assert_eq!(r.vm.osm_source(uid + 1000), None, "no such piece");
    }

    #[test]
    fn the_sample_street_without_a_binding_has_no_ways_to_show() {
        let r = rig(0);
        let uid = first(&r.vm);
        assert_eq!(r.vm.osm_source(uid), Some(crate::street::vm::osm_source::OsmSource::SavedBefore));
    }

    #[test]
    fn a_piece_of_another_stretch_shows_that_stretch_s_source() {
        use crate::street::vm::osm_source::OsmSource;
        let (r, _binding, uid) = sourced_rig("Main");
        let mut street = r.vm.read(|e| e.snapshot());
        let mut own = street.segments.clone();
        own[0].source.as_mut().unwrap().ways[0].id = 8;
        // a section of its own holds other pieces: one that only reads other ways is the base section
        own[1].width_mm += 100;
        street = crate::street::model::zoned(street, &[0, 50_000], 100_000);
        street.zones[1].segments = Some(own);
        let editor = Editor::from_street(&street, &street, 0);
        let vm = StreetVm::new(r.vm.ports.clone(), crate::shared::testing::i18n_for(Locale::En), editor, r.vm.home.clone(), std::rc::Rc::new(NoAreas));
        let way_of = |vm: &StreetVm| match vm.osm_source(uid) {
            Some(OsmSource::AsRead(read) | OsmSource::Edited { read, .. }) => read.ways[0].id,
            other => panic!("{other:?}"),
        };
        assert_eq!(way_of(&vm), 7, "the first stretch");
        vm.select_zone(1);
        assert_eq!(way_of(&vm), 8, "the second stretch's own section");
    }

    #[test]
    fn an_edited_street_kept_before_sources_still_says_so() {
        use crate::street::vm::osm_source::OsmSource;
        let (r, binding) = city_rig();
        // the city's street as a document before sources kept it: no source on any piece, not sourced
        let edge = binding_edge(&binding);
        let street = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
        assert!(!street.pieces_sourced && street.segments.iter().all(|p| p.source.is_none()));
        assert!(binding.store.write_street(edge, street));
        let uids: Vec<u32> = r.vm.view_now().segments.iter().map(|s| s.uid).collect();
        assert!(uids.iter().all(|&u| r.vm.osm_source(u) == Some(OsmSource::SavedBefore)));
        assert!(r.vm.apply(|e| e.nudge_width(uids[0], 100)));
        r.vm.flush();
        assert!(uids.iter().all(|&u| r.vm.osm_source(u) == Some(OsmSource::SavedBefore)), "also after an edit is kept");
        let kept = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
        assert!(!kept.pieces_sourced);
    }

    fn binding_edge(binding: &CityBinding) -> u32 {
        let edge = binding.edge().unwrap();
        edge
    }

    #[test]
    fn a_scenario_is_duplicated_renamed_and_deleted_once_the_delete_is_confirmed() {
        use crate::shared::scenarios::ScenarioHost;
        let (r, binding) = city_rig();
        assert!(!r.vm.duplicate_scenario("Copy") && !r.vm.rename_scenario("Copy") && !r.vm.delete_scenario(), "the baseline is none of these");
        assert!(r.vm.create_scenario("Wider bike lane"));
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.nudge_width(uid, 200)));
        let edited = width(&r);
        assert!(r.vm.duplicate_scenario("Parking kept"));
        assert_eq!(last_said(&r), "Scenario “Wider bike lane” duplicated as “Parking kept”. Now editing the copy.");
        assert_eq!(width(&r), edited, "the copy has the edit just made");
        assert!(r.vm.rename_scenario("Parking kept, wider"));
        assert_eq!(last_said(&r), "Scenario “Parking kept” renamed “Parking kept, wider”.");
        assert!(!r.vm.delete_scenario(), "the first press asks");
        assert!(r.vm.scenario_state().asking_delete_now());
        assert_eq!(last_said(&r), "Delete scenario “Parking kept, wider”? Press Confirm delete to delete it.");
        assert!(r.vm.delete_scenario());
        assert_eq!(last_said(&r), "Scenario “Parking kept, wider” deleted. Now showing the baseline.");
        assert_eq!(r.vm.scenario_state().active_now(), None);
        assert_eq!(binding.scenarios().len(), 1);
        assert!(r.vm.switch_scenario(Some(binding.scenarios()[0].0)));
        assert!(!r.vm.delete_scenario());
        assert!(r.vm.switch_scenario(None));
        assert!(!r.vm.scenario_state().asking_delete_now(), "anything else done withdraws the question");
    }

    #[test]
    fn each_refusal_is_announced_and_kept_for_the_name_field_in_the_language_of_the_page() {
        use crate::shared::scenarios::ScenarioHost;
        let (r, _) = city_rig();
        assert!(r.vm.create_scenario("Wider bike lane"));
        r.said.take();
        let state = r.vm.scenario_state();
        assert!(!r.vm.create_scenario("   "));
        assert_eq!(last_said(&r), "Give the scenario a name.");
        assert_eq!(state.refusal().map(|s| s.key), Some("scenario-name-empty"));
        assert!(!r.vm.create_scenario(&"x".repeat(61)));
        assert_eq!(last_said(&r), "A scenario name can be at most 60 characters long.");
        r.vm.i18n().set(Locale::FrCa);
        assert!(!r.vm.create_scenario("wider BIKE lane"));
        assert_eq!(last_said(&r), "Un autre scénario s’appelle déjà «\u{a0}wider BIKE lane\u{a0}».");
        for i in 1..8 {
            assert!(r.vm.create_scenario(&format!("S{i}")));
        }
        assert!(!r.vm.create_scenario("One more"));
        assert_eq!(last_said(&r), "Un lieu garde au plus 8 scénarios. Supprimez-en un pour en créer un autre.");
        assert!(!r.vm.switch_scenario(Some(99)));
        assert_eq!(last_said(&r), "Ce scénario n’existe plus.");
        assert!(r.vm.switch_scenario(None));
        assert_eq!(state.refusal(), None, "an action done clears the refusal");
    }

    #[test]
    fn a_street_outside_the_city_offers_no_scenarios() {
        use crate::shared::scenarios::ScenarioHost;
        let r = rig(0);
        assert!(!r.vm.scenarios_offered());
        assert!(!r.vm.create_scenario("Wider bike lane") && !r.vm.switch_scenario(None));
    }

    #[test]
    fn a_sync_reloads_the_scenario_shown_and_falls_back_to_the_baseline_when_it_is_gone() {
        use crate::shared::scenarios::Action;
        use crate::shared::scenarios::ScenarioHost;
        use crate::sync::hub;
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        assert!(r.vm.create_scenario("Wider bike lane"));
        let id = r.vm.scenario_state().active_now().unwrap();
        let baseline = width(&r);
        // another tab edits the scenario
        let mut s = binding.street_editor(Some(id)).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert_eq!(binding.keep_street_in(s, Some(id)), Ok(()));
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert_eq!(width(&r), baseline - 100, "the scenario shown, as the other tab left it");
        assert!(!r.vm.view_now().can_undo && !r.vm.undo(), "its history starts at the design reloaded, not at the import");
        assert_eq!(width(&r), baseline - 100);
        // (a refused undo still asks the keeper to write: that write is done before the other tab acts)
        r.vm.flush();
        // and then deletes it
        binding.act(Action::Delete(id)).unwrap();
        r.said.take();
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert_eq!(r.vm.scenario_state().active_now(), None);
        assert_eq!(r.said.take(), ["That scenario is no longer here: it was deleted elsewhere. Now showing the baseline."]);
        assert!(r.vm.scenario_state().items().is_empty());
        assert_eq!(width(&r), baseline);
        assert!(!r.vm.view_now().can_undo, "the baseline shown starts a history of its own");
        hub::reset();
    }

    #[test]
    fn an_edit_of_a_scenario_deleted_elsewhere_shows_the_baseline_says_so_and_leaves_the_storage_warning_for_real_failures() {
        use crate::shared::scenarios::Action;
        use crate::shared::scenarios::ScenarioHost;
        let (r, binding) = city_rig();
        let baseline = width(&r);
        assert!(r.vm.create_scenario("Wider bike lane"));
        let id = r.vm.scenario_state().active_now().unwrap();
        // another tab deletes it, and this one goes on editing it
        binding.act(Action::Delete(id)).unwrap();
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.nudge_width(uid, 200)));
        r.said.take();
        r.time.advance(1_000);
        assert_eq!(
            r.said.take(),
            ["That scenario is no longer here: it was deleted elsewhere, so your last change to it was not kept. Now showing the baseline."]
        );
        assert_eq!(r.vm.scenario_state().active_now(), None);
        assert!(r.vm.scenario_state().items().is_empty());
        assert_eq!((width(&r), kept_width(&binding, None)), (baseline, baseline), "the edit did not reach the baseline");
        assert!(!r.vm.view_now().can_undo, "the baseline shown starts a history of its own");
        // a storage that really fails is still said
        r.storage.refuse(crate::city::edits::EDITS_KEY);
        assert!(r.vm.apply(|e| e.nudge_width(uid, 200)));
        r.time.advance(1_000);
        assert_eq!(r.said.take().last().map(String::as_str), Some("This browser is not keeping your changes, so other pages will not see them."));
    }

    const GONE_EDIT: &str = "That scenario is no longer here: it was deleted elsewhere, so your last change to it was not kept. Now showing the baseline.";

    #[test]
    fn an_action_whose_flush_finds_the_scenario_gone_stops_there_with_the_baseline_shown() {
        use crate::shared::scenarios::Action;
        use crate::shared::scenarios::ScenarioHost;
        let actions: [(&str, fn(&StreetVm) -> bool); 5] = [
            ("switch", |vm| vm.switch_scenario(None)),
            ("create", |vm| vm.create_scenario("Parking kept")),
            ("duplicate", |vm| vm.duplicate_scenario("Copy")),
            ("rename", |vm| vm.rename_scenario("Renamed")),
            ("delete", |vm| vm.delete_scenario()),
        ];
        for (what, action) in actions {
            let (r, binding) = city_rig();
            let baseline = width(&r);
            assert!(r.vm.create_scenario("Wider bike lane"));
            let id = r.vm.scenario_state().active_now().unwrap();
            let uid = first(&r.vm);
            // an edit waits in the keeper while another tab deletes the scenario
            assert!(r.vm.apply(|e| e.nudge_width(uid, 200)));
            binding.act(Action::Delete(id)).unwrap();
            r.said.take();
            assert!(!action(&r.vm), "{what}: it stops once the flush found the scenario gone");
            assert_eq!(r.said.take(), [GONE_EDIT], "{what}: only the lost edit is said");
            assert_eq!(r.vm.scenario_state().refusal(), None, "{what}: no refusal is left under the field");
            assert_eq!(r.vm.scenario_state().active_now(), None, "{what}");
            assert!(binding.scenarios().is_empty(), "{what}: nothing was made");
            assert_eq!((width(&r), kept_width(&binding, None)), (baseline, baseline), "{what}: the baseline is unchanged");
        }
    }

    #[test]
    fn a_scenario_deleted_elsewhere_while_only_a_piece_was_chosen_in_it_says_no_change_was_lost() {
        use crate::shared::scenarios::Action;
        use crate::shared::scenarios::ScenarioHost;
        let (r, binding) = city_rig();
        assert!(r.vm.create_scenario("Wider bike lane"));
        let id = r.vm.scenario_state().active_now().unwrap();
        // choosing a piece and a refused undo ask the keeper to write, though nothing changed
        r.vm.select(Some(first(&r.vm)));
        assert!(!r.vm.undo());
        binding.act(Action::Delete(id)).unwrap();
        r.said.take();
        r.time.advance(1_000);
        assert_eq!(r.said.take(), ["That scenario is no longer here: it was deleted elsewhere. Now showing the baseline."]);
        assert_eq!(r.vm.scenario_state().active_now(), None);
    }

    #[test]
    fn the_baseline_shown_for_a_scenario_deleted_elsewhere_keeps_the_piece_chosen() {
        use crate::shared::scenarios::Action;
        use crate::shared::scenarios::ScenarioHost;
        let (r, binding) = city_rig();
        assert!(r.vm.create_scenario("Wider bike lane"));
        let id = r.vm.scenario_state().active_now().unwrap();
        let uid = r.vm.view_now().segments[1].uid;
        r.vm.select(Some(uid));
        assert!(r.vm.apply(|e| e.nudge_width(uid, 200)));
        binding.act(Action::Delete(id)).unwrap();
        r.time.advance(1_000);
        assert_eq!(r.vm.scenario_state().active_now(), None);
        assert_eq!(r.vm.view_now().selected, Some(uid), "the piece is still chosen in the baseline, which has it");
        assert_eq!(r.vm.level(), Level::Piece, "and the details panel still shows it");
    }

    #[test]
    fn shown_read_only_the_scenarios_can_be_looked_at_and_no_action_on_them_is_taken() {
        use crate::shared::ports::{Storage, test_ports};
        use crate::shared::scenarios::ScenarioHost;
        use crate::shared::scoped::ScopedStorage;
        let (ports, said, root) = test_ports();
        // a scenario made on a page that could edit, then the project opened read-only
        let writable: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root.clone(), "p1"));
        let edge = CityStore::sample(writable.clone()).open().view(0).edges[0].uid;
        let id = CityStore::sample(writable).change_street_scenarios(edge, |s, base| s.create("Wider bike lane", base.clone())).unwrap();
        let storage: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root.clone(), "p1").only_to_read());
        let store = CityStore::sample(storage.clone());
        let street = store.open().street_editor(edge, 0).unwrap();
        let binding = CityBinding::street(store, edge);
        let vm = StreetVm::new(
            Ports { storage, ..ports },
            crate::shared::testing::i18n_for(Locale::En),
            street,
            Some(std::rc::Rc::new(binding.clone())),
            std::rc::Rc::new(NoAreas),
        );
        assert!(vm.scenarios_offered());
        assert!(vm.switch_scenario(Some(id)), "looking at a scenario is choosing, which goes on");
        said.take();
        let refused = "This design is open read-only: nothing can be changed.";
        let actions: [(&str, &dyn Fn() -> bool); 5] = [
            ("create", &|| vm.create_scenario("Parking kept")),
            ("duplicate", &|| vm.duplicate_scenario("Copy")),
            ("rename", &|| vm.rename_scenario("Renamed")),
            ("delete", &|| vm.delete_scenario()),
            ("delete again", &|| vm.delete_scenario()),
        ];
        for (what, action) in actions {
            assert!(!action(), "{what}");
            assert_eq!(said.take(), [refused], "{what}: refused as every edit is, not as a storage failure");
        }
        assert_eq!(vm.scenario_state().refusal(), None);
        assert_eq!(binding.scenarios(), [(id, "Wider bike lane".to_string())], "nothing changed");
    }

    /// Another device's edit of the rig's street, applied to the city.
    fn remote_edit(binding: &CityBinding) {
        let edge = binding.edge().unwrap();
        let mut s = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(binding.store.write_street(edge, s));
    }

    #[test]
    fn a_street_changed_by_a_sync_is_reloaded_and_announced_and_one_that_did_not_change_is_left_alone() {
        use crate::sync::hub;
        use crate::sync::model::{Change, Id, Kind, Origin};
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        let before = r.vm.core.read(|e| e.snapshot().segments[0].width_mm);
        remote_edit(&binding);
        let own = binding.record().unwrap();
        r.said.take();
        hub::publish(&[Change { id: own.clone(), origin: Origin::Remote }]);
        assert_eq!(r.vm.core.read(|e| e.snapshot().segments[0].width_mm), before - 100);
        assert_eq!(r.said.take(), ["Updated from another device."]);
        // the same news again changes nothing and says nothing
        hub::publish(&[Change { id: own.clone(), origin: Origin::Remote }]);
        assert!(r.said.take().is_empty());
        // a change of another kind is none of this page's business
        hub::publish(&[Change { id: Id::new(Kind::Rule, "r-1"), origin: Origin::Remote }]);
        assert!(r.said.take().is_empty());
    }

    #[test]
    fn a_street_whose_own_change_lost_says_so_and_in_french_when_the_page_is() {
        use crate::sync::hub;
        use crate::sync::model::{Change, Origin};
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        remote_edit(&binding);
        r.vm.i18n().set(Locale::FrCa);
        r.said.take();
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Replaced }]);
        assert_eq!(r.said.take(), ["Votre modification de ce lieu a été remplacée par une plus récente."]);
    }

    #[test]
    fn a_sync_asking_the_editor_to_flush_has_what_is_waiting_written_first() {
        use crate::sync::hub;
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.nudge_width(uid, 100)));
        assert_eq!(binding.store.open().view(0).edited, 0, "the save waits for its moment");
        hub::flush();
        assert_eq!(binding.store.open().view(0).edited, 1, "a sync is about to read the stores");
    }

    #[test]
    fn a_reload_keeps_the_selected_piece_and_a_drag_under_way_that_the_sync_did_not_touch_goes_on() {
        use crate::sync::hub;
        use crate::sync::model::{Change, Origin};
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        let uid = first(&r.vm);
        r.vm.select(Some(uid));
        remote_edit(&binding);
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert_eq!(r.vm.view_now().selected, Some(uid), "the selection survives the reload");
        // a drag under way, not yet written: a sync of this very street writes it first, so nothing differs
        r.vm.edit(|e| e.begin_gesture());
        assert!(r.vm.quiet(|e| e.nudge_width(uid, 100)));
        let dragged = r.vm.core.read(|e| e.snapshot());
        r.said.take();
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert!(r.said.take().is_empty());
        assert_eq!(r.vm.core.read(|e| e.snapshot()), dragged);
        r.vm.end_gesture(true);
        assert!(r.vm.view_now().can_undo, "the drag is still one undoable edit");
    }

    #[test]
    fn an_edit_made_a_moment_before_a_sync_is_not_lost_and_nothing_is_announced() {
        use crate::sync::hub;
        use crate::sync::model::{Change, Origin};
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.nudge_width(uid, 100)));
        let edited = r.vm.core.read(|e| e.snapshot());
        assert_eq!(binding.store.open().view(0).edited, 0, "still waiting in the keeper");
        r.said.take();
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert_eq!(r.vm.core.read(|e| e.snapshot()), edited, "the later edit wins");
        assert!(r.said.take().is_empty());
        assert_eq!(binding.store.open().view(0).edited, 1, "and it was written, to be sent on the next run");
    }

    #[test]
    fn another_streets_change_does_not_touch_this_editor() {
        use crate::sync::hub;
        use crate::sync::model::{Change, Id, Kind, Origin};
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.nudge_width(uid, 100)));
        r.said.take();
        hub::publish(&[Change { id: Id::new(Kind::Street, "another"), origin: Origin::Remote }]);
        assert!(r.said.take().is_empty());
        assert_eq!(binding.store.open().view(0).edited, 0, "not even written: the news is not about this street");
    }

    #[test]
    fn a_reload_during_a_drag_when_the_city_differs_refuses_the_drag_that_follows() {
        use crate::sync::hub;
        use crate::sync::model::{Change, Origin};
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        r.vm.edit(|e| e.begin_gesture());
        r.time.advance(1_000); // nothing waits to be written
        assert_eq!(r.time.pending(), 0);
        remote_edit(&binding);
        // the drag has not changed anything yet, so the city's newer street wins
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert!(!r.vm.quiet(|e| e.resize_boundary(0, 50)), "the drag's next step is refused");
        let reloaded = r.vm.core.read(|e| e.snapshot());
        r.said.take();
        r.vm.end_gesture(true);
        assert_eq!(r.vm.core.read(|e| e.snapshot()), reloaded, "ending the dead drag changes nothing");
        assert!(r.said.take().is_empty());
    }

    fn first(vm: &StreetVm) -> u32 {
        vm.view_now().segments[0].uid
    }

    #[test]
    fn an_edit_counts_and_a_view_is_built_once_per_edit() {
        let r = rig(0);
        let (a, version, uid) = (r.vm.view_now(), r.vm.version(), first(&r.vm));
        assert!(Rc::ptr_eq(&a, &r.vm.view_now()));
        assert!(r.vm.edit(|e| e.nudge_width(uid, 100)));
        assert_eq!(version.get_untracked(), 1);
        let b = r.vm.view_now();
        assert!(!Rc::ptr_eq(&a, &b));
        assert_eq!(b.revisions.len(), 1);
    }

    #[test]
    fn the_units_start_in_metres_and_changing_them_is_not_an_edit() {
        let r = rig(0);
        assert_eq!(r.vm.units_now(), Units::Metres);
        let a = r.vm.view_now();
        r.vm.set_units(Units::Feet);
        assert_eq!(r.vm.units_now(), Units::Feet);
        assert!(Rc::ptr_eq(&a, &r.vm.view_now()));
        assert_eq!(r.vm.version().get_untracked(), 0);
    }

    #[test]
    fn an_edit_is_announced_and_a_refused_one_is_not() {
        let r = rig(0);
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.remove(uid)));
        assert!(r.said.take()[0].ends_with(". 3.3 m left to use."));
        assert!(!r.vm.apply(|e| e.remove(uid)));
        assert!(r.said.take().is_empty());
    }

    // ---- the summary of the last change (#64) ----

    fn says(r: &Rig, impact: &Impact) -> Vec<String> {
        let (i18n, units) = (r.vm.i18n().clone(), r.vm.units_now());
        let mut lines = vec![text::say_now(&i18n, units, &impact.headline)];
        lines.extend(impact.uses.iter().map(|u| text::say_now(&i18n, units, &u.said())));
        lines.extend(impact.now_passing.iter().map(|s| format!("passes: {}", text::say_now(&i18n, units, s))));
        lines.extend(impact.now_failing.iter().map(|s| format!("fails: {}", text::say_now(&i18n, units, s))));
        lines
    }

    #[test]
    fn there_is_no_summary_until_the_street_is_changed_and_selecting_does_not_make_one() {
        let r = rig(0);
        assert_eq!(r.vm.impact_now(), None);
        let uid = first(&r.vm);
        r.vm.select(Some(uid));
        r.time.advance(2_000);
        assert_eq!(r.vm.impact_now(), None);
    }

    #[test]
    fn an_edit_is_summarized_a_moment_after_it_and_the_announcement_is_the_one_it_always_was() {
        let r = rig(0);
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.set_width(uid, 3_800)));
        assert_eq!(r.said.take(), ["Resize sidewalk. 0.5 m too wide. Make a piece narrower or remove one."]);
        assert_eq!(r.vm.impact_now(), None, "not while the person may still be editing");
        r.time.advance(599);
        assert_eq!(r.vm.impact_now(), None);
        r.time.advance(1);
        let impact = r.vm.impact_now().unwrap();
        assert_eq!(impact.cause, Cause::Edit);
        assert_eq!(says(&r, &impact), ["Resize sidewalk", "Walking: 6.6 m \u{2192} 7.1 m (0.5 m more)", "fails: Fits the street width"]);
        assert!(r.said.take().is_empty(), "the summary is shown, not announced by the announcer");
    }

    #[test]
    fn a_run_of_edits_is_summarized_once_by_its_last_and_never_while_it_goes_on() {
        let r = rig(0);
        let uid = first(&r.vm);
        for width in [3_400, 3_500, 3_600] {
            assert!(r.vm.apply(|e| e.set_width(uid, width)));
            r.time.advance(300);
            assert_eq!(r.vm.impact_now(), None, "each edit puts the summary off");
        }
        r.time.advance(300);
        let impact = r.vm.impact_now().unwrap();
        assert_eq!(impact.uses.iter().map(|u| (u.before_mm, u.after_mm)).collect::<Vec<_>>(), [(6_800, 6_900)], "the last edit only");
        assert_eq!(r.time.pending(), 0);
    }

    #[test]
    fn a_refused_edit_leaves_the_summary_as_it_was() {
        let r = rig(0);
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.remove(uid)));
        r.time.advance(600);
        let shown = r.vm.impact_now();
        assert!(!r.vm.apply(|e| e.remove(uid)));
        r.time.advance(2_000);
        assert_eq!(r.vm.impact_now(), shown);
        assert!(shown.is_some());
    }

    #[test]
    fn undo_redo_and_start_over_are_summarized_as_the_reverse_and_the_edit_again() {
        let r = rig(0);
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.set_width(uid, 3_800)));
        r.time.advance(600);
        let edit = r.vm.impact_now().unwrap();
        assert!(r.vm.undo());
        r.time.advance(600);
        let undo = r.vm.impact_now().unwrap();
        assert_eq!(says(&r, &undo), ["Undone: Resize sidewalk", "Walking: 7.1 m \u{2192} 6.6 m (0.5 m less)", "passes: Fits the street width"]);
        assert!(r.vm.redo());
        r.time.advance(600);
        let redo = r.vm.impact_now().unwrap();
        assert_eq!(says(&r, &redo)[0], "Redone: Resize sidewalk");
        assert_eq!((redo.uses, redo.now_failing), (edit.uses, edit.now_failing));
        assert!(r.vm.reset());
        r.time.advance(600);
        let over = r.vm.impact_now().unwrap();
        assert_eq!(says(&r, &over), ["Started over", "Walking: 7.1 m \u{2192} 6.6 m (0.5 m less)", "passes: Fits the street width"]);
        assert!(r.vm.undo());
        r.time.advance(600);
        assert_eq!(says(&r, &r.vm.impact_now().unwrap())[0], "Undone: Reset to existing");
    }

    #[test]
    fn a_measure_and_make_pedestrian_are_one_change_each() {
        use crate::shared::catalogue::kind_index;
        let r = rig(0);
        let sidewalk = kind_index("sidewalk").unwrap();
        assert!(r.vm.apply(|e| e.make_pedestrian(sidewalk)));
        r.time.advance(600);
        let impact = r.vm.impact_now().unwrap();
        assert_eq!(says(&r, &impact)[0], "Made pedestrian");
        assert!(impact.class.is_some() && impact.uses.iter().any(|u| u.mode == crate::shared::catalogue::Mode::Vehicle && u.after_mm == 0));
        let r = rig(1);
        let code = r.vm.transform_choices().transit[0].1[0];
        assert!(r.vm.apply_measure(code));
        r.time.advance(600);
        assert_eq!(r.vm.view_now().revisions.len(), 1);
        assert!(!r.vm.impact_now().unwrap().is_empty());
    }

    #[test]
    fn a_change_that_does_nothing_to_space_or_checks_says_so() {
        let r = rig(0);
        assert!(r.vm.set_speed(Some(30)));
        r.time.advance(600);
        assert!(r.vm.impact_now().unwrap().is_empty());
    }

    #[test]
    fn the_summary_is_for_the_edit_made_here_and_a_sync_reload_clears_it() {
        use crate::sync::hub;
        use crate::sync::model::{Change, Origin};
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.set_width(uid, 3_000)));
        r.time.advance(600);
        assert!(r.vm.impact_now().is_some());
        remote_edit(&binding);
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert_eq!(r.vm.impact_now(), None);
    }

    #[test]
    fn a_street_inside_an_area_is_summarized_against_the_area_s_rule_too() {
        use crate::restriction::model::Rule;
        use crate::shared::catalogue::kind_index;
        let r = bendville_rig(&[("Car zone", Rule::CarFree, 0.0)]);
        assert!(r.vm.apply(|e| e.make_pedestrian(kind_index("sidewalk").unwrap())));
        r.time.advance(600);
        assert!(says(&r, &r.vm.impact_now().unwrap()).contains(&"passes: Area rule: Car zone".to_string()));
        assert!(r.vm.undo());
        r.time.advance(600);
        assert!(says(&r, &r.vm.impact_now().unwrap()).contains(&"fails: Area rule: Car zone".to_string()));
    }

    #[test]
    fn the_street_says_what_it_says_in_the_language_the_shell_switches() {
        let r = rig(0);
        let uid = first(&r.vm);
        // The shell holds this same instance, so a switch there is a switch here.
        let shell = r.vm.i18n().clone();
        shell.set(Locale::FrCa);
        r.vm.select(Some(uid));
        assert_eq!(r.said.take(), vec!["Trottoir, 3,3\u{a0}m, 1 sur 6"]);
        shell.set(Locale::En);
        r.vm.select(Some(uid));
        assert_eq!(r.said.take(), vec!["Sidewalk, 3.3 m, 1 of 6"]);
    }

    #[test]
    fn a_quiet_change_says_nothing_but_still_counts_as_an_edit() {
        let r = rig(0);
        let uid = first(&r.vm);
        assert!(r.vm.quiet(|e| e.nudge_width(uid, 100)));
        assert!(r.said.take().is_empty());
        assert_eq!(r.vm.version().get_untracked(), 1);
    }

    #[test]
    fn selecting_announces_the_piece_and_clearing_says_nothing() {
        let r = rig(0);
        r.vm.select(Some(first(&r.vm)));
        assert_eq!(r.said.take(), vec!["Sidewalk, 3.3 m, 1 of 6"]);
        r.vm.select(None);
        assert!(r.said.take().is_empty());
        r.vm.select_relative(1);
        assert_eq!(r.said.take().len(), 1);
    }

    #[test]
    fn a_gesture_is_one_edit_when_it_ends_and_nothing_when_it_changed_nothing() {
        let r = rig(0);
        r.vm.select(Some(first(&r.vm)));
        r.said.take();
        r.vm.quiet(|e| e.begin_gesture());
        assert!(r.vm.quiet(|e| e.resize_boundary(0, 200)));
        assert_eq!(r.vm.view_now().revisions.len(), 0);
        r.vm.end_gesture(true);
        assert_eq!(r.vm.view_now().revisions.len(), 1);
        assert!(r.said.take()[0].contains(". "));
        r.vm.quiet(|e| e.begin_gesture());
        r.vm.end_gesture(true);
        assert!(r.said.take().is_empty(), "a gesture that changed nothing says nothing");
        r.vm.quiet(|e| e.begin_gesture());
        r.vm.quiet(|e| e.resize_boundary(0, 300));
        r.vm.end_gesture(false);
        assert_eq!(r.vm.view_now().revisions.len(), 1);
    }

    #[test]
    fn undo_redo_and_start_over_are_announced() {
        let r = rig(0);
        let uid = first(&r.vm);
        r.vm.edit(|e| e.remove(uid));
        assert!(r.vm.undo());
        assert_eq!(r.said.take(), vec!["Undone. Every metre of the street is used."]);
        assert!(r.vm.redo());
        assert_eq!(r.said.take(), vec!["Redone. 3.3 m left to use."]);
        assert!(r.vm.reset());
        assert_eq!(r.said.take(), vec!["Started over from the street as it is today. Undo brings your changes back."]);
        // Starting over can itself be undone, which brings the changes back.
        assert!(r.vm.undo());
        assert_eq!(r.said.take(), vec!["Undone. 3.3 m left to use."]);
    }

    #[test]
    fn the_transform_choices_list_all_five_templates_and_say_why_one_does_not_fit() {
        use crate::street::model::{Template, TemplateRefusal};
        let r = rig(2);
        let menu = r.vm.transform_choices();
        assert_eq!(menu.templates.len(), 5);
        let bus = menu.templates.iter().find(|t| t.template == Template::BusCorridor).unwrap();
        assert!(matches!(bus.refusal, Some(TemplateRefusal::TooNarrow { .. })));
        let before = r.vm.view_now().revisions.len();
        assert!(!r.vm.apply_template(Template::BusCorridor));
        let said = r.said.take();
        assert_eq!(said.len(), 1);
        assert!(said[0].starts_with("Bus corridor needs a street at least 13.8 m wide."), "{said:?}");
        assert_eq!(r.vm.view_now().revisions.len(), before, "a refusal changes nothing");
    }

    #[test]
    fn a_template_is_one_announced_undo_step_and_start_over_restores_the_street() {
        use crate::street::model::Template;
        let r = rig(0);
        let first = r.vm.view_now().segments.iter().map(|s| (s.kind, s.width_mm)).collect::<Vec<_>>();
        assert!(r.vm.apply_template(Template::School));
        // the edit, then what the School street did part by part
        let said = r.said.take();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[1].contains("The speed limit there is 30 km/h."), "{said:?}");
        assert!(said[1].contains("No raised table was added."), "{said:?}");
        assert_eq!(r.vm.view_now().revisions.len(), 1);
        assert_eq!(r.vm.view_now().revisions[0].label.key, "rev-template");
        assert!(r.vm.undo());
        assert_eq!(r.vm.view_now().segments.iter().map(|s| (s.kind, s.width_mm)).collect::<Vec<_>>(), first);
        assert!(r.vm.apply_template(Template::Greenway) && r.vm.reset());
        assert_eq!(r.vm.view_now().segments.iter().map(|s| (s.kind, s.width_mm)).collect::<Vec<_>>(), first);
    }

    #[test]
    fn a_measure_is_announced_when_it_is_arranged_and_refused_in_words_when_it_is_not() {
        let r = rig(1);
        assert!(r.vm.apply_measure("B1"));
        assert_eq!(r.said.take().len(), 1);
        assert!(!r.vm.apply_measure("B2"));
        assert_eq!(r.said.take(), vec!["That measure does not suit this street."]);
    }

    #[test]
    fn what_is_announced_after_an_edit_and_a_refusal_is_said_in_the_language_of_the_page() {
        let (ports, said, _storage, _time) = test_ports_with_time();
        let i18n = crate::shared::testing::i18n_for(Locale::En);
        let vm = StreetVm::new(ports, i18n.clone(), Editor::new(1), None, std::rc::Rc::new(NoAreas));
        i18n.set(Locale::FrCa);
        let uid = first(&vm);
        assert!(vm.apply(|e| e.remove(uid)));
        let told = said.take();
        assert!(told[0].starts_with("Retrait\u{a0}: trottoir. Il reste 3,5\u{a0}m à utiliser"), "{told:?}");
        assert!(!vm.apply_measure("B2"));
        assert_eq!(said.take(), vec!["Cette mesure ne convient pas à cette rue."]);
        // The edit was made in French; said again in English, it follows.
        i18n.set(Locale::En);
        assert!(vm.undo() && vm.redo());
        assert_eq!(said.take().last().unwrap(), "Redone. 3.5 m left to use.");
    }

    #[test]
    fn what_is_announced_follows_the_units() {
        let r = rig(0);
        r.vm.set_units(Units::Feet);
        let uid = first(&r.vm);
        r.vm.apply(|e| e.remove(uid));
        assert!(r.said.take()[0].ends_with(". 10.8 ft left to use."));
    }

    #[test]
    fn a_sandbox_keeps_nothing_in_storage() {
        use crate::shared::ports::Storage;
        let r = rig(0);
        let uid = first(&r.vm);
        r.vm.edit(|e| e.nudge_width(uid, 100));
        r.time.advance(1_000);
        assert_eq!(r.time.pending(), 0);
        assert_eq!(r.storage.recall(crate::city::edits::EDITS_KEY), None);
    }

    #[test]
    fn what_is_made_of_a_city_street_is_kept_in_the_city_a_moment_after_the_last_change() {
        let (r, binding) = city_rig();
        let uid = first(&r.vm);
        assert!(r.vm.edit(|e| e.nudge_width(uid, 100)));
        r.time.advance(200);
        assert_eq!(binding.store.open().view(0).edited, 0, "not yet");
        r.time.advance(100);
        assert_eq!(binding.store.open().view(0).edited, 1);
        assert!(r.said.take().is_empty());
    }

    #[test]
    fn leaving_the_page_keeps_what_is_waiting_at_once() {
        let (r, binding) = city_rig();
        let uid = first(&r.vm);
        r.vm.edit(|e| e.nudge_width(uid, 100));
        r.vm.flush();
        assert_eq!(binding.store.open().view(0).edited, 1);
    }

    #[test]
    fn a_city_that_cannot_be_written_is_said_once_and_the_page_goes_on() {
        let (r, _) = city_rig();
        r.storage.blocked(true);
        let uid = first(&r.vm);
        r.vm.edit(|e| e.nudge_width(uid, 100));
        r.time.advance(300);
        r.vm.edit(|e| e.nudge_width(uid, 100));
        r.time.advance(300);
        assert_eq!(
            r.said.take(),
            vec![crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En).tr_now("not-kept", &crate::shared::i18n::Args::new())]
        );
        assert_eq!(r.vm.view_now().revisions.len(), 2);
    }

    #[test]
    fn a_city_that_cannot_be_written_is_said_in_the_language_of_the_page() {
        let (r, _) = city_rig();
        r.vm.i18n().set(Locale::FrCa);
        r.storage.blocked(true);
        let uid = first(&r.vm);
        r.vm.edit(|e| e.nudge_width(uid, 100));
        r.time.advance(300);
        r.vm.edit(|e| e.nudge_width(uid, 100));
        r.time.advance(300);
        assert_eq!(r.said.take(), vec!["Ce navigateur ne conserve pas vos modifications, alors les autres pages ne les verront pas."]);
    }

    #[test]
    fn a_scenario_the_browser_cannot_keep_is_said_and_not_made() {
        use crate::shared::scenarios::ScenarioHost;
        let (r, _) = city_rig();
        r.storage.blocked(true);
        r.said.take();
        assert!(!r.vm.create_scenario("Wider bike lane"));
        assert_eq!(r.said.take(), vec![crate::shared::testing::i18n_for(Locale::En).tr_now("not-kept", &crate::shared::i18n::Args::new())]);
        assert!(r.vm.scenario_state().items().is_empty(), "no scenario is listed");
        assert_eq!(r.vm.scenario_state().active_now(), None, "the baseline is still shown");
    }

    #[test]
    fn a_typed_length_that_is_not_a_number_is_said() {
        let r = rig(0);
        r.vm.say_bad_number();
        assert_eq!(r.said.take(), ["That is not a number."]);
        r.vm.i18n().set(Locale::FrCa);
        r.vm.say_bad_number();
        assert_eq!(r.said.take(), ["Ce n’est pas un nombre."]);
    }

    use crate::restriction::fixtures::{bent_midpoint, bent_store, square};
    use crate::restriction::model::Rule;
    use crate::restriction::on_street::HeldAreas;
    use crate::restriction::store::RestrictionStore;

    /// Bendville's street on its page, with the areas kept first.
    fn bendville_rig(areas: &[(&str, Rule, f64)]) -> Rig {
        let (ports, said, storage, time) = test_ports_with_time();
        let store = bent_store(storage.clone());
        let (_, mid) = bent_midpoint(&store);
        for (name, rule, east) in areas {
            RestrictionStore::new(storage.clone()).add(name, *rule, square([mid[0] + east, mid[1]], 0.0005)).unwrap();
        }
        let street = store.open().street_editor(1, 0).unwrap();
        let binding = CityBinding::street(store, 1);
        let areas = Rc::new(HeldAreas::holding(&ports, &binding.store, 1));
        Rig { vm: StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), street, Some(std::rc::Rc::new(binding)), areas), said, time, storage }
    }

    #[test]
    fn a_street_inside_an_area_is_checked_against_its_rule_and_follows_the_edits() {
        let r = bendville_rig(&[("Car zone", Rule::CarFree, 0.0), ("Elsewhere", Rule::CarFree, 0.05)]);
        let checks = r.vm.area_checks();
        assert_eq!(checks.len(), 1, "only the area that holds the street's midpoint");
        assert!(!checks[0].ok);
        assert_eq!(crate::shared::testing::en(&checks[0].label), "Area rule: Car zone");
        let uid = first(&r.vm);
        assert!(r.vm.apply(|e| e.remove(uid)));
        assert_eq!(crate::shared::testing::en(&r.vm.area_checks()[0].detail[1]), "It has a driving lane.");
    }

    #[test]
    fn a_street_outside_every_area_or_not_of_the_city_has_no_area_check() {
        assert!(bendville_rig(&[]).vm.area_checks().is_empty());
        assert!(rig(0).vm.area_checks().is_empty(), "a sandbox street lies nowhere");
        assert!(city_rig().0.vm.area_checks().is_empty(), "the sample city lies nowhere");
    }

    #[test]
    fn a_city_with_a_network_but_a_layout_that_lies_nowhere_has_no_area_check_even_under_an_area() {
        let (ports, _, storage, _) = test_ports_with_time();
        let everywhere = vec![[-180.0, -85.0], [180.0, -85.0], [180.0, 85.0], [-180.0, 85.0]];
        RestrictionStore::new(storage.clone()).add("Everywhere", Rule::CarFree, everywhere).unwrap();
        let store = CityStore::sample(ports.storage.clone());
        assert!(store.has_network() && store.open().origin_m().is_none());
        let edge = store.open().view(0).edges[0].uid;
        let street = store.open().street_editor(edge, 0).unwrap();
        let binding = CityBinding::street(store, edge);
        let areas = Rc::new(HeldAreas::holding(&ports, &binding.store, edge));
        assert!(StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), street, Some(std::rc::Rc::new(binding)), areas).area_checks().is_empty());
    }

    #[test]
    fn only_selecting_a_piece_of_a_place_never_edited_marks_nothing_for_the_sync() {
        let (r, _) = city_rig();
        let uid = first(&r.vm);
        r.vm.select(Some(uid));
        r.vm.flush();
        r.time.advance(1_000);
        assert_eq!(crate::shared::ports::Storage::recall(&*r.storage, crate::sync::model::SYNC_KEY), None, "looking is not editing");
    }

    // ---- zones ----

    use crate::shared::catalogue::{Side, StreetClass, kind_index};
    use crate::street::model::{Piece, Street, ZoneEnd, ZoneFrame, zoned};

    const LENGTH: i32 = 40_000;

    fn frame() -> Option<ZoneFrame> {
        Some(ZoneFrame { length_mm: LENGTH, from_end: ZoneEnd::First })
    }

    /// The sample street divided at `starts` (a 40 m street anchored at its first end), on a page of its own.
    fn zoned_rig(street: Street, starts: &[i32]) -> Rig {
        let street = zoned(street, starts, LENGTH);
        let (ports, said, storage, time) = test_ports_with_time();
        let editor = Editor::from_street(&street, &street, 0).with_frame(frame());
        Rig { vm: StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), editor, None, std::rc::Rc::new(NoAreas)), said, time, storage }
    }

    fn sample_rig(starts: &[i32]) -> Rig {
        zoned_rig(Street::sample(0, Side::Right), starts)
    }

    #[test]
    fn splitting_announces_the_edit_and_selects_the_new_section() {
        let (ports, said, _, _) = test_ports_with_time();
        let vm = StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), Editor::new(0).with_frame(frame()), None, std::rc::Rc::new(NoAreas));
        assert!(vm.split_zone(None));
        assert_eq!(said.take(), ["Step 1. Every metre of the street is used."]);
        let v = vm.view_now();
        assert_eq!((v.zones.zones.len(), v.zones.selected), (2, 1));
        vm.i18n().set(Locale::FrCa);
        assert!(vm.split_zone(Some(30_000)));
        assert_eq!(said.take(), ["Étape 2. Chaque mètre de la rue est utilisé."]);
        assert_eq!(vm.view_now().zones.selected, 2);
    }

    #[test]
    fn a_refused_split_says_why_in_the_page_language_and_changes_nothing() {
        let (ports, said, storage, time) = test_ports_with_time();
        let store = CityStore::sample(ports.storage.clone());
        let edge = store.open().view(0).edges[0].uid;
        let street = store.open().street_editor(edge, 0).unwrap().with_frame(None);
        let binding = CityBinding::street(store, edge);
        let vm = StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), street, Some(std::rc::Rc::new(binding.clone())), std::rc::Rc::new(NoAreas));
        assert!(!vm.split_zone(None));
        assert_eq!(said.take(), ["Both ends of this street are cut by the edge of the map, so it can only be changed along its whole length."]);
        assert!(vm.view_now().revisions.is_empty());
        vm.i18n().set(Locale::FrCa);
        assert!(!vm.split_zone(None));
        assert_eq!(
            said.take(),
            ["Les deux extrémités de cette rue sont coupées par le bord de la carte\u{a0}: on ne peut la modifier que sur toute sa longueur."]
        );
        time.advance(1_000);
        assert_eq!(binding.store.open().view(0).edited, 0, "nothing was kept");
        assert_eq!(crate::shared::ports::Storage::recall(&*storage, crate::sync::model::SYNC_KEY), None);
        // a stretch too short carries the minimum in the page's units
        let r = sample_rig(&[]);
        assert!(!r.vm.split_zone(Some(2_000)));
        assert_eq!(r.said.take(), ["A stretch must be at least 5.0 m long."]);
    }

    #[test]
    fn selecting_a_section_does_not_add_a_zone_level_to_the_details_panel() {
        let r = sample_rig(&[0, 10_000, 30_000]);
        let uid = first(&r.vm);
        r.vm.select(Some(uid));
        r.said.take();
        r.vm.select_zone(1);
        assert!(r.said.take().is_empty(), "the internal section choice is not announced as a zone");
        assert_eq!(r.vm.level(), Level::Street);
        assert_eq!(r.vm.view_now().zones.selected, 1);
        assert_eq!(r.vm.view_now().selected, None, "the selected piece is let go");
    }

    #[test]
    fn choosing_a_zone_beyond_the_ends_does_nothing_and_says_nothing() {
        let r = sample_rig(&[0, 10_000]);
        r.vm.select_zone(5);
        r.vm.select_zone_relative(-1);
        assert!(r.said.take().is_empty());
        assert_eq!(r.vm.view_now().zones.selected, 0);
        r.vm.select_zone_relative(1);
        r.said.take();
        r.vm.select_zone_relative(1);
        assert!(r.said.take().is_empty());
        assert_eq!(r.vm.view_now().zones.selected, 1);
    }

    fn speed_rig(speed: crate::street::model::Speed) -> Rig {
        let mut street = Street::sample(0, Side::Right);
        street.speed = speed;
        zoned_rig(street, &[0])
    }

    #[test]
    fn the_speed_options_start_with_not_set_and_select_the_current() {
        let r = speed_rig(crate::street::model::Speed::Kmh(50));
        let o = r.vm.speed_options();
        assert_eq!(o.len(), 13);
        assert_eq!((o[0].kmh, o[0].label.as_str()), (None, "Not set"));
        assert_eq!(o[5].label, "50 km/h");
        assert_eq!(o.iter().filter(|x| x.selected).map(|x| x.kmh).collect::<Vec<_>>(), [Some(50)]);
        let none = speed_rig(crate::street::model::Speed::NotSet);
        assert_eq!(none.vm.speed_options().iter().filter(|x| x.selected).map(|x| x.kmh).collect::<Vec<_>>(), [None]);
    }

    #[test]
    fn a_zone_may_follow_the_streets_speed_and_the_control_offers_that_where_there_are_zones() {
        let mut street = Street::sample(0, Side::Right);
        street.speed = crate::street::model::Speed::Kmh(50);
        let r = zoned_rig(street, &[0, 20_000]);
        let o = r.vm.speed_options();
        assert_eq!(o.len(), 14);
        assert!(o[0].street && o[0].selected, "the zone follows the street");
        assert_eq!(o[0].label, "Same as the street: 50 km/h");
        assert_eq!(o.iter().filter(|x| x.selected).count(), 1);
        r.said.take();
        r.vm.select_zone(0);
        r.said.take();
        assert!(r.vm.set_speed(Some(30)));
        assert!(r.said.take()[0].starts_with("Speed limit 30 km/h from 0.0 m to 20.0 m"));
        let o = r.vm.speed_options();
        assert!(!o[0].selected);
        assert_eq!(o.iter().find(|x| x.selected).map(|x| x.kmh), Some(Some(30)));
        assert!(r.vm.follow_street_speed());
        assert!(r.said.take()[0].starts_with("Speed limit back to the street's from 0.0 m to 20.0 m"));
        // Alike again, the two zones joined: the street's own speed is shown.
        assert_eq!(r.vm.speed_options().iter().find(|x| x.selected).map(|x| x.kmh), Some(Some(50)));
        assert!(!r.vm.follow_street_speed());
        // a street of one zone has no such choice
        assert!(speed_rig(crate::street::model::Speed::Kmh(50)).vm.speed_options().iter().all(|x| !x.street));
    }

    #[test]
    fn the_speed_control_offers_an_imported_value_outside_the_choices() {
        let r = speed_rig(crate::street::model::Speed::Kmh(25));
        let o = r.vm.speed_options();
        assert_eq!(o.len(), 14);
        let kmh: Vec<_> = o.iter().filter_map(|x| x.kmh).collect();
        assert_eq!(&kmh[1..4], [20, 25, 30]);
        assert_eq!(o.iter().filter(|x| x.selected).map(|x| x.kmh).collect::<Vec<_>>(), [Some(25)]);
    }

    #[test]
    fn setting_the_speed_announces_it() {
        let r = speed_rig(crate::street::model::Speed::Kmh(50));
        r.said.take();
        assert!(r.vm.set_speed(Some(30)));
        assert!(r.said.take()[0].starts_with("Speed limit 30 km/h"));
        assert_eq!(r.vm.view_now().speed_kmh, Some(30));
        assert!(!r.vm.set_speed(Some(30)));
    }

    #[test]
    fn the_speed_is_not_changed_during_a_drag() {
        let r = speed_rig(crate::street::model::Speed::Kmh(50));
        r.vm.select_zone(0);
        r.vm.begin_boundary_drag();
        r.said.take();
        assert!(!r.vm.set_speed(Some(30)));
        assert_eq!(r.vm.view_now().speed_kmh, Some(50));
        r.vm.end_boundary_drag(false);
        assert!(r.vm.set_speed(Some(30)));
    }

    #[test]
    fn a_boundary_drag_is_quiet_while_it_goes_and_one_announced_edit_when_it_ends() {
        let r = sample_rig(&[0, 20_000]);
        r.vm.select_zone(1);
        r.said.take();
        r.vm.begin_boundary_drag();
        r.vm.drag_boundary_to(22_000);
        r.vm.drag_boundary_to(25_000);
        assert!(r.said.take().is_empty());
        assert!(r.vm.view_now().revisions.is_empty());
        r.vm.end_boundary_drag(true);
        assert_eq!(r.said.take(), ["Move a change along the street to 25.0 m. Every metre of the street is used."]);
        assert_eq!(r.vm.view_now().revisions.len(), 1);
        assert_eq!(r.vm.view_now().zones.zones[1].from_mm, 25_000);
        // cancelled: back as it was, nothing said
        r.vm.begin_boundary_drag();
        r.vm.drag_boundary_to(30_000);
        r.vm.end_boundary_drag(false);
        assert_eq!(r.vm.view_now().zones.zones[1].from_mm, 25_000);
        assert!(r.said.take().is_empty());
        // a nudge says why it stopped
        assert!(!r.vm.nudge_boundary(-25_000));
        assert_eq!(r.said.take(), ["A stretch must be at least 5.0 m long."]);
        assert!(r.vm.nudge_boundary(1_000));
        assert_eq!(r.said.take().len(), 1);
        r.said.take();
        assert!(r.vm.move_boundary(27_000));
        assert_eq!(r.said.take().len(), 1);
    }

    #[test]
    fn making_the_last_motor_zone_pedestrian_announces_the_class_change_and_a_zone_of_several_does_not() {
        let piece = |id: &str| Piece { kind: kind_index(id).unwrap(), width_mm: 3000, direction: None, variants: Vec::new() };
        let street = Street::imported(StreetClass::Local, Side::Right, &[piece("sidewalk"), piece("travel")]).named("Rue Rachel");
        let r = zoned_rig(street, &[0, 20_000]);
        let sidewalk = kind_index("sidewalk").unwrap();
        r.vm.select_zone(1);
        r.said.take();
        assert!(r.vm.apply(|e| e.make_pedestrian(sidewalk)));
        let said = r.said.take();
        assert!(!said[0].contains("pedestrian street"), "zone 1 still carries traffic: {said:?}");
        r.vm.select_zone(0);
        r.said.take();
        assert!(r.vm.apply(|e| e.make_pedestrian(sidewalk)));
        assert!(r.said.take()[0].ends_with(" Rue Rachel is now a pedestrian street."));
    }

    #[test]
    fn a_zone_edit_is_kept_in_the_city_after_the_debounce() {
        let (r, binding) = city_rig();
        let edge = binding.edge().unwrap();
        assert!(r.vm.split_zone(None));
        r.said.take();
        assert_eq!(binding.store.open().view(0).edited, 0, "not yet");
        r.time.advance(300);
        assert_eq!(binding.store.open().view(0).edited, 1);
        let kept = binding.store.open().street_editor(edge, 0).unwrap();
        assert_eq!(kept.view().zones.zones.len(), 2);
    }

    #[test]
    fn a_sync_reload_keeps_the_selected_zone_and_the_frame() {
        use crate::sync::hub;
        use crate::sync::model::{Change, Origin};
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        let edge = binding.edge().unwrap();
        assert!(r.vm.split_zone(None));
        assert!(r.vm.split_zone(None));
        r.vm.select_zone(1);
        r.vm.flush();
        // another device changed a width, keeping the zones
        let mut s = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(binding.store.write_street(edge, s));
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert_eq!(r.vm.read(|e| e.zone()), 1);
        assert_eq!(r.vm.read(|e| e.frame()), binding.store.open().street_editor(edge, 0).unwrap().frame());
        assert!(r.vm.read(|e| e.frame()).is_some());
        // the zones are gone from the city: the selection falls back to the first
        let mut s = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
        s.zones.clear();
        s.length_mm = None;
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(binding.store.write_street(edge, s));
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert_eq!(r.vm.read(|e| e.zone()), 0);
    }

    #[test]
    fn a_sync_reload_keeps_the_chosen_raised_element_stretch_and_the_panel_on_it() {
        use crate::street::vm::level::Level;
        use crate::sync::hub;
        use crate::sync::model::{Change, Origin};
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        let edge = binding.edge().unwrap();
        r.vm.select_calming(0);
        assert_eq!(r.vm.level(), Level::Calming);
        r.vm.flush();
        // another device changed a width
        let mut s = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(binding.store.write_street(edge, s));
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert_eq!(r.vm.view_now().calming_strip.selected, Some(0), "the stretch stays chosen");
        assert_eq!(r.vm.level(), Level::Calming, "and the panel stays on it");
    }

    #[test]
    fn a_sync_reload_keeps_the_selected_piece_of_a_zone_that_is_not_the_first() {
        use crate::sync::hub;
        use crate::sync::model::{Change, Origin};
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        let edge = binding.edge().unwrap();
        assert!(r.vm.split_zone(None));
        r.vm.select_zone(1);
        let uid = first(&r.vm);
        r.vm.select(Some(uid));
        r.vm.flush();
        let mut s = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(binding.store.write_street(edge, s));
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert_eq!(r.vm.read(|e| e.zone()), 1);
        assert_eq!(r.vm.view_now().selected, Some(uid));
    }

    #[test]
    fn a_sync_reload_keeps_the_pick_clamped_to_the_city_s_street_and_says_when_it_moved() {
        use crate::street::model::{MIN_ZONE_MM, Speed, Zone};
        use crate::sync::hub;
        use crate::sync::model::{Change, Origin};
        hub::reset();
        let (r, binding) = city_rig();
        r.vm.watch_sync();
        let edge = binding.edge().unwrap();
        let frame = r.vm.read(|e| e.frame()).expect("the city's street has an end to measure from");
        let length = frame.length_mm;
        let (from, to) = (length / 4 / 1_000 * 1_000, length * 3 / 4 / 1_000 * 1_000);
        assert!(to - from > 3 * MIN_ZONE_MM, "a street long enough for this test: {length}");
        assert!(r.vm.pick_stretch(from, to));
        r.vm.flush();
        r.said.take();
        // another device changed a width: the pick stays as it was
        remote_edit(&binding);
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert_eq!(r.vm.picked(), Some((from, to)));
        assert_eq!(r.said.take(), ["Updated from another device."]);
        // another device made the street change 2 m inside the pick: the pick's start snaps to that boundary
        let mut s = binding.store.open().street_editor(edge, 0).unwrap().snapshot();
        let at = r.vm.read(|e| e.anchored_mm(from + 2_000));
        let mut own = s.segments.clone();
        own.last_mut().unwrap().width_mm += 100;
        s.zones = vec![
            Zone { from_mm: 0, segments: None, name: None, speed: Speed::Undecided },
            Zone { from_mm: at, segments: Some(own), name: None, speed: Speed::Undecided },
        ];
        s.from_end = frame.from_end;
        s.length_mm = Some(length);
        assert!(binding.store.write_street(edge, s));
        hub::publish(&[Change { id: binding.record().unwrap(), origin: Origin::Remote }]);
        assert_eq!(r.vm.picked(), Some((from + 2_000, to)));
        let m = |mm: i32| format!("{:.1} m", f64::from(mm) / 1_000.0);
        assert_eq!(r.said.take(), [format!("Updated from another device. From {} to {}, {} long.", m(from + 2_000), m(to), m(to - from - 2_000))]);
    }
}

#[cfg(test)]
mod home_tests {
    use super::*;
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{Storage, test_ports};
    use crate::shared::scenarios::{Action, ScenarioFailure};
    use crate::shared::scoped::ScopedStorage;
    use crate::street::vm::areas::NoAreas;

    /// A home in memory: it holds the streets given to it to keep, and nothing else.
    #[derive(Default)]
    struct FakeHome {
        kept: RefCell<Vec<Street>>,
    }

    impl ScenarioStore for FakeHome {
        fn scenarios(&self) -> Vec<(u32, String)> {
            Vec::new()
        }
        fn act(&self, _: Action) -> Result<Option<u32>, ScenarioFailure> {
            Err(ScenarioFailure::NotKept)
        }
    }

    impl StreetHome for FakeHome {
        fn edge(&self) -> Option<u32> {
            Some(1)
        }
        fn street_editor(&self, _: Option<u32>) -> Option<Editor> {
            None
        }
        fn street_editor_today(&self) -> Option<Editor> {
            None
        }
        fn keep_street(&self, street: Street) -> bool {
            self.kept.borrow_mut().push(street);
            true
        }
        fn keep_street_in(&self, street: Street, _: Option<u32>) -> Result<(), ScenarioFailure> {
            self.kept.borrow_mut().push(street);
            Ok(())
        }
        fn claims(&self, _: Option<u32>) -> Option<crate::shared::claims::Choice> {
            None
        }
        fn keep_claims(&self, _: Option<u32>, _: Option<crate::shared::claims::Choice>) -> bool {
            false
        }
        fn source_ways(&self) -> Vec<SourceWay> {
            Vec::new()
        }
        fn record(&self) -> Option<crate::sync::model::Id> {
            None
        }
    }

    #[test]
    fn an_edit_is_kept_in_the_street_s_home_and_a_read_only_page_keeps_none() {
        for read_only in [false, true] {
            let (mut ports, _, root) = test_ports();
            if read_only {
                let storage: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root, "p1").only_to_read());
                ports.storage = storage;
            }
            let home = Rc::new(FakeHome::default());
            let vm = StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), Editor::new(0), Some(home.clone()), std::rc::Rc::new(NoAreas));
            let uid = vm.view_now().segments[0].uid;
            assert_eq!(vm.apply(|e| e.nudge_width(uid, 100)), !read_only);
            vm.flush();
            let kept = if read_only { Vec::new() } else { vec![vm.read(|e| e.snapshot())] };
            assert_eq!(*home.kept.borrow(), kept, "read only: {read_only}");
        }
    }
}

#[cfg(test)]
mod curb_tests {
    use super::*;
    use crate::shared::catalogue::Side;
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{RecordingAnnouncer, test_ports_with_time};
    use crate::street::model::StreetExt;
    use crate::street::model::{Street, Use, ZoneEnd, ZoneFrame};
    use crate::street::vm::areas::NoAreas;

    const LENGTH: i32 = 60_000;

    struct Rig {
        vm: Rc<StreetVm>,
        said: Rc<RecordingAnnouncer>,
    }

    /// The sample street (parking on both sides), 60 m long, anchored at its first end.
    fn rig() -> Rig {
        let street = Street::sample(0, Side::Right);
        let (ports, said, _, _) = test_ports_with_time();
        let editor = Editor::from_street(&street, &street, 0).with_frame(Some(ZoneFrame { length_mm: LENGTH, from_end: ZoneEnd::First }));
        Rig { vm: StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), editor, None, std::rc::Rc::new(NoAreas)), said }
    }

    fn side(r: &Rig, s: Side) -> Vec<(Option<usize>, i32, i32)> {
        let v = r.vm.view_now();
        v.curb.sides.iter().find(|x| x.side == s).unwrap().cells.iter().map(|c| (c.instance, c.from_mm, c.to_mm)).collect()
    }

    /// A parking space of 6 m at the start of the right side, chosen.
    fn with_one_use() -> Rig {
        let r = rig();
        r.vm.select_curb(Side::Right, 0);
        assert!(r.vm.add_curb(Use::Parking, 6_000));
        r.said.take();
        r
    }

    #[test]
    fn a_street_with_curbside_lanes_has_a_strip_per_side_and_one_without_has_none() {
        let r = rig();
        let v = r.vm.view_now();
        assert_eq!(v.curb.sides.iter().map(|s| s.side).collect::<Vec<_>>(), [Side::Left, Side::Right]);
        assert_eq!(side(&r, Side::Left), [(None, 0, LENGTH)], "one gap along the whole street");
        assert!(v.curb.sides.iter().all(|s| s.selected.is_none()));
        let street = Street::sample(3, Side::Right);
        let (ports, _, _, _) = test_ports_with_time();
        let vm = StreetVm::new(
            ports,
            crate::shared::testing::i18n_for(Locale::En),
            Editor::from_street(&street, &street, 0).with_frame(None),
            None,
            std::rc::Rc::new(NoAreas),
        );
        assert!(vm.view_now().curb.sides.is_empty(), "no parking or loading lane: no strip");
    }

    #[test]
    fn adding_a_use_into_a_gap() {
        let r = rig();
        r.vm.select_curb(Side::Right, 0);
        assert_eq!(r.said.take(), ["Free, 0.0 m to 60.0 m, 60.0 m long, 1 of 1"]);
        assert!(r.vm.add_curb(Use::Parking, 6_000));
        assert_eq!(side(&r, Side::Right), [(Some(0), 0, 6_000), (None, 6_000, LENGTH)]);
        assert_eq!(r.said.take().len(), 1);
        let v = r.vm.view_now();
        assert_eq!(v.curb.sides[1].selected, Some(0), "the new use is the chosen cell");
        assert_eq!(v.revisions.last().unwrap().label.key, "rev-curb-add");
        // a use is not a gap
        assert!(!r.vm.add_curb(Use::Loading, 9_000));
        assert_eq!(r.said.take(), ["Choose a free stretch of the curbside first."]);
        // into the second gap, at its start
        r.vm.select_curb(Side::Right, 1);
        assert!(r.vm.add_curb(Use::Tree, 2_000));
        assert_eq!(side(&r, Side::Right), [(Some(0), 0, 6_000), (Some(1), 6_000, 8_000), (None, 8_000, LENGTH)]);
        assert!(r.vm.undo() && r.vm.undo());
        assert_eq!(side(&r, Side::Right), [(None, 0, LENGTH)]);
    }

    #[test]
    fn changing_the_use() {
        let r = with_one_use();
        assert!(r.vm.set_curb_use(Use::Loading));
        assert_eq!(r.vm.view_now().curb.sides[1].cells[0].label.key, "curb-use-loading");
        assert_eq!(r.said.take().len(), 1);
        r.vm.select_curb(Side::Right, 1);
        assert!(!r.vm.set_curb_use(Use::Tree), "a gap has no use to change");
        assert_eq!(r.said.take().last().unwrap(), "Choose a use on the curbside first.");
    }

    #[test]
    fn resizing_refuses_an_overlap_and_says_why() {
        let r = with_one_use();
        r.vm.select_curb(Side::Right, 1);
        assert!(r.vm.add_curb(Use::Tree, 2_000));
        r.vm.select_curb(Side::Right, 0);
        r.said.take();
        assert!(!r.vm.resize_curb(8_000));
        assert_eq!(r.said.take(), ["That would overlap another use on the same side."]);
        assert!(r.vm.resize_curb(5_500));
        assert_eq!(side(&r, Side::Right)[0], (Some(0), 0, 5_500));
        assert!(!r.vm.resize_curb(LENGTH + 1_000));
        assert_eq!(r.said.take().last().unwrap(), "That would run past the end of the street.");
    }

    #[test]
    fn nudging_moves_by_a_metre() {
        let r = with_one_use();
        assert!(r.vm.nudge_curb(1_000));
        assert_eq!(side(&r, Side::Right)[..2], [(None, 0, 1_000), (Some(0), 1_000, 7_000)]);
        assert_eq!(r.vm.view_now().curb.sides[1].selected, Some(1), "the moved use stays chosen");
        assert!(r.vm.nudge_curb(-1_000));
        r.said.take();
        assert!(!r.vm.nudge_curb(-1_000), "before the start of the street");
        assert_eq!(r.said.take(), ["That would run past the end of the street."]);
        assert!(r.vm.remove_curb());
        assert_eq!(side(&r, Side::Right), [(None, 0, LENGTH)]);
        assert!(!r.vm.remove_curb(), "a gap is chosen now");
    }

    #[test]
    fn drag_keeps_or_cancels() {
        let r = with_one_use();
        assert!(r.vm.begin_curb_drag());
        r.vm.drag_curb_to(10_000);
        r.vm.drag_curb_to(12_300);
        assert!(r.said.take().is_empty(), "quiet while it goes");
        assert_eq!(side(&r, Side::Right)[1], (Some(0), 12_300, 18_300));
        assert_eq!(r.vm.view_now().revisions.len(), 1, "only the add so far");
        r.vm.end_curb_drag(true);
        assert_eq!(r.vm.view_now().revisions.len(), 2, "one edit for the whole drag");
        assert_eq!(r.said.take().len(), 1);
        assert!(r.vm.undo());
        assert_eq!(side(&r, Side::Right)[0], (Some(0), 0, 6_000));
        assert!(r.vm.redo());
        // cancelled: back as it was
        r.vm.select_curb(Side::Right, 1);
        assert!(r.vm.begin_curb_drag());
        r.vm.drag_curb_to(30_000);
        r.vm.end_gesture(false);
        assert_eq!(side(&r, Side::Right)[1], (Some(0), 12_300, 18_300));
        assert_eq!(r.vm.view_now().revisions.len(), 2);
    }

    #[test]
    fn the_moved_use_stays_chosen_through_cancel_undo_and_redo() {
        let chosen = |r: &Rig| {
            let v = r.vm.view_now();
            let s = v.curb.sides.iter().find(|s| s.side == Side::Right).unwrap();
            s.selected.and_then(|n| s.cells[n].instance)
        };
        let r = with_one_use();
        assert!(r.vm.begin_curb_drag());
        r.vm.drag_curb_to(30_000);
        r.vm.end_gesture(false);
        assert_eq!(side(&r, Side::Right)[0], (Some(0), 0, 6_000));
        assert_eq!(chosen(&r), Some(0), "still chosen after a cancelled drag");
        assert!(r.vm.nudge_curb(1_000));
        assert!(r.vm.undo());
        assert_eq!(chosen(&r), Some(0), "still chosen after undoing a nudge");
        assert!(r.vm.redo());
        assert_eq!(chosen(&r), Some(0), "and after redoing it");
        assert!(r.vm.begin_curb_drag());
        r.vm.drag_curb_to(20_000);
        r.vm.drag_curb_to(25_000);
        r.vm.end_curb_drag(true);
        assert!(r.vm.undo());
        assert_eq!(chosen(&r), Some(0), "and after undoing a drag");
        assert!(r.vm.redo());
        assert_eq!(chosen(&r), Some(0), "and after redoing it");
        assert!(r.vm.nudge_curb(-1_000), "so it can be moved again");
    }

    #[test]
    fn commands_are_refused_during_a_zone_drag() {
        let r = with_one_use();
        r.vm.begin_boundary_drag();
        assert!(!r.vm.begin_curb_drag(), "a zone drag is under way");
        assert!(!r.vm.nudge_curb(1_000));
        assert!(!r.vm.set_curb_use(Use::Loading));
        assert!(!r.vm.resize_curb(7_000));
        assert!(!r.vm.remove_curb());
        let said = r.said.take();
        assert_eq!(said.len(), 5, "{said:?}");
        assert!(said.iter().all(|s| s == "Finish the drag before changing the curbside."), "{said:?}");
        r.vm.end_boundary_drag(false);
        assert!(r.vm.nudge_curb(1_000));
    }

    #[test]
    fn zone_commands_are_refused_during_a_curb_drag_and_a_second_curb_drag_is_refused() {
        let r = with_one_use();
        assert!(r.vm.begin_curb_drag());
        assert!(!r.vm.begin_curb_drag());
        assert!(!r.vm.resize_curb(7_000));
        assert!(!r.vm.split_zone(None));
        assert_eq!(r.said.take().len(), 3);
        r.vm.end_gesture(false);
        assert!(r.vm.resize_curb(7_000));
    }

    #[test]
    fn a_boundary_drag_is_refused_during_a_curb_drag_and_the_curb_drags_undo_step_holds_no_boundary_move() {
        let r = with_one_use();
        assert!(r.vm.begin_curb_drag());
        assert!(!r.vm.begin_boundary_drag());
        assert_eq!(r.said.take(), ["Finish the drag before changing the street."]);
        r.vm.drag_curb_to(5_000);
        r.vm.end_curb_drag(true);
        assert!(r.vm.undo());
        assert_eq!(side(&r, Side::Right)[0], (Some(0), 0, 6_000), "the move is undone");
        assert_eq!(r.vm.view_now().zones.zones.len(), 1);
        assert_eq!(r.vm.view_now().revisions.len(), 1, "only the add remains");
    }

    #[test]
    fn choosing_a_cell_is_ignored_during_a_curb_drag() {
        let r = with_one_use();
        assert!(r.vm.begin_curb_drag());
        r.vm.select_curb(Side::Right, 1);
        r.vm.select_curb_relative(Side::Right, 1);
        r.vm.select_curb_edge(Side::Right, true);
        r.vm.select_curb(Side::Left, 0);
        r.vm.drag_curb_to(4_000);
        assert!(r.said.take().is_empty());
        let v = r.vm.view_now();
        assert_eq!((v.curb.sides[0].selected, v.curb.sides[1].selected), (None, Some(1)), "the dragged use stays chosen");
        assert_eq!(side(&r, Side::Right)[1], (Some(0), 4_000, 10_000));
        r.vm.end_gesture(false);
        r.vm.select_curb(Side::Left, 0);
        assert_eq!(r.vm.view_now().curb.sides[0].selected, Some(0), "choosing works again");
    }

    #[test]
    fn the_arrows_choose_cells_along_a_strip() {
        let r = with_one_use();
        r.vm.select_curb_edge(Side::Right, false);
        assert_eq!(r.vm.view_now().curb.sides[1].selected, Some(0));
        r.vm.select_curb_relative(Side::Right, 1);
        assert_eq!(r.vm.view_now().curb.sides[1].selected, Some(1));
        r.vm.select_curb_relative(Side::Right, 1);
        assert_eq!(r.vm.view_now().curb.sides[1].selected, Some(1), "no wrap");
        r.vm.select_curb_edge(Side::Right, true);
        r.vm.select_curb_relative(Side::Right, -1);
        assert_eq!(r.vm.view_now().curb.sides[1].selected, Some(0));
        r.vm.select_curb_relative(Side::Left, -1);
        let v = r.vm.view_now();
        assert_eq!((v.curb.sides[0].selected, v.curb.sides[1].selected), (Some(0), None), "only one side holds the choice");
    }
}

#[cfg(test)]
mod stop_tests {
    use super::*;
    use crate::shared::catalogue::{REGIONS, StreetClass, kind_index};
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{RecordingAnnouncer, test_ports_with_time};
    use crate::street::model::StreetExt;
    use crate::street::model::{Piece, Street, Use, ZoneEnd, ZoneFrame};
    use crate::street::vm::areas::NoAreas;

    const LENGTH: i32 = 60_000;

    struct Rig {
        vm: Rc<StreetVm>,
        said: Rc<RecordingAnnouncer>,
    }

    /// Right-hand traffic: sidewalk, a travel lane, a bus lane at the curb, parking and a sidewalk (a bulb fits).
    const PARKED: [(&str, i32, Option<usize>); 6] =
        [("sidewalk", 3000, None), ("parking", 2400, None), ("bus", 3300, Some(1)), ("bus", 3300, Some(0)), ("parking", 2400, None), ("sidewalk", 3000, None)];
    /// The same with the bus lane against the curb: a curb stop fits.
    const CURB: [(&str, i32, Option<usize>); 4] = [("sidewalk", 3000, None), ("bus", 3300, Some(1)), ("bus", 3300, Some(0)), ("sidewalk", 3000, None)];

    fn street(pieces: &[(&str, i32, Option<usize>)]) -> Street {
        let pieces: Vec<Piece> =
            pieces.iter().map(|&(id, width_mm, direction)| Piece { kind: kind_index(id).unwrap(), width_mm, direction, variants: Vec::new() }).collect();
        Street::imported(StreetClass::Local, Side::Right, &pieces)
    }

    fn rig_of(street: &Street, frame_mm: Option<i32>, locale: Locale) -> Rig {
        let region = REGIONS.iter().position(|r| r.drive_side == Side::Right).unwrap();
        let (ports, said, _, _) = test_ports_with_time();
        let editor = Editor::from_street(street, street, region).with_frame(frame_mm.map(|length_mm| ZoneFrame { length_mm, from_end: ZoneEnd::First }));
        Rig { vm: StreetVm::new(ports, crate::shared::testing::i18n_for(locale), editor, None, std::rc::Rc::new(NoAreas)), said }
    }

    fn rig(pieces: &[(&str, i32, Option<usize>)]) -> Rig {
        rig_of(&street(pieces), Some(LENGTH), Locale::En)
    }

    /// The cells of one side's stops row: the stop's index (a gap has none), where it starts and ends.
    fn cells(r: &Rig, s: Side) -> Vec<(Option<usize>, i32, i32)> {
        let v = r.vm.view_now();
        v.stops.sides.iter().find(|x| x.side == s).unwrap().cells.iter().map(|c| (c.instance, c.from_mm, c.to_mm)).collect()
    }

    /// The chosen cell of the right side: where it starts and ends.
    fn chosen(r: &Rig) -> Option<(i32, i32)> {
        let v = r.vm.view_now();
        let s = v.stops.sides.iter().find(|x| x.side == Side::Right)?;
        s.cells.get(s.selected?).map(|c| (c.from_mm, c.to_mm))
    }

    /// A stop of 12 m at the start of the right side, chosen.
    fn with_one_stop() -> Rig {
        let r = rig(&CURB);
        r.vm.select_stop(Side::Right, 0);
        assert!(r.vm.add_stop(StopKind::Curb, 12_000));
        r.said.take();
        r
    }

    #[test]
    fn a_street_with_a_lane_for_the_bus_or_a_curbside_has_a_row_per_side_and_one_without_has_none() {
        let r = rig(&CURB);
        let v = r.vm.view_now();
        assert_eq!(v.stops.sides.iter().map(|s| s.side).collect::<Vec<_>>(), [Side::Left, Side::Right]);
        assert_eq!(cells(&r, Side::Right), [(None, 0, LENGTH)], "one gap along the whole street");
        assert!(v.stops.sides.iter().all(|s| s.selected.is_none()));
        let none = rig_of(&street(&[("sidewalk", 3000, None), ("bike", 1800, None), ("sidewalk", 3000, None)]), Some(LENGTH), Locale::En);
        assert!(none.vm.view_now().stops.sides.is_empty(), "no lane for a bus, no curbside: no row");
        let unknown = rig_of(&street(&CURB), None, Locale::En);
        assert!(unknown.vm.view_now().stops.sides.is_empty(), "no row while the street's length is unknown");
    }

    #[test]
    fn a_street_of_plain_travel_lanes_has_a_row_where_a_bus_has_its_lane_and_a_curb_stop_passes() {
        let r = rig(&[("sidewalk", 3000, None), ("travel", 3300, Some(1)), ("travel", 3300, Some(0)), ("sidewalk", 3000, None)]);
        let v = r.vm.view_now();
        assert_eq!(v.stops.sides.iter().map(|s| s.side).collect::<Vec<_>>(), [Side::Left, Side::Right], "a lane in each direction, one on each half");
        r.vm.select_stop(Side::Right, 0);
        assert_eq!(r.vm.stop_kind_shown(), StopKind::Curb);
        assert!(r.vm.add_stop(StopKind::Curb, 12_000));
        let v = r.vm.view_now();
        assert!(v.stops.sides[1].cells[0].ok, "the stop beside the travel lane fails nothing");
        assert!(
            v.checks.iter().filter(|c| c.id.starts_with("stop-")).all(|c| c.ok),
            "{:?}",
            v.checks.iter().filter(|c| !c.ok).map(|c| c.id).collect::<Vec<_>>()
        );
    }

    #[test]
    fn adding_a_stop() {
        let r = rig(&CURB);
        r.vm.select_stop(Side::Right, 0);
        assert_eq!(r.said.take(), ["Free, 0.0 m to 60.0 m, 60.0 m long, 1 of 1"]);
        assert!(r.vm.add_stop(StopKind::Curb, 12_000));
        assert_eq!(cells(&r, Side::Right), [(Some(0), 0, 12_000), (None, 12_000, LENGTH)]);
        assert_eq!(r.said.take().len(), 1, "announced");
        let v = r.vm.view_now();
        assert_eq!(v.stops.sides[1].selected, Some(0), "the new stop is the chosen cell");
        assert_eq!(v.revisions.last().unwrap().label.key, "rev-stop-add");
        assert!(v.curb.sides.iter().all(|s| s.cells.len() == 1), "the curbside strips are untouched");
        // a stop is not a gap
        assert!(!r.vm.add_stop(StopKind::Curb, 9_000));
        assert_eq!(r.said.take(), ["Choose a free stretch of the street's edge first."]);
        assert!(r.vm.undo());
        assert_eq!(cells(&r, Side::Right), [(None, 0, LENGTH)]);
    }

    #[test]
    fn a_new_stop_begins_as_the_first_kind_that_fits_where_it_goes() {
        let parked = rig(&PARKED);
        parked.vm.select_stop(Side::Right, 0);
        assert_eq!(parked.vm.default_stop_kind(), StopKind::Bulb, "a curb stop does not fit beside parking, a curb extension does");
        let curb = rig(&CURB);
        curb.vm.select_stop(Side::Right, 0);
        assert_eq!(curb.vm.default_stop_kind(), StopKind::Curb);
        // On a side with no lane for the bus nothing fits: the curb stop, which then fails its check.
        let none = rig(&[("sidewalk", 3000, None), ("parking", 2400, None), ("sidewalk", 3000, None)]);
        none.vm.select_stop(Side::Right, 0);
        assert_eq!(none.vm.default_stop_kind(), StopKind::Curb);
        // With no cell chosen it is the curb stop too.
        assert_eq!(rig(&CURB).vm.default_stop_kind(), StopKind::Curb);
    }

    #[test]
    fn the_kind_shown_is_the_chosen_stops_else_the_one_picked_for_the_gap_else_the_default() {
        let r = rig(&PARKED);
        assert_eq!(r.vm.stop_kind_shown(), StopKind::Curb, "nothing chosen");
        r.vm.select_stop(Side::Right, 0);
        assert_eq!(r.vm.stop_kind_shown(), StopKind::Bulb, "the default beside parking");
        r.vm.pick_stop_kind(StopKind::Island);
        assert_eq!(r.vm.stop_kind_shown(), StopKind::Island, "the pick for this gap");
        assert!(r.vm.add_stop(r.vm.stop_kind_shown(), 12_000));
        assert_eq!(r.vm.view_now().stops.sides[1].cells[0].kind, Some(StopKind::Island));
        assert_eq!(r.vm.stop_kind_shown(), StopKind::Island, "a chosen stop shows its own");
        r.vm.pick_stop_kind(StopKind::Curb);
        assert_eq!(r.vm.view_now().stops.sides[1].cells[0].kind, Some(StopKind::Curb), "with a stop chosen the pick changes it");
        r.vm.select_stop(Side::Right, 1);
        assert_eq!(r.vm.stop_kind_shown(), StopKind::Bulb, "another gap starts from the default again");
        r.vm.select_stop(Side::Left, 0);
        r.vm.pick_stop_kind(StopKind::Curb);
        r.vm.select_stop(Side::Right, 1);
        assert_eq!(r.vm.stop_kind_shown(), StopKind::Bulb, "a pick belongs to its own gap");
    }

    #[test]
    fn a_shelter_ticked_for_a_gap_starts_the_stop_added_there() {
        let r = rig(&PARKED);
        r.vm.select_stop(Side::Right, 0);
        assert!(!r.vm.stop_shelter_shown());
        let before = r.vm.view_now().revisions.len();
        assert!(r.vm.set_stop_shelter(true), "a free stretch keeps it");
        assert_eq!(r.vm.view_now().revisions.len(), before, "no edit is made");
        assert!(r.vm.stop_shelter_shown());
        // It belongs to its own gap.
        r.vm.select_stop(Side::Left, 0);
        assert!(!r.vm.stop_shelter_shown());
        r.vm.select_stop(Side::Right, 0);
        assert!(r.vm.stop_shelter_shown());
        // The stop added there has the shelter, in the one revision of the add.
        assert!(r.vm.add_stop(r.vm.stop_kind_shown(), 12_000));
        let v = r.vm.view_now();
        assert!(v.stops.sides[1].cells[0].shelter);
        assert_eq!(v.revisions.len(), before + 1);
        assert!(r.vm.stop_shelter_shown(), "a chosen stop shows its own");
        // The next stop starts without one.
        r.vm.select_stop(Side::Right, 1);
        assert!(!r.vm.stop_shelter_shown());
    }

    #[test]
    fn changing_its_kind_and_shelter() {
        let r = with_one_stop();
        assert!(r.vm.set_stop_kind(StopKind::Bulb));
        assert_eq!(r.vm.view_now().stops.sides[1].cells[0].kind, Some(StopKind::Bulb));
        assert_eq!(r.said.take().len(), 1);
        assert!(r.vm.set_stop_shelter(true));
        let v = r.vm.view_now();
        assert!(v.stops.sides[1].cells[0].shelter);
        assert_eq!(v.stops.sides[1].cells[0].label.key, "stop-label-sheltered");
        assert_eq!(v.revisions.last().unwrap().label.key, "rev-stop-shelter");
        assert!(r.vm.undo() && r.vm.undo());
        assert_eq!(r.vm.view_now().stops.sides[1].cells[0].kind, Some(StopKind::Curb));
        // a gap has nothing to change
        r.vm.select_stop(Side::Right, 1);
        r.said.take();
        assert!(!r.vm.set_stop_kind(StopKind::Island));
        assert_eq!(r.said.take(), ["Choose a stop first."]);
    }

    #[test]
    fn naming_it() {
        let r = with_one_stop();
        assert!(r.vm.name_stop("  Mont-Royal  "));
        let v = r.vm.view_now();
        assert_eq!(v.stops.sides[1].cells[0].name.as_deref(), Some("Mont-Royal"), "trimmed");
        assert_eq!(v.stops.sides[1].cells[0].label.key, "stop-label-named");
        assert_eq!(r.said.take().len(), 1, "announced");
        assert!(!r.vm.name_stop("Mont-Royal"), "the same name is no edit");
        assert!(r.said.take().is_empty());
        assert!(r.vm.name_stop("   "), "blank takes the name away");
        assert_eq!(r.vm.view_now().stops.sides[1].cells[0].name, None);
        assert_eq!(r.vm.view_now().stops.sides[1].cells[0].label.key, "stop-label");
        assert!(r.vm.undo());
        assert_eq!(r.vm.view_now().stops.sides[1].cells[0].name.as_deref(), Some("Mont-Royal"));
        // A free stretch keeps the name for the stop added there; nothing is said and no edit is made.
        r.vm.select_stop(Side::Right, 1);
        r.said.take();
        let before = r.vm.view_now().revisions.len();
        assert!(r.vm.name_stop("x"));
        assert!(r.said.take().is_empty());
        assert_eq!(r.vm.view_now().revisions.len(), before);
    }

    #[test]
    fn a_name_typed_for_a_gap_starts_the_stop_added_there() {
        let r = rig(&PARKED);
        r.vm.select_stop(Side::Right, 0);
        assert_eq!(r.vm.stop_name_shown(), "");
        let before = r.vm.view_now().revisions.len();
        assert!(r.vm.name_stop("  Mont-Royal "));
        assert_eq!(r.vm.view_now().revisions.len(), before, "no edit is made");
        assert_eq!(r.vm.stop_name_shown(), "Mont-Royal");
        // It belongs to its own gap.
        r.vm.select_stop(Side::Left, 0);
        assert_eq!(r.vm.stop_name_shown(), "");
        r.vm.select_stop(Side::Right, 0);
        assert_eq!(r.vm.stop_name_shown(), "Mont-Royal");
        // The stop added there has the name, in the one revision of the add, and the next stop starts without one.
        assert!(r.vm.add_stop(r.vm.stop_kind_shown(), 12_000));
        let v = r.vm.view_now();
        assert_eq!(v.stops.sides[1].cells[0].name.as_deref(), Some("Mont-Royal"));
        assert_eq!(v.revisions.len(), before + 1);
        assert_eq!(r.vm.stop_name_shown(), "Mont-Royal", "a chosen stop shows its own");
        r.vm.select_stop(Side::Right, 1);
        assert_eq!(r.vm.stop_name_shown(), "");
        // A blank name takes back what was typed.
        assert!(r.vm.name_stop("Later"));
        assert!(r.vm.name_stop("  "));
        assert_eq!(r.vm.stop_name_shown(), "");
    }

    #[test]
    fn resizing_and_removing() {
        let r = with_one_stop();
        assert!(r.vm.resize_stop(15_000));
        assert_eq!(cells(&r, Side::Right)[0], (Some(0), 0, 15_000));
        assert!(!r.vm.resize_stop(LENGTH + 1_000));
        assert_eq!(r.said.take().last().unwrap(), "That would run past the end of the street.");
        assert!(r.vm.remove_stop());
        assert_eq!(cells(&r, Side::Right), [(None, 0, LENGTH)]);
        assert!(!r.vm.remove_stop(), "a gap is chosen now");
    }

    #[test]
    fn nudging_and_dragging() {
        let r = with_one_stop();
        assert!(r.vm.nudge_stop(1_000));
        assert_eq!(cells(&r, Side::Right)[1], (Some(0), 1_000, 13_000));
        assert_eq!(chosen(&r), Some((1_000, 13_000)), "the moved stop stays chosen");
        assert!(!r.vm.nudge_stop(-2_000), "before the start of the street");
        assert_eq!(r.said.take().last().unwrap(), "That would run past the end of the street.");
        // a drag is one revision from where it began to where it ended
        let before = r.vm.view_now().revisions.len();
        assert!(r.vm.begin_stop_drag());
        r.vm.drag_stop_to(10_000);
        r.vm.drag_stop_to(12_300);
        assert_eq!(r.vm.view_now().revisions.len(), before, "nothing is recorded while it goes");
        r.vm.end_stop_drag(true);
        let v = r.vm.view_now();
        assert_eq!((v.revisions.len(), v.revisions.last().unwrap().label.key), (before + 1, "rev-stop-move"));
        assert_eq!(chosen(&r), Some((12_300, 24_300)));
        // cancelled, it goes back where it began, still chosen
        assert!(r.vm.begin_stop_drag());
        r.vm.drag_stop_to(30_000);
        assert_eq!(chosen(&r), Some((30_000, 42_000)));
        r.vm.end_stop_drag(false);
        assert_eq!(chosen(&r), Some((12_300, 24_300)));
        // undo and redo keep it chosen
        assert!(r.vm.undo());
        assert_eq!(chosen(&r), Some((1_000, 13_000)));
        assert!(r.vm.redo());
        assert_eq!(chosen(&r), Some((12_300, 24_300)));
    }

    /// A at 10 m for 9 m, then B at 19.5 m for 100 mm: A can be moved over B by a long nudge.
    fn two_stops() -> Rig {
        let r = rig(&CURB);
        r.vm.edit(|e| {
            e.add_stop(Side::Right, 10_000, 9_000, StopKind::Curb).unwrap();
            e.add_stop(Side::Right, 19_500, 100, StopKind::Curb).unwrap();
        });
        r.vm.select_stop(Side::Right, 1);
        assert_eq!(chosen(&r), Some((10_000, 19_000)));
        r
    }

    #[test]
    fn a_stop_nudged_over_another_stays_chosen() {
        let r = two_stops();
        assert!(r.vm.nudge_stop(12_000));
        let order: Vec<i32> = r.vm.core.read(|e| e.snapshot().stops.iter().map(|s| s.from_mm).collect());
        assert_eq!(order, [19_500, 22_000], "the stops swapped places in the list");
        assert_eq!(chosen(&r), Some((22_000, 31_000)), "the one that moved is still the chosen cell");
        assert!(r.vm.undo());
        assert_eq!(chosen(&r), Some((10_000, 19_000)));
        assert!(r.vm.redo());
        assert_eq!(chosen(&r), Some((22_000, 31_000)));
    }

    #[test]
    fn a_stop_cannot_be_dragged_over_a_neighbour() {
        let r = two_stops();
        assert!(r.vm.begin_stop_drag());
        r.vm.drag_stop_to(15_000);
        assert_eq!(chosen(&r), Some((10_000, 19_000)), "it would overlap the next stop: it stays");
        r.vm.end_stop_drag(false);
    }

    /// Parking on the right (a curbside use of 6 m, chosen) beside a stop of 12 m, chosen, at the start of that side.
    fn with_a_use_and_a_stop() -> Rig {
        let r = rig(&PARKED);
        r.vm.select_curb(Side::Right, 0);
        assert!(r.vm.add_curb(Use::Parking, 6_000));
        r.vm.select_stop(Side::Right, 0);
        assert!(r.vm.add_stop(StopKind::Bulb, 12_000));
        r.said.take();
        r
    }

    #[test]
    fn stop_commands_are_refused_during_any_drag_and_each_drag_refuses_the_others() {
        let r = with_a_use_and_a_stop();
        assert!(r.vm.begin_stop_drag());
        assert!(!r.vm.begin_stop_drag());
        assert!(!r.vm.begin_boundary_drag());
        assert!(!r.vm.begin_curb_drag());
        assert!(!r.vm.nudge_stop(1_000) && !r.vm.set_stop_kind(StopKind::Curb) && !r.vm.resize_stop(9_000) && !r.vm.remove_stop());
        assert!(!r.vm.resize_curb(7_000), "the curbside is refused during a stop drag too");
        assert_eq!(
            r.said.take(),
            [
                "Finish the drag before changing the stops.",
                "Finish the drag before changing the street.",
                "Finish the drag before changing the curbside.",
                "Finish the drag before changing the stops.",
                "Finish the drag before changing the stops.",
                "Finish the drag before changing the stops.",
                "Finish the drag before changing the stops.",
                "Finish the drag before changing the curbside.",
            ]
        );
        r.vm.end_stop_drag(false);
        // a zone drag refuses a stop drag
        assert!(r.vm.begin_boundary_drag());
        assert!(!r.vm.begin_stop_drag());
        assert_eq!(r.said.take(), ["Finish the drag before changing the stops."]);
        r.vm.end_boundary_drag(false);
        // and so does a curbside drag
        assert!(r.vm.begin_curb_drag());
        assert!(!r.vm.begin_stop_drag());
        assert!(!r.vm.set_stop_shelter(true));
        assert_eq!(r.said.take(), ["Finish the drag before changing the stops.", "Finish the drag before changing the stops."]);
        r.vm.end_gesture(false);
        assert!(r.vm.set_stop_shelter(true), "commands work again");
    }

    #[test]
    fn choosing_a_cell_is_ignored_during_a_stop_drag() {
        let r = with_one_stop();
        assert!(r.vm.begin_stop_drag());
        r.vm.select_stop(Side::Right, 1);
        r.vm.select_stop_relative(Side::Right, 1);
        r.vm.select_stop_edge(Side::Right, true);
        r.vm.select_stop(Side::Left, 0);
        r.vm.drag_stop_to(4_000);
        assert_eq!(chosen(&r), Some((4_000, 16_000)), "the dragged stop stays chosen");
        assert!(r.vm.view_now().stops.sides[0].selected.is_none());
        r.vm.end_stop_drag(false);
        r.vm.select_stop(Side::Left, 0);
        assert_eq!(r.vm.view_now().stops.sides[0].selected, Some(0), "choosing works again");
    }

    #[test]
    fn choosing_walks_the_cells_and_stops_at_the_ends() {
        let r = with_one_stop();
        r.vm.select_stop_edge(Side::Right, false);
        assert_eq!(r.vm.view_now().stops.sides[1].selected, Some(0));
        r.vm.select_stop_relative(Side::Right, 1);
        assert_eq!(r.vm.view_now().stops.sides[1].selected, Some(1));
        r.vm.select_stop_relative(Side::Right, 1);
        assert_eq!(r.vm.view_now().stops.sides[1].selected, Some(1), "no wrap");
        r.vm.select_stop_edge(Side::Right, true);
        r.vm.select_stop_relative(Side::Right, -1);
        assert_eq!(r.vm.view_now().stops.sides[1].selected, Some(0));
    }

    #[test]
    fn the_stops_refusals_use_the_stops_words_in_both_languages() {
        use crate::street::model::Subject;
        let words = |locale: Locale, subject: Subject| {
            let i18n = crate::shared::testing::i18n_for(locale);
            [CurbRefusal::NoAnchor, CurbRefusal::Elsewhere, CurbRefusal::Overlap, CurbRefusal::TooLong, CurbRefusal::TimeWindows, CurbRefusal::Dragging]
                .map(|r| say_now(&i18n, Units::Metres, &r.said_for(subject)).replace('\u{a0}', " "))
        };
        assert_eq!(
            words(Locale::En, Subject::Stop),
            [
                "Both ends of this street are cut by the edge of the map, so stops cannot be placed along it.",
                "The stops of this street were drawn on a road of another length or from its other end, so they cannot be rearranged here.",
                "That would overlap another stop on the same side.",
                "That would run past the end of the street.",
                "A stop cannot be placed on a lane that changes with the time of day.",
                "Finish the drag before changing the stops.",
            ]
        );
        assert_eq!(
            words(Locale::FrCa, Subject::Stop),
            [
                "Les deux extrémités de cette rue sont coupées par le bord de la carte : on ne peut pas y placer d’arrêts.",
                "Les arrêts de cette rue ont été tracés sur une rue d’une autre longueur ou depuis son autre extrémité : on ne peut pas les réorganiser ici.",
                "Cet arrêt chevaucherait un autre arrêt du même côté.",
                "Cet arrêt dépasserait l’extrémité de la rue.",
                "On ne peut pas placer un arrêt sur une voie qui change selon l’heure de la journée.",
                "Terminez le glissement avant de modifier les arrêts.",
            ]
        );
        assert_ne!(words(Locale::En, Subject::Use), words(Locale::En, Subject::Stop), "the curbside keeps its own words");
        assert!(words(Locale::En, Subject::Stop).iter().all(|w| !w.contains("use") && !w.contains("curbside")), "no curbside wording in a stop's refusal");
    }

    #[test]
    fn a_refusal_of_a_stop_edit_is_said_in_the_stops_words() {
        // Overlap: lengthening A into B.
        let r = rig(&CURB);
        r.vm.edit(|e| {
            e.add_stop(Side::Right, 10_000, 9_000, StopKind::Curb).unwrap();
            e.add_stop(Side::Right, 19_000, 9_000, StopKind::Curb).unwrap();
        });
        r.vm.select_stop(Side::Right, 1);
        r.said.take();
        assert!(!r.vm.resize_stop(12_000));
        assert_eq!(r.said.take(), ["That would overlap another stop on the same side."]);
        // Elsewhere: the stops were drawn on a road of another length.
        let drawn = r.vm.core.read(|e| e.snapshot());
        let elsewhere = rig_of(&drawn, Some(80_000), Locale::En);
        elsewhere.vm.select_stop(Side::Right, 0);
        elsewhere.said.take();
        assert!(!elsewhere.vm.add_stop(StopKind::Curb, 9_000));
        assert_eq!(
            elsewhere.said.take(),
            ["The stops of this street were drawn on a road of another length or from its other end, so they cannot be rearranged here."]
        );
    }
}

#[cfg(test)]
mod calming_tests {
    use super::*;
    use crate::shared::catalogue::Side;
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{RecordingAnnouncer, test_ports_with_time};
    use crate::street::model::CalmingKindExt;
    use crate::street::model::StreetExt;
    use crate::street::model::{Street, ZoneEnd, ZoneFrame};
    use crate::street::vm::areas::NoAreas;

    const LENGTH: i32 = 60_000;

    struct Rig {
        vm: Rc<StreetVm>,
        said: Rc<RecordingAnnouncer>,
    }

    fn rig_in(locale: Locale) -> Rig {
        let street = Street::sample(0, Side::Right);
        let (ports, said, _, _) = test_ports_with_time();
        let editor = Editor::from_street(&street, &street, 0).with_frame(Some(ZoneFrame { length_mm: LENGTH, from_end: ZoneEnd::First }));
        Rig { vm: StreetVm::new(ports, crate::shared::testing::i18n_for(locale), editor, None, std::rc::Rc::new(NoAreas)), said }
    }

    fn rig() -> Rig {
        rig_in(Locale::En)
    }

    fn cells(r: &Rig) -> Vec<(Option<usize>, i32, i32)> {
        r.vm.view_now().calming_strip.cells.iter().map(|c| (c.element, c.from_mm, c.to_mm)).collect()
    }

    /// A 7 m table at the start of the street, chosen.
    fn with_table() -> Rig {
        let r = rig();
        r.vm.select_calming(0);
        assert!(r.vm.add_calming(CalmingKind::Table, 7_000));
        r.said.take();
        r
    }

    #[test]
    fn a_street_with_a_length_has_one_free_stretch_and_a_street_with_none_has_no_strip() {
        assert_eq!(cells(&rig()), [(None, 0, LENGTH)]);
        let street = Street::sample(0, Side::Right);
        let (ports, _, _, _) = test_ports_with_time();
        let vm = StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), Editor::from_street(&street, &street, 0), None, std::rc::Rc::new(NoAreas));
        assert!(vm.view_now().calming_strip.cells.is_empty());
    }

    #[test]
    fn choosing_a_cell_says_what_it_is_and_add_needs_a_free_stretch() {
        let r = rig();
        assert!(!r.vm.add_calming(CalmingKind::Table, 7_000), "nothing is chosen");
        assert_eq!(r.said.take(), ["Choose a free stretch of the street first."]);
        r.vm.select_calming(0);
        assert_eq!(r.said.take(), ["Free, 0.0 m to 60.0 m, 60.0 m long, 1 of 1"]);
        assert!(r.vm.add_calming(CalmingKind::Crossing, 6_000));
        let v = r.vm.view_now();
        assert_eq!(v.revisions.last().unwrap().label.key, "rev-calming-add");
        assert_eq!(v.calming_strip.selected, Some(0), "the new element is the chosen cell");
        assert_eq!(r.said.take().len(), 1, "one announcement for the edit");
        r.vm.select_calming(0);
        assert!(!r.vm.add_calming(CalmingKind::Table, 7_000), "an element is chosen, not a free stretch");
        assert_eq!(r.said.take().last().unwrap(), "Choose a free stretch of the street first.");
        r.vm.select_calming(9);
        assert!(r.said.take().is_empty(), "a cell that is not there is left alone");
    }

    #[test]
    fn relative_and_edge_selection_walk_the_cells() {
        let r = with_table();
        r.vm.select_calming_relative(1);
        assert_eq!(r.vm.view_now().calming_strip.selected, Some(1));
        r.vm.select_calming_relative(1);
        assert_eq!(r.vm.view_now().calming_strip.selected, Some(1), "no wrap");
        r.vm.select_calming_edge(false);
        assert_eq!(r.vm.view_now().calming_strip.selected, Some(0));
        r.vm.select_calming_edge(true);
        assert_eq!(r.vm.view_now().calming_strip.selected, Some(1));
    }

    #[test]
    fn kind_length_and_remove_change_the_chosen_element_and_say_so() {
        let r = with_table();
        assert!(r.vm.set_calming_kind(CalmingKind::Crossing));
        assert_eq!(r.vm.view_now().revisions.last().unwrap().label.key, "rev-calming-kind");
        assert!(r.vm.set_calming_length(8_000));
        assert_eq!(cells(&r)[0], (Some(0), 0, 8_000));
        assert!(!r.vm.set_calming_length(5_000), "too short");
        assert_eq!(r.said.take().last().unwrap(), "This element must be at least 6.0 m long.");
        assert!(r.vm.remove_calming());
        assert_eq!(cells(&r), [(None, 0, LENGTH)]);
        assert!(!r.vm.remove_calming(), "a free stretch is chosen now");
        assert_eq!(r.said.take().last().unwrap(), "Choose a raised table, crossing, chicane or modal filter first.");
    }

    #[test]
    fn the_kind_picked_on_a_free_stretch_is_kept_and_on_an_element_it_changes_it() {
        let r = rig();
        r.vm.select_calming(0);
        assert_eq!(r.vm.calming_kind_shown(), CalmingKind::Table);
        r.vm.pick_calming_kind(CalmingKind::Crossing);
        assert_eq!(r.vm.calming_kind_shown(), CalmingKind::Crossing);
        assert!(r.vm.add_calming(r.vm.calming_kind_shown(), 7_000));
        assert_eq!(r.vm.view_now().calming_strip.cells[0].kind, Some(CalmingKind::Crossing));
        r.vm.pick_calming_kind(CalmingKind::Table);
        assert_eq!(r.vm.view_now().calming_strip.cells[0].kind, Some(CalmingKind::Table), "the chosen element changed");
    }

    #[test]
    fn a_chicane_is_added_on_the_side_picked_and_the_side_of_a_chosen_one_changes() {
        let r = rig();
        r.vm.select_calming(0);
        r.vm.pick_calming_kind(CalmingKind::Chicane);
        assert_eq!(r.vm.calming_first_shown(), Side::Right, "the right unless picked");
        r.vm.pick_calming_first(Side::Left);
        assert_eq!(r.vm.calming_first_shown(), Side::Left);
        assert!(r.vm.add_calming(CalmingKind::Chicane, CalmingKind::Chicane.default_mm()));
        assert_eq!(r.vm.view_now().calming[0].first, Some(Side::Left));
        // The element is chosen: the side shown is its own, and picking changes it as one revision.
        r.vm.pick_calming_first(Side::Right);
        assert_eq!(r.vm.view_now().calming[0].first, Some(Side::Right));
        assert_eq!(r.vm.view_now().revisions.last().unwrap().label.key, "rev-chicane-first");
        // A table has no side: the pick is ignored for it.
        r.vm.pick_calming_kind(CalmingKind::Table);
        assert_eq!(r.vm.view_now().calming[0].first, None);
    }

    #[test]
    fn the_default_length_follows_the_kind() {
        assert_eq!(CalmingKind::Table.default_mm(), 7_000);
        assert!(CalmingKind::Chicane.default_mm() >= CalmingKind::Chicane.min_mm());
        assert_eq!(CalmingKind::ModalFilter.default_mm(), 2_000);
        assert!(CalmingKind::ModalFilter.default_mm() >= CalmingKind::ModalFilter.min_mm());
    }

    #[test]
    fn a_modal_filter_is_added_with_its_own_default_length_and_takes_no_side() {
        let r = rig();
        r.vm.select_calming(0);
        r.vm.pick_calming_kind(CalmingKind::ModalFilter);
        assert!(r.vm.add_calming(CalmingKind::ModalFilter, CalmingKind::ModalFilter.default_mm()));
        let c = &r.vm.view_now().calming[0];
        assert_eq!((c.kind, c.length_mm, c.first), (CalmingKind::ModalFilter, 2_000, None));
        assert_eq!(r.vm.view_now().revisions.last().unwrap().label.key, "rev-calming-add");
    }

    #[test]
    fn every_refusal_is_said_in_its_words() {
        let r = with_table();
        r.vm.select_calming(1);
        assert!(!r.vm.add_calming(CalmingKind::Table, 70_000));
        assert_eq!(r.said.take().last().unwrap(), "That would run past an end of the street.");
        r.vm.select_calming(0);
        assert!(!r.vm.nudge_calming(-1_000));
        assert_eq!(r.said.take().last().unwrap(), "That would run past an end of the street.");
        assert!(r.vm.nudge_calming(1_000));
        assert_eq!(cells(&r)[1], (Some(0), 1_000, 8_000));
        assert_eq!(r.vm.view_now().calming_strip.selected, Some(1), "the moved element stays chosen");
    }

    #[test]
    fn a_drag_is_one_undoable_step_quiet_while_it_goes_and_escape_cancels() {
        let r = with_table();
        assert!(r.vm.begin_calming_drag());
        r.vm.drag_calming_to(10_000);
        r.vm.drag_calming_to(12_300);
        assert!(r.said.take().is_empty(), "quiet while it goes");
        assert_eq!(cells(&r)[1], (Some(0), 12_300, 19_300));
        assert_eq!(r.vm.view_now().revisions.len(), 1, "only the add so far");
        r.vm.end_calming_drag(true);
        assert_eq!(r.vm.view_now().revisions.len(), 2, "one edit for the whole drag");
        assert_eq!(r.said.take().len(), 1);
        assert!(r.vm.undo());
        assert_eq!(cells(&r)[0], (Some(0), 0, 7_000));
        assert!(r.vm.redo());
        // cancelled: back as it was
        assert!(r.vm.begin_calming_drag());
        r.vm.drag_calming_to(30_000);
        r.vm.end_calming_drag(false);
        assert_eq!(cells(&r)[1], (Some(0), 12_300, 19_300));
        assert_eq!(r.vm.view_now().revisions.len(), 2);
        assert_eq!(r.vm.view_now().calming_strip.selected, Some(1), "still chosen");
    }

    #[test]
    fn a_drag_step_or_an_end_without_a_calming_drag_does_nothing() {
        let r = with_table();
        // another kind of gesture under way: the element is not moved by a calming step
        r.vm.edit(|e| e.begin_gesture());
        r.vm.drag_calming_to(20_000);
        assert_eq!(cells(&r)[0], (Some(0), 0, 7_000));
        r.vm.end_calming_drag(true);
        assert!(r.vm.core.read(|e| e.dragging()), "the other drag is not ended by ours");
        r.vm.end_gesture(false);
        // no drag at all
        r.vm.drag_calming_to(20_000);
        assert_eq!(cells(&r)[0], (Some(0), 0, 7_000));
        assert_eq!(r.vm.view_now().revisions.len(), 1);
    }

    #[test]
    fn a_drag_begun_with_no_element_chosen_is_refused_and_opens_nothing() {
        let r = rig();
        let revisions = r.vm.view_now().revisions.len();
        let refusal = "Choose a raised table, crossing, chicane or modal filter first.";
        // nothing chosen on the strip
        assert!(!r.vm.begin_calming_drag());
        assert_eq!(r.said.take(), [refusal]);
        assert!(!r.vm.core.read(|e| e.dragging()), "no gesture is open");
        assert_eq!(r.vm.view_now().revisions.len(), revisions);
        // the free stretch chosen
        r.vm.select_calming(0);
        r.said.take();
        assert!(!r.vm.begin_calming_drag());
        assert_eq!(r.said.take(), [refusal]);
        assert!(!r.vm.core.read(|e| e.dragging()), "no gesture is open");
        // so there is nothing to end
        r.vm.end_calming_drag(true);
        assert!(r.said.take().is_empty(), "nothing is said");
        assert_eq!(r.vm.view_now().revisions.len(), revisions, "nothing is kept");
        assert_eq!(cells(&r), [(None, 0, LENGTH)]);
    }

    #[test]
    fn drags_of_the_zones_the_curbside_the_stops_and_the_elements_refuse_each_other() {
        let r = with_table();
        // an element drag refuses the others
        assert!(r.vm.begin_calming_drag());
        assert!(!r.vm.begin_boundary_drag());
        assert!(!r.vm.begin_curb_drag());
        assert!(!r.vm.begin_stop_drag());
        assert!(!r.vm.begin_calming_drag(), "and itself");
        assert_eq!(r.said.take().last().unwrap(), "Finish the drag before changing the raised tables.");
        // commands refuse, choosing is ignored
        assert!(!r.vm.nudge_calming(1_000));
        assert!(!r.vm.move_calming(10_000));
        assert!(!r.vm.remove_calming());
        r.vm.select_calming_edge(true);
        assert_eq!(r.vm.view_now().calming_strip.selected, Some(0), "the choice stays on the element being dragged");
        r.vm.end_calming_drag(false);
        // the others' drags refuse an element drag
        assert!(r.vm.begin_boundary_drag());
        assert!(!r.vm.begin_calming_drag());
        r.vm.end_boundary_drag(false);
        r.vm.select_curb(Side::Right, 0);
        assert!(r.vm.add_curb(crate::street::model::Use::Parking, 6_000));
        assert!(r.vm.begin_curb_drag());
        r.vm.select_calming(0);
        assert!(!r.vm.begin_calming_drag());
        r.vm.end_curb_drag(false);
        assert!(r.vm.begin_calming_drag(), "free again");
        r.vm.end_calming_drag(false);
    }

    #[test]
    fn the_words_follow_the_language() {
        let r = rig_in(Locale::FrCa);
        r.vm.select_calming(0);
        let said = r.said.take().join(" ").replace(['\u{a0}', '\u{202f}'], " ");
        assert!(said.starts_with("Libre, de 0,0 m à 60,0 m, 60,0 m de long, 1 sur 1"), "{said}");
        assert!(!r.vm.remove_calming());
        assert_eq!(r.said.take().last().unwrap(), "Choisissez d’abord un plateau, un passage surélevé, une chicane ou un filtre modal.");
    }
}

#[cfg(test)]
mod green_tests {
    use super::*;
    use crate::shared::catalogue::{REGIONS, StreetClass, kind_index};
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{RecordingAnnouncer, test_ports_with_time};
    use crate::street::model::StreetExt;
    use crate::street::model::{GreenForm, GreenKind, Piece, Street, TreeSize, ZoneEnd, ZoneFrame};
    use crate::street::vm::areas::NoAreas;

    const LENGTH: i32 = 60_000;

    /// Two sidewalks of 3 m with two bus lanes between them: pieces 0 and 3 can hold green, 1 and 2 cannot.
    const CURB: [(&str, i32, Option<usize>); 4] = [("sidewalk", 3000, None), ("bus", 3300, Some(1)), ("bus", 3300, Some(0)), ("sidewalk", 3000, None)];

    struct Rig {
        vm: Rc<StreetVm>,
        said: Rc<RecordingAnnouncer>,
    }

    fn rig_of(pieces: &[(&str, i32, Option<usize>)], length_mm: Option<i32>) -> Rig {
        let pieces: Vec<Piece> =
            pieces.iter().map(|&(id, width_mm, direction)| Piece { kind: kind_index(id).unwrap(), width_mm, direction, variants: Vec::new() }).collect();
        let street = Street::imported(StreetClass::Local, Side::Right, &pieces);
        let region = REGIONS.iter().position(|r| r.drive_side == Side::Right).unwrap();
        let (ports, said, _, _) = test_ports_with_time();
        let editor = Editor::from_street(&street, &street, region).with_frame(length_mm.map(|length_mm| ZoneFrame { length_mm, from_end: ZoneEnd::First }));
        Rig { vm: StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), editor, None, std::rc::Rc::new(NoAreas)), said }
    }

    fn rig() -> Rig {
        rig_of(&CURB, Some(LENGTH))
    }

    fn form(kind: GreenKind, at_mm: i32, host: usize) -> GreenForm {
        GreenForm { at_mm: Some(at_mm), host: Some(host), ..GreenForm::new(kind) }
    }

    fn froms(r: &Rig) -> Vec<(i32, usize)> {
        r.vm.view_now().green.cells.iter().map(|c| (c.from_mm, c.track)).collect()
    }

    #[test]
    fn a_street_that_can_take_green_offers_it_before_it_has_any() {
        let r = rig();
        let g = r.vm.view_now().green.clone();
        assert!(g.can_add && g.cells.is_empty() && g.tracks == 0 && g.selected.is_none());
        let unknown = rig_of(&CURB, None);
        assert!(!unknown.vm.view_now().green.can_add, "no length, nothing to lay elements along");
    }

    #[test]
    fn adding_a_tree_selects_it_and_says_so() {
        let r = rig();
        assert!(r.vm.add_green(form(GreenKind::Tree, 10_000, 0)));
        let v = r.vm.view_now();
        assert_eq!(v.green.cells.len(), 1);
        assert_eq!(v.green.selected, Some(0), "the new element is the chosen one");
        assert_eq!((v.green.cells[0].kind, v.green.cells[0].from_mm), (GreenKind::Tree, 10_000));
        assert_eq!(v.revisions.last().unwrap().label.key, "rev-green-add");
        let said = r.said.take();
        assert_eq!(said.len(), 1, "announced once: {said:?}");
        assert!(said[0].contains("Add tree at 10.0 m"), "{said:?}");
    }

    #[test]
    fn adding_with_no_place_asked_goes_to_the_first_clear_one_and_selects_it() {
        let r = rig();
        let bed = GreenForm { host: Some(0), ..GreenForm::new(GreenKind::Bed) };
        assert!(r.vm.add_green_clear(bed));
        assert!(r.vm.add_green_clear(bed));
        let v = r.vm.view_now();
        assert_eq!(v.green.cells.len(), 2);
        assert_eq!(v.green.cells[0].from_mm, 0);
        assert_eq!(v.green.cells[1].from_mm, v.green.cells[0].to_mm, "the second starts where the first ends");
        assert_eq!(v.green.selected, Some(1), "the new element is the chosen one");
        assert_eq!(v.revisions.last().unwrap().label.key, "rev-green-add");
    }

    #[test]
    fn a_new_tree_has_a_pit_that_fits_its_sidewalk_against_the_road_side_edge_of_a_sidewalk() {
        let r = rig();
        let left = GreenForm { size: Some(TreeSize::M), ..form(GreenKind::Tree, 10_000, 0) };
        assert!(r.vm.add_green(left));
        let right = GreenForm { size: Some(TreeSize::L), ..form(GreenKind::Tree, 30_000, 3) };
        assert!(r.vm.add_green(right));
        let cells = r.vm.view_now().green.cells.clone();
        let (a, b) = (&cells[0], &cells[1]);
        // On a 3.0 m sidewalk the pit leaves the 1.8 m path (1.2 m wide) and is as long as its soil needs.
        assert_eq!((a.to_mm - a.from_mm, a.width_mm), (3_000, 1_200), "the medium tree's pit");
        assert_eq!((b.to_mm - b.from_mm, b.width_mm), (4_200, 1_200), "the large tree's pit");
        // The left sidewalk lies 0..3000 with the road to its right, so the pit is against the right edge.
        assert_eq!((a.host, a.fine_mm), (Some(0), 900));
        // The right sidewalk lies 9600..12600 with the road to its left: against the left edge.
        assert_eq!((b.host, b.fine_mm), (Some(3), -900));
    }

    fn failed_green(vm: &StreetVm) -> Vec<&'static str> {
        vm.view_now().checks.iter().filter(|k| k.id.starts_with("green-") && !k.ok).map(|k| k.id).collect()
    }

    #[test]
    fn a_default_tree_passes_its_checks_where_the_host_allows() {
        let r = rig();
        assert!(r.vm.add_green(form(GreenKind::Tree, 10_000, 0)));
        assert_eq!(failed_green(&r.vm), Vec::<&str>::new(), "a medium tree on a 3.0 m sidewalk");
        // A 1.5 m sidewalk is narrower than the path and the pit: the tree is as wide as the sidewalk (its edges are on the
        // grid, its centre on the 50), long enough for its soil.
        let narrow = rig_of(&[("sidewalk", 1500, None), ("travel", 3300, Some(1)), ("travel", 3300, Some(0)), ("sidewalk", 1500, None)], Some(LENGTH)).vm;
        assert!(narrow.add_green(form(GreenKind::Tree, 10_000, 0)));
        let c = narrow.view_now().green.cells[0].clone();
        assert_eq!((c.width_mm, c.to_mm - c.from_mm), (1_500, 2_400));
        assert_eq!(failed_green(&narrow), ["green-clear-path"], "soil and host pass, the walkway honestly fails");
        // A wide planting strip takes the plain pit.
        let strip = rig_of(
            &[("sidewalk", 2000, None), ("planting", 6000, None), ("travel", 3300, Some(1)), ("travel", 3300, Some(0)), ("sidewalk", 2000, None)],
            Some(LENGTH),
        )
        .vm;
        assert!(strip.add_green(form(GreenKind::Tree, 10_000, 1)));
        let c = strip.view_now().green.cells[0].clone();
        assert_eq!((c.width_mm, c.to_mm - c.from_mm), (1_900, 1_900));
        assert_eq!(failed_green(&strip), Vec::<&str>::new());
    }

    #[test]
    fn an_explicit_size_wins_over_the_default_pit() {
        let r = rig();
        let f = GreenForm { length_mm: Some(2_000), width_mm: Some(1_000), ..form(GreenKind::Tree, 10_000, 0) };
        assert!(r.vm.add_green(f));
        let c = r.vm.view_now().green.cells[0].clone();
        assert_eq!((c.to_mm - c.from_mm, c.width_mm), (2_000, 1_000));
    }

    #[test]
    fn an_empty_fine_field_on_change_keeps_where_the_element_stands_across() {
        let r = rig();
        let f = GreenForm { fine_mm: Some(-300), ..form(GreenKind::Tree, 10_000, 0) };
        assert!(r.vm.add_green(f));
        let before = r.vm.view_now().green.cells[0].clone();
        let same_host = GreenForm { host: Some(0), length_mm: Some(3_500), ..GreenForm::new(GreenKind::Tree) };
        assert!(r.vm.change_green(&same_host));
        let after = r.vm.view_now().green.cells[0].clone();
        assert_eq!((after.fine_mm, after.host, after.to_mm - after.from_mm), (before.fine_mm, before.host, 3_500));
        // Only a typed value moves it.
        assert!(r.vm.change_green(&GreenForm { fine_mm: Some(300), ..same_host }));
        assert_eq!(r.vm.view_now().green.cells[0].fine_mm, 300);
    }

    #[test]
    fn a_new_bed_leaves_the_walkway_and_a_narrow_host_is_filled() {
        let r = rig();
        assert!(r.vm.add_green(form(GreenKind::Bed, 10_000, 0)));
        let c = r.vm.view_now().green.cells[0].clone();
        assert_eq!((c.width_mm, c.to_mm - c.from_mm), (1_200, 4_000), "the sidewalk's 3.0 m less the 1.8 m path, 4 m long");
        let v = r.vm.view_now();
        let failed: Vec<_> = v.checks.iter().filter(|k| k.id.starts_with("green-") && !k.ok).map(|k| k.id).collect();
        assert!(failed.is_empty(), "a default bed passes its checks: {failed:?}");
        // A 1.5 m sidewalk is narrower than the path: the bed is the host's width and the check
        // says so.
        let narrow = rig_of(&[("sidewalk", 1500, None), ("travel", 3300, Some(1)), ("travel", 3300, Some(0)), ("sidewalk", 1500, None)], Some(LENGTH)).vm;
        assert!(narrow.add_green(form(GreenKind::RainGarden, 10_000, 0)));
        assert_eq!(narrow.view_now().green.cells[0].width_mm, 1_500);
    }

    #[test]
    fn pressing_change_with_the_fields_as_shown_never_moves_the_element() {
        // The review's drift probe: a 3.35 m sidewalk has its middle off the grid, so a field shown to the tenth of a
        // metre read back 100 mm further on each Change. The field is in centimetres now.
        let r = rig_of(&[("sidewalk", 3350, None), ("travel", 3300, Some(1)), ("travel", 3300, Some(0)), ("sidewalk", 3350, None)], Some(LENGTH));
        let f = GreenForm { size: Some(TreeSize::S), ..form(GreenKind::Tree, 10_000, 0) };
        assert!(r.vm.add_green(f));
        let first = r.vm.view_now().green.cells[0].clone();
        for round in 0..6 {
            let c = r.vm.view_now().green.cells[0].clone();
            // Every field as shown, the length being the one edit.
            let shown = GreenForm {
                kind: c.kind,
                size: c.size,
                at_mm: Some(c.from_mm),
                host: c.host,
                fine_mm: crate::street::view::green_tools::fine_typed(&crate::street::view::green_tools::fine_shown(c.fine_mm)),
                length_mm: Some(c.to_mm - c.from_mm + if round % 2 == 0 { 100 } else { -100 }),
                width_mm: Some(c.width_mm),
            };
            assert!(r.vm.change_green(&shown), "round {round}: {:?}", r.said.take());
            let after = r.vm.view_now().green.cells[0].clone();
            assert_eq!((after.from_mm, after.host, after.fine_mm, after.width_mm), (first.from_mm, first.host, first.fine_mm, first.width_mm), "round {round}");
        }
        // And with nothing edited at all, it changes nothing and says nothing.
        let c = r.vm.view_now().green.cells[0].clone();
        let same = GreenForm {
            fine_mm: crate::street::view::green_tools::fine_typed(&crate::street::view::green_tools::fine_shown(c.fine_mm)),
            host: c.host,
            ..GreenForm::new(c.kind)
        };
        r.said.take();
        assert!(!r.vm.change_green(&same));
        assert_eq!(r.vm.view_now().green.cells[0].fine_mm, first.fine_mm);
        assert!(r.said.take().is_empty());
    }

    #[test]
    fn a_bed_on_a_planting_strip_is_centred_and_as_wide_as_the_strip() {
        let vm = rig_of(
            &[("sidewalk", 2000, None), ("planting", 1500, None), ("travel", 3300, Some(1)), ("travel", 3300, Some(0)), ("sidewalk", 2000, None)],
            Some(LENGTH),
        )
        .vm;
        assert!(vm.add_green(form(GreenKind::Bed, 10_000, 1)));
        let c = vm.view_now().green.cells[0].clone();
        assert_eq!((c.host, c.width_mm), (Some(1), 1_500));
        assert_eq!(c.fine_mm, 0, "centred");
    }

    #[test]
    fn nudging_moves_by_a_metre_and_shift_by_ten() {
        let r = rig();
        assert!(!r.vm.nudge_green(1_000));
        assert_eq!(r.said.take(), ["Choose a tree or planting first."]);
        assert!(r.vm.add_green(form(GreenKind::Tree, 10_000, 0)));
        r.said.take();
        assert!(r.vm.nudge_green(1_000));
        assert_eq!(froms(&r), [(11_000, 0)]);
        assert!(r.vm.nudge_green(10_000));
        assert_eq!(froms(&r), [(21_000, 0)]);
        assert!(r.vm.nudge_green(-21_000));
        assert_eq!(froms(&r), [(0, 0)]);
        assert!(!r.vm.nudge_green(-1_000), "past the end of the street is refused");
        assert_eq!(r.said.take().last().unwrap(), "That would reach past the end of the street or the edge of its section.");
        assert_eq!(r.vm.view_now().green.selected, Some(0), "the choice follows the element");
    }

    #[test]
    fn hosts_at_lists_only_off_roadway_pieces() {
        let r = rig();
        let said = |h: &[(usize, crate::shared::said::Said)]| -> Vec<(usize, String)> {
            h.iter().map(|(i, s)| (*i, say_now(&crate::shared::testing::i18n_for(Locale::En), Units::Metres, s))).collect()
        };
        assert_eq!(said(&r.vm.hosts_at(10_000)), [(0, "Sidewalk, 3.0 m".to_string()), (3, "Sidewalk, 3.0 m".to_string())]);
        assert!(r.vm.hosts_at(LENGTH + 1).is_empty(), "past the end there is no section");
    }

    #[test]
    fn two_elements_side_by_side_take_two_tracks() {
        let r = rig();
        assert!(r.vm.add_green(form(GreenKind::Tree, 10_000, 0)));
        assert!(r.vm.add_green(form(GreenKind::Tree, 10_000, 3)));
        assert!(r.vm.add_green(form(GreenKind::Tree, 30_000, 0)));
        let v = r.vm.view_now();
        assert_eq!(froms(&r), [(10_000, 0), (10_000, 1), (30_000, 0)], "first fit by the range along");
        assert_eq!(v.green.tracks, 2);
        assert_eq!(v.green.length_mm, LENGTH);
    }

    #[test]
    fn green_commands_are_refused_during_any_drag_and_its_drag_refuses_the_others() {
        let r = rig();
        assert!(r.vm.add_green(form(GreenKind::Tree, 10_000, 0)));
        assert!(r.vm.add_green(form(GreenKind::Tree, 30_000, 0)));
        r.vm.select_green(0);
        // another drag is under way
        assert!(r.vm.edit(|e| e.begin_curb_drag()), "a curbside drag is under way");
        r.said.take();
        let before = r.vm.view_now().green.cells.iter().map(|c| c.from_mm).collect::<Vec<_>>();
        assert!(!r.vm.begin_green_drag(), "its drag refuses the others");
        assert!(!r.vm.nudge_green(1_000));
        assert!(!r.vm.add_green(form(GreenKind::Bed, 40_000, 0)));
        assert!(!r.vm.change_green(&GreenForm { length_mm: Some(2_000), ..GreenForm::new(GreenKind::Tree) }));
        assert!(!r.vm.move_green_across(3, 0));
        assert!(!r.vm.resize_green(2_000, 2_000));
        assert!(!r.vm.set_green_size(TreeSize::L));
        assert!(!r.vm.remove_green());
        let said = r.said.take();
        assert!(said.iter().filter(|s| s.contains("Finish the drag")).count() >= 7, "{said:?}");
        assert_eq!(r.vm.view_now().green.cells.iter().map(|c| c.from_mm).collect::<Vec<_>>(), before);
        r.vm.end_gesture(false);
        // and the other way: a green drag refuses the curbside, stops and zones
        assert!(r.vm.begin_green_drag());
        assert!(!r.vm.edit(|e| e.begin_curb_drag()), "the curbside drag is refused");
        assert!(!r.vm.edit(|e| e.begin_stop_drag()), "and the stops' drag");
        assert!(!r.vm.add_green(form(GreenKind::Bed, 40_000, 0)));
        r.vm.drag_green_to(14_000);
        assert_eq!(froms(&r)[0].0, 14_000, "the drag shows each step");
        r.vm.end_green_drag(true);
        assert_eq!(froms(&r)[0].0, 14_000);
        assert_eq!(r.vm.view_now().revisions.iter().filter(|x| x.label.key == "rev-green-move").count(), 1, "one revision for the whole drag");
        assert!(r.vm.add_green(form(GreenKind::Bed, 40_000, 0)), "after the drag it works again");
    }

    #[test]
    fn a_drag_cancelled_puts_the_element_back() {
        let r = rig();
        assert!(r.vm.add_green(form(GreenKind::Tree, 10_000, 0)));
        assert!(r.vm.begin_green_drag());
        r.vm.drag_green_to(20_000);
        r.vm.end_green_drag(false);
        assert_eq!(froms(&r), [(10_000, 0)]);
        assert_eq!(r.vm.view_now().green.selected, Some(0));
    }

    #[test]
    fn a_drag_begun_with_no_element_chosen_is_refused_and_opens_nothing() {
        let r = rig();
        let revisions = r.vm.view_now().revisions.len();
        assert!(!r.vm.begin_green_drag());
        assert_eq!(r.said.take(), ["Choose a tree or planting first."]);
        assert!(!r.vm.core.read(|e| e.dragging()), "no gesture is open");
        assert_eq!(r.vm.view_now().revisions.len(), revisions);
    }

    #[test]
    fn the_tools_show_the_chosen_element() {
        let r = rig();
        let mut f = form(GreenKind::Tree, 20_000, 3);
        f.size = Some(TreeSize::L);
        f.fine_mm = Some(-500);
        assert!(r.vm.add_green(f));
        assert!(r.vm.add_green(form(GreenKind::Bioswale, 40_000, 0)));
        r.vm.select_green(0);
        let v = r.vm.view_now();
        let c = &v.green.cells[v.green.selected.unwrap()];
        assert_eq!((c.kind, c.size, c.from_mm, c.host, c.fine_mm, c.width_mm), (GreenKind::Tree, Some(TreeSize::L), 20_000, Some(3), -500, 1_200));
        r.vm.select_green_relative(1);
        let v = r.vm.view_now();
        let c = &v.green.cells[v.green.selected.unwrap()];
        assert_eq!((c.kind, c.size, c.to_mm - c.from_mm, c.host), (GreenKind::Bioswale, None, 20_000, Some(0)));
        r.vm.select_green_edge(false);
        assert_eq!(r.vm.view_now().green.selected, Some(0));
        r.vm.select_green_edge(true);
        assert_eq!(r.vm.view_now().green.selected, Some(1));
        r.vm.select_green_relative(1);
        assert_eq!(r.vm.view_now().green.selected, Some(1), "arrows stop at the ends");
    }

    #[test]
    fn selecting_says_what_is_chosen() {
        let r = rig();
        assert!(r.vm.add_green(form(GreenKind::Tree, 10_000, 0)));
        assert!(r.vm.add_green(form(GreenKind::Bed, 30_000, 0)));
        r.said.take();
        r.vm.select_green(0);
        assert_eq!(r.said.take(), ["Tree at 10.0 m, on sidewalk, 10.0 m to 13.0 m, 3.0 m long, 1 of 2"]);
    }

    #[test]
    fn changing_resizing_moving_across_and_removing_are_undoable_edits() {
        let r = rig();
        assert!(r.vm.add_green(form(GreenKind::Tree, 10_000, 0)));
        assert!(r.vm.set_green_size(TreeSize::L));
        assert_eq!(r.vm.view_now().green.cells[0].size, Some(TreeSize::L));
        assert!(r.vm.resize_green(2_500, 1_000));
        let c = r.vm.view_now().green.cells[0].clone();
        assert_eq!((c.to_mm - c.from_mm, c.width_mm), (2_500, 1_000));
        assert!(r.vm.move_green_across(3, 0));
        let c = r.vm.view_now().green.cells[0].clone();
        assert_eq!((c.host, c.fine_mm), (Some(3), 0));
        // one revision for a change of several fields
        let revisions = r.vm.view_now().revisions.len();
        let change = GreenForm {
            at_mm: Some(20_000),
            length_mm: Some(2_000),
            width_mm: Some(2_400),
            host: Some(0),
            fine_mm: Some(0),
            ..GreenForm::new(GreenKind::Tree)
        };
        assert!(r.vm.change_green(&change));
        let v = r.vm.view_now();
        assert_eq!(v.revisions.len(), revisions + 1);
        let c = &v.green.cells[0];
        assert_eq!((c.from_mm, c.to_mm, c.width_mm, c.host, c.fine_mm), (20_000, 22_000, 2_400, Some(0), 0));
        assert_eq!(v.green.selected, Some(0));
        assert!(r.vm.remove_green());
        assert!(r.vm.view_now().green.cells.is_empty());
        assert!(!r.vm.remove_green());
        assert_eq!(r.said.take().last().unwrap(), "Choose a tree or planting first.");
        assert!(r.vm.undo());
        assert_eq!(r.vm.view_now().green.cells.len(), 1);
    }

    #[test]
    fn a_refused_add_says_why_and_changes_nothing() {
        let r = rig();
        assert!(r.vm.add_green(form(GreenKind::Tree, 10_000, 0)));
        r.said.take();
        assert!(!r.vm.add_green(form(GreenKind::Tree, 10_000, 0)), "the same place");
        assert_eq!(r.said.take(), ["That would overlap another tree or planting."]);
        assert!(!r.vm.add_green(form(GreenKind::Bioswale, 50_000, 0)), "20 m from 50 m runs past the end of the street");
        assert_eq!(r.said.take(), ["That would reach past the end of the street or the edge of its section."]);
        assert!(!r.vm.add_green(GreenForm { at_mm: Some(10_000), host: Some(1), ..GreenForm::new(GreenKind::Bed) }), "piece 1 is a roadway");
        assert_eq!(r.said.take(), ["That cannot stand on the roadway."]);
        assert_eq!(r.vm.view_now().green.cells.len(), 1);
    }
}

#[cfg(test)]
mod level_tests {
    //! The details panel shows one level at a time, the one the person reached last, under a path to it.
    use super::*;
    use crate::shared::catalogue::kind_index;
    use crate::shared::i18n::Locale;
    use crate::shared::ports::test_ports_with_time;
    use crate::street::model::StreetExt;
    use crate::street::model::{CalmingKind, GreenForm, GreenKind, StopKind, Street, Use, ZoneEnd, ZoneFrame};
    use crate::street::vm::areas::NoAreas;
    use crate::street::vm::level::Level;

    /// The sample street (parking on both sides), 60 m long and anchored, so its strips can hold things.
    fn vm_in(locale: Locale) -> Rc<StreetVm> {
        let street = Street::sample(0, Side::Right);
        let (ports, _, _, _) = test_ports_with_time();
        let editor = Editor::from_street(&street, &street, 0).with_frame(Some(ZoneFrame { length_mm: 60_000, from_end: ZoneEnd::First }));
        StreetVm::new(ports, crate::shared::testing::i18n_for(locale), editor, None, std::rc::Rc::new(NoAreas))
    }

    fn vm() -> Rc<StreetVm> {
        vm_in(Locale::En)
    }

    /// The path's steps as words, the current one marked with a star.
    fn path(vm: &StreetVm) -> Vec<String> {
        vm.path().into_iter().map(|c| if c.current { format!("*{}", c.label) } else { c.label }).collect()
    }

    fn first_piece(vm: &StreetVm) -> u32 {
        vm.view_now().segments[0].uid
    }

    #[test]
    fn the_panel_shows_the_street_until_something_is_chosen() {
        let vm = vm();
        assert_eq!(vm.level(), Level::Street);
        assert_eq!(path(&vm), ["*Street"]);
    }

    #[test]
    fn pressing_a_piece_shows_it_under_the_street() {
        let vm = vm();
        vm.select(Some(first_piece(&vm)));
        assert_eq!(vm.level(), Level::Piece);
        assert_eq!(path(&vm), ["Street", "*Sidewalk"]);
    }

    #[test]
    fn a_curbside_stretch_is_shown_along_the_street_not_under_a_zone() {
        let vm = vm();
        vm.select_curb(Side::Right, 0);
        assert_eq!(vm.level(), Level::Curb);
        assert_eq!(path(&vm), ["Street", "*Free stretch"]);
        assert!(vm.add_curb(Use::Parking, 6_000));
        assert_eq!(path(&vm), ["Street", "*Parking"], "the use just added is the one chosen");
    }

    #[test]
    fn a_stop_a_raised_element_and_a_tree_each_show_their_own_level() {
        let vm = vm();
        vm.select_stop(Side::Right, 0);
        assert_eq!(vm.level(), Level::Stop);
        assert!(vm.add_stop(StopKind::Bulb, 8_000));
        assert_eq!(vm.level(), Level::Stop);
        assert_eq!(path(&vm), ["Street", "*Curb extension"]);

        vm.select_calming(0);
        assert_eq!(vm.level(), Level::Calming);
        assert!(vm.add_calming(CalmingKind::Table, 7_000));
        assert_eq!(path(&vm), ["Street", "*Raised table"]);

        assert!(vm.add_green_clear(GreenForm::new(GreenKind::Tree)), "adding a tree chooses it");
        assert_eq!(vm.level(), Level::Green);
        assert_eq!(path(&vm), ["Street", "*Tree"]);
    }

    #[test]
    fn a_named_stop_is_named_on_the_path() {
        let vm = vm();
        vm.select_stop(Side::Right, 0);
        assert!(vm.add_stop(StopKind::Bulb, 8_000));
        assert!(vm.name_stop("Rachel / Saint-Denis"));
        assert_eq!(path(&vm), ["Street", "*Rachel / Saint-Denis"]);
        assert!(vm.name_stop("  "), "a blank name takes the name away");
        assert_eq!(path(&vm), ["Street", "*Curb extension"], "the kind names it again");
    }

    #[test]
    fn a_name_typed_before_the_stop_is_added_names_it_on_the_path() {
        let vm = vm();
        vm.select_stop(Side::Right, 0);
        assert!(vm.name_stop("Mont-Royal"));
        assert!(vm.add_stop(StopKind::Bulb, 8_000));
        assert_eq!(path(&vm), ["Street", "*Mont-Royal"]);
    }

    #[test]
    fn adding_a_piece_shows_the_piece_added() {
        let vm = vm();
        assert!(vm.apply(|e| e.add(kind_index("travel").unwrap(), 1) != 0));
        assert_eq!(vm.level(), Level::Piece);
        assert_eq!(path(&vm).last().map(String::as_str), Some("*Driving lane"));
    }

    #[test]
    fn a_step_of_the_path_shows_that_level_and_keeps_what_is_chosen() {
        let vm = vm();
        let uid = first_piece(&vm);
        vm.select(Some(uid));
        vm.show_level(Level::Street);
        assert_eq!(vm.level(), Level::Street);
        assert_eq!(vm.view_now().selected, Some(uid), "the piece stays chosen");
        vm.show_level(Level::Piece);
        assert_eq!(path(&vm), ["Street", "*Sidewalk"]);
        vm.select(Some(uid));
        assert_eq!(vm.level(), Level::Piece, "pressing the same piece again shows it");
    }

    #[test]
    fn a_level_whose_thing_is_let_go_shows_its_parent() {
        let vm = vm();
        vm.select(Some(first_piece(&vm)));
        vm.select(None);
        assert_eq!(vm.level(), Level::Street, "a piece belongs to the street");
        vm.show_level(Level::Piece);
        assert_eq!(vm.level(), Level::Street, "nothing to show at the piece level");
        vm.show_level(Level::Green);
        assert_eq!(vm.level(), Level::Street, "a tree runs along the street");
    }

    #[test]
    fn an_edit_of_a_piece_never_moves_the_panel_to_a_stretch_chosen_earlier() {
        // A strip keeps its choice while its row comes and goes with the pieces: a direction, curb or width that brings
        // a row back must not take the panel (and the focus in it) away from the piece being edited.
        for sample in 0..6 {
            for side in [Side::Left, Side::Right] {
                let street = Street::sample(sample, Side::Right);
                let (ports, _, _, _) = test_ports_with_time();
                let editor = Editor::from_street(&street, &street, 0).with_frame(Some(ZoneFrame { length_mm: 60_000, from_end: ZoneEnd::First }));
                let vm = StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), editor, None, std::rc::Rc::new(NoAreas));
                vm.select_stop(side, 0);
                vm.select_curb(side, 0);
                vm.select_calming(0);
                let uids: Vec<u32> = vm.view_now().segments.iter().map(|s| s.uid).collect();
                for uid in uids {
                    for dir in [None, Some(0usize), Some(1), Some(2)] {
                        vm.select(Some(uid));
                        vm.edit(|e| e.set_direction(uid, dir));
                        assert_eq!(vm.level(), Level::Piece, "sample {sample}, {side:?}, piece {uid}, direction {dir:?}");
                    }
                    for curb in [None, Some(0usize), Some(1), Some(2)] {
                        vm.select(Some(uid));
                        vm.edit(|e| e.set_curb(uid, curb));
                        assert_eq!(vm.level(), Level::Piece, "sample {sample}, {side:?}, piece {uid}, curb {curb:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn undo_that_brings_a_strip_back_does_not_show_its_stretch() {
        let vm = vm();
        vm.select_curb(Side::Right, 0);
        let parking = vm.view_now().segments.iter().rev().find(|s| crate::shared::catalogue::KINDS[s.kind].id == "parking").unwrap().uid;
        vm.select(Some(parking));
        assert!(vm.apply(|e| e.remove(parking)));
        assert!(vm.undo());
        assert_ne!(vm.level(), Level::Curb, "nothing on the curb was chosen by the undo");
    }

    #[test]
    fn the_path_is_in_french_too() {
        let vm = vm_in(Locale::FrCa);
        vm.select(Some(first_piece(&vm)));
        assert_eq!(path(&vm), ["Rue", "*Trottoir"]);
        vm.select_curb(Side::Right, 0);
        assert_eq!(path(&vm), ["Rue", "*Tronçon libre"]);
    }
}

#[cfg(test)]
mod add_menu_tests {
    //! The Add a piece menu: the topic it opens on, which items are greyed and why, the search, and what choosing an
    //! item adds.
    use super::*;
    use crate::shared::catalogue::{KINDS, REGIONS, StreetClass, kind_index};
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{RecordingAnnouncer, test_ports_with_time};
    use crate::street::model::{CalmingKindExt, GreenKind, Piece, Street, StreetExt, ZoneEnd, ZoneFrame};
    use crate::street::vm::add_menu::{Entry, Item, Topic, insert_index};
    use crate::street::vm::areas::NoAreas;

    struct Rig {
        vm: Rc<StreetVm>,
        said: Rc<RecordingAnnouncer>,
    }

    fn rig_of(street: &Street, locale: Locale) -> Rig {
        let region = REGIONS.iter().position(|r| r.drive_side == Side::Right).unwrap();
        let (ports, said, _, _) = test_ports_with_time();
        let editor = Editor::from_street(street, street, region).with_frame(Some(ZoneFrame { length_mm: 60_000, from_end: ZoneEnd::First }));
        Rig { vm: StreetVm::new(ports, crate::shared::testing::i18n_for(locale), editor, None, std::rc::Rc::new(NoAreas)), said }
    }

    /// The sample street (parking on both sides), 60 m long and anchored, so its strips can hold things.
    fn sample_in(locale: Locale) -> Rig {
        rig_of(&Street::sample(0, Side::Right), locale)
    }

    /// A street of these pieces, 60 m long and anchored.
    fn street_in(pieces: &[(&str, i32, Option<usize>)], locale: Locale) -> Rig {
        let pieces: Vec<Piece> =
            pieces.iter().map(|&(id, width_mm, direction)| Piece { kind: kind_index(id).unwrap(), width_mm, direction, variants: Vec::new() }).collect();
        rig_of(&Street::imported(StreetClass::Local, Side::Right, &pieces), locale)
    }

    /// Sidewalks and a bike lane: no lane a bus can stop in.
    const NO_BUS: [(&str, i32, Option<usize>); 3] = [("sidewalk", 3000, None), ("bike", 1800, None), ("sidewalk", 3000, None)];
    /// Right-hand traffic: sidewalk, parking, a bus lane each way, parking and a sidewalk.
    const PARKED: [(&str, i32, Option<usize>); 6] =
        [("sidewalk", 3000, None), ("parking", 2400, None), ("bus", 3300, Some(1)), ("bus", 3300, Some(0)), ("parking", 2400, None), ("sidewalk", 3000, None)];

    fn piece(id: &str) -> Item {
        Item::Piece(kind_index(id).unwrap())
    }

    fn names(r: &Rig, entries: &[Entry]) -> Vec<String> {
        entries.iter().map(|e| r.vm.i18n().tr_now(&e.item.name_key(), &Args::new())).collect()
    }

    #[test]
    fn the_menu_opens_on_the_topic_of_what_is_chosen() {
        let r = sample_in(Locale::En);
        assert_eq!(r.vm.add_menu_opening(), Topic::Walking, "the street");
        assert!(r.vm.add_item(piece("bike")));
        assert_eq!(r.vm.level(), Level::Piece);
        assert_eq!(r.vm.add_menu_opening(), Topic::Cycling, "a bike lane");
        r.vm.select_stop(Side::Right, 0);
        assert!(r.vm.add_stop(StopKind::Bulb, 8_000));
        assert_eq!(r.vm.add_menu_opening(), Topic::Transit, "a stop");
        assert!(r.vm.add_green_clear(GreenForm::new(GreenKind::Tree)));
        assert_eq!(r.vm.add_menu_opening(), Topic::Greenery, "a tree");
        r.vm.select_calming(0);
        assert!(r.vm.add_calming(CalmingKind::Table, 7_000));
        assert_eq!(r.vm.add_menu_opening(), Topic::Calming, "a raised table");

        let r = sample_in(Locale::En);
        r.vm.select_curb(Side::Right, 0);
        assert_eq!(r.vm.level(), Level::Curb);
        assert_eq!(r.vm.add_menu_opening(), Topic::Walking, "a curbside free stretch");
        assert!(r.vm.add_curb(Use::Parking, 6_000));
        assert_eq!(r.vm.add_menu_opening(), Topic::Roadway, "a parking use");
        assert!(r.vm.set_curb_use(Use::Tree));
        assert_eq!(r.vm.add_menu_opening(), Topic::Greenery, "a street tree on the curbside");
    }

    #[test]
    fn unavailable_items_stay_listed_with_the_reason() {
        let r = street_in(&NO_BUS, Locale::En);
        let transit = r.vm.add_entries(Topic::Transit);
        assert_eq!(transit.len(), 6);
        assert!(transit[..3].iter().all(|e| e.unavailable.is_none()), "pieces can always be added");
        assert!(transit[3..].iter().all(|e| e.unavailable == Some(Said::new("add-stops-no-lane"))), "{transit:?}");
        assert!(transit.iter().all(|e| e.topic == Topic::Transit));
    }

    #[test]
    fn entries_follow_the_view() {
        let r = street_in(&PARKED, Locale::En);
        assert!(r.vm.add_entries(Topic::Transit).iter().all(|e| e.unavailable.is_none()));
        let gone: Vec<u32> = r.vm.view_now().segments.iter().filter(|s| matches!(KINDS[s.kind].id, "bus" | "parking")).map(|s| s.uid).collect();
        assert_eq!(gone.len(), 4);
        for uid in gone {
            assert!(r.vm.apply(|e| e.remove(uid)));
        }
        let transit = r.vm.add_entries(Topic::Transit);
        assert!(transit[3..].iter().all(|e| e.unavailable == Some(Said::new("add-stops-no-lane"))), "{transit:?}");
    }

    #[test]
    fn search_matches_names_as_written_ignoring_case_and_accents() {
        let r = street_in(&NO_BUS, Locale::En);
        let lane = r.vm.add_search("lane");
        assert_eq!(names(&r, &lane), ["Bike lane", "Transit lane", "Driving lane"]);
        assert_eq!(lane.iter().map(|e| e.topic).collect::<Vec<_>>(), [Topic::Cycling, Topic::Transit, Topic::Roadway]);
        assert!(r.vm.add_search("bus stop").is_empty(), "names as written only");
        // "tree" is anywhere in a name, "Street lamp" too.
        assert_eq!(names(&r, &r.vm.add_search("TREE")), ["Tree", "Street lamp"]);
        assert!(r.vm.add_search("").is_empty() && r.vm.add_search("  ").is_empty());
        let curb = r.vm.add_search("curb stop");
        assert_eq!(names(&r, &curb), ["Curb stop"]);
        assert_eq!(curb[0].unavailable, Some(Said::new("add-stops-no-lane")), "a greyed item matches and keeps its reason");

        let r = street_in(&NO_BUS, Locale::FrCa);
        let arret = r.vm.add_search("arret");
        assert_eq!(names(&r, &arret), ["Arrêt au trottoir"]);
        assert_eq!(r.vm.add_search("Arrêt"), arret);
        assert_eq!(names(&r, &r.vm.add_search("cafe")), ["Terrasse de café"]);
        assert_eq!(names(&r, &r.vm.add_search("station d'autobus")), ["Station d’autobus"], "a plain apostrophe finds a typographic one");
    }

    #[test]
    fn the_search_follows_a_language_switch() {
        let r = street_in(&NO_BUS, Locale::En);
        assert_eq!(r.vm.add_search("banc").len(), 0);
        r.vm.i18n().set(Locale::FrCa);
        assert_eq!(names(&r, &r.vm.add_search("banc")), ["Banc"]);
    }

    #[test]
    fn an_unavailable_item_adds_nothing_and_says_why() {
        let r = street_in(&NO_BUS, Locale::En);
        let before = r.vm.read(|e| e.snapshot());
        assert!(!r.vm.add_item(Item::Stop(StopKind::Curb)));
        assert_eq!(r.vm.read(|e| e.snapshot()), before, "nothing added");
        assert_eq!(r.said.take(), ["Stops need a lane a bus can stop in on this street."]);
    }

    /// Two view-models of the same street: `a` adds through the menu's item, `b` the way the old menu did.
    fn both() -> (Rig, Rig) {
        (sample_in(Locale::En), sample_in(Locale::En))
    }

    fn street(r: &Rig) -> Street {
        r.vm.read(|e| e.snapshot())
    }

    #[test]
    fn each_item_adds_what_it_added_before() {
        let bike = kind_index("bike").unwrap();
        let (a, b) = both();
        let uid = a.vm.view_now().segments[1].uid;
        a.vm.select(Some(uid));
        b.vm.select(Some(uid));
        assert!(a.vm.add_item(Item::Piece(bike)));
        assert!(b.vm.apply(|e| e.add(bike, insert_index(&b.vm.view_now())) != 0));
        assert_eq!(a.vm.view_now().segments[2].kind, bike, "after the selected piece");
        assert_eq!(street(&a), street(&b));
        assert_eq!(a.said.take(), b.said.take(), "announced alike");

        let (a, b) = both();
        a.vm.select_stop(Side::Right, 0);
        b.vm.select_stop(Side::Right, 0);
        assert!(a.vm.add_item(Item::Stop(StopKind::Bulb)));
        b.vm.pick_stop_kind(StopKind::Bulb);
        assert!(b.vm.add_stop(StopKind::Bulb, crate::standards::model::stop_min_mm()));
        let v = a.vm.view_now();
        let cell = v.stops.sides.iter().find_map(|s| s.cells.get(s.selected?)).unwrap();
        assert_eq!((cell.kind, cell.to_mm - cell.from_mm), (Some(StopKind::Bulb), 8_000), "into the chosen free stretch");
        assert_eq!(street(&a), street(&b));

        let (a, b) = both();
        a.vm.select_calming(0);
        b.vm.select_calming(0);
        assert!(a.vm.add_item(Item::Calming(CalmingKind::Chicane)));
        b.vm.pick_calming_kind(CalmingKind::Chicane);
        assert!(b.vm.add_calming(CalmingKind::Chicane, CalmingKind::Chicane.default_mm()));
        assert_eq!(street(&a).calming.len(), 1);
        assert_eq!(street(&a), street(&b));

        let (a, b) = both();
        assert!(a.vm.add_item(Item::Green(GreenKind::Bed)));
        assert!(b.vm.add_green_clear(GreenForm::new(GreenKind::Bed)));
        assert_eq!(street(&a).green.len(), 1);
        assert_eq!(street(&a), street(&b));
        assert_eq!(a.said.take(), b.said.take());
    }

    #[test]
    fn the_matches_are_counted_in_both_languages() {
        let r = sample_in(Locale::En);
        r.vm.say_matches(0);
        r.vm.say_matches(1);
        r.vm.say_matches(3);
        assert_eq!(r.said.take(), ["No matches", "One match", "3 matches"]);
        let r = sample_in(Locale::FrCa);
        r.vm.say_matches(0);
        r.vm.say_matches(1);
        r.vm.say_matches(3);
        assert_eq!(r.said.take(), ["Aucun résultat", "Un résultat", "3 résultats"]);
    }
}

/// A street shown read-only (`Storage::read_only`, a page opened with `project_id::VIEW`): every edit is refused, by the
/// page or by a command called as it is, and nothing reaches the city or the sync; choosing and looking still work.
#[cfg(test)]
mod read_only_tests {
    use super::*;
    use crate::city::binding::CityBinding;
    use crate::city::store::CityStore;
    use crate::shared::catalogue::{Side, kind_index};
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{ManualScheduler, MemoryStorage, RecordingAnnouncer, Storage, test_ports_with_time};
    use crate::shared::scoped::ScopedStorage;
    use crate::street::model::{GreenKind, Template};
    use crate::street::vm::areas::NoAreas;

    struct Rig {
        vm: Rc<StreetVm>,
        said: Rc<RecordingAnnouncer>,
        time: Rc<ManualScheduler>,
        storage: Rc<MemoryStorage>,
    }

    /// Every key the browser holds, with its value.
    fn stored(storage: &MemoryStorage) -> Vec<(String, Option<String>)> {
        let mut keys = storage.keys();
        keys.sort();
        keys.into_iter().map(|k| (k.clone(), storage.recall(&k))).collect()
    }

    /// A street of project `p1` edited once before (so there is something to undo and start over from), opened on a
    /// page that views the project read-only, in `locale`.
    fn rig_in(locale: Locale) -> Rig {
        let (ports, said, storage, time) = test_ports_with_time();
        let own: Rc<dyn Storage> = Rc::new(ScopedStorage::new(storage.clone(), "p1"));
        let store = CityStore::sample(own);
        let edge = store.open().view(0).edges[0].uid;
        let mut s = store.open().street_editor(edge, 0).unwrap().snapshot();
        s.segments[0].width_mm += 100;
        assert!(store.write_street(edge, s));
        let view: Rc<dyn Storage> = Rc::new(ScopedStorage::new(storage.clone(), "p1").only_to_read());
        let store = CityStore::sample(view.clone());
        let street = store.open().street_editor(edge, 0).unwrap();
        let binding = CityBinding::street(store, edge);
        let vm = StreetVm::new(
            Ports { storage: view, ..ports },
            crate::shared::testing::i18n_for(locale),
            street,
            Some(std::rc::Rc::new(binding)),
            std::rc::Rc::new(NoAreas),
        );
        Rig { vm, said, time, storage }
    }

    fn rig() -> Rig {
        rig_in(Locale::En)
    }

    const REFUSED: &str = "This design is open read-only: nothing can be changed.";

    /// The region (the shell gives the one kept, on load and when chosen) is the design's drive side: shown read-only
    /// it is not taken, and nothing is said, so a page opened with the other side kept says nothing on load.
    #[test]
    fn a_region_is_not_taken_and_nothing_is_said() {
        use crate::shell::Target;
        let r = rig();
        assert!(r.vm.region_is_design(), "the drive side is the design's");
        let (street, region) = (r.vm.read(|e| e.snapshot()), r.vm.region_id());
        let left = crate::shared::catalogue::REGIONS.iter().position(|g| g.id == "united-kingdom").unwrap();
        assert_ne!(region, "united-kingdom");
        assert!(!r.vm.apply_region(left));
        assert_eq!((r.vm.read(|e| e.snapshot()), r.vm.region_id()), (street, region));
        assert!(r.said.take().is_empty());
    }

    #[test]
    fn the_street_says_it_is_read_only_and_one_opened_to_edit_is_not() {
        assert!(rig().vm.read_only());
        let (ports, ..) = test_ports_with_time();
        assert!(!StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), Editor::new(0), None, std::rc::Rc::new(NoAreas)).read_only());
    }

    /// The hint under the drawing names only the keys that work: shown read-only, the arrows that choose.
    #[test]
    fn the_focus_hint_names_only_what_the_keys_still_do() {
        assert_eq!(rig().vm.focus_hint_key(), "st-focus-hint-read-only");
        let (ports, ..) = test_ports_with_time();
        assert_eq!(
            StreetVm::new(ports, crate::shared::testing::i18n_for(Locale::En), Editor::new(0), None, std::rc::Rc::new(NoAreas)).focus_hint_key(),
            "st-focus-hint"
        );
        let tr = |locale| crate::shared::testing::i18n_for(locale).tr_now("st-focus-hint-read-only", &crate::shared::i18n::Args::new());
        assert_eq!(tr(Locale::En), "Arrows select.");
        assert_eq!(tr(Locale::FrCa), "Les flèches sélectionnent.");
    }

    #[test]
    fn every_edit_command_is_refused_and_said_and_leaves_the_street_and_the_storage_as_they_were() {
        let r = rig();
        let before = stored(&r.storage);
        let street = r.vm.read(|e| e.snapshot());
        let uid = r.vm.view_now().segments[0].uid;
        let (revisions, can) = (r.vm.view_now().revisions.len(), (r.vm.view_now().can_undo, r.vm.view_now().changed));
        assert!(can.0 && can.1, "the earlier edit can be undone and started over from");
        let travel = kind_index("travel").unwrap();
        let refused: Vec<(&str, Box<dyn Fn(&StreetVm) -> bool>)> = vec![
            ("apply", Box::new(move |vm| vm.apply(|e| e.nudge_width(uid, 100)))),
            ("undo", Box::new(|vm| vm.undo())),
            ("redo", Box::new(|vm| vm.redo())),
            ("reset", Box::new(|vm| vm.reset())),
            ("template", Box::new(|vm| vm.apply_template(Template::School))),
            ("measure", Box::new(|vm| vm.apply_measure("B1"))),
            ("transform", Box::new(|vm| vm.apply_choice(crate::street::vm::transform::Choice::Template(Template::Greenway)))),
            ("add a piece", Box::new(move |vm| vm.add_item(Item::Piece(travel)))),
            ("add green", Box::new(|vm| vm.add_green_clear(GreenForm::new(GreenKind::Bed)))),
            ("split", Box::new(|vm| vm.split_zone(None))),
            ("boundary", Box::new(|vm| vm.move_boundary(10_000))),
            ("boundary drag", Box::new(|vm| vm.begin_boundary_drag())),
            ("speed", Box::new(|vm| vm.set_speed(Some(30)))),
            ("calming", Box::new(|vm| vm.add_calming(CalmingKind::Table, 7_000))),
        ];
        for (what, command) in &refused {
            assert!(!command(&r.vm), "{what} is refused");
            assert_eq!(r.said.take(), [REFUSED], "{what} says why");
            assert_eq!(r.vm.read(|e| e.snapshot()), street, "{what} changes nothing");
        }
        r.vm.end_gesture(true);
        r.vm.flush();
        r.time.advance(1_000);
        assert_eq!(r.vm.read(|e| e.snapshot()), street);
        assert_eq!(r.vm.view_now().revisions.len(), revisions, "the earlier edit and nothing more");
        assert_eq!(stored(&r.storage), before, "nothing written, nothing marked for the sync");
    }

    #[test]
    fn a_change_made_by_any_other_way_is_put_back_and_nothing_is_kept() {
        let r = rig();
        let before = stored(&r.storage);
        let street = r.vm.read(|e| e.snapshot());
        let uid = r.vm.view_now().segments[0].uid;
        let refused = "This design is open read-only: nothing can be changed.";
        assert!(!r.vm.edit(|e| e.nudge_width(uid, 100)), "the model took it, and the page refuses it: no edit to announce");
        assert_eq!(r.said.take(), [refused]);
        assert!(!r.vm.quiet(|e| e.remove(uid)));
        r.vm.quiet(|e| e.begin_gesture());
        assert!(!r.vm.quiet(|e| e.nudge_width(uid, 100)));
        r.vm.end_gesture(true);
        assert_eq!(r.vm.read(|e| e.snapshot()), street);
        r.time.advance(1_000);
        r.vm.flush();
        assert_eq!(stored(&r.storage), before);
        let said = r.said.take();
        assert!(!said.is_empty() && said.iter().all(|s| s == refused), "each change refused and said, none announced as an edit: {said:?}");
    }

    #[test]
    fn choosing_and_looking_still_work() {
        let r = rig();
        let before = stored(&r.storage);
        let uid = r.vm.view_now().segments[1].uid;
        r.vm.select(Some(uid));
        assert_eq!(r.vm.view_now().selected, Some(uid));
        assert!(!r.said.take().is_empty(), "the choice is said");
        r.vm.select_relative(1);
        assert_ne!(r.vm.view_now().selected, Some(uid));
        r.vm.show_level(Level::Street);
        assert_eq!(r.vm.level(), Level::Street);
        r.vm.quiet(|e| e.set_time(8 * 60));
        assert_eq!(r.vm.view_now().time_min, 8 * 60, "the time of day shown is not the street");
        r.vm.select_curb(Side::Right, 0);
        r.vm.flush();
        r.time.advance(1_000);
        assert_eq!(stored(&r.storage), before);
    }

    #[test]
    fn the_refusal_is_said_in_the_language_of_the_page() {
        let r = rig_in(Locale::FrCa);
        assert!(!r.vm.undo());
        assert_eq!(r.said.take(), ["Cet aménagement est ouvert en lecture seule\u{a0}: rien ne peut y être modifié."]);
    }

    #[test]
    fn a_link_from_the_street_keeps_the_project_read_only() {
        assert_eq!(rig().vm.link("map.html"), "map.html?project=p1&view=1");
    }
}
