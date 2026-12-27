//! A service pattern matched to the streets it runs along, and its stops to the street and side they are on. No I/O.
use std::collections::BTreeMap;
use std::sync::Arc;

use cityloom_streetsmodel::catalogue::Side;
use cityloom_streetsmodel::{Network, NodeId, RoadId, street};

use crate::{ServicePattern, Stop};

/// A stop or a shape point farther than this from every road is left unmatched.
pub const MATCH_THRESHOLD_M: f64 = 30.0;

/// The latitude and longitude of the network's south-west corner, where its metres are measured from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Origin {
    pub south: f64,
    pub west: f64,
}

/// The turn taken at a junction, as the geometry has it, whichever side traffic keeps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// Under 30 degrees from the heading.
    Straight,
    Left,
    Right,
    /// Over 150 degrees from the heading.
    UTurn,
}

/// One road the pattern runs along.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub road: RoadId,
    /// Whether the pattern runs from the road's `edge.from` to its `edge.to`.
    pub forward: bool,
    /// How far the pattern's points on the road are from its centre line, on average.
    pub mean_distance_m: f64,
    /// The junction the pattern came through to reach the road and the turn it took there; `None` for the first step
    /// and for the first after a gap.
    pub entered: Option<(NodeId, Turn)>,
}

/// A stop matched to a road of the pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct StopMatch {
    pub stop_id: Arc<str>,
    pub road: RoadId,
    /// The side of the road the stop is on, facing the direction of travel.
    pub side: Side,
    /// CityLoom's stop there, by its position in the road's stops.
    pub street_stop: Option<usize>,
    /// From the road's centre line.
    pub distance_m: f64,
}

/// A service pattern as matched to a network.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternMatch {
    pub pattern_id: String,
    /// False for a pattern that does not run in the network; it has no steps.
    pub matched: bool,
    /// Whether the pattern has no shape, so that it was matched from its stops.
    pub from_stops_only: bool,
    pub steps: Vec<Step>,
    pub stops: Vec<StopMatch>,
    pub unmatched_stops: Vec<Arc<str>>,
    pub unmatched_shape_points: usize,
}

/// What was matched and what was not, over several patterns. A stop counts once for each pattern that calls there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MatchCounts {
    pub patterns: usize,
    pub unmatched_patterns: usize,
    pub stops: usize,
    pub unmatched_stops: usize,
}

/// The totals of `matches`.
pub fn match_counts(matches: &[PatternMatch]) -> MatchCounts {
    let _ = matches;
    MatchCounts::default()
}

/// Matches `pattern` to `network`.
///
/// `stops` is the feed's stops, sorted by id. `street_stops` is each road's CityLoom stops, with `from_mm` measured
/// from the road's `edge.from` end and `side` facing from `edge.from` to `edge.to`: a caller whose `Street` measures
/// from the other end converts them first.
pub fn match_pattern(
    pattern: &ServicePattern,
    stops: &[Stop],
    network: &Network,
    street_stops: &BTreeMap<RoadId, Vec<street::Stop>>,
    origin: Origin,
) -> PatternMatch {
    let _ = (stops, network, street_stops, origin);
    PatternMatch {
        pattern_id: pattern.id.clone(),
        matched: false,
        from_stops_only: false,
        steps: Vec::new(),
        stops: Vec::new(),
        unmatched_stops: Vec::new(),
        unmatched_shape_points: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_streetsmodel::street::{Stop as StreetStop, StopKind};
    use cityloom_streetsmodel::{Control, Direction, Edge, Junction, Lane, LaneKind, Point, Provenance, Road, RoadType, Zone};

    const ORIGIN: Origin = Origin { south: 45.5, west: -73.6 };
    const M_PER_DEGREE: f64 = 6_371_000.0 * std::f64::consts::PI / 180.0;

    fn lat_lon((x, y): (f64, f64)) -> (f64, f64) {
        (ORIGIN.south + y / M_PER_DEGREE, ORIGIN.west + x / (M_PER_DEGREE * ORIGIN.south.to_radians().cos()))
    }

    /// Each road is its id, its end nodes, its points and the direction of its one driving lane.
    type RoadSpec<'a> = (u32, u32, u32, &'a [(f64, f64)], Direction);

    fn network(specs: &[RoadSpec]) -> Network {
        let mut nodes = BTreeMap::new();
        let roads = specs
            .iter()
            .map(|&(id, from, to, points, direction)| {
                nodes.insert(from, points[0]);
                nodes.insert(to, points[points.len() - 1]);
                let lane =
                    Lane { kind: LaneKind::Driving, direction, width_m: 3.0, buffer_type: None, windows: vec![], ways: vec![], tracks: vec![], shape: vec![] };
                Road {
                    edge: Edge { id: RoadId(id), from: NodeId(from), to: NodeId(to) },
                    provenance: Provenance::default(),
                    against: Vec::new(),
                    name: format!("Rue {id}"),
                    road_type: RoadType::Local,
                    zones: vec![Zone::whole(vec![lane])],
                    points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
                }
            })
            .collect();
        let junctions = nodes
            .into_iter()
            .map(|(id, (x, y))| Junction { id: NodeId(id), provenance: Provenance::default(), position: Point::new(x, y), junction: false, control: Control::None })
            .collect();
        Network { junctions, roads, ..Network::default() }
    }

    fn two_way(id: u32, from: u32, to: u32, points: &[(f64, f64)]) -> RoadSpec<'_> {
        (id, from, to, points, Direction::Both)
    }

    fn stop(id: &str, at: (f64, f64)) -> Stop {
        let (lat, lon) = lat_lon(at);
        Stop { id: id.into(), name: id.to_string(), lat, lon }
    }

    fn pattern(shape: &[(f64, f64)], stop_ids: &[&str]) -> ServicePattern {
        ServicePattern {
            id: "r:0:0".into(),
            direction: 0,
            stops: stop_ids.iter().map(|&id| id.into()).collect(),
            shape: shape.iter().map(|&p| lat_lon(p)).collect(),
            departures: Vec::new(),
            timings: Vec::new(),
            service_days: Vec::new(),
        }
    }

    /// Matches a pattern along `shape` calling at `stops`, each an id and a place.
    fn matched(net: &Network, shape: &[(f64, f64)], stops: &[(&str, (f64, f64))]) -> PatternMatch {
        let mut feed: Vec<Stop> = stops.iter().map(|&(id, at)| stop(id, at)).collect();
        feed.sort_by(|a, b| a.id.cmp(&b.id));
        let ids: Vec<&str> = stops.iter().map(|&(id, _)| id).collect();
        match_pattern(&pattern(shape, &ids), &feed, net, &BTreeMap::new(), ORIGIN)
    }

    fn path(m: &PatternMatch) -> Vec<(u32, bool)> {
        m.steps.iter().map(|s| (s.road.0, s.forward)).collect()
    }

    fn turns(m: &PatternMatch) -> Vec<Option<(u32, Turn)>> {
        m.steps.iter().map(|s| s.entered.map(|(node, turn)| (node.0, turn))).collect()
    }

    fn sides(m: &PatternMatch) -> Vec<(&str, u32, Side)> {
        m.stops.iter().map(|s| (&*s.stop_id, s.road.0, s.side)).collect()
    }

    fn straight() -> Network {
        network(&[two_way(1, 1, 2, &[(0.0, 100.0), (300.0, 100.0)])])
    }

    #[test]
    fn a_straight_street_is_one_step_with_a_small_distance() {
        let m = matched(&straight(), &[(10.0, 101.0), (290.0, 101.0)], &[]);
        assert!(m.matched);
        assert!(!m.from_stops_only);
        assert_eq!(path(&m), [(1, true)]);
        assert!((m.steps[0].mean_distance_m - 1.0).abs() < 0.1, "{}", m.steps[0].mean_distance_m);
        assert_eq!(m.steps[0].entered, None);
        assert_eq!(m.unmatched_shape_points, 0);
    }

    #[test]
    fn stops_on_a_straight_street_get_the_side_of_travel() {
        let stops = [("a", (50.0, 108.0)), ("b", (200.0, 92.0))];
        let east = matched(&straight(), &[(0.0, 100.0), (300.0, 100.0)], &stops);
        assert_eq!(sides(&east), [("a", 1, Side::Left), ("b", 1, Side::Right)]);
        for s in &east.stops {
            assert!((s.distance_m - 8.0).abs() < 0.1, "{}", s.distance_m);
        }
        let west = matched(&straight(), &[(300.0, 100.0), (0.0, 100.0)], &[("b", (200.0, 92.0)), ("a", (50.0, 108.0))]);
        assert_eq!(sides(&west), [("b", 1, Side::Left), ("a", 1, Side::Right)]);
    }

    #[test]
    fn a_stop_is_matched_to_the_street_stop_there_when_there_is_one() {
        let street_stop = |side, from_mm| StreetStop { side, from_mm, length_mm: 12_000, kind: StopKind::Curb, shelter: false, name: None };
        let theirs = BTreeMap::from([(RoadId(1), vec![street_stop(Side::Left, 46_000), street_stop(Side::Right, 46_000), street_stop(Side::Right, 190_000)])]);
        let places = [("near", (55.0, 92.0)), ("none", (130.0, 92.0)), ("opposite", (195.0, 108.0))];
        let feed: Vec<Stop> = places.iter().map(|&(id, at)| stop(id, at)).collect();
        let found = |shape: &[(f64, f64)], ids: &[&str]| {
            let m = match_pattern(&pattern(shape, ids), &feed, &straight(), &theirs, ORIGIN);
            m.stops.iter().map(|s| s.street_stop).collect::<Vec<_>>()
        };
        assert_eq!(found(&[(0.0, 100.0), (300.0, 100.0)], &["near", "none", "opposite"]), [Some(1), None, None]);
        // travelling the other way, the same curbs are on the other hand but are still the same stops
        assert_eq!(found(&[(300.0, 100.0), (0.0, 100.0)], &["opposite", "none", "near"]), [None, None, Some(1)]);
    }

    /// Road 1 runs east to node 2, where 2 runs north, 3 south, 4 on east.
    fn crossroads() -> Network {
        network(&[
            two_way(1, 1, 2, &[(0.0, 200.0), (200.0, 200.0)]),
            two_way(2, 2, 3, &[(200.0, 200.0), (200.0, 400.0)]),
            two_way(3, 2, 4, &[(200.0, 200.0), (200.0, 0.0)]),
            two_way(4, 2, 5, &[(200.0, 200.0), (400.0, 200.0)]),
        ])
    }

    #[test]
    fn a_turn_at_a_junction_is_recorded() {
        let turned = |end: (f64, f64)| {
            let m = matched(&crossroads(), &[(20.0, 200.0), (200.0, 200.0), end], &[]);
            (path(&m), turns(&m))
        };
        assert_eq!(turned((200.0, 380.0)), (vec![(1, true), (2, true)], vec![None, Some((2, Turn::Left))]));
        assert_eq!(turned((200.0, 20.0)), (vec![(1, true), (3, true)], vec![None, Some((2, Turn::Right))]));
        assert_eq!(turned((380.0, 200.0)), (vec![(1, true), (4, true)], vec![None, Some((2, Turn::Straight))]));
    }

    #[test]
    fn a_shape_that_doubles_back_is_a_u_turn() {
        let m = matched(&straight(), &[(20.0, 100.0), (300.0, 100.0), (20.0, 100.0)], &[]);
        assert_eq!(path(&m), [(1, true), (1, false)]);
        assert_eq!(turns(&m), [None, Some((2, Turn::UTurn))]);
    }

    #[test]
    fn a_street_shorter_than_the_sampling_is_still_a_step() {
        let net = network(&[
            two_way(1, 1, 2, &[(0.0, 100.0), (100.0, 100.0)]),
            two_way(2, 2, 3, &[(100.0, 100.0), (104.0, 100.0)]),
            two_way(3, 3, 4, &[(104.0, 100.0), (200.0, 100.0)]),
        ]);
        let m = matched(&net, &[(3.0, 100.0), (197.0, 100.0)], &[]);
        assert_eq!(path(&m), [(1, true), (2, true), (3, true)]);
    }

    /// Two parallel two-way streets 12 m apart, joined at both ends.
    fn parallels() -> Network {
        network(&[
            two_way(1, 1, 2, &[(0.0, 100.0), (400.0, 100.0)]),
            two_way(2, 3, 4, &[(0.0, 112.0), (400.0, 112.0)]),
            two_way(3, 1, 3, &[(0.0, 100.0), (0.0, 112.0)]),
            two_way(4, 2, 4, &[(400.0, 100.0), (400.0, 112.0)]),
        ])
    }

    #[test]
    fn of_two_close_parallel_streets_the_shape_picks_the_one_it_follows() {
        let m = matched(&parallels(), &[(50.0, 101.0), (190.0, 101.0), (200.0, 109.0), (210.0, 101.0), (350.0, 101.0)], &[]);
        assert_eq!(path(&m), [(1, true)]);
    }

    #[test]
    fn a_stop_between_parallel_streets_picks_the_nearer_one() {
        let net = network(&[
            two_way(1, 1, 2, &[(0.0, 100.0), (200.0, 100.0)]),
            two_way(2, 2, 3, &[(200.0, 100.0), (200.0, 112.0)]),
            two_way(3, 3, 4, &[(200.0, 112.0), (0.0, 112.0)]),
        ]);
        let m = matched(&net, &[(20.0, 100.0), (200.0, 100.0), (200.0, 112.0), (20.0, 112.0)], &[("a", (60.0, 104.0)), ("b", (60.0, 109.0))]);
        assert_eq!(sides(&m).iter().map(|&(id, road, _)| (id, road)).collect::<Vec<_>>(), [("a", 1), ("b", 3)]);
    }

    #[test]
    fn a_stop_by_a_corner_stays_on_the_street_the_route_runs_on() {
        // 4 m from the cross street, which the route does not take, and 8 m from its own
        let m = matched(&crossroads(), &[(20.0, 200.0), (380.0, 200.0)], &[("a", (196.0, 192.0))]);
        assert_eq!(sides(&m), [("a", 1, Side::Right)]);
    }

    #[test]
    fn a_route_out_and_back_gives_each_stop_the_side_it_stands_on() {
        let stops = [("out", (150.0, 92.0)), ("back", (150.0, 108.0))];
        let m = matched(&straight(), &[(20.0, 100.0), (300.0, 100.0), (20.0, 100.0)], &stops);
        assert_eq!(sides(&m), [("out", 1, Side::Right), ("back", 1, Side::Right)]);
    }

    /// A one-way pair 20 m apart: road 1 runs east, road 2 (drawn eastward) runs west.
    fn pair() -> Network {
        network(&[
            (1, 1, 2, &[(0.0, 100.0), (300.0, 100.0)], Direction::Forward),
            (2, 3, 4, &[(0.0, 120.0), (300.0, 120.0)], Direction::Backward),
        ])
    }

    #[test]
    fn a_one_way_pair_is_matched_by_direction() {
        // the shape runs midway, nearer neither
        let east = matched(&pair(), &[(20.0, 110.0), (280.0, 110.0)], &[]);
        assert_eq!(path(&east), [(1, true)]);
        let west = matched(&pair(), &[(280.0, 110.0), (20.0, 110.0)], &[]);
        assert_eq!(path(&west), [(2, false)]);
        // nearer the street that runs the wrong way, it is still not taken
        let against = matched(&pair(), &[(280.0, 108.0), (20.0, 108.0)], &[]);
        assert_eq!(path(&against), [(2, false)]);
    }

    #[test]
    fn a_shape_that_leaves_the_area_leaves_its_outside_points_out_and_counts_them() {
        let m = matched(&straight(), &[(20.0, 100.0), (150.0, 100.0), (280.0, 100.0), (280.0, 300.0)], &[("out", (280.0, 300.0))]);
        assert!(m.matched);
        assert_eq!(path(&m), [(1, true)]);
        assert_eq!(m.unmatched_shape_points, 1);
        assert_eq!(m.unmatched_stops, [Arc::from("out")]);
    }

    #[test]
    fn a_shape_that_comes_back_is_not_joined_through_streets_it_did_not_take() {
        // out past the end of road 1 and back in on road 3, which road 2 would join
        let net = network(&[
            two_way(1, 1, 2, &[(0.0, 100.0), (100.0, 100.0)]),
            two_way(2, 2, 3, &[(100.0, 100.0), (200.0, 100.0)]),
            two_way(3, 3, 4, &[(200.0, 100.0), (300.0, 100.0)]),
        ]);
        let shape = [(10.0, 100.0), (90.0, 100.0), (90.0, 200.0), (210.0, 200.0), (210.0, 100.0), (290.0, 100.0)];
        let m = matched(&net, &shape, &[]);
        assert_eq!(path(&m), [(1, true), (3, true)]);
        assert_eq!(turns(&m), [None, None]);
    }

    #[test]
    fn a_shape_wholly_outside_leaves_the_pattern_unmatched() {
        let m = matched(&straight(), &[(20.0, 500.0), (280.0, 500.0)], &[]);
        assert!(!m.matched);
        assert!(m.steps.is_empty());
        assert_eq!(m.unmatched_shape_points, 2);
        assert_eq!(match_counts(&[m]).unmatched_patterns, 1);
    }

    #[test]
    fn a_shape_mostly_outside_is_unmatched_but_keeps_the_stops_it_passes() {
        let m = matched(&straight(), &[(200.0, 100.0), (290.0, 100.0), (290.0, 400.0), (290.0, 500.0), (290.0, 600.0)], &[("in", (250.0, 92.0))]);
        assert!(!m.matched);
        assert!(m.steps.is_empty());
        assert_eq!(sides(&m), [("in", 1, Side::Right)]);
    }

    #[test]
    fn a_stop_beyond_the_threshold_is_left_unmatched_and_counted() {
        let stops = [("near", (50.0, 90.0)), ("far", (150.0, 100.0 - MATCH_THRESHOLD_M - 10.0))];
        let m = matched(&straight(), &[(20.0, 100.0), (280.0, 100.0)], &stops);
        assert_eq!(sides(&m), [("near", 1, Side::Right)]);
        assert_eq!(m.unmatched_stops, [Arc::from("far")]);
        assert_eq!(match_counts(&[m]), MatchCounts { patterns: 1, unmatched_patterns: 0, stops: 2, unmatched_stops: 1 });
    }

    #[test]
    fn a_pattern_without_a_shape_is_matched_from_its_stops_alone() {
        let m = matched(&crossroads(), &[], &[("a", (50.0, 192.0)), ("b", (208.0, 350.0))]);
        assert!(m.matched);
        assert!(m.from_stops_only);
        assert_eq!(path(&m), [(1, true), (2, true)]);
        assert_eq!(turns(&m), [None, Some((2, Turn::Left))]);
        assert_eq!(sides(&m), [("a", 1, Side::Right), ("b", 2, Side::Right)]);
        assert!((m.steps[0].mean_distance_m - 8.0).abs() < 0.1, "{}", m.steps[0].mean_distance_m);
    }

    #[test]
    fn from_stops_alone_the_way_goes_past_a_stop_that_is_left_out() {
        let m = matched(&crossroads(), &[], &[("a", (50.0, 192.0)), ("far", (100.0, 300.0)), ("b", (350.0, 192.0))]);
        assert_eq!(path(&m), [(1, true), (4, true)]);
        assert_eq!(m.unmatched_stops, [Arc::from("far")]);
    }

    #[test]
    fn from_stops_alone_the_way_between_stops_respects_one_way_roads() {
        // two ways from road 1 to road 4: road 2 is shorter but runs the wrong way, road 3 goes round
        let net = network(&[
            two_way(1, 1, 2, &[(0.0, 100.0), (100.0, 100.0)]),
            (2, 3, 2, &[(300.0, 100.0), (100.0, 100.0)], Direction::Forward),
            (3, 2, 3, &[(100.0, 100.0), (100.0, 250.0), (300.0, 250.0), (300.0, 100.0)], Direction::Forward),
            two_way(4, 3, 4, &[(300.0, 100.0), (400.0, 100.0)]),
        ]);
        let m = matched(&net, &[], &[("a", (50.0, 92.0)), ("b", (350.0, 92.0))]);
        assert_eq!(path(&m), [(1, true), (3, true), (4, true)]);
    }

    #[test]
    fn a_pattern_with_no_shape_and_no_stop_in_the_area_is_unmatched() {
        let m = matched(&straight(), &[], &[("a", (50.0, 500.0)), ("b", (250.0, 500.0))]);
        assert!(!m.matched);
        assert!(m.from_stops_only);
        assert!(m.steps.is_empty() && m.stops.is_empty());
        assert_eq!(m.unmatched_stops.len(), 2);
    }

    #[test]
    fn the_same_input_gives_the_same_match() {
        let net = network(&[two_way(9, 3, 4, &[(0.0, 110.0), (300.0, 110.0)]), two_way(2, 1, 2, &[(0.0, 90.0), (300.0, 90.0)])]);
        let run = || matched(&net, &[(20.0, 100.0), (280.0, 100.0)], &[("a", (100.0, 100.0))]);
        let first = run();
        assert_eq!(first, run());
        assert_eq!(path(&first), [(2, true)], "equally near: the lower road id");
        assert_eq!(first.stops[0].road, RoadId(2));
    }

    #[test]
    fn a_stop_id_the_feed_does_not_hold_is_unmatched() {
        let m = match_pattern(&pattern(&[(20.0, 100.0), (280.0, 100.0)], &["ghost"]), &[], &straight(), &BTreeMap::new(), ORIGIN);
        assert!(m.stops.is_empty());
        assert_eq!(m.unmatched_stops, [Arc::from("ghost")]);
    }

    #[test]
    fn counts_add_up_over_several_matches() {
        let net = straight();
        let all = [
            matched(&net, &[(20.0, 100.0), (280.0, 100.0)], &[("a", (50.0, 92.0))]),
            matched(&net, &[(20.0, 500.0), (280.0, 500.0)], &[("b", (50.0, 500.0))]),
            matched(&net, &[(20.0, 100.0), (280.0, 100.0)], &[("c", (50.0, 92.0)), ("d", (50.0, 500.0))]),
        ];
        assert_eq!(match_counts(&all), MatchCounts { patterns: 3, unmatched_patterns: 1, stops: 4, unmatched_stops: 2 });
    }
}
