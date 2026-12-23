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
