//! The junction page: a junction of streets edited in 2.5D. Its model, view-model,
//! words and views live together.

pub use cityloom_junction_model::junction::{RESOURCES, draw, model};
#[cfg(any(test, feature = "testing"))]
pub mod view;
#[cfg(not(any(test, feature = "testing")))]
mod view;
#[cfg(any(test, feature = "testing"))]
pub mod vm;
#[cfg(not(any(test, feature = "testing")))]
mod vm;

pub use vm::JunctionVm;
pub use vm::compare::JunctionCompareVm;
pub use vm::home::JunctionHome;
pub use vm::transit_list::JunctionTransitSource;

/// The junction's drawing as a figure of a report or a presentation, with the words that describe it.
pub mod figure {
    pub use super::draw::figure::{alt, figures};
}

use std::rc::Rc;

use leptos::prelude::*;
use leptos::web_sys::HtmlElement;
use wasm_bindgen::prelude::*;

use crate::shared::i18n::I18n;
use crate::shared::said::Said;
use crate::shell::ShellPorts;
use cityloom_page_plugin::PagePlugin;
use cityloom_plugin::{Category, Page, Plugin, PluginKind, Words};

/// The junction editor, as the composition root lists it.
pub struct JunctionPlugin;

/// The one `JunctionPlugin`.
pub const PLUGIN: JunctionPlugin = JunctionPlugin;

impl Plugin for JunctionPlugin {
    fn id(&self) -> &'static str {
        "junction"
    }

    fn kind(&self) -> PluginKind {
        PluginKind::Travel(Category::Streets)
    }

    fn words(&self) -> Words {
        RESOURCES
    }

    fn page(&self) -> Option<Page> {
        Some(Page { file: "intersection.html", map: None })
    }
}

impl PagePlugin for JunctionPlugin {
    fn file(&self) -> &'static str {
        "intersection.html"
    }
}

/// One junction being edited. The page drives it through the components the
/// module mounts; the script only starts it up and hands it what the shell
/// chooses (units, region). `lib.rs` opens it (`open_junction`).
#[wasm_bindgen]
pub struct Editor(Rc<vm::JunctionVm>, RwSignal<String>, ShellPorts);

impl Editor {
    /// The editor of the junction `vm` edits, its notes on the tab `tab`.
    pub fn new(vm: Rc<vm::JunctionVm>, tab: RwSignal<String>, shell: ShellPorts) -> Editor {
        Editor(vm, tab, shell)
    }

    /// What the page's shell is handed (tests).
    #[cfg(any(test, feature = "testing"))]
    pub fn shell_ports(&self) -> &ShellPorts {
        &self.2
    }

    /// The view-model behind the page (tests).
    #[cfg(any(test, feature = "testing"))]
    pub fn vm(&self) -> Rc<vm::JunctionVm> {
        self.0.clone()
    }
}

impl Editor {
    /// Takes what the timetable says of the junction, for the composition root to call once it has the facts.
    pub fn transit_taker(&self) -> impl FnOnce(Rc<dyn JunctionTransitSource>) + 'static {
        let vm = Rc::clone(&self.0);
        move |source| vm.set_transit(source)
    }
}

#[wasm_bindgen]
impl Editor {
    /// Binds the shell every page shares (settings menu, sidebars, notes tabs)
    /// to this page.
    pub fn mount_shell(&self) {
        crate::shell::mount_with_notes(self.2.clone(), self.0.i18n().clone(), self.0.clone(), "details-details", crate::shell::NotesAtStart::Closed, self.1);
    }

    /// The page is being left: what is waiting to be kept in the city is kept now.
    pub fn flush(&self) {
        self.0.flush();
    }

    /// The whole drawable state as JSON.
    pub fn view(&self) -> String {
        crate::shared::json(&*self.0.view_now())
    }
}

/// Draws the junction page into the elements it keeps for them: the drawing, its
/// heading and status, undo and redo, the key, and the notes' tray under it.
#[wasm_bindgen]
pub fn mount_page(editor: &Editor) {
    // Components create effects as they are built, before any is mounted.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let at =
        |id: &str| -> HtmlElement { leptos::prelude::document().get_element_by_id(id).unwrap_or_else(|| panic!("the page has no #{id}")).unchecked_into() };
    let vm = editor.0.clone();
    let mount = |id: &str, view: AnyView| {
        leptos::mount::mount_to(at(id), move || view).forget();
    };
    // The notes' tray first: its panels hold the slots mounted next.
    mount("notes-slot", view! { <view::notes_tray::JunctionNotes vm=vm.clone() chosen=editor.1/> }.into_any());
    mount("scroll", view! { <view::drawing::Drawing vm=vm.clone()/> }.into_any());
    mount("street", view! { <view::page::Header vm=vm.clone()/> }.into_any());
    mount("title-block", view! { <view::page::TitleBlock vm=vm.clone()/> }.into_any());
    mount("fit-slot", view! { <view::page::Fit vm=vm.clone()/> }.into_any());
    mount("eye-slot", view! { <view::eye::JunctionEye vm=vm.clone()/> }.into_any());
    mount("history", view! { <view::page::History vm=vm.clone()/> }.into_any());
    mount("scenario-slot", view! { <view::page::Scenarios vm=vm.clone()/> }.into_any());
    // built inside the mount, under its owner: the panel's keyed list (`For`) takes the owner it is made in
    let claims_vm = vm.clone();
    leptos::mount::mount_to(at("claims-slot"), move || view! { <view::page::Claims vm=claims_vm/> }).forget();
    mount("plan-key", view! { <view::page::Key vm=vm.clone()/> }.into_any());
    mount("turns", view! { <view::turns::Turns vm=vm.clone()/> }.into_any());
    mount("inspector", view! { <view::inspector::Inspector vm=vm.clone()/> }.into_any());
    mount("across", view! { <view::notes::Across vm=vm.clone()/> }.into_any());
    mount("conflicts", view! { <view::notes::Conflicts vm=vm.clone()/> }.into_any());
    mount("conflict-note", view! { <view::notes::ConflictNote vm=vm.clone()/> }.into_any());
    mount("goal-slot", view! { <view::notes::GoalGuide vm=vm.clone()/> }.into_any());
    mount("checks-standard", view! { <view::notes::ChecksStandard vm=vm.clone()/> }.into_any());
    mount("checks", view! { <view::notes::Checks vm=vm.clone()/> }.into_any());
    mount("checks-fold-slot", view! { <view::notes::PassingChecks vm=vm.clone()/> }.into_any());
    mount("atlas-source", view! { <view::notes::AtlasSource vm=vm.clone()/> }.into_any());
    mount("revs", view! { <view::notes::Revisions vm=vm/> }.into_any());
}

/// What the page of junction `node` shows when the streets that meet there can no longer be drawn as a junction: it
/// says so under the junction's `name`, with a link to `map`, its project's map. `lib.rs::mount_bare_shell` calls it,
/// having run `any_spawner::Executor::init_wasm_bindgen()`, and binds the shell every page shares.
pub fn mount_stuck(i18n: Rc<I18n>, name: Option<Said>, map: String) {
    let doc = leptos::prelude::document();
    let find = |selector: &str| doc.query_selector(selector).ok().flatten();
    // Nothing here can be drawn or changed: the drawing and its tools make way for the message. The page mounts no
    // notes' tray, so it has no notes to toggle (`shell::view::bind_sidebars` skips a toggle that is not there).
    if let Some(tools) = find(".tools") {
        let _ = tools.set_attribute("hidden", "");
    }
    if let Some(el) = find(".plan-drawing") {
        el.remove();
    }
    if let (Some(at), Some(name)) = (find("#street"), name) {
        let i18n = i18n.clone();
        leptos::mount::mount_to(at.unchecked_into(), move || view! { <view::page::StuckHeader i18n=i18n name=name/> }).forget();
    }
    // In the drawing's place, at the top of the column's scroller: under the title, and reachable by scrolling in a
    // short window.
    if let Some(at) = find(".stage-scroll") {
        leptos::mount::mount_to(at.unchecked_into(), move || view! { <view::page::Stuck i18n=i18n map=map/> }).forget();
    }
}

/// The junction comparison page's junction half (`junction/view/compare.rs`), mounted into `#compare-slot`: the two
/// designs of `vm`, side by side and read-only. Gives the view-model, for the shell to tell it the units chosen; none
/// where the page has no slot, and nothing is mounted. The caller (`lib.rs::mount_compare`) runs
/// `any_spawner::Executor::init_wasm_bindgen()` first, as every `mount_*` must.
pub fn mount_compare_junction(vm: Rc<vm::compare::JunctionCompareVm>) -> Option<Rc<dyn crate::shared::compare::CompareHost>> {
    let slot = leptos::prelude::document().get_element_by_id("compare-slot")?;
    let host: Rc<dyn crate::shared::compare::CompareHost> = vm.clone();
    let slot: HtmlElement = slot.unchecked_into();
    leptos::mount::mount_to(slot, move || view! { <view::compare::JunctionCompare vm=vm/> }).forget();
    Some(host)
}
