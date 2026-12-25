//! The keys the editor keeps a network's edits under.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use cityloom_editor::city::model::City;
use cityloom_streetsmodel::{Network, NodeId};

use crate::diff::{Difference, Kind};

/// What an edit's key stands for: the OSM ways and nodes of its place.
type Place = (BTreeSet<i64>, BTreeSet<i64>);

/// Every key, with the places that have it. Two places of one piece that share a key have none, as in the editor; two in
/// pieces apart both keep it, where a city read whole would give it to neither. Two of the same ways and nodes count once.
type Keys = BTreeMap<String, BTreeSet<Place>>;

/// How large a piece of a city is read at once, in metres. The app opens areas of about this size, never a whole city,
/// and the editor's city takes a time that grows with the square of its size.
const PIECE_M: f64 = 1_000.0;

/// Every key the editor would keep an edit of `network` under, with its place. A place without one (two close together
/// that share a key, a junction that cannot be drawn) is left out: an edit of it is not kept.
pub fn keys(network: &Network) -> Keys {
    keys_in(network, PIECE_M)
}

/// `keys`, read in square pieces of `piece_m`, on as many threads as the machine runs at once.
fn keys_in(network: &Network, piece_m: f64) -> Keys {
    let mut squares: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for (i, junction) in network.junctions.iter().enumerate() {
        let square = |at_m: f64| (at_m / piece_m).floor() as i64;
        squares.entry((square(junction.position.x_m()), square(junction.position.y_m()))).or_default().push(i);
    }
    let squares: Vec<Vec<usize>> = squares.into_values().collect();
    let meeting = Meeting::of(network);
    let next = AtomicUsize::new(0);
    let read = || {
        let mut found = Keys::new();
        while let Some(square) = squares.get(next.fetch_add(1, Ordering::Relaxed)) {
            merge(&mut found, meeting.keys_of(square));
        }
        found
    };
    let mut all = Keys::new();
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..std::thread::available_parallelism().map_or(1, usize::from)).map(|_| scope.spawn(read)).collect();
        for thread in threads {
            merge(&mut all, thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
        }
    });
    all
}

fn merge(into: &mut Keys, from: Keys) {
    for (key, places) in from {
        into.entry(key).or_default().extend(places);
    }
}

/// A network's roads by the junctions they meet at.
struct Meeting<'a> {
    network: &'a Network,
    /// The junctions' positions in the network.
    at: BTreeMap<NodeId, usize>,
    /// For each junction, its roads' positions in the network.
    roads: Vec<Vec<usize>>,
}

impl<'a> Meeting<'a> {
    fn of(network: &'a Network) -> Meeting<'a> {
        let at: BTreeMap<NodeId, usize> = network.junctions.iter().enumerate().map(|(i, j)| (j.id, i)).collect();
        let mut roads = vec![Vec::new(); network.junctions.len()];
        for (i, road) in network.roads.iter().enumerate() {
            for junction in BTreeSet::from([road.edge.from, road.edge.to]).iter().filter_map(|id| at.get(id)) {
                roads[*junction].push(i);
            }
        }
        Meeting { network, at, roads }
    }

    /// The roads that meet at `junctions`, and the junctions at their ends with these.
    fn reach(&self, junctions: &BTreeSet<usize>) -> (BTreeSet<usize>, BTreeSet<usize>) {
        let roads: BTreeSet<usize> = junctions.iter().flat_map(|&j| self.roads[j].iter().copied()).collect();
        let ends = roads.iter().flat_map(|&r| [self.network.roads[r].edge.from, self.network.roads[r].edge.to]);
        let reached = ends.filter_map(|id| self.at.get(&id).copied()).chain(junctions.iter().copied()).collect();
        (roads, reached)
    }

    /// The keys of `junctions` and of the streets that meet there. A street's key depends on the others that join the same
    /// two ends, which all meet at either of them. The junctions at the far ends lack some of their roads here: they are
    /// read with their own piece.
    fn keys_of(&self, junctions: &[usize]) -> Keys {
        let own: BTreeSet<usize> = junctions.iter().copied().collect();
        let (roads, reached) = self.reach(&own);
        let piece = Network {
            left_hand: self.network.left_hand,
            junctions: reached.iter().map(|&j| self.network.junctions[j].clone()).collect(),
            roads: roads.iter().map(|&r| self.network.roads[r].clone()).collect(),
            ..Network::default()
        };
        let nodes: BTreeSet<i64> = own.iter().flat_map(|&j| self.network.junctions[j].provenance.nodes().map(|n| n.id)).collect();
        let city = City::from_network(&piece, "Parity");
        // the city numbers its places from 1 and has no more of them than the network; to ask its view for the numbers
        // would draw it whole
        let up_to = |count: usize| 1..=count as u32;
        // a street with no OSM node at either end cannot be told to be of this piece or of its rim: it is kept with both
        let streets = up_to(piece.roads.len()).filter_map(|uid| city.street_record(uid)).map(|(key, record)| (key, (record.ways, record.nodes)));
        let streets = streets.filter(|(_, (_, ends))| ends.is_empty() || !ends.is_disjoint(&nodes));
        let junctions = up_to(piece.junctions.len()).filter(|&uid| city.junction_key(uid).is_some_and(|key| Self::is_own(&key, &nodes)));
        let junctions = junctions.filter_map(|uid| city.junction_record(uid)).map(|(key, record)| (key, (BTreeSet::new(), record.nodes)));
        let mut keys = Keys::new();
        for (key, place) in streets.chain(junctions) {
            keys.entry(key).or_default().insert(place);
        }
        keys
    }

    /// Whether a junction's key, `n` and its smallest node, is of one of `nodes`: asked before its record, which is by far
    /// the longest to make.
    fn is_own(key: &str, nodes: &BTreeSet<i64>) -> bool {
        key.strip_prefix('n').and_then(|id| id.parse().ok()).is_some_and(|id: i64| nodes.contains(&id))
    }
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
        cityloom_streetmodel_builder::importer::import(CROSSING).expect("the fixture reads")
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
        let node = cityloom_streetsmodel::NodeRef::new(i64::MAX);
        junction.expect("the streets cross").provenance.refs.push(node.into());
        let found = differences(&crossing(), &after);
        assert!(found.iter().any(|d| d.kind == Kind::KeyMoved && d.place.starts_with('n')), "{found:?}");
    }

    /// The keys of `network` as one city.
    fn whole(network: &Network) -> Keys {
        let city = City::from_network(network, "Parity");
        let view = city.view(0);
        let mut whole = Keys::new();
        for (key, record) in view.edges.iter().filter_map(|e| city.street_record(e.uid)) {
            whole.entry(key).or_default().insert((record.ways, record.nodes));
        }
        for (key, record) in view.nodes.iter().filter_map(|n| city.junction_record(n.uid)) {
            whole.entry(key).or_default().insert((BTreeSet::new(), record.nodes));
        }
        whole
    }

    #[test]
    fn the_keys_read_piece_by_piece_are_those_of_the_whole_city() {
        let import = |osm: &[u8]| cityloom_streetmodel_builder::importer::import(osm).expect("the fixture reads");
        let kreuzberg = import(include_bytes!("../../tests/importer/data/kreuzberg.osm"));
        let left_hand = Network { left_hand: true, ..kreuzberg.clone() };
        let mut lacks_an_end = kreuzberg.clone();
        lacks_an_end.junctions.remove(lacks_an_end.junctions.len() / 2);
        for (name, network) in [
            ("plateau", import(include_bytes!("../../tests/importer/data/plateau.osm"))),
            ("kreuzberg", kreuzberg),
            ("left hand", left_hand),
            ("a junction gone", lacks_an_end),
        ] {
            let whole = whole(&network);
            assert!(whole.len() > 50, "{name}: {}", whole.len());
            for piece_m in [40.0, 150.0, 10_000.0] {
                assert_eq!(keys_in(&network, piece_m), whole, "{name}, in pieces of {piece_m} m");
            }
        }
        assert_eq!(keys(&Network::default()), Keys::new());
    }
}
