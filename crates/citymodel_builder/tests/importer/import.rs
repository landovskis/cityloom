use citymodel_builder::importer::{self, Control, RoadType, import};

const CROSSING: &[u8] = include_bytes!("crossing.osm");

#[test]
fn a_crossing_of_two_streets_is_one_signalled_junction_with_four_roads() {
    let net = import(CROSSING).expect("the crossing reads");
    let junctions: Vec<_> = net.junctions.iter().filter(|n| n.junction).collect();
    assert_eq!(junctions.len(), 1, "{:?}", net.junctions);
    assert_eq!(junctions[0].control, Control::Signals);
    assert!(junctions[0].provenance.has_node(2) && junctions[0].provenance.nodes().count() == 1);
    assert_eq!(net.roads.len(), 4);
    let mut names: Vec<_> = net.roads.iter().map(|r| r.name.clone()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names, ["Main Street", "Side Road"]);
}

#[test]
fn a_road_keeps_its_lanes_and_the_osm_way_it_came_from() {
    let net = import(CROSSING).unwrap();
    let main = net.roads.iter().find(|r| r.name == "Main Street").unwrap();
    assert!(main.has_way(10) && main.provenance.ways().count() == 1);
    assert_eq!(main.road_type, RoadType::Collector);
    assert!(main.base_lanes().iter().filter(|l| l.kind == importer::LaneKind::Driving).count() >= 2);
    assert!(main.base_lanes().iter().all(|l| l.width_m > 0.0));
    assert!(main.points.len() >= 2);
}

#[test]
fn a_crossing_in_london_keeps_to_the_left() {
    assert!(import(CROSSING).unwrap().left_hand);
}

const BOULEVARD: &[u8] = include_bytes!("boulevard.osm");

#[test]
fn two_carriageways_with_a_median_between_them_are_one_street_of_both_directions() {
    let net = import(BOULEVARD).expect("the boulevard reads");
    let between: Vec<_> =
        net.roads.iter().filter(|r| r.name == "Boulevard" && r.provenance.ways().count() <= 2 && (r.has_way(100) || r.has_way(101))).collect();
    assert_eq!(between.len(), 1, "{:#?}", net.roads.iter().map(|r| (&r.name, &r.provenance, r.edge.from, r.edge.to)).collect::<Vec<_>>());
    let b = between[0];
    assert!(b.has_way(100) && b.has_way(101));
    use importer::{Direction, LaneKind};
    let driving = |way| b.base_lanes().iter().filter(|l| l.kind == LaneKind::Driving && l.direction == way).count();
    assert!(driving(Direction::Forward) >= 2 && driving(Direction::Backward) >= 2, "{:?}", b.base_lanes());
}

#[test]
fn a_one_way_street_cut_into_short_pieces_by_alleys_runs_one_way_all_along() {
    use importer::{Direction, LaneKind};
    let net = import(include_bytes!("one_way_pieces.osm")).expect("the street reads");
    let pieces: Vec<_> = net.roads.iter().filter(|r| r.name == "Rue Test").collect();
    assert_eq!(pieces.len(), 4, "cut at each of the three alleys");
    for piece in pieces {
        let of = |kind| piece.base_lanes().iter().filter(|l| l.kind == kind).map(|l| l.direction).collect::<Vec<_>>();
        assert_eq!(of(LaneKind::Driving), [Direction::Forward; 2], "{:?}", piece.base_lanes());
        assert_eq!(of(LaneKind::Sidewalk).len(), 2, "{:?}", piece.base_lanes());
        assert!(piece.points[0].y_m() > piece.points[piece.points.len() - 1].y_m(), "southbound: {:?}", piece.points);
    }
}

const DIFFERENT_TYPES: &[u8] = include_bytes!("different_types.osm");

#[test]
fn carriageways_of_one_name_but_different_types_stay_two_one_way_streets() {
    use importer::{Direction, LaneKind};
    let net = import(DIFFERENT_TYPES).expect("the boulevard reads");
    let roads = || net.roads.iter().map(|r| (&r.name, r.road_type, &r.provenance)).collect::<Vec<_>>();
    let of = |way| {
        let found: Vec<_> = net.roads.iter().filter(|r| r.has_way(way)).collect();
        assert_eq!(found.len(), 1, "way {way}: {:#?}", roads());
        found[0]
    };
    let (a, b) = (of(100), of(101));
    assert!(!std::ptr::eq(a, b), "one road of both ways: {:#?}", roads());
    assert!(!net.roads.iter().any(|r| r.has_way(100) && r.has_way(101)), "{:#?}", roads());
    assert_eq!((a.road_type, b.road_type), (RoadType::Arterial, RoadType::Collector));
    for road in [a, b] {
        let lanes = road.base_lanes();
        let driving: Vec<_> = lanes.iter().filter(|l| l.kind == LaneKind::Driving).map(|l| l.direction).collect();
        assert!(!driving.is_empty(), "{lanes:?}");
        assert!(driving.iter().all(|&d| d == driving[0] && d != Direction::Both), "one way only: {lanes:?}");
        let first = lanes.iter().position(|l| l.kind == LaneKind::Driving).unwrap();
        let last = lanes.iter().rposition(|l| l.kind == LaneKind::Driving).unwrap();
        assert!(lanes[first..=last].iter().all(|l| l.kind != LaneKind::Other), "a median: {lanes:?}");
    }
}

const TURNED_TRACK: &[u8] = include_bytes!("turned_track.osm");

#[test]
fn a_carriageway_turned_round_in_the_merge_keeps_its_two_way_track_two_way() {
    use importer::{Direction, LaneKind};
    let net = import(TURNED_TRACK).expect("the boulevard reads");
    let merged: Vec<_> = net.roads.iter().filter(|r| r.has_way(100) && r.has_way(101)).collect();
    assert_eq!(merged.len(), 1, "{:#?}", net.roads.iter().map(|r| (&r.name, &r.provenance)).collect::<Vec<_>>());
    let lanes = merged[0].base_lanes();
    let driving = |way| lanes.iter().filter(|l| l.kind == LaneKind::Driving && l.direction == way).count();
    assert!(driving(Direction::Forward) >= 1 && driving(Direction::Backward) >= 1, "{lanes:?}");
    let bike: Vec<_> = lanes.iter().filter(|l| l.kind == LaneKind::Bike).map(|l| l.direction).collect();
    assert_eq!(bike, [Direction::Both, Direction::Both], "{lanes:?}");
}

const PLATEAU: &[u8] = include_bytes!("data/plateau.osm");

#[test]
fn an_import_can_be_clipped_to_a_box_and_keeps_only_what_lies_in_it() {
    let all = import(PLATEAU).unwrap();
    // 150 m either way of the middle of the extract (45.5261, -73.5978)
    let (lat, lon): (f64, f64) = (45.5261, -73.5978);
    let (dlat, dlon) = (150.0 / 111_320.0, 150.0 / (111_320.0 * lat.to_radians().cos()));
    let clipped = importer::import_in(PLATEAU, Some([lat - dlat, lon - dlon, lat + dlat, lon + dlon])).unwrap();
    assert!(clipped.roads.len() > 10, "{} roads", clipped.roads.len());
    assert!(clipped.roads.len() < all.roads.len() / 2, "{} of {}", clipped.roads.len(), all.roads.len());
    // nothing lies far outside the box: the data's own corner is 400 m away, the box 150 m
    let (min_x, max_x) = clipped.junctions.iter().fold((f64::MAX, f64::MIN), |(a, b), n| (a.min(n.position.x_m()), b.max(n.position.x_m())));
    assert!(max_x - min_x < 400.0, "{} m wide", max_x - min_x);
    // no box is the same as `import`
    assert_eq!(importer::import_in(PLATEAU, None).unwrap(), all);
}

#[test]
fn a_street_with_no_sidewalk_tags_gets_a_sidewalk_on_each_side() {
    use importer::{Direction, LaneKind};
    let net = import(CROSSING).unwrap();
    let side = net.roads.iter().find(|r| r.name == "Side Road").unwrap();
    let sidewalks = |way| side.base_lanes().iter().filter(|l| l.kind == LaneKind::Sidewalk && l.direction == way).count();
    assert_eq!((sidewalks(Direction::Forward), sidewalks(Direction::Backward)), (1, 1), "{:?}", side.base_lanes());
}

const RENE_LEVESQUE: &[u8] = include_bytes!("rene_levesque.osm");

#[test]
fn a_bus_lane_tagged_with_hours_keeps_them() {
    use importer::LaneKind;
    let net = import(RENE_LEVESQUE).expect("the boulevard reads");
    assert!(!net.roads.is_empty());
    for road in &net.roads {
        // a bus lane at certain hours is parking the rest of the time
        let timed: Vec<_> = road.base_lanes().iter().filter(|l| !l.windows.is_empty()).collect();
        assert_eq!(timed.len(), 1, "{:?}", road.base_lanes());
        assert_eq!(timed[0].kind, LaneKind::Parking);
        let hours: Vec<_> = timed[0].windows.iter().map(|w| (w.kind, w.hours.days.as_deref(), w.hours.from_min, w.hours.to_min)).collect();
        assert_eq!(hours, [(LaneKind::Bus, Some("Mo-Fr"), 360, 600), (LaneKind::Bus, Some("Mo-Fr"), 870, 1140)], "{:?}", road.provenance);
        assert!(road.base_lanes().iter().filter(|l| l.kind != LaneKind::Parking).all(|l| l.windows.is_empty()));
    }
}

#[test]
fn a_road_and_a_node_remember_the_version_of_each_osm_way_and_node_they_were_made_from() {
    let net = import(RENE_LEVESQUE).unwrap();
    for road in &net.roads {
        let want = if road.has_way(4687530) { 49 } else { 26 };
        assert_eq!(road.provenance.ways().next().unwrap().version, Some(want), "{road:?}");
        assert!(road.provenance.ways().all(|w| w.version.is_some()), "{road:?}");
    }
    let version = |osm: i64| {
        net.junctions.iter().find(|n| n.provenance.nodes().count() == 1 && n.provenance.has_node(osm)).map(|n| n.provenance.nodes().next().unwrap().version)
    };
    assert_eq!(version(29796354), Some(Some(5)));
    assert_eq!(version(9041670850), Some(Some(1)));
}

const SIDEWALKS: &[u8] = include_bytes!("sidewalks.osm");

/// Which sides of a road have a sidewalk: (left, right), looking from its first end to its last.
fn sidewalks_of(net: &importer::Network, name: &str) -> (bool, bool) {
    use importer::LaneKind;
    let road = net.roads.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("no road {name}"));
    let walk = |l: Option<&importer::Lane>| l.is_some_and(|l| l.kind == LaneKind::Sidewalk);
    (walk(road.base_lanes().first()), walk(road.base_lanes().last()))
}

#[test]
fn a_side_tagged_with_a_sidewalk_has_one_and_a_side_not_tagged_has_none() {
    let net = import(SIDEWALKS).unwrap();
    assert_eq!(sidewalks_of(&net, "left yes right no"), (true, false));
    assert_eq!(sidewalks_of(&net, "left yes only"), (true, false));
    assert_eq!(sidewalks_of(&net, "right yes only"), (false, true));
    assert_eq!(sidewalks_of(&net, "left no only"), (false, false));
    assert_eq!(sidewalks_of(&net, "left no right no"), (false, false));
}

#[test]
fn a_sidewalk_mapped_separately_is_drawn_beside_the_road() {
    let net = import(SIDEWALKS).unwrap();
    assert_eq!(sidewalks_of(&net, "left no right separate"), (false, true));
    assert_eq!(sidewalks_of(&net, "left separate right yes"), (true, true));
}

#[test]
fn a_road_with_neither_side_tagged_is_given_sidewalks_as_before() {
    let net = import(SIDEWALKS).unwrap();
    assert_eq!(sidewalks_of(&net, "nothing tagged"), (true, true), "a street with no tags is given sidewalks as before");
}

const TRACKS: &[u8] = include_bytes!("tracks.osm");

/// Whether the outermost lane on each side of a road, leaving sidewalks out, is a bike lane: (left, right).
fn bike_sides_of(net: &importer::Network, name: &str) -> (bool, bool) {
    use importer::LaneKind;
    let road = net.roads.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("no road {name}"));
    let lanes: Vec<_> = road.base_lanes().iter().filter(|l| l.kind != LaneKind::Sidewalk).collect();
    (lanes.first().is_some_and(|l| l.kind == LaneKind::Bike), lanes.last().is_some_and(|l| l.kind == LaneKind::Bike))
}

#[test]
fn a_bike_track_mapped_separately_is_a_bike_lane_beside_the_road() {
    let net = import(TRACKS).unwrap();
    assert_eq!(bike_sides_of(&net, "both separate"), (true, true));
    assert_eq!(bike_sides_of(&net, "track left only"), (true, false));
    assert_eq!(bike_sides_of(&net, "track right only"), (false, true));
    // a plain `cycleway` tag is a track on a one-way road's right side, as osm2streets reads `cycleway=track` ...
    assert_eq!(bike_sides_of(&net, "cycleway separate"), (false, true));
    // ... and on both sides of a two-way road
    assert_eq!(bike_sides_of(&net, "two-way both separate"), (true, true));
    assert_eq!(bike_sides_of(&net, "two-way cycleway separate"), (true, true));
    assert_eq!(bike_sides_of(&net, "nothing tagged"), (false, false));
}

#[test]
fn a_road_with_separate_sidewalks_and_a_separate_track_has_both_on_both_sides_in_order() {
    use importer::LaneKind::{Bike, Buffer, Driving, Sidewalk};
    let net = import(TRACKS).unwrap();
    let road = net.roads.iter().find(|r| r.name == "both separate").unwrap();
    let kinds: Vec<_> = road.base_lanes().iter().map(|l| l.kind).collect();
    assert_eq!(kinds, [Sidewalk, Bike, Buffer, Driving, Driving, Buffer, Bike, Sidewalk]);
}

#[test]
fn the_sidewalk_both_shorthand_is_read_as_the_two_sides() {
    let net = import(TRACKS).unwrap();
    assert_eq!(sidewalks_of(&net, "both separate"), (true, true));
    assert_eq!(sidewalks_of(&net, "sidewalk both no"), (false, false));
    assert_eq!(sidewalks_of(&net, "sidewalk both yes"), (true, true));
    assert_eq!(sidewalks_of(&net, "sidewalk both yes left no"), (false, true));
}

#[test]
fn a_plain_separate_sidewalk_tag_is_a_sidewalk_on_each_side() {
    let net = import(TRACKS).unwrap();
    assert_eq!(sidewalks_of(&net, "sidewalk plain separate"), (true, true));
}

const TWO_WAY_TRACKS: &[u8] = include_bytes!("two_way_tracks.osm");

/// The ways of the bike lanes of the road of that name, left to right.
fn bike_ways(net: &importer::Network, name: &str) -> Vec<importer::Direction> {
    let road = net.roads.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("no road {name}"));
    road.base_lanes().iter().filter(|l| l.kind == importer::LaneKind::Bike).map(|l| l.direction).collect()
}

#[test]
fn a_track_mapped_as_two_way_cycleways_is_a_two_way_bike_lane() {
    use importer::Direction::Both;
    let net = import(TWO_WAY_TRACKS).unwrap();
    assert_eq!(bike_ways(&net, "two-way separate left"), [Both]);
    assert_eq!(bike_ways(&net, "separate left default"), [Both], "a cycleway is two-way unless it says otherwise");
    // only the side whose cycleway is two-way
    let both_sides = bike_ways(&net, "separate both sides");
    assert_eq!((both_sides.len(), both_sides[0] == Both, both_sides[1] == Both), (2, true, false));
}

#[test]
fn a_track_mapped_as_one_way_cycleways_keeps_its_direction() {
    let net = import(TWO_WAY_TRACKS).unwrap();
    assert_eq!(bike_ways(&net, "one-way separate left").len(), 1);
    assert_ne!(bike_ways(&net, "one-way separate left"), [importer::Direction::Both]);
}

#[test]
fn a_cycleway_that_is_not_beside_the_road_on_that_side_does_not_make_it_two_way() {
    use importer::Direction::Both;
    let net = import(TWO_WAY_TRACKS).unwrap();
    for name in ["separate left track on the right", "separate left crossing", "separate left far away"] {
        assert!(!bike_ways(&net, name).contains(&Both), "{name}");
    }
}

#[test]
fn a_bike_lane_tagged_oneway_no_on_its_side_is_two_way() {
    use importer::Direction::Both;
    let net = import(TWO_WAY_TRACKS).unwrap();
    assert_eq!(bike_ways(&net, "tagged two-way left"), [Both]);
    assert_eq!(bike_ways(&net, "tagged two-way both"), [Both, Both]);
    assert!(!bike_ways(&net, "tagged one-way left").contains(&Both));
}

#[test]
fn a_two_way_cycleway_beside_another_street_is_not_the_roads_track() {
    use importer::Direction::Both;
    let net = import(TWO_WAY_TRACKS).unwrap();
    assert!(!bike_ways(&net, "no track of its own").contains(&Both));
    // the street that has the cycleway beside it gets the track as it has always had it: none, as it is not tagged
    assert!(bike_ways(&net, "neighbouring street").is_empty());
}

#[test]
fn a_path_or_footway_designated_for_bicycles_is_a_track_and_is_two_way_unless_it_says_otherwise() {
    assert_eq!(bike_ways(&import(TWO_WAY_TRACKS).unwrap(), "designated footway"), [importer::Direction::Both]);
}

#[test]
fn a_road_drawn_east_to_west_has_its_track_on_the_side_it_is_on() {
    assert_eq!(bike_ways(&import(TWO_WAY_TRACKS).unwrap(), "westbound"), [importer::Direction::Both]);
}

#[test]
fn a_track_that_says_oneway_no_for_bicycles_is_two_way_whatever_oneway_says_and_the_other_way_round() {
    assert_eq!(bike_ways(&import(TWO_WAY_TRACKS).unwrap(), "bicycle oneway no"), [importer::Direction::Both]);
}

#[test]
fn one_way_tracks_on_both_sides_stay_one_way() {
    let ways = bike_ways(&import(TWO_WAY_TRACKS).unwrap(), "one-way both sides");
    assert_eq!(ways.len(), 2);
    assert!(!ways.contains(&importer::Direction::Both), "{ways:?}");
}

#[test]
fn a_track_at_an_angle_to_the_road_is_not_its_track_and_one_covering_part_of_it_is() {
    let net = import(TWO_WAY_TRACKS).unwrap();
    assert!(!bike_ways(&net, "tilted track").contains(&importer::Direction::Both));
    assert_eq!(bike_ways(&net, "partial track"), [importer::Direction::Both]);
}

#[test]
fn a_two_way_road_with_oneway_no_on_a_side_has_a_two_way_lane_there() {
    assert_eq!(bike_ways(&import(TWO_WAY_TRACKS).unwrap(), "two-way road side"), [importer::Direction::Both]);
}

#[test]
fn a_two_way_track_beside_a_road_in_left_hand_traffic_is_a_two_way_lane() {
    let net = import(include_bytes!("left_hand_track.osm")).unwrap();
    assert!(net.left_hand);
    assert_eq!(bike_ways(&net, "left hand"), [importer::Direction::Both]);
}

#[test]
fn a_service_road_nearer_to_the_track_does_not_take_it_from_the_street_it_is_mapped_for() {
    assert_eq!(bike_ways(&import(TWO_WAY_TRACKS).unwrap(), "service nearer"), [importer::Direction::Both]);
}

#[test]
fn a_parking_aisle_beside_the_track_does_not_matter() {
    assert_eq!(bike_ways(&import(TWO_WAY_TRACKS).unwrap(), "aisle beside"), [importer::Direction::Both]);
}

#[test]
fn a_track_beyond_the_middle_of_a_wide_road_is_still_its_track() {
    assert_eq!(bike_ways(&import(TWO_WAY_TRACKS).unwrap(), "wide road"), [importer::Direction::Both]);
}

#[test]
fn a_road_that_will_not_use_the_track_does_not_take_it_from_the_street_that_will() {
    assert_eq!(bike_ways(&import(TWO_WAY_TRACKS).unwrap(), "competed for"), [importer::Direction::Both]);
    assert!(!bike_ways(&import(TWO_WAY_TRACKS).unwrap(), "one-way competitor").contains(&importer::Direction::Both));
}

const TRACK_CROSSING: &[u8] = include_bytes!("track_crossing.osm");

#[test]
fn the_ways_of_a_bike_track_are_read_but_are_not_roads_nor_split_the_road_they_meet() {
    // a cycleway crossing a road and a designated footway ending on it, both sharing a node with it
    let net = import(TRACK_CROSSING).unwrap();
    assert_eq!(net.roads.len(), 1, "{:#?}", net.roads.iter().map(|r| (&r.name, &r.provenance)).collect::<Vec<_>>());
    assert!(net.roads[0].has_way(100) && net.roads[0].provenance.ways().count() == 1);
    assert_eq!(net.junctions.len(), 2, "no junction where a track meets the road");
    // nor are those of the tracks beside a road
    let net = import(TWO_WAY_TRACKS).unwrap();
    let text = std::str::from_utf8(TWO_WAY_TRACKS).unwrap();
    let tracks: Vec<i64> = text
        .lines()
        .filter(|l| l.contains("v=\"cycleway\"") || l.contains("v=\"footway\"") || l.contains("v=\"path\""))
        .filter_map(|l| l.split("<way id=\"").nth(1)?.split('"').next()?.parse().ok())
        .collect();
    assert!(tracks.len() > 5);
    assert!(net.roads.iter().all(|r| r.provenance.ways().all(|w| !tracks.contains(&w.id))), "{tracks:?}");
}

#[test]
fn de_maisonneuve_ouest_has_a_two_way_bike_lane_from_the_cycleways_mapped_beside_it() {
    // OpenStreetMap near Rue Saint-Marc: one-way road, `cycleway:left=separate`, the track `highway=cycleway oneway=no`
    let net = import(include_bytes!("de_maisonneuve.osm")).unwrap();
    let roads: Vec<_> = net.roads.iter().filter(|r| r.name == "Boulevard De Maisonneuve Ouest").collect();
    assert!(!roads.is_empty());
    assert_eq!(roads.len(), net.roads.len(), "only the boulevard is a road");
    for road in roads {
        let bikes: Vec<_> = road.base_lanes().iter().filter(|l| l.kind == importer::LaneKind::Bike).map(|l| l.direction).collect();
        assert_eq!(bikes, [importer::Direction::Both], "{:?}", road.provenance);
    }
}

#[test]
fn a_road_carries_its_maxspeed_in_kmh() {
    // Avenue Laurier Ouest, tagged maxspeed=30
    let net = import(PLATEAU).unwrap();
    let road = net.roads.iter().find(|r| r.has_way(4889437)).expect("the way is a road");
    assert_eq!(road.base_speed_kmh(), Some(30));
}

#[test]
fn a_road_without_maxspeed_has_none() {
    let net = import(PLATEAU).unwrap();
    let road = net.roads.iter().find(|r| r.has_way(17587428)).expect("the way is a road");
    assert_eq!(road.base_speed_kmh(), None);
}

#[test]
fn every_lane_of_an_imported_road_is_laid_out_along_it() {
    let net = import(RENE_LEVESQUE).unwrap();
    for road in &net.roads {
        let length = road.length_m();
        for lane in road.zones.iter().flat_map(|z| &z.lanes) {
            let ends: Vec<(f64, f64)> = lane.shape.iter().map(|p| (p.x_m(), p.y_m())).collect();
            assert_eq!(ends.len(), 2, "{road:?}");
            assert_eq!(ends[0].0, 0.0);
            assert!((ends[1].0 - length).abs() < 1e-9, "{ends:?} on a road of {length}");
            assert_eq!(ends[0].1, ends[1].1, "a lane lies straight along the road");
        }
    }
}

#[test]
fn an_imported_network_has_corridors_for_the_users_its_lanes_serve() {
    use importer::UserClass;
    let net = import(RENE_LEVESQUE).unwrap();
    assert!(net.corridors_of(UserClass::Driver).count() >= 1 && net.corridors_of(UserClass::Pedestrian).count() >= 1);
    for corridor in &net.corridors {
        assert!(corridor.roads.iter().all(|id| net.roads.iter().any(|r| r.edge.id == *id)), "{corridor:?} names a road the network lacks");
    }
    // the boulevard's bus lane is a timed one, so the boulevard is a transit corridor
    assert!(net.corridors_of(UserClass::Transit).next().is_some());
}

const SPLIT_BLOCK: &[u8] = include_bytes!("split_block.osm");

#[test]
fn a_block_split_where_its_lanes_change_is_one_road_with_a_zone_for_each_piece() {
    let net = import(SPLIT_BLOCK).unwrap();
    let tests: Vec<_> = net.roads.iter().filter(|r| r.name == "Rue Test").collect();
    assert_eq!(tests.len(), 1, "{:#?}", net.roads.iter().map(|r| (&r.name, r.edge)).collect::<Vec<_>>());
    let road = tests[0];
    let zones: Vec<(usize, Option<u16>)> =
        road.zones.iter().map(|z| (z.lanes.iter().filter(|l| l.kind == importer::LaneKind::Driving).count(), z.speed_kmh)).collect();
    // the order of the zones is the road's direction
    assert!(zones == [(2, Some(30)), (4, Some(40))] || zones == [(4, Some(40)), (2, Some(30))], "{zones:?}");
    assert!(road.has_way(10) && road.has_way(11), "{:?}", road.provenance);
}

/// `split_block.osm` with `with` in place of `the`.
fn split_block_with(the: &str, with: &str) -> importer::Network {
    let osm = std::str::from_utf8(SPLIT_BLOCK).unwrap();
    assert!(osm.contains(the), "{the}");
    import(osm.replace(the, with).as_bytes()).unwrap()
}

const MIDDLE: &str = r#"<node id="2" lat="45.5000" lon="-73.6000"/>"#;

const APPROACH_SIGNAL: &str = include_str!("approach_signal.osm");

/// The control of the node that stands for the OSM node `osm`.
fn control_at(net: &importer::Network, osm: i64) -> Control {
    net.junctions.iter().find(|n| n.provenance.has_node(osm)).unwrap_or_else(|| panic!("no node for {osm}: {:?}", net.junctions)).control.clone()
}

#[test]
fn signals_tagged_on_the_approach_before_a_split_of_the_way_run_the_junction_ahead() {
    let net = import(APPROACH_SIGNAL.as_bytes()).unwrap();
    assert_eq!(control_at(&net, 3), Control::Signals, "the signals face traffic heading east, to node 3");
    assert_eq!(control_at(&net, 1), Control::Signs, "and not the junction behind them");
}

#[test]
fn signals_facing_the_node_where_one_street_becomes_another_stay_there() {
    // past node 2 the road is another street: the signals stop traffic where it changes, not at node 3
    let osm = APPROACH_SIGNAL.replace(
        r#"<way id="11"><nd ref="2"/><nd ref="3"/>
  <tag k="highway" v="residential"/><tag k="name" v="Rue Test"/>"#,
        r#"<way id="11"><nd ref="2"/><nd ref="3"/>
  <tag k="highway" v="residential"/><tag k="name" v="Rue Autre"/>"#,
    );
    let net = import(osm.as_bytes()).unwrap();
    assert_eq!(control_at(&net, 2), Control::Signals);
    assert_eq!(control_at(&net, 3), Control::Signs);
}

#[test]
fn signals_tagged_on_the_approach_before_a_cycleway_crossing_run_the_junction_ahead() {
    // Rue Test is one way from node 1 to node 3; a cycleway crosses it at node 15, between the signals and node 3.
    // The importer keeps cycleways out of osm2streets, so the crossing does not split the road
    let osm = APPROACH_SIGNAL
        .replace(r#"<nd ref="1"/><nd ref="9"/><nd ref="2"/>"#, r#"<nd ref="1"/><nd ref="9"/><nd ref="15"/><nd ref="3"/>"#)
        .replace(
            r#"<way id="11"><nd ref="2"/><nd ref="3"/>
  <tag k="highway" v="residential"/><tag k="name" v="Rue Test"/><tag k="lanes" v="2"/></way>"#,
            r#"<way id="40"><nd ref="16"/><nd ref="15"/><nd ref="17"/>
  <tag k="highway" v="cycleway"/></way>"#,
        )
        .replace(
            r#"<node id="3" "#,
            r#"<node id="15" lat="45.5000" lon="-73.5992"><tag k="highway" v="crossing"/><tag k="crossing" v="unmarked"/></node>
 <node id="16" lat="45.5003" lon="-73.5992"/>
 <node id="17" lat="45.4997" lon="-73.5992"/>
 <node id="3" "#,
        );
    let net = import(osm.as_bytes()).unwrap();
    assert_eq!(control_at(&net, 3), Control::Signals, "the signals face traffic heading east, to node 3");
    assert_eq!(control_at(&net, 1), Control::Signs);
}

#[test]
fn signals_facing_the_other_way_run_the_junction_behind() {
    let net = import(APPROACH_SIGNAL.replace(r#"v="forward""#, r#"v="backward""#).as_bytes()).unwrap();
    assert_eq!(control_at(&net, 1), Control::Signals);
    assert_eq!(control_at(&net, 3), Control::Signs);
}

#[test]
fn signals_facing_west_on_the_second_way_run_the_junction_past_the_split() {
    // the split moves to 31 m east of node 1, and the signals onto the second way, facing west
    let osm = APPROACH_SIGNAL
        .replace(r#"<nd ref="1"/><nd ref="9"/><nd ref="2"/>"#, r#"<nd ref="1"/><nd ref="2"/>"#)
        .replace(r#"<nd ref="2"/><nd ref="3"/>"#, r#"<nd ref="2"/><nd ref="9"/><nd ref="3"/>"#)
        .replace(r#"<node id="2" lat="45.5000" lon="-73.5994"/>"#, r#"<node id="2" lat="45.5000" lon="-73.6006"/>"#)
        .replace(r#"lon="-73.5997""#, r#"lon="-73.6003""#)
        .replace(r#"v="forward""#, r#"v="backward""#);
    let net = import(osm.as_bytes()).unwrap();
    assert_eq!(control_at(&net, 1), Control::Signals, "heading west, node 1 is past the split at node 2");
    assert_eq!(control_at(&net, 3), Control::Signs);
}

#[test]
fn signals_before_a_split_far_from_the_junction_are_not_carried_to_it() {
    // the split moves to 78 m before node 3: signals so far from a junction are not its signals
    let osm = APPROACH_SIGNAL
        .replace(r#"<node id="2" lat="45.5000" lon="-73.5994"/>"#, r#"<node id="2" lat="45.5000" lon="-73.6000"/>"#)
        .replace(r#"lon="-73.5997""#, r#"lon="-73.6003""#);
    let net = import(osm.as_bytes()).unwrap();
    assert_eq!(control_at(&net, 3), Control::Signs);
}

/// `approach_signal.osm` with node 2 at `split_lon` and the second way split again at node 8, at `second_lon`, into
/// two ways of the same tags; the signals stand halfway between node 1 and node 2's old place.
fn split_twice(split_lon: &str, second_lon: &str) -> importer::Network {
    let osm = APPROACH_SIGNAL
        .replace(
            r#"<node id="2" lat="45.5000" lon="-73.5994"/>"#,
            &format!(r#"<node id="2" lat="45.5000" lon="{split_lon}"/><node id="8" lat="45.5000" lon="{second_lon}"/>"#),
        )
        .replace(r#"lon="-73.5997""#, r#"lon="-73.6003""#)
        .replace(
            r#"<way id="11"><nd ref="2"/><nd ref="3"/>"#,
            r#"<way id="12"><nd ref="8"/><nd ref="3"/><tag k="highway" v="residential"/><tag k="name" v="Rue Test"/><tag k="lanes" v="2"/></way>
 <way id="11"><nd ref="2"/><nd ref="8"/>"#,
        );
    import(osm.as_bytes()).unwrap()
}

#[test]
fn signals_are_carried_through_a_second_split_to_the_junction() {
    // node 2 is 31 m before node 3, node 8 between them
    let net = split_twice("-73.5994", "-73.5992");
    assert_eq!(control_at(&net, 3), Control::Signals);
}

#[test]
fn signals_are_not_carried_past_a_second_split_that_other_signals_face() {
    // node 8 splits the second way, and signals on its first piece (four lanes, so osm2streets keeps both splits)
    // face it: the first signals stop traffic at node 2, the second at node 8, which carries them on to node 3
    let osm = APPROACH_SIGNAL
        .replace(
            r#"<node id="2" lat="45.5000" lon="-73.5994"/>"#,
            r#"<node id="2" lat="45.5000" lon="-73.5994"/>
 <node id="18" lat="45.5000" lon="-73.5993"><tag k="highway" v="traffic_signals"/><tag k="traffic_signals:direction" v="forward"/></node>
 <node id="8" lat="45.5000" lon="-73.5992"/>"#,
        )
        .replace(
            r#"<way id="11"><nd ref="2"/><nd ref="3"/>
  <tag k="highway" v="residential"/><tag k="name" v="Rue Test"/><tag k="lanes" v="2"/>"#,
            r#"<way id="12"><nd ref="8"/><nd ref="3"/><tag k="highway" v="residential"/><tag k="name" v="Rue Test"/><tag k="lanes" v="2"/></way>
 <way id="11"><nd ref="2"/><nd ref="18"/><nd ref="8"/>
  <tag k="highway" v="residential"/><tag k="name" v="Rue Test"/><tag k="lanes" v="4"/>"#,
        );
    let net = import(osm.as_bytes()).unwrap();
    assert_eq!(control_at(&net, 2), Control::Signals, "the first signals face node 2, not node 3");
    assert_eq!(control_at(&net, 3), Control::Signals);
}

#[test]
fn signals_are_carried_through_a_second_split_whose_signals_stay_on_it() {
    // signals face node 8 from both sides (the piece before it has four lanes, so osm2streets keeps the splits): they stay
    // there, and the signals facing node 2 go on through node 8 to node 3
    let osm = APPROACH_SIGNAL
        .replace(
            r#"<node id="2" lat="45.5000" lon="-73.5994"/>"#,
            r#"<node id="2" lat="45.5000" lon="-73.5994"/>
 <node id="18" lat="45.5000" lon="-73.5993"><tag k="highway" v="traffic_signals"/><tag k="traffic_signals:direction" v="forward"/></node>
 <node id="8" lat="45.5000" lon="-73.5992"/>
 <node id="28" lat="45.5000" lon="-73.5991"><tag k="highway" v="traffic_signals"/><tag k="traffic_signals:direction" v="backward"/></node>"#,
        )
        .replace(
            r#"<way id="11"><nd ref="2"/><nd ref="3"/>
  <tag k="highway" v="residential"/><tag k="name" v="Rue Test"/><tag k="lanes" v="2"/>"#,
            r#"<way id="12"><nd ref="8"/><nd ref="28"/><nd ref="3"/><tag k="highway" v="residential"/><tag k="name" v="Rue Test"/><tag k="lanes" v="2"/></way>
 <way id="11"><nd ref="2"/><nd ref="18"/><nd ref="8"/>
  <tag k="highway" v="residential"/><tag k="name" v="Rue Test"/><tag k="lanes" v="4"/>"#,
        );
    let net = import(osm.as_bytes()).unwrap();
    assert_eq!(control_at(&net, 8), Control::Signals);
    assert_eq!(control_at(&net, 3), Control::Signals, "the signals facing node 2 reach node 3");
}

#[test]
fn signals_are_carried_through_a_second_split_whose_own_signals_face_the_other_way() {
    // signals on the piece past node 8 face west, to it (that piece has four lanes, so osm2streets keeps node 8):
    // they do not stop eastbound traffic, so the signals facing node 2 go on through node 8 to node 3
    let osm = APPROACH_SIGNAL
        .replace(
            r#"<node id="2" lat="45.5000" lon="-73.5994"/>"#,
            r#"<node id="2" lat="45.5000" lon="-73.5994"/>
 <node id="8" lat="45.5000" lon="-73.5992"/>
 <node id="28" lat="45.5000" lon="-73.5991"><tag k="highway" v="traffic_signals"/><tag k="traffic_signals:direction" v="backward"/></node>"#,
        )
        .replace(
            r#"<way id="11"><nd ref="2"/><nd ref="3"/>"#,
            r#"<way id="12"><nd ref="8"/><nd ref="28"/><nd ref="3"/><tag k="highway" v="residential"/><tag k="name" v="Rue Test"/><tag k="lanes" v="4"/></way>
 <way id="11"><nd ref="2"/><nd ref="8"/>"#,
        );
    let net = import(osm.as_bytes()).unwrap();
    assert_eq!(control_at(&net, 3), Control::Signals, "the eastbound signals reach node 3");
}

#[test]
fn signals_facing_each_other_across_a_plain_split_run_neither_junction() {
    // both ways have the same tags, so osm2streets joins them and drops the split with its signals; the junctions
    // beyond were never what the signals faced
    let osm = APPROACH_SIGNAL.replace(r#"<nd ref="2"/><nd ref="3"/>"#, r#"<nd ref="2"/><nd ref="19"/><nd ref="3"/>"#).replace(
        r#"<node id="3" "#,
        r#"<node id="19" lat="45.5000" lon="-73.5992"><tag k="highway" v="traffic_signals"/><tag k="traffic_signals:direction" v="backward"/></node>
 <node id="3" "#,
    );
    let net = import(osm.as_bytes()).unwrap();
    assert_eq!(control_at(&net, 1), Control::Signs);
    assert_eq!(control_at(&net, 3), Control::Signs);
}

#[test]
fn the_distance_to_the_junction_counts_every_piece_past_the_split() {
    // node 2 is 47 m before node 3, in two pieces of 23 m: too far, though neither piece is
    let net = split_twice("-73.5996", "-73.5993");
    assert_eq!(control_at(&net, 3), Control::Signs);
}

#[test]
fn signals_facing_each_other_across_a_split_stay_on_it() {
    // the second way has four lanes, so osm2streets keeps the split; signals on it face west, to node 2, as the first
    // way's face east to it: they stop traffic both ways at node 2 (a crossing there), not at the junctions beyond
    let osm = APPROACH_SIGNAL
        .replace(
            r#"<way id="11"><nd ref="2"/><nd ref="3"/>
  <tag k="highway" v="residential"/><tag k="name" v="Rue Test"/><tag k="lanes" v="2"/>"#,
            r#"<way id="11"><nd ref="2"/><nd ref="19"/><nd ref="3"/>
  <tag k="highway" v="residential"/><tag k="name" v="Rue Test"/><tag k="lanes" v="4"/>"#,
        )
        .replace(
            r#"<node id="3" "#,
            r#"<node id="19" lat="45.5000" lon="-73.5992"><tag k="highway" v="traffic_signals"/><tag k="traffic_signals:direction" v="backward"/></node>
 <node id="3" "#,
        );
    let net = import(osm.as_bytes()).unwrap();
    assert_eq!(control_at(&net, 2), Control::Signals);
    assert_eq!(control_at(&net, 3), Control::Signs);
}

#[test]
fn signals_are_not_carried_past_a_second_split_with_signals_of_its_own() {
    for own in [r#"<tag k="highway" v="traffic_signals"/>"#, r#"<tag k="highway" v="crossing"/><tag k="crossing" v="traffic_signals"/>"#] {
        let osm = APPROACH_SIGNAL
            .replace(
                r#"<node id="2" lat="45.5000" lon="-73.5994"/>"#,
                &format!(r#"<node id="2" lat="45.5000" lon="-73.5994"/><node id="8" lat="45.5000" lon="-73.5992">{own}</node>"#),
            )
            .replace(
                r#"<way id="11"><nd ref="2"/><nd ref="3"/>"#,
                r#"<way id="12"><nd ref="8"/><nd ref="3"/><tag k="highway" v="residential"/><tag k="name" v="Rue Test"/><tag k="lanes" v="2"/></way>
 <way id="11"><nd ref="2"/><nd ref="8"/>"#,
            );
        let net = import(osm.as_bytes()).unwrap();
        assert_eq!(control_at(&net, 3), Control::Signs, "{own}: the signals face node 8");
    }
}

#[test]
fn signals_facing_a_signalled_crossing_at_the_split_stay_with_the_crossing() {
    for crossing in [r#"<tag k="crossing" v="traffic_signals"/>"#, r#"<tag k="crossing:signals" v="yes"/>"#] {
        let osm = APPROACH_SIGNAL.replace(
            r#"<node id="2" lat="45.5000" lon="-73.5994"/>"#,
            &format!(r#"<node id="2" lat="45.5000" lon="-73.5994"><tag k="highway" v="crossing"/>{crossing}</node>"#),
        );
        let net = import(osm.as_bytes()).unwrap();
        assert_eq!(control_at(&net, 3), Control::Signs, "{crossing}");
    }
}

#[test]
fn a_block_split_at_a_stop_sign_or_signals_stays_two_roads() {
    for value in ["stop", "give_way", "traffic_signals"] {
        let net = split_block_with(MIDDLE, &format!(r#"<node id="2" lat="45.5000" lon="-73.6000"><tag k="highway" v="{value}"/></node>"#));
        assert_eq!(net.roads.iter().filter(|r| r.name == "Rue Test").count(), 2, "{value}");
    }
}

#[test]
fn a_block_split_where_an_alley_with_no_name_meets_it_stays_two_roads() {
    let alley = r#"<node id="8" lat="45.4995" lon="-73.6000"/>
 <way id="30"><nd ref="2"/><nd ref="8"/><tag k="highway" v="service"/></way>
</osm>"#;
    let net = split_block_with("</osm>", alley);
    assert!(net.roads.iter().all(|r| !r.has_way(30)), "the alley has no name, so it is not a road");
    assert_eq!(net.roads.iter().filter(|r| r.name == "Rue Test").count(), 2);
}

#[test]
fn streets_of_two_names_meeting_end_to_end_share_a_corridor() {
    let net = import(include_bytes!("split_name.osm")).unwrap();
    let ids: Vec<_> = net.roads.iter().filter(|r| r.name == "Rue Test" || r.name == "Rue Autre").map(|r| r.edge.id).collect();
    assert_eq!(ids.len(), 2, "{:#?}", net.roads.iter().map(|r| (&r.name, r.edge)).collect::<Vec<_>>());
    assert!(net.corridors_of(importer::UserClass::Driver).any(|c| ids.iter().all(|id| c.roads.contains(id))), "{:?} in {:?}", ids, net.corridors);
}

#[test]
fn a_painted_buffer_is_a_buffer_in_the_network_and_one_of_no_width_is_not_there() {
    use importer::{BufferType, LaneKind};
    let osm = br#"<?xml version="1.0" encoding="UTF-8"?>
<osm version="0.6">
<bounds minlat="45.5" minlon="-73.6" maxlat="45.51" maxlon="-73.59"/>
<node id="1" lat="45.501" lon="-73.599"/><node id="2" lat="45.505" lon="-73.595"/>
<way id="7"><nd ref="1"/><nd ref="2"/><tag k="highway" v="tertiary"/><tag k="name" v="A"/><tag k="sidewalk" v="none"/><tag k="cycleway" v="lane"/><tag k="cycleway:left:buffer" v="1"/><tag k="cycleway:right:buffer" v="0"/></way></osm>"#;
    let net = import(osm).expect("the street reads");
    let lanes: Vec<_> = net.roads[0].base_lanes().iter().map(|l| (l.kind, l.buffer_type, l.width_m)).collect();
    let (bike, driving) = ((LaneKind::Bike, None, 1.5), (LaneKind::Driving, None, 3.0));
    assert_eq!(lanes, [bike, (LaneKind::Buffer, Some(BufferType::Stripes), 1.0), driving, driving, bike]);
}
