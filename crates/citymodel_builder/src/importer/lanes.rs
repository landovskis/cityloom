//! What lanes a way has, read from its OpenStreetMap tags.
//!
//! These are the importer's own rules, written from the OpenStreetMap wiki. For now they give the lanes osm2streets
//! gives (`their_lanes.rs` compares the two), so that saved edits keep their streets when the importer changes over.

use std::collections::BTreeMap;

use cityloom_model::{BufferType, Direction};

/// What a lane is for. Finer than the network's `LaneKind`: osm2streets, which makes the junctions, tells these apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Driving,
    Bus,
    Bike,
    /// A path for bikes and people on foot together.
    SharedPath,
    Sidewalk,
    /// A way of its own for people on foot.
    Footway,
    Parking(Angle),
    Shoulder,
    Buffer(BufferType),
    /// The lane in the middle that both directions turn left from.
    TurnBothWays,
    /// Closed, or for nobody.
    Construction,
    Rail,
}

/// How cars park.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Angle {
    Parallel,
    Diagonal,
    Perpendicular,
}

/// A lane of a way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WayLane {
    pub kind: Kind,
    /// Forward along the way, or backward; never both (a sidewalk has the direction of the traffic beside it).
    pub direction: Direction,
    pub width_m: f64,
}

/// The lanes as text, for tests and for `lane_differences`: a letter for each lane, `/`, an arrow for each.
pub fn text(lanes: &[WayLane]) -> String {
    let letter = |l: &WayLane| match l.kind {
        Kind::Driving => 'd',
        Kind::Bus => 'B',
        Kind::Bike => 'b',
        Kind::SharedPath => 'h',
        Kind::Sidewalk => 's',
        Kind::Footway => 'f',
        Kind::Parking(Angle::Parallel) => 'p',
        Kind::Parking(Angle::Diagonal) => 'g',
        Kind::Parking(Angle::Perpendicular) => 'q',
        Kind::Shoulder => 'S',
        Kind::Buffer(BufferType::Curb) => '|',
        Kind::Buffer(_) => ':',
        Kind::TurnBothWays => 'C',
        Kind::Construction => 'x',
        Kind::Rail => 'r',
    };
    let arrow = |l: &WayLane| if l.direction == Direction::Backward { 'v' } else { '^' };
    lanes.iter().map(letter).chain(['/']).chain(lanes.iter().map(arrow)).collect()
}

/// The most lanes a count is believed for. More is a mistake in the data, read as no count.
const MOST_LANES: usize = 64;

/// The lanes of a way with these tags, left to right looking along it. `left_hand`: traffic drives on the left.
pub fn lanes_of(tags: &BTreeMap<String, String>, left_hand: bool) -> Vec<WayLane> {
    Way { tags, left_hand }.lanes()
}

/// Which way the traffic of a way may go.
#[derive(Clone, Copy, Debug, PartialEq)]
enum OneWay {
    No,
    Only(Direction),
}

/// A way being read.
struct Way<'a> {
    tags: &'a BTreeMap<String, String>,
    left_hand: bool,
}

impl Way<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        self.tags.get(key).map(String::as_str)
    }

    fn is(&self, key: &str, value: &str) -> bool {
        self.get(key) == Some(value)
    }

    /// The whole number a tag counts lanes with; none when it is missing or is no such number (`2;3`, `1.5`).
    fn count(&self, key: &str) -> Option<usize> {
        self.get(key)?.parse().ok().filter(|&n| n <= MOST_LANES)
    }

    fn lanes(&self) -> Vec<WayLane> {
        self.carriageway()
    }

    /// The lanes between the curbs that carry traffic.
    fn carriageway(&self) -> Vec<WayLane> {
        let (forward, backward) = self.lane_counts();
        let lanes = |n: usize, direction| std::iter::repeat_n(self.lane(Kind::Driving, direction), n);
        let (forward, backward) = (lanes(forward, Direction::Forward), lanes(backward, Direction::Backward));
        if self.left_hand { forward.chain(backward).collect() } else { backward.chain(forward).collect() }
    }

    /// How many lanes run forward and how many backward.
    fn lane_counts(&self) -> (usize, usize) {
        let total = self.count("lanes");
        match self.one_way() {
            OneWay::Only(Direction::Backward) => (0, total.or(self.count("lanes:backward")).unwrap_or(1)),
            OneWay::Only(_) => (total.or(self.count("lanes:forward")).unwrap_or(1), 0),
            OneWay::No => match (total, self.count("lanes:forward"), self.count("lanes:backward")) {
                (_, Some(forward), Some(backward)) => (forward, backward),
                (Some(total), Some(forward), None) => (forward, total.saturating_sub(forward)),
                (Some(total), None, Some(backward)) => (total.saturating_sub(backward), backward),
                // the odd lane is the forward direction's
                (Some(total), None, None) => (total.div_ceil(2), total / 2),
                (None, forward, backward) => (forward.unwrap_or(1), backward.unwrap_or(1)),
            },
        }
    }

    fn one_way(&self) -> OneWay {
        match self.get("oneway") {
            Some("yes" | "true" | "1") => OneWay::Only(Direction::Forward),
            Some("-1" | "reverse") => OneWay::Only(Direction::Backward),
            Some(_) => OneWay::No,
            // what goes without saying: a roundabout and a motorway run one way
            None if self.is("highway", "motorway") || matches!(self.get("junction"), Some("roundabout" | "circular")) => OneWay::Only(Direction::Forward),
            None => OneWay::No,
        }
    }

    /// A lane of a kind as wide as such lanes usually are.
    fn lane(&self, kind: Kind, direction: Direction) -> WayLane {
        let alley = self.is("highway", "service");
        let width_m = match kind {
            Kind::Driving | Kind::Parking(_) if alley => 2.0,
            Kind::Driving | Kind::Parking(_) | Kind::TurnBothWays | Kind::Construction | Kind::Rail | Kind::SharedPath => 3.0,
            Kind::Bus => 3.048, // 10 ft
            Kind::Bike | Kind::Sidewalk => 1.5,
            Kind::Footway => 2.0,
            Kind::Shoulder => 0.5,
            Kind::Buffer(BufferType::Curb) => 0.1,
            Kind::Buffer(BufferType::FlexPosts) => 0.5,
            Kind::Buffer(BufferType::Stripes | BufferType::JerseyBarrier) => 1.5,
            Kind::Buffer(BufferType::Planters | BufferType::Verge) => 2.0,
        };
        WayLane { kind, direction, width_m }
    }
}

#[cfg(test)]
mod tests;
