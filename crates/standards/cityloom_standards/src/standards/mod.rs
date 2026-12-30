//! Project-specific design standards: a profile of local thresholds that the street page's checks read in place of
//! the built-in ones. The model (figures, validation, what is active), the store (the browser's profiles) and the
//! Profiles section live here; the street page reads only `model` and `store`.

pub use cityloom_standards_model::standards::{RESOURCES, model, per_project, records, shipped, store};
#[cfg(test)]
mod tests;
pub use cityloom_standards_model::standards::text;
#[cfg(any(test, feature = "testing"))]
pub mod view;
#[cfg(not(any(test, feature = "testing")))]
mod view;
#[cfg(any(test, feature = "testing"))]
pub mod vm;
#[cfg(not(any(test, feature = "testing")))]
mod vm;

use std::rc::Rc;

use leptos::prelude::*;

use cityloom_util_ports_model::ports::Ports;
use cityloom_util_text_model::i18n::I18n;
use cityloom_util_text_model::units::Units;

/// Draws the Profiles section into `slot` (the street page's `#standards-slot`). `units` is read tracked, so that the
/// lengths follow the page's units; `on_change` is called when the profile in force, or what it holds, may have changed
/// (the page's checks are then drawn again).
pub fn mount_profiles(
    slot: leptos::web_sys::HtmlElement,
    ports: Ports,
    root: Rc<dyn cityloom_util_ports_model::ports::Storage>,
    owned: Rc<dyn Fn(&str) -> bool>,
    i18n: Rc<I18n>,
    units: Rc<dyn Fn() -> Units>,
    on_change: Rc<dyn Fn()>,
) {
    let vm = vm::StandardsVm::new_in(ports, root, owned, i18n, units, on_change);
    leptos::mount::mount_to(slot, move || view! { <view::Profiles vm=vm.clone()/> }).forget();
}
