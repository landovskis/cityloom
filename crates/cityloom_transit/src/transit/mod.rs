//! The transit plugin, of the transit category: it declares its map page and holds that page's words. And which buses
//! use the streets and junctions of a project's area, how often and since when.

pub mod model;
mod on_place;
mod store;
mod vm;

#[cfg(test)]
mod tests;

pub use on_place::PlaceOnCity;
pub use store::TRANSIT_KEY;
pub use vm::TransitVm;

use cityloom_page_plugin::PagePlugin;
use cityloom_plugin::{Category, MapTools, Page, Plugin, PluginKind, Words};

/// What the slice says, in both languages.
pub const RESOURCES: Words = Words { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// The transit plugin, as the composition root lists it.
pub struct TransitPlugin;

/// The one `TransitPlugin`.
pub const PLUGIN: TransitPlugin = TransitPlugin;

impl Plugin for TransitPlugin {
    fn id(&self) -> &'static str {
        "transit"
    }

    fn kind(&self) -> PluginKind {
        PluginKind::Travel(Category::Transit)
    }

    fn words(&self) -> Words {
        RESOURCES
    }

    fn page(&self) -> Option<Page> {
        Some(Page {
            file: "transit.html",
            map: Some(MapTools { goals: &["buses"], checks: &["transit", "routes", "route-stops"], title: "transit-page-title" }),
        })
    }
}

impl PagePlugin for TransitPlugin {
    fn file(&self) -> &'static str {
        "transit.html"
    }
}
