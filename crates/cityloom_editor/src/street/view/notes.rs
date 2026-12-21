//! The notes beside the street's section: how its width is shared out, how many
//! people it moves, whether it works and what has changed.
//!
//! Every word is a message (`src/street/i18n`). The views ask with `tr`, which
//! is watched, so they are drawn again when the language is switched.

use crate::shared::i18n::{Args, I18n, Locale};
use crate::shared::units::{Units, group_thousands};
use crate::street::vm::text::say;

/// Which way a change goes, as the class of the cell that shows it.
pub fn change_class(delta: i32) -> &'static str {
    match delta {
        d if d > 0 => "up",
        d if d < 0 => "down",
        _ => "zero",
    }
}

/// How capacity has changed, as a percentage of what it was: `+12%`, `\u{2212}8%`, `0`
/// (`+12 %` in French, with a no-break space).
pub fn capacity_change(existing: i32, now: i32, locale: Locale) -> String {
    let d = now - existing;
    // Rounded as `Math.round` does, half toward the larger.
    let pct = if existing != 0 { ((d as f64 * 100.0 / existing as f64) + 0.5).floor() as i32 } else { 0 };
    let percent = if locale == Locale::FrCa { "\u{a0}%" } else { "%" };
    match pct {
        0 => "0".to_string(),
        p if p > 0 => format!("+{p}{percent}"),
        p => format!("\u{2212}{}{percent}", -p),
    }
}

fn plain(i18n: &I18n, key: &str) -> String {
    i18n.tr(key, &Args::new())
}

/// How many checks fail, in words for the status line.
pub fn failing_text(failing: usize, i18n: &I18n) -> String {
    i18n.tr("failing", &Args::new().num("n", failing as i64))
}

// ---- the components ----------------------------------------------------------------------

use std::rc::Rc;

use leptos::prelude::*;

use crate::shared::catalogue::{Mode, mode_key};
use crate::street::vm::StreetVm;
use crate::street::vm::impact::{Impact, Verdict};
use crate::street::vm::watch::SheetWatch;

fn mode_class(mode: crate::shared::catalogue::Mode) -> String {
    serde_json::to_value(mode).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

fn change_cell(delta: i32, text: String) -> impl IntoView {
    view! { <td class=change_class(delta)>{text}</td> }
}

fn units_key(units: Units) -> &'static str {
    match units {
        Units::Metres => "units-metres",
        Units::Feet => "units-feet",
    }
}

/// How the street's width is shared out among the uses, today and in the design.
#[component]
pub fn Space(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    move || {
        let (v, units) = w.now();
        let i18n = w.i18n();
        let locale = i18n.locale();
        let o = &v.outcomes;
        let rows = o
            .share
            .iter()
            .zip(&o.existing_share)
            // the buffers have a row only on a street that has one, today or in the design
            .filter(|(s, ex)| s.mode != Mode::Neutral || s.mm > 0 || ex.mm > 0)
            .map(|(s, ex)| {
                view! {
                    <tr>
                        <td><span class=format!("mc mc-{}", mode_class(s.mode)) aria-hidden="true"></span>{plain(&i18n, mode_key(s.mode))}</td>
                        <td>{units.fine_in(ex.mm, locale)}</td>
                        <td>{units.fine_in(s.mm, locale)}</td>
                        {change_cell(s.mm - ex.mm, units.signed_in(s.mm - ex.mm, locale))}
                    </tr>
                }
            })
            .collect_view();
        let caption = i18n.tr("space-caption", &Args::new().str("units", plain(&i18n, units_key(units))));
        view! {
            <caption class="sr-only">{caption}</caption>
            <thead>
                <tr>
                    <th scope="col">{plain(&i18n, "col-use")}</th>
                    <th scope="col">{plain(&i18n, "col-today")}</th>
                    <th scope="col">{plain(&i18n, "col-design")}</th>
                    <th scope="col">{plain(&i18n, "col-change")}</th>
                </tr>
            </thead>
            <tbody>{rows}</tbody>
        }
        .into_any()
    }
}

/// The width table drawn: a bar to scale for today and, once the design differs, one for the design, each use a
/// segment in its colour, then a legend of the uses the street has, each with its width and its change. Hidden from a
/// screen reader, which reads the table (`Space`) instead.
#[component]
pub fn SpaceBars(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    move || {
        let (v, units) = w.now();
        let i18n = w.i18n();
        let locale = i18n.locale();
        let o = &v.outcomes;
        let changed = o.share.iter().zip(&o.existing_share).any(|(s, ex)| s.mm != ex.mm);
        let bar = |label: &'static str, shares: &[crate::street::model::Share]| {
            let segments = shares
                .iter()
                .filter(|s| s.mm > 0)
                .map(|s| view! { <span class=format!("seg mc-{}", mode_class(s.mode)) style=format!("flex-grow: {}", s.mm)></span> })
                .collect_view();
            view! {
                <span class="space-bar-label">{plain(&i18n, label)}</span>
                <span class="space-bar">{segments}</span>
            }
        };
        let legend = o
            .share
            .iter()
            .zip(&o.existing_share)
            .filter(|(s, ex)| s.mm > 0 || ex.mm > 0)
            .map(|(s, ex)| {
                let delta = s.mm - ex.mm;
                view! {
                    <span class="leg">
                        <span class=format!("mc mc-{}", mode_class(s.mode))></span>
                        {plain(&i18n, mode_key(s.mode))}
                        " "
                        <b>{units.length_fine_in(s.mm, locale)}</b>
                        {(delta != 0).then(|| view! { " " <span class=change_class(delta)>{units.signed_in(delta, locale)}</span> })}
                    </span>
                }
            })
            .collect_view();
        view! {
            <div class="space-bars" aria-hidden="true">
                <div class="bars">
                    {bar("col-today", &o.existing_share)}
                    {changed.then(|| bar("col-design", &o.share))}
                </div>
                <div class="legend">{legend}</div>
            </div>
        }
    }
}

/// People moved drawn: the design's figure, and its change from today. Hidden from a screen reader, which reads the
/// table (`Capacity`) instead.
#[component]
pub fn CapacityFigure(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    move || {
        let v = w.view();
        let i18n = w.i18n();
        let locale = i18n.locale();
        let (now, today) = (v.outcomes.capacity_pph, v.outcomes.existing_capacity_pph);
        let figure = i18n.tr("capacity-figure", &Args::new().str("n", group_thousands(now.into(), locale)));
        let from = if now == today {
            plain(&i18n, "capacity-same")
        } else {
            i18n.tr("capacity-from", &Args::new().str("change", capacity_change(today, now, locale)).str("today", group_thousands(today.into(), locale)))
        };
        view! {
            <div class="cap-figure" aria-hidden="true">
                <p class="cap-big">{figure}</p>
                <p class=format!("cap-from {}", change_class(now - today))>{from}</p>
            </div>
        }
    }
}

/// What the last change did to the street: a line on the checks as a whole first, then the width each use gained or
/// lost, then the design checks that now pass and the ones that now fail, apart. It sits in a live region that is polite, and
/// the view-model shows a change only after the edits have settled, so it never talks over typing.
#[component]
pub fn LastChange(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    move || {
        let (units, i18n) = (w.units(), w.i18n());
        let Some(impact) = w.impact() else {
            return view! { <p class="fine impact-empty">{plain(&i18n, "st-impact-empty")}</p> }.into_any();
        };
        let headline = say(&i18n, units, &impact.headline);
        // The verdict leads: it answers what the change did; the detail follows. A change with no effect has none.
        let verdict = (!impact.is_empty()).then(|| {
            let class = match impact.verdict {
                Verdict::Improved => "improved",
                Verdict::Regressed => "regressed",
                Verdict::Mixed => "mixed",
                Verdict::Unchanged => "unchanged",
            };
            view! { <p class=format!("impact-verdict {class}")>{say(&i18n, units, &impact.verdict_said())}</p> }
        });
        view! {
            {verdict}
            <p class="impact-what">{headline}</p>
            {impact_details(&i18n, units, &impact, SubHeading::H3)}
        }
        .into_any()
    }
}

/// The level of the headings `impact_details` puts over its lists: one under the heading of where it is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubHeading {
    /// Under the Notes tray's card (an `h2`).
    H3,
    /// Under the Transform dialog's "What changes" (an `h4`).
    H5,
}

/// What a change did, after its headline: the width each use gained or lost, the class it changed to, the design
/// checks that now pass and the ones that now fail; or, for a change with no effect, a line that says so.
pub fn impact_details(i18n: &I18n, units: Units, impact: &Impact, level: SubHeading) -> AnyView {
    if impact.is_empty() {
        return view! { <p class="impact-none">{plain(i18n, "impact-no-effect")}</p> }.into_any();
    }
    let heading = |key: &'static str| {
        let text = plain(i18n, key);
        match level {
            SubHeading::H3 => view! { <h3 class="impact-sub">{text}</h3> }.into_any(),
            SubHeading::H5 => view! { <h5 class="impact-sub">{text}</h5> }.into_any(),
        }
    };
    let uses = (!impact.uses.is_empty()).then(|| {
        let items = impact
            .uses
            .iter()
            .map(|u| view! { <li><span class=format!("mc mc-{}", mode_class(u.mode)) aria-hidden="true"></span>{say(i18n, units, &u.said())}</li> })
            .collect_view();
        view! {
            {heading("impact-space-heading")}
            <ul class="impact-uses">{items}</ul>
        }
    });
    let class = impact.class.as_ref().map(|c| view! { <p class="impact-class">{say(i18n, units, c)}</p> });
    let checks = |key: &'static str, ok: bool, list: &[crate::shared::said::Said]| {
        (!list.is_empty()).then(|| {
            let items =
                list.iter().map(|s| view! { <li class=if ok { "ok" } else { "bad" }>{icon(ok)}<div><b>{say(i18n, units, s)}</b></div></li> }).collect_view();
            view! {
                {heading(key)}
                <ul class="checks impact-checks">{items}</ul>
            }
        })
    };
    view! {
        {uses}
        {class}
        {checks("impact-passing-heading", true, &impact.now_passing)}
        {checks("impact-failing-heading", false, &impact.now_failing)}
    }
    .into_any()
}

/// How many people the street moves in an hour, today and in the design.
#[component]
pub fn Capacity(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    move || {
        let v = w.view();
        let i18n = w.i18n();
        let locale = i18n.locale();
        let o = &v.outcomes;
        view! {
            <caption class="sr-only">{plain(&i18n, "capacity-caption")}</caption>
            <thead>
                <tr>
                    <th scope="col"><span class="sr-only">{plain(&i18n, "col-measure")}</span></th>
                    <th scope="col">{plain(&i18n, "col-today")}</th>
                    <th scope="col">{plain(&i18n, "col-design")}</th>
                    <th scope="col">{plain(&i18n, "col-change")}</th>
                </tr>
            </thead>
            <tbody>
                <tr>
                    <td>{plain(&i18n, "capacity-row")}</td>
                    <td>{group_thousands(o.existing_capacity_pph.into(), locale)}</td>
                    <td>{group_thousands(o.capacity_pph.into(), locale)}</td>
                    {change_cell(o.capacity_pph - o.existing_capacity_pph, capacity_change(o.existing_capacity_pph, o.capacity_pph, locale))}
                </tr>
            </tbody>
        }
        .into_any()
    }
}

fn icon(ok: bool) -> impl IntoView {
    let d = if ok { "M2.5 8.5 6.5 12.5 13.5 3.5" } else { "M3 3l10 10M13 3 3 13" };
    view! { <svg viewBox="0 0 16 16" aria-hidden="true"><path d=d/></svg> }
}

/// Whether the street works, one line to a check, then one line to each area it is inside.
#[component]
pub fn Checks(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    move || {
        let (v, units) = w.now();
        let i18n = w.i18n();
        let goal = w.vm_goal().get();
        let folded = !w.passes().shown();
        // What fails first, then what passes, folded until asked for; each keeps its order.
        let (bad, ok): (Vec<_>, Vec<_>) = v.checks.iter().partition(|c| !c.ok);
        let row = |c: &crate::street::model::Check| {
            let marked = goal.is_some_and(|g| g.bears_on(c.id));
            view! {
                <li class=if c.ok { "ok" } else { "bad" } class:goal=marked hidden=c.ok && folded>
                    {icon(c.ok)}
                    <div>
                        <b>{say(&i18n, units, &crate::street::vm::text::check_label(c))}<span class="sr-only">{plain(&i18n, if c.ok { "check-passes" } else { "check-fails" })}</span>{marked.then(|| view! { <span class="goal-mark">{plain(&i18n, "goal-check-mark")}</span> })}</b>
                        <span>{say(&i18n, units, &c.detail)}</span>
                        {c.standard.as_ref().map(|s| view! { <span class="check-standard">{say(&i18n, units, s)}</span> })}
                        {crate::shared::sources_view::source_note_under(c.id, &c.profile_figures, &say(&i18n, units, &crate::street::vm::text::check_label(c)), &i18n, units)}
                    </div>
                </li>
            }
        };
        let (editor_bad, editor_ok) = (bad.into_iter().map(row).collect_view(), ok.into_iter().map(row).collect_view());
        let (bad_areas, ok_areas): (Vec<_>, Vec<_>) = w.area_checks().into_iter().partition(|f| !f.ok());
        let area_row = |f: crate::restriction::model::Finding| {
            let state = if f.ok() { "check-passes" } else { "check-fails" };
            let detail = f.detail().iter().map(|s| say(&i18n, units, s)).collect::<Vec<_>>().join(" ");
            view! {
                <li class=if f.ok() { "ok" } else { "bad" } hidden=f.ok() && folded>
                    {icon(f.ok())}
                    <div>
                        <b>{say(&i18n, units, &f.label())}<span class="sr-only">{plain(&i18n, state)}</span></b>
                        <span>{detail}</span>
                    </div>
                </li>
            }
        };
        let bad_areas = bad_areas.into_iter().map(area_row).collect_view();
        let ok_areas = ok_areas.into_iter().map(area_row).collect_view();
        // The area rules' failures join the street's, ahead of every pass.
        view! { {editor_bad}{bad_areas}{editor_ok}{ok_areas} }
    }
}

/// Under the checks: the button that shows or folds the passing ones (and, when all pass, a line that says so).
#[component]
pub fn PassingChecks(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    move || {
        let checks = &w.view().checks;
        let areas = w.area_checks();
        let all = checks.len() + areas.len();
        let passing = checks.iter().filter(|c| c.ok).count() + areas.iter().filter(|f| f.ok()).count();
        crate::shared::check_fold::passing_toggle(w.passes(), passing, all, &w.i18n())
    }
}

/// The planning goal's picker and guidance (#72).
#[component]
pub fn GoalGuide(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    view! {
        {move || crate::shared::goals_view::goal_picker(w.vm_goal(), &w.i18n())}
        {move || crate::shared::goals_view::goal_guidance(w.vm_goal().get(), crate::shared::goals::Place::Street, &w.i18n(), None)}
    }
}

/// Where the Transform dialog's transit measures come from: the Atlas toolbox, for their codes and names only.
#[component]
pub fn AtlasSource(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    move || {
        let (units, i18n) = (w.units(), w.i18n());
        crate::shared::sources_view::source_note("atlas-measure", &plain(&i18n, "st-transit-heading"), &i18n, units)
    }
}

fn failing(w: &SheetWatch) -> usize {
    w.view().checks.iter().filter(|c| !c.ok).count() + w.area_checks().iter().filter(|f| !f.ok()).count()
}

/// The button under the drawing that says how many checks fail and goes to them.
#[component]
pub fn FitChecks(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    let go = move |_| {
        let doc = document();
        let click = |id: &str| {
            if let Some(el) = doc.get_element_by_id(id) {
                leptos::wasm_bindgen::JsCast::unchecked_into::<leptos::web_sys::HtmlElement>(el).click();
            }
        };
        if doc.document_element().is_some_and(|r| r.get_attribute("data-notes").as_deref() == Some("closed")) {
            click("notes-toggle");
        }
        click("t-checks");
        if let Some(tab) = doc.get_element_by_id("t-checks") {
            let _ = leptos::wasm_bindgen::JsCast::unchecked_into::<leptos::web_sys::HtmlElement>(tab).focus();
        }
    };
    view! {
        <button type="button" id="fit-checks" class="fit-checks" hidden=move || failing(&w) == 0 on:click=go>
            {move || failing_text(failing(&w), &w.i18n())}
        </button>
    }
}

/// The count of failing checks on the Checks tab.
#[component]
pub fn ChecksBadge(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    view! {
        <span class="tab-n" id="checks-n" hidden=move || failing(&w) == 0>
            {move || (failing(&w) > 0).then(|| view! { {failing(&w)}<span class="sr-only">{plain(&w.i18n(), "badge-fail")}</span> })}
        </span>
    }
}

/// What has been changed, from the street as it is today: a card per change, the newest first, over a card for the
/// street today. The card of the street as it is now is the current step.
#[component]
pub fn Revisions(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    move || {
        let (v, units) = w.now();
        let i18n = w.i18n();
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
                        <span class="rev-step">{i18n.tr("rev-step", &Args::new().num("n", r.step as i64))}</span>
                        <span class="rev-what">{say(&i18n, units, &r.label)}</span>
                    </li>
                }
            })
            .collect_view();
        let today = v.revisions.is_empty();
        view! {
            {cards}
            <li class=if today { "rev-card base now" } else { "rev-card base" } aria-current=today.then_some("step")>
                <span class="rev-what">{plain(&i18n, "street-today")}</span>
            </li>
        }
        .into_any()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::catalogue::{KINDS, REGIONS, Side};
    use crate::street::model::{Check, Editor, View};
    use crate::street::vm::text::say_now;

    fn en() -> Rc<I18n> {
        crate::i18n_for(Locale::En)
    }

    fn fr() -> Rc<I18n> {
        crate::i18n_for(Locale::FrCa)
    }

    #[test]
    fn a_change_goes_up_down_or_nowhere() {
        assert_eq!((change_class(5), change_class(-5), change_class(0)), ("up", "down", "zero"));
    }

    #[test]
    fn capacity_changes_as_a_percentage_of_what_it_was() {
        assert_eq!(capacity_change(1_000, 1_120, Locale::En), "+12%");
        assert_eq!(capacity_change(1_000, 920, Locale::En), "\u{2212}8%");
        assert_eq!(capacity_change(1_000, 1_000, Locale::En), "0");
        assert_eq!(capacity_change(1_000, 1_004, Locale::En), "0");
        assert_eq!(capacity_change(0, 500, Locale::En), "0");
        // A half rounds toward the larger, as it always has on this page.
        assert_eq!(capacity_change(1_000, 1_005, Locale::En), "+1%");
        assert_eq!(capacity_change(1_000, 995, Locale::En), "0");
    }

    fn check<'a>(v: &'a View, id: &str) -> &'a Check {
        v.checks.iter().find(|c| c.id == id).unwrap()
    }

    fn detail(v: &View, id: &str, i18n: &I18n) -> String {
        say_now(i18n, Units::Metres, &check(v, id).detail)
    }

    fn label(v: &View, id: &str, i18n: &I18n) -> String {
        say_now(i18n, Units::Metres, &check(v, id).label)
    }

    /// Two driving lanes running against the side the region drives on.
    fn against_traffic() -> Editor {
        let mut e = Editor::new(0);
        let lanes: Vec<u32> = e.view().segments.iter().filter(|s| KINDS[s.kind].id == "travel").map(|s| s.uid).collect();
        e.set_direction(lanes[0], Some(0));
        e.set_direction(lanes[1], Some(1));
        e
    }

    #[test]
    fn the_fit_check_says_whether_the_street_is_full_has_room_or_is_too_wide() {
        let mut e = Editor::new(0);
        let v = e.view();
        assert_eq!(detail(&v, "fits", &en()), "Every metre is used");
        let first = v.segments[0].uid;
        e.remove(first);
        let v = e.view();
        assert_eq!(detail(&v, "fits", &en()), "3.3 m left to use");
        let mut e = Editor::new(0);
        e.set_width(first, 3_800);
        let v = e.view();
        assert_eq!(detail(&v, "fits", &en()), "0.5 m too wide. Narrow or remove a piece.");
    }

    #[test]
    fn the_access_check_names_the_lane_width_it_asks_for() {
        let v = Editor::new(0).view();
        let said = detail(&v, "access", &en());
        assert!(said.starts_with(if check(&v, "access").ok { "A lane of " } else { "No lane of " }) && said.ends_with(" or more"), "{said}");
    }

    #[test]
    fn every_check_has_the_label_and_the_detail_it_always_had() {
        let mut e = Editor::new(0);
        let v = e.view();
        let labels: Vec<String> = ["fits", "edges", "access", "side"].iter().map(|id| label(&v, id, &en())).collect();
        assert_eq!(labels, ["Fits the street width", "Sidewalk on both sides", "Room for emergency vehicles", "Traffic keeps right"]);
        assert_eq!(detail(&v, "edges", &en()), "Both sides");
        assert_eq!(detail(&v, "side", &en()), "Lanes run the way this region drives");
        // A sidewalk taken away from one side.
        let first = v.segments[0].uid;
        e.remove(first);
        assert_eq!(detail(&e.view(), "edges", &en()), "One side has no sidewalk");
        let v = against_traffic().view();
        assert_eq!(detail(&v, "side", &en()), "A lane runs against traffic that keeps right");
        assert!(!check(&v, "side").ok);
        // Traffic on the left.
        let mut e = Editor::new(0);
        e.set_region(REGIONS.iter().position(|r| r.drive_side == Side::Left).unwrap());
        assert_eq!(label(&e.view(), "side", &en()), "Traffic keeps left");
        assert_eq!(detail(&Editor::new(3).view(), "edges", &en()), "A freeway has no sidewalks");
    }

    #[test]
    fn the_status_line_counts_failing_checks() {
        assert_eq!(failing_text(1, &en()), "1 check fails");
        assert_eq!(failing_text(3, &en()), "3 checks fail");
    }

    #[test]
    fn checks_failing_counts_read_right_in_both_languages() {
        assert_eq!(failing_text(1, &en()), "1 check fails");
        assert_eq!(failing_text(2, &en()), "2 checks fail");
        assert_eq!(failing_text(0, &fr()), "0 vérification échoue");
        assert_eq!(failing_text(1, &fr()), "1 vérification échoue");
        assert_eq!(failing_text(2, &fr()), "2 vérifications échouent");
    }

    #[test]
    fn the_checks_are_said_in_french() {
        let mut e = Editor::new(0);
        let v = e.view();
        assert_eq!(detail(&v, "fits", &fr()), "Chaque mètre est utilisé");
        let said = detail(&v, "access", &fr());
        assert!(said.starts_with(if check(&v, "access").ok { "Une voie de " } else { "Aucune voie de " }) && said.ends_with("\u{a0}m ou plus"), "{said}");
        let labels: Vec<String> = ["fits", "edges", "access", "side"].iter().map(|id| label(&v, id, &fr())).collect();
        assert_eq!(
            labels,
            ["Respecte la largeur de la rue", "Trottoir des deux côtés", "Place pour les véhicules d’urgence", "La circulation se fait à droite"]
        );
        assert_eq!(detail(&v, "edges", &fr()), "Des deux côtés");
        assert_eq!(detail(&v, "side", &fr()), "Les voies vont dans le sens de la circulation de cette région");
        let first = v.segments[0].uid;
        e.set_width(first, 3_800);
        assert_eq!(detail(&e.view(), "fits", &fr()), "0,5\u{a0}m de trop. Rétrécissez ou retirez un élément.");
        let mut e = Editor::new(0);
        e.remove(first);
        let v = e.view();
        assert_eq!(detail(&v, "fits", &fr()), "Il reste 3,3\u{a0}m à utiliser");
        assert_eq!(detail(&v, "edges", &fr()), "Un côté n’a pas de trottoir");
        assert_eq!(detail(&Editor::new(3).view(), "edges", &fr()), "Une autoroute n’a pas de trottoir");
        assert_eq!(detail(&against_traffic().view(), "side", &fr()), "Une voie circule à contre-sens de la circulation, qui se fait à droite");
    }

    #[test]
    fn a_percentage_is_written_the_french_way_in_french() {
        assert_eq!(capacity_change(1_000, 1_120, Locale::FrCa), "+12\u{a0}%");
        assert_eq!(capacity_change(1_000, 920, Locale::FrCa), "\u{2212}8\u{a0}%");
        assert_eq!(capacity_change(1_000, 1_000, Locale::FrCa), "0");
    }
}
