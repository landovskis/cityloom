//! What the design review report is made from, as the map worked it out: the map lends it, and words no report.

use std::rc::Rc;

use crate::city::model::{City, CityView, street_note};
use crate::city::projection::Projection;
use crate::map::model::network;
use crate::restriction::model::{Conflict, Restriction, Rule, conflicts, speed_unknown};
use cityloom_map_plugin::network::NetworkReport;
use cityloom_transitmodel::routes::RouteRead;
use cityloom_util_text_model::said::Said;
use cityloom_util_text_model::units::Units;

/// A street inside an area, and what it has that the area's rule does not allow.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaStreet {
    /// The area's id.
    pub area: String,
    pub uid: u32,
    pub href: String,
    /// The street and where it runs, as the notes name it.
    pub name: Said,
    pub rule: Rule,
    pub conflicts: Vec<Conflict>,
    /// A speed limit the street has no speed to check by.
    pub speed_unknown: bool,
}

/// The city as the map holds it, with what it has worked out about it.
pub struct ReportInput<'a> {
    pub city: &'a City,
    pub view: Rc<CityView>,
    pub network: Rc<NetworkReport>,
    /// Each declared area with the streets inside it.
    pub areas: Vec<(Restriction, Vec<AreaStreet>)>,
    pub region: usize,
    pub units: Units,
}

/// The streets of `view` inside `rule`'s outline, with what each has that the rule does not allow. `link` gives the
/// address of a street's page.
pub fn area_streets(city: &City, view: &CityView, projection: &Projection, rule: &Restriction, region: usize, link: &dyn Fn(u32) -> String) -> Vec<AreaStreet> {
    let mut found = Vec::new();
    for e in view.edges.iter().filter(|e| rule.holds(&e.shape_mm, projection)) {
        let Some(street) = city.street_editor(e.uid, region).map(|e| e.snapshot()) else { continue };
        found.push(AreaStreet {
            area: rule.id.clone(),
            uid: e.uid,
            href: link(e.uid),
            name: street_note(e.called.clone(), e.ends.clone()),
            rule: rule.rule,
            conflicts: conflicts(rule.rule, &street),
            speed_unknown: speed_unknown(rule.rule, &street),
        });
    }
    found
}

/// What a report takes from a city: the network checks and each declared area with the streets inside it (none
/// where there is no projection to place the outline by).
pub fn gather(
    city: &City,
    view: &CityView,
    projection: Option<&Projection>,
    rules: &[Restriction],
    region: usize,
    routes: &[RouteRead],
    link: &dyn Fn(u32) -> String,
) -> (NetworkReport, Vec<(Restriction, Vec<AreaStreet>)>) {
    let network = network::check(&city.network_read(region), routes);
    let areas = rules.iter().map(|r| (r.clone(), projection.map(|p| area_streets(city, view, p, r, region, link)).unwrap_or_default())).collect();
    (network, areas)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::map::model::network::check;
    use crate::restriction::fixtures::{bent_midpoint, bent_store, square};
    use cityloom_util_ports_model::ports::MemoryStorage;

    fn car_free(id: &str, ring: Vec<[f64; 2]>) -> Restriction {
        Restriction { id: id.to_string(), name: String::new(), rule: Rule::CarFree, ring }
    }

    #[test]
    fn gather_finds_what_the_map_lends() {
        let store = bent_store(Rc::new(MemoryStorage::default()));
        let (projection, [lon, lat]) = bent_midpoint(&store);
        let city = store.open();
        let view = city.view(0);
        let rules = [car_free("r1", square([lon, lat], 0.001)), car_free("r2", square([lon + 1.0, lat], 0.001))];
        let link = |uid: u32| format!("street-{uid}");

        let (network, areas) = gather(&city, &view, Some(&projection), &rules, 0, &[], &link);

        assert_eq!(network, check(&city.network_read(0), &[]));
        assert_eq!(areas.len(), 2);
        assert_eq!(areas[0].0, rules[0]);
        assert_eq!(areas[0].1.len(), 1);
        let found = &areas[0].1[0];
        assert_eq!((found.area.as_str(), found.uid, found.href.as_str()), ("r1", view.edges[0].uid, "street-1"));
        assert!(!found.conflicts.is_empty());
        assert_eq!(areas[1].0, rules[1]);
        assert_eq!(areas[1].1, []);
    }

    #[test]
    fn gather_without_a_projection_or_rules() {
        let store = bent_store(Rc::new(MemoryStorage::default()));
        let (projection, at) = bent_midpoint(&store);
        let city = store.open();
        let view = city.view(0);
        let link = |uid: u32| format!("street-{uid}");
        let rules = [car_free("r1", square(at, 0.001))];

        let (_, areas) = gather(&city, &view, None, &rules, 0, &[], &link);
        assert_eq!(areas.len(), 1);
        assert_eq!(areas[0].1, []);

        let (_, areas) = gather(&city, &view, Some(&projection), &[], 0, &[], &link);
        assert!(areas.is_empty());
    }
}
