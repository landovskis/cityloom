//! The timeline: it binds to `TimelineVm` and decides nothing.

use std::rc::Rc;

use design_system_cityloom::{Confirm, ConfirmActions, EmptyState, EventItem, EventList, FormField, TextInput};
use leptos::prelude::*;

use crate::timeline::vm::{Comparison, Row, TimelineVm};

type Vm = StoredValue<Rc<TimelineVm>, LocalStorage>;

fn word(vm: Vm, key: &'static str) -> String {
    vm.with_value(|v| v.word(key))
}

/// A word that follows a switch of language.
fn words(vm: Vm, key: &'static str) -> Signal<String> {
    Signal::derive(move || word(vm, key))
}

/// The id of an element of the row of milestone `id` (ids are `m-` and hex digits or `m<n>`, safe in an id).
fn part(what: &str, id: &str) -> String {
    format!("timeline-{what}-{id}")
}

/// Moves focus where the view-model asks, once the page shows it. Effects do not run on the host, so the component
/// tests do not depend on this.
#[cfg(target_arch = "wasm32")]
fn follow_focus(vm: Vm) {
    Effect::new(move |_| {
        use crate::timeline::vm::Focus;
        use wasm_bindgen::JsCast;
        let (_, to) = vm.with_value(|v| v.focus_request());
        let id = match to {
            Focus::None => return,
            Focus::Heading => "timeline-heading".to_string(),
            Focus::CreateField => "timeline-name".to_string(),
            Focus::CompareButton(id) => part("compare", &id),
            Focus::RestoreButton(id) => part("restore", &id),
            Focus::DeleteButton(id) => part("delete", &id),
            Focus::RestoreSafe => "timeline-restore-safe".to_string(),
            Focus::DeleteSafe => "timeline-delete-safe".to_string(),
        };
        if let Some(el) = document().get_element_by_id(&id).and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
            let _ = el.focus();
        }
    });
}

/// What differs between the questions asked in a row: the ids focus and the labels go by, and the button that says yes.
struct Ask {
    question_id: &'static str,
    safe_id: &'static str,
    yes_id: &'static str,
    yes_key: &'static str,
    danger: bool,
}

/// A question asked in a row before something is done: the safe button first, and Escape answers no.
fn question(vm: Vm, ask: Ask, text: fn(&TimelineVm) -> Option<String>, no: fn(&TimelineVm), yes: fn(&TimelineVm) -> bool) -> impl IntoView {
    view! {
        <Confirm labelled_by=ask.question_id on_escape=Callback::new(move |_| vm.with_value(|v| no(v)))>
            <p id=ask.question_id>{move || vm.with_value(|v| text(v))}</p>
            <ConfirmActions>
                <button type="button" id=ask.safe_id class="btn btn--outline" on:click=move |_| vm.with_value(|v| no(v))>
                    {move || word(vm, "timeline-cancel")}
                </button>
                <button type="button" id=ask.yes_id class=if ask.danger { "btn btn--danger" } else { "btn btn--outline" } on:click=move |_| {
                    vm.with_value(|v| yes(v));
                }>
                    {move || word(vm, ask.yes_key)}
                </button>
            </ConfirmActions>
        </Confirm>
    }
}

/// A button of a row, named for its milestone: its visible words first, then the milestone's name.
fn row_button(vm: Vm, id: String, label_key: &'static str, named_key: &'static str, name: String, on_click: impl Fn() + 'static) -> impl IntoView {
    view! {
        <button type="button" class="btn btn--outline" id=id aria-label=move || vm.with_value(|v| v.named(named_key, &name)) on:click=move |_| on_click()>
            {move || word(vm, label_key)}
        </button>
    }
}

/// A milestone set beside the work now: how many places differ, and each one with what about it changed.
fn comparison_view(vm: Vm, c: Comparison) -> impl IntoView {
    let heading_id = part("heading", &c.id);
    let labelled_by = heading_id.clone();
    view! {
        <section class="timeline-compare" aria-labelledby=labelled_by>
            <h3 id=heading_id>{c.heading}</h3>
            <p class="timeline-compare-summary">{c.summary}</p>
            {(!c.rows.is_empty())
                .then(|| {
                    view! {
                        <ul class="timeline-diff">
                            {c
                                .rows
                                .into_iter()
                                .map(|r| {
                                    view! {
                                        <li>
                                            <span class="timeline-diff-how">{r.how}</span>
                                            " "
                                            <span class="timeline-diff-place">{r.label}</span>
                                            {(!r.aspects.is_empty())
                                                .then(|| {
                                                    view! {
                                                        <ul class="timeline-aspects">
                                                            {r.aspects.into_iter().map(|a| view! { <li>{a}</li> }).collect_view()}
                                                        </ul>
                                                    }
                                                })}
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                })}
            <button type="button" class="btn btn--outline" on:click=move |_| vm.with_value(|v| v.close_compare())>
                {move || word(vm, "timeline-compare-close")}
            </button>
        </section>
    }
}

/// One milestone: when it was saved, its name, by whom, what it holds, and what can be done with it.
fn row_view(vm: Vm, row: Row) -> impl IntoView {
    let name_id = part("name", &row.id);
    // Named by what tells it from the others: its name, when it was saved and by whom.
    let named = [&row.name, &row.when, &row.author].into_iter().filter(|part| !part.is_empty()).cloned().collect::<Vec<_>>().join(", ");
    let (compare_id, restore_id, delete_id) = (row.id.clone(), row.id.clone(), row.id.clone());
    let (here_compare, here_restore, here_delete) = (row.id.clone(), row.id.clone(), row.id.clone());
    view! {
        <EventItem date=row.when.clone() datetime=row.stamp.clone() attr:aria-label=named>
            <h3 class="timeline-name" id=name_id>{row.name.clone()}</h3>
            {row.auto.then(|| view! { <p class="timeline-auto">{move || vm.with_value(|v| v.auto_label())}</p> })}
            <p class="timeline-meta">
                {(!row.author.is_empty()).then(|| view! { <span class="timeline-author">{row.author.clone()}</span> })}
                <span class="timeline-version">{row.version.clone()}</span>
            </p>
            <p class="timeline-summary">{row.summary.clone()}</p>
            {row.made_under.clone().map(|text| view! { <p class="timeline-made-under">{text}</p> })}
            <div class="timeline-buttons">
                {row_button(vm, part("compare", &row.id), "timeline-compare", "timeline-compare-named", row.name.clone(), move || {
                    vm.with_value(|v| v.compare(&compare_id));
                })}
                {row_button(vm, part("restore", &row.id), "timeline-restore", "timeline-restore-named", row.name.clone(), move || {
                    vm.with_value(|v| v.ask_restore(&restore_id))
                })}
                {row_button(vm, part("delete", &row.id), "timeline-delete", "timeline-delete-named", row.name.clone(), move || {
                    vm.with_value(|v| v.ask_delete(&delete_id))
                })}
            </div>
            {move || {
                (vm.with_value(|v| v.comparing()).as_deref() == Some(here_compare.as_str()))
                    .then(|| vm.with_value(|v| v.comparison()))
                    .flatten()
                    .map(|c| comparison_view(vm, c))
            }}
            {move || {
                (vm.with_value(|v| v.restoring()).as_deref() == Some(here_restore.as_str()))
                    .then(|| {
                        let ask = Ask {
                            question_id: "timeline-restore-question",
                            safe_id: "timeline-restore-safe",
                            yes_id: "timeline-restore-yes",
                            yes_key: "timeline-restore-yes",
                            danger: false,
                        };
                        question(vm, ask, TimelineVm::restore_question, TimelineVm::cancel_restore, TimelineVm::confirm_restore)
                    })
            }}
            {move || {
                (vm.with_value(|v| v.deleting()).as_deref() == Some(here_delete.as_str()))
                    .then(|| {
                        let ask = Ask {
                            question_id: "timeline-delete-question",
                            safe_id: "timeline-delete-safe",
                            yes_id: "timeline-delete-yes",
                            yes_key: "timeline-delete-yes",
                            danger: true,
                        };
                        question(vm, ask, TimelineVm::delete_question, TimelineVm::cancel_delete, TimelineVm::confirm_delete)
                    })
            }}
        </EventItem>
    }
}

/// The form that saves the work now as a milestone.
fn create_form(vm: Vm) -> impl IntoView {
    let field = NodeRef::<leptos::html::Input>::new();
    let error = Signal::derive(move || vm.with_value(|v| v.create_error()));
    view! {
        <form
            class="timeline-create"
            aria-labelledby="timeline-create-heading"
            on:submit=move |ev| {
                ev.prevent_default();
                let Some(input) = field.get() else { return };
                if vm.with_value(|v| v.create(&input.value())) {
                    input.set_value("");
                }
            }
        >
            <h2 id="timeline-create-heading">{move || word(vm, "timeline-create-heading")}</h2>
            <FormField id="timeline-name" label=words(vm, "timeline-create-name") hint=words(vm, "timeline-create-hint") error=error>
                <TextInput {..} node_ref=field autocomplete="off"/>
            </FormField>
            <button type="submit" class="btn btn--primary timeline-create-go">{move || word(vm, "timeline-create-submit")}</button>
        </form>
    }
}

/// The page's heading, the milestones oldest first, and the form that saves one.
#[component]
pub fn TimelineView(vm: Rc<TimelineVm>) -> impl IntoView {
    let vm: Vm = StoredValue::new_local(vm);
    #[cfg(target_arch = "wasm32")]
    follow_focus(vm);
    // The window title is the page's, in its language (the shell leaves `<title>` to the page).
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| document().set_title(&word(vm, "timeline-page-title")));
    view! {
        <p class="timeline-back-row">
            <a class="timeline-back" href=vm.with_value(|v| v.back_href())>{move || word(vm, "timeline-back")}</a>
        </p>
        <h1 id="timeline-heading" tabindex="-1">{move || vm.with_value(|v| v.heading())}</h1>
        {create_form(vm)}
        {move || {
            let rows = vm.with_value(|v| v.rows());
            if rows.is_empty() {
                view! { <EmptyState><p>{move || word(vm, "timeline-empty")}</p></EmptyState> }.into_any()
            } else {
                view! {
                    <h2 id="timeline-list-heading">{move || word(vm, "timeline-list-heading")}</h2>
                    <EventList attr:aria-labelledby="timeline-list-heading">
                        {rows.into_iter().map(|row| row_view(vm, row)).collect_view()}
                    </EventList>
                }
                    .into_any()
            }
        }}
    }
}
