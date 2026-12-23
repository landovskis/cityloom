//! The measured paths people and vehicles follow through a junction (CLM-63), and where they meet.
//!
//! A `Path` is a polyline with cumulative lengths, built from the drawing commands of a movement (`M`, `L`, `Q`, `A`). A
//! heading is a bearing in degrees, clockwise from north, as `geometry::dir` reads it. Pure millimetres: no Leptos, no wording.

use serde_json::Value;

use crate::junction::model::geometry::P;

/// A polyline with the length walked to each of its points.
#[derive(Clone, Debug, Default)]
pub struct Path {
    pub points: Vec<P>,
    /// `cum[i]` is the length from the first point to `points[i]`, in mm.
    pub cum: Vec<f64>,
}

/// Where a path is at some distance, and the way it heads there (a bearing in degrees, clockwise from north).
#[derive(Clone, Copy, Debug)]
pub struct PathPoint {
    pub point: P,
    pub bearing: f64,
}

impl Path {
    /// The path of drawing commands: `M` and `L` points, `Q` sampled in 16 steps, `A` sampled in a fixed number of steps.
    pub fn from_commands(_commands: &[Value]) -> Path {
        todo!()
    }

    /// Its length in mm.
    pub fn length(&self) -> f64 {
        todo!()
    }

    /// The point and heading `d` mm along, clamped to both ends.
    pub fn at(&self, _d: f64) -> PathPoint {
        todo!()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    Movement,
    Crossing,
    /// One stage of a crossing that has an island.
    Stage,
    Ride,
}

/// What a path is for. `from` is the street's uid; `to` is the street the path leaves by (0 for a crossing and its stages);
/// `lane` is the entering lane of a movement (`MoveView.entry_lane`), None otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathId {
    pub kind: PathKind,
    pub from: u32,
    pub to: u32,
    pub lane: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeetingKind {
    Crossing,
    Merging,
    Diverging,
}

/// Two paths (indexes into `JunctionPaths::paths`) that cross, merge or diverge, how far along each, and where.
#[derive(Clone, Copy, Debug)]
pub struct Meeting {
    pub kind: MeetingKind,
    pub a: usize,
    pub b: usize,
    pub along_a_mm: f64,
    pub along_b_mm: f64,
    pub at: P,
}

/// Crossing, merging and diverging counts, shaped as `read_model::Conflicts`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MeetingCounts {
    pub crossing: usize,
    pub merging: usize,
    pub diverging: usize,
}

#[derive(Clone, Debug, Default)]
pub struct JunctionPaths {
    pub paths: Vec<(PathId, Path)>,
    pub meetings: Vec<Meeting>,
}

impl JunctionPaths {
    /// The paths of one kind.
    pub fn of_kind(&self, _kind: PathKind) -> Vec<&(PathId, Path)> {
        todo!()
    }

    /// The path of the movement from street `from` to street `to`, if it has one.
    pub fn movement(&self, _from: u32, _to: u32) -> Option<&Path> {
        todo!()
    }

    /// The path across street `uid`'s crossing, if it has one.
    pub fn crossing(&self, _uid: u32) -> Option<&Path> {
        todo!()
    }

    /// The meetings of the movement paths alone, counted as `Conflicts` counts them: off a ring one crossing for each crossing
    /// pair of distinct `from` and `to`, and for each street one fewer merging (diverging) than the paths that share its `to`
    /// (`from`); on a ring the arms that have a merge (diverge) meeting.
    pub fn counts(&self) -> MeetingCounts {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::model::fixtures::{junction_biked, junction_two_way};
    use crate::junction::model::geometry::{dir, dist, l, m};
    use crate::junction::model::read_model::{JView, ride_lengths};
    use crate::junction::model::*;
    use serde_json::json;

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    fn near_p(a: P, b: P, tol: f64) -> bool {
        dist(a, b) <= tol
    }

    /// The angle between two bearings, in 0..=180 degrees.
    fn bearing_gap(a: f64, b: f64) -> f64 {
        let d = (a - b).rem_euclid(360.0);
        d.min(360.0 - d)
    }

    /// The point a list of drawing commands ends at.
    fn end_of(path: &[Value]) -> P {
        let c = path.last().unwrap();
        let n = |i: usize| c[i].as_f64().unwrap();
        match c[0].as_str().unwrap() {
            "Q" => (n(3), n(4)),
            "A" => (n(5), n(6)),
            _ => (n(1), n(2)),
        }
    }

    fn start_of(path: &[Value]) -> P {
        (path[0][1].as_f64().unwrap(), path[0][2].as_f64().unwrap())
    }

    /// The four-way on a signal, a T, a priority four-way, a five-way, with turns banned and a measure that blocks.
    fn off_ring() -> Vec<(&'static str, Junction)> {
        let mut banned = Junction::new(0);
        assert!(banned.set_turn(1, 2, false));
        assert!(banned.set_turn(3, 4, false));
        let mut stopped = Junction::new(0);
        assert!(stopped.set_rule(1, RULE_DEAD_END));
        let mut t_banned = Junction::new(1);
        let (from, to) = (t_banned.current().arms[0].uid, t_banned.current().arms[1].uid);
        assert!(t_banned.set_turn(from, to, false));
        vec![
            ("signal four-way", Junction::new(0)),
            ("T", Junction::new(1)),
            ("offset crossing", Junction::new(2)),
            ("five ways", Junction::new(3)),
            ("banned turns", banned),
            ("a measure stops", stopped),
            ("T with a ban", t_banned),
            ("biked", junction_biked()),
        ]
    }

    fn plain_roundabout() -> Junction {
        let mut j = Junction::new(0);
        assert!(j.set_control(ROUNDABOUT));
        j
    }

    /// Every layout, block and side of the road the existing divider test goes through, each as its view.
    fn each_turbo(mut check: impl FnMut(&str, &JView)) {
        for region in [0usize, 3] {
            for (three_arms, layouts) in [(false, vec![0, 1, 2, 3, 4]), (true, vec![1, 2])] {
                let mut j = if three_arms { Junction::new(1) } else { junction_two_way(3, 1, region) };
                if three_arms && region != 0 {
                    assert!(j.set_region(region));
                }
                assert!(j.set_control(ROUNDABOUT));
                for layout in layouts {
                    assert!(j.set_turbo(Some(layout)), "layout {layout}, region {region}, three arms {three_arms}");
                    for size in 0..4 {
                        let _ = j.set_turbo_size(size);
                        let v = j.view();
                        check(&format!("layout {layout} block {size} region {region} three arms {three_arms}"), &v);
                    }
                }
            }
        }
    }

    #[test]
    fn path_length_and_at_follow_a_straight_run() {
        let p = Path::from_commands(&[m((0.0, 0.0)), l((1_000.0, 0.0)), l((1_000.0, 2_000.0))]);
        assert!(near(p.length(), 3_000.0, 1e-6));
        let start = p.at(0.0);
        assert!(near_p(start.point, (0.0, 0.0), 1e-6) && bearing_gap(start.bearing, 90.0) < 1e-6, "east at the start");
        let first = p.at(500.0);
        assert!(near_p(first.point, (500.0, 0.0), 1e-6) && bearing_gap(first.bearing, 90.0) < 1e-6);
        let second = p.at(2_000.0);
        assert!(near_p(second.point, (1_000.0, 1_000.0), 1e-6) && bearing_gap(second.bearing, 180.0) < 1e-6, "south on the second run");
        let end = p.at(3_000.0);
        assert!(near_p(end.point, (1_000.0, 2_000.0), 1e-6) && bearing_gap(end.bearing, 180.0) < 1e-6);
        assert!(near_p(p.at(-50.0).point, (0.0, 0.0), 1e-6), "before the start clamps");
        assert!(near_p(p.at(1e9).point, (1_000.0, 2_000.0), 1e-6), "past the end clamps");
        let t = dir(p.at(500.0).bearing);
        assert!(near(t.0, 1.0, 1e-9) && near(t.1, 0.0, 1e-9), "the heading is the tangent");
    }

    #[test]
    fn an_arc_command_measures_a_quarter_circle() {
        // From (1000, 0) to (0, 1000) about the origin, clockwise on the sheet (y down): a quarter of a circle of 1000 mm.
        let p = Path::from_commands(&[m((1_000.0, 0.0)), json!(["A", 1000, 0, 1, 0, 1000])]);
        assert!(near(p.length(), 1_000.0 * std::f64::consts::FRAC_PI_2, 5.0), "length {}", p.length());
        assert!(p.points.len() > 3, "the arc is sampled");
        let (start, end) = (p.at(0.0), p.at(p.length()));
        assert!(near_p(start.point, (1_000.0, 0.0), 1e-6) && near_p(end.point, (0.0, 1_000.0), 1e-6));
        assert!(bearing_gap(start.bearing, 180.0) < 10.0, "heads south where it starts: {}", start.bearing);
        assert!(bearing_gap(end.bearing, 270.0) < 10.0, "heads west where it ends: {}", end.bearing);
        let mid = p.at(p.length() / 2.0).point;
        assert!(near(dist(mid, (0.0, 0.0)), 1_000.0, 5.0), "the middle stays on the circle");
    }

    #[test]
    fn a_quad_turn_starts_and_ends_where_its_movement_path_does() {
        for (name, j) in off_ring() {
            let v = j.view();
            // The biked fixture's travel lanes all come in, so it has no movement.
            assert!(!v.movements.is_empty() || name == "biked", "{name}: no movements");
            for mv in v.movements.iter().filter(|mv| mv.allowed) {
                let p = v.paths.movement(mv.from, mv.to).unwrap_or_else(|| panic!("{name}: no path {} to {}", mv.from, mv.to));
                assert!(near_p(p.at(0.0).point, start_of(&mv.path), 1.0), "{name}: {} to {} starts elsewhere", mv.from, mv.to);
                assert!(near_p(p.at(p.length()).point, end_of(&mv.path), 1.0), "{name}: {} to {} ends elsewhere", mv.from, mv.to);
            }
        }
    }

    #[test]
    fn every_allowed_movement_has_one_path_and_a_stopped_one_has_none() {
        let mut stopped = 0;
        for (name, j) in off_ring() {
            let v = j.view();
            let ids: Vec<PathId> = v.paths.of_kind(PathKind::Movement).iter().map(|(id, _)| *id).collect();
            for mv in &v.movements {
                let n = ids.iter().filter(|id| id.from == mv.from && id.to == mv.to).count();
                assert_eq!(n, usize::from(mv.allowed), "{name}: {} to {}, allowed {}", mv.from, mv.to, mv.allowed);
                if mv.blocked.is_some() {
                    assert!(v.paths.movement(mv.from, mv.to).is_none(), "{name}: a measure stops {} to {}", mv.from, mv.to);
                    stopped += 1;
                }
            }
            assert_eq!(ids.len(), v.movements.iter().filter(|mv| mv.allowed).count(), "{name}");
        }
        assert!(stopped > 0, "some fixture has a movement a measure stops");
    }

    #[test]
    fn a_banned_turn_has_no_path() {
        let mut j = Junction::new(0);
        assert!(j.set_turn(1, 2, false));
        let v = j.view();
        assert!(v.paths.movement(1, 2).is_none());
        assert!(v.paths.movement(1, 3).is_some(), "the through movement is still there");
    }

    #[test]
    fn a_movement_s_path_names_the_lane_it_enters_by() {
        let mut lane_seen = false;
        each_turbo(|name, v| {
            assert!(!v.paths.paths.is_empty(), "{name}");
            for (id, _) in v.paths.of_kind(PathKind::Movement) {
                let mv = v.movements.iter().find(|mv| mv.from == id.from && mv.to == id.to).unwrap();
                assert_eq!(id.lane, mv.entry_lane, "{name}: {} to {}", id.from, id.to);
                lane_seen |= id.lane.is_some();
            }
        });
        assert!(lane_seen, "a turbo's lanes serve some turn");
    }

    #[test]
    fn a_turbo_arm_cars_do_not_enter_has_no_paths() {
        let mut checked = 0;
        each_turbo(|name, v| {
            let reached: Vec<(u32, u32)> = v.movements.iter().filter(|mv| mv.allowed && mv.reached).map(|mv| (mv.from, mv.to)).collect();
            let mut made: Vec<(u32, u32)> = v.paths.of_kind(PathKind::Movement).iter().map(|(id, _)| (id.from, id.to)).collect();
            made.sort_unstable();
            let mut want = reached.clone();
            want.sort_unstable();
            assert_eq!(made, want, "{name}: a path for each movement that is allowed and reached, and no other");
            for mv in &v.movements {
                if !mv.reached {
                    assert!(v.paths.movement(mv.from, mv.to).is_none(), "{name}: {} to {} is not reached", mv.from, mv.to);
                }
            }
            for (id, _) in v.paths.of_kind(PathKind::Movement) {
                assert!(v.movements.iter().any(|mv| mv.from == id.from && mv.to == id.to), "{name}: {} to {} is a movement of no one", id.from, id.to);
            }
            checked += 1;
        });
        // Four arms: 5 layouts, 4 blocks, 2 sides = 40; three arms: 2 layouts, 4 blocks, 2 sides = 16.
        assert_eq!(checked, 56, "views checked");
    }

    #[test]
    fn roundabout_and_turbo_paths_start_and_end_at_the_right_arms() {
        let on_mouth = |v: &JView, uid: u32, p: P| {
            let a = v.arms.iter().find(|a| a.uid == uid).unwrap();
            let t = dir(a.bearing as f64);
            ((p.0 - a.mouth_at.0) * t.0 + (p.1 - a.mouth_at.1) * t.1).abs() <= 5.0
        };
        let mut seen = 0;
        let mut check = |name: &str, v: &JView| {
            for (id, p) in v.paths.of_kind(PathKind::Movement) {
                assert!(on_mouth(v, id.from, p.at(0.0).point), "{name}: {} to {} does not start on its arm's mouth", id.from, id.to);
                assert!(on_mouth(v, id.to, p.at(p.length()).point), "{name}: {} to {} does not end on its arm's mouth", id.from, id.to);
                seen += 1;
            }
        };
        let plain = plain_roundabout().view();
        check("plain", &plain);
        each_turbo(&mut check);
        assert!(seen > 500, "paths checked: {seen}");
    }

    #[test]
    fn a_plain_roundabout_path_follows_the_ring() {
        let v = plain_roundabout().view();
        let mut arcs = 0;
        for mv in v.movements.iter().filter(|mv| mv.allowed) {
            let p = v.paths.movement(mv.from, mv.to).unwrap();
            assert!(p.length() >= dist(p.at(0.0).point, p.at(p.length()).point) - 1.0);
            if mv.path.iter().any(|c| c[0] == "A") {
                assert!(p.points.len() > 4, "the ring's arc is sampled: {} points", p.points.len());
                assert!(p.length() > dist(p.at(0.0).point, p.at(p.length()).point) + 1.0, "an arc is longer than its chord");
                arcs += 1;
            }
        }
        assert!(arcs > 0, "some movement goes round the ring");
    }

    #[test]
    fn a_crossing_path_is_as_long_as_its_distance() {
        let mut with_island = 0;
        let mut without = 0;
        for (name, j) in off_ring() {
            let v = j.view();
            for a in &v.arms {
                match &a.crossing {
                    Some(c) => {
                        let p = v.paths.crossing(a.uid).unwrap_or_else(|| panic!("{name}: no path across {}", a.uid));
                        assert!(near(p.length(), f64::from(c.distance_mm), 1.0), "{name}: {} vs {}", p.length(), c.distance_mm);
                        if c.island {
                            with_island += 1;
                        } else {
                            without += 1;
                        }
                    }
                    None => assert!(v.paths.crossing(a.uid).is_none(), "{name}: {} has no crossing", a.uid),
                }
            }
        }
        assert!(with_island > 0 && without > 0);
    }

    #[test]
    fn an_island_crossing_is_two_stages() {
        let mut with_island = 0;
        for (name, j) in off_ring() {
            let v = j.view();
            for a in &v.arms {
                let stages: Vec<&Path> = v.paths.of_kind(PathKind::Stage).into_iter().filter(|(id, _)| id.from == a.uid).map(|(_, p)| p).collect();
                match a.crossing.as_ref().filter(|c| c.island) {
                    Some(c) => {
                        assert_eq!(stages.len(), 2, "{name}: {}", a.uid);
                        for s in stages {
                            assert!(near(s.length(), f64::from(c.stage_mm), 1.5), "{name}: stage {} vs {}", s.length(), c.stage_mm);
                        }
                        with_island += 1;
                    }
                    None => assert!(stages.is_empty(), "{name}: {} has no island", a.uid),
                }
            }
        }
        assert!(with_island > 0);
    }

    #[test]
    fn a_ride_is_as_long_as_ride_lengths_says() {
        let j = junction_biked();
        let v = j.view();
        let lengths = ride_lengths(j.current(), &v.arms);
        assert!(!lengths.is_empty());
        let rides = v.paths.of_kind(PathKind::Ride);
        for (uid, want) in lengths {
            let longest = rides.iter().filter(|(id, _)| id.from == uid).map(|(_, p)| p.length()).fold(0.0, f64::max);
            assert!(near(longest, f64::from(want), 1.5), "street {uid}: {longest} vs {want}");
        }
        for (id, p) in rides {
            let mouth = |uid: u32| v.arms.iter().find(|a| a.uid == uid).unwrap().mouth_at;
            assert!(near_p(p.at(0.0).point, mouth(id.from), 1.0) && near_p(p.at(p.length()).point, mouth(id.to), 1.0), "ride {} to {}", id.from, id.to);
        }
    }

    #[test]
    fn crossing_meetings_sit_where_polylines_cross_says() {
        let v = Junction::new(0).view();
        let crossings: Vec<&Meeting> = v.paths.meetings.iter().filter(|x| x.kind == MeetingKind::Crossing).collect();
        assert!(!crossings.is_empty(), "a four-way's paths cross");
        for x in crossings {
            let (a, b) = (&v.paths.paths[x.a].1, &v.paths.paths[x.b].1);
            assert!(near_p(a.at(x.along_a_mm).point, x.at, 1.0), "on the first path");
            assert!(near_p(b.at(x.along_b_mm).point, x.at, 1.0), "on the second path");
            assert!(x.along_a_mm > 0.0 && x.along_a_mm < a.length() && x.along_b_mm > 0.0 && x.along_b_mm < b.length());
        }
        let moves = v.paths.of_kind(PathKind::Movement).len();
        assert!(
            v.paths.meetings.iter().any(|x| v.paths.paths[x.a].0.kind == PathKind::Movement && v.paths.paths[x.b].0.kind == PathKind::Movement),
            "{moves} movement paths cross each other"
        );
    }

    #[test]
    fn merge_and_diverge_meetings_sit_near_the_shared_end() {
        let v = Junction::new(0).view();
        let between_moves = |x: &&Meeting| v.paths.paths[x.a].0.kind == PathKind::Movement && v.paths.paths[x.b].0.kind == PathKind::Movement;
        let diverging: Vec<&Meeting> = v.paths.meetings.iter().filter(|x| x.kind == MeetingKind::Diverging).filter(between_moves).collect();
        let merging: Vec<&Meeting> = v.paths.meetings.iter().filter(|x| x.kind == MeetingKind::Merging).filter(between_moves).collect();
        assert!(!diverging.is_empty() && !merging.is_empty());
        for x in diverging {
            let (a, b) = (&v.paths.paths[x.a].0, &v.paths.paths[x.b].0);
            assert_eq!(a.from, b.from, "diverging paths leave one street's lanes");
            assert!(x.along_a_mm <= 2_000.0 && x.along_b_mm <= 2_000.0, "{} and {} mm along", x.along_a_mm, x.along_b_mm);
        }
        for x in merging {
            let ((ia, pa), (ib, pb)) = (&v.paths.paths[x.a], &v.paths.paths[x.b]);
            assert_eq!(ia.to, ib.to, "merging paths leave by one street");
            assert!(pa.length() - x.along_a_mm <= 4_000.0 && pb.length() - x.along_b_mm <= 4_000.0, "{} and {} mm along", x.along_a_mm, x.along_b_mm);
        }
    }

    #[test]
    fn move_meeting_counts_equal_conflicts_off_a_ring() {
        for (name, j) in off_ring() {
            let v = j.view();
            let c = v.paths.counts();
            assert_eq!((c.crossing, c.merging, c.diverging), (v.conflicts.crossing, v.conflicts.merging, v.conflicts.diverging), "{name}");
        }
        let v = Junction::new(0).view();
        assert!(v.conflicts.crossing > 0 && v.conflicts.merging > 0 && v.conflicts.diverging > 0, "the four-way has something to count");
    }

    #[test]
    fn ring_meetings_relate_to_the_conflicts_formula() {
        let mut check = |name: &str, v: &JView| {
            let c = v.paths.counts();
            assert!(!v.paths.paths.is_empty(), "{name}");
            assert_eq!(c.crossing, 0, "{name}: same-direction traffic on a ring crosses nothing");
            assert!(c.merging <= v.conflicts.merging, "{name}: {} merging vs {}", c.merging, v.conflicts.merging);
            assert!(c.diverging <= v.conflicts.diverging, "{name}: {} diverging vs {}", c.diverging, v.conflicts.diverging);
        };
        let plain = plain_roundabout().view();
        check("plain", &plain);
        let c = plain.paths.counts();
        assert!(plain.movements.iter().all(|mv| mv.allowed), "every movement of the plain ring is allowed");
        assert_eq!((c.merging, c.diverging), (plain.conflicts.merging, plain.conflicts.diverging), "equal on a four-arm ring");
        assert_eq!(c.merging, 4);
        each_turbo(&mut check);
    }

    #[test]
    fn the_serialized_view_has_no_paths() {
        let v = Junction::new(0).view();
        assert!(!v.paths.paths.is_empty(), "the view has paths");
        let json = serde_json::to_value(&v).unwrap();
        assert!(json.get("paths").is_none());
        let mv = &json["movements"][0];
        assert!(mv.get("entry_lane").is_none() && mv.get("reached").is_none());
        assert!(mv.get("path").is_some(), "the drawing's own path stays");
    }
}
