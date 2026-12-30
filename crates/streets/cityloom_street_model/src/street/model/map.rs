//! The streets map's conversion of an imported network into editable streets and their connections.

use std::collections::{BTreeMap, BTreeSet};

use cityloom_streetsmodel::street::{
    PieceSource, bike_curbs, class_of, has_empty_buffer, lanes_before_buffers, legacy_pieces, one_way_bike_lanes, piece_sources, pieces, refs,
};
use cityloom_streetsmodel::{Control, Junction, Lane, Network, NodeId, Point, Road, SourceWay};

use super::{Piece, Segment, Speed, Street, StreetExt, Zone, ZoneEnd, ZoneFrame};
use cityloom_util_place_model::provenance::OsmRef;
use cityloom_util_text_model::catalogue::{Side, StreetClass};

pub struct NodeDef {
    pub x_mm: i32,
    pub y_mm: i32,
    /// Where three to five streets meet. Otherwise the street runs off the map.
    pub junction: bool,
    pub control: usize,
    pub corner_mm: i32,
    /// The OSM nodes it was made from.
    pub source: Vec<OsmRef>,
}

pub struct EdgeDef {
    /// Node indices. The street editor shows the street looking from `a` to `b`.
    pub a: usize,
    pub b: usize,
    /// What sort of street it is.
    pub class: StreetClass,
    /// Its name, where the network gives it one.
    pub name: Option<String>,
    /// The street as it first stands.
    pub section: Street,
    /// The way the street leaves node `a` and node `b`, in degrees clockwise from north, where its real
    /// shape is known. Otherwise it leaves along the straight line to its other end.
    pub headings: Option<(f64, f64)>,
    /// The street's centreline in layout millimetres, from node `a` to node `b`, where its real shape is
    /// known. Otherwise it runs along the straight line between them.
    pub shape: Option<Vec<(i32, i32)>>,
    /// The widths the street was laid out at before, where they are not its own: a saved edit made then still finds
    /// it. They are importer version 4 or older (every buffer a 600 mm median, nothing merged) and a bike track that
    /// runs both ways as one that ran one way (the lane of a track mapped as ways of its own was read as one way
    /// before those ways were fetched), alone and together, and each of these with the painted buffer of a bike lane as
    /// importer version 15 read it, a median (`lanes_before_buffers`). Never saved; empty where none differs.
    pub legacy_rows_mm: Vec<i32>,
}

/// Where the junctions and street ends are, and which street joins which. The
/// network is fixed for a city; what a resident edits is kept apart from it.
pub struct Layout {
    pub name: String,
    /// The side traffic keeps to.
    pub side: Side,
    pub nodes: Vec<NodeDef>,
    pub edges: Vec<EdgeDef>,
    /// Where the layout's origin lies in the network it was made from, in metres east and north of the
    /// network's own origin. The sample city is on no network, so has none.
    pub origin_m: Option<(f64, f64)>,
    /// The incoming streets and signs for each junction whose priority needs checking against its arms.
    pub priorities: Vec<Priority>,
}

/// A junction with mapped priority signs. Each incoming edge is paired with whether it must stop.
pub struct Priority {
    pub node: usize,
    pub stops: Vec<(usize, bool)>,
}

/// How long a line through these points is, in millimetres.
pub fn path_mm(points: &[(i32, i32)]) -> f64 {
    points.windows(2).map(|w| ((w[1].0 - w[0].0) as f64).hypot((w[1].1 - w[0].1) as f64)).sum()
}

impl Layout {
    /// The street's centreline from node `a` to node `b`, in millimetres: its own shape, or the straight line.
    pub fn shape_of(&self, edge: usize) -> Vec<(i32, i32)> {
        let e = &self.edges[edge];
        e.shape.clone().unwrap_or_else(|| {
            let (a, b) = (&self.nodes[e.a], &self.nodes[e.b]);
            vec![(a.x_mm, a.y_mm), (b.x_mm, b.y_mm)]
        })
    }

    /// How long street `edge` is as laid out, in millimetres.
    pub fn street_length_mm(&self, edge: usize) -> i32 {
        path_mm(&self.shape_of(edge)).round() as i32
    }

    /// Where street `edge` lies as loaded, for its zones: its length along the centreline and the end they are
    /// measured from, the first end when it is an OpenStreetMap node, else the second, else none (the road is cut by
    /// the area's box at both ends, so no end is a place to measure from).
    pub fn zone_frame(&self, edge: usize) -> Option<ZoneFrame> {
        let e = self.edges.get(edge)?;
        let from_end = if !self.nodes[e.a].source.is_empty() {
            ZoneEnd::First
        } else if !self.nodes[e.b].source.is_empty() {
            ZoneEnd::Last
        } else {
            return None;
        };
        Some(ZoneFrame { length_mm: path_mm(&self.shape_of(edge)).round() as i32, from_end })
    }

    pub fn edges_at(&self, node: usize) -> Vec<usize> {
        (0..self.edges.len()).filter(|&e| self.edges[e].a == node || self.edges[e].b == node).collect()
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
pub struct LaidOut<'a> {
    /// The roads meeting at each node, those whose other end the network lacks included.
    meeting: BTreeMap<NodeId, Vec<&'a Road>>,
    /// The nodes and the streets' roads, each in the order the city numbers them, from 1.
    pub nodes: Vec<&'a cityloom_streetsmodel::Junction>,
    pub roads: Vec<&'a Road>,
}

/// Roads that start and end at one node, that have no lanes, or that start or end at a node the network lacks are left
/// out, and so is a node nothing leads to.
pub fn laid_out(network: &Network) -> LaidOut<'_> {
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

impl Layout {
    /// Lay out the streets, asking the junction editor which meetings it can represent and how to initialize them.
    /// The editor checks the priority signs once it can see the sections at the ends of the streets.
    pub fn from_network(network: &Network, name: &str, junction_at: impl Fn(&Junction, &[&Road]) -> Option<(usize, i32)>) -> Layout {
        let LaidOut { meeting, nodes, roads } = laid_out(network);
        let index: BTreeMap<NodeId, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        let (min_x, max_y) = nodes.iter().fold((f64::MAX, f64::MIN), |(x, y), n| (x.min(n.position.x_m()), y.max(n.position.y_m())));
        let origin_m = (!nodes.is_empty()).then_some((min_x, max_y));
        let mm_of = |x_m: f64, y_m: f64| (((x_m - min_x) * 1000.0).round() as i32, ((max_y - y_m) * 1000.0).round() as i32);
        let node_mm = |id: NodeId| {
            let n = nodes[index[&id]];
            mm_of(n.position.x_m(), n.position.y_m())
        };
        let side = if network.left_hand { Side::Left } else { Side::Right };
        let edges: Vec<EdgeDef> = roads
            .iter()
            .map(|r| {
                let class = class_of(r.road_type);
                let pieces = pieces(r.base_lanes());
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
                let junction = junction_at(n, &meeting[&n.id]);
                NodeDef {
                    x_mm: ((n.position.x_m() - min_x) * 1000.0).round() as i32,
                    y_mm: ((max_y - n.position.y_m()) * 1000.0).round() as i32,
                    junction: junction.is_some(),
                    control: junction.map_or(0, |(control, _)| control),
                    corner_mm: junction.map_or(0, |(_, corner)| corner),
                    source: refs(&n.provenance),
                }
            })
            .collect();
        let mut layout = Layout { name: name.to_string(), side, nodes, edges, origin_m, priorities: Vec::new() };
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
            if layout.nodes[node].junction {
                layout.priorities.push(Priority { node, stops });
            }
        }
        layout
    }
}
