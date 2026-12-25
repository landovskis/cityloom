//! A text field with a list of choices under it: the WAI-ARIA combobox pattern with a list popup and manual selection.

use design_system_cityloom::{FormField, TextInput};
use leptos::prelude::*;
use web_sys::{KeyboardEvent, ScrollIntoViewOptions, ScrollLogicalPosition};

use crate::keys::{ComboAct, Press, combobox_key};

/// One choice of a [`Combobox`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComboOption {
    pub id: String,
    pub name: String,
    /// Said after the name and drawn quieter; may be empty.
    pub detail: String,
}

/// What a combobox keeps of its own, whether its list is open and which option is active, and what it tells its caller.
#[derive(Clone, Copy)]
struct Combo {
    options: Signal<Vec<ComboOption>>,
    open: RwSignal<bool>,
    /// The active option's index, with the options it was chosen among: it is dropped once they are others.
    at: RwSignal<Option<(usize, Vec<ComboOption>)>>,
    on_input: Callback<String>,
    on_pick: Callback<String>,
    on_open: Callback<()>,
}

impl Combo {
    fn new(options: Signal<Vec<ComboOption>>, on_input: Callback<String>, on_pick: Callback<String>, on_open: Callback<()>) -> Self {
        Combo { options, open: RwSignal::new(false), at: RwSignal::new(None), on_input, on_pick, on_open }
    }

    /// Whether the list is shown: open, with something in it. Tracked.
    fn expanded(self) -> bool {
        self.open.get() && self.options.with(|o| !o.is_empty())
    }

    /// The active option's index, while the list is shown. Tracked.
    fn active(self) -> Option<usize> {
        if !self.expanded() {
            return None;
        }
        self.at.with(|at| at.as_ref().and_then(|(i, among)| self.options.with(|o| (o == among).then_some(*i))))
    }

    fn close(self) {
        self.open.set(false);
        self.at.set(None);
    }

    fn open_list(self) {
        self.open.set(true);
        self.on_open.run(());
    }

    fn typed(self, text: String) {
        if !self.open.get_untracked() {
            self.open_list();
        }
        self.at.set(None);
        self.on_input.run(text);
    }

    fn run(self, act: ComboAct) {
        match act {
            ComboAct::Open => self.open_list(),
            ComboAct::Move(i) => self.at.set(Some((i, self.options.get_untracked()))),
            ComboAct::Pick(i) => {
                if let Some(id) = self.options.with_untracked(|o| o.get(i).map(|o| o.id.clone())) {
                    self.close();
                    self.on_pick.run(id);
                }
            }
            ComboAct::Close => self.close(),
            ComboAct::Stay => {}
            ComboAct::Clear => {
                self.close();
                self.on_input.run(String::new());
            }
        }
    }

    /// Carries out what a key pressed in the field does, and brings the option it moves to into view.
    fn key(self, id: &str, e: &KeyboardEvent) {
        let key = e.key();
        let press = Press {
            key: &key,
            ctrl: e.ctrl_key(),
            meta: e.meta_key(),
            alt: e.alt_key(),
            repeat: e.repeat(),
            composing: e.is_composing(),
            taken: e.default_prevented(),
        };
        let count = self.options.with_untracked(Vec::len);
        let Some(act) = untrack(|| combobox_key(&press, self.open.get(), self.active(), count)) else { return };
        // Tab still moves on to the next control.
        if key != "Tab" {
            e.prevent_default();
        }
        self.run(act);
        if let ComboAct::Move(i) = act
            && let Some(option) = document().get_element_by_id(&option_id(id, i))
        {
            let nearest = ScrollIntoViewOptions::new();
            nearest.set_block(ScrollLogicalPosition::Nearest);
            option.scroll_into_view_with_scroll_into_view_options(&nearest);
        }
    }
}

fn option_id(id: &str, index: usize) -> String {
    format!("{id}-opt-{index}")
}

/// The options of the list, each read by a screen reader as its name, a comma and its detail.
fn option_views(id: &'static str, combo: Combo) -> impl IntoView {
    combo
        .options
        .get()
        .into_iter()
        .enumerate()
        .map(|(i, ComboOption { name, detail, .. })| {
            let named = (!detail.is_empty()).then(|| format!("{name}, {detail}"));
            let detail = (!detail.is_empty()).then(|| view! { " " <span class="combo-detail">{detail}</span> });
            view! {
                <li
                    class="combo-opt"
                    role="option"
                    id=option_id(id, i)
                    aria-label=named
                    aria-selected=move || (combo.active() == Some(i)).to_string()
                    on:click=move |_| combo.run(ComboAct::Pick(i))
                >
                    <span class="combo-name">{name}</span>
                    {detail}
                </li>
            }
        })
        .collect_view()
}

fn field(
    id: &'static str,
    label: Signal<String>,
    hint: Signal<String>,
    error: Signal<Option<String>>,
    text: Signal<String>,
    status: Signal<String>,
    combo: Combo,
) -> AnyView {
    let list_id = format!("{id}-list");
    view! {
        <FormField id=id label=label hint=hint error=error>
            <div class="combo">
                <TextInput
                    attr:role="combobox"
                    attr:aria-autocomplete="list"
                    attr:aria-expanded=move || combo.expanded().to_string()
                    attr:aria-controls=list_id.clone()
                    attr:aria-activedescendant=move || combo.active().map(|i| option_id(id, i))
                    attr:autocomplete="off"
                    attr:spellcheck="false"
                    attr:value=move || text.get()
                    prop:value=move || text.get()
                    on:input=move |e| combo.typed(event_target_value(&e))
                    on:keydown=move |e| combo.key(id, &e)
                    on:focus=move |_| combo.run(ComboAct::Open)
                    on:click=move |_| combo.run(ComboAct::Open)
                    on:blur=move |_| combo.close()
                />
                // A press in the list must not take the focus from the field: the blur would close the list before the
                // click that picks.
                <ul
                    class="combo-pop"
                    id=list_id.clone()
                    role="listbox"
                    aria-label=move || label.get()
                    hidden=move || !combo.expanded()
                    on:mousedown=|e| e.prevent_default()
                >
                    {move || option_views(id, combo)}
                </ul>
            </div>
            <p class="combo-status" role="status">{move || status.get()}</p>
        </FormField>
    }
    .into_any()
}

/// The words round a [`Combobox`]'s field.
#[derive(Clone, Copy)]
pub struct ComboWords {
    pub label: Signal<String>,
    pub hint: Signal<String>,
    pub error: Signal<Option<String>>,
}

/// What a [`Combobox`] tells its caller.
#[derive(Clone, Copy)]
pub struct ComboEvents {
    /// What was typed (the empty text when Escape clears the field).
    pub on_input: Callback<String>,
    /// The id of the option chosen, which closes the list.
    pub on_pick: Callback<String>,
    /// Asks for the options as the list is opened (focus, press, Down or typing), and may ask again while it is open.
    pub on_open: Callback<()>,
}

/// A labelled text field with a list of options under it. The options are the caller's, already filtered; `status` says
/// what there is to say about them, such as why there are none. `text` is the caller's too: `events` tells what was
/// typed and picked.
#[component]
pub fn Combobox(
    id: &'static str,
    words: ComboWords,
    text: Signal<String>,
    options: Signal<Vec<ComboOption>>,
    status: Signal<String>,
    events: ComboEvents,
) -> impl IntoView {
    let ComboWords { label, hint, error } = words;
    let ComboEvents { on_input, on_pick, on_open } = events;
    field(id, label, hint, error, text, status, Combo::new(options, on_input, on_pick, on_open))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::keys::ComboAct;
    use crate::testing::{attr, html, said, tags, word};

    /// What a combobox told its caller, in order.
    type Told = Arc<Mutex<Vec<String>>>;

    fn towns() -> Vec<ComboOption> {
        let option = |id: &str, name: &str, detail: &str| ComboOption { id: id.into(), name: name.into(), detail: detail.into() };
        vec![option("r", "Rimouski", ""), option("re", "Rimouski-Est", "near Rimouski")]
    }

    fn combo(options: Signal<Vec<ComboOption>>) -> (Combo, Told) {
        let told: Told = Arc::default();
        let tell = |told: &Told| {
            let told = told.clone();
            move |what: String| told.lock().unwrap().push(what)
        };
        let (input, pick, open) = (tell(&told), tell(&told), tell(&told));
        let combo = Combo::new(
            options,
            Callback::new(move |text: String| input(format!("input {text}"))),
            Callback::new(move |id: String| pick(format!("pick {id}"))),
            Callback::new(move |()| open("open".to_string())),
        );
        (combo, told)
    }

    fn told(told: &Told) -> Vec<String> {
        std::mem::take(&mut *told.lock().unwrap())
    }

    /// Whether the list is shown, and which option is active.
    fn state(combo: Combo) -> (bool, Option<usize>) {
        untrack(|| (combo.expanded(), combo.active()))
    }

    /// The field over `options`, after `acts`, with `error`.
    fn drawn(options: Vec<ComboOption>, acts: &[ComboAct], error: Option<&'static str>) -> String {
        html(move || {
            let (combo, _) = combo(Signal::derive(move || options.clone()));
            for act in acts {
                combo.run(*act);
            }
            let error = Signal::derive(move || error.map(str::to_string));
            field("place", word("Place"), word("Type a name"), error, word("rimou"), word("2 places"), combo)
        })
    }

    fn input(h: &str) -> &str {
        tags(h, "input").first().copied().unwrap_or_else(|| panic!("an input: {h}"))
    }

    fn options_of(h: &str) -> Vec<&str> {
        tags(h, "li").into_iter().filter(|li| attr(li, "role") == Some("option")).collect()
    }

    #[test]
    fn a_closed_combobox_is_a_labelled_field_that_controls_a_hidden_list() {
        let h = drawn(towns(), &[], None);
        let input = input(&h);
        for (name, value) in [
            ("role", "combobox"),
            ("type", "text"),
            ("id", "place"),
            ("value", "rimou"),
            ("aria-autocomplete", "list"),
            ("aria-expanded", "false"),
            ("aria-controls", "place-list"),
            ("aria-describedby", "place-hint"),
            ("autocomplete", "off"),
        ] {
            assert_eq!(attr(input, name), Some(value), "{name}: {input}");
        }
        assert_eq!((attr(input, "aria-activedescendant"), attr(input, "aria-invalid")), (None, None), "{input}");
        let label = tags(&h, "label")[0];
        assert_eq!(attr(label, "for"), Some("place"), "{label}");
        assert!(h.contains(&format!("{label}Place</label>")), "{h}");
        let list = tags(&h, "ul")[0];
        assert_eq!((attr(list, "role"), attr(list, "id"), attr(list, "aria-label")), (Some("listbox"), Some("place-list"), Some("Place")), "{list}");
        assert!(list.contains(" hidden"), "{list}");
    }

    #[test]
    fn an_open_list_shows_each_option_and_none_is_active_until_moved_to() {
        let h = drawn(towns(), &[ComboAct::Open], None);
        assert_eq!(attr(input(&h), "aria-expanded"), Some("true"), "{h}");
        assert_eq!(attr(input(&h), "aria-activedescendant"), None, "{h}");
        assert!(!tags(&h, "ul")[0].contains(" hidden"), "{h}");
        let options = options_of(&h);
        assert_eq!(options.iter().map(|o| attr(o, "aria-selected")).collect::<Vec<_>>(), [Some("false"); 2], "{h}");
        assert_eq!(options.iter().map(|o| attr(o, "id")).collect::<Vec<_>>(), [Some("place-opt-0"), Some("place-opt-1")], "{h}");
    }

    #[test]
    fn the_active_option_is_selected_and_named_by_the_field() {
        let h = drawn(towns(), &[ComboAct::Open, ComboAct::Move(1)], None);
        assert_eq!(attr(input(&h), "aria-activedescendant"), Some("place-opt-1"), "{h}");
        assert_eq!(options_of(&h).iter().map(|o| attr(o, "aria-selected")).collect::<Vec<_>>(), [Some("false"), Some("true")], "{h}");
    }

    /// A screen reader reads the name, a comma, the detail. The comma is in the option's name alone: a browser computes
    /// a name from an option's elements with a space around each, which would put one before a comma of their own. The
    /// text keeps a space between the two, so what is seen reads as words the name holds (WCAG 2.5.3).
    #[test]
    fn an_option_is_named_by_its_name_then_its_detail() {
        let h = drawn(towns(), &[ComboAct::Open], None);
        assert_eq!(options_of(&h).iter().map(|o| attr(o, "aria-label")).collect::<Vec<_>>(), [None, Some("Rimouski-Est, near Rimouski")], "{h}");
        let items: Vec<String> = h.split("<li").skip(1).map(|li| said(&format!("<li{}", li.split_once("</li>").expect("an end").0))).collect();
        assert_eq!(items, ["Rimouski", "Rimouski-Est near Rimouski"], "{h}");
        assert!(h.contains(r#"<span class="combo-detail">near Rimouski</span>"#), "{h}");
        assert_eq!(h.matches("combo-detail").count(), 1, "no detail, no element for it: {h}");
    }

    #[test]
    fn with_no_options_the_list_is_not_expanded_and_the_status_says_why() {
        for acts in [&[][..], &[ComboAct::Open][..]] {
            let h = drawn(Vec::new(), acts, None);
            assert_eq!(attr(input(&h), "aria-expanded"), Some("false"), "{h}");
            assert!(tags(&h, "ul")[0].contains(" hidden"), "{h}");
            let status = tags(&h, "p").into_iter().find(|p| attr(p, "role") == Some("status")).unwrap_or_else(|| panic!("a status: {h}"));
            assert!(h.contains(&format!("{status}2 places</p>")), "{h}");
            assert!(!status.contains("hidden"), "{status}");
        }
    }

    #[test]
    fn an_error_marks_the_field_and_describes_it() {
        let h = drawn(towns(), &[], Some("Choose a place"));
        let input = input(&h);
        assert_eq!((attr(input, "aria-invalid"), attr(input, "aria-describedby")), (Some("true"), Some("place-hint place-error")), "{input}");
        assert!(h.contains("Choose a place</p>"), "{h}");
    }

    #[test]
    fn opening_asks_for_the_list() {
        let owner = Owner::new();
        owner.set();
        let (combo, heard) = combo(Signal::derive(towns));
        combo.run(ComboAct::Open);
        assert_eq!(told(&heard), ["open"]);
        assert_eq!(state(combo), (true, None));
    }

    #[test]
    fn picking_tells_the_option_s_id_and_closes() {
        let owner = Owner::new();
        owner.set();
        let (combo, heard) = combo(Signal::derive(towns));
        combo.run(ComboAct::Open);
        combo.run(ComboAct::Move(1));
        told(&heard);
        combo.run(ComboAct::Pick(1));
        assert_eq!(told(&heard), ["pick re"]);
        assert_eq!(state(combo), (false, None));
    }

    #[test]
    fn closing_tells_nothing_and_clearing_reports_the_empty_text() {
        let owner = Owner::new();
        owner.set();
        let (combo, heard) = combo(Signal::derive(towns));
        combo.run(ComboAct::Open);
        combo.run(ComboAct::Move(0));
        told(&heard);
        combo.run(ComboAct::Close);
        assert_eq!((state(combo), told(&heard)), ((false, None), Vec::<String>::new()));
        combo.run(ComboAct::Clear);
        assert_eq!((state(combo), told(&heard)), ((false, None), vec!["input ".to_string()]));
    }

    #[test]
    fn typing_reports_the_text_and_opens_the_list() {
        let owner = Owner::new();
        owner.set();
        let (combo, heard) = combo(Signal::derive(towns));
        combo.typed("r".into());
        assert_eq!(told(&heard), ["open", "input r"]);
        combo.run(ComboAct::Move(1));
        combo.typed("ri".into());
        assert_eq!(told(&heard), ["input ri"]);
        assert_eq!(state(combo), (true, None), "typed again, nothing is active");
    }

    #[test]
    fn a_change_of_the_options_drops_the_active_one() {
        let owner = Owner::new();
        owner.set();
        let options = RwSignal::new(towns());
        let (combo, _) = combo(options.into());
        combo.run(ComboAct::Open);
        combo.run(ComboAct::Move(1));
        assert_eq!(state(combo), (true, Some(1)));
        options.update(|o| o.reverse());
        assert_eq!(state(combo), (true, None));
    }

    #[test]
    fn a_combobox_has_no_word_of_its_own() {
        let h = html(|| {
            let options = Signal::derive(|| vec![ComboOption { id: "a".into(), name: String::new(), detail: String::new() }]);
            let (combo, _) = combo(options);
            combo.run(ComboAct::Open);
            field("c", word(""), word(""), Signal::derive(|| None), word(""), word(""), combo)
        });
        assert_eq!(said(&h), "", "{h}");
    }
}
