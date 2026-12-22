//! What OpenStreetMap a piece of a street was read from, kept with the piece so that the street editor can say it.

use serde::{Deserialize, Serialize};

use std::collections::BTreeSet;

use super::{piece_lanes, pieces};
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
    pub side: RoadSide,
    pub lanes: Vec<ReadLane>,
    pub ways: Vec<ReadWay>,
    /// The ways of the tracks (cycle tracks, footways) the piece was read from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<WayRef>,
}

/// What each of `pieces(lanes)`, in order, was read from: the lanes of `lanes` it was made of (`piece_lanes`), the ways
/// of `road` those lanes came from, and the tracks they were mapped as. `lanes` are those of one of the road's zones.
/// `width_mm` and `direction` are the piece's own, as `read_width_mm` and the direction the editor then overwrites.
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
                .map(|id| match ways.iter().find(|w| w.id == id).and_then(|w| w.version) {
                    Some(version) => WayRef::with_version(id, version),
                    None => WayRef::new(id),
                })
                .collect();
            PieceSource {
                kind: piece.kind,
                read_width_mm: piece.width_mm,
                width_mm: piece.width_mm,
                direction: piece.direction,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PieceSource {
        PieceSource {
            kind: 2,
            read_width_mm: 3_000,
            width_mm: 3_300,
            direction: Some(0),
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
}
