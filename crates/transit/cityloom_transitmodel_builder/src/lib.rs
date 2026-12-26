//! Makes CityLoom's transit data: each chosen feed's latest version is asked of Transitland, downloaded from the
//! agency's own address and handed to a `TransitRepo`. When to run and where to keep it are the caller's. `gtfs` also
//! transforms a GTFS feed into its transit network.
use async_trait::async_trait;
use cityloom_transitmodel::{Feed, LatestVersion, NewVersion, VersionMeta};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use zeroize::Zeroizing;

pub mod days;
pub mod gtfs;
pub mod reqwest_api;

/// The largest feed kept; a bigger download is a failure of its feed.
pub const MAX_FEED_BYTES: usize = 256 * 1024 * 1024;

/// The committed list of feeds (`transit_feeds.json`).
pub fn feeds() -> Vec<Feed> {
    serde_json::from_str(include_str!("../transit_feeds.json")).expect("transit_feeds.json is a list of feeds")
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
        match refresh_feed(api, repo, feed, now).await {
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

/// One feed of a pass: whether a new version was kept.
pub async fn refresh_feed(api: &dyn TransitlandApi, repo: &dyn TransitRepo, feed: &Feed, now: OffsetDateTime) -> Result<bool, TransitError> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
