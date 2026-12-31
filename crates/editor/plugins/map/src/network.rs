//! Network inputs, findings and the shared street and junction index for map plugins.

use std::collections::{BTreeMap, HashMap};

use cityloom_city_model::city::model::{EndRead, NetworkRead, NodeRead};
use cityloom_standards_model::standards::model::Field;
use cityloom_util_text_model::said::{Arg, Said};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

impl StopTally {
    /// Whether shelters and boarding areas could be judged: not where there are stops and none has a CityLoom stop.
    /// With no stop at all, none lacks anything.
    pub fn judged(&self) -> bool {
        self.stops == 0 || self.unmatched < self.stops
    }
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

/// The network indexed for the rules.
pub struct Ctx<'a> {
    pub read: &'a NetworkRead,
    /// Per node uid: the street ends that meet there, as (index into `read.streets`, 0 for the street's `a` end or 1 for `b`).
    pub at: BTreeMap<u32, Vec<(usize, usize)>>,
    /// Index into `read.streets` by street uid.
    pub street_by_uid: HashMap<u32, usize>,
    /// Index into `read.nodes` by node uid.
    node_by_uid: HashMap<u32, usize>,
}

impl<'a> Ctx<'a> {
    pub fn new(read: &'a NetworkRead) -> Ctx<'a> {
        let mut at: BTreeMap<u32, Vec<(usize, usize)>> = BTreeMap::new();
        for (i, s) in read.streets.iter().enumerate() {
            at.entry(s.a).or_default().push((i, 0));
            at.entry(s.b).or_default().push((i, 1));
        }
        let street_by_uid = read.streets.iter().enumerate().map(|(i, s)| (s.uid, i)).collect();
        let node_by_uid = read.nodes.iter().enumerate().map(|(i, n)| (n.uid, i)).collect();
        Ctx { read, at, street_by_uid, node_by_uid }
    }

    pub fn street_place(&self, i: usize) -> Place {
        let s = &self.read.streets[i];
        Place { kind: PlaceKind::Street, uid: s.uid, name: s.name.clone() }
    }

    pub fn node(&self, uid: u32) -> Option<&NodeRead> {
        self.node_by_uid.get(&uid).map(|&i| &self.read.nodes[i])
    }

    /// The junction at `node` as a place, when it is one.
    pub fn junction_place(&self, node: u32) -> Option<Place> {
        self.node(node).filter(|n| n.junction).map(|n| Place { kind: PlaceKind::Junction, uid: n.uid, name: n.name.clone() })
    }

    pub fn end(&self, (i, e): (usize, usize)) -> &EndRead {
        &self.read.streets[i].ends[e]
    }
}

pub fn name(s: &Said) -> Arg {
    Arg::Said(Box::new(s.clone()))
}

/// The street ends where something runs (`has` is true of its end) and nothing that meets it there does: the
/// lane the street has stops at the node. Plain connections and junctions alike; where a street leaves the map
/// (no other street) there is nothing to join.
pub fn ends_where_it_stops(ctx: &Ctx, has: impl Fn(&EndRead) -> bool, rule: Check, key: &'static str) -> Vec<NetworkFinding> {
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

pub fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}
