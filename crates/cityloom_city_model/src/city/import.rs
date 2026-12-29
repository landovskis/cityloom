//! A city made from a street network read from OpenStreetMap.

use std::collections::{BTreeMap, BTreeSet};

use cityloom_streetsmodel::street::{
    PieceSource, bike_curbs, class_of, has_empty_buffer, lanes_before_buffers, legacy_pieces, one_way_bike_lanes, piece_sources, pieces, refs,
};
use cityloom_streetsmodel::{Control, Lane, Network, NodeId, Point, Road, RoadId, RoadType, SourceWay};

use super::model::{City, EdgeDef, Layout, NodeDef};
use crate::junction::model::{ALL_WAY_STOP, MAX_ARMS, MIN_ARMS, PRIORITY, SIGNAL, UNCONTROLLED};
use crate::shared::catalogue::Side;
use crate::street::model::StreetExt;
use crate::street::model::{Piece, Segment, Speed, Street, Zone, ZoneEnd, ZoneFrame};

/// How wide a corner is rounded where nothing in the data says.
const CORNER_MM: i32 = 4_000;

/// The control of a junction where `roads` meet, before what a priority leaves to stop is known (`settle_priority`).
/// Where no sign is mapped, side streets stop, but for motorways: nothing stops where they meet or part.
fn control_of(c: &Control, roads: &[&Road]) -> usize {
    match c {
        Control::Signals => SIGNAL,
        Control::Signs | Control::Priority(_) => ALL_WAY_STOP,
        Control::None if roads.iter().all(|r| r.road_type == RoadType::Motorway) => UNCONTROLLED,
        Control::None => PRIORITY,
    }
}

/// How far along a road to look for the way it leaves a junction: past the rounding of its corner.
const LOOK_M: f64 = 20.0;

/// The way a road leaves its first point and its last, in degrees clockwise from north, from a point
/// about `LOOK_M` along it (or its far end, if it is shorter).
fn headings(points: &[Point]) -> Option<(f64, f64)> {
    let along = |line: &[Point]| -> Option<f64> {
        let origin = *line.first()?;
        let mut run = 0.0;
        let mut at = origin;
        for &p in &line[1..] {
            run += p.distance(at);
            at = p;
            if run >= LOOK_M {
                break;
            }
        }
        let (dx, dy) = (at.x_m() - origin.x_m(), at.y_m() - origin.y_m());
        (dx != 0.0 || dy != 0.0).then(|| dx.atan2(dy).to_degrees().rem_euclid(360.0))
    };
    let reversed: Vec<Point> = points.iter().rev().copied().collect();
    Some((along(points)?, along(&reversed)?))
}

/// A road's centreline in layout millimetres with its two ends set to where its nodes are, so that a street
/// meets its junctions; None for a road with fewer than two points.
fn shape_mm(points: &[Point], from: (i32, i32), to: (i32, i32), mm_of: &impl Fn(f64, f64) -> (i32, i32)) -> Option<Vec<(i32, i32)>> {
    if points.len() < 2 {
        return None;
    }
    let mut line: Vec<(i32, i32)> = points.iter().map(|p| mm_of(p.x_m(), p.y_m())).collect();
    let last = line.len() - 1;
    line[0] = from;
    line[last] = to;
    Some(line)
}

/// Gives `street`, made from the first zone of `road`, a zone for each of the road's, measured along it as `frame`
/// says: each with its own pieces (uids the street issues) and speed limit, then settled, so a zone like the first
/// is the street's base. From the last end the zones are listed from that end, the road's last piece first.
/// Zones that would make the street unsound (a piece with no lanes, starts the same once rounded) are not opened:
/// the street keeps its first zone only, since an unsound street is never kept, so an edit to it would be lost.
fn open_zones(street: &mut Street, road: &Road, ways: &[SourceWay], frame: ZoneFrame) {
    let mut zoned = street.clone();
    fill_zones(&mut zoned, road, ways, frame);
    if zoned.is_sound() {
        *street = zoned;
    }
}

/// Gives each of `segments`, made of `pieces(lanes)`, what `road` says of it beyond its piece: its source, with the width,
/// direction and time windows `Street::imported` gave it, which the editor fits to its kind; and no curb where it is a
/// bike lane that has none (`bike_curbs`), since a new piece starts with one.
fn read_from(segments: &mut [Segment], road: &Road, lanes: &[Lane], ways: &[SourceWay]) {
    for ((segment, source), curbed) in segments.iter_mut().zip(piece_sources(road, lanes, ways)).zip(bike_curbs(road, lanes, ways)) {
        let (width_mm, direction, variants) = (segment.width_mm, segment.direction, segment.variants.clone());
        segment.source = Some(PieceSource { width_mm, direction, variants, ..source });
        if !curbed {
            segment.curb = None;
        }
    }
}

/// `open_zones` without the check that the zoned street is sound.
fn fill_zones(street: &mut Street, road: &Road, ways: &[SourceWay], frame: ZoneFrame) {
    let length_m = road.length_m();
    if road.zones.len() < 2 || length_m <= 0.0 {
        return;
    }
    let at_mm = |m: f64| (m / length_m * frame.length_mm as f64).round() as i32;
    let ends = road.zones.iter().skip(1).map(|z| z.from.metres()).chain([length_m]);
    let mut zones = Vec::with_capacity(road.zones.len());
    for (zone, end) in road.zones.iter().zip(ends) {
        let mut segments = Street::imported(street.class, street.side, &pieces(&zone.lanes)).segments;
        read_from(&mut segments, road, &zone.lanes, ways);
        for s in &mut segments {
            s.uid = street.next_uid;
            street.next_uid += 1;
        }
        let from_mm = match frame.from_end {
            ZoneEnd::First => at_mm(zone.from.metres()),
            ZoneEnd::Last => at_mm(length_m - end),
        };
        zones.push(Zone { from_mm, segments: Some(segments), name: None, speed: Speed::from_kmh(zone.speed_kmh) });
    }
    if frame.from_end == ZoneEnd::Last {
        zones.reverse();
    }
    street.zones = zones;
    street.from_end = frame.from_end;
    street.length_mm = Some(frame.length_mm);
    street.settle_zones();
    street.settle_class();
}

/// What of a network the city is made of.
pub(super) struct LaidOut<'a> {
    /// The roads meeting at each node, those whose other end the network lacks included.
    meeting: BTreeMap<NodeId, Vec<&'a Road>>,
    /// The nodes and the streets' roads, each in the order the city numbers them, from 1.
    pub(super) nodes: Vec<&'a cityloom_streetsmodel::Junction>,
    pub(super) roads: Vec<&'a Road>,
}

/// Roads that start and end at one node, that have no lanes, or that start or end at a node the network lacks are left
/// out, and so is a node nothing leads to.
pub(super) fn laid_out(network: &Network) -> LaidOut<'_> {
    let roads: Vec<_> = network.roads.iter().filter(|r| r.edge.from != r.edge.to && !r.base_lanes().is_empty()).collect();
    let mut meeting: BTreeMap<NodeId, Vec<&Road>> = BTreeMap::new();
    for &r in &roads {
        meeting.entry(r.edge.from).or_default().push(r);
        meeting.entry(r.edge.to).or_default().push(r);
    }
    let nodes: Vec<_> = network.junctions.iter().filter(|n| meeting.contains_key(&n.id)).collect();
    let kept: BTreeSet<NodeId> = nodes.iter().map(|n| n.id).collect();
    let roads = roads.into_iter().filter(|r| kept.contains(&r.edge.from) && kept.contains(&r.edge.to)).collect();
    LaidOut { meeting, nodes, roads }
}

/// A network's ids of the roads and nodes of a city, by the city's numbers.
pub type NetworkIds = (BTreeMap<u32, RoadId>, BTreeMap<u32, NodeId>);

impl City {
    /// The network's ids of the streets and junctions of the city made from it (`from_network`).
    pub fn network_ids(network: &Network) -> NetworkIds {
        let LaidOut { nodes, roads, .. } = laid_out(network);
        (roads.iter().zip(1..).map(|(r, uid)| (uid, r.edge.id)).collect(), nodes.iter().zip(1..).map(|(n, uid)| (uid, n.id)).collect())
    }

    /// The city for `network`, every street and junction as OpenStreetMap has it.
    pub fn from_network(network: &Network, name: &str) -> City {
        City::on(Layout::from_network(network, name))
    }
}

/// The street of the city made of `network` that each of its roads became: its uid and its length, in millimetres.
pub fn road_streets(network: &Network) -> BTreeMap<cityloom_streetsmodel::RoadId, (u32, i32)> {
    let layout = Layout::from_network(network, "");
    let LaidOut { roads, .. } = laid_out(network);
    roads.iter().enumerate().map(|(i, r)| (r.edge.id, (i as u32 + 1, layout.street_length_mm(i)))).collect()
}

impl Layout {
    /// The layout of a network: a node for each end or meeting of streets, a street for each road, with a zone for each
    /// of its zones. What of the network is left out is `laid_out`'s to say.
    pub fn from_network(network: &Network, name: &str) -> Layout {
        let LaidOut { meeting, nodes, roads } = laid_out(network);
        let index: BTreeMap<NodeId, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        let (min_x, max_y) = nodes.iter().fold((f64::MAX, f64::MIN), |(x, y), n| (x.min(n.position.x_m()), y.max(n.position.y_m())));
        let origin_m = (!nodes.is_empty()).then_some((min_x, max_y));
        let mm_of = |x_m: f64, y_m: f64| (((x_m - min_x) * 1000.0).round() as i32, ((max_y - y_m) * 1000.0).round() as i32);
        let node_mm = |id: NodeId| {
            let n = nodes[index[&id]];
            mm_of(n.position.x_m(), n.position.y_m())
        };
        let edges: Vec<EdgeDef> = roads
            .iter()
            .map(|r| {
                let class = class_of(r.road_type);
                let pieces = pieces(r.base_lanes());
                let side = if network.left_hand { Side::Left } else { Side::Right };
                let mut section = Street {
                    name: Some(r.name.clone()),
                    source: refs(&r.provenance),
                    speed: Speed::from_kmh(r.base_speed_kmh()),
                    pieces_sourced: true,
                    ..Street::imported(class, side, &pieces)
                };
                read_from(&mut section.segments, r, r.base_lanes(), &network.ways);
                let row_of = |pieces: &[Piece]| Street::imported(class, side, pieces).row_mm;
                let ways = r.provenance.refs.iter().filter_map(|of| network.ways.binary_search_by_key(&of.id(), |w| w.id).ok()).map(|i| &network.ways[i]);
                let mut legacy_rows_mm: Vec<i32> = lanes_before_buffers(r.base_lanes(), has_empty_buffer(ways))
                    .into_iter()
                    .flat_map(|lanes| [one_way_bike_lanes(&lanes), lanes])
                    .flat_map(|lanes| [row_of(&self::pieces(&lanes)), row_of(&legacy_pieces(&lanes))])
                    .collect();
                legacy_rows_mm.sort_unstable();
                legacy_rows_mm.dedup();
                legacy_rows_mm.retain(|&row| row != section.row_mm);
                EdgeDef {
                    a: index[&r.edge.from],
                    b: index[&r.edge.to],
                    class,
                    name: Some(r.name.clone()),
                    headings: headings(&r.points),
                    shape: shape_mm(&r.points, node_mm(r.edge.from), node_mm(r.edge.to), &mm_of),
                    legacy_rows_mm,
                    section,
                }
            })
            .collect();

        let nodes = nodes
            .iter()
            .map(|n| {
                let junction = n.junction && (MIN_ARMS..=MAX_ARMS).contains(&meeting[&n.id].len());
                NodeDef {
                    x_mm: ((n.position.x_m() - min_x) * 1000.0).round() as i32,
                    y_mm: ((max_y - n.position.y_m()) * 1000.0).round() as i32,
                    junction,
                    control: if junction { control_of(&n.control, &meeting[&n.id]) } else { 0 },
                    corner_mm: if junction { CORNER_MM } else { 0 },
                    source: refs(&n.provenance),
                }
            })
            .collect();
        let mut layout = Layout { name: name.to_string(), side: if network.left_hand { Side::Left } else { Side::Right }, nodes, edges, origin_m };
        // zones are measured along the street as laid out, from the end the layout anchors them on; a road cut at
        // both ends has none, and opens with its first zone only
        for (edge, road) in roads.iter().enumerate().filter(|(_, r)| r.zones.len() > 1) {
            if let Some(frame) = layout.zone_frame(edge) {
                open_zones(&mut layout.edges[edge].section, road, &network.ways, frame);
            }
        }
        for junction in &network.junctions {
            let (Control::Priority(free), Some(&node)) = (&junction.control, index.get(&junction.id)) else { continue };
            // the streets traffic arrives by, and whether each has a sign
            let stops: Vec<(usize, bool)> = layout
                .edges_at(node)
                .into_iter()
                .filter(|&e| roads[e].arrives_at(layout.edges[e].a == node))
                .map(|e| (e, !free.contains(&roads[e].edge.id)))
                .collect();
            if layout.nodes[node].junction && layout.side_streets_stop(node, &stops) {
                layout.nodes[node].control = PRIORITY;
            }
        }
        layout
    }
}

#[cfg(test)]
mod tests {
    use cityloom_streetsmodel::{
        BufferType, Control, Direction, Edge, Junction, Lane, LaneKind, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone,
    };

    use super::*;
    use crate::junction::model::CONTROLS;
    use crate::junction::model::{SIGNAL, UNCONTROLLED};
    use crate::shared::catalogue::{KINDS, StreetClass};
    use crate::shared::said::{Arg, Said};
    use crate::shared::testing::en;

    fn lane(kind: LaneKind, way: Direction, width_m: f64) -> Lane {
        Lane { tracks: Vec::new(), ways: Vec::new(), kind, direction: way, width_m, buffer_type: None, windows: vec![], shape: vec![] }
    }

    fn buffer(buffer_type: Option<BufferType>) -> Lane {
        Lane { buffer_type, ..lane(LaneKind::Buffer, Direction::Forward, 0.6) }
    }

    fn ids(lanes: &[Lane]) -> Vec<&'static str> {
        pieces(lanes).iter().map(|p| KINDS[p.kind].id).collect()
    }

    fn widths(lanes: &[Lane]) -> Vec<i32> {
        pieces(lanes).iter().map(|p| p.width_mm).collect()
    }

    fn curb() -> Lane {
        buffer(Some(BufferType::Curb))
    }

    trait WithWidth {
        fn with_width(self, width_m: f64) -> Lane;
    }

    impl WithWidth for Lane {
        fn with_width(self, width_m: f64) -> Lane {
            Lane { width_m, ..self }
        }
    }

    fn bike() -> Lane {
        lane(LaneKind::Bike, Direction::Forward, 1.8)
    }

    fn driving() -> Lane {
        lane(LaneKind::Driving, Direction::Forward, 3.3)
    }

    #[test]
    fn the_city_s_numbers_lead_back_to_the_network_s_ids_past_what_is_left_out() {
        let node = |id: u32, x_m| Junction {
            id: NodeId(id),
            provenance: Provenance::of_nodes([NodeRef::new(id.into())]),
            position: Point::new(x_m, 0.0),
            junction: false,
            control: Control::None,
        };
        let road = |id: u32, from: u32, to: u32, lanes: Vec<Lane>| Road {
            edge: Edge { id: RoadId(id), from: NodeId(from), to: NodeId(to) },
            provenance: Provenance::of_ways([WayRef::new(id.into())]),
            against: Vec::new(),
            name: format!("Street {id}"),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(lanes)],
            points: vec![Point::new(f64::from(from), 0.0), Point::new(f64::from(to), 0.0)],
        };
        let network = Network {
            // node 40 has no road
            junctions: vec![node(40, 0.0), node(70, 100.0), node(20, 200.0), node(90, 300.0)],
            roads: vec![
                road(9, 70, 70, vec![driving()]),
                road(8, 70, 20, Vec::new()),
                road(7, 20, 55, vec![driving()]),
                road(6, 20, 90, vec![driving()]),
                road(5, 70, 20, vec![driving()]),
            ],
            ..Network::default()
        };
        let (roads, nodes) = City::network_ids(&network);
        assert_eq!(roads, BTreeMap::from([(1, RoadId(6)), (2, RoadId(5))]));
        assert_eq!(nodes, BTreeMap::from([(1, NodeId(70)), (2, NodeId(20)), (3, NodeId(90))]));
        // and they are the city's own numbers
        let city = City::from_network(&network, "Testville");
        assert_eq!(city.street_key(1).as_deref(), Some("w6~n20~n90"));
        assert_eq!(city.street_key(2).as_deref(), Some("w5~n20~n70"));
        assert_eq!(city.street_key(3), None);
    }

    /// The edges of the piece `i` that carry a curb in the street the lanes make, each true for its right edge.
    fn curb_sides(lanes: &[Lane], i: usize) -> Vec<bool> {
        let street = Street::imported(StreetClass::Local, Side::Right, &pieces(lanes));
        let editor = crate::street::model::Editor::from_street(&street, &street, 0);
        crate::street::model::pieces::curb_edges(&editor.view().segments, i)
    }

    #[test]
    fn a_curb_buffer_between_a_bike_lane_and_the_road_is_the_bike_lanes_own_curb_on_that_side() {
        // the bike lane to the left of the curb, then to its right: its width grows by the curb's and the curb is on the road side
        let left = [bike(), curb(), driving()];
        assert_eq!(ids(&left), ["bike", "travel"]);
        assert_eq!(widths(&left), [2400, 3300]);
        assert_eq!(curb_sides(&left, 0), [true]);
        let right = [driving(), curb(), bike()];
        assert_eq!(ids(&right), ["travel", "bike"]);
        assert_eq!(widths(&right), [3300, 2400]);
        assert_eq!(curb_sides(&right, 1), [false]);
        // beside parking and a transit lane too: they are road pieces
        for road in [LaneKind::Parking, LaneKind::Bus] {
            let lanes = [bike(), curb(), lane(road, Direction::Forward, 2.4)];
            assert_eq!(ids(&lanes).len(), 2, "{road:?}");
            assert_eq!(widths(&lanes)[0], 2400, "{road:?}");
            assert_eq!(curb_sides(&lanes, 0), [true], "{road:?}");
        }
        // a curb on each side of the bike lane
        let both = [driving(), curb(), bike(), curb(), driving()];
        assert_eq!(ids(&both), ["travel", "bike", "travel"]);
        assert_eq!(widths(&both), [3300, 3000, 3300]);
        assert_eq!(curb_sides(&both, 1), [false, true]);
        // the bike lane keeps its direction and the curb is the catalogue's default one
        let p = pieces(&left);
        assert_eq!(p[0].direction, Some(0));
        let street = Street::imported(StreetClass::Local, Side::Right, &p);
        assert_eq!(street.segments[0].curb, Some(crate::shared::catalogue::DEFAULT_CURB));
    }

    #[test]
    fn a_curb_buffer_between_a_sidewalk_and_a_road_lane_is_the_sidewalks_own_curb() {
        let sidewalk = || lane(LaneKind::Sidewalk, Direction::Forward, 2.0);
        let left = [sidewalk(), curb(), driving()];
        assert_eq!(ids(&left), ["sidewalk", "travel"]);
        assert_eq!(widths(&left), [2600, 3300]);
        assert_eq!(curb_sides(&left, 0), [true]);
        let right = [driving(), curb(), sidewalk()];
        assert_eq!(ids(&right), ["travel", "sidewalk"]);
        assert_eq!(widths(&right), [3300, 2600]);
        assert_eq!(curb_sides(&right, 1), [false]);
        let parked = [sidewalk(), curb(), lane(LaneKind::Parking, Direction::Forward, 2.4)];
        assert_eq!(ids(&parked), ["sidewalk", "parking"]);
        assert_eq!(widths(&parked), [2600, 2400]);
        // the sidewalk's own maximum holds
        let wide = [lane(LaneKind::Sidewalk, Direction::Forward, 7.8), curb(), driving()];
        assert_eq!(widths(&wide), [8000, 400, 3300]);
    }

    #[test]
    fn what_a_curb_adds_past_the_maximum_of_the_piece_it_joins_stays_as_a_buffer_so_no_width_is_lost() {
        let wide_bike = [lane(LaneKind::Bike, Direction::Forward, 2.8), Lane { width_m: 0.5, ..curb() }, driving()];
        assert_eq!(ids(&wide_bike), ["bike", "buffer", "travel"]);
        assert_eq!(widths(&wide_bike), [3000, 300, 3300]);
        let street = Street::imported(StreetClass::Local, Side::Right, &pieces(&wide_bike));
        assert_eq!(street.row_mm, 6600, "the street is as wide as its lanes");
        // a curb on each side of a lane with room for part of one: the lanes' widths are all kept
        let both = [driving(), curb(), lane(LaneKind::Bike, Direction::Forward, 2.5), curb(), driving()];
        let w = widths(&both);
        assert_eq!(w.iter().sum::<i32>(), 3300 + 600 + 2500 + 600 + 3300);
        assert!(w.contains(&3000), "the lane is at its maximum: {w:?}");
    }

    #[test]
    fn a_remainder_under_the_buffers_minimum_goes_to_the_road_lane_beside_the_curb_and_the_street_keeps_its_width() {
        // 2.95 m of bike lane and a 0.1 m curb: 50 mm too much for the lane, too little for a buffer
        let lanes = [lane(LaneKind::Bike, Direction::Forward, 2.95), curb().with_width(0.1), driving()];
        assert_eq!(ids(&lanes), ["bike", "travel"]);
        assert_eq!(widths(&lanes), [3000, 3350]);
        let street = Street::imported(StreetClass::Local, Side::Right, &pieces(&lanes));
        assert_eq!(street.row_mm, 6350, "exactly the lanes' width");
        // the other order: the road lane is before the curb
        let lanes = [driving(), curb().with_width(0.1), lane(LaneKind::Bike, Direction::Forward, 2.95)];
        assert_eq!(widths(&lanes), [3350, 3000]);
        // 150 mm and more stays a buffer
        let lanes = [lane(LaneKind::Bike, Direction::Forward, 2.95), curb().with_width(0.2), driving()];
        assert_eq!(widths(&lanes), [3000, 150, 3300]);
    }

    #[test]
    fn a_street_and_a_junction_carry_the_osm_ways_and_nodes_they_were_made_from_with_their_versions() {
        use crate::shared::provenance::OsmRef;
        let mut net = crossing();
        net.roads[1].provenance = Provenance::of_ways([WayRef::with_version(200, 12)]);
        net.junctions[0].provenance = Provenance::of_nodes([NodeRef::with_version(10, 4)]);
        let city = City::from_network(&net, "Testville");
        let v = city.view(0);
        let street = |i: usize| city.street_editor(v.edges[i].uid, 0).unwrap().view();
        assert_eq!(street(1).source, [OsmRef { id: 200, version: Some(12) }]);
        assert_eq!(street(0).source, [OsmRef { id: 100, version: None }], "a way with no version is still named");
        let junction = v.nodes.iter().find(|n| n.junction).unwrap().uid;
        let editor = city.junction_editor(junction, 0).unwrap();
        assert_eq!(editor.view().source, [OsmRef { id: 10, version: Some(4) }]);
        assert_eq!(editor.snapshot().source, [OsmRef { id: 10, version: Some(4) }]);
    }

    /// Two streets crossing at a signalled junction, with a dead end on each arm.
    fn crossing() -> Network {
        let node = |id: u32, x_m, y_m, junction, control| Junction {
            id: NodeId(id),
            provenance: Provenance::of_nodes([NodeRef::new(id as i64 * 10)]),
            position: Point::new(x_m, y_m),
            junction,
            control,
        };
        let road = |id: u32, name: &str, to: u32, points| Road {
            edge: Edge { id: RoadId(id), from: NodeId(1), to: NodeId(to) },
            provenance: Provenance::of_ways([WayRef::new(id as i64 * 100)]),
            against: Vec::new(),
            name: name.to_string(),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(vec![
                lane(LaneKind::Sidewalk, Direction::Forward, 2.0),
                lane(LaneKind::Driving, Direction::Backward, 3.0),
                lane(LaneKind::Driving, Direction::Forward, 3.0),
                lane(LaneKind::Sidewalk, Direction::Forward, 2.0),
            ])],
            points,
        };
        Network {
            ways: Vec::new(),
            left_hand: false,
            corridors: vec![],
            junctions: vec![
                node(1, 0.0, 0.0, true, Control::Signals),
                node(2, 0.0, 200.0, false, Control::None),
                node(3, 200.0, 0.0, false, Control::None),
                node(4, 0.0, -200.0, false, Control::None),
                node(5, -200.0, 0.0, false, Control::None),
            ],
            roads: vec![
                road(1, "Side Road", 2, vec![Point::new(0.0, 0.0), Point::new(0.0, 200.0)]),
                road(2, "Main Street", 3, vec![Point::new(0.0, 0.0), Point::new(200.0, 0.0)]),
                road(3, "Side Road", 4, vec![Point::new(0.0, 0.0), Point::new(0.0, -200.0)]),
                road(4, "Main Street", 5, vec![Point::new(0.0, 0.0), Point::new(-200.0, 0.0)]),
            ],
        }
    }

    #[test]
    fn a_street_takes_the_speed_of_its_road() {
        use crate::street::model::Speed;
        for (road_speed, speed, kmh) in [(Some(40), Speed::Kmh(40), Some(40)), (None, Speed::NotSet, None)] {
            let mut network = crossing();
            network.roads[0].zones[0].speed_kmh = road_speed;
            let layout = Layout::from_network(&network, "x");
            let street = &layout.edges.iter().find(|e| e.section.source == refs(&network.roads[0].provenance)).unwrap().section;
            assert_eq!((street.speed, street.speed_kmh()), (speed, kmh));
        }
    }

    #[test]
    fn a_crossing_becomes_a_junction_with_a_street_on_each_arm() {
        let city = City::from_network(&crossing(), "Testville");
        let v = city.view(0);
        assert_eq!(v.name, "Testville");
        assert_eq!((v.nodes.len(), v.edges.len()), (5, 4));
        let junctions: Vec<_> = v.nodes.iter().filter(|n| n.junction).collect();
        assert_eq!(junctions.len(), 1);
        assert_eq!((junctions[0].arms, junctions[0].control), (4, Some(CONTROLS[SIGNAL].key)));
        assert!(city.junction_editor(junctions[0].uid, 0).is_some());
    }

    /// The control of the one junction of `net`, its streets going free those at `free` in it.
    fn control_with_free(mut net: Network, free: &[usize]) -> &'static str {
        net.junctions[0].control = Control::Priority(free.iter().map(|&i| net.roads[i].edge.id).collect());
        control_in(&net)
    }

    fn control_in(net: &Network) -> &'static str {
        City::from_network(net, "Testville").view(0).nodes.iter().find(|n| n.junction).expect("a junction").control.expect("a control")
    }

    /// The road at `at` with traffic only away from the junction, which is its `from` end.
    fn only_leaving(mut net: Network, at: usize) -> Network {
        for lane in net.roads[at].base_lanes_mut().iter_mut().filter(|l| l.kind == LaneKind::Driving) {
            lane.direction = Direction::Forward;
        }
        net
    }

    // the roads of `crossing`: 0 north and 2 south are Side Road, 1 east and 3 west Main Street
    const PRIORITY_KEY: &str = CONTROLS[PRIORITY].key;
    const ALL_WAY_KEY: &str = CONTROLS[ALL_WAY_STOP].key;

    #[test]
    fn side_streets_stop_where_the_main_street_is_the_straight_one_the_editor_frees() {
        let free = junction_pair(&crossing());
        assert_eq!(control_with_free(crossing(), &free), PRIORITY_KEY);
        let other: Vec<usize> = (0..4).filter(|i| !free.contains(i)).collect();
        assert_eq!(control_with_free(crossing(), &other), ALL_WAY_KEY, "the editor would stop the main street and free the side one");
    }

    /// The two roads of a crossing that the editor frees where side streets stop, as it draws them.
    fn junction_pair(net: &Network) -> Vec<usize> {
        let mut net = net.clone();
        net.junctions[0].control = Control::None;
        let city = City::from_network(&net, "Testville");
        let uid = city.view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let junction = city.junction_editor(uid, 0).unwrap();
        let free: Vec<u32> = junction.view().arms.iter().filter(|a| a.role == "free").map(|a| a.uid).collect();
        let mut roads: Vec<usize> = junction.snapshot().arms.iter().filter(|a| free.contains(&a.uid)).map(|a| a.edge as usize - 1).collect();
        roads.sort_unstable();
        roads
    }

    #[test]
    fn a_main_street_that_turns_is_still_an_all_way_stop() {
        assert_eq!(control_with_free(crossing(), &[0, 1]), ALL_WAY_KEY);
    }

    #[test]
    fn one_street_going_free_is_still_an_all_way_stop() {
        let t = || star(&[(200.0, 0.0), (-200.0, 0.0), (0.0, -200.0)]);
        assert_eq!(control_with_free(t(), &[0]), ALL_WAY_KEY);
        assert_eq!(control_with_free(t(), &[0, 1]), PRIORITY_KEY);
    }

    #[test]
    fn a_street_that_only_leaves_is_not_asked_for_a_sign() {
        let t = || star(&[(200.0, 0.0), (-200.0, 0.0), (0.0, -200.0)]);
        // the side street, where the editor puts a stop, has nobody to stop; going free by name changes nothing
        assert_eq!(control_with_free(only_leaving(crossing_wide_main(), 0), &[0, 1, 3]), PRIORITY_KEY);
        // the main street past the junction is one way out, and the editor frees it whether it is named or not
        assert_eq!(control_with_free(only_leaving(t(), 0), &[1]), PRIORITY_KEY);
        assert_eq!(control_with_free(only_leaving(t(), 0), &[0, 1]), PRIORITY_KEY);
    }

    /// `crossing` with Main Street wider, so that the editor frees it.
    fn crossing_wide_main() -> Network {
        let mut net = crossing();
        for i in [1, 3] {
            net.roads[i].base_lanes_mut()[1].width_m = 4.0;
        }
        assert_eq!(junction_pair(&net), [1, 3]);
        net
    }

    #[test]
    fn a_free_street_missing_from_the_place_does_not_stop_another() {
        assert_eq!(control_with_free(crossing(), &[]), ALL_WAY_KEY);
    }

    #[test]
    fn a_sign_on_every_street_is_an_all_way_stop() {
        let mut net = crossing();
        net.junctions[0].control = Control::Signs;
        assert_eq!(control_in(&net), ALL_WAY_KEY);
    }

    #[test]
    fn a_meeting_of_more_streets_than_a_junction_has_takes_no_control_from_its_signs() {
        let ends: Vec<(f64, f64)> = (0..=MAX_ARMS).map(|i| (i as f64 * 0.9).sin_cos()).map(|(s, c)| (200.0 * s, 200.0 * c)).collect();
        let mut net = star(&ends);
        net.junctions[0].control = Control::Priority(vec![net.roads[0].edge.id, net.roads[3].edge.id]);
        let layout = Layout::from_network(&net, "Many");
        assert!(layout.nodes.iter().all(|n| !n.junction && n.control == 0));
    }

    #[test]
    fn motorways_with_no_sign_have_no_control() {
        let mut net = star(&[(200.0, 0.0), (-200.0, 0.0), (-150.0, -100.0)]);
        net.junctions[0].control = Control::None;
        assert_eq!(control_in(&net), PRIORITY_KEY);
        net.roads.iter_mut().for_each(|r| r.road_type = RoadType::Motorway);
        assert_eq!(control_in(&net), CONTROLS[UNCONTROLLED].key);
        net.roads[2].road_type = RoadType::Local;
        assert_eq!(control_in(&net), PRIORITY_KEY);
    }

    #[test]
    fn places_lie_where_the_data_puts_them_with_north_at_the_top() {
        let v = City::from_network(&crossing(), "Testville").view(0);
        let at = |osm_id: i64| v.nodes.iter().find(|n| n.uid as i64 == osm_id).unwrap();
        let (middle, north, east, south, west) = (at(1), at(2), at(3), at(4), at(5));
        assert!(north.y_mm < middle.y_mm && middle.y_mm < south.y_mm);
        assert!(west.x_mm < middle.x_mm && middle.x_mm < east.x_mm);
        assert_eq!(east.x_mm - middle.x_mm, 200_000);
        assert_eq!(v.bounds_mm, [0, 0, 400_000, 400_000]);
    }

    #[test]
    fn a_network_without_roads_is_a_city_of_no_places_whose_bounds_are_a_point() {
        let v = City::from_network(&Network::default(), "Nowhere").view(0);
        assert_eq!((v.name.as_str(), v.places, v.nodes.len(), v.edges.len()), ("Nowhere", 0, 0, 0));
        assert_eq!(v.bounds_mm, [0; 4], "not the empty fold's sentinels, which make an inside-out box");
        assert_eq!(v.origin_m, None);
    }

    #[test]
    fn a_street_has_the_lanes_and_name_of_its_road() {
        let city = City::from_network(&crossing(), "Testville");
        let v = city.view(0);
        let main = v.edges.iter().find(|e| en(&e.called) == "Main Street").expect("named for the road");
        assert_eq!(main.row_mm, 2000 + 3000 + 3000 + 2000);
        assert!(city.street_editor(main.uid, 0).is_some());
        let junction = en(&v.nodes.iter().find(|n| n.junction).unwrap().name);
        assert!(junction.contains("Main Street") && junction.contains("Side Road"), "{junction}");
        let ends: Vec<String> = v.nodes.iter().filter(|n| !n.junction).map(|n| en(&n.name)).collect();
        assert!(ends.iter().all(|n| n.starts_with("End of ")), "{ends:?}");
    }

    /// A node at the origin with a road to each of the given points, all of them junction-like in the data.
    fn star(ends: &[(f64, f64)]) -> Network {
        let mut net = crossing();
        net.junctions.truncate(1);
        net.roads.clear();
        for (i, &(x, y)) in ends.iter().enumerate() {
            let id = i as u32 + 2;
            net.junctions.push(Junction {
                id: NodeId(id),
                provenance: Provenance::of_nodes([NodeRef::new(id as i64)]),
                position: Point::new(x, y),
                junction: false,
                control: Control::None,
            });
            let mut road = crossing().roads[0].clone();
            road.edge.id = RoadId(id);
            road.edge.to = NodeId(id);
            road.points = vec![Point::new(0.0, 0.0), Point::new(x, y)];
            net.roads.push(road);
        }
        net
    }

    #[test]
    fn arms_that_leave_almost_together_are_drawn_apart() {
        // two roads 10 degrees apart, and two more to make a crossing
        let net = star(&[(0.0, 200.0), (35.0, 197.0), (200.0, 0.0), (0.0, -200.0)]);
        let city = City::from_network(&net, "Fork");
        let v = city.view(0);
        let junction = v.nodes.iter().find(|n| n.junction).expect("still a junction");
        assert_eq!(junction.arms, 4);
        assert!(city.junction_editor(junction.uid, 0).is_some());
    }

    #[test]
    fn a_meeting_that_cannot_be_drawn_as_a_junction_is_not_offered_as_one() {
        // three roads all heading north: no junction editor can draw that
        let net = star(&[(-50.0, 200.0), (0.0, 200.0), (50.0, 200.0)]);
        let city = City::from_network(&net, "Fan");
        let v = city.view(0);
        assert_eq!(v.edges.len(), 3);
        assert!(v.nodes.iter().all(|n| !n.junction));
        assert!(v.nodes.iter().all(|n| n.ok), "nothing to fail where there is no junction");
    }

    #[test]
    fn a_places_title_follows_the_names_of_the_streets_that_meet_there() {
        let mut layout = Layout::from_network(&crossing(), "Testville");
        let junction = layout.nodes.iter().position(|n| n.junction).unwrap();
        assert_eq!(en(&layout.node_name(junction)), "Side Road and Main Street");
        assert_eq!(en(&layout.end_name(junction)), "Side Road and Main Street");
        let gate = layout.nodes.iter().position(|n| !n.junction).unwrap();
        let street = layout.edges[layout.edges_at(gate)[0]].name.clone().unwrap();
        assert_eq!(en(&layout.node_name(gate)), format!("End of {street}"));
        assert_eq!(en(&layout.end_name(gate)), format!("the end of {street}"));
        // the title is not kept: renaming a street changes it
        for e in &mut layout.edges {
            if e.name.as_deref() == Some("Side Road") {
                e.name = Some("Renamed Road".into());
            }
        }
        assert_eq!(en(&layout.node_name(junction)), "Renamed Road and Main Street");
    }

    #[test]
    fn a_meeting_that_cannot_be_drawn_is_titled_as_a_connection_on_its_street() {
        let net = star(&[(-50.0, 200.0), (0.0, 200.0), (50.0, 200.0)]);
        let v = City::from_network(&net, "Fan").view(0);
        let meeting = v.nodes.iter().find(|n| n.uid == 1).unwrap();
        assert!(!meeting.junction);
        assert_eq!(en(&meeting.name), "Connection on Side Road");
    }

    #[test]
    fn a_road_with_no_lanes_is_not_a_street() {
        let mut net = crossing();
        net.roads[0].base_lanes_mut().clear();
        let v = City::from_network(&net, "Bare").view(0);
        assert_eq!(v.edges.len(), 3, "the lane-less road is left out");
    }

    #[test]
    fn a_motorway_is_a_freeway_and_a_residential_street_is_not() {
        let mut net = crossing();
        net.roads[1].road_type = RoadType::Motorway;
        let v = City::from_network(&net, "Fast").view(0);
        assert_eq!(v.edges.iter().filter(|e| e.freeway).count(), 1);
    }

    fn bare_street() -> Network {
        let mut net = star(&[(100.0, 0.0)]);
        *net.roads[0].base_lanes_mut() = vec![lane(LaneKind::Driving, Direction::Backward, 3.0), lane(LaneKind::Driving, Direction::Forward, 3.0)];
        net
    }

    #[test]
    fn what_a_real_street_already_lacks_is_not_flagged_until_a_change_makes_it_worse() {
        let mut city = City::from_network(&bare_street(), "Bare");
        let v = city.view(0);
        // two driving lanes and nothing else: no sidewalks, no room for emergency vehicles
        let editor = city.street_editor(v.edges[0].uid, 0).unwrap();
        assert!(editor.view().checks.iter().any(|c| !c.ok), "the street does fall short of the rules");
        assert!(v.edges[0].ok && v.edges[0].failing.is_empty() && v.failing == 0, "but it is as it is, not a problem to fix");
        // making it wider than its room is a new failure, and is flagged, alone
        let mut e = editor;
        let uid = e.view().segments[0].uid;
        e.nudge_width(uid, 100);
        assert!(city.keep_street(v.edges[0].uid, e.snapshot()));
        let v = city.view(0);
        assert_eq!(v.edges[0].failing.iter().map(en).collect::<Vec<_>>(), ["Fits the street width"]);
        assert_eq!(v.failing, 1);
    }

    #[test]
    fn the_editors_call_a_street_by_its_own_name_and_not_by_its_kind() {
        let city = City::from_network(&crossing(), "Testville");
        let v = city.view(0);
        let main = v.edges.iter().find(|e| en(&e.called) == "Main Street").unwrap();
        assert_eq!(main.called, Said::new("city-name").with("name", Arg::Text("Main Street".into())));
        assert_eq!(city.street_editor(main.uid, 0).unwrap().view().name, Street::imported(StreetClass::Local, Side::Right, &[]).named("Main Street").title());
        let junction = v.nodes.iter().find(|n| n.junction).unwrap();
        let arms: Vec<String> = city.junction_editor(junction.uid, 0).unwrap().view().arms.iter().map(|a| en(&a.street)).collect();
        assert_eq!(arms.iter().filter(|n| *n == "Main Street").count(), 2);
        assert_eq!(arms.iter().filter(|n| *n == "Side Road").count(), 2);
        // and a name survives being kept and opened again
        assert_eq!(Street::imported(StreetClass::Local, Side::Right, &[]).named("X").name.as_deref(), Some("X"));
    }

    #[test]
    fn a_junction_is_numbered_by_its_place_among_the_junctions_and_a_gate_has_no_number() {
        let v = City::from_network(&crossing(), "Testville").view(0);
        let numbers: Vec<u32> = v.nodes.iter().map(|n| n.number).collect();
        assert_eq!(numbers, vec![1, 0, 0, 0, 0]);
        let sample = City::new().view(0);
        let mut j: Vec<u32> = sample.nodes.iter().filter(|n| n.junction).map(|n| n.number).collect();
        j.sort_unstable();
        assert_eq!(j, (1..=9).collect::<Vec<u32>>());
    }

    /// A T whose three streets all curve away to the north, so that the straight line from the junction to the
    /// far end of each lies in one half of the plane, though they leave the junction west, east and south.
    fn curving_t() -> Network {
        let mut net = star(&[(-100.0, 100.0), (100.0, 100.0), (60.0, 50.0)]);
        net.roads[0].points = vec![Point::new(0.0, 0.0), Point::new(-30.0, 0.0), Point::new(-100.0, 100.0)];
        net.roads[1].points = vec![Point::new(0.0, 0.0), Point::new(30.0, 0.0), Point::new(100.0, 100.0)];
        net.roads[2].points = vec![Point::new(0.0, 0.0), Point::new(0.0, -30.0), Point::new(60.0, -30.0), Point::new(60.0, 50.0)];
        net
    }

    #[test]
    fn each_road_is_found_as_the_street_made_of_it_with_its_length() {
        let mut net = crossing();
        // a road that is left out makes the ones after it move up
        net.roads[1].zones = vec![Zone::whole(vec![])];
        let found = road_streets(&net);
        let read = City::from_network(&net, "Crossing").network_read(0);
        assert_eq!(found.keys().map(|r| r.0).collect::<Vec<_>>(), [1, 3, 4]);
        assert_eq!(found.values().copied().collect::<Vec<_>>(), read.streets.iter().map(|s| (s.uid, s.length_mm)).collect::<Vec<_>>());
    }

    #[test]
    fn a_junction_leaves_the_way_its_roads_do_and_not_the_way_their_far_ends_lie() {
        let city = City::from_network(&curving_t(), "Curves");
        let v = city.view(0);
        let junction = v.nodes.iter().find(|n| n.junction).expect("a T, though the far ends all lie to the north");
        let arms = city.junction_editor(junction.uid, 0).unwrap().view().arms;
        let mut bearings: Vec<i32> = arms.iter().map(|a| a.bearing).collect();
        bearings.sort_unstable();
        assert_eq!(bearings, vec![90, 180, 270]);
    }

    #[test]
    fn a_street_keeps_its_roads_shape_with_its_ends_on_its_nodes() {
        let v = City::from_network(&curving_t(), "Curves").view(0);
        let node = |uid: u32| v.nodes.iter().find(|n| n.uid == uid).unwrap();
        let mut lens: Vec<usize> = v.edges.iter().map(|e| e.shape_mm.len()).collect();
        lens.sort_unstable();
        assert_eq!(lens, vec![3, 3, 4], "a point for each point the road has");
        for e in &v.edges {
            assert_eq!(e.shape_mm[0], [node(e.a).x_mm, node(e.a).y_mm], "starts on node a");
            assert_eq!(*e.shape_mm.last().unwrap(), [node(e.b).x_mm, node(e.b).y_mm], "ends on node b");
        }
    }

    #[test]
    fn a_curved_street_is_longer_than_the_line_between_its_ends() {
        let v = City::from_network(&curving_t(), "Curves").view(0);
        let e = &v.edges[0]; // (0,0) -> (-30,0) -> (-100,100): 30 m, then about 122.07 m
        let (a, b) = (e.shape_mm[0], e.shape_mm[2]);
        let chord = ((a[0] - b[0]) as f64).hypot((a[1] - b[1]) as f64);
        assert!((e.length_mm - 152_066).abs() <= 2, "{}", e.length_mm);
        assert!(e.length_mm as f64 > chord + 5_000.0);
    }

    #[test]
    fn a_road_with_no_centreline_or_one_point_is_the_straight_line_between_its_nodes() {
        for points in [vec![], vec![Point::new(0.0, 0.0)]] {
            let mut net = curving_t();
            net.roads[0].points = points;
            let v = City::from_network(&net, "Bare").view(0);
            let e = &v.edges[0];
            assert_eq!(e.shape_mm.len(), 2);
            let node = |uid: u32| v.nodes.iter().find(|n| n.uid == uid).unwrap();
            assert_eq!(e.shape_mm[0], [node(e.a).x_mm, node(e.a).y_mm]);
            assert_eq!(e.shape_mm[1], [node(e.b).x_mm, node(e.b).y_mm]);
        }
    }

    fn two_lanes() -> Vec<Lane> {
        vec![lane(LaneKind::Driving, Direction::Backward, 3.0), lane(LaneKind::Driving, Direction::Forward, 3.0)]
    }

    fn four_lanes() -> Vec<Lane> {
        let mut lanes = two_lanes();
        lanes.insert(0, lane(LaneKind::Driving, Direction::Backward, 3.0));
        lanes.push(lane(LaneKind::Driving, Direction::Forward, 3.0));
        lanes
    }

    /// A 200 m road east from one OSM node to another: two lanes at 30 km/h, then four at 40 from `second_m`.
    fn zoned_road(second_m: f64) -> Network {
        let mut net = star(&[(200.0, 0.0)]);
        net.roads[0].zones = vec![
            Zone { speed_kmh: Some(30), ..Zone::whole(two_lanes()) },
            Zone { from: cityloom_streetsmodel::Coordinate::new(second_m), speed_kmh: Some(40), lanes: four_lanes() },
        ];
        net
    }

    /// The pieces of a section, without their uids.
    fn kinds_and_widths(section: &[crate::street::model::Segment]) -> Vec<(usize, i32, Option<usize>)> {
        section.iter().map(|s| (s.kind, s.width_mm, s.direction)).collect()
    }

    /// The pieces the editor makes of `lanes`, without their uids.
    fn imported(lanes: &[Lane]) -> Vec<(usize, i32, Option<usize>)> {
        kinds_and_widths(&Street::imported(StreetClass::Local, Side::Right, &pieces(lanes)).segments)
    }

    #[test]
    fn a_road_of_two_zones_opens_as_one_street_of_two_zones() {
        use crate::street::model::ZoneEnd;
        let layout = Layout::from_network(&zoned_road(80.0), "x");
        let street = &layout.edges[0].section;
        let length_mm = street.length_mm.expect("measured");
        assert_eq!(street.from_end, ZoneEnd::First);
        assert_eq!(street.zones.len(), 2);
        let expected = (80_000.0 * length_mm as f64 / 200_000.0).round() as i32;
        assert!((street.zones[1].from_mm - expected).abs() <= 1, "{} against {expected}", street.zones[1].from_mm);
        assert_eq!(kinds_and_widths(&street.segments), imported(&two_lanes()), "the base is the first piece's");
        assert_eq!(street.zones[0].segments, None, "the first zone is the base");
        assert_eq!(kinds_and_widths(street.zones[1].segments.as_deref().expect("its own section")), imported(&four_lanes()));
        assert_eq!((street.speed, street.zones[0].speed, street.zones[1].speed), (Speed::Kmh(30), Speed::Undecided, Speed::Kmh(40)));
        assert!(street.zones.iter().all(|z| z.name.is_none()));
        assert!(street.is_sound(), "every uid is one the street has issued: {street:?}");
        let own = street.zones[1].segments.as_deref().unwrap();
        assert!(own.iter().all(|s| street.segments.iter().all(|b| b.uid != s.uid)), "fresh uids");
    }

    /// A bike lane right of two driving lanes: with a curb between (a track) or painted; a curb and a sidewalk beyond.
    fn beside_a_bike_lane(track: bool) -> Vec<Lane> {
        let sidewalk = || lane(LaneKind::Sidewalk, Direction::Forward, 1.5);
        let between = if track { vec![curb()] } else { vec![] };
        [vec![sidewalk(), curb()], two_lanes(), between, vec![bike(), curb(), sidewalk()]].concat()
    }

    /// The curb of each piece of a section that is a bike lane, then of each that is a sidewalk.
    fn curbs(section: &[Segment]) -> (Vec<Option<usize>>, Vec<Option<usize>>) {
        let of = |id: &str| section.iter().filter(|s| KINDS[s.kind].id == id).map(|s| s.curb).collect();
        (of("bike"), of("sidewalk"))
    }

    #[test]
    fn a_painted_bike_lane_is_imported_without_a_curb_and_a_track_with_one() {
        use crate::shared::catalogue::DEFAULT_CURB;
        for (track, curb) in [(false, None), (true, Some(DEFAULT_CURB))] {
            let mut net = zoned_road(80.0);
            net.roads[0].zones.truncate(1);
            net.roads[0].zones[0].lanes = beside_a_bike_lane(track);
            let street = Layout::from_network(&net, "x").edges[0].section.clone();
            assert_eq!(curbs(&street.segments), (vec![curb], vec![Some(DEFAULT_CURB); 2]), "track: {track}");
            let row_mm = Street::imported(StreetClass::Local, Side::Right, &pieces(&beside_a_bike_lane(track))).row_mm;
            assert_eq!(street.row_mm, row_mm, "a curb is inside its piece: no width changes");
            assert!(street.segments.iter().all(|s| s.source.is_some()));
        }
    }

    #[test]
    fn each_zone_says_whether_its_bike_lane_has_a_curb() {
        use crate::shared::catalogue::DEFAULT_CURB;
        let mut net = zoned_road(80.0);
        net.roads[0].zones[0].lanes = beside_a_bike_lane(true);
        net.roads[0].zones[1].lanes = beside_a_bike_lane(false);
        let street = &Layout::from_network(&net, "x").edges[0].section;
        assert_eq!(curbs(&street.segments).0, [Some(DEFAULT_CURB)]);
        assert_eq!(curbs(street.zones[1].segments.as_deref().expect("its own section")).0, [None]);
    }

    #[test]
    fn a_bike_lane_a_person_adds_still_has_a_curb() {
        let mut net = zoned_road(80.0);
        net.roads[0].zones.truncate(1);
        let street = Layout::from_network(&net, "x").edges[0].section.clone();
        let mut editor = crate::street::model::Editor::from_street(&street, &street, 0);
        editor.add(crate::shared::catalogue::kind_index("bike").unwrap(), 2);
        assert_eq!(curbs(&editor.snapshot().segments).0, [Some(crate::shared::catalogue::DEFAULT_CURB)]);
    }

    #[test]
    fn a_road_of_one_zone_opens_as_before() {
        let mut net = zoned_road(80.0);
        net.roads[0].zones.truncate(1);
        let street = &Layout::from_network(&net, "x").edges[0].section;
        assert!(street.zones.is_empty());
        assert_eq!(street.length_mm, None);
        assert_eq!(street.next_uid, 3, "no uid spent on zones");
    }

    #[test]
    fn a_zoned_road_whose_first_end_is_cut_is_measured_from_its_last_end() {
        use crate::street::model::ZoneEnd;
        let mut net = zoned_road(80.0);
        net.junctions[0].provenance = Provenance::default();
        let street = &Layout::from_network(&net, "x").edges[0].section;
        let length_mm = street.length_mm.expect("measured");
        assert_eq!(street.from_end, ZoneEnd::Last);
        assert_eq!(street.zones.len(), 2);
        assert_eq!(kinds_and_widths(street.zones[0].segments.as_deref().expect("the road's last piece")), imported(&four_lanes()));
        assert_eq!(street.zones[0].speed, Speed::Kmh(40));
        assert_eq!((street.zones[1].segments.as_ref(), street.zones[1].speed), (None, Speed::Undecided), "the base: the road's first piece");
        let expected = (120_000.0 * length_mm as f64 / 200_000.0).round() as i32;
        assert!((street.zones[1].from_mm - expected).abs() <= 1, "{} against {expected}", street.zones[1].from_mm);
        assert!(street.is_sound());
    }

    #[test]
    fn a_road_cut_at_both_ends_opens_with_its_first_zone() {
        let mut net = zoned_road(80.0);
        net.junctions[0].provenance = Provenance::default();
        net.junctions[1].provenance = Provenance::default();
        let street = &Layout::from_network(&net, "x").edges[0].section;
        assert!(street.zones.is_empty());
        assert_eq!(kinds_and_widths(&street.segments), imported(&two_lanes()));
    }

    #[test]
    fn a_zone_shorter_than_the_editor_minimum_is_kept() {
        let street = &Layout::from_network(&zoned_road(197.0), "x").edges[0].section;
        assert_eq!(street.zones.len(), 2);
        assert!(street.is_sound());
    }

    #[test]
    fn zones_that_would_make_an_unsound_street_leave_it_with_its_first_zone() {
        // a later piece with no lanes: an empty section
        let mut lane_less = zoned_road(80.0);
        lane_less.roads[0].zones[1].lanes.clear();
        // two starts under a millimetre apart: the same start once rounded
        let mut crowded = zoned_road(80.0);
        crowded.roads[0].zones.push(Zone { from: cityloom_streetsmodel::Coordinate::new(80.0002), speed_kmh: Some(50), lanes: two_lanes() });
        for net in [lane_less, crowded] {
            let street = &Layout::from_network(&net, "x").edges[0].section;
            assert!(street.zones.is_empty(), "{:?}", street.zones);
            assert_eq!((street.length_mm, street.next_uid), (None, 3), "as a road of one zone opens");
            assert_eq!(kinds_and_widths(&street.segments), imported(&two_lanes()));
            assert!(street.is_sound());
        }
    }

    #[test]
    fn an_unchanged_zoned_street_is_not_saved() {
        use crate::city::store::CityStore;
        use crate::shared::area::Area;
        use crate::shared::ports::test_ports;
        let (ports, ..) = test_ports();
        let store = CityStore::for_area(ports.storage, Area::new("Testville", 1.0, 2.0));
        assert!(store.keep_network(&zoned_road(80.0)));
        let city = store.open();
        let v = city.view(0);
        assert_eq!((v.edges[0].zones, v.edited), (2, 0));
        let editor = city.street_editor(v.edges[0].uid, 0).unwrap();
        assert_eq!(editor.snapshot().zones.len(), 2, "the editor opens the zones as imported");
        assert!(editor.structure_blocked().is_none(), "and may rearrange them");
    }

    #[test]
    fn the_layout_remembers_where_its_origin_lies_in_the_network() {
        assert_eq!(City::from_network(&curving_t(), "Curves").view(0).origin_m, Some([-100.0, 100.0]));
        let sample = City::new().view(0);
        assert_eq!(sample.origin_m, None);
        assert!(sample.edges.iter().all(|e| e.shape_mm.len() == 2), "the sample's streets are straight");
    }

    /// A road with two OSM ways, positions 0 and 1 of its provenance (ids 100 and 200), whose zones are `zones`.
    fn two_way_road(zones: Vec<Zone>) -> Network {
        let mut net = star(&[(200.0, 0.0)]);
        net.roads[0].provenance = Provenance::of_ways([WayRef::new(100), WayRef::with_version(200, 7)]);
        net.roads[0].zones = zones;
        net
    }

    fn on_ways(ways: &[u32], lane: Lane) -> Lane {
        Lane { ways: ways.to_vec(), ..lane }
    }

    fn section_of(net: &Network) -> Street {
        Layout::from_network(net, "x").edges[0].section.clone()
    }

    #[test]
    fn an_imported_bike_lane_behind_a_painted_buffer_has_its_curb_on_the_road_s_side_when_a_tag_says_it_is_separated() {
        let edges = |separation: &str| {
            let lanes = vec![
                on_ways(&[0], lane(LaneKind::Driving, Direction::Forward, 3.3)),
                on_ways(&[0], Lane { width_m: 1.0, ..buffer(Some(BufferType::Stripes)) }),
                on_ways(&[0], lane(LaneKind::Bike, Direction::Forward, 1.8)),
                on_ways(&[0], lane(LaneKind::Sidewalk, Direction::Forward, 2.0)),
            ];
            let mut net = two_way_road(vec![Zone::whole(lanes)]);
            let tags = [("cycleway:right:separation".to_string(), separation.to_string())].into();
            net.ways = vec![cityloom_streetsmodel::SourceWay { id: 100, version: None, tags }];
            let street = section_of(&net);
            let editor = crate::street::model::Editor::from_street(&street, &street, 0);
            let v = editor.view();
            assert_eq!(v.segments.iter().map(|s| KINDS[s.kind].id).collect::<Vec<_>>(), ["travel", "buffer", "bike", "sidewalk"]);
            crate::street::model::pieces::curb_edges(&v.segments, 2)
        };
        assert_eq!(edges("flex_post"), [false]);
        assert!(edges("no").is_empty());
    }

    #[test]
    fn an_imported_bike_lane_behind_paint_and_then_a_curb_has_its_curb_on_the_road_s_side_with_no_tag() {
        // Most of Montréal's buffered lanes that have a curb: the network's curb is at the road's edge of the paint.
        let lanes = vec![
            lane(LaneKind::Driving, Direction::Forward, 3.3),
            Lane { width_m: 0.1, ..buffer(Some(BufferType::Curb)) },
            Lane { width_m: 1.0, ..buffer(Some(BufferType::Stripes)) },
            lane(LaneKind::Bike, Direction::Forward, 1.8),
            lane(LaneKind::Sidewalk, Direction::Forward, 2.0),
        ];
        let street = section_of(&two_way_road(vec![Zone::whole(lanes)]));
        let v = crate::street::model::Editor::from_street(&street, &street, 0).view();
        let bike = v.segments.iter().position(|s| KINDS[s.kind].id == "bike").unwrap();
        assert_eq!(KINDS[v.segments[bike - 1].kind].id, "buffer", "the paint is between it and the road");
        assert_eq!(crate::street::model::pieces::curb_edges(&v.segments, bike), [false]);
    }

    #[test]
    fn a_merged_divided_street_s_median_names_no_way() {
        use cityloom_streetsmodel::street::RoadSide;
        let median = Lane { buffer_type: Some(BufferType::Verge), ..lane(LaneKind::Buffer, Direction::Forward, 3.0) };
        let lanes = vec![
            on_ways(&[0], lane(LaneKind::Driving, Direction::Backward, 3.3)),
            Lane { ways: vec![], ..median },
            on_ways(&[1], lane(LaneKind::Driving, Direction::Forward, 3.3)),
        ];
        let street = section_of(&two_way_road(vec![Zone::whole(lanes)]));
        let sources: Vec<_> = street.segments.iter().map(|s| s.source.clone().expect("read with a source")).collect();
        assert_eq!(sources.len(), 3);
        assert_eq!(sources[1].ways, []);
        assert_eq!(sources[1].side, RoadSide::Middle);
        assert_eq!(sources[0].ways.iter().map(|w| w.id).collect::<Vec<_>>(), [100]);
        assert_eq!(sources[2].ways.iter().map(|w| (w.id, w.version)).collect::<Vec<_>>(), [(200, Some(7))]);
    }

    #[test]
    fn an_imported_street_is_read_with_sources_and_each_piece_names_its_lanes_and_ways() {
        use cityloom_streetsmodel::street::RoadSide;
        let street = section_of(&crossing_with_ways());
        assert!(street.pieces_sourced);
        assert_eq!(street.segments.len(), 4);
        assert!(street.segments.iter().all(|s| s.source.is_some()));
        let sidewalk = street.segments[0].source.as_ref().unwrap();
        assert_eq!(sidewalk.side, RoadSide::Left);
        assert_eq!(sidewalk.ways[0].id, 100, "the road's way");
        assert_eq!(sidewalk.lanes.len(), 1);
        assert_eq!(sidewalk.lanes[0].kind, LaneKind::Sidewalk);
        assert_eq!(street.segments[3].source.as_ref().unwrap().side, RoadSide::Right);
        for s in &street.segments {
            let source = s.source.as_ref().unwrap();
            assert_eq!((source.width_mm, source.direction, source.kind), (s.width_mm, s.direction, s.kind));
        }
    }

    /// The crossing's first road, whose lanes name its one way.
    fn crossing_with_ways() -> Network {
        let mut net = star(&[(200.0, 0.0)]);
        net.roads[0].provenance = Provenance::of_ways([WayRef::new(100)]);
        for lane in &mut net.roads[0].zones[0].lanes {
            lane.ways = vec![0];
        }
        net
    }

    #[test]
    fn a_street_kept_before_sources_that_is_otherwise_as_imported_is_not_edited() {
        let mut city = City::from_network(&crossing_with_ways(), "Place");
        let uid = city.view(0).edges[0].uid;
        // as a document before sources keeps it: no source on any piece, not sourced
        let mut kept = city.street_editor(uid, 0).unwrap().snapshot();
        assert!(kept.pieces_sourced);
        kept.pieces_sourced = false;
        kept.segments.iter_mut().for_each(|s| s.source = None);
        assert!(city.keep_street(uid, kept.clone()));
        let view = city.view(0);
        assert!(!view.edges[0].edited);
        assert_eq!(view.edited, 0);
        let editor = city.street_editor(uid, 0).unwrap();
        assert!(editor.view().revisions.is_empty() && !editor.view().changed, "no earlier revision");

        kept.segments[0].width_mm -= 100;
        kept.segments[1].width_mm += 100;
        assert!(city.keep_street(uid, kept));
        assert!(city.view(0).edges[0].edited, "a changed one is edited");
        assert_eq!(city.street_editor(uid, 0).unwrap().view().revisions.len(), 1);
    }

    #[test]
    fn a_piece_fitted_to_its_kind_keeps_the_width_it_was_read_at() {
        let narrow = on_ways(&[0], lane(LaneKind::Driving, Direction::Forward, 1.0));
        let mut net = two_way_road(vec![Zone::whole(vec![narrow])]);
        net.roads[0].provenance = Provenance::of_ways([WayRef::new(100)]);
        let street = section_of(&net);
        let (segment, source) = (&street.segments[0], street.segments[0].source.as_ref().unwrap());
        assert_eq!(source.read_width_mm, 1000);
        assert_ne!(segment.width_mm, 1000, "the editor fits it to its kind");
        assert_eq!(source.width_mm, segment.width_mm);
    }

    #[test]
    fn a_road_whose_blocks_differ_only_in_their_ways_is_a_street_of_one_section() {
        let block = |from_m: f64, way: u32| Zone {
            from: cityloom_streetsmodel::Coordinate::new(from_m),
            speed_kmh: Some(30),
            lanes: vec![on_ways(&[way], lane(LaneKind::Driving, Direction::Backward, 3.0)), on_ways(&[way], lane(LaneKind::Driving, Direction::Forward, 3.0))],
        };
        let street = section_of(&two_way_road(vec![block(0.0, 0), block(80.0, 1)]));
        assert!(street.zones.iter().all(|z| z.segments.is_none()), "one section: {:?}", street.zones);
        assert!(street.segments.iter().all(|s| s.source.as_ref().is_some_and(|x| x.ways.iter().map(|w| w.id).eq([100]))), "the base section's sources");
    }

    #[test]
    fn each_zone_s_pieces_carry_their_own_zone_s_sources() {
        let first = Zone {
            speed_kmh: Some(30),
            ..Zone::whole(vec![
                on_ways(&[0], lane(LaneKind::Driving, Direction::Backward, 3.0)),
                on_ways(&[0], lane(LaneKind::Driving, Direction::Forward, 3.0)),
            ])
        };
        let second = Zone {
            from: cityloom_streetsmodel::Coordinate::new(80.0),
            speed_kmh: Some(40),
            lanes: vec![on_ways(&[1], lane(LaneKind::Driving, Direction::Backward, 3.4)), on_ways(&[1], lane(LaneKind::Driving, Direction::Forward, 3.4))],
        };
        let street = section_of(&two_way_road(vec![first, second]));
        assert!(street.pieces_sourced);
        let ways = |segments: &[crate::street::model::Segment]| -> Vec<Vec<i64>> {
            segments.iter().map(|s| s.source.as_ref().expect("a source").ways.iter().map(|w| w.id).collect()).collect()
        };
        assert_eq!(ways(&street.segments), [[100], [100]]);
        let own = street.zones[1].segments.as_deref().expect("its own section");
        assert_eq!(ways(own), [[200], [200]]);
        assert!(own.iter().all(|s| s.source.as_ref().is_some_and(|x| (x.width_mm, x.direction) == (s.width_mm, s.direction))));
    }

    #[test]
    fn a_piece_with_a_time_window_carries_it_as_read() {
        let mut bus = on_ways(&[0], lane(LaneKind::Bus, Direction::Forward, 3.2));
        assert!(bus.only_during("Mo-Fr 06:00-10:00", LaneKind::Parking));
        let mut net = two_way_road(vec![Zone::whole(vec![bus, on_ways(&[0], lane(LaneKind::Driving, Direction::Forward, 3.3))])]);
        net.roads[0].provenance = Provenance::of_ways([WayRef::new(100)]);
        let street = section_of(&net);
        let piece = &street.segments[0];
        assert!(!piece.variants.is_empty(), "the window is opened");
        assert_eq!(piece.source.as_ref().unwrap().variants, piece.variants);
    }

    #[test]
    fn a_bike_lane_from_a_track_carries_the_tracks_way() {
        use cityloom_streetsmodel::SourceWay;
        let track = Lane { tracks: vec![9001], ..on_ways(&[0], lane(LaneKind::Bike, Direction::Forward, 1.8)) };
        let mut net = two_way_road(vec![Zone::whole(vec![track, on_ways(&[0], lane(LaneKind::Driving, Direction::Forward, 3.3))])]);
        net.ways = vec![SourceWay { id: 9001, version: Some(3), tags: Default::default() }];
        let street = section_of(&net);
        let source = street.segments[0].source.as_ref().unwrap();
        assert_eq!(source.tracks, [WayRef::with_version(9001, 3)]);
        assert_eq!(source.lanes[0].kind, LaneKind::Bike);
    }
}
