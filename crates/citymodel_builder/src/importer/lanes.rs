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

/// The most lanes one direction is given: more is a mistake in the data.
const MOST_LANES: usize = 20;

/// The lanes of a way with these tags, left to right looking along it. `left_hand`: traffic drives on the left.
pub fn lanes_of(tags: &BTreeMap<String, String>, left_hand: bool) -> Vec<WayLane> {
    Way { tags, left_hand }.lanes()
}

fn reversed(direction: Direction) -> Direction {
    if direction == Direction::Backward { Direction::Forward } else { Direction::Backward }
}

/// Which way the traffic of a way may go.
#[derive(Clone, Copy, Debug, PartialEq)]
enum OneWay {
    No,
    Only(Direction),
}

/// A side of the way, looking along it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Left,
    Right,
}

impl Side {
    fn name(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// The bike path a side has.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cycleway {
    /// On the carriageway.
    Lane,
    /// Behind the curb.
    Track,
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

    /// What `key` says of a side: `key:left`, else `key:both`, else `key`. `rest` is what follows the side (`:width`).
    fn of_side(&self, key: &str, side: Side, rest: &str) -> Option<&str> {
        self.own_side(key, side, rest).or_else(|| self.get(&format!("{key}{rest}")))
    }

    /// `of_side`, without the key that names no side.
    fn own_side(&self, key: &str, side: Side, rest: &str) -> Option<&str> {
        self.get(&format!("{key}:{}{rest}", side.name())).or_else(|| self.get(&format!("{key}:both{rest}")))
    }

    /// The whole number a tag counts lanes with; none when it is missing or is no such number (`2;3`, `1.5`).
    fn count(&self, key: &str) -> Option<usize> {
        self.get(key)?.parse::<u8>().ok().map(usize::from)
    }

    fn lanes(&self) -> Vec<WayLane> {
        let mut lanes = self.beside(Side::Left);
        lanes.extend(self.carriageway());
        lanes.extend(self.beside(Side::Right).into_iter().rev());
        lanes
    }

    /// The lanes beside the traffic on one side, from the outside in: the sidewalk, the bike track, the curb they lie
    /// behind, the shoulder, the bike lane.
    fn beside(&self, side: Side) -> Vec<WayLane> {
        let cycleway = self.cycleway(side);
        let mut lanes = Vec::new();
        if self.has_sidewalk(side) {
            lanes.push(self.lane(Kind::Sidewalk, self.traffic_on(side)));
        }
        if let Some((Cycleway::Track, bikes)) = &cycleway {
            lanes.extend(bikes);
        }
        let behind_curb = !lanes.is_empty();
        let mut inside = Vec::new();
        if self.has_shoulder(side) {
            inside.push(self.lane(Kind::Sidewalk, self.traffic_on(side)));
        }
        if let Some((Cycleway::Lane, bikes)) = &cycleway {
            inside.extend(bikes);
        }
        if behind_curb {
            // osm2streets reads the left curb of a one-lane street as lying on its middle, where all runs forward
            let on_the_middle = side == Side::Left && inside.is_empty() && self.lane_counts().0 + self.lane_counts().1 == 1;
            lanes.push(self.lane(Kind::Buffer(BufferType::Curb), if on_the_middle { Direction::Forward } else { self.traffic_on(side) }));
        }
        lanes.extend(inside);
        lanes
    }

    /// Which way the traffic nearest a side runs on a two-way street.
    fn traffic_on(&self, side: Side) -> Direction {
        if (side == Side::Left) == self.left_hand { Direction::Forward } else { Direction::Backward }
    }

    fn has_sidewalk(&self, side: Side) -> bool {
        match self.get("sidewalk") {
            Some("both" | "yes") => true,
            Some(one) => one == side.name(),
            None => self.has_likely_sidewalk(side),
        }
    }

    /// Whether a side has a sidewalk where nothing says so: most streets are not tagged.
    fn has_likely_sidewalk(&self, side: Side) -> bool {
        if matches!(self.get("highway"), Some("motorway" | "motorway_link" | "service" | "footway" | "path" | "pedestrian" | "steps" | "track" | "cycleway"))
            || matches!(self.get("junction"), Some("intersection" | "roundabout"))
            || self.is("foot", "no")
        {
            return false;
        }
        let one_of_two_halves = !matches!(self.get("highway"), Some("residential" | "living_street")) || self.is("dual_carriageway", "yes");
        !(self.is("oneway", "yes") && one_of_two_halves) || self.traffic_on(side) == Direction::Forward
    }

    fn has_shoulder(&self, side: Side) -> bool {
        match self.own_side("shoulder", side, "") {
            Some(own) => own == "yes",
            None => matches!(self.get("shoulder"), Some("both" | "yes")) || self.is("shoulder", side.name()),
        }
    }

    /// The bike path on a side: where it lies, and its lanes from the outside in.
    fn cycleway(&self, side: Side) -> Option<(Cycleway, Vec<WayLane>)> {
        let usual = match self.one_way() {
            OneWay::Only(direction) => direction,
            OneWay::No => self.traffic_on(side),
        };
        let value = self.own_side("cycleway", side, "").or_else(|| {
            // with no side named, a one-way street has it where its traffic keeps to, one against the traffic across from there
            let value = self.get("cycleway")?;
            let along = self.one_way() != OneWay::Only(Direction::Backward);
            let near = (self.traffic_on(side) == Direction::Forward) == along;
            let here = if value.starts_with("opposite") { !near } else { near || self.one_way() == OneWay::No };
            here.then_some(value)
        })?;
        let (against, value) = value.strip_prefix("opposite_").map_or((false, value), |value| (true, value));
        let place = match value {
            "lane" | "share_busway" => Cycleway::Lane,
            "track" => Cycleway::Track,
            _ => return None,
        };
        let direction = match self.of_side("cycleway", side, ":oneway") {
            Some("no") => {
                // the two keep to their side as cars do
                let pair = [Side::Left, Side::Right].map(|half| self.lane(Kind::Bike, self.traffic_on(half)));
                return Some((place, if side == Side::Left { pair.to_vec() } else { pair.into_iter().rev().collect() }));
            }
            Some("yes") => Direction::Forward,
            Some("-1") => Direction::Backward,
            _ if against => reversed(usual),
            _ => usual,
        };
        Some((place, vec![self.lane(Kind::Bike, direction)]))
    }

    /// The lanes between the curbs that carry traffic.
    fn carriageway(&self) -> Vec<WayLane> {
        let (forward, backward) = self.lane_counts();
        let lanes = |n: usize, direction| std::iter::repeat_n(self.traffic_lane(direction), n);
        let (forward, backward) = (lanes(forward, Direction::Forward), lanes(backward, Direction::Backward));
        if self.left_hand { forward.chain(backward).collect() } else { backward.chain(forward).collect() }
    }

    fn traffic_lane(&self, direction: Direction) -> WayLane {
        // what is left to a direction no car may take is for people on foot
        let kind = if self.one_way() == OneWay::Only(reversed(direction)) { Kind::Footway } else { Kind::Driving };
        self.lane(kind, direction)
    }

    /// How many lanes run forward and how many backward.
    fn lane_counts(&self) -> (usize, usize) {
        let (forward, backward) = match (self.count("lanes"), self.count("lanes:forward"), self.count("lanes:backward")) {
            (total, None, None) => match self.one_way() {
                OneWay::Only(Direction::Backward) => (0, total.unwrap_or(1)),
                OneWay::Only(_) => (total.unwrap_or(1), 0),
                // osm2streets' answer to a street said to have no lanes
                OneWay::No if total == Some(0) => (0, 1),
                // the odd lane is the forward direction's
                OneWay::No => total.map_or((1, 1), |total| (total.div_ceil(2), total / 2)),
            },
            (_, Some(forward), Some(backward)) => (forward, backward),
            (Some(total), Some(forward), None) => (forward, total.saturating_sub(forward)),
            (Some(total), None, Some(backward)) => (total.saturating_sub(backward), backward),
            (None, forward, backward) => (forward.unwrap_or(1), backward.unwrap_or(1)),
        };
        (forward.min(MOST_LANES), backward.min(MOST_LANES))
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
