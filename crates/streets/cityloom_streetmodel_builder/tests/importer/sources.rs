//! What a network keeps of the OSM ways it was read from: every tag of each, as OpenStreetMap has them, and for each
//! lane which of its road's ways it came from (CLM-178).

use std::collections::BTreeSet;

use cityloom_streetmodel_builder::importer::{self, LaneKind, Network, import};

const CROSSING: &[u8] = include_bytes!("crossing.osm");
const TRACKS: &[u8] = include_bytes!("tracks.osm");
const RENE_LEVESQUE: &[u8] = include_bytes!("rene_levesque.osm");
const PLATEAU: &[u8] = include_bytes!("data/plateau.osm");

fn tag<'a>(net: &'a Network, way: i64, key: &str) -> Option<&'a str> {
    net.source_way(way).unwrap_or_else(|| panic!("no way {way} kept")).tags.get(key).map(String::as_str)
}

#[test]
fn a_way_a_road_was_read_from_is_kept_with_all_its_tags_as_osm_has_them() {
    let net = import(TRACKS).unwrap();
    // the importer reads `separate` otherwise (a sidewalk on both sides, a track); the way keeps what OSM says
    assert_eq!(tag(&net, 100, "sidewalk:both"), Some("separate"));
    assert_eq!(tag(&net, 100, "cycleway:both"), Some("separate"));
    assert_eq!(tag(&net, 100, "sidewalk"), None, "no tag the importer adds");
    assert_eq!(tag(&net, 100, "name"), Some("both separate"), "the tags that make no lane are kept too");
}

#[test]
fn a_kept_way_has_the_version_it_was_read_at() {
    let net = import(RENE_LEVESQUE).unwrap();
    assert_eq!(net.source_way(4687530).unwrap().version, Some(49));
}

#[test]
fn each_lane_of_a_road_made_from_one_way_names_that_way() {
    let net = import(CROSSING).unwrap();
    let main = net.roads.iter().find(|r| r.name == "Main Street").unwrap();
    assert!(main.base_lanes().iter().all(|l| l.ways == [0]), "{:?}", main.base_lanes());
}

/// The ways the network's roads and lanes name.
fn named(net: &Network) -> BTreeSet<i64> {
    net.roads
        .iter()
        .flat_map(|r| r.provenance.ways().map(|w| w.id).chain(r.zones.iter().flat_map(|z| z.lanes.iter().flat_map(|l| l.tracks.iter().copied()))))
        .collect()
}

#[test]
fn a_real_area_keeps_exactly_the_ways_its_roads_name_and_each_lane_names_some_of_its_roads() {
    let net = import(PLATEAU).unwrap();
    let kept: Vec<i64> = net.ways.iter().map(|w| w.id).collect();
    assert_eq!(kept, named(&net).into_iter().collect::<Vec<_>>(), "each way once, in order of id");
    assert!(net.ways.iter().all(|w| w.tags.contains_key("highway")), "a kept way has its tags");
    for road in &net.roads {
        for lane in road.zones.iter().flat_map(|z| &z.lanes) {
            // the median between two carriageways is read from no way
            if lane.kind != LaneKind::Other {
                assert!(!lane.ways.is_empty(), "{}: {lane:?}", road.name);
            }
            assert!(lane.ways.iter().all(|&i| (i as usize) < road.provenance.refs.len()), "{}: {lane:?} of {:?}", road.name, road.provenance);
            let mut sorted = lane.ways.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted, lane.ways, "each way once, in order");
        }
    }
}

const TWO_WAY_TRACKS: &[u8] = include_bytes!("two_way_tracks.osm");

/// The tracks each bike lane of the road named `name` is, left to right.
fn tracks_of(net: &Network, name: &str) -> Vec<Vec<i64>> {
    let road = net.roads.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("no road {name}"));
    road.base_lanes().iter().filter(|l| l.kind == LaneKind::Bike).map(|l| l.tracks.clone()).collect()
}

#[test]
fn a_bike_lane_read_from_a_track_mapped_apart_names_the_tracks_way_and_keeps_its_tags() {
    let net = import(TWO_WAY_TRACKS).unwrap();
    assert_eq!(tracks_of(&net, "two-way separate left"), [vec![9001]]);
    assert_eq!(tag(&net, 9001, "highway"), Some("cycleway"));
    assert_eq!(tag(&net, 9001, "oneway"), Some("no"));
    assert_eq!(tracks_of(&net, "designated footway"), [vec![9102]], "a footway designated for bicycles is a track too");
    assert_eq!(tracks_of(&net, "westbound"), [vec![9103]], "a road drawn east to west");
}

#[test]
fn each_side_names_its_own_track() {
    let net = import(TWO_WAY_TRACKS).unwrap();
    let road = net.roads.iter().find(|r| r.name == "separate both sides").unwrap();
    let bikes: Vec<_> = road.base_lanes().iter().filter(|l| l.kind == LaneKind::Bike).collect();
    assert_eq!(bikes.len(), 2);
    // the left track (9007) runs both ways, the right one (9008) one way
    for lane in bikes {
        let want = if lane.direction == importer::Direction::Both { 9007 } else { 9008 };
        assert_eq!(lane.tracks, [want], "{lane:?}");
    }
}

#[test]
fn a_bike_lane_the_road_tags_itself_names_no_track() {
    let net = import(TWO_WAY_TRACKS).unwrap();
    assert_eq!(tracks_of(&net, "tagged two-way left"), [Vec::<i64>::new()]);
    assert_eq!(tracks_of(&net, "no track of its own"), [Vec::<i64>::new()], "a track beside another street is not its own");
    assert!(tracks_of(&net, "neighbouring street").is_empty());
}

#[test]
fn a_track_in_left_hand_traffic_is_named_by_its_side() {
    let net = import(include_bytes!("left_hand_track.osm")).unwrap();
    assert_eq!(tracks_of(&net, "left hand"), [vec![11]]);
}

#[test]
fn a_road_made_of_ways_drawn_both_ways_names_each_track_on_its_own_side() {
    let net = import(include_bytes!("reversed_way_tracks.osm")).unwrap();
    let road = net.roads.iter().find(|r| r.name == "drawn both ways").unwrap();
    let ways: BTreeSet<i64> = road.provenance.ways().map(|w| w.id).collect();
    assert_eq!(ways, BTreeSet::from([100, 200]), "one road of both ways");
    let mut sides: Vec<Vec<i64>> = road.base_lanes().iter().filter(|l| l.kind == LaneKind::Bike).map(|l| l.tracks.clone()).collect();
    sides.sort();
    // way 200's left is the road's right: the north tracks on one side, the south ones on the other
    assert_eq!(sides, [vec![9001, 9003], vec![9002, 9004]]);
}

/// Which of the road's ways run against it, by id, given that way 100 is drawn east and way 200 west.
fn against_ids(road: &importer::Road) -> Vec<i64> {
    let ways: Vec<i64> = road.provenance.ways().map(|w| w.id).collect();
    road.against.iter().map(|&i| ways[i as usize]).collect()
}

/// The way drawn against a road of ways 100 (east) and 200 (west), whichever way the importer runs the road.
fn drawn_against(road: &importer::Road) -> i64 {
    let east = road.points.last().unwrap().x_m() > road.points[0].x_m();
    if east { 200 } else { 100 }
}

#[test]
fn a_road_made_of_ways_drawn_both_ways_says_which_runs_against_it() {
    let net = import(include_bytes!("reversed_way.osm")).unwrap();
    let road = net.roads.iter().find(|r| r.name == "drawn both ways").unwrap();
    assert_eq!(road.provenance.ways().count(), 2, "one road of both ways");
    assert_eq!(against_ids(road), [drawn_against(road)], "a way with no track of its own is said too");
}

#[test]
fn a_road_made_of_ways_drawn_both_ways_with_tracks_says_which_runs_against_it() {
    let net = import(include_bytes!("reversed_way_tracks.osm")).unwrap();
    let road = net.roads.iter().find(|r| r.name == "drawn both ways").unwrap();
    assert_eq!(against_ids(road), [drawn_against(road)]);
}

#[test]
fn a_road_of_one_way_drawn_along_it_has_none_against_it() {
    let net = import(CROSSING).unwrap();
    let main = net.roads.iter().find(|r| r.name == "Main Street").unwrap();
    assert!(main.against.is_empty(), "{:?}", main.against);
}
