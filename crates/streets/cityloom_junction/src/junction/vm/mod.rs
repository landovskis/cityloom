//! The junction page's view-model: the junction being edited, what is said when
//! it changes, and keeping what is made in the city. The views read its view and
//! send it what the person does.

pub mod claims;
pub mod compare;
pub mod eye;
pub mod home;
pub mod keys;
pub use crate::junction::draw::text;
pub mod transit_list;
pub mod watch;

use std::rc::Rc;

use leptos::prelude::*;

use crate::junction::model::read_model::JView;
use crate::junction::model::signal;
use crate::junction::model::{Junction, Refusal, State, Target};
use crate::junction::vm::home::JunctionHome;
use crate::sync::model::{Change, Kind, Origin};
use cityloom_util_design::scenarios::{ScenarioHost, ScenarioPage, ScenarioState, scenario_actions};
use cityloom_util_design_model::place_facts::{NoTransit, PlaceTransit};
use cityloom_util_design_model::scenario_terms::{News, ScenarioStore};
use cityloom_util_ports_model::keeper::Keeper;
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::Said;
use cityloom_util_text_model::said::say_now;
use cityloom_util_text_model::units::Units;
use cityloom_util_view::core::Core;

pub struct JunctionVm {
    #[cfg(any(test, feature = "testing"))]
    pub core: Core<Junction>,
    #[cfg(not(any(test, feature = "testing")))]
    core: Core<Junction>,
    ports: Ports,
    #[cfg(any(test, feature = "testing"))]
    pub i18n: Rc<I18n>,
    #[cfg(not(any(test, feature = "testing")))]
    i18n: Rc<I18n>,
    keeper: Option<Rc<Keeper>>,
    /// The place of the city the junction is in; none for a junction of no city (a sandbox).
    home: Option<Rc<dyn JunctionHome>>,
    /// The key of each arm's city street, by its edge, read once from `home`.
    street_keys: std::collections::BTreeMap<u32, String>,
    goal: cityloom_util_design::goals::GoalChoice,
    /// What is known of the buses of the junction, for its claims (`vm::claims`).
    transit: Rc<dyn PlaceTransit>,
    /// What the timetable says of the junction, once the page has it (`set_transit`), and the count that says it came.
    timetable: std::cell::RefCell<Option<Rc<dyn transit_list::JunctionTransitSource>>>,
    timetable_set: ArcRwSignal<u32>,
    /// Whether the details show the signal plan, a level of its own under the junction's (nothing chosen).
    #[cfg(any(test, feature = "testing"))]
    pub plan: ArcRwSignal<bool>,
    /// Whether the details show the signal plan, a level of its own under the junction's (nothing chosen).
    #[cfg(not(any(test, feature = "testing")))]
    plan: ArcRwSignal<bool>,
    /// Whether the Checks tab shows its passing checks.
    passes: cityloom_util_view::check_fold::PassFold,
    /// The junction's scenarios and which design is shown (the baseline when the page opens).
    scenarios: ScenarioState,
    /// Whether the junction keeps scenarios: it is a junction of the city with a key of its own.
    offers_scenarios: bool,
    /// The design shown as last opened or kept (as `StreetVm`'s): a write of the same design changes nothing.
    kept_design: std::cell::RefCell<State>,
    /// The junction as imported, worked out once when the page opened: the Before its claims are made against. None for
    /// a junction that is not of the city, which offers no claim.
    #[cfg(any(test, feature = "testing"))]
    pub today: Option<Rc<JView>>,
    /// The junction as imported, worked out once when the page opened: the Before its claims are made against. None for
    /// a junction that is not of the city, which offers no claim.
    #[cfg(not(any(test, feature = "testing")))]
    today: Option<Rc<JView>>,
    /// The headline claims chosen for the design shown, as the city keeps them (`cityloom_util_design::claims_page`).
    claims: cityloom_util_design::claims_page::ClaimsState,
    me: std::rc::Weak<JunctionVm>,
}

/// A conflict of the signal plan: its phase's place, the phase's street, and what meets.
type Meeting = (usize, u32, crate::junction::model::signal::Conflict);

/// What an edit's announcement compares with afterwards, taken before it: what met in the plan and the calls' findings.
struct Before {
    meetings: Vec<Meeting>,
    /// What each finding of the calls and of the actuation was about (`calls::Finding::about`,
    /// `actuation::Finding::about`), not its words: a renamed street is no new finding.
    findings: Vec<(u8, u32, u32)>,
    /// The crossings kept on call while the signal was suspended.
    kept: usize,
    /// The crossings taken off call as the junction opened (until its first edit): a sync says only more of them.
    dropped: usize,
}

/// Whether an edit says which phases it took off their ready-made pattern.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PatternNote {
    Report,
    Skip,
}

impl JunctionVm {
    /// A junction to edit, saying what it says in the language of `i18n`. Given its `home` in the city, what is made
    /// is written back to it; otherwise it is a sandbox. It knows nothing of the junction's buses (`with_transit`).
    pub fn new(ports: Ports, i18n: Rc<I18n>, junction: Junction, home: Option<Rc<dyn JunctionHome>>) -> Rc<JunctionVm> {
        JunctionVm::with_transit(ports, i18n, junction, home, Rc::new(NoTransit))
    }

    /// `new`, with where the junction's claims learn of its buses.
    pub fn with_transit(ports: Ports, i18n: Rc<I18n>, junction: Junction, home: Option<Rc<dyn JunctionHome>>, transit: Rc<dyn PlaceTransit>) -> Rc<JunctionVm> {
        let today = home.as_ref().and_then(|h| h.junction_editor_today()).map(|j| Rc::new(j.view()));
        let edges: Vec<u32> = junction.current().arms.iter().map(|a| a.edge).collect();
        let street_keys = home.as_ref().map(|h| h.street_keys(&edges)).unwrap_or_default();
        let vm = Rc::new_cyclic(|me: &std::rc::Weak<JunctionVm>| {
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
            let goal = cityloom_util_design::goals::GoalChoice::new(ports.storage.clone());
            let offers_scenarios = home.as_ref().is_some_and(|h| h.record().is_some());
            let scenarios = ScenarioState::default();
            if let Some(h) = &home {
                scenarios.list(h.scenarios());
            }
            JunctionVm {
                kept_design: std::cell::RefCell::new(junction.snapshot()),
                core: Core::new(junction),
                ports,
                i18n,
                keeper,
                home,
                street_keys,
                goal,
                transit,
                timetable: Default::default(),
                timetable_set: ArcRwSignal::new(0),
                plan: ArcRwSignal::new(false),
                passes: Default::default(),
                scenarios,
                offers_scenarios,
                today,
                claims: Default::default(),
                me: me.clone(),
            }
        });
        vm.reload_claims(None);
        vm
    }

    // ---- what the views read ----

    /// The planning goal chosen (#72): it marks checks and lists measures, and changes nothing in the junction.
    pub fn goal(&self) -> &cityloom_util_design::goals::GoalChoice {
        &self.goal
    }

    /// Whether the Checks tab shows its passing checks (folded at first, not remembered).
    pub fn passes(&self) -> &cityloom_util_view::check_fold::PassFold {
        &self.passes
    }

    /// The words of the page, in its language.
    pub fn i18n(&self) -> &Rc<I18n> {
        &self.i18n
    }

    /// The project the junction is edited in; none outside a project.
    pub fn project(&self) -> Option<String> {
        self.ports.storage.project()
    }

    /// `href` to another page of the junction's project (`cityloom_util_ports_model::project_id::link_for`): read-only where this one is.
    pub fn link(&self, href: &str) -> String {
        cityloom_util_ports_model::project_id::link_for(href, &*self.ports.storage)
    }

    /// Whether the junction is shown read-only (`Storage::read_only`): every edit is refused and said, and nothing is
    /// kept; choosing and looking go on. The page offers no edit then.
    pub fn read_only(&self) -> bool {
        self.ports.storage.read_only()
    }

    /// Says so, and is true, when the junction is shown read-only: the command that asks makes no edit.
    fn refuse_read_only(&self) -> bool {
        let read_only = self.read_only();
        if read_only {
            self.ports.announcer.say(&self.i18n.tr_now("read-only-refused", &Args::new()));
        }
        read_only
    }

    /// The view, which a view that reads it draws again when the junction changes.
    pub fn view(&self) -> Rc<JView> {
        self.core.view()
    }

    /// The same, for a command: nothing is watched.
    pub fn view_now(&self) -> Rc<JView> {
        self.core.view_now()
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

    pub fn read<R>(&self, f: impl FnOnce(&Junction) -> R) -> R {
        self.core.read(f)
    }

    // ---- what the views do ----

    pub fn set_units(&self, units: Units) {
        self.core.set_units(units);
    }

    /// Changes the junction, tells whatever watches it, and sees that it is kept. Shown read-only, whatever `f` did to
    /// the junction's history is put back (what is chosen stays), the refusal is said, `R::default()` (false, none) is
    /// returned and nothing is kept: the commands refuse first, and this holds for any change that reaches the junction
    /// some other way.
    pub fn edit<R: Default>(&self, f: impl FnOnce(&mut Junction) -> R) -> R {
        if self.read_only() {
            let (r, put_back) = self.core.edit(|j| {
                let kept = j.clone();
                let r = f(j);
                let put_back = !j.same_history(&kept);
                if put_back {
                    *j = kept;
                }
                (r, put_back)
            });
            if put_back {
                self.refuse_read_only();
                return R::default();
            }
            return r;
        }
        let r = self.core.edit(f);
        if let Some(k) = &self.keeper {
            k.touch();
            self.watch_claims();
        }
        r
    }

    /// An edit the person made: it is announced by what it was, and a refusal by
    /// its reason. A phase it takes off its ready-made pattern is said too. Shown read-only, it is refused and said.
    pub fn apply<R: Into<bool> + Copy + Default>(&self, f: impl FnOnce(&mut Junction) -> R) -> R {
        self.apply_with(f, PatternNote::Report)
    }

    /// `apply` for a choice of pattern, which says nothing of the phases' patterns: changing one is what it is for.
    fn apply_choosing_pattern<R: Into<bool> + Copy + Default>(&self, f: impl FnOnce(&mut Junction) -> R) -> R {
        self.apply_with(f, PatternNote::Skip)
    }

    fn apply_with<R: Into<bool> + Copy + Default>(&self, f: impl FnOnce(&mut Junction) -> R, note: PatternNote) -> R {
        if self.refuse_read_only() {
            return R::default();
        }
        let before = (note == PatternNote::Report).then(|| self.pattern_state()).flatten();
        let meeting = self.before();
        let r = self.edit(f);
        if r.into() {
            let lost = self.lost_since(before);
            self.say_edit_with(&lost, &meeting);
        } else {
            self.say_refusal();
        }
        r
    }

    /// The state and region, to compare patterns against later; None when the junction has no plan of the person's own
    /// (nothing there can be lost).
    fn pattern_state(&self) -> Option<(State, usize)> {
        self.read(|j| j.current().signal_plan.is_some().then(|| (j.current().clone(), j.region)))
    }

    /// The phases (from 0) that were on a ready-made pattern in `before` and are on none now.
    fn lost_since(&self, before: Option<(State, usize)>) -> Vec<usize> {
        let Some((state, region)) = before else { return Vec::new() };
        self.read(|j| crate::junction::model::signal::patterns_lost_across(&state, region, j.current(), j.region))
    }

    /// The person chooses a turbo layout (`None`: the single lane). Choosing the one already chosen changes nothing, so it
    /// is neither refused nor announced and leaves no history.
    /// Whether the layout is the one chosen afterwards (it is not when the choice was refused).
    pub fn choose_turbo(&self, layout: Option<usize>) -> bool {
        let chosen = || self.read(|j| j.current().turbo.as_ref().map(|t| t.layout));
        if chosen() != layout {
            self.apply(|j| j.set_turbo(layout));
        }
        chosen() == layout
    }

    /// The person gives phase `index` a ready-made pattern. Choosing the pattern it is already changes nothing, so it
    /// is neither refused nor announced and leaves no history. Whether the phase is that pattern afterwards.
    pub fn choose_pattern(&self, index: usize, pattern: crate::junction::model::signal::Pattern) -> bool {
        let chosen = || {
            self.read(|j| {
                let phase = crate::junction::model::signal::plan(j.current(), j.region).and_then(|p| p.phases.get(index).cloned());
                phase.is_some_and(|ph| crate::junction::model::signal::pattern_of(j.current(), j.region, &ph) == pattern)
            })
        };
        if !chosen() {
            self.apply_choosing_pattern(|j| j.set_phase_pattern(index, pattern));
        }
        chosen()
    }

    /// The person switches the crossing of street `uid` in phase `index`: on if it is off there, else off. Announced by what
    /// was done, with a sentence when that takes the phase off its ready-made pattern; a refusal is said with its reason.
    pub fn toggle_phase_walk(&self, index: usize, uid: u32) -> bool {
        self.toggle_phase_movement(index, uid, false)
    }

    /// `toggle_phase_walk` for the bike movements of street `uid`.
    pub fn toggle_phase_ride(&self, index: usize, uid: u32) -> bool {
        self.toggle_phase_movement(index, uid, true)
    }

    fn toggle_phase_movement(&self, index: usize, uid: u32, ride: bool) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        // The pattern of the phase, as the suggestion or the person's plan has it.
        let pattern = || {
            self.read(|j| {
                let phase = signal::plan(j.current(), j.region).and_then(|p| p.phases.get(index).cloned());
                phase.map(|ph| (signal::pattern_of(j.current(), j.region, &ph), if ride { ph.rides.contains(&uid) } else { ph.walks.contains(&uid) }))
            })
        };
        let Some((before, on)) = pattern() else {
            self.edit(|j| if ride { j.set_phase_ride(index, uid, true) } else { j.set_phase_walk(index, uid, true) });
            self.say_refusal();
            return false;
        };
        let meeting = self.before();
        let done = self.edit(|j| if ride { j.set_phase_ride(index, uid, !on) } else { j.set_phase_walk(index, uid, !on) });
        if done {
            let lost: Vec<usize> = match pattern() {
                Some((after, _)) if before != signal::Pattern::Custom && after == signal::Pattern::Custom => vec![index],
                _ => Vec::new(),
            };
            self.say_edit_with(&lost, &meeting);
        } else {
            self.say_refusal();
        }
        done
    }

    /// The person puts the crossing of street `uid` on call (`on`), or back on recall. Announced by what was done and
    /// how the plan then serves the crossing's calls; a refusal is said with its reason (no phase walks it, say).
    pub fn set_on_call(&self, uid: u32, on: bool) -> bool {
        self.call_edit(uid, |j| j.set_on_call(uid, on))
    }

    /// The person sets how many times an hour the crossing of street `uid`, on call, is called. Announced as
    /// `set_on_call` is.
    pub fn set_call_rate(&self, uid: u32, rate: i32) -> bool {
        self.call_edit(uid, |j| j.set_call_rate(uid, rate))
    }

    /// The person gives the crossing of street `uid`, on call, its detection: a push button or passive kerbside detection
    /// (CLM-17). Announced as `set_on_call` is, the cancelled calls and skipped walks with the totals; the detection it
    /// has already is said not at all.
    pub fn set_detection(&self, uid: u32, detection: crate::junction::model::calls::Detection) -> bool {
        self.call_edit(uid, |j| j.set_detection(uid, detection))
    }

    /// The person makes street `uid`'s phase actuated (`on`, CLM-12) or puts it back on recall. Announced by what was
    /// done and how its phase and its vehicles fared over the hour; a refusal is said with its reason (no phase of its
    /// own, say).
    pub fn set_actuated(&self, uid: u32, on: bool) -> bool {
        self.policy_edit(|j| j.set_actuated(uid, on), |v, i18n| text::actuation_text(v, i18n, uid))
    }

    /// The person sets one setting of actuated street `uid`: its minimum green, gap, maximum green or vehicles an hour.
    /// Announced as `set_actuated` is; the value it has already is said not at all.
    pub fn set_actuation(&self, uid: u32, field: crate::junction::model::actuation::Field, value: i32) -> bool {
        self.policy_edit(|j| j.set_actuation(uid, field, value), |v, i18n| text::actuation_text(v, i18n, uid))
    }

    /// The person puts street `uid`'s bike movement on detection (`on`, CLM-13) or back on recall. Announced by what was
    /// done and how its cyclists' calls fared over the hour; a refusal is said with its reason (no phase runs it, say).
    pub fn set_bike_detection(&self, uid: u32, on: bool) -> bool {
        self.policy_edit(|j| j.set_bike_detection(uid, on), |v, i18n| text::bikes_text(v, i18n, uid))
    }

    /// The person sets how many cyclists an hour street `uid`'s bike movement on detection is given. Announced as
    /// `set_bike_detection` is; the rate it has already is said not at all.
    pub fn set_cyclists(&self, uid: u32, rate: i32) -> bool {
        self.policy_edit(|j| j.set_cyclists(uid, rate), |v, i18n| text::bikes_text(v, i18n, uid))
    }

    /// The person gives street `uid`'s buses transit priority (`Some` mode, CLM-14) or takes it off (`None`). Announced
    /// by what was done and how its buses fared over the hour; a refusal is said with its reason (no transit, say). The
    /// mode it has already is said not at all.
    pub fn set_transit_priority(&self, uid: u32, mode: Option<crate::junction::model::transit::Mode>) -> bool {
        let initial = untrack(|| self.timetable_buses(uid)).map_or(crate::junction::model::transit::DEFAULT_BUSES_PER_HOUR, |(rate, _)| rate);
        self.policy_edit(|j| j.set_transit_priority_at(uid, mode, initial), |v, i18n| text::transit_text(v, i18n, uid))
    }

    /// The person takes the timetable's figure as street `uid`'s buses an hour: `set_buses` with it. False with no figure.
    pub fn use_timetable_buses(&self, uid: u32) -> bool {
        let Some((rate, _)) = untrack(|| self.timetable_buses(uid)) else { return false };
        self.set_buses(uid, rate as i32)
    }

    /// The person sets how many buses an hour come on street `uid`'s approach, given priority. Announced as
    /// `set_transit_priority` is; the rate it has already is said not at all.
    pub fn set_buses(&self, uid: u32, rate: i32) -> bool {
        self.policy_edit(|j| j.set_buses(uid, rate), |v, i18n| text::transit_text(v, i18n, uid))
    }

    /// The person turns street `uid`'s emergency vehicle pre-emption on or off (CLM-15). Announced by what was done and
    /// how its emergency calls fared over the hour; a refusal is said with its reason (no phase of its own, say). The
    /// setting it has already is said not at all.
    pub fn set_preemption(&self, uid: u32, on: bool) -> bool {
        self.policy_edit(|j| j.set_preemption(uid, on), |v, i18n| text::preempt_text(v, i18n, uid))
    }

    /// The person sets how many emergency calls an hour come on street `uid`'s approach, with pre-emption on. Announced
    /// as `set_preemption` is; the rate it has already is said not at all.
    pub fn set_emergency_calls(&self, uid: u32, rate: i32) -> bool {
        self.policy_edit(|j| j.set_emergency_calls(uid, rate), |v, i18n| text::preempt_text(v, i18n, uid))
    }

    /// An edit of a crossing's calls: announced as `policy_edit` says, with the crossing's calls added up.
    fn call_edit(&self, uid: u32, f: impl FnOnce(&mut Junction) -> bool) -> bool {
        self.policy_edit(f, |v, i18n| text::calls_text(v, i18n, uid))
    }

    /// An edit of what the signal responds to (a crossing's calls, a street's actuation, a bike movement's detection, a
    /// street's transit priority or pre-emption): the edit's text, then what it did over the hour (`results`) and any finding that
    /// arose, or the refusal. It changes no phase of the plan, so nothing about the plan's conflicts or patterns is said.
    /// A setting it had already is said not at all: the model takes it (returns true) without adding a revision (as
    /// `set_call_rate`, `set_detection`, `set_actuation`, `set_cyclists`, `set_transit_priority`, `set_buses`,
    /// `set_preemption` and `set_emergency_calls` do),
    /// and only an edit that added one is announced, or the last revision, some earlier edit, would be read out.
    fn policy_edit(&self, f: impl FnOnce(&mut Junction) -> bool, results: impl FnOnce(&JView, &I18n) -> Option<String>) -> bool {
        // Shown read-only, refused first, as every edit command is: the read-only sentence and nothing else is said.
        if self.refuse_read_only() {
            return false;
        }
        // Only the findings are compared: a crossing's calls move no phase, so nothing about meetings can change.
        let (findings, edits) = (self.findings(), self.read(|j| j.revisions().count()));
        let done = self.edit(f);
        // A rate it had already is no edit: nothing was done, so nothing is said (the last edit is some other one).
        if done && self.read(|j| j.revisions().count()) != edits {
            let v = self.view_now();
            let edit = text::edit_text(&v, &self.i18n, self.units_now());
            self.say_parts(edit.into_iter().chain(results(&v, &self.i18n)).chain(self.findings_note(&findings)));
        } else if !done {
            self.say_refusal();
        }
        done
    }

    /// The person shows time-of-day plan `id` (CLM-16): the signal plan, its summary of the hour and its checks, and
    /// every timing and response setting are then that plan's, and its edits change it alone. Not an edit, so a page
    /// shown read-only may too. Said, unless it was shown already; false for a plan the junction does not have.
    pub fn view_plan(&self, id: u32) -> bool {
        if self.read(|j| j.viewing()) == id {
            return true;
        }
        if !self.edit(|j| j.view_plan(id)) {
            return false;
        }
        if let Some(said) = self.plan_shown_text() {
            self.ports.announcer.say(&said);
        }
        true
    }

    /// "Showing plan “Night”: ...": the plan shown, in words.
    fn plan_shown_text(&self) -> Option<String> {
        let v = self.view_now();
        let plans = v.plans.as_ref()?;
        let plan = plans.plans.iter().find(|p| p.id == plans.viewing)?;
        Some(self.i18n.tr_now("jn-plans-shown-said", &Args::new().str("plan", say_now(&self.i18n, self.units_now(), &plan.name))))
    }

    /// The person adds a time-of-day plan named `name`, a copy of the default's settings, and it is shown at once, ready
    /// to be set: announced as an edit, then as the plan shown. A refusal (a name taken, say) is said with its reason.
    pub fn add_plan(&self, name: &str) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let done = self.edit(|j| {
            j.add_plan(name) && {
                let id = j.current().plans.last().map_or(crate::junction::model::plans::DEFAULT_PLAN, |p| p.id);
                j.view_plan(id)
            }
        });
        if done {
            let edit = text::edit_text(&self.view_now(), &self.i18n, self.units_now());
            self.say_parts(edit.into_iter().chain(self.plan_shown_text()));
        } else {
            self.say_refusal();
        }
        done
    }

    /// A selection the person made, announced by what is selected.
    pub fn select(&self, target: Target) {
        self.plan.set(false);
        self.edit(|j| j.select(target));
        self.say_selection();
    }

    /// Shows the signal plan as the details' level: nothing is chosen, and the plan is the junction's.
    pub fn show_plan(&self) {
        self.edit(|j| j.select(Target::None));
        self.plan.set(true);
    }

    /// Whether the details show the signal plan: asked for, nothing chosen since, and a signal to plan.
    pub fn plan_shown(&self) -> bool {
        let v = self.view();
        self.plan.get() && v.selected.kind.is_none() && v.signal.is_some()
    }

    /// Moves the selection to the next thing round the junction, and says what. Like any choice, it leaves the
    /// signal plan.
    pub fn select_relative(&self, dir: i32) {
        self.plan.set(false);
        self.edit(|j| j.select_relative(dir));
        self.say_selection();
    }

    pub fn undo(&self) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let meeting = self.before();
        let done = self.edit(|j| j.undo());
        if done {
            self.say_with_meetings(self.i18n.tr_now("jn-undone", &Args::new()), &meeting);
        }
        done
    }

    pub fn redo(&self) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let meeting = self.before();
        let done = self.edit(|j| j.redo());
        if done {
            self.say_edit_with(&[], &meeting);
        }
        done
    }

    pub fn reset(&self) -> bool {
        if self.refuse_read_only() {
            return false;
        }
        let meeting = self.before();
        let done = self.edit(|j| j.reset());
        if done {
            self.say_with_meetings(self.i18n.tr_now("jn-started-over", &Args::new()), &meeting);
        }
        done
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn load_sample(&self, sample: usize) {
        if self.refuse_read_only() {
            return;
        }
        self.edit(|j| j.load_sample(sample));
        self.ports.announcer.say(&text::sample_text(&self.view_now(), &self.i18n));
    }

    /// As `StreetVm::watch_sync`.
    pub fn watch_sync(self: &Rc<Self>) {
        crate::sync::hub::watch(self, Self::flush, Self::on_synced);
    }

    /// A sync changed junctions or streets: the junction is drawn from both, so it is read again, and shown if it
    /// differs (the selection stays if it is still there).
    fn on_synced(&self, changes: &[Change]) {
        let Some(home) = &self.home else { return };
        if !changes.iter().any(|c| matches!(c.id.kind, Kind::Junction | Kind::Street)) {
            return;
        }
        let own = home.record();
        let of_its_own = changes.iter().rfind(|c| Some(&c.id) == own.as_ref()).map(|c| &c.origin);
        self.show_kept(Some(of_its_own.unwrap_or(&Origin::Remote)));
    }

    /// Another tab of this browser wrote designs of the project (heard by `lib.rs`): as a sync's change.
    pub fn changed_elsewhere(&self) {
        self.show_kept(None);
    }

    /// What is said of a change made elsewhere: by a sync, or another tab (None).
    fn elsewhere_said(&self, news: Option<&Origin>) -> String {
        let told = |news: News| text::scenario_text(&news.said(), &self.i18n, self.units_now());
        match news {
            None => told(News::Updated),
            Some(Origin::Remote | Origin::OtherReplaced) => self.i18n.tr_now("sync-updated", &Args::new()),
            Some(Origin::Replaced) => self.i18n.tr_now("sync-replaced", &Args::new()),
            Some(Origin::OursKept(name)) => told(News::OursKept(name.clone())),
            Some(Origin::OtherKept(name)) => told(News::OtherKept(name.clone())),
        }
    }

    /// As `StreetVm::show_kept`.
    fn show_kept(&self, news: Option<&Origin>) {
        if self.home.as_ref().is_none_or(|home| home.node().is_none()) {
            return;
        }
        // before the flush, which writes to the scenario shown
        scenario_actions::follow(self);
        self.scenarios.take_kept();
        let waits = !crate::junction::model::same_design(&self.kept_design.borrow(), &self.core.read(|j| j.snapshot()));
        // As the street's: a later edit still waiting in the keeper is written first and wins.
        self.flush();
        // An edit written over what the news is of stands, whichever version did before it.
        let over = match news {
            Some(Origin::OursKept(names) | Origin::OtherKept(names)) if waits => {
                let mut names = names.clone();
                names.extend(self.scenarios.take_kept().filter(|name| !names.contains(name)));
                Some(names)
            }
            _ => None,
        };
        let said = || match &over {
            Some(names) => text::scenario_text(&News::Kept(names.clone()).said(), &self.i18n, self.units_now()),
            None => self.elsewhere_said(news),
        };
        // the choice of claims travels with the record, and may have changed alone
        self.reload_claims(self.scenarios.active_now());
        // The scenario shown, as the city now keeps it; the baseline where it is gone (deleted elsewhere).
        let shown = self.scenarios.active_now();
        let Some(mut fresh) = self.open_design(shown) else {
            if shown.is_some() {
                // the scenario shown was deleted elsewhere: the baseline, said as that rather than as an update
                scenario_actions::gone(self, false);
            }
            return;
        };
        if self.core.read(|j| j.drawn_as(&fresh)) {
            // The state as drawn, the arms' street sections too (a snapshot leaves them out: they are the streets').
            if matches!(news, Some(Origin::OursKept(_) | Origin::OtherKept(_))) {
                self.ports.announcer.say(&said());
            }
            return;
        }
        fresh.select(self.core.read(|j| j.selected));
        // The plan shown stays shown where the junction still has it.
        fresh.view_plan(self.core.read(|j| j.viewing()));
        let before = self.before();
        *self.kept_design.borrow_mut() = fresh.snapshot();
        self.core.edit(|j| *j = fresh);
        // The change's sentence, then what it did to the calls, as an edit's announcement says it: crossings it took off
        // call (the junction is not a signal), a finding that arose, crossings kept on call as the signal is suspended.
        let synced = said();
        // Until its first edit the record still holds the calls, so each sync opens the junction without them again:
        // said only when this one took more off than were off before it.
        let dropped = self.view_now().calls_dropped;
        let dropped = (dropped > before.dropped).then(|| self.i18n.tr_now("jn-calls-dropped", &Args::new().num("n", dropped as i64)));
        self.say_parts(std::iter::once(synced).chain(dropped).chain(self.findings_note(&before.findings)).chain(self.kept_note(&before)));
    }

    /// The junction's home where it keeps scenarios.
    fn scenario_home(&self) -> Option<&Rc<dyn JunctionHome>> {
        self.home.as_ref().filter(|_| self.offers_scenarios)
    }

    /// Design `id` (None: the baseline) as the city keeps it now, its history begun there (`Junction::begin_history`).
    /// What both a switch and a sync reload show.
    fn open_design(&self, id: Option<u32>) -> Option<Junction> {
        let mut fresh = self.home.as_ref()?.junction_editor(id)?;
        fresh.begin_history();
        Some(fresh)
    }

    /// The page is being left: what is waiting to be kept is kept now.
    pub fn flush(&self) {
        if let Some(k) = &self.keeper {
            k.flush();
        }
    }

    /// Writes the junction as it now is back to its place in the city.
    fn keep_now(&self) -> bool {
        let Some(home) = &self.home else { return true };
        if self.scenarios.active_now().is_some() {
            // another tab may have given the scenario shown another number, and its own to another
            scenario_actions::follow(self);
        }
        let state = self.core.read(|j| j.snapshot());
        // the same design, whatever step it is labelled as
        let changed = !crate::junction::model::same_design(&self.kept_design.borrow(), &state);
        let say = |said: &Said| text::scenario_text(said, &self.i18n, self.units_now());
        let base = self.kept_design.borrow().clone();
        let kept = home.keep_junction_over(&base, state.clone(), self.scenarios.active_now(), &say);
        if kept.is_ok() {
            *self.kept_design.borrow_mut() = state;
        }
        scenario_actions::kept(self, kept, changed)
    }

    /// The edit's text, then a sentence for the movements that now meet and did not before (`meeting`), then one for each
    /// phase (from 0) the edit took off its ready-made pattern.
    fn say_edit_with(&self, lost: &[usize], meeting: &Before) {
        if let Some(t) = text::edit_text(&self.view_now(), &self.i18n, self.units_now()) {
            self.say_parts(std::iter::once(t).chain(self.notes(meeting, lost)));
        }
    }

    /// Says `text`, then the sentence for the movements that meet now and did not before.
    fn say_with_meetings(&self, text: String, meeting: &Before) {
        self.say_parts(std::iter::once(text).chain(self.meeting_note(meeting)).chain(self.findings_note(&meeting.findings)).chain(self.kept_note(meeting)));
    }

    /// The sentences that follow an edit's text: the movements that now meet, the crossings on call it left unserved,
    /// then the phases off their pattern.
    fn notes(&self, meeting: &Before, lost: &[usize]) -> Vec<String> {
        self.meeting_note(meeting).into_iter().chain(self.findings_note(&meeting.findings)).chain(self.kept_note(meeting)).chain(self.lost_note(lost)).collect()
    }

    /// What an edit is compared against afterwards: the movements that met and the calls' findings before it.
    fn before(&self) -> Before {
        Before { meetings: self.meetings(), findings: self.findings(), kept: self.view_now().calls_kept, dropped: self.view_now().calls_dropped }
    }

    /// What the findings of the pedestrian calls, the actuation, the bicycle calls, the transit priority and the
    /// pre-emption are about now, each its kind and streets.
    fn findings(&self) -> Vec<(u8, u32, u32)> {
        let v = self.view_now();
        let Some(signal) = v.signal.as_ref() else { return Vec::new() };
        let calls = signal.calls.found.iter().map(|f| f.about()).map(|(k, a)| (k, a, 0));
        let bicycles = signal.bicycles.found.iter().map(|f| f.about());
        let preemption = signal.preemption.found.iter().map(|f| f.about()).map(|(k, a)| (k, a, 0));
        calls
            .chain(signal.actuation.found.iter().map(|f| f.about()))
            .chain(bicycles)
            .chain(signal.transit.found.iter().map(|f| f.about()))
            .chain(preemption)
            .collect()
    }

    /// The crossings that stay on call now that the signal is suspended, when it was not before: they show nowhere
    /// else. None otherwise.
    fn kept_note(&self, before: &Before) -> Option<String> {
        let n = self.view_now().calls_kept;
        (n > 0 && before.kept == 0).then(|| self.i18n.tr_now("jn-calls-kept", &Args::new().num("n", n as i64)))
    }

    /// The findings of the calls and of the actuation that arose since `before`, each its own sentence, as the plan shows
    /// them; one that was there already (the same kind at the same streets, `Finding::about`, whatever its words now) is
    /// not said again. Every announcement of a change says it: an edit of the calls, the actuation or the signal, an undo,
    /// a redo, a reset and a change of region. None when none arose.
    fn findings_note(&self, before: &[(u8, u32, u32)]) -> Option<String> {
        let v = self.view_now();
        let signal = v.signal.as_ref()?;
        let calls = signal.calls.found.iter().map(|f| f.about()).map(|(k, a)| (k, a, 0)).zip(&signal.calls.findings);
        let actuation = signal.actuation.found.iter().map(|f| f.about()).zip(&signal.actuation.findings);
        let bicycles = signal.bicycles.found.iter().map(|f| f.about()).zip(&signal.bicycles.findings);
        let transit = signal.transit.found.iter().map(|f| f.about()).zip(&signal.transit.findings);
        let preemption = signal.preemption.found.iter().map(|f| f.about()).map(|(k, a)| (k, a, 0)).zip(&signal.preemption.findings);
        let new: Vec<String> = calls
            .chain(actuation)
            .chain(bicycles)
            .chain(transit)
            .chain(preemption)
            .filter(|(f, _)| !before.contains(f))
            .map(|(_, said)| say_now(&self.i18n, self.units_now(), said))
            .collect();
        (!new.is_empty()).then(|| new.join(" "))
    }

    /// Announces the parts as one text.
    fn say_parts(&self, parts: impl Iterator<Item = String>) {
        self.ports.announcer.say(&parts.collect::<Vec<String>>().join(" "));
    }

    /// The movements that meet in the signal plan now, each with its phase's street.
    fn meetings(&self) -> Vec<Meeting> {
        self.read(|j| signal::meetings(j.current(), j.region))
    }

    /// One sentence for the conflicts that arose since `before`: the warning itself when there is one, a count and the
    /// phases (and the first of them) when there are several. None when none arose (one that was there already is not said again).
    fn meeting_note(&self, before: &Before) -> Option<String> {
        let v = self.view_now();
        let new: Vec<Meeting> = self.meetings().into_iter().filter(|(_, uid, c)| !before.meetings.iter().any(|(_, u, b)| u == uid && b == c)).collect();
        let (first, rest) = new.split_first()?;
        let first_said = say_now(&self.i18n, self.units_now(), &crate::junction::model::read_model::conflict_said(first.0, &first.2, &v.arms));
        if rest.is_empty() {
            return Some(self.i18n.tr_now("jn-conflict-heard", &Args::new().str("conflict", first_said)));
        }
        let mut phases: Vec<usize> = new.iter().map(|m| m.0).collect();
        phases.dedup();
        let list = self.number_list(&phases);
        let args = Args::new().num("count", new.len() as i64).num("phases", phases.len() as i64).str("list", list).str("first", first_said);
        Some(self.i18n.tr_now("jn-conflict-heard-many", &args))
    }

    /// "1", "1 and 2", "1, 2 and 3": the places (from 0) as phase numbers.
    fn number_list(&self, places: &[usize]) -> String {
        let numbers: Vec<String> = places.iter().map(|&i| (i + 1).to_string()).collect();
        let Some((last, rest)) = numbers.split_last() else { return String::new() };
        if rest.is_empty() {
            return last.clone();
        }
        let head =
            rest.iter().cloned().reduce(|head, tail| self.i18n.tr_now("jn-list-comma", &Args::new().str("head", head).str("tail", tail))).unwrap_or_default();
        self.i18n.tr_now("jn-ph-and", &Args::new().str("head", head).str("tail", last.clone()))
    }

    /// One sentence for the phases (from 0) that came off their ready-made pattern: "Phase 2 no longer follows ...", or
    /// "Phases 1, 2 and 3 no longer follow ..." for several. None when there are none.
    pub(super) fn lost_note(&self, lost: &[usize]) -> Option<String> {
        match lost {
            [] => None,
            [one] => Some(self.i18n.tr_now("jn-pattern-lost", &Args::new().str("n", (one + 1).to_string()))),
            _ => Some(self.i18n.tr_now("jn-pattern-lost-many", &Args::new().str("list", self.number_list(lost)))),
        }
    }

    fn say_refusal(&self) {
        let (why, arm) = self.core.read(|j| (j.refusal().unwrap_or(Refusal::DoesNotFit), j.refusal_arm().cloned()));
        let mut said = self.i18n.tr_now(why.key(), &Args::new());
        // A turbo refusal that is about one street (off square, or too narrow to widen) names it in a sentence of its own.
        let about_the_arm = match why {
            Refusal::TurboArmSkewed => Some("jn-refusal-turbo-skewed-arm"),
            Refusal::TurboEntryTooNarrow => Some("jn-refusal-turbo-entry-too-narrow-arm"),
            _ => None,
        };
        if let (Some(key), Some(arm)) = (about_the_arm, arm) {
            let arm = say_now(&self.i18n, self.units_now(), &arm);
            said = format!("{said} {}", self.i18n.tr_now(key, &Args::new().str("arm", arm)));
        }
        self.ports.announcer.say(&said);
    }

    fn say_selection(&self) {
        if let Some(t) = text::selection_text(&self.view_now(), &self.i18n, self.units_now()) {
            self.ports.announcer.say(&t);
        }
    }
}

impl crate::shell::Target for JunctionVm {
    /// The drive side is the design's: a page shown read-only cannot choose it.
    fn region_is_design(&self) -> bool {
        true
    }

    fn set_units(&self, units: Units) {
        JunctionVm::set_units(self, units);
    }
    fn project(&self) -> Option<String> {
        JunctionVm::project(self)
    }

    /// Shown read-only the junction keeps its own region (its drive side is the design): not taken and nothing said,
    /// so the region the shell gives on load, which may be the other side's, makes no edit and no refusal.
    fn apply_region(&self, region: usize) -> bool {
        if self.read_only() {
            return false;
        }
        let before = self.pattern_state();
        let meeting = self.before();
        let changed = self.edit(|j| j.set_region(region));
        if changed {
            let notes = self.notes(&meeting, &self.lost_since(before));
            if !notes.is_empty() {
                self.say_parts(notes.into_iter());
            }
        }
        changed
    }

    fn region_id(&self) -> String {
        self.view_now().region.to_string()
    }
}

impl ScenarioHost for JunctionVm {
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
        JunctionVm::read_only(self)
    }

    fn compare_href(&self) -> Option<String> {
        let node = self.scenario_home()?.node()?;
        let b = self.scenarios.active().map(|id| format!("&b={id}")).unwrap_or_default();
        Some(self.link(&format!("compare.html?junction={node}{b}")))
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

impl ScenarioPage for JunctionVm {
    fn store(&self) -> Option<&dyn ScenarioStore> {
        self.scenario_home().map(|h| h.as_ref() as &dyn ScenarioStore)
    }

    fn flush(&self) {
        JunctionVm::flush(self);
    }

    fn show_design(&self, id: Option<u32>, keep_choices: bool) -> bool {
        let Some(mut fresh) = self.open_design(id) else { return false };
        if keep_choices {
            // as a sync reload does: the part chosen stays chosen where the junction shown has it, and so does the plan shown
            fresh.select(self.core.read(|j| j.selected));
            fresh.view_plan(self.core.read(|j| j.viewing()));
        } else {
            // another design the person asked for starts as a page opens: nothing chosen, the junction's own level
            self.plan.set(false);
        }
        *self.kept_design.borrow_mut() = fresh.snapshot();
        self.core.edit(|j| *j = fresh);
        self.reload_claims(id);
        true
    }

    fn tell(&self, said: &Said) {
        self.ports.announcer.say(&text::scenario_text(said, &self.i18n, self.units_now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use cityloom_util_ports_model::ports::{RecordingAnnouncer, Storage, test_ports_with_time};

    struct Rig {
        vm: Rc<JunctionVm>,
        said: Rc<RecordingAnnouncer>,
    }

    fn rig(sample: usize) -> Rig {
        let (ports, said, ..) = test_ports_with_time();
        Rig {
            vm: JunctionVm::new(
                ports,
                cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En),
                Junction::new(sample),
                None,
            ),
            said,
        }
    }

    /// A home in memory: it holds the junctions given to it to keep, and nothing else.
    #[derive(Default)]
    struct FakeHome {
        kept: std::cell::RefCell<Vec<State>>,
        /// Whether it has a junction as imported, so claims to make.
        today: bool,
        /// How often the streets' keys were asked for.
        asked: std::cell::Cell<u32>,
    }

    impl ScenarioStore for FakeHome {
        fn scenarios(&self) -> Vec<(u32, String)> {
            Vec::new()
        }
        fn act(
            &self,
            _: cityloom_util_design_model::scenario_terms::Action,
        ) -> Result<Option<u32>, cityloom_util_design_model::scenario_terms::ScenarioFailure> {
            Err(cityloom_util_design_model::scenario_terms::ScenarioFailure::NotKept)
        }
    }

    impl JunctionHome for FakeHome {
        fn node(&self) -> Option<u32> {
            Some(1)
        }
        fn street_keys(&self, _: &[u32]) -> std::collections::BTreeMap<u32, String> {
            self.asked.set(self.asked.get() + 1);
            Default::default()
        }
        fn junction_editor(&self, _: Option<u32>) -> Option<Junction> {
            None
        }
        fn junction_editor_today(&self) -> Option<Junction> {
            self.today.then(|| Junction::new(0))
        }
        fn keep_junction(&self, state: State) -> bool {
            self.kept.borrow_mut().push(state);
            true
        }
        fn keep_junction_over(
            &self,
            _: &State,
            state: State,
            _: Option<u32>,
            _: cityloom_util_design_model::scenario_terms::Say,
        ) -> Result<cityloom_util_design_model::scenario_terms::Kept, cityloom_util_design_model::scenario_terms::ScenarioFailure> {
            self.kept.borrow_mut().push(state);
            Ok(cityloom_util_design_model::scenario_terms::Kept::Written)
        }
        fn claims(&self, _: Option<u32>) -> Option<cityloom_util_design_model::claims::Choice> {
            None
        }
        fn keep_claims(&self, _: Option<u32>, _: Option<cityloom_util_design_model::claims::Choice>) -> bool {
            false
        }
        fn record(&self) -> Option<crate::sync::model::Id> {
            None
        }
    }

    #[test]
    fn an_edit_is_kept_in_the_junction_s_home_and_a_read_only_page_keeps_none() {
        use cityloom_util_ports_model::scoped::ScopedStorage;
        for read_only in [false, true] {
            let (mut ports, _, root, _) = test_ports_with_time();
            if read_only {
                let storage: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root, "p1").only_to_read());
                ports.storage = storage;
            }
            let home = Rc::new(FakeHome::default());
            let vm = JunctionVm::new(
                ports,
                cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En),
                Junction::new(0),
                Some(home.clone()),
            );
            let uid = vm.read(|j| j.current().arms[0].uid);
            assert_eq!(vm.apply(|j| j.set_corner(uid, 7_000)), !read_only);
            vm.flush();
            let kept = if read_only { Vec::new() } else { vec![vm.read(|j| j.snapshot())] };
            assert_eq!(*home.kept.borrow(), kept, "read only: {read_only}");
        }
    }

    #[test]
    fn the_streets_keys_are_read_once_however_often_the_claims_are_made() {
        use cityloom_util_design::claims_page::ClaimsHost;
        use cityloom_util_design_model::place_facts::{FakeTransit, JunctionPlaceFacts, TransitCopy};
        let none_at_the_junction = TransitCopy { street: None, junction: Some(JunctionPlaceFacts::default()) };
        for facts in [None, Some(none_at_the_junction)] {
            let (ports, ..) = test_ports_with_time();
            let home = Rc::new(FakeHome { today: true, ..Default::default() });
            let i18n = cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En);
            let transit = Rc::new(FakeTransit::holding(facts));
            let vm = JunctionVm::with_transit(ports, i18n, Junction::new(0), Some(home.clone()), transit);
            let uid = vm.read(|j| j.current().arms[0].uid);
            assert!(vm.apply(|j| j.set_corner(uid, 7_000)), "a design that has claims");
            for _ in 0..5 {
                vm.shown();
            }
            assert_eq!(home.asked.get(), 1);
        }
    }

    #[test]
    fn a_refusal_for_an_arm_off_square_names_the_arm_in_a_second_sentence() {
        use crate::junction::model::ROUNDABOUT;
        let r = rig(0);
        assert!(r.vm.apply(|j| j.set_control(ROUNDABOUT)));
        assert!(r.vm.apply(|j| j.set_turbo(Some(0))));
        r.said.take();
        let east = arm(&r.vm, 90);
        assert!(!r.vm.apply(|j| j.set_bearing(east, 115)));
        let said = r.said.take();
        assert_eq!(said.len(), 1);
        assert!(said[0].starts_with("A street would be more than 20° off the square a turbo roundabout needs. Sample Street 1 ("), "{said:?}");
        assert!(said[0].ends_with(") is the one that would be off."), "{said:?}");
    }

    #[test]
    fn a_refusal_for_an_entry_too_narrow_to_widen_names_the_street_in_a_second_sentence() {
        use crate::junction::model::ROUNDABOUT;
        let r = rig(0);
        assert!(r.vm.apply(|j| j.set_control(ROUNDABOUT)));
        r.said.take();
        assert!(!r.vm.apply(|j| j.set_turbo(Some(4))), "a rotor wants three entry lanes on Sample Street 1, which has not the room");
        let said = r.said.take();
        assert_eq!(said.len(), 1);
        assert!(said[0].starts_with("This street is too narrow to widen for the entry lanes this layout needs. Sample Street 1 ("), "{said:?}");
        assert!(said[0].ends_with(") is the one that is too narrow."), "{said:?}");
    }

    #[test]
    fn choosing_the_turbo_layout_already_chosen_changes_nothing_and_says_nothing() {
        use crate::junction::model::ROUNDABOUT;
        let r = rig(0);
        assert!(r.vm.apply(|j| j.set_control(ROUNDABOUT)));
        r.said.take();
        r.vm.choose_turbo(Some(0));
        let (said, version) = (r.said.take(), r.vm.version().get_untracked());
        assert_eq!(said.len(), 1, "the real choice is announced: {said:?}");
        r.vm.choose_turbo(Some(0));
        assert!(r.said.take().is_empty(), "no refusal and no edit is announced");
        assert_eq!(r.vm.version().get_untracked(), version, "nothing changed");
        assert!(r.vm.undo() && r.vm.read(|j| j.current().turbo.is_none()), "one undo takes the real choice back, so the repeat added no entry");
        r.said.take();
        r.vm.choose_turbo(None);
        assert!(r.said.take().is_empty(), "the single lane, chosen again, is the same");
    }

    fn arm(vm: &JunctionVm, bearing: i32) -> u32 {
        vm.read(|j| j.current().arms.iter().find(|a| a.bearing == bearing).unwrap().uid)
    }

    #[test]
    fn an_edit_changes_the_view_and_the_version_and_a_view_is_built_once_per_edit() {
        let r = rig(0);
        let (a, version) = (r.vm.view_now(), r.vm.version());
        assert!(Rc::ptr_eq(&a, &r.vm.view_now()));
        assert_eq!(version.get_untracked(), 0);
        let n = arm(&r.vm, 0);
        assert!(r.vm.edit(|j| j.set_corner(n, 7_000)));
        assert_eq!(version.get_untracked(), 1);
        let b = r.vm.view_now();
        assert!(!Rc::ptr_eq(&a, &b));
        assert_eq!(b.arms.iter().find(|x| x.uid == n).unwrap().corner_mm, 7_000);
    }

    #[test]
    fn the_units_start_in_metres_and_changing_them_is_not_an_edit() {
        let r = rig(0);
        assert_eq!(r.vm.units_now(), Units::Metres);
        let a = r.vm.view_now();
        r.vm.set_units(Units::Feet);
        assert_eq!(r.vm.units_now(), Units::Feet);
        assert_eq!(r.vm.version().get_untracked(), 0);
        assert!(Rc::ptr_eq(&a, &r.vm.view_now()));
    }

    #[test]
    fn a_time_of_day_plan_is_added_shown_and_edited_alone_and_each_step_is_said_in_both_languages() {
        let r = rig(0);
        let e = arm_at(&r.vm, 90);
        assert!(r.vm.add_plan("Night"));
        let t = r.said.take();
        assert_eq!(t.len(), 1);
        assert!(t[0].starts_with("Add plan “Night”."), "{t:?}");
        assert!(t[0].ends_with("Showing plan “Night”: its timing and response settings are shown and edited."), "{t:?}");
        assert_eq!(r.vm.read(|j| j.viewing()), 1, "the new plan is shown, ready to be set");
        // An edit of the plan shown is said with the plan's name, and leaves the default as it was.
        assert!(r.vm.set_on_call(e, true));
        let t = r.said.take();
        assert!(t[0].starts_with("Crossing of Sample Street 1 (east) on call, in plan “Night”."), "{t:?}");
        assert!(t[0].contains("12 calls in the hour"), "the plan's own hour: {t:?}");
        assert!(r.vm.read(|j| j.arm(e).is_some_and(|a| a.calls.is_none())));
        // Showing the default says so; showing it again says nothing.
        assert!(r.vm.view_plan(0));
        assert_eq!(r.said.take(), ["Showing plan “Default plan”: its timing and response settings are shown and edited."]);
        assert!(r.vm.view_plan(0));
        assert!(r.said.take().is_empty());
        assert!(!r.vm.view_plan(7), "no such plan");
        // Refusals say why.
        assert!(!r.vm.add_plan("night"));
        assert_eq!(r.said.take(), ["Another plan already has that name."]);
        assert!(!r.vm.apply(|j| j.remove_plan(0)));
        assert_eq!(r.said.take(), ["The default plan cannot be removed: it runs whenever no other plan is scheduled."]);
        assert!(r.vm.apply(|j| j.add_period(crate::junction::model::plans::DayType::Weekday, 22 * 60, 1)));
        assert!(r.said.take()[0].starts_with("“Night” from 22:00 on weekdays."));
        let (ports, said, _, _) = test_ports_with_time();
        let fr = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::FrCa), Junction::new(0), None);
        assert!(fr.add_plan("Nuit"));
        let t = said.take();
        assert!(t[0].starts_with("Ajout du plan «\u{a0}Nuit\u{a0}»."), "{t:?}");
        assert!(t[0].ends_with("Plan «\u{a0}Nuit\u{a0}» affiché\u{a0}: son réglage et ses réglages de réponse sont affichés et modifiés."), "{t:?}");
        assert!(!fr.apply(|j| j.remove_plan(0)));
        assert_eq!(said.take(), ["Le plan par défaut ne peut pas être retiré\u{a0}: il s’applique chaque fois qu’aucun autre plan n’est prévu."]);
    }

    #[test]
    fn an_edit_is_announced_by_its_label_and_a_refusal_by_its_reason() {
        let r = rig(0);
        let n = arm(&r.vm, 0);
        assert!(r.vm.apply(|j| j.set_corner(n, 7_000)));
        assert_eq!(r.said.take(), vec!["Corner after Sample Avenue 2 (north): 7.0 m radius. 4 streets, traffic signal. Every check passes."]);
        assert!(!r.vm.apply(|j| j.set_corner(n, 99_000)));
        assert_eq!(r.said.take(), vec!["That change does not fit."]);
        assert_eq!(r.vm.version().get_untracked(), 2, "a refused edit still asks the views to look again");
    }

    #[test]
    fn a_crossing_put_on_call_is_announced_with_how_its_calls_are_served_and_a_refusal_says_why_in_both_languages() {
        let r = rig(0);
        let (n, e) = r.vm.read(|j| {
            let at = |b: i32| j.current().arms.iter().find(|a| a.bearing == b).unwrap().uid;
            (at(0), at(90))
        });
        assert!(r.vm.set_on_call(e, true));
        let t = r.said.take();
        assert_eq!(t.len(), 1);
        assert!(t[0].starts_with("Crossing of Sample Street 1 (east) on call."), "{t:?}");
        assert!(t[0].contains("Crossing of Sample Street 1 (east): 12 calls in the hour; served "), "{t:?}");
        assert!(r.vm.set_call_rate(e, 1));
        assert!(r.said.take()[0].contains(": 1 call in the hour;"));
        assert!(!r.vm.set_call_rate(e, 61));
        assert_eq!(r.said.take(), vec!["That many calls an hour is outside the placeholder bound shown."]);
        // A plan with no phase that walks the north street's crossing: on call is refused, and says why.
        let only_east = crate::junction::model::signal::SignalPlan {
            phases: vec![crate::junction::model::signal::StoredPhase {
                moves: vec![crate::junction::model::signal::Move { from: e, to: n }],
                walks: vec![],
                rides: vec![],
                arm: None,
            }],
        };
        r.vm.edit(|j| j.set_plan_for_test(only_east.clone()));
        assert!(!r.vm.set_on_call(n, true));
        assert_eq!(r.said.take(), vec!["No phase of the plan walks this crossing, so it cannot be on call: walk it in a phase first."]);
        // The east crossing, left on call with no walk, is a finding of the plan.
        let findings = r.vm.view_now().signal.as_ref().unwrap().calls.findings.clone();
        assert_eq!(findings.iter().map(|f| f.key).collect::<Vec<_>>(), vec!["jn-calls-finding-unwalked"]);

        let (ports, said, _, _) = test_ports_with_time();
        let fr = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::FrCa), Junction::new(0), None);
        assert!(fr.set_on_call(e, true));
        let t = said.take();
        assert!(t[0].starts_with("Passage de Sample Street 1 (est) sur appel."), "{t:?}");
        assert!(t[0].contains("12\u{a0}appels dans l’heure") || t[0].contains("12 appels dans l’heure"), "{t:?}");
        fr.edit(|j| j.set_plan_for_test(only_east));
        assert!(!fr.set_on_call(n, true));
        assert_eq!(said.take(), vec!["Aucune phase du plan n’ouvre ce passage, il ne peut donc pas être sur appel\u{a0}: ouvrez-le d’abord dans une phase."]);
    }

    #[test]
    fn a_crossing_given_passive_detection_is_announced_with_its_cancelled_calls_and_a_refusal_says_why_in_both_languages() {
        use crate::junction::model::calls::Detection;
        let r = rig(0);
        let (n, e) = r.vm.read(|j| {
            let at = |b: i32| j.current().arms.iter().find(|a| a.bearing == b).unwrap().uid;
            (at(0), at(90))
        });
        // On recall: refused, and says why.
        assert!(!r.vm.set_detection(e, Detection::Passive));
        assert_eq!(r.said.take(), vec!["Only a crossing on call detects pedestrians: put it on call first."]);
        assert!(r.vm.set_on_call(e, true));
        r.said.take();
        assert!(r.vm.set_detection(e, Detection::Passive));
        let t = r.said.take();
        assert_eq!(t.len(), 1);
        assert!(t[0].starts_with("Crossing of Sample Street 1 (east): passive detection."), "{t:?}");
        assert!(t[0].contains("Crossing of Sample Street 1 (east): 12 calls in the hour; served "), "{t:?}");
        let totals = r.vm.view_now().signal.as_ref().unwrap().calls.crossings.iter().find(|c| c.uid == e).unwrap().totals.unwrap();
        assert!(totals.cancelled > 0, "the sample hour has people who leave: {totals:?}");
        let passive = format!("Passive detection: {} calls cancelled, {} ", totals.cancelled, totals.walks_skipped);
        assert!(t[0].ends_with("skipped.") && t[0].contains(&passive), "{t:?}");
        // The detection it has: nothing is said, as for a rate it has.
        assert!(r.vm.set_detection(e, Detection::Passive));
        assert!(r.said.take().is_empty());
        assert!(r.vm.set_detection(e, Detection::PushButton));
        let t = r.said.take();
        assert!(t[0].starts_with("Crossing of Sample Street 1 (east): push button."), "{t:?}");
        assert!(!t[0].contains("Passive detection"), "a push button cancels nothing: {t:?}");
        // A plan with no phase that walks the north street's crossing: passive is refused, and says why.
        let only_east = crate::junction::model::signal::SignalPlan {
            phases: vec![crate::junction::model::signal::StoredPhase {
                moves: vec![crate::junction::model::signal::Move { from: e, to: n }],
                walks: vec![],
                rides: vec![],
                arm: None,
            }],
        };
        r.vm.edit(|j| j.set_plan_for_test(only_east.clone()));
        assert!(!r.vm.set_detection(e, Detection::Passive));
        assert_eq!(r.said.take(), vec!["No phase of the plan walks this crossing, so passive detection cannot serve it: walk it in a phase first."]);

        let (ports, said, _, _) = test_ports_with_time();
        let fr = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::FrCa), Junction::new(0), None);
        assert!(fr.set_on_call(e, true));
        said.take();
        assert!(fr.set_detection(e, Detection::Passive));
        let t = said.take();
        assert!(t[0].starts_with("Passage de Sample Street 1 (est)\u{a0}: détection passive."), "{t:?}");
        assert!(t[0].contains("Détection passive\u{a0}: "), "{t:?}");
        fr.edit(|j| j.set_plan_for_test(only_east));
        assert!(!fr.set_detection(e, Detection::Passive));
        assert_eq!(
            said.take(),
            vec!["Aucune phase du plan n’ouvre ce passage, la détection passive ne peut donc pas le servir\u{a0}: ouvrez-le d’abord dans une phase."]
        );
    }

    #[test]
    fn a_street_made_actuated_is_announced_with_how_its_phase_and_vehicles_fared_and_a_refusal_says_why_in_both_languages() {
        use crate::junction::model::actuation::Field;
        let r = rig(0);
        let (n, e) = r.vm.read(|j| {
            let at = |b: i32| j.current().arms.iter().find(|a| a.bearing == b).unwrap().uid;
            (at(0), at(90))
        });
        assert!(r.vm.set_actuated(n, true));
        let t = r.said.take();
        assert_eq!(t.len(), 1);
        assert!(t[0].starts_with("Sample Avenue 2 (north): actuated."), "{t:?}");
        assert!(t[0].contains("Sample Avenue 2 (north): 300 vehicles in the hour; served "), "{t:?}");
        assert!(t[0].contains(" Its green: given "), "{t:?}");
        assert!(r.vm.set_actuation(n, Field::Vehicles, 1));
        assert!(r.said.take()[0].contains(": 1 vehicle in the hour;"));
        assert!(r.vm.set_actuation(n, Field::Gap, 3), "the value it has: taken");
        assert!(r.said.take().is_empty(), "and nothing said");
        assert!(!r.vm.set_actuation(n, Field::MinGreen, 31));
        assert_eq!(r.said.take(), vec!["That value is outside the placeholder bound shown."]);
        assert!(r.vm.set_actuation(n, Field::MaxGreen, 20));
        r.said.take();
        assert!(!r.vm.set_actuation(n, Field::MinGreen, 25));
        assert_eq!(r.said.take(), vec!["The minimum green cannot be longer than the maximum green."]);
        // A maximum shorter than the walk across east's crossing in north's phase: a finding, said with the edit.
        assert!(r.vm.set_actuation(n, Field::MaxGreen, 10));
        let t = r.said.take();
        assert!(t[0].starts_with("Sample Avenue 2 (north): maximum green 10 s."), "{t:?}");
        assert!(t[0].contains("s of green, longer than the 10 s maximum green of Sample Avenue 2 (north)"), "{t:?}");
        // Said once: the next edit leaves it as it was.
        assert!(r.vm.set_actuation(n, Field::MinGreen, 8));
        assert!(!r.said.take()[0].contains("longer than the 10 s maximum green"));
        // A plan with no phase of east's own: actuated is refused, and says why.
        let only_north = crate::junction::model::signal::SignalPlan {
            phases: vec![crate::junction::model::signal::StoredPhase {
                moves: vec![crate::junction::model::signal::Move { from: n, to: e }],
                walks: vec![],
                rides: vec![],
                arm: None,
            }],
        };
        r.vm.edit(|j| j.set_plan_for_test(only_north.clone()));
        assert!(!r.vm.set_actuated(e, true));
        assert_eq!(r.said.take(), vec!["No phase of the plan is this street's own, so it cannot be actuated: give it a phase first."]);
        assert!(r.vm.set_actuated(n, false));
        assert!(r.said.take()[0].starts_with("Sample Avenue 2 (north) back on recall."));

        let (ports, said, _, _) = test_ports_with_time();
        let fr = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::FrCa), Junction::new(0), None);
        assert!(fr.set_actuated(n, true));
        let t = said.take();
        assert!(t[0].starts_with("Sample Avenue 2 (nord)\u{a0}: à la demande."), "{t:?}");
        assert!(t[0].contains("300\u{a0}véhicules dans l’heure") || t[0].contains("300 véhicules dans l’heure"), "{t:?}");
        assert!(t[0].contains("Son vert\u{a0}: donné "), "{t:?}");
        assert!(!fr.set_actuation(n, Field::MinGreen, 4));
        assert_eq!(said.take(), vec!["Cette valeur dépasse la borne provisoire indiquée."]);
        fr.edit(|j| j.set_plan_for_test(only_north));
        assert!(!fr.set_actuated(e, true));
        assert_eq!(
            said.take(),
            vec!["Aucune phase du plan n’est propre à cette rue, elle ne peut donc pas être à la demande\u{a0}: donnez-lui d’abord une phase."]
        );
    }

    /// A view-model over the four-way whose streets have bike lanes (`junction_biked`), in `locale`, what it says, and
    /// its north and east streets.
    fn biked_rig(locale: cityloom_util_text_model::i18n::Locale) -> (Rc<JunctionVm>, Rc<cityloom_util_ports_model::ports::RecordingAnnouncer>, u32, u32) {
        let (ports, said, _, _) = test_ports_with_time();
        let vm = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(locale), crate::junction::model::junction_biked(), None);
        let (n, e) = vm.read(|j| {
            let at = |b: i32| j.current().arms.iter().find(|a| a.bearing == b).unwrap().uid;
            (at(0), at(90))
        });
        (vm, said, n, e)
    }

    #[test]
    fn a_bike_movement_put_on_detection_is_announced_with_how_its_cyclists_fared_and_a_refusal_says_why_in_both_languages() {
        use cityloom_util_text_model::i18n::Locale;
        let (vm, said, n, e) = biked_rig(Locale::En);
        let name = vm.read(|j| cityloom_util_text_model::said::say_now(&vm.i18n, Units::Metres, &j.view().arms.iter().find(|a| a.uid == n).unwrap().label));
        assert!(vm.set_bike_detection(n, true));
        let t = said.take();
        assert_eq!(t.len(), 1);
        assert!(t[0].starts_with(&format!("Bikes from {name}: on detection.")), "{t:?}");
        assert!(t[0].contains(&format!("Bikes from {name}: 30 calls in the hour; served ")), "{t:?}");
        assert!(t[0].contains("; longest wait "), "{t:?}");
        assert!(vm.set_cyclists(n, 1));
        assert!(said.take()[0].contains(": 1 call in the hour;"));
        assert!(vm.set_cyclists(n, 1), "the rate it has: taken");
        assert!(said.take().is_empty(), "and nothing said");
        assert!(!vm.set_cyclists(n, 121));
        assert_eq!(said.take(), vec!["That many cyclists an hour is outside the placeholder bound shown."]);
        assert!(vm.set_cyclists(n, 0));
        assert!(said.take()[0].contains(": 0 calls in the hour; served 0, delayed 0, green extended 0 by 0 s in all, not served 0; no call was served."));
        assert!(!vm.set_bike_detection(n, true));
        assert_eq!(said.take(), vec!["The bike movement is set that way already."]);
        // A plan of one phase that runs north's bikes only: east's on detection is refused, and says why.
        let so = vm.read(|j| j.current().arms.iter().find(|a| a.bearing == 180).unwrap().uid);
        let only_north = crate::junction::model::signal::SignalPlan {
            phases: vec![crate::junction::model::signal::StoredPhase {
                moves: vec![crate::junction::model::signal::Move { from: n, to: so }],
                walks: vec![],
                rides: vec![n],
                arm: None,
            }],
        };
        vm.edit(|j| j.set_plan_for_test(only_north.clone()));
        assert!(!vm.set_bike_detection(e, true));
        assert_eq!(
            said.take(),
            vec!["No phase of the plan runs this street's bike movement, so it cannot be on detection: let its bikes go in a phase first."]
        );
        // Its bikes taken out of that phase: north's stay on detection, and the finding is said with the edit.
        assert!(vm.toggle_phase_ride(0, n));
        let t = said.take();
        assert!(t.iter().any(|s| s.contains(&format!("The bikes from {name} are on detection, but no phase runs them"))), "{t:?}");
        assert!(vm.set_bike_detection(n, false));
        assert!(said.take()[0].starts_with(&format!("Bikes from {name} back on recall.")));

        let (fr, said, n, e) = biked_rig(Locale::FrCa);
        assert!(fr.set_bike_detection(n, true));
        let t = said.take();
        assert!(t[0].contains(" : sur détection.") || t[0].contains("\u{a0}: sur détection."), "{t:?}");
        assert!(t[0].contains("30\u{a0}appels dans l’heure") || t[0].contains("30 appels dans l’heure"), "{t:?}");
        assert!(!fr.set_cyclists(n, -1));
        assert_eq!(said.take(), vec!["Ce nombre de cyclistes par heure dépasse la borne provisoire indiquée."]);
        fr.edit(|j| j.set_plan_for_test(only_north));
        assert!(!fr.set_bike_detection(e, true));
        assert_eq!(
            said.take(),
            vec![
                "Aucune phase du plan ne fait passer les vélos de cette rue, ils ne peuvent donc pas être sur détection\u{a0}: faites-les d’abord passer dans une phase."
            ]
        );
    }

    #[test]
    fn bikes_needing_more_than_an_actuated_phase_s_maximum_are_a_finding_said_with_the_edit_in_both_languages() {
        use crate::junction::model::actuation::Field;
        use cityloom_util_text_model::i18n::Locale;
        for (locale, words) in [
            (Locale::En, "need 11 s of green, longer than the 10 s maximum green of"),
            (Locale::FrCa, "demandent 11\u{a0}s de vert, plus que le vert maximal de 10\u{a0}s de"),
        ] {
            let (vm, said, n, _) = biked_rig(locale);
            // North actuated with a 10 s maximum; its bikes need 5 s + 6 s (21.4 m at 4 m/s) = 11 s.
            assert!(vm.set_actuated(n, true) && vm.set_actuation(n, Field::MaxGreen, 10));
            said.take();
            assert!(vm.set_bike_detection(n, true));
            let t = said.take();
            let plain = t[0].replace('\u{a0}', " ");
            assert!(plain.contains(&words.replace("\u{a0}", " ")), "{t:?}");
            // Said once: the next edit leaves it as it was.
            assert!(vm.set_cyclists(n, 12));
            assert!(!said.take()[0].replace('\u{a0}', " ").contains(&words.replace("\u{a0}", " ")));
        }
    }

    /// A view-model over the four-way of `junction_biked` with a bus lane on its north street, in `locale`, what it says,
    /// and its north and east streets.
    fn transit_rig(locale: cityloom_util_text_model::i18n::Locale) -> (Rc<JunctionVm>, Rc<cityloom_util_ports_model::ports::RecordingAnnouncer>, u32, u32) {
        let (vm, said, n, e) = biked_rig(locale);
        assert!(vm.edit(|j| j.set_bus_lane(n, true)));
        said.take();
        (vm, said, n, e)
    }

    #[test]
    fn a_street_s_transit_priority_is_announced_with_how_its_buses_fared_and_a_refusal_says_why_in_both_languages() {
        use crate::junction::model::transit::Mode;
        use cityloom_util_text_model::i18n::Locale;
        let (vm, said, n, e) = transit_rig(Locale::En);
        let name = vm.read(|j| cityloom_util_text_model::said::say_now(&vm.i18n, Units::Metres, &j.view().arms.iter().find(|a| a.uid == n).unwrap().label));
        assert!(vm.set_transit_priority(n, Some(Mode::EarlyGreen)));
        let t = said.take();
        assert_eq!(t.len(), 1);
        assert!(t[0].starts_with(&format!("Buses on {name}: early green.")), "{t:?}");
        assert!(t[0].contains(&format!("Buses on {name}: 12 buses in the hour; on arrival ")), "{t:?}");
        assert!(t[0].contains("; longest wait ") && t[0].contains(" s; delay moved to other approaches "), "{t:?}");
        assert!(vm.set_transit_priority(n, Some(Mode::EarlyGreen)), "the mode it has: taken");
        assert!(said.take().is_empty(), "and nothing said");
        assert!(vm.set_buses(n, 1));
        assert!(said.take()[0].contains(": 1 bus in the hour;"));
        assert!(!vm.set_buses(n, 61));
        assert_eq!(said.take(), vec!["That many buses an hour is outside the placeholder bound shown."]);
        assert!(vm.set_buses(n, 0));
        assert!(said.take()[0].contains(": 0 buses in the hour; on arrival 0, early green 0, extended 0, delayed 0, not served 0; no bus was served."));
        assert!(vm.set_transit_priority(n, Some(Mode::Both)));
        assert!(said.take()[0].starts_with(&format!("Buses on {name}: early green and green extension.")));
        // East has no transit: refused, and says why.
        assert!(!vm.set_transit_priority(e, Some(Mode::Extension)));
        assert_eq!(
            said.take(),
            vec![
                "This street has no transit, so its buses cannot be given priority: give it a bus lane, a queue jump, a bus gate, a bus stop or a transit filter first."
            ]
        );
        // North's bus lane taken away: its priority is kept, and the finding is said with the edit.
        assert!(vm.apply(|j| j.set_bus_lane(n, false)));
        let t = said.take();
        assert!(t.iter().any(|s| s.contains(&format!("The buses on {name} have priority, but the street has no transit any more"))), "{t:?}");
        assert!(vm.set_transit_priority(n, None));
        assert!(said.take()[0].starts_with(&format!("Buses on {name}: no priority.")));

        let (fr, said, n, e) = transit_rig(Locale::FrCa);
        assert!(fr.set_transit_priority(n, Some(Mode::Extension)));
        let t = said.take();
        assert!(t[0].contains("\u{a0}: prolongation du vert."), "{t:?}");
        assert!(t[0].contains("12\u{a0}autobus dans l’heure") || t[0].contains("12 autobus dans l’heure"), "{t:?}");
        assert!(!fr.set_buses(n, -1));
        assert_eq!(said.take(), vec!["Ce nombre d’autobus par heure dépasse la borne provisoire indiquée."]);
        assert!(!fr.set_transit_priority(e, Some(Mode::Both)));
        assert!(said.take()[0].starts_with("Cette rue n’a pas de transport en commun"));
    }

    #[test]
    fn a_street_s_pre_emption_is_announced_with_how_its_emergency_calls_fared_and_a_refusal_says_why_in_both_languages() {
        use cityloom_util_text_model::i18n::Locale;
        let (vm, said, n, e) = biked_rig(Locale::En);
        let name = vm.read(|j| cityloom_util_text_model::said::say_now(&vm.i18n, Units::Metres, &j.view().arms.iter().find(|a| a.uid == n).unwrap().label));
        assert!(vm.set_preemption(n, true));
        let t = said.take();
        assert_eq!(t.len(), 1);
        assert!(t[0].starts_with(&format!("Emergency vehicles on {name}: pre-emption on.")), "{t:?}");
        assert!(t[0].contains(&format!("Emergency vehicles on {name}: 2 emergency calls in the hour; longest time to green ")), "{t:?}");
        assert!(t[0].contains(" s, safe entry ") && t[0].contains("; pre-empted ") && t[0].contains("; delayed "), "{t:?}");
        assert!(vm.set_preemption(n, true), "the setting it has: taken");
        assert!(said.take().is_empty(), "and nothing said");
        assert!(vm.set_emergency_calls(n, 1));
        assert!(said.take()[0].contains(": 1 emergency call in the hour;"));
        assert!(!vm.set_emergency_calls(n, 13));
        assert_eq!(said.take(), vec!["That many emergency calls an hour is outside the placeholder bound shown."]);
        assert!(vm.set_emergency_calls(n, 0));
        assert!(said.take()[0].contains(": 0 emergency calls in the hour; no call was served."));
        // A plan with no phase of east's own: refused, and says why; north's own taken away too, the finding is said.
        let only = crate::junction::model::signal::SignalPlan {
            phases: vec![crate::junction::model::signal::StoredPhase {
                moves: vec![crate::junction::model::signal::Move { from: arm_at(&vm, 180), to: n }],
                arm: Some(arm_at(&vm, 180)),
                ..Default::default()
            }],
        };
        assert!(vm.apply(|j| {
            j.set_plan_for_test(only);
            true
        }));
        let t = said.take();
        assert!(t.iter().any(|s| s.contains(&format!("{name} has pre-emption on, but no phase of the plan is its own"))), "{t:?}");
        assert!(!vm.set_preemption(e, true));
        assert_eq!(said.take(), vec!["No phase of the plan is this street's own, so its emergency calls cannot pre-empt the signal: give it a phase first."]);
        assert!(vm.set_preemption(n, false));
        assert!(said.take()[0].starts_with(&format!("Emergency vehicles on {name}: pre-emption off.")));

        let (fr, said, n, _) = biked_rig(Locale::FrCa);
        assert!(fr.set_preemption(n, true));
        let t = said.take();
        assert!(t[0].contains("\u{a0}: préemption activée."), "{t:?}");
        assert!(t[0].contains("2 appels d’urgence dans l’heure"), "{t:?}");
        assert!(!fr.set_emergency_calls(n, -1));
        assert_eq!(said.take(), vec!["Ce nombre d’appels d’urgence par heure dépasse la borne provisoire indiquée."]);
    }

    /// The uid of the street of `vm` at `bearing`.
    fn arm_at(vm: &JunctionVm, bearing: i32) -> u32 {
        vm.read(|j| j.current().arms.iter().find(|a| a.bearing == bearing).unwrap().uid)
    }

    #[test]
    fn no_vehicles_an_hour_are_said_as_none_served_never_as_a_wait_of_0_s() {
        use crate::junction::model::actuation::Field;
        let r = rig(0);
        let n = r.vm.read(|j| j.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid);
        assert!(r.vm.set_actuated(n, true));
        r.said.take();
        assert!(r.vm.set_actuation(n, Field::Vehicles, 0));
        let t = r.said.take();
        assert!(t[0].contains(": 0 vehicles in the hour; served 0, not served 0; no vehicle was served."), "{t:?}");
    }

    #[test]
    fn a_control_change_that_takes_crossings_off_call_counts_them_in_both_languages() {
        use crate::junction::model::PRIORITY;
        for (locale, one, two) in [
            (cityloom_util_text_model::i18n::Locale::En, "; 1 crossing no longer on call", "; 2 crossings no longer on call"),
            (cityloom_util_text_model::i18n::Locale::FrCa, "; 1 passage qui n’est plus sur appel", "; 2 passages qui ne sont plus sur appel"),
        ] {
            for (count, words) in [(1, one), (2, two)] {
                let (ports, said, _, _) = test_ports_with_time();
                let vm = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(locale), Junction::new(0), None);
                let (e, w) = vm.read(|j| {
                    let at = |b: i32| j.current().arms.iter().find(|a| a.bearing == b).unwrap().uid;
                    (at(90), at(270))
                });
                for &u in &[e, w][..count] {
                    assert!(vm.set_on_call(u, true));
                }
                said.take();
                assert!(vm.apply(|j| j.set_control(PRIORITY)));
                let t = said.take();
                assert!(t[0].contains(words), "{t:?}");
            }
        }
    }

    #[test]
    fn a_change_that_suspends_the_signal_says_its_crossings_stay_on_call() {
        let (suspended, today) = crate::junction::view::tests::suspended_with_a_call();
        // Today the junction is suspended; now its streets carry traffic again. Undo goes back to today.
        let mut now = Junction::new(0).current().clone();
        for (a, b) in now.arms.iter_mut().zip(&today.arms) {
            a.edge = b.edge;
            a.calls = b.calls;
        }
        let j = Junction::from_city(crate::street::model::named_said("Test"), &today, &now, 0).unwrap();
        drop(suspended);
        let (ports, said, _, _) = test_ports_with_time();
        let vm = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En), j, None);
        assert_eq!(vm.view_now().calls_kept, 0);
        assert!(vm.undo());
        let t = said.take();
        assert!(t[0].contains("1 crossing stays on call for when the signal runs again."), "{t:?}");
    }

    #[test]
    fn a_crossing_whose_calls_are_not_served_is_said_to_have_none_served_not_a_wait_of_0_s() {
        use crate::junction::model::{TimingField, junction_of};
        for (locale, words, not) in [
            (cityloom_util_text_model::i18n::Locale::En, "not served 12; no call was served.", "longest wait"),
            (cityloom_util_text_model::i18n::Locale::FrCa, "non servis 12; aucun appel n’a été servi.", "attente la plus longue"),
        ] {
            // Five lanes of 3.5 m and 5 s greens: no phase can fit the walk and clearance.
            let mut j = junction_of(&[
                ("sidewalk", 2000),
                ("travel", 3500),
                ("travel", 3500),
                ("travel", 3500),
                ("travel", 3500),
                ("travel", 3500),
                ("sidewalk", 2000),
            ]);
            for u in j.current().arms.iter().map(|a| a.uid).collect::<Vec<_>>() {
                assert!(j.set_timing(u, TimingField::Green, 5));
            }
            let (ports, said, _, _) = test_ports_with_time();
            let vm = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(locale), j, None);
            let e = vm.read(|j| j.current().arms.iter().find(|a| a.bearing == 90).unwrap().uid);
            assert!(vm.set_on_call(e, true));
            let t = said.take();
            assert!(t[0].contains(words) && !t[0].contains(not), "{t:?}");
        }
    }

    #[test]
    fn a_finding_already_there_is_not_said_again_when_an_edit_renames_its_street() {
        use crate::junction::model::{TimingField, junction_of};
        // Five lanes of 3.5 m and 5 s greens: the north crossing on call cannot be served, a finding from the start.
        let mut j =
            junction_of(&[("sidewalk", 2000), ("travel", 3500), ("travel", 3500), ("travel", 3500), ("travel", 3500), ("travel", 3500), ("sidewalk", 2000)]);
        for u in j.current().arms.iter().map(|a| a.uid).collect::<Vec<_>>() {
            assert!(j.set_timing(u, TimingField::Green, 5));
        }
        let (ports, said, _, _) = test_ports_with_time();
        let vm = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En), j, None);
        let n = vm.read(|j| j.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid);
        assert!(vm.set_on_call(n, true));
        assert!(said.take()[0].contains("cannot be served safely"), "said when it arises");
        // Turned into the north-east: the street's name changes, the finding does not.
        assert!(vm.apply(|j| j.set_bearing(n, 30)));
        let t = said.take();
        assert!(t[0].contains("(north-east)") || t[0].contains("bearing"), "{t:?}");
        assert!(!t[0].contains("cannot be served"), "the same finding, not said again: {t:?}");
    }

    #[test]
    fn no_calls_an_hour_are_said_as_none_in_french_never_as_one() {
        let (ports, said, _, _) = test_ports_with_time();
        let fr = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::FrCa), Junction::new(0), None);
        let e = fr.read(|j| j.current().arms.iter().find(|a| a.bearing == 90).unwrap().uid);
        assert!(fr.set_on_call(e, true));
        said.take();
        assert!(fr.set_call_rate(e, 0));
        let t = said.take();
        // French counts 0 with the singular: "0 appel", which [one] must say with the number, not "1 appel".
        assert!(t[0].contains("0\u{a0}appel dans l’heure") || t[0].contains(" 0 appel dans l’heure"), "{t:?}");
        assert!(!t[0].contains("1 appel"), "{t:?}");
    }

    #[test]
    fn a_rate_typed_again_unchanged_says_nothing_rather_than_an_earlier_edit() {
        let r = rig(0);
        let e = r.vm.read(|j| j.current().arms.iter().find(|a| a.bearing == 90).unwrap().uid);
        assert!(r.vm.set_on_call(e, true));
        r.said.take();
        assert!(r.vm.set_call_rate(e, 12), "the rate it has: not refused");
        assert!(r.said.take().is_empty(), "no revision was added, so nothing is said");
    }

    #[test]
    fn a_signal_edit_that_leaves_a_crossing_on_call_unwalked_says_so_in_both_languages() {
        for (locale, words) in [
            (cityloom_util_text_model::i18n::Locale::En, "The crossing of Sample Street 1 (east) is on call, but no phase walks it"),
            (cityloom_util_text_model::i18n::Locale::FrCa, "Le passage de Sample Street 1 (est) est sur appel, mais aucune phase ne l’ouvre"),
        ] {
            let (ports, said, _, _) = test_ports_with_time();
            let vm = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(locale), Junction::new(0), None);
            let e = vm.read(|j| j.current().arms.iter().find(|a| a.bearing == 90).unwrap().uid);
            assert!(vm.set_on_call(e, true));
            let walking: Vec<usize> = vm.read(|j| {
                let plan = crate::junction::model::signal::plan(j.current(), j.region).unwrap();
                (0..plan.phases.len()).filter(|&i| plan.phases[i].walks.contains(&e)).collect()
            });
            let (last, rest) = walking.split_last().unwrap();
            for &i in rest {
                assert!(vm.toggle_phase_walk(i, e));
            }
            said.take();
            assert!(vm.toggle_phase_walk(*last, e));
            let t = said.take();
            assert!(t[0].contains(words), "{t:?}");
            // Walked again: no finding, so nothing of it is said.
            assert!(vm.toggle_phase_walk(*last, e) && !said.take()[0].contains(words));
        }
    }

    #[test]
    fn the_phase_commands_are_announced_and_refused_in_english_and_in_french() {
        let r = rig(0);
        assert!(r.vm.apply(|j| j.remove_phase(0)));
        assert!(r.said.take()[0].starts_with("Phase 1 for Sample Avenue 2 (north) removed."), "english");
        assert!(r.vm.apply(|j| j.restore_suggestion()));
        assert!(r.said.take()[0].starts_with("Signal plan restored to the suggestion."));
        assert!(!r.vm.apply(|j| j.restore_suggestion()));
        assert_eq!(r.said.take(), vec!["The signal plan is already the suggested one."]);
        assert!(!r.vm.apply(|j| j.move_phase(0, -1)));
        assert_eq!(r.said.take(), vec!["That phase cannot move any further that way."]);

        let (ports, said, _, _) = test_ports_with_time();
        let fr = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::FrCa), Junction::new(0), None);
        assert!(fr.apply(|j| j.move_phase(0, 1)));
        let t = said.take();
        assert!(t[0].contains("reculée, maintenant 2 sur 4"), "{t:?}");
        assert!(fr.apply(|j| j.restore_suggestion()));
        assert!(said.take()[0].starts_with("Plan des feux rétabli à la suggestion."));
        assert!(!fr.apply(|j| j.move_phase(0, -1)));
        assert_eq!(said.take(), vec!["Cette phase ne peut pas aller plus loin dans ce sens."]);
    }

    #[test]
    fn a_selection_is_announced_and_clearing_it_says_nothing() {
        let r = rig(0);
        let n = arm(&r.vm, 0);
        r.vm.select(Target::Arm(n));
        assert_eq!(r.said.take(), vec!["Sample Avenue 2 (north), 0 degrees"]);
        assert_eq!(r.vm.read(|j| j.selected), Target::Arm(n));
        r.vm.select(Target::None);
        assert!(r.said.take().is_empty());
        r.vm.select_relative(1);
        assert_eq!(r.said.take().len(), 1);
    }

    #[test]
    fn undo_redo_start_over_and_a_sample_are_announced() {
        let r = rig(0);
        let n = arm(&r.vm, 0);
        r.vm.edit(|j| j.set_corner(n, 7_000));
        assert!(r.vm.undo());
        assert_eq!(r.said.take(), vec!["Undone."]);
        assert!(r.vm.redo());
        assert!(r.said.take()[0].starts_with("Corner after"));
        assert!(r.vm.reset());
        assert_eq!(r.said.take(), vec!["Started over from the junction as it is today."]);
        assert!(!r.vm.undo());
        assert!(r.said.take().is_empty());
        r.vm.load_sample(1);
        assert_eq!(r.said.take(), vec!["Street and lane. 3 streets, side streets stop. Every check passes."]);
    }
}
