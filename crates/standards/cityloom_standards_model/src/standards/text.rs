//! What the Profiles section says in words: it only hands the model's `Said` data to the page's language.

use crate::standards::model::{Field, Measure};
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::Said;
use cityloom_util_text_model::units::Units;

/// What the model said, in words, for a view (see `cityloom_util_text_model::said`).
pub fn say(i18n: &I18n, units: Units, said: &Said) -> String {
    cityloom_util_text_model::said::say(i18n, units, said)
}

/// The same, for a command: nothing is watched.
pub fn say_now(i18n: &I18n, units: Units, said: &Said) -> String {
    cityloom_util_text_model::said::say_now(i18n, units, said)
}

/// The label of a one-value figure's field: the figure's name and the unit it is typed in.
pub fn figure_label(i18n: &I18n, units: Units, field: Field) -> String {
    let name = i18n.tr(field.key(), &Args::new());
    match field.measure() {
        Measure::Length => i18n.tr("standards-length-label", &Args::new().str("field", name).str("unit", units.word())),
        Measure::Area => i18n.tr("standards-length-label", &Args::new().str("field", name).str("unit", units.area_word())),
        Measure::Speed => i18n.tr("standards-speed-label", &Args::new().str("field", name)),
        Measure::Pace => i18n.tr("standards-pace-label", &Args::new().str("field", name).str("unit", units.word())),
        Measure::Seconds => i18n.tr("standards-seconds-label", &Args::new().str("field", name)),
        Measure::Angle => i18n.tr("standards-angle-label", &Args::new().str("field", name)),
        Measure::Count => name,
    }
}
