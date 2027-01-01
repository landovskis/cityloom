//! The words-free terms of a place's scenarios: the limits, why an action is refused, what one did and where they are
//! kept. Here, below the pages' scenario state (`cityloom_util_design::scenarios`), so that a model crate can use them.

use cityloom_util_text_model::said::{Arg, Said};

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
    /// The design shown was changed elsewhere; nothing was changed here, so the page shows that.
    Updated,
    /// The place was changed elsewhere too: this page's version stands, the others are kept as the scenarios
    /// named so.
    OtherKept(Vec<String>),
    /// A later change made elsewhere stands: this page's versions are kept as the scenarios named so.
    OursKept(Vec<String>),
    /// The place was changed elsewhere too, and here since: the versions replaced, either side's, are kept as the
    /// scenarios named so.
    Kept(Vec<String>),
}

impl News {
    pub fn said(&self) -> Said {
        let text = |s: &String| Arg::Text(s.clone());
        let kept = |one: &'static str, several: &'static str, names: &[String]| match names {
            [name] => Said::new(one).with("name", text(name)),
            names => Said::new(several).with("names", Arg::Text(names.join(", "))),
        };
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
            News::Updated => Said::new("scenario-updated"),
            News::OtherKept(names) => kept("scenario-other-kept", "scenario-others-kept", names),
            News::Kept(names) => Said::new("scenario-replaced-kept").with("n", Arg::Num(names.len() as i64)).with("names", Arg::Text(names.join(", "))),
            News::OursKept(names) => kept("scenario-ours-kept", "scenario-ours-kept-several", names),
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

/// What a write of the design a page shows came to, given the design the page opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    /// It is the design kept now.
    Written,
    /// Nothing was changed on the page and the design was changed elsewhere: nothing was written, that change stands.
    Theirs,
    /// It is the design kept now, and what had been made elsewhere meanwhile is kept as the scenario named so.
    Both(String),
}

/// Words a `Said` in the person's language, for a name the app gives and a record keeps (`replaced_name`).
pub type Say<'a> = &'a dyn Fn(&Said) -> String;

/// The name of the scenario that keeps the replaced version of the design called `of` (None: the baseline): free among
/// `taken` (ignoring case) and no longer than a person may give.
pub fn replaced_name(of: Option<&str>, taken: &[&str], say: Say) -> String {
    let worded = |of: Option<&str>, n: i64| {
        let said = match of {
            None => Said::new("scenario-replaced-name"),
            Some(name) => Said::new("scenario-replaced-name-of").with("name", Arg::Text(name.to_string())),
        };
        say(&said.with("n", Arg::Num(n)))
    };
    let fitting = |n: i64| {
        let mut of = of.map(str::to_string);
        loop {
            let name = worded(of.as_deref(), n);
            if name.chars().count() <= MAX_NAME_CHARS || of.as_mut().and_then(String::pop).is_none() {
                return name;
            }
        }
    };
    let taken: Vec<String> = taken.iter().map(|t| t.to_lowercase()).collect();
    let mut n = 1;
    loop {
        let name = fitting(n);
        if !taken.contains(&name.to_lowercase()) {
            return name;
        }
        n += 1;
    }
}

/// Where the scenarios of the place a page edits are kept (`city::binding::CityBinding`).
pub trait ScenarioStore {
    /// The scenarios of the place, by id and name, in the order they were made.
    fn scenarios(&self) -> Vec<(u32, String)>;
    /// Does a scenario action on the place and keeps it. The id of the scenario it made, if it made one.
    fn act(&self, action: Action) -> Result<Option<u32>, ScenarioFailure>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "of#n", or "replaced#n" for the baseline.
    fn say(said: &Said) -> String {
        let arg = |key: &str| {
            said.args.iter().find(|(k, _)| *k == key).map(|(_, a)| match a {
                Arg::Text(t) => t.clone(),
                Arg::Num(n) => n.to_string(),
                _ => unreachable!(),
            })
        };
        format!("{}#{}", arg("name").unwrap_or_else(|| "replaced".into()), arg("n").unwrap())
    }

    #[test]
    fn a_replaced_version_takes_the_first_free_name() {
        assert_eq!(replaced_name(None, &[], &say), "replaced#1");
        assert_eq!(replaced_name(None, &["REPLACED#1", "replaced#2"], &say), "replaced#3");
        assert_eq!(replaced_name(Some("Wider"), &["Wider"], &say), "Wider#1");
    }

    #[test]
    fn a_long_name_is_cut_so_that_what_marks_the_copy_stays() {
        let long = "é".repeat(MAX_NAME_CHARS);
        let name = replaced_name(Some(&long), &[], &say);
        assert_eq!((name.chars().count(), name.ends_with("é#1")), (MAX_NAME_CHARS, true));
    }
}
