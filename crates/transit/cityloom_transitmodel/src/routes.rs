//! The transit facts of an area's roads as the routes the network checks follow.

use std::collections::{BTreeMap, BTreeSet};

use cityloom_streetsmodel::{Frame, Network, NodeId, Road, RoadId};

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

/// What the transit facts say of one road. Forward runs from `edge.from` to `edge.to`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RoadTransit {
    pub routes: Vec<RoadRoute>,
    pub stops: Vec<RoadStop>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoadRoute {
    /// The feed it is of; None for OpenStreetMap.
    pub feed: Option<String>,
    pub id: String,
    pub reference: String,
    pub name: String,
    pub agency: String,
    pub forward: bool,
    pub backward: bool,
}

/// A timetable's stop on a road.
#[derive(Debug, Clone, PartialEq)]
pub struct RoadStop {
    pub feed: String,
    pub name: String,
    /// Whether it is served travelling forward.
    pub forward: bool,
    pub lon: f64,
    pub lat: f64,
    /// The ids of the routes that serve it here.
    pub routes: Vec<String>,
}

/// One way a route takes through a junction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub feed: Option<String>,
    pub id: String,
    /// The road it arrives by; None when the facts do not say.
    pub from: Option<RoadId>,
    /// The road it leaves by, likewise.
    pub to: Option<RoadId>,
}

/// A route is its id in one source: a feed, or OpenStreetMap (`None`).
type Key = (Option<String>, String);

/// The farthest a stop is from its street as drawn. The facts match a stop to a whole street, within 20 m, but the area
/// may cut the street: a stop past the cut is outside the area.
const STOP_AWAY_M: f64 = 30.0;

#[derive(Default)]
struct Found {
    name: String,
    agency: String,
    runs: BTreeSet<RouteRun>,
    /// The roads it is on, by street uid.
    roads: BTreeMap<u32, (NodeId, NodeId)>,
    stops: Vec<RouteStop>,
    /// The turns the junctions say it makes, and the junctions that say.
    turns: BTreeSet<(u32, u32)>,
    said_at: BTreeSet<NodeId>,
}

/// How far along `road` the point nearest `(x, y)`, in metres, lies, from 0 at its first node to 1 at its last; None
/// when it is farther than `STOP_AWAY_M` from the road.
fn along(road: &Road, [x, y]: [f64; 2]) -> Option<f64> {
    let (mut walked, mut best) = (0.0, (f64::MAX, 0.0));
    for pair in road.points.windows(2) {
        let (ax, ay) = (pair[0].x_m(), pair[0].y_m());
        let (dx, dy) = (pair[1].x_m() - ax, pair[1].y_m() - ay);
        let length = dx.hypot(dy);
        let t = if length > 0.0 { (((x - ax) * dx + (y - ay) * dy) / (length * length)).clamp(0.0, 1.0) } else { 0.0 };
        let away = (ax + t * dx - x).hypot(ay + t * dy - y);
        if away < best.0 {
            best = (away, walked + t * length);
        }
        walked += length;
    }
    (best.0 <= STOP_AWAY_M).then(|| if walked > 0.0 { best.1 / walked } else { 0.0 })
}

/// The routes along the roads of `network` that are streets of the city (`streets`: each one's uid and length), from
/// what `street` and `junction` know of them.
pub fn routes(
    network: &Network,
    frame: &Frame,
    streets: &BTreeMap<RoadId, (u32, i32)>,
    street: impl Fn(RoadId) -> Option<RoadTransit>,
    junction: impl Fn(NodeId) -> Vec<Passage>,
) -> Vec<RouteRead> {
    let mut found: BTreeMap<Key, Found> = BTreeMap::new();
    let known: Vec<(&Road, u32, i32, RoadTransit)> = network
        .roads
        .iter()
        .filter_map(|road| {
            let &(uid, length_mm) = streets.get(&road.edge.id)?;
            Some((road, uid, length_mm, street(road.edge.id)?))
        })
        .collect();
    for &(road, uid, _, ref facts) in &known {
        for route in &facts.routes {
            let line = found.entry((route.feed.clone(), route.id.clone())).or_default();
            line.name = if route.reference.is_empty() { route.name.clone() } else { route.reference.clone() };
            line.agency = route.agency.clone();
            line.roads.insert(uid, (road.edge.from, road.edge.to));
            line.runs.extend(
                [(true, route.forward), (false, route.backward)].into_iter().filter(|&(_, runs)| runs).map(|(forward, _)| RouteRun { street: uid, forward }),
            );
        }
    }
    // the stops after every road's routes are known: a stop may be on a road read before any its route runs
    for &(road, uid, length_mm, ref facts) in &known {
        for stop in &facts.stops {
            let Some(part) = along(road, frame.local(stop.lon, stop.lat)) else { continue };
            let at_mm = (part * f64::from(length_mm)).round() as i32;
            for id in &stop.routes {
                // a stop is a feed's, so OpenStreetMap's routes have none
                if let Some(line) = found.get_mut(&(Some(stop.feed.clone()), id.clone())) {
                    line.stops.push(RouteStop { street: uid, forward: stop.forward, at_mm, name: stop.name.clone() });
                }
            }
        }
    }
    for node in network.junctions.iter().map(|j| j.id) {
        for way in junction(node) {
            let (Some(from), Some(to)) = (way.from.and_then(|r| streets.get(&r)), way.to.and_then(|r| streets.get(&r))) else { continue };
            if let Some(line) = found.get_mut(&(way.feed, way.id)) {
                line.turns.insert((from.0, to.0));
                line.said_at.insert(node);
            }
        }
    }
    found.into_values().map(read).collect()
}

/// The route as the checks read it. Where junctions give its turns, the nodes they say nothing of (two roads that only
/// connect) let it go on from any of its roads to any other.
fn read(mut line: Found) -> RouteRead {
    if !line.turns.is_empty() {
        for (&from, &(a, b)) in &line.roads {
            for (&to, &(c, d)) in &line.roads {
                if from != to && [a, b].iter().any(|n| (*n == c || *n == d) && !line.said_at.contains(n)) {
                    line.turns.insert((from, to));
                }
            }
        }
    }
    RouteRead { name: line.name, agency: line.agency, runs: line.runs.into_iter().collect(), turns: line.turns.into_iter().collect(), stops: line.stops }
}

#[cfg(test)]
mod tests {
    use cityloom_streetsmodel::{Control, Edge, Junction, Point, Provenance, RoadType, Zone};

    use super::*;

    fn frame() -> Frame {
        Frame { south: 45.5, west: -73.6, north: 45.51, east: -73.59 }
    }

    fn road(id: u32, from: u32, to: u32, points: &[(f64, f64)]) -> Road {
        Road {
            edge: Edge { id: RoadId(id), from: NodeId(from), to: NodeId(to) },
            provenance: Provenance::default(),
            against: Vec::new(),
            name: "Rue".to_owned(),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(vec![])],
            points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        }
    }

    /// Roads 1 (nodes 1-2) and 2 (nodes 2-3), west to east, each 100 m.
    fn network() -> Network {
        let junction =
            |id| Junction { id: NodeId(id), provenance: Provenance::default(), position: Point::new(0.0, 0.0), junction: true, control: Control::None };
        Network {
            roads: vec![road(1, 1, 2, &[(100.0, 300.0), (200.0, 300.0)]), road(2, 2, 3, &[(200.0, 300.0), (300.0, 300.0)])],
            junctions: vec![junction(1), junction(2), junction(3)],
            ..Network::default()
        }
    }

    /// Road 1 is street 5 of the city and road 2 street 6, each 100 m long there.
    fn streets() -> BTreeMap<RoadId, (u32, i32)> {
        BTreeMap::from([(RoadId(1), (5, 100_000)), (RoadId(2), (6, 100_000))])
    }

    fn feed() -> Option<String> {
        Some("f".to_owned())
    }

    fn route(id: &str, feed: Option<String>, forward: bool, backward: bool) -> RoadRoute {
        RoadRoute { feed, id: id.into(), reference: "24".into(), name: "Sherbrooke".into(), agency: "STM".into(), forward, backward }
    }

    fn facts(routes: Vec<RoadRoute>, stops: Vec<RoadStop>) -> Option<RoadTransit> {
        Some(RoadTransit { routes, stops })
    }

    fn stop(x: f64, y: f64, routes: &[&str]) -> RoadStop {
        let [lon, lat] = frame().lon_lat(x, y);
        RoadStop { feed: "f".into(), name: "Rue / Parc".into(), forward: true, lon, lat, routes: routes.iter().map(|&r| r.into()).collect() }
    }

    fn run(street: u32, forward: bool) -> RouteRun {
        RouteRun { street, forward }
    }

    #[test]
    fn a_route_gathers_the_ways_it_runs_and_its_stops_placed_along_their_streets() {
        let found = routes(
            &network(),
            &frame(),
            &streets(),
            |road| match road.0 {
                1 => facts(vec![route("r", feed(), true, false)], vec![stop(125.0, 304.0, &["r", "other"])]),
                _ => facts(vec![route("r", feed(), true, true)], vec![]),
            },
            |_| vec![],
        );
        assert_eq!(found.len(), 1);
        let line = &found[0];
        assert_eq!((line.name.as_str(), line.agency.as_str()), ("24", "STM"));
        assert_eq!(line.runs, [run(5, true), run(6, false), run(6, true)]);
        assert!(line.turns.is_empty());
        assert_eq!(line.stops.len(), 1);
        assert_eq!((line.stops[0].street, line.stops[0].forward, line.stops[0].name.as_str()), (5, true, "Rue / Parc"));
        assert!((line.stops[0].at_mm - 25_000).abs() < 100, "{}", line.stops[0].at_mm);
    }

    #[test]
    fn a_feed_s_route_and_openstreetmap_s_of_one_id_are_two_routes_and_only_the_feed_s_has_the_stops() {
        let found = routes(
            &network(),
            &frame(),
            &streets(),
            |road| {
                (road.0 == 1).then(|| facts(vec![route("7", feed(), true, false), route("7", None, true, false)], vec![stop(150.0, 300.0, &["7"])])).flatten()
            },
            |_| vec![],
        );
        assert_eq!(found.iter().map(|r| r.stops.len()).collect::<Vec<_>>(), [0, 1]);
    }

    #[test]
    fn turns_are_taken_from_junctions_and_left_free_at_a_node_that_says_nothing() {
        let passage = |from, to| Passage { feed: feed(), id: "r".into(), from: Some(RoadId(from)), to: Some(RoadId(to)) };
        let street = |_| facts(vec![route("r", feed(), true, true)], vec![]);
        let said = |node: u32| routes(&network(), &frame(), &streets(), street, |n| if n.0 == node { vec![passage(1, 2)] } else { vec![] })[0].turns.clone();
        assert_eq!(said(2), [(5, 6)], "node 2 says the only turn there");
        assert_eq!(said(3), [(5, 6), (6, 5)], "node 2 says nothing, so both ways are open there");
    }

    #[test]
    fn a_stop_is_its_route_s_wherever_that_route_is_read_first() {
        let found = routes(
            &network(),
            &frame(),
            &streets(),
            |road| match road.0 {
                1 => facts(vec![], vec![stop(150.0, 300.0, &["r"])]),
                _ => facts(vec![route("r", feed(), true, false)], vec![]),
            },
            |_| vec![],
        );
        assert_eq!(found[0].stops.iter().map(|s| s.street).collect::<Vec<_>>(), [5]);
    }

    #[test]
    fn a_stop_far_past_where_the_area_cuts_its_street_is_left_out() {
        let found = routes(
            &network(),
            &frame(),
            &streets(),
            |road| {
                let route = vec![route("r", feed(), true, false)];
                // road 1 runs from x 100 to 200: past its west end, beside it just within the limit, and just beyond it
                (road.0 == 1).then(|| facts(route, vec![stop(20.0, 300.0, &["r"]), stop(150.0, 329.0, &["r"]), stop(175.0, 331.0, &["r"])])).flatten()
            },
            |_| vec![],
        );
        let kept: Vec<i32> = found[0].stops.iter().map(|s| (f64::from(s.at_mm) / 1000.0).round() as i32).collect();
        assert_eq!(kept, [50]);
    }
}
