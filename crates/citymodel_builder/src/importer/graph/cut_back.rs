//! How far a junction cuts back its roads, so that none lies over another.

use geom::Distance;

use super::{Graph, NodeNo, RoadNo};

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
    /// answer. A road that starts and ends there is told once.
    pub(super) fn cuts_at(&self, at: NodeNo) -> Option<Vec<(RoadNo, Distance)>> {
        let junction = &self.junctions[&at];
        let mut roads: Vec<RoadNo> = Vec::new();
        for id in &junction.roads {
            if !roads.contains(id) {
                roads.push(*id);
            }
        }
        let length = |id: RoadNo| self.roads[&id].uncut_middle(self.left_hand).length();
        match roads[..] {
            [] => Some(Vec::new()),
            [id] => {
                let rule = if junction.edge { edge_of_area } else { dead_end };
                Some(vec![(id, rule(length(id), self.roads[&id].width()))])
            }
            [a, b] => going_on([length(a), length(b)]).map(|cuts| vec![(a, cuts[0]), (b, cuts[1])]),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Map, at, laid_out};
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
}
