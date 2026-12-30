//! What the timetable says of a street (CLM-143): the routes that run it, their travel time and their stops, and
//! whether the street already has each of those stops. Derived, never saved. Pure, no wording.

use super::{CurbRefusal, Editor, SNAP_MM, Stop, ZoneEnd, ZoneFrame, snap};
use crate::standards::model::stop_min_mm;
use cityloom_transitmodel::STREET_STOP_M;
use cityloom_util_text_model::catalogue::{KINDS, REGIONS, Side, is_motor};

/// One route that runs the street. `forward` runs from the street's first end to its last, `backward` the other way.
#[derive(Clone, Debug, PartialEq)]
pub struct TransitRoute {
    pub id: String,
    /// The number or letter riders know it by.
    pub reference: String,
    pub name: String,
    pub agency: String,
    /// The day its feed was fetched; `None` for a route only OpenStreetMap maps.
    pub fetched: Option<String>,
    pub forward: bool,
    pub backward: bool,
    /// Buses per hour in each period, forward then backward; `None` where no timetable says.
    pub buses_per_hour: Option<([f64; 6], [f64; 6])>,
}

/// The scheduled time to travel the street one way, in each period.
#[derive(Clone, Debug, PartialEq)]
pub struct TransitTravel {
    pub forward: bool,
    pub seconds: [Option<u32>; 6],
    /// The agencies of the feed's routes here; empty where none is named.
    pub agency: String,
    pub fetched: String,
}

/// One stop of the timetable.
#[derive(Clone, Debug, PartialEq)]
pub struct TransitStop {
    pub id: String,
    pub name: String,
    /// The direction of travel of the buses that call at it.
    pub forward: bool,
    /// Where it projects on the street, in millimetres from the first end; negative or past the length beyond an end.
    pub from_a_mm: i64,
    /// The references of the routes that serve it.
    pub routes: Vec<String>,
    pub agency: String,
    pub fetched: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TransitStreet {
    pub routes: Vec<TransitRoute>,
    pub travel: Vec<TransitTravel>,
    pub stops: Vec<TransitStop>,
}

/// Whether the street has a timetable stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopMatch {
    Matched,
    /// The street has none: where one would go, on the side traffic keeps to in the stop's direction, `at_mm` from
    /// the anchored end.
    Missing {
        side: Side,
        at_mm: i32,
    },
    /// The stop projects past an end of the street (a cut street's piece is given the stops of the whole).
    Beyond,
}

/// Looks for `stop` among the street's `stops`: one that spans its position, or is within `STREET_STOP_M` of it, on
/// the side traffic keeps to (`driving`) in its direction of travel, or on either side of a `one_way` street.
///
/// The `stops` must be measured on `frame`: a street whose stops were drawn on a road of another length or from its
/// other end (`Editor::elsewhere`) has none to compare, so the caller asks nothing then (`Editor::timetable_match`).
pub fn match_stop(stops: &[Stop], frame: ZoneFrame, stop: &TransitStop, driving: Side, one_way: bool) -> StopMatch {
    let length = i64::from(frame.length_mm);
    if !(0..=length).contains(&stop.from_a_mm) {
        return StopMatch::Beyond;
    }
    // Within the length, so it fits an `i32`.
    let at_mm = match frame.from_end {
        ZoneEnd::First => stop.from_a_mm,
        ZoneEnd::Last => length - stop.from_a_mm,
    } as i32;
    // Direction 0 runs from the first end to the last and is on the half traffic keeps to (`bus_lane`).
    let side = match (stop.forward, driving) {
        (true, side) => side,
        (false, Side::Left) => Side::Right,
        (false, Side::Right) => Side::Left,
    };
    let reach_mm = (STREET_STOP_M * 1_000.0) as i32;
    let near = |ours: &Stop| (ours.from_mm - at_mm).max(at_mm - ours.to_mm()) <= reach_mm;
    if stops.iter().any(|ours| (one_way || ours.side == side) && near(ours)) { StopMatch::Matched } else { StopMatch::Missing { side, at_mm } }
}

impl Editor {
    /// Why no timetable stop can be matched or placed against the street's own stops: no end to measure from, or
    /// stops drawn on a road of another length or from its other end.
    pub fn timetable_blocked(&self) -> Option<CurbRefusal> {
        self.curb_frame(true).err()
    }

    /// `match_stop` for the design shown; none where `timetable_blocked`.
    pub fn timetable_match(&self, stop: &TransitStop) -> Option<StopMatch> {
        let frame = self.curb_frame(true).ok()?;
        let at = match frame.from_end {
            ZoneEnd::First => stop.from_a_mm,
            ZoneEnd::Last => i64::from(frame.length_mm) - stop.from_a_mm,
        };
        let one_way = self.one_way_at(at.clamp(0, i64::from(frame.length_mm)) as i32, frame);
        Some(match_stop(&self.states[self.cursor].content.stops, frame, stop, REGIONS[self.region].drive_side, one_way))
    }

    /// Whether every motor lane with a direction goes the same way where `at_mm` (from the anchored end) lies, with no
    /// driving or bus lane that goes both ways there.
    fn one_way_at(&self, at_mm: i32, frame: ZoneFrame) -> bool {
        let from = at_mm.min(frame.length_mm - 1).max(0);
        let sections = self.states[self.cursor].content.sections_over(from, from + 1, frame.length_mm);
        let motor: Vec<_> = sections.into_iter().flatten().filter(|p| is_motor(p.kind)).collect();
        // parking, loading and a shoulder have no way to go
        if motor.iter().any(|p| p.direction.is_none() && matches!(KINDS[p.kind].id, "travel" | "bus")) {
            return false;
        }
        let mut ways = motor.iter().filter_map(|p| p.direction);
        let first = ways.next();
        first.is_some() && ways.all(|way| Some(way) == first)
    }

    /// Where the stop added for a timetable stop at `at_mm` starts and how long it is: the standards profile's minimum,
    /// rounded up to the grid stops snap to, centred on the position and kept inside the street (rounding must not push
    /// it past the far end).
    fn timetable_span_mm(at_mm: i32, frame: ZoneFrame) -> (i32, i32) {
        let length = (stop_min_mm() + SNAP_MM - 1) / SNAP_MM * SNAP_MM;
        let last = ((frame.length_mm - length) / SNAP_MM * SNAP_MM).max(0);
        (snap((at_mm - length / 2).clamp(0, last)), length)
    }

    /// Why `add_timetable_stop` would refuse, a drag under way aside.
    pub fn timetable_refusal(&self, side: Side, at_mm: i32) -> Option<CurbRefusal> {
        let frame = match self.curb_frame(true) {
            Ok(frame) => frame,
            Err(refusal) => return Some(refusal),
        };
        let (from_mm, length_mm) = Self::timetable_span_mm(at_mm, frame);
        let kind = self.default_stop_kind(side, from_mm);
        self.stop_fits(&Stop { side, from_mm, length_mm, kind, shelter: false, name: None }, None, frame).err()
    }

    /// Adds the stop the street is missing (`StopMatch::Missing`): one of the profile's minimum length on `side`, centred on
    /// `at_mm` from the anchored end and kept inside the street, of the kind that fits there, under the timetable's
    /// `name`. One revision.
    pub fn add_timetable_stop(&mut self, side: Side, at_mm: i32, name: &str) -> Result<(), CurbRefusal> {
        let (from_mm, length_mm) = Self::timetable_span_mm(at_mm, self.curb_frame(false)?);
        let kind = self.default_stop_kind(side, from_mm);
        self.add_stop_named(side, from_mm, length_mm, kind, false, Some(name))
    }
}

#[cfg(test)]
mod tests {
    use super::super::StopKind;
    use super::*;

    const LEN: i32 = 200_000;

    fn frame(from_end: ZoneEnd) -> ZoneFrame {
        ZoneFrame { length_mm: LEN, from_end }
    }

    /// An 8 m stop of the street.
    fn ours(side: Side, from_mm: i32) -> Stop {
        Stop { side, from_mm, length_mm: 8_000, kind: StopKind::Curb, shelter: false, name: None }
    }

    fn theirs(forward: bool, from_a_mm: i64) -> TransitStop {
        TransitStop {
            id: "s".into(),
            name: "Mont-Royal".into(),
            forward,
            from_a_mm,
            routes: vec!["97".into()],
            agency: "STM".into(),
            fetched: "2026-12-01".into(),
        }
    }

    fn missing(side: Side, at_mm: i32) -> StopMatch {
        StopMatch::Missing { side, at_mm }
    }

    #[test]
    fn a_stop_within_20_m_on_its_side_is_matched() {
        let stops = [ours(Side::Right, 50_000)];
        let at = |p| match_stop(&stops, frame(ZoneEnd::First), &theirs(true, p), Side::Right, false);
        assert_eq!(at(54_000), StopMatch::Matched, "on it");
        assert_eq!(at(78_000), StopMatch::Matched, "20 m past its far end");
        assert_eq!(at(78_001), missing(Side::Right, 78_001));
        assert_eq!(at(30_000), StopMatch::Matched, "20 m short of its near end");
        assert_eq!(at(29_999), missing(Side::Right, 29_999));
    }

    #[test]
    fn the_other_side_does_not_match_on_a_two_way_street() {
        let stops = [ours(Side::Left, 50_000)];
        assert_eq!(match_stop(&stops, frame(ZoneEnd::First), &theirs(true, 54_000), Side::Right, false), missing(Side::Right, 54_000));
        assert_eq!(match_stop(&stops, frame(ZoneEnd::First), &theirs(false, 54_000), Side::Right, false), StopMatch::Matched);
    }

    #[test]
    fn either_side_matches_on_a_one_way_street() {
        for side in [Side::Left, Side::Right] {
            let stops = [ours(side, 50_000)];
            assert_eq!(match_stop(&stops, frame(ZoneEnd::First), &theirs(true, 54_000), Side::Right, true), StopMatch::Matched);
        }
    }

    #[test]
    fn a_street_anchored_at_its_last_end_measures_from_there() {
        let stops = [ours(Side::Right, 150_000)];
        let at = |p| match_stop(&stops, frame(ZoneEnd::Last), &theirs(true, p), Side::Right, false);
        assert_eq!(at(46_000), StopMatch::Matched, "154 m from the last end");
        assert_eq!(at(150_000), missing(Side::Right, 50_000));
    }

    #[test]
    fn a_position_off_either_end_is_beyond() {
        let stops = [ours(Side::Right, 0), ours(Side::Right, LEN - 8_000)];
        for from_end in [ZoneEnd::First, ZoneEnd::Last] {
            let at = |p| match_stop(&stops, frame(from_end), &theirs(true, p), Side::Right, false);
            assert_eq!(at(-1), StopMatch::Beyond, "even with a stop of ours beside the end");
            assert_eq!(at(i64::from(LEN) + 1), StopMatch::Beyond);
            assert_eq!(at(i64::from(i32::MAX) + 1), StopMatch::Beyond);
            assert_eq!(at(0), StopMatch::Matched);
            assert_eq!(at(i64::from(LEN)), StopMatch::Matched);
        }
    }

    #[test]
    fn left_hand_traffic_stops_on_the_left() {
        let at = |forward| match_stop(&[], frame(ZoneEnd::First), &theirs(forward, 54_000), Side::Left, false);
        assert_eq!(at(true), missing(Side::Left, 54_000));
        assert_eq!(at(false), missing(Side::Right, 54_000));
    }
}
