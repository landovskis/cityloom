//! The lanes of traffic between a way's curbs: how many run each way, and which each tag speaks of.

use super::access::Mode;
use super::width::metres;
use super::{Direction, Draft, Kind, OneWay, Side, Way};

/// The most lanes one direction is given: more is a mistake in the data.
const MOST_LANES: usize = 20;

/// The keys whose `:lanes` lists the lanes, one value for each, in the order they are believed when they count
/// differently: first who may use them (`ACCESS_LISTS`), then what else they have.
const ACCESS_LISTS: [&str; 11] = ["access", "vehicle", "bus", "psv", "motor_vehicle", "motorcar", "hov", "taxi", "hgv", "bicycle", "foot"];
const OTHER_LISTS: [&str; 6] = ["turn", "change", "maxspeed", "minspeed", "width", "surface"];

/// The lanes that run one way, or both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Group {
    Forward,
    Backward,
    BothWays,
}

impl Group {
    fn name(self) -> &'static str {
        match self {
            Group::Forward => "forward",
            Group::Backward => "backward",
            Group::BothWays => "both_ways",
        }
    }
}

/// How many lanes run each way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Layout {
    forward: usize,
    backward: usize,
    both_ways: usize,
    /// Only the lanes of a one-way street are counted: its centre is their middle.
    one_way: bool,
}

impl Layout {
    fn all(direction: Direction, n: usize) -> Layout {
        let (forward, backward) = if direction == Direction::Backward { (0, n) } else { (n, 0) };
        Layout { forward, backward, both_ways: 0, one_way: true }
    }

    /// Lanes that no tag gives a direction. The odd one is the forward direction's, and a lone one everybody's.
    fn shared(n: usize) -> Layout {
        match n {
            // osm2streets' answer to a street said to have no lanes
            0 => Layout { backward: 1, ..Layout::default() },
            1 => Layout { both_ways: 1, ..Layout::default() },
            n => Layout { forward: n.div_ceil(2), backward: n / 2, ..Layout::default() },
        }
    }

    fn total(&self) -> usize {
        self.forward + self.backward + self.both_ways
    }

    /// The centre line, in half lanes from the left of the carriageway.
    pub(super) fn centre(&self, left_hand: bool) -> usize {
        if self.one_way { self.total() } else { 2 * if left_hand { self.forward } else { self.backward } + self.both_ways }
    }
}

/// A lane of the carriageway.
#[derive(Clone, Copy, Debug)]
pub(super) struct TrafficLane {
    pub(super) group: Group,
    /// Its place among those of its group, from the left of who drives there, and how many they are.
    index: usize,
    of: usize,
    /// Its place among all, from the left of the way, and how many they are.
    place: usize,
    total: usize,
}

impl Way<'_> {
    /// The lanes between the curbs that carry traffic, left to right.
    pub(super) fn carriageway(&self, layout: &Layout) -> Vec<Draft> {
        let (backward, both, forward) = ((Group::Backward, layout.backward), (Group::BothWays, layout.both_ways), (Group::Forward, layout.forward));
        let groups = if self.left_hand { [forward, both, backward] } else { [backward, both, forward] };
        let lanes = groups.into_iter().flat_map(|(group, of)| (0..of).map(move |i| (group, if group == Group::Backward { of - 1 - i } else { i }, of)));
        let total = layout.total();
        lanes
            .enumerate()
            .map(|(place, (group, index, of))| {
                let lane = TrafficLane { group, index, of, place, total };
                let kind = if self.both_ways_turn(&lane) { Kind::TurnBothWays } else { self.kind_of(&lane) };
                let direction = match group {
                    // osm2streets' answer to a lane that nobody may use
                    _ if matches!(kind, Kind::Construction | Kind::TurnBothWays) => Some(Direction::Forward),
                    Group::Forward => Some(Direction::Forward),
                    Group::Backward => Some(Direction::Backward),
                    Group::BothWays => None,
                };
                Draft { kind, direction, width_m: self.listed("width", &lane).and_then(metres), share: Some(1.0) }
            })
            .collect()
    }

    /// The whole number a tag counts lanes with; none when it is missing or is no such number (`2;3`, `1.5`).
    fn count(&self, key: &str) -> Option<usize> {
        self.get(key)?.parse::<u8>().ok().map(usize::from)
    }

    /// The bus lanes a tag counts: `rest` is `:forward`, `:backward`, `:both_ways` or nothing.
    fn bus_count(&self, rest: &str) -> usize {
        ["bus", "psv"].iter().filter_map(|key| self.count(&format!("lanes:{key}{rest}"))).max().unwrap_or(0)
    }

    /// How many lanes a list of them has; `rest` as in `bus_count`.
    fn list_length(&self, keys: &[&str], rest: &str) -> Option<usize> {
        keys.iter().find_map(|key| self.get(&format!("{key}:lanes{rest}"))).map(|list| list.split('|').count())
    }

    /// How many lanes a list that names no direction gives the street, or a count of bus lanes that names none.
    fn listed_total(&self) -> Option<usize> {
        let counted = || (self.bus_count("") > 0).then(|| self.count("lanes").unwrap_or(0));
        self.list_length(&ACCESS_LISTS, "").or_else(counted).or_else(|| self.list_length(&OTHER_LISTS, ""))
    }

    /// What a `:lanes` list says of a lane.
    pub(super) fn listed(&self, key: &str, lane: &TrafficLane) -> Option<&str> {
        let own = || Some((self.get(&format!("{key}:lanes:{}", lane.group.name()))?, lane.index));
        let (list, index) = self.get(&format!("{key}:lanes")).map(|list| (list, lane.place)).or_else(own)?;
        list.split('|').nth(index).map(str::trim).filter(|v| !v.is_empty())
    }

    /// How many lanes run forward, backward and both ways.
    pub(super) fn layout(&self) -> Layout {
        let layout = match self.listed_total() {
            Some(0) => Layout::default(),
            Some(n) => match self.one_way() {
                OneWay::Only(direction) => Layout::all(direction, n),
                _ => Layout::shared(n),
            },
            None => self.with_directed_lists(self.counted()),
        };
        Layout { forward: layout.forward.min(MOST_LANES), backward: layout.backward.min(MOST_LANES), ..layout }
    }

    /// The lanes the `lanes` tags count, and where they do not, the usual ones.
    fn counted(&self) -> Layout {
        let (total, forward, backward) = (self.count("lanes"), self.count("lanes:forward"), self.count("lanes:backward"));
        let middle = self.count("lanes:both_ways").filter(|&n| n > 0);
        let turns = self.list_length(&OTHER_LISTS[..1], ":both_ways").or(self.has_centre_turn_lane().then_some(1));
        if let Some(both_ways) = middle.or(turns) {
            let rest = total.map(|total| total.saturating_sub(middle.unwrap_or(0)));
            let (forward, backward) = match (rest, forward, backward) {
                (_, Some(forward), Some(backward)) => (forward, backward),
                (Some(rest), Some(forward), None) => (forward, rest.saturating_sub(forward)),
                (Some(rest), None, Some(backward)) => (rest.saturating_sub(backward), backward),
                (Some(0), None, None) => (0, 1),
                (None | Some(1), forward, backward) => (forward.unwrap_or(1), backward.unwrap_or(1)),
                (Some(rest), None, None) => (rest.div_ceil(2), rest / 2),
            };
            return Layout { forward, backward, both_ways, one_way: false };
        }
        if forward.is_none() && backward.is_none() {
            return self.undirected(total);
        }
        let (forward, backward) = match (total, forward, backward) {
            (_, Some(forward), Some(backward)) => (forward, backward),
            (Some(total), Some(forward), None) => (forward, total.saturating_sub(forward)),
            (Some(total), None, Some(backward)) => (total.saturating_sub(backward), backward),
            (_, forward, backward) => (forward.unwrap_or(1), backward.unwrap_or(1)),
        };
        match self.one_way() {
            // osm2streets' answer to one lane each way on a one-way street
            OneWay::Only(direction) if (forward, backward) == (1, 1) => Layout::all(direction, 1),
            _ => Layout { forward, backward, ..Layout::default() },
        }
    }

    /// The lanes where at most `lanes` counts them. A busway is one of those counted, or one more than the usual.
    fn undirected(&self, total: Option<usize>) -> Layout {
        let busways: Vec<Direction> = [Side::Left, Side::Right].into_iter().filter_map(|side| self.busway(side)).collect();
        let others = total.map(|total| total.saturating_sub(busways.len()));
        let mut layout = match self.one_way() {
            OneWay::Only(direction) => {
                let back = if direction == Direction::Backward { Group::Forward } else { Group::Backward };
                let returning = if self.may_run(Mode::Bus, back) { self.bus_count(&format!(":{}", back.name())) } else { 0 };
                let mut layout = Layout::all(direction, others.unwrap_or(1).saturating_sub(returning));
                if returning > 0 {
                    layout.one_way = false;
                    *(if back == Group::Forward { &mut layout.forward } else { &mut layout.backward }) = returning;
                }
                layout
            }
            _ if others.is_none() && self.has_one_lane() => Layout::shared(1),
            _ => Layout::shared(others.unwrap_or(2)),
        };
        for direction in busways {
            *(if direction == Direction::Backward { &mut layout.backward } else { &mut layout.forward }) += 1;
            layout.one_way &= OneWay::Only(direction) == self.one_way();
        }
        layout
    }

    /// Whether such a way has one lane for both directions where nothing counts them.
    fn has_one_lane(&self) -> bool {
        matches!(self.class(), "pedestrian" | "footway" | "cycleway" | "path" | "steps") || matches!(self.get("oneway"), Some("alternating" | "reversible"))
    }

    /// `layout`, with the lanes the lists of a direction give it.
    fn with_directed_lists(&self, layout: Layout) -> Layout {
        let length = |group: Group| {
            let rest = format!(":{}", group.name());
            self.list_length(&ACCESS_LISTS, &rest).or_else(|| self.list_length(&OTHER_LISTS, &rest))
        };
        let (forward, backward) = (length(Group::Forward), length(Group::Backward));
        if layout.one_way {
            let total = layout.total();
            return match (forward, backward) {
                (None, None) => layout,
                (Some(n), None) if n == layout.forward => layout,
                (None, Some(n)) if n == layout.backward => layout,
                // osm2streets keeps the count for the direction with no list
                _ => Layout { forward: forward.unwrap_or(total), backward: backward.unwrap_or(total), ..Layout::default() },
            };
        }
        Layout {
            forward: forward.unwrap_or(layout.forward),
            backward: backward.unwrap_or(layout.backward),
            both_ways: length(Group::BothWays).unwrap_or(layout.both_ways),
            ..layout
        }
    }

    fn has_centre_turn_lane(&self) -> bool {
        (self.is("centre_turn_lane", "yes") || self.is("center_turn_lane", "yes")) && self.count("lanes:both_ways").is_none()
    }

    /// Whether both directions turn from a lane. osm2streets also says so of every lane whose turns name no direction on
    /// a two-way street.
    fn both_ways_turn(&self, lane: &TrafficLane) -> bool {
        let is_turn = |turns: &str| turns.split(';').all(|t| TURNS.contains(&t.trim()));
        if lane.group == Group::BothWays && self.has_centre_turn_lane() {
            return true;
        }
        let both = lane.group == Group::BothWays || self.one_way() == OneWay::No && self.get("turn:lanes").is_some();
        both && self.listed("turn", lane).is_some_and(is_turn) || self.one_way() != OneWay::No && self.get("turn").is_some_and(is_turn)
    }

    /// The direction of a side's `busway`, if it has one.
    fn busway(&self, side: Side) -> Option<Direction> {
        let along = match self.one_way() {
            OneWay::Only(direction) => direction,
            _ => self.traffic_on(side),
        };
        if let Some(own) = self.own_side("busway", side, "") {
            return (own == "lane").then_some(along);
        }
        match self.of_no_side("busway", side)? {
            "lane" => Some(along),
            "opposite_lane" => Some(super::reversed(along)),
            _ => None,
        }
    }

    pub(super) fn is_busway(&self, lane: &TrafficLane) -> bool {
        lane.place == 0 && self.busway(Side::Left).is_some() || lane.place + 1 == lane.total && self.busway(Side::Right).is_some()
    }

    /// Whether a lane is one of the bus lanes that are only counted: the last of their direction, or of the street. A list
    /// says which instead.
    pub(super) fn is_counted_bus_lane(&self, lane: &TrafficLane) -> bool {
        let listed = |rest: &str| ["bus", "psv"].iter().any(|key| self.get(&format!("{key}:lanes{rest}")).is_some());
        let rest = format!(":{}", lane.group.name());
        !listed("")
            && !listed(&rest)
            && (lane.place + self.bus_count("") >= lane.total && self.bus_count("") > 0
                || lane.index + self.bus_count(&rest) >= lane.of && self.bus_count(&rest) > 0)
    }
}

/// The turns a lane may be marked with.
const TURNS: [&str; 11] =
    ["left", "slight_left", "sharp_left", "through", "right", "slight_right", "sharp_right", "reverse", "merge_to_left", "merge_to_right", "slide_left"];
