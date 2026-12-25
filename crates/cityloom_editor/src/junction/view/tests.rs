//! The components drawn to HTML on the host, and read as the page would show
//! them. The markup is checked by what it says and which classes and
//! attributes it carries, not by its exact text.

use std::rc::Rc;

use leptos::prelude::*;

use crate::junction::model::signal::Pattern;
use crate::junction::model::*;
use crate::junction::view::{drawing, inspector, notes, notes_tray, page, turns};
use crate::junction::vm::JunctionVm;
use crate::shared::testing::{button_tag, count, html};
use crate::shared::units::Units;
use crate::street::model::StreetExt;

fn shared(sample: usize) -> Rc<JunctionVm> {
    JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), Junction::new(sample), None)
}

fn arm(shared: &JunctionVm, bearing: i32) -> u32 {
    shared.read(|j| j.current().arms.iter().find(|a| a.bearing == bearing).unwrap().uid)
}

// ---- the messages ----------------------------------------------------------------

#[test]
fn the_junction_ftl_files_have_the_same_messages_and_variables() {
    use crate::shared::i18n::tests::parity_problems;
    assert_eq!(parity_problems(crate::junction::RESOURCES.en, crate::junction::RESOURCES.fr), Vec::<String>::new());
}

#[test]
fn the_checks_and_the_history_of_a_junction_speak_french_with_no_english_left() {
    use crate::shared::i18n::Locale;
    use crate::shared::said::say_now;
    let fr = crate::shared::testing::i18n_for(Locale::FrCa);
    let say = |s: &crate::shared::said::Said| say_now(&fr, Units::Metres, s);
    // A junction that fails every check it can, with a history of each kind of edit.
    let mut j = Junction::new(3); // five ways: too many streets for a signal
    let (n, e) = (j.current().arms[0].uid, j.current().arms[1].uid);
    assert!(j.set_control(SIGNAL));
    let _ = j.set_corner(n, 9_000);
    assert!(j.set_approach(n, GATE_SIGNAL));
    assert!(j.set_stop(e, STOP_PLATFORM));
    assert!(j.set_filter(e, true));
    assert!(j.set_rule(e, RULE_RIRO));
    let lane_to = j.arm(n).unwrap().lanes[0].to[0];
    let _ = j.set_lane_dest(n, 0, lane_to, false);
    let v = j.view();
    assert!(v.checks.iter().filter(|c| !c.ok).count() >= 3, "{:?}", v.checks.iter().map(|c| (c.id, c.ok)).collect::<Vec<_>>());
    let mut text: Vec<String> = v.checks.iter().flat_map(|c| [say(&c.label), say(&c.detail)]).collect();
    text.extend(v.revisions.iter().map(|r| say(&r.label)));
    text.extend(v.arms.iter().flat_map(|a| a.transit.problems.iter().map(say)));
    text.extend(v.movements.iter().filter_map(|m| m.blocked.as_ref().map(say)));
    let all = text.join("\n");
    for english in [
        "Lanes",
        "Crossing",
        "crossing",
        "Sidewalk",
        "Signal has",
        "one signal",
        "Transit",
        " to ",
        "Corner",
        "Control",
        "north",
        "south",
        "east",
        "west",
        "needs",
        "streets",
        "turn",
        "lane",
        "Left",
        "Right-in",
        "dead end",
        "modal filter lets",
    ] {
        assert!(!all.contains(english), "{english:?} in:\n{all}");
    }
    assert!(all.contains("Signalisation\u{a0}: feux de circulation"), "{all}");
    assert_eq!(fr.missing(), Vec::<String>::new());
}

#[test]
fn the_turn_table_speaks_french() {
    use crate::shared::i18n::Locale;
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(Locale::FrCa), Junction::new(0), None);
    let e = arm(&s, 90);
    s.edit(|j| j.set_rule(e, RULE_DEAD_END));
    let h = html(|| view! { <turns::Turns vm=s.clone()/> }.into_any());
    assert!(h.contains("Sample Avenue 2 (nord) vers Sample Street 1 (est)\u{a0}: virage à gauche"), "{h}");
    assert!(h.contains("Virages permis.") && h.contains(">O<") && h.contains("impossible. Un cul-de-sac"), "{h}");
    for english in ["Turns allowed", "From", " to ", " turn", "allowed", "north", ">W<"] {
        assert!(!h.contains(english), "{english:?} in {h}");
    }
}

// ---- turns ---------------------------------------------------------------------

#[test]
fn the_turn_table_has_a_button_for_every_turn_and_none_for_a_street_to_itself() {
    let s = shared(0);
    let h = html(|| view! { <turns::Turns vm=s.clone()/> }.into_any());
    assert_eq!(count(&h, "<button"), 12);
    assert_eq!(count(&h, "aria-pressed=\"true\""), 12);
    assert_eq!(count(&h, "class=\"self\""), 4);
    assert!(h.contains("Sample Avenue 2 (north) to Sample Street 1 (east): left turn, allowed"));
}

#[test]
fn a_banned_turn_reads_as_not_allowed() {
    let s = shared(0);
    let (n, e) = (arm(&s, 0), arm(&s, 90));
    s.edit(|j| j.set_turn(n, e, false));
    let h = html(|| view! { <turns::Turns vm=s.clone()/> }.into_any());
    assert!(h.contains("left turn, not allowed"));
    assert_eq!(count(&h, "aria-pressed=\"true\""), 11);
}

#[test]
fn a_turn_a_measure_blocks_is_locked_with_its_reason() {
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.set_rule(e, RULE_DEAD_END));
    let h = html(|| view! { <turns::Turns vm=s.clone()/> }.into_any());
    assert!(count(&h, "turn locked") > 0);
    assert!(h.contains("not possible."));
}

// ---- notes ---------------------------------------------------------------------

#[test]
fn getting_across_lists_each_street_with_its_crossing_and_lanes() {
    let s = shared(0);
    let h = html(|| view! { <notes::Across vm=s.clone()/> }.into_any());
    assert_eq!(count(&h, "<tr><th scope=\"row\">"), 4);
    assert!(h.contains("2 × 9.0"));
    assert!(h.contains(">11.4<"));
}

#[test]
fn getting_across_follows_the_units() {
    let s = shared(0);
    s.set_units(Units::Feet);
    let h = html(|| view! { <notes::Across vm=s.clone()/> }.into_any());
    assert!(h.contains("2 × 29.5"));
    assert!(h.contains(">37.4<"));
}

#[test]
fn a_street_without_a_crossing_says_none_and_a_too_long_one_is_flagged() {
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.set_crossing(e, false));
    let h = html(|| view! { <notes::Across vm=s.clone()/> }.into_any());
    assert!(h.contains("class=\"zero\">none"));
}

#[test]
fn conflicts_are_counted_and_the_note_follows_the_control() {
    let s = shared(0);
    let h = html(|| view! { <notes::Conflicts vm=s.clone()/> }.into_any());
    assert!(h.contains("<td>16</td>") && h.contains("<td>32</td>"));
    let note = html(|| view! { <notes::ConflictNote vm=s.clone()/> }.into_any());
    assert!(note.contains("A signal takes turns"));
}

#[test]
fn the_transit_measures_of_a_junction_cite_the_atlas_toolbox_for_their_names_and_say_the_rest_is_a_placeholder() {
    let s = shared(0);
    let h = html(|| view! { <notes::AtlasSource vm=s.clone()/> }.into_any());
    assert!(h.contains("Source: named, figures not checked") && h.contains("Marron Institute"), "{h}");
    assert!(h.contains("What each one does here is CityLoom's own placeholder"), "{h}");
    assert!(h.contains("href=\"https://tpa.transitcosts.com/atlas/toolbox\"") && h.contains("target=\"_blank\""), "{h}");
}

#[test]
fn the_checks_each_say_whether_they_pass() {
    let s = shared(0);
    let h = html(|| view! { <notes::Checks vm=s.clone()/> }.into_any());
    assert_eq!(count(&h, "class=\"ok\""), 15, "the ten of any junction, and a signal's time to cross, phases, cycle and meeting movements");
    assert!(h.contains("Time to cross") && h.contains("Signal cycle") && h.contains("Movements that meet"));
    assert!(h.contains(": passes"));
    assert!(h.contains("Longest crossing in one go: 11.4 m"));
}

#[test]
fn a_failing_check_is_marked_and_says_so_to_a_screen_reader() {
    let s = shared(0);
    let n = arm(&s, 0);
    s.edit(|j| j.set_corner(n, 12_000));
    let h = html(|| view! { <notes::Checks vm=s.clone()/> }.into_any());
    assert!(count(&h, "<li class=\"bad\">") >= 1);
    assert!(h.contains(": fails"));
}

#[test]
fn the_changes_are_a_card_each_newest_first_over_the_junction_today() {
    let s = shared(0);
    let h = html(|| view! { <notes::Revisions vm=s.clone()/> }.into_any());
    assert_eq!(h.matches("<li ").count(), 1, "{h}");
    assert!(h.contains("Junction today") && h.contains("rev-card base now") && h.contains(r#"aria-current="step""#), "{h}");
    let n = arm(&s, 0);
    s.edit(|j| j.set_corner(n, 7_000));
    s.edit(|j| j.set_corner(n, 8_000));
    let h = html(|| view! { <notes::Revisions vm=s.clone()/> }.into_any());
    assert_eq!(h.matches("<li ").count(), 3, "{h}");
    let (two, one, today) = (h.find(">Step 2<").expect("step 2"), h.find(">Step 1<").expect("step 1"), h.find("Junction today").unwrap());
    assert!(two < one && one < today, "newest first: {h}");
    assert!(h.contains("7.0 m radius") && h.contains("8.0 m radius"), "{h}");
    assert_eq!(h.matches(r#"aria-current="step""#).count(), 1, "{h}");
    assert!(h[..one].contains("rev-card now") && !h.contains("base now"), "the newest is the junction now: {h}");
}

// ---- inspector -----------------------------------------------------------------

fn panel(s: &Rc<JunctionVm>) -> String {
    html(|| view! { <inspector::Inspector vm=s.clone()/> }.into_any())
}

/// `h` from the fold with id `id` (`jn-fold-calls`…) to the end of the panel: its summary, which names it, then its section.
fn fold_of<'a>(h: &'a str, id: &str) -> &'a str {
    &h[h.find(&format!(r#"id="{id}""#)).unwrap_or_else(|| panic!("{id}: {h}"))..]
}

// ---- the label column, as the street's (CLM-51) -------------------------------------------------------------------------

/// The opening tag of the section whose heading has this id.
fn section_tag<'a>(h: &'a str, heading: &str) -> &'a str {
    let at = h.find(&format!("id=\"{heading}\"")).unwrap_or_else(|| panic!("no {heading} in {h}"));
    let start = h[..at].rfind("<section").unwrap_or_else(|| panic!("{heading} is in no section"));
    &h[start..start + h[start..].find('>').unwrap()]
}

/// A roundabout with a bus lane across it and a cycle track round it, so each has its level.
fn with_bus_and_cycle() -> Rc<JunctionVm> {
    let s = shared(0);
    let (n, so) = (arm(&s, 0), arm(&s, 180));
    s.edit(|j| j.set_control(ROUNDABOUT));
    s.edit(|j| j.set_bus(Some((n, so))));
    s.edit(|j| j.set_cycle_track(true));
    s
}

#[test]
fn each_level_of_the_details_is_in_the_street_s_label_column_and_the_signal_plan_is_not() {
    let s = shared(0);
    let n = arm(&s, 0);
    let levels = [Target::None, Target::Arm(n), Target::Crossing(n), Target::Lane(n, 0), Target::Corner(n)];
    for level in levels {
        s.select(level);
        let h = panel(&s);
        assert_eq!(count(&h, "class=\"insp-columns\""), 1, "{level:?}: {h}");
        let column = h.find("class=\"insp-columns\"").unwrap();
        assert!(h.find("class=\"panel-path\"").unwrap() < column, "{level:?}: the path is above the column");
        assert!(column < h.find("class=\"insp-head\"").unwrap(), "{level:?}: the name is in the column");
    }
    let r = with_bus_and_cycle();
    for level in [Target::Bus, Target::Cycle] {
        r.select(level);
        assert_eq!(count(&panel(&r), "class=\"insp-columns\""), 1, "{level:?}");
    }
    s.edit(|j| j.set_control(SIGNAL));
    s.show_plan();
    let h = panel(&s);
    assert!(h.contains("id=\"signal-calls\"") && !h.contains("insp-columns"), "the signal plan keeps its layout: {h}");
}

#[test]
fn a_level_s_lists_span_both_columns_and_its_settings_do_not() {
    let s = shared(0);
    let n = arm(&s, 0);
    s.edit(|j| j.set_control(SIGNAL));
    let wide = |h: &str, id: &str| section_tag(h, id).contains("class=\"insp-sec insp-span\"");
    let narrow = |h: &str, id: &str| section_tag(h, id).contains("class=\"insp-sec\"");
    s.select(Target::None);
    let h = panel(&s);
    assert!(wide(&h, "i-h-streets") && wide(&h, "i-h-control") && narrow(&h, "i-h-raised"), "{h}");
    s.select(Target::Arm(n));
    let h = panel(&s);
    for id in ["i-h-lanes", "i-h-signal"] {
        assert!(wide(&h, id), "{id}: {h}");
    }
    let transit = fold_of(&h, "jn-fold-transit");
    let section = &transit[transit.find("<section").unwrap()..];
    assert!(section.starts_with("<section class=\"insp-sec insp-span\">"), "{h}");
    assert!(narrow(&h, "i-h-bearing") && narrow(&h, "i-h-green") && narrow(&h, "i-h-cross"), "{h}");
    s.select(Target::Lane(n, 0));
    assert!(wide(&panel(&s), "i-h-serves"));
}

/// What a level offers under its name, before its first section (and what is said of it there).
fn actions_of(h: &str) -> &str {
    let name = h.find("class=\"insp-head\"").expect("a name");
    let at = h.find("class=\"insp-actions\"").unwrap_or_else(|| panic!("no actions in {h}"));
    let first = h.find("<section").unwrap_or(h.len());
    assert!(name < at && at < first, "the actions are under the name and before every section: {h}");
    &h[at..first]
}

#[test]
fn a_level_s_actions_sit_under_its_name_before_its_first_section() {
    let s = shared(0);
    let n = arm(&s, 0);
    let r = with_bus_and_cycle();
    for (vm, level, action) in [
        (&s, Target::Arm(n), "Remove this street"),
        (&s, Target::Crossing(n), "Remove the crossing"),
        (&s, Target::Lane(n, 0), "Select the whole street"),
        (&r, Target::Bus, "Remove the bus lane"),
        (&r, Target::Cycle, "Remove the cycle track"),
    ] {
        vm.select(level);
        let h = panel(vm);
        assert!(actions_of(&h).contains(action), "{level:?}: {h}");
        assert_eq!(count(&h, action), 1, "{level:?}: offered once: {h}");
    }
    // A crossing's level keeps how far it is to cross; once the crossing is off, the junction's level is shown.
    s.select(Target::Crossing(n));
    assert!(panel(&s).contains("id=\"i-h-cross\""));
    s.edit(|j| j.set_crossing(n, false));
    // A street's level marks one in the crossing's own row.
    s.select(Target::Arm(n));
    let h = panel(&s);
    assert!(!actions_of(&h).contains("Mark a crossing"), "{h}");
    assert!(h.contains("Mark a crossing") && h.contains("id=\"i-h-cross\""), "{h}");
    // A street that cannot be removed says why, beside its action.
    let few = shared(1);
    let e = few.read(|j| j.current().arms[0].uid);
    few.select(Target::Arm(e));
    let h = panel(&few);
    let offered = actions_of(&h);
    let button = &offered[offered.find("<button").unwrap()..];
    assert!(button[..button.find('>').unwrap()].contains("disabled"), "{h}");
    assert!(offered.contains("A junction needs at least 3 streets."), "{h}");
}

#[test]
fn a_bus_s_choice_spans_both_columns_as_the_control_s_does() {
    let s = with_bus_and_cycle();
    s.select(Target::None);
    assert!(section_tag(&panel(&s), "i-h-bus").contains("insp-span"));
}

#[test]
fn read_only_a_level_s_actions_are_offered_disabled_but_the_way_back_to_the_street_is_not() {
    let locked = r#"<fieldset disabled class="read-only-controls"><div class="insp-actions">"#;
    let s = read_only_junction(0);
    let n = arm(&s, 0);
    for level in [Target::Arm(n), Target::Crossing(n)] {
        s.select(level);
        let h = panel(&s);
        assert!(h.contains(locked), "{level:?}: {h}");
    }
    s.select(Target::Lane(n, 0));
    let h = panel(&s);
    assert!(h.contains("class=\"insp-actions\"") && !h.contains(locked), "a lane's way back is no edit: {h}");
    let mut j = Junction::new(0);
    let (n, so) = (j.current().arms[0].uid, j.current().arms[2].uid);
    assert!(j.set_control(ROUNDABOUT) && j.set_bus(Some((n, so))) && j.set_cycle_track(true));
    let r = read_only_of(j);
    for level in [Target::Bus, Target::Cycle] {
        r.select(level);
        assert!(panel(&r).contains(locked), "{level:?}");
    }
}

// ---- what the plan's grips edited is edited from the inspector and the keys (#140) --------------------------------------
//
// The plan had three grips: the end of a street (which turned it), a corner's (its curb radius) and a crossing's (how far
// it is set back). The 2.5D has none, and the plan is gone, so each of these is a typed field with a stepper in the
// inspector, and a key.

/// The number field of the inspector with this heading id: its input, labelled by it, and the two stepper buttons
/// whose names start with `down` and `up`.
fn has_field(h: &str, id: &str, down: &str, up: &str) -> bool {
    let labelled = h.contains(&format!("id=\"{id}\"")) && h.contains(&format!("aria-labelledby=\"{id}\""));
    labelled && h.contains(&format!("aria-label=\"{down}")) && h.contains(&format!("aria-label=\"{up}"))
}

#[test]
fn each_thing_the_old_grips_edited_has_a_field_with_steppers_in_the_inspector() {
    let s = shared(0);
    let n = arm(&s, 0);
    s.edit(|j| j.select(Target::Arm(n)));
    assert!(has_field(&panel(&s), "i-h-bearing", "Turn anticlockwise by", "Turn clockwise by"), "the street's direction");
    s.edit(|j| j.select(Target::Corner(n)));
    assert!(has_field(&panel(&s), "i-h-corner", "Tighter by", "Wider by"), "the corner's curb radius");
    s.edit(|j| j.select(Target::Crossing(n)));
    assert!(has_field(&panel(&s), "i-h-setback", "Closer by", "Farther by"), "how far the crossing is set back");
    // The crossing's own panel is only the crossing: the same field, and its width beside it.
    assert!(has_field(&panel(&s), "i-h-cwidth", "Narrower by", "Wider by"));
}

#[test]
fn the_keys_step_what_the_old_grips_dragged_and_the_inspector_follows() {
    use crate::junction::vm::keys::{Action, Step, on_drawing};
    assert_eq!(on_drawing("ArrowRight", true, Some("arm")), Some((Action::Step(Step::Bearing, 1), true)));
    assert_eq!(on_drawing("+", false, Some("corner")), Some((Action::Step(Step::Corner, 1), true)));
    assert_eq!(on_drawing("-", false, Some("crossing")), Some((Action::Step(Step::Setback, -1), true)));
    // The steps are the field's own steppers: one press changes the number the field shows.
    let s = shared(0);
    let n = arm(&s, 0);
    for (target, field, step) in
        [(Target::Arm(n), "i-h-bearing", Step::Bearing), (Target::Corner(n), "i-h-corner", Step::Corner), (Target::Crossing(n), "i-h-setback", Step::Setback)]
    {
        s.edit(|j| j.select(target));
        let shown = |s: &Rc<JunctionVm>| {
            let h = panel(s);
            let at = h.find(&format!("id=\"{field}\"")).unwrap();
            h[at..].split("value=\"").nth(1).unwrap().split('"').next().unwrap().to_string()
        };
        let before = shown(&s);
        s.edit(|j| match step {
            Step::Bearing => j.step_bearing(n, 1),
            Step::Corner => j.step_corner(n, 1),
            Step::Setback => j.step_setback(n, 1),
            Step::Cycle => j.step_cycle(1),
        });
        assert_ne!(shown(&s), before, "{field}");
    }
}

#[test]
fn a_selected_street_offers_a_control_for_each_junction_measure_of_the_atlas() {
    use crate::shared::i18n::{Args, Locale};
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    let h = panel(&s);
    let en = crate::shared::testing::i18n_for(Locale::En);
    let coded: Vec<(&str, &str)> = APPROACHES
        .iter()
        .chain(&STOPS)
        .chain(&RULES)
        .map(|i| (i.code, i.key))
        .chain([(FILTER_CODE, "jn-insp-filter")])
        .filter(|(c, _)| !c.is_empty())
        .collect();
    assert_eq!(coded.len(), 12);
    for (code, key) in coded {
        let want = format!("{code} {}", en.tr_now(key, &Args::new()));
        assert!(h.contains(&want), "the inspector has no control named {want:?}");
    }
}

// ---- the panel one level at a time, under a path ------------------------------------------

/// The path above the panel: each step's text, and whether it is the current one.
fn path_steps(h: &str) -> Vec<(String, bool)> {
    let nav = &h[h.find("<nav").expect("a path")..];
    let nav = &nav[..nav.find("</nav>").unwrap()];
    nav.split("<li")
        .skip(1)
        .map(|li| {
            let current = li.contains("aria-current=\"location\"");
            let text: String = {
                let mut out = String::new();
                let mut inside = false;
                for ch in li.chars() {
                    match ch {
                        '<' => inside = true,
                        '>' => inside = false,
                        c if !inside => out.push(c),
                        _ => {}
                    }
                }
                out.trim().to_string()
            };
            (text, current)
        })
        .collect()
}

#[test]
fn the_panel_is_under_a_path_from_the_junction_to_what_is_chosen() {
    let s = shared(0);
    let h = panel(&s);
    assert!(h.contains(r#"<nav aria-label="What the details are of""#), "{h}");
    assert_eq!(path_steps(&h), vec![("Junction".to_string(), true)]);
    let n = arm(&s, 0);
    s.edit(|j| j.select(Target::Arm(n)));
    let h = panel(&s);
    let steps = path_steps(&h);
    assert_eq!(steps.len(), 2, "{steps:?}");
    assert!(!steps[0].1 && steps[1].1, "{steps:?}");
    assert!(h.contains(r#"id="jn-path-up-0""#), "the junction's step is a button: {h}");
    s.edit(|j| j.select(Target::Crossing(n)));
    let steps = path_steps(&panel(&s));
    assert_eq!(steps.len(), 3, "{steps:?}");
    assert_eq!(steps[2], ("Crossing".to_string(), true));
    s.edit(|j| j.select(Target::Corner(n)));
    let steps = path_steps(&panel(&s));
    assert_eq!(steps, vec![("Junction".to_string(), false), ("Corner".to_string(), true)]);
}

#[test]
fn the_junction_s_control_is_the_junction_level_s_and_a_street_leads_to_its_crossing() {
    let s = shared(0);
    let n = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(n)));
    let h = panel(&s);
    assert!(!h.contains("Junction control"), "the control is one step up the path: {h}");
    assert!(!h.contains(r#"id="i-h-setback""#), "the crossing's settings are its own level: {h}");
    assert!(h.contains(r#"id="i-cross-go""#) && h.contains("11.4 m to cross"), "{h}");
    s.edit(|j| j.select(Target::Crossing(n)));
    let h = panel(&s);
    assert!(h.contains(r#"id="i-h-setback""#) && !h.contains("Junction control"), "{h}");
}

#[test]
fn the_junction_level_opens_on_a_summary_and_lists_its_streets_to_go_to() {
    let s = shared(0);
    let h = panel(&s);
    let streets = s.view_now().arms.len();
    assert!(h.contains(&format!(" streets · ")) && h.contains("<h2 class=\"insp-name\">"), "{h}");
    assert_eq!(h.matches("id=\"jn-go-").count() - h.matches("id=\"jn-go-plan\"").count(), streets, "{h}");
    for a in s.view_now().arms.iter() {
        assert!(h.contains(&format!("id=\"jn-go-{}\"", a.uid)), "{h}");
    }
}

#[test]
fn a_street_folds_its_transit_priority_and_position_and_says_on_each_what_is_set() {
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    let h = panel(&s).replace('\u{a0}', " ");
    let folds: Vec<&str> = h.split("<details").skip(1).map(|d| &d[..d.find('>').unwrap()]).filter(|d| d.contains("jn-fold")).collect();
    assert_eq!(folds.len(), 2, "two folds: {h}");
    assert!(folds.iter().all(|d| !d.contains(" open")), "closed at first: {folds:?}");
    let fold = |h: &str, id: &str| {
        let at = h.find(&format!("id=\"{id}\"")).unwrap_or_else(|| panic!("{id}: {h}"));
        let summary = &h[at..];
        summary[summary.find("<summary class=\"fold__summary\">").unwrap()..summary.find("</summary>").unwrap()].to_string()
    };
    let transit = fold(&h, "jn-fold-transit");
    assert!(transit.contains("Transit priority") && transit.contains("None set"), "{transit}");
    let position = fold(&h, "jn-fold-position");
    assert!(position.contains("Position") && position.contains("90°, not shifted"), "{position}");
    // inside the folds: what was there before, unchanged
    assert!(h.contains("Bus lane along the way in") && h.contains(r#"id="i-h-bearing""#), "{h}");
    s.edit(|j| j.set_bus_lane(e, true));
    s.edit(|j| j.set_approach(e, Q_CURB));
    s.edit(|j| j.step_offset(e, 1));
    let h = panel(&s).replace('\u{a0}', " ");
    assert!(fold(&h, "jn-fold-transit").contains("Bus lane, G2"), "{h}");
    assert!(fold(&h, "jn-fold-position").contains("90°, shifted 0.1 m"), "{h}");
}

#[test]
fn a_signal_fold_s_line_follows_a_switch_of_language() {
    use crate::junction::view::signal_folds::{SignalFold, set_line, warnings_line};
    use crate::junction::vm::watch::Watch;
    use crate::shared::i18n::Locale;
    let owner = Owner::new();
    owner.set();
    let s = shared(0);
    let w = Watch::new(s.clone());
    // as the page keeps them: watched, and worked out again only when what they read changes
    let set = Memo::new(move |_| set_line(SignalFold::Calls, &w.view(), &w.i18n()));
    let warn = Memo::new(move |_| warnings_line(2, &w.i18n()));
    assert_eq!((set.get(), warn.get()), ("None on call".to_string(), "· 2 warnings".to_string()));
    s.i18n().set(Locale::FrCa);
    assert_eq!((set.get(), warn.get()), ("Aucun passage sur appel".to_string(), "· 2 avertissements".to_string()));
}

#[test]
fn the_signal_plan_folds_each_option_and_says_what_is_set_and_its_warnings() {
    use crate::junction::view::signal_folds::{SignalFold, set_line, shown};
    let s = shared(0);
    s.show_plan();
    let h = panel(&s).replace('\u{a0}', " ");
    let at = |h: &str, id: &str| h.find(&format!("id=\"{id}\"")).unwrap_or_else(|| panic!("{id}: {h}"));
    let summary = |h: &str, id: &str| {
        let rest = &h[at(h, id)..];
        rest[rest.find("<summary class=\"fold__summary\">").unwrap()..rest.find("</summary>").unwrap()].to_string()
    };
    let v = s.view_now();
    // a fold where its option has something to list, as its section is drawn (sample 0 has no bike lane: no bicycles)
    let on: Vec<SignalFold> = SignalFold::ALL.into_iter().filter(|f| shown(*f, &v)).collect();
    assert!(!on.contains(&SignalFold::Bikes) && !h.contains("id=\"jn-fold-bikes\""), "{h}");
    let ids: Vec<&str> = on.iter().map(|f| f.id()).collect();
    for w in ids.windows(2) {
        assert!(at(&h, w[0]) < at(&h, w[1]), "{} before {}", w[0], w[1]);
    }
    assert!(at(&h, "jn-fold-plans") < at(&h, "i-h-signal") && at(&h, "i-h-signal") < at(&h, "jn-fold-calls"), "the phases between the plans and the rest");
    let folds: Vec<&str> = h.split("<details").skip(1).map(|d| &d[..d.find('>').unwrap()]).filter(|d| d.contains("jn-fold-")).collect();
    assert_eq!(folds.len(), on.len(), "{folds:?}");
    assert!(folds.iter().all(|d| !d.contains(" open")), "closed at first: {folds:?}");
    let en = crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En);
    let inside_of = |f: SignalFold| match f {
        SignalFold::Plans => "signal-plans",
        SignalFold::Calls => "signal-calls",
        SignalFold::Actuation => "signal-actuation",
        SignalFold::Bikes => "signal-bikes",
        SignalFold::Priority => "signal-transit",
        SignalFold::Preemption => "signal-preemption",
    };
    for f in on.iter() {
        let inside = inside_of(*f);
        let line = summary(&h, f.id());
        assert!(line.contains(&en.tr_now(f.heading(), &crate::shared::i18n::Args::new())), "{line}");
        assert!(line.contains(&set_line(*f, &v, &en)), "{line}");
        assert!(!line.contains("jn-fold-warn"), "no warning: {line}");
        // the section is inside its fold, as it was
        let next = on.iter().position(|g| g == f).and_then(|i| on.get(i + 1)).map_or(h.len(), |g| at(&h, g.id()));
        let section = h.find(&format!("id=\"{inside}\"")).unwrap_or_else(|| panic!("{inside}"));
        assert!(at(&h, f.id()) < section && section < next, "{inside} inside {}", f.id());
    }
    // a crossing left on call that no phase walks: the calls' fold says it has a warning
    let e = arm(&s, 90);
    s.edit(|j| j.set_on_call(e, true));
    let walks: Vec<usize> = s.read(|j| {
        let plan = crate::junction::model::signal::plan(j.current(), 0).unwrap();
        plan.phases.iter().enumerate().filter(|(_, p)| p.walks.contains(&e)).map(|(i, _)| i).collect()
    });
    for i in walks {
        s.edit(|j| j.set_phase_walk(i, e, false));
    }
    let h = panel(&s).replace('\u{a0}', " ");
    let calls = summary(&h, "jn-fold-calls");
    assert!(calls.contains("jn-fold-warn") && calls.contains("· 1 warning"), "{calls}");
}

#[test]
fn the_signal_plan_s_folds_are_named_by_a_heading_in_their_summary() {
    use crate::junction::view::signal_folds::{SignalFold, set_line, shown};
    let en = crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En);
    // the heading that names each fold, and that its section is labelled by
    let heading_id = |f: SignalFold| match f {
        SignalFold::Plans => "i-h-plans",
        SignalFold::Calls => "i-h-calls",
        SignalFold::Actuation => "i-h-actuation",
        SignalFold::Bikes => "i-h-bikes",
        SignalFold::Priority => "i-h-transit-priority",
        SignalFold::Preemption => "i-h-preemption",
    };
    let plain = shared(0);
    plain.show_plan();
    // sample 0 has no bike lane and no transit: the bikes' fold is checked on the four-way whose streets have bike lanes,
    // and the priority's on the same with a bus lane on a street, since neither other junction draws it
    let biked = biked_in(crate::shared::i18n::Locale::En);
    let (transit, _) = transit_in(crate::shared::i18n::Locale::En);
    let mut checked = Vec::new();
    for s in [plain, biked, transit] {
        let h = panel(&s).replace('\u{a0}', " ");
        let v = s.view_now();
        for f in SignalFold::ALL.into_iter().filter(|f| shown(*f, &v)) {
            assert_eq!(f.heading_id(), heading_id(f), "{f:?}");
            let id = heading_id(f);
            let name = en.tr_now(f.heading(), &crate::shared::i18n::Args::new());
            let rest = fold_of(&h, f.id());
            let tag = &rest[..rest.find('>').unwrap()];
            assert!(tag.starts_with(&format!(r#"id="{}""#, f.id())), "{tag}");
            let open = rest.find("<summary").unwrap();
            assert!(rest[open..].starts_with("<summary class=\"fold__summary\">"), "the summary keeps no attributes: {rest}");
            let summary = &rest[open..rest.find("</summary>").unwrap()];
            assert!(summary.contains(&format!(r#"<h3 id="{id}" class="fold__label">{name}</h3>"#)), "{f:?} named by a heading: {summary}");
            assert!(summary.contains(&set_line(f, &v, &en)), "{f:?} still says what is set: {summary}");
            // a heading once, an id once: the section has no heading of its own, and is labelled by the fold's
            assert_eq!(h.matches(&format!(">{name}</h3>")).count(), 1, "{f:?}: {h}");
            assert_eq!(h.matches(&format!(r#"id="{id}""#)).count(), 1, "{f:?}: {h}");
            assert!(h.contains(&format!(r#"aria-labelledby="{id}""#)), "{f:?}: {h}");
            checked.push(f);
        }
    }
    for f in SignalFold::ALL {
        assert!(checked.contains(&f), "{f:?} was drawn and checked");
    }
}

#[test]
fn a_street_s_folds_are_named_by_a_heading_in_their_summary() {
    let s = shared(0);
    s.select(Target::Arm(arm(&s, 90)));
    let h = panel(&s).replace('\u{a0}', " ");
    let summary = |id: &str| {
        let rest = fold_of(&h, id);
        let open = rest.find("<summary").unwrap();
        assert!(rest[open..].starts_with("<summary class=\"fold__summary\">"), "the summary keeps no attributes: {rest}");
        rest[open..rest.find("</summary>").unwrap()].to_string()
    };
    let transit = summary("jn-fold-transit");
    assert!(transit.contains(r#"<h3 id="i-h-transit" class="fold__label">Transit priority</h3>"#) && transit.contains("None set"), "{transit}");
    let position = summary("jn-fold-position");
    assert!(position.contains(r#"<h3 id="i-h-position" class="fold__label">Position</h3>"#) && position.contains("90°, not shifted"), "{position}");
    assert_eq!(h.matches(">Transit priority</h3>").count(), 1, "named once: {h}");
    assert_eq!(h.matches(r#"id="i-h-transit""#).count(), 1, "{h}");
    assert!(h.contains(r#"id="i-h-bearing""#) && h.contains(r#"id="i-h-offset""#), "the position's fields keep their headings: {h}");
}

#[test]
fn the_signal_plan_is_a_level_of_its_own_and_the_junction_shows_its_cycle_as_a_bar() {
    use crate::junction::model::SIGNAL;
    let s = shared(0);
    s.edit(|j| j.set_control(SIGNAL));
    let h = panel(&s);
    assert!(h.contains(r#"id="jn-go-plan""#) && !h.contains(r#"id="sig-remove-0""#), "the plan is a step in: {h}");
    let bar = &h[h.find("jn-cycle-bar").expect("the cycle as a bar")..];
    assert!(h[..h.find("jn-cycle-bar").unwrap()].rfind("aria-hidden=\"true\"").is_some(), "the line under it says it");
    let phases = s.view_now().signal.as_ref().unwrap().phases.len();
    assert_eq!(bar[..bar.find("</div>").unwrap()].matches("class=\"g\"").count(), phases, "{bar}");
    s.show_plan();
    let h = panel(&s);
    assert_eq!(path_steps(&h), vec![("Junction".to_string(), false), ("Signal plan".to_string(), true)]);
    assert!(h.contains(r#"id="sig-remove-0""#) && !h.contains("Junction control"), "{h}");
    // choosing anything leaves the plan; so does the path's first step
    s.select(Target::None);
    assert!(!panel(&s).contains(r#"id="sig-remove-0""#));
    s.show_plan();
    s.select(Target::Arm(arm(&s, 90)));
    s.select(Target::None);
    assert!(!panel(&s).contains(r#"id="sig-remove-0""#));
    // so does a part chosen with the arrow keys, though an edit then leaves nothing chosen (an arm removed)
    s.show_plan();
    s.select_relative(1);
    s.edit(|j| j.select(Target::None));
    assert!(!panel(&s).contains(r#"id="sig-remove-0""#), "the junction's level, not the plan's");
}

#[test]
fn the_plan_marks_each_crossing_on_call_or_on_recall_and_shows_its_bounds_as_placeholders() {
    let s = shared(0);
    s.show_plan();
    let h = panel(&s);
    let calls = &h[h.find(r#"id="signal-calls""#).expect("a section for the pedestrian calls")..];
    assert!(fold_of(&h, "jn-fold-calls").contains("Pedestrian calls"), "{h}");
    assert!(calls.contains("Placeholder figures: walk 7 s, then clearance at 1.0 m/s"), "{calls}");
    // The intro holds for either detection: nobody need push a button.
    assert!(calls.contains("A crossing on call is walked only when a pedestrian calls it, by a push button or passive detection."), "{calls}");
    assert!(calls.contains("at most 15 s"), "{calls}");
    let crossings = s.view_now().signal.as_ref().unwrap().calls.crossings.clone();
    assert_eq!(crossings.len(), 4, "every crossing is listed");
    for c in &crossings {
        assert!(calls.contains(&format!(r#"id="call-on-{}""#, c.uid)), "a box for each crossing: {calls}");
    }
    assert_eq!(calls.matches("On recall: walked every time its phases run").count(), 4, "each on recall to begin with");
    assert!(calls.contains(r#"id="calls-none""#) && !calls.contains(r#"id="calls-totals""#));
    // On call: its rate field, what it needs of the green, the totals, and every call in a fold.
    let e = arm(&s, 90);
    assert!(s.set_on_call(e, true));
    let h = panel(&s);
    let calls = &h[h.find(r#"id="signal-calls""#).unwrap()..];
    assert!(calls.contains(&format!(r#"<label for="call-rate-{e}">Calls an hour</label>"#)), "{calls}");
    assert!(calls.contains(&format!(r#"id="call-rate-{e}""#)) && calls.contains(r#"value="12""#), "{calls}");
    assert!(calls.contains("0 to 60 calls an hour (placeholder bound)"));
    assert!(calls.contains("On call: walk 7 s + clearance "), "{calls}");
    assert_eq!(calls.matches("On recall:").count(), 3);
    assert!(calls.contains(r#"id="calls-totals""#) && calls.contains("Longest wait") && !calls.contains(r#"id="calls-none""#));
    // Each table scrolls in a box the keys reach, named by its caption (a narrow panel cannot show every column).
    for caption in ["calls-totals-caption", "calls-rows-caption"] {
        let labelled = format!(r#"aria-labelledby="{caption}""#);
        let at = calls.find(&labelled).unwrap_or_else(|| panic!("{caption}: {calls}"));
        let tag = &calls[calls[..at].rfind("<div").unwrap()..at + calls[at..].find('>').unwrap()];
        for attr in [r#"role="region""#, r#"tabindex="0""#, r#"class="data-table""#] {
            assert!(tag.contains(attr), "{caption} {attr}: {tag}");
        }
        assert!(calls.contains(&format!(r#"<caption id="{caption}""#)), "{caption}: {calls}");
    }
    assert!(calls.contains(r#"id="calls-rows""#) && calls.contains("Every call, one row each (12)"), "{calls}");
    let rows = &calls[calls.find(r#"id="calls-rows""#).unwrap()..];
    assert_eq!(rows.matches("<tr>").count(), 13, "a heading row and one per call");
    assert!(rows.contains(" min ") && (rows.contains("Served after") || rows.contains("Delayed")), "{rows}");
}

#[test]
fn the_totals_count_every_call_and_mark_the_ones_not_served() {
    use crate::junction::model::{SIGNAL, TimingField, junction_of};
    // Five lanes of 3.5 m: 18 s to clear, 25 s with the walk, more than a 5 s green extended by 15 s.
    let mut j =
        junction_of(&[("sidewalk", 2000), ("travel", 3500), ("travel", 3500), ("travel", 3500), ("travel", 3500), ("travel", 3500), ("sidewalk", 2000)]);
    assert_eq!(j.current().control, SIGNAL, "the fixture is a signal");
    let uids: Vec<u32> = j.current().arms.iter().map(|a| a.uid).collect();
    for &u in &uids {
        assert!(j.set_timing(u, TimingField::Green, 5));
    }
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), j, None);
    let e = arm(&s, 90);
    assert!(s.set_on_call(e, true));
    s.show_plan();
    let h = panel(&s);
    let totals = &h[h.find(r#"id="calls-totals""#).unwrap()..];
    let totals = &totals[..totals.find("</table>").unwrap()];
    let heads: Vec<&str> = totals.split("<th scope=\"col\">").skip(1).map(|t| &t[..t.find('<').unwrap()]).collect();
    assert_eq!(heads, ["Crossing", "Calls", "Served", "Delayed", "Cancelled", "Not served", "Green extended", "Walks skipped", "Longest wait"]);
    let row = &totals[totals.find("<tbody>").unwrap()..];
    let cells: Vec<&str> = row.split("<td").skip(1).map(|t| &t[..t.find("</td>").unwrap()]).collect();
    // The dash is for the eye; a screen reader is told the words.
    let none = r#"><span aria-hidden="true">–</span><span class="sr-only">none served</span>"#;
    assert_eq!(cells, [">12", ">0", ">0", ">0", r#" class="bad">12"#, ">0", ">0", none], "{row}");
    // A crossing whose calls are all served has no mark.
    let s = shared(0);
    assert!(s.set_on_call(arm(&s, 90), true));
    s.show_plan();
    let h = panel(&s);
    let totals = &h[h.find(r#"id="calls-totals""#).unwrap()..];
    assert!(!totals[..totals.find("</table>").unwrap()].contains("class=\"bad\""));
}

/// A signal whose streets are all walkways but the north one: one street of traffic, so the signal is suspended, with
/// the north street's crossing kept on call.
pub(crate) fn suspended_with_a_call() -> (Junction, State) {
    use crate::shared::catalogue::{Side, StreetClass};
    use crate::street::model::Street;
    let walkway = Street::imported(StreetClass::Pedestrian, Side::Right, &[]);
    let mut state = Junction::new(0).current().clone();
    for a in &mut state.arms {
        a.edge = a.uid;
        if a.bearing == 0 {
            a.calls = Some(12);
        } else {
            a.section = Some(walkway.clone());
        }
    }
    (Junction::from_city(crate::street::model::named_said("Test"), &state, &state, 0).expect("it draws"), state)
}

#[test]
fn a_suspended_signal_says_which_crossings_stay_on_call_in_both_languages() {
    use crate::shared::i18n::Locale;
    for (locale, words) in [
        (Locale::En, "1 crossing stays on call for when the signal runs again."),
        (Locale::FrCa, "1 passage reste sur appel pour quand les feux fonctionneront de nouveau."),
    ] {
        let (j, _) = suspended_with_a_call();
        assert_eq!(j.view().calls_kept, 1);
        let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(locale), j, None);
        let h = panel(&s);
        assert!(h.contains(r#"id="calls-kept""#) && h.contains(words), "{h}");
    }
    // A signal running, or a junction with none on call, says nothing of it.
    assert_eq!(Junction::new(0).view().calls_kept, 0);
    assert!(!panel(&shared(0)).contains(r#"id="calls-kept""#));
}

#[test]
fn a_junction_that_opened_without_its_calls_says_so_until_it_is_edited_in_both_languages() {
    use crate::shared::i18n::Locale;
    for (locale, words) in [
        (Locale::En, "1 crossing was taken off call as the junction opened: it is not run by a signal."),
        (Locale::FrCa, "1 passage n’est plus sur appel depuis l’ouverture de l’intersection\u{a0}: elle n’est pas réglée par des feux."),
    ] {
        let mut kept = Junction::new(0).current().clone();
        kept.control = PRIORITY;
        kept.arms[0].calls = Some(12);
        let j = Junction::from_city(crate::street::model::named_said("J"), &kept, &kept, 0).unwrap();
        let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(locale), j, None);
        let h = panel(&s);
        assert!(h.contains(r#"id="calls-dropped""#) && h.contains(words), "{h}");
        let uid = arm(&s, 90);
        assert!(s.edit(|j| j.step_corner(uid, 1)));
        assert!(!panel(&s).contains(r#"id="calls-dropped""#), "said until the first edit");
    }
    assert!(!panel(&shared(0)).contains(r#"id="calls-dropped""#));
}

#[test]
fn a_plan_cut_to_the_phases_an_edit_can_make_says_so_on_the_plan_in_both_languages() {
    use crate::junction::model::signal::{self, SignalPlan};
    use crate::shared::i18n::Locale;
    for (locale, words) in [
        (Locale::En, "2 phases beyond the 10 a plan can hold were left out as the junction opened."),
        (Locale::FrCa, "2 phases au-delà des 10 qu’un plan peut avoir ont été laissées de côté à l’ouverture de l’intersection."),
    ] {
        let today = Junction::new(0).current().clone();
        let mut now = today.clone();
        let phase = signal::plan(&today, 0).unwrap().to_stored().phases[0].clone();
        now.signal_plan = Some(SignalPlan { phases: vec![phase; 12] });
        let j = Junction::from_city(crate::street::model::named_said("J"), &today, &now, 0).unwrap();
        let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(locale), j, None);
        s.show_plan();
        let h = panel(&s);
        assert!(h.contains(r#"id="signal-phases-cut""#) && h.contains(words), "{h}");
    }
    let s = shared(0);
    s.show_plan();
    assert!(!panel(&s).contains(r#"id="signal-phases-cut""#));
}

#[test]
fn each_crossing_is_a_list_item_holding_a_group_named_for_it() {
    let s = shared(0);
    s.show_plan();
    let h = panel(&s);
    let list = &h[h.find(r#"class="calls-crossings""#).unwrap()..];
    let item = &list[list.find("<li").unwrap()..];
    assert!(item.starts_with("<li>") || item.starts_with("<li class="), "a plain list item: {item}");
    assert!(item[..item.find("</li>").unwrap()].contains(r#"role="group""#) && !item[..item.find('>').unwrap()].contains("role="), "{item}");
}

#[test]
fn a_crossing_no_phase_walks_says_why_it_cannot_be_on_call_and_one_left_on_call_is_a_finding() {
    let s = shared(0);
    let (n, e) = (arm(&s, 0), arm(&s, 90));
    assert!(s.set_on_call(e, true));
    let only = crate::junction::model::signal::SignalPlan {
        phases: vec![crate::junction::model::signal::StoredPhase {
            moves: vec![crate::junction::model::signal::Move { from: e, to: n }],
            ..Default::default()
        }],
    };
    s.edit(|j| j.set_plan_for_test(only));
    s.show_plan();
    let h = panel(&s);
    let calls = &h[h.find(r#"id="signal-calls""#).unwrap()..];
    assert!(calls.contains("No phase walks this crossing, so it cannot be on call."), "{calls}");
    let status = format!(r#"aria-describedby="call-status-{n}""#);
    assert!(calls.contains(&status), "the box is described by its reason: {calls}");
    assert!(calls.contains(r#"id="calls-findings""#) && calls.contains("is on call, but no phase walks it"), "{calls}");
}

#[test]
fn a_crossing_on_call_chooses_its_detection_and_the_plan_shows_what_a_cancellation_does() {
    use crate::junction::model::calls::Detection;
    let s = shared(0);
    let (n, e) = (arm(&s, 0), arm(&s, 90));
    s.show_plan();
    let h = panel(&s);
    assert!(h.contains("with passive detection a pedestrian leaves after waiting 30 s"), "the waiting limit is a placeholder bound: {h}");
    assert!(!h.contains("call-detect-"), "a crossing on recall has no detection: {h}");
    assert!(s.set_on_call(e, true));
    let h = panel(&s);
    let calls = &h[h.find(r#"id="signal-calls""#).unwrap()..];
    // A radio group per crossing on call, named by its heading and described by what the chosen detection does.
    let tag = tag_of(calls, &format!("call-detect-{e}"));
    for attr in [r#"role="radiogroup""#, &format!(r#"aria-labelledby="call-detect-h-{e}""#), &format!(r#"aria-describedby="call-detect-help-{e}""#)] {
        assert!(tag.contains(attr), "{attr}: {tag}");
    }
    assert!(calls.contains(&format!(r#"<span id="call-detect-h-{e}" class="call-detect-h">Detection</span>"#)), "{calls}");
    let chosen = |h: &str, which: &str| option_chosen(h, &format!("call-detect-{e}-{which}"));
    assert!(chosen(calls, "push-button") && !chosen(calls, "passive"));
    for r in ["push-button", "passive"].map(|which| tag_of(calls, &format!("call-detect-{e}-{which}"))) {
        assert!(r.contains(r#"type="radio""#) || r.contains(r#"role="radio""#), "{r}");
    }
    assert!(calls.contains("<span>Push button</span>") && calls.contains("<span>Passive detection</span>"), "{calls}");
    assert!(calls.contains("the call stays placed after they leave"), "{calls}");
    assert!(!calls.contains(&format!(r#"id="call-detect-{n}""#)), "north is on recall");
    // Passive: the help says what a cancellation does, the totals count the cancelled calls and skipped walks, and the
    // rows say who left.
    assert!(s.set_detection(e, Detection::Passive));
    let h = panel(&s);
    let calls = &h[h.find(r#"id="signal-calls""#).unwrap()..];
    assert!(chosen(calls, "passive") && !chosen(calls, "push-button"));
    assert!(calls.contains("one who leaves after waiting 30 s cancels it, and a walk with nobody left waiting is skipped"), "{calls}");
    let t = s.view_now().signal.as_ref().unwrap().calls.crossings.iter().find(|c| c.uid == e).unwrap().totals.unwrap();
    assert!(t.cancelled > 0 && t.walks_skipped > 0, "{t:?}");
    let totals = &calls[calls.find(r#"id="calls-totals""#).unwrap()..];
    let row = &totals[totals.find("<tbody>").unwrap()..totals.find("</tbody>").unwrap()];
    let cells: Vec<&str> = row.split("<td").skip(1).map(|t| &t[t.find('>').unwrap() + 1..t.find("</td>").unwrap()]).collect();
    assert_eq!((cells[3], cells[6]), (t.cancelled.to_string().as_str(), t.walks_skipped.to_string().as_str()), "{row}");
    let rows = &calls[calls.find(r#"id="calls-rows""#).unwrap()..];
    assert_eq!(rows.matches("Cancelled: left after waiting 30 s").count() as u32, t.cancelled, "{rows}");
}

#[test]
fn a_junction_shown_read_only_shows_a_crossing_s_detection_and_offers_it_disabled() {
    use crate::junction::model::calls::Detection;
    use crate::shared::ports::Storage;
    let mut j = Junction::new(0);
    let e = j.current().arms.iter().find(|a| a.bearing == 90).unwrap().uid;
    assert!(j.set_on_call(e, true) && j.set_detection(e, Detection::Passive));
    let (ports, ..) = crate::shared::ports::test_ports();
    let storage: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(ports.storage.clone(), "p1").only_to_read());
    let s = JunctionVm::new(crate::shared::ports::Ports { storage, ..ports }, crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), j, None);
    s.show_plan();
    let h = panel(&s);
    let calls = &h[h.find(r#"id="signal-calls""#).unwrap()..];
    let locked = r#"<fieldset disabled class="read-only-controls"><ul class="calls-crossings">"#;
    let inside = &calls[calls.find(locked).expect("the crossings are offered in a disabled fieldset")..];
    let inside = &inside[..inside.find("</fieldset>").unwrap()];
    assert!(option_chosen(inside, &format!("call-detect-{e}-passive")), "{inside}");
    assert!(inside.contains("one who leaves after waiting 30 s cancels it"), "{inside}");
    assert!(!s.set_detection(e, Detection::PushButton), "and cannot be changed");
}

#[test]
fn the_pedestrian_calls_speak_french() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    let e = arm(&s, 90);
    assert!(s.set_on_call(e, true));
    s.show_plan();
    assert!(s.set_detection(e, crate::junction::model::calls::Detection::Passive));
    let h = panel(&s);
    let calls = &h[h.find(r#"id="signal-calls""#).unwrap()..];
    assert!(fold_of(&h, "jn-fold-calls").contains("Appels piétons"), "{h}");
    for words in [
        "Un passage sur appel n’est ouvert que lorsqu’un piéton l’appelle, par bouton-poussoir ou détection passive.",
        "Valeurs provisoires",
        "1,0 m/s",
        "avec la détection passive, un piéton part après 30 s d’attente",
        "<span>Sur appel</span>",
        "Détection",
        "Bouton-poussoir",
        "Détection passive",
        "celui qui part après 30 s d’attente l’annule",
        "En rappel",
        "Appels par heure",
        "Annulés",
        "Marches omises",
        "Annulé\u{a0}: parti après 30 s d’attente",
        "Attente la plus longue",
    ] {
        assert!(calls.contains(words), "{words}: {calls}");
    }
    assert!(!calls.contains("Pedestrian calls") && !calls.contains("On recall"), "no English left: {calls}");
}

#[test]
fn with_nothing_selected_the_panel_offers_the_junction_s_control() {
    let s = shared(0);
    let h = panel(&s);
    assert!(h.contains("Select a street, corner or crossing to change it."));
    assert!(h.contains("Junction control") && h.contains("Traffic signal"));
    assert!(!h.contains("Cycle track"));
}

#[test]
fn a_roundabout_adds_its_size_cycle_track_and_bus_lane() {
    let s = shared(0);
    s.edit(|j| j.set_control(ROUNDABOUT));
    let h = panel(&s);
    for want in ["Size of the roundabout", "Cycle track", "Bus lane through the middle"] {
        assert!(h.contains(want), "{want}");
    }
    assert!(!h.contains("Track width"));
    s.edit(|j| j.set_cycle_track(true));
    assert!(panel(&s).contains("Track width"));
}

#[test]
fn a_roundabout_offers_its_turbo_layouts_and_a_chosen_one_its_size_and_main_road() {
    let s = shared(0);
    s.edit(|j| j.set_control(ROUNDABOUT));
    let h = panel(&s);
    for want in ["Roundabout layout", "Single lane", ">Basic<", ">Egg<", ">Knee<", ">Spiral<"] {
        assert!(h.contains(want), "{want}");
    }
    assert!(!h.contains(">Rotor<"), "three lanes on Sample Street 1 would pass its property line: not offered");
    assert_eq!(count(&h, "role=\"radio\""), 5, "the single lane and four layouts");
    assert_eq!(count(&h, "role=\"none\""), 5, "each radio is in an item that says it is not a list item of its own");
    assert!(!h.contains("Turbo size") && !h.contains("Main road"));
    assert!(h.contains("Size of the roundabout") && h.contains("Bus lane through the middle"));

    s.edit(|j| j.set_turbo(Some(0)));
    let h = panel(&s);
    for want in ["Turbo size", "Mini", "Next larger size", "Next smaller size", "Main road", "are the main road.", "Use the other streets as the main road"] {
        assert!(h.contains(want), "{want}");
    }
    assert!(!h.contains("Size of the roundabout"), "a turbo has blocks, not a diameter");
    assert!(!h.contains("Bus lane through the middle"), "and no bus lane across its island");
    assert!(h.contains("Cycle track"), "but it keeps the cycle track");
    assert!(!h.contains("Move the two entry lanes"), "a basic turbo's switch is to the other streets");

    s.edit(|j| j.set_turbo(Some(2)));
    let h = panel(&s);
    assert!(h.contains("Move the two entry lanes to the other street"), "on a knee the first press moves the lanes");
    assert!(!h.contains("Use the other streets as the main road"));
}

/// The tab index of each radio of the panel, in order, with whether it is checked.
fn radio_stops(h: &str) -> Vec<(String, bool)> {
    h.split("<button")
        .filter(|b| b.contains("role=\"radio\""))
        .map(|b| {
            let tag = b.split('>').next().unwrap();
            let attr = |name: &str| tag.split(&format!("{name}=\"")).nth(1).unwrap().split('"').next().unwrap().to_string();
            (attr("tabindex"), attr("aria-checked") == "true")
        })
        .collect()
}

#[test]
fn the_layout_radios_are_one_tab_stop_on_the_chosen_one() {
    let s = shared(0);
    s.edit(|j| j.set_control(ROUNDABOUT));
    let stops = |s: &Rc<JunctionVm>| radio_stops(&panel(s)).into_iter().map(|(t, c)| (t == "0", c)).collect::<Vec<_>>();
    assert_eq!(stops(&s), [(true, true), (false, false), (false, false), (false, false), (false, false)], "the single lane is chosen and the stop");
    s.edit(|j| j.set_turbo(Some(2)));
    assert_eq!(stops(&s), [(false, false), (false, false), (false, false), (true, true), (false, false)], "the knee is chosen and the stop");
}

#[test]
fn the_turbo_size_stepper_is_a_group_that_holds_its_buttons_and_the_heading_labels_it() {
    let s = shared(0);
    s.edit(|j| j.set_control(ROUNDABOUT));
    s.edit(|j| j.set_turbo(Some(0)));
    let h = panel(&s);
    let stepper = h.split("<div").find(|t| t.contains("class=\"stepper\"") && t.contains("turbo-size")).expect("the stepper");
    let tag = stepper.split('>').next().unwrap();
    assert!(tag.contains("aria-labelledby=\"i-h-turbo-size\"") && tag.contains("role=\"group\""), "{tag}");
    assert!(stepper.matches("<button").count() >= 2 && stepper.find("<button") < stepper.find("</div>"), "the buttons are inside the group: {stepper}");
    let name = h.split("<span").find(|t| t.contains("wfield turbo-size")).unwrap().split('>').next().unwrap();
    assert!(!name.contains("role="), "the name is not a group of its own: {name}");
}

/// The attributes of each button of the turbo size stepper, smaller first.
fn size_buttons(h: &str) -> Vec<String> {
    let stepper = h.split("<div").find(|t| t.contains("class=\"stepper\"") && t.contains("turbo-size")).unwrap();
    stepper.split("<button").skip(1).take(2).map(|b| b.split('>').next().unwrap().to_string()).collect()
}

#[test]
fn a_size_stepper_at_its_end_is_aria_disabled_so_that_focus_stays_on_it() {
    let s = shared(0);
    s.edit(|j| j.set_control(ROUNDABOUT));
    s.edit(|j| j.set_turbo(Some(0)));
    let [smaller, larger] = size_buttons(&panel(&s)).try_into().unwrap();
    assert!(smaller.contains("aria-disabled=\"true\"") && !larger.contains("aria-disabled=\"true\""), "mini: {smaller} / {larger}");
    assert!(!smaller.contains(" disabled") && !larger.contains(" disabled"), "a disabled button would lose the focus: {smaller} / {larger}");
    s.edit(|j| j.set_turbo_size(3));
    let [smaller, larger] = size_buttons(&panel(&s)).try_into().unwrap();
    assert!(!smaller.contains("aria-disabled=\"true\"") && larger.contains("aria-disabled=\"true\""), "large: {smaller} / {larger}");
}

/// The options of the first select that has options with these values, with their attributes.
fn approach_options(h: &str) -> Vec<String> {
    let select = h.split("<select").find(|t| t.starts_with(" aria-labelledby=\"i-h-approach\"")).expect("the approach select");
    select.split("</select>").next().unwrap().split("<option").skip(1).map(|o| o.split('>').next().unwrap().to_string()).collect()
}

#[test]
fn a_turbo_offers_no_queue_jump_in_the_approach_list_and_a_plain_roundabout_does() {
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.set_control(ROUNDABOUT));
    s.edit(|j| j.select(Target::Arm(e)));
    let off = |h: &str| approach_options(h).iter().map(|o| o.contains("disabled")).collect::<Vec<_>>();
    assert_eq!(off(&panel(&s)), [false; 6], "no turbo, every measure");
    s.edit(|j| j.set_turbo(Some(0)));
    assert_eq!(off(&panel(&s)), [false, true, true, true, false, false], "the three queue jumps are out, the gates stay");
}

#[test]
fn only_the_layouts_that_suit_the_streets_are_offered() {
    let s = shared(1); // three streets
    s.edit(|j| j.set_control(ROUNDABOUT));
    let h = panel(&s);
    assert!(h.contains(">Egg<") && h.contains(">Knee<"));
    assert!(!h.contains(">Basic<") && !h.contains(">Spiral<") && !h.contains(">Rotor<"));
    assert!(!panel(&shared(0)).contains("Roundabout layout"), "a signal has no layouts");
}

#[test]
fn a_lane_of_a_turbo_says_the_layout_sets_where_it_goes() {
    let s = shared(0);
    s.edit(|j| j.set_control(ROUNDABOUT));
    s.edit(|j| j.set_turbo(Some(0)));
    let n = arm(&s, 0);
    s.edit(|j| j.select(Target::Lane(n, 0)));
    assert!(panel(&s).contains("The turbo layout sets where this lane goes."));
    let plain = shared(0);
    let n = arm(&plain, 0);
    plain.edit(|j| j.select(Target::Lane(n, 0)));
    assert!(!panel(&plain).contains("The turbo layout sets"));
}

#[test]
fn the_panel_of_a_turbo_roundabout_speaks_french() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    s.edit(|j| j.set_control(ROUNDABOUT));
    panel_speaks_french(&s, &["Disposition du giratoire", "Une seule voie", ">De base<", ">En œuf<", ">En genou<", ">En spirale<"]);
    s.edit(|j| j.set_turbo(Some(0)));
    panel_speaks_french(
        &s,
        &[
            "Taille du giratoire turbo",
            ">Mini<",
            "aria-label=\"Taille supérieure\"",
            "aria-label=\"Taille inférieure\"",
            "Axe principal",
            "forment l’axe principal.",
            "Prendre les autres rues comme axe principal",
        ],
    );
    s.edit(|j| j.set_turbo(Some(2)));
    panel_speaks_french(&s, &["Mettre les deux voies d’entrée sur l’autre rue"]);
    let n = arm(&s, 0);
    s.edit(|j| j.select(Target::Lane(n, 0)));
    panel_speaks_french(&s, &["La disposition turbo fixe la destination de cette voie."]);
}

#[test]
fn a_junction_offers_a_raised_table_until_it_is_a_roundabout() {
    let s = shared(0);
    let h = panel(&s);
    assert!(h.contains("Raised table") && h.contains("Raise the whole junction to sidewalk height"));
    s.edit(|j| j.set_control(ROUNDABOUT));
    assert!(!panel(&s).contains("Raise the whole junction to sidewalk height"));
}

#[test]
fn the_raised_table_switch_is_worded_in_french_too() {
    let i18n = crate::shared::testing::i18n_for(crate::shared::i18n::Locale::FrCa);
    for key in ["jn-insp-raised", "jn-insp-raised-option"] {
        assert!(i18n.has_message(key, crate::shared::i18n::Locale::FrCa), "{key}");
    }
    assert_eq!(i18n.tr_now("jn-insp-raised", &crate::shared::i18n::Args::new()), "Carrefour surélevé");
}

#[test]
fn a_continuous_sidewalk_says_why_its_street_has_no_island_switch() {
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Crossing(e)));
    assert!(panel(&s).contains("Refuge island in the middle"));
    s.edit(|j| j.set_continuous(e, true));
    let h = panel(&s);
    assert!(h.contains("Refuge island (not on a continuous sidewalk)") && !h.contains("Refuge island in the middle"));
}

#[test]
fn a_corner_between_streets_with_bike_lanes_offers_a_protected_corner_and_others_say_why_not() {
    use crate::junction::model::junction_of;
    let biked = junction_of(&[("sidewalk", 2000), ("bike", 1500), ("travel", 3200), ("travel", 3200), ("bike", 1500), ("sidewalk", 2000)]);
    let uid = biked.current().arms[0].uid;
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), biked, None);
    s.edit(|j| j.select(Target::Corner(uid)));
    let h = panel(&s);
    assert!(h.contains("Protected corner") && h.contains("Bike track round a corner island"));
    assert!(!h.contains("needs a bike lane at the curb"));
    s.edit(|j| j.set_protected(uid, true));
    assert!(panel(&s).contains("Bike track round a corner island"));

    let plain = shared(0);
    let n = arm(&plain, 0);
    plain.edit(|j| j.select(Target::Corner(n)));
    assert!(panel(&plain).contains("Protected corner (needs a bike lane at the curb of both streets)"));
}

#[test]
fn a_street_with_a_bike_lane_offers_a_bike_box_and_one_without_says_why_it_cannot() {
    use crate::junction::model::junction_of;
    let biked = junction_of(&[("sidewalk", 2000), ("bike", 1500), ("travel", 3200), ("travel", 3200), ("bike", 1500), ("sidewalk", 2000)]);
    let uid = biked.current().arms[0].uid;
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), biked, None);
    s.edit(|j| j.select(Target::Arm(uid)));
    let h = panel(&s);
    assert!(h.contains("Bike box") && h.contains("Waiting box for cyclists ahead of the cars"));
    assert!(!h.contains("needs a bike lane"));
    s.edit(|j| j.set_bike_box(uid, true));
    assert!(panel(&s).contains("Waiting box for cyclists ahead of the cars"));

    let plain = shared(0);
    let e = arm(&plain, 90);
    plain.edit(|j| j.select(Target::Arm(e)));
    assert!(panel(&plain).contains("Bike box (needs a bike lane on this street)"));
}

#[test]
fn a_roundabout_says_it_has_no_bike_box() {
    use crate::junction::model::junction_of;
    let mut biked = junction_of(&[("sidewalk", 2000), ("bike", 1500), ("travel", 3200), ("travel", 3200), ("bike", 1500), ("sidewalk", 2000)]);
    assert!(biked.set_control(ROUNDABOUT));
    let uid = biked.current().arms[0].uid;
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), biked, None);
    s.edit(|j| j.select(Target::Arm(uid)));
    assert!(panel(&s).contains("Bike box (not at a roundabout)") && !panel(&s).contains("Waiting box for cyclists"));
}

#[test]
fn a_street_with_a_crossing_offers_a_continuous_sidewalk_and_one_without_does_not() {
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Crossing(e)));
    let h = panel(&s);
    assert!(h.contains("Continuous sidewalk") && h.contains("Sidewalk runs on across the street"));
    s.edit(|j| j.set_crossing(e, false));
    assert!(!panel(&s).contains("Sidewalk runs on across the street"));
}

#[test]
fn a_street_s_panel_has_its_lanes_crossing_transit_direction_and_street() {
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    let h = panel(&s);
    // its crossing is a step further in: "11.4 m to cross", a button to the crossing's level
    for want in ["Sample Street 1", "Lanes coming in", "11.4 m to cross", "Transit priority", "Direction", "Shift sideways", "Remove this street"] {
        assert!(h.contains(want), "{want}");
    }
    assert!(h.contains("E, 90° · 11.4 m road"));
    assert_eq!(count(&h, "class=\"lane-row\""), 1);
}

#[test]
fn a_street_without_a_crossing_offers_to_mark_one() {
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.set_crossing(e, false));
    s.edit(|j| j.select(Target::Arm(e)));
    let h = panel(&s);
    assert!(h.contains("Mark a crossing") && !h.contains("Remove the crossing"));
}

#[test]
fn a_queue_jump_has_a_length_field_and_a_virtual_one_does_not() {
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.set_approach(e, Q_CURB));
    s.edit(|j| j.select(Target::Arm(e)));
    assert!(panel(&s).contains("Length of the queue jump"));
    s.edit(|j| j.set_approach(e, Q_VIRTUAL));
    let h = panel(&s);
    assert!(!h.contains("Length of the queue jump") && !h.contains("Gate distance upstream"));
}

#[test]
fn a_city_junction_s_streets_link_to_the_street_editor_and_cannot_be_removed() {
    let mut state = Junction::new(0).current().clone();
    for a in &mut state.arms {
        a.edge = a.uid + 10;
    }
    let j = Junction::from_city(crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Test".into())), &state, &state, 0)
        .unwrap();
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), j, None);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    let h = panel(&s);
    assert!(h.contains("Open the cross-section") && h.contains("street.html?street="));
    assert!(!h.contains("Remove this street"));
}

/// A signalled junction of the city whose east street (90°) only leaves it: one lane, going out, between two sidewalks.
fn one_way_out_in(locale: crate::shared::i18n::Locale) -> Rc<JunctionVm> {
    use crate::shared::catalogue::{Side, StreetClass, kind_index};
    use crate::street::model::{Piece, Street};
    let pieces: Vec<Piece> = [("sidewalk", 2000), ("travel", 3200), ("sidewalk", 2000)]
        .iter()
        .map(|&(id, width_mm)| Piece { kind: kind_index(id).unwrap(), width_mm, direction: (id == "travel").then_some(0), variants: Vec::new() })
        .collect();
    let mut state = Junction::new(0).current().clone();
    for a in &mut state.arms {
        a.edge = a.uid;
        if a.bearing == 90 {
            a.section = Some(Street::imported(StreetClass::Local, Side::Right, &pieces));
        }
    }
    let j = Junction::from_city(crate::street::model::named_said("Test"), &state, &state, 0).expect("it draws");
    JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(locale), j, None)
}

/// `h` from the heading with id `heading` to the end of its section.
fn section_from<'a>(h: &'a str, heading: &str) -> &'a str {
    let s = &h[h.find(&format!(r#"id="{heading}""#)).unwrap_or_else(|| panic!("no {heading} in {h}"))..];
    &s[..s.find("</section>").unwrap_or_else(|| panic!("{heading} ends no section: {s}"))]
}

#[test]
fn a_street_nothing_enters_from_has_a_signal_section_that_says_it_has_no_green_of_its_own_in_both_languages() {
    use crate::shared::i18n::Locale;
    for (locale, heading, words) in [
        (Locale::En, "Signal timing", "Nothing enters from this street, so it has no green of its own."),
        (Locale::FrCa, "Réglage des feux", "Rien n\u{2019}entre par cette rue\u{a0}: elle n\u{2019}a pas de vert à elle."),
    ] {
        let s = one_way_out_in(locale);
        assert!(s.view_now().signal.is_some(), "the junction runs a signal");
        let e = arm(&s, 90);
        s.edit(|j| j.select(Target::Arm(e)));
        let h = panel(&s);
        let sig = section_from(&h, "i-h-signal");
        assert!(sig.contains(heading), "{locale:?}: {sig}");
        assert!(sig.contains(&format!(r#"<p class="insp-range">{words}</p>"#)), "{locale:?}: {sig}");
        assert!(!h.contains(r#"id="i-h-green""#), "{locale:?}: no timing field: {h}");
        assert_eq!(s.i18n().missing(), Vec::<String>::new(), "{locale:?}");
        // A street that traffic enters from has its timing, not the sentence.
        let n = arm(&s, 0);
        s.edit(|j| j.select(Target::Arm(n)));
        let h = panel(&s);
        assert!(!h.contains(words) && h.contains(r#"id="i-h-green""#), "{locale:?}: {h}");
    }
}

#[test]
fn a_street_that_only_leaves_says_no_lanes_come_in_and_lists_none_in_both_languages() {
    use crate::shared::i18n::Locale;
    for (locale, heading, words) in [
        (Locale::En, "Lanes coming in", "One way out. No lanes come in."),
        (Locale::FrCa, "Voies entrantes", "Sens unique sortant. Aucune voie n\u{2019}entre."),
    ] {
        let s = one_way_out_in(locale);
        let e = arm(&s, 90);
        s.edit(|j| j.select(Target::Arm(e)));
        let h = panel(&s);
        let lanes = section_from(&h, "i-h-lanes");
        assert!(lanes.contains(heading), "{locale:?}: {lanes}");
        assert!(lanes.contains(&format!(r#"<p class="insp-range">{words}</p>"#)), "{locale:?}: {lanes}");
        assert!(!h.contains(r#"<ul class="lanes">"#), "{locale:?}: no lane is listed: {h}");
        assert_eq!(s.i18n().missing(), Vec::<String>::new(), "{locale:?}");
        // A street that traffic enters from lists its lanes, not the sentence.
        let n = arm(&s, 0);
        s.edit(|j| j.select(Target::Arm(n)));
        let h = panel(&s);
        let lanes = section_from(&h, "i-h-lanes");
        assert!(lanes.contains(r#"<ul class="lanes">"#) && !h.contains(words), "{locale:?}: {lanes}");
    }
}

#[test]
fn a_corner_panel_names_its_two_streets_and_gives_the_radius() {
    let s = shared(0);
    let n = arm(&s, 0);
    s.edit(|j| j.select(Target::Corner(n)));
    let h = panel(&s);
    assert!(h.contains("Corner") && h.contains("N to E"));
    assert!(h.contains("Curb radius") && h.contains("value=\"6.0\""));
}

#[test]
fn a_lane_panel_lists_where_the_lane_goes() {
    let s = shared(0);
    let n = arm(&s, 0);
    s.edit(|j| j.select(Target::Lane(n, 1)));
    let h = panel(&s);
    assert!(h.contains("Lane 2 of 2") && h.contains("nearest the curb"));
    assert!(h.contains("Straight on to Sample Avenue 2 (south)"));
    assert!(h.contains("Select the whole street"));
}

#[test]
fn the_bus_lane_and_cycle_track_have_their_own_panels() {
    let s = shared(0);
    s.edit(|j| j.set_control(ROUNDABOUT));
    let (n, so) = (arm(&s, 0), arm(&s, 180));
    s.edit(|j| j.set_bus(Some((n, so))));
    s.edit(|j| j.set_cycle(Some(2_000)));
    s.edit(|j| j.select(Target::Bus));
    let h = panel(&s);
    assert!(h.contains("Remove the bus lane"));
    s.edit(|j| j.select(Target::Cycle));
    let h = panel(&s);
    assert!(h.contains("Remove the cycle track") && h.contains("Round the outside of the roundabout"));
}

#[test]
fn the_panel_s_lengths_follow_the_units() {
    let s = shared(0);
    s.set_units(Units::Feet);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    let h = panel(&s);
    assert!(h.contains("E, 90° · 37.4 ft road"));
}

// ---- what the keys do -------------------------------------------------------------

use crate::junction::vm::keys::{Action, Step};
use crate::junction::vm::watch::Watch;
use crate::shared::live;

fn watch(sample: usize) -> (Rc<JunctionVm>, Watch) {
    let s = shared(sample);
    let w = Watch::new(s.clone());
    live::take_said();
    (s, w)
}

#[test]
fn stepping_the_selected_street_turns_it_by_a_step_and_says_so() {
    let owner = Owner::new();
    owner.set();
    let (s, w) = watch(0);
    let n = arm(&s, 0);
    s.select(Target::Arm(n));
    live::take_said();
    w.apply(Action::Step(Step::Bearing, 1));
    assert_eq!(s.read(|j| j.arm(n).unwrap().bearing), 5);
    assert!(live::take_said()[0].starts_with("Sample Avenue 2 bearing: 5°."));
}

#[test]
fn stepping_suits_what_is_selected() {
    let owner = Owner::new();
    owner.set();
    let (s, w) = watch(0);
    let n = arm(&s, 0);
    s.select(Target::Corner(n));
    w.apply(Action::Step(Step::Corner, -1));
    assert_eq!(s.read(|j| j.arm(n).unwrap().corner_mm), 5_500);
    s.select(Target::Crossing(n));
    w.apply(Action::Step(Step::Setback, 1));
    assert_eq!(s.read(|j| j.arm(n).unwrap().crossing.unwrap().setback_mm), 3_500);
}

#[test]
fn stepping_with_nothing_selected_changes_nothing() {
    let owner = Owner::new();
    owner.set();
    let (s, w) = watch(0);
    let before = s.read(|j| j.current().clone());
    w.apply(Action::Step(Step::Bearing, 1));
    assert_eq!(s.read(|j| j.current().clone()), before);
}

#[test]
fn removing_takes_away_what_is_selected_in_the_way_that_suits_it() {
    let owner = Owner::new();
    owner.set();
    let (s, w) = watch(0);
    let n = arm(&s, 0);
    s.select(Target::Crossing(n));
    w.apply(Action::Remove);
    assert!(s.read(|j| j.arm(n).unwrap().crossing.is_none()));
    s.select(Target::Arm(n));
    w.apply(Action::Remove);
    assert_eq!(s.read(|j| j.current().arms.len()), 3);
    assert!(s.read(|j| j.arm(n).is_none()));
}

#[test]
fn removing_the_last_removable_street_is_refused_with_its_reason() {
    let owner = Owner::new();
    owner.set();
    let (s, w) = watch(1);
    let uid = s.read(|j| j.current().arms[0].uid);
    s.select(Target::Arm(uid));
    live::take_said();
    w.apply(Action::Remove);
    assert_eq!(live::take_said(), vec!["A junction needs at least three streets."]);
}

#[test]
fn the_selection_moves_round_the_junction_and_says_where_it_is() {
    let owner = Owner::new();
    owner.set();
    let (s, w) = watch(0);
    w.apply(Action::Select(1));
    assert_ne!(s.read(|j| j.selected), Target::None);
    assert_eq!(live::take_said().len(), 1);
    w.apply(Action::Deselect);
    assert_eq!(s.read(|j| j.selected), Target::None);
}

#[test]
fn the_bus_lane_and_cycle_track_are_removed_by_the_same_key() {
    let owner = Owner::new();
    owner.set();
    let (s, w) = watch(0);
    s.edit(|j| j.set_control(ROUNDABOUT));
    let (n, so) = (arm(&s, 0), arm(&s, 180));
    s.edit(|j| j.set_bus(Some((n, so))));
    s.edit(|j| j.set_cycle(Some(2_000)));
    s.select(Target::Bus);
    w.apply(Action::Remove);
    assert!(s.read(|j| j.current().bus.is_none()));
    s.select(Target::Cycle);
    w.apply(Action::Remove);
    assert!(s.read(|j| j.current().cycle.is_none()));
}

// ---- the page around the plan -------------------------------------------------------

fn linked_shared() -> Rc<JunctionVm> {
    let mut state = Junction::new(0).current().clone();
    for a in &mut state.arms {
        a.edge = a.uid + 10;
    }
    JunctionVm::new(
        crate::shared::platform::browser_ports(),
        crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En),
        Junction::from_city(crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Junction 4".into())), &state, &state, 0)
            .unwrap(),
        None,
    )
}

#[test]
fn the_heading_names_the_junction_and_counts_its_streets() {
    let s = shared(0);
    let h = html(|| view! { <page::Header vm=s.clone()/> }.into_any());
    assert!(h.contains(">Avenue and street</h1>") && h.contains("Junction in 2.5D") && h.contains(">4 streets<"));
    assert!(!h.contains("City map"));
}

#[test]
fn a_city_junction_s_heading_links_back_to_the_map() {
    let h = html(|| view! { <page::Header vm=linked_shared()/> }.into_any());
    assert!(h.contains("href=\"map.html\"") && h.contains("City map") && h.contains(">Junction 4</h1>"));
}

#[test]
fn in_a_project_the_junction_s_links_open_the_map_and_streets_of_that_project() {
    let mut state = Junction::new(0).current().clone();
    for a in &mut state.arms {
        a.edge = a.uid + 10;
    }
    let (ports, ..) = crate::shared::ports::test_ports();
    let s = JunctionVm::new(
        crate::shared::scoped::in_project(ports, "p1"),
        crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En),
        Junction::from_city(crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Junction 4".into())), &state, &state, 0)
            .unwrap(),
        None,
    );
    let h = html(|| view! { <page::Header vm=s.clone()/> }.into_any());
    assert!(h.contains("href=\"map.html?project=p1\""), "{h}");
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    let h = panel(&s);
    assert!(h.contains("href=\"street.html?street=") && h.contains("&amp;project=p1\""), "{h}");
    let i18n = crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En);
    let h = html(|| view! { <page::Stuck i18n=i18n.clone() map=crate::shared::project_id::link("map.html", Some("p1"))/> }.into_any());
    assert!(h.contains("href=\"map.html?project=p1\""), "{h}");
}

#[test]
fn a_junction_page_for_a_project_not_here_goes_to_the_list_and_for_no_junction_to_its_project_s_map() {
    use crate::shared::ports::Storage;
    crate::sync::hub::reset();
    let t = crate::shared::ports::test_ports_full();
    assert_eq!(crate::project::ProjectStore::new(t.ports.storage.clone()).create("P").unwrap().id, "p1");
    *t.page.path.borrow_mut() = "/intersection.html?junction=3&project=gone".into();
    assert!(!crate::enter_junction_in(t.ports.clone(), 3));
    assert!(crate::open_junction_in(t.ports.clone(), 3).is_none());
    assert_eq!(t.navigator.take_replaced(), [crate::project::context::MISSING_HREF, crate::project::context::MISSING_HREF]);
    assert!(t.storage.keys().iter().all(|k| !k.ends_with("@gone")), "{:?}", t.storage.keys());
    // a junction the project's city does not have (no roads are kept here): back to that project's map
    *t.page.path.borrow_mut() = "/intersection.html?junction=999&project=p1".into();
    assert!(!crate::enter_junction_in(t.ports.clone(), 999));
    assert!(!crate::enter_junction_in(t.ports.clone(), 0));
    assert_eq!(t.navigator.take_replaced(), ["map.html?project=p1", "map.html?project=p1"]);
    crate::sync::hub::reset();
}

#[test]
fn the_title_block_gives_the_name_the_streets_and_the_changes_made() {
    let s = shared(0);
    let n = arm(&s, 0);
    s.edit(|j| j.set_corner(n, 7_000));
    let h = html(|| view! { <page::TitleBlock vm=s.clone()/> }.into_any());
    assert!(
        h.contains("id=\"tb-street\">Avenue and street<") && h.contains("id=\"tb-row\" class=\"fig\">4<") && h.contains("id=\"tb-changes\" class=\"fig\">1<")
    );
}

fn osm_junction_shared(locale: crate::shared::i18n::Locale) -> Rc<JunctionVm> {
    use crate::shared::provenance::OsmRef;
    let mut state = Junction::new(0).current().clone();
    for a in &mut state.arms {
        a.edge = a.uid + 10;
    }
    state.source = vec![OsmRef { id: 29796354, version: Some(5) }, OsmRef { id: 9, version: None }];
    JunctionVm::new(
        crate::shared::platform::browser_ports(),
        crate::shared::testing::i18n_for(locale),
        Junction::from_city(crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Junction 4".into())), &state, &state, 0)
            .unwrap(),
        None,
    )
}

#[test]
fn the_title_block_ends_with_whether_the_junction_was_changed_and_the_osm_nodes_it_came_from() {
    let s = osm_junction_shared(crate::shared::i18n::Locale::En);
    let h = html(|| view! { <page::TitleBlock vm=s.clone()/> }.into_any());
    assert!(h.contains("href=\"https://www.openstreetmap.org/node/29796354\"") && h.contains(">node 29796354 v5<"), "{h}");
    assert!(h.contains(">node 9<") && h.contains("id=\"tb-state\">As imported<"), "{h}");
    let n = arm(&s, 0);
    let at = |id: &str| h.find(&format!("id=\"{id}\"")).unwrap_or_else(|| panic!("{id}: {h}"));
    assert!(at("tb-changes") < at("tb-state") && at("tb-state") < h.find("openstreetmap.org").unwrap(), "{h}");
    assert!(h.contains(r#"class="tb-cell tb-src""#), "{h}");
    s.edit(|j| j.set_filter(n, true));
    let h = html(|| view! { <page::TitleBlock vm=s.clone()/> }.into_any());
    assert!(h.contains("id=\"tb-state\">Edited<"), "{h}");
}

#[test]
fn a_junction_with_no_source_has_no_source_in_its_title_block() {
    let h = html(|| view! { <page::TitleBlock vm=shared(0)/> }.into_any());
    assert!(h.contains("id=\"tb-changes\""), "{h}");
    assert!(!h.contains("openstreetmap.org") && !h.contains("tb-state") && !h.contains("OpenStreetMap"), "{h}");
}

#[test]
fn the_title_block_s_source_follows_the_language_switch() {
    use crate::shared::i18n::Locale;
    let owner = Owner::new();
    owner.set();
    let s = osm_junction_shared(Locale::En);
    let h = html(|| view! { <page::TitleBlock vm=s.clone()/> }.into_any());
    assert!(h.contains(">Data<") && h.contains("As imported"), "{h}");
    s.i18n().set(Locale::FrCa);
    let h = html(|| view! { <page::TitleBlock vm=s.clone()/> }.into_any());
    assert!(h.contains(">Données<") && h.contains("Telle qu’importée") && !h.contains("As imported"), "{h}");
}

#[test]
fn the_page_has_no_provenance_tab() {
    let page = include_str!("../../../../../web/intersection.html");
    for gone in ["t-provenance", "p-provenance", r#"id="provenance""#, "jn-provenance-heading"] {
        assert!(!page.contains(gone), "where the junction came from is in the title block: {gone}");
    }
    for lang in [include_str!("../i18n/en.ftl"), include_str!("../i18n/fr.ftl")] {
        assert!(!lang.contains("jn-provenance-heading") && !lang.contains("jn-no-source"), "the tab's words are gone");
    }
}

#[test]
fn the_status_line_says_whether_the_junction_works() {
    let s = shared(0);
    let h = html(|| view! { <page::Fit vm=s.clone()/> }.into_any());
    assert!(h.contains("class=\"fit\"") && h.contains("Every check passes.") && h.contains("tick"));
    let n = arm(&s, 0);
    s.edit(|j| j.set_island(n, false));
    let h = html(|| view! { <page::Fit vm=s.clone()/> }.into_any());
    assert!(h.contains("class=\"fit bad\"") && h.contains("One check needs attention: crossing distance.") && !h.contains("tick"));
}

/// The opening tag of the button with this id.
#[test]
fn undo_redo_and_start_over_are_off_until_there_is_something_to_undo() {
    let s = shared(0);
    let off = |h: &str| ["undo", "redo", "reset"].map(|id| button_tag(h, id).contains("disabled"));
    let h = html(|| view! { <page::History vm=s.clone()/> }.into_any());
    assert_eq!(off(&h), [true, true, true]);
    let n = arm(&s, 0);
    s.edit(|j| j.set_corner(n, 7_000));
    let h = html(|| view! { <page::History vm=s.clone()/> }.into_any());
    assert_eq!(off(&h), [false, true, false]);
    s.edit(|j| j.undo());
    let h = html(|| view! { <page::History vm=s.clone()/> }.into_any());
    assert_eq!(off(&h), [true, false, true]);
}

/// A junction of project `p1` on a page that shows the project read-only.
fn read_only_junction(sample: usize) -> Rc<JunctionVm> {
    read_only_of(Junction::new(sample))
}

fn read_only_of(j: Junction) -> Rc<JunctionVm> {
    use crate::shared::ports::Storage;
    let (ports, ..) = crate::shared::ports::test_ports();
    let storage: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(ports.storage.clone(), "p1").only_to_read());
    let ports = crate::shared::ports::Ports { storage, ..ports };
    JunctionVm::new(ports, crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), j, None)
}

#[test]
fn a_junction_shown_read_only_offers_no_undo_and_its_details_disabled_and_its_streets_to_go_to() {
    let s = read_only_junction(0);
    let h = html(|| view! { <page::History vm=s.clone()/> }.into_any());
    assert!(!h.contains("id=\"undo\"") && !h.contains("id=\"reset\""), "{h}");
    // the junction's level: its control disabled, its streets still to go to
    let h = panel(&s);
    let fieldset = r#"<fieldset disabled class="read-only-controls"><section class="insp-sec insp-span"><h3 id=""#;
    assert!(h.contains(&format!("{fieldset}i-h-control\"")), "the control is offered disabled: {h}");
    assert!(h.contains("i-h-streets\"") && !h.contains(&format!("{fieldset}i-h-streets\"")) && h.contains("jn-go-"), "the streets can still be gone to: {h}");
    // a street's level: its number fields disabled, and the way back still there
    let n = arm(&s, 0);
    s.select(Target::Arm(n));
    let h = panel(&s);
    assert!(h.contains("jn-path-up-0") && !h[..h.find("jn-path-up-0").unwrap()].contains("read-only-controls"), "{h}");
    assert!(count(&h, r#"<fieldset disabled class="read-only-controls""#) >= 2, "{h}");
    // a lane's streets to go to are disabled and marked read-only, for the look of a locked turn (editor.css)
    let dests: Vec<&str> = h.split("<button").skip(1).map(|b| &b[..b.find('>').unwrap()]).filter(|b| b.contains("turn dest")).collect();
    assert!(!dests.is_empty() && dests.iter().all(|b| b.contains("disabled") && b.contains(" read-only\"")), "{dests:?}");
    // the turns cannot be switched, and are marked so
    let h = html(|| view! { <turns::Turns vm=s.clone()/> }.into_any());
    let buttons: Vec<&str> = h.split("<button").skip(1).map(|b| &b[..b.find('>').unwrap()]).collect();
    assert!(!buttons.is_empty() && buttons.iter().all(|b| b.contains("disabled") && b.contains(" read-only\"")), "{h}");
    // an editable junction has none of it: a turn it disables (an unreachable street) keeps the editable look
    let s = shared(0);
    assert!(!panel(&s).contains("read-only-controls"));
    assert!(!html(|| view! { <turns::Turns vm=s.clone()/> }.into_any()).contains(" read-only\""));
    s.select(Target::Arm(arm(&s, 0)));
    assert!(!panel(&s).contains(" read-only\""));
    assert!(html(|| view! { <page::History vm=s.clone()/> }.into_any()).contains("id=\"undo\""));
}

#[test]
fn the_key_lists_the_pieces_in_the_plan() {
    let s = shared(0);
    let h = html(|| view! { <page::Key vm=s.clone()/> }.into_any());
    assert_eq!(count(&h, "<li>"), 5);
    assert!(h.contains("Sidewalk") && h.contains("Driving lane") && h.contains("Planted median"));
}

#[test]
fn the_drawing_is_a_labelled_group_holding_the_2_5d_picture_of_the_junction() {
    use crate::shared::i18n::Locale;
    let s = shared(0);
    let h = html(|| view! { <drawing::Drawing vm=s.clone()/> }.into_any());
    assert!(h.contains("id=\"wrap\"") && h.contains("tabindex=\"0\"") && h.contains("aria-label=\"Junction editor\""));
    assert!(h.contains("id=\"drawing\"") && h.contains("role=\"img\""));
    assert!(h.contains("class=\"iso iso-junction\"") && !h.contains("class=\"plan\""), "{h}");
    // Its parts are pressed to be selected, but there is nothing to drag.
    assert!(!h.contains("data-role=\"grip") && h.contains("data-role=\"arm\"") && h.contains("data-role=\"lane\""), "{h}");
    assert!(h.contains("2.5D view of the junction. 4 streets."), "{h}");
    let f = shared_in(0, Locale::FrCa);
    let h = html(|| view! { <drawing::Drawing vm=f.clone()/> }.into_any());
    assert!(h.contains("Vue en 2,5D de la jonction. 4 rues.") && h.contains("aria-label=\"Éditeur de la jonction\""), "{h}");
}

#[test]
fn the_label_of_the_drawing_describes_the_junction_as_the_plan_s_did() {
    use crate::junction::view::iso::iso_label;
    use crate::shared::i18n::Locale;
    let (en, fr) = (crate::shared::testing::i18n_for(Locale::En), crate::shared::testing::i18n_for(Locale::FrCa));
    let mut j = Junction::new(0);
    assert_eq!(iso_label(&j.view(), &en), "2.5D view of the junction. 4 streets.");
    assert_eq!(iso_label(&Junction::new(1).view(), &en), "2.5D view of the junction. 3 streets.");
    assert!(j.set_raised(true));
    assert_eq!(iso_label(&j.view(), &en), "2.5D view of the junction. 4 streets. Raised table.");
    assert_eq!(iso_label(&j.view(), &fr), "Vue en 2,5D de la jonction. 4 rues. Carrefour surélevé.");
    assert!(j.set_control(ROUNDABOUT));
    assert_eq!(iso_label(&j.view(), &en), "2.5D view of the junction. 4 streets. Roundabout.");
    assert_eq!(iso_label(&j.view(), &fr), "Vue en 2,5D de la jonction. 4 rues. Carrefour giratoire.");
    assert!(j.set_turbo(Some(0)));
    assert_eq!(iso_label(&j.view(), &en), "2.5D view of the junction. 4 streets. Basic turbo roundabout, mini size.");
}

#[test]
fn the_drawing_follows_the_units_and_the_selection() {
    let s = shared(0);
    s.set_units(Units::Feet);
    let n = arm(&s, 0);
    s.edit(|j| j.select(Target::Arm(n)));
    let h = html(|| view! { <drawing::Drawing vm=s.clone()/> }.into_any());
    assert!(h.contains("2 × 29.5"), "the crossing's length is in feet");
    assert_eq!(count(&h, "class=\"sel-box iso-sel\""), 1);
}

#[test]
fn the_old_choice_of_the_plan_is_ignored_and_the_junction_is_always_drawn_in_2_5d() {
    // An earlier build kept "plan" or "iso" under this key; nothing reads it now.
    for kept in ["plan", "iso", "sideways", ""] {
        let ports = crate::shared::platform::browser_ports();
        ports.storage.remember("cityloom-junction-view", kept);
        let s = JunctionVm::new(ports, crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), Junction::new(0), None);
        let h = html(|| view! { <drawing::Drawing vm=s.clone()/> }.into_any());
        assert!(h.contains("class=\"iso iso-junction\"") && !h.contains("class=\"plan\""), "kept {kept:?}");
    }
}

#[test]
fn the_page_has_no_toggle_between_views_and_no_key_for_one() {
    let page = include_str!("../../../../../web/intersection.html");
    assert!(!page.contains("<kbd>V</kbd>") && !page.contains("jn-page-key-view") && !page.contains("view-mode"), "no view to switch to");
    for lang in [include_str!("../i18n/en.ftl"), include_str!("../i18n/fr.ftl")] {
        assert!(!lang.contains("jn-view-") && !lang.contains("jn-plan-label") && !lang.contains("jn-grip-"), "the words of the plan are gone");
    }
}

// ---- the page in French ---------------------------------------------------------------

fn shared_in(sample: usize, locale: crate::shared::i18n::Locale) -> Rc<JunctionVm> {
    JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(locale), Junction::new(sample), None)
}

fn linked_in(locale: crate::shared::i18n::Locale) -> Rc<JunctionVm> {
    let mut state = Junction::new(0).current().clone();
    for a in &mut state.arms {
        a.edge = a.uid + 10;
    }
    state.source = vec![crate::shared::provenance::OsmRef { id: 9, version: None }];
    let name = crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Jonction 4".into()));
    JunctionVm::new(
        crate::shared::platform::browser_ports(),
        crate::shared::testing::i18n_for(locale),
        Junction::from_city(name, &state, &state, 0).unwrap(),
        None,
    )
}

/// Fails on the first of `english` found in `h`, and on the first of `french` missing from it.
fn speaks_french(h: &str, english: &[&str], french: &[&str]) {
    for e in english {
        assert!(!h.contains(e), "{e:?} in:\n{h}");
    }
    for f in french {
        assert!(h.contains(f), "{f:?} missing from:\n{h}");
    }
}

/// English that must not be left on a French junction page, whatever the view.
const ENGLISH: &[&str] = &["Junction in 2.5D", "Does it work", "Your changes", "Turns allowed", "Where paths meet", "streets", "Every check"];

#[test]
fn the_page_around_the_plan_speaks_french() {
    use crate::shared::i18n::Locale;
    let s = linked_in(Locale::FrCa);
    let h = html(|| view! { <page::Header vm=s.clone()/> }.into_any());
    speaks_french(&h, &[ENGLISH, &["City map"]].concat(), &["Carte de la ville", "Jonction en 2,5D", ">4 rues<", ">Jonction 4</h1>"]);
    let h = html(|| view! { <page::TitleBlock vm=s.clone()/> }.into_any());
    speaks_french(
        &h,
        &["Junction<", "Streets", "Changes made", "Data", "As imported"],
        &[">Jonction<", ">Rues<", "Modifications apportées", "Données", "Telle qu’importée"],
    );
    let h = html(|| view! { <page::Fit vm=s.clone()/> }.into_any());
    speaks_french(&h, ENGLISH, &["4 rues, feux de circulation. Toutes les vérifications réussissent."]);
    let h = html(|| view! { <page::History vm=s.clone()/> }.into_any());
    speaks_french(&h, &["Undo", "Redo", "Start over"], &["Annuler", "Rétablir", "Recommencer"]);
}

#[test]
fn the_notes_speak_french() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    let (n, e) = (arm(&s, 0), arm(&s, 90));
    s.edit(|j| j.set_bus_lane(e, true));
    s.edit(|j| j.set_approach(e, Q_CURB));
    s.edit(|j| j.set_corner(n, 7_000));
    s.edit(|j| j.set_crossing(e, false));
    let h = html(|| view! { <notes::Across vm=s.clone()/> }.into_any());
    speaks_french(
        &h,
        &["How far", ">Street<", "To cross", "Lanes in", ">none<", ">W<"],
        &["Rue", "À traverser", "Voies entrantes", ">aucun<", ">O<", "2 × 9,0"],
    );
    let h = html(|| view! { <notes::Conflicts vm=s.clone()/> }.into_any());
    speaks_french(&h, &["Points where", "Kind", "Merging", "Splitting", ">All<"], &["Type", "Croisement", "Convergence", "Divergence", "Total"]);
    let h = html(|| view! { <notes::ConflictNote vm=s.clone()/> }.into_any());
    speaks_french(&h, &["A signal takes turns"], &["Les feux"]);
    let h = html(|| view! { <notes::Checks vm=s.clone()/> }.into_any());
    speaks_french(&h, &[": passes", "Longest crossing", " m<"], &["\u{a0}: réussite", "Plus longue traversée d’un seul coup\u{a0}: 11,4\u{a0}m"]);
    let h = html(|| view! { <notes::Revisions vm=s.clone()/> }.into_any());
    speaks_french(&h, &["Step", "What changed", "Junction today", "Corner after"], &[">Étape 1<", "Jonction aujourd’hui", "Coin après Sample Avenue 2 (nord)"]);
}

#[test]
fn the_drawing_speaks_french() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    let (n, e) = (arm(&s, 0), arm(&s, 90));
    s.edit(|j| j.set_offset(e, 500));
    s.edit(|j| j.select(Target::Corner(n)));
    let h = html(|| view! { <drawing::Drawing vm=s.clone()/> }.into_any());
    speaks_french(
        &h,
        &[ENGLISH, &["2.5D view of the junction", "Junction editor", "Lane 1 of"]].concat(),
        &["aria-label=\"Éditeur de la jonction\"", "Vue en 2,5D de la jonction. 4 rues.", "Voie 1 sur 2, Sample Avenue 2 (nord)", ">2 × 9,0<"],
    );
    s.edit(|j| j.set_control(ROUNDABOUT));
    let so = arm(&s, 180);
    s.edit(|j| j.set_bus(Some((n, so))));
    let h = html(|| view! { <drawing::Drawing vm=s.clone()/> }.into_any());
    speaks_french(&h, &["Bus only", "Roundabout."], &["Autobus seulement", "Carrefour giratoire."]);
}

#[test]
fn a_switch_of_language_draws_the_picture_its_label_and_the_status_again() {
    use crate::junction::view::iso::{iso_label, iso_svg};
    use crate::junction::vm::text::{arms_text, fit_text};
    use crate::shared::i18n::Locale;
    let owner = Owner::new();
    owner.set();
    let i18n = crate::shared::testing::i18n_for(Locale::En);
    // What the views' closures do: they word the junction from the shared words, so they track them.
    let shared = StoredValue::new_local((i18n.clone(), Junction::new(0).view()));
    let markup = Memo::new(move |_| shared.with_value(|(i18n, v)| iso_svg(v, i18n, 1000.0, 1000.0, Units::Metres).markup));
    let label = Memo::new(move |_| shared.with_value(|(i18n, v)| iso_label(v, i18n)));
    let status = Memo::new(move |_| shared.with_value(|(i18n, v)| format!("{} / {}", arms_text(v, i18n), fit_text(v, i18n))));
    assert!(markup.get().contains("Lane 1 of") && label.get().starts_with("2.5D view of the junction") && status.get().starts_with("4 streets"));
    i18n.set(Locale::FrCa);
    assert!(markup.get().contains("Voie 1 sur") && !markup.get().contains("Lane 1 of"), "{}", markup.get());
    assert!(label.get().starts_with("Vue en 2,5D de la jonction."), "{}", label.get());
    assert!(status.get().starts_with("4 rues / 4 rues, feux de circulation."), "{}", status.get());
}

#[test]
fn the_junction_page_asks_for_no_message_that_is_missing_in_french() {
    use crate::shared::i18n::Locale;
    let s = linked_in(Locale::FrCa);
    let n = arm(&s, 0);
    s.edit(|j| j.set_corner(n, 7_000));
    s.edit(|j| j.select(Target::Arm(n)));
    let _ = html(|| {
        view! {
            <page::Header vm=s.clone()/><page::TitleBlock vm=s.clone()/><page::Fit vm=s.clone()/><page::History vm=s.clone()/><page::Key vm=s.clone()/>
            <notes::Across vm=s.clone()/><notes::Conflicts vm=s.clone()/><notes::ConflictNote vm=s.clone()/><notes::Checks vm=s.clone()/>
            <notes::Revisions vm=s.clone()/><drawing::Drawing vm=s.clone()/><turns::Turns vm=s.clone()/>
        }
        .into_any()
    });
    assert_eq!(s.i18n().missing(), Vec::<String>::new());
}

// ---- the panel in French ----------------------------------------------------------------

/// English that must not be left in the panel beside the plan, whatever is selected. The sample streets are
/// named "Sample Street 1", "Sample Avenue 2"…, so "Street" alone is not on the list.
const PANEL_ENGLISH: &[&str] = &[
    "Select a",
    "Junction control",
    "Size of the",
    "across",
    "Cycle track",
    "Track",
    "Bus lane",
    "Remove",
    "Corner",
    "Curb",
    "curb",
    "Smaller",
    "Larger",
    "Tighter",
    "Wider",
    "Narrower",
    "Closer",
    "Farther",
    "Shorter",
    "Longer",
    "Shift",
    "clockwise",
    ">Lane ",
    "\"Lane ",
    "Where this",
    "Set back",
    "Crossing",
    "crossing",
    "Halfway",
    "Refuge",
    "Shorten",
    "Mark a",
    "Transit",
    "At the approach",
    "Bus stop",
    "Turns",
    "Length of",
    "Gate distance",
    "Direction",
    "Clockwise",
    "neighbours",
    "Open the",
    "belongs to",
    "One way",
    "one way",
    "coming in",
    " road",
    " to ",
    "stages",
    "Straight on",
    "Left",
    "Right",
    "nearest",
    "only lane",
    "Cars turn",
    "wide",
    "parking",
    "needs at least",
    "No bus",
    "Lets buses",
    "Round the",
];

/// The panel of `s` in French, checked against the English list and for the French phrases.
fn panel_speaks_french(s: &Rc<JunctionVm>, french: &[&str]) {
    speaks_french(&panel(s), PANEL_ENGLISH, french);
    assert_eq!(s.i18n().missing(), Vec::<String>::new());
}

#[test]
fn the_panel_with_nothing_selected_speaks_french() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    panel_speaks_french(&s, &["Sélectionnez une rue, un coin ou un passage pour piétons à modifier.", "Signalisation de la jonction", "Feux de circulation"]);
}

#[test]
fn the_panel_of_a_roundabout_speaks_french() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    s.edit(|j| j.set_control(ROUNDABOUT));
    panel_speaks_french(
        &s,
        &[
            "Taille du carrefour giratoire",
            "m de diamètre",
            "Diamètre extérieur. Au moins ",
            "aria-label=\"Réduire de 0,5\u{a0}m\"",
            "aria-label=\"Agrandir de 0,5\u{a0}m\"",
            "Piste cyclable",
            "Piste tout autour, à l’extérieur",
            "Voie d’autobus par le centre",
            "Aucune voie d’autobus",
            "Permet aux autobus de couper à travers l’îlot entre deux rues.",
        ],
    );
    let (n, so) = (arm(&s, 0), arm(&s, 180));
    s.edit(|j| j.set_cycle_track(true));
    s.edit(|j| j.set_bus(Some((n, so))));
    panel_speaks_french(
        &s,
        &[
            "Largeur de la piste",
            "De 1,5\u{a0}m à 3,0\u{a0}m. Elle prend de la place à la chaussée, dans le même cercle.",
            "aria-label=\"Rétrécir de 0,5\u{a0}m\"",
            "aria-label=\"Élargir de 0,5\u{a0}m\"",
            "Une voie de 3,5\u{a0}m réservée aux autobus, tout droit à travers l’îlot.",
        ],
    );
    s.edit(|j| j.select(Target::Bus));
    panel_speaks_french(&s, &[">Voie d’autobus<", "Retirer la voie d’autobus", "Une voie de 3,5\u{a0}m réservée aux autobus"]);
    s.edit(|j| j.select(Target::Cycle));
    panel_speaks_french(
        &s,
        &[">Piste cyclable<", "Tout autour du carrefour giratoire, à l’extérieur", "Les cyclistes traversent chaque rue", "Retirer la piste cyclable"],
    );
}

#[test]
fn the_panel_of_a_corner_speaks_french() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    let n = arm(&s, 0);
    s.edit(|j| j.select(Target::Corner(n)));
    panel_speaks_french(
        &s,
        &[
            ">Coin<",
            ">N vers E<",
            "Rayon de la bordure",
            "aria-label=\"Resserrer de 0,5\u{a0}m\"",
            "aria-label=\"Élargir de 0,5\u{a0}m\"",
            "De 1,0\u{a0}m à 15,0\u{a0}m. Les voitures tournent ici à environ ",
            "\u{a0}km/h.",
            "Un coin serré ralentit les voitures",
        ],
    );
}

#[test]
fn the_panel_of_a_crossing_speaks_french() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    let (n, e) = (arm(&s, 0), arm(&s, 90));
    s.edit(|j| j.select(Target::Crossing(e)));
    panel_speaks_french(
        &s,
        &[
            "E, 90° · chaussée de 11,4\u{a0}m",
            ">Passage pour piétons<",
            "11,4\u{a0}m à traverser",
            "Retirer le passage pour piétons",
            "Retrait par rapport à la jonction",
            "aria-label=\"Rapprocher de 0,5\u{a0}m\"",
            "aria-label=\"Éloigner de 0,5\u{a0}m\"",
            "De 2,0\u{a0}m à 8,0\u{a0}m",
            "Largeur du passage pour piétons",
            "De 2,0\u{a0}m à 6,0\u{a0}m",
            "Îlot à mi-traversée",
            "Îlot refuge",
            "Raccourcir la traversée",
            "Avancée de trottoir à gauche",
            "Avancée de trottoir à droite",
        ],
    );
    s.edit(|j| j.select(Target::Crossing(n)));
    panel_speaks_french(&s, &["2 traversées de 9,0\u{a0}m"]);
}

#[test]
fn the_panel_of_a_street_speaks_french() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    panel_speaks_french(
        &s,
        &[
            "Sample Street 1",
            "E, 90° · chaussée de 11,4\u{a0}m",
            "Voies entrantes",
            ">Voie 1<",
            "aria-label=\"Voie 1 vers ",
            "Priorité au transport en commun",
            "Voie réservée aux autobus en entrée",
            "À l’approche",
            "Arrêt d’autobus",
            ">Virages<",
            "N1 Filtre modal pour le transport en commun",
            ">Orientation<",
            "aria-label=\"Faire pivoter de 5° dans le sens antihoraire\"",
            "aria-label=\"Faire pivoter de 5° dans le sens horaire\"",
            "Dans le sens horaire à partir du nord. Au moins 30° de ses voisines.",
            "Décalage latéral",
            "aria-label=\"Décaler de 0,1\u{a0}m vers la gauche\"",
            "aria-label=\"Décaler de 0,1\u{a0}m vers la droite\"",
            "Jusqu’à ",
            "Retirer cette rue",
        ],
    );
    s.edit(|j| j.set_crossing(e, false));
    panel_speaks_french(&s, &["Marquer un passage pour piétons"]);
    s.edit(|j| j.set_approach(e, Q_CURB));
    panel_speaks_french(&s, &["Longueur de la voie de dépassement de file", "aria-label=\"Raccourcir de ", "aria-label=\"Allonger de ", "G2 Voie"]);
    s.edit(|j| j.set_approach(e, GATE_SIGNAL));
    panel_speaks_french(&s, &["Distance de la porte d’autobus en amont"]);
}

#[test]
fn the_panel_of_a_street_that_cannot_be_removed_says_why_in_french() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    let w = arm(&s, 270);
    s.edit(|j| j.remove_arm(w));
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    panel_speaks_french(&s, &["Une jonction compte au moins 3 rues."]);
}

#[test]
fn the_panel_of_a_city_street_speaks_french() {
    use crate::shared::i18n::Locale;
    let s = linked_in(Locale::FrCa);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    panel_speaks_french(&s, &[">Rue<", "Ouvrir la coupe transversale", "Cette rue appartient à la ville."]);
}

#[test]
fn the_panel_of_a_lane_speaks_french() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    let n = arm(&s, 0);
    s.edit(|j| j.select(Target::Lane(n, 1)));
    panel_speaks_french(
        &s,
        &[
            "Voie 2 sur 2",
            "Sample Avenue 2 (nord) · la plus près de la bordure",
            "Où mène cette voie",
            "Tout droit vers Sample Avenue 2 (sud)",
            "Sélectionner toute la rue",
            "\u{a0}m de large. Une voie doit mener à au moins une rue.",
        ],
    );
    s.edit(|j| j.select(Target::Lane(n, 0)));
    panel_speaks_french(&s, &["la plus près du centre"]);
}

/// The first sample junction with an arm that `pick` chooses, made in French, and that arm.
fn sample_with(pick: impl Fn(&crate::junction::model::read_model::ArmView) -> bool) -> (Rc<JunctionVm>, u32) {
    use crate::shared::i18n::Locale;
    for sample in 0..JUNCTION_SAMPLES.len() {
        let s = shared_in(sample, Locale::FrCa);
        if let Some(a) = s.view_now().arms.iter().find(|a| pick(a)) {
            return (s.clone(), a.uid);
        }
    }
    panic!("no sample junction has such an arm");
}

#[test]
fn the_panel_of_a_narrow_road_speaks_french() {
    // "Sample Lane 3" is too narrow for an island and has parking on one side only.
    let (s, uid) = sample_with(|a| a.crossing.is_some() && !a.can_island);
    s.edit(|j| j.select(Target::Crossing(uid)));
    panel_speaks_french(&s, &["Îlot refuge (chaussée trop étroite)", "Avancée de trottoir à gauche (pas de stationnement de ce côté)"]);
}

#[test]
fn a_one_way_street_s_words_speak_french() {
    // No sample junction has a one-way street, so the words are checked as the panel asks for them.
    use crate::junction::view::inspector::goes_text;
    use crate::shared::i18n::{Args, Locale};
    let (en, fr) = (crate::shared::testing::i18n_for(Locale::En), crate::shared::testing::i18n_for(Locale::FrCa));
    assert_eq!(goes_text(&en, LEFT, "X".into(), false), "Left to X (one way in)");
    assert_eq!(goes_text(&fr, LEFT, "X".into(), false), "À gauche vers X (sens unique vers la jonction)");
    assert_eq!(goes_text(&fr, RIGHT, "X".into(), true), "À droite vers X");
    assert_eq!(fr.tr_now("jn-insp-one-way-out", &Args::new()), "Sens unique sortant. Aucune voie n’entre.");
}

#[test]
fn a_crossing_too_far_for_one_go_says_so_in_french() {
    use crate::junction::view::inspector::crossing_range;
    use crate::shared::i18n::Locale;
    let fr = crate::shared::testing::i18n_for(Locale::FrCa);
    let mut c = Junction::new(0).view().arms.into_iter().find(|a| a.bearing == 90).unwrap().crossing.unwrap();
    c.too_far = true;
    assert_eq!(crossing_range(&c, &fr, Units::Metres), "11,4\u{a0}m à traverser. Trop long à traverser d’un seul coup.");
}

#[test]
fn the_panel_s_plurals_are_singular_at_zero_and_one_in_french() {
    use crate::shared::i18n::{Args, Locale};
    let (en, fr) = (crate::shared::testing::i18n_for(Locale::En), crate::shared::testing::i18n_for(Locale::FrCa));
    let stages = |i: &crate::shared::i18n::I18n, n: i64| i.tr_now("jn-insp-crossing-stages", &Args::new().num("n", n).str("length", "9"));
    assert_eq!([0, 1, 2].map(|n| stages(&en, n)), ["0 stages of 9", "1 stage of 9", "2 stages of 9"]);
    assert_eq!([0, 1, 2].map(|n| stages(&fr, n)), ["0 traversée de 9", "1 traversée de 9", "2 traversées de 9"]);
    let arms = |i: &crate::shared::i18n::I18n, n: i64| i.tr_now("jn-insp-min-arms", &Args::new().num("n", n));
    assert_eq!(
        [0, 1, 2].map(|n| arms(&en, n)),
        ["A junction needs at least 0 streets.", "A junction needs at least 1 street.", "A junction needs at least 2 streets."]
    );
    assert_eq!(
        [0, 1, 2].map(|n| arms(&fr, n)),
        ["Une jonction compte au moins 0 rue.", "Une jonction compte au moins 1 rue.", "Une jonction compte au moins 2 rues."]
    );
}

#[test]
fn the_panel_s_steppers_follow_the_units() {
    let s = shared(0);
    s.set_units(Units::Feet);
    let n = arm(&s, 0);
    s.edit(|j| j.select(Target::Corner(n)));
    let h = panel(&s);
    assert!(h.contains("aria-label=\"Tighter by 1.6 ft\""), "{h}");
}

// ---- a junction that cannot be drawn ---------------------------------------------------------

fn junction_four() -> crate::shared::said::Said {
    crate::shared::said::Said::new("city-junction-number").with("n", crate::shared::said::Arg::Num(4))
}

#[test]
fn a_junction_that_cannot_be_drawn_says_so_in_english() {
    use crate::shared::i18n::Locale;
    let i18n = crate::shared::testing::i18n_for(Locale::En);
    let h = html(|| view! { <page::StuckHeader i18n=i18n.clone() name=junction_four()/><page::Stuck i18n=i18n.clone() map="map.html"/> }.into_any());
    for want in [
        "<h1 id=\"street-name\">Junction 4</h1>",
        "class=\"stuck\"",
        ">This junction cannot be drawn</h2>",
        "The streets that meet here have been changed so that they no longer make a junction.",
        "href=\"map.html\"",
        ">City map</a>",
    ] {
        assert!(h.contains(want), "{want:?} missing from:\n{h}");
    }
}

#[test]
fn a_junction_that_cannot_be_drawn_says_so_in_french() {
    use crate::shared::i18n::Locale;
    let i18n = crate::shared::testing::i18n_for(Locale::FrCa);
    let h = html(|| view! { <page::StuckHeader i18n=i18n.clone() name=junction_four()/><page::Stuck i18n=i18n.clone() map="map.html"/> }.into_any());
    speaks_french(
        &h,
        &["Junction", "cannot be drawn", "The streets", "City map"],
        &[">Jonction 4</h1>", ">Cette jonction ne peut pas être dessinée</h2>", "Redonnez de la place aux rues", ">Carte de la ville</a>"],
    );
    assert_eq!(i18n.missing(), Vec::<String>::new());
}

#[test]
fn a_junction_that_cannot_be_drawn_follows_a_switch_of_language() {
    use crate::junction::view::page::stuck_words;
    use crate::shared::i18n::Locale;
    let owner = Owner::new();
    owner.set();
    let i18n = crate::shared::testing::i18n_for(Locale::En);
    let held = StoredValue::new_local(i18n.clone());
    let words = Memo::new(move |_| held.with_value(|i| stuck_words(i, &junction_four())));
    assert_eq!(words.get().0, "Junction 4 · CityLoom");
    i18n.set(Locale::FrCa);
    assert_eq!(words.get(), ("Jonction 4 · CityLoom".to_string(), "Jonction 4".to_string()));
}

#[test]
fn the_junction_page_and_the_page_of_one_that_cannot_be_drawn_start_in_the_stored_language() {
    // open_junction and mount_bare_shell both take their words from i18n_browser.
    use crate::shared::i18n::{LANG_KEY, Locale};
    let (ports, page, _) = crate::shared::ports::test_ports_with_page();
    ports.storage.remember(LANG_KEY, "fr-CA");
    let i18n = crate::i18n_browser(&ports);
    assert_eq!(i18n.locale_now(), Locale::FrCa);
    assert_eq!(*page.lang.borrow(), "fr-CA", "the document says the language the page is in");
    let h = html(|| view! { <page::Stuck i18n=i18n.clone() map="map.html"/> }.into_any());
    assert!(h.contains("Cette jonction ne peut pas être dessinée"), "{h}");
}

// ---- the page's markup ----------------------------------------------------------------------

const INTERSECTION_HTML: &str = include_str!("../../../../../web/intersection.html");

#[test]
fn every_data_i18n_key_in_intersection_html_exists_in_both_languages() {
    use crate::shared::i18n::{Args, Locale};
    use crate::shell::view::i18n_keys;
    let (en, fr) = (crate::shared::testing::i18n_for(Locale::En), crate::shared::testing::i18n_for(Locale::FrCa));
    let keys = i18n_keys(INTERSECTION_HTML);
    // The notes' words are the tray's (`junction::view::notes_tray`), not the page's.
    assert!(keys.len() > 24, "the page should have been converted: {}", keys.len());
    for (key, _) in keys {
        en.tr_now(&key, &Args::new());
        fr.tr_now(&key, &Args::new());
    }
    assert_eq!(en.missing(), Vec::<String>::new(), "missing in en");
    assert_eq!(fr.missing(), Vec::<String>::new(), "missing in fr");
}

#[test]
fn the_english_text_in_intersection_html_is_the_english_message() {
    use crate::shared::i18n::{Args, Locale};
    let en = crate::shared::testing::i18n_for(Locale::En);
    for (key, fallback) in crate::shell::view::i18n_keys(INTERSECTION_HTML) {
        assert_eq!(fallback, en.tr_now(&key, &Args::new()), "{key}");
    }
}

#[test]
fn intersection_html_has_a_language_row_and_sets_the_language_in_the_head() {
    assert!(INTERSECTION_HTML.contains(r#"data-lang="en" lang="en" aria-pressed="true">English<"#));
    assert!(INTERSECTION_HTML.contains(r#"data-lang="fr-CA" lang="fr" aria-pressed="false">Français<"#));
    assert_eq!(INTERSECTION_HTML.matches("<script>").count(), 1);
    assert!(INTERSECTION_HTML.contains(r#"localStorage.getItem("cityloom-lang")"#));
    // The header sets the window title from the junction's name, so the shell does not write it.
    assert!(!INTERSECTION_HTML.contains("<title data-i18n"));
}

#[test]
fn intersection_html_leaves_no_text_without_its_message() {
    // Every text between tags in the body that holds a letter is a message, unless it is a unit, a key cap, a
    // language's own name or the Atlas's name.
    use crate::shell::view::i18n_keys;
    let body = &INTERSECTION_HTML[INTERSECTION_HTML.find("<body").unwrap()..];
    // The page's start-failure notice is worded in both languages in its own markup, because the module that holds
    // the messages is what failed to load: `shell::tests` checks it against them.
    let notice = body.find(r#"<div id="boot-failed""#).unwrap();
    let body = &format!("{}{}", &body[..notice], &body[notice + body[notice..].find("\n  </div>\n").unwrap()..]);
    let translated: Vec<String> = i18n_keys(body).into_iter().map(|(_, text)| text).collect();
    let own = ["m", "ft", "Z", "V", "English", "Français", "Transit Priority Atlas"];
    for piece in body.split('>').filter_map(|p| p.split('<').next()).map(str::trim).filter(|t| !t.is_empty()) {
        if piece.chars().any(char::is_alphabetic) && !own.contains(&piece) {
            assert!(translated.iter().any(|t| t == piece), "{piece:?} has no message");
        }
    }
    // The text people read in attributes is translated too.
    for attr in ["aria-label=\"", "title=\""] {
        assert_eq!(INTERSECTION_HTML.matches(&format!(" {attr}")).count(), INTERSECTION_HTML.matches(&format!(" data-i18n-{attr}")).count(), "{attr}");
    }
    assert!(INTERSECTION_HTML.contains(r#"<meta name="description" data-i18n-content="jn-page-description""#));
}

// ---- the number fields ----------------------------------------------------------------

fn cycle_width_mm(s: &JunctionVm) -> Option<i32> {
    s.read(|j| j.current().cycle)
}

fn roundabout_with_cycle_track(s: &JunctionVm) {
    s.edit(|j| j.set_control(ROUNDABOUT));
    s.edit(|j| j.set_cycle_track(true));
}

#[test]
fn a_length_typed_with_a_comma_or_a_point_is_read_as_a_decimal() {
    let owner = Owner::new();
    owner.set();
    let (s, w) = watch(0);
    roundabout_with_cycle_track(&s);
    s.edit(|j| j.set_cycle(Some(1_500)));
    assert!(inspector::commit_cycle(w, "2,5"));
    assert_eq!(cycle_width_mm(&s), Some(2_500));
    s.edit(|j| j.set_cycle(Some(1_500)));
    assert!(inspector::commit_cycle(w, "2.5"));
    assert_eq!(cycle_width_mm(&s), Some(2_500));
}

#[test]
fn a_length_typed_in_feet_is_converted() {
    let owner = Owner::new();
    owner.set();
    let (s, w) = watch(0);
    roundabout_with_cycle_track(&s);
    s.set_units(Units::Feet);
    assert!(inspector::commit_cycle(w, "8,2"));
    assert_eq!(cycle_width_mm(&s), Some(2_500));
}

#[test]
fn what_is_not_a_number_is_not_committed() {
    let owner = Owner::new();
    owner.set();
    let (s, w) = watch(0);
    roundabout_with_cycle_track(&s);
    let before = cycle_width_mm(&s);
    assert!(!inspector::commit_cycle(w, "abc"));
    assert!(!inspector::commit_cycle(w, "1,2,3"));
    assert_eq!(cycle_width_mm(&s), before);
}

#[test]
fn a_typed_length_outside_what_fits_is_refused_by_the_model() {
    let owner = Owner::new();
    owner.set();
    let (s, w) = watch(0);
    roundabout_with_cycle_track(&s);
    let before = cycle_width_mm(&s);
    crate::shared::live::take_said();
    assert!(inspector::commit_cycle(w, "9,5"));
    assert_eq!(cycle_width_mm(&s), before);
    let refusal = crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En).tr_now("jn-refusal-does-not-fit", &crate::shared::i18n::Args::new());
    assert_eq!(crate::shared::live::take_said(), [refusal], "the refusal is announced");
    // What the field is made to hold again is the model's value.
    assert!(panel(&s).contains(&format!("value=\"{}\"", Units::Metres.fixed(before.unwrap(), 1))));
}

#[test]
fn a_bearing_typed_with_a_comma_is_rounded_and_snapped_like_any_other() {
    let owner = Owner::new();
    owner.set();
    let (s, w) = watch(0);
    let n = arm(&s, 0);
    assert!(inspector::commit_bearing(w, n, "20"));
    let ninety = s.read(|j| j.arm(n).unwrap().bearing);
    assert_eq!(ninety, 20);
    assert!(inspector::commit_bearing(w, n, "20,5"));
    assert_eq!(s.read(|j| j.arm(n).unwrap().bearing), 20, "20,5 is 21, and the nearest step is 20");
    assert!(inspector::commit_bearing(w, n, "22,5"));
    assert_eq!(s.read(|j| j.arm(n).unwrap().bearing), 25);
    assert!(!inspector::commit_bearing(w, n, "north"));
}

#[test]
fn a_field_with_no_hint_is_not_described_by_one() {
    let s = shared(0);
    s.select(Target::Arm(arm(&s, 0)));
    let h = panel(&s);
    let mut described = 0;
    for id in h.split("aria-describedby=\"").skip(1) {
        let id = id.split('"').next().unwrap();
        assert!(h.contains(&format!("id=\"{id}\"")), "{id} is described by nothing");
        described += 1;
    }
    assert!(described >= 1, "the street's panel has fields with hints, so the check looked at something");
}

#[test]
fn the_arrow_keys_step_a_number_field() {
    assert_eq!(inspector::step_key("ArrowUp"), Some(1));
    assert_eq!(inspector::step_key("ArrowDown"), Some(-1));
    assert_eq!(inspector::step_key("Enter"), None);
}

#[test]
fn every_number_field_is_text_that_asks_for_a_decimal_keyboard() {
    let s = shared_in(0, crate::shared::i18n::Locale::FrCa);
    roundabout_with_cycle_track(&s);
    let ring = panel(&s);
    s.select(Target::Arm(arm(&s, 0)));
    let street = panel(&s);
    s.select(Target::Corner(arm(&s, 0)));
    let corner = panel(&s);
    for h in [&ring, &street, &corner] {
        assert!(!h.contains("type=\"number\""), "{h}");
        assert!(count(h, "inputmode=\"decimal\"") >= 1, "{h}");
        assert_eq!(count(h, "<input"), count(h, "type=\"text\""), "{h}");
    }
    assert!(count(&ring, "type=\"text\"") >= 2, "the ring's size and the track's width");
}

#[test]
fn a_length_is_held_with_the_decimal_mark_of_the_language() {
    let s = shared_in(0, crate::shared::i18n::Locale::FrCa);
    roundabout_with_cycle_track(&s);
    s.edit(|j| j.set_cycle(Some(2_500)));
    assert!(panel(&s).contains("value=\"2,5\""));
    let en = shared(0);
    roundabout_with_cycle_track(&en);
    en.edit(|j| j.set_cycle(Some(2_500)));
    assert!(panel(&en).contains("value=\"2.5\""));
}

#[test]
fn the_pedestrian_arm_messages_exist_in_both_languages() {
    use crate::shared::i18n::Locale;
    for locale in Locale::ALL {
        let i18n = crate::shared::testing::i18n_for(locale);
        for id in [
            "jn-refusal-crossing-pedestrian",
            "jn-refusal-measure-pedestrian",
            "jn-insp-crossing-pedestrian",
            "jn-insp-control-pedestrian",
            "jn-insp-lanes-pedestrian",
        ] {
            assert!(i18n.has_message(id, locale), "{id} in {}", locale.tag());
        }
    }
}

fn walkway_shared(bearings: &[i32]) -> Rc<JunctionVm> {
    JunctionVm::new(
        crate::shared::platform::browser_ports(),
        crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En),
        junction_with_walkways(bearings, &[("sidewalk", 4000), ("terrace", 2000), ("sidewalk", 4000)]),
        None,
    )
}

#[test]
fn the_panel_of_a_walkway_arm_says_there_is_no_roadway_to_cross_and_offers_no_crossing() {
    let s = walkway_shared(&[90]);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    let h = panel(&s);
    assert!(h.contains("A pedestrian street has no roadway to cross."), "{h}");
    assert!(!h.contains("Mark a crossing") && !h.contains("Remove the crossing"));
    let e = arm(&s, 0);
    s.edit(|j| j.select(Target::Crossing(e)));
    let h = panel(&s);
    assert!(h.contains("Remove the crossing") && !h.contains("A pedestrian street has no roadway to cross."));
}

#[test]
fn with_one_street_carrying_traffic_the_control_choice_is_replaced_by_a_note() {
    // the control is the junction level's: nothing chosen
    let s = walkway_shared(&[90, 180, 270]);
    let h = panel(&s);
    assert!(h.contains("Only one street here carries traffic."), "{h}");
    assert!(!h.contains("aria-labelledby=\"i-h-control\""), "no control to choose");
    let s = walkway_shared(&[90]);
    let h = panel(&s);
    assert!(h.contains("aria-labelledby=\"i-h-control\"") && !h.contains("Only one street here carries traffic."));
}

#[test]
fn the_panel_of_a_walkway_arm_has_no_transit_signal_or_lane_sections_and_says_it_has_no_lanes() {
    let s = walkway_shared(&[90]);
    s.edit(|j| j.set_control(SIGNAL));
    let w = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(w)));
    let h = plain_panel(&s);
    assert!(!h.contains("aria-labelledby=\"i-h-signal\"") && !h.contains("aria-labelledby=\"i-h-transit\""), "{h}");
    assert!(h.contains("A pedestrian street has no lanes.") && !h.contains("One way out"), "{h}");
    let n = arm(&s, 0);
    s.edit(|j| j.select(Target::Arm(n)));
    let h = plain_panel(&s);
    assert!(!h.contains("A pedestrian street has no lanes."));
}

#[test]
fn the_control_note_counts_the_streets_that_carry_traffic() {
    let s = walkway_shared(&[0, 90, 180, 270]);
    let h = panel(&s);
    assert!(h.contains("No street here carries traffic.") && !h.contains("Only one street"), "{h}");
}

// ---- signal timing in the details ----

/// The panel's words, with the engine's non-breaking spaces as ordinary ones.
fn plain_panel(s: &Rc<JunctionVm>) -> String {
    panel(s).replace(['\u{a0}', '\u{202f}'], " ")
}

/// The panel at the signal plan's level (`JunctionVm::show_plan`), where the plan's own tests look.
fn plan_plain(s: &Rc<JunctionVm>) -> String {
    s.show_plan();
    plain_panel(s)
}

#[test]
fn the_junction_panel_of_a_signal_lists_the_phases_with_the_cycle() {
    let s = shared(0);
    let h = plan_plain(&s);
    assert!(h.contains("Signal timing") && h.contains("Cycle: 120 s"), "{h}");
    assert_eq!(count(&h, "class=\"signal-list\""), 1);
    assert_eq!(count(&h, "green 25 s, yellow 3 s, all-red 2 s"), 4, "a row for each street: {h}");
    assert!(!plan_plain(&shared(1)).contains("Signal timing"), "no signal, no section");
}

#[test]
fn the_signal_section_has_the_phase_buttons_and_says_whether_the_plan_is_suggested() {
    let s = shared(0);
    let h = plan_plain(&s);
    assert!(h.contains("Suggested plan"), "{h}");
    for label in ["Move the phase for", "Remove the phase for", "Add a phase for", "Restore the suggested plan"] {
        assert!(h.contains(label), "{label}: {h}");
    }
    assert_eq!(count(&h, "id=\"sig-remove-"), 4);
    assert!(h.contains("id=\"sig-earlier-0\"") && h.contains("id=\"sig-later-3\""));
    s.edit(|j| j.remove_phase(0));
    let h = plan_plain(&s);
    assert!(h.contains("Edited plan") && !h.contains("Suggested plan"), "{h}");
    assert_eq!(count(&h, "id=\"sig-remove-"), 3);
}

#[test]
fn the_arm_panel_has_three_steppers_and_a_fourth_for_a_street_with_a_transit_lane() {
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    let h = plain_panel(&s);
    for id in ["i-h-green", "i-h-yellow", "i-h-all-red"] {
        assert!(h.contains(&format!("id=\"{id}\"")), "{id}: {h}");
    }
    assert!(!h.contains("id=\"i-h-lead\""), "no early green without a transit lane");
    s.edit(|j| j.set_bus_lane(e, true));
    assert!(panel(&s).contains("id=\"i-h-lead\""));
}

#[test]
fn the_arm_panel_says_what_else_runs_in_the_phase() {
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    let h = plain_panel(&s);
    assert!(h.contains("Also walks: crossings on"), "turns into the north and south streets give way: {h}");
    assert!(!h.contains("Also rides"), "the sample has no bike lanes: {h}");

    use crate::junction::model::junction_of;
    let biked = junction_of(&[("sidewalk", 2000), ("bike", 1500), ("travel", 3200), ("travel", 3200), ("bike", 1500), ("sidewalk", 2000)]);
    let n = biked.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid;
    let b = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), biked, None);
    b.edit(|j| j.select(Target::Arm(n)));
    assert!(plain_panel(&b).contains("Also rides: bikes from"), "the street across rides with it");
}

#[test]
fn the_timing_panels_are_not_there_off_a_signal_and_speak_french() {
    use crate::shared::i18n::Locale;
    let plain = shared(1);
    let a = plain.read(|j| j.current().arms[0].uid);
    plain.edit(|j| j.select(Target::Arm(a)));
    assert!(!plain_panel(&plain).contains("Signal timing"));
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(Locale::FrCa), Junction::new(0), None);
    let h = plan_plain(&s);
    assert!(h.contains("Réglage des feux") && h.contains("Cycle : 120 s"), "{h}");
    assert_eq!(s.i18n().missing(), Vec::<String>::new());
}

// ---- the signal plan as drawings ----------------------------------------------------

/// The cards of the drawings row, one `<li>` each.
fn phase_cards(h: &str) -> Vec<String> {
    let at = h.find("class=\"signal-phases\"").expect("the row is there");
    // The row ends at the first list end that is not inside a card: a card may hold a list of its own (its warnings),
    // and a card's end follows its list's.
    let end = h[at..].match_indices("</ul>").map(|(i, _)| i).find(|&i| !h[at + i + 5..].starts_with("</li>")).unwrap();
    let row = &h[at..at + end];
    row.split("<li><button").skip(1).map(|c| format!("<button{c}")).collect()
}

// ---- warnings about movements that meet ----

#[test]
fn an_edit_that_makes_movements_meet_is_allowed_and_warned_about_once_in_both_languages() {
    use crate::shared::i18n::Locale;
    for (locale, warning, several, none, several_first) in [
        (
            Locale::En,
            "Warning: Phase 1: cars from the north side going straight on meet people",
            "movements now meet, in phases 1 and 3.",
            "Warning:",
            "meet people walking across",
        ),
        (
            Locale::FrCa,
            "Attention : Phase 1 : les voitures du côté nord qui vont tout droit rencontrent les piétons",
            "mouvements se rencontrent maintenant, aux phases 1 et 3.",
            "Attention :",
            "rencontrent les piétons",
        ),
    ] {
        let s = shared_in(0, locale);
        let (north, east, south) = (arm(&s, 0), arm(&s, 90), arm(&s, 180));
        let said_now = || live::take_said().iter().map(|t| t.replace(['\u{a0}', '\u{202f}'], " ")).collect::<Vec<String>>();
        s.choose_pattern(0, Pattern::ThroughOnly);
        live::take_said();
        // North's phase leads straight into its own crossing: allowed, and said when it is made.
        assert!(s.toggle_phase_walk(0, north), "a warning never refuses an edit");
        let said = said_now();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains(warning), "{said:?}");
        // The warning that is already there is not said again by a later edit that leaves it alone.
        assert!(s.toggle_phase_walk(0, east));
        assert!(!said_now()[0].contains(none));
        // Removing the cause says nothing of warnings.
        assert!(s.toggle_phase_walk(0, north));
        assert!(!said_now()[0].contains(none));
        // Several at once: one sentence.
        assert!(s.toggle_phase_walk(0, east));
        live::take_said();
        assert!(s.apply(|j| j.set_phase_walk(0, north, true) & j.set_phase_walk(2, south, true)));
        let said = said_now();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains(several), "{said:?}");
        assert_eq!(said[0].matches(none).count(), 1, "{said:?}");
        assert!(said[0].contains(several_first), "the first of them is named: {said:?}");
    }
}

#[test]
fn undoing_the_edit_that_made_movements_meet_does_not_warn_and_redoing_it_does() {
    let s = shared(0);
    let north = arm(&s, 0);
    assert!(s.toggle_phase_walk(0, north));
    live::take_said();
    assert!(s.undo());
    assert!(!live::take_said().iter().any(|t| t.contains("Warning")));
    assert!(s.redo());
    assert!(live::take_said().iter().any(|t| t.contains("Warning")));
}

#[test]
fn the_card_of_a_phase_lists_its_warnings_outside_the_button_and_a_phase_without_has_no_list() {
    let s = shared(0);
    let clean = plan_plain(&s);
    assert!(!clean.contains("phase-conflicts"), "the suggested plan has no warnings");
    let north = arm(&s, 0);
    assert!(s.toggle_phase_walk(0, north));
    let cards = phase_cards(&plan_plain(&s));
    assert!(cards[0].contains("class=\"phase-conflicts\"") && cards[0].contains("aria-label=\"Warnings for phase 1\""), "{}", cards[0]);
    assert!(cards[0].contains("meet people walking across on the north side"), "{}", cards[0]);
    assert!(cards[0].find("</button>").unwrap() < cards[0].find("phase-conflicts").unwrap(), "the list is not inside the button: {}", cards[0]);
    assert!(cards[1..].iter().all(|c| !c.contains("phase-conflicts")));
    assert!(s.toggle_phase_walk(0, north));
    assert!(!plan_plain(&s).contains("phase-conflicts"), "removing the cause removes the warning");
}

#[test]
fn the_checks_list_fails_while_movements_meet_and_passes_again() {
    let s = shared(0);
    let north = arm(&s, 0);
    let list = |s: &Rc<JunctionVm>| html(|| view! { <notes::Checks vm=s.clone()/> }.into_any());
    assert!(list(&s).contains("Movements that meet"));
    let ok = count(&list(&s), "class=\"ok\"");
    assert!(s.toggle_phase_walk(0, north));
    let bad = list(&s);
    assert_eq!(count(&bad, "class=\"ok\""), ok - 1, "{bad}");
    assert!(bad.replace(['\u{a0}', '\u{202f}'], " ").contains("meet people walking across on the north side"), "{bad}");
    assert!(s.toggle_phase_walk(0, north));
    assert_eq!(count(&list(&s), "class=\"ok\""), ok);
}

// ---- the pattern of a phase ----

/// The radio group of phase `i` in the panel's markup.
fn pattern_group(h: &str, i: usize) -> String {
    let at = h.find(&format!("id=\"sig-pattern-{i}\"")).expect("the group is there");
    h[at..at + h[at..].find("</ul>").unwrap()].to_string()
}

/// The group `id_part` ("walks" or "rides") of phase `i` in the panel's markup.
fn movement_group(h: &str, i: usize, id_part: &str) -> String {
    let at = h.find(&format!("id=\"sig-{id_part}-{i}\"")).unwrap_or_else(|| panic!("no {id_part} group for phase {i}"));
    let start = h[..at].rfind("<div").unwrap();
    h[start..at + h[at..].find("</div>").unwrap()].to_string()
}

#[test]
fn each_phase_has_a_people_walking_checklist_of_native_checkboxes_named_by_street_and_phase() {
    let s = shared(0);
    let h = plan_plain(&s);
    let g = movement_group(&h, 0, "walks");
    assert!(g.contains("role=\"group\"") && g.contains("People walking"), "{g}");
    assert_eq!(count(&g, "type=\"checkbox\""), 4, "every street has a crossing: {g}");
    assert_eq!(count(&g, "checked"), 2, "east and west walk while the north goes: {g}");
    assert!(
        g.contains("aria-label=\"People walk across ") && !g.contains("aria-label=\"Phase 1, "),
        "a box is named by what differs, the group has the phase: {g}"
    );
    assert!(g.contains("aria-label=\"People walking in phase 1, "), "{g}");
    assert!(!g.contains("in a scramble") && !g.contains("aria-describedby"), "no note unless the walks are fixed: {g}");
    assert!(!h.contains("id=\"sig-rides-0\""), "the sample has no bike lanes, so no Bikes group: {h}");
    // A crossing the junction does not have is not listed.
    let n = arm(&s, 0);
    s.edit(|j| j.set_crossing(n, false));
    assert_eq!(count(&movement_group(&plan_plain(&s), 0, "walks"), "type=\"checkbox\""), 3);
    // A scramble walks every crossing there is: the boxes are shown, checked and not changeable.
    s.edit(|j| j.set_phase_pattern(0, Pattern::Scramble));
    let g = movement_group(&plan_plain(&s), 0, "walks");
    assert_eq!(count(&g, "disabled"), 3, "{g}");
    assert!(
        g.contains("This phase is a pedestrian scramble: everyone crosses every street. Choose another pattern to set crossings one by one."),
        "the boxes say why they cannot change and what to do: {g}"
    );
    assert!(g.find("sig-walks-0-note").unwrap() < g.find("type=\"checkbox\"").unwrap(), "the reason comes before the boxes: {g}");
    assert!(g.contains("class=\"phase-moves-note\""), "the note is a block of its own: {g}");
    assert!(g.contains("aria-describedby=\"sig-walks-0-note\"") && g.contains("id=\"sig-walks-0-note\""), "{g}");
}

#[test]
fn the_names_of_the_boxes_and_the_scramble_note_are_in_french_too() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    let g = movement_group(&plan_plain(&s), 0, "walks");
    assert!(g.contains("aria-label=\"Les piétons traversent ") && !g.contains("aria-label=\"Phase 1"), "{g}");
    s.edit(|j| j.set_phase_pattern(0, Pattern::Scramble));
    let g = movement_group(&plan_plain(&s), 0, "walks");
    assert!(g.contains("Cette phase est une phase piétonne exclusive : tout le monde traverse toutes les rues. Choisissez un autre modèle pour régler les passages un à un.") && g.contains("aria-describedby=\"sig-walks-0-note\""), "{g}");
}

#[test]
fn the_bikes_checklist_is_there_where_a_street_has_a_bike_lane_and_the_drawing_follows_a_switch() {
    use crate::junction::model::junction_of;
    let s = JunctionVm::new(
        crate::shared::platform::browser_ports(),
        crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En),
        junction_of(&[("sidewalk", 2000), ("bike", 1500), ("travel", 3200), ("travel", 3200), ("bike", 1500), ("sidewalk", 2000)]),
        None,
    );
    let g = movement_group(&plan_plain(&s), 0, "rides");
    assert!(g.contains("Bikes") && g.contains("type=\"checkbox\""), "{g}");
    // The drawing of the phase changes when a crossing is switched.
    let before = crate::junction::view::phase_svg::phase_drawings(&s.view_now());
    let target = s.view_now().signal.as_ref().unwrap().phases[0].walk_options.iter().find(|o| !o.on).map(|o| o.uid).expect("a crossing is off");
    assert!(s.toggle_phase_walk(0, target));
    let after = crate::junction::view::phase_svg::phase_drawings(&s.view_now());
    assert_ne!(before[0], after[0], "the lit crossing appears");
    assert_eq!(before[1], after[1]);
}

#[test]
fn each_phase_has_a_pattern_radio_group_with_one_tab_stop_and_the_patterns_that_fit() {
    let s = shared(0);
    let h = plan_plain(&s);
    assert_eq!(count(&h, "role=\"radiogroup\" aria-label=\"Pattern for phase"), 4, "{h}");
    let g = pattern_group(&h, 0);
    assert_eq!(count(&g, "role=\"radio\""), 4, "{g}");
    assert_eq!(count(&g, "tabindex=\"0\""), 1, "one tab stop");
    assert!(
        g.contains("Through only")
            && g.contains("Protected turn across traffic, then through")
            && g.contains("Pedestrian scramble")
            && g.contains("All movements")
    );
    let checked: Vec<&str> = g.split("<li").filter(|r| r.contains("aria-checked=\"true\"")).collect();
    assert_eq!(checked.len(), 1);
    assert!(checked[0].contains("All movements") && checked[0].contains("tabindex=\"0\""), "the suggestion is all movements, and holds the tab stop");
    assert!(g.contains("Only the traffic going straight on moves"), "each pattern has its sentence");
    assert!(!g.contains("Custom"), "Custom is shown only when the phase is one");
}

#[test]
fn a_phase_that_matches_no_pattern_shows_custom_checked_and_not_selectable() {
    let s = shared(0);
    s.edit(|j| j.set_phase_pattern(0, Pattern::ProtectedLeftThenThrough));
    let (n, so) = (arm(&s, 0), arm(&s, 180));
    for lane in 0..s.read(|j| j.arm(n).unwrap().lanes.len()) {
        s.edit(|j| j.set_lane_dest(n, lane, so, false));
    }
    let g = pattern_group(&plan_plain(&s), 0);
    let custom: Vec<&str> = g.split("<li").filter(|r| r.contains("Custom")).collect();
    assert_eq!(custom.len(), 1, "{g}");
    assert!(
        custom[0].contains("aria-checked=\"true\"") && custom[0].contains("aria-disabled=\"true\"") && custom[0].contains("tabindex=\"0\""),
        "{}",
        custom[0]
    );
    assert_eq!(count(&g, "tabindex=\"0\""), 1);
}

#[test]
fn choosing_a_pattern_is_announced_in_english_and_in_french_and_choosing_the_same_one_is_silent() {
    use crate::shared::i18n::Locale;
    let s = shared(0);
    live::take_said();
    assert!(s.choose_pattern(0, Pattern::ThroughOnly));
    let said = live::take_said();
    assert_eq!(said.len(), 1);
    assert!(said[0].contains("Phase 1") && said[0].contains("through only"), "{said:?}");
    assert!(s.choose_pattern(0, Pattern::ThroughOnly), "it is the pattern afterwards");
    assert!(live::take_said().is_empty(), "choosing the one chosen changes nothing and says nothing");
    assert!(plan_plain(&s).contains("Edited plan"));
    let f = shared_in(0, Locale::FrCa);
    live::take_said();
    assert!(f.choose_pattern(0, Pattern::Scramble));
    let said = live::take_said();
    assert!(said[0].contains("Phase 1") && said[0].contains("piétonne exclusive"), "{said:?}");
    assert!(plan_plain(&f).contains("Modèle de la phase 1"));
    // A pattern that does not fit is refused, said in both languages, and is not the pattern afterwards. Sample 0 has
    // streets to the north, east, south and west with crossings, so a scramble fits; take the crossings away and it
    // does not.
    for (vm, said_en, said_fr) in [(&s, true, false), (&f, false, true)] {
        let uids: Vec<u32> = vm.read(|j| j.current().arms.iter().map(|a| a.uid).collect());
        for uid in uids {
            vm.apply(|j| j.set_crossing(uid, false));
        }
        live::take_said();
        assert!(!vm.choose_pattern(0, Pattern::Scramble), "no pattern is the one chosen when it is refused");
        let said = live::take_said();
        if said_en {
            assert_eq!(said, vec!["That pattern does not fit this junction's lanes."]);
        }
        if said_fr {
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(said[0].contains("modèle") && !said[0].contains("pattern"), "{said:?}");
        }
    }
    // Choosing the pattern a phase already is: it is silent through choose_pattern, and the model says why if asked.
    let g = shared(0);
    assert!(g.choose_pattern(0, Pattern::ThroughOnly));
    live::take_said();
    assert!(!g.apply(|j| j.set_phase_pattern(0, Pattern::ThroughOnly)));
    assert_eq!(live::take_said(), vec!["The phase is that pattern already."]);
}

#[test]
fn switching_a_crossing_in_a_phase_is_announced_in_both_languages_and_says_when_the_phase_is_now_custom() {
    use crate::shared::i18n::Locale;
    for (locale, on, lost, back) in [
        (Locale::En, "now walk across", "Phase 1 no longer follows a ready-made pattern.", "no longer walk across"),
        (Locale::FrCa, "traversent maintenant", "La phase 1 ne suit plus un modèle prêt à l’emploi.", "ne traversent plus"),
    ] {
        let s = shared_in(0, locale);
        let (north, east) = (arm(&s, 0), arm(&s, 90));
        live::take_said();
        assert!(s.toggle_phase_walk(0, north));
        let said = live::take_said();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains(on) && said[0].ends_with(lost), "{said:?}");
        // Already Custom: the next change does not say it again.
        assert!(s.toggle_phase_walk(0, east));
        let said = live::take_said();
        assert!(said[0].contains(back) && !said[0].contains(lost), "{said:?}");
        // Back to the pattern's own crossings: nothing is lost.
        assert!(s.toggle_phase_walk(0, north));
        assert!(!live::take_said()[0].contains(lost));
    }
}

#[test]
fn switching_a_bike_movement_or_a_crossing_that_cannot_be_is_refused_aloud_and_changes_nothing() {
    let s = shared(0);
    let north = arm(&s, 0);
    live::take_said();
    assert!(!s.toggle_phase_ride(0, north));
    assert_eq!(live::take_said(), vec!["That street has no bike lane."]);
    assert!(s.read(|j| j.current().signal_plan.is_none()), "nothing was changed");
    assert!(!s.toggle_phase_walk(9, north));
    assert_eq!(live::take_said().len(), 1);
}

#[test]
fn an_edit_that_makes_a_phase_stop_following_its_pattern_says_so_in_both_languages() {
    use crate::shared::i18n::Locale;
    for (locale, sentence, tail) in [
        (Locale::En, "Phases 2 and 4 no longer follow a ready-made pattern.", "no longer follow"),
        (Locale::FrCa, "Les phases 2 et 4 ne suivent plus un modèle prêt à l’emploi.", "ne suivent plus"),
    ] {
        let s = shared_in(0, locale);
        let phases = s.read(|j| crate::junction::model::signal::plan(j.current(), j.region).unwrap().phases.len());
        for i in 0..phases {
            assert!(s.choose_pattern(i, Pattern::ThroughOnly));
        }
        let north = arm(&s, 0);
        live::take_said();
        // Turning north's street off its bearing changes which movements are straight on: some phases follow no pattern now.
        assert!(s.apply(|j| j.set_bearing(north, 340)));
        let said = live::take_said();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].ends_with(sentence), "turning north to 340 degrees takes phases 2 and 4 off the pattern: {said:?}");
        // An edit that leaves every phase as it was adds nothing.
        live::take_said();
        let west = arm(&s, 270);
        s.apply(|j| j.set_setback(west, 4000));
        assert!(!live::take_said()[0].contains(tail));
    }
}

#[test]
fn the_card_of_a_phase_follows_the_pattern_chosen() {
    let s = shared(0);
    let before = phase_cards(&plan_plain(&s));
    assert!(before[0].contains("Cars go: north"));
    s.choose_pattern(0, Pattern::Scramble);
    let after = phase_cards(&plan_plain(&s));
    assert!(!after[0].contains("Cars go"), "{}", after[0]);
    assert!(after[0].contains("People cross: north, east, south and west."));
    assert_ne!(after[0], before[0]);
    assert_eq!(after[1], before[1]);
}

#[test]
fn the_junction_panel_has_a_drawing_for_each_phase_in_the_order_they_run() {
    let h = plan_plain(&shared(0));
    let cards = phase_cards(&h);
    assert_eq!(cards.len(), 4, "{h}");
    for (i, c) in cards.iter().enumerate() {
        assert!(
            c.contains("<button") && !c.contains("aria-pressed") && !c.contains("aria-current"),
            "a button that only selects, current when its street is selected: {c}"
        );
        assert!(c.contains(&format!("Phase {}: ", i + 1)), "{c}");
        assert!(c.contains("Cars go: ") && c.contains("People cross: "), "the summary is on the card: {c}");
        assert!(c.contains("Green 25 s, yellow 3 s, all-red 2 s"), "{c}");
        assert!(
            c.contains("<svg class=\"phase-svg\" aria-hidden=\"true\"") && !c.contains("role=\"img\"") && !c.contains("<title"),
            "the drawing is decorative: {c}"
        );
        let (name, summary) = (c.find(&format!("Phase {}: ", i + 1)).unwrap(), c.find("Cars go: ").unwrap());
        assert!(name < summary, "the name leads the button's text: {c}");
        let at = c.find("phase-summary").unwrap();
        let tag = &c[c[..at].rfind('<').unwrap()..at + c[at..].find('>').unwrap()];
        assert!(!tag.contains("aria-hidden"), "the sentence is read: {tag}");
        assert!(c.contains("ph-move lit") && c.contains("ph-walk lit") && c.contains("ph-walk muted"), "lit and muted: {c}");
    }
    assert!(h.contains("The phases of the signal, in the order they run"));
    assert!(!plan_plain(&shared(1)).contains("signal-phases"), "no signal, no drawings");
}

#[test]
fn the_drawing_of_the_selected_street_is_pressed_and_the_row_follows_an_edit() {
    let s = shared(0);
    let e = arm(&s, 90);
    s.edit(|j| j.select(Target::Arm(e)));
    let h = plain_panel(&s);
    let cards = phase_cards(&h);
    assert_eq!(cards.len(), 4, "the row stays beside the street's timing: {h}");
    assert_eq!(cards.iter().filter(|c| c.contains("aria-current=\"true\"")).count(), 1);
    assert!(cards[1].contains("aria-current=\"true\""), "the east phase is the second");
    assert!(cards.iter().all(|c| !c.contains("aria-pressed")), "a card selects and is no toggle");
    assert!(h.contains("Suggested plan"));
    s.edit(|j| j.remove_phase(0));
    let h = plain_panel(&s);
    assert_eq!(phase_cards(&h).len(), 3);
    assert!(h.contains("Edited plan") && !h.contains("Suggested plan"), "{h}");
}

#[test]
fn with_two_phases_for_one_street_only_the_first_is_current() {
    let s = shared(0);
    let e = arm(&s, 90);
    assert!(s.edit(|j| j.add_phase(e)), "a street may have a second phase");
    s.edit(|j| j.select(Target::Arm(e)));
    let cards = phase_cards(&plain_panel(&s));
    assert_eq!(cards.len(), 5);
    let current: Vec<usize> = (0..cards.len()).filter(|&i| cards[i].contains("aria-current=\"true\"")).collect();
    assert_eq!(current, vec![1], "the east street's first phase, not its second at the end");
    // The later card is a button of its own with the id the focus returns to when it is pressed.
    assert!(cards[4].contains("id=\"phase-card-4\""), "{}", cards[4]);
}

#[test]
fn the_drawings_speak_french_with_no_english_left() {
    use crate::shared::i18n::Locale;
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(Locale::FrCa), Junction::new(0), None);
    let h = plan_plain(&s);
    let cards = phase_cards(&h);
    assert_eq!(cards.len(), 4);
    assert!(cards[0].contains("Phase 1 : ") && cards[0].contains("Voitures qui passent : ") && cards[0].contains("Piétons qui traversent : "), "{}", cards[0]);
    assert!(!cards[0].contains("Cars go"));
    assert_eq!(s.i18n().missing(), Vec::<String>::new());
}

#[test]
fn a_typed_time_is_read_with_a_comma_and_a_bad_one_changes_nothing() {
    let s = shared(0);
    let e = arm(&s, 90);
    let set = |typed: &str| {
        inspector::commit_typed(typed, &|v| {
            s.edit(|j| j.set_timing(e, TimingField::Green, v.round() as i32));
        })
    };
    assert!(set("30,0"));
    assert_eq!(s.read(|j| j.arm(e).unwrap().timing.unwrap().green_s), 30);
    for bad in ["abc", "", "-5", "1e9", "121"] {
        let before = s.read(|j| j.arm(e).unwrap().timing);
        set(bad);
        assert_eq!(s.read(|j| j.arm(e).unwrap().timing), before, "{bad:?} changes nothing");
    }
}

#[test]
fn a_suspended_turbo_is_not_named_or_offered_and_is_back_with_the_traffic() {
    use crate::junction::view::iso::iso_label;
    use crate::shared::i18n::Locale;
    let en = crate::shared::testing::i18n_for(Locale::En);
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), en.clone(), suspended_turbo(), None);
    assert!(!iso_label(&s.read(|j| j.view()), &en).contains("turbo"));
    let h = panel(&s);
    for gone in ["i-h-turbo-size", "i-h-turbo-main", "i-h-turbo-layout"] {
        assert!(!h.contains(gone), "{gone}");
    }
    let mut busy = Junction::new(0);
    assert!(busy.set_control(ROUNDABOUT) && busy.set_turbo(Some(0)));
    assert!(iso_label(&busy.view(), &en).contains("turbo"));
}

// ---- an arm's end zone and what lies beyond it -------------------------------------

/// FNV-1a over the pieces, the lanes' hit areas and the leaving arrows of every arm of every sample junction, as the
/// page gets them. Captured before the beyond was drawn: an arm without one draws byte for byte as it did.
fn arms_fingerprint() -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for sample in 0..JUNCTION_SAMPLES.len() {
        let v = Junction::new(sample).view();
        for a in &v.arms {
            let s = serde_json::to_string(&(
                &a.pieces,
                a.lanes.iter().map(|l| &l.poly).collect::<Vec<_>>(),
                a.leave_arrows.iter().map(|l| &l.poly).collect::<Vec<_>>(),
            ))
            .unwrap();
            for b in s.bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    h
}

#[test]
fn an_arm_without_a_beyond_draws_as_before() {
    let (got, pinned) = (arms_fingerprint(), 15_083_500_958_540_711_930);
    assert_eq!(
        got, pinned,
        "the pieces, lane hit areas and leaving arrows of the sample junctions no longer draws byte for byte as it did before the end-zone beyond was added (this pins that an arm without a beyond is untouched). If you changed how these junctions draw on purpose, look at the 2.5D of each sample junction first; only when the picture is what you meant, replace the pinned number with {got}."
    );
}

/// A sample junction whose north arm has a beyond: the end zone's first entering lane is a pocket that is planting
/// across the boundary, 20 m out, tapering out by 30 m. Returns the junction and the arm's uid.
pub(crate) fn junction_with_a_pocket(configure: impl Fn(&mut State)) -> (Junction, u32) {
    junction_with_a_beyond(configure, |_| {})
}

/// The same, with the beyond changed by `tweak` before the junction is built.
pub(crate) fn junction_with_a_beyond(configure: impl Fn(&mut State), tweak: impl Fn(&mut crate::street::model::Beyond)) -> (Junction, u32) {
    use crate::street::model::{Beyond, BeyondTaper, TaperPiece};
    let mut state = Junction::new(0).current().clone();
    configure(&mut state);
    let arm = state.arms.iter_mut().find(|a| a.bearing == 0).unwrap();
    let prof = arm.profile(0);
    let x = prof.enter_x[0];
    let lane = prof.pieces.iter().find(|p| p.x_mm <= x && x < p.x_mm + p.width_mm).unwrap();
    let was = (lane.x_mm, lane.x_mm + lane.width_mm);
    let mut next = arm.section.clone().unwrap().segments;
    // the piece the lane was: the same place in the zone across is planting
    let at = prof.pieces.iter().position(|p| p.x_mm == lane.x_mm).unwrap();
    let planting = crate::shared::catalogue::kind_index("planting").unwrap();
    next[at].kind = planting;
    let mut beyond = Beyond {
        boundary_mm: 20_000,
        next,
        zone: crate::shared::said::Said::new("zone-unnamed-mid").with("n", crate::shared::said::Arg::Num(2)),
        taper: Some(BeyondTaper {
            from_mm: 20_000,
            to_mm: 30_000,
            need_mm: 10_000,
            room_mm: 80_000,
            merges: true,
            pieces: vec![TaperPiece { kind: lane.kind, from: was, to: (was.0, was.0), was: Some(was), becomes: None }],
        }),
    };
    tweak(&mut beyond);
    arm.beyond = Some(beyond);
    let uid = arm.uid;
    let named = crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Test".into()));
    (Junction::from_city(named, &state, &state, 0).expect("draws"), uid)
}

/// How far out along an arm a polygon of the view reaches, from the junction's centre.
fn reach(bearing: i32, poly: &[serde_json::Value]) -> f64 {
    let d = crate::junction::model::geometry::dir(f64::from(bearing));
    poly.iter().filter(|c| c[0] != "Z").map(|c| c[1].as_f64().unwrap() * d.0 + c[2].as_f64().unwrap() * d.1).fold(f64::MIN, f64::max)
}

#[test]
fn an_arm_with_a_beyond_draws_its_end_zone_to_the_boundary_and_what_follows() {
    let (j, uid) = junction_with_a_pocket(|_| {});
    let v = j.view();
    let a = v.arms.iter().find(|a| a.uid == uid).unwrap();
    assert!(!a.beyond.is_empty() && a.beyond.iter().any(|p| p.taper), "{} pieces beyond", a.beyond.len());
    assert_eq!(a.beyond.iter().filter(|p| p.taper).count(), 2, "the pocket narrows and the planting in its place widens");
    assert!(!a.beyond_marks.is_empty());
    assert_eq!(a.beyond_problems.len(), 1, "20 m is short of the arrows, which stand about 23 m out");
    let reaches: Vec<f64> = a.pieces.iter().map(|p| reach(a.bearing, &p.poly).round()).collect();
    assert!(reaches.iter().all(|&r| r == 20_000.0), "every end-zone piece ends at the boundary: {reaches:?}");
    for p in a.beyond.iter().filter(|p| !p.taper) {
        assert_eq!(reach(a.bearing, &p.poly).round(), 36_000.0);
    }
    // the other arms are untouched
    let before = Junction::new(0).view();
    for (x, y) in v.arms.iter().zip(&before.arms).filter(|(x, _)| x.uid != uid) {
        assert_eq!(serde_json::to_string(&x.pieces).unwrap(), serde_json::to_string(&y.pieces).unwrap());
        assert!(x.beyond.is_empty() && x.beyond_marks.is_empty());
    }
}

#[test]
fn a_lane_hit_area_ends_where_its_lane_ends() {
    let (j, uid) = junction_with_a_pocket(|_| {});
    let v = j.view();
    let a = v.arms.iter().find(|a| a.uid == uid).unwrap();
    assert!(!a.lanes.is_empty());
    // the pocket is the first entering lane's piece, which runs to the boundary and tapers out beyond it
    assert_eq!(reach(a.bearing, &a.lanes[0].poly).round(), 20_000.0);
    let plain = Junction::new(0).view();
    let b = plain.arms.iter().find(|b| b.uid == uid).unwrap();
    assert_eq!(reach(b.bearing, &b.lanes[0].poly).round(), 36_000.0, "without a beyond a lane runs the arm");
    assert_eq!(reach(b.bearing, &b.lanes[1].poly).round(), 36_000.0);
}

#[test]
fn a_pedestrian_arm_and_a_turbo_arm_draw_as_before() {
    use crate::street::model::Beyond;
    // a turbo ignores every beyond
    let named = crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Test".into()));
    let mut turbo = Junction::new(0);
    assert!(turbo.set_control(ROUNDABOUT) && turbo.set_turbo(Some(0)));
    let mut with = turbo.current().clone();
    for a in &mut with.arms {
        a.beyond = Some(Beyond {
            boundary_mm: 20_000,
            next: a.section.clone().unwrap().segments,
            zone: crate::shared::said::Said::new("zone-unnamed-mid"),
            taper: None,
        });
    }
    assert!(with.turbo.is_some());
    let plain = serde_json::to_string(&turbo.view().arms.iter().map(|a| &a.pieces).collect::<Vec<_>>()).unwrap();
    let v = Junction::from_city(named.clone(), &with, &with, 0).expect("draws").view();
    assert!(v.arms.iter().all(|a| a.beyond.is_empty() && a.beyond_marks.is_empty()));
    assert_eq!(serde_json::to_string(&v.arms.iter().map(|a| &a.pieces).collect::<Vec<_>>()).unwrap(), plain);
    // and so does a walkway
    let walk = junction_with_walkways(&[90], &[("sidewalk", 3000), ("terrace", 2000), ("sidewalk", 3000)]);
    let mut state = walk.current().clone();
    for a in &mut state.arms {
        a.beyond = Some(Beyond {
            boundary_mm: 20_000,
            next: a.section.clone().unwrap().segments,
            zone: crate::shared::said::Said::new("zone-unnamed-mid"),
            taper: None,
        });
    }
    let v = Junction::from_city(named, &state, &state, 0).expect("draws").view();
    let walker = v.arms.iter().find(|a| a.pedestrian).unwrap();
    assert!(walker.beyond.is_empty() && walker.beyond_marks.is_empty());
    assert_eq!(
        serde_json::to_string(&v.arms.iter().find(|a| a.pedestrian).map(|a| &a.pieces)).unwrap(),
        serde_json::to_string(&walk.view().arms.iter().find(|a| a.pedestrian).map(|a| &a.pieces)).unwrap()
    );
}

// ---- the approach check ------------------------------------------------------------

/// A pocket whose end zone reaches 30 m, past the stop line and the arrows, with its taper from there.
fn clear_of_the_arrows(b: &mut crate::street::model::Beyond) {
    b.boundary_mm = 30_000;
    let t = b.taper.as_mut().unwrap();
    (t.from_mm, t.to_mm) = (30_000, 40_000);
}

fn approach(j: &Junction) -> crate::junction::model::read_model::Check {
    j.view().checks.into_iter().find(|c| c.id == "approach").expect("the approach check")
}

fn said_en(s: &crate::shared::said::Said) -> String {
    crate::shared::said::say_now(&crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), Units::Metres, s)
}

#[test]
fn a_pocket_that_ends_before_the_stop_line_fails_the_approach_check() {
    let (j, uid) = junction_with_a_beyond(
        |_| {},
        |b| {
            b.boundary_mm = 8_000;
            b.taper = None;
        },
    );
    let c = approach(&j);
    assert!(!c.ok);
    let arm = said_en(&j.view().arms.iter().find(|a| a.uid == uid).unwrap().label);
    let detail = said_en(&c.detail);
    assert!(detail.contains(&arm) && detail.contains("8.0 m"), "{detail}");
    assert_eq!(j.view().arms.iter().find(|a| a.uid == uid).unwrap().beyond_problems.len(), 1);
    // a taper that starts there is as short
    let (j, _) = junction_with_a_beyond(
        |_| {},
        |b| {
            b.boundary_mm = 20_000;
            let t = b.taper.as_mut().unwrap();
            (t.from_mm, t.to_mm) = (8_000, 18_000);
        },
    );
    assert!(!approach(&j).ok);
}

#[test]
fn a_beyond_past_the_drawn_arm_is_neither_judged_nor_described() {
    // the boundary lies past the 36 m the arm is drawn to; the host zone is too short and the end zone short of the arrows
    for (boundary, from) in [(40_000, 40_000), (20_000, 40_000)] {
        let (j, uid) = junction_with_a_beyond(
            |_| {},
            |b| {
                b.boundary_mm = boundary;
                let t = b.taper.as_mut().unwrap();
                (t.from_mm, t.to_mm, t.need_mm, t.room_mm) = (from, from + 10_000, 40_000, 5_000);
                t.merges = false;
            },
        );
        let a = j.view().arms.into_iter().find(|a| a.uid == uid).unwrap();
        assert!(a.beyond.is_empty() && a.beyond_marks.is_empty(), "nothing is drawn");
        assert!(a.beyond_problems.is_empty(), "boundary {boundary}, taper from {from}");
        assert!(approach(&j).ok);
        assert_eq!((a.beyond_zone, a.beyond_reach_mm, a.beyond_taper_mm), (None, 0, 0), "the arm sentence has nothing to say");
    }
}

#[test]
fn a_pocket_past_the_arrows_passes() {
    let (j, uid) = junction_with_a_beyond(|_| {}, clear_of_the_arrows);
    let c = approach(&j);
    assert!(c.ok, "{}", said_en(&c.detail));
    assert!(j.view().arms.iter().find(|a| a.uid == uid).unwrap().beyond_problems.is_empty());
}

#[test]
fn a_taper_without_room_fails_the_approach_check() {
    let (j, _) = junction_with_a_beyond(
        |_| {},
        |b| {
            clear_of_the_arrows(b);
            let t = b.taper.as_mut().unwrap();
            (t.need_mm, t.room_mm) = (40_000, 25_000);
        },
    );
    let c = approach(&j);
    assert!(!c.ok);
    let detail = said_en(&c.detail);
    assert!(detail.contains("40.0 m") && detail.contains("25.0 m"), "{detail}");
}

#[test]
fn a_dropped_lane_with_nowhere_to_merge_fails_it() {
    let (j, uid) = junction_with_a_beyond(
        |_| {},
        |b| {
            clear_of_the_arrows(b);
            b.taper.as_mut().unwrap().merges = false;
        },
    );
    let c = approach(&j);
    assert!(!c.ok);
    assert!(said_en(&c.detail).contains("ends with no lane beside it"), "{}", said_en(&c.detail));
    assert_eq!(j.view().arms.iter().find(|a| a.uid == uid).unwrap().beyond_problems.len(), 1);
}

#[test]
fn no_beyond_no_failure_and_one_passing_check() {
    for sample in 0..JUNCTION_SAMPLES.len() {
        let v = Junction::new(sample).view();
        assert_eq!(v.checks.iter().filter(|c| c.id == "approach").count(), 1);
        assert!(v.checks.iter().find(|c| c.id == "approach").unwrap().ok);
        assert!(v.arms.iter().all(|a| a.beyond_problems.is_empty()));
    }
}

#[test]
fn a_beyond_ignored_for_a_turbo_or_a_pedestrian_arm_cannot_fail() {
    use crate::street::model::Beyond;
    let short = |a: &mut Arm| {
        a.beyond = Some(Beyond {
            boundary_mm: 2_000,
            next: a.section.clone().unwrap().segments,
            zone: crate::shared::said::Said::new("zone-unnamed-mid"),
            taper: None,
        });
    };
    let named = crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Test".into()));
    let mut turbo = Junction::new(0);
    assert!(turbo.set_control(ROUNDABOUT) && turbo.set_turbo(Some(0)));
    let mut state = turbo.current().clone();
    state.arms.iter_mut().for_each(short);
    assert!(approach(&Junction::from_city(named.clone(), &state, &state, 0).expect("draws")).ok);
    let walk = junction_with_walkways(&[90], &[("sidewalk", 3000), ("terrace", 2000), ("sidewalk", 3000)]);
    let mut state = walk.current().clone();
    state.arms.iter_mut().filter(|a| a.is_pedestrian()).for_each(short);
    assert!(approach(&Junction::from_city(named, &state, &state, 0).expect("draws")).ok);
}

#[test]
fn phases_that_stop_following_their_pattern_are_said_once_in_both_languages() {
    use crate::shared::i18n::Locale;
    for (locale, two, three, one) in [
        (
            Locale::En,
            "Phases 2 and 4 no longer follow a ready-made pattern.",
            "Phases 1, 2 and 3 no longer follow a ready-made pattern.",
            "Phase 2 no longer follows a ready-made pattern.",
        ),
        (
            Locale::FrCa,
            "Les phases 2 et 4 ne suivent plus un modèle prêt à l’emploi.",
            "Les phases 1, 2 et 3 ne suivent plus un modèle prêt à l’emploi.",
            "La phase 2 ne suit plus un modèle prêt à l’emploi.",
        ),
    ] {
        let s = shared_in(0, locale);
        let phases = s.read(|j| crate::junction::model::signal::plan(j.current(), j.region).unwrap().phases.len());
        for i in 0..phases {
            s.choose_pattern(i, Pattern::ThroughOnly);
        }
        // Switching north's crossing off by hand in phases 2 and 4 takes them off their pattern: one sentence, not one each.
        let north = arm(&s, 0);
        live::take_said();
        s.apply(|j| j.set_phase_walk(1, north, false) & j.set_phase_walk(3, north, false));
        let said = live::take_said();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].ends_with(two), "{said:?}");
        assert_eq!(said[0].matches("ready-made").count() + said[0].matches("modèle").count(), 1, "{said:?}");
        assert_eq!(s.lost_note(&[1]).as_deref(), Some(one));
        assert_eq!(s.lost_note(&[0, 1, 2]).as_deref(), Some(three));
        assert_eq!(s.lost_note(&[]), None);
    }
}

/// The vm with every phase of sample 0 chosen as `pattern`.
fn all_phases_as(pattern: Pattern) -> Rc<JunctionVm> {
    let s = shared(0);
    let phases = s.read(|j| crate::junction::model::signal::plan(j.current(), j.region).unwrap().phases.len());
    for i in 0..phases {
        s.choose_pattern(i, pattern);
    }
    live::take_said();
    s
}

#[test]
fn a_turn_of_a_street_that_changes_what_a_phase_is_says_so() {
    let s = all_phases_as(Pattern::ThroughOnly);
    let north = arm(&s, 0);
    assert!(s.apply(|j| j.set_bearing(north, 340)));
    let said = live::take_said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].ends_with("Phases 2 and 4 no longer follow a ready-made pattern."), "{said:?}");
    // An edit that leaves every phase as it was adds nothing.
    let s = all_phases_as(Pattern::ThroughOnly);
    let east = arm(&s, 90);
    s.apply(|j| j.set_setback(east, 4000));
    assert!(!live::take_said().iter().any(|t| t.contains("no longer follow")));
}

#[test]
fn a_change_of_region_that_changes_what_a_phase_is_says_so() {
    use crate::shared::catalogue::{REGIONS, Side};
    use crate::shell::Target;
    let left = REGIONS.iter().position(|r| r.drive_side == Side::Left).unwrap();
    let s = all_phases_as(Pattern::ProtectedLeftThenThrough);
    assert!(s.apply_region(left));
    let said = live::take_said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("no longer follow"), "{said:?}");
    // A region that drives the same side changes nothing.
    let s = all_phases_as(Pattern::ProtectedLeftThenThrough);
    let right = REGIONS.iter().position(|r| r.drive_side == Side::Right && r.id != "canada").unwrap();
    assert!(s.apply_region(right));
    assert!(live::take_said().is_empty());
}

// ---- the street's transit stops on an arm ---------------------------------------------

/// FNV-1a over everything the page gets of every arm of every sample junction. Captured before the stops were drawn:
/// an arm without stops draws byte for byte as it did.
fn whole_arms_fingerprint() -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for sample in 0..JUNCTION_SAMPLES.len() {
        for a in &Junction::new(sample).view().arms {
            for b in serde_json::to_string(a).unwrap().bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    h
}

#[test]
fn an_arm_without_stops_draws_as_before() {
    let (got, pinned) = (whole_arms_fingerprint(), 8_823_566_077_873_241_793);
    assert_eq!(
        got, pinned,
        "an arm with no stops no longer serialises as it did before the stops were drawn; if that is on purpose, replace the pinned number with {got}"
    );
    for sample in 0..JUNCTION_SAMPLES.len() {
        assert!(Junction::new(sample).view().arms.iter().all(|a| a.stops.is_empty()));
    }
}

/// A sample junction whose north arm has the stops `make` builds from the arm's section, and that arm's uid. `make`
/// is given the index of the first entering lane's piece and of the left sidewalk.
pub(crate) fn junction_with_stops(configure: impl Fn(&mut State), make: impl Fn(usize, usize) -> Vec<crate::street::model::EndStop>) -> (Junction, u32) {
    let mut state = Junction::new(0).current().clone();
    configure(&mut state);
    let arm = state.arms.iter_mut().find(|a| a.bearing == 0).unwrap();
    let prof = arm.profile(0);
    let lane = prof.pieces.iter().position(|p| p.direction == Some("toward") && crate::shared::catalogue::KINDS[p.kind].id == "travel").unwrap();
    let walk = prof.pieces.iter().position(|p| crate::shared::catalogue::KINDS[p.kind].id == "sidewalk").unwrap();
    arm.stops = make(lane, walk);
    let uid = arm.uid;
    let named = crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Test".into()));
    (Junction::from_city(named, &state, &state, 0).expect("draws"), uid)
}

pub(crate) fn end_stop(near_mm: i32, far_mm: i32, lane: usize, pad: usize) -> crate::street::model::EndStop {
    use crate::shared::catalogue::Side;
    use crate::street::model::{EndStop, StopKind};
    EndStop {
        index: 0,
        side: Side::Left,
        near_mm,
        far_mm,
        kind: StopKind::Curb,
        shelter: true,
        name: Some("Main".into()),
        enters: true,
        lane: Some(lane),
        pad: vec![pad],
    }
}

#[test]
fn an_arm_draws_the_stops_its_street_has() {
    let (j, uid) = junction_with_stops(|_| {}, |lane, walk| vec![end_stop(25_000, 33_000, lane, walk)]);
    let v = j.view();
    let a = v.arms.iter().find(|a| a.uid == uid).unwrap();
    assert_eq!(a.stops.len(), 1);
    let s = &a.stops[0];
    assert!(s.pad.is_some() && s.dwell.is_some() && s.run.is_some() && s.post.is_some());
    assert_eq!((s.enters, s.shelter, s.near_mm, s.name.as_deref()), (true, true, 25_000, Some("Main")));
    assert!(s.lane.is_some() && !s.in_bus_lane);
    // 25 m out is well clear of the crossing (which ends about 17.7 m out); its lane is shared with the curb-side turn,
    // which is the lane check's finding and marks it bad all the same
    assert!(s.gap_mm > 5_000 && check_of(&j, "stop-clear").ok, "gap {}", s.gap_mm);
    assert!(s.bad && !check_of(&j, "stop-lane").ok);
    // the other arms have none
    assert!(v.arms.iter().filter(|x| x.uid != uid).all(|x| x.stops.is_empty()));
    // the whole arm still draws as it did
    let before = Junction::new(0).view();
    for (x, y) in v.arms.iter().zip(&before.arms) {
        assert_eq!(serde_json::to_string(&x.pieces).unwrap(), serde_json::to_string(&y.pieces).unwrap());
    }
}

#[test]
fn a_stop_too_near_the_crossing_is_bad_and_one_inside_the_mouth_is_cut() {
    let (j, uid) = junction_with_stops(|_| {}, |lane, walk| vec![end_stop(500, 9_000, lane, walk)]);
    let v = j.view();
    let a = v.arms.iter().find(|a| a.uid == uid).unwrap();
    let s = &a.stops[0];
    assert!(s.bad && s.gap_mm < 0, "inside the junction: gap {}", s.gap_mm);
    assert!(s.post.is_none() && s.run.is_none(), "what would lie inside the mouth is left off");
}

#[test]
fn a_stop_past_the_drawn_arm_is_left_off() {
    let (j, uid) = junction_with_stops(|_| {}, |lane, walk| vec![end_stop(36_000, 48_000, lane, walk), end_stop(30_000, 42_000, lane, walk)]);
    let v = j.view();
    let a = v.arms.iter().find(|a| a.uid == uid).unwrap();
    assert_eq!(a.stops.len(), 1, "one that begins at the end of the drawn arm has no part on it");
    let s = &a.stops[0];
    assert_eq!(s.near_mm, 30_000);
    assert_eq!(reach(a.bearing, s.pad.as_ref().unwrap()).round(), 36_000.0, "the one that straddles it is cut at the end");
}

#[test]
fn a_turbo_and_a_pedestrian_arm_draw_no_stops() {
    let stops = |lane, walk| vec![end_stop(20_000, 32_000, lane, walk)];
    let (mut turbo, _) = junction_with_stops(|_| {}, stops);
    assert!(turbo.set_control(ROUNDABOUT) && turbo.set_turbo(Some(0)));
    assert!(turbo.view().arms.iter().all(|a| a.stops.is_empty()), "a turbo sets its own lanes");
    let walk = junction_with_walkways(&[90], &[("sidewalk", 3000), ("terrace", 2000), ("sidewalk", 3000)]);
    let mut state = walk.current().clone();
    state.arms.iter_mut().filter(|a| a.is_pedestrian()).for_each(|a| a.stops = vec![end_stop(20_000, 32_000, 0, 0)]);
    let named = crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Test".into()));
    let v = Junction::from_city(named, &state, &state, 0).expect("draws").view();
    assert!(v.arms.iter().any(|a| a.pedestrian));
    assert!(v.arms.iter().all(|a| a.stops.is_empty()), "nothing enters a pedestrian arm");
}

#[test]
fn a_stop_on_a_lane_that_moves_across_the_boundary_ends_with_the_lane() {
    // the pocket lane's strip ends at the taper's start, 20 m out; the stop spans it
    let (j, uid) = junction_with_a_beyond(
        |state| {
            let arm = state.arms.iter_mut().find(|a| a.bearing == 0).unwrap();
            let prof = arm.profile(0);
            let x = prof.enter_x[0];
            let lane = prof.pieces.iter().position(|p| p.x_mm <= x && x < p.x_mm + p.width_mm).unwrap();
            arm.stops = vec![end_stop(15_000, 25_000, lane, lane)];
        },
        |_| {},
    );
    let v = j.view();
    let a = v.arms.iter().find(|a| a.uid == uid).unwrap();
    let s = &a.stops[0];
    assert_eq!(reach(a.bearing, s.dwell.as_ref().unwrap()).round(), 20_000.0);
    assert_eq!(reach(a.bearing, s.pad.as_ref().unwrap()).round(), 20_000.0, "the pad is the lane's piece");
}

// ---- the stop checks ---------------------------------------------------------------------

pub(crate) fn check_of(j: &Junction, id: &str) -> crate::junction::model::read_model::Check {
    j.view().checks.into_iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no check {id}"))
}

/// What a check says now, in English.
fn said_of(j: &Junction, id: &str) -> String {
    said_en(&check_of(j, id).detail)
}

/// A four-way whose every arm reads a street of `pieces` (kind id, width, direction: 1 in, 0 out), in `region`, with
/// one stop on the north arm: `make` is given that arm's profile and returns it.
pub(crate) fn stopped(region: usize, pieces: &[(&str, i32, Option<usize>)], make: impl Fn(&Profile) -> crate::street::model::EndStop) -> (Junction, u32) {
    use crate::shared::catalogue::{REGIONS, StreetClass, kind_index};
    use crate::street::model::Piece;
    let pieces: Vec<Piece> =
        pieces.iter().map(|&(id, width_mm, direction)| Piece { kind: kind_index(id).unwrap(), width_mm, direction, variants: Vec::new() }).collect();
    let street = crate::street::model::Street::imported(StreetClass::Local, REGIONS[region].drive_side, &pieces);
    let mut state = Junction::new(0).current().clone();
    for a in &mut state.arms {
        a.section = Some(street.clone());
        a.edge = a.uid;
    }
    let arm = state.arms.iter_mut().find(|a| a.bearing == 0).unwrap();
    arm.stops = vec![make(&arm.profile(region))];
    let uid = arm.uid;
    let named = crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Test".into()));
    (Junction::from_city(named, &state, &state, region).expect("draws"), uid)
}

/// A sidewalk, one leaving lane, `enter` entering lanes and a sidewalk.
fn lanes(enter: usize) -> Vec<(&'static str, i32, Option<usize>)> {
    let mut v = vec![("sidewalk", 3_000, None), ("travel", 3_500, Some(0))];
    v.extend((0..enter).map(|_| ("travel", 3_500, Some(1))));
    v.push(("sidewalk", 3_000, None));
    v
}

pub(crate) fn at_lane(prof: &Profile, lane: usize, near_mm: i32, enters: bool) -> crate::street::model::EndStop {
    use crate::shared::catalogue::Side;
    use crate::street::model::{EndStop, StopKind};
    let piece = (0..prof.pieces.len()).find(|&i| crate::junction::model::stops::lane_of(prof, i) == Some(lane)).expect("a lane");
    EndStop {
        index: 0,
        side: Side::Left,
        near_mm,
        far_mm: near_mm + 12_000,
        kind: StopKind::Curb,
        shelter: false,
        name: None,
        enters,
        lane: Some(piece),
        pad: Vec::new(),
    }
}

/// How far the north arm's works reach: the crossing's far edge.
fn north_reach(j: &Junction) -> i32 {
    let uid = j.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid;
    crate::junction::model::read_model::arm_reaches(j.current(), 0).into_iter().find(|r| r.0 == uid).unwrap().1
}

fn clear_check(near: i32) -> (Junction, crate::junction::model::read_model::Check) {
    let (j, _) = junction_with_stops(|_| {}, |lane, walk| vec![end_stop(near, near + 8_000, lane, walk)]);
    let c = check_of(&j, "stop-clear");
    (j, c)
}

#[test]
fn a_stop_three_metres_from_the_crossing_fails_stop_clear_and_names_the_arm() {
    let (probe, _) = clear_check(30_000);
    let near = north_reach(&probe) + 3_000;
    let (j, c) = clear_check(near);
    assert!(!c.ok);
    let text = said_en(&c.detail);
    assert!(text.contains("Sample Avenue 2 (north)") && text.contains("3.0 m") && text.contains("5.0 m or more") && text.contains("crossing"), "{text}");
    assert!(j.view().arms.iter().find(|a| a.bearing == 0).unwrap().stops[0].bad);
}

#[test]
fn a_stop_five_metres_clear_passes() {
    let (probe, _) = clear_check(30_000);
    let reach = north_reach(&probe);
    let (j, c) = clear_check(reach + 5_000);
    assert!(c.ok, "{}", said_en(&c.detail));
    assert_eq!(j.view().arms.iter().find(|a| a.bearing == 0).unwrap().stops[0].gap_mm, 5_000);
    assert!(!clear_check(reach + 4_999).1.ok, "a millimetre short");
}

#[test]
fn a_stop_inside_the_mouth_fails_and_says_it_reaches_into_the_junction() {
    let (_, c) = clear_check(500);
    assert!(!c.ok);
    let text = said_en(&c.detail);
    assert!(text.contains("reaches into the junction") && !text.contains('-') && !text.contains('\u{2212}'), "{text}");
    let french = crate::shared::said::say_now(&crate::shared::testing::i18n_for(crate::shared::i18n::Locale::FrCa), Units::Metres, &c.detail);
    assert!(french.contains("empiète sur l’intersection") && !french.contains('-'), "{french}");
}

#[test]
fn with_no_crossing_the_stop_is_measured_from_the_mouth() {
    let (j, _) = junction_with_stops(|s| s.arms.iter_mut().for_each(|a| a.crossing = None), |lane, walk| vec![end_stop(6_000, 14_000, lane, walk)]);
    let c = check_of(&j, "stop-clear");
    assert!(!c.ok);
    assert!(said_en(&c.detail).contains("the junction"), "{}", said_en(&c.detail));
}

#[test]
fn a_far_side_stop_is_checked_for_clearance_too() {
    let (j, _) = stopped(0, &lanes(2), |p| at_lane(p, 0, 2_000, false));
    assert!(!check_of(&j, "stop-clear").ok);
    assert!(check_of(&j, "stop-lane").ok);
    assert!(j.view().arms.iter().find(|a| a.bearing == 0).unwrap().stops[0].bad, "the clearance finding alone marks the stop");
}

#[test]
fn a_stop_in_a_through_lane_too_near_the_junction_is_bad() {
    let (j, _) = stopped(0, &lanes(3), |p| at_lane(p, 1, 3_000, true));
    assert!(check_of(&j, "stop-lane").ok && !check_of(&j, "stop-clear").ok);
    assert!(j.view().arms.iter().find(|a| a.bearing == 0).unwrap().stops[0].bad);
}

#[test]
fn a_far_side_stop_is_not_judged_for_lanes() {
    let (j, _) = stopped(0, &lanes(3), |p| at_lane(p, 2, 25_000, false));
    assert!(check_of(&j, "stop-lane").ok);
}

#[test]
fn a_near_side_stop_in_a_right_turn_only_lane_fails_stop_lane() {
    let (j, _) = stopped(0, &lanes(3), |p| at_lane(p, 2, 25_000, true));
    let c = check_of(&j, "stop-lane");
    assert!(!c.ok);
    let text = said_en(&c.detail);
    assert!(text.contains("lane 3") && text.contains("only turns right") && text.contains("(north)"), "{text}");
    assert!(check_of(&j, "stop-clear").ok);
}

#[test]
fn a_near_side_stop_in_a_through_and_right_lane_fails_stop_lane() {
    let (j, _) = stopped(0, &lanes(2), |p| at_lane(p, 1, 25_000, true));
    let c = check_of(&j, "stop-lane");
    assert!(!c.ok);
    let text = said_en(&c.detail);
    assert!(text.contains("lane 2") && text.contains("shared with right turns"), "{text}");
}

#[test]
fn with_traffic_on_the_left_the_curb_side_turn_is_left() {
    use crate::shared::catalogue::{REGIONS, Side};
    let left = REGIONS.iter().position(|r| r.drive_side == Side::Left).unwrap();
    let (j, _) = stopped(left, &lanes(2), |p| {
        let mut s = at_lane(p, 0, 25_000, true);
        s.side = Side::Right;
        s
    });
    let text = said_of(&j, "stop-lane");
    assert!(!check_of(&j, "stop-lane").ok && text.contains("shared with left turns"), "{text}");
    // the lane away from the curb serves through and right, not the curb-side turn
    let (j, _) = stopped(left, &lanes(2), |p| {
        let mut s = at_lane(p, 1, 25_000, true);
        s.side = Side::Right;
        s
    });
    assert!(check_of(&j, "stop-lane").ok);
}

#[test]
fn a_stop_in_a_through_lane_passes() {
    let (j, _) = stopped(0, &lanes(3), |p| at_lane(p, 1, 25_000, true));
    assert!(check_of(&j, "stop-lane").ok);
}

#[test]
fn a_stop_on_a_bus_piece_is_only_checked_for_clearance() {
    // two entering lanes beside the bus piece, so only the bus-piece exclusion keeps the lane check from judging it
    let pieces = [
        ("sidewalk", 3_000, None),
        ("travel", 3_500, Some(0)),
        ("travel", 3_500, Some(1)),
        ("travel", 3_500, Some(1)),
        ("bus", 3_500, Some(1)),
        ("sidewalk", 3_000, None),
    ];
    let bus = |near| {
        move |p: &Profile| {
            let mut s = at_lane(p, 0, near, true);
            s.lane = p.pieces.iter().position(|x| crate::shared::catalogue::KINDS[x.kind].id == "bus");
            s
        }
    };
    let (j, _) = stopped(0, &pieces, bus(25_000));
    let v = j.view();
    let s = &v.arms.iter().find(|a| a.bearing == 0).unwrap().stops[0];
    assert!(s.in_bus_lane && s.lane.is_none());
    assert!(check_of(&j, "stop-lane").ok && check_of(&j, "stop-clear").ok);
    let (j, _) = stopped(0, &pieces, bus(2_000));
    assert!(!check_of(&j, "stop-clear").ok && check_of(&j, "stop-lane").ok);
}

#[test]
fn a_one_lane_approach_cannot_fail_the_lane_check() {
    let (j, _) = stopped(0, &lanes(1), |p| at_lane(p, 0, 25_000, true));
    assert!(check_of(&j, "stop-lane").ok);
}

#[test]
fn a_turbo_or_pedestrian_arm_cannot_fail() {
    let (mut turbo, _) = junction_with_stops(|_| {}, |lane, walk| vec![end_stop(500, 9_000, lane, walk)]);
    assert!(turbo.set_control(ROUNDABOUT) && turbo.set_turbo(Some(0)));
    assert!(check_of(&turbo, "stop-clear").ok && check_of(&turbo, "stop-lane").ok);
    let walk = junction_with_walkways(&[90], &[("sidewalk", 3000), ("terrace", 2000), ("sidewalk", 3000)]);
    let mut state = walk.current().clone();
    state.arms.iter_mut().filter(|a| a.is_pedestrian()).for_each(|a| a.stops = vec![end_stop(500, 9_000, 0, 0)]);
    let named = crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Test".into()));
    let j = Junction::from_city(named, &state, &state, 0).expect("draws");
    assert!(check_of(&j, "stop-clear").ok && check_of(&j, "stop-lane").ok);
}

/// How far each arm of `j` reaches, by uid, as the street page is told.
fn reaches_of(j: &Junction) -> Vec<(u32, i32)> {
    crate::junction::model::read_model::arm_reaches(j.current(), 0)
}

#[test]
fn the_street_page_is_told_no_reach_for_an_arm_the_junction_does_not_judge() {
    // A turbo and a pedestrian arm draw no stops and pass the stop checks, so no arm of a turbo has a reach to be judged against.
    let (mut turbo, _) = junction_with_stops(|_| {}, |lane, walk| vec![end_stop(500, 9_000, lane, walk)]);
    assert!(reaches_of(&turbo).iter().all(|r| r.1 > 0));
    assert!(turbo.set_control(ROUNDABOUT) && turbo.set_turbo(Some(0)));
    assert!(reaches_of(&turbo).iter().all(|r| r.1 == 0), "a turbo: {:?}", reaches_of(&turbo));
    let walk = junction_with_walkways(&[90], &[("sidewalk", 3000), ("terrace", 2000), ("sidewalk", 3000)]);
    let reaches = reaches_of(&walk);
    let (walking, driving): (Vec<_>, Vec<_>) = walk.current().arms.iter().partition(|a| a.is_pedestrian());
    assert!(!walking.is_empty() && !driving.is_empty());
    for a in walking {
        assert_eq!(reaches.iter().find(|r| r.0 == a.uid).unwrap().1, 0, "a pedestrian arm");
    }
    for a in driving {
        assert!(reaches.iter().find(|r| r.0 == a.uid).unwrap().1 > 0, "a street with traffic keeps its reach");
    }
}

#[test]
fn no_stops_two_passing_checks() {
    for sample in 0..JUNCTION_SAMPLES.len() {
        let v = Junction::new(sample).view();
        let ids: Vec<&str> = v.checks.iter().map(|c| c.id).collect();
        let at = ids.iter().position(|&i| i == "transit").unwrap();
        assert_eq!(ids[at + 1..at + 3], ["stop-clear", "stop-lane"], "sample {sample}");
        for (id, said) in [("stop-clear", "Every bus stop stands clear of the junction."), ("stop-lane", "No bus stop traps a bus in a turning lane.")] {
            let c = v.checks.iter().find(|c| c.id == id).unwrap();
            assert!(c.ok && c.amount_mm == 0, "{id}");
            assert_eq!(said_en(&c.detail), said, "sample {sample}");
        }
    }
}

#[test]
fn a_stop_measure_and_a_street_stop_on_one_side_are_said_in_transit() {
    let twice = |side: crate::shared::catalogue::Side| {
        let (mut j, _) = junction_with_stops(
            |_| {},
            |lane, walk| {
                let mut s = end_stop(25_000, 33_000, lane, walk);
                s.side = side;
                vec![s]
            },
        );
        let uid = j.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid;
        assert!(j.set_stop(uid, STOP_PLATFORM));
        said_of(&j, "transit")
    };
    let both = twice(crate::shared::catalogue::Side::Left);
    assert!(both.contains("already has a stop here"), "{both}");
    assert!(both.contains("keep the signal-protected on-street platform or the street\u{2019}s stop"), "the measure mid-sentence, in lower case: {both}");
    assert!(!twice(crate::shared::catalogue::Side::Right).contains("already has a stop here"), "the other kerb");
}

#[test]
fn the_stop_findings_are_said_in_french_with_the_oqlf_spacing() {
    let fr =
        |s: &crate::shared::said::Said| crate::shared::said::say_now(&crate::shared::testing::i18n_for(crate::shared::i18n::Locale::FrCa), Units::Metres, s);
    let (probe, _) = stopped(0, &lanes(3), |p| at_lane(p, 2, 30_000, true));
    let reach = north_reach(&probe);
    let (j, _) = stopped(0, &lanes(3), |p| at_lane(p, 2, reach + 3_000, true));
    let (clear, lane) = (check_of(&j, "stop-clear"), check_of(&j, "stop-lane"));
    assert!(!clear.ok && !lane.ok);
    let (clear, lane) = (fr(&clear.detail), fr(&lane.detail));
    assert!(clear.contains("du passage pour piétons; il faut 5,0\u{a0}m ou plus."), "{clear}");
    assert!(lane.contains("qui ne permet que de tourner à droite\u{a0}: un autobus"), "{lane}");
}

#[test]
fn a_turn_only_lane_on_an_arm_with_no_through_movement_does_not_fail() {
    use crate::shared::catalogue::{REGIONS, StreetClass, kind_index};
    use crate::street::model::Piece;
    let mut state = Junction::new(1).current().clone();
    let i = (0..state.arms.len()).find(|&i| classes_of(&state.arms, i) & THROUGH == 0).expect("the stem of a T has no through movement");
    let pieces: Vec<Piece> =
        lanes(3).iter().map(|&(id, width_mm, direction)| Piece { kind: kind_index(id).unwrap(), width_mm, direction, variants: Vec::new() }).collect();
    let arm = &mut state.arms[i];
    arm.section = Some(crate::street::model::Street::imported(StreetClass::Local, REGIONS[0].drive_side, &pieces));
    arm.stops = vec![at_lane(&arm.profile(0), 2, 25_000, true)];
    let named = crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Test".into()));
    let j = Junction::from_city(named, &state, &state, 0).expect("draws");
    let v = j.view();
    let a = &v.arms[i];
    assert_eq!(a.lanes[2].uses & THROUGH, 0);
    assert_eq!(a.lanes[2].uses, RIGHT, "a lane that only turns right");
    assert!(check_of(&j, "stop-lane").ok, "there is no through movement for the bus to go on to");
}

#[test]
fn a_stops_side_is_said_as_seen_from_the_centre_and_the_double_stop_problem_reads_in_french() {
    use crate::shared::i18n::{Args, Locale};
    let say = |locale, key| crate::shared::testing::i18n_for(locale).tr_now(key, &Args::new());
    assert_eq!(say(Locale::En, "jn-side-left"), "on the left as seen from the centre");
    assert_eq!(say(Locale::En, "jn-side-right"), "on the right as seen from the centre");
    assert_eq!(say(Locale::FrCa, "jn-side-left"), "à gauche vu du centre");
    assert_eq!(say(Locale::FrCa, "jn-side-right"), "à droite vu du centre");
    let (mut j, _) = junction_with_stops(|_| {}, |lane, walk| vec![end_stop(25_000, 33_000, lane, walk)]);
    let uid = j.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid;
    assert!(j.set_stop(uid, STOP_PLATFORM));
    let text = crate::shared::testing::fr(&check_of(&j, "transit").detail);
    assert!(text.contains("gardez soit la mesure (quai sur rue protégé par des feux), soit l\u{2019}arrêt de la rue"), "{text}");
}

// ---- curbside uses on an arm ----

/// A sample junction whose north arm has the curbside uses `make` builds from the index of that arm's parking piece
/// (or its first sidewalk when it has none), and that arm's uid.
pub(crate) fn junction_with_uses(make: impl Fn(usize) -> Vec<crate::street::model::EndUse>) -> (Junction, u32) {
    let mut state = Junction::new(0).current().clone();
    let arm = state.arms.iter_mut().find(|a| a.bearing == 0).unwrap();
    let prof = arm.profile(0);
    let piece = prof.pieces.iter().position(|p| crate::shared::catalogue::KINDS[p.kind].id == "parking").unwrap_or(0);
    arm.curb_near = make(piece);
    let uid = arm.uid;
    let named = crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Test".into()));
    (Junction::from_city(named, &state, &state, 0).expect("draws"), uid)
}

pub(crate) fn end_use(near_mm: i32, use_: crate::street::model::Use, piece: usize) -> crate::street::model::EndUse {
    crate::street::model::EndUse { index: 0, side: crate::shared::catalogue::Side::Right, use_, near_mm, far_mm: near_mm + 6_000, piece: Some(piece) }
}

#[test]
fn an_arm_draws_the_curbside_uses_its_street_has() {
    use crate::street::model::Use;
    let (j, uid) = junction_with_uses(|p| vec![end_use(25_000, Use::Tree, p)]);
    let v = j.view();
    let a = v.arms.iter().find(|a| a.uid == uid).unwrap();
    assert_eq!(a.curb_uses.len(), 1);
    let u = &a.curb_uses[0];
    assert!(u.poly.is_some());
    assert_eq!((u.near_mm, u.material), (25_000, "trees"));
    assert!(v.arms.iter().filter(|x| x.uid != uid).all(|x| x.curb_uses.is_empty()));
}

#[test]
fn an_arm_without_uses_sends_none() {
    let v = Junction::new(0).view();
    assert!(v.arms.iter().all(|a| a.curb_uses.is_empty()));
    assert!(!serde_json::to_string(&v.arms[0]).unwrap().contains("curb_uses"));
}

fn near_check(near: i32, use_: crate::street::model::Use) -> (Junction, crate::junction::model::read_model::Check) {
    let (j, _) = junction_with_uses(|p| vec![end_use(near, use_, p)]);
    let c = check_of(&j, "curb-near");
    (j, c)
}

#[test]
fn parking_three_metres_past_the_crossing_fails_curb_near_and_names_the_arm() {
    use crate::street::model::Use;
    let (probe, _) = near_check(30_000, Use::Parking);
    let near = north_reach(&probe) + 3_000;
    let (j, c) = near_check(near, Use::Parking);
    assert!(!c.ok);
    let text = said_en(&c.detail);
    assert!(text.contains("Sample Avenue 2 (north)") && text.contains("3.0 m") && text.contains("5.0 m or more") && text.contains("crossing"), "{text}");
    assert!(j.view().arms.iter().find(|a| a.bearing == 0).unwrap().curb_uses[0].bad);
}

#[test]
fn parking_five_metres_clear_passes_and_a_millimetre_short_fails() {
    use crate::street::model::Use;
    let (probe, _) = near_check(30_000, Use::Parking);
    let reach = north_reach(&probe);
    assert!(near_check(reach + 5_000, Use::Parking).1.ok);
    assert!(!near_check(reach + 4_999, Use::Parking).1.ok);
    assert!(!near_check(reach + 5_000, Use::Loading).0.view().arms.is_empty());
    assert!(!near_check(reach + 4_999, Use::Loading).1.ok, "loading is held to it too");
}

/// A profile that keeps parking, loading and stops 8 m clear of the junction, held for the rest of the test.
fn eight_metres_clear() -> crate::standards::model::Restore {
    let mut s = crate::standards::model::Standards { curb_crossing_clearance_mm: 8_000, ..Default::default() };
    s.stops.junction_clear_mm = 8_000;
    crate::standards::model::activate_for_test("Clear", s)
}

#[test]
fn curb_near_follows_the_profile_clearance_and_names_its_figure() {
    use crate::street::model::Use;
    let (probe, _) = near_check(30_000, Use::Parking);
    let reach = north_reach(&probe);
    let (_, built_in) = near_check(reach + 6_000, Use::Parking);
    assert!(built_in.ok && built_in.profile_figures.is_empty(), "6 m clears the built-in 5 m");
    let _profile = eight_metres_clear();
    let (j, c) = near_check(reach + 6_000, Use::Parking);
    assert!(!c.ok);
    let text = said_en(&c.detail);
    assert!(text.contains("6.0 m") && text.contains("8.0 m or more"), "the profile's figure, not 5 m: {text}");
    assert_eq!(c.profile_figures, ["crossing-clearance"]);
    assert!(j.view().arms.iter().find(|a| a.bearing == 0).unwrap().curb_uses[0].bad);
    assert!(near_check(reach + 8_000, Use::Parking).1.ok);
    let passing = check_of(&Junction::new(0), "curb-near");
    assert_eq!(said_en(&passing.detail), "No parking or loading stands within 8.0 m of a crossing.");
}

#[test]
fn stop_clear_follows_the_profile_clearance_and_names_its_figure() {
    let (probe, _) = clear_check(30_000);
    let reach = north_reach(&probe);
    let (_, built_in) = clear_check(reach + 6_000);
    assert!(built_in.ok && built_in.profile_figures.is_empty());
    let _profile = eight_metres_clear();
    let (_, c) = clear_check(reach + 6_000);
    assert!(!c.ok);
    let text = said_en(&c.detail);
    assert!(text.contains("6.0 m") && text.contains("8.0 m or more"), "{text}");
    assert_eq!(c.profile_figures, ["stop-junction-clear"]);
    assert!(clear_check(reach + 8_000).1.ok);
}

#[test]
fn a_check_the_profile_sets_says_so_in_its_source_note_and_the_others_do_not() {
    use crate::street::model::Use;
    let (probe, _) = near_check(30_000, Use::Parking);
    let reach = north_reach(&probe);
    let _profile = eight_metres_clear();
    let (j, _) = junction_with_uses(|p| vec![end_use(reach + 6_000, Use::Parking, p)]);
    let s = JunctionVm::new(crate::shared::ports::test_ports().0, crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), j, None);
    let h = html(|| view! { <notes::Checks vm=s.clone()/> }.into_any());
    let item = |label: &str| {
        let at = h.find(label).unwrap_or_else(|| panic!("{label} in {h}"));
        let start = h[..at].rfind("<li").unwrap();
        h[start..start + h[start..].find("</li>").unwrap()].to_string()
    };
    assert!(item("Curbside clear of crossings").contains("Source: set by the standards profile"), "{}", item("Curbside clear of crossings"));
    assert!(item("Crossing distance").contains("Source: named, figures not checked"), "a figure no profile sets: {}", item("Crossing distance"));
}

#[test]
fn the_checks_say_which_standard_is_in_force() {
    let owner = Owner::new();
    owner.set();
    let s = shared(0);
    let row = || html(|| view! { <notes::ChecksStandard vm=s.clone()/> }.into_any());
    assert!(row().contains("The checks use the built-in standards."), "{}", row());
    let _profile = eight_metres_clear();
    assert!(row().contains("The checks use the standard \"Clear\"."), "{}", row());
    let tray = html(|| view! { <notes_tray::JunctionNotes vm=s.clone() chosen=crate::shell::tray::chosen_tab()/> }.into_any());
    let (lead, list) = (tray.find(r#"id="checks-standard""#).expect("a slot for it"), tray.find(r#"id="checks""#).unwrap());
    assert!(lead < list, "said before the checks it is about");
}

#[test]
fn opening_the_junction_page_puts_the_stored_profile_in_force() {
    /// Puts the sync's hub back however the test ends.
    struct HubReset;
    impl Drop for HubReset {
        fn drop(&mut self) {
            crate::sync::hub::reset();
        }
    }
    crate::sync::hub::reset();
    let _hub = HubReset;
    let _restore = crate::standards::model::Restore;
    let t = crate::shared::ports::test_ports_full();
    assert_eq!(crate::project::ProjectStore::new(t.ports.storage.clone()).create("P").unwrap().id, "p1");
    // A project from before CLM-113: it follows the browser's chosen profile.
    t.storage.forget("cityloom-project-standards@p1");
    let profiles = crate::standards::store::StandardsStore::new(t.ports.storage.clone());
    let id = profiles.create("Clear").unwrap();
    assert!(profiles.select(Some(&id)).is_ok());
    crate::standards::model::set_active(None);
    *t.page.path.borrow_mut() = "/intersection.html?junction=999&project=p1".into();
    let _ = crate::open_junction_in(t.ports.clone(), 999);
    assert_eq!(crate::standards::model::active_name(), Some(crate::shared::said::Arg::Text("Clear".into())), "in force before any junction is read");
}

#[test]
fn parking_that_reaches_the_crossing_says_so() {
    use crate::street::model::Use;
    let (probe, _) = near_check(30_000, Use::Parking);
    let (_, c) = near_check(north_reach(&probe) - 500, Use::Parking);
    assert!(!c.ok);
    assert!(said_en(&c.detail).contains("reaches the crossing"), "{}", said_en(&c.detail));
}

#[test]
fn a_tree_beside_the_crossing_is_not_held_to_the_clearance() {
    use crate::street::model::Use;
    let (probe, _) = near_check(30_000, Use::Parking);
    let (j, c) = near_check(north_reach(&probe) + 1_000, Use::Tree);
    assert!(c.ok, "{}", said_en(&c.detail));
    assert!(!j.view().arms.iter().find(|a| a.bearing == 0).unwrap().curb_uses[0].bad);
}

#[test]
fn no_uses_one_passing_check() {
    for sample in 0..JUNCTION_SAMPLES.len() {
        let v = Junction::new(sample).view();
        let c = v.checks.iter().find(|c| c.id == "curb-near").expect("the check is always listed");
        assert!(c.ok && c.amount_mm == 0, "sample {sample}");
        assert_eq!(said_en(&c.detail), "No parking or loading stands within 5.0 m of a crossing.", "sample {sample}");
    }
}

#[test]
fn a_pedestrian_arm_draws_and_judges_no_uses() {
    use crate::street::model::Use;
    let mut state = Junction::new(0).current().clone();
    state.arms.iter_mut().filter(|a| a.is_pedestrian()).for_each(|a| a.curb_near = vec![end_use(500, Use::Parking, 0)]);
    let named = crate::shared::said::Said::new("city-name").with("name", crate::shared::said::Arg::Text("Test".into()));
    let v = Junction::from_city(named, &state, &state, 0).unwrap().view();
    assert!(v.arms.iter().all(|a| a.curb_uses.is_empty() || !a.pedestrian));
}

#[test]
fn the_selected_arm_names_its_curbside_uses() {
    use crate::street::model::Use;
    let (mut j, uid) = junction_with_uses(|p| vec![end_use(25_000, Use::Patio, p)]);
    j.select(Target::Arm(uid));
    let v = j.view();
    let text =
        crate::junction::vm::text::selection_text(&v, &crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), crate::shared::units::Units::Metres)
            .unwrap();
    assert!(text.contains("Patio") && text.contains("25.0 m from the centre"), "{text}");
}

#[test]
fn a_curbside_rain_garden_on_an_arm_brings_its_pattern_and_no_other_drawing_does() {
    use crate::street::model::Use;
    let draw = |j: &Junction| {
        crate::junction::view::iso::iso_svg(
            &j.view(),
            &crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En),
            1000.0,
            1000.0,
            crate::shared::units::Units::Metres,
        )
        .markup
    };
    let (j, _) = junction_with_uses(|p| vec![end_use(25_000, Use::RainGarden, p)]);
    let with = draw(&j);
    assert!(with.contains("mat-rain_garden") && with.contains("id=\"iso-m-rain_garden\""), "the rain garden is filled with its own texture");
    let (j, _) = junction_with_uses(|p| vec![end_use(25_000, Use::Tree, p)]);
    assert!(!draw(&j).contains("iso-m-rain_garden"));
    assert!(!draw(&Junction::new(0)).contains("iso-m-rain_garden"));
}

// ---- the flat figure of the 2.5D --------------------------------------------------------

fn figure_in_box(f: &cityloom_report::Figure, w: f32, h: f32) -> bool {
    use cityloom_report::Item;
    let eps = 0.01;
    f.items.iter().all(|i| match i {
        Item::Poly { pts, .. } | Item::Line { pts, .. } => pts.iter().all(|p| p.0 >= -eps && p.0 <= w + eps && p.1 >= -eps && p.1 <= h + eps),
        Item::Text { .. } => true,
    })
}

#[test]
fn the_junction_figure_has_polygons_inside_its_box() {
    use cityloom_report::Item;
    let f = crate::junction::view::figure::figure(
        &Junction::new(0).view(),
        &crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En),
        Units::Metres,
        252.0,
        200.0,
    );
    assert!(f.items.iter().any(|i| matches!(i, Item::Poly { .. })), "{} {} {}", f.items.len(), f.omitted, f.width);
    // Nothing is the grey of a class the figure does not know (a press target or a casing would be): a junction with
    // arms and lanes, a lane selected.
    let mut j = Junction::new(0);
    let a = j.view().arms[0].uid;
    j.select(Target::Lane(a, 0));
    let f = crate::junction::view::figure::figure(&j.view(), &crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), Units::Metres, 252.0, 200.0);
    let grey = cityloom_report::Rgb(0x9a, 0xa4, 0xb0);
    assert!(f.items.len() > 20);
    assert!(f.items.iter().all(|i| !matches!(i, Item::Poly { fill, .. } if *fill == grey)), "a grey polygon");
    assert!(figure_in_box(&f, 252.0, 200.0), "{f:?}");
}

#[test]
fn a_pedestrian_arm_junction_draws() {
    let walk = junction_with_walkways(&[90], &[("sidewalk", 3000), ("terrace", 2000), ("sidewalk", 3000)]);
    let f =
        crate::junction::view::figure::figure(&walk.view(), &crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), Units::Metres, 252.0, 200.0);
    assert!(!f.items.is_empty() && figure_in_box(&f, 252.0, 200.0));
}

#[test]
fn the_junction_alt_text_names_what_is_drawn() {
    use crate::shared::i18n::Locale;
    let v = Junction::new(0).view();
    let (en, fr) = (
        crate::junction::view::figure::alt(&v, &crate::shared::testing::i18n_for(Locale::En)),
        crate::junction::view::figure::alt(&v, &crate::shared::testing::i18n_for(Locale::FrCa)),
    );
    assert!(!en.is_empty() && en != fr, "{en} / {fr}");
}

#[test]
fn the_junction_figure_keeps_street_names_only_each_on_a_white_label() {
    use crate::shared::i18n::Locale;
    use cityloom_report::Item;
    let f = crate::junction::view::figure::figure(&Junction::new(0).view(), &crate::shared::testing::i18n_for(Locale::FrCa), Units::Metres, 246.0, 190.0);
    let words: Vec<&String> = f.items.iter().filter_map(|i| if let Item::Text { text, .. } = i { Some(text) } else { None }).collect();
    assert!(!words.is_empty() && words.iter().all(|w| w.starts_with("Sample")), "{words:?}");
    let labels = f.items.iter().filter(|i| matches!(i, Item::Poly { fill, .. } if *fill == crate::shared::flat::LABEL_BACKGROUND)).count();
    assert_eq!(labels, words.len());
}

#[test]
fn the_junction_figure_is_fitted_to_what_is_drawn_and_its_words_are_whole_and_apart() {
    use crate::shared::i18n::Locale;
    use cityloom_report::Item;
    let (bw, bh) = (246.0_f32, 190.0_f32);
    let j = Junction::new(0);
    for locale in [Locale::En, Locale::FrCa] {
        let f = crate::junction::view::figure::figure(&j.view(), &crate::shared::testing::i18n_for(locale), Units::Metres, bw, bh);
        // It uses the box: the larger dimension, relative to the box's, is at least 60%.
        assert!((f.width / bw).max(f.height / bh) >= 0.6, "{} x {}", f.width, f.height);
        assert!(f.width <= bw + 0.01 && f.height <= bh + 0.01, "{} x {}", f.width, f.height);
        let boxes: Vec<(f32, f32, f32, f32)> = f
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Text { at, size, text, .. } => Some((at.0, at.1 - size * 0.8, at.0 + text.chars().count() as f32 * size * 0.6, at.1 + size * 0.25)),
                _ => None,
            })
            .collect();
        assert!(!boxes.is_empty());
        for b in &boxes {
            assert!(b.0 >= -0.01 && b.1 >= -0.01 && b.2 <= f.width + 0.01 && b.3 <= f.height + 0.01, "{b:?} leaves {} x {}", f.width, f.height);
        }
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                assert!(!(a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3), "{a:?} overprints {b:?}");
            }
        }
    }
}

#[test]
fn the_checks_list_what_fails_first_and_fold_what_passes_until_asked() {
    let s = shared(0);
    let north = arm(&s, 0);
    assert!(s.toggle_phase_walk(0, north)); // people walk across the north side while its traffic moves: movements meet
    let h = html(|| view! { <notes::Checks vm=s.clone()/> }.into_any());
    let rows: Vec<&str> = h.split("<li ").skip(1).collect();
    let failing = rows.iter().filter(|r| r.contains(r#"class="bad""#)).count();
    assert!(failing > 0 && failing < rows.len(), "some fail and some pass: {h}");
    assert!(rows[..failing].iter().all(|r| r.contains(r#"class="bad""#)), "every failure before every pass: {h}");
    assert!(rows[failing..].iter().all(|r| r[..r.find('>').unwrap()].contains("hidden")), "passes folded: {h}");
    let passing = rows.len() - failing;
    let toggle = html(|| view! { <notes::PassingChecks vm=s.clone()/> }.into_any());
    assert!(toggle.contains(&format!("Show the {passing} passing check")), "{toggle}");
    s.passes().toggle();
    assert!(!html(|| view! { <notes::Checks vm=s.clone()/> }.into_any()).contains(" hidden"));
}

#[test]
fn the_checks_tab_puts_the_checks_first_and_the_goal_and_its_measures_in_a_column_beside_them() {
    let s = shared(0);
    let page = html(|| view! { <notes_tray::JunctionNotes vm=s.clone() chosen=crate::shell::tray::chosen_tab()/> }.into_any());
    let panel = &page[page.find(r#"id="t-checks-panel""#).unwrap()..page.find(r#"id="t-changes-panel""#).unwrap()];
    let at = |s: &str| panel.find(s).unwrap_or_else(|| panic!("{s}: {panel}"));
    assert!(at(r#"class="checks-split""#) < at(r#"id="h-checks""#) && at(r#"id="checks""#) < at(r#"id="checks-fold-slot""#), "{panel}");
    assert!(at(r#"id="checks-fold-slot""#) < at(r#"class="checks-side""#) && at(r#"class="checks-side""#) < at(r#"id="h-goal""#), "{panel}");
    assert!(at(r#"id="h-goal""#) < at(r#"id="h-atlas""#), "{panel}");
}

#[test]
fn choosing_a_goal_marks_the_checks_that_bear_on_it_and_leaves_the_junction_as_it_was() {
    use crate::shared::goals::Goal;
    let s = shared(0);
    let before = serde_json::to_string(&*s.view_now()).unwrap();
    s.goal().set(Some(Goal::SchoolRoute));
    let marked = html(|| view! { <notes::Checks vm=s.clone()/> }.into_any());
    assert!(marked.contains("goal-mark"), "{marked}");
    let guide = html(|| view! { <notes::GoalGuide vm=s.clone()/> }.into_any());
    assert!(guide.contains("Bus Bulbs") || guide.contains("Transit Modal Filter"), "{guide}");
    s.goal().set(None);
    assert_eq!(serde_json::to_string(&*s.view_now()).unwrap(), before);
    assert!(!html(|| view! { <notes::Checks vm=s.clone()/> }.into_any()).contains("goal-mark"));
}

#[test]
fn the_current_step_of_the_junction_s_path_is_drawn_as_the_street_s_is() {
    use crate::junction::model::SIGNAL;
    let s = shared(0);
    s.edit(|j| j.set_control(SIGNAL));
    s.show_plan();
    let h = panel(&s);
    assert!(h.contains(r#"class="path-here""#), "the street page's current step, with its focus outline: {h}");
}

// ---- the junction's scenarios ---------------------------------------------------------------

/// A junction of the sample city, bound to it, so that it keeps scenarios.
fn city_junction() -> Rc<JunctionVm> {
    let (ports, ..) = crate::shared::ports::test_ports();
    let store = crate::city::store::CityStore::sample(ports.storage.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let junction = store.open().junction_editor(node, 0).unwrap();
    let binding = Rc::new(crate::city::binding::CityBinding::junction(store, node));
    JunctionVm::new(ports, crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), junction, Some(binding))
}

fn scenarios_drawn(s: &Rc<JunctionVm>) -> String {
    let s = s.clone();
    html(move || view! { <page::Scenarios vm=s/> }.into_any())
}

#[test]
fn the_junction_s_scenarios_are_a_labelled_menu_and_a_name_field_with_its_refusal() {
    use crate::shared::scenarios::ScenarioHost;
    let owner = Owner::new();
    owner.set();
    let s = city_junction();
    let h = scenarios_drawn(&s);
    assert!(
        h.contains(r#"<label for="scenario-pick">Design shown</label>"#) && h.contains(r#"<option value="">Baseline (what the map shows)</option>"#),
        "{h}"
    );
    assert!(button_tag(&h, "scenario-delete").contains("disabled"), "{h}");
    assert!(s.create_scenario("Raised"));
    assert!(!s.create_scenario("raised"));
    let h = scenarios_drawn(&s);
    assert!(h.contains(">Raised</option>") && h.contains("Scenario “Raised”: edits change this scenario only."), "{h}");
    assert!(h.contains(r#"aria-invalid="true""#) && h.contains("Another scenario is already called “raised”."), "{h}");
    assert!(!button_tag(&h, "scenario-delete").contains("disabled"));
    assert!(!scenarios_drawn(&shared(0)).contains("scenario"), "a sample junction keeps none");
}

/// A junction of the sample city kept in `storage`, bound to it, so that it keeps scenarios.
fn junction_in(storage: Rc<dyn crate::shared::ports::Storage>) -> (Rc<JunctionVm>, u32) {
    let (ports, ..) = crate::shared::ports::test_ports();
    let store = crate::city::store::CityStore::sample(storage.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let junction = store.open().junction_editor(node, 0).unwrap();
    let binding = Rc::new(crate::city::binding::CityBinding::junction(store, node));
    (
        JunctionVm::new(
            crate::shared::ports::Ports { storage, ..ports },
            crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En),
            junction,
            Some(binding),
        ),
        node,
    )
}

#[test]
fn the_junction_s_compare_link_names_the_junction_and_the_design_shown_and_keeps_read_only() {
    use crate::shared::ports::Storage;
    use crate::shared::scenarios::ScenarioHost;
    use crate::shared::scoped::ScopedStorage;
    let owner = Owner::new();
    owner.set();
    let (ports, ..) = crate::shared::ports::test_ports();
    let base = ports.storage.clone();
    let editable: Rc<dyn Storage> = Rc::new(ScopedStorage::new(base.clone(), "p1"));
    let (s, node) = junction_in(editable);
    assert!(!scenarios_drawn(&s).contains("scenario-compare"));
    assert!(s.create_scenario("Raised"));
    let h = scenarios_drawn(&s);
    assert!(h.contains(&format!(r#"id="scenario-compare" href="compare.html?junction={node}&amp;b=1&amp;project=p1" class="btn btn--outline""#)), "{h}");
    assert!(s.switch_scenario(None));
    assert!(scenarios_drawn(&s).contains(&format!(r#"href="compare.html?junction={node}&amp;project=p1""#)));
    // the same project opened read-only: the link keeps view=1 and is outside the lock
    let read_only: Rc<dyn Storage> = Rc::new(ScopedStorage::new(base, "p1").only_to_read());
    let (s, _) = junction_in(read_only);
    assert_eq!(s.compare_href().as_deref(), Some(format!("compare.html?junction={node}&project=p1&view=1").as_str()));
    let h = scenarios_drawn(&s);
    let locked = h.find(r#"<fieldset disabled class="read-only-controls""#).expect("locked");
    assert!(h.find(r#"id="scenario-compare""#).expect("the link is offered") < locked, "{h}");
}

// ---- the comparison page's junction half --------------------------------------------------

#[test]
fn compare_draws_an_iso_for_each_design_and_the_summary() {
    use crate::junction::vm::compare::JunctionCompareVm;
    let (ports, ..) = crate::shared::ports::test_ports();
    let store = crate::city::store::CityStore::sample(ports.storage.clone());
    let node = store.open().view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let binding = Rc::new(crate::city::binding::CityBinding::junction(store, node));
    let vm = JunctionCompareVm::new(ports, crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), binding).unwrap();
    let h = html(move || view! { <crate::junction::view::compare::JunctionCompare vm=vm/> }.into_any());
    assert_eq!(count(&h, "class=\"compare-iso\""), 2, "{h}");
    assert_eq!(count(&h, "class=\"eye-frame\""), 2, "the two at eye level: {h}");
    assert_eq!(count(&h, "role=\"img\""), 4, "{h}");
    assert_eq!(count(&h, "<svg"), 4, "{h}");
    assert!(!h.contains("aria-label=\"\""), "{h}");
    assert_eq!(count(&h, "aria-label=\""), 4, "{h}");
    assert!(h.contains("What differs in B"), "{h}");
}

// ---- the junction at eye level (CLM-118) --------------------------------------------------

fn eye_html(s: &Rc<JunctionVm>) -> String {
    let w = crate::junction::vm::watch::Watch::new(s.clone());
    let designs = move || ["Before", "After"].map(str::to_string).into_iter().zip(w.eye_designs()).collect();
    html(|| view! { <crate::junction::view::eye::EyeLevel i18n=s.i18n().clone() designs=designs units=|| Units::Metres/> }.into_any())
}

#[test]
fn the_eye_level_button_opens_a_dialog_that_is_empty_until_then_read_only_or_not() {
    for s in [read_only_junction(0), city_junction()] {
        let h = html(|| view! { <crate::junction::view::eye::JunctionEye vm=s.clone()/> }.into_any());
        assert!(h.contains("id=\"eye-btn\"") && h.contains("aria-haspopup=\"dialog\""), "{h}");
        assert!(!h.contains("eye-picture") && !h.contains("eye-corner"), "nothing is drawn while it is closed: {h}");
    }
}

#[test]
fn a_junction_of_the_city_is_seen_before_and_after_from_one_corner_with_words_for_each() {
    let s = city_junction();
    let across = crate::junction::vm::eye::chosen(&s.eye_designs(), None, None).unwrap().across;
    s.apply(|j| j.set_crossing(across, false));
    let h = eye_html(&s);
    assert_eq!((count(&h, "<figcaption>"), count(&h, "eye-sky"), count(&h, "class=\"eye-words\"")), (2, 2, 2), "{h}");
    assert_eq!((count(&h, "The crossing of "), count(&h, "No crossing of ")), (1, 1), "{h}");
    assert_eq!(count(&h, "<select"), 2, "{h}");
}

#[test]
fn a_junction_with_no_crossing_says_there_is_nothing_to_look_across() {
    let s = shared(0);
    for a in s.view_now().arms.iter().filter(|a| a.crossing.is_some()) {
        s.apply(|j| j.set_crossing(a.uid, false));
    }
    assert_eq!(s.eye_designs().len(), 1, "a junction of no city has no Before");
    let h = eye_html(&s);
    assert!(h.contains("This junction has no crossing to look across.") && !h.contains("eye-picture"), "{h}");
    // The menus are hidden, which the class's own `display` would otherwise undo.
    assert!(h.contains("hidden class=\"eye-controls\""), "{h}");
    assert!(crate::shared::contrast::editor_css().contains(".eye-controls[hidden] {\n  display: none;"));
}

// ---- vehicle actuation (CLM-12) ---------------------------------------------------------------------------------------

/// The `#signal-actuation` section of the plan's level, as far as the end of the panel.
fn actuation_of(h: &str) -> &str {
    &h[h.find(r#"id="signal-actuation""#).expect("a section for vehicle actuation")..]
}

/// The `<input>` tag of the element with id `id` in `h`.
fn input_tag<'a>(h: &'a str, id: &str) -> &'a str {
    let at = h.find(&format!(r#"id="{id}""#)).unwrap_or_else(|| panic!("{id}: {h}"));
    &h[h[..at].rfind("<input").unwrap()..at + h[at..].find('>').unwrap()]
}

/// The tag of the element with id `id` in `h`, whatever the element.
fn tag_of<'a>(h: &'a str, id: &str) -> &'a str {
    let at = h.find(&format!(r#"id="{id}""#)).unwrap_or_else(|| panic!("{id}: {h}"));
    &h[h[..at].rfind('<').unwrap()..at + h[at..].find('>').unwrap()]
}

/// Whether the option with id `id` is the chosen one of its group, a native radio or a radio button.
fn option_chosen(h: &str, id: &str) -> bool {
    let tag = tag_of(h, id);
    tag.contains(r#"aria-checked="true""#) || tag.replace("aria-checked", "").contains("checked")
}

#[test]
fn the_plan_offers_each_street_with_a_phase_recall_or_actuated_and_shows_the_placeholder_figures() {
    let s = shared(0);
    s.show_plan();
    let h = panel(&s);
    let act = actuation_of(&h);
    assert!(fold_of(&h, "jn-fold-actuation").contains("Vehicle actuation"), "{h}");
    assert!(act.contains("a minimum green of 7 s, a gap of 3 s, a maximum green of 45 s and 300 vehicles an hour"), "{act}");
    let streets = s.view_now().signal.as_ref().unwrap().actuation.streets.clone();
    assert_eq!(streets.len(), 4, "every street with a phase of its own");
    for st in &streets {
        let u = st.uid;
        // A radio group per street, named by its heading and described by what its mode does.
        let tag = tag_of(act, &format!("act-mode-{u}"));
        for attr in [r#"role="radiogroup""#, &format!(r#"aria-labelledby="act-mode-h-{u}""#), &format!(r#"aria-describedby="act-status-{u}""#)] {
            assert!(tag.contains(attr), "{attr}: {tag}");
        }
        assert!(option_chosen(act, &format!("act-mode-{u}-recall")), "on recall to begin with");
        assert!(!option_chosen(act, &format!("act-mode-{u}-actuated")));
    }
    assert_eq!(act.matches("Phase on recall: runs every cycle at its green").count(), 4);
    assert!(act.contains(r#"id="actuation-none""#) && !act.contains(r#"id="actuation-phases""#) && !act.contains("act-min-"));
    // Actuated: its trigger and bounds, the four settings with steppers, what its phase did, and the two tables.
    let n = arm(&s, 0);
    assert!(s.set_actuated(n, true));
    let h = panel(&s);
    let act = actuation_of(&h);
    assert!(option_chosen(act, &format!("act-mode-{n}-actuated")));
    assert!(act.contains("vehicles detected on its approach call its phase"), "{act}");
    assert!(act.contains("Its green runs at least 7 s, each vehicle holds it 3 s more, up to 45 s."), "{act}");
    for (field, label, value, range) in [
        ("min", "Minimum green", "7", "5 to 30 s (placeholder bound)"),
        ("gap", "Gap", "3", "1 to 10 s (placeholder bound)"),
        ("max", "Maximum green", "45", "10 to 120 s (placeholder bound)"),
        ("rate", "Vehicles an hour", "300", "0 to 1800 vehicles an hour (placeholder bound)"),
    ] {
        assert!(act.contains(&format!(r#"<label for="act-{field}-{n}">{label}</label>"#)), "{field}: {act}");
        let tag = input_tag(act, &format!("act-{field}-{n}"));
        assert!(tag.contains(&format!(r#"value="{value}""#)) && tag.contains(&format!(r#"aria-describedby="act-{field}-range-{n}""#)), "{tag}");
        assert!(act.contains(&format!(r#"id="act-{field}-range-{n}" class="insp-range">{range}"#)), "{field}: {act}");
        assert!(act.contains(&format!(r#"id="act-{field}-{n}-less""#)) && act.contains(&format!(r#"id="act-{field}-{n}-more""#)), "{field}");
    }
    assert!(act.contains(r#"aria-label="Minimum green, 1 less""#) && act.contains(r#"aria-label="Vehicles an hour, 10 more""#), "{act}");
    assert!(act.contains(&format!(r#"id="act-effect-{n}" class="insp-range">In the hour its green was given "#)), "{act}");
    assert!(!act.contains(r#"id="actuation-none""#));
    // Each table scrolls in a box the keys reach, named by its caption.
    for caption in ["actuation-phases-caption", "actuation-approaches-caption"] {
        let labelled = format!(r#"aria-labelledby="{caption}""#);
        let at = act.find(&labelled).unwrap_or_else(|| panic!("{caption}: {act}"));
        let tag = &act[act[..at].rfind("<div").unwrap()..at + act[at..].find('>').unwrap()];
        for attr in [r#"role="region""#, r#"tabindex="0""#, r#"class="data-table""#] {
            assert!(tag.contains(attr), "{caption} {attr}: {tag}");
        }
    }
    let heads = |id: &str| {
        let t = &act[act.find(&format!(r#"id="{id}""#)).unwrap()..];
        let t = &t[..t.find("</thead>").unwrap()];
        t.split("<th scope=\"col\">").skip(1).map(|t| t[..t.find('<').unwrap()].to_string()).collect::<Vec<_>>()
    };
    assert_eq!(heads("actuation-phases"), ["Phase", "Served", "Skipped", "Extended", "Extended by", "Ended early"]);
    assert_eq!(heads("actuation-approaches"), ["Approach", "Vehicles", "Served", "Not served", "Average wait", "Longest wait"]);
    let v = s.view_now();
    let act_v = &v.signal.as_ref().unwrap().actuation;
    let (p, a) = (act_v.phases[0], act_v.approaches[0]);
    let phases = &act[act.find(r#"id="actuation-phases""#).unwrap()..];
    let row = &phases[phases.find("<tbody>").unwrap()..phases.find("</tbody>").unwrap()];
    let name = crate::shared::said::say_now(s.i18n(), crate::shared::units::Units::Metres, &v.signal.as_ref().unwrap().phases[p.phase].name);
    assert!(row.contains(&format!(r#"<th scope="row">{name}</th>"#)), "the phase by its name: {row}");
    let cells: Vec<&str> = row.split("<td").skip(1).map(|t| &t[t.find('>').unwrap() + 1..t.find("</td>").unwrap()]).collect();
    let by = format!("{} s", p.extended_s);
    assert_eq!(cells, [p.served.to_string(), p.skipped.to_string(), p.extended.to_string(), by, p.ended_early.to_string()]);
    let approaches = &act[act.find(r#"id="actuation-approaches""#).unwrap()..];
    let row = &approaches[approaches.find("<tbody>").unwrap()..approaches.find("</tbody>").unwrap()];
    assert!(row.contains(&format!(r#"<td>{}</td><td>{}</td>"#, a.vehicles, a.served)), "{row}");
}

#[test]
fn an_approach_that_served_no_vehicle_says_so_to_a_screen_reader_in_both_wait_cells_in_both_languages() {
    use crate::shared::i18n::Locale;
    for (locale, said) in [(Locale::En, "no vehicle served"), (Locale::FrCa, "aucun véhicule servi")] {
        let s = shared_in(0, locale);
        let n = arm(&s, 0);
        assert!(s.set_actuated(n, true));
        assert!(s.set_actuation(n, crate::junction::model::actuation::Field::Vehicles, 0));
        s.show_plan();
        let v = s.view_now();
        let approaches = &v.signal.as_ref().unwrap().actuation.approaches;
        assert_eq!(approaches.len(), 1, "one actuated approach");
        let a = approaches[0];
        assert_eq!((a.arm, a.vehicles, a.served, a.average_wait_s, a.longest_wait_s), (n, 0, 0, None, None), "no vehicle, so no wait");
        let h = panel(&s);
        let act = actuation_of(&h);
        let table = &act[act.find(r#"id="actuation-approaches""#).unwrap()..];
        let row = &table[table.find("<tbody>").unwrap()..table.find("</tbody>").unwrap()];
        let cells: Vec<&str> = row.split("<td").skip(1).map(|t| &t[t.find('>').unwrap() + 1..t.find("</td>").unwrap()]).collect();
        let none = format!(r#"<span aria-hidden="true">–</span><span class="sr-only">{said}</span>"#);
        assert_eq!(cells, ["0", "0", "0", none.as_str(), none.as_str()], "{locale:?}: {row}");
        assert_eq!(s.i18n().missing(), Vec::<String>::new(), "{locale:?}");
    }
}

#[test]
fn a_street_without_a_phase_of_its_own_says_why_it_cannot_be_actuated_and_one_left_actuated_is_a_finding() {
    let s = shared(0);
    let (n, e) = (arm(&s, 0), arm(&s, 90));
    assert!(s.set_actuated(e, true));
    let only = crate::junction::model::signal::SignalPlan {
        phases: vec![crate::junction::model::signal::StoredPhase {
            moves: vec![crate::junction::model::signal::Move { from: n, to: e }],
            ..Default::default()
        }],
    };
    s.edit(|j| j.set_plan_for_test(only));
    s.show_plan();
    let h = panel(&s);
    let act = actuation_of(&h);
    assert!(act.contains(r#"id="actuation-findings""#) && act.contains("is actuated, but no phase of the plan is its own"), "{act}");
    assert!(!act.contains(&format!(r#"id="act-mode-{}""#, arm(&s, 180))), "south has no phase of its own and is not actuated: not listed");
    assert!(s.set_actuated(e, false));
    let h = panel(&s);
    assert!(!actuation_of(&h).contains(&format!(r#"id="act-mode-{e}""#)), "back on recall without a phase: no longer listed");
}

#[test]
fn a_junction_shown_read_only_shows_its_actuation_and_offers_it_disabled() {
    use crate::shared::ports::Storage;
    let mut j = Junction::new(0);
    let n = j.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid;
    assert!(j.set_actuated(n, true));
    let (ports, ..) = crate::shared::ports::test_ports();
    let storage: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(ports.storage.clone(), "p1").only_to_read());
    let s = JunctionVm::new(crate::shared::ports::Ports { storage, ..ports }, crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), j, None);
    s.show_plan();
    let h = panel(&s);
    let act = actuation_of(&h);
    let locked = r#"<fieldset disabled class="read-only-controls"><ul class="act-streets">"#;
    let inside = &act[act.find(locked).expect("the streets are offered in a disabled fieldset")..];
    let inside = &inside[..inside.find("</fieldset>").unwrap()];
    assert!(option_chosen(inside, &format!("act-mode-{n}-actuated")), "{inside}");
    assert!(input_tag(inside, &format!("act-min-{n}")).contains(r#"value="7""#), "{inside}");
    assert!(act.contains(r#"id="actuation-phases""#), "the hour is shown");
    assert!(!s.set_actuated(n, false) && !s.set_actuation(n, crate::junction::model::actuation::Field::MinGreen, 9), "and cannot be changed");
}

#[test]
fn vehicle_actuation_speaks_french() {
    use crate::shared::i18n::Locale;
    let s = shared_in(0, Locale::FrCa);
    let n = arm(&s, 0);
    assert!(s.set_actuated(n, true));
    s.show_plan();
    let h = panel(&s);
    let act = actuation_of(&h);
    assert!(fold_of(&h, "jn-fold-actuation").contains("Actionnement par les véhicules"), "{h}");
    for words in [
        "Valeurs provisoires",
        "un vert minimal de 7 s, un intervalle de passage de 3 s, un vert maximal de 45 s et 300 véhicules par heure",
        "<span>En rappel</span>",
        "<span>À la demande</span>",
        "Son vert dure au moins 7 s, chaque véhicule le retient 3 s de plus, jusqu’à 45 s.",
        ">Vert minimal</label>",
        ">Intervalle de passage</label>",
        ">Vert maximal</label>",
        ">Véhicules par heure</label>",
        "De 5 à 30 s (borne provisoire)",
        "Phases à la demande en une heure",
        "Omises",
        "Terminées tôt",
        "Attente moyenne",
        "Dans l’heure, son vert a été donné",
    ] {
        assert!(act.contains(words), "{words}: {act}");
    }
}

// ---- bicycle detection (CLM-13) ----------------------------------------------------------------------------------------

/// The four-way whose streets have bike lanes (`junction_biked`), in `locale`, its plan shown.
fn biked_in(locale: crate::shared::i18n::Locale) -> Rc<JunctionVm> {
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(locale), junction_biked(), None);
    s.show_plan();
    s
}

/// The `#signal-bikes` section of the plan's level, as far as the end of the panel.
fn bikes_of(h: &str) -> &str {
    &h[h.find(r#"id="signal-bikes""#).expect("a section for bicycle detection")..]
}

#[test]
fn the_plan_offers_each_bike_movement_it_runs_recall_or_on_detection_named_by_its_streets() {
    let s = biked_in(crate::shared::i18n::Locale::En);
    let h = panel(&s);
    let bikes = bikes_of(&h);
    assert!(fold_of(&h, "jn-fold-bikes").contains("Bicycle detection"), "{h}");
    assert!(bikes.contains("a bike movement put on detection has 30 cyclists an hour"), "{bikes}");
    assert!(bikes.contains("a minimum green of 5 s, then a clearance at 4.0 m/s"), "{bikes}");
    let v = s.view_now();
    let movements = v.signal.as_ref().unwrap().bicycles.movements.clone();
    assert_eq!(movements.len(), 4, "every street's bikes are run by some phase");
    let say = |said: &crate::shared::said::Said| crate::shared::said::say_now(s.i18n(), Units::Metres, said);
    for m in &movements {
        let u = m.uid;
        let name = format!("Bikes from {} to {}", say(&m.label), say(m.to.as_ref().unwrap()));
        assert!(bikes.contains(&format!(r#"role="group" aria-label="{name}""#)), "{name}: {bikes}");
        let tag = tag_of(bikes, &format!("bike-mode-{u}"));
        for attr in [r#"role="radiogroup""#, &format!(r#"aria-labelledby="bike-mode-h-{u}""#), &format!(r#"aria-describedby="bike-status-{u}""#)] {
            assert!(tag.contains(attr), "{attr}: {tag}");
        }
        assert!(option_chosen(bikes, &format!("bike-mode-{u}-recall")), "on recall to begin with");
        assert!(!option_chosen(bikes, &format!("bike-mode-{u}-detection")));
    }
    assert_eq!(bikes.matches("On recall: runs with every phase that lets it go").count(), 4);
    assert!(bikes.contains(r#"id="bikes-none""#) && !bikes.contains(r#"id="bikes-totals""#) && !bikes.contains("bike-rate-"));

    // On detection: its trigger and bound, its cyclists an hour, what its calls did, the totals and every call.
    let n = arm(&s, 0);
    assert!(s.set_bike_detection(n, true));
    let h = panel(&s);
    let bikes = bikes_of(&h);
    let m = s.view_now().signal.as_ref().unwrap().bicycles.movements.iter().find(|m| m.uid == n).cloned().unwrap();
    assert!(option_chosen(bikes, &format!("bike-mode-{n}-detection")));
    let length = Units::Metres.length(m.length_mm);
    let bound = format!(
        "Each call needs a minimum green of 5 s + a clearance of {} s over {length} = {} s of green; a phase's green is extended by at most 15 s for it.",
        m.clearance_s, m.need_s
    );
    assert!(bikes.contains("On detection: a cyclist detected on the approach calls the movement"), "{bikes}");
    assert!(bikes.contains(&bound), "{bound}: {bikes}");
    assert!(bikes.contains(&format!(r#"<label for="bike-rate-{n}">Cyclists an hour</label>"#)), "{bikes}");
    let tag = input_tag(bikes, &format!("bike-rate-{n}"));
    assert!(tag.contains(r#"value="30""#) && tag.contains(&format!(r#"aria-describedby="bike-range-{n}""#)), "{tag}");
    assert!(bikes.contains("0 to 120 cyclists an hour (placeholder bound)"), "{bikes}");
    assert!(bikes.contains(&format!(r#"id="bike-effect-{n}" class="insp-range">In the hour 30 calls: served "#)), "{bikes}");
    assert!(!bikes.contains(r#"id="bikes-none""#));
    for caption in ["bikes-totals-caption", "bikes-rows-caption"] {
        let labelled = format!(r#"aria-labelledby="{caption}""#);
        let at = bikes.find(&labelled).unwrap_or_else(|| panic!("{caption}: {bikes}"));
        let tag = &bikes[bikes[..at].rfind("<div").unwrap()..at + bikes[at..].find('>').unwrap()];
        for attr in [r#"role="region""#, r#"tabindex="0""#, r#"class="data-table""#] {
            assert!(tag.contains(attr), "{caption} {attr}: {tag}");
        }
    }
    let t = &bikes[bikes.find(r#"id="bikes-totals""#).unwrap()..];
    let heads: Vec<String> = t[..t.find("</thead>").unwrap()].split("<th scope=\"col\">").skip(1).map(|t| t[..t.find('<').unwrap()].to_string()).collect();
    assert_eq!(heads, ["Bike movement", "Calls", "Served", "Delayed", "Extended", "Longest wait"]);
    let totals = m.totals.unwrap();
    let row = &t[t.find("<tbody>").unwrap()..t.find("</tbody>").unwrap()];
    let cells: Vec<&str> = row.split("<td").skip(1).map(|t| &t[t.find('>').unwrap() + 1..t.find("</td>").unwrap()]).collect();
    let extended = format!("{} ({} s)", totals.extended, totals.extended_s);
    let longest = format!("{} s", totals.longest_wait_s.unwrap());
    assert_eq!(cells, [totals.calls.to_string(), totals.served.to_string(), totals.delayed.to_string(), extended, longest]);
    // Named apart from the pedestrian calls' fold, which can sit in the same panel.
    assert!(bikes.contains(r#"id="bikes-rows""#) && bikes.contains("Every cyclist's call, one row each (30)"), "{bikes}");
}

#[test]
fn a_bike_movement_no_phase_runs_says_why_it_cannot_be_on_detection_and_one_left_on_detection_is_a_finding() {
    let s = biked_in(crate::shared::i18n::Locale::En);
    let (n, e) = (arm(&s, 0), arm(&s, 90));
    assert!(s.set_bike_detection(e, true));
    let only = crate::junction::model::signal::SignalPlan {
        phases: vec![crate::junction::model::signal::StoredPhase {
            moves: vec![crate::junction::model::signal::Move { from: n, to: arm(&s, 180) }],
            rides: vec![n],
            ..Default::default()
        }],
    };
    s.edit(|j| j.set_plan_for_test(only));
    let h = panel(&s);
    let bikes = bikes_of(&h);
    assert!(bikes.contains(r#"id="bikes-findings""#) && bikes.contains("are on detection, but no phase runs them"), "{bikes}");
    // North actuated with a 10 s maximum, its bikes on detection needing 11 s: a finding, its green held all the same.
    let a = biked_in(crate::shared::i18n::Locale::En);
    assert!(a.set_actuated(n, true) && a.set_actuation(n, crate::junction::model::actuation::Field::MaxGreen, 10));
    assert!(a.set_bike_detection(n, true));
    let ha = panel(&a);
    let found = &bikes_of(&ha)[bikes_of(&ha).find(r#"id="bikes-findings""#).expect("the findings")..];
    assert!(found.contains("need 11 s of green, longer than the 10 s maximum green of"), "{found}");
    assert!(bikes.contains(&format!(r#"id="bike-status-{e}" class="insp-range">No phase runs this street's bike movement"#)), "{bikes}");
    assert!(!bikes.contains(&format!(r#"id="bike-mode-{}""#, arm(&s, 270))), "west's bikes are run by no phase and on recall: not listed");
    assert!(s.set_bike_detection(e, false));
    assert!(!bikes_of(&panel(&s)).contains(&format!(r#"id="bike-mode-{e}""#)), "back on recall and run by no phase: no longer listed");
    // The sample's streets have no bike lane: no section at all.
    let sample = shared(0);
    sample.show_plan();
    assert!(!panel(&sample).contains(r#"id="signal-bikes""#));
}

#[test]
fn a_junction_shown_read_only_shows_its_bike_detection_and_offers_it_disabled() {
    use crate::shared::ports::Storage;
    let mut j = junction_biked();
    let n = j.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid;
    assert!(j.set_bike_detection(n, true));
    let (ports, ..) = crate::shared::ports::test_ports();
    let storage: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(ports.storage.clone(), "p1").only_to_read());
    let s = JunctionVm::new(crate::shared::ports::Ports { storage, ..ports }, crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), j, None);
    s.show_plan();
    let h = panel(&s);
    let bikes = bikes_of(&h);
    let locked = r#"<fieldset disabled class="read-only-controls"><ul class="bike-movements">"#;
    let inside = &bikes[bikes.find(locked).expect("the movements are offered in a disabled fieldset")..];
    let inside = &inside[..inside.find("</fieldset>").unwrap()];
    assert!(option_chosen(inside, &format!("bike-mode-{n}-detection")), "{inside}");
    assert!(input_tag(inside, &format!("bike-rate-{n}")).contains(r#"value="30""#), "{inside}");
    assert!(bikes.contains(r#"id="bikes-totals""#), "the hour is shown");
    assert!(!s.set_bike_detection(n, false) && !s.set_cyclists(n, 9), "and cannot be changed");
}

#[test]
fn bicycle_detection_speaks_french() {
    let s = biked_in(crate::shared::i18n::Locale::FrCa);
    let n = arm(&s, 0);
    assert!(s.set_bike_detection(n, true));
    let h = panel(&s);
    let bikes = bikes_of(&h);
    assert!(fold_of(&h, "jn-fold-bikes").contains("Détection des vélos"), "{h}");
    for words in [
        "Valeurs provisoires",
        "un mouvement vélo mis sur détection a 30 cyclistes par heure",
        "un dégagement à 4,0 m/s",
        "<span>En rappel</span>",
        "<span>Sur détection</span>",
        "Sur détection",
        "un cycliste détecté à l’approche appelle le mouvement",
        ">Cyclistes par heure</label>",
        "De 0 à 120 cyclistes par heure (borne provisoire)",
        "Appels des cyclistes en une heure, par mouvement vélo",
        "Mouvement vélo",
        "Prolongés",
        "Dans l’heure, 30",
        "Vélos de ",
    ] {
        assert!(bikes.contains(words), "{words}: {bikes}");
    }
}

// ---- transit signal priority (CLM-14) ------------------------------------------------------------------------------------

/// The four-way whose streets have bike lanes (`junction_biked`) with a bus lane on its north street, in `locale`, its
/// plan shown, and that street.
fn transit_in(locale: crate::shared::i18n::Locale) -> (Rc<JunctionVm>, u32) {
    let mut j = junction_biked();
    let n = j.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid;
    assert!(j.set_bus_lane(n, true));
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(locale), j, None);
    s.show_plan();
    (s, n)
}

/// The `#signal-transit` section of the plan's level, as far as the end of the panel.
fn transit_of(h: &str) -> &str {
    &h[h.find(r#"id="signal-transit""#).expect("a section for transit priority")..]
}

#[test]
fn the_plan_offers_each_street_with_transit_no_priority_an_early_green_an_extension_or_both() {
    use crate::junction::model::transit::Mode;
    let (s, n) = transit_in(crate::shared::i18n::Locale::En);
    let h = panel(&s);
    let t = transit_of(&h);
    assert!(fold_of(&h, "jn-fold-priority").contains("Transit signal priority"), "{h}");
    assert!(t.contains("a street given priority has 12 buses an hour"), "{t}");
    assert!(t.contains("An early green brings the street's green forward by at most 10 s, and an extension holds it by at most 10 s"), "{t}");
    let streets = s.view_now().signal.as_ref().unwrap().transit.streets.clone();
    assert_eq!(streets.iter().map(|s| s.uid).collect::<Vec<_>>(), vec![n], "only north has transit");
    let name = crate::shared::said::say_now(s.i18n(), Units::Metres, &streets[0].label);
    assert!(t.contains(&format!(r#"role="group" aria-label="Buses on {name}""#)), "{t}");
    let tag = tag_of(t, &format!("transit-mode-{n}"));
    for attr in [r#"role="radiogroup""#, &format!(r#"aria-labelledby="transit-mode-h-{n}""#), &format!(r#"aria-describedby="transit-status-{n}""#)] {
        assert!(tag.contains(attr), "{attr}: {tag}");
    }
    assert!(option_chosen(t, &format!("transit-mode-{n}-off")), "no priority to begin with");
    for id in ["early-green", "extension", "both"] {
        assert!(!option_chosen(t, &format!("transit-mode-{n}-{id}")), "{id}");
    }
    assert!(t.contains(&format!(r#"id="transit-status-{n}" class="insp-range">No priority: a bus waits"#)), "{t}");
    assert!(t.contains(r#"id="transit-none""#) && t.contains("No street gives its buses priority"), "{t}");
    assert!(!t.contains(r#"id="transit-totals""#) && !t.contains("transit-rate-"));

    // Both: its trigger and bounds, its buses an hour, what its buses met, the delay moved, the totals and every bus.
    assert!(s.set_transit_priority(n, Some(Mode::Both)));
    let h = panel(&s);
    let t = transit_of(&h);
    assert!(option_chosen(t, &format!("transit-mode-{n}-both")));
    assert!(t.contains("Early green and green extension: a bus coming during red brings the street's green forward by at most 10 s"), "{t}");
    assert!(t.contains("a bus coming within 10 s after the green would end holds it until it has passed. Not for two greens running."), "{t}");
    assert!(t.contains(&format!(r#"<label for="transit-rate-{n}">Buses an hour</label>"#)), "{t}");
    let tag = input_tag(t, &format!("transit-rate-{n}"));
    assert!(tag.contains(r#"value="12""#) && tag.contains(&format!(r#"aria-describedby="transit-range-{n}""#)), "{tag}");
    assert!(t.contains("0 to 60 buses an hour (placeholder bound)"), "{t}");
    assert!(t.contains(&format!(r#"id="transit-effect-{n}" class="insp-range">In the hour 12 buses: on arrival "#)), "{t}");
    assert!(t.contains(&format!(r#"id="transit-moved-{n}" class="insp-range">Delay moved to other approaches: "#)), "{t}");
    assert!(!t.contains(r#"id="transit-none""#));
    for caption in ["transit-totals-caption", "transit-rows-caption"] {
        let labelled = format!(r#"aria-labelledby="{caption}""#);
        let at = t.find(&labelled).unwrap_or_else(|| panic!("{caption}: {t}"));
        let tag = &t[t[..at].rfind("<div").unwrap()..at + t[at..].find('>').unwrap()];
        for attr in [r#"role="region""#, r#"tabindex="0""#, r#"class="data-table""#] {
            assert!(tag.contains(attr), "{caption} {attr}: {tag}");
        }
    }
    let table = &t[t.find(r#"id="transit-totals""#).unwrap()..];
    let heads: Vec<String> =
        table[..table.find("</thead>").unwrap()].split("<th scope=\"col\">").skip(1).map(|t| t[..t.find('<').unwrap()].to_string()).collect();
    assert_eq!(heads, ["Street", "Buses", "On arrival", "Early green", "Extended", "Delayed", "Longest wait", "Delay moved to others"]);
    let totals = s.view_now().signal.as_ref().unwrap().transit.streets[0].totals.unwrap();
    let row = &table[table.find("<tbody>").unwrap()..table.find("</tbody>").unwrap()];
    let cells: Vec<&str> = row.split("<td").skip(1).map(|t| &t[t.find('>').unwrap() + 1..t.find("</td>").unwrap()]).collect();
    let longest = format!("{} s", totals.longest_wait_s.unwrap());
    let moved = format!("{} s", totals.moved_s);
    assert_eq!(
        cells,
        [
            totals.buses.to_string(),
            totals.on_arrival.to_string(),
            totals.early_green.to_string(),
            totals.extended.to_string(),
            totals.delayed.to_string(),
            longest,
            moved
        ]
    );
    assert_eq!(totals.buses, 12);
    // No bus: no wait, said as none served, never as 0 s.
    assert!(s.set_buses(n, 0));
    let h0 = panel(&s);
    let none = transit_of(&h0);
    let row = &none[none.find(r#"id="transit-totals""#).unwrap()..];
    let row = &row[row.find("<tbody>").unwrap()..row.find("</tbody>").unwrap()];
    assert!(row.contains(r#"<span aria-hidden="true">–</span><span class="sr-only">no bus served</span>"#), "{row}");
    assert!(s.set_buses(n, 12));
    let rows = &t[t.find(r#"id="transit-rows""#).expect("every bus")..];
    assert!(rows.contains("Every bus, one row each (12)"), "{rows}");
    let heads: Vec<String> =
        rows[..rows.find("</thead>").unwrap()].split("<th scope=\"col\">").skip(1).map(|t| t[..t.find('<').unwrap()].to_string()).collect();
    assert_eq!(heads, ["Bus", "Arrived", "Outcome", "Wait"]);
    // The early green: each of its phases' crossings is walked on recall (7 s + its clearance), so a cut is kept short.
    assert!(t.contains(r#"id="transit-findings""#) && t.contains("was kept shorter"), "{t}");
}

#[test]
fn a_street_with_transit_but_no_phase_says_why_and_one_kept_with_priority_without_transit_is_a_finding() {
    use crate::junction::model::transit::Mode;
    let (s, n) = transit_in(crate::shared::i18n::Locale::En);
    let so = arm(&s, 180);
    assert!(s.set_transit_priority(n, Some(Mode::EarlyGreen)));
    // A bus lane on south too, and a plan of one phase, south's own: north has none.
    assert!(s.apply(|j| j.set_bus_lane(so, true)));
    let only = crate::junction::model::signal::SignalPlan {
        phases: vec![crate::junction::model::signal::StoredPhase {
            moves: vec![crate::junction::model::signal::Move { from: so, to: n }],
            arm: Some(so),
            ..Default::default()
        }],
    };
    s.edit(|j| j.set_plan_for_test(only));
    let h = panel(&s);
    let t = transit_of(&h);
    assert!(t.contains(&format!(r#"id="transit-status-{n}" class="insp-range">No phase of the plan is this street's own"#)), "{t}");
    assert!(t.contains(r#"id="transit-findings""#) && t.contains("but no phase of the plan is the street's own, so they are given none"), "{t}");
    // Back to the suggestion; north's bus lane taken away: kept, and a finding.
    s.edit(|j| j.restore_suggestion());
    assert!(s.apply(|j| j.set_bus_lane(n, false)));
    let h = panel(&s);
    let t = transit_of(&h);
    assert!(t.contains(&format!(r#"id="transit-status-{n}" class="insp-range">This street has no transit"#)), "{t}");
    assert!(t.contains("have priority, but the street has no transit any more"), "{t}");
    assert!(s.set_transit_priority(n, None));
    assert!(!transit_of(&panel(&s)).contains(&format!(r#"id="transit-mode-{n}""#)), "no transit and no priority: no longer listed");
    // The sample has no transit: no section at all, as bicycle detection and actuation have none with nothing to list.
    let sample = shared(0);
    sample.show_plan();
    assert!(sample.view_now().signal.is_some(), "the sample is a signal");
    assert!(!panel(&sample).contains(r#"id="signal-transit""#));
}

#[test]
fn a_junction_shown_read_only_shows_its_transit_priority_and_offers_it_disabled() {
    use crate::junction::model::transit::Mode;
    use crate::shared::ports::Storage;
    let mut j = junction_biked();
    let n = j.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid;
    assert!(j.set_bus_lane(n, true) && j.set_transit_priority(n, Some(Mode::Extension)));
    let (ports, ..) = crate::shared::ports::test_ports();
    let storage: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(ports.storage.clone(), "p1").only_to_read());
    let s = JunctionVm::new(crate::shared::ports::Ports { storage, ..ports }, crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), j, None);
    s.show_plan();
    let h = panel(&s);
    let t = transit_of(&h);
    let locked = r#"<fieldset disabled class="read-only-controls"><ul class="transit-streets">"#;
    let inside = &t[t.find(locked).expect("the streets are offered in a disabled fieldset")..];
    let inside = &inside[..inside.find("</fieldset>").unwrap()];
    assert!(option_chosen(inside, &format!("transit-mode-{n}-extension")), "{inside}");
    assert!(input_tag(inside, &format!("transit-rate-{n}")).contains(r#"value="12""#), "{inside}");
    assert!(t.contains(r#"id="transit-totals""#), "the hour is shown");
    assert!(!s.set_transit_priority(n, None) && !s.set_buses(n, 9), "and cannot be changed");
}

#[test]
fn transit_signal_priority_speaks_french() {
    use crate::junction::model::transit::Mode;
    let (s, n) = transit_in(crate::shared::i18n::Locale::FrCa);
    assert!(s.set_transit_priority(n, Some(Mode::EarlyGreen)));
    let h = panel(&s);
    let t = transit_of(&h);
    assert!(fold_of(&h, "jn-fold-priority").contains("Priorité aux feux pour le transport en commun"), "{h}");
    for words in [
        "Valeurs provisoires",
        "une rue qui reçoit la priorité a 12 autobus par heure",
        "<span>Aucune</span>",
        "<span>Vert hâtif</span>",
        "<span>Prolongation du vert</span>",
        "<span>Les deux</span>",
        "Vert hâtif\u{a0}: un autobus qui arrive au rouge",
        ">Autobus par heure</label>",
        "De 0 à 60 autobus par heure (borne provisoire)",
        "Autobus en une heure, par rue",
        "Retard reporté sur les autres",
        "Dans l’heure, 12",
        "Autobus de ",
    ] {
        assert!(t.contains(words), "{words}: {t}");
    }
}

// ---- emergency vehicle pre-emption (CLM-15) ---------------------------------------------------------------------------

/// The four-way whose streets have bike lanes (`junction_biked`, a phase for each street) in `locale`, its plan shown,
/// and its north street.
fn preempt_in(locale: crate::shared::i18n::Locale) -> (Rc<JunctionVm>, u32) {
    let j = junction_biked();
    let n = j.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid;
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(locale), j, None);
    s.show_plan();
    (s, n)
}

/// The `#signal-preemption` section of the plan's level, as far as the end of the panel.
fn preempt_of(h: &str) -> &str {
    &h[h.find(r#"id="signal-preemption""#).expect("a section for pre-emption")..]
}

/// The column heads of the first table from `h` on.
fn heads_of(h: &str) -> Vec<String> {
    h[..h.find("</thead>").unwrap()].split("<th scope=\"col\">").skip(1).map(|t| t[..t.find('<').unwrap()].to_string()).collect()
}

#[test]
fn the_plan_offers_each_street_with_a_phase_pre_emption_off_or_on_with_its_trigger_priority_and_safe_entry() {
    let (s, n) = preempt_in(crate::shared::i18n::Locale::En);
    let h = panel(&s);
    assert!(h.find(r#"id="signal-transit""#).is_none_or(|t| t < h.find(r#"id="signal-preemption""#).unwrap()), "after transit priority");
    let p = preempt_of(&h);
    assert!(fold_of(&h, "jn-fold-preemption").contains("Emergency vehicle pre-emption"), "{h}");
    assert!(p.contains("Pre-emption has the highest priority of all, above pedestrian and bicycle calls, vehicle actuation and transit priority"), "{p}");
    assert!(p.contains("a street given pre-emption has 2 emergency calls an hour"), "{p}");
    assert!(p.contains("its green then runs at least 20 s for the vehicle"), "{p}");
    let streets = s.view_now().signal.as_ref().unwrap().preemption.streets.clone();
    assert_eq!(streets.len(), 4, "every street has a phase of its own");
    let street = streets.iter().find(|x| x.uid == n).unwrap().clone();
    let name = crate::shared::said::say_now(s.i18n(), Units::Metres, &street.label);
    assert!(p.contains(&format!(r#"role="group" aria-label="Emergency vehicles on {name}""#)), "{p}");
    let tag = tag_of(p, &format!("preempt-mode-{n}"));
    for attr in [r#"role="radiogroup""#, &format!(r#"aria-labelledby="preempt-mode-h-{n}""#), &format!(r#"aria-describedby="preempt-status-{n}""#)] {
        assert!(tag.contains(attr), "{attr}: {tag}");
    }
    assert!(option_chosen(p, &format!("preempt-mode-{n}-off")), "off to begin with");
    assert!(!option_chosen(p, &format!("preempt-mode-{n}-on")));
    assert!(p.contains(&format!(r#"id="preempt-status-{n}" class="insp-range">Off: an emergency vehicle waits"#)), "{p}");
    assert!(p.contains(r#"id="preempt-none""#) && p.contains("No street has pre-emption on"), "{p}");
    assert!(!p.contains(r#"id="preempt-totals""#) && !p.contains("preempt-rate-"));

    // On: its trigger, highest priority, the clearance it respects and its safe entry, its calls an hour, the hour.
    assert!(s.set_preemption(n, true));
    let h = panel(&s);
    let p = preempt_of(&h);
    assert!(option_chosen(p, &format!("preempt-mode-{n}-on")));
    let entry = s.view_now().signal.as_ref().unwrap().preemption.streets.iter().find(|x| x.uid == n).unwrap().entry_s;
    assert!(entry > 5, "a clearance, the yellow and the all-red: {entry}");
    for words in [
        "On, the highest priority: an emergency call on this street ends the green running and gives the street its green, above every other policy."
            .to_string(),
        "A walk still showing is cut short, but a pedestrian or bicycle clearance under way, the yellow and the all-red run in full first".to_string(),
        format!("so the green comes at most {entry} s after the call (the safe entry). It then runs at least 20 s"),
    ] {
        assert!(p.contains(&words), "{words}: {p}");
    }
    assert!(p.contains(&format!(r#"<label for="preempt-rate-{n}">Emergency calls an hour</label>"#)), "{p}");
    let tag = input_tag(p, &format!("preempt-rate-{n}"));
    assert!(tag.contains(r#"value="2""#) && tag.contains(&format!(r#"aria-describedby="preempt-range-{n}""#)), "{tag}");
    assert!(p.contains("0 to 12 emergency calls an hour (placeholder bound)"), "{p}");
    assert!(p.contains(&format!(r#"id="preempt-effect-{n}" class="insp-range">In the hour 2 emergency calls: longest time to green "#)), "{p}");
    assert!(!p.contains(r#"id="preempt-none""#));
    for caption in ["preempt-totals-caption", "preempt-rows-caption"] {
        let labelled = format!(r#"aria-labelledby="{caption}""#);
        let at = p.find(&labelled).unwrap_or_else(|| panic!("{caption}: {p}"));
        let tag = &p[p[..at].rfind("<div").unwrap()..at + p[at..].find('>').unwrap()];
        for attr in [r#"role="region""#, r#"tabindex="0""#, r#"class="data-table""#] {
            assert!(tag.contains(attr), "{caption} {attr}: {tag}");
        }
    }
    let table = &p[p.find(r#"id="preempt-totals""#).unwrap()..];
    assert_eq!(heads_of(table), ["Street", "Calls", "Longest time to green", "Pre-empted", "Delayed"]);
    let totals = s.view_now().signal.as_ref().unwrap().preemption.streets.iter().find(|x| x.uid == n).unwrap().totals.unwrap();
    assert_eq!((totals.calls, totals.served), (2, 2));
    let row = &table[table.find("<tbody>").unwrap()..table.find("</tbody>").unwrap()];
    let cells: Vec<&str> = row.split("<td").skip(1).map(|t| &t[t.find('>').unwrap() + 1..t.find("</td>").unwrap()]).collect();
    assert_eq!(&cells[..2], ["2".to_string(), format!("{} s", totals.longest_to_green_s.unwrap())]);
    let rows = &p[p.find(r#"id="preempt-rows""#).expect("every call")..];
    assert!(rows.contains("Every emergency call, one row each (2)"), "{rows}");
    assert_eq!(heads_of(rows), ["Call", "Arrived", "Time to green", "Pre-empted", "Delayed"]);
}

#[test]
fn a_street_left_with_pre_emption_but_no_phase_says_why_and_is_a_finding() {
    let (s, n) = preempt_in(crate::shared::i18n::Locale::En);
    let so = arm(&s, 180);
    assert!(s.set_preemption(n, true));
    // A plan of one phase, south's own: north has none.
    let only = crate::junction::model::signal::SignalPlan {
        phases: vec![crate::junction::model::signal::StoredPhase {
            moves: vec![crate::junction::model::signal::Move { from: so, to: n }],
            arm: Some(so),
            ..Default::default()
        }],
    };
    s.edit(|j| j.set_plan_for_test(only));
    let h = panel(&s);
    let p = preempt_of(&h);
    assert!(p.contains(&format!(r#"id="preempt-status-{n}" class="insp-range">No phase of the plan is this street's own"#)), "{p}");
    assert!(p.contains(r#"id="preempt-findings""#) && p.contains("has pre-emption on, but no phase of the plan is its own"), "{p}");
    assert!(!s.set_emergency_calls(n, 13), "out of its bound");
    assert!(s.set_preemption(n, false), "off is always allowed");
    assert!(!preempt_of(&panel(&s)).contains(&format!(r#"id="preempt-mode-{n}""#)), "no phase and off: no longer listed");
    assert!(!s.set_preemption(n, true), "refused without a phase of its own");
}

#[test]
fn a_junction_shown_read_only_shows_its_pre_emption_and_offers_it_disabled() {
    use crate::shared::ports::Storage;
    let mut j = junction_biked();
    let n = j.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid;
    assert!(j.set_preemption(n, true));
    let (ports, ..) = crate::shared::ports::test_ports();
    let storage: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(ports.storage.clone(), "p1").only_to_read());
    let s = JunctionVm::new(crate::shared::ports::Ports { storage, ..ports }, crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), j, None);
    s.show_plan();
    let h = panel(&s);
    let p = preempt_of(&h);
    let locked = r#"<fieldset disabled class="read-only-controls"><ul class="preempt-streets">"#;
    let inside = &p[p.find(locked).expect("the streets are offered in a disabled fieldset")..];
    let inside = &inside[..inside.find("</fieldset>").unwrap()];
    assert!(option_chosen(inside, &format!("preempt-mode-{n}-on")), "{inside}");
    assert!(input_tag(inside, &format!("preempt-rate-{n}")).contains(r#"value="2""#), "{inside}");
    assert!(p.contains(r#"id="preempt-totals""#), "the hour is shown");
    assert!(!s.set_preemption(n, false) && !s.set_emergency_calls(n, 9), "and cannot be changed");
}

#[test]
fn emergency_vehicle_pre_emption_speaks_french() {
    let (s, n) = preempt_in(crate::shared::i18n::Locale::FrCa);
    assert!(s.set_preemption(n, true));
    let h = panel(&s);
    let p = preempt_of(&h);
    assert!(fold_of(&h, "jn-fold-preemption").contains("Préemption pour les véhicules d’urgence"), "{h}");
    for words in [
        "La préemption a la plus haute priorité de toutes",
        "Valeurs provisoires",
        "une rue qui reçoit la préemption a 2 appels d’urgence par heure",
        "<span>Désactivée</span>",
        "<span>Activée</span>",
        "Activée, la plus haute priorité\u{a0}: un appel d’urgence sur cette rue",
        "(l’entrée sécuritaire)",
        ">Appels d’urgence par heure</label>",
        "De 0 à 12 appels d’urgence par heure (borne provisoire)",
        "Appels d’urgence en une heure, par rue",
        "Délai avant le vert le plus long",
        "Dans l’heure, 2 appels d’urgence",
        "Véhicules d’urgence de ",
    ] {
        assert!(p.contains(words), "{words}: {p}");
    }
}

// ---- the signal options' radio groups (CLM-48) ------------------------------------------------------------------------

/// Whether the option with id `id` is a radio button, whether it is checked, and its tab index.
fn radio_button(h: &str, id: &str) -> (bool, bool, String) {
    let tag = tag_of(h, id);
    let attr = |name: &str| tag.split(&format!(" {name}=\"")).nth(1).and_then(|v| v.split('"').next()).unwrap_or_default();
    (tag.starts_with("<button") && attr("role") == "radio", attr("aria-checked") == "true", attr("tabindex").to_string())
}

#[test]
fn the_signal_options_are_radio_buttons_with_one_tab_stop_on_the_chosen_one() {
    let (s, n) = transit_in(crate::shared::i18n::Locale::En);
    let e = arm(&s, 90);
    assert!(s.set_on_call(e, true));
    let h = panel(&s);
    let groups: [(String, &[&str]); 5] = [
        (format!("act-mode-{n}"), &["recall", "actuated"]),
        (format!("bike-mode-{n}"), &["recall", "detection"]),
        (format!("transit-mode-{n}"), &["off", "early-green", "extension", "both"]),
        (format!("preempt-mode-{n}"), &["off", "on"]),
        (format!("call-detect-{e}"), &["push-button", "passive"]),
    ];
    for (group, options) in groups {
        let tag = tag_of(&h, &group);
        let class = tag.split(" class=\"").nth(1).and_then(|c| c.split('"').next()).unwrap_or_default();
        assert!(tag.starts_with("<ul") && class.split_whitespace().any(|c| c == "opts"), "{group}: {tag}");
        for (i, option) in options.iter().enumerate() {
            let tabindex = if i == 0 { "0" } else { "-1" };
            assert_eq!(radio_button(&h, &format!("{group}-{option}")), (true, i == 0, tabindex.to_string()), "{group}-{option}");
        }
    }
}

#[test]
fn a_signal_option_chosen_takes_the_check_and_the_tab_stop() {
    let (s, n) = transit_in(crate::shared::i18n::Locale::En);
    assert!(s.set_actuated(n, true));
    let h = panel(&s);
    assert_eq!(radio_button(&h, &format!("act-mode-{n}-actuated")), (true, true, "0".to_string()));
    assert_eq!(radio_button(&h, &format!("act-mode-{n}-recall")), (true, false, "-1".to_string()));
}

// ---- time-of-day plans (CLM-16) -----------------------------------------------------------------------------------------

/// The `#signal-plans` section of the plan's level, up to the signal's own section.
fn plans_of(h: &str) -> &str {
    let at = h.find(r#"id="signal-plans""#).expect("a section for the time-of-day plans");
    &h[at..at + h[at..].find(r#"id="i-h-signal""#).expect("the signal's section after it")]
}

/// The `<select>` tag with this id, up to its end.
fn select_of<'a>(h: &'a str, id: &str) -> &'a str {
    let at = h.find(&format!(r#"id="{id}""#)).unwrap_or_else(|| panic!("{id}: {h}"));
    let open = h[..at].rfind("<select").unwrap();
    &h[open..at + h[at..].find("</select>").unwrap()]
}

#[test]
fn a_time_typed_or_chosen_is_read_as_minutes_after_midnight() {
    assert_eq!(inspector::minute_of("07:30"), Some(450));
    assert_eq!(inspector::minute_of(" 00:00 "), Some(0));
    assert_eq!(inspector::minute_of("23:59:00"), Some(1_439), "a field that gives seconds");
    for bad in ["", "7", "24:00", "12:60", "ab:cd", "-1:00"] {
        assert_eq!(inspector::minute_of(bad), None, "{bad}");
    }
}

#[test]
fn the_plan_level_opens_on_the_time_of_day_plans_with_the_default_shown_and_scheduled_all_week() {
    let s = shared(0);
    s.show_plan();
    let h = panel(&s);
    let p = plans_of(&h);
    assert!(fold_of(&h, "jn-fold-plans").contains("Time-of-day plans"), "{h}");
    assert!(p.contains("the phases, their order and their patterns are the same in every plan"), "{p}");
    let chooser = select_of(p, "plan-shown");
    assert!(chooser.contains(r#"aria-describedby="plan-shown-help""#) && chooser.contains("Default plan"), "{chooser}");
    assert!(p.contains(r#"<label for="plan-shown">Plan shown and edited</label>"#), "{p}");
    assert!(p.contains(r#"id="plan-0""#) && p.contains(r#"id="plan-default-mark""#) && p.contains("default, cannot be removed"), "{p}");
    assert!(p.contains(r#"id="plan-summary-0""#) && p.contains("Cycle of"), "{p}");
    assert!(!p.contains(r#"id="plan-remove-0""#) && !p.contains(r#"id="plan-name-0""#), "the default is neither removed nor renamed");
    assert!(p.contains(r#"<label for="plan-new-name">Name of a new plan</label>"#) && p.contains(r#"id="plan-add""#), "{p}");
    assert!(p.contains("Up to 8 plans with the default, names of up to 40 characters, up to 12 periods a day"), "{p}");
    for (day, caption) in [("weekday", "Weekdays (Monday to Friday)"), ("saturday", "Saturday"), ("sunday", "Sunday")] {
        assert!(p.contains(&format!(r#"<caption id="schedule-{day}-caption" class="">{caption}</caption>"#)), "{day}: {p}");
        assert!(p.contains(&format!(r#"role="region" tabindex="0" aria-labelledby="schedule-{day}-caption""#)), "{day}: {p}");
        assert!(select_of(p, &format!("period-plan-{day}-0")).contains("Default plan"), "{day}");
        assert!(p.contains(&format!(r#"id="period-new-start-{day}""#)) && p.contains(&format!(r#"id="period-add-{day}""#)), "{day}");
    }
    assert_eq!(heads_of(&p[p.find(r#"id="schedule-weekday""#).unwrap()..]), ["Starts", "Ends", "Plan", "Change"]);
    assert!(p.contains("Starts the day") && p.contains("24:00"), "the first period runs from 00:00 to midnight: {p}");
    assert!(p.contains(r#"id="runs-at" role="status""#) && p.contains("At 08:00 on weekdays, plan “Default plan” runs.</p>"), "{p}");
    assert!(p.contains(r#"id="plans-transition""#) && p.contains("there is no transition period"), "{p}");
    assert!(!h.contains(r#"id="plan-viewing-note""#), "the default shown needs no note");
}

#[test]
fn plans_and_periods_show_in_the_list_the_schedule_and_the_choices_and_the_plan_shown_is_said_where_timing_is() {
    let s = shared(0);
    let e = arm(&s, 90);
    assert!(s.add_plan("Night"));
    assert!(s.edit(|j| j.add_period(crate::junction::model::plans::DayType::Weekday, 22 * 60, 1)));
    assert!(s.edit(|j| j.set_timing(e, TimingField::Green, 120)), "the plan shown is the new one");
    s.show_plan();
    let h = panel(&s);
    let p = plans_of(&h);
    assert!(select_of(p, "plan-shown").contains(r#"value="1" selected"#), "{}", select_of(p, "plan-shown"));
    assert!(input_tag(p, "plan-name-1").contains(r#"value="Night""#) && input_tag(p, "plan-name-1").contains(r#"aria-label="Name of plan “Night”""#));
    assert!(button_tag(p, "plan-remove-1").contains(r#"aria-label="Remove plan “Night”""#));
    // A green of 120 s makes the night plan's cycle too long: its finding is listed under it, the default has none.
    let found = &p[p.find(r#"id="plan-findings-1""#).expect("the night plan's findings")..];
    assert!(found.contains(r#"aria-label="Findings of plan “Night”""#) && found.contains("over the 120 s a signal should keep"), "{found}");
    assert!(!p.contains(r#"id="plan-findings-0""#) && p.contains("Nothing found"), "{p}");
    assert!(input_tag(p, "period-start-weekday-1320").contains(r#"aria-label="Start of the period from 22:00 on weekdays""#), "{p}");
    assert!(select_of(p, "period-plan-weekday-1320").contains(r#"value="1" selected"#));
    assert!(button_tag(p, "period-remove-weekday-1320").contains(r#"aria-label="Remove the period from 22:00 on weekdays""#));
    assert!(p.contains("22:00</td>"), "the first period ends where the next starts: {p}");
    // A street's timing says which plan's it is.
    s.select(Target::Arm(e));
    let h = panel(&s);
    assert!(h.contains(r#"id="plan-viewing-note""#) && h.contains("Timing and response settings of plan “Night”.</p>"), "{h}");
}

#[test]
fn a_junction_shown_read_only_lets_a_plan_be_shown_and_asked_about_and_offers_the_rest_disabled() {
    use crate::shared::ports::Storage;
    let mut j = Junction::new(0);
    assert!(j.add_plan("Night"));
    let (ports, ..) = crate::shared::ports::test_ports();
    let storage: Rc<dyn Storage> = Rc::new(crate::shared::scoped::ScopedStorage::new(ports.storage.clone(), "p1").only_to_read());
    let s = JunctionVm::new(crate::shared::ports::Ports { storage, ..ports }, crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), j, None);
    s.show_plan();
    let h = panel(&s);
    let p = plans_of(&h);
    let before = |id: &str| &p[..p.find(&format!(r#"id="{id}""#)).unwrap()];
    let open = |id: &str| before(id).matches("<fieldset").count() == before(id).matches("</fieldset>").count();
    assert!(open("plan-shown") && open("runs-at-day") && open("runs-at-time"), "only choosing what is shown, never locked: {p}");
    for locked in ["plan-name-1", "plan-remove-1", "plan-add", "period-plan-weekday-0", "period-add-sunday"] {
        assert!(!open(locked), "{locked} is in a disabled fieldset: {p}");
    }
    assert!(s.view_plan(1));
}

#[test]
fn the_time_of_day_plans_speak_french() {
    let j = Junction::new(0);
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(crate::shared::i18n::Locale::FrCa), j, None);
    s.show_plan();
    let h = panel(&s);
    let p = plans_of(&h);
    assert!(fold_of(&h, "jn-fold-plans").contains("Plans selon l’heure"), "{h}");
    assert!(p.contains("Plan affiché et modifié") && p.contains("Plan par défaut"), "{p}");
    assert!(p.contains("En semaine (du lundi au vendredi)") && p.contains("Horaire de la semaine"), "{p}");
    assert!(p.contains("À 08:00 en semaine, le plan «\u{a0}Plan par défaut\u{a0}» s’applique."), "{p}");
    for english in ["Weekdays", "Default plan", "Starts the day", "Which plan runs"] {
        assert!(!p.contains(english), "{english}: {p}");
    }
}

// ---- the notes' tray ------------------------------------------------------------

#[test]
fn the_junction_notes_are_the_shells_tray_with_its_four_tabs_in_order() {
    let s = shared(0);
    let h = html(|| view! { <notes_tray::JunctionNotes vm=s.clone() chosen=crate::shell::tray::chosen_tab()/> }.into_any());
    assert!(h.contains(r#"class="notes tray""#) && h.contains(r#"id="notes""#), "{h}");
    let at = |id: &str| h.find(&format!(r#"id="{id}""#)).unwrap_or_else(|| panic!("no #{id}"));
    assert!(at("t-space") < at("t-checks") && at("t-checks") < at("t-changes") && at("t-changes") < at("t-claims"));
    for (tab, panel) in [("t-space", "t-space-panel"), ("t-checks", "t-checks-panel"), ("t-changes", "t-changes-panel"), ("t-claims", "t-claims-panel")] {
        assert!(h.contains(&format!(r#"aria-controls="{panel}""#)) && h.contains(&format!(r#"aria-labelledby="{tab}""#)), "{tab}");
    }
    assert!(h.contains(">Streets<") && h.contains(">Checks<") && h.contains(">Changes<") && h.contains(">Headline numbers<"));
    assert_eq!(count(&h, r#"role="tabpanel""#), 4);
    let hidden = |tab: &str| h[at(&format!("{tab}-panel"))..].split('>').next().unwrap().contains(" hidden");
    assert_eq!(["t-space", "t-checks", "t-changes", "t-claims"].map(hidden), [false, true, true, true], "the first panel starts shown");
}

#[test]
fn every_slot_mount_page_fills_in_the_notes_is_inside_the_tray() {
    let s = shared(0);
    let h = html(|| view! { <notes_tray::JunctionNotes vm=s.clone() chosen=crate::shell::tray::chosen_tab()/> }.into_any());
    for id in [
        "fit-slot",
        "across",
        "turns",
        "conflicts",
        "conflict-note",
        "checks",
        "checks-fold-slot",
        "goal-slot",
        "atlas-source",
        "revs",
        "claims-slot",
        "title-block",
    ] {
        assert!(h.contains(&format!(r#"id="{id}""#)), "no #{id}");
    }
    assert!(h.find(r#"id="title-block""#) > h.find(r#"id="t-changes-panel""#), "the title block follows the panels");
}

#[test]
fn the_junction_notes_speak_french() {
    use crate::shared::i18n::Locale;
    let s = JunctionVm::new(crate::shared::platform::browser_ports(), crate::shared::testing::i18n_for(Locale::FrCa), Junction::new(0), None);
    let h = html(|| view! { <notes_tray::JunctionNotes vm=s.clone() chosen=crate::shell::tray::chosen_tab()/> }.into_any());
    for words in [">Rues<", ">Vérifications<", ">Virages permis<", "Chiffres et limites d’exemple pour l’instant, pas de vraies mesures."] {
        assert!(h.contains(words), "no {words}: {h}");
    }
    assert!(!h.contains(">Streets<") && !h.contains(">Turns allowed<"));
}
