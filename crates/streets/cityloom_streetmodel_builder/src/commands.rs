//! The command line: the commands, their arguments, and `pack`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use cityloom_streetsmodel::NetworkTile;
use cityloom_transitmodel::{BusRoutes, TransitTile};
use clap::{Args, Parser, Subcommand};

use crate::archive::{self, PackInputs};
use crate::city::{self, City};
use crate::metro_index::Grid;
use crate::prepare::{self, PrepareArgs};
use crate::progress::{Progress, Spec, StepError, exit_on_ctrl_c, megabytes};
use crate::region;
use crate::replication::replication_time;
use crate::tiles::{self, Extract, TilesJob};

#[derive(Parser, Debug)]
#[command(name = "cityloom_streetmodel_builder", about = "Prepares CityLoom's area data: tiles and the .citymodel archive")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Download a city's extract if needed, make its network tiles and pack its archive.
    Prepare {
        /// The city: the name of its config, cities/<city>.toml (without one, the known cities are listed).
        city: Option<String>,
        /// The extract to read instead of the city's (data/<its file name>).
        #[arg(long)]
        extract: Option<PathBuf>,
        /// Download a newer extract.
        #[arg(long)]
        refresh: bool,
    },
    /// Make a region's list of places and the roads near each, in data/<region>.
    Places {
        /// The region: the name of its config, regions/<region>.toml.
        region: String,
        /// Download newer extracts.
        #[arg(long)]
        refresh: bool,
        /// Delete each province's extract once it is read, but those a city is made from.
        #[arg(long)]
        discard_extracts: bool,
    },
    /// Keep a city's roads from its extract, import them and cut the network into its tiles.
    Tiles {
        /// The city: the name of its config, cities/<city>.toml.
        city: String,
        /// The folder of osmium's intermediate files (data/metro-work/<city> by default).
        workdir: Option<PathBuf>,
        /// The extract to read instead of the city's (data/<its file name>).
        #[arg(long)]
        extract: Option<PathBuf>,
        /// The tiles' folder (the city's in web/data by default).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Pack the network tiles into a .citymodel archive.
    Pack(PackArgs),
    /// Import a whole OSM file (XML or PBF) and write it as one network tile, in the data's own frame: a fixture.
    Fixture { input: PathBuf, out: PathBuf },
    /// Import an OSM file (XML or PBF) and write its street network as JSON, to look at what the importer makes of it.
    Import { input: PathBuf, out: PathBuf },
}

/// What `pack` was asked. With a city, each flag not given is the city's; without one, `--area`, `--out`, `--metro`
/// and `--source` must all be given.
#[derive(Args, Debug)]
pub struct PackArgs {
    /// The city: the name of its config, cities/<city>.toml.
    pub city: Option<String>,
    /// The archive's area name (the city's id by default).
    #[arg(long)]
    pub area: Option<String>,
    /// The archive (data/<city>.citymodel by default).
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// The tiles' folder (the city's in web/data by default).
    #[arg(long)]
    pub metro: Option<PathBuf>,
    /// The extract's name, as the archive keeps it (the city's extract's file name by default).
    #[arg(long)]
    pub source: Option<String>,
    /// The extract's replication time, Unix seconds.
    #[arg(long, default_value_t = 0)]
    pub source_time: i64,
    /// When the archive is made, Unix seconds (now by default).
    #[arg(long)]
    pub created: Option<i64>,
}

/// The extract's replication time, asked of osmium; 0 when it cannot be had.
pub fn source_time(extract: &Path, osmium: &str) -> i64 {
    replication_time(extract, osmium).ok().flatten().unwrap_or(0)
}

pub fn pack_steps(out: &Path) -> Vec<Spec> {
    let name = out.file_name().and_then(std::ffi::OsStr::to_str).unwrap_or("archive");
    vec![Spec { key: "pack", group: "archive", subject: name.to_string() }]
}

pub struct PackJob {
    pub out: PathBuf,
    pub area: String,
    pub metro: PathBuf,
    pub source: String,
    pub source_time: i64,
    pub created: i64,
    /// The city's grid, which the tiles' `index.json` must be of; without it, the tiles' extent gives the grid's size.
    pub grid: Option<Grid>,
}

/// The job `pack` was asked for; nothing is read but the city's config.
pub fn pack_job(root: &Path, args: PackArgs) -> Result<PackJob, String> {
    let PackArgs { city, area, out, metro, source, source_time, created } = args;
    let created = created.unwrap_or_else(now);
    let Some(id) = city else {
        let missing: Vec<&str> = [("--area", area.is_none()), ("--out", out.is_none()), ("--metro", metro.is_none()), ("--source", source.is_none())]
            .into_iter()
            .filter_map(|(flag, missing)| missing.then_some(flag))
            .collect();
        let (Some(area), Some(out), Some(metro), Some(source)) = (area, out, metro, source) else {
            return Err(format!("pack without a city needs {} ({})", missing.join(", "), city::listed(root)));
        };
        return Ok(PackJob { out: absolute(&out), area, metro: absolute(&metro), source, source_time, created, grid: None });
    };
    let city = city::load(root, &id)?;
    Ok(PackJob {
        out: out.map_or_else(|| city.archive(root), |out| absolute(&out)),
        area: area.unwrap_or_else(|| city.id.clone()),
        metro: metro.map_or_else(|| city.metro(root), |metro| absolute(&metro)),
        source: source.unwrap_or_else(|| city.extract_name().to_string()),
        source_time,
        created,
        grid: Some(city.grid.grid()),
    })
}

/// What `tiles` was asked: the city and the paths it reads and works in.
pub struct TilesRun {
    pub city: City,
    pub source: PathBuf,
    /// The city's further extracts; none when `--extract` names the source.
    pub more: Vec<Extract>,
    pub work: PathBuf,
    /// The folder the tiles are written to.
    pub out: PathBuf,
}

/// What `tiles <city>` reads, works in and writes to: the city's extract, work folder and tiles folder, unless given.
pub fn tiles_run(root: &Path, city: &str, extract: Option<PathBuf>, workdir: Option<PathBuf>, out: Option<PathBuf>) -> Result<TilesRun, String> {
    let city = city::load(root, city)?;
    let more = if extract.is_some() { Vec::new() } else { city.more_extracts(root) };
    let source = extract.map_or_else(|| city.extract(root), |extract| absolute(&extract));
    let work = workdir.map_or_else(|| city.work(root), |work| absolute(&work));
    let out = out.map_or_else(|| city.metro(root), |out| absolute(&out));
    Ok(TilesRun { city, source, more, work, out })
}

fn fail(line: impl Into<String>) -> StepError {
    StepError::new([line.into()])
}

fn tile_name(name: &str) -> Option<(u16, u16)> {
    let (x, y) = name.split_once('_')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

fn number(index: &serde_json::Value, key: &str) -> Result<f64, StepError> {
    index[key].as_f64().ok_or_else(|| fail(format!("index.json has no number {key:?}")))
}

/// The city's grid, and each network tile with its cell.
type Inputs = (Grid, Vec<(u16, u16, PathBuf)>);

/// The pieces of `run_pack` that read the folders: the grid, the network tiles.
fn read_inputs(job: &PackJob) -> Result<Inputs, StepError> {
    let index_path = job.metro.join("index.json");
    let text = fs::read_to_string(&index_path).map_err(|e| fail(format!("cannot read {}: {e}", index_path.display())))?;
    let index: serde_json::Value = serde_json::from_str(&text).map_err(|e| fail(format!("{} is not JSON: {e}", index_path.display())))?;
    let listed: Vec<String> = index["tiles"]
        .as_array()
        .ok_or_else(|| fail("index.json has no list of tiles"))?
        .iter()
        .map(|t| t.as_str().map(str::to_string).ok_or_else(|| fail("index.json lists a tile that is not a name")))
        .collect::<Result<_, _>>()?;
    let mut on_disk = Vec::new();
    for entry in fs::read_dir(&job.metro).map_err(|e| fail(format!("cannot read {}: {e}", job.metro.display())))? {
        let name = entry.map_err(|e| fail(e.to_string()))?.file_name().to_string_lossy().into_owned();
        if let Some(tile) = name.strip_suffix(".json").filter(|t| *t != "index") {
            on_disk.push(tile.to_string());
        }
    }
    if let Some(tile) = listed.iter().find(|t| !on_disk.contains(t)) {
        return Err(fail(format!("tile {tile} is listed in index.json and {tile}.json is not in {}", job.metro.display())));
    }
    if let Some(tile) = on_disk.iter().find(|t| !listed.contains(t)) {
        return Err(fail(format!("tile {tile} is in {} and not listed in index.json", job.metro.display())));
    }
    let mut roads = Vec::new();
    for name in &listed {
        let (x, y) = tile_name(name).ok_or_else(|| fail(format!("{name:?} is not a tile name (x_y)")))?;
        roads.push((x, y, job.metro.join(format!("{name}.json"))));
    }
    roads.sort();
    if roads.is_empty() {
        return Err(fail(format!("no network tiles in {}", job.metro.display())));
    }

    let (lon0, lat0, dlon, dlat) = (number(&index, "lon0")?, number(&index, "lat0")?, number(&index, "dlon")?, number(&index, "dlat")?);
    let grid = match job.grid {
        Some(grid) if (lon0, lat0, dlon, dlat) == (grid.lon0, grid.lat0, grid.dlon, grid.dlat) => grid,
        Some(_) => {
            return Err(fail(format!("{} is the index of another grid's tiles than {}'s; make {}'s tiles first", index_path.display(), job.area, job.area)));
        }
        None => {
            let nx = roads.iter().map(|r| r.0).max().map_or(1, |m| m + 1);
            let ny = roads.iter().map(|r| r.1).max().map_or(1, |m| m + 1);
            Grid { lon0, lat0, dlon, dlat, nx, ny }
        }
    };

    Ok((grid, roads))
}

pub fn run_pack(p: &Progress, job: &PackJob) -> Result<(), StepError> {
    p.step("pack", |ctx| {
        let (grid, roads) = read_inputs(job)?;
        let inputs = PackInputs { area: &job.area, source: &job.source, source_time: job.source_time, created: job.created, grid, networks: &roads };
        let mut shown = u64::MAX;
        let mut report = |done: u64, total: u64| {
            let mb = done / 1_000_000;
            if mb != shown {
                shown = mb;
                let fraction = if total == 0 { 1.0 } else { done as f64 / total as f64 };
                ctx.update(None, Some(&megabytes(done, Some(total))), Some(fraction));
            }
        };
        let members = archive::pack(&inputs, &job.out, &mut report).map_err(|e| fail(e.to_string()))?;
        let size = fs::metadata(&job.out).map(|m| m.len()).unwrap_or(0);
        // The index is a member too.
        ctx.update(None, Some(&format!("{} members, {:.1} MB", members + 1, size as f64 / 1_000_000.0)), Some(1.0));
        Ok(())
    })
}

/// `cityloom_streetmodel_builder fixture`: the whole of `input`, imported, as one `NetworkTile` in compact JSON at `out`.
pub fn fixture(input: &Path, out: &Path) -> Result<(), String> {
    let osm = fs::read(input).map_err(|e| format!("cannot read {}: {e}", input.display()))?;
    let (network, frame, bus_routes) = crate::importer::import_with_routes(&osm).map_err(|e| format!("cannot import {}: {e}", input.display()))?;
    let json =
        serde_json::to_vec(&TransitTile { tile: NetworkTile { frame, network }, bus_routes }).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    fs::write(out, json).map_err(|e| format!("cannot write {}: {e}", out.display()))
}

/// What `import` writes.
#[derive(serde::Serialize)]
struct Imported {
    #[serde(flatten)]
    network: cityloom_streetsmodel::Network,
    #[serde(skip_serializing_if = "BusRoutes::is_empty")]
    bus_routes: BusRoutes,
}

/// `cityloom_streetmodel_builder import`: `input` (OSM XML or PBF), imported, as one `Network`, with its bus routes, in compact JSON
/// at `out`; nothing is written when it cannot be read or imported.
pub fn import(input: &Path, out: &Path) -> Result<(), String> {
    let osm = fs::read(input).map_err(|e| format!("cannot read {}: {e}", input.display()))?;
    let (network, _, bus_routes) = crate::importer::import_with_routes(&osm).map_err(|e| format!("cannot import {}: {e}", input.display()))?;
    let json = serde_json::to_string(&Imported { network, bus_routes }).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    fs::write(out, json).map_err(|e| format!("cannot write {}: {e}", out.display()))
}

/// The repository: the workspace `bazel run` was started in, where the program itself runs in a folder of Bazel's; else
/// the folder above the crate it was built from.
pub(crate) fn repo_root() -> PathBuf {
    repo_root_from(std::env::var_os("BUILD_WORKSPACE_DIRECTORY").map(PathBuf::from))
}

fn repo_root_from(workspace: Option<PathBuf>) -> PathBuf {
    workspace
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).expect("the crate lies in the repository's crates folder").to_path_buf())
}

/// The folder `bazel run` was typed in; none when the program was not started by it, as then it runs there itself.
fn caller_dir_from(working: Option<PathBuf>) -> Option<PathBuf> {
    working.filter(|dir| dir.is_absolute())
}

/// `command` with each path it was given read from `caller`. Every field is named, so that a new path is not missed.
fn from_caller(mut command: Command, caller: Option<&Path>) -> Command {
    let Some(caller) = caller else { return command };
    let join = |path: &mut PathBuf| *path = caller.join(&*path);
    match &mut command {
        Command::Prepare { city: _, extract, refresh: _ } => extract.iter_mut().for_each(join),
        Command::Places { region: _, refresh: _, discard_extracts: _ } => {}
        Command::Tiles { city: _, workdir, extract, out } => [workdir, extract, out].into_iter().flatten().for_each(join),
        Command::Pack(PackArgs { city: _, area: _, out, metro, source: _, source_time: _, created: _ }) => [out, metro].into_iter().flatten().for_each(join),
        Command::Fixture { input, out } | Command::Import { input, out } => [input, out].into_iter().for_each(join),
    }
    command
}

/// An absolute path: a path handed to a tool must not start with `-`.
pub(crate) fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Runs a command; the error is the exit code.
pub fn dispatch(cli: Cli) -> Result<(), i32> {
    let caller = caller_dir_from(std::env::var_os("BUILD_WORKING_DIRECTORY").map(PathBuf::from));
    match from_caller(cli.command, caller.as_deref()) {
        Command::Pack(args) => {
            let root = repo_root();
            let job = pack_job(&root, args).map_err(|error| {
                eprintln!("{error}");
                1
            })?;
            let progress = Arc::new(Progress::stderr(pack_steps(&job.out), root.join("data/logs"), root));
            exit_on_ctrl_c(&progress).expect("the Ctrl-C handler");
            let result = run_pack(&progress, &job);
            progress.close();
            result.map_err(|_| 1)
        }
        Command::Tiles { city, workdir, extract, out } => {
            let root = repo_root();
            let TilesRun { city, source, more, work, out } = tiles_run(&root, &city, extract, workdir, out).map_err(|error| {
                eprintln!("{error}");
                1
            })?;
            let grid = city.grid.grid();
            let job = TilesJob {
                source: &source,
                more: &more,
                work: &work,
                out: &out,
                osmium: "osmium",
                grid,
                margin: city.margin,
                url: &city.extract_url,
                extract_name: city.extract_name(),
            };
            let progress = Arc::new(Progress::stderr(tiles::steps(&grid), root.join("data/logs"), root));
            exit_on_ctrl_c(&progress).expect("the Ctrl-C handler");
            let result = tiles::run(&progress, &job);
            progress.close();
            result.map_err(|_| 1)
        }
        Command::Prepare { city, extract, refresh } => prepare::run(PrepareArgs { city, extract, refresh }),
        Command::Places { region, refresh, discard_extracts } => region::run(&region, refresh, discard_extracts),
        Command::Fixture { input, out } => fixture(&input, &out).map_err(|error| {
            eprintln!("{error}");
            1
        }),
        Command::Import { input, out } => import(&input, &out).map_err(|error| {
            eprintln!("{error}");
            1
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `line` as typed in `/w/sub`, the command's paths as the program then reads them.
    fn typed_in_w_sub(line: &[&str]) -> Command {
        let cli = Cli::try_parse_from(std::iter::once(&"cityloom_streetmodel_builder").chain(line)).unwrap();
        from_caller(cli.command, caller_dir_from(Some("/w/sub".into())).as_deref())
    }

    #[test]
    fn the_repository_is_the_workspace_bazel_names() {
        assert_eq!(repo_root_from(Some("/w".into())), Path::new("/w"));
    }

    #[test]
    fn without_bazel_it_is_above_the_crate() {
        assert_eq!(repo_root_from(None).join("crates/streets/cityloom_streetmodel_builder"), Path::new(env!("CARGO_MANIFEST_DIR")));
    }

    #[test]
    fn a_relative_extract_is_read_from_where_the_command_was_typed() {
        let Command::Prepare { extract, .. } = typed_in_w_sub(&["prepare", "montreal", "--extract", "x.pbf"]) else { panic!("not prepare") };
        assert_eq!(extract, Some("/w/sub/x.pbf".into()));
    }

    #[test]
    fn every_path_typed_is_read_from_where_the_command_was_typed() {
        let Command::Tiles { workdir, extract, out, .. } = typed_in_w_sub(&["tiles", "montreal", "work", "--extract", "/abs/x.pbf", "--out", "out"]) else {
            panic!("not tiles")
        };
        assert_eq!((workdir, extract, out), (Some("/w/sub/work".into()), Some("/abs/x.pbf".into()), Some("/w/sub/out".into())));
        let Command::Pack(args) = typed_in_w_sub(&["pack", "--out", "a.citymodel", "--metro", "metro", "--source", "x.pbf"]) else { panic!("not pack") };
        // `--source` is a name kept in the archive, not a path.
        assert_eq!((args.out, args.metro, args.source), (Some("/w/sub/a.citymodel".into()), Some("/w/sub/metro".into()), Some("x.pbf".into())));
        let Command::Fixture { input, out } = typed_in_w_sub(&["fixture", "in.osm", "out.json"]) else { panic!("not fixture") };
        assert_eq!((input, out), ("/w/sub/in.osm".into(), "/w/sub/out.json".into()));
        let Command::Import { input, out } = typed_in_w_sub(&["import", "in.osm", "out.json"]) else { panic!("not import") };
        assert_eq!((input, out), ("/w/sub/in.osm".into(), "/w/sub/out.json".into()));
    }

    #[test]
    fn without_bazel_a_typed_path_stays_as_it_is() {
        let cli = Cli::try_parse_from(["cityloom_streetmodel_builder", "prepare", "--extract", "x.pbf"]).unwrap();
        let Command::Prepare { extract, .. } = from_caller(cli.command, caller_dir_from(None).as_deref()) else { panic!("not prepare") };
        assert_eq!(extract, Some("x.pbf".into()));
    }
}
