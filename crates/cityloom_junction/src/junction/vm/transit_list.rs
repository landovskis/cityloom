//! The junction page's list of the buses through it (CLM-143): what the timetable says, read through a port the page
//! is handed once the facts are in. The list is of the junction's streets as the city has them: the design's removed
//! streets and turn rules change nothing in it, and a page shown read-only has it too.

use std::rc::Rc;

use leptos::prelude::*;

use crate::junction::model::transit_facts::{ListArm, TransitList, TransitPassage, list};
use crate::junction::vm::JunctionVm;

/// Where the junction page learns what the timetable says of its junction. A slice above `junction` implements it;
/// every read is tracked, so the list follows the facts.
pub trait JunctionTransitSource {
    /// Whether any feed gives a timetable for the area; none while there are no facts.
    fn timetable(&self) -> Option<bool>;
    /// The ways through the junction its routes take; none while there are no facts.
    fn passages(&self) -> Option<Vec<TransitPassage>>;
    /// Buses per hour arriving at the junction by `street` (as `Arm.edge`) on a weekday morning; none where no
    /// timetable says.
    fn arm_buses(&self, street: u32) -> Option<f64>;
}

impl JunctionVm {
    /// Hands the page the timetable's facts, which may come after it is drawn.
    pub fn set_transit(&self, source: Rc<dyn JunctionTransitSource>) {
        *self.timetable.borrow_mut() = Some(source);
        self.timetable_set.update(|n| *n += 1);
    }

    /// The source the page was handed (tests).
    #[cfg(any(test, feature = "testing"))]
    pub fn timetable_source(&self) -> Option<Rc<dyn JunctionTransitSource>> {
        self.timetable.borrow().clone()
    }

    /// The buses through the junction, or those arriving by the arm `only`; none while there are no facts. Watched.
    pub fn transit_list(&self, only: Option<u32>) -> Option<TransitList> {
        self.timetable_set.track();
        let source = self.timetable.borrow().clone()?;
        let timetable = source.timetable()?;
        let passages = source.passages()?;
        let arms: Vec<ListArm> = self.view().arms.iter().map(|a| ListArm { uid: a.uid, edge: a.edge, bearing: a.bearing, label: a.label.clone() }).collect();
        Some(list(&passages, &arms, only, timetable))
    }
}
