//! What a network keeps of the OSM ways it was read from: every tag of each, as OpenStreetMap has them, and for each
//! lane which of its road's ways it came from (CLM-178).

use std::collections::BTreeSet;

use citymodel_builder::importer::{LaneKind, Network, import};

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
