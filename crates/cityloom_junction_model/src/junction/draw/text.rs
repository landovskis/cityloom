//! What the page says in words after the junction changes: the status line, and
//! what a screen reader is told about an edit or a selection.
//!
//! A view words the status with `arms_text` and `fit_text`, which ask with the tracked `tr` and
//! `say`, so it is drawn again when the language is switched; a command uses the `_now` forms.

use crate::junction::model::calls::Detection;
use crate::junction::model::control_key;
use crate::junction::model::curbside::CurbUseView;
use crate::junction::model::read_model::{ArmView, JView};
use crate::junction::model::stops::{self, StopView};
use crate::street::model::{StopKindExt, UseExt};
use cityloom_util_text_model::catalogue::Side;
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::{Arg, Said, say, say_now};
use cityloom_util_text_model::units::Units;

/// How a message is asked for: tracked for a view, or as it is now for a command.
#[derive(Clone, Copy)]
struct Words<'a> {
    i18n: &'a I18n,
    watched: bool,
}

impl Words<'_> {
    fn tr(self, key: &str, args: &Args) -> String {
        if self.watched { self.i18n.tr(key, args) } else { self.i18n.tr_now(key, args) }
    }

    fn say(self, said: &Said) -> String {
        // The words of the status line speak of no length.
        if self.watched { say(self.i18n, Units::Metres, said) } else { say_now(self.i18n, Units::Metres, said) }
    }

    fn arms(self, v: &JView) -> String {
        self.tr("jn-arms", &Args::new().num("n", v.arms.len() as i64))
    }

    fn fit(self, v: &JView) -> String {
        let bad: Vec<&Said> = v.checks.iter().filter(|c| !c.ok).map(|c| &c.label).collect();
        match bad.len() {
            0 => {
                self.tr("jn-fit-ok", &Args::new().str("arms", self.arms(v)).str("control", self.tr(control_key(v.control_index), &Args::new()).to_lowercase()))
            }
            n => {
                let list = bad
                    .into_iter()
                    .cloned()
                    .reduce(|head, tail| Said::new("jn-list-comma").with("head", Arg::Said(Box::new(head))).with("tail", Arg::Said(Box::new(tail))))
                    .map(|l| self.say(&l).to_lowercase())
                    .unwrap_or_default();
                self.tr("jn-fit-bad", &Args::new().num("n", n as i64).str("checks", list))
            }
        }
    }
}

/// "5 streets", for a view: drawn again when the language changes.
pub fn arms_text(v: &JView, i18n: &I18n) -> String {
    Words { i18n, watched: true }.arms(v)
}

/// The status line, for a view: what needs attention, or that every check passes.
pub fn fit_text(v: &JView, i18n: &I18n) -> String {
    Words { i18n, watched: true }.fit(v)
}

/// The status line, for a command: nothing is watched.
pub fn fit_text_now(v: &JView, i18n: &I18n) -> String {
    Words { i18n, watched: false }.fit(v)
}

/// What the last edit was, and where the junction stands.
pub fn edit_text(v: &JView, i18n: &I18n, units: Units) -> Option<String> {
    v.revisions.last().map(|r| i18n.tr_now("jn-edit", &Args::new().str("edit", say_now(i18n, units, &r.label)).str("fit", fit_text_now(v, i18n))))
}

/// How the plan serves the calls at the crossing of street `uid`, said after its mode or rate changes: "Crossing of
/// Main Street (north): 12 calls in the hour; served 9, delayed 3, ...", the longest wait as the totals give it (none
/// when no call was served), then, with passive detection, the calls cancelled and the walks skipped. None while it is
/// on recall or no phase walks it (the findings say why).
pub fn calls_text(v: &JView, i18n: &I18n, uid: u32) -> Option<String> {
    let calls = &v.signal.as_ref()?.calls;
    let crossing = calls.crossings.iter().find(|c| c.uid == uid)?;
    let t = crossing.totals?;
    let args = Args::new()
        .str("arm", say_now(i18n, Units::Metres, &crossing.label))
        .num("calls", i64::from(t.calls))
        .num("served", i64::from(t.served))
        .num("delayed", i64::from(t.delayed))
        .num("extended", i64::from(t.extended))
        .num("not_served", i64::from(t.not_served));
    // As the totals show it: a longest wait only when some call was served.
    let said = match t.longest_wait_s {
        Some(wait) => i18n.tr_now("jn-calls-said", &args.num("wait", i64::from(wait))),
        None => i18n.tr_now("jn-calls-said-no-wait", &args),
    };
    // Passive detection: what the people who left did to the hour (a push button cancels nothing).
    Some(match crossing.detection {
        Detection::PushButton => said,
        Detection::Passive => {
            let passive = Args::new().num("cancelled", i64::from(t.cancelled)).num("skipped", i64::from(t.walks_skipped));
            format!("{said} {}", i18n.tr_now("jn-calls-said-passive", &passive))
        }
    })
}

/// How street `uid`'s actuated phase and its vehicles fared over the hour, said after its actuation changes: "Main
/// Street (north): 300 vehicles in the hour; served 298, not served 2; average wait 21 s, longest 64 s. Its green: given
/// 95 times, skipped 25, extended 40 times by 120 s in all, ended early 90 times." None while it is on recall or has no
/// phase of its own.
pub fn actuation_text(v: &JView, i18n: &I18n, uid: u32) -> Option<String> {
    let act = &v.signal.as_ref()?.actuation;
    let street = act.streets.iter().find(|s| s.uid == uid)?;
    let t = act.approaches.iter().find(|a| a.arm == uid)?;
    let phases = act.phases.iter().filter(|p| p.arm == uid);
    let sum = |f: fn(&crate::junction::model::actuation::PhaseTotals) -> u32| phases.clone().map(f).sum::<u32>();
    let args = Args::new()
        .str("arm", say_now(i18n, Units::Metres, &street.label))
        .num("vehicles", i64::from(t.vehicles))
        .num("served", i64::from(t.served))
        .num("not_served", i64::from(t.not_served))
        .num("greens", i64::from(sum(|p| p.served)))
        .num("skipped", i64::from(sum(|p| p.skipped)))
        .num("extended", i64::from(sum(|p| p.extended)))
        .num("extended_s", i64::from(sum(|p| p.extended_s)))
        .num("early", i64::from(sum(|p| p.ended_early)));
    // As the totals show it: the waits only when some vehicle was served.
    Some(match (t.average_wait_s, t.longest_wait_s) {
        (Some(average), Some(longest)) => i18n.tr_now("jn-act-said", &args.num("average", i64::from(average)).num("longest", i64::from(longest))),
        _ => i18n.tr_now("jn-act-said-no-wait", &args),
    })
}

/// How street `uid`'s bike movement on detection fared over the hour, said after its detection changes: "Bikes from Main
/// Street (north): 30 calls in the hour; served 16, delayed 14, green extended 3 by 12 s in all, not served 0; longest
/// wait 53 s." None while it is on recall or no phase runs it.
pub fn bikes_text(v: &JView, i18n: &I18n, uid: u32) -> Option<String> {
    let bikes = &v.signal.as_ref()?.bicycles;
    let m = bikes.movements.iter().find(|m| m.uid == uid)?;
    let t = m.totals?;
    let args = Args::new()
        .str("arm", say_now(i18n, Units::Metres, &m.label))
        .num("calls", i64::from(t.calls))
        .num("served", i64::from(t.served))
        .num("delayed", i64::from(t.delayed))
        .num("extended", i64::from(t.extended))
        .num("extended_s", i64::from(t.extended_s))
        .num("not_served", i64::from(t.not_served));
    // As the totals show it: the longest wait only when some call was served.
    Some(match t.longest_wait_s {
        Some(wait) => i18n.tr_now("jn-bikes-said", &args.num("wait", i64::from(wait))),
        None => i18n.tr_now("jn-bikes-said-no-wait", &args),
    })
}

/// How the buses of street `uid`, given transit priority, fared over the hour, said after its priority changes: "Buses
/// on Main Street (north): 12 buses in the hour; on arrival 3, early green 4, extended 1, delayed 4, not served 0;
/// longest wait 50 s; delay moved to other approaches 41 s." None while it has none, or no transit or phase of its own.
pub fn transit_text(v: &JView, i18n: &I18n, uid: u32) -> Option<String> {
    let transit = &v.signal.as_ref()?.transit;
    let street = transit.streets.iter().find(|s| s.uid == uid)?;
    let t = street.totals?;
    let args = Args::new()
        .str("arm", say_now(i18n, Units::Metres, &street.label))
        .num("buses", i64::from(t.buses))
        .num("on_arrival", i64::from(t.on_arrival))
        .num("early", i64::from(t.early_green))
        .num("extended", i64::from(t.extended))
        .num("delayed", i64::from(t.delayed))
        .num("not_served", i64::from(t.not_served));
    // As the totals show it: the longest wait only when some bus was served.
    Some(match t.longest_wait_s {
        Some(wait) => i18n.tr_now("jn-transit-said", &args.num("wait", i64::from(wait)).num("moved", i64::from(t.moved_s))),
        None => i18n.tr_now("jn-transit-said-no-wait", &args),
    })
}

/// How street `uid`'s emergency calls, with pre-emption on, fared over the hour, said after its pre-emption changes:
/// "Emergency vehicles on Main Street (north): 2 emergency calls in the hour; longest time to green 9 s, safe entry 14 s;
/// pre-empted 1 pedestrian; delayed 3 vehicles." None while it is off or has no phase of its own.
pub fn preempt_text(v: &JView, i18n: &I18n, uid: u32) -> Option<String> {
    let preemption = &v.signal.as_ref()?.preemption;
    let street = preemption.streets.iter().find(|s| s.uid == uid)?;
    let t = street.totals?;
    let args = Args::new()
        .str("arm", say_now(i18n, Units::Metres, &street.label))
        .num("calls", i64::from(t.calls))
        .num("entry", i64::from(t.entry_s))
        .str("preempted", say_now(i18n, Units::Metres, &street.preempted))
        .str("delayed", say_now(i18n, Units::Metres, &street.delayed));
    // As the totals show it: the longest time to green only when some call was served.
    Some(match t.longest_to_green_s {
        Some(longest) => i18n.tr_now("jn-preempt-said", &args.num("longest", i64::from(longest))),
        None => i18n.tr_now("jn-preempt-said-no-call", &args),
    })
}

/// A sample junction was loaded.
#[cfg(any(test, feature = "testing"))]
pub fn sample_text(v: &JView, i18n: &I18n) -> String {
    format!("{}. {}", say_now(i18n, Units::Metres, &v.name), fit_text_now(v, i18n))
}

/// One stop of an arm, said for a screen reader: where it stands and the lane its bus is in.
fn stop_text(a: &ArmView, st: &StopView, i18n: &I18n, units: Units) -> String {
    let locale = i18n.locale_now();
    let side = i18n.tr_now(if st.side == Side::Left { "jn-side-left" } else { "jn-side-right" }, &Args::new());
    let args = Args::new().str("kind", i18n.tr_now(st.kind.name_key(), &Args::new())).str("side", side).str("at", units.length_in(st.near_mm, locale));
    // A bus piece has no entering lane: the stop is in the bus lane. A stop on no entering lane says only where it is.
    let lane = st.lane.and_then(|n| Some((n, stops::uses_said(a.lanes.get(n)?.uses)?)));
    match (lane, st.in_bus_lane) {
        (Some((n, uses)), _) => {
            i18n.tr_now("jn-sel-arm-stop", &args.num("n", n as i64 + 1).num("of", a.lanes.len() as i64).str("uses", say_now(i18n, units, &uses)))
        }
        (None, true) => i18n.tr_now("jn-sel-arm-stop-bus", &args),
        (None, false) => i18n.tr_now("jn-sel-arm-stop-bare", &args),
    }
}

/// One curbside use of an arm, said for a screen reader: what it is, which side and where it begins.
fn curb_text(u: &CurbUseView, i18n: &I18n, units: Units) -> String {
    let locale = i18n.locale_now();
    let side = i18n.tr_now(if u.side == Side::Left { "jn-side-left" } else { "jn-side-right" }, &Args::new());
    i18n.tr_now(
        "jn-sel-arm-curb",
        &Args::new().str("use", i18n.tr_now(u.use_.name_key(), &Args::new())).str("side", side).str("at", units.length_in(u.near_mm, locale)),
    )
}

/// What is selected, for a screen reader; nothing when nothing is.
pub fn selection_text(v: &JView, i18n: &I18n, units: Units) -> Option<String> {
    let s = &v.selected;
    let kind = s.kind?;
    let arm = v.arms.iter().find(|a| a.uid == s.uid);
    let label = arm.map_or_else(String::new, |a| say_now(i18n, units, &a.label));
    let locale = i18n.locale_now();
    let args = Args::new().str("arm", label);
    Some(match kind {
        "bus" => i18n.tr_now("jn-sel-bus", &Args::new()),
        "cycle" => i18n.tr_now("jn-sel-cycle", &Args::new().str("width", units.length_in(v.ring.as_ref().and_then(|r| r.cycle_mm).unwrap_or(0), locale))),
        "lane" => i18n.tr_now("jn-sel-lane", &args.num("n", s.lane as i64 + 1).num("count", arm.map_or(0, |a| a.lanes.len()) as i64)),
        "arm" => {
            let args = args.num("degrees", arm.map_or(0, |a| a.bearing).into());
            let base = match arm.filter(|a| a.beyond_zone.is_some()) {
                Some(a) => {
                    let zone = a.beyond_zone.as_ref().map_or_else(String::new, |z| say_now(i18n, units, z));
                    let args = args.str("reach", units.length_in(a.beyond_reach_mm, locale)).str("zone", zone);
                    if a.beyond_taper_mm > 0 {
                        i18n.tr_now("jn-sel-arm-approach", &args.str("length", units.length_in(a.beyond_taper_mm, locale)))
                    } else {
                        i18n.tr_now("jn-sel-arm-jog", &args)
                    }
                }
                None => i18n.tr_now("jn-sel-arm", &args),
            };
            let Some(a) = arm.filter(|a| !a.stops.is_empty() || a.curb_uses.iter().any(|u| u.poly.is_some())) else { return Some(base) };
            let stops: Vec<String> = a
                .stops
                .iter()
                .map(|st| stop_text(a, st, i18n, units))
                .chain(a.curb_uses.iter().filter(|u| u.poly.is_some()).map(|u| curb_text(u, i18n, units)))
                .collect();
            // A sentence of its own after what the arm said, whether that ended in a full stop or not.
            format!("{base}{} {}", if base.ends_with('.') { "" } else { "." }, stops.join(" "))
        }
        "corner" => {
            let corner = v.corners.iter().find(|c| c.uid == s.uid);
            let radius = corner.map_or(0, |c| c.radius_mm);
            let key = if corner.is_some_and(|c| c.protected.is_some()) { "jn-sel-corner-protected" } else { "jn-sel-corner" };
            i18n.tr_now(key, &args.str("radius", units.length_in(radius, locale)))
        }
        _ => {
            let continuous = arm.and_then(|a| a.crossing.as_ref()).is_some_and(|c| c.continuous);
            i18n.tr_now(if continuous { "jn-sel-crossing-continuous" } else { "jn-sel-crossing" }, &args)
        }
    })
}

/// What a scenario action did, or why it did nothing (`cityloom_util_design::scenarios::scenario_actions`).
pub fn scenario_text(said: &Said, i18n: &I18n, units: Units) -> String {
    say_now(i18n, units, said)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::model::*;
    use cityloom_util_text_model::i18n::Locale;

    fn arm_at(j: &Junction, bearing: i32) -> u32 {
        j.current().arms.iter().find(|a| a.bearing == bearing).unwrap().uid
    }

    fn en() -> std::rc::Rc<I18n> {
        cityloom_util_text_model::word_testing::i18n_for(Locale::En)
    }

    fn fr() -> std::rc::Rc<I18n> {
        cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa)
    }

    #[test]
    fn a_junction_that_works_says_how_many_streets_and_how_it_is_run() {
        let j = Junction::new(0);
        assert_eq!(fit_text(&j.view(), &en()), "4 streets, traffic signal. Every check passes.");
        assert_eq!(arms_text(&j.view(), &en()), "4 streets");
        assert_eq!(fit_text(&j.view(), &fr()), "4 rues, feux de circulation. Toutes les vérifications réussissent.");
    }

    #[test]
    fn a_junction_that_fails_one_check_names_it() {
        let mut j = Junction::new(0);
        let n = arm_at(&j, 0);
        j.set_island(n, false); // the avenue is then too far to cross in one go
        assert_eq!(fit_text(&j.view(), &en()), "One check needs attention: crossing distance.");
        assert_eq!(fit_text(&j.view(), &fr()), "Une vérification est à corriger\u{a0}: distance de traversée.");
    }

    #[test]
    fn a_junction_that_fails_several_counts_and_names_them() {
        let mut j = Junction::new(0);
        let n = arm_at(&j, 0);
        j.set_corner(n, 11_000);
        assert_eq!(fit_text(&j.view(), &en()), "2 checks need attention: slow turns at crossings, sidewalk survives the corner.");
        assert_eq!(fit_text(&j.view(), &fr()), "2 vérifications sont à corriger\u{a0}: virages lents aux passages pour piétons, le trottoir survit au coin.");
    }

    #[test]
    fn the_counts_said_are_singular_at_zero_and_one_in_french_and_at_one_in_english() {
        let count = |i: &I18n, key: &str, name: &'static str, n: i64| i.tr_now(key, &Args::new().num(name, n).str("checks", "x").str("arm", "A"));
        let (en, fr) = (en(), fr());
        let cases: [(&str, &'static str, [&str; 3], [&str; 3]); 5] = [
            ("jn-arms", "n", ["0 streets", "1 street", "2 streets"], ["0 rue", "1 rue", "2 rues"]),
            // The status line says "jn-fit-ok" when no check fails, so it never asks for this one with 0;
            // the 0 case only pins how each language's plural rule reads it.
            (
                "jn-fit-bad",
                "n",
                ["0 checks need attention: x.", "One check needs attention: x.", "2 checks need attention: x."],
                ["Une vérification est à corriger\u{a0}: x.", "Une vérification est à corriger\u{a0}: x.", "2 vérifications sont à corriger\u{a0}: x."],
            ),
            (
                "jn-check-signal-bad",
                "n",
                ["0 streets is too many for one signal", "1 street is too many for one signal", "2 streets is too many for one signal"],
                ["0 rue, c’est trop pour un seul jeu de feux", "1 rue, c’est trop pour un seul jeu de feux", "2 rues, c’est trop pour un seul jeu de feux"],
            ),
            (
                "jn-conflict-more",
                "n",
                ["And 0 more meetings.", "And 1 more meeting.", "And 2 more meetings."],
                ["Et 0 autre rencontre.", "Et 1 autre rencontre.", "Et 2 autres rencontres."],
            ),
            ("jn-sel-arm", "degrees", ["A, 0 degrees", "A, 1 degree", "A, 2 degrees"], ["A, 0 degré", "A, 1 degré", "A, 2 degrés"]),
        ];
        for (key, name, english, french) in cases {
            for n in 0..3 {
                assert_eq!(count(&en, key, name, n as i64), english[n], "{key} {n} in English");
                assert_eq!(count(&fr, key, name, n as i64), french[n], "{key} {n} in French");
            }
        }
        assert_eq!(count(&en, "jn-arms", "n", 3), "3 streets");
        assert_eq!(count(&fr, "jn-arms", "n", 3), "3 rues");
    }

    #[test]
    fn an_edit_is_announced_by_its_label_and_where_the_junction_stands() {
        let mut j = Junction::new(0);
        assert_eq!(edit_text(&j.view(), &en(), Units::Metres), None);
        let n = arm_at(&j, 0);
        j.set_corner(n, 7_000);
        assert_eq!(
            edit_text(&j.view(), &en(), Units::Metres).unwrap(),
            "Corner after Sample Avenue 2 (north): 7.0 m radius. 4 streets, traffic signal. Every check passes."
        );
        assert_eq!(
            edit_text(&j.view(), &fr(), Units::Metres).unwrap(),
            "Coin après Sample Avenue 2 (nord)\u{a0}: rayon de 7,0\u{a0}m. 4 rues, feux de circulation. Toutes les vérifications réussissent."
        );
    }

    #[test]
    fn a_sample_is_announced_by_its_name() {
        assert_eq!(sample_text(&Junction::new(1).view(), &en()), "Street and lane. 3 streets, side streets stop. Every check passes.");
    }

    #[test]
    fn nothing_selected_says_nothing() {
        assert_eq!(selection_text(&Junction::new(0).view(), &en(), Units::Metres), None);
    }

    #[test]
    fn each_kind_of_selection_says_what_it_is() {
        let mut j = Junction::new(0);
        let n = arm_at(&j, 0);
        let say = |j: &Junction, u: Units| selection_text(&j.view(), &en(), u).unwrap();
        j.select(Target::Arm(n));
        assert_eq!(say(&j, Units::Metres), "Sample Avenue 2 (north), 0 degrees");
        j.select(Target::Corner(n));
        assert_eq!(say(&j, Units::Metres), "Corner after Sample Avenue 2 (north), 6.0 m radius");
        assert_eq!(say(&j, Units::Feet), "Corner after Sample Avenue 2 (north), 19.7 ft radius");
        assert_eq!(selection_text(&j.view(), &fr(), Units::Metres).unwrap(), "Coin après Sample Avenue 2 (nord), rayon de 6,0\u{a0}m");
        j.select(Target::Crossing(n));
        assert_eq!(say(&j, Units::Metres), "Crossing on Sample Avenue 2 (north)");
        j.select(Target::Lane(n, 1));
        assert_eq!(say(&j, Units::Metres), "Lane 2 of 2, Sample Avenue 2 (north)");
    }

    #[test]
    fn a_continuous_crossing_is_selected_as_a_continuous_sidewalk_in_both_languages() {
        let mut j = Junction::new(0);
        let n = arm_at(&j, 0);
        assert!(j.set_continuous(n, true));
        j.select(Target::Crossing(n));
        assert_eq!(selection_text(&j.view(), &en(), Units::Metres).unwrap(), "Continuous sidewalk across Sample Avenue 2 (north)");
        assert_eq!(selection_text(&j.view(), &fr(), Units::Metres).unwrap(), "Trottoir continu à travers Sample Avenue 2 (nord)");
        assert!(j.set_continuous(n, false));
        assert_eq!(selection_text(&j.view(), &en(), Units::Metres).unwrap(), "Crossing on Sample Avenue 2 (north)");
    }

    #[test]
    fn a_protected_corner_is_selected_as_a_protected_corner_in_both_languages() {
        let mut j =
            crate::junction::model::junction_of(&[("sidewalk", 2000), ("bike", 1500), ("travel", 3200), ("travel", 3200), ("bike", 1500), ("sidewalk", 2000)]);
        let n = j.current().arms[0].uid;
        assert!(j.set_protected(n, true));
        j.select(Target::Corner(n));
        let english = selection_text(&j.view(), &en(), Units::Metres).unwrap();
        assert!(english.starts_with("Protected corner after"), "{english}");
        assert!(selection_text(&j.view(), &fr(), Units::Metres).unwrap().starts_with("Coin protégé après"));
        assert!(j.set_protected(n, false));
        assert!(selection_text(&j.view(), &en(), Units::Metres).unwrap().starts_with("Corner after"));
    }

    #[test]
    fn the_bus_lane_and_cycle_track_say_what_they_are() {
        let mut j = Junction::new(0);
        j.set_control(ROUNDABOUT);
        let (n, s) = (arm_at(&j, 0), arm_at(&j, 180));
        j.set_bus(Some((n, s)));
        j.set_cycle(Some(2_000));
        j.select(Target::Bus);
        assert_eq!(selection_text(&j.view(), &en(), Units::Metres).unwrap(), "Bus lane across the middle");
        j.select(Target::Cycle);
        assert_eq!(selection_text(&j.view(), &en(), Units::Metres).unwrap(), "Cycle track, 2.0 m wide");
        assert_eq!(selection_text(&j.view(), &fr(), Units::Metres).unwrap(), "Piste cyclable, 2,0\u{a0}m de large");
    }

    #[test]
    fn an_arm_with_a_beyond_says_where_its_end_zone_ends_in_both_languages() {
        let (j, uid) = crate::junction::model::junction_with_a_pocket(|_| {});
        let mut j = j;
        j.select(Target::Arm(uid));
        assert_eq!(
            selection_text(&j.view(), &en(), Units::Metres).unwrap(),
            "Sample Avenue 2 (north), 0 degrees. Its end zone reaches 20.0 m from the centre, then a transition of 10.0 m into Zone 2."
        );
        assert_eq!(
            selection_text(&j.view(), &fr(), Units::Metres).unwrap(),
            "Sample Avenue 2 (nord), 0 degré. Sa zone d’extrémité va jusqu’à 20,0\u{a0}m du centre, puis une transition de 10,0\u{a0}m. Zone suivante\u{a0}: zone 2."
        );
        // with no taper the zone across simply follows
        let (mut j, uid) = crate::junction::model::junction_with_a_beyond(|_| {}, |b| b.taper = None);
        j.select(Target::Arm(uid));
        assert_eq!(
            selection_text(&j.view(), &en(), Units::Metres).unwrap(),
            "Sample Avenue 2 (north), 0 degrees. Its end zone reaches 20.0 m from the centre, then Zone 2."
        );
    }

    #[test]
    fn an_arm_without_one_says_what_it_said_before() {
        let mut j = Junction::new(0);
        let n = arm_at(&j, 0);
        j.select(Target::Arm(n));
        assert_eq!(selection_text(&j.view(), &en(), Units::Metres).unwrap(), "Sample Avenue 2 (north), 0 degrees");
    }

    #[test]
    fn an_arm_with_a_stop_says_its_lane_in_both_languages() {
        let (mut j, uid) = crate::junction::model::junction_with_stops(|_| {}, |lane, walk| vec![crate::junction::model::end_stop(25_000, 33_000, lane, walk)]);
        j.select(Target::Arm(uid));
        assert_eq!(
            selection_text(&j.view(), &en(), Units::Metres).unwrap(),
            "Sample Avenue 2 (north), 0 degrees. Curb stop on the left as seen from the centre, 25.0 m from the centre, in lane 2 of 2, which goes straight on or right."
        );
        assert_eq!(
            selection_text(&j.view(), &fr(), Units::Metres).unwrap(),
            "Sample Avenue 2 (nord), 0 degré. Arrêt au trottoir à gauche vu du centre, à 25,0\u{a0}m du centre, dans la voie 2 sur 2, qui permet d’aller tout droit ou de tourner à droite."
        );
    }

    #[test]
    fn an_arm_without_a_stop_says_nothing_of_one() {
        let (mut j, uid) = crate::junction::model::junction_with_stops(|_| {}, |_, _| Vec::new());
        j.select(Target::Arm(uid));
        assert_eq!(selection_text(&j.view(), &en(), Units::Metres).unwrap(), "Sample Avenue 2 (north), 0 degrees");
    }

    #[test]
    fn a_stop_in_the_bus_lane_says_so_in_both_languages() {
        // two entering lanes beside the bus piece, the stop standing in the bus piece
        let pieces = [
            ("sidewalk", 3_000, None),
            ("travel", 3_500, Some(0)),
            ("travel", 3_500, Some(1)),
            ("travel", 3_500, Some(1)),
            ("bus", 3_500, Some(1)),
            ("sidewalk", 3_000, None),
        ];
        let (mut j, uid) = crate::junction::model::stopped(0, &pieces, |p| {
            let mut s = crate::junction::model::at_lane(p, 0, 25_000, true);
            s.lane = p.pieces.iter().position(|x| cityloom_util_text_model::catalogue::KINDS[x.kind].id == "bus");
            s
        });
        let v = j.view();
        let s = &v.arms.iter().find(|a| a.uid == uid).unwrap().stops[0];
        assert!(s.lane.is_none() && s.in_bus_lane);
        j.select(Target::Arm(uid));
        assert_eq!(
            selection_text(&j.view(), &en(), Units::Metres).unwrap(),
            "Unnamed local street (north), 0 degrees. Curb stop on the left as seen from the centre, 25.0 m from the centre, in the bus lane."
        );
        assert_eq!(
            selection_text(&j.view(), &fr(), Units::Metres).unwrap(),
            "Rue locale sans nom (nord), 0 degré. Arrêt au trottoir à gauche vu du centre, à 25,0\u{a0}m du centre, dans la voie réservée aux autobus."
        );
    }

    #[test]
    fn a_stop_on_no_entering_lane_says_only_where_it_stands_in_both_languages() {
        use crate::junction::model::{end_stop, junction_with_stops};
        let (mut j, uid) = junction_with_stops(|_| {}, |lane, walk| vec![crate::street::model::EndStop { lane: None, ..end_stop(25_000, 33_000, lane, walk) }]);
        let v = j.view();
        let s = &v.arms.iter().find(|a| a.uid == uid).unwrap().stops[0];
        assert!(s.lane.is_none() && !s.in_bus_lane);
        j.select(Target::Arm(uid));
        assert_eq!(
            selection_text(&j.view(), &en(), Units::Metres).unwrap(),
            "Sample Avenue 2 (north), 0 degrees. Curb stop on the left as seen from the centre, 25.0 m from the centre."
        );
        assert_eq!(
            selection_text(&j.view(), &fr(), Units::Metres).unwrap(),
            "Sample Avenue 2 (nord), 0 degré. Arrêt au trottoir à gauche vu du centre, à 25,0\u{a0}m du centre."
        );
    }
}
