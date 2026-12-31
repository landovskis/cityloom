//! What a presentation needs to run offline (CLM-127): the files to keep, and whether what is kept is enough. Pure:
//! whoever keeps the files fetches them. The stored presentation, the city's roads and the photos are already on the
//! device.

use std::collections::HashSet;

use cityloom_util_browser::offline::site_path;
use cityloom_util_place_model::tiles;
use cityloom_util_ports_model::ports::Kept;
use cityloom_util_text_model::time::stamp;

/// What `web/present.html` loads under `/v/<build>/`, itself or through what it loads (a test holds the list to the
/// sources). The names are the uncompressed ones: the server picks a `.br` or `.gz` copy by what the browser takes.
/// MapLibre asks for its worker with a `?v=<version>` query, so `web/sw.js` matches without the query.
pub const PRESENT_ASSETS: &[&str] = &[
    "pkg/cityloom_editor.js",
    "pkg/cityloom_editor_bg.wasm",
    "present.js",
    "mapcanvas.js",
    "vendor/maplibre-gl.mjs",
    "vendor/maplibre-gl-worker.mjs",
    "vendor/maplibre-gl-shared.mjs",
    "vendor/maplibre-gl.css",
    "design-system/fonts/cityloom.css",
    "design-system/fonts/overpass.woff2",
    "design-system/fonts/overpass-mono.woff2",
    "design-system/forge.css",
    "design-system/cityloom.css",
    "app.css",
    "present.css",
];

/// The font stacks of the glyphs kept, as `web/glyphs` names them.
const FONTS: [&str; 2] = ["Noto Sans Regular", "Noto Sans Bold"];

/// Whether a presentation can run offline.
#[derive(Clone, Debug, PartialEq)]
pub enum Readiness {
    /// Nothing has answered yet.
    Checking,
    /// The browser keeps nothing, so there is nothing to make ready.
    Unavailable,
    /// Every file of this build is kept, since `at`.
    Ready { at: String },
    /// Nothing is kept, or not every file.
    NotReady,
    /// What is kept is of another build.
    OutOfDate,
}

/// Every file to keep, relative to the site's root: the page (without its query), `boot.js`, so that a page that
/// cannot load says so offline too, what the page loads under `build`, the
/// glyphs of `glyph_ranges` (`<first>-<last>`), and the index of the tiles in `tiles_dir` (the folder of the
/// presentation's metropolitan area, `cityloom_util_place_model::area::tiles_of`) with `tiles` (those the area touches, as
/// `cityloom_util_place_model::tiles::Index::tiles_touching` names them).
pub fn files_to_keep(build: &str, tiles_dir: &str, tiles: &[String], glyph_ranges: &[&str]) -> Vec<String> {
    let mut files = vec!["present.html".to_string(), "boot.js".to_string()];
    files.extend(PRESENT_ASSETS.iter().map(|asset| format!("v/{build}/{asset}")));
    for range in glyph_ranges {
        files.extend(FONTS.iter().map(|font| format!("glyphs/{font}/{range}.pbf")));
    }
    files.push(tiles::index_url(tiles_dir));
    files.extend_from_slice(tiles);
    files
}

/// Whether `kept_files`, addresses as the worker lists them, hold every file `wanted`.
pub fn holds(kept_files: &[String], wanted: &[String]) -> bool {
    let kept: HashSet<String> = kept_files.iter().map(|url| site_path(url)).collect();
    wanted.iter().all(|file| kept.contains(file))
}

/// Whether what is kept holds every file `wanted` by `build`: in a copy of this build it is ready, since that copy's
/// time. Where only a copy of another build holds the area's road data, it was ready and is out of date.
pub fn readiness(build: &str, kept: &[Kept], wanted: &[String]) -> Readiness {
    if let Some(copy) = kept.iter().find(|copy| copy.build == build && holds(&copy.files, wanted)) {
        return Readiness::Ready { at: stamp(copy.at) };
    }
    let data: Vec<String> = wanted.iter().filter(|file| file.starts_with("data/")).cloned().collect();
    match !data.is_empty() && kept.iter().any(|copy| copy.build != build && holds(&copy.files, &data)) {
        true => Readiness::OutOfDate,
        false => Readiness::NotReady,
    }
}
