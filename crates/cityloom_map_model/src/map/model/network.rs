//! Run the registered map plugins over one shared network index, for the map and the design review report.

use cityloom_map_plugin::network::{Ctx, LineStop, NetworkReport};
use cityloom_transitmodel::routes::RouteRead;
use cityloom_util_text_model::i18n::Args;
use cityloom_util_text_model::said::Said;

use crate::city::model::NetworkRead;

pub fn check(read: &NetworkRead, routes: &[RouteRead]) -> NetworkReport {
    let ctx = Ctx::new(read);
    let mut report = NetworkReport::default();
    for plugin in crate::maps::MAPS {
        plugin.check(&ctx, routes, &mut report);
    }
    // Keep the rule order independent of plugin registration, and the order of places within each rule.
    report.findings.sort_by_key(|finding| finding.rule);
    report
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
    use crate::standards::model::{Field, MAX_BLOCK_MM, MAX_CROSSING_WIDTH_MM, Standards};
    use cityloom_map_plugin::network::{Check, NetworkFinding, PlaceKind, RouteCoverage, Severity, StopTally};
    use cityloom_transitmodel::routes::{RouteRun, RouteStop};
    use cityloom_util_text_model::said::Arg;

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
    fn the_complete_report_keeps_rule_order_across_plugins() {
        let mut first = with_bike(street(1, 1, 2));
        first.ends[1].bus = true;
        first.length_mm = 400_000;
        let mut second = street(2, 2, 3);
        second.pedestrian = true;
        second.walkway_ok = false;
        let read = NetworkRead { streets: vec![first, second], nodes: vec![] };
        let report = check(&read, &[]);
        let rules: Vec<_> = report.findings.iter().map(|finding| finding.rule).collect();
        assert_eq!(rules, [Check::Cycling, Check::Access, Check::Transit, Check::Walking]);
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
    fn lane_count(n: i64) -> Arg {
        Arg::Said(Box::new(Said::new("net-lanes").with("n", Arg::Num(n))))
    }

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
        assert_eq!(limit(&lanes[0], "step"), Some(lane_count(1)));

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
        assert_eq!(limit(&of(&r, Check::Lanes)[0], "step"), Some(lane_count(2)));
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
