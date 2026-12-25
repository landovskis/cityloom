//! What lies beside a way's lanes of traffic: sidewalks, curbs, bike paths, shoulders, parked cars and busways.

use super::access::{Mode, Right, kind_by, right_where_made_for};
use super::carriageway::MOST_LANES;
use super::width::metres;
use super::{Angle, BufferType, Direction, Draft, Kind, OneWay, Side, Way, reversed};

/// What a bike lane or a shoulder takes of the street's width beside a lane of traffic.
const NARROW: f64 = 0.5;

/// Whether a lane lies on the street or behind its curb.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Street,
    BehindCurb,
}

/// A bike path on one side of a way.
struct Cycleway {
    place: Place,
    /// From the outside in, the painted buffer last.
    lanes: Vec<Draft>,
    /// Whether it says how people walk along it (`segregated`), so that the side has no other sidewalk.
    has_footway: bool,
}

impl Way<'_> {
    /// The lanes beside the traffic on one side, from the outside in: the sidewalk, the bike track, cars parked behind
    /// the curb, the curb, cars parked on the street, the shoulder, the bike lane and the busway, each with its buffer.
    pub(super) fn beside(&self, side: Side) -> Vec<Draft> {
        let bikes = self.cycleway(side);
        let bikes_at = |at| bikes.iter().filter(move |bikes| bikes.place == at).flat_map(|bikes| bikes.lanes.iter().copied());
        let cars = self.parking(side);
        let cars_at = |at| cars.iter().filter(move |(place, _)| *place == at).map(|(_, lane)| *lane);

        let mut lanes = Vec::new();
        if self.has_sidewalk(side) && !bikes.as_ref().is_some_and(|bikes| bikes.has_footway) {
            lanes.extend(self.for_walking("sidewalk", side));
        }
        lanes.extend(bikes_at(Place::BehindCurb));
        lanes.extend(cars_at(Place::BehindCurb));
        lanes.iter_mut().for_each(|lane| lane.share = None);
        if !lanes.is_empty() {
            lanes.push(Draft { kind: Kind::Buffer(BufferType::Curb), direction: None, width_m: None, share: None });
        }
        lanes.extend(cars_at(Place::Street));
        if self.has_bus_bay(side) {
            lanes.extend(self.for_buses("bus_bay", side, self.traffic_along(side)));
        }
        if self.has_shoulder(side) {
            lanes.extend(self.for_walking("shoulder", side));
        }
        lanes.extend(bikes_at(Place::Street));
        if let Some(direction) = self.busway(side) {
            lanes.extend(self.for_buses("busway", side, direction));
        }
        lanes
    }

    /// A sidewalk or a shoulder, which osm2streets takes for a sidewalk too.
    fn for_walking(&self, key: &str, side: Side) -> impl Iterator<Item = Draft> + use<> {
        // a sidewalk is made for walking, a shoulder only lets people walk
        let on_foot = if key == "sidewalk" { Right::Designated } else { Right::Yes };
        let kind = self.kind_beside(key, side, |mode| if mode == Mode::Foot { on_foot } else { Right::No });
        let kind = if kind == Kind::Footway { Kind::Sidewalk } else { kind };
        let width_m = self.of_side(key, side, ":width").and_then(metres);
        let direction = (kind == Kind::Construction).then_some(Direction::Forward);
        [Draft { kind, direction, width_m, share: Some(NARROW) }].into_iter().chain(self.buffer(key, side))
    }

    /// A busway or a bus bay.
    fn for_buses(&self, key: &str, side: Side, direction: Direction) -> impl Iterator<Item = Draft> + use<> {
        let kind = self.kind_beside(key, side, |mode| if mode == Mode::Bus { Right::Designated } else { Right::No });
        let width_m = self.of_side(key, side, ":width").and_then(metres);
        let direction = Some(if kind == Kind::Construction { Direction::Forward } else { direction });
        [Draft { kind, direction, width_m, share: Some(1.0) }].into_iter().chain(self.buffer(key, side))
    }

    fn has_bus_bay(&self, side: Side) -> bool {
        match self.own_side("bus_bay", side, "") {
            Some(own) => own != "no",
            None => matches!(self.get("bus_bay"), Some("both" | "yes")) || self.is("bus_bay", side.name()),
        }
    }

    /// What a lane beside the street is, by who may use it: those it is made for, unless its own tags say otherwise
    /// (`cycleway:right:foot=yes`, or `cycleway:foot=yes` of a cycleway that names no side).
    fn kind_beside(&self, key: &str, side: Side, usual: impl Fn(Mode) -> Right) -> Kind {
        let names_side = self.own_side(key, side, "").is_some();
        let tag = |who: &str| {
            let rest = format!(":{who}");
            if names_side && !who.ends_with(":conditional") { self.own_side(key, side, &rest) } else { self.of_side(key, side, &rest) }
        };
        kind_by(|mode| right_where_made_for(mode, usual(mode), tag))
    }

    /// The painted buffer between a lane beside the street and the street, as wide as its tag says; none where that is
    /// nothing (`cycleway:right:buffer=0`) or no width (`yes`).
    fn buffer(&self, key: &str, side: Side) -> Option<Draft> {
        let width_m = self.of_side(key, side, ":buffer").and_then(metres).filter(|&width| width > 0.0)?;
        Some(Draft { kind: Kind::Buffer(BufferType::Stripes), direction: None, width_m: Some(width_m), share: Some(0.0) })
    }

    /// Whether a bike lane has a buffer that is said to be nothing, which osm2streets takes for a lane for nobody.
    pub(super) fn has_buffer_of_no_width(&self, side: Side) -> bool {
        self.of_side("cycleway", side, ":buffer").and_then(metres).is_some_and(|width| width <= 0.0) && self.has_bike_lane(side)
    }

    pub(super) fn has_bike_lane(&self, side: Side) -> bool {
        self.cycleway(side).is_some()
    }

    pub(super) fn has_parking(&self, side: Side) -> bool {
        self.parking(side).is_some()
    }

    pub(super) fn has_sidewalk(&self, side: Side) -> bool {
        if matches!(self.class(), "footway" | "path") {
            return false;
        }
        if let Some(own) = self.own_side("sidewalk", side, "") {
            return own == "yes";
        }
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

    pub(super) fn has_shoulder(&self, side: Side) -> bool {
        match self.own_side("shoulder", side, "") {
            Some(own) => own == "yes",
            None => matches!(self.get("shoulder"), Some("both" | "yes")) || self.is("shoulder", side.name()),
        }
    }

    fn cycleway(&self, side: Side) -> Option<Cycleway> {
        // a list of the lanes says where the bikes go
        let rest = if self.traffic_on(side) == Direction::Forward { ":forward" } else { ":backward" };
        if ["bicycle", "cycleway"].iter().any(|key| self.joined(&[key, ":lanes"]).or_else(|| self.joined(&[key, ":lanes", rest])).is_some()) {
            return None;
        }
        let own = self.own_side("cycleway", side, "");
        let value = own.or_else(|| self.on_no_side("cycleway", side))?;
        let (against, value) = value.strip_prefix("opposite_").map_or((false, value), |value| (true, value));
        let place = match value {
            "lane" => Place::Street,
            // on a side, it is the bus lane that says it
            "share_busway" if own.is_none() => Place::Street,
            "track" => Place::BehindCurb,
            _ => return None,
        };
        let segregated = self.of_side("cycleway", side, ":segregated");
        let kind = self.kind_beside("cycleway", side, |mode| match mode {
            Mode::Bike => Right::Designated,
            Mode::Foot if segregated == Some("no") => Right::Designated,
            _ => Right::No,
        });
        let mut directions = self.cycleway_directions(side, against);
        if kind == Kind::Construction {
            directions.fill(Direction::Forward);
        }
        let footway = (segregated == Some("yes")).then_some((Kind::Sidewalk, None));
        let kinds: Vec<_> = footway.into_iter().chain(directions.into_iter().map(|direction| (kind, Some(direction)))).collect();
        // one width for them all
        let width_m = self.of_side("cycleway", side, ":width").and_then(metres).map(|width| width / kinds.len() as f64);
        let mut lanes: Vec<_> = kinds.into_iter().map(|(kind, direction)| Draft { kind, direction, width_m, share: Some(NARROW) }).collect();
        lanes.extend(self.buffer("cycleway", side));
        Some(Cycleway { place, lanes, has_footway: matches!(segregated, Some("yes" | "no")) })
    }

    /// Which way each lane of a side's bike path runs, from the outside in.
    fn cycleway_directions(&self, side: Side, against: bool) -> Vec<Direction> {
        let along = self.traffic_along(side);
        let count = self.own_side("cycleway", side, ":lanes").and_then(|n| n.parse::<u8>().ok()).map(usize::from).filter(|&n| n > 0);
        let of = |direction, n: usize| vec![direction; n.min(MOST_LANES)];
        let all = |direction| of(direction, count.unwrap_or(1));
        match self.of_side("cycleway", side, ":oneway") {
            Some("no") if count == Some(1) => all(self.traffic_on(side)),
            Some("no") => {
                // the two directions keep to their sides as cars do, the odd lane being a forward one
                let count = count.unwrap_or(2);
                let (forward, backward) = (of(Direction::Forward, count.div_ceil(2)), of(Direction::Backward, count / 2));
                let mut lanes = if self.left_hand { [forward, backward] } else { [backward, forward] }.concat();
                if side == Side::Right {
                    lanes.reverse();
                }
                lanes
            }
            Some("yes") => all(Direction::Forward),
            Some("-1") => all(Direction::Backward),
            _ => all(if against { reversed(along) } else { along }),
        }
    }

    /// What `key` says of a side without naming one (`cycleway=lane`): a one-way street has it on the side its traffic
    /// keeps to, one against the traffic (`opposite_lane`) across from there.
    pub(super) fn on_no_side(&self, key: &str, side: Side) -> Option<&str> {
        let value = self.get(key)?;
        let near = (self.traffic_on(side) == Direction::Forward) == (self.one_way() != OneWay::Only(Direction::Backward));
        let here = if value.starts_with("opposite") { !near } else { near || !matches!(self.one_way(), OneWay::Only(_)) };
        here.then_some(value)
    }

    /// The cars parked on a side, and where. The older `parking:lane` says more than `parking`.
    fn parking(&self, side: Side) -> Option<(Place, Draft)> {
        let (at, angle) = self.parking_lane(side).or_else(|| self.street_parking(side))?;
        let place = if matches!(at, Some("on_kerb" | "half_on_kerb")) { Place::BehindCurb } else { Place::Street };
        let width_m = self.own_side("parking", side, ":width").and_then(metres);
        let share = Some(if angle == Angle::Parallel { 1.0 } else { 2.0 });
        Some((place, Draft { kind: Kind::Parking(angle), direction: None, width_m, share }))
    }

    /// `parking:lane:<side>=parallel`, and where its `parking:lane:<side>:parallel` says the cars stand.
    fn parking_lane(&self, side: Side) -> Option<(Option<&str>, Angle)> {
        let value = self.own_side("parking:lane", side, "")?;
        let angle = match value {
            "parallel" | "marked" | "yes" => Angle::Parallel,
            "diagonal" => Angle::Diagonal,
            "perpendicular" => Angle::Perpendicular,
            _ => return None,
        };
        Some((self.own_side("parking:lane", side, &format!(":{value}")), angle))
    }

    /// `parking:<side>=lane`, with its `:orientation`.
    fn street_parking(&self, side: Side) -> Option<(Option<&str>, Angle)> {
        let at = self.own_side("parking", side, "")?;
        if !matches!(at, "yes" | "lane" | "on_street" | "street_side" | "shoulder" | "on_kerb" | "half_on_kerb") {
            return None;
        }
        let angle = match self.own_side("parking", side, ":orientation") {
            Some("diagonal") => Angle::Diagonal,
            Some("perpendicular") => Angle::Perpendicular,
            _ => Angle::Parallel,
        };
        Some((Some(at), angle))
    }
}
