//! What the junction page asks of the city the junction is in: its designs, keeping them and their claims. The city
//! implements it (`city::binding::CityBinding`); `lib.rs`, the composition root, gives it to the view-models.

use std::collections::BTreeMap;

use crate::junction::model::{Junction, State};
use crate::sync::model::Id;
use cityloom_util_design_model::claims::Choice;
use cityloom_util_design_model::scenario_terms::{Kept, Say, ScenarioFailure, ScenarioStore};

/// The place of a city a junction page edits.
pub trait JunctionHome: ScenarioStore {
    /// The junction's uid, which its pages' addresses name. None where the place is no junction.
    fn node(&self) -> Option<u32>;
    /// The keys the city streets `edges` are kept under, by edge, by which the facts of the junction's buses name the
    /// streets they arrive by; a street with none of its own is left out. All at once: reading the city is costly.
    fn street_keys(&self, edges: &[u32]) -> BTreeMap<u32, String>;
    /// The junction editor on the junction with scenario `scenario`'s design (`None`: the baseline), as kept now.
    fn junction_editor(&self, scenario: Option<u32>) -> Option<Junction>;
    /// The junction editor on the junction as it was imported: the Before its claims are made against. None where it
    /// cannot be drawn.
    fn junction_editor_today(&self) -> Option<Junction>;
    /// Keeps the junction as the baseline. Says whether it was kept.
    fn keep_junction(&self, state: State) -> bool;
    /// Keeps the junction as scenario `scenario`'s design (`None`: the baseline), which the page opened, or last kept, as
    /// `base`: a change made elsewhere since is not lost (`Kept`). `say` words the name of a scenario it is kept as. Why
    /// it was not kept.
    fn keep_junction_over(&self, base: &State, state: State, scenario: Option<u32>, say: Say) -> Result<Kept, ScenarioFailure>;
    /// The claims chosen for the baseline or a scenario, as kept now; none where none were chosen.
    fn claims(&self, scenario: Option<u32>) -> Option<Choice>;
    /// Keeps the claims chosen for the baseline or a scenario. Says whether they were kept.
    fn keep_claims(&self, scenario: Option<u32>, claims: Option<Choice>) -> bool;
    /// The sync's name for the junction; none where it has no key of its own.
    fn record(&self) -> Option<Id>;
}
