//! What a page shows while the roads of its area are got (`prepare_city`), before the page itself is drawn. A map
//! page keeps it up until its map has drawn the streets (`hold_loading`, `end_loading`).

use std::rc::Rc;

use design_system_cityloom::Loader;
use leptos::prelude::*;

use cityloom_util_text_model::i18n::{Args, I18n};

/// The element of a page's markup the loader is drawn in; a page without one waits without saying so (the About page,
/// which can be read meanwhile).
#[cfg(target_arch = "wasm32")]
pub const SLOT: &str = "city-loading";

/// The design system's loader, with what is being waited for in words.
#[component]
pub fn CityLoading(i18n: Rc<I18n>) -> impl IntoView {
    view! { <Loader label=i18n.tr_now("place-roads-loading", &Args::new())/> }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_util_text_model::i18n::Locale;
    use cityloom_util_view::testing::html;

    #[test]
    fn the_wait_for_the_streets_is_a_status_in_words_in_both_languages() {
        for (locale, words) in [(Locale::En, "Loading the streets…"), (Locale::FrCa, "Chargement des rues…")] {
            let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
            let out = html(move || view! { <CityLoading i18n=i18n/> }.into_any());
            assert!(out.contains(r#"role="status""#) && out.contains(r#"class="loader""#) && out.contains(words), "{out}");
        }
    }

    #[test]
    fn every_page_that_shows_nothing_before_its_streets_has_the_loader_s_place() {
        for (name, page) in [
            ("map", include_str!("../../../../../web/map.html")),
            ("transit", include_str!("../../../../../web/transit.html")),
            ("cycling", include_str!("../../../../../web/cycling.html")),
            ("street", include_str!("../../../../../web/street.html")),
            ("intersection", include_str!("../../../../../web/intersection.html")),
            ("compare", include_str!("../../../../../web/compare.html")),
            ("present", include_str!("../../../../../web/present.html")),
        ] {
            assert_eq!(page.matches(r#"<div id="city-loading" class="city-loading"></div>"#).count(), 1, "{name}.html");
        }
    }
}
