//! What the street page asks of the areas its street lies in: how a design stands against each. A higher slice
//! implements it (`restriction::on_street::HeldAreas`); `lib.rs`, the composition root, gives it to the view-models.

use crate::street::model::Street;
use cityloom_util_text_model::said::Said;

/// How a street stands against one area it is inside: a row of the Checks tab.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaCheck {
    pub label: Said,
    /// What it says, sentence by sentence.
    pub detail: Vec<Said>,
    pub ok: bool,
}

/// The areas a street lies in.
pub trait StreetAreas {
    /// How `street` (the one on the page, or a design of it) stands against each, in the order they are listed.
    fn checks(&self, street: &Street) -> Vec<AreaCheck>;
}

#[cfg(any(test, feature = "testing"))]
/// A street in no area.
pub struct NoAreas;

#[cfg(any(test, feature = "testing"))]
impl StreetAreas for NoAreas {
    fn checks(&self, _street: &Street) -> Vec<AreaCheck> {
        Vec::new()
    }
}
