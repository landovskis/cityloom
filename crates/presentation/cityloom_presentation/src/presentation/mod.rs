//! The presentation: a project's walk through some of its places, for a council or a neighbourhood (see `CLAUDE.md`).

pub mod document;
pub mod format;
mod merge;
pub mod model;
#[cfg(any(test, feature = "testing"))]
pub mod photos;
#[cfg(not(any(test, feature = "testing")))]
mod photos;
pub mod records;
pub mod step;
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

use cityloom_plugin::{Plugin, PluginKind, Words};
use leptos::prelude::*;
use wasm_bindgen::prelude::*;

use crate::city::store::CityStore;
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_text_model::i18n::{I18n, Resources};

/// What the presentation says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// Presentation mode, an output plugin: its words. Its page is the full screen plugin's.
pub struct PresentationPlugin;

/// The one `PresentationPlugin`.
pub const PLUGIN: PresentationPlugin = PresentationPlugin;

impl Plugin for PresentationPlugin {
    fn id(&self) -> &'static str {
        "presentation"
    }

    fn kind(&self) -> PluginKind {
        PluginKind::Output
    }

    fn words(&self) -> Words {
        RESOURCES
    }
}

/// Draws the presentation panel into `#presentation-slot` in the words of `i18n`, over the city `ports.storage` keeps.
/// The panel draws nothing until its level is shown (`PanelVm::shown`). The page's entry point (`lib.rs`) puts it
/// together.
pub fn mount_panel(ports: Ports, i18n: Rc<I18n>, store: CityStore, copied: Copied, format: Rc<dyn format::Format>) -> Rc<PanelVm> {
    let panel = PanelVm::new(ports, i18n, Rc::new(move || store.has_network().then(|| store.open())), format, copied);
    // the map is where a presentation is made ready: a new build's worker is installed as the page is opened
    panel.format().register();
    let slot_id = "presentation-slot";
    let slot = leptos::prelude::document().get_element_by_id(slot_id).unwrap_or_else(|| panic!("the page has no #{slot_id}"));
    let shown = panel.clone();
    leptos::mount::mount_to(slot.unchecked_into(), move || view! { <view::PresentationView vm=shown/> }).forget();
    panel
}
