//! The end of a street, as the city says it and the street page draws it.

use serde::Serialize;

use cityloom_util_text_model::said::Said;

/// One end of a street: a junction, or where it leaves the map.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EndView {
    pub uid: u32,
    /// The end as the street itself says it, without the street's own name.
    pub name: Said,
    /// The end named in full, as the place calls itself: what a reader matches against the place's own title.
    pub title: Said,
    pub junction: bool,
    /// The point of the compass one heading to this end travels ("south-east"), for where both ends read the same;
    /// none on a loop, whose ends are one place.
    pub heading: Option<Said>,
}
