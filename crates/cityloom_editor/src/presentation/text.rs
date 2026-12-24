//! The panel's words that are more than one message: how a language is named in the document and in the list, and
//! the names given to a place the city cannot name.

use crate::presentation::offline::Readiness;
use crate::shared::i18n::{Args, I18n, Locale};
use crate::shared::said::Said;
use crate::timeline::text::when_text;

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

/// Whether the presentation can run offline, in words (tracked). The time is written as the timeline writes one, from
/// the sync stamp (`2026-11-12T15:04:00.000Z`, UTC) `Ready` holds.
pub fn readiness_text(i18n: &I18n, readiness: &Readiness) -> String {
    match readiness {
        Readiness::Ready { at } => i18n.tr("presentation-offline-ready", &Args::new().str("when", when_text(i18n, at))),
        Readiness::Checking => i18n.tr("presentation-offline-checking", &Args::new()),
        Readiness::Unavailable => i18n.tr("presentation-offline-unavailable", &Args::new()),
        Readiness::NotReady => i18n.tr("presentation-offline-not-ready", &Args::new()),
        Readiness::OutOfDate => i18n.tr("presentation-offline-out-of-date", &Args::new()),
    }
}
