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

use cityloom_plugin::{Category, MapTools, Page, Plugin, PluginKind, Words};

/// What the slice says, in both languages.
pub const RESOURCES: Words = Words { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// The transit plugin, as the composition root lists it.
pub const PLUGIN: Plugin = Plugin {
    id: "transit",
    kind: PluginKind::Travel(Category::Transit),
    words: RESOURCES,
    page: Some(Page {
        file: "transit.html",
        map: Some(MapTools { goals: &["buses"], checks: &["transit", "routes", "route-stops"], title: "transit-page-title" }),
    }),
};
