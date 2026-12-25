//! Joins two roads that are one street with nothing between them that parts it.

use geom::{PolyLine, Pt2D};

use super::{Graph, NodeNo, Placement, Road};

/// How far, in metres, a point may lie from the line of a joined road and be left out of it.
const SIMPLER_M: f64 = 1.0;

/// Joins the two roads of every junction that has only those and does not part them (`one_road`), as the graph is now.
pub fn join(graph: &mut Graph) {
    let between = |at: &NodeNo| match graph.junctions[at].roads[..] {
        [a, b] => !graph.junctions[at].crossing && one_road(&graph.roads[&a], &graph.roads[&b]),
        _ => false,
    };
    for at in graph.junctions.keys().copied().filter(between).collect::<Vec<_>>() {
        graph.join_at(at);
    }
}

/// Whether two roads that meet are one street that only goes on.
fn one_road(a: &Road, b: &Road) -> bool {
    // two one-way streets that point at each other are a mistake of the map
    let is_blocked = a.one_way().is_some() && b.one_way().is_some() && a.to == b.to;
    !is_blocked
        && matches!(a.placement, Placement::Steady(_))
        && a.placement == b.placement
        && a.lanes == b.lanes
        && a.rules == b.rules
        && (&a.name, &a.highway, a.layer) == (&b.name, &b.highway, b.layer)
}

impl Graph {
    /// Makes one road of the two at a junction, and takes the junction out. The first of them, clockwise, gives it its
    /// number, its direction and all it says.
    fn join_at(&mut self, at: NodeNo) {
        let [first, second] = self.junctions[&at].roads[..] else { return };
        let (a, b) = (&self.roads[&first], &self.roads[&second]);
        // two roads between the same two junctions are a ring
        if a.other_end(at) == b.other_end(at) {
            return;
        }
        let mut road = self.remove(first);
        let other = self.remove(second);
        self.junctions.remove(&at);
        let far = other.other_end(at);
        let points = if road.to == at {
            road.to = far;
            [road.line.points().clone(), other.line_to(at).reversed().into_points()].concat()
        } else {
            road.from = far;
            [other.line_to(at).into_points(), road.line.points().clone()].concat()
        };
        road.line = PolyLine::new(Pt2D::simplify_rdp(points, SIMPLER_M)).expect("two roads that share one end make a line");
        road.ways.extend(other.ways);
        // it says so again if its junctions leave nothing of the joined road; a piece of it says nothing of the rest
        road.swallowed = false;
        self.insert(road);
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Map, assert_whole, at, between, laid_out};
    use super::super::{NodeNo, RoadNo};
    use super::*;

    fn joined(map: &Map) -> Graph {
        let mut graph = laid_out(map);
        join(&mut graph);
        assert_whole(&graph);
        graph
    }

    /// Nodes 1, 2 and 3 on a street that bends at 2, and 4 beyond.
    fn nodes() -> Map {
        Map::default().node(1, 0.0, 50.0).node(2, 100.0, 0.0).node(3, 200.0, 50.0).node(4, 300.0, 0.0)
    }

    /// How many roads are left of a street of two ways with these tags.
    fn left(first: &[(&str, &str)], second: &[(&str, &str)]) -> usize {
        joined(&nodes().way(10, &[1, 2], first).way(11, &[2, 3], second)).roads.len()
    }

    #[test]
    fn two_ways_of_one_street_become_one_road() {
        // each of the ways the two can meet; the road that is kept is the first clockwise at node 2, the one from the west
        for (first, second, ends) in [([1, 2], [2, 3], [1, 3]), ([1, 2], [3, 2], [1, 3]), ([2, 1], [2, 3], [3, 1]), ([2, 1], [3, 2], [3, 1])] {
            let map = nodes().way(10, &first, &[]).way(11, &second, &[]);
            let before = laid_out(&map);
            let kept = before.junctions[&at(&before, 2)].roads[0];
            let graph = joined(&map);
            assert_eq!((graph.roads.len(), graph.junctions.len()), (1, 2), "{first:?} {second:?}");
            let road = &graph.roads[&kept];
            assert_eq!(road.ways.iter().map(|w| w.0).collect::<Vec<_>>(), [10, 11]);
            assert_eq!([road.from, road.to], ends.map(|node| at(&graph, node)), "{first:?} {second:?}");
            assert_eq!(road.line.points().len(), 3);
            let corner = before.roads[&RoadNo(0)].line.points()[usize::from(first == [1, 2])];
            assert_eq!(road.line.points()[1], corner);
            assert!(road.cut_start > geom::Distance::ZERO && !road.swallowed);
        }
    }

    #[test]
    fn three_pieces_become_one() {
        let graph = joined(&nodes().way(10, &[1, 2], &[]).way(11, &[2, 3], &[]).way(12, &[3, 4], &[]));
        assert_eq!((graph.roads.len(), graph.junctions.len()), (1, 2));
        assert_eq!(graph.roads.values().next().unwrap().ways.len(), 3);
    }

    #[test]
    fn a_piece_to_be_folded_does_not_take_the_street_it_is_joined_to() {
        for piece in [[1, 2], [2, 3]] {
            let mut graph = laid_out(&nodes().way(10, &[1, 2], &[]).way(11, &[2, 3], &[]));
            let id = between(&graph, piece[0], piece[1]);
            graph.road_mut(id).swallowed = true;
            join(&mut graph);
            assert_eq!(graph.roads.len(), 1);
            assert!(graph.roads.values().all(|road| !road.swallowed), "{piece:?}");
        }
    }

    #[test]
    fn a_street_whose_last_piece_is_short_is_still_there_once_the_graph_is_built() {
        // joining the others leaves the last piece, for a moment, with nothing between its junctions
        let map = Map::default().node(1, 0.0, 100.0).node(2, 60.0, 120.0).node(3, 120.0, 100.0).node(4, 180.0, 120.0).node(5, 188.0, 100.0);
        let map = map.node(6, 0.0, 0.0).node(7, 0.0, 200.0).node(8, 188.0, 0.0).node(9, 188.0, 200.0);
        let street = (1..5).fold(map, |map, n| map.way(10 + n, &[n, n + 1], &[("name", "Long")]));
        let (doc, left_hand) = street.way(20, &[6, 1, 7], &[("name", "West")]).way(21, &[8, 5, 9], &[("name", "East")]).read();
        let graph = Graph::build(&doc, left_hand);
        let long: Vec<_> = graph.roads.values().filter(|road| road.name.as_deref() == Some("Long")).collect();
        assert_eq!(long.iter().map(|road| road.ways.len()).collect::<Vec<_>>(), [4]);
    }

    #[test]
    fn a_joined_road_shorter_than_its_junctions_is_still_to_be_folded() {
        // two crossings 5 m apart, the road between them of two ways
        let map = Map::default().node(1, 100.0, 100.0).node(2, 102.5, 100.0).node(3, 105.0, 100.0);
        let map = map.node(4, 0.0, 100.0).node(5, 100.0, 0.0).node(6, 100.0, 200.0);
        let map = map.node(7, 200.0, 100.0).node(8, 105.0, 0.0).node(9, 105.0, 200.0);
        let map = map.way(10, &[1, 2], &[]).way(11, &[2, 3], &[]).way(12, &[4, 1], &[("name", "West")]).way(13, &[3, 7], &[("name", "East")]);
        let map = map.way(14, &[5, 1, 6], &[("name", "First")]).way(15, &[8, 3, 9], &[("name", "Second")]);
        let graph = joined(&map);
        assert!(graph.roads[&between(&graph, 1, 3)].swallowed);
    }

    #[test]
    fn a_street_that_changes_stays_two() {
        let changes: [&[(&str, &str)]; 8] = [
            &[("name", "B")],
            &[("highway", "tertiary")],
            &[("layer", "1")],
            &[("lanes", "4")],
            &[("surface", "gravel")],
            &[("turn:lanes:forward", "left")],
            &[("maxspeed", "30")],
            &[("placement:start", "right_of:1"), ("placement:end", "right_of:1")],
        ];
        for change in changes {
            assert_eq!(left(&[], change), 2, "{change:?}");
        }
        assert_eq!(left(changes[7], changes[7]), 2, "where the line changes its place nothing says it is one street");
        assert_eq!(left(changes[4], changes[4]), 1);
    }

    #[test]
    fn a_tag_that_says_nothing_of_a_lane_does_not_part_a_street() {
        for tag in [("lit", "yes"), ("source", "survey"), ("maxspeed:advisory", "20"), ("oneway", "no")] {
            assert_eq!(left(&[], &[tag]), 1, "{tag:?}");
        }
    }

    #[test]
    fn a_crossing_or_a_third_road_parts_a_street() {
        let mut graph = laid_out(&nodes().way(10, &[1, 2], &[]).way(11, &[2, 3], &[]));
        let middle = at(&graph, 2);
        graph.junction_mut(middle).crossing = true;
        join(&mut graph);
        assert_eq!(graph.roads.len(), 2);
        assert_eq!(joined(&nodes().way(10, &[1, 2], &[]).way(11, &[2, 3], &[]).way(12, &[2, 4], &[])).roads.len(), 3);
    }

    #[test]
    fn one_way_streets_that_point_at_each_other_stay_two() {
        let one_way = [("oneway", "yes")];
        let roads = |first: &[i64], second: &[i64]| joined(&nodes().way(10, first, &one_way).way(11, second, &one_way)).roads.len();
        assert_eq!(roads(&[1, 2], &[2, 3]), 1);
        assert_eq!(roads(&[1, 2], &[3, 2]), 2);
    }

    #[test]
    fn a_ring_stays_as_it_is() {
        let map = nodes().node(5, 100.0, -80.0).way(10, &[1, 2, 3], &[]).way(11, &[3, 5, 1], &[]);
        let graph = joined(&map);
        assert_eq!((graph.roads.len(), graph.junctions.keys().copied().collect::<Vec<_>>()), (2, vec![NodeNo(0), NodeNo(1)]));
    }

    #[test]
    fn a_curve_of_many_points_is_made_simpler() {
        let map = Map::default().node(1, 0.0, 0.0).node(2, 50.0, -0.8).node(3, 100.0, 0.0).node(4, 50.0, 60.0);
        let graph = joined(&map.way(10, &[1, 2], &[]).way(11, &[2, 3], &[]));
        assert_eq!(graph.roads[&RoadNo(0)].line.points().len(), 2, "80 cm aside is left out");
    }
}
