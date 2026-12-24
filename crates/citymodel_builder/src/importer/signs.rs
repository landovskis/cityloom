//! Which streets stop at a junction without signals, from the stop and yield signs OpenStreetMap has.
//!
//! osm2streets calls every such junction signed, whether anything is mapped there or not. The signs are read here from
//! the OSM document itself, once the network's roads are final, so that a priority names roads that stay.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use abstutil::Tags;
use osm2streets::osm::{NodeID, WayID};
use streets_reader::osm_reader::{Document, Way as OsmWay};

use super::merge::nearest;
use super::{Control, Network, NodeId, Point, Road, RoadId};

/// How far before its junction a sign may stand, in metres as the crow flies. In Montréal, Toronto and Vancouver 98 %
/// stand within 20 m; past 50 m about half have another road between, one the network leaves out, and are for that.
const REACH_M: f64 = 50.0;

/// The two ends of a road.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum End {
    From,
    To,
}

/// A road of the network, by its position in it, at one of its ends.
type Approach = (usize, End);

/// What the signs of one junction say.
#[derive(Default)]
struct Posted {
    /// The approaches with a sign.
    on: BTreeSet<Approach>,
    /// Whether one of them says that every street stops (`stop=all`).
    all: bool,
}

/// Gives each junction where three or more roads meet, and that has no signals, the control its signs say:
/// - `Signs` (every street stops) where one of them says so, where every road traffic arrives by has one, or where the
///   only one is on the junction's own node;
/// - `Priority`, naming the roads with none, where some of the roads traffic arrives by have one;
/// - `None` where none has, or where the only one is on the junction's own node and says that only some streets stop.
///
/// A yield sign counts as a stop sign of its street; on the junction's own node it says nothing, as it never means that
/// every street stops. `height` is that of the document's map, whose y grows down where the network's grows up.
pub(super) fn read_signs(network: &mut Network, doc: &Document, height: f64) {
    let approaches = approaches(network);
    let mut posted = posted(network, doc, height, &approaches);
    for junction in &mut network.junctions {
        let Some(at) = approaches.get(&junction.id).filter(|_| junction.control != Control::Signals) else { continue };
        let on_node: Vec<&Tags> =
            junction.provenance.nodes().filter_map(|n| doc.nodes.get(&NodeID(n.id))).map(|node| &node.tags).filter(|tags| tags.is("highway", "stop")).collect();
        let posted = posted.remove(&junction.id).unwrap_or_default();
        junction.control = control(&network.roads, at, &posted, &on_node);
    }
}

/// The control of a junction of the road ends `at` it, from the signs on them and those on its own nodes.
fn control(roads: &[Road], at: &[Approach], posted: &Posted, on_node: &[&Tags]) -> Control {
    if posted.all || on_node.iter().any(|tags| tags.is("stop", "all")) {
        return Control::Signs;
    }
    if posted.on.is_empty() {
        let every_street = !on_node.is_empty() && !on_node.iter().any(|tags| tags.is("stop", "minor"));
        return if every_street { Control::Signs } else { Control::None };
    }
    let (stop, go): (Vec<Approach>, Vec<Approach>) =
        at.iter().filter(|(road, end)| roads[*road].arrives_at(*end == End::From)).partition(|a| posted.on.contains(a));
    match (stop.is_empty(), go.is_empty()) {
        // a sign that only faces where nobody arrives
        (true, _) => Control::None,
        (false, true) => Control::Signs,
        (false, false) => {
            let free: BTreeSet<RoadId> = at.iter().filter(|a| !posted.on.contains(a)).map(|&(road, _)| roads[road].edge.id).collect();
            Control::Priority(free.into_iter().collect())
        }
    }
}

/// The road ends at each junction where three or more meet.
fn approaches(network: &Network) -> HashMap<NodeId, Vec<Approach>> {
    let mut at: HashMap<NodeId, Vec<Approach>> = HashMap::new();
    for (i, road) in network.roads.iter().enumerate() {
        at.entry(road.edge.from).or_default().push((i, End::From));
        at.entry(road.edge.to).or_default().push((i, End::To));
    }
    at.retain(|_, ends| ends.len() >= 3);
    at
}

fn is_sign(tags: &Tags) -> bool {
    tags.is_any("highway", vec!["stop", "give_way"])
}

/// The signs along the ways, each at the junction it faces and on the road it stands on there.
fn posted(network: &Network, doc: &Document, height: f64, approaches: &HashMap<NodeId, Vec<Approach>>) -> HashMap<NodeId, Posted> {
    let junctions: HashMap<NodeID, NodeId> =
        network.junctions.iter().filter(|j| approaches.contains_key(&j.id)).flat_map(|j| j.provenance.nodes().map(move |n| (NodeID(n.id), j.id))).collect();
    // the roads made of each way, and whether it is drawn against them
    let mut roads: HashMap<WayID, Vec<(usize, bool)>> = HashMap::new();
    for (i, road) in network.roads.iter().enumerate() {
        for (k, way) in road.provenance.refs.iter().enumerate() {
            roads.entry(WayID(way.id())).or_default().push((i, road.drawn_against(k as u32)));
        }
    }
    let own_nodes: HashMap<NodeId, Vec<NodeID>> =
        network.junctions.iter().filter(|j| approaches.contains_key(&j.id)).map(|j| (j.id, j.provenance.nodes().map(|n| NodeID(n.id)).collect())).collect();
    let near = |junction: NodeId, sign: geom::Pt2D| {
        own_nodes[&junction].iter().filter_map(|n| doc.nodes.get(n)).any(|n| (n.pt.x() - sign.x()).hypot(n.pt.y() - sign.y()) <= REACH_M)
    };
    let mut found: HashMap<NodeId, Posted> = HashMap::new();
    // the pieces a clip cuts a way into keep all its nodes, so one of them is enough
    let ways: BTreeMap<WayID, &OsmWay> = doc.ways.iter().map(|(id, w)| (*id, w)).chain(doc.clipped_copied_ways.iter().map(|(id, w)| (*id, w))).collect();
    for (id, way) in ways {
        let Some(roads) = roads.get(&id) else { continue };
        for (at, node) in way.nodes.iter().enumerate().filter(|(_, n)| !junctions.contains_key(n)) {
            let Some(node) = doc.nodes.get(node).filter(|node| is_sign(&node.tags)) else { continue };
            let stands = Point::new(node.pt.x(), height - node.pt.y());
            for forward in faces(&node.tags, way, at, doc, &junctions) {
                let Some((junction, approach)) = faced(network, approaches, &junctions, way, roads, at, stands, forward) else { continue };
                if !near(junction, node.pt) {
                    continue;
                }
                let posted = found.entry(junction).or_default();
                posted.on.insert(approach);
                posted.all |= node.tags.is("stop", "all");
            }
        }
    }
    found
}

/// The ways along `way` that a sign at its `at`th node faces, true for the way it is drawn: as the sign's `direction`
/// says, else the way of a one-way street, else toward the nearer junction.
fn faces(sign: &Tags, way: &OsmWay, at: usize, doc: &Document, junctions: &HashMap<NodeID, NodeId>) -> Vec<bool> {
    match sign.get("direction").map(String::as_str) {
        Some("forward") => return vec![true],
        Some("backward") => return vec![false],
        Some("both") => return vec![true, false],
        _ => {}
    }
    if let Some(forward) = one_way(&way.tags) {
        return vec![forward];
    }
    let run = |forward: bool| {
        let ahead: Vec<NodeID> = ahead(way, at, forward).collect();
        let to = ahead.iter().position(|n| junctions.contains_key(n))?;
        let points: Vec<_> = std::iter::once(&way.nodes[at]).chain(&ahead[..=to]).filter_map(|n| doc.nodes.get(n)).map(|n| n.pt).collect();
        Some(points.windows(2).map(|w| (w[1].x() - w[0].x()).hypot(w[1].y() - w[0].y())).sum::<f64>())
    };
    match (run(true), run(false)) {
        (Some(on), Some(back)) => vec![on <= back],
        (Some(_), None) => vec![true],
        (None, Some(_)) => vec![false],
        // no junction on the way itself: nothing says which of its two ends the sign is for
        (None, None) => Vec::new(),
    }
}

/// The way traffic runs along a one-way street, true for the way it is drawn; none for a street of both ways.
fn one_way(tags: &Tags) -> Option<bool> {
    match tags.get("oneway").map(String::as_str) {
        Some("yes" | "true" | "1") => Some(true),
        Some("-1" | "reverse") => Some(false),
        Some(_) => None,
        None => tags.is_any("junction", vec!["roundabout", "circular"]).then_some(true),
    }
}

/// The nodes of `way` past its `at`th, the way it is drawn or back.
fn ahead(way: &OsmWay, at: usize, forward: bool) -> Box<dyn Iterator<Item = NodeID> + '_> {
    if forward { Box::new(way.nodes[at + 1..].iter().copied()) } else { Box::new(way.nodes[..at].iter().rev().copied()) }
}

/// The junction that a sign at the `at`th node of `way`, which `stands` there, is for, facing along it, and the road end
/// it stands on: the first junction ahead on the way, or, where the way ends before one, the one its road goes on to.
/// Several roads of a way meet at a junction it goes through or loops back to, and the sign is on the nearest one.
#[allow(clippy::too_many_arguments)]
fn faced(
    network: &Network,
    approaches: &HashMap<NodeId, Vec<Approach>>,
    junctions: &HashMap<NodeID, NodeId>,
    way: &OsmWay,
    roads: &[(usize, bool)],
    at: usize,
    stands: Point,
    forward: bool,
) -> Option<(NodeId, Approach)> {
    // where each road of the way leads, going the way the sign faces or back
    let lead = |&(road, against): &(usize, bool), forward: bool| {
        let edge = network.roads[road].edge;
        if forward != against { (edge.to, (road, End::To)) } else { (edge.from, (road, End::From)) }
    };
    match ahead(way, at, forward).find_map(|n| junctions.get(&n).copied()) {
        Some(junction) => {
            let away = |road: usize| nearest(&network.roads[road].points, stands).distance(stands);
            // of a road with both its ends here, the one it leads to comes first
            let ends = roads.iter().flat_map(|road| [lead(road, forward), lead(road, !forward)]);
            ends.filter(|(to, _)| *to == junction).min_by(|(_, (a, _)), (_, (b, _))| away(*a).total_cmp(&away(*b)))
        }
        None => {
            let on_way: HashSet<NodeId> = way.nodes.iter().filter_map(|n| junctions.get(n).copied()).collect();
            roads.iter().map(|road| lead(road, forward)).find(|(to, _)| approaches.contains_key(to) && !on_way.contains(to))
        }
    }
}
