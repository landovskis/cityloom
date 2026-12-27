use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use crate::{BusRoute, Corridor, Junction, Road, SourceWay};

/// The street network.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Network {
    /// Whether traffic keeps to the left.
    pub left_hand: bool,
    /// What stands at each node of the graph.
    pub junctions: Vec<Junction>,
    pub roads: Vec<Road>,
    /// The roads grouped by who they serve; see `Network::derive_corridors`. Kept only when there are some.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corridors: Vec<Corridor>,
    /// The OSM ways the roads and their lanes were read from, each once, in order of id; see `keep_used_ways`.
    /// Empty in a network kept before they were.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ways: Vec<SourceWay>,
    /// The bus routes its roads and junctions name, each once, in order of id. Empty where OpenStreetMap maps none,
    /// and in a network made before they were read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bus_routes: Vec<BusRoute>,
}

impl Network {
    /// The OSM way of this id that a road or a lane was read from; none where the network does not hold it. `ways`
    /// is in order of id, each once, as `keep_used_ways` leaves it.
    pub fn source_way(&self, id: i64) -> Option<&SourceWay> {
        self.ways.binary_search_by_key(&id, |w| w.id).ok().map(|i| &self.ways[i])
    }

    /// The bus route of this id; none where no road or junction of the network names it.
    pub fn bus_route(&self, id: i64) -> Option<&BusRoute> {
        self.bus_routes.binary_search_by_key(&id, |r| r.id).ok().map(|i| &self.bus_routes[i])
    }

    /// Of `bus_routes`, those `roads` or `junctions` name, in order of id: what a network of these, taken from this
    /// one, keeps.
    pub fn bus_routes_for(&self, roads: &[Road], junctions: &[Junction]) -> Vec<BusRoute> {
        let used: BTreeSet<i64> =
            roads.iter().flat_map(|r| r.buses.iter().map(|b| b.route)).chain(junctions.iter().flat_map(|j| j.buses.iter().copied())).collect();
        used.into_iter().filter_map(|id| self.bus_route(id).cloned()).collect()
    }

    /// Keeps of `ways` only those a road was made from (its `provenance`) or a lane is the track of (its `tracks`),
    /// each once, in order of id.
    pub fn keep_used_ways(&mut self) {
        let used = used_way_ids(&self.roads);
        self.ways.retain(|w| used.contains(&w.id));
        self.ways.sort_by_key(|w| w.id);
        self.ways.dedup_by_key(|w| w.id);
    }

    /// Of `ways`, those `roads` were made from or their lanes are the tracks of, in order of id: what a network of
    /// these roads, taken from this one, keeps.
    pub fn ways_for(&self, roads: &[Road]) -> Vec<SourceWay> {
        used_way_ids(roads).into_iter().filter_map(|id| self.source_way(id).cloned()).collect()
    }
}

/// The OSM ids of the ways `roads` were made from (their `provenance`) or their lanes are the tracks of.
fn used_way_ids(roads: &[Road]) -> BTreeSet<i64> {
    roads
        .iter()
        .flat_map(|r| r.provenance.ways().map(|w| w.id).chain(r.zones.iter().flat_map(|z| z.lanes.iter().flat_map(|l| l.tracks.iter().copied()))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction, Edge, Lane, LaneKind, NodeId, Provenance, RoadId, RoadType, WayRef, Zone};
    use std::collections::BTreeMap;

    fn way(id: i64) -> SourceWay {
        SourceWay { id, version: Some(1), tags: BTreeMap::from([("highway".into(), "residential".into())]) }
    }

    fn road(ways: &[i64], tracks: Vec<i64>) -> Road {
        let lane = Lane {
            kind: LaneKind::Bike,
            direction: Direction::Forward,
            width_m: 1.5,
            buffer_type: None,
            windows: vec![],
            ways: vec![0],
            tracks,
            shape: vec![],
        };
        Road {
            buses: Vec::new(),
            edge: Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
            provenance: Provenance::of_ways(ways.iter().map(|&id| WayRef::with_version(id, 1))),
            against: Vec::new(),
            name: "Rue".into(),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(vec![lane])],
            points: vec![],
        }
    }

    #[test]
    fn a_way_is_found_by_its_id() {
        let net = Network { ways: vec![way(3), way(8)], ..Network::default() };
        assert_eq!(net.source_way(8), Some(&way(8)));
        assert_eq!(net.source_way(5), None);
    }

    #[test]
    fn only_the_ways_the_roads_and_their_lanes_name_are_kept_each_once_in_order() {
        let mut net =
            Network { roads: vec![road(&[8, 3], vec![]), road(&[3], vec![20])], ways: vec![way(20), way(99), way(8), way(3), way(3)], ..Network::default() };
        net.keep_used_ways();
        assert_eq!(net.ways.iter().map(|w| w.id).collect::<Vec<_>>(), [3, 8, 20], "99 is named by nothing; 20 only by a lane's track");
    }

    #[test]
    fn a_network_kept_without_its_ways_reads_with_none_and_writes_none() {
        let net: Network = serde_json::from_str(r#"{"left_hand":false,"junctions":[],"roads":[]}"#).unwrap();
        assert!(net.ways.is_empty());
        assert_eq!(serde_json::to_string(&net).unwrap(), r#"{"left_hand":false,"junctions":[],"roads":[]}"#);
    }
}
