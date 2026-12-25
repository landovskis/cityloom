//! Which ways of OpenStreetMap are streets.

use abstutil::Tags;

/// Whether a way is taken into the graph: something people travel along, whether by car, on foot, by bike or by tram.
/// A sidewalk or a crossing mapped as a way of its own is part of the street beside it.
pub fn is_street(tags: &Tags) -> bool {
    if tags.is("area", "yes") {
        return false;
    }
    if tags.is("railway", "light_rail") {
        return true;
    }
    // of a street being built, what it will be
    let key = if tags.is("highway", "construction") { "construction" } else { "highway" };
    match tags.get(key).map(String::as_str) {
        Some("footway") => !tags.is("highway", "footway") || !["sidewalk", "crossing"].iter().any(|part| tags.is("footway", part)),
        Some("service") => !tags.is("golf", "cartpath"),
        Some(highway) => TRAVELLED.contains(&highway),
        None => false,
    }
}

/// The values of `highway` that are streets, but for `footway` and `service`, some of which are not.
const TRAVELLED: [&str; 19] = [
    "busway",
    "cycleway",
    "living_street",
    "motorway",
    "motorway_link",
    "path",
    "pedestrian",
    "primary",
    "primary_link",
    "residential",
    "secondary",
    "secondary_link",
    "steps",
    "tertiary",
    "tertiary_link",
    "track",
    "trunk",
    "trunk_link",
    "unclassified",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn street(pairs: &[(&str, &str)]) -> bool {
        is_street(&Tags::new(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()))
    }

    #[test]
    fn a_street_is_a_highway_people_travel() {
        for highway in ["residential", "motorway_link", "cycleway", "footway", "path", "steps", "track", "service", "busway", "pedestrian"] {
            assert!(street(&[("highway", highway)]), "{highway}");
        }
        assert!(street(&[("highway", "construction"), ("construction", "primary")]));
        assert!(street(&[("railway", "light_rail")]));
        for no in [
            &[("highway", "proposed")][..],
            &[("highway", "construction")],
            &[("highway", "residential"), ("area", "yes")],
            &[("railway", "light_rail"), ("area", "yes")],
            &[("highway", "footway"), ("footway", "sidewalk")],
            &[("highway", "footway"), ("footway", "crossing")],
            &[("highway", "service"), ("golf", "cartpath")],
            &[("railway", "rail")],
            &[("building", "yes")],
        ] {
            assert!(!street(no), "{no:?}");
        }
        assert!(street(&[("highway", "path"), ("golf", "cartpath")]), "only a service road is left out as a golf path");
    }
}
