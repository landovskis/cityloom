//! The lanes of traffic between a way's curbs: how many run each way, and which each tag speaks of.

use std::collections::BTreeMap;

use super::access::{Mode, is_access};
use super::width::metres;
use super::{Direction, Draft, Kind, OneWay, Side, Way, reversed};

/// The most lanes one direction is given: more is a mistake in the data.
pub(super) const MOST_LANES: usize = 20;

/// The keys whose `:lanes` lists the lanes, one value for each, by who may use them. In the order they are believed when
/// they count differently, these before `OTHER_LISTS`.
const ACCESS_LISTS: [&str; 14] =
    ["access", "vehicle", "bus", "psv", "motor_vehicle", "motorcar", "hov", "taxi", "hgv", "bicycle", "foot", "motorcycle", "goods", "hazmat"];

/// The keys whose `:lanes` lists what else the lanes have.
const OTHER_LISTS: [&str; 16] = [
    "turn",
    "change",
    "maxspeed",
    "minspeed",
    "width",
    "surface",
    "turn:bus",
    "turn:bicycle",
    "maxspeed:hgv",
    "smoothness",
    "overtaking",
    "maxheight",
    "maxweight",
    "maxwidth",
    "maxlength",
    "maxaxleload",
];

/// The turns a lane may have. osm2streets does not know `slight_left`.
pub(super) const TURNS: [&str; 9] = ["left", "sharp_left", "through", "right", "slight_right", "sharp_right", "reverse", "merge_to_left", "merge_to_right"];

/// Whether any tag lists the lanes (`turn:lanes`). Few ways have one, and looking for each kind takes long.
pub(super) fn has_lists(tags: &BTreeMap<String, String>) -> bool {
    tags.keys().any(|key| key.contains(":lanes"))
}

/// The tags without the lists that miscount the lanes, where lists of the same lanes (`bus:lanes` and `turn:lanes`, or
/// both of `:forward`) have different lengths and one is as long as the way's own count (`lanes`, `lanes:forward`).
/// Lists that name a bike lane stay, with the others of their direction: `lanes` does not count those. None where every
/// list is read.
pub(super) fn without_miscounts(tags: &BTreeMap<String, String>) -> Option<BTreeMap<String, String>> {
    if !has_lists(tags) {
        return None;
    }
    let mut wrong: Vec<String> = Vec::new();
    for rest in ["", ":forward", ":backward", ":both_ways"] {
        let Some(count) = tags.get(&format!("lanes{rest}")).and_then(|n| n.parse::<usize>().ok()) else { continue };
        let names =
            |key: &str, bike: &[&str]| tags.get(&format!("{key}:lanes{rest}")).is_some_and(|list| list.split('|').any(|lane| bike.contains(&lane.trim())));
        if names("bicycle", &["designated", "official"]) || names("cycleway", &["lane", "track"]) {
            continue;
        }
        let keys = ACCESS_LISTS.iter().chain(&OTHER_LISTS).chain(&["cycleway"]).map(|key| format!("{key}:lanes{rest}"));
        let (right, others): (Vec<_>, Vec<_>) = keys.filter(|key| tags.contains_key(key)).partition(|key| tags[key].split('|').count() == count);
        if !right.is_empty() {
            wrong.extend(others);
        }
    }
    (!wrong.is_empty()).then(|| tags.iter().filter(|(key, _)| !wrong.contains(key)).map(|(key, value)| (key.clone(), value.clone())).collect())
}

/// The lanes that run one way, or both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Group {
    Forward,
    Backward,
    BothWays,
}

impl Group {
    /// The lanes that run against a direction.
    pub(super) fn against(direction: Direction) -> Group {
        if direction == Direction::Backward { Group::Forward } else { Group::Backward }
    }

    pub(super) fn name(self) -> &'static str {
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

    /// How many lanes a list with this at its end (`:forward`, or nothing) has one value for each of.
    pub(super) fn counted_by(&self, rest: &str) -> Option<usize> {
        match rest {
            "" => Some(self.total()),
            ":forward" | ":backward" if self.one_way => Some(self.total()),
            ":forward" => Some(self.forward),
            ":backward" => Some(self.backward),
            ":both_ways" => Some(self.both_ways),
            _ => None,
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
        self.count_joined(&[key])
    }

    /// `count`, of the key that these parts make together.
    fn count_joined(&self, parts: &[&str]) -> Option<usize> {
        self.joined(parts)?.parse::<u8>().ok().map(usize::from)
    }

    /// The bus lanes a tag counts: `rest` is `:forward`, `:backward`, `:both_ways` or nothing.
    fn bus_count(&self, rest: &str) -> usize {
        ["bus", "psv"].iter().filter_map(|key| self.count_joined(&["lanes:", key, rest])).max().unwrap_or(0)
    }

    /// How many lanes a list of them has; `rest` as in `bus_count`.
    fn list_length(&self, keys: &[&str], rest: &str) -> Option<usize> {
        if !self.has_lists {
            return None;
        }
        // one that holds at times still counts them
        let list = |key: &&str| self.joined(&[key, ":lanes", rest]).or_else(|| self.joined(&[key, ":lanes", rest, ":conditional"]));
        keys.iter().find_map(list).map(|list| list.split('|').count())
    }

    /// How many lanes a list that names no direction gives the street, or a count of bus lanes that names none.
    fn listed_total(&self) -> Option<usize> {
        let counted = || (self.bus_count("") > 0).then(|| self.count("lanes").unwrap_or(0));
        self.list_length(&ACCESS_LISTS, "").or_else(counted).or_else(|| self.list_length(&OTHER_LISTS, ""))
    }

    /// Whether the lanes are listed, or the bus lanes counted, without a direction, which hides the tags that name one.
    pub(super) fn is_undirected(&self) -> bool {
        self.listed_total().is_some()
    }

    /// What a `:lanes` list says of a lane.
    pub(super) fn listed(&self, key: &str, lane: &TrafficLane) -> Option<&str> {
        if !self.has_lists {
            return None;
        }
        let own = || Some((self.joined(&[key, ":lanes:", lane.group.name()])?, lane.index, lane.of));
        let (list, index, of) = self.joined(&[key, ":lanes"]).map(|list| (list, lane.place, lane.total)).or_else(|| own().filter(|_| !self.is_undirected()))?;
        // a list of another length cannot say which lane it means
        (list.split('|').count() == of).then(|| list.split('|').nth(index))?.map(str::trim).filter(|v| !v.is_empty())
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
        let [forward, backward, both_ways] = [layout.forward, layout.backward, layout.both_ways].map(|n| n.min(MOST_LANES));
        Layout { forward, backward, both_ways, ..layout }
    }

    /// The lanes the `lanes` tags count, and where they do not, the usual ones.
    fn counted(&self) -> Layout {
        let (total, forward, backward) = (self.count("lanes"), self.count("lanes:forward"), self.count("lanes:backward"));
        let busways = |direction| Side::BOTH.iter().filter(|&&side| self.busway(side) == Some(direction)).count();
        // what is left for the other lanes
        let rest = total.map(|total| total.saturating_sub(busways(Direction::Forward) + busways(Direction::Backward)));
        let middle = self.count("lanes:both_ways").filter(|&n| n > 0);
        let turns = self.list_length(&["turn"], ":both_ways").or(self.has_centre_turn_lane().then_some(1));
        if let Some(both_ways) = middle.or(turns) {
            let rest = rest.map(|rest| rest.saturating_sub(middle.unwrap_or(0)));
            let (forward, backward) = self.around_the_middle(rest, middle.is_some());
            return Layout { forward, backward, both_ways, one_way: false };
        }
        if forward.is_none() && backward.is_none() {
            return self.undirected(rest);
        }
        let (forward, backward) = match (total, forward, backward) {
            (_, Some(forward), Some(backward)) => (forward, backward),
            (Some(total), Some(forward), None) => (forward, total.saturating_sub(forward + busways(Direction::Forward))),
            (Some(total), None, Some(backward)) => (total.saturating_sub(backward + busways(Direction::Backward)), backward),
            (_, forward, backward) => (forward.unwrap_or(1), backward.unwrap_or(1)),
        };
        if self.counts_both_directions() && self.one_way() != OneWay::Reversible {
            Layout { forward, backward, ..Layout::default() }
        } else {
            self.directed(forward, backward)
        }
    }

    /// The lanes forward and backward of a street with lanes between them, of which `rest` are left; `counted` when a tag
    /// counts those in the middle.
    fn around_the_middle(&self, rest: Option<usize>, counted: bool) -> (usize, usize) {
        match (rest, self.count("lanes:forward"), self.count("lanes:backward")) {
            (_, Some(forward), Some(backward)) => (forward, backward),
            // osm2streets' answer to a one-way street that both directions turn from
            (Some(rest), forward, backward) if !counted && matches!(self.one_way(), OneWay::Only(_)) => (forward.unwrap_or(rest), backward.unwrap_or(rest)),
            (Some(rest), Some(forward), None) => (forward, rest.saturating_sub(forward)),
            (Some(rest), None, Some(backward)) => (rest.saturating_sub(backward), backward),
            (Some(0), None, None) => (0, 1),
            (None | Some(1), forward, backward) => (forward.unwrap_or(1), backward.unwrap_or(1)),
            (Some(rest), None, None) => (rest.div_ceil(2), rest / 2),
        }
    }

    fn counts_both_directions(&self) -> bool {
        self.count("lanes:forward").is_some() && self.count("lanes:backward").is_some()
    }

    /// So many lanes forward and backward. osm2streets reads as many each way on a one-way street as said twice.
    fn directed(&self, forward: usize, backward: usize) -> Layout {
        match self.one_way() {
            OneWay::Only(direction) if forward == backward => Layout::all(direction, forward),
            OneWay::Reversible if forward == backward => Layout::shared(forward),
            _ => Layout { forward, backward, ..Layout::default() },
        }
    }

    /// The lanes where at most `lanes` counts them.
    fn undirected(&self, total: Option<usize>) -> Layout {
        let OneWay::Only(direction) = self.one_way() else {
            return Layout::shared(total.unwrap_or(if self.has_one_lane() { 1 } else { 2 }));
        };
        let back = Group::against(direction);
        if let Some(total) = total.filter(|_| self.may_run(Mode::Car, back)) {
            return Layout::shared(total);
        }
        let returning = if self.may_run(Mode::Bus, back) { self.bus_count(&format!(":{}", back.name())) } else { 0 };
        let along = total.unwrap_or(1).saturating_sub(returning);
        match (returning, back) {
            (0, _) => Layout::all(direction, along),
            (_, Group::Forward) => Layout { forward: returning, backward: along, ..Layout::default() },
            _ => Layout { forward: along, backward: returning, ..Layout::default() },
        }
    }

    /// Whether such a way has one lane for both directions where nothing counts them.
    fn has_one_lane(&self) -> bool {
        matches!(self.class(), "pedestrian" | "footway" | "cycleway" | "path" | "steps") && !self.is("oneway", "no")
            || matches!(self.get("oneway"), Some("alternating" | "reversible"))
    }

    /// `layout`, with the lanes the lists of a direction give it.
    fn with_directed_lists(&self, layout: Layout) -> Layout {
        let length = |group: Group| {
            let rest = format!(":{}", group.name());
            let others = || if self.bus_count(&rest) > 0 { None } else { self.list_length(&OTHER_LISTS, &rest) };
            self.list_length(&ACCESS_LISTS, &rest).or_else(others)
        };
        let (forward, backward) = (length(Group::Forward), length(Group::Backward));
        if self.has_room_for_busways_only() {
            // osm2streets' answer: it takes the busway and one lane more out of each list
            let rest = |listed: Option<usize>| listed.unwrap_or(0).saturating_sub(2);
            return match (rest(forward), rest(backward)) {
                (0, 0) => Layout::shared(0),
                (forward, backward) => Layout { forward, backward, ..Layout::default() },
            };
        }
        if (forward, backward) == (None, None) {
            return Layout { both_ways: length(Group::BothWays).unwrap_or(layout.both_ways), ..layout };
        }
        if layout.one_way {
            // osm2streets keeps the count for the direction with no list
            let total = layout.total();
            return self.directed(forward.unwrap_or(total), backward.unwrap_or(total));
        }
        if self.one_way() != OneWay::No && layout.both_ways == 0 && !self.counts_both_directions() {
            return self.directed(forward.unwrap_or(layout.forward), backward.unwrap_or(layout.backward));
        }
        if layout == Layout::shared(1) {
            // the one lane is the other direction's
            return Layout { forward: forward.unwrap_or(1), backward: backward.unwrap_or(1), ..Layout::default() };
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
        let is_turn = |turns: &str| turns.split(';').any(|t| TURNS.contains(&t.trim()));
        let in_middle = lane.group == Group::BothWays;
        if in_middle && (self.has_centre_turn_lane() || self.get("turn:both_ways").is_some_and(is_turn)) {
            return true;
        }
        // a one-way street that some may use the other way counts as two-way
        let has_exception = || self.tags.iter().any(|(key, value)| key.starts_with("oneway:") && value == "no");
        let two_way = self.one_way() == OneWay::No || has_exception();
        let runs_one_way = self.one_way() != OneWay::No && lane.of == lane.total;
        let own = self.listed("turn", lane).filter(|&turns| turns != "none");
        // one turn for the whole street: of the lanes that a one-way street counts, or that a two-way one lists
        let is_whole = in_middle || if self.is_undirected() { two_way } else { runs_one_way };
        if self.get("turn").is_some_and(|turn| is_whole && is_turn(turn) && own.is_none_or(|own| own == turn)) {
            return true;
        }
        // as many turns each way on a one-way street are those of its lanes, said twice
        let said_twice = runs_one_way && self.get("turn:lanes:forward").is_some() && self.get("turn:lanes:backward").is_some();
        (in_middle || two_way && self.get("turn:lanes").is_some() || said_twice) && own.is_some_and(is_turn)
    }

    /// The direction of a side's `busway`, if it has one: a lane beside those the other tags count. A list of the bus
    /// lanes says them all; one of a direction takes the place of its side's busway, which osm2streets only does once.
    pub(super) fn busway(&self, side: Side) -> Option<Direction> {
        let direction = self.tagged_busway(side)?;
        let listed = |rest: &str| self.lists_buses(rest);
        let of_forward_side = self.traffic_on(side) == Direction::Forward;
        let both = self.tagged_busway(side.other()).is_some();
        if self.has_room_for_busways_only() {
            return Some(direction);
        }
        let replaced = if of_forward_side { listed(":forward") } else { listed(":backward") && !(both && listed(":forward")) };
        (!listed("") && !replaced).then_some(direction)
    }

    /// Whether a list names the bus lanes; `rest` as in `bus_count`.
    fn lists_buses(&self, rest: &str) -> bool {
        self.has_lists && ["bus", "psv"].iter().any(|key| self.joined(&[key, ":lanes", rest]).is_some())
    }

    /// Whether two lanes are counted where both sides have a busway and both directions list their bus lanes.
    fn has_room_for_busways_only(&self) -> bool {
        let both_sides = Side::BOTH.iter().all(|&side| self.tagged_busway(side).is_some());
        let one_count = self.count("lanes") == Some(2) && self.count("lanes:forward").or(self.count("lanes:backward")).is_none();
        both_sides && one_count && self.lists_buses(":forward") && self.lists_buses(":backward")
    }

    fn tagged_busway(&self, side: Side) -> Option<Direction> {
        let along = self.traffic_along(side);
        if let Some(own) = self.own_side("busway", side, "") {
            return (own == "lane").then_some(along);
        }
        match self.on_no_side("busway", side)? {
            "lane" => Some(along),
            "opposite_lane" => Some(reversed(along)),
            _ => None,
        }
    }

    /// Whether a lane is one of the bus lanes that are only counted: the last of their direction, or of the street. A list
    /// says which instead.
    pub(super) fn is_counted_bus_lane(&self, lane: &TrafficLane) -> bool {
        if self.has_room_for_busways_only() {
            return false;
        }
        let (rest, index, of) =
            if self.is_undirected() { (String::new(), lane.place, lane.total) } else { (format!(":{}", lane.group.name()), lane.index, lane.of) };
        let is_last = |key: &str| self.count_joined(&["lanes:", key, &rest]).is_some_and(|n| index + n >= of);
        ["bus", "psv"].into_iter().any(|key| is_last(key) && !self.listed(key, lane).is_some_and(is_access))
    }
}
