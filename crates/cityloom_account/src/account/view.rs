//! The Account page's view: it binds to `AccountVm` and decides nothing.

use std::rc::Rc;

use cityloom_ui::{RadioGroup, RadioNaming, RadioOption};
use design_system_cityloom::{Confirm, ConfirmActions, Loader, Record, RecordList};
use leptos::prelude::*;

use crate::account::text::identity_text;
use crate::account::vm::{AccountVm, State};
use cityloom_util_text_model::i18n::Args;

type Vm = StoredValue<Rc<AccountVm>, LocalStorage>;

fn tr(vm: Vm, key: &'static str) -> String {
    vm.with_value(|v| v.i18n().tr(key, &Args::new()))
}

fn storage(vm: Vm) -> impl IntoView {
    let word = move |key: &'static str| Signal::derive(move || tr(vm, key));
    let draw = move |store| {
        let (label, help) =
            if store { ("account-storage-server", "account-storage-server-help") } else { ("account-storage-device", "account-storage-device-help") };
        RadioOption { help: Some(word(help)), ..RadioOption::new(word(label)) }
    };
    let choose = move |store| {
        vm.with_value(|v| {
            // Stopping server storage deletes the server copy: the choice stays where it is until confirmed.
            if !v.guard_stop(store) {
                v.choose_storage(store);
            }
        })
    };
    view! {
        <section class="account-section" aria-labelledby="h-storage">
            <h2 id="h-storage" tabindex="-1">
                {move || tr(vm, "account-storage-heading")}
            </h2>
            <p class="hint">{move || tr(vm, "account-storage-lead")}</p>
            <RadioGroup
                options=Signal::derive(|| vec![false, true])
                chosen=Signal::derive(move || vm.with_value(|v| v.storage()))
                draw=draw
                choose=Callback::new(choose)
                naming=RadioNaming::default().labelled_by("h-storage")
                class="opts choices"
            />
            {move || {
                vm.with_value(|v| v.confirming_stop())
                    .then(|| {
                        view! {
                            <Confirm
                                labelled_by="h-stop"
                                described_by="stop-warning"
                                id="stop-confirm"
                                on_escape=Callback::new(move |_| vm.with_value(|v| v.cancel_stop()))
                            >
                                <h3 id="h-stop">{move || tr(vm, "account-stop-heading")}</h3>
                                <p id="stop-warning">{move || tr(vm, "account-stop-warning")}</p>
                                <ConfirmActions>
                                    <button type="button" id="stop-no" class="btn btn--outline" on:click=move |_| vm.with_value(|v| v.cancel_stop())>
                                        {move || tr(vm, "account-stop-no")}
                                    </button>
                                    <button type="button" id="stop-yes" class="btn btn--danger" on:click=move |_| vm.with_value(|v| v.confirm_stop())>
                                        {move || tr(vm, "account-stop-yes")}
                                    </button>
                                </ConfirmActions>
                            </Confirm>
                        }
                    })
            }}
            {move || vm.with_value(|v| v.merge_text()).map(|text| view! { <p class="hint" id="merge-report">{text}</p> })}
        </section>
    }
}

/// The list is the only part that changes, so its heading stays put and can take focus when a row is gone.
fn linked(vm: Vm) -> impl IntoView {
    view! {
        <section class="account-section" aria-labelledby="h-linked">
            <h2 id="h-linked" tabindex="-1">
                {move || tr(vm, "account-linked-heading")}
            </h2>
            <p class="hint">{move || tr(vm, "account-linked-note")}</p>
            {move || {
                let rows = vm.with_value(|v| v.identities());
                let only_one = rows.len() == 1;
                let items = rows
                    .into_iter()
                    .map(|row| {
                        let text = vm.with_value(|v| identity_text(&v.i18n(), &row));
                        let title = text.clone();
                        let button = move || row.can_unlink.then(|| {
                            let id = row.id.clone();
                            let named = vm.with_value(|v| v.i18n().tr("account-unlink-named", &Args::new().str("what", text.clone())));
                            view! {
                                <button type="button" class="btn btn--outline" aria-label=named on:click=move |_| vm.with_value(|v| v.unlink(&id))>
                                    {tr(vm, "account-unlink")}
                                </button>
                            }
                        });
                        view! {
                            <Record title=title actions=button/>
                        }
                    })
                    .collect_view();
                view! {
                    <RecordList attr:aria-labelledby="h-linked">{items}</RecordList>
                    {only_one.then(|| view! { <p class="hint">{tr(vm, "account-only-one")}</p> })}
                }
            }}
        </section>
    }
}

fn links(vm: Vm) -> impl IntoView {
    view! {
        <section class="account-section" aria-labelledby="h-link">
            <h2 id="h-link">{move || tr(vm, "account-link-heading")}</h2>
            <p class="hint">{move || tr(vm, "account-link-note")}</p>
            {move || {
                vm.with_value(|v| v.link_options())
                    .into_iter()
                    .map(|o| {
                        let slug = o.slug.clone();
                        let label = vm.with_value(|v| v.i18n().tr("account-link-with", &Args::new().str("provider", o.name)));
                        view! {
                            <p class="menu-act">
                                <button type="button" class="btn btn--outline" data-provider=o.slug on:click=move |_| vm.with_value(|v| v.link(&slug))>
                                    {label}
                                </button>
                            </p>
                        }
                    })
                    .collect_view()
            }}
        </section>
    }
}

fn privacy(vm: Vm) -> impl IntoView {
    view! {
        <section class="account-section" aria-labelledby="h-privacy">
            <h2 id="h-privacy">{move || tr(vm, "account-privacy-heading")}</h2>
            <ul>
                <li>{move || tr(vm, "account-privacy-sealed")}</li>
                <li>{move || tr(vm, "account-privacy-plain")}</li>
            </ul>
            <p class="hint">{move || tr(vm, "account-privacy-delete")}</p>
        </section>
    }
}

fn delete(vm: Vm) -> impl IntoView {
    view! {
        <section class="account-section" aria-labelledby="h-delete">
            <h2 id="h-delete">{move || tr(vm, "account-delete-heading")}</h2>
            {move || {
                if vm.with_value(|v| v.confirming_delete()) {
                    view! {
                        <Confirm
                            labelled_by="h-confirm"
                            described_by="delete-warning"
                            id="delete-confirm"
                            on_escape=Callback::new(move |_| vm.with_value(|v| v.cancel_delete()))
                        >
                            <h3 id="h-confirm">{move || tr(vm, "account-delete-confirm-heading")}</h3>
                            <p id="delete-warning">{move || tr(vm, "account-delete-warning")}</p>
                            <ConfirmActions>
                                <button type="button" id="delete-no" class="btn btn--outline" on:click=move |_| vm.with_value(|v| v.cancel_delete())>
                                    {move || tr(vm, "account-delete-no")}
                                </button>
                                <button type="button" class="btn btn--danger" on:click=move |_| vm.with_value(|v| v.confirm_delete())>
                                    {move || tr(vm, "account-delete-yes")}
                                </button>
                            </ConfirmActions>
                        </Confirm>
                    }
                        .into_any()
                } else {
                    view! {
                        <button type="button" id="delete-btn" class="btn btn--outline" on:click=move |_| vm.with_value(|v| v.ask_delete())>
                            {tr(vm, "account-delete")}
                        </button>
                    }
                        .into_any()
                }
            }}
        </section>
    }
}

fn ready(vm: Vm) -> impl IntoView {
    // Where the choice sits is settled when the page loads, so that making it does not move it from under the person.
    let choice_first = vm.with_value(|v| v.choice_first());
    view! {
        <p>{move || vm.with_value(|v| v.i18n().tr("account-signed-in-as", &Args::new().str("name", v.name())))}</p>
        {choice_first.then(|| storage(vm))}
        {linked(vm)}
        {links(vm)}
        {(!choice_first).then(|| storage(vm))}
        {privacy(vm)}
        {delete(vm)}
        <p class="menu-act">
            <button type="button" class="btn btn--outline" on:click=move |_| vm.with_value(|v| v.sign_out())>
                {move || tr(vm, "account-sign-out")}
            </button>
        </p>
    }
}

fn signed_out(vm: Vm) -> impl IntoView {
    let buttons = vm
        .with_value(|v| v.providers())
        .into_iter()
        .map(|p| {
            let slug = p.slug.clone();
            view! {
                <p class="menu-act">
                    <button type="button" class="btn btn--outline" data-provider=p.slug on:click=move |_| vm.with_value(|v| v.sign_in(&slug))>
                        {p.name}
                    </button>
                </p>
            }
        })
        .collect_view();
    view! {
        <p>{tr(vm, "account-signed-out")}</p>
        <p class="hint">{tr(vm, "account-signed-out-help")}</p>
        <h2>{tr(vm, "account-sign-in-with")}</h2>
        {buttons}
    }
}

#[component]
pub fn AccountView(vm: Rc<AccountVm>) -> impl IntoView {
    let vm: Vm = StoredValue::new_local(vm);
    // Whatever the person was using was removed or moved: put focus where they can carry on. The effect runs after
    // the view has been updated by the same change. Effects do not run on the host, so the component tests do not
    // depend on this.
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        use crate::account::vm::Focus;
        use wasm_bindgen::JsCast;
        let (_, to) = vm.with_value(|v| v.focus_request());
        let id = match to {
            Focus::None => return,
            Focus::Page => "account-title",
            Focus::Storage => "h-storage",
            Focus::Linked => "h-linked",
            Focus::DeleteButton => "delete-btn",
            Focus::DeleteSafe => "delete-no",
            Focus::StopSafe => "stop-no",
        };
        if let Some(el) = document().get_element_by_id(id).and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
            let _ = el.focus();
        }
    });
    view! {
        <div class="account-view">
            <h1 id="account-title" tabindex="-1">
                {move || tr(vm, "account-page-heading")}
            </h1>
            {move || match vm.with_value(|v| v.state()) {
                State::Loading => view! { <Loader label=tr(vm, "account-loading")/> }.into_any(),
                State::Unavailable => view! { <p role="status">{tr(vm, "account-unavailable")}</p> }.into_any(),
                State::SignedOut => signed_out(vm).into_any(),
                State::Ready => ready(vm).into_any(),
            }}
        </div>
    }
}
