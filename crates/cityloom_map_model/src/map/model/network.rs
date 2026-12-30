//! The network-level design checks: findings that span the loaded streets and no single place can show, read from
//! `NetworkRead` (plain data about each street and junction) and judged here with no DOM, signals or I/O. Every
//! finding says which rule it failed (as `Said` data, worded by the view), which places it concerns and how serious it is.
//!
//! Every built-in figure is a placeholder, UNVERIFIED against a design manual (TAC GDG, MTQ Tome I, NACTO); a standards
//! profile can set each of them (`Check::fields`).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::city::model::{EndRead, NetworkRead, NodeRead, StopRead, StreetRead};
use crate::standards::model::{Field, access_lane_mm, figure_count, figure_mm, set_apart};
use cityloom_util_design_model::sources::{Confidence, citation};
use cityloom_util_text_model::i18n::Args;
use cityloom_util_text_model::said::{Arg, Said};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Cycling,
    Access,
    Crossings,
    Lanes,
    Transit,
    Walking,
    /// Each transit route's transit lanes; looks at the routes, where the others look at the network alone.
    Routes,
    /// Each transit route's stops: in the timetable, in CityLoom, and what they lack.
    RouteStops,
}

impl Check {
    pub const ALL: [Check; 8] =
        [Check::Cycling, Check::Access, Check::Crossings, Check::Lanes, Check::Transit, Check::Walking, Check::Routes, Check::RouteStops];

    /// The rule's id in the sources registry. Prefixed, since the street and junction checks share one namespace and
    /// `access` is a street check already.
    pub fn rule(self) -> &'static str {
        match self {
            Check::Cycling => "net-cycling",
            Check::Access => "net-access",
            Check::Crossings => "net-crossings",
            Check::Lanes => "net-lanes",
            Check::Transit => "net-transit",
            Check::Walking => "net-walking",
            Check::Routes => "net-routes",
            Check::RouteStops => "net-route-stops",
        }
    }

    /// The figures of the standards profile the rule reads (`standards::model::set_apart` says which the profile in force
    /// sets apart). No network rule has a sources entry yet
    /// (`every_network_check_has_its_own_registry_id_that_no_street_check_uses_and_is_a_placeholder_for_now` fails on
    /// the first), so the report cites none of them and only the page marks the profile's figure.
    pub fn fields(self) -> &'static [Field] {
        match self {
            Check::Access => &[Field::AccessLane],
            Check::Crossings => &[Field::CrossingWidth],
            Check::Lanes => &[Field::LaneStep],
            Check::Walking => &[Field::BlockLength],
            Check::Cycling | Check::Transit | Check::Routes | Check::RouteStops => &[],
        }
    }

    /// The rule's name, for an element id; and the message `net-rule-<id>` that words it.
    pub fn id(self) -> &'static str {
        match self {
            Check::Cycling => "cycling",
            Check::Access => "access",
            Check::Crossings => "crossings",
            Check::Lanes => "lanes",
            Check::Transit => "transit",
            Check::Walking => "walking",
            Check::Routes => "routes",
            Check::RouteStops => "route-stops",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// The network breaks the rule.
    Problem,
    /// Worth a look: the rule may be met some other way.
    Notice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    Street,
    Junction,
}

/// A place a finding concerns, named as the notes name it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub kind: PlaceKind,
    pub uid: u32,
    pub name: Said,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NetworkFinding {
    pub rule: Check,
    pub severity: Severity,
    /// Why the rule fails here.
    pub said: Said,
    pub places: Vec<Place>,
}

/// A street a transit route runs along, one way: forward is from the street's first end to its last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RouteRun {
    pub street: u32,
    pub forward: bool,
}

/// A transit route as far as the checks need it: what it is called and where it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteRead {
    /// The number or letters riders know it by.
    pub name: String,
    pub agency: String,
    pub runs: Vec<RouteRun>,
    /// The turns the route makes, street to street, where they are known: without them a run leads to any run of the
    /// same read that starts where it ends.
    pub turns: Vec<(u32, u32)>,
    /// Where the timetable stops the route; empty where only OpenStreetMap maps it.
    pub stops: Vec<RouteStop>,
}

/// A stop the timetable gives a route, placed on a street.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteStop {
    pub street: u32,
    /// The way along the street the route is served.
    pub forward: bool,
    /// How far from the street's first node the feed puts it.
    pub at_mm: i32,
    pub name: String,
}

/// One stop of a route's line, in the order the route passes them.
#[derive(Clone, Debug, PartialEq)]
pub struct LineStop {
    pub street: u32,
    /// The timetable's name for it, or CityLoom's where there is no timetable stop.
    pub name: String,
    /// The name of the CityLoom stop it is matched to (empty when that has none), or none.
    pub cityloom: Option<String>,
    pub shelter: Option<bool>,
    pub short: Option<Said>,
    pub narrow: Option<Said>,
    /// Why it has no boarding area, where it has none.
    pub no_area: Option<Said>,
}

/// How many of a route's stops lack what.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StopTally {
    pub stops: usize,
    pub unmatched: usize,
    pub no_shelter: usize,
    pub short_or_narrow: usize,
}

/// A route's stops as they stand, and the counts now and as imported.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteStops {
    pub name: String,
    pub agency: String,
    pub stops: Vec<LineStop>,
    pub before: StopTally,
    pub after: StopTally,
}

/// How much of one route has a transit lane in the route's direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteCoverage {
    pub name: String,
    pub agency: String,
    /// The route's length on the network's streets, a street run both ways counted twice.
    pub length_mm: i64,
    /// Of that length, how much has a transit lane now, and as imported from OpenStreetMap.
    pub lane_mm: i64,
    pub imported_mm: i64,
}

impl RouteCoverage {
    /// `lane_mm` of the route's length as a whole percentage, rounded down, so that 100 is all of it.
    pub fn percent(&self, lane_mm: i64) -> i64 {
        lane_mm.saturating_mul(100).checked_div(self.length_mm).unwrap_or(0)
    }

    /// The length as the unit formatters take it.
    pub fn length_clamped_mm(&self) -> i32 {
        i32::try_from(self.length_mm).unwrap_or(i32::MAX)
    }
}

/// What the checks found, and what they could not look at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkReport {
    /// Every finding, by check and then by place.
    pub findings: Vec<NetworkFinding>,
    /// How many junctions could not be read (the editor cannot draw them) or have an arm whose street is not in the
    /// network: their crossings are not checked, and that is not the same as nothing found.
    pub unreadable: usize,
    /// Each route on the network, the smallest share with a transit lane first.
    pub routes: Vec<RouteCoverage>,
    /// Each route that stops or passes a stop, by agency and number.
    pub route_stops: Vec<RouteStops>,
}

impl NetworkReport {
    /// Whether `rule` had something to judge: the route check has nothing with no route known, and finding nothing
    /// would read as a pass.
    pub fn judged(&self, rule: Check) -> bool {
        match rule {
            Check::Routes => !self.routes.is_empty(),
            Check::RouteStops => !self.route_stops.is_empty(),
            _ => true,
        }
    }
}

/// Every finding of the checks over the network and the routes on it, by check and then by place.
pub fn check(read: &NetworkRead, routes: &[RouteRead]) -> NetworkReport {
    let ctx = Ctx::new(read);
    let mut findings = cycling(&ctx);
    findings.extend(access(&ctx));
    let (crossing_findings, unreadable) = crossings(&ctx);
    findings.extend(crossing_findings);
    findings.extend(lanes(&ctx));
    findings.extend(transit(&ctx));
    findings.extend(walking(&ctx));
    let routes = merged(&ctx, routes);
    findings.extend(route_breaks(&ctx, &routes));
    let route_stops = route_stops(&ctx, &routes);
    findings.extend(stop_problems(&ctx, &route_stops));
    let routes = coverage(&ctx, &routes);
    NetworkReport { findings, unreadable, routes, route_stops }
}

/// The network indexed for the rules.
struct Ctx<'a> {
    read: &'a NetworkRead,
    /// Per node uid: the street ends that meet there, as (index into `read.streets`, 0 for the street's `a` end or 1 for `b`).
    at: BTreeMap<u32, Vec<(usize, usize)>>,
    /// Index into `read.streets` by street uid.
    street_by_uid: HashMap<u32, usize>,
    /// Index into `read.nodes` by node uid.
    node_by_uid: HashMap<u32, usize>,
}

impl<'a> Ctx<'a> {
    fn new(read: &'a NetworkRead) -> Ctx<'a> {
        let mut at: BTreeMap<u32, Vec<(usize, usize)>> = BTreeMap::new();
        for (i, s) in read.streets.iter().enumerate() {
            at.entry(s.a).or_default().push((i, 0));
            at.entry(s.b).or_default().push((i, 1));
        }
        let street_by_uid = read.streets.iter().enumerate().map(|(i, s)| (s.uid, i)).collect();
        let node_by_uid = read.nodes.iter().enumerate().map(|(i, n)| (n.uid, i)).collect();
        Ctx { read, at, street_by_uid, node_by_uid }
    }

    fn street_place(&self, i: usize) -> Place {
        let s = &self.read.streets[i];
        Place { kind: PlaceKind::Street, uid: s.uid, name: s.name.clone() }
    }

    fn node(&self, uid: u32) -> Option<&NodeRead> {
        self.node_by_uid.get(&uid).map(|&i| &self.read.nodes[i])
    }

    /// The junction at `node` as a place, when it is one.
    fn junction_place(&self, node: u32) -> Option<Place> {
        self.node(node).filter(|n| n.junction).map(|n| Place { kind: PlaceKind::Junction, uid: n.uid, name: n.name.clone() })
    }

    fn end(&self, (i, e): (usize, usize)) -> &EndRead {
        &self.read.streets[i].ends[e]
    }
}

fn count(key: &'static str, n: usize) -> Arg {
    Arg::Said(Box::new(Said::new(key).with("n", Arg::Num(n as i64))))
}

fn name(s: &Said) -> Arg {
    Arg::Said(Box::new(s.clone()))
}

/// The street ends where something runs (`has` is true of its end) and nothing that meets it there does: the
/// lane the street has stops at the node. Plain connections and junctions alike; where a street leaves the map
/// (no other street) there is nothing to join.
fn ends_where_it_stops(ctx: &Ctx, has: impl Fn(&EndRead) -> bool, rule: Check, key: &'static str) -> Vec<NetworkFinding> {
    let mut found = Vec::new();
    for (&node, ends) in &ctx.at {
        if ends.len() < 2 {
            continue;
        }
        for &here in ends {
            if !has(ctx.end(here)) || ends.iter().any(|&other| other != here && has(ctx.end(other))) {
                continue;
            }
            let street = &ctx.read.streets[here.0].called;
            let at = ctx.node(node).map_or(street, |n| &n.name);
            let mut places = vec![ctx.street_place(here.0)];
            places.extend(ctx.junction_place(node));
            found.push(NetworkFinding { rule, severity: Severity::Notice, said: Said::new(key).with("street", name(street)).with("at", name(at)), places });
        }
    }
    found
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Cycling links cut off from the rest of the bike network, and bike lanes that stop at a node.
fn cycling(ctx: &Ctx) -> Vec<NetworkFinding> {
    let streets = &ctx.read.streets;
    let has_bike = |i: usize| streets[i].bike || streets[i].ends.iter().any(|e| e.bike);
    // the streets with a bike lane, joined where both have one at the node they share (so the link and the ends agree)
    let mut parent: Vec<usize> = (0..streets.len()).collect();
    for ends in ctx.at.values() {
        let mut bikes = ends.iter().filter(|&&e| ctx.end(e).bike).map(|&(i, _)| i);
        if let Some(first) = bikes.next() {
            for i in bikes {
                let (a, b) = (root(&mut parent, first), root(&mut parent, i));
                parent[b] = a;
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in (0..streets.len()).filter(|&i| has_bike(i)) {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().push(i);
    }
    let groups: Vec<Vec<usize>> = groups.into_values().collect();
    // the biggest link is the network; the others are cut off from it (the first, on a tie)
    let main = (0..groups.len()).max_by_key(|&g| (groups[g].len(), std::cmp::Reverse(groups[g][0])));
    let mut found: Vec<NetworkFinding> = (0..groups.len())
        .filter(|&g| Some(g) != main)
        .map(|g| NetworkFinding {
            rule: Check::Cycling,
            severity: Severity::Problem,
            said: Said::new("net-cycling-island").with("n", Arg::Num(groups[g].len() as i64)),
            places: groups[g].iter().map(|&i| ctx.street_place(i)).collect(),
        })
        .collect();
    found.extend(ends_where_it_stops(ctx, |e| e.bike, Check::Cycling, "net-cycling-ends"));
    found
}

/// Pedestrian streets that have no unbroken sidewalk run for emergency access. The rule is absolute: a street is
/// judged as it stands, not against how it was first laid out (the places' own checks do that), so an imported street
/// that was never wide enough stays a notice until it is changed.
fn access(ctx: &Ctx) -> Vec<NetworkFinding> {
    ctx.read
        .streets
        .iter()
        .enumerate()
        .filter(|(_, s)| s.pedestrian && !s.walkway_ok)
        .map(|(i, _)| NetworkFinding {
            rule: Check::Access,
            severity: Severity::Notice,
            said: Said::new("net-access-broken").with("need", Arg::Length(access_lane_mm())),
            places: vec![ctx.street_place(i)],
        })
        .collect()
}

/// Arms of a junction that take traffic and have no crossing, or one too wide; and how many junctions could not be
/// looked at.
fn crossings(ctx: &Ctx) -> (Vec<NetworkFinding>, usize) {
    let widest = figure_mm(Field::CrossingWidth);
    let mut found = Vec::new();
    let mut unreadable = 0;
    for node in ctx.read.nodes.iter().filter(|n| n.junction) {
        let mut unknown = node.unreadable;
        for arm in &node.arms {
            let Some(&i) = ctx.street_by_uid.get(&arm.street) else {
                unknown = true;
                continue;
            };
            let s = &ctx.read.streets[i];
            if s.pedestrian || s.freeway {
                continue;
            }
            let (severity, said) = match arm.crossing_mm {
                None => (Severity::Problem, Said::new("net-crossing-missing")),
                Some(w) if w > widest => (Severity::Notice, Said::new("net-crossing-wide").with("width", Arg::Length(w)).with("max", Arg::Length(widest))),
                Some(_) => continue,
            };
            found.push(NetworkFinding {
                rule: Check::Crossings,
                severity,
                said,
                places: vec![ctx.street_place(i), Place { kind: PlaceKind::Junction, uid: node.uid, name: node.name.clone() }],
            });
        }
        unreadable += usize::from(unknown);
    }
    (found, unreadable)
}

/// Two streets that join at a plain connection with lane counts that differ by more than the figure in force allows. A
/// freeway or a pedestrian street is not compared: its lanes are not a choice of the street it joins.
fn lanes(ctx: &Ctx) -> Vec<NetworkFinding> {
    let step = figure_count(Field::LaneStep) as usize;
    let mut found = Vec::new();
    for (&node, ends) in &ctx.at {
        if ctx.node(node).is_some_and(|n| n.junction) {
            continue;
        }
        let [x, y] = ends.as_slice() else { continue };
        let (sx, sy) = (&ctx.read.streets[x.0], &ctx.read.streets[y.0]);
        if x.0 == y.0 || sx.pedestrian || sy.pedestrian || sx.freeway || sy.freeway {
            continue;
        }
        let (from, to) = (ctx.end(*x).lanes, ctx.end(*y).lanes);
        if from.abs_diff(to) > step {
            found.push(NetworkFinding {
                rule: Check::Lanes,
                severity: Severity::Problem,
                said: Said::new("net-lanes-change")
                    .with("a", name(&sx.called))
                    .with("from", count("net-lanes", from))
                    .with("b", name(&sy.called))
                    .with("to", count("net-lanes", to))
                    .with("step", count("net-lanes", step)),
                places: vec![ctx.street_place(x.0), ctx.street_place(y.0)],
            });
        }
    }
    found
}

/// Transit lanes that stop at a node where no other street carries one on.
fn transit(ctx: &Ctx) -> Vec<NetworkFinding> {
    ends_where_it_stops(ctx, |e| e.bus, Check::Transit, "net-transit-break")
}

/// A route's runs on the streets of the network, as (index into `read.streets`, forward), by (agency, name): a line
/// given more than once (each way as a relation of its own) is one route, and each of its runs counts once.
type Lines<'a> = BTreeMap<(&'a str, &'a str), Line<'a>>;

#[derive(Default)]
struct Line<'a> {
    runs: BTreeSet<(usize, bool)>,
    /// Which run goes on to which, found within one read so that the other way's streets do not count.
    leads: BTreeSet<((usize, bool), (usize, bool))>,
    /// The timetable's stops, by (index into `read.streets`, forward, distance from the first node, name).
    stops: BTreeSet<(usize, bool, i32, &'a str)>,
}

fn merged<'a>(ctx: &Ctx, routes: &'a [RouteRead]) -> Lines<'a> {
    let mut lines = Lines::new();
    for route in routes {
        let runs: Vec<(usize, bool)> = route.runs.iter().filter_map(|r| ctx.street_by_uid.get(&r.street).map(|&i| (i, r.forward))).collect();
        if runs.is_empty() {
            continue;
        }
        let line = lines.entry((&route.agency, &route.name)).or_default();
        line.runs.extend(&runs);
        for &from in &runs {
            for &to in &runs {
                let turn = (ctx.read.streets[from.0].uid, ctx.read.streets[to.0].uid);
                if from.0 != to.0 && nodes(ctx, from).1 == nodes(ctx, to).0 && (route.turns.is_empty() || route.turns.contains(&turn)) {
                    line.leads.insert((from, to));
                }
            }
        }
        for stop in &route.stops {
            if let Some(&i) = ctx.street_by_uid.get(&stop.street)
                && let Some(line) = lines.get_mut(&(route.agency.as_str(), route.name.as_str()))
            {
                line.stops.insert((i, stop.forward, stop.at_mm, &stop.name));
            }
        }
    }
    lines
}

fn coverage(ctx: &Ctx, lines: &Lines) -> Vec<RouteCoverage> {
    let mut found: Vec<RouteCoverage> = lines
        .iter()
        .map(|(&(agency, name), Line { runs, .. })| {
            let total = |of: &dyn Fn(&StreetRead, bool) -> i32| runs.iter().map(|&(i, forward)| i64::from(of(&ctx.read.streets[i], forward))).sum::<i64>();
            RouteCoverage {
                name: name.into(),
                agency: agency.into(),
                length_mm: total(&|s, _| s.length_mm),
                lane_mm: total(&|s, forward| s.bus_mm.of(forward)),
                imported_mm: total(&|s, forward| s.bus_imported_mm.of(forward)),
            }
        })
        .collect();
    // by share, compared without dividing; the sort is stable, so equal shares stay by agency and name
    found.sort_by(|a, b| (i128::from(a.lane_mm) * i128::from(b.length_mm)).cmp(&(i128::from(b.lane_mm) * i128::from(a.length_mm))));
    found
}

/// Each place a route arrives in a transit lane and goes on without one: no street it can leave the node by starts
/// with a lane its way.
fn route_breaks(ctx: &Ctx, lines: &Lines) -> Vec<NetworkFinding> {
    let mut found = Vec::new();
    for (&(_, route), Line { runs, leads, .. }) in lines {
        // the finding names no way, so a street whose lane stops partway both ways is said once
        let mut partway = BTreeSet::new();
        for &(i, forward) in runs {
            let street = &ctx.read.streets[i];
            let (node, end) = if forward { (street.b, 1) } else { (street.a, 0) };
            let lane_at = |end: usize| street.ends[end].bus_ways.of(forward);
            let said = |key| Said::new(key).with("route", Arg::Text(route.into())).with("street", name(&street.called));
            let mut find = |said, places| found.push(NetworkFinding { rule: Check::Routes, severity: Severity::Notice, said, places });
            let lane_mm = street.bus_mm.of(forward);
            // a lane that only begins partway has not stopped
            let only_begins = !lane_at(1 - end) && lane_at(end);
            if lane_mm > 0 && lane_mm < street.length_mm && !only_begins && partway.insert(i) {
                find(said("net-routes-partway"), vec![ctx.street_place(i)]);
            }
            if !lane_at(end) {
                continue;
            }
            let onward: Vec<(usize, bool)> = leads.iter().filter(|(from, _)| *from == (i, forward)).map(|&(_, to)| to).collect();
            let lane_goes_on = |&(j, f): &(usize, bool)| ctx.read.streets[j].ends[usize::from(!f)].bus_ways.of(f);
            let Some(&(next, _)) = onward.first().filter(|_| !onward.iter().any(lane_goes_on)) else { continue };
            let at = ctx.node(node).map_or(&street.called, |n| &n.name);
            let mut places = vec![ctx.street_place(i)];
            places.extend(onward.iter().map(|&(j, _)| ctx.street_place(j)));
            places.extend(ctx.junction_place(node));
            find(said("net-routes-break").with("at", name(at)).with("next", name(&ctx.read.streets[next].called)), places);
        }
    }
    found
}

/// How far a feed's point may lie from a CityLoom stop's range and still be that stop.
const STOP_MATCH_MM: i32 = 25_000;

/// The nodes a run starts and ends at.
fn nodes(ctx: &Ctx, (i, forward): (usize, bool)) -> (u32, u32) {
    let s = &ctx.read.streets[i];
    if forward { (s.a, s.b) } else { (s.b, s.a) }
}

/// The runs in the order the route takes them: from a run nothing leads to, on to the run it leads to, and again from
/// the next such start. Runs on a loop with no start follow by street.
fn in_order(line: &Line) -> Vec<(usize, bool)> {
    let starts = line.runs.iter().filter(|r| !line.leads.iter().any(|(_, to)| to == *r));
    let mut ordered = Vec::new();
    let mut seen = BTreeSet::new();
    for &start in starts.chain(line.runs.iter()) {
        let mut next = Some(start);
        while let Some(run) = next.filter(|r| seen.insert(*r)) {
            ordered.push(run);
            next = line.leads.iter().filter(|(from, _)| *from == run).map(|&(_, to)| to).find(|to| !seen.contains(to));
        }
    }
    ordered
}

/// The CityLoom stop of `stops` serving `forward` that is nearest `at_mm`, if near enough.
fn stop_at(stops: &[StopRead], forward: bool, at_mm: i32) -> Option<&StopRead> {
    let away = |s: &StopRead| (s.from_mm - at_mm).max(at_mm - s.to_mm).max(0);
    stops.iter().filter(|s| s.forward == forward && away(s) <= STOP_MATCH_MM).min_by_key(|s| away(s))
}

fn line_stop(street: u32, name: &str, matched: Option<&StopRead>) -> LineStop {
    LineStop {
        street,
        name: name.into(),
        cityloom: matched.map(|s| s.name.clone().unwrap_or_default()),
        shelter: matched.map(|s| s.shelter),
        short: matched.and_then(|s| s.short.clone()),
        narrow: matched.and_then(|s| s.narrow.clone()),
        no_area: matched.and_then(|s| s.no_area.clone()),
    }
}

impl StopTally {
    /// Whether shelters and boarding areas could be judged: not where there are stops and none has a CityLoom stop.
    /// With no stop at all, none lacks anything.
    pub fn judged(&self) -> bool {
        self.stops == 0 || self.unmatched < self.stops
    }
}

/// The stops of one line as `of` gives each street's CityLoom stops: the timetable's where it has some, else the
/// CityLoom stops the route passes.
fn stops_of(ctx: &Ctx, line: &Line, of: impl Fn(&StreetRead) -> &[StopRead]) -> Vec<LineStop> {
    let mut found = Vec::new();
    // and after them the ways a stop is served that no run goes, so that no timetable stop is left out
    let unrun: BTreeSet<(usize, bool)> = line.stops.iter().map(|s| (s.0, s.1)).filter(|way| !line.runs.contains(way)).collect();
    for (i, forward) in in_order(line).into_iter().chain(unrun) {
        let street = &ctx.read.streets[i];
        let mut here: Vec<(i32, LineStop)> = if line.stops.is_empty() {
            of(street)
                .iter()
                .filter(|s| s.forward == forward)
                .map(|s| (s.from_mm, line_stop(street.uid, s.name.as_deref().unwrap_or_default(), Some(s))))
                .collect()
        } else {
            line.stops
                .iter()
                .filter(|s| (s.0, s.1) == (i, forward))
                .map(|&(_, _, at, name)| (at, line_stop(street.uid, name, stop_at(of(street), forward, at))))
                .collect()
        };
        here.sort_by_key(|&(at, _)| if forward { at } else { -at });
        found.extend(here.into_iter().map(|(_, stop)| stop));
    }
    found
}

fn tally(stops: &[LineStop]) -> StopTally {
    let count = |is: fn(&LineStop) -> bool| stops.iter().filter(|s| is(s)).count();
    StopTally {
        stops: stops.len(),
        unmatched: count(|s| s.cityloom.is_none()),
        no_shelter: count(|s| s.shelter == Some(false)),
        short_or_narrow: count(|s| s.short.is_some() || s.narrow.is_some() || s.no_area.is_some()),
    }
}

fn route_stops(ctx: &Ctx, lines: &Lines) -> Vec<RouteStops> {
    lines
        .iter()
        .filter_map(|(&(agency, name), line)| {
            let stops = stops_of(ctx, line, |s| &s.stops);
            let imported = stops_of(ctx, line, |s| &s.imported_stops);
            (!stops.is_empty() || !imported.is_empty()).then(|| RouteStops {
                name: name.into(),
                agency: agency.into(),
                before: tally(&imported),
                after: tally(&stops),
                stops,
            })
        })
        .collect()
}

/// The document a rule's figures were checked against, only when the rule is Verified and the profile in force does
/// not set its figure.
fn standard_of(rule: &'static str, field: Field) -> Option<&'static str> {
    let cited = citation(rule);
    let builtin = cited.confidence == Confidence::Verified && set_apart(&[field]).is_empty();
    builtin.then(|| cited.sources.first().map(|s| s.title)).flatten()
}

/// A finding that gives a stop's measurement, naming the standard only where there is one to name.
fn measure_said(said: Said, key: &'static str, detail: &Said, standard: Option<&'static str>) -> Said {
    let said = Said { key: if standard.is_some() { "net-stops-measure-standard" } else { key }, ..said }.with("what", name(detail));
    match standard {
        Some(title) => said.with("standard", Arg::Text(title.into())),
        None => said,
    }
}

/// What the stops of each route lack as they stand: each a finding of its own, on its street.
fn stop_problems(ctx: &Ctx, routes: &[RouteStops]) -> Vec<NetworkFinding> {
    let mut found = Vec::new();
    for route in routes {
        for stop in &route.stops {
            let Some(&i) = ctx.street_by_uid.get(&stop.street) else { continue };
            let said = |key| {
                Said::new(key)
                    .with("route", Arg::Text(route.name.clone()))
                    .with("stop", if stop.name.is_empty() { name(&Said::new("net-stops-noname")) } else { Arg::Text(stop.name.clone()) })
                    .with("street", name(&ctx.read.streets[i].called))
            };
            let mut find = |said| found.push(NetworkFinding { rule: Check::RouteStops, severity: Severity::Notice, said, places: vec![ctx.street_place(i)] });
            if stop.cityloom.is_none() {
                find(said("net-stops-unmatched"));
            }
            if stop.shelter == Some(false) {
                find(said("net-stops-no-shelter"));
            }
            if let Some(detail) = &stop.no_area {
                find(measure_said(said("net-stops-measure"), "net-stops-measure", detail, None));
            }
            for (rule, field, detail) in [("stop-length", Field::StopMin, &stop.short), ("stop-width", Field::Boarding, &stop.narrow)] {
                if let Some(detail) = detail {
                    find(measure_said(said("net-stops-measure"), "net-stops-measure", detail, standard_of(rule, field)));
                }
            }
        }
    }
    found
}

/// Walking routes, read as routes across the network and not as single crossings or sections: a sidewalk that stops
/// where the next street has none, a part of the network people cannot walk to from the rest, and a block too long
/// to walk round. Accessible curb transitions are not modelled (the editors hold no curb ramps), so they are covered
/// only as far as sidewalk continuity and the crossings go: a sidewalk that stops at a node is a break in the route,
/// and an arm with no crossing does not join the walking network (the Crossings check names it too).
fn walking(ctx: &Ctx) -> Vec<NetworkFinding> {
    let mut found = walking_ends(ctx);
    found.extend(walking_islands(ctx));
    found.extend(long_blocks(ctx));
    found
}

/// Sidewalks that stop at a node where another street goes on without one. Where the only other streets are
/// freeways the walkway is cut by a barrier, which the islands report.
fn walking_ends(ctx: &Ctx) -> Vec<NetworkFinding> {
    let mut found = Vec::new();
    for (&node, ends) in &ctx.at {
        for &here in ends {
            if !ctx.end(here).sidewalk {
                continue;
            }
            let others: Vec<(usize, usize)> = ends.iter().copied().filter(|o| o.0 != here.0).collect();
            let goes_on = others.iter().any(|&o| !ctx.read.streets[o.0].freeway);
            if !goes_on || others.iter().any(|&o| ctx.end(o).sidewalk) {
                continue;
            }
            let street = &ctx.read.streets[here.0].called;
            let at = ctx.node(node).map_or(street, |n| &n.name);
            let mut places = vec![ctx.street_place(here.0)];
            places.extend(ctx.junction_place(node));
            found.push(NetworkFinding {
                rule: Check::Walking,
                severity: Severity::Notice,
                said: Said::new("net-walking-ends").with("street", name(street)).with("at", name(at)),
                places,
            });
        }
    }
    found
}

/// Streets people can walk, joined into routes: at a plain connection every walkable street end joins; at a junction
/// only the arms that can be crossed (a pedestrian street, or an arm with a pedestrian crossing) do. A junction that
/// could not be read, or an arm of no known street, is given the benefit of the doubt. A route that is not the biggest
/// is cut off from the rest, by a freeway, a street with no sidewalk or an arm with no crossing.
fn walking_islands(ctx: &Ctx) -> Vec<NetworkFinding> {
    let (groups, cut_at) = walking_routes(ctx);
    let main = (0..groups.len()).max_by_key(|&g| (groups[g].len(), std::cmp::Reverse(groups[g][0])));
    (0..groups.len()).filter(|&g| Some(g) != main).filter_map(|g| island(ctx, &groups[g], &cut_at)).collect()
}

/// The walkable streets joined into routes, and at each junction the walkable streets that end there and cannot be
/// crossed to.
fn walking_routes(ctx: &Ctx) -> (Vec<Vec<usize>>, BTreeMap<u32, Vec<usize>>) {
    let streets = &ctx.read.streets;
    let mut parent: Vec<usize> = (0..streets.len()).collect();
    // junction uid -> the walkable streets that end there and cannot be crossed to
    let mut cut_at: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (&node_uid, ends) in &ctx.at {
        let (joined, stranded): (Vec<usize>, Vec<usize>) =
            ends.iter().map(|&(i, _)| i).filter(|&i| streets[i].walkable).partition(|&i| passable(ctx, node_uid, &streets[i]));
        if !stranded.is_empty() {
            cut_at.entry(node_uid).or_default().extend(stranded);
        }
        if let Some((&first, rest)) = joined.split_first() {
            for &i in rest {
                let (a, b) = (root(&mut parent, first), root(&mut parent, i));
                parent[b] = a;
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in (0..streets.len()).filter(|&i| streets[i].walkable) {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().push(i);
    }
    (groups.into_values().collect(), cut_at)
}

/// Whether people walking `street` can get past node `node_uid`.
fn passable(ctx: &Ctx, node_uid: u32, street: &StreetRead) -> bool {
    let Some(n) = ctx.node(node_uid).filter(|n| n.junction && !n.unreadable && !n.arms.is_empty()) else { return true };
    n.arms.iter().find(|a| a.street == street.uid).is_none_or(|arm| street.pedestrian || arm.crossing_mm.is_some())
}

/// The finding for the route `group`, unless nothing cuts it off.
fn island(ctx: &Ctx, group: &[usize], cut_at: &BTreeMap<u32, Vec<usize>>) -> Option<NetworkFinding> {
    let streets = &ctx.read.streets;
    let mut cut = false;
    let mut places: Vec<Place> = group.iter().map(|&i| ctx.street_place(i)).collect();
    // the junctions where the route ends against an arm with no crossing: its own, or a neighbour's
    // (or against a freeway or a street with no sidewalk)
    for (&node, ends) in &ctx.at {
        let cuts = cut_at.contains_key(&node) || ends.iter().any(|&(i, _)| !streets[i].walkable);
        if cuts && ends.iter().any(|(i, _)| group.contains(i)) {
            cut = true;
            places.extend(ctx.junction_place(node));
            // and the streets that walking stops at, since adding a sidewalk to one is a way to join the route
            for &(i, _) in ends {
                let place = ctx.street_place(i);
                if !streets[i].walkable && !streets[i].freeway && !places.contains(&place) {
                    places.push(place);
                }
            }
        }
    }
    // a route that touches nothing that cuts it is a fragment of the area's box, not a gap
    cut.then(|| NetworkFinding {
        rule: Check::Walking,
        severity: Severity::Problem,
        said: Said::new("net-walking-island").with("n", Arg::Num(group.len() as i64)),
        places,
    })
}

/// Streets longer than a block should be, with the junctions at their ends. A freeway is not a block.
fn long_blocks(ctx: &Ctx) -> Vec<NetworkFinding> {
    let longest = figure_mm(Field::BlockLength);
    ctx.read
        .streets
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.freeway && s.length_mm > longest)
        .map(|(i, s)| {
            let mut places = vec![ctx.street_place(i)];
            for node in [s.a, s.b] {
                places.extend(ctx.junction_place(node));
            }
            NetworkFinding {
                rule: Check::Walking,
                severity: Severity::Notice,
                said: Said::new("net-walking-block").with("street", name(&s.called)).with("length", Arg::Length(s.length_mm)).with("max", Arg::Length(longest)),
                places,
            }
        })
        .collect()
}

/// A stop's name, the CityLoom stop it is matched to, and what that one lacks: what is missing first, then the
/// sentences about its boarding area. `tr` and `say` are the watching ones on screen and the plain ones in the report.
pub fn stop_line(stop: &LineStop, tr: &dyn Fn(&str, &Args) -> String, say: &dyn Fn(&Said) -> String) -> String {
    let word = |key: &str| tr(key, &Args::new());
    let named = |name: &str| if name.is_empty() { word("net-stops-unnamed") } else { name.to_owned() };
    let matched = match &stop.cityloom {
        Some(cityloom) => tr("net-stops-matched", &Args::new().str("name", named(cityloom))),
        None => word("net-stops-none"),
    };
    let mut what = if stop.shelter == Some(false) { format!("{matched}; {}", word("net-stops-shelterless")) } else { matched };
    let details: Vec<String> = stop.no_area.iter().chain(&stop.short).chain(&stop.narrow).map(say).collect();
    if !details.is_empty() {
        what = format!("{}. {}", what.trim_end_matches('.'), details.join(" "));
    }
    tr("net-stops-line", &Args::new().str("stop", named(&stop.name)).str("what", what))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_network_check_has_its_own_registry_id_that_no_street_check_uses_and_is_a_placeholder_for_now() {
        use cityloom_util_design_model::sources::{Confidence, citation};
        let ids: Vec<_> = Check::ALL.iter().map(|c| c.rule()).collect();
        assert!(ids.iter().enumerate().all(|(i, a)| ids[..i].iter().all(|b| a != b)), "{ids:?}");
        assert!(ids.iter().all(|id| id.starts_with("net-") && citation(id).confidence == Confidence::Placeholder));
    }

    use super::*;
    use crate::city::model::{ArmRead, BusWays, EndRead, NodeRead, StopRead, StreetRead};
    use crate::standards::model::{MAX_BLOCK_MM, MAX_CROSSING_WIDTH_MM, Standards};

    fn end(lanes: usize, bike: bool, bus: bool) -> EndRead {
        EndRead { lanes, bike, bus, bus_ways: BusWays { forward: bus, backward: bus }, sidewalk: true }
    }

    fn street(uid: u32, a: u32, b: u32) -> StreetRead {
        StreetRead {
            uid,
            a,
            b,
            name: Said::new("test-street"),
            called: Said::new("test-called"),
            pedestrian: false,
            freeway: false,
            length_mm: 80_000,
            walkable: true,
            bike: false,
            walkway_ok: true,
            ends: [end(2, false, false), end(2, false, false)],
            bus_mm: BusWays::default(),
            bus_imported_mm: BusWays::default(),
            stops: Vec::new(),
            imported_stops: Vec::new(),
        }
    }

    fn node(uid: u32, arms: &[(u32, Option<i32>)]) -> NodeRead {
        NodeRead {
            uid,
            name: Said::new("test-node"),
            junction: !arms.is_empty(),
            arms: arms.iter().map(|&(street, crossing_mm)| ArmRead { street, crossing_mm }).collect(),
            unreadable: false,
        }
    }

    fn with_bike(mut s: StreetRead) -> StreetRead {
        s.bike = true;
        s.ends = [end(2, true, false), end(2, true, false)];
        s
    }

    fn of(read: &NetworkRead, rule: Check) -> Vec<NetworkFinding> {
        check(read, &[]).findings.into_iter().filter(|f| f.rule == rule).collect()
    }

    fn uids(f: &NetworkFinding) -> Vec<(PlaceKind, u32)> {
        f.places.iter().map(|p| (p.kind, p.uid)).collect()
    }

    /// A line of streets 1..=4 over nodes 1..=5.
    fn line() -> NetworkRead {
        NetworkRead { streets: (1..=4).map(|i| street(i, i, i + 1)).collect(), nodes: (1..=5).map(|i| node(i, &[])).collect() }
    }

    #[test]
    fn a_bike_link_cut_off_from_the_rest_of_the_bike_network_is_found_and_joining_it_clears_it() {
        let mut r = line();
        r.streets[0] = with_bike(r.streets[0].clone());
        r.streets[1] = with_bike(r.streets[1].clone());
        r.streets[3] = with_bike(r.streets[3].clone());
        // streets 1 and 2 are joined, street 4 is alone; street 3 has no bike lane between them
        let islands: Vec<_> = of(&r, Check::Cycling).into_iter().filter(|f| f.said.key == "net-cycling-island").collect();
        assert_eq!(islands.len(), 1, "{islands:?}");
        assert_eq!(uids(&islands[0]), vec![(PlaceKind::Street, 4)], "the larger link is not the one cut off");
        r.streets[2] = with_bike(r.streets[2].clone());
        assert!(of(&r, Check::Cycling).iter().all(|f| f.said.key != "net-cycling-island"));
    }

    #[test]
    fn a_bike_lane_that_ends_where_no_other_street_has_one_is_found_at_its_junction() {
        let mut r = line();
        r.streets[0] = with_bike(r.streets[0].clone());
        r.nodes[1] = node(2, &[(1, None), (2, None), (5, None)]);
        let ends: Vec<_> = of(&r, Check::Cycling).into_iter().filter(|f| f.said.key == "net-cycling-ends").collect();
        assert_eq!(ends.len(), 1);
        assert_eq!(uids(&ends[0]), vec![(PlaceKind::Street, 1), (PlaceKind::Junction, 2)]);
        // the lane goes on along the next street
        r.streets[1] = with_bike(r.streets[1].clone());
        let still: Vec<_> = of(&r, Check::Cycling).into_iter().filter(|f| f.places.iter().any(|p| p.kind == PlaceKind::Junction && p.uid == 2)).collect();
        assert!(still.is_empty(), "{still:?}");
    }

    #[test]
    fn a_bike_lane_that_runs_to_the_edge_of_the_map_is_not_a_break() {
        let mut r = line();
        r.streets = r.streets.iter().cloned().map(with_bike).collect();
        assert!(of(&r, Check::Cycling).is_empty(), "{:?}", of(&r, Check::Cycling));
    }

    #[test]
    fn a_pedestrian_street_without_an_unbroken_sidewalk_run_is_found() {
        let mut r = line();
        r.streets[1].pedestrian = true;
        r.streets[1].walkway_ok = false;
        let f = of(&r, Check::Access);
        assert_eq!(f.len(), 1);
        assert_eq!(uids(&f[0]), vec![(PlaceKind::Street, 2)]);
        assert_eq!(f[0].severity, Severity::Notice, "the rule is absolute, not against how the street was first laid out");
        r.streets[1].walkway_ok = true;
        assert!(of(&r, Check::Access).is_empty());
        // a street with traffic is judged by its lanes, not by this rule
        r.streets[1].pedestrian = false;
        r.streets[1].walkway_ok = false;
        assert!(of(&r, Check::Access).is_empty());
    }

    #[test]
    fn the_access_finding_names_the_width_of_the_profile_in_force() {
        let mut r = line();
        r.streets[1].pedestrian = true;
        r.streets[1].walkway_ok = false;
        let need = |r: &NetworkRead| of(r, Check::Access)[0].said.args.iter().find(|(k, _)| *k == "need").map(|(_, v)| v.clone());
        assert_eq!(need(&r), Some(Arg::Length(3_000)), "the built-in width");
        let _profile = crate::standards::model::activate_for_test(
            "Wide",
            crate::standards::model::Standards { access_lane_mm: 4_500, ..crate::standards::model::Standards::default() },
        );
        assert_eq!(need(&r), Some(Arg::Length(4_500)));
    }

    #[test]
    fn each_check_names_the_figures_it_reads() {
        let named = Check::ALL.map(|c| (c, c.fields().to_vec()));
        assert_eq!(
            named,
            [
                (Check::Cycling, vec![]),
                (Check::Access, vec![Field::AccessLane]),
                (Check::Crossings, vec![Field::CrossingWidth]),
                (Check::Lanes, vec![Field::LaneStep]),
                (Check::Transit, vec![]),
                (Check::Walking, vec![Field::BlockLength]),
                (Check::Routes, vec![]),
                (Check::RouteStops, vec![]),
            ]
        );
    }

    /// The limit a finding names under `arg`.
    fn limit(f: &NetworkFinding, arg: &str) -> Option<Arg> {
        f.said.args.iter().find(|(k, _)| *k == arg).map(|(_, v)| v.clone())
    }

    #[test]
    fn the_crossing_block_and_lane_limits_are_the_profile_s_and_with_none_the_ones_of_before() {
        let mut r = line();
        r.nodes[1] = node(2, &[(1, Some(4_600)), (2, Some(3_500))]);
        r.streets[1].length_mm = 250_001;
        r.streets[2].length_mm = 200_000;
        r.streets[3].ends[0] = end(4, false, false);
        let found = |rule: Check, key: &str| of(&r, rule).into_iter().filter(|f| f.said.key == key).collect::<Vec<_>>();
        let seen = || (found(Check::Crossings, "net-crossing-wide"), found(Check::Walking, "net-walking-block"), found(Check::Lanes, "net-lanes-change"));
        let (wide, blocks, lanes) = seen();
        assert_eq!((wide.len(), blocks.len(), lanes.len()), (1, 1, 1));
        assert_eq!(limit(&wide[0], "max"), Some(Arg::Length(4_500)));
        assert_eq!(limit(&blocks[0], "max"), Some(Arg::Length(250_000)));
        assert_eq!(limit(&lanes[0], "step"), Some(count("net-lanes", 1)));

        let mut s = Standards::default();
        assert!(s.set_figure(Field::CrossingWidth, 3_000) && s.set_figure(Field::BlockLength, 150_000) && s.set_figure(Field::LaneStep, 2));
        let _profile = crate::standards::model::activate_for_test("City of X", s);
        let (wide, blocks, lanes) = seen();
        assert_eq!((wide.len(), blocks.len(), lanes.len()), (2, 2, 0), "tighter crossings and blocks, two lanes at once allowed");
        assert_eq!(limit(&wide[0], "max"), Some(Arg::Length(3_000)));
        assert_eq!(limit(&blocks[0], "max"), Some(Arg::Length(150_000)));
    }

    #[test]
    fn a_change_past_a_looser_lane_limit_names_that_limit() {
        let mut r = line();
        r.streets[0].ends[1] = end(5, false, false);
        let mut s = Standards::default();
        assert!(s.set_figure(Field::LaneStep, 2));
        let _profile = crate::standards::model::activate_for_test("City of X", s);
        assert_eq!(limit(&of(&r, Check::Lanes)[0], "step"), Some(count("net-lanes", 2)));
    }

    #[test]
    fn an_arm_that_takes_traffic_without_a_crossing_or_with_too_wide_a_one_is_found() {
        let mut r = line();
        r.nodes[1] = node(2, &[(1, Some(3_000)), (2, None), (5, Some(MAX_CROSSING_WIDTH_MM + 100))]);
        r.streets.push(street(5, 2, 6));
        let f = of(&r, Check::Crossings);
        assert_eq!(f.len(), 2, "{f:?}");
        let missing = f.iter().find(|f| f.said.key == "net-crossing-missing").unwrap();
        assert_eq!(uids(missing), vec![(PlaceKind::Street, 2), (PlaceKind::Junction, 2)]);
        let wide = f.iter().find(|f| f.said.key == "net-crossing-wide").unwrap();
        assert_eq!(uids(wide), vec![(PlaceKind::Street, 5), (PlaceKind::Junction, 2)]);
        assert_eq!(wide.severity, Severity::Notice);
        r.nodes[1] = node(2, &[(1, Some(3_000)), (2, Some(3_000)), (5, Some(MAX_CROSSING_WIDTH_MM))]);
        assert!(of(&r, Check::Crossings).is_empty());
    }

    #[test]
    fn a_pedestrian_street_or_a_freeway_needs_no_crossing() {
        let mut r = line();
        r.streets[0].pedestrian = true;
        r.streets[1].freeway = true;
        r.nodes[1] = node(2, &[(1, None), (2, None)]);
        assert!(of(&r, Check::Crossings).is_empty());
    }

    #[test]
    fn lanes_that_jump_where_two_streets_join_are_found_and_one_lane_more_is_not() {
        let mut r = line();
        r.streets[0].ends[1] = end(4, false, false);
        let f = of(&r, Check::Lanes);
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(uids(&f[0]), vec![(PlaceKind::Street, 1), (PlaceKind::Street, 2)]);
        r.streets[0].ends[1] = end(3, false, false);
        assert!(of(&r, Check::Lanes).is_empty(), "a lane added or dropped is the usual way a street changes");
    }

    #[test]
    fn lanes_are_not_compared_at_a_junction_or_with_a_pedestrian_street() {
        let mut r = line();
        r.streets[0].ends[1] = end(5, false, false);
        r.nodes[1] = node(2, &[(1, Some(3_000)), (2, Some(3_000)), (3, Some(3_000))]);
        assert!(of(&r, Check::Lanes).is_empty());
        let mut r = line();
        r.streets[0].ends[1] = end(0, false, false);
        r.streets[0].pedestrian = true;
        r.streets[1].ends[0] = end(4, false, false);
        assert!(of(&r, Check::Lanes).is_empty());
    }

    #[test]
    fn a_transit_lane_that_breaks_at_a_junction_is_found() {
        let mut r = line();
        r.streets[0].ends[1] = end(2, false, true);
        r.nodes[1] = node(2, &[(1, Some(3_000)), (2, Some(3_000)), (5, Some(3_000))]);
        let f = of(&r, Check::Transit);
        assert_eq!(f.len(), 1);
        assert_eq!(uids(&f[0]), vec![(PlaceKind::Street, 1), (PlaceKind::Junction, 2)]);
        r.streets[1].ends[0] = end(2, false, true);
        assert!(of(&r, Check::Transit).is_empty());
    }

    #[test]
    fn two_bike_streets_join_only_where_both_have_a_bike_lane_at_the_node() {
        let mut r = line();
        r.streets[0] = with_bike(r.streets[0].clone());
        r.streets[1] = with_bike(r.streets[1].clone());
        // street 2 has a lane somewhere along it but none at the end it meets street 1 by
        r.streets[1].ends[0] = end(2, false, false);
        let islands = |r: &NetworkRead| of(r, Check::Cycling).into_iter().filter(|f| f.said.key == "net-cycling-island").count();
        assert_eq!(islands(&r), 1, "the two are not joined where the lane does not meet");
        r.streets[1].ends[0] = end(2, true, false);
        assert_eq!(islands(&r), 0);
    }

    #[test]
    fn lanes_are_not_compared_with_a_freeway() {
        let mut r = line();
        r.streets[0].ends[1] = end(5, false, false);
        r.streets[0].freeway = true;
        assert!(of(&r, Check::Lanes).is_empty());
    }

    #[test]
    fn a_finding_names_the_streets_and_the_place_it_is_about() {
        let mut r = line();
        r.streets[0].ends[1] = end(4, false, false);
        let f = &of(&r, Check::Lanes)[0];
        let arg = |k: &str| f.said.args.iter().find(|(n, _)| *n == k).map(|(_, a)| a.clone());
        assert!(matches!(arg("a"), Some(Arg::Said(_))) && matches!(arg("b"), Some(Arg::Said(_))), "{:?}", f.said);
        let mut r = line();
        r.streets[0] = with_bike(r.streets[0].clone());
        r.nodes[1] = node(2, &[(1, None), (2, None)]);
        let f = of(&r, Check::Cycling).into_iter().find(|f| f.said.key == "net-cycling-ends").unwrap();
        assert!(f.said.args.iter().any(|(n, _)| *n == "street") && f.said.args.iter().any(|(n, _)| *n == "at"), "{:?}", f.said);
    }

    #[test]
    fn a_junction_that_could_not_be_read_or_has_an_arm_of_no_known_street_is_counted_not_passed() {
        let mut r = line();
        r.nodes[1] = node(2, &[(1, Some(3_000)), (2, Some(3_000))]);
        assert_eq!(check(&r, &[]).unreadable, 0);
        r.nodes[1].unreadable = true;
        assert_eq!(check(&r, &[]).unreadable, 1);
        r.nodes[1].unreadable = false;
        r.nodes[1].arms.push(ArmRead { street: 99, crossing_mm: None });
        let report = check(&r, &[]);
        assert_eq!(report.unreadable, 1);
        assert!(report.findings.is_empty(), "an arm that cannot be found is not a missing crossing: {:?}", report.findings);
    }

    fn walking_of(r: &NetworkRead, key: &str) -> Vec<NetworkFinding> {
        of(r, Check::Walking).into_iter().filter(|f| f.said.key == key).collect()
    }

    /// Street `s` as a street with no sidewalk (and so not walkable).
    fn without_sidewalk(mut s: StreetRead) -> StreetRead {
        s.walkable = false;
        s.ends[0].sidewalk = false;
        s.ends[1].sidewalk = false;
        s
    }

    #[test]
    fn a_sidewalk_that_stops_where_the_next_street_has_none_is_found_with_its_junction() {
        let mut r = line();
        r.streets[1] = without_sidewalk(r.streets[1].clone());
        r.nodes[1] = node(2, &[(1, Some(3_000)), (2, Some(3_000)), (5, Some(3_000))]);
        let f = walking_of(&r, "net-walking-ends");
        // street 1 stops at node 2, and street 3 stops at node 3 (a plain connection: no junction to name)
        assert_eq!(f.len(), 2, "{f:?}");
        assert_eq!(uids(&f[0]), vec![(PlaceKind::Street, 1), (PlaceKind::Junction, 2)]);
        assert_eq!(uids(&f[1]), vec![(PlaceKind::Street, 3)]);
        assert_eq!(f[0].severity, Severity::Notice);
        // the sidewalk goes on along the next street
        r.streets[1] = line().streets[1].clone();
        assert!(walking_of(&r, "net-walking-ends").is_empty());
    }

    #[test]
    fn a_sidewalk_that_meets_only_a_freeway_or_the_edge_of_the_map_is_not_an_end_to_report() {
        let mut r = line();
        r.streets[1].freeway = true;
        r.streets[1] = without_sidewalk(r.streets[1].clone());
        // street 1's sidewalk meets a freeway at node 2, and street 4 is left to run off the map
        assert!(walking_of(&r, "net-walking-ends").is_empty(), "{:?}", walking_of(&r, "net-walking-ends"));
    }

    #[test]
    fn a_street_cut_off_from_the_walking_network_by_a_street_without_a_sidewalk_is_an_island_and_a_sidewalk_clears_it() {
        let mut r = line();
        r.streets[2] = without_sidewalk(r.streets[2].clone());
        // streets 1 and 2 are joined (the bigger route), street 4 is alone beyond street 3
        let f = walking_of(&r, "net-walking-island");
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(uids(&f[0]), vec![(PlaceKind::Street, 4), (PlaceKind::Street, 3)]);
        assert_eq!(f[0].severity, Severity::Problem);
        assert_eq!(f[0].said.args[0].1, Arg::Num(1));
        r.streets[2] = line().streets[2].clone();
        assert!(walking_of(&r, "net-walking-island").is_empty());
    }

    #[test]
    fn a_freeway_cuts_the_walking_network() {
        let mut r = line();
        r.streets[1].freeway = true;
        r.streets[1].walkable = false;
        let f = walking_of(&r, "net-walking-island");
        assert_eq!(f.len(), 1, "{f:?}");
        // the one street on its own side is the island; the two on the other side are the bigger route
        assert_eq!(uids(&f[0]), vec![(PlaceKind::Street, 1)]);
        assert_eq!(f[0].said.args[0].1, Arg::Num(1));
    }

    #[test]
    fn an_arm_with_no_crossing_does_not_join_the_walking_network_and_the_junction_is_named() {
        let mut r = line();
        r.nodes[1] = node(2, &[(1, Some(3_000)), (2, None)]);
        // street 1 is alone on one side of node 2, streets 2..4 are the bigger route
        let f = walking_of(&r, "net-walking-island");
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(uids(&f[0]), vec![(PlaceKind::Street, 1), (PlaceKind::Junction, 2)]);
        // with the crossing, the route is whole
        r.nodes[1] = node(2, &[(1, Some(3_000)), (2, Some(3_000))]);
        assert!(walking_of(&r, "net-walking-island").is_empty());
        // a pedestrian street needs no crossing to be walked on to
        r.nodes[1] = node(2, &[(1, Some(3_000)), (2, None)]);
        r.streets[1].pedestrian = true;
        assert!(walking_of(&r, "net-walking-island").is_empty());
    }

    #[test]
    fn a_junction_that_could_not_be_read_does_not_cut_the_walking_network() {
        let mut r = line();
        r.nodes[1] = node(2, &[(1, None), (2, None)]);
        r.nodes[1].unreadable = true;
        assert!(walking_of(&r, "net-walking-island").is_empty());
    }

    #[test]
    fn a_block_longer_than_the_maximum_is_found_with_the_junctions_at_its_ends_and_a_freeway_is_not_a_block() {
        let mut r = line();
        r.nodes[1] = node(2, &[(1, Some(3_000)), (2, Some(3_000))]);
        r.streets[1].length_mm = MAX_BLOCK_MM + 1;
        let f = walking_of(&r, "net-walking-block");
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(uids(&f[0]), vec![(PlaceKind::Street, 2), (PlaceKind::Junction, 2)]);
        r.streets[1].length_mm = MAX_BLOCK_MM;
        assert!(walking_of(&r, "net-walking-block").is_empty());
        r.streets[1].length_mm = MAX_BLOCK_MM * 3;
        r.streets[1].freeway = true;
        assert!(walking_of(&r, "net-walking-block").is_empty());
    }

    #[test]
    fn a_street_that_meets_nothing_is_a_fragment_of_the_map_and_not_a_walking_gap() {
        let mut r = line();
        r.streets.push(street(9, 20, 21));
        assert!(walking_of(&r, "net-walking-island").is_empty(), "{:?}", walking_of(&r, "net-walking-island"));
    }

    #[test]
    fn the_street_without_a_sidewalk_that_cuts_a_route_is_named_so_a_sidewalk_on_it_can_join_the_route() {
        let mut r = line();
        r.streets[2] = without_sidewalk(r.streets[2].clone());
        let f = walking_of(&r, "net-walking-island");
        assert_eq!(uids(&f[0]), vec![(PlaceKind::Street, 4), (PlaceKind::Street, 3)]);
    }

    /// `line` with each street 100 m long and a transit lane both ways on the streets of `lanes`.
    fn line_with_lanes(lanes: &[u32]) -> NetworkRead {
        let mut r = line();
        for s in &mut r.streets {
            s.length_mm = 100_000;
            if lanes.contains(&s.uid) {
                s.ends = [end(2, false, true), end(2, false, true)];
                s.bus_mm = BusWays { forward: 100_000, backward: 100_000 };
            }
        }
        r
    }

    fn route(name: &str, streets: &[u32]) -> RouteRead {
        let runs = streets.iter().flat_map(|&street| [true, false].map(|forward| RouteRun { street, forward })).collect();
        RouteRead { name: name.into(), agency: "STM".into(), runs, turns: Vec::new(), stops: Vec::new() }
    }

    #[test]
    fn a_route_counts_its_length_each_way_and_the_share_with_a_lane_before_and_after() {
        let mut r = line_with_lanes(&[1, 2]);
        r.streets[0].bus_imported_mm = BusWays { forward: 100_000, backward: 0 };
        let report = check(&r, &[route("12", &[1, 2, 3, 4])]);
        assert_eq!(report.routes, vec![RouteCoverage { name: "12".into(), agency: "STM".into(), length_mm: 800_000, lane_mm: 400_000, imported_mm: 100_000 }]);
    }

    #[test]
    fn routes_are_listed_with_the_smallest_share_first() {
        let r = line_with_lanes(&[1, 2]);
        let report = check(&r, &[route("1", &[1, 2]), route("2", &[3, 4]), route("3", &[2, 3])]);
        assert_eq!(report.routes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["2", "3", "1"]);
    }

    #[test]
    fn one_number_of_one_agency_is_one_route_and_a_street_each_way_counts_once() {
        let r = line_with_lanes(&[1]);
        let report = check(&r, &[route("12", &[1]), route("12", &[1, 2])]);
        assert_eq!((report.routes.len(), report.routes[0].length_mm), (1, 400_000));
    }

    #[test]
    fn a_lane_that_stops_where_the_route_goes_on_is_found_with_both_streets_and_the_junction() {
        let mut r = line_with_lanes(&[1]);
        r.nodes[1] = node(2, &[(1, Some(3_000)), (2, Some(3_000)), (5, Some(3_000))]);
        let found: Vec<_> = check(&r, &[route("12", &[1, 2])]).findings.into_iter().filter(|f| f.rule == Check::Routes).collect();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].severity, Severity::Notice);
        assert_eq!(found[0].said.key, "net-routes-break");
        assert_eq!(uids(&found[0]), vec![(PlaceKind::Street, 1), (PlaceKind::Street, 2), (PlaceKind::Junction, 2)]);
    }

    #[test]
    fn a_lane_that_goes_on_on_a_street_the_route_takes_or_ends_with_the_route_is_no_break() {
        let breaks = |r: &NetworkRead, routes: &[RouteRead]| check(r, routes).findings.iter().filter(|f| f.rule == Check::Routes).count();
        assert_eq!(breaks(&line_with_lanes(&[1, 2]), &[route("12", &[1, 2])]), 0);
        assert_eq!(breaks(&line_with_lanes(&[1]), &[route("12", &[1])]), 0, "the route itself ends here");
    }

    #[test]
    fn a_lane_the_other_way_does_not_carry_the_route_on() {
        let mut r = line_with_lanes(&[1, 2]);
        r.streets[1].ends[0].bus_ways = BusWays { forward: false, backward: true };
        let eastbound = RouteRead {
            turns: Vec::new(),
            name: "12".into(),
            agency: "STM".into(),
            runs: vec![RouteRun { street: 1, forward: true }, RouteRun { street: 2, forward: true }],
            stops: Vec::new(),
        };
        assert_eq!(check(&r, &[eastbound]).findings.iter().filter(|f| f.rule == Check::Routes).count(), 1);
    }

    #[test]
    fn a_run_on_a_street_the_network_does_not_hold_is_left_out() {
        let report = check(&line_with_lanes(&[]), &[route("12", &[99]), route("13", &[1, 99])]);
        assert_eq!(report.routes.iter().map(|c| (c.name.as_str(), c.length_mm)).collect::<Vec<_>>(), [("13", 200_000)]);
    }

    /// A CityLoom stop 10 m to 22 m from the first node, serving forward, with a shelter and nothing wrong.
    fn stop_read(name: &str) -> StopRead {
        StopRead { forward: true, from_mm: 10_000, to_mm: 22_000, name: Some(name.into()), shelter: true, short: None, narrow: None, no_area: None }
    }

    fn feed_stop(street: u32, at_mm: i32, name: &str) -> RouteStop {
        RouteStop { street, forward: true, at_mm, name: name.into() }
    }

    fn eastbound(streets: &[u32], stops: Vec<RouteStop>) -> RouteRead {
        RouteRead {
            name: "12".into(),
            agency: "STM".into(),
            runs: streets.iter().map(|&street| RouteRun { street, forward: true }).collect(),
            turns: Vec::new(),
            stops,
        }
    }

    fn line_stops(report: &NetworkReport) -> Vec<(&str, Option<&str>)> {
        report.route_stops[0].stops.iter().map(|s| (s.name.as_str(), s.cityloom.as_deref())).collect()
    }

    #[test]
    fn a_route_s_stops_are_in_the_order_it_passes_them_each_matched_to_the_stop_there_or_none() {
        // streets numbered against the direction of travel, so that order by number would be wrong
        let mut r = line();
        r.streets = vec![street(9, 1, 2), street(3, 2, 3)];
        r.streets[0].stops = vec![stop_read("Kept")];
        let route = eastbound(&[3, 9], vec![feed_stop(3, 50_000, "Third"), feed_stop(9, 70_000, "Second"), feed_stop(9, 30_000, "First")]);
        let report = check(&r, &[route]);
        assert_eq!(line_stops(&report), [("First", Some("Kept")), ("Second", None), ("Third", None)]);
    }

    #[test]
    fn a_feed_point_is_a_stop_s_within_25_m_of_its_range_and_only_the_way_it_serves() {
        let mut r = line();
        r.streets[0].stops = vec![stop_read("Kept")];
        let matched = |at, forward| {
            let stops = vec![RouteStop { forward, ..feed_stop(1, at, "Timetable") }];
            // the route runs the street both ways, so a stop served either way is one of its line
            check(&r, &[RouteRead { stops, ..route("12", &[1]) }]).route_stops[0].stops[0].cityloom.clone()
        };
        assert_eq!(matched(47_000, true).as_deref(), Some("Kept"));
        assert_eq!(matched(47_001, true), None);
        assert_eq!(matched(10_000, false), None);
    }

    #[test]
    fn a_route_with_no_timetable_stops_lists_the_cityloom_stops_it_passes() {
        let mut r = line();
        r.streets[1].stops = vec![stop_read("Kept"), StopRead { forward: false, ..stop_read("Opposite") }];
        let report = check(&r, &[eastbound(&[1, 2], Vec::new())]);
        assert_eq!(line_stops(&report), [("Kept", Some("Kept"))]);
    }

    #[test]
    fn each_stop_problem_is_a_notice_naming_its_street_and_the_counts_are_before_and_after() {
        let mut r = line();
        let narrow = Said::new("check-detail-stop-width-curb");
        r.streets[0].stops = vec![StopRead { shelter: false, narrow: Some(narrow.clone()), ..stop_read("Kept") }];
        r.streets[0].imported_stops = vec![stop_read("Kept")];
        let report = check(&r, &[eastbound(&[1], vec![feed_stop(1, 12_000, "Kept"), feed_stop(1, 90_000, "Gone")])]);
        let found: Vec<_> = report.findings.iter().filter(|f| f.rule == Check::RouteStops).collect();
        assert_eq!(found.iter().map(|f| f.said.key).collect::<Vec<_>>(), ["net-stops-no-shelter", "net-stops-measure", "net-stops-unmatched"]);
        assert!(found.iter().all(|f| f.severity == Severity::Notice && uids(f) == [(PlaceKind::Street, 1)]));
        let line = &report.route_stops[0];
        assert_eq!(line.after, StopTally { stops: 2, unmatched: 1, no_shelter: 1, short_or_narrow: 1 });
        assert_eq!(line.before, StopTally { stops: 2, unmatched: 1, no_shelter: 0, short_or_narrow: 0 });
        assert_eq!(line.stops[0].narrow, Some(narrow));
    }

    #[test]
    fn a_route_that_passes_no_stop_at_all_has_no_stop_line() {
        assert!(check(&line(), &[eastbound(&[1, 2], Vec::new())]).route_stops.is_empty());
    }

    #[test]
    fn a_boarding_area_finding_names_the_standard_only_when_there_is_one() {
        let detail = Said::new("check-detail-stop-width-curb");
        let plain = measure_said(Said::new("x"), "net-stops-measure", &detail, None);
        assert_eq!(plain.key, "net-stops-measure");
        let named = measure_said(Said::new("x"), "net-stops-measure", &detail, Some("Guide"));
        assert_eq!(named.key, "net-stops-measure-standard");
        assert!(named.args.iter().any(|(k, v)| *k == "standard" && *v == Arg::Text("Guide".into())), "{named:?}");
    }

    #[test]
    fn westbound_stops_are_in_the_order_passed() {
        let at = |street, at_mm, name| RouteStop { forward: false, ..feed_stop(street, at_mm, name) };
        let runs = [1, 2].map(|street| RouteRun { street, forward: false }).to_vec();
        let route = RouteRead { runs, ..eastbound(&[], vec![at(1, 20_000, "Last"), at(2, 70_000, "First"), at(1, 60_000, "Third"), at(2, 30_000, "Second")]) };
        let report = check(&line(), &[route]);
        assert_eq!(report.route_stops[0].stops.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["First", "Second", "Third", "Last"]);
    }

    #[test]
    fn a_timetable_stop_served_a_way_the_route_is_not_read_to_run_is_still_listed() {
        let stops = vec![feed_stop(1, 10_000, "Along"), RouteStop { forward: false, ..feed_stop(1, 10_000, "Against") }];
        let report = check(&line(), &[eastbound(&[1], stops)]);
        assert_eq!(report.route_stops[0].stops.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Along", "Against"]);
        assert_eq!(report.route_stops[0].after.unmatched, 2);
    }

    /// A pair of one-way streets (2 eastbound, 3 westbound) between two two-way ones (1 and 4), with lanes on `lanes`.
    fn one_way_pair(lanes: &[u32]) -> NetworkRead {
        let mut r = line_with_lanes(lanes);
        r.streets[1] = StreetRead { a: 2, b: 3, ..r.streets[1].clone() };
        r.streets[2] = StreetRead { a: 2, b: 3, ..r.streets[2].clone() };
        r.streets[3] = StreetRead { a: 3, b: 4, ..r.streets[3].clone() };
        r
    }

    fn run(street: u32, forward: bool) -> RouteRun {
        RouteRun { street, forward }
    }

    /// Each way given as a route of its own, as OpenStreetMap maps a line.
    fn each_way(stops: Vec<RouteStop>) -> [RouteRead; 2] {
        let east = RouteRead { runs: vec![run(1, true), run(2, true), run(4, true)], stops, ..route("12", &[]) };
        let west = RouteRead { runs: vec![run(4, false), run(3, false), run(1, false)], ..route("12", &[]) };
        [east, west]
    }

    fn breaks(r: &NetworkRead, routes: &[RouteRead]) -> Vec<Vec<(PlaceKind, u32)>> {
        check(r, routes).findings.iter().filter(|f| f.said.key == "net-routes-break").map(uids).collect()
    }

    #[test]
    fn the_other_way_s_street_does_not_carry_a_lane_on() {
        // streets 2 and 3 have lanes, 4 has none: eastbound the lane of 2 stops at node 3
        let found = breaks(&one_way_pair(&[2, 3]), &each_way(Vec::new()));
        assert!(found.contains(&vec![(PlaceKind::Street, 2), (PlaceKind::Street, 4)]), "{found:?}");
    }

    #[test]
    fn the_turns_a_route_makes_say_which_streets_lead_on() {
        let runs = vec![run(1, true), run(2, true), run(4, true), run(4, false), run(3, false), run(1, false)];
        let turns = vec![(1, 2), (2, 4), (4, 3), (3, 1)];
        let stops = vec![feed_stop(4, 50_000, "Third"), feed_stop(2, 50_000, "Second"), feed_stop(1, 50_000, "First")];
        let route = RouteRead { runs, turns, stops, ..route("12", &[]) };
        let report = check(&one_way_pair(&[2, 3]), &[route]);
        assert_eq!(report.route_stops[0].stops.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["First", "Second", "Third"]);
        assert!(report.findings.iter().any(|f| f.said.key == "net-routes-break" && uids(f) == [(PlaceKind::Street, 2), (PlaceKind::Street, 4)]));
    }

    #[test]
    fn a_lane_that_stops_partway_along_a_street_the_route_runs_is_found() {
        let mut r = line();
        r.streets[0].length_mm = 100_000;
        r.streets[0].bus_mm = BusWays { forward: 40_000, backward: 0 };
        r.streets[0].ends[0] = end(2, false, false);
        r.streets[0].ends[0].bus_ways.forward = true;
        let report = check(&r, &[eastbound(&[1], Vec::new())]);
        let found: Vec<_> = report.findings.iter().filter(|f| f.rule == Check::Routes).collect();
        assert_eq!(found.iter().map(|f| (f.said.key, uids(f))).collect::<Vec<_>>(), [("net-routes-partway", vec![(PlaceKind::Street, 1)])]);
    }

    #[test]
    fn a_lane_that_stops_partway_both_ways_is_one_finding_for_the_street() {
        let mut r = line();
        r.streets[0].length_mm = 100_000;
        r.streets[0].bus_mm = BusWays { forward: 40_000, backward: 40_000 };
        // neither end has a lane, so each way it stops partway
        r.streets[0].ends = [end(2, false, false), end(2, false, false)];
        let route = RouteRead { runs: vec![run(1, true), run(1, false)], ..route("12", &[]) };
        let found = check(&r, &[route]).findings.iter().filter(|f| f.said.key == "net-routes-partway").count();
        assert_eq!(found, 1);
    }

    #[test]
    fn an_unnamed_stop_is_worded_as_one_and_a_stop_with_no_boarding_area_is_found() {
        let mut r = line();
        let none = Said::new("check-detail-stop-kind-curb");
        r.streets[0].stops = vec![StopRead { name: None, no_area: Some(none), ..stop_read("") }];
        let report = check(&r, &[eastbound(&[1], Vec::new())]);
        let found: Vec<_> = report.findings.iter().filter(|f| f.rule == Check::RouteStops).collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].said.key, "net-stops-measure");
        assert!(found[0].said.args.iter().any(|(k, v)| *k == "stop" && *v == Arg::Said(Box::new(Said::new("net-stops-noname")))), "{:?}", found[0].said);
        assert_eq!(report.route_stops[0].after.short_or_narrow, 1);
    }

    #[test]
    fn partway_is_judged_in_the_way_the_route_goes_and_a_lane_that_only_begins_there_has_not_stopped() {
        let mut r = line();
        r.streets[0].length_mm = 100_000;
        r.streets[0].bus_mm = BusWays { forward: 40_000, backward: 40_000 };
        // the lanes are both at node b: forward they only begin partway, backward they stop partway
        r.streets[0].ends = [end(2, false, false), end(2, false, false)];
        r.streets[0].ends[1].bus_ways = BusWays { forward: true, backward: true };
        let partway = |forward| {
            let route = RouteRead { runs: vec![run(1, forward)], ..route("12", &[]) };
            check(&r, &[route]).findings.iter().any(|f| f.said.key == "net-routes-partway")
        };
        assert!(!partway(true));
        assert!(partway(false));
    }
}
