//! Sync stamps: the time as the server writes it, and as a person reads it.

use crate::shared::i18n::{Args, I18n};

/// The time as the server writes it, so that two compare as text: UTC to the millisecond.
pub fn stamp(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // civil date from days since 1970-01-01 (H. Hinnant's algorithm)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z", rest / 3600, rest % 3600 / 60, rest % 60, ms % 1000)
}

/// The parts of a sync stamp (`2026-11-12T15:04:00.000Z`, UTC): year, month, day, hour, minute. None for what is not
/// a time, and for the epoch, which only says the time is not known.
fn parts(at: &str) -> Option<(String, i64, i64, String)> {
    if at == stamp(0) {
        return None;
    }
    let (date, time) = at.get(..16)?.split_once('T')?;
    let mut d = date.split('-');
    let (year, month, day) = (d.next()?, d.next()?.parse::<i64>().ok()?, d.next()?.parse::<i64>().ok()?);
    let known = year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()) && (1..=12).contains(&month) && (1..=31).contains(&day);
    let clock = time.len() == 5 && time.as_bytes()[2] == b':';
    (known && clock).then(|| (year.to_string(), month, day, time.to_string()))
}

/// When a stamp was made, in the page's language (tracked): the timeline's milestones and the time a presentation was
/// made ready are written alike. Empty where the time is not known. Its words are the timeline's messages.
pub fn when_text(i18n: &I18n, stamp: &str) -> String {
    let Some((year, month, day, time)) = parts(stamp) else { return String::new() };
    let date = i18n.tr("timeline-date", &Args::new().str("year", year).num("month", month).num("day", day));
    i18n.tr("timeline-when", &Args::new().str("date", date).str("time", time))
}
