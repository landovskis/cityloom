//! The transit facts of a unit: what the worker computes for each street and junction of it, and what the server serves
//! and the editor reads. The types only; no I/O.

use serde::{Deserialize, Serialize};

/// The version of the facts' format. It is part of the stamp of kept facts, so a change to the format makes them be
/// computed again.
pub const FACTS_VERSION: u32 = 2;

/// The transit facts of one unit: the feeds they were computed from, then the streets and junctions they describe.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UnitFacts {
    /// The feeds the facts were computed from; a route's `source` indexes this list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    /// The streets of the unit that some transit route or OpenStreetMap route runs along.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub streets: Vec<StreetFacts>,
    /// The junctions that some transit route or OpenStreetMap route passes through.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub junctions: Vec<JunctionFacts>,
}

/// A feed the facts were computed from, as the version that was read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    /// The Transitland feed id.
    pub feed: String,
    /// Our own hash of the file, lower-case hex SHA-256.
    pub version: String,
    /// The day the file was fetched, `YYYY-MM-DD`.
    pub fetched: String,
    /// The names of the agencies the feed holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agencies: Vec<String>,
    /// The seasons the facts are counted in, in the order the departures and travel times refer to them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seasons: Vec<SeasonDates>,
}

/// The first and last day of a season, `YYYY-MM-DD`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeasonDates {
    pub start: String,
    pub end: String,
}

/// What the transit network says of one street.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StreetFacts {
    /// The OpenStreetMap ways the street is made of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ways: Vec<i64>,
    /// The street's line as `[lon, lat]` points, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub line: Vec<[f64; 2]>,
    /// The transit routes that run along the street, from the feeds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub routes: Vec<RouteFacts>,
    /// How long the street takes to cross, by source, season and direction.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub travel: Vec<TravelTime>,
    /// The stops on the street.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stops: Vec<StopFacts>,
    /// The bus routes OpenStreetMap maps along the street; only where `routes` is empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub osm: Vec<OsmRoute>,
}

/// A bus route OpenStreetMap maps, as far as the street's facts need it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OsmRoute {
    /// The relation's id.
    pub id: i64,
    /// The number or letters riders know it by (`ref`).
    pub reference: String,
    pub name: String,
    pub operator: String,
    /// Whether it runs forward along the street, from its first node to its last.
    pub forward: bool,
    /// Whether it runs backward along the street.
    pub backward: bool,
}

/// A transit route of a feed that runs along a street.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteFacts {
    /// Index into `UnitFacts::sources`.
    pub source: u32,
    /// The route's id in its feed.
    pub id: String,
    pub short_name: String,
    pub long_name: String,
    pub agency: String,
    /// Departures per season when it runs forward along the street, in `Period::ALL` order; `None` when it does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward: Option<Vec<[u32; 6]>>,
    /// Departures per season when it runs backward along the street, in `Period::ALL` order; `None` when it does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backward: Option<Vec<[u32; 6]>>,
}

/// How long a street takes to cross, for one season and direction of one source.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TravelTime {
    /// Index into `UnitFacts::sources`.
    pub source: u32,
    pub forward: bool,
    /// Index into the source's `seasons`.
    pub season: u32,
    /// Seconds to cross, in `Period::ALL` order; `None` for a period with no service.
    pub seconds: [Option<u32>; 6],
}

/// A stop of a feed on a street.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StopFacts {
    /// Index into `UnitFacts::sources`.
    pub source: u32,
    /// The stop's id in its feed.
    pub id: String,
    pub name: String,
    /// Whether it is served travelling forward along the street.
    pub forward: bool,
    /// Where the feed puts it, to five decimals.
    pub lon: f64,
    pub lat: f64,
    /// The ids of this source's routes that serve it on this street this way, sorted, each once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub routes: Vec<String>,
}

/// What the transit network says of one junction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JunctionFacts {
    /// The junction's OpenStreetMap node.
    pub node: i64,
    /// The passages of the feeds' routes through the junction.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub routes: Vec<Passage>,
    /// The OpenStreetMap bus routes through the junction, in order of id; only where `routes` is empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub osm: Vec<OsmPassage>,
}

/// An OpenStreetMap bus route through a junction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OsmPassage {
    /// The relation's id.
    pub id: i64,
    /// The number or letters riders know it by (`ref`); empty when it has none.
    pub reference: String,
}

/// One route's passage through a junction: which streets it comes from and goes to, and how it turns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Passage {
    /// Index into `UnitFacts::sources`.
    pub source: u32,
    /// The route's id in its feed.
    pub route: String,
    /// The ways of the street it comes from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from_ways: Vec<i64>,
    /// The ways of the street it goes to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to_ways: Vec<i64>,
    pub turn: TurnKind,
    /// Whether it runs forward along the road it comes from, as the road ran when the facts were computed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_forward: bool,
    /// Whether it runs forward along the road it goes to.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub to_forward: bool,
    /// Departures per season of the patterns that pass this way, in `Period::ALL` order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub departures: Vec<[u32; 6]>,
}

/// How a route turns at a junction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnKind {
    Straight,
    Left,
    Right,
    UTurn,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_field_filled() -> UnitFacts {
        UnitFacts {
            sources: vec![Source {
                feed: "f-example-transit".to_owned(),
                version: "0123456789abcdef".to_owned(),
                fetched: "2026-12-25".to_owned(),
                agencies: vec!["Example Transit".to_owned()],
                seasons: vec![SeasonDates { start: "2026-01-01".to_owned(), end: "2026-06-30".to_owned() }],
            }],
            streets: vec![StreetFacts {
                ways: vec![101, 102],
                line: vec![[-75.7, 45.4], [-75.71, 45.41]],
                routes: vec![RouteFacts {
                    source: 0,
                    id: "r1".to_owned(),
                    short_name: "1".to_owned(),
                    long_name: "Main Street".to_owned(),
                    agency: "Example Transit".to_owned(),
                    forward: Some(vec![[1, 2, 3, 4, 5, 6]]),
                    backward: Some(vec![[6, 5, 4, 3, 2, 1]]),
                }],
                travel: vec![TravelTime { source: 0, forward: true, season: 0, seconds: [Some(120), None, Some(90), None, Some(60), Some(60)] }],
                stops: vec![StopFacts {
                    source: 0,
                    id: "s1".to_owned(),
                    name: "Main & First".to_owned(),
                    forward: false,
                    lon: -75.70001,
                    lat: 45.40001,
                    routes: vec!["r1".to_owned()],
                }],
                osm: vec![OsmRoute {
                    id: 7,
                    reference: "2".to_owned(),
                    name: "Two".to_owned(),
                    operator: "Example Operator".to_owned(),
                    forward: true,
                    backward: true,
                }],
            }],
            junctions: vec![JunctionFacts {
                node: 42,
                routes: vec![
                    Passage {
                        source: 0,
                        route: "r1".to_owned(),
                        from_ways: vec![101],
                        to_ways: vec![102],
                        turn: TurnKind::Straight,
                        from_forward: true,
                        to_forward: true,
                        departures: vec![[1, 2, 3, 4, 5, 6]],
                    },
                    Passage {
                        source: 0,
                        route: "r1".to_owned(),
                        from_ways: vec![101],
                        to_ways: vec![103],
                        turn: TurnKind::Left,
                        from_forward: false,
                        to_forward: false,
                        departures: Vec::new(),
                    },
                    Passage {
                        source: 0,
                        route: "r1".to_owned(),
                        from_ways: vec![101],
                        to_ways: vec![104],
                        turn: TurnKind::Right,
                        from_forward: false,
                        to_forward: false,
                        departures: Vec::new(),
                    },
                    Passage {
                        source: 0,
                        route: "r1".to_owned(),
                        from_ways: vec![101],
                        to_ways: vec![101],
                        turn: TurnKind::UTurn,
                        from_forward: false,
                        to_forward: false,
                        departures: Vec::new(),
                    },
                ],
                osm: vec![OsmPassage { id: 7, reference: "2".to_owned() }],
            }],
        }
    }

    #[test]
    fn unit_facts_round_trip() {
        let facts = every_field_filled();
        let json = serde_json::to_string(&facts).expect("facts serialise");
        let back: UnitFacts = serde_json::from_str(&json).expect("facts deserialise");
        assert_eq!(back, facts);
    }

    #[test]
    fn empty_facts_write_no_lists() {
        assert_eq!(serde_json::to_string(&UnitFacts::default()).expect("facts serialise"), "{}");
    }

    #[test]
    fn empty_passage_writes_neither_way_list() {
        let passage = Passage {
            source: 0,
            route: "r1".to_owned(),
            from_ways: vec![],
            to_ways: vec![],
            turn: TurnKind::UTurn,
            from_forward: false,
            to_forward: false,
            departures: Vec::new(),
        };
        let json = serde_json::to_string(&passage).expect("passage serialises");
        assert_eq!(json, r#"{"source":0,"route":"r1","turn":"u_turn"}"#);
        let back: Passage = serde_json::from_str(&json).expect("passage deserialises");
        assert_eq!(back, passage);
    }

    #[test]
    fn a_passage_of_version_1_reads_with_no_departures() {
        let json = r#"{"source":0,"route":"r1","from_ways":[101],"to_ways":[102],"turn":"straight"}"#;
        let passage: Passage = serde_json::from_str(json).expect("passage deserialises");
        assert_eq!((passage.from_forward, passage.to_forward), (false, false));
        assert!(passage.departures.is_empty());
    }

    #[test]
    fn a_stop_no_route_serves_writes_no_route_list() {
        let stop = StopFacts { source: 0, id: "s1".to_owned(), name: "First".to_owned(), forward: true, lon: -75.5, lat: 45.5, routes: vec![] };
        let json = serde_json::to_string(&stop).expect("stop serialises");
        assert_eq!(json, r#"{"source":0,"id":"s1","name":"First","forward":true,"lon":-75.5,"lat":45.5}"#);
        assert_eq!(serde_json::from_str::<StopFacts>(&json).expect("stop deserialises"), stop);
    }

    #[test]
    fn route_without_a_direction_writes_no_key_for_it() {
        let route = RouteFacts {
            source: 0,
            id: "r1".to_owned(),
            short_name: "1".to_owned(),
            long_name: "Main Street".to_owned(),
            agency: "Example Transit".to_owned(),
            forward: None,
            backward: None,
        };
        let json = serde_json::to_string(&route).expect("route serialises");
        assert_eq!(json, r#"{"source":0,"id":"r1","short_name":"1","long_name":"Main Street","agency":"Example Transit"}"#);
        let back: RouteFacts = serde_json::from_str(&json).expect("route deserialises");
        assert_eq!(back, route);
    }
}
