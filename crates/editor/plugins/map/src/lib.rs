//! The contract of a map plugin: a plugin with a map page, the city map with its own tools.

pub mod network;

use cityloom_transitmodel::routes::RouteRead;
use network::{Ctx, NetworkReport};

/// The goals and network checks a map page takes, by their ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapTools {
    pub goals: &'static [&'static str],
    pub checks: &'static [&'static str],
    /// The message of the page's window title.
    pub title: &'static str,
    /// Whether the page has "Does it work?".
    pub verdicts: bool,
}

/// A plugin with a map page. A travel plugin's is its category's rail item.
pub trait MapPlugin {
    /// Its map page's file in web/.
    fn map_file(&self) -> &'static str;

    fn tools(&self) -> MapTools;

    /// Add this category's findings to the complete report, even on another category's page.
    fn check(&self, ctx: &Ctx, routes: &[RouteRead], report: &mut NetworkReport);
}
