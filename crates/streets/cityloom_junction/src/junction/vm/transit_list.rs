//! The junction page's list of the buses through it (CLM-143): what the timetable says, read through a port the page
//! is handed once the facts are in. The list is of the junction's streets as the city has them: the design's removed
//! streets and turn rules change nothing in it, and a page shown read-only has it too.

use std::rc::Rc;

use leptos::prelude::*;

use crate::junction::model::transit::timetable_rate;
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

    /// The timetable's buses an hour towards the junction by arm `uid`, rounded and held to the bound, with whether it
    /// was held; none where no timetable says. Watched.
    pub fn timetable_buses(&self, uid: u32) -> Option<(u32, bool)> {
        self.timetable_set.track();
        let source = self.timetable.borrow().clone()?;
        let edge = self.view().arms.iter().find(|a| a.uid == uid)?.edge;
        timetable_rate(source.arm_buses(edge))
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::junction::model::transit::Mode;
    use crate::junction::model::{Junction, junction_biked};
    use crate::street::model::StreetExt;
    use cityloom_util_ports_model::ports::{RecordingAnnouncer, Storage, test_ports_with_time};
    use cityloom_util_text_model::i18n::Locale;
    use cityloom_util_text_model::said::{Arg, Said};

    /// The buses an hour of each street, by its number in the city.
    struct Arriving(BTreeMap<u32, f64>);

    impl JunctionTransitSource for Arriving {
        fn timetable(&self) -> Option<bool> {
            Some(true)
        }
        fn passages(&self) -> Option<Vec<TransitPassage>> {
            Some(Vec::new())
        }
        fn arm_buses(&self, street: u32) -> Option<f64> {
            self.0.get(&street).copied()
        }
    }

    /// The four-way with a bus lane on its north street, as a city's junction whose streets are numbered apart from its
    /// arms, shown read-only or not; with what it says and the north arm.
    fn rig(read_only: bool) -> (Rc<JunctionVm>, Rc<RecordingAnnouncer>, u32) {
        let mut sample = junction_biked();
        let n = sample.current().arms.iter().find(|a| a.bearing == 0).unwrap().uid;
        assert!(sample.set_bus_lane(n, true));
        let mut state = sample.current().clone();
        for a in &mut state.arms {
            a.section.get_or_insert_with(|| crate::street::model::Street::sample(0, cityloom_util_text_model::catalogue::Side::Right));
            a.edge = 100 + a.uid;
        }
        let name = Said::new("city-name").with("name", Arg::Text("Test".into()));
        let junction = Junction::from_city(name, &state, &state, 0).expect("draws");
        let (mut ports, said, _, _) = test_ports_with_time();
        if read_only {
            let storage: Rc<dyn Storage> = Rc::new(cityloom_util_ports_model::scoped::ScopedStorage::new(ports.storage.clone(), "p1").only_to_read());
            ports.storage = storage;
        }
        (JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), junction, None), said, n)
    }

    fn give(vm: &JunctionVm, arm: u32, buses: f64) {
        vm.set_transit(Rc::new(Arriving(BTreeMap::from([(100 + arm, buses)]))));
    }

    /// The buses an hour the plan shown keeps for arm `uid`.
    fn stored(vm: &JunctionVm, uid: u32) -> Option<u32> {
        vm.view_now().signal.as_ref()?.transit.streets.iter().find(|s| s.uid == uid)?.priority.map(|p| p.buses)
    }

    fn revisions(vm: &JunctionVm) -> usize {
        vm.read(|j| j.revisions().count())
    }

    #[test]
    fn priority_turned_on_stores_the_timetable_figure() {
        let (vm, _, n) = rig(false);
        give(&vm, n, 12.5);
        assert_eq!(vm.timetable_buses(n), Some((13, false)));
        assert!(vm.set_transit_priority(n, Some(Mode::EarlyGreen)));
        assert_eq!(stored(&vm, n), Some(13));
        // a change of mode keeps the stored rate
        assert!(vm.set_buses(n, 7) && vm.set_transit_priority(n, Some(Mode::Both)));
        assert_eq!(stored(&vm, n), Some(7));
        // taken off, then given again: there is no rate to keep
        assert!(vm.set_transit_priority(n, None) && vm.set_transit_priority(n, Some(Mode::Extension)));
        assert_eq!(stored(&vm, n), Some(13));
    }

    #[test]
    fn a_figure_past_the_limit_is_stored_held_to_60() {
        let (vm, _, n) = rig(false);
        give(&vm, n, 75.0);
        assert_eq!(vm.timetable_buses(n), Some((60, true)));
        assert!(vm.set_transit_priority(n, Some(Mode::Both)));
        assert_eq!(stored(&vm, n), Some(60));
    }

    #[test]
    fn a_zero_figure_is_stored_as_zero() {
        let (vm, _, n) = rig(false);
        give(&vm, n, 0.0);
        assert!(vm.set_transit_priority(n, Some(Mode::Both)));
        assert_eq!(stored(&vm, n), Some(0));
    }

    #[test]
    fn without_a_figure_it_is_12() {
        let (vm, _, n) = rig(false);
        assert_eq!(vm.timetable_buses(n), None);
        assert!(vm.set_transit_priority(n, Some(Mode::Both)));
        assert_eq!(stored(&vm, n), Some(12));
        assert!(!vm.use_timetable_buses(n), "no figure to use");

        // facts that say nothing of this street
        let (vm, _, n) = rig(false);
        vm.set_transit(Rc::new(Arriving(BTreeMap::new())));
        assert!(vm.set_transit_priority(n, Some(Mode::Both)));
        assert_eq!(stored(&vm, n), Some(12));
    }

    #[test]
    fn facts_arriving_later_do_not_change_the_stored_rate() {
        let (vm, _, n) = rig(false);
        assert!(vm.set_transit_priority(n, Some(Mode::EarlyGreen)));
        let before = revisions(&vm);
        give(&vm, n, 30.0);
        assert_eq!((stored(&vm, n), revisions(&vm)), (Some(12), before));
        assert_eq!(vm.timetable_buses(n), Some((30, false)), "the difference can be shown");
        assert!(vm.set_transit_priority(n, Some(Mode::Both)));
        assert_eq!(stored(&vm, n), Some(12));
    }

    #[test]
    fn using_the_timetable_figure_is_one_revision() {
        let (vm, said, n) = rig(false);
        assert!(vm.set_transit_priority(n, Some(Mode::EarlyGreen)));
        give(&vm, n, 30.0);
        let before = revisions(&vm);
        said.take();
        assert!(vm.use_timetable_buses(n));
        assert_eq!((stored(&vm, n), revisions(&vm)), (Some(30), before + 1));
        assert!(!said.take().is_empty(), "announced");
        assert!(vm.use_timetable_buses(n), "the rate it has: taken");
        assert_eq!(revisions(&vm), before + 1);

        let (read_only, _, n) = rig(true);
        give(&read_only, n, 30.0);
        assert!(!read_only.use_timetable_buses(n));
    }

    #[test]
    fn the_rule_holds_in_a_named_plan() {
        let (vm, _, n) = rig(false);
        give(&vm, n, 30.0);
        assert!(vm.add_plan("Night"));
        assert!(vm.set_transit_priority(n, Some(Mode::Both)));
        assert_eq!(stored(&vm, n), Some(30));
        assert!(vm.set_buses(n, 5) && vm.use_timetable_buses(n));
        assert_eq!(stored(&vm, n), Some(30));
        assert!(vm.view_plan(0));
        assert_eq!(stored(&vm, n), None, "the default is as it was");
    }
}
