//! The Account page: the person's name, the sign-ins linked to their account, where their work is kept, and deleting
//! the account. It reads and changes the account through the `Account` port.

use std::rc::Rc;

use leptos::prelude::*;
use wasm_bindgen::prelude::*;

use crate::shared::i18n::{I18n, Resources};
use crate::shared::ports::Ports;
use crate::shell::ShellPorts;

#[cfg(test)]
mod tests;
pub mod text;
pub mod view;
pub mod vm;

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
/// `any_spawner::Executor::init_wasm_bindgen()`.
pub fn draw_page(ports: Ports, i18n: Rc<I18n>, shell: ShellPorts) -> AccountPage {
    // This page syncs as soon as its shell knows who is signed in, and a sign-in comes back here: the work from before
    // projects is moved into the first project first, as on the home page (the archive below then finds it too).
    crate::project::migrate::move_legacy_work(&ports.storage, &i18n);
    let vm = vm::AccountVm::new(ports.clone(), i18n.clone());
    let slot_id = "account-slot";
    let slot = leptos::prelude::document().get_element_by_id(slot_id).unwrap_or_else(|| panic!("the page has no #{slot_id}"));
    vm.load();
    leptos::mount::mount_to(slot.unchecked_into(), move || view! { <view::AccountView vm=vm/> }).forget();
    // The design archive works on this device's storage, signed in or not, so it has a slot of its own. It holds the
    // work of the project opened last (the page is in none of its own), and does nothing when there is none; the
    // account stays the root storage's.
    if let Some(slot) = leptos::prelude::document().get_element_by_id("archive-slot") {
        let archive = crate::archive::vm::ArchiveVm::for_page(ports, i18n.clone());
        leptos::mount::mount_to(slot.unchecked_into(), move || view! { <crate::archive::view::ArchiveView vm=archive/> }).forget();
    }
    AccountPage(i18n, shell)
}
