//! The panel's words that are more than one message: how a language is named in the document and in the list, and
//! the names given to a place the city cannot name.

use cityloom_util_text_model::i18n::Locale;
use cityloom_util_text_model::said::Said;

/// The value of the language list's option for `locale`, which is also how the document names it.
pub fn language_code(locale: Locale) -> &'static str {
    match locale {
        Locale::En => "en",
        Locale::FrCa => "fr",
    }
}

/// The name shown for a step whose place the city has no longer.
pub fn gone_name() -> Said {
    Said::new("presentation-place-gone-name")
}

/// The name shown for a step where the city cannot be read, so its place cannot be looked up.
pub fn unread_name() -> Said {
    Said::new("presentation-place-unread-name")
}
