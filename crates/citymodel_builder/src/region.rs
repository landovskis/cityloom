//! The `places` command: a region's extract (downloaded if it is not kept), the osmium steps that keep its roads and
//! the places inside its boundary, and `places::make`, in `data/<region>`. A region is one file, `regions/<id>.toml`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;

use crate::archive::is_area;
use crate::city;
use crate::commands;
use crate::metro_index::Grid;
use crate::places::{self, KINDS, Position};
use crate::prepare::get_extract;
use crate::progress::{Progress, Spec, StepError, exit_on_ctrl_c, thousands};
use crate::replication::replication_time;
use crate::tiles;

/// The folder of the regions' configs, under the repository's root.
const REGIONS: &str = "regions";

/// A region as its file gives it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    /// The file's name, and the folder of its places in `data/`.
    pub id: String,
    pub extract_url: String,
    /// The OpenStreetMap relation of its boundary: a place outside it is not listed.
    pub boundary: u64,
}

/// The region `id` of `root/regions`, checked.
fn load(root: &Path, id: &str) -> Result<Region, String> {
    let ids = city::configs(&root.join(REGIONS));
    // compared with the files' names, never joined into a path before
    if !ids.iter().any(|known| known == id) {
        let listed = if ids.is_empty() { format!("{REGIONS}/ holds no region") } else { format!("known regions: {}", ids.join(", ")) };
        return Err(format!("no region \"{id}\" in {REGIONS}/ ({listed})"));
    }
    let path = root.join(REGIONS).join(format!("{id}.toml"));
    let said = |reason: String| format!("{}: {reason}", path.display());
    let text = fs::read_to_string(&path).map_err(|e| said(format!("cannot be read: {e}")))?;
    let region: Region = toml::from_str(&text).map_err(|e| said(e.to_string().trim_end().to_string()))?;
    if region.id != id || !is_area(&region.id) {
        return Err(said(format!("id: must be the file's name, \"{id}\", in lower-case letters, digits and hyphens")));
    }
    if let Some(fault) = city::url_fault(&region.extract_url) {
        return Err(said(format!("extract_url: {fault}")));
    }
    Ok(region)
}

/// Everything `run_job` touches, so a test points the tools and the folders at temporary ones.
pub struct PlacesJob {
    pub region: Region,
    pub extract: PathBuf,
    pub refresh: bool,
    pub osmium: String,
    /// osmium's intermediate files.
    pub work: PathBuf,
    /// The folder of the list of places and the cuts.
    pub out: PathBuf,
    /// The pre-built cities' grids, by id: a place in one has no cut.
    pub grids: Vec<(String, Grid)>,
}

/// The job the command line asks for, with the region's paths under `root`; nothing is downloaded or written.
pub fn job(root: &Path, region: &str, extract: Option<PathBuf>, refresh: bool) -> Result<PlacesJob, String> {
    let region = load(root, region)?;
    let grids = city::known(root).into_iter().map(|id| city::load(root, &id).map(|city| (id, city.grid.grid()))).collect::<Result<_, _>>()?;
    let data = root.join("data");
    let extract = extract.map_or_else(|| data.join(city::last_segment(&region.extract_url)), |given| commands::absolute(&given));
    Ok(PlacesJob { extract, refresh, osmium: "osmium".into(), work: data.join("places-work").join(&region.id), out: data.join(&region.id), grids, region })
}

/// What the run does, in order.
pub fn steps(job: &PlacesJob) -> Vec<Spec> {
    let spec = |key, group, subject: &str| Spec { key, group, subject: subject.to_string() };
    let name = job.extract.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut steps = vec![spec("extract", "extract", &name)];
    steps.extend(tiles::road_steps());
    steps.extend([
        spec("boundary", "places", "boundary"),
        spec("names", "places", "named places"),
        spec("inside", "places", "inside the boundary"),
        spec("cuts", "places", "list and cuts"),
    ]);
    steps
}

/// A time in Unix seconds as its day, `YYYY-MM-DD`.
fn day(seconds: i64) -> String {
    // civil from days (H. Hinnant)
    let days = seconds.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn remove(folder: &Path) -> std::io::Result<()> {
    if folder.exists() { fs::remove_dir_all(folder) } else { Ok(()) }
}

/// Puts the folder `new` in `out`'s place; on an error `out` is as it was.
fn replace(new: &Path, out: &Path) -> std::io::Result<()> {
    let old = out.with_extension("old");
    let kept = out.exists();
    if kept {
        remove(&old)?;
        fs::rename(out, &old)?;
    }
    if let Err(error) = fs::rename(new, out) {
        if kept {
            fs::rename(&old, out)?;
        }
        return Err(error);
    }
    // the new folder is in place, so the run has not failed; the next one removes what is left
    let _ = remove(&old);
    Ok(())
}

fn read(path: &Path) -> Result<Vec<u8>, StepError> {
    fs::read(path).map_err(|e| StepError::new([format!("cannot read {}: {e}", path.display())]))
}

/// The whole pipeline through `p`, whose steps are `steps(job)`. `job.out` is replaced only once everything is made.
pub fn run_job(p: &Progress, job: &PlacesJob) -> Result<(), StepError> {
    let osmium = &job.osmium;
    // the date is the original extract's: the files osmium filters from it carry none
    let data = p.step("extract", |ctx| {
        get_extract(ctx, &job.extract, job.refresh, &job.region.extract_url)?;
        let time = replication_time(&job.extract, osmium).map_err(|e| StepError::new([e]))?;
        let time = time.ok_or_else(|| StepError::new([format!("{} has no replication time, which dates the places", job.extract.display())]))?;
        fs::create_dir_all(&job.work)?;
        Ok(day(time))
    })?;
    let roads = tiles::keep_roads(p, osmium, &job.extract, &job.work)?;
    let (boundary, named, inside) = (job.work.join("boundary.osm.pbf"), job.work.join("named.osm.pbf"), job.work.join("places.osm.pbf"));
    let overwrite = "--overwrite";
    p.step("boundary", |s| {
        let relation = format!("r{}", job.region.boundary);
        s.run(tiles::command(osmium, &[&"getid", &"-r", &"-t", &job.extract, &relation, &"-o", &boundary, &overwrite]))
    })?;
    p.step("names", |s| {
        let kinds = format!("n/place={}", KINDS.join(","));
        s.run(tiles::command(osmium, &[&"tags-filter", &job.extract, &kinds, &"-R", &"-o", &named, &overwrite]))
    })?;
    p.step("inside", |s| s.run(tiles::command(osmium, &[&"extract", &"-p", &boundary, &named, &"-o", &inside, &overwrite])))?;
    p.step("cuts", |s| {
        let partial = job.out.with_extension("partial");
        // what a stopped run left
        remove(&partial)?;
        let listed = places::make_part(&read(&roads)?, &read(&inside)?, "QC", &job.grids, &partial.join("cuts")).map_err(|e| StepError::new([e]))?;
        let list = places::write_list(listed, &data, &partial).map_err(|e| StepError::new([e]))?;
        replace(&partial, &job.out)?;
        let cuts: BTreeSet<String> = list.places.iter().filter(|p| p.city.is_none()).filter_map(|p| Position::of(p.lat, p.lon)).map(|at| at.file()).collect();
        s.update(None, Some(&format!("{} places, {} cuts, data of {data}", thousands(list.places.len()), thousands(cuts.len()))), None);
        Ok(())
    })
}

/// The command in the repository, under a display on stderr. A region or a city that cannot be had is said before
/// anything is shown, downloaded or written. The error is the exit code.
pub fn run(region: &str, extract: Option<PathBuf>, refresh: bool) -> Result<(), i32> {
    let root = commands::repo_root();
    let job = job(&root, region, extract, refresh).map_err(|error| {
        eprintln!("{error}");
        1
    })?;
    let progress = Arc::new(Progress::stderr(steps(&job), root.join("data/logs"), root));
    exit_on_ctrl_c(&progress).expect("the Ctrl-C handler");
    let result = run_job(&progress, &job);
    progress.close();
    result.map_err(|_| 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replication::parse_timestamp;

    /// A folder of places with one file in it.
    fn folder(at: &Path, file: &str) {
        fs::create_dir_all(at).unwrap();
        fs::write(at.join(file), "x").unwrap();
    }

    #[test]
    fn the_last_folder_is_put_back_when_the_new_one_cannot_take_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("testland");
        folder(&out, "old");
        // there is no new folder to rename
        assert!(replace(&dir.path().join("testland.partial"), &out).is_err());
        assert!(out.join("old").is_file());
        assert!(!dir.path().join("testland.old").exists());
    }

    #[test]
    fn an_old_folder_that_cannot_be_removed_does_not_fail_the_run() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (new, out) = (dir.path().join("testland.partial"), dir.path().join("testland"));
        folder(&new, "new");
        folder(&out.join("locked"), "old");
        let mode = |at: &Path, mode| fs::set_permissions(at, fs::Permissions::from_mode(mode));
        mode(&out.join("locked"), 0o500).unwrap();
        let replaced = replace(&new, &out);
        // so that the folder can be removed after; running as root, it was removed already, with nothing to refuse
        let _ = mode(&dir.path().join("testland.old/locked"), 0o700);
        replaced.unwrap();
        assert!(out.join("new").is_file());
    }

    #[test]
    fn a_time_is_written_as_its_day() {
        for (time, date) in [
            ("1970-01-01T00:00:00Z", "1970-01-01"),
            ("2024-02-29T23:59:59Z", "2024-02-29"),
            ("2026-04-23T20:21:08Z", "2026-04-23"),
            ("2026-12-31T23:59:59Z", "2026-12-31"),
            ("2027-01-01T00:00:00Z", "2027-01-01"),
        ] {
            assert_eq!(day(parse_timestamp(time).unwrap()), date);
        }
    }
}
