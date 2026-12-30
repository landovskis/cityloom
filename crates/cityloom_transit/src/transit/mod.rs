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

use cityloom_map_plugin::{MapPlugin, MapTools};
use cityloom_plugin::{Category, Plugin, PluginKind, Words};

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
}

impl MapPlugin for TransitPlugin {
    fn map_file(&self) -> &'static str {
        "transit.html"
    }

    fn tools(&self) -> MapTools {
        MapTools { goals: &["buses"], checks: &["transit", "routes", "route-stops"], title: "transit-page-title", verdicts: false }
    }
}
