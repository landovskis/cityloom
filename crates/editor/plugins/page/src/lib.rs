//! The contract of a page plugin: a plugin that has a page of its own.

use cityloom_plugin::Plugin;

/// A plugin that provides a page.
pub trait PagePlugin: Plugin {
    /// Its page's file in web/.
    fn file(&self) -> &'static str;
}
