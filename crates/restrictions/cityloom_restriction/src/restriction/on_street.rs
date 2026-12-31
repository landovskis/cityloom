//! The areas a street lies in, as the street page's checks: the restriction slice's side of the street slice's
//! `StreetAreas` port. `lib.rs`, the composition root, gives it to the street's view-models.

use crate::city::projection;
use crate::city::store::CityStore;
use crate::restriction::model::{Finding, Restriction};
use crate::restriction::store::RestrictionStore;
use crate::street::model::Street;
use crate::street::{AreaCheck, StreetAreas};
use cityloom_util_ports_model::ports::Ports;

/// The areas whose outline holds one street.
pub struct HeldAreas(Vec<Restriction>);

impl HeldAreas {
    /// The areas whose outline holds the midpoint of street `edge` of `store`'s city, read once when its page opens:
    /// none for a city that has no such street or does not say where it lies.
    pub fn holding(ports: &Ports, store: &CityStore, edge: u32) -> HeldAreas {
        let city = store.open();
        let (Some(shape), Some(projection)) = (city.street_shape(edge), projection::for_store(store, city.origin_m())) else {
            return HeldAreas(Vec::new());
        };
        HeldAreas(RestrictionStore::new(ports.storage.clone()).all().into_iter().filter(|r| r.holds(&shape, &projection)).collect())
    }
}

impl StreetAreas for HeldAreas {
    fn checks(&self, street: &Street) -> Vec<AreaCheck> {
        let row = |area| {
            let finding = Finding::of(area, street);
            AreaCheck { label: finding.label(), detail: finding.detail(), ok: finding.ok() }
        };
        self.0.iter().map(row).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::restriction::fixtures::{bent_midpoint, bent_store, square};
    use crate::restriction::model::Rule;
    use cityloom_util_ports_model::ports::test_ports;

    #[test]
    fn an_area_holding_the_street_is_checked_with_the_finding_s_words_and_one_elsewhere_is_not() {
        let (ports, _, storage) = test_ports();
        let store = bent_store(storage.clone());
        let (_, mid) = bent_midpoint(&store);
        let areas = RestrictionStore::new(storage.clone());
        areas.add("Car zone", Rule::CarFree, square(mid, 0.0005)).unwrap();
        areas.add("Elsewhere", Rule::CarFree, square([mid[0] + 0.05, mid[1]], 0.0005)).unwrap();
        let street = store.open().street_editor(1, 0).unwrap().snapshot();
        let checks = HeldAreas::holding(&ports, &store, 1).checks(&street);
        let finding = Finding::of(&areas.all()[0], &street);
        assert_eq!(checks, [AreaCheck { label: finding.label(), detail: finding.detail(), ok: false }]);
    }
}
