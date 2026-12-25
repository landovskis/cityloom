//! What `lanes` says of the ways whose lanes our own rules (`importer/lanes.rs`) read differently from osm2streets.

use std::collections::{BTreeMap, BTreeSet};

use cityloom_streetmodel_builder::importer::LaneDifference;

/// The keys that may decide a way's lanes, by what they start with.
const LANE_KEYS: [&str; 34] = [
    "access",
    "bicycle",
    "bus",
    "centre_turn_lane",
    "center_turn_lane",
    "change",
    "construction",
    "cycleway",
    "dual_carriageway",
    "est_width",
    "foot",
    "footway",
    "highway",
    "hov",
    "is_sidepath",
    "junction",
    "lanes",
    "motor_vehicle",
    "motorcar",
    "motorroad",
    "oneway",
    "parking",
    "placement",
    "platform",
    "priority",
    "psv",
    "railway",
    "segregated",
    "shoulder",
    "sidewalk",
    "taxi",
    "turn",
    "vehicle",
    "width",
];

fn is_lane_key(key: &str) -> bool {
    LANE_KEYS.iter().any(|k| key.strip_prefix(k).is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '_'])))
}

/// The differences grouped by our lanes and theirs, commonest first, the first `show` groups in words: how many ways,
/// the lanes, the first `ids` of the ways, and the lane tags all of them have.
pub fn words(differences: &[LaneDifference], show: usize, ids: usize) -> String {
    let mut groups: BTreeMap<(&str, &str), Vec<&LaneDifference>> = BTreeMap::new();
    for d in differences {
        groups.entry((&d.ours, &d.theirs)).or_default().push(d);
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(_, ways)| std::cmp::Reverse(ways.len()));
    let mut text = String::new();
    for ((ours, theirs), ways) in groups.iter().take(show) {
        let tags = |d: &LaneDifference| d.tags.iter().filter(|(k, _)| is_lane_key(k)).map(|(k, v)| format!("{k}={v}")).collect::<BTreeSet<String>>();
        let shared = ways[1..].iter().fold(tags(ways[0]), |all, d| &all & &tags(d));
        let some: Vec<String> = ways.iter().take(ids).map(|d| d.way.to_string()).collect();
        text += &format!(
            "  {} ways\n    ours   {ours}\n    theirs {theirs}\n    such as {}\n    all have {}\n",
            ways.len(),
            some.join(", "),
            shared.into_iter().collect::<Vec<_>>().join(" ")
        );
    }
    if groups.len() > show {
        text += &format!("  … and {} more groups\n", groups.len() - show);
    }
    text
}

/// What is said of the ways left out of the differences because their own lists disagree, the first `ids` of them named.
pub fn undecided(ways: &[i64], ids: usize) -> String {
    if ways.is_empty() {
        return String::new();
    }
    let some: Vec<String> = ways.iter().take(ids).map(i64::to_string).collect();
    format!("; {} more whose own lists of lanes disagree, such as {}", ways.len(), some.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(way: i64, ours: &str, tags: &[(&str, &str)]) -> LaneDifference {
        let tags = tags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        LaneDifference { way, tags, ours: ours.into(), theirs: "bd".into() }
    }

    #[test]
    fn ways_that_differ_alike_are_one_group_with_the_lane_tags_they_share() {
        let found = [
            way(1, "d", &[("lanes", "1"), ("oneway", "yes")]),
            way(2, "dd", &[("cycleway:left", "lane"), ("lanes", "2"), ("name", "A")]),
            way(3, "dd", &[("cycleway:left", "lane"), ("lanes", "3"), ("name", "A")]),
        ];
        assert_eq!(words(&found, 1, 3), "  2 ways\n    ours   dd\n    theirs bd\n    such as 2, 3\n    all have cycleway:left=lane\n  … and 1 more groups\n");
    }

    #[test]
    fn ways_whose_lists_disagree_are_named() {
        assert_eq!(undecided(&[], 2), "");
        assert_eq!(undecided(&[4, 5, 6], 2), "; 3 more whose own lists of lanes disagree, such as 4, 5");
    }

    #[test]
    fn a_key_that_only_starts_like_a_lane_key_is_not_one() {
        assert!(is_lane_key("parking:left:orientation") && is_lane_key("lanes"));
        assert!(!is_lane_key("business") && !is_lane_key("name"));
    }
}
