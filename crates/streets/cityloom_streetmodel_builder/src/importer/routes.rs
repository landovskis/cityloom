//! OpenStreetMap's bus route relations, on the streets and junctions of the network.
//!
//! A route's ways are walked in the order its relation lists them. Where a way joins the one before it and the one
//! after it, the route drives only the part between, which is how it can turn off halfway along a way or take part of
//! a roundabout; the first and the last way of such a run are taken to their far end. A way that joins neither is taken
//! whole. Each stretch between two junctions is then the street made of those ways that joins them; where that could be
//! two streets (the halves of a ring), it is the one the stretch lies along.
//!
//! Which way a route drives a street is told only for a relation of the current scheme (`public_transport:version=2`,
//! one relation each way, its ways in the order driven); an older relation lists both ways at once. Nothing is
//! guessed: a way on no street is counted (`BusRoute::missing`) and so is a way that does not join the one before it
//! (`BusRoute::gaps`), no street is put between them, and a stretch that lies along two streets alike is given to
//! neither.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::document::{Document, Relation, Way};
use super::merge::nearest;
use crate::importer::{BusRoute, BusUse, Direction, Network, NodeId, Point, Road};
use crate::osm::{MemberKind, NodeID, WayID};

/// Two streets whose distances from a stretch differ by no more than this are as near, in metres.
const ALIKE_M: f64 = 0.1;

/// Keeps on each road and junction of `net` the bus routes of `doc` that use it, and in the network each route used.
/// Run once the roads are as they stay.
pub fn read_routes(net: &mut Network, doc: &Document) {
    let streets = Streets::of(net, doc);
    let masters = masters_of(doc);
    let mut routes = Vec::new();
    // on each road, each route with the ways it was driven (none where the data does not tell)
    let mut on_roads: BTreeMap<usize, BTreeMap<i64, Vec<Option<Direction>>>> = BTreeMap::new();
    let mut at_junctions: BTreeMap<usize, Vec<i64>> = BTreeMap::new();
    // the document's relations are in order of id, so each list made of them is too
    for (&id, relation) in doc.relations.iter().filter(|(_, r)| r.tags.is("type", "route")) {
        let driven = relation.tags.is("public_transport:version", "2");
        let (runs, missing, gaps) = runs_of(relation, doc, &streets);
        let mut used = false;
        for run in &runs {
            let steps = steps_of(run, driven);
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
    for (road, uses) in on_roads {
        net.roads[road].buses = uses.into_iter().map(|(route, travels)| BusUse { route, travel: both(&travels) }).collect();
    }
    for (junction, routes) in at_junctions {
        net.junctions[junction].buses = routes;
    }
    net.bus_routes = routes;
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

/// The route's path as runs of ways that each join the one before, with how many of its ways are on no street and how
/// many do not join the one before.
fn runs_of<'a>(relation: &Relation, doc: &'a Document, streets: &Streets) -> (Vec<Vec<(WayID, &'a Way)>>, u32, u32) {
    let (mut runs, mut missing, mut gaps): (Vec<Vec<(WayID, &Way)>>, u32, u32) = (Vec::new(), 0, 0);
    // whether the member before is a way the data holds
    let mut after_way = false;
    // stops and platforms are beside the path, not of it
    let path = relation.members.iter().filter(|m| m.kind == MemberKind::Way && !m.role.starts_with("platform") && !m.role.starts_with("stop"));
    for member in path {
        let id = WayID(member.id);
        if !streets.ways.contains_key(&id) {
            missing += 1;
        }
        let Some(way) = doc.ways.get(&id) else {
            after_way = false;
            runs.push(Vec::new());
            continue;
        };
        let joins = runs.last().and_then(|run| run.last()).is_some_and(|(_, before)| way.nodes.iter().any(|n| before.nodes.contains(n)));
        if !joins {
            gaps += u32::from(after_way);
            runs.push(Vec::new());
        }
        runs.last_mut().expect("a run was made").push((id, way));
        after_way = true;
    }
    runs.retain(|run| !run.is_empty());
    (runs, missing, gaps)
}

/// From one node of a way to the next, as a route drives it.
struct Step {
    from: NodeID,
    to: NodeID,
    way: WayID,
    /// Driven the way's own way; none where that is not told.
    forward: Option<bool>,
}

/// The steps of a run, way after way. `driven` is whether the relation lists its ways in the order driven.
fn steps_of(run: &[(WayID, &Way)], driven: bool) -> Vec<Step> {
    let mut steps = Vec::new();
    // where the way before was left
    let mut entry = None;
    for (i, &(id, way)) in run.iter().enumerate() {
        let next = run.get(i + 1).map(|(_, way)| *way);
        let exit = next.and_then(|next| {
            let shared = || way.nodes.iter().filter(|n| next.nodes.contains(n));
            shared().find(|&&n| Some(n) != entry).or_else(|| shared().next()).copied()
        });
        let (nodes, forward) = part(&way.nodes, entry, exit);
        let forward = forward.filter(|_| driven);
        steps.extend(nodes.windows(2).map(|pair| Step { from: pair[0], to: pair[1], way: id, forward }));
        entry = exit;
    }
    steps
}

/// The nodes of a way a route drives, in the order driven, and whether that is the way's own order (none where it cannot
/// be told): from where it came onto the way (`entry`) to where it leaves (`exit`).
fn part(nodes: &[NodeID], entry: Option<NodeID>, exit: Option<NodeID>) -> (Vec<NodeID>, Option<bool>) {
    let whole = || nodes.to_vec();
    let at = |node: NodeID| nodes.iter().position(|&n| n == node);
    let (from, to) = (entry.and_then(at), exit.and_then(at));
    let last = nodes.len() - 1;
    let closed = last > 1 && nodes[0] == nodes[last];
    match (from, to) {
        // round a ring, which is driven the way it is drawn
        (Some(from), Some(to)) if closed && from != to => {
            let ring = &nodes[..last];
            let steps = (to % last + last - from % last) % last;
            ((0..=steps).map(|i| ring[(from + i) % last]).collect(), Some(true))
        }
        (Some(from), Some(to)) if from < to => (nodes[from..=to].to_vec(), Some(true)),
        (Some(from), Some(to)) if from > to => (nodes[to..=from].iter().rev().copied().collect(), Some(false)),
        // the run starts or ends on this way: it is taken from, or to, its far end
        (None, Some(end)) if !closed && end == last => (whole(), Some(true)),
        (None, Some(0)) if !closed => (nodes.iter().rev().copied().collect(), Some(false)),
        (Some(0), None) if !closed => (whole(), Some(true)),
        (Some(end), None) if !closed && end == last => (nodes.iter().rev().copied().collect(), Some(false)),
        _ => (whole(), None),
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
