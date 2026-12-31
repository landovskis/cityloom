//! Named alternative designs for one place. A place's record keeps its current design as the baseline (what every
//! record written before scenarios holds); its scenarios are the alternatives kept beside it, each a whole design of
//! the same kind (a `Street` for a street, a `State` for a junction). The actions on them and why one is refused are
//! `cityloom_util_design_model::scenario_terms`'.

use serde::{Deserialize, Serialize};

use cityloom_util_design_model::claims::Choice;
use cityloom_util_design_model::scenario_terms::{Action, MAX_NAME_CHARS, MAX_SCENARIOS, Refusal, Say, replaced_name};

/// One alternative: a name the person chose and the whole design.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scenario<T> {
    /// Unique among its place's scenarios (one more than the highest, so the last one's id is free again once it is deleted).
    pub id: u32,
    pub name: String,
    pub design: T,
    /// The claims the advocate chose for this design (`cityloom_util_design_model::claims`); none where they never chose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claims: Option<Choice>,
}

/// The scenarios of one place, in the order they were made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Scenarios<T>(Vec<Scenario<T>>);

impl<T> Default for Scenarios<T> {
    fn default() -> Self {
        Scenarios(Vec::new())
    }
}

impl<T: Clone> Scenarios<T> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Scenario<T>> {
        self.0.iter()
    }

    pub fn get(&self, id: u32) -> Option<&Scenario<T>> {
        self.0.iter().find(|s| s.id == id)
    }

    /// The name as it would be kept (trimmed), or why it cannot be, leaving out `except` (a scenario being renamed).
    fn checked(&self, name: &str, except: Option<u32>) -> Result<String, Refusal> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Refusal::NameEmpty);
        }
        if name.chars().count() > MAX_NAME_CHARS {
            return Err(Refusal::NameTooLong);
        }
        let taken = self.0.iter().any(|s| Some(s.id) != except && s.name.to_lowercase() == name.to_lowercase());
        if taken { Err(Refusal::NameTaken) } else { Ok(name.to_string()) }
    }

    fn next_id(&self) -> u32 {
        self.0.iter().map(|s| s.id).max().map_or(1, |m| m + 1)
    }

    /// Keeps `design` as a new scenario; its id.
    pub fn create(&mut self, name: &str, design: T) -> Result<u32, Refusal> {
        if self.0.len() >= MAX_SCENARIOS {
            return Err(Refusal::Full);
        }
        let name = self.checked(name, None)?;
        let id = self.next_id();
        self.0.push(Scenario { id, name, design, claims: None });
        Ok(id)
    }

    /// Keeps `design`, a version of the design called `of` (None: the baseline) that another change replaced, with its
    /// claims, as a scenario of its own; its name. Where a scenario already is that design, that one's. Never refused:
    /// `MAX_SCENARIOS` holds the scenarios a person makes, and a refusal here would lose the version.
    pub fn keep_replaced(&mut self, of: Option<&str>, design: T, claims: Option<Choice>, say: Say) -> String
    where
        T: PartialEq,
    {
        if let Some(same) = self.0.iter().find(|s| s.design == design && s.claims == claims) {
            return same.name.clone();
        }
        let taken: Vec<&str> = self.0.iter().map(|s| s.name.as_str()).collect();
        let name = replaced_name(of, &taken, say);
        let id = self.next_id();
        self.0.push(Scenario { id, name: name.clone(), design, claims });
        name
    }

    /// Takes `s`, a scenario of another version of the place: with a number of its own where another has it, and a name
    /// of its own (`replaced_name`) where another is called so.
    pub(super) fn take(&mut self, mut s: Scenario<T>, say: Say) {
        if self.get(s.id).is_some() {
            s.id = self.next_id();
        }
        if self.0.iter().any(|k| k.name.to_lowercase() == s.name.to_lowercase()) {
            let taken: Vec<&str> = self.0.iter().map(|k| k.name.as_str()).collect();
            s.name = replaced_name(Some(&s.name), &taken, say);
        }
        self.0.push(s);
    }

    /// A copy of scenario `id` under `name`; the copy's id.
    pub fn duplicate(&mut self, id: u32, name: &str) -> Result<u32, Refusal> {
        let from = self.get(id).ok_or(Refusal::Missing)?;
        let (design, claims) = (from.design.clone(), from.claims.clone());
        let copy = self.create(name, design)?;
        self.set_claims(copy, claims)?;
        Ok(copy)
    }

    /// Keeps `claims` as the claims chosen for scenario `id`.
    pub fn set_claims(&mut self, id: u32, claims: Option<Choice>) -> Result<(), Refusal> {
        self.0.iter_mut().find(|s| s.id == id).ok_or(Refusal::Missing)?.claims = claims;
        Ok(())
    }

    pub fn rename(&mut self, id: u32, name: &str) -> Result<(), Refusal> {
        let name = self.checked(name, Some(id))?;
        self.0.iter_mut().find(|s| s.id == id).ok_or(Refusal::Missing)?.name = name;
        Ok(())
    }

    /// The design of each scenario, to read what an earlier build kept.
    pub(super) fn designs_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.0.iter_mut().map(|s| &mut s.design)
    }

    /// Replaces the design of scenario `id` (an edit made within it).
    pub fn set_design(&mut self, id: u32, design: T) -> Result<(), Refusal> {
        self.0.iter_mut().find(|s| s.id == id).ok_or(Refusal::Missing)?.design = design;
        Ok(())
    }

    pub fn delete(&mut self, id: u32) -> Result<(), Refusal> {
        let at = self.0.iter().position(|s| s.id == id).ok_or(Refusal::Missing)?;
        self.0.remove(at);
        Ok(())
    }
}

impl<T: Clone> Scenarios<T> {
    /// Does `action`, a new scenario starting as `baseline`. The id of the scenario it made, if it made one.
    pub fn act(&mut self, action: Action, baseline: &T) -> Result<Option<u32>, Refusal> {
        match action {
            Action::Create(name) => self.create(&name, baseline.clone()).map(Some),
            Action::Duplicate(id, name) => self.duplicate(id, &name).map(Some),
            Action::Rename(id, name) => self.rename(id, &name).map(|()| None),
            Action::Delete(id) => self.delete(id).map(|()| None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two() -> Scenarios<i32> {
        let mut s = Scenarios::default();
        s.create("Wider bike lane", 1).unwrap();
        s.create("Parking kept", 2).unwrap();
        s
    }

    #[test]
    fn two_named_alternatives_are_kept_apart() {
        let s = two();
        assert_eq!(s.len(), 2);
        assert_eq!(s.get(1).unwrap().design, 1);
        assert_eq!(s.get(2).unwrap().name, "Parking kept");
    }

    #[test]
    fn a_name_is_trimmed_and_must_be_new_and_sensible() {
        let mut s = two();
        assert_eq!(s.create("  ", 3), Err(Refusal::NameEmpty));
        assert_eq!(s.create(&"x".repeat(MAX_NAME_CHARS + 1), 3), Err(Refusal::NameTooLong));
        assert_eq!(s.create("wider BIKE lane", 3), Err(Refusal::NameTaken));
        let id = s.create("  Third  ", 3).unwrap();
        assert_eq!(s.get(id).unwrap().name, "Third");
    }

    #[test]
    fn a_duplicate_copies_the_design_and_is_then_independent() {
        let mut s = two();
        let copy = s.duplicate(1, "Copy").unwrap();
        assert_eq!(s.get(copy).unwrap().design, 1);
        s.set_design(copy, 9).unwrap();
        assert_eq!(s.get(1).unwrap().design, 1);
        assert_eq!(s.duplicate(99, "Nope"), Err(Refusal::Missing));
    }

    #[test]
    fn a_rename_may_keep_its_own_name_but_not_take_another() {
        let mut s = two();
        assert_eq!(s.rename(1, "Wider bike lane"), Ok(()));
        assert_eq!(s.rename(1, "parking kept"), Err(Refusal::NameTaken));
        assert_eq!(s.rename(99, "Other"), Err(Refusal::Missing));
    }

    #[test]
    fn a_deleted_scenario_is_gone() {
        let mut s = two();
        s.delete(2).unwrap();
        assert_eq!(s.delete(2), Err(Refusal::Missing));
        assert_eq!(s.create("Fresh", 5).unwrap(), 2, "ids are one more than the highest kept");
    }

    #[test]
    fn a_replaced_version_is_kept_past_the_limit_and_only_once() {
        let mut s = Scenarios::default();
        for i in 0..MAX_SCENARIOS {
            s.create(&format!("S{i}"), i).unwrap();
        }
        let say = |said: &cityloom_util_text_model::said::Said| said.key.to_string();
        assert_eq!(s.keep_replaced(None, 99, None, &say), "scenario-replaced-name");
        assert_eq!(s.keep_replaced(None, 99, None, &say), "scenario-replaced-name");
        assert_eq!(s.keep_replaced(None, 3, None, &say), "S3", "a scenario already is that design");
        assert_eq!(s.len(), MAX_SCENARIOS + 1);
        assert_eq!(s.create("More", 0), Err(Refusal::Full));
    }

    #[test]
    fn a_place_keeps_a_limited_number() {
        let mut s = Scenarios::default();
        for i in 0..MAX_SCENARIOS {
            s.create(&format!("S{i}"), 0).unwrap();
        }
        assert_eq!(s.create("One more", 0), Err(Refusal::Full));
    }

    #[test]
    fn each_action_does_what_its_method_does() {
        let mut s = two();
        assert_eq!(s.act(Action::Create("New".into()), &7), Ok(Some(3)));
        assert_eq!(s.get(3).unwrap().design, 7, "a new scenario starts as the baseline");
        assert_eq!(s.act(Action::Duplicate(1, "Copy".into()), &7), Ok(Some(4)));
        assert_eq!(s.get(4).unwrap().design, 1);
        assert_eq!(s.act(Action::Rename(4, "new".into()), &7), Err(Refusal::NameTaken));
        assert_eq!(s.act(Action::Rename(4, "Copied".into()), &7), Ok(None));
        assert_eq!(s.act(Action::Delete(4), &7), Ok(None));
        assert_eq!(s.act(Action::Delete(4), &7), Err(Refusal::Missing));
    }

    #[test]
    fn it_is_written_as_a_plain_list() {
        let json = serde_json::to_string(&two()).unwrap();
        assert_eq!(json, r#"[{"id":1,"name":"Wider bike lane","design":1},{"id":2,"name":"Parking kept","design":2}]"#);
        assert_eq!(serde_json::from_str::<Scenarios<i32>>(&json).unwrap(), two());
    }
}
