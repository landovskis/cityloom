//! Guided design goals (#72): a person picks what they want a place to do, and the editors point at the checks and the
//! Atlas measures that bear on it. The guidance is only ever shown: choosing a goal reads the design and changes
//! nothing in it, and the choice is a preference of the page (kept like the panel tab), not part of any city.
//!
//! The catalogue is CityLoom's own placeholder reading of the Atlas, like the measures it points at (`atlas.rs`).
//! Every word is a message (`goal-*`, in `street/i18n`); this file holds ids and message keys only.

use std::rc::Rc;

use leptos::prelude::{ArcRwSignal, Get, GetUntracked, Set};

use cityloom_util_ports_model::ports::Storage;

/// Where the chosen goal is kept between pages and visits.
pub const GOAL_KEY: &str = "cityloom-goal";

use cityloom_util_design_model::goal_terms::Goal;

/// The chosen goal, kept for the page and between visits. Choosing and clearing only write this preference.
#[derive(Clone)]
pub struct GoalChoice {
    storage: Rc<dyn Storage>,
    chosen: ArcRwSignal<Option<Goal>>,
}

impl GoalChoice {
    /// The goal kept from before, if it is still one.
    pub fn new(storage: Rc<dyn Storage>) -> GoalChoice {
        let chosen = storage.recall(GOAL_KEY).and_then(|id| Goal::from_id(&id));
        GoalChoice { storage, chosen: ArcRwSignal::new(chosen) }
    }

    /// The chosen goal, watched.
    pub fn get(&self) -> Option<Goal> {
        self.chosen.get()
    }

    /// The chosen goal, not watched.
    pub fn get_untracked(&self) -> Option<Goal> {
        self.chosen.get_untracked()
    }

    /// Chooses a goal, or clears the choice with `None`.
    pub fn set(&self, goal: Option<Goal>) {
        self.chosen.set(goal);
        self.storage.remember(GOAL_KEY, goal.map_or("", Goal::id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cityloom_util_ports_model::ports::MemoryStorage;

    #[test]
    fn the_choice_is_kept_and_cleared_and_a_stale_one_is_ignored() {
        let storage = Rc::new(MemoryStorage::default());
        let c = GoalChoice::new(storage.clone());
        assert_eq!(c.get(), None);
        c.set(Some(Goal::Buses));
        assert_eq!(GoalChoice::new(storage.clone()).get(), Some(Goal::Buses));
        c.set(None);
        assert_eq!(GoalChoice::new(storage.clone()).get(), None);
        storage.remember(GOAL_KEY, "retired-goal");
        assert_eq!(GoalChoice::new(storage).get(), None);
    }
}
