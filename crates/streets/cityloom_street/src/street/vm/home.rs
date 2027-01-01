//! What the street page asks of the city the street is in: its designs, keeping them, their claims and their sources.
//! The city implements it (`city::binding::CityBinding`); `lib.rs`, the composition root, gives it to the view-models.

use crate::street::model::{Editor, Street};
use crate::sync::model::Id;
use cityloom_streetsmodel::SourceWay;
use cityloom_util_design_model::claims::Choice;
use cityloom_util_design_model::scenario_terms::{Kept, Say, ScenarioFailure, ScenarioStore};
use cityloom_util_place_model::ends::EndView;

/// The place of a city a street page edits.
pub trait StreetHome: ScenarioStore {
    /// The street's uid, which its pages' addresses name. None where the place is no street.
    fn edge(&self) -> Option<u32>;
    /// The street editor on the street with scenario `scenario`'s design (`None`: the baseline), as kept now.
    fn street_editor(&self, scenario: Option<u32>) -> Option<Editor>;
    /// The street editor on the street as it was imported: the Before its claims are made against.
    fn street_editor_today(&self) -> Option<Editor>;
    /// Keeps the street as the baseline. Says whether it was kept.
    fn keep_street(&self, street: Street) -> bool;
    /// Keeps the street as scenario `scenario`'s design (`None`: the baseline), which the page opened, or last kept, as
    /// `base`: a change made elsewhere since is not lost (`Kept`). `say` words the name of a scenario it is kept as. Why
    /// it was not kept.
    fn keep_street_over(&self, base: &Street, street: Street, scenario: Option<u32>, say: Say) -> Result<Kept, ScenarioFailure>;
    /// The claims chosen for the baseline or a scenario, as kept now; none where none were chosen.
    fn claims(&self, scenario: Option<u32>) -> Option<Choice>;
    /// Keeps the claims chosen for the baseline or a scenario. Says whether they were kept.
    fn keep_claims(&self, scenario: Option<u32>, claims: Option<Choice>) -> bool;
    /// The OSM ways of the kept network, with their tags.
    fn source_ways(&self) -> Vec<SourceWay>;
    /// The sync's name for the street; none where it has no key of its own.
    fn record(&self) -> Option<Id>;
}

/// Where a street of a city runs: its two ends, and the streets that carry on from them.
pub struct StreetEnds {
    pub ends: Vec<EndView>,
    pub neighbours: [Option<u32>; 2],
}
