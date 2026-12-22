//! The keys the editor keeps a network's edits under.

use std::collections::{BTreeMap, BTreeSet};

use cityloom_editor::city::model::City;
use cityloom_model::Network;

use crate::diff::{Difference, Kind};

/// What an edit's key stands for: the OSM ways and nodes of its place.
type Place = (BTreeSet<i64>, BTreeSet<i64>);

/// Every key the editor would keep an edit of `network` under, with its place. A place without one (two that share a key,
/// a junction that cannot be drawn) is left out: an edit of it is not kept.
pub fn keys(network: &Network) -> BTreeMap<String, Place> {
    let city = City::from_network(network, "Parity");
    // the city numbers its places from 1 and has no more of them than the network; to ask its view for the numbers
    // would draw it whole
    let up_to = |count: usize| 1..=count as u32;
    let streets = up_to(network.roads.len()).filter_map(|uid| city.street_record(uid)).map(|(key, record)| (key, (record.ways, record.nodes)));
    let junctions = up_to(network.junctions.len()).filter_map(|uid| city.junction_record(uid)).map(|(key, record)| (key, (BTreeSet::new(), record.nodes)));
    streets.chain(junctions).collect()
}

/// What an edit of `before` would no longer find in `after`, or find elsewhere, and the keys that are new.
pub fn differences(before: &Network, after: &Network) -> Vec<Difference> {
    let (old, new) = (keys(before), keys(after));
    let told = |kind, key: &String, detail| Difference { kind, place: key.clone(), detail };
    let mut found = Vec::new();
    for (key, place) in &old {
        match new.get(key) {
            None => found.push(told(Kind::KeyLost, key, "no place has this key now".into())),
            Some(now) if now != place => found.push(told(Kind::KeyMoved, key, format!("was of {place:?}, is of {now:?}"))),
            Some(_) => (),
        }
    }
    found.extend(new.keys().filter(|key| !old.contains_key(*key)).map(|key| told(Kind::KeyGained, key, "no place had this key".into())));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const CROSSING: &[u8] = include_bytes!("../../tests/importer/crossing.osm");

    fn crossing() -> Network {
        citymodel_builder::importer::import(CROSSING).expect("the fixture reads")
    }

    #[test]
    fn the_keys_are_those_the_editor_keeps_edits_under() {
        let keys = keys(&crossing());
        assert_eq!(keys.keys().filter(|k| k.starts_with('w')).count(), 4, "a street for each arm: {keys:?}");
        assert_eq!(keys.keys().filter(|k| k.starts_with('n')).count(), 1, "the junction: {keys:?}");
    }

    #[test]
    fn the_same_network_keeps_every_key() {
        assert_eq!(differences(&crossing(), &crossing()), []);
    }

    #[test]
    fn a_street_that_is_gone_loses_its_key() {
        let mut after = crossing();
        after.roads.pop();
        let found = differences(&crossing(), &after);
        assert!(found.iter().any(|d| d.kind == Kind::KeyLost && d.place.starts_with('w')), "{found:?}");
    }

    #[test]
    fn a_key_that_names_another_place_is_told() {
        // the junction takes in one more node, of a larger id: its key, the smallest, stays and its place does not
        let mut after = crossing();
        let junction = after.junctions.iter_mut().find(|j| j.junction && after.roads.iter().filter(|r| r.edge.from == j.id || r.edge.to == j.id).count() > 2);
        let node = cityloom_model::NodeRef::new(i64::MAX);
        junction.expect("the streets cross").provenance.refs.push(node.into());
        let found = differences(&crossing(), &after);
        assert!(found.iter().any(|d| d.kind == Kind::KeyMoved && d.place.starts_with('n')), "{found:?}");
    }

    #[test]
    fn no_place_the_city_shows_is_left_out() {
        let network = crossing();
        let city = City::from_network(&network, "Parity");
        let view = city.view(0);
        let streets = view.edges.iter().filter_map(|e| city.street_record(e.uid)).map(|(key, _)| key);
        let shown: BTreeSet<String> = streets.chain(view.nodes.iter().filter_map(|n| city.junction_record(n.uid)).map(|(key, _)| key)).collect();
        assert_eq!(keys(&network).into_keys().collect::<BTreeSet<_>>(), shown);
    }
}
