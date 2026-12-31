//! What a junction can claim, Before (the junction as imported) against After (its design): the length of each
//! crossing, the longest walk without a refuge, the crossings added, the corners tightened and the control. Data only
//! (`cityloom_util_design_model::claims::Claim`), in the fixed order of `ClaimKind`; a claim whose value did not change is not offered.
//! Before's arms are its own, numbered by the junction made from the city, so an arm of After is paired with the one
//! of Before that carries the same street (`ArmView.edge`), or the same uid on a junction that is no city's. The claims
//! of what the design gives buses (CLM-145) come first, and only with the place's facts.

use std::collections::BTreeMap;

use crate::junction::model::read_model::{ArmView, CornerView, JView};
use crate::junction::model::transit::Mode;
use crate::junction::model::{APPROACHES, control_key};
use cityloom_util_design_model::claims::{CheckRead, Claim, ClaimKey, ClaimKind, judged, listed, route_names, source_line};
use cityloom_util_design_model::place_facts::{ArmRoute, JunctionPlaceFacts};
use cityloom_util_text_model::said::{Arg, Said};

/// The claims of a junction whose Before is `before` and whose After is `after`.
pub fn claims(before: &JView, after: &JView, transit: Option<&JunctionPlaceFacts>, arm_keys: &BTreeMap<u32, String>) -> Vec<Claim> {
    let checks: Vec<CheckRead> = after.checks.iter().map(|c| (c.id, c.ok, c.profile_figures.as_slice())).collect();
    let claim = |kind: ClaimKind, arm: Option<u32>, said: Said, rules: Vec<&'static str>| judged(ClaimKey { kind, arm }, said, rules, &checks);
    let partner = |a: &ArmView| before.arms.iter().find(|b| paired(b, a));
    let mut out = transit.map_or_else(Vec::new, |facts| buses(before, after, facts, arm_keys));
    for a in &after.arms {
        let (Some(b), Some(ac)) = (partner(a), a.crossing.as_ref()) else { continue };
        let Some(bc) = b.crossing.as_ref() else { continue };
        if bc.distance_mm != ac.distance_mm {
            let said = Said::new("claim-crossing")
                .with("arm", Arg::Said(Box::new(a.label.clone())))
                .with("before", Arg::Length(bc.distance_mm))
                .with("after", Arg::Length(ac.distance_mm));
            out.push(claim(ClaimKind::Crossing, Some(a.uid), said, vec!["crossing"]));
        }
    }
    if let (Some(b), Some(a)) = (longest_stage(before), longest_stage(after))
        && b != a
    {
        let said = Said::new("claim-longest-stage").with("before", Arg::Length(b)).with("after", Arg::Length(a));
        out.push(claim(ClaimKind::LongestStage, None, said, vec!["crossing"]));
    }
    let added = after.arms.iter().filter(|a| a.crossing.is_some() && partner(a).is_none_or(|b| b.crossing.is_none())).count();
    if added > 0 {
        out.push(claim(ClaimKind::CrossingsAdded, None, Said::new("claim-crossings-added").with("count", Arg::Num(added as i64)), Vec::new()));
    }
    let tightened = after
        .arms
        .iter()
        .filter_map(|a| Some((corner_of(before, partner(a)?.uid)?, corner_of(after, a.uid)?)))
        .filter(|(b, a)| a.radius_mm < b.radius_mm)
        .count();
    if tightened > 0 {
        // No check judges a corner's turning speed against a source yet, so the claim rests on no rule.
        let said = Said::new("claim-corners")
            .with("count", Arg::Num(tightened as i64))
            .with("before", fastest(&before.corners))
            .with("after", fastest(&after.corners));
        out.push(claim(ClaimKind::Corners, None, said, Vec::new()));
    }
    if before.control_index != after.control_index {
        let said =
            Said::new("claim-control").with("before", Arg::Msg(control_key(before.control_index))).with("after", Arg::Msg(control_key(after.control_index)));
        out.push(claim(ClaimKind::Control, None, said, Vec::new()));
    }
    out
}

/// The claims of what the design gives the buses that arrive (CLM-145): signal priority, then queue jumps, each where
/// Before did not have it, on an arm a bus may still enter by and a route of `facts` arrives by. Feed facts only.
fn buses(before: &JView, after: &JView, facts: &JunctionPlaceFacts, arm_keys: &BTreeMap<u32, String>) -> Vec<Claim> {
    let was = |a: &ArmView| before.arms.iter().find(|b| paired(b, a)).map(|b| &b.transit);
    let gains = |a: &ArmView| {
        let had = was(a).and_then(|t| t.priority);
        let mode = a.transit.priority?;
        let more = (mode.early_green() && !had.is_some_and(Mode::early_green)) || (mode.extends() && !had.is_some_and(Mode::extends));
        more.then_some(match mode {
            Mode::EarlyGreen => "claim-priority-early-green",
            Mode::Extension => "claim-priority-extension",
            Mode::Both => "claim-priority-both",
        })
    };
    let priority = arriving(after, facts, arm_keys, gains);
    let queue = |a: &ArmView| (a.transit.queue_jump && was(a).is_none_or(|t| !is_queue_jump(t.approach))).then_some(());
    let queue = arriving(after, facts, arm_keys, queue);

    let mut out = Vec::new();
    if !priority.is_empty() {
        out.push(arms_claim(ClaimKind::SignalPriority, "claim-signal-priority", priority, facts, |arm, gives, served| {
            Said::new("claim-priority-arm").with("arm", arm).with("gives", Arg::Msg(gives)).with("served", served)
        }));
    }
    if !queue.is_empty() {
        out.push(arms_claim(ClaimKind::QueueJump, "claim-queue-jump", queue, facts, |arm, (), served| {
            Said::new("claim-queue-arm").with("arm", arm).with("served", served)
        }));
    }
    out
}

/// An arm of the design, what it gives its buses, and the routes that arrive by it.
struct Arriving<'a, T> {
    arm: &'a ArmView,
    gives: T,
    routes: Vec<&'a ArmRoute>,
}

/// The arms `gives` something that a bus may enter by and a route arrives by. A route with no number cannot be named,
/// and one whose feed `facts` has no date for has no source to show.
fn arriving<'a, T>(
    after: &'a JView,
    facts: &'a JunctionPlaceFacts,
    arm_keys: &BTreeMap<u32, String>,
    gives: impl Fn(&ArmView) -> Option<T>,
) -> Vec<Arriving<'a, T>> {
    let named = |r: &ArmRoute| !r.reference.trim().is_empty() && facts.sources.iter().any(|s| s.feed == r.feed);
    after
        .arms
        .iter()
        .filter(|a| a.transit.buses_enter)
        .filter_map(|arm| {
            let key = arm_keys.get(&arm.uid)?;
            let routes: Vec<&ArmRoute> = facts.routes.iter().filter(|r| r.from == *key && named(r)).collect();
            let gives = gives(arm).filter(|_| !routes.is_empty())?;
            Some(Arriving { arm, gives, routes })
        })
        .collect()
}

/// The claim of `kind` saying `key` of `arms`, each as `entry` says it, with the line that says where the routes come from.
fn arms_claim<T>(kind: ClaimKind, key: &'static str, arms: Vec<Arriving<T>>, facts: &JunctionPlaceFacts, entry: impl Fn(Arg, T, Arg) -> Said) -> Claim {
    let routes: Vec<&ArmRoute> = arms.iter().flat_map(|a| a.routes.iter().copied()).collect();
    let names = |routes: &[&ArmRoute]| routes.iter().map(|r| (r.reference.clone(), r.agency.clone())).collect::<Vec<_>>();
    let all = names(&routes);
    let all: Vec<(&str, &str)> = all.iter().map(|(r, a)| (r.as_str(), a.as_str())).collect();
    let count = arms.len() as i64;
    let entries = arms.into_iter().map(|a| {
        let own: Vec<(&str, &str)> = a.routes.iter().map(|r| (r.reference.as_str(), r.agency.as_str())).collect();
        let named = route_names(&own, &all);
        let count = named.len() as i64;
        let list = named
            .into_iter()
            .rev()
            .reduce(|rest, first| Said::new("claim-arm-routes-more").with("first", Arg::Said(Box::new(first))).with("rest", Arg::Said(Box::new(rest))));
        let list = list.map_or_else(|| Arg::Text(String::new()), |said| Arg::Said(Box::new(said)));
        let served = Said::new("claim-arm-routes").with("count", Arg::Num(count)).with("routes", list);
        entry(Arg::Said(Box::new(a.arm.label.clone())), a.gives, Arg::Said(Box::new(served)))
    });
    let arms = listed(entries.collect()).map_or_else(|| Arg::Text(String::new()), |said| Arg::Said(Box::new(said)));
    let said = Said::new(key).with("count", Arg::Num(count)).with("arms", arms);
    let feeds: Vec<&str> = routes.iter().map(|r| r.feed.as_str()).collect();
    let agencies: Vec<String> = routes.iter().map(|r| r.agency.clone()).collect();
    let sources: Vec<_> = facts.sources.iter().filter(|s| feeds.contains(&s.feed.as_str())).cloned().collect();
    let mut claim = judged(ClaimKey::of(kind), said, Vec::new(), &[]);
    claim.source = Some(source_line(&agencies, &sources));
    claim.feeds = sources;
    claim
}

/// Whether approach measure `approach` (an index into `APPROACHES`) is a queue jump; a bus gate is not.
fn is_queue_jump(approach: usize) -> bool {
    APPROACHES[approach].id.starts_with("queue-")
}

/// Whether arm `b` of Before is arm `a` of After: the same street, or the same uid on a junction that is no city's.
fn paired(b: &ArmView, a: &ArmView) -> bool {
    if a.edge != 0 || b.edge != 0 { a.edge == b.edge } else { a.uid == b.uid }
}

/// The corner of `view` clockwise of arm `uid`.
fn corner_of(view: &JView, uid: u32) -> Option<&CornerView> {
    view.corners.iter().find(|c| c.uid == uid)
}

/// The longest walk without a refuge over the junction's crossings, if it has any.
fn longest_stage(view: &JView) -> Option<i32> {
    view.arms.iter().filter_map(|a| a.crossing.as_ref().map(|c| c.stage_mm)).max()
}

/// The fastest turn at any corner, in whole km/h.
fn fastest(corners: &[CornerView]) -> Arg {
    let kmh = corners.iter().map(|c| c.speed_kmh).fold(0.0_f64, f64::max).round() as i64;
    Arg::Said(Box::new(Said::new("st-speed-kmh").with("kmh", Arg::Num(kmh))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::model::plans::{DEFAULT_PLAN, DayType};
    use crate::junction::model::transit::Mode;
    use crate::junction::model::{Junction, PRIORITY, RULE_DEAD_END, junction_biked};
    use cityloom_util_design_model::place_facts::FeedDate;
    use cityloom_util_text_model::word_testing::{en, fr};

    fn arm_of(j: &Junction, bearing: i32) -> u32 {
        j.current().arms.iter().find(|a| a.bearing == bearing).unwrap().uid
    }

    fn kinds(claims: &[Claim]) -> Vec<ClaimKind> {
        claims.iter().map(|c| c.key.kind).collect()
    }

    fn said(claims: &[Claim], kind: ClaimKind) -> Said {
        claims.iter().find(|c| c.key.kind == kind).unwrap_or_else(|| panic!("no {kind:?} claim in {:?}", kinds(claims))).said.clone()
    }

    /// The claims of sample `n` once `edit` is made to it.
    fn after(n: usize, edit: impl FnOnce(&mut Junction)) -> Vec<Claim> {
        let before = Junction::new(n);
        let mut j = Junction::new(n);
        edit(&mut j);
        claims(&before.view(), &j.view(), None, &BTreeMap::new())
    }

    #[test]
    fn an_unchanged_junction_offers_no_claims() {
        let j = Junction::new(0);
        assert!(claims(&j.view(), &j.view(), None, &BTreeMap::new()).is_empty());
    }

    #[test]
    fn a_bulb_shortens_its_crossing() {
        let mut arm = 0;
        let c = after(0, |j| {
            arm = arm_of(j, 90); // Sample Street 1, road 11.4 m
            assert!(j.set_bulb(arm, 0, true));
        });
        assert_eq!(kinds(&c), [ClaimKind::Crossing], "the street across keeps its 11.4 m, still the longest walk");
        assert_eq!(c[0].key.arm, Some(arm));
        assert_eq!(c[0].rules, ["crossing"]);
        assert!(en(&c[0].said).ends_with(": 11.4 m before, 9.0 m after."), "{}", en(&c[0].said));
        assert!(en(&c[0].said).starts_with("Crossing "), "{}", en(&c[0].said));
    }

    #[test]
    fn an_island_taken_out_lengthens_the_longest_walk() {
        let c = after(0, |j| {
            let (n, s) = (arm_of(j, 0), arm_of(j, 180));
            assert!(j.set_island(n, false) && j.set_island(s, false));
        });
        assert!(kinds(&c).contains(&ClaimKind::LongestStage), "{:?}", kinds(&c));
        assert_eq!(en(&said(&c, ClaimKind::LongestStage)), "Longest walk without a refuge: 11.4 m before, 20.0 m after.");
        assert!(!kinds(&c).contains(&ClaimKind::Crossing), "an island changes the stages, not the curb-to-curb length");
    }

    #[test]
    fn a_new_crossing_is_counted_not_measured() {
        let mut before = Junction::new(0);
        let arm = arm_of(&before, 90);
        assert!(before.set_crossing(arm, false));
        let mut j = before.clone();
        assert!(j.set_crossing(arm, true));
        let c = claims(&before.view(), &j.view(), None, &BTreeMap::new());
        assert_eq!(kinds(&c), [ClaimKind::CrossingsAdded]);
        assert_eq!(en(&c[0].said), "One crossing added.");
        assert_eq!(fr(&c[0].said), "Une traversée ajoutée.");
    }

    #[test]
    fn tightened_corners_and_their_fastest_turn() {
        let c = after(0, |j| {
            let uids: Vec<u32> = j.current().arms.iter().map(|a| a.uid).collect();
            for uid in uids {
                assert!(j.set_corner(uid, 3_000));
            }
        });
        assert_eq!(kinds(&c), [ClaimKind::Corners]);
        assert_eq!(en(&c[0].said), "4 corners tightened: fastest turn 15 km/h before, 11 km/h after.");
        assert!(c[0].rules.is_empty(), "no rule judges a turn against a source");
    }

    #[test]
    fn a_new_control_is_claimed() {
        let c = after(1, |j| assert!(j.set_control(crate::junction::model::ALL_WAY_STOP)));
        assert_eq!(kinds(&c), [ClaimKind::Control]);
        assert_eq!(en(&c[0].said), "Control: Side streets stop before, All-way stop after.");
        assert_eq!(fr(&c[0].said), "Contrôle\u{a0}: Arrêt sur les rues secondaires avant, Arrêt toutes directions après.");
    }

    #[test]
    fn a_signal_and_a_roundabout_are_claimed() {
        use crate::junction::model::{ROUNDABOUT, SIGNAL};
        let c = after(1, |j| assert!(j.set_control(SIGNAL)));
        assert_eq!(en(&said(&c, ClaimKind::Control)), "Control: Side streets stop before, Traffic signal after.");
        let c = after(1, |j| assert!(j.set_control(ROUNDABOUT)));
        assert_eq!(en(&said(&c, ClaimKind::Control)), "Control: Side streets stop before, Roundabout after.");
        assert_eq!(fr(&said(&c, ClaimKind::Control)), "Contrôle\u{a0}: Arrêt sur les rues secondaires avant, Carrefour giratoire après.");
    }

    #[test]
    fn arms_are_paired_by_their_street_not_their_uid() {
        let before = Junction::new(0);
        let mut j = Junction::new(0);
        let arm = arm_of(&j, 90);
        assert!(j.set_bulb(arm, 0, true));
        let (mut b, mut a) = (before.view(), j.view());
        for (i, x) in b.arms.iter_mut().enumerate() {
            x.edge = 100 + i as u32;
        }
        for (i, x) in a.arms.iter_mut().enumerate() {
            x.edge = 100 + i as u32;
            x.uid += 50;
        }
        for x in &mut a.corners {
            x.uid += 50;
        }
        let c = claims(&b, &a, None, &BTreeMap::new());
        assert_eq!(kinds(&c), [ClaimKind::Crossing]);
        assert_eq!(c[0].key.arm, Some(arm + 50), "the key holds the design's arm");
    }

    #[test]
    fn claims_come_in_the_fixed_order() {
        let c = after(0, |j| {
            let (e, n, s) = (arm_of(j, 90), arm_of(j, 0), arm_of(j, 180));
            assert!(j.set_bulb(e, 0, true));
            assert!(j.set_island(n, false) && j.set_island(s, false));
            assert!(j.set_corner(e, 3_000));
            assert!(j.set_control(crate::junction::model::ALL_WAY_STOP));
        });
        assert_eq!(kinds(&c), [ClaimKind::Crossing, ClaimKind::LongestStage, ClaimKind::Corners, ClaimKind::Control]);
    }

    // ---- what the design gives the buses that arrive (CLM-145) ----

    fn key_of(uid: u32) -> String {
        format!("w{uid}")
    }

    fn route(from: u32, reference: &str, agency: &str, feed: &str) -> ArmRoute {
        ArmRoute { from: key_of(from), reference: reference.to_owned(), feed: feed.to_owned(), agency: agency.to_owned() }
    }

    fn facts(routes: Vec<ArmRoute>) -> JunctionPlaceFacts {
        let feed = |feed: &str, date: &str| FeedDate { feed: feed.to_owned(), version: "v1".to_owned(), date: date.to_owned() };
        JunctionPlaceFacts { sources: vec![feed("f-a", "2026-12-21"), feed("f-b", "2026-11-02")], routes }
    }

    /// The transit claims of `j` against `before`, with `facts`.
    fn transit_claims_of(before: &Junction, j: &Junction, facts: &JunctionPlaceFacts) -> Vec<Claim> {
        let keys = j.current().arms.iter().map(|a| (a.uid, key_of(a.uid))).collect();
        let mut c = claims(&before.view(), &j.view(), Some(facts), &keys);
        c.retain(|c| matches!(c.key.kind, ClaimKind::SignalPriority | ClaimKind::QueueJump));
        c
    }

    /// A signal with a bus lane on its north and east streets, as imported; its north and east streets.
    fn signal() -> (Junction, u32, u32) {
        let mut j = junction_biked();
        let (n, e) = (arm_of(&j, 0), arm_of(&j, 90));
        assert!(j.set_bus_lane(n, true) && j.set_bus_lane(e, true));
        (j, n, e)
    }

    fn label(j: &Junction, uid: u32) -> String {
        en(&j.view().arms.iter().find(|a| a.uid == uid).unwrap().label)
    }

    #[test]
    fn priority_is_claimed_for_each_arm_a_route_arrives_by() {
        let (before, n, e) = signal();
        let mut j = before.clone();
        assert!(j.set_transit_priority(n, Some(Mode::EarlyGreen)) && j.set_transit_priority(e, Some(Mode::Both)));
        let f = facts(vec![route(n, "24", "STM", "f-a"), route(n, "55", "STM", "f-a"), route(e, "80", "STM", "f-a")]);
        let c = transit_claims_of(&before, &j, &f);
        assert_eq!(kinds(&c), [ClaimKind::SignalPriority]);
        assert_eq!((c[0].key.arm, c[0].meets.is_none(), c[0].rules.is_empty()), (None, true, true));
        let (north, east) = (label(&j, n), label(&j, e));
        assert_eq!(
            en(&c[0].said),
            format!("Signal priority for buses: {north}: early green (routes 24, 55); {east}: early green and green extension (route 80).")
        );
        let said = fr(&c[0].said);
        assert!(said.starts_with("Priorité aux feux pour les autobus\u{a0}: "), "{said}");
        assert!(said.contains(": vert hâtif (lignes 24, 55); "), "{said}");
        assert!(said.ends_with(": vert hâtif et prolongation du vert (ligne 80)."), "{said}");
        assert_eq!(en(c[0].source.as_ref().unwrap()), "STM, schedule of 2026-12-21", "only the feeds of the routes said");
        // An extension alone is said as such.
        assert!(j.set_transit_priority(n, Some(Mode::Extension)) && j.set_transit_priority(e, None));
        let c = transit_claims_of(&before, &j, &f);
        assert_eq!(en(&c[0].said), format!("Signal priority for buses: {north}: green extension (routes 24, 55)."));
    }

    #[test]
    fn an_arm_no_route_arrives_by_is_left_out() {
        let (before, n, e) = signal();
        let mut j = before.clone();
        assert!(j.set_transit_priority(n, Some(Mode::Both)) && j.set_transit_priority(e, Some(Mode::Both)));
        assert!(j.set_approach(n, 2) && j.set_approach(e, 2));
        let c = transit_claims_of(&before, &j, &facts(vec![route(e, "80", "STM", "f-a"), route(n, " ", "STM", "f-a")]));
        assert_eq!(kinds(&c), [ClaimKind::SignalPriority, ClaimKind::QueueJump]);
        for claim in &c {
            let said = en(&claim.said);
            assert!(said.contains(&label(&j, e)) && !said.contains(&label(&j, n)), "a route with no number is not named: {said}");
        }
        assert!(transit_claims_of(&before, &j, &facts(Vec::new())).is_empty(), "no route, no claim");
        let keys = BTreeMap::new();
        assert!(claims(&before.view(), &j.view(), Some(&facts(vec![route(e, "80", "STM", "f-a")])), &keys).iter().all(|c| c.source.is_none()));
        assert!(claims(&before.view(), &j.view(), None, &keys).iter().all(|c| c.source.is_none()), "no facts, no claim");
    }

    #[test]
    fn a_number_under_two_agencies_is_named_with_its_agency() {
        let (before, n, e) = signal();
        let mut j = before.clone();
        assert!(j.set_approach(n, 2) && j.set_approach(e, 2));
        let f = facts(vec![route(n, "24", "STM", "f-a"), route(n, "24", "STM", "f-a"), route(e, "24", "RTL", "f-b")]);
        let c = transit_claims_of(&before, &j, &f);
        let (north, east) = (label(&j, n), label(&j, e));
        assert_eq!(en(&c[0].said), format!("Queue jumps for buses added: {north}: route 24 (STM); {east}: route 24 (RTL)."));
        assert_eq!(en(c[0].source.as_ref().unwrap()), "RTL; STM, schedule of 2026-11-02; 2026-12-21");
    }

    #[test]
    fn priority_without_a_signal_offers_nothing() {
        let (before, n, _) = signal();
        let mut j = before.clone();
        assert!(j.set_transit_priority(n, Some(Mode::Both)));
        let f = facts(vec![route(n, "24", "STM", "f-a")]);
        assert_eq!(kinds(&transit_claims_of(&before, &j, &f)), [ClaimKind::SignalPriority]);
        assert!(j.set_control(PRIORITY));
        assert!(transit_claims_of(&before, &j, &f).is_empty());
    }

    #[test]
    fn priority_the_editor_says_gives_nothing_is_not_claimed() {
        let (before, n, _) = signal();
        let f = facts(vec![route(n, "24", "STM", "f-a")]);
        let mut j = before.clone();
        assert!(j.set_transit_priority(n, Some(Mode::Both)));
        // Kept with no transit left on the street.
        let mut gone = j.clone();
        assert!(gone.set_bus_lane(n, false));
        assert!(transit_claims_of(&before, &gone, &f).is_empty());
        // Buses may not enter by a dead end.
        let mut dead = j.clone();
        assert!(dead.set_rule(n, RULE_DEAD_END));
        assert!(transit_claims_of(&before, &dead, &f).is_empty());
        // Already given in Before: nothing gained.
        assert!(transit_claims_of(&j, &j, &f).is_empty());
    }

    #[test]
    fn priority_is_only_what_every_plan_that_runs_gives() {
        let (before, n, _) = signal();
        let f = facts(vec![route(n, "24", "STM", "f-a")]);
        let mut j = before.clone();
        assert!(j.set_transit_priority(n, Some(Mode::Both)));
        assert!(j.add_plan("Night"));
        let night = j.current().plans[0].id;
        j.view_plan(night);
        assert!(j.set_transit_priority(n, Some(Mode::Extension)));
        let north = label(&j, n);
        // A plan no period runs changes nothing.
        assert!(en(&transit_claims_of(&before, &j, &f)[0].said).contains("early green and green extension"));
        assert!(j.add_period(DayType::Weekday, 22 * 60, night));
        let said = format!("Signal priority for buses: {north}: green extension (route 24).");
        assert_eq!(en(&transit_claims_of(&before, &j, &f)[0].said), said, "shown the night plan");
        j.view_plan(DEFAULT_PLAN);
        assert_eq!(en(&transit_claims_of(&before, &j, &f)[0].said), said, "and the default: the plan shown changes no claim");
        j.view_plan(night);
        assert!(j.set_transit_priority(n, None));
        assert!(transit_claims_of(&before, &j, &f).is_empty());
    }

    #[test]
    fn the_default_plan_counts_toward_what_is_given() {
        let (before, n, _) = signal();
        let f = facts(vec![route(n, "24", "STM", "f-a")]);
        let mut j = before.clone();
        assert!(j.set_transit_priority(n, Some(Mode::Extension)));
        assert!(j.add_plan("Night"));
        let night = j.current().plans[0].id;
        j.view_plan(night);
        assert!(j.set_transit_priority(n, Some(Mode::Both)));
        assert!(j.add_period(DayType::Weekday, 22 * 60, night));
        let said = format!("Signal priority for buses: {}: green extension (route 24).", label(&j, n));
        assert_eq!(en(&transit_claims_of(&before, &j, &f)[0].said), said, "the night plan's early green is not all day");
    }

    #[test]
    fn a_queue_jump_is_claimed_and_a_gate_is_not() {
        let (before, n, e) = signal();
        let f = facts(vec![route(n, "24", "STM", "f-a"), route(e, "80", "STM", "f-a")]);
        let mut j = before.clone();
        assert!(j.set_approach(n, 2) && j.set_approach(e, 4));
        let c = transit_claims_of(&before, &j, &f);
        assert_eq!(kinds(&c), [ClaimKind::QueueJump]);
        assert_eq!(en(&c[0].said), format!("Queue jump for buses added: {}: route 24.", label(&j, n)));
        let said = fr(&c[0].said);
        assert!(said.starts_with("Dépassement de file ajouté pour les autobus\u{a0}: "), "{said}");
        assert!(said.ends_with("\u{a0}: ligne 24."), "{said}");
        assert_eq!(en(c[0].source.as_ref().unwrap()), "STM, schedule of 2026-12-21");
        // A queue jump in Before, of whatever kind, is not added again.
        let had = j.clone();
        assert!(j.set_approach(n, 3));
        assert!(transit_claims_of(&had, &j, &f).is_empty());
    }

    #[test]
    fn a_queue_jump_the_editor_says_cannot_work_is_not_claimed() {
        let mut before = junction_biked();
        let n = arm_of(&before, 0);
        let f = facts(vec![route(n, "24", "STM", "f-a")]);
        let mut j = before.clone();
        assert!(j.set_approach(n, 1));
        let offset = j.view().arms.iter().find(|a| a.uid == n).unwrap().transit.problems.clone();
        assert_eq!(offset.len(), 1, "no parking to offset it from");
        assert!(transit_claims_of(&before, &j, &f).is_empty());
        // A virtual one needs a signal.
        assert!(before.set_control(PRIORITY));
        let mut j = before.clone();
        assert!(j.set_approach(n, 3));
        assert!(transit_claims_of(&before, &j, &f).is_empty());
        let mut j = before.clone();
        assert!(j.set_approach(n, 2));
        assert_eq!(kinds(&transit_claims_of(&before, &j, &f)), [ClaimKind::QueueJump], "a curbside one needs none");
        assert!(j.set_rule(n, RULE_DEAD_END));
        assert!(transit_claims_of(&before, &j, &f).is_empty(), "no bus enters by a dead end");
    }

    #[test]
    fn the_simulations_bus_count_is_never_said() {
        let (before, n, _) = signal();
        let mut j = before.clone();
        assert!(j.set_transit_priority(n, Some(Mode::Both)) && j.set_buses(n, 47));
        let c = transit_claims_of(&before, &j, &facts(vec![route(n, "24", "STM", "f-a")]));
        for said in [en(&c[0].said), fr(&c[0].said)] {
            assert!(!said.contains("47"), "{said}");
        }
    }

    #[test]
    fn a_virtual_queue_jump_at_a_signal_is_claimed() {
        let (before, n, _) = signal();
        let mut j = before.clone();
        assert!(j.set_approach(n, 3));
        let c = transit_claims_of(&before, &j, &facts(vec![route(n, "24", "STM", "f-a")]));
        assert_eq!(kinds(&c), [ClaimKind::QueueJump]);
        let said = fr(&c[0].said);
        assert!(said.starts_with("Dépassement de file ajouté pour les autobus\u{a0}: "), "a virtual one adds no lane: {said}");
    }

    #[test]
    fn priority_that_only_adds_to_what_before_had_is_claimed_and_a_loss_is_not() {
        let (mut before, n, _) = signal();
        assert!(before.set_transit_priority(n, Some(Mode::EarlyGreen)));
        let f = facts(vec![route(n, "24", "STM", "f-a")]);
        let mut j = before.clone();
        assert!(j.set_transit_priority(n, Some(Mode::Both)));
        let said = format!("Signal priority for buses: {}: early green and green extension (route 24).", label(&j, n));
        assert_eq!(en(&transit_claims_of(&before, &j, &f)[0].said), said);
        assert!(transit_claims_of(&j, &before, &f).is_empty(), "an extension taken away is no gain");
    }

    #[test]
    fn a_route_whose_feed_has_no_date_is_not_named() {
        let (before, n, _) = signal();
        let mut j = before.clone();
        assert!(j.set_approach(n, 2));
        assert!(transit_claims_of(&before, &j, &facts(vec![route(n, "24", "STM", "f-unknown")])).is_empty());
    }
}
