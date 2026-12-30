//! The contract of a map plugin: a plugin with a map page, the city map with its own tools.

use cityloom_plugin::Plugin;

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
pub trait MapPlugin: Plugin {
    /// Its map page's file in web/.
    fn map_file(&self) -> &'static str;

    fn tools(&self) -> MapTools;
}
