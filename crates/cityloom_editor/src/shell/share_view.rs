//! The Share button of the header and its menu, drawn into the `#share-slot` of the editors' pages. The
//! words of the button and of the heading are set by the shell's popover binding (`view::bind_menu`).

use std::rc::Rc;

use leptos::prelude::*;

use crate::shared::i18n::{Args, I18n};

/// Whether a `#share-slot` asks for the report variant of the menu: its `data-share` says `report`. Anything else,
/// or nothing, is the editors' menu.
pub fn share_has_report(attr: Option<&str>) -> bool {
    attr == Some("report")
}

#[component]
pub fn ShareMenu(i18n: Rc<I18n>, report: bool) -> impl IntoView {
    let i18n = StoredValue::new_local(i18n);
    let word = move |key: &'static str| move || i18n.with_value(|i| i.tr(key, &Args::new()));
    let item = if report {
        view! {
            <button type="button" id="report" class="menu-button__item">
                <svg class="btn-ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                    <path d="M8 2.5v7M5 6.5l3 3 3-3M3.5 11.5v2h9v-2"></path>
                </svg>
                <span>{word("ui-report")}</span>
            </button>
        }
        .into_any()
    } else {
        view! {
            <button type="button" id="print" class="menu-button__item">
                <svg class="btn-ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                    <path d="M4.5 6V2.5h7V6M4.5 11.5h-2V6h11v5.5h-2M4.5 9.5h7v4h-7z"></path>
                </svg>
                <span>{word("ui-print")}</span>
            </button>
        }
        .into_any()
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
