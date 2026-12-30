//! The notes as a tray under a page's drawing (the street and junction pages): a handle that stays in view (the page's status
//! line, the notes' tabs, the toggle) over a body holding the tabs' panels. A page gives each tab as a `TrayPage`, the
//! tab and what its panel holds together; the tray draws both from it, so a tab and its panel always name each other.
//! The two editors' Checks and Changes tabs are the same but for their headings (`checks_page`, `changes_page`), and their
//! Headline numbers tabs the same slot (`claims_page`). The page holds which tab is chosen (`chosen_tab`) and hands it to the tray and to the shell (`view::mount_with_notes`), which
//! remembers it and binds the toggle (`]`, `data-notes`), so a page mounts its tray before `mount_shell`. Its styles are `web/tray.css`.

use std::rc::Rc;

use design_system_cityloom::{TabCount, TabItem};
use leptos::prelude::*;

use cityloom_util_text_model::i18n::{Args, I18n};

pub use cityloom_ui::tray::{Tray, TrayPage};

/// The tab of the notes shown, by its id: the first until the shell shows the one remembered.
pub fn chosen_tab() -> RwSignal<String> {
    RwSignal::new("t-space".to_string())
}

/// A message in the page's language, following a switch.
pub type Words = StoredValue<Rc<I18n>, LocalStorage>;

/// The message `key` in the page's language, following a switch.
pub fn tr(words: Words, key: &'static str) -> impl Fn() -> String + Copy + 'static {
    move || words.with_value(|i| i.tr(key, &Args::new()))
}

/// A `Signal<String>` for `key` in the page's language, following a switch.
fn signal(words: Words, key: &'static str) -> Signal<String> {
    Signal::derive(tr(words, key))
}

/// Checks: the checks headed by `heading`, what fails first; beside them a column for the goal and its measures, then
/// where the transit measures' names come from, headed by the message `atlas`. `failing` is the count after the tab's
/// name (the street's failing checks). `standard` names the slot (`checks-standard`) put between the heading and
/// the checks, for the line that says which standard they use (the junction's; the street says it in its details panel).
pub fn checks_page(words: Words, heading: AnyView, atlas: &'static str, failing: Option<TabCount>, standard: Option<&'static str>) -> TrayPage {
    let tab = TabItem { count: failing, ..TabItem::new("t-checks", signal(words, "ui-tab-checks")) };
    TrayPage::new(
        tab,
        view! {
            <div class="checks-split">
                <section aria-labelledby="h-checks" class="checks-main">
                    <h2 id="h-checks" class="note-h">{heading}</h2>
                    {standard.map(|id| view! { <p class="hint" id=id></p> })}
                    <ul class="checks" id="checks"></ul>
                    <div id="checks-fold-slot"></div>
                </section>
                <div class="checks-side">
                    <section aria-labelledby="h-goal">
                        <h2 id="h-goal" class="note-h">{tr(words, "goal-heading")}</h2>
                        <div id="goal-slot"></div>
                    </section>
                    <section aria-labelledby="h-atlas">
                        <h2 id="h-atlas" class="note-h">{tr(words, atlas)}</h2>
                        <div id="atlas-source"></div>
                    </section>
                </div>
            </div>
        },
    )
}

/// Headline numbers: the slot the page mounts its claims panel in (`cityloom_util_design::claims_view::ClaimsPanel`, which heads
/// itself).
pub fn claims_page(words: Words) -> TrayPage {
    let tab = TabItem::new("t-claims", signal(words, "ui-tab-claims"));
    TrayPage::new(tab, view! { <div id="claims-slot"></div> })
}

/// Changes: the person's changes, headed by the message `heading`.
pub fn changes_page(words: Words, heading: &'static str) -> TrayPage {
    let tab = TabItem::new("t-changes", signal(words, "ui-tab-changes"));
    TrayPage::new(
        tab,
        view! {
            <section aria-labelledby="h-rev" class="revs">
                <h2 id="h-rev" class="note-h">{tr(words, heading)}</h2>
                <ol class="rev-cards" id="revs" aria-labelledby="h-rev"></ol>
            </section>
        },
    )
}
