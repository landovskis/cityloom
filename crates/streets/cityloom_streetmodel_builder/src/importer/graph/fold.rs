//! Folds a road that its two junctions leave nothing of: the two become one junction.

use geom::Pt2D;

use super::{Graph, NodeNo, RoadNo};

/// Folds every road the junctions leave nothing of now (`Road::swallowed`); one that comes to be so meanwhile waits for
/// the next time.
pub fn fold(graph: &mut Graph) {
    let swallowed: Vec<RoadNo> = graph.roads.values().filter(|road| road.swallowed).map(|road| road.id).collect();
    for id in swallowed {
        // an earlier fold may have taken it
        if graph.roads.get(&id).is_some_and(|road| [road.from, road.to].iter().all(|end| !graph.junctions[end].edge)) {
            graph.fold_road(id);
        }
    }
}

impl Graph {
    /// Takes a road out and makes its two junctions one, which keeps the number of the one it starts at.
    fn fold_road(&mut self, id: RoadNo) {
        let (kept, other) = (self.roads[&id].from, self.roads[&id].to);
        // each road of the junction ends where it does now
        let ends: Vec<_> = [kept, other].into_iter().flat_map(|at| self.ends_at(at)).collect();
        self.junction_mut(kept).kept_ends.extend(ends);
        self.remove(id);
        let gone = self.junctions.remove(&other).expect("a road ends at junctions of the graph");
        let junction = self.junction_mut(kept);
        junction.nodes.extend(gone.nodes);
        junction.signals |= gone.signals;
        junction.crossing |= gone.crossing;
        for road_id in gone.roads {
            self.junction_mut(kept).roads.push(road_id);
            let road = self.road_mut(road_id);
            if road.from == other {
                road.from = kept;
            } else {
                road.to = kept;
            }
            // another road between the two
            if road.from == road.to {
                self.remove(road_id);
            }
        }
        self.sort(kept);
        self.lay_out(kept);
    }

    /// Where the middle of each road ends at a junction, but for those that are to be folded.
    fn ends_at(&self, at: NodeNo) -> Vec<((RoadNo, bool), Pt2D)> {
        let roads = self.junctions[&at].roads.iter().map(|id| &self.roads[id]).filter(|road| !road.swallowed);
        roads.map(|road| if road.from == at { ((road.id, true), road.middle.first_pt()) } else { ((road.id, false), road.middle.last_pt()) }).collect()
    }
}

#[cfg(test)]
mod tests {
    use geom::Distance;

    use super::super::testing::{Map, assert_whole, at, between, laid_out, two_crossings};
    use super::*;

    fn folded(mut graph: Graph) -> Graph {
        fold(&mut graph);
        assert_whole(&graph);
        graph
    }

    #[test]
    fn a_short_road_between_two_junctions_makes_them_one() {
        let mut graph = laid_out(&two_crossings(5.0));
        let (first, second) = (at(&graph, 2), at(&graph, 3));
        graph.junction_mut(second).signals = true;
        graph.junction_mut(second).crossing = true;
        let graph = folded(graph);
        assert_eq!((graph.roads.len(), graph.junctions.len()), (6, 7));
        let junction = &graph.junctions[&first];
        assert_eq!(junction.nodes.iter().map(|n| n.0).collect::<Vec<_>>(), [2, 3]);
        assert!(junction.signals && junction.crossing);
        // clockwise from the west
        let ways: Vec<i64> = junction.roads.iter().map(|road| graph.roads[road].ways[0].0).collect();
        assert_eq!(ways, [10, 11, 12, 10, 12, 11]);
        assert_eq!(junction.kept_ends.len(), 6, "each road that is left keeps where it ended");
        let middle = laid_out(&two_crossings(5.0)).roads[&between(&laid_out(&two_crossings(5.0)), 2, 3)].line.middle();
        assert!(junction.place.dist_to(middle) < Distance::meters(0.01), "it lies halfway between the two");
    }

    #[test]
    fn a_road_with_something_left_is_not_folded() {
        let graph = laid_out(&two_crossings(50.0));
        assert_eq!(format!("{:?}", folded(graph.clone())), format!("{graph:?}"));
    }

    #[test]
    fn a_road_to_the_edge_is_not_folded() {
        let mut graph = laid_out(&two_crossings(5.0));
        let edge = at(&graph, 3);
        graph.junction_mut(edge).edge = true;
        assert_eq!(folded(graph).roads.len(), 7);
    }

    #[test]
    fn a_second_road_between_the_two_goes_too() {
        let map = two_crossings(5.0).node(9, 102.0, 103.0).way(13, &[2, 9, 3], &[]);
        let graph = folded(laid_out(&map));
        assert_eq!((graph.roads.len(), graph.junctions.len()), (6, 7));
    }

    #[test]
    fn a_street_of_its_own_that_is_folded_leaves_a_junction_of_no_roads() {
        let map = Map::default().node(1, 0.0, 0.0).node(2, 50.0, 50.0).way(10, &[1, 2], &[("junction", "intersection")]);
        let graph = folded(laid_out(&map));
        assert_eq!((graph.roads.len(), graph.junctions.len()), (0, 1));
    }

    #[test]
    fn a_small_square_becomes_one_junction() {
        let map = Map::default().node(1, 100.0, 100.0).node(2, 105.0, 100.0).node(3, 105.0, 105.0).node(4, 100.0, 105.0);
        let map = map.node(11, 0.0, 100.0).node(12, 200.0, 100.0).node(13, 0.0, 105.0).node(14, 200.0, 105.0);
        let map = map.node(21, 100.0, 0.0).node(22, 100.0, 200.0).node(23, 105.0, 0.0).node(24, 105.0, 200.0);
        let map = map.way(1, &[11, 1, 2, 12], &[]).way(2, &[13, 4, 3, 14], &[]).way(3, &[21, 1, 4, 22], &[]).way(4, &[23, 2, 3, 24], &[]);
        let graph = folded(laid_out(&map));
        assert_eq!((graph.roads.len(), graph.junctions.len()), (8, 9));
        assert_eq!(graph.junctions[&at(&graph, 1)].nodes.len(), 4);
    }

    #[test]
    fn the_ends_of_an_earlier_fold_are_kept() {
        let mut graph = folded(laid_out(&two_crossings(5.0)));
        let first = graph.junctions[&at(&graph, 2)].kept_ends.clone();
        // the road west is nothing now, but goes on out of the area; the one east is folded
        let (west, east, edge) = (between(&graph, 1, 2), between(&graph, 2, 4), at(&graph, 1));
        graph.junction_mut(edge).edge = true;
        for road in [west, east] {
            graph.road_mut(road).swallowed = true;
        }
        let graph = folded(graph);
        assert!(!graph.roads.contains_key(&east));
        let kept = &graph.junctions[&at(&graph, 2)].kept_ends;
        assert!(first.keys().any(|(road, _)| *road == west));
        assert!(first.keys().all(|end| kept.contains_key(end)));
    }

    #[test]
    fn a_road_folded_into_a_junction_keeps_its_other_end() {
        let graph = folded(laid_out(&two_crossings(5.0)));
        let east = &graph.roads[&between(&graph, 2, 4)];
        assert_eq!((east.from, east.to), (at(&graph, 2), at(&graph, 4)));
    }
}
