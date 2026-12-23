//! Who may use a lane, and what that makes it.

use super::carriageway::{Group, TrafficLane};
use super::{Direction, Kind, OneWay, Side, Way, reversed};

/// Who goes on a lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mode {
    Car,
    Bus,
    Bike,
    Foot,
}

impl Mode {
    /// The keys that say whether it may, the closest first.
    fn keys(self) -> &'static [&'static str] {
        match self {
            Mode::Car => &["motorcar", "motor_vehicle", "vehicle", "access"],
            Mode::Bus => &["bus", "psv", "motor_vehicle", "vehicle", "access"],
            Mode::Bike => &["bicycle", "vehicle", "access"],
            Mode::Foot => &["foot", "access"],
        }
    }
}

/// What a mode may do on a lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Right {
    No,
    Yes,
    /// The lane is meant for it.
    Designated,
}

/// What an access tag's value gives; none for a value that says nothing.
fn right_of(key: &str, value: &str) -> Option<Right> {
    match value {
        // that anyone may use a street says nothing of who does
        "yes" if key == "access" => None,
        "designated" | "official" => Some(Right::Designated),
        "yes" | "permissive" | "discouraged" | "destination" | "customers" | "private" | "permit" => Some(Right::Yes),
        "no" | "use_sidepath" | "dismount" | "delivery" | "agricultural" | "forestry" | "unknown" => Some(Right::No),
        _ => None,
    }
}

impl Way<'_> {
    /// What a lane of the carriageway is: whatever the strongest of those who may use it makes it. The order is
    /// osm2lanes' (`RANKS`): a lane meant for cars, then one meant for buses, then one cars may use, and so on.
    pub(super) fn kind_of(&self, lane: &TrafficLane) -> Kind {
        let right = |mode| self.right(mode, lane);
        let (car, bus, bike, foot) = (right(Mode::Car), right(Mode::Bus), right(Mode::Bike), right(Mode::Foot));
        if car == Right::Designated {
            Kind::Driving
        } else if bus == Right::Designated {
            Kind::Bus
        } else if car == Right::Yes {
            Kind::Driving
        } else if bus == Right::Yes {
            Kind::Bus
        } else if bike == Right::Designated && foot != Right::No || bike == Right::Yes && foot == Right::Yes {
            Kind::SharedPath
        } else if bike == Right::Designated {
            Kind::Bike
        } else if foot == Right::Designated {
            Kind::Footway
        } else if bike == Right::Yes {
            Kind::Bike
        } else if foot == Right::Yes {
            Kind::Footway
        } else {
            Kind::Construction
        }
    }

    fn right(&self, mode: Mode, lane: &TrafficLane) -> Right {
        if self.is_busway(lane) {
            return if mode == Mode::Bus { Right::Designated } else { Right::No };
        }
        if mode != Mode::Foot && !self.may_run(mode, lane.group) {
            return Right::No;
        }
        if self.is_counted_bus_lane(lane) {
            return if mode == Mode::Bus { Right::Designated } else { Right::No };
        }
        // a motorway is for cars by its nature, and only a tag as close (`motorcar`) says otherwise
        let is_motorway = matches!(self.class(), "motorway" | "motorway_link") || self.is("motorroad", "yes");
        if mode == Mode::Car && is_motorway && self.get("motorcar").is_none() {
            return Right::Designated;
        }
        let said = |key: &&str| self.listed(key, lane).and_then(|v| right_of(key, v)).or_else(|| right_of(key, self.get(key)?));
        mode.keys().iter().find_map(said).unwrap_or_else(|| self.usual_right(mode))
    }

    /// Whether the way's `oneway` lets a vehicle go the way a lane runs.
    pub(super) fn may_run(&self, mode: Mode, group: Group) -> bool {
        let against = match self.one_way() {
            OneWay::No => return true,
            OneWay::Reversible => return false,
            OneWay::Only(direction) => reversed(direction),
        };
        let runs_against = group == if against == Direction::Forward { Group::Forward } else { Group::Backward };
        !runs_against || mode.keys().iter().any(|key| self.is(&format!("oneway:{key}"), "no"))
    }

    /// What a mode may do on such a way where nothing says so.
    fn usual_right(&self, mode: Mode) -> Right {
        if mode == Mode::Foot && [Side::Left, Side::Right].iter().any(|&side| self.has_sidewalk(side)) {
            return Right::No;
        }
        match (self.class(), mode) {
            ("pedestrian" | "footway", Mode::Foot) | ("cycleway", Mode::Bike) | ("busway" | "bus_guideway", Mode::Bus) => Right::Designated,
            ("path", Mode::Foot | Mode::Bike) | ("steps", Mode::Foot) => Right::Yes,
            ("pedestrian" | "footway" | "cycleway" | "busway" | "bus_guideway" | "path" | "steps", _) => Right::No,
            ("motorway" | "motorway_link", Mode::Foot | Mode::Bike) => Right::No,
            _ => Right::Yes,
        }
    }
}
