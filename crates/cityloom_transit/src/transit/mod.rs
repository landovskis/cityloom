//! The transit page: a plugin of the transit category. It declares its map page, and holds that page's words.

use cityloom_plugin::{Category, MapTools, Page, Plugin, Words};

/// What the transit page says, in both languages.
pub const RESOURCES: Words = Words { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

/// The transit plugin, as the composition root lists it.
pub const PLUGIN: Plugin = Plugin {
    id: "transit",
    category: Category::Transit,
    words: RESOURCES,
    page: Page { file: "transit.html", map: Some(MapTools { goals: &["buses"], checks: &["transit"], title: "transit-page-title" }) },
};
