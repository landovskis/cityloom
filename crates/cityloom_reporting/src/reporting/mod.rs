//! Reporting: the design review report of a map, built from what the map has worked out (`ReportInput`), written as a
//! PDF and offered by the Share menu of the map pages. The core reaches it only through what `lib.rs` hands the shell.

use cityloom_plugin::{Plugin, PluginKind};

use crate::shared::i18n::Resources;

#[cfg(test)]
mod tests;
#[cfg(any(test, feature = "testing"))]
pub mod view;
#[cfg(not(any(test, feature = "testing")))]
mod view;
#[cfg(any(test, feature = "testing"))]
pub mod vm;
#[cfg(not(any(test, feature = "testing")))]
mod vm;

pub use view::mount_report;
pub use vm::{Inputs, ReportVm};

pub const RESOURCES: Resources = Resources { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

pub const PLUGIN: Plugin = Plugin { id: "reporting", kind: PluginKind::Output, words: RESOURCES, page: None };
