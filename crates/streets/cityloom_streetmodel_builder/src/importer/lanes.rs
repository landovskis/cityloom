//! What lanes a way has, read from its OpenStreetMap tags.
//!
//! These are the importer's own rules, written from the OpenStreetMap wiki and from osm2streets' answers. They gave the
//! lanes osm2streets gave when the importer changed over, on every way of Montréal, Toronto and Vancouver, so that saved
//! edits kept their streets, but for two things: the painted buffer beside a bike lane is a buffer, and one of no width
//! is not there, where osm2streets has a lane for nobody; and where a way's lists of lanes disagree on how many there
//! are, those that miscount them are left out if the way then has as many as it counts (`without_miscounts`).
//!
//! Some of osm2streets' answers are plainly mistakes. They are given all the same, each said to be osm2streets' answer
//! where it is, and can go, each with a new `IMPORTER_VERSION`:
//! - turns that name no direction, on a two-way street, make every such lane one that both directions turn from;
//! - a list for one direction of a one-way street gives the other direction the lanes of `lanes`;
//! - a street closed at times (`access:conditional`) is closed, and a one-way street with a `vehicle:conditional` runs
//!   both ways;
//! - a street said to have no lanes, or whose busways take them all, has one lane backward;
//! - a lane for nobody runs forward, and moves the centre of the street when it is on the right;
//! - a street with bus lanes only (`lanes:bus=2` without `lanes`) has no lane for cars;
//! - a width below zero (`width=-3`), or what is left of one too small for its bike lanes, is kept.

mod access;
mod beside;
mod carriageway;
mod rules;
mod width;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Bound;

use cityloom_streetsmodel::{BufferType, Direction};

pub use rules::rules_of;

/// What a lane is for. Finer than the network's `LaneKind`: how streets are cut back at a junction depends on some of these.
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

/// The lanes as text, for tests: a letter for each lane, `/`, an arrow for each.
#[cfg(test)]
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
        Kind::Buffer(BufferType::Curb) => '|',
        Kind::Buffer(_) => ':',
        Kind::TurnBothWays => 'C',
        Kind::Construction => 'x',
        Kind::Rail => 'r',
    };
    let arrow = |l: &WayLane| if l.direction == Direction::Backward { 'v' } else { '^' };
    lanes.iter().map(letter).chain(['/']).chain(lanes.iter().map(arrow)).collect()
}

/// The lanes of a way with these tags, left to right looking along it. `left_hand`: traffic drives on the left.
pub fn lanes_of(tags: &BTreeMap<String, String>, left_hand: bool) -> Vec<WayLane> {
    Way::new(&without_miscounts(tags, left_hand), left_hand).lanes()
}

/// The tags that are read: without the lists that miscount the lanes, if the way then has as many as `lanes` says.
fn without_miscounts(tags: &BTreeMap<String, String>, left_hand: bool) -> Cow<'_, BTreeMap<String, String>> {
    let count = || tags.get("lanes")?.parse().ok();
    let has_the_count = |fewer: &BTreeMap<String, String>| {
        let lanes = Way::new(fewer, left_hand).lanes();
        Some(lanes.iter().filter(|lane| is_counted(lane.kind)).count()) == count()
    };
    carriageway::without_miscounts(tags).filter(has_the_count).map_or(Cow::Borrowed(tags), Cow::Owned)
}

/// Whether `lanes` counts such a lane.
fn is_counted(kind: Kind) -> bool {
    matches!(kind, Kind::Driving | Kind::Bus | Kind::TurnBothWays | Kind::Construction)
}

fn reversed(direction: Direction) -> Direction {
    if direction == Direction::Backward { Direction::Forward } else { Direction::Backward }
}

/// Which way the traffic of a way may go.
#[derive(Clone, Copy, Debug, PartialEq)]
enum OneWay {
    No,
    Only(Direction),
    /// One way at a time, and not known which.
    Reversible,
}

/// A side of the way, looking along it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Left,
    Right,
}

impl Side {
    const BOTH: [Side; 2] = [Side::Left, Side::Right];

    fn other(self) -> Side {
        if self == Side::Left { Side::Right } else { Side::Left }
    }

    fn name(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// A lane before its place in the street is known.
#[derive(Clone, Copy, Debug)]
struct Draft {
    kind: Kind,
    /// None: as the traffic on its side of the street runs.
    direction: Option<Direction>,
    /// The width its own tags give it, in metres.
    width_m: Option<f64>,
    /// How much of the street's width it takes beside the others between the curbs; none for a lane that is not there.
    share: Option<f64>,
}

impl Draft {
    fn is_curb(&self) -> bool {
        self.kind == Kind::Buffer(BufferType::Curb)
    }
}

/// A way being read.
struct Way<'a> {
    tags: &'a BTreeMap<String, String>,
    left_hand: bool,
    /// `carriageway::has_lists`, asked once.
    has_lists: bool,
}

impl<'a> Way<'a> {
    /// `left_hand` is the country's side; a way that drives on the other says so itself.
    fn new(tags: &'a BTreeMap<String, String>, left_hand: bool) -> Way<'a> {
        let left_hand = match tags.get("driving_side").map(String::as_str) {
            Some("left") => true,
            Some("right") => false,
            _ => left_hand,
        };
        Way { tags, left_hand, has_lists: carriageway::has_lists(tags) }
    }
}

impl Way<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        self.tags.get(key).map(String::as_str)
    }

    /// The tag whose key is these parts together, found without putting them together: this is asked hundreds of times
    /// for a way.
    fn joined(&self, parts: &[&str]) -> Option<&str> {
        let from_first = self.tags.range::<str, _>((Bound::Included(parts[0]), Bound::Unbounded));
        let is_all = |key: &str| parts.iter().try_fold(key, str::strip_prefix) == Some("");
        from_first.take_while(|(key, _)| key.starts_with(parts[0])).find(|(key, _)| is_all(key)).map(|(_, value)| value.as_str())
    }

    fn is(&self, key: &str, value: &str) -> bool {
        self.get(key) == Some(value)
    }

    /// What `key` says of a side: `key:left`, else `key:both`, else `key`. `rest` is what follows the side (`:width`).
    fn of_side(&self, key: &str, side: Side, rest: &str) -> Option<&str> {
        self.own_side(key, side, rest).or_else(|| self.of_no_side(key, rest))
    }

    /// `of_side`, without the key that names no side.
    fn own_side(&self, key: &str, side: Side, rest: &str) -> Option<&str> {
        self.joined(&[key, ":", side.name(), rest]).or_else(|| self.joined(&[key, ":both", rest]))
    }

    /// What `key` says without naming a side. A value for `both` hides it: `cycleway:both=lane` with `cycleway:width`.
    fn of_no_side(&self, key: &str, rest: &str) -> Option<&str> {
        if self.joined(&[key, ":both"]).is_some() { None } else { self.joined(&[key, rest]) }
    }

    /// The kind of street (`highway`), also of one being built (`construction`).
    fn class(&self) -> &str {
        let highway = self.get("highway").unwrap_or_default();
        if highway == "construction" { self.get("construction").unwrap_or_default() } else { highway }
    }

    fn is_being_built(&self) -> bool {
        self.is("highway", "construction") || self.is("construction", "yes")
    }

    fn one_way(&self) -> OneWay {
        match self.get("oneway") {
            Some("yes" | "true" | "1") => OneWay::Only(Direction::Forward),
            Some("-1" | "reverse") => OneWay::Only(Direction::Backward),
            Some("reversible") => OneWay::Reversible,
            Some(_) => OneWay::No,
            // what goes without saying: a roundabout and a motorway run one way
            None if self.class() == "motorway" || matches!(self.get("junction"), Some("roundabout" | "circular")) => OneWay::Only(Direction::Forward),
            None => OneWay::No,
        }
    }

    fn lanes(&self) -> Vec<WayLane> {
        if self.is("railway", "light_rail") {
            return vec![WayLane { kind: Kind::Rail, direction: Direction::Forward, width_m: self.usual_width(Kind::Rail) }];
        }
        let left = self.beside(Side::Left);
        let layout = self.layout();
        let mut right = self.beside(Side::Right);
        right.reverse();
        // osm2streets takes a lane for nobody on the right to move the centre half a lane its way
        let closed = right.iter().filter(|l| l.kind == Kind::Construction).count();
        let centre = 2 * left.iter().filter(|l| !l.is_curb()).count() + layout.centre(self.left_hand) + closed;
        let mut drafts = left;
        drafts.extend(self.carriageway(&layout));
        // with no lanes between them, the two curbs are one
        let one_curb = drafts.last().is_some_and(Draft::is_curb) && right.first().is_some_and(Draft::is_curb);
        drafts.extend(right.into_iter().skip(usize::from(one_curb)));

        let widths = self.widths(&drafts);
        let mut place = 0;
        let mut lanes = Vec::with_capacity(drafts.len());
        for (draft, width_m) in drafts.into_iter().zip(widths) {
            let direction = draft.direction.unwrap_or_else(|| self.traffic_at(2 * place, centre));
            let kind = if self.is_being_built() { Kind::Construction } else { draft.kind };
            lanes.push(WayLane { kind, direction, width_m });
            // a curb takes no place of its own: it has that of the lane after it
            place += usize::from(!draft.is_curb());
        }
        lanes
    }

    /// Which way the traffic nearest to a place runs. Places and the centre are counted in half lanes from the left, as
    /// osm2streets does, which takes the lane whose middle is the centre to run forward.
    fn traffic_at(&self, place: usize, centre: usize) -> Direction {
        if place + 1 == centre || (place < centre) == self.left_hand { Direction::Forward } else { Direction::Backward }
    }

    /// Which way a lane for traffic on a side runs: with a one-way street, else as the traffic on its side.
    fn traffic_along(&self, side: Side) -> Direction {
        if let OneWay::Only(direction) = self.one_way() { direction } else { self.traffic_on(side) }
    }

    /// Which way the traffic on a side runs on a two-way street.
    fn traffic_on(&self, side: Side) -> Direction {
        if (side == Side::Left) == self.left_hand { Direction::Forward } else { Direction::Backward }
    }
}

#[cfg(test)]
mod tests;
