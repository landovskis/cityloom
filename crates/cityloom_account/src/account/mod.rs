//! The Account page: the person's name, the sign-ins linked to their account, where their work is kept, and deleting
//! the account. It reads and changes the account through the `Account` port.

use std::rc::Rc;

use leptos::prelude::*;
use wasm_bindgen::prelude::*;

use crate::shell::ShellPorts;
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_text_model::i18n::{I18n, Resources};

#[cfg(test)]
mod tests;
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

/// What the Account page says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// The Account page as the script sees it.
#[wasm_bindgen]
pub struct AccountPage(Rc<I18n>, ShellPorts);

#[wasm_bindgen]
impl AccountPage {
    /// Binds the shell every page shares (settings menu, sign-in menu, language) to this page.
    pub fn mount_shell(&self) {
        crate::shell::mount(self.1.clone(), self.0.clone(), Rc::new(crate::shell::Bare::default()), "details-details", crate::shell::NotesAtStart::Open);
    }
}

/// Draws the Account page into `#account-slot` and loads the account. `ports` are the page's root ports and `i18n` its
/// words; `shell` is what its shell is handed. The page's entry point (`lib.rs`, `mount_account`) calls it, having run
/// `any_spawner::Executor::init_wasm_bindgen()` and moved the work from before projects into the first project (so the
/// archive below finds it).
pub fn draw_page(ports: Ports, i18n: Rc<I18n>, shell: ShellPorts, document: crate::project::model::Document) -> AccountPage {
    let vm = vm::AccountVm::new(ports.clone(), i18n.clone());
    let slot_id = "account-slot";
    let slot = leptos::prelude::document().get_element_by_id(slot_id).unwrap_or_else(|| panic!("the page has no #{slot_id}"));
    vm.load();
    leptos::mount::mount_to(slot.unchecked_into(), move || view! { <view::AccountView vm=vm/> }).forget();
    // The design archive works on this device's storage, signed in or not, so it has a slot of its own. It holds the
    // work of the project opened last (the page is in none of its own), and does nothing when there is none; the
    // account stays the root storage's.
    if let Some(slot) = leptos::prelude::document().get_element_by_id("archive-slot") {
        let archive = crate::archive::ArchiveVm::for_page(ports, i18n.clone(), shell.version, document);
        leptos::mount::mount_to(slot.unchecked_into(), move || view! { <crate::archive::ArchiveView vm=archive/> }).forget();
    }
    AccountPage(i18n, shell)
}
