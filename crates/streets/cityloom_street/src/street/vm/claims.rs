//! The street page's headline claims (CLM-121): `StreetVm` as a `cityloom_util_design::claims_page::ClaimsPage`, so the claims
//! panel's host. The claims are the design shown against the street as imported (`street::model::claims`); the
//! advocate's choice is kept with the design through the page's home (`StreetHome::keep_claims`), never in the
//! street's history, so choosing a claim is no edit Undo takes back.

use std::rc::{Rc, Weak};

use crate::street::vm::StreetVm;
use cityloom_util_design::claims_page::{self, ClaimsPage, ClaimsState};
use cityloom_util_design_model::claims::{Choice, Claim};
use cityloom_util_design_model::place_facts::TransitCopy;
use cityloom_util_ports_model::ports::Scheduler;
use cityloom_util_text_model::i18n::I18n;
use cityloom_util_text_model::units::Units;

impl StreetVm {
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

impl ClaimsPage for StreetVm {
    fn i18n(&self) -> Rc<I18n> {
        self.i18n.clone()
    }

    fn units(&self) -> Units {
        StreetVm::units(self)
    }

    fn units_now(&self) -> Units {
        StreetVm::units_now(self)
    }

    fn read_only(&self) -> bool {
        StreetVm::read_only(self)
    }

    fn refuse_read_only(&self) -> bool {
        StreetVm::refuse_read_only(self)
    }

    /// The design against the street as imported, both read at their first stretch and at noon; none for a street that
    /// is not of the city.
    fn offered_claims(&self) -> Vec<Claim> {
        let Some((before, before_street)) = &self.today else { return Vec::new() };
        // the design as the report reads it, not the stretch or the time of day the page now shows
        leptos::prelude::Track::track(&self.core.version());
        let (after, after_street) = self.core.read(|e| (e.default_view(), e.snapshot()));
        let facts = ClaimsPage::facts(self);
        let street = facts.as_ref().and_then(|f| f.street.as_ref());
        crate::street::model::claims::claims(before, before_street, &after, &after_street, street)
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
