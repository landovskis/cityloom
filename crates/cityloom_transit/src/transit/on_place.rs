//! The port the claims of a street or junction of the city read its buses through (`shared::place_facts::PlaceTransit`),
//! implemented over the area's facts (`TransitVm`): `street` and `junction` cannot use this slice.

use std::collections::{BTreeMap, BTreeSet};

use cityloom_streetsmodel::{Frame, NodeId, Road, RoadId};
use leptos::prelude::{ArcRwSignal, Get, Set};

use crate::city::model::City;
use crate::city::store::CityStore;
use crate::shared::place_facts::{ArmRoute, FeedDate, JunctionPlaceFacts, PlaceRoute, PlaceStop, PlaceTransit, StreetPlaceFacts, TransitCopy};
use crate::transit::model::{FeedRef, JunctionTransit, Provider, StreetTransit, share_along};
use crate::transit::vm::TransitVm;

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
    /// Its node, and the key of each road of the network that the city has a street of.
    Junction { node: NodeId, keys: BTreeMap<RoadId, String> },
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
            Some(Place::Junction { node: *nodes.get(&node)?, keys })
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
    fn current(&self) -> Option<TransitCopy> {
        // both reads are tracked, so what reads this sees the facts arrive
        let vm = self.facts.get().filter(TransitVm::known)?;
        match &self.place {
            Place::Street { road, length_mm, frame } => {
                Some(TransitCopy { street: Some(street_facts(vm.street(road.edge.id), road, *length_mm, frame)), junction: None })
            }
            Place::Junction { node, keys } => Some(TransitCopy { street: None, junction: Some(junction_facts(vm.junction(*node), keys)) }),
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
    // with no length there is nowhere to place a stop
    let stops = found.stops.iter().zip(std::iter::repeat(length_mm)).filter_map(|(s, length)| {
        let share = share_along(road, frame.local(s.lon, s.lat).into());
        let along_mm = (share * f64::from(length?)).round() as i32;
        Some(PlaceStop { feed: s.source.feed.clone(), forward: s.forward, along_mm, routes: s.routes.clone() })
    });
    let used = found.routes.iter().filter_map(|r| r.source.as_ref()).chain(found.stops.iter().map(|s| &s.source));
    StreetPlaceFacts { sources: sources(used), routes, stops: stops.collect() }
}

/// A feed's routes that arrive by a street of the city, each once for each street.
fn junction_facts(found: Option<JunctionTransit>, keys: &BTreeMap<RoadId, String>) -> JunctionPlaceFacts {
    let Some(found) = found.filter(|j| j.provider == Provider::Feed) else { return JunctionPlaceFacts::default() };
    let mut routes: Vec<ArmRoute> = Vec::new();
    let mut used: Vec<&FeedRef> = Vec::new();
    for r in &found.routes {
        let (Some(source), Some(from)) = (&r.source, r.from.and_then(|road| keys.get(&road))) else { continue };
        let route = ArmRoute { from: from.clone(), reference: r.reference.clone(), feed: source.feed.clone(), agency: r.agency.clone() };
        if !routes.contains(&route) {
            routes.push(route);
            used.push(source);
        }
    }
    JunctionPlaceFacts { sources: sources(used.into_iter()), routes }
}
