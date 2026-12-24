//! The share page: it binds to `ShareVm` (a project's links) or `OpenVm` (a link being opened) and decides nothing.

use std::rc::Rc;

use design_system_cityloom::{Confirm, ConfirmActions, CopyButton, EmptyState, FormField, Loader, Notice, NoticeTone, RecordList, TextInput};
use leptos::prelude::*;

use crate::share::vm::{Account, LinkRow, OpenVm, Opening, ShareVm};

type Vm = StoredValue<Rc<ShareVm>, LocalStorage>;

fn word(vm: Vm, key: &'static str) -> String {
    vm.with_value(|v| v.word(key))
}

/// A word that follows a switch of language.
fn words(vm: Vm, key: &'static str) -> Signal<String> {
    Signal::derive(move || word(vm, key))
}

/// The id of an element of the row of the link `token` (base64url, safe in an id).
fn part(what: &str, token: &str) -> String {
    format!("sharing-{what}-{token}")
}

/// Moves focus where the view-model asks, once the page shows it. Effects do not run on the host.
#[cfg(target_arch = "wasm32")]
fn follow_focus(vm: Vm) {
    Effect::new(move |_| {
        use crate::share::vm::Focus;
        use wasm_bindgen::JsCast;
        let (_, to) = vm.with_value(|v| v.focus_request());
        let id = match to {
            Focus::None => return,
            Focus::Link(token) => part("link", &token),
            Focus::Create => "sharing-create".to_string(),
            Focus::DeleteSafe => "sharing-delete-safe".to_string(),
            Focus::DeleteButton(token) => part("delete", &token),
        };
        if let Some(el) = document().get_element_by_id(&id).and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
            let _ = el.focus();
        }
    });
}

/// The question asked in a row before its link is deleted.
fn delete_question(vm: Vm) -> impl IntoView {
    view! {
        <Confirm labelled_by="sharing-delete-question" on_escape=Callback::new(move |_| vm.with_value(|v| v.cancel_delete()))>
            <p id="sharing-delete-question">{move || vm.with_value(|v| v.delete_question())}</p>
            <ConfirmActions>
                <button type="button" id="sharing-delete-safe" class="btn btn--outline" on:click=move |_| vm.with_value(|v| v.cancel_delete())>
                    {move || word(vm, "share-cancel")}
                </button>
                <button
                    type="button"
                    id="sharing-delete-yes"
                    class="btn btn--danger"
                    // Waits while another request is on its way (saying yes then keeps the question open).
                    aria-disabled=move || if vm.with_value(|v| v.busy()) { "true" } else { "false" }
                    on:click=move |_| {
                        vm.with_value(|v| v.confirm_delete());
                    }
                >
                    {move || word(vm, "share-delete-yes")}
                </button>
            </ConfirmActions>
        </Confirm>
    }
}

/// A link in a read-only field, chosen whole as it takes the focus.
fn link_field(id: String, label: Signal<String>, hint: impl Into<Signal<String>>, name: String, link: String) -> impl IntoView {
    view! {
        <FormField id=id label=label hint=hint>
            <TextInput
                attr:aria-label=name.clone()
                attr:readonly=true
                attr:value=link.clone()
                on:focus=move |ev| {
                    use wasm_bindgen::JsCast;
                    if let Some(input) = ev.target().and_then(|t| t.dyn_into::<leptos::web_sys::HtmlInputElement>().ok()) {
                        input.select();
                    }
                }
            />
        </FormField>
    }
}

fn copy_button(vm: Vm, label: &'static str, name: String, link: String) -> impl IntoView {
    let name: Signal<String> = name.into();
    view! { <CopyButton text=link label=words(vm, label) copied=words(vm, "share-copied") failed=words(vm, "share-copy-failed") name=name/> }
}

/// One link made here: the link itself, to select or copy, until when it works, the link straight into its presentation
/// where it has one, and its buttons.
fn link_view(vm: Vm, row: LinkRow) -> impl IntoView {
    let (delete_token, here) = (row.token.clone(), row.token.clone());
    let presentation = row.presentation.clone();
    view! {
        // A shared list row in its markup: what stands for its title is a field.
        <li class="record" class:share-expired=row.expired>
            <div class="record__main">
                {link_field(part("link", &row.token), words(vm, "share-link-label"), row.expiry.clone(), row.field_name.clone(), row.link.clone())}
                {presentation
                    .clone()
                    .map(|p| {
                        let hint = words(vm, "share-presentation-hint");
                        link_field(part("present", &row.token), words(vm, "share-presentation-label"), hint, p.field_name, p.link)
                    })}
            </div>
            <div class="record__actions">
                // A link that no longer works is not worth copying.
                {(!row.expired).then(|| copy_button(vm, "share-copy", row.copy_name.clone(), row.link.clone()))}
                {presentation.map(|p| copy_button(vm, "share-presentation-copy", p.copy_name, p.link))}
                <button
                    type="button"
                    class="btn btn--outline danger"
                    id=part("delete", &row.token)
                    aria-label=row.delete_name.clone()
                    // Waits without leaving the tab order, so focus stays on it while the server answers.
                    aria-disabled=move || if vm.with_value(|v| v.busy()) { "true" } else { "false" }
                    on:click=move |_| vm.with_value(|v| v.ask_delete(&delete_token))
                >
                    {move || word(vm, "share-delete")}
                </button>
            </div>
            {move || (vm.with_value(|v| v.deleting()).as_deref() == Some(here.as_str()))
                .then(|| view! { <div class="record__more">{delete_question(vm)}</div> })}
        </li>
    }
}

/// The page that shares a project: what a share is, the button that makes one, and the links made here.
#[component]
pub fn ShareView(vm: Rc<ShareVm>) -> impl IntoView {
    let vm: Vm = StoredValue::new_local(vm);
    #[cfg(target_arch = "wasm32")]
    follow_focus(vm);
    // The window title is the page's, in its language (the shell leaves `<title>` to the page).
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| document().set_title(&word(vm, "share-page-title")));
    let blocked = move || vm.with_value(|v| v.blocked());
    view! {
        <p class="share-back-row">
            <a class="share-back" href=vm.with_value(|v| v.back_href())>{move || word(vm, "share-back")}</a>
        </p>
        <h1 id="sharing-heading" tabindex="-1">{move || vm.with_value(|v| v.heading())}</h1>
        <p class="share-intro">{move || word(vm, "share-intro")}</p>
        <p class="share-intro">{move || vm.with_value(|v| v.retention())}</p>
        <Notice tone=NoticeTone::Warning attr:id="sharing-blocked" attr:hidden=move || blocked().is_none()>{blocked}</Notice>
        <button
            type="button"
            id="sharing-create"
            class="btn btn--primary sharing-create"
            aria-describedby="sharing-blocked"
            // Waits without leaving the tab order (`aria-disabled`, not `disabled`): focus stays on it while the server
            // answers and after a refusal, and the reason it waits is its description.
            aria-disabled=move || {
                if vm.with_value(|v| v.busy() || v.blocked().is_some() || v.account() == Account::Unknown) { "true" } else { "false" }
            }
            on:click=move |_| vm.with_value(|v| v.create())
        >
            {move || word(vm, "share-create")}
        </button>
        {move || {
            let outcome = vm.with_value(|v| v.outcome());
            let (error, none) = (outcome.as_ref().is_some_and(|(_, e)| *e), outcome.is_none());
            // Drawn as the shared notice, without its role: the view-model announces the outcome when it happens.
            view! {
                <p id="sharing-outcome" class="notice" class=("notice--warning", error) hidden=none>
                    {outcome.map(|(text, _)| text)}
                </p>
            }
        }}
        <h2 id="sharing-links-heading">{move || word(vm, "share-links-heading")}</h2>
        {move || {
            let rows = vm.with_value(|v| v.links());
            if rows.is_empty() {
                view! { <EmptyState><p>{move || word(vm, "share-links-empty")}</p></EmptyState> }.into_any()
            } else {
                view! {
                    <RecordList attr:aria-labelledby="sharing-links-heading">
                        {rows.into_iter().map(|row| link_view(vm, row)).collect_view()}
                    </RecordList>
                }
                    .into_any()
            }
        }}
    }
}

/// The page while it opens a link, and why it could not.
#[component]
pub fn OpenView(vm: Rc<OpenVm>) -> impl IntoView {
    let vm = StoredValue::new_local(vm);
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| document().set_title(&vm.with_value(|v| v.word("share-page-title"))));
    // effects run after the view is drawn, so the link is there
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        use leptos::wasm_bindgen::JsCast;
        if let Some(link) = vm.with_value(|v| v.focus_target()).and_then(|id| document().get_element_by_id(id))
            && let Ok(link) = link.dyn_into::<leptos::web_sys::HtmlElement>()
        {
            let _ = link.focus();
        }
    });
    let failed = move || matches!(vm.with_value(|v| v.state()), Opening::Failed(_));
    let working = move || matches!(vm.with_value(|v| v.state()), Opening::Working);
    view! {
        <h1 id="sharing-heading" tabindex="-1">{move || vm.with_value(|v| v.word("share-open-heading"))}</h1>
        // The loader is the status while it works; the alert is one node for the page's life.
        {move || working().then(|| view! { <Loader label=vm.with_value(|v| v.message())/> })}
        // Announced by the view-model when the copy is kept.
        {move || {
            vm.with_value(|v| v.copy_href())
                .map(|href| {
                    view! {
                        <Notice tone=NoticeTone::Warning attr:id="sharing-open-lost">{move || vm.with_value(|v| v.message())}</Notice>
                        <p class="share-back-row">
                            <a class="share-back" id="sharing-open-copy" aria-describedby="sharing-open-lost" href=href>{move || vm.with_value(|v| v.word("share-open-continue"))}</a>
                        </p>
                    }
                })
        }}
        <Notice tone=NoticeTone::Error attr:id="sharing-open-error" attr:hidden=move || !failed()>
            {move || failed().then(|| vm.with_value(|v| v.message()))}
        </Notice>
        <p class="share-back-row" hidden=move || !failed()>
            <a class="share-back" href="index.html">{move || vm.with_value(|v| v.word("share-open-projects"))}</a>
        </p>
    }
}
