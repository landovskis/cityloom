//! `regions/cma-2021.geojson`: Statistics Canada's census metropolitan areas, which `just places metro-areas` clips to.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::Value;

fn features() -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../regions/cma-2021.geojson");
    let file: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    file["features"].as_array().unwrap().clone()
}

fn property<'a>(feature: &'a Value, name: &str) -> &'a str {
    feature["properties"][name].as_str().unwrap()
}

/// The rings of a `Polygon` or a `MultiPolygon`, outer and inner alike: by the even-odd rule a hole counts itself.
fn rings(feature: &Value) -> Vec<&Vec<Value>> {
    let coordinates = feature["geometry"]["coordinates"].as_array().unwrap();
    let polygons: Vec<&Vec<Value>> = match feature["geometry"]["type"].as_str().unwrap() {
        "Polygon" => vec![coordinates],
        "MultiPolygon" => coordinates.iter().map(|polygon| polygon.as_array().unwrap()).collect(),
        other => panic!("a {other}"),
    };
    polygons.into_iter().flat_map(|polygon| polygon.iter().map(|ring| ring.as_array().unwrap())).collect()
}

fn holds(feature: &Value, lat: f64, lon: f64) -> bool {
    let mut inside = false;
    for ring in rings(feature) {
        let points: Vec<(f64, f64)> = ring.iter().map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap())).collect();
        for pair in points.windows(2) {
            let ((x1, y1), (x2, y2)) = (pair[0], pair[1]);
            if (y1 > lat) != (y2 > lat) && lon < x1 + (lat - y1) / (y2 - y1) * (x2 - x1) {
                inside = !inside;
            }
        }
    }
    inside
}

/// The id and the province of the area that holds the point.
fn cma_at(features: &[Value], lat: f64, lon: f64) -> Option<(&str, &str)> {
    features.iter().find(|f| holds(f, lat, lon)).map(|f| (property(f, "cmauid"), property(f, "pruid")))
}

#[test]
fn the_file_holds_the_41_metro_areas_of_2021() {
    let features = features();
    assert_eq!(features.len(), 42, "Ottawa-Gatineau has a part in each of its provinces");
    let areas: BTreeSet<&str> = features.iter().map(|f| property(f, "cmauid")).collect();
    assert_eq!(areas.len(), 41);
    let provinces: BTreeSet<&str> = features.iter().map(|f| property(f, "pruid")).collect();
    assert_eq!(provinces.into_iter().collect::<Vec<_>>(), ["10", "12", "13", "24", "35", "46", "47", "48", "59"]);
    assert!(features.iter().all(|f| !property(f, "name").is_empty()));
}

#[test]
fn a_point_is_in_the_metro_area_and_the_province_it_lies_in() {
    let features = features();
    assert_eq!(cma_at(&features, 45.5032, -73.5698), Some(("462", "24")), "Montréal");
    assert_eq!(cma_at(&features, 45.4215, -75.6972).map(|a| a.1), Some("35"), "Ottawa");
    assert_eq!(cma_at(&features, 45.4287, -75.7130).map(|a| a.1), Some("24"), "Gatineau");
    assert_eq!(cma_at(&features, 44.6488, -63.5724).map(|a| a.0), Some("205"), "Halifax waterfront");
    assert_eq!(cma_at(&features, 48.4218, -123.3677).map(|a| a.0), Some("935"), "Victoria harbour");
    assert_eq!(cma_at(&features, 48.4502, -68.5300), None, "Rimouski");
}
