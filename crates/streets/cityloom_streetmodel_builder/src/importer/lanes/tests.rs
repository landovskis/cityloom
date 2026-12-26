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
    let swap = |t: &&str| t.replace("left", "@").replace("right", "left").replace('@', "right");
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
fn a_huge_count_of_bike_lanes_makes_20_each_way() {
    let bikes = |tags: &[&str]| {
        let street = ["highway=residential", "sidewalk=none", "cycleway:right=lane"];
        lanes(&[&street, tags].concat(), false).iter().filter(|lane| lane.kind == Kind::Bike).count()
    };
    assert_eq!(bikes(&["cycleway:right:lanes=21"]), 20);
    assert_eq!(bikes(&["cycleway:right:lanes=255", "cycleway:right:oneway=yes"]), 20);
    assert_eq!(bikes(&["cycleway:right:lanes=21", "cycleway:right:oneway=no"]), 21);
    assert_eq!(bikes(&["cycleway:right:lanes=255", "cycleway:right:oneway=no"]), 40);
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
fn a_bike_lanes_buffer_is_painted_and_as_wide_as_its_tag_says() {
    assert_eq!(road(&["cycleway=lane", "cycleway:both:buffer=1"]), "b:dd:b/vvv^^^");
    assert_eq!(road_widths(&["cycleway:right=lane", "cycleway:right:buffer=0.5 m"]), [3.0, 3.0, 0.5, 1.5]);
    assert_eq!(road(&["cycleway:right=track", "cycleway:right:buffer=1"]), "dd|:b/v^^^^");
    assert_eq!(road_widths(&["cycleway:right=lane", "cycleway:right:buffer=0.05"]), [3.0, 3.0, 0.05, 1.5]);
    assert_eq!(road(&["cycleway=lane", "cycleway:left:buffer=1", "cycleway:right:buffer=0"]), "b:ddb/vvv^^");
}

#[test]
fn a_buffer_of_no_width_is_not_there() {
    let without = road(&["cycleway:right=lane"]);
    for width in ["0", "0.0", "0 m", "-1", "no", "yes"] {
        assert_eq!(road(&["cycleway:right=lane", &format!("cycleway:right:buffer={width}")]), without, "{width}");
    }
}

#[test]
fn a_sides_own_buffer_hides_the_one_of_both() {
    let widths = |own: &str| road_widths(&["cycleway:right=lane", "cycleway:both:buffer=1", own]);
    assert_eq!(widths("cycleway:right:buffer=0"), [3.0, 3.0, 1.5]);
    assert_eq!(widths("cycleway:right:buffer=2"), [3.0, 3.0, 2.0, 1.5]);
}

#[test]
fn a_buffer_lies_between_its_track_and_the_traffic_on_either_side_of_the_road_people_drive_on() {
    let track = ["highway=primary", "sidewalk=none", "cycleway:left=track", "cycleway:left:oneway=no", "cycleway:left:buffer=1"];
    for left_hand in [false, true] {
        assert_eq!(read(&track, left_hand).split('/').next(), Some("bb:|dd"), "left_hand: {left_hand}");
    }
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

#[test]
fn a_busway_lies_beside_the_lanes_that_lists_count() {
    assert_eq!(road(&["busway=lane", "turn:lanes:forward=left|right"]), "BdddB/vv^^^");
    assert_eq!(road(&["busway=lane", "access:lanes=yes|yes"]), "BddB/vv^^");
    assert_eq!(road(&["busway=lane", "lanes:forward=2", "lanes:backward=2"]), "BddddB/vvv^^^");
    assert_eq!(road(&["busway=lane", "lanes:psv:forward=1"]), "BdBB/vv^^");
    assert_eq!(road(&["busway:left=lane", "psv:lanes=yes|designated|yes"]), "dBd/v^^", "a list of the bus lanes is all of them");
    assert_eq!(read(&["highway=primary", "sidewalk=both", "busway:right=lane", "oneway=yes"], false), "s|dB|s/v^^^^^");
    assert_eq!(road_widths(&["busway:right=lane", "busway:right:width=4"]), [3.0, 3.0, 4.0]);
    assert_eq!(road(&["busway:right=lane", "busway:right:buffer=1"]), "dd:B/v^^^");
}

#[test]
fn a_direction_with_its_bus_lanes_listed_has_no_busway_as_well() {
    assert_eq!(road(&["busway=lane", "lanes=4", "bus:lanes:backward=yes|designated"]), "BdddB/vv^^^");
    assert_eq!(
        road(&["busway=lane", "lanes=4", "bus:lanes:forward=yes|designated", "bus:lanes:backward=yes|designated"]),
        "BBddB/vvv^^",
        "osm2streets' answer to both directions listed"
    );
}

#[test]
fn counted_bus_lanes_say_more_than_other_lists() {
    assert_eq!(road(&["lanes:bus:forward=1", "turn:lanes:forward=left|through|right"]), "dB/v^");
    assert_eq!(road(&["lanes:bus:forward=1", "bicycle:lanes=yes|yes|yes"]), "ddd/v^^");
}

#[test]
fn a_list_of_another_length_says_nothing() {
    assert_eq!(road(&["bus:lanes=yes|designated", "access:lanes=yes|yes|no"]), "ddx/v^^");
    assert_eq!(road_widths(&["access:lanes=yes|yes", "width:lanes=3|3|4"]), [3.0, 3.0]);
    assert_eq!(road(&["motor_vehicle:lanes=|no", "turn:lanes=left|||"]), "dh/v^");
}

#[test]
fn a_one_way_street_said_to_have_as_many_lanes_each_way_has_them_once() {
    assert_eq!(road(&["oneway=yes", "lanes=2", "turn:lanes:backward=left|through"]), "dd/^^");
    assert_eq!(road(&["oneway=-1", "lanes=2", "turn:lanes:forward=left|through"]), "dd/vv");
    assert_eq!(road(&["oneway=reversible", "lanes:forward=2", "lanes:backward=2"]), "ff/v^");
}

#[test]
fn turns_of_a_street_some_may_ride_back_on_are_both_ways() {
    assert_eq!(road(&["oneway=yes", "turn:lanes=left|right"]), "dd/^^");
    assert_eq!(road(&["oneway=yes", "turn:lanes=left|right", "oneway:bicycle=no"]), "CC/^^");
    assert_eq!(road(&["oneway=yes", "turn=left"]), "C/^");
    assert_eq!(road(&["oneway=yes", "turn=left", "turn:lanes=|left"]), "dd/^^", "the list says which");
    assert_eq!(road(&["lanes=1", "turn=left"]), "C/^");
}

#[test]
fn a_bike_path_says_whether_people_walk_on_it() {
    let beside = |tags: &[&str]| read(&[&["highway=primary", "sidewalk=both"], tags].concat(), false);
    assert_eq!(beside(&["cycleway:right=track", "cycleway:right:segregated=no"]), "s|dd|h/vvv^^^");
    assert_eq!(beside(&["cycleway:right=lane", "cycleway:right:segregated=no"]), "s|ddh/vvv^^");
    assert_eq!(beside(&["cycleway:right=lane", "cycleway:right:segregated=yes"]), "s|ddbs/vvv^^^");
    assert_eq!(beside(&["cycleway:right=track", "cycleway:right:foot=designated"]), "s|dd|hs/vvv^^^^");
    assert_eq!(beside(&["cycleway:both=lane", "cycleway:segregated=no"]), beside(&["cycleway:both=lane"]), "`both` hides what names no side");
    assert_eq!(road_widths(&["cycleway:right=track", "cycleway:right:segregated=yes", "cycleway:right:width=3"]), [3.0, 3.0, 0.1, 1.5, 1.5]);
}

#[test]
fn a_bike_path_has_as_many_lanes_as_it_says() {
    assert_eq!(road(&["cycleway:right=lane", "cycleway:right:lanes=2"]), "ddbb/v^^^");
    assert_eq!(road(&["cycleway:right=lane", "cycleway:right:lanes=3", "cycleway:right:oneway=no"]), "ddbbb/v^v^^");
    assert_eq!(road(&["cycleway:left=lane", "cycleway:left:lanes=1", "cycleway:left:oneway=no"]), "bdd/vv^");
}

#[test]
fn what_lies_beside_the_street_may_be_closed_or_have_a_buffer() {
    let beside = |tag: &str| read(&["highway=primary", "sidewalk=both", tag], false);
    assert_eq!(beside("sidewalk:right:foot=no"), "s|dd|x/vvv^^^");
    assert_eq!(beside("sidewalk:right:bicycle=designated"), "s|dd|h/vvv^^^");
    assert_eq!(beside("sidewalk:right:buffer=1"), "s|dd|:s/vvv^^^^");
    assert_eq!(road(&["shoulder:right=yes", "shoulder:right:buffer=1"]), "dd:s/v^^^");
    assert_eq!(road(&["cycleway:right=lane", "cycleway:right:access=no"]), "ddx/v^^");
    assert_eq!(road(&["cycleway:right=lane", "cycleway:right:motor_vehicle=yes"]), "ddd/v^^");
    assert_eq!(read(&["highway=primary", "sidewalk=both", "oneway=yes", "sidewalk:right:buffer=1"], false), "s|d|:s/v^^^^^");
}

#[test]
fn access_says_who_may_come_not_what_a_path_is_for() {
    assert_eq!(read(&["highway=pedestrian", "access=private"], false), "f/^");
    assert_eq!(read(&["highway=pedestrian", "oneway=no"], false), "ff/v^");
    assert_eq!(read(&["highway=motorway", "access=no", "bus=designated"], false), "B/^");
    assert_eq!(read(&["highway=motorway", "motorcar=no", "motor_vehicle=no"], false), "B/^");
    assert_eq!(read(&["highway=busway", "sidewalk=none", "access=private"], false), "BB/v^");
    assert_eq!(road(&["oneway=reversible", "oneway:bicycle=no"]), "h/^");
}

#[test]
fn a_street_with_no_lanes_has_one_curb() {
    assert_eq!(read(&["highway=primary", "sidewalk=both", "lanes:bus=1"], false), "s|s/v^^");
    assert_eq!(road(&["lanes:bus=1", "busway:right=lane"]), "B/^");
}

#[test]
fn a_busway_takes_its_lane_from_the_direction_that_is_not_counted() {
    assert_eq!(road(&["busway:right=lane", "lanes=4", "lanes:backward=1"]), "ddddB/v^^^^");
    assert_eq!(road(&["busway:right=lane", "lanes=4", "lanes:forward=2"]), "dddB/v^^^");
    assert_eq!(road(&["busway:left=lane", "lanes=4", "lanes:forward=2"]), "Bdddd/vvv^^");
}

#[test]
fn one_busway_at_most_gives_way_to_a_list_of_its_direction() {
    let both = ["psv:lanes:backward=yes|designated", "psv:lanes:forward=yes|designated"];
    assert_eq!(road(&[&["busway:left=lane"][..], &both].concat()), "BddB/vv^^");
    assert_eq!(road(&[&["busway:both=lane"][..], &both].concat()), "BBddB/vvv^^");
    assert_eq!(road(&[&["busway:both=lane", "lanes=2"][..], &both].concat()), "BdB/vv^", "the count leaves no room for the lists");
    assert_eq!(road(&["busway:left=lane", "lanes=2", "psv:lanes:forward=yes|designated"]), "BddB/vv^^");
}

#[test]
fn a_one_way_street_with_both_directions_counted_keeps_them() {
    assert_eq!(road(&["oneway=yes", "lanes:forward=2", "lanes:backward=2"]), "ffdd/vv^^");
    assert_eq!(road(&["oneway=yes", "lanes:forward=2", "turn:lanes:backward=left|through"]), "dd/^^");
    assert_eq!(road(&["oneway=yes", "turn:lanes:forward=left|through", "turn:lanes:backward=left|through"]), "CC/^^");
}

#[test]
fn any_exception_to_a_one_way_street_makes_its_turns_both_ways() {
    assert_eq!(road(&["oneway=yes", "turn:lanes=left|right", "oneway:foot=no"]), "CC/^^");
    assert_eq!(road(&["oneway=yes", "turn:lanes=left|right", "oneway:foot=yes"]), "dd/^^");
}

#[test]
fn one_known_turn_is_enough_and_slight_left_is_not_known() {
    assert_eq!(road(&["turn:lanes=slight_left|slight_right"]), "dC/v^");
    assert_eq!(road(&["turn:lanes=left;none|through;foo"]), "CC/^^");
}

#[test]
fn counted_and_listed_bus_lanes_add_up_unless_of_one_kind() {
    assert_eq!(road(&["lanes:bus=1", "psv:lanes=designated|yes|yes"]), "BdB/v^^");
    assert_eq!(road(&["lanes:psv=1", "psv:lanes=designated|yes|yes"]), "Bdd/v^^");
    assert_eq!(road(&["lanes:bus=1", "motor_vehicle:lanes=yes|yes|no"]), "ddB/v^^");
    assert_eq!(road(&["lanes:bus:forward=1", "psv:lanes:forward=designated|yes"]), "dBB/v^^");
    assert_eq!(road(&["oneway=yes", "lanes:bus:forward=1", "turn:lanes=left|left"]), "dd/^^");
}

#[test]
fn a_list_of_the_bike_lanes_replaces_the_cycleway_of_its_direction() {
    assert_eq!(road(&["cycleway=lane", "bicycle:lanes=no|designated|no"]), "ddd/v^^");
    assert_eq!(road(&["cycleway=lane", "bicycle:lanes:forward=no|designated|no"]), "bdddd/vv^^^");
    assert_eq!(road(&["cycleway=lane", "cycleway:lanes:backward=no|lane|no"]), "ddb/v^^");
}

#[test]
fn a_way_may_say_which_side_it_drives_on() {
    assert_eq!(road(&["lanes=3", "driving_side=left"]), "ddd/^^v");
    assert_eq!(read(&["highway=primary", "sidewalk=none", "lanes=3", "driving_side=right"], true), "ddd/v^^");
}

#[test]
fn a_street_for_walking_shares_its_way_with_bikes_only_as_much_as_it_is_for_walking() {
    assert_eq!(read(&["highway=steps", "bicycle=yes"], false), "h/^");
    assert_eq!(read(&["highway=pedestrian", "bicycle=yes"], false), "f/^");
    assert_eq!(read(&["highway=pedestrian", "bicycle=yes", "access=customers"], false), "h/^");
}

#[test]
fn a_bus_bay_lies_between_the_bike_lane_and_the_parked_cars() {
    assert_eq!(road(&["bus_bay=right"]), "ddB/v^^");
    assert_eq!(road(&["bus_bay=yes"]), "BddB/vv^^");
    assert_eq!(road(&["bus_bay:left=yes"]), "Bdd/vv^");
    assert_eq!(road(&["bus_bay:right=no"]), "dd/v^");
    assert_eq!(road(&["bus_bay=right", "cycleway=lane", "parking:both=lane"]), "pbddbBp/vvv^^^^");
    assert_eq!(road_widths(&["bus_bay=right", "bus_bay:width=4"]), [3.0, 3.0, 4.0]);
}

#[test]
fn a_direction_may_have_its_own_access() {
    assert_eq!(road(&["motor_vehicle:backward=no"]), "hd/v^");
    assert_eq!(road(&["bus:backward=designated"]), "Bd/v^");
    assert_eq!(road(&["access:backward=no"]), "xd/^^");
    assert_eq!(road(&["oneway:motor_vehicle=yes"]), "hd/v^");
    assert_eq!(road(&["access:lanes=yes|yes", "motor_vehicle:backward=no"]), "dd/v^", "the list says more");
}

#[test]
fn a_one_way_street_cars_may_go_back_on_has_lanes_both_ways() {
    assert_eq!(road(&["oneway=yes", "lanes=2", "oneway:vehicle=no"]), "dd/v^");
    assert_eq!(road(&["oneway=yes", "lanes=2", "vehicle:conditional=no @ (Apr 29-Sep 29)"]), "dd/v^", "osm2streets' answer to a condition");
    assert_eq!(road(&["oneway=yes", "vehicle:conditional=no @ (Apr 29-Sep 29)"]), "d/^");
}

#[test]
fn a_condition_on_who_may_come_closes_the_lane() {
    assert_eq!(road(&["access:conditional=yes @ (Apr 29-Sep 29)"]), "xx/^^");
    assert_eq!(road(&["access:conditional=no @ (Apr 29-Sep 29)", "motor_vehicle=yes"]), "dd/v^");
    assert_eq!(road(&["cycleway:right=lane", "cycleway:right:access:conditional=no @ (Nov 16-Mar 31)"]), "ddx/v^^");
    assert_eq!(road(&["cycleway:right=lane", "cycleway:right:bicycle:conditional=no @ (Nov 16-Mar 31)"]), "ddx/v^^");
}

#[test]
fn what_names_no_direction_hides_what_names_one() {
    assert_eq!(road(&["lanes=4", "lanes:bus=1", "lanes:psv:backward=1"]), "dddB/vv^^");
    assert_eq!(road(&["lanes=4", "lanes:bus=1", "psv:lanes:forward=no|no|yes|designated"]), "dddB/vv^^");
    assert_eq!(road(&["lanes:bus:forward=1", "turn:lanes=left|||"]), "Cddd/^v^^");
}

#[test]
fn many_lists_count_the_lanes_also_those_on_a_condition() {
    for key in ["maxheight", "motorcycle", "maxspeed:hgv", "smoothness"] {
        assert_eq!(road(&[&format!("{key}:lanes=1|2|3")]), "ddd/v^^", "{key}");
    }
    assert_eq!(road(&["motor_vehicle:lanes:conditional=yes|yes|no @ (07:00-19:00)"]), "ddd/v^^");
    assert_eq!(road(&["foo:lanes=1|2|3"]), "dd/v^");
    assert_eq!(road(&["access:lanes=yes|variable|yes"]), "dxd/v^^", "what osm2streets does not know closes the lane");
}

#[test]
fn a_one_way_streets_middle_lane_has_its_lanes_on_both_sides() {
    assert_eq!(road(&["oneway=yes", "lanes=2", "turn:lanes:both_ways=left"]), "ffCdd/vv^^^");
    assert_eq!(road(&["lanes:both_ways=1", "turn:both_ways=left"]), "dCd/v^^");
}

#[test]
fn a_shoulder_or_a_path_is_shared_where_it_says_so() {
    assert_eq!(road(&["shoulder=right", "shoulder:bicycle=yes"]), "ddh/v^^");
    assert_eq!(road(&["shoulder:right=yes", "shoulder:bicycle=yes"]), "dds/v^^", "only of a shoulder that names no side");
    assert_eq!(road(&["cycleway=lane", "cycleway:foot=yes"]), "hddh/vv^^");
}

#[test]
fn a_condition_that_cannot_be_read_or_does_not_decide_closes_nothing() {
    for read_as_closed in ["no @ Su", "yes @ (Mo-Fr 07:00-09:00,16:00-18:00)", "no @ winter", "no @ (2025 Mar 18-2025 Jun 01)", "no @ (weight>5)"] {
        assert_eq!(road(&[&format!("access:conditional={read_as_closed}")]), "xx/^^", "{read_as_closed}");
    }
    for ignored in ["no", "no @ level=1", "no @ (Mar 18 2025-Jun 01 2025)", "no @ (Mo-Fr 7am-9am)", "no @ (foo)", "no @"] {
        assert_eq!(road(&[&format!("access:conditional={ignored}")]), "dd/v^", "{ignored}");
    }
    assert_eq!(road(&["access=private", "access:conditional=no @ Su"]), "dd/v^", "what always holds says more");
}

#[test]
fn a_single_turn_is_of_every_lane_whose_own_does_not_differ() {
    assert_eq!(road(&["turn=right", "oneway=yes", "lanes=2", "turn:lanes:forward=left|right"]), "dC/^^");
    assert_eq!(road(&["turn=right", "oneway=yes", "lanes=2", "turn:lanes:forward=none|none"]), "CC/^^");
    assert_eq!(road(&["turn=right", "oneway=yes", "surface:lanes=a|b"]), "dd/^^");
    assert_eq!(road(&["turn=right", "surface:lanes=a|b"]), "CC/^^");
    assert_eq!(road(&["turn=right", "lanes=2"]), "dd/v^");
}

#[test]
fn people_walk_where_a_way_is_shared_unsegregated() {
    assert_eq!(read(&["highway=pedestrian", "bicycle=yes", "segregated=no"], false), "h/^");
    assert_eq!(road(&["access=no", "segregated=no"]), "ff/v^");
    assert_eq!(road(&["segregated=no"]), "dd/v^");
}

#[test]
fn both_directions_counted_stay_beside_a_list() {
    assert_eq!(road(&["oneway=yes", "lanes:forward=2", "lanes:backward=2", "turn:lanes:backward=left|through"]), "ffdd/vv^^");
    assert_eq!(road(&["oneway=yes", "turn:lanes:backward=left", "turn:lanes:forward=left|none|right"]), "fddd/v^^^");
}

#[test]
fn a_lane_for_nobody_beside_the_street_runs_forward() {
    assert_eq!(road(&["cycleway:left=track", "cycleway:left:access=no"]), "x|dd/^vv^");
}

#[test]
fn the_lane_between_two_busways_is_no_bus_lane() {
    let street = ["busway:both=lane", "lanes=2", "psv:lanes:forward=yes|designated", "psv:lanes:backward=yes|designated"];
    assert_eq!(road(&[&street[..], &["lanes:psv:forward=1", "lanes:psv:backward=1"]].concat()), "BdB/vv^");
    assert_eq!(road(&[&street[..], &["lanes:forward=2"]].concat()), "BBddB/vvv^^", "a direction's own count leaves room for the lists");
}

#[test]
fn driving_on_the_left_mirrors_what_lies_beside_the_street() {
    let left = |tags: &[&str]| read(&[&["highway=primary", "sidewalk=none"], tags].concat(), true);
    assert_eq!(left(&["bus_bay=left"]), "Bdd/^^v");
    assert_eq!(left(&["busway:left=lane"]), "Bdd/^^v");
    assert_eq!(left(&["cycleway=lane", "parking:both=lane"]), "pbddbp/^^^vvv");
    assert_eq!(left(&["motor_vehicle:backward=no"]), "dh/^v");
    assert_eq!(left(&["driving_side=sideways"]), "dd/^v", "a side that is none is not read");
}

#[test]
fn a_length_may_have_a_unit() {
    let metres = super::width::metres;
    for (text, length) in [("3", 3.0), ("3.5 m", 3.5), ("350 mm", 0.35), ("10 ft", 3.048), ("120 in", 3.048), ("1 km", 1000.0), ("1 mi", 1609.344)] {
        assert!((metres(text).unwrap() - length).abs() < 1e-9, "{text}");
    }
    for text in ["1.2.3", "wide", "3;4", "", "-"] {
        assert_eq!(metres(text), None, "{text}");
    }
}

#[test]
fn the_middle_has_at_most_20_lanes_too() {
    assert_eq!(lanes(&["highway=primary", "sidewalk=none", "lanes:both_ways=200"], false).len(), 22);
}

#[test]
fn where_lists_disagree_those_as_long_as_the_count_are_read() {
    let lists = ["oneway=yes", "bus:lanes=yes|yes|yes|designated", "psv:lanes=yes|yes|designated"];
    let with = |more: &[&'static str]| road(&[&lists[..], more].concat());
    assert_eq!(with(&["lanes=4"]), "dddB/^^^^");
    assert_eq!(with(&["lanes=3"]), "ddB/^^^");
}

#[test]
fn a_list_of_another_length_is_read_where_none_is_as_long_as_the_count() {
    let lists = ["oneway=yes", "bus:lanes=yes|yes|yes|designated", "psv:lanes=yes|yes|designated"];
    let with = |more: &[&'static str]| road(&[&lists[..], more].concat());
    assert_eq!(with(&[]), "dddB/^^^^", "no count: the first list says it");
    assert_eq!(with(&["lanes=6"]), with(&[]));
    assert_eq!(with(&["lanes=four"]), with(&[]));
}

#[test]
fn each_direction_has_its_own_count_and_lists() {
    let both = ["lanes=5", "lanes:forward=3", "lanes:backward=2", "psv:lanes:forward=yes|yes|designated", "psv:lanes:backward=yes|designated"];
    let with = |more: &[&'static str]| road(&[&both[..], more].concat());
    assert_eq!(with(&["bus:lanes:forward=yes|designated"]), "BdddB/vv^^^");
    assert_eq!(with(&["bus:lanes:backward=yes|yes|designated"]), "BdddB/vv^^^");
}

#[test]
fn lists_that_agree_are_read_whatever_the_count() {
    assert_eq!(road(&["oneway=yes", "lanes=2", "bus:lanes=yes|yes|designated", "turn:lanes=left||"]), "ddB/^^^");
}

#[test]
fn a_list_that_names_a_bike_lane_is_read_whatever_the_count() {
    // `lanes` does not count bike lanes, so the list of three is right; Quebec Street in Vancouver
    let listed = ["oneway=yes", "bicycle:lanes=yes|designated|yes", "motor_vehicle:lanes=yes|no|yes"];
    let with = |more: &[&'static str]| road(&[&listed[..], more].concat());
    assert_eq!(with(&["lanes=2", "turn:lanes=none|right"]), with(&[]));
    for bike in ["bicycle:lanes=yes|official|yes", "bicycle:lanes=yes | designated | yes"] {
        let listed = ["oneway=yes", bike, "motor_vehicle:lanes=yes|no|yes"];
        assert_eq!(road(&[&listed[..], &["lanes=2", "turn:lanes=none|right"]].concat()), road(&listed), "{bike}");
    }
    let tracks = ["oneway=yes", "cycleway:lanes=no|lane|no", "vehicle:lanes=yes|no|yes"];
    let with = |more: &[&'static str]| road(&[&tracks[..], more].concat());
    assert_eq!(with(&["lanes=2", "turn:lanes=none|right"]), with(&[]));
}

#[test]
fn a_bike_lane_listed_one_way_does_not_keep_the_lists_of_the_other() {
    let both = ["lanes=4", "lanes:forward=2", "lanes:backward=2", "bicycle:lanes:forward=yes|yes|designated", "vehicle:lanes:forward=yes|yes|no"];
    let with = |more: &[&'static str]| road(&[&both[..], more].concat());
    let backward = "bus:lanes:backward=yes|designated";
    assert_eq!(with(&["access:lanes:backward=yes", backward]), with(&[backward]));
}

#[test]
fn lists_are_left_out_only_where_the_street_then_has_the_lanes_it_counts() {
    // with no list of the bus lanes the busway is one more than the four; Boulevard Henri-Bourassa Ouest in Montréal
    let listed = ["oneway=yes", "lanes=4", "lanes:psv=1", "busway:right=lane", "turn:lanes=left|through|through|through;right"];
    let with = |more: &[&'static str]| road(&[&listed[..], more].concat());
    assert_eq!(with(&[]), "dddBB/^^^^^");
    assert_eq!(with(&["psv:lanes=yes|yes|designated"]), "ddB/^^^");
}

#[test]
fn a_way_with_no_count_of_all_its_lanes_keeps_every_list() {
    let listed = ["lanes:forward=2", "lanes:backward=1", "bus:lanes:forward=yes|yes|designated"];
    let with = |more: &[&'static str]| road(&[&listed[..], more].concat());
    assert_eq!(with(&["turn:lanes:forward=left|through"]), with(&[]));
    assert_ne!(with(&["turn:lanes:forward=left|through", "lanes=3"]), with(&["lanes=3"]));
}

#[test]
fn a_lane_to_turn_from_both_ways_is_one_the_way_counts() {
    let listed = ["lanes=3", "lanes:forward=1", "lanes:backward=1", "lanes:both_ways=1", "turn:lanes:both_ways=left"];
    let with = |more: &[&'static str]| road(&[&listed[..], more].concat());
    let lists = ["bus:lanes:forward=yes|yes", "turn:lanes:forward=through"];
    assert_eq!(with(&[]), "dCd/v^^");
    assert_eq!(with(&lists), with(&[]));
}
