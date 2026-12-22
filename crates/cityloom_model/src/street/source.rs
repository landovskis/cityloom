//! What OpenStreetMap a piece of a street was read from, kept with the piece so that the street editor can say it.

use serde::{Deserialize, Serialize};

use crate::{BufferType, Direction, LaneKind, WayRef};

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
}
