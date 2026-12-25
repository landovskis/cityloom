//! The list of projects: it binds to `ProjectsVm` and decides nothing.

use std::rc::Rc;

use cityloom_ui::{ComboEvents, ComboWords, Combobox};
use design_system_cityloom::{Confirm, ConfirmActions, EmptyState, FormField, Notice, NoticeTone, RecordList, TextInput};
use leptos::prelude::*;

use crate::project::vm::{Next, ProjectsVm, Row, Streets};

type Vm = StoredValue<Rc<ProjectsVm>, LocalStorage>;

fn word(vm: Vm, key: &'static str) -> String {
    vm.with_value(|v| v.word(key))
}

/// A word that follows a switch of language.
fn words(vm: Vm, key: &'static str) -> Signal<String> {
    Signal::derive(move || word(vm, key))
}

/// The id of an element of the row of project `id` (project ids are `a-z`, `0-9` and `-`, safe in an id).
fn part(what: &str, id: &str) -> String {
    format!("project-{what}-{id}")
}

/// Moves focus where the view-model asks, once the page shows it: the effect runs after the view has been updated by
/// the same change. Effects do not run on the host, so the component tests do not depend on this.
#[cfg(target_arch = "wasm32")]
fn follow_focus(vm: Vm) {
    Effect::new(move |_| {
        use crate::project::vm::Focus;
        use wasm_bindgen::JsCast;
        let (_, to) = vm.with_value(|v| v.focus_request());
        let id = match to {
            Focus::None => return,
            Focus::Heading => "projects-heading".to_string(),
            Focus::CreateField => "project-name".to_string(),
            Focus::RenameField => "project-rename-field".to_string(),
            Focus::RenameButton(id) => part("rename", &id),
            Focus::DeleteButton(id) => part("delete", &id),
            Focus::DeleteSafe => "project-delete-safe".to_string(),
            Focus::PlaceField => "project-place".to_string(),
            Focus::NameLink(id) => part("name", &id),
        };
        if let Some(el) = document().get_element_by_id(&id).and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
            let _ = el.focus();
        }
    });
}

/// The form that renames project `id`, in its row.
fn rename_form(vm: Vm, row: Row) -> impl IntoView {
    let field = NodeRef::<leptos::html::Input>::new();
    let (id, label, kept) = (row.id.clone(), row.name.clone(), row.name.clone());
    let error = Signal::derive(move || vm.with_value(|v| v.rename_error()));
    view! {
        <form
            class="project-rename"
            aria-label=move || vm.with_value(|v| v.named("project-rename-named", &label))
            on:submit=move |ev| {
                ev.prevent_default();
                let name = field.get().map(|f| f.value()).unwrap_or_default();
                vm.with_value(|v| v.rename(&id, &name));
            }
            on:keydown=move |e| {
                if e.key() == "Escape" {
                    e.stop_propagation();
                    vm.with_value(|v| v.cancel_rename());
                }
            }
        >
            <FormField id="project-rename-field" label=words(vm, "project-create-name") error=error>
                <TextInput {..} node_ref=field autocomplete="off" value=kept.clone()/>
            </FormField>
            <div class="project-buttons">
                <button type="submit" class="btn btn--outline">{move || word(vm, "project-rename-save")}</button>
                <button type="button" class="btn btn--outline" on:click=move |_| vm.with_value(|v| v.cancel_rename())>
                    {move || word(vm, "project-cancel")}
                </button>
            </div>
        </form>
    }
}

/// The question asked in a row before its project is deleted.
fn delete_question(vm: Vm) -> impl IntoView {
    view! {
        <Confirm labelled_by="project-delete-question" on_escape=Callback::new(move |_| vm.with_value(|v| v.cancel_delete()))>
            <p id="project-delete-question">{move || vm.with_value(|v| v.delete_question())}</p>
            // One status node for the question's life: what happens while its share links are deleted.
            <p id="project-delete-status" role="status">
                {move || vm.with_value(|v| v.ending_status())}
            </p>
            <p class="project-error" hidden=move || vm.with_value(|v| v.delete_error()).is_none()>
                {move || vm.with_value(|v| v.delete_error())}
            </p>
            <ConfirmActions>
                // While the project's share links are deleted, both wait without leaving the tab order.
                <button
                    type="button"
                    id="project-delete-safe"
                    class="btn btn--outline"
                    aria-disabled=move || if vm.with_value(|v| v.ending()) { "true" } else { "false" }
                    on:click=move |_| vm.with_value(|v| v.cancel_delete())
                >
                    {move || word(vm, "project-cancel")}
                </button>
                <button
                    type="button"
                    id="project-delete-yes"
                    class="btn btn--danger"
                    aria-disabled=move || if vm.with_value(|v| v.ending()) { "true" } else { "false" }
                    on:click=move |_| {
                        vm.with_value(|v| v.confirm_delete());
                    }
                >
                    {move || word(vm, "project-delete-yes")}
                </button>
                // Once the project's share links could not be ended from here, it can be deleted without them.
                {move || {
                    vm.with_value(|v| v.can_delete_anyway())
                        .then(|| {
                            view! {
                                <button
                                    type="button"
                                    id="project-delete-anyway"
                                    class="btn btn--danger"
                                    on:click=move |_| {
                                        vm.with_value(|v| v.delete_anyway());
                                    }
                                >
                                    {move || word(vm, "project-delete-anyway")}
                                </button>
                            }
                        })
                }}
            </ConfirmActions>
        </Confirm>
    }
}

/// Where the streets of a row's place stand: the wait in a status that lasts as long as the row, or why they could not
/// be had (announced by the view-model, so only shown here) and what can be done about it.
fn streets_view(vm: Vm, id: String) -> impl IntoView {
    let asked = id.clone();
    let streets = Memo::new(move |_| vm.with_value(|v| v.streets(&asked)));
    view! {
        <p class="project-streets-status" role="status">
            {move || (streets.get() == Streets::Getting).then(|| word(vm, "project-streets-getting"))}
        </p>
        {move || match streets.get() {
            Streets::Failed { why, next } => {
                let refused = id.clone();
                Some(view! {
                    <p class="project-error">{why}</p>
                    {move || vm.with_value(|v| v.use_error(&refused)).map(|why| view! { <p class="project-error">{why}</p> })}
                    {streets_offer(vm, &id, &next)}
                })
            }
            Streets::Getting | Streets::Settled => None,
        }}
    }
}

/// The button that does what can be done about streets that could not be had, named by its words and the project's name.
fn streets_offer(vm: Vm, id: &str, next: &Next) -> Option<impl IntoView + use<>> {
    let (what, label): (_, &'static str) = match next {
        Next::Retry => ("retry", "project-streets-retry"),
        Next::UseCurrent(_) => ("current", "project-streets-current"),
        Next::Never => return None,
    };
    let (button, name, id) = (part(what, id), part("name", id), id.to_string());
    let retry = *next == Next::Retry;
    Some(view! {
        <button
            type="button"
            class="btn btn--outline project-streets-offer"
            id=button.clone()
            aria-labelledby=format!("{button} {name}")
            on:click=move |_| vm.with_value(|v| if retry { v.get_streets(&id) } else { v.use_current(&id) })
        >
            {move || word(vm, label)}
        </button>
    })
}

/// One project: its name, which opens it, its area and when it changed, and what can be done to it.
fn row_view(vm: Vm, row: Row) -> impl IntoView {
    let (name_id, area_id) = (part("name", &row.id), part("area", &row.id));
    let named_by = format!("{name_id} {area_id}");
    let href = vm.with_value(|v| v.href(&row.id));
    let timeline_href = vm.with_value(|v| v.timeline_href(&row.id));
    let timeline_label = row.name.clone();
    let share_href = vm.with_value(|v| v.share_href(&row.id));
    let share_label = row.name.clone();
    let (open_id, rename_id, delete_id) = (row.id.clone(), row.id.clone(), row.id.clone());
    let (here_rename, here_delete) = (row.id.clone(), row.id.clone());
    let (rename_label, delete_label) = (row.name.clone(), row.name.clone());
    let form_row = row.clone();
    // A shared list row (`Record`) in its markup, not the component: the name has an id, which names the row, and a click
    // on it goes through the view-model.
    view! {
        <li class="record" aria-labelledby=named_by>
            <div class="record__main">
            <a
                class="record__title"
                id=name_id
                href=href
                on:click=move |ev| {
                    // A click that asks for a new tab or window is the browser's to follow.
                    if ev.button() == 0 && !(ev.ctrl_key() || ev.meta_key() || ev.shift_key() || ev.alt_key()) {
                        ev.prevent_default();
                        vm.with_value(|v| v.open(&open_id));
                    }
                }
            >
                {row.name.clone()}
            </a>
            <p class="record__detail">
                <span class="project-area-label">{move || word(vm, "project-place")}</span>
                " "
                <span id=area_id>{row.area_label.clone()}</span>
                {(!row.changed.is_empty()).then(|| view! { <span class="project-changed">{row.changed.clone()}</span> })}
            </p>
            {streets_view(vm, row.id.clone())}
            </div>
            <div class="record__actions">
                <a
                    class="btn btn--outline"
                    id=part("timeline", &row.id)
                    href=timeline_href
                    aria-label=move || vm.with_value(|v| v.named("project-timeline-named", &timeline_label))
                >
                    {move || word(vm, "project-timeline")}
                </a>
                <a
                    class="btn btn--outline"
                    id=part("share", &row.id)
                    href=share_href
                    aria-label=move || vm.with_value(|v| v.named("project-share-named", &share_label))
                >
                    {move || word(vm, "project-share")}
                </a>
                <button
                    type="button"
                    class="btn btn--outline"
                    id=part("rename", &row.id)
                    aria-disabled=move || if vm.with_value(|v| v.ending()) { "true" } else { "false" }
                    aria-label=move || vm.with_value(|v| v.named("project-rename-named", &rename_label))
                    on:click=move |_| vm.with_value(|v| v.start_rename(&rename_id))
                >
                    {move || word(vm, "project-rename")}
                </button>
                <button
                    type="button"
                    class="btn btn--outline"
                    id=part("delete", &row.id)
                    aria-disabled=move || if vm.with_value(|v| v.ending()) { "true" } else { "false" }
                    aria-label=move || vm.with_value(|v| v.named("project-delete-named", &delete_label))
                    on:click=move |_| vm.with_value(|v| v.ask_delete(&delete_id))
                >
                    {move || word(vm, "project-delete")}
                </button>
            </div>
            {move || (vm.with_value(|v| v.renaming()).as_deref() == Some(here_rename.as_str()))
                .then(|| view! { <div class="record__more">{rename_form(vm, form_row.clone())}</div> })}
            {move || (vm.with_value(|v| v.deleting()).is_some_and(|r| r.id == here_delete))
                .then(|| view! { <div class="record__more">{delete_question(vm)}</div> })}
        </li>
    }
}

/// The form that makes a new project: its name and the town or city it is made in, which is fixed then.
fn create_form(vm: Vm) -> impl IntoView {
    let field = NodeRef::<leptos::html::Input>::new();
    let error = Signal::derive(move || vm.with_value(|v| v.create_error()));
    view! {
        <form
            class="project-create"
            aria-labelledby="project-create-heading"
            on:submit=move |ev| {
                ev.prevent_default();
                let Some(input) = field.get() else { return };
                if vm.with_value(|v| v.create(&input.value())) {
                    input.set_value("");
                }
            }
        >
            <h2 id="project-create-heading">{move || word(vm, "project-create-heading")}</h2>
            <FormField id="project-name" label=words(vm, "project-create-name") error=error>
                <TextInput {..} node_ref=field autocomplete="off"/>
            </FormField>
            <Combobox
                id="project-place"
                words=ComboWords {
                    label: words(vm, "project-place"),
                    hint: words(vm, "project-place-hint"),
                    error: Signal::derive(move || vm.with_value(|v| v.place_error())),
                }
                text=Signal::derive(move || vm.with_value(|v| v.place_text()))
                options=Signal::derive(move || vm.with_value(|v| v.place_options()))
                status=Signal::derive(move || vm.with_value(|v| v.place_status()))
                events=ComboEvents {
                    on_input: Callback::new(move |text: String| vm.with_value(|v| v.type_place(&text))),
                    on_pick: Callback::new(move |id: String| vm.with_value(|v| v.pick_place(&id))),
                    on_open: Callback::new(move |()| vm.with_value(|v| v.open_places())),
                }
            />
            <button type="submit" class="btn btn--primary project-create-go">{move || word(vm, "project-create-submit")}</button>
        </form>
    }
}

/// The list of projects with its heading, the notice of a project that is gone, and the form to make one.
#[component]
pub fn ProjectsView(vm: Rc<ProjectsVm>) -> impl IntoView {
    let vm: Vm = StoredValue::new_local(vm);
    #[cfg(target_arch = "wasm32")]
    follow_focus(vm);
    // The window title is the page's, in its language (the shell leaves `<title>` to the page).
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| document().set_title(&word(vm, "project-page-title")));
    view! {
        <h1 id="projects-heading" tabindex="-1">{move || word(vm, "project-list-heading")}</h1>
        // One status for the page's life: its words follow a switch of language and it empties once the person acts.
        <Notice tone=NoticeTone::Warning attr:id="project-notice" attr:hidden=move || vm.with_value(|v| v.notice()).is_none()>
            {move || vm.with_value(|v| v.notice())}
        </Notice>
        {move || {
            let rows = vm.with_value(|v| v.rows());
            if rows.is_empty() {
                view! { <EmptyState><p>{move || word(vm, "project-empty")}</p></EmptyState> }.into_any()
            } else {
                view! { <RecordList>{rows.into_iter().map(|row| row_view(vm, row)).collect_view()}</RecordList> }.into_any()
            }
        }}
        {create_form(vm)}
    }
}
