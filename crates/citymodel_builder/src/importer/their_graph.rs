//! osm2streets' street graph beside our own (`graph/`), after each step. This goes when osm2streets' graph does.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

use abstutil::Timer;
use geom::Pt2D;
use osm2streets::osm::{NodeID, WayID};
use osm2streets::{IntersectionControl, IntersectionID, IntersectionKind, RoadID, StreetNetwork, TrafficInterruption, Transformation};
use streets_reader::osm_reader::Document;

use super::graph::{Graph, Junction, NodeNo, Road, RoadNo, Step};
use super::lanes::WayLane;
use super::their_lanes::{ours_from, use_our_lanes};
use super::{carry_signals_past_splits, config, read_streets};

/// What `graph_differences` found.
#[derive(Clone, Debug)]
pub struct GraphCheck {
    /// How many roads the ways were cut into.
    pub roads: usize,
    pub differences: Vec<GraphDifference>,
    /// The nodes where only one of the two joined the roads that meet, which `differences` has too.
    pub joins: Vec<JoinDifference>,
}

/// A node where two roads are joined in our graph or in osm2streets', and not in the other.
#[derive(Clone, Debug)]
pub struct JoinDifference {
    pub place: String,
    /// Ours joined them.
    pub joined: bool,
    /// The keys in whose value the two ways differ, and the two values.
    pub tags: BTreeMap<String, [String; 2]>,
}

/// A road or a junction that is not as osm2streets has it.
#[derive(Clone, Debug)]
pub struct GraphDifference {
    pub step: Step,
    pub kind: GraphKind,
    /// The ways and the nodes of OpenStreetMap.
    pub place: String,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GraphKind {
    RoadMissing,
    RoadAdded,
    Ends,
    Ways,
    /// The name, the kind of street, the layer or the speed.
    Says,
    Lanes,
    Line,
    CutBack,
    Middle,
    Swallowed,
    JunctionMissing,
    JunctionAdded,
    Nodes,
    Order,
    Signals,
    Outline,
    IsJunction,
}

/// How far apart two points or lengths may be and still be the same, in metres.
const SAME_M: f64 = 0.001;

/// Makes the graph of a file our way and osm2streets' way, and compares the two after each step.
pub fn graph_differences(osm: &[u8]) -> Result<GraphCheck, String> {
    let mut timer = Timer::throwaway();
    let (mut streets, doc, _) = read_streets(osm, None, config(), &mut timer)?;
    let mut check = GraphCheck { roads: streets.roads.len(), differences: Vec::new(), joins: Vec::new() };
    let config = streets.config.clone();
    let mut pairs = Vec::new();
    Graph::steps(&doc, &config, &mut |step, graph| {
        match step {
            Step::Cut => use_our_lanes(&mut streets, &doc),
            Step::Signals => carry_signals_past_splits(&mut streets, &doc),
            Step::Fold | Step::LastFold => streets.apply_transformations(vec![Transformation::CollapseShortRoads], &mut timer),
            Step::Join => streets.apply_transformations(vec![Transformation::CollapseDegenerateIntersections], &mut timer),
        }
        check.differences.extend(compare(step, graph, &streets));
        if step == Step::Fold {
            pairs = pairs_of(graph);
        } else if step == Step::Join {
            check.joins = join_differences(&pairs, graph, &streets, &doc);
        }
    });
    Ok(check)
}

/// The junctions of two roads, with the ways they are pieces of.
fn pairs_of(graph: &Graph) -> Vec<(NodeNo, [WayID; 2])> {
    let ways = |j: &Junction| match j.roads[..] {
        [a, b] => Some((j.id, [a, b].map(|road| graph.roads[&road].ways[0]))),
        _ => None,
    };
    graph.junctions.values().filter_map(ways).collect()
}

fn join_differences(pairs: &[(NodeNo, [WayID; 2])], graph: &Graph, streets: &StreetNetwork, doc: &Document) -> Vec<JoinDifference> {
    let mut found = Vec::new();
    for (at, pair) in pairs {
        let is_left = [graph.junctions.contains_key(at), streets.intersections.contains_key(&IntersectionID(at.0))];
        if is_left[0] == is_left[1] {
            continue;
        }
        let tags = pair.map(|way| doc.ways[&way].tags.inner());
        let keys: BTreeSet<&String> = tags.iter().flat_map(|tags| tags.keys()).collect();
        let values = keys.into_iter().map(|key| (key.clone(), tags.map(|tags| tags.get(key).cloned().unwrap_or_default())));
        found.push(JoinDifference { place: ways(pair), joined: !is_left[0], tags: values.filter(|(_, [a, b])| a != b).collect() });
    }
    found
}

/// How our graph differs from osm2streets', in the order of the numbers of its roads, then of its junctions.
fn compare(step: Step, graph: &Graph, streets: &StreetNetwork) -> Vec<GraphDifference> {
    let mut found = Vec::new();
    let mut tell = |kind, place: String, detail: String| found.push(GraphDifference { step, kind, place, detail });
    for (id, road) in &streets.roads {
        match graph.roads.get(&RoadNo(id.0)) {
            None => tell(GraphKind::RoadMissing, their_road(streets, road), String::new()),
            Some(ours) => road_differences(ours, road).into_iter().for_each(|(kind, detail)| tell(kind, our_road(graph, ours), detail)),
        }
    }
    for road in graph.roads.values().filter(|road| !streets.roads.contains_key(&RoadID(road.id.0))) {
        tell(GraphKind::RoadAdded, our_road(graph, road), String::new());
    }
    for (id, junction) in &streets.intersections {
        match graph.junctions.get(&NodeNo(id.0)) {
            None => tell(GraphKind::JunctionMissing, nodes(&junction.osm_ids), String::new()),
            Some(ours) => junction_differences(graph, ours, junction).into_iter().for_each(|(kind, detail)| tell(kind, nodes(&ours.nodes), detail)),
        }
    }
    for junction in graph.junctions.values().filter(|j| !streets.intersections.contains_key(&IntersectionID(j.id.0))) {
        tell(GraphKind::JunctionAdded, nodes(&junction.nodes), String::new());
    }
    found
}

/// The differences found of one road or junction, in words.
#[derive(Default)]
struct Told(Vec<(GraphKind, String)>);

impl Told {
    fn same<T: PartialEq + Debug>(&mut self, kind: GraphKind, ours: T, theirs: T) {
        if ours != theirs {
            self.0.push((kind, format!("ours {ours:?}, theirs {theirs:?}")));
        }
    }

    fn near(&mut self, kind: GraphKind, ours: &[Pt2D], theirs: &[Pt2D]) {
        if ours.len() != theirs.len() {
            self.0.push((kind, format!("ours has {} points, theirs {}", ours.len(), theirs.len())));
            return;
        }
        let farthest = ours.iter().zip(theirs).map(|(a, b)| a.dist_to(*b).inner_meters()).fold(0.0, f64::max);
        if farthest > SAME_M {
            self.0.push((kind, format!("{farthest:.3} m apart")));
        }
    }
}

fn road_differences(ours: &Road, theirs: &osm2streets::Road) -> Vec<(GraphKind, String)> {
    let mut told = Told::default();
    told.same(GraphKind::Ends, (ours.from.0, ours.to.0), (theirs.src_i.0, theirs.dst_i.0));
    told.same(GraphKind::Ways, &ours.ways, &theirs.osm_ids);
    told.same(GraphKind::Says, (&ours.name, &ours.highway, ours.layer, ours.speed), (&theirs.name, &theirs.highway_type, theirs.layer, theirs.speed_limit));
    told.same(GraphKind::Lanes, ours.lanes.to_vec(), theirs.lane_specs_ltr.iter().map(ours_from).collect::<Vec<WayLane>>());
    told.near(GraphKind::Line, ours.line.points(), theirs.reference_line.points());
    let cuts = [ours.cut_start - theirs.trim_start, ours.cut_end - theirs.trim_end].map(|by| by.inner_meters().abs());
    if cuts.iter().any(|by| *by > SAME_M) {
        let detail = format!("ours {} and {}, theirs {} and {}", ours.cut_start, ours.cut_end, theirs.trim_start, theirs.trim_end);
        told.0.push((GraphKind::CutBack, detail));
    }
    told.near(GraphKind::Middle, ours.middle.points(), theirs.center_line.points());
    told.same(GraphKind::Swallowed, ours.swallowed, theirs.internal_junction_road);
    let stops = [&theirs.stop_line_start, &theirs.stop_line_end].map(|stop| stop.interruption == TrafficInterruption::Signal);
    told.same(GraphKind::Signals, [ours.signals_start, ours.signals_end], stops);
    told.0
}

fn junction_differences(graph: &Graph, ours: &Junction, theirs: &osm2streets::Intersection) -> Vec<(GraphKind, String)> {
    let mut told = Told::default();
    told.same(GraphKind::Nodes, (&ours.nodes, ours.edge), (&theirs.osm_ids, theirs.is_map_edge()));
    told.same(GraphKind::Order, ours.roads.iter().map(|road| road.0).collect::<Vec<_>>(), theirs.roads.iter().map(|road| road.0).collect());
    let signals = theirs.control == IntersectionControl::Signalled;
    told.same(GraphKind::Signals, (ours.signals, ours.crossing), (signals, theirs.crossing.is_some()));
    told.near(GraphKind::Outline, ours.outline.get_outer_ring().points(), theirs.polygon.get_outer_ring().points());
    // osm2streets' answer looks at roads that are there
    if ours.roads.iter().all(|road| graph.roads.contains_key(road)) {
        told.same(GraphKind::IsJunction, graph.is_junction(ours.id), theirs.kind == IntersectionKind::Intersection);
    }
    told.0
}

fn our_road(graph: &Graph, road: &Road) -> String {
    let [from, to] = [road.from, road.to].map(|end| graph.junctions.get(&end).map_or_else(String::new, |junction| nodes(&junction.nodes)));
    format!("{} from {from} to {to}", ways(&road.ways))
}

fn their_road(streets: &StreetNetwork, road: &osm2streets::Road) -> String {
    let [from, to] = [road.src_i, road.dst_i].map(|end| streets.intersections.get(&end).map_or_else(String::new, |junction| nodes(&junction.osm_ids)));
    format!("{} from {from} to {to}", ways(&road.osm_ids))
}

fn ways(ids: &[WayID]) -> String {
    ids.iter().map(|id| format!("w{}", id.0)).collect::<Vec<_>>().join("+")
}

/// The nodes, or `the edge` where there are none.
fn nodes(ids: &[NodeID]) -> String {
    if ids.is_empty() { "the edge".into() } else { ids.iter().map(|id| format!("n{}", id.0)).collect::<Vec<_>>().join("+") }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLATEAU: &str = "../../tests/e2e/fixtures/plateau.osm.pbf";

    /// Every OpenStreetMap file the tests of the repository have.
    fn fixtures() -> Vec<std::path::PathBuf> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let files = ["tests/importer", "tests/importer/data", "../../tests/e2e/fixtures"].map(|dir| std::fs::read_dir(root.join(dir)).unwrap());
        files.into_iter().flatten().map(|file| file.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "osm" || e == "pbf")).collect()
    }

    #[test]
    fn each_step_is_the_same_on_the_fixtures() {
        let files = fixtures();
        assert!(files.len() > 15, "{files:?}");
        for file in files {
            let check = graph_differences(&std::fs::read(&file).unwrap()).unwrap();
            let some = &check.differences[..check.differences.len().min(5)];
            assert!(some.is_empty(), "{file:?}: {} differences, such as {some:#?}", check.differences.len());
        }
    }

    #[test]
    fn what_differs_is_told() {
        let (mut streets, doc, _) = read_streets(&std::fs::read(PLATEAU).unwrap(), None, config(), &mut Timer::throwaway()).unwrap();
        use_our_lanes(&mut streets, &doc);
        let kinds = |change: fn(&mut StreetNetwork)| {
            let mut streets = streets.clone();
            change(&mut streets);
            let mut kinds = Vec::new();
            Graph::steps(&doc, &streets.config.clone(), &mut |step, graph| {
                if step == Step::Cut {
                    kinds = compare(step, graph, &streets).into_iter().map(|d| d.kind).collect();
                }
            });
            kinds
        };
        fn road(streets: &mut StreetNetwork) -> &mut osm2streets::Road {
            streets.roads.values_mut().next().unwrap()
        }
        fn junction(streets: &mut StreetNetwork) -> &mut osm2streets::Intersection {
            streets.intersections.values_mut().next().unwrap()
        }
        assert_eq!(kinds(|_| ()), []);
        assert_eq!(kinds(|s| drop(s.roads.pop_first())), [GraphKind::RoadAdded]);
        assert_eq!(kinds(|s| drop(s.intersections.pop_first())), [GraphKind::JunctionAdded]);
        assert_eq!(kinds(|s| road(s).name = Some("Z".into())), [GraphKind::Says]);
        assert_eq!(kinds(|s| road(s).lane_specs_ltr[0].width = geom::Distance::meters(9.0)), [GraphKind::Lanes]);
        assert_eq!(kinds(|s| road(s).trim_start = geom::Distance::meters(99.0)), [GraphKind::CutBack]);
        assert_eq!(kinds(|s| road(s).internal_junction_road ^= true), [GraphKind::Swallowed]);
        assert_eq!(kinds(|s| road(s).reference_line = geom::PolyLine::dummy()), [GraphKind::Line]);
        assert_eq!(kinds(|s| road(s).center_line = geom::PolyLine::dummy()), [GraphKind::Middle]);
        assert_eq!(kinds(|s| road(s).stop_line_end.interruption = TrafficInterruption::DeadEnd), [GraphKind::Signals; 0], "only signals count");
        assert_eq!(kinds(|s| junction(s).roads.push(RoadID(99_999))), [GraphKind::Order]);
        assert_eq!(kinds(|s| junction(s).osm_ids.clear()), [GraphKind::Nodes]);
        assert_eq!(kinds(|s| junction(s).polygon = geom::Polygon::dummy()), [GraphKind::Outline]);
    }
}
