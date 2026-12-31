//! The port the claims of a street or junction of the city read its buses through (`cityloom_util_design_model::place_facts::PlaceTransit`),
//! implemented over the area's facts (`TransitVm`): `street` and `junction` cannot use this slice.

use std::collections::{BTreeMap, BTreeSet};

use cityloom_streetsmodel::{Frame, NodeId, Road, RoadId};
use leptos::prelude::{ArcRwSignal, Get, Set};

use crate::city::model::City;
use crate::city::store::CityStore;
use crate::transit::model::{FeedRef, JunctionTransit, Provider, StopFact, StreetTransit, past_an_end, share_along};
use crate::transit::vm::TransitVm;
use cityloom_util_design_model::place_facts::{ArmRoute, FeedDate, JunctionPlaceFacts, PlaceRoute, PlaceStop, PlaceTransit, StreetPlaceFacts, TransitCopy};

/// The facts of one place of the city, a street or a junction, found in the area's facts by the network's own ids.
#[derive(Clone)]
pub struct PlaceOnCity {
    /// None until the area's facts are made.
    facts: ArcRwSignal<Option<TransitVm>>,
    place: Place,
}

#[derive(Clone)]
enum Place {
    /// Its road, and its length as the city measures it, which the claims place stops by.
    Street { road: Road, length_mm: Option<i32>, frame: Frame },
    /// Its node, the key of each road of the network that the city has a street of, and the node each road starts
    /// from and ends at.
    Junction { node: NodeId, keys: BTreeMap<RoadId, String>, ends: BTreeMap<RoadId, (NodeId, NodeId)> },
    /// The network has no such place: nothing is ever known of it.
    Nowhere,
}

impl PlaceOnCity {
    /// The street numbered `edge` in the city of `store`.
    pub fn street(store: &CityStore, edge: u32) -> PlaceOnCity {
        let place = store.network().and_then(|network| {
            let id = *City::network_ids(&network).0.get(&edge)?;
            let frame = store.area().bounds().frame();
            let length_mm = store.open().street_length_mm(edge);
            Some(Place::Street { road: network.roads.into_iter().find(|r| r.edge.id == id)?, length_mm, frame })
        });
        PlaceOnCity::at(place)
    }

    /// The junction numbered `node` in the city of `store`.
    pub fn junction(store: &CityStore, node: u32) -> PlaceOnCity {
        let place = store.network().and_then(|network| {
            let (roads, nodes) = City::network_ids(&network);
            let city = store.open();
            let keys = roads.into_iter().filter_map(|(uid, road)| Some((road, city.street_key(uid)?))).collect();
            let ends = network.roads.iter().map(|r| (r.edge.id, (r.edge.from, r.edge.to))).collect();
            Some(Place::Junction { node: *nodes.get(&node)?, keys, ends })
        });
        PlaceOnCity::at(place)
    }

    fn at(place: Option<Place>) -> PlaceOnCity {
        PlaceOnCity { facts: ArcRwSignal::new(None), place: place.unwrap_or(Place::Nowhere) }
    }

    /// Takes the area's facts, once they are made.
    pub fn taker(&self) -> impl FnOnce(TransitVm) + 'static {
        let facts = self.facts.clone();
        move |vm| facts.set(Some(vm))
    }
}

impl PlaceTransit for PlaceOnCity {
    fn confirmed(&self) -> bool {
        self.facts.get().is_some_and(|vm| vm.confirmed())
    }

    fn current(&self) -> Option<TransitCopy> {
        // both reads are tracked, so what reads this sees the facts arrive
        let vm = self.facts.get().filter(TransitVm::known)?;
        match &self.place {
            Place::Street { road, length_mm, frame } => {
                Some(TransitCopy { street: Some(street_facts(vm.street(road.edge.id), road, *length_mm, frame)), junction: None })
            }
            Place::Junction { node, keys, ends } => {
                // whether the route leaves towards the junction by the road at some time of the season, where the
                // road's facts say: a passage is of any season's patterns
                let runs = |road: RoadId, id: &str, feed: &FeedRef| {
                    ends.get(&road).is_none_or(|&(from, to)| departs_towards(vm.street(road), (from, to), *node, id, feed))
                };
                Some(TransitCopy { street: None, junction: Some(junction_facts(vm.junction(*node), keys, runs)) })
            }
            Place::Nowhere => None,
        }
    }
}

/// The feeds of `used`, each once, in order.
fn sources<'a>(used: impl Iterator<Item = &'a FeedRef>) -> Vec<FeedDate> {
    let feeds: BTreeSet<(&str, &str, &str)> = used.map(|s| (s.feed.as_str(), s.version.as_str(), s.date.as_str())).collect();
    feeds.into_iter().map(|(feed, version, date)| FeedDate { feed: feed.to_owned(), version: version.to_owned(), date: date.to_owned() }).collect()
}

/// Buses per hour in the hundredths a claim keeps.
fn hundredths(per_hour: [f64; 6]) -> [u32; 6] {
    per_hour.map(|buses| (buses * 100.0).round() as u32)
}

/// Forward is `road`'s `edge.from` to `edge.to`, which is the way the lanes of the city's street run `away`.
fn street_facts(found: Option<StreetTransit>, road: &Road, length_mm: Option<i32>, frame: &Frame) -> StreetPlaceFacts {
    let Some(found) = found else { return StreetPlaceFacts::default() };
    let routes = found
        .routes
        .iter()
        .map(|r| PlaceRoute {
            id: r.id.clone(),
            reference: r.reference.clone(),
            agency: r.agency.clone(),
            feed: r.source.as_ref().map(|s| s.feed.clone()),
            forward: r.forward,
            backward: r.backward,
            hourly: r.buses_per_hour.map(|(forward, backward)| (hundredths(forward), hundredths(backward))),
        })
        .collect();
    // a road cut by the area's box is given the stored street's stops beyond the cut too: they are none of its
    let at = |s: &StopFact| frame.local(s.lon, s.lat).into();
    let own: Vec<&StopFact> = found.stops.iter().filter(|s| !past_an_end(road, at(s))).collect();
    // with no length there is nowhere to place a stop
    let stops = own.iter().zip(std::iter::repeat(length_mm)).filter_map(|(s, length)| {
        let share = share_along(road, at(s));
        let along_mm = (share * f64::from(length?)).round() as i32;
        Some(PlaceStop { feed: s.source.feed.clone(), forward: s.forward, along_mm, routes: s.routes.clone() })
    });
    let used = found.routes.iter().filter_map(|r| r.source.as_ref()).chain(own.iter().map(|s| &s.source));
    StreetPlaceFacts { sources: sources(used), routes, stops: stops.collect() }
}

/// Whether the route (its id and feed) has a departure towards `node` along the road from `from` to `to`, by the
/// road's facts; true where they do not list it with figures, which says nothing either way.
fn departs_towards(road: Option<StreetTransit>, (from, to): (NodeId, NodeId), node: NodeId, id: &str, feed: &FeedRef) -> bool {
    let listed = road.into_iter().flat_map(|street| street.routes).find(|r| r.id == id && r.source.as_ref() == Some(feed));
    let Some((forward, backward)) = listed.and_then(|r| r.buses_per_hour) else { return true };
    let some = |figures: [f64; 6]| figures.iter().any(|&buses| buses > 0.0);
    to == node && some(forward) || from == node && some(backward)
}

/// A feed's routes that arrive by a street of the city, each once for each street, of those `runs` there now. The
/// sources are of all that arrive, running or not: a season with no departure is no change of schedule.
fn junction_facts(found: Option<JunctionTransit>, keys: &BTreeMap<RoadId, String>, runs: impl Fn(RoadId, &str, &FeedRef) -> bool) -> JunctionPlaceFacts {
    let Some(found) = found.filter(|j| j.provider == Provider::Feed) else { return JunctionPlaceFacts::default() };
    let mut routes: Vec<ArmRoute> = Vec::new();
    let mut used: Vec<&FeedRef> = Vec::new();
    for r in &found.routes {
        let (Some(source), Some(road)) = (&r.source, r.from) else { continue };
        let Some(from) = keys.get(&road) else { continue };
        used.push(source);
        if !runs(road, &r.id, source) {
            continue;
        }
        let route = ArmRoute { from: from.clone(), reference: r.reference.clone(), feed: source.feed.clone(), agency: r.agency.clone() };
        if !routes.contains(&route) {
            routes.push(route);
        }
    }
    JunctionPlaceFacts { sources: sources(used.into_iter()), routes }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transit::model::{JunctionRoute, StreetRoute};

    fn feed(id: &str) -> FeedRef {
        FeedRef { feed: id.to_owned(), version: "v1".to_owned(), date: "2026-09-01".to_owned() }
    }

    fn arriving(reference: &str, from: Option<u32>, source: Option<&str>) -> JunctionRoute {
        JunctionRoute {
            id: reference.to_owned(),
            reference: reference.to_owned(),
            agency: "STM".to_owned(),
            turn: None,
            from: from.map(RoadId),
            to: None,
            buses_per_hour: None,
            source: source.map(feed),
        }
    }

    #[test]
    fn a_junction_keeps_each_feed_route_once_for_each_street_of_the_city_it_arrives_by() {
        let keys = BTreeMap::from([(RoadId(1), "w1".to_owned())]);
        let routes = vec![
            arriving("80", Some(1), Some("f-b")),
            arriving("24", Some(1), Some("f-a")),
            // another turn of the same route
            arriving("24", Some(1), Some("f-a")),
            // a road the city has no street of, a road not known, and no feed
            arriving("9", Some(2), Some("f-c")),
            arriving("10", None, Some("f-c")),
            arriving("11", Some(1), None),
        ];
        let found = junction_facts(Some(JunctionTransit { provider: Provider::Feed, routes: routes.clone() }), &keys, |_, _, _| true);
        assert_eq!(found.routes.iter().map(|r| (r.from.as_str(), r.reference.as_str())).collect::<Vec<_>>(), [("w1", "80"), ("w1", "24")]);
        assert_eq!(found.sources.iter().map(|s| s.feed.as_str()).collect::<Vec<_>>(), ["f-a", "f-b"]);
        // a feed none of whose routes runs now is still one of the junction's
        let idle = junction_facts(Some(JunctionTransit { provider: Provider::Feed, routes: routes.clone() }), &keys, |_, _, feed| feed.feed != "f-b");
        assert_eq!(idle.routes.iter().map(|r| r.reference.as_str()).collect::<Vec<_>>(), ["24"]);
        assert_eq!(idle.sources, found.sources);
        let openstreetmaps = JunctionTransit { provider: Provider::OpenStreetMap, routes };
        assert_eq!(junction_facts(Some(openstreetmaps), &keys, |_, _, _| true), JunctionPlaceFacts::default());
        assert_eq!(junction_facts(None, &keys, |_, _, _| true), JunctionPlaceFacts::default());
    }

    #[test]
    fn a_stop_of_the_stored_street_past_where_the_road_is_cut_is_not_the_roads() {
        let frame = Frame { south: 45.5, west: -73.6, north: 45.51, east: -73.59 };
        // cut by the area's box: 200 m, of a stored street that goes on
        let road = Road {
            edge: cityloom_streetsmodel::Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
            provenance: Default::default(),
            against: Vec::new(),
            name: "Rue".to_owned(),
            road_type: cityloom_streetsmodel::RoadType::Local,
            zones: Vec::new(),
            points: vec![cityloom_streetsmodel::Point::new(100.0, 300.0), cityloom_streetsmodel::Point::new(300.0, 300.0)],
        };
        let stop = |x: f64, y: f64, feed_id: &str| {
            let [lon, lat] = frame.lon_lat(x, y);
            StopFact { id: feed_id.to_owned(), name: String::new(), forward: true, lon, lat, routes: Vec::new(), source: feed(feed_id) }
        };
        // beside the end, before the start, and far past the end
        let stops = vec![stop(300.0, 320.0, "f-a"), stop(40.0, 300.0, "f-b"), stop(700.0, 300.0, "f-c")];
        let found = StreetTransit { provider: Provider::Feed, routes: Vec::new(), travel: Vec::new(), stops };
        let facts = street_facts(Some(found), &road, Some(200_000), &frame);
        assert_eq!(facts.stops.iter().map(|s| (s.feed.as_str(), s.along_mm)).collect::<Vec<_>>(), [("f-a", 200_000)]);
        assert_eq!(facts.sources.iter().map(|s| s.feed.as_str()).collect::<Vec<_>>(), ["f-a"], "only what the road's facts are from");
    }

    #[test]
    fn openstreetmaps_routes_have_no_figures_or_source_and_a_street_with_no_length_places_no_stop() {
        let route = StreetRoute {
            id: "7".to_owned(),
            reference: "24".to_owned(),
            name: String::new(),
            agency: "STM".to_owned(),
            forward: true,
            backward: false,
            buses_per_hour: None,
            source: None,
        };
        let stop = StopFact { id: "s".to_owned(), name: String::new(), forward: true, lon: 0.0, lat: 0.0, routes: Vec::new(), source: feed("f-a") };
        let found = StreetTransit { provider: Provider::OpenStreetMap, routes: vec![route], travel: Vec::new(), stops: vec![stop] };
        let road = Road {
            edge: cityloom_streetsmodel::Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
            provenance: Default::default(),
            against: Vec::new(),
            name: "Rue".to_owned(),
            road_type: cityloom_streetsmodel::RoadType::Local,
            zones: Vec::new(),
            points: Vec::new(),
        };
        let frame = Frame { south: 45.5, west: -73.6, north: 45.51, east: -73.59 };
        let facts = street_facts(Some(found), &road, None, &frame);
        assert_eq!((facts.routes[0].feed.clone(), facts.routes[0].hourly), (None, None));
        assert_eq!(facts.stops, []);
        // the stop's feed is one of the place's all the same
        assert_eq!(facts.sources.iter().map(|s| s.feed.as_str()).collect::<Vec<_>>(), ["f-a"]);
    }
}
