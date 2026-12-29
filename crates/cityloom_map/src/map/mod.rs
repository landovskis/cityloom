//! The city map page: the whole city drawn on a MapLibre map to pan,
//! zoom and choose a street or junction from. MapLibre draws the map and takes the
//! pointer (`web/mapcanvas.js`, reached through the `Mapper` port); the view-model,
//! the places it hands the map, and the views around the map live here.

pub mod model;
#[cfg(any(test, feature = "testing"))]
pub mod view;
#[cfg(not(any(test, feature = "testing")))]
mod view;
#[cfg(any(test, feature = "testing"))]
pub mod vm;
#[cfg(not(any(test, feature = "testing")))]
mod vm;
pub use vm::MapTransit;
pub use vm::PresentationPanel;
pub use vm::plan::MapPlan;

use std::rc::Rc;

use leptos::prelude::*;
use leptos::web_sys::HtmlElement;
use wasm_bindgen::prelude::*;

use crate::place::loader::Loader;
use crate::shared::i18n::Resources;
use crate::shared::platform::browser_ports;
use crate::shared::ports::Ports;
use crate::shell::ShellPorts;

/// What the map page says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// Makes the presentation panel the map leads to, from the page's ports and words: the composition root's, since what
/// the panel reads belongs to slices the map does not put together.
pub type MakePanel = Box<dyn Fn(Ports, Rc<crate::shared::i18n::I18n>) -> Rc<dyn vm::PresentationPanel>>;

/// The map page as the script sees it: what the pages around it ask of it. The About page's has no presentation panel.
#[wasm_bindgen]
pub struct MapPage(Rc<vm::MapVm>, Rc<crate::shared::i18n::I18n>, ShellPorts, Option<MakePanel>);

impl MapPage {
    /// What a press on the category rail does with this map: it keeps the selection and the last change's Undo for
    /// the page the rail opens.
    pub fn leaving(&self) -> std::rc::Rc<dyn Fn(&'static str)> {
        let vm = self.0.clone();
        std::rc::Rc::new(move |file| vm.hand_over(file))
    }
}

impl MapPage {
    /// What hands the map its area's transit facts, once the composition root has made them, which may be after the
    /// page is drawn, or never. A map gone by then takes nothing.
    pub fn transit_taker(&self) -> impl FnOnce(Rc<dyn MapTransit>) + 'static {
        let vm = Rc::downgrade(&self.0);
        move |transit| {
            if let Some(vm) = vm.upgrade() {
                vm.set_transit(transit);
            }
        }
    }
}

/// What the design review report is made from, asked of the map when a report is wanted.
#[derive(Clone)]
pub struct ReportInputs(Rc<vm::MapVm>);

impl ReportInputs {
    /// Lends what the map has worked out, as it stands now, to `f`.
    pub fn with<R>(&self, f: impl FnOnce(&model::report_input::ReportInput) -> R) -> R {
        self.0.with_report_input(f)
    }
}

impl MapPage {
    pub fn report_inputs(&self) -> ReportInputs {
        ReportInputs(self.0.clone())
    }
}

#[wasm_bindgen]
impl MapPage {
    /// Binds the shell every page shares (settings menu, sidebars, notes tabs)
    /// to this page.
    pub fn mount_shell(&self) {
        // The map has no left sidebar (its area rules are a level of the details), so its name is never said.
        crate::shell::mount(self.2.clone(), self.1.clone(), self.0.clone(), "details-details", crate::shell::NotesAtStart::OpenWhenRoomy);
    }

    /// Binds the Share menu's Download report item (`#report`, made by the shell's `mount_shell`) to the report's
    /// download. The shell's own listener on the same button closes the menu.
    pub fn bind_report(&self) {
        use wasm_bindgen::JsCast;
        let Some(button) = leptos::prelude::document().get_element_by_id("report") else { return };
        let vm = self.0.clone();
        let cb = Closure::<dyn FnMut()>::new(move || vm.download_report());
        let _ = button.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    /// Draws the presentation panel into the map's details and lets the map lead to it and add the place shown.
    /// `web/map.js` calls it once the page's shell is bound.
    pub fn bind_presentation(&self) {
        if let Some(make) = &self.3 {
            self.0.set_presentation(make(self.0.ports(), self.1.clone()));
        }
    }

    /// The About page's city: its roads have been got (`prepare_city`), so the city behind the About card and the
    /// line saying how it stands are drawn. Until then the page shows its words and no city, so they are not kept
    /// waiting for the roads.
    pub fn mount_city(&self) {
        self.0.reopen();
        let vm = self.0.clone();
        let at =
            |id: &str| -> HtmlElement { leptos::prelude::document().get_element_by_id(id).unwrap_or_else(|| panic!("the page has no #{id}")).unchecked_into() };
        leptos::mount::mount_to(at("hero-map-slot"), {
            let vm = vm.clone();
            move || view! { <view::home::HeroMap vm=vm.clone()/> }.into_any()
        })
        .forget();
        leptos::mount::mount_to(at("hero-facts-slot"), move || view! { <view::home::HeroFacts vm=vm.clone()/> }.into_any()).forget();
    }
}

/// Draws a map page, with the goals and checks of `tools`, into the elements it keeps for it and hands back what the script needs to reach it.
/// `ports` are the page's project's, with its map, and `i18n` its words; `shell` is what its shell is handed, and
/// `panel` what `MapPage::bind_presentation` makes the presentation panel with. A page given no verdicts or no goals
/// keeps no element for them. The page's entry point (`lib.rs`, `mount_map`) calls it, having run `any_spawner::Executor::init_wasm_bindgen()`.
pub fn draw_page(ports: Ports, i18n: Rc<crate::shared::i18n::I18n>, shell: ShellPorts, panel: MakePanel, tools: model::tools::Tools) -> MapPage {
    // The roads around the place, as kept with its roads, fetched only when they are not; drawn as context.
    let store = crate::city::store::CityStore::current(ports.storage.clone(), crate::project::context::area_of(&*ports.storage));
    let context = Loader::new(ports.clone());
    let vm = vm::MapVm::new(ports, i18n.clone(), shell.version);
    let (verdicts, goals) = (tools.verdicts, !tools.goals.is_empty());
    vm.set_tools(tools);
    // What `prepare_city` found, said then and shown here where the map has no roads to draw.
    vm.set_why_no_roads(crate::place::why_no_roads());
    vm.attach();
    vm.take_over();
    let at =
        |id: &str| -> HtmlElement { leptos::prelude::document().get_element_by_id(id).unwrap_or_else(|| panic!("the page has no #{id}")).unchecked_into() };
    let mount = |id: &str, view: AnyView| {
        leptos::mount::mount_to(at(id), move || view).forget();
    };
    mount("search-slot", view! { <view::SearchBox vm=vm.clone()/> }.into_any());
    mount("map-tools-slot", view! { <view::DesignSwitch vm=vm.clone()/><view::MapTools vm=vm.clone()/> }.into_any());
    mount("map-slot", view! { <view::MapView vm=vm.clone()/> }.into_any());
    mount("plan-key", view! { <view::Legend vm=vm.clone()/> }.into_any());
    mount("fit-slot", view! { <view::Status vm=vm.clone()/><view::ReportNotice vm=vm.clone()/> }.into_any());
    if verdicts {
        mount("checks-lead", view! { <view::ChecksLead vm=vm.clone()/> }.into_any());
        mount("checks-standard", view! { <view::ChecksStandard vm=vm.clone()/> }.into_any());
        mount("checks", view! { <view::Checks vm=vm.clone()/> }.into_any());
    }
    mount("changes-lead", view! { <view::ChangesLead vm=vm.clone()/> }.into_any());
    mount("changes", view! { <view::Changes vm=vm.clone()/> }.into_any());
    if goals {
        mount("goal-slot", view! { <view::goal_view::GoalGuide vm=vm.clone()/> }.into_any());
    }
    mount("map-path-slot", view! { <view::details::MapPath vm=vm.clone()/> }.into_any());
    mount("map-place-slot", view! { <view::details::PlacePane vm=vm.clone()/> }.into_any());
    mount("map-check-slot", view! { <view::network_view::NetworkCheckPane vm=vm.clone()/> }.into_any());
    mount("map-changes-row-slot", view! { <view::details::ChangesRow vm=vm.clone()/> }.into_any());
    mount("map-selection-row-slot", view! { <view::details::SelectionRow vm=vm.clone()/> }.into_any());
    mount("map-presentation-row-slot", view! { <view::details::PresentationRow vm=vm.clone()/> }.into_any());
    mount("map-areas-row-slot", view! { <view::details::AreasRow vm=vm.clone()/> }.into_any());
    mount("selection-slot", view! { <view::selection_view::SelectedStreets vm=vm.clone()/> }.into_any());
    mount("areas-slot", view! { <view::areas_view::Areas vm=vm.clone()/> }.into_any());
    mount("network-lead", view! { <view::network_view::NetworkLead vm=vm.clone()/> }.into_any());
    mount("network-slot", view! { <view::network_view::NetworkChecks vm=vm.clone()/> }.into_any());
    mount("map-transit-slot", view! { <view::details::TransitLayer vm=vm.clone()/><view::details::TransitLine vm=vm.clone()/> }.into_any());
    mount("title-block", view! { <view::TitleBlock vm=vm.clone()/><view::MapTitle vm=vm.clone()/> }.into_any());
    let weak = Rc::downgrade(&vm);
    context.context(&store, move |lines| {
        if let Some(vm) = weak.upgrade() {
            vm.show_context(lines);
        }
    });
    MapPage(vm, i18n, shell, Some(panel))
}

/// Draws the About page's window title and hands back what the page needs to reach it. The city behind the card and
/// how it stands come later, from `MapPage::mount_city`, once the area's roads are got. Called by the About page's
/// entry point (`lib.rs`, `mount_about`) with the page's one set of words, `i18n`.
pub fn mount_about(i18n: std::rc::Rc<crate::shared::i18n::I18n>, shell: ShellPorts) -> MapPage {
    // The About page shows the city of the project opened last (with none, the default area's, only read).
    let root = browser_ports();
    let ports = crate::project::context::peek(root.clone()).unwrap_or(root);
    let vm = vm::MapVm::new(ports, i18n.clone(), shell.version);
    let at =
        |id: &str| -> HtmlElement { leptos::prelude::document().get_element_by_id(id).unwrap_or_else(|| panic!("the page has no #{id}")).unchecked_into() };
    // The window title is the page's own and does not wait for the city; it renders nothing.
    let title = vm.clone();
    leptos::mount::mount_to(at("hero-facts-slot"), move || view! { <view::home::AboutTitle vm=title.clone()/> }.into_any()).forget();
    MapPage(vm, i18n, shell, None)
}
