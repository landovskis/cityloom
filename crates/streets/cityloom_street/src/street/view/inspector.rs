//! The panel beside the street's section: the selected piece, and the controls
//! to change it. A control that stays on the panel keeps its element, and so
//! its focus, across edits.

use std::rc::Rc;

use cityloom_ui::{FieldNames, NumberField, RadioGroup, RadioNaming, RadioOption, Section, Stepper};
use design_system_cityloom::{Choice, ChoiceSwitch};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::HtmlSelectElement;

use crate::street::model::{SegView, View};
use crate::street::view::page::to_min;
use crate::street::vm::StreetVm;
use crate::street::vm::watch::SheetWatch;
use cityloom_util_text_model::catalogue::{CURBS, DIRECTIONS, DirectionRule, KINDS, MATERIALS, curb_key, direction_key, kind_key, material_key};
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::hhmm;
use cityloom_util_text_model::units::{Units, parse_number};

/// The kinds a piece may take at other times, with the one it is: the choices
/// in a list, in catalogue order.
pub fn variant_kinds(alt_kinds: &[usize], current: usize) -> Vec<usize> {
    let mut kinds: Vec<usize> = alt_kinds.iter().copied().chain(std::iter::once(current)).collect();
    kinds.sort_unstable();
    kinds.dedup();
    kinds
}

/// What a piece's width is allowed to be, as the field holds it.
pub fn width_range(s: &SegView, i18n: &I18n, units: Units) -> String {
    let locale = i18n.locale();
    let args = Args::new().str("min", units.fixed_in(s.min_mm, 2, locale)).str("max", units.fixed_in(s.max_mm, 2, locale)).str("unit", units.word());
    i18n.tr("inspector-allowed", &args)
}

/// Which standard the range of widths comes from, when a standards profile in force sets it for this kind of piece.
pub fn width_standard(s: &SegView, i18n: &I18n, units: Units) -> Option<String> {
    crate::standards::model::note_width(s.kind).map(|said| cityloom_util_text_model::said::say(i18n, units, &said))
}

/// Where the piece is, and how wide, under its name.
pub fn piece_sub(v: &View, s: &SegView, i18n: &I18n, units: Units) -> String {
    let i = v.segments.iter().position(|x| x.uid == s.uid).unwrap_or(0);
    let args = Args::new()
        .str("width", units.length_fine_in(s.width_mm, i18n.locale()))
        .num("at", i as i64 + 1)
        .num("total", v.segments.len() as i64)
        .str("time", hhmm(v.time_min));
    i18n.tr(if s.variants.is_empty() { "inspector-sub" } else { "inspector-sub-timed" }, &args)
}

/// Where a piece's width sits in its allowed range, from 0 (its least) to 100 (its most), for the meter under the field.
pub fn meter_pct(s: &SegView) -> f64 {
    if s.max_mm <= s.min_mm {
        return 100.0;
    }
    ((s.width_mm - s.min_mm) as f64 * 100.0 / (s.max_mm - s.min_mm) as f64).clamp(0.0, 100.0)
}

/// What the width steppers say they do.
pub fn step_label(more: bool, i18n: &I18n, units: Units) -> String {
    let args = Args::new().str("step", units.fine_in(units.step_mm(), i18n.locale())).str("unit", units.word());
    i18n.tr(if more { "inspector-step-wider" } else { "inspector-step-narrower" }, &args)
}

/// A word of the panel, asked again when the language is switched.
fn say(w: SheetWatch, key: impl Into<String>) -> impl Fn() -> String + Send + Sync + 'static {
    let key = key.into();
    move || w.i18n().tr(&key, &Args::new())
}

/// As `say`, for a control of `cityloom_ui`.
fn word(w: SheetWatch, key: impl Into<String>) -> Signal<String> {
    Signal::derive(say(w, key))
}

/// How a direction is picked in the field's `<select>`: the index into the
/// directions, or None for two-way.
pub fn direction_choice(value: &str) -> Option<usize> {
    DIRECTIONS.iter().position(|d| d.id == value)
}

// ---- small pieces -------------------------------------------------------------------------

fn icon(path: &'static str) -> impl IntoView {
    view! { <svg viewBox="0 0 14 14" aria-hidden="true"><path d=path/></svg> }
}

fn swatch(id: &'static str) -> impl IntoView {
    view! {
        <svg class="swatch" viewBox="0 0 44 22" aria-hidden="true" focusable="false">
            <rect class=format!("k-{id}") width="44" height="22" stroke="none"/>
            <rect width="44" height="22" fill=format!("url(#h-{id})") stroke="none"/>
            {(id == "parking").then(|| view! { <text class="slab-p" x="22" y="16" text-anchor="middle" font-size="14">"P"</text> })}
        </svg>
    }
}

fn surface_swatch(id: &'static str) -> AnyView {
    view! {
        <svg class="swatch" viewBox="0 0 44 22" aria-hidden="true" focusable="false">
            <rect width="44" height="22" fill="var(--sheet)" stroke="none"/>
            <rect width="44" height="22" fill=format!("url(#m-{id})") stroke="none"/>
        </svg>
    }
    .into_any()
}

fn curb_swatch(id: Option<&'static str>) -> AnyView {
    match id {
        None => {
            view! { <svg class="swatch none" viewBox="0 0 44 22" aria-hidden="true" focusable="false"><line x1="4" x2="40" y1="11" y2="11"/></svg> }.into_any()
        }
        Some(id) => view! {
            <svg class="swatch" viewBox="0 0 44 22" aria-hidden="true" focusable="false">
                <rect width="44" height="22" fill="var(--sheet)" stroke="none"/>
                <rect width="44" height="22" fill=format!("url(#c-{id})") stroke="none"/>
            </svg>
        }
        .into_any(),
    }
}

fn direction_swatch(id: Option<&'static str>) -> AnyView {
    match id {
        None => view! { <svg class="swatch none" viewBox="0 0 44 22" aria-hidden="true" focusable="false"><path class="dir-x" d="M8,11 H36 M12,7 L8,11 L12,15 M32,7 L36,11 L32,15"/></svg> }.into_any(),
        Some(id) => view! { <svg class="swatch none" viewBox="0 0 44 22" aria-hidden="true" focusable="false" inner_html=crate::street::model::pieces::dir_glyph(id, 22.0, 11.0, 18.0)></svg> }.into_any(),
    }
}

/// An option of a group: its picture and its name.
fn option(w: SheetWatch, glyph: AnyView, name: impl Into<String>) -> RadioOption {
    RadioOption { glyph: Some(glyph), ..RadioOption::new(word(w, name)) }
}

fn section(id: &'static str, heading: Signal<String>, note: impl IntoView + 'static, body: impl IntoView + 'static) -> impl IntoView {
    view! { <Section id=id heading=heading>{note}{body}</Section> }
}

// ---- the panel ------------------------------------------------------------------------------

/// The kind a piece is at the time shown, which decides what can be set on it.
fn kind_of(w: SheetWatch, uid: u32) -> usize {
    w.segment(uid, |s| s.kind).unwrap_or(0)
}

/// Sets a piece's width from what was typed (a comma or a point for the decimal mark);
/// false when it is not a number.
pub fn commit_width(w: SheetWatch, uid: u32, typed: &str) -> bool {
    let Some(v) = parse_number(typed) else { return false };
    let units = w.units_now();
    w.edit(|ed| ed.set_width_snapped(uid, units.mm(v), units.width_snap_mm()));
    true
}

// The width field's keys: the arrows step it, and Enter and Escape end it and return the focus to the drawing (where
// Enter had brought it from), as the drawing's own keys expect.
#[cfg(test)]
pub use cityloom_ui::keys::{FieldEnd, field_end as width_end, step_key as width_key};

fn width_section(w: SheetWatch, uid: u32) -> impl IntoView {
    let value = move || {
        let locale = w.i18n().locale();
        w.segment(uid, |s| w.units().fixed_in(s.width_mm, 2, locale)).unwrap_or_default()
    };
    let range = move || w.segment(uid, |s| width_range(s, &w.i18n(), w.units())).unwrap_or_default();
    let standard = move || w.segment(uid, |s| width_standard(s, &w.i18n(), w.units())).flatten();
    let nudge = Callback::new(move |dir: i32| {
        w.edit(|e| e.nudge_width(uid, dir * w.units_now().step_mm()));
    });
    view! {
        <Section id="i-h-width" heading=word(w, "inspector-width")>
            <Stepper
                less=Signal::derive(move || step_label(false, &w.i18n(), w.units()))
                more=Signal::derive(move || step_label(true, &w.i18n(), w.units()))
                on_step=nudge
            >
                <NumberField
                    names=FieldNames::default().id("width").labelled_by("i-h-width").described_by(Signal::derive(|| Some("i-width-range i-width-varies".to_string())))
                    value=Signal::derive(value)
                    unit=Signal::derive(move || w.units().word().to_string())
                    commit=Callback::new(move |typed: String| commit_width(w, uid, &typed))
                    on_step=nudge
                    on_end=Callback::new(move |_| {
                        if let Some(wrap) = document().get_element_by_id("wrap").and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
                            let _ = wrap.focus();
                        }
                    })
                />
            </Stepper>
            <span class="insp-meter-track" aria-hidden="true">
                <span class="insp-meter" style=move || format!("width: {:.0}%", w.segment(uid, meter_pct).unwrap_or(0.0))></span>
            </span>
            <p class="insp-range" id="i-width-range">{range}{move || standard().map(|s| view! { " " <span class="check-standard">{s}</span> })}</p>
            {move || w.segment(uid, |s| s.varies).unwrap_or(false).then(|| view! { <p class="insp-range" id="i-width-varies">{say(w, "st-varies")}</p> })}
        </Section>
    }
}

fn surface_section(w: SheetWatch, uid: u32) -> impl IntoView {
    let kind = Memo::new(move |_| kind_of(w, uid));
    move || {
        let k = &KINDS[kind.get()];
        let planting = k.id == "planting";
        let chosen = move || w.segment(uid, |s| MATERIALS.iter().position(|m| m.id == s.material)).flatten();
        view! {
            <Section id="i-h-surface" heading=word(w, if planting { "inspector-planting" } else { "inspector-surface" })>
                <p class="insp-range">{say(w, if planting { "inspector-planting-note" } else { "inspector-surface-note" })}</p>
                <RadioGroup
                    options=Signal::derive(move || k.materials.to_vec())
                    chosen=Signal::derive(chosen)
                    draw=move |m: usize| option(w, surface_swatch(MATERIALS[m].id), material_key(MATERIALS[m].id))
                    choose=Callback::new(move |m| {
                        w.edit(|e| e.set_material(uid, m));
                    })
                    naming=RadioNaming::default().labelled_by("i-h-surface")
                />
            </Section>
        }
    }
}

fn vehicle_section(w: SheetWatch, uid: u32) -> impl IntoView {
    let tram = move || w.segment(uid, |s| s.tram).unwrap_or(false);
    view! {
        <Section id="i-h-veh" heading=word(w, "inspector-vehicle")>
            <ChoiceSwitch
                label=word(w, "inspector-vehicle")
                choices=vec![Choice::new("bus", word(w, "inspector-bus")), Choice::new("tram", word(w, "inspector-tram"))]
                selected=Signal::derive(move || if tram() { "tram" } else { "bus" }.to_string())
                on_select=move |kind: String| {
                    w.edit(|e| e.set_tram(uid, kind == "tram"));
                }
            />
        </Section>
    }
}

/// One row of "other times": the type, its direction, when it is, and a way to remove it.
fn variant_row(w: SheetWatch, uid: u32, vi: usize) -> impl IntoView {
    let get = move |f: &dyn Fn(&crate::street::model::VariantView) -> String| w.segment(uid, |s| s.variants.get(vi).map(f)).flatten().unwrap_or_default();
    let now = move || w.segment(uid, |s| s.active_variant == Some(vi)).unwrap_or(false);
    let kind = move || w.segment(uid, |s| s.variants.get(vi).map(|v| v.kind)).flatten().unwrap_or(0);
    let kinds = move || w.segment(uid, |s| variant_kinds(&s.alt_kinds, s.variants.get(vi).map_or(0, |v| v.kind))).unwrap_or_default();
    let direction_rule = move || KINDS[kind()].direction;
    let times = move |from: bool, text: String| {
        let Some(min) = to_min(&text) else { return };
        let (a, b) = w.segment(uid, |s| s.variants.get(vi).map(|v| (v.from_min, v.to_min))).flatten().unwrap_or((0, 0));
        w.edit(|e| if from { e.set_variant_time(uid, vi, min, b) } else { e.set_variant_time(uid, vi, a, min) });
    };
    view! {
        <li class=move || if now() { "var now" } else { "var" }>
            <select
                aria-label=move || w.i18n().tr("inspector-variant-type", &Args::new().num("n", vi as i64 + 1))
                on:change=move |e| {
                    if let Ok(k) = leptos::prelude::event_target::<HtmlSelectElement>(&e).value().parse::<usize>() {
                        w.edit(|ed| ed.set_variant_kind(uid, vi, k));
                    }
                }
            >
                {move || kinds().into_iter().map(|k| view! { <option value=k.to_string() prop:selected=move || kind() == k>{say(w, kind_key(KINDS[k].id))}</option> }).collect_view()}
            </select>
            {move || {
                (direction_rule() != DirectionRule::None).then(|| {
                    let optional = direction_rule() == DirectionRule::Optional;
                    view! {
                        <select
                            aria-label=move || w.i18n().tr("inspector-variant-direction", &Args::new().num("n", vi as i64 + 1))
                            on:change=move |e| {
                                let value = leptos::prelude::event_target::<HtmlSelectElement>(&e).value();
                                w.edit(|ed| ed.set_variant_direction(uid, vi, direction_choice(&value)));
                            }
                        >
                            {DIRECTIONS
                                .iter()
                                .map(|d| view! { <option value=d.id prop:selected=move || w.segment(uid, |s| s.variants.get(vi).and_then(|v| v.direction) == Some(d.id)).unwrap_or(false)>{say(w, direction_key(d.id))}</option> })
                                .collect_view()}
                            {optional.then(|| view! { <option value="both" prop:selected=move || w.segment(uid, |s| s.variants.get(vi).is_some_and(|v| v.direction.is_none())).unwrap_or(false)>{say(w, "inspector-two-way")}</option> })}
                        </select>
                    }
                })
            }}
            <span class="var-times">
                <input type="time" step="900" aria-label=say(w, "inspector-from") prop:value=move || get(&|v| hhmm(v.from_min)) value=move || get(&|v| hhmm(v.from_min)) on:change=move |e| times(true, event_target_value(&e))/>
                <span aria-hidden="true">{say(w, "inspector-until")}</span>
                <input type="time" step="900" aria-label=say(w, "inspector-to") prop:value=move || get(&|v| hhmm(v.to_min)) value=move || get(&|v| hhmm(v.to_min)) on:change=move |e| times(false, event_target_value(&e))/>
            </span>
            {move || {
                let days = get(&|v| v.days.clone().unwrap_or_default());
                (!days.is_empty()).then(|| view! { <span class="var-days">{days}</span> })
            }}
            <button
                type="button"
                class="btn btn--outline btn--icon danger"
                aria-label=move || {
                    let i18n = w.i18n();
                    let name = i18n.tr(&kind_key(KINDS[kind()].id), &Args::new()).to_lowercase();
                    i18n.tr("inspector-variant-remove", &Args::new().str("kind", name).str("from", get(&|v| hhmm(v.from_min))).str("to", get(&|v| hhmm(v.to_min))))
                }
                on:click=move |_| { w.edit(|e| e.remove_variant(uid, vi)); }
            >
                {icon("M3 3l8 8M11 3l-8 8")}
            </button>
        </li>
    }
}

fn times_section(w: SheetWatch, uid: u32) -> impl IntoView {
    let count = Memo::new(move |_| w.segment(uid, |s| s.variants.len()).unwrap_or(0));
    let base = move || {
        let i18n = w.i18n();
        w.segment(uid, |s| i18n.tr("inspector-times-base", &Args::new().str("kind", i18n.tr(&kind_key(KINDS[s.base_kind].id), &Args::new()))))
            .unwrap_or_default()
    };
    let can_add = move || w.segment(uid, |s| !s.alt_kinds.is_empty()).unwrap_or(false);
    view! {
        <Section id="i-h-times" heading=word(w, "inspector-times")>
            <p class="insp-range">{base}</p>
            <ul class="vars"><For each=move || 0..count.get() key=|i| *i children=move |vi| variant_row(w, uid, vi)/></ul>
            <button type="button" class="btn btn--outline" disabled=move || !can_add() on:click=move |_| { w.edit(|e| e.add_variant(uid)); }>
                <svg viewBox="0 0 14 14" aria-hidden="true"><path d="M3 7h8M7 3v8"/></svg>
                {say(w, "inspector-times-add")}
            </button>
        </Section>
    }
}

fn direction_section(w: SheetWatch, uid: u32, optional: bool) -> impl IntoView {
    // By their place among the directions; two-way is none of them, and last.
    let options = move || (0..DIRECTIONS.len()).map(Some).chain(optional.then_some(None)).collect::<Vec<_>>();
    let chosen = move || w.segment(uid, |s| s.direction.and_then(direction_choice));
    let draw = move |i: Option<usize>| match i.map(|i| DIRECTIONS[i].id) {
        Some(id) => option(w, direction_swatch(Some(id)), direction_key(id)),
        None => option(w, direction_swatch(None), "inspector-two-way"),
    };
    section(
        "i-h-dir",
        word(w, "inspector-direction"),
        view! { <p class="insp-range">{say(w, "inspector-direction-note")}</p> },
        view! {
            <RadioGroup
                options=Signal::derive(options)
                chosen=Signal::derive(chosen)
                draw=draw
                choose=Callback::new(move |i| {
                    w.edit(|e| e.set_direction(uid, i));
                })
                naming=RadioNaming::default().labelled_by("i-h-dir")
            />
        },
    )
}

fn curb_section(w: SheetWatch, uid: u32, curbs: &'static [usize]) -> impl IntoView {
    // By their place in the catalogue; no curb is none of them, and last.
    let options = move || curbs.iter().copied().map(Some).chain([None]).collect::<Vec<_>>();
    let chosen = move || w.segment(uid, |s| s.curb.and_then(|id| CURBS.iter().position(|c| c.id == id)));
    let draw = move |i: Option<usize>| match i.map(|i| CURBS[i].id) {
        Some(id) => option(w, curb_swatch(Some(id)), curb_key(id)),
        None => option(w, curb_swatch(None), "inspector-curb-none"),
    };
    section(
        "i-h-curb",
        word(w, "inspector-curb"),
        view! { <p class="insp-range">{say(w, "inspector-curb-note")}</p> },
        view! {
            <RadioGroup
                options=Signal::derive(options)
                chosen=Signal::derive(chosen)
                draw=draw
                choose=Callback::new(move |i| {
                    w.edit(|e| e.set_curb(uid, i));
                })
                naming=RadioNaming::default().labelled_by("i-h-curb")
            />
        },
    )
}

/// The rarer settings, shown with the rest: other times, direction and curb, for the kinds of piece that have them.
fn rarer_sections(w: SheetWatch, uid: u32) -> impl IntoView {
    let kind = Memo::new(move |_| kind_of(w, uid));
    let has_times = Memo::new(move |_| w.segment(uid, |s| !s.alt_kinds.is_empty() || !s.variants.is_empty()).unwrap_or(false));
    move || {
        let k = &KINDS[kind.get()];
        view! {
            {has_times.get().then(|| times_section(w, uid))}
            {(k.direction != DirectionRule::None).then(|| direction_section(w, uid, k.direction == DirectionRule::Optional))}
            {k.has_curb.then(|| curb_section(w, uid, k.curbs))}
        }
    }
}

/// Under the piece's name: move it one place left or right (as Shift and an arrow do on the drawing), or remove it (as
/// Delete does). A move is not offered past either end.
fn actions(w: SheetWatch, uid: u32) -> impl IntoView {
    let at = move || w.view().segments.iter().position(|s| s.uid == uid);
    let last = move || w.view().segments.len().saturating_sub(1);
    let go = move |d: i32| w.apply(crate::street::vm::keys::Action::Move(d));
    view! {
        <div class="insp-actions">
            <button type="button" class="btn btn--outline" id="piece-move-left" disabled=move || at().is_none_or(|i| i == 0) on:click=move |_| go(-1)>
                {icon("M9 3 5 7l4 4")}<span>{say(w, "inspector-move-left")}</span>
            </button>
            <button type="button" class="btn btn--outline" id="piece-move-right" disabled=move || at().is_none_or(|i| i >= last()) on:click=move |_| go(1)>
                <span>{say(w, "inspector-move-right")}</span>{icon("M5 3l4 4-4 4")}
            </button>
            <button type="button" class="btn btn--outline danger" id="piece-remove" on:click=move |_| w.apply(crate::street::vm::keys::Action::Remove)>
                {say(w, "inspector-remove")}
            </button>
        </div>
    }
}

fn piece_panel(w: SheetWatch, uid: u32) -> AnyView {
    let kind = Memo::new(move |_| kind_of(w, uid));
    let name = move || w.i18n().tr(&kind_key(KINDS[kind.get()].id), &Args::new());
    let sub = move || {
        let (v, units) = w.now();
        v.segments.iter().find(|s| s.uid == uid).map(|s| piece_sub(&v, s, &w.i18n(), units)).unwrap_or_default()
    };
    view! {
        {move || {
            let k = &KINDS[kind.get()];
            view! { <div class="insp-head">{swatch(k.id)}<div><h2 class="insp-name">{name}</h2><p class="insp-sub">{sub}</p></div></div> }
        }}
        {actions(w, uid)}
        {width_section(w, uid)}
        {surface_section(w, uid)}
        {move || (KINDS[kind.get()].id == "bus").then(|| vehicle_section(w, uid))}
        {rarer_sections(w, uid)}
        {crate::street::view::osm_source::osm_source_section(w, uid)}
    }
    .into_any()
}

#[component]
pub fn StreetInspector(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    // The panel is drawn again only when the selection changes; edits change
    // what is in it, not what it is made of.
    let selected = Memo::new(move |_| w.view().selected);
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        // The colour of the piece, for the panel's accents.
        let Some(panel) = document().get_element_by_id("inspector") else { return };
        let style = leptos::wasm_bindgen::JsCast::unchecked_into::<leptos::web_sys::HtmlElement>(panel).style();
        match selected.get().and_then(|u| w.segment(u, |s| KINDS[s.kind].id)) {
            Some(id) => {
                let _ = style.set_property("--kc", &format!("var(--k-{id})"));
            }
            None => {
                let _ = style.remove_property("--kc");
            }
        }
    });
    // The inspector is the details panel's piece level, which shows only while a piece is chosen (`level::shown`).
    move || selected.get().map(|uid| piece_panel(w, uid))
}

#[cfg(test)]
mod pure_tests {
    use super::*;
    use crate::street::model::Editor;
    use cityloom_util_text_model::i18n::Locale;

    fn en() -> Rc<I18n> {
        cityloom_util_text_model::word_testing::i18n_for(Locale::En)
    }

    #[test]
    fn the_kinds_a_list_offers_are_the_alternatives_and_the_current_one_once_each_in_order() {
        assert_eq!(variant_kinds(&[8, 2, 5], 5), vec![2, 5, 8]);
        assert_eq!(variant_kinds(&[], 3), vec![3]);
        assert_eq!(variant_kinds(&[1, 1], 0), vec![0, 1]);
    }

    #[test]
    fn the_allowed_width_is_written_to_a_hundredth_in_the_units_shown() {
        let v = Editor::new(0).view();
        let s = &v.segments[0];
        let i18n = cityloom_util_text_model::word_testing::i18n_for(Locale::En);
        let said = |min: String, max: String, unit: &str| i18n.tr_now("inspector-allowed", &Args::new().str("min", min).str("max", max).str("unit", unit));
        assert_eq!(width_range(s, &i18n, Units::Metres), said(format!("{:.2}", s.min_mm as f64 / 1000.0), format!("{:.2}", s.max_mm as f64 / 1000.0), "m"));
        assert_eq!(width_range(s, &i18n, Units::Metres), format!("Allowed {:.2} to {:.2} m", s.min_mm as f64 / 1000.0, s.max_mm as f64 / 1000.0));
        assert!(width_range(s, &i18n, Units::Feet).ends_with(" ft"));
    }

    #[test]
    fn a_piece_is_placed_among_the_pieces_and_a_timed_one_says_the_time() {
        let mut e = Editor::new(0);
        let v = e.view();
        assert_eq!(piece_sub(&v, &v.segments[2], &en(), Units::Metres), "3.3 m wide \u{b7} 3 of 6 from the left");
        let u = v.segments[1].uid;
        assert!(e.add_variant(u));
        let v = e.view();
        let s = v.segments.iter().find(|s| s.uid == u).unwrap();
        assert!(piece_sub(&v, s, &en(), Units::Metres).ends_with(&format!(" \u{b7} {}", hhmm(v.time_min))));
    }

    #[test]
    fn the_steppers_say_how_far_they_move_in_the_units_shown() {
        assert_eq!(step_label(false, &en(), Units::Metres), "Narrower by 0.1 m");
        assert_eq!(step_label(true, &en(), Units::Feet), "Wider by 1.0 ft");
    }

    #[test]
    fn a_direction_is_picked_by_its_name_and_two_way_by_none() {
        assert_eq!(direction_choice("away"), Some(0));
        assert_eq!(direction_choice("toward"), Some(1));
        assert_eq!(direction_choice("both"), None);
    }
}
