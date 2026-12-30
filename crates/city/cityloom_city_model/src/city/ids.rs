//! Which road and node of a network each street and junction number of its city stands for: the map and the pages
//! know a place by its uid, the data read for an area by the network's ids.

use cityloom_streetsmodel::{Network, NodeId, RoadId};

use crate::street::model::map::laid_out;

/// The network's ids of the city's places, the place of uid n at index n - 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceIds {
    pub roads: Vec<RoadId>,
    pub nodes: Vec<NodeId>,
}

/// The ids of the places of `City::from_network(network, …)`.
pub fn place_ids(network: &Network) -> PlaceIds {
    let made_of = laid_out(network);
    PlaceIds { roads: made_of.roads.iter().map(|r| r.edge.id).collect(), nodes: made_of.nodes.iter().map(|n| n.id).collect() }
}

impl PlaceIds {
    /// The road of the street `uid`.
    pub fn road(&self, uid: u32) -> Option<RoadId> {
        at(&self.roads, uid)
    }

    /// The node of the junction or connection `uid`.
    pub fn node(&self, uid: u32) -> Option<NodeId> {
        at(&self.nodes, uid)
    }

    /// The uid of the street made of `road`; None for a road the city leaves out.
    pub fn street_uid(&self, road: RoadId) -> Option<u32> {
        uid_of(&self.roads, road)
    }

    /// The uid of `node` in the city; None for a node the city leaves out.
    pub fn node_uid(&self, node: NodeId) -> Option<u32> {
        uid_of(&self.nodes, node)
    }
}

fn at<T: Copy>(ids: &[T], uid: u32) -> Option<T> {
    ids.get((uid as usize).checked_sub(1)?).copied()
}

fn uid_of<T: PartialEq>(ids: &[T], id: T) -> Option<u32> {
    ids.iter().position(|i| *i == id).map(|i| i as u32 + 1)
}

#[cfg(test)]
mod tests {
    use cityloom_streetsmodel::{Control, Direction, Edge, Junction, Lane, LaneKind, Point, Provenance, Road, RoadType, Zone};

    use super::*;
    use crate::city::model::City;

    /// A network whose first node nothing leads to and whose first road is a loop: the layout leaves both out, so
    /// the uids are not the positions in the network.
    fn with_a_loop() -> Network {
        let node = |id: u32, x_m, y_m| Junction {
            id: NodeId(id),
            provenance: Provenance::of_nodes([]),
            position: Point::new(x_m, y_m),
            junction: false,
            control: Control::None,
        };
        let road = |id: u32, from: u32, to: u32, points| Road {
            edge: Edge { id: RoadId(id), from: NodeId(from), to: NodeId(to) },
            provenance: Provenance::of_ways([]),
            against: Vec::new(),
            name: format!("Street {id}"),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(vec![Lane {
                tracks: Vec::new(),
                ways: Vec::new(),
                kind: LaneKind::Driving,
                direction: Direction::Forward,
                width_m: 3.0,
                buffer_type: None,
                windows: vec![],
                shape: vec![],
            }])],
            points,
        };
        Network {
            ways: Vec::new(),
            left_hand: false,
            corridors: vec![],
            junctions: vec![node(9, -100.0, 0.0), node(1, 0.0, 0.0), node(2, 100.0, 0.0), node(3, 100.0, -50.0)],
            roads: vec![
                road(10, 1, 1, vec![Point::new(0.0, 0.0), Point::new(0.0, 20.0), Point::new(0.0, 0.0)]),
                road(20, 1, 2, vec![Point::new(0.0, 0.0), Point::new(50.0, -10.0), Point::new(100.0, 0.0)]),
                road(30, 2, 3, vec![Point::new(100.0, 0.0), Point::new(100.0, -50.0)]),
            ],
        }
    }

    #[test]
    fn uids_skip_the_roads_the_layout_leaves_out() {
        let network = with_a_loop();
        let ids = place_ids(&network);
        assert_eq!(ids.road(1), Some(RoadId(20)));
        assert_eq!(ids.road(2), Some(RoadId(30)));
        assert_eq!(ids.road(3), None);
        assert_eq!(ids.street_uid(RoadId(20)), Some(1));
        assert_eq!(ids.street_uid(RoadId(10)), None);
        assert_eq!(ids.node(1), Some(NodeId(1)), "a node nothing leads to takes no number");
        assert_eq!(ids.node(4), None);
        assert_eq!(ids.node_uid(NodeId(3)), Some(3));
        assert_eq!(ids.node_uid(NodeId(9)), None);
        let city = City::from_network(&network, "Testville");
        assert_eq!(city.street_shape(1), Some(vec![[0, 0], [50_000, 10_000], [100_000, 0]]));
    }

    #[test]
    fn uid_zero_is_no_place() {
        let ids = place_ids(&with_a_loop());
        assert_eq!(ids.road(0), None);
        assert_eq!(ids.node(0), None);
    }
}
