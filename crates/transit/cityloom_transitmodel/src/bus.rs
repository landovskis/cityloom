//! The bus routes OpenStreetMap maps, and which streets and junctions of a network each uses. They have no timetable.

use std::collections::{BTreeMap, BTreeSet};

use cityloom_streetsmodel::{Direction, Network, NetworkTile, NodeId, RoadId};
use serde::{Deserialize, Serialize};

/// A bus route: one `type=route`, `route=bus` relation of OpenStreetMap, so each way a line runs is usually a route of
/// its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusRoute {
    /// The relation's id.
    pub id: i64,
    /// The number or letters riders know it by (`ref`).
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator: Option<String>,
    /// Where it goes (`to`).
    #[serde(rename = "to", default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// How many of its ways are on no street of the whole area imported: outside it, or not a street of the network.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub missing: u32,
    /// How many times one of its ways does not join the one listed before it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gaps: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A street's use by a bus route.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusUse {
    /// The route's `BusRoute::id`.
    pub route: i64,
    /// Which way along the street it runs, forward being from `edge.from` to `edge.to`; none where OpenStreetMap's
    /// data does not tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub travel: Option<Direction>,
}

/// The bus routes of a network, by the ids of its roads and junctions.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusRoutes {
    /// In order of id.
    pub routes: Vec<BusRoute>,
    /// The routes that use each road, in order of route id; a road none uses is not there.
    pub roads: BTreeMap<RoadId, Vec<BusUse>>,
    /// The routes through each junction, in order of id; a junction none passes is not there.
    pub junctions: BTreeMap<NodeId, Vec<i64>>,
}

impl BusRoutes {
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }

    pub fn route(&self, id: i64) -> Option<&BusRoute> {
        self.routes.binary_search_by_key(&id, |r| r.id).ok().map(|i| &self.routes[i])
    }

    pub fn on_road(&self, road: RoadId) -> &[BusUse] {
        self.roads.get(&road).map_or(&[], Vec::as_slice)
    }

    pub fn at_junction(&self, junction: NodeId) -> &[i64] {
        self.junctions.get(&junction).map_or(&[], Vec::as_slice)
    }

    /// Those of what `net`, a part of the network these are of, holds. `origins` names the road each piece of a cut
    /// road was a piece of (`Network::clip_to_pieces`); a road not there kept its id.
    pub fn within(&self, net: &Network, origins: &BTreeMap<RoadId, RoadId>) -> BusRoutes {
        let roads: BTreeMap<RoadId, Vec<BusUse>> = net
            .roads
            .iter()
            .filter_map(|road| {
                let id = road.edge.id;
                Some((id, self.roads.get(origins.get(&id).unwrap_or(&id))?.clone()))
            })
            .collect();
        let junctions: BTreeMap<NodeId, Vec<i64>> = net.junctions.iter().filter_map(|j| Some((j.id, self.junctions.get(&j.id)?.clone()))).collect();
        let ids: BTreeSet<i64> = roads.values().flatten().map(|u| u.route).chain(junctions.values().flatten().copied()).collect();
        let routes = ids.into_iter().filter_map(|id| self.route(id).cloned()).collect();
        BusRoutes { routes, roads, junctions }
    }

    /// Adds what these lack of `other`, the routes of another part of the same network: tiles share its ids.
    pub fn absorb(&mut self, other: &BusRoutes) {
        let held: BTreeSet<i64> = self.routes.iter().map(|r| r.id).collect();
        self.routes.extend(other.routes.iter().filter(|r| !held.contains(&r.id)).cloned());
        self.routes.sort_by_key(|r| r.id);
        for (&road, uses) in &other.roads {
            self.roads.entry(road).or_insert_with(|| uses.clone());
        }
        for (&junction, routes) in &other.junctions {
            self.junctions.entry(junction).or_insert_with(|| routes.clone());
        }
    }
}

/// A tile as the city archive carries it: a piece of the street network, with its bus routes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TransitTile {
    #[serde(flatten)]
    pub tile: NetworkTile,
    #[serde(default, skip_serializing_if = "BusRoutes::is_empty")]
    pub bus_routes: BusRoutes,
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_streetsmodel::{Control, Direction, Edge, Frame, Junction, Network, NetworkTile, NodeId, Point, Provenance, Road, RoadId, RoadType};

    fn route(id: i64) -> BusRoute {
        BusRoute { id, reference: Some(id.to_string()), name: None, operator: None, destination: None, missing: 0, gaps: 0 }
    }

    fn used(route: i64) -> Vec<BusUse> {
        vec![BusUse { route, travel: Some(Direction::Forward) }]
    }

    /// A network of these roads, each with the ids of its ends, and a junction at each end.
    fn network(roads: &[(u32, u32, u32)]) -> Network {
        let junction =
            |id: u32| Junction { id: NodeId(id), provenance: Provenance::default(), position: Point::new(0.0, 0.0), junction: false, control: Control::None };
        let mut nodes: Vec<u32> = roads.iter().flat_map(|r| [r.1, r.2]).collect();
        nodes.sort_unstable();
        nodes.dedup();
        Network {
            left_hand: false,
            junctions: nodes.into_iter().map(junction).collect(),
            roads: roads
                .iter()
                .map(|&(id, from, to)| Road {
                    edge: Edge { id: RoadId(id), from: NodeId(from), to: NodeId(to) },
                    provenance: Provenance::default(),
                    against: Vec::new(),
                    name: "Road".into(),
                    road_type: RoadType::Local,
                    zones: Vec::new(),
                    points: Vec::new(),
                })
                .collect(),
            corridors: Vec::new(),
            ways: Vec::new(),
        }
    }

    /// Route 1 on road 1, route 2 on road 2, route 3 on road 3, and route 4 only through junction 2.
    fn routes() -> BusRoutes {
        BusRoutes {
            routes: [1, 2, 3, 4].into_iter().map(route).collect(),
            roads: [(RoadId(1), used(1)), (RoadId(2), used(2)), (RoadId(3), used(3))].into(),
            junctions: [(NodeId(2), vec![4])].into(),
        }
    }

    fn ids(routes: &BusRoutes) -> Vec<i64> {
        routes.routes.iter().map(|r| r.id).collect()
    }

    #[test]
    fn a_route_is_written_with_its_ref_name_operator_and_destination() {
        let full = BusRoute { name: Some("Bus 7".into()), operator: Some("STM".into()), destination: Some("Victoria".into()), missing: 2, gaps: 1, ..route(7) };
        let json = serde_json::to_value(&full).unwrap();
        assert_eq!(json, serde_json::json!({"id": 7, "ref": "7", "name": "Bus 7", "operator": "STM", "to": "Victoria", "missing": 2, "gaps": 1}));
        assert_eq!(serde_json::from_value::<BusRoute>(json).unwrap(), full);
        assert_eq!(serde_json::to_string(&BusRoute { reference: None, ..route(7) }).unwrap(), r#"{"id":7}"#);
        assert_eq!(serde_json::to_string(&BusUse { route: 7, travel: None }).unwrap(), r#"{"route":7}"#);
    }

    #[test]
    fn a_road_or_junction_no_route_uses_has_none() {
        let routes = routes();
        assert_eq!((routes.on_road(RoadId(2)), routes.at_junction(NodeId(2))), (used(2).as_slice(), [4].as_slice()));
        assert!(routes.on_road(RoadId(9)).is_empty() && routes.at_junction(NodeId(9)).is_empty());
        assert_eq!((routes.route(3), routes.route(9)), (Some(&route(3)), None));
    }

    #[test]
    fn what_a_part_of_the_network_holds_keeps_exactly_its_routes() {
        let part = routes().within(&network(&[(1, 1, 2)]), &Default::default());
        assert_eq!(ids(&part), [1, 4]);
        assert_eq!(part.roads, [(RoadId(1), used(1))].into());
        assert_eq!(part.junctions, [(NodeId(2), vec![4])].into());
    }

    #[test]
    fn a_piece_of_a_cut_road_has_the_roads_routes() {
        // road 7 is a piece of road 2, ending in a new junction
        let part = routes().within(&network(&[(7, 2, 8)]), &[(RoadId(7), RoadId(2))].into());
        assert_eq!(ids(&part), [2, 4]);
        assert_eq!(part.roads, [(RoadId(7), used(2))].into());
    }

    #[test]
    fn absorbing_adds_what_these_routes_lack_each_once_in_order() {
        let whole = routes();
        let mut a = whole.within(&network(&[(3, 3, 4)]), &Default::default());
        a.absorb(&whole.within(&network(&[(1, 1, 2), (2, 2, 3), (3, 3, 4)]), &Default::default()));
        assert_eq!(a, whole);
    }

    #[test]
    fn a_tile_carries_its_routes_and_one_with_none_is_written_as_a_network_tile() {
        let tile = NetworkTile { frame: Frame { south: 45.5, west: -73.6, north: 45.6, east: -73.5 }, network: network(&[(1, 1, 2)]) };
        let bare = TransitTile { tile: tile.clone(), bus_routes: BusRoutes::default() };
        let written = serde_json::to_string(&bare).unwrap();
        // so a tile of an archive made before routes is one like this
        assert_eq!(written, serde_json::to_string(&tile).unwrap());
        assert_eq!(serde_json::from_str::<TransitTile>(&written).unwrap(), bare);
        let with = TransitTile { tile: tile.clone(), bus_routes: routes() };
        let written = serde_json::to_string(&with).unwrap();
        assert_eq!(serde_json::from_str::<TransitTile>(&written).unwrap(), with);
        assert_eq!(serde_json::from_str::<NetworkTile>(&written).unwrap(), tile, "what reads only streets still does");
    }
}
