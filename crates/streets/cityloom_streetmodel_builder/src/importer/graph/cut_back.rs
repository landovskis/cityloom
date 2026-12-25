//! How far a junction cuts back its roads, so that none lies over another.

use std::collections::BTreeMap;

use geom::{Angle, Distance, EPSILON_DIST, InfiniteLine, PolyLine, Pt2D, Ring};

use super::{Graph, NodeNo, Road, RoadNo};

/// The roads that part from another, or join it, at a small angle.
const RAMPS: [&str; 6] = ["motorway", "motorway_link", "trunk_link", "primary_link", "secondary_link", "tertiary_link"];

/// How long the place is where a ramp and its road part, in metres.
const MERGE_M: f64 = 5.0;

/// A road that ends at a junction, with its two edges.
struct Sides {
    id: RoadNo,
    half: Distance,
    middle: PolyLine,
    edges: [PolyLine; 2],
}

/// How far a dead end reaches into its street: as far as the street is wide, less where the street is short.
fn dead_end(length: Distance, width: Distance) -> Distance {
    if length > width + Distance::meters(1.0) { width } else { 0.4 * length }
}

/// The same where the street leaves the area: one shorter than three times its width is made that long first, so the cut
/// can be below zero.
fn edge_of_area(length: Distance, width: Distance) -> Distance {
    length - length.max(3.0 * width) + width
}

/// How far two streets that go on into each other are cut back; none where one is too short for it.
fn going_on(lengths: [Distance; 2]) -> Option<[Distance; 2]> {
    let (much, little) = (Distance::meters(1.0), Distance::meters(0.1));
    let cut = |length: Distance| if length > 2.0 * much { much } else { little };
    lengths.iter().all(|length| *length >= 2.0 * little).then(|| lengths.map(cut))
}

impl Graph {
    /// How far a junction cuts back each of its roads, below zero where it makes one longer; none where there is no
    /// answer.
    pub(super) fn cuts_at(&self, at: NodeNo) -> Option<Vec<(RoadNo, Distance)>> {
        let junction = &self.junctions[&at];
        let length = |id: RoadNo| self.roads[&id].uncut_middle(self.left_hand).length();
        match junction.roads[..] {
            [] => Some(Vec::new()),
            [id] => {
                let rule = if junction.edge { edge_of_area } else { dead_end };
                Some(vec![(id, rule(length(id), self.roads[&id].width()))])
            }
            [a, b] => going_on([length(a), length(b)]).map(|[of_a, of_b]| vec![(a, of_a), (b, of_b)]),
            _ if !junction.kept_ends.is_empty() => Some(self.to_kept_ends(at)),
            _ => Some(self.beside_a_ramp(at).unwrap_or_else(|| self.to_corners(at))),
        }
    }
}

impl Graph {
    /// The cuts of three roads or more: where the edges of two neighbours meet, nearest the junction, is the corner
    /// between them, and both are cut back to it. Of the two sides of a road the one that is cut farther counts.
    fn to_corners(&self, at: NodeNo) -> Vec<(RoadNo, Distance)> {
        let roads = &self.junctions[&at].roads;
        let places = self.rough_places(at);
        let middles: BTreeMap<RoadNo, PolyLine> = roads.iter().map(|id| (*id, self.middle_from(*id, at))).collect();
        let mut cuts: BTreeMap<RoadNo, Distance> = roads.iter().map(|id| (*id, Distance::ZERO)).collect();
        for (i, one) in roads.iter().enumerate() {
            let two = &roads[(i + 1) % roads.len()];
            // clockwise, the right side of a road seen from the junction faces the next one
            let (Some([_, edge]), Some([next_edge, _])) = (self.edges_from(*one, at), self.edges_from(*two, at)) else { continue };
            let Some(corner) = corner_of(&edge, &next_edge) else { continue };
            // two roads between the same junctions meet at the other one as well
            let other = self.roads[one].other_end(at);
            if other == self.roads[two].other_end(at) && places[&other].dist_to(corner) < places[&at].dist_to(corner) {
                continue;
            }
            for (id, edge) in [(one, &edge), (two, &next_edge)] {
                if let Some((cut, _)) = along_at(&edge.reversed(), corner).and_then(|along| cut_square(&middles[id], corner, along)) {
                    let farthest = cuts.get_mut(id).expect("each road has a cut");
                    *farthest = cut.max(*farthest);
                }
            }
        }
        cuts.into_iter().collect()
    }

    /// The cuts of a junction that others were folded into: each road ends where it did before.
    fn to_kept_ends(&self, at: NodeNo) -> Vec<(RoadNo, Distance)> {
        let junction = &self.junctions[&at];
        let cut = |id: RoadNo| {
            let end = junction.kept_ends.get(&(id, self.roads[&id].from == at))?;
            cut_at(&self.middle_from(id, at), *end)
        };
        junction.roads.iter().map(|id| (*id, cut(*id).unwrap_or(Distance::ZERO))).collect()
    }

    /// The cuts of three roads of which one is a ramp: at a small angle their corner lies far along, so only the narrow
    /// road and the one it leaves are cut back to it, and the third road goes on to where they part. None where that
    /// does not work out.
    fn beside_a_ramp(&self, at: NodeNo) -> Option<Vec<(RoadNo, Distance)>> {
        let roads: [RoadNo; 3] = self.junctions[&at].roads[..].try_into().ok()?;
        if !roads.iter().any(|id| RAMPS.contains(&self.roads[id].highway.as_str())) {
            return None;
        }
        let mut sides = Vec::new();
        for id in roads {
            // each line ends at the junction, to find the corner that is the farthest from it
            let middle = self.middle_from(id, at).reversed();
            let half = self.roads[&id].width() / 2.0;
            sides.push(Sides { id, half, edges: [middle.shift_left(half).ok()?, middle.shift_right(half).ok()?], middle });
        }
        // the narrowest; of two as narrow, one that leaves the junction
        sides.sort_by_key(|side| (side.half, self.roads[&side.id].to == at));
        let [thin, others @ ..] = &sides[..] else { return None };
        let mut best: Option<((Distance, Pt2D), (Distance, Pt2D), &Sides)> = None;
        for edge in &thin.edges {
            for wide in others.iter().rev() {
                for wide_edge in &wide.edges {
                    if edge == wide_edge {
                        return None;
                    }
                    let Some((corner, along)) = edge.intersection(wide_edge) else { continue };
                    let cut = cut_square(&thin.middle.reversed(), corner, along)?;
                    let past = cut_square(&wide.middle.reversed(), corner, along_at(wide_edge, corner)?)?;
                    if best.is_none_or(|((farthest, _), ..)| cut.0 > farthest) {
                        best = Some((cut, past, wide));
                    }
                }
            }
        }
        let ((cut, end), (past, parting), beside) = best?;
        let third = others.iter().find(|side| side.id != beside.id)?;
        // it can only go on along the other where the two are in line
        let shared = beside.middle.safe_get_slice_starting_at(parting)?;
        if shared.length() <= Distance::meters(MERGE_M) + 3.0 * EPSILON_DIST {
            return None;
        }
        let shared = shared.maybe_exact_slice(Distance::meters(MERGE_M), shared.length()).ok()?;
        let longer = third.middle.clone().extend(shared.reversed()).ok()?;
        let third_cut = third.middle.length() - longer.length();
        let lines = BTreeMap::from([
            (thin.id, thin.middle.safe_get_slice_ending_at(end)?),
            (beside.id, beside.middle.safe_get_slice_ending_at(parting)?),
            (third.id, longer),
        ]);
        self.corners_differ(at, &lines).then(|| vec![(thin.id, cut), (beside.id, past), (third.id, third_cut)])
    }

    /// Whether the corners of the ends of some roads, given by their middles up to a junction, are places of their own
    /// but for those of neighbours: where they are not, nothing lies between the roads.
    fn corners_differ(&self, at: NodeNo, middles: &BTreeMap<RoadNo, PolyLine>) -> bool {
        let corners = self.junctions[&at].roads.iter().map(|id| {
            let road = &self.roads[id];
            let (middle, half) = (&middles[id], road.width() / 2.0);
            Some(if road.from == at {
                let middle = middle.reversed();
                [middle.shift_left(half).ok()?.first_pt(), middle.shift_right(half).ok()?.first_pt()]
            } else {
                [middle.shift_right(half).ok()?.last_pt(), middle.shift_left(half).ok()?.last_pt()]
            })
        });
        let Some(mut corners) = corners.collect::<Option<Vec<_>>>().map(|ends| ends.concat()) else { return false };
        corners.push(corners[0]);
        Ring::deduping_new(corners).is_ok()
    }

    /// The whole middle of a road, from one of its junctions on.
    fn middle_from(&self, id: RoadNo, at: NodeNo) -> PolyLine {
        let road: &Road = &self.roads[&id];
        let middle = road.uncut_middle(self.left_hand);
        if road.from == at { middle } else { middle.reversed() }
    }

    /// The left and the right edge of a road, seen from one of its junctions and starting there; none where its line
    /// bends too tightly for them.
    fn edges_from(&self, id: RoadNo, at: NodeNo) -> Option<[PolyLine; 2]> {
        let road = &self.roads[&id];
        let (middle, half) = (road.uncut_middle(self.left_hand), road.width() / 2.0);
        // moving a line aside does not give the same line for its two directions, so it is done in the road's own
        let (left, right) = (middle.shift_left(half).ok()?, middle.shift_right(half).ok()?);
        Some(if road.from == at { [left, right] } else { [right.reversed(), left.reversed()] })
    }

    /// About where a junction and its neighbours are: where the last of the roads there ends.
    fn rough_places(&self, at: NodeNo) -> BTreeMap<NodeNo, Pt2D> {
        let ends = self.junctions[&at].roads.iter().flat_map(|id| {
            let middle = self.middle_from(*id, at);
            [(at, middle.first_pt()), (self.roads[id].other_end(at), middle.last_pt())]
        });
        ends.collect()
    }
}

/// Where two edges that start at a junction meet first.
fn corner_of(edge: &PolyLine, other: &PolyLine) -> Option<Pt2D> {
    let (corner, _) = edge.intersection(other)?;
    Some(if edge.first_pt() == other.first_pt() { edge.first_pt() } else { corner })
}

/// The direction of a road's edge, given from its far end, at a corner on it. Where it bends there, the part before the
/// corner says it.
fn along_at(edge: &PolyLine, corner: Pt2D) -> Option<Angle> {
    edge.dist_along_of_point(corner).map(|(_, along)| along)
}

/// How much of a road's middle, from the junction on, lies before the line through a corner and square to the direction
/// of the road's edge there; and where on the middle that is.
fn cut_square(middle: &PolyLine, corner: Pt2D, along: Angle) -> Option<(Distance, Pt2D)> {
    let square = InfiniteLine::from_pt_angle(corner, along.rotate_degs(90.0));
    let hits = middle.lines().filter_map(|line| line.intersection_infinite(&square));
    hits.filter_map(|hit| Some((cut_at(middle, hit)?, hit))).min_by_key(|(cut, _)| *cut)
}

/// How much of a road's middle, from the junction on, a cut at a point of it takes; none where that is all of it.
fn cut_at(middle: &PolyLine, point: Pt2D) -> Option<Distance> {
    middle.safe_get_slice_starting_at(point).map(|left| middle.length() - left.length())
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Map, at, laid_out, two_crossings};
    use super::*;

    fn m(metres: f64) -> Distance {
        Distance::meters(metres)
    }

    #[test]
    fn a_dead_end_is_cut_back_by_its_width_or_by_two_fifths_of_a_short_street() {
        assert_eq!(dead_end(m(100.0), m(6.0)), m(6.0));
        assert_eq!(dead_end(m(7.0), m(6.0)), m(2.8), "no longer than its width and a metre");
    }

    #[test]
    fn a_street_that_leaves_the_area_is_first_made_three_widths_long() {
        assert_eq!(edge_of_area(m(100.0), m(6.0)), m(6.0));
        assert_eq!(edge_of_area(m(5.0), m(6.0)), m(-7.0), "18 m long, then 12 m");
    }

    #[test]
    fn two_streets_are_cut_back_a_little() {
        assert_eq!(going_on([m(50.0), m(2.0)]), Some([m(1.0), m(0.1)]));
        assert_eq!(going_on([m(50.0), m(0.19)]), None);
    }

    #[test]
    fn a_junction_of_one_or_two_roads_uses_those_rules() {
        let map = Map::default().node(1, 0.0, 0.0).node(2, 50.0, 0.0).node(3, 100.0, 50.0);
        let graph = laid_out(&map.way(10, &[1, 2], &[]).way(11, &[2, 3], &[("name", "B")]));
        let width = graph.roads[&RoadNo(0)].width();
        for (node, roads, want) in [(1, 1, width), (2, 2, m(1.0))] {
            let cuts = graph.cuts_at(at(&graph, node)).expect("the streets are long enough");
            assert_eq!(cuts.len(), roads);
            assert!(cuts.iter().all(|(_, cut)| (*cut - want).abs() < m(0.001)), "{cuts:?} at {node}");
        }
    }

    /// How far the junction at a node cuts back the first road of a way that ends there.
    fn cut_of(graph: &Graph, node: i64, way: i64) -> Distance {
        let cuts = graph.cuts_at(at(graph, node)).expect("the junction has an answer");
        cuts.iter().find(|(id, _)| graph.roads[id].ways[0].0 == way).unwrap_or_else(|| panic!("way {way} does not end at {node}")).1
    }

    fn half_width(graph: &Graph, way: i64) -> Distance {
        graph.roads.values().find(|road| road.ways[0].0 == way).expect("the way has a road").width() / 2.0
    }

    #[track_caller]
    fn assert_near(is: Distance, want: Distance) {
        assert!((is - want).abs() < m(0.005), "{is} is not {want}");
    }

    /// Node 1 with others round it, 100 m off.
    fn round_one() -> Map {
        Map::default().node(1, 100.0, 100.0).node(2, 0.0, 100.0).node(3, 200.0, 100.0).node(4, 100.0, 200.0).node(5, 100.0, 0.0)
    }

    #[test]
    fn a_square_crossing_cuts_each_street_by_half_the_other() {
        let graph = laid_out(&two_crossings(100.0));
        let cuts = graph.cuts_at(at(&graph, 2)).expect("a crossing has an answer");
        assert_eq!(cuts.len(), 4);
        for (_, cut) in cuts {
            assert_near(cut, half_width(&graph, 10));
        }
    }

    #[test]
    fn a_slanted_street_is_cut_farther() {
        let map = round_one().node(6, 180.0, 180.0);
        let graph = laid_out(&map.way(10, &[2, 1], &[]).way(11, &[1, 3], &[]).way(12, &[1, 6], &[]));
        let (half, eighth) = (half_width(&graph, 10), 22.5_f64.to_radians().tan());
        assert_near(cut_of(&graph, 1, 12), half / eighth);
        assert_near(cut_of(&graph, 1, 11), half / eighth);
        assert_near(cut_of(&graph, 1, 10), half * eighth);
    }

    #[test]
    fn a_wider_street_cuts_the_others_farther() {
        let graph = laid_out(&round_one().way(10, &[2, 1, 3], &[("lanes", "4")]).way(11, &[4, 1, 5], &[]));
        assert!(half_width(&graph, 10) > half_width(&graph, 11) + m(1.0));
        assert_near(cut_of(&graph, 1, 11), half_width(&graph, 10));
        assert_near(cut_of(&graph, 1, 10), half_width(&graph, 11));
    }

    #[test]
    fn the_longer_of_the_cuts_from_its_two_sides_counts() {
        // a wide street to the north, a narrow one to the south
        let graph = laid_out(&round_one().way(10, &[2, 1, 3], &[]).way(11, &[1, 4], &[("lanes", "4")]).way(12, &[1, 5], &[]));
        assert_near(cut_of(&graph, 1, 10), half_width(&graph, 11));
    }

    #[test]
    fn a_hairpin_tighter_than_its_street_does_not_panic() {
        let mut graph = laid_out(&round_one().way(10, &[1, 2], &[]).way(11, &[1, 4], &[]).way(12, &[1, 5], &[]));
        let node = at(&graph, 1);
        let bent = graph.roads.values().find(|road| road.ways[0].0 == 10).expect("the way has a road").id;
        let (start, width) = (graph.roads[&bent].line.first_pt(), 2.0 * half_width(&graph, 10));
        // out and back, its two halves as far apart as it is wide: one of its edges folds onto itself
        let out = start.offset(-50.0, 0.0);
        let back = [out.offset(0.0, width.inner_meters()), start.offset(0.0, width.inner_meters())];
        graph.road_mut(bent).line = PolyLine::must_new(vec![start, out, back[0], back[1]]);
        assert_eq!(graph.edges_from(bent, node), None);
        let cuts = graph.cuts_at(node).expect("an answer");
        assert_eq!(cuts.len(), 3);
        assert_eq!(cuts.iter().find(|(id, _)| *id == bent).expect("it is told").1, m(0.0));
    }

    #[test]
    fn streets_too_short_to_be_cut_have_no_answer() {
        let map = round_one().node(6, 100.1, 100.0);
        let graph = laid_out(&map.way(10, &[2, 1], &[]).way(11, &[1, 6], &[]));
        assert_eq!(graph.cuts_at(at(&graph, 1)), None);
    }

    #[test]
    fn a_short_street_that_leaves_the_area_is_made_longer() {
        // the area ends 5 m west of the crossing at node 1
        let map = round_one().way(10, &[2, 1, 3], &[]).way(11, &[4, 1, 5], &[]);
        let (doc, config) = map.read(Some([(95.0, 0.0), (200.0, 200.0)]));
        let (mut graph, _) = super::super::cut::cut(&doc, &config);
        graph.lay_out_all();
        let short = graph.roads.values().find(|road| road.line.length() < m(6.0)).expect("the street is cut at the area");
        let edge = if graph.junctions[&short.from].edge { short.from } else { short.to };
        assert_near(graph.cuts_at(edge).expect("an answer")[0].1, short.line.length() - short.width() * 2.0);
    }

    #[test]
    fn streets_over_each_other_have_finite_cuts() {
        let map = round_one().way(10, &[2, 1], &[]).way(11, &[2, 1], &[]).way(12, &[1, 4], &[]).way(13, &[1, 4], &[]);
        let graph = laid_out(&map);
        let cuts = graph.cuts_at(at(&graph, 1)).expect("an answer");
        assert!(cuts.len() == 4 && cuts.iter().all(|(_, cut)| *cut >= m(0.0) && *cut < m(100.0)), "{cuts:?}");
    }

    #[test]
    fn a_collision_at_the_far_end_of_a_ring_does_not_count() {
        // two streets from 1 to 4 that leave 1 in line, to the west and the east, and come together at 4; a third leaves 1
        // to the south
        let map = round_one().way(10, &[1, 2, 4], &[]).way(11, &[1, 3, 4], &[]).way(12, &[1, 5], &[]);
        let graph = laid_out(&map);
        assert_near(cut_of(&graph, 1, 10), half_width(&graph, 12));
        assert_near(cut_of(&graph, 1, 11), half_width(&graph, 12));
    }

    /// Two crossings 5 m apart folded into one junction, and where each road that is left ended there before.
    fn folded() -> (Graph, NodeNo, BTreeMap<RoadNo, Pt2D>) {
        let mut graph = laid_out(&two_crossings(5.0));
        let near = [at(&graph, 2), at(&graph, 3)];
        let end = |road: &Road| if near.contains(&road.from) { road.middle.first_pt() } else { road.middle.last_pt() };
        let ends = graph.roads.values().filter(|road| !road.swallowed).map(|road| (road.id, end(road))).collect();
        super::super::fold::fold(&mut graph);
        let kept = at(&graph, 2);
        (graph, kept, ends)
    }

    #[test]
    fn after_a_fold_streets_are_cut_where_they_ended() {
        let (graph, kept, ends) = folded();
        let cuts = graph.cuts_at(kept).expect("an answer");
        assert_eq!(cuts.len(), 6);
        for (id, cut) in cuts {
            let (is, _) = graph.middle_from(id, kept).dist_along(cut).expect("the cut is on the road");
            assert!(is.dist_to(ends[&id]) < m(0.001), "{is} is not {}", ends[&id]);
        }
    }

    #[test]
    fn a_road_with_no_kept_end_is_not_cut_after_a_fold() {
        let (mut graph, kept, _) = folded();
        let (road, _) = *graph.junctions[&kept].kept_ends.keys().next().expect("ends are kept");
        graph.junction_mut(kept).kept_ends.retain(|(id, _), _| *id != road);
        let uncut: Vec<_> = graph.cuts_at(kept).expect("an answer").into_iter().filter(|(_, cut)| *cut == m(0.0)).collect();
        assert_eq!(uncut, [(road, m(0.0))]);
    }

    #[test]
    fn a_kept_end_counts_where_it_is_on_the_road_and_leaves_some_of_it() {
        let (mut graph, kept, _) = folded();
        let (road, start) = *graph.junctions[&kept].kept_ends.keys().next().expect("ends are kept");
        let middle = graph.middle_from(road, kept);
        let twenty = middle.dist_along(m(20.0)).expect("the road is longer").0;
        for (end, want) in [(twenty, 20.0), (twenty.offset(5.0, 5.0), 0.0), (middle.last_pt(), 0.0)] {
            graph.junction_mut(kept).kept_ends.insert((road, start), end);
            let cuts = graph.cuts_at(kept).expect("an answer");
            assert_near(cuts.iter().find(|(id, _)| *id == road).expect("the road is told").1, m(want));
        }
    }

    /// A one-way motorway from 2 through 1 to 3, and a way that leaves it at 1 to go back beside it at an angle.
    fn motorway(ramp: &str, degrees: f64) -> Graph {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let map = Map::default().node(1, 300.0, 100.0).node(2, 0.0, 100.0).node(3, 600.0, 100.0).node(4, 300.0 - 250.0 * cos, 100.0 + 250.0 * sin);
        let wide = [("highway", "motorway"), ("lanes", "3"), ("oneway", "yes")];
        laid_out(&map.way(10, &[2, 1], &wide).way(11, &[1, 3], &wide).way(12, &[1, 4], &[("highway", ramp), ("lanes", "1"), ("oneway", "yes")]))
    }

    #[test]
    fn a_ramp_is_cut_where_it_leaves_the_motorway() {
        let graph = motorway("motorway_link", 20.0);
        let (sin, cos) = 20.0_f64.to_radians().sin_cos();
        let (wide, thin) = (half_width(&graph, 10), half_width(&graph, 12));
        let past = (thin + wide * cos) / sin;
        assert_near(cut_of(&graph, 1, 12), (wide + thin * cos) / sin);
        assert_near(cut_of(&graph, 1, 10), past);
        assert_near(cut_of(&graph, 1, 11), m(5.0) - past);
    }

    #[test]
    fn a_ramp_that_leaves_at_a_right_angle_is_a_crossing() {
        let graph = motorway("motorway_link", 90.0);
        assert_eq!(graph.cuts_at(at(&graph, 1)).map(BTreeMap::from_iter), Some(graph.to_corners(at(&graph, 1)).into_iter().collect()));
    }

    #[test]
    fn a_road_that_is_no_ramp_does_not_make_the_next_one_longer() {
        let map = round_one().node(6, 20.0, 130.0);
        let graph = laid_out(&map.way(10, &[2, 1], &[]).way(11, &[1, 3], &[("name", "B")]).way(12, &[1, 6], &[]));
        assert!(graph.cuts_at(at(&graph, 1)).expect("an answer").iter().all(|(_, cut)| *cut >= m(0.0)));
    }

    #[test]
    fn corners_that_fall_on_each_other_leave_nothing_between_the_roads() {
        let graph = motorway("motorway_link", 20.0);
        let node = at(&graph, 1);
        let roads = &graph.junctions[&node].roads;
        let mut middles: BTreeMap<_, _> = roads.iter().map(|id| (*id, graph.middle_from(*id, node).reversed())).collect();
        for middle in middles.values_mut() {
            *middle = middle.maybe_exact_slice(m(0.0), middle.length() - m(60.0)).expect("each is longer");
        }
        assert!(graph.corners_differ(node, &middles));
        // the two halves of the motorway are as wide as each other: over each other, their corners are the same two
        let halves: Vec<_> = roads.iter().filter(|id| graph.roads[id].ways[0].0 != 12).collect();
        let one = middles[halves[0]].clone();
        middles.insert(*halves[1], if graph.roads[halves[0]].to == graph.roads[halves[1]].to { one } else { one.shift_right(m(0.0)).expect("the same line") });
        assert!(!graph.corners_differ(node, &middles));
    }

    #[test]
    fn the_edges_of_a_road_are_the_same_lines_from_both_its_ends() {
        // `geom` cuts the corner of an edge off at a bend after a long part, so at one end of this road only
        let map = Map::default().node(1, 0.0, 0.0).node(2, 900.0, 0.0).node(3, 950.0, 60.0);
        let graph = laid_out(&map.way(10, &[1, 2, 3], &[]));
        let id = RoadNo(0);
        let [left, right] = graph.edges_from(id, graph.roads[&id].from).expect("it has edges");
        let [other_left, other_right] = graph.edges_from(id, graph.roads[&id].to).expect("it has edges");
        assert_eq!([left, right], [other_right.reversed(), other_left.reversed()]);
    }

    #[test]
    fn at_a_bend_the_part_of_an_edge_before_it_gives_the_direction() {
        let edge = PolyLine::must_new(vec![Pt2D::new(0.0, 0.0), Pt2D::new(10.0, 0.0), Pt2D::new(10.0, 10.0)]);
        assert_eq!(along_at(&edge, Pt2D::new(10.0, 0.0)), Some(Angle::degrees(0.0)));
        assert_eq!(along_at(&edge, Pt2D::new(5.0, 5.0)), None, "it is not on the edge");
    }
}
