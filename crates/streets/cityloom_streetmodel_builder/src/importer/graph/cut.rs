//! Cuts the ways of OpenStreetMap into roads, at the points they share.

use std::collections::{BTreeMap, HashMap, HashSet};

use geom::{Circle, Distance, HashablePt2D, PolyLine, Pt2D, Speed};
use osm2streets::osm::NodeID;
use osm2streets::{DrivingSide, MapConfig};
use streets_reader::osm_reader::{Document, Way};

use super::ways::is_street;
use super::{Graph, Junction, NodeNo, Placement, Road, RoadNo};
use crate::importer::lanes::rules_of;
use crate::importer::their_lanes::lanes_of_way;
use crate::importer::{is_off_road, pieces_of_ways};

/// How far, in metres, a point of a way may lie from its line and be left out of it. A curve of many points close
/// together cannot be moved aside.
const SIMPLER_M: f64 = 0.5;

/// The radius of the circle a junction is before it is laid out, in metres.
pub const CIRCLE_M: f64 = 3.0;

/// Where the points of the ways ended up. A point, not a node of OpenStreetMap, says where ways meet, because cutting
/// them to an area makes points that are no node.
#[derive(Debug, Default)]
pub struct Points {
    /// The road each point inside one lies on, those left out of its line too.
    pub roads: HashMap<HashablePt2D, RoadNo>,
    pub junctions: HashMap<HashablePt2D, NodeNo>,
}

/// The roads and junctions of the document's streets, none of them laid out yet. A road that ends where it starts is
/// left out.
pub fn cut(doc: &Document, config: &MapConfig) -> (Graph, Points) {
    let streets: Vec<_> = pieces_of_ways(doc).into_iter().filter(|(_, way)| !is_off_road(&way.tags) && is_street(&way.tags) && !way.pts.is_empty()).collect();
    let mut points = Points::default();
    let mut graph = Graph {
        left_hand: config.driving_side == DrivingSide::Left,
        roads: BTreeMap::new(),
        junctions: junctions(doc, streets.iter().map(|(_, way)| way.pts.as_slice()), &mut points.junctions),
    };
    let mut next = 0;
    for (id, way) in streets {
        let whole = as_a_road(way, config);
        let mut piece = vec![way.pts[0]];
        for &point in &way.pts[1..] {
            piece.push(point);
            let Some(&to) = points.junctions.get(&point.to_hashable()) else { continue };
            let road = RoadNo(next);
            next += 1;
            points.roads.extend(piece[1..piece.len() - 1].iter().map(|inside| (inside.to_hashable(), road)));
            let from = points.junctions[&piece[0].to_hashable()];
            // there is no line for a road of no length, or for one that comes back to its start
            if let Ok(line) = PolyLine::new(Pt2D::simplify_rdp(std::mem::replace(&mut piece, vec![point]), SIMPLER_M)) {
                graph.roads.insert(road, Road { id: road, from, to, ways: vec![id], middle: line.clone(), line, ..whole.clone() });
                for end in [from, to] {
                    graph.junctions.get_mut(&end).expect("a road ends at junctions of the graph").roads.push(road);
                }
            }
        }
    }
    (graph, points)
}

/// A junction at each end of each way, and at each point met a second time.
fn junctions<'a>(doc: &Document, ways: impl Iterator<Item = &'a [Pt2D]>, places: &mut HashMap<HashablePt2D, NodeNo>) -> BTreeMap<NodeNo, Junction> {
    // of nodes at one point, the last
    let nodes: HashMap<HashablePt2D, NodeID> = doc.nodes.iter().map(|(id, node)| (node.pt.to_hashable(), *id)).collect();
    let signals: HashSet<HashablePt2D> =
        doc.nodes.values().filter(|node| node.tags.is("highway", "traffic_signals")).map(|node| node.pt.to_hashable()).collect();
    let mut met: HashMap<HashablePt2D, usize> = HashMap::new();
    let mut found = BTreeMap::new();
    for way in ways {
        for (i, point) in way.iter().enumerate() {
            let place = point.to_hashable();
            let times = met.entry(place).or_default();
            *times += 1;
            if (*times < 2 && i != 0 && i != way.len() - 1) || places.contains_key(&place) {
                continue;
            }
            let id = NodeNo(places.len());
            places.insert(place, id);
            let node = nodes.get(&place).copied();
            let junction = Junction {
                id,
                nodes: node.into_iter().collect(),
                roads: Vec::new(),
                edge: node.is_none(),
                signals: signals.contains(&place),
                crossing: false,
                outline: Circle::new(*point, Distance::meters(CIRCLE_M)).to_polygon(),
                kept_ends: BTreeMap::new(),
            };
            found.insert(id, junction);
        }
    }
    found
}

/// What each road of a way has of it; its number, its ends and its line are yet to be given.
fn as_a_road(way: &Way, config: &MapConfig) -> Road {
    let tag = |key: &str| way.tags.get(key).map(String::as_str);
    Road {
        id: RoadNo(0),
        from: NodeNo(0),
        to: NodeNo(0),
        ways: Vec::new(),
        name: tag("name").map(str::to_owned),
        highway: tag("highway").or(tag("railway")).unwrap_or_default().to_owned(),
        layer: tag("layer").and_then(|layer| layer.parse::<f64>().ok()).map_or(0, |layer| layer as isize),
        speed: tag("maxspeed").and_then(speed),
        lanes: lanes_of_way(&way.tags, config).into(),
        rules: rules_of(way.tags.inner(), config.driving_side == DrivingSide::Left).into(),
        placement: Placement::of(way.tags.inner()),
        line: PolyLine::dummy(),
        cut_start: Distance::ZERO,
        cut_end: Distance::ZERO,
        middle: PolyLine::dummy(),
        swallowed: tag("junction") == Some("intersection"),
        signals_start: false,
        signals_end: false,
    }
}

/// A speed limit in kilometres an hour, or in miles an hour where it says so.
fn speed(limit: &str) -> Option<Speed> {
    let (number, unit): (&str, fn(f64) -> Speed) = match limit.strip_suffix(" mph") {
        Some(miles) => (miles, Speed::miles_per_hour),
        None => (limit, Speed::km_per_hour),
    };
    number.parse::<f64>().ok().filter(|n| n.is_finite()).map(unit)
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Map, at, between, laid_out};
    use super::*;
    use crate::importer::lanes::text;

    fn ends(graph: &Graph) -> Vec<(usize, i64, usize, usize)> {
        graph.roads.values().map(|r| (r.id.0, r.ways[0].0, r.from.0, r.to.0)).collect()
    }

    fn nodes(graph: &Graph) -> Vec<Vec<i64>> {
        graph.junctions.values().map(|j| j.nodes.iter().map(|n| n.0).collect()).collect()
    }

    fn graph(map: &Map) -> Graph {
        let (doc, config) = map.read(None);
        cut(&doc, &config).0
    }

    fn crossing() -> Map {
        Map::default().node(1, 0.0, 100.0).node(2, 100.0, 100.0).node(3, 200.0, 100.0).node(4, 100.0, 0.0).node(5, 100.0, 200.0)
    }

    #[test]
    fn two_crossing_ways_are_four_roads_and_five_junctions() {
        let map = crossing().way(10, &[1, 2, 3], &[]).way(11, &[4, 2, 5], &[]);
        let graph = graph(&map);
        // numbered as they are met: the ends of the first way, then the end of the second, their shared node, its other end
        assert_eq!(nodes(&graph), [[1], [3], [4], [2], [5]]);
        assert_eq!(ends(&graph), [(0, 10, 0, 3), (1, 10, 3, 1), (2, 11, 2, 3), (3, 11, 3, 4)]);
        assert_eq!(graph.junctions[&NodeNo(3)].roads, [0, 1, 2, 3].map(RoadNo));
        assert!(graph.junctions.values().all(|j| !j.edge && !j.signals));
    }

    #[test]
    fn a_way_that_passes_its_own_point_is_cut_there() {
        let map = crossing().way(10, &[1, 2, 3, 5, 2, 4], &[]);
        assert_eq!(nodes(&graph(&map)), [[1], [2], [4]]);
        assert_eq!(ends(&graph(&map)), [(0, 10, 0, 1), (2, 10, 1, 2)], "a road that comes back to its start is left out");
    }

    #[test]
    fn two_ways_that_meet_end_to_end_have_a_junction_between_them() {
        let map = crossing().way(10, &[1, 2], &[]).way(11, &[3, 2], &[]);
        assert_eq!(ends(&graph(&map)), [(0, 10, 0, 1), (1, 11, 2, 1)]);
    }

    #[test]
    fn a_way_cut_by_the_area_ends_at_its_edge() {
        let (doc, config) = crossing().way(10, &[1, 2, 3], &[]).read(Some([(50.0, 0.0), (250.0, 200.0)]));
        let (graph, _) = cut(&doc, &config);
        let found: Vec<(bool, usize)> = graph.junctions.values().map(|j| (j.edge, j.nodes.len())).collect();
        assert_eq!(found.iter().filter(|j| **j == (true, 0)).count(), 1, "{found:?}");
        assert_eq!(found.iter().filter(|j| **j == (false, 1)).count(), 1, "{found:?}");
    }

    #[test]
    fn a_way_the_area_cuts_in_two_has_the_lanes_of_each_piece() {
        // the street leaves the area in the north and comes back; only its eastern half has a bike track beside it, which
        // runs both ways and so is two lanes
        let map = Map::default().node(1, 0.0, 0.0).node(2, 0.0, 440.0).node(3, 310.0, 440.0).node(4, 310.0, 0.0);
        let map = map.node(5, 318.0, 50.0).node(6, 318.0, 150.0).way(10, &[1, 2, 3, 4], &[("cycleway:left", "separate")]);
        let (doc, config) = map.way(20, &[5, 6], &[("highway", "cycleway"), ("oneway", "no")]).read(Some([(-80.0, -100.0), (400.0, 220.0)]));
        let bike_lanes = |road: &Road| road.lanes.iter().filter(|lane| lane.kind == crate::importer::lanes::Kind::Bike).count();
        assert_eq!(cut(&doc, &config).0.roads.values().map(bike_lanes).collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn a_signal_at_a_junction_is_its_own() {
        let map = Map::default().node(1, 0.0, 0.0).node_with(2, 100.0, 0.0, &[("highway", "traffic_signals")]).node(3, 200.0, 10.0);
        let graph = graph(&map.way(10, &[1, 2], &[]).way(11, &[2, 3], &[]));
        assert_eq!(graph.junctions.values().map(|j| j.signals).collect::<Vec<_>>(), [false, true, false]);
    }

    #[test]
    fn a_signal_counts_beside_a_node_at_the_same_point_that_has_none() {
        let map = Map::default().node(1, 0.0, 0.0).node_with(2, 100.0, 50.0, &[("highway", "traffic_signals")]).node(3, 200.0, 0.0);
        let graph = graph(&map.node(9, 100.0, 50.0).way(10, &[1, 2], &[]).way(11, &[2, 3], &[]));
        assert_eq!(graph.junctions.values().filter(|j| j.signals).count(), 1);
    }

    #[test]
    fn the_side_a_country_drives_on_reaches_the_graph() {
        // a one-way street has its bike lane on the side traffic keeps to
        let tags = [("oneway", "yes"), ("cycleway", "lane"), ("cycleway:left:surface", "asphalt")];
        for (map, left_hand) in [(Map::default(), false), (Map::in_england(), true)] {
            let map = map.node(1, 0.0, 0.0).node(2, 100.0, 50.0).node(3, 200.0, 0.0).node(4, 300.0, 50.0);
            let graph = laid_out(&map.way(10, &[1, 2], &[]).way(11, &[2, 3], &[]).way(12, &[3, 4], &tags));
            assert_eq!(graph.left_hand, left_hand);
            assert_eq!(graph.is_junction(at(&graph, 2)), !left_hand);
            assert_eq!(graph.roads[&between(&graph, 3, 4)].rules.contains_key("cycleway:left:surface"), left_hand);
        }
    }

    #[test]
    fn a_road_keeps_what_its_way_says() {
        let tags = [("highway", "tertiary"), ("name", "A"), ("layer", "1.5"), ("maxspeed", "30 mph"), ("oneway", "yes"), ("junction", "intersection")];
        let map = crossing().way(10, &[1, 2], &tags).way(11, &[2, 3], &[("layer", "x"), ("maxspeed", "40")]).way(12, &[2, 5], &[("maxspeed", "CA:urban")]);
        let graph = graph(&map);
        let road = &graph.roads[&RoadNo(0)];
        assert_eq!((road.highway.as_str(), road.name.as_deref(), road.layer, road.swallowed), ("tertiary", Some("A"), 1, true));
        assert_eq!(text(&road.lanes), "d/^");
        let kmh = |n: usize| graph.roads[&RoadNo(n)].speed.map(|s| (s.inner_meters_per_second() * 3.6).round());
        assert_eq!([0, 1, 2].map(kmh), [Some(48.0), Some(40.0), None]);
        assert_eq!((graph.roads[&RoadNo(1)].layer, graph.roads[&RoadNo(1)].swallowed), (0, false));
    }

    #[test]
    fn a_line_is_made_simpler_and_its_points_are_still_found() {
        let map = Map::default().node(1, 0.0, 0.0).node(2, 50.0, 0.3).node(3, 100.0, 0.0).way(10, &[1, 2, 3], &[]);
        let (doc, config) = map.read(None);
        let (graph, points) = cut(&doc, &config);
        assert_eq!(graph.roads[&RoadNo(0)].line.points().len(), 2, "30 cm aside is left out");
        assert_eq!((points.roads.len(), points.junctions.len()), (1, 2));
    }

    #[test]
    fn a_way_of_one_point_or_of_equal_points_makes_no_road() {
        let map = crossing().node(6, 100.0, 100.0).way(10, &[1], &[]).way(11, &[2, 6], &[]).way(12, &[2, 2], &[]).way(13, &[1, 2], &[]);
        assert_eq!(graph(&map).roads.values().map(|r| r.ways[0].0).collect::<Vec<_>>(), [13]);
    }

    #[test]
    fn a_file_with_no_street_is_an_empty_graph() {
        let graph = graph(&crossing().way(10, &[1, 2], &[("highway", "proposed")]));
        assert!(graph.roads.is_empty() && graph.junctions.is_empty());
    }

    #[test]
    fn a_way_whose_lists_disagree_has_the_lanes_osm2streets_gives_it() {
        let tags = [("highway", "primary"), ("oneway", "yes"), ("bus:lanes", "yes|yes|yes|designated"), ("psv:lanes", "yes|yes|designated")];
        let map = crossing().way(10, &[1, 2], &tags).way(11, &[2, 3], &[]);
        let (doc, config) = map.read(None);
        let (graph, _) = cut(&doc, &config);
        let theirs = osm2streets::get_lane_specs_ltr(&doc.ways[&osm2streets::osm::WayID(10)].tags, &config);
        assert_eq!(graph.roads[&RoadNo(0)].lanes.len(), theirs.len());
        assert_eq!(text(&graph.roads[&RoadNo(1)].lanes), "dd/v^");
    }
}
