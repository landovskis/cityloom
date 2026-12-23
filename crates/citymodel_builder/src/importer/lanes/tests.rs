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
