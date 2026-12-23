use super::*;

/// The lanes of a way with these `key=value` tags as text (`text`): their kinds, then their directions.
fn read(tags: &[&str], left_hand: bool) -> String {
    text(&lanes(tags, left_hand))
}

fn lanes(tags: &[&str], left_hand: bool) -> Vec<WayLane> {
    let tags = tags.iter().map(|t| t.split_once('=').expect("key=value")).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    lanes_of(&tags, left_hand)
}

/// A residential street with no sidewalks and these tags as well.
fn street(tags: &[&str]) -> String {
    read(&[&["highway=residential", "sidewalk=none"], tags].concat(), false)
}

fn widths(tags: &[&str]) -> Vec<f64> {
    lanes(tags, false).iter().map(|l| l.width_m).collect()
}

#[test]
fn a_street_has_a_lane_each_way_unless_it_says_how_many() {
    assert_eq!(street(&[]), "dd/v^");
    assert_eq!(street(&["lanes=2"]), "dd/v^");
    assert_eq!(street(&["lanes=4"]), "dddd/vv^^");
}

#[test]
fn the_odd_lane_of_a_two_way_street_runs_forward() {
    assert_eq!(street(&["lanes=3"]), "ddd/v^^");
}

#[test]
fn lanes_counted_for_one_direction_leave_the_rest_to_the_other() {
    assert_eq!(street(&["lanes=3", "lanes:backward=2"]), "ddd/vv^");
    assert_eq!(street(&["lanes=3", "lanes:forward=1"]), "ddd/vv^");
    assert_eq!(street(&["lanes:forward=2", "lanes:backward=1"]), "ddd/v^^");
}

#[test]
fn every_lane_of_a_one_way_street_runs_its_way() {
    assert_eq!(street(&["oneway=yes"]), "d/^");
    assert_eq!(street(&["oneway=yes", "lanes=2"]), "dd/^^");
    assert_eq!(street(&["oneway=-1", "lanes=2"]), "dd/vv");
    assert_eq!(street(&["junction=roundabout"]), "d/^");
}

#[test]
fn driving_on_the_left_puts_the_lanes_forward_on_the_left() {
    assert_eq!(read(&["highway=residential", "sidewalk=none"], true), "dd/^v");
    assert_eq!(read(&["highway=residential", "sidewalk=none", "lanes=3"], true), "ddd/^^v");
}

#[test]
fn a_lane_is_3_m_wide_and_an_alleys_2_m() {
    assert_eq!(widths(&["highway=residential", "sidewalk=none"]), [3.0, 3.0]);
    assert_eq!(widths(&["highway=service", "sidewalk=none"]), [2.0, 2.0]);
}

/// The lanes on the left as they would be drawn on the right: driving on the left mirrors a way in every rule.
fn mirrored(tags: &[&str]) -> Vec<String> {
    let swap = |t: &&str| {
        let t = t.replace("left", "@").replace("right", "left").replace('@', "right");
        t
    };
    tags.iter().map(swap).collect()
}

/// Checks a way driven on the right, and its mirror image driven on the left.
fn both_hands(tags: &[&str], lanes: &str) {
    assert_eq!(read(tags, false), lanes, "{tags:?}");
    let other = mirrored(tags);
    let (kinds, arrows) = lanes.split_once('/').unwrap();
    let back = |s: &str| s.chars().rev().collect::<String>();
    assert_eq!(read(&other.iter().map(String::as_str).collect::<Vec<_>>(), true), format!("{}/{}", back(kinds), back(arrows)), "mirrored: {other:?}");
}

#[test]
fn sidewalks_lie_outside_the_curbs() {
    both_hands(&["highway=residential", "sidewalk=both"], "s|dd|s/vvv^^^");
    both_hands(&["highway=residential", "sidewalk=yes"], "s|dd|s/vvv^^^");
    both_hands(&["highway=residential", "sidewalk=right"], "dd|s/v^^^");
    both_hands(&["highway=residential", "oneway=yes", "lanes=2", "sidewalk=both"], "s|dd|s/vv^^^^");
    both_hands(&["highway=residential", "sidewalk=no"], "dd/v^");
}

#[test]
fn the_left_curb_of_a_street_of_one_lane_runs_forward() {
    let tags = ["highway=residential", "oneway=yes", "sidewalk=both"];
    assert_eq!((read(&tags, false), read(&tags, true)), ("s|d|s/v^^^^".into(), "s|d|s/^^^vv".into()));
    assert_eq!(read(&["highway=residential", "oneway=-1", "sidewalk=both"], false), "s|d|s/v^v^^");
    assert_eq!(read(&["highway=residential", "lanes=1", "sidewalk=both", "cycleway=lane"], false), "s|bdb|s/vvv^^^^", "a bike lane is between them");
}

#[test]
fn a_bike_lane_lies_inside_the_curb_and_a_track_outside() {
    both_hands(&["highway=primary", "lanes=2", "oneway=yes", "sidewalk=both", "cycleway:left=lane"], "s|bdd|s/vv^^^^^");
    both_hands(&["highway=primary", "sidewalk=both", "cycleway:both=track"], "sb|dd|bs/vvvv^^^^");
    both_hands(&["highway=primary", "sidewalk=none", "cycleway=lane"], "bddb/vv^^");
}

#[test]
fn a_bike_lane_with_no_side_is_on_a_one_way_streets_own_side() {
    both_hands(&["highway=primary", "sidewalk=none", "oneway=yes", "cycleway=lane"], "db/^^");
    both_hands(&["highway=primary", "sidewalk=none", "oneway=-1", "cycleway=lane"], "bd/vv");
}

#[test]
fn a_side_says_more_than_both_and_both_more_than_neither() {
    both_hands(&["highway=primary", "sidewalk=none", "cycleway:both=no", "cycleway:right=lane"], "ddb/v^^");
    both_hands(&["highway=primary", "sidewalk=none", "cycleway=lane", "cycleway:left=no"], "ddb/v^^");
    both_hands(&["highway=primary", "sidewalk=none", "cycleway=lane", "cycleway:both=no"], "dd/v^");
}

#[test]
fn a_bike_track_that_runs_both_ways_is_a_lane_each_way() {
    assert_eq!(
        read(&["highway=primary", "lanes=1", "oneway=yes", "sidewalk=both", "cycleway:left=track", "cycleway:left:oneway=no"], false),
        "sbb|d|s/vv^^^^^"
    );
    both_hands(
        &["highway=primary", "lanes=2", "oneway=yes", "sidewalk=both", "cycleway:right=track", "cycleway:right:oneway=no", "oneway:bicycle=no"],
        "s|dd|bbs/vv^^^v^^",
    );
    both_hands(&["highway=primary", "lanes=4", "sidewalk=both", "cycleway:right=track", "cycleway:right:oneway=no"], "s|dddd|bbs/vvvv^^^v^^");
}

#[test]
fn a_bike_lane_runs_with_the_traffic_unless_it_says_otherwise() {
    both_hands(&["highway=primary", "sidewalk=none", "oneway=yes", "cycleway=opposite_lane"], "bd/v^");
    both_hands(&["highway=primary", "sidewalk=none", "cycleway:right=opposite_lane"], "ddb/v^v");
    assert_eq!(read(&["highway=primary", "sidewalk=none", "oneway=yes", "cycleway:left=lane", "cycleway:left:oneway=-1"], false), "bd/v^");
    assert_eq!(read(&["highway=primary", "sidewalk=none", "cycleway:left=track", "cycleway:left:oneway=yes"], false), "b|dd/^vv^");
}

#[test]
fn a_street_that_says_nothing_of_its_sidewalks_is_given_the_likely_ones() {
    both_hands(&["highway=residential"], "s|dd|s/vvv^^^");
    both_hands(&["highway=primary", "oneway=yes", "lanes=2"], "dd|s/^^^^");
    both_hands(&["highway=residential", "oneway=yes", "lanes=2"], "s|dd|s/vv^^^^");
    both_hands(&["highway=residential", "oneway=yes", "lanes=2", "dual_carriageway=yes"], "dd|s/^^^^");
    for bare in ["highway=motorway", "highway=motorway_link", "highway=service"] {
        assert!(!read(&[bare], false).contains('s'), "{bare}");
    }
    assert_eq!(read(&["highway=primary", "foot=no"], false), "dd/v^");
    assert_eq!(read(&["highway=primary", "junction=roundabout"], false), "d/^");
}

#[test]
fn a_shoulder_is_a_walkway_inside_the_curb() {
    both_hands(&["highway=primary", "sidewalk=none", "shoulder=right"], "dds/v^^");
    both_hands(&["highway=primary", "sidewalk=none", "shoulder:both=yes"], "sdds/vv^^");
    both_hands(&["highway=primary", "sidewalk=right", "shoulder=yes", "cycleway=lane"], "sbddbs|s/vvv^^^^^");
}

#[test]
fn what_lies_beside_the_road_has_its_usual_width() {
    assert_eq!(widths(&["highway=primary", "oneway=yes", "sidewalk=right", "cycleway:right=track"]), [3.0, 0.1, 1.5, 1.5]);
    assert_eq!(widths(&["highway=primary", "oneway=yes", "sidewalk=none", "shoulder=right"]), [3.0, 1.5]);
}

#[test]
fn a_count_that_is_no_number_of_lanes_is_no_count() {
    for bad in ["lanes=2;3", "lanes=1.5", "lanes=-1", "lanes=99999", "lanes=256", "lanes=wide"] {
        assert_eq!(street(&[bad]), "dd/v^", "{bad}");
    }
}

#[test]
fn a_direction_has_at_most_20_lanes() {
    assert_eq!(lanes(&["highway=residential", "sidewalk=none", "lanes=200"], false).len(), 40);
    assert_eq!(lanes(&["highway=residential", "sidewalk=none", "lanes=45", "oneway=yes"], false).len(), 20);
}

#[test]
fn counts_that_contradict_each_other_are_taken_as_they_can_be() {
    assert_eq!(street(&["lanes=2", "lanes:forward=5"]), "ddddd/^^^^^");
    assert_eq!(street(&["lanes=0"]), "d/v");
    assert_eq!(street(&["lanes:forward=2"]), "ddd/v^^");
}

#[test]
fn a_lane_against_a_one_way_street_is_for_people_on_foot() {
    assert_eq!(street(&["oneway=yes", "lanes=3", "lanes:backward=1"]), "fdd/v^^");
    assert_eq!(street(&["oneway=-1", "lanes=3", "lanes:forward=1"]), "ddf/vv^");
}

#[test]
fn a_motorway_and_a_roundabout_run_one_way_unless_they_say_not() {
    assert_eq!(read(&["highway=motorway"], false), "d/^");
    assert_eq!(street(&["junction=circular"]), "d/^");
    assert_eq!(street(&["junction=roundabout", "oneway=no"]), "dd/v^");
    assert_eq!((street(&["oneway=1"]), street(&["oneway=true"]), street(&["oneway=reverse"])), ("d/^".into(), "d/^".into(), "d/v".into()));
}

/// A primary road with no sidewalks and these tags as well.
fn road(tags: &[&str]) -> String {
    read(&[&["highway=primary", "sidewalk=none"], tags].concat(), false)
}

fn road_widths(tags: &[&str]) -> Vec<f64> {
    let round = |w: f64| (w * 1e4).round() / 1e4;
    widths(&[&["highway=primary", "sidewalk=none"], tags].concat()).into_iter().map(round).collect()
}

#[test]
fn a_lane_designated_for_buses_is_a_bus_lane() {
    assert_eq!(road(&["oneway=yes", "lanes=2", "bus:lanes=yes|designated"]), "dB/^^");
    assert_eq!(road(&["oneway=-1", "lanes=2", "psv:lanes=yes|designated"]), "dB/vv", "the lanes are listed left to right");
    assert_eq!(road(&["lanes=4", "bus:lanes:forward=yes|designated"]), "dddB/vv^^");
    assert_eq!(road(&["lanes=4", "bus:lanes:backward=yes|designated"]), "Bddd/vv^^", "listed as its drivers see them");
    assert_eq!(read(&["highway=primary", "sidewalk=none", "lanes=4", "bus:lanes:backward=yes|designated"], true), "ddBd/^^vv");
}

#[test]
fn counted_bus_lanes_are_the_last_of_their_direction() {
    assert_eq!(road(&["oneway=yes", "lanes=3", "lanes:psv=1"]), "ddB/^^^");
    assert_eq!(road(&["lanes=4", "lanes:bus:forward=1", "lanes:bus:backward=1"]), "BddB/vv^^");
    assert_eq!(road(&["oneway=yes", "lanes=3", "lanes:bus=1", "bus:lanes=designated|yes|yes"]), "Bdd/^^^", "the list says which");
    assert_eq!(road(&["lanes=3", "lanes:both_ways=1", "lanes:bus:both_ways=1"]), "dBd/v^^");
}

#[test]
fn a_busway_is_one_of_the_streets_lanes_or_one_more() {
    assert_eq!(road(&["busway=lane"]), "BddB/vv^^");
    assert_eq!(road(&["busway:right=lane", "lanes=3", "oneway=yes"]), "ddB/^^^");
    assert_eq!(road(&["busway:right=lane", "lanes=4"]), "dddB/v^^^");
    assert_eq!(road(&["busway=opposite_lane", "oneway=yes"]), "Bd/v^");
}

#[test]
fn a_list_of_lanes_counts_them() {
    assert_eq!(road(&["turn:lanes=left|through|right", "oneway=yes", "lanes=2"]), "ddd/^^^");
    assert_eq!(road(&["turn:lanes:forward=left|through|right", "lanes=3"]), "dddd/v^^^");
    assert_eq!(road(&["turn:lanes=left|through|right", "bus:lanes=yes|designated", "oneway=yes", "lanes=4"]), "dB/^^", "who may use them comes first");
    assert_eq!(road(&["turn:lanes:forward=left|right", "lanes=3", "oneway=yes"]), "fffdd/vvv^^", "osm2streets' answer to a list too short");
}

#[test]
fn a_lane_both_directions_turn_from_lies_between_them() {
    assert_eq!(road(&["turn:lanes:both_ways=left"]), "dCd/v^^");
    assert_eq!(road(&["turn:lanes:both_ways=left", "lanes=5", "lanes:both_ways=1"]), "ddCdd/vv^^^");
    assert_eq!(road(&["centre_turn_lane=yes", "lanes=2"]), "dCd/v^^");
    assert_eq!(road(&["lanes:both_ways=1", "lanes=4"]), "dddd/v^^^");
    assert_eq!(road(&["turn:lanes=left|through|none", "lanes=3"]), "CCd/^^^", "osm2streets' answer to turns of no direction");
}

#[test]
fn who_may_use_a_lane_makes_it_what_it_is() {
    let cases = [
        ("motor_vehicle=no", "hh/v^"),
        ("vehicle=no", "ff/v^"),
        ("access=no", "xx/^^"),
        ("access=private", "dd/v^"),
        ("access=delivery", "xx/^^"),
        ("motorcar=no", "BB/v^"),
        ("psv=designated", "BB/v^"),
        ("bus=yes", "dd/v^"),
    ];
    for (tag, lanes) in cases {
        assert_eq!(road(&[tag]), lanes, "{tag}");
    }
    assert_eq!(road(&["access=no", "motor_vehicle=yes"]), "dd/v^", "the closer key says more");
    assert_eq!(road(&["motor_vehicle=no", "bicycle=no"]), "ff/v^");
    assert_eq!(road(&["motor_vehicle=no", "foot=no"]), "bb/v^");
    assert_eq!(road(&["motor_vehicle=no", "foot=designated"]), "ff/v^");
    assert_eq!(road(&["access:lanes=yes|no", "oneway=yes"]), "dx/^^");
}

#[test]
fn people_on_foot_walk_on_a_street_only_where_it_has_no_sidewalk() {
    assert_eq!(read(&["highway=primary", "sidewalk=both", "motor_vehicle=no"], false), "s|bb|s/vvv^^^");
    assert_eq!(read(&["highway=primary", "sidewalk=left", "vehicle=no"], false), "s|xx/vv^^");
    assert_eq!(read(&["highway=primary", "sidewalk=both", "motor_vehicle=no", "foot=yes"], false), "s|hh|s/vvv^^^");
    assert_eq!(road(&["oneway=reversible"]), "f/^");
}

#[test]
fn a_one_way_street_with_a_lane_back_is_read_by_who_may_go_back() {
    assert_eq!(road(&["oneway=yes", "lanes=3", "lanes:backward=1", "oneway:bicycle=no"]), "hdd/v^^");
    assert_eq!(road(&["oneway=yes", "lanes=3", "lanes:psv:backward=1", "oneway:psv=no"]), "Bdd/v^^");
    assert_eq!(road(&["oneway=yes", "lanes=2", "lanes:backward=1"]), "d/^", "osm2streets' answer to one lane each way");
}

#[test]
fn ways_that_are_no_streets_have_their_own_lanes() {
    let cases = [
        (&["highway=pedestrian"][..], "f/^"),
        (&["highway=pedestrian", "bicycle=designated"], "h/^"),
        (&["highway=pedestrian", "motor_vehicle=destination"], "d/^"),
        (&["highway=pedestrian", "sidewalk=both"], "s|x|s/v^^^^"),
        (&["highway=steps"], "f/^"),
        (&["highway=busway", "sidewalk=none"], "BB/v^"),
        (&["highway=track"], "dd/v^"),
        (&["railway=light_rail"], "r/^"),
    ];
    for (tags, lanes) in cases {
        assert_eq!(read(tags, false), lanes, "{tags:?}");
    }
}

#[test]
fn every_lane_of_a_street_being_built_is_construction() {
    assert_eq!(read(&["highway=construction", "construction=residential"], false), "xxxxxx/vvv^^^");
    assert_eq!(read(&["highway=residential", "construction=yes"], false), "xxxxxx/vvv^^^");
    assert_eq!(read(&["highway=residential", "construction=minor", "sidewalk=none"], false), "dd/v^");
}

#[test]
fn cars_park_between_the_bike_lane_and_the_curb_or_behind_it() {
    let beside = |tags: &[&str]| read(&[&["highway=primary", "sidewalk=both", "cycleway:right=lane"], tags].concat(), false);
    assert_eq!(beside(&["parking:both=lane"]), "s|pddbp|s/vvvv^^^^^");
    assert_eq!(beside(&["parking:right=on_kerb"]), "s|ddb|ps/vvv^^^^^");
    assert_eq!(beside(&["parking:right=separate"]), beside(&[]));
    assert_eq!(beside(&["parking:lane:both=parallel", "parking:lane:left=no_stopping"]), "s|ddbp|s/vvv^^^^^");
    assert_eq!(beside(&["parking:lane:right=diagonal", "parking:lane:right:diagonal=half_on_kerb"]), "s|ddb|gs/vvv^^^^^");
    assert_eq!(beside(&["parking:right=lane", "parking:both:orientation=perpendicular"]), "s|ddbq|s/vvv^^^^^");
}

#[test]
fn a_bike_lanes_painted_buffer_is_a_lane_for_nobody() {
    assert_eq!(road(&["cycleway=lane", "cycleway:both:buffer=1"]), "bxddxb/v^v^^^");
    assert_eq!(road_widths(&["cycleway:right=lane", "cycleway:right:buffer=0.5 m"]), [3.0, 3.0, 0.5, 1.5]);
    assert_eq!(road(&["cycleway:right=track", "cycleway:right:buffer=1"]), "dd|xb/v^^^^");
    assert_eq!(road(&["cycleway:right=lane", "cycleway:right:buffer=no"]), "ddb/v^^");
}

#[test]
fn a_bike_lane_shared_with_buses_is_a_lane_only_where_no_side_is_named() {
    assert_eq!(road(&["cycleway=share_busway"]), "bddb/vv^^");
    assert_eq!(road(&["cycleway:right=share_busway"]), "dd/v^");
}

#[test]
fn a_lane_is_as_wide_as_it_says() {
    assert_eq!(road_widths(&["width:lanes=3|4"]), [3.0, 4.0]);
    assert_eq!(road_widths(&["cycleway:right=lane", "cycleway:right:width=2"]), [3.0, 3.0, 2.0]);
    assert_eq!(road_widths(&["parking:right=lane", "parking:right:width=2.2"]), [3.0, 3.0, 2.2]);
    assert_eq!(road_widths(&["shoulder=right", "shoulder:right:width=2"]), [3.0, 3.0, 2.0]);
    assert_eq!(widths(&["highway=primary", "sidewalk=both", "sidewalk:left:width=2.5"]), [2.5, 0.1, 3.0, 3.0, 0.1, 1.5]);
    assert_eq!(road_widths(&["bus:lanes=yes|designated"]), [3.0, 3.048]);
}

#[test]
fn a_streets_width_is_shared_by_the_lanes_between_its_curbs() {
    assert_eq!(road_widths(&["width=8"]), [4.0, 4.0]);
    assert_eq!(road_widths(&["est_width=8"]), [4.0, 4.0]);
    assert_eq!(road_widths(&["width=8", "cycleway=lane"]), [1.3333, 2.6667, 2.6667, 1.3333], "a bike lane takes half a lane's share");
    assert_eq!(road_widths(&["width=8", "cycleway=lane", "cycleway:width=1"]), [1.0, 3.0, 3.0, 1.0], "after those that say theirs");
    assert_eq!(road_widths(&["width=12", "parking:right=lane", "parking:right:orientation=diagonal"]), [3.0, 3.0, 6.0]);
    assert_eq!(road_widths(&["width=8", "cycleway:right=track"]), [4.0, 4.0, 0.1, 1.5]);
}

#[test]
fn a_width_that_is_no_length_is_no_width() {
    for bad in ["width=wide", "width=12'6\"", "width=8;9", "width=24,5", "width=1e1", "width=inf", "width=NaN", "width=800cm", "width=-", "width="] {
        assert_eq!(road_widths(&[bad]), [3.0, 3.0], "{bad}");
    }
    for (width, each) in [("width=12'", 1.8288), ("width=12 ft", 1.8288), ("width=.8", 0.4), ("width=8 m", 4.0), ("width=-3", -1.5), ("width=0", 0.0)] {
        assert_eq!(road_widths(&[width]), [each, each], "{width}");
    }
}

#[test]
fn a_motorway_is_for_cars_whatever_else_it_says() {
    assert_eq!(read(&["highway=motorway", "motor_vehicle=no"], false), "d/^");
    assert_eq!(read(&["highway=trunk", "sidewalk=none", "motorroad=yes", "motor_vehicle=no"], false), "dd/v^");
}

#[test]
fn a_sidewalk_tagged_on_its_own_side_says_more_than_sidewalk() {
    assert_eq!(road(&["sidewalk:right=yes"]), "dd|s/v^^^");
}

#[test]
fn a_counted_middle_lane_is_no_turn_lane_unless_its_turns_say_so() {
    assert_eq!(road(&["centre_turn_lane=yes", "lanes:both_ways=1", "lanes=3"]), "ddd/v^^");
}
