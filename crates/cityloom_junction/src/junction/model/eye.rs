//! Where a person stands to see the junction at eye level (CLM-118): on one of its corners, looking across one of the
//! crossings that start there. Every design of the junction is seen from the same corner.

use std::rc::Rc;

use super::geometry::{P, at, dir, right, scale};
use super::read_model::{ArmView, JView};

/// How far back from the end of the crossing a person stands, in millimetres: on the sidewalk, not on its curb.
const BACK_MM: f64 = 1_000.0;

/// A corner of the junction, by the streets it is between: the one it is clockwise of, then the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Corner {
    pub after: u32,
    pub before: u32,
}

/// Where a person stands on the plan, and which way they look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyePoint {
    pub at: P,
    /// The way they look, a unit vector: straight along the crossing.
    pub look: P,
}

fn arm(v: &JView, uid: u32) -> Option<&ArmView> {
    v.arms.iter().find(|a| a.uid == uid)
}

/// The points of `p` as `u` measures them.
fn along(points: &[P], u: P) -> (f64, f64) {
    points.iter().map(|p| p.0 * u.0 + p.1 * u.1).fold((f64::MAX, f64::MIN), |(lo, hi), d| (lo.min(d), hi.max(d)))
}

/// The crossing of street `uid` in `v`: the bearing of the street, where the crossing starts and ends across it (from the
/// street's left, looking out along it, to its right), and how far out its middle is.
fn crossing(v: &JView, uid: u32) -> Option<(f64, (f64, f64), f64)> {
    let a = arm(v, uid)?;
    // A crossing is a strip across its street: four corners, with no curve among them.
    let points: Vec<P> = a.crossing.as_ref()?.poly.iter().filter_map(|c| Some((c[1].as_f64()?, c[2].as_f64()?))).collect();
    let bearing = f64::from(a.bearing);
    let (near, far) = along(&points, dir(bearing));
    (!points.is_empty()).then(|| (bearing, along(&points, right(bearing)), (near + far) / 2.0))
}

impl Corner {
    /// The streets that have a crossing that starts at this corner in one of `designs`.
    pub fn crossings(self, designs: &[Rc<JView>]) -> Vec<u32> {
        let mut streets = vec![self.after, self.before];
        streets.dedup();
        streets.retain(|&uid| designs.iter().any(|v| crossing(v, uid).is_some()));
        streets
    }

    /// Where a person stands on this corner of `v` to look across the crossing of street `across`: behind the end of it that is
    /// here. None where the design has no such crossing.
    fn stand(self, across: u32, v: &JView) -> Option<EyePoint> {
        // A corner is to the right, looking out, of the street it is after, and to the left of the one it is before.
        let on_right = across == self.after;
        let (bearing, (left, right_end), out) = crossing(v, across)?;
        let (side, end) = if on_right { (1.0, right_end) } else { (-1.0, -left) };
        Some(EyePoint { at: at(bearing, side * (end + BACK_MM), out), look: scale(right(bearing), -side) })
    }

    /// Where a person on this corner stands in each of `designs` to look across the crossing of street `across`. The corner
    /// is one, but it is not always in one place: a roundabout sets its corners and crossings back from where a crossroads
    /// has them. A design without the crossing is seen from where the first that has it is. None where no design has it.
    pub fn eye_points(self, across: u32, designs: &[Rc<JView>]) -> Option<Vec<EyePoint>> {
        let own: Vec<Option<EyePoint>> = designs.iter().map(|v| self.stand(across, v)).collect();
        let first = own.iter().flatten().next().copied()?;
        Some(own.into_iter().map(|e| e.unwrap_or(first)).collect())
    }
}

/// The corners of `designs` a person can look across a crossing from, clockwise, each once.
pub fn corners(designs: &[Rc<JView>]) -> Vec<Corner> {
    let mut corners: Vec<Corner> = Vec::new();
    for c in designs.iter().flat_map(|v| &v.corners) {
        let corner = Corner { after: c.uid, before: c.next_uid };
        if !corners.contains(&corner) && !corner.crossings(designs).is_empty() {
            corners.push(corner);
        }
    }
    corners
}

/// What a person looking across the crossing of a street has in front of them, as data.
#[derive(Clone, Debug, PartialEq)]
pub struct Across {
    /// The kinds of the street's pieces with their widths in millimetres, from the person's side to the other.
    pub pieces: Vec<(usize, i32)>,
}

impl Across {
    /// The street `across` of `v` as seen from `corner`; none for a street the design does not have.
    pub fn of(v: &JView, corner: Corner, across: u32) -> Option<Across> {
        let a = arm(v, across)?;
        let r = right(f64::from(a.bearing));
        let mut pieces: Vec<(f64, usize, i32)> = a
            .pieces
            .iter()
            .filter_map(|p| {
                let points: Vec<P> = p.poly.iter().filter_map(|c| Some((c[1].as_f64()?, c[2].as_f64()?))).collect();
                let (lo, hi) = along(&points, r);
                (hi > lo).then(|| ((lo + hi) / 2.0, p.kind, (hi - lo).round() as i32))
            })
            .collect();
        pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
        if across == corner.after {
            pieces.reverse();
        }
        Some(Across { pieces: pieces.into_iter().map(|(_, kind, width)| (kind, width)).collect() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::model::Junction;
    use crate::junction::model::geometry::sub;

    fn view(j: &Junction) -> Rc<JView> {
        Rc::new(j.view())
    }

    fn dot(a: P, b: P) -> f64 {
        a.0 * b.0 + a.1 * b.1
    }

    #[test]
    fn every_corner_of_a_four_way_looks_across_the_two_streets_it_is_between() {
        let v = [view(&Junction::new(0))];
        let corners = corners(&v);
        assert_eq!(corners.len(), v[0].corners.len());
        for c in corners {
            assert_eq!(c.crossings(&v), [c.after, c.before]);
        }
    }

    #[test]
    fn a_person_stands_behind_the_end_of_the_crossing_at_their_own_corner_and_looks_along_it() {
        let v = [view(&Junction::new(0))];
        for corner in corners(&v) {
            let handle = v[0].corners.iter().find(|c| c.uid == corner.after).unwrap().handle;
            for across in corner.crossings(&v) {
                let e = corner.eye_points(across, &v).unwrap()[0];
                assert!((e.look.0.hypot(e.look.1) - 1.0).abs() < 1e-9);
                let points: Vec<P> =
                    arm(&v[0], across).unwrap().crossing.as_ref().unwrap().poly.iter().filter_map(|c| Some((c[1].as_f64()?, c[2].as_f64()?))).collect();
                let (near, far) = along(&points, e.look);
                assert!((near - dot(e.at, e.look) - BACK_MM).abs() < 1.0, "a metre behind the near end");
                // The other end is farther from the corner than the near one: the person is on this corner, not across.
                let (start, end) = (sub(handle, scale(e.look, near)), sub(handle, scale(e.look, far)));
                assert!(dot(start, e.look).abs() < dot(end, e.look).abs());
            }
        }
    }

    #[test]
    fn a_design_without_the_crossing_is_seen_from_where_the_other_has_it() {
        let with = view(&Junction::new(0));
        let corner = corners(std::slice::from_ref(&with))[0];
        let across = corner.after;
        let mut j = Junction::new(0);
        assert!(j.set_crossing(across, false));
        let without = view(&j);
        let e = corner.stand(across, &with).unwrap();
        assert_eq!(corner.eye_points(across, &[with.clone(), without.clone()]), Some(vec![e, e]));
        assert_eq!(corner.eye_points(across, &[without, with]), Some(vec![e, e]), "whichever design has the crossing");
    }

    #[test]
    fn a_roundabout_s_crossing_is_seen_from_its_own_end_not_from_the_ring() {
        let crossroads = Junction::new(0);
        let mut ring = Junction::new(0);
        assert!(ring.set_control(crate::junction::model::ROUNDABOUT));
        let v = [view(&crossroads), view(&ring)];
        let corner = corners(&v)[0];
        let points = corner.eye_points(corner.after, &v).unwrap();
        let out = |e: &EyePoint| e.at.0.hypot(e.at.1);
        assert!(out(&points[1]) > f64::from(v[1].ring.as_ref().unwrap().road_mm), "off the ring");
        assert!(out(&points[1]) > out(&points[0]));
        assert_eq!(points[0].look, points[1].look);
    }

    #[test]
    fn a_junction_with_no_crossing_has_no_corner_to_look_from() {
        let mut j = Junction::new(0);
        for a in j.current().arms.clone() {
            if a.crossing.is_some() {
                assert!(j.set_crossing(a.uid, false));
            }
        }
        let v = [view(&j)];
        assert_eq!(corners(&v), []);
        assert_eq!(Corner { after: v[0].arms[0].uid, before: v[0].arms[1].uid }.eye_points(v[0].arms[0].uid, &v), None);
    }

    #[test]
    fn the_street_across_is_read_from_the_person_s_side() {
        let v = view(&crate::junction::model::fixtures::junction_of(&[("sidewalk", 2_000), ("bike", 1_500), ("travel", 3_200), ("sidewalk", 1_800)]));
        let corner = corners(std::slice::from_ref(&v))[0];
        let widths = |across| Across::of(&v, corner, across).unwrap().pieces.iter().map(|p| p.1).collect::<Vec<_>>();
        let (after, before) = (widths(corner.after), widths(corner.before));
        assert_eq!(after.iter().rev().copied().collect::<Vec<_>>(), before, "the same section, from its other side");
        assert!(after == [1_800, 3_200, 1_500, 2_000] || after == [2_000, 1_500, 3_200, 1_800], "{after:?}");
    }
}
