//! The start-up sequence: the archive is verified and unpacked before the server listens.
use std::path::Path;
use std::time::Duration;

use cityloom_server::config::{Config, Mount};
use cityloom_streetmodel_builder::archive::{self, PackInputs};
use cityloom_streetmodel_builder::metro_index::Grid;

const GRID: Grid = Grid { lon0: -73.6078, lat0: 45.5161, dlon: 0.0257, dlat: 0.018, nx: 4, ny: 3 };

fn pack_area(archives: &Path, tile: &[u8]) {
    pack_named(archives, "montreal", "montreal", tile);
}

/// The archive `<file>.citymodel` of the area `area`.
fn pack_named(archives: &Path, file: &str, area: &str, tile: &[u8]) {
    let work = archives.parent().unwrap().join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("0_0.json"), tile).unwrap();
    let roads = vec![(0u16, 0u16, work.join("0_0.json"))];
    let inputs = PackInputs { area, source: "x", source_time: 0, created: 0, grid: GRID, networks: &roads };
    archive::pack(&inputs, &archives.join(format!("{file}.citymodel")), &mut |_, _| {}).unwrap();
}

fn config_with(tmp: &Path, data_root: &Path) -> Config {
    let vars = [
        ("CITYLOOM_AREAS", tmp.join("areas").display().to_string()),
        ("DATA_ROOT", data_root.display().to_string()),
        ("WEB_ROOT", tmp.display().to_string()),
        ("E2E_PORT", "0".to_string()),
    ];
    Config::from_lookup(&|k| vars.iter().find(|(name, _)| *name == k).map(|(_, v)| v.clone())).unwrap()
}

fn config(tmp: &Path) -> Config {
    config_with(tmp, &tmp.join("data"))
}

async fn run_refused(config: Config) -> String {
    // A bug that skipped the check would bind and serve for ever: the timeout turns that into a failure.
    tokio::time::timeout(Duration::from_secs(10), cityloom_server::run(config)).await.expect("run returned").unwrap_err().to_string()
}

#[tokio::test]
async fn run_refuses_a_missing_archive_and_a_tampered_one_before_it_listens() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("areas")).unwrap();
    assert!(run_refused(config(tmp.path())).await.contains("no .citymodel file"));
    pack_area(&tmp.path().join("areas"), b"a road tile of the plateau");
    let file = tmp.path().join("areas/montreal.citymodel");
    let mut bytes = std::fs::read(&file).unwrap();
    let at = bytes.windows(26).position(|w| w == b"a road tile of the plateau").unwrap();
    bytes[at] ^= 1;
    std::fs::write(&file, bytes).unwrap();
    let message = run_refused(config(tmp.path())).await;
    assert!(message.contains("networks/0_0.json") && message.contains("checksum"), "{message}");
    assert!(!tmp.path().join("data/montreal").exists());
}

#[tokio::test]
async fn the_errors_name_the_variable_and_the_folder() {
    let tmp = tempfile::tempdir().unwrap();
    // The folder is missing.
    let message = run_refused(config(tmp.path())).await;
    assert!(message.contains("CITYLOOM_AREAS") && message.contains(tmp.path().join("areas").to_str().unwrap()), "{message}");
    // Two archives of one area.
    std::fs::create_dir_all(tmp.path().join("areas")).unwrap();
    pack_named(&tmp.path().join("areas"), "a", "montreal", b"tile");
    pack_named(&tmp.path().join("areas"), "b", "montreal", b"tile");
    let message = run_refused(config(tmp.path())).await;
    assert!(message.contains("a.citymodel") && message.contains("b.citymodel") && message.contains("CITYLOOM_AREAS"), "{message}");
    // DATA_ROOT cannot be made: it would be inside a file.
    std::fs::remove_file(tmp.path().join("areas/b.citymodel")).unwrap();
    std::fs::remove_file(tmp.path().join("areas/a.citymodel")).unwrap();
    pack_area(&tmp.path().join("areas"), b"tile");
    std::fs::write(tmp.path().join("file"), b"x").unwrap();
    let message = run_refused(config_with(tmp.path(), &tmp.path().join("file/data"))).await;
    assert!(message.contains("DATA_ROOT") && message.contains("file/data"), "{message}");
}

#[tokio::test]
async fn start_up_sets_the_mount_the_router_will_use_and_reuses_it() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("areas")).unwrap();
    pack_area(&tmp.path().join("areas"), b"tile");
    let mut cfg = config(tmp.path());
    assert!(cfg.data_mounts.is_empty());
    cityloom_server::unpack_areas(&mut cfg).await.unwrap();
    let mounts = cfg.data_mounts.clone();
    assert_eq!(mounts, [Mount { area: "montreal".into(), dir: tmp.path().join("data/montreal") }]);
    assert!(mounts[0].dir.join("metro/index.json").is_file());
    // A second start finds the same files (reused, not unpacked again) and sets the same mount.
    let mut again = config(tmp.path());
    cityloom_server::unpack_areas(&mut again).await.unwrap();
    assert_eq!(again.data_mounts, mounts);
    // Without CITYLOOM_AREAS nothing is mounted and nothing is touched.
    let mut none = Config::from_lookup(&|_| None).unwrap();
    cityloom_server::unpack_areas(&mut none).await.unwrap();
    assert!(none.data_mounts.is_empty());
}

/// The areas mounted, or why the start is refused, of a folder with an archive of each of `areas`.
async fn mounted(areas: &[&str]) -> Result<Vec<String>, String> {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("areas")).unwrap();
    for area in areas {
        pack_named(&tmp.path().join("areas"), area, area, b"tile");
    }
    let mut cfg = config(tmp.path());
    cityloom_server::unpack_areas(&mut cfg).await.map_err(|e| e.to_string())?;
    for mount in &cfg.data_mounts {
        assert_eq!(mount.dir, tmp.path().join("data").join(&mount.area));
    }
    Ok(cfg.data_mounts.into_iter().map(|m| m.area).collect())
}

#[tokio::test]
async fn each_archive_is_mounted_by_its_area() {
    assert_eq!(mounted(&["toronto", "montreal"]).await.unwrap(), ["montreal", "toronto"]);
    // one archive answers for /data/metro/ whatever its area is
    assert_eq!(mounted(&["plateau"]).await.unwrap(), ["plateau"]);
}

#[tokio::test]
async fn several_archives_without_montreal_are_refused() {
    let message = mounted(&["toronto", "vancouver"]).await.unwrap_err();
    assert!(message.contains("montreal") && message.contains("CITYLOOM_AREAS"), "{message}");
}
