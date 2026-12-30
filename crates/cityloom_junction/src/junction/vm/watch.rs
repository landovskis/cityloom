//! What a component needs to draw from, and change, the shared junction.

use std::rc::Rc;

use leptos::prelude::*;

use crate::junction::model::read_model::{ArmView, JView};
use crate::junction::model::transit_facts::TransitList;
use crate::junction::model::{Junction, Target};
use crate::junction::vm::JunctionVm;
use crate::junction::vm::keys::{Action, Step};
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::{Said, say};
use cityloom_util_text_model::units::Units;

/// What a component reads of the junction view-model and tells it. The view-model
/// is kept where only this thread can reach it, so the handle is `Copy` and any
/// closure can hold it.
#[derive(Clone, Copy)]
pub struct Watch {
    vm: StoredValue<Rc<JunctionVm>, LocalStorage>,
}

impl Watch {
    pub fn new(vm: Rc<JunctionVm>) -> Watch {
        Watch { vm: StoredValue::new_local(vm) }
    }

    pub fn i18n(&self) -> Rc<I18n> {
        self.vm.with_value(|v| v.i18n().clone())
    }

    /// What the model said, in words in the language of the page, drawn again when the language or
    /// the units change.
    pub fn say(&self, said: &Said) -> String {
        self.vm.with_value(|v| say(v.i18n(), v.units(), said))
    }

    /// A message of the page, drawn again when the language changes.
    pub fn tr(&self, key: &str) -> String {
        self.vm.with_value(|v| v.i18n().tr(key, &Args::new()))
    }

    /// `href` to another page of the junction's project.
    pub fn link(&self, href: &str) -> String {
        self.vm.with_value(|v| v.link(href))
    }

    /// Whether the junction is shown read-only: the page offers its edits disabled, or not at all.
    pub fn read_only(&self) -> bool {
        self.vm.with_value(|v| v.read_only())
    }

    /// The planning goal chosen.
    pub fn goal(&self) -> cityloom_util_design::goals::GoalChoice {
        self.vm.with_value(|v| v.goal().clone())
    }

    pub fn passes(&self) -> cityloom_util_view::check_fold::PassFold {
        self.vm.with_value(|v| v.passes().clone())
    }

    /// The buses through the junction, or those arriving by the arm `only` (`JunctionVm::transit_list`). Watched.
    pub fn transit_list(&self, only: Option<u32>) -> Option<TransitList> {
        self.vm.with_value(|v| v.transit_list(only))
    }

    /// The view, drawing again when the junction is edited.
    pub fn view(&self) -> Rc<JView> {
        self.vm.with_value(|v| v.view())
    }

    /// The designs the eye-level view shows, drawing again when the junction is edited.
    pub fn eye_designs(&self) -> Vec<Rc<JView>> {
        self.vm.with_value(|v| v.eye_designs())
    }

    /// The view as it is now, for an event handler: nothing is watched.
    pub fn view_now(&self) -> Rc<JView> {
        self.vm.with_value(|v| v.view_now())
    }

    /// The units as they are now, for an event handler: nothing is watched.
    pub fn units_now(&self) -> Units {
        self.vm.with_value(|v| v.units_now())
    }

    /// The units, drawing again when they change.
    pub fn units(&self) -> Units {
        self.vm.with_value(|v| v.units())
    }

    /// The view and the units, drawing again when either changes.
    pub fn now(&self) -> (Rc<JView>, Units) {
        (self.view(), self.units())
    }

    /// What `f` makes of one arm of the view, or None when there is no such arm.
    pub fn arm<R>(&self, uid: u32, f: impl FnOnce(&ArmView) -> R) -> Option<R> {
        self.view().arms.iter().find(|a| a.uid == uid).map(f)
    }

    /// Edits the junction as the person does: announced by what it was, or why it was refused.
    pub fn edit(&self, f: impl FnOnce(&mut Junction) -> bool) -> bool {
        self.vm.with_value(|v| v.apply(f))
    }

    /// Chooses a turbo layout as the person does (`None`: the single lane); the one already chosen is left as it is.
    /// Whether it is the one chosen afterwards.
    pub fn choose_turbo(&self, layout: Option<usize>) -> bool {
        self.vm.with_value(|v| v.choose_turbo(layout))
    }

    /// Gives phase `index` a ready-made pattern as the person does; the pattern it is already is left as it is.
    /// Whether it is that pattern afterwards.
    pub fn choose_pattern(&self, index: usize, pattern: crate::junction::model::signal::Pattern) -> bool {
        self.vm.with_value(|v| v.choose_pattern(index, pattern))
    }

    /// Switches the crossing of street `uid` in phase `index` as the person does. Whether it was done.
    pub fn toggle_phase_walk(&self, index: usize, uid: u32) -> bool {
        self.vm.with_value(|v| v.toggle_phase_walk(index, uid))
    }

    /// Switches the bike movements of street `uid` in phase `index` as the person does. Whether it was done.
    pub fn toggle_phase_ride(&self, index: usize, uid: u32) -> bool {
        self.vm.with_value(|v| v.toggle_phase_ride(index, uid))
    }

    /// Puts the crossing of street `uid` on call or back on recall as the person does. Whether it was done.
    pub fn set_on_call(&self, uid: u32, on: bool) -> bool {
        self.vm.with_value(|v| v.set_on_call(uid, on))
    }

    /// Sets the calls an hour of the crossing of street `uid` as the person does. Whether it was done.
    pub fn set_call_rate(&self, uid: u32, rate: i32) -> bool {
        self.vm.with_value(|v| v.set_call_rate(uid, rate))
    }

    /// Makes street `uid`'s phase actuated or puts it back on recall as the person does. Whether it was done.
    pub fn set_actuated(&self, uid: u32, on: bool) -> bool {
        self.vm.with_value(|v| v.set_actuated(uid, on))
    }

    /// Sets one setting of actuated street `uid` as the person does. Whether it was done.
    pub fn set_actuation(&self, uid: u32, field: crate::junction::model::actuation::Field, value: i32) -> bool {
        self.vm.with_value(|v| v.set_actuation(uid, field, value))
    }

    /// Puts street `uid`'s bike movement on detection or back on recall as the person does. Whether it was done.
    pub fn set_bike_detection(&self, uid: u32, on: bool) -> bool {
        self.vm.with_value(|v| v.set_bike_detection(uid, on))
    }

    /// Sets the cyclists an hour of street `uid`'s bike movement on detection as the person does. Whether it was done.
    pub fn set_cyclists(&self, uid: u32, rate: i32) -> bool {
        self.vm.with_value(|v| v.set_cyclists(uid, rate))
    }

    /// Gives street `uid`'s buses transit priority, or takes it off, as the person does. Whether it was done.
    pub fn set_transit_priority(&self, uid: u32, mode: Option<crate::junction::model::transit::Mode>) -> bool {
        self.vm.with_value(|v| v.set_transit_priority(uid, mode))
    }

    /// Sets the buses an hour of street `uid`, given priority, as the person does. Whether it was done.
    pub fn set_buses(&self, uid: u32, rate: i32) -> bool {
        self.vm.with_value(|v| v.set_buses(uid, rate))
    }

    /// The timetable's buses an hour towards the junction by arm `uid`, and whether it was held to the bound. Watched.
    pub fn timetable_buses(&self, uid: u32) -> Option<(u32, bool)> {
        self.vm.with_value(|v| v.timetable_buses(uid))
    }

    /// Takes the timetable's figure as the buses an hour of street `uid`, as the person does. Whether it was done.
    pub fn use_timetable_buses(&self, uid: u32) -> bool {
        self.vm.with_value(|v| v.use_timetable_buses(uid))
    }

    /// Turns street `uid`'s pre-emption on or off, as the person does. Whether it was done.
    pub fn set_preemption(&self, uid: u32, on: bool) -> bool {
        self.vm.with_value(|v| v.set_preemption(uid, on))
    }

    /// Sets the emergency calls an hour of street `uid`, with pre-emption on, as the person does. Whether it was done.
    pub fn set_emergency_calls(&self, uid: u32, rate: i32) -> bool {
        self.vm.with_value(|v| v.set_emergency_calls(uid, rate))
    }

    /// Gives the crossing of street `uid`, on call, its detection as the person does. Whether it was done.
    pub fn set_detection(&self, uid: u32, detection: crate::junction::model::calls::Detection) -> bool {
        self.vm.with_value(|v| v.set_detection(uid, detection))
    }

    /// Shows time-of-day plan `id` as the person does. Whether it is the one shown afterwards.
    pub fn view_plan(&self, id: u32) -> bool {
        self.vm.with_value(|v| v.view_plan(id))
    }

    /// Adds a time-of-day plan named `name` as the person does, and shows it. Whether it was done.
    pub fn add_plan(&self, name: &str) -> bool {
        self.vm.with_value(|v| v.add_plan(name))
    }

    pub fn undo(&self) -> bool {
        self.vm.with_value(|v| v.undo())
    }

    pub fn redo(&self) -> bool {
        self.vm.with_value(|v| v.redo())
    }

    pub fn reset(&self) -> bool {
        self.vm.with_value(|v| v.reset())
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn load_sample(&self, sample: usize) {
        self.vm.with_value(|v| v.load_sample(sample));
    }

    /// What a key on the plan asks for.
    pub fn apply(&self, action: Action) {
        let selected = self.view_now().selected.uid;
        let kind = self.view_now().selected.kind;
        match action {
            Action::Select(dir) => self.vm.with_value(|v| v.select_relative(dir)),
            Action::Deselect => self.select(Target::None),
            Action::Step(step, dir) => {
                if kind.is_some() {
                    self.edit(|j| match step {
                        Step::Bearing => j.step_bearing(selected, dir),
                        Step::Corner => j.step_corner(selected, dir),
                        Step::Setback => j.step_setback(selected, dir),
                        Step::Cycle => j.step_cycle(dir),
                    });
                }
            }
            Action::Remove => {
                match kind {
                    Some("bus") => self.edit(|j| j.set_bus(None)),
                    Some("cycle") => self.edit(|j| j.set_cycle_track(false)),
                    Some("crossing") => self.edit(|j| j.set_crossing(selected, false)),
                    Some("arm") => self.edit(|j| j.remove_arm(selected)),
                    _ => false,
                };
            }
        }
    }

    pub fn select(&self, target: Target) {
        self.vm.with_value(|v| v.select(target));
    }

    pub fn show_plan(&self) {
        self.vm.with_value(|v| v.show_plan());
    }

    pub fn plan_shown(&self) -> bool {
        self.vm.with_value(|v| v.plan_shown())
    }
}
