//! The words of the list of projects that are made from data: when a project changed, and why a change was refused.

use crate::place::gazetteer::Found;
use crate::project::model::Refused;
use cityloom_util_text_model::i18n::{Args, I18n};
use cityloom_util_text_model::said::say;
use cityloom_util_text_model::units::Units;

/// The year, month and day of a sync stamp (`2026-11-12T15:00:00.000Z`, UTC); None for one that is not a time, or
/// for the epoch, which the first project's record is made at and which says only that the time is not known.
fn date_of(stamp: &str) -> Option<(String, i64, i64)> {
    if stamp == cityloom_util_text_model::time::stamp(0) {
        return None;
    }
    let date = stamp.get(..10)?;
    let mut parts = date.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?.parse::<i64>().ok()?, parts.next()?.parse::<i64>().ok()?);
    let known = year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()) && (1..=12).contains(&month) && (1..=31).contains(&day);
    known.then(|| (year.to_string(), month, day))
}

/// When a project last changed, as a date in the page's language (tracked); empty where that is not known.
pub fn changed_text(i18n: &I18n, stamp: &str) -> String {
    let Some((year, month, day)) = date_of(stamp) else { return String::new() };
    let when = i18n.tr("project-date", &Args::new().str("year", year).num("month", month).num("day", day));
    i18n.tr("project-changed", &Args::new().str("when", when))
}

/// What an option of the list of places says after its name, in the page's language (tracked): the kind of place,
/// what it is near and its province, since names repeat across Canada; empty for a pre-built city.
pub fn place_detail(i18n: &I18n, found: &Found) -> String {
    let kind = found.kind.as_ref().map(|kind| say(i18n, Units::Metres, kind));
    let near = found.near.as_ref().map(|name| i18n.tr("place-near", &Args::new().str("name", name.clone())));
    let mut said: Vec<String> = kind.into_iter().chain(near).collect();
    if !said.is_empty() {
        said.push(found.province.to_string());
    }
    said.join(", ")
}

/// The message saying why a name or a change was not taken.
pub fn refused_key(refused: Refused) -> &'static str {
    match refused {
        Refused::Empty => "project-refused-empty",
        Refused::TooLong => "project-refused-long",
        Refused::Unknown => "project-gone",
        Refused::Unusable => "project-refused-unusable",
    }
}
