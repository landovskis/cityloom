//! The present page's view: it binds to `PresentVm` and decides nothing. The stage is one element for each thing a
//! step can show; what a step has not is left empty. The two canvases are made once and only hidden, since a map lives
//! in each.

use std::rc::Rc;
use std::sync::Arc;

use design_system_cityloom::{Notice, NoticeTone};
use leptos::prelude::*;

use crate::presentation::keys::Go;
use crate::presentation::model::Shown;
use crate::presentation::present::{Drawing, Figures, PresentVm};
use crate::shared::platform::{object_url, revoke_object_url};
use crate::shared::ports::Photo;

type Vm = StoredValue<Rc<PresentVm>, LocalStorage>;

fn word(vm: Vm, key: &'static str) -> String {
    vm.with_value(|v| v.word(key))
}

/// The figures the step that is up shows in place of its maps: a junction's, or a street's where no map can be drawn.
fn figures(vm: Vm) -> Option<Rc<Figures>> {
    vm.with_value(|v| match v.drawing().as_deref() {
        Some(Drawing::Junction(figures)) => Some(figures.clone()),
        Some(Drawing::Street(_)) if v.no_webgl() => v.street_figures(),
        _ => None,
    })
}

/// Why the step that is up shows less than it should, where it does; tracked.
fn trouble(vm: Vm) -> Option<&'static str> {
    vm.with_value(|v| match v.shown() {
        Shown::Title => v.places_missing().then_some("presentation-places-missing"),
        Shown::Closing => None,
        Shown::Place { .. } => match v.drawing().as_deref() {
            None => Some("presentation-not-drawn"),
            Some(Drawing::Street(_)) if v.no_webgl() => Some("presentation-no-webgl"),
            Some(_) => None,
        },
    })
}

/// A canvas with its label. The map in it is the page's script's to make; its element takes no attribute that changes,
/// which would undo the classes the map gives it.
fn canvas(side: &'static str, label: impl Fn() -> String + Send + 'static) -> impl IntoView {
    let id = format!("present-{side}");
    let label_id = format!("{id}-label");
    view! {
        <figure class="present-box">
            <figcaption id=label_id.clone()>{label}</figcaption>
            <div id=id class="present-canvas" role="group" aria-labelledby=label_id></div>
        </figure>
    }
}

fn figure_box(label: String, svg: String) -> impl IntoView {
    view! {
        <figure class="present-box">
            <figcaption>{label}</figcaption>
            <div class="present-figure" inner_html=svg></div>
        </figure>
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

/// The step's heading takes the focus when a change of step took away what had it (the Start button, say), and only
/// then: a control that is still there and seen keeps it.
#[cfg(target_arch = "wasm32")]
fn keep_focus(vm: Vm) {
    Effect::new(move |was: Option<usize>| {
        let at = vm.with_value(|v| v.at());
        if was.is_some_and(|was| was != at) {
            request_animation_frame(|| {
                use leptos::wasm_bindgen::JsCast;
                let document = document();
                let lost = document.active_element().is_none_or(|el| el.tag_name() == "BODY" || el.closest(".present-off").ok().flatten().is_some());
                let heading = document.get_element_by_id("present-heading").and_then(|el| el.dyn_into::<leptos::web_sys::HtmlElement>().ok());
                if let (true, Some(heading)) = (lost, heading) {
                    let _ = heading.focus();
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
    let maps = move || vm.with_value(|v| matches!(v.drawing().as_deref(), Some(Drawing::Street(_))) && !v.no_webgl());
    let after = move || vm.with_value(|v| v.say(&v.after_label()));
    view! {
        <div class="present-stage" data-kind=kind>
            <h1 id="present-heading" class="present-heading" tabindex="-1">{move || vm.with_value(|v| v.heading())}</h1>
            <div class="present-compare">
                <div class="present-notice">
                    {move || trouble(vm).map(|key| view! { <Notice tone=NoticeTone::Warning>{word(vm, key)}</Notice> })}
                </div>
                <div class="present-views">
                    <div class="present-maps" class:present-off=move || !maps()>
                        {canvas("before", move || word(vm, "presentation-before"))}
                        {canvas("after", after)}
                    </div>
                    {move || {
                        figures(vm)
                            .map(|figures| {
                                view! {
                                    <div class="present-figures">
                                        {figure_box(word(vm, "presentation-before"), figures.before_svg.clone())}
                                        {figure_box(after(), figures.after_svg.clone())}
                                    </div>
                                }
                            })
                    }}
                </div>
            </div>
            <p class="present-line">{move || vm.with_value(|v| v.line())}</p>
            <div class="present-photos">{move || vm.with_value(|v| v.photos()).into_iter().map(picture).collect_view()}</div>
            {move || {
                (screen() == Shown::Title)
                    .then(|| {
                        view! {
                            <button type="button" id="present-start" class="btn btn--primary" on:click=move |_| vm.with_value(|v| v.start())>
                                {word(vm, "presentation-start")}
                            </button>
                        }
                    })
            }}
            <p class="present-counter">{move || vm.with_value(|v| v.say(&v.counter()))}</p>
            <button type="button" id="present-leave" class="btn btn--outline" on:click=move |_| vm.with_value(|v| v.go(Go::Leave))>
                {move || word(vm, "presentation-leave")}
            </button>
        </div>
    }
}
