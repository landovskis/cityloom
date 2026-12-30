//! The Québec design standard, after the MTQ's Tome I (CLM-112): the figures it sets apart from the built-in ones, each
//! with the record of the document it was checked against, and its name. `cityloom_editor` hands `STANDARD` to the
//! standards slice (`standards::shipped::register`).
//!
//! Only values and section numbers are kept, never a document's words.

use cityloom_plugin::{Plugin, PluginKind, Words};

use crate::standards::model::WidthRange;
use crate::standards::shipped::{Shipped, ShippedWidth};
use cityloom_util_design_model::sources::checked_on;

/// The id of the profile, as projects, share links and archives keep it.
pub const ID: &str = "qc-mtq";

pub const STANDARD: Shipped = Shipped {
    id: ID,
    name: "standards-profile-qc-mtq",
    provinces: &["QC"],
    targets: &[],
    figures: &[],
    // The widest of each stays the catalogue's. Its two clearances (a crossing's 5 m, the 0.5 m door buffer) are the
    // built-in figures, verified in `cityloom_util_design_model::sources::FIGURES`, so it does not set them apart.
    widths: &[
        // A travel lane of an urban street with parking or bike lanes: 3.0 m (§ 5.4.3).
        ShippedWidth { kind: "travel", range: WidthRange { min_mm: 3000, max_mm: 4000 }, narrowest: checked_on("mtq-t1-c5", "5.4.3", 3000) },
        // A parking lane: 2.5 m (§ 5.4.3).
        ShippedWidth { kind: "parking", range: WidthRange { min_mm: 2500, max_mm: 3000 }, narrowest: checked_on("mtq-t1-c5", "5.4.3", 2500) },
        // A bike lane: 1.5 m (§ 15.4.2.2).
        ShippedWidth { kind: "bike", range: WidthRange { min_mm: 1500, max_mm: 3000 }, narrowest: checked_on("mtq-t1-c15", "15.4.2.2", 1500) },
    ],
};

/// The standard's name, in both languages.
pub const RESOURCES: Words = Words { en: include_str!("i18n/en.ftl"), fr: include_str!("i18n/fr.ftl") };

pub struct QcMtqPlugin;

/// The one `QcMtqPlugin`.
pub const PLUGIN: QcMtqPlugin = QcMtqPlugin;

impl Plugin for QcMtqPlugin {
    fn id(&self) -> &'static str {
        "standard_qc_mtq"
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
    use cityloom_util_design_model::sources::{SOURCES, Value};
    use cityloom_util_text_model::catalogue::{KINDS, kind_index};

    #[test]
    fn quebec_sets_the_narrowest_travel_parking_and_bike_lanes_of_tome_i_and_nothing_else() {
        let s = STANDARD.standards();
        assert_eq!(s.validate(), Ok(()));
        let narrowest = |id: &str| s.kind_widths.get(id).map(|r| r.min_mm);
        assert_eq!((narrowest("travel"), narrowest("parking"), narrowest("bike")), (Some(3000), Some(2500), Some(1500)));
        assert_eq!(s.curb_crossing_clearance_mm, 5000);
        assert_eq!(s.curb_door_buffer_mm, 500);
        let mut rest = s.clone();
        rest.kind_widths.clear();
        assert_eq!(rest, Standards::default(), "every other figure is the built-in one");
        for w in STANDARD.widths {
            assert_eq!(w.range.max_mm, KINDS[kind_index(w.kind).unwrap()].max_mm, "{}: the widest stays the catalogue's", w.kind);
        }
    }

    #[test]
    fn every_width_set_has_the_value_recorded_for_it_in_a_document_that_exists() {
        for w in STANDARD.widths {
            assert_eq!(w.narrowest.value, Value::Length(w.range.min_mm), "{}", w.kind);
            assert!(SOURCES.iter().any(|s| s.id == w.narrowest.source), "{}", w.narrowest.source);
        }
    }

    #[test]
    fn its_id_never_looks_like_one_the_browser_issues() {
        assert!(!(ID.starts_with('s') && ID[1..].parse::<u32>().is_ok()));
    }
}
