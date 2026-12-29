//! The presentation: a project's walk through some of its places, for a council or a neighbourhood (see `CLAUDE.md`).

pub mod document;
#[cfg(any(test, feature = "testing"))]
pub mod figure_svg;
#[cfg(not(any(test, feature = "testing")))]
mod figure_svg;
#[cfg(any(test, feature = "testing"))]
pub mod keys;
#[cfg(not(any(test, feature = "testing")))]
mod keys;
pub mod model;
#[cfg(any(test, feature = "testing"))]
pub mod offline;
#[cfg(not(any(test, feature = "testing")))]
mod offline;
#[cfg(any(test, feature = "testing"))]
pub mod offline_view;
#[cfg(not(any(test, feature = "testing")))]
mod offline_view;
#[cfg(any(test, feature = "testing"))]
pub mod offline_vm;
#[cfg(not(any(test, feature = "testing")))]
mod offline_vm;
#[cfg(any(test, feature = "testing"))]
pub mod photos;
#[cfg(not(any(test, feature = "testing")))]
mod photos;
pub mod present;
#[cfg(any(test, feature = "testing"))]
pub mod present_view;
#[cfg(not(any(test, feature = "testing")))]
mod present_view;
pub mod records;
pub mod step;
pub mod step_junction;
pub mod step_street;
pub mod store;
pub mod talk;
#[cfg(any(test, feature = "testing"))]
pub mod text;
#[cfg(not(any(test, feature = "testing")))]
mod text;
#[cfg(any(test, feature = "testing"))]
pub mod view;
#[cfg(not(any(test, feature = "testing")))]
mod view;
#[cfg(any(test, feature = "testing"))]
pub mod vm;
#[cfg(not(any(test, feature = "testing")))]
mod vm;

pub use vm::{Copied, PanelVm};

#[cfg(test)]
mod tests;

use std::rc::Rc;

use cityloom_plugin::{Page, Plugin, PluginKind};
use leptos::prelude::*;
use leptos::web_sys;
use wasm_bindgen::prelude::*;

use crate::city::store::CityStore;
use crate::shared::i18n::{I18n, Resources};
use crate::shared::platform::{BrowserMapper, MapCanvas};
use crate::shared::ports::Ports;

/// What the presentation says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// Presentation mode, an output plugin: its words and the page it provides.
pub const PLUGIN: Plugin = Plugin { id: "presentation", kind: PluginKind::Output, words: RESOURCES, page: Some(Page { file: "present.html", map: None }) };

/// Draws the presentation panel into `#presentation-slot` in the words of `i18n`, over the city of `store`.
/// Draws the present page into `#stage` and has the document's keys step through it. The page's entry point (`lib.rs`,
/// `mount_present`) makes `vm`.
pub fn mount_present(vm: Rc<present::PresentVm>) {
    let document = leptos::prelude::document();
    document.set_title(&vm.heading());
    let stage_id = "stage";
    let stage = document.get_element_by_id(stage_id).unwrap_or_else(|| panic!("the page has no #{stage_id}"));
    let shown = vm.clone();
    leptos::mount::mount_to(stage.unchecked_into(), move || view! { <present_view::PresentView vm=shown/> }).forget();
    let cb = Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(move |ev: web_sys::KeyboardEvent| on_keydown(&vm, &ev));
    let _ = document.add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
    // for the page's life
    cb.forget();
}

fn on_keydown(vm: &present::PresentVm, ev: &web_sys::KeyboardEvent) {
    let element = ev.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok());
    let within = |selector: &str| element.as_ref().is_some_and(|el| el.closest(selector).ok().flatten().is_some());
    let focused = if within("input, select, textarea, [contenteditable]") {
        keys::Focused::Field
    } else if within("button, a[href], summary") {
        keys::Focused::Pressable
    } else {
        keys::Focused::Page
    };
    let key = ev.key();
    if keys::held_press(&key, focused, ev.repeat()) {
        ev.prevent_default();
    }
    let press = keys::Press {
        key: &key,
        ctrl: ev.ctrl_key(),
        meta: ev.meta_key(),
        alt: ev.alt_key(),
        repeat: ev.repeat(),
        composing: ev.is_composing(),
        taken: keys::taken(&key, focused, ev.default_prevented()),
    };
    if let Some((go, prevent)) = keys::on_key(&press) {
        if prevent {
            ev.prevent_default();
        }
        vm.go(go);
    }
}

/// Gives the present page's two canvases, the maps the script made in `#present-before` and `#present-after`, to `vm`.
pub fn mount_canvases(vm: &Rc<present::PresentVm>, before: MapCanvas, after: MapCanvas) {
    let port = |id: &'static str, canvas: MapCanvas| present::CanvasPort {
        mapper: Rc::new(BrowserMapper::new(canvas)),
        size: Box::new(move || {
            let element = leptos::prelude::document().get_element_by_id(id);
            element.map_or([0.0, 0.0], |el| [f64::from(el.client_width()), f64::from(el.client_height())])
        }),
    };
    vm.mount_canvases(port("present-before", before), port("present-after", after));
}

/// Draws the presentation panel into `#presentation-slot` in the words of `i18n`, over the city `ports.storage` keeps.
/// The panel draws nothing until its level is shown (`PanelVm::shown`). The page's entry point (`lib.rs`) puts it
/// together.
pub fn mount_panel(ports: Ports, i18n: Rc<I18n>, store: CityStore, copied: Copied) -> Rc<PanelVm> {
    let area = store.area().clone();
    let panel = PanelVm::new(ports, i18n, Rc::new(move || store.has_network().then(|| store.open())), area, copied);
    // the map is where a presentation is made ready: a new build's worker is installed as the page is opened
    panel.offline().register();
    let slot_id = "presentation-slot";
    let slot = leptos::prelude::document().get_element_by_id(slot_id).unwrap_or_else(|| panic!("the page has no #{slot_id}"));
    let shown = panel.clone();
    leptos::mount::mount_to(slot.unchecked_into(), move || view! { <view::PresentationView vm=shown/> }).forget();
    panel
}
