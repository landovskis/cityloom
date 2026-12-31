//! The Share button of the header and its menu, drawn into the `#share-slot` of the editors' pages. The
//! words of the button and of the heading are set by the shell's popover binding (`view::bind_menu`).

use std::rc::Rc;

use leptos::prelude::*;

use crate::shell::ports::ShareItem;
use cityloom_util_text_model::i18n::{Args, I18n};

/// Whether a `#share-slot` asks for the output plugin's item: its `data-share` says `output`. Anything else, or
/// nothing, is the editors' menu.
pub fn share_has_output(attr: Option<&str>) -> bool {
    attr == Some("output")
}

#[component]
pub fn ShareMenu(i18n: Rc<I18n>, item: Option<ShareItem>) -> impl IntoView {
    let i18n = StoredValue::new_local(i18n);
    let word = move |key: &'static str| move || i18n.with_value(|i| i.tr(key, &Args::new()));
    let (id, label, icon) = item.map_or(("print", "ui-print", "M4.5 6V2.5h7V6M4.5 11.5h-2V6h11v5.5h-2M4.5 9.5h7v4h-7z"), |i| (i.id, i.label, i.icon));
    let item = view! {
        <button type="button" id=id class="menu-button__item">
            <svg class="btn-ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                <path d=icon></path>
            </svg>
            <span>{word(label)}</span>
        </button>
    };
    view! {
        <button type="button" id="share-btn" class="btn btn--quiet" aria-label=word("ui-share") aria-expanded="false" aria-controls="share-menu">
            <svg class="btn-ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                <path d="M8 10V2.5M5 5.5l3-3 3 3M3.5 8.5v5h9v-5"></path>
            </svg>
            <span id="share-btn-label">{word("ui-share")}</span>
        </button>
        <div id="share-menu" class="menu-button__panel menu-button__panel--end" role="group" aria-labelledby="share-btn" tabindex="-1" hidden>
            <p class="menu-h" id="share-heading">{word("ui-share")}</p>
            {item}
            <button type="button" id="share-export" class="menu-button__item">
                <svg class="btn-ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                    <path d="M8 2.5V10M5 7l3 3 3-3M3.5 8.5v5h9v-5"></path>
                </svg>
                <span>{word("archive-export")}</span>
            </button>
        </div>
    }
}
