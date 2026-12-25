//! Quebec's transit feeds (GTFS zips): fetched weekly through Transitland's REST API, downloaded from the agency's
//! own address, and kept for 24 months. This only fetches and keeps; nothing reads a feed here.
use async_trait::async_trait;
use sha2::{Digest, Sha256};
use time::{Date, Duration, Month, OffsetDateTime, Time, Weekday};
use zeroize::Zeroizing;

pub mod reqwest_api;

/// The largest feed kept; a bigger download is a failure of its feed.
pub const MAX_FEED_BYTES: usize = 256 * 1024 * 1024;

/// A chosen feed: its Transitland feed id and the agency's download address.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Feed {
    pub id: String,
    pub url: String,
}

/// The committed list of feeds (`transit_feeds.json`).
pub fn feeds() -> Vec<Feed> {
    serde_json::from_str(include_str!("../transit_feeds.json")).expect("transit_feeds.json is a list of feeds")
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

/// Versions fetched before this (24 calendar months before `now`) may be dropped.
pub fn retention_cutoff(now: OffsetDateTime) -> OffsetDateTime {
    let (year, month, day) = (now.year() - 2, now.month(), now.day());
    let day = day.min(time::util::days_in_month(month, year));
    now.replace_date(Date::from_calendar_date(year, month, day).expect("a valid day"))
}

/// What Transitland says of a feed's latest version.
#[derive(Debug, Clone, PartialEq)]
pub struct LatestVersion {
    pub sha1: String,
    pub fetched_at: Option<OffsetDateTime>,
}

/// What can go wrong; kinds only, never a URL, header or key.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TransitError {
    #[error("the network failed")]
    Network,
    #[error("the server answered {0}")]
    Status(u16),
    #[error("the answer could not be read")]
    Malformed,
    #[error("the feed is too large")]
    TooLarge,
    #[error("the feed could not be stored")]
    Store,
}

/// The Transitland API key. Its `Debug` hides it.
#[derive(Clone)]
pub struct TransitKey(Zeroizing<String>);

impl TransitKey {
    pub fn new(key: String) -> TransitKey {
        TransitKey(Zeroizing::new(key))
    }
    /// The key, for the request's header only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for TransitKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TransitKey(..)")
    }
}

#[async_trait]
pub trait TransitlandApi: Send + Sync {
    /// One call: the latest version of a feed (`feed_versions?feed_onestop_id=<id>&limit=1`).
    async fn latest_version(&self, feed_id: &str) -> Result<LatestVersion, TransitError>;
    /// The file at the agency's address, never through Transitland.
    async fn download(&self, url: &str) -> Result<Vec<u8>, TransitError>;
}

/// A version to keep.
#[derive(Debug, Clone, PartialEq)]
pub struct NewVersion {
    pub feed_id: String,
    pub transitland_sha1: String,
    /// Our own hash of the file, lower-case hex SHA-256.
    pub sha256: String,
    pub fetched_at: OffsetDateTime,
    pub source_url: String,
    pub body: Vec<u8>,
}

/// A kept version, without its bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionMeta {
    pub feed_id: String,
    pub transitland_sha1: String,
    pub sha256: String,
    pub fetched_at: OffsetDateTime,
    pub source_url: String,
    pub byte_size: i64,
}

#[async_trait]
pub trait TransitRepo: Send + Sync {
    async fn has_version(&self, feed_id: &str, transitland_sha1: &str) -> Result<bool, TransitError>;
    /// Keeps a version; one already kept for the feed and sha1 is left as it is.
    async fn store(&self, version: NewVersion) -> Result<(), TransitError>;
    /// Drops versions fetched before `cutoff`, except each feed's newest; how many.
    async fn purge(&self, cutoff: OffsetDateTime) -> Result<usize, TransitError>;
    /// The feed's kept versions, newest first.
    async fn list(&self, feed_id: &str) -> Result<Vec<VersionMeta>, TransitError>;
}

/// What one refresh did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Calls made to Transitland.
    pub calls: usize,
    pub stored: usize,
    pub skipped: usize,
    pub failed: usize,
}

/// One pass over `feeds`: one Transitland call each, a download only for a version not kept, and a feed that fails
/// is logged and leaves the others to run.
pub async fn refresh(api: &dyn TransitlandApi, repo: &dyn TransitRepo, feeds: &[Feed], now: OffsetDateTime) -> Report {
    let mut report = Report::default();
    for feed in feeds {
        report.calls += 1;
        match refresh_one(api, repo, feed, now).await {
            Ok(true) => report.stored += 1,
            Ok(false) => report.skipped += 1,
            Err(error) => {
                // The error holds a kind only: no address, header or key.
                tracing::warn!(feed = %feed.id, %error, "a transit feed could not be fetched; the version before it stays");
                report.failed += 1;
            }
        }
    }
    report
}

/// Whether a new version was kept.
async fn refresh_one(api: &dyn TransitlandApi, repo: &dyn TransitRepo, feed: &Feed, now: OffsetDateTime) -> Result<bool, TransitError> {
    let latest = api.latest_version(&feed.id).await?;
    if repo.has_version(&feed.id, &latest.sha1).await? {
        return Ok(false);
    }
    let body = api.download(&feed.url).await?;
    if body.len() > MAX_FEED_BYTES {
        return Err(TransitError::TooLarge);
    }
    let sha256 = hex::encode(Sha256::digest(&body));
    repo.store(NewVersion { feed_id: feed.id.clone(), transitland_sha1: latest.sha1, sha256, fetched_at: now, source_url: feed.url.clone(), body }).await?;
    Ok(true)
}

/// Waits for the migrations (`ready`), then each Monday 04:00 America/Toronto refreshes and purges. No start-up pass.
pub fn spawn_refresh(
    repo: std::sync::Arc<dyn TransitRepo>,
    api: std::sync::Arc<dyn TransitlandApi>,
    clock: std::sync::Arc<dyn crate::clock::Clock>,
    ready: std::sync::Arc<std::sync::atomic::AtomicBool>,
    feeds: Vec<Feed>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while !ready.load(std::sync::atomic::Ordering::Acquire) {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        loop {
            let now = clock.now();
            let wait = std::time::Duration::try_from(next_run(now) - now).unwrap_or(std::time::Duration::from_secs(60));
            tokio::time::sleep(wait).await;
            let now = clock.now();
            let report = refresh(api.as_ref(), repo.as_ref(), &feeds, now).await;
            tracing::info!(calls = report.calls, stored = report.stored, skipped = report.skipped, failed = report.failed, "transit feeds refreshed");
            match repo.purge(retention_cutoff(now)).await {
                Ok(dropped) => tracing::info!(dropped, "old transit feed versions purged"),
                Err(error) => tracing::warn!(%error, "old transit feed versions could not be purged"),
            }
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

    #[test]
    fn retention_is_24_calendar_months() {
        assert_eq!(retention_cutoff(datetime!(2026-12-25 12:30 UTC)), datetime!(2024-12-25 12:30 UTC));
        assert_eq!(retention_cutoff(datetime!(2028-02-29 00:00 UTC)), datetime!(2026-02-28 00:00 UTC), "no 29 February two years before");
    }

    #[test]
    fn the_committed_list_holds_the_25_feeds_with_agency_addresses() {
        let feeds = feeds();
        assert_eq!(feeds.len(), 25);
        let mut ids: Vec<&str> = feeds.iter().map(|f| f.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 25, "feed ids are unique");
        for f in &feeds {
            assert!(f.id.starts_with("f-"), "{}", f.id);
            assert!(f.url.starts_with("http://") || f.url.starts_with("https://"), "{}", f.url);
            assert!(!f.url.contains("transit.land"), "a download never goes through Transitland: {}", f.url);
        }
        let stm = feeds.iter().find(|f| f.id == "f-f25d-socitdetransportdemontral").expect("the STM");
        assert_eq!(stm.url, "http://www.stm.info/sites/default/files/gtfs/gtfs_stm.zip");
        let zen = feeds.iter().find(|f| f.id == "f-mrc~montcalm").expect("MRC Montcalm");
        assert_eq!(zen.url, "https://zenbus.net/gtfs/static/download.zip?dataset=mrc-montcalm");
    }

    #[test]
    fn the_error_and_key_never_show_the_key() {
        let key = TransitKey::new("tl-secret-key-123".into());
        assert_eq!(key.expose(), "tl-secret-key-123");
        assert!(!format!("{key:?}").contains("tl-secret-key-123"));
        assert!(!format!("{key:#?}").contains("tl-secret-key-123"));
        for e in [TransitError::Network, TransitError::Status(429), TransitError::Malformed, TransitError::TooLarge, TransitError::Store] {
            for text in [e.to_string(), format!("{e:?}")] {
                assert!(!text.contains("tl-secret-key-123") && !text.contains("http") && !text.contains("apikey"), "{text}");
            }
        }
    }
}
