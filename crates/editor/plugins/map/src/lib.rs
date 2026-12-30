//! The contract of a map plugin: a page plugin whose page is a map page, the city map with its own tools.

use cityloom_page_plugin::PagePlugin;

/// The goals and network checks a map page takes, by their ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapTools {
    pub goals: &'static [&'static str],
    pub checks: &'static [&'static str],
    /// The message of the page's window title.
    pub title: &'static str,
}

/// A plugin whose page is a map page. A travel plugin's is its category's rail item.
pub trait MapPlugin: PagePlugin {
    fn tools(&self) -> MapTools;
}
