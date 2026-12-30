//! What a place's claims know of the buses that use it, and the port they read it through. A slice above `street` and
//! `junction` fetches the facts, so it implements the port for them. Data only, no wording.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// The periods `PlaceRoute::hourly` gives figures for, for the slices that read them.
pub use cityloom_transitmodel::Period;
/// The chosen feeds, with the agency and licence of each, for the slices that credit them.
pub use cityloom_transitmodel::{Feed, feeds};

fn is_empty<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// A feed that facts come from: its id, the version that was read and the day it was fetched, `YYYY-MM-DD`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedDate {
    #[serde(default, skip_serializing_if = "is_empty")]
    pub feed: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub version: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub date: String,
}

/// A bus route that runs along a street.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceRoute {
    #[serde(default, skip_serializing_if = "is_empty")]
    pub id: String,
    /// The number or letters riders know it by.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub reference: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub agency: String,
    /// The feed's id; `None` for a route of OpenStreetMap.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub feed: Option<String>,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub forward: bool,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub backward: bool,
    /// Hundredths of buses per hour, forward then backward, in `Period::ALL` order.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub hourly: Option<([u32; 6], [u32; 6])>,
}

/// A feed's stop on a street.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceStop {
    #[serde(default, skip_serializing_if = "is_empty")]
    pub feed: String,
    /// Whether it is served travelling forward along the street.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub forward: bool,
    /// How far along the street it is, from `edge.from`.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub along_mm: i32,
    /// The ids of the feed's routes that serve it.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub routes: Vec<String>,
}

/// What is known of the buses of a street.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreetPlaceFacts {
    #[serde(default, skip_serializing_if = "is_empty")]
    pub sources: Vec<FeedDate>,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub routes: Vec<PlaceRoute>,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub stops: Vec<PlaceStop>,
}

/// A feed's route that arrives at a junction by one of its streets.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmRoute {
    /// The arriving street's key, as `city::keys` writes it.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub from: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub reference: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub feed: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub agency: String,
}

/// What is known of the buses of a junction.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JunctionPlaceFacts {
    #[serde(default, skip_serializing_if = "is_empty")]
    pub sources: Vec<FeedDate>,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub routes: Vec<ArmRoute>,
}

/// The facts of one place, a street or a junction, as claims read them and a design keeps them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitCopy {
    #[serde(default, skip_serializing_if = "is_empty")]
    pub street: Option<StreetPlaceFacts>,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub junction: Option<JunctionPlaceFacts>,
}

/// Where a place's current facts come from.
pub trait PlaceTransit {
    /// Tracked. `None` while facts are unavailable; empty facts where no route uses the place.
    fn current(&self) -> Option<TransitCopy>;
    /// Tracked: whether the server has answered for the facts `current` gives, so that they are the schedule as it is
    /// now and not only what this device kept from an earlier visit.
    fn confirmed(&self) -> bool;
}

/// For a place that has no way to get facts.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoTransit;

impl PlaceTransit for NoTransit {
    fn current(&self) -> Option<TransitCopy> {
        None
    }

    fn confirmed(&self) -> bool {
        false
    }
}

/// Facts a test sets and changes (`set`), tracked as a real adapter's are.
#[cfg(any(test, feature = "testing"))]
#[derive(Clone, Default)]
pub struct FakeTransit {
    facts: reactive_graph::signal::ArcRwSignal<Option<TransitCopy>>,
    confirmed: reactive_graph::signal::ArcRwSignal<bool>,
}

#[cfg(any(test, feature = "testing"))]
impl FakeTransit {
    pub fn holding(facts: Option<TransitCopy>) -> FakeTransit {
        FakeTransit { facts: reactive_graph::signal::ArcRwSignal::new(facts), confirmed: reactive_graph::signal::ArcRwSignal::new(true) }
    }

    /// Whether the server has answered for the facts; it has unless a test says otherwise.
    pub fn confirm(&self, confirmed: bool) {
        reactive_graph::traits::Set::set(&self.confirmed, confirmed);
    }

    pub fn set(&self, facts: Option<TransitCopy>) {
        reactive_graph::traits::Set::set(&self.facts, facts);
    }
}

#[cfg(any(test, feature = "testing"))]
impl PlaceTransit for FakeTransit {
    fn current(&self) -> Option<TransitCopy> {
        reactive_graph::traits::Get::get(&self.facts)
    }

    fn confirmed(&self) -> bool {
        reactive_graph::traits::Get::get(&self.confirmed)
    }
}

impl TransitCopy {
    /// Whether it says anything from a feed: it has some source and some route, which on a street is a feed's and not only
    /// OpenStreetMap's.
    pub fn has_feed_figures(&self) -> bool {
        self.street.as_ref().is_some_and(|s| !s.sources.is_empty() && s.routes.iter().any(|r| r.feed.is_some()))
            || self.junction.as_ref().is_some_and(|j| !j.sources.is_empty() && !j.routes.is_empty())
    }

    /// Where the feeds or versions of `current` differ from these: the oldest date among the feeds and versions that only
    /// these have, then among those only `current` has, `None` for a side with none. `None` where they are the same, and
    /// where `current` is older than these for a feed both have: it replaces nothing.
    pub fn replaced_by(&self, current: &TransitCopy) -> Option<(Option<String>, Option<String>)> {
        let (old, new) = (self.versions(), current.versions());
        let older = current.sources().any(|c| self.sources().any(|s| s.feed == c.feed && c.date < s.date && c.version != s.version));
        (old != new && !older).then(|| (self.oldest_date_not_in(&new), current.oldest_date_not_in(&old)))
    }

    fn sources(&self) -> impl Iterator<Item = &FeedDate> {
        let street = self.street.iter().flat_map(|s| &s.sources);
        street.chain(self.junction.iter().flat_map(|j| &j.sources))
    }

    fn versions(&self) -> BTreeSet<(&str, &str)> {
        self.sources().map(|s| (s.feed.as_str(), s.version.as_str())).collect()
    }

    fn oldest_date_not_in(&self, versions: &BTreeSet<(&str, &str)>) -> Option<String> {
        let only_here = self.sources().filter(|s| !versions.contains(&(s.feed.as_str(), s.version.as_str())));
        only_here.map(|s| &s.date).min().cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(feed: &str, version: &str, date: &str) -> FeedDate {
        FeedDate { feed: feed.to_owned(), version: version.to_owned(), date: date.to_owned() }
    }

    fn street_copy(sources: Vec<FeedDate>) -> TransitCopy {
        TransitCopy { street: Some(StreetPlaceFacts { sources, ..Default::default() }), junction: None }
    }

    #[test]
    fn a_copy_with_no_route_has_no_feed_figures() {
        let sources = vec![feed("f-a", "v1", "2026-10-01")];
        assert!(!TransitCopy::default().has_feed_figures());
        assert!(!street_copy(sources.clone()).has_feed_figures());
        let routes_of_openstreetmap = StreetPlaceFacts { routes: vec![PlaceRoute::default()], ..Default::default() };
        assert!(!TransitCopy { street: Some(routes_of_openstreetmap), junction: None }.has_feed_figures());

        // A feed listed beside routes that are all OpenStreetMap's gives no figure.
        let routes = vec![PlaceRoute::default()];
        let street = StreetPlaceFacts { sources: sources.clone(), routes, ..Default::default() };
        assert!(!TransitCopy { street: Some(street), junction: None }.has_feed_figures());

        let routes = vec![PlaceRoute { feed: Some("f-a".to_owned()), ..Default::default() }];
        let no_source = StreetPlaceFacts { routes: routes.clone(), ..Default::default() };
        assert!(!TransitCopy { street: Some(no_source), junction: None }.has_feed_figures());
        let street = StreetPlaceFacts { sources: sources.clone(), routes, ..Default::default() };
        assert!(TransitCopy { street: Some(street), junction: None }.has_feed_figures());
        let routes = vec![PlaceRoute::default(), PlaceRoute { feed: Some("f-a".to_owned()), ..Default::default() }];
        let mixed = StreetPlaceFacts { sources: sources.clone(), routes, ..Default::default() };
        assert!(TransitCopy { street: Some(mixed), junction: None }.has_feed_figures());
        let junction = JunctionPlaceFacts { sources, routes: vec![ArmRoute::default()] };
        assert!(TransitCopy { street: None, junction: Some(junction) }.has_feed_figures());
    }

    #[test]
    fn same_versions_in_another_order_are_not_replaced() {
        let copy = street_copy(vec![feed("f-a", "v1", "2026-10-01"), feed("f-b", "v7", "2026-09-01")]);
        // A version fetched again on another day is the same version.
        let current = street_copy(vec![feed("f-b", "v7", "2026-12-01"), feed("f-a", "v1", "2026-12-02")]);
        assert_eq!(copy.replaced_by(&current), None);
        assert_eq!(TransitCopy::default().replaced_by(&TransitCopy::default()), None);
    }

    #[test]
    fn a_new_version_a_new_feed_and_a_gone_feed_are_each_replaced() {
        let a = feed("f-a", "v1", "2026-10-01");
        let b = feed("f-b", "v7", "2026-09-01");
        let copy = street_copy(vec![a.clone(), b.clone()]);
        let date = |d: &str| Some(d.to_owned());

        let new_version = street_copy(vec![feed("f-a", "v2", "2026-12-01"), b.clone()]);
        assert_eq!(copy.replaced_by(&new_version), Some((date("2026-10-01"), date("2026-12-01"))));
        let new_feed = street_copy(vec![a.clone(), b.clone(), feed("f-c", "v1", "2026-08-01")]);
        assert_eq!(copy.replaced_by(&new_feed), Some((None, date("2026-08-01"))));
        let gone_feed = street_copy(vec![a.clone()]);
        assert_eq!(copy.replaced_by(&gone_feed), Some((date("2026-09-01"), None)));

        let junction = JunctionPlaceFacts { sources: vec![a], ..Default::default() };
        let copy = TransitCopy { street: None, junction: Some(junction) };
        assert_eq!(copy.replaced_by(&TransitCopy::default()), Some((date("2026-10-01"), None)));
    }

    #[test]
    fn a_schedule_older_than_the_copys_replaces_nothing() {
        let copy = street_copy(vec![feed("f-a", "v2", "2026-12-01"), feed("f-b", "v7", "2026-09-01")]);
        let older = street_copy(vec![feed("f-a", "v1", "2026-09-01"), feed("f-b", "v7", "2026-09-01")]);
        assert_eq!(copy.replaced_by(&older), None);
        // though another feed is newer: the update would take the older figures with it
        let mixed = street_copy(vec![feed("f-a", "v1", "2026-09-01"), feed("f-b", "v8", "2026-12-20")]);
        assert_eq!(copy.replaced_by(&mixed), None);
        // another version fetched the same day is not older
        let same_day = street_copy(vec![feed("f-a", "v3", "2026-12-01"), feed("f-b", "v7", "2026-09-01")]);
        assert!(copy.replaced_by(&same_day).is_some());
    }

    #[test]
    fn updating_the_newer_of_two_feeds_gives_that_feeds_dates() {
        let older = feed("f-b", "v7", "2026-09-01");
        let copy = street_copy(vec![older.clone(), feed("f-a", "v1", "2026-10-01")]);
        let current = street_copy(vec![older, feed("f-a", "v2", "2026-12-01")]);
        assert_eq!(copy.replaced_by(&current), Some((Some("2026-10-01".to_owned()), Some("2026-12-01".to_owned()))));

        // With several changed on each side, the oldest of those.
        let copy = street_copy(vec![feed("f-a", "v1", "2026-10-01"), feed("f-b", "v7", "2026-09-01")]);
        let current = street_copy(vec![feed("f-a", "v2", "2026-12-01"), feed("f-b", "v8", "2026-11-01")]);
        assert_eq!(copy.replaced_by(&current), Some((Some("2026-09-01".to_owned()), Some("2026-11-01".to_owned()))));
    }

    /// A design keeps this, so a change of it is a change of the saved format.
    #[test]
    fn a_filled_copy_keeps_its_json() {
        let street = StreetPlaceFacts {
            sources: vec![feed("f-a", "v1", "2026-10-01")],
            routes: vec![PlaceRoute {
                id: "r1".to_owned(),
                reference: "24".to_owned(),
                agency: "Example Transit".to_owned(),
                feed: Some("f-a".to_owned()),
                forward: true,
                backward: true,
                hourly: Some(([1, 2, 3, 4, 5, 6], [7, 8, 9, 10, 11, 12])),
            }],
            stops: vec![PlaceStop { feed: "f-a".to_owned(), forward: true, along_mm: 1500, routes: vec!["r1".to_owned()] }],
        };
        let junction = JunctionPlaceFacts {
            sources: vec![feed("f-b", "v7", "2026-09-01")],
            routes: vec![ArmRoute { from: "w101".to_owned(), reference: "55".to_owned(), feed: "f-b".to_owned(), agency: "Other Transit".to_owned() }],
        };
        let copy = TransitCopy { street: Some(street), junction: Some(junction) };
        let json = r#"{"street":{"sources":[{"feed":"f-a","version":"v1","date":"2026-10-01"}],"routes":[{"id":"r1","reference":"24","agency":"Example Transit","feed":"f-a","forward":true,"backward":true,"hourly":[[1,2,3,4,5,6],[7,8,9,10,11,12]]}],"stops":[{"feed":"f-a","forward":true,"along_mm":1500,"routes":["r1"]}]},"junction":{"sources":[{"feed":"f-b","version":"v7","date":"2026-09-01"}],"routes":[{"from":"w101","reference":"55","feed":"f-b","agency":"Other Transit"}]}}"#;
        assert_eq!(serde_json::to_string(&copy).unwrap(), json);
        assert_eq!(serde_json::from_str::<TransitCopy>(json).unwrap(), copy);
    }

    #[test]
    fn empty_facts_serialise_as_an_empty_object() {
        fn empty<T>()
        where
            T: Default + PartialEq + std::fmt::Debug + Serialize + serde::de::DeserializeOwned,
        {
            assert_eq!(serde_json::to_string(&T::default()).unwrap(), "{}");
            assert_eq!(serde_json::from_str::<T>("{}").unwrap(), T::default());
        }
        empty::<FeedDate>();
        empty::<PlaceRoute>();
        empty::<PlaceStop>();
        empty::<StreetPlaceFacts>();
        empty::<ArmRoute>();
        empty::<JunctionPlaceFacts>();
        empty::<TransitCopy>();
    }
}
