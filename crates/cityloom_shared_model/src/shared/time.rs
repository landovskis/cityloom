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
    let (year, month, day) = day_parts(date)?;
    let clock = time.len() == 5 && time.as_bytes()[2] == b':';
    clock.then(|| (year.to_string(), month, day, time.to_string()))
}

/// The year, month and day of a day written `2026-11-12`; none for what is not one.
fn day_parts(date: &str) -> Option<(&str, i64, i64)> {
    let mut d = date.split('-');
    let (year, month, day) = (d.next()?, d.next()?.parse::<i64>().ok()?, d.next()?.parse::<i64>().ok()?);
    let known = d.next().is_none() && year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()) && (1..=12).contains(&month) && (1..=31).contains(&day);
    known.then_some((year, month, day))
}

/// A day in words, the timeline's message.
fn date_words(i18n: &I18n, year: &str, month: i64, day: i64) -> String {
    i18n.tr("timeline-date", &Args::new().str("year", year).num("month", month).num("day", day))
}

/// A day written `2026-11-12`, in the page's language (tracked); none for what is not a day.
pub fn day_text(i18n: &I18n, date: &str) -> Option<String> {
    day_parts(date).map(|(year, month, day)| date_words(i18n, year, month, day))
}

/// When a stamp was made, in the page's language (tracked): the timeline's milestones and the time a presentation was
/// made ready are written alike. Empty where the time is not known. Its words are the timeline's messages.
pub fn when_text(i18n: &I18n, stamp: &str) -> String {
    let Some((year, month, day, time)) = parts(stamp) else { return String::new() };
    let date = date_words(i18n, &year, month, day);
    i18n.tr("timeline-when", &Args::new().str("date", date).str("time", time))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_written_in_words_in_both_languages_with_the_first_as_1er_in_french() {
        use crate::shared::i18n::Locale;
        use crate::shared::testing::i18n_for;
        let (en, fr) = (i18n_for(Locale::En), i18n_for(Locale::FrCa));
        for (date, english, french) in [("2026-11-12", "November 12, 2026", "12 novembre 2026"), ("2026-03-01", "March 1, 2026", "1er mars 2026")] {
            assert_eq!(day_text(&en, date).as_deref(), Some(english));
            assert_eq!(day_text(&fr, date).as_deref(), Some(french));
        }
    }

    #[test]
    fn what_is_not_a_day_has_no_words() {
        for date in ["", "2026", "2026-11", "2026-13-01", "2026-11-00", "26-11-12", "2026-11-12-1", "2026-11-12T00:00:00.000Z"] {
            assert_eq!(day_text(&crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En), date), None, "{date}");
        }
    }
}
