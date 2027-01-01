//! CityLoom cross-section editor core, compiled to WebAssembly.
//!
//! The model owns every editing rule. The page only draws the view it
//! returns and relays pointer and keyboard input.

#![recursion_limit = "1024"]

pub use cityloom_account::account;
pub use cityloom_archive::archive;
pub use cityloom_city::city;
pub use cityloom_cycling::cycling;
pub use cityloom_junction::junction;
pub use cityloom_map::map;
pub use cityloom_place::place;
pub use cityloom_presentation::presentation;
pub use cityloom_presentation_junction::presentation_junction;
pub use cityloom_presentation_screen::presentation_screen;
pub use cityloom_presentation_street::presentation_street;
pub use cityloom_project::project;
pub use cityloom_reporting::reporting;
pub use cityloom_restriction::restriction;
pub use cityloom_share::share;
pub use cityloom_timeline::timeline;
pub use cityloom_transit::transit;

pub use cityloom_shell::shell;
pub use cityloom_standard_qc_mtl::standard_qc_mtl;
pub use cityloom_standard_qc_mtq::standard_qc_mtq;
pub use cityloom_standards::standards;
pub use cityloom_storage::sync;
pub use cityloom_street::street;

#[cfg(test)]
use cityloom_plugin::Plugin;
use cityloom_plugin::{Category, PluginKind, PluginRegistry};
use cityloom_registry::RegisteredMap;
use cityloom_util_draw_model::symbols;
use cityloom_util_text_model::atlas;
use cityloom_util_view::json::serialize as json;
use wasm_bindgen::prelude::*;

use cityloom_util_text_model::catalogue::{CURBS, DIRECTIONS, KINDS, MATERIALS, REGIONS};

/// The product's version, which this crate's is. It is handed to the slices: a slice's own crate has another.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Runs as the module loads. The design system's menus listen on the window, before anything a page mounts does, so that
/// Escape in an open menu closes it alone; a menu opens once the shell has bound what is in it (`shell::view`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() {
    design_system_cityloom::bind_menus();
    standards::shipped::register(cityloom_registry::STANDARDS);
}

/// The segment catalogue as JSON.
#[wasm_bindgen]
pub fn catalogue() -> String {
    json(&KINDS)
}

/// The surface and curb material tables as JSON.
#[wasm_bindgen]
pub fn materials() -> String {
    json(&serde_json::json!({ "surfaces": MATERIALS, "curbs": CURBS, "directions": DIRECTIONS, "regions": REGIONS }))
}

/// The hatch patterns of the pieces, surfaces and curbs, as JSON: `{HATCH, MATERIAL_HATCH, CURB_HATCH}`,
/// each from a name to its SVG `<pattern>`.
#[wasm_bindgen]
pub fn hatches() -> String {
    symbols::hatches_json()
}

/// The Transit Priority Atlas toolbox measures and where each is modelled, as JSON.
#[wasm_bindgen]
pub fn atlas() -> String {
    json(&atlas::MEASURES)
}

/// Says `text` to a screen reader.
#[wasm_bindgen]
pub fn say(text: &str) {
    cityloom_util_browser::live::say(text);
}

/// What the roads of a page are got with, from the page's own ports (root storage): the ports of the page's project,
/// without sending the page anywhere, and the words in the language the page starts in (the stored choice, else the
/// browser's; `detect` only reads, the page sets `<html lang>` itself later). With no project the root's, so the
/// default area's roads are got: only the roads are kept (shared by every project), no project's work.
#[cfg(any(target_arch = "wasm32", test))]
fn roads_ports_and_words(
    root: cityloom_util_ports_model::ports::Ports,
) -> (cityloom_util_ports_model::ports::Ports, std::rc::Rc<cityloom_util_text_model::i18n::I18n>) {
    let ports = project::context::peek(root.clone()).unwrap_or(root);
    let i18n = i18n_for(cityloom_util_text_model::i18n::detect(&ports));
    (ports, i18n)
}

/// `roads_ports_and_words` for the present page: the words are the presentation's, and the document says so.
#[cfg(any(target_arch = "wasm32", test))]
fn present_ports_and_words(
    root: cityloom_util_ports_model::ports::Ports,
) -> (cityloom_util_ports_model::ports::Ports, std::rc::Rc<cityloom_util_text_model::i18n::I18n>) {
    let ports = project::context::peek(root.clone()).unwrap_or(root);
    let locale = presentation_screen::present::page_language(&ports);
    ports.page.set_lang(locale.tag());
    (ports, i18n_for(locale))
}

/// Gets the roads of the area of the page's project before the page opens its city (`project::loading::prepare_city`,
/// which says what the promise resolves with). A map page says `keep_loader`: its loader then stays until the map has
/// drawn the streets.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn prepare_city(keep_loader: Option<bool>) -> js_sys::Promise {
    let (ports, i18n) = roads_ports_and_words(cityloom_util_browser::platform::browser_ports());
    project::loading::prepare_city(ports, i18n, keep_loader.unwrap_or(false))
}

/// The street editor on one street of the city of the page's project (`project::context`), which writes what is
/// made back to the city. Nothing when there is no such street (the page has then gone to its project's map), or
/// when the project is not here (the page has gone to the list). Put together here, where slices may meet: the project
/// slice says which project, the city holds the street (`CityBinding`, its `StreetHome`), the street slice edits it.
#[wasm_bindgen]
pub fn open_street(edge: u32) -> Option<street::Sheet> {
    open_street_in(cityloom_util_browser::platform::browser_ports(), edge)
}

/// `open_street` from the page's own ports (root storage).
pub fn open_street_in(ports: cityloom_util_ports_model::ports::Ports, edge: u32) -> Option<street::Sheet> {
    open_street_with_store(ports, edge).map(|(sheet, _)| sheet)
}

/// `open_street_in`, giving also the store the sheet's street reads and writes (tests read its area).
fn open_street_with_store(ports: cityloom_util_ports_model::ports::Ports, edge: u32) -> Option<(street::Sheet, city::store::CityStore)> {
    let root = ports.clone();
    let ports = project::context::open_page(ports)?;
    // The standards the browser chose are in force before the street is read: the checks and the widths a piece may
    // take follow them (none chosen: the built-in standards).
    standards::store::activate(ports.storage.clone());
    let store = city::store::CityStore::current(ports.storage.clone(), project::context::area_of(&*ports.storage));
    // No street is numbered 0: the page's script gives 0 for an address with no street.
    let found = (edge != 0).then(|| store.open()).and_then(|city| {
        let editor = city.street_editor(edge, store.region())?;
        let ends = street::StreetEnds { ends: city.street_ends(edge), neighbours: city.street_neighbours(edge) };
        Some((editor, ends, city))
    });
    let Some((editor, ends, city)) = found else {
        ports.navigator.replace(&cityloom_util_ports_model::project_id::link_for("map.html", &*ports.storage));
        return None;
    };
    // One instance for the page: the shell switches it and the street's words follow.
    let i18n = i18n_browser(&ports);
    let shell = shell_ports_over(&root, i18n.clone());
    let areas = restriction::on_street::HeldAreas::holding(&ports, &store, edge);
    let binding = city::binding::CityBinding::street(store.clone(), edge);
    let transit = transit::PlaceOnCity::street(&store, edge);
    let claimed = transit.taker();
    let vm = street::StreetVm::with_transit(
        ports.clone(),
        i18n.clone(),
        editor,
        Some(std::rc::Rc::new(binding)),
        std::rc::Rc::new(areas),
        std::rc::Rc::new(transit),
    );
    vm.watch_sync();
    let changed = vm.clone();
    watch_other_tabs(&ports, move || changed.changed_elsewhere());
    let sheet = street::Sheet::new(vm, ends, shell::tray::chosen_tab(), shell);
    // One view-model of the facts for the claims and the page's section, so the server is asked once.
    let (listed, road, frame) = (sheet.transit_taker(), road_of_street(&store, edge), store.area().bounds().frame());
    transit_facts(ports, i18n, store.area().clone(), move |facts| {
        claimed(facts);
        listed(std::rc::Rc::new(TransitOnStreet { facts, edge, road, city, frame }));
    });
    Some((sheet, store))
}

/// The street half of the comparison page: the designs of street `edge` of the city of the page's project, read-only.
/// `ports` are already scoped to the project (`project::context::peek`); nothing is written. None when the street cannot
/// be opened (not a street of the city), and nothing is mounted.
fn compare_street(
    ports: cityloom_util_ports_model::ports::Ports,
    i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>,
    edge: u32,
) -> Option<std::rc::Rc<dyn cityloom_util_design::compare::CompareHost>> {
    street::mount_compare_street(compare_street_vm(ports, i18n, edge)?)
}

/// `compare_street`'s view-model, before it is mounted (tests read it on the host).
fn compare_street_vm(
    ports: cityloom_util_ports_model::ports::Ports,
    i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>,
    edge: u32,
) -> Option<std::rc::Rc<street::StreetCompareVm>> {
    standards::store::activate(ports.storage.clone());
    let store = city::store::CityStore::current(ports.storage.clone(), project::context::area_of(&*ports.storage));
    let areas = restriction::on_street::HeldAreas::holding(&ports, &store, edge);
    let binding = city::binding::CityBinding::street(store, edge);
    street::StreetCompareVm::new(ports, i18n, std::rc::Rc::new(binding), std::rc::Rc::new(areas))
}

/// Whether the city of the page's project (`project::context`) has junction `node`. Where it has not, the page has
/// gone to that project's map; where the project is not here, to the list.
#[wasm_bindgen]
pub fn enter_junction(node: u32) -> bool {
    enter_junction_in(cityloom_util_browser::platform::browser_ports(), node)
}

/// `enter_junction` from the page's own ports (root storage).
pub fn enter_junction_in(ports: cityloom_util_ports_model::ports::Ports, node: u32) -> bool {
    let Some(ports) = project::context::enter(ports) else { return false };
    // No junction is numbered 0: the page's script gives 0 for an address with no junction.
    let here =
        node != 0 && city::store::CityStore::current(ports.storage.clone(), project::context::area_of(&*ports.storage)).open().junction_name(node).is_some();
    if !here {
        ports.navigator.replace(&cityloom_util_ports_model::project_id::link_for("map.html", &*ports.storage));
    }
    here
}

/// The page of junction `node` when the streets that meet there can no longer be drawn as a junction: it says
/// so under the junction's name, and keeps the shell every page shares (the settings menu and the sidebars). Put
/// together here, where slices may meet: the city names the junction, the junction slice says it cannot be drawn.
#[wasm_bindgen]
pub fn mount_bare_shell(node: u32) {
    // Components create effects as they are built, before any is mounted.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    // `open_junction` already watches for the project's removal.
    let Some(ports) = project::context::enter(cityloom_util_browser::platform::browser_ports()) else { return };
    let project = ports.storage.project();
    let map = cityloom_util_ports_model::project_id::link_for("map.html", &*ports.storage);
    let i18n = i18n_browser(&ports);
    let name = city::store::CityStore::current(ports.storage.clone(), project::context::area_of(&*ports.storage)).open().junction_name(node);
    junction::mount_stuck(i18n.clone(), name, map);
    shell::mount(shell_ports(i18n.clone()), i18n, std::rc::Rc::new(shell::Bare::in_project(project)), "details-details", shell::NotesAtStart::Closed);
}

/// The junction editor on one junction of the city of the page's project, which writes what is made back to the
/// city. Nothing when there is no such junction or it cannot be drawn with the streets as they now are, or when the
/// project is not here (the page has then gone to the list). Put together here, where slices may meet: the project
/// slice says which project, the city holds the junction (`CityBinding`, its `JunctionHome`), the junction slice
/// edits it.
#[wasm_bindgen]
pub fn open_junction(node: u32) -> Option<junction::Editor> {
    open_junction_in(cityloom_util_browser::platform::browser_ports(), node)
}

/// `open_junction` from the page's own ports (root storage).
pub fn open_junction_in(ports: cityloom_util_ports_model::ports::Ports, node: u32) -> Option<junction::Editor> {
    open_junction_with_store(ports, node).map(|(editor, _)| editor)
}

/// What a page does when another tab writes a key of the browser's storage (None: all of it was cleared): once its writes
/// to the designs of the page's project pause, `changed`. A tab writes many at once (a corridor on the map), and each
/// `changed` reads the city.
fn other_tab_wrote(ports: &cityloom_util_ports_model::ports::Ports, changed: impl Fn() + 'static) -> impl Fn(Option<&str>) + 'static {
    let key = city::edits::EDITS_KEY;
    let key = ports.storage.project().map_or_else(|| key.to_string(), |project| cityloom_util_ports_model::scoped::kept_under(key, &project));
    let settled = cityloom_util_ports_model::keeper::Keeper::new(
        ports.scheduler.clone(),
        move || {
            changed();
            true
        },
        || {},
    );
    move |wrote| {
        if wrote.is_none_or(|wrote| wrote == key) {
            settled.touch();
        }
    }
}

/// Has `changed` called when another tab writes the designs of the page's project (`other_tab_wrote`).
fn watch_other_tabs(ports: &cityloom_util_ports_model::ports::Ports, changed: impl Fn() + 'static) {
    let heard = other_tab_wrote(ports, changed);
    #[cfg(target_arch = "wasm32")]
    leptos::prelude::window_event_listener(leptos::ev::storage, move |e: leptos::web_sys::StorageEvent| heard(e.key().as_deref()));
    #[cfg(not(target_arch = "wasm32"))]
    drop(heard);
}

/// `open_junction_in`, giving also the store the editor's junction reads and writes (tests read its area).
fn open_junction_with_store(ports: cityloom_util_ports_model::ports::Ports, node: u32) -> Option<(junction::Editor, city::store::CityStore)> {
    let root = ports.clone();
    let ports = project::context::open_page(ports)?;
    // The standards profile the street page uses, in force before any junction is read, so both pages agree.
    standards::store::activate(ports.storage.clone());
    let store = city::store::CityStore::current(ports.storage.clone(), project::context::area_of(&*ports.storage));
    let junction = store.open().junction_editor(node, store.region())?;
    let i18n = i18n_browser(&ports);
    let shell = shell_ports_over(&root, i18n.clone());
    let binding = city::binding::CityBinding::junction(store.clone(), node);
    let transit = transit::PlaceOnCity::junction(&store, node);
    let claimed = transit.taker();
    let vm = junction::JunctionVm::with_transit(ports.clone(), i18n.clone(), junction, Some(std::rc::Rc::new(binding)), std::rc::Rc::new(transit));
    vm.watch_sync();
    let changed = vm.clone();
    watch_other_tabs(&ports, move || changed.changed_elsewhere());
    let editor = junction::Editor::new(vm, shell::tray::chosen_tab(), shell);
    // One view-model of the facts for the claims and the page's list, so the server is asked once.
    let (listed, places) = (editor.transit_taker(), places_of_junction(&store, node));
    transit_facts(ports, i18n, store.area().clone(), move |facts| {
        claimed(facts);
        listed(std::rc::Rc::new(TransitOnJunction { facts, places }));
    });
    Some((editor, store))
}

/// The junction half of the comparison page: the designs of junction `node` of the city of the page's project, side by
/// side and read-only. `ports` are already scoped to the project (`project::context::peek`); nothing is written. None
/// when the junction cannot be opened (not a junction of the city, or not drawable with its streets as they now are),
/// and nothing is mounted.
fn compare_junction(
    ports: cityloom_util_ports_model::ports::Ports,
    i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>,
    node: u32,
) -> Option<std::rc::Rc<dyn cityloom_util_design::compare::CompareHost>> {
    junction::mount_compare_junction(compare_junction_vm(ports, i18n, node)?)
}

/// `compare_junction`'s view-model, before it is mounted (tests read it on the host). The project's standards profile
/// is activated first, as for the street's comparison, so both designs are checked under the figures the project's
/// other pages use.
fn compare_junction_vm(
    ports: cityloom_util_ports_model::ports::Ports,
    i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>,
    node: u32,
) -> Option<std::rc::Rc<junction::JunctionCompareVm>> {
    standards::store::activate(ports.storage.clone());
    let store = city::store::CityStore::current(ports.storage.clone(), project::context::area_of(&*ports.storage));
    let binding = city::binding::CityBinding::junction(store, node);
    junction::JunctionCompareVm::new(ports, i18n, std::rc::Rc::new(binding))
}

/// Draws the Profiles section into the street page's `#standards-slot`: the browser's standards profiles, to create,
/// edit, choose, export, import and remove. The street's checks are drawn again whenever one changes. The street page's
/// script calls it after `mount_street_page`.
#[wasm_bindgen]
pub fn mount_standards(sheet: &street::Sheet) {
    use wasm_bindgen::JsCast;
    // Components create effects as they are built, before any is mounted.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let Some(slot) = leptos::prelude::document().get_element_by_id("standards-slot").and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok()) else {
        return;
    };
    let vm = sheet.view_model();
    let (for_units, for_change) = (vm.clone(), vm.clone());
    // A choice is the page's project's (CLM-113); an edit of an own profile reaches every one of the person's projects
    // using it, never a copy of a shared design.
    let root = cityloom_util_browser::platform::browser_ports().storage;
    let copies = root.clone();
    let ports = project::context::peek(cityloom_util_browser::platform::browser_ports()).unwrap_or_else(cityloom_util_browser::platform::browser_ports);
    standards::mount_profiles(
        slot,
        ports,
        root,
        std::rc::Rc::new(move |id: &str| !project::copies::is_copy(&*copies, id)),
        vm.i18n().clone(),
        std::rc::Rc::new(move || for_units.units()),
        std::rc::Rc::new(move || {
            use leptos::prelude::Update;
            for_change.version().update(|v| *v = v.wrapping_add(1));
        }),
    );
}

/// The home page as its script sees it: the list of projects (`project`), and nothing else. It is in no project.
#[wasm_bindgen]
pub struct HomePage(std::rc::Rc<cityloom_util_text_model::i18n::I18n>);

#[wasm_bindgen]
impl HomePage {
    /// Binds the shell every page shares (settings menu, sign-in menu, language) to this page.
    pub fn mount_shell(&self) {
        shell::mount(shell_ports(self.0.clone()), self.0.clone(), std::rc::Rc::new(shell::Bare::default()), "details-details", shell::NotesAtStart::Open);
    }
}

/// Draws the home page, the list of projects, which first moves the work kept from before projects into the first
/// project, in one set of words the shell switches.
#[wasm_bindgen]
pub fn mount_projects() -> HomePage {
    // Components create effects as they are built, before any is mounted.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let ports = cityloom_util_browser::platform::browser_ports();
    let i18n = i18n_browser(&ports);
    // A project's share links made here end before it does (#221): the share slice keeps them.
    let links = std::rc::Rc::new(share::links::ProjectShares::new(ports.clone()));
    project::mount_list(ports, i18n.clone(), links, presentation_document());
    HomePage(i18n)
}

use map::MapPage;

/// Draws the city map page of the page's project (`project::context`) into the elements it keeps for it, on the map
/// the script made, and hands back what the script needs to reach it. Nothing where the project is not here: the page
/// has then gone to the list. Put together here, where slices may meet: the project slice says which project, the map
/// slice draws it.
#[wasm_bindgen]
pub fn mount_map(canvas: cityloom_util_browser::platform::MapCanvas) -> Option<MapPage> {
    // Components create effects as they are built, before any is mounted.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let ports = project::context::open_page(cityloom_util_browser::platform::browser_ports())?;
    let ports = cityloom_util_ports_model::ports::Ports { mapper: std::rc::Rc::new(cityloom_util_browser::platform::BrowserMapper::new(canvas)), ..ports };
    // One instance for the page: the shell switches it and the map's words follow.
    let i18n = i18n_browser(&ports);
    let shell = shell_ports(i18n.clone());
    let (category, tools, rail) = map_page(&ports.page.path(), cityloom_registry::MAPS);
    // Before the map is drawn, so that it measures the rail, and before the shell binds, which rewrites its links. The
    // map a press carries from is there by the time there is a press.
    let drawn: std::rc::Rc<std::cell::OnceCell<shell::Leaving>> = std::rc::Rc::default();
    let leaving = drawn.clone();
    mount_rail(
        rail,
        category,
        i18n.clone(),
        std::rc::Rc::new(move |file| {
            if let Some(leaving) = leaving.get() {
                leaving(file);
            }
        }),
    );
    let area = city::store::CityStore::current(ports.storage.clone(), project::context::area_of(&*ports.storage)).area().clone();
    let page = map::draw_page(ports.clone(), i18n.clone(), shell, Box::new(presentation_panel), tools);
    let _ = drawn.set(page.leaving());
    let inputs = page.report_inputs();
    reporting::mount_report(reporting::ReportVm::new(ports.clone(), i18n.clone(), VERSION, Box::new(move |f| inputs.with(|input| f(input)))));
    transit_notice(ports, i18n, area, page.transit_taker());
    Some(page)
}

/// Draws the rail of the editor's categories into the place each map page keeps for it.
fn mount_rail(items: Vec<shell::RailItem>, current: Category, i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>, leaving: shell::Leaving) {
    use wasm_bindgen::JsCast;
    let slot = leptos::prelude::document().get_element_by_id("rail-slot").expect("the page has no #rail-slot");
    leptos::mount::mount_to(slot.unchecked_into::<leptos::web_sys::HtmlElement>(), move || {
        leptos::view! { <shell::CategoryRail items=items current=current i18n=i18n leaving=leaving/> }
    })
    .forget();
}

/// What the map page at `path` shows, and the rail on it: a travel plugin's map file shows what that plugin lists, and any
/// other path the streets map.
pub(crate) fn map_page(path: &str, maps: &[RegisteredMap<'_>]) -> (Category, map::model::tools::Tools, Vec<shell::RailItem>) {
    use map::model::tools::Tools;
    let travel = |category| maps.iter().find(|p| p.owner.kind() == PluginKind::Travel(category));
    let streets = travel(Category::Streets).expect("a streets map plugin");
    let rail = [Category::Streets, Category::Transit, Category::Cycling]
        .map(|category| shell::RailItem { category, file: travel(category).unwrap_or(streets).map.map_file() })
        .to_vec();
    let file = path.split(['?', '#']).next().and_then(|path| path.rsplit('/').next()).unwrap_or_default();
    let (category, plugin) = maps
        .iter()
        .filter(|p| p.map.map_file() == file)
        .find_map(|p| match p.owner.kind() {
            PluginKind::Travel(category) => Some((category, p)),
            _ => None,
        })
        .unwrap_or((Category::Streets, streets));
    let map = plugin.map.tools();
    (category, Tools { verdicts: map.verdicts, ..Tools::only(map.goals, map.checks, map.title) }, rail)
}

/// Draws the Account page and loads the account (`account::draw_page`). It is in no project.
#[wasm_bindgen]
pub fn mount_account() -> account::AccountPage {
    // Components create effects as they are built, before any is mounted.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let ports = cityloom_util_browser::platform::browser_ports();
    let i18n = i18n_browser(&ports);
    let shell = account_shell_ports(&ports, i18n.clone());
    account::draw_page(ports, i18n, shell, presentation_document())
}

/// What the Account page's shell is handed, after moving the work from before projects into the first project. The page
/// is in no project and syncs as soon as its shell knows who is signed in, and a sign-in comes back here: so the work is
/// moved first, as on the home page, before the ports (the export is of the project found then) or anything else of the
/// page is built.
fn account_shell_ports(root: &cityloom_util_ports_model::ports::Ports, i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>) -> shell::ShellPorts {
    project::migrate::move_legacy_work(&root.storage, &i18n);
    shell_ports_over(root, i18n)
}

/// The city the presentation panel names its places in: that of the map page's project, in the area its record names.
fn panel_city(ports: &cityloom_util_ports_model::ports::Ports) -> city::store::CityStore {
    city::store::CityStore::current(ports.storage.clone(), project::context::area_of(&*ports.storage))
}

/// Whether the page's project is a copy of a shared design, which the presentation panel words a missing photo by.
fn copy_check(ports: &cityloom_util_ports_model::ports::Ports) -> presentation::Copied {
    let storage = ports.storage.clone();
    std::rc::Rc::new(move || storage.project().is_some_and(|id| project::copies::is_copy(&*storage, &id)))
}

/// The presentation panel as the map reaches it.
struct PanelOnMap(std::rc::Rc<presentation::PanelVm>);

impl map::PresentationPanel for PanelOnMap {
    fn shown(&self) {
        self.0.shown();
    }

    fn add(&self, key: Option<&str>) {
        self.0.shown();
        self.0.add_picked(key);
    }

    fn summary(&self) -> String {
        self.0.summary()
    }
}

/// The presentation panel the map page makes (`map::MakePanel`), drawn into the map's details.
fn presentation_panel(
    ports: cityloom_util_ports_model::ports::Ports,
    i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>,
) -> std::rc::Rc<dyn map::PresentationPanel> {
    let store = panel_city(&ports);
    let copied = copy_check(&ports);
    let format = presentation_screen::ScreenFormat::new(ports.clone(), i18n.clone(), store.area().clone());
    std::rc::Rc::new(PanelOnMap(presentation::mount_panel(ports, i18n, store, copied, format)))
}

/// The transit facts as the map reaches them, with what puts them on the city's streets.
struct TransitOnMap {
    facts: transit::TransitVm,
    /// The roads the city's street numbers stand for.
    ids: city::ids::PlaceIds,
    /// The roads kept for the area, its frame and the street each road became: what the route checks read.
    network: cityloom_streetsmodel::Network,
    frame: cityloom_streetsmodel::Frame,
    streets: std::collections::BTreeMap<cityloom_streetsmodel::RoadId, (u32, i32)>,
    /// The routes last made, with the revision of the facts they were made from: every network check asks for them.
    routes: std::cell::RefCell<Option<(u32, Routes)>>,
}

type Routes = std::rc::Rc<Vec<cityloom_transitmodel::routes::RouteRead>>;

impl map::MapTransit for TransitOnMap {
    fn notice(&self) -> Option<String> {
        self.facts.notice()
    }

    fn timetable(&self) -> bool {
        self.facts.timetable()
    }

    fn street(&self, uid: u32) -> Option<cityloom_transitmodel::map::MapStreet> {
        let street = self.facts.street(self.ids.road(uid)?)?;
        let openstreetmap = street.provider == transit::model::Provider::OpenStreetMap;
        let mut routes: Vec<_> = street
            .routes
            .into_iter()
            .map(|route| cityloom_transitmodel::map::MapRoute {
                id: route.id,
                reference: if route.reference.is_empty() { route.name } else { route.reference },
                agency: route.agency,
                fetched: route.source.map(|source| source.date),
                buses_per_hour: route.buses_per_hour.map(|(forward, backward)| std::array::from_fn(|period| forward[period] + backward[period])),
            })
            .collect();
        // OpenStreetMap commonly maps a relation for each direction or variant of a route, and their rows would read
        // the same: one is kept for each number (or name, where there is none) and agency.
        if openstreetmap {
            let mut listed = std::collections::BTreeSet::new();
            routes.retain(|route| listed.insert((route.reference.clone(), route.agency.clone())));
        }
        Some(cityloom_transitmodel::map::MapStreet { routes, openstreetmap })
    }

    fn routes(&self) -> Routes {
        let revision = self.facts.revision();
        if let Some((made_at, routes)) = &*self.routes.borrow()
            && *made_at == revision
        {
            return routes.clone();
        }
        let (street, junction) = (|road| self.facts.street(road).map(road_transit), |node| passages(self.facts.junction(node)));
        let routes = std::rc::Rc::new(cityloom_transitmodel::routes::routes(&self.network, &self.frame, &self.streets, street, junction));
        *self.routes.borrow_mut() = Some((revision, routes.clone()));
        routes
    }
}

/// The road of the network kept for `store`'s area that street `edge` of its city was made of.
fn road_of_street(store: &city::store::CityStore, edge: u32) -> Option<cityloom_streetsmodel::Road> {
    let network = store.network()?;
    let id = city::ids::place_ids(&network).road(edge)?;
    network.roads.into_iter().find(|road| road.edge.id == id)
}

/// Where junction `node` of `store`'s city lies on the network kept for its area.
struct JunctionPlaces {
    node: cityloom_streetsmodel::NodeId,
    ids: city::ids::PlaceIds,
    roads: Vec<cityloom_streetsmodel::Road>,
}

/// None where the network kept for the area has no node for the junction: nothing is then said of it.
fn places_of_junction(store: &city::store::CityStore, node: u32) -> Option<JunctionPlaces> {
    let network = store.network()?;
    let ids = city::ids::place_ids(&network);
    Some(JunctionPlaces { node: ids.node(node)?, ids, roads: network.roads })
}

/// Which of a route's two figures, forward (0) or backward (1), comes to `node` by the road `edge`.
fn way_towards(edge: &cityloom_streetsmodel::Edge, node: cityloom_streetsmodel::NodeId) -> Option<usize> {
    // A loop road's one arm is its first end.
    if edge.from == node { Some(1) } else { (edge.to == node).then_some(0) }
}

/// The transit facts as the junction page reaches them: the ways through its node, naming the city's streets.
struct TransitOnJunction {
    facts: transit::TransitVm,
    places: Option<JunctionPlaces>,
}

impl junction::JunctionTransitSource for TransitOnJunction {
    fn timetable(&self) -> Option<bool> {
        self.facts.known().then(|| self.facts.timetable())
    }

    fn passages(&self) -> Option<Vec<junction::model::transit_facts::TransitPassage>> {
        if !self.facts.known() {
            return None;
        }
        let Some(places) = &self.places else { return Some(Vec::new()) };
        let routes = self.facts.junction(places.node).map(|found| found.routes).unwrap_or_default();
        Some(routes.iter().map(|route| self.passage(places, route)).collect())
    }

    fn arm_buses(&self, street: u32) -> Option<f64> {
        if !self.facts.known() {
            return None;
        }
        let places = self.places.as_ref()?;
        let id = places.ids.road(street)?;
        let road = places.roads.iter().find(|r| r.edge.id == id)?;
        let found = self.facts.street(id).filter(|s| s.provider == transit::model::Provider::Feed && !s.routes.is_empty())?;
        // weekday mornings, the way that comes to the junction; a sum missing a route would be too low, so there is none
        let way = way_towards(&road.edge, places.node)?;
        found.routes.iter().try_fold(0.0, |sum, route| {
            let (forward, backward) = route.buses_per_hour?;
            Some(sum + [forward, backward][way][0])
        })
    }
}

impl TransitOnJunction {
    fn passage(&self, places: &JunctionPlaces, route: &transit::model::JunctionRoute) -> junction::model::transit_facts::TransitPassage {
        use junction::model::transit_facts::PassageTurn;
        // A route's id is its feed's own. One with no number goes by its name, which its streets' facts give.
        let listed = || {
            let feed = &route.source.as_ref()?.feed;
            [route.from, route.to]
                .into_iter()
                .flatten()
                .filter_map(|road| self.facts.street(road))
                .find_map(|street| street.routes.into_iter().find(|r| r.id == route.id && r.source.as_ref().is_some_and(|s| s.feed == *feed)))
        };
        let reference = if route.reference.is_empty() { listed().map(|r| r.name).unwrap_or_default() } else { route.reference.clone() };
        let street = |road: Option<cityloom_streetsmodel::RoadId>| road.and_then(|road| places.ids.street_uid(road));
        junction::model::transit_facts::TransitPassage {
            reference,
            agency: route.agency.clone(),
            fetched: route.source.as_ref().map(|source| source.date.clone()),
            from: street(route.from),
            to: street(route.to),
            turn: route.turn.map(|turn| match turn {
                transit::model::TurnKind::Straight => PassageTurn::Straight,
                transit::model::TurnKind::Left => PassageTurn::Left,
                transit::model::TurnKind::Right => PassageTurn::Right,
                transit::model::TurnKind::UTurn => PassageTurn::UTurn,
            }),
            buses_per_hour: route.buses_per_hour,
        }
    }
}

/// The transit facts as the street page reaches them: what is said of its road, with each stop placed along the street.
struct TransitOnStreet {
    facts: transit::TransitVm,
    /// The street's number, and the city and frame that place a stop along it.
    edge: u32,
    city: city::model::City,
    frame: cityloom_streetsmodel::Frame,
    /// None where the network kept for the area has no road for the street: nothing is then said of it.
    road: Option<cityloom_streetsmodel::Road>,
}

impl street::StreetTransitSource for TransitOnStreet {
    fn timetable(&self) -> Option<bool> {
        self.facts.known().then(|| self.facts.timetable())
    }

    fn street(&self) -> Option<street::model::TransitStreet> {
        if !self.facts.known() {
            return None;
        }
        let found = self.road.as_ref().and_then(|road| Some((road, self.facts.street(road.edge.id)?)));
        let Some((road, found)) = found else {
            return Some(street::model::TransitStreet { routes: Vec::new(), travel: Vec::new(), stops: Vec::new() });
        };
        let travel = found.travel.iter().map(|t| travel_of(t, &found.routes)).collect();
        Some(street::model::TransitStreet { routes: listed_routes(&found), travel, stops: self.stops(road, &found) })
    }
}

impl TransitOnStreet {
    /// The stops of `found` that are on `road`, or past an end of it (a cut street's piece is given those of the whole),
    /// each measured from the street's first end, which is the road's.
    fn stops(&self, road: &cityloom_streetsmodel::Road, found: &transit::model::StreetTransit) -> Vec<street::model::TransitStop> {
        found
            .stops
            .iter()
            .filter_map(|stop| {
                let [x_m, y_m] = self.frame.local(stop.lon, stop.lat);
                if !transit::model::past_an_end(road, (x_m, y_m)) && transit::model::off_the_road(road, (x_m, y_m)) {
                    return None;
                }
                // a route's id is its feed's own
                let of_feed = || found.routes.iter().filter(|r| r.source.as_ref().is_some_and(|source| source.feed == stop.source.feed));
                let serving: Vec<_> = stop.routes.iter().filter_map(|id| of_feed().find(|r| r.id == *id)).collect();
                // none where no route serves it: another route of the feed may be another agency's
                let agency = serving.first().map(|r| r.agency.clone()).unwrap_or_default();
                let mut named = std::collections::BTreeSet::new();
                let routes = serving.iter().map(|r| number(r)).filter(|n| named.insert(*n)).map(str::to_owned).collect();
                Some(street::model::TransitStop {
                    // a stop's id is its feed's own
                    id: format!("{}:{}", stop.source.feed, stop.id),
                    name: stop.name.clone(),
                    forward: stop.forward,
                    from_a_mm: self.city.along_street_mm(self.edge, x_m, y_m)?,
                    routes,
                    agency,
                    fetched: stop.source.date.clone(),
                })
            })
            .collect()
    }
}

/// A travel time as the street page lists it, under the agencies of its feed's routes here.
fn travel_of(travel: &transit::model::Travel, routes: &[transit::model::StreetRoute]) -> street::model::TransitTravel {
    let mut agencies: Vec<&str> = Vec::new();
    for route in routes.iter().filter(|r| r.source.as_ref().is_some_and(|source| source.feed == travel.source.feed)) {
        if !route.agency.is_empty() && !agencies.contains(&route.agency.as_str()) {
            agencies.push(&route.agency);
        }
    }
    street::model::TransitTravel { forward: travel.forward, seconds: travel.seconds, agency: agencies.join(", "), fetched: travel.source.date.clone() }
}

/// What riders know a route by: its number, or its name where it has none.
fn number(route: &transit::model::StreetRoute) -> &str {
    if route.reference.is_empty() { &route.name } else { &route.reference }
}

/// The routes of a road as the street page lists them, a table for each direction. OpenStreetMap commonly maps a relation
/// for each direction or variant of a route, so of those that would read the same in one table, one is kept.
fn listed_routes(found: &transit::model::StreetTransit) -> Vec<street::model::TransitRoute> {
    let openstreetmap = found.provider == transit::model::Provider::OpenStreetMap;
    let mut listed = std::collections::BTreeSet::new();
    found
        .routes
        .iter()
        .filter_map(|route| {
            let mut first = |way: bool| !openstreetmap || listed.insert((number(route), route.agency.as_str(), way));
            let (forward, backward) = (route.forward && first(true), route.backward && first(false));
            (forward || backward).then(|| street::model::TransitRoute {
                id: route.id.clone(),
                reference: route.reference.clone(),
                name: route.name.clone(),
                agency: route.agency.clone(),
                fetched: route.source.as_ref().map(|source| source.date.clone()),
                forward,
                backward,
                buses_per_hour: route.buses_per_hour,
            })
        })
        .collect()
}

/// What the route checks read of one road's facts.
fn road_transit(street: transit::model::StreetTransit) -> cityloom_transitmodel::routes::RoadTransit {
    use cityloom_transitmodel::routes::{RoadRoute, RoadStop, RoadTransit};
    RoadTransit {
        routes: street
            .routes
            .into_iter()
            .map(|r| RoadRoute {
                feed: r.source.map(|s| s.feed),
                id: r.id,
                reference: r.reference,
                name: r.name,
                agency: r.agency,
                forward: r.forward,
                backward: r.backward,
            })
            .collect(),
        stops: street
            .stops
            .into_iter()
            .map(|s| RoadStop { feed: s.source.feed, name: s.name, forward: s.forward, lon: s.lon, lat: s.lat, routes: s.routes })
            .collect(),
    }
}

/// The ways the facts say routes take through a junction.
fn passages(junction: Option<transit::model::JunctionTransit>) -> Vec<cityloom_transitmodel::routes::Passage> {
    junction
        .into_iter()
        .flat_map(|j| j.routes)
        .map(|r| cityloom_transitmodel::routes::Passage { feed: r.source.map(|s| s.feed), id: r.id, from: r.from, to: r.to })
        .collect()
}

/// How far past an area's box a tile is still asked for: a road belongs to the tile holding its midpoint, and the
/// margin of the metro tiles (`[margin]` of `cities/`) is as wide.
const TILE_MARGIN_M: f64 = 500.0;

/// Makes the transit facts of `area` for the map page's notice and layer (`transit_facts`) and hands them to `made`.
fn transit_notice(
    ports: cityloom_util_ports_model::ports::Ports,
    i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>,
    area: cityloom_util_place_model::area::Area,
    made: impl FnOnce(std::rc::Rc<dyn map::MapTransit>) + 'static,
) {
    let store = city::store::CityStore::for_area(ports.storage.clone(), area.clone());
    let frame = area.bounds().frame();
    transit_facts(ports, i18n, area, move |facts| {
        let network = store.network().unwrap_or_default();
        let (ids, streets) = (city::ids::place_ids(&network), city::import::road_streets(&network));
        made(std::rc::Rc::new(TransitOnMap { facts, ids, network, frame, streets, routes: Default::default() }));
    });
}

/// Makes the transit facts of `area`, whose roads are kept already (`prepare_city`), asks the server for newer ones and
/// hands them to `made`. An area with no date is asked by the tiles of the metro index its box, `TILE_MARGIN_M` wider,
/// touches, so they are made once the index has come, or has failed to (then only those kept are shown); a dated one
/// needs no index.
fn transit_facts(
    ports: cityloom_util_ports_model::ports::Ports,
    i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>,
    area: cityloom_util_place_model::area::Area,
    made: impl FnOnce(transit::TransitVm) + 'static,
) {
    let (dir, dated) = (cityloom_util_place_model::area::tiles_of(&area), area.data.is_some());
    let bounds = cityloom_util_place_model::area::Bounds::around(area.lat, area.lon, cityloom_util_place_model::area::HALF_M + TILE_MARGIN_M);
    let fetcher = ports.fetcher.clone();
    let make = move |tiles: Vec<String>| {
        let vm = transit::TransitVm::new(ports, area, tiles, i18n);
        vm.refresh();
        made(vm);
    };
    if dated {
        return make(Vec::new());
    }
    fetcher.fetch(
        &cityloom_util_place_model::tiles::index_url(dir),
        None,
        Box::new(move |index| {
            let index = index.ok().and_then(|body| cityloom_util_place_model::tiles::Index::parse(&body, dir).ok());
            make(index.map(|index| index.tiles_touching(bounds)).unwrap_or_default())
        }),
    );
}

/// The timeline page as its script sees it: the milestones of the project it is opened in (`timeline`).
#[wasm_bindgen]
pub struct TimelinePage {
    i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>,
    project: Option<String>,
}

#[wasm_bindgen]
impl TimelinePage {
    /// Binds the shell every page shares (settings menu, sign-in menu, language) to this page, in its project.
    pub fn mount_shell(&self) {
        shell::mount(
            shell_ports(self.i18n.clone()),
            self.i18n.clone(),
            std::rc::Rc::new(shell::Bare::in_project(self.project.clone())),
            "details-details",
            shell::NotesAtStart::Open,
        );
    }
}

/// Draws the timeline of the project the page is opened in (`project::context::open_page`). The page is put together
/// here, where slices may meet: the project slice says which project and what it is called, the timeline slice draws
/// its milestones. Where the project is not here the page has gone to the list, and there is nothing to draw.
#[wasm_bindgen]
pub fn mount_timeline() -> Option<TimelinePage> {
    // Components create effects as they are built, before any is mounted.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let ports = project::context::open_page(cityloom_util_browser::platform::browser_ports())?;
    let i18n = i18n_browser(&ports);
    let project = ports.storage.project();
    let name = project.as_deref().and_then(|id| project::context::find(&*ports.storage, id)).map(|p| p.name).unwrap_or_default();
    let context = timeline::Context { project_name: name, app_version: VERSION.to_string() };
    timeline::mount_timeline(ports, i18n.clone(), context);
    Some(TimelinePage { i18n, project })
}

/// The comparison page as its script sees it: two designs of one place of the project it is opened in, side by side.
#[wasm_bindgen]
pub struct ComparePage {
    i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>,
    project: Option<String>,
    host: std::rc::Rc<dyn cityloom_util_design::compare::CompareHost>,
}

#[wasm_bindgen]
impl ComparePage {
    /// Binds the shell every page shares (settings menu, sign-in menu, language) to this page, in its project: the
    /// units chosen go to the comparison. The shell says by itself that the page is read-only when its address asks
    /// (`view=1`).
    pub fn mount_shell(&self) {
        shell::mount(
            shell_ports(self.i18n.clone()),
            self.i18n.clone(),
            std::rc::Rc::new(CompareTarget::new(self.project.clone(), self.host.clone())),
            "details-details",
            shell::NotesAtStart::Open,
        );
    }
}

/// The shell's target on the comparison page: the units go to the comparison, which draws and says its lengths in
/// them; the region is only kept, as on a bare page, since the designs keep their own drive side. The comparison
/// starts in the units the shell starts in (`Units::default()`, as every page: the choice is not remembered).
struct CompareTarget {
    bare: shell::Bare,
    host: std::rc::Rc<dyn cityloom_util_design::compare::CompareHost>,
}

impl CompareTarget {
    fn new(project: Option<String>, host: std::rc::Rc<dyn cityloom_util_design::compare::CompareHost>) -> CompareTarget {
        CompareTarget { bare: shell::Bare::in_project(project), host }
    }
}

impl shell::Target for CompareTarget {
    fn set_units(&self, units: cityloom_util_text_model::units::Units) {
        self.host.set_units(units);
    }

    fn apply_region(&self, region: usize) -> bool {
        self.bare.apply_region(region)
    }

    fn region_id(&self) -> String {
        self.bare.region_id()
    }

    fn project(&self) -> Option<String> {
        self.bare.project()
    }
}

/// Draws the comparison of two designs of the street (`?street=<edge>`) or the junction (`?junction=<node>`) the page
/// is opened for, in the project it is opened in. Read-only: the project is only peeked at (`project::context::peek`),
/// nothing is remembered or written. The page is put together here, where slices may meet: the project slice says which
/// project, the street or junction slice draws its half. Where the project is not here the page goes to the list, and
/// where the place is not one of the city's, to the project's map; there is nothing to draw in either case.
#[wasm_bindgen]
pub fn mount_compare() -> Option<ComparePage> {
    // Components create effects as they are built, before any is mounted.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let root = cityloom_util_browser::platform::browser_ports();
    let Some(ports) = project::context::peek(root.clone()) else {
        root.navigator.replace(project::context::MISSING_HREF);
        return None;
    };
    let path = ports.page.path();
    let place = |name: &str| compared_place(&path, name);
    let i18n = i18n_browser(&ports);
    let mounted = match (place("street"), place("junction")) {
        (Some(edge), _) => compare_street(ports.clone(), i18n.clone(), edge),
        (None, Some(node)) => compare_junction(ports.clone(), i18n.clone(), node),
        (None, None) => None,
    };
    let Some(host) = mounted else {
        ports.navigator.replace(&cityloom_util_ports_model::project_id::link_for("map.html", &*ports.storage));
        return None;
    };
    Some(ComparePage { i18n, project: ports.storage.project(), host })
}

/// The place the comparison page's address `path` names by `name` (`street` or `junction`): a number other than 0.
fn compared_place(path: &str, name: &str) -> Option<u32> {
    cityloom_util_design::compare::params(path).find(|(key, _)| *key == name).and_then(|(_, value)| value.parse::<u32>().ok()).filter(|&n| n != 0)
}

/// The present page as its script sees it: the presentation of the project it is opened in, full screen at 16:9. It
/// mounts no shell: the page has no top bar.
#[wasm_bindgen]
pub struct PresentPage(std::rc::Rc<presentation_screen::present::PresentVm>);

#[wasm_bindgen]
impl PresentPage {
    /// The maps of a street step, Before and After, which the script makes once the page is drawn.
    pub fn mount_canvases(&self, before: cityloom_util_browser::platform::MapCanvas, after: cityloom_util_browser::platform::MapCanvas) {
        presentation_screen::mount_canvases(&self.0, before, after);
    }
}

/// `prepare_city` for the present page, which waits in the presentation's language, not the browser's: someone who
/// opens a share link has no roads kept, and sees this first.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn prepare_present() -> js_sys::Promise {
    let (ports, i18n) = present_ports_and_words(cityloom_util_browser::platform::browser_ports());
    project::loading::prepare_city(ports, i18n, false)
}

/// Draws the present page of the page's project (`project::context::open_page`), in the presentation's language, over
/// the city as kept now (`web/present.js` calls `prepare_present` first). Nothing where the project is not here: the page
/// has then gone to the list.
#[wasm_bindgen]
pub fn mount_present() -> Option<PresentPage> {
    // Components create effects as they are built, before any is mounted.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let ports = project::context::open_page(cityloom_util_browser::platform::browser_ports())?;
    let locale = presentation_screen::present::page_language(&ports);
    ports.page.set_lang(locale.tag());
    let store = city::store::CityStore::current(ports.storage.clone(), project::context::area_of(&*ports.storage));
    let region = store.region();
    let city = store.open();
    // without the area's roads there is no place in the city, so nothing is ever projected
    let projection =
        city::projection::for_store(&store, city.view(region).origin_m).unwrap_or_else(|| city::projection::Projection::new(store.area().bounds(), [0.0, 0.0]));
    let back = cityloom_util_ports_model::project_id::link_for("map.html", &*ports.storage);
    let surroundings =
        presentation_screen::present::Surroundings { back, area: store.area().clone(), plan: std::rc::Rc::new(Plan(map::MapPlan)), kinds: step_kinds() };
    let vm = presentation_screen::present::PresentVm::new(ports, i18n_for(locale), city, region, projection, store.context(), surroundings);
    presentation_screen::mount_present(vm.clone());
    Some(PresentPage(vm))
}

/// The share page as its script sees it (#221): the links of the project it is opened in, or a link being opened.
#[wasm_bindgen]
pub struct SharePage {
    i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>,
    project: Option<String>,
}

#[wasm_bindgen]
impl SharePage {
    /// Binds the shell every page shares (settings menu, sign-in menu, language) to this page.
    pub fn mount_shell(&self) {
        shell::mount(
            shell_ports(self.i18n.clone()),
            self.i18n.clone(),
            std::rc::Rc::new(shell::Bare::in_project(self.project.clone())),
            "details-details",
            shell::NotesAtStart::Open,
        );
    }
}

/// Draws the share page. Its address carries either a share link's token (`share.html#<token>`, or a fragment where
/// no project is named: `share::model::opens_a_link`): the page is in no project, moves the work from before projects first as such a page does, and opens the link (`share::mount_open`);
/// or a project (`share.html?project=<id>`, `project::context::open_page`): the page makes and lists that project's
/// links (`share::mount_share`), and where the project is not here it has gone to the list and draws nothing. Put
/// together here, where slices may meet: the project slice says which project, what it is called and where it is.
#[wasm_bindgen]
pub fn mount_share() -> Option<SharePage> {
    // Components create effects as they are built, before any is mounted.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let root = cityloom_util_browser::platform::browser_ports();
    let search = root.page.path().split_once('?').map(|(_, search)| search.to_string()).unwrap_or_default();
    if share::model::opens_a_link(&root.page.hash(), &search) {
        let i18n = i18n_browser(&root);
        project::migrate::move_legacy_work(&root.storage, &i18n);
        share::mount_open(root, i18n.clone(), presentation_document());
        return Some(SharePage { i18n, project: None });
    }
    let ports = project::context::open_page(root)?;
    let i18n = i18n_browser(&ports);
    let project = ports.storage.project();
    let record = project.as_deref().and_then(|id| project::context::find(&*ports.storage, id));
    let context = share::Context {
        project_name: record.as_ref().map(|p| p.name.clone()).unwrap_or_default(),
        project_area: record.map(|p| p.area).unwrap_or_else(|| cityloom_util_place_model::area::default_area().to_query()),
        app_version: VERSION.to_string(),
    };
    share::mount_share(ports, i18n.clone(), context, presentation_document());
    Some(SharePage { i18n, project })
}

/// The About page as its script sees it: what CityLoom is for, with the city of the project opened last drawn behind
/// it (the map's About part). The page is put together here, where slices may meet: the map slice draws it, and the
/// project slice moves the work from before projects first.
#[wasm_bindgen]
pub struct AboutPage(map::MapPage);

#[wasm_bindgen]
impl AboutPage {
    /// Binds the shell every page shares (settings menu, sign-in menu, language) to this page.
    pub fn mount_shell(&self) {
        self.0.mount_shell();
    }

    /// The city behind the About card, once its roads are got (`prepare_city`).
    pub fn mount_city(&self) {
        self.0.mount_city();
    }
}

/// Draws the About page: its window title now, the city when `AboutPage::mount_city` is called. Its shell syncs as soon
/// as it knows who is signed in, as the home page's does, so the work from before projects is moved into the first
/// project before anything is read: the city drawn is that project's when it is the one opened last.
#[wasm_bindgen]
pub fn mount_about() -> AboutPage {
    // Components create effects as they are built, before any is mounted.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let ports = cityloom_util_browser::platform::browser_ports();
    let i18n = i18n_browser(&ports);
    project::migrate::move_legacy_work(&ports.storage, &i18n);
    let shell = shell_ports(i18n.clone());
    AboutPage(map::mount_about(i18n, shell))
}

/// The edits of a project the importer has left behind, as the shell reaches them. Put together here: the project slice
/// says where the project is and its documents are, the city holds the edits. Takes the root storage.
struct StaleEdits(std::rc::Rc<dyn cityloom_util_ports_model::ports::Storage>);

impl shell::ports::Stale for StaleEdits {
    fn discard(&self, project: &str) -> usize {
        let storage: std::rc::Rc<dyn cityloom_util_ports_model::ports::Storage> =
            std::rc::Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(self.0.clone(), project));
        city::store::CityStore::current(storage.clone(), project::context::area_of(&*storage)).discard_stale()
    }
}

/// The records the sync carries, each kind from the slice that keeps it.
fn record_sources() -> sync::source::Sources {
    sync::source::Sources {
        street: Box::new(city::records::EditRecords::streets()),
        junction: Box::new(city::records::EditRecords::junctions()),
        rule: Box::new(restriction::records::RuleRecords),
        area: Box::new(city::records::AreaRecords),
        milestone: Box::new(timeline::records::MilestoneRecords),
        presentation: Box::new(presentation::records::PresentationRecords),
        standards: Box::new(standards::records::StandardsRecords),
        photos: Box::new(presentation::records::PresentationPhotos),
        projects: Box::new(project::records::ProjectRecords(presentation_document())),
    }
}

/// The reporting plugin's item of the Share menu, on a page whose slot asks for one.
const REPORT_ITEM: shell::ShareItem = shell::ShareItem { id: "report", label: "report-menu", icon: "M8 2.5v7M5 6.5l3 3 3-3M3.5 11.5v2h9v-2" };

/// What a page's shell is handed: the projects, the city's stale edits, the archive of the page's project and the
/// records the sync carries, over the page's root ports.
fn shell_ports_over(root: &cityloom_util_ports_model::ports::Ports, i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>) -> shell::ShellPorts {
    shell::ShellPorts {
        project: std::rc::Rc::new(project::in_shell::ShellProjects::new(root.storage.clone(), presentation_document())),
        stale: std::rc::Rc::new(StaleEdits(root.storage.clone())),
        // The archive holds the work of the page's project (the sync keeps the root storage); with none it does nothing.
        export: archive::ArchiveVm::for_page(root.clone(), i18n, VERSION, presentation_document()),
        records: std::rc::Rc::new(record_sources()),
        share_item: REPORT_ITEM,
        version: VERSION,
    }
}

/// `shell_ports_over` the browser's ports.
fn shell_ports(i18n: std::rc::Rc<cityloom_util_text_model::i18n::I18n>) -> shell::ShellPorts {
    shell_ports_over(&cityloom_util_browser::platform::browser_ports(), i18n)
}

use presentation::document::PresentationDocument;

fn presentation_document() -> project::model::Document {
    std::rc::Rc::new(PresentationDocument)
}

/// The kinds of place a presentation walks through, in the order a place's key is asked of them.
fn step_kinds() -> presentation::step::StepKinds {
    std::rc::Rc::new([Box::new(presentation_street::StreetStep) as Box<dyn presentation::step::StepKind>, Box::new(presentation_junction::JunctionStep)])
}

/// The map's drawing of the city, as the present page's maps.
struct Plan(map::MapPlan);

impl presentation_screen::present::PlanMap for Plan {
    fn draw(
        &self,
        before: &city::model::CityView,
        after: &city::model::CityView,
        projection: &city::projection::Projection,
        context: &[Vec<[f64; 2]>],
    ) -> cityloom_util_ports_model::ports::CityDrawn {
        self.0.draw(before, after, projection, context)
    }
    fn paint(&self, mapper: &dyn cityloom_util_ports_model::ports::Mapper, lat: f64, data: &cityloom_util_ports_model::ports::MapData) {
        self.0.paint(mapper, lat, data);
    }
}

/// The page plugins among the registry's. Only the tests read it: no shipped code asks for a plugin's file.
#[cfg(test)]
pub(crate) const PAGES: &[&dyn cityloom_page_plugin::PagePlugin] = &[&street::PLUGIN, &junction::PLUGIN, &presentation_screen::PLUGIN];

/// The registry of the plugins the editor is built with: those of `PLUGINS` in `bazel/slices.bzl`.
fn plugins() -> PluginRegistry<'static> {
    PluginRegistry::new(cityloom_registry::PLUGINS)
}

/// The messages of every slice that is not a plugin: its `.ftl` files are registered here.
const CORE_RESOURCES: &[cityloom_util_text_model::i18n::Resources] = &[
    shell::RESOURCES,
    account::RESOURCES,
    city::RESOURCES,
    map::RESOURCES,
    place::RESOURCES,
    restriction::RESOURCES,
    sync::RESOURCES,
    archive::RESOURCES,
    project::RESOURCES,
    timeline::RESOURCES,
    share::RESOURCES,
    standards::RESOURCES,
];

/// The words of the app in `locale`.
pub fn i18n_for(locale: cityloom_util_text_model::i18n::Locale) -> std::rc::Rc<cityloom_util_text_model::i18n::I18n> {
    i18n_with(locale, &plugins())
}

/// The words of the core and of `plugins`, in `locale`.
fn i18n_with(locale: cityloom_util_text_model::i18n::Locale, plugins: &PluginRegistry) -> std::rc::Rc<cityloom_util_text_model::i18n::I18n> {
    let words: Vec<_> = CORE_RESOURCES.iter().copied().chain(plugins.words()).collect();
    cityloom_util_text_model::i18n::I18n::new(locale, &words)
}

/// The words of the app in the language a page starts in, which the document then says it is in.
pub fn i18n_browser(ports: &cityloom_util_ports_model::ports::Ports) -> std::rc::Rc<cityloom_util_text_model::i18n::I18n> {
    let locale = cityloom_util_text_model::i18n::detect(ports);
    ports.page.set_lang(locale.tag());
    i18n_for(locale)
}

/// A plugin a test makes up.
#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) struct StandIn {
    pub id: &'static str,
    pub kind: PluginKind,
    pub words: cityloom_util_text_model::i18n::Resources,
}

#[cfg(test)]
impl Plugin for StandIn {
    fn id(&self) -> &'static str {
        self.id
    }

    fn kind(&self) -> PluginKind {
        self.kind
    }

    fn words(&self) -> cityloom_util_text_model::i18n::Resources {
        self.words
    }
}

/// A map plugin a test makes up.
#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) struct StandInMap {
    pub id: &'static str,
    pub kind: PluginKind,
    pub file: &'static str,
    pub tools: cityloom_map_plugin::MapTools,
}

#[cfg(test)]
impl Plugin for StandInMap {
    fn id(&self) -> &'static str {
        self.id
    }

    fn kind(&self) -> PluginKind {
        self.kind
    }
}

#[cfg(test)]
impl cityloom_map_plugin::MapPlugin for StandInMap {
    fn map_file(&self) -> &'static str {
        self.file
    }

    fn tools(&self) -> cityloom_map_plugin::MapTools {
        self.tools
    }

    fn check(
        &self,
        _ctx: &cityloom_map_plugin::network::Ctx,
        _routes: &[cityloom_transitmodel::routes::RouteRead],
        _report: &mut cityloom_map_plugin::network::NetworkReport,
    ) {
    }
}

#[cfg(test)]
mod layer_guard;

#[cfg(test)]
mod figures_guard;

#[cfg(test)]
mod guard_sources;

#[cfg(test)]
mod i18n_guard;

#[cfg(test)]
mod layout_guard;

#[cfg(test)]
mod ui_guard;

#[cfg(test)]
mod atlas_contract;

#[cfg(test)]
mod across;

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_util_ports_model::ports::test_ports_with_page;
    use cityloom_util_text_model::i18n::Locale;

    #[test]
    fn a_plugin_of_another_category_is_heard_with_no_change_to_the_core() {
        let words = cityloom_util_text_model::i18n::Resources { en: "stand-in-hello = Hello\n", fr: "stand-in-hello = Bonjour\n" };
        let stand_in = StandIn { id: "stand-in", kind: PluginKind::Travel(Category::Transit), words };
        let mut plugins = plugins();
        plugins.register(&stand_in);
        let said = |locale| i18n_with(locale, &plugins).tr_now("stand-in-hello", &cityloom_util_text_model::i18n::Args::new());
        assert_eq!((said(Locale::En), said(Locale::FrCa)), ("Hello".into(), "Bonjour".into()));
    }

    #[test]
    fn the_presentation_travels_as_its_store_keeps_it() {
        use project::model::TravellingDocument;
        let (ports, ..) = cityloom_util_ports_model::ports::test_ports();
        let document = PresentationDocument;
        assert_eq!((document.key(), document.record(), document.field()), ("cityloom-presentation", "current", "presentation"));
        let written = serde_json::json!({ "version": 1, "title": "T", "language": "fr-CA", "steps": [] });
        assert!(document.put_raw(&ports.storage, written));
        assert_eq!(document.raw(&ports.storage), presentation::store::PresentationStore::new(ports.storage.clone()).raw());
        assert!(document.raw(&ports.storage).is_some());
    }

    #[test]
    fn the_plugins_and_their_categories() {
        let held: Vec<_> = plugins().iter().map(|p| (p.id(), p.kind())).collect();
        let of = PluginKind::Travel;
        assert_eq!(
            held,
            [
                ("street", of(Category::Streets)),
                ("junction", of(Category::Streets)),
                ("transit", of(Category::Transit)),
                ("cycling", of(Category::Cycling)),
                ("reporting", PluginKind::Output),
                ("presentation", PluginKind::Output),
                ("presentation_street", PluginKind::Extension("presentation")),
                ("presentation_junction", PluginKind::Extension("presentation")),
                ("presentation_screen", PluginKind::Extension("presentation")),
                ("standard_qc_mtq", PluginKind::Standard),
                ("standard_qc_mtl", PluginKind::Standard)
            ]
        );
    }

    #[test]
    fn every_standard_plugin_s_profile_is_registered_and_the_tests_stand_in_is_the_same() {
        let plugins = plugins().iter().filter(|p| p.kind() == PluginKind::Standard).count();
        assert_eq!(cityloom_registry::STANDARDS.len(), plugins);
        // The order they are listed in, which is that of `PLUGINS` in `bazel/slices.bzl`.
        let ids: Vec<_> = cityloom_registry::STANDARDS.iter().map(|s| s.id).collect();
        assert_eq!(ids, ["qc-mtq", "qc-mtl"]);
        assert_eq!(cityloom_registry::STANDARDS[0], &standards::shipped::testing::QUEBEC, "standards::shipped::testing");
    }

    /// The registry refuses a second plugin of an id, so making it is the check.
    #[test]
    fn no_two_plugins_share_an_id() {
        assert_eq!(plugins().iter().count(), cityloom_registry::PLUGINS.len());
    }

    #[test]
    fn the_registry_holds_every_slice_s_words() {
        let folders = cityloom_util_text_model::word_testing::word_folders();
        let all: Vec<_> = CORE_RESOURCES.iter().copied().chain(plugins().words().filter(|words| !words.en.is_empty())).collect();
        for (folder, words) in &folders {
            let held = all.iter().filter(|r| r.en == words.en && r.fr == words.fr).count();
            assert_eq!(held, 1, "{} in RESOURCES", folder.display());
        }
        assert_eq!(folders.len(), all.len(), "an entry of CORE_RESOURCES or the registry with no i18n folder of an editor crate");
    }

    #[test]
    fn the_slices_are_handed_the_product_s_version() {
        let t = cityloom_util_ports_model::ports::test_ports_full();
        let projects = project::ProjectStore::new(t.ports.storage.clone());
        projects.create("Testville").unwrap();
        let shell = shell_ports_over(&t.ports, i18n_for(Locale::En));
        assert_eq!(shell.version, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn the_page_is_told_the_language_it_starts_in() {
        let (ports, page, _) = test_ports_with_page();
        assert_eq!(i18n_browser(&ports).locale_now(), Locale::En);
        assert_eq!(*page.lang.borrow(), "en");
        *page.languages.borrow_mut() = vec!["fr".into()];
        assert_eq!(i18n_browser(&ports).locale_now(), Locale::FrCa);
        assert_eq!(*page.lang.borrow(), "fr-CA");
    }

    /// A browser holding project `p1`, whose record names Testville and whose storage has no area of its own, with the
    /// roads of a T junction (node 2) whose first arm is street 1, and the page at `path`.
    fn testville_in_p1(path: &str) -> cityloom_util_ports_model::ports::TestPorts {
        use cityloom_streetsmodel::{
            Control, Direction, Edge, Junction, Lane, LaneKind, Network, NodeId, NodeRef, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone,
        };
        let node = |id: u32, x_m, y_m, junction| Junction {
            id: NodeId(id),
            provenance: Provenance::of_nodes([NodeRef::new(id as i64)]),
            position: Point::new(x_m, y_m),
            junction,
            control: Control::None,
        };
        let lane = |way| Lane {
            tracks: Vec::new(),
            ways: Vec::new(),
            kind: LaneKind::Driving,
            direction: way,
            width_m: 3.0,
            buffer_type: None,
            windows: vec![],
            shape: vec![],
        };
        let road = |id: u32, from: u32, to: u32, a: (f64, f64), b: (f64, f64)| Road {
            edge: Edge { id: RoadId(id), from: NodeId(from), to: NodeId(to) },
            provenance: Provenance::of_ways([WayRef::new(id as i64)]),
            against: Vec::new(),
            name: format!("Street {id}"),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(vec![lane(Direction::Forward), lane(Direction::Backward)])],
            points: vec![Point::new(a.0, a.1), Point::new(b.0, b.1)],
        };
        let network = Network {
            ways: Vec::new(),
            left_hand: false,
            corridors: vec![],
            junctions: vec![node(1, 0.0, 0.0, false), node(2, 100.0, 0.0, true), node(3, 200.0, 0.0, false), node(4, 100.0, 100.0, false)],
            roads: vec![road(1, 1, 2, (0.0, 0.0), (100.0, 0.0)), road(2, 2, 3, (100.0, 0.0), (200.0, 0.0)), road(3, 2, 4, (100.0, 0.0), (100.0, 100.0))],
        };
        let t = cityloom_util_ports_model::ports::test_ports_full();
        let projects = project::ProjectStore::new(t.ports.storage.clone());
        let p = projects.create("Testville").unwrap();
        assert_eq!(p.id, "p1");
        let area = cityloom_util_place_model::area::Area::new("Testville", 1.0, 2.0);
        assert!(projects.put_raw(project::model::Project { area: area.to_query(), ..p }));
        let own = cityloom_util_ports_model::scoped::in_project(t.ports.clone(), "p1").storage;
        // kept with the importer's version, so that a record written over these roads is read again
        assert!(city::store::CityStore::for_area(own, area).keep_network_from(&network, Some(&cityloom_streetsmodel::with_importer("testville"))));
        *t.page.path.borrow_mut() = path.into();
        t
    }

    #[test]
    fn the_presentation_panel_is_handed_the_city_of_the_map_page_s_project() {
        let t = testville_in_p1("/map.html?project=p1");
        let ports = project::context::peek(t.ports.clone()).expect("p1 is here");
        let store = panel_city(&ports);
        assert_eq!(store.area().name, "Testville");
        assert!(store.has_network());
    }

    /// The notice the map is handed for `area`, once it is.
    fn handed_notice(
        t: &cityloom_util_ports_model::ports::TestPorts,
        area: cityloom_util_place_model::area::Area,
    ) -> std::rc::Rc<std::cell::RefCell<Option<std::rc::Rc<dyn map::MapTransit>>>> {
        let handed = std::rc::Rc::new(std::cell::RefCell::new(None));
        let into = handed.clone();
        transit_notice(t.ports.clone(), i18n_for(Locale::FrCa), area, move |notice| *into.borrow_mut() = Some(notice));
        handed
    }

    #[test]
    fn the_map_s_transit_notice_asks_with_the_tiles_of_its_area() {
        let mut t = cityloom_util_ports_model::ports::test_ports_full();
        let fetcher = std::rc::Rc::new(cityloom_util_ports_model::ports::FakeFetcher::default());
        t.ports.fetcher = fetcher.clone();
        let area = cityloom_util_place_model::area::default_area();
        let handed = handed_notice(&t, area.clone());
        assert!(handed.borrow().is_none() && t.transit.calls().is_empty(), "the tiles come from the index");
        assert_eq!(fetcher.asked()[0].0, cityloom_util_place_model::tiles::index_url(cityloom_util_place_model::area::tiles_of(&area)));
        fetcher.answer(Ok(cityloom_util_place_model::tiles::testing::covering(area.lat, area.lon, None, "A road").0));
        let calls = t.transit.calls();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].contains(r#""tiles":["#), "{}", calls[0]);
        let notice = handed.borrow().clone().expect("handed to the map");
        assert_eq!(notice.notice(), None, "nothing is said before an answer");
        t.transit.answer(Err(cityloom_util_ports_model::ports::NoAnswer));
        assert_eq!(notice.notice().as_deref(), Some("Aucun horaire n’est disponible."));
    }

    /// The tiles the default area's transit notice asks for, in order, with an index of nine tiles, of which the middle one,
    /// `1_1`, has its north-east corner `north_m` metres north and `east_m` metres east of the area's centre.
    fn tiles_asked_with_a_corner_at(north_m: f64, east_m: f64) -> Vec<String> {
        const DLAT: f64 = 0.018;
        const DLON: f64 = 0.0257;
        let mut t = cityloom_util_ports_model::ports::test_ports_full();
        let fetcher = std::rc::Rc::new(cityloom_util_ports_model::ports::FakeFetcher::default());
        t.ports.fetcher = fetcher.clone();
        let area = cityloom_util_place_model::area::default_area();
        let corner = cityloom_util_place_model::area::Bounds::around(area.lat, area.lon, 1.0);
        let lat = area.lat + north_m * (corner.north - area.lat);
        let lon = area.lon + east_m * (corner.east - area.lon);
        let names: Vec<String> = (0..3).flat_map(|x| (0..3).map(move |y| format!("{x}_{y}"))).collect();
        let index = serde_json::json!({ "lon0": lon - 2.0 * DLON, "lat0": lat - 2.0 * DLAT, "dlon": DLON, "dlat": DLAT, "tiles": names });
        let _handed = handed_notice(&t, area);
        fetcher.answer(Ok(index.to_string().into_bytes()));
        let calls = t.transit.calls();
        assert_eq!(calls.len(), 1);
        let body: serde_json::Value = serde_json::from_str(&calls[0]).unwrap();
        body["tiles"].as_array().unwrap().iter().map(|tile| tile.as_str().unwrap().to_string()).collect()
    }

    // A road belongs to the tile holding its midpoint, which for one entering the area may be past a seam the area's
    // own box does not reach.
    #[test]
    fn the_map_s_transit_notice_asks_for_a_tile_just_past_the_area_s_box() {
        // the seams 600 m north of the centre, 200 m past the box, and 1 km east and west
        assert_eq!(tiles_asked_with_a_corner_at(600.0, 1_000.0), ["1_1", "1_2"]);
        // a seam 1 km north is beyond the margin
        assert_eq!(tiles_asked_with_a_corner_at(1_000.0, 1_000.0), ["1_1"]);
    }

    #[test]
    fn the_map_s_transit_notice_never_asks_for_more_tiles_than_the_server_takes() {
        assert_eq!(tiles_asked_with_a_corner_at(0.0, 0.0).len(), 4, "centred on a corner");
        for north in (-10..=10).map(|step| f64::from(step) * 100.0) {
            for east in (-10..=10).map(|step| f64::from(step) * 100.0) {
                let asked = tiles_asked_with_a_corner_at(north, east);
                assert!((1..=4).contains(&asked.len()), "{north} {east}: {asked:?}");
            }
        }
    }

    #[test]
    fn the_map_is_handed_the_routes_of_the_facts_on_the_roads_of_its_area() {
        let mut t = testville_in_p1("/map.html?project=p1");
        let fetcher = std::rc::Rc::new(cityloom_util_ports_model::ports::FakeFetcher::default());
        t.ports.fetcher = fetcher.clone();
        t.ports.storage = cityloom_util_ports_model::scoped::in_project(t.ports.clone(), "p1").storage;
        let area = panel_city(&t.ports).area().clone();
        let network = city::store::CityStore::for_area(t.ports.storage.clone(), area.clone()).network().expect("kept for p1");
        let frame = area.bounds().frame();
        let road = &network.roads[0];
        let line: Vec<[f64; 2]> = road.points.iter().map(|p| frame.lon_lat(p.x_m(), p.y_m())).collect();
        let route =
            serde_json::json!({ "source": 0, "id": "r24", "short_name": "24", "long_name": "Sherbrooke", "agency": "STM", "forward": [[1, 1, 1, 1, 1, 1]] });
        let facts = serde_json::json!({
            "sources": [{ "feed": "f", "version": "v", "fetched": "2026-04-01", "agencies": [], "seasons": [] }],
            "streets": [{ "ways": [1], "line": line, "routes": [route] }],
        });
        let handed = handed_notice(&t, area.clone());
        fetcher.answer(Ok(cityloom_util_place_model::tiles::testing::covering(area.lat, area.lon, None, "A road").0));
        let map = handed.borrow().clone().expect("handed to the map");
        assert!(map.routes().is_empty(), "nothing is known before an answer");
        t.transit.answer(Ok(serde_json::json!({ "stamp": "s", "facts": facts }).to_string().into_bytes()));
        let routes = map.routes();
        assert_eq!(routes.iter().map(|r| (r.name.as_str(), r.agency.as_str(), r.runs.len())).collect::<Vec<_>>(), [("24", "STM", 1)], "{routes:?}");
        // every check asks for them: they are made once for each version of the facts
        assert!(std::rc::Rc::ptr_eq(&routes, &map.routes()));
    }

    #[test]
    fn a_dated_area_s_transit_notice_is_asked_at_once_and_needs_no_index() {
        let mut t = cityloom_util_ports_model::ports::test_ports_full();
        let fetcher = std::rc::Rc::new(cityloom_util_ports_model::ports::FakeFetcher::default());
        t.ports.fetcher = fetcher.clone();
        let handed = handed_notice(&t, cityloom_util_place_model::area::default_area().dated("2026-04-23"));
        assert!(handed.borrow().is_some() && fetcher.asked().is_empty());
        let calls = t.transit.calls();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].contains(r#""data":"2026-04-23""#), "{}", calls[0]);
    }

    #[test]
    fn without_the_tile_index_nothing_is_asked_and_the_notice_says_no_timetable() {
        for index in [Err("offline".to_string()), Ok(b"not an index".to_vec())] {
            let mut t = cityloom_util_ports_model::ports::test_ports_full();
            let fetcher = std::rc::Rc::new(cityloom_util_ports_model::ports::FakeFetcher::default());
            t.ports.fetcher = fetcher.clone();
            let handed = handed_notice(&t, cityloom_util_place_model::area::default_area());
            fetcher.answer(index);
            assert!(t.transit.calls().is_empty());
            let notice = handed.borrow().clone().expect("handed to the map all the same");
            assert_eq!(notice.notice().as_deref(), Some("Aucun horaire n’est disponible."));
        }
    }

    /// What the map is handed for a dated area whose kept roads are one two-way road of way 10, once the server has
    /// answered with `street`'s facts on it, from the feeds `sources`.
    fn handed_street(sources: serde_json::Value, mut street: serde_json::Value) -> std::rc::Rc<dyn map::MapTransit> {
        use cityloom_streetsmodel::{
            Control, Direction, Edge, Junction, Lane, LaneKind, Network, NodeId, Point, Provenance, Road, RoadId, RoadType, WayRef, Zone,
        };
        let node = |id: u32, x_m| Junction {
            id: NodeId(id),
            provenance: Provenance::of_nodes([]),
            position: Point::new(x_m, 300.0),
            junction: false,
            control: Control::None,
        };
        let lane = |direction| Lane {
            tracks: Vec::new(),
            ways: Vec::new(),
            kind: LaneKind::Driving,
            direction,
            width_m: 3.0,
            buffer_type: None,
            windows: vec![],
            shape: vec![],
        };
        let road = Road {
            // not 1, the street's uid, so that one taken for the other is caught
            edge: Edge { id: RoadId(7), from: NodeId(1), to: NodeId(2) },
            provenance: Provenance::of_ways([WayRef::new(10)]),
            against: Vec::new(),
            name: "Rue".to_owned(),
            road_type: RoadType::Local,
            zones: vec![Zone::whole(vec![lane(Direction::Forward), lane(Direction::Backward)])],
            points: vec![Point::new(100.0, 300.0), Point::new(300.0, 300.0)],
        };
        let network = Network { junctions: vec![node(1, 100.0), node(2, 300.0)], roads: vec![road], ..Network::default() };
        let t = cityloom_util_ports_model::ports::test_ports_full();
        let area = cityloom_util_place_model::area::default_area().dated("2026-04-23");
        assert!(city::store::CityStore::for_area(t.ports.storage.clone(), area.clone()).keep_network(&network));
        let frame = area.bounds().frame();
        street["ways"] = serde_json::json!([10]);
        street["line"] = serde_json::json!([frame.lon_lat(100.0, 300.0), frame.lon_lat(300.0, 300.0)]);
        let handed = handed_notice(&t, area);
        let body = serde_json::json!({ "stamp": "s1", "facts": { "sources": sources, "streets": [street] } });
        assert!(t.transit.answer(Ok(body.to_string().into_bytes())));
        let transit = handed.borrow().clone().expect("handed to the map");
        transit
    }

    #[test]
    fn the_map_is_given_each_street_s_buses_both_ways() {
        let sources = serde_json::json!([{
            "feed": "f-stm", "version": "abc", "fetched": "2026-02-20",
            "seasons": [{ "start": "2026-01-01", "end": "2026-12-31" }],
        }]);
        // departures in the three hours of the first period: 6 buses an hour forward and 3 backward
        let street = serde_json::json!({ "routes": [{
            "source": 0, "id": "24-id", "short_name": "24", "long_name": "Sherbrooke", "agency": "STM",
            "forward": [[18, 0, 0, 0, 0, 0]], "backward": [[9, 0, 0, 0, 0, 0]],
        }] });
        let transit = handed_street(sources, street);
        assert!(transit.timetable());
        let street = transit.street(1).expect("the road of street 1");
        assert!(!street.openstreetmap);
        let route = &street.routes[0];
        assert_eq!((route.id.as_str(), route.reference.as_str(), route.agency.as_str()), ("24-id", "24", "STM"));
        assert_eq!(route.fetched.as_deref(), Some("2026-02-20"));
        assert_eq!(route.buses_per_hour.expect("a timetable")[0], 9.0);
        assert_eq!((transit.street(0), transit.street(2)), (None, None));
    }

    // A feed may give a route a long name and no number.
    #[test]
    fn a_route_with_no_number_is_given_to_the_map_by_its_name() {
        let sources = serde_json::json!([{
            "feed": "f-stm", "version": "abc", "fetched": "2026-02-20",
            "seasons": [{ "start": "2026-01-01", "end": "2026-12-31" }],
        }]);
        let street = serde_json::json!({ "routes": [{
            "source": 0, "id": "n", "short_name": "", "long_name": "Navette", "agency": "STM",
            "forward": [[18, 0, 0, 0, 0, 0]], "backward": [],
        }] });
        let street = handed_street(sources, street).street(1).expect("the road of street 1");
        assert_eq!(street.routes[0].reference, "Navette");
    }

    #[test]
    fn the_map_is_told_a_street_s_routes_are_openstreetmap_s() {
        let street = serde_json::json!({ "osm": [{ "id": 7, "reference": "2", "name": "Rue", "operator": "STM", "forward": true, "backward": true }] });
        let transit = handed_street(serde_json::json!([]), street);
        assert!(!transit.timetable());
        let street = transit.street(1).expect("the road of street 1");
        assert!(street.openstreetmap);
        let route = &street.routes[0];
        assert_eq!((route.id.as_str(), route.fetched.as_deref(), route.buses_per_hour), ("7", None, None));
    }

    // Two feeds may give their stops the same ids, and be fetched the same day.
    #[test]
    fn the_street_page_keeps_apart_the_stops_and_agencies_of_two_feeds() {
        sync::hub::reset();
        let mut page = StreetPage::open();
        let route = |source: u32, agency: &str| serde_json::json!({ "source": source, "id": "r", "short_name": "24", "long_name": "", "agency": agency, "forward": [[18, 0, 0, 0, 0, 0]] });
        let travel = |source: u32| serde_json::json!({ "source": source, "forward": true, "season": 0, "seconds": [60, null, null, null, null, null] });
        let stop = |source: u32, id: &str, east_m: f64, name: &str| {
            let mut stop = page.stop(id, true, east_m, -8.0);
            (stop["source"], stop["name"], stop["routes"]) = (source.into(), name.into(), serde_json::json!(["r"]));
            stop
        };
        let mut unserved = stop(0, "alone", 80.0, "Alone");
        unserved["routes"] = serde_json::json!([]);
        let stops = [stop(0, "s", 70.0, "Theirs"), stop(1, "s", 20.0, "Ours"), unserved];
        let street = serde_json::json!({ "routes": [route(0, "STM"), route(1, "RTL")], "travel": [travel(0), travel(1)], "stops": stops });
        page.answer(serde_json::json!([feed("f-stm", "2026-02-20"), feed("f-rtl", "2026-02-20")]), street);

        let section = page.sheet.vm().transit_section().expect("the facts are in");
        assert_eq!(section.travel.iter().map(|t| t.agency.as_str()).collect::<Vec<_>>(), ["STM", "RTL"]);
        let listed: Vec<_> = section.stops.iter().map(|s| (s.stop.id.as_str(), s.stop.agency.as_str())).collect();
        // a stop no route serves names no agency: none is known to be its own
        assert_eq!(listed, [("f-stm:s", "STM"), ("f-rtl:s", "RTL"), ("f-stm:alone", "")]);
        assert_eq!(section.feeds.len(), 2, "{:?}", section.feeds);

        assert!(page.sheet.vm().add_transit_stop("f-rtl:s", true));
        let section = page.sheet.vm().transit_section().expect("still");
        let matched: Vec<_> = section.stops.iter().map(|s| s.status == Some(street::model::StopMatch::Matched)).collect();
        assert_eq!(matched, [false, true, false], "the stop pressed, not the other feed's");
        sync::hub::reset();
    }

    // OpenStreetMap commonly maps a relation for each direction or variant of a route.
    #[test]
    fn openstreetmap_relations_that_would_read_the_same_are_one_route() {
        let relation = |id: u32, reference: &str, name: &str, operator: &str| serde_json::json!({ "id": id, "reference": reference, "name": name, "operator": operator, "forward": true, "backward": false });
        let street = serde_json::json!({ "osm": [
            relation(1, "2", "Bus 2: east", "STM"),
            relation(2, "2", "Bus 2: west", "STM"),
            relation(3, "2", "Bus 2: east", "RTL"),
            relation(4, "", "Navette A", "STM"),
            relation(5, "", "Navette B", "STM"),
        ] });
        let street = handed_street(serde_json::json!([]), street).street(1).expect("the road of street 1");
        let rows: Vec<_> = street.routes.iter().map(|r| (r.reference.as_str(), r.agency.as_str())).collect();
        assert_eq!(rows, [("2", "STM"), ("2", "RTL"), ("Navette A", "STM"), ("Navette B", "STM")]);
    }

    #[test]
    fn a_page_s_roads_are_got_in_its_project_and_worded_in_the_language_it_starts_in() {
        use cityloom_util_ports_model::ports::Storage;
        let t = testville_in_p1("/map.html?project=p1");
        t.storage.remember(cityloom_util_text_model::i18n::LANG_KEY, Locale::FrCa.tag());
        let (ports, i18n) = roads_ports_and_words(t.ports.clone());
        assert_eq!(ports.storage.project().as_deref(), Some("p1"));
        assert_eq!(i18n.locale_now(), Locale::FrCa);
        *t.page.path.borrow_mut() = "/map.html?project=gone".into();
        assert_eq!(roads_ports_and_words(t.ports.clone()).0.storage.project(), None, "no project: the page's own ports");
    }

    #[test]
    fn the_present_page_waits_for_its_roads_in_the_presentation_s_language_not_the_browser_s() {
        use cityloom_util_ports_model::ports::Storage;
        let t = testville_in_p1("/present.html?project=p1");
        let own = cityloom_util_ports_model::scoped::in_project(t.ports.clone(), "p1").storage;
        t.storage.remember(cityloom_util_text_model::i18n::LANG_KEY, Locale::En.tag());
        assert!(own.remember(presentation::store::PRESENTATION_KEY, r#"{"version":1,"title":"T","language":"fr-CA"}"#));
        let (ports, i18n) = present_ports_and_words(t.ports.clone());
        assert_eq!(ports.storage.project().as_deref(), Some("p1"), "the project's area is the one got");
        assert_eq!(i18n.locale_now(), Locale::FrCa);
        assert_eq!(*t.page.lang.borrow(), "fr-CA");
    }

    #[test]
    fn a_street_sheet_opened_in_a_project_has_the_store_of_the_project_s_area() {
        sync::hub::reset();
        let t = testville_in_p1("/street.html?street=1&project=p1");
        let (_, store) = open_street_with_store(t.ports.clone(), 1).expect("street 1, in p1");
        assert_eq!(store.area().name, "Testville");
        sync::hub::reset();
    }

    /// The page of street 1 of `testville_in_p1`'s roads (way 1, 100 m east from its first node), and what answers it.
    struct StreetPage {
        t: cityloom_util_ports_model::ports::TestPorts,
        sheet: street::Sheet,
        frame: cityloom_streetsmodel::Frame,
    }

    impl StreetPage {
        fn open() -> StreetPage {
            let mut t = testville_in_p1("/street.html?street=1&project=p1");
            let fetcher = std::rc::Rc::new(cityloom_util_ports_model::ports::FakeFetcher::default());
            t.ports.fetcher = fetcher.clone();
            let (sheet, store) = open_street_with_store(t.ports.clone(), 1).expect("street 1, in p1");
            let area = store.area().clone();
            fetcher.answer(Ok(cityloom_util_place_model::tiles::testing::covering(area.lat, area.lon, None, "A road").0));
            StreetPage { t, sheet, frame: area.bounds().frame() }
        }

        /// The server answers with `street`'s facts on way 1, from the feed of `sources`.
        fn answer(&mut self, sources: serde_json::Value, mut street: serde_json::Value) {
            street["ways"] = serde_json::json!([1]);
            street["line"] = serde_json::json!([self.frame.lon_lat(0.0, 0.0), self.frame.lon_lat(100.0, 0.0)]);
            let body = serde_json::json!({ "stamp": "s1", "facts": { "sources": sources, "streets": [street] } });
            assert!(self.t.transit.answer(Ok(body.to_string().into_bytes())));
        }

        /// A stop of the feed's, `east_m` along the street from its first node and `north_m` to its side.
        fn stop(&self, id: &str, forward: bool, east_m: f64, north_m: f64) -> serde_json::Value {
            let [lon, lat] = self.frame.lon_lat(east_m, north_m);
            serde_json::json!({ "source": 0, "id": id, "name": id, "forward": forward, "lon": lon, "lat": lat, "routes": ["r24"] })
        }
    }

    #[test]
    fn the_street_page_is_given_its_routes_and_where_its_stops_fall() {
        sync::hub::reset();
        let mut page = StreetPage::open();
        let sources = serde_json::json!([{
            "feed": "f-stm", "version": "abc", "fetched": "2026-02-20",
            "seasons": [{ "start": "2026-01-01", "end": "2026-12-31" }],
        }]);
        let street = serde_json::json!({
            "routes": [{ "source": 0, "id": "r24", "short_name": "24", "long_name": "Sherbrooke", "agency": "STM", "forward": [[18, 0, 0, 0, 0, 0]] }],
            "travel": [{ "source": 0, "forward": true, "season": 0, "seconds": [60, null, null, null, null, null] }],
            "stops": [
                page.stop("half", true, 50.0, -8.0),
                page.stop("near", false, 20.0, 8.0),
                page.stop("past", true, 130.0, -8.0),
                // of the stored street, but nowhere near this road of it
                page.stop("off", true, 50.0, 80.0),
            ],
        });
        assert_eq!(page.t.transit.calls().len(), 1, "the claims and the section share one ask");
        page.answer(sources, street);

        let section = page.sheet.vm().transit_section().expect("the facts are in");
        assert!(section.timetable);
        let route = &section.routes[0];
        assert_eq!((route.id.as_str(), route.reference.as_str(), route.name.as_str(), route.agency.as_str()), ("r24", "24", "Sherbrooke", "STM"));
        assert_eq!((route.forward, route.backward, route.fetched.as_deref()), (true, false, Some("2026-02-20")));
        assert_eq!(route.buses_per_hour.expect("a timetable").0[0], 6.0);
        let travel = &section.travel[0];
        assert_eq!((travel.forward, travel.seconds[0], travel.agency.as_str(), travel.fetched.as_str()), (true, Some(60), "STM", "2026-02-20"));

        let stops: Vec<_> = section.stops.iter().map(|s| &s.stop).collect();
        assert_eq!(stops.iter().map(|s| (s.id.as_str(), s.forward)).collect::<Vec<_>>(), [("f-stm:half", true), ("f-stm:near", false), ("f-stm:past", true)]);
        // measured from the street's first end, which is the road's
        assert!((stops[0].from_a_mm - 50_000).abs() <= 1_000, "{}", stops[0].from_a_mm);
        assert!((stops[1].from_a_mm - 20_000).abs() <= 1_000, "{}", stops[1].from_a_mm);
        assert_eq!(section.stops[2].status, Some(street::model::StopMatch::Beyond));
        assert_eq!((stops[0].name.as_str(), stops[0].agency.as_str(), stops[0].fetched.as_str()), ("half", "STM", "2026-02-20"));
        assert_eq!(stops[0].routes, ["24"], "by the route's number, not its id");
        sync::hub::reset();
    }

    // A feed may give two routes one number, and a route a name alone.
    #[test]
    fn a_stop_of_the_street_page_names_each_route_number_once() {
        sync::hub::reset();
        let mut page = StreetPage::open();
        let sources = serde_json::json!([{
            "feed": "f-stm", "version": "abc", "fetched": "2026-02-20",
            "seasons": [{ "start": "2026-01-01", "end": "2026-12-31" }],
        }]);
        let route = |id: &str, number: &str| serde_json::json!({ "source": 0, "id": id, "short_name": number, "long_name": "Navette", "agency": "STM", "forward": [[18, 0, 0, 0, 0, 0]] });
        let mut stop = page.stop("half", true, 50.0, -8.0);
        stop["routes"] = serde_json::json!(["a", "b", "c", "d"]);
        page.answer(sources, serde_json::json!({ "routes": [route("a", "24"), route("b", "12"), route("c", "24"), route("d", "")], "stops": [stop] }));
        let section = page.sheet.vm().transit_section().expect("the facts are in");
        assert_eq!(section.stops[0].stop.routes, ["24", "12", "Navette"]);
        sync::hub::reset();
    }

    // A route's id is its feed's own: two feeds may give one to different routes.
    #[test]
    fn a_stop_of_the_street_page_takes_its_route_and_agency_from_its_own_feed() {
        sync::hub::reset();
        let mut page = StreetPage::open();
        let source = |feed: &str| {
            serde_json::json!({
                "feed": feed, "version": "abc", "fetched": "2026-02-20",
                "seasons": [{ "start": "2026-01-01", "end": "2026-12-31" }],
            })
        };
        let route = |source: u32, id: &str, number: &str, agency: &str| serde_json::json!({ "source": source, "id": id, "short_name": number, "long_name": "", "agency": agency, "forward": [[18, 0, 0, 0, 0, 0]] });
        let mut stop = page.stop("half", true, 50.0, -8.0);
        stop["source"] = serde_json::json!(1);
        // the stop's feed also has a route that does not serve it, listed first
        let routes = [route(0, "r24", "24", "STM"), route(1, "r9", "9", "Exo"), route(1, "r24", "124", "RTL")];
        page.answer(serde_json::json!([source("f-stm"), source("f-rtl")]), serde_json::json!({ "routes": routes, "stops": [stop] }));
        let section = page.sheet.vm().transit_section().expect("the facts are in");
        let stop = &section.stops[0].stop;
        assert_eq!((stop.routes.as_slice(), stop.agency.as_str()), (["124".to_owned()].as_slice(), "RTL"));
        sync::hub::reset();
    }

    // OpenStreetMap commonly maps a relation for each direction or variant of a route.
    #[test]
    fn the_street_page_lists_openstreetmap_s_routes_once_each_way() {
        sync::hub::reset();
        let mut page = StreetPage::open();
        let relation = |id: u32, name: &str, forward: bool| serde_json::json!({ "id": id, "reference": "2", "name": name, "operator": "STM", "forward": forward, "backward": !forward });
        let street = serde_json::json!({ "osm": [relation(1, "Bus 2 east", true), relation(2, "Bus 2 west", false), relation(3, "Bus 2 east again", true)] });
        page.answer(serde_json::json!([]), street);
        let section = page.sheet.vm().transit_section().expect("the facts are in");
        assert!(!section.timetable);
        let routes: Vec<_> = section.routes.iter().map(|r| (r.name.as_str(), r.forward, r.backward, r.buses_per_hour)).collect();
        assert_eq!(routes, [("Bus 2 east", true, false, None), ("Bus 2 west", false, true, None)]);
        sync::hub::reset();
    }

    #[test]
    fn the_street_page_without_an_answer_is_left_as_it_is() {
        sync::hub::reset();
        let page = StreetPage::open();
        assert_eq!(page.sheet.vm().transit_section(), None, "asked, not answered");
        page.t.transit.answer(Err(cityloom_util_ports_model::ports::NoAnswer));
        assert_eq!(page.sheet.vm().transit_section(), None);
        sync::hub::reset();
    }

    /// The page of junction 2 of `testville_in_p1`'s roads, where streets 1 (from the west), 2 (to the east) and 3 (to the
    /// north) meet, and what answers it.
    struct JunctionPage {
        t: cityloom_util_ports_model::ports::TestPorts,
        editor: junction::Editor,
        frame: cityloom_streetsmodel::Frame,
    }

    impl JunctionPage {
        fn open() -> JunctionPage {
            let mut t = testville_in_p1("/intersection.html?junction=2&project=p1");
            let fetcher = std::rc::Rc::new(cityloom_util_ports_model::ports::FakeFetcher::default());
            t.ports.fetcher = fetcher.clone();
            let (editor, store) = open_junction_with_store(t.ports.clone(), 2).expect("junction 2, in p1");
            let area = store.area().clone();
            fetcher.answer(Ok(cityloom_util_place_model::tiles::testing::covering(area.lat, area.lon, None, "A road").0));
            JunctionPage { t, editor, frame: area.bounds().frame() }
        }

        /// The server answers with these streets, and at the junction's node these routes.
        fn answer(&mut self, sources: serde_json::Value, streets: serde_json::Value, routes: serde_json::Value, osm: serde_json::Value) {
            let junctions = serde_json::json!([{ "node": 2, "routes": routes, "osm": osm }]);
            let body = serde_json::json!({ "stamp": "s1", "facts": { "sources": sources, "streets": streets, "junctions": junctions } });
            assert!(self.t.transit.answer(Ok(body.to_string().into_bytes())));
        }

        /// A stored street on way `way`, from `a` to `b` in metres, with `routes` of its own.
        fn street(&self, way: u32, a: (f64, f64), b: (f64, f64), routes: serde_json::Value) -> serde_json::Value {
            serde_json::json!({ "ways": [way], "line": [self.frame.lon_lat(a.0, a.1), self.frame.lon_lat(b.0, b.1)], "routes": routes })
        }

        fn source(&self) -> std::rc::Rc<dyn junction::JunctionTransitSource> {
            self.editor.vm().timetable_source().expect("handed to the page")
        }
    }

    fn feed(id: &str, fetched: &str) -> serde_json::Value {
        serde_json::json!({ "feed": id, "version": "abc", "fetched": fetched, "seasons": [{ "start": "2026-01-01", "end": "2026-12-31" }] })
    }

    /// `per_hour` buses in each hour of a weekday morning, as a season's departures.
    fn mornings(per_hour: u32) -> serde_json::Value {
        serde_json::json!([[per_hour * 3, 0, 0, 0, 0, 0]])
    }

    #[test]
    fn the_junction_page_is_given_its_routes_by_street() {
        sync::hub::reset();
        let mut page = JunctionPage::open();
        // two feeds give one id to different routes: each passage takes its own feed's
        let route = |source: u32, number: &str, name: &str, agency: &str| serde_json::json!({ "source": source, "id": "r24", "short_name": number, "long_name": name, "agency": agency, "forward": mornings(8), "backward": mornings(3) });
        let streets = [
            page.street(1, (0.0, 0.0), (100.0, 0.0), serde_json::json!([route(0, "24", "Sherbrooke", "STM"), route(1, "", "Navette", "RTL")])),
            page.street(2, (100.0, 0.0), (200.0, 0.0), serde_json::json!([route(0, "24", "Sherbrooke", "STM"), route(1, "", "Navette", "RTL")])),
        ];
        let passage = |source: u32| {
            serde_json::json!({ "source": source, "route": "r24", "from_ways": [1], "to_ways": [2], "turn": "straight",
                "from_forward": true, "to_forward": true, "departures": mornings(8) })
        };
        assert_eq!(page.t.transit.calls().len(), 1, "the claims and the list share one ask");
        assert_eq!(page.editor.vm().transit_list(None), None, "asked, not answered");
        page.answer(
            serde_json::json!([feed("f-stm", "2026-02-20"), feed("f-rtl", "2026-03-01")]),
            serde_json::json!(streets),
            serde_json::json!([passage(0), passage(1)]),
            serde_json::json!([]),
        );

        let source = page.source();
        assert_eq!(source.timetable(), Some(true));
        let passages = source.passages().expect("the facts are in");
        let found: Vec<_> = passages.iter().map(|p| (p.reference.as_str(), p.agency.as_str(), p.fetched.as_deref(), p.from, p.to)).collect();
        // by the city's street numbers; a route with no number goes by its name
        assert_eq!(found, [("24", "STM", Some("2026-02-20"), Some(1), Some(2)), ("Navette", "RTL", Some("2026-03-01"), Some(1), Some(2))]);
        assert_eq!(passages[0].turn, Some(junction::model::transit_facts::PassageTurn::Straight));
        assert_eq!(passages[0].buses_per_hour.map(|b| b[0]), Some(8.0));
        let list = page.editor.vm().transit_list(None).expect("listed");
        assert_eq!(list.groups.len(), 1);
        assert_eq!(list.groups[0].rows.len(), 2);
        sync::hub::reset();
    }

    #[test]
    fn the_arm_s_buses_are_those_coming_towards_the_junction() {
        sync::hub::reset();
        let mut page = JunctionPage::open();
        let route = |id: &str| serde_json::json!({ "source": 0, "id": id, "short_name": id, "long_name": "", "agency": "STM", "forward": mornings(8), "backward": mornings(3) });
        let streets = [
            page.street(1, (0.0, 0.0), (100.0, 0.0), serde_json::json!([route("24")])),
            page.street(2, (100.0, 0.0), (200.0, 0.0), serde_json::json!([route("24"), route("80")])),
        ];
        page.answer(serde_json::json!([feed("f-stm", "2026-02-20")]), serde_json::json!(streets), serde_json::json!([]), serde_json::json!([]));
        let source = page.source();
        // road 1 ends at the junction, road 2 starts there
        assert_eq!((source.arm_buses(1), source.arm_buses(2)), (Some(8.0), Some(6.0)));
        assert_eq!(source.arm_buses(3), None, "nothing is said of it");
        assert_eq!(source.arm_buses(99), None);
        sync::hub::reset();
    }

    // A loop road's only arm is its first end, and a road that does not touch the node comes to it by neither way.
    #[test]
    fn a_road_s_way_towards_the_junction_is_backward_for_a_loop_and_none_for_a_road_elsewhere() {
        use cityloom_streetsmodel::{Edge, NodeId, RoadId};
        let towards = |from, to| way_towards(&Edge { id: RoadId(1), from: NodeId(from), to: NodeId(to) }, NodeId(2));
        assert_eq!((towards(1, 2), towards(2, 3)), (Some(0), Some(1)));
        assert_eq!(towards(2, 2), Some(1), "a loop");
        assert_eq!(towards(3, 4), None);
    }

    #[test]
    fn each_turn_of_the_facts_is_the_same_turn_on_the_junction_page() {
        use junction::model::transit_facts::PassageTurn;
        sync::hub::reset();
        let mut page = JunctionPage::open();
        let routes: Vec<_> = ["straight", "left", "right", "u_turn"]
            .iter()
            .map(|turn| serde_json::json!({ "source": 0, "route": turn, "from_ways": [1], "to_ways": [2], "turn": turn }))
            .collect();
        page.answer(serde_json::json!([feed("f-stm", "2026-02-20")]), serde_json::json!([]), serde_json::json!(routes), serde_json::json!([]));
        let turns: Vec<_> = page.source().passages().expect("the facts are in").iter().map(|p| p.turn).collect();
        assert_eq!(turns, [PassageTurn::Straight, PassageTurn::Left, PassageTurn::Right, PassageTurn::UTurn].map(Some));
        sync::hub::reset();
    }

    // A feed with no season says nothing of how often its routes run: a sum without them would be too low.
    #[test]
    fn an_arm_with_a_route_of_unknown_frequency_has_no_figure() {
        sync::hub::reset();
        let mut page = JunctionPage::open();
        let route =
            |source: u32| serde_json::json!({ "source": source, "id": "r", "short_name": "24", "long_name": "", "agency": "STM", "forward": mornings(8) });
        let street = page.street(1, (0.0, 0.0), (100.0, 0.0), serde_json::json!([route(0), route(1)]));
        let undated = serde_json::json!({ "feed": "f-new", "version": "abc", "fetched": "2026-02-20", "seasons": [] });
        page.answer(serde_json::json!([feed("f-stm", "2026-02-20"), undated]), serde_json::json!([street]), serde_json::json!([]), serde_json::json!([]));
        assert_eq!(page.source().arm_buses(1), None);
        sync::hub::reset();
    }

    #[test]
    fn an_arm_with_only_stops_has_no_figure() {
        sync::hub::reset();
        let mut page = JunctionPage::open();
        let [lon, lat] = page.frame.lon_lat(50.0, -8.0);
        let mut street = page.street(1, (0.0, 0.0), (100.0, 0.0), serde_json::json!([]));
        street["stops"] = serde_json::json!([{ "source": 0, "id": "s", "name": "s", "forward": true, "lon": lon, "lat": lat, "routes": [] }]);
        page.answer(serde_json::json!([feed("f-stm", "2026-02-20")]), serde_json::json!([street]), serde_json::json!([]), serde_json::json!([]));
        assert_eq!(page.source().arm_buses(1), None);
        sync::hub::reset();
    }

    #[test]
    fn an_openstreetmap_route_reaches_the_junction_page_with_no_feed_or_figure() {
        sync::hub::reset();
        let mut page = JunctionPage::open();
        page.answer(serde_json::json!([]), serde_json::json!([]), serde_json::json!([]), serde_json::json!([{ "id": 7, "reference": "747" }]));
        let source = page.source();
        assert_eq!(source.timetable(), Some(false));
        let passages = source.passages().expect("the facts are in");
        let found: Vec<_> = passages.iter().map(|p| (p.reference.as_str(), p.fetched.clone(), p.from, p.buses_per_hour)).collect();
        assert_eq!(found, [("747", None, None, None)]);
        assert_eq!(source.arm_buses(1), None);
        sync::hub::reset();
    }

    #[test]
    fn a_junction_editor_opened_in_a_project_has_the_store_of_the_project_s_area() {
        sync::hub::reset();
        let t = testville_in_p1("/intersection.html?junction=2&project=p1");
        let (_, store) = open_junction_with_store(t.ports.clone(), 2).expect("junction 2, in p1");
        assert_eq!(store.area().name, "Testville");
        sync::hub::reset();
    }

    #[test]
    fn an_edit_on_a_junction_opened_in_a_project_is_kept_in_that_project_s_city() {
        sync::hub::reset();
        let t = testville_in_p1("/intersection.html?junction=2&project=p1");
        let (editor, store) = open_junction_with_store(t.ports.clone(), 2).expect("junction 2, in p1");
        let vm = editor.vm();
        let arm = vm.read(|j| j.current().arms[0].uid);
        assert!(vm.apply(|j| j.set_corner(arm, 7_000)));
        editor.flush();
        let kept = store.open().junction_editor(2, store.region()).unwrap();
        assert_eq!(kept.current().arms[0].corner_mm, 7_000);
        sync::hub::reset();
    }

    #[test]
    fn a_junction_s_compared_designs_are_those_the_project_s_city_keeps() {
        use cityloom_util_design::compare::{CompareHost, Pick};
        use cityloom_util_design_model::scenario_terms::{Action, ScenarioStore};
        sync::hub::reset();
        let t = testville_in_p1("/compare.html?junction=2&project=p1");
        let own = cityloom_util_ports_model::scoped::in_project(t.ports.clone(), "p1").storage;
        let area = project::context::area_of(&*own);
        let binding = city::binding::CityBinding::junction(city::store::CityStore::current(own, area), 2);
        let id = binding.act(Action::Create("Raised".into())).unwrap().unwrap();
        let mut j = binding.junction_editor(Some(id)).unwrap();
        assert!(j.set_raised(true));
        binding.keep_junction_in(j.snapshot(), Some(id)).unwrap();
        let ports = project::context::peek(t.ports.clone()).expect("p1 is here");
        let vm = compare_junction_vm(ports, i18n_for(Locale::En), 2).expect("junction 2, compared");
        assert_eq!(vm.compare_state().pick_now(Pick::B), Some(id));
        assert_eq!(vm.summary().also, [cityloom_util_text_model::said::Said::new("cmp-other-raised")]);
        sync::hub::reset();
    }

    #[test]
    fn the_compared_place_is_read_from_the_query_alone() {
        assert_eq!(compared_place("/compare.html?street=7&b=2", "street"), Some(7));
        assert_eq!(compared_place("/compare.html?project=p1&junction=12", "junction"), Some(12));
        assert_eq!(compared_place("/compare.html?street=7#top", "street"), Some(7));
        assert_eq!(compared_place("/compare.html?street=0", "street"), None);
        assert_eq!(compared_place("/compare.html?streets=7", "street"), None);
        assert_eq!(compared_place("/compare.html", "street"), None);
    }

    #[test]
    fn the_comparison_shows_lengths_in_the_units_the_shell_chooses() {
        use cityloom_util_design::compare::CompareHost;
        use cityloom_util_text_model::units::Units;
        use shell::Target;
        let (mut ports, _, storage, _) = cityloom_util_ports_model::ports::test_ports_with_time();
        let page = std::rc::Rc::new(cityloom_util_ports_model::ports::FakePage::default());
        ports.page = page.clone();
        let own: std::rc::Rc<dyn cityloom_util_ports_model::ports::Storage> =
            std::rc::Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(storage, "p1"));
        let store = city::store::CityStore::sample(own.clone());
        let edge = store.open().view(0).edges[0].uid;
        *page.path.borrow_mut() = format!("/compare.html?street={edge}");
        ports.storage = own;
        let binding = city::binding::CityBinding::street(store, edge);
        let vm =
            street::vm::compare::StreetCompareVm::new(ports, i18n_for(Locale::En), std::rc::Rc::new(binding), std::rc::Rc::new(street::vm::areas::NoAreas))
                .unwrap();
        let target = CompareTarget::new(Some("p1".into()), vm.clone());
        assert_eq!(vm.units(), Units::Metres, "the shell starts in metres, as every page does");
        target.set_units(Units::Feet);
        assert_eq!(vm.units(), Units::Feet);
        assert_eq!(target.project().as_deref(), Some("p1"));
        assert!(target.apply_region(0));
        assert_eq!(target.region_id(), cityloom_util_text_model::catalogue::REGIONS[0].id);
    }

    // ---- what the shell is handed -------------------------------------------------------------

    /// A browser holding `testville_in_p1`'s city and a copy of a shared design of the same place, its street page open.
    fn on_a_copy() -> (cityloom_util_ports_model::ports::TestPorts, String) {
        let t = testville_in_p1("/street.html?street=1&project=p1");
        let area = cityloom_util_place_model::area::Area::new("Testville", 1.0, 2.0).to_query();
        let copy = project::copies::keep(&t.ports.storage, "tok", "Shared", &area, &[]).unwrap();
        *t.page.path.borrow_mut() = format!("/street.html?street=1&project={copy}");
        (t, copy)
    }

    /// What the shell's projects answer to a fork; the tests' photo store answers at once.
    fn fork_through(
        shell: &shell::ShellPorts,
        t: &cityloom_util_ports_model::ports::TestPorts,
        copy: &str,
    ) -> Result<shell::ports::Forked, shell::ports::Unforked> {
        let answer = std::rc::Rc::new(std::cell::RefCell::new(None));
        let told = answer.clone();
        shell.project.fork(&t.ports.photos, copy, Box::new(move |forked| *told.borrow_mut() = Some(forked)));
        answer.take().expect("answered at once")
    }

    /// The copy is read-only, is known for a copy, and is forked into a project listed among the person's own.
    fn assert_real_projects(shell: &shell::ShellPorts, t: &cityloom_util_ports_model::ports::TestPorts, copy: &str) {
        assert!(shell.project.read_only(Some(copy), ""));
        assert!(!shell.project.read_only(Some("p1"), ""));
        assert!(shell.project.read_only(Some("p1"), "view=1"));
        assert!(shell.project.is_copy(copy) && !shell.project.is_copy("p1"));
        let forked = fork_through(shell, t, copy).expect("forked");
        let listed = project::ProjectStore::new(t.ports.storage.clone()).list();
        assert!(listed.iter().any(|p| p.id == forked.id && p.name == forked.name), "{listed:?}");
        assert_eq!(fork_through(shell, t, "p1"), Err(shell::ports::Unforked::Gone));
    }

    #[test]
    fn a_street_sheet_hands_its_shell_the_person_s_projects_even_on_a_copy_it_only_reads() {
        sync::hub::reset();
        let (t, copy) = on_a_copy();
        let (sheet, _) = open_street_with_store(t.ports.clone(), 1).expect("street 1, in the copy");
        assert_real_projects(sheet.shell_ports(), &t, &copy);
        sync::hub::reset();
    }

    #[test]
    fn a_junction_editor_hands_its_shell_the_person_s_projects_even_on_a_copy_it_only_reads() {
        sync::hub::reset();
        let (t, copy) = on_a_copy();
        *t.page.path.borrow_mut() = format!("/intersection.html?junction=2&project={copy}");
        let (editor, _) = open_junction_with_store(t.ports.clone(), 2).expect("junction 2, in the copy");
        assert_real_projects(editor.shell_ports(), &t, &copy);
        sync::hub::reset();
    }

    #[test]
    fn the_shell_is_handed_the_discard_of_a_project_s_stale_edits() {
        use cityloom_util_ports_model::ports::Storage;
        sync::hub::reset();
        let t = cityloom_util_ports_model::ports::test_ports_full();
        let stale = serde_json::json!({"version": city::edits::IMPORT_STAMP_VERSION, "streets": {"w1~n1~n2": {"ways": [1]}}, "junctions": {}});
        t.storage.remember("cityloom-edits@p1", &stale.to_string());
        let shell = shell_ports_over(&t.ports, i18n_for(Locale::En));
        assert_eq!(shell.stale.discard("p2"), 0, "another project's edits are left");
        assert_eq!(shell.stale.discard("p1"), 1);
        assert_eq!(shell.stale.discard("p1"), 0, "and none is found again");
        sync::hub::reset();
    }

    #[test]
    fn the_shell_is_handed_the_export_of_the_page_s_project() {
        sync::hub::reset();
        let t = testville_in_p1("/street.html?street=1&project=p1");
        let (sheet, _) = open_street_with_store(t.ports.clone(), 1).expect("street 1, in p1");
        let vm = sheet.view_model();
        assert!(vm.apply(|e| e.set_speed(Some(30))));
        sheet.flush();
        sheet.shell_ports().export.clone().export();
        assert_holds_p1_s_work(&t, &t.files.take_saved());
        sync::hub::reset();
    }

    /// `saved` is one archive, of the area and the street work of project p1.
    fn assert_holds_p1_s_work(t: &cityloom_util_ports_model::ports::TestPorts, saved: &[(String, String)]) {
        use cityloom_util_ports_model::ports::Storage;
        let [(_, text)] = saved else { panic!("one file is offered: {saved:?}") };
        let file: serde_json::Value = serde_json::from_str(text).unwrap();
        let kept: serde_json::Value = serde_json::from_str(&t.storage.recall("cityloom-edits@p1").expect("p1's edits")).unwrap();
        assert!(!kept["streets"].as_object().unwrap().is_empty());
        assert_eq!(file["edits"], kept);
        assert!(file["area"].as_str().unwrap().contains("Testville"), "{}", file["area"]);
    }

    /// The street work of `testville_in_p1`, as a browser from before projects keeps it: under the bare keys, with no
    /// project listed.
    fn work_from_before_projects() -> cityloom_util_ports_model::ports::TestPorts {
        use cityloom_util_ports_model::ports::Storage;
        let old = testville_in_p1("/street.html?street=1&project=p1");
        let (sheet, _) = open_street_with_store(old.ports.clone(), 1).expect("street 1, in p1");
        assert!(sheet.view_model().apply(|e| e.set_speed(Some(30))));
        sheet.flush();
        let t = cityloom_util_ports_model::ports::test_ports_full();
        t.storage.remember("cityloom-edits", &old.storage.recall("cityloom-edits@p1").expect("p1's edits"));
        t.storage.remember("cityloom-area", &cityloom_util_place_model::area::Area::new("Testville", 1.0, 2.0).to_query());
        *t.page.path.borrow_mut() = "/account.html".into();
        t
    }

    #[test]
    fn the_account_page_s_shell_exports_the_work_from_before_projects() {
        sync::hub::reset();
        let t = work_from_before_projects();
        account_shell_ports(&t.ports, i18n_for(Locale::En)).export.export();
        let saved = t.files.take_saved();
        let [(_, text)] = &saved[..] else { panic!("the work moved into p1 is offered as a file: {saved:?}") };
        let file: serde_json::Value = serde_json::from_str(text).unwrap();
        assert!(!file["edits"]["streets"].as_object().unwrap().is_empty(), "{text}");
        assert_eq!(file["app_version"], env!("CARGO_PKG_VERSION"), "the product's version");
        sync::hub::reset();
    }

    /// The Account page syncs as soon as it knows who is signed in (its shell builds the sync), and a sign-in comes back
    /// here: the work from before projects must be in the first project before anything of the page is built, as on the
    /// home page, so the archive finds it and the sync carries it.
    #[test]
    fn the_page_moves_the_work_from_before_projects_before_it_builds_anything() {
        let source = include_str!("lib.rs");
        let body_of = |start: &str| source.split_once(start).expect(start).1.split_once("\n}\n").expect("the end of its body").0;
        let mount = body_of("pub fn mount_account()");
        let ports = mount.find("account_shell_ports(").expect("the page moves the work and makes its ports");
        assert!(ports < mount.find("account::draw_page(").expect("the page is drawn"), "the move comes before the view-model");
        let made = body_of("fn account_shell_ports(");
        let moved = made.find("project::migrate::move_legacy_work(").expect("the work is moved");
        assert!(moved < made.find("shell_ports_over(").expect("the ports are made"), "the move comes first");
    }

    #[test]
    fn a_fork_the_browser_or_a_newer_list_refuses_says_which() {
        use cityloom_util_ports_model::ports::Storage;
        use shell::ports::Unforked;
        let t = cityloom_util_ports_model::ports::test_ports_full();
        let copy = project::copies::keep(&t.ports.storage, "tok", "Shared", "area=45.5,-73.5&name=A", &[("cityloom-restrictions", "{}")]).unwrap();
        let shell = shell_ports_over(&t.ports, i18n_for(Locale::En));
        t.storage.refuse("cityloom-restrictions@p1");
        assert_eq!(fork_through(&shell, &t, &copy), Err(Unforked::NotKept));
        t.storage.refuse_nothing();
        t.storage.remember(project::store::PROJECTS_KEY, "{\"version\":99,\"projects\":[]}");
        assert_eq!(fork_through(&shell, &t, &copy), Err(Unforked::Newer));
    }

    /// Each kind's source is the slice that keeps it: what it writes lands in that slice's document.
    #[test]
    fn each_kind_of_record_comes_from_the_slice_that_keeps_it() {
        use cityloom_util_ports_model::ports::Storage;
        use serde_json::json;
        let area = "area=45.5000,-73.6000&name=Home";
        let ring = json!([[-73.6, 45.52], [-73.59, 45.52], [-73.59, 45.53]]);
        let sources = record_sources();
        let cases = [
            (&sources.street, "w1", json!({"import": 11}), "cityloom-edits", r#"{"streets":{"w1":{"import":11}},"version":17}"#),
            (&sources.junction, "n7", json!({"import": 11}), "cityloom-edits", r#"{"junctions":{"n7":{"import":11}},"version":17}"#),
            (
                &sources.rule,
                "r-1",
                json!({"name": "R", "rule": {"kind": "car_free"}, "ring": ring}),
                "cityloom-restrictions",
                r#"{"next_id":1,"restrictions":{"r-1":{"name":"R","ring":[[-73.6,45.52],[-73.59,45.52],[-73.59,45.53]],"rule":{"kind":"car_free"}}},"version":1}"#,
            ),
            (&sources.area, "current", json!({"query": area}), "cityloom-area", area),
            (&sources.milestone, "m-1", json!({"name": "One"}), "cityloom-milestones", r#"{"milestones":{"m-1":{"name":"One"}},"version":1}"#),
            (&sources.presentation, "current", json!({"version": 1, "title": "T"}), "cityloom-presentation", r#"{"title":"T","version":1}"#),
            (&sources.standards, "current", json!({"version": 1, "profile": "builtin"}), "cityloom-project-standards", r#"{"profile":"builtin","version":1}"#),
        ];
        for (source, key, body, kept_under, kept) in cases {
            let t = cityloom_util_ports_model::ports::test_ports_full();
            assert!(source.write(&t.ports.storage, key, &body), "{kept_under}");
            assert_eq!(t.storage.recall(kept_under).as_deref(), Some(kept), "{kept_under}");
            assert_eq!(t.storage.keys(), [kept_under], "{kept_under}");
        }
        let t = cityloom_util_ports_model::ports::test_ports_full();
        let project = json!({"name": "Plateau", "area": area, "created_at": "2027-01-15T08:00:00.000Z"});
        assert!(sources.projects.write(&t.ports.storage, "p1", &project));
        assert_eq!(t.storage.keys(), [project::store::PROJECTS_KEY]);
        assert_eq!(sources.projects.synced(&t.ports.storage), ["p1"]);

        // a photo: the presentation says what one is and whether it is wanted, the projects whose they are
        let photo = sources.photos.photo("p-1", &json!({"alt": "A crossing", "mime": "image/jpeg", "data": "AQID"})).expect("a photo");
        assert_eq!((photo.id.as_str(), photo.alt.as_str(), photo.mime.as_str(), &photo.bytes[..]), ("p-1", "A crossing", "image/jpeg", &[1, 2, 3][..]));
        assert!(sources.photos.photo("p-1", &json!({"data": "AQID"})).is_none());
        let t = cityloom_util_ports_model::ports::test_ports_full();
        assert!(!sources.photos.named(&t.ports.storage, "p-1"), "no presentation names it");
        assert!(sources.presentation.write(&t.ports.storage, "current", &json!({"version": 1, "steps": [{"place": "w1", "photos": ["p-1"]}]})));
        assert!(sources.photos.named(&t.ports.storage, "p-1") && !sources.photos.named(&t.ports.storage, "p-2"));
        assert!(t.storage.remember("cityloom-presentation", r#"{"version":99}"#));
        assert!(sources.photos.named(&t.ports.storage, "p-2"), "one that cannot be read may name any");
        for key in ["p1:p-1", "p10:p-1"] {
            t.ports.photos.put(key, photo.clone(), Box::new(|_| {}));
        }
        sources.projects.forget_photos(&t.ports.photos, "p1");
        let left = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let answer = left.clone();
        t.ports.photos.keys("", Box::new(move |keys| *answer.borrow_mut() = keys));
        assert_eq!(left.take(), ["p10:p-1"]);
    }

    #[test]
    fn the_shell_s_export_does_nothing_on_a_page_in_no_project() {
        let t = cityloom_util_ports_model::ports::test_ports_full();
        shell_ports_over(&t.ports, i18n_for(Locale::En)).export.export();
        assert!(t.files.take_saved().is_empty());
    }
}
