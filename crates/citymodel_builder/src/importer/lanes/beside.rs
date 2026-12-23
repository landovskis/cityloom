//! What lies beside a way's traffic: sidewalks, curbs, bike paths, shoulders and parked cars.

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

impl Way<'_> {
    /// The lanes beside the traffic on one side, from the outside in: the sidewalk, the bike track and its buffer, cars
    /// parked behind the curb, the curb, cars parked on the street, the shoulder, the bike lane and its buffer.
    pub(super) fn beside(&self, side: Side) -> Vec<Draft> {
        let with_traffic = |kind, width_m, share| Draft { kind, direction: None, width_m, share };
        let bikes = self.cycleway(side);
        let bikes_at = |at| bikes.iter().filter(move |(place, _)| *place == at).flat_map(|(_, lanes)| lanes.iter().copied());
        let cars = self.parking(side);
        let cars_at = |at, share: bool| {
            let angled = |angle| if angle == Angle::Parallel { 1.0 } else { 2.0 };
            let width = self.own_side("parking", side, ":width").and_then(metres);
            cars.filter(|(place, _)| *place == at).map(|(_, angle)| with_traffic(Kind::Parking(angle), width, share.then(|| angled(angle))))
        };

        let mut lanes = Vec::new();
        if self.has_sidewalk(side) {
            lanes.push(with_traffic(Kind::Sidewalk, self.of_side("sidewalk", side, ":width").and_then(metres), None));
        }
        lanes.extend(bikes_at(Place::BehindCurb).map(|lane| Draft { share: None, ..lane }));
        lanes.extend(cars_at(Place::BehindCurb, false));
        if !lanes.is_empty() {
            lanes.push(with_traffic(Kind::Buffer(BufferType::Curb), None, None));
        }
        lanes.extend(cars_at(Place::Street, true));
        if self.has_shoulder(side) {
            lanes.push(with_traffic(Kind::Sidewalk, self.of_side("shoulder", side, ":width").and_then(metres), Some(NARROW)));
        }
        lanes.extend(bikes_at(Place::Street));
        lanes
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

    fn has_shoulder(&self, side: Side) -> bool {
        match self.own_side("shoulder", side, "") {
            Some(own) => own == "yes",
            None => matches!(self.get("shoulder"), Some("both" | "yes")) || self.is("shoulder", side.name()),
        }
    }

    /// The bike path on a side: where it lies, and its lanes from the outside in, the painted buffer last.
    fn cycleway(&self, side: Side) -> Option<(Place, Vec<Draft>)> {
        let usual = match self.one_way() {
            OneWay::Only(direction) => direction,
            _ => self.traffic_on(side),
        };
        let own = self.own_side("cycleway", side, "");
        let value = own.or_else(|| self.of_no_side("cycleway", side))?;
        let (against, value) = value.strip_prefix("opposite_").map_or((false, value), |value| (true, value));
        let place = match value {
            "lane" => Place::Street,
            // on a side, it is the bus lane that says it
            "share_busway" if own.is_none() => Place::Street,
            "track" => Place::BehindCurb,
            _ => return None,
        };
        let width = self.of_side("cycleway", side, ":width").and_then(metres);
        let bike = |direction, width_m| Draft { kind: Kind::Bike, direction: Some(direction), width_m, share: Some(NARROW) };
        let mut lanes = match self.of_side("cycleway", side, ":oneway") {
            Some("no") => {
                // the two keep to their side as cars do
                let mut pair = [Side::Left, Side::Right].map(|half| bike(self.traffic_on(half), width.map(|w| w / 2.0)));
                if side == Side::Right {
                    pair.reverse();
                }
                pair.to_vec()
            }
            Some("yes") => vec![bike(Direction::Forward, width)],
            Some("-1") => vec![bike(Direction::Backward, width)],
            _ => vec![bike(if against { reversed(usual) } else { usual }, width)],
        };
        if let Some(buffer) = self.of_side("cycleway", side, ":buffer").and_then(metres) {
            // osm2streets has no buffer here, but a lane that nobody may use
            lanes.push(Draft { kind: Kind::Construction, direction: Some(Direction::Forward), width_m: Some(buffer), share: Some(0.0) });
        }
        Some((place, lanes))
    }

    /// What `key` says of a side without naming one (`cycleway=lane`): a one-way street has it on the side its traffic
    /// keeps to, one against the traffic (`opposite_lane`) across from there.
    pub(super) fn of_no_side(&self, key: &str, side: Side) -> Option<&str> {
        let value = self.get(key)?;
        let near = (self.traffic_on(side) == Direction::Forward) == (self.one_way() != OneWay::Only(Direction::Backward));
        let here = if value.starts_with("opposite") { !near } else { near || !matches!(self.one_way(), OneWay::Only(_)) };
        here.then_some(value)
    }

    /// How cars park on a side, and where. The older `parking:lane` says more than `parking`.
    fn parking(&self, side: Side) -> Option<(Place, Angle)> {
        let place = |at: Option<&str>| if matches!(at, Some("on_kerb" | "half_on_kerb")) { Place::BehindCurb } else { Place::Street };
        if let Some(older) = self.own_side("parking:lane", side, "") {
            let angle = match older {
                "parallel" | "marked" | "yes" => Some(Angle::Parallel),
                "diagonal" => Some(Angle::Diagonal),
                "perpendicular" => Some(Angle::Perpendicular),
                _ => None,
            };
            if let Some(angle) = angle {
                return Some((place(self.own_side("parking:lane", side, &format!(":{older}"))), angle));
            }
        }
        let at = self.own_side("parking", side, "")?;
        if !matches!(at, "yes" | "lane" | "on_street" | "street_side" | "shoulder" | "on_kerb" | "half_on_kerb") {
            return None;
        }
        let angle = match self.own_side("parking", side, ":orientation") {
            Some("diagonal") => Angle::Diagonal,
            Some("perpendicular") => Angle::Perpendicular,
            _ => Angle::Parallel,
        };
        Some((place(Some(at)), angle))
    }
}
