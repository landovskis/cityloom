//! Lays out a junction: its outline, and its roads cut back as `cut_back` says. The outline is osm2streets', for the
//! point in its middle, until our own rule for that point takes its place; the graph asks osm2streets for nothing else
//! but the lanes of a way whose own lists disagree (`their_lanes::lanes_of_way`).

use std::collections::BTreeMap;

use geom::{Circle, Distance, PolyLine, Pt2D};
use osm2streets::{InputRoad, IntersectionID, IntersectionKind, RoadID, intersection_polygon};

use super::cut::CIRCLE_M;
use super::{Graph, Junction, NodeNo, Road, RoadNo};

impl Graph {
    /// Puts every junction's roads in order and lays it out.
    pub fn lay_out_all(&mut self) {
        for at in self.junctions.keys().copied().collect::<Vec<_>>() {
            self.sort(at);
            self.lay_out(at);
        }
    }

    /// Works out the outline of a junction and cuts its roads back.
    pub fn lay_out(&mut self, at: NodeNo) {
        let junction = &self.junctions[&at];
        let roads = junction.roads.clone();
        let kept_ends: BTreeMap<_, _> = junction.kept_ends.iter().map(|(&(road, start), end)| ((RoadID(road.0), start), *end)).collect();
        let kind = if junction.edge { IntersectionKind::MapEdge } else { IntersectionKind::Intersection };
        let given = roads.iter().map(|id| as_theirs(&self.roads[id], self.left_hand)).collect();
        let outline = match intersection_polygon(IntersectionID(at.0), kind, given, &kept_ends) {
            Ok(laid_out) => {
                for (id, cut) in self.cuts_at(at).unwrap_or_default() {
                    let road = self.road_mut(id);
                    let end = if road.from == at { &mut road.cut_start } else { &mut road.cut_end };
                    *end = cut;
                }
                laid_out.intersection_polygon
            }
            // the roads stay cut back as they were
            Err(_) => Circle::new(self.roads[&roads[0]].line_to(at).last_pt(), Distance::meters(CIRCLE_M)).to_polygon(),
        };
        self.junction_mut(at).outline = outline;
        let left_hand = self.left_hand;
        for id in roads {
            let road = self.road_mut(id);
            let whole = road.uncut_middle(left_hand);
            match cut_back(whole.clone(), road.cut_start, road.cut_end) {
                Some(middle) => road.middle = middle,
                None => {
                    road.middle = whole;
                    road.swallowed = true;
                }
            }
        }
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

fn as_theirs(road: &Road, left_hand: bool) -> InputRoad {
    InputRoad {
        id: RoadID(road.id.0),
        src_i: IntersectionID(road.from.0),
        dst_i: IntersectionID(road.to.0),
        center_line: road.uncut_middle(left_hand),
        total_width: road.width(),
        highway_type: road.highway.clone(),
    }
}

/// What is left of a line cut back at both ends, or made longer where a cut is below zero; none when it is nothing.
fn cut_back(mut line: PolyLine, start: Distance, end: Distance) -> Option<PolyLine> {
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
    use geom::Pt2D;

    fn m(metres: f64) -> Distance {
        Distance::meters(metres)
    }

    #[test]
    fn a_line_is_cut_back_at_both_ends_or_made_longer() {
        let line = PolyLine::must_new(vec![Pt2D::new(0.0, 0.0), Pt2D::new(10.0, 0.0)]);
        let ends = |start, end| cut_back(line.clone(), m(start), m(end)).map(|l| (l.first_pt().x(), l.last_pt().x()));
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
        assert!(graph.junctions[&at(&graph, 2)].outline.area() > 9.0);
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
        assert_ne!(graph.junctions[&at(&graph, 2)].outline, before.junctions[&at(&graph, 2)].outline);
        graph.insert(side);
        graph.insert(road);
        assert_eq!(format!("{graph:?}"), format!("{before:?}"));
    }

    #[test]
    fn a_junction_that_cannot_be_drawn_is_a_circle_and_cuts_nothing() {
        // a street mapped twice, one way on the other
        let map = Map::default().node(1, 0.0, 0.0).node(2, 50.0, 0.0).node(3, 100.0, 0.0).node(4, 0.0, 50.0);
        let graph = laid_out(&map.way(10, &[1, 2], &[]).way(11, &[1, 2], &[]).way(12, &[2, 3], &[]).way(13, &[2, 3], &[]));
        let road = &graph.roads[&RoadNo(0)];
        let circle = Circle::new(road.line.last_pt(), m(CIRCLE_M)).to_polygon();
        assert_eq!(graph.junctions[&road.to].outline, circle);
        assert_eq!(road.cut_end, m(0.0));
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
