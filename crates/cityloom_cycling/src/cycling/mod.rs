//! The cycling page: a plugin of the cycling category. It declares its map page, and holds that page's words.

use cityloom_plugin::{Category, MapTools, Page, Plugin, Words};

/// What the cycling page says, in both languages.
pub const RESOURCES: Words = Words { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// The cycling plugin, as the composition root lists it.
pub const PLUGIN: Plugin = Plugin {
    id: "cycling",
    category: Category::Cycling,
    words: RESOURCES,
    page: Page { file: "cycling.html", map: Some(MapTools { goals: &[], checks: &["cycling"], title: "cycling-page-title" }) },
};
