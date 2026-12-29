//! What the design review report is made from, as the map worked it out: the map lends it, and words no report.

use std::rc::Rc;

use crate::city::model::{City, CityView};
use crate::map::model::network::NetworkReport;
use crate::restriction::model::{Conflict, Restriction, Rule};
use crate::shared::said::Said;
use crate::shared::units::Units;

/// A street inside an area, and what it has that the area's rule does not allow.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaStreet {
    /// The area's id.
    pub area: String,
    pub uid: u32,
    pub href: String,
    /// The street and where it runs, as the notes name it.
    pub name: Said,
    pub rule: Rule,
    pub conflicts: Vec<Conflict>,
    /// A speed limit the street has no speed to check by.
    pub speed_unknown: bool,
}

/// The city as the map holds it, with what it has worked out about it.
pub struct ReportInput<'a> {
    pub city: &'a City,
    pub view: Rc<CityView>,
    pub network: Rc<NetworkReport>,
    /// Each declared area with the streets inside it.
    pub areas: Vec<(Restriction, Vec<AreaStreet>)>,
    pub region: usize,
    pub units: Units,
}
