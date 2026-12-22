//! The folder that `save` fills and `check` reads: for each OpenStreetMap file a copy of it and, beside it, the network
//! the importer made of it. With the data itself in it, a snapshot stays good when the file it came from is gone.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use cityloom_model::Network;
use citymodel_builder::importer::import;

use crate::diff::{self, Report};
use crate::keys;

/// What `check` found of one file: how the importer makes it now, or why it cannot.
pub type Checked = (String, Result<Report, String>);

/// Keeps what the importer makes now of `inputs` (OSM XML or PBF files, and folders of them) in `folder`, and gives the
/// names they have there. `folder` must be new or empty: what it held is what later imports are compared with.
/// Nothing is written unless every file is imported.
pub fn save(folder: &Path, inputs: &[PathBuf]) -> Result<Vec<String>, String> {
    if folder.exists() && !files_under(folder)?.is_empty() {
        return Err(format!("{} is not empty: a snapshot is not written over", folder.display()));
    }
    let mut made = Vec::new();
    for (name, file) in osm_files(inputs)? {
        let osm = read(&file)?;
        let network = import(&osm).map_err(|e| format!("cannot import {}: {e}", file.display()))?;
        let json = serde_json::to_vec(&network).map_err(|e| format!("cannot write the network of {}: {e}", file.display()))?;
        made.push((name, osm, json));
    }
    fs::create_dir_all(folder).map_err(|e| format!("cannot make {}: {e}", folder.display()))?;
    for (name, osm, json) in &made {
        write(&folder.join(name), osm)?;
        write(&folder.join(format!("{name}.json")), json)?;
    }
    Ok(made.into_iter().map(|(name, ..)| name).collect())
}

/// The OSM files `inputs` are or hold, by the names they are kept under.
fn osm_files(inputs: &[PathBuf]) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut found: BTreeMap<String, PathBuf> = BTreeMap::new();
    for input in inputs {
        if input.is_file() && !is_osm(input) {
            return Err(format!("{} is no OpenStreetMap file (.osm or .osm.pbf)", input.display()));
        }
        for file in files_under(input)?.into_iter().filter(|f| is_osm(f)) {
            let name = name_in(input, &file);
            if let Some(other) = found.insert(name.clone(), file.clone()) {
                return Err(format!("{} and {} would both be kept as {name}", other.display(), file.display()));
            }
        }
    }
    if found.is_empty() {
        return Err("no OpenStreetMap file (.osm or .osm.pbf) to import".into());
    }
    Ok(found)
}

/// Imports each file of the snapshot in `folder` again and compares: the networks, then the keys of their edits.
pub fn check(folder: &Path, tolerance_m: f64) -> Result<Vec<Checked>, String> {
    let names: BTreeSet<String> =
        files_under(folder)?.iter().map(|f| name_in(folder, f)).map(|n| n.strip_suffix(".json").map_or(n.clone(), str::to_string)).collect();
    if names.is_empty() {
        return Err(format!("no snapshot in {}", folder.display()));
    }
    Ok(names.into_iter().map(|name| (name.clone(), check_one(folder, &name, tolerance_m))).collect())
}

fn check_one(folder: &Path, name: &str, tolerance_m: f64) -> Result<Report, String> {
    let before: Network = serde_json::from_slice(&read(&folder.join(format!("{name}.json")))?).map_err(|e| format!("its network cannot be read: {e}"))?;
    let after = import(&read(&folder.join(name))?).map_err(|e| format!("it cannot be imported: {e}"))?;
    let mut report = diff::compare(&before, &after, tolerance_m);
    report.differences.extend(keys::differences(&before, &after));
    Ok(report)
}

/// The files under `path`, in order; `path` itself when it is a file.
fn files_under(path: &Path) -> Result<Vec<PathBuf>, String> {
    let told = |e: std::io::Error| format!("cannot read {}: {e}", path.display());
    if !fs::metadata(path).map_err(told)?.is_dir() {
        return Ok(vec![path.to_path_buf()]);
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(path).map_err(told)?.map(|e| e.map(|e| e.path())).collect::<Result<_, _>>().map_err(told)?;
    entries.sort();
    Ok(entries.iter().map(|e| files_under(e)).collect::<Result<Vec<_>, _>>()?.concat())
}

fn is_osm(file: &Path) -> bool {
    let name = file.to_string_lossy();
    name.ends_with(".osm") || name.ends_with(".osm.pbf")
}

/// The name a file has in a snapshot: its path from the folder it was found in, `leeds/input.osm` being
/// `leeds-input.osm`; its own name when it was given itself.
fn name_in(root: &Path, file: &Path) -> String {
    let path = file.strip_prefix(root).ok().filter(|p| !p.as_os_str().is_empty()).or(file.file_name().map(Path::new)).unwrap_or(file);
    path.iter().map(|part| part.to_string_lossy()).collect::<Vec<_>>().join("-")
}

fn read(file: &Path) -> Result<Vec<u8>, String> {
    fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))
}

fn write(file: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(file, bytes).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::Kind;

    const TOLERANCE_M: f64 = 0.01;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/importer")
    }

    #[test]
    fn what_was_just_saved_does_not_differ() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("snapshot");
        let saved = save(&folder, &[fixtures().join("crossing.osm"), fixtures().join("boulevard.osm")]).unwrap();
        assert_eq!(saved, ["boulevard.osm", "crossing.osm"]);
        let checked = check(&folder, TOLERANCE_M).unwrap();
        assert_eq!(checked.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["boulevard.osm", "crossing.osm"]);
        for (name, report) in checked {
            let report = report.unwrap();
            assert_eq!((report.differences, report.farthest_m), (vec![], 0.0), "{name}");
        }
    }

    #[test]
    fn a_network_made_otherwise_is_told_with_the_keys_it_loses() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &[fixtures().join("crossing.osm")]).unwrap();
        // the importer makes one street fewer than it did: here, the snapshot has one it never made
        let kept = dir.path().join("crossing.osm.json");
        let mut network: cityloom_model::Network = serde_json::from_slice(&fs::read(&kept).unwrap()).unwrap();
        network.roads[0].provenance.refs = vec![cityloom_model::WayRef::new(987).into()];
        fs::write(&kept, serde_json::to_vec(&network).unwrap()).unwrap();
        let (_, report) = check(dir.path(), TOLERANCE_M).unwrap().remove(0);
        let kinds: Vec<Kind> = report.unwrap().differences.iter().map(|d| d.kind).collect();
        assert!([Kind::RoadMissing, Kind::RoadAdded, Kind::KeyLost, Kind::KeyGained].iter().all(|k| kinds.contains(k)), "{kinds:?}");
    }

    #[test]
    fn a_folder_gives_every_osm_file_under_it_named_by_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let areas = dir.path().join("areas");
        for area in ["leeds", "tempe"] {
            fs::create_dir_all(areas.join(area)).unwrap();
            fs::copy(fixtures().join("crossing.osm"), areas.join(area).join("input.osm")).unwrap();
            fs::write(areas.join(area).join("geometry.json"), "{}").unwrap();
        }
        let folder = dir.path().join("snapshot");
        assert_eq!(save(&folder, &[areas]).unwrap(), ["leeds-input.osm", "tempe-input.osm"]);
    }

    #[test]
    fn a_snapshot_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("old.osm.json"), "{}").unwrap();
        let refused = save(dir.path(), &[fixtures().join("crossing.osm")]).unwrap_err();
        assert!(refused.contains("is not empty"), "{refused}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn two_files_of_one_name_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("crossing.osm");
        fs::copy(fixtures().join("crossing.osm"), &other).unwrap();
        let folder = dir.path().join("snapshot");
        let refused = save(&folder, &[fixtures().join("crossing.osm"), other]).unwrap_err();
        assert!(refused.contains("crossing.osm"), "{refused}");
        assert!(!folder.exists());
    }

    #[test]
    fn nothing_to_save_or_to_check_is_an_error_and_not_a_pass() {
        let dir = tempfile::tempdir().unwrap();
        assert!(save(&dir.path().join("snapshot"), &[dir.path().to_path_buf()]).unwrap_err().contains("no OpenStreetMap file"));
        assert!(check(dir.path(), TOLERANCE_M).unwrap_err().contains("no snapshot"));
        assert!(check(&dir.path().join("none"), TOLERANCE_M).is_err());
    }

    #[test]
    fn a_file_the_importer_cannot_read_any_more_is_told_and_the_others_are_checked() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &[fixtures().join("crossing.osm"), fixtures().join("boulevard.osm")]).unwrap();
        fs::write(dir.path().join("boulevard.osm"), "not a map").unwrap();
        let checked = check(dir.path(), TOLERANCE_M).unwrap();
        assert!(checked[0].1.is_err() && checked[1].1.is_ok());
    }

    #[test]
    fn a_file_the_importer_cannot_read_is_not_saved() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad.osm");
        fs::write(&bad, "not a map").unwrap();
        assert!(save(&dir.path().join("snapshot"), &[bad]).unwrap_err().contains("bad.osm"));
    }

    #[test]
    fn a_file_named_that_is_no_osm_file_is_refused_and_not_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("area.txt");
        fs::write(&other, "").unwrap();
        let refused = save(&dir.path().join("snapshot"), &[fixtures().join("crossing.osm"), other]).unwrap_err();
        assert!(refused.contains("area.txt"), "{refused}");
    }

    #[test]
    fn a_pbf_file_is_kept_and_checked_like_an_xml_one() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("snapshot");
        let pbf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/e2e/fixtures/turbo.osm.pbf");
        assert_eq!(save(&folder, &[pbf]).unwrap(), ["turbo.osm.pbf"]);
        assert_eq!(check(&folder, TOLERANCE_M).unwrap().remove(0).1.unwrap().differences, []);
    }
}
