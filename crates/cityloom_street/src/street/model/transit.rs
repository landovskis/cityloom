//! What the timetable says of a street (CLM-143): the routes that run it, their travel time and their stops, and
//! whether the street already has each of those stops. Derived, never saved. Pure, no wording.

use super::{Stop, ZoneEnd, ZoneFrame};
use crate::shared::catalogue::Side;
use cityloom_transitmodel::STREET_STOP_M;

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
