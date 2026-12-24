//! What `graph` says of the roads and junctions of our own street graph (`importer/graph/`) that osm2streets' has
//! otherwise.

use std::collections::BTreeMap;

use citymodel_builder::importer::{GraphDifference, GraphKind, Step};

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

#[cfg(test)]
mod tests {
    use super::*;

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
