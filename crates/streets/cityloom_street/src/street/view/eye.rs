//! The street at eye level (CLM-117): the designs as a person on the sidewalk sees them, side by side from one place, which
//! a slider moves along the street and a switch puts on its other side. On the street page it is a dialog; on the comparison page
//! a section under the two columns.

use std::rc::Rc;

use design_system_cityloom::{Choice, ChoiceSwitch};
use leptos::prelude::*;

use crate::street::draw::iso::eye_svg;
use crate::street::model::Walk;
use crate::street::vm::StreetVm;
use crate::street::vm::eye::{STEP_MM, eye_point, farthest_mm, picture_label, picture_words};
use crate::street::vm::watch::SheetWatch;
use cityloom_util_design::eye_view::{EyeDialog, EyePicture, pictures};
use cityloom_util_text_model::catalogue::Side;
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::units::Units;

/// The pictures of `designs`, each a caption and its street, for a person `along_mm` along them on `side`.
pub fn seen(designs: &[(String, Rc<Walk>)], along_mm: i32, side: Side, i18n: &I18n, units: Units) -> Vec<EyePicture> {
    let walks: Vec<Rc<Walk>> = designs.iter().map(|(_, w)| w.clone()).collect();
    let eye = eye_point(&walks, along_mm, side);
    let picture = |(caption, walk): &(String, Rc<Walk>)| {
        let svg = eye_svg(walk, i18n, &eye);
        EyePicture {
            caption: caption.clone(),
            markup: svg.markup,
            width: svg.width,
            height: svg.height,
            label: picture_label(caption, &eye, i18n, units),
            words: picture_words(walk, &eye, i18n, units),
        }
    };
    designs.iter().map(picture).collect()
}

/// The pictures and what moves the person. `designs` and `units` are asked where they are watched.
#[component]
pub fn EyeLevel<D, U>(i18n: Rc<I18n>, designs: D, units: U) -> impl IntoView
where
    D: Fn() -> Vec<(String, Rc<Walk>)> + 'static,
    U: Fn() -> Units + Copy + Send + Sync + 'static,
{
    let words = StoredValue::new_local(i18n);
    let word = move |key: &'static str| Signal::derive(move || words.with_value(|i18n| i18n.tr(key, &Args::new())));
    let designs = StoredValue::new_local(designs);
    let farthest = Memo::new(move |_| farthest_mm(&designs.with_value(|d| d()).into_iter().map(|(_, w)| w).collect::<Vec<_>>()));
    let (along, side) = (RwSignal::new(0), RwSignal::new(Side::Right));
    // A shorter street can leave the slider past its end.
    let stands = Memo::new(move |_| along.get().min(farthest.get()));
    let place = move || {
        let length = words.with_value(|i18n| units().length_whole_in(stands.get(), i18n.locale()));
        words.with_value(|i18n| i18n.tr("eye-street-place", &Args::new().str("along", length)))
    };
    let shown = move || {
        let designs = designs.with_value(|d| d());
        pictures(words.with_value(|i18n| seen(&designs, stands.get(), side.get(), i18n, units())))
    };
    view! {
        <div class="eye-controls">
            <div class="eye-control">
                <span class="eye-label" aria-hidden="true">{word("eye-street-side")}</span>
                <ChoiceSwitch
                    label=word("eye-street-side")
                    choices=vec![Choice::new("left", word("eye-street-left")), Choice::new("right", word("eye-street-right"))]
                    selected=Signal::derive(move || if side.get() == Side::Left { "left" } else { "right" }.to_string())
                    on_select=move |id: String| side.set(if id == "left" { Side::Left } else { Side::Right })
                />
            </div>
            <div class="eye-control eye-walk">
                <label class="eye-label" for="eye-along">{word("eye-street-along")}</label>
                <input
                    type="range"
                    id="eye-along"
                    min="0"
                    max=move || farthest.get().to_string()
                    step=STEP_MM.to_string()
                    prop:value=move || stands.get().to_string()
                    disabled=move || farthest.get() == 0
                    aria-valuetext=place
                    on:input=move |e| {
                        if let Ok(mm) = event_target_value(&e).parse::<i32>() {
                            along.set(mm);
                        }
                    }
                />
                <output for="eye-along" class="fig">{place}</output>
            </div>
        </div>
        {shown}
    }
}

/// The street page's button and the dialog it opens: the street before and after.
#[component]
pub fn StreetEye(vm: Rc<StreetVm>) -> impl IntoView {
    let i18n = vm.i18n().clone();
    let w = SheetWatch::new(vm);
    let designs = move || {
        let i18n = w.i18n();
        let walks = w.eye_designs();
        // A street that is not of the city has no Before: its one design is what the page is about.
        let captions: &[&'static str] = if walks.len() == 2 { &["eye-before", "eye-after"] } else { &["eye-design"] };
        captions.iter().map(|key| i18n.tr(key, &Args::new())).zip(walks).collect::<Vec<_>>()
    };
    view! {
        <EyeDialog i18n=i18n title="eye-street-title">
            <EyeLevel i18n=w.i18n() designs=designs units=move || w.units()/>
        </EyeDialog>
    }
}
