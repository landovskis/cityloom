use serde::{Deserialize, Serialize};

use crate::{BusUse, Direction, Edge, Lane, LaneKind, OsmRef, Point, Provenance, RoadType, Street, Zone};

/// A road of the network, by its id in it. Not an OSM way: see `WayRef`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RoadId(pub u32);

/// A street between two nodes, made from one or more OpenStreetMap ways. A road has a name: the importer leaves out
/// one without, or with a blank one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Road {
    /// Its id and the nodes it joins, from the first to the last.
    pub edge: Edge,
    /// The OSM ways it was made from, each with its version when known; the key an edit is kept under.
    pub provenance: Provenance,
    /// The ways of `provenance` drawn against the road (from `edge.to` towards `edge.from`), by their positions in
    /// it, in order: the importer makes one road of ways that meet head on, and a way's `:left` and `:right` tags
    /// name the road's other side. Empty, and not written, for a road whose ways all run with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub against: Vec<u32>,
    pub name: String,
    /// How the road ranks, from OSM's `highway` value.
    pub road_type: RoadType,
    /// The road divided lengthways, in order from `edge.from`: at least one, the first starting at 0 and each one
    /// after further along than the one before. A road made from one OSM way has one.
    pub zones: Vec<Zone>,
    /// The bus routes that run along it, each once, in order of route id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buses: Vec<BusUse>,
    /// The road's centre line.
    pub points: Vec<Point>,
}

impl Road {
    /// Whether the way at position `way` of `provenance` is drawn against the road.
    pub fn drawn_against(&self, way: u32) -> bool {
        self.against.binary_search(&way).is_ok()
    }

    /// Makes `against` that of the road seen from its other end: every way of `provenance` that ran with it runs
    /// against it, and the other way round.
    pub fn turn_ways(&mut self) {
        let turned: Vec<u32> = self
            .provenance
            .refs
            .iter()
            .enumerate()
            .filter(|(i, r)| matches!(r, OsmRef::Way(_)) && !self.drawn_against(*i as u32))
            .map(|(i, _)| i as u32)
            .collect();
        self.against = turned;
    }

    /// Whether the road was made from the way with this OSM id, whatever version of it.
    /// Whether `name` can name a road: it is there and is not blank.
    pub fn is_name(name: Option<&str>) -> bool {
        name.is_some_and(|n| !n.trim().is_empty())
    }

    /// The lanes of the first zone: all of them for a road of one zone, which is what the importer makes.
    pub fn base_lanes(&self) -> &[Lane] {
        self.zones.first().map_or(&[], |z| &z.lanes)
    }

    /// The first zone's lanes, to change. A road has a first zone, so this panics for one built with none.
    pub fn base_lanes_mut(&mut self) -> &mut Vec<Lane> {
        &mut self.zones.first_mut().expect("a road has a zone").lanes
    }

    /// Whether `zones` is as a road needs: one at least, the first at 0, each after further along, all finite.
    pub fn is_zoned(zones: &[Zone]) -> bool {
        zones.first().is_some_and(|z| z.from.metres() == 0.0)
            && zones.windows(2).all(|w| w[1].from.metres() > w[0].from.metres())
            && zones.iter().all(|z| z.from.metres().is_finite())
    }

    /// The length of the centre line, in metres.
    pub fn length_m(&self) -> f64 {
        self.points.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    /// Gives every lane the shape it has by lying straight along its zone, at its place across the road: the lanes
    /// are side by side, centred on the centre line, the first at the left. The shape runs from the zone's start to
    /// where the next zone starts, or the road's end. Done again whenever the lanes change.
    pub fn lay_out_lanes(&mut self) {
        let length = self.length_m();
        let ends: Vec<f64> = self.zones.iter().skip(1).map(|z| z.from.metres()).chain([length]).collect();
        for (zone, end) in self.zones.iter_mut().zip(ends) {
            let (from, end) = (zone.from.metres(), end.max(zone.from.metres()));
            let mut left = zone.lanes.iter().map(|l| l.width_m).sum::<f64>() / 2.0;
            for lane in &mut zone.lanes {
                let across = left - lane.width_m / 2.0;
                left -= lane.width_m;
                lane.shape = vec![Point::<Street>::new(from, across), Point::new(end, across)];
            }
        }
    }

    /// The speed limit of the first zone, which is the whole road's for a road of one zone.
    pub fn base_speed_kmh(&self) -> Option<u16> {
        self.zones.first().and_then(|z| z.speed_kmh)
    }

    pub fn has_way(&self, id: i64) -> bool {
        self.provenance.has_way(id)
    }

    /// Whether cars or buses arrive by the road at the node of one of its ends: its first (`edge.from`) or its last.
    pub fn arrives_at(&self, first: bool) -> bool {
        let (zone, toward) = if first { (self.zones.first(), Direction::Backward) } else { (self.zones.last(), Direction::Forward) };
        let traffic = |l: &Lane| matches!(l.kind, LaneKind::Driving | LaneKind::Bus);
        zone.is_some_and(|z| z.lanes.iter().any(|l| traffic(l) && (l.direction == toward || l.direction == Direction::Both)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Coordinate, NodeId, WayRef};

    fn road_of(zones: Vec<Zone>) -> Road {
        Road {
            buses: Vec::new(),
            edge: Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
            provenance: Provenance::of_ways([WayRef::with_version(5, 49), WayRef::new(7)]),
            against: Vec::new(),
            name: "Main".into(),
            road_type: RoadType::Local,
            zones,
            points: vec![Point::new(0.0, 1.0)],
        }
    }

    #[test]
    fn traffic_arrives_at_an_end_by_the_lanes_of_the_zone_there() {
        use crate::Direction::*;
        let of = |lanes: &[(LaneKind, crate::Direction)]| lanes.iter().map(|&(kind, direction)| Lane { kind, direction, ..lane(3.0) }).collect::<Vec<_>>();
        let ends = |zones: Vec<Zone>| (road_of(zones.clone()).arrives_at(true), road_of(zones).arrives_at(false));
        assert_eq!(ends(vec![Zone::whole(of(&[(LaneKind::Driving, Forward), (LaneKind::Sidewalk, Backward)]))]), (false, true), "one way, on");
        assert_eq!(ends(vec![Zone::whole(of(&[(LaneKind::Bus, Backward), (LaneKind::Bike, Forward)]))]), (true, false), "one way back, a bus lane");
        assert_eq!(ends(vec![Zone::whole(of(&[(LaneKind::Driving, Both)]))]), (true, true));
        assert_eq!(ends(vec![Zone::whole(of(&[(LaneKind::Sidewalk, Both)]))]), (false, false));
        let two = vec![
            Zone::whole(of(&[(LaneKind::Driving, Backward)])),
            Zone { from: Coordinate::new(50.0), speed_kmh: None, lanes: of(&[(LaneKind::Driving, Forward)]) },
        ];
        assert_eq!(ends(two), (true, true), "each end by its own zone");
        assert_eq!(ends(vec![]), (false, false));
    }

    fn lane(width_m: f64) -> Lane {
        Lane {
            tracks: Vec::new(),
            ways: Vec::new(),
            kind: crate::LaneKind::Driving,
            direction: crate::Direction::Forward,
            width_m,
            buffer_type: None,
            windows: vec![],
            shape: vec![],
        }
    }

    #[test]
    fn a_road_whose_ways_all_run_with_it_writes_no_against() {
        let road = road_of(vec![Zone::whole(vec![lane(3.0)])]);
        let json = serde_json::to_value(&road).unwrap();
        assert!(json.get("against").is_none(), "{json}");
        assert!(!road.drawn_against(0) && !road.drawn_against(1));
    }

    #[test]
    fn a_way_drawn_against_its_road_is_kept_by_its_position() {
        let mut road = road_of(vec![Zone::whole(vec![lane(3.0)])]);
        road.against = vec![1];
        let json = serde_json::to_value(&road).unwrap();
        assert_eq!(json["against"], serde_json::json!([1]));
        let back: Road = serde_json::from_value(json).unwrap();
        assert_eq!(back, road);
        assert!(!back.drawn_against(0) && back.drawn_against(1));
    }

    #[test]
    fn turning_a_road_turns_every_one_of_its_ways() {
        let mut road = road_of(vec![Zone::whole(vec![lane(3.0)])]);
        road.against = vec![1];
        road.turn_ways();
        assert_eq!(road.against, [0]);
        road.turn_ways();
        assert_eq!(road.against, [1], "turned twice, as it was");
    }

    #[test]
    fn turning_counts_only_the_ways_of_the_provenance() {
        let mut road = road_of(vec![Zone::whole(vec![lane(3.0)])]);
        road.provenance.refs.insert(1, crate::NodeRef::new(9).into());
        road.turn_ways();
        assert_eq!(road.against, [0, 2], "the node at position 1 runs no way");
    }

    #[test]
    fn a_road_id_is_kept_as_the_bare_number() {
        assert_eq!(serde_json::to_string(&RoadId(4)).unwrap(), "4");
        assert_eq!(serde_json::from_str::<RoadId>("4").unwrap(), RoadId(4));
    }

    #[test]
    fn a_road_is_kept_with_its_edge_provenance_and_zones() {
        let mut road = road_of(vec![Zone::whole(vec![lane(3.0)]), Zone { from: Coordinate::new(40.0), speed_kmh: Some(30), lanes: vec![lane(3.0)] }]);
        road.zones[0].speed_kmh = Some(50);
        let json = serde_json::to_value(&road).unwrap();
        assert_eq!(json["edge"], serde_json::json!({"id": 1, "from": 1, "to": 2}));
        assert_eq!(json["provenance"], serde_json::json!([{"way": {"id": 5, "version": 49}}, {"way": {"id": 7}}]));
        assert_eq!(json["zones"][0]["speed_kmh"], 50);
        assert_eq!(serde_json::from_value::<Road>(json).unwrap(), road);
    }

    #[test]
    fn a_zone_with_no_speed_limit_says_none() {
        let json = serde_json::to_value(Zone::whole(vec![])).unwrap();
        assert!(json.get("speed_kmh").is_none(), "{json}");
    }

    #[test]
    fn the_speed_limit_of_a_road_is_its_first_zones() {
        let mut road = road_of(vec![Zone::whole(vec![]), Zone { from: Coordinate::new(10.0), speed_kmh: Some(30), lanes: vec![] }]);
        assert_eq!(road.base_speed_kmh(), None);
        road.zones[0].speed_kmh = Some(50);
        assert_eq!(road.base_speed_kmh(), Some(50));
    }

    #[test]
    fn a_road_whose_zones_do_not_start_at_0_and_run_on_in_order_is_not_zoned() {
        for zones in [
            vec![],
            vec![Zone { from: Coordinate::new(5.0), speed_kmh: None, lanes: vec![] }],
            vec![Zone::whole(vec![]), Zone { from: Coordinate::new(0.0), speed_kmh: None, lanes: vec![] }],
            vec![Zone::whole(vec![]), Zone { from: Coordinate::new(f64::NAN), speed_kmh: None, lanes: vec![] }],
        ] {
            assert!(!Road::is_zoned(&zones), "{zones:?}");
        }
    }

    #[test]
    fn lanes_are_laid_out_side_by_side_along_their_zone() {
        let mut road = road_of(vec![Zone::whole(vec![lane(3.0), lane(1.0)]), Zone { from: Coordinate::new(60.0), speed_kmh: None, lanes: vec![lane(2.0)] }]);
        road.points = vec![Point::new(0.0, 0.0), Point::new(0.0, 100.0)];
        road.lay_out_lanes();
        let shapes: Vec<Vec<(f64, f64)>> = road.zones.iter().flat_map(|z| &z.lanes).map(|l| l.shape.iter().map(|p| (p.x_m(), p.y_m())).collect()).collect();
        // 4 m wide: the 3 m lane is centred 0.5 m left of the centre line, the 1 m lane 1.5 m right of it
        assert_eq!(shapes, [vec![(0.0, 0.5), (60.0, 0.5)], vec![(0.0, -1.5), (60.0, -1.5)], vec![(60.0, 0.0), (100.0, 0.0)]]);
    }

    #[test]
    fn a_name_is_there_and_not_blank() {
        assert!(!Road::is_name(None));
        assert!(!Road::is_name(Some("  ")));
        assert!(Road::is_name(Some("Main")));
    }
}
