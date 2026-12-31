//! A place in the city that a page edits, and how what it makes is written back.

use crate::city::store::CityStore;
use crate::junction::JunctionHome;
use crate::junction::model::{Junction, State};
use crate::street::StreetHome;
use crate::street::model::Street;
use crate::sync::model::{Id, Kind};
use cityloom_streetsmodel::SourceWay;
use cityloom_util_design_model::claims::Choice;
use cityloom_util_design_model::scenario_terms::{Action, Kept, Say, ScenarioFailure, ScenarioStore};
use cityloom_util_ports_model::project_id::wire_key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Junction(u32),
    Street(u32),
}

/// The page edits a junction or a street of the city kept in `store`.
#[derive(Clone)]
pub struct CityBinding {
    pub store: CityStore,
    place: Place,
}

impl CityBinding {
    /// The binding of the street `edge` of the city kept in `store`.
    pub fn street(store: CityStore, edge: u32) -> CityBinding {
        CityBinding { store, place: Place::Street(edge) }
    }

    /// The binding of the junction `node` of the city kept in `store`.
    pub fn junction(store: CityStore, node: u32) -> CityBinding {
        CityBinding { store, place: Place::Junction(node) }
    }

    /// Writes a junction as it now is back to the city. Says whether it was kept.
    pub fn keep_junction(&self, state: State) -> bool {
        let Place::Junction(node) = self.place else { return false };
        self.store.write_junction(node, state)
    }

    /// Writes a street as it now is back to the city. Says whether it was kept.
    pub fn keep_street(&self, street: Street) -> bool {
        let Place::Street(edge) = self.place else { return false };
        self.store.write_street(edge, street)
    }

    /// The street editor on this page's street with scenario `scenario`'s design (`None`: the baseline), as the city
    /// keeps it now. None where this page's place is no street or has no such scenario.
    pub fn street_editor(&self, scenario: Option<u32>) -> Option<crate::street::model::Editor> {
        let Place::Street(edge) = self.place else { return None };
        self.store.open().street_editor_in(edge, self.store.region(), scenario)
    }

    /// The OSM ways the kept network holds, with their tags, which the street page shows a piece's source from.
    pub fn source_ways(&self) -> Vec<SourceWay> {
        self.store.source_ways()
    }

    /// The street editor on this page's street as it was imported: the Before its claims are made against. None where
    /// this page's place is no street.
    pub fn street_editor_today(&self) -> Option<crate::street::model::Editor> {
        let Place::Street(edge) = self.place else { return None };
        self.store.open().street_editor_today(edge, self.store.region())
    }

    /// The same for the junction.
    pub fn junction_editor(&self, scenario: Option<u32>) -> Option<Junction> {
        let Place::Junction(node) = self.place else { return None };
        self.store.open().junction_editor_in(node, self.store.region(), scenario)
    }

    /// The junction editor on this page's junction as it was imported: the Before its claims are made against. None
    /// where this page's place is no junction, or one that cannot be drawn.
    pub fn junction_editor_today(&self) -> Option<Junction> {
        let Place::Junction(node) = self.place else { return None };
        self.store.open().junction_editor_today(node, self.store.region())
    }

    /// A street written over whatever the city keeps, as another tab or device would. The page itself writes over the
    /// design it opened (`StreetHome::keep_street_over`).
    ///
    /// Writes a street as it now is back to the city, as scenario `scenario`'s design (`None`: the baseline, as
    /// `keep_street`). Why it was not kept: `Refused(Missing)` where the scenario is gone (deleted elsewhere), which is
    /// no fault of the storage; `NotKept` otherwise.
    #[cfg(any(test, feature = "testing"))]
    pub fn keep_street_in(&self, street: Street, scenario: Option<u32>) -> Result<(), ScenarioFailure> {
        let Place::Street(edge) = self.place else { return Err(ScenarioFailure::NotKept) };
        match scenario {
            None => self.store.write_street(edge, street).then_some(()).ok_or(ScenarioFailure::NotKept),
            Some(id) => self.store.write_street_scenario(edge, id, street),
        }
    }

    /// The same for a junction.
    #[cfg(any(test, feature = "testing"))]
    pub fn keep_junction_in(&self, state: State, scenario: Option<u32>) -> Result<(), ScenarioFailure> {
        let Place::Junction(node) = self.place else { return Err(ScenarioFailure::NotKept) };
        match scenario {
            None => self.store.write_junction(node, state).then_some(()).ok_or(ScenarioFailure::NotKept),
            Some(id) => self.store.write_junction_scenario(node, id, state),
        }
    }

    /// The claims chosen for this page's place, for its baseline (`scenario` None) or one of its scenarios, as the
    /// city keeps them now; none where none were chosen.
    pub fn claims(&self, scenario: Option<u32>) -> Option<Choice> {
        let city = self.store.open();
        match self.place {
            Place::Street(edge) => city.street_claims(edge, scenario),
            Place::Junction(node) => city.junction_claims(node, scenario),
        }
    }

    /// Keeps `claims` as those chosen for this page's place's baseline or one of its scenarios. Says whether they were
    /// kept: not for a place the person has not edited, a scenario that is gone, or a storage failure.
    pub fn keep_claims(&self, scenario: Option<u32>, claims: Option<Choice>) -> bool {
        match self.place {
            Place::Street(edge) => self.store.write_street_claims(edge, scenario, claims),
            Place::Junction(node) => self.store.write_junction_claims(node, scenario, claims),
        }
    }

    /// The sync's name for this page's place: its kind and wire key (the project's prefix added, as `mark` adds it).
    /// None where the place has no key of its own.
    pub fn record(&self) -> Option<Id> {
        let city = self.store.open();
        let (kind, key) = match self.place {
            Place::Street(edge) => (Kind::Street, city.street_key(edge)?),
            Place::Junction(node) => (Kind::Junction, city.junction_key(node)?),
        };
        let key = self.store.project().map_or_else(|| key.clone(), |project| wire_key(&project, &key));
        Some(Id { kind, key })
    }
}

impl ScenarioStore for CityBinding {
    fn scenarios(&self) -> Vec<(u32, String)> {
        let city = self.store.open();
        match self.place {
            Place::Street(edge) => city.street_scenarios(edge).map(|s| s.iter().map(|s| (s.id, s.name.clone())).collect()),
            Place::Junction(node) => city.junction_scenarios(node).map(|s| s.iter().map(|s| (s.id, s.name.clone())).collect()),
        }
        .unwrap_or_default()
    }

    fn act(&self, action: Action) -> Result<Option<u32>, ScenarioFailure> {
        match self.place {
            Place::Street(edge) => self.store.change_street_scenarios(edge, |s, baseline| s.act(action, baseline)),
            Place::Junction(node) => self.store.change_junction_scenarios(node, |s, baseline| s.act(action, baseline)),
        }
    }
}

impl StreetHome for CityBinding {
    fn edge(&self) -> Option<u32> {
        match self.place {
            Place::Street(edge) => Some(edge),
            Place::Junction(_) => None,
        }
    }

    fn street_editor(&self, scenario: Option<u32>) -> Option<crate::street::model::Editor> {
        CityBinding::street_editor(self, scenario)
    }

    fn street_editor_today(&self) -> Option<crate::street::model::Editor> {
        CityBinding::street_editor_today(self)
    }

    fn keep_street(&self, street: Street) -> bool {
        CityBinding::keep_street(self, street)
    }

    fn keep_street_over(&self, base: &Street, street: Street, scenario: Option<u32>, say: Say) -> Result<Kept, ScenarioFailure> {
        let Place::Street(edge) = self.place else { return Err(ScenarioFailure::NotKept) };
        self.store.write_street_over(edge, scenario, base, street, say)
    }

    fn claims(&self, scenario: Option<u32>) -> Option<Choice> {
        CityBinding::claims(self, scenario)
    }

    fn keep_claims(&self, scenario: Option<u32>, claims: Option<Choice>) -> bool {
        CityBinding::keep_claims(self, scenario, claims)
    }

    fn source_ways(&self) -> Vec<SourceWay> {
        CityBinding::source_ways(self)
    }

    fn record(&self) -> Option<Id> {
        CityBinding::record(self)
    }
}

impl JunctionHome for CityBinding {
    fn node(&self) -> Option<u32> {
        match self.place {
            Place::Junction(node) => Some(node),
            Place::Street(_) => None,
        }
    }

    fn street_keys(&self, edges: &[u32]) -> std::collections::BTreeMap<u32, String> {
        let city = self.store.open();
        edges.iter().filter_map(|&edge| Some((edge, city.street_key(edge)?))).collect()
    }

    fn junction_editor(&self, scenario: Option<u32>) -> Option<Junction> {
        CityBinding::junction_editor(self, scenario)
    }

    fn junction_editor_today(&self) -> Option<Junction> {
        CityBinding::junction_editor_today(self)
    }

    fn keep_junction(&self, state: State) -> bool {
        CityBinding::keep_junction(self, state)
    }

    fn keep_junction_over(&self, base: &State, state: State, scenario: Option<u32>, say: Say) -> Result<Kept, ScenarioFailure> {
        let Place::Junction(node) = self.place else { return Err(ScenarioFailure::NotKept) };
        self.store.write_junction_over(node, scenario, base, state, say)
    }

    fn claims(&self, scenario: Option<u32>) -> Option<Choice> {
        CityBinding::claims(self, scenario)
    }

    fn keep_claims(&self, scenario: Option<u32>, claims: Option<Choice>) -> bool {
        CityBinding::keep_claims(self, scenario, claims)
    }

    fn record(&self) -> Option<Id> {
        CityBinding::record(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_util_ports_model::ports::test_ports;

    fn binding(place: impl Fn(&crate::city::model::CityView) -> Place) -> CityBinding {
        let (ports, ..) = test_ports();
        let store = CityStore::sample(ports.storage);
        let place = place(&store.open().view(0));
        CityBinding { store, place }
    }

    #[test]
    fn a_binding_names_its_place_by_the_key_the_sync_carries() {
        let b = binding(|v| Place::Street(v.edges[0].uid));
        let Place::Street(edge) = b.place else { unreachable!() };
        assert_eq!(b.record(), Some(Id { kind: Kind::Street, key: b.store.open().street_record(edge).unwrap().0 }));
        let b = binding(|v| Place::Junction(v.nodes.iter().find(|n| n.junction).unwrap().uid));
        assert!(matches!(b.record(), Some(Id { kind: Kind::Junction, .. })));
        let (ports, ..) = test_ports();
        let keyless = CityStore::sample_without_osm_ids(ports.storage);
        let place = Place::Street(keyless.open().view(0).edges[0].uid);
        assert_eq!(CityBinding { store: keyless, place }.record(), None, "a place with no key of its own is not synced");
    }

    #[test]
    fn a_binding_reads_and_keeps_the_claims_of_its_street_or_junction() {
        use cityloom_util_design_model::claims::{Choice, Chosen, ClaimKey, ClaimKind};
        let choice = |kind| Choice { chosen: vec![Chosen { key: ClaimKey::of(kind), note: String::new() }], transit: None };
        let street = binding(|v| Place::Street(v.edges[0].uid));
        assert!(!street.keep_claims(None, Some(choice(ClaimKind::Walking))), "an unedited street offers no claim to keep");
        let mut s = street.street_editor(None).unwrap().snapshot();
        s.segments[0].width_mm -= 100;
        s.segments[1].width_mm += 100;
        assert!(street.keep_street(s));
        assert!(street.keep_claims(None, Some(choice(ClaimKind::Walking))));
        assert_eq!(street.claims(None), Some(choice(ClaimKind::Walking)));
        let junction = binding(|v| Place::Junction(v.nodes.iter().find(|n| n.junction).unwrap().uid));
        let mut j = junction.junction_editor(None).unwrap();
        assert!(j.set_corner(j.current().arms[0].uid, 7_000));
        assert!(junction.keep_junction(j.snapshot()));
        assert!(junction.keep_claims(None, Some(choice(ClaimKind::Corners))));
        assert_eq!(junction.claims(None), Some(choice(ClaimKind::Corners)));
        assert_eq!(junction.claims(Some(1)), None, "no such scenario");
    }

    #[test]
    fn in_another_project_than_the_first_a_binding_names_its_place_by_its_wire_key() {
        let (ports, _, root) = test_ports();
        let storage: std::rc::Rc<dyn cityloom_util_ports_model::ports::Storage> =
            std::rc::Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(root.clone(), "p1"));
        let store = CityStore::sample(storage);
        let edge = store.open().view(0).edges[0].uid;
        let bare = store.open().street_record(edge).unwrap().0;
        let b = CityBinding::street(store, edge);
        assert_eq!(b.record(), Some(Id { kind: Kind::Street, key: format!("p1:{bare}") }));
        let first = CityBinding::street(CityStore::sample(cityloom_util_ports_model::scoped::in_project(ports, "first").storage), edge);
        assert_eq!(first.record(), Some(Id { kind: Kind::Street, key: bare }), "the first project's keys are bare");
    }

    #[test]
    fn a_street_is_written_back_and_found_by_the_next_page() {
        let b = binding(|v| Place::Street(v.edges[0].uid));
        let Place::Street(edge) = b.place else { unreachable!() };
        let mut e = b.store.open().street_editor(edge, 0).unwrap();
        let u = e.view().segments[0].uid;
        e.nudge_width(u, -100);
        assert!(b.keep_street(e.snapshot()));
        assert_eq!(b.store.open().view(0).edited, 1);
        assert!(!b.keep_junction(crate::junction::model::Junction::new(0).snapshot()), "not a junction");
    }

    #[test]
    fn a_junction_is_written_back_and_a_street_is_not_taken_for_one() {
        let b = binding(|v| Place::Junction(v.nodes.iter().find(|n| n.junction).unwrap().uid));
        let Place::Junction(node) = b.place else { unreachable!() };
        let mut j = b.store.open().junction_editor(node, 0).unwrap();
        let uid = j.current().arms[0].uid;
        assert!(j.set_corner(uid, 7_000));
        assert!(b.keep_junction(j.snapshot()));
        assert_eq!(b.store.open().view(0).edited, 1);
        let mut e = crate::street::model::Editor::new(0);
        let u = e.view().segments[0].uid;
        e.nudge_width(u, 100);
        assert!(!b.keep_street(e.snapshot()));
    }

    #[test]
    fn a_scenario_is_made_edited_and_listed_through_the_binding_and_the_baseline_stays_as_it_was() {
        for street in [true, false] {
            let b = if street {
                binding(|v| Place::Street(v.edges[0].uid))
            } else {
                binding(|v| Place::Junction(v.nodes.iter().find(|n| n.junction).unwrap().uid))
            };
            assert_eq!(b.scenarios(), Vec::<(u32, String)>::new());
            let a = b.act(Action::Create("Wider bike lane".into())).unwrap().unwrap();
            let p = b.act(Action::Create("Parking kept".into())).unwrap().unwrap();
            assert_eq!(b.scenarios(), [(a, "Wider bike lane".to_string()), (p, "Parking kept".to_string())]);
            assert_eq!(
                b.act(Action::Create("parking KEPT".into())),
                Err(ScenarioFailure::Refused(cityloom_util_design_model::scenario_terms::Refusal::NameTaken))
            );
            if street {
                let mut e = b.street_editor(Some(a)).unwrap();
                let u = e.view().segments[0].uid;
                e.nudge_width(u, -100);
                assert_eq!(b.keep_street_in(e.snapshot(), Some(a)), Ok(()));
                assert_eq!(b.street_editor(Some(a)).unwrap().snapshot(), e.snapshot());
                assert_ne!(b.street_editor(None).unwrap().snapshot(), e.snapshot(), "the baseline is as it was");
                assert!(b.junction_editor(None).is_none() && b.keep_junction_in(crate::junction::model::Junction::new(0).snapshot(), Some(a)).is_err());
            } else {
                let mut j = b.junction_editor(Some(a)).unwrap();
                assert!(j.set_corner(j.current().arms[0].uid, 7_000));
                assert_eq!(b.keep_junction_in(j.snapshot(), Some(a)), Ok(()));
                assert!(b.junction_editor(Some(a)).unwrap().drawn_as(&j));
                assert!(!b.junction_editor(None).unwrap().drawn_as(&j), "the baseline is as it was");
                assert!(b.street_editor(None).is_none());
            }
            assert_eq!(b.store.open().view(0).edited, 0, "the map reads the baselines");
        }
    }

    #[test]
    fn a_junction_with_a_street_that_has_no_key_is_not_kept() {
        let (ports, ..) = test_ports();
        let store = CityStore::sample_without_osm_ids(ports.storage);
        let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
        let mut j = store.open().junction_editor(node, 0).unwrap();
        let uid = j.current().arms[0].uid;
        assert!(j.set_corner(uid, 7_000));
        let b = CityBinding::junction(store, node);
        assert!(!b.keep_junction(j.snapshot()));
    }
}
