//! The present page's view: it binds to `PresentVm` and decides nothing. The stage is one element for each thing a
//! step can show; what a step has not is left empty. The two canvases are made once and only hidden, since a map lives
//! in each.

use std::rc::Rc;
use std::sync::Arc;

use design_system_cityloom::{Notice, NoticeTone};
use leptos::prelude::*;

use crate::presentation::model::Shown;
use crate::presentation_screen::figure_svg::{Label, labels, svg};
use crate::presentation_screen::keys::Go;
use crate::presentation_screen::offline_view::OfflineControl;
use crate::presentation_screen::present::{Drawing, Figures, Picture, PresentVm, Told};
use cityloom_util_browser::platform::{object_url, revoke_object_url};
use cityloom_util_ports_model::ports::Photo;

type Vm = StoredValue<Rc<PresentVm>, LocalStorage>;

fn word(vm: Vm, key: &'static str) -> String {
    vm.with_value(|v| v.word(key))
}

/// The figures the step that is up shows in place of its maps: a junction's, or a street's where no map can be drawn.
fn figures(vm: Vm) -> Option<Rc<Figures>> {
    vm.with_value(|v| match v.drawing().as_deref() {
        Some(Drawing::Figures(figures)) => Some(figures.clone()),
        Some(Drawing::Plan(_)) if v.no_webgl() => v.flat_figures(),
        _ => None,
    })
}

/// Why the step that is up shows less than it should, where it does; tracked.
fn trouble(vm: Vm) -> Option<&'static str> {
    vm.with_value(|v| match v.shown() {
        Shown::Title if v.held() => Some("presentation-leave-offline"),
        Shown::Title => v.unreadable().or_else(|| v.places_missing().then_some("presentation-places-missing")),
        Shown::Closing => v.unreadable(),
        Shown::Place { .. } => match v.drawing().as_deref() {
            None => Some("presentation-not-drawn"),
            Some(Drawing::Plan(_)) if v.no_webgl() => Some("presentation-no-webgl"),
            Some(_) => None,
        },
    })
}

/// What a screen reader is told canvas `side` (0 Before, 1 After) draws; empty on a step with no map.
fn alt(vm: Vm, side: usize) -> String {
    vm.with_value(|v| match v.drawing().as_deref() {
        Some(Drawing::Plan(street)) => street.alts.as_ref().map(|alts| alts[side].clone()).unwrap_or_default(),
        _ => String::new(),
    })
}

/// A canvas with its label. The map in it is the page's script's to make; its element takes no attribute that changes,
/// which would undo the classes the map gives it.
fn canvas(side: &'static str, label: impl Fn() -> String + Send + 'static, alt: impl Fn() -> String + Send + 'static) -> impl IntoView {
    let id = format!("present-{side}");
    let label_id = format!("{id}-label");
    let alt_id = format!("{id}-alt");
    view! {
        <figure class="present-box">
            <figcaption id=label_id.clone()>{label}</figcaption>
            <div id=id class="present-canvas" role="group" aria-labelledby=label_id aria-describedby=alt_id.clone()></div>
            <p id=alt_id class="sr-only">{alt}</p>
        </figure>
    }
}

/// A figure with its label, and over its picture the names of the streets it draws. The names are hidden from a screen
/// reader, which reads the picture as one image.
fn figure_box(label: String, picture: Picture) -> impl IntoView {
    let Picture { figure, alt } = picture;
    let ratio = figure.width / figure.height;
    let drawn = svg(&figure, &alt);
    view! {
        <figure class="present-box">
            <figcaption>{label}</figcaption>
            <div class="present-figure">
                <div class="present-plan" style=format!("--ratio: {ratio}")>
                    <div class="present-drawing" inner_html=drawn></div>
                    <div aria-hidden="true">{labels(&figure).into_iter().map(name_at).collect_view()}</div>
                </div>
            </div>
        </figure>
    }
}

/// A name centred on its place over a picture, moved in by whatever of it would stick out, however long it is (`cqw`
/// and `cqh` are the picture's, `100%` the name's own size).
fn name_at(Label { text, left, top }: Label) -> impl IntoView {
    let (right, bottom) = (100.0 - left, 100.0 - top);
    let style = format!(
        "left: {left:.2}%; top: {top:.2}%; transform: translate(clamp(-{left:.2}cqw, -50%, {right:.2}cqw - 100%), clamp(-{top:.2}cqh, -50%, {bottom:.2}cqh - 100%))"
    );
    view! { <span class="present-label" style=style>{text}</span> }
}

/// A claim: its words, where its figures come from under them, and the advocate's own.
fn claim_item(Told { text, source, note }: Told) -> impl IntoView {
    view! {
        <li>
            <p>{text}</p>
            {source.map(|source| view! { <p class="present-source">{source}</p> })}
            {(!note.is_empty()).then(|| view! { <p class="present-note">{note}</p> })}
        </li>
    }
}

/// A photo, at an address made from its bytes for as long as it is shown.
fn picture(photo: Arc<Photo>) -> impl IntoView {
    let url = object_url(&photo.bytes, &photo.mime);
    if let Some(url) = url.clone() {
        on_cleanup(move || revoke_object_url(&url));
    }
    view! { <img src=url alt=photo.alt.clone()/> }
}

/// A button that steps, for a presenter with no keys. At an end it says so and stays, keeping the focus. A press of
/// the pointer leaves the focus where it was, so that Space and Enter after it are still the steps' keys.
fn step_button(vm: Vm, id: &'static str, key: &'static str, go: Go, at_end: impl Fn(usize, usize) -> bool + Send + 'static) -> impl IntoView {
    let held = move || vm.with_value(|v| at_end(v.at(), v.count())).then_some("true");
    view! {
        <button
            type="button"
            id=id
            class="btn btn--quiet"
            aria-disabled=held
            on:mousedown=|ev| ev.prevent_default()
            on:click=move |_| vm.with_value(|v| v.go(go))
        >
            {word(vm, key)}
        </button>
    }
}

/// The stage takes the focus when a change of step took away what had it (the Start button, say), and only then: a
/// control that is still there and seen keeps it. Not the heading, whose words the live region has just said.
#[cfg(target_arch = "wasm32")]
fn keep_focus(vm: Vm) {
    Effect::new(move |was: Option<usize>| {
        let at = vm.with_value(|v| v.at());
        if was.is_some_and(|was| was != at) {
            request_animation_frame(|| {
                use leptos::wasm_bindgen::JsCast;
                let document = document();
                let lost = document.active_element().is_none_or(|el| el.tag_name() == "BODY" || el.closest(".present-off").ok().flatten().is_some());
                let stage = document.get_element_by_id("present-stage").and_then(|el| el.dyn_into::<leptos::web_sys::HtmlElement>().ok());
                if let (true, Some(stage)) = (lost, stage) {
                    let _ = stage.focus();
                }
            });
        }
        at
    });
}

#[component]
pub fn PresentView(vm: Rc<PresentVm>) -> impl IntoView {
    let vm: Vm = StoredValue::new_local(vm);
    // there is no focus to keep where there is no browser
    #[cfg(target_arch = "wasm32")]
    keep_focus(vm);
    let screen = move || vm.with_value(|v| v.shown());
    let kind = move || match screen() {
        Shown::Title => "title",
        Shown::Place { .. } => "place",
        Shown::Closing => "closing",
    };
    let maps = move || vm.with_value(|v| matches!(v.drawing().as_deref(), Some(Drawing::Plan(_))) && !v.no_webgl());
    let after = move || vm.with_value(|v| v.say(&v.after_label()));
    let claims = move || vm.with_value(|v| v.claims());
    let has_claims = move || !claims().is_empty();
    view! {
        <div id="present-stage" class="present-stage" class:has-claims=has_claims data-kind=kind tabindex="-1">
            <h1 id="present-heading" class="present-heading">{move || vm.with_value(|v| v.heading())}</h1>
            <div class="present-compare">
                <div class="present-notice">
                    {move || trouble(vm).map(|key| view! { <Notice tone=NoticeTone::Warning>{word(vm, key)}</Notice> })}
                </div>
                <div class="present-views">
                    <div class="present-maps" class:present-off=move || !maps()>
                        {canvas("before", move || word(vm, "presentation-before"), move || alt(vm, 0))}
                        {canvas("after", after, move || alt(vm, 1))}
                    </div>
                    {move || {
                        figures(vm)
                            .map(|figures| {
                                view! {
                                    <div class="present-figures">
                                        {figure_box(word(vm, "presentation-before"), figures.before.clone())}
                                        {figure_box(after(), figures.after.clone())}
                                    </div>
                                }
                            })
                    }}
                </div>
            </div>
            {move || {
                let claims = claims();
                (!claims.is_empty()).then(|| view! { <ul class="present-claims">{claims.into_iter().map(claim_item).collect_view()}</ul> })
            }}
            <p class="present-line">{move || vm.with_value(|v| v.line())}</p>
            <div class="present-photos">{move || vm.with_value(|v| v.photos()).into_iter().map(picture).collect_view()}</div>
            {move || {
                (screen() == Shown::Title)
                    .then(|| {
                        view! {
                            <button type="button" id="present-start" class="btn btn--primary" on:click=move |_| vm.with_value(|v| v.start())>
                                {word(vm, "presentation-start")}
                            </button>
                            <OfflineControl vm=vm.with_value(|v| v.offline().clone())/>
                        }
                    })
            }}
            <div class="present-steps">
                {step_button(vm, "present-previous", "presentation-previous", Go::Previous, move |at, _| at == 0)}
                <p class="present-counter">{move || vm.with_value(|v| v.say(&v.counter()))}</p>
                {step_button(vm, "present-next", "presentation-next", Go::Next, move |at, count| at + 1 == count)}
            </div>
            <button type="button" id="present-leave" class="btn btn--outline" on:click=move |_| vm.with_value(|v| v.go(Go::Leave))>
                {move || word(vm, "presentation-leave")}
            </button>
        </div>
    }
}
