//! What OpenStreetMap a piece of a street was read from, kept with the piece so that the street editor can say it.

use serde::{Deserialize, Serialize};

use std::collections::{BTreeMap, BTreeSet};

use super::{Variant, flip, piece_lanes, pieces};
use crate::{BufferType, Direction, Lane, LaneKind, OsmRef, Road, SourceWay, WayRef};

fn is_false(b: &bool) -> bool {
    !*b
}

/// Which part of its road a piece was read from, of the road's own lanes left to right as its `edge` runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoadSide {
    Left,
    Middle,
    Right,
}

/// A lane of the road as it was read, before the piece was made of it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReadLane {
    pub kind: LaneKind,
    pub direction: Direction,
    pub width_mm: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buffer_type: Option<BufferType>,
}

/// An OSM way a piece was read from, and whether the road was drawn against it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReadWay {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<i32>,
    /// Whether the way runs against the road it was read for.
    #[serde(default, skip_serializing_if = "is_false")]
    pub against: bool,
}

/// What a piece was read from: the road's lanes it was made of and the ways they came from.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PieceSource {
    /// The catalogue kind as read (`pieces`).
    pub kind: usize,
    /// `pieces`' width, before the editor fits it to its kind.
    pub read_width_mm: i32,
    /// The width as imported, after the fit.
    pub width_mm: i32,
    /// The direction as imported, in the street's terms.
    pub direction: Option<usize>,
    /// The time windows as imported (`Segment::variants`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<Variant>,
    pub side: RoadSide,
    pub lanes: Vec<ReadLane>,
    pub ways: Vec<ReadWay>,
    /// The ways of the tracks (cycle tracks, footways) the piece was read from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<WayRef>,
}

impl PieceSource {
    /// Turns the directions it says the piece was read with the other way, its own and its windows'.
    pub fn turn(&mut self) {
        flip(&mut self.direction);
        for v in &mut self.variants {
            flip(&mut v.direction);
        }
    }
}

/// What each of `pieces(lanes)`, in order, was read from: the lanes of `lanes` it was made of (`piece_lanes`), the ways
/// of `road` those lanes came from, and the tracks they were mapped as. `lanes` are those of one of the road's zones, and
/// `ways` the network's, in order of id.
/// `width_mm` and `direction` are the piece's own, as `read_width_mm` and the direction the editor then overwrites; its
/// `variants` are left to the editor, which makes them of the piece's windows.
pub fn piece_sources(road: &Road, lanes: &[Lane], ways: &[SourceWay]) -> Vec<PieceSource> {
    // only driving lanes are the road's core: parking and a curbside bus lane lie at its edge, so they are on that side
    let on_road = |l: &Lane| matches!(l.kind, LaneKind::Driving);
    let first = lanes.iter().position(on_road);
    let last = lanes.iter().rposition(on_road);
    pieces(lanes)
        .into_iter()
        .zip(piece_lanes(lanes))
        .map(|(piece, of)| {
            let side = match (first, last, of.iter().min(), of.iter().max()) {
                (Some(first), _, _, Some(&highest)) if highest < first => RoadSide::Left,
                (_, Some(last), Some(&lowest), _) if lowest > last => RoadSide::Right,
                _ => RoadSide::Middle,
            };
            let made_of: Vec<&Lane> = of.iter().map(|&i| &lanes[i]).collect();
            let read_ways: Vec<ReadWay> = made_of
                .iter()
                .flat_map(|l| l.ways.iter().copied())
                .collect::<BTreeSet<u32>>()
                .into_iter()
                .filter_map(|position| match road.provenance.refs.get(position as usize) {
                    Some(OsmRef::Way(w)) => Some(ReadWay { id: w.id, version: w.version, against: road.drawn_against(position) }),
                    _ => None,
                })
                .collect();
            let tracks = made_of
                .iter()
                .flat_map(|l| l.tracks.iter().copied())
                .collect::<BTreeSet<i64>>()
                .into_iter()
                .map(|id| match ways.binary_search_by_key(&id, |w| w.id).ok().and_then(|i| ways[i].version) {
                    Some(version) => WayRef::with_version(id, version),
                    None => WayRef::new(id),
                })
                .collect();
            PieceSource {
                kind: piece.kind,
                read_width_mm: piece.width_mm,
                width_mm: piece.width_mm,
                direction: piece.direction,
                variants: Vec::new(),
                side,
                lanes: made_of
                    .iter()
                    .map(|l| ReadLane { kind: l.kind, direction: l.direction, width_mm: (l.width_m * 1000.0).round() as i32, buffer_type: l.buffer_type })
                    .collect(),
                ways: read_ways,
                tracks,
            }
        })
        .collect()
}

/// The OSM keys that decide a kind of lane and give its width. `{side}` stands for the way's own side, `left` or `right`.
/// A key is listed only where the importer reads it; the comment above each table says where.
struct Keys {
    /// What decides whether the lane is there and what it is, in the order they are shown.
    kind: &'static [&'static str],
    /// What gives its width, the first present first.
    width: &'static [&'static str],
    /// What decides the lane only where none of `kind` is tagged.
    fallback: &'static [&'static str],
}

// Travel lanes: `highway` is `Lifecycle::from_osm` (muv-osm `highway_lanes`); the counts are read in `BaseLanes::add`
// (`lanes`, `lanes:forward`, `lanes:backward`, `lanes:both_ways`); `oneway` by `parse_oneway`, which `junction` implies;
// the width is `carriageway_width` (`width:carriageway`, then `width`, then `est_width`).
const DRIVING: Keys = Keys {
    kind: &["highway", "lanes", "lanes:forward", "lanes:backward", "lanes:both_ways", "oneway", "junction"],
    width: &["width:carriageway", "width", "est_width"],
    fallback: &[],
};

// Bike lanes: `parse_cycleway_lanes` and `parse_side_lanes` (muv-osm `highway/side_lanes.rs`) read `cycleway`,
// `cycleway:both` and `cycleway:<side>`, with `oneway`, `segregated` and `width` of the side, else of `both`, else of
// `cycleway` itself; `cycleway:lanes` and `bicycle:lanes` (and their `:forward` and `:backward`) take a side's lane away.
// The importer rewrites the `separate` values (`explicit_cycleways`) and adds `cycleway:<side>:oneway` (`two_way_tracks`).
const BIKE: Keys = Keys {
    kind: &[
        "cycleway",
        "cycleway:both",
        "cycleway:{side}",
        "cycleway:oneway",
        "cycleway:both:oneway",
        "cycleway:{side}:oneway",
        "cycleway:both:segregated",
        "cycleway:{side}:segregated",
        "cycleway:lanes",
        "cycleway:lanes:forward",
        "cycleway:lanes:backward",
        "bicycle:lanes",
        "bicycle:lanes:forward",
        "bicycle:lanes:backward",
    ],
    width: &["cycleway:{side}:width", "cycleway:both:width", "cycleway:width"],
    fallback: &[],
};

// Parking lanes: `parse_lane` (muv-osm `lanes/parking.rs`) reads `parking:<side>` or `parking:both`, with their
// `orientation` and `width`; `parse_legacy_lane` reads `parking:lane:<side>` and `parking:lane:both`.
const PARKING: Keys = Keys {
    kind: &["parking:both", "parking:{side}", "parking:both:orientation", "parking:{side}:orientation", "parking:lane:both", "parking:lane:{side}"],
    width: &["parking:{side}:width", "parking:both:width"],
    fallback: &[],
};

// Sidewalks: `parse_sidewalk_lanes` (muv-osm `highway/side_lanes.rs`) reads `sidewalk` (as a whole), `sidewalk:both`
// and `sidewalk:<side>`, with `segregated` and `width` as for bike lanes; the importer rewrites `separate`
// (`explicit_sidewalks`). Where none is tagged the importer infers a sidewalk (`has_likely_sidewalk`,
// `importer/lanes/beside.rs`) from `highway`, `foot`, `junction`, `oneway` and `dual_carriageway`.
const SIDEWALK: Keys = Keys {
    kind: &["sidewalk", "sidewalk:both", "sidewalk:{side}", "sidewalk:both:segregated", "sidewalk:{side}:segregated"],
    width: &["sidewalk:{side}:width", "sidewalk:both:width", "sidewalk:width"],
    fallback: &["highway", "foot", "junction", "oneway", "dual_carriageway"],
};

// Bus lanes: `highway` as for travel lanes; `parse_busway_lanes` and `parse_bus_bay_lanes` (muv-osm
// `highway/side_lanes.rs`) read `busway` and `bus_bay` as `cycleway` is read; `highway_lanes` lets `bus:lanes` and
// `psv:lanes` take a busway away, and `IndividualParser::mask_outer` reads `lanes:bus` and `lanes:psv`.
const BUS: Keys = Keys {
    kind: &[
        "highway",
        "busway",
        "busway:both",
        "busway:{side}",
        "bus_bay",
        "bus_bay:both",
        "bus_bay:{side}",
        "bus:lanes",
        "psv:lanes",
        "lanes:bus",
        "lanes:psv",
    ],
    width: &["busway:{side}:width", "busway:both:width", "busway:width", "bus_bay:{side}:width", "bus_bay:both:width"],
    fallback: &[],
};

// Buffers: the importer (`Way::buffer`, `importer/lanes/beside.rs`) makes a buffer of the width `cycleway:<side>:buffer` says,
// else `cycleway:both:buffer`, else `cycleway:buffer`. Nothing reads a key for a planting strip: the importer and
// osm2streets say none, so a strip is decided by the same keys.
// The few buffers beside a sidewalk, a shoulder or a busway have keys of their own, in the same form. Known limit: on a
// side that has buffers of two kinds, both are said to come from the first.
const BUFFER: Keys = Keys {
    kind: &[],
    width: &[
        "cycleway:{side}:buffer",
        "cycleway:both:buffer",
        "cycleway:buffer",
        "sidewalk:{side}:buffer",
        "sidewalk:both:buffer",
        "sidewalk:buffer",
        "shoulder:{side}:buffer",
        "shoulder:both:buffer",
        "shoulder:buffer",
        "busway:{side}:buffer",
        "busway:both:buffer",
        "busway:buffer",
    ],
    fallback: &[],
};

fn keys_of(kind: LaneKind) -> Option<&'static Keys> {
    match kind {
        LaneKind::Driving => Some(&DRIVING),
        LaneKind::Bike => Some(&BIKE),
        LaneKind::Parking => Some(&PARKING),
        LaneKind::Sidewalk => Some(&SIDEWALK),
        LaneKind::Bus => Some(&BUS),
        LaneKind::Buffer => Some(&BUFFER),
        LaneKind::Other => None,
    }
}

/// The side of its road, `left` or `right`, that a way's own side is: `side` as the way runs, which is the road's other
/// side where the way is drawn against it. A piece in the middle of its road has no side.
fn way_side(side: RoadSide, way: &ReadWay) -> Option<&'static str> {
    match (side, way.against) {
        (RoadSide::Middle, _) => None,
        (RoadSide::Left, false) | (RoadSide::Right, true) => Some("left"),
        (RoadSide::Right, false) | (RoadSide::Left, true) => Some("right"),
    }
}

/// `keys` with `{side}` made `side`, leaving out those that need a side where there is none.
fn with_side(keys: &'static [&'static str], side: Option<&'static str>) -> impl Iterator<Item = String> {
    keys.iter().filter_map(move |key| match (key.contains("{side}"), side) {
        (false, _) => Some((*key).to_string()),
        (true, Some(side)) => Some(key.replace("{side}", side)),
        (true, None) => None,
    })
}

/// The OSM tags that decided a piece, and the one that gave its width.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Deciding {
    /// The tags of the way that decided the piece, as the tables list them, with their values; a width is not among them.
    pub kind: Vec<(String, String)>,
    /// The first tag the way has that gives the piece's width, of its own kind's keys: a buffer's keys give no other
    /// kind of piece its width.
    pub width: Option<(String, String)>,
    /// Whether the way gives the width of the piece's kind by side (`{side}` keys) and the piece, in the middle of its
    /// road, has no side to read it by.
    pub width_by_side: bool,
}

/// The tags in `tags` (the way's) that decided the piece `source` was read from: for each kind of lane among
/// `source.lanes`, the keys of its table that decide it, and the first of its width keys that the way has. A key that
/// needs a side is that of the way's own side. A buffer merged into a piece of another kind says nothing of its width.
pub fn deciding(source: &PieceSource, way: &ReadWay, tags: &BTreeMap<String, String>) -> Deciding {
    let side = way_side(source.side, way);
    let mut found = Deciding::default();
    let mut kinds: Vec<LaneKind> = Vec::new();
    for lane in &source.lanes {
        if !kinds.contains(&lane.kind) {
            kinds.push(lane.kind);
        }
    }
    let has = |key: &String| tags.get(key).map(|value| (key.clone(), value.clone()));
    // the piece's own kinds, whose keys give its width: a buffer's only where the piece is nothing but buffers
    let buffer_only = kinds.iter().all(|&kind| kind == LaneKind::Buffer);
    for kind in kinds {
        let Some(table) = keys_of(kind) else { continue };
        let own = buffer_only || kind != LaneKind::Buffer;
        let mut present: Vec<(String, String)> = with_side(table.kind, side).filter_map(|key| has(&key)).collect();
        if present.is_empty() {
            present = with_side(table.fallback, side).filter_map(|key| has(&key)).collect();
        }
        if own && found.width.is_none() {
            found.width = with_side(table.width, side).find_map(|key| has(&key));
        }
        if own && side.is_none() {
            found.width_by_side |= ["left", "right"]
                .into_iter()
                .any(|either| table.width.iter().any(|key| key.contains("{side}") && tags.contains_key(&key.replace("{side}", either))));
        }
        for tag in present {
            if !found.kind.contains(&tag) {
                found.kind.push(tag);
            }
        }
    }
    found
}

/// The values of `separation` that say something physical stands between a bike lane and the traffic. The editor draws
/// each as a curb with posts, the one thing it has for them, where only buffers, or nothing, lie between the lane and
/// the road. Known limit: the wiki's `bump`, `vertical_panel`, `greenery`, `hedge` and `tree_row` are not read (on no street of Montréal, Toronto or Vancouver in 2026-12).
const PHYSICAL: [&str; 6] = ["flex_post", "bollard", "kerb", "curb", "jersey_barrier", "planter"];

/// Whether a bike lane's way says that something physical separates its side from the traffic: the first of
/// `cycleway:<side>:separation`, `cycleway:both:separation` and `cycleway:separation` that it has, or one of them for
/// the lane's left or right edge. Which of the two faces the traffic is tagged both ways round, so a curb there may be
/// the sidewalk's and is not counted.
fn is_separated(side: Option<&'static str>, tags: &BTreeMap<String, String>) -> bool {
    let keys: Vec<String> = with_side(&["cycleway:{side}:separation", "cycleway:both:separation", "cycleway:separation"], side).collect();
    let says = |key: &String, a_curb_too: bool| {
        tags.get(key).is_some_and(|value| value.split(';').map(str::trim).any(|v| PHYSICAL.contains(&v) && (a_curb_too || !matches!(v, "kerb" | "curb"))))
    };
    keys.iter().find(|key| tags.contains_key(*key)).is_some_and(|key| says(key, true))
        || keys.iter().flat_map(|key| [format!("{key}:left"), format!("{key}:right")]).any(|edge| says(&edge, false))
}

/// For each of `pieces(lanes)`, in order, whether it has the curb its kind starts with. Only a bike lane may have none:
/// it has one where the road has a curb between it and a road lane (a track), or where the `separation` of its side
/// names something physical (`is_separated`). `road`, `lanes` and `ways` are as in `piece_sources`. Known limit: a bike
/// lane in the middle of its road has no side, so a tag of one side is not read for it.
pub fn bike_curbs(road: &Road, lanes: &[Lane], ways: &[SourceWay]) -> Vec<bool> {
    // whether a curb is among the buffers a bike lane has before the next lane, one of the road
    let behind_a_curb = |beyond: &mut dyn Iterator<Item = &Lane>| {
        let mut curb = false;
        for lane in beyond {
            match lane.kind {
                LaneKind::Buffer => curb |= lane.buffer_type == Some(BufferType::Curb),
                LaneKind::Driving | LaneKind::Parking | LaneKind::Bus => return curb,
                _ => return false,
            }
        }
        false
    };
    let tags_of = |way: &ReadWay| ways.binary_search_by_key(&way.id, |w| w.id).ok().map(|i| &ways[i].tags);
    piece_sources(road, lanes, ways)
        .iter()
        .zip(piece_lanes(lanes))
        .map(|(source, of)| {
            let Some(bike) = of.into_iter().find(|&i| lanes[i].kind == LaneKind::Bike) else { return true };
            behind_a_curb(&mut lanes[..bike].iter().rev())
                || behind_a_curb(&mut lanes[bike + 1..].iter())
                || source.ways.iter().any(|way| tags_of(way).is_some_and(|tags| is_separated(way_side(source.side, way), tags)))
        })
        .collect()
}

/// Where the importer read a tag of a way otherwise than OpenStreetMap says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rewrite {
    /// The sidewalk of this side is mapped as a way of its own; the importer still draws it beside the road.
    SidewalkSeparate { key: String },
    /// The bike track of this side is mapped as a way of its own and read as a track beside the road.
    CyclewaySeparate { key: String },
    /// The way of this side's bike track runs both ways (a cycleway's default), so the importer reads the road as
    /// tagged `cycleway:<side>:oneway=no`.
    TwoWayTrack { key: String },
}

/// The importer's rewrites (`explicit_sidewalks`, `explicit_cycleways`, `two_way_tracks`) that bear on the piece
/// `source` was read from, for the way's own side.
pub fn rewrites(source: &PieceSource, way: &ReadWay, tags: &BTreeMap<String, String>) -> Vec<Rewrite> {
    let Some(side) = way_side(source.side, way) else {
        return Vec::new();
    };
    let has_lane = |kind: LaneKind| source.lanes.iter().any(|l| l.kind == kind);
    // the most precise of the side's key, `both` and the bare key, as the importer reads them
    let separate = |base: &str| {
        [format!("{base}:{side}"), format!("{base}:both"), base.to_string()]
            .into_iter()
            .find(|key| tags.contains_key(key))
            .filter(|key| tags[key] == "separate")
    };
    let mut found = Vec::new();
    if has_lane(LaneKind::Sidewalk) {
        found.extend(separate("sidewalk").map(|key| Rewrite::SidewalkSeparate { key }));
    }
    if has_lane(LaneKind::Bike) && !source.tracks.is_empty() {
        found.extend(separate("cycleway").map(|key| Rewrite::CyclewaySeparate { key }));
    }
    let two_way = source.lanes.iter().any(|l| l.kind == LaneKind::Bike && l.direction == Direction::Both);
    let said_no = |key: String| tags.get(&key).is_some_and(|v| v == "no");
    if two_way && !source.tracks.is_empty() && !said_no(format!("cycleway:{side}:oneway")) && !said_no("cycleway:both:oneway".to_string()) {
        found.push(Rewrite::TwoWayTrack { key: format!("cycleway:{side}:oneway") });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PieceSource {
        PieceSource {
            kind: 2,
            read_width_mm: 3_000,
            width_mm: 3_300,
            direction: Some(0),
            variants: Vec::new(),
            side: RoadSide::Left,
            lanes: vec![ReadLane { kind: LaneKind::Driving, direction: Direction::Forward, width_mm: 3_000, buffer_type: None }],
            ways: vec![ReadWay { id: 7, version: Some(3), against: true }],
            tracks: vec![WayRef::with_version(9, 1)],
        }
    }

    #[test]
    fn a_piece_source_is_kept_and_read_back_as_written() {
        let text = serde_json::to_string(&sample()).unwrap();
        assert!(text.contains(r#""side":"left""#), "{text}");
        assert!(text.contains(r#""against":true"#), "{text}");
        assert_eq!(serde_json::from_str::<PieceSource>(&text).unwrap(), sample());
    }

    #[test]
    fn the_windows_a_piece_was_read_with_are_kept_and_written_only_when_there_are_some() {
        let text = serde_json::to_string(&sample()).unwrap();
        assert!(!text.contains("variants"), "{text}");
        assert!(serde_json::from_str::<PieceSource>(&text).unwrap().variants.is_empty());
        let window = Variant { kind: 4, material: 0, direction: Some(0), from_min: 360, to_min: 600, days: Some("Mo-Fr".into()) };
        let timed = PieceSource { variants: vec![window], ..sample() };
        let text = serde_json::to_string(&timed).unwrap();
        assert!(text.contains(r#""variants":[{"kind":4"#), "{text}");
        assert_eq!(serde_json::from_str::<PieceSource>(&text).unwrap(), timed);
    }

    #[test]
    fn a_way_that_runs_with_its_road_writes_no_against() {
        let way = ReadWay { id: 7, version: None, against: false };
        let text = serde_json::to_string(&way).unwrap();
        assert!(!text.contains("against"), "{text}");
        assert_eq!(serde_json::from_str::<ReadWay>(&text).unwrap(), way);
    }

    use crate::{Edge, NodeId, Provenance, RoadId, RoadType, Zone};
    use std::collections::BTreeMap;

    fn road(refs: Vec<WayRef>, against: Vec<u32>) -> Road {
        Road {
            buses: Vec::new(),
            edge: Edge { id: RoadId(1), from: NodeId(1), to: NodeId(2) },
            provenance: Provenance::of_ways(refs),
            against,
            name: "Main".into(),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(Vec::new())],
            points: Vec::new(),
        }
    }

    fn lane(kind: LaneKind, direction: Direction, width_m: f64) -> Lane {
        Lane { kind, direction, width_m, buffer_type: None, windows: vec![], ways: Vec::new(), tracks: Vec::new(), shape: vec![] }
    }

    fn curb(width_m: f64) -> Lane {
        Lane { buffer_type: Some(BufferType::Curb), ..lane(LaneKind::Buffer, Direction::Both, width_m) }
    }

    fn way(id: i64, version: Option<i32>) -> SourceWay {
        SourceWay { id, version, tags: BTreeMap::new() }
    }

    #[test]
    fn a_piece_names_the_lanes_it_was_made_of_as_read() {
        let lanes = vec![
            lane(LaneKind::Sidewalk, Direction::Both, 2.0),
            curb(0.15),
            lane(LaneKind::Driving, Direction::Forward, 3.5),
            lane(LaneKind::Driving, Direction::Backward, 3.5),
        ];
        let sources = piece_sources(&road(vec![WayRef::new(1)], vec![]), &lanes, &[]);
        assert_eq!(
            sources[0].lanes,
            [
                ReadLane { kind: LaneKind::Sidewalk, direction: Direction::Both, width_mm: 2_000, buffer_type: None },
                ReadLane { kind: LaneKind::Buffer, direction: Direction::Both, width_mm: 150, buffer_type: Some(BufferType::Curb) },
            ]
        );
        assert_eq!(sources.len(), pieces(&lanes).len());
        assert_eq!(sources[0].kind, pieces(&lanes)[0].kind);
        assert_eq!(sources[0].read_width_mm, pieces(&lanes)[0].width_mm);
        assert_eq!(sources[0].width_mm, sources[0].read_width_mm);
    }

    #[test]
    fn pieces_before_the_road_lanes_are_left_after_them_right_and_between_middle() {
        let lanes = vec![
            lane(LaneKind::Sidewalk, Direction::Both, 2.0),
            lane(LaneKind::Bike, Direction::Forward, 1.5),
            lane(LaneKind::Driving, Direction::Forward, 3.5),
            lane(LaneKind::Other, Direction::Both, 2.0),
            lane(LaneKind::Driving, Direction::Backward, 3.5),
            lane(LaneKind::Parking, Direction::Backward, 2.5),
            lane(LaneKind::Sidewalk, Direction::Both, 2.0),
        ];
        let sides: Vec<RoadSide> = piece_sources(&road(vec![WayRef::new(1)], vec![]), &lanes, &[]).iter().map(|s| s.side).collect();
        assert_eq!(sides, [RoadSide::Left, RoadSide::Left, RoadSide::Middle, RoadSide::Middle, RoadSide::Middle, RoadSide::Right, RoadSide::Right]);
    }

    #[test]
    fn a_piece_names_its_lanes_ways_with_their_versions_and_direction() {
        let mut driving = lane(LaneKind::Driving, Direction::Forward, 3.5);
        driving.ways = vec![0, 1];
        let road = road(vec![WayRef::with_version(100, 3), WayRef::with_version(200, 7)], vec![1]);
        let sources = piece_sources(&road, &[driving], &[]);
        assert_eq!(sources[0].ways, [ReadWay { id: 100, version: Some(3), against: false }, ReadWay { id: 200, version: Some(7), against: true }]);
    }

    #[test]
    fn the_median_of_a_divided_street_names_no_way() {
        let median = lane(LaneKind::Other, Direction::Both, 2.0);
        let sources = piece_sources(&road(vec![WayRef::new(1)], vec![]), &[median], &[]);
        assert!(sources[0].ways.is_empty());
    }

    #[test]
    fn a_bike_lane_from_a_track_names_the_track_with_the_version_the_network_holds() {
        let mut bike = lane(LaneKind::Bike, Direction::Forward, 1.5);
        bike.tracks = vec![9002, 9001];
        let sources = piece_sources(&road(vec![WayRef::new(1)], vec![]), &[bike], &[way(9001, Some(4))]);
        assert_eq!(sources[0].tracks, [WayRef::with_version(9001, 4), WayRef::new(9002)]);
    }

    /// Lanes from their letters, all of them way 0's: `D` driving, `P` parking, `U` a bus lane, `B` a bike lane, `T` a track as wide as
    /// a bike lane may be, `S` a sidewalk, `|` a curb, `:` a painted buffer.
    fn lanes_of(letters: &str) -> Vec<Lane> {
        let one = |letter| match letter {
            'D' => lane(LaneKind::Driving, Direction::Forward, 3.0),
            'P' => lane(LaneKind::Parking, Direction::Forward, 2.4),
            'U' => lane(LaneKind::Bus, Direction::Forward, 3.2),
            'B' => lane(LaneKind::Bike, Direction::Forward, 1.5),
            'T' => lane(LaneKind::Bike, Direction::Both, 3.0),
            'S' => lane(LaneKind::Sidewalk, Direction::Both, 1.5),
            '|' => curb(0.1),
            ':' => Lane { buffer_type: Some(BufferType::Stripes), ..curb(0.5) },
            other => panic!("{other} is no lane"),
        };
        letters.chars().map(|letter| Lane { ways: vec![0], ..one(letter) }).collect()
    }

    /// Whether each bike lane among `letters` has a curb, where their way is tagged so and drawn against its road or not.
    fn bikes_curbed(letters: &str, against: bool, pairs: &[(&str, &str)]) -> Vec<bool> {
        let lanes = lanes_of(letters);
        let road = road(vec![WayRef::new(7)], if against { vec![0] } else { Vec::new() });
        let curbs = bike_curbs(&road, &lanes, &[SourceWay { tags: tags(pairs), ..way(7, None) }]);
        let bike = crate::catalogue::kind_index("bike").unwrap();
        pieces(&lanes).iter().zip(curbs).filter(|(piece, _)| piece.kind == bike).map(|(_, curbed)| curbed).collect()
    }

    #[test]
    fn a_painted_bike_lane_has_no_curb() {
        // the curb of the sidewalk beyond is not the bike lane's; nor is there one beside parking
        for letters in ["DDB|S", "DDPB|S", "DBP|S", "DD:B|S", "DB"] {
            assert_eq!(bikes_curbed(letters, false, &[]), [false], "{letters}");
        }
    }

    #[test]
    fn a_track_has_the_curb_the_network_has() {
        // past a painted buffer too, and where the track is as wide as it may be, so that its curb went to the road
        for letters in ["DD|BS", "SB|DD", "DP|BS", "DU|BS", "DD|:BS", "DD:|BS", "DD|T"] {
            assert_eq!(bikes_curbed(letters, false, &[]), [true], "{letters}");
        }
        // of two side by side, the one beside the road
        assert_eq!(bikes_curbed("DD|BBS", false, &[]), [true, false]);
        assert_eq!(bikes_curbed("SBB|DD", false, &[]), [false, true]);
    }

    #[test]
    fn something_physical_in_the_separation_tag_is_a_curb() {
        let curbed = |value| bikes_curbed("DDB", false, &[("cycleway:right:separation", value)]);
        for value in ["flex_post", "bollard", "kerb", "curb", "jersey_barrier", "planter", "no;flex_post", "kerb; planter"] {
            assert_eq!(curbed(value), [true], "{value}");
        }
        for value in ["no", "buffer", "solid_line", "dashed_line", "parking_lane", ""] {
            assert_eq!(curbed(value), [false], "{value}");
        }
    }

    #[test]
    fn the_separation_of_a_side_is_that_sides() {
        let right = [("cycleway:right:separation", "flex_post")];
        assert_eq!(bikes_curbed("BDDB", false, &right), [false, true]);
        assert_eq!(bikes_curbed("BDDB", true, &right), [true, false], "a way drawn against its road");
        for key in ["cycleway:both:separation", "cycleway:separation"] {
            assert_eq!(bikes_curbed("BDDB", false, &[(key, "bollard")]), [true, true], "{key}");
            assert_eq!(bikes_curbed("BDDB", false, &[(key, "bollard"), ("cycleway:right:separation", "no")]), [true, false], "{key}");
        }
        let both_first = [("cycleway:both:separation", "no"), ("cycleway:separation", "bollard")];
        assert_eq!(bikes_curbed("BDDB", false, &both_first), [false, false]);
    }

    #[test]
    fn an_edge_named_kerb_may_be_the_sidewalks() {
        let curbed = |key, value| bikes_curbed("DDB", false, &[(key, value)]);
        for key in ["cycleway:right:separation:right", "cycleway:both:separation:right", "cycleway:separation:left"] {
            assert_eq!(curbed(key, "kerb"), [false], "{key}");
            assert_eq!(curbed(key, "curb"), [false], "{key}");
            assert_eq!(curbed(key, "kerb;flex_post"), [true], "{key}");
        }
        assert_eq!(curbed("cycleway:left:separation:right", "flex_post"), [false], "the other side's");
        // posts on one edge stand there whatever the side as a whole says
        let both = [("cycleway:right:separation", "no"), ("cycleway:right:separation:left", "flex_post")];
        assert_eq!(bikes_curbed("DDB", false, &both), [true]);
    }

    #[test]
    fn a_bike_lane_in_the_middle_of_its_road_reads_no_tag_of_one_side() {
        for (key, curbed) in [("cycleway:right:separation", false), ("cycleway:both:separation", true), ("cycleway:separation", true)] {
            assert_eq!(bikes_curbed("DBD", false, &[(key, "bollard")]), [curbed], "{key}");
        }
    }

    #[test]
    fn one_separated_way_of_a_bike_lanes_several_is_enough_and_one_the_network_lacks_says_nothing() {
        let mut lanes = lanes_of("DB");
        lanes[1].ways = vec![0, 1];
        let road = road(vec![WayRef::new(7), WayRef::new(8)], vec![]);
        let posts = SourceWay { tags: tags(&[("cycleway:right:separation", "flex_post")]), ..way(8, None) };
        assert_eq!(bike_curbs(&road, &lanes, &[way(7, None), posts]), [true, true]);
        assert_eq!(bike_curbs(&road, &lanes, &[way(7, None)]), [true, false]);
    }

    #[test]
    fn a_piece_that_is_no_bike_lane_keeps_its_curb() {
        assert_eq!(bike_curbs(&road(vec![WayRef::new(7)], vec![]), &lanes_of("S|DD|S"), &[]), [true; 4]);
    }

    #[test]
    fn a_curbside_bus_lane_is_on_its_side_and_a_centre_one_in_the_middle() {
        let r = road(vec![WayRef::new(1)], vec![]);
        let sides = |kinds: &[LaneKind]| -> Vec<RoadSide> {
            let lanes: Vec<Lane> = kinds.iter().map(|&k| lane(k, Direction::Forward, 3.0)).collect();
            piece_sources(&r, &lanes, &[]).iter().map(|s| s.side).collect()
        };
        let (b, d) = (LaneKind::Bus, LaneKind::Driving);
        assert_eq!(sides(&[b, d, d, b]), [RoadSide::Left, RoadSide::Middle, RoadSide::Middle, RoadSide::Right]);
        assert_eq!(sides(&[d, b, d])[1], RoadSide::Middle);
    }

    fn read(kind: LaneKind, direction: Direction) -> ReadLane {
        ReadLane { kind, direction, width_mm: 2_000, buffer_type: None }
    }

    fn piece_of(side: RoadSide, lanes: Vec<ReadLane>) -> PieceSource {
        PieceSource { kind: 0, read_width_mm: 2_000, width_mm: 2_000, direction: None, variants: Vec::new(), side, lanes, ways: Vec::new(), tracks: Vec::new() }
    }

    fn piece(side: RoadSide, kind: LaneKind) -> PieceSource {
        piece_of(side, vec![read(kind, Direction::Forward)])
    }

    fn tags(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn with(way: bool) -> ReadWay {
        ReadWay { id: 1, version: None, against: way }
    }

    fn pairs(d: &Deciding) -> Vec<(&str, &str)> {
        d.kind.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
    }

    #[test]
    fn a_bike_lane_on_the_left_is_decided_by_the_left_cycleway_keys() {
        let t = tags(&[
            ("cycleway:left", "lane"),
            ("cycleway:right", "track"),
            ("cycleway:left:oneway", "no"),
            ("cycleway:right:oneway", "yes"),
            ("parking:left", "lane"),
        ]);
        let d = deciding(&piece(RoadSide::Left, LaneKind::Bike), &with(false), &t);
        assert_eq!(pairs(&d), [("cycleway:left", "lane"), ("cycleway:left:oneway", "no")]);
        assert_eq!(d.width, None);
    }

    #[test]
    fn a_bike_lane_on_the_right_is_decided_by_the_right_cycleway_keys() {
        let t = tags(&[
            ("cycleway:left", "lane"),
            ("cycleway:right", "track"),
            ("cycleway:right:width", "1.8"),
            ("cycleway:left:width", "1.2"),
            ("cycleway", "lane"),
            ("cycleway:both", "lane"),
        ]);
        let d = deciding(&piece(RoadSide::Right, LaneKind::Bike), &with(false), &t);
        assert_eq!(pairs(&d), [("cycleway", "lane"), ("cycleway:both", "lane"), ("cycleway:right", "track")]);
        assert_eq!(d.width, Some(("cycleway:right:width".to_string(), "1.8".to_string())));
    }

    #[test]
    fn a_parking_lane_on_the_left_is_decided_by_the_left_parking_keys() {
        let t = tags(&[
            ("parking:left", "lane"),
            ("parking:right", "no"),
            ("parking:left:orientation", "parallel"),
            ("parking:lane:left", "parallel"),
            ("parking:lane:right", "no"),
            ("sidewalk:left", "yes"),
        ]);
        let d = deciding(&piece(RoadSide::Left, LaneKind::Parking), &with(false), &t);
        assert_eq!(pairs(&d), [("parking:left", "lane"), ("parking:left:orientation", "parallel"), ("parking:lane:left", "parallel")]);
    }

    #[test]
    fn a_parking_lane_on_the_right_is_decided_by_the_right_parking_keys() {
        let t = tags(&[("parking:both", "lane"), ("parking:left:width", "2"), ("parking:right:width", "2.4"), ("highway", "residential")]);
        let d = deciding(&piece(RoadSide::Right, LaneKind::Parking), &with(false), &t);
        assert_eq!(pairs(&d), [("parking:both", "lane")]);
        assert_eq!(d.width, Some(("parking:right:width".to_string(), "2.4".to_string())));
    }

    #[test]
    fn a_sidewalk_on_the_left_is_decided_by_the_left_sidewalk_keys() {
        let t = tags(&[("sidewalk", "both"), ("sidewalk:left", "yes"), ("sidewalk:right", "no"), ("highway", "residential")]);
        let d = deciding(&piece(RoadSide::Left, LaneKind::Sidewalk), &with(false), &t);
        assert_eq!(pairs(&d), [("sidewalk", "both"), ("sidewalk:left", "yes")]);
    }

    #[test]
    fn a_sidewalk_on_the_right_is_decided_by_the_right_sidewalk_keys() {
        let t = tags(&[("sidewalk:left", "yes"), ("sidewalk:right", "yes"), ("sidewalk:right:width", "2.5"), ("sidewalk:left:width", "1")]);
        let d = deciding(&piece(RoadSide::Right, LaneKind::Sidewalk), &with(false), &t);
        assert_eq!(pairs(&d), [("sidewalk:right", "yes")]);
        assert_eq!(d.width, Some(("sidewalk:right:width".to_string(), "2.5".to_string())));
    }

    #[test]
    fn a_sidewalk_nobody_tagged_is_decided_by_what_osm2streets_infers_it_from() {
        let t = tags(&[("highway", "residential"), ("oneway", "yes"), ("name", "Main")]);
        let d = deciding(&piece(RoadSide::Left, LaneKind::Sidewalk), &with(false), &t);
        assert_eq!(pairs(&d), [("highway", "residential"), ("oneway", "yes")]);
        let tagged = tags(&[("sidewalk", "both"), ("highway", "residential")]);
        assert_eq!(pairs(&deciding(&piece(RoadSide::Left, LaneKind::Sidewalk), &with(false), &tagged)), [("sidewalk", "both")]);
    }

    #[test]
    fn a_bus_lane_is_decided_by_highway_and_the_busway_keys_of_its_side() {
        let t =
            tags(&[("highway", "primary"), ("busway:right", "lane"), ("busway:left", "lane"), ("busway:right:width", "3.2"), ("bus:lanes", "designated|yes")]);
        let d = deciding(&piece(RoadSide::Right, LaneKind::Bus), &with(false), &t);
        assert_eq!(pairs(&d), [("highway", "primary"), ("busway:right", "lane"), ("bus:lanes", "designated|yes")]);
        assert_eq!(d.width, Some(("busway:right:width".to_string(), "3.2".to_string())));
        let middle = deciding(&piece(RoadSide::Middle, LaneKind::Bus), &with(false), &t);
        assert_eq!(pairs(&middle), [("highway", "primary"), ("bus:lanes", "designated|yes")]);
    }

    #[test]
    fn a_travel_lane_is_decided_by_the_ways_lane_counts_and_oneway() {
        let t = tags(&[
            ("highway", "secondary"),
            ("lanes", "3"),
            ("lanes:forward", "2"),
            ("lanes:backward", "1"),
            ("oneway", "no"),
            ("width", "9"),
            ("cycleway:left", "lane"),
        ]);
        let d = deciding(&piece(RoadSide::Middle, LaneKind::Driving), &with(false), &t);
        assert_eq!(pairs(&d), [("highway", "secondary"), ("lanes", "3"), ("lanes:forward", "2"), ("lanes:backward", "1"), ("oneway", "no")]);
        assert_eq!(d.width, Some(("width".to_string(), "9".to_string())));
    }

    #[test]
    fn a_travel_lanes_width_is_the_carriageways_where_tagged() {
        let t = tags(&[("highway", "primary"), ("width", "9"), ("width:carriageway", "7")]);
        let d = deciding(&piece(RoadSide::Middle, LaneKind::Driving), &with(false), &t);
        assert_eq!(d.width, Some(("width:carriageway".to_string(), "7".to_string())));
    }

    #[test]
    fn a_buffer_is_decided_by_the_buffer_keys_of_its_side() {
        let t = tags(&[("cycleway:left:buffer", "0.5"), ("cycleway:right:buffer", "0.75"), ("cycleway:right", "track")]);
        let d = deciding(&piece(RoadSide::Right, LaneKind::Buffer), &with(false), &t);
        assert!(pairs(&d).is_empty());
        assert_eq!(d.width, Some(("cycleway:right:buffer".to_string(), "0.75".to_string())));
    }

    #[test]
    fn a_buffer_beside_a_sidewalk_a_shoulder_or_a_busway_is_decided_by_its_own_key() {
        for beside in ["sidewalk", "shoulder", "busway"] {
            for key in [format!("{beside}:right:buffer"), format!("{beside}:both:buffer"), format!("{beside}:buffer")] {
                let d = deciding(&piece(RoadSide::Right, LaneKind::Buffer), &with(false), &tags(&[(&key, "1")]));
                assert_eq!(d.width, Some((key, "1".to_string())));
            }
        }
    }

    #[test]
    fn a_planting_strip_is_decided_by_the_buffer_keys_of_its_side() {
        let mut source = piece(RoadSide::Left, LaneKind::Buffer);
        source.lanes[0].buffer_type = Some(BufferType::Planters);
        let t = tags(&[("cycleway:left:buffer", "1.5"), ("cycleway:right:buffer", "0.5")]);
        let d = deciding(&source, &with(false), &t);
        assert!(pairs(&d).is_empty());
        assert_eq!(d.width, Some(("cycleway:left:buffer".to_string(), "1.5".to_string())));
    }

    #[test]
    fn a_median_has_no_deciding_tag() {
        let t = tags(&[("highway", "primary"), ("lanes", "2"), ("cycleway:left", "lane")]);
        assert_eq!(deciding(&piece(RoadSide::Middle, LaneKind::Other), &with(false), &t), Deciding::default());
        assert_eq!(deciding(&piece_of(RoadSide::Middle, Vec::new()), &with(false), &t), Deciding::default());
    }

    #[test]
    fn a_piece_of_several_lanes_gets_each_kinds_keys_once() {
        let source = piece_of(
            RoadSide::Left,
            vec![read(LaneKind::Bike, Direction::Forward), read(LaneKind::Buffer, Direction::Both), read(LaneKind::Bike, Direction::Forward)],
        );
        let t = tags(&[("cycleway:left", "track"), ("cycleway:left:buffer", "0.5")]);
        let d = deciding(&source, &with(false), &t);
        assert_eq!(pairs(&d), [("cycleway:left", "track")]);
        assert_eq!(d.width, None, "a buffer's width is not that of the bike lane it is part of");
    }

    #[test]
    fn a_pieces_width_is_read_from_its_own_kinds_keys_not_its_buffers() {
        // the curb buffer comes first, as it does left of the lane
        let source = piece_of(RoadSide::Left, vec![read(LaneKind::Buffer, Direction::Both), read(LaneKind::Bike, Direction::Forward)]);
        let t = tags(&[("cycleway:left:buffer", "0.5"), ("cycleway:left:width", "1.8")]);
        assert_eq!(deciding(&source, &with(false), &t).width, Some(("cycleway:left:width".to_string(), "1.8".to_string())));
    }

    #[test]
    fn a_middle_piece_does_not_match_a_width_given_by_side() {
        let t = tags(&[("busway:right:width", "3.2")]);
        let d = deciding(&piece(RoadSide::Middle, LaneKind::Bus), &with(false), &t);
        assert_eq!((d.width, d.width_by_side), (None, true));
        for (source, t) in [
            (piece(RoadSide::Middle, LaneKind::Bus), tags(&[("highway", "primary")])),
            (piece(RoadSide::Middle, LaneKind::Driving), tags(&[("busway:right:width", "3.2")])),
            (piece(RoadSide::Left, LaneKind::Bus), t),
        ] {
            assert!(!deciding(&source, &with(false), &t).width_by_side, "{source:?}");
        }
        // a buffer's keys are its own only where the piece is nothing but buffers
        let t = tags(&[("cycleway:left:buffer", "0.5")]);
        let merged = piece_of(RoadSide::Middle, vec![read(LaneKind::Bike, Direction::Forward), read(LaneKind::Buffer, Direction::Both)]);
        assert!(!deciding(&merged, &with(false), &t).width_by_side);
        assert!(deciding(&piece(RoadSide::Middle, LaneKind::Buffer), &with(false), &t).width_by_side);
    }

    #[test]
    fn a_way_drawn_against_the_road_reads_its_other_sides_keys() {
        let t = tags(&[("cycleway:left", "lane"), ("cycleway:right", "track")]);
        let source = piece(RoadSide::Left, LaneKind::Bike);
        assert_eq!(pairs(&deciding(&source, &with(true), &t)), [("cycleway:right", "track")]);
        assert_eq!(pairs(&deciding(&source, &with(false), &t)), [("cycleway:left", "lane")]);
    }

    #[test]
    fn a_tag_the_way_lacks_is_not_listed() {
        let t = tags(&[("cycleway:left", "lane")]);
        let d = deciding(&piece(RoadSide::Left, LaneKind::Bike), &with(false), &t);
        assert_eq!(pairs(&d), [("cycleway:left", "lane")]);
        assert_eq!(deciding(&piece(RoadSide::Left, LaneKind::Parking), &with(false), &t), Deciding::default());
    }

    #[test]
    fn the_width_is_none_where_no_width_key_is_tagged() {
        let t = tags(&[("cycleway:left", "lane"), ("cycleway:right:width", "1.8"), ("width:lanes", "3|3")]);
        assert_eq!(deciding(&piece(RoadSide::Left, LaneKind::Bike), &with(false), &t).width, None);
    }

    #[test]
    fn a_width_key_is_said_as_the_width_not_among_the_kind_keys() {
        let t = tags(&[("cycleway:right", "lane"), ("cycleway:right:width", "1.8")]);
        let d = deciding(&piece(RoadSide::Right, LaneKind::Bike), &with(false), &t);
        assert_eq!(pairs(&d), [("cycleway:right", "lane")]);
        assert_eq!(d.width, Some(("cycleway:right:width".to_string(), "1.8".to_string())));
    }

    fn tracked(side: RoadSide, lanes: Vec<ReadLane>) -> PieceSource {
        PieceSource { tracks: vec![WayRef::new(9)], ..piece_of(side, lanes) }
    }

    #[test]
    fn a_separate_sidewalk_on_its_side_is_a_rewrite() {
        let source = piece(RoadSide::Right, LaneKind::Sidewalk);
        assert_eq!(
            rewrites(&source, &with(false), &tags(&[("sidewalk:right", "separate"), ("sidewalk:left", "yes")])),
            [Rewrite::SidewalkSeparate { key: "sidewalk:right".into() }]
        );
        assert_eq!(rewrites(&source, &with(false), &tags(&[("sidewalk:both", "separate")])), [Rewrite::SidewalkSeparate { key: "sidewalk:both".into() }]);
        assert_eq!(rewrites(&source, &with(false), &tags(&[("sidewalk", "separate")])), [Rewrite::SidewalkSeparate { key: "sidewalk".into() }]);
        assert!(rewrites(&source, &with(false), &tags(&[("sidewalk:left", "separate"), ("sidewalk:right", "yes")])).is_empty());
        assert_eq!(rewrites(&source, &with(true), &tags(&[("sidewalk:left", "separate")])), [Rewrite::SidewalkSeparate { key: "sidewalk:left".into() }]);
    }

    #[test]
    fn a_separate_cycleway_with_tracks_is_a_rewrite() {
        let bike = |direction| vec![read(LaneKind::Bike, direction)];
        let t = tags(&[("cycleway:left", "separate")]);
        assert_eq!(rewrites(&tracked(RoadSide::Left, bike(Direction::Forward)), &with(false), &t), [Rewrite::CyclewaySeparate { key: "cycleway:left".into() }]);
        assert!(rewrites(&piece_of(RoadSide::Left, bike(Direction::Forward)), &with(false), &t).is_empty());
        assert!(rewrites(&tracked(RoadSide::Right, bike(Direction::Forward)), &with(false), &t).is_empty());
    }

    #[test]
    fn a_two_way_track_without_its_oneway_tag_is_a_rewrite() {
        let source = tracked(RoadSide::Right, vec![read(LaneKind::Bike, Direction::Both)]);
        assert_eq!(rewrites(&source, &with(false), &tags(&[("highway", "residential")])), [Rewrite::TwoWayTrack { key: "cycleway:right:oneway".into() }]);
        assert!(rewrites(&source, &with(false), &tags(&[("cycleway:right:oneway", "no")])).is_empty());
        assert!(rewrites(&source, &with(false), &tags(&[("cycleway:both:oneway", "no")])).is_empty());
        let one_way = tracked(RoadSide::Right, vec![read(LaneKind::Bike, Direction::Forward)]);
        assert!(rewrites(&one_way, &with(false), &tags(&[])).is_empty());
        let no_tracks = piece_of(RoadSide::Right, vec![read(LaneKind::Bike, Direction::Both)]);
        assert!(rewrites(&no_tracks, &with(false), &tags(&[])).is_empty());
    }

    #[test]
    fn a_way_saying_nothing_separate_has_no_rewrite() {
        let t = tags(&[("sidewalk", "both"), ("cycleway:left", "lane"), ("cycleway:left:oneway", "no")]);
        for source in [piece(RoadSide::Left, LaneKind::Sidewalk), tracked(RoadSide::Left, vec![read(LaneKind::Bike, Direction::Forward)])] {
            assert!(rewrites(&source, &with(false), &t).is_empty());
        }
        assert!(rewrites(&piece(RoadSide::Middle, LaneKind::Driving), &with(false), &t).is_empty());
    }
}
