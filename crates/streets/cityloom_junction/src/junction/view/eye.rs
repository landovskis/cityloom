//! The junction at eye level (CLM-118): the designs as a person on a corner sees them across a crossing, side by side at one
//! scale. Which corner, and which of its crossings, is chosen from two menus. On the junction page it is a dialog; on the
//! comparison page a section under the two columns.

use std::rc::Rc;

use leptos::prelude::*;

use crate::junction::draw::iso::eye_svg;
use crate::junction::model::eye::{Corner, EyePoint, corners};
use crate::junction::model::read_model::JView;
use crate::junction::vm::JunctionVm;
use crate::junction::vm::eye::{Chosen, chosen, corner_name, picture_label, picture_words, street_name};
use crate::junction::vm::watch::Watch;
use cityloom_util_design::eye_view::{EyeDialog, EyePicture, pictures};
use cityloom_util_draw_model::iso::person::{HEIGHT, WIDTH};
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::units::Units;

/// The pictures of `designs`, each a caption and its junction, for a person who stands and looks as `at` says.
pub fn seen(designs: &[(String, Rc<JView>)], at: Chosen, i18n: &I18n, units: Units) -> Vec<EyePicture> {
    let views: Vec<Rc<JView>> = designs.iter().map(|(_, v)| v.clone()).collect();
    let Some(eyes) = at.corner.eye_points(at.across, &views) else { return Vec::new() };
    let picture = |((caption, v), eye): (&(String, Rc<JView>), &EyePoint)| EyePicture {
        caption: caption.clone(),
        markup: eye_svg(v, i18n, units, eye),
        width: WIDTH,
        height: HEIGHT,
        label: picture_label(caption, &views, at, i18n, units),
        words: picture_words(v, at, i18n, units),
    };
    designs.iter().zip(&eyes).map(picture).collect()
}

/// A corner as a menu's value, and back.
fn corner_value(c: Corner) -> String {
    format!("{}-{}", c.after, c.before)
}

fn corner_of(value: &str) -> Option<Corner> {
    let (after, before) = value.split_once('-')?;
    Some(Corner { after: after.parse().ok()?, before: before.parse().ok()? })
}

/// The pictures and the two menus. `designs` and `units` are asked where they are watched.
#[component]
pub fn EyeLevel<D, U>(i18n: Rc<I18n>, designs: D, units: U) -> impl IntoView
where
    D: Fn() -> Vec<(String, Rc<JView>)> + 'static,
    U: Fn() -> Units + Copy + Send + Sync + 'static,
{
    let words = StoredValue::new_local(i18n);
    let designs = StoredValue::new_local(designs);
    let word = move |key: &'static str| move || words.with_value(|i18n| i18n.tr(key, &Args::new()));
    let views = move || designs.with_value(|d| d()).into_iter().map(|(_, v)| v).collect::<Vec<_>>();
    let (corner, across) = (RwSignal::new(None::<Corner>), RwSignal::new(None::<u32>));
    let at = Memo::new(move |_| chosen(&views(), corner.get(), across.get()));
    // Each menu's choices, told apart by their names too: a language or units change writes them again.
    let corner_choices = move || {
        let views = views();
        words.with_value(|i18n| corners(&views).into_iter().map(|c| (corner_value(c), corner_name(&views, c, i18n, units()))).collect::<Vec<_>>())
    };
    let street_choices = move || {
        let views = views();
        let streets = at.get().map(|at| at.corner.crossings(&views)).unwrap_or_default();
        words.with_value(|i18n| streets.into_iter().map(|uid| (uid.to_string(), street_name(&views, uid, i18n, units()))).collect::<Vec<_>>())
    };
    // `prop:`, not the attribute: a browser ignores the attribute on a menu a person has chosen from.
    let options = |choices: Vec<(String, String)>, now: Option<String>| {
        choices
            .into_iter()
            .map(|(value, name)| {
                let on = now.as_ref() == Some(&value);
                view! { <option value=value prop:selected=on>{name}</option> }
            })
            .collect_view()
    };
    let shown = move || match at.get() {
        Some(at) => {
            let designs = designs.with_value(|d| d());
            pictures(words.with_value(|i18n| seen(&designs, at, i18n, units()))).into_any()
        }
        None => view! { <p id="eye-none">{word("eye-jn-none")}</p> }.into_any(),
    };
    view! {
        <div class="eye-controls" hidden=move || at.get().is_none()>
            <div class="eye-control">
                <label class="eye-label" for="eye-corner">{word("eye-jn-corner")}</label>
                <select id="eye-corner" on:change=move |e| corner.set(corner_of(&event_target_value(&e)))>
                    {move || options(corner_choices(), at.get().map(|at| corner_value(at.corner)))}
                </select>
            </div>
            <div class="eye-control">
                <label class="eye-label" for="eye-across">{word("eye-jn-across")}</label>
                <select id="eye-across" on:change=move |e| across.set(event_target_value(&e).parse().ok())>
                    {move || options(street_choices(), at.get().map(|at| at.across.to_string()))}
                </select>
            </div>
        </div>
        {shown}
    }
}

/// The junction page's button and the dialog it opens: the junction before and after.
#[component]
pub fn JunctionEye(vm: Rc<JunctionVm>) -> impl IntoView {
    let i18n = vm.i18n().clone();
    let w = Watch::new(vm);
    let designs = move || {
        let views = w.eye_designs();
        // A junction that is not of the city has no Before: its one design is what the page is about.
        let captions: &[&'static str] = if views.len() == 2 { &["eye-before", "eye-after"] } else { &["eye-design"] };
        captions.iter().map(|key| w.tr(key)).zip(views).collect::<Vec<_>>()
    };
    view! {
        <EyeDialog i18n=i18n title="eye-jn-title">
            <EyeLevel i18n=w.i18n() designs=designs units=move || w.units()/>
        </EyeDialog>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corner_is_read_back_from_its_menu_value_and_nothing_else_is() {
        let c = Corner { after: 3, before: 12 };
        assert_eq!(corner_of(&corner_value(c)), Some(c));
        for not in ["", "3", "3-", "-12", "a-b"] {
            assert_eq!(corner_of(not), None, "{not}");
        }
    }
}
