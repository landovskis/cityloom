//! The street page's notes: the shell's tray (`shell::tray`) with the street's four tabs, each a function giving its
//! tab and its panel together. The panels hold the empty slots `mount_street_page` fills next (the Last change card,
//! the width and capacity tables, the goals, the checks, the changes, the claims, the title block), so it is mounted first.

use std::rc::Rc;

use design_system_cityloom::{StatusTone, TabCount, TabItem};
use leptos::prelude::*;

use crate::shell::tray::{TrayPage, Words, changes_page, checks_page, claims_page, tr};
use crate::street::view::notes::{failing, failing_text};
use crate::street::vm::StreetVm;
use crate::street::vm::watch::SheetWatch;
use cityloom_util_text_model::i18n::I18n;

#[component]
pub fn StreetNotes(vm: Rc<StreetVm>, chosen: RwSignal<String>) -> impl IntoView {
    let i18n: Rc<I18n> = vm.i18n().clone();
    let words = StoredValue::new_local(i18n.clone());
    let signal = move |key: &'static str| Signal::derive(tr(words, key));
    let pages = vec![impact(words), checks(words, SheetWatch::new(vm)), changes(words), claims_page(words)];
    view! {
        <cityloom_ui::tray::Tray
            label=signal("ui-notes")
            toggle_title=signal("ui-notes-toggle-title")
            sections_label=signal("ui-notes-sections")
            pages=pages
            chosen=chosen
            status=vec!["fit-slot", "fit-checks-slot"]
        >
            <div class="title-block" id="title-block" aria-label=tr(words, "st-about-street")></div>
        </cityloom_ui::tray::Tray>
    }
}

/// Impact: one band of three parts side by side (stacked where narrow): the Last change card, the width drawn as bars
/// (the table read instead), People moved as one figure (the table read instead).
fn impact(words: Words) -> TrayPage {
    let tab = TabItem::new("t-space", Signal::derive(tr(words, "ui-tab-impact")));
    TrayPage::new(
        tab,
        view! {
            <div class="impact-band">
                <section class="impact" id="impact-card" aria-labelledby="h-impact" aria-live="polite" aria-atomic="true">
                    <h2 id="h-impact" class="note-h">{tr(words, "st-impact-heading")}</h2>
                    <div id="impact"></div>
                </section>
                <section class="impact-width" aria-labelledby="h-space">
                    <h2 id="h-space" class="note-h">{tr(words, "st-space-heading")}</h2>
                    <div id="space-bars"></div>
                    <table class="nt sr-only" id="space"></table>
                    <p class="fine" id="time-note"></p>
                </section>
                <section class="impact-people" aria-labelledby="h-cap">
                    <h2 id="h-cap" class="note-h">
                        <span>{tr(words, "st-people-moved")}</span>
                        " "
                        <span class="sample">{tr(words, "st-sample-numbers")}</span>
                    </h2>
                    <div id="cap-figure"></div>
                    <table class="nt sr-only" id="cap"></table>
                </section>
            </div>
        },
    )
}

/// Checks, with the count of failing checks after its name, and the sample limits said in its heading.
fn checks(words: Words, w: SheetWatch) -> TrayPage {
    let heading = view! {
        <span>{tr(words, "st-does-it-work")}</span>
        " "
        <span class="sample">{tr(words, "st-sample-limits")}</span>
    };
    let failing = TabCount {
        value: Signal::derive(move || Some(failing(&w)).filter(|n| *n > 0).map(|n| n.to_string()).unwrap_or_default()),
        name: Signal::derive(move || failing_text(failing(&w), &w.i18n())),
        tone: StatusTone::Warning.into(),
    };
    checks_page(words, heading.into_any(), "st-transit-heading", Some(failing), None)
}

/// Changes: the person's changes to the street.
fn changes(words: Words) -> TrayPage {
    changes_page(words, "st-your-changes")
}
