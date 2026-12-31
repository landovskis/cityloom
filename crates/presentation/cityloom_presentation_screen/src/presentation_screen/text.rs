//! The offline line's words.

use crate::presentation_screen::offline::Readiness;
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::time::when_text;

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
