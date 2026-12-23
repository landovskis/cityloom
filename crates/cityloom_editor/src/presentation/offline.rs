//! What a presentation needs to run offline (CLM-127): the files to keep, and whether what is kept is enough. Pure:
//! whoever keeps the files fetches them. The stored presentation, the city's roads and the photos are already on the
//! device.

use std::collections::HashSet;

use crate::place::tiles;

/// What `web/present.html` loads under `/v/<build>/`, itself or through what it loads (a test holds the list to the
/// sources). The names are the uncompressed ones: the server picks a `.br` or `.gz` copy by what the browser takes.
/// MapLibre asks for its worker with a `?v=<version>` query, so a cache is to be matched without the query.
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
    /// Every file of this build is kept, since `at`.
    Ready { at: String },
    /// Nothing is kept, or not every file.
    NotReady,
    /// What is kept is of another build.
    OutOfDate,
}

/// Every file to keep, relative to the site's root: the page (without its query), what it loads under `build`, the
/// glyphs of `glyph_ranges` (`<first>-<last>`), and the index of the tiles in `tiles_dir` (the folder of the
/// presentation's metropolitan area, `place::area::tiles_of`) with `tiles` (those the area touches, as
/// `place::tiles::Index::tiles_touching` names them).
pub fn files_to_keep(build: &str, tiles_dir: &str, tiles: &[String], glyph_ranges: &[&str]) -> Vec<String> {
    let mut files = vec!["present.html".to_string()];
    files.extend(PRESENT_ASSETS.iter().map(|asset| format!("v/{build}/{asset}")));
    for range in glyph_ranges {
        files.extend(FONTS.iter().map(|font| format!("glyphs/{font}/{range}.pbf")));
    }
    files.push(tiles::index_url(tiles_dir));
    files.extend_from_slice(tiles);
    files
}

/// Whether `kept_files`, kept for `kept_build` (none where nothing is kept) at `at`, hold every file `wanted` by
/// `build`.
pub fn readiness(kept_build: Option<&str>, build: &str, kept_files: &[String], wanted: &[String], at: &str) -> Readiness {
    match kept_build {
        None => Readiness::NotReady,
        Some(kept) if kept != build => Readiness::OutOfDate,
        Some(_) => {
            let kept: HashSet<&String> = kept_files.iter().collect();
            if wanted.iter().all(|file| kept.contains(file)) { Readiness::Ready { at: at.to_string() } } else { Readiness::NotReady }
        }
    }
}
