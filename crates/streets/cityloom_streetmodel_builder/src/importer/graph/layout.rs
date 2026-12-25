//! Lays out a junction: its roads cut back as `cut_back` says, and its place in the middle of their ends.

use geom::{Distance, PolyLine, Pt2D};

use super::{Graph, Junction, NodeNo, Road, RoadNo};
use crate::importer::middle::{StreetEnd, middle_of};

impl Graph {
    /// Puts every junction's roads in order and lays it out.
    pub fn lay_out_all(&mut self) {
        for at in self.junctions.keys().copied().collect::<Vec<_>>() {
            self.sort(at);
            self.lay_out(at);
        }
    }

    /// Cuts the roads of a junction back, and puts it in the middle of their ends.
    pub fn lay_out(&mut self, at: NodeNo) {
        // where there is no answer they stay cut back as they were
        for (id, cut) in self.cuts_at(at).unwrap_or_default() {
            let road = self.road_mut(id);
            let end = if road.from == at { &mut road.cut_start } else { &mut road.cut_end };
            *end = cut;
        }
        let roads = self.junctions[&at].roads.clone();
        let left_hand = self.left_hand;
        for id in roads {
            let road = self.road_mut(id);
            let whole = road.uncut_middle(left_hand);
            match trimmed(whole.clone(), road.cut_start, road.cut_end) {
                Some(middle) => road.middle = middle,
                None => {
                    road.middle = whole;
                    road.swallowed = true;
                }
            }
        }
        if let Some(place) = self.place_of(at) {
            self.junction_mut(at).place = place;
        }
    }

    /// The place its roads give a junction; none where it has no road.
    fn place_of(&self, at: NodeNo) -> Option<Pt2D> {
        let junction = &self.junctions[&at];
        if let [id] = junction.roads[..] {
            let road = &self.roads[&id];
            let (middle, cut) = if road.from == at { (road.middle.reversed(), road.cut_start) } else { (road.middle.clone(), road.cut_end) };
            // the street goes on past its end, out of the area or over half of what a dead end takes
            let past = if junction.edge { road.width() / 2.0 } else { cut / 2.0 };
            return Some(middle.last_pt().project_away(past, middle.last_line().angle()));
        }
        let ends = junction.roads.iter().map(|id| {
            let road = &self.roads[id];
            let points = road.middle.points();
            let (end, next) = if road.from == at { (points[0], points[1]) } else { (points[points.len() - 1], points[points.len() - 2]) };
            StreetEnd { at: [end.x(), end.y()], next: [next.x(), next.y()], half_width_m: road.width().inner_meters() / 2.0 }
        });
        middle_of(&ends.collect::<Vec<_>>()).map(|[x, y]| Pt2D::new(x, y))
    }

    /// Puts the roads of a junction in clockwise order.
    pub fn sort(&mut self, at: NodeNo) {
        let lines: Vec<(RoadNo, PolyLine)> = self.junctions[&at].roads.iter().map(|id| (*id, self.roads[id].line_to(at))).collect();
        if lines.len() < 2 {
            return;
        }
        let center = Pt2D::center(&lines.iter().map(|(_, line)| line.last_pt()).collect::<Vec<_>>());
        // where a road bends away its far end says nothing of its place here, so all are looked at as far as the shortest goes
        let shortest = lines.iter().map(|(_, line)| line.length()).min().expect("there are two roads or more");
        let mut placed: Vec<(i64, RoadNo)> =
            lines.iter().map(|(id, line)| (line.must_dist_along(line.length() - shortest).0.angle_to(center).normalized_degrees() as i64, *id)).collect();
        placed.sort_by_key(|(degrees, _)| *degrees);
        self.junction_mut(at).roads = placed.into_iter().map(|(_, id)| id).collect();
    }

    /// Takes a road out. Each of its junctions is laid out at once, one after the other: that can leave nothing of
    /// another road for a moment, which counts (`Road::swallowed`).
    pub fn remove(&mut self, id: RoadNo) -> Road {
        let road = self.roads.remove(&id).expect("the road is in the graph");
        for end in [road.from, road.to] {
            self.junction_mut(end).roads.retain(|other| *other != id);
            self.lay_out(end);
        }
        road
    }

    /// Puts a road in, and lays out each of its junctions at once.
    pub fn insert(&mut self, road: Road) {
        let (id, ends) = (road.id, [road.from, road.to]);
        self.roads.insert(id, road);
        for end in ends {
            self.junction_mut(end).roads.push(id);
            self.sort(end);
            self.lay_out(end);
        }
    }

    pub(super) fn road_mut(&mut self, id: RoadNo) -> &mut Road {
        self.roads.get_mut(&id).expect("the road is in the graph")
    }

    pub(super) fn junction_mut(&mut self, id: NodeNo) -> &mut Junction {
        self.junctions.get_mut(&id).expect("the junction is in the graph")
    }
}

impl Road {
    pub(super) fn other_end(&self, at: NodeNo) -> NodeNo {
        if self.from == at { self.to } else { self.from }
    }

    /// Its line, turned to end at one of its junctions.
    pub(super) fn line_to(&self, at: NodeNo) -> PolyLine {
        if self.from == at { self.line.reversed() } else { self.line.clone() }
    }
}

/// What is left of a line cut back at both ends, or made longer where a cut is below zero; none when it is nothing.
fn trimmed(mut line: PolyLine, start: Distance, end: Distance) -> Option<PolyLine> {
    if start + end > line.length() {
        return None;
    }
    if start > Distance::ZERO {
        line = line.maybe_exact_slice(start, line.length()).ok()?;
    } else if start < Distance::ZERO {
        line = line.reversed().extend_to_length(line.length() - start).reversed();
    }
    if end > Distance::ZERO {
        line = line.maybe_exact_slice(Distance::ZERO, line.length() - end).ok()?;
    } else if end < Distance::ZERO {
        line = line.extend_to_length(line.length() - end);
    }
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Map, assert_whole, at, between, laid_out, two_crossings};
    use super::*;

    fn m(metres: f64) -> Distance {
        Distance::meters(metres)
    }

    #[test]
    fn a_line_is_cut_back_at_both_ends_or_made_longer() {
        let line = PolyLine::must_new(vec![Pt2D::new(0.0, 0.0), Pt2D::new(10.0, 0.0)]);
        let ends = |start, end| trimmed(line.clone(), m(start), m(end)).map(|l| (l.first_pt().x(), l.last_pt().x()));
        assert_eq!(ends(2.0, 3.0), Some((2.0, 7.0)));
        assert_eq!(ends(-2.0, -3.0), Some((-2.0, 13.0)));
        assert_eq!(ends(0.0, 0.0), Some((0.0, 10.0)));
        assert_eq!((ends(6.0, 6.0), ends(10.0, 0.0), ends(5.0, 5.0)), (None, None, None));
    }

    #[test]
    fn a_crossing_cuts_its_streets_back() {
        let graph = laid_out(&two_crossings(100.0));
        let road = &graph.roads[&between(&graph, 2, 3)];
        assert!(road.cut_start > m(1.0) && road.cut_end > m(1.0), "{} {}", road.cut_start, road.cut_end);
        assert_eq!(road.middle.length(), road.line.length() - road.cut_start - road.cut_end);
        assert!(graph.roads.values().all(|r| !r.swallowed));
        assert_whole(&graph);
    }

    #[test]
    fn a_road_shorter_than_its_junctions_is_swallowed_and_stays_so() {
        let mut graph = laid_out(&two_crossings(5.0));
        let short = between(&graph, 2, 3);
        assert!(graph.roads[&short].swallowed);
        assert_eq!(graph.roads[&short].middle.length(), graph.roads[&short].line.length(), "it is whole until it is folded");
        for far in [7, 8] {
            graph.remove(between(&graph, 3, far));
        }
        graph.remove(between(&graph, 2, 5));
        graph.remove(between(&graph, 2, 6));
        assert!(graph.roads[&short].swallowed);
        assert!(graph.roads.values().filter(|r| r.id != short).all(|r| !r.swallowed));
        assert_whole(&graph);
    }

    #[test]
    fn a_road_taken_out_and_put_back_changes_nothing() {
        let before = laid_out(&two_crossings(100.0));
        let mut graph = before.clone();
        let road = graph.remove(between(&graph, 2, 3));
        assert_eq!(graph.junctions[&at(&graph, 2)].roads.len(), 3);
        let side = graph.remove(between(&graph, 2, 5));
        assert_ne!(graph.junctions[&at(&graph, 2)].place, before.junctions[&at(&graph, 2)].place);
        graph.insert(side);
        graph.insert(road);
        assert_eq!(format!("{graph:?}"), format!("{before:?}"));
    }

    /// A street of 100 m from node 1, at the corner of the map, to node 2; node 3 gives the map some height.
    fn one_street() -> Map {
        Map::default().node(1, 0.0, 50.0).node(2, 100.0, 50.0).node(3, 100.0, 0.0).node(4, 300.0, 0.0)
    }

    #[test]
    fn a_crossing_lies_where_its_streets_meet() {
        let graph = laid_out(&two_crossings(100.0));
        let at = at(&graph, 2);
        let node = graph.roads[&between(&graph, 2, 3)].line_to(at).last_pt();
        assert!(graph.junctions[&at].place.dist_to(node) < m(0.01));
    }

    #[test]
    fn a_corner_of_two_streets_lies_in_the_middle_of_the_shape_round_their_ends() {
        let map = Map::default().node(1, 0.0, 100.0).node(2, 100.0, 100.0).node(3, 100.0, 0.0);
        let graph = laid_out(&map.way(10, &[1, 2], &[("lanes", "4")]).way(11, &[2, 3], &[("name", "Narrow")]));
        let at = at(&graph, 2);
        let (wide, narrow) = (&graph.roads[&between(&graph, 1, 2)], &graph.roads[&between(&graph, 2, 3)]);
        let (h, k) = (wide.width().inner_meters() / 2.0, narrow.width().inner_meters() / 2.0);
        assert_eq!((wide.cut_end, narrow.cut_start, h, k), (m(1.0), m(1.0), 6.0, 3.0));
        // from the node, the corners of the wide street's end are at (-1, -6) and (-1, 6) and those of the narrow one's at
        // (-3, 1) and (3, 1): two triangles on the line between the last two, of 21 and 15 m2, their centres at
        // (-1/3, -4/3) and (-1/3, 8/3)
        let node = wide.line_to(at).last_pt();
        let place = graph.junctions[&at].place;
        assert!(place.dist_to(node.offset(-1.0 / 3.0, 1.0 / 3.0)) < m(0.01), "{place} {node}");
    }

    #[test]
    fn a_side_street_of_another_width_does_not_pull_its_junction_off_the_street_it_meets() {
        let map = Map::default().node(1, 0.0, 100.0).node(2, 100.0, 100.0).node(3, 200.0, 100.0).node(4, 100.0, 0.0);
        let graph = laid_out(&map.way(10, &[1, 2, 3], &[("lanes", "4")]).way(11, &[2, 4], &[("name", "Side")]));
        let at = at(&graph, 2);
        // the ends' corners are those of a box round the node, where the mean of the three ends lies toward the side street
        let node = graph.roads[&between(&graph, 1, 2)].line_to(at).last_pt();
        assert!(graph.junctions[&at].place.dist_to(node) < m(0.01), "{} {node}", graph.junctions[&at].place);
    }

    #[test]
    fn a_dead_end_lies_half_its_cut_past_the_street() {
        let graph = laid_out(&one_street().way(10, &[1, 2], &[]));
        let road = &graph.roads[&RoadNo(0)];
        assert!(road.cut_start > m(3.0) && road.cut_end > m(3.0));
        for (end, cut, along) in [(road.from, road.cut_start, road.cut_start / 2.0), (road.to, road.cut_end, road.line.length() - road.cut_end / 2.0)] {
            let place = graph.junctions[&end].place;
            let near = if end == road.from { road.middle.first_pt() } else { road.middle.last_pt() };
            assert!((place.dist_to(near) - cut / 2.0).abs() < m(0.01));
            let on_line = road.uncut_middle(false).must_dist_along(along).0;
            assert!(place.dist_to(on_line) < m(0.01), "{place} is not {on_line}");
        }
    }

    #[test]
    fn a_street_that_leaves_the_area_ends_half_its_width_past_its_middle() {
        let map = one_street().way(10, &[1, 2, 3, 4], &[]);
        let (doc, config) = map.read(Some([(-10.0, -10.0), (200.0, 90.0)]));
        let (mut graph, _) = super::super::cut::cut(&doc, &config);
        graph.lay_out_all();
        let edge = graph.junctions.values().find(|junction| junction.edge).expect("the area cuts the street");
        let road = &graph.roads[&edge.roads[0]];
        assert_eq!(edge.id, road.to);
        let last = road.middle.last_pt();
        assert!((edge.place.dist_to(last) - road.width() / 2.0).abs() < m(0.01));
        assert!((edge.place.x() - last.x() - road.width().inner_meters() / 2.0).abs() < 0.01, "it goes on to the east");
    }

    #[test]
    fn a_junction_with_no_street_keeps_its_point() {
        let mut graph = laid_out(&one_street().way(10, &[1, 2], &[]));
        let (alone, id) = (at(&graph, 1), between(&graph, 1, 2));
        let before = graph.junctions[&alone].place;
        graph.remove(id);
        assert_eq!(graph.junctions[&alone].place, before);
    }

    #[test]
    fn a_street_mapped_twice_is_cut_and_has_a_place_on_it() {
        // one way on the other
        let map = one_street();
        let map = map.node(5, 200.0, 50.0);
        let graph = laid_out(&map.way(10, &[1, 2], &[]).way(11, &[1, 2], &[]).way(12, &[2, 5], &[]).way(13, &[2, 5], &[]));
        assert_whole(&graph);
        for junction in graph.junctions.values() {
            let road = &graph.roads[&junction.roads[0]];
            let nearest = road.line_to(junction.id).last_pt();
            assert!(junction.place.dist_to(nearest) < m(10.0), "{} is far from {nearest}", junction.place);
        }
    }

    #[test]
    fn the_roads_of_a_junction_are_in_clockwise_order() {
        // from the west: the way that leaves to the north turns back to the south beyond the shortest road's length
        let map = Map::default().node(1, 100.0, 100.0).node(2, 0.0, 100.0).node(3, 100.0, 140.0).node(4, 200.0, 100.0).node(5, 100.0, 0.0);
        let map = map.node(6, 130.0, 150.0).node(7, 150.0, -50.0);
        let graph = laid_out(&map.way(10, &[5, 1], &[]).way(11, &[1, 3, 6, 7], &[]).way(12, &[2, 1], &[]).way(13, &[1, 4], &[]));
        let order: Vec<i64> = graph.junctions[&at(&graph, 1)].roads.iter().map(|r| graph.roads[r].ways[0].0).collect();
        // the angle is from the road to the junction, so the road in the west comes first
        assert_eq!(order, [12, 11, 13, 10]);
    }
}
