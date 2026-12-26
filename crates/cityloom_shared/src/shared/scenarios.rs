//! What the street and junction pages show of a place's scenarios (named alternative designs kept beside its
//! baseline, `city::scenario`) and what the person does with them. The page opens on the baseline; which design is
//! shown lasts as long as the page (it is not kept). Each view-model keeps a `ScenarioState` and is a
//! `ScenarioHost`, which `scenarios_view` draws. No wording here: a refusal is a `Said` the view words.

use std::rc::Rc;

use leptos::prelude::*;

use crate::shared::i18n::I18n;
use crate::shared::said::{Arg, Said};

/// One scenario of the place, as the picker lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioItem {
    pub id: u32,
    pub name: String,
}

/// The scenarios of the place a page edits, which of them is shown, and what the last action was refused for.
#[derive(Clone)]
pub struct ScenarioState {
    /// The scenario shown and edited; None: the baseline.
    active: ArcRwSignal<Option<u32>>,
    items: ArcRwSignal<Vec<ScenarioItem>>,
    /// Why the last action on a name was refused, until the next action.
    refusal: ArcRwSignal<Option<Said>>,
    /// A delete of the scenario shown waits for the person to confirm it.
    asking_delete: ArcRwSignal<bool>,
}

impl Default for ScenarioState {
    fn default() -> Self {
        ScenarioState {
            active: ArcRwSignal::new(None),
            items: ArcRwSignal::new(Vec::new()),
            refusal: ArcRwSignal::new(None),
            asking_delete: ArcRwSignal::new(false),
        }
    }
}

impl ScenarioState {
    /// The scenario shown, for a view (watched).
    pub fn active(&self) -> Option<u32> {
        self.active.get()
    }

    /// The same, for a command.
    pub fn active_now(&self) -> Option<u32> {
        self.active.get_untracked()
    }

    pub fn items(&self) -> Vec<ScenarioItem> {
        self.items.get()
    }

    /// The name of scenario `id`, for a command.
    pub fn name_now(&self, id: u32) -> Option<String> {
        self.items.with_untracked(|items| items.iter().find(|i| i.id == id).map(|i| i.name.clone()))
    }

    pub fn refusal(&self) -> Option<Said> {
        self.refusal.get()
    }

    pub fn asking_delete(&self) -> bool {
        self.asking_delete.get()
    }

    pub fn asking_delete_now(&self) -> bool {
        self.asking_delete.get_untracked()
    }

    /// Shows scenario `id` (None: the baseline). What an earlier action asked or was refused for is over.
    pub fn show(&self, id: Option<u32>) {
        self.active.set(id);
        self.settle();
    }

    /// The place's scenarios as kept now, by id and name.
    pub fn list(&self, items: Vec<(u32, String)>) {
        let items: Vec<ScenarioItem> = items.into_iter().map(|(id, name)| ScenarioItem { id, name }).collect();
        if self.items.with_untracked(|now| *now != items) {
            self.items.set(items);
        }
    }

    pub fn refuse(&self, why: Said) {
        self.asking_delete.set(false);
        self.refusal.set(Some(why));
    }

    pub fn ask_delete(&self) {
        self.refusal.set(None);
        self.asking_delete.set(true);
    }

    /// An action was done: nothing is refused or waits any more.
    pub fn settle(&self) {
        if self.refusal.with_untracked(Option::is_some) {
            self.refusal.set(None);
        }
        if self.asking_delete.get_untracked() {
            self.asking_delete.set(false);
        }
    }
}

/// A page whose place has scenarios the person manages: the street's or the junction's view-model.
pub trait ScenarioHost {
    fn i18n(&self) -> Rc<I18n>;
    fn scenario_state(&self) -> &ScenarioState;
    /// Whether the place can keep scenarios (it is a place of the city with a key of its own).
    fn scenarios_offered(&self) -> bool;
    /// Whether the page shows its project read-only (#222): the designs can be looked at, and every action on them
    /// is refused as any edit is.
    fn read_only(&self) -> bool {
        false
    }
    /// The address of the comparison page for this place, naming the design shown as B (nothing on the baseline); it
    /// keeps the project and read-only, and follows the design shown. None where the place keeps no scenarios.
    fn compare_href(&self) -> Option<String> {
        None
    }
    /// Shows scenario `id`, or the baseline, what is shown now being kept first. Whether it is shown.
    fn switch_scenario(&self, id: Option<u32>) -> bool;
    /// A new scenario named `name`, made from the baseline and shown. Whether it was made.
    fn create_scenario(&self, name: &str) -> bool;
    /// A copy of the scenario shown, named `name`, and shown. Whether it was made.
    fn duplicate_scenario(&self, name: &str) -> bool;
    /// Names the scenario shown `name`. Whether it was renamed.
    fn rename_scenario(&self, name: &str) -> bool;
    /// Deletes the scenario shown, once the person has confirmed it (the first press asks), and shows the
    /// baseline. Whether it was deleted.
    fn delete_scenario(&self) -> bool;
}

/// The most scenarios one place keeps: a record stays well inside the server's `MAX_RECORD_BYTES`.
pub const MAX_SCENARIOS: usize = 8;
/// The longest name, in characters.
pub const MAX_NAME_CHARS: usize = 60;

/// Why a scenario action was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The name is empty once trimmed.
    NameEmpty,
    /// The name is longer than `MAX_NAME_CHARS`.
    NameTooLong,
    /// Another scenario of the place has this name (compared ignoring case).
    NameTaken,
    /// The place already keeps `MAX_SCENARIOS`.
    Full,
    /// No scenario has this id.
    Missing,
}

impl Refusal {
    /// What the refusal says, for a scenario that was to be called `name` (as typed).
    pub fn said(self, name: &str) -> Said {
        let max = |key, max: usize| Said::new(key).with("max", Arg::Num(max as i64));
        match self {
            Refusal::NameEmpty => Said::new("scenario-name-empty"),
            Refusal::NameTooLong => max("scenario-name-too-long", MAX_NAME_CHARS),
            Refusal::NameTaken => Said::new("scenario-name-taken").with("name", Arg::Text(name.trim().to_string())),
            Refusal::Full => max("scenario-full", MAX_SCENARIOS),
            Refusal::Missing => Said::new("scenario-missing"),
        }
    }
}

/// What a scenario action did, or what it asks, to be said to the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// A scenario made from the baseline, now shown.
    Created(String),
    /// Scenario `from` copied as `name`, now shown.
    Duplicated {
        from: String,
        name: String,
    },
    Renamed {
        from: String,
        name: String,
    },
    /// A scenario deleted; the baseline is shown.
    Deleted(String),
    /// Deleting this scenario waits for the person to confirm it.
    AskDelete(String),
    /// The design now shown: a scenario by name, or the baseline.
    Showing(Option<String>),
    /// The scenario shown was deleted elsewhere; the baseline is shown. `edit_lost`: a change made to it since could
    /// not be kept.
    Gone {
        edit_lost: bool,
    },
}

impl News {
    pub fn said(&self) -> Said {
        let text = |s: &String| Arg::Text(s.clone());
        match self {
            News::Created(name) => Said::new("scenario-created").with("name", text(name)),
            News::Duplicated { from, name } => Said::new("scenario-duplicated").with("from", text(from)).with("name", text(name)),
            News::Renamed { from, name } => Said::new("scenario-renamed").with("from", text(from)).with("name", text(name)),
            News::Deleted(name) => Said::new("scenario-deleted").with("name", text(name)),
            News::AskDelete(name) => Said::new("scenario-delete-ask").with("name", text(name)),
            News::Showing(None) => Said::new("scenario-switched-baseline"),
            News::Showing(Some(name)) => Said::new("scenario-switched").with("name", text(name)),
            News::Gone { edit_lost: false } => Said::new("scenario-gone"),
            News::Gone { edit_lost: true } => Said::new("scenario-gone-edit"),
        }
    }
}

/// One action of the management of a place's scenarios.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// A new scenario, named so, starting as the baseline.
    Create(String),
    /// A copy of scenario `id`, named so.
    Duplicate(u32, String),
    Rename(u32, String),
    Delete(u32),
}

/// Why a scenario action of a place was not done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScenarioFailure {
    /// The action itself was refused, for this reason.
    Refused(Refusal),
    /// The place has no key of its own, or what was made could not be written.
    NotKept,
}

/// Where the scenarios of the place a page edits are kept (`city::binding::CityBinding`).
pub trait ScenarioStore {
    /// The scenarios of the place, by id and name, in the order they were made.
    fn scenarios(&self) -> Vec<(u32, String)>;
    /// Does a scenario action on the place and keeps it. The id of the scenario it made, if it made one.
    fn act(&self, action: Action) -> Result<Option<u32>, ScenarioFailure>;
}

/// A page that edits a place's scenarios (the street's and the junction's view-models): what the scenario actions
/// (`scenario_actions`) need of it.
pub trait ScenarioPage: ScenarioHost {
    /// The scenarios kept for the place the page edits; none for a sandbox, which keeps none.
    fn store(&self) -> Option<&dyn ScenarioStore>;
    /// Writes what waits to be kept, now (to the design shown). Where the scenario shown has been deleted elsewhere,
    /// that write finds it gone and the page then shows the baseline and says why (`gone`): what is shown may change.
    fn flush(&self);
    /// Shows design `id` (None: the baseline) as the city keeps it, starting a history of its own: what could be
    /// undone in the design shown before is not carried over. With `keep_choices`, what is chosen stays chosen where
    /// the design has it too (a fallback to the baseline the person did not ask for); otherwise the design starts as
    /// a page opens. Whether it could be shown.
    fn show_design(&self, id: Option<u32>, keep_choices: bool) -> bool;
    /// Tells the person (the live region).
    fn tell(&self, said: &Said);
}

/// The scenario actions of a page, whichever kind of place it edits. Each keeps what the page shows before it reads
/// it or acts (`kept_first`), so no edit is lost, and tells the person what it did or why it did nothing.
pub mod scenario_actions {
    use super::{Action, News, Refusal, ScenarioFailure, ScenarioPage};
    use crate::shared::said::Said;

    /// The scenario shown is gone (deleted elsewhere, found by a write or a sync): the baseline is shown, with a
    /// history of its own, and the person is told, `edit_lost` where a change made to it could not be kept.
    pub fn gone(page: &impl ScenarioPage, edit_lost: bool) {
        refresh(page);
        // the person did not ask for this: what they had chosen stays chosen, so the details panel and its focus stay
        page.show_design(None, true);
        page.scenario_state().show(None);
        page.tell(&News::Gone { edit_lost }.said());
    }

    /// What a write of the design shown came to, for the page's keeper: false only where the storage failed (which
    /// the keeper says once). A scenario gone since it was shown is no storage failure: the page shows the baseline and
    /// says why (`gone`), and the keeper's one warning is kept for a real failure. `changed`: the design written
    /// differs from the one last opened or kept, so a change to it is lost (a write also follows a mere choice of a
    /// piece, which loses nothing).
    pub fn kept(page: &impl ScenarioPage, outcome: Result<(), ScenarioFailure>, changed: bool) -> bool {
        match outcome {
            Ok(()) => true,
            Err(ScenarioFailure::NotKept) => false,
            Err(ScenarioFailure::Refused(_)) => {
                gone(page, changed);
                true
            }
        }
    }

    /// Lists the place's scenarios as kept now.
    pub fn refresh(page: &impl ScenarioPage) {
        if let Some(store) = page.store() {
            page.scenario_state().list(store.scenarios());
        }
    }

    /// Writes what waits to be kept before an action reads what is shown. False where the action is to stop: the page
    /// edits no place, or the write found the scenario shown gone, so the page already shows the baseline and has
    /// said why (anything said after it would only replace that in the live region).
    fn kept_first(page: &impl ScenarioPage) -> bool {
        if page.store().is_none() {
            return false;
        }
        let shown = page.scenario_state().active_now();
        page.flush();
        !(shown.is_some() && page.scenario_state().active_now().is_none())
    }

    /// Shows scenario `id`, or the baseline.
    pub fn switch(page: &impl ScenarioPage, id: Option<u32>) -> bool {
        if !kept_first(page) {
            return false;
        }
        let state = page.scenario_state();
        if !page.show_design(id, false) {
            // gone since it was listed (deleted in another tab, say)
            refresh(page);
            let why = Refusal::Missing.said("");
            state.refuse(why.clone());
            page.tell(&why);
            return false;
        }
        state.show(id);
        page.tell(&News::Showing(id.and_then(|id| state.name_now(id))).said());
        true
    }

    /// Does `action` on the place, `name` the name it was given (as typed): what it made, or None where it was
    /// refused or not kept (and the person told why). What was waiting is kept first (`kept_first`).
    fn act(page: &impl ScenarioPage, action: Action, name: &str) -> Option<Option<u32>> {
        let store = page.store()?;
        let state = page.scenario_state();
        match store.act(action) {
            Ok(made) => {
                refresh(page);
                Some(made)
            }
            Err(ScenarioFailure::Refused(why)) => {
                let why = why.said(name);
                state.refuse(why.clone());
                page.tell(&why);
                None
            }
            Err(ScenarioFailure::NotKept) => {
                state.settle();
                page.tell(&Said::new("not-kept"));
                None
            }
        }
    }

    /// Shows scenario `made`, just made, and says `news` of it.
    fn show_made(page: &impl ScenarioPage, made: u32, news: impl FnOnce(String) -> News) -> bool {
        if !page.show_design(Some(made), false) {
            return false;
        }
        let state = page.scenario_state();
        state.show(Some(made));
        page.tell(&news(state.name_now(made).unwrap_or_default()).said());
        true
    }

    /// Says so, and is true, where the page shows its project read-only: an action on its scenarios is an edit,
    /// refused as every edit is there (switching to look at another design is not one).
    fn refused_read_only(page: &impl ScenarioPage) -> bool {
        let read_only = page.read_only();
        if read_only {
            page.tell(&Said::new("read-only-refused"));
        }
        read_only
    }

    pub fn create(page: &impl ScenarioPage, name: &str) -> bool {
        if refused_read_only(page) || !kept_first(page) {
            return false;
        }
        let Some(Some(made)) = act(page, Action::Create(name.to_string()), name) else { return false };
        show_made(page, made, News::Created)
    }

    /// Duplicates the scenario shown; nothing on the baseline (a new scenario is made from it).
    pub fn duplicate(page: &impl ScenarioPage, name: &str) -> bool {
        if refused_read_only(page) || !kept_first(page) {
            return false;
        }
        let state = page.scenario_state();
        let Some(from) = state.active_now() else { return false };
        let from_name = state.name_now(from).unwrap_or_default();
        let Some(Some(made)) = act(page, Action::Duplicate(from, name.to_string()), name) else { return false };
        show_made(page, made, |name| News::Duplicated { from: from_name, name })
    }

    /// Renames the scenario shown; the baseline has no name of its own.
    pub fn rename(page: &impl ScenarioPage, name: &str) -> bool {
        if refused_read_only(page) || !kept_first(page) {
            return false;
        }
        let state = page.scenario_state();
        let Some(id) = state.active_now() else { return false };
        let from = state.name_now(id).unwrap_or_default();
        if act(page, Action::Rename(id, name.to_string()), name).is_none() {
            return false;
        }
        state.settle();
        page.tell(&News::Renamed { from, name: state.name_now(id).unwrap_or_default() }.said());
        true
    }

    /// Deletes the scenario shown, the second time it is asked with nothing done in between, and shows the
    /// baseline; the baseline cannot be deleted.
    pub fn delete(page: &impl ScenarioPage) -> bool {
        if refused_read_only(page) || !kept_first(page) {
            return false;
        }
        let state = page.scenario_state();
        let Some(id) = state.active_now() else { return false };
        let name = state.name_now(id).unwrap_or_default();
        if !state.asking_delete_now() {
            state.ask_delete();
            page.tell(&News::AskDelete(name).said());
            return false;
        }
        if act(page, Action::Delete(id), "").is_none() {
            return false;
        }
        page.show_design(None, false);
        state.show(None);
        page.tell(&News::Deleted(name).said());
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::shared::i18n::Locale;

    #[derive(Default)]
    struct FakeStore {
        acted: RefCell<Vec<Action>>,
    }

    impl ScenarioStore for FakeStore {
        fn scenarios(&self) -> Vec<(u32, String)> {
            vec![(1, "Wider bike lane".to_string())]
        }

        fn act(&self, action: Action) -> Result<Option<u32>, ScenarioFailure> {
            self.acted.borrow_mut().push(action);
            Ok(None)
        }
    }

    /// A page showing its first scenario.
    struct FakePage {
        state: ScenarioState,
        store: FakeStore,
    }

    impl ScenarioHost for FakePage {
        fn i18n(&self) -> Rc<I18n> {
            crate::shared::testing::i18n_for(Locale::En)
        }
        fn scenario_state(&self) -> &ScenarioState {
            &self.state
        }
        fn scenarios_offered(&self) -> bool {
            true
        }
        fn switch_scenario(&self, id: Option<u32>) -> bool {
            scenario_actions::switch(self, id)
        }
        fn create_scenario(&self, name: &str) -> bool {
            scenario_actions::create(self, name)
        }
        fn duplicate_scenario(&self, name: &str) -> bool {
            scenario_actions::duplicate(self, name)
        }
        fn rename_scenario(&self, name: &str) -> bool {
            scenario_actions::rename(self, name)
        }
        fn delete_scenario(&self) -> bool {
            scenario_actions::delete(self)
        }
    }

    impl ScenarioPage for FakePage {
        fn store(&self) -> Option<&dyn ScenarioStore> {
            Some(&self.store)
        }
        fn flush(&self) {}
        fn show_design(&self, _: Option<u32>, _: bool) -> bool {
            true
        }
        fn tell(&self, _: &Said) {}
    }

    #[test]
    fn a_delete_reaches_the_store_only_once_it_is_confirmed() {
        let page = FakePage { state: ScenarioState::default(), store: FakeStore::default() };
        page.state.list(page.store.scenarios());
        page.state.show(Some(1));
        assert!(!scenario_actions::delete(&page)); // asks first
        assert!(page.store.acted.borrow().is_empty());
        assert!(scenario_actions::delete(&page));
        assert_eq!(*page.store.acted.borrow(), [Action::Delete(1)]);
    }

    fn said(said: &Said, locale: crate::shared::i18n::Locale) -> String {
        crate::shared::said::say_now(&crate::shared::testing::i18n_for(locale), crate::shared::units::Units::Metres, said)
    }

    #[test]
    fn each_refusal_is_worded_in_both_languages() {
        use crate::shared::i18n::Locale::{En, FrCa};
        let both = |r: Refusal| (said(&r.said("  Parking kept "), En), said(&r.said("  Parking kept "), FrCa));
        assert_eq!(both(Refusal::NameEmpty), ("Give the scenario a name.".into(), "Donnez un nom au scénario.".into()));
        assert_eq!(
            both(Refusal::NameTooLong),
            ("A scenario name can be at most 60 characters long.".into(), "Un nom de scénario compte au plus 60 caractères.".into())
        );
        assert_eq!(
            both(Refusal::NameTaken),
            ("Another scenario is already called “Parking kept”.".into(), "Un autre scénario s’appelle déjà «\u{a0}Parking kept\u{a0}».".into())
        );
        assert_eq!(
            both(Refusal::Full),
            (
                "A place keeps at most 8 scenarios. Delete one to make another.".into(),
                "Un lieu garde au plus 8 scénarios. Supprimez-en un pour en créer un autre.".into()
            )
        );
        assert_eq!(both(Refusal::Missing), ("That scenario is no longer here.".into(), "Ce scénario n’existe plus.".into()));
    }

    #[test]
    fn the_news_of_each_action_is_worded_in_both_languages() {
        use crate::shared::i18n::Locale::{En, FrCa};
        let name = || "Wider bike lane".to_string();
        assert_eq!(said(&News::Created(name()).said(), En), "Scenario “Wider bike lane” made from the baseline. Now editing it.");
        assert_eq!(said(&News::Showing(None).said(), FrCa), "La référence est maintenant affichée.");
        let ask = said(&News::AskDelete(name()).said(), FrCa);
        assert_eq!(ask, "Supprimer le scénario «\u{a0}Wider bike lane\u{a0}»? Appuyez sur Confirmer la suppression pour le supprimer.");
        for news in [
            News::Duplicated { from: name(), name: "Copy".into() },
            News::Renamed { from: name(), name: "Copy".into() },
            News::Deleted(name()),
            News::Showing(Some(name())),
        ] {
            for locale in [En, FrCa] {
                assert!(said(&news.said(), locale).contains("Wider bike lane"), "{news:?} {locale:?}");
            }
        }
    }
}
