//! The translation engine, `cityloom_i18n`, as the editor uses it: the language to start in is read through the ports.

pub use cityloom_i18n::{Args, I18n, Locale, Resources, typography};

use cityloom_util_ports_model::ports::Ports;

/// Where the person's choice of language is kept.
pub const LANG_KEY: &str = "cityloom-lang";

/// The language to start in: the one a person chose, else the browser's (`cityloom_i18n::detect`).
pub fn detect(ports: &Ports) -> Locale {
    cityloom_i18n::detect(ports.storage.recall(LANG_KEY).as_deref(), &ports.page.languages())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_util_ports_model::ports::{Storage, test_ports_with_page};

    #[test]
    fn the_stored_language_is_read_from_the_ports_and_wins_over_the_browser_s() {
        let (ports, page, storage) = test_ports_with_page();
        *page.languages.borrow_mut() = vec!["en-US".into()];
        assert_eq!(detect(&ports), Locale::En);
        storage.remember(LANG_KEY, "fr-CA");
        assert_eq!(detect(&ports), Locale::FrCa);
    }

    #[test]
    fn without_a_stored_language_the_page_s_languages_are_used() {
        let (ports, page, _) = test_ports_with_page();
        *page.languages.borrow_mut() = vec!["fr-CA".into()];
        assert_eq!(detect(&ports), Locale::FrCa);
    }
}
