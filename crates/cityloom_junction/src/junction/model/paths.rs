//! The measured paths people and vehicles follow through a junction (CLM-63), and where they meet.
//!
//! A `Path` is a polyline with cumulative lengths, built from the drawing commands of a movement (`M`, `L`, `Q`, `A`). A
//! heading is a bearing in degrees, clockwise from north, as `geometry::dir` reads it. Pure millimetres: no Leptos, no wording.

use serde_json::Value;

use crate::junction::model::geometry::{P, bearing_of, dist, polyline_crossings, sample_arc, sample_quad};

/// How near two paths must be to count as one path (merged, or not yet diverged), in mm. A placeholder: two turns that leave
/// a street together part slowly (a long left turn is 5 cm off the through path 2.4 m along), so a looser figure would put
/// the split far from where they start.
pub const MERGE_TOL_MM: f64 = 5.0;
/// How near a path must pass a street's way in (or out) of a ring to be traffic it merges with (diverges from), in mm.
/// A placeholder: a polyline of an arc lies up to a few cm off the arc.
pub const RING_PASS_MM: f64 = 500.0;
/// Steps of a quadratic curve, as `read_model::sample_path` takes them.
const QUAD_STEPS: usize = 16;
/// Steps of an arc.
const ARC_STEPS: usize = 32;
/// The step the merging and diverging scans walk along a path, in mm.
const SCAN_MM: f64 = 50.0;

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
    pub fn from_commands(commands: &[Value]) -> Path {
        let num = |c: &Value, i: usize| c[i].as_f64().unwrap_or(0.0);
        let mut pts: Vec<P> = Vec::new();
        for c in commands {
            let last = pts.last().copied().unwrap_or((0.0, 0.0));
            match c[0].as_str() {
                Some("M" | "L") => pts.push((num(c, 1), num(c, 2))),
                Some("Q") => pts.extend(sample_quad(last, (num(c, 1), num(c, 2)), (num(c, 3), num(c, 4)), QUAD_STEPS).into_iter().skip(1)),
                Some("A") => {
                    let to = (num(c, 4), num(c, 5));
                    pts.extend(sample_arc(last, num(c, 1), num(c, 2) != 0.0, num(c, 3) != 0.0, to, ARC_STEPS).into_iter().skip(1));
                }
                _ => {}
            }
        }
        Path::from_points(pts)
    }

    /// The path through `points`, in order; a point on the one before it is dropped.
    pub fn from_points(points: Vec<P>) -> Path {
        let mut kept: Vec<P> = Vec::with_capacity(points.len());
        let mut cum: Vec<f64> = Vec::with_capacity(points.len());
        for p in points {
            match kept.last() {
                Some(&q) => {
                    let d = dist(q, p);
                    if d > 1e-9 {
                        cum.push(cum[cum.len() - 1] + d);
                        kept.push(p);
                    }
                }
                None => {
                    kept.push(p);
                    cum.push(0.0);
                }
            }
        }
        Path { points: kept, cum }
    }

    /// Its length in mm.
    pub fn length(&self) -> f64 {
        self.cum.last().copied().unwrap_or(0.0)
    }

    /// The point and heading `d` mm along, clamped to both ends.
    pub fn at(&self, d: f64) -> PathPoint {
        let n = self.points.len();
        if n == 0 {
            return PathPoint { point: (0.0, 0.0), bearing: 0.0 };
        }
        if n == 1 {
            return PathPoint { point: self.points[0], bearing: 0.0 };
        }
        let d = d.clamp(0.0, self.length());
        let i = self.cum.partition_point(|&c| c <= d).saturating_sub(1).min(n - 2);
        let (p, q) = (self.points[i], self.points[i + 1]);
        let t = (d - self.cum[i]) / (self.cum[i + 1] - self.cum[i]);
        PathPoint { point: (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t), bearing: bearing_of(p, q) }
    }

    /// How far the point of the path nearest `p` is, and how far along the path that point lies.
    fn nearest(&self, p: P) -> (f64, f64) {
        let mut best = (f64::MAX, 0.0);
        if self.points.len() == 1 {
            return (dist(self.points[0], p), 0.0);
        }
        for (i, w) in self.points.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            let len = self.cum[i + 1] - self.cum[i];
            let t = (((p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1)) / (len * len)).clamp(0.0, 1.0);
            let q = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            let d = dist(p, q);
            if d < best.0 {
                best = (d, self.cum[i] + t * len);
            }
        }
        best
    }

    /// How far along this path it comes within `MERGE_TOL_MM` of `other` for good (merging), or first leaves that
    /// range (diverging).
    fn meets(&self, other: &Path, merging: bool) -> f64 {
        let len = self.length();
        let near = |d: f64| other.nearest(self.at(d).point).0 <= MERGE_TOL_MM;
        let steps = (len / SCAN_MM).ceil() as usize;
        if merging {
            // From the far end back to the last place they were apart.
            for k in (0..=steps).rev() {
                let d = (k as f64 * SCAN_MM).min(len);
                if !near(d) {
                    return (d + SCAN_MM).min(len);
                }
            }
            0.0
        } else {
            (0..=steps).map(|k| (k as f64 * SCAN_MM).min(len)).find(|&d| !near(d)).unwrap_or(len)
        }
    }
}

/// One crossing, curb to curb across its middle: its two ends, and the width of its island (0 without one).
#[derive(Clone, Copy, Debug)]
pub struct CrossingLine {
    pub uid: u32,
    pub left: P,
    pub right: P,
    pub island_mm: f64,
}

/// One ride by bicycle, between two streets' mouths.
#[derive(Clone, Copy, Debug)]
pub struct RideLine {
    pub from: u32,
    pub to: u32,
    pub start: P,
    pub end: P,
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
    /// The junction is a roundabout (or a turbo): its movements go round one ring, so they are not counted as crossing.
    pub ring: bool,
}

/// The paths of the movements, the crossings (with their stages) and the rides, in that order.
fn paths_of(moves: &[(PathId, Vec<Value>)], crossings: &[CrossingLine], rides: &[RideLine]) -> Vec<(PathId, Path)> {
    let mut paths: Vec<(PathId, Path)> = moves.iter().map(|(id, commands)| (*id, Path::from_commands(commands))).collect();
    let id = |kind, from, to| PathId { kind, from, to, lane: None };
    for c in crossings {
        paths.push((id(PathKind::Crossing, c.uid, 0), Path::from_points(vec![c.left, c.right])));
        if c.island_mm > 0.0 {
            let span = dist(c.left, c.right).max(1e-9);
            let unit = ((c.right.0 - c.left.0) / span, (c.right.1 - c.left.1) / span);
            let at = |d: f64| (c.left.0 + unit.0 * d, c.left.1 + unit.1 * d);
            let stage = (span - c.island_mm) / 2.0;
            paths.push((id(PathKind::Stage, c.uid, 0), Path::from_points(vec![c.left, at(stage)])));
            paths.push((id(PathKind::Stage, c.uid, 0), Path::from_points(vec![at(span - stage), c.right])));
        }
    }
    for r in rides {
        paths.push((id(PathKind::Ride, r.from, r.to), Path::from_points(vec![r.start, r.end])));
    }
    paths
}

/// Where paths `i` and `j` meet: where they cross and, off a ring, where they merge or diverge.
fn meetings_of(paths: &[(PathId, Path)], (i, j): (usize, usize), ring: bool, meetings: &mut Vec<Meeting>) {
    let ((ia, pa), (ib, pb)) = (&paths[i], &paths[j]);
    let both_moves = ia.kind == PathKind::Movement && ib.kind == PathKind::Movement;
    if ia.from != ib.from && ia.to != ib.to && !(ring && both_moves) {
        for (along_a_mm, along_b_mm) in polyline_crossings(&pa.points, &pb.points) {
            meetings.push(Meeting { kind: MeetingKind::Crossing, a: i, b: j, along_a_mm, along_b_mm, at: pa.at(along_a_mm).point });
        }
    }
    let same_kind = ia.kind == ib.kind && matches!(ia.kind, PathKind::Movement | PathKind::Ride);
    let merging = ia.to == ib.to;
    if same_kind && !ring && (merging || ia.from == ib.from) {
        let (along_a_mm, along_b_mm) = (pa.meets(pb, merging), pb.meets(pa, merging));
        let kind = if merging { MeetingKind::Merging } else { MeetingKind::Diverging };
        meetings.push(Meeting { kind, a: i, b: j, along_a_mm, along_b_mm, at: pa.at(along_a_mm).point });
    }
}

impl JunctionPaths {
    /// The paths of a junction: one for each movement in `moves` (its id and drawing commands), one across each crossing
    /// (and two stages when it has an island), one for each ride, and where they meet.
    pub fn build(moves: &[(PathId, Vec<Value>)], crossings: &[CrossingLine], rides: &[RideLine], ring: bool) -> JunctionPaths {
        let paths = paths_of(moves, crossings, rides);
        let mut meetings = Vec::new();
        for i in 0..paths.len() {
            for j in i + 1..paths.len() {
                meetings_of(&paths, (i, j), ring, &mut meetings);
            }
        }
        let mut built = JunctionPaths { paths, meetings, ring };
        if ring {
            built.ring_meetings();
        }
        built
    }

    /// On a ring, a street's way in merges with the traffic going round past it, and its way out diverges from it: one
    /// meeting for each street with a path in (out), at the first point of its path on the ring (the last), with the
    /// nearest path of another street that passes it within `RING_PASS_MM`.
    fn ring_meetings(&mut self) {
        let moves: Vec<usize> = (0..self.paths.len()).filter(|&i| self.paths[i].0.kind == PathKind::Movement).collect();
        let mut found = Vec::new();
        for merging in [true, false] {
            let mut streets: Vec<u32> = moves.iter().map(|&i| if merging { self.paths[i].0.from } else { self.paths[i].0.to }).collect();
            streets.sort_unstable();
            streets.dedup();
            for uid in streets {
                let own = |i: usize| if merging { self.paths[i].0.from } else { self.paths[i].0.to };
                let Some(&a) = moves.iter().find(|&&i| own(i) == uid) else { continue };
                let path = &self.paths[a].1;
                let n = path.points.len();
                // The point after the mouth where it joins the ring; before the mouth where it leaves it.
                let k = if n < 2 {
                    0
                } else if merging {
                    1
                } else {
                    n - 2
                };
                let spot = path.points[k];
                let best = moves
                    .iter()
                    .filter(|&&i| self.paths[i].0.from != uid && self.paths[i].0.to != uid)
                    .map(|&i| (i, self.paths[i].1.nearest(spot)))
                    .filter(|(_, (d, _))| *d <= RING_PASS_MM)
                    .min_by(|x, y| x.1.0.total_cmp(&y.1.0));
                if let Some((b, (_, along_b_mm))) = best {
                    let kind = if merging { MeetingKind::Merging } else { MeetingKind::Diverging };
                    found.push(Meeting { kind, a, b, along_a_mm: path.cum[k], along_b_mm, at: spot });
                }
            }
        }
        self.meetings.extend(found);
    }

    /// The paths of one kind.
    pub fn of_kind(&self, kind: PathKind) -> Vec<&(PathId, Path)> {
        self.paths.iter().filter(|(id, _)| id.kind == kind).collect()
    }

    /// The path of the movement from street `from` to street `to`, if it has one.
    pub fn movement(&self, from: u32, to: u32) -> Option<&Path> {
        self.paths.iter().find(|(id, _)| id.kind == PathKind::Movement && id.from == from && id.to == to).map(|(_, p)| p)
    }

    /// The path across street `uid`'s crossing, if it has one.
    pub fn crossing(&self, uid: u32) -> Option<&Path> {
        self.paths.iter().find(|(id, _)| id.kind == PathKind::Crossing && id.from == uid).map(|(_, p)| p)
    }

    /// The meetings of the movement paths alone, counted as `Conflicts` counts them: off a ring one crossing for each crossing
    /// pair of distinct `from` and `to`, and for each street one fewer merging (diverging) than the paths that share its `to`
    /// (`from`); on a ring the arms that have a merge (diverge) meeting.
    pub fn counts(&self) -> MeetingCounts {
        let kind_of = |i: usize| self.paths[i].0.kind;
        let moves = |x: &&Meeting| kind_of(x.a) == PathKind::Movement && kind_of(x.b) == PathKind::Movement;
        let of = |kind: MeetingKind| self.meetings.iter().filter(move |x| x.kind == kind).filter(moves);
        let mut pairs: Vec<(usize, usize)> = of(MeetingKind::Crossing).map(|x| (x.a, x.b)).collect();
        pairs.sort_unstable();
        pairs.dedup();
        // The streets meeting at one end: the paths in meetings there, one fewer than they are.
        let at_streets = |kind: MeetingKind, merging: bool| {
            let street = |i: usize| if merging { self.paths[i].0.to } else { self.paths[i].0.from };
            let mut ends: Vec<(u32, usize)> = of(kind).flat_map(|x| [(street(x.a), x.a), (street(x.b), x.b)]).collect();
            ends.sort_unstable();
            ends.dedup();
            ends
        };
        let (merging, diverging) = if self.ring {
            // Round a ring, each street with a meeting at its way in (out) counts once.
            let arms = |kind: MeetingKind, merging: bool| {
                let mut uids: Vec<u32> = of(kind).map(|x| if merging { self.paths[x.a].0.from } else { self.paths[x.a].0.to }).collect();
                uids.sort_unstable();
                uids.dedup();
                uids.len()
            };
            (arms(MeetingKind::Merging, true), arms(MeetingKind::Diverging, false))
        } else {
            let one_fewer = |ends: Vec<(u32, usize)>| {
                let mut streets: Vec<u32> = ends.iter().map(|e| e.0).collect();
                streets.dedup();
                streets.iter().map(|&u| ends.iter().filter(|e| e.0 == u).count() - 1).sum()
            };
            (one_fewer(at_streets(MeetingKind::Merging, true)), one_fewer(at_streets(MeetingKind::Diverging, false)))
        };
        MeetingCounts { crossing: pairs.len(), merging, diverging }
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
