//! A press on the street's plan, and what it becomes: a click, a drag that picks a stretch, a drag of one end of the
//! pick, of a boundary between runs or of a thing along the street. Pure decisions over what the view measures (the
//! pointer's pixels for the drag threshold, its position along the street from the plan's left end); `StreetVm`'s
//! plan commands, below them, carry them out with the keys (`keys::on_plan`) and say what was picked.

use leptos::prelude::*;

use crate::street::model::StripCell;
use crate::street::model::{Editor, MIN_ZONE_MM, Pick, PickRefusal, PlanThing, ZoneEnd, snap};
use crate::street::vm::keys::PlanKey;
use crate::street::vm::row::{CurbRow, Row, StopRow};
use crate::street::vm::{StreetVm, text};
use cityloom_util_text_model::catalogue::Side;
use cityloom_util_text_model::said::{Said, say, say_now};

/// A press becomes a drag only after it has moved this far.
const DRAG_START_PX: f64 = 4.0;

/// Whether a press has moved far enough to be a drag.
pub fn is_boundary_drag(dx_px: f64) -> bool {
    dx_px.abs() >= DRAG_START_PX
}

/// What a press on the plan landed on. Positions count from the plan's left end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanPress {
    /// The street itself (an empty part of a band), at `at_mm`.
    Street { at_mm: i32 },
    /// The empty lane beside the bands where what stands on `side` is drawn, at `at_mm`: a click there picks the run as
    /// on the street, and chooses what is at the pick's start on that side.
    Lane { side: Side, at_mm: i32 },
    /// A handle of the pick: its left one, or its right one.
    Handle { left: bool },
    /// The marker of the boundary that starts zone `zone` (`PlanBoundary.zone`).
    Boundary { zone: usize },
    /// A thing along the street, pressed at `at_mm`.
    Thing { thing: PlanThing, at_mm: i32 },
}

/// A press under way. Positions count from the plan's left end, but a thing's are anchored, as its row keeps them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlanGesture {
    /// Pressed at `x_px` on the screen and not yet moved past the threshold: a click if it is let go now.
    Pending(PlanPress, f64),
    /// A drag picking from `anchor_mm`, where it started.
    Picking { anchor_mm: i32 },
    /// A drag of one end of the pick; the other end stays at `fixed_mm`.
    Handle { fixed_mm: i32 },
    /// A drag of the boundary that starts zone `zone`, from `at_mm`, begun with `pick` (`None` for the whole street):
    /// the pick stays as it is while the drag lasts, and an end of it that was on the boundary follows it when it ends.
    Boundary { zone: usize, at_mm: i32, pick: Option<(i32, i32)> },
    /// A drag of a thing that started at `from_mm`, pressed at `grab_mm` (both anchored).
    Thing { thing: PlanThing, from_mm: i32, grab_mm: i32 },
    /// A drag that was refused when it would have begun (another drag under way, or nothing may move): nothing until
    /// it is let go.
    Refused,
}

/// The press, before it has moved.
pub fn press(p: PlanPress, x_px: f64) -> PlanGesture {
    PlanGesture::Pending(p, x_px)
}

/// Whether the gesture is a drag with the pointer at `x_px`: a press that has moved past the threshold, or a drag
/// already begun.
pub fn moved(g: &PlanGesture, x_px: f64) -> bool {
    match g {
        PlanGesture::Pending(_, from_px) => is_boundary_drag(x_px - from_px),
        _ => true,
    }
}

/// The end of the pick a handle drag leaves where it is: the right end for the left handle, else the left end. `pick`
/// is the picked stretch, `None` for the whole street, `length_mm` the street's.
pub fn fixed_end(left: bool, pick: Option<(i32, i32)>, length_mm: i32) -> i32 {
    let (from, to) = pick.unwrap_or((0, length_mm));
    if left { to } else { from }
}

/// The pick after the boundary at `from_mm` has moved to `to_mm`: an end of `pick` that was on the boundary follows
/// it; the whole street stays the whole street.
pub fn pick_after_move(pick: Option<(i32, i32)>, from_mm: i32, to_mm: i32) -> Option<(i32, i32)> {
    pick.map(|(a, b)| (if a == from_mm { to_mm } else { a }, if b == from_mm { to_mm } else { b }))
}

/// Where a boundary now at `own_mm` goes when dragged to `to_mm` (all from the plan's left end): kept `MIN_ZONE_MM` from
/// the boundaries either side of it (`others`) and from the street's ends, and snapped; where it is when there is no
/// room.
pub fn boundary_kept(others: &[i32], own_mm: i32, length_mm: i32, to_mm: i32) -> i32 {
    let low = others.iter().copied().filter(|&b| b < own_mm).max().unwrap_or(0) + MIN_ZONE_MM;
    let high = others.iter().copied().filter(|&b| b > own_mm).min().unwrap_or(length_mm) - MIN_ZONE_MM;
    if low > high {
        return own_mm;
    }
    snap(to_mm.clamp(low, high)).clamp(low, high)
}

/// The picking commands: positions here count from the plan's left end (the street's first end) and are converted with
/// `Editor::anchored_mm` at the editor's edge.
impl StreetVm {
    /// The picked stretch from the plan's left end, `None` for the whole street. Watched.
    pub fn picked(&self) -> Option<(i32, i32)> {
        self.view().plan.pick
    }

    /// The plan's keyboard point, from its left end. Watched.
    pub fn plan_point(&self) -> i32 {
        self.point.get()
    }

    /// The words of the plan's point (its `aria-valuetext`): where it is while it has moved on its own since the stretch
    /// was last picked (the arrows alone, or an extension still too short to pick), else the pick as it is said when
    /// made. Watched.
    pub fn plan_point_text(&self) -> String {
        let units = self.units();
        if self.point_alone.get() {
            return say(&self.i18n, units, &text::point_said(self.point.get()));
        }
        let plan = self.view().plan.clone();
        let what = self.read(|e| e.pick_differs());
        text::picked_said(&plan, what).map(|said| say(&self.i18n, units, &said)).unwrap_or_default()
    }

    /// Picks the stretch between `a_mm` and `b_mm` (from the plan's left end, either order), saying what was picked or
    /// why not.
    pub fn pick_stretch(&self, a_mm: i32, b_mm: i32) -> bool {
        self.extend_from.set(None);
        self.pick_between(a_mm, b_mm)
    }

    /// Picks the run at `at_mm` (from the plan's left end), saying what was picked or why not.
    pub fn pick_run_at(&self, at_mm: i32) {
        self.extend_from.set(None);
        self.pick_with(None, |e| {
            let at = e.anchored_mm(at_mm);
            e.pick_run_at(at)
        });
    }

    /// A press on `side`'s empty lane at `at_mm` (from the plan's left end). Inside the pick (a stretch, or the whole
    /// street) the pick stays; outside it the run there is picked, as a click on the street does. Then on `side`'s row
    /// (its curbside, else its stops) the stretch at the pick's left end is chosen and its level shown: what is added
    /// next goes there, on that side, whichever side traffic keeps.
    fn pick_lane(&self, side: Side, at_mm: i32) {
        self.extend_from.set(None);
        let plan = &self.view_now().plan;
        let inside = plan.length_mm.is_some() && plan.pick.is_none_or(|(from, to)| from <= at_mm && at_mm <= to);
        if !inside {
            let picked = self.pick_with(Some(side), |e| {
                let at = e.anchored_mm(at_mm);
                e.pick_run_at(at)
            });
            if !picked {
                return;
            }
        }
        let plan = &self.view_now().plan;
        let left = plan.pick.map_or(0, |(from, _)| from);
        // The pick's left end, inside it, anchored.
        let at = self.read(|e| if e.anchor_end() == ZoneEnd::First { e.anchored_mm(left) } else { e.anchored_mm(left) - 1 });
        if !self.choose_at::<CurbRow>(side, at) {
            self.choose_at::<StopRow>(side, at);
        }
    }

    /// Chooses the cell of `side`'s row `R` that holds `at_mm` (anchored), as a press on it would. False when the side
    /// has no such row.
    fn choose_at<R: Row>(&self, side: Side, at_mm: i32) -> bool {
        let v = self.view_now();
        let Some(strip) = R::strips(&v).sides.iter().find(|s| s.side == side) else { return false };
        let Some(cell) = strip.cells.iter().position(|c| c.start_mm() <= at_mm && at_mm < c.end_mm()) else { return false };
        self.select_cell::<R>(side, cell);
        true
    }

    /// Picks the whole street, saying so.
    pub fn pick_whole(&self) {
        self.extend_from.set(None);
        self.pick_with(None, |e| {
            if e.dragging() {
                return Err(PickRefusal::Dragging);
            }
            e.pick_whole();
            Ok(e.pick())
        });
    }

    /// What a key on the plan's point does (`keys::on_plan`).
    pub fn plan_key(&self, k: PlanKey) {
        let length = self.view_now().plan.length_mm.unwrap_or(0);
        let point = self.point.get_untracked();
        let along = |d: i32| point.saturating_add(d).clamp(0, length);
        let end = |last: bool| if last { length } else { 0 };
        match k {
            PlanKey::Move(d) => self.move_point(along(d)),
            PlanKey::To(last) => self.move_point(end(last)),
            PlanKey::Extend(d) => self.extend_pick(along(d)),
            PlanKey::ExtendTo(last) => self.extend_pick(end(last)),
            PlanKey::PickRun => self.pick_run_at(point),
            PlanKey::PickWhole => self.pick_whole(),
            PlanKey::NudgeBoundary(d) => self.nudge_pick_boundary(d),
        }
    }

    /// A press on the plan: a thing pressed is chosen at once, as on its row. The view keeps the gesture.
    pub fn plan_press(&self, p: PlanPress, x_px: f64) -> PlanGesture {
        if let PlanPress::Thing { thing, .. } = p {
            match thing {
                PlanThing::Curb { side, cell } => self.select_cell::<CurbRow>(side, cell),
                PlanThing::Stop { side, cell } => self.select_cell::<StopRow>(side, cell),
                PlanThing::Calming { cell } => self.select_calming(cell),
                PlanThing::Green { i } => self.select_green(i),
            }
        }
        press(p, x_px)
    }

    /// The pointer moved to `x_px`, `at_mm` from the plan's left end: past the threshold the press becomes a drag, and a
    /// drag of a boundary or a thing follows the pointer (a drag picking a stretch picks when it ends).
    pub fn plan_move(&self, g: &PlanGesture, x_px: f64, at_mm: i32) -> PlanGesture {
        let g = match *g {
            PlanGesture::Pending(p, _) if moved(g, x_px) => self.plan_begin(p),
            g => g,
        };
        self.plan_step(&g, at_mm);
        g
    }

    /// The pointer was let go at `at_mm`: a press that did not move is a click (on the street, it picks the run there),
    /// a drag ends (picking from where it started, or keeping what it moved as one edit).
    pub fn plan_release(&self, g: PlanGesture, at_mm: i32) {
        match g {
            PlanGesture::Pending(PlanPress::Street { at_mm: pressed }, _) => self.pick_run_at(pressed),
            PlanGesture::Pending(PlanPress::Lane { side, at_mm: pressed }, _) => self.pick_lane(side, pressed),
            PlanGesture::Pending(..) | PlanGesture::Refused => {}
            PlanGesture::Picking { anchor_mm } => {
                self.pick_stretch(anchor_mm, at_mm);
            }
            PlanGesture::Handle { fixed_mm } => {
                self.pick_stretch(fixed_mm, at_mm);
            }
            PlanGesture::Boundary { zone, at_mm: was, pick } => {
                self.plan_step(&g, at_mm);
                self.end_boundary_drag(true);
                let now = self.boundary_at(zone).unwrap_or(was);
                self.repick(pick_after_move(pick, was, now));
            }
            PlanGesture::Thing { thing, .. } => {
                self.plan_step(&g, at_mm);
                self.end_thing_drag(thing, true);
            }
        }
    }

    /// The gesture is given up (Escape, or the pointer lost): a drag puts back what it moved.
    pub fn plan_cancel(&self, g: PlanGesture) {
        match g {
            PlanGesture::Boundary { pick, .. } => {
                self.end_boundary_drag(false);
                self.repick(pick);
            }
            PlanGesture::Thing { thing, .. } => self.end_thing_drag(thing, false),
            _ => {}
        }
    }

    /// A press that has become a drag: what it drags. A drag that cannot begin says why and does nothing.
    fn plan_begin(&self, p: PlanPress) -> PlanGesture {
        match p {
            PlanPress::Street { at_mm } | PlanPress::Lane { at_mm, .. } => PlanGesture::Picking { anchor_mm: at_mm },
            PlanPress::Handle { left } => {
                let plan = &self.view_now().plan;
                PlanGesture::Handle { fixed_mm: fixed_end(left, plan.pick, plan.length_mm.unwrap_or(0)) }
            }
            PlanPress::Boundary { zone } => {
                if let Some(refusal) = self.read(|e| e.structure_blocked()) {
                    self.ports.announcer.say(&text::zone_refused(&self.i18n, self.units_now(), refusal));
                    return PlanGesture::Refused;
                }
                let Some(at_mm) = self.boundary_at(zone) else { return PlanGesture::Refused };
                let pick = self.view_now().plan.pick;
                if !self.begin_boundary_drag() {
                    return PlanGesture::Refused;
                }
                PlanGesture::Boundary { zone, at_mm, pick }
            }
            PlanPress::Thing { thing, at_mm } => {
                let v = self.view_now();
                let from_mm = match thing {
                    PlanThing::Curb { side, cell } => v.curb.sides.iter().find(|s| s.side == side).and_then(|s| s.cells.get(cell)).map(|c| c.from_mm),
                    PlanThing::Stop { side, cell } => v.stops.sides.iter().find(|s| s.side == side).and_then(|s| s.cells.get(cell)).map(|c| c.from_mm),
                    PlanThing::Calming { cell } => v.calming_strip.cells.get(cell).map(|c| c.from_mm),
                    PlanThing::Green { i } => v.green.cells.get(i).map(|c| c.from_mm),
                };
                let Some(from_mm) = from_mm else { return PlanGesture::Refused };
                let begun = match thing {
                    PlanThing::Curb { .. } => self.begin_curb_drag(),
                    PlanThing::Stop { .. } => self.begin_stop_drag(),
                    PlanThing::Calming { .. } => self.begin_calming_drag(),
                    PlanThing::Green { .. } => self.begin_green_drag(),
                };
                if !begun {
                    return PlanGesture::Refused;
                }
                PlanGesture::Thing { thing, from_mm, grab_mm: self.read(|e| e.anchored_mm(at_mm)) }
            }
        }
    }

    /// One step of a drag of a boundary or a thing, the pointer at `at_mm` from the plan's left end: shown, not said.
    fn plan_step(&self, g: &PlanGesture, at_mm: i32) {
        let at = self.read(|e| e.anchored_mm(at_mm));
        match *g {
            PlanGesture::Boundary { zone, .. } => {
                let plan = &self.view_now().plan;
                let Some(own) = self.boundary_at(zone) else { return };
                let others: Vec<i32> = plan.boundaries.iter().filter(|b| b.zone != zone).map(|b| b.at_mm).collect();
                let to = boundary_kept(&others, own, plan.length_mm.unwrap_or(0), at_mm);
                self.quiet(|e| e.move_boundary_of(zone, e.anchored_mm(to)).is_ok());
            }
            PlanGesture::Thing { thing, from_mm, grab_mm } => {
                let to = from_mm + at - grab_mm;
                match thing {
                    PlanThing::Curb { .. } => self.drag_curb_to(to),
                    PlanThing::Stop { .. } => self.drag_stop_to(to),
                    PlanThing::Calming { .. } => self.drag_calming_to(to),
                    PlanThing::Green { .. } => self.drag_green_to(to),
                }
            }
            _ => {}
        }
    }

    fn end_thing_drag(&self, thing: PlanThing, keep: bool) {
        match thing {
            PlanThing::Curb { .. } | PlanThing::Stop { .. } => self.end_cell_drag(keep),
            PlanThing::Calming { .. } => self.end_calming_drag(keep),
            PlanThing::Green { .. } => self.end_green_drag(keep),
        }
    }

    /// Where the boundary that starts zone `zone` lies on the plan.
    fn boundary_at(&self, zone: usize) -> Option<i32> {
        self.view_now().plan.boundaries.iter().find(|b| b.zone == zone).map(|b| b.at_mm)
    }

    /// Moves the keyboard point; an extension of the pick starts again from where it lands.
    fn move_point(&self, to_mm: i32) {
        self.extend_from.set(None);
        self.point.set(to_mm);
        self.point_alone.set(true);
    }

    /// Moves the keyboard point to `to_mm`, picking from where the extension started once that is at least
    /// `MIN_ZONE_MM` away (until then nothing is picked or said: the keys are on their way).
    fn extend_pick(&self, to_mm: i32) {
        let from = self.extend_from.get().unwrap_or_else(|| self.point.get_untracked());
        self.extend_from.set(Some(from));
        self.point.set(to_mm);
        if (to_mm - from).abs() < MIN_ZONE_MM || !self.pick_between(from, to_mm) {
            self.point_alone.set(true);
        }
    }

    fn pick_between(&self, a_mm: i32, b_mm: i32) -> bool {
        self.pick_with(None, |e| {
            let (a, b) = (e.anchored_mm(a_mm), e.anchored_mm(b_mm));
            e.pick_stretch(a, b)
        })
    }

    /// Picks as `f` does and says what was picked, or why not. A stretch picked chooses, on each row along the street,
    /// the stretch at its start (on `side` when it is given and has that row, else on the side already chosen, else
    /// the side traffic keeps), so that what the Add menu adds there lands at the start of the pick.
    fn pick_with(&self, side: Option<Side>, f: impl FnOnce(&mut Editor) -> Result<Pick, PickRefusal>) -> bool {
        let v = self.view_now();
        let side_of = |sides: &[(Side, bool)]| {
            let given = side.and_then(|g| sides.iter().find(|s| s.0 == g));
            given.or_else(|| sides.iter().find(|s| s.1)).or_else(|| sides.iter().find(|s| s.0 == v.side)).or(sides.first()).map(|s| s.0)
        };
        let curb = side_of(&v.curb.sides.iter().map(|s| (s.side, s.selected.is_some())).collect::<Vec<_>>());
        let stop = side_of(&v.stops.sides.iter().map(|s| (s.side, s.selected.is_some())).collect::<Vec<_>>());
        let calming = !v.calming_strip.cells.is_empty();
        let picked = self.edit(|e| {
            let picked = f(e);
            if let Ok(Pick::Stretch { from_mm, to_mm }) = picked {
                // The stretch's left end, inside it.
                let at = if e.anchor_end() == ZoneEnd::First { from_mm } else { to_mm - 1 };
                if let Some(side) = curb {
                    e.select_curb(side, at);
                }
                if let Some(side) = stop {
                    e.select_stop(side, at);
                }
                if calming {
                    e.select_calming_at(at);
                }
            }
            Some(picked)
        });
        // None only when the pick reached the street's history on a street shown read-only, which was refused and said.
        let Some(picked) = picked else { return false };
        match picked {
            Ok(_) => {
                self.point_alone.set(false);
                if let Some(said) = self.pick_text() {
                    self.ports.announcer.say(&said);
                }
                true
            }
            Err(refusal) => {
                self.ports.announcer.say(&say_now(&self.i18n, self.units_now(), &refusal.said()));
                false
            }
        }
    }

    /// The pick in words, as said when it is made.
    fn pick_text(&self) -> Option<String> {
        let what = self.read(|e| e.pick_differs());
        text::picked_said(&self.view_now().plan, what).map(|said| say_now(&self.i18n, self.units_now(), &said))
    }

    /// `said`, and after it the pick in words when it is no longer `before` (a move through the history or a reload
    /// clamped it to the street).
    pub(super) fn with_pick_note(&self, said: String, before: Pick) -> String {
        if self.read(|e| e.pick()) == before {
            return said;
        }
        match self.pick_text() {
            Some(note) => format!("{said} {note}"),
            None => said,
        }
    }

    /// Moves the boundary at the pick's left end (else at its right end) by `delta_mm` along the plan, the pick's end
    /// following it; says why when there is none or it cannot move.
    fn nudge_pick_boundary(&self, delta_mm: i32) {
        let plan = self.view_now().plan.clone();
        let (left, right) = plan.pick.unwrap_or((0, plan.length_mm.unwrap_or(0)));
        let boundary = plan.boundaries.iter().find(|b| b.at_mm == left).or_else(|| plan.boundaries.iter().find(|b| b.at_mm == right));
        let Some(&crate::street::model::PlanBoundary { zone, at_mm: was, .. }) = boundary else {
            self.ports.announcer.say(&say_now(&self.i18n, self.units_now(), &Said::new("pick-refused-no-boundary")));
            return;
        };
        let moved = self.zone_edit(|e| {
            let to = e.anchored_mm(was + delta_mm);
            e.move_boundary_of(zone, to)
        });
        if moved {
            let now = self.boundary_at(zone).unwrap_or(was);
            self.repick(pick_after_move(plan.pick, was, now));
        }
    }

    /// Picks `pick` (from the plan's left end; `None` the whole street) again, quietly, keeping the selected piece.
    fn repick(&self, pick: Option<(i32, i32)>) {
        let selected = self.view_now().selected;
        self.edit(|e| {
            match pick {
                Some((a, b)) => {
                    let (a, b) = (e.anchored_mm(a), e.anchored_mm(b));
                    let _ = e.pick_stretch(a, b);
                }
                None => e.pick_whole(),
            }
            e.select(selected);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_util_text_model::catalogue::Side;

    #[test]
    fn a_press_is_a_drag_only_after_a_few_pixels() {
        assert!(!is_boundary_drag(3.9) && !is_boundary_drag(-3.9));
        assert!(is_boundary_drag(4.0) && is_boundary_drag(-4.0) && is_boundary_drag(40.0));
        let g = press(PlanPress::Street { at_mm: 10_000 }, 100.0);
        assert_eq!(g, PlanGesture::Pending(PlanPress::Street { at_mm: 10_000 }, 100.0));
        assert!(!moved(&g, 103.9) && !moved(&g, 96.1));
        assert!(moved(&g, 104.0) && moved(&g, 96.0));
        assert!(moved(&PlanGesture::Picking { anchor_mm: 0 }, 100.0), "a drag begun stays one");
        let thing = press(PlanPress::Thing { thing: PlanThing::Curb { side: Side::Left, cell: 1 }, at_mm: 5_000 }, 10.0);
        assert!(!moved(&thing, 12.0));
    }

    #[test]
    fn a_boundary_is_kept_the_shortest_stretch_from_its_neighbours_and_snapped() {
        // A boundary at 20 m between one at 40 m and the street's start, on 60 m.
        assert_eq!(boundary_kept(&[40_000], 20_000, 60_000, 30_000), 30_000);
        assert_eq!(boundary_kept(&[40_000], 20_000, 60_000, 39_000), 35_000);
        assert_eq!(boundary_kept(&[40_000], 20_000, 60_000, -3_000), MIN_ZONE_MM);
        assert_eq!(boundary_kept(&[40_000], 20_000, 60_000, 12_340), 12_300);
        assert_eq!(boundary_kept(&[10_000, 19_000], 14_500, 60_000, 12_000), 14_500, "no room: it stays");
        assert_eq!(boundary_kept(&[], 20_000, 60_000, 58_000), 55_000);
    }

    #[test]
    fn a_handle_drag_keeps_the_other_end_and_a_boundary_drag_takes_the_pick_s_end_along() {
        assert_eq!(fixed_end(true, Some((10_000, 30_000)), 60_000), 30_000);
        assert_eq!(fixed_end(false, Some((10_000, 30_000)), 60_000), 10_000);
        assert_eq!(fixed_end(true, None, 60_000), 60_000, "the whole street's handles are at its ends");
        assert_eq!(fixed_end(false, None, 60_000), 0);
        assert_eq!(pick_after_move(Some((10_000, 30_000)), 10_000, 12_000), Some((12_000, 30_000)));
        assert_eq!(pick_after_move(Some((10_000, 30_000)), 30_000, 28_000), Some((10_000, 28_000)));
        assert_eq!(pick_after_move(Some((10_000, 30_000)), 40_000, 45_000), Some((10_000, 30_000)));
        assert_eq!(pick_after_move(None, 40_000, 45_000), None);
    }
}

#[cfg(test)]
mod pick_tests {
    use std::rc::Rc;

    use super::*;
    use crate::street::model::{Calming, Instance, Piece, PlanThing, Street, StreetExt, ZoneEnd, ZoneFrame, zoned};
    use crate::street::model::{CalmingKind, CalmingKindExt, Green, GreenKind, Stop, StopKind, TreeSize, Use};
    use crate::street::vm::add_menu::Item;
    use crate::street::vm::areas::NoAreas;
    use crate::street::vm::level::Level;
    use cityloom_util_ports_model::ports::{RecordingAnnouncer, test_ports_with_time};
    use cityloom_util_text_model::catalogue::{REGIONS, StreetClass};
    use cityloom_util_text_model::i18n::Locale;

    const LEN: i32 = 60_000;

    struct Rig {
        vm: Rc<StreetVm>,
        said: Rc<RecordingAnnouncer>,
    }

    fn rig_of(street: &Street, from_end: ZoneEnd) -> Rig {
        rig_in(street, from_end, Locale::En)
    }

    fn rig_in(street: &Street, from_end: ZoneEnd, locale: Locale) -> Rig {
        let region = REGIONS.iter().position(|r| r.drive_side == Side::Right).unwrap();
        let (ports, said, _, _) = test_ports_with_time();
        let editor = Editor::from_street(street, street, region).with_frame(Some(ZoneFrame { length_mm: LEN, from_end }));
        Rig { vm: StreetVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(locale), editor, None, std::rc::Rc::new(NoAreas)), said }
    }

    fn sample() -> Street {
        Street::sample(0, Side::Right)
    }

    /// The sample street divided at `starts` (anchored at `from_end`), drawn on a road `LEN` long; zone `i` has its last
    /// piece (the right sidewalk, so no taper is needed) widened by `widen[i]` mm.
    fn street(starts: &[i32], widen: &[i32], from_end: ZoneEnd) -> Street {
        let base = sample();
        let mut s = zoned(base.clone(), starts, LEN);
        for (zone, by) in s.zones.iter_mut().zip(widen) {
            if *by != 0 {
                let mut own = base.segments.clone();
                own.last_mut().expect("the sample has pieces").width_mm += by;
                zone.segments = Some(own);
            }
        }
        s.from_end = from_end;
        s.settled()
    }

    /// Three runs: 0 to 20 m, 20 m to 40 m (its right sidewalk 100 mm wider), 40 m to the end, counted from `from_end`.
    fn three_runs(from_end: ZoneEnd) -> Rig {
        rig_of(&street(&[0, 20_000, 40_000], &[0, 100, 0], from_end), from_end)
    }

    /// Each boundary's place on the plan.
    fn boundaries(r: &Rig) -> Vec<i32> {
        r.vm.view_now().plan.boundaries.iter().map(|b| b.at_mm).collect()
    }

    /// The things on the plan, `(thing, from, to)` from its left end.
    fn objects(r: &Rig) -> Vec<(PlanThing, i32, i32)> {
        r.vm.view_now().plan.objects.iter().map(|o| (o.thing, o.from_mm, o.to_mm)).collect()
    }

    /// Presses at `at_mm` (drawn at `at_mm / 100` px), moves to `to_mm` and lets go there.
    fn drag(r: &Rig, p: PlanPress, at_mm: i32, to_mm: i32) {
        let g = r.vm.plan_press(p, f64::from(at_mm) / 100.0);
        let g = r.vm.plan_move(&g, f64::from(to_mm) / 100.0, to_mm);
        r.vm.plan_release(g, to_mm);
    }

    #[test]
    fn alt_arrow_moves_the_boundary_at_the_picks_left_end_and_the_pick_follows_it() {
        for from_end in [ZoneEnd::First, ZoneEnd::Last] {
            let r = three_runs(from_end);
            r.vm.pick_run_at(30_000);
            assert_eq!(r.vm.picked(), Some((20_000, 40_000)), "{from_end:?}");
            r.said.take();
            r.vm.plan_key(PlanKey::NudgeBoundary(-1_000));
            assert_eq!(boundaries(&r), [19_000, 40_000], "{from_end:?}");
            assert_eq!(r.vm.picked(), Some((19_000, 40_000)), "{from_end:?}: the pick's left end follows its boundary");
            assert_eq!(r.said.take().len(), 1, "{from_end:?}: the move is announced");
            assert!(r.vm.view_now().can_undo);
        }
        // A pick whose left end is the street's end moves the boundary at its right end.
        let r = three_runs(ZoneEnd::First);
        r.vm.pick_stretch(0, 20_000);
        r.vm.plan_key(PlanKey::NudgeBoundary(10_000));
        assert_eq!(boundaries(&r), [30_000, 40_000]);
        assert_eq!(r.vm.picked(), Some((0, 30_000)));
        // The whole street has no boundary at either end: the reason is said and nothing moves.
        r.vm.pick_whole();
        r.said.take();
        r.vm.plan_key(PlanKey::NudgeBoundary(1_000));
        assert_eq!(boundaries(&r), [30_000, 40_000]);
        assert_eq!(r.said.take(), ["No stretch boundary at either end of the pick."]);
    }

    #[test]
    fn alt_arrow_says_the_boundary_s_move_from_the_plan_s_left_end_and_why_it_stops_in_the_words_of_stretches() {
        for from_end in [ZoneEnd::First, ZoneEnd::Last] {
            let r = three_runs(from_end);
            r.vm.pick_run_at(30_000);
            r.said.take();
            r.vm.plan_key(PlanKey::NudgeBoundary(-1_000));
            let said = r.said.take();
            assert!(said[0].contains("Move a change along the street to 19.0 m"), "{from_end:?}: {said:?}");
            // 10 m on twice: the second would leave the picked stretch 1 m long, short of 5 m.
            r.vm.plan_key(PlanKey::NudgeBoundary(10_000));
            r.said.take();
            r.vm.plan_key(PlanKey::NudgeBoundary(10_000));
            assert_eq!(boundaries(&r), [29_000, 40_000], "{from_end:?}");
            assert_eq!(r.said.take(), ["A stretch must be at least 5.0 m long."], "{from_end:?}");
        }
        let r = rig_in(&street(&[0, 20_000, 40_000], &[0, 100, 0], ZoneEnd::First), ZoneEnd::First, Locale::FrCa);
        r.vm.pick_run_at(30_000);
        r.vm.plan_key(PlanKey::NudgeBoundary(10_000));
        r.said.take();
        r.vm.plan_key(PlanKey::NudgeBoundary(10_000));
        assert_eq!(r.said.take(), ["Un tronçon doit mesurer au moins 5,0\u{a0}m."]);
    }

    /// Right-hand traffic: sidewalk, a bus lane each way against the curbs, sidewalk; so each side has a stops row.
    fn bus_street() -> Street {
        let piece = |id: &str, width_mm, direction| Piece {
            kind: cityloom_util_text_model::catalogue::kind_index(id).unwrap(),
            width_mm,
            direction,
            variants: Vec::new(),
        };
        Street::imported(
            StreetClass::Local,
            Side::Right,
            &[piece("sidewalk", 3000, None), piece("bus", 3300, Some(1)), piece("bus", 3300, Some(0)), piece("sidewalk", 3000, None)],
        )
    }

    #[test]
    fn picking_a_stretch_chooses_the_free_stretch_at_its_start_so_adding_a_stop_lands_there() {
        let stop_mm = crate::standards::model::stop_min_mm();
        let table_mm = CalmingKind::Table.default_mm();
        for from_end in [ZoneEnd::First, ZoneEnd::Last] {
            let r = rig_of(&bus_street(), from_end);
            assert!(r.vm.pick_stretch(20_000, 40_000));
            assert!(r.vm.add_item(Item::Stop(StopKind::Curb)), "{from_end:?}");
            assert!(r.vm.add_item(Item::Calming(CalmingKind::Table)), "{from_end:?}");
            let things = objects(&r);
            assert!(
                things.iter().any(|&(t, from, to)| matches!(t, PlanThing::Stop { side: Side::Right, .. }) && (from, to) == (20_000, 20_000 + stop_mm)),
                "{from_end:?}: {things:?}"
            );
            assert!(
                things.iter().any(|&(t, from, to)| matches!(t, PlanThing::Calming { .. }) && (from, to) == (20_000, 20_000 + table_mm)),
                "{from_end:?}: {things:?}"
            );
        }
    }

    #[test]
    fn a_change_that_missed_a_stretch_says_where() {
        // The middle run has no parking on its first side.
        let mut s = zoned(sample(), &[0, 20_000, 40_000], LEN);
        let mut middle = s.segments.clone();
        middle.remove(1);
        s.zones[1].segments = Some(middle);
        let r = rig_of(&s, ZoneEnd::First);
        let parking = r.vm.view_now().segments[1].uid;
        r.vm.select(Some(parking));
        r.said.take();
        assert!(r.vm.apply(|e| e.set_width(parking, 2_600)));
        let said = r.said.take();
        assert_eq!(said.len(), 1, "one announcement: {said:?}");
        assert!(said[0].starts_with("Resize parking. "), "{said:?}");
        assert!(said[0].ends_with(" Not changed from 20.0 m to 40.0 m: that stretch has no parking."), "{said:?}");
        // An edit that reached every run says nothing more.
        let sidewalk = r.vm.view_now().segments[0].uid;
        r.vm.select(Some(sidewalk));
        r.said.take();
        assert!(r.vm.apply(|e| e.set_width(sidewalk, 3_000)));
        assert!(!r.said.take()[0].contains("Not changed"));
    }

    #[test]
    fn a_press_then_release_without_moving_picks_the_run_and_announces_it() {
        let r = three_runs(ZoneEnd::First);
        let g = r.vm.plan_press(PlanPress::Street { at_mm: 30_000 }, 300.0);
        let g = r.vm.plan_move(&g, 302.0, 30_200);
        assert!(matches!(g, PlanGesture::Pending(..)), "{g:?}: under the threshold it is still a press");
        r.vm.plan_release(g, 30_200);
        assert_eq!(r.vm.picked(), Some((20_000, 40_000)));
        assert_eq!(r.said.take(), ["From 20.0 m to 40.0 m, 20.0 m long: sidewalk on the right 3.4 m wide."]);
        // A run as long as the street is the whole street.
        let plain = rig_of(&sample(), ZoneEnd::First);
        drag(&plain, PlanPress::Street { at_mm: 30_000 }, 30_000, 30_000);
        assert_eq!(plain.vm.picked(), None);
        assert_eq!(plain.said.take(), ["The whole street, 60.0 m long."]);
    }

    #[test]
    fn a_drag_picks_from_press_to_release_in_left_positions_on_a_street_anchored_at_its_last_end() {
        let r = rig_of(&sample(), ZoneEnd::Last);
        let g = r.vm.plan_press(PlanPress::Street { at_mm: 10_000 }, 100.0);
        let g = r.vm.plan_move(&g, 300.0, 30_000);
        assert_eq!(g, PlanGesture::Picking { anchor_mm: 10_000 });
        assert_eq!(r.vm.picked(), None, "nothing is picked until the drag ends");
        r.vm.plan_release(g, 30_000);
        assert_eq!(r.vm.picked(), Some((10_000, 30_000)));
        assert_eq!(r.vm.read(|e| e.pick()), crate::street::model::Pick::Stretch { from_mm: 30_000, to_mm: 50_000 }, "anchored at the far end");
        assert_eq!(r.said.take(), ["From 10.0 m to 30.0 m, 20.0 m long."]);
        // Dragged leftwards, from 45 m to 25 m.
        drag(&r, PlanPress::Street { at_mm: 45_000 }, 45_000, 25_000);
        assert_eq!(r.vm.picked(), Some((25_000, 45_000)));
    }

    #[test]
    fn dragging_a_handle_moves_that_end_only() {
        let r = rig_of(&sample(), ZoneEnd::First);
        assert!(r.vm.pick_stretch(10_000, 30_000));
        let g = r.vm.plan_press(PlanPress::Handle { left: false }, 300.0);
        let g = r.vm.plan_move(&g, 360.0, 36_000);
        assert_eq!(g, PlanGesture::Handle { fixed_mm: 10_000 });
        r.vm.plan_release(g, 36_000);
        assert_eq!(r.vm.picked(), Some((10_000, 36_000)));
        r.said.take();
        // The left handle, let go within 5 m of the street's end, takes the pick to the end.
        drag(&r, PlanPress::Handle { left: true }, 10_000, 4_000);
        assert_eq!(r.vm.picked(), Some((0, 36_000)));
        assert_eq!(r.said.take(), ["From 0.0 m to 36.0 m, 36.0 m long."]);
        // A handle pressed and let go without moving changes nothing and says nothing.
        let g = r.vm.plan_press(PlanPress::Handle { left: true }, 0.0);
        r.vm.plan_release(g, 0);
        assert_eq!(r.vm.picked(), Some((0, 36_000)));
        assert!(r.said.take().is_empty());
    }

    #[test]
    fn a_too_short_pick_says_why_and_keeps_the_pick() {
        let r = rig_of(&sample(), ZoneEnd::First);
        assert!(r.vm.pick_stretch(20_000, 40_000));
        r.said.take();
        assert!(!r.vm.pick_stretch(10_000, 12_000));
        assert_eq!(r.said.take(), ["A stretch must be at least 5.0 m long."]);
        assert_eq!(r.vm.picked(), Some((20_000, 40_000)));
        drag(&r, PlanPress::Street { at_mm: 10_000 }, 10_000, 13_000);
        assert_eq!(r.said.take(), ["A stretch must be at least 5.0 m long."]);
        assert_eq!(r.vm.picked(), Some((20_000, 40_000)));
    }

    #[test]
    fn shift_arrows_extend_the_pick_from_the_point_and_escape_picks_the_whole_street() {
        let r = rig_of(&sample(), ZoneEnd::First);
        r.vm.plan_key(PlanKey::To(false));
        for _ in 0..10 {
            r.vm.plan_key(PlanKey::Move(1_000));
        }
        assert_eq!(r.vm.plan_point(), 10_000);
        assert!(r.said.take().is_empty(), "moving the point picks nothing");
        for _ in 0..10 {
            r.vm.plan_key(PlanKey::Extend(1_000));
        }
        assert_eq!(r.vm.plan_point(), 20_000);
        assert_eq!(r.vm.picked(), Some((10_000, 20_000)));
        assert_eq!(r.said.take().last().map(String::as_str), Some("From 10.0 m to 20.0 m, 10.0 m long."));
        for _ in 0..3 {
            r.vm.plan_key(PlanKey::Extend(-1_000));
        }
        assert_eq!(r.vm.picked(), Some((10_000, 17_000)), "from where the extension started");
        // Moving the point starts the next extension from where it lands.
        r.vm.plan_key(PlanKey::Move(5_000));
        r.vm.plan_key(PlanKey::Extend(10_000));
        assert_eq!(r.vm.picked(), Some((22_000, 32_000)));
        r.vm.plan_key(PlanKey::ExtendTo(true));
        assert_eq!((r.vm.picked(), r.vm.plan_point()), (Some((22_000, LEN)), LEN));
        r.vm.plan_key(PlanKey::Move(1_000));
        assert_eq!(r.vm.plan_point(), LEN, "the point stays on the street");
        r.said.take();
        r.vm.plan_key(PlanKey::PickWhole);
        assert_eq!(r.vm.picked(), None);
        assert_eq!(r.said.take(), ["The whole street, 60.0 m long."]);
        // Anchored at the last end, the keys still go left to right on the plan.
        let r = rig_of(&sample(), ZoneEnd::Last);
        r.vm.plan_key(PlanKey::Move(10_000));
        r.vm.plan_key(PlanKey::Extend(10_000));
        assert_eq!(r.vm.picked(), Some((10_000, 20_000)));
        assert_eq!(r.vm.read(|e| e.pick()), crate::street::model::Pick::Stretch { from_mm: 40_000, to_mm: 50_000 });
        r.vm.plan_key(PlanKey::PickRun);
        assert_eq!(r.vm.picked(), None, "the run at the point is the whole street");
    }

    #[test]
    fn pressing_a_thing_selects_its_cell_and_opens_its_level() {
        let s = Street {
            from_end: ZoneEnd::First,
            length_mm: Some(LEN),
            curb: vec![Instance { side: Side::Left, from_mm: 10_000, length_mm: 6_000, use_: Use::Parking }],
            calming: vec![Calming { from_mm: 30_000, length_mm: 7_000, kind: CalmingKind::Table, first: None }],
            ..sample()
        };
        let r = rig_of(&s, ZoneEnd::First);
        assert_eq!(r.vm.level(), Level::Street);
        let things = objects(&r);
        let (parking, calming) = (things[0].0, things[1].0);
        let PlanThing::Curb { side: Side::Left, cell } = parking else { panic!("{things:?}") };
        let g = r.vm.plan_press(PlanPress::Thing { thing: parking, at_mm: 12_000 }, 120.0);
        assert_eq!(r.vm.level(), Level::Curb);
        assert_eq!(r.vm.view_now().curb.sides.iter().find(|s| s.side == Side::Left).and_then(|s| s.selected), Some(cell));
        assert_eq!(r.said.take().len(), 1, "the chosen use is announced, as on its row");
        r.vm.plan_release(g, 12_000);
        assert!(r.said.take().is_empty(), "a click chooses, nothing more");
        r.vm.plan_press(PlanPress::Thing { thing: calming, at_mm: 31_000 }, 310.0);
        assert_eq!(r.vm.level(), Level::Calming);
        assert!(r.vm.view_now().calming_strip.selected.is_some());
        // A drag of a thing moves it through its row's drag, one undoable step.
        let revisions = r.vm.view_now().revisions.len();
        drag(&r, PlanPress::Thing { thing: parking, at_mm: 12_000 }, 12_000, 15_000);
        assert_eq!(objects(&r)[0].1..objects(&r)[0].2, 13_000..19_000);
        assert_eq!(r.vm.view_now().revisions.len(), revisions + 1);
        // Anchored at the last end, the use lies at 44 m to 50 m on the plan and moves rightward with the pointer.
        let r = rig_of(&Street { from_end: ZoneEnd::Last, ..s }, ZoneEnd::Last);
        let (parking, from, to) = objects(&r).into_iter().find(|o| matches!(o.0, PlanThing::Curb { .. })).unwrap();
        assert_eq!((from, to), (44_000, 50_000));
        drag(&r, PlanPress::Thing { thing: parking, at_mm: 45_000 }, 45_000, 48_000);
        let (_, from, to) = objects(&r).into_iter().find(|o| matches!(o.0, PlanThing::Curb { .. })).unwrap();
        assert_eq!((from, to), (47_000, 53_000));
        assert_eq!(r.vm.read(|e| e.snapshot().curb[0].from_mm), 7_000, "anchored, from the last end");
    }

    /// A street with a parking lane on each side, so a curbside row on each.
    fn parking_both_sides() -> Street {
        let piece = |id: &str, width_mm, direction| Piece {
            kind: cityloom_util_text_model::catalogue::kind_index(id).unwrap(),
            width_mm,
            direction,
            variants: Vec::new(),
        };
        Street::imported(
            StreetClass::Local,
            Side::Right,
            &[
                piece("sidewalk", 2000, None),
                piece("parking", 2400, None),
                piece("travel", 3300, Some(1)),
                piece("travel", 3300, Some(0)),
                piece("parking", 2400, None),
                piece("sidewalk", 2000, None),
            ],
        )
    }

    #[test]
    fn a_press_on_the_empty_lane_of_a_side_outside_the_pick_picks_the_run_and_chooses_that_side_s_free_stretch_at_its_start() {
        for from_end in [ZoneEnd::First, ZoneEnd::Last] {
            let mut s = parking_both_sides();
            // A second run from 30 m on the plan (the right sidewalk 100 mm wider there).
            let mut own = s.segments.clone();
            own.last_mut().unwrap().width_mm += 100;
            s = zoned(s, &[0, 30_000], LEN);
            s.zones[if from_end == ZoneEnd::First { 1 } else { 0 }].segments = Some(own);
            s.from_end = from_end;
            let r = rig_of(&s.settled(), from_end);
            assert_eq!(boundaries(&r), [30_000], "{from_end:?}");
            // A stretch picked elsewhere, so the press below falls outside the pick.
            assert!(r.vm.pick_stretch(5_000, 15_000));
            r.said.take();
            // The side away from traffic (the left) is the lane above the bands.
            let g = r.vm.plan_press(PlanPress::Lane { side: Side::Left, at_mm: 40_000 }, 400.0);
            r.vm.plan_release(g, 40_000);
            assert_eq!(r.vm.picked(), Some((30_000, LEN)), "{from_end:?}: the run there, as a click on the street");
            assert_eq!(r.vm.level(), Level::Curb, "{from_end:?}: its curbside is shown");
            let v = r.vm.view_now();
            let left = v.curb.sides.iter().find(|s| s.side == Side::Left).expect("a curbside on the left");
            let cell = &left.cells[left.selected.expect("a cell chosen on the left")];
            let at = if from_end == ZoneEnd::First { 30_000 } else { LEN - 30_000 - 1 };
            assert!(cell.instance.is_none() && cell.from_mm <= at && at < cell.to_mm, "{from_end:?}: the free stretch at the pick's start");
            assert_eq!(r.said.take().len(), 2, "{from_end:?}: the pick, then the chosen stretch");
            // What is added there starts at the pick's left end.
            assert!(r.vm.add_curb(Use::Parking, 6_000), "{from_end:?}");
            let use_ = objects(&r).into_iter().find(|o| matches!(o.0, PlanThing::Curb { side: Side::Left, .. })).expect("the use");
            assert_eq!((use_.1, use_.2), (30_000, 36_000), "{from_end:?}");
            // A drag from a lane picks a stretch, as from the street.
            drag(&r, PlanPress::Lane { side: Side::Right, at_mm: 5_000 }, 5_000, 15_000);
            assert_eq!(r.vm.picked(), Some((5_000, 15_000)), "{from_end:?}");
        }
    }

    #[test]
    fn a_lane_press_inside_the_pick_keeps_it_and_only_chooses_that_side() {
        for from_end in [ZoneEnd::First, ZoneEnd::Last] {
            let mut s = parking_both_sides();
            s.from_end = from_end;
            let r = rig_of(&s, from_end);
            // A stretch picked in the middle of the street's one run.
            assert!(r.vm.pick_stretch(40_000, 50_000));
            let g = r.vm.plan_press(PlanPress::Lane { side: Side::Left, at_mm: 45_000 }, 450.0);
            r.vm.plan_release(g, 45_000);
            assert_eq!(r.vm.picked(), Some((40_000, 50_000)), "{from_end:?}: the pick stays");
            assert_eq!(r.vm.level(), Level::Curb, "{from_end:?}");
            assert!(r.vm.add_curb(Use::Parking, 6_000), "{from_end:?}");
            let use_ = objects(&r).into_iter().find(|o| matches!(o.0, PlanThing::Curb { side: Side::Left, .. })).expect("the use");
            assert_eq!((use_.1, use_.2), (40_000, 46_000), "{from_end:?}: at the stretch's start, on the side pressed");
            // The whole street picked: a press anywhere is inside it, and the left end is its start.
            r.vm.pick_whole();
            let g = r.vm.plan_press(PlanPress::Lane { side: Side::Right, at_mm: 20_000 }, 200.0);
            r.vm.plan_release(g, 20_000);
            assert_eq!(r.vm.picked(), None, "{from_end:?}");
            let v = r.vm.view_now();
            let right = v.curb.sides.iter().find(|s| s.side == Side::Right).expect("a curbside on the right");
            let cell = &right.cells[right.selected.expect("a cell chosen on the right")];
            let at = if from_end == ZoneEnd::First { 0 } else { LEN - 1 };
            assert!(cell.from_mm <= at && at < cell.to_mm, "{from_end:?}: the free stretch at the street's left end");
            // Outside the pick, the run there is picked, as before.
            assert!(r.vm.pick_stretch(40_000, 50_000));
            let g = r.vm.plan_press(PlanPress::Lane { side: Side::Left, at_mm: 10_000 }, 100.0);
            r.vm.plan_release(g, 10_000);
            assert_eq!(r.vm.picked(), None, "{from_end:?}: the street's one run");
        }
    }

    #[test]
    fn the_street_step_of_the_path_picks_the_whole_street() {
        let r = rig_of(&sample(), ZoneEnd::First);
        assert!(r.vm.pick_stretch(20_000, 40_000));
        r.said.take();
        r.vm.show_level(Level::Street);
        assert_eq!(r.vm.picked(), None);
        assert_eq!(r.said.take(), ["The whole street, 60.0 m long."]);
    }

    #[test]
    fn undo_and_redo_say_so_when_they_moved_the_pick() {
        let r = rig_of(&sample(), ZoneEnd::First);
        assert!(r.vm.pick_stretch(10_000, 30_000));
        let uid = r.vm.view_now().segments[0].uid;
        assert!(r.vm.apply(|e| e.set_width(uid, 4_000)));
        r.said.take();
        assert!(r.vm.undo());
        assert!(!r.said.take()[0].contains("From"), "the pick did not move");
        assert!(r.vm.pick_stretch(12_000, 50_000));
        r.said.take();
        // The boundary at 10 m comes back within 5 m of the pick's start, which snaps to it.
        assert!(r.vm.redo());
        assert_eq!(r.vm.picked(), Some((10_000, 50_000)));
        let said = r.said.take();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("Redone."), "{said:?}");
        assert!(said[0].ends_with(" From 10.0 m to 50.0 m, 40.0 m long."), "{said:?}");
    }

    #[test]
    fn an_edit_with_nothing_selected_that_missed_a_stretch_still_says_where() {
        let mut s = zoned(sample(), &[0, 20_000, 40_000], LEN);
        let mut middle = s.segments.clone();
        middle.remove(1);
        s.zones[1].segments = Some(middle);
        let r = rig_of(&s, ZoneEnd::First);
        let parking = r.vm.view_now().segments[1].uid;
        assert_eq!(r.vm.view_now().selected, None);
        assert!(r.vm.apply(|e| e.set_width(parking, 2_600)));
        let said = r.said.take();
        assert!(said[0].ends_with(" Not changed from 20.0 m to 40.0 m: that stretch has no parking."), "{said:?}");
    }

    #[test]
    fn a_boundary_dragged_on_the_plan_moves_once_and_takes_the_pick_s_end_along_when_let_go() {
        let r = three_runs(ZoneEnd::First);
        r.vm.pick_run_at(30_000);
        let uid = r.vm.view_now().segments[0].uid;
        r.vm.select(Some(uid));
        let revisions = r.vm.view_now().revisions.len();
        r.said.take();
        let g = r.vm.plan_press(PlanPress::Boundary { zone: 1 }, 200.0);
        let g = r.vm.plan_move(&g, 230.0, 23_000);
        assert_eq!(g, PlanGesture::Boundary { zone: 1, at_mm: 20_000, pick: Some((20_000, 40_000)) });
        let g = r.vm.plan_move(&g, 250.0, 25_000);
        assert_eq!(boundaries(&r), [25_000, 40_000], "shown as it goes");
        assert_eq!((r.vm.picked(), r.vm.view_now().selected), (Some((20_000, 40_000)), Some(uid)), "the pick and the piece stay while it lasts");
        assert!(r.said.take().is_empty(), "quiet while it lasts");
        r.vm.plan_release(g, 25_000);
        assert_eq!(boundaries(&r), [25_000, 40_000]);
        assert_eq!(r.vm.view_now().revisions.len(), revisions + 1, "one revision");
        assert_eq!(r.vm.picked(), Some((25_000, 40_000)), "the pick's end on the boundary followed it");
        assert_eq!(r.vm.view_now().selected, Some(uid));
        assert_eq!(r.said.take().len(), 1, "the move is announced once");
        // Given up half way, everything is as it was.
        let g = r.vm.plan_press(PlanPress::Boundary { zone: 2 }, 400.0);
        let g = r.vm.plan_move(&g, 450.0, 45_000);
        assert_eq!(boundaries(&r), [25_000, 45_000]);
        r.vm.plan_cancel(g);
        assert_eq!(boundaries(&r), [25_000, 40_000]);
        assert_eq!((r.vm.picked(), r.vm.view_now().selected), (Some((25_000, 40_000)), Some(uid)));
        assert_eq!(r.vm.view_now().revisions.len(), revisions + 1);
        assert!(r.said.take().is_empty());
    }

    #[test]
    fn a_boundary_dragged_past_its_neighbour_stops_the_shortest_stretch_from_it() {
        for from_end in [ZoneEnd::First, ZoneEnd::Last] {
            // Boundaries at 20 m and 40 m on the plan, whichever end is anchored.
            let r = three_runs(from_end);
            // The boundary at 20 m starts the second zone from the first end, the third from the last.
            let zone = if from_end == ZoneEnd::First { 1 } else { 2 };
            let at = |r: &Rig| boundaries(r)[0];
            assert_eq!(at(&r), 20_000);
            let g = r.vm.plan_press(PlanPress::Boundary { zone }, 200.0);
            let g = r.vm.plan_move(&g, 210.0, 21_000);
            let g = r.vm.plan_move(&g, 380.0, 38_000);
            assert_eq!(at(&r), 35_000, "{from_end:?}: kept 5 m from the next boundary");
            let g = r.vm.plan_move(&g, 10.0, 1_000);
            assert_eq!(at(&r), MIN_ZONE_MM, "{from_end:?}: kept 5 m from the street's end");
            let g = r.vm.plan_move(&g, 123.4, 12_340);
            assert_eq!(at(&r), 12_300, "{from_end:?}: snapped");
            r.vm.plan_release(g, 50_000);
            assert_eq!(boundaries(&r).len(), 2);
            assert_eq!(at(&r), 35_000, "{from_end:?}: let go past the next boundary");
        }
    }

    #[test]
    fn the_point_speaks_where_it_is_while_it_moves_alone_and_the_pick_once_one_is_made() {
        let r = rig_of(&sample(), ZoneEnd::First);
        let text = || r.vm.plan_point_text();
        assert_eq!(text(), "The whole street, 60.0 m long.", "at first the whole street is picked");
        r.vm.plan_key(PlanKey::Move(10_000));
        assert_eq!(text(), "At 10.0 m");
        // An extension under the shortest stretch picks nothing yet: the point says where it is.
        r.vm.plan_key(PlanKey::Extend(3_000));
        assert_eq!(text(), "At 13.0 m");
        r.vm.plan_key(PlanKey::Extend(2_000));
        assert_eq!(text(), "From 10.0 m to 15.0 m, 5.0 m long.");
        // Shrunk back under the shortest stretch, the pick stays as it was and the point says where it is.
        r.vm.plan_key(PlanKey::Extend(-1_000));
        assert_eq!((r.vm.picked(), text()), (Some((10_000, 15_000)), "At 14.0 m".to_string()));
        // A pick by the pointer says the pick again.
        r.vm.pick_run_at(30_000);
        assert_eq!(text(), "The whole street, 60.0 m long.");
    }

    #[test]
    fn a_keyboard_extension_says_nothing_until_it_is_long_enough_to_pick() {
        let r = rig_of(&sample(), ZoneEnd::First);
        r.vm.plan_key(PlanKey::Move(10_000));
        for _ in 0..4 {
            r.vm.plan_key(PlanKey::Extend(1_000));
        }
        assert_eq!((r.vm.plan_point(), r.vm.picked()), (14_000, None));
        assert!(r.said.take().is_empty());
        r.vm.plan_key(PlanKey::Extend(1_000));
        assert_eq!(r.vm.picked(), Some((10_000, 15_000)));
        assert_eq!(r.said.take(), ["From 10.0 m to 15.0 m, 5.0 m long."]);
    }

    #[test]
    fn with_the_whole_street_picked_a_stop_is_added_at_the_left_end_of_its_free_stretch_whichever_end_is_anchored() {
        let stop_mm = crate::standards::model::stop_min_mm();
        for from_end in [ZoneEnd::First, ZoneEnd::Last] {
            let r = rig_of(&bus_street(), from_end);
            r.vm.select_stop(Side::Right, 0);
            assert!(r.vm.add_stop(StopKind::Curb, stop_mm), "{from_end:?}");
            let stop = objects(&r).into_iter().find(|o| matches!(o.0, PlanThing::Stop { .. })).unwrap();
            assert_eq!((stop.1, stop.2), (0, stop_mm), "{from_end:?}: as a stretch picked from the left end would");
        }
    }

    /// The sample street `LEN` long, anchored at `from_end`, with a stop at 30 m to 42 m on the right, a raised table at
    /// 20 m to 27 m and a tree at 45 m to 46 m, each counted from `from_end`.
    fn with_things(from_end: ZoneEnd) -> Street {
        Street {
            from_end,
            length_mm: Some(LEN),
            stops: vec![Stop { side: Side::Right, from_mm: 30_000, length_mm: 12_000, kind: StopKind::Curb, shelter: false, name: None }],
            calming: vec![Calming { from_mm: 20_000, length_mm: 7_000, kind: CalmingKind::Table, first: None }],
            green: vec![Green { kind: GreenKind::Tree, from_mm: 45_000, length_mm: 1_000, offset_mm: 1_500, width_mm: 1_000, size: Some(TreeSize::M) }],
            ..sample()
        }
    }

    fn is_stop(t: PlanThing) -> bool {
        matches!(t, PlanThing::Stop { .. })
    }

    fn is_calming(t: PlanThing) -> bool {
        matches!(t, PlanThing::Calming { .. })
    }

    fn is_green(t: PlanThing) -> bool {
        matches!(t, PlanThing::Green { .. })
    }

    /// The one thing on the plan that `is` says, `(thing, from, to)` from the plan's left end.
    fn thing(r: &Rig, is: fn(PlanThing) -> bool) -> (PlanThing, i32, i32) {
        let things = objects(r);
        let mut found = things.iter().copied().filter(|o| is(o.0));
        let one = found.next().unwrap_or_else(|| panic!("no such thing: {things:?}"));
        assert!(found.next().is_none(), "one such thing: {things:?}");
        one
    }

    /// Where the thing `is` says lies on the plan.
    fn span(r: &Rig, is: fn(PlanThing) -> bool) -> (i32, i32) {
        let (_, from, to) = thing(r, is);
        (from, to)
    }

    fn revisions(r: &Rig) -> usize {
        r.vm.view_now().revisions.len()
    }

    /// Drags the thing `is` says, which lies at `from_mm` on a street anchored at its first end, pressed at `grab_mm`:
    /// begun 1 m on, it is a drag of that thing from where it lies; 2 m on, it lies 2 m on, quietly, with no revision;
    /// let go there, it is kept as one revision, announced once; dragged 2 m more and given up, it is back, with no
    /// revision and nothing said.
    fn dragged_quietly_kept_once_or_put_back(is: fn(PlanThing) -> bool, from_mm: i32, length_mm: i32, grab_mm: i32) {
        let r = rig_of(&with_things(ZoneEnd::First), ZoneEnd::First);
        let (t, from, to) = thing(&r, is);
        assert_eq!((from, to), (from_mm, from_mm + length_mm));
        let px = |mm: i32| f64::from(mm) / 100.0;
        let press = PlanPress::Thing { thing: t, at_mm: grab_mm };
        let g = r.vm.plan_press(press, px(grab_mm));
        r.said.take();
        let before = revisions(&r);
        // Begun.
        let g = r.vm.plan_move(&g, px(grab_mm + 1_000), grab_mm + 1_000);
        assert_eq!(g, PlanGesture::Thing { thing: t, from_mm, grab_mm });
        // Moved: it follows the pointer, shown and not said.
        let g = r.vm.plan_move(&g, px(grab_mm + 2_000), grab_mm + 2_000);
        let moved = (from_mm + 2_000, from_mm + 2_000 + length_mm);
        assert_eq!(span(&r, is), moved, "it follows the pointer");
        assert!(r.said.take().is_empty(), "quiet while it lasts");
        assert_eq!(revisions(&r), before, "no revision while it lasts");
        // Kept as one edit.
        r.vm.plan_release(g, grab_mm + 2_000);
        assert_eq!(span(&r, is), moved, "kept where it was let go");
        assert_eq!(revisions(&r), before + 1, "one revision");
        assert_eq!(r.said.take().len(), 1, "the move is announced once");
        // Given up halfway: put back.
        let grab = grab_mm + 2_000;
        let press = PlanPress::Thing { thing: thing(&r, is).0, at_mm: grab };
        let g = r.vm.plan_press(press, px(grab));
        r.said.take();
        let g = r.vm.plan_move(&g, px(grab + 1_000), grab + 1_000);
        let g = r.vm.plan_move(&g, px(grab + 2_000), grab + 2_000);
        assert_eq!(span(&r, is), (moved.0 + 2_000, moved.1 + 2_000), "it follows the pointer again");
        r.vm.plan_cancel(g);
        assert_eq!(span(&r, is), moved, "back where it was");
        assert_eq!(revisions(&r), before + 1, "no new revision");
        assert!(r.said.take().is_empty(), "nothing said");
    }

    #[test]
    fn a_stop_dragged_on_the_plan_follows_the_pointer_quietly_and_is_kept_as_one_edit_or_put_back() {
        dragged_quietly_kept_once_or_put_back(is_stop, 30_000, 12_000, 31_000);
    }

    #[test]
    fn a_raised_element_dragged_on_the_plan_follows_the_pointer_quietly_and_is_kept_as_one_edit_or_put_back() {
        dragged_quietly_kept_once_or_put_back(is_calming, 20_000, 7_000, 21_000);
    }

    #[test]
    fn a_planting_dragged_on_the_plan_follows_the_pointer_quietly_and_is_kept_as_one_edit_or_put_back() {
        dragged_quietly_kept_once_or_put_back(is_green, 45_000, 1_000, 45_500);
    }

    #[test]
    fn a_second_drag_while_a_stop_a_raised_element_or_a_planting_is_dragged_is_refused_with_its_row_s_reason() {
        let cases: [(fn(PlanThing) -> bool, i32, &str); 3] = [
            (is_stop, 31_000, "Finish the drag before changing the stops."),
            (is_calming, 21_000, "Finish the drag before changing the raised tables."),
            (is_green, 45_500, "Finish the drag before changing the trees and planting."),
        ];
        let px = |mm: i32| f64::from(mm) / 100.0;
        for (is, grab, reason) in cases {
            let r = rig_of(&with_things(ZoneEnd::First), ZoneEnd::First);
            let before = revisions(&r);
            let (t, from, to) = thing(&r, is);
            let first = r.vm.plan_press(PlanPress::Thing { thing: t, at_mm: grab }, px(grab));
            let first = r.vm.plan_move(&first, px(grab + 1_000), grab + 1_000);
            let first = r.vm.plan_move(&first, px(grab + 2_000), grab + 2_000);
            assert!(matches!(first, PlanGesture::Thing { .. }), "{reason}: {first:?}");
            let moved = (from + 2_000, to + 2_000);
            assert_eq!(span(&r, is), moved, "{reason}");
            r.said.take();
            // The same thing pressed again and moved past the threshold, while the first drag lasts.
            let again = grab + 2_000;
            let second = r.vm.plan_press(PlanPress::Thing { thing: t, at_mm: again }, px(again));
            let second = r.vm.plan_move(&second, px(again + 1_000), again + 1_000);
            assert_eq!(second, PlanGesture::Refused, "{reason}");
            assert_eq!(r.said.take(), [reason]);
            assert_eq!(span(&r, is), moved, "{reason}: the refused drag moves nothing");
            r.vm.plan_release(second, again + 1_000);
            assert_eq!(span(&r, is), moved, "{reason}: letting go of the refused drag changes nothing");
            assert_eq!(revisions(&r), before, "{reason}: no revision yet");
            assert!(r.said.take().is_empty(), "{reason}: nothing more said");
            // The first drag still ends as one edit.
            r.vm.plan_release(first, grab + 2_000);
            assert_eq!(span(&r, is), moved, "{reason}");
            assert_eq!(revisions(&r), before + 1, "{reason}: the first drag is kept as one revision");
        }
    }

    #[test]
    fn a_boundary_pressed_while_a_thing_is_dragged_is_refused_and_says_why() {
        let s = Street {
            calming: vec![Calming { from_mm: 5_000, length_mm: 7_000, kind: CalmingKind::Table, first: None }],
            ..street(&[0, 20_000, 40_000], &[0, 100, 0], ZoneEnd::First)
        };
        let r = rig_of(&s, ZoneEnd::First);
        assert_eq!(boundaries(&r), [20_000, 40_000]);
        let before = revisions(&r);
        let (t, from, to) = thing(&r, is_calming);
        assert_eq!((from, to), (5_000, 12_000));
        let table = r.vm.plan_press(PlanPress::Thing { thing: t, at_mm: 6_000 }, 60.0);
        let table = r.vm.plan_move(&table, 70.0, 7_000);
        let table = r.vm.plan_move(&table, 80.0, 8_000);
        assert!(matches!(table, PlanGesture::Thing { .. }), "{table:?}");
        assert_eq!(span(&r, is_calming), (7_000, 14_000));
        r.said.take();
        let g = r.vm.plan_press(PlanPress::Boundary { zone: 1 }, 200.0);
        let g = r.vm.plan_move(&g, 230.0, 23_000);
        assert_eq!(g, PlanGesture::Refused);
        assert_eq!(r.said.take(), ["Finish the drag before changing the street."]);
        assert_eq!(boundaries(&r), [20_000, 40_000], "the boundary stays");
        let g = r.vm.plan_move(&g, 250.0, 25_000);
        assert_eq!(boundaries(&r), [20_000, 40_000], "the boundary stays as the pointer moves on");
        r.vm.plan_release(g, 25_000);
        assert_eq!(boundaries(&r), [20_000, 40_000], "the boundary stays once let go");
        assert!(r.said.take().is_empty(), "nothing more said");
        assert_eq!(revisions(&r), before);
        // The table's drag still ends as one edit.
        r.vm.plan_release(table, 8_000);
        assert_eq!(span(&r, is_calming), (7_000, 14_000));
        assert_eq!(revisions(&r), before + 1);
    }

    #[test]
    fn on_a_street_anchored_at_its_last_end_a_stop_a_raised_element_and_a_planting_move_with_the_pointer() {
        let r = rig_of(&with_things(ZoneEnd::Last), ZoneEnd::Last);
        assert_eq!(span(&r, is_stop), (18_000, 30_000));
        assert_eq!(span(&r, is_calming), (33_000, 40_000));
        assert_eq!(span(&r, is_green), (14_000, 15_000));
        drag(&r, PlanPress::Thing { thing: thing(&r, is_stop).0, at_mm: 19_000 }, 19_000, 21_000);
        assert_eq!(span(&r, is_stop), (20_000, 32_000), "the stop moves rightward on the plan");
        drag(&r, PlanPress::Thing { thing: thing(&r, is_calming).0, at_mm: 34_000 }, 34_000, 36_000);
        assert_eq!(span(&r, is_calming), (35_000, 42_000), "the table moves rightward on the plan");
        drag(&r, PlanPress::Thing { thing: thing(&r, is_green).0, at_mm: 14_500 }, 14_500, 16_500);
        assert_eq!(span(&r, is_green), (16_000, 17_000), "the tree moves rightward on the plan");
        let s = r.vm.read(|e| e.snapshot());
        assert_eq!(s.stops[0].from_mm, 28_000, "anchored, from the last end");
        assert_eq!(s.calming[0].from_mm, 18_000, "anchored, from the last end");
        assert_eq!(s.green[0].from_mm, 43_000, "anchored, from the last end");
    }
}
