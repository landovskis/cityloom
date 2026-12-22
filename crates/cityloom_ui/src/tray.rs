//! The tray under a page's drawing: a handle (the page's status slots, the notes tabs, the toggle) over a body of
//! panels. Each tab and its panel come from one `TrayPage`, so the tab and panel always name each other. Words are the
//! caller's: the crate holds none of its own.

use leptos::prelude::*;

/// A tab of the notes: its id, the id of its panel, the label signal that names it, and the id of an empty slot after
/// the name for what the page adds to it (the street's count of failing checks).
pub struct TrayTab {
    pub id: &'static str,
    pub panel: &'static str,
    pub label: Signal<String>,
    pub badge: Option<&'static str>,
}

/// One tab of the tray and what its panel holds.
pub struct TrayPage {
    pub tab: TrayTab,
    pub body: AnyView,
}

impl TrayPage {
    pub fn new(tab: TrayTab, body: impl IntoView + 'static) -> Self {
        Self { tab, body: body.into_any() }
    }
}

/// The tray: `label` names the aside; `toggle_title` is the toggle button's title; `sections_label` names the tablist;
/// `status` names the empty slots the page mounts its status into, at the start of the handle; the first of `pages` is
/// chosen (its panel shown, the others hidden) until the shell shows the one remembered; `children` follow the panels
/// in the body.
#[component]
pub fn Tray(
    label: Signal<String>,
    toggle_title: Signal<String>,
    sections_label: Signal<String>,
    pages: Vec<TrayPage>,
    status: Vec<&'static str>,
    children: Children,
) -> impl IntoView {
    let slots = status.into_iter().map(|id| view! { <div id=id style="display: contents"></div> }).collect_view();
    let tabs = pages
        .iter()
        .map(|p| (p.tab.id, p.tab.panel, p.tab.label, p.tab.badge))
        .enumerate()
        .map(|(n, (id, panel, tab_label, badge))| {
            let first = n == 0;
            view! {
                <button
                    type="button"
                    role="tab"
                    class="tab-list__tab"
                    id=id
                    aria-controls=panel
                    aria-selected=if first { "true" } else { "false" }
                    tabindex=(!first).then_some("-1")
                >
                    <span>{move || tab_label.get()}</span>
                    {badge.map(|id| view! { <span id=id style="display: contents"></span> })}
                </button>
            }
        })
        .collect_view();
    let panels = pages
        .into_iter()
        .enumerate()
        .map(|(n, p)| {
            view! {
                <div class="panel-tab" id=p.tab.panel role="tabpanel" aria-labelledby=p.tab.id hidden=n != 0>
                    {p.body}
                </div>
            }
        })
        .collect_view();
    view! {
        <aside class="notes tray" id="notes" aria-label=move || label.get()>
            <div class="tray-handle">
                <div class="fit-row">{slots}</div>
                <div class="tab-list" role="tablist" aria-label=move || sections_label.get()>
                    {tabs}
                </div>
                <button
                    type="button"
                    id="notes-toggle"
                    class="tray-toggle"
                    aria-controls="notes-body"
                    aria-expanded="true"
                    aria-keyshortcuts="]"
                    title=move || toggle_title.get()
                >
                    <span>{move || label.get()}</span>
                    <svg class="tray-chevron" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                        <path d="M4 10l4-4 4 4"></path>
                    </svg>
                </button>
            </div>
            <div class="tray-body" id="notes-body">
                {panels}
                {children()}
            </div>
        </aside>
    }
}
