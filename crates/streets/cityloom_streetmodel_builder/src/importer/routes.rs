//! OpenStreetMap's bus route relations, on the streets and junctions of the network.
//!
//! A route's ways are walked in the order its relation lists them. Where the data settles where the route comes onto a
//! way and where it leaves it, only the part between is the route's, which is how it can turn off halfway along a way
//! or take part of a roundabout; at the route's own start and end, that part runs to the way's far end. Where the data
//! does not settle it (ways that meet twice, a way turned round on partway, a way beside one that is missing, a loop not
//! tagged one way), the whole way is the route's, with no direction. Each stretch between two junctions is then the
//! street made of those ways that joins them; where that could be two streets (the halves of a ring), it is the one the
//! stretch lies along.
//!
//! Which way a route drives a street is told only for a relation of the current scheme (`public_transport:version=2`,
//! one relation each way, its ways in the order driven); an older relation lists both ways at once. Where that order
//! drives a one-way street backwards, it is not the order driven there (`doubt_the_order`). Nothing is
//! guessed: a way on no street is counted (`BusRoute::missing`; a piece that lies within a junction is the
//! junction's, not missing) and so is a way that does not join the one before it (`BusRoute::gaps`), no street is put
//! between them, and a stretch that lies along two streets alike is given to neither.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

use super::document::{Document, Relation, Way};
use super::merge::nearest;
use crate::importer::{BusRoute, BusRoutes, BusUse, Direction, Network, NodeId, Point, Road};
use crate::osm::{MemberKind, NodeID, WayID};

/// Two streets whose distances from a stretch differ by no more than this are as near, in metres.
const ALIKE_M: f64 = 0.1;

/// The bus routes of `doc` that use a road or junction of `net`, and which each uses. Run once the roads are as they
/// stay.
pub fn read_routes(net: &Network, doc: &Document) -> BusRoutes {
    let streets = Streets::of(net, doc);
    let masters = masters_of(doc);
    let mut routes = Vec::new();
    // on each road, each route with the ways it was driven (none where the data does not tell)
    let mut on_roads: BTreeMap<usize, BTreeMap<i64, Vec<Option<Direction>>>> = BTreeMap::new();
    let mut at_junctions: BTreeMap<usize, Vec<i64>> = BTreeMap::new();
    // the document's relations are in order of id, so each list made of them is too
    for (&id, relation) in doc.relations.iter().filter(|(_, r)| r.tags.is("type", "route")) {
        let driven = relation.tags.is("public_transport:version", "2");
        let Path { runs, missing, gaps } = path_of(relation, doc, &streets);
        let mut used = false;
        for run in &runs {
            let mut steps = steps_of(run, driven);
            doubt_the_order(&mut steps, doc);
            let junctions: Vec<usize> = steps.iter().flat_map(|s| [s.from, s.to]).filter_map(|n| streets.junction_at.get(&n).copied()).collect();
            for junction in junctions {
                let at = at_junctions.entry(junction).or_default();
                if at.last() != Some(&id) {
                    at.push(id);
                }
                used = true;
            }
            for stretch in steps.split_inclusive(|s| streets.junction_at.contains_key(&s.to)) {
                if let Some((road, travel)) = streets.road_of(net, stretch) {
                    on_roads.entry(road).or_default().entry(id).or_default().push(travel);
                    used = true;
                }
            }
        }
        if used {
            let master = masters.get(&id);
            let named = |key: &str| relation.tags.get(key).or_else(|| master?.tags.get(key)).cloned();
            routes.push(BusRoute {
                id,
                reference: named("ref"),
                name: named("name"),
                operator: named("operator"),
                destination: relation.tags.get("to").cloned(),
                missing,
                gaps,
            });
        }
    }
    let uses = |uses: BTreeMap<i64, Vec<Option<Direction>>>| uses.into_iter().map(|(route, travels)| BusUse { route, travel: both(&travels) }).collect();
    BusRoutes {
        routes,
        roads: on_roads.into_iter().map(|(road, of)| (net.roads[road].edge.id, uses(of))).collect(),
        junctions: at_junctions.into_iter().map(|(junction, routes)| (net.junctions[junction].id, routes)).collect(),
    }
}

/// The route master of each route that has one; of two, the first by id.
fn masters_of(doc: &Document) -> HashMap<i64, &Relation> {
    let mut masters = HashMap::new();
    for master in doc.relations.values().filter(|r| r.tags.is("type", "route_master")) {
        for member in master.members.iter().filter(|m| m.kind == MemberKind::Relation) {
            masters.entry(member.id).or_insert(master);
        }
    }
    masters
}

/// A route's ways as the data holds them.
struct Path<'a> {
    runs: Vec<Run<'a>>,
    /// How many of its ways are on no street, nor within a junction.
    missing: u32,
    /// How many of its ways do not join the one listed before.
    gaps: u32,
}

/// Ways of a route that each join the one before.
#[derive(Default)]
struct Run<'a> {
    ways: Vec<(WayID, &'a Way)>,
    /// Whether the route itself starts, or ends, with this run: else it breaks off where a way is missing or does not
    /// join.
    starts: bool,
    ends: bool,
}

fn path_of<'a>(relation: &Relation, doc: &'a Document, streets: &Streets) -> Path<'a> {
    let (mut runs, mut missing, mut gaps): (Vec<Run>, u32, u32) = (Vec::new(), 0, 0);
    // stops and platforms are beside the path, not of it
    let members: Vec<WayID> = relation
        .members
        .iter()
        .filter(|m| m.kind == MemberKind::Way && !m.role.starts_with("platform") && !m.role.starts_with("stop"))
        .map(|m| WayID(m.id))
        .collect();
    // whether the member before is a way the data holds
    let mut after_way = false;
    for (i, &id) in members.iter().enumerate() {
        let way = doc.ways.get(&id);
        if !streets.ways.contains_key(&id) && !way.is_some_and(|way| streets.within_a_junction(way)) {
            missing += 1;
        }
        let Some(way) = way else {
            after_way = false;
            runs.push(Run::default());
            continue;
        };
        let joins = runs.last().and_then(|run| run.ways.last()).is_some_and(|(_, before)| way.nodes.iter().any(|n| before.nodes.contains(n)));
        if !joins {
            gaps += u32::from(after_way);
            runs.push(Run { starts: i == 0, ..Run::default() });
        }
        let run = runs.last_mut().expect("a run was made");
        run.ways.push((id, way));
        run.ends = i + 1 == members.len();
        after_way = true;
    }
    runs.retain(|run| !run.ways.is_empty());
    Path { runs, missing, gaps }
}

/// From one node of a way to the next, as a route drives it.
struct Step {
    from: NodeID,
    to: NodeID,
    way: WayID,
    /// Driven the way's own way; none where that is not told.
    forward: Option<bool>,
}

/// Where a route comes onto a way, or leaves it.
#[derive(Clone, Copy)]
enum At {
    /// The route itself starts or ends on the way.
    End,
    Node(NodeID),
    /// The data does not settle it.
    Unknown,
}

/// The steps of a run, way after way. `driven` is whether the relation lists its ways in the order driven.
fn steps_of(run: &Run, driven: bool) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut entry = if run.starts { At::End } else { At::Unknown };
    for (i, &(id, way)) in run.ways.iter().enumerate() {
        let exit = match run.ways.get(i + 1) {
            Some(&(next_id, next)) if next_id == id => turn_of(&next.nodes, entry),
            Some(&(_, next)) => meeting(&way.nodes, &next.nodes, entry),
            None if run.ends => At::End,
            None => At::Unknown,
        };
        let (nodes, forward) = part(way, entry, exit);
        let forward = forward.filter(|_| driven);
        steps.extend(nodes.windows(2).map(|pair| Step { from: pair[0], to: pair[1], way: id, forward }));
        entry = exit;
    }
    steps
}

/// Where a route turns round on a way it lists twice running: its far end, when it came on at the other.
fn turn_of(nodes: &[NodeID], entry: At) -> At {
    match (entry, nodes) {
        (At::Node(entry), [first, .., last]) if first != last && entry == *first => At::Node(*last),
        (At::Node(entry), [first, .., last]) if first != last && entry == *last => At::Node(*first),
        _ => At::Unknown,
    }
}

/// Where a route leaves a way for the next: the node they share, other than the one it came on at where there is
/// another; unknown where there are two or more.
fn meeting(nodes: &[NodeID], next: &[NodeID], entry: At) -> At {
    let mut shared: Vec<NodeID> = nodes.iter().copied().filter(|n| next.contains(n)).collect();
    shared.sort_unstable_by_key(|n| n.0);
    shared.dedup();
    if let At::Node(entry) = entry
        && shared.len() > 1
    {
        shared.retain(|&n| n != entry);
    }
    match shared[..] {
        [node] => At::Node(node),
        _ => At::Unknown,
    }
}

/// Takes the direction from the steps where a one-way street shows the list's order to be wrong: the street itself, and
/// the two-way streets from it up to a one-way street that agrees with the order. Relations listed backwards, in part or
/// whole, are common.
fn doubt_the_order(steps: &mut [Step], doc: &Document) {
    // of a step on a one-way street, whether it is driven the way traffic goes
    let agrees: Vec<Option<bool>> = steps.iter().map(|step| Some(step.forward? == one_way_for_buses(doc.ways.get(&step.way)?)?)).collect();
    // the nearest such answer at each step or before it, and at it or after it
    let nearest = |last: &mut Option<bool>, answer: &Option<bool>| {
        *last = answer.or(*last);
        Some(*last)
    };
    let before: Vec<Option<bool>> = agrees.iter().scan(None, nearest).collect();
    let mut after: Vec<Option<bool>> = agrees.iter().rev().scan(None, nearest).collect();
    after.reverse();
    for ((step, before), after) in steps.iter_mut().zip(before).zip(after) {
        if before == Some(false) || after == Some(false) {
            step.forward = None;
        }
    }
}

/// Whether buses drive a way only the way it is drawn, or only against it; none where they may go both ways.
fn one_way_for_buses(way: &Way) -> Option<bool> {
    let let_back = way.tags.is("oneway:bus", "no")
        || way.tags.is("oneway:psv", "no")
        || ["busway", "busway:left", "busway:right"].iter().any(|key| way.tags.is_any(key, &["opposite", "opposite_lane"]))
        || ["lanes:bus:backward", "lanes:psv:backward"].iter().any(|&key| way.tags.get(key).is_some());
    ring_drawn(way).filter(|_| !let_back)
}

/// Whether a ring is driven the way it is drawn, where its tags say it is one way.
fn ring_drawn(way: &Way) -> Option<bool> {
    if way.tags.is("oneway", "-1") {
        Some(false)
    } else if way.tags.is_any("junction", &["roundabout", "circular"]) || way.tags.is_any("oneway", &["yes", "true", "1"]) {
        Some(true)
    } else {
        None
    }
}

/// The nodes of a way a route drives, in the order driven, and whether that is the way's own order (none where it cannot
/// be told, and then the whole way): from where it came onto the way (`entry`) to where it leaves (`exit`).
fn part(way: &Way, entry: At, exit: At) -> (Vec<NodeID>, Option<bool>) {
    let nodes = &way.nodes;
    let whole = || (nodes.clone(), None);
    let last = nodes.len().saturating_sub(1);
    let closed = last > 1 && nodes[0] == nodes[last];
    let at = |node: NodeID| nodes.iter().position(|&n| n == node);
    let between = |from: usize, to: usize| match from.cmp(&to) {
        Ordering::Less => (nodes[from..=to].to_vec(), Some(true)),
        Ordering::Greater => (nodes[to..=from].iter().rev().copied().collect(), Some(false)),
        Ordering::Equal => whole(),
    };
    match (entry, exit) {
        (At::Node(entry), At::Node(exit)) => {
            let (Some(from), Some(to)) = (at(entry), at(exit)) else { return whole() };
            if !closed {
                return between(from, to);
            }
            let (Some(drawn), true) = (ring_drawn(way), entry != exit) else { return whole() };
            // round the ring, the way it is driven
            let (from, to) = (from % last, to % last);
            let steps = if drawn { (to + last - from) % last } else { (from + last - to) % last };
            ((0..=steps).map(|i| nodes[if drawn { from + i } else { from + last - i } % last]).collect(), Some(drawn))
        }
        // the route starts or ends on this way: it is taken from, or to, its far end
        (At::End, At::Node(exit)) if !closed && at(exit) == Some(last) => (nodes.clone(), Some(true)),
        (At::End, At::Node(exit)) if !closed && at(exit) == Some(0) => (nodes.iter().rev().copied().collect(), Some(false)),
        (At::Node(entry), At::End) if !closed && at(entry) == Some(0) => (nodes.clone(), Some(true)),
        (At::Node(entry), At::End) if !closed && at(entry) == Some(last) => (nodes.iter().rev().copied().collect(), Some(false)),
        _ => whole(),
    }
}

/// The network's streets, by what OpenStreetMap calls their parts.
struct Streets<'a> {
    doc: &'a Document,
    /// The roads made of each way.
    ways: HashMap<WayID, Vec<usize>>,
    /// The junction a road ends at, by each node it stands for.
    junction_at: HashMap<NodeID, usize>,
}

impl<'a> Streets<'a> {
    fn of(net: &Network, doc: &'a Document) -> Streets<'a> {
        let mut ways: HashMap<WayID, Vec<usize>> = HashMap::new();
        for (i, road) in net.roads.iter().enumerate() {
            for way in road.provenance.ways() {
                ways.entry(WayID(way.id)).or_default().push(i);
            }
        }
        // a junction no road ends at is left of roads that were left out
        let met: HashSet<_> = net.roads.iter().flat_map(|r| [r.edge.from, r.edge.to]).collect();
        let junction_at = net
            .junctions
            .iter()
            .enumerate()
            .filter(|(_, j)| met.contains(&j.id))
            .flat_map(|(i, j)| j.provenance.nodes().map(move |node| (NodeID(node.id), i)))
            .collect();
        Streets { doc, ways, junction_at }
    }

    /// Of `roads`, the one whose line the stretch lies along, by how far the middles of its steps are from it; none
    /// where there is none, or two are as near.
    fn nearest_of(&self, net: &Network, roads: Vec<usize>, stretch: &[Step]) -> Option<usize> {
        if let [road] = roads[..] {
            return Some(road);
        }
        // the network's positions are from the box's south-west corner, the document's from its north-west
        let height = self.doc.bounds.to_bounds().max_y;
        let middles: Vec<Point> = stretch
            .iter()
            .map(|step| {
                let (a, b) = (self.doc.nodes[&step.from].pt, self.doc.nodes[&step.to].pt);
                Point::new((a.x() + b.x()) / 2.0, height - (a.y() + b.y()) / 2.0)
            })
            .collect();
        let apart = |road: usize| middles.iter().map(|&p| p.distance(nearest(&net.roads[road].points, p))).sum::<f64>() / middles.len() as f64;
        let mut apart: Vec<(f64, usize)> = roads.into_iter().map(|road| (apart(road), road)).collect();
        apart.sort_by(|a, b| a.0.total_cmp(&b.0));
        match apart[..] {
            [(near, road), (next, _), ..] if next - near > ALIKE_M => Some(road),
            _ => None,
        }
    }

    /// Whether every node of the way is of one junction: a piece the junction took in.
    fn within_a_junction(&self, way: &Way) -> bool {
        let mut of = way.nodes.iter().map(|node| self.junction_at.get(node));
        of.next().flatten().is_some_and(|first| of.all(|junction| junction == Some(first)))
    }

    /// The one road a stretch of a route is on, and which way along it the stretch goes. A stretch runs from junction
    /// to junction, but where a run starts or ends.
    fn road_of(&self, net: &Network, stretch: &[Step]) -> Option<(usize, Option<Direction>)> {
        let (first, last) = (stretch.first()?, stretch.last()?);
        let id_at = |node: NodeID| self.junction_at.get(&node).map(|&j| net.junctions[j].id);
        let (from, to) = (id_at(first.from), id_at(last.to));
        let ends_match = |road: usize| {
            let edge = net.roads[road].edge;
            match (from, to) {
                (Some(a), Some(b)) => (edge.from, edge.to) == (a, b) || (edge.from, edge.to) == (b, a),
                (Some(a), None) => edge.from == a || edge.to == a,
                (None, Some(b)) => edge.from == b || edge.to == b,
                (None, None) => true,
            }
        };
        let found = self
            .ways
            .get(&first.way)?
            .iter()
            .copied()
            .filter(|&road| ends_match(road) && stretch.iter().all(|step| self.ways.get(&step.way).is_some_and(|roads| roads.contains(&road))));
        let road = self.nearest_of(net, found.collect(), stretch)?;
        let along = direction_along(&net.roads[road], from, to, first);
        Some((road, along))
    }
}

/// Which way along `of` a stretch goes: by the junctions at its ends (`from`, `to`) where they tell, else by how its
/// first way lies along the road; none where the way it is driven is not told.
fn direction_along(of: &Road, from: Option<NodeId>, to: Option<NodeId>, first: &Step) -> Option<Direction> {
    let forward = first.forward?;
    let way = |along| if along { Direction::Forward } else { Direction::Backward };
    if of.edge.from != of.edge.to && (from.is_some() || to.is_some()) {
        return Some(way(from == Some(of.edge.from) || to == Some(of.edge.to)));
    }
    let position = of.provenance.refs.iter().position(|r| r.id() == first.way.0)?;
    Some(way(forward != of.drawn_against(position as u32)))
}

/// The ways a route drives a street in all the times it does: none where one of them is not told.
fn both(travels: &[Option<Direction>]) -> Option<Direction> {
    let first = (*travels.first()?)?;
    travels.iter().try_fold(first, |all, &travel| Some(if travel? == all { all } else { Direction::Both }))
}
