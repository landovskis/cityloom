//! The `places` command: for each province of a region, its extract (downloaded if it is not kept) and the osmium
//! steps that keep its roads and the places inside its areas; then `places::make_part` for each and one list, in
//! `data/<region>`. A region is one file, `regions/<id>.toml`, and the boundary file it names.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::archive::is_area;
use crate::city;
use crate::commands;
use crate::metro_index::Grid;
use crate::places::{self, KINDS, Place, Places, Position};
use crate::prepare::get_extract;
use crate::progress::{Progress, Spec, StepError, exit_on_ctrl_c_current, thousands};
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
    /// The GeoJSON file beside it of the areas whose places are listed, each with its province's `pruid`.
    pub boundaries: String,
    pub province: Vec<Province>,
}

/// A province with areas, read from an extract of its own.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Province {
    /// Its postal abbreviation, which each of its places is listed with.
    pub code: String,
    /// Its code in the boundary file.
    pub pruid: String,
    pub extract_url: String,
}

impl Province {
    fn extract_name(&self) -> &str {
        city::last_segment(&self.extract_url)
    }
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
    if region.province.is_empty() {
        return Err(said("province: there is none".to_string()));
    }
    for province in &region.province {
        // the code names a folder
        if province.code.len() != 2 || !province.code.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(said(format!("code: \"{}\" is not two capital letters", province.code)));
        }
        if let Some(fault) = city::url_fault(&province.extract_url) {
            return Err(said(format!("extract_url of {}: {fault}", province.code)));
        }
    }
    Ok(region)
}

/// The areas of the province `pruid` as one `Feature`, all their polygons in it: of a collection osmium reads only the
/// first. None when the file has no area of it.
fn areas_of(boundaries: &Value, pruid: &str) -> Option<Value> {
    let mut polygons = Vec::new();
    for feature in boundaries["features"].as_array()? {
        if feature["properties"]["pruid"] != pruid {
            continue;
        }
        let geometry = &feature["geometry"];
        match geometry["type"].as_str()? {
            "Polygon" => polygons.push(geometry["coordinates"].clone()),
            "MultiPolygon" => polygons.extend(geometry["coordinates"].as_array()?.iter().cloned()),
            _ => return None,
        }
    }
    (!polygons.is_empty()).then(|| json!({"type": "Feature", "properties": {}, "geometry": {"type": "MultiPolygon", "coordinates": polygons}}))
}

/// Everything `run_job` touches, so a test points the tools and the folders at temporary ones.
pub struct PlacesJob {
    pub region: Region,
    /// Each province's areas, as osmium reads them, in the region's order.
    areas: Vec<Value>,
    pub refresh: bool,
    /// Delete each extract once its province is read, but those a city is made from.
    pub discard_extracts: bool,
    pub osmium: String,
    /// The folder of the extracts.
    pub data: PathBuf,
    /// osmium's intermediate files, a folder for each province.
    pub work: PathBuf,
    /// The folder of the list of places and the cuts.
    pub out: PathBuf,
    /// The pre-built cities' grids, by id: a place in one has no cut.
    pub grids: Vec<(String, Grid)>,
    /// The file names of the cities' extracts.
    cities_extracts: BTreeSet<String>,
}

/// The job the command line asks for, with the region's paths under `root`; nothing is downloaded or written.
pub fn job(root: &Path, region: &str, refresh: bool, discard_extracts: bool) -> Result<PlacesJob, String> {
    let region = load(root, region)?;
    let cities = city::known(root).into_iter().map(|id| city::load(root, &id).map(|city| (id, city))).collect::<Result<Vec<_>, _>>()?;
    let cities_extracts = cities.iter().map(|(_, city)| city.extract_name().to_string()).collect();
    let grids = cities.into_iter().map(|(id, city)| (id, city.grid.grid())).collect();
    let path = root.join(REGIONS).join(&region.boundaries);
    let said = |reason: String| format!("{}: {reason}", path.display());
    let boundaries: Value = fs::read(&path).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())).map_err(said)?;
    let areas = region
        .province
        .iter()
        .map(|p| areas_of(&boundaries, &p.pruid).ok_or_else(|| format!("province {}: {} has no area with pruid \"{}\"", p.code, region.boundaries, p.pruid)))
        .collect::<Result<_, _>>()?;
    let data = root.join("data");
    let work = data.join("places-work").join(&region.id);
    let out = data.join(&region.id);
    Ok(PlacesJob { areas, refresh, discard_extracts, osmium: "osmium".into(), data, work, out, grids, cities_extracts, region })
}

/// What one province's part of the run does, in order.
pub fn steps(job: &PlacesJob, province: &Province) -> Vec<Spec> {
    let spec = |key, group, subject: &str| Spec { key, group, subject: subject.to_string() };
    let mut steps = vec![spec("extract", "extract", province.extract_name())];
    steps.extend(tiles::road_steps());
    let areas = format!("inside {}'s areas", province.code);
    steps.extend([
        spec("names", "places", "named places"),
        spec("inside", "places", &areas),
        spec("cuts", "places", &format!("cuts of {} ({} of {})", province.code, job.position(province), job.region.province.len())),
    ]);
    steps
}

impl PlacesJob {
    /// The province's place in the run, from 1.
    fn position(&self, province: &Province) -> usize {
        self.region.province.iter().position(|p| p.code == province.code).map_or(0, |at| at + 1)
    }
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

/// One province's steps through `p` (`steps`): its places, with their cuts written in `cuts`, and the date of its data.
fn run_province(p: &Progress, job: &PlacesJob, province: &Province, areas: &Value, cuts: &Path) -> Result<(String, Vec<Place>), StepError> {
    let osmium = &job.osmium;
    let extract = job.data.join(province.extract_name());
    let work = job.work.join(&province.code);
    // the date is the original extract's: the files osmium filters from it carry none
    let date = p.step("extract", |ctx| {
        get_extract(ctx, &extract, job.refresh, &province.extract_url)?;
        let time = replication_time(&extract, osmium).map_err(|e| StepError::new([e]))?;
        let time = time.ok_or_else(|| StepError::new([format!("{} has no replication time, which dates the places", extract.display())]))?;
        fs::create_dir_all(&work)?;
        Ok(day(time))
    })?;
    let roads = tiles::keep_roads(p, osmium, &extract, &work)?;
    let (boundary, named, inside) = (work.join("boundary.geojson"), work.join("named.osm.pbf"), work.join("places.osm.pbf"));
    let overwrite = "--overwrite";
    p.step("names", |s| {
        let kinds = format!("n/place={}", KINDS.join(","));
        s.run(tiles::command(osmium, &[&"tags-filter", &extract, &kinds, &"-R", &"-o", &named, &overwrite]))
    })?;
    p.step("inside", |s| {
        fs::write(&boundary, areas.to_string())?;
        s.run(tiles::command(osmium, &[&"extract", &"-p", &boundary, &named, &"-o", &inside, &overwrite]))
    })?;
    let listed = p.step("cuts", |s| {
        let listed = places::make_part(&read(&roads)?, &read(&inside)?, &province.code, &job.grids, cuts).map_err(|e| StepError::new([e]))?;
        s.update(None, Some(&format!("{} places, data of {date}", thousands(listed.len()))), None);
        Ok(listed)
    })?;
    if job.discard_extracts && !job.cities_extracts.contains(province.extract_name()) {
        fs::remove_file(&extract)?;
    }
    Ok((date, listed))
}

/// The whole pipeline, each province through the `Progress` that `progress` gives for it. `job.out` is replaced only
/// once everything is made. The list's date is the oldest of the extracts'.
pub fn run_job(job: &PlacesJob, mut progress: impl FnMut(&Province) -> Arc<Progress>) -> Result<Places, StepError> {
    let partial = job.out.with_extension("partial");
    // what a stopped run left
    remove(&partial)?;
    let cuts = partial.join("cuts");
    let (mut listed, mut date): (Vec<Place>, Option<String>) = (Vec::new(), None);
    for (province, areas) in job.region.province.iter().zip(&job.areas) {
        let display = progress(province);
        let part = run_province(&display, job, province, areas, &cuts);
        display.close();
        let (of, part) = part?;
        listed.extend(part);
        // written `YYYY-MM-DD`, so the least is the oldest
        date = Some(match date {
            Some(date) => date.min(of),
            None => of,
        });
    }
    let date = date.ok_or_else(|| StepError::new(["the region has no province"]))?;
    let list = places::write_list(listed, &date, &partial).map_err(|e| StepError::new([e]))?;
    replace(&partial, &job.out)?;
    Ok(list)
}

/// The command in the repository, under a display on stderr for each province. A region or a city that cannot be had
/// is said before anything is shown, downloaded or written. The error is the exit code.
pub fn run(region: &str, refresh: bool, discard_extracts: bool) -> Result<(), i32> {
    let root = commands::repo_root();
    let job = job(&root, region, refresh, discard_extracts).map_err(|error| {
        eprintln!("{error}");
        1
    })?;
    let display = |province: &Province| {
        let logs = root.join("data/logs").join(&province.code);
        Arc::new(Progress::stderr(steps(&job, province), logs, root.clone()))
    };
    // one handler for the run, told which province's display to close
    let current = Arc::new(Mutex::new(None));
    exit_on_ctrl_c_current(&current).expect("the Ctrl-C handler");
    let list = run_job(&job, |province| {
        let progress = display(province);
        *current.lock().unwrap() = Some(Arc::clone(&progress));
        progress
    })
    .map_err(|_| 1)?;
    let cuts: BTreeSet<String> = list.places.iter().filter(|p| p.city.is_none()).filter_map(|p| Position::of(p.lat, p.lon)).map(|at| at.file()).collect();
    eprintln!("{} places, {} cuts, data of {}", thousands(list.places.len()), thousands(cuts.len()), list.data);
    Ok(())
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
