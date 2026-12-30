//! The standards profiles that come with CityLoom, listed beside the browser's own profiles. One is chosen as an own
//! profile is, but it is never changed or removed in the browser: a new version of CityLoom changes its figures for
//! everyone, and a person who wants other figures copies it into a profile of their own (CLM-112).
//!
//! This slice holds none of them: each is a plugin of its own (`standard_qc_mtq`), and the composition root registers
//! them as the module loads. Every figure one sets apart from the built-in standards carries the record of the document
//! it was checked against, which its plugin's tests hold equal to the figure.

use std::cell::Cell;

use crate::standards::model::{Field, Standards, WidthRange};
use cityloom_util_design_model::sources::Verification;
use cityloom_util_text_model::catalogue::StreetClass;

/// The widths a shipped profile sets for a kind of piece, with the record of the narrowest's check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShippedWidth {
    /// The catalogue id of the kind.
    pub kind: &'static str,
    pub range: WidthRange,
    /// Where the narrowest width was checked.
    pub narrowest: Verification,
}

/// The speed a shipped profile sets as the target for a class of street, with the record of its check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShippedTarget {
    pub class: StreetClass,
    pub kmh: u16,
    pub checked: Verification,
}

/// A one-value figure a shipped profile sets apart from the built-in one, with the record of its check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShippedFigure {
    pub field: Field,
    /// In the field's unit (`Field::measure`).
    pub value: i64,
    pub checked: Verification,
}

/// A profile that comes with CityLoom.
#[derive(Debug, PartialEq, Eq)]
pub struct Shipped {
    /// Its id, which no profile of the browser's can take (theirs are `s<n>`).
    pub id: &'static str,
    /// The message that names it.
    pub name: &'static str,
    /// The provinces (postal abbreviations, `cityloom_util_place_model::area::Metro::province`) where a new project starts on it.
    pub provinces: &'static [&'static str],
    pub widths: &'static [ShippedWidth],
    pub targets: &'static [ShippedTarget],
    pub figures: &'static [ShippedFigure],
}

impl Shipped {
    /// Its figures: the built-in ones, with those it sets.
    pub fn standards(&self) -> Standards {
        let mut s = Standards::default();
        for w in self.widths {
            s.kind_widths.insert(w.kind.to_string(), w.range);
        }
        for t in self.targets {
            s.target_kmh.insert(t.class.id().to_string(), t.kmh);
        }
        for f in self.figures {
            s.set_figure(f.field, f.value);
        }
        s
    }
}

thread_local! {
    // The wasm module is single-threaded, so this is the page's one list. A thread of a test has its own.
    static REGISTERED: Cell<&'static [&'static Shipped]> = const { Cell::new(UNREGISTERED) };
}

/// What a thread that registered nothing has: none in what is shipped, a stand-in in the tests, which the plugins are
/// above.
#[cfg(not(any(test, feature = "testing")))]
const UNREGISTERED: &[&Shipped] = &[];
#[cfg(any(test, feature = "testing"))]
const UNREGISTERED: &[&Shipped] = &[&testing::QUEBEC];

/// Makes `profiles` the ones that come with CityLoom, in the order they are listed.
pub fn register(profiles: &'static [&'static Shipped]) {
    REGISTERED.set(profiles);
}

/// Every profile that comes with CityLoom, in the order they are listed.
pub fn all() -> &'static [&'static Shipped] {
    REGISTERED.get()
}

/// The shipped profile a new project in `province` starts on, if CityLoom comes with one for it.
pub fn for_province(province: &str) -> Option<&'static Shipped> {
    all().iter().copied().find(|p| p.provinces.contains(&province))
}

/// The shipped profile `id`, if it is one.
pub fn shipped(id: &str) -> Option<&'static Shipped> {
    all().iter().copied().find(|p| p.id == id)
}

/// A stand-in for the Québec plugin in the tests of this slice and of those over it, which may not depend on a plugin.
/// `cityloom_editor` holds it equal to the plugin's.
#[cfg(any(test, feature = "testing"))]
pub mod testing {
    use super::{Shipped, ShippedWidth};
    use crate::standards::model::WidthRange;
    use cityloom_util_design_model::sources::checked_on;

    pub const QUEBEC_MTQ: &str = "qc-mtq";

    pub const QUEBEC: Shipped = Shipped {
        id: QUEBEC_MTQ,
        name: "standards-profile-qc-mtq",
        provinces: &["QC"],
        targets: &[],
        figures: &[],
        widths: &[
            ShippedWidth { kind: "travel", range: WidthRange { min_mm: 3000, max_mm: 4000 }, narrowest: checked_on("mtq-t1-c5", "5.4.3", 3000) },
            ShippedWidth { kind: "parking", range: WidthRange { min_mm: 2500, max_mm: 3000 }, narrowest: checked_on("mtq-t1-c5", "5.4.3", 2500) },
            ShippedWidth { kind: "bike", range: WidthRange { min_mm: 1500, max_mm: 3000 }, narrowest: checked_on("mtq-t1-c15", "15.4.2.2", 1500) },
        ],
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_registered_is_found_by_its_id_and_its_province() {
        const OTHER: Shipped = Shipped { id: "xx", name: "xx", provinces: &["XX"], widths: &[], targets: &[], figures: &[] };
        register(&[&OTHER]);
        assert_eq!(all().iter().map(|p| p.id).collect::<Vec<_>>(), ["xx"]);
        assert_eq!((for_province("XX").map(|p| p.id), for_province("QC")), (Some("xx"), None));
        assert_eq!((shipped("xx").map(|p| p.id), shipped("qc-mtq")), (Some("xx"), None));
        register(UNREGISTERED);
    }
}
