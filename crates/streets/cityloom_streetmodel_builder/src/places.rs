//! A region's list of places and, for each place, one small file of the roads near it (gzipped OSM XML), which the
//! server imports when the place is first asked for. `make` reads roads and places already kept from an extract
//! (`region` runs osmium for that): no process and no network here.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;

use cityloom_model::{Frame, Road};
use flate2::Compression;
use flate2::write::GzEncoder;
use osm_reader::Element;
use serde::{Deserialize, Serialize};

use crate::importer::OFF_ROAD_HIGHWAYS;
use crate::metro_index::Grid;

/// How far an area reaches either way of its centre, in metres: the editor's `place::area::HALF_M`.
pub const HALF_M: f64 = 400.0;
/// What a cut holds round an area, in metres, so that a junction at the area's edge is imported with its roads.
pub const MARGIN_M: f64 = 500.0;
/// The values of `place=` that are listed.
pub const KINDS: [&str; 8] = ["city", "town", "village", "hamlet", "suburb", "neighbourhood", "quarter", "municipality"];
/// The tags of a place's other names, in the order `Place::names` lists them: the French and the English one first,
/// which the editor shows beside a name it cannot read out (`place/gazetteer.rs`).
const OTHER_NAMES: [&str; 5] = ["name:fr", "name:en", "alt_name", "alt_name:en", "alt_name:fr"];
/// The side of a cell of the index of the cuts' boxes, in degrees.
const CELL: f64 = 0.05;
/// Ten-thousandths in a degree.
const PER_DEGREE: f64 = 1e4;

/// A position to a ten-thousandth of a degree, as the editor's `Area` rounds it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Position {
    pub lat_e4: i32,
    pub lon_e4: i32,
}

impl Position {
    /// None when a number is not finite or the position is off the earth.
    pub fn of(lat: f64, lon: f64) -> Option<Position> {
        // no range holds a NaN or an infinity
        let on_earth = (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
        let e4 = |degrees: f64| (degrees * PER_DEGREE).round() as i32;
        on_earth.then(|| Position { lat_e4: e4(lat), lon_e4: e4(lon) })
    }

    fn lat(&self) -> f64 {
        f64::from(self.lat_e4) / PER_DEGREE
    }

    fn lon(&self) -> f64 {
        f64::from(self.lon_e4) / PER_DEGREE
    }

    /// The name of the file of its roads.
    pub fn file(&self) -> String {
        format!("{:.4},{:.4}.osm.gz", self.lat(), self.lon())
    }

    /// The box `half_m` metres either way of it, as the editor's `Bounds::around`.
    pub fn frame(&self, half_m: f64) -> Frame {
        const M_PER_DEG_LAT: f64 = 111_320.0;
        let (lat, lon) = (self.lat(), self.lon());
        let dlat = half_m / M_PER_DEG_LAT;
        let dlon = half_m / (M_PER_DEG_LAT * lat.to_radians().cos().max(0.01));
        Frame { south: lat - dlat, west: lon - dlon, north: lat + dlat, east: lon + dlon }
    }
}

/// `places.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Places {
    /// The date of the OpenStreetMap data, `YYYY-MM-DD`.
    pub data: String,
    /// By name, then position.
    pub places: Vec<Place>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    /// The other names it is found by (`OTHER_NAMES`), those that differ from `name`, each once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    /// One of `KINDS`.
    pub kind: String,
    /// The position, to a ten-thousandth of a degree.
    pub lat: f64,
    pub lon: f64,
    /// The nearest larger town, to tell places of one name apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near: Option<String>,
    /// The pre-built city whose tiles hold the place; without one, the place has a cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    /// The province it lies in, its postal abbreviation.
    pub province: String,
}

/// A named place of one of `KINDS`.
struct Settlement {
    name: String,
    names: Vec<String>,
    kind: String,
    at: Position,
}

type Tags = Vec<(String, String)>;

struct Node {
    lat: f64,
    lon: f64,
    version: Option<i32>,
    tags: Tags,
}

struct Way {
    id: i64,
    nodes: Vec<i64>,
    version: Option<i32>,
    tags: Tags,
}

struct Roads {
    nodes: HashMap<i64, Node>,
    /// By id.
    ways: Vec<Way>,
}

fn sorted(tags: impl IntoIterator<Item = (String, String)>) -> Tags {
    let mut tags: Tags = tags.into_iter().collect();
    tags.sort();
    tags
}

fn read_roads(osm: &[u8]) -> Result<Roads, String> {
    let mut roads = Roads { nodes: HashMap::new(), ways: Vec::new() };
    osm_reader::parse(osm, |element| match element {
        Element::Node { id, lon, lat, tags, version } => {
            roads.nodes.insert(id.0, Node { lat, lon, version, tags: sorted(tags) });
        }
        Element::Way { id, node_ids, tags, version } => {
            roads.ways.push(Way { id: id.0, nodes: node_ids.into_iter().map(|n| n.0).collect(), version, tags: sorted(tags) });
        }
        _ => {}
    })
    .map_err(|e| format!("cannot read the roads: {e}"))?;
    roads.ways.sort_by_key(|way| way.id);
    Ok(roads)
}

fn read_settlements(osm: &[u8]) -> Result<Vec<Settlement>, String> {
    let mut settlements = Vec::new();
    osm_reader::parse(osm, |element| {
        let Element::Node { lon, lat, mut tags, .. } = element else { return };
        let (Some(name), Some(kind), Some(at)) = (tags.remove("name"), tags.remove("place"), Position::of(lat, lon)) else { return };
        let name = name.trim();
        if !name.is_empty() && KINDS.contains(&kind.as_str()) {
            let mut names: Vec<String> = Vec::new();
            // OpenStreetMap separates several values of a tag by `;`
            for other in OTHER_NAMES.iter().filter_map(|key| tags.get(*key)).flat_map(|value| value.split(';')).map(str::trim) {
                if !other.is_empty() && other != name && !names.iter().any(|kept| kept == other) {
                    names.push(other.to_string());
                }
            }
            settlements.push(Settlement { name: name.to_string(), names, kind, at });
        }
    })
    .map_err(|e| format!("cannot read the places: {e}"))?;
    Ok(settlements)
}

fn cell(degrees: f64) -> i32 {
    (degrees / CELL).floor() as i32
}

/// For each position, the ways (by place in `roads.ways`, in order) with a node in the box of its cut.
fn ways_near(roads: &Roads, positions: &BTreeSet<(i32, i32)>) -> HashMap<Position, Vec<usize>> {
    let boxes: Vec<(Position, Frame)> =
        positions.iter().map(|&(lat_e4, lon_e4)| Position { lat_e4, lon_e4 }).map(|at| (at, at.frame(HALF_M + MARGIN_M))).collect();
    let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, (_, frame)) in boxes.iter().enumerate() {
        for y in cell(frame.south)..=cell(frame.north) {
            for x in cell(frame.west)..=cell(frame.east) {
                cells.entry((y, x)).or_default().push(i);
            }
        }
    }
    let mut near: Vec<Vec<usize>> = vec![Vec::new(); boxes.len()];
    for (w, way) in roads.ways.iter().enumerate() {
        for node in way.nodes.iter().filter_map(|id| roads.nodes.get(id)) {
            for &i in cells.get(&(cell(node.lat), cell(node.lon))).into_iter().flatten() {
                let frame = &boxes[i].1;
                let inside = (frame.south..=frame.north).contains(&node.lat) && (frame.west..=frame.east).contains(&node.lon);
                // the ways come one after another, so one already given is the last
                if inside && near[i].last() != Some(&w) {
                    near[i].push(w);
                }
            }
        }
    }
    boxes.into_iter().map(|(at, _)| at).zip(near).collect()
}

/// Whether the importer makes a road of the way: a `highway` that is a street, with a name.
fn is_road(way: &Way) -> bool {
    let tag = |wanted: &str| way.tags.iter().find(|(key, _)| key == wanted).map(|(_, value)| value.as_str());
    tag("highway").is_some_and(|highway| !OFF_ROAD_HIGHWAYS.contains(&highway)) && Road::is_name(tag("name"))
}

/// Whether the stretch from `a` to `b` (nodes) reaches into the box: their own box overlaps it, and its corners are
/// not all on one side of the line through them.
fn meets(a: &Node, b: &Node, r: &Frame) -> bool {
    let overlaps = a.lon.min(b.lon) <= r.east && a.lon.max(b.lon) >= r.west && a.lat.min(b.lat) <= r.north && a.lat.max(b.lat) >= r.south;
    let corners = [(r.west, r.south), (r.west, r.north), (r.east, r.south), (r.east, r.north)];
    let sides = corners.map(|(lon, lat)| (b.lon - a.lon) * (lat - a.lat) - (b.lat - a.lat) * (lon - a.lon));
    overlaps && sides.iter().any(|&side| side <= 0.0) && sides.iter().any(|&side| side >= 0.0)
}

/// Whether the way passes through the box, with a node in it or not.
fn crosses(roads: &Roads, way: &Way, frame: &Frame) -> bool {
    let nodes: Vec<&Node> = way.nodes.iter().filter_map(|id| roads.nodes.get(id)).collect();
    nodes.windows(2).any(|pair| meets(pair[0], pair[1], frame))
}

/// The name of the pre-built city whose grid holds `at`.
fn city_of(at: Position, grids: &[(String, Grid)]) -> Option<String> {
    let holds = |grid: &Grid| {
        let east = grid.lon0 + f64::from(grid.nx) * grid.dlon;
        let north = grid.lat0 + f64::from(grid.ny) * grid.dlat;
        (grid.lat0..north).contains(&at.lat()) && (grid.lon0..east).contains(&at.lon())
    };
    grids.iter().find(|(_, grid)| holds(grid)).map(|(city, _)| city.clone())
}

fn rank(kind: &str) -> u8 {
    match kind {
        "city" => 2,
        "town" => 1,
        _ => 0,
    }
}

/// The name of the nearest town or city of a larger kind than `of`'s.
fn nearest_larger(of: &Settlement, all: &[Settlement]) -> Option<String> {
    // flat ground is close enough to say which of two towns is nearer
    let shrink = of.at.lat().to_radians().cos();
    let distance = |to: &Settlement| (to.at.lat() - of.at.lat()).hypot((to.at.lon() - of.at.lon()) * shrink);
    all.iter().filter(|other| rank(&other.kind) > rank(&of.kind)).min_by(|a, b| distance(a).total_cmp(&distance(b))).map(|other| other.name.clone())
}

/// Text as an attribute of XML holds it; the characters XML has no way to write are left out.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // written as references, or a parser makes spaces of them
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            _ => out.push(c),
        }
    }
    out
}

fn version_attribute(version: Option<i32>) -> String {
    version.map_or_else(String::new, |v| format!(" version=\"{v}\""))
}

fn write_tags(xml: &mut String, tags: &Tags) {
    for (key, value) in tags {
        let _ = write!(xml, "<tag k=\"{}\" v=\"{}\"/>", escape(key), escape(value));
    }
}

/// The OSM XML of these ways and their nodes, each by id.
fn osm_xml(roads: &Roads, ways: &[usize]) -> String {
    let nodes: BTreeSet<i64> = ways.iter().flat_map(|&w| roads.ways[w].nodes.iter().copied()).collect();
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<osm version=\"0.6\">\n");
    // a node the data does not hold is left out, and so is each way's reference to it
    for (id, node) in nodes.iter().filter_map(|id| roads.nodes.get(id).map(|node| (id, node))) {
        let _ = write!(xml, "<node id=\"{id}\"{} lat=\"{:.7}\" lon=\"{:.7}\">", version_attribute(node.version), node.lat, node.lon);
        write_tags(&mut xml, &node.tags);
        xml.push_str("</node>\n");
    }
    for way in ways.iter().map(|&w| &roads.ways[w]) {
        let _ = write!(xml, "<way id=\"{}\"{}>", way.id, version_attribute(way.version));
        for id in way.nodes.iter().filter(|id| roads.nodes.contains_key(id)) {
            let _ = write!(xml, "<nd ref=\"{id}\"/>");
        }
        write_tags(&mut xml, &way.tags);
        xml.push_str("</way>\n");
    }
    xml.push_str("</osm>\n");
    xml
}

/// Gzip with no name and no time in its header, so equal input gives equal bytes.
fn gzip(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(bytes)?;
    encoder.finish()
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Whether `at` is in the rectangle, its south and west edges and not the other two.
fn within(rectangle: &Frame, at: Position) -> bool {
    (rectangle.south..rectangle.north).contains(&at.lat()) && (rectangle.west..rectangle.east).contains(&at.lon())
}

/// The listed places of one province, with their cuts written in the folder `cuts`: `roads` are its roads (OSM XML or
/// PBF) and `places` its place nodes (the same). A place is listed when it lies in one of the rectangles of `listed`,
/// has a name and a named street crosses its own box, `HALF_M` either way; one in a city of `grids` names that city and
/// has no cut. It is an error for no place to be listed.
pub fn make_part(roads: &[u8], places: &[u8], province: &str, listed_in: &[Frame], grids: &[(String, Grid)], cuts: &Path) -> Result<Vec<Place>, String> {
    let mut settlements = read_settlements(places)?;
    settlements.retain(|settlement| listed_in.iter().any(|rectangle| within(rectangle, settlement.at)));
    let roads = read_roads(roads)?;
    let positions = settlements.iter().map(|s| (s.at.lat_e4, s.at.lon_e4)).collect();
    let near = ways_near(&roads, &positions);

    fs::create_dir_all(cuts).map_err(|e| format!("cannot make {}: {e}", cuts.display()))?;
    let mut written = BTreeSet::new();
    let mut listed = Vec::new();
    for settlement in &settlements {
        let at = settlement.at;
        let ways = &near[&at];
        // the cut holds more than the area, which is what is opened
        let area = at.frame(HALF_M);
        if !ways.iter().map(|&w| &roads.ways[w]).any(|way| is_road(way) && crosses(&roads, way, &area)) {
            continue;
        }
        let city = city_of(at, grids);
        // places at one position share the file
        if city.is_none() && written.insert((at.lat_e4, at.lon_e4)) {
            let path = cuts.join(at.file());
            let bytes = gzip(osm_xml(&roads, ways).as_bytes()).map_err(|e| format!("cannot compress {}: {e}", path.display()))?;
            write(&path, &bytes)?;
        }
        listed.push(Place {
            name: settlement.name.clone(),
            names: settlement.names.clone(),
            kind: settlement.kind.clone(),
            lat: at.lat(),
            lon: at.lon(),
            near: nearest_larger(settlement, &settlements),
            city,
            province: province.to_string(),
        });
    }
    // what cannot be read may be read as empty, which must not replace a list
    if listed.is_empty() {
        return Err("no named place has a road near it".to_string());
    }
    Ok(listed)
}

/// Writes `out/places.json`: the places of every part, their streets of the data of the date `data`.
pub fn write_list(mut listed: Vec<Place>, data: &str, out: &Path) -> Result<Places, String> {
    listed.sort_by(|a, b| a.name.cmp(&b.name).then(a.lat.total_cmp(&b.lat)).then(a.lon.total_cmp(&b.lon)));

    let places = Places { data: data.to_string(), places: listed };
    let json = serde_json::to_vec(&places).map_err(|e| format!("cannot write the list of places: {e}"))?;
    write(&out.join("places.json"), &json)?;
    Ok(places)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_xml_cannot_hold_is_left_out() {
        assert_eq!(escape("a\u{1}b\u{ffff}c\td"), "abc&#9;d");
    }
}
