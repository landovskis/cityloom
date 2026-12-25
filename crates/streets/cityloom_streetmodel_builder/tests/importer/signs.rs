//! The stop and yield signs OpenStreetMap has, read into the controls of the junctions they face.

use cityloom_streetmodel_builder::importer::{Control, Network, import, import_in};

use crate::common::control_at;

const SIGNS: &str = include_str!("signs.osm");

const STOP: &[(&str, &str)] = &[("highway", "stop")];
const FORWARD: &[(&str, &str)] = &[("highway", "stop"), ("direction", "forward")];
const BACKWARD: &[(&str, &str)] = &[("highway", "stop"), ("direction", "backward")];

/// `osm` with these tags on these nodes, each a node with none yet.
fn tagged(osm: &str, nodes: &[(i64, &[(&str, &str)])]) -> String {
    nodes.iter().fold(osm.to_string(), |osm, (id, tags)| {
        let start = osm.find(&format!(r#"<node id="{id}" "#)).unwrap_or_else(|| panic!("no node {id}"));
        let end = start + osm[start..].find('>').expect("a node ends");
        let tags: String = tags.iter().map(|(k, v)| format!(r#"<tag k="{k}" v="{v}"/>"#)).collect();
        let (open, rest) = (osm[..end].trim_end_matches('/'), osm[end + 1..].trim_start_matches("</node>"));
        format!("{open}>{tags}</node>{rest}")
    })
}

fn read(osm: &str) -> Network {
    import(osm.as_bytes()).expect("the streets read")
}

fn signed(nodes: &[(i64, &[(&str, &str)])]) -> Network {
    read(&tagged(SIGNS, nodes))
}

fn replaced(osm: &str, the: &str, with: &str) -> String {
    assert!(osm.contains(the), "{the}");
    osm.replace(the, with)
}

/// The names of the streets that go free at the junction of `node`, one for each road there; none where its control
/// is not that some streets stop.
fn free_at(net: &Network, node: i64) -> Option<Vec<&str>> {
    let Control::Priority(ids) = control_at(net, node) else { return None };
    assert!(ids.is_sorted(), "{ids:?}");
    Some(ids.iter().map(|id| net.roads.iter().find(|r| r.edge.id == *id).expect("a road of the network").name.as_str()).collect())
}

const MAIN: &[&str] = &["Main Street", "Main Street"];

#[test]
fn a_junction_with_no_sign_has_no_control() {
    assert_eq!(control_at(&signed(&[]), 2), Control::None);
}

#[test]
fn signs_on_the_side_street_leave_the_main_one_free() {
    assert_eq!(free_at(&signed(&[(23, FORWARD), (24, BACKWARD)]), 2).as_deref(), Some(MAIN));
    // drawn from south to north, the same signs face the other way along it
    let turned = replaced(
        SIGNS,
        r#"<nd ref="4"/><nd ref="23"/><nd ref="2"/><nd ref="24"/><nd ref="5"/>"#,
        r#"<nd ref="5"/><nd ref="24"/><nd ref="2"/><nd ref="23"/><nd ref="4"/>"#,
    );
    assert_eq!(free_at(&read(&tagged(&turned, &[(23, BACKWARD), (24, FORWARD)])), 2).as_deref(), Some(MAIN));
}

#[test]
fn a_sign_on_every_street_that_enters_is_an_all_way_stop() {
    assert_eq!(control_at(&signed(&[(21, FORWARD), (22, BACKWARD), (23, FORWARD), (24, BACKWARD)]), 2), Control::Signs);
    // nobody arrives by the east of a street one way east, so it needs no sign
    let one_way = replaced(SIGNS, r#"v="Main Street"/>"#, r#"v="Main Street"/><tag k="oneway" v="yes"/>"#);
    assert_eq!(control_at(&read(&tagged(&one_way, &[(21, FORWARD), (23, FORWARD), (24, BACKWARD)])), 2), Control::Signs);
}

#[test]
fn one_sign_that_says_all_is_an_all_way_stop() {
    assert_eq!(control_at(&signed(&[(23, &[("highway", "stop"), ("direction", "forward"), ("stop", "all")])]), 2), Control::Signs);
}

#[test]
fn a_sign_on_the_junction_itself_is_an_all_way_stop_unless_it_or_the_streets_say_otherwise() {
    assert_eq!(control_at(&signed(&[(2, STOP)]), 2), Control::Signs);
    assert_eq!(free_at(&signed(&[(2, STOP), (23, FORWARD), (24, BACKWARD)]), 2).as_deref(), Some(MAIN));
    // some streets stop, and nothing says which
    assert_eq!(control_at(&signed(&[(2, &[("highway", "stop"), ("stop", "minor")])]), 2), Control::None);
}

/// `SIGNS` with Far Road crossing Main Street at node 3, now 50 m from node 2, so 40 m from node 22, going on to node 6.
fn two_crossings() -> String {
    let osm = replaced(SIGNS, r#"<node id="3" lat="45.5000" lon="-73.59872"/>"#, r#"<node id="3" lat="45.5000" lon="-73.59936"/>"#);
    let osm = replaced(&osm, r#"<nd ref="22"/><nd ref="3"/>"#, r#"<nd ref="22"/><nd ref="3"/><nd ref="6"/>"#);
    replaced(
        &osm,
        r#" <way id="10">"#,
        r#" <node id="6" lat="45.5000" lon="-73.59744"/><node id="7" lat="45.5009" lon="-73.59936"/><node id="8" lat="45.4991" lon="-73.59936"/>
 <way id="12"><nd ref="7"/><nd ref="3"/><nd ref="8"/><tag k="highway" v="residential"/><tag k="name" v="Far Road"/></way>
 <way id="10">"#,
    )
}

#[test]
fn a_sign_that_faces_away_belongs_to_the_junction_it_faces() {
    let net = read(&tagged(&two_crossings(), &[(22, FORWARD)]));
    assert_eq!(control_at(&net, 2), Control::None);
    let mut free = free_at(&net, 3).expect("a street stops at node 3");
    free.sort();
    assert_eq!(free, ["Far Road", "Far Road", "Main Street"], "Main Street goes free where it goes on past node 3");
}

#[test]
fn a_sign_with_no_direction_faces_the_way_of_a_one_way_street_or_the_nearer_junction() {
    let net = read(&tagged(&two_crossings(), &[(22, STOP)]));
    assert!(free_at(&net, 2).is_some(), "10 m from node 2 and 40 m from node 3");
    assert_eq!(control_at(&net, 3), Control::None);
    let one_way = replaced(&two_crossings(), r#"v="Main Street"/>"#, r#"v="Main Street"/><tag k="oneway" v="yes"/>"#);
    let net = read(&tagged(&one_way, &[(22, STOP)]));
    assert_eq!(control_at(&net, 2), Control::None);
    assert!(free_at(&net, 3).is_some());
}

#[test]
fn a_sign_for_both_ways_counts_at_both_junctions() {
    let net = read(&tagged(&two_crossings(), &[(22, &[("highway", "stop"), ("direction", "both")])]));
    assert!(free_at(&net, 2).is_some() && free_at(&net, 3).is_some());
}

#[test]
fn a_yield_sign_counts_as_a_stop_of_its_street() {
    let net = signed(&[(23, &[("highway", "give_way"), ("direction", "forward")]), (24, &[("highway", "give_way"), ("direction", "backward")])]);
    assert_eq!(free_at(&net, 2).as_deref(), Some(MAIN));
}

/// `SIGNS` with Side Road from the north in two ways: way 12 as far as node 25, 30 m before the junction (far enough
/// that the importer does not make them one), and way 11 from there. Node 28 is on way 12, 40 m before it.
fn split_side_road() -> String {
    let osm = replaced(SIGNS, r#"<way id="11"><nd ref="4"/>"#, r#"<way id="11"><nd ref="25"/>"#);
    replaced(
        &osm,
        r#" <way id="10">"#,
        r#" <node id="25" lat="45.50027" lon="-73.6000"/><node id="28" lat="45.50036" lon="-73.6000"/>
 <way id="12"><nd ref="4"/><nd ref="28"/><nd ref="25"/><tag k="highway" v="residential"/><tag k="name" v="Side Road"/></way>
 <way id="10">"#,
    )
}

#[test]
fn a_sign_where_the_way_ends_before_the_junction_counts_there() {
    assert_eq!(free_at(&read(&tagged(&split_side_road(), &[(28, FORWARD), (24, BACKWARD)])), 2).as_deref(), Some(MAIN));
}

#[test]
fn signals_win_over_signs() {
    let net = signed(&[(2, &[("highway", "traffic_signals")]), (23, FORWARD), (24, BACKWARD)]);
    assert_eq!(control_at(&net, 2), Control::Signals);
}

#[test]
fn the_signs_of_both_halves_of_a_divided_street_are_its_one_road_s() {
    // the halves of Boulevard leave node 1 by way 100 and come back to it by way 101
    let osm = include_str!("boulevard.osm");
    let sign = r#"<node id="30" lat="51.4999500" lon="-0.1295000"><tag k="highway" v="stop"/></node>"#;
    let osm = replaced(osm, r#"<way id="100">"#, &format!(r#"{sign}<way id="100">"#));
    let osm = replaced(&osm, r#"<nd ref="6"/><nd ref="1"/>"#, r#"<nd ref="6"/><nd ref="30"/><nd ref="1"/>"#);
    let net = read(&osm);
    let divided = net.roads.iter().find(|r| r.has_way(100) && r.has_way(101)).expect("the halves are one road");
    let Control::Priority(free) = control_at(&net, 1) else { panic!("{:?}", control_at(&net, 1)) };
    assert!(!free.contains(&divided.edge.id) && free.len() == 3, "{free:?}");
    assert_eq!(control_at(&net, 2), Control::None);
}

#[test]
fn an_alley_with_no_name_changes_nothing() {
    let osm = replaced(
        SIGNS,
        r#" <way id="10">"#,
        r#" <node id="26" lat="45.50007" lon="-73.59993"><tag k="highway" v="stop"/></node><node id="27" lat="45.5007" lon="-73.5993"/>
 <way id="13"><nd ref="27"/><nd ref="26"/><nd ref="2"/><tag k="highway" v="service"/></way>
 <way id="10">"#,
    );
    assert_eq!(control_at(&read(&osm), 2), Control::None);
    assert_eq!(free_at(&read(&tagged(&osm, &[(23, FORWARD), (24, BACKWARD)])), 2).as_deref(), Some(MAIN));
}

#[test]
fn a_way_cut_by_the_box_keeps_its_signs() {
    let osm = tagged(SIGNS, &[(23, FORWARD), (24, BACKWARD)]);
    // the box leaves out the far ends of all four streets
    let cut = import_in(osm.as_bytes(), Some([45.4995, -73.6008, 45.5005, -73.5992])).expect("the streets read");
    assert_eq!(free_at(&cut, 2).as_deref(), Some(MAIN));
}

/// `SIGNS` with these tags on Main Street's way.
fn main_street_with(tags: &str) -> String {
    replaced(SIGNS, r#"v="Main Street"/>"#, &format!(r#"v="Main Street"/>{tags}"#))
}

#[test]
fn a_sign_with_no_direction_faces_the_only_junction_on_its_way() {
    // node 23 is before the junction as Side Road is drawn, and node 24 past it
    assert_eq!(free_at(&signed(&[(23, STOP), (24, STOP)]), 2).as_deref(), Some(MAIN));
    // a direction in degrees is none the way can be asked for
    let north: &[(&str, &str)] = &[("highway", "stop"), ("direction", "180")];
    assert_eq!(free_at(&signed(&[(23, north), (24, STOP)]), 2).as_deref(), Some(MAIN));
}

#[test]
fn a_sign_with_no_direction_on_a_way_that_meets_no_junction_is_not_used() {
    assert_eq!(control_at(&read(&tagged(&split_side_road(), &[(28, STOP)])), 2), Control::None);
}

#[test]
fn a_sign_on_a_street_that_loops_back_to_its_junction_is_on_the_end_it_stands_on() {
    // Side Road comes from the south, crosses Main Street at node 2, goes round by node 41, where Loop Court leaves it,
    // and comes back to node 2 from the east
    let osm = replaced(
        SIGNS,
        r#"<nd ref="4"/><nd ref="23"/><nd ref="2"/><nd ref="24"/><nd ref="5"/>"#,
        r#"<nd ref="5"/><nd ref="24"/><nd ref="2"/><nd ref="23"/><nd ref="40"/><nd ref="41"/><nd ref="42"/><nd ref="43"/><nd ref="2"/>"#,
    );
    let osm = replaced(
        &osm,
        r#" <way id="10">"#,
        r#" <node id="40" lat="45.5006" lon="-73.6000"/><node id="41" lat="45.5006" lon="-73.5992"/><node id="42" lat="45.5003" lon="-73.5992"/>
 <node id="43" lat="45.50006" lon="-73.59984"/><node id="44" lat="45.5006" lon="-73.5982"/>
 <way id="14"><nd ref="41"/><nd ref="44"/><tag k="highway" v="residential"/><tag k="name" v="Loop Court"/></way>
 <way id="10">"#,
    );
    let net = read(&tagged(&osm, &[(43, FORWARD)]));
    let Control::Priority(free) = control_at(&net, 2) else { panic!("{:?}", control_at(&net, 2)) };
    let junction = net.junctions.iter().find(|j| j.provenance.has_node(2)).unwrap().id;
    let mut stops: Vec<_> = net.roads.iter().filter(|r| r.edge.from == junction || r.edge.to == junction).filter(|r| !free.contains(&r.edge.id)).collect();
    let stop = stops.pop().expect("one street stops");
    assert!(stops.is_empty());
    let (first, last) = (stop.points.first().unwrap(), stop.points.last().unwrap());
    let beside = if stop.edge.to == junction { stop.points[stop.points.len() - 2] } else { stop.points[1] };
    let at = if stop.edge.to == junction { last } else { first };
    assert!(beside.x_m() - at.x_m() > 5.0, "it comes from the east: {:?}", stop.points);
}

#[test]
fn a_sign_on_a_way_that_turns_back_on_its_road_is_on_that_road() {
    // Side Road comes down east of the junction as way 12, and way 11, short, takes it back up to node 2 from the south
    let osm =
        replaced(SIGNS, r#"<nd ref="4"/><nd ref="23"/><nd ref="2"/><nd ref="24"/><nd ref="5"/>"#, r#"<nd ref="50"/><nd ref="51"/><nd ref="24"/><nd ref="2"/>"#);
    let osm = replaced(
        &osm,
        r#" <way id="10">"#,
        r#" <node id="50" lat="45.49960" lon="-73.59974"/><node id="51" lat="45.49960" lon="-73.6000"/><node id="52" lat="45.5009" lon="-73.59974"/>
 <way id="12"><nd ref="52"/><nd ref="50"/><tag k="highway" v="residential"/><tag k="name" v="Side Road"/></way>
 <way id="10">"#,
    );
    assert_eq!(free_at(&read(&tagged(&osm, &[(24, FORWARD)])), 2).as_deref(), Some(MAIN));
}

#[test]
fn a_yield_sign_on_the_junction_itself_does_not_stop_every_street() {
    assert_eq!(control_at(&signed(&[(2, &[("highway", "give_way")])]), 2), Control::None);
}

#[test]
fn a_sign_faces_the_way_traffic_runs_on_a_one_way_street() {
    // node 21 is west of the junction and node 22 east of it: traffic west passes 22 first, and never faces it at 21
    for (tags, before, past) in [
        (r#"<tag k="oneway" v="-1"/>"#, 22, 21),
        (r#"<tag k="oneway" v="reverse"/>"#, 22, 21),
        (r#"<tag k="oneway" v="yes"/>"#, 21, 22),
        (r#"<tag k="junction" v="circular"/>"#, 21, 22),
    ] {
        let osm = main_street_with(tags);
        assert!(free_at(&read(&tagged(&osm, &[(before, STOP)])), 2).is_some(), "{tags}");
        assert_eq!(control_at(&read(&tagged(&osm, &[(past, STOP)])), 2), Control::None, "{tags}");
    }
    let both = main_street_with(r#"<tag k="junction" v="circular"/><tag k="oneway" v="no"/>"#);
    assert!(free_at(&read(&tagged(&both, &[(22, STOP)])), 2).is_some(), "both ways, so toward the junction");
}

#[test]
fn a_street_that_only_leaves_goes_free_by_name() {
    let net = read(&tagged(&main_street_with(r#"<tag k="oneway" v="yes"/>"#), &[(23, FORWARD), (24, BACKWARD)]));
    assert_eq!(free_at(&net, 2).as_deref(), Some(MAIN), "the way in and the way out");
}

#[test]
fn a_sign_on_the_junction_that_says_all_wins_over_the_streets() {
    let all: &[(&str, &str)] = &[("highway", "stop"), ("stop", "all")];
    assert_eq!(control_at(&signed(&[(2, all), (23, FORWARD), (24, BACKWARD)]), 2), Control::Signs);
}

#[test]
fn a_sign_where_nobody_arrives_stops_nobody() {
    // three streets that all lead away from node 2, and a sign facing it on one
    let away = |id: i64, on: i64, end: i64, name: &str| {
        format!(
            r#"<way id="{id}"><nd ref="2"/><nd ref="{on}"/><nd ref="{end}"/><tag k="highway" v="residential"/><tag k="name" v="{name}"/><tag k="oneway" v="yes"/></way>"#
        )
    };
    let (nodes, _) = SIGNS.split_once(r#" <way id="10">"#).unwrap();
    let osm = format!("{nodes}{}{}{}</osm>", away(10, 22, 3, "East Street"), away(11, 23, 4, "North Street"), away(12, 24, 5, "South Street"));
    assert_eq!(control_at(&read(&tagged(&osm, &[(22, BACKWARD)])), 2), Control::None);
    let net = read(&tagged(&main_street_with(r#"<tag k="oneway" v="yes"/>"#), &[(22, BACKWARD)]));
    assert_eq!(control_at(&net, 2), Control::None, "only on the way out");
}

#[test]
fn the_editor_shows_what_the_signs_say() {
    use cityloom_editor::city::model::City;
    let shown = |net: &Network| City::from_network(net, "Town").view(0).nodes.iter().find(|n| n.junction).expect("a junction").control.unwrap();
    let wide = main_street_with(r#"<tag k="lanes" v="4"/>"#);
    assert_eq!(shown(&read(&wide)), "jn-control-priority", "nothing mapped");
    assert_eq!(shown(&read(&tagged(&wide, &[(23, FORWARD), (24, BACKWARD)]))), "jn-control-priority", "the side street stops");
    assert_eq!(shown(&read(&tagged(&wide, &[(21, FORWARD), (22, BACKWARD)]))), "jn-control-stop", "the main street stops, and the side one goes free");
    assert_eq!(shown(&read(&tagged(&wide, &[(21, FORWARD), (22, BACKWARD), (23, FORWARD), (24, BACKWARD)]))), "jn-control-stop");
}

#[test]
fn a_sign_far_from_the_next_junction_is_for_something_else() {
    // node 31 is on Main Street 60 m before the junction and node 32 is 40 m before it: where an alley with no name
    // comes out, say
    let osm = replaced(SIGNS, r#"<way id="10"><nd ref="1"/>"#, r#"<way id="10"><nd ref="1"/><nd ref="31"/><nd ref="32"/>"#);
    let osm = replaced(
        &osm,
        r#" <way id="10">"#,
        r#" <node id="31" lat="45.5000" lon="-73.60077"/><node id="32" lat="45.5000" lon="-73.60051"/>
 <way id="10">"#,
    );
    assert_eq!(control_at(&read(&tagged(&osm, &[(31, FORWARD)])), 2), Control::None);
    assert_eq!(control_at(&read(&tagged(&osm, &[(31, &[("highway", "stop"), ("direction", "forward"), ("stop", "all")])])), 2), Control::None);
    assert_eq!(control_at(&read(&tagged(&osm, &[(31, STOP)])), 2), Control::None, "nor with no direction");
    assert!(free_at(&read(&tagged(&osm, &[(32, FORWARD)])), 2).is_some());
}
