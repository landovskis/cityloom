//! The eye-level view's frame, the street's and the junction's alike (CLM-114): the button and the dialog it opens on an
//! editor's page, and the pictures side by side, each with its name, its drawing and what it shows in words.

use std::rc::Rc;

use design_system_cityloom::IconButton;
use leptos::prelude::*;

use cityloom_util_draw_model::iso::format::scoped_ids;
use cityloom_util_text_model::i18n::{Args, I18n};

/// One design seen at eye level.
#[derive(Clone, Debug, PartialEq)]
pub struct EyePicture {
    /// Which design it is ("Before").
    pub caption: String,
    /// The drawing, `width` by `height`.
    pub markup: String,
    pub width: f64,
    pub height: f64,
    /// What the drawing is, for a screen reader.
    pub label: String,
    /// What it shows, in words.
    pub words: Vec<String>,
}

/// The pictures side by side, at one size.
pub fn pictures(of: Vec<EyePicture>) -> impl IntoView {
    let one = |(n, p): (usize, EyePicture)| {
        let markup = scoped_ids(&p.markup, &format!("eye-{n}-"));
        view! {
            <figure class="eye-side">
                <figcaption>{p.caption}</figcaption>
                <div class="eye-frame" role="img" aria-label=p.label>
                    <svg class="iso eye-picture" xmlns="http://www.w3.org/2000/svg" viewBox=format!("0 0 {} {}", p.width, p.height) inner_html=markup></svg>
                </div>
                <div class="eye-words">{p.words.into_iter().map(|w| view! { <p>{w}</p> }).collect_view()}</div>
            </figure>
        }
    };
    view! { <div class="eye-pair">{of.into_iter().enumerate().map(one).collect_view()}</div> }
}

/// The button that opens the view, and the dialog it opens in. `children` are drawn while it is open, and only then. The
/// view changes nothing, so it is offered on a design shown read-only too.
#[component]
pub fn EyeDialog(i18n: Rc<I18n>, title: &'static str, children: ChildrenFn) -> impl IntoView {
    let words = StoredValue::new_local(i18n);
    let word = move |key: &'static str| move || words.with_value(|i18n| i18n.tr(key, &Args::new()));
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let shown = RwSignal::new(false);
    let open = move |_| {
        shown.set(true);
        if let Some(d) = dialog.get_untracked() {
            let _ = d.show_modal();
        }
    };
    let close = move |_| {
        if let Some(d) = dialog.get_untracked() {
            d.close();
        }
    };
    view! {
        <button type="button" id="eye-btn" class="btn btn--outline" aria-haspopup="dialog" on:click=open>
            {word("eye-button")}
        </button>
        // Escape closes it too, and either way the browser gives the focus back to the button.
        <dialog id="eye-dialog" class="transform-dialog eye-dialog" aria-labelledby="eye-dialog-h" node_ref=dialog on:close=move |_| shown.set(false)>
            <div class="transform-head">
                <h2 id="eye-dialog-h">{word(title)}</h2>
                <IconButton label=Signal::derive(word("eye-close")) attr:id="eye-close" on:click=close>
                    <svg class="btn-ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                        <path d="M4 4l8 8M12 4l-8 8"/>
                    </svg>
                </IconButton>
            </div>
            <div class="eye-body">{move || shown.get().then(|| children())}</div>
        </dialog>
    }
}
