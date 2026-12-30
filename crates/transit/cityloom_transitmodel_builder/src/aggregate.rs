//! What the schedules say of each street and junction of a unit: the feeds' patterns matched to its roads, their
//! departures and travel times summed up, and OpenStreetMap's routes where no feed has any. No I/O, and no position is
//! logged.
use std::collections::{BTreeMap, BTreeSet};

use cityloom_streetsmodel::{Direction, Frame, Network, NodeId, RoadId};
use cityloom_transitmodel::{
    BusRoutes, JunctionFacts, OsmPassage, OsmRoute, Passage, Period, Route, RouteFacts, SeasonDates, ServicePattern, Source, Stop, StopFacts, StreetFacts,
    TransitNetwork, TravelTime, TurnKind, UnitFacts,
};
use time::Date;

use crate::matching::{Matcher, PatternMatch, Turn};

mod ground;
mod travel;

use ground::Ground;
use travel::Samples;

/// Two patterns that run no more than this much of a street together only meet there: a shape is matched every 10 m,
/// and those of the two ends of a line often reach a little past each other where they meet.
const MEET_M: f64 = 10.0;
/// A part that stops this near the end of a street reaches it.
const SAME_END_M: f64 = 0.5;

/// The kept schedule of one feed's version.
#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    pub feed: String,
    pub version: String,
    pub fetched: Date,
    pub network: TransitNetwork,
}

/// A piece of the street network to compute facts for.
#[derive(Debug, Clone, Copy)]
pub struct Unit<'a> {
    pub network: &'a Network,
    pub bus_routes: &'a BusRoutes,
    pub frame: Frame,
    /// What the unit owns; `None`: all of it.
    pub core: Option<Frame>,
}

/// The facts of the streets and junctions `unit` owns. The sources are the feeds that say something of one of them, in
/// order of feed id, and every list is sorted, so that the same input gives the same facts.
pub fn unit_facts(unit: &Unit<'_>, schedules: &[Schedule]) -> UnitFacts {
    let ground = Ground::new(unit);
    let matcher = Matcher::new(unit.network, unit.frame);
    let mut schedules: Vec<&Schedule> = schedules.iter().collect();
    schedules.sort_by(|a, b| (&a.feed, &a.version).cmp(&(&b.feed, &b.version)));

    let mut found = Found::default();
    let mut sources = Vec::new();
    for schedule in schedules {
        // a feed that says nothing of the unit leaves its index to the next one
        if found.add(&ground, &matcher, sources.len() as u32, schedule) {
            sources.push(source(schedule));
        }
    }
    found.facts(&ground, sources)
}

fn source(schedule: &Schedule) -> Source {
    Source {
        feed: schedule.feed.clone(),
        version: schedule.version.clone(),
        fetched: schedule.fetched.to_string(),
        agencies: schedule.network.agencies.iter().map(|a| a.name.clone()).collect(),
        seasons: schedule.network.seasons.iter().map(|s| SeasonDates { start: s.start.to_string(), end: s.end.to_string() }).collect(),
    }
}

/// What has been found of one street.
#[derive(Default)]
struct Street {
    /// By source and route id.
    routes: BTreeMap<(u32, String), RouteFacts>,
    /// By source, direction and season.
    travel: BTreeMap<(u32, bool, u32), Samples>,
    /// By source, stop id and direction.
    stops: BTreeMap<(u32, String, bool), StopFacts>,
}

/// A pattern on a street travelled one way: the parts of the street it runs, and its departures.
struct Covering<'a> {
    parts: Vec<(f64, f64)>,
    departures: &'a [[u32; 6]],
}

/// The streets a route's patterns run, by street and way.
type Coverings<'a> = BTreeMap<(RoadId, bool), Vec<Covering<'a>>>;

/// Adds what a pattern runs of the unit's streets, however often it passes.
fn cover<'a>(coverings: &mut Coverings<'a>, ground: &Ground, pattern: &'a ServicePattern, matches: &[PatternMatch]) {
    let mut run: BTreeMap<(RoadId, bool), Vec<(f64, f64)>> = BTreeMap::new();
    for step in matches.iter().flat_map(|m| &m.steps) {
        let Some(road) = ground.street(step.road) else { continue };
        // a part that ends inside the street is drawn in, so that patterns which only meet there are not summed
        let (from, to) = step.span_m;
        let inner_from = if from > SAME_END_M { from + MEET_M / 2.0 } else { from };
        let inner_to = if to < road.length_m() - SAME_END_M { to - MEET_M / 2.0 } else { to };
        let part = if inner_from <= inner_to { (inner_from, inner_to) } else { ((from + to) / 2.0, (from + to) / 2.0) };
        run.entry((step.road, step.forward)).or_default().push(part);
    }
    for (way, parts) in run {
        coverings.entry(way).or_default().push(Covering { parts, departures: &pattern.departures });
    }
}

/// Adds a pattern's departures to a sum, by season and period; a season the sum does not have yet starts at zero.
fn add_departures(sum: &mut Vec<[u32; 6]>, departures: &[[u32; 6]]) {
    sum.resize(sum.len().max(departures.len()), [0; Period::ALL.len()]);
    for (sum, departures) in sum.iter_mut().zip(departures) {
        for (sum, &departures) in sum.iter_mut().zip(departures) {
            *sum = sum.saturating_add(departures);
        }
    }
}

/// The departures that pass the busiest point of a street, by season and period: those of the patterns that run there.
/// Each period has its own busiest point.
fn passing(coverings: &[Covering<'_>], seasons: usize) -> Vec<[u32; 6]> {
    let mut most = vec![[0_u32; Period::ALL.len()]; seasons];
    // the most patterns run together where one of their parts starts
    for &(point, _) in coverings.iter().flat_map(|c| &c.parts) {
        let mut here = vec![[0_u32; Period::ALL.len()]; seasons];
        for covering in coverings.iter().filter(|c| c.parts.iter().any(|&(from, to)| (from..=to).contains(&point))) {
            add_departures(&mut here, covering.departures);
        }
        for (most, here) in most.iter_mut().zip(here) {
            for (most, here) in most.iter_mut().zip(here) {
                *most = (*most).max(here);
            }
        }
    }
    most
}

/// A passage in the order it is listed: source, route, the ways from and to, the turn, and whether it runs forward
/// along the road it comes from and along the one it goes to.
type PassageKey = (u32, String, Vec<i64>, Vec<i64>, TurnKind, bool, bool);

/// What the schedules have said so far of what the unit owns.
#[derive(Default)]
struct Found {
    streets: BTreeMap<RoadId, Street>,
    /// By the junction's OpenStreetMap node, which more than one junction of the network may stand for.
    /// The departures of each passage, by season.
    junctions: BTreeMap<i64, BTreeMap<PassageKey, Vec<[u32; 6]>>>,
}

impl Found {
    /// Adds what a schedule says, as source `source`; whether it says anything.
    fn add(&mut self, ground: &Ground, matcher: &Matcher, source: u32, schedule: &Schedule) -> bool {
        let network = &schedule.network;
        let mut said = false;
        for route in &network.routes {
            let mut coverings = Coverings::new();
            for pattern in &route.patterns {
                let matches: Vec<PatternMatch> =
                    ground.cut(pattern, &network.stops).iter().map(|run| matcher.match_pattern(run, &network.stops, &BTreeMap::new())).collect();
                if matches.is_empty() {
                    continue;
                }
                cover(&mut coverings, ground, pattern, &matches);
                said |= self.add_passages(ground, source, route, pattern, &matches);
                said |= self.add_stops(ground, source, route, &network.stops, &matches);
                for (road, forward, season, samples) in travel::of_pattern(ground, network, pattern, &matches) {
                    self.streets.entry(road).or_default().travel.entry((source, forward, season)).or_default().add(samples);
                }
            }
            said |= self.add_route(source, network, route, &coverings);
        }
        said
    }

    /// Counts a route's departures on each street it runs, each way.
    fn add_route(&mut self, source: u32, network: &TransitNetwork, route: &Route, coverings: &Coverings<'_>) -> bool {
        for (&(road, forward), on_way) in coverings {
            let facts = self.streets.entry(road).or_default().routes.entry((source, route.id.clone())).or_insert_with(|| RouteFacts {
                source,
                id: route.id.clone(),
                short_name: route.short_name.clone(),
                long_name: route.long_name.clone(),
                agency: network.agencies.iter().find(|a| a.id == route.agency_id).map_or_else(String::new, |a| a.name.clone()),
                forward: None,
                backward: None,
            });
            let counts = if forward { &mut facts.forward } else { &mut facts.backward };
            *counts = Some(passing(on_way, network.seasons.len()));
        }
        !coverings.is_empty()
    }

    /// Notes each junction a pattern comes through from one street to the next, and adds its departures to each such
    /// passage once, however often it passes.
    fn add_passages(&mut self, ground: &Ground, source: u32, route: &Route, pattern: &ServicePattern, matches: &[PatternMatch]) -> bool {
        let mut passed: BTreeSet<(i64, PassageKey)> = BTreeSet::new();
        for steps in matches.iter().flat_map(|m| m.steps.windows(2)) {
            let Some((node, turn)) = steps[1].entered else { continue };
            let Some(node) = ground.junction(node) else { continue };
            let turn = match turn {
                Turn::Straight => TurnKind::Straight,
                Turn::Left => TurnKind::Left,
                Turn::Right => TurnKind::Right,
                Turn::UTurn => TurnKind::UTurn,
            };
            let [from, to] = [&steps[0], &steps[1]];
            passed.insert((node, (source, route.id.clone(), ground.ways(from.road), ground.ways(to.road), turn, from.forward, to.forward)));
        }
        let said = !passed.is_empty();
        for (node, key) in passed {
            add_departures(self.junctions.entry(node).or_default().entry(key).or_default(), &pattern.departures);
        }
        said
    }

    /// Notes each stop on the street it is matched to, with the way the pattern serves it.
    fn add_stops(&mut self, ground: &Ground, source: u32, route: &Route, stops: &[Stop], matches: &[PatternMatch]) -> bool {
        let mut said = false;
        for matched in matches.iter().flat_map(|m| &m.stops) {
            let Some(road) = ground.street(matched.road) else { continue };
            let Some(stop) = ground::stop(stops, &matched.stop_id) else { continue };
            let ways: BTreeSet<bool> = matches.iter().flat_map(|m| &m.steps).filter(|s| s.road == matched.road).map(|s| s.forward).collect();
            // the match says on which side of the way of travel the stop is, so where the street is run both ways, or
            // by no step, the side of the street it stands on says which way that is
            let forward = match (ways.first(), ways.len()) {
                (Some(&forward), 1) => forward,
                _ => ground.serves_forward(road, stop, matched.side),
            };
            let street = self.streets.entry(matched.road).or_default();
            let facts = street.stops.entry((source, stop.id.clone(), forward)).or_insert_with(|| {
                let [lon, lat] = [stop.lon, stop.lat].map(ground::five_decimals);
                StopFacts { source, id: stop.id.clone(), name: stop.name.clone(), forward, lon, lat, routes: Vec::new() }
            });
            if let Err(at) = facts.routes.binary_search(&route.id) {
                facts.routes.insert(at, route.id.clone());
            }
            said = true;
        }
        said
    }

    /// The facts, with OpenStreetMap's routes where no feed has any.
    fn facts(mut self, ground: &Ground, sources: Vec<Source>) -> UnitFacts {
        let mut streets: Vec<StreetFacts> = ground
            .streets()
            .filter_map(|road| {
                let found = self.streets.remove(&road.edge.id).unwrap_or_default();
                let osm = if found.routes.is_empty() { osm_routes(ground.bus_routes, road.edge.id) } else { Vec::new() };
                let travel = found
                    .travel
                    .into_iter()
                    .map(|((source, forward, season), samples)| TravelTime { source, forward, season, seconds: samples.medians() })
                    .collect();
                let stops: Vec<StopFacts> = found.stops.into_values().collect();
                let routes: Vec<RouteFacts> = found.routes.into_values().collect();
                (!routes.is_empty() || !stops.is_empty() || !osm.is_empty()).then(|| StreetFacts {
                    ways: ground.ways(road.edge.id),
                    line: ground.line(road),
                    routes,
                    travel,
                    stops,
                    osm,
                })
            })
            .collect();
        streets
            .sort_by(|a, b| a.ways.cmp(&b.ways).then_with(|| a.line.iter().flatten().map(|v| v.to_bits()).cmp(b.line.iter().flatten().map(|v| v.to_bits()))));

        let mut nodes: BTreeMap<i64, Vec<NodeId>> = BTreeMap::new();
        for (id, node) in ground.junctions() {
            nodes.entry(node).or_default().push(id);
        }
        let junctions: Vec<JunctionFacts> = nodes
            .into_iter()
            .filter_map(|(node, ids)| {
                let routes: Vec<Passage> = self
                    .junctions
                    .remove(&node)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|((source, route, from_ways, to_ways, turn, from_forward, to_forward), departures)| Passage {
                        source,
                        route,
                        from_ways,
                        to_ways,
                        turn,
                        from_forward,
                        to_forward,
                        departures,
                    })
                    .collect();
                let osm = if routes.is_empty() { osm_passages(ground.bus_routes, &ids) } else { Vec::new() };
                (!routes.is_empty() || !osm.is_empty()).then_some(JunctionFacts { node, routes, osm })
            })
            .collect();
        UnitFacts { sources, streets, junctions }
    }
}

/// OpenStreetMap's routes along a road, each once, in order of id. The road's line is stored as the road runs, so
/// forward means the same for both.
fn osm_routes(bus_routes: &BusRoutes, road: RoadId) -> Vec<OsmRoute> {
    let mut routes: BTreeMap<i64, OsmRoute> = BTreeMap::new();
    for used in bus_routes.on_road(road) {
        let Some(route) = bus_routes.route(used.route) else { continue };
        let entry = routes.entry(route.id).or_insert_with(|| OsmRoute {
            id: route.id,
            reference: route.reference.clone().unwrap_or_default(),
            name: route.name.clone().unwrap_or_default(),
            operator: route.operator.clone().unwrap_or_default(),
            forward: false,
            backward: false,
        });
        entry.forward |= used.travel != Some(Direction::Backward);
        entry.backward |= used.travel != Some(Direction::Forward);
    }
    routes.into_values().collect()
}

/// OpenStreetMap's routes through the junctions of one node, each once, in order of id.
fn osm_passages(bus_routes: &BusRoutes, junctions: &[NodeId]) -> Vec<OsmPassage> {
    let ids: BTreeSet<i64> = junctions.iter().flat_map(|&junction| bus_routes.at_junction(junction)).copied().collect();
    ids.into_iter()
        .filter_map(|id| bus_routes.route(id))
        .map(|route| OsmPassage { id: route.id, reference: route.reference.clone().unwrap_or_default() })
        .collect()
}

#[cfg(test)]
mod tests;
