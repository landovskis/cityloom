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
