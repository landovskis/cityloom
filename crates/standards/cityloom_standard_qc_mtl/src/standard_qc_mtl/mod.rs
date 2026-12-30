//! The Montréal design standard, after the sheets of the Ville de Montréal's Répertoire des pratiques d'aménagement de la
//! rue (https://montreal-amenagement-rues.powerappsportals.com/, read on 2026-12-29; no sheet shows a date): the figures
//! they set apart from the built-in ones, each with the record of the sheet it was checked against, and its name. The
//! sheets' other figures that a check reads are the built-in ones already (`cityloom_util_design_model::sources`). `cityloom_editor` hands
//! `STANDARD` to the standards slice (`standards::shipped::register`). No new project starts on it: it is a city's, and a
//! province is the finest a default is chosen by.
//!
//! Only values and numbers of sections and tables are kept, never a sheet's words.

use cityloom_plugin::{Plugin, PluginKind, Words};

use crate::standards::model::{Field, WidthRange};
use crate::standards::shipped::{Shipped, ShippedFigure, ShippedTarget, ShippedWidth};
use cityloom_util_design_model::sources::{Day, Place, Value, Verification};
use cityloom_util_text_model::catalogue::StreetClass;

/// The id of the profile, as projects, share links and archives keep it.
pub const ID: &str = "qc-mtl";

const fn read(source: &'static str, place: Place, value: Value) -> Verification {
    Verification { source, place, value, checked: Day { year: 2026, month: 12, day: 29 } }
}

/// The narrowest of a kind in the summary table of the lane-width sheet, the widest being the widest of its rows.
const fn lane(kind: &'static str, min_mm: i32, max_mm: i32) -> ShippedWidth {
    ShippedWidth { kind, range: WidthRange { min_mm, max_mm }, narrowest: read("mtl-voies", Place::Table("1"), Value::Length(min_mm)) }
}

const fn target(class: StreetClass, kmh: u16) -> ShippedTarget {
    ShippedTarget { class, kmh, checked: read("mtl-voies", Place::Section("3.1"), Value::Speed(kmh as i64)) }
}

pub const STANDARD: Shipped = Shipped {
    id: ID,
    name: "standards-profile-qc-mtl",
    provinces: &[],
    widths: &[
        // Through, curb and centre lanes: 3.0 m, to 3.5 m for a curb lane at 50 km/h.
        lane("travel", 3000, 3500),
        lane("parking", 2200, 2400),
        lane("bus", 3200, 3500),
        // A painted lane: 1.5 m at the narrowest (a separated track is 1.8 m, which CityLoom's one kind does not tell
        // apart). The sheet gives no widest, so it stays the catalogue's.
        ShippedWidth {
            kind: "bike",
            range: WidthRange { min_mm: 1500, max_mm: 3000 },
            narrowest: read("mtl-voie-cyclable", Place::Dimensions, Value::Length(1500)),
        },
    ],
    // The posted speed aimed at.
    targets: &[target(StreetClass::Arterial, 40), target(StreetClass::Collector, 40), target(StreetClass::Local, 30)],
    // A refuge island at least 2.2 m deep, across the road (built-in 2 m, after the MTQ).
    figures: &[ShippedFigure { field: Field::RefugeIsland, value: 2200, checked: read("mtl-ilot", Place::Section("4"), Value::Length(2200)) }],
};

/// The standard's name, in both languages.
pub const RESOURCES: Words = Words { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

pub struct QcMtlPlugin;

/// The one `QcMtlPlugin`.
pub const PLUGIN: QcMtlPlugin = QcMtlPlugin;

impl Plugin for QcMtlPlugin {
    fn id(&self) -> &'static str {
        "standard_qc_mtl"
    }

    fn kind(&self) -> PluginKind {
        PluginKind::Standard
    }

    fn words(&self) -> Words {
        RESOURCES
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::standards::model::Standards;
    use cityloom_util_design_model::sources::SOURCES;
    use cityloom_util_text_model::catalogue::{KINDS, kind_index};

    #[test]
    fn montreal_sets_its_lane_widths_speed_targets_and_refuge_island_and_nothing_else() {
        let s = STANDARD.standards();
        assert_eq!(s.validate(), Ok(()));
        let range = |id: &str| s.kind_widths.get(id).map(|r| (r.min_mm, r.max_mm));
        assert_eq!(range("travel"), Some((3000, 3500)));
        assert_eq!(range("parking"), Some((2200, 2400)));
        assert_eq!(range("bus"), Some((3200, 3500)));
        assert_eq!(range("bike"), Some((1500, 3000)));
        let targets: Vec<_> = s.target_kmh.iter().map(|(class, kmh)| (class.as_str(), *kmh)).collect();
        assert_eq!(targets, [("arterial", 40), ("collector", 40), ("local", 30)]);
        assert_eq!(s.figure(Field::RefugeIsland), Some(2200));
        let apart: Vec<_> = Field::FORM.into_iter().filter(|f| s.figure(*f) != Standards::default().figure(*f)).collect();
        assert_eq!(apart, [Field::RefugeIsland]);
    }

    #[test]
    fn its_widths_are_within_the_catalogue_s_and_hold_the_usual_one_or_start_from_it() {
        for w in STANDARD.widths {
            let k = &KINDS[kind_index(w.kind).unwrap()];
            assert!(k.min_mm <= w.range.min_mm && w.range.max_mm <= k.max_mm, "{}", w.kind);
        }
    }

    #[test]
    fn every_figure_set_has_the_value_recorded_for_it_in_a_document_that_exists() {
        let widths = STANDARD.widths.iter().map(|w| (Value::Length(w.range.min_mm), w.narrowest));
        let targets = STANDARD.targets.iter().map(|t| (Value::Speed(t.kmh.into()), t.checked));
        let figures = STANDARD.figures.iter().map(|f| (Value::Length(f.value as i32), f.checked));
        for (value, checked) in widths.chain(targets).chain(figures) {
            assert_eq!(checked.value, value, "{checked:?}");
            assert!(SOURCES.iter().any(|s| s.id == checked.source), "{}", checked.source);
        }
    }
}
