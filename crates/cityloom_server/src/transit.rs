//! Quebec's transit feeds (GTFS zips): fetched weekly through Transitland's REST API, downloaded from the agency's
//! own address, and kept for 24 months. This only fetches and keeps; nothing reads a feed here.
use async_trait::async_trait;
use time::OffsetDateTime;
use zeroize::Zeroizing;

/// The largest feed kept; a bigger download is a failure of its feed.
pub const MAX_FEED_BYTES: usize = 256 * 1024 * 1024;

/// A chosen feed: its Transitland feed id and the agency's download address.
#[derive(Debug, Clone, PartialEq)]
pub struct Feed {
    pub id: String,
    pub url: String,
}

/// The committed list of feeds (`transit_feeds.json`).
pub fn feeds() -> Vec<Feed> {
    Vec::new()
}

/// The next Monday 04:00 America/Toronto strictly after `after`, as a UTC instant.
pub fn next_run(_after: OffsetDateTime) -> OffsetDateTime {
    todo!()
}

/// Versions fetched before this (24 calendar months before `now`) may be dropped.
pub fn retention_cutoff(_now: OffsetDateTime) -> OffsetDateTime {
    todo!()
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
#[derive(Clone, Debug)]
pub struct TransitKey(Zeroizing<String>);

impl TransitKey {
    pub fn new(_key: String) -> TransitKey {
        todo!()
    }
    /// The key, for the request's header only.
    pub fn expose(&self) -> &str {
        todo!()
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
pub async fn refresh(_api: &dyn TransitlandApi, _repo: &dyn TransitRepo, _feeds: &[Feed], _now: OffsetDateTime) -> Report {
    todo!()
}

/// Waits for the migrations (`ready`), then each Monday 04:00 America/Toronto refreshes and purges. No start-up pass.
pub fn spawn_refresh(
    _repo: std::sync::Arc<dyn TransitRepo>,
    _api: std::sync::Arc<dyn TransitlandApi>,
    _clock: std::sync::Arc<dyn crate::clock::Clock>,
    _ready: std::sync::Arc<std::sync::atomic::AtomicBool>,
    _feeds: Vec<Feed>,
) -> tokio::task::JoinHandle<()> {
    todo!()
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
