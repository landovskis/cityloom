//! Which junctions have signals, and which ends of the roads stop for them.

use geom::Pt2D;
use streets_reader::osm_reader::{Document, Node};

use super::cut::Points;
use super::{Graph, NodeNo, Road, RoadNo};
use crate::importer::{Direction, SIGNAL_CARRY_M, own_signals};

/// How far along a road, of its length, a crossing may lie and still be the one at its end.
const NEAR_AN_END: f64 = 0.3;

/// Puts the signals, the cyclists' stop lines and the crossings mapped on the ways at the junctions they are for.
///
/// OpenStreetMap maps signals where cars stop for them, so one inside a road is for the junction its traffic goes to:
/// as `traffic_signals:direction` says, or as the road runs one way. With neither, it is nobody's.
pub fn place(graph: &mut Graph, doc: &Document, points: &Points) {
    let nodes = |key: &'static str, value: &'static str| doc.nodes.values().filter(move |node| node.tags.is(key, value));
    let road_at = |node: &Node| points.roads.get(&node.pt.to_hashable()).copied();
    for node in nodes("highway", "traffic_signals") {
        let Some(road) = road_at(node).and_then(|id| graph.roads.get_mut(&id)) else { continue };
        let Some(direction) = read_direction(node, "traffic_signals:direction").or_else(|| road.one_way()) else { continue };
        // a point left out of the line says nothing of where cars stop
        if along(road, node.pt).is_some() {
            *road.stops_ahead(direction) = true;
        }
        let ahead = graph.junctions.get_mut(&road.ahead(direction)).expect("a road ends at junctions of the graph");
        ahead.signals |= !ahead.edge;
    }
    for node in nodes("cycleway", "asl") {
        let Some(road) = road_at(node).and_then(|id| graph.roads.get_mut(&id)) else { continue };
        let Some(direction) = read_direction(node, "direction") else { continue };
        if along(road, node.pt).is_some() && graph.junctions[&road.ahead(direction)].signals {
            *road.stops_ahead(direction) = true;
        }
    }
    for node in nodes("highway", "crossing").chain(nodes("railway", "crossing")) {
        if let Some(junction) = points.junctions.get(&node.pt.to_hashable()) {
            graph.junction_mut(*junction).crossing = true;
        }
        let Some(road) = road_at(node).and_then(|id| graph.roads.get_mut(&id)) else { continue };
        match along(road, node.pt) {
            Some(part) if part < NEAR_AN_END => road.signals_start = true,
            Some(part) if part > 1.0 - NEAR_AN_END => road.signals_end = true,
            _ => {}
        }
    }
}

fn read_direction(node: &Node, key: &str) -> Option<Direction> {
    match node.tags.get(key)?.as_str() {
        "forward" => Some(Direction::Forward),
        "backward" => Some(Direction::Backward),
        _ => None,
    }
}

/// How far along the road's line a point lies, of its length; none beside it.
fn along(road: &Road, point: Pt2D) -> Option<f64> {
    road.line.dist_along_of_point(point).map(|(distance, _)| distance / road.line.length())
}

impl Road {
    /// The junction the traffic of `direction` goes to.
    fn ahead(&self, direction: Direction) -> NodeNo {
        if direction == Direction::Forward { self.to } else { self.from }
    }

    fn stops_ahead(&mut self, direction: Direction) -> &mut bool {
        if direction == Direction::Forward { &mut self.signals_end } else { &mut self.signals_start }
    }

    /// Whether traffic that leaves by its end at `at` stops for a signal there.
    fn stops_at(&self, at: NodeNo) -> bool {
        if self.to == at { self.signals_end } else { self.signals_start }
    }
}

/// Carries on the signals that a split of a way took from the junction they face. A split is where two pieces of one
/// street meet (`one_street`), with no signals of its own; its signals go along the road that leaves it, through any
/// further splits, to the first junction of three roads or more, at most `SIGNAL_CARRY_M` on. Signals that reach none
/// stay, and so do those that face the split from both sides: they stop traffic at it, as at a crossing.
pub fn carry(graph: &mut Graph, doc: &Document) {
    let splits = graph.junctions.values().filter(|j| j.signals && graph.one_street(j.id) && !own_signals(doc, &j.nodes));
    let carried: Vec<(NodeNo, NodeNo)> = splits
        .filter_map(|split| match graph.facing(split.id)[..] {
            [arriving] => Some((split.id, graph.junction_ahead(doc, split.id, arriving)?)),
            _ => None,
        })
        .collect();
    for (split, ahead) in carried {
        graph.junction_mut(split).signals = false;
        graph.junction_mut(ahead).signals = true;
    }
}

impl Graph {
    /// Whether exactly two roads meet there and they are pieces of one street: the same name (or none) and the same
    /// kind of road, as `blocks.rs` joins them.
    fn one_street(&self, at: NodeNo) -> bool {
        let [a, b] = self.junctions[&at].roads[..] else { return false };
        let (a, b) = (&self.roads[&a], &self.roads[&b]);
        a.name == b.name && a.highway == b.highway
    }

    /// The roads whose traffic stops for signals there.
    fn facing(&self, at: NodeNo) -> Vec<RoadNo> {
        self.junctions[&at].roads.iter().copied().filter(|road| self.roads[road].stops_at(at)).collect()
    }

    /// The first junction of three roads or more past `from`, leaving it by the road other than `came`. None past the
    /// edge, a dead end, a ring or a change of street, nor past a split that stops the traffic itself: one with signals
    /// of its own, one only the walk's road faces with signals, or one with signals that no road faces.
    fn junction_ahead(&self, doc: &Document, from: NodeNo, came: RoadNo) -> Option<NodeNo> {
        let (mut at, mut came, mut run) = (from, came, 0.0);
        loop {
            let leaving = *self.junctions[&at].roads.iter().find(|road| **road != came)?;
            let road = &self.roads[&leaving];
            run += road.line.length().inner_meters();
            let far = road.other_end(at);
            let junction = &self.junctions[&far];
            if run > SIGNAL_CARRY_M || far == from || junction.edge {
                return None;
            }
            if junction.roads.len() != 2 {
                return (junction.roads.len() > 2).then_some(far);
            }
            let facing = self.facing(far);
            let stops_here = junction.signals && (facing.is_empty() || facing == [leaving]);
            if !self.one_street(far) || own_signals(doc, &junction.nodes) || stops_here {
                return None;
            }
            (at, came) = (far, leaving);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::cut::cut;
    use super::super::testing::{Map, assert_whole, at};
    use super::*;

    const SIGNAL: (&str, &str) = ("highway", "traffic_signals");
    const FORWARD: (&str, &str) = ("traffic_signals:direction", "forward");
    const BACKWARD: (&str, &str) = ("traffic_signals:direction", "backward");
    const CROSSING: (&str, &str) = ("highway", "crossing");

    fn placed(map: &Map) -> (Graph, Document) {
        let (doc, config) = map.read(None);
        let (mut graph, points) = cut(&doc, &config);
        place(&mut graph, &doc, &points);
        (graph, doc)
    }

    /// A map with a node beside its street: one with no height cannot be read.
    fn map() -> Map {
        Map::default().node(100, 0.0, 50.0)
    }

    /// A street to the east from node 1 to node 9, with node 2 on it at `x_m`, tagged; its length is 100 m.
    fn street(x_m: f64, node: &[(&str, &str)], way: &[(&str, &str)]) -> Map {
        map().node(1, 0.0, 0.0).node_with(2, x_m, 0.0, node).node(9, 100.0, 0.0).way(10, &[1, 2, 9], way)
    }

    /// Whether the street stops for signals at its start and at its end, and whether the junctions there have them.
    fn ends(map: &Map) -> [(bool, bool); 2] {
        let (graph, _) = placed(map);
        let road = graph.roads.values().next().expect("the street");
        [(road.signals_start, graph.junctions[&road.from].signals), (road.signals_end, graph.junctions[&road.to].signals)]
    }

    const NOWHERE: [(bool, bool); 2] = [(false, false); 2];
    const AT_START: [(bool, bool); 2] = [(true, true), (false, false)];
    const AT_END: [(bool, bool); 2] = [(false, false), (true, true)];

    #[test]
    fn a_ring_with_a_signal_on_it_is_dropped() {
        let map = Map::default().node(1, 0.0, 0.0).node(2, 100.0, 0.0).node_with(3, 100.0, 80.0, &[("highway", "traffic_signals")]);
        let map = map.node(4, -100.0, -50.0).way(10, &[1, 2, 3, 1], &[("oneway", "yes")]).way(11, &[4, 1], &[]);
        let (doc, config) = map.read(None);
        let mut steps = 0;
        Graph::steps(&doc, &config, &mut |_, graph| {
            assert_whole(graph);
            assert_eq!((graph.roads.len(), graph.junctions.values().filter(|j| j.signals).count()), (1, 0));
            steps += 1;
        });
        assert_eq!(steps, 5);
    }

    #[test]
    fn an_approach_signal_goes_to_the_junction_it_faces() {
        assert_eq!(ends(&street(90.0, &[SIGNAL, FORWARD], &[])), AT_END);
        assert_eq!(ends(&street(90.0, &[SIGNAL, BACKWARD], &[])), AT_START);
    }

    #[test]
    fn a_one_way_street_says_which_way_its_signal_faces() {
        assert_eq!(ends(&street(90.0, &[SIGNAL], &[("oneway", "yes")])), AT_END);
        assert_eq!(ends(&street(90.0, &[SIGNAL], &[("oneway", "-1")])), AT_START);
    }

    #[test]
    fn a_signal_on_a_two_way_street_with_no_direction_is_nowhere() {
        assert_eq!(ends(&street(90.0, &[SIGNAL], &[])), NOWHERE);
        assert_eq!(ends(&street(90.0, &[SIGNAL, ("traffic_signals:direction", "both")], &[])), NOWHERE);
    }

    #[test]
    fn a_crossing_near_an_end_marks_it() {
        let marks = |x_m| ends(&street(x_m, &[CROSSING], &[]));
        assert_eq!(marks(20.0), [(true, false), (false, false)]);
        assert_eq!(marks(50.0), NOWHERE);
        assert_eq!(marks(80.0), [(false, false), (true, false)]);
    }

    #[test]
    fn a_crossing_at_a_junction_is_the_junctions() {
        let map = map().node(1, 0.0, 0.0).node_with(2, 50.0, 0.0, &[CROSSING]).node(3, 100.0, 0.0);
        let (graph, _) = placed(&map.way(10, &[1, 2], &[]).way(11, &[2, 3], &[]));
        assert_eq!(graph.junctions.values().map(|j| j.crossing).collect::<Vec<_>>(), [false, true, false]);
        assert!(graph.roads.values().all(|r| !r.signals_start && !r.signals_end));
    }

    #[test]
    fn a_cyclists_stop_line_marks_an_end_only_where_there_are_signals() {
        let asl = [("cycleway", "asl"), ("direction", "forward")];
        assert_eq!(ends(&street(90.0, &asl, &[])), NOWHERE);
        let signalled = map().node(1, 0.0, 0.0).node_with(2, 90.0, 0.0, &asl).node_with(9, 100.0, 0.0, &[SIGNAL]);
        assert_eq!(ends(&signalled.way(10, &[1, 2, 9], &[])), AT_END);
    }

    #[test]
    fn a_signal_of_a_road_the_area_cuts_is_not_put_on_the_edge() {
        let map = street(60.0, &[SIGNAL, FORWARD], &[]);
        let (doc, config) = map.read(Some([(-10.0, -10.0), (80.0, 10.0)]));
        let (mut graph, points) = cut(&doc, &config);
        place(&mut graph, &doc, &points);
        assert!(graph.junctions.values().any(|j| j.edge) && graph.junctions.values().all(|j| !j.signals));
        assert!(graph.roads.values().all(|r| r.signals_end));
    }

    /// The nodes with signals once they are carried, on a street of the ways 1-2-3 (to the split), 3-4 and 4-5 (to the
    /// crossing at 5), with node 2 tagged `approach`, node 3 `split` and node 4 `second`; 4 is `far_m` past 3.
    fn carried(approach: &[(&str, &str)], split: &[(&str, &str)], second: &[(&str, &str)], far_m: f64, last: &[(&str, &str)]) -> Vec<i64> {
        let x = 100.0 + far_m;
        let map = Map::default().node(1, 0.0, 0.0).node_with(2, 90.0, 0.0, approach).node_with(3, 100.0, 0.0, split).node_with(4, x, 0.0, second);
        let map = map.node(5, x + 10.0, 0.0).node(6, x + 10.0, 90.0).node(7, x + 10.0, -90.0);
        let map = map.way(10, &[1, 2, 3], &[]).way(11, &[3, 4], &[]).way(12, &[4, 5], last).way(13, &[6, 5, 7], &[]);
        let (mut graph, doc) = placed(&map);
        carry(&mut graph, &doc);
        [1, 3, 4, 5, 6, 7].into_iter().filter(|node| graph.junctions[&at(&graph, *node)].signals).collect()
    }

    #[test]
    fn signals_before_a_split_are_carried_to_the_junction() {
        let approach = [SIGNAL, FORWARD];
        assert_eq!(carried(&approach, &[], &[], 10.0, &[]), [5]);
        assert_eq!(carried(&approach, &[], &[], 31.0, &[]), [3], "more than 40 m past the split");
        assert_eq!(carried(&approach, &[SIGNAL], &[], 10.0, &[]), [3], "the split has signals of its own");
        assert_eq!(carried(&approach, &[CROSSING, ("crossing", "traffic_signals")], &[], 10.0, &[]), [3]);
        assert_eq!(carried(&approach, &[], &[SIGNAL], 10.0, &[]), [3, 4]);
        assert_eq!(carried(&approach, &[], &[], 10.0, &[("name", "B")]), [3], "another street begins before the junction");
    }
}
