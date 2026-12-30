//! Reporting: the design review report of a map, built from what the map has worked out (`ReportInput`), written as a
//! PDF and offered by the Share menu of the map pages. The core reaches it only through what `lib.rs` hands the shell.

use cityloom_plugin::{Plugin, PluginKind, Words};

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

pub use cityloom_reporting_model::reporting::{RESOURCES, from_documents};
pub use cityloom_reporting_model::reporting::{report, review};
pub use view::mount_report;
pub use vm::{Inputs, ReportVm};

pub struct ReportingPlugin;

/// The one `ReportingPlugin`.
pub const PLUGIN: ReportingPlugin = ReportingPlugin;

impl Plugin for ReportingPlugin {
    fn id(&self) -> &'static str {
        "reporting"
    }

    fn kind(&self) -> PluginKind {
        PluginKind::Output
    }

    fn words(&self) -> Words {
        RESOURCES
    }
}
