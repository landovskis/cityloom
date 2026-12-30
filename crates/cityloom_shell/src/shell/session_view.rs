//! The Sign in button of the header and its menu, drawn into the `#session-slot` of every page. Its open and
//! closed state is bound by `view::bind_menu`; the words and the choices are this component's.

use std::rc::Rc;

use leptos::prelude::*;

use crate::shell::session::{Session, SessionVm};
use cityloom_util_text_model::i18n::Args;

#[component]
pub fn SessionMenu(vm: Rc<SessionVm>) -> impl IntoView {
    let vm = StoredValue::new_local(vm);
    let tr = move |key: &'static str| vm.with_value(|v| v.i18n().tr(key, &Args::new()));
    // The button, or the menu it opens, was hidden under the focus: put focus back where the person can carry on.
    // The effect runs after the box's `hidden` is updated, so the button can take it.
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        use crate::shell::session::Focus;
        use wasm_bindgen::JsCast;
        let (_, to) = vm.with_value(|v| v.focus_request());
        let target = match to {
            Focus::None => return,
            Focus::Button => "#session-btn",
            Focus::Page => "main",
        };
        if let Some(el) = document().query_selector(target).ok().flatten().and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
            if to == Focus::Page {
                el.set_tab_index(-1);
            }
            let _ = el.focus();
        }
    });
    view! {
        <div class="session-box" class:pending=move || vm.with_value(|v| v.pending())
            hidden=move || vm.with_value(|v| !v.visible() && !v.pending())
        >
            <button
                type="button"
                id="session-btn"
                class="btn btn--quiet"

                aria-expanded="false"
                aria-controls="session-menu"
                aria-label=move || vm.with_value(|v| v.label())
                title=move || vm.with_value(|v| v.title())
                disabled=move || vm.with_value(|v| v.state() == Session::Unavailable)
            >
                <svg class="btn-ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                    <circle cx="8" cy="5.5" r="2.5"></circle>
                    <path d="M3 13.5c.6-2.6 2.6-4 5-4s4.4 1.4 5 4"></path>
                </svg>
                <span id="session-btn-label">{move || vm.with_value(|v| v.label())}</span>
            </button>
            <div id="session-menu" class="menu-button__panel menu-button__panel--end" role="group" aria-labelledby="session-btn" tabindex="-1" hidden>
                {move || match vm.with_value(|v| v.state()) {
                    Session::SignedIn { name } => {
                        view! {
                            <p class="menu-h" id="session-heading">{name}</p>
                            {move || vm.with_value(|v| v.sync_status()).map(|text| view! { <p class="menu-note" id="sync-status">{text}</p> })}
                            <a class="menu-button__item" href="account.html">{move || tr("session-account")}</a>
                            <button type="button" class="menu-button__item" on:click=move |_| vm.with_value(|v| v.sign_out())>
                                {move || tr("session-sign-out")}
                            </button>
                        }
                            .into_any()
                    }
                    _ => {
                        view! {
                            <p class="menu-h" id="session-heading">{move || tr("session-sign-in-with")}</p>
                            {vm.with_value(|v| v.providers())
                                .into_iter()
                                .map(|p| {
                                    let slug = p.slug.clone();
                                    view! {
                                        <button type="button" class="menu-button__item" data-provider=p.slug on:click=move |_| vm.with_value(|v| v.sign_in(&slug))>
                                            {p.name}
                                        </button>
                                    }
                                })
                                .collect_view()}
                        }
                            .into_any()
                    }
                }}
            </div>
        </div>
    }
}
