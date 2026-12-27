mod support;

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use cityloom_streetmodel_builder::archive::{self, read_index};
use cityloom_streetmodel_builder::prepare::{self, PrepareJob};
use cityloom_streetmodel_builder::progress::StepError;
use support::{Reply, fake_tool, montreal, quiet_progress, serve};

/// Montréal's job in `root`, with `osmium` for osmium and its output in `root/out`.
fn job(root: &Path, osmium: &str) -> PrepareJob {
    PrepareJob {
        city: montreal(),
        extract: root.join("data/quebec-latest.osm.pbf"),
        more: Vec::new(),
        refresh: false,
        osmium: osmium.to_string(),
        work: root.join("work"),
        metro: root.join("out/metro"),
        root: root.to_path_buf(),
        archive: root.join("out/montreal.citymodel"),
    }
}

#[test]
fn the_steps_are_the_scripts_and_pack_is_last() {
    let steps = prepare::steps(&job(Path::new("/"), "osmium"));
    let keys: Vec<_> = steps.iter().map(|s| s.key).collect();
    assert_eq!(keys, ["extract", "area", "highways", "tracks", "merge", "import", "tiles", "index", "pack"]);
    let groups: Vec<_> = steps.iter().map(|s| (s.group, s.subject.as_str())).collect();
    assert_eq!(
        groups,
        [
            ("extract", "quebec-latest.osm.pbf"),
            ("roads", "metro area"),
            ("roads", "highways"),
            ("roads", "designated tracks"),
            ("roads", "merge"),
            ("network", "whole area"),
            ("tiles", "cutting 1,734 tiles"),
            ("tiles", "index"),
            ("archive", "montreal.citymodel"),
        ]
    );
}

#[test]
fn megabytes_reads_like_the_script() {
    assert_eq!(prepare::megabytes(1_234_567, Some(2_345_678_901)), "1 of 2,346 MB");
    assert_eq!(prepare::megabytes(999_999, None), "1 MB");
}

/// Runs `get_extract` as the only step of a display; returns the result and the plain output.
fn get(dir: &Path, refresh: bool, url: &str) -> (Result<(), StepError>, String) {
    let job = job(dir, "osmium");
    let (progress, sink) = quiet_progress(prepare::steps(&job), dir);
    let result = progress.step("extract", |ctx| prepare::get_extract(ctx, &job.extract, refresh, url));
    progress.close();
    (result, sink.text())
}

#[test]
fn a_kept_extract_is_not_downloaded() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("data")).unwrap();
    fs::write(dir.path().join("data/quebec-latest.osm.pbf"), vec![1u8; 2_000_000]).unwrap();
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    let (url, _) = serve(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        Reply::Status(500)
    });
    let (result, text) = get(dir.path(), false, &format!("{url}/q"));
    result.unwrap();
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    assert!(text.contains("2 MB, kept"), "{text}");
}

#[test]
fn refresh_downloads_again() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("data")).unwrap();
    fs::write(dir.path().join("data/quebec-latest.osm.pbf"), b"old").unwrap();
    let (url, _) = serve(|_| Reply::Body { status: 200, body: vec![9u8; 1_500_000], content_length: Some(1_500_000) });
    let (result, text) = get(dir.path(), true, &format!("{url}/q"));
    result.unwrap();
    assert_eq!(fs::read(dir.path().join("data/quebec-latest.osm.pbf")).unwrap(), vec![9u8; 1_500_000]);
    assert!(text.contains("PASS extract") && text.contains("2 MB"), "{text}");
    assert!(!text.contains("kept"), "{text}");
}

#[test]
fn a_missing_extract_is_downloaded_with_progress() {
    let dir = tempfile::tempdir().unwrap();
    let (url, _) = serve(|_| Reply::Body { status: 200, body: vec![3u8; 3_000_000], content_length: Some(3_000_000) });
    let (result, text) = get(dir.path(), false, &format!("{url}/q"));
    result.unwrap();
    assert_eq!(fs::metadata(dir.path().join("data/quebec-latest.osm.pbf")).unwrap().len(), 3_000_000);
    assert!(text.contains("1 of 3 MB") || text.contains("2 of 3 MB"), "{text}");
    assert!(text.lines().any(|l| l.starts_with("PASS extract") && l.contains(" 3 MB") && !l.contains("of")), "{text}");
}

#[test]
fn the_whole_pipeline_runs_in_order_against_fake_tools() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("data")).unwrap();
    fs::write(root.join("data/quebec-latest.osm.pbf"), b"x").unwrap();
    let osmium = fake_tool(
        root,
        "osmium",
        // the import needs real OSM data: osmium's merge writes a small extract of the Plateau as the roads
        &format!(
            r#"if [ "$1" = merge ]; then for a; do if [ "$before" = -o ]; then cp '{}' "$a"; fi; before="$a"; done; fi"#,
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/e2e/fixtures/plateau.osm.pbf").display()
        ),
    );
    let job = job(root, osmium.to_str().unwrap());
    let (progress, sink) = quiet_progress(prepare::steps(&job), root);
    prepare::run_job(&progress, &job).unwrap();
    progress.close();
    let text = sink.text();

    let data = root.join("unpacked");
    let unpacked = archive::unpack(&job.archive, &data).unwrap();
    let index: serde_json::Value = serde_json::from_slice(&fs::read(job.metro.join("index.json")).unwrap()).unwrap();
    let listed: Vec<&str> = index["tiles"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
    assert!(!listed.is_empty());
    assert_eq!(unpacked.tiles, listed.len());
    for name in listed {
        let file = format!("{name}.json");
        assert_eq!(fs::read(data.join("montreal/metro").join(&file)).unwrap(), fs::read(job.metro.join(&file)).unwrap());
    }
    assert_eq!(fs::read(data.join("montreal/metro/index.json")).unwrap(), fs::read(job.metro.join("index.json")).unwrap());
    let mut tar = tar::Archive::new(fs::File::open(&job.archive).unwrap());
    let mut first = tar.entries().unwrap().next().unwrap().unwrap();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut first, &mut bytes).unwrap();
    let header = read_index(&bytes).unwrap().header;
    assert_eq!(header.source, "quebec-latest.osm.pbf");
    assert_eq!((header.grid.nx, header.grid.ny), (51, 34));

    let passes: Vec<_> = text.lines().filter(|l| l.starts_with("PASS ")).map(|l| l.split(' ').nth(1).unwrap().to_string()).collect();
    let groups: Vec<_> = prepare::steps(&job).iter().map(|s| s.group.to_string()).collect();
    assert_eq!(passes.len(), 9, "{text}");
    assert_eq!(passes, groups, "{text}");
    let subjects: Vec<_> = text.lines().filter(|l| l.starts_with("PASS ")).map(|l| l.split(' ').nth(2).unwrap().to_string()).collect();
    assert_eq!(subjects.first().map(String::as_str), Some("quebec-latest.osm.pbf"));
    assert!(subjects.last().unwrap().starts_with("montreal.citymodel"), "{text}");
}

#[test]
fn a_failed_step_stops_the_pipeline_before_pack() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("data")).unwrap();
    fs::write(root.join("data/quebec-latest.osm.pbf"), b"x").unwrap();
    // osmium fails, so the road tiles cannot be made.
    let osmium = fake_tool(root, "osmium", "echo boom >&2; exit 1");
    let job = job(root, osmium.to_str().unwrap());
    let (progress, sink) = quiet_progress(prepare::steps(&job), root);
    let result = prepare::run_job(&progress, &job);
    progress.close();
    let text = sink.text();
    assert!(result.is_err(), "{text}");
    assert!(!job.archive.exists(), "an archive was written after a failed step");
    assert!(!text.contains("PASS pack"), "{text}");
}
