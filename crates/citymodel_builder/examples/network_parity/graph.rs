//! What `graph` says of the roads and junctions of our own street graph (`importer/graph/`) that osm2streets' has
//! otherwise.

use std::collections::BTreeMap;

use citymodel_builder::importer::{GraphDifference, GraphKind, JoinDifference, Step};

/// How many differ after each step in each way, with the first `show` of them.
pub fn words(differences: &[GraphDifference], show: usize) -> String {
    let mut groups: BTreeMap<(Step, GraphKind), Vec<&GraphDifference>> = BTreeMap::new();
    for difference in differences {
        groups.entry((difference.step, difference.kind)).or_default().push(difference);
    }
    let mut text = String::new();
    for ((step, kind), found) in groups {
        text += &format!("  after {step:?}, {kind:?}: {}\n", found.len());
        for GraphDifference { place, detail, .. } in found.iter().take(show) {
            text += &format!("    {place}: {detail}\n");
        }
        if found.len() > show {
            text += &format!("    … and {} more\n", found.len() - show);
        }
    }
    text
}

/// The nodes whose roads only one side joined, grouped by who did and the keys that differ, commonest first: the first
/// `show` groups, each with one of its places and the values there.
pub fn join_words(joins: &[JoinDifference], show: usize) -> String {
    let mut groups: BTreeMap<(bool, Vec<&String>), Vec<&JoinDifference>> = BTreeMap::new();
    for join in joins {
        groups.entry((join.joined, join.tags.keys().collect())).or_default().push(join);
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(_, found)| std::cmp::Reverse(found.len()));
    let mut text = String::new();
    for ((joined, _), found) in groups.iter().take(show) {
        let values: Vec<String> = found[0].tags.iter().map(|(key, [a, b])| format!("{key}={a}/{b}")).collect();
        let who = if *joined { "ours" } else { "theirs" };
        text += &format!("  joined by {who} only: {}, such as {}: {}\n", found.len(), found[0].place, values.join(" "));
    }
    if groups.len() > show {
        text += &format!("  … and {} more groups\n", groups.len() - show);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_are_grouped_by_the_keys_that_differ() {
        let one =
            |place: &str, joined, key: &str| JoinDifference { place: place.into(), joined, tags: [(key.to_string(), ["a".to_string(), String::new()])].into() };
        let found = [one("w1+w2", true, "hov"), one("w3+w4", false, "lit"), one("w5+w6", false, "lit")];
        assert_eq!(join_words(&found, 1), "  joined by theirs only: 2, such as w3+w4: lit=a/\n  … and 1 more groups\n");
        assert_eq!(join_words(&found[..1], 1), "  joined by ours only: 1, such as w1+w2: hov=a/\n");
    }

    #[test]
    fn differences_are_counted_by_step_and_kind() {
        let one = |step, kind, place: &str| GraphDifference { step, kind, place: place.into(), detail: "ours 1, theirs 2".into() };
        let found = [one(Step::Signals, GraphKind::Order, "n1"), one(Step::Cut, GraphKind::Order, "n2"), one(Step::Signals, GraphKind::Order, "n3")];
        assert_eq!(
            words(&found, 1),
            "  after Cut, Order: 1\n    n2: ours 1, theirs 2\n  after Signals, Order: 2\n    n1: ours 1, theirs 2\n    … and 1 more\n"
        );
        assert_eq!(words(&[], 1), "");
    }
}
