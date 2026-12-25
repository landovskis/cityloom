//! Where on the street the line of a way is drawn (OpenStreetMap's `placement`).

use std::collections::BTreeMap;

use geom::Distance;

use super::width_of;
use crate::importer::lanes::{Kind, WayLane};
use crate::importer::{BufferType, Direction};

/// Where the line of a way lies, from one end to the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    /// At the same place all along.
    Steady(Position),
    /// Somewhere else at its end; this is where it starts.
    Varying(Position),
    /// Changing, and not said how.
    Transition,
}

/// A place across the street. The number of a lane counts from 1, from the left as its own traffic looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Position {
    /// The middle of the roadway.
    Center,
    /// Between the two directions.
    Separation,
    LeftOf(Direction, usize),
    MiddleOf(Direction, usize),
    RightOf(Direction, usize),
}

impl Placement {
    /// The placement a way's tags give; the middle of the roadway when they give none that can be read.
    pub fn of(tags: &BTreeMap<String, String>) -> Placement {
        Self::read(tags).unwrap_or(Placement::Steady(Position::Center))
    }

    /// None where there is no placement, or one that cannot be read. The first key there is decides.
    fn read(tags: &BTreeMap<String, String>) -> Option<Placement> {
        if tags.get("placement").is_some_and(|value| value == "transition") {
            return Some(Placement::Transition);
        }
        for (key, direction) in [("placement", Direction::Forward), ("placement:forward", Direction::Forward), ("placement:backward", Direction::Backward)] {
            // the ends of a street with no side named come before a side's own placement
            if let Some(value) = tags.get(key) {
                return Position::read(value, direction).map(Placement::Steady);
            }
            let [start, end] = ["start", "end"].map(|end| tags.get(&format!("{key}:{end}")));
            if start.is_some() || end.is_some() {
                let read = |value: Option<&String>| value.map_or(Some(Position::Center), |v| Position::read(v, direction));
                return read(end).and(read(start)).map(Placement::Varying);
            }
        }
        None
    }

    /// How far the line lies from the left edge of the street.
    pub fn offset(&self, lanes: &[WayLane], left_hand: bool) -> Distance {
        match *self {
            Placement::Steady(position) | Placement::Varying(position) => position.offset(lanes, left_hand),
            Placement::Transition => Position::Center.offset(lanes, left_hand),
        }
    }
}

impl Position {
    /// `direction`: the traffic whose lanes the value numbers.
    fn read(value: &str, direction: Direction) -> Option<Position> {
        match value {
            "" => return Some(Position::Center),
            "separation" => return Some(Position::Separation),
            _ => {}
        }
        let (side, lane) = value.split_once(':')?;
        let lane = lane.parse().ok()?;
        match side {
            "left_of" => Some(Position::LeftOf(direction, lane)),
            "middle_of" => Some(Position::MiddleOf(direction, lane)),
            "right_of" => Some(Position::RightOf(direction, lane)),
            _ => None,
        }
    }

    fn offset(self, lanes: &[WayLane], left_hand: bool) -> Distance {
        match self {
            Position::Center => middle_of_the_roadway(lanes),
            Position::Separation => between_the_directions(lanes, left_hand),
            Position::LeftOf(direction, lane) => beside_lane(lanes, direction, lane, 0.0),
            Position::MiddleOf(direction, lane) => beside_lane(lanes, direction, lane, 0.5),
            Position::RightOf(direction, lane) => beside_lane(lanes, direction, lane, 1.0),
        }
    }
}

/// Between the curbs.
fn is_roadway(kind: Kind) -> bool {
    !matches!(kind, Kind::Sidewalk | Kind::Footway | Kind::SharedPath | Kind::Buffer(BufferType::Curb | BufferType::Verge))
}

/// One of the lanes that OpenStreetMap's `lanes` and `:lanes` keys number.
fn is_numbered(kind: Kind) -> bool {
    matches!(kind, Kind::Driving | Kind::Bike | Kind::Bus | Kind::TurnBothWays | Kind::Construction)
}

fn middle_of_the_roadway(lanes: &[WayLane]) -> Distance {
    let roadway = |lane: &WayLane| is_roadway(lane.kind);
    let (Some(first), Some(last)) = (lanes.iter().position(roadway), lanes.iter().rposition(roadway)) else { return width_of(lanes) / 2.0 };
    width_of(&lanes[..first]) + width_of(&lanes[first..=last]) / 2.0
}

/// Where the numbered lanes of the right side of the street begin, in the middle of what parts them from the left
/// side's; the right end of the left side's when there are no others.
fn between_the_directions(lanes: &[WayLane], left_hand: bool) -> Distance {
    let left = if left_hand { Direction::Forward } else { Direction::Backward };
    let mut last_of_left = None;
    for (i, lane) in lanes.iter().enumerate().filter(|(_, lane)| is_numbered(lane.kind)) {
        let before = width_of(&lanes[..i]);
        if lane.kind == Kind::TurnBothWays {
            return before + Distance::meters(lane.width_m) / 2.0;
        }
        if lane.direction != left {
            return before - last_of_left.map_or(Distance::ZERO, |last: usize| width_of(&lanes[last + 1..i])) / 2.0;
        }
        last_of_left = Some(i);
    }
    last_of_left.map_or(width_of(lanes), |last| width_of(&lanes[..=last]))
}

/// The place `along` lane `number` of the traffic that runs in `direction`: 0 its left edge, 1 its right one, as that
/// traffic looks. The middle of the street where there is no such lane.
fn beside_lane(lanes: &[WayLane], direction: Direction, number: usize, along: f64) -> Distance {
    let mut numbered = lanes.iter().enumerate().filter(|(_, lane)| is_numbered(lane.kind) && lane.direction == direction).map(|(i, _)| i);
    let count = number.checked_sub(1);
    let found = if direction == Direction::Backward { count.and_then(|n| numbered.rev().nth(n)) } else { count.and_then(|n| numbered.nth(n)) };
    let Some(i) = found else { return width_of(lanes) / 2.0 };
    let part = Distance::meters(lanes[i].width_m) * along;
    if direction == Direction::Backward { width_of(lanes) - (width_of(&lanes[i + 1..]) + part) } else { width_of(&lanes[..i]) + part }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::{Backward, Forward};

    fn lanes(of: &[(Kind, Direction, f64)]) -> Vec<WayLane> {
        of.iter().map(|&(kind, direction, width_m)| WayLane { kind, direction, width_m }).collect()
    }

    fn tags(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn offset(pairs: &[(&str, &str)], of: &[(Kind, Direction, f64)]) -> f64 {
        Placement::of(&tags(pairs)).offset(&lanes(of), false).inner_meters()
    }

    const TWO_WAY: [(Kind, Direction, f64); 2] = [(Kind::Driving, Backward, 3.0), (Kind::Driving, Forward, 3.0)];
    const ONE_WAY: [(Kind, Direction, f64); 2] = [(Kind::Driving, Forward, 3.0); 2];

    #[test]
    fn a_street_with_no_placement_lies_on_the_middle_of_its_roadway() {
        let [left, right] = TWO_WAY;
        assert_eq!(offset(&[], &[(Kind::Sidewalk, Forward, 1.5), left, right]), 4.5);
        assert_eq!(offset(&[], &[left, right, (Kind::Buffer(BufferType::Verge), Forward, 2.0), (Kind::SharedPath, Forward, 3.0)]), 3.0);
        assert_eq!(offset(&[], &[left, (Kind::Buffer(BufferType::Curb), Forward, 1.0), right]), 3.5, "a curb between two lanes is in the roadway");
        assert_eq!(offset(&[], &[(Kind::Footway, Forward, 2.0)]), 1.0, "a path has no roadway");
        assert_eq!(offset(&[("placement", "transition")], &[(Kind::Sidewalk, Forward, 1.5), left, right]), 4.5);
    }

    #[test]
    fn a_placement_names_the_lane_it_lies_by() {
        assert_eq!(offset(&[("placement", "right_of:1")], &ONE_WAY), 3.0);
        assert_eq!(offset(&[("placement", "middle_of:2")], &ONE_WAY), 4.5);
        assert_eq!(offset(&[("placement", "left_of:1")], &[(Kind::Parking(crate::importer::lanes::Angle::Parallel), Forward, 2.0), ONE_WAY[0]]), 2.0);
        assert_eq!(offset(&[("placement:forward", "right_of:1")], &TWO_WAY), 6.0);
        assert_eq!(offset(&[("placement:backward", "right_of:1")], &TWO_WAY), 0.0, "the right of the traffic that comes back");
        assert_eq!(offset(&[("placement:backward", "left_of:1")], &TWO_WAY), 3.0);
        assert_eq!(offset(&[("placement", "left_of:5")], &TWO_WAY), 3.0, "a lane that is not there");
    }

    #[test]
    fn a_separation_lies_between_the_directions() {
        let split = |left, right| [(Kind::Driving, left, 3.0), (Kind::Buffer(BufferType::Stripes), Forward, 1.0), (Kind::Driving, right, 3.0)];
        let separation = Placement::of(&tags(&[("placement", "separation")]));
        assert_eq!(separation, Placement::Steady(Position::Separation));
        assert_eq!(separation.offset(&lanes(&split(Backward, Forward)), false), Distance::meters(3.5));
        assert_eq!(separation.offset(&lanes(&split(Forward, Backward)), true), Distance::meters(3.5));
        let turn = [(Kind::Driving, Backward, 3.0), (Kind::TurnBothWays, Forward, 4.0), (Kind::Driving, Forward, 3.0)];
        assert_eq!(separation.offset(&lanes(&turn), false), Distance::meters(5.0));
        let back = [(Kind::Driving, Backward, 3.0), (Kind::Driving, Backward, 3.0), (Kind::Sidewalk, Forward, 1.5)];
        assert_eq!(separation.offset(&lanes(&back), false), Distance::meters(6.0), "one way: the right of its last lane");
    }

    #[test]
    fn a_placement_that_changes_lies_as_at_its_start() {
        let varying = Placement::of(&tags(&[("placement:start", "right_of:1"), ("placement:end", "right_of:2")]));
        assert_eq!(varying, Placement::Varying(Position::RightOf(Forward, 1)));
        assert_eq!(varying.offset(&lanes(&ONE_WAY), false), Distance::meters(3.0));
        assert_eq!(Placement::of(&tags(&[("placement:backward:end", "left_of:2")])), Placement::Varying(Position::Center));
        assert_eq!(Placement::of(&tags(&[("placement:forward:start", "left_of:2")])), Placement::Varying(Position::LeftOf(Forward, 2)));
    }

    #[test]
    fn a_placement_that_cannot_be_read_is_the_middle() {
        let middle = Placement::Steady(Position::Center);
        for bad in [("placement", "left_of:x"), ("placement", "beside"), ("placement", "left:1"), ("placement:end", "left_of:x")] {
            assert_eq!(Placement::of(&tags(&[bad])), middle, "{bad:?}");
        }
        assert_eq!(Placement::of(&tags(&[("placement", "x"), ("placement:forward", "left_of:1")])), middle, "the first key decides");
    }
}
