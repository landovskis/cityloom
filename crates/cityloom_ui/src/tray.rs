//! The tray under a page's drawing: a handle (the page's status slots, the notes tabs, the toggle) over a body of
//! panels. The tabs and panels are the design system's; each tab and its panel come from one `TrayPage`. Words are the
//! caller's: the crate holds none of its own.

use design_system_cityloom::{TabItem, TabList, TabPanel};
use leptos::prelude::*;

/// One tab of the tray and what its panel holds; the panel's id is the tab's with `-panel` after it.
pub struct TrayPage {
    pub tab: TabItem,
    pub body: AnyView,
}

impl TrayPage {
    pub fn new(tab: TabItem, body: impl IntoView + 'static) -> Self {
        Self { tab, body: body.into_any() }
    }
}

/// The tray: `label` names the aside; `toggle_title` is the toggle button's title; `sections_label` names the tablist;
/// `status` names the empty slots the page mounts its status into, at the start of the handle; `chosen` is the id of the
/// tab shown, which a press or a key sets (the same one again too) and the shell keeps; `children` follow the panels in
/// the body.
#[component]
pub fn Tray(
    label: Signal<String>,
    toggle_title: Signal<String>,
    sections_label: Signal<String>,
    pages: Vec<TrayPage>,
    status: Vec<&'static str>,
    chosen: RwSignal<String>,
    children: Children,
) -> impl IntoView {
    let slots = status.into_iter().map(|id| view! { <div id=id style="display: contents"></div> }).collect_view();
    let tabs = pages.iter().map(|p| p.tab.clone()).collect::<Vec<_>>();
    let panels = pages.into_iter().map(|p| view! { <TabPanel tab=p.tab.id selected=chosen>{p.body}</TabPanel> }).collect_view();
    view! {
        <aside class="notes tray" id="notes" aria-label=move || label.get()>
            <div class="tray-handle">
                <div class="fit-row">{slots}</div>
                <TabList label=sections_label tabs=tabs selected=chosen on_select=move |id| chosen.set(id)/>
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
