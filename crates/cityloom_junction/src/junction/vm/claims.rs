//! The junction page's headline claims (CLM-121): `JunctionVm` as a `cityloom_util_design::claims_page::ClaimsPage`, so the claims
//! panel's host, as the street's (`street::vm::claims`). The claims are the design shown against the junction as
//! imported (`junction::model::claims`); the choice is kept beside the design through the junction's home, never in
//! the junction's history.

use std::rc::{Rc, Weak};

use crate::junction::vm::JunctionVm;
use cityloom_util_design::claims_page::{self, ClaimsPage, ClaimsState};
use cityloom_util_design_model::claims::{Choice, Claim};
use cityloom_util_design_model::place_facts::TransitCopy;
use cityloom_util_ports_model::ports::Scheduler;
use cityloom_util_text_model::i18n::I18n;
use cityloom_util_text_model::units::Units;

impl JunctionVm {
    /// Reads the choice of design `scenario` (None: the baseline) as the city keeps it: when the page opens, shows
    /// another design or the sync brings the place's record.
    pub(super) fn reload_claims(&self, scenario: Option<u32>) {
        claims_page::reload(self, self.home.as_ref().and_then(|h| h.claims(scenario)));
    }

    /// After an edit kept: says, once the edits have settled, which chosen claims it hid or brought back.
    pub(super) fn watch_claims(&self) {
        if self.today.is_some() {
            claims_page::watch(self);
        }
    }
}

impl ClaimsPage for JunctionVm {
    fn i18n(&self) -> Rc<I18n> {
        self.i18n.clone()
    }

    fn units(&self) -> Units {
        JunctionVm::units(self)
    }

    fn units_now(&self) -> Units {
        JunctionVm::units_now(self)
    }

    fn read_only(&self) -> bool {
        JunctionVm::read_only(self)
    }

    fn refuse_read_only(&self) -> bool {
        JunctionVm::refuse_read_only(self)
    }

    /// Against the junction as imported; none for a junction that is not of the city, nor for one whose own design is
    /// as imported (its streets may have changed it): the report gives such a junction no page and keeps no choice of it.
    fn offered_claims(&self) -> Vec<Claim> {
        let Some(before) = &self.today else { return Vec::new() };
        let after = self.view();
        if !self.read(|j| j.changed()) {
            return Vec::new();
        }
        let facts = ClaimsPage::facts(self);
        let junction = facts.as_ref().and_then(|f| f.junction.as_ref());
        // the facts name the streets the buses arrive by with their keys: each arm's, where there are facts to name them
        let arm_keys = junction.map_or_else(Default::default, |_| {
            self.read(|j| j.current().arms.iter().filter_map(|a| Some((a.uid, self.street_keys.get(&a.edge)?.clone()))).collect())
        });
        crate::junction::model::claims::claims(before, &after, junction, &arm_keys)
    }

    fn claims_state(&self) -> &ClaimsState {
        &self.claims
    }

    fn keep_choice(&self, choice: &Choice) -> bool {
        // the design's own record must hold what waits to be kept before its choice is written beside it
        self.flush();
        self.home.as_ref().is_some_and(|h| h.keep_claims(self.scenarios.active_now(), Some(choice.clone())))
    }

    fn announce(&self, text: &str) {
        self.ports.announcer.say(text);
    }

    fn scheduler(&self) -> Rc<dyn Scheduler> {
        self.ports.scheduler.clone()
    }

    fn me(&self) -> Weak<Self> {
        self.me.clone()
    }

    fn current_transit(&self) -> Option<TransitCopy> {
        self.transit.current()
    }

    fn transit_confirmed(&self) -> bool {
        self.transit.confirmed()
    }
}

#[cfg(test)]
mod tests {

    use crate::junction::model::Junction;

    use crate::junction::vm::JunctionVm;
    use cityloom_util_design::claims_page::ClaimsHost;
    use cityloom_util_design::claims_page::SETTLE_MS;
    use cityloom_util_design_model::claims::{ClaimKey, ClaimKind};
    use cityloom_util_ports_model::ports::test_ports_with_time;
    use cityloom_util_text_model::i18n::Locale;

    #[test]
    fn a_junction_of_no_city_offers_nothing() {
        let (ports, said, _, time) = test_ports_with_time();
        let vm = JunctionVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(Locale::En), Junction::new(0), None);
        let uids: Vec<u32> = vm.read(|j| j.current().arms.iter().map(|a| a.uid).collect());
        assert!(vm.apply(|j| j.set_corner(uids[0], 3_000)));
        assert_eq!(vm.shown(), Default::default(), "no Before, no claim");
        said.take();
        time.advance(SETTLE_MS);
        assert_eq!(said.take(), Vec::<String>::new(), "and nothing to settle");
        assert!(!vm.choose(ClaimKey::of(ClaimKind::Corners)));
    }
}
