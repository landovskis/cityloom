mod support;

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use cityloom_editor::place::Bounds;
use citymodel_builder::importer::import_whole;
use citymodel_builder::metro_index::Grid;
use citymodel_builder::places::{self, HALF_M, Place, Places, Position};
use citymodel_builder::progress::StepError;
use citymodel_builder::region;
use osm_reader::Element;
use serde_json::Value;
use support::{TESTVILLE, calls, fake_tool, quiet_progress, write_city};

const DATE: &str = "2026-04-23";

fn document(body: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<osm version=\"0.6\">\n{body}</osm>\n")
}

fn tags(tags: &[(&str, &str)]) -> String {
    tags.iter().map(|(k, v)| format!("<tag k=\"{k}\" v=\"{v}\"/>")).collect()
}

fn node(id: i64, lat: f64, lon: f64, with: &[(&str, &str)]) -> String {
    format!("<node id=\"{id}\" version=\"2\" lat=\"{lat}\" lon=\"{lon}\">{}</node>\n", tags(with))
}

fn way(id: i64, nodes: &[i64], with: &[(&str, &str)]) -> String {
    let refs: String = nodes.iter().map(|n| format!("<nd ref=\"{n}\"/>")).collect();
    format!("<way id=\"{id}\" version=\"3\">{refs}{}</way>\n", tags(with))
}

fn place(id: i64, name: &str, kind: &str, lat: f64, lon: f64) -> String {
    node(id, lat, lon, &[("name", name), ("place", kind)])
}

/// A short way at a position: two nodes and the way `id` between them.
fn short_way(id: i64, lat: f64, lon: f64, with: &[(&str, &str)]) -> String {
    node(id * 10, lat, lon, &[]) + &node(id * 10 + 1, lat + 0.001, lon, &[]) + &way(id, &[id * 10, id * 10 + 1], with)
}

/// A short named street at a position.
fn street(id: i64, lat: f64, lon: f64) -> String {
    short_way(id, lat, lon, &[("highway", "residential"), ("name", "Rue A")])
}

fn make(dir: &Path, roads: &str, settlements: &str, grids: &[(String, Grid)]) -> Places {
    let listed = places::make_part(document(roads).as_bytes(), document(settlements).as_bytes(), "QC", grids, &dir.join("cuts")).unwrap();
    places::write_list(listed, DATE, dir).unwrap()
}

/// The files of `dir/cuts`, sorted.
fn cuts(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir.join("cuts")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

fn cut(dir: &Path, name: &str) -> Vec<u8> {
    let mut xml = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(dir.join("cuts").join(name)).unwrap()).read_to_end(&mut xml).unwrap();
    xml
}

type Tags = BTreeMap<String, String>;

/// An OSM file's nodes (id, version, tags) and ways (id, version, node ids, tags), in the file's order.
fn elements(osm: &[u8]) -> (Vec<(i64, Option<i32>, Tags)>, Vec<(i64, Option<i32>, Vec<i64>, Tags)>) {
    let (mut nodes, mut ways) = (Vec::new(), Vec::new());
    osm_reader::parse(osm, |element| match element {
        Element::Node { id, version, tags, .. } => nodes.push((id.0, version, tags.into_iter().collect())),
        Element::Way { id, version, node_ids, tags } => ways.push((id.0, version, node_ids.iter().map(|n| n.0).collect(), tags.into_iter().collect())),
        _ => {}
    })
    .unwrap();
    (nodes, ways)
}

#[test]
fn a_cut_holds_whole_ways_that_reach_the_box() {
    let dir = tempfile::tempdir().unwrap();
    // node 1 is in the box, node 2 five kilometres north of it, and way 11 lies wholly outside
    let roads = node(1, 48.45, -68.52, &[("highway", "crossing")])
        + &node(2, 48.50, -68.52, &[])
        + &node(3, 48.50, -68.50, &[])
        + &node(4, 48.51, -68.50, &[])
        + &node(5, 48.4501, -68.5201, &[])
        + &way(12, &[5, 1], &[("highway", "service")])
        + &way(10, &[1, 2], &[("highway", "residential"), ("name", "Rue A")])
        + &way(11, &[3, 4], &[("highway", "residential")]);
    let settlements = place(100, "Ville", "town", 48.45, -68.52);
    make(dir.path(), &roads, &settlements, &[]);

    assert_eq!(cuts(dir.path()), ["48.4500,-68.5200.osm.gz"]);
    let (nodes, ways) = elements(&cut(dir.path(), "48.4500,-68.5200.osm.gz"));
    let text = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Tags>();
    assert_eq!(nodes, [(1, Some(2), text(&[("highway", "crossing")])), (2, Some(2), text(&[])), (5, Some(2), text(&[]))]);
    assert_eq!(
        ways,
        [(10, Some(3), vec![1, 2], text(&[("highway", "residential"), ("name", "Rue A")])), (12, Some(3), vec![5, 1], text(&[("highway", "service")])),]
    );

    let again = tempfile::tempdir().unwrap();
    make(again.path(), &roads, &settlements, &[]);
    assert_eq!(
        fs::read(again.path().join("cuts/48.4500,-68.5200.osm.gz")).unwrap(),
        fs::read(dir.path().join("cuts/48.4500,-68.5200.osm.gz")).unwrap(),
        "equal input gives equal bytes"
    );
}

#[test]
fn a_cut_keeps_the_stop_signs() {
    let dir = tempfile::tempdir().unwrap();
    let sign: &[(&str, &str)] = &[("direction", "forward"), ("highway", "stop"), ("stop", "minor")];
    let roads = node(1, 48.45, -68.52, &[])
        + &node(2, 48.4501, -68.52, sign)
        + &node(3, 48.4502, -68.52, &[])
        + &way(10, &[1, 2, 3], &[("highway", "residential"), ("name", "Rue A")]);
    make(dir.path(), &roads, &place(100, "Ville", "town", 48.45, -68.52), &[]);
    let (nodes, _) = elements(&cut(dir.path(), "48.4500,-68.5200.osm.gz"));
    let kept = nodes.iter().find(|n| n.0 == 2).expect("the sign's node");
    assert_eq!(kept.2, sign.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Tags>());
}

/// Equal, numbers within 1e-9.
fn assert_close(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => assert!((x.as_f64().unwrap() - y.as_f64().unwrap()).abs() <= 1e-9, "{at}: {x} and {y}"),
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}");
            x.iter().zip(y).enumerate().for_each(|(i, (x, y))| assert_close(x, y, &format!("{at}[{i}]")));
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.keys().collect::<Vec<_>>(), y.keys().collect::<Vec<_>>(), "{at}");
            x.iter().for_each(|(key, value)| assert_close(value, &y[key], &format!("{at}.{key}")));
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}

#[test]
fn a_cut_imports_to_the_network_its_source_does() {
    let dir = tempfile::tempdir().unwrap();
    let source = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/importer/data/plateau.osm")).unwrap();
    let settlements = place(1, "Plateau", "suburb", 45.5258, -73.5982);
    let listed = places::make_part(&source, document(&settlements).as_bytes(), "QC", &[], &dir.path().join("cuts")).unwrap();
    places::write_list(listed, DATE, dir.path()).unwrap();

    let (expected, _) = import_whole(&source).unwrap();
    let (got, _) = import_whole(&cut(dir.path(), "45.5258,-73.5982.osm.gz")).unwrap();
    assert!(expected.roads.len() > 50);
    assert_close(&serde_json::to_value(&expected.roads).unwrap(), &serde_json::to_value(&got.roads).unwrap(), "roads");
    assert_close(&serde_json::to_value(&expected.junctions).unwrap(), &serde_json::to_value(&got.junctions).unwrap(), "junctions");
}

#[test]
fn text_is_escaped() {
    let dir = tempfile::tempdir().unwrap();
    let roads = node(1, 48.45, -68.52, &[])
        + &node(2, 48.451, -68.52, &[])
        + &way(10, &[1, 2], &[("highway", "residential"), ("name", "Rue &quot;A&quot; &amp; &lt;B&gt;&#10;C&#9;D")]);
    let got = make(dir.path(), &roads, &place(100, "L'Anse &amp; &quot;B&quot;", "village", 48.45, -68.52), &[]);
    assert_eq!(got.places[0].name, "L'Anse & \"B\"");
    let (_, ways) = elements(&cut(dir.path(), "48.4500,-68.5200.osm.gz"));
    assert_eq!(ways[0].3["name"], "Rue \"A\" & <B>\nC\tD");
}

/// The listed places as (name, near).
fn near(places: &Places) -> Vec<(&str, Option<&str>)> {
    places.places.iter().map(|p| (p.name.as_str(), p.near.as_deref())).collect()
}

#[test]
fn the_list_names_the_nearest_larger_town() {
    let dir = tempfile::tempdir().unwrap();
    // west to east: a city, a hamlet nearest the western town, that town, a village, and a second town
    let spots = [("Cité", "city", -68.60), ("Hameau", "hamlet", -68.51), ("Bourg", "town", -68.50), ("Village", "village", -68.42), ("Autre", "town", -68.40)];
    let mut roads = String::new();
    let mut settlements = String::new();
    for (i, (name, kind, lon)) in spots.iter().enumerate() {
        roads += &street(i as i64 + 1, 48.45, *lon);
        settlements += &place(100 + i as i64, name, kind, 48.45, *lon);
    }
    let got = make(dir.path(), &roads, &settlements, &[]);
    assert_eq!(near(&got), [("Autre", Some("Cité")), ("Bourg", Some("Cité")), ("Cité", None), ("Hameau", Some("Bourg")), ("Village", Some("Autre"))]);
    assert_eq!(got.data, DATE);
    assert_eq!(
        got.places[1],
        Place {
            name: "Bourg".into(),
            kind: "town".into(),
            lat: 48.45,
            lon: -68.5,
            near: Some("Cité".into()),
            city: None,
            names: Vec::new(),
            province: "QC".into()
        }
    );
    let written: Value = serde_json::from_slice(&fs::read(dir.path().join("places.json")).unwrap()).unwrap();
    assert_eq!(written["data"], DATE);
    assert_eq!(
        written["places"][2],
        serde_json::json!({"name": "Cité", "kind": "city", "lat": 48.45, "lon": -68.6, "province": "QC"}),
        "what is not is left out"
    );
}

#[test]
fn a_places_other_names_are_listed_french_and_english_first_each_once() {
    let dir = tempfile::tempdir().unwrap();
    let roads = street(1, 48.45, -68.5) + &street(2, 48.45, -68.4);
    let settlements = node(
        100,
        48.45,
        -68.5,
        &[
            ("name", "ᑰᑦᔪᐊᖅ"),
            ("place", "village"),
            // OpenStreetMap separates several by `;`
            ("alt_name", "ᑰᔾᔪᐊᖅ; Fort Chimo ;;ᑰᑦᔪᐊᖅ"),
            ("alt_name:fr", "Fort-Chimo"),
            ("alt_name:en", "Fort Chimo"),
            ("name:en", "Kuujjuaq"),
            ("name:fr", "Kuujjuaq"),
            // not among the names a place is looked for by
            ("name:de", "Kuudschuak"),
            ("old_name", "Fort Good Hope"),
        ],
    ) + &node(101, 48.45, -68.4, &[("name", "Bourg"), ("name:fr", "Bourg"), ("alt_name", " "), ("place", "town")]);
    let got = make(dir.path(), &roads, &settlements, &[]);
    let names: Vec<(&str, Vec<&str>)> = got.places.iter().map(|p| (p.name.as_str(), p.names.iter().map(String::as_str).collect())).collect();
    assert_eq!(names, [("Bourg", vec![]), ("ᑰᑦᔪᐊᖅ", vec!["Kuujjuaq", "ᑰᔾᔪᐊᖅ", "Fort Chimo", "Fort-Chimo"])]);
    let written: Value = serde_json::from_slice(&fs::read(dir.path().join("places.json")).unwrap()).unwrap();
    assert!(written["places"][0].get("names").is_none(), "no other name, no field: {written}");
    assert_eq!(written["places"][1]["names"], serde_json::json!(["Kuujjuaq", "ᑰᔾᔪᐊᖅ", "Fort Chimo", "Fort-Chimo"]));
}

#[test]
fn a_place_in_a_pre_built_city_names_it_and_has_no_cut() {
    let dir = tempfile::tempdir().unwrap();
    let grids = [("testville".to_string(), Grid { lon0: -68.6, lat0: 48.4, dlon: 0.05, dlat: 0.05, nx: 2, ny: 2 })];
    let roads = street(1, 48.45, -68.55) + &street(2, 48.45, -68.40);
    let settlements = place(100, "Dedans", "suburb", 48.45, -68.55)
        + &place(101, "Dehors", "village", 48.45, -68.40)
        // in the grid, with no road near it: by the same rule, not listed
        + &place(102, "Vide", "suburb", 48.49, -68.52);
    let got = make(dir.path(), &roads, &settlements, &grids);
    let cities: Vec<_> = got.places.iter().map(|p| (p.name.as_str(), p.city.as_deref())).collect();
    assert_eq!(cities, [("Dedans", Some("testville")), ("Dehors", None)]);
    assert_eq!(cuts(dir.path()), ["48.4500,-68.4000.osm.gz"]);
}

#[test]
fn a_place_without_a_name_or_a_road_is_not_listed() {
    let dir = tempfile::tempdir().unwrap();
    let roads = street(1, 48.45, -68.52)
        // only a bike track reaches this one, which the importer keeps out of the network
        + &node(20, 48.60, -68.52, &[])
        + &node(21, 48.601, -68.52, &[])
        + &way(2, &[20, 21], &[("highway", "cycleway")]);
    let settlements = place(100, "Ville", "town", 48.45, -68.52)
        + &node(101, 48.45, -68.52, &[("place", "village")])
        + &place(102, "  ", "village", 48.45, -68.52)
        + &place(103, "Loin", "village", 48.55, -68.52)
        + &place(104, "Piste", "village", 48.60, -68.52)
        + &place(105, "Lieu-dit", "locality", 48.45, -68.52);
    let got = make(dir.path(), &roads, &settlements, &[]);
    assert_eq!(near(&got), [("Ville", None)]);
    assert_eq!(cuts(dir.path()), ["48.4500,-68.5200.osm.gz"]);
}

#[test]
fn a_place_with_only_unnamed_streets_is_not_listed() {
    let dir = tempfile::tempdir().unwrap();
    // the importer makes a road only of a way with a name that is not blank
    let roads = street(1, 48.45, -68.52)
        + &short_way(2, 48.55, -68.52, &[("highway", "residential")])
        + &short_way(3, 48.60, -68.52, &[("highway", "residential"), ("name", "  ")])
        // a name on a way that is no road does not count
        + &short_way(4, 48.65, -68.52, &[("highway", "residential")])
        + &short_way(5, 48.65, -68.52, &[("highway", "path"), ("name", "Sentier")]);
    let settlements = place(100, "Ville", "town", 48.45, -68.52)
        + &place(101, "Sans nom", "village", 48.55, -68.52)
        + &place(102, "Blanc", "village", 48.60, -68.52)
        + &place(103, "Sentier", "village", 48.65, -68.52);
    let got = make(dir.path(), &roads, &settlements, &[]);
    assert_eq!(near(&got), [("Ville", None)]);
    assert_eq!(cuts(dir.path()), ["48.4500,-68.5200.osm.gz"]);
}

#[test]
fn a_place_is_listed_only_when_a_named_street_crosses_its_own_box() {
    let dir = tempfile::tempdir().unwrap();
    let at = Position::of(48.45, -68.52).unwrap();
    // a named street between two points, each in metres east and north of a place
    let between = |id: i64, place: Position, [x0, y0]: [f64; 2], [x1, y1]: [f64; 2]| {
        let box_1km = place.frame(1000.0);
        let lon = |x: f64| (box_1km.west + box_1km.east) / 2.0 + x / 2000.0 * (box_1km.east - box_1km.west);
        let lat = |y: f64| (box_1km.south + box_1km.north) / 2.0 + y / 2000.0 * (box_1km.north - box_1km.south);
        node(id * 10, lat(y0), lon(x0), &[])
            + &node(id * 10 + 1, lat(y1), lon(x1), &[])
            + &way(id, &[id * 10, id * 10 + 1], &[("highway", "residential"), ("name", "Rue A")])
    };
    let [beside, crossed, passed] = [at, Position::of(48.55, -68.52).unwrap(), Position::of(48.65, -68.52).unwrap()];
    // within the cut's margin, outside the area
    let roads = between(1, beside, [600.0, -100.0], [600.0, 100.0])
        // both ends outside the area, the line across it
        + &between(2, crossed, [-600.0, 0.0], [600.0, 0.0])
        // the line goes by a corner of the area, though its own box covers it
        + &between(3, passed, [850.0, 0.0], [0.0, 850.0]);
    let settlements =
        place(100, "A cote", "village", 48.45, -68.52) + &place(101, "Traverse", "village", 48.55, -68.52) + &place(102, "Coin", "village", 48.65, -68.52);
    let got = make(dir.path(), &roads, &settlements, &[]);
    assert_eq!(near(&got), [("Traverse", None)]);
    assert_eq!(cuts(dir.path()), ["48.5500,-68.5200.osm.gz"]);
}

#[test]
fn two_places_at_one_position_share_a_cut() {
    let dir = tempfile::tempdir().unwrap();
    let settlements = place(100, "Ville", "town", 48.45001, -68.52) + &place(101, "Quartier", "quarter", 48.45, -68.52001);
    let got = make(dir.path(), &street(1, 48.45, -68.52), &settlements, &[]);
    assert_eq!(got.places.iter().map(|p| (p.lat, p.lon)).collect::<Vec<_>>(), [(48.45, -68.52); 2]);
    assert_eq!(cuts(dir.path()), ["48.4500,-68.5200.osm.gz"]);
}

#[test]
fn half_is_the_editors() {
    assert_eq!(HALF_M, cityloom_editor::place::area::HALF_M);
    let at = Position::of(48.448_89, -68.524_02).unwrap();
    assert_eq!(at, Position { lat_e4: 484_489, lon_e4: -685_240 });
    assert_eq!(at.file(), "48.4489,-68.5240.osm.gz");
    assert_eq!(at.frame(HALF_M), Bounds::around(48.4489, -68.5240, HALF_M).frame());
    for (lat, lon) in [(f64::NAN, 0.0), (0.0, f64::INFINITY), (90.1, 0.0), (0.0, -180.1)] {
        assert_eq!(Position::of(lat, lon), None, "{lat},{lon}");
    }
}

#[test]
fn two_parts_make_one_list_each_place_with_its_province() {
    let dir = tempfile::tempdir().unwrap();
    let part = |id: i64, name: &str, lat: f64, province: &str| {
        let (roads, settlements) = (document(&street(id, lat, 10.0)), document(&place(id + 100, name, "village", lat, 10.0)));
        places::make_part(roads.as_bytes(), settlements.as_bytes(), province, &[], &dir.path().join("cuts")).unwrap()
    };
    let mut listed = part(1, "Ouest", 45.0, "ON");
    listed.extend(part(2, "Est", 46.0, "QC"));
    let list = places::write_list(listed, DATE, dir.path()).unwrap();

    let found: Vec<_> = list.places.iter().map(|p| (p.name.as_str(), p.province.as_str())).collect();
    assert_eq!(found, [("Est", "QC"), ("Ouest", "ON")]);
    assert_eq!(cuts(dir.path()).len(), 2);
    assert_eq!(list.data, DATE);
}

#[test]
fn nothing_listed_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let settlements = document(&place(100, "Ville", "town", 48.45, -68.52));
    // a file cut short is read as far as it goes, which can be to nothing
    let error = places::make_part(b"not a file of roads", settlements.as_bytes(), "QC", &[], &dir.path().join("cuts")).unwrap_err();
    assert_eq!(error, "no named place has a road near it");
    assert!(!dir.path().join("places.json").exists());
}

const HIGHWAYS: &str = "motorway,motorway_link,trunk,trunk_link,primary,primary_link,secondary,secondary_link,tertiary,tertiary_link,unclassified,residential,living_street,service,pedestrian";

/// A made-up region of two provinces, valid as the file `regions/testland.toml`.
const TESTLAND: &str = r#"
id = "testland"
boundaries = "testland.geojson"

[[province]]
code = "AA"
pruid = "1"
extract_url = "http://127.0.0.1:1/extracts/aa-latest.osm.pbf"

[[province]]
code = "BB"
pruid = "2"
extract_url = "http://127.0.0.1:1/extracts/bb-latest.osm.pbf"
"#;

/// The areas of testland: two of AA, one a `Polygon` and one a `MultiPolygon`, and one of BB.
const AREAS: &str = r#"{"type":"FeatureCollection","features":[
{"type":"Feature","properties":{"pruid":"1"},"geometry":{"type":"Polygon","coordinates":[[[1,1],[2,1],[2,2],[1,1]]]}},
{"type":"Feature","properties":{"pruid":"2"},"geometry":{"type":"Polygon","coordinates":[[[5,5],[6,5],[6,6],[5,5]]]}},
{"type":"Feature","properties":{"pruid":"1"},"geometry":{"type":"MultiPolygon","coordinates":[[[[3,3],[4,3],[4,4],[3,3]]]]}}
]}"#;

/// A repository with the region testland, the city testville and testland's extracts.
struct Repository {
    dir: tempfile::TempDir,
}

impl Repository {
    fn new() -> Repository {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("regions")).unwrap();
        fs::write(dir.path().join("regions/testland.toml"), TESTLAND).unwrap();
        fs::write(dir.path().join("regions/testland.geojson"), AREAS).unwrap();
        write_city(dir.path(), "testville", TESTVILLE);
        fs::create_dir_all(dir.path().join("data")).unwrap();
        for extract in ["data/aa-latest.osm.pbf", "data/bb-latest.osm.pbf"] {
            fs::write(dir.path().join(extract), b"x").unwrap();
        }
        // AA: one village in testville's grid and one outside it; BB: one village
        let aa =
            (street(1, 45.01, 10.01) + &street(2, 46.0, 10.01), place(100, "Dedans", "village", 45.01, 10.01) + &place(101, "Dehors", "village", 46.0, 10.01));
        let bb = (street(3, 47.0, 10.01), place(102, "Ailleurs", "village", 47.0, 10.01));
        for (code, (roads, settlements)) in [("AA", aa), ("BB", bb)] {
            fs::write(dir.path().join(format!("roads-{code}.osm")), document(&roads)).unwrap();
            fs::write(dir.path().join(format!("places-{code}.osm")), document(&settlements)).unwrap();
        }
        Repository { dir }
    }

    fn path(&self, name: &str) -> String {
        self.dir.path().join(name).display().to_string()
    }

    /// A folder of places as an earlier run left it.
    fn keep_an_old_folder(&self) {
        fs::create_dir_all(self.dir.path().join("data/testland/cuts")).unwrap();
        fs::write(self.dir.path().join("data/testland/places.json"), "old").unwrap();
        fs::write(self.dir.path().join("data/testland/cuts/old.osm.gz"), "old").unwrap();
    }

    /// An osmium that says AA's extract is of 2026-04-23 and BB's two days older, and writes each province's roads
    /// and places; `first` runs before.
    fn osmium(&self, first: &str) -> String {
        format!(
            r#"{first}
case "$1" in
fileinfo) case "$4" in */aa-*) echo 2026-04-23T20:21:08Z ;; *) echo 2026-04-21T20:21:08Z ;; esac ;;
merge) code=$(basename "$(dirname "$5")"); cp '{}'-$code.osm "$5" ;;
extract) code=$(basename "$(dirname "$6")"); cp '{}'-$code.osm "$6" ;;
esac"#,
            self.path("roads"),
            self.path("places")
        )
    }

    fn job(&self, discard: bool, osmium_body: &str) -> Result<region::PlacesJob, String> {
        let mut job = region::job(self.dir.path(), "testland", false, discard)?;
        job.osmium = fake_tool(self.dir.path(), "osmium", osmium_body).display().to_string();
        Ok(job)
    }

    fn run_job(&self, job: &region::PlacesJob) -> Result<Places, StepError> {
        region::run_job(job, |province| Arc::new(quiet_progress(region::steps(job, province), self.dir.path()).0))
    }

    fn run(&self, osmium_body: &str) -> Result<Places, StepError> {
        self.run_job(&self.job(false, osmium_body).unwrap())
    }
}

#[test]
fn each_province_is_read_and_clipped_to_its_areas() {
    let repository = Repository::new();
    repository.keep_an_old_folder();
    repository.run(&repository.osmium("")).unwrap();

    let mut expected = Vec::new();
    for (code, extract) in [("AA", "data/aa-latest.osm.pbf"), ("BB", "data/bb-latest.osm.pbf")] {
        let work = |name: &str| repository.path(&format!("data/places-work/testland/{code}/{name}"));
        let extract = repository.path(extract);
        let (streets, designated, tracks, roads) =
            (work("streets.osm.pbf"), work("designated.osm.pbf"), work("designated-tracks.osm.pbf"), work("roads.osm.pbf"));
        let (boundary, named, inside) = (work("boundary.geojson"), work("named.osm.pbf"), work("places.osm.pbf"));
        expected.extend([
            format!("fileinfo -g header.option.osmosis_replication_timestamp {extract}"),
            format!("tags-filter {extract} w/highway={HIGHWAYS},cycleway -o {streets} --overwrite"),
            format!("tags-filter {extract} w/bicycle=designated -o {designated} --overwrite"),
            format!("tags-filter {designated} w/highway=path,footway -o {tracks} --overwrite"),
            format!("merge {streets} {tracks} -o {roads} --overwrite"),
            format!("tags-filter {extract} n/place=city,town,village,hamlet,suburb,neighbourhood,quarter,municipality -R -o {named} --overwrite"),
            format!("extract -p {boundary} {named} -o {inside} --overwrite"),
        ]);
    }
    assert_eq!(calls(repository.dir.path(), "osmium"), expected);

    // one feature, since osmium reads only the first of a collection
    let boundary = |code: &str| -> Value {
        serde_json::from_slice(&fs::read(repository.path(&format!("data/places-work/testland/{code}/boundary.geojson"))).unwrap()).unwrap()
    };
    assert_eq!(
        boundary("AA"),
        serde_json::json!({"type": "Feature", "properties": {}, "geometry": {"type": "MultiPolygon", "coordinates": [
            [[[1, 1], [2, 1], [2, 2], [1, 1]]],
            [[[3, 3], [4, 3], [4, 4], [3, 3]]]
        ]}})
    );
    assert_eq!(boundary("BB")["geometry"]["coordinates"], serde_json::json!([[[[5, 5], [6, 5], [6, 6], [5, 5]]]]));

    let out = repository.dir.path().join("data/testland");
    let written: Places = serde_json::from_slice(&fs::read(out.join("places.json")).unwrap()).unwrap();
    assert_eq!(written.data, "2026-04-21", "the oldest of the extracts");
    let found: Vec<_> = written.places.iter().map(|p| (p.name.as_str(), p.province.as_str(), p.city.as_deref())).collect();
    assert_eq!(found, [("Ailleurs", "BB", None), ("Dedans", "AA", Some("testville")), ("Dehors", "AA", None)]);
    assert_eq!(cuts(&out), ["46.0000,10.0100.osm.gz", "47.0000,10.0100.osm.gz"], "the old folder is replaced");
    for left in ["data/testland.partial", "data/testland.old"] {
        assert!(!repository.dir.path().join(left).exists(), "{left}");
    }
}

#[test]
fn a_province_that_fails_leaves_the_last_good_folder() {
    // the second province's last osmium call fails; then its roads reach no place
    for failing in ["case \"$1 $*\" in extract*/BB/*) exit 1 ;; esac", "case \"$1 $*\" in merge*/BB/*) echo junk > \"$5\"; exit 0 ;; esac"] {
        let repository = Repository::new();
        repository.keep_an_old_folder();
        assert!(repository.run(&repository.osmium(failing)).is_err(), "{failing}");
        let out = repository.dir.path().join("data/testland");
        assert_eq!(fs::read_to_string(out.join("places.json")).unwrap(), "old", "{failing}");
        assert_eq!(cuts(&out), ["old.osm.gz"], "{failing}");
    }
}

#[test]
fn a_province_of_no_boundary_is_refused_before_anything_is_done() {
    let repository = Repository::new();
    fs::write(repository.dir.path().join("regions/testland.toml"), TESTLAND.replace("pruid = \"2\"", "pruid = \"9\"")).unwrap();
    let error = region::job(repository.dir.path(), "testland", false, false).err().unwrap();
    assert!(error.ends_with("province BB: testland.geojson has no area with pruid \"9\""), "{error}");
}

#[test]
fn discarded_extracts_leave_the_cities_own() {
    let repository = Repository::new();
    let shared = citymodel_builder::city::load(repository.dir.path(), "testville").unwrap().extract_name().to_string();
    fs::write(repository.dir.path().join("regions/testland.toml"), TESTLAND.replace("bb-latest.osm.pbf", &shared)).unwrap();
    fs::write(repository.dir.path().join("data").join(&shared), b"x").unwrap();
    repository.run_job(&repository.job(true, &repository.osmium("")).unwrap()).unwrap();
    assert!(!repository.dir.path().join("data/aa-latest.osm.pbf").exists());
    assert!(repository.dir.path().join("data").join(&shared).exists());
}

#[test]
fn an_unknown_region_lists_the_known_ones() {
    let repository = Repository::new();
    let error = region::job(repository.dir.path(), "nowhere", false, false).err().unwrap();
    assert_eq!(error, "no region \"nowhere\" in regions/ (known regions: testland)");
}

#[test]
fn an_extract_with_no_replication_time_is_an_error() {
    let repository = Repository::new();
    let error = repository.run("").unwrap_err();
    assert!(error.to_string().contains("has no replication time"), "{error}");
    assert_eq!(calls(repository.dir.path(), "osmium").len(), 1, "nothing is made of an extract of no known date");
    assert!(!repository.dir.path().join("data/testland").exists());
}

#[test]
fn an_osmium_that_cannot_tell_the_date_is_not_an_extract_without_one() {
    let repository = Repository::new();
    let error = repository.run("echo 'PBF error: not a file' >&2; exit 1").unwrap_err().to_string();
    assert!(error.contains("PBF error: not a file") && !error.contains("replication time"), "{error}");

    let mut job = region::job(repository.dir.path(), "testland", false, false).unwrap();
    job.osmium = repository.path("no-such-osmium");
    let error = repository.run_job(&job).unwrap_err().to_string();
    assert!(error.contains("cannot run") && error.contains("no-such-osmium"), "{error}");
}

#[test]
fn every_region_file_loads() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // beside the configs are the boundary files they name
    let files: Vec<_> = fs::read_dir(root.join("regions")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect();
    assert!(!files.is_empty());
    for path in files {
        let id = path.file_stem().unwrap().to_str().unwrap();
        region::job(&root, id, false, false).unwrap_or_else(|e| panic!("{e}"));
    }
}
