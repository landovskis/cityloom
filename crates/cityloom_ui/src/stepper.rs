//! A value between two buttons that step it, and the number field that usually is that value.

use leptos::prelude::*;
use web_sys::{HtmlInputElement, KeyboardEvent};

use crate::keys::{FieldEnd, field_end, step_key};

/// One of the two buttons of a [`Stepper`]. A signal of its words is one with no id and no end.
#[derive(Clone)]
pub struct StepButton {
    /// What the button says it does.
    pub label: Signal<String>,
    pub id: Option<String>,
    /// Whether the value is at its end: the button is said to be disabled and steps nothing.
    pub off: Option<Signal<bool>>,
}

impl From<Signal<String>> for StepButton {
    fn from(label: Signal<String>) -> Self {
        StepButton { label, id: None, off: None }
    }
}

impl StepButton {
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn off(mut self, off: Signal<bool>) -> Self {
        self.off = Some(off);
        self
    }
}

/// A button that steps down, the value (`children`), a button that steps up.
#[component]
pub fn Stepper(
    #[prop(into)] less: StepButton,
    #[prop(into)] more: StepButton,
    /// Told -1 or 1.
    on_step: Callback<i32>,
    /// The id of the heading that names it: it is then a group.
    #[prop(optional, into)]
    group: Option<String>,
    children: Children,
) -> impl IntoView {
    let StepButton { label: less, id: less_id, off: less_off } = less;
    let StepButton { label: more, id: more_id, off: more_off } = more;
    let is = |off: Option<Signal<bool>>| off.is_some_and(|off| off.get());
    let step = move |dir: i32, off: Option<Signal<bool>>| {
        if !off.is_some_and(|off| off.get_untracked()) {
            on_step.run(dir);
        }
    };
    let role = group.is_some().then_some("group");
    view! {
        <div class="stepper" role=role aria-labelledby=group>
            <button
                type="button"
                class="btn btn--outline btn--icon"
                id=less_id
                aria-label=move || less.get()
                aria-disabled=move || is(less_off).then_some("true")
                on:click=move |_| step(-1, less_off)
            >
                <svg viewBox="0 0 14 14" aria-hidden="true"><path d="M3 7h8"/></svg>
            </button>
            {children()}
            <button
                type="button"
                class="btn btn--outline btn--icon"
                id=more_id
                aria-label=move || more.get()
                aria-disabled=move || is(more_off).then_some("true")
                on:click=move |_| step(1, more_off)
            >
                <svg viewBox="0 0 14 14" aria-hidden="true"><path d="M3 7h8M7 3v8"/></svg>
            </button>
        </div>
    }
}

/// The unit written after a [`NumberField`]. A signal of its word is one never marked as long.
#[derive(Clone, Copy)]
pub struct Unit {
    pub word: Signal<String>,
    /// Whether a unit of more than two characters is marked as long.
    pub marks_long: bool,
}

impl From<Signal<String>> for Unit {
    fn from(word: Signal<String>) -> Self {
        Unit { word, marks_long: false }
    }
}

/// What ties a [`NumberField`] to the rest of the page.
#[derive(Clone, Default)]
pub struct FieldNames {
    pub id: Option<String>,
    pub labelled_by: Option<String>,
    pub described_by: Option<Signal<Option<String>>>,
}

impl FieldNames {
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn labelled_by(mut self, id: impl Into<String>) -> Self {
        self.labelled_by = Some(id.into());
        self
    }

    pub fn described_by(mut self, ids: Signal<Option<String>>) -> Self {
        self.described_by = Some(ids);
        self
    }
}

/// A number and its unit. An arrow key steps it; a change is handed to `commit`, which says whether it was taken, and the
/// field then shows `value`. With `on_end`, Enter commits and Escape puts the value back, and either ends the typing,
/// unless what was typed was refused.
#[component]
pub fn NumberField(
    value: Signal<String>,
    #[prop(into)] unit: Unit,
    commit: Callback<String, bool>,
    on_step: Callback<i32>,
    #[prop(default = "decimal")] inputmode: &'static str,
    #[prop(optional)] names: FieldNames,
    #[prop(optional)] on_end: Option<Callback<()>>,
) -> impl IntoView {
    let FieldNames { id, labelled_by, described_by } = names;
    let Unit { word: unit, marks_long } = unit;
    // A field taken off the page while it is typed in may still be told it changed: there is then nothing to ask.
    let commit = move |input: &HtmlInputElement| commit.try_run(input.value()).unwrap_or(false);
    let show = move |input: &HtmlInputElement| {
        if let Some(value) = value.try_get_untracked() {
            input.set_value(&value);
        }
    };
    let on_key = move |e: KeyboardEvent| {
        if let Some(dir) = step_key(&e.key()) {
            e.prevent_default();
            on_step.run(dir);
        } else if let (Some(end), Some(on_end)) = (field_end(&e.key()), on_end) {
            e.prevent_default();
            let input = event_target::<HtmlInputElement>(&e);
            let kept = end == FieldEnd::Commit && commit(&input);
            if !kept {
                show(&input);
            }
            // A refused Enter keeps the focus, with the old value back, so the person can type again.
            if kept || end == FieldEnd::Revert {
                on_end.run(());
            }
        }
    };
    view! {
        <span class="wfield">
            <input
                type="text"
                id=id
                inputmode=inputmode
                autocomplete="off"
                value=move || value.get()
                prop:value=move || value.get()
                aria-labelledby=labelled_by
                aria-describedby=move || described_by.and_then(|d| d.get())
                on:keydown=on_key
                on:change=move |e| {
                    let input = event_target::<HtmlInputElement>(&e);
                    commit(&input);
                    // What the field holds is the value, whether the change was taken or refused.
                    show(&input);
                }
            />
            <span class="unit-tag" class:unit-long=move || marks_long && unit.with(|u| u.chars().count() > 2) aria-hidden="true">{move || unit.get()}</span>
        </span>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{attr, has_class, html, said, tags, word};

    fn nothing() -> Callback<i32> {
        Callback::new(|_| {})
    }

    fn refused() -> Callback<String, bool> {
        Callback::new(|_| false)
    }

    /// A width field that `described_by` describes.
    fn width(described_by: Option<&'static str>) -> String {
        html(move || {
            view! {
                <Stepper less=word("Narrower") more=word("Wider") on_step=nothing()>
                    <NumberField
                        value=word("3.00")
                        unit=word("m")
                        commit=refused()
                        on_step=nothing()
                        names=FieldNames::default().id("width").labelled_by("i-h-width").described_by(Signal::derive(move || described_by.map(str::to_string)))
                    />
                </Stepper>
            }
            .into_any()
        })
    }

    #[test]
    fn a_number_is_a_field_between_two_buttons_with_its_unit() {
        let h = width(Some("i-width-range"));
        let div = tags(&h, "div");
        assert!(h.starts_with("<div") && div.len() == 1 && has_class(div[0], "stepper"), "{h}");
        let buttons = tags(&h, "button");
        assert_eq!(buttons.iter().map(|b| attr(b, "aria-label")).collect::<Vec<_>>(), [Some("Narrower"), Some("Wider")], "{h}");
        for button in &buttons {
            assert!(has_class(button, "btn--icon") && attr(button, "type") == Some("button"), "{button}");
        }
        // Between the buttons: the field, and its unit after it.
        let between = &h[h.find("</button>").unwrap()..h.rfind("<button").unwrap()];
        let field = tags(between, "span").into_iter().find(|s| has_class(s, "wfield")).unwrap_or_else(|| panic!("the field: {h}"));
        let inside = &between[between.find(field).unwrap()..];
        let input = tags(inside, "input").first().copied().unwrap_or_else(|| panic!("the input: {h}"));
        for (name, value) in [
            ("type", "text"),
            ("value", "3.00"),
            ("inputmode", "decimal"),
            ("autocomplete", "off"),
            ("id", "width"),
            ("aria-labelledby", "i-h-width"),
            ("aria-describedby", "i-width-range"),
        ] {
            assert_eq!(attr(input, name), Some(value), "{name}: {input}");
        }
        let after = &inside[inside.find(input).unwrap()..];
        let unit = tags(after, "span").into_iter().find(|s| has_class(s, "unit-tag")).unwrap_or_else(|| panic!("the unit: {h}"));
        assert_eq!(attr(unit, "aria-hidden"), Some("true"), "{unit}");
        assert!(after.contains(&format!("{unit}m</span>")), "{after}");
        assert!(!h.contains("role="), "with no group, no role: {h}");
    }

    #[test]
    fn a_field_described_by_nothing_has_no_description() {
        let h = width(None);
        assert_eq!(tags(&h, "input").len(), 1, "{h}");
        assert!(!h.contains("aria-describedby"), "{h}");
    }

    #[test]
    fn a_named_size_is_a_labelled_group_with_its_ends_aria_disabled() {
        let h = html(|| {
            view! {
                <Stepper
                    less=StepButton::from(word("Smaller")).off(Signal::derive(|| true))
                    more=StepButton::from(word("Larger")).off(Signal::derive(|| false))
                    on_step=nothing()
                    group="h"
                >
                    <span class="wfield turbo-size">"Mini"</span>
                </Stepper>
            }
            .into_any()
        });
        let div = tags(&h, "div")[0];
        assert!(has_class(div, "stepper"), "{div}");
        assert_eq!((attr(div, "role"), attr(div, "aria-labelledby")), (Some("group"), Some("h")), "{div}");
        assert_eq!(tags(&h, "button").iter().map(|b| attr(b, "aria-disabled")).collect::<Vec<_>>(), [Some("true"), None], "{h}");
        assert!(!h.contains(" disabled"), "a button at its end keeps the focus: {h}");
        let between = &h[h.find("</button>").unwrap()..h.rfind("<button").unwrap()];
        assert!(between.contains(r#"<span class="wfield turbo-size">Mini</span>"#), "{h}");
    }

    #[test]
    fn a_long_unit_is_marked_only_where_asked() {
        for (unit, long_unit, marked) in [("m across", true, true), ("m across", false, false), ("m", true, false), ("m", false, false)] {
            let h = html(move || {
                view! {
                    <Stepper less=StepButton::from(word("Less")).id("less") more=StepButton::from(word("More")).id("more") on_step=nothing()>
                        <NumberField value=word("3") unit=Unit { word: word(unit), marks_long: long_unit } commit=refused() on_step=nothing() inputmode="numeric"/>
                    </Stepper>
                }
                .into_any()
            });
            let span = tags(&h, "span").into_iter().find(|s| has_class(s, "unit-tag")).unwrap_or_else(|| panic!("the unit: {h}"));
            assert_eq!(has_class(span, "unit-long"), marked, "{unit}, {long_unit}: {span}");
            assert_eq!(tags(&h, "button").iter().map(|b| attr(b, "id")).collect::<Vec<_>>(), [Some("less"), Some("more")], "{h}");
            assert_eq!(attr(tags(&h, "input")[0], "inputmode"), Some("numeric"), "{h}");
        }
    }

    #[test]
    fn a_stepper_has_no_word_of_its_own() {
        let h = html(|| {
            view! {
                <Stepper less=word("") more=word("") on_step=nothing()>
                    <NumberField value=word("") unit=word("") commit=refused() on_step=nothing()/>
                </Stepper>
            }
            .into_any()
        });
        assert_eq!(said(&h), "", "{h}");
    }
}
