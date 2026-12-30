//! The panel beside the plan: what is selected, and the controls to change it.
//! Every control reads the model's view and edits through the model; a control
//! that stays on the panel keeps its element, and so its focus, across edits.
//! Its words are asked for in the views' closures, so they follow a switch of language.

use std::rc::Rc;

use cityloom_ui::{FieldNames, NumberField, RadioGroup, RadioNaming, RadioOption, Section, StepButton, Stepper, Unit, tick};
use design_system_cityloom::{DataTable, Fold};
use leptos::prelude::*;
use leptos::web_sys::{HtmlElement, HtmlInputElement, HtmlSelectElement};

use crate::junction::draw::phase_svg::phase_drawings;
use crate::junction::model::actuation::{Actuation, ApproachTotals, Field, PhaseTotals};
use crate::junction::model::bicycles;
use crate::junction::model::calls::{CLEARANCE_MM_PER_S, Detection, MAX_CALLS_PER_HOUR, MAX_EXTENSION_S, Totals, WAIT_LIMIT_S, WALK_S};
use crate::junction::model::plans::{DEFAULT_PLAN, DayType, MAX_NAME_CHARS, MAX_PERIODS, MAX_PLANS, MINUTES_A_DAY};
use crate::junction::model::read_model::PeriodView;
use crate::junction::model::read_model::{BusRowView, CallRowView, CrossingView, EmergencyRowView, JView, RideRowView};
use crate::junction::model::signal::Pattern;
use crate::junction::model::transit::{self, Mode};
use crate::junction::model::{
    APPROACH_MAX_MM, APPROACH_MIN_MM, APPROACH_STEP_MM, APPROACHES, BEARING_STEP, CONTROLS, CYCLE_MAX_MM, CYCLE_MIN_MM, FILTER_CODE, Item, Junction, LEFT,
    MAX_CORNER_MM, MAX_CROSSING_MM, MAX_SETBACK_MM, MIN_ARMS, MIN_CORNER_MM, MIN_CROSSING_MM, MIN_SEPARATION, MIN_SETBACK_MM, OFFSET_STEP_MM, RING_STEP_MM,
    RULES, STOPS, THROUGH, Target, TimingField, compass_key,
};
use crate::junction::model::{preemption, preemption::Outcome as EmergencyOutcome};
use crate::junction::view::signal_folds::{SignalFold, set_line, shown, warnings, warnings_line};
use crate::junction::view::transit_view::bus_routes;
use crate::junction::view::turns::turn_glyph;
use crate::junction::vm::JunctionVm;
use crate::junction::vm::watch::Watch;
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::Said;
use cityloom_util_text_model::units::{Units, parse_number};
use cityloom_util_view::locked::locked;

// ---- text the panel is made of ---------------------------------------------

/// The message of a lane's turn button, for a screen reader: "Lane 1 to Main Street (south), straight on".
fn dest_key(class: u8) -> &'static str {
    match class {
        LEFT => "jn-insp-dest-left",
        THROUGH => "jn-insp-dest-through",
        _ => "jn-insp-dest-right",
    }
}

/// The message of where a lane goes, at the start of a sentence: "Straight on to Main Street (south)".
fn goes_key(class: u8) -> &'static str {
    match class {
        LEFT => "jn-insp-goes-left",
        THROUGH => "jn-insp-goes-through",
        _ => "jn-insp-goes-right",
    }
}

/// Where a lane goes, as its option says it: "Straight on to Main Street (south)", and why it cannot when
/// the street's traffic only comes in.
pub fn goes_text(i18n: &I18n, class: u8, street: String, open: bool) -> String {
    let goes = i18n.tr(goes_key(class), &Args::new().str("street", street));
    if open { goes } else { i18n.tr("jn-insp-one-way-in", &Args::new().str("goes", goes)) }
}

/// The message of where a lane sits among its street's lanes, when that is worth saying.
fn lane_note(lanes: usize, i: usize) -> Option<&'static str> {
    if lanes == 1 {
        Some("jn-insp-lane-only")
    } else if i == 0 {
        Some("jn-insp-lane-middle")
    } else if i + 1 == lanes {
        Some("jn-insp-lane-curb")
    } else {
        None
    }
}

/// What the Crossing section says about the crossing as it stands, in the language of the page.
pub fn crossing_range(c: &CrossingView, i18n: &I18n, units: Units) -> String {
    let locale = i18n.locale();
    let how = if c.stages > 1 {
        i18n.tr("jn-insp-crossing-stages", &Args::new().num("n", c.stages as i64).str("length", units.length_in(c.stage_mm, locale)))
    } else {
        i18n.tr("jn-insp-crossing-one-go", &Args::new().str("length", units.length_in(c.distance_mm, locale)))
    };
    if c.too_far { i18n.tr("jn-insp-too-far", &Args::new().str("crossing", how)) } else { how }
}

/// The lengths a field takes, as the arguments of a message.
fn range_args(i18n: &I18n, units: Units, lo: i32, hi: i32) -> Args {
    let locale = i18n.locale();
    Args::new().str("min", units.length_in(lo, locale)).str("max", units.length_in(hi, locale))
}

fn range_text(i18n: &I18n, units: Units, lo: i32, hi: i32) -> String {
    i18n.tr("jn-insp-range", &range_args(i18n, units, lo, hi))
}

// ---- words, asked for where the view draws them ----------------------------------

/// A message of the panel, as a view draws it, drawn again when the language changes. Every word of the
/// panel is this one closure type, so the views are not made again for each.
fn words(w: Watch, key: &'static str) -> impl Fn() -> String + Copy + Send + Sync + 'static {
    move || w.tr(key)
}

/// A message of the panel with its arguments, drawn again when the language changes.
fn tr(w: Watch, key: &str, args: Args) -> String {
    w.i18n().tr(key, &args)
}

/// A length in the units shown and the language of the page.
fn length(w: Watch, mm: i32) -> String {
    w.units().length_in(mm, w.i18n().locale())
}

/// A message about one length.
fn with_length(w: Watch, key: &str, name: &'static str, mm: i32) -> String {
    tr(w, key, Args::new().str(name, length(w, mm)))
}

/// A stepper's name, for a screen reader: what it does, by how much.
fn stepper(w: Watch, key: &'static str, mm: i32) -> Signal<String> {
    Signal::derive(move || with_length(w, key, "step", mm))
}

// ---- small pieces -------------------------------------------------------------

fn btn_icon(plus: bool) -> impl IntoView {
    let d = if plus { "M3 8h10M8 3v10" } else { "M3.5 3.5l9 9M12.5 3.5l-9 9" };
    view! { <svg class="btn-ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false"><path d=d/></svg> }
}

/// A checkbox-like button in a list of options.
fn option_btn(
    checked: impl Fn() -> bool + Send + Sync + 'static,
    disabled: impl Fn() -> bool + Send + Sync + 'static,
    glyph: AnyView,
    name: impl Fn() -> String + Send + Sync + 'static,
    on_click: impl Fn() + 'static,
) -> AnyView {
    option_view(Signal::derive(checked), Signal::derive(disabled), glyph, Signal::derive(name), Box::new(on_click))
}

/// The markup of an option, made once for every option of the panel.
fn option_view(checked: Signal<bool>, disabled: Signal<bool>, glyph: AnyView, name: Signal<String>, on_click: Box<dyn Fn()>) -> AnyView {
    view! {
        <li>
            <button
                type="button"
                class="opt"
                role="checkbox"
                aria-checked=move || checked.get().to_string()
                tabindex="0"
                disabled=move || disabled.get()
                on:click=move |_| on_click()
            >
                {glyph}<span>{move || name.get()}</span>{tick()}
            </button>
        </li>
    }
    .into_any()
}

/// A section with a heading (a message) and its contents.
fn section(w: Watch, id: &'static str, heading: &'static str, body: impl IntoView + 'static) -> impl IntoView {
    view! { <Section id=id heading=Signal::derive(words(w, heading))>{body}</Section> }
}

/// A section whose body is a list, too wide for the control column: its name is above it and the list spans both columns.
fn wide_section(w: Watch, id: &'static str, heading: &'static str, body: impl IntoView + 'static) -> impl IntoView {
    view! { <Section id=id heading=Signal::derive(words(w, heading)) span=true>{body}</Section> }
}

/// A section of editing controls: offered disabled on a junction shown read-only (`cityloom_util_view::locked`).
fn edit_section(w: Watch, id: &'static str, heading: &'static str, body: impl IntoView + 'static) -> AnyView {
    locked(w.read_only(), section(w, id, heading, body))
}

/// As `edit_section`, across both columns: a list of choices too long for the control column.
fn wide_edit_section(w: Watch, id: &'static str, heading: &'static str, body: impl IntoView + 'static) -> AnyView {
    locked(w.read_only(), wide_section(w, id, heading, body))
}

fn hint(text: Signal<String>) -> impl IntoView {
    move || {
        let t = text.get();
        (!t.is_empty()).then(|| view! { <p class="insp-range">{t}</p> })
    }
}

/// What a number field with steppers is made of. The values are read as the
/// panel is drawn; the steppers and the typed value are told what to do.
struct Num {
    id: &'static str,
    /// The message of the field's heading.
    label: &'static str,
    minus: Signal<String>,
    plus: Signal<String>,
    value: Signal<String>,
    tag: Signal<String>,
    hint: Signal<String>,
}

fn num_field(w: Watch, n: Num, on_step: impl Fn(i32) + 'static, on_set: impl Fn(f64) + 'static) -> AnyView {
    num_view(w, n, Rc::new(on_step), Box::new(on_set))
}

/// The markup of a number field, made once for every field of the panel.
fn num_view(w: Watch, n: Num, on_step: Rc<dyn Fn(i32)>, on_set: Box<dyn Fn(f64)>) -> AnyView {
    let (on_step, on_set) = (StoredValue::new_local(on_step), StoredValue::new_local(on_set));
    let step = Callback::new(move |dir| on_step.with_value(|step| step(dir)));
    let commit = Callback::new(move |typed: String| on_set.with_value(|set| commit_typed(&typed, &**set)));
    let Num { id, label, minus, plus, value, tag, hint: note } = n;
    let hint_id = format!("{id}-hint");
    let described = hint_id.clone();
    let described_by = Signal::derive(move || (!note.get().is_empty()).then(|| described.clone()));
    let field = view! {
        <Stepper less=minus more=plus on_step=step>
            <NumberField value=value unit=Unit { word: tag, marks_long: true } commit=commit on_step=step names=FieldNames::default().labelled_by(id).described_by(described_by)/>
        </Stepper>
        {hint_with_id(note, hint_id)}
    };
    // Every number field edits: offered disabled on a junction shown read-only.
    edit_section(w, id, label, field)
}

/// A hint that a field is described by.
fn hint_with_id(text: Signal<String>, id: String) -> impl IntoView {
    move || {
        let t = text.get();
        (!t.is_empty()).then(|| view! { <p class="insp-range" id=id.clone()>{t}</p> })
    }
}

// The step an arrow key makes in a number field, as the browser's spinner did.
pub use cityloom_ui::keys::step_key;

/// Hands what was typed (a comma or a point for the decimal mark) to `set`;
/// false when it is not a number.
pub fn commit_typed(typed: &str, set: &dyn Fn(f64)) -> bool {
    let Some(v) = parse_number(typed) else { return false };
    set(v);
    true
}

/// Sets the cycle track's width from what was typed, in the units shown; false when it is not a number.
#[cfg(test)]
pub fn commit_cycle(w: Watch, typed: &str) -> bool {
    commit_typed(typed, &|v| set_cycle_width(w, v))
}

/// Turns a street to the degrees typed: a fraction is rounded, and the model snaps it to its step.
#[cfg(test)]
pub fn commit_bearing(w: Watch, uid: u32, typed: &str) -> bool {
    commit_typed(typed, &|v| set_bearing_degrees(w, uid, v))
}

fn set_bearing_degrees(w: Watch, uid: u32, degrees: f64) {
    w.edit(|j| j.set_bearing(uid, degrees.round() as i32));
}

fn set_cycle_width(w: Watch, typed: f64) {
    w.edit(|j| j.set_cycle(Some(w.units_now().mm(typed))));
}

fn derived(w: Watch, f: impl Fn(&JView, Units) -> String + Send + Sync + 'static) -> Signal<String> {
    Signal::derive(move || f(&w.view(), w.units()))
}

/// A hint of the lengths a field takes.
fn range_hint(w: Watch, lo: i32, hi: i32) -> Signal<String> {
    Signal::derive(move || range_text(&w.i18n(), w.units(), lo, hi))
}

/// A length in the field's units, to `places`, of whatever `mm` reads.
fn length_signal(w: Watch, places: usize, mm: impl Fn(&JView) -> i32 + Send + Sync + 'static) -> Signal<String> {
    derived(w, move |v, u| u.fixed_in(mm(v), places, w.i18n().locale()))
}

fn unit_tag(w: Watch) -> Signal<String> {
    Signal::derive(move || w.units().word().to_string())
}

// ---- the junction's own controls ------------------------------------------------

fn ring_size(w: Watch) -> impl IntoView {
    let spec = Num {
        id: "i-h-ring",
        label: "jn-insp-ring-size",
        minus: stepper(w, "jn-insp-smaller", RING_STEP_MM),
        plus: stepper(w, "jn-insp-larger", RING_STEP_MM),
        value: length_signal(w, 1, |v| v.ring.as_ref().map_or(0, |r| r.radius_mm * 2)),
        tag: Signal::derive(move || tr(w, "jn-insp-unit-across", Args::new().str("unit", w.units().word()))),
        hint: derived(w, move |v, _| with_length(w, "jn-insp-ring-hint", "length", v.ring.as_ref().map_or(0, |r| r.floor_mm * 2))),
    };
    num_field(
        w,
        spec,
        move |dir| {
            w.edit(|j| j.step_ring(dir));
        },
        move |v| {
            w.edit(|j| j.set_ring_radius(w.units_now().mm(v / 2.0)));
        },
    )
}

/// The layouts the roundabout could take, as a radio group: the single lane (none) first. The options are keyed by their
/// layout and its name, so they stay while the offered set is the same and the one with the focus keeps it across a choice.
fn turbo_layout(w: Watch) -> impl IntoView {
    type Choice = (Option<usize>, &'static str);
    let choices = Memo::new(move |_| {
        let mut all: Vec<Choice> = vec![(None, "jn-insp-turbo-single")];
        all.extend(w.view().turbo_options.iter().map(|o| (Some(o.layout), o.key)));
        all
    });
    let current = Memo::new(move |_| w.view().turbo.as_ref().map(|t| t.layout));
    // None when the layout in force is not among those offered.
    let chosen = move || choices.with(|all| all.iter().copied().find(|c| c.0 == current.get()));
    edit_section(
        w,
        "i-h-turbo",
        "jn-insp-turbo",
        view! {
            <RadioGroup
                options=choices.into()
                chosen=Signal::derive(chosen)
                draw=move |(_, key): Choice| RadioOption::new(Signal::derive(words(w, key)))
                choose=Callback::new(move |(layout, _): Choice| {
                    w.choose_turbo(layout);
                })
                naming=RadioNaming::default().labelled_by("i-h-turbo")
            />
        },
    )
}

/// The turbo's block: stepped one up or down, with its name between the steps.
fn turbo_size(w: Watch) -> impl IntoView {
    let size = move || w.view().turbo.as_ref().map(|t| w.tr(t.size_key)).unwrap_or_default();
    let can_smaller = move || w.view().turbo.as_ref().is_some_and(|t| t.can_smaller);
    let can_larger = move || w.view().turbo.as_ref().is_some_and(|t| t.can_larger);
    edit_section(
        w,
        "i-h-turbo-size",
        "jn-insp-turbo-size",
        view! {
            <Stepper
                less=StepButton::from(Signal::derive(words(w, "jn-insp-turbo-smaller"))).off(Signal::derive(move || !can_smaller()))
                more=StepButton::from(Signal::derive(words(w, "jn-insp-turbo-larger"))).off(Signal::derive(move || !can_larger()))
                on_step=Callback::new(move |dir| {
                    w.edit(|j| j.step_turbo_size(dir));
                })
                group="i-h-turbo-size"
            >
                <span class="wfield turbo-size">{size}</span>
            </Stepper>
        },
    )
}

/// Which streets are the main road, and the switch to the other pair; only where there is another.
fn turbo_main(w: Watch) -> impl IntoView {
    let can_switch = Memo::new(move |_| w.view().turbo.as_ref().is_some_and(|t| t.can_switch_main));
    let which = move || {
        let v = w.view();
        let name = |uid: u32| v.arms.iter().find(|a| a.uid == uid).map(|a| w.say(&a.label)).unwrap_or_default();
        v.turbo.as_ref().map(|t| tr(w, "jn-insp-turbo-main-is", Args::new().str("from", name(t.main[0])).str("to", name(t.main[1])))).unwrap_or_default()
    };
    let moves_lanes = move || w.view().turbo.as_ref().is_some_and(|t| t.main_switch_moves_lanes);
    let label = move || w.tr(if moves_lanes() { "jn-insp-turbo-main-swap" } else { "jn-insp-turbo-main-switch" });
    move || {
        can_switch.get().then(|| {
            edit_section(
                w,
                "i-h-turbo-main",
                "jn-insp-turbo-main",
                view! {
                    <p class="insp-range">{which}</p>
                    <button type="button" class="btn btn--outline" on:click=move |_| { w.edit(|j| j.switch_turbo_main()); }>{label}</button>
                },
            )
        })
    }
}

/// The cycle track's width; `note` is the message of its hint, which says what the width costs.
fn cycle_width(w: Watch, note: &'static str) -> impl IntoView {
    let spec = Num {
        id: "i-h-cycle-width",
        label: "jn-insp-track-width",
        minus: stepper(w, "jn-insp-narrower", RING_STEP_MM),
        plus: stepper(w, "jn-insp-wider", RING_STEP_MM),
        value: length_signal(w, 1, |v| v.ring.as_ref().and_then(|r| r.cycle_mm).unwrap_or(0)),
        tag: unit_tag(w),
        hint: Signal::derive(move || tr(w, note, range_args(&w.i18n(), w.units(), CYCLE_MIN_MM, CYCLE_MAX_MM))),
    };
    num_field(
        w,
        spec,
        move |dir| {
            w.edit(|j| j.step_cycle(dir));
        },
        move |v| set_cycle_width(w, v),
    )
}

/// What the bus lane across a roundabout's island is.
fn bus_note(w: Watch) -> Option<String> {
    w.view().bus.as_ref().map(|b| with_length(w, "jn-insp-bus-note", "width", b.width_mm))
}

fn bus_choice(w: Watch) -> impl IntoView {
    let options = move || {
        let v = w.view();
        let cur = v.bus.as_ref().map(|b| (b.from.min(b.to), b.from.max(b.to)));
        v.bus_options
            .iter()
            .map(|o| {
                let (a, b) = (o.a, o.b);
                view! { <option value=format!("{a}-{b}") prop:selected=cur == Some((a, b))>{w.say(&o.label)}</option> }
            })
            .collect_view()
    };
    let none_selected = move || w.view().bus.is_none();
    let note = Signal::derive(move || bus_note(w).unwrap_or_else(|| w.tr("jn-insp-bus-offer")));
    wide_edit_section(
        w,
        "i-h-bus",
        "jn-insp-bus-across",
        view! {
            <select
                aria-labelledby="i-h-bus"
                on:change=move |ev| {
                    let value = event_target_value(&ev);
                    let pair = value.split_once('-').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)));
                    w.edit(|j| j.set_bus(pair));
                }
            >
                <option value="" prop:selected=none_selected>{words(w, "jn-insp-bus-none")}</option>
                {options}
            </select>
            {hint(note)}
        },
    )
}

fn cycle_track(w: Watch, cycle: Memo<bool>) -> impl IntoView {
    edit_section(
        w,
        "i-h-cycle",
        "jn-insp-cycle",
        view! {
            <ul class="opts">
                {option_btn(
                    move || cycle.get(),
                    || false,
                    ().into_any(),
                    words(w, "jn-insp-cycle-option"),
                    move || {
                        w.edit(|j| j.set_cycle_track(!cycle.get_untracked()));
                    },
                )}
            </ul>
        },
    )
}

/// The switch that raises the whole junction to sidewalk height.
fn raised_table(w: Watch, raised: Memo<bool>) -> impl IntoView {
    edit_section(
        w,
        "i-h-raised",
        "jn-insp-raised",
        view! {
            <ul class="opts">
                {option_btn(
                    move || raised.get(),
                    || false,
                    ().into_any(),
                    words(w, "jn-insp-raised-option"),
                    move || {
                        w.edit(|j| j.set_raised(!raised.get_untracked()));
                    },
                )}
            </ul>
        },
    )
}

/// The junction's control, and what only a roundabout has.
fn control_section(w: Watch) -> impl IntoView {
    let ring = Memo::new(move |_| w.view().ring.is_some());
    let cycle = Memo::new(move |_| w.view().ring.as_ref().is_some_and(|r| r.cycle_mm.is_some()));
    let raised = Memo::new(move |_| w.view().raised);
    let single = Memo::new(move |_| w.view().traffic_arms <= 1);
    let turbo = Memo::new(move |_| w.view().turbo.is_some());
    let offers = Memo::new(move |_| !w.view().turbo_options.is_empty());
    let control = move || {
        if single.get() {
            section(
                w,
                "i-h-control",
                "jn-insp-control",
                view! {
                    <p class="insp-range">{move || tr(w, "jn-insp-control-pedestrian", Args::new().num("n", w.view().traffic_arms as i64))}</p>
                    // A signal suspended keeps its crossings on call: say so, or they would be nowhere to be seen.
                    {move || {
                        let n = w.view().calls_kept;
                        (n > 0).then(|| view! { <p class="insp-range" id="calls-kept">{move || tr(w, "jn-calls-kept", Args::new().num("n", n as i64))}</p> })
                    }}
                },
            )
            .into_any()
        } else {
            wide_edit_section(
                w,
                "i-h-control",
                "jn-insp-control",
                view! {
                    <select
                        aria-labelledby="i-h-control"
                        on:change=move |ev| {
                            if let Ok(i) = event_target_value(&ev).parse::<usize>() {
                                w.edit(|j| j.set_control(i));
                            }
                        }
                    >
                        {CONTROLS
                            .iter()
                            .enumerate()
                            .map(|(i, c)| view! { <option value=i.to_string() prop:selected=move || w.view().control_index == i>{words(w, c.key)}</option> })
                            .collect_view()}
                    </select>
                },
            )
            .into_any()
        }
    };
    view! {
        {control}
        {move || (!ring.get()).then(|| raised_table(w, raised))}
        {move || (ring.get() && offers.get()).then(|| turbo_layout(w))}
        {move || (ring.get() && !turbo.get()).then(|| ring_size(w))}
        {move || turbo.get().then(|| turbo_size(w))}
        {move || turbo.get().then(|| turbo_main(w))}
        {move || ring.get().then(|| cycle_track(w, cycle))}
        {move || (ring.get() && cycle.get()).then(|| cycle_width(w, "jn-insp-track-hint-inside"))}
        {move || (ring.get() && !turbo.get()).then(|| bus_choice(w))}
    }
}

// ---- what is selected ----------------------------------------------------------

fn head(name: impl Fn() -> String + Send + Sync + 'static, sub: impl Fn() -> String + Send + Sync + 'static) -> AnyView {
    head_view(Signal::derive(name), Signal::derive(sub))
}

/// The markup of the panel's heading, made once for every heading.
fn head_view(name: Signal<String>, sub: Signal<String>) -> AnyView {
    view! { <div class="insp-head"><div><h2 class="insp-name">{move || name.get()}</h2><p class="insp-sub">{move || sub.get()}</p></div></div> }.into_any()
}

/// What a level offers for the whole of what it shows, under its name, as the street's piece pane does. Those that edit
/// (`edits`) are offered disabled on a junction shown read-only.
fn actions(w: Watch, edits: bool, buttons: impl IntoView + 'static) -> AnyView {
    locked(edits && w.read_only(), view! { <div class="insp-actions">{buttons}</div> })
}

/// The one action of a level that takes what it shows away.
fn remove_action(w: Watch, label: &'static str, on_click: impl Fn() + 'static) -> AnyView {
    actions(w, true, view! { <button type="button" class="btn btn--outline danger" on:click=move |_| on_click()>{btn_icon(false)}{words(w, label)}</button> })
}

fn bus_panel(w: Watch) -> AnyView {
    let label = move || {
        let v = w.view();
        let Some(b) = v.bus.as_ref() else { return String::new() };
        let pair = (b.from.min(b.to), b.from.max(b.to));
        v.bus_options.iter().find(|o| (o.a, o.b) == pair).map(|o| w.say(&o.label)).unwrap_or_default()
    };
    view! {
        {head(words(w, "jn-insp-bus"), label)}
        {remove_action(w, "jn-insp-bus-remove", move || {
            w.edit(|j| j.set_bus(None));
        })}
        <section class="insp-sec insp-span">
            {hint(Signal::derive(move || bus_note(w).unwrap_or_default()))}
        </section>
    }
    .into_any()
}

fn cycle_panel(w: Watch) -> AnyView {
    view! {
        {head(words(w, "jn-insp-cycle"), words(w, "jn-insp-cycle-sub"))}
        {remove_action(w, "jn-insp-cycle-remove", move || {
            w.edit(|j| j.set_cycle_track(false));
        })}
        {cycle_width(w, "jn-insp-track-hint-crossing")}
    }
    .into_any()
}

/// The junction level: its name and what it is, its control, its streets to go to, and the signal plan.
fn junction_panel(w: Watch) -> AnyView {
    let name = move || w.say(&w.view().name);
    let sub = move || {
        let v = w.view();
        let control = CONTROLS.get(v.control_index).map(|c| w.tr(c.key)).unwrap_or_default();
        tr(w, "jn-insp-junction-sub", Args::new().num("streets", v.arms.len() as i64).str("control", control))
    };
    let streets = move || {
        w.view()
            .arms
            .iter()
            .map(|a| {
                let uid = a.uid;
                let compass = w.tr(compass_key(a.bearing));
                let street = w.say(&a.street);
                view! {
                    <li>
                        <button type="button" class="btn btn--outline jn-go" id=format!("jn-go-{uid}") on:click=move |_| { w.select(Target::Arm(uid)); focus_current(); }>
                            <b>{compass}</b>" "<span>{street}</span>
                        </button>
                    </li>
                }
            })
            .collect_view()
    };
    // Crossings a record kept on call off a signal were taken off as the junction opened: said here until it is edited.
    let dropped = move || {
        let n = w.view().calls_dropped;
        (n > 0).then(|| view! { <p class="insp-range" id="calls-dropped">{move || tr(w, "jn-calls-dropped", Args::new().num("n", n as i64))}</p> })
    };
    view! {
        {head(name, sub)}
        {control_section(w)}
        {dropped}
        {wide_section(w, "i-h-streets", "jn-insp-streets", view! { <ul class="jn-goes">{streets}</ul> })}
        {signal_summary(w)}
        {bus_routes(w, None)}
        <p class="insp-empty jn-tip">{words(w, "jn-insp-empty")}</p>
    }
    .into_any()
}

/// The signal at the junction level: its cycle as one bar of each phase's green, yellow and all-red (seen only: the
/// line under it says it), and the way into the plan, a level of its own.
fn signal_summary(w: Watch) -> impl IntoView {
    move || {
        let v = w.view();
        let s = v.signal.as_ref()?;
        let segments = s
            .phases
            .iter()
            .map(|p| {
                let t = p.timing;
                view! {
                    <span class="g" style=format!("flex-grow: {}", t.transit_lead_s + t.green_s)></span>
                    <span class="a" style=format!("flex-grow: {}", t.yellow_s)></span>
                    <span class="r" style=format!("flex-grow: {}", t.all_red_s)></span>
                }
            })
            .collect_view();
        let line = tr(w, "jn-sig-summary", Args::new().num("seconds", i64::from(s.cycle_s)).num("phases", s.phases.len() as i64));
        Some(section(
            w,
            "i-h-signal",
            "jn-insp-signal",
            view! {
                <div class="jn-cycle-bar" aria-hidden="true">{segments}</div>
                <p class="insp-range">{line}</p>
                {plan_note(w)}
                <button type="button" class="btn btn--outline jn-go" id="jn-go-plan" on:click=move |_| { w.show_plan(); focus_current(); }>
                    {words(w, "jn-path-plan")}
                </button>
            },
        ))
    }
}

/// The id of the path's current step, which takes the focus after a step is pressed.
const PATH_CURRENT: &str = "jn-path-current";

/// Moves the focus to the path's current step once the panel is drawn again: from there Tab enters the level. Not if
/// the person has moved the focus on to another control before that frame (`cityloom_util_view::focus::after_press`).
fn focus_current() {
    cityloom_util_view::focus::after_press(PATH_CURRENT);
}

/// A step of the path: what it says, and where its button goes; none for the last.
type PathStep = (Box<dyn Fn() -> String + Send + Sync>, Option<Target>);

/// The path from the junction to what is chosen: Junction › a street › its crossing or one of its lanes, or Junction ›
/// a corner, the bus lane or the cycle track. Each step before the last is a button to that level.
fn path(w: Watch, kind: Option<&'static str>, uid: u32, lane: usize) -> AnyView {
    let street = move || w.arm(uid, |a| w.say(&a.street)).unwrap_or_default();
    let mut steps: Vec<PathStep> = vec![(Box::new(move || w.tr("jn-path-junction")), Some(Target::None))];
    match kind {
        Some("arm") => steps.push((Box::new(street), None)),
        Some("crossing") => {
            steps.push((Box::new(street), Some(Target::Arm(uid))));
            steps.push((Box::new(move || w.tr("jn-insp-crossing")), None));
        }
        Some("lane") => {
            steps.push((Box::new(street), Some(Target::Arm(uid))));
            steps.push((Box::new(move || tr(w, "jn-path-lane", Args::new().num("n", lane as i64 + 1))), None));
        }
        Some("corner") => steps.push((Box::new(move || w.tr("jn-insp-corner")), None)),
        Some("bus") => steps.push((Box::new(move || w.tr("jn-insp-bus")), None)),
        Some("cycle") => steps.push((Box::new(move || w.tr("jn-insp-cycle")), None)),
        Some("plan") => steps.push((Box::new(move || w.tr("jn-path-plan")), None)),
        _ => {}
    }
    let last = steps.len() - 1;
    let items = steps
        .into_iter()
        .enumerate()
        .map(|(i, (text, to))| {
            if i == last {
                view! { <li><span id=PATH_CURRENT class="path-here" aria-current="location" tabindex="-1">{text}</span></li> }.into_any()
            } else {
                let to = to.unwrap_or(Target::None);
                view! {
                    <li>
                        <button type="button" class="path-step" id=format!("jn-path-up-{i}") on:click=move |_| { w.select(to); focus_current(); }>{text}</button>
                    </li>
                }
                .into_any()
            }
        })
        .collect_view();
    view! { <nav aria-label=move || w.tr("jn-path-label") class="panel-path"><ol>{items}</ol></nav> }.into_any()
}

/// The short tag of the way an arm leaves, or nothing when there is no such arm.
fn compass_tag(w: Watch, arm: Option<&crate::junction::model::read_model::ArmView>) -> String {
    arm.map(|a| w.tr(compass_key(a.bearing))).unwrap_or_default()
}

fn corner_panel(w: Watch, uid: u32) -> AnyView {
    let sub = move || {
        let v = w.view();
        let from = compass_tag(w, v.arms.iter().find(|a| a.uid == uid));
        let to = compass_tag(w, v.corners.iter().find(|c| c.uid == uid).and_then(|c| v.arms.iter().find(|a| a.uid == c.next_uid)));
        tr(w, "jn-arm-to-arm", Args::new().str("from", from).str("to", to))
    };
    let spec = Num {
        id: "i-h-corner",
        label: "jn-insp-curb-radius",
        minus: stepper(w, "jn-insp-tighter", RING_STEP_MM),
        plus: stepper(w, "jn-insp-wider", RING_STEP_MM),
        value: length_signal(w, 1, move |v| v.corners.iter().find(|c| c.uid == uid).map_or(0, |c| c.radius_mm)),
        tag: unit_tag(w),
        hint: derived(w, move |v, u| {
            let speed = v.corners.iter().find(|c| c.uid == uid).map_or(0.0, |c| c.speed_kmh);
            tr(w, "jn-insp-corner-hint", range_args(&w.i18n(), u, MIN_CORNER_MM, MAX_CORNER_MM).num("speed", speed.round() as i64))
        }),
    };
    view! {
        {head(words(w, "jn-insp-corner"), sub)}
        {num_field(
            w,
            spec,
            move |dir| {
                w.edit(|j| j.step_corner(uid, dir));
            },
            move |v| {
                w.edit(|j| j.set_corner(uid, w.units_now().mm(v)));
            },
        )}
        <p class="insp-empty">{words(w, "jn-insp-corner-note")}</p>
        {protected_section(w, uid)}
    }
    .into_any()
}

/// One street a lane may go to, as a turn button on its row.
fn dest_button(w: Watch, uid: u32, lane: usize, to: u32) -> impl IntoView {
    let v = w.view_now();
    let class = v.arms.iter().find(|a| a.uid == uid).and_then(|a| a.lanes.get(lane)).and_then(|l| l.dests.iter().find(|d| d.uid == to)).map_or(0, |d| d.class);
    let label =
        move || w.arm(uid, |a| a.lanes.get(lane).and_then(|l| l.dests.iter().find(|d| d.uid == to)).map(|d| w.say(&d.label))).flatten().unwrap_or_default();
    let tag = move || compass_tag(w, w.view().arms.iter().find(|x| x.uid == to));
    let state = move || {
        w.arm(uid, |a| a.lanes.get(lane).and_then(|l| l.dests.iter().find(|d| d.uid == to).map(|d| (d.on, d.open, l.bad))))
            .flatten()
            .unwrap_or((false, false, false))
    };
    let name = move || tr(w, dest_key(class), Args::new().num("n", lane as i64 + 1).str("street", label()));
    let fixed = move || w.arm(uid, |a| a.lanes.get(lane).is_some_and(|l| l.fixed)).unwrap_or(false);
    view! {
        <button
            type="button"
            class=move || {
                let (on, _, bad) = state();
                // ` read-only`: the look of a locked turn (editor.css), not that of a street the lane cannot reach.
                let ro = if w.read_only() { " read-only" } else { "" };
                format!("turn dest{}{}{ro}", if on { " on" } else { "" }, if on && bad { " bad" } else { "" })
            }
            aria-pressed=move || state().0.to_string()
            disabled=move || !state().1 || fixed() || w.read_only()
            title=label
            aria-label=name
            on:click=move |_| {
                let on = state().0;
                w.edit(|j| j.set_lane_dest(uid, lane, to, !on));
            }
        >
            {turn_glyph(class, 16)}
            <span aria-hidden="true">{tag}</span>
        </button>
    }
}

/// The streets a lane can go to, in the order the model lists them.
fn dest_uids(w: Watch, uid: u32, lane: usize) -> Memo<Vec<u32>> {
    Memo::new(move |_| w.arm(uid, |a| a.lanes.get(lane).map(|l| l.dests.iter().map(|d| d.uid).collect::<Vec<_>>())).flatten().unwrap_or_default())
}

fn lane_row(w: Watch, uid: u32, i: usize) -> impl IntoView {
    let dests = dest_uids(w, uid, i);
    let bad = move || w.arm(uid, |a| a.lanes.get(i).is_some_and(|l| l.bad)).unwrap_or(false);
    let note = move || w.arm(uid, |a| lane_note(a.lanes.len(), i)).flatten().map(|key| w.tr(key)).unwrap_or_default();
    view! {
        <li class=move || if bad() { "lane-row bad" } else { "lane-row" }>
            <button type="button" class="lane-pick" on:click=move |_| w.select(Target::Lane(uid, i))>
                <span>{move || tr(w, "jn-insp-lane", Args::new().num("n", i as i64 + 1))}<small>{note}</small></span>
            </button>
            <span class="turns-btns">
                <For each=move || dests.get() key=|d| *d children=move |d| dest_button(w, uid, i, d)/>
            </span>
        </li>
    }
}

fn lane_panel(w: Watch, uid: u32, lane: usize) -> AnyView {
    let dests = dest_uids(w, uid, lane);
    let sub = move || {
        w.arm(uid, |a| match lane_note(a.lanes.len(), lane) {
            Some(key) => tr(w, "jn-insp-lane-sub", Args::new().str("arm", w.say(&a.label)).str("place", w.tr(key))),
            None => w.say(&a.label),
        })
        .unwrap_or_default()
    };
    let title =
        move || w.arm(uid, |a| tr(w, "jn-insp-lane-title", Args::new().num("n", lane as i64 + 1).num("count", a.lanes.len() as i64))).unwrap_or_default();
    let range = Signal::derive(move || {
        w.arm(uid, |a| match a.lanes.get(lane) {
            Some(l) if l.bad => w.tr("jn-insp-lane-banned"),
            Some(l) => with_length(w, "jn-insp-lane-width", "width", l.width_mm),
            None => String::new(),
        })
        .unwrap_or_default()
    });
    let fixed = move || w.arm(uid, |a| a.lanes.get(lane).is_some_and(|l| l.fixed)).unwrap_or(false);
    let option = move |to: u32| {
        let dest = move || {
            w.arm(uid, |a| a.lanes.get(lane).and_then(|l| l.dests.iter().find(|d| d.uid == to)).map(|d| (d.class, w.say(&d.label), d.on, d.open))).flatten()
        };
        let class = w
            .view_now()
            .arms
            .iter()
            .find(|a| a.uid == uid)
            .and_then(|a| a.lanes.get(lane))
            .and_then(|l| l.dests.iter().find(|d| d.uid == to))
            .map_or(0, |d| d.class);
        let state = move || dest().map_or((false, false), |(_, _, on, open)| (on, open));
        option_btn(
            move || state().0,
            move || !state().1 || fixed(),
            turn_glyph(class, 22).into_any(),
            move || {
                let (class, label, _, open) = dest().unwrap_or((class, String::new(), false, false));
                goes_text(&w.i18n(), class, label, open)
            },
            move || {
                let on = state().0;
                w.edit(|j| j.set_lane_dest(uid, lane, to, !on));
            },
        )
    };
    view! {
        {head(title, sub)}
        {actions(
            w,
            false,
            view! { <button type="button" class="btn btn--outline" on:click=move |_| w.select(Target::Arm(uid))>{words(w, "jn-insp-whole-street")}</button> },
        )}
        {wide_edit_section(w, "i-h-serves", "jn-insp-lane-goes", view! {
            <ul class="opts"><For each=move || dests.get() key=|d| *d children=option/></ul>
            {hint(range)}
            {hint(Signal::derive(move || if fixed() { w.tr("jn-insp-lane-fixed") } else { String::new() }))}
        })}
    }
    .into_any()
}

// ---- a street ------------------------------------------------------------------

fn crossing_fields(w: Watch, uid: u32) -> impl IntoView {
    let range = Signal::derive(move || w.arm(uid, |a| a.crossing.as_ref().map(|c| crossing_range(c, &w.i18n(), w.units()))).flatten().unwrap_or_default());
    let island = move || w.arm(uid, |a| a.crossing.as_ref().is_some_and(|c| c.island)).unwrap_or(false);
    let can_island = move || w.arm(uid, |a| a.can_island).unwrap_or(false);
    let continuous = move || w.arm(uid, |a| a.crossing.as_ref().is_some_and(|c| c.continuous)).unwrap_or(false);
    let setback = Num {
        id: "i-h-setback",
        label: "jn-insp-setback",
        minus: stepper(w, "jn-insp-closer", RING_STEP_MM),
        plus: stepper(w, "jn-insp-farther", RING_STEP_MM),
        value: length_signal(w, 1, move |v| v.arms.iter().find(|a| a.uid == uid).and_then(|a| a.crossing.as_ref()).map_or(0, |c| c.setback_mm)),
        tag: unit_tag(w),
        hint: range_hint(w, MIN_SETBACK_MM, MAX_SETBACK_MM),
    };
    let width = Num {
        id: "i-h-cwidth",
        label: "jn-insp-crossing-width",
        minus: stepper(w, "jn-insp-narrower", RING_STEP_MM),
        plus: stepper(w, "jn-insp-wider", RING_STEP_MM),
        value: length_signal(w, 1, move |v| v.arms.iter().find(|a| a.uid == uid).and_then(|a| a.crossing.as_ref()).map_or(0, |c| c.width_mm)),
        tag: unit_tag(w),
        hint: range_hint(w, MIN_CROSSING_MM, MAX_CROSSING_MM),
    };
    let bulb = move |side: usize| {
        let has = move || w.arm(uid, |a| a.can_bulb[side]).unwrap_or(false);
        option_btn(
            move || w.arm(uid, |a| a.bulbs[side].is_some()).unwrap_or(false),
            move || !has(),
            ().into_any(),
            move || {
                let bulb = w.tr(if side == 0 { "jn-insp-bulb-left" } else { "jn-insp-bulb-right" });
                if has() { bulb } else { tr(w, "jn-insp-no-parking", Args::new().str("bulb", bulb)) }
            },
            move || {
                let on = w.arm(uid, |a| a.bulbs[side].is_some()).unwrap_or(false);
                w.edit(|j| j.set_bulb(uid, side, !on));
            },
        )
    };
    view! {
        {section(w, "i-h-cross", "jn-insp-crossing", hint(range))}
        {num_field(
            w,
            setback,
            move |dir| {
                w.edit(|j| j.step_setback(uid, dir));
            },
            move |v| {
                w.edit(|j| j.set_setback(uid, w.units_now().mm(v)));
            },
        )}
        {num_field(
            w,
            width,
            move |dir| {
                w.edit(|j| j.step_crossing_width(uid, dir));
            },
            move |v| {
                w.edit(|j| j.set_crossing_width(uid, w.units_now().mm(v)));
            },
        )}
        {edit_section(
            w,
            "i-h-refuge",
            "jn-insp-halfway",
            view! {
                <ul class="opts">
                    {option_btn(
                        island,
                        move || !can_island() || continuous(),
                        ().into_any(),
                        move || {
                            w.tr(if continuous() {
                                "jn-insp-island-continuous"
                            } else if can_island() {
                                "jn-insp-island"
                            } else {
                                "jn-insp-island-narrow"
                            })
                        },
                        move || { w.edit(|j| j.set_island(uid, !island())); },
                    )}
                </ul>
            },
        )}
        {edit_section(
            w,
            "i-h-continuous",
            "jn-insp-continuous",
            view! {
                <ul class="opts">
                    {option_btn(
                        continuous,
                        || false,
                        ().into_any(),
                        words(w, "jn-insp-continuous-option"),
                        move || { w.edit(|j| j.set_continuous(uid, !continuous())); },
                    )}
                </ul>
            },
        )}
        {edit_section(w, "i-h-bulb", "jn-insp-shorten", view! { <ul class="opts">{bulb(0)}{bulb(1)}</ul> })}
    }
}

/// A street's crossing, from the street's level: a button to the crossing's own level with how far it is to cross; a
/// street with none, or one people walk along, says so as before (marking one is a street's command).
fn crossing_entry(w: Watch, uid: u32) -> impl IntoView {
    let has = Memo::new(move |_| w.arm(uid, |a| a.crossing.is_some() && !a.pedestrian).unwrap_or(false));
    let range = move || w.arm(uid, |a| a.crossing.as_ref().map(|c| crossing_range(c, &w.i18n(), w.units()))).flatten().unwrap_or_default();
    move || {
        if has.get() {
            section(
                w,
                "i-h-cross",
                "jn-insp-crossing",
                view! {
                    <button type="button" class="btn btn--outline jn-go" id="i-cross-go" on:click=move |_| { w.select(Target::Crossing(uid)); focus_current(); }>
                        <span>{range}</span>
                    </button>
                },
            )
            .into_any()
        } else {
            crossing_section(w, uid).into_any()
        }
    }
}

/// What a crossing's level offers under its name: taking the crossing off. A street people walk along has none to take.
fn crossing_actions(w: Watch, uid: u32) -> impl IntoView {
    let walk = Memo::new(move |_| w.arm(uid, |a| a.pedestrian).unwrap_or(false));
    move || {
        (!walk.get()).then(|| {
            remove_action(w, "jn-insp-crossing-remove", move || {
                w.edit(|j| j.set_crossing(uid, false));
            })
        })
    }
}

fn mark_crossing(w: Watch, uid: u32) -> impl IntoView {
    view! { <button type="button" class="btn btn--outline" on:click=move |_| { w.edit(|j| j.set_crossing(uid, true)); }>{btn_icon(true)}{words(w, "jn-insp-crossing-mark")}</button> }
}

/// A street's crossing: what it is, or the way to mark one.
fn crossing_section(w: Watch, uid: u32) -> impl IntoView {
    let has = Memo::new(move |_| w.arm(uid, |a| a.crossing.is_some()).unwrap_or(false));
    let walk = Memo::new(move |_| w.arm(uid, |a| a.pedestrian).unwrap_or(false));
    move || {
        if walk.get() {
            view! {
                <Section id="i-h-cross" heading=Signal::derive(words(w, "jn-insp-crossing"))>
                    <p class="insp-range">{words(w, "jn-insp-crossing-pedestrian")}</p>
                </Section>
            }
            .into_any()
        } else if has.get() {
            crossing_fields(w, uid).into_any()
        } else {
            edit_section(w, "i-h-cross", "jn-insp-crossing", mark_crossing(w, uid))
        }
    }
}

/// A measure's name in a list, after its Atlas code when it has one.
fn coded(w: Watch, code: &str, key: &str) -> String {
    if code.is_empty() { w.tr(key) } else { tr(w, "jn-insp-coded", Args::new().str("code", code.to_string()).str("name", w.tr(key))) }
}

/// A list of measures: the key its name's id is made of, the message of its name, and the catalogue's items.
struct MeasureList {
    key: &'static str,
    label: &'static str,
    items: &'static [Item],
}

/// A list of items to choose one from, by position in a catalogue.
fn choice(
    w: Watch,
    list: MeasureList,
    current: impl Fn(&crate::junction::model::read_model::TransitView) -> usize + Send + Sync + Copy + 'static,
    out: impl Fn(&crate::junction::model::read_model::TransitView, usize) -> bool + Send + Sync + Copy + 'static,
    set: impl Fn(&mut Junction, usize) -> bool + Copy + 'static,
    uid: u32,
) -> impl IntoView {
    let MeasureList { key, label, items } = list;
    let id = format!("i-h-{key}");
    let labelled = id.clone();
    view! {
        <label class="fld">
            <span id=id>{words(w, label)}</span>
            <select
                aria-labelledby=labelled
                on:change=move |ev| {
                    let select = event_target::<HtmlSelectElement>(&ev);
                    if let Ok(i) = select.value().parse::<usize>() {
                        w.edit(|j| set(j, i));
                    }
                    // What the list shows is the model's choice, whether it took the edit or refused it.
                    if let Some(kept) = w.view_now().arms.iter().find(|a| a.uid == uid).map(|a| current(&a.transit)) {
                        select.set_value(&kept.to_string());
                    }
                }
            >
                {items
                    .iter()
                    .enumerate()
                    .map(|(i, o)| {
                        view! {
                            <option
                                value=i.to_string()
                                prop:selected=move || w.arm(uid, |a| current(&a.transit) == i).unwrap_or(false)
                                disabled=move || w.arm(uid, |a| out(&a.transit, i)).unwrap_or(false)
                            >{move || coded(w, o.code, o.key)}
                            </option>
                        }
                    })
                    .collect_view()}
            </select>
        </label>
    }
}

/// The switch for a bike box ahead of the cars' stop line; off, and saying why, where the street cannot have one.
fn bike_box_section(w: Watch, uid: u32) -> impl IntoView {
    let why = move || w.arm(uid, |a| a.bike_box_why).flatten();
    let on = move || w.arm(uid, |a| a.bike_box.is_some()).unwrap_or(false);
    edit_section(
        w,
        "i-h-bike-box",
        "jn-insp-bike-box",
        view! {
            <ul class="opts">
                {option_btn(
                    on,
                    move || why().is_some(),
                    ().into_any(),
                    move || w.tr(why().unwrap_or("jn-insp-bike-box-option")),
                    move || { w.edit(|j| j.set_bike_box(uid, !on())); },
                )}
            </ul>
        },
    )
}

/// The switch that protects a corner: a bike track round a corner island. Disabled, and saying why, where the corner cannot be.
fn protected_section(w: Watch, uid: u32) -> impl IntoView {
    let why = move || w.view().corners.iter().find(|c| c.uid == uid).and_then(|c| c.protected_why);
    let on = move || w.view().corners.iter().find(|c| c.uid == uid).is_some_and(|c| c.protected.is_some());
    edit_section(
        w,
        "i-h-protected",
        "jn-insp-protected",
        view! {
            <ul class="opts">
                {option_btn(
                    on,
                    move || why().is_some(),
                    ().into_any(),
                    move || w.tr(why().unwrap_or("jn-insp-protected-option")),
                    move || { w.edit(|j| j.set_protected(uid, !on())); },
                )}
            </ul>
        },
    )
}

fn transit_section(w: Watch, uid: u32) -> impl IntoView {
    let bus_lane = move || w.arm(uid, |a| a.transit.bus_lane).unwrap_or(false);
    let filter = move || w.arm(uid, |a| a.transit.filter).unwrap_or(false);
    let kind = Memo::new(move |_| w.arm(uid, |a| a.transit.approach_kind).unwrap_or("none"));
    let problems = move || {
        let list = w.arm(uid, |a| a.transit.problems.clone()).unwrap_or_default();
        (!list.is_empty()).then(|| view! { <ul class="problems">{list.into_iter().map(|p| view! { <li>{w.say(&p)}</li> }).collect_view()}</ul> })
    };
    let length_field = move || {
        let queue = kind.get() == "queue";
        matches!(kind.get(), "queue" | "gate").then(|| {
            let spec = Num {
                id: "i-h-alen",
                label: if queue { "jn-insp-queue-length" } else { "jn-insp-gate-distance" },
                minus: stepper(w, "jn-insp-shorter", APPROACH_STEP_MM),
                plus: stepper(w, "jn-insp-longer", APPROACH_STEP_MM),
                value: length_signal(w, 1, move |v| v.arms.iter().find(|a| a.uid == uid).map_or(0, |a| a.transit.approach_mm)),
                tag: unit_tag(w),
                hint: range_hint(w, APPROACH_MIN_MM, APPROACH_MAX_MM),
            };
            num_field(
                w,
                spec,
                move |dir| {
                    w.edit(|j| j.step_approach_len(uid, dir));
                },
                move |v| {
                    w.edit(|j| j.set_approach_len(uid, w.units_now().mm(v)));
                },
            )
        })
    };
    view! {
        {locked(w.read_only(), view! { <section class="insp-sec insp-span">
            <ul class="opts">
                {option_btn(
                    bus_lane,
                    || false,
                    ().into_any(),
                    words(w, "jn-insp-bus-lane-in"),
                    move || { w.edit(|j| j.set_bus_lane(uid, !bus_lane())); },
                )}
            </ul>
            {choice(w, MeasureList { key: "approach", label: "jn-insp-approach", items: &APPROACHES }, |t| t.approach, |t, i| t.approaches_out.contains(&i), move |j, i| j.set_approach(uid, i), uid)}
            {choice(w, MeasureList { key: "stop", label: "jn-insp-stop", items: &STOPS }, |t| t.stop, |_, _| false, move |j, i| j.set_stop(uid, i), uid)}
            {choice(w, MeasureList { key: "rule", label: "jn-insp-rule", items: &RULES }, |t| t.rule, |_, _| false, move |j, i| j.set_rule(uid, i), uid)}
            <ul class="opts">
                {option_btn(
                    filter,
                    || false,
                    ().into_any(),
                    move || coded(w, FILTER_CODE, "jn-insp-filter"),
                    move || { w.edit(|j| j.set_filter(uid, !filter())); },
                )}
            </ul>
            {problems}
        </section> })}
        {length_field}
    }
}

/// The heading and the id of each of a timing's four numbers.
fn timing_id(field: TimingField) -> &'static str {
    match field {
        TimingField::Green => "i-h-green",
        TimingField::Yellow => "i-h-yellow",
        TimingField::AllRed => "i-h-all-red",
        TimingField::TransitLead => "i-h-lead",
    }
}

/// One number of an arm's signal timing, as a stepper in seconds.
fn timing_field(w: Watch, uid: u32, field: TimingField) -> AnyView {
    let (lo, hi) = field.range();
    let value = Signal::derive(move || {
        w.view().signal.as_ref().and_then(|s| s.phases.iter().find(|p| p.uid == uid)).map(|p| field.get(&p.timing).to_string()).unwrap_or_default()
    });
    let step = |key: &'static str| Signal::derive(move || tr(w, key, Args::new().num("seconds", 1)));
    let spec = Num {
        id: timing_id(field),
        label: field.key(),
        minus: step("jn-sig-shorter"),
        plus: step("jn-sig-longer"),
        value,
        tag: Signal::derive(|| "s".to_string()),
        hint: Signal::derive(move || tr(w, "jn-sig-range", Args::new().num("min", lo as i64).num("max", hi as i64))),
    };
    num_field(
        w,
        spec,
        move |dir| {
            w.edit(|j| j.step_timing(uid, field, dir));
        },
        move |v| {
            // A typed number is rounded to a second; one that is not finite or is out of range is refused by the model.
            if v.is_finite() && v.abs() < f64::from(i32::MAX) {
                w.edit(|j| j.set_timing(uid, field, v.round() as i32));
            }
        },
    )
}

/// What an arm's signal timing is: its numbers, and what else runs in its phase.
fn signal_section(w: Watch, uid: u32) -> impl IntoView {
    // Some(true): the street has a phase; Some(false): a signal, but nothing enters from it; None: no signal.
    let phase = Memo::new(move |_| w.view().signal.as_ref().map(|s| s.phases.iter().any(|p| p.uid == uid)));
    move || match phase.get() {
        None => ().into_any(),
        Some(false) => view! {
            <Section id="i-h-signal" heading=Signal::derive(words(w, "jn-insp-signal"))>
                <p class="insp-range">{words(w, "jn-sig-no-phase")}</p>
            </Section>
        }
        .into_any(),
        Some(true) => {
            let runs = move || {
                w.view()
                    .signal
                    .as_ref()
                    .and_then(|s| s.phases.iter().find(|p| p.uid == uid))
                    .map(|p| {
                        let mut parts = Vec::new();
                        if let Some(a) = &p.walks {
                            parts.push(tr(w, "jn-sig-walks", Args::new().str("arms", w.say(a))));
                        }
                        if let Some(r) = &p.rides {
                            parts.push(tr(w, "jn-sig-rides", Args::new().str("arms", w.say(r))));
                        }
                        if parts.is_empty() { tr(w, "jn-sig-alone", Args::new()) } else { parts.join(" ") }
                    })
                    .unwrap_or_default()
            };
            let lead = w.arm(uid, |a| a.transit.bus_lane).unwrap_or(false);
            view! {
                {wide_section(w, "i-h-signal", "jn-insp-signal", view! {
                    {plan_note(w)}
                    <p class="insp-range">{runs}</p>
                    <p class="insp-range">{move || w.tr(if w.view().signal.as_ref().is_none_or(|s| s.suggested) { "jn-sig-suggested" } else { "jn-sig-edited" })}</p>
                    {signal_phases(w)}
                })}
                {timing_field(w, uid, TimingField::Green)}
                {timing_field(w, uid, TimingField::Yellow)}
                {timing_field(w, uid, TimingField::AllRed)}
                {lead.then(|| timing_field(w, uid, TimingField::TransitLead))}
            }
            .into_any()
        }
    }
}

/// The plan as a row of small drawings of the junction, one per phase in the order they run: what each phase lets
/// cars, people and bikes do, lit against what is muted, with its name, its timing and a sentence. A drawing is a
/// button that selects its street (it is no toggle: it says `aria-current`, not `aria-pressed`, while its street is selected). It decides nothing: the drawing, the
/// name and the sentence all come from the view.
fn signal_phases(w: Watch) -> impl IntoView {
    let count = Memo::new(move |_| w.view().signal.as_ref().map_or(0, |s| s.phases.len()));
    // One pass draws every phase; a drawing is a memo, so the page swaps it only when its markup is not the same as
    // it was (a change of the selection, or of a timing, leaves it alone).
    // The street that is selected has one card marked, the first phase that is its own: a street may have several
    // phases (a second one for it can be added), and marking each would say the selection is in two places.
    let current_phase = Memo::new(move |_| first_phase_of(&w.view()));
    let drawings = Memo::new(move |_| phase_drawings(&w.view()));
    let card = move |i: usize| {
        // Each closure reads the field it needs and no more: no phase is cloned.
        let uid = Memo::new(move |_| w.view().signal.as_ref().and_then(|s| s.phases.get(i)).map(|p| p.uid));
        let current = move || (current_phase.get() == Some(i)).then_some("true");
        let art = Memo::new(move |_| drawings.with(|d| d.get(i).cloned().unwrap_or_default()));
        let name = Memo::new(move |_| w.view().signal.as_ref().and_then(|s| s.phases.get(i)).map(|p| w.say(&p.name)).unwrap_or_default());
        let summary = Memo::new(move |_| w.view().signal.as_ref().and_then(|s| s.phases.get(i)).map(|p| w.say(&p.summary)).unwrap_or_default());
        let timing = Memo::new(move |_| {
            let Some(t) = w.view().signal.as_ref().and_then(|s| s.phases.get(i)).map(|p| p.timing) else { return String::new() };
            let key = if t.transit_lead_s > 0 { "jn-ph-timing-lead" } else { "jn-ph-timing" };
            let args = Args::new()
                .num("lead", i64::from(t.transit_lead_s))
                .num("green", i64::from(t.green_s))
                .num("yellow", i64::from(t.yellow_s))
                .num("all_red", i64::from(t.all_red_s));
            tr(w, key, args)
        });
        // What meets in the phase, in sentences, under the card (not inside the button: it is only a selector).
        let warnings = Memo::new(move |_| {
            w.view().signal.as_ref().and_then(|s| s.phases.get(i)).map(|p| p.conflicts.iter().map(|c| w.say(c)).collect::<Vec<String>>()).unwrap_or_default()
        });
        let warned = move || {
            let list = warnings.get();
            (!list.is_empty()).then(|| {
                let label = tr(w, "jn-conflict-list", Args::new().num("n", i as i64 + 1));
                view! { <ul class="phase-conflicts" aria-label=label>{list.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul> }
            })
        };
        view! {
            <li>
                <button type="button" class="phase-card" id=format!("phase-card-{i}") aria-current=current
                    on:click=move |_| { if let Some(u) = uid.get_untracked() { w.select(Target::Arm(u)); focus_card_after_swap(i) } }>
                    <span class="phase-art" aria-hidden="true" inner_html=art></span>
                    <span class="phase-name">{name}</span>
                    <span class="phase-timing">{timing}</span>
                    <span class="phase-summary">{summary}</span>
                </button>
                {warned}
            </li>
        }
    };
    view! {
        <ul class="signal-phases" aria-label=words(w, "jn-ph-row")><For each=move || 0..count.get() key=|i| *i children=card/></ul>
    }
}

/// Puts the focus on the element with this id, if it is there.
fn focus_id(id: &str) {
    use leptos::wasm_bindgen::JsCast;
    if let Some(el) = document().get_element_by_id(id).and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        let _ = el.focus();
    }
}

/// The place in the plan of the first phase that is the selected street's, if a street is selected.
fn first_phase_of(v: &JView) -> Option<usize> {
    if v.selected.kind != Some("arm") {
        return None;
    }
    v.signal.as_ref()?.phases.iter().position(|p| p.uid == v.selected.uid)
}

/// Puts the focus back on phase card `i`, the card that was pressed (a street with two phases has two cards, and the
/// person's place is the one they pressed, not the street's first), once the panel has been swapped for the pressed street's: a press on a card
/// selects its street, which replaces the junction's panel (or another street's) and with it the button that was
/// pressed. The swap runs in a microtask, so the focus waits for it.
fn focus_card_after_swap(i: usize) {
    let id = format!("phase-card-{i}");
    leptos::task::spawn_local(async move { focus_id(&id) });
}

/// The id of the button to focus once a phase button was pressed, so the focus follows the phase. `index` is where the
/// phase is now in a cycle of `count`; `dir` is -1 for Earlier, 1 for Later and 0 for Remove (then `index` is where the
/// phase stood, and the focus goes to the Remove button of whatever stands there now, or of the last phase). A moved
/// phase keeps the button that was pressed, unless it reached an end, where that button is disabled: then the other.
fn phase_focus_id(index: usize, count: usize, dir: i32) -> String {
    match dir {
        d if d < 0 && index == 0 => "sig-later-0".to_string(),
        d if d < 0 => format!("sig-earlier-{index}"),
        0 => format!("sig-remove-{}", index.min(count.saturating_sub(1))),
        _ if index + 1 >= count => format!("sig-earlier-{index}"),
        _ => format!("sig-later-{index}"),
    }
}

/// The id of the radio of `pattern` in the group of phase `i`.
fn pattern_id(i: usize, pattern: Pattern) -> String {
    format!("sig-pattern-{i}-{}", pattern.name_key().trim_start_matches("jn-pattern-"))
}

/// What a phase allows, as a radio group of the ready-made patterns that fit the junction. A phase that matches none
/// shows Custom checked first: it is the state the group is in, and cannot be chosen. The options are keyed by pattern,
/// so the one with the focus keeps it across a choice.
fn pattern_group(w: Watch, i: usize) -> impl IntoView {
    let current = Memo::new(move |_| w.view().signal.as_ref().and_then(|s| s.phases.get(i)).map_or(Pattern::Custom, |p| p.pattern));
    let offered = Memo::new(move |_| w.view().signal.as_ref().and_then(|s| s.phases.get(i)).map(|p| p.patterns.clone()).unwrap_or_default());
    // The options shown: Custom first when it is what the phase is.
    let shown = Memo::new(move |_| {
        let mut all: Vec<Pattern> = Vec::new();
        if current.get() == Pattern::Custom {
            all.push(Pattern::Custom);
        }
        all.extend(offered.get().iter().map(|o| o.pattern));
        all
    });
    let label = move || {
        let street = w.view().signal.as_ref().and_then(|s| s.phases.get(i)).map(|p| w.say(&p.street)).unwrap_or_default();
        tr(w, "jn-pattern-group", Args::new().num("n", i as i64 + 1).str("street", street))
    };
    let draw = move |pattern: Pattern| RadioOption {
        id: Some(pattern_id(i, pattern)),
        description: Some((format!("{}-desc", pattern_id(i, pattern)), Signal::derive(words(w, pattern.description_key())))),
        enabled: pattern != Pattern::Custom,
        ..RadioOption::new(Signal::derive(words(w, pattern.name_key())))
    };
    view! {
        <RadioGroup
            options=shown.into()
            chosen=Signal::derive(move || Some(current.get()))
            draw=draw
            choose=Callback::new(move |pattern| {
                if w.choose_pattern(i, pattern) {
                    focus_after_swap(pattern_id(i, pattern));
                }
            })
            naming=RadioNaming::default().id(format!("sig-pattern-{i}")).label(Signal::derive(label))
            class="opts phase-patterns"
        />
    }
}

/// What a phase lets people walk across or bikes go on, as a checklist of native checkboxes (Tab and Space), one per
/// street that has a crossing or a bike lane: a street without is not listed. The group names the phase and the street
/// and a box only the street it is for. A scramble's crossings are shown, checked and cannot be changed, and a note
/// before them says why and what to do. A choice is kept whatever the cars do. The boxes are
/// keyed by street, so the one with the focus keeps it across a change; a refused change puts the box back.
fn movement_group(w: Watch, i: usize, ride: bool) -> impl IntoView {
    let options = Memo::new(move |_| {
        w.view().signal.as_ref().and_then(|s| s.phases.get(i)).map(|p| if ride { p.ride_options.clone() } else { p.walk_options.clone() }).unwrap_or_default()
    });
    let fixed = Memo::new(move |_| !ride && w.view().signal.as_ref().and_then(|s| s.phases.get(i)).is_some_and(|p| p.walks_fixed));
    let street = move || w.view().signal.as_ref().and_then(|s| s.phases.get(i)).map(|p| w.say(&p.street)).unwrap_or_default();
    let part = if ride { "rides" } else { "walks" };
    let group = move || tr(w, if ride { "jn-ph-rides-group" } else { "jn-ph-walks-group" }, Args::new().num("n", i as i64 + 1).str("street", street()));
    let on = move |uid: u32| options.with(|all| all.iter().any(|o| o.uid == uid && o.on));
    let item = move |uid: u32| {
        let id = format!("sig-{part}-{i}-{uid}");
        let other = move || options.with(|all| all.iter().find(|o| o.uid == uid).map(|o| w.say(&o.label)).unwrap_or_default());
        // The group already says the phase and the street; a box says only what differs.
        let name = move || tr(w, if ride { "jn-ph-ride-box" } else { "jn-ph-walk-box" }, Args::new().str("other", other()));
        let focus = id.clone();
        view! {
            <label class="phase-move">
                <input type="checkbox" id=id aria-label=name checked=move || on(uid) prop:checked=move || on(uid) disabled=move || fixed.get()
                    on:change=move |ev| {
                        let input = event_target::<web_sys::HtmlInputElement>(&ev);
                        let done = if ride { w.toggle_phase_ride(i, uid) } else { w.toggle_phase_walk(i, uid) };
                        if !done {
                            input.set_checked(on(uid));
                        }
                        focus_after_swap(focus.clone());
                    } />
                <span>{other}</span>
            </label>
        }
    };
    let uids = move || options.get().into_iter().map(|o| o.uid).collect::<Vec<u32>>();
    // A scramble's boxes are checked and disabled (a disabled box fires no change), so the group says why.
    let note_id = format!("sig-{part}-{i}-note");
    move || {
        let (note, note_id) = (note_id.clone(), note_id.clone());
        (!options.with(Vec::is_empty)).then(|| {
            view! {
                <div class="phase-moves" role="group" id=format!("sig-{part}-{i}") aria-label=group aria-describedby=move || fixed.get().then(|| note.clone())>
                    <span class="phase-moves-h" aria-hidden="true">{words(w, if ride { "jn-ph-rides-legend" } else { "jn-ph-walks-legend" })}</span>
                    {move || fixed.get().then(|| view! { <p class="phase-moves-note" id=note_id.clone()>{words(w, "jn-ph-walks-fixed")}</p> })}
                    <For each=uids key=|u| *u children=item/>
                </div>
            }
        })
    }
}

/// Puts the focus on element `id` once the panel has been redrawn for the choice (a microtask later).
fn focus_after_swap(id: String) {
    leptos::task::spawn_local(async move { focus_id(&id) });
}

/// The signal's cycle and a row for each phase, in the order they run, with the buttons that move, remove and add
/// phases and give the suggested plan back. A press on a row opens that street. The rows are kept by their place in
/// the cycle, so the button that was pressed keeps its element and the focus follows a phase that moves.
fn signal_overview(w: Watch) -> impl IntoView {
    let shown = Memo::new(move |_| w.view().signal.is_some());
    let count = Memo::new(move |_| w.view().signal.as_ref().map_or(0, |s| s.phases.len()));
    let suggested = Memo::new(move |_| w.view().signal.as_ref().is_none_or(|s| s.suggested));
    let streets = Memo::new(move |_| w.view().arms.iter().filter(|a| a.enters && !a.pedestrian).map(|a| a.uid).collect::<Vec<u32>>());
    let phase = move |i: usize| w.view().signal.as_ref().and_then(|s| s.phases.get(i).cloned());
    let row = move |i: usize| {
        let select = move || {
            let Some(p) = phase(i) else { return String::new() };
            let t = p.timing;
            let key = if t.transit_lead_s > 0 { "jn-sig-row-lead" } else { "jn-sig-row" };
            let args = Args::new()
                .str("street", w.say(&p.street))
                .num("lead", i64::from(t.transit_lead_s))
                .num("green", i64::from(t.green_s))
                .num("yellow", i64::from(t.yellow_s))
                .num("all_red", i64::from(t.all_red_s));
            tr(w, key, args)
        };
        let named = move |key: &'static str| move || phase(i).map(|p| tr(w, key, Args::new().str("street", w.say(&p.street)))).unwrap_or_default();
        let is_first = move || i == 0;
        let patterns = pattern_group(w, i);
        let (walks, rides) = (movement_group(w, i, false), movement_group(w, i, true));
        let is_last = move || i + 1 >= count.get();
        let (earlier, later) = (format!("sig-earlier-{i}"), format!("sig-later-{i}"));
        view! {
            <li>
                <button type="button" class="btn btn--quiet" on:click=move |_| { if let Some(p) = phase(i) { w.select(Target::Arm(p.uid)) } }>{select}</button>
                {locked(w.read_only(), view! {
                {patterns}
                {walks}
                {rides}
                <div class="signal-tools">
                    <button type="button" class="btn btn--outline" id=earlier.clone() disabled=is_first aria-label=named("jn-sig-earlier")
                        on:click=move |_| { if w.edit(|j| j.move_phase(i, -1)) { focus_id(&phase_focus_id(i - 1, count.get_untracked(), -1)) } }>
                        {words(w, "jn-sig-earlier-short")}
                    </button>
                    <button type="button" class="btn btn--outline" id=later.clone() disabled=is_last aria-label=named("jn-sig-later")
                        on:click=move |_| { if w.edit(|j| j.move_phase(i, 1)) { focus_id(&phase_focus_id(i + 1, count.get_untracked(), 1)) } }>
                        {words(w, "jn-sig-later-short")}
                    </button>
                    <button type="button" class="btn btn--outline danger" id=format!("sig-remove-{i}") aria-label=named("jn-sig-remove")
                        on:click=move |_| { let left = count.get_untracked().saturating_sub(1); if w.edit(|j| j.remove_phase(i)) { focus_id(&phase_focus_id(i, left, 0)) } }>
                        {words(w, "jn-sig-remove-short")}
                    </button>
                </div>
                })}
            </li>
        }
    };
    move || {
        shown.get().then(|| {
            view! {
                {signal_fold(w, SignalFold::Plans, move |_| plans_section(w))}
                <Section id="i-h-signal" heading=Signal::derive(words(w, "jn-insp-signal"))>
                    <p class="insp-range">{move || tr(w, "jn-sig-cycle", Args::new().num("seconds", w.view().signal.as_ref().map_or(0, |s| i64::from(s.cycle_s))))}</p>
                    <p class="insp-range" id="signal-plan-state" tabindex="-1">{move || w.tr(if suggested.get() { "jn-sig-suggested" } else { "jn-sig-edited" })}</p>
                    {move || {
                        let n = w.view().phases_cut;
                        let max = crate::junction::model::signal::MAX_PHASES as i64;
                        (n > 0).then(|| view! {
                            <p class="insp-range" id="signal-phases-cut">{move || tr(w, "jn-sig-phases-cut", Args::new().num("n", n as i64).num("max", max))}</p>
                        })
                    }}
                    {signal_phases(w)}
                    <ul class="signal-list"><For each=move || 0..count.get() key=|i| *i children=row/></ul>
                    {locked(w.read_only(), view! { <div class="signal-tools">
                        <For
                            each=move || streets.get()
                            key=|uid| *uid
                            children=move |uid| {
                                let label = move || tr(w, "jn-sig-add", Args::new().str("street", w.view().arms.iter().find(|a| a.uid == uid).map(|a| w.say(&a.street)).unwrap_or_default()));
                                view! { <button type="button" class="btn btn--outline" on:click=move |_| { w.edit(|j| j.add_phase(uid)); }>{label}</button> }
                            }
                        />
                        <button type="button" class="btn btn--outline" id="signal-restore" disabled=move || suggested.get()
                            on:click=move |_| { if w.edit(|j| j.restore_suggestion()) { focus_id("signal-plan-state") } }>
                            {words(w, "jn-sig-restore")}
                        </button>
                    </div> })}
                </Section>
                {signal_fold(w, SignalFold::Calls, move |on| calls_section(w, on))}
                {signal_fold(w, SignalFold::Actuation, move |on| actuation_section(w, on))}
                {signal_fold(w, SignalFold::Bikes, move |on| bikes_section(w, on))}
                {signal_fold(w, SignalFold::Priority, move |on| priority_section(w, on))}
                {signal_fold(w, SignalFold::Preemption, move |on| preemption_section(w, on))}
            }
        })
    }
}

/// An option of the radio group `group` of a signal option: the end of its id and the message of its name. A choice the
/// model refuses leaves the group as it was: what is checked is what the model kept.
fn mode_option(w: Watch, group: &str, (id, key): (&'static str, &'static str)) -> RadioOption {
    RadioOption { id: Some(format!("{group}-{id}")), ..RadioOption::new(Signal::derive(words(w, key))) }
}

/// Which time-of-day plan's timing and response settings are shown (and edited), said where a street's timing or the
/// junction's cycle is shown; nothing while the default is shown (CLM-16).
fn plan_note(w: Watch) -> impl IntoView {
    move || {
        let v = w.view();
        let plans = v.plans.as_ref().filter(|p| p.viewing != DEFAULT_PLAN)?;
        let name = plans.plans.iter().find(|p| p.id == plans.viewing).map(|p| w.say(&p.name))?;
        Some(view! { <p class="insp-range plan-note" id="plan-viewing-note">{tr(w, "jn-plans-viewing", Args::new().str("plan", name))}</p> })
    }
}

/// A time typed or chosen in a time field ("07:30") as minutes after midnight; None for anything else.
pub fn minute_of(typed: &str) -> Option<i32> {
    let (h, m) = typed.trim().split_once(':')?;
    let (h, m) = (h.parse::<i32>().ok()?, m.get(..2).unwrap_or(m).parse::<i32>().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

/// The options of a choice of plan: every plan by name, `chosen` selected. A plan is named by its id, never copied in.
fn plan_options(
    ids: Memo<Vec<u32>>,
    name_of: impl Fn(u32) -> String + Copy + Send + Sync + 'static,
    chosen: impl Fn() -> u32 + Copy + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <For each=move || ids.get() key=|id| *id children=move |id| {
            view! { <option value=id.to_string() selected=move || chosen() == id prop:selected=move || chosen() == id>{move || name_of(id)}</option> }
        } />
    }
}

/// Time-of-day plans (CLM-16), first in the plan's level: the choice of the plan shown, whose timing and response
/// settings every section below (and each street's timing) shows and edits; the plans with what is wrong with each
/// (each checked on its own), added, renamed and removed (the default is marked and stays); the weekly schedule, a table
/// a day type with each period's start, end and plan; and which plan runs at a day and time chosen. Read-only, the
/// choice of the plan shown and the question of which runs stay usable (they only choose what is shown); the rest is
/// locked. It decides nothing: plans, periods and findings come from the view.
fn plans_section(w: Watch) -> impl IntoView {
    let plans = Memo::new(move |_| w.view().plans.clone());
    let ids = Memo::new(move |_| plans.with(|p| p.as_ref().map(|p| p.plans.iter().map(|x| x.id).collect::<Vec<u32>>()).unwrap_or_default()));
    let plan = move |id: u32| plans.with(|p| p.as_ref().and_then(|p| p.plans.iter().find(|x| x.id == id).cloned()));
    let name_of = move |id: u32| plan(id).map(|p| w.say(&p.name)).unwrap_or_default();
    let viewing = Memo::new(move |_| plans.with(|p| p.as_ref().map_or(DEFAULT_PLAN, |p| p.viewing)));
    let bounds = move || {
        let args = Args::new().num("plans", MAX_PLANS as i64).num("chars", MAX_NAME_CHARS as i64).num("periods", MAX_PERIODS as i64);
        tr(w, "jn-plans-bounds", args)
    };
    let chooser = view! {
        <div class="plan-chooser">
            <label for="plan-shown">{words(w, "jn-plans-shown")}</label>
            <select id="plan-shown" aria-describedby="plan-shown-help"
                on:change=move |ev| {
                    let select = event_target::<HtmlSelectElement>(&ev);
                    if let Ok(id) = select.value().parse::<u32>() {
                        w.view_plan(id);
                    }
                }>
                {plan_options(ids, name_of, move || viewing.get())}
            </select>
            <p class="insp-range" id="plan-shown-help">{words(w, "jn-plans-shown-help")}</p>
        </div>
    };
    // One item a plan, keyed by its id: a rename or a new finding redraws its words, not the item (a field keeps the focus).
    let item = move |id: u32| {
        let is_default = id == DEFAULT_PLAN;
        let summary = move || {
            let Some(p) = plan(id) else { return String::new() };
            let cycle = tr(w, "jn-plans-cycle", Args::new().num("seconds", i64::from(p.cycle_s)));
            let found = if p.findings.is_empty() { w.tr("jn-plans-sound") } else { tr(w, "jn-plans-findings", Args::new().num("n", p.findings.len() as i64)) };
            tr(w, "jn-list-comma", Args::new().str("head", cycle).str("tail", found))
        };
        let findings = move || {
            let found = plan(id).map(|p| p.findings).unwrap_or_default();
            (!found.is_empty()).then(|| {
                let items = found.into_iter().map(|f| view! { <li>{move || w.say(&f)}</li> }).collect_view();
                view! {
                    <ul class="calls-findings" id=format!("plan-findings-{id}")
                        aria-label=move || tr(w, "jn-plans-findings-of", Args::new().str("plan", name_of(id)))>{items}</ul>
                }
            })
        };
        let edits = (!is_default).then(|| {
            let name_value = move || plan(id).map(|p| p.own_name).unwrap_or_default();
            locked(
                w.read_only(),
                view! {
                    <span class="plan-edit">
                        <input type="text" autocomplete="off" id=format!("plan-name-{id}") maxlength=MAX_NAME_CHARS.to_string()
                            aria-label=move || tr(w, "jn-plans-name-of", Args::new().str("plan", name_of(id)))
                            value=name_value prop:value=name_value
                            on:change=move |ev| {
                                let input = event_target::<HtmlInputElement>(&ev);
                                w.edit(|j| j.rename_plan(id, &input.value()));
                                // What the field holds is the model's name, whether it took the edit or refused it.
                                input.set_value(&name_value());
                            } />
                        <button type="button" class="btn btn--outline danger" id=format!("plan-remove-{id}")
                            aria-label=move || tr(w, "jn-plans-remove-of", Args::new().str("plan", name_of(id)))
                            on:click=move |_| { if w.edit(|j| j.remove_plan(id)) { focus_id("plan-shown") } }>
                            {words(w, "jn-plans-remove")}
                        </button>
                    </span>
                },
            )
        });
        view! {
            <li id=format!("plan-{id}")>
                <span class="plan-name">{move || name_of(id)}</span>
                {is_default.then(|| view! { <span class="insp-range" id="plan-default-mark">{words(w, "jn-plans-default-mark")}</span> })}
                <span class="insp-range" id=format!("plan-summary-{id}")>{summary}</span>
                {findings}
                {edits}
            </li>
        }
    };
    let new_name = NodeRef::<leptos::html::Input>::new();
    let add = move || {
        let Some(input) = new_name.get_untracked() else { return };
        if w.add_plan(&input.value()) {
            input.set_value("");
            focus_id("plan-shown");
        }
    };
    let adder = locked(
        w.read_only(),
        view! {
            <div class="plan-add">
                <label for="plan-new-name">{words(w, "jn-plans-new-name")}</label>
                <input type="text" autocomplete="off" id="plan-new-name" maxlength=MAX_NAME_CHARS.to_string() node_ref=new_name
                    on:keydown=move |ev| { if ev.key() == "Enter" { ev.prevent_default(); add(); } } />
                <button type="button" class="btn btn--outline" id="plan-add" on:click=move |_| add()>{words(w, "jn-plans-add")}</button>
            </div>
        },
    );
    let days = DayType::ALL.into_iter().map(|day| schedule_table(w, day, plans, ids, name_of)).collect_view();
    // Which plan runs at a day and a time chosen: a question, not an edit.
    let (day, minute) = (RwSignal::new(DayType::Weekday), RwSignal::new(8 * 60_u32));
    let answer = move || {
        let p = plans.with(|p| p.as_ref().and_then(|p| p.runs_at(day.get(), minute.get()).map(|x| x.name.clone())))?;
        let args =
            Args::new().str("time", cityloom_util_text_model::said::hhmm(minute.get() as i32)).str("day", w.tr(day.get().on_key())).str("plan", w.say(&p));
        Some(tr(w, "jn-plans-runs-at", args))
    };
    let runs = view! {
        <h4 class="phase-moves-h" id="plans-runs-h">{words(w, "jn-plans-runs-heading")}</h4>
        <div class="plan-runs" role="group" aria-labelledby="plans-runs-h">
            <label for="runs-at-day">{words(w, "jn-plans-runs-day")}</label>
            <select id="runs-at-day" on:change=move |ev| {
                if let Some(d) = DayType::from_id(&event_target::<HtmlSelectElement>(&ev).value()) {
                    day.set(d);
                }
            }>
                {DayType::ALL.into_iter().map(|d| view! { <option value=d.id() selected=move || day.get() == d>{words(w, d.key())}</option> }).collect_view()}
            </select>
            <label for="runs-at-time">{words(w, "jn-plans-runs-time")}</label>
            <input type="time" id="runs-at-time" step="60" value=move || cityloom_util_text_model::said::hhmm(minute.get_untracked() as i32)
                on:change=move |ev| {
                    if let Some(m) = minute_of(&event_target::<HtmlInputElement>(&ev).value()) {
                        minute.set(m as u32);
                    }
                } />
            <p class="insp-range" id="runs-at" role="status">{answer}</p>
        </div>
        <p class="insp-range" id="plans-transition">{words(w, "jn-plans-transition")}</p>
    };
    view! {
        <section class="insp-sec" id="signal-plans" aria-labelledby="i-h-plans">
            <p class="insp-range">{words(w, "jn-plans-intro")}</p>
            {chooser}
            <h4 class="phase-moves-h" id="plans-list-h">{words(w, "jn-plans-list")}</h4>
            <ul class="plans-list" id="plans-list" aria-labelledby="plans-list-h"><For each=move || ids.get() key=|id| *id children=item/></ul>
            {adder}
            <p class="insp-range" id="plans-bounds">{bounds}</p>
            <h4 class="phase-moves-h" id="plans-schedule-h">{words(w, "jn-plans-schedule")}</h4>
            {days}
            {runs}
        </section>
    }
}

/// The schedule of day type `day` as a table, one row a period, keyed by its start, plan and end (ids name the start, so
/// they stay unique): its start (a time field, the first's fixed at 00:00; a start changed moves the focus to the
/// period's new start field),
/// its end, its plan (a choice), and a button that removes it (the first stays); then a new period's start and plan. A
/// focusable region named by its caption, as the plan's other tables. Locked read-only.
fn schedule_table(
    w: Watch,
    day: DayType,
    plans: Memo<Option<crate::junction::model::read_model::PlansView>>,
    ids: Memo<Vec<u32>>,
    name_of: impl Fn(u32) -> String + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let periods =
        Memo::new(move |_| plans.with(|p| p.as_ref().and_then(|p| p.days.iter().find(|d| d.day == day).map(|d| d.periods.clone())).unwrap_or_default()));
    let label = move |key: &'static str, start: u32| {
        move || tr(w, key, Args::new().str("time", cityloom_util_text_model::said::hhmm(start as i32)).str("day", w.tr(day.on_key())))
    };
    let d = day.id();
    // A row a period, keyed by its start and plan: an edit of either makes the row again.
    let row = move |p: PeriodView| {
        let start = p.start_min;
        let first = start == 0;
        let end = if p.end_min >= MINUTES_A_DAY { w.tr("jn-plans-midnight") } else { cityloom_util_text_model::said::hhmm(p.end_min as i32) };
        let start_cell = if first {
            view! { <th scope="row">{cityloom_util_text_model::said::hhmm(0)}</th> }.into_any()
        } else {
            view! {
                <th scope="row">
                    <input type="time" step="60" id=format!("period-start-{d}-{start}") aria-label=label("jn-period-start-of", start)
                        value=cityloom_util_text_model::said::hhmm(start as i32)
                        on:change=move |ev| {
                            let input = event_target::<HtmlInputElement>(&ev);
                            let to = minute_of(&input.value()).unwrap_or(-1);
                            if !w.edit(|j| j.set_period_start(day, start, to)) {
                                input.set_value(&cityloom_util_text_model::said::hhmm(start as i32));
                            } else if to != start as i32 {
                                // The row is keyed by its start, so it is drawn again (and may move): the focus follows
                                // the period to its new start field once it is there, never left on the body.
                                focus_after_swap(format!("period-start-{d}-{to}"));
                            }
                        } />
                </th>
            }
            .into_any()
        };
        let change = if first {
            view! { <td class="insp-range">{words(w, "jn-period-first")}</td> }.into_any()
        } else {
            view! {
                <td>
                    <button type="button" class="btn btn--outline danger" id=format!("period-remove-{d}-{start}") aria-label=label("jn-period-remove-of", start)
                        on:click=move |_| { if w.edit(|j| j.remove_period(day, start)) { focus_id(&format!("period-new-start-{d}")) } }>
                        {words(w, "jn-plans-remove")}
                    </button>
                </td>
            }
            .into_any()
        };
        view! {
            <tr>
                {start_cell}
                <td>{end}</td>
                <td>
                    <select id=format!("period-plan-{d}-{start}") aria-label=label("jn-period-plan-of", start)
                        on:change=move |ev| {
                            let select = event_target::<HtmlSelectElement>(&ev);
                            let Ok(id) = select.value().parse::<u32>() else { return };
                            if !w.edit(|j| j.set_period_plan(day, start, id)) {
                                select.set_value(&p.plan.to_string());
                            } else if id != p.plan {
                                // The row is keyed by its plan too, so it is drawn again: the focus follows the period
                                // to its new choice of plan (the same id: it names the start), never left on the body.
                                focus_after_swap(format!("period-plan-{d}-{start}"));
                            }
                        }>
                        {plan_options(ids, name_of, move || p.plan)}
                    </select>
                </td>
                {change}
            </tr>
        }
    };
    let new_start = NodeRef::<leptos::html::Input>::new();
    let new_plan = NodeRef::<leptos::html::Select>::new();
    let add = move || {
        let (Some(start), Some(plan)) = (new_start.get_untracked(), new_plan.get_untracked()) else { return };
        let minute = minute_of(&start.value()).unwrap_or(-1);
        let id = plan.value().parse::<u32>().unwrap_or(DEFAULT_PLAN);
        if w.edit(|j| j.add_period(day, minute, id)) {
            start.set_value("");
        }
    };
    let caption = format!("schedule-{d}-caption");
    let day_named = move || tr(w, "jn-period-new", Args::new().str("day", w.tr(day.on_key())));
    locked(
        w.read_only(),
        view! {
            <DataTable id=caption caption=words(w, day.key()) attr:id=format!("schedule-{d}")>
                <thead>
                    <tr>
                        <th scope="col">{words(w, "jn-plans-col-start")}</th>
                        <th scope="col">{words(w, "jn-plans-col-end")}</th>
                        <th scope="col">{words(w, "jn-plans-col-plan")}</th>
                        <th scope="col">{words(w, "jn-plans-col-change")}</th>
                    </tr>
                </thead>
                <tbody><For each=move || periods.get() key=|p| (p.start_min, p.plan, p.end_min) children=row/></tbody>
            </DataTable>
            <div class="period-add" role="group" aria-label=day_named>
                <input type="time" step="60" id=format!("period-new-start-{d}") node_ref=new_start
                    aria-label=move || tr(w, "jn-period-new-start", Args::new().str("day", w.tr(day.on_key()))) />
                <select id=format!("period-new-plan-{d}") node_ref=new_plan
                    aria-label=move || tr(w, "jn-period-new-plan", Args::new().str("day", w.tr(day.on_key())))>
                    {plan_options(ids, name_of, || DEFAULT_PLAN)}
                </select>
                <button type="button" class="btn btn--outline" id=format!("period-add-{d}")
                    aria-label=move || tr(w, "jn-period-add-of", Args::new().str("day", w.tr(day.on_key())))
                    on:click=move |_| add()>
                    {words(w, "jn-period-add")}
                </button>
            </div>
        },
    )
}

/// Pedestrian calls (#60), in the plan's level: each crossing on call (walked only when someone calls it, with its calls
/// an hour and how it detects them, a push button or passive detection, CLM-17) or on recall (walked every time its
/// phases run, which calls cannot change), the placeholder figures that bound the service, the calls of the hour added
/// up by crossing, the findings, and every call in a fold.
/// A crossing no phase walks says so, and a box put on call there is refused with that reason. It decides nothing:
/// the modes, rows, totals and findings all come from the view.
fn calls_section(w: Watch, drawn: Memo<bool>) -> impl IntoView {
    // Everything below reads the calls through this memo, so an edit that leaves them as they were redraws none of it.
    let calls = Memo::new(move |_| w.view().signal.as_ref().map(|s| s.calls.clone()).unwrap_or_default());
    let uids = Memo::new(move |_| calls.with(|c| c.crossings.iter().map(|c| c.uid).collect::<Vec<u32>>()));
    let crossing = move |uid: u32| calls.with(|c| c.crossings.iter().find(|c| c.uid == uid).cloned());
    let bounds = move || {
        let speed = Units::Metres.fixed_in(CLEARANCE_MM_PER_S as i32, 1, w.i18n().locale());
        let args = Args::new().num("walk", i64::from(WALK_S)).str("speed", speed).num("max", i64::from(MAX_EXTENSION_S));
        tr(w, "jn-calls-bounds", args.num("limit", i64::from(WAIT_LIMIT_S)))
    };
    let item = move |uid: u32| {
        let street = move || crossing(uid).map(|c| w.say(&c.label)).unwrap_or_default();
        let on = move || crossing(uid).is_some_and(|c| c.on_call);
        let (box_id, rate_id, status_id, range_id) =
            (format!("call-on-{uid}"), format!("call-rate-{uid}"), format!("call-status-{uid}"), format!("call-range-{uid}"));
        let status = move || match crossing(uid) {
            Some(c) if c.on_call && c.totals.is_some() => {
                let t = c.totals.unwrap_or_default();
                tr(w, "jn-calls-need", Args::new().num("walk", i64::from(WALK_S)).num("clearance", i64::from(t.clearance_s)).num("need", i64::from(t.need_s)))
            }
            Some(c) if !c.walked => w.tr("jn-calls-unwalked"),
            Some(c) if c.on_call => String::new(),
            _ => w.tr("jn-calls-recall"),
        };
        let rate_value = move || crossing(uid).map(|c| c.rate.to_string()).unwrap_or_default();
        let set_rate = move |v: f64| {
            // A typed number is rounded to a whole call; one that is not finite or is out of range is refused by the model.
            if v.is_finite() && v.abs() < f64::from(i32::MAX) {
                w.set_call_rate(uid, v.round() as i32);
            }
        };
        let described = status_id.clone();
        let rate = move || {
            let (field, hint) = (rate_id.clone(), range_id.clone());
            on().then(|| {
                view! {
                    <span class="call-rate">
                        <label for=field.clone()>{words(w, "jn-calls-rate")}</label>
                        <input type="text" inputmode="numeric" autocomplete="off" id=field class="call-rate-field" aria-describedby=hint.clone()
                            value=rate_value prop:value=rate_value
                            on:keydown=move |ev| {
                                if let Some(dir) = step_key(&ev.key()) {
                                    ev.prevent_default();
                                    let now = crossing(uid).map_or(0, |c| c.rate as i32);
                                    w.set_call_rate(uid, now.saturating_add(dir));
                                }
                            }
                            on:change=move |ev| {
                                let input = event_target::<HtmlInputElement>(&ev);
                                commit_typed(&input.value(), &set_rate);
                                // What the field holds is the model's rate, whether it took the edit or refused it.
                                input.set_value(&rate_value());
                            } />
                        <span class="insp-range" id=hint>
                            {move || tr(w, "jn-calls-rate-range", Args::new().num("min", 0).num("max", i64::from(MAX_CALLS_PER_HOUR)))}
                        </span>
                    </span>
                }
            })
        };
        // How the crossing detects people, while it is on call: a radio group named by its heading and described by what
        // the chosen detection does. Made again only when the crossing goes on or off call, so an option keeps the focus.
        let on_call = Memo::new(move |_| crossing(uid).is_some_and(|c| c.on_call));
        let detection = move || crossing(uid).map_or(Detection::PushButton, |c| c.detection);
        let detect = move || {
            on_call.get().then(|| {
                let (group, head, help) = (format!("call-detect-{uid}"), format!("call-detect-h-{uid}"), format!("call-detect-help-{uid}"));
                let draw = {
                    let group = group.clone();
                    move |choice| {
                        let named = match choice {
                            Detection::PushButton => ("push-button", "jn-calls-detection-push-button"),
                            Detection::Passive => ("passive", "jn-calls-detection-passive"),
                        };
                        mode_option(w, &group, named)
                    }
                };
                let help_text = move || match detection() {
                    Detection::PushButton => w.tr("jn-calls-detection-push-button-help"),
                    Detection::Passive => tr(w, "jn-calls-detection-passive-help", Args::new().num("limit", i64::from(WAIT_LIMIT_S))),
                };
                let (named_by, described_by) = (head.clone(), help.clone());
                view! {
                    <span class="call-detect-h" id=head>{words(w, "jn-calls-detection")}</span>
                    <RadioGroup
                        options=Signal::derive(|| vec![Detection::PushButton, Detection::Passive])
                        chosen=Signal::derive(move || Some(detection()))
                        draw=draw
                        choose=Callback::new(move |choice| {
                            w.set_detection(uid, choice);
                        })
                        naming=RadioNaming::default().id(group).labelled_by(named_by).described_by(described_by)
                        class="opts call-detect"
                    />
                    <p class="insp-range" id=help>{help_text}</p>
                }
            })
        };
        let focus = box_id.clone();
        // The item stays a list item; the group that names the crossing is inside it.
        view! {
            <li>
                <div class="call-crossing" role="group" aria-label=move || tr(w, "jn-calls-group", Args::new().str("street", street()))>
                    <span class="call-name">{street}</span>
                    <label class="phase-move">
                        <input type="checkbox" id=box_id checked=on prop:checked=on aria-describedby=move || (!status().is_empty()).then(|| described.clone())
                            on:change=move |ev| {
                                let input = event_target::<HtmlInputElement>(&ev);
                                if !w.set_on_call(uid, input.checked()) {
                                    input.set_checked(on());
                                }
                                focus_after_swap(focus.clone());
                            } />
                        <span>{words(w, "jn-calls-on-call")}</span>
                    </label>
                    {rate}
                    {detect}
                    <p class="insp-range" id=status_id>{status}</p>
                </div>
            </li>
        }
    };
    // One row a crossing, keyed by its totals: a row is made again only when its numbers change.
    let totals = move || calls.with(|c| c.crossings.iter().filter_map(|c| c.totals).collect::<Vec<_>>());
    // A row's street is looked up by its uid, never copied in: a turn or an undo can rename a street and leave its
    // numbers (the row's key) as they were.
    let street_of = move |uid: u32| calls.with(|c| c.crossings.iter().find(|x| x.uid == uid).map(|x| w.say(&x.label)).unwrap_or_default());
    let has_totals = Memo::new(move |_| calls.with(|c| c.crossings.iter().any(|c| c.totals.is_some())));
    let total_row = move |t: Totals| {
        // The longest wait as the totals give it; with none, a dash for the eye and words for a screen reader.
        let longest = move || match t.longest_wait_s {
            Some(wait) => tr(w, "jn-calls-seconds", Args::new().num("seconds", i64::from(wait))).into_any(),
            None => view! { <span aria-hidden="true">{words(w, "jn-calls-no-wait")}</span><span class="sr-only">{words(w, "jn-calls-no-wait-said")}</span> }
                .into_any(),
        };
        view! {
            <tr>
                <th scope="row">{move || street_of(t.arm)}</th>
                <td>{t.calls}</td>
                <td>{t.served}</td>
                <td>{t.delayed}</td>
                <td>{t.cancelled}</td>
                // Calls the crossing could not serve are a problem, marked as the checks mark one.
                <td class=(t.not_served > 0).then_some("bad")>{t.not_served}</td>
                <td>{t.extended}</td>
                <td>{t.walks_skipped}</td>
                <td>{longest}</td>
            </tr>
        }
    };
    let totals_table = move || {
        has_totals.get().then(|| {
            view! {
                // Wider than a narrow panel: the box scrolls, and is a region the keys reach and its caption names.
                <DataTable id="calls-totals-caption" caption=words(w, "jn-calls-totals-caption") attr:id="calls-totals">
                    <thead>
                        <tr>
                            <th scope="col">{words(w, "jn-calls-col-crossing")}</th>
                            <th scope="col">{words(w, "jn-calls-col-calls")}</th>
                            <th scope="col">{words(w, "jn-calls-col-served")}</th>
                            <th scope="col">{words(w, "jn-calls-col-delayed")}</th>
                            <th scope="col">{words(w, "jn-calls-col-cancelled")}</th>
                            <th scope="col">{words(w, "jn-calls-col-not-served")}</th>
                            <th scope="col">{words(w, "jn-calls-col-extended")}</th>
                            <th scope="col">{words(w, "jn-calls-col-skipped")}</th>
                            <th scope="col">{words(w, "jn-calls-col-longest")}</th>
                        </tr>
                    </thead>
                    <tbody><For each=totals key=|t| *t children=total_row/></tbody>
                </DataTable>
            }
        })
    };
    let findings = move || {
        let found = calls.with(|c| c.findings.clone());
        (!found.is_empty()).then(|| {
            let items = found.into_iter().map(|f| view! { <li>{move || w.say(&f)}</li> }).collect_view();
            view! {
                <h4 class="phase-moves-h" id="calls-findings-h">{words(w, "jn-calls-findings")}</h4>
                <ul class="calls-findings" id="calls-findings" aria-labelledby="calls-findings-h">{items}</ul>
            }
        })
    };
    // Every call, keyed by the call itself: a row is made again only when what happened to it changes.
    let n_rows = Memo::new(move |_| calls.with(|c| c.rows.len()));
    let rows = move || calls.with(|c| c.rows.clone());
    let call_row = move |r: CallRowView| {
        view! { <tr><th scope="row">{move || street_of(r.call.arm)}</th><td>{move || w.say(&r.at)}</td><td>{move || w.say(&r.outcome)}</td></tr> }
    };
    let every_call = move || {
        (n_rows.get() > 0).then(|| {
            view! {
                <Fold label=Signal::derive(move || tr(w, "jn-calls-rows", Args::new().num("n", n_rows.get() as i64))) attr:id="calls-rows">
                    <DataTable id="calls-rows-caption" caption=words(w, "jn-calls-rows-caption")>
                        <thead>
                            <tr>
                                <th scope="col">{words(w, "jn-calls-col-crossing")}</th>
                                <th scope="col">{words(w, "jn-calls-col-at")}</th>
                                <th scope="col">{words(w, "jn-calls-col-outcome")}</th>
                            </tr>
                        </thead>
                        <tbody><For each=rows key=|r| r.call children=call_row/></tbody>
                    </DataTable>
                </Fold>
            }
        })
    };
    let none_on_call = Memo::new(move |_| calls.with(|c| !c.crossings.iter().any(|c| c.on_call)));
    move || {
        drawn.get().then(|| {
            view! {
                <section class="insp-sec" id="signal-calls" aria-labelledby="i-h-calls">
                    <p class="insp-range">{words(w, "jn-calls-intro")}</p>
                    <p class="insp-range" id="calls-bounds">{bounds}</p>
                    // The on-call boxes and the rate fields edit: offered disabled on a junction shown read-only.
                    {locked(w.read_only(), view! { <ul class="calls-crossings"><For each=move || uids.get() key=|u| *u children=item/></ul> })}
                    {move || none_on_call.get().then(|| view! { <p class="insp-range" id="calls-none">{words(w, "jn-calls-none")}</p> })}
                    {totals_table}
                    {findings}
                    {every_call}
                </section>
            }
        })
    }
}

/// Vehicle actuation (CLM-12), in the plan's level after the pedestrian calls: each street with a phase of its own on
/// recall (its phase every cycle at its green) or actuated (called and extended by the vehicles on its approach), with,
/// while actuated, its trigger and bounds, the four settings as number fields with steppers, and what its phase did
/// over the hour; then the placeholder figures, the actuated phases and the approaches added up, and the findings. A
/// street without a phase of its own says so, and choosing actuated there is refused with that reason. It decides
/// nothing: the modes, settings, totals and findings all come from the view.
fn actuation_section(w: Watch, drawn: Memo<bool>) -> impl IntoView {
    // Everything below reads the actuation through this memo, so an edit that leaves it as it was redraws none of it.
    let act = Memo::new(move |_| w.view().signal.as_ref().map(|s| s.actuation.clone()).unwrap_or_default());
    let uids = Memo::new(move |_| act.with(|a| a.streets.iter().map(|s| s.uid).collect::<Vec<u32>>()));
    let street = move |uid: u32| act.with(|a| a.streets.iter().find(|s| s.uid == uid).cloned());
    let name_of = move |uid: u32| act.with(|a| a.streets.iter().find(|s| s.uid == uid).map(|s| w.say(&s.label)).unwrap_or_default());
    let bounds = move || {
        let d = Actuation::default();
        let args = Args::new().num("min", i64::from(d.min_green_s)).num("gap", i64::from(d.gap_s)).num("max", i64::from(d.max_green_s));
        tr(w, "jn-act-bounds", args.num("vehicles", i64::from(d.vehicles)))
    };
    let item = move |uid: u32| {
        let settings = move || street(uid).and_then(|s| s.settings);
        // Made again only when the street goes on or off recall, so a radio or a field keeps the focus.
        let actuated = Memo::new(move |_| settings().is_some());
        let status_id = format!("act-status-{uid}");
        let status = move || match street(uid) {
            Some(s) if !s.has_phase && s.settings.is_none() => w.tr("jn-act-no-phase"),
            Some(s) => match s.settings {
                None => w.tr("jn-act-recall"),
                Some(a) => {
                    let args = Args::new().num("min", i64::from(a.min_green_s)).num("gap", i64::from(a.gap_s)).num("max", i64::from(a.max_green_s));
                    let trigger = tr(w, "jn-act-trigger", args);
                    // The floor its own phase runs, when a walk on recall makes it more than the minimum.
                    let floor = act.with(|v| v.phases.iter().filter(|p| p.arm == uid).map(|p| p.floor_s).max()).filter(|&f| f > a.min_green_s);
                    match floor {
                        Some(f) => format!("{trigger} {}", tr(w, "jn-act-floor", Args::new().num("floor", i64::from(f)))),
                        None => trigger,
                    }
                }
            },
            None => String::new(),
        };
        let effect = move || {
            let mine: Vec<PhaseTotals> = act.with(|v| v.phases.iter().filter(|p| p.arm == uid).copied().collect());
            (actuated.get() && !mine.is_empty()).then(|| {
                let sum = |f: fn(&PhaseTotals) -> u32| mine.iter().map(f).sum::<u32>();
                let args = Args::new()
                    .num("greens", i64::from(sum(|p| p.served)))
                    .num("skipped", i64::from(sum(|p| p.skipped)))
                    .num("extended", i64::from(sum(|p| p.extended)))
                    .num("extended_s", i64::from(sum(|p| p.extended_s)))
                    .num("early", i64::from(sum(|p| p.ended_early)));
                view! { <p class="insp-range" id=format!("act-effect-{uid}")>{tr(w, "jn-act-effect", args)}</p> }
            })
        };
        let (group, head) = (format!("act-mode-{uid}"), format!("act-mode-h-{uid}"));
        let draw = {
            let group = group.clone();
            move |on| mode_option(w, &group, if on { ("actuated", "jn-act-mode-actuated") } else { ("recall", "jn-act-mode-recall") })
        };
        let fields = move || {
            actuated.get().then(|| view! { <div class="act-fields">{Field::ALL.into_iter().map(|f| act_field(w, uid, f, settings)).collect_view()}</div> })
        };
        let (named_by, described_by) = (head.clone(), status_id.clone());
        view! {
            <li>
                <div class="act-street" role="group" aria-label=move || tr(w, "jn-act-group", Args::new().str("street", name_of(uid)))>
                    <span class="act-name">{move || name_of(uid)}</span>
                    <span class="act-mode-h" id=head>{words(w, "jn-act-mode")}</span>
                    <RadioGroup
                        options=Signal::derive(|| vec![false, true])
                        chosen=Signal::derive(move || Some(actuated.get()))
                        draw=draw
                        choose=Callback::new(move |on| {
                            w.set_actuated(uid, on);
                        })
                        naming=RadioNaming::default().id(group).labelled_by(named_by).described_by(described_by)
                        class="opts act-mode"
                    />
                    <p class="insp-range" id=status_id>{status}</p>
                    {fields}
                    {effect}
                </div>
            </li>
        }
    };
    let has_phases = Memo::new(move |_| act.with(|a| !a.phases.is_empty()));
    // A phase's name is looked up by its place, never copied in: an undo that renames a street keeps the rows right.
    let phase_name = move |k: usize| w.view().signal.as_ref().and_then(|s| s.phases.get(k)).map(|p| w.say(&p.name)).unwrap_or_default();
    let phase_rows = move || act.with(|a| a.phases.clone());
    let phase_row = move |t: PhaseTotals| {
        view! {
            <tr>
                <th scope="row">{move || phase_name(t.phase)}</th>
                <td>{t.served}</td>
                <td>{t.skipped}</td>
                <td>{t.extended}</td>
                <td>{move || tr(w, "jn-calls-seconds", Args::new().num("seconds", i64::from(t.extended_s)))}</td>
                <td>{t.ended_early}</td>
            </tr>
        }
    };
    let phases_table = move || {
        has_phases.get().then(|| {
            view! {
                // Wider than a narrow panel: the box scrolls, and is a region the keys reach and its caption names.
                <DataTable id="actuation-phases-caption" caption=words(w, "jn-act-phases-caption") attr:id="actuation-phases">
                    <thead>
                        <tr>
                            <th scope="col">{words(w, "jn-act-col-phase")}</th>
                            <th scope="col">{words(w, "jn-calls-col-served")}</th>
                            <th scope="col">{words(w, "jn-act-col-skipped")}</th>
                            <th scope="col">{words(w, "jn-act-col-extended")}</th>
                            <th scope="col">{words(w, "jn-act-col-extended-by")}</th>
                            <th scope="col">{words(w, "jn-act-col-ended-early")}</th>
                        </tr>
                    </thead>
                    <tbody><For each=phase_rows key=|t| *t children=phase_row/></tbody>
                </DataTable>
            }
        })
    };
    let approach_rows = move || act.with(|a| a.approaches.clone());
    let wait = move |s: Option<u32>| match s {
        Some(wait) => tr(w, "jn-calls-seconds", Args::new().num("seconds", i64::from(wait))).into_any(),
        None => {
            view! { <span aria-hidden="true">{words(w, "jn-calls-no-wait")}</span><span class="sr-only">{words(w, "jn-act-no-wait-said")}</span> }.into_any()
        }
    };
    let approach_row = move |t: ApproachTotals| {
        view! {
            <tr>
                <th scope="row">{move || name_of(t.arm)}</th>
                <td>{t.vehicles}</td>
                <td>{t.served}</td>
                // Vehicles the hour could not serve are a problem, marked as the checks mark one.
                <td class=(t.not_served > 0).then_some("bad")>{t.not_served}</td>
                <td>{move || wait(t.average_wait_s)}</td>
                <td>{move || wait(t.longest_wait_s)}</td>
            </tr>
        }
    };
    let approaches_table = move || {
        act.with(|a| !a.approaches.is_empty()).then(|| {
            view! {
                <DataTable id="actuation-approaches-caption" caption=words(w, "jn-act-approaches-caption") attr:id="actuation-approaches">
                    <thead>
                        <tr>
                            <th scope="col">{words(w, "jn-act-col-approach")}</th>
                            <th scope="col">{words(w, "jn-act-col-vehicles")}</th>
                            <th scope="col">{words(w, "jn-calls-col-served")}</th>
                            <th scope="col">{words(w, "jn-calls-col-not-served")}</th>
                            <th scope="col">{words(w, "jn-act-col-average")}</th>
                            <th scope="col">{words(w, "jn-calls-col-longest")}</th>
                        </tr>
                    </thead>
                    <tbody><For each=approach_rows key=|t| *t children=approach_row/></tbody>
                </DataTable>
            }
        })
    };
    let findings = move || {
        let found = act.with(|a| a.findings.clone());
        (!found.is_empty()).then(|| {
            let items = found.into_iter().map(|f| view! { <li>{move || w.say(&f)}</li> }).collect_view();
            view! {
                <h4 class="phase-moves-h" id="actuation-findings-h">{words(w, "jn-calls-findings")}</h4>
                <ul class="calls-findings" id="actuation-findings" aria-labelledby="actuation-findings-h">{items}</ul>
            }
        })
    };
    let none_actuated = Memo::new(move |_| act.with(|a| !a.streets.iter().any(|s| s.settings.is_some())));
    move || {
        drawn.get().then(|| {
            view! {
                <section class="insp-sec" id="signal-actuation" aria-labelledby="i-h-actuation">
                    <p class="insp-range">{words(w, "jn-act-intro")}</p>
                    <p class="insp-range" id="actuation-bounds">{bounds}</p>
                    // The modes and the settings edit: offered disabled on a junction shown read-only.
                    {locked(w.read_only(), view! { <ul class="act-streets"><For each=move || uids.get() key=|u| *u children=item/></ul> })}
                    {move || none_actuated.get().then(|| view! { <p class="insp-range" id="actuation-none">{words(w, "jn-act-none")}</p> })}
                    {phases_table}
                    {approaches_table}
                    {findings}
                </section>
            }
        })
    }
}

/// What a table of the hour is: the section and the part of it it shows (its caption is `<section>-<part>-caption`, and
/// the table itself is `<section>-<part>` when `named`), its caption's message and its column heads' messages.
struct Table {
    section: &'static str,
    part: &'static str,
    named: bool,
    caption: &'static str,
    heads: &'static [&'static str],
}

/// A table of the hour with `body` as its rows. Wider than a narrow panel: the box scrolls, and is a region the keys
/// reach and its caption names.
fn hour_table(w: Watch, t: Table, body: impl IntoView + 'static) -> impl IntoView {
    let (section, part) = (t.section, t.part);
    let caption_id = format!("{section}-{part}-caption");
    let id = t.named.then(|| format!("{section}-{part}"));
    let heads = t.heads.iter().map(|&k| view! { <th scope="col">{words(w, k)}</th> }).collect_view();
    view! {
        <DataTable id=caption_id caption=words(w, t.caption) attr:id=id>
            <thead>
                <tr>{heads}</tr>
            </thead>
            <tbody>{body}</tbody>
        </DataTable>
    }
}

/// A wait of the hour as a table cell: its seconds, or with none (nobody served), a dash for the eye and `said` for a
/// screen reader.
fn wait_cell(w: Watch, s: Option<u32>, said: &'static str) -> AnyView {
    match s {
        Some(wait) => tr(w, "jn-calls-seconds", Args::new().num("seconds", i64::from(wait))).into_any(),
        None => view! { <span aria-hidden="true">{words(w, "jn-calls-no-wait")}</span><span class="sr-only">{words(w, said)}</span> }.into_any(),
    }
}

/// What a rate field of the hour is: the field's id and its hint's, its label's message, and its range's message and
/// upper bound (the lower is 0).
struct RateField {
    id: String,
    hint: String,
    label: &'static str,
    range: &'static str,
    max: u32,
}

/// A rate an hour as a number field, `now` the rate the model holds: the arrow keys step it by one, and a typed number
/// is rounded to a whole one. `set` asks the model for a rate, which refuses one out of range; what the field holds after
/// a change is the model's rate, whether it took the edit or refused it.
fn rate_field(
    w: Watch,
    f: RateField,
    now: impl Fn() -> Option<u32> + Copy + Send + Sync + 'static,
    set: impl Fn(i32) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let RateField { id, hint, label, range, max } = f;
    let value = move || now().map(|r| r.to_string()).unwrap_or_default();
    let typed = move |v: f64| {
        // One that is not finite or is out of range is refused by the model.
        if v.is_finite() && v.abs() < f64::from(i32::MAX) {
            set(v.round() as i32);
        }
    };
    view! {
        <span class="call-rate">
            <label for=id.clone()>{words(w, label)}</label>
            <input type="text" inputmode="numeric" autocomplete="off" id=id class="call-rate-field" aria-describedby=hint.clone()
                value=value prop:value=value
                on:keydown=move |ev| {
                    if let Some(dir) = step_key(&ev.key()) {
                        ev.prevent_default();
                        set(now().map_or(0, |r| r as i32).saturating_add(dir));
                    }
                }
                on:change=move |ev| {
                    let input = event_target::<HtmlInputElement>(&ev);
                    commit_typed(&input.value(), &typed);
                    input.set_value(&value());
                } />
            <span class="insp-range" id=hint>{move || tr(w, range, Args::new().num("min", 0).num("max", i64::from(max)))}</span>
        </span>
    }
}

/// The findings of `section`, `found`, as the list `<section>-findings` under its heading.
fn findings_list(w: Watch, section: &'static str, found: Vec<Said>) -> impl IntoView {
    let (list, head) = (format!("{section}-findings"), format!("{section}-findings-h"));
    let named_by = head.clone();
    let items = found.into_iter().map(|f| view! { <li>{move || w.say(&f)}</li> }).collect_view();
    view! {
        <h4 class="phase-moves-h" id=head>{words(w, "jn-calls-findings")}</h4>
        <ul class="calls-findings" id=list aria-labelledby=named_by>{items}</ul>
    }
}

/// Bicycle detection (CLM-13), in the plan's level after vehicle actuation: each bike movement the plan runs on recall
/// (with every phase that lets it go) or on detection (served when a cyclist is detected), named by the streets it goes
/// from and to; while on detection its trigger and bound (minimum green + clearance, the longest extension), its
/// cyclists an hour, and what its calls did over the hour; then the placeholder figures, the movements' calls added up,
/// the findings and every call. A movement no phase runs says so, and on detection there is refused with that reason.
/// It decides nothing: the modes, rates, totals and findings all come from the view.
fn bikes_section(w: Watch, drawn: Memo<bool>) -> impl IntoView {
    // Everything below reads the bicycle calls through this memo, so an edit that leaves them as they were redraws none
    // of it.
    let bikes = Memo::new(move |_| w.view().signal.as_ref().map(|s| s.bicycles.clone()).unwrap_or_default());
    let uids = Memo::new(move |_| bikes.with(|b| b.movements.iter().map(|m| m.uid).collect::<Vec<u32>>()));
    let movement = move |uid: u32| bikes.with(|b| b.movements.iter().find(|m| m.uid == uid).cloned());
    // A movement is named by its streets, looked up by its uid, never copied in: an undo that renames a street keeps
    // every name right.
    let name_of = move |uid: u32| {
        movement(uid)
            .map(|m| {
                let street = w.say(&m.label);
                match &m.to {
                    Some(to) => tr(w, "jn-bikes-group-to", Args::new().str("street", street).str("to", w.say(to))),
                    None => tr(w, "jn-bikes-group", Args::new().str("street", street)),
                }
            })
            .unwrap_or_default()
    };
    let bounds = move || {
        let speed = Units::Metres.fixed_in(bicycles::SPEED_MM_PER_S as i32, 1, w.i18n().locale());
        let args = Args::new().num("rate", i64::from(bicycles::DEFAULT_CYCLISTS_PER_HOUR)).num("min", i64::from(bicycles::MIN_GREEN_S));
        tr(w, "jn-bikes-bounds", args.str("speed", speed).num("max", i64::from(bicycles::MAX_EXTENSION_S)))
    };
    let item = move |uid: u32| {
        // Made again only when the movement goes on or off detection, so a radio or the field keeps the focus.
        let on = Memo::new(move |_| movement(uid).is_some_and(|m| m.on_detection));
        let (status_id, rate_id, range_id) = (format!("bike-status-{uid}"), format!("bike-rate-{uid}"), format!("bike-range-{uid}"));
        let status = move || match movement(uid) {
            Some(m) if !m.ridden => w.tr("jn-bikes-not-ridden"),
            Some(m) if m.on_detection => {
                let length = w.units().length_in(m.length_mm, w.i18n().locale());
                let args = Args::new().num("min", i64::from(bicycles::MIN_GREEN_S)).num("clearance", i64::from(m.clearance_s)).str("length", length);
                tr(w, "jn-bikes-trigger", args.num("need", i64::from(m.need_s)).num("max", i64::from(bicycles::MAX_EXTENSION_S)))
            }
            Some(_) => w.tr("jn-bikes-recall"),
            None => String::new(),
        };
        let effect = move || {
            let totals = movement(uid).filter(|m| m.on_detection).and_then(|m| m.totals);
            totals.map(|t| {
                let args = Args::new()
                    .num("calls", i64::from(t.calls))
                    .num("served", i64::from(t.served))
                    .num("delayed", i64::from(t.delayed))
                    .num("extended", i64::from(t.extended))
                    .num("extended_s", i64::from(t.extended_s))
                    .num("not_served", i64::from(t.not_served));
                view! { <p class="insp-range" id=format!("bike-effect-{uid}")>{tr(w, "jn-bikes-effect", args)}</p> }
            })
        };
        let rate = move || {
            let field = RateField {
                id: rate_id.clone(),
                hint: range_id.clone(),
                label: "jn-bikes-rate",
                range: "jn-bikes-rate-range",
                max: bicycles::MAX_CYCLISTS_PER_HOUR,
            };
            on.get().then(|| {
                rate_field(
                    w,
                    field,
                    move || movement(uid).map(|m| m.rate),
                    move |rate| {
                        w.set_cyclists(uid, rate);
                    },
                )
            })
        };
        let (group, head) = (format!("bike-mode-{uid}"), format!("bike-mode-h-{uid}"));
        let draw = {
            let group = group.clone();
            move |detection| mode_option(w, &group, if detection { ("detection", "jn-bikes-mode-detection") } else { ("recall", "jn-bikes-mode-recall") })
        };
        let (named_by, described_by) = (head.clone(), status_id.clone());
        view! {
            <li>
                <div class="bike-movement" role="group" aria-label=move || name_of(uid)>
                    <span class="bike-name">{move || name_of(uid)}</span>
                    <span class="bike-mode-h" id=head>{words(w, "jn-bikes-mode")}</span>
                    <RadioGroup
                        options=Signal::derive(|| vec![false, true])
                        chosen=Signal::derive(move || Some(on.get()))
                        draw=draw
                        choose=Callback::new(move |detection| {
                            w.set_bike_detection(uid, detection);
                        })
                        naming=RadioNaming::default().id(group).labelled_by(named_by).described_by(described_by)
                        class="opts bike-mode"
                    />
                    <p class="insp-range" id=status_id>{status}</p>
                    {rate}
                    {effect}
                </div>
            </li>
        }
    };
    // One row a movement, keyed by its totals: a row is made again only when its numbers change.
    let totals = move || bikes.with(|b| b.movements.iter().filter_map(|m| m.totals).collect::<Vec<_>>());
    let has_totals = Memo::new(move |_| bikes.with(|b| b.movements.iter().any(|m| m.totals.is_some())));
    let wait = move |s: Option<u32>| wait_cell(w, s, "jn-bikes-no-wait-said");
    let total_row = move |t: bicycles::Totals| {
        let extended = move || tr(w, "jn-bikes-extended-cell", Args::new().num("count", i64::from(t.extended)).num("seconds", i64::from(t.extended_s)));
        view! {
            <tr>
                <th scope="row">{move || name_of(t.arm)}</th>
                <td>{t.calls}</td>
                <td>{t.served}</td>
                <td>{t.delayed}</td>
                <td>{extended}</td>
                <td>{move || wait(t.longest_wait_s)}</td>
            </tr>
        }
    };
    let totals_table = move || {
        has_totals.get().then(|| {
            let heads = &[
                "jn-bikes-col-movement",
                "jn-calls-col-calls",
                "jn-calls-col-served",
                "jn-calls-col-delayed",
                "jn-bikes-col-extended",
                "jn-calls-col-longest",
            ];
            let body = view! { <For each=totals key=|t| *t children=total_row/> };
            hour_table(w, Table { section: "bikes", part: "totals", named: true, caption: "jn-bikes-totals-caption", heads }, body)
        })
    };
    let findings = move || {
        let found = bikes.with(|b| b.findings.clone());
        (!found.is_empty()).then(|| findings_list(w, "bikes", found))
    };
    // Every call, keyed by the call itself: a row is made again only when what happened to it changes.
    let n_rows = Memo::new(move |_| bikes.with(|b| b.rows.len()));
    let rows = move || bikes.with(|b| b.rows.clone());
    let ride_row = move |r: RideRowView| {
        view! { <tr><th scope="row">{move || name_of(r.ride.arm)}</th><td>{move || w.say(&r.at)}</td><td>{move || w.say(&r.outcome)}</td></tr> }
    };
    let every_call = move || {
        (n_rows.get() > 0).then(|| {
            view! {
                <Fold label=Signal::derive(move || tr(w, "jn-bikes-rows", Args::new().num("n", n_rows.get() as i64))) attr:id="bikes-rows">
                    {hour_table(
                        w,
                        Table { section: "bikes", part: "rows", named: false, caption: "jn-bikes-rows-caption", heads: &["jn-bikes-col-movement", "jn-calls-col-at", "jn-calls-col-outcome"] },
                        view! { <For each=rows key=|r| r.ride children=ride_row/> },
                    )}
                </Fold>
            }
        })
    };
    let none_on = Memo::new(move |_| bikes.with(|b| !b.movements.iter().any(|m| m.on_detection)));
    move || {
        drawn.get().then(|| {
            view! {
                <section class="insp-sec" id="signal-bikes" aria-labelledby="i-h-bikes">
                    <p class="insp-range">{words(w, "jn-bikes-intro")}</p>
                    <p class="insp-range" id="bikes-bounds">{bounds}</p>
                    // The modes and the rate fields edit: offered disabled on a junction shown read-only.
                    {locked(w.read_only(), view! { <ul class="bike-movements"><For each=move || uids.get() key=|u| *u children=item/></ul> })}
                    {move || none_on.get().then(|| view! { <p class="insp-range" id="bikes-none">{words(w, "jn-bikes-none")}</p> })}
                    {totals_table}
                    {findings}
                    {every_call}
                </section>
            }
        })
    }
}

/// Transit signal priority (CLM-14), in the plan's level after bicycle detection: each street with transit gives its
/// buses no priority, an early green, a green extension or both; while it gives some, its trigger and bounds, its buses
/// an hour, what its buses met over the hour and the delay that moved to the other approaches; then the placeholder
/// figures, the streets' buses added up, the findings and every bus. A street with no phase of its own says so, and
/// priority there is refused with that reason. It decides nothing: the priorities, rates, totals and findings all come
/// from the view.
fn priority_section(w: Watch, drawn: Memo<bool>) -> impl IntoView {
    // Everything below reads the transit priority through this memo, so an edit that leaves it as it was redraws none of
    // it.
    let transit = Memo::new(move |_| w.view().signal.as_ref().map(|s| s.transit.clone()).unwrap_or_default());
    let uids = Memo::new(move |_| transit.with(|t| t.streets.iter().map(|s| s.uid).collect::<Vec<u32>>()));
    let street = move |uid: u32| transit.with(|t| t.streets.iter().find(|s| s.uid == uid).cloned());
    // A street is named by its uid, never copied in: an undo that renames a street keeps every name right.
    let name_of = move |uid: u32| street(uid).map(|s| w.say(&s.label)).unwrap_or_default();
    let bounds = move || {
        let args = Args::new().num("rate", i64::from(transit::DEFAULT_BUSES_PER_HOUR)).num("early", i64::from(transit::EARLY_GREEN_MAX_S));
        tr(w, "jn-transit-bounds", args.num("extension", i64::from(transit::EXTENSION_MAX_S)))
    };
    let item = move |uid: u32| {
        // Made again only when the street's priority goes on or off, so a radio or the field keeps the focus.
        let on = Memo::new(move |_| street(uid).is_some_and(|s| s.priority.is_some()));
        let mode = Memo::new(move |_| street(uid).and_then(|s| s.priority).map(|p| p.mode));
        let (status_id, rate_id, range_id) = (format!("transit-status-{uid}"), format!("transit-rate-{uid}"), format!("transit-range-{uid}"));
        let status = move || match street(uid) {
            Some(s) if !s.has_transit => w.tr("jn-transit-no-transit"),
            Some(s) if !s.has_phase => w.tr("jn-transit-no-phase"),
            Some(s) => {
                let args = Args::new().num("early", i64::from(transit::EARLY_GREEN_MAX_S)).num("extension", i64::from(transit::EXTENSION_MAX_S));
                match s.priority.map(|p| p.mode) {
                    None => w.tr("jn-transit-off"),
                    Some(Mode::EarlyGreen) => tr(w, "jn-transit-trigger-early-green", args),
                    Some(Mode::Extension) => tr(w, "jn-transit-trigger-extension", args),
                    Some(Mode::Both) => tr(w, "jn-transit-trigger-both", args),
                }
            }
            None => String::new(),
        };
        let effect = move || {
            let s = street(uid).filter(|s| s.priority.is_some())?;
            let t = s.totals?;
            let args = Args::new()
                .num("buses", i64::from(t.buses))
                .num("on_arrival", i64::from(t.on_arrival))
                .num("early", i64::from(t.early_green))
                .num("extended", i64::from(t.extended))
                .num("delayed", i64::from(t.delayed))
                .num("not_served", i64::from(t.not_served))
                .num("moved", i64::from(t.moved_s));
            let moved = s.moved.map(|list| {
                view! { <p class="insp-range" id=format!("transit-moved-{uid}")>{move || tr(w, "jn-transit-moved", Args::new().str("list", w.say(&list)))}</p> }
            });
            Some(view! { <p class="insp-range" id=format!("transit-effect-{uid}")>{tr(w, "jn-transit-effect", args)}</p> {moved} })
        };
        let rate = move || {
            let field = RateField {
                id: rate_id.clone(),
                hint: range_id.clone(),
                label: "jn-transit-rate",
                range: "jn-transit-rate-range",
                max: transit::MAX_BUSES_PER_HOUR,
            };
            on.get().then(|| {
                rate_field(
                    w,
                    field,
                    move || street(uid).and_then(|s| s.priority).map(|p| p.buses),
                    move |rate| {
                        w.set_buses(uid, rate);
                    },
                )
            })
        };
        let timetable = Memo::new(move |_| {
            let rate = street(uid).and_then(|s| s.priority)?.buses;
            let (figure, held) = w.timetable_buses(uid)?;
            Some((figure, held, figure == rate))
        });
        let timetable_note = {
            let (field_id, read_only) = (format!("transit-rate-{uid}"), w.read_only());
            move || {
                let (figure, held, same) = timetable.get()?;
                let note_id = format!("transit-timetable-{uid}");
                let described_by = note_id.clone();
                let key = match (held, same) {
                    (false, true) => "jn-transit-timetable-same",
                    (false, false) => "jn-transit-timetable-differs",
                    (true, true) => "jn-transit-timetable-held-same",
                    (true, false) => "jn-transit-timetable-held-differs",
                };
                let args = move || Args::new().num("count", i64::from(figure)).num("max", i64::from(transit::MAX_BUSES_PER_HOUR));
                let button = (!same && !read_only).then(|| {
                    let field = field_id.clone();
                    view! {
                        <button type="button" class="btn btn--outline" id=format!("transit-use-timetable-{uid}") aria-describedby=described_by
                            on:click=move |_| {
                                // The button goes once the figures agree: the field takes the focus it had.
                                if w.use_timetable_buses(uid) {
                                    focus_after_swap(field.clone());
                                }
                            }>
                            {words(w, "jn-transit-timetable-use")}
                        </button>
                    }
                });
                Some(view! { <p class="insp-range" id=note_id>{move || tr(w, key, args())}</p> {button} })
            }
        };
        let (group, head) = (format!("transit-mode-{uid}"), format!("transit-mode-h-{uid}"));
        let draw = {
            let group = group.clone();
            move |choice| {
                let named = match choice {
                    None => ("off", "jn-transit-mode-off"),
                    Some(Mode::EarlyGreen) => ("early-green", "jn-transit-mode-early-green"),
                    Some(Mode::Extension) => ("extension", "jn-transit-mode-extension"),
                    Some(Mode::Both) => ("both", "jn-transit-mode-both"),
                };
                mode_option(w, &group, named)
            }
        };
        let (named_by, described_by) = (head.clone(), status_id.clone());
        view! {
            <li>
                <div class="transit-street" role="group" aria-label=move || tr(w, "jn-transit-group", Args::new().str("street", name_of(uid)))>
                    <span class="transit-name">{move || tr(w, "jn-transit-group", Args::new().str("street", name_of(uid)))}</span>
                    <span class="transit-mode-h" id=head>{words(w, "jn-transit-mode")}</span>
                    <RadioGroup
                        options=Signal::derive(|| vec![None, Some(Mode::EarlyGreen), Some(Mode::Extension), Some(Mode::Both)])
                        chosen=Signal::derive(move || Some(mode.get()))
                        draw=draw
                        choose=Callback::new(move |choice| {
                            w.set_transit_priority(uid, choice);
                        })
                        naming=RadioNaming::default().id(group).labelled_by(named_by).described_by(described_by)
                        class="opts transit-mode"
                    />
                    <p class="insp-range" id=status_id>{status}</p>
                    {rate}
                    {timetable_note}
                    {effect}
                </div>
            </li>
        }
    };
    // One row a street, keyed by its totals: a row is made again only when its numbers change.
    let totals = move || transit.with(|t| t.streets.iter().filter_map(|s| s.totals).collect::<Vec<_>>());
    let has_totals = Memo::new(move |_| transit.with(|t| t.streets.iter().any(|s| s.totals.is_some())));
    let seconds = move |s: u32| tr(w, "jn-calls-seconds", Args::new().num("seconds", i64::from(s)));
    let wait = move |s: Option<u32>| wait_cell(w, s, "jn-transit-no-wait-said");
    let total_row = move |t: transit::Totals| {
        view! {
            <tr>
                <th scope="row">{move || name_of(t.arm)}</th>
                <td>{t.buses}</td>
                <td>{t.on_arrival}</td>
                <td>{t.early_green}</td>
                <td>{t.extended}</td>
                <td>{t.delayed}</td>
                <td>{move || wait(t.longest_wait_s)}</td>
                <td>{move || seconds(t.moved_s)}</td>
            </tr>
        }
    };
    let totals_table = move || {
        has_totals.get().then(|| {
            let heads = &[
                "jn-transit-col-street",
                "jn-transit-col-buses",
                "jn-transit-col-on-arrival",
                "jn-transit-col-early-green",
                "jn-transit-col-extended",
                "jn-transit-col-delayed",
                "jn-calls-col-longest",
                "jn-transit-col-moved",
            ];
            let body = view! { <For each=totals key=|t| *t children=total_row/> };
            hour_table(w, Table { section: "transit", part: "totals", named: true, caption: "jn-transit-totals-caption", heads }, body)
        })
    };
    let findings = move || {
        let found = transit.with(|t| t.findings.clone());
        (!found.is_empty()).then(|| findings_list(w, "transit", found))
    };
    // Every bus, keyed by the bus itself: a row is made again only when what happened to it changes.
    let n_rows = Memo::new(move |_| transit.with(|t| t.rows.len()));
    let rows = move || transit.with(|t| t.rows.clone());
    let bus_row = move |r: BusRowView| {
        let wait = r.bus.wait_s;
        view! {
            <tr>
                <th scope="row">{move || name_of(r.bus.arm)}</th>
                <td>{move || w.say(&r.at)}</td>
                <td>{move || w.say(&r.outcome)}</td>
                <td>{move || seconds(wait)}</td>
            </tr>
        }
    };
    let every_bus = move || {
        (n_rows.get() > 0).then(|| {
            view! {
                <Fold label=Signal::derive(move || tr(w, "jn-transit-rows", Args::new().num("n", n_rows.get() as i64))) attr:id="transit-rows">
                    {hour_table(
                        w,
                        Table {
                            section: "transit",
                            part: "rows",
                            named: false,
                            caption: "jn-transit-rows-caption",
                            heads: &["jn-transit-col-bus", "jn-transit-col-arrived", "jn-calls-col-outcome", "jn-transit-col-wait"],
                        },
                        view! { <For each=rows key=|r| r.bus children=bus_row/> },
                    )}
                </Fold>
            }
        })
    };
    let none_on = Memo::new(move |_| transit.with(|t| !t.streets.iter().any(|s| s.priority.is_some())));
    // As actuation and bicycle detection: no section with no street to list (none has transit or priority).
    move || {
        drawn.get().then(|| {
            view! {
                <section class="insp-sec" id="signal-transit" aria-labelledby="i-h-transit-priority">
                    <p class="insp-range">{words(w, "jn-transit-intro")}</p>
                    <p class="insp-range" id="transit-bounds">{bounds}</p>
                    // The priorities and the rate fields edit: offered disabled on a junction shown read-only.
                    {locked(w.read_only(), view! { <ul class="transit-streets"><For each=move || uids.get() key=|u| *u children=item/></ul> })}
                    {move || none_on.get().then(|| view! { <p class="insp-range" id="transit-none">{words(w, "jn-transit-none")}</p> })}
                    {totals_table}
                    {findings}
                    {every_bus}
                </section>
            }
        })
    }
}

/// Emergency vehicle pre-emption (CLM-15), in the plan's level after transit priority: each street with a phase of its
/// own has pre-emption off or on; while on, its trigger, its highest priority, the clearance it respects and its safe
/// entry, its emergency calls an hour and what its calls did over the hour; then the placeholder figures, the streets'
/// calls added up, the findings and every call. A street left on without a phase says so as a finding. It decides
/// nothing: the settings, entries, totals and findings all come from the view.
fn preemption_section(w: Watch, drawn: Memo<bool>) -> impl IntoView {
    // Everything below reads the pre-emption through this memo, so an edit that leaves it as it was redraws none of it.
    let preempt = Memo::new(move |_| w.view().signal.as_ref().map(|s| s.preemption.clone()).unwrap_or_default());
    let uids = Memo::new(move |_| preempt.with(|p| p.streets.iter().map(|s| s.uid).collect::<Vec<u32>>()));
    let street = move |uid: u32| preempt.with(|p| p.streets.iter().find(|s| s.uid == uid).cloned());
    // A street is named by its uid, never copied in: an undo that renames a street keeps every name right.
    let name_of = move |uid: u32| street(uid).map(|s| w.say(&s.label)).unwrap_or_default();
    let bounds = move || {
        let args = Args::new().num("rate", i64::from(preemption::DEFAULT_CALLS_PER_HOUR)).num("dwell", i64::from(preemption::DWELL_S));
        tr(w, "jn-preempt-bounds", args)
    };
    let item = move |uid: u32| {
        // Made again only when the street's pre-emption goes on or off, so a radio or the field keeps the focus.
        let on = Memo::new(move |_| street(uid).is_some_and(|s| s.rate.is_some()));
        let (status_id, rate_id, range_id) = (format!("preempt-status-{uid}"), format!("preempt-rate-{uid}"), format!("preempt-range-{uid}"));
        let status = move || match street(uid) {
            Some(s) if !s.has_phase => w.tr("jn-preempt-no-phase"),
            Some(s) if s.rate.is_none() => w.tr("jn-preempt-off"),
            Some(s) => tr(w, "jn-preempt-trigger", Args::new().num("entry", i64::from(s.entry_s)).num("dwell", i64::from(preemption::DWELL_S))),
            None => String::new(),
        };
        let effect = move || {
            let s = street(uid).filter(|s| s.rate.is_some())?;
            let t = s.totals?;
            let text = move || match t.longest_to_green_s {
                Some(longest) => {
                    let args = Args::new().num("calls", i64::from(t.calls)).num("longest", i64::from(longest));
                    tr(w, "jn-preempt-effect", args.str("preempted", w.say(&s.preempted)).str("delayed", w.say(&s.delayed)))
                }
                None => w.tr("jn-preempt-effect-no-call"),
            };
            Some(view! { <p class="insp-range" id=format!("preempt-effect-{uid}")>{text}</p> })
        };
        let rate = move || {
            let field = RateField {
                id: rate_id.clone(),
                hint: range_id.clone(),
                label: "jn-preempt-rate",
                range: "jn-preempt-rate-range",
                max: preemption::MAX_CALLS_PER_HOUR,
            };
            on.get().then(|| {
                rate_field(
                    w,
                    field,
                    move || street(uid).and_then(|s| s.rate),
                    move |rate| {
                        w.set_emergency_calls(uid, rate);
                    },
                )
            })
        };
        let (group, head) = (format!("preempt-mode-{uid}"), format!("preempt-mode-h-{uid}"));
        let draw = {
            let group = group.clone();
            move |choice| mode_option(w, &group, if choice { ("on", "jn-preempt-mode-on") } else { ("off", "jn-preempt-mode-off") })
        };
        let (named_by, described_by) = (head.clone(), status_id.clone());
        view! {
            <li>
                <div class="preempt-street" role="group" aria-label=move || tr(w, "jn-preempt-group", Args::new().str("street", name_of(uid)))>
                    <span class="preempt-name">{move || tr(w, "jn-preempt-group", Args::new().str("street", name_of(uid)))}</span>
                    <span class="preempt-mode-h" id=head>{words(w, "jn-preempt-mode")}</span>
                    <RadioGroup
                        options=Signal::derive(|| vec![false, true])
                        chosen=Signal::derive(move || Some(on.get()))
                        draw=draw
                        choose=Callback::new(move |choice| {
                            w.set_preemption(uid, choice);
                        })
                        naming=RadioNaming::default().id(group).labelled_by(named_by).described_by(described_by)
                        class="opts preempt-mode"
                    />
                    <p class="insp-range" id=status_id>{status}</p>
                    {rate}
                    {effect}
                </div>
            </li>
        }
    };
    // One row a street, keyed by its totals: a row is made again only when its numbers change.
    let totals = move || preempt.with(|p| p.streets.iter().filter_map(|s| s.totals.map(|t| (t, s.preempted.clone(), s.delayed.clone()))).collect::<Vec<_>>());
    let has_totals = Memo::new(move |_| preempt.with(|p| p.streets.iter().any(|s| s.totals.is_some())));
    let seconds = move |s: u32| tr(w, "jn-calls-seconds", Args::new().num("seconds", i64::from(s)));
    let total_row = move |(t, preempted, delayed): (preemption::Totals, cityloom_util_text_model::said::Said, cityloom_util_text_model::said::Said)| {
        let longest = move || wait_cell(w, t.longest_to_green_s, "jn-preempt-no-call-said");
        view! {
            <tr>
                <th scope="row">{move || name_of(t.arm)}</th>
                <td>{t.calls}</td>
                <td>{longest}</td>
                <td>{move || w.say(&preempted)}</td>
                <td>{move || w.say(&delayed)}</td>
            </tr>
        }
    };
    let totals_table = move || {
        has_totals.get().then(|| {
            let heads = &["jn-preempt-col-street", "jn-preempt-col-calls", "jn-preempt-col-longest", "jn-preempt-col-preempted", "jn-preempt-col-delayed"];
            let body = view! { <For each=totals key=|r| r.0 children=total_row/> };
            hour_table(w, Table { section: "preempt", part: "totals", named: true, caption: "jn-preempt-totals-caption", heads }, body)
        })
    };
    let findings = move || {
        let found = preempt.with(|p| p.findings.clone());
        (!found.is_empty()).then(|| findings_list(w, "preempt", found))
    };
    // Every call, keyed by the call itself: a row is made again only when what happened to it changes.
    let n_rows = Memo::new(move |_| preempt.with(|p| p.rows.len()));
    let rows = move || preempt.with(|p| p.rows.clone());
    let call_row = move |r: EmergencyRowView| {
        let to_green = move || match r.call.outcome {
            EmergencyOutcome::Served => seconds(r.call.to_green_s),
            EmergencyOutcome::NotServed => w.tr("jn-preempt-not-served"),
        };
        view! {
            <tr>
                <th scope="row">{move || name_of(r.call.arm)}</th>
                <td>{move || w.say(&r.at)}</td>
                <td>{to_green}</td>
                <td>{move || w.say(&r.preempted)}</td>
                <td>{move || w.say(&r.delayed)}</td>
            </tr>
        }
    };
    let every_call = move || {
        (n_rows.get() > 0).then(|| {
            view! {
                <Fold label=Signal::derive(move || tr(w, "jn-preempt-rows", Args::new().num("n", n_rows.get() as i64))) attr:id="preempt-rows">
                    {hour_table(
                        w,
                        Table {
                            section: "preempt",
                            part: "rows",
                            named: false,
                            caption: "jn-preempt-rows-caption",
                            heads: &[
                                "jn-preempt-col-call",
                                "jn-preempt-col-arrived",
                                "jn-preempt-col-to-green",
                                "jn-preempt-col-preempted",
                                "jn-preempt-col-delayed",
                            ],
                        },
                        view! { <For each=rows key=|r| r.call children=call_row/> },
                    )}
                </Fold>
            }
        })
    };
    let none_on = Memo::new(move |_| preempt.with(|p| !p.streets.iter().any(|s| s.rate.is_some())));
    // As actuation, bicycle detection and transit priority: no section with no street to list (none has a phase of its
    // own or pre-emption).
    move || {
        drawn.get().then(|| {
            view! {
                <section class="insp-sec" id="signal-preemption" aria-labelledby="i-h-preemption">
                    <p class="insp-range">{words(w, "jn-preempt-intro")}</p>
                    <p class="insp-range" id="preempt-bounds">{bounds}</p>
                    // The settings and the rate fields edit: offered disabled on a junction shown read-only.
                    {locked(w.read_only(), view! { <ul class="preempt-streets"><For each=move || uids.get() key=|u| *u children=item/></ul> })}
                    {move || none_on.get().then(|| view! { <p class="insp-range" id="preempt-none">{words(w, "jn-preempt-none")}</p> })}
                    {totals_table}
                    {findings}
                    {every_call}
                </section>
            }
        })
    }
}

/// One setting of actuated street `uid` as a number field with steppers (the street page's and the timing's): its name as the label, the value the model holds, a step down and up (and the arrow keys) by
/// `Field::step`, and its placeholder bound under it, which the field is described by. A typed value is rounded to a
/// whole one; one the model refuses (out of its bound, a minimum above the maximum) is said and the field shows the
/// value kept.
fn act_field(w: Watch, uid: u32, field: Field, settings: impl Fn() -> Option<Actuation> + Copy + Send + Sync + 'static) -> AnyView {
    let (id, range_id) = (format!("act-{}-{uid}", field.id()), format!("act-{}-range-{uid}", field.id()));
    let value = move || settings().map(|a| field.get(&a).to_string()).unwrap_or_default();
    let step = Callback::new(move |dir: i32| {
        if let Some(a) = settings() {
            w.set_actuation(uid, field, (field.get(&a) as i32).saturating_add(dir * field.step() as i32));
        }
    });
    let set = move |v: f64| {
        if v.is_finite() && v.abs() < f64::from(i32::MAX) {
            w.set_actuation(uid, field, v.round() as i32);
        }
    };
    let (lo, hi) = field.range();
    let (range_key, unit_key) = match field {
        Field::Vehicles => ("jn-act-range-vehicles", "jn-act-unit-vehicles"),
        _ => ("jn-act-range-seconds", "jn-act-unit-seconds"),
    };
    let stepper = move |key: &'static str| Signal::derive(move || tr(w, key, Args::new().str("field", w.tr(field.key())).num("step", i64::from(field.step()))));
    let (label_for, described_by) = (id.clone(), range_id.clone());
    view! {
        <div class="act-field">
            <label for=label_for>{words(w, field.key())}</label>
            <Stepper less=StepButton::from(stepper("jn-act-less")).id(format!("{id}-less")) more=StepButton::from(stepper("jn-act-more")).id(format!("{id}-more")) on_step=step>
                <NumberField
                    names=FieldNames::default().id(id).described_by(Signal::derive(move || Some(described_by.clone())))
                    value=Signal::derive(value)
                    unit=Signal::derive(words(w, unit_key))
                    commit=Callback::new(move |typed: String| commit_typed(&typed, &set))
                    on_step=step
                    inputmode="numeric"
                />
            </Stepper>
            <span class="insp-range" id=range_id>{move || tr(w, range_key, Args::new().num("min", i64::from(lo)).num("max", i64::from(hi)))}</span>
        </div>
    }
    .into_any()
}

/// One signal option of the plan level, folded (CLM-49): its line says what it has set and its warnings
/// (`signal_folds`); the section inside, made by `section`, is as it was. Drawn only where the option has something to
/// list (`signal_folds::shown`): the one rule, watched as one memo, `on`, which `section` is given too, so the section is
/// drawn exactly while its fold is, and an edit that leaves the answer alone draws neither again.
fn signal_fold<V: IntoView + 'static>(w: Watch, f: SignalFold, section: impl Fn(Memo<bool>) -> V + 'static) -> impl IntoView {
    let on = Memo::new(move |_| shown(f, &w.view()));
    // made again each time the fold comes back (a bike lane removed, then added)
    let section = StoredValue::new_local(section);
    move || {
        on.get().then(|| {
            let body = section.with_value(|make| make(on));
            fold(
                w,
                f.id(),
                f.heading_id(),
                f.heading(),
                move || set_line(f, &w.view(), &w.i18n()),
                move || warnings_line(warnings(f, &w.view()), &w.i18n()),
                body,
            )
        })
    }
}

/// A part of a level that is rarely set, folded: its name, a level-3 heading `heading_id` inside the summary so heading
/// navigation reaches it open or closed (CLM-50), and, beside it, what is set and its warnings (`warn`, empty
/// when it has none), so a measure in place or a problem is never out of sight.
fn fold(
    w: Watch,
    id: &'static str,
    heading_id: &'static str,
    heading: &'static str,
    set: impl Fn() -> String + Send + Sync + 'static,
    warn: impl Fn() -> String + Send + Sync + 'static,
    body: impl IntoView + 'static,
) -> impl IntoView {
    let warn = Memo::new(move |_| warn());
    view! {
        // The shared fold (`Fold`) in its markup, not the component: its name is a heading, and a warning follows what is set.
        <details class="fold jn-fold" id=id>
            <summary class="fold__summary">
                <svg class="fold__arrow" viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false">
                    <path d="M4.5 2.5 8 6l-3.5 3.5"></path>
                </svg>
                <h3 class="fold__label" id=heading_id>{words(w, heading)}</h3>
                <span class="fold__aside">{set}</span>
                {move || { let text = warn.get(); (!text.is_empty()).then(|| view! { <span class="jn-fold-warn">{text}</span> }) }}
            </summary>
            <div class="fold__body">{body}</div>
        </details>
    }
}

/// What a street has of the transit measures, as the fold says it: the bus lane, then the Atlas codes, or "None set".
fn transit_set(w: Watch, uid: u32) -> String {
    use cityloom_util_text_model::said::{Arg, Said};
    let Some(items) = w.arm(uid, |a| {
        let t = &a.transit;
        let mut items: Vec<Said> = Vec::new();
        if t.bus_lane {
            items.push(Said::new("jn-fold-bus-lane"));
        }
        for code in [APPROACHES[t.approach].code, STOPS[t.stop].code, RULES[t.rule].code] {
            if !code.is_empty() {
                items.push(Said::new("city-name").with("name", Arg::Text(code.to_string())));
            }
        }
        if t.filter {
            items.push(Said::new("city-name").with("name", Arg::Text(FILTER_CODE.to_string())));
        }
        items
    }) else {
        return String::new();
    };
    match items.into_iter().reduce(|head, tail| Said::new("jn-list-comma").with("head", Arg::Said(Box::new(head))).with("tail", Arg::Said(Box::new(tail)))) {
        Some(list) => w.say(&list),
        None => w.tr("jn-fold-none"),
    }
}

/// Where a street points and how far it is shifted, as the fold says it: "90°, not shifted".
fn position_set(w: Watch, uid: u32) -> String {
    w.arm(uid, |a| {
        let shift =
            if a.offset_mm == 0 { w.tr("jn-fold-not-shifted") } else { tr(w, "jn-fold-shifted", Args::new().str("length", length(w, a.offset_mm.abs()))) };
        tr(w, "jn-fold-position-set", Args::new().num("degrees", a.bearing as i64).str("shift", shift))
    })
    .unwrap_or_default()
}

fn arm_panel(w: Watch, uid: u32, crossing_only: bool) -> AnyView {
    let name = move || w.arm(uid, |a| w.say(&a.street)).unwrap_or_default();
    let sub = move || {
        w.arm(uid, |a| {
            let args = Args::new().str("compass", w.tr(compass_key(a.bearing))).num("degrees", a.bearing as i64).str("width", length(w, a.road_mm));
            tr(w, "jn-insp-arm-sub", args)
        })
        .unwrap_or_default()
    };
    if crossing_only {
        return view! { {head(name, sub)} {crossing_actions(w, uid)} {crossing_section(w, uid)} }.into_any();
    }
    let enters = Memo::new(move |_| w.arm(uid, |a| a.enters).unwrap_or(false));
    let walk = Memo::new(move |_| w.arm(uid, |a| a.pedestrian).unwrap_or(false));
    let lanes = Memo::new(move |_| w.arm(uid, |a| a.lanes.len()).unwrap_or(0));
    let linked = w.view_now().linked;
    let direction = Num {
        id: "i-h-bearing",
        label: "jn-insp-direction",
        minus: Signal::derive(move || tr(w, "jn-insp-anticlockwise", Args::new().num("degrees", BEARING_STEP as i64))),
        plus: Signal::derive(move || tr(w, "jn-insp-clockwise", Args::new().num("degrees", BEARING_STEP as i64))),
        value: Signal::derive(move || w.arm(uid, |a| a.bearing.to_string()).unwrap_or_default()),
        tag: Signal::derive(|| "°".to_string()),
        hint: Signal::derive(move || tr(w, "jn-insp-direction-hint", Args::new().num("degrees", MIN_SEPARATION as i64))),
    };
    let offset = Num {
        id: "i-h-offset",
        label: "jn-insp-shift",
        minus: stepper(w, "jn-insp-shift-left", OFFSET_STEP_MM),
        plus: stepper(w, "jn-insp-shift-right", OFFSET_STEP_MM),
        value: length_signal(w, 2, move |v| v.arms.iter().find(|a| a.uid == uid).map_or(0, |a| a.offset_mm)),
        tag: unit_tag(w),
        hint: derived(w, move |v, _| with_length(w, "jn-insp-shift-hint", "length", v.arms.iter().find(|a| a.uid == uid).map_or(0, |a| a.max_offset_mm))),
    };
    let street = {
        let edge = w.view_now().arms.iter().find(|a| a.uid == uid).map_or(0, |a| a.edge);
        section(
            w,
            "i-h-street",
            "jn-insp-street",
            view! {
                <a class="btn btn--outline" href=w.link(&format!("street.html?street={edge}"))>{words(w, "jn-insp-cross-section")}</a>
                <p class="insp-range">{words(w, "jn-insp-street-note")}</p>
            },
        )
        .into_any()
    };
    let remove = (!linked).then(|| {
        let can = move || w.view().can_remove;
        view! {
            {actions(
                w,
                true,
                view! {
                    <button type="button" class="btn btn--outline danger" disabled=move || !can() on:click=move |_| { w.edit(|j| j.remove_arm(uid)); }>
                        {btn_icon(false)}{words(w, "jn-insp-remove-street")}
                    </button>
                },
            )}
            {move || (!can()).then(|| view! { <p class="insp-range">{move || tr(w, "jn-insp-min-arms", Args::new().num("n", MIN_ARMS as i64))}</p> })}
        }
    });
    view! {
        {head(name, sub)}
        {remove}
        {wide_section(w, "i-h-lanes", "jn-insp-lanes-in", view! {
            {move || if walk.get() {
                view! { <p class="insp-range">{words(w, "jn-insp-lanes-pedestrian")}</p> }.into_any()
            } else if enters.get() {
                view! { <ul class="lanes"><For each=move || 0..lanes.get() key=|i| *i children=move |i| lane_row(w, uid, i)/></ul> }.into_any()
            } else {
                view! { <p class="insp-range">{words(w, "jn-insp-one-way-out")}</p> }.into_any()
            }}
        })}
        {crossing_entry(w, uid)}
        {move || (!walk.get()).then(|| view! { {signal_section(w, uid)} })}
        {bike_box_section(w, uid)}
        {bus_routes(w, Some(uid))}
        {move || (!walk.get()).then(|| fold(w, "jn-fold-transit", "i-h-transit", "jn-insp-transit", move || transit_set(w, uid), String::new, transit_section(w, uid)))}
        {fold(
            w,
            "jn-fold-position",
            "i-h-position",
            "jn-fold-position",
            move || position_set(w, uid),
            String::new,
            view! {
                {num_field(
                    w,
                    direction,
                    move |dir| { w.edit(|j| j.step_bearing(uid, dir)); },
                    move |v| set_bearing_degrees(w, uid, v),
                )}
                {num_field(
                    w,
                    offset,
                    move |dir| { w.edit(|j| j.step_offset(uid, dir)); },
                    move |v| { w.edit(|j| j.set_offset(uid, w.units_now().mm(v))); },
                )}
            },
        )}
        {street}
    }
    .into_any()
}

// ---- the panel -----------------------------------------------------------------------

#[component]
pub fn Inspector(vm: Rc<JunctionVm>) -> impl IntoView {
    let w = Watch::new(vm);
    // The panel is drawn again only when what is selected changes; edits change
    // what is in it, not what it is made of.
    let selected = Memo::new(move |_| {
        let s = &w.view().selected;
        (s.kind, s.uid, s.lane)
    });
    let plan = Memo::new(move |_| w.plan_shown());
    move || {
        if plan.get() {
            return view! { {path(w, Some("plan"), 0, 0)} {signal_overview(w)} }.into_any();
        }
        let (kind, uid, lane) = selected.get();
        view! { {path(w, kind, uid, lane)} <div class="insp-columns">{panel_of(w, kind, uid, lane)}</div> }.into_any()
    }
}

fn panel_of(w: Watch, kind: Option<&'static str>, uid: u32, lane: usize) -> AnyView {
    match (kind, uid, lane) {
        (Some("bus"), ..) => bus_panel(w),
        (Some("cycle"), ..) => cycle_panel(w),
        (Some("lane"), uid, lane) => lane_panel(w, uid, lane),
        (Some("corner"), uid, _) => corner_panel(w, uid),
        (Some("crossing"), uid, _) => arm_panel(w, uid, true),
        (Some("arm"), uid, _) => arm_panel(w, uid, false),
        _ => junction_panel(w),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::model::RIGHT;
    use cityloom_util_text_model::i18n::Locale;

    fn crossing(j: &Junction, bearing: i32) -> CrossingView {
        j.view().arms.into_iter().find(|a| a.bearing == bearing).unwrap().crossing.unwrap()
    }

    #[test]
    fn the_focus_follows_a_phase_to_the_button_that_is_not_disabled() {
        // Earlier from place 1 reaches the first place, where Earlier is disabled.
        assert_eq!(phase_focus_id(0, 3, -1), "sig-later-0");
        assert_eq!(phase_focus_id(1, 3, -1), "sig-earlier-1");
        // Later into the last place leaves Later disabled.
        assert_eq!(phase_focus_id(2, 3, 1), "sig-earlier-2");
        assert_eq!(phase_focus_id(1, 3, 1), "sig-later-1");
        // Remove: the same place, or the last one when the last was removed.
        assert_eq!(phase_focus_id(1, 2, 0), "sig-remove-1");
        assert_eq!(phase_focus_id(2, 2, 0), "sig-remove-1");
        assert_eq!(phase_focus_id(0, 1, 0), "sig-remove-0");
    }

    #[test]
    fn a_number_field_with_an_empty_hint_is_not_described_by_one() {
        let vm = crate::junction::vm::JunctionVm::new(
            cityloom_util_browser::platform::browser_ports(),
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            Junction::new(0),
            None,
        );
        let w = Watch::new(vm);
        let field = |hint: &'static str| Num {
            id: "f",
            label: "jn-insp-ring-hint",
            minus: Signal::derive(String::new),
            plus: Signal::derive(String::new),
            value: Signal::derive(|| "1".to_string()),
            tag: Signal::derive(String::new),
            hint: Signal::derive(move || hint.to_string()),
        };
        let html = |hint| cityloom_util_view::testing::html(move || num_view(w, field(hint), Rc::new(|_| {}), Box::new(|_| {})));
        assert!(!html("").contains("aria-describedby"));
        assert!(html("1 m to 2 m").contains("aria-describedby=\"f-hint\""));
    }

    #[test]
    fn a_lane_is_placed_among_its_street_s_lanes() {
        assert_eq!(lane_note(1, 0), Some("jn-insp-lane-only"));
        assert_eq!(lane_note(2, 0), Some("jn-insp-lane-middle"));
        assert_eq!(lane_note(2, 1), Some("jn-insp-lane-curb"));
        assert_eq!(lane_note(3, 1), None);
    }

    #[test]
    fn a_crossing_in_stages_is_described_by_its_stages() {
        let (en, fr) = (cityloom_util_text_model::word_testing::i18n_for(Locale::En), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa));
        let j = Junction::new(0);
        assert_eq!(crossing_range(&crossing(&j, 0), &en, Units::Metres), "2 stages of 9.0 m");
        assert_eq!(crossing_range(&crossing(&j, 0), &en, Units::Feet), "2 stages of 29.5 ft");
        assert_eq!(crossing_range(&crossing(&j, 0), &fr, Units::Metres), "2 traversées de 9,0\u{a0}m");
    }

    #[test]
    fn a_crossing_in_one_go_is_described_by_its_length() {
        let (en, fr) = (cityloom_util_text_model::word_testing::i18n_for(Locale::En), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa));
        let j = Junction::new(0);
        assert_eq!(crossing_range(&crossing(&j, 90), &en, Units::Metres), "11.4 m to cross");
        assert_eq!(crossing_range(&crossing(&j, 90), &fr, Units::Metres), "11,4\u{a0}m à traverser");
    }

    #[test]
    fn a_crossing_that_is_too_far_says_so() {
        let mut c = crossing(&Junction::new(0), 90);
        c.too_far = true;
        assert_eq!(crossing_range(&c, &cityloom_util_text_model::word_testing::i18n_for(Locale::En), Units::Metres), "11.4 m to cross. Too far in one go.");
    }

    #[test]
    fn a_range_is_written_in_the_units_shown() {
        let (en, fr) = (cityloom_util_text_model::word_testing::i18n_for(Locale::En), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa));
        assert_eq!(range_text(&en, Units::Metres, 1_000, 15_000), "1.0 m to 15.0 m");
        assert_eq!(range_text(&en, Units::Feet, 3_048, 6_096), "10.0 ft to 20.0 ft");
        assert_eq!(range_text(&fr, Units::Metres, 1_000, 15_000), "De 1,0\u{a0}m à 15,0\u{a0}m");
    }

    #[test]
    fn each_class_of_turn_has_its_own_words() {
        let en = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
        let words = |key: &str| en.tr_now(key, &Args::new().num("n", 1).str("street", "X"));
        assert_eq!([LEFT, THROUGH, RIGHT].map(|c| words(dest_key(c))), ["Lane 1 to X, left", "Lane 1 to X, straight on", "Lane 1 to X, right"]);
        assert_eq!([LEFT, THROUGH, RIGHT].map(|c| words(goes_key(c))), ["Left to X", "Straight on to X", "Right to X"]);
    }
}
