//! The transit feeds: the weekly run of `cityloom_transitmodel_builder`'s refresh, which fetches, purges and loads.
//! What is kept is `cityloom_storage`'s `db/transit.rs`.
use async_trait::async_trait;
use cityloom_transitmodel::Feed;
use cityloom_transitmodel_builder::{TransitRepo, TransitlandApi, refresh};
use time::{Date, Duration, Month, OffsetDateTime, Time, Weekday};

/// What runs once a refresh is done, with what it loaded.
#[async_trait]
pub trait AfterRefresh: Send + Sync {
    async fn after_refresh(&self, now: OffsetDateTime);

    /// The lock the refresh holds while it runs, which `after_refresh` takes for itself, so that the memory peaks of the
    /// two never add up.
    fn turns(&self) -> std::sync::Arc<tokio::sync::Mutex<()>>;
}

/// The first Sunday on or after `from`.
fn sunday_from(from: Date) -> Date {
    let mut day = from;
    while day.weekday() != Weekday::Sunday {
        day = day.next_day().expect("a day within range");
    }
    day
}

/// Whether Monday `date` at 04:00 in America/Toronto is on daylight time: after the second Sunday of March and before
/// the first Sunday of November (the change is at 02:00 on a Sunday, so a Monday is never in doubt).
fn monday_is_daylight(date: Date) -> bool {
    let year = date.year();
    let day = |month, n| Date::from_calendar_date(year, month, n).expect("a day of the month");
    let starts = sunday_from(day(Month::March, 8));
    let ends = sunday_from(day(Month::November, 1));
    date > starts && date < ends
}

/// The next Monday 04:00 America/Toronto strictly after `after`, as a UTC instant.
pub fn next_run(after: OffsetDateTime) -> OffsetDateTime {
    let four = Time::from_hms(4, 0, 0).expect("a time");
    let mut date = after.date().previous_day().expect("a day within range");
    loop {
        if date.weekday() == Weekday::Monday {
            let offset = if monday_is_daylight(date) { 4 } else { 5 };
            let at = date.with_time(four).assume_utc() + Duration::hours(offset);
            if at > after {
                return at;
            }
        }
        date = date.next_day().expect("a day within range");
    }
}

/// Waits for the migrations (`ready`), then each Monday 04:00 America/Toronto refreshes and runs `after`. No start-up
/// pass.
pub fn spawn_refresh(
    repo: std::sync::Arc<dyn TransitRepo>,
    api: std::sync::Arc<dyn TransitlandApi>,
    clock: std::sync::Arc<dyn cityloom_storage::clock::Clock>,
    ready: std::sync::Arc<std::sync::atomic::AtomicBool>,
    feeds: Vec<Feed>,
    after: std::sync::Arc<dyn AfterRefresh>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while !ready.load(std::sync::atomic::Ordering::Acquire) {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        loop {
            let now = clock.now();
            let wait = std::time::Duration::try_from(next_run(now) - now).unwrap_or(std::time::Duration::from_secs(60));
            tokio::time::sleep(wait).await;
            let turns = after.turns();
            let turn = turns.lock().await;
            let now = clock.now();
            let report = refresh(api.as_ref(), repo.as_ref(), &feeds, now).await;
            drop(turn);
            tracing::info!(
                calls = report.calls,
                stored = report.stored,
                skipped = report.skipped,
                failed = report.failed,
                loaded = report.loaded,
                load_failed = report.load_failed,
                "transit feeds refreshed"
            );
            after.after_refresh(clock.now()).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn the_next_run_in_winter_is_monday_0400_est_which_is_0900_utc() {
        assert_eq!(next_run(datetime!(2026-12-25 12:00 UTC)), datetime!(2026-12-28 09:00 UTC));
        assert_eq!(next_run(datetime!(2026-12-28 03:00 UTC)), datetime!(2026-12-28 09:00 UTC), "Sunday evening there is before Monday 04:00");
    }

    #[test]
    fn the_next_run_in_summer_is_monday_0400_edt_which_is_0800_utc() {
        assert_eq!(next_run(datetime!(2026-07-01 12:00 UTC)), datetime!(2026-07-06 08:00 UTC));
    }

    #[test]
    fn next_run_across_the_spring_forward_week() {
        // Daylight time begins Sunday 2026-03-08 at 02:00 local.
        assert_eq!(next_run(datetime!(2026-03-02 09:00 UTC)), datetime!(2026-03-09 08:00 UTC));
        assert_eq!(next_run(datetime!(2026-03-07 12:00 UTC)), datetime!(2026-03-09 08:00 UTC));
        assert_eq!(next_run(datetime!(2026-03-08 12:00 UTC)), datetime!(2026-03-09 08:00 UTC));
    }

    #[test]
    fn next_run_across_the_fall_back_week() {
        // Standard time returns Sunday 2026-11-01 at 02:00 local.
        assert_eq!(next_run(datetime!(2026-10-26 08:00 UTC)), datetime!(2026-11-02 09:00 UTC));
        assert_eq!(next_run(datetime!(2026-10-31 12:00 UTC)), datetime!(2026-11-02 09:00 UTC));
        assert_eq!(next_run(datetime!(2026-11-01 12:00 UTC)), datetime!(2026-11-02 09:00 UTC));
    }

    #[test]
    fn next_run_is_strictly_after_when_asked_at_the_exact_time() {
        assert_eq!(next_run(datetime!(2026-12-28 09:00 UTC)), datetime!(2027-01-04 09:00 UTC));
        assert_eq!(next_run(datetime!(2026-12-28 08:59:59 UTC)), datetime!(2026-12-28 09:00 UTC));
        assert_eq!(next_run(datetime!(2026-12-28 10:00 UTC)), datetime!(2027-01-04 09:00 UTC));
    }
}
