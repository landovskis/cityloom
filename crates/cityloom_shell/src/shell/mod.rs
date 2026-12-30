//! What every page shares: the settings menu (units, region, theme), the details
//! and notes sidebars and the notes tabs. The view-model decides; the view binds
//! the markup each page keeps for them.

mod header;
pub mod ports;
mod rail;
pub mod session;
pub mod session_view;
pub mod share_view;
#[cfg(test)]
mod tests;
pub mod tray;
#[cfg(any(test, feature = "testing"))]
pub mod view;
#[cfg(not(any(test, feature = "testing")))]
mod view;
#[cfg(any(test, feature = "testing"))]
pub mod vm;
#[cfg(not(any(test, feature = "testing")))]
mod vm;

use cityloom_util_text_model::i18n::Resources;

pub use ports::{ShareItem, ShellPorts};
pub use rail::{CategoryRail, Leaving, RailItem};
pub use view::{mount, mount_with_notes};
pub use vm::NotesAtStart;
pub use vm::{Bare, Target};

/// What the shell says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };
