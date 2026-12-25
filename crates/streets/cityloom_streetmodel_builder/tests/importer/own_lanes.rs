//! Our own lane rules against osm2streets', on every fixture.

use std::path::Path;

use cityloom_streetmodel_builder::importer::lane_differences;

#[test]
fn our_lanes_are_osm2streets_lanes_on_every_fixture() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut ways = 0;
    for folder in [crate_dir.join("tests/importer"), crate_dir.join("tests/importer/data"), crate_dir.join("../../../tests/e2e/fixtures")] {
        for file in std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().path()) {
            if !file.extension().is_some_and(|e| e == "osm" || e == "pbf") {
                continue;
            }
            let check = lane_differences(&std::fs::read(&file).unwrap()).unwrap();
            assert!(check.differences.is_empty() && check.undecided.is_empty(), "{}: {check:#?}", file.display());
            ways += check.ways;
        }
    }
    assert!(ways > 600, "the fixtures were read ({ways} ways)");
}
