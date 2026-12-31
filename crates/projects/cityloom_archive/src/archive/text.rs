//! The words of what an export or an import did.
use crate::archive::model::{Applied, ArchiveError, Status};
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::{say, say_now};
use cityloom_util_text_model::units::Units;

/// What the last command did, as data: the words follow a language switch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Exported {
        name: String,
        count: usize,
        /// Photos the presentation names that this device lacks, so the file does too.
        photos_missing: usize,
    },
    ExportEmpty,
    ExportFailed,
    Imported {
        done: Applied,
        /// Photos the presentation was to have and did not get.
        photos_lost: usize,
    },
    /// Nothing differed, but photos this device lacked were added.
    PhotosAdded(usize),
    /// The local import succeeded but some changes could not be queued.
    Unqueued(Box<Outcome>),
    /// Asked while the export or import before still waits for the photo store.
    Busy,
    NothingNew,
    /// Nothing was left to import because every street and junction record was stale.
    StaleOnly,
    Cancelled,
    Failed(ArchiveError),
}

/// The differences an import is waiting on the person to settle.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Differences {
    pub differ: usize,
    pub new: usize,
    pub streets: usize,
    pub junctions: usize,
    pub rules: usize,
    /// Whether the presentation differs.
    pub presentation: bool,
    /// The sentence naming the project's standards profile and the archive's, when they differ (CLM-113).
    pub profile: Option<cityloom_util_text_model::said::Said>,
}

impl Differences {
    pub fn of(plan: &crate::archive::model::ImportPlan) -> Differences {
        use crate::sync::model::Kind;
        let mut d = Differences { differ: plan.count(Status::Conflict), new: plan.count(Status::New), ..Differences::default() };
        for e in plan.conflicts() {
            match e.kind {
                Kind::Street => d.streets += 1,
                Kind::Junction => d.junctions += 1,
                Kind::Presentation => d.presentation = true,
                Kind::Rule | Kind::Area | Kind::Project | Kind::Milestone | Kind::Photo | Kind::Standards => d.rules += 1,
            }
        }
        d
    }
}

/// The message and arguments of an outcome that is not an error (an error is said from its `Said`).
fn parts(outcome: &Outcome) -> Option<(&'static str, Args)> {
    Some(match outcome {
        Outcome::Exported { name, count, .. } => ("archive-exported", Args::new().str("name", name.clone()).num("count", *count as i64)),
        Outcome::ExportEmpty => ("archive-export-empty", Args::new()),
        Outcome::ExportFailed => ("archive-export-failed", Args::new()),
        Outcome::Imported { done: a, .. } => (
            if a.profile_replaced {
                "archive-imported-profile-replaced"
            } else if a.profile_kept {
                "archive-imported-profile-kept"
            } else {
                "archive-imported"
            },
            Args::new().num("added", a.added as i64).num("replaced", a.replaced as i64).num("kept", a.kept as i64).num("same", a.same as i64),
        ),
        Outcome::PhotosAdded(n) => ("archive-photos-added", Args::new().num("count", *n as i64)),
        Outcome::Unqueued(_) => return None,
        Outcome::Busy => ("archive-busy", Args::new()),
        Outcome::NothingNew => ("archive-nothing-new", Args::new()),
        Outcome::StaleOnly => ("archive-stale-only", Args::new()),
        Outcome::Cancelled => ("archive-cancelled", Args::new()),
        Outcome::Failed(_) => return None,
    })
}

/// The sentence about photos that follows an outcome's, where there is something to say of them.
fn photos(outcome: &Outcome) -> Option<(&'static str, Args)> {
    let (key, n) = match outcome {
        Outcome::Exported { photos_missing, .. } => ("archive-photos-not-exported", *photos_missing),
        Outcome::Imported { photos_lost, .. } => ("archive-photos-not-imported", *photos_lost),
        _ => return None,
    };
    (n > 0).then(|| (key, Args::new().num("count", n as i64)))
}

/// An outcome's sentences, each put into words by `tr`.
fn sentences(outcome: &Outcome, tr: impl Fn(&str, &Args) -> String) -> Option<String> {
    let (outcome, unqueued) = match outcome {
        Outcome::Unqueued(import) => (&**import, true),
        other => (other, false),
    };
    let (key, args) = parts(outcome)?;
    let mut text = tr(key, &args);
    if let Some((key, args)) = photos(outcome) {
        text = format!("{text} {}", tr(key, &args));
    }
    if unqueued {
        text = format!("{text} {}", tr("sync-not-queued", &Args::new()));
    }
    Some(text)
}

/// The outcome in words; tracked, for a view.
pub fn outcome_text(i18n: &I18n, outcome: &Outcome) -> String {
    match outcome {
        Outcome::Failed(e) => say(i18n, Units::default(), &e.said()),
        _ => sentences(outcome, |key, args| i18n.tr(key, args)).unwrap_or_default(),
    }
}

/// The same, for a command: nothing is watched.
pub fn outcome_text_now(i18n: &I18n, outcome: &Outcome) -> String {
    match outcome {
        Outcome::Failed(e) => say_now(i18n, Units::default(), &e.said()),
        _ => sentences(outcome, |key, args| i18n.tr_now(key, args)).unwrap_or_default(),
    }
}

/// What the question says first: how many places differ, or, where none does, how the profiles differ.
pub fn differences_summary(i18n: &I18n, d: &Differences, watched: bool) -> String {
    if d.differ == 0
        && let Some(profile) = &d.profile
    {
        return if watched { say(i18n, Units::default(), profile) } else { say_now(i18n, Units::default(), profile) };
    }
    let args = Args::new().num("differ", d.differ as i64).num("new", d.new as i64);
    if watched { i18n.tr("archive-confirm-summary", &args) } else { i18n.tr_now("archive-confirm-summary", &args) }
}

pub fn differences_detail(i18n: &I18n, d: &Differences) -> String {
    let args = Args::new().num("streets", d.streets as i64).num("junctions", d.junctions as i64).num("rules", d.rules as i64);
    let detail = i18n.tr("archive-confirm-detail", &args);
    if d.presentation { format!("{detail} {}", i18n.tr("archive-confirm-presentation", &Args::new())) } else { detail }
}
