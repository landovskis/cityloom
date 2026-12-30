//! The person's projects: named containers, each tied to an area. The home page is their list.

pub mod context;
pub mod copies;
#[cfg(any(test, feature = "testing"))]
pub mod getting;
#[cfg(not(any(test, feature = "testing")))]
mod getting;
pub mod in_shell;
pub mod loading;
pub mod migrate;
pub mod model;
pub mod records;
#[cfg(any(test, feature = "testing"))]
pub mod store;
#[cfg(not(any(test, feature = "testing")))]
mod store;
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

#[cfg(test)]
pub(crate) mod tests;

use std::rc::Rc;

use leptos::prelude::*;
use wasm_bindgen::prelude::*;

use crate::city::store::CHECKSUM_KEY;
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_text_model::i18n::{I18n, Resources};

pub use getting::GETTING_KEY;
pub use migrate::migrate_legacy;
pub use model::{Project, Refused};
pub use store::{DAMAGED_KEY, LAST_KEY, PROJECTS_KEY, ProjectStore, last_changed};

/// What the list of projects says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// Draws the list of projects into `#projects-slot` in the words of `i18n`, after moving the work kept from before
/// projects into the first project, and keeps it current when another tab changes the list. `ports` are the page's
/// root ports: the home page is in no project. `links` are the projects' share links (#221), which a project's deletion
/// ends first. The home page's entry point (`lib.rs`) calls this before anything of the page reads a project, since the
/// move decides which one that is.
pub fn mount_list(ports: Ports, i18n: Rc<I18n>, links: Rc<dyn model::ProjectLinks>, document: model::Document) -> Rc<vm::ProjectsVm> {
    let projects = vm::ProjectsVm::new_with(ports, i18n, links, document);
    let slot_id = "projects-slot";
    let slot = leptos::prelude::document().get_element_by_id(slot_id).unwrap_or_else(|| panic!("the page has no #{slot_id}"));
    let list = projects.clone();
    leptos::mount::mount_to(slot.unchecked_into(), move || view! { <view::ProjectsView vm=list/> }).forget();
    let other = projects.clone();
    let on_storage = Closure::<dyn FnMut(leptos::web_sys::StorageEvent)>::new(move |e: leptos::web_sys::StorageEvent| {
        if e.key().is_none_or(|k| redrawn_by(&k)) {
            other.refresh();
        }
    });
    let _ = leptos::prelude::window().add_event_listener_with_callback("storage", on_storage.as_ref().unchecked_ref());
    on_storage.forget();
    // A page restored by the Back button has heard of nothing that happened meanwhile.
    let restored = projects.clone();
    let on_show = Closure::<dyn FnMut(leptos::web_sys::PageTransitionEvent)>::new(move |e: leptos::web_sys::PageTransitionEvent| {
        if e.persisted() {
            restored.refresh();
        }
    });
    let _ = leptos::prelude::window().add_event_listener_with_callback("pageshow", on_show.as_ref().unchecked_ref());
    on_show.forget();
    projects
}

/// Whether the list is read again when another tab writes `key`: the list, what waits for streets, the sync's document,
/// or the streets of an area (their checksum is kept last).
fn redrawn_by(key: &str) -> bool {
    let streets = key.strip_prefix(CHECKSUM_KEY).is_some_and(|area| area.starts_with(':'));
    streets || [PROJECTS_KEY, GETTING_KEY, crate::sync::model::SYNC_KEY].contains(&key)
}
