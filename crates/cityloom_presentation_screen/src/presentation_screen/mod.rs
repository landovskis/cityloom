//! Full screen: the present page (`web/present.html`), its keys and maps, and keeping it to run offline.

#[cfg(any(test, feature = "testing"))]
pub mod figure_svg;
#[cfg(not(any(test, feature = "testing")))]
mod figure_svg;
pub mod format;
#[cfg(any(test, feature = "testing"))]
pub mod keys;
#[cfg(not(any(test, feature = "testing")))]
mod keys;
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
pub mod present;
#[cfg(any(test, feature = "testing"))]
pub mod present_view;
#[cfg(not(any(test, feature = "testing")))]
mod present_view;
#[cfg(any(test, feature = "testing"))]
pub mod text;
#[cfg(not(any(test, feature = "testing")))]
mod text;

pub use format::ScreenFormat;

#[cfg(test)]
mod tests;

use std::rc::Rc;

use cityloom_page_plugin::PagePlugin;
use cityloom_plugin::{Page, Plugin, PluginKind, Words};
use leptos::prelude::*;
use leptos::web_sys;
use wasm_bindgen::prelude::*;

use crate::shared::i18n::Resources;
use crate::shared::platform::{BrowserMapper, MapCanvas};

/// What the present page and the offline line say, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

pub struct PresentationScreenPlugin;

/// The one `PresentationScreenPlugin`.
pub const PLUGIN: PresentationScreenPlugin = PresentationScreenPlugin;

impl Plugin for PresentationScreenPlugin {
    fn id(&self) -> &'static str {
        "presentation_screen"
    }

    fn kind(&self) -> PluginKind {
        PluginKind::Extension("presentation")
    }

    fn words(&self) -> Words {
        RESOURCES
    }

    fn page(&self) -> Option<Page> {
        Some(Page { file: "present.html", map: None })
    }
}

impl PagePlugin for PresentationScreenPlugin {
    fn file(&self) -> &'static str {
        "present.html"
    }
}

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
