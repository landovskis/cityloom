//! Polled data: the last good value, the notice when a poll fails, and when to poll.
//!
//! DOM-free: the browser glue (`browser.rs`) owns the timer and `fetch`; what to do with a result
//! and when a tick should fetch live here, so tests drive them with fakes.

use serde::de::DeserializeOwned;

use crate::shared::api::ApiFailure;
use crate::shared::ports::Visibility;
use crate::shared::time;

/// Seconds between polls while the page is visible.
pub const POLL_SECS: u32 = 5;

/// What the person is told when a poll fails.
pub const UNREACHABLE: &str = "Could not reach the line's store.";

/// The latest good data of one endpoint and whether the newest poll failed.
#[derive(Debug, Clone, PartialEq)]
pub struct Feed<T> {
    data: Option<T>,
    /// When `data` was fetched (Unix seconds).
    fetched_at: Option<i64>,
    /// Why the newest poll failed, `None` after a good one.
    failure: Option<ApiFailure>,
}

impl<T> Default for Feed<T> {
    fn default() -> Self {
        Feed { data: None, fetched_at: None, failure: None }
    }
}

impl<T: DeserializeOwned> Feed<T> {
    /// Takes the result of a poll made at `now`: a good body replaces the data and clears the
    /// notice; a failure (including a body that is not the expected JSON) keeps the last data.
    pub fn apply(&mut self, body: Result<String, ApiFailure>, now: i64) {
        match body.and_then(|text| serde_json::from_str::<T>(&text).map_err(|_| ApiFailure::Malformed)) {
            Ok(data) => *self = Feed { data: Some(data), fetched_at: Some(now), failure: None },
            Err(failure) => self.failure = Some(failure),
        }
    }
}

impl<T> Feed<T> {
    pub fn data(&self) -> Option<&T> {
        self.data.as_ref()
    }

    /// True when the newest poll got a 404 (the thing asked for does not exist).
    pub fn not_found(&self) -> bool {
        self.failure == Some(ApiFailure::Status(404))
    }

    /// The notice for the newest failed poll, `None` after a good one.
    pub fn notice(&self) -> Option<String> {
        self.failure.as_ref()?;
        Some(match self.fetched_at {
            Some(at) => format!("{UNREACHABLE} Showing the last data from {}.", time::utc_text(at)),
            None => format!("{UNREACHABLE} Nothing has loaded yet."),
        })
    }
}

/// Decides when a tick or a return to the page fetches.
#[derive(Debug, Default)]
pub struct Schedule {
    in_flight: bool,
}

impl Schedule {
    /// A timer tick: true when a fetch should start now (page visible, none still running).
    pub fn on_tick(&mut self, page: &impl Visibility) -> bool {
        self.start_if(page.is_visible())
    }

    /// The page became visible again: fetch at once rather than wait for the next tick.
    pub fn on_visible(&mut self, page: &impl Visibility) -> bool {
        self.start_if(page.is_visible())
    }

    /// The fetch that `on_tick`/`on_visible` started has finished, either way.
    pub fn finished(&mut self) {
        self.in_flight = false;
    }

    fn start_if(&mut self, visible: bool) -> bool {
        let start = visible && !self.in_flight;
        self.in_flight |= start;
        start
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::testing::FakePage;

    #[derive(Debug, Clone, PartialEq, serde::Deserialize)]
    struct Sample {
        n: u32,
    }

    #[test]
    fn a_good_body_replaces_the_data() {
        let mut feed = Feed::<Sample>::default();
        feed.apply(Ok("{\"n\":1}".into()), 100);
        feed.apply(Ok("{\"n\":2}".into()), 105);
        assert_eq!(feed.data(), Some(&Sample { n: 2 }));
        assert_eq!(feed.notice(), None);
    }

    #[test]
    fn a_failed_poll_keeps_the_last_data_and_shows_a_notice() {
        let mut feed = Feed::<Sample>::default();
        feed.apply(Ok("{\"n\":1}".into()), 1_709_214_720);
        for failure in [ApiFailure::Unreachable, ApiFailure::Busy, ApiFailure::Status(500), ApiFailure::Malformed] {
            feed.apply(Err(failure), 1_709_214_800);
            assert_eq!(feed.data(), Some(&Sample { n: 1 }));
            assert_eq!(feed.notice().as_deref(), Some("Could not reach the line's store. Showing the last data from 2024-02-29 13:52 UTC."));
        }
    }

    #[test]
    fn a_good_poll_after_a_failure_clears_the_notice() {
        let mut feed = Feed::<Sample>::default();
        feed.apply(Ok("{\"n\":1}".into()), 100);
        feed.apply(Err(ApiFailure::Busy), 105);
        feed.apply(Ok("{\"n\":3}".into()), 110);
        assert_eq!(feed.notice(), None);
        assert_eq!(feed.data(), Some(&Sample { n: 3 }));
    }

    #[test]
    fn a_body_that_is_not_the_expected_json_counts_as_a_failure_and_keeps_the_data() {
        let mut feed = Feed::<Sample>::default();
        feed.apply(Ok("{\"n\":1}".into()), 100);
        feed.apply(Ok("<html>".into()), 105);
        assert_eq!(feed.data(), Some(&Sample { n: 1 }));
        assert!(feed.notice().is_some());
    }

    #[test]
    fn a_failure_before_any_data_says_nothing_has_loaded() {
        let mut feed = Feed::<Sample>::default();
        feed.apply(Err(ApiFailure::Unreachable), 100);
        assert_eq!(feed.data(), None);
        assert_eq!(feed.notice().as_deref(), Some("Could not reach the line's store. Nothing has loaded yet."));
    }

    #[test]
    fn a_404_is_remembered_until_a_good_poll() {
        let mut feed = Feed::<Sample>::default();
        assert!(!feed.not_found());
        feed.apply(Err(ApiFailure::Status(404)), 100);
        assert!(feed.not_found());
        feed.apply(Err(ApiFailure::Status(500)), 105);
        assert!(!feed.not_found());
        feed.apply(Err(ApiFailure::Status(404)), 110);
        feed.apply(Ok("{\"n\":1}".into()), 115);
        assert!(!feed.not_found());
    }

    #[test]
    fn a_tick_fetches_only_while_the_page_is_visible() {
        let mut schedule = Schedule::default();
        assert!(!schedule.on_tick(&FakePage(false)));
        assert!(schedule.on_tick(&FakePage(true)));
    }

    #[test]
    fn a_tick_does_not_start_a_second_fetch_while_one_runs() {
        let mut schedule = Schedule::default();
        assert!(schedule.on_tick(&FakePage(true)));
        assert!(!schedule.on_tick(&FakePage(true)));
        schedule.finished();
        assert!(schedule.on_tick(&FakePage(true)));
    }

    #[test]
    fn coming_back_to_the_page_fetches_at_once_unless_still_hidden_or_busy() {
        let mut schedule = Schedule::default();
        assert!(!schedule.on_visible(&FakePage(false)));
        assert!(schedule.on_visible(&FakePage(true)));
        assert!(!schedule.on_visible(&FakePage(true)));
    }

    #[test]
    fn the_interval_is_five_seconds() {
        assert_eq!(POLL_SECS, 5);
    }
}
