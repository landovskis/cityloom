//! A city's config, `cities/<id>.toml`: the one place a city is named. It gives the extract's address, the grid and
//! the margin; the files a city's run reads and writes follow from its id and its extract's name, so cities do not
//! overwrite each other's. Every check is made before anything is downloaded or written.

use std::fs;
use std::path::{Path, PathBuf};

use cityloom_streetsmodel::Frame;
use serde::Deserialize;

use crate::archive::is_area;
use crate::tiles::{self, CityGrid, Extract, Margin};

/// The folder of the cities' configs, under the repository's root.
const CITIES: &str = "cities";
/// A config's extension.
const EXTENSION: &str = "toml";
/// The folder, in `web/data`, of the tiles of a city whose config names none. Another city's is this, a hyphen and its id.
const TILES: &str = "metro";
/// The end of an extract's file name.
const PBF: &str = ".osm.pbf";

/// A city as its file gives it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct City {
    /// The file's name, and the area name of its archive.
    pub id: String,
    pub extract_url: String,
    /// Further extracts, for a city that lies in more than one: each is cut to the city's box and the pieces merged.
    #[serde(default)]
    pub more_extract_urls: Vec<String>,
    /// The folder of its tiles in `web/data`, from which they are served: `metro`, or `metro-<id>`.
    #[serde(default = "main_tiles")]
    pub tiles: String,
    /// Whether the deploy makes its tiles and serves them. Otherwise a place in it has its streets fetched when asked for.
    #[serde(default = "yes")]
    pub prebuilt: bool,
    pub grid: CityGrid,
    pub margin: Margin,
    /// Where places are listed, when that is more than the grid.
    #[serde(default)]
    pub listed: Option<Rectangle>,
}

/// A rectangle of the earth, in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rectangle {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

impl Rectangle {
    fn is_on_earth(&self) -> bool {
        // no range holds a NaN
        let lat = -90.0..=90.0;
        let lon = -180.0..=180.0;
        lon.contains(&self.west)
            && lon.contains(&self.east)
            && lat.contains(&self.south)
            && lat.contains(&self.north)
            && self.west < self.east
            && self.south < self.north
    }
}

fn yes() -> bool {
    true
}

fn main_tiles() -> String {
    TILES.to_string()
}

impl City {
    /// Where the places of this city's metropolitan area are listed: `listed`, else the grid.
    pub fn listed_frame(&self) -> Frame {
        if let Some(Rectangle { west, south, east, north }) = self.listed {
            return Frame { south, west, north, east };
        }
        let grid = self.grid.grid();
        let north = grid.lat0 + f64::from(grid.ny) * grid.dlat;
        let east = grid.lon0 + f64::from(grid.nx) * grid.dlon;
        Frame { south: grid.lat0, west: grid.lon0, north, east }
    }

    /// The extract's file name: the last segment of its URL.
    pub fn extract_name(&self) -> &str {
        last_segment(&self.extract_url)
    }

    /// Where the extract is kept.
    pub fn extract(&self, root: &Path) -> PathBuf {
        root.join("data").join(self.extract_name())
    }

    /// Every extract's address: `extract_url`, then `more_extract_urls`.
    pub fn extract_urls(&self) -> impl Iterator<Item = &str> {
        std::iter::once(&self.extract_url).chain(&self.more_extract_urls).map(String::as_str)
    }

    /// The further extracts and where each is kept.
    pub fn more_extracts(&self, root: &Path) -> Vec<Extract> {
        let kept = |url: &String| Extract { path: root.join("data").join(last_segment(url)), url: url.clone() };
        self.more_extract_urls.iter().map(kept).collect()
    }

    /// The folder of osmium's intermediate files.
    pub fn work(&self, root: &Path) -> PathBuf {
        root.join("data").join("metro-work").join(&self.id)
    }

    /// The folder its network tiles are written to.
    pub fn metro(&self, root: &Path) -> PathBuf {
        root.join("web/data").join(&self.tiles)
    }

    /// Where the archive is written.
    pub fn archive(&self, root: &Path) -> PathBuf {
        root.join("data").join(format!("{}.citymodel", self.id))
    }
}

pub(crate) fn last_segment(url: &str) -> &str {
    url.rsplit('/').next().unwrap_or_default()
}

fn config(root: &Path, id: &str) -> PathBuf {
    root.join(CITIES).join(format!("{id}.{EXTENSION}"))
}

/// The ids of the cities that have a file in `root/cities`, sorted.
pub fn known(root: &Path) -> Vec<String> {
    configs(&root.join(CITIES))
}

/// The names, without `.toml`, of the configs in `folder`, sorted.
pub(crate) fn configs(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut ids: Vec<String> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == EXTENSION))
        .filter_map(|path| path.file_stem().and_then(std::ffi::OsStr::to_str).map(str::to_string))
        .collect();
    ids.sort();
    ids
}

/// The known cities, as an error message ends.
pub(crate) fn listed(root: &Path) -> String {
    let ids = known(root);
    if ids.is_empty() { format!("{CITIES}/ holds no city") } else { format!("known cities: {}", ids.join(", ")) }
}

/// Why `url` cannot be an extract's address: `http://` or `https://`, a host, a path, and a last segment that is a
/// plain file name ending in `.osm.pbf`.
pub(crate) fn url_fault(url: &str) -> Option<&'static str> {
    let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else {
        return Some("must start with http:// or https://");
    };
    let Some((host, _)) = rest.split_once('/') else { return Some("must have a host and a path") };
    if host.is_empty() {
        return Some("must have a host");
    }
    if rest.contains(['?', '#']) {
        return Some("must have no query or fragment");
    }
    let name = last_segment(url);
    let plain = name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-');
    let starts = name.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric());
    if !plain || !starts || name.len() <= PBF.len() || !name.ends_with(PBF) {
        return Some(
            "must end in a plain file name ending in .osm.pbf: ASCII letters, digits, '.', '_' and '-', starting with a letter or digit, with no query or fragment",
        );
    }
    None
}

/// The city in `path`, as parsed, or the parser's message.
fn parse(path: &Path) -> Result<City, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("cannot be read: {e}"))?;
    toml::from_str(&text).map_err(|e| e.to_string().trim_end().to_string())
}

/// The city `id` of `root/cities`, checked.
pub fn load(root: &Path, id: &str) -> Result<City, String> {
    let ids = known(root);
    // compared with the files' names, never joined into a path before
    if !ids.iter().any(|known| known == id) {
        return Err(format!("no city \"{id}\" in {CITIES}/ ({})", listed(root)));
    }
    let path = config(root, id);
    let said = |field: &str, reason: &str| format!("{}: {field}: {reason}", path.display());
    let city = parse(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !is_area(&city.id) {
        return Err(said("id", "must be 1 to 64 lower-case letters, digits and hyphens, as an archive's area name"));
    }
    if city.id != id {
        return Err(said("id", &format!("is \"{}\", and must be the file's name, \"{id}\"", city.id)));
    }
    if let Some(fault) = url_fault(&city.extract_url) {
        return Err(said("extract_url", fault));
    }
    if let Some(fault) = city.more_extract_urls.iter().find_map(|url| url_fault(url)) {
        return Err(said("more_extract_urls", fault));
    }
    let clash = |a: &str, b: &str| a != b && last_segment(a).eq_ignore_ascii_case(last_segment(b));
    for (i, url) in city.extract_urls().enumerate() {
        if city.extract_urls().take(i).any(|before| before == url || clash(before, url)) {
            return Err(said("more_extract_urls", "names an extract, or its file name, a second time"));
        }
    }
    let own = format!("{TILES}-{id}");
    if city.tiles != TILES && city.tiles != own {
        return Err(said("tiles", &format!("must be \"{TILES}\" or \"{own}\"")));
    }
    if let Err(e) = tiles::check(&city.grid, &city.margin) {
        return Err(said(e.field, &e.reason));
    }
    if city.listed.is_some_and(|listed| !listed.is_on_earth()) {
        return Err(said("listed", "must be a rectangle on the earth, west of its east and south of its north"));
    }
    // cities share an extract only by giving the same address; one name for two would have one overwrite the other
    for other in ids.iter().filter(|other| *other != id) {
        let other_path = config(root, other);
        // a file that cannot be read as a city fails when it is prepared itself
        let Ok(them) = parse(&other_path) else { continue };
        if them.tiles == city.tiles {
            let reason = format!("is \"{}\", as in {}; one city's tiles would overwrite the other's", city.tiles, other_path.display());
            return Err(said("tiles", &reason));
        }
        for (i, url) in city.extract_urls().enumerate() {
            let Some(theirs) = them.extract_urls().find(|theirs| clash(theirs, url)) else { continue };
            let reason = format!(
                "gives the extract name {}, as {} does from another address ({theirs}); one would overwrite the other in data/",
                last_segment(url),
                other_path.display(),
            );
            return Err(said(if i == 0 { "extract_url" } else { "more_extract_urls" }, &reason));
        }
    }
    Ok(city)
}

/// The city the command line names, or why there is none.
pub fn choose(root: &Path, id: Option<&str>) -> Result<City, String> {
    match id {
        Some(id) => load(root, id),
        None => Err(format!("which city? ({})", listed(root))),
    }
}
