//! The standards profiles that come with CityLoom: data in the code, listed beside the browser's own profiles. One is
//! chosen as an own profile is, but it is never changed or removed in the browser: a new version of CityLoom changes its
//! figures for everyone, and a person who wants other figures copies it into a profile of their own (CLM-112).
//!
//! Every figure a shipped profile sets apart from the built-in standards carries the record of the document it was
//! checked against; a test holds the record's value equal to the profile's. Only values and section numbers are kept,
//! never a document's words.

use crate::shared::sources::{Verification, checked_on};
use crate::standards::model::{Standards, WidthRange};

/// The id of the Québec profile, after the MTQ's Tome I.
pub const QUEBEC_MTQ: &str = "qc-mtq";

/// The widths a shipped profile sets for a kind of piece, with the record of the narrowest's check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShippedWidth {
    /// The catalogue id of the kind.
    pub kind: &'static str,
    pub range: WidthRange,
    /// Where the narrowest width was checked.
    pub narrowest: Verification,
}

/// A profile that comes with CityLoom.
#[derive(Debug, PartialEq, Eq)]
pub struct Shipped {
    /// Its id, which no profile of the browser's can take (theirs are `s<n>`).
    pub id: &'static str,
    /// The message that names it.
    pub name: &'static str,
    pub widths: &'static [ShippedWidth],
}

impl Shipped {
    /// Its figures: the built-in ones, with its widths.
    pub fn standards(&self) -> Standards {
        let mut s = Standards::default();
        for w in self.widths {
            s.kind_widths.insert(w.kind.to_string(), w.range);
        }
        s
    }
}

/// Every profile that comes with CityLoom, in the order they are listed.
pub const SHIPPED: &[Shipped] = &[Shipped {
    id: QUEBEC_MTQ,
    name: "standards-profile-qc-mtq",
    // The widest of each stays the catalogue's. Its two clearances (a crossing's 5 m, the 0.5 m door buffer) are the
    // built-in figures, verified in `shared::sources::FIGURES`, so it does not set them apart.
    widths: &[
        // A travel lane of an urban street with parking or bike lanes: 3.0 m (§ 5.4.3).
        ShippedWidth { kind: "travel", range: WidthRange { min_mm: 3000, max_mm: 4000 }, narrowest: checked_on("mtq-t1-c5", "5.4.3", 3000) },
        // A parking lane: 2.5 m (§ 5.4.3).
        ShippedWidth { kind: "parking", range: WidthRange { min_mm: 2500, max_mm: 3000 }, narrowest: checked_on("mtq-t1-c5", "5.4.3", 2500) },
        // A bike lane: 1.5 m (§ 15.4.2.2).
        ShippedWidth { kind: "bike", range: WidthRange { min_mm: 1500, max_mm: 3000 }, narrowest: checked_on("mtq-t1-c15", "15.4.2.2", 1500) },
    ],
}];

/// The shipped profile a new project in `province` (a postal abbreviation, `shared::area::Metro::province`) starts on,
/// if CityLoom comes with one for it: Québec (MTQ) for `QC`.
pub fn for_province(province: &str) -> Option<&'static Shipped> {
    match province {
        "QC" => shipped(QUEBEC_MTQ),
        _ => None,
    }
}

/// The shipped profile `id`, if it is one.
pub fn shipped(id: &str) -> Option<&'static Shipped> {
    SHIPPED.iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::catalogue::{KINDS, kind_index};
    use crate::shared::sources::{SOURCES, Value};

    #[test]
    fn quebec_sets_the_narrowest_travel_parking_and_bike_lanes_of_tome_i_and_nothing_else() {
        let q = shipped(QUEBEC_MTQ).unwrap();
        let s = q.standards();
        assert_eq!(s.validate(), Ok(()));
        let narrowest = |id: &str| s.kind_widths.get(id).map(|r| r.min_mm);
        assert_eq!((narrowest("travel"), narrowest("parking"), narrowest("bike")), (Some(3000), Some(2500), Some(1500)));
        assert_eq!(s.curb_crossing_clearance_mm, 5000);
        assert_eq!(s.curb_door_buffer_mm, 500);
        let mut rest = s.clone();
        rest.kind_widths.clear();
        assert_eq!(rest, Standards::default(), "every other figure is the built-in one");
        for w in q.widths {
            assert_eq!(w.range.max_mm, KINDS[kind_index(w.kind).unwrap()].max_mm, "{}: the widest stays the catalogue's", w.kind);
        }
    }

    #[test]
    fn every_width_set_has_the_value_recorded_for_it_in_a_document_that_exists() {
        for p in SHIPPED {
            for w in p.widths {
                assert_eq!(w.narrowest.value, Value::Length(w.range.min_mm), "{}: {}", p.id, w.kind);
                assert!(SOURCES.iter().any(|s| s.id == w.narrowest.source), "{}: {}", p.id, w.narrowest.source);
            }
        }
    }

    #[test]
    fn a_shipped_id_never_looks_like_one_the_browser_issues() {
        for p in SHIPPED {
            assert!(!(p.id.starts_with('s') && p.id[1..].parse::<u32>().is_ok()), "{}", p.id);
        }
        assert_eq!(shipped("s1"), None);
    }
}
