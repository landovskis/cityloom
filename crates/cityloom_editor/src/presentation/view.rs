//! The presentation panel: it binds to `PanelVm` and decides nothing.

use std::rc::Rc;

use cityloom_ui::Section;
use design_system_cityloom::{FormField, Notice, NoticeTone, Select, TextInput};
use leptos::prelude::*;

use crate::presentation::model::{MAX_LINE_CHARS, MAX_TITLE_CHARS};
use crate::presentation::vm::{PanelVm, StepRow};
use crate::shared::focus::after_press;
use crate::shared::locked::locked;

type Vm = StoredValue<Rc<PanelVm>, LocalStorage>;

fn word(vm: Vm, key: &'static str) -> String {
    vm.with_value(|v| v.word(key))
}

/// A word that follows a switch of language.
fn words(vm: Vm, key: &'static str) -> Signal<String> {
    Signal::derive(move || word(vm, key))
}

/// The value of the element a change came from: an input's or a select's.
#[cfg(target_arch = "wasm32")]
fn value_of(ev: &leptos::ev::Event) -> String {
    use leptos::wasm_bindgen::JsCast;
    let Some(target) = ev.target() else { return String::new() };
    target
        .dyn_ref::<leptos::web_sys::HtmlInputElement>()
        .map(|i| i.value())
        .or_else(|| target.dyn_ref::<leptos::web_sys::HtmlSelectElement>().map(|s| s.value()))
        .unwrap_or_default()
}

/// Sets the value of the element a change came from, so a refused or trimmed entry shows what is kept.
#[cfg(target_arch = "wasm32")]
fn show_value(ev: &leptos::ev::Event, value: &str) {
    use leptos::wasm_bindgen::JsCast;
    let Some(target) = ev.target() else { return };
    if let Some(input) = target.dyn_ref::<leptos::web_sys::HtmlInputElement>() {
        input.set_value(value);
    } else if let Some(select) = target.dyn_ref::<leptos::web_sys::HtmlSelectElement>() {
        select.set_value(value);
    }
}

/// A field or list was changed: `set` is asked to take the value, then the element shows what `kept` holds. Nothing
/// happens on the host, where nothing is changed by hand.
fn changed(ev: leptos::ev::Event, set: impl FnOnce(&str), kept: impl FnOnce() -> String) {
    #[cfg(target_arch = "wasm32")]
    {
        set(&value_of(&ev));
        show_value(&ev, &kept());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (ev, set, kept);
}

/// The presentation's language, which its words are in.
fn presentation_language(vm: Vm) -> Signal<&'static str> {
    Signal::from(Memo::new(move |_| vm.with_value(|v| v.language())))
}

/// A text field kept when the person is done with it (`change`), so typing is never redrawn under them. `value` must
/// notify only when it changes (a `Memo`): each notification sets the field's value, over what is being typed, and a
/// sync refreshes the panel whatever it brought.
fn field(
    vm: Vm,
    id: String,
    label: Signal<String>,
    value: Signal<String>,
    lang: Signal<&'static str>,
    max: usize,
    set: impl Fn(&PanelVm, &str) + 'static + Send + Sync + Clone,
) -> impl IntoView {
    view! {
        <FormField id=id label=label>
            <TextInput
                {..}
                autocomplete="off"
                maxlength=max.to_string()
                lang=move || lang.get()
                prop:value=move || value.get()
                on:change={
                    let set = set.clone();
                    move |ev| changed(ev, |typed| vm.with_value(|v| set(v, typed)), || value.get_untracked())
                }
            />
        </FormField>
    }
}

fn settings(vm: Vm) -> impl IntoView {
    let own = move |get: fn(&PanelVm) -> String| Signal::from(Memo::new(move |_| vm.with_value(|v| get(v))));
    let language = presentation_language(vm);
    let after = Signal::derive(move || vm.with_value(|v| v.after().unwrap_or_default()));
    let controls = view! {
        {field(vm, "presentation-title".into(), words(vm, "presentation-title"), own(PanelVm::title), language, MAX_TITLE_CHARS, |v, t| {
            v.set_title(t);
        })}
        {field(vm, "presentation-presenter".into(), words(vm, "presentation-presenter"), own(PanelVm::presenter), language, MAX_TITLE_CHARS, |v, t| {
            v.set_presenter(t);
        })}
        {field(vm, "presentation-closing".into(), words(vm, "presentation-closing"), own(PanelVm::closing), language, MAX_LINE_CHARS, |v, t| {
            v.set_closing(t);
        })}
        <FormField id="presentation-language" label=words(vm, "presentation-language")>
            <Select
                {..}
                on:change=move |ev| changed(ev, |code| vm.with_value(|v| {
                    v.set_language(code);
                }), || language.get_untracked().to_string())
            >
                {[("en", "presentation-language-en"), ("fr", "presentation-language-fr")]
                    .into_iter()
                    .map(|(code, key)| {
                        view! {
                            <option value=code lang=code selected=move || language.get() == code prop:selected=move || language.get() == code>
                                {move || word(vm, key)}
                            </option>
                        }
                    })
                    .collect_view()}
            </Select>
        </FormField>
        <FormField id="presentation-after" label=words(vm, "presentation-after")>
            <Select
                {..}
                on:change=move |ev| changed(ev, |name| vm.with_value(|v| {
                    v.set_after(Some(name));
                }), || after.get_untracked())
            >
                <option value="" prop:selected=move || after.get().is_empty()>
                    {move || word(vm, "presentation-after-baseline")}
                </option>
                {move || {
                    vm.with_value(|v| v.after_choices())
                        .into_iter()
                        .map(|name| {
                            let (value, here) = (name.clone(), name.clone());
                            view! {
                                <option value=value selected={let here = here.clone(); move || after.get() == here} prop:selected=move || after.get() == here>
                                    {name}
                                </option>
                            }
                        })
                        .collect_view()
                }}
            </Select>
        </FormField>
    };
    view! {
        <Section id="presentation-settings-heading" heading=words(vm, "presentation-settings") labelled=true>
            {locked(vm.with_value(|v| v.read_only()), controls)}
        </Section>
    }
}

/// The id of the element `what` of the step `id`: a field or a button.
fn step_element(what: &str, id: &str) -> String {
    format!("presentation-{what}-{id}")
}

/// The heading of the list takes the focus when the last step is removed; it can be focused only then.
fn focus_heading() {
    #[cfg(target_arch = "wasm32")]
    if let Some(el) = document().get_element_by_id("presentation-list-heading") {
        let _ = el.set_attribute("tabindex", "-1");
    }
    after_press("presentation-list-heading");
}

/// A button of a step, named for it: its visible words first, then the step's number and place.
fn button(
    vm: Vm,
    id: String,
    (label_key, named_key): (&'static str, &'static str),
    danger: bool,
    row: Signal<Option<StepRow>>,
    edge: Signal<bool>,
    press: impl Fn(&PanelVm, &str) + 'static,
) -> impl IntoView {
    let name = move || row.get().map(|r| vm.with_value(|v| v.named(named_key, r.index, &r.place_name)));
    view! {
        <button
            type="button"
            class=if danger { "btn btn--outline danger" } else { "btn btn--outline" }
            id=id
            aria-label=name
            aria-disabled=move || edge.get().then_some("true")
            on:click=move |_| {
                if let Some(r) = row.get_untracked() {
                    vm.with_value(|v| press(v, &r.id));
                }
            }
        >
            {move || word(vm, label_key)}
        </button>
    }
}

/// One step: its place, the person's title and line, and what moves or removes it.
fn step(vm: Vm, id: String, steps: Memo<Vec<StepRow>>) -> impl IntoView {
    let own = id.clone();
    let row: Signal<Option<StepRow>> = Signal::from(Memo::new(move |_| steps.get().into_iter().find(|r| r.id == own)));
    let part = move |get: fn(&StepRow) -> String| Signal::from(Memo::new(move |_| row.get().map(|r| get(&r)).unwrap_or_default()));
    let label = move |key: &'static str| Signal::derive(move || row.get().map(|r| vm.with_value(|v| v.named(key, r.index, &r.place_name))).unwrap_or_default());
    let name = move || row.get().map(|r| vm.with_value(|v| v.place_text(&r.place_name)));
    let (up_id, down_id, remove_id) = (step_element("up", &id), step_element("down", &id), step_element("remove", &id));
    let first = Signal::derive(move || row.get().is_some_and(|r| r.index == 0));
    let last = Signal::derive(move || row.get().is_some_and(|r| r.index + 1 == steps.get().len()));
    let never = Signal::derive(|| false);
    let language = presentation_language(vm);
    let (up_focus, down_focus) = (up_id.clone(), down_id.clone());
    let controls = view! {
        {field(vm, step_element("step-title", &id), label("presentation-step-title"), part(|r| r.title.clone()), language, MAX_TITLE_CHARS, move |v, t| {
            if let Some(r) = row.get_untracked() {
                v.set_step_title(&r.id, t);
            }
        })}
        {field(vm, step_element("step-line", &id), label("presentation-step-line"), part(|r| r.line.clone()), language, MAX_LINE_CHARS, move |v, t| {
            if let Some(r) = row.get_untracked() {
                v.set_step_line(&r.id, t);
            }
        })}
        <div class="presentation-buttons">
            {button(vm, up_id, ("presentation-move-up", "presentation-move-up-named"), false, row, first, move |v, id| {
                // asked before the list is redrawn, which moves the pressed button and drops its focus
                after_press(up_focus.clone());
                v.move_up(id);
            })}
            {button(vm, down_id, ("presentation-move-down", "presentation-move-down-named"), false, row, last, move |v, id| {
                after_press(down_focus.clone());
                v.move_down(id);
            })}
            {button(vm, remove_id, ("presentation-remove", "presentation-remove-named"), true, row, never, move |v, id| {
                match v.remove(id) {
                    Some(Some(next)) => after_press(step_element("remove", &next)),
                    Some(None) => focus_heading(),
                    None => {}
                }
            })}
        </div>
    };
    view! {
        <li class="presentation-step">
            <h4 class="presentation-place">{name}</h4>
            {move || {
                row.get()
                    .filter(|r| r.gone)
                    .map(|_| view! { <p class="hint presentation-gone">{move || word(vm, "presentation-step-gone")}</p> })
            }}
            {move || {
                row.get()
                    .filter(|r| r.lacks_scenario)
                    .map(|_| view! { <p class="hint presentation-lacks">{move || vm.with_value(|v| v.lacks_text())}</p> })
            }}
            {locked(vm.with_value(|v| v.read_only()), controls)}
        </li>
    }
}

fn places(vm: Vm) -> impl IntoView {
    let steps = Memo::new(move |_| vm.with_value(|v| v.steps()));
    let empty = Memo::new(move |_| steps.get().is_empty());
    let notice = move |get: fn(&PanelVm) -> Option<String>, class: &'static str, tone: NoticeTone| {
        let text = Memo::new(move |_| vm.with_value(|v| get(v)));
        move || {
            text.get().map(|_| {
                view! {
                    <div class=class>
                        <Notice tone=tone>{move || text.get()}</Notice>
                    </div>
                }
            })
        }
    };
    view! {
        <Section id="presentation-list-heading" heading=words(vm, "presentation-places") labelled=true>
            {notice(PanelVm::long_notice, "presentation-long", NoticeTone::Warning)}
            {notice(PanelVm::gone_notice, "presentation-gone-notice", NoticeTone::Warning)}
            {notice(PanelVm::lacking_notice, "presentation-lacking-notice", NoticeTone::Info)}
            {move || empty.get().then(|| view! { <p class="hint">{move || word(vm, "presentation-empty")}</p> })}
            <ol class="presentation-steps" role="list" aria-labelledby="presentation-list-heading">
                <For each=move || steps.get() key=|r| r.id.clone() children=move |r| step(vm, r.id, steps)/>
            </ol>
        </Section>
    }
}

/// The presentation's words and its places, once the panel's level has been shown.
#[component]
pub fn PresentationView(vm: Rc<PanelVm>) -> impl IntoView {
    let vm: Vm = StoredValue::new_local(vm);
    let seen = Memo::new(move |_| vm.with_value(|v| v.seen()));
    move || {
        seen.get().then(|| {
            view! {
                {move || vm.with_value(|v| v.unusable_notice()).map(|text| view! { <Notice tone=NoticeTone::Error>{text}</Notice> })}
                {move || vm.with_value(|v| v.damaged_notice()).map(|text| view! { <Notice tone=NoticeTone::Warning>{text}</Notice> })}
                {settings(vm)}
                {places(vm)}
            }
        })
    }
}
