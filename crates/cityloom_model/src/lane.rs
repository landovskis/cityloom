use serde::{Deserialize, Serialize};

use crate::{Hours, Point, Street, Window};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneKind {
    Driving,
    Parking,
    Sidewalk,
    Bike,
    Bus,
    Buffer,
    Other,
}

/// What a `Buffer` lane is made of, osm2streets' own types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BufferType {
    /// Just paint.
    Stripes,
    /// Flex posts, wands, cones.
    FlexPosts,
    /// Planters, with gaps.
    Planters,
    /// A solid barrier.
    JerseyBarrier,
    /// A raised curb.
    Curb,
    /// Non-road surface, between the road and a footpath or within a median: grass.
    Verge,
}

/// Which way a lane runs along its road, from the road's first point to its last. A bike lane can run both ways.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Forward,
    Backward,
    Both,
}

/// A lane of a road, left to right facing from its `from` end to its `to` end.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lane {
    /// What the lane is, except during its `windows`.
    pub kind: LaneKind,
    pub direction: Direction,
    pub width_m: f64,
    /// What a `Buffer` lane is made of, when it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buffer_type: Option<BufferType>,
    /// What else the lane is at certain hours, in order. A lane with none is of its `kind` all day.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<Window>,
    /// The OSM ways the lane was read from, as positions in its road's `provenance`: one, or all the ways osm2streets
    /// read as one road. Empty where it is known from none, such as the median between two carriageways.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ways: Vec<u32>,
    /// The OSM ids of the ways of the bike track, mapped apart from the road (`cycleway:<side>=separate`), that the
    /// lane is; their tags are in the network's `ways`. Empty for any other lane.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<i64>,
    /// The lane's centre line in the road's own coordinates: `x` along the road, `y` across it from its centre line,
    /// left positive. Empty where it has not been laid out; see `Road::lay_out_lanes`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shape: Vec<Point<Street>>,
}

impl Lane {
    /// Makes the lane what it is now only during `hours` (OSM opening hours, `Mo-Fr 06:00-10:00`), and `outside` the
    /// rest of the time. Returns false, and leaves the lane as it is, if the hours cannot be read.
    pub fn only_during(&mut self, hours: &str, outside: LaneKind) -> bool {
        let Some(hours) = Hours::parse(hours) else { return false };
        let kind = self.kind;
        self.windows = hours.into_iter().map(|hours| Window { hours, kind }).collect();
        self.kind = outside;
        true
    }

    /// Whether the two lanes are the same across the road: equal but for the OSM ways each was read from and which
    /// track mapped apart each is, though a lane that is a track and one that is not (a painted lane) differ.
    pub fn same_section(&self, other: &Lane) -> bool {
        let Lane { kind, direction, width_m, buffer_type, windows, ways: _, tracks, shape } = self;
        *kind == other.kind
            && tracks.is_empty() == other.tracks.is_empty()
            && *direction == other.direction
            && *width_m == other.width_m
            && *buffer_type == other.buffer_type
            && *windows == other.windows
            && *shape == other.shape
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bus_lane() -> Lane {
        Lane {
            kind: LaneKind::Bus,
            direction: Direction::Forward,
            width_m: 3.2,
            buffer_type: None,
            windows: vec![],
            ways: vec![],
            tracks: vec![],
            shape: vec![],
        }
    }

    #[test]
    fn a_lane_that_is_of_one_kind_all_day_and_not_laid_out_is_kept_as_its_kind_direction_and_width() {
        let json = serde_json::to_string(&bus_lane()).unwrap();
        assert_eq!(json, r#"{"kind":"bus","direction":"forward","width_m":3.2}"#);
        assert_eq!(serde_json::from_str::<Lane>(&json).unwrap(), bus_lane());
    }

    #[test]
    fn a_bus_lane_made_only_during_hours_is_parking_the_rest_of_the_time_and_is_kept_so() {
        let mut lane = bus_lane();
        assert!(lane.only_during("Mo-Fr 06:00-10:00,14:30-19:00", LaneKind::Parking));
        assert_eq!(lane.kind, LaneKind::Parking);
        let hours: Vec<_> = lane.windows.iter().map(|w| (w.kind, w.hours.from_min, w.hours.to_min)).collect();
        assert_eq!(hours, [(LaneKind::Bus, 360, 600), (LaneKind::Bus, 870, 1140)]);
        let kept = serde_json::to_string(&lane).unwrap();
        assert_eq!(serde_json::from_str::<Lane>(&kept).unwrap(), lane);
    }

    #[test]
    fn hours_that_cannot_be_read_leave_the_lane_alone() {
        let mut lane = bus_lane();
        assert!(!lane.only_during("sunrise-sunset", LaneKind::Parking));
        assert_eq!(lane, bus_lane());
    }

    #[test]
    fn the_ways_a_lane_was_read_from_are_kept_with_it_and_read_as_none_where_a_lane_has_none() {
        let lane = Lane { ways: vec![0, 2], tracks: vec![77], ..bus_lane() };
        let json = serde_json::to_string(&lane).unwrap();
        assert_eq!(json, r#"{"kind":"bus","direction":"forward","width_m":3.2,"ways":[0,2],"tracks":[77]}"#);
        assert_eq!(serde_json::from_str::<Lane>(&json).unwrap(), lane);
        let older = serde_json::from_str::<Lane>(r#"{"kind":"bus","direction":"forward","width_m":3.2}"#).unwrap();
        assert!(older.ways.is_empty() && older.tracks.is_empty());
    }

    #[test]
    fn two_lanes_read_from_other_ways_are_the_same_across_the_road() {
        let lane = Lane { ways: vec![0], tracks: vec![77], ..bus_lane() };
        assert!(lane.same_section(&Lane { ways: vec![1], tracks: vec![78], ..bus_lane() }), "each the track of its own way");
        assert!(!lane.same_section(&Lane { tracks: vec![], ..lane.clone() }), "a lane that is a track and one that is not");
        assert!(!lane.same_section(&Lane { width_m: 3.0, ..lane.clone() }), "a width is part of the section");
        assert!(!lane.same_section(&Lane { kind: LaneKind::Parking, ..lane.clone() }));
    }
}
