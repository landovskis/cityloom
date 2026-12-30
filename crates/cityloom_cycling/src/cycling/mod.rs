//! The cycling page: a plugin of the cycling category. It declares its map page, and holds that page's words.

use cityloom_page_plugin::PagePlugin;
use cityloom_plugin::{Category, MapTools, Page, Plugin, PluginKind, Words};

/// What the cycling page says, in both languages.
pub const RESOURCES: Words = Words { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// The cycling plugin, as the composition root lists it.
pub struct CyclingPlugin;

/// The one `CyclingPlugin`.
pub const PLUGIN: CyclingPlugin = CyclingPlugin;

impl Plugin for CyclingPlugin {
    fn id(&self) -> &'static str {
        "cycling"
    }

    fn kind(&self) -> PluginKind {
        PluginKind::Travel(Category::Cycling)
    }

    fn words(&self) -> Words {
        RESOURCES
    }

    fn page(&self) -> Option<Page> {
        Some(Page { file: "cycling.html", map: Some(MapTools { goals: &[], checks: &["cycling"], title: "cycling-page-title" }) })
    }
}

impl PagePlugin for CyclingPlugin {
    fn file(&self) -> &'static str {
        "cycling.html"
    }
}
