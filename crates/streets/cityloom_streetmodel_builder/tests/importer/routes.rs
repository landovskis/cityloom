//! OpenStreetMap's bus routes, kept on the streets and junctions they use.

use std::ops::Deref;

use cityloom_streetmodel_builder::importer::{self, BusRoutes, BusUse, Direction, Junction, Network, NetworkTile, NodeId, Road, TransitTile};

/// The map the tests run on: Main Street runs east (way 10: nodes 1, 2, 3, 6), Side Street goes north from node 2 (way
/// 20: 2, 4) and North Street north from node 3 (way 30: 3, 5).
///
/// ```text
///         4           5
///         |           |
///   1 --- 2 --------- 3 --- 6
/// ```
const NODES: [(i64, f64, f64); 6] = [(1, 0.0, 0.0), (2, 1.0, 0.0), (3, 3.0, 0.0), (6, 4.0, 0.0), (4, 1.0, 2.0), (5, 3.0, 2.0)];

type Tags<'a> = &'a [(&'a str, &'a str)];
/// An id, its nodes and its name; none for a way with no name, which is no street of the network.
type Way<'a> = (i64, &'a [i64], Option<&'a str>);

const MAIN: Way = (10, &[1, 2, 3, 6], Some("Main Street"));
const SIDE: Way = (20, &[2, 4], Some("Side Street"));
const NORTH: Way = (30, &[3, 5], Some("North Street"));
const STREETS: [Way; 3] = [MAIN, SIDE, NORTH];

const BUS: Tags = &[("type", "route"), ("route", "bus"), ("public_transport:version", "2")];

fn tags(tags: Tags) -> String {
    tags.iter().map(|(k, v)| format!(r#"<tag k="{k}" v="{v}"/>"#)).collect()
}

/// A route of these ways in order, each with no role.
fn route(id: i64, ways: &[i64], of: Tags) -> String {
    let members: Vec<(i64, &str)> = ways.iter().map(|&way| (way, "")).collect();
    with_roles(id, &members, of)
}

fn with_roles(id: i64, ways: &[(i64, &str)], of: Tags) -> String {
    let members: String = ways.iter().map(|(way, role)| format!(r#"<member type="way" ref="{way}" role="{role}"/>"#)).collect();
    format!(r#"<relation id="{id}">{members}{}</relation>"#, tags(of))
}

fn osm(nodes: &[(i64, f64, f64)], ways: &[Way], relations: &[String]) -> String {
    let nodes: String = nodes.iter().map(|(id, x, y)| format!(r#"<node id="{id}" lat="{}" lon="{}"/>"#, 45.501 + y * 0.001, -73.599 + x * 0.001)).collect();
    let ways: String = ways
        .iter()
        .map(|(id, of, name)| {
            let of: String = of.iter().map(|node| format!(r#"<nd ref="{node}"/>"#)).collect();
            let name = name.map_or_else(String::new, |name| tags(&[("name", name)]));
            format!(r#"<way id="{id}">{of}{}{name}</way>"#, tags(&[("highway", "residential")]))
        })
        .collect();
    let bounds = r#"<bounds minlat="45.5" minlon="-73.6" maxlat="45.51" maxlon="-73.59"/>"#;
    format!(r#"<?xml version="1.0"?><osm>{bounds}{nodes}{ways}{}</osm>"#, relations.concat())
}

/// The file with one more tag on a way.
fn tagged(file: &str, way: i64, tag: (&str, &str)) -> String {
    file.replace(&format!(r#"<way id="{way}">"#), &format!(r#"<way id="{way}">{}"#, tags(&[tag])))
}

/// What the importer reads: the network, and the bus routes beside it.
struct Read {
    net: Network,
    buses: BusRoutes,
}

impl Deref for Read {
    type Target = Network;
    fn deref(&self) -> &Network {
        &self.net
    }
}

fn import(file: &[u8]) -> Read {
    let (net, _, buses) = importer::import_with_routes(file).unwrap();
    Read { net, buses }
}

fn read(ways: &[Way], relations: &[String]) -> Read {
    import(osm(&NODES, ways, relations).as_bytes())
}

/// The junction standing for this OSM node.
fn junction(net: &Network, node: i64) -> &Junction {
    net.junctions.iter().find(|j| j.provenance.nodes().any(|n| n.id == node)).unwrap_or_else(|| panic!("no junction at node {node}"))
}

/// The road between the junctions of these OSM nodes, and whether it is drawn from the first to the second.
fn road(net: &Network, a: i64, b: i64) -> (&Road, bool) {
    let (a_id, b_id): (NodeId, NodeId) = (junction(net, a).id, junction(net, b).id);
    let found = net.roads.iter().find(|r| (r.edge.from, r.edge.to) == (a_id, b_id) || (r.edge.from, r.edge.to) == (b_id, a_id));
    let road = found.unwrap_or_else(|| panic!("no road between nodes {a} and {b}"));
    (road, road.edge.from == a_id)
}

/// How the routes use the road from node `a` to node `b`: each route with whether it runs from `a` to `b` or the other
/// way (`Some("->")`, `Some("<-")`, `Some("<->")`), or none where the data does not tell.
fn uses(net: &Read, a: i64, b: i64) -> Vec<(i64, Option<&'static str>)> {
    let (road, drawn_from_a) = road(net, a, b);
    let word = |travel: Direction| match (travel, drawn_from_a) {
        (Direction::Both, _) => "<->",
        (Direction::Forward, true) | (Direction::Backward, false) => "->",
        _ => "<-",
    };
    net.buses.on_road(road.edge.id).iter().map(|bus| (bus.route, bus.travel.map(word))).collect()
}

fn routes_at(net: &Read, node: i64) -> Vec<i64> {
    net.buses.at_junction(junction(net, node).id).to_vec()
}

#[test]
fn a_route_is_kept_on_every_street_and_junction_it_uses_with_the_way_it_runs() {
    // down Side Street, east on Main, up North Street
    let net = read(&STREETS, &[route(100, &[20, 10, 30], BUS)]);
    assert_eq!(uses(&net, 4, 2), [(100, Some("->"))]);
    assert_eq!(uses(&net, 2, 3), [(100, Some("->"))]);
    assert_eq!(uses(&net, 3, 5), [(100, Some("->"))]);
    // Main Street's way goes on past both turns, where the route does not
    assert_eq!((uses(&net, 1, 2), uses(&net, 3, 6)), (vec![], vec![]));
    for node in [4, 2, 3, 5] {
        assert_eq!(routes_at(&net, node), [100], "node {node}");
    }
    assert_eq!((routes_at(&net, 1), routes_at(&net, 6)), (vec![], vec![]));
    let kept = net.buses.route(100).expect("the route");
    assert_eq!((kept.missing, kept.gaps), (0, 0));
}

#[test]
fn the_way_back_runs_the_other_way_and_the_two_are_listed_in_order() {
    let net = read(&STREETS, &[route(101, &[30, 10, 20], BUS), route(100, &[20, 10, 30], BUS)]);
    assert_eq!(uses(&net, 2, 3), [(100, Some("->")), (101, Some("<-"))]);
    assert_eq!(uses(&net, 4, 2), [(100, Some("->")), (101, Some("<-"))]);
}

#[test]
fn a_way_drawn_against_the_route_does_not_turn_it_round() {
    let east_to_west: Way = (10, &[6, 3, 2, 1], Some("Main Street"));
    let net = read(&[east_to_west, SIDE, NORTH], &[route(100, &[20, 10, 30], BUS)]);
    assert_eq!(uses(&net, 2, 3), [(100, Some("->"))]);
}

#[test]
fn a_street_of_two_ways_says_which_way_the_route_runs_on_it() {
    // nodes 2 and 3 with a plain split between them: one road of two ways that meet head on
    let nodes = [NODES.as_slice(), &[(7, 2.0, 0.0)]].concat();
    let ways: [Way; 4] = [(10, &[1, 2, 7], Some("Main Street")), (11, &[6, 3, 7], Some("Main Street")), SIDE, NORTH];
    let net = import(osm(&nodes, &ways, &[route(100, &[20, 10, 11, 30], BUS)]).as_bytes());
    assert_eq!(uses(&net, 2, 3), [(100, Some("->"))]);
}

#[test]
fn a_route_that_ends_within_a_block_is_kept_on_that_street() {
    let nodes = [NODES.as_slice(), &[(7, 2.0, 0.0)]].concat();
    let ways: [Way; 5] = [(10, &[1, 2], Some("Main Street")), (11, &[2, 7], Some("Main Street")), (12, &[7, 3, 6], Some("Main Street")), SIDE, NORTH];
    let net = import(osm(&nodes, &ways, &[route(100, &[20, 11], BUS)]).as_bytes());
    assert_eq!(uses(&net, 2, 3), [(100, Some("->"))]);
    assert_eq!(uses(&net, 1, 2), vec![]);
    assert_eq!(routes_at(&net, 3), Vec::<i64>::new());
}

#[test]
fn a_way_joined_partway_at_the_end_of_a_route_is_kept_whole_with_no_direction() {
    let nodes = [NODES.as_slice(), &[(7, 2.0, 0.0)]].concat();
    let ways: [Way; 4] = [(10, &[1, 2, 7], Some("Main Street")), (11, &[7, 3, 6], Some("Main Street")), SIDE, NORTH];
    let net = import(osm(&nodes, &ways, &[route(100, &[20, 10], BUS)]).as_bytes());
    // which way it turns at node 2 is not told
    assert_eq!((uses(&net, 1, 2), uses(&net, 2, 3)), (vec![(100, None)], vec![(100, None)]));
}

#[test]
fn a_way_that_is_no_street_of_the_network_is_counted_and_the_rest_kept() {
    let unnamed: Way = (30, &[3, 5], None);
    let net = read(&[MAIN, SIDE, unnamed], &[route(100, &[20, 10, 30], BUS), route(101, &[99, 20, 10], BUS)]);
    assert_eq!(uses(&net, 2, 3).iter().map(|u| u.0).collect::<Vec<_>>(), [100, 101]);
    assert_eq!(net.buses.route(100).unwrap().missing, 1, "a way with no name");
    assert_eq!(net.buses.route(101).unwrap().missing, 1, "a way the data lacks");
}

#[test]
fn ways_listed_out_of_order_are_kept_and_counted_with_no_direction_guessed() {
    // Side and North do not meet: Main, which joins them, is listed last
    let net = read(&STREETS, &[route(100, &[20, 30, 10], BUS)]);
    assert_eq!(uses(&net, 4, 2), [(100, None)]);
    assert_eq!(net.buses.route(100).unwrap().gaps, 1);
    assert!(uses(&net, 2, 3).iter().any(|u| u.0 == 100));
}

#[test]
fn a_route_of_the_old_scheme_says_no_direction() {
    let old: Tags = &[("type", "route"), ("route", "bus")];
    let net = read(&STREETS, &[route(100, &[20, 10, 30], old)]);
    assert_eq!(uses(&net, 2, 3), [(100, None)]);
    assert_eq!(routes_at(&net, 2), [100]);
}

#[test]
fn stops_and_platforms_are_not_the_routes_path() {
    let members = [(99, "platform"), (98, "platform_exit_only"), (97, "stop"), (20, ""), (10, "forward"), (30, "")];
    let net = read(&STREETS, &[with_roles(100, &members, BUS)]);
    assert_eq!(uses(&net, 2, 3), [(100, Some("->"))]);
    assert_eq!((net.buses.route(100).unwrap().missing, net.buses.route(100).unwrap().gaps), (0, 0));
}

#[test]
fn a_route_is_named_by_its_own_tags_and_else_by_its_route_masters() {
    let own: Tags = &[("type", "route"), ("route", "bus"), ("ref", "24"), ("to", "Victoria")];
    let master = format!(
        r#"<relation id="200"><member type="relation" ref="100" role=""/><member type="relation" ref="101" role=""/>{}</relation>"#,
        tags(&[("type", "route_master"), ("route_master", "bus"), ("ref", "24M"), ("name", "Sherbrooke"), ("operator", "STM")])
    );
    let net = read(&STREETS, &[route(100, &[20, 10], own), route(101, &[10, 20], BUS), master]);
    let first = net.buses.route(100).unwrap();
    assert_eq!(
        (first.reference.as_deref(), first.name.as_deref(), first.operator.as_deref(), first.destination.as_deref()),
        (Some("24"), Some("Sherbrooke"), Some("STM"), Some("Victoria"))
    );
    assert_eq!(net.buses.route(101).unwrap().reference.as_deref(), Some("24M"));
    assert!(net.buses.route(200).is_none(), "a master is no route of its own");
}

#[test]
fn a_tram_route_is_not_a_bus_route_and_a_route_with_no_street_is_not_kept() {
    let tram: Tags = &[("type", "route"), ("route", "tram")];
    let net = read(&STREETS, &[route(100, &[20, 10], tram), route(101, &[99], BUS)]);
    assert!(net.buses == BusRoutes::default(), "{:?}", net.buses);
}

#[test]
fn routes_add_no_street_and_change_none() {
    let with = read(&STREETS, &[route(100, &[20, 10, 30], BUS)]);
    assert!(!with.buses.is_empty());
    assert_eq!(with.net, read(&STREETS, &[]).net);
}

#[test]
fn a_route_round_a_roundabout_takes_the_part_it_drives() {
    // a named ring through nodes 2, 7, 3 and 8, driven one way; the route comes in from node 1 and leaves by node 6
    let nodes = [(1, 0.0, 1.0), (2, 1.0, 1.0), (7, 2.0, 0.0), (3, 3.0, 1.0), (8, 2.0, 2.0), (6, 4.0, 1.0)];
    let ways: [Way; 3] = [(10, &[1, 2], Some("Main Street")), (50, &[2, 7, 3, 8, 2], Some("Ring")), (40, &[3, 6], Some("East Street"))];
    let file = tagged(&osm(&nodes, &ways, &[route(100, &[10, 50, 40], BUS)]), 50, ("junction", "roundabout"));
    let net = import(file.as_bytes());
    let ring: Vec<_> = net.roads.iter().filter(|r| r.name == "Ring").collect();
    assert_eq!(ring.len(), 2, "cut where the streets meet it");
    let south = |r: &Road| r.points.iter().map(|p| p.y_m()).fold(f64::INFINITY, f64::min);
    let (used, unused): (Vec<&Road>, Vec<&Road>) = ring.into_iter().partition(|r| !net.buses.on_road(r.edge.id).is_empty());
    assert_eq!((used.len(), unused.len()), (1, 1));
    // the southern half, from node 2 by node 7 to node 3
    assert!(south(used[0]) < south(unused[0]));
}

#[test]
fn a_spur_a_route_drives_to_its_end_and_back_is_run_both_ways() {
    // Side Street is drawn from Main Street, with a bend halfway
    let nodes = [NODES.as_slice(), &[(8, 1.1, 1.0)]].concat();
    let ways: [Way; 4] = [(10, &[1, 2], Some("Main Street")), (11, &[2, 3, 6], Some("Main Street")), (20, &[2, 8, 4], Some("Side Street")), NORTH];
    let net = import(osm(&nodes, &ways, &[route(100, &[10, 20, 20, 11], BUS)]).as_bytes());
    assert_eq!(uses(&net, 2, 4), [(100, Some("<->"))]);
    assert_eq!((uses(&net, 1, 2), uses(&net, 2, 3)), (vec![(100, Some("->"))], vec![(100, Some("->"))]));
}

#[test]
fn a_way_listed_twice_that_the_route_joined_partway_says_no_direction() {
    // where it turned round on Main Street is not told
    let net = read(&STREETS, &[route(100, &[30, 10, 10, 20], BUS)]);
    assert_eq!((uses(&net, 1, 2), uses(&net, 2, 3)), (vec![(100, None)], vec![(100, None)]));
}

#[test]
fn ways_that_meet_twice_say_no_direction_where_it_is_not_told_which_meeting_is_driven() {
    // a crescent off Main Street, met at nodes 2 and 3
    let nodes = [NODES.as_slice(), &[(7, 2.0, -1.0)]].concat();
    let ways: [Way; 3] = [MAIN, NORTH, (60, &[2, 7, 3], Some("Crescent"))];
    let net = import(osm(&nodes, &ways, &[route(100, &[10, 60, 30], BUS)]).as_bytes());
    let travels: Vec<_> = net.roads.iter().filter(|r| r.name != "North Street").flat_map(|r| net.buses.on_road(r.edge.id)).map(|b| b.travel).collect();
    assert!(!travels.is_empty() && travels.iter().all(Option::is_none), "{travels:?}");
}

#[test]
fn a_loop_street_not_tagged_one_way_is_kept_whole_with_no_direction() {
    let nodes = [(1, 0.0, 1.0), (2, 1.0, 1.0), (7, 2.0, 0.0), (3, 3.0, 1.0), (8, 2.0, 2.0), (6, 4.0, 1.0)];
    let ways: [Way; 3] = [(10, &[1, 2], Some("Main Street")), (50, &[2, 7, 3, 8, 2], Some("Ring")), (40, &[3, 6], Some("East Street"))];
    let net = import(osm(&nodes, &ways, &[route(100, &[10, 50, 40], BUS)]).as_bytes());
    for road in net.roads.iter().filter(|r| r.name == "Ring") {
        assert_eq!(net.buses.on_road(road.edge.id), [BusUse { route: 100, travel: None }]);
    }
}

#[test]
fn a_loop_drawn_against_its_one_way_is_driven_against_its_drawing() {
    let nodes = [(1, 0.0, 1.0), (2, 1.0, 1.0), (7, 2.0, 0.0), (3, 3.0, 1.0), (8, 2.0, 2.0), (6, 4.0, 1.0)];
    let ways: [Way; 3] = [(10, &[1, 2], Some("Main Street")), (50, &[2, 8, 3, 7, 2], Some("Ring")), (40, &[3, 6], Some("East Street"))];
    let file = tagged(&osm(&nodes, &ways, &[route(100, &[10, 50, 40], BUS)]), 50, ("oneway", "-1"));
    let net = import(file.as_bytes());
    let used: Vec<&Road> = net.roads.iter().filter(|r| r.name == "Ring" && !net.buses.on_road(r.edge.id).is_empty()).collect();
    assert_eq!(used.len(), 1);
    // the southern half, though the drawing runs from node 2 to node 3 by the north
    assert!(used[0].points.iter().any(|p| p.y_m() < junction(&net, 2).position.y_m() - 50.0));
}

#[test]
fn a_way_beside_one_the_data_lacks_is_kept_whole_with_no_direction() {
    let ways: [Way; 4] = [(10, &[1, 2], Some("Main Street")), (11, &[2, 3, 6], Some("Main Street")), SIDE, NORTH];
    let net = read(&ways, &[route(100, &[20, 11, 999], BUS)]);
    assert_eq!((uses(&net, 2, 3), uses(&net, 3, 6)), (vec![(100, None)], vec![(100, None)]));
}

#[test]
fn a_way_the_file_has_no_node_of_is_counted_as_missing() {
    let ways: [Way; 4] = [MAIN, SIDE, NORTH, (70, &[900, 901], Some("Far Street"))];
    let net = read(&ways, &[route(100, &[20, 10, 70], BUS)]);
    assert_eq!(net.buses.route(100).unwrap().missing, 1);
}

#[test]
fn a_way_the_data_lacks_in_the_middle_of_a_route_is_counted_as_missing_only() {
    let net = read(&STREETS, &[route(100, &[20, 999, 30], BUS)]);
    let of = net.buses.route(100).unwrap();
    assert_eq!((of.missing, of.gaps), (1, 0));
}

#[test]
fn a_tile_of_an_area_with_no_bus_route_is_written_as_one_was_before_routes() {
    let (network, frame, bus_routes) = importer::import_with_routes(osm(&NODES, &STREETS, &[]).as_bytes()).unwrap();
    let tile = NetworkTile { frame, network };
    let written = serde_json::to_string(&TransitTile { tile: tile.clone(), bus_routes }).unwrap();
    assert_eq!(written, serde_json::to_string(&tile).unwrap());
}

#[test]
fn the_bus_route_fixture_keeps_its_line_both_ways_on_the_streets_it_uses() {
    let net = import(include_bytes!("../../../../../tests/e2e/fixtures/bus-route.osm.pbf"));
    let lines: Vec<_> = net.buses.routes.iter().map(|r| (r.id, r.reference.as_deref(), r.operator.as_deref(), r.destination.as_deref())).collect();
    assert_eq!(lines, [(100, Some("24"), Some("STM"), Some("East End")), (101, Some("24"), Some("STM"), Some("West End"))]);
    assert!(net.buses.routes.iter().all(|r| (r.missing, r.gaps) == (0, 0)));
    // out up Main Street and along Side Street, back the other way
    assert_eq!(uses(&net, 1, 2), [(100, Some("->")), (101, Some("<-"))]);
    assert_eq!(uses(&net, 2, 4), [(100, Some("->")), (101, Some("<-"))]);
    assert_eq!(uses(&net, 2, 3), []);
    assert_eq!(routes_at(&net, 2), [100, 101]);
}

#[test]
fn a_divided_streets_two_carriageways_made_one_road_keep_the_route_of_each() {
    // Main Street one way east (way 10) and one way west (way 11), about 20 m apart, between two streets that cross both
    let nodes = [(1, 1.0, 0.0), (2, 3.0, 0.0), (3, 1.0, 0.2), (4, 3.0, 0.2), (5, 1.0, -2.0), (6, 1.0, 2.0), (7, 3.0, -2.0), (8, 3.0, 2.0)];
    let main = |id: i64, of: &str| {
        let of: String = of.split(' ').map(|node| format!(r#"<nd ref="{node}"/>"#)).collect();
        format!(r#"<way id="{id}">{of}{}</way>"#, tags(&[("highway", "residential"), ("name", "Main Street"), ("oneway", "yes")]))
    };
    let routes = [route(100, &[10, 30], BUS), route(101, &[11, 20], BUS)];
    let ways = [(20, &[5, 1, 3, 6][..], Some("Side Street")), (30, &[7, 2, 4, 8][..], Some("North Street"))];
    let halves = format!("{}{}<relation id=\"100\"", main(10, "1 2"), main(11, "4 3"));
    let file = osm(&nodes, &ways, &routes).replace("<relation id=\"100\"", &halves);
    let net = import(file.as_bytes());
    assert_eq!(uses(&net, 1, 2), [(100, Some("->")), (101, Some("<-"))]);
    assert_eq!(junction(&net, 1).id, junction(&net, 3).id, "the two halves end at one junction");
}

#[test]
fn a_piece_of_a_cross_street_inside_a_divided_streets_junction_is_not_missing() {
    let nodes = [(1, 1.0, 0.0), (2, 3.0, 0.0), (3, 1.0, 0.2), (4, 3.0, 0.2), (5, 1.0, -2.0), (6, 1.0, 2.0), (7, 3.0, -2.0), (8, 3.0, 2.0)];
    let main = |id: i64, of: &str| {
        let of: String = of.split(' ').map(|node| format!(r#"<nd ref="{node}"/>"#)).collect();
        format!(r#"<way id="{id}">{of}{}</way>"#, tags(&[("highway", "residential"), ("name", "Main Street"), ("oneway", "yes")]))
    };
    let ways: [Way; 4] =
        [(21, &[5, 1], Some("Side Street")), (22, &[1, 3], Some("Side Street")), (23, &[3, 6], Some("Side Street")), (30, &[7, 2, 4, 8], Some("North Street"))];
    let halves = format!("{}{}<relation id=\"100\"", main(10, "1 2"), main(11, "4 3"));
    let file = osm(&nodes, &ways, &[route(100, &[21, 22, 23], BUS)]).replace("<relation id=\"100\"", &halves);
    let net = import(file.as_bytes());
    assert_eq!(junction(&net, 1).id, junction(&net, 3).id);
    assert_eq!(net.buses.route(100).unwrap().missing, 0);
}

/// What a route from Side Street (way 20, one way from node 2 to node 4) along Main Street to North Street says of its
/// directions, with these tags on Side and North Street.
fn down_side_street(side: &[(&str, &str)], north: &[(&str, &str)]) -> Read {
    let ways: [Way; 4] = [(10, &[1, 2], Some("Main Street")), (11, &[2, 3, 6], Some("Main Street")), SIDE, NORTH];
    let file = osm(&NODES, &ways, &[route(100, &[20, 11, 30], BUS)]);
    let file = [(20, side), (30, north)]
        .into_iter()
        .flat_map(|(way, of)| of.iter().map(move |&tag| (way, tag)))
        .fold(file, |file, (way, tag)| tagged(&file, way, tag));
    import(file.as_bytes())
}

#[test]
fn an_order_that_drives_a_one_way_street_backwards_is_not_read_as_a_direction() {
    // the route comes down Side Street, which is one way up
    let net = down_side_street(&[("oneway", "yes")], &[]);
    for (a, b) in [(4, 2), (2, 3), (3, 5)] {
        assert_eq!(uses(&net, a, b), [(100, None)], "{a}-{b}");
    }
}

#[test]
fn a_one_way_street_that_agrees_with_the_order_keeps_its_direction_past_one_that_does_not() {
    let net = down_side_street(&[("oneway", "yes")], &[("oneway", "yes")]);
    assert_eq!(uses(&net, 3, 5), [(100, Some("->"))]);
    assert_eq!((uses(&net, 4, 2), uses(&net, 2, 3)), (vec![(100, None)], vec![(100, None)]));
}

#[test]
fn buses_let_back_along_a_one_way_street_do_not_doubt_the_order() {
    for tag in [("oneway:bus", "no"), ("oneway:psv", "no"), ("busway", "opposite_lane")] {
        let net = down_side_street(&[("oneway", "yes"), tag], &[]);
        assert_eq!(uses(&net, 2, 3), [(100, Some("->"))], "{tag:?}");
    }
}
