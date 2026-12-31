//! The portable design archive (issue #74): export a person's design work as one file, and import such a file
//! safely. `model` holds the format and the rules with no I/O, `vm` the Export and Import commands, `view` the Account
//! page's section, `text` the words of what was found.

use cityloom_util_text_model::i18n::Resources;

pub mod model;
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

pub use view::ArchiveView;
pub use vm::ArchiveVm;

/// What the archive section says, in both languages.
pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };
