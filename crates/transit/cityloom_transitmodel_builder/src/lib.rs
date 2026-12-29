//! Makes CityLoom's transit data: each chosen feed's latest version is asked of Transitland, downloaded from the
//! agency's own address and handed to a `TransitRepo`, and the schedule of each feed's newest version is read back and
//! loaded. When to run and where to keep it are the caller's. `gtfs` transforms a GTFS feed into its transit network, and
//! `matching` puts its patterns and stops on the project's streets, and `aggregate` sums up what the matched feeds say of
//! each street and junction of a unit.
use std::path::Path;

use async_trait::async_trait;
use cityloom_transitmodel::{Feed, LatestVersion, NewVersion, TransitNetwork, VersionMeta, retention_cutoff};
use spool::Download;
use time::OffsetDateTime;
use zeroize::Zeroizing;

pub mod aggregate;
pub mod days;
pub mod gtfs;
mod load;
pub mod matching;
pub mod reqwest_api;
mod seasons;
pub mod spool;

pub use aggregate::{Schedule, Unit, unit_facts};
pub use matching::{MATCH_THRESHOLD_M, MatchCounts, Matcher, PatternMatch, Step, StopMatch, Turn, Unmatched, UnmatchedStop, match_counts, match_pattern};

/// The largest feed kept; a bigger download is a failure of its feed.
pub const MAX_FEED_BYTES: usize = 256 * 1024 * 1024;

/// The version of the reader. A kept version of a feed loaded or refused by an older one is loaded again: raise it
/// with a fix to what is read.
pub const LOADER_VERSION: i32 = 1;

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
    /// The file at the agency's address, never through Transitland, in a temporary file; one over `MAX_FEED_BYTES`
    /// is `TooLarge`.
    async fn download(&self, url: &str) -> Result<Download, TransitError>;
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
    /// The sha1 of the feed's newest version, if `loader_version` has neither loaded nor refused it, nor a newer one.
    async fn to_load(&self, feed_id: &str, loader_version: i32) -> Result<Option<String>, TransitError>;
    /// Counts a try at loading a version, before it is read, so that one the process does not survive stays counted.
    /// `false`, counting nothing, when `most` tries by this loader version are unfinished; another loader version starts
    /// over. What was loaded or refused before stays.
    async fn begin_load(&self, feed_id: &str, sha1: &str, loader_version: i32, most: i32) -> Result<bool, TransitError>;
    /// Takes back a try that failed by our own doing.
    async fn undo_load(&self, feed_id: &str, sha1: &str, loader_version: i32) -> Result<(), TransitError>;
    /// Writes a kept version's file to `into`.
    async fn read(&self, feed_id: &str, sha1: &str, into: &Path) -> Result<(), TransitError>;
    /// Keeps the schedule read from a version in place of the feed's older one; this finishes its tries.
    async fn save_schedule(&self, feed_id: &str, sha1: &str, loader_version: i32, at: OffsetDateTime, network: &TransitNetwork) -> Result<(), TransitError>;
    /// Records why a version was refused, which finishes its tries; the schedule the feed has stays.
    async fn save_refusal(&self, feed_id: &str, sha1: &str, loader_version: i32, at: OffsetDateTime, error: &str) -> Result<(), TransitError>;
}

/// What one refresh did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Calls made to Transitland.
    pub calls: usize,
    pub stored: usize,
    pub skipped: usize,
    pub failed: usize,
    /// Feeds whose schedule was loaded.
    pub loaded: usize,
    /// Feeds whose schedule was due and was not loaded: refused, given up, or a failure of ours.
    pub load_failed: usize,
}

/// One pass over `feeds`: one Transitland call each and a download only for a version not kept; then the purge of the
/// versions past retention; then the loads that are due, last so that one the process does not survive stops no fetch.
/// A feed that fails is logged and leaves the others to run.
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
    match repo.purge(retention_cutoff(now)).await {
        Ok(dropped) => tracing::info!(dropped, "old transit feed versions purged"),
        Err(error) => tracing::warn!(%error, "old transit feed versions could not be purged"),
    }
    // Whatever the fetch did: what is kept may not be loaded yet.
    for feed in feeds {
        match load::load(repo, feed, now).await {
            Ok(true) => report.loaded += 1,
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(feed = %feed.id, %error, "a transit feed's schedule could not be loaded");
                report.load_failed += 1;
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
    // The file is removed when `download` is dropped, on return.
    let download = api.download(&feed.url).await?;
    let (body, byte_size) = (download.file.to_path_buf(), download.byte_size as i64);
    repo.store(NewVersion {
        feed_id: feed.id.clone(),
        transitland_sha1: latest.sha1,
        sha256: download.sha256,
        fetched_at: now,
        source_url: feed.url.clone(),
        body,
        byte_size,
    })
    .await?;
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
    fn a_feed_without_its_agency_or_licence_is_not_read() {
        let whole = serde_json::json!({ "id": "f-a", "url": "https://a.example/a.zip", "agency": "A", "licence": "CC BY 4.0", "licence_url": "https://a.example/licence" });
        assert!(serde_json::from_value::<Feed>(whole.clone()).is_ok(), "no credit wording is asked of most feeds");
        for missing in ["agency", "licence", "licence_url"] {
            let mut feed = whole.clone();
            feed.as_object_mut().unwrap().remove(missing);
            assert!(serde_json::from_value::<Feed>(feed).is_err(), "a feed without its {missing}");
        }
    }

    #[test]
    fn a_feed_with_a_misspelled_field_is_not_read() {
        let feed = serde_json::json!({ "id": "f-a", "url": "https://a.example/a.zip", "agency": "A", "licence": "L", "licence_url": "https://a.example/l", "credits": "Words" });
        assert!(serde_json::from_value::<Feed>(feed).is_err(), "a wording under the wrong key would be dropped unnoticed");
    }

    #[test]
    fn the_agencies_that_fix_their_wording_keep_it() {
        let worded: Vec<(String, String)> = feeds().into_iter().filter_map(|f| f.credit.map(|c| (f.id, c))).collect();
        let ids: Vec<&str> = worded.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["f-f2m6-rseaudetransportdelacapitalertc", "f-f244-sto", "f-f244-ritc~transcollines"]);
        assert!(worded.iter().all(|(_, c)| !c.trim().is_empty()));
    }

    #[test]
    fn a_feeds_licence_is_one_that_was_read() {
        for f in feeds() {
            let url = f.licence_url.as_str();
            match f.licence.as_str() {
                "CC BY 4.0" => assert_eq!(url, "https://creativecommons.org/licenses/by/4.0/", "{}", f.id),
                "ODbL 1.0" => assert_eq!(url, "https://opendatacommons.org/licenses/odbl/1-0/", "{}", f.id),
                "CC BY 4.0, non-commercial use only" | "RTC’s own licence" | "STL’s own terms" | "STO’s own terms" | "Transcollines’ own terms" => {}
                other => panic!("{}: \"{other}\" is not a licence that was read", f.id),
            }
        }
        let levis = feeds().into_iter().find(|f| f.id == "f-societedetransportdelevis").expect("STLévis");
        assert!(levis.licence.contains("non-commercial use only"), "{}", levis.licence);
    }

    #[test]
    fn every_chosen_feed_states_its_agency_and_licence() {
        for f in feeds() {
            assert!(!f.agency.trim().is_empty(), "{}", f.id);
            assert!(!f.licence.trim().is_empty(), "{}", f.id);
            assert!(f.licence_url.starts_with("https://") || f.licence_url.starts_with("http://"), "{}", f.id);
        }
    }

    #[test]
    fn the_credits_page_names_transitland_and_each_chosen_feed() {
        let page = include_str!("../../../../web/credits.html");
        assert!(page.contains(r#"<a href="https://www.transit.land/terms">Transitland</a>"#), "the link Transitland's terms ask for");
        let feeds = feeds();
        assert_eq!(page.matches("data-feed=").count(), feeds.len(), "no feed is listed that is not chosen");
        for f in &feeds {
            let start = page.find(&format!(r#"<li data-feed="{}">"#, f.id)).unwrap_or_else(|| panic!("{} is not listed", f.id));
            let item = &page[start..start + page[start..].find("</li>").expect("a closed item")];
            assert!(item.contains(&format!("<b>{}</b>", f.agency)), "{}: its agency", f.id);
            assert!(item.contains(&format!(r#"<a href="{}">{}</a>"#, f.licence_url, f.licence)), "{}: its licence", f.id);
            assert!(item.contains(&format!(r#"<a href="{0}">{0}</a>"#, f.url)), "{}: its address", f.id);
            if let Some(credit) = &f.credit {
                assert!(item.contains(&format!(r#"<q lang="fr">{credit}</q>"#)), "{}: the agency's wording", f.id);
            }
        }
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
