//! What differs between two street networks made from the same data.

use std::collections::{BTreeMap, BTreeSet};

use cityloom_streetsmodel::{BusRoute, Control, Frame, Junction, Lane, Network, NodeId, Point, Provenance, Road, RoadId, SourceWay, Zone};

/// What about a place differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    RoadMissing,
    RoadAdded,
    RoadReversed,
    RoadName,
    RoadType,
    RoadSource,
    RoadLine,
    Zones,
    Speed,
    Lanes,
    JunctionMissing,
    JunctionAdded,
    JunctionKind,
    JunctionControl,
    JunctionSource,
    JunctionPosition,
    SourceWay,
    BusRoute,
    DrivingSide,
    Frame,
    Derived,
    KeyLost,
    KeyGained,
    KeyMoved,
}

/// One thing that differs, at one place.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub kind: Kind,
    /// The place, by its OSM ids.
    pub place: String,
    pub detail: String,
}

/// What `after` has otherwise than `before`, and the farthest anything both have was moved, in metres.
#[derive(Debug, Default)]
pub struct Report {
    pub differences: Vec<Difference>,
    pub farthest_m: f64,
}

/// `after` against `before`. Roads and junctions are matched by the OSM ways and nodes they were made from, so neither
/// their order nor the network's own numbers matter; positions and lengths may be `tolerance_m` apart. Two things are
/// left to `stale`, since `cityloom_streetsmodel` works them out from what is compared: the corridors and the lanes' shapes. A
/// node no road meets is left out, as the editor leaves it out.
///
/// `Network`, `Road`, `Zone`, `Lane` and `Junction` are taken apart field by field: a field one of them gains does not
/// compile here until it is compared or left out. What they are made of (`Edge`, `Provenance`) is not.
pub fn compare(before: &Network, after: &Network, tolerance_m: f64) -> Report {
    let mut report = Report::default();
    let Network { left_hand, junctions: _, roads: _, corridors: _, ways, bus_routes } = before;
    if *left_hand != after.left_hand {
        report.add(Kind::DrivingSide, "the network", format!("left-hand traffic was {left_hand}, is {}", after.left_hand));
    }
    let (old, new) = (Places::of(before), Places::of(after));
    compare_roads(&old, &new, tolerance_m, &mut report);
    compare_junctions(&old, &new, tolerance_m, &mut report);
    compare_ways(ways, &after.ways, &mut report);
    compare_bus_routes(bus_routes, &after.bus_routes, &mut report);
    report
}

/// A degree along a meridian, in metres: the most any degree is, near enough.
const DEGREE_M: f64 = 111_200.0;

/// Whether the networks' positions are measured from the same places on the earth.
pub fn frames(before: &Frame, after: &Frame, tolerance_m: f64) -> Option<Difference> {
    let sides = |f: &Frame| {
        let Frame { south, west, north, east } = *f;
        [south, west, north, east]
    };
    let same = sides(before).iter().zip(sides(after)).all(|(a, b)| within((a - b).abs() * DEGREE_M, tolerance_m));
    (!same).then(|| Difference { kind: Kind::Frame, place: "the network".into(), detail: format!("was {before:?}, is {after:?}") })
}

/// What of `network` is not what `cityloom_streetsmodel` works out of the rest of it: the corridors and the lanes' shapes.
pub fn stale(network: &Network) -> Vec<Difference> {
    let mut again = network.clone();
    again.roads.iter_mut().for_each(Road::lay_out_lanes);
    again.derive_corridors();
    let told = |place: String, detail: &str| Difference { kind: Kind::Derived, place, detail: detail.into() };
    let shapes = |road: &Road| road.zones.iter().flat_map(|z| &z.lanes).map(|l| l.shape.clone()).collect::<Vec<_>>();
    let mut found: Vec<Difference> = (network.roads.iter().zip(&again.roads))
        .filter(|(is, laid_out)| shapes(is) != shapes(laid_out))
        .map(|(is, _)| {
            told(format!("road {} ({})", ids_words('w', &is.provenance.ways().map(|w| w.id).collect()), is.name), "its lanes were not laid out last")
        })
        .collect();
    if network.corridors != again.corridors {
        found.push(told("the network".into(), "its corridors were not made of its roads"));
    }
    found
}

impl Report {
    fn add(&mut self, kind: Kind, place: &str, detail: String) {
        self.differences.push(Difference { kind, place: place.to_string(), detail });
    }

    /// Tells of `was` and `is` where they differ.
    fn same<T: PartialEq + std::fmt::Debug>(&mut self, kind: Kind, place: &str, was: &T, is: &T) {
        if was != is {
            self.add(kind, place, format!("was {was:?}, is {is:?}"));
        }
    }

    /// Tells of something moved by more than the tolerance (or by no number at all), and keeps the farthest move.
    fn moved(&mut self, kind: Kind, place: &str, by_m: f64, tolerance_m: f64) {
        self.farthest_m = self.farthest_m.max(by_m);
        if !within(by_m, tolerance_m) {
            self.add(kind, place, format!("moved by {by_m:.3} m"));
        }
    }
}

/// False for a distance that is not a number, which no comparison holds of.
fn within(distance_m: f64, tolerance_m: f64) -> bool {
    distance_m <= tolerance_m
}

type Ids = BTreeSet<i64>;

/// A road by the OSM ways it was made from and the nodes at its two ends, whichever end is first.
type RoadPlace = (Ids, [Ids; 2]);

/// A network's roads, and the junctions they meet at, by their places. Several can share one: the halves of a closed
/// way, or the ends that are no OSM node.
struct Places<'a> {
    roads: BTreeMap<RoadPlace, Vec<&'a Road>>,
    junctions: BTreeMap<Ids, Vec<&'a Junction>>,
    road_of: BTreeMap<RoadId, RoadPlace>,
    position_of: BTreeMap<NodeId, Point>,
}

impl<'a> Places<'a> {
    fn of(network: &'a Network) -> Places<'a> {
        let nodes: BTreeMap<NodeId, Ids> = network.junctions.iter().map(|j| (j.id, j.provenance.nodes().map(|n| n.id).collect())).collect();
        let ids = |id| nodes.get(&id).cloned().unwrap_or_default();
        let met: BTreeSet<NodeId> = network.roads.iter().flat_map(|r| [r.edge.from, r.edge.to]).collect();
        let mut places = Places { roads: BTreeMap::new(), junctions: BTreeMap::new(), road_of: BTreeMap::new(), position_of: BTreeMap::new() };
        places.position_of = network.junctions.iter().map(|j| (j.id, j.position)).collect();
        for road in &network.roads {
            let mut ends = [ids(road.edge.from), ids(road.edge.to)];
            ends.sort();
            let place = (road.provenance.ways().map(|w| w.id).collect(), ends);
            places.road_of.insert(road.edge.id, place.clone());
            places.roads.entry(place).or_default().push(road);
        }
        for junction in network.junctions.iter().filter(|j| met.contains(&j.id)) {
            places.junctions.entry(ids(junction.id)).or_default().push(junction);
        }
        places
    }

    /// Where the junctions at the first and the last end of `road` lie; nowhere for one the network lacks.
    fn ends_of(&self, road: &Road) -> Vec<Point> {
        [road.edge.from, road.edge.to].iter().filter_map(|id| self.position_of.get(id).copied()).collect()
    }
}

/// What is at one place before and after.
struct Matched<'a, T> {
    both: Vec<(&'a T, &'a T)>,
    missing: Vec<&'a T>,
    added: Vec<&'a T>,
}

/// Pairs what shares a place, the nearest first.
fn pair<'a, T>(old: &[&'a T], new: &[&'a T], apart: impl Fn(&T, &T) -> f64) -> Matched<'a, T> {
    let mut near: Vec<(f64, usize, usize)> =
        (0..old.len()).flat_map(|i| (0..new.len()).map(move |j| (i, j))).map(|(i, j)| (apart(old[i], new[j]), i, j)).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let (mut old_taken, mut new_taken) = (vec![false; old.len()], vec![false; new.len()]);
    let mut both = Vec::new();
    for (_, i, j) in near {
        if !old_taken[i] && !new_taken[j] {
            (old_taken[i], new_taken[j]) = (true, true);
            both.push((old[i], new[j]));
        }
    }
    let left = |all: &[&'a T], taken: &[bool]| all.iter().zip(taken).filter(|(_, taken)| !**taken).map(|(t, _)| *t).collect();
    Matched { both, missing: left(old, &old_taken), added: left(new, &new_taken) }
}

/// `pair` for every place either has, in order of the places.
fn matched<'a, 'p, P: Ord, T>(
    old: &'p BTreeMap<P, Vec<&'a T>>,
    new: &'p BTreeMap<P, Vec<&'a T>>,
    apart: impl Fn(&T, &T) -> f64,
) -> Vec<(&'p P, Matched<'a, T>)> {
    let at = |all: &'p BTreeMap<P, Vec<&'a T>>, place| all.get(place).map_or(&[][..], |v| v);
    let places: BTreeSet<&P> = old.keys().chain(new.keys()).collect();
    places.into_iter().map(|place| (place, pair(at(old, place), at(new, place), &apart))).collect()
}

fn compare_roads(old: &Places, new: &Places, tolerance_m: f64, report: &mut Report) {
    let matches = matched(&old.roads, &new.roads, |a, b| line_apart(&a.points, &b.points));
    for (place, found) in &matches {
        for road in &found.missing {
            report.add(Kind::RoadMissing, &road_words(place, road), format!("{:.1} m long", road.length_m()));
        }
        for (was, is) in &found.both {
            let place = road_words(place, was);
            // zones and lanes are told from the first end, so everything about a road that runs the other way differs
            if reversed(&was.points, &is.points) {
                report.add(Kind::RoadReversed, &place, "its line runs from its other end".into());
            } else if reversed(&old.ends_of(was), &new.ends_of(is)) {
                report.add(Kind::RoadReversed, &place, "its first and last junctions are swapped, and its line is not".into());
            } else {
                compare_road(&place, was, is, tolerance_m, report);
            }
        }
    }
    for (place, found) in &matches {
        for road in &found.added {
            report.add(Kind::RoadAdded, &road_words(place, road), format!("{:.1} m long", road.length_m()));
        }
    }
}

fn compare_road(place: &str, was: &Road, is: &Road, tolerance_m: f64, report: &mut Report) {
    // `versions` reads the provenance and `against`; the caller compares `edge`
    let Road { edge: _, provenance: _, against: _, name, road_type, zones: _, points, buses } = was;
    report.same(Kind::BusRoute, place, buses, &is.buses);
    report.same(Kind::RoadName, place, name, &is.name);
    report.same(Kind::RoadType, place, road_type, &is.road_type);
    let versions = |road: &Road| road.provenance.ways().enumerate().map(|(i, w)| (w.id, w.version, road.drawn_against(i as u32))).collect::<BTreeSet<_>>();
    report.same(Kind::RoadSource, place, &versions(was), &versions(is));
    let ends = |f: fn(&[Point]) -> Option<&Point>| f(points).zip(f(&is.points)).map_or(f64::INFINITY, |(a, b)| a.distance(*b));
    report.moved(Kind::RoadLine, place, line_apart(points, &is.points).max(ends(<[Point]>::first)).max(ends(<[Point]>::last)), tolerance_m);
    let (long, now_long) = (length_m(points), length_m(&is.points));
    if (long - now_long).abs() > tolerance_m && !report.differences.last().is_some_and(|d| d.kind == Kind::RoadLine && d.place == place) {
        // a line that goes back over itself lies on the other one all along
        report.add(Kind::RoadLine, place, format!("was {long:.3} m long, is {now_long:.3} m"));
    }
    compare_zones(place, was, is, tolerance_m, report);
}

fn compare_zones(place: &str, was: &Road, is: &Road, tolerance_m: f64, report: &mut Report) {
    let zones = &was.zones;
    let starts = |zones: &[Zone]| zones.iter().map(|z| z.from.metres()).collect::<Vec<_>>();
    if zones.len() != is.zones.len() || !zones.iter().zip(&is.zones).all(|(a, b)| within((a.from.metres() - b.from.metres()).abs(), tolerance_m)) {
        report.add(Kind::Zones, place, format!("started at {:?} m, start at {:?} m", starts(zones), starts(&is.zones)));
        return;
    }
    for (i, (a, b)) in zones.iter().zip(&is.zones).enumerate() {
        let Zone { from: _, speed_kmh, lanes } = a;
        report.same(Kind::Speed, &format!("{place}, zone {i}"), speed_kmh, &b.speed_kmh);
        if lanes.len() != b.lanes.len() || !lanes.iter().zip(&b.lanes).all(|(l, m)| same_lane((was, l), (is, m), tolerance_m)) {
            report.add(Kind::Lanes, &format!("{place}, zone {i}"), format!("were {}, are {}", lanes_words(was, lanes), lanes_words(is, &b.lanes)));
        }
    }
}

/// Whether `points` runs about where `other` does, the other way round. A quarter of the way along tells it of a loop,
/// whose ends do not.
fn reversed(points: &[Point], other: &[Point]) -> bool {
    let at = |line: &[Point], shares: [f64; 4]| shares.map(|share| along(line, share));
    let apart = |shares| at(points, [0.0, 0.25, 0.75, 1.0]).iter().zip(at(other, shares)).map(|(a, b)| a.distance(b)).sum::<f64>();
    apart([1.0, 0.75, 0.25, 0.0]) < apart([0.0, 0.25, 0.75, 1.0])
}

/// The point of `line` a `share` (0 to 1) of its length from its start; not a number where it has no point.
fn along(line: &[Point], share: f64) -> Point {
    let mut left = share * length_m(line);
    for step in line.windows(2) {
        let long = step[0].distance(step[1]);
        if left < long {
            let t = left / long;
            return Point::new(step[0].x_m() + t * (step[1].x_m() - step[0].x_m()), step[0].y_m() + t * (step[1].y_m() - step[0].y_m()));
        }
        left -= long;
    }
    line.last().copied().unwrap_or(Point::new(f64::NAN, f64::NAN))
}

fn length_m(line: &[Point]) -> f64 {
    line.windows(2).map(|step| step[0].distance(step[1])).sum()
}

fn same_lane((road, lane): (&Road, &Lane), (other_road, other): (&Road, &Lane), tolerance_m: f64) -> bool {
    let Lane { kind, direction, width_m, buffer_type, windows, ways: _, tracks, shape: _ } = lane;
    *kind == other.kind
        && *direction == other.direction
        && within((width_m - other.width_m).abs(), tolerance_m)
        && *buffer_type == other.buffer_type
        && *windows == other.windows
        && *tracks == other.tracks
        && lane_ways(road, lane) == lane_ways(other_road, other)
}

/// The OSM ways a lane was read from; it holds their positions in its road's provenance.
fn lane_ways(road: &Road, lane: &Lane) -> BTreeSet<Option<i64>> {
    lane.ways.iter().map(|&i| road.provenance.refs.get(i as usize).map(|r| r.id())).collect()
}

/// The lanes from left to right, in short: `[Bike Backward 1.50 ways 7, …]`.
fn lanes_words(road: &Road, lanes: &[Lane]) -> String {
    let word = |l: &Lane| {
        let ways: Vec<String> = lane_ways(road, l).into_iter().map(|w| w.map_or("?".into(), |id| id.to_string())).collect();
        let mut text = format!("{:?} {:?} {:.2} ways {}", l.kind, l.direction, l.width_m, ways.join("+"));
        if let Some(buffer) = l.buffer_type {
            text += &format!(" {buffer:?}");
        }
        if !l.windows.is_empty() {
            text += &format!(" {:?}", l.windows);
        }
        if !l.tracks.is_empty() {
            text += &format!(" tracks {:?}", l.tracks);
        }
        text
    };
    format!("[{}]", lanes.iter().map(word).collect::<Vec<_>>().join(", "))
}

fn compare_junctions(old: &Places, new: &Places, tolerance_m: f64, report: &mut Report) {
    let matches = matched(&old.junctions, &new.junctions, |a, b| a.position.distance(b.position));
    for (place, found) in &matches {
        let nodes = ids_words('n', place);
        let word = |j: &Junction| format!("junction {nodes} at {:.1}, {:.1} m", j.position.x_m(), j.position.y_m());
        for (was, is) in &found.both {
            let place = word(was);
            let Junction { id: _, provenance, position, junction, control, buses } = was;
            report.same(Kind::BusRoute, &place, buses, &is.buses);
            report.same(Kind::JunctionKind, &place, junction, &is.junction);
            report.same(Kind::JunctionControl, &place, &control_at(old, control), &control_at(new, &is.control));
            let versions = |p: &Provenance| p.nodes().collect::<BTreeSet<_>>();
            report.same(Kind::JunctionSource, &place, &versions(provenance), &versions(&is.provenance));
            report.moved(Kind::JunctionPosition, &place, position.distance(is.position), tolerance_m);
        }
        for (kind, junctions) in [(Kind::JunctionMissing, &found.missing), (Kind::JunctionAdded, &found.added)] {
            for j in junctions {
                report.add(kind, &word(j), format!("it was {:?}", j.control));
            }
        }
    }
}

/// A junction's control, and the places of the roads that have priority there, in an order of their own.
fn control_at<'a>(places: &'a Places, control: &Control) -> (Control, Vec<Option<&'a RoadPlace>>) {
    match control {
        Control::Priority(roads) => {
            let mut first: Vec<_> = roads.iter().map(|id| places.road_of.get(id)).collect();
            first.sort();
            (Control::Priority(vec![]), first)
        }
        other => (other.clone(), vec![]),
    }
}

fn compare_ways(old: &[SourceWay], new: &[SourceWay], report: &mut Report) {
    if !new.is_sorted_by(|a, b| a.id < b.id) {
        report.add(Kind::SourceWay, "the network", "its ways are not each once, in order of id, as they are looked up".into());
    }
    let by_id = |ways: &'_ [SourceWay]| ways.iter().map(|w| (w.id, w.clone())).collect::<BTreeMap<_, _>>();
    let (old, new) = (by_id(old), by_id(new));
    for id in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
        report.same(Kind::SourceWay, &format!("way {id}"), &old.get(id), &new.get(id));
    }
}

fn compare_bus_routes(old: &[BusRoute], new: &[BusRoute], report: &mut Report) {
    if !new.is_sorted_by(|a, b| a.id < b.id) {
        report.add(Kind::BusRoute, "the network", "its bus routes are not each once, in order of id, as they are looked up".into());
    }
    let by_id = |routes: &'_ [BusRoute]| routes.iter().map(|r| (r.id, r.clone())).collect::<BTreeMap<_, _>>();
    let (old, new) = (by_id(old), by_id(new));
    for id in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
        report.same(Kind::BusRoute, &format!("bus route {id}"), &old.get(id), &new.get(id));
    }
}

/// How far apart two lines run: the farthest any point of one lies from the other line.
fn line_apart(a: &[Point], b: &[Point]) -> f64 {
    let farthest = |from: &[Point], to: &[Point]| from.iter().map(|p| to_line(*p, to)).fold(0.0, f64::max);
    farthest(a, b).max(farthest(b, a))
}

/// The distance from `p` to the nearest point of `line`; infinite where there is none (no line, or no number).
fn to_line(p: Point, line: &[Point]) -> f64 {
    line.windows(2)
        .map(|w| {
            let (dx, dy) = (w[1].x_m() - w[0].x_m(), w[1].y_m() - w[0].y_m());
            let len2 = dx * dx + dy * dy;
            let t = if len2 == 0.0 { 0.0 } else { (((p.x_m() - w[0].x_m()) * dx + (p.y_m() - w[0].y_m()) * dy) / len2).clamp(0.0, 1.0) };
            p.distance(Point::new(w[0].x_m() + t * dx, w[0].y_m() + t * dy))
        })
        .fold(f64::INFINITY, f64::min)
}

fn ids_words(letter: char, ids: &Ids) -> String {
    if ids.is_empty() { "x".into() } else { ids.iter().map(|id| format!("{letter}{id}")).collect::<Vec<_>>().join("+") }
}

fn road_words((ways, [a, b]): &RoadPlace, road: &Road) -> String {
    format!("road {} from {} to {} ({})", ids_words('w', ways), ids_words('n', a), ids_words('n', b), road.name)
}

#[cfg(test)]
mod tests {
    use cityloom_streetsmodel::{BufferType, BusUse, Coordinate, Direction, Edge, Hours, LaneKind, NodeRef, RoadType, WayRef, Window};

    use super::*;

    const TOLERANCE_M: f64 = 0.01;

    fn lane(kind: LaneKind, direction: Direction) -> Lane {
        Lane { kind, direction, width_m: 3.0, buffer_type: None, windows: vec![], ways: vec![0], tracks: vec![], shape: vec![] }
    }

    fn junction(id: u32, x_m: f64, y_m: f64) -> Junction {
        Junction {
            buses: Vec::new(),
            id: NodeId(id),
            provenance: Provenance::of_nodes([NodeRef::with_version(100 + i64::from(id), 1)]),
            position: Point::new(x_m, y_m),
            junction: true,
            control: Control::Signs,
        }
    }

    fn road(id: u32, (from, to): (u32, u32), points: &[(f64, f64)]) -> Road {
        Road {
            buses: Vec::new(),
            edge: Edge { id: RoadId(id), from: NodeId(from), to: NodeId(to) },
            provenance: Provenance::of_ways([WayRef::with_version(10 + i64::from(id), 1)]),
            against: vec![],
            name: "Main".into(),
            road_type: RoadType::Local,
            zones: vec![Zone {
                speed_kmh: Some(50),
                ..Zone::whole(vec![lane(LaneKind::Bike, Direction::Backward), lane(LaneKind::Driving, Direction::Forward)])
            }],
            points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        }
    }

    /// Two streets end to end, from node 1 (x 0) by node 2 (x 100) to node 3 (x 200).
    fn network() -> Network {
        let way = |id| SourceWay { id, version: Some(1), tags: [("highway".to_string(), "residential".to_string())].into() };
        Network {
            bus_routes: Vec::new(),
            left_hand: false,
            junctions: vec![junction(1, 0.0, 0.0), junction(2, 100.0, 0.0), junction(3, 200.0, 0.0)],
            roads: vec![road(1, (1, 2), &[(0.0, 0.0), (50.0, 5.0), (100.0, 0.0)]), road(2, (2, 3), &[(100.0, 0.0), (200.0, 0.0)])],
            corridors: vec![],
            ways: vec![way(11), way(12)],
        }
    }

    fn after(change: impl FnOnce(&mut Network)) -> Vec<Kind> {
        let mut after = network();
        change(&mut after);
        compare(&network(), &after, TOLERANCE_M).differences.into_iter().map(|d| d.kind).collect()
    }

    fn after_lane(change: impl FnOnce(&mut Lane)) -> Vec<Kind> {
        after(|n| change(&mut n.roads[0].zones[0].lanes[0]))
    }

    #[test]
    fn the_bus_routes_and_who_uses_them_are_compared() {
        let route = BusRoute { id: 5, reference: None, name: None, operator: None, destination: None, missing: 0, gaps: 0 };
        assert_eq!(after(|n| n.bus_routes = vec![route.clone()]), [Kind::BusRoute]);
        assert_eq!(after(|n| n.roads[0].buses = vec![BusUse { route: 5, travel: None }]), [Kind::BusRoute]);
        assert_eq!(after(|n| n.junctions[0].buses = vec![5]), [Kind::BusRoute]);
    }

    #[test]
    fn a_network_does_not_differ_from_itself() {
        assert_eq!(after(|_| ()), []);
    }

    #[test]
    fn the_order_and_the_numbers_of_roads_and_junctions_do_not_matter() {
        let renumbered = after(|n| {
            n.roads.reverse();
            n.junctions.reverse();
            for r in &mut n.roads {
                r.edge = Edge { id: RoadId(r.edge.id.0 + 7), from: NodeId(r.edge.from.0 + 40), to: NodeId(r.edge.to.0 + 40) };
            }
            n.junctions.iter_mut().for_each(|j| j.id = NodeId(j.id.0 + 40));
        });
        assert_eq!(renumbered, []);
    }

    #[test]
    fn a_road_only_one_of_them_has_is_missing_or_added() {
        let mut fewer = network();
        fewer.roads.pop();
        let kinds = |a: &Network, b: &Network| compare(a, b, TOLERANCE_M).differences.into_iter().map(|d| d.kind).collect::<Vec<_>>();
        assert_eq!(kinds(&network(), &fewer), [Kind::RoadMissing, Kind::JunctionMissing]);
        assert_eq!(kinds(&fewer, &network()), [Kind::RoadAdded, Kind::JunctionAdded]);
    }

    #[test]
    fn a_road_joined_to_another_junction_is_another_road() {
        assert_eq!(after(|n| n.roads[1].edge.to = NodeId(1)), [Kind::RoadMissing, Kind::RoadAdded, Kind::JunctionMissing]);
    }

    #[test]
    fn a_road_drawn_the_other_way_round_is_told() {
        let reversed = after(|n| {
            let edge = n.roads[0].edge;
            n.roads[0].edge = Edge { from: edge.to, to: edge.from, ..edge };
            n.roads[0].points.reverse();
        });
        assert!(reversed.contains(&Kind::RoadReversed), "{reversed:?}");
    }

    #[test]
    fn a_loop_drawn_the_other_way_round_is_told() {
        // both ends are at one junction, so only the way round tells
        let ring = |points: &[(f64, f64)]| Network { roads: vec![road(1, (1, 1), points)], ..network() };
        let (there, back) = (ring(&[(0.0, 0.0), (50.0, 0.0), (50.0, 50.0), (0.0, 0.0)]), ring(&[(0.0, 0.0), (50.0, 50.0), (50.0, 0.0), (0.0, 0.0)]));
        assert_eq!(compare(&there, &there, TOLERANCE_M).differences, []);
        assert_eq!(compare(&there, &back, TOLERANCE_M).differences.iter().map(|d| d.kind).collect::<Vec<_>>(), [Kind::RoadReversed]);
    }

    #[test]
    fn a_line_that_goes_back_over_itself_is_another_line() {
        assert_eq!(after(|n| n.roads[1].points = [100.0, 180.0, 120.0, 200.0].map(|x| Point::new(x, 0.0)).into()), [Kind::RoadLine]);
    }

    #[test]
    fn a_roads_name_type_and_versions_are_compared() {
        assert_eq!(after(|n| n.roads[0].name = "Other".into()), [Kind::RoadName]);
        assert_eq!(after(|n| n.roads[0].road_type = RoadType::Arterial), [Kind::RoadType]);
        assert_eq!(after(|n| n.roads[0].provenance = Provenance::of_ways([WayRef::with_version(11, 2)])), [Kind::RoadSource]);
        assert_eq!(after(|n| n.roads[0].against = vec![0]), [Kind::RoadSource], "the way is drawn against the road");
    }

    #[test]
    fn a_line_moved_by_no_more_than_the_tolerance_is_the_same_and_how_far_is_told() {
        let moved = |by: f64| {
            let mut after = network();
            after.roads[0].points[1] = Point::new(50.0, 5.0 + by);
            compare(&network(), &after, TOLERANCE_M)
        };
        let little = moved(0.009);
        assert_eq!(little.differences, []);
        assert!((little.farthest_m - 0.009).abs() < 1e-4, "{}", little.farthest_m);
        assert_eq!(moved(0.5).differences.iter().map(|d| d.kind).collect::<Vec<_>>(), [Kind::RoadLine]);
    }

    #[test]
    fn a_point_more_on_a_straight_line_does_not_matter_and_a_line_cut_short_does() {
        assert_eq!(after(|n| n.roads[1].points.insert(1, Point::new(150.0, 0.0))), []);
        assert_eq!(after(|n| n.roads[1].points[1] = Point::new(190.0, 0.0)), [Kind::RoadLine]);
    }

    #[test]
    fn a_position_that_is_not_a_number_is_never_the_same() {
        assert_eq!(after(|n| n.roads[1].points[1] = Point::new(f64::NAN, 0.0)), [Kind::RoadLine]);
        assert_eq!(after(|n| n.junctions[0].position = Point::new(f64::NAN, 0.0)), [Kind::JunctionPosition]);
        assert_eq!(after_lane(|l| l.width_m = f64::NAN), [Kind::Lanes]);
    }

    #[test]
    fn everything_a_lane_says_is_compared() {
        assert_eq!(after_lane(|l| l.kind = LaneKind::Bus), [Kind::Lanes]);
        assert_eq!(after_lane(|l| l.direction = Direction::Forward), [Kind::Lanes]);
        assert_eq!(after_lane(|l| l.width_m = 3.1), [Kind::Lanes]);
        assert_eq!(after_lane(|l| l.buffer_type = Some(BufferType::Curb)), [Kind::Lanes]);
        assert_eq!(after_lane(|l| l.windows = vec![Window { hours: Hours { days: None, from_min: 0, to_min: 60 }, kind: LaneKind::Bus }]), [Kind::Lanes]);
        assert_eq!(after_lane(|l| l.tracks = vec![5]), [Kind::Lanes]);
        assert_eq!(after_lane(|l| l.ways = vec![]), [Kind::Lanes]);
        assert_eq!(after(|n| n.roads[0].zones[0].lanes.reverse()), [Kind::Lanes]);
        assert_eq!(after(|n| n.roads[0].zones[0].lanes.truncate(1)), [Kind::Lanes]);
    }

    #[test]
    fn the_ways_of_a_lane_are_compared_by_their_osm_ids_and_not_their_places_in_the_list() {
        let two_ways = |ids: [i64; 2], lane_way: u32| {
            let mut n = network();
            n.roads[0].provenance = Provenance::of_ways(ids.map(|id| WayRef::with_version(id, 1)));
            n.roads[0].zones[0].lanes.iter_mut().for_each(|l| l.ways = vec![lane_way]);
            n
        };
        assert_eq!(compare(&two_ways([11, 13], 0), &two_ways([13, 11], 1), TOLERANCE_M).differences, []);
        assert_eq!(compare(&two_ways([11, 13], 0), &two_ways([13, 11], 0), TOLERANCE_M).differences.len(), 1);
    }

    #[test]
    fn the_zones_of_a_road_and_their_speeds_are_compared() {
        assert_eq!(after(|n| n.roads[0].zones[0].speed_kmh = None), [Kind::Speed]);
        let zone = Zone { from: Coordinate::new(40.0), speed_kmh: Some(50), lanes: vec![] };
        assert_eq!(after(|n| n.roads[0].zones.push(zone.clone())), [Kind::Zones]);
        let zoned = |from: f64| {
            let mut n = network();
            n.roads[0].zones.push(Zone { from: Coordinate::new(from), ..zone.clone() });
            n
        };
        assert_eq!(compare(&zoned(40.0), &zoned(40.005), TOLERANCE_M).differences, []);
        assert_eq!(compare(&zoned(40.0), &zoned(41.0), TOLERANCE_M).differences.iter().map(|d| d.kind).collect::<Vec<_>>(), [Kind::Zones]);
    }

    #[test]
    fn a_junctions_control_kind_versions_and_position_are_compared() {
        assert_eq!(after(|n| n.junctions[1].control = Control::Signals), [Kind::JunctionControl]);
        assert_eq!(after(|n| n.junctions[1].junction = false), [Kind::JunctionKind]);
        assert_eq!(after(|n| n.junctions[1].provenance = Provenance::of_nodes([NodeRef::with_version(102, 9)])), [Kind::JunctionSource]);
        assert_eq!(after(|n| n.junctions[1].position = Point::new(100.0, 0.005)), []);
        assert_eq!(after(|n| n.junctions[1].position = Point::new(100.0, 1.0)), [Kind::JunctionPosition]);
    }

    #[test]
    fn the_roads_with_priority_are_compared_as_roads_and_not_by_their_numbers() {
        let priority = |road: u32| {
            let mut n = network();
            n.junctions[1].control = Control::Priority(vec![RoadId(road)]);
            n
        };
        let mut renumbered = priority(9);
        renumbered.roads[0].edge.id = RoadId(9);
        assert_eq!(compare(&priority(1), &renumbered, TOLERANCE_M).differences, []);
        assert_eq!(compare(&priority(1), &priority(2), TOLERANCE_M).differences.len(), 1);
        let both = |roads: [u32; 2]| {
            let mut n = network();
            n.junctions[1].control = Control::Priority(roads.map(RoadId).into());
            n
        };
        assert_eq!(compare(&both([1, 2]), &both([2, 1]), TOLERANCE_M).differences, [], "their order means nothing");
    }

    #[test]
    fn a_node_no_road_meets_does_not_matter() {
        assert_eq!(after(|n| n.junctions.push(junction(9, 7.0, 7.0))), []);
    }

    #[test]
    fn the_halves_of_a_closed_way_are_each_compared_with_its_own() {
        // both are of way 11 between nodes 1 and 2: only where they run tells them apart
        let ring = |order: [usize; 2]| {
            let halves = [road(1, (1, 2), &[(0.0, 0.0), (50.0, 40.0), (100.0, 0.0)]), road(1, (1, 2), &[(0.0, 0.0), (50.0, -40.0), (100.0, 0.0)])];
            Network { roads: order.map(|i| halves[i].clone()).into(), ..network() }
        };
        assert_eq!(compare(&ring([0, 1]), &ring([1, 0]), TOLERANCE_M).differences, []);
    }

    #[test]
    fn ends_that_are_no_osm_node_are_each_compared_with_the_nearest() {
        let open = |order: [usize; 2], x_m: f64| {
            let mut n = network();
            n.junctions[0].provenance.clear();
            n.junctions[2].provenance.clear();
            n.junctions[2].position = Point::new(x_m, 0.0);
            n.junctions.swap(order[0], order[1]);
            n
        };
        assert_eq!(compare(&open([0, 0], 200.0), &open([0, 2], 200.0), TOLERANCE_M).differences, []);
        assert_eq!(compare(&open([0, 0], 200.0), &open([0, 2], 201.0), TOLERANCE_M).differences.len(), 1);
    }

    #[test]
    fn the_source_ways_and_the_driving_side_are_compared() {
        assert_eq!(after(|n| n.ways[0].tags.clear()), [Kind::SourceWay]);
        assert_eq!(after(|n| drop(n.ways.pop())), [Kind::SourceWay]);
        assert_eq!(after(|n| n.ways[0].version = None), [Kind::SourceWay]);
        assert_eq!(after(|n| n.left_hand = true), [Kind::DrivingSide]);
    }

    #[test]
    fn a_junction_that_is_no_osm_node_is_told_by_where_it_lies() {
        let open = |control: Control| {
            let mut n = network();
            n.junctions[2].provenance.clear();
            n.junctions[2].control = control;
            n
        };
        let found = compare(&open(Control::Signs), &open(Control::Signals), TOLERANCE_M).differences;
        assert!(found[0].place.contains("200.0, 0.0"), "{found:?}");
    }

    #[test]
    fn a_road_whose_ends_are_swapped_and_whose_line_is_not_is_told() {
        let swapped = after(|n| {
            let edge = n.roads[0].edge;
            n.roads[0].edge = Edge { from: edge.to, to: edge.from, ..edge };
        });
        assert_eq!(swapped, [Kind::RoadReversed]);
    }

    #[test]
    fn source_ways_out_of_order_or_repeated_are_told() {
        // `Network::source_way` finds nothing in them
        assert_eq!(after(|n| n.ways.reverse()), [Kind::SourceWay]);
        assert_eq!(after(|n| n.ways.push(n.ways[1].clone())), [Kind::SourceWay]);
    }

    #[test]
    fn a_frame_moved_by_more_than_the_tolerance_is_told() {
        let frame = Frame { south: 45.5, west: -73.6, north: 45.6, east: -73.5 };
        assert_eq!(frames(&frame, &Frame { north: 45.600_000_01, ..frame }, TOLERANCE_M), None);
        for moved in [Frame { north: 45.601, ..frame }, Frame { south: 45.499, ..frame }, Frame { west: -73.601, ..frame }, Frame { east: f64::NAN, ..frame }] {
            assert_eq!(frames(&frame, &moved, TOLERANCE_M).map(|d| d.kind), Some(Kind::Frame));
        }
    }

    #[test]
    fn corridors_and_lane_shapes_that_are_not_the_networks_own_are_told() {
        let mut laid_out = network();
        laid_out.roads.iter_mut().for_each(Road::lay_out_lanes);
        laid_out.derive_corridors();
        assert_eq!(stale(&laid_out), []);
        let mut flat = laid_out.clone();
        flat.roads[0].zones[0].lanes[0].shape.clear();
        assert_eq!(stale(&flat).len(), 1);
        laid_out.corridors.clear();
        assert_eq!(stale(&laid_out).len(), 1);
    }
}
