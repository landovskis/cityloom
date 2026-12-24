//! Whether a junction is one, or a place where a street only goes on or parts.

use super::{Graph, NodeNo, Road};
use crate::importer::Direction;
use crate::importer::lanes::Kind;

/// A way through a junction: the places, in clockwise order, of the road it comes from and the road it leaves by.
type Through = (usize, usize);

impl Graph {
    /// Whether two ways of driving through a junction cross. It is so for a two-way street that only goes on, too,
    /// where traffic drives on the right and not where it drives on the left: that is osm2streets' answer.
    pub fn is_junction(&self, at: NodeNo) -> bool {
        let junction = &self.junctions[&at];
        if junction.edge {
            return false;
        }
        let roads: Vec<&Road> = junction.roads.iter().map(|id| &self.roads[id]).filter(|road| road.is_driven()).collect();
        let mut through: Vec<Through> = Vec::new();
        for (from, came_by) in roads.iter().enumerate() {
            let leaves_by = roads.iter().enumerate().filter(|(to, road)| *to != from && road.leads(at, Direction::Backward));
            if came_by.leads(at, Direction::Forward) {
                through.extend(leaves_by.map(|(to, _)| (from, to)));
            }
        }
        through.iter().enumerate().any(|(i, a)| through[i + 1..].iter().any(|b| cross(*a, *b, self.left_hand)))
    }
}

impl Road {
    fn is_driven(&self) -> bool {
        self.lanes.iter().any(|lane| lane.kind == Kind::Driving)
    }

    /// Whether cars may go to the junction on it, or away from it for `Backward`.
    fn leads(&self, at: NodeNo, way: Direction) -> bool {
        self.one_way().is_none_or(|direction| (direction == way) == (self.to == at))
    }
}

/// Whether two ways through a junction cross. Two that part or meet do not.
fn cross(a: Through, b: Through, left_hand: bool) -> bool {
    let is_between = |place: usize, (one, other): Through| one.min(other) < place && place < one.max(other);
    if a.0 == b.0 || a.1 == b.1 {
        return false;
    }
    // where one leaves by the road the other comes from, the side traffic drives on decides
    let near_side_is_between = left_hand ^ (a.0 < a.1);
    if a.0 == b.1 {
        return near_side_is_between ^ is_between(b.0, a);
    }
    if a.1 == b.0 {
        return near_side_is_between ^ is_between(b.1, a);
    }
    is_between(a.0, b) ^ is_between(a.1, b)
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Map, at, laid_out};

    const ONE_WAY: &[(&str, &str)] = &[("oneway", "yes")];

    /// Whether node 1 is a junction, with traffic on the right and on the left; `roads`: to the node there or from it.
    fn found(roads: &[(i64, &[i64], &[(&str, &str)])]) -> (bool, bool) {
        let mut map = Map::default().node(1, 100.0, 100.0).node(2, 0.0, 100.0).node(3, 100.0, 200.0).node(4, 200.0, 100.0).node(5, 100.0, 0.0);
        for (id, nodes, tags) in roads {
            map = map.way(*id, nodes, tags);
        }
        let mut graph = laid_out(&map);
        let node = at(&graph, 1);
        let right = graph.is_junction(node);
        graph.left_hand = true;
        (right, graph.is_junction(node))
    }

    #[test]
    fn a_crossing_is_a_junction() {
        assert_eq!(found(&[(10, &[2, 1, 4], &[]), (11, &[5, 1, 3], &[])]), (true, true));
        assert_eq!(found(&[(10, &[2, 1, 4], ONE_WAY), (11, &[5, 1, 3], ONE_WAY)]), (true, true));
        assert_eq!(found(&[(10, &[2, 1, 4], &[]), (11, &[5, 1], &[])]), (true, true));
    }

    #[test]
    fn a_place_where_one_way_streets_part_or_meet_is_not() {
        assert_eq!(found(&[(10, &[2, 1, 4], ONE_WAY), (11, &[1, 5], ONE_WAY)]), (false, false));
        assert_eq!(found(&[(10, &[2, 1, 4], ONE_WAY), (11, &[5, 1], ONE_WAY)]), (false, false));
    }

    #[test]
    fn a_ramp_onto_a_two_way_street_is_one_where_it_crosses_the_other_direction() {
        // from the south to the east and to the west: to the west it crosses the traffic to the east
        assert_eq!(found(&[(10, &[2, 1, 4], ONE_WAY), (11, &[5, 1], &[]), (12, &[3, 1], ONE_WAY)]).0, true);
    }

    #[test]
    fn a_street_that_goes_on_is_one_only_where_it_is_two_way_and_drives_on_the_right() {
        assert_eq!(found(&[(10, &[2, 1], &[]), (11, &[1, 4], &[])]), (true, false));
        assert_eq!(found(&[(10, &[2, 1], ONE_WAY), (11, &[1, 4], ONE_WAY)]), (false, false));
        assert_eq!(found(&[(10, &[2, 1], &[])]), (false, false), "a dead end");
        assert_eq!(found(&[(10, &[2, 1, 4], &[("highway", "busway")]), (11, &[5, 1, 3], &[])]), (true, false), "a bus lane is not counted");
    }
}
