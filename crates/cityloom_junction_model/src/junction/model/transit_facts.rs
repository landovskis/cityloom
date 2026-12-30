//! What the timetable says of the buses through a junction (CLM-143), listed by the street they arrive by. Derived,
//! never saved. Pure, no wording. (`transit.rs` is transit signal priority.)

use cityloom_util_text_model::said::Said;

/// How a route turns through the junction, as the streets' geometry has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassageTurn {
    Straight,
    Left,
    Right,
    UTurn,
}

/// One way through the junction that a route takes.
#[derive(Clone, Debug, PartialEq)]
pub struct TransitPassage {
    /// The number or letter riders know the route by; empty when unknown.
    pub reference: String,
    /// Empty when unknown.
    pub agency: String,
    /// The day its feed was fetched; `None` for a route only OpenStreetMap maps.
    pub fetched: Option<String>,
    /// The street it arrives by, as `Arm.edge`; `None` when not known.
    pub from: Option<u32>,
    /// The street it leaves by, likewise.
    pub to: Option<u32>,
    pub turn: Option<PassageTurn>,
    /// Buses per hour in each period; `None` where no timetable says.
    pub buses_per_hour: Option<[f64; 6]>,
}

/// An arm as the list names it.
#[derive(Clone, Debug, PartialEq)]
pub struct ListArm {
    pub uid: u32,
    /// The city street it is (`Arm.edge`).
    pub edge: u32,
    pub bearing: i32,
    pub label: Said,
}

/// What an arm is called in the list: its label, and its bearing where another arm has the same label.
#[derive(Clone, Debug, PartialEq)]
pub struct ArmName {
    pub label: Said,
    pub bearing: Option<i32>,
}

/// One route's way through, arriving by the street of its group.
#[derive(Clone, Debug, PartialEq)]
pub struct PassageRow {
    pub reference: String,
    pub agency: String,
    pub turn: Option<PassageTurn>,
    /// The street it leaves by; `None` when not known.
    pub leaves: Option<ArmName>,
    pub buses_per_hour: Option<[f64; 6]>,
}

/// The routes arriving by one arm, or by a street that is not known.
#[derive(Clone, Debug, PartialEq)]
pub struct ArmGroup {
    /// The arm's uid and name; `None` for routes whose arriving street is not known.
    pub arm: Option<(u32, ArmName)>,
    pub rows: Vec<PassageRow>,
}

/// What the page lists at one level.
#[derive(Clone, Debug, PartialEq)]
pub struct TransitList {
    /// Whether any feed gives a timetable for the area.
    pub timetable: bool,
    /// In the arms' order, routes with no known arriving street last.
    pub groups: Vec<ArmGroup>,
    /// The numbers of the routes only OpenStreetMap maps, each once; at the junction's level alone.
    pub openstreetmap: Vec<String>,
    /// At an arm's level: some route through the junction has no known arriving street, so is listed at the
    /// junction's level alone.
    pub unplaced_elsewhere: bool,
    /// Each feed's agency (none where not named) and the day it was fetched, of the routes listed.
    pub feeds: Vec<(Option<String>, String)>,
}

/// The list of `passages` through the junction of `arms`: all of them, or those arriving by the arm `only`.
pub fn list(passages: &[TransitPassage], arms: &[ListArm], only: Option<u32>, timetable: bool) -> TransitList {
    let name = |arm: &ListArm| {
        let shared = arms.iter().filter(|a| a.label == arm.label).count() > 1;
        ArmName { label: arm.label.clone(), bearing: shared.then_some(arm.bearing) }
    };
    let by_street = |street: Option<u32>| street.and_then(|s| arms.iter().find(|a| a.edge == s));
    let row = |p: &TransitPassage| PassageRow {
        reference: p.reference.clone(),
        agency: p.agency.clone(),
        turn: p.turn,
        leaves: by_street(p.to).map(name),
        buses_per_hour: p.buses_per_hour,
    };
    // OpenStreetMap says neither which way a route arrives nor how it turns, so its routes are not grouped
    let (fed, mapped): (Vec<_>, Vec<_>) = passages.iter().partition(|p| p.fetched.is_some());
    let arriving = |arm: Option<u32>| fed.iter().copied().filter(move |p| by_street(p.from).map(|a| a.uid) == arm);
    let mut listed: Vec<&TransitPassage> = Vec::new();
    let mut groups = Vec::new();
    let wanted = arms.iter().filter(|a| only.is_none_or(|uid| a.uid == uid)).map(Some).chain(only.is_none().then_some(None));
    for arm in wanted {
        let rows: Vec<&TransitPassage> = arriving(arm.map(|a| a.uid)).collect();
        if rows.is_empty() {
            continue;
        }
        groups.push(ArmGroup { arm: arm.map(|a| (a.uid, name(a))), rows: rows.iter().map(|p| row(p)).collect() });
        listed.extend(rows);
    }
    let mut openstreetmap: Vec<String> = Vec::new();
    if only.is_none() {
        for p in &mapped {
            if !openstreetmap.contains(&p.reference) {
                openstreetmap.push(p.reference.clone());
            }
        }
    }
    let unplaced_elsewhere = only.is_some() && (!mapped.is_empty() || arriving(None).next().is_some());
    let mut feeds: Vec<(Option<String>, String)> = Vec::new();
    for p in listed {
        let Some(fetched) = p.fetched.clone() else { continue };
        let feed = (Some(p.agency.clone()).filter(|a| !a.is_empty()), fetched);
        if !feeds.contains(&feed) {
            feeds.push(feed);
        }
    }
    TransitList { timetable, groups, openstreetmap, unplaced_elsewhere, feeds }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_util_text_model::said::Arg;

    fn arm(uid: u32, edge: u32, bearing: i32, label: &str) -> ListArm {
        ListArm { uid, edge, bearing, label: Said::new("jn-arm-name").with("street", Arg::Text(label.into())) }
    }

    fn arms() -> Vec<ListArm> {
        vec![arm(1, 11, 0, "North"), arm(2, 12, 90, "East"), arm(3, 13, 180, "South")]
    }

    fn passage(reference: &str, from: Option<u32>, to: Option<u32>) -> TransitPassage {
        TransitPassage {
            reference: reference.into(),
            agency: "STM".into(),
            fetched: Some("2026-12-01".into()),
            from,
            to,
            turn: Some(PassageTurn::Left),
            buses_per_hour: Some([8.0; 6]),
        }
    }

    fn mapped(reference: &str) -> TransitPassage {
        TransitPassage { agency: String::new(), fetched: None, turn: None, buses_per_hour: None, ..passage(reference, None, None) }
    }

    fn shape(list: &TransitList) -> Vec<(Option<u32>, Vec<&str>)> {
        list.groups.iter().map(|g| (g.arm.as_ref().map(|a| a.0), g.rows.iter().map(|r| r.reference.as_str()).collect())).collect()
    }

    #[test]
    fn routes_are_grouped_by_the_arm_they_arrive_by() {
        let passages = [passage("80", Some(13), Some(11)), passage("24", Some(11), Some(12)), passage("97", Some(11), Some(13))];
        let found = list(&passages, &arms(), None, true);
        assert_eq!(shape(&found), [(Some(1), vec!["24", "97"]), (Some(3), vec!["80"])]);
        let row = &found.groups[0].rows[0];
        assert_eq!(row.leaves.as_ref().map(|l| &l.label), Some(&arms()[1].label));
        assert_eq!((row.turn, row.buses_per_hour), (Some(PassageTurn::Left), Some([8.0; 6])));
        assert_eq!(found.feeds, [(Some("STM".to_string()), "2026-12-01".to_string())]);
    }

    #[test]
    fn a_route_with_no_known_arm_is_listed_apart() {
        // no arriving street, a street that is no arm of this junction, and OpenStreetMap's, mapped twice
        let passages = [passage("24", None, Some(12)), passage("80", Some(99), Some(99)), mapped("7"), mapped("7"), passage("97", Some(12), None)];
        let found = list(&passages, &arms(), None, true);
        assert_eq!(shape(&found), [(Some(2), vec!["97"]), (None, vec!["24", "80"])]);
        assert_eq!(found.groups[1].rows[1].leaves, None);
        assert_eq!(found.openstreetmap, ["7"]);
        assert!(!found.unplaced_elsewhere);
    }

    #[test]
    fn a_street_s_level_lists_only_its_own() {
        let other = TransitPassage { agency: "RTL".into(), ..passage("80", Some(13), Some(11)) };
        let passages = [other, passage("24", Some(11), Some(12)), mapped("7")];
        let found = list(&passages, &arms(), Some(1), true);
        assert_eq!(shape(&found), [(Some(1), vec!["24"])]);
        assert!(found.openstreetmap.is_empty() && found.unplaced_elsewhere);
        assert_eq!(found.feeds, [(Some("STM".to_string()), "2026-12-01".to_string())], "of the routes listed alone");
        let none = list(&passages[..2], &arms(), Some(2), true);
        assert!(none.groups.is_empty() && !none.unplaced_elsewhere);
    }

    #[test]
    fn arms_of_one_name_are_told_apart_by_their_bearings() {
        let twins = [arm(1, 11, 0, "Main"), arm(2, 12, 30, "Main"), arm(3, 13, 180, "Other")];
        let found = list(&[passage("24", Some(11), Some(12)), passage("24", Some(12), Some(13))], &twins, None, true);
        let names: Vec<_> = found.groups.iter().map(|g| g.arm.as_ref().unwrap().1.bearing).collect();
        assert_eq!(names, [Some(0), Some(30)]);
        assert_eq!(found.groups[0].rows[0].leaves.as_ref().unwrap().bearing, Some(30));
        assert_eq!(found.groups[1].rows[0].leaves.as_ref().unwrap().bearing, None);
    }
}
