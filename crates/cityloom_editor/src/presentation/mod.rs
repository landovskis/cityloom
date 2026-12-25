//! The presentation: a project's walk through some of its places, for a council or a neighbourhood (see `CLAUDE.md`).

pub mod model;
pub mod records;
pub mod store;
pub mod text;
pub mod view;
pub mod vm;

#[cfg(test)]
mod tests;

use std::rc::Rc;

use leptos::prelude::*;
use wasm_bindgen::prelude::*;

use crate::city::store::CityStore;
use crate::shared::i18n::{I18n, Resources};
use crate::shared::ports::Ports;

/// What the presentation says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// Draws the presentation panel into `#presentation-slot` in the words of `i18n`, over the city `ports.storage` keeps.
/// The panel draws nothing until its level is shown (`PanelVm::shown`). The page's entry point (`lib.rs`) puts it
/// together.
pub fn mount_panel(ports: Ports, i18n: Rc<I18n>) -> Rc<vm::PanelVm> {
    let store = CityStore::current(ports.storage.clone(), crate::project::context::area_of(&*ports.storage));
    let panel = vm::PanelVm::new(ports, i18n, Rc::new(move || store.has_network().then(|| store.open())));
    let slot_id = "presentation-slot";
    let slot = leptos::prelude::document().get_element_by_id(slot_id).unwrap_or_else(|| panic!("the page has no #{slot_id}"));
    let shown = panel.clone();
    leptos::mount::mount_to(slot.unchecked_into(), move || view! { <view::PresentationView vm=shown/> }).forget();
    panel
}
