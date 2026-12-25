//! What a way's tags say of its lanes beyond what they are for: who may use them, the turns, the speed, the surface.
//!
//! Two ways with the same lanes are one street that goes on only where these are the same too. Written from
//! osm2streets' answers, as the lanes are, so what it does not read is left out.

use std::collections::BTreeMap;

use super::access::{is_access, is_condition};
use super::carriageway::{Layout, TURNS};
use super::width::metres;
use super::{OneWay, Side, Way, without_miscounts};

/// Who a tag lets in or keeps out.
const USERS: [&str; 61] = [
    "access",
    "agricultural",
    "atv",
    "auto_rickshaw",
    "bicycle",
    "boat",
    "bulk",
    "bus",
    "canoe",
    "car_sharing",
    "caravan",
    "carriage",
    "coach",
    "container",
    "cycle_rickshaw",
    "disabled",
    "dog",
    "double_tracked_motor_vehicle",
    "electric_bicycle",
    "emergency",
    "fishing_vessel",
    "foot",
    "golf_cart",
    "goods",
    "hand_cart",
    "hazmat",
    "hgv",
    "horse",
    "hov",
    "ice_skates",
    "imdg",
    "inline_skates",
    "isps",
    "kick_scooter",
    "minibus",
    "mofa",
    "moped",
    "motor_vehicle",
    "motorboat",
    "motorcar",
    "motorcycle",
    "motorhome",
    "nev",
    "ohv",
    "passenger",
    "psv",
    "sailboat",
    "school_bus",
    "share_taxi",
    "ship",
    "ski",
    "small_electric_vehicle",
    "snowmobile",
    "speed_pedelec",
    "stroller",
    "swimming",
    "tanker",
    "taxi",
    "tourist_bus",
    "trailer",
    "vehicle",
];

/// What a tag limits, each with a number.
const LIMITS: [&str; 8] = ["maxspeed", "minspeed", "maxheight", "maxwidth", "maxlength", "maxweight", "maxaxleload", "width"];

/// What else a tag says of every lane.
const QUALITIES: [&str; 8] = ["surface", "smoothness", "overtaking", "priority_road", "segregated", "bicycle_road", "cyclestreet", "change"];

/// The surfaces that are read; any other says nothing.
const SURFACES: [&str; 37] = [
    "acrylic",
    "artificial_turf",
    "asphalt",
    "brick",
    "carpet",
    "chipseal",
    "clay",
    "cobblestone",
    "compacted",
    "concrete",
    "concrete:lanes",
    "concrete:plates",
    "dirt",
    "fine_gravel",
    "grass",
    "grass_paver",
    "gravel",
    "ground",
    "ice",
    "metal",
    "metal_grid",
    "mud",
    "paved",
    "paving_stones",
    "pebblestone",
    "rock",
    "rubber",
    "salt",
    "sand",
    "sett",
    "snow",
    "stepping_stones",
    "tartan",
    "unhewn_cobblestone",
    "unpaved",
    "wood",
    "woodchips",
];

const SMOOTHNESSES: [&str; 8] = ["excellent", "good", "intermediate", "bad", "very_bad", "horrible", "very_horrible", "impassable"];

/// What a tag says of the cars parked on a side.
const OF_PARKING: [&str; 12] = [
    ":orientation",
    ":restriction",
    ":restriction:conditional",
    ":restriction:bus:conditional",
    ":access",
    ":access:conditional",
    ":maxstay",
    ":maxstay:conditional",
    ":zone",
    ":markings",
    ":disabled",
    ":capacity",
];

/// What the tags of a way say of its lanes, one value for each thing said. `left_hand`: traffic drives on the left.
pub fn rules_of(tags: &BTreeMap<String, String>, left_hand: bool) -> BTreeMap<String, String> {
    Way::new(&without_miscounts(tags, left_hand), left_hand).rules()
}

impl Way<'_> {
    fn rules(&self) -> BTreeMap<String, String> {
        // osm2streets' answer: next to a lane for nobody nothing is known of the others, so such a street goes on
        // whatever its speed or its turns become
        if Side::BOTH.iter().any(|&side| self.has_buffer_of_no_width(side)) {
            return BTreeMap::from([("buffer".to_owned(), "0".to_owned())]);
        }
        let layout = self.layout();
        let mut rules: BTreeMap<String, String> = self.tags.iter().filter_map(|(key, value)| Some((key.clone(), self.rule(&layout, key, value)?))).collect();
        for side in Side::BOTH.into_iter().filter(|&side| self.has_parking(side)) {
            let said = |rest: &&str| Some((format!("parking:{}{rest}", side.name()), self.own_side("parking", side, rest)?.to_owned()));
            rules.extend(OF_PARKING.iter().filter_map(said));
            // beside the street, not on it: the one place that is told apart
            if self.own_side("parking", side, "") == Some("street_side") {
                rules.insert(format!("parking:{}", side.name()), "street_side".to_owned());
            }
        }
        let mut say = |key: &str, value: &str| rules.insert(key.to_owned(), value.to_owned());
        if self.one_way() != OneWay::No {
            say("oneway", "yes");
        } else if self.is("oneway", "alternating") {
            say("oneway", "alternating");
        }
        if layout.counted_by(":both_ways") > Some(0) {
            say("lanes:both_ways", "yes");
        }
        if self.get("foot").is_none()
            && let Some(usual) = self.usual_for_walking()
        {
            say("foot", usual);
        }
        if self.get("maxspeed").is_none()
            && let Some(speed) = self.speed_of_its_kind()
        {
            say("maxspeed", speed);
        }
        rules
    }

    /// What one tag says, in the same words wherever it says the same; none where it says nothing.
    fn rule(&self, layout: &Layout, key: &str, value: &str) -> Option<String> {
        let (word, rest) = key.split_at(key.find(':').unwrap_or(key.len()));
        if let Some((of, rest)) = key.split_once(":lanes") {
            let is_read = USERS.contains(&word) || LIMITS.contains(&word) || QUALITIES.contains(&word) || word == "turn";
            return is_read.then(|| self.listed_rule(layout, of, rest, value))?;
        }
        if rest.ends_with(":conditional") {
            return if USERS.contains(&word) || LIMITS.contains(&word) || word == "oneway" { conditions(word, value) } else { None };
        }
        let of_a_direction = matches!(rest, "" | ":forward" | ":backward");
        let says = match word {
            "turn" => of_a_direction && value.split(';').any(|turn| TURNS.contains(&turn)),
            // who goes both ways, or is let in by going one way
            "oneway" => rest.strip_prefix(':').is_some_and(|who| value == "no" || value == "yes" && self.get(who).is_none()),
            "sidewalk" | "cycleway" | "shoulder" => {
                let (_, of) = rest.rsplit_once(':').filter(|(side, _)| self.has_beside(word, side))?;
                return match of {
                    "bicycle" => Some(value.to_owned()),
                    "surface" | "smoothness" => quality(of, value).map(str::to_owned),
                    _ => None,
                };
            }
            _ if USERS.contains(&word) => says_who(value) && !self.goes_without_saying(key, value),
            _ if LIMITS.contains(&word) => return limit(word, value).filter(|_| of_a_direction || matches!(rest, ":hgv" | ":bicycle")),
            _ => return quality(word, value).filter(|_| of_a_direction).map(str::to_owned),
        };
        says.then(|| value.to_owned())
    }

    /// What a list says of the lanes: nothing where it lists more or fewer than there are, or has nothing for any.
    fn listed_rule(&self, layout: &Layout, of: &str, rest: &str, list: &str) -> Option<String> {
        let word = of.split(':').next().unwrap_or(of);
        if rest.contains(":conditional") {
            return conditions(word, list);
        }
        let lanes = layout.counted_by(rest).filter(|_| rest.is_empty() || !self.is_undirected())?;
        let items: Vec<&str> = list.split('|').map(str::trim).map(|item| if word == "turn" && !is_turn(item) { "" } else { item }).collect();
        // osm2streets' answer: one list for a one-way street, and no other, changes its lanes though it says nothing
        let is_alone = || rest.is_empty() && self.one_way() != OneWay::No && self.tags.keys().filter(|key| key.ends_with(":lanes")).count() == 1;
        (items.len() == lanes && (items.iter().any(|item| !item.is_empty()) || is_alone())).then(|| {
            let in_one_unit = |item: &&str| if LIMITS.contains(&word) { limit(word, item).unwrap_or_default() } else { (*item).to_owned() };
            items.iter().map(in_one_unit).collect::<Vec<_>>().join("|")
        })
    }

    /// Whether the street has the rule without the tag.
    fn goes_without_saying(&self, key: &str, value: &str) -> bool {
        match (key, value) {
            ("access", "yes") => true,
            ("bicycle" | "horse", "no") | ("hgv", "designated") => self.class().starts_with("motorway"),
            ("bicycle", "yes") => self.is("oneway:bicycle", "no"),
            _ => false,
        }
    }

    /// Where people walk on a street that does not say: as all others where it is closed to some, else beside it, where
    /// it has a sidewalk or may well have one.
    fn usual_for_walking(&self) -> Option<&str> {
        if matches!(self.class(), "service" | "pedestrian") {
            return None;
        }
        if let Some(access) = self.get("access").filter(|&access| access != "yes" && says_who(access)) {
            return Some(access);
        }
        let says_none = |value: &str| matches!(value, "no" | "none" | "shared");
        let said: Vec<&str> = ["sidewalk", "sidewalk:both", "sidewalk:left", "sidewalk:right"].iter().filter_map(|key| self.get(key)).collect();
        if said.iter().any(|value| !says_none(value)) {
            Some("use_sidepath")
        } else if self.class().starts_with("motorway") {
            Some("no")
        } else {
            said.is_empty().then_some("use_sidepath")
        }
    }

    /// Whether a sidewalk, a cycleway or a shoulder is there for what is said of it; `side` is its side in the key, if any.
    fn has_beside(&self, key: &str, side: &str) -> bool {
        let sides = Side::BOTH.into_iter().filter(|of| matches!(side, "" | ":both") || side.strip_prefix(':') == Some(of.name()));
        sides.into_iter().any(|side| match key {
            "sidewalk" => self.has_sidewalk(side),
            "cycleway" => self.has_bike_lane(side),
            _ => self.has_shoulder(side),
        })
    }

    /// The speed limit of a kind of street, where only the kind is given.
    fn speed_of_its_kind(&self) -> Option<&'static str> {
        ["maxspeed:type", "source:maxspeed"].iter().find_map(|key| match self.get(key)? {
            "CA-BC:urban" | "CA-ON:urban" | "CA-QC:urban" => Some("the usual 50"),
            "CA-BC:rural" | "CA-ON:rural" | "CA-QC:rural" => Some("the usual 80"),
            _ => None,
        })
    }
}

/// Whether an access value says who may use a lane. osm2streets' answer: `official` makes a lane theirs and says no more.
fn says_who(value: &str) -> bool {
    value == "military" || value != "official" && is_access(value)
}

fn is_turn(turns: &str) -> bool {
    turns.split(';').any(|turn| TURNS.contains(&turn.trim()))
}

/// A limit in kilometres an hour, tonnes or metres, whatever unit it is written in, and to how many digits it is given:
/// osm2streets takes `4.0` for another height than `4`. None where it is no number (`none`, `12'6"`).
fn limit(of: &str, value: &str) -> Option<String> {
    if of.ends_with("speed") && value == "walk" {
        return Some(value.to_owned());
    }
    let (number, unit) = value.split_at(value.find(|c: char| !matches!(c, '0'..='9' | '.' | '-')).unwrap_or(value.len()));
    let amount = match of {
        "maxspeed" | "minspeed" => number.parse::<f64>().ok()? * in_kilometres_an_hour(unit)?,
        "maxweight" | "maxaxleload" => number.parse::<f64>().ok()? * in_tonnes(unit)?,
        _ => metres(value)?,
    };
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    let digits = if number.contains('.') { &digits } else { digits.trim_end_matches('0') };
    Some(format!("{amount:.6} to {} digits", digits.trim_start_matches('0').len()))
}

fn in_kilometres_an_hour(unit: &str) -> Option<f64> {
    match unit.trim().to_lowercase().as_str() {
        "" | "km/h" | "kmh" | "kph" => Some(1.0),
        "mph" => Some(1.609_344),
        "knots" => Some(1.852),
        _ => None,
    }
}

fn in_tonnes(unit: &str) -> Option<f64> {
    match unit.trim().to_lowercase().as_str() {
        "" | "t" => Some(1.0),
        "kg" => Some(0.001),
        "st" => Some(0.907_184_74),
        "lt" => Some(1.016_046_908_8),
        "cwt" => Some(0.050_802_345_44),
        "lb" | "lbs" => Some(0.000_453_592_37),
        _ => None,
    }
}

/// What a value says of a quality of the lanes, one word for all that mean the same; none for one that is not known.
fn quality<'a>(of: &str, value: &'a str) -> Option<&'a str> {
    match (of, value) {
        ("surface", "earth") => Some("dirt"),
        ("surface", _) => SURFACES.into_iter().find(|surface| value.eq_ignore_ascii_case(surface)),
        ("smoothness", _) => SMOOTHNESSES.contains(&value).then_some(value),
        ("overtaking", "yes" | "both") => Some("yes"),
        ("overtaking", "caution") => Some(value),
        ("overtaking", _) | ("priority_road", "no" | "end") => Some("no"),
        ("priority_road", "yes" | "designated" | "yes_unposted") | ("segregated" | "change", "yes" | "no") => Some(value),
        ("bicycle_road" | "cyclestreet", "yes") => Some(value),
        ("change", "not_left" | "only_right") => Some("only_right"),
        ("change", "not_right" | "only_left") => Some("only_left"),
        _ => None,
    }
}

/// The parts of a conditional value that say when they hold: `30 @ (Mo-Fr 08:00-17:00); 40 @ wet`.
fn conditions(of: &str, value: &str) -> Option<String> {
    let mut depth = 0;
    let parts = value.split(|c: char| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        c == ';' && depth == 0
    });
    let in_one_unit = |part: &str| match part.split_once('@') {
        Some((amount, when)) if LIMITS.contains(&of) => limit(of, amount.trim()).map(|amount| format!("{amount} @{when}")),
        _ => Some(part.to_owned()),
    };
    let read: Vec<String> = parts.map(str::trim).filter(|part| is_read(part)).filter_map(in_one_unit).collect();
    (!read.is_empty()).then(|| read.join("; "))
}

/// Whether one condition is of hours or days that are known. Words in quotes may follow them (`08:00-17:00 "school"`).
fn is_read(part: &str) -> bool {
    let Some((_, when)) = part.split_once('@') else { return false };
    let starts_in_quotes = when.trim_start_matches([' ', '(']).starts_with('"');
    let is_closed = when.matches('(').count() == when.matches(')').count() && !when.contains(").");
    let hours = part.split('"').step_by(2).collect::<String>().replace("Off", "off").replace(" AND ", " ");
    !starts_in_quotes && is_closed && is_condition(&hours)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a street with these `key=value` tags says of its lanes.
    fn rules(tags: &[&str]) -> BTreeMap<String, String> {
        let tags = tags.iter().map(|t| t.split_once('=').expect("key=value")).map(|(k, v)| (k.to_string(), v.to_string()));
        rules_of(&tags.collect(), false)
    }

    /// Checks whether a street of these tags says the same with each of the others as without.
    #[track_caller]
    fn check(street: &[&str], says_nothing: bool, tags: &[&str]) {
        for tag in tags {
            let with = rules(&[street, &[*tag]].concat());
            assert_eq!(with == rules(street), says_nothing, "{tag} on {street:?}: {with:?}");
        }
    }

    const STREET: [&str; 2] = ["highway=residential", "sidewalk=no"];

    #[test]
    fn tags_that_are_not_of_the_lanes_say_nothing() {
        check(&STREET, true, &["name=A", "lit=yes", "source=survey", "maxspeed:advisory=30", "maxheight:signed=no", "parking:both:fee=no"]);
    }

    #[test]
    fn who_may_use_a_street_is_said_unless_it_goes_without_saying() {
        check(
            &STREET,
            false,
            &["access=private", "hgv=no", "bicycle=no", "foot=use_sidepath", "oneway:bicycle=no", "priority_road=yes", "snowmobile=designated"],
        );
        check(&STREET, true, &["access=yes", "access=residents", "hgv=local", "oneway=no"]);
        check(&["highway=motorway"], true, &["foot=no", "bicycle=no", "horse=no", "hgv=designated"]);
        check(&["highway=motorway"], false, &["foot=yes", "hgv=no"]);
        check(&["highway=motorway_link", "sidewalk=right"], false, &["foot=no"]);
    }

    #[test]
    fn people_walk_beside_a_street_that_may_have_a_sidewalk() {
        for sidewalk in ["sidewalk=both", "sidewalk:right=separate", "name=A"] {
            check(&["highway=tertiary", sidewalk], true, &["foot=use_sidepath"]);
        }
        check(&["highway=service", "sidewalk=both"], false, &["foot=use_sidepath"]);
        check(&["highway=residential", "access=private"], true, &["foot=private"]);
        check(&["highway=service", "access=private"], false, &["foot=private"]);
    }

    #[test]
    fn cyclists_let_in_twice_are_let_in_once() {
        check(&["highway=tertiary", "oneway:bicycle=no"], true, &["bicycle=yes"]);
        check(&["highway=tertiary", "oneway=yes"], false, &["oneway:bicycle=yes"]);
        check(&["highway=tertiary", "oneway=yes", "bicycle=designated"], true, &["oneway:bicycle=yes"]);
    }

    #[test]
    fn a_street_runs_one_way_with_or_without_the_tag() {
        check(&["highway=residential", "junction=roundabout"], true, &["oneway=yes"]);
        check(&["highway=residential", "lanes=1"], false, &["oneway=alternating"]);
    }

    #[test]
    fn a_limit_is_a_number() {
        check(&STREET, false, &["maxspeed=30", "maxspeed=walk", "maxheight=4.2", "maxweight=10000 kg", "maxspeed:conditional=30 @ (Mo-Fr 08:00-17:00)"]);
        check(&STREET, true, &["maxheight=11'6\"", "maxheight=default", "maxaxleload=5 (Mar 1-Apr 30)", "maxheight:physical=4.5"]);
    }

    #[test]
    fn the_kind_of_limit_counts_where_no_limit_is_given() {
        check(&STREET, false, &["maxspeed:type=CA-QC:urban", "source:maxspeed=CA-BC:urban"]);
        check(&STREET, true, &["maxspeed:type=sign"]);
        check(&["highway=residential", "maxspeed=50"], true, &["maxspeed:type=CA-QC:urban"]);
        assert_ne!(rules(&["maxspeed=50"]), rules(&["maxspeed:type=CA-QC:urban"]));
    }

    #[test]
    fn a_condition_holds_at_times_that_are_known() {
        let speed = |when: &str| rules(&["sidewalk=no", &format!("maxspeed:conditional={when}")]).remove("maxspeed:conditional");
        for unread in ["30", "30 @ (\"school days\" 07:00-22:00)", "30 @ \"school days\":0800-1700", "30 @ (sunrise-sunset).", "30 @ (07:00-17:00; Sa-Su off))"]
        {
            assert_eq!(speed(unread), None, "{unread}");
        }
        for read in ["(08:00-17:00 \"school days\")", "(Mo-Fr 08:00-17:00; PH Off; SH Off)", "dawn-dusk", "(Sep-Jun AND Mo-Fr 07:00-17:00)"] {
            assert!(speed(&format!("30 @ {read}")).is_some_and(|said| said.ends_with(&format!(" @ {read}"))), "{read}");
        }
        assert_eq!(speed("30 @ \"school days\":0800-1700; 30 @ dawn-dusk"), speed("30 @ dawn-dusk"), "the part that is read");
        assert_eq!(speed("30 @ dawn-dusk"), speed("30 km/h @ dawn-dusk"));
        check(&STREET, true, &["maxspeed:conditional=none @ (Mo-Fr 08:00-17:00)"]);
        check(&STREET, false, &["access:conditional=weird @ (Mo-Fr 08:00-17:00)"]);
    }

    #[test]
    fn a_list_says_something_when_it_has_a_value_for_each_lane() {
        let street = ["highway=primary", "oneway=yes", "lanes=3"];
        check(&street, false, &["turn:lanes=left||", "change:lanes=no|no|no"]);
        // a list of who may use the lanes is believed before the others, unless `lanes` says that it miscounts them
        check(&["highway=primary", "oneway=yes", "bicycle:lanes=lane"], true, &["turn:lanes=left||", "change:lanes=no|no|no"]);
        check(&["highway=primary", "oneway=yes", "lanes=3", "bicycle:lanes=lane"], false, &["turn:lanes=left||", "change:lanes=no|no|no"]);
        let turns = |list: &str| rules(&[&street[..], &[list]].concat());
        assert_eq!(turns("turn:lanes=left|none|none"), turns("turn:lanes=left||"));
        assert_ne!(turns("turn:lanes=left||"), turns("turn:lanes=left||right"));
    }

    #[test]
    fn each_value_of_a_list_is_read_as_one_of_its_own() {
        let street = ["highway=primary", "oneway=yes", "lanes=2"];
        let same = |one: &str, other: &str| rules(&[&street[..], &[one]].concat()) == rules(&[&street[..], &[other]].concat());
        assert!(same("maxspeed:lanes=50|50", "maxspeed:lanes=50 km/h|50 km/h") && same("maxspeed:lanes=50|weird", "maxspeed:lanes=50|"));
        assert!(!same("maxspeed:lanes=50|50", "maxspeed:lanes=50|30"));
        check(&street, false, &["maxspeed:lanes=50|", "maxspeed:lanes=weird|weird", "bicycle:lanes=weird|weird"]);
    }

    #[test]
    fn turns_that_are_not_known_count_only_as_the_one_list_there_is() {
        check(&["highway=motorway", "lanes=3"], false, &["turn:lanes=slight_left||"]);
        check(&["highway=motorway", "lanes=3", "change:lanes=no|no|no"], true, &["turn:lanes=slight_left||"]);
        check(&["highway=primary", "lanes=4"], true, &["turn:lanes:forward=none|none"]);
    }

    #[test]
    fn a_rule_of_parking_needs_parked_cars() {
        let tags = ["parking:right:restriction=no_parking", "parking:right:zone=66", "parking:right:orientation=parallel"];
        check(&["highway=residential", "parking:right=no"], true, &tags);
        check(&["highway=residential", "parking:right=lane"], false, &tags);
        let parked = |how: &str| rules(&["highway=residential", &format!("parking:right={how}")]);
        assert_eq!(parked("yes"), parked("lane"));
        assert_ne!(parked("street_side"), parked("lane"));
        let sides = rules(&["parking:both=lane", "parking:left:zone=6", "parking:right:zone=6"]);
        assert_eq!(rules(&["parking:both=lane", "parking:both:zone=6"]), sides);
    }

    #[test]
    fn what_is_said_of_a_side_needs_something_there() {
        check(&["highway=tertiary", "sidewalk=right"], false, &["sidewalk:right:surface=concrete"]);
        check(
            &["highway=tertiary", "sidewalk=right"],
            true,
            &["sidewalk:left:surface=concrete", "cycleway:right:bicycle=dismount", "shoulder:surface=asphalt"],
        );
    }

    #[test]
    fn a_lane_for_both_ways_is_said() {
        assert_ne!(rules(&["highway=residential", "lanes=1", "lanes:both_ways=1"]), rules(&["highway=residential"]));
    }

    #[test]
    fn beside_a_buffer_of_no_width_nothing_is_known() {
        check(&["highway=tertiary", "cycleway:right=lane", "cycleway:right:buffer=0"], true, &["maxspeed=30", "turn:lanes=left", "foot=no"]);
        check(&["highway=tertiary", "cycleway:right=lane", "cycleway:right:buffer=0.6"], false, &["maxspeed=30"]);
        check(&["highway=tertiary", "cycleway:right=no", "cycleway:right:buffer=0"], false, &["maxspeed=30"]);
    }

    #[test]
    fn a_limit_is_the_same_in_any_unit() {
        let same = |one: &str, other: &str| rules(&[&STREET[..], &[one]].concat()) == rules(&[&STREET[..], &[other]].concat());
        assert!(same("maxspeed=50", "maxspeed=50 km/h") && same("maxspeed=30 mph", "maxspeed=30mph"));
        assert!(same("maxweight=5", "maxweight=5 t") && same("maxweight=5", "maxweight=5000 kg"));
        assert!(same("maxheight=4", "maxheight=4 m") && same("maxheight=13'", "maxheight=13 ft"));
        assert!(!same("maxspeed=30", "maxspeed=30 mph") && !same("maxweight=5", "maxweight=5 st"));
        assert!(!same("maxheight=4", "maxheight=4.0"), "as osm2streets does");
        assert!(same("maxspeed=50", "maxspeed=50 kmh") && !same("maxspeed=50", "maxspeed=50.0") && !same("maxweight=5.5", "maxweight=5.50"));
        check(&STREET, true, &["maxheight=400 cm", "maxspeed=none", "maxspeed=50 t", "maxweight=5 tonnes", "maxheight=default"]);
    }

    #[test]
    fn a_quality_is_the_same_in_other_words() {
        let same = |one: &str, other: &str| rules(&[&STREET[..], &[one]].concat()) == rules(&[&STREET[..], &[other]].concat());
        assert!(same("surface=earth", "surface=dirt") && same("surface=Asphalt", "surface=asphalt"));
        assert!(same("overtaking=both", "overtaking=yes") && same("change=not_left", "change=only_right"));
        assert!(same("overtaking=forward", "overtaking=no") && same("priority_road=end", "priority_road=no"));
        assert!(!same("overtaking=caution", "overtaking=no") && !same("change=not_left", "change=not_right"));
        assert!(!same("overtaking=no", "overtaking=yes") && !same("priority_road=yes", "priority_road=end"));
        check(&STREET, true, &["surface=asphalt;gravel", "smoothness=poor", "bicycle_road=no", "cyclestreet=no", "segregated=weird", "bicycle=official"]);
        check(&STREET, false, &["hgv=military", "ohv=no", "ski=no"]);
    }

    #[test]
    fn the_lists_that_miscount_the_lanes_say_nothing() {
        let street = ["highway=primary", "oneway=yes", "lanes=3", "psv:lanes=yes|yes|designated", "turn:lanes=left||"];
        check(&street, true, &["bus:lanes=yes|yes|yes|designated"]);
    }
}
