//! The street page: a street's cross-section edited as a row of pieces. Its
//! model, view-model, words and views live together.

pub use cityloom_street_model::street::{RESOURCES, draw, model};
pub use model::map;
#[cfg(any(test, feature = "testing"))]
pub mod view;
#[cfg(not(any(test, feature = "testing")))]
mod view;
#[cfg(any(test, feature = "testing"))]
pub mod vm;
#[cfg(not(any(test, feature = "testing")))]
mod vm;

pub use vm::StreetVm;
pub use vm::areas::{AreaCheck, StreetAreas};
pub use vm::compare::StreetCompareVm;
pub use vm::home::{StreetEnds, StreetHome};
pub use vm::transit::StreetTransitSource;

/// The street's drawing as a figure of a report or a presentation, with the words that describe it.
pub mod drawing {
    pub use super::draw::figure::{alt, figures};
}

use std::rc::Rc;

use leptos::prelude::*;
use leptos::web_sys::HtmlElement;
use wasm_bindgen::prelude::*;

use crate::shell::ShellPorts;
use cityloom_map_plugin::{MapPlugin, MapTools};
use cityloom_page_plugin::PagePlugin;
use cityloom_plugin::{Category, Plugin, PluginKind, Words};
use cityloom_util_view::locked::locked;

/// The street editor, as the composition root lists it.
pub struct StreetPlugin;

/// The one `StreetPlugin`.
pub const PLUGIN: StreetPlugin = StreetPlugin;

impl Plugin for StreetPlugin {
    fn id(&self) -> &'static str {
        "street"
    }

    fn kind(&self) -> PluginKind {
        PluginKind::Travel(Category::Streets)
    }

    fn words(&self) -> Words {
        RESOURCES
    }
}

impl PagePlugin for StreetPlugin {
    fn file(&self) -> &'static str {
        "street.html"
    }
}

/// The streets map: the city map with the tools that are no other category's.
impl MapPlugin for StreetPlugin {
    fn map_file(&self) -> &'static str {
        "map.html"
    }

    fn tools(&self) -> MapTools {
        MapTools { goals: &["through-traffic", "school-route"], checks: &["access", "crossings", "lanes", "walking"], title: "map-page-title", verdicts: true }
    }
}

/// One street being edited. The page drives it through the components the
/// module mounts; the script only starts it up and hands it what the shell
/// chooses (units, region). `lib.rs` opens it (`open_street`).
#[wasm_bindgen]
pub struct Sheet(Rc<vm::StreetVm>, StreetEnds, RwSignal<String>, ShellPorts);

impl Sheet {
    /// The sheet of the street `vm` edits, running between `ends`, its notes on the tab `tab`.
    pub fn new(vm: Rc<vm::StreetVm>, ends: StreetEnds, tab: RwSignal<String>, shell: ShellPorts) -> Sheet {
        Sheet(vm, ends, tab, shell)
    }

    /// What the page's shell is handed (tests).
    #[cfg(any(test, feature = "testing"))]
    pub fn shell_ports(&self) -> &ShellPorts {
        &self.3
    }

    /// The view-model behind the page (tests).
    #[cfg(any(test, feature = "testing"))]
    pub fn vm(&self) -> Rc<vm::StreetVm> {
        self.0.clone()
    }

    /// The view-model behind the page, for the composition root (`lib.rs`), which hands what it reads to the sections
    /// of other slices.
    pub fn view_model(&self) -> Rc<vm::StreetVm> {
        self.0.clone()
    }
}

impl Sheet {
    /// Takes what the timetable says of the street, for the composition root to call once it has the facts.
    pub fn transit_taker(&self) -> impl FnOnce(Rc<dyn StreetTransitSource>) + 'static {
        let vm = Rc::clone(&self.0);
        move |source| vm.set_transit(source)
    }
}

#[wasm_bindgen]
impl Sheet {
    /// Binds the shell every page shares (settings menu, sidebars, notes tabs)
    /// to this page.
    pub fn mount_shell(&self) {
        crate::shell::mount_with_notes(self.3.clone(), self.0.i18n().clone(), self.0.clone(), "details-details", crate::shell::NotesAtStart::Closed, self.2);
    }

    /// The page is being left: what is waiting to be kept in the city is kept now.
    pub fn flush(&self) {
        self.0.flush();
    }

    /// The whole drawable state as JSON.
    pub fn view(&self) -> String {
        cityloom_util_view::json::serialize(&*self.0.view_now())
    }
}

/// Draws the street page into the elements it keeps for them: the section, its
/// heading and status, undo and redo, the menu to add a piece, the time of day,
/// the details of the selected piece, and the notes beside it. Given `edge`,
/// the street of the city the sheet was opened on, its header names the places
/// it runs between.
#[wasm_bindgen]
pub fn mount_street_page(sheet: &Sheet, edge: Option<u32>) {
    // Components create effects as they are built, before any is mounted.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let at =
        |id: &str| -> HtmlElement { leptos::prelude::document().get_element_by_id(id).unwrap_or_else(|| panic!("the page has no #{id}")).unchecked_into() };
    let vm = sheet.0.clone();
    let between = edge.map(|_| &sheet.1);
    let ends = between.map(|b| b.ends.clone());
    let neighbours = between.map(|b| b.neighbours);
    // A street shown read-only offers its editing panels disabled; the strips, the drawing and the path still choose.
    let read_only = vm.read_only();
    // The hint under the drawing names only the keys that work; the shell words it (`data-i18n`) in either language.
    let _ = at("focus-hint").set_attribute("data-i18n", vm.focus_hint_key());
    let mount = |id: &str, view: AnyView| {
        leptos::mount::mount_to(at(id), move || view).forget();
    };
    // The notes' tray first: its panels hold slots mounted below.
    mount("notes-slot", view! { <view::notes_tray::StreetNotes vm=vm.clone() chosen=sheet.2/> }.into_any());
    mount("scroll", view! { <view::StreetDrawing vm=vm.clone()/> }.into_any());
    mount("street", view! { <view::page::StreetHeader vm=vm.clone() ends=ends.clone() neighbours=neighbours/> }.into_any());
    mount("pieces-slot", view! { <view::piece_list::PieceList vm=vm.clone()/> }.into_any());
    mount("zones-slot", view! { <view::plan::Plan vm=vm.clone()/> }.into_any());
    mount("curb-slot", view! { <view::curb_strip::CurbStrips vm=vm.clone()/> }.into_any());
    mount("panel-path-slot", view! { <view::panel_path::PanelPath vm=vm.clone()/> }.into_any());
    mount("calming-slot", view! { <view::calming_strip::CalmingStrip vm=vm.clone()/> }.into_any());
    mount("green-slot", view! { <view::green_strip::GreenStrip vm=vm.clone()/> }.into_any());
    mount("street-head-slot", view! { <view::page::StreetSummary vm=vm.clone()/> }.into_any());
    mount("street-transit-slot", view! { <view::transit_view::StreetTransit vm=vm.clone() ends=ends.clone()/> }.into_any());
    mount("speed-slot", locked(read_only, view! { <view::speed_view::SpeedLimit vm=vm.clone()/> }));
    mount("curb-tools-slot", locked(read_only, view! { <view::curb_tools::CurbTools vm=vm.clone()/> }));
    mount("stop-tools-slot", locked(read_only, view! { <view::stop_tools::StopTools vm=vm.clone()/> }));
    mount("calming-tools-slot", locked(read_only, view! { <view::calming_tools::CalmingTools vm=vm.clone()/> }));
    mount("green-tools-slot", locked(read_only, view! { <view::green_tools::GreenTools vm=vm.clone()/> }));
    mount("title-block", view! { <view::page::TitleBlock vm=vm.clone()/> }.into_any());
    mount("fit-slot", view! { <view::page::Fit vm=vm.clone()/> }.into_any());
    mount("fit-checks-slot", view! { <view::notes::FitChecks vm=vm.clone()/> }.into_any());
    mount("history", view! { <view::page::History vm=vm.clone()/> }.into_any());
    mount("scenario-slot", view! { <view::page::Scenarios vm=vm.clone()/> }.into_any());
    // built inside the mount, under its owner: the panel's keyed list (`For`) takes the owner it is made in
    let claims_vm = vm.clone();
    leptos::mount::mount_to(at("claims-slot"), move || view! { <view::page::Claims vm=claims_vm/> }).forget();
    mount("add", view! { <view::add_menu::AddMenu vm=vm.clone()/> }.into_any());
    mount("transform-slot", view! { <view::transform::TransformDialog vm=vm.clone()/> }.into_any());
    mount("eye-slot", view! { <view::eye::StreetEye vm=vm.clone()/> }.into_any());
    mount("clock-slot", view! { <view::page::Clock vm=vm.clone()/> }.into_any());
    mount("time-note", view! { <view::page::TimeNote vm=vm.clone()/> }.into_any());
    mount("welcome-slot", view! { <view::page::Welcome vm=vm.clone()/> }.into_any());
    mount("inspector", locked(read_only, view! { <view::inspector::StreetInspector vm=vm.clone()/> }));
    mount("impact", view! { <view::notes::LastChange vm=vm.clone()/> }.into_any());
    mount("space", view! { <view::notes::Space vm=vm.clone()/> }.into_any());
    mount("cap", view! { <view::notes::Capacity vm=vm.clone()/> }.into_any());
    mount("space-bars", view! { <view::notes::SpaceBars vm=vm.clone()/> }.into_any());
    mount("cap-figure", view! { <view::notes::CapacityFigure vm=vm.clone()/> }.into_any());
    mount("goal-slot", view! { <view::notes::GoalGuide vm=vm.clone()/> }.into_any());
    mount("checks", view! { <view::notes::Checks vm=vm.clone()/> }.into_any());
    mount("checks-fold-slot", view! { <view::notes::PassingChecks vm=vm.clone()/> }.into_any());
    mount("atlas-source", view! { <view::notes::AtlasSource vm=vm.clone()/> }.into_any());
    mount("revs", view! { <view::notes::Revisions vm=vm.clone()/> }.into_any());
}

/// The street comparison page's street half (`street/view/compare.rs`), mounted into `#compare-slot`: the two designs
/// of `vm`, side by side and read-only. Gives the view-model, for the shell to tell it the units chosen; none where the
/// page has no slot, and nothing is mounted. The caller (`lib.rs::mount_compare`) runs
/// `any_spawner::Executor::init_wasm_bindgen()` first, as every `mount_*` must.
pub fn mount_compare_street(vm: Rc<vm::compare::StreetCompareVm>) -> Option<Rc<dyn cityloom_util_design::compare::CompareHost>> {
    let slot = leptos::prelude::document().get_element_by_id("compare-slot")?;
    let host: Rc<dyn cityloom_util_design::compare::CompareHost> = vm.clone();
    let slot: HtmlElement = slot.unchecked_into();
    leptos::mount::mount_to(slot, move || view! { <view::compare::StreetCompare vm=vm/> }).forget();
    Some(host)
}
