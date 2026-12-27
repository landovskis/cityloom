//! The bus routes OpenStreetMap maps: each route once in the network (`Network::bus_routes`), and on each street and
//! junction which of them use it. They have no timetable.

use serde::{Deserialize, Serialize};

use crate::Direction;

/// A bus route: one `type=route`, `route=bus` relation of OpenStreetMap, so each way a line runs is usually a route of
/// its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusRoute {
    /// The relation's id.
    pub id: i64,
    /// The number or letters riders know it by (`ref`).
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator: Option<String>,
    /// Where it goes (`to`).
    #[serde(rename = "to", default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// How many of its ways are on no street of the whole area imported: outside it, or not a street of the network.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub missing: u32,
    /// How many times one of its ways does not join the one listed before it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gaps: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A street's use by a bus route.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusUse {
    /// The route's `BusRoute::id`.
    pub route: i64,
    /// Which way along the street it runs, forward being from `edge.from` to `edge.to`; none where OpenStreetMap's
    /// data does not tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub travel: Option<Direction>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction, Network};

    #[test]
    fn a_route_is_kept_with_its_ref_name_operator_and_destination() {
        let route = BusRoute {
            id: 7,
            reference: Some("24".into()),
            name: Some("Bus 24".into()),
            operator: Some("STM".into()),
            destination: Some("Victoria".into()),
            missing: 2,
            gaps: 1,
        };
        let json = serde_json::to_value(&route).unwrap();
        assert_eq!(json, serde_json::json!({"id": 7, "ref": "24", "name": "Bus 24", "operator": "STM", "to": "Victoria", "missing": 2, "gaps": 1}));
        assert_eq!(serde_json::from_value::<BusRoute>(json).unwrap(), route);
    }

    #[test]
    fn what_is_not_known_of_a_route_is_not_written() {
        let route: BusRoute = serde_json::from_str(r#"{"id":7}"#).unwrap();
        assert_eq!((route.reference.as_deref(), route.missing, route.gaps), (None, 0, 0));
        assert_eq!(serde_json::to_string(&route).unwrap(), r#"{"id":7}"#);
    }

    #[test]
    fn a_use_says_which_way_the_route_runs_where_it_is_known() {
        let known = BusUse { route: 7, travel: Some(Direction::Backward) };
        assert_eq!(serde_json::from_str::<BusUse>(&serde_json::to_string(&known).unwrap()).unwrap(), known);
        assert_eq!(serde_json::to_string(&BusUse { route: 7, travel: None }).unwrap(), r#"{"route":7}"#);
    }

    #[test]
    fn a_network_made_before_bus_routes_reads_with_none_and_writes_none() {
        let old = r#"{"left_hand":false,"junctions":[],"roads":[]}"#;
        let net: Network = serde_json::from_str(old).unwrap();
        assert!(net.bus_routes.is_empty());
        assert_eq!(serde_json::to_string(&net).unwrap(), old);
    }
}
