mod support;

use std::fs;
use std::path::{Path, PathBuf};

use cityloom_streetmodel_builder::metro_index::{Grid, index_json, short_checksum};
use cityloom_streetmodel_builder::tiles::{self, Extract, Margin, TilesJob};
use cityloom_streetsmodel::NetworkTile;
use sha2::{Digest, Sha256};
use support::{MONTREAL_GRID, MONTREAL_MARGIN, calls, fake_tool, quiet_progress};

const HIGHWAYS: &str = "motorway,motorway_link,trunk,trunk_link,primary,primary_link,secondary,secondary_link,tertiary,tertiary_link,unclassified,residential,living_street,service,pedestrian";

/// A small real OSM extract (part of the Plateau, in Montréal), which the fake osmium's `merge` writes as the roads:
/// the import step needs OSM data it can read, and the osmium steps before it only filter.
fn plateau() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/e2e/fixtures/plateau.osm.pbf")
}

/// A fake osmium body: `merge` copies `roads` to its output (the argument after `-o`); every other call does nothing.
fn merge_writes(roads: &Path) -> String {
    format!(r#"if [ "$1" = merge ]; then for a; do if [ "$before" = -o ]; then cp '{}' "$a"; fi; before="$a"; done; fi"#, roads.display())
}

#[test]
fn the_metro_bounds_are_the_doubles_python_computed() {
    // The values came from the former Python metro_tiles' arithmetic (python3, 2026-10-17).
    assert_eq!(tiles::metro_bounds(&MONTREAL_GRID, &MONTREAL_MARGIN), "-74.4064,45.1955,-73.08290000000001,45.816500000000005");
}

#[test]
fn the_steps_are_the_scripts_then_the_import() {
    let steps: Vec<_> = tiles::steps(&MONTREAL_GRID).into_iter().map(|s| (s.key, s.group, s.subject)).collect();
    let expected = [
        ("area", "roads", "metro area"),
        ("highways", "roads", "highways"),
        ("tracks", "roads", "designated tracks"),
        ("merge", "roads", "merge"),
        ("import", "network", "whole area"),
        ("tiles", "tiles", "cutting 1,734 tiles"),
        ("index", "tiles", "index"),
    ];
    assert_eq!(steps, expected.map(|(k, g, s)| (k, g, s.to_string())));
}

#[test]
fn the_index_lists_the_tiles_as_the_archive_orders_them() {
    // by name as text, as the archive's members are (`networks/10_0.json` before `networks/9_1.json`), so the
    // index.json the server writes when it unpacks is the same bytes as this one
    let named = |names: &[&str]| names.iter().map(|n| (n.to_string(), format!("sum{n}"))).collect::<Vec<_>>();
    assert_eq!(tiles::index(&MONTREAL_GRID, named(&["0_0", "9_1", "9_10", "10_0"])), index_json(&MONTREAL_GRID, &named(&["0_0", "10_0", "9_1", "9_10"])));
}

#[test]
fn the_bounds_steps_and_index_are_the_given_grids() {
    let grid = Grid { lon0: -0.5, lat0: 51.3, dlon: 0.029, dlat: 0.018, nx: 5, ny: 3 };
    // as Python adds them up
    assert_eq!(tiles::metro_bounds(&grid, &Margin { lon: 0.0073, lat: 0.0051 }), "-0.5073,51.2949,-0.3477,51.3591");
    let subjects: Vec<_> = tiles::steps(&grid).into_iter().map(|s| (s.key, s.subject)).collect();
    assert!(subjects.contains(&("tiles", "cutting 15 tiles".to_string())), "{subjects:?}");
    let named = vec![("0_0".to_string(), "ab".to_string())];
    assert_eq!(tiles::index(&grid, named.clone()), index_json(&grid, &named));
}

struct Setup {
    dir: tempfile::TempDir,
}

impl Setup {
    fn new() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("quebec.osm.pbf"), b"x").unwrap();
        Setup { dir }
    }
    fn p(&self, name: &str) -> String {
        self.dir.path().join(name).display().to_string()
    }
    fn run(&self, osmium_body: &str) -> (Result<(), cityloom_streetmodel_builder::progress::StepError>, String) {
        let osmium = fake_tool(self.dir.path(), "osmium", osmium_body);
        let (progress, sink) = quiet_progress(tiles::steps(&MONTREAL_GRID), self.dir.path());
        let source = self.dir.path().join("quebec.osm.pbf");
        let work = self.dir.path().join("work");
        let out = self.dir.path().join("out");
        let job = TilesJob {
            source: &source,
            more: &[],
            work: &work,
            out: &out,
            osmium: osmium.to_str().unwrap(),
            grid: MONTREAL_GRID,
            margin: MONTREAL_MARGIN,
            url: "http://127.0.0.1:1/extracts/testville-latest.osm.pbf",
            extract_name: "testville-latest.osm.pbf",
        };
        let result = tiles::run(&progress, &job);
        progress.close();
        (result, sink.text())
    }
}

#[test]
fn osmium_is_called_with_the_scripts_arguments_and_cuts_no_tiles() {
    let s = Setup::new();
    let (result, _) = s.run(&merge_writes(&plateau()));
    result.unwrap();
    let (source, work) = (s.p("quebec.osm.pbf"), s.p("work"));
    let expected = vec![
        format!("extract -b -74.4064,45.1955,-73.08290000000001,45.816500000000005 {source} -o {work}/metro.osm.pbf --overwrite"),
        format!("tags-filter {work}/metro.osm.pbf w/highway={HIGHWAYS},cycleway -o {work}/streets.osm.pbf --overwrite"),
        format!("tags-filter {work}/metro.osm.pbf w/bicycle=designated -o {work}/designated.osm.pbf --overwrite"),
        format!("tags-filter {work}/designated.osm.pbf w/highway=path,footway -o {work}/designated-tracks.osm.pbf --overwrite"),
        // the bus routes' relations alone: their ways are the streets kept above
        format!("tags-filter -R {work}/metro.osm.pbf r/route=bus r/route_master=bus -o {work}/bus-routes.osm.pbf --overwrite"),
        format!("merge {work}/streets.osm.pbf {work}/designated-tracks.osm.pbf {work}/bus-routes.osm.pbf -o {work}/roads.osm.pbf --overwrite"),
    ];
    assert_eq!(calls(s.dir.path(), "osmium"), expected);
}

/// The tile names of the `.json` files in `dir` (not `index.json`), sorted as text.
fn json_tiles(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter_map(|n| n.strip_suffix(".json").map(str::to_string))
        .filter(|n| n != "index")
        .collect();
    names.sort();
    names
}

#[test]
fn the_roads_are_imported_and_cut_into_network_tiles_with_their_index() {
    let s = Setup::new();
    let out = s.dir.path().join("out");
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("old.osm.pbf"), vec![0u8; 900]).unwrap();
    fs::write(out.join("40_30.json"), "{}").unwrap();
    fs::write(out.join("keep.txt"), "x").unwrap();
    let (result, _) = s.run(&merge_writes(&plateau()));
    result.unwrap();
    assert!(!out.join("old.osm.pbf").exists());
    assert!(!out.join("40_30.json").exists());
    assert!(out.join("keep.txt").exists());

    let names = json_tiles(&out);
    assert!(names.len() >= 2, "{names:?}");
    let mut named = Vec::new();
    let mut frames = Vec::new();
    for name in &names {
        let bytes = fs::read(out.join(format!("{name}.json"))).unwrap();
        let tile: NetworkTile = serde_json::from_slice(&bytes).unwrap();
        assert!(!tile.network.roads.is_empty(), "{name} holds no road");
        assert!(tile.network.corridors.is_empty(), "{name} has corridors");
        frames.push(tile.frame);
        let digest: [u8; 32] = Sha256::digest(&bytes).into();
        named.push((name.clone(), short_checksum(&digest)));
    }
    // every tile is in the whole area's frame
    assert!(frames.windows(2).all(|w| w[0] == w[1]));
    // the index lists the tiles by name as text (`names` is so sorted), the order of the archive's members, so the
    // index.json the server writes when it unpacks is the same bytes
    assert_eq!(fs::read_to_string(out.join("index.json")).unwrap(), index_json(&MONTREAL_GRID, &named));
}

#[test]
fn the_rows_say_what_was_imported_and_how_many_tiles_how_big() {
    let s = Setup::new();
    let (result, text) = s.run(&merge_writes(&plateau()));
    result.unwrap();
    let tiles = json_tiles(&s.dir.path().join("out")).len();
    assert!(text.lines().any(|l| l.starts_with("PASS network") && l.contains(" roads")), "{text}");
    assert!(text.lines().any(|l| l.starts_with("PASS tiles") && l.contains(&format!("{tiles} tiles")) && l.contains(" MB")), "{text}");
}

#[test]
fn roads_the_importer_cannot_read_fail_the_import_step() {
    let s = Setup::new();
    let junk = s.dir.path().join("junk.osm.pbf");
    fs::write(&junk, b"not OSM at all").unwrap();
    let (result, text) = s.run(&merge_writes(&junk));
    let error = result.unwrap_err();
    assert!(error.lines[0].starts_with(&format!("cannot import {}", s.p("work/roads.osm.pbf"))), "{:?}", error.lines);
    assert!(text.contains("FAIL network whole area"), "{text}");
    assert!(!s.dir.path().join("out/index.json").exists());
}

#[test]
fn a_missing_source_is_a_clear_error() {
    let s = Setup::new();
    fs::remove_file(s.dir.path().join("quebec.osm.pbf")).unwrap();
    let (result, _) = s.run("true");
    let error = result.unwrap_err();
    assert!(error.lines[0].starts_with(&format!("{} does not exist.", s.p("quebec.osm.pbf"))), "{:?}", error.lines);
    assert!(calls(s.dir.path(), "osmium").is_empty());
}

#[test]
fn a_missing_extract_names_the_citys_url_and_file() {
    let s = Setup::new();
    fs::remove_file(s.dir.path().join("quebec.osm.pbf")).unwrap();
    let (result, _) = s.run("true");
    let error = result.unwrap_err();
    assert_eq!(error.lines[0], format!("{} does not exist. Download the extract first:", s.p("quebec.osm.pbf")));
    assert_eq!(error.lines[1], "curl -L -o testville-latest.osm.pbf http://127.0.0.1:1/extracts/testville-latest.osm.pbf");
}

#[test]
fn a_failing_osmium_fails_the_step_with_its_log() {
    let s = Setup::new();
    let (result, text) = s.run("echo boom; exit 2");
    let error = result.unwrap_err();
    assert!(error.lines.iter().any(|l| l == "osmium exited with status 2"));
    assert!(error.lines.iter().any(|l| l == "boom"));
    assert!(error.lines.iter().any(|l| l.starts_with("full log:")));
    assert!(text.contains("FAIL roads metro area"), "{text}");
    assert_eq!(calls(s.dir.path(), "osmium").len(), 1);
}

#[test]
fn a_city_of_two_extracts_is_cut_from_each_and_merged() {
    let s = Setup::new();
    let osmium = fake_tool(s.dir.path(), "osmium", &merge_writes(&plateau()));
    let (progress, _) = quiet_progress(tiles::steps(&MONTREAL_GRID), s.dir.path());
    let (source, other) = (s.dir.path().join("quebec.osm.pbf"), s.dir.path().join("ontario.osm.pbf"));
    fs::write(&other, b"x").unwrap();
    let (work, out) = (s.dir.path().join("work"), s.dir.path().join("out"));
    let more = [Extract { path: other, url: "http://127.0.0.1:1/ontario.osm.pbf".to_string() }];
    let job = TilesJob {
        source: &source,
        more: &more,
        work: &work,
        out: &out,
        osmium: osmium.to_str().unwrap(),
        grid: MONTREAL_GRID,
        margin: MONTREAL_MARGIN,
        url: "http://127.0.0.1:1/quebec.osm.pbf",
        extract_name: "quebec.osm.pbf",
    };
    tiles::run(&progress, &job).unwrap();
    progress.close();
    let (dir, work) = (s.dir.path().display(), work.display());
    let bounds = "-74.4064,45.1955,-73.08290000000001,45.816500000000005";
    assert_eq!(
        calls(s.dir.path(), "osmium")[..3],
        [
            format!("extract -b {bounds} {dir}/quebec.osm.pbf -o {work}/area-0.osm.pbf --overwrite"),
            format!("extract -b {bounds} {dir}/ontario.osm.pbf -o {work}/area-1.osm.pbf --overwrite"),
            format!("merge {work}/area-0.osm.pbf {work}/area-1.osm.pbf -o {work}/metro.osm.pbf --overwrite"),
        ]
    );
}
