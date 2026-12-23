//! Who may use a lane, and what that makes it.

use super::carriageway::{Group, TrafficLane};
use super::{Direction, Kind, OneWay, Side, Way};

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
        "no" | "use_sidepath" | "dismount" | "delivery" | "agricultural" | "forestry" | "variable" | "unknown" => Some(Right::No),
        _ => None,
    }
}

/// Whether an access tag's value is one that is read.
pub(super) fn is_access(value: &str) -> bool {
    right_of("", value).is_some()
}

/// What a lane is: whatever the strongest of those who may use it makes it. The order is osm2lanes' (`RANKS`): a lane
/// meant for cars, then one meant for buses, then one cars may use, and so on.
pub(super) fn kind_by(right: impl Fn(Mode) -> Right) -> Kind {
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

/// What a mode may do where a lane or a street is made for some of them (a bike lane, a motorway): `usual`, unless its
/// own key says otherwise, or `access` closes it to all. What is said of vehicles only counts for those it is not for,
/// and where `access` lets some in, none are left for whom it is made most of all.
pub(super) fn right_where_made_for<'t>(mode: Mode, usual: Right, tag: impl Fn(&str) -> Option<&'t str>) -> Right {
    let general = |key: &str| matches!(key, "motor_vehicle" | "vehicle") && usual != Right::No;
    let at_times =
        |key: &str| key == "bicycle" && usual == Right::Designated && tag("bicycle").is_none() && tag("bicycle:conditional").is_some_and(is_condition);
    let said = |key: &str| if at_times(key) { Some(Right::No) } else { stated(key, &tag) };
    let closer = mode.keys().iter().filter(|key| **key != "access" && !general(key)).find_map(|key| said(key));
    closer.unwrap_or_else(|| match said("access") {
        Some(Right::No) => Right::No,
        Some(_) if usual == Right::Designated => Right::Yes,
        _ => usual,
    })
}

/// What the tag `key` gives. A way that says only when one may come (`access:conditional`) is closed, as osm2streets has
/// it, which reads no other key so on a street.
fn stated<'t>(key: &str, tag: impl Fn(&str) -> Option<&'t str>) -> Option<Right> {
    match tag(key) {
        Some(value) => right_of(key, value),
        None => (key == "access" && tag("access:conditional").is_some_and(is_condition)).then_some(Right::No),
    }
}

/// Whether a value says when it holds, in words osm2streets knows: `no @ (Mo-Fr 07:00-09:00)`, but not `no @ level=1`.
fn is_condition(value: &str) -> bool {
    const WORDS: [&str; 45] = [
        "Mo",
        "Tu",
        "We",
        "Th",
        "Fr",
        "Sa",
        "Su",
        "PH",
        "SH",
        "Jan",
        "Feb",
        "Mar",
        "Apr",
        "May",
        "Jun",
        "Jul",
        "Aug",
        "Sep",
        "Oct",
        "Nov",
        "Dec",
        "week",
        "easter",
        "off",
        "open",
        "closed",
        "sunrise",
        "sunset",
        "dawn",
        "dusk",
        "winter",
        "summer",
        "spring",
        "autumn",
        "wet",
        "dry",
        "snow",
        "weight",
        "length",
        "width",
        "height",
        "axles",
        "axleload",
        "stay",
        "maxweight",
    ];
    let Some((_, when)) = value.split_once('@') else { return false };
    let when = when.split('@').next().unwrap_or_default();
    // the first condition alone, without the value that starts the next
    let when = when.split_once(')').map_or(when, |(first, _)| first);
    let mut words = when.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).peekable();
    // a date is written year first: `Mar 18 2025` is none
    let year_last = when.split('-').any(|date| date.split_whitespace().skip(1).any(|word| word.len() == 4 && word.parse::<u16>().is_ok()));
    let known = |word: &str| {
        let letters = word.trim_matches(|c: char| c.is_ascii_digit());
        letters.is_empty() || WORDS.contains(&letters) && letters.len() + word.chars().filter(char::is_ascii_digit).count() == word.len()
    };
    words.peek().is_some() && !year_last && words.all(known)
}

impl Way<'_> {
    pub(super) fn kind_of(&self, lane: &TrafficLane) -> Kind {
        kind_by(|mode| self.right(mode, lane))
    }

    fn right(&self, mode: Mode, lane: &TrafficLane) -> Right {
        if mode != Mode::Foot && !self.may_run(mode, lane.group) {
            return Right::No;
        }
        if self.is_counted_bus_lane(lane) {
            return if mode == Mode::Bus { Right::Designated } else { Right::No };
        }
        if mode == Mode::Foot && self.is("segregated", "no") && self.has_no_sidewalk() {
            return Right::Yes;
        }
        let of_direction = |key: &str| if self.is_undirected() { None } else { self.get(&format!("{key}:{}", lane.group.name())) };
        if let Some(usual) = self.right_by_class(mode) {
            let listed = |key: &str| self.listed(key, lane).filter(|_| key != "access");
            return right_where_made_for(mode, usual, |key| listed(key).or_else(|| of_direction(key)).or_else(|| self.get(key)));
        }
        let said = |key: &&str| {
            let closer = self.listed(key, lane).and_then(|v| right_of(key, v)).or_else(|| right_of(key, of_direction(key)?));
            closer.or_else(|| stated(key, |key| self.get(key)))
        };
        let usual = || if mode == Mode::Foot && !self.has_no_sidewalk() { Right::No } else { Right::Yes };
        mode.keys().iter().find_map(said).unwrap_or_else(usual)
    }

    /// Whether the way's `oneway` lets a vehicle go the way a lane runs, or the vehicle's own `oneway:<key>`.
    pub(super) fn may_run(&self, mode: Mode, group: Group) -> bool {
        let own = mode.keys().iter().find_map(|key| match self.get(&format!("oneway:{key}"))? {
            "yes" => Some(OneWay::Only(Direction::Forward)),
            "no" => Some(OneWay::No),
            _ => None,
        });
        // osm2streets lets vehicles go both ways where they may only come at times
        let at_times = || (mode.keys().contains(&"vehicle") && self.is_conditional("vehicle")).then_some(OneWay::No);
        match own.or_else(at_times).unwrap_or(self.one_way()) {
            OneWay::No => true,
            OneWay::Reversible => false,
            OneWay::Only(direction) => group != if direction == Direction::Backward { Group::Forward } else { Group::Backward },
        }
    }

    fn is_conditional(&self, key: &str) -> bool {
        self.get(key).is_none() && self.get(&format!("{key}:conditional")).is_some_and(is_condition)
    }

    /// What a mode may do on a way whose class is made for some of them; none for an ordinary street.
    fn right_by_class(&self, mode: Mode) -> Option<Right> {
        let is_motorway = matches!(self.class(), "motorway" | "motorway_link") || self.is("motorroad", "yes");
        Some(match (self.class(), mode) {
            (_, Mode::Car) if is_motorway => Right::Designated,
            (_, Mode::Bus) if is_motorway => Right::Yes,
            _ if is_motorway => Right::No,
            // where there is a sidewalk, people walk there
            ("pedestrian" | "steps", Mode::Foot) if !self.has_no_sidewalk() => return None,
            ("pedestrian" | "footway", Mode::Foot) => Right::Designated,
            ("steps", Mode::Foot) => Right::Yes,
            ("cycleway", Mode::Bike) | ("busway" | "bus_guideway", Mode::Bus) => Right::Designated,
            ("path", Mode::Foot | Mode::Bike) => Right::Yes,
            ("pedestrian" | "footway" | "cycleway" | "busway" | "bus_guideway" | "path" | "steps", _) => Right::No,
            _ => return None,
        })
    }

    fn has_no_sidewalk(&self) -> bool {
        ![Side::Left, Side::Right].iter().any(|&side| self.has_sidewalk(side))
    }
}
