//! The notes beside the plan, drawn from the junction's view: how far it is to
//! cross each street, where paths meet, whether it works, and what has changed.

use std::rc::Rc;

use leptos::prelude::*;

use crate::junction::model::compass_key;
use crate::junction::model::read_model::Check;
use crate::junction::model::read_model::{CrossingView, JView};
use crate::junction::vm::JunctionVm;
use crate::junction::vm::watch::Watch;
use cityloom_util_text_model::i18n::{Args, I18n, Locale};
use cityloom_util_text_model::said::say;
use cityloom_util_text_model::units::Units;

/// How far it is to cross: the length, or the stages and their length, written in `locale`.
fn crossing_text(c: &CrossingView, units: Units, locale: Locale) -> String {
    if c.stages > 1 { format!("{} × {}", c.stages, units.number_in(c.stage_mm, locale)) } else { units.number_in(c.distance_mm, locale) }
}

/// What a check says, with the length it speaks of in the units shown; drawn again when the language changes.
fn check_detail(c: &Check, i18n: &I18n, units: Units) -> String {
    let detail = say(i18n, units, &c.detail);
    if c.id == "crossing" && c.amount_mm != 0 {
        i18n.tr("jn-check-length", &Args::new().str("detail", detail).str("length", units.length_in(c.amount_mm, i18n.locale())))
    } else {
        detail
    }
}

/// The message that says why the conflict counts are what they are, where that is not obvious.
fn conflict_note(v: &JView) -> Option<&'static str> {
    if v.conflicts.by_phase {
        Some("jn-conflicts-signal")
    } else if v.ring.is_some() {
        Some("jn-conflicts-roundabout")
    } else {
        None
    }
}

fn icon(ok: bool) -> impl IntoView {
    let d = if ok { "M2.5 8.5 6.5 12.5 13.5 3.5" } else { "M3 3l10 10M13 3 3 13" };
    view! { <svg viewBox="0 0 16 16" aria-hidden="true"><path d=d/></svg> }
}

#[component]
pub fn Across(vm: Rc<JunctionVm>) -> impl IntoView {
    let watch = Watch::new(vm);
    move || {
        let (v, units) = watch.now();
        let locale = watch.i18n().locale();
        let rows = v
            .arms
            .iter()
            .map(|a| {
                let across = match &a.crossing {
                    Some(c) => view! { <td class=if c.too_far { "bad" } else { "" }>{crossing_text(c, units, locale)}</td> }.into_any(),
                    None => view! { <td class="zero">{watch.tr("jn-across-none")}</td> }.into_any(),
                };
                let lanes = if a.enters { a.lanes.len() } else { 0 };
                view! {
                    <tr>
                        <th scope="row"><span class="dirtag">{watch.tr(compass_key(a.bearing))}</span>{watch.say(&a.street)}</th>
                        {across}
                        <td>{lanes}</td>
                    </tr>
                }
            })
            .collect_view();
        view! {
            <caption class="sr-only">{watch.tr("jn-across-caption")}</caption>
            <thead>
                <tr>
                    <th scope="col">{watch.tr("jn-across-street")}</th>
                    <th scope="col">{watch.tr("jn-across-to-cross")}</th>
                    <th scope="col">{watch.tr("jn-across-lanes-in")}</th>
                </tr>
            </thead>
            <tbody>{rows}</tbody>
        }
        .into_any()
    }
}

#[component]
pub fn Conflicts(vm: Rc<JunctionVm>) -> impl IntoView {
    let watch = Watch::new(vm);
    move || {
        let (v, _) = watch.now();
        let c = &v.conflicts;
        view! {
            <caption class="sr-only">{watch.tr("jn-conflicts-caption")}</caption>
            <thead>
                <tr>
                    <th scope="col">{watch.tr("jn-conflicts-kind")}</th>
                    <th scope="col">{watch.tr("jn-conflicts-points")}</th>
                </tr>
            </thead>
            <tbody>
                <tr><th scope="row">{watch.tr("jn-conflicts-crossing")}</th><td>{c.crossing}</td></tr>
                <tr><th scope="row">{watch.tr("jn-conflicts-merging")}</th><td>{c.merging}</td></tr>
                <tr><th scope="row">{watch.tr("jn-conflicts-splitting")}</th><td>{c.diverging}</td></tr>
                <tr class="total"><th scope="row">{watch.tr("jn-conflicts-all")}</th><td>{c.crossing + c.merging + c.diverging}</td></tr>
            </tbody>
        }
        .into_any()
    }
}

#[component]
pub fn ConflictNote(vm: Rc<JunctionVm>) -> impl IntoView {
    let watch = Watch::new(vm);
    move || conflict_note(&watch.view()).map(|key| watch.tr(key)).unwrap_or_default()
}

/// The planning goal's picker and guidance (#72).
#[component]
pub fn GoalGuide(vm: Rc<JunctionVm>) -> impl IntoView {
    let watch = Watch::new(vm);
    view! {
        {move || cityloom_util_design::goals_view::goal_picker(watch.goal(), &cityloom_util_design_model::goal_terms::Goal::ALL, &watch.i18n())}
        {move || cityloom_util_design::goals_view::goal_guidance(watch.goal().get(), cityloom_util_design_model::goal_terms::Place::Junction, &watch.i18n(), None)}
    }
}

#[component]
pub fn Checks(vm: Rc<JunctionVm>) -> impl IntoView {
    let watch = Watch::new(vm);
    move || {
        let (v, units) = watch.now();
        let goal = watch.goal().get();
        let folded = !watch.passes().shown();
        // What fails first, then what passes, folded until asked for; each keeps its order.
        let (bad, ok): (Vec<_>, Vec<_>) = v.checks.iter().partition(|k| !k.ok);
        bad.into_iter()
            .chain(ok)
            .map(|k| {
                let marked = goal.is_some_and(|g| g.bears_on(k.id));
                view! {
                    <li class=if k.ok { "ok" } else { "bad" } class:goal=marked hidden=k.ok && folded>
                        {icon(k.ok)}
                        <div>
                            <b>{watch.say(&k.label)}<span class="sr-only">{watch.tr(if k.ok { "jn-check-passes" } else { "jn-check-fails" })}</span>{marked.then(|| view! { <span class="goal-mark">{watch.tr("goal-check-mark")}</span> })}</b>
                            <span>{check_detail(k, &watch.i18n(), units)}</span>
                            {cityloom_util_design::sources_view::source_note_under(k.id, &k.profile_figures, &watch.say(&k.label), &watch.i18n(), units)}
                        </div>
                    </li>
                }
            })
            .collect_view()
    }
}

/// Above the checks: which standard they use, the profile in force or the built-in figures, as the street page's
/// Profiles row says it.
#[component]
pub fn ChecksStandard(vm: Rc<JunctionVm>) -> impl IntoView {
    let watch = Watch::new(vm);
    move || watch.say(&crate::standards::model::in_force())
}

/// Under the checks: the button that shows or folds the passing ones (and, when all pass, a line that says so).
#[component]
pub fn PassingChecks(vm: Rc<JunctionVm>) -> impl IntoView {
    let watch = Watch::new(vm);
    move || {
        let (v, _) = watch.now();
        let passing = v.checks.iter().filter(|k| k.ok).count();
        cityloom_util_view::check_fold::passing_toggle(watch.passes(), passing, v.checks.len(), &watch.i18n())
    }
}

/// Where the codes and names of a junction's transit measures come from: the Atlas toolbox, for those only.
#[component]
pub fn AtlasSource(vm: Rc<JunctionVm>) -> impl IntoView {
    let watch = Watch::new(vm);
    move || {
        let (_, units) = watch.now();
        let i18n = watch.i18n();
        cityloom_util_design::sources_view::source_note("atlas-junction", &watch.tr("src-atlas-junction-label"), &i18n, units)
    }
}

/// What has been changed, from the junction as it is today: a card per change, the newest first, over a card for the
/// junction today. The card of the junction as it is now is the current step.
#[component]
pub fn Revisions(vm: Rc<JunctionVm>) -> impl IntoView {
    let watch = Watch::new(vm);
    move || {
        let (v, _) = watch.now();
        let i18n = watch.i18n();
        let last = v.revisions.len().checked_sub(1);
        let cards = v
            .revisions
            .iter()
            .enumerate()
            .rev()
            .map(|(i, r)| {
                let now = Some(i) == last;
                view! {
                    <li class=if now { "rev-card now" } else { "rev-card" } aria-current=now.then_some("step")>
                        <span class="rev-step">{i18n.tr("jn-rev-step", &Args::new().num("n", r.step as i64))}</span>
                        <span class="rev-what">{watch.say(&r.label)}</span>
                    </li>
                }
            })
            .collect_view();
        let today = v.revisions.is_empty();
        view! {
            {cards}
            <li class=if today { "rev-card base now" } else { "rev-card base" } aria-current=today.then_some("step")>
                <span class="rev-what">{watch.tr("city-junction-today")}</span>
            </li>
        }
        .into_any()
    }
}

#[cfg(test)]
mod tests {
    use crate::junction::model::read_model::Check;
    use crate::junction::model::*;
    use cityloom_util_text_model::said::Said;
    use cityloom_util_text_model::units::Units;

    use super::*;

    fn arm_view(j: &Junction, bearing: i32) -> crate::junction::model::read_model::ArmView {
        j.view().arms.into_iter().find(|a| a.bearing == bearing).unwrap()
    }

    #[test]
    fn a_crossing_in_stages_says_how_many_and_how_long() {
        let j = Junction::new(0);
        let north = arm_view(&j, 0); // the avenue
        let c = north.crossing.as_ref().unwrap();
        assert_eq!(c.stages, 2);
        assert_eq!(crossing_text(c, Units::Metres, Locale::En), "2 × 9.0");
        assert_eq!(crossing_text(c, Units::Feet, Locale::En), "2 × 29.5");
        assert_eq!(crossing_text(c, Units::Metres, Locale::FrCa), "2 × 9,0");
    }

    #[test]
    fn a_crossing_in_one_go_says_how_far() {
        let j = Junction::new(0);
        let east = arm_view(&j, 90);
        let c = east.crossing.as_ref().unwrap();
        assert_eq!(c.stages, 1);
        assert_eq!(crossing_text(c, Units::Metres, Locale::En), Units::Metres.number(c.distance_mm));
    }

    fn check(id: &'static str, amount_mm: i32) -> Check {
        Check { id, ok: false, amount_mm, label: Said::new("jn-check-crossing"), detail: Said::new("jn-check-crossing-ok"), profile_figures: vec![] }
    }

    #[test]
    fn a_crossing_check_names_its_length_in_the_units_shown() {
        let en = cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En);
        assert_eq!(check_detail(&check("crossing", 9_000), &en, Units::Metres), "Longest crossing in one go: 9.0 m");
        assert_eq!(check_detail(&check("crossing", 9_000), &en, Units::Feet), "Longest crossing in one go: 29.5 ft");
        let fr = cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa);
        assert_eq!(check_detail(&check("crossing", 9_000), &fr, Units::Metres), "Plus longue traversée d’un seul coup\u{a0}: 9,0\u{a0}m");
    }

    #[test]
    fn other_checks_and_a_crossing_check_without_a_length_say_only_their_detail() {
        let en = cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En);
        assert_eq!(check_detail(&check("turning-speed", 9_000), &en, Units::Metres), "Longest crossing in one go");
        assert_eq!(check_detail(&check("crossing", 0), &en, Units::Metres), "Longest crossing in one go");
    }

    #[test]
    fn the_note_on_conflicts_depends_on_how_the_junction_is_run() {
        let mut j = Junction::new(0); // a signal
        assert_eq!(conflict_note(&j.view()), Some("jn-conflicts-signal"));
        assert!(j.set_control(ALL_WAY_STOP));
        assert_eq!(conflict_note(&j.view()), None);
        assert!(j.set_control(ROUNDABOUT));
        assert_eq!(conflict_note(&j.view()), Some("jn-conflicts-roundabout"));
    }
}
