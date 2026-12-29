//! The transit facts of an area's own roads and junctions: the worker's `UnitFacts`, which name streets by their
//! OpenStreetMap ways and lines, joined to the editor's network, whose roads may be cut pieces or merged streets.

use std::collections::{BTreeMap, BTreeSet};

use cityloom_streetsmodel::{Frame, Network, NodeId, Road, RoadId};
use cityloom_transitmodel::{JunctionFacts, MIN_HEADING_M, Passage, Period, SeasonDates, StopFacts, StreetFacts, TurnKind, UnitFacts};

use crate::shared::area::Bounds;

#[cfg(test)]
mod tests;

/// Who says what is known of a street or junction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    /// A transit agency's feed.
    Feed,
    OpenStreetMap,
}

/// The feed a fact comes from, as the version that was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedRef {
    pub feed: String,
    pub version: String,
    /// The day it was fetched, `YYYY-MM-DD`.
    pub date: String,
}

/// What is known of one road. Forward runs from `edge.from` to `edge.to`.
#[derive(Debug, Clone, PartialEq)]
pub struct StreetTransit {
    pub provider: Provider,
    pub routes: Vec<StreetRoute>,
    pub travel: Vec<Travel>,
    pub stops: Vec<StopFact>,
}

/// How long the road takes to cross one way, in one source's season.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Travel {
    pub forward: bool,
    /// In `Period::ALL` order; `None` for a period with no service.
    pub seconds: [Option<u32>; 6],
    pub source: FeedRef,
}

/// A route along a road.
#[derive(Debug, Clone, PartialEq)]
pub struct StreetRoute {
    /// The feed's route id, or the OpenStreetMap relation's id; a route is this and `source`.
    pub id: String,
    pub reference: String,
    pub name: String,
    pub agency: String,
    pub forward: bool,
    pub backward: bool,
    /// Forward then backward, each in `Period::ALL` order; `None` where there is no timetable.
    pub buses_per_hour: Option<([f64; 6], [f64; 6])>,
    /// `None` for OpenStreetMap.
    pub source: Option<FeedRef>,
}

/// A stop on a road.
#[derive(Debug, Clone, PartialEq)]
pub struct StopFact {
    pub id: String,
    pub name: String,
    /// Whether it is served travelling forward.
    pub forward: bool,
    pub lon: f64,
    pub lat: f64,
    /// The ids of the routes that serve it here.
    pub routes: Vec<String>,
    pub source: FeedRef,
}

/// What is known of one junction.
#[derive(Debug, Clone, PartialEq)]
pub struct JunctionTransit {
    pub provider: Provider,
    pub routes: Vec<JunctionRoute>,
}

/// One way through a junction that a route takes. A route has one for each.
#[derive(Debug, Clone, PartialEq)]
pub struct JunctionRoute {
    pub id: String,
    /// Empty when unknown.
    pub reference: String,
    /// Empty when unknown.
    pub agency: String,
    pub turn: Option<TurnKind>,
    /// The road it arrives by; `None` for OpenStreetMap, or when the network does not say which.
    pub from: Option<RoadId>,
    /// The road it leaves by, likewise.
    pub to: Option<RoadId>,
    /// The departures that take this way through, each period in `Period::ALL` order; `None` where no timetable says.
    pub buses_per_hour: Option<[f64; 6]>,
    pub source: Option<FeedRef>,
}

/// The facts of an area's roads and junctions; those nothing is said of are absent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AreaTransit {
    pub streets: BTreeMap<RoadId, StreetTransit>,
    pub junctions: BTreeMap<NodeId, JunctionTransit>,
}

/// How far a road's midpoint may be from a stored street that is the same one, in metres.
const NEAR_M: f64 = 5.0;
/// How far past an end of a road, along its line there, a stop may be and still be the road's, in metres.
const PAST_END_M: f64 = 5.0;

/// The length of road that gives its heading at a junction, and the angles, in degrees, under which a turn is straight
/// and over which it is a U-turn: as the worker's matcher has them.
const HEADING_M: f64 = 10.0;
const STRAIGHT_DEGREES: f64 = 30.0;
const U_TURN_DEGREES: f64 = 150.0;

/// Whether the segment from `a` to `b`, as `[lon, lat]`, has any point in the box.
fn crosses(a: [f64; 2], b: [f64; 2], within: &Bounds) -> bool {
    // the part of the segment, from 0 at `a` to 1 at `b`, that is between both pairs of edges
    let (mut enters, mut leaves) = (0.0_f64, 1.0_f64);
    for (from, step, low, high) in [(a[0], b[0] - a[0], within.west, within.east), (a[1], b[1] - a[1], within.south, within.north)] {
        if step == 0.0 {
            if from < low || from > high {
                return false;
            }
            continue;
        }
        let (one, other) = ((low - from) / step, (high - from) / step);
        enters = enters.max(one.min(other));
        leaves = leaves.min(one.max(other));
    }
    enters <= leaves
}

/// The facts of the box `within` alone, the server's being of whole tiles: the streets whose line reaches into it, and
/// the junctions that are one of `network` or that a route takes from or to a way of those streets. Every source stays,
/// so that a box with no street of a timetable is not taken for one with no timetable.
pub fn cut(mut facts: UnitFacts, within: &Bounds, network: &Network) -> UnitFacts {
    facts.streets.retain(|street| {
        let line = &street.line;
        // a line of one point is a segment from it to itself
        line.iter().zip(line.iter().skip(1).chain(line.last())).any(|(&a, &b)| crosses(a, b, within))
    });
    let ways: BTreeSet<i64> = facts.streets.iter().flat_map(|street| &street.ways).copied().collect();
    let nodes: BTreeSet<i64> = network.junctions.iter().flat_map(|junction| junction.provenance.nodes()).map(|node| node.id).collect();
    facts.junctions.retain(|junction| {
        nodes.contains(&junction.node) || junction.routes.iter().any(|passage| passage.from_ways.iter().chain(&passage.to_ways).any(|way| ways.contains(way)))
    });
    facts
}

/// Metres east and north of the frame's south-west corner.
type Xy = (f64, f64);

/// The facts of the roads and junctions of `network`, whose positions are in `frame`, with each source's figures of
/// its season for `today` (`YYYY-MM-DD`). No facts give nothing.
pub fn join(network: &Network, frame: &Frame, facts: Option<&UnitFacts>, today: &str) -> AreaTransit {
    let Some(facts) = facts else { return AreaTransit::default() };
    let sources: Vec<Source> = facts.sources.iter().map(|s| Source { feed: feed_ref(s), season: season(&s.seasons, today) }).collect();
    let Streets { said, turned } = streets(network, frame, facts, &sources);
    let junctions = junctions(network, facts, &sources, &said, &turned);
    AreaTransit { streets: said, junctions }
}

fn feed_ref(source: &cityloom_transitmodel::Source) -> FeedRef {
    FeedRef { feed: source.feed.clone(), version: source.version.clone(), date: source.fetched.clone() }
}

/// A source of the facts, as they refer to it.
struct Source {
    feed: FeedRef,
    /// The index of its season for today; `None` when it has none.
    season: Option<usize>,
}

/// The season holding `today`, else the first starting after it, else the last.
fn season(seasons: &[SeasonDates], today: &str) -> Option<usize> {
    // the dates are `YYYY-MM-DD`, so they are in order as text
    let holding = seasons.iter().position(|s| s.start.as_str() <= today && today <= s.end.as_str());
    let next = || seasons.iter().enumerate().filter(|(_, s)| s.start.as_str() > today).min_by_key(|(_, s)| &s.start).map(|(i, _)| i);
    holding.or_else(next).or_else(|| seasons.len().checked_sub(1))
}

/// What the stored streets give the roads.
struct Streets {
    /// By road, what is said of it.
    said: BTreeMap<RoadId, StreetTransit>,
    /// Every road that took a stored street, and whether it runs against its line.
    turned: BTreeMap<RoadId, bool>,
}

fn streets(network: &Network, frame: &Frame, facts: &UnitFacts, sources: &[Source]) -> Streets {
    let lines: Vec<Vec<Xy>> = facts.streets.iter().map(|s| s.line.iter().map(|&[lon, lat]| frame.local(lon, lat).into()).collect()).collect();
    let mut by_way: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    for (i, street) in facts.streets.iter().enumerate() {
        for &way in &street.ways {
            by_way.entry(way).or_default().push(i);
        }
    }

    let taken: Vec<Taken> = network
        .roads
        .iter()
        .filter_map(|road| {
            let points: Vec<Xy> = road.points.iter().map(|p| (p.x_m(), p.y_m())).collect();
            let middle = middle(&points)?;
            let (_, street) = road
                .provenance
                .ways()
                .filter_map(|w| by_way.get(&w.id))
                .flatten()
                .filter_map(|&i| Some((nearest(&lines[i], middle)?.distance, i)))
                .filter(|&(distance, i)| distance <= NEAR_M && runs_along(&points, &lines[i], closed(&facts.streets[i])))
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
            Some(Taken { road: road.edge.id, points, street })
        })
        .collect();

    // a street several roads took, as the pieces of a cut one do, has each of its stops on one of them alone
    let mut roads_of_street: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (at, t) in taken.iter().enumerate() {
        roads_of_street.entry(t.street).or_default().push(at);
    }
    let mut stops: Vec<Vec<&StopFacts>> = vec![Vec::new(); taken.len()];
    for (&street, roads) in &roads_of_street {
        for stop in &facts.streets[street].stops {
            let at = frame.local(stop.lon, stop.lat).into();
            let distance = |i: usize| nearest(&taken[i].points, at).map_or(f64::INFINITY, |n| n.distance);
            if let Some(&road) = roads.iter().min_by(|&&a, &&b| distance(a).total_cmp(&distance(b))) {
                stops[road].push(stop);
            }
        }
    }

    let turned: BTreeMap<RoadId, bool> = taken.iter().map(|t| (t.road, runs_against(&t.points, &lines[t.street], closed(&facts.streets[t.street])))).collect();
    let said = taken.iter().zip(stops).filter_map(|(t, stops)| Some((t.road, transit(&facts.streets[t.street], &stops, sources, turned[&t.road])?))).collect();
    Streets { said, turned }
}

/// A road and the stored street it took.
struct Taken {
    road: RoadId,
    points: Vec<Xy>,
    /// Its index in the facts' streets.
    street: usize,
}

fn closed(street: &StreetFacts) -> bool {
    street.line.first() == street.line.last()
}

/// What a stored street says of a road, with the `stops` of it that fall to the road, `turned` when the road runs
/// against its line; none when it says nothing. It is OpenStreetMap's where the street has its routes and no feed's.
fn transit(street: &StreetFacts, stops: &[&StopFacts], sources: &[Source], turned: bool) -> Option<StreetTransit> {
    let either = |forward: bool, backward: bool| if turned { (backward, forward) } else { (forward, backward) };
    let stops: Vec<StopFact> = stops
        .iter()
        .filter_map(|s| {
            Some(StopFact {
                id: s.id.clone(),
                name: s.name.clone(),
                forward: s.forward != turned,
                lon: s.lon,
                lat: s.lat,
                routes: s.routes.clone(),
                source: sources.get(s.source as usize)?.feed.clone(),
            })
        })
        .collect();
    if street.routes.is_empty() && !street.osm.is_empty() {
        let routes = street
            .osm
            .iter()
            .map(|r| {
                let (forward, backward) = either(r.forward, r.backward);
                StreetRoute {
                    id: r.id.to_string(),
                    reference: r.reference.clone(),
                    name: r.name.clone(),
                    agency: r.operator.clone(),
                    forward,
                    backward,
                    buses_per_hour: None,
                    source: None,
                }
            })
            .collect();
        return Some(StreetTransit { provider: Provider::OpenStreetMap, routes, travel: Vec::new(), stops });
    }
    let routes: Vec<StreetRoute> = street
        .routes
        .iter()
        .filter_map(|r| {
            let source = sources.get(r.source as usize)?;
            let per_hour = |departures: &Option<Vec<[u32; 6]>>, season: usize| {
                let counts = departures.as_ref().and_then(|seasons| seasons.get(season)).copied().unwrap_or_default();
                std::array::from_fn(|i| Period::ALL[i].buses_per_hour(counts[i]))
            };
            let (forward, backward) = either(r.forward.is_some(), r.backward.is_some());
            let buses_per_hour = source.season.map(|season| {
                let (one, other) = (per_hour(&r.forward, season), per_hour(&r.backward, season));
                if turned { (other, one) } else { (one, other) }
            });
            Some(StreetRoute {
                id: r.id.clone(),
                reference: r.short_name.clone(),
                name: r.long_name.clone(),
                agency: r.agency.clone(),
                forward,
                backward,
                buses_per_hour,
                source: Some(source.feed.clone()),
            })
        })
        .collect();
    let travel = street
        .travel
        .iter()
        .filter_map(|t| {
            let source = sources.get(t.source as usize)?;
            (source.season == Some(t.season as usize)).then(|| Travel { forward: t.forward != turned, seconds: t.seconds, source: source.feed.clone() })
        })
        .collect();
    // a feed may have only stops to say something of: then there are no routes and no travel time
    if routes.is_empty() && stops.is_empty() {
        return None;
    }
    Some(StreetTransit { provider: Provider::Feed, routes, travel, stops })
}

/// Where a line is nearest a point.
struct Nearest {
    distance: f64,
    /// How far along the line, in metres.
    along: f64,
    /// The direction of the line there, not of unit length; zero for a line of one point.
    direction: Xy,
}

fn nearest(line: &[Xy], p: Xy) -> Option<Nearest> {
    let first = *line.first()?;
    let mut found = Nearest { distance: (p.0 - first.0).hypot(p.1 - first.1), along: 0.0, direction: (0.0, 0.0) };
    let mut walked = 0.0;
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy);
        let t = if length > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (length * length)).clamp(0.0, 1.0) } else { 0.0 };
        let distance = (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy);
        // the first segment gives the direction even where the first point is as near
        if length > 0.0 && (distance < found.distance || found.direction == (0.0, 0.0)) {
            found = Nearest { distance, along: walked + t * length, direction: (dx, dy) };
        }
        walked += length;
    }
    Some(found)
}

fn length(line: &[Xy]) -> f64 {
    line.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum()
}

/// How far along `line` its point nearest `p` is, in metres.
fn along(line: &[Xy], p: Option<&Xy>) -> f64 {
    p.and_then(|&p| nearest(line, p)).map_or(0.0, |n| n.along)
}

/// How far along `road` its point nearest `at` is (metres in the network's frame), as a share of its length from
/// `edge.from`: 0 at that end, 1 at `edge.to`.
pub fn share_along(road: &Road, at: (f64, f64)) -> f64 {
    let line: Vec<Xy> = road.points.iter().map(|p| (p.x_m(), p.y_m())).collect();
    let whole = length(&line);
    if whole > 0.0 { along(&line, Some(&at)) / whole } else { 0.0 }
}

/// Whether `at` lies past either end of `road`, as a stop of the stored street beyond where the road is cut does.
pub fn past_an_end(road: &Road, at: (f64, f64)) -> bool {
    // a road that ends where it starts has no end to be past
    if road.edge.from == road.edge.to {
        return false;
    }
    let line: Vec<Xy> = road.points.iter().map(|p| (p.x_m(), p.y_m())).collect();
    let Some(found) = nearest(&line, at) else { return false };
    // the nearest point of the line is one of its ends
    found.along <= 0.0 && past_the_first(line.iter().copied(), at) || found.along >= length(&line) && past_the_first(line.iter().rev().copied(), at)
}

/// Whether `at` is further than `PAST_END_M` past the first of `points`, along the way to it from the next point
/// apart from it, whatever it is to the side.
fn past_the_first(mut points: impl Iterator<Item = Xy>, at: Xy) -> bool {
    let Some(end) = points.next() else { return false };
    points.find(|&p| p != end).is_some_and(|inner| {
        let (dx, dy) = (end.0 - inner.0, end.1 - inner.1);
        ((at.0 - end.0) * dx + (at.1 - end.1) * dy) / dx.hypot(dy) > PAST_END_M
    })
}

/// Whether a road runs along a stored line, not merely ends near it: its two ends are apart along the line by half of
/// the shorter of the two, at least. A road just past the line's end, or across it, has them at about one place. Round
/// a closed line the distance between them says nothing, so there any road does.
fn runs_along(road: &[Xy], line: &[Xy], closed: bool) -> bool {
    closed || (along(line, road.last()) - along(line, road.first())).abs() >= length(road).min(length(line)) / 2.0
}

/// The point `metres` along a line, its last point when the line is shorter; none for a line with no points.
fn point_at(line: impl Iterator<Item = Xy>, metres: f64) -> Option<Xy> {
    let mut line = line;
    let mut at = line.next()?;
    let mut left = metres;
    for next in line {
        let length = (next.0 - at.0).hypot(next.1 - at.1);
        if length >= left && length > 0.0 {
            let t = left / length;
            return Some((at.0 + t * (next.0 - at.0), at.1 + t * (next.1 - at.1)));
        }
        left -= length;
        at = next;
    }
    Some(at)
}

/// The point halfway along a line.
fn middle(line: &[Xy]) -> Option<Xy> {
    point_at(line.iter().copied(), length(line) / 2.0)
}

/// Whether a road runs against a stored line it lies along: its two ends come in the other order along it. Round a
/// closed line that order says nothing, so there the directions of the two at the road's middle do.
fn runs_against(road: &[Xy], line: &[Xy], closed: bool) -> bool {
    let (first, last) = (along(line, road.first()), along(line, road.last()));
    if !closed && first != last {
        return first > last;
    }
    let half = length(road) / 2.0;
    let before = point_at(road.iter().copied(), half - 0.5);
    let after = point_at(road.iter().copied(), half + 0.5);
    let (Some(before), Some(after), Some(there)) = (before, after, middle(road).and_then(|m| nearest(line, m))) else { return false };
    (after.0 - before.0) * there.direction.0 + (after.1 - before.1) * there.direction.1 < 0.0
}

/// From the junction `node` a little way out along the road.
fn heading(road: &Road, node: NodeId) -> Xy {
    let points = road.points.iter().map(|p| (p.x_m(), p.y_m()));
    let (end, out) = if road.edge.from == node {
        (points.clone().next(), point_at(points, HEADING_M))
    } else {
        (points.clone().next_back(), point_at(points.rev(), HEADING_M))
    };
    match (end, out) {
        (Some(end), Some(out)) => (out.0 - end.0, out.1 - end.1),
        _ => (0.0, 0.0),
    }
}

/// Whether the road's facts have the route (its id and feed) running towards `node` (`arriving`) or away from it. A
/// road whose facts have no feed's routes may be either.
fn carries(road: &Road, streets: &BTreeMap<RoadId, StreetTransit>, node: NodeId, arriving: bool, (id, feed): (&str, &FeedRef)) -> bool {
    let Some(street) = streets.get(&road.edge.id).filter(|s| s.provider == Provider::Feed && !s.routes.is_empty()) else { return true };
    let (ends_here, starts_here) = (road.edge.to == node, road.edge.from == node);
    street.routes.iter().any(|r| {
        r.id == id
            && r.source.as_ref() == Some(feed)
            && if arriving { ends_here && r.forward || starts_here && r.backward } else { starts_here && r.forward || ends_here && r.backward }
    })
}

/// The turn from arriving by `from` to leaving by `to`, as the geometry has it.
fn turn(from: &Road, to: &Road, node: NodeId) -> TurnKind {
    let (a, b) = (heading(from, node), heading(to, node));
    let a = (-a.0, -a.1);
    let degrees = (a.0 * b.1 - a.1 * b.0).atan2(a.0 * b.0 + a.1 * b.1).to_degrees();
    match degrees {
        d if d.abs() < STRAIGHT_DEGREES => TurnKind::Straight,
        d if d.abs() > U_TURN_DEGREES => TurnKind::UTurn,
        d if d > 0.0 => TurnKind::Left,
        _ => TurnKind::Right,
    }
}

/// Whether going towards `node` (`arriving`) or away from it along `road` can be going `forward` along its stored
/// street's line, which the road runs against when `turned`. A road that starts and ends at the node goes both ways.
fn goes(road: &Road, turned: bool, node: NodeId, arriving: bool, forward: bool) -> bool {
    let (ends_here, starts_here) = (road.edge.to == node, road.edge.from == node);
    // along the road from `edge.from` to `edge.to`, and the other way
    let (along, against) = if arriving { (ends_here, starts_here) } else { (starts_here, ends_here) };
    along && forward != turned || against && forward == turned
}

/// The roads of `arms` made from one of `ways` that the passage can go by (`goes`): of those, the ones the route's
/// direction allows, or all where it allows none.
fn candidates<'a>(arms: &[&'a Road], ways: &[i64], goes: impl Fn(&Road) -> bool, carries: impl Fn(&Road) -> bool) -> Vec<&'a Road> {
    let mut found: Vec<&Road> = arms.iter().copied().filter(|road| ways.iter().any(|&w| road.has_way(w)) && goes(road)).collect();
    if found.iter().any(|road| carries(road)) {
        found.retain(|road| carries(road));
    }
    found
}

/// The ways through the junction a passage stands for: a pair of roads for each that its turn and the way it runs along
/// each road allow. A version 1 passage, with no departures, does not say which way, so it can stand for two, as going
/// straight along one way in both directions does; a road that took no stored street may be run either way. Where no
/// pair makes the turn by its lines, those with a road too short for its line to say (`MIN_HEADING_M`), if each road has
/// one partner among them. Where
/// no pair makes the turn, one pair with whichever road is certain; only a U-turn leaves by the road it arrived by.
fn roads_of(
    arms: &[&Road],
    streets: &BTreeMap<RoadId, StreetTransit>,
    turned: &BTreeMap<RoadId, bool>,
    node: NodeId,
    passage: &Passage,
    feed: &FeedRef,
) -> Vec<(Option<RoadId>, Option<RoadId>)> {
    let route = (passage.route.as_str(), feed);
    // only a passage with departures says which way it runs
    let says = !passage.departures.is_empty();
    let goes_by =
        |road: &Road, arriving: bool, forward: bool| !says || turned.get(&road.edge.id).is_none_or(|&turned| goes(road, turned, node, arriving, forward));
    let from = candidates(arms, &passage.from_ways, |road| goes_by(road, true, passage.from_forward), |road| carries(road, streets, node, true, route));
    let to = candidates(arms, &passage.to_ways, |road| goes_by(road, false, passage.to_forward), |road| carries(road, streets, node, false, route));
    let pairs_where = |allowed: &dyn Fn(&Road, &Road) -> bool| -> Vec<(Option<RoadId>, Option<RoadId>)> {
        from.iter().flat_map(|&f| to.iter().map(move |&t| (f, t))).filter(|&(f, t)| allowed(f, t)).map(|(f, t)| (Some(f.edge.id), Some(t.edge.id))).collect()
    };
    let mut pairs = pairs_where(&|f, t| turn(f, t, node) == passage.turn);
    if pairs.is_empty() {
        // The matcher takes no direction from an arm too short to give one, so neither can the turn rule out its pair.
        let short = |road: &Road| road.length_m() < MIN_HEADING_M;
        pairs = pairs_where(&|f, t| (short(f) || short(t)) && (passage.turn == TurnKind::UTurn || f.edge.id != t.edge.id));
        // nothing tells two partners of one arm apart
        if pairs.iter().enumerate().any(|(i, a)| pairs[..i].iter().any(|b| a.0 == b.0 || a.1 == b.1)) {
            pairs.clear();
        }
    }
    if !pairs.is_empty() {
        return pairs;
    }
    let only = |roads: &[&Road]| if let [road] = roads { Some(road.edge.id) } else { None };
    let from = only(&from);
    let to = only(&to).filter(|&to| passage.turn == TurnKind::UTurn || from != Some(to));
    vec![(from, to)]
}

/// Buses per hour of a passage in its source's season; none when it has no departures or the source no season.
fn passage_buses(passage: &Passage, source: &Source) -> Option<[f64; 6]> {
    if passage.departures.is_empty() {
        return None;
    }
    let counts = passage.departures.get(source.season?).copied().unwrap_or_default();
    Some(std::array::from_fn(|i| Period::ALL[i].buses_per_hour(counts[i])))
}

/// Whether two entries are one route's same way through.
fn same_way(a: &JunctionRoute, b: &JunctionRoute) -> bool {
    (&a.source, &a.id, a.turn, a.from, a.to) == (&b.source, &b.id, b.turn, b.from, b.to)
}

/// Adds a way through to `routes`; where the same route already takes it, `combine` makes one figure of the two, period
/// by period.
fn add_route(routes: &mut Vec<JunctionRoute>, route: JunctionRoute, combine: fn(f64, f64) -> f64) {
    match routes.iter_mut().find(|r| same_way(r, &route)) {
        Some(found) => {
            found.buses_per_hour = match (found.buses_per_hour, route.buses_per_hour) {
                (Some(a), Some(b)) => Some(std::array::from_fn(|i| combine(a[i], b[i]))),
                (a, b) => a.or(b),
            }
        }
        None => routes.push(route),
    }
}

fn junctions(
    network: &Network,
    facts: &UnitFacts,
    sources: &[Source],
    streets: &BTreeMap<RoadId, StreetTransit>,
    turned: &BTreeMap<RoadId, bool>,
) -> BTreeMap<NodeId, JunctionTransit> {
    let by_node: BTreeMap<i64, &JunctionFacts> = facts.junctions.iter().map(|j| (j.node, j)).collect();
    // a passage has no number of its own: the streets' routes say it
    let named: BTreeMap<(u32, &str), (&str, &str)> =
        facts.streets.iter().flat_map(|s| &s.routes).map(|r| ((r.source, r.id.as_str()), (r.short_name.as_str(), r.agency.as_str()))).collect();
    let mut arms: BTreeMap<NodeId, Vec<&Road>> = BTreeMap::new();
    for road in &network.roads {
        arms.entry(road.edge.from).or_default().push(road);
        if road.edge.to != road.edge.from {
            arms.entry(road.edge.to).or_default().push(road);
        }
    }

    network
        .junctions
        .iter()
        .filter_map(|junction| {
            // a junction of the network may stand for several OpenStreetMap nodes
            let stored: Vec<&JunctionFacts> = junction.provenance.nodes().filter_map(|n| by_node.get(&n.id).copied()).collect();
            let arms = arms.get(&junction.id).map_or(&[][..], Vec::as_slice);
            let fed = stored.iter().any(|j| !j.routes.is_empty());
            let mut routes: Vec<JunctionRoute> = Vec::new();
            // ways through that buses going different ways cannot be told apart on: they have no figure
            let mut untold: Vec<JunctionRoute> = Vec::new();
            for facts_here in stored {
                // the passages of one node that take one way through are different buses, so they add up; two nodes of one
                // junction see the same buses pass, so the most of either is taken
                let mut here: Vec<JunctionRoute> = Vec::new();
                // the way along each road of the first passage to take a way through by a road with no stored street
                let mut first: Vec<(JunctionRoute, (bool, bool))> = Vec::new();
                if fed {
                    for passage in &facts_here.routes {
                        let Some(source) = sources.get(passage.source as usize) else { continue };
                        let (reference, agency) = named.get(&(passage.source, passage.route.as_str())).copied().unwrap_or_default();
                        for (from, to) in roads_of(arms, streets, turned, junction.id, passage, &source.feed) {
                            let route = JunctionRoute {
                                id: passage.route.clone(),
                                reference: reference.to_owned(),
                                agency: agency.to_owned(),
                                turn: Some(passage.turn),
                                from,
                                to,
                                buses_per_hour: passage_buses(passage, source),
                                source: Some(source.feed.clone()),
                            };
                            // such a road was not filtered by the way the passage runs, so another way may be here too
                            if [from, to].into_iter().flatten().any(|road| !turned.contains_key(&road)) {
                                let ran = (passage.from_forward, passage.to_forward);
                                match first.iter().find(|(r, _)| same_way(r, &route)) {
                                    Some(&(_, before)) if before != ran => untold.push(route.clone()),
                                    Some(_) => {}
                                    None => first.push((route.clone(), ran)),
                                }
                            }
                            add_route(&mut here, route, |a, b| a + b);
                        }
                    }
                } else {
                    for route in &facts_here.osm {
                        let (id, reference) = (route.id.to_string(), route.reference.clone());
                        let route =
                            JunctionRoute { id, reference, agency: String::new(), turn: None, from: None, to: None, buses_per_hour: None, source: None };
                        add_route(&mut here, route, f64::max);
                    }
                }
                for route in here {
                    add_route(&mut routes, route, f64::max);
                }
            }
            for route in routes.iter_mut().filter(|r| untold.iter().any(|u| same_way(u, r))) {
                route.buses_per_hour = None;
            }
            let provider = if fed { Provider::Feed } else { Provider::OpenStreetMap };
            (!routes.is_empty()).then_some((junction.id, JunctionTransit { provider, routes }))
        })
        .collect()
}
